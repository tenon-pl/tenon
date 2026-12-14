use std::fmt::Write;
use tenon_lang::{Full, Sym};
use tenon_lang::ir::*;
use super::{R, Gen, Repr, Pass, pass_of, input_pass, CX_ARG};
use super::types::has_vars;
use super::dicts::Dm;
use super::body::{Fc, local};
use super::tuples::{FLAT, bare, field, joined, tuple_of};

impl<'f> Fc<'f> {
    pub(super) fn call(&mut self, g: &mut Gen, c: &Call) -> R<String> {
        let h = g.p.function(c.f);
        if let Tail::Loop { through } = c.tail {
            if self.closure_depth > 0 {
                return Err("a self tail call inside a closure".into());
            }
            let mut sets = String::new();
            let mut tmps = Vec::new();
            for (q, a) in h.params.iter().zip(&c.args) {
                if q.kind == ParamKind::Fn {
                    if through || *a == Atom::Local(q.local) {
                        continue;
                    }
                    let v = self.made_arg(g, a)?;
                    let t = self.fresh("a");
                    writeln!(sets, "let {t} = rt::FnArg::Made({v});").unwrap();
                    tmps.push((q.local, t));
                    continue;
                }
                if pass_of(q) == Pass::Ref {
                    if self.resolve(a) != Atom::Local(q.local) {
                        return Err(format!("a self tail call gives the borrowed parameter {} another value", self.name(q.local)));
                    }
                    continue;
                }
                let v = self.read(g, a)?;
                let t = self.fresh("a");
                writeln!(sets, "let {t} = {v};").unwrap();
                tmps.push((q.local, t));
            }
            match h.input {
                Some(l) if input_pass(h) == Pass::Ref => {
                    if self.resolve(&c.input) != Atom::Local(l) {
                        return Err(format!("a self tail call gives the borrowed input {} another value", self.name(l)));
                    }
                }
                Some(l) => {
                    let v = self.read(g, &c.input)?;
                    let t = self.fresh("a");
                    writeln!(sets, "let {t} = {v};").unwrap();
                    tmps.push((l, t));
                }
                None => {}
            }
            for (l, t) in tmps {
                writeln!(sets, "{} = {t};", self.name(l)).unwrap();
            }
            for guard in self.guards.iter().rev() {
                writeln!(sets, "{guard}.hand_over();").unwrap();
            }
            return Ok(format!("{{\n{sets}continue 'top\n}}"));
        }
        let mut args = Vec::new();
        let erase = self.me.is_some_and(|me| g.cycles[me as usize].contains(&c.f));
        for (q, a) in h.params.iter().zip(&c.args) {
            args.push(match pass_of(q) {
                Pass::Fn => self.fn_arg(g, a, erase)?,
                Pass::Value => self.read(g, a)?,
                Pass::Ref => self.refer(g, a)?,
            });
        }
        if h.input.is_some() {
            args.push(match input_pass(h) {
                Pass::Ref => self.refer(g, &c.input)?,
                _ => self.read(g, &c.input)?,
            });
        }
        let mut e = format!("f{}({CX_ARG}{}{CX_ARG}{})", c.f, c.f, args.join(", "));
        let short = tenon_lang::ir::short_name(h.name);
        for _ in 0..c.depth {
            let cx = self.cx();
            e = format!("rt::deeper({cx}, {short:?}, || {e})");
        }
        Ok(format!("{e}?"))
    }

    // Built-ins.

    pub(super) fn builtin(&mut self, g: &mut Gen, b: &BuiltinCall, ty: &Ty) -> R<String> {
        self.host_call(g, b, &b.args, b.last.clone().map(HostLast::Atom), ty)
    }

