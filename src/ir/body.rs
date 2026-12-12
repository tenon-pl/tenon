//! The code of a function, or of top-level statements, made from its core: each term as statements
//! on atoms, in the order it evaluates its parts. The types, the calls and the conversions are those
//! of the core; what is decided here is how a function value is held (`ClosureKind`), which calls
//! run again in place of the body (`Tail::Loop`), and which bindings need no local of their own.

use super::lower::{Lowering, atom_ty, find_branches, put_branches, tag_of_ctor};
use super::*;
use crate::host::builtins::{BuiltinRef, Impl};
use crate::interp::eval::{on_new_stack, stack_low};
use crate::sema::ast::{Head, Lit, Pipe, RoleCall};
use crate::sema::core::{self, Callee as Calls, Code, Fn, Holds, Kind, Left, Stmt as CoreStmt, Term, Tops, VarId};
use crate::sema::defs::Def;

type R<T> = Result<T, String>;

/// The function `name` of the definition `d`, its core `code`.
pub(super) fn def(lw: &mut Lowering, d: &Arc<Def>, name: Sym, code: &Code) -> R<FnDef> {
    let span = Span { module: d.module, text: Text::new(text::Src::Def(d.clone()), &lw.st.names) };
    let mut b = Body::new(lw, code, d.module);
    let mut params = Vec::new();
    let mut input = None;
    for (i, v) in code.params.iter().enumerate() {
        if i < d.params.len() {
            let l = b.param(*v, Sym::X_LOCAL, LocalKind::Param);
            let kind = if matches!(b.locals[l as usize].ty, Ty::Fn(..)) { ParamKind::Fn } else { ParamKind::Value };
            b.in_run[l as usize] = kind == ParamKind::Fn;
            params.push(Param { local: l, kind, own: Own::Unknown });
        } else {
            input = Some(b.param(*v, Sym::INPUT_LOCAL, LocalKind::Input));
        }
    }
    b.me = Some((d.clone(), params.iter().map(|p| p.local).collect()));
    let (scope, body) = match &code.body.kind {
        Kind::Scope(t) => (true, &**t),
        _ => (false, &code.body),
    };
    let ret = b.result(body, &code.result, true)?;
    let loops = b.loops;
    let mut f = b.finish(name, span, params, ret, code.result.clone());
    if !loops {
        walk::each_rhs_mut(&mut f.body, &mut |r| {
            if let Rhs::Builtin(c) = r {
                c.tail = false;
            }
        });
    }
    f.input = input;
    f.dicts = code.wheres.iter().map(|(v, t)| DictParam { tr: t.full_name(), var: *v }).collect();
    f.scope = scope || loops;
    f.loops = loops;
    Ok(f)
}

/// The top level whose statements are `t`: its value the program's, or where `left`, the tuple of
/// what each sequence leaves, its value and then its variables, which the list lists.
pub(super) fn tops(lw: &mut Lowering, t: &Tops, left: bool) -> R<(FnDef, Vec<Left>)> {
    let mut b = Body::new(lw, &t.code, t.code.module);
    let params: Vec<Param> = t.code.params.iter().map(|v| Param { local: b.param(*v, Sym::VALUE_LOCAL, LocalKind::Var), kind: ParamKind::Value, own: Own::Unknown }).collect();
    let Kind::Block(ss, value) = &t.code.body.kind else { return Err("a top level of no statements".into()) };
    for (i, s) in ss.iter().enumerate() {
        if let Some((_, m)) = t.modules.iter().rfind(|(k, _)| *k == i) {
            b.module = *m;
        }
        match s {
            CoreStmt::Global(g, v) => {
                let span = b.span(v);
                let body = b.block(|b| b.value(v, false))?;
                let g = b.lw.global(*g);
                b.emit(StmtKind::Do(Rhs::Define(g, body)), span);
            }
            s => b.stmt(s)?,
        }
    }
    if !left {
        let ret = value.as_ref().map_or(Ok(Atom::Nothing), |v| b.value(v, false))?;
        let mut f = b.finish(Sym::MAIN, Span::default(), params, ret, t.code.result.clone());
        f.scope = true;
        return Ok((f, Vec::new()));
    }
    let mut bound: rustc_hash::FxHashSet<LocalId> = params.iter().map(|p| p.local).collect();
    super::lower::bound_in(b.blocks.last().expect("the steps"), &mut bound);
    let mut out = Vec::new();
    let mut after = Vec::with_capacity(t.left.len());
    for core::Ends { value, vars: names } in &t.left {
        let value = value.map(|v| b.var(v).map(|a| b.held(a))).transpose()?;
        out.extend(value.clone());
        let mut vars = Vec::new();
        for (n, v) in names {
            if let Some(Atom::Local(l)) = &b.at[*v as usize]
                && bound.contains(l)
            {
                vars.push((*n, b.locals[*l as usize].ty.clone()));
                out.push(Atom::Local(*l));
            }
        }
        after.push(Left { vars, value: value.map(|a| b.ty(&a)) });
    }
    let ty = Ty::Tuple(out.iter().map(|a| b.ty(a)).collect());
    let ret = b.let_(ty.clone(), Rhs::Tuple(out), None);
    Ok((b.finish(Sym::MAIN, Span::default(), params, ret, ty), after))
}

