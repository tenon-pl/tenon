//! The code of a function, or of top-level statements, made from its core: each term as statements
//! on atoms, in the order it evaluates its parts. The types, the calls and the conversions are those
//! of the core; what is decided here is how a function value is held (`ClosureKind`), which calls
//! run again in place of the body (`Tail::Loop`), and which bindings need no local of their own.
//! `nested.rs`: a `case` whose patterns test more than one tag.

mod nested;

use super::lower::{Lowering, atom_ty, find_branches, put_branches, tag_of_ctor};
use super::*;
use std::collections::BTreeSet;
use crate::host::builtins::{BuiltinRef, Impl};
use crate::interp::eval::{on_new_stack, stack_low};
use crate::sema::ast::{Lit, Pipe, RoleCall};
use crate::sema::core::{self, Callee as Calls, Code, Fn, Holds, Kind, Left, Stmt as CoreStmt, Term, Tops, VarId};
use crate::sema::defs::Def;
use crate::types::sums::Changed;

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
enum Around {
    /// It runs in the run it is written in (`ClosureKind::ByRef`): the variables from outside it
    /// uses, and those it binds, with their locals.
    Run(u32, BTreeSet<(VarId, LocalId)>),
    /// What it copies: each local of the run it is written in and its own.
    Copy(Vec<(LocalId, LocalId)>),
}