    /// A call of a host function, its declaration telling each argument's kind: `args` its
    /// arguments before the last, `last` the last's value, `ty` the type of its result (`Nothing`
    /// where it is not read). The Rust code fits any Rust signature the language takes for the
    /// declaration: the context first or not, a `Result` or not, a value as the Rust type the
    /// function takes (`rt::Pass`, `rt::Back`).
    pub(super) fn host_call(&mut self, g: &mut Gen, b: &BuiltinCall, args: &[Atom], last: Option<HostLast>, ty: &Ty) -> R<String> {
        let host = b.callee.host.as_ref().ok_or_else(|| format!("the built-in {} without a Rust function", b.callee.name))?;
        let sig = declared(&b.callee).ok_or_else(|| format!("the built-in {} without a declaration", b.callee.name))?;
        if host.sig.is_none() {
            check_library(b.callee.name, sig)?;
        }
        let path = host.path;
        let mut given = Vec::new();
        let mut tails: Vec<(usize, Atom)> = Vec::new();
        let mut mutable = false;
        let mut many: Option<(usize, Vec<String>)> = None;
        let (args, last) = match last {
            Some(HostLast::Atom(a)) if sig.last.is_none() => ([args, std::slice::from_ref(&a)].concat(), None),
            l => (args.to_vec(), l),
        };
        let each = sig.each();
        for (v, tr) in sig.wheres.iter().filter(|(v, _)| Some(*v) != each) {
            let t = b.types.get(*v as usize).ok_or_else(|| format!("{} without the type of its constraint", b.callee.name))?;
            given.push(format!("&{}", g.dict_type(tr.full_name(), t)?));
        }
        for (k, a) in args.iter().enumerate() {
            let p = sig.param(k).ok_or_else(|| format!("{} takes no argument {k}", b.callee.name))?;
            mutable |= p.mutable;
            let e = self.host_arg(g, b, sig, k, p, a, &mut tails)?;
            match p.rep {
                ParamRep::Many => match &mut many {
                    Some((_, es)) => es.push(e),
                    None => many = Some((given.len(), vec![e])),
                },
                _ => given.push(e),
            }
        }
        if let Some(p) = sig.params.iter().find(|p| p.rep == ParamRep::Many) {
            let (at, es) = many.take().unwrap_or((given.len(), Vec::new()));
            let e = match &p.ty {
                Ty::Fn(..) => {
                    let mut known = true;
                    let t = p.ty.map_vars(&mut |v| b.types.get(v as usize).cloned().unwrap_or_else(|| {
                        known = false;
                        Ty::Var(v)
                    }));
                    if !known {
                        return Err(format!("{} without the types of its parameter {}", b.callee.name, p.name));
                    }
                    let (pa, pr) = g.fn_parts(&t)?;
                    let obj = format!("dyn tenon_lang::Step<{pa}, {pr}>");
                    match &es[..] {
                        [e] => format!("std::slice::from_ref({e})"),
                        _ => {
                            let es: Vec<String> = es.iter().map(|e| format!("{e} as &{obj}")).collect();
                            format!("&[{}] as &[&{obj}]", es.join(", "))
                        }
                    }
                }
                _ => format!("&[{}][..]", es.join(", ")),
            };
            given.insert(at, e);
        }
        if let Some(l) = last {
            let k = args.len();
            let e = match l {
                HostLast::Atom(a) => {
                    let p = sig.last.as_ref().ok_or_else(|| format!("{} takes no last argument", b.callee.name))?;
                    mutable |= p.mutable;
                    self.host_arg(g, b, sig, k, p, &a, &mut tails)?
                }
                HostLast::Expr(v, vt) => {
                    let p = sig.last.as_ref().or_else(|| sig.param(k)).ok_or_else(|| format!("{} takes no last argument", b.callee.name))?;
                    mutable |= p.mutable;
                    let e = match p.ty {
                        Ty::Var(_) => v,
                        _ if p.mutable => mutable_arg(&v, mut_index(sig, p), b.callee.name),
                        _ if holds_rc(&p.ty) => self::given(&v, b.callee.name),
                        _ if b.host_param(k).is_some_and(|h| !h.borrowed && h.shape == Shape::Any) => v,
                        _ => pass_expr(&p.ty, b.host_param(k).filter(|h| !h.borrowed).map(|h| &h.shape), &vt, &format!("&{v}"), b.callee.name, host.sig.is_none()),
                    };
                    match (p.mutable, p.rust) {
                        (false, Some(t)) => format!("rt::arg_as::<{t}>({e})"),
                        _ => e,
                    }
                }
            };
            given.push(e);
        }
        let call = match sig.params.iter().chain(&sig.last).any(|p| p.closure) {
            true => closures_call(&path, b.callee.name, &given),
            false => self.host_expr(&path, b.callee.name, host.sig.as_ref(), &given),
        };
        if mutable {
            return Ok(mutable_call(sig, ty, &call, b.callee.name));
        }
        if sig.params.iter().any(|p| p.tail) {
            let mut arms = String::new();
            for (k, a) in tails {
                let body = match a {
                    Atom::Local(l) if self.inline_tail.contains_key(&l) => {
                        let c = self.inline_tail[&l];
                        self.inline_body(g, c, "x")?
                    }
                    a => format!("{}?", self.call_fn(&a, "x")?),
                };
                writeln!(arms, "{k} => {body},").unwrap();
            }
            return Ok(format!("{{ let (k, x) = rt::tail_parts({call}); match k {{\n{arms}_ => unreachable!(\"a @tail parameter\"),\n}} }}"));
        }
        if *ty == Ty::Nothing || has_vars(&sig.result) {
            return Ok(call);
        }
        Ok(match host.sig {
            None => out_expr(ty, &call, b.callee.name),
            Some(_) => back_expr(ty, &call),
        })
    }