/// The function without parameters whose value is the function value `code`, of the number `id`.
pub(super) fn value_of(lw: &mut Lowering, code: &Code, id: IdRule) -> R<FnDef> {
    let mut b = Body::new(lw, code, code.module);
    let v = b.value(&code.body, false)?;
    if let Some(Stmt { kind: StmtKind::Let(_, Rhs::Closure(c)), .. }) = b.blocks.last_mut().and_then(|b| b.last_mut()) {
        c.id = id;
    }
    Ok(b.finish(Sym::MAIN, Span::default(), Vec::new(), v, code.result.clone()))
}

/// A function value being lowered.
enum Around<'t> {
    /// It runs in the run it is written in (`ClosureKind::ByRef`): the variables from outside it
    /// uses, and the locals of those it binds.
    Run(&'t [VarId], Vec<LocalId>),
    /// What it copies: each local of the run it is written in and its own.
    Copy(Vec<(LocalId, LocalId)>),
}

struct Body<'a, 'c, 't> {
    lw: &'a mut Lowering<'c>,
    code: &'t Code,
    module: Sym,
    /// What each variable is now, where the code is.
    at: Vec<Option<Atom>>,
    /// Whether a variable may be bound again after a read of it (`Binds`).
    again: Vec<bool>,
    locals: Vec<Local>,
    /// The locals that hold a function of the run, a function parameter or a `ClosureKind::ByRef`:
    /// where one is kept it is `Rhs::Freeze`.
    in_run: Vec<bool>,
    around: Vec<Around<'t>>,
    /// Each `ClosureKind::ByRef` that binds variables of the run, and their locals (`Local::shared`).
    assigns: Vec<(LocalId, Vec<LocalId>)>,
    blocks: Vec<Vec<Stmt>>,
    /// The definition lowered and its parameters' locals.
    me: Option<(Arc<Def>, Vec<LocalId>)>,
    loops: bool,
}

