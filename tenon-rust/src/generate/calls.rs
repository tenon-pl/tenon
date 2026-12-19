use std::fmt::Write;
use tenon_lang::{Full, Sym};
use tenon_lang::ir::*;
use super::{R, Gen, Repr, Pass, pass_of, input_pass, CX_ARG};
use super::convert::{argument, lent_rc, same, take, told, whole};
use super::types::{Way, has_vars, is_text, open, sum_of};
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
                    match self.cut.piece {
                        Some(_) => writeln!(sets, "let {t} = {v};").unwrap(),
                        None => writeln!(sets, "let {t} = rt::FnArg::Made({v});").unwrap(),
                    }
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
            if self.cut.piece.is_some() {
                let mut parts = Vec::new();
                for (l, f) in self.slots(g)? {
                    let t = tmps.iter().find(|(x, _)| *x == l).map(|(_, t)| t.clone());
                    parts.push(match (f, t) {
                        (Some(_), Some(t)) => format!("Some({t})"),
                        (Some(_), None) => "None".into(),
                        (None, t) => t.ok_or("a self tail call without a value parameter's argument")?,
                    });
                }
                for guard in self.guards.iter().rev() {
                    writeln!(sets, "{guard}.hand_over();").unwrap();
                }
                self.cut.again = true;
                return Ok(format!("{{\n{sets}return Ok(rt::Next::Again({}));\n}}", super::cut::tuple(&parts)));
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
        // The caller holds the context wherever a function it calls may take it (`Gen::settle`).
        self.cx();
        Ok(format!("f{}({CX_ARG}{}{CX_ARG}{})?", c.f, c.f, args.join(", ")))
    }

    // Built-ins.

    pub(super) fn builtin(&mut self, g: &mut Gen, b: &BuiltinCall, ty: &Ty) -> R<String> {
        let site = self.site();
        self.host_call(g, b, &b.args, b.last.clone().map(HostLast::Atom), ty, site)
    }

    /// A call of a host function, its declaration telling each argument's kind: `args` its
    /// arguments before the last, `last` the last's value, `ty` the type of its result (`Nothing`
    /// where it is not read), `site` where the call is written, which the error of an `@at`
    /// function takes (`rt::at`). The Rust code fits any Rust signature the language takes for
    /// the declaration: the context first or not, a `Result` or not, a value as the Rust type the
    /// function takes (`rt::Pass`, `rt::Back`).
    pub(super) fn host_call(&mut self, g: &mut Gen, b: &BuiltinCall, args: &[Atom], last: Option<HostLast>, ty: &Ty, site: Option<String>) -> R<String> {
        let host = b.callee.host.as_ref().ok_or_else(|| format!("the built-in {} without a Rust function", b.callee.name))?;
        let sig = declared(&b.callee).ok_or_else(|| format!("the built-in {} without a declaration", b.callee.name))?;
        let own = of_host(b.callee.name);
        if host.sig.is_none() && !own {
            check_library(b.callee.name, sig)?;
        }
        let path = host.path;
        let mut given = Vec::new();
        let mut tails: Vec<(usize, Atom)> = Vec::new();
        let mut mutable = false;
        let mut coerced = if host.sig.is_none() { reads_types(sig) } else { has_coerced(sig) };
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
                    let (pa, pr) = match step_shapes(many_param(b), &t) {
                        Some((sa, x, sb, y)) => (g.shape_ty(sa, &x)?, g.shape_ty(sb, y)?),
                        None => g.fn_parts(&t)?,
                    };
                    let obj = format!("dyn tenon_lang::Step<{pa}, {pr}>");
                    match &es[..] {
                        [e] if host.sig.is_none() => {
                            coerced = true;
                            format!("&[{e}]")
                        }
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
                        Ty::Var(_) if !b.host_param(k).is_some_and(|h| matches!(h.shape, Shape::Ref(_))) => v,
                        _ if p.mutable => mutable_arg(g, sig, p, &vt, &v, b.callee.name)?,
                        _ => match b.host_param(k).map(|h| &h.shape) {
                            Some(s) if lent_rc(s, &vt) => self::given(&v, b.callee.name),
                            Some(_) if told(&p.ty, &sig.wheres) => pass(&format!("&{v}")),
                            Some(s) if whole(s, &vt) => v,
                            Some(s) => argument(s, &vt, &format!("&{v}"), b.callee.name),
                            None if holds_rc(&p.ty) => given_of(g, &p.ty, &vt, &v, b.callee.name)?,
                            None => pass_expr(g, &p.ty, &vt, &format!("&{v}"), b.callee.name, own, typed_by_function(p))?,
                        },
                    };
                    match (p.mutable, p.rust) {
                        (false, Some(t)) => format!("rt::arg_as::<{t}>({e})"),
                        _ => e,
                    }
                }
            };
            given.push(e);
        }
        let site = site.filter(|_| sig.at);
        let full = match ty {
            // Nothing reads the result, whose type still says whether an `Err` ends the run.
            Ty::Nothing => sig.result.map_vars(&mut |v| b.types.get(v as usize).cloned().unwrap_or(Ty::Var(v))),
            t => t.clone(),
        };
        let wrap = wrap_of(&gives(sig, &full), own || host.sig.is_some());
        let call = match sig.params.iter().chain(&sig.last).any(|p| p.closure) {
            true => closures_call(&path, b.callee.name, &given, &wrap, site.as_deref()),
            false => self.host_expr(&path, b.callee.name, host.sig.as_ref(), &given, &wrap, coerced, site.as_deref()),
        };
        if mutable {
            return mutable_call(g, sig, ty, &call, b.callee.name);
        }
        if sig.params.iter().any(|p| p.tail) {
            let mut arms = String::new();
            for (k, a) in tails {
                let (pa, _) = g.fn_parts(&self.atom_ty(&a))?;
                let x = match tail_shape(b.host_param(k), &self.atom_ty(&a)) {
                    Some((s, x)) => Some(g.give(s, &x, "x")?),
                    None => None,
                };
                let body = match a {
                    Atom::Local(l) if self.inline_tail.contains_key(&l) => {
                        let c = self.inline_tail[&l];
                        self.inline_body(g, c, "x")?
                    }
                    a => format!("{}?", self.call_fn(&a, "x")?),
                };
                match x {
                    Some(x) => writeln!(arms, "{k} => {{ let x: {pa} = {x}; {body} }}").unwrap(),
                    None => writeln!(arms, "{k} => {body},").unwrap(),
                }
            }
            return Ok(format!("{{ let (k, x) = rt::tail_parts({call}); match k {{\n{arms}_ => unreachable!(\"a @tail parameter\"),\n}} }}"));
        }
        let vars = has_vars(&sig.result);
        if *ty == Ty::Nothing || vars && host.sig.as_ref().is_some_and(|s| same(&s.result, ty)) {
            return Ok(call);
        }
        match &host.sig {
            None if vars => match sig.result.result_of() {
                Some(_) => Ok(format!("rt::back_of({:?}, {})", b.callee.name.to_string(), out_halves(g, &sig.result, ty, &call, own)?)),
                None => Ok(call),
            },
            None => out_expr(g, ty, &call, b.callee.name),
            Some(s) => g.result(&s.result, ty, &call, vars),
        }
    }

    /// The call of the host function `name` at `path` on the Rust expressions `args`: given the
    /// context where it takes one or its signature is not known (`rt::host`), else called directly;
    /// what it gives read by `wrap` (`wrap_of`), its error at `site` where it has one (`placed`).
    #[allow(clippy::too_many_arguments)]
    fn host_expr(&mut self, path: &str, name: Full, sig: Option<&HostSig>, args: &[String], wrap: &str, coerced: bool, site: Option<&str>) -> String {
        let name = name.to_string();
        if sig.is_some_and(|s| !s.takes_cx) {
            return format!("{}?", placed(site, &format!("{wrap}({path}({})).ok({name:?})", args.join(", "))));
        }
        let cx = self.cx();
        format!("{}?", placed(site, &format!("{wrap}({}).ok({name:?})", on_host(cx, path, args, coerced))))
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
            let given = match b.host_param(k).map(|h| &h.shape) {
                Some(Shape::Many(s)) => match &**s {
                    Shape::Apply(r) => Some(&**r),
                    _ => None,
                },
                _ => None,
            };
            let (n, r) = g.apply_type(tr.full_name(), &self.atom_ty(a), given)?;
            let x = self.refer(g, a)?;
            return Ok(format!("&{n}({x}) as &dyn tenon_lang::Apply<{r}>"));
        }
        if p.tail {
            let t = self.atom_ty(a);
            let pa = match tail_shape(b.host_param(k), &t) {
                Some((s, x)) => g.shape_ty(s, &x)?,
                None => g.fn_parts(&t)?.0,
            };
            tails.push((k, a.clone()));
            return Ok(format!("rt::tail_param::<{pa}>({k})"));
        }
        if p.closure {
            return self.closure_arg(g, &p.ty, a, b.callee.name);
        }
        if p.mutable {
            let x = self.read(g, a)?;
            return mutable_arg(g, sig, p, &self.atom_ty(a), &x, b.callee.name);
        }
        if let Ty::Fn(..) = &p.ty {
            let t = self.atom_ty(a);
            let (pa, pr) = g.fn_parts(&t)?;
            let id = self.id_of(a)?;
            let name = self.name_of(g, a)?;
            let erased = matches!(a, Atom::Local(l) if g.erased.contains(&(self.me, *l)));
            let (open, close) = match erased {
                true => ("&(", format!(") as &dyn Fn(&Cx, {pa}) -> Result<{pr}, Error>")),
                false => ("", String::new()),
            };
            let (nopen, nclose) = match erased {
                true => ("&(", ") as &dyn Fn(&Cx) -> &'static str"),
                false => ("", ""),
            };
            if let Some((sa, x, sb, y)) = step_shapes(b.host_param(k), &t) {
                self.closure_depth += 1;
                let call = self.call_fn(a, "x");
                self.closure_depth -= 1;
                let (call, ha, hb) = (call?, g.shape_ty(sa, &x)?, g.shape_ty(sb, y)?);
                let (x, v) = (g.give(sa, &x, "x")?, if same(sb, y) { "v".to_string() } else { take(sb, y, "&v") });
                let close = match erased {
                    true => format!(") as &dyn Fn(&Cx, {ha}) -> Result<{hb}, Error>"),
                    false => String::new(),
                };
                return Ok(format!("&rt::StepFn({open}|cx: &Cx, x: {ha}| -> Result<{hb}, Error> {{ let x: {pa} = {x}; let v: Result<{pr}, Error> = {{ {call} }}; v.map(|v| {v}) }}{close}, {id}, {nopen}|_: &Cx| {name}{nclose})"));
            }
            let cond = b.host_param(k).is_some_and(|h| matches!(h.shape, Shape::Cond(_)));
            if let Atom::Local(l) = a
                && cond
                && self.repr[*l as usize] == Repr::ByRef
                && self.lends_param(*l)
            {
                let n = self.name(*l);
                let close = match erased {
                    true => format!(") as &dyn Fn(&Cx, &{pa}) -> Result<{pr}, Error>"),
                    false => String::new(),
                };
                return Ok(format!("&rt::CondFn({open}|cx: &Cx, x: &{pa}| -> Result<{pr}, Error> {{ {n}(cx, x) }}{close}, {id}, {nopen}|_: &Cx| {name}{nclose})"));
            }
            self.closure_depth += 1;
            let call = self.call_fn(a, "x");
            self.closure_depth -= 1;
            let call = call?;
            return Ok(format!("&rt::StepFn({open}|cx: &Cx, x: {pa}| -> Result<{pr}, Error> {{ {call} }}{close}, {id}, {nopen}|_: &Cx| {name}{nclose})"));
        }
        let e = self.value_arg(g, b, sig, k, p, a)?;
        Ok(match p.rust {
            Some(t) => format!("rt::arg_as::<{t}>({e})"),
            None => e,
        })
    }

    /// The value argument `a` of the host function `b` for its parameter `p`, argument `k`: made
    /// the Rust type of its shape where that is known; else of a type variable as it is, any other
    /// passed as the Rust type the function takes.
    fn value_arg(&mut self, g: &mut Gen, b: &BuiltinCall, sig: &tenon_lang::Sig, k: usize, p: &tenon_lang::Param, a: &Atom) -> R<String> {
        let t = self.atom_ty(a);
        if let Some(h) = b.host_param(k) {
            let moved = matches!(a, Atom::Local(l) if self.moved(*l) && self.repr[*l as usize] == Repr::Plain);
            return Ok(match &h.shape {
                s if lent_rc(s, &t) => given(&self.read(g, a)?, b.callee.name),
                s if moved && h.takes && same(s, &t) => self.read(g, a)?,
                _ if told(&p.ty, &sig.wheres) => pass(&self.refer(g, a)?),
                s if whole(s, &t) => self.read(g, a)?,
                s => argument(s, &t, &self.refer(g, a)?, b.callee.name),
            });
        }
        if let Ty::Var(_) = p.ty {
            return self.read(g, a);
        }
        if holds_rc(&p.ty) {
            let x = self.read(g, a)?;
            return given_of(g, &p.ty, &t, &x, b.callee.name);
        }
        let own = of_host(b.callee.name);
        if own && as_held(&t) {
            return self.read(g, a);
        }
        let r = self.refer(g, a)?;
        pass_expr(g, &p.ty, &t, &r, b.callee.name, own, typed_by_function(p))
    }

    /// The function argument `a` of the `@closure` parameter declared `p` of the Rust library function of
    /// `name`: a Rust closure, written where the function takes it so rustc reads the types of
    /// its parameters from the function's, that makes its arguments compiled values (`rt::Out`),
    /// runs `a`, and gives its result as the Rust type the function wants (`rt::Pass`,
    /// `rt::Given`); where `a` fails, `rt::fail` unwinds to the `rt::caught` around the call.
    fn closure_arg(&mut self, g: &mut Gen, p: &Ty, a: &Atom, name: Full) -> R<String> {
        let t = self.atom_ty(a);
        let (ps, r) = t.params_of();
        let (declared, given) = p.params_of();
        let n = ps.len();
        let (pa, _) = g.fn_parts(&t)?;
        let ys: Vec<String> = (0..n).map(|j| format!("y{j}")).collect();
        let outs = ys.iter().zip(declared.iter().zip(ps)).map(|(y, (p, t))| out_declared(g, p, t, y)).collect::<R<Vec<_>>>()?;
        let x = match n {
            1 => outs[0].clone(),
            _ => tuple_of(&outs, joined),
        };
        let call = self.call_fn(a, "x")?;
        let back = closure_gives(g, given, r, name)?;
        Ok(format!("|{}| {{ let x: {pa} = {x}; match {call} {{ Ok(v) => {back}, Err(e) => rt::fail(e) }} }}", ys.join(", ")))
    }

    /// The function value of the function argument `a` a self tail call gives: what it reads of
    /// this round kept with it, as the round that made it lasts while the call does.
    fn made_arg(&mut self, g: &mut Gen, a: &Atom) -> R<String> {
        let l = local(a)?;
        let n = self.name(l);
        if self.cut.piece.is_some()
            && let Some(env) = self.envs.get(&l)
        {
            let (c, env) = (self.all[&l], env.clone());
            let name = g.text(&c.name);
            return self.frozen_value(g, l, c, &env, &name, true);
        }
        match self.repr[l as usize] {
            Repr::FnVal | Repr::FnValRef | Repr::RefCell | Repr::FnRef | Repr::FnArg => Ok(self.frozen(l)),
            _ => {
                let c = *self.all.get(&l).ok_or_else(|| format!("the function argument {n} held as {:?}", self.repr[l as usize]))?;
                let env = self.envs.get(&l).ok_or_else(|| format!("the function argument {n} held as {:?}", self.repr[l as usize]))?.clone();
                let name = g.text(&c.name);
                self.frozen_value(g, l, c, &env, &name, true)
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
            for (k, a) in given.iter().enumerate() {
                let t = self.atom_ty(a);
                let (p, fit) = method_param(*full, k, &t);
                args.push(match sig.as_ref().and_then(|s| s.args().get(k)).map(|h| &h.shape) {
                    Some(s) if lent_rc(s, &t) => self::given(&self.read(g, a)?, *full),
                    Some(s) if whole(s, &t) => self.read(g, a)?,
                    Some(s) => argument(s, &t, &self.refer(g, a)?, *full),
                    None if holds_rc(&p) => {
                        let x = self.read(g, a)?;
                        given_of(g, &p, &t, &x, *full)?
                    }
                    None => {
                        let r = self.refer(g, a)?;
                        pass_expr(g, &p, &t, &r, *full, of_host(*full), fit)?
                    }
                });
            }
            let given = match ty {
                Ty::Nothing => extern_decl(*full).map_or(Ty::Nothing, |s| s.result.clone()),
                t => t.clone(),
            };
            let wrap = wrap_of(&given, of_host(*full) || sig.is_some());
            let call = self.host_expr(&path, *full, sig.as_ref(), &args, &wrap, sig.is_none() && method_reads_types(*full), None);
            return match (*ty == Ty::Nothing, &sig) {
                (true, _) => Ok(call),
                (false, None) => out_expr(g, ty, &call, *full),
                (false, Some(s)) => g.result(&s.result, ty, &call, true),
            };
        }
        let t = self.atom_ty(given[0]);
        let cx = self.cx();
        let Some(r) = role_of(m.tr) else { return Err(format!("the method {} {} of {}", m.tr, m.method, ty_text(&t))) };
        let d = g.dict_fn(Dm::of(r, m.index), &t)?;
        Ok(match r {
            Role::Eq | Role::Ord => {
                let (a, b) = (self.refer(g, given[0])?, self.refer(g, given[1])?);
                g.truth(ty, &format!("{d}({cx}, {a}, {b})?"))?
            }
            Role::Show => format!("Arc::<str>::from({d}({cx}, {})?)", self.refer(g, given[0])?),
        })
    }
}