    /// The call of the host function `name` at `path` on the Rust expressions `args`: given the
    /// context where it takes one or its signature is not known (`rt::host`), else called directly.
    fn host_expr(&mut self, path: &str, name: Full, sig: Option<&HostSig>, args: &[String]) -> String {
        let name = name.to_string();
        if sig.is_some_and(|s| !s.takes_cx) {
            return format!("rt::wrap({path}({})).ok({name:?})?", args.join(", "));
        }
        let cx = self.cx();
        let tuple = match args.len() {
            1 => format!("({},)", args[0]),
            _ => format!("({})", args.join(", ")),
        };
        format!("rt::wrap(rt::host({cx}, {path}, {tuple})).ok({name:?})?")
    }

    /// Argument `k` of the host function `b` declared `sig`, `a`, for its declared parameter `p`:
    /// a `@tail` parameter's number (its closure called after, `tails`), a function as an
    /// `rt::StepFn` (a `Step`, or a `Cond` where it gives a word, as the host function takes
    /// it), a value of a parameter whose arguments each have a type of their own with its
    /// dictionary (`tenon_lang::Apply`), any other value as `value_arg` passes it, made the Rust
    /// type of its `@rust` where it has one.
    #[allow(clippy::too_many_arguments)]
    fn host_arg(&mut self, g: &mut Gen, b: &BuiltinCall, sig: &tenon_lang::Sig, k: usize, p: &tenon_lang::Param, a: &Atom, tails: &mut Vec<(usize, Atom)>) -> R<String> {
        if let Ty::Var(v) = p.ty
            && p.rep == ParamRep::Many
            && sig.each() == Some(v)
        {
            let (_, tr) = sig.wheres.iter().find(|(w, _)| *w == v).ok_or_else(|| format!("{} without the constraint of its arguments", b.callee.name))?;
            let (n, r) = g.apply_type(tr.full_name(), &self.atom_ty(a))?;
            let x = self.refer(g, a)?;
            return Ok(format!("&{n}({x}) as &dyn tenon_lang::Apply<{r}>"));
        }
        if p.tail {
            let (pa, _) = g.fn_parts(&self.atom_ty(a))?;
            tails.push((k, a.clone()));
            return Ok(format!("rt::tail_param::<{pa}>({k})"));
        }
        if p.closure {
            return self.closure_arg(g, a, b.callee.name);
        }
        if p.mutable {
            return Ok(mutable_arg(&self.read(g, a)?, mut_index(sig, p), b.callee.name));
        }
        if let Ty::Fn(..) = &p.ty {
            let t = self.atom_ty(a);
            let (pa, pr) = g.fn_parts(&t)?;
            let id = self.id_of(a)?;
            let name = self.name_of(g, a)?;
            let cond = b.host_param(k).is_some_and(|h| matches!(h.shape, Shape::Cond(_)));
            if let Atom::Local(l) = a
                && cond
                && self.repr[*l as usize] == Repr::ByRef
                && self.lends_param(*l)
            {
                let n = self.name(*l);
                return Ok(format!("&rt::CondFn(|cx: &Cx, x: &{pa}| -> Result<{pr}, Error> {{ {n}(cx, x) }}, {id}, |_: &Cx| {name})"));
            }
            self.closure_depth += 1;
            let call = self.call_fn(a, "x");
            self.closure_depth -= 1;
            let call = call?;
            return Ok(format!("&rt::StepFn(|cx: &Cx, x: {pa}| -> Result<{pr}, Error> {{ {call} }}, {id}, |_: &Cx| {name})"));
        }
        let e = self.value_arg(g, b, k, p, a)?;
        Ok(match p.rust {
            Some(t) => format!("rt::arg_as::<{t}>({e})"),
            None => e,
        })
    }