#[derive(Clone, Copy)]
enum Apart<'t> {
    Whole(VarId),
    Positions(&'t [Option<VarId>]),
    /// What a change around changes, its fields read by `Body::fields`.
    Changed(&'t Changed),
}

/// A change of fields being lowered: the value changed, and each field its values read of that, read
/// once and before them.
struct Fields {
    on: Atom,
    /// By the position in the first tag.
    at: crate::hash::FastMap<usize, Atom>,
    reads: Vec<Stmt>,
}

fn stmt(kind: StmtKind, span: Option<Span>) -> Stmt {
    Stmt { kind, span, moves: Vec::new(), in_place: false, lends: Vec::new(), take: false }
}

struct Body<'a, 'c, 't> {
    lw: &'a mut Lowering<'c>,
    code: &'t Code,
    module: Sym,
    /// What each variable is now, where the code is.
    at: Vec<Option<Atom>>,
    /// Whether a variable may be bound again after a read of it (`Code::again`).
    again: &'t [bool],
    /// Whether something reads each variable.
    read: Vec<bool>,
    /// The locals taken apart by the arms around: the tag, and the variables of the positions of what it
    /// carries, or the one of all of it.
    apart: crate::hash::FastMap<LocalId, (Sym, Apart<'t>)>,
    /// Those of the changes around, innermost last.
    fields: Vec<Fields>,
    /// What the patterns of the cases around tell of the locals they test.
    told: nested::Told,
    /// The tuples made by `Rhs::Tuple`, each with how many function values it is made in and its positions.
    tuples: crate::hash::FastMap<LocalId, (usize, Vec<Atom>)>,
    /// Those a case takes apart by their positions.
    opened: BTreeSet<LocalId>,
    locals: Vec<Local>,
    /// The locals that hold a function of the run, a function parameter or a `ClosureKind::ByRef`:
    /// where one is kept it is `Rhs::Freeze`.
    in_run: Vec<bool>,
    around: Vec<Around>,
    /// Each `ClosureKind::ByRef` that binds variables of the run, and their locals (`Local::shared`).
    assigns: Vec<(LocalId, Vec<LocalId>)>,
    blocks: Vec<Vec<Stmt>>,
    /// The definition lowered and its parameters' locals.
    me: Option<(Arc<Def>, Vec<LocalId>)>,
    loops: bool,
    /// The arms of cases around that bind what a tag carries, and whether one makes a value of a tag
    /// (`reuse`).
    arms: u32,
    makes: bool,
    /// For each arm of a case in the code that binds a variable, by its address, how often its body
    /// reads that; made where a nested case first needs it.
    arm_reads: Option<crate::hash::FastMap<usize, usize>>,
}

impl<'a, 'c, 't> Body<'a, 'c, 't> {
    fn new(lw: &'a mut Lowering<'c>, code: &'t Code, module: Sym) -> Body<'a, 'c, 't> {
        let n = code.vars.len();
        Body {
            lw,
            code,
            module,
            at: vec![None; n],
            again: &code.again,
            read: vec![false; n],
            apart: Default::default(),
            fields: Vec::new(),
            told: Default::default(),
            tuples: Default::default(),
            opened: Default::default(),
            locals: Vec::new(),
            in_run: Vec::new(),
            around: Vec::new(),
            assigns: Vec::new(),
            blocks: vec![Vec::new()],
            me: None,
            loops: false,
            arms: 0,
            makes: false,
            arm_reads: None,
        }
    }

    fn finish(mut self, name: Sym, span: Span, params: Vec<Param>, ret: Atom, result: Ty) -> FnDef {
        let stmts = self.blocks.pop().expect("a block");
        let mut body = Block { stmts, ret, moves_ret: false };
        self.leave_out(&mut body);
        let n = self.locals.len();
        let mut branch = vec![false; n];
        find_branches(&body, n, &mut branch);
        put_branches(&mut body, &branch);
        for (c, ls) in &self.assigns {
            if !branch[*c as usize] {
                ls.iter().for_each(|l| self.locals[*l as usize].shared = true);
            }
        }
        if self.makes {
            super::reuse::reuse(&mut self.locals, &mut body);
        }
        FnDef { name, span, vars: self.code.tys, inst: Vec::new(), dicts: Vec::new(), params, input: None, input_own: Own::Unknown, result, scope: false, loops: false, locals: self.locals, body }
    }

    /// Takes the tuples out of `body` that cases take apart and nothing reads.
    fn leave_out(&self, body: &mut Block) {
        if self.opened.is_empty() {
            return;
        }
        let mut reads: crate::hash::FastMap<LocalId, usize> = self.opened.iter().map(|l| (*l, 0)).collect();
        fn count(b: &Block, reads: &mut crate::hash::FastMap<LocalId, usize>) {
            let mut read = |a: &Atom| {
                if let Atom::Local(l) = a
                    && let Some(n) = reads.get_mut(l)
                {
                    *n += 1;
                }
            };
            read(&b.ret);
            for s in &b.stmts {
                match &s.kind {
                    StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => read(a),
                    StmtKind::Let(_, r) | StmtKind::Do(r) => walk::atoms(r, &mut read),
                }
            }
            for s in &b.stmts {
                if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
                    crate::interp::eval::deep(|| walk::blocks(r).for_each(|b| count(b, reads)));
                }
            }
        }
        count(body, &mut reads);
        // A tuple in another has a smaller number.
        for l in self.opened.iter().rev() {
            if reads[l] > 0 {
                continue;
            }
            for a in &self.tuples[l].1 {
                if let Atom::Local(l) = a
                    && let Some(n) = reads.get_mut(l)
                {
                    *n -= 1;
                }
            }
        }
        fn take(b: &mut Block, reads: &crate::hash::FastMap<LocalId, usize>) {
            b.stmts.retain(|s| !matches!(&s.kind, StmtKind::Let(l, Rhs::Tuple(_)) if reads.get(l) == Some(&0)));
            for s in &mut b.stmts {
                if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
                    crate::interp::eval::deep(|| walk::blocks_mut(r).for_each(|b| take(b, reads)));
                }
            }
        }
        take(body, &reads);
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
        self.blocks.last_mut().expect("a block").push(stmt(kind, span));
    }

    fn let_(&mut self, ty: Ty, rhs: Rhs, span: Option<Span>) -> Atom {
        let l = self.local(Sym::EMPTY, ty, LocalKind::Temp);
        self.emit(StmtKind::Let(l, rhs), span);
        Atom::Local(l)
    }

    /// The local of the tuple of `at` made here.
    fn made(&mut self, ty: Ty, at: Vec<Atom>, span: Option<Span>) -> LocalId {
        let l = self.local(Sym::EMPTY, ty, LocalKind::Temp);
        self.tuples.insert(l, (self.around.len(), at.clone()));
        self.emit(StmtKind::Let(l, Rhs::Tuple(at)), span);
        l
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

    fn node(&self, n: u32) -> Text {
        self.written(&self.code.nodes[n as usize])
    }

    fn span(&self, t: &Term) -> Option<Span> {
        t.from.map(|n| Span { module: self.module, text: self.node(n) })
    }

    fn role_span(&self, attr: &'static str, r: &RoleCall) -> Option<Span> {
        Some(Span { module: self.module, text: Text::new(text::Src::Role(attr, r.def.clone()), &self.lw.st.names) })
    }

    fn ty(&self, a: &Atom) -> Ty {
        atom_ty(a, &self.locals, &self.lw.c.globals.literals)
    }

    fn var(&mut self, v: VarId) -> R<Atom> {
        self.read[v as usize] = true;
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

    /// The local a binding of `v` binds, noted for the closure around where it runs in the run `v`
    /// is of, and for those around that one at its end (`closure`).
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
        if let Some(Around::Run(depth, binds)) = self.around.last_mut()
            && self.code.outer[v as usize] < *depth
        {
            binds.insert((v, l));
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
            Kind::Lit(l) => match &**l {
                Lit::Word(n, t, _) => Atom::Word(*n, t.clone()),
                Lit::Float(x, t, _) => Atom::Float(*x, t.clone()),
                Lit::Conv(i, ..) => Atom::Lit(*i as LitId),
            },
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
                    let written = match t.from.map(|n| &self.code.nodes[n as usize]) {
                        Some(Pipe::Apply(x, _)) => Some(self.written(&Pipe::Var(x.clone(), Default::default()))),
                        _ => None,
                    };
                    self.apply(f, args, written, self.span(t))
                }
            },
            Kind::Fn(f) => self.closure(t, f, ClosureKind::Copy, false)?,
            Kind::Tuple(ts) => {
                let vs = self.values(ts)?;
                let span = self.span(t);
                Atom::Local(self.made(t.ty.clone(), vs, span))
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
            Kind::Later(_) => unreachable!("a term written"),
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
                if self.positions_told(&a, vs) {
                    return Ok(());
                }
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
        if c.known {
            return self.carried_told(&on, &c.arms[0]);
        }
        if c.of.ty.sum().is_none() || c.arms.iter().any(|a| !a.shape.flat()) {
            return self.nested(t, c, on, tail);
        }
        let mut arms = Vec::new();
        for a in &c.arms {
            let tag = a.shape.tag();
            let mut form = match (tag, a.bind) {
                (None, _) => Form::Whole,
                (_, Some(_)) => Form::Carried,
                (_, None) => Form::Bare,
            };
            let name = tag.map_or(Sym::WHOLE_LOCAL, |n| Sym::of_fmt(format_args!("#{n}")));
            let mut bind = a.bind.map(|v| self.param(v, name, LocalKind::Temp));
            let apart = a.bind.map(|v| match &a.body.kind {
                Kind::Block(ss, _) if let Some(CoreStmt::Unpack(vs, Term { kind: Kind::Var(x), .. })) = ss.first() && *x == v => Apart::Positions(vs),
                _ => Apart::Whole(v),
            });
            self.arms += u32::from(bind.is_some());
            let body = self.taken_apart(&on, tag.zip(apart), |s| s.block(|s| s.result(&a.body, &t.ty, tail)));
            self.arms -= u32::from(bind.is_some());
            let mut body = body?;
            if let Some(apart) = apart
                && self.unread(apart, &mut body)
            {
                (bind, form) = (None, Form::Bare);
            }
            arms.push(Arm { tag, bind, form, body, own: Own::Unknown });
        }
        let span = self.span(t);
        Ok(self.run(&t.ty, Rhs::Case(Case { on, arms }), span))
    }

    /// `f` where `on` is taken apart as `apart` says.
    fn taken_apart<X>(&mut self, on: &Atom, apart: Option<(Sym, Apart<'t>)>, f: impl FnOnce(&mut Self) -> X) -> X {
        let (Atom::Local(l), Some(apart)) = (on, apart) else { return f(self) };
        let outer = self.apart.insert(*l, apart);
        let r = f(self);
        match outer {
            Some(was) => self.apart.insert(*l, was),
            None => self.apart.remove(l),
        };
        r
    }

    /// Whether `body`, the arm that takes its value `apart`, reads nothing of it: the positions without a
    /// name that it does not read are left out.
    fn unread(&self, apart: Apart, body: &mut Block) -> bool {
        let unread = |v: VarId| self.code.vars[v as usize].name.base.is_empty() && !self.read[v as usize];
        let Apart::Positions(vs) = apart else { return matches!(apart, Apart::Whole(v) if unread(v)) };
        let Some(StmtKind::Unpack(ls, _)) = body.stmts.first_mut().map(|s| &mut s.kind) else { return false };
        for (l, _) in ls.iter_mut().zip(vs).filter(|(_, v)| v.is_some_and(unread)) {
            *l = None;
        }
        let none = ls.iter().all(Option::is_none);
        if none {
            body.stmts.remove(0);
        }
        none
    }

    /// The field at the places `at` of `x`, read as `t`.
    fn field(&mut self, t: &'t Term, x: &Atom, at: &Places) -> R<Atom> {
        if let Atom::Local(l) = x
            && let Some((tag, apart)) = self.apart.get(l).copied()
        {
            let place = at.iter().find(|p| p.tag == tag);
            let v = match apart {
                Apart::Changed(c) if c.alias.tags.iter().zip(at.iter()).all(|(t, p)| t.name == p.tag) => return Ok(self.read_first(t, x, at.clone())),
                Apart::Whole(v) if place.is_some_and(|p| p.of == 1) => Some(v),
                Apart::Positions(vs) => place.filter(|p| p.of == vs.len()).and_then(|p| vs[p.at]),
                _ => None,
            };
            if let Some(v) = v.filter(|v| !self.again[*v as usize]) {
                return self.var(v);
            }
        }
        Ok(self.let_(t.ty.clone(), Rhs::Field(Field { on: x.clone(), at: at.clone(), takes: false }), self.span(t)))
    }

    /// The field at the places `at` of `x`, which the change around of that reads before its values run.
    fn read_first(&mut self, t: &'t Term, x: &Atom, at: Places) -> Atom {
        let k = self.fields.iter().rposition(|f| f.on == *x).expect("a change around");
        if let Some(a) = self.fields[k].at.get(&at[0].at) {
            return a.clone();
        }
        let l = self.local(Sym::EMPTY, t.ty.clone(), LocalKind::Temp);
        let span = self.span(t);
        let f = &mut self.fields[k];
        f.at.insert(at[0].at, Atom::Local(l));
        f.reads.push(stmt(StmtKind::Let(l, Rhs::Field(Field { on: x.clone(), at, takes: false })), span));
        Atom::Local(l)
    }

    /// The change `ch` of fields, called as `t` with `c`.
    fn change(&mut self, t: &'t Term, c: &'t core::Call, ch: &'t Changed) -> R<Atom> {
        let (of, values) = c.args.split_last().expect("the value changed");
        let on = self.value(of, false)?;
        let from = self.blocks.last().expect("a block").len();
        self.fields.push(Fields { on: on.clone(), at: Default::default(), reads: Vec::new() });
        let values = self.taken_apart(&on, Some((Sym::EMPTY, Apart::Changed(ch))), |s| s.values(values));
        let reads = self.fields.pop().expect("the fields read").reads;
        self.blocks.last_mut().expect("a block").splice(from..from, reads);
        let with = values?.into_iter().zip(ch.places.iter().cloned()).collect();
        Ok(self.let_(t.ty.clone(), Rhs::Change(Change { on, with, from: None }), self.span(t)))
    }

    // Functions.

    /// What `t` gives, a function written out as a closure of the run: for an argument read only by
    /// its call, or a variable without a name. `tail`: the call is in tail position and calls it at
    /// most once, in its own place.
    fn function(&mut self, t: &'t Term, tail: bool) -> R<Atom> {
        match self.in_run_of(t) {
            Some(f) => self.closure(t, f, ClosureKind::ByRef, tail),
            None => self.term(t, false),
        }
    }

    /// The function value `t` writes out, where it may run in the run it is written in: it shares that
    /// run, or nothing binds again what it copies.
    fn in_run_of(&self, t: &'t Term) -> Option<&'t Fn> {
        let Kind::Fn(f) = &t.kind else { return None };
        (f.holds == Holds::Shares || !f.uses.again).then_some(f)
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

    /// The closure the function value `f`, written as `of`, is.
    fn closure(&mut self, of: &'t Term, f: &'t Fn, kind: ClosureKind, tail: bool) -> R<Atom> {
        if let Kind::Apply(g, args) = &f.body.kind
            && let Kind::Var(v) = g.kind
            && !self.again[v as usize]
            && g.ty == of.ty
            && on_its_own(f, args)
        {
            return self.var(v);
        }
        let mut outer = Vec::new();
        let around = match kind {
            ClosureKind::ByRef => Around::Run(f.uses.depth, BTreeSet::new()),
            ClosureKind::Copy => {
                let mut copies: Vec<(LocalId, LocalId)> = Vec::new();
                let mut copy_of: rustc_hash::FxHashMap<LocalId, LocalId> = Default::default();
                for v in crate::sema::core::listed(f, &self.code.outer).iter() {
                    let Atom::Local(l) = self.var(*v)? else { continue };
                    outer.push((*v, l));
                    #[cfg(test)]
                    super::capture_looked();
                    let own = match copy_of.get(&l) {
                        Some(own) => *own,
                        None => {
                            let Local { name, ty, .. } = self.locals[l as usize].clone();
                            let own = self.local(name, ty, LocalKind::Capture);
                            copies.push((l, own));
                            copy_of.insert(l, own);
                            own
                        }
                    };
                    self.at[*v as usize] = Some(Atom::Local(own));
                }
                Around::Copy(copies)
            }
        };
        let name = if of.from.is_none() { Sym::Y_LOCAL } else { Sym::X_LOCAL };
        let params: Vec<LocalId> = f.params.iter().map(|p| self.param(*p, name, LocalKind::ClosureParam)).collect();
        self.around.push(around);
        let body = self.block(|s| s.result(&f.body, &f.body.ty, tail));
        let around = self.around.pop().expect("a function value");
        outer.into_iter().for_each(|(v, l)| self.at[v as usize] = Some(Atom::Local(l)));
        let id = match (definition(f).or(f.node).filter(|_| !f.uses.any), f.of) {
            (Some(n), _) => IdRule::Fixed(self.lw.key(n)),
            (None, Some(v)) => match self.var(v)? {
                Atom::Local(l) => IdRule::Same(l),
                _ => IdRule::None,
            },
            (None, None) => IdRule::None,
        };
        let name = of.from.map_or_else(|| Text::plain("step"), |n| self.node(n));
        if let (Around::Run(_, binds), Some(Around::Run(depth, outer))) = (&around, self.around.last_mut()) {
            outer.extend(binds.iter().filter(|(v, _)| self.code.outer[*v as usize] < *depth));
        }
        let (captures, binds) = match around {
            Around::Run(_, binds) => (Vec::new(), binds.into_iter().map(|(_, l)| l).collect()),
            Around::Copy(copies) => (copies, Vec::new()),
        };
        let c = Closure { kind, params, captures, id, name, body: body?, branch: false, own: Own::Unknown };
        let span = self.span(of);
        let a = self.let_(of.ty.clone(), Rhs::Closure(Box::new(c)), span);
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

    /// The function value `f` applied to `args`, all its parameters.
    fn apply(&mut self, f: Atom, args: Vec<Atom>, written: Option<Text>, span: Option<Span>) -> Atom {
        let r = self.ty(&f).params_of().1.clone();
        self.let_(r, Rhs::Apply(Apply { f, args, written }), span)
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
                if let Some(name) = r.direct.as_ref().and_then(tag_of_ctor) {
                    let positions = t.ty.sum().is_some_and(|s| s.positions(name));
                    self.makes |= self.arms > 0;
                    return Ok(self.let_(t.ty.clone(), Rhs::Tag(TagMake { name, value: Some(v), positions }), self.role_span("@convert", r)));
                }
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
            Calls::Inline(_) => unreachable!("a call expanded"),
        }
    }

    fn join(&mut self, t: &'t Term, c: &'t core::Call, r: &RoleCall, applies: bool, tail: bool) -> R<Atom> {
        let [step, x] = &c.args[..] else { return Err("a junction takes its step and a value".into()) };
        if applies {
            let Kind::Fn(f) = &step.kind else { return Err("the step of a junction is no function value written out".into()) };
            let x = self.function(x, false)?;
            return self.put(f, vec![x], tail && !converts_first(f));
        }
        let x = self.value(x, false)?;
        let step = self.function(step, false)?;
        let (types, dicts) = (c.types.clone(), self.dicts(c));
        let span = self.role_span("@junction", r);
        let rhs = match &r.direct {
            Some(b) if b.values_end(1) == 0 => {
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

    fn builtin(&mut self, t: &'t Term, c: &'t core::Call, b: &'t BuiltinRef, tail: bool) -> R<Atom> {
        if let Impl::Change(ch) = &b.imp {
            return self.change(t, c, ch.of.as_ref().ok_or("a change of no type")?);
        }
        if let Impl::Field(at) = &b.imp {
            let x = self.value(c.args.last().ok_or("a field of nothing")?, false)?;
            return self.field(t, &x, at);
        }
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
            self.makes |= self.arms > 0 && last.is_some();
            let positions = t.ty.sum().is_some_and(|s| s.positions(name));
            Rhs::Tag(TagMake { name, value: last, positions })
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
    matches!(ss.first(), Some(CoreStmt::Let(_, Term { kind: Kind::Call(c), .. })) if matches!(c.callee, Calls::Convert(_)) && on_its_own(f, &c.args))
}

/// Whether `args` are the parameters of `f`, in order.
fn on_its_own(f: &Fn, args: &[Term]) -> bool {
    args.len() == f.params.len() && args.iter().zip(&f.params).all(|(a, p)| matches!(a.kind, Kind::Var(v) if v == *p))
}

/// The number of the definition that `f`, or the function value it gives, only calls, on the
/// parameters of both.
fn definition(f: &Fn) -> Option<u64> {
    let (params, body) = match &f.body.kind {
        Kind::Fn(g) => (&g.params[..], &g.body),
        _ => (&[][..], &f.body),
    };
    let Kind::Call(c) = &body.kind else { return None };
    let core::Call { callee: Calls::Def(d), args, .. } = &**c else { return None };
    let own = || f.params.iter().chain(params);
    let calls = args.len() == own().count() && args.iter().zip(own()).all(|(a, p)| matches!(a.kind, Kind::Var(v) if v == *p));
    (d.late() && calls).then_some(d.serial.0)
}