/// The value `v` of type `t` that a `@closure` function declared to give `p` gives, as the Rust type the
/// closure gives (`rt::Pass`, `rt::Given`), of a type with a type variable, a sum or a function `fitted`.
pub(super) fn closure_gives(g: &mut Gen, p: &Ty, t: &Ty, name: Full) -> R<String> {
    let name = name.to_string();
    let given = |make: &str| format!("match {make}(v, &mut Default::default(), {name:?}) {{ Ok(v) => v, Err(e) => rt::fail(e) }}");
    if let Some(form) = given_form(g, p, t)? {
        return Ok(given(&format!("<{form} as rt::Gives<_>>::give")));
    }
    Ok(match (holds_rc(t), open(p)) {
        (true, true) => fitted(g, p, t, None, "rt::ByPass", &given("(&&&&f).given"))?,
        (true, false) => given("rt::Given::given"),
        (false, fit) => passed(g, p, t, "&v", fit, nested(t))?,
    })
}

/// The value of the last parameter of a host function's call: a local or literal, or a Rust
/// variable of the type.
pub(super) enum HostLast {
    Atom(Atom),
    Expr(String, Ty),
}

/// What the host function's parameter `h` of a function of type `t` takes and gives, and their
/// types, where one is not the Rust type compiled code holds its values as.
fn step_shapes<'a>(h: Option<&'a HostParam>, t: &'a Ty) -> Option<(&'a Shape, Ty, &'a Shape, &'a Ty)> {
    let of = |s: &'a Shape| match s {
        Shape::Many(s) => &**s,
        s => s,
    };
    let (_, y) = t.params_of();
    let x = given_ty(t);
    let (a, b) = match of(&h?.shape) {
        Shape::Step(a, b) => (&**a, &**b),
        Shape::Cond(a) => (&**a, &Shape::Any),
        _ => return None,
    };
    (!same(a, &x) || !same(b, y)).then_some((a, x, b, y))
}