    /// The value argument `a` of the host function `b` for its parameter `p`, argument `k`: of a
    /// type variable as it is, else passed as the Rust type the function takes.
    fn value_arg(&mut self, g: &mut Gen, b: &BuiltinCall, k: usize, p: &tenon_lang::Param, a: &Atom) -> R<String> {
        if let Ty::Var(_) = p.ty {
            return self.read(g, a);
        }
        if holds_rc(&p.ty) {
            return Ok(given(&self.read(g, a)?, b.callee.name));
        }
        let moved = matches!(a, Atom::Local(l) if self.moves.contains(l) && self.repr[*l as usize] == Repr::Plain);
        let h = b.host_param(k);
        if h.is_some_and(|h| !h.borrowed && (moved && h.takes || h.shape == Shape::Any)) {
            return self.read(g, a);
        }
        let deep = b.callee.host.as_ref().is_some_and(|h| h.sig.is_none());
        let shape = h.filter(|h| !h.borrowed).map(|h| &h.shape);
        Ok(pass_expr(&p.ty, shape, &self.atom_ty(a), &self.refer(g, a)?, b.callee.name, deep))
    }

    /// The function argument `a` of the `@closure` parameter of the Rust library function of
    /// `name`: a Rust closure, written where the function takes it so rustc reads the types of
    /// its parameters from the function's, that makes its arguments compiled values (`rt::Out`),
    /// runs `a`, and gives its result as the Rust type the function wants (`rt::Pass`,
    /// `rt::Given`); where `a` fails, `rt::fail` unwinds to the `rt::caught` around the call.
    fn closure_arg(&mut self, g: &mut Gen, a: &Atom, name: Full) -> R<String> {
        let t = self.atom_ty(a);
        let (ps, r) = t.params_of();
        let (n, holds) = (ps.len(), holds_rc(r));
        let (pa, _) = g.fn_parts(&t)?;
        let ys: Vec<String> = (0..n).map(|j| format!("y{j}")).collect();
        let outs: Vec<String> = ys.iter().map(|y| format!("rt::Out::out({y})")).collect();
        let x = match n {
            1 => outs[0].clone(),
            _ => tuple_of(&outs, joined),
        };
        let call = self.call_fn(a, "x")?;
        let back = match holds {
            true => format!("match rt::Given::given(v, &mut Default::default(), {:?}) {{ Ok(v) => v, Err(e) => rt::fail(e) }}", name.to_string()),
            false => "rt::Pass::pass(&v, &mut Default::default())".to_string(),
        };
        Ok(format!("|{}| {{ let x: {pa} = {x}; match {call} {{ Ok(v) => {back}, Err(e) => rt::fail(e) }} }}", ys.join(", ")))
    }

    /// The function value of the function argument `a` a self tail call gives: what it reads of
    /// this round kept with it, as the round that made it lasts while the call does.
    fn made_arg(&mut self, g: &mut Gen, a: &Atom) -> R<String> {
        let l = local(a)?;
        let n = self.name(l);
        match self.repr[l as usize] {
            Repr::FnVal | Repr::RefCell | Repr::FnRef | Repr::FnArg => Ok(self.frozen(l)),
            _ => {
                let c = *self.all.get(&l).ok_or_else(|| format!("the function argument {n} held as {:?}", self.repr[l as usize]))?;
                let env = self.envs.get(&l).ok_or_else(|| format!("the function argument {n} held as {:?}", self.repr[l as usize]))?;
                let name = g.text(&c.name);
                self.frozen_value(g, l, c, env, &name, true)
            }
        }
    }

