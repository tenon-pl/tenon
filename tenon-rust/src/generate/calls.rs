use std::fmt::Write;
use tenon_lang::{Full, Sym};
use tenon_lang::ir::*;
use super::{R, Gen, Repr, Pass, pass_of, input_pass, CX_ARG};
use super::types::{has_vars, params_of};
use super::dicts::Dm;
use super::body::{Fc, local};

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
        let short = short_name(&h.name);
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
                    let cond = host.sig.as_ref().is_some_and(|h| h.params.iter().any(|q| matches!(&q.shape, Shape::Many(s) if matches!(**s, Shape::Cond(_)))));
                    let obj = match cond {
                        true => format!("dyn tenon_lang::Cond<{pa}>"),
                        false => format!("dyn tenon_lang::Step<{pa}, {pr}>"),
                    };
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
                    match p.ty {
                        Ty::Var(_) => v,
                        _ => {
                            let rt = g.rty(&vt)?;
                            pass(&format!("&{{ let v: {rt} = {v}; v }}"))
                        }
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
                        let ty = self.f.local(l).ty.clone();
                        self.inline_body(g, c, "x", &ty)?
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
            None => out_expr(&call, b.callee.name),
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
        if p.rust.is_some() && b.callee.host.as_ref().is_some_and(|h| h.sig.is_some()) {
            return Err(format!("{}: @rust {}: its code is a host function written for the language, which takes the language's values; @rust is for a library declared by its source alone", b.callee.name, p.name));
        }
        if p.mutable {
            return Ok(mutable_arg(&self.read(g, a)?, mut_index(sig, p), b.callee.name));
        }
        if let Ty::Fn(..) = &p.ty {
            let t = self.atom_ty(a);
            let (pa, pr) = g.fn_parts(&t)?;
            let id = self.id_of(a)?;
            let cond = b.host_param(k).is_some_and(|h| matches!(&h.shape, Shape::Cond(_)) || matches!(&h.shape, Shape::Many(s) if matches!(**s, Shape::Cond(_))));
            if let Atom::Local(l) = a
                && cond
                && self.repr[*l as usize] == Repr::ByRef
                && self.lends_param(*l)
            {
                let n = self.name(*l);
                return Ok(format!("&rt::CondFn(|cx: &Cx, x: &{pa}| -> Result<{pr}, Error> {{ {n}(cx, x) }}, {id})"));
            }
            self.closure_depth += 1;
            let call = self.call_fn(a, "x");
            self.closure_depth -= 1;
            let call = call?;
            return Ok(format!("&rt::StepFn(|cx: &Cx, x: {pa}| -> Result<{pr}, Error> {{ {call} }}, {id})"));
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
        let owned = b.host_param(k).is_some_and(|h| !h.borrowed && (h.takes || h.shape == Shape::Any));
        if moved && owned {
            return self.read(g, a);
        }
        let deep = b.callee.host.as_ref().is_some_and(|h| h.sig.is_none());
        Ok(pass_expr(&self.atom_ty(a), &self.refer(g, a)?, b.callee.name, deep))
    }

    /// The function argument `a` of the `@closure` parameter of the Rust library function of
    /// `name`: a Rust closure, written where the function takes it so rustc reads the types of
    /// its parameters from the function's, that makes its arguments compiled values (`rt::Out`),
    /// runs `a`, and gives its result as the Rust type the function wants (`rt::Pass`,
    /// `rt::Given`); where `a` fails, `rt::fail` unwinds to the `rt::caught` around the call.
    fn closure_arg(&mut self, g: &mut Gen, a: &Atom, name: Full) -> R<String> {
        let t = self.atom_ty(a);
        let (ps, r) = params_of(&t);
        let (n, holds) = (ps.len(), holds_rc(r));
        let (pa, _) = g.fn_parts(&t)?;
        let ys: Vec<String> = (0..n).map(|j| format!("y{j}")).collect();
        let outs: Vec<String> = ys.iter().map(|y| format!("rt::Out::out({y})")).collect();
        let x = match n {
            1 => outs[0].clone(),
            _ => format!("({},)", outs.join(", ")),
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
            Repr::FnVal => Ok(format!("{n}.clone()")),
            Repr::FnRef | Repr::FnArg => Ok(format!("{n}.freeze()")),
            _ => {
                let c = *self.all.get(&l).ok_or_else(|| format!("the function argument {n} held as {:?}", self.repr[l as usize]))?;
                let env = self.envs.get(&l).ok_or_else(|| format!("the function argument {n} held as {:?}", self.repr[l as usize]))?;
                let name = g.text(&c.name);
                self.frozen_value(g, l, c, env, &name, true)
            }
        }
    }

    /// The body of the closure `c` in place, its parameter the value of the Rust expression `x`.
    fn inline_body(&mut self, g: &mut Gen, c: &'f Closure, x: &str, ty: &Ty) -> R<String> {
        self.declared.push([]);
        let mut pre = String::new();
        if let [p] = c.params[..] {
            self.bind(g, p, x, &mut pre)?;
        }
        let r = self.block_parts(g, &c.body);
        let conv = match (&c.out, &r) {
            (Some(conv), Ok((_, ret))) => Some(self.conv_expr(g, conv, &format!("{{ {ret} }}"), &self.atom_ty(&c.body.ret), params_of(ty).1)),
            _ => None,
        };
        let head = self.declared.take_head();
        self.declared.pop();
        let (stmts, ret) = r?;
        let ret = match conv {
            Some(e) => e?,
            None => ret,
        };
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
                    false => pass_expr(&t, &self.refer(g, a)?, *full, sig.is_none()),
                });
            }
            let call = self.host_expr(&path, *full, sig.as_ref(), &args);
            return Ok(match (*ty == Ty::Nothing, &sig) {
                (true, _) => call,
                (false, None) => out_expr(&call, *full),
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
/// expression of the type.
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
    let back = |e: &str| format!("rt::back_of({:?}, rt::Out::out({e}))", name.to_string());
    let muts: Vec<&tenon_lang::Param> = sig.params.iter().chain(&sig.last).filter(|p| p.mutable).collect();
    let mut decls = String::new();
    for (j, p) in muts.iter().enumerate() {
        match p.rust {
            Some(t) => write!(decls, "let mut mut_arg{j}: {t}; ").unwrap(),
            None => write!(decls, "let mut mut_arg{j}; ").unwrap(),
        }
    }
    let values: Vec<String> = (0..muts.len()).map(|j| back(&format!("mut_arg{j}"))).collect();
    match (*ty == Ty::Nothing, sig.mut_values_alone()) {
        (true, _) => format!("{{ {decls}let _ = {call}; }}"),
        (false, true) if values.len() == 1 => format!("{{ {decls}let _: () = {call}; {} }}", values[0]),
        (false, true) => format!("{{ {decls}let _: () = {call}; ({}) }}", values.join(", ")),
        (false, false) => format!("{{ {decls}let r = {call}; ({}, {}) }}", back("r"), values.join(", ")),
    }
}

/// The value parameter of the host function `name` made of the compiled value of type `t` the
/// reference `r` reads: a tuple's positions each made one, without a block, since what a
/// position borrows lives in temporaries of the call's statement; for a Rust library function
/// (`deep`), a value of nested shape (`nested`) made one as a whole (`rt::Deep`).
pub(super) fn pass_expr(t: &Ty, r: &str, name: Full, deep: bool) -> String {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| pass_expr(t, r, name, deep));
    }
    match t {
        Ty::Tuple(ts) => {
            let parts: Vec<String> = (0..ts.len())
                .map(|k| match holds_rc(&ts[k]) {
                    true => given(&format!("(*{r}).{k}.clone()"), name),
                    false => pass_expr(&ts[k], &format!("&(*{r}).{k}"), name, deep),
                })
                .collect();
            format!("({},)", parts.join(", "))
        }
        Ty::Returned(x) => pass_expr(x, r, name, deep),
        _ if deep && nested(t) => format!("rt::Deep::deep({r}, &mut Default::default())"),
        _ => pass(r),
    }
}