/// The parameter written `...` of the host function `b` calls, where its shapes are known.
fn many_param(b: &BuiltinCall) -> Option<&HostParam> {
    b.callee.host.as_ref()?.sig.as_ref()?.args().iter().find(|p| matches!(p.shape, Shape::Many(_)))
}

/// What the host function's `@tail` parameter `h` of a function of type `t` is called on, and its
/// type, where it is not the Rust type compiled code holds its values as.
fn tail_shape<'a>(h: Option<&'a HostParam>, t: &Ty) -> Option<(&'a Shape, Ty)> {
    let Shape::TailParam(s) = &h?.shape else { return None };
    let x = given_ty(t);
    (!same(s, &x)).then_some((&**s, x))
}

/// The type of the value a function of type `t` is given, several parameters a tuple.
fn given_ty(t: &Ty) -> Ty {
    match t {
        Ty::Fn(ps, _) if ps.len() > 1 => Ty::Tuple(ps.clone()),
        t => t.params_of().0[0].clone(),
    }
}

/// The call of the Rust function at `path` on the Rust expressions `args`, given the context `cx`
/// first where it takes one, which rustc reads from its signature. Where `coerced`, an argument
/// becomes the type of the function's parameter only by a coercion, which rustc makes where it
/// knows that type before it checks the arguments: the number of them written tells it.
pub(super) fn on_host(cx: &str, path: &str, args: &[String], coerced: bool) -> String {
    let tuple = |args: &[String]| match args {
        [one] => format!("({one},)"),
        _ => format!("({})", args.join(", ")),
    };
    let holes = match coerced {
        true => format!("::<_, {}, _>", tuple(&vec!["_".to_string(); args.len()])),
        false => String::new(),
    };
    format!("rt::host{holes}({cx}, {path}, {})", tuple(args))
}