    /// The body of the closure `c` in place, its parameter the value of the Rust expression `x`.
    fn inline_body(&mut self, g: &mut Gen, c: &'f Closure, x: &str) -> R<String> {
        self.declared.push([]);
        let mut pre = String::new();
        if let [p] = c.params[..] {
            self.bind(g, p, x, &mut pre)?;
        }
        let r = self.block_parts(g, &c.body);
        let head = self.declared.take_head();
        self.declared.pop();
        let (stmts, ret) = r?;
        Ok(format!("{{\n{head}{pre}{stmts}{ret}\n}}"))
    }

    // Methods, case.

    pub(super) fn method(&mut self, g: &mut Gen, m: &MethodCall, ty: &Ty) -> R<String> {
        let given: Vec<&Atom> = m.args.iter().chain(&m.last).collect();
        if let DictExpr::Impl { imp, subs, .. } = &m.dict
            && subs.is_empty()
            && let Some(MethodImpl::Extern(full)) = g.p.impls.get(*imp as usize).and_then(|i| i.methods.get(m.index))
        {
            let path = tenon_lang::ir::extern_path(*full).ok_or_else(|| format!("the method {full} without a Rust path"))?;
            let sig = tenon_lang::ir::extern_sig(*full);
            let mut args = Vec::new();
            for a in &given {
                let t = self.atom_ty(a);
                args.push(match holds_rc(&t) {
                    true => self::given(&self.read(g, a)?, *full),
                    false => pass_expr(&t, None, &t, &self.refer(g, a)?, *full, sig.is_none()),
                });
            }
            let call = self.host_expr(&path, *full, sig.as_ref(), &args);
            return Ok(match (*ty == Ty::Nothing, &sig) {
                (true, _) => call,
                (false, None) => out_expr(ty, &call, *full),
                (false, Some(_)) => back_expr(ty, &call),
            });
        }
        let t = self.atom_ty(given[0]);
        let cx = self.cx();
        let Some(r) = role_of(m.tr) else { return Err(format!("the method {} {} of {}", m.tr, m.method, ty_text(&t))) };
        let d = g.dict_fn(Dm::of(r, m.index), &t)?;
        Ok(match r {
            Role::Eq | Role::Ord => format!("({d}({cx}, {}, {})? as u64)", self.refer(g, given[0])?, self.refer(g, given[1])?),
            Role::Show => format!("Arc::<str>::from({d}({cx}, {})?)", self.refer(g, given[0])?),
        })
    }
}

/// The value of the last parameter of a host function's call: a local or literal, or a Rust
/// variable of the type.
pub(super) enum HostLast {
    Atom(Atom),
    Expr(String, Ty),
}

/// The call of the Rust library function at `path` of the `extern` item `name` on the Rust
/// expressions `args`, some of them Rust closures (`@closure`): called directly, so rustc reads
/// the closures' types from the function's, inside `rt::caught`, which gives the error of a
/// closure that failed.
fn closures_call(path: &str, name: Full, args: &[String]) -> String {
    format!("rt::caught(|| rt::wrap({path}({})).ok({:?}))?", args.join(", "), name.to_string())
}

/// The argument of the `@mut` parameter `j` (counted among them) of the Rust library function of
/// `name` made of the compiled value `x`, taken: `&mut` of the Rust value `rt::Owned` makes of it
/// in `mut_argJ`, which `mutable_call` declares, so rustc reads its type from the function's
/// parameter or its `@rust`.
pub(super) fn mutable_arg(x: &str, j: usize, name: Full) -> String {
    format!("{{ mut_arg{j} = rt::Owned::owned({x}, {:?})?; &mut mut_arg{j} }}", name.to_string())
}

/// The position of the `@mut` parameter `p` among those of `sig`.
pub(super) fn mut_index(sig: &tenon_lang::Sig, p: &tenon_lang::Param) -> usize {
    sig.params.iter().chain(&sig.last).take_while(|q| !std::ptr::eq(*q, p)).filter(|q| q.mutable).count()
}