/// Whether `t` is an option, or a foreign type with type arguments, of which an argument is a
/// tuple, an option or such a foreign type.
fn nested(t: &Ty) -> bool {
    let shaped = |x: &Ty| matches!(x, Ty::Tuple(_) | Ty::Returned(_)) || matches!(x, Ty::Foreign(_, xs) if !xs.is_empty()) || x.opt_of().is_some();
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
            let parts: Vec<String> = ts.iter().enumerate().map(|(k, x)| back_expr(x, &format!("r.{k}"))).collect();
            format!("{{ let r = {e}; ({},) }}", parts.join(", "))
        }
        Ty::Returned(x) => back_expr(x, e),
        _ => format!("rt::Back::back({e})"),
    }
}

/// The compiled value of the result `e` of the Rust library function of the `extern` item `name`
/// (`rt::Out`), marked with the item for the errors of the build (`rt::back_of`).
pub(super) fn out_expr(e: &str, name: Full) -> String {
    format!("rt::back_of({:?}, rt::Out::out({e}))", name.to_string())
}

/// The Rust path of the `extern` item of full name `full`, as it declares it.
pub(super) fn host_path(full: Full) -> R<Sym> {
    extern_path(full).ok_or_else(|| format!("the built-in {full} without a Rust path"))
}

/// The declaration of the built-in `c` calls.
pub(super) fn declared(c: &Callee) -> Option<&'static tenon_lang::Sig> {
    c.id.map(|i| &tenon_lang::installed().builtins()[i].sig)
}

/// The name of a function as the depth error writes it: its definition's own name.
pub(super) fn short_name(full: &str) -> &str {
    let full = full.trim_end_matches(" (role)");
    full.rsplit('.').next().unwrap_or(full)
}