/// Whether a Rust function may take a parameter of `sig` by a coercion (`on_host`): one written
/// `@mut @rust TYPE` as a `&mut` slice or `str`, a function it calls itself as `&dyn Step`.
fn has_coerced(sig: &tenon_lang::Sig) -> bool {
    sig.params.iter().chain(&sig.last).any(|p| p.mutable && p.rust.is_some() || matches!(p.ty, Ty::Fn(..)) && !p.tail && !p.closure)
}

/// Whether the arguments of a library function declared `sig` are to be checked by the types it takes (`on_host`):
/// where one may be coerced, or is made by what it takes (`fitted`).
pub(super) fn reads_types(sig: &tenon_lang::Sig) -> bool {
    has_coerced(sig) || sig.params.iter().chain(&sig.last).any(|p| typed_by_function(p) && !matches!(p.ty, Ty::Fn(..)) && fits(&p.ty, p.mutable))
}

/// The declared type of the parameter `k` of the `extern` method `full`, called on a value of type `t`, and whether
/// the Rust function alone tells what its argument is (`typed_by_function`).
pub(super) fn method_param(full: Full, k: usize, t: &Ty) -> (Ty, bool) {
    match extern_decl(full).and_then(|d| d.param(k)) {
        Some(p) => (p.ty.clone(), typed_by_function(p)),
        None => (t.clone(), false),
    }
}