/// The call `call` of the Rust library function of the `extern` item `name` declared `sig`, which
/// has `@mut` parameters (`mutable_arg`), its result of type `ty`: the values the function left in
/// them where `sig` gives only those (the function gives `()`), else the function's result and
/// those values.
pub(super) fn mutable_call(sig: &tenon_lang::Sig, ty: &Ty, call: &str, name: Full) -> String {
    let muts: Vec<&tenon_lang::Param> = sig.params.iter().chain(&sig.last).filter(|p| p.mutable).collect();
    let mut decls = String::new();
    for (j, p) in muts.iter().enumerate() {
        match p.rust {
            Some(t) => write!(decls, "let mut mut_arg{j}: {t}; ").unwrap(),
            None => write!(decls, "let mut mut_arg{j}; ").unwrap(),
        }
    }
    let values: Vec<String> = muts.iter().enumerate().map(|(j, p)| out_expr(&p.ty, &format!("mut_arg{j}"), name)).collect();
    match (*ty == Ty::Nothing, sig.mut_values_alone()) {
        (true, _) => format!("{{ {decls}let _ = {call}; }}"),
        (false, true) if values.len() == 1 => format!("{{ {decls}let _: () = {call}; {} }}", values[0]),
        (false, true) => format!("{{ {decls}let _: () = {call}; {} }}", tuple_of(&values, bare)),
        (false, false) => {
            let Ty::Tuple(ts) = ty else { unreachable!("a result with the values of `@mut` parameters is a tuple") };
            let all: Vec<String> = std::iter::once(out_expr(&ts[0], "r", name)).chain(values).collect();
            format!("{{ {decls}let r = {call}; {} }}", tuple_of(&all, bare))
        }
    }
}

/// The value parameter of the host function `name` declared `p`, of the shape `s` where it is known
/// to take it, made of the compiled value of type `t` the reference `r` reads: at a position of a
/// tuple a value of any type (a type variable, `Shape::Any`) copied, a tuple's positions each made one, without a block, since what a
/// position borrows lives in temporaries of the call's statement; for a Rust library function
/// (`deep`), a Rust tuple of any length (`check_library`) and a value of nested shape (`nested`) made one as a whole (`rt::Deep`).
pub(super) fn pass_expr(p: &Ty, s: Option<&Shape>, t: &Ty, r: &str, name: Full, deep: bool) -> String {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| pass_expr(p, s, t, r, name, deep));
    }
    match (p, t) {
        (Ty::Tuple(ps), Ty::Tuple(ts)) => {
            let parts: Vec<String> = (0..ts.len())
                .map(|k| {
                    let at = format!("(*{r}).{}", field(k, ts.len()));
                    let s = match s {
                        Some(Shape::Tuple(ss)) => ss.get(k),
                        _ => None,
                    };
                    match &ps[k] {
                        Ty::Var(_) => format!("{at}.clone()"),
                        _ if s == Some(&Shape::Any) => format!("{at}.clone()"),
                        p if holds_rc(p) => given(&format!("{at}.clone()"), name),
                        p => pass_expr(p, s, &ts[k], &format!("&{at}"), name, deep),
                    }
                })
                .collect();
            match deep {
                true => joined(&parts),
                false => tuple_of(&parts, joined),
            }
        }
        _ if deep && nested(t) => format!("rt::Deep::deep({r}, &mut Default::default())"),
        _ => pass(r),
    }
}

/// Whether `t` is an option, or a foreign type with type arguments, of which an argument is a
/// tuple, an option or such a foreign type.
fn nested(t: &Ty) -> bool {
    let shaped = |x: &Ty| matches!(x, Ty::Tuple(_)) || matches!(x, Ty::Foreign(_, xs) if !xs.is_empty()) || x.opt_of().is_some();
    match t {
        Ty::Foreign(_, xs) => xs.iter().any(shaped),
        _ => t.opt_of().is_some_and(shaped),
    }
}

/// The value parameter of a host function made of the compiled value the reference `r` reads
/// (`rt::Pass`).
pub(super) fn pass(r: &str) -> String {
    format!("rt::Pass::pass({r}, &mut Default::default())")
}