impl<'a, 'c, 't> Body<'a, 'c, 't> {
    fn new(lw: &'a mut Lowering<'c>, code: &'t Code, module: Sym) -> Body<'a, 'c, 't> {
        let n = code.vars.len();
        Body {
            lw,
            code,
            module,
            at: vec![None; n],
            again: Binds::of(code),
            locals: Vec::new(),
            in_run: Vec::new(),
            around: Vec::new(),
            assigns: Vec::new(),
            blocks: vec![Vec::new()],
            me: None,
            loops: false,
        }
    }

    fn finish(mut self, name: Sym, span: Span, params: Vec<Param>, ret: Atom, result: Ty) -> FnDef {
        let stmts = self.blocks.pop().expect("a block");
        let mut body = Block { stmts, ret, moves_ret: false };
        let n = self.locals.len();
        let mut branch = vec![false; n];
        find_branches(&body, n, &mut branch);
        put_branches(&mut body, &branch);
        for (c, ls) in &self.assigns {
            if !branch[*c as usize] {
                ls.iter().for_each(|l| self.locals[*l as usize].shared = true);
            }
        }
        FnDef { name, span, vars: self.code.tys, inst: Vec::new(), dicts: Vec::new(), params, input: None, input_own: Own::Unknown, result, scope: false, loops: false, locals: self.locals, body }
    }

    // Locals and statements.

    fn local(&mut self, name: Sym, ty: Ty, kind: LocalKind) -> LocalId {
        self.locals.push(Local { name, ty, kind, shared: false });
        self.in_run.push(false);
        self.locals.len() as LocalId - 1
    }

    /// The local of the parameter `v`, named `name` where it has no name of its own.
    fn param(&mut self, v: VarId, name: Sym, kind: LocalKind) -> LocalId {
        let var = &self.code.vars[v as usize];
        let name = if var.name.base.is_empty() { name } else { var.name.written_sym() };
        let l = self.local(name, var.ty.clone(), kind);
        self.at[v as usize] = Some(Atom::Local(l));
        l
    }

    fn emit(&mut self, kind: StmtKind, span: Option<Span>) {
        self.blocks.last_mut().expect("a block").push(Stmt { kind, span, moves: Vec::new(), in_place: false, lends: Vec::new() });
    }

    fn let_(&mut self, ty: Ty, rhs: Rhs, span: Option<Span>) -> Atom {
        let l = self.local(Sym::EMPTY, ty, LocalKind::Temp);
        self.emit(StmtKind::Let(l, rhs), span);
        Atom::Local(l)
    }

    /// What `rhs`, of type `ty`, gives: no value where that is `Ty::Nothing`.
    fn run(&mut self, ty: &Ty, rhs: Rhs, span: Option<Span>) -> Atom {
        match ty {
            Ty::Nothing => {
                self.emit(StmtKind::Do(rhs), span);
                Atom::Nothing
            }
            ty => self.let_(ty.clone(), rhs, span),
        }
    }

    fn block(&mut self, f: impl FnOnce(&mut Self) -> R<Atom>) -> R<Block> {
        self.blocks.push(Vec::new());
        let ret = f(self);
        let stmts = self.blocks.pop().expect("a block");
        Ok(Block { stmts, ret: ret?, moves_ret: false })
    }

    fn written(&self, p: &Pipe) -> Text {
        Text::of(p, &self.lw.st.names)
    }

    fn span(&self, t: &Term) -> Option<Span> {
        t.from.as_ref().map(|p| Span { module: self.module, text: self.written(p) })
    }

    fn role_span(&self, attr: &'static str, r: &RoleCall) -> Option<Span> {
        Some(Span { module: self.module, text: Text::new(text::Src::Role(attr, r.def.clone()), &self.lw.st.names) })
    }

    fn ty(&self, a: &Atom) -> Ty {
        atom_ty(a, &self.locals, &self.lw.c.globals.literals)
    }

    fn var(&self, v: VarId) -> R<Atom> {
        self.at[v as usize].clone().ok_or_else(|| format!("{} is read before it is bound", self.code.vars[v as usize].name))
    }

    /// `a` where it is kept past the call under way.
    fn held(&mut self, a: Atom) -> Atom {
        match a {
            Atom::Local(l) if self.in_run[l as usize] => {
                let ty = self.locals[l as usize].ty.clone();
                self.let_(ty, Rhs::Freeze(a), None)
            }
            a => a,
        }
    }

    /// The local a binding of `v` binds, noted for the closures around that run in the run `v` is of.
    fn place(&mut self, v: VarId) -> LocalId {
        let l = match &self.at[v as usize] {
            Some(Atom::Local(l)) => *l,
            _ => {
                let var = &self.code.vars[v as usize];
                let kind = if var.name.base.is_empty() { LocalKind::Temp } else { LocalKind::Var };
                let l = self.local(var.name.written_sym(), var.ty.clone(), kind);
                self.at[v as usize] = Some(Atom::Local(l));
                l
            }
        };
        for f in self.around.iter_mut().rev() {
            match f {
                Around::Run(uses, binds) if uses.binary_search(&v).is_ok() => binds.push(l),
                _ => break,
            }
        }
        l
    }

    // Terms.

    /// What `t` gives, as a value that may be kept.
    fn value(&mut self, t: &'t Term, tail: bool) -> R<Atom> {
        let a = self.term(t, tail)?;
        Ok(self.held(a))
    }

    fn values(&mut self, ts: &'t [Term]) -> R<Vec<Atom>> {
        ts.iter().map(|t| self.value(t, false)).collect()
    }

    /// `value` of what gives a result of type `ty`, `Ty::Nothing` for none.
    fn result(&mut self, t: &'t Term, ty: &Ty, tail: bool) -> R<Atom> {
        match ty {
            Ty::Nothing => self.term(t, tail).map(|_| Atom::Nothing),
            _ => self.value(t, tail),
        }
    }

    /// What `t` gives, `Atom::Nothing` for no value; `tail`, in tail position of the function lowered.
    fn term(&mut self, t: &'t Term, tail: bool) -> R<Atom> {
        if stack_low() {
            return on_new_stack(|| self.term(t, tail));
        }
        Ok(match &t.kind {
            Kind::Var(v) => {
                let a = self.var(*v)?;
                match self.again[*v as usize] {
                    true => self.let_(t.ty.clone(), Rhs::Atom(a), None),
                    false => a,
                }
            }
            Kind::Global(i) => {
                let g = self.lw.global(*i);
                self.let_(t.ty.clone(), Rhs::Global(g), None)
            }
            Kind::Lit(Lit::Word(n, t, _)) => Atom::Word(*n, t.clone()),
            Kind::Lit(Lit::Float(x, t, _)) => Atom::Float(*x, t.clone()),
            Kind::Lit(Lit::Conv(i, ..)) => Atom::Lit(*i as LitId),
            Kind::Call(c) => self.call(t, c, tail)?,
            Kind::Apply(f, args) => match &f.kind {
                Kind::Fn(g) if g.params.len() == args.len() => {
                    let args = args.iter().map(|a| self.function(a, false)).collect::<R<Vec<_>>>()?;
                    self.put(g, args, tail)?
                }
                _ => {
                    let f = self.term(f, false)?;
                    let args = self.values(args)?;
                    // One written `(f x)` is a call of its own before the function value's.
                    let written = match &t.from {
                        Some(Pipe::Apply(a)) if let Head::Value(f, _) = &a.head => Some(self.written(f)),
                        _ => None,
                    };
                    self.apply(f, args, written, self.span(t))
                }
            },
            Kind::Fn(f) => self.closure(t, f, ClosureKind::Copy, &[], &t.ty, false)?,
            Kind::Tuple(ts) => {
                let vs = self.values(ts)?;
                self.let_(t.ty.clone(), Rhs::Tuple(vs), self.span(t))
            }
            Kind::Case(c) => self.case(t, c, tail)?,
            Kind::Block(ss, r) => {
                ss.iter().try_for_each(|s| self.stmt(s))?;
                r.as_ref().map_or(Ok(Atom::Nothing), |r| self.term(r, tail))?
            }
            Kind::Scope(b) => {
                let b = self.block(|s| s.result(b, &t.ty, tail))?;
                match (self.let_(t.ty.clone(), Rhs::Scope(b), None), &t.ty) {
                    (_, Ty::Nothing) => Atom::Nothing,
                    (a, _) => a,
                }
            }
            Kind::Flat(g) => match &g.kind {
                Kind::Fn(f) => self.flat(t, g, f, ClosureKind::Copy)?,
                _ => {
                    let g = self.value(g, false)?;
                    self.by_type(g, &t.ty)?
                }
            },
        })
    }

    fn stmt(&mut self, s: &'t CoreStmt) -> R<()> {
        match s {
            CoreStmt::Let(v, t) if self.code.vars[*v as usize].name.base.is_empty() && !self.again[*v as usize] => {
                let a = self.function(t, false)?;
                self.at[*v as usize] = Some(a);
            }
            CoreStmt::Let(v, t) => {
                let a = self.value(t, false)?;
                let l = self.place(*v);
                self.emit(StmtKind::Let(l, Rhs::Atom(a)), self.span(t));
            }
            CoreStmt::Global(g, t) => {
                let a = self.value(t, false)?;
                let g = self.lw.global(*g);
                self.emit(StmtKind::SetGlobal(g, a), self.span(t));
            }
            CoreStmt::Unpack(vs, t) => {
                let a = self.value(t, false)?;
                let ls = vs.iter().map(|v| v.map(|v| self.place(v))).collect();
                self.emit(StmtKind::Unpack(ls, a), self.span(t));
            }
            CoreStmt::Do(t) => {
                self.term(t, false)?;
            }
        }
        Ok(())
    }

    fn case(&mut self, t: &'t Term, c: &'t core::Case, tail: bool) -> R<Atom> {
        let on = self.value(&c.of, false)?;
        let mut arms = Vec::new();
        for a in &c.arms {
            let form = match (a.tag, a.bind) {
                (None, _) => Form::Whole,
                (_, Some(_)) => Form::Carried,
                (_, None) => Form::Bare,
            };
            let name = a.tag.map_or(Sym::WHOLE_LOCAL, |n| Sym::of_fmt(format_args!("#{n}")));
            let bind = a.bind.map(|v| self.param(v, name, LocalKind::Temp));
            let body = self.block(|s| s.result(&a.body, &t.ty, tail))?;
            arms.push(Arm { tag: a.tag, bind, form, body, own: Own::Unknown });
        }
        let span = self.span(t);
        Ok(self.run(&t.ty, Rhs::Case(Case { on, arms }), span))
    }

    // Functions.

    /// What `t` gives, a function written out as a closure of the run: for an argument read only by
    /// its call, or a variable without a name. `tail`: the call is in tail position and calls it at
    /// most once, in its own place.
    fn function(&mut self, t: &'t Term, tail: bool) -> R<Atom> {
        let Some((of, f)) = self.in_run_of(t) else { return self.term(t, false) };
        match std::ptr::eq(of, t) {
            true => self.closure(t, f, ClosureKind::ByRef, &[], &t.ty, tail),
            false => self.flat(t, of, f, ClosureKind::ByRef),
        }
    }

    /// The function value `t` writes out, and the term it is, where it may run in the run it is written
    /// in: it shares that run, or nothing binds again what it copies.
    fn in_run_of(&self, t: &'t Term) -> Option<(&'t Term, &'t Fn)> {
        let of = if let Kind::Flat(g) = &t.kind { g } else { t };
        let Kind::Fn(f) = &of.kind else { return None };
        (f.holds == Holds::Shares || !f.uses.iter().any(|v| self.again[*v as usize])).then_some((of, f))
    }

    /// The arguments `args`, those `takes` says a function parameter takes as `function` gives them, with
    /// whether the call calls it in tail position. The closures are made after the others are
    /// evaluated, one of which may bind what they read.
    fn args(&mut self, args: &'t [Term], takes: impl std::ops::Fn(usize) -> Option<bool>) -> R<Vec<Atom>> {
        let mut out = Vec::with_capacity(args.len());
        for (i, a) in args.iter().enumerate() {
            out.push(match takes(i) {
                Some(_) if self.in_run_of(a).is_some() => Atom::Nothing,
                Some(_) => self.term(a, false)?,
                None => self.value(a, false)?,
            });
        }
        for (i, a) in args.iter().enumerate() {
            if let Some(tail) = takes(i).filter(|_| self.in_run_of(a).is_some()) {
                out[i] = self.function(a, tail)?;
            }
        }
        Ok(out)
    }

    /// The closure of the function value `f`, written as `of`, by the type of `t`, the same flat.
    fn flat(&mut self, t: &'t Term, of: &'t Term, f: &'t Fn, kind: ClosureKind) -> R<Atom> {
        let more: Vec<Ty> = t.ty.params_of().0.iter().skip(f.params.len()).map(|t| (*t).clone()).collect();
        if more.is_empty() {
            let g = self.value(of, false)?;
            return self.by_type(g, &t.ty);
        }
        self.closure(of, f, kind, &more, &t.ty, false)
    }

    /// The closure of type `ty` that `f` is, written as `of`, with the parameters `more`, which what
    /// `f` gives is called on.
    fn closure(&mut self, of: &'t Term, f: &'t Fn, kind: ClosureKind, more: &[Ty], ty: &Ty, tail: bool) -> R<Atom> {
        if let Kind::Apply(g, args) = &f.body.kind
            && let Kind::Var(v) = g.kind
            && !self.again[v as usize]
            && g.ty == *ty
            && on_its_own(f, args)
        {
            return self.var(v);
        }
        let mut outer = Vec::new();
        let around = match kind {
            ClosureKind::ByRef => Around::Run(&f.uses, Vec::new()),
            ClosureKind::Copy => {
                let mut copies: Vec<(LocalId, LocalId)> = Vec::new();
                for v in &f.uses {
                    let Atom::Local(l) = self.var(*v)? else { continue };
                    outer.push((*v, l));
                    let own = match copies.iter().find(|(o, _)| *o == l) {
                        Some((_, own)) => *own,
                        None => {
                            let Local { name, ty, .. } = self.locals[l as usize].clone();
                            let own = self.local(name, ty, LocalKind::Capture);
                            copies.push((l, own));
                            own
                        }
                    };
                    self.at[*v as usize] = Some(Atom::Local(own));
                }
                Around::Copy(copies)
            }
        };
        let name = if of.from.is_none() { Sym::Y_LOCAL } else { Sym::X_LOCAL };
        let mut params: Vec<LocalId> = f.params.iter().map(|p| self.param(*p, name, LocalKind::ClosureParam)).collect();
        let rest: Vec<LocalId> = more.iter().map(|t| self.local(Sym::X_LOCAL, t.clone(), LocalKind::ClosureParam)).collect();
        self.around.push(around);
        let body = self.block(|s| {
            if rest.is_empty() {
                return s.result(&f.body, &f.body.ty, tail);
            }
            let g = s.term(&f.body, false)?;
            let g = s.call_on(g, &rest);
            s.by_type(g, ty.params_of().1)
        });
        let around = self.around.pop().expect("a function value");
        outer.into_iter().for_each(|(v, l)| self.at[v as usize] = Some(Atom::Local(l)));
        params.extend(rest);
        let id = match definition(f).or(f.node).filter(|_| f.uses.is_empty()) {
            Some(n) => IdRule::Fixed(self.lw.key(n)),
            None => IdRule::None,
        };
        let name = of.from.as_ref().map_or_else(|| Text::plain("step"), |p| self.written(p));
        let (captures, binds) = match around {
            Around::Run(_, binds) => (Vec::new(), binds),
            Around::Copy(copies) => (copies, Vec::new()),
        };
        let c = Closure { kind, params, handed: None, captures, id, name, body: body?, out: None, branch: false, own: Own::Unknown };
        let span = self.span(of);
        let a = self.let_(ty.clone(), Rhs::Closure(Box::new(c)), span);
        if let Atom::Local(l) = a {
            self.in_run[l as usize] = kind == ClosureKind::ByRef;
            if !binds.is_empty() {
                self.assigns.push((l, binds));
            }
        }
        Ok(a)
    }

    /// The body of `f` in place, its parameters `args`.
    fn put(&mut self, f: &'t Fn, args: Vec<Atom>, tail: bool) -> R<Atom> {
        for (p, a) in f.params.iter().zip(args) {
            self.at[*p as usize] = Some(a);
        }
        self.term(&f.body, tail)
    }

    /// The function value `f` applied to `args`: the function of its parameters left where it takes
    /// more.
    fn apply(&mut self, f: Atom, mut args: Vec<Atom>, written: Option<Text>, span: Option<Span>) -> Atom {
        let ft = self.ty(&f);
        let (ps, r) = ft.params_of();
        let left: Vec<Ty> = ps[args.len()..].iter().map(|t| (*t).clone()).collect();
        let last = if left.is_empty() { args.pop() } else { None };
        self.let_(Ty::function(&left, r.clone()), Rhs::Apply(Apply { f, args, last, handed: None, written }), span)
    }

    /// `f` called on the first of `args`, as many as it takes, then what that gives on the rest.
    fn call_on(&mut self, mut f: Atom, mut args: &[LocalId]) -> Atom {
        while !args.is_empty() {
            let (now, left) = args.split_at(self.ty(&f).params_of().0.len().min(args.len()));
            f = self.apply(f, now.iter().map(|l| Atom::Local(*l)).collect(), None, None);
            args = left;
        }
        f
    }

    /// The function value `f` by the type `to`, which takes the same parameters, in one call or in
    /// several.
    fn by_type(&mut self, f: Atom, to: &Ty) -> R<Atom> {
        let ty = self.ty(&f);
        if ty == *to || !matches!((&ty, to), (Ty::Fn(..), Ty::Fn(..))) {
            return Ok(f);
        }
        let f = self.held(f);
        let Atom::Local(l) = f else { return Err("a function value that is no local".into()) };
        let own = self.local(self.locals[l as usize].name, ty, LocalKind::Capture);
        let (ps, r) = to.params_of();
        let params: Vec<LocalId> = ps.iter().map(|t| self.local(Sym::X_LOCAL, (*t).clone(), LocalKind::ClosureParam)).collect();
        let body = self.block(|s| {
            let g = s.call_on(Atom::Local(own), &params);
            s.by_type(g, r)
        })?;
        let c = Closure { kind: ClosureKind::Copy, params, handed: None, captures: vec![(l, own)], id: IdRule::None, name: Text::plain("step"), body, out: None, branch: false, own: Own::Unknown };
        Ok(self.let_(to.clone(), Rhs::Closure(Box::new(c)), None))
    }

    // Calls.

    fn dicts(&mut self, c: &core::Call) -> Vec<DictExpr> {
        c.dicts.iter().map(|d| self.lw.dict_src(d)).collect()
    }

    fn call(&mut self, t: &'t Term, c: &'t core::Call, tail: bool) -> R<Atom> {
        match &c.callee {
            Calls::Join(r, j) => self.join(t, c, r, j.applies, tail),
            Calls::Convert(r) => {
                let v = self.value(&c.args[0], false)?;
                let (types, dicts) = (c.types.clone(), self.dicts(c));
                let conv = match &r.direct {
                    Some(b) => Conv::Builtin { callee: self.lw.callee(b), types, dicts },
                    None => Conv::Fn { f: self.lw.fn_of(&r.call.def), types, dicts },
                };
                let span = self.role_span("@convert", r);
                Ok(self.let_(t.ty.clone(), Rhs::Convert(conv, v), span))
            }
            Calls::Same(_) => {
                let (a, b) = (self.value(&c.args[0], false)?, self.value(&c.args[1], false)?);
                let span = self.span(t);
                Ok(self.let_(t.ty.clone(), Rhs::Same(a, b), span))
            }
            Calls::Builtin(b) => self.builtin(t, c, b, tail),
            Calls::Def(d) => self.def_call(t, c, d, tail),
        }
    }

    fn join(&mut self, t: &'t Term, c: &'t core::Call, r: &RoleCall, applies: bool, tail: bool) -> R<Atom> {
        let [step, x] = &c.args[..] else { return Err("a junction takes its step and a value".into()) };
        if applies {
            let of = if let Kind::Flat(g) = &step.kind { g } else { step };
            let Kind::Fn(f) = &of.kind else { return Err("the step of a junction is no function value written out".into()) };
            let x = self.function(x, false)?;
            let tail = tail && std::ptr::eq(of, step) && !converts_first(f);
            let a = self.put(f, vec![x], tail)?;
            return self.by_type(a, &t.ty);
        }
        let x = self.value(x, false)?;
        let step = self.function(step, false)?;
        let (types, dicts) = (c.types.clone(), self.dicts(c));
        let span = self.role_span("@junction", r);
        let rhs = match &r.direct {
            Some(b) if b.values_end(r.args.len()) == 0 && matches!(b.imp, Impl::Native(_) | Impl::Declared) => {
                Rhs::Builtin(BuiltinCall { callee: self.lw.callee(b), types, dicts, args: vec![step], last: Some(x), tail: false })
            }
            _ => {
                let d = &r.call.def;
                let (args, input) = match d.params.len() {
                    1 => (vec![step], x),
                    _ => (vec![step, x], Atom::Nothing),
                };
                Rhs::Call(Call { f: self.lw.fn_of(d), types, dicts, args, input, depth: 2, tail: Tail::No })
            }
        };
        Ok(self.let_(t.ty.clone(), rhs, span))
    }

    fn builtin(&mut self, t: &'t Term, c: &'t core::Call, b: &BuiltinRef, tail: bool) -> R<Atom> {
        let sig = &b.sig;
        let nothing = sig.gives_nothing();
        let tail = tail && !nothing && sig.params.iter().any(|p| p.tail);
        let n = c.args.len();
        // The function a tag carries, its last parameter, outlives the call.
        let function = |i| sig.param(i).filter(|p| matches!(p.ty, Ty::Fn(..)) && !(sig.last.is_some() && i + 1 == n));
        let mut args = self.args(&c.args, |i| function(i).map(|p| tail && p.tail))?;
        let has_last = sig.last.is_some() || matches!(b.imp, Impl::Method(_)) || nothing && sig.each().is_none();
        let last = if has_last { args.pop() } else { None };
        let (types, dicts, span) = (c.types.clone(), self.dicts(c), self.span(t));
        let rhs = if let Impl::Method(m) = &b.imp {
            let dict = dicts.into_iter().next().ok_or("a method's call passes its dictionary")?;
            let tr = sig.wheres.first().map_or_else(|| Full::new(Sym::EMPTY, Sym::EMPTY), |(_, t)| t.full_name());
            let params = sig.params.iter().chain(&sig.last).map(|p| p.ty.clone()).collect();
            Rhs::Method(MethodCall { tr, method: b.name, index: *m, dict, types, params, result: sig.result.clone(), args, last })
        } else if let Some(name) = tag_of_ctor(b) {
            Rhs::Tag(TagMake { name, value: last })
        } else {
            Rhs::Builtin(BuiltinCall { callee: self.lw.callee(b), types, dicts, args, last, tail })
        };
        Ok(self.run(&t.ty, rhs, span))
    }

    fn def_call(&mut self, t: &'t Term, c: &'t core::Call, d: &Arc<Def>, tail: bool) -> R<Atom> {
        let mut args = self.args(&c.args, |i| d.params.get(i).filter(|p| matches!(p.ty, Ty::Fn(..))).map(|_| false))?;
        let input = if args.len() > d.params.len() { args.pop().unwrap_or_default() } else { Atom::Nothing };
        let looping = match &self.me {
            Some((me, params)) if tail && Arc::ptr_eq(me, d) => {
                Tail::Loop { through: params.iter().zip(&args).all(|(p, a)| !self.in_run[*p as usize] || *a == Atom::Local(*p)) }
            }
            _ => Tail::No,
        };
        self.loops |= looping != Tail::No;
        let depth = u8::from(looping == Tail::No);
        let (types, dicts, span) = (c.types.clone(), self.dicts(c), self.span(t));
        let call = Call { f: self.lw.fn_of(d), types, dicts, args, input, depth, tail: looping };
        Ok(self.run(&t.ty, Rhs::Call(call), span))
    }
}

/// Whether `f`, the step of a junction, makes what it is given another value first by a `@convert`: a
/// call it then gives to is in no tail position (docs/functions.md 6).
fn converts_first(f: &Fn) -> bool {
    let Kind::Block(ss, _) = &f.body.kind else { return false };
    matches!(ss.first(), Some(CoreStmt::Let(_, Term { kind: Kind::Call(core::Call { callee: Calls::Convert(_), args, .. }), .. })) if on_its_own(f, args))
}

/// Whether `args` are the parameters of `f`, in order.
fn on_its_own(f: &Fn, args: &[Term]) -> bool {
    args.len() == f.params.len() && args.iter().zip(&f.params).all(|(a, p)| matches!(a.kind, Kind::Var(v) if v == *p))
}

/// The number of the definition that `f` only calls, on its own parameters.
fn definition(f: &Fn) -> Option<u64> {
    let Kind::Call(core::Call { callee: Calls::Def(d), args, .. }) = &f.body.kind else { return None };
    (d.late() && on_its_own(f, args)).then_some(d.serial.0)
}

/// Finds the variables bound in two places, or in a function value that shares the run they are
/// of, which may run more than once.
struct Binds<'t> {
    seen: Vec<bool>,
    again: Vec<bool>,
    /// What each function value around uses from outside.
    outside: Vec<&'t [VarId]>,
}