/// `reads_types` of the declaration of the `extern` method `full`.
pub(super) fn method_reads_types(full: Full) -> bool {
    extern_decl(full).is_some_and(reads_types)
}

/// Whether the Rust function alone tells what the argument for `p` is: no `@rust`, no slice of several (`x:a...`).
pub(super) fn typed_by_function(p: &tenon_lang::Param) -> bool {
    p.rust.is_none() && p.rep != ParamRep::Many
}

/// Whether the argument for a value parameter declared `t` is made by what the Rust function takes
/// there (`fitted`): the type holds a type variable, a sum or a function (`open`). A tuple is
/// passed by position, the value of a type variable as it is, where they are not `@mut`.
fn fits(t: &Ty, mutable: bool) -> bool {
    match t {
        Ty::Tuple(ts) if !mutable => ts.iter().any(|t| fits(t, false)),
        Ty::Var(_) => mutable,
        t => open(t) && !holds_rc(t),
    }
}

/// `make`, a call of a method of `f`, the `rt::Fit` of the parameter of a Rust function at this place, for
/// a value declared `p` of type `t`: rustc reads the parameter's type from the block's, which `taken` has, where
/// the block is never left. Where nothing else fits, the value is converted as `form` says (`Gen::form`), or else
/// as `how`.
fn fitted(g: &mut Gen, p: &Ty, t: &Ty, form: Option<String>, how: &str, make: &str) -> R<String> {
    let how = form.map_or(how.to_string(), |f| format!("rt::ByParts<{f}>"));
    let (x, form) = (g.rty(t)?, g.open_form(p, t, Way::To)?);
    Ok(format!("'fit: {{ use rt::{{AsConverted as _, AsForm as _, AsHeld as _, AsParts as _, AsWhole as _, GivenForm as _, GivenHeld as _, OwnedForm as _, OwnedHeld as _}}; let f = rt::fit::<_, {x}, {form}, {how}>(); if false {{ let p = f.taken(); unreachable!(); break 'fit p }} {make} }}"))
}

/// The call of the Rust library function at `path` of the `extern` item `name` on the Rust
/// expressions `args`, some of them Rust closures (`@closure`): called directly, so rustc reads
/// the closures' types from the function's, inside `rt::caught`, which gives the error of a
/// closure that failed; what it gives read by `wrap` (`wrap_of`), its error at `site` where it has one (`placed`).
fn closures_call(path: &str, name: Full, args: &[String], wrap: &str, site: Option<&str>) -> String {
    format!("{}?", placed(site, &format!("rt::caught(|| {wrap}({path}({})).ok({:?}))", args.join(", "), name.to_string())))
}

/// What the Rust function of the declaration `sig` gives of the result of type `t`: not the values of `@mut`
/// parameters after the call, nor what its `@tail` parameters give.
pub(super) fn gives(sig: &tenon_lang::Sig, t: &Ty) -> Ty {
    match t {
        _ if sig.params.iter().any(|p| p.tail) => Ty::Nothing,
        t if !sig.params.iter().chain(&sig.last).any(|p| p.mutable) => t.clone(),
        Ty::Tuple(ts) if !sig.mut_values_alone() => ts[0].clone(),
        _ => Ty::Nothing,
    }
}

/// The function of `rt` that reads what a Rust function gives as a value of type `t` or an error of the run: of a
/// declared result, the Rust type tells whether an `Err` is the value or ends the run; `own`, that of a function
/// written for the language.
pub(super) fn wrap_of(t: &Ty, own: bool) -> String {
    let (mut depth, mut t) = (0, t);
    while let Some((a, _)) = t.result_of() {
        (depth, t) = (depth + 1, a);
    }
    match depth {
        0 => "rt::wrap".into(),
        _ if own => "rt::wrap_own".into(),
        n => format!("rt::wrap_in::<{}(){}, _>", "(".repeat(n), ",)".repeat(n)),
    }
}