/// A host function's argument of a type holding one held in an `Rc` (`rt::Given`), `x` the value
/// it is given, `name` the function's full name.
pub(super) fn given(x: &str, name: Full) -> String {
    format!("rt::Given::given({x}, &mut Default::default(), {:?})?", name.to_string())
}

/// The compiled value of type `t` of the host function's result `e`: a tuple's positions each
/// made one (`rt::Back`).
pub(super) fn back_expr(t: &Ty, e: &str) -> String {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| back_expr(t, e));
    }
    match t {
        Ty::Tuple(ts) => {
            let parts: Vec<String> = ts.iter().enumerate().map(|(k, x)| back_expr(x, &format!("r.{}", field(k, ts.len())))).collect();
            format!("{{ let r = {e}; {} }}", tuple_of(&parts, joined))
        }
        _ => format!("rt::Back::back({e})"),
    }
}

/// The compiled value of type `t` of the result `e` of the Rust library function of the `extern`
/// item `name` (`rt::Out`), marked with the item for the errors of the build (`rt::back_of`).
pub(super) fn out_expr(t: &Ty, e: &str, name: Full) -> String {
    format!("rt::back_of({:?}, {})", name.to_string(), out_value(t, e))
}

/// A Rust tuple of more than 12 positions is taken apart, inside a `match` that keeps the
/// temporaries it borrows.
fn out_value(t: &Ty, e: &str) -> String {
    fn long(t: &Ty) -> bool {
        matches!(t, Ty::Tuple(ts) if ts.len() > FLAT || ts.iter().any(long))
    }
    match t {
        Ty::Tuple(ts) if long(t) => {
            let parts: Vec<String> = ts.iter().enumerate().map(|(k, x)| out_value(x, &format!("r.{k}"))).collect();
            format!("match {e} {{ r => {} }}", tuple_of(&parts, joined))
        }
        _ => format!("rt::Out::out({e})"),
    }
}

/// The error of the `extern` item `name` declared `sig` of a Rust library whose function takes or
/// gives a tuple of more than 12 positions where only one as a whole is converted: inside a list,
/// an option or another library type, as a value of a `@closure` function or a `@mut` parameter.
pub(super) fn check_library(name: Full, sig: &tenon_lang::Sig) -> R<()> {
    fn long(t: &Ty, apart: bool) -> Option<usize> {
        match t {
            Ty::Tuple(ts) if !apart && ts.len() > FLAT => Some(ts.len()),
            Ty::Tuple(ts) => ts.iter().find_map(|t| long(t, apart)),
            Ty::Foreign(_, ts) => ts.iter().find_map(|t| long(t, false)),
            _ => t.opt_of().and_then(|t| long(t, false)),
        }
    }
    let error = |what: String, n: usize, how: &str| Err(format!("{name}: {what} holds a tuple of {n} positions {how}, where a Rust library function has one of at most {FLAT} (tenonc.md 3.1)"));
    for p in sig.params.iter().chain(&sig.last) {
        let (found, how) = match &p.ty {
            Ty::Fn(..) if p.closure => {
                let (ps, r) = p.ty.params_of();
                (ps.iter().chain([r]).find_map(|t| long(t, false)), "in what a @closure function takes or gives")
            }
            Ty::Fn(..) => (None, ""),
            t if p.mutable => (long(t, false), "in a @mut parameter"),
            t => (long(t, true), "inside a list, an option or a library type"),
        };
        if let Some(n) = found {
            return error(format!("its parameter {}:{}", p.name, p.ty), n, how);
        }
    }
    match long(&sig.result, true) {
        Some(n) => error(format!("its result {}", sig.result), n, "inside a list, an option or a library type"),
        None => Ok(()),
    }
}

/// The Rust path of the `extern` item of full name `full`, as it declares it.
pub(super) fn host_path(full: Full) -> R<Sym> {
    extern_path(full).ok_or_else(|| format!("the built-in {full} without a Rust path"))
}

/// The declaration of the built-in `c` calls.
pub(super) fn declared(c: &Callee) -> Option<&'static tenon_lang::Sig> {
    c.id.map(|i| &tenon_lang::installed().builtins()[i].sig)
}