impl<'t> Binds<'t> {
    fn of(code: &'t Code) -> Vec<bool> {
        let n = code.vars.len();
        let mut b = Binds { seen: vec![false; n], again: vec![false; n], outside: Vec::new() };
        code.params.iter().for_each(|p| b.bind(*p));
        b.term(&code.body);
        b.again
    }

    fn bind(&mut self, v: VarId) {
        let outer = self.outside.last().is_some_and(|vs| vs.binary_search(&v).is_ok());
        self.again[v as usize] |= outer || self.seen[v as usize];
        self.seen[v as usize] = true;
    }

    fn term(&mut self, t: &'t Term) {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        match &t.kind {
            Kind::Var(_) | Kind::Global(_) | Kind::Lit(_) => {}
            Kind::Call(c) => c.args.iter().for_each(|t| self.term(t)),
            Kind::Apply(f, args) => {
                self.term(f);
                args.iter().for_each(|t| self.term(t));
            }
            Kind::Fn(f) => {
                self.outside.push(&f.uses);
                f.params.iter().for_each(|p| self.bind(*p));
                self.term(&f.body);
                self.outside.pop();
            }
            Kind::Tuple(ts) => ts.iter().for_each(|t| self.term(t)),
            Kind::Case(c) => {
                self.term(&c.of);
                for a in &c.arms {
                    a.bind.iter().for_each(|v| self.bind(*v));
                    self.term(&a.body);
                }
            }
            Kind::Block(ss, r) => {
                for s in ss {
                    match s {
                        CoreStmt::Let(_, t) | CoreStmt::Unpack(_, t) | CoreStmt::Global(_, t) | CoreStmt::Do(t) => self.term(t),
                    }
                    match s {
                        CoreStmt::Let(v, _) => self.bind(*v),
                        CoreStmt::Unpack(vs, _) => vs.iter().flatten().for_each(|v| self.bind(*v)),
                        CoreStmt::Global(..) | CoreStmt::Do(_) => {}
                    }
                }
                r.iter().for_each(|t| self.term(t));
            }
            Kind::Scope(t) | Kind::Flat(t) => self.term(t),
        }
    }
}