/// The argument of the `@mut` parameter `p` of the Rust library function of `name` declared `sig`
/// made of the compiled value `x` of type `t`, taken: `&mut` of the Rust value `rt::Owned` makes of it
/// in `mut_argJ`, which `mutable_call` declares, so rustc reads its type from the function's
/// parameter or its `@rust`.
pub(super) fn mutable_arg(g: &mut Gen, sig: &tenon_lang::Sig, p: &tenon_lang::Param, t: &Ty, x: &str, name: Full) -> R<String> {
    let (j, name, form) = (mut_index(sig, p), name.to_string(), g.form(t, Way::To)?);
    if typed_by_function(p) && fits(&p.ty, true) {
        return fitted(g, &p.ty, t, form, "rt::ByPass", &format!("mut_arg{j} = (&&&&f).owned({x}, {name:?})?; &mut mut_arg{j}"));
    }
    let owned = match form {
        Some(form) => format!("rt::FormOwned::<{form}>::owned_of"),
        None => "rt::Owned::owned".to_string(),
    };
    Ok(format!("{{ mut_arg{j} = {owned}({x}, {name:?})?; &mut mut_arg{j} }}"))
}

/// The position of the `@mut` parameter `p` among those of `sig`.
fn mut_index(sig: &tenon_lang::Sig, p: &tenon_lang::Param) -> usize {
    sig.params.iter().chain(&sig.last).take_while(|q| !std::ptr::eq(*q, p)).filter(|q| q.mutable).count()
}

/// The call `call` of the Rust library function of the `extern` item `name` declared `sig`, which
/// has `@mut` parameters (`mutable_arg`), its result of type `ty`: the values the function left in
/// them where `sig` gives only those (the function gives `()`), else the function's result and
/// those values.
pub(super) fn mutable_call(g: &mut Gen, sig: &tenon_lang::Sig, ty: &Ty, call: &str, name: Full) -> R<String> {
    let muts: Vec<&tenon_lang::Param> = sig.params.iter().chain(&sig.last).filter(|p| p.mutable).collect();
    let mut decls = String::new();
    for (j, p) in muts.iter().enumerate() {
        match p.rust {
            Some(t) => write!(decls, "let mut mut_arg{j}: {t}; ").unwrap(),
            None => write!(decls, "let mut mut_arg{j}; ").unwrap(),
        }
    }
    let alone = sig.mut_values_alone();
    let of = |j: usize| match ty {
        Ty::Tuple(ts) if !alone => &ts[j + 1],
        Ty::Tuple(ts) if muts.len() > 1 => &ts[j],
        t => t,
    };
    let values: Vec<String> = match ty {
        Ty::Nothing => Vec::new(),
        _ => (0..muts.len()).map(|j| out_open(g, &muts[j].ty, of(j), &format!("mut_arg{j}"), name)).collect::<R<_>>()?,
    };
    Ok(match (*ty == Ty::Nothing, alone) {
        (true, _) => format!("{{ {decls}let _ = {call}; }}"),
        (false, true) if values.len() == 1 => format!("{{ {decls}let _: () = {call}; {} }}", values[0]),
        (false, true) => format!("{{ {decls}let _: () = {call}; {} }}", tuple_of(&values, bare)),
        (false, false) => {
            let Ty::Tuple(ts) = ty else { unreachable!("a result with the values of `@mut` parameters is a tuple") };
            let Ty::Tuple(ps) = &sig.result else { unreachable!("its declared type too") };
            let all: Vec<String> = std::iter::once(out_open(g, &ps[0], &ts[0], "r", name)?).chain(values).collect();
            format!("{{ {decls}let r = {call}; {} }}", tuple_of(&all, bare))
        }
    })
}

/// The value parameter of the Rust library function `name` declared `p`, whose shape is not
/// known, made of the compiled value of type `t` the reference `r` reads: at a position of a
/// tuple a value of a type variable copied, a tuple's positions each made one, without a block, since what a
/// position borrows lives in temporaries of the call's statement, the tuple a Rust tuple of any
/// length (`check_library`); a value of nested shape (`nested`) made one as a whole (`rt::Deep`).
/// Of a host's own library (`own`, `of_host`) only a function of any type takes a tuple of more
/// than 12 positions, so what holds one is given as compiled code holds it. Where `fit`, one whose
/// declared type holds a type variable, a sum or a function is made by what the function takes (`fitted`).
pub(super) fn pass_expr(g: &mut Gen, p: &Ty, t: &Ty, r: &str, name: Full, own: bool, fit: bool) -> R<String> {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| pass_expr(g, p, t, r, name, own, fit));
    }
    Ok(match (p, t) {
        _ if by_reference(name, t) => r.to_string(),
        _ if own && as_held(t) => format!("Clone::clone({r})"),
        (Ty::Tuple(ps), Ty::Tuple(ts)) => {
            let parts: Vec<String> = (0..ts.len())
                .map(|k| {
                    let at = format!("(*{r}).{}", field(k, ts.len()));
                    match &ps[k] {
                        Ty::Var(_) => Ok(format!("{at}.clone()")),
                        p if holds_rc(p) => given_of(g, p, &ts[k], &format!("{at}.clone()"), name),
                        p => pass_expr(g, p, &ts[k], &format!("&{at}"), name, own, fit),
                    }
                })
                .collect::<R<_>>()?;
            joined(&parts)
        }
        _ => passed(g, p, t, r, fit && fits(p, false), nested(t) && !(own && holds_long(t)))?,
    })
}

/// The Rust value made of the compiled one of type `t`, declared `p`, that the reference `r` reads: where `fit`, by
/// what the function takes; of `parts`, as a whole.
fn passed(g: &mut Gen, p: &Ty, t: &Ty, r: &str, fit: bool, parts: bool) -> R<String> {
    let form = if parts { g.form(t, Way::To)? } else { None };
    Ok(match form {
        // What the parameter borrows lives in the `match`, as long as the statement.
        form if fit => {
            let made = fitted(g, p, t, form, if parts { "rt::ByDeep" } else { "rt::ByPass" }, "(&&&&f).made(x, s)")?;
            format!("match ({r}, &mut Default::default()) {{ (x, s) => {made} }}")
        }
        Some(form) => format!("rt::FormDeep::<{form}>::deep_of({r}, &mut Default::default())"),
        None if parts => format!("rt::Deep::deep({r}, &mut Default::default())"),
        None => pass(r),
    })
}

/// Whether the `extern` item `name` calls a generic function of `tenon_lang::rt` that reads a value
/// of type `t` as compiled code holds it, by reference: `rt::Pass` makes several types of one, and
/// nothing else tells rustc which the function is to take. A list or another type with parameters
/// of a library with code has no such one reading.
fn by_reference(name: Full, t: &Ty) -> bool {
    let one = matches!(t, Ty::Foreign(e, ts) if ts.is_empty() || tenon_lang::installed().rust_type(*e).is_none());
    one && extern_path(name).is_some_and(|p| matches!(p.trim_start_matches("::"), "tenon_lang::rt::eq" | "tenon_lang::rt::display" | "tenon_lang::rt::debug"))
}

/// Whether the registered source of the `extern` item `name` is that of a host's own library
/// declared without code (`Library::declared_host`), its functions written for the language.
pub(super) fn of_host(name: Full) -> bool {
    tenon_lang::installed().declares_host(name.module())
}

/// Whether a value of `t` holds a tuple of more than 12 positions.
pub(super) fn holds_long(t: &Ty) -> bool {
    match t {
        Ty::Tuple(ts) => ts.len() > FLAT || ts.iter().any(holds_long),
        Ty::Foreign(_, ts) => ts.iter().any(holds_long),
        _ => t.rust_sum().is_some_and(|(_, ts)| ts.iter().any(holds_long)),
    }
}

/// Whether `t` is a tuple, an option or a result that holds a tuple of more than 12 positions: of a list
/// `rt::Pass` makes itself or a reference to it.
fn as_held(t: &Ty) -> bool {
    !matches!(t, Ty::Foreign(..)) && holds_long(t)
}

/// Whether `t` is a result, or an option or a foreign type with type arguments of which an argument is a
/// tuple, an option, a result or such a foreign type.
fn nested(t: &Ty) -> bool {
    let shaped = |x: &Ty| matches!(x, Ty::Tuple(_)) || matches!(x, Ty::Foreign(_, xs) if !xs.is_empty()) || x.rust_sum().is_some();
    match t {
        Ty::Foreign(_, xs) => xs.iter().any(shaped),
        _ => t.result_of().is_some() || t.opt_of().is_some_and(shaped),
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

/// The `rt::Form` of the result type `t` declared `p` by which `rt::Gives` makes an argument, where it is one that
/// holds a type held in an `Rc`.
fn given_form(g: &mut Gen, p: &Ty, t: &Ty) -> R<Option<String>> {
    let (Some((a, e)), Some((ta, te))) = (p.result_of().filter(|_| holds_rc(p)), t.result_of()) else { return Ok(None) };
    let mut part = |p: &Ty, t: &Ty| match in_rc(p) {
        true => {
            let held = g.rty(t)?;
            Ok::<_, String>(format!("rt::InRc<{}>", held.strip_prefix("Rc<").and_then(|t| t.strip_suffix('>')).unwrap_or(&held)))
        }
        false if open(p) => Ok(format!("rt::Beside<{}>", g.open_form(p, t, Way::To)?)),
        false => Ok(format!("rt::Beside<{}>", g.form_text(t, Way::To)?)),
    };
    Ok(Some(format!("Result<{}, {}>", part(a, ta)?, part(e, te)?)))
}

/// The argument declared `p`, a type that holds one held in an `Rc`, made of the value `x` of type `t`, given up.
pub(super) fn given_of(g: &mut Gen, p: &Ty, t: &Ty, x: &str, name: Full) -> R<String> {
    Ok(match given_form(g, p, t)? {
        Some(form) => format!("<{form} as rt::Gives<_>>::give({x}, &mut Default::default(), {:?})?", name.to_string()),
        None => given(x, name),
    })
}

/// The compiled value of type `t`, declared a result `p` that holds a type variable, of what a library function
/// gives: each of its two types by itself as any result is, what is of a type variable as it is.
fn out_halves(g: &mut Gen, p: &Ty, t: &Ty, e: &str, own: bool) -> R<String> {
    let (Some((pa, pe)), Some((ta, te))) = (p.result_of().filter(|_| has_vars(p)), t.result_of()) else {
        return match has_vars(p) {
            true => Ok(e.to_string()),
            false => out_value(g, t, e, own),
        };
    };
    let ok = out_halves(g, pa, ta, "x", own)?;
    let err = match is_text(te) && !has_vars(pe) {
        true => formed("rt::Shown", "x"),
        false => out_halves(g, pe, te, "x", own)?,
    };
    let held = sum_of(t).and_then(Sum::held_as).expect("a result is held as Rust's");
    Ok(format!("match {e} {{ Ok(x) => {}, Err(x) => {} }}", g.tagged(t, held.tag("Ok"), Some(ok))?, g.tagged(t, held.tag("Err"), Some(err))?))
}

/// The compiled value of type `t` of the result `e` of the Rust library function of the `extern`
/// item `name` (`rt::Out`), marked with the item for the errors of the build (`rt::back_of`).
pub(super) fn out_expr(g: &mut Gen, t: &Ty, e: &str, name: Full) -> R<String> {
    Ok(format!("rt::back_of({:?}, {})", name.to_string(), out_value(g, t, e, of_host(name))?))
}

/// `out_expr` of a value declared `p`: what is of a type variable stays as it is.
fn out_open(g: &mut Gen, p: &Ty, t: &Ty, e: &str, name: Full) -> R<String> {
    match has_vars(p) {
        true => Ok(format!("rt::back_of({:?}, {})", name.to_string(), out_declared(g, p, t, e)?)),
        false => out_expr(g, t, e, name),
    }
}

/// A Rust tuple of more than 12 positions is taken apart, inside a `match` that keeps the
/// temporaries it borrows; of a host's own library (`own`) what holds one is as compiled code
/// holds it (`pass_expr`).
fn out_value(g: &mut Gen, t: &Ty, e: &str, own: bool) -> R<String> {
    fn long(t: &Ty) -> bool {
        matches!(t, Ty::Tuple(ts) if ts.len() > FLAT || ts.iter().any(long))
    }
    Ok(match t {
        _ if own && holds_long(t) => e.to_string(),
        Ty::Tuple(ts) if long(t) => {
            let parts: Vec<String> = ts.iter().enumerate().map(|(k, x)| out_value(g, x, &format!("r.{k}"), false)).collect::<R<_>>()?;
            format!("match {e} {{ r => {} }}", tuple_of(&parts, joined))
        }
        _ => out_whole(g, t, e)?,
    })
}

/// `out_whole` of a value declared `p`: what is of a type variable stays as it is.
pub(super) fn out_declared(g: &mut Gen, p: &Ty, t: &Ty, e: &str) -> R<String> {
    match has_vars(p) {
        true => Ok(formed(&g.open_form(p, t, Way::From)?, e)),
        false => out_whole(g, t, e),
    }
}

/// The compiled value of type `t` made of the Rust value `e` as a whole.
pub(super) fn out_whole(g: &mut Gen, t: &Ty, e: &str) -> R<String> {
    Ok(match g.form(t, Way::From)? {
        Some(form) => formed(&form, e),
        None => format!("rt::Out::out({e})"),
    })
}

fn formed(form: &str, e: &str) -> String {
    format!("{{ use rt::{{ByForm as _, ByOut as _}}; rt::formed::<{form}, _>({e}).held() }}")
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
            _ => t.rust_sum().and_then(|(_, ts)| ts.iter().find_map(|t| long(t, false))),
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
            t => (long(t, true), "inside a list, an option, a result or a library type"),
        };
        if let Some(n) = found {
            return error(format!("its parameter {}:{}", p.name, sig.type_text(&p.ty)), n, how);
        }
    }
    match long(&sig.result, true) {
        Some(n) => error(format!("its result {}", sig.type_text(&sig.result)), n, "inside a list, an option, a result or a library type"),
        None => Ok(()),
    }
}

/// The error of an implementation written `@structural` in the sources `p` reads, used or not,
/// that is not structural: one for a type held in an `Rc` of a library declared by its source alone,
/// whose Rust type need not implement `tenon_lang::Foreign`, or for a sum type carrying a type with
/// no structural implementation of the trait.
pub(super) fn check_structural(p: &Program) -> R<()> {
    for i in p.structural_impls() {
        let method = i.method.to_string();
        let imp = method.rsplit_once(").").map_or(method.clone(), |(i, _)| format!("{i})"));
        let name = i.method.name();
        let tr = name.trim_start_matches('(').split(' ').next().unwrap_or_default();
        let does = match i.role {
            Role::Show => "writes",
            _ => "compares",
        };
        if let Some(u) = i.unstructural {
            let write = match u.letter {
                Some(a) => format!("write where {a}: {tr}, or the impl without @structural"),
                None => "write the impl without @structural".to_string(),
            };
            return Err(format!("{imp}: @structural says the impl {does} by the tag and the value it carries, and {} carries {}, which has no structural {tr}: {write} (tenonc.md 5)", u.tag, u.ty));
        }
        let Ty::Foreign(e, _) = &i.head else { continue };
        // A library with code registers its Rust types, which implement `Foreign`; a host's own
        // declared without code implement it where the host is built.
        if in_rc(&i.head) && !of_host(e.full()) && tenon_lang::installed().rust_type(*e).is_none() {
            return Err(format!("{imp}: @structural says the impl {does} as tenon_lang::Foreign does, which a library type without @clone need not implement: write the impl without @structural (tenonc.md 5)"));
        }
    }
    Ok(())
}

/// The Rust path of the `extern` item of full name `full`, as it declares it.
pub(super) fn host_path(full: Full) -> R<Sym> {
    extern_path(full).ok_or_else(|| format!("the built-in {full} without a Rust path"))
}

/// The declaration of the built-in `c` calls.
pub(super) fn declared(c: &Callee) -> Option<&'static tenon_lang::Sig> {
    c.id.map(|i| &tenon_lang::installed().builtins()[i].sig)
}

/// The Rust expression `e`, which gives a `Result`, its error at the position `site` writes
/// (`rt::at`) where it has none.
fn placed(site: Option<&str>, e: &str) -> String {
    match site {
        Some(h) => format!("rt::at({e}, {h})"),
        None => e.to_string(),
    }
}
