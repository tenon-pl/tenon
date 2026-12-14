//! The check of what is written by one judgement (`Judge::place`): what stands at a place, with or
//! without a value before it, as the constraints on types it makes (`solve`); one walk of the
//! text, after one that looks at no type (`marks`).
//!
//! - `mod.rs`: places, and what a function of a group is checked as.
//! - `step.rs`: what each way of writing gives.
//! - `marks.rs`: the walk before.
//! - `write.rs`: the core of it.
//! - `end.rs`: the signatures and what is needed, once solved.
//! - `faults.rs`: what is wrong; `text.rs`: the text it names.
//! - `check.rs`: what is checked, a group of functions or an item of a top level.

mod check;
mod end;
mod faults;
mod marks;
mod step;
mod text;
mod write;

use super::ast::{Args, Cell, Fun, Head, Holds, Pipe, Slot};
use super::core::draft::{close, take};
use super::core::{Holds as Kept, Kind, Stmt, Term, Var, VarId};
use super::defs::{Call, Def};
use super::solve::{At, Head as Con, Id, Reader, Reading, Reads, Solver, T, Types, Untold};
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::sym::{Full, Name};
use crate::types::traits::Trait;
use crate::types::{Rep, Ty};
use faults::Wrong;
use marks::{Mark, Marks, lacks, written};
use std::sync::Arc;
use write::{Goes, How, Open, function, read, scope, ty, type_of};

pub(crate) use faults::untold_value;
pub(crate) use check::{DefCheck, DefTypes, Items, Last, TopLocal, check_defs, defined_type, top_types};
pub(crate) use text::Origin;

pub(super) fn deep<R>(f: impl FnOnce() -> R) -> R {
    if stack_low() { on_new_stack(f) } else { f() }
}

/// A function of the group checked together, its types not generalized yet.
struct Own<'a> {
    full: Full,
    /// Those of its parameters but the last one.
    params: Vec<T>,
    /// What the body starts from or reads at the call.
    last: Option<T>,
    result: T,
    /// Its body gives a value.
    gives: bool,
    def: &'a DefCheck<'a>,
}

/// The value before what is read.
#[derive(Clone, Copy)]
struct Before {
    ty: T,
    var: VarId,
    /// The expression on it (`Judge::exprs`): the calls that read it share its junction.
    expr: Option<usize>,
    /// It is the value at the call of the `@inline` function whose body is read.
    at_call: bool,
}

impl Before {
    fn of(var: VarId, ty: T) -> Option<Before> {
        Some(Before { ty, var, expr: None, at_call: false })
    }
}

/// What is read once the type of its place is known.
#[derive(Clone, Copy)]
struct Later<'a> {
    p: &'a Pipe,
    i: u32,
    v: Option<Before>,
    to: Place<'a>,
    scope: usize,
    body: usize,
    unread: bool,
    /// Where its term goes.
    open: u32,
    /// For a call that lacks several parameters where a function is taken.
    several: Option<Several>,
}

#[derive(Clone, Copy)]
struct Several {
    /// The tuple of them.
    takes: T,
    gives: T,
}

/// The variables of a run, or of a function value that keeps copies of those around it.
#[derive(Default)]
struct Scope {
    up: Option<usize>,
    vars: FastMap<Name, (VarId, T)>,
}

/// What is needed of the implementations, looked up once the types are known.
enum Need<'a> {
    /// By a call of the function named.
    Trait(Arc<Trait>, T, Full),
    /// `==`, which compares values of this type.
    Compare(T, Full),
    Def(&'a Call, Vec<T>),
    /// What the function at this place in the group needs.
    Own(usize),
    /// What the `@junction` or `@convert` does.
    Role(Arc<Def>, Vec<T>),
}

/// The steps of one sequence: each with the value after it.
#[derive(Default)]
struct Steps {
    before: Vec<(Name, VarId)>,
    value: Option<VarId>,
    items: Vec<(Vec<Stmt>, Option<VarId>)>,
}

/// What an expression asks of the value before it at one call, the cell of that call and the term of
/// the value there.
struct Read<'a> {
    reader: Reader,
    cell: Option<&'a Cell>,
    open: u32,
}

#[derive(Default)]
struct Judge<'a> {
    own: Vec<Own<'a>>,
    marks: Vec<Mark>,
    /// The function of the group whose body is read.
    body: usize,
    scopes: Vec<Scope>,
    scope: usize,
    /// The readers of each expression under way, with the cell of each.
    exprs: Vec<Vec<Read<'a>>>,
    later: FastMap<Id, Later<'a>>,
    /// The expressions that take one value before them, each with the nodes of its readers.
    made: Vec<(&'a Cell, Vec<Option<&'a Cell>>)>,
    /// Each with the function whose body needs it and the cell of the call.
    needs: Vec<(usize, Option<&'a Cell>, Need<'a>)>,
    /// The variables of each body, of the types of the solver.
    codes: Vec<Vec<Var>>,
    /// The terms of the bodies of the group.
    bodies: Vec<Term>,
    steps: Steps,
    /// How many assignments were read.
    binds: usize,
    /// The function values, by the body and the first parameter, that bind variables of their own by
    /// the names of those around them.
    apart: rustc_hash::FxHashSet<(usize, VarId)>,
    /// What the terms `Kind::Later` are.
    open: Vec<Open<'a>>,
    /// The variables that are another, by their body.
    same: FastMap<(usize, VarId), VarId>,
    /// The types of variables that hold no function, as none is written for them.
    values: Vec<(u32, T)>,
    /// Those of parameters read as values where one with a function type written would be called.
    names: Vec<(u32, T)>,
    /// A value stands before what is read, though nothing written in it reads that.
    unread: bool,
    /// The bindings of the function variables, by body and variable, in the order of the text: the node
    /// and the type it is bound with.
    functions: FastMap<(usize, VarId), Vec<&'a Cell>>,
    /// The value the steps read leave.
    left: Option<Before>,
    /// What is wrong whatever the types are.
    wrong: Vec<(u32, Wrong<'a>)>,
    /// What was read, each with its first node: the bodies of the group, or the steps.
    texts: Vec<(u32, &'a Pipe)>,
    /// The functions taken where what is written is the body of one, by its node.
    places: Vec<(u32, T)>,
    /// The nodes written where a function that takes a function is taken, which read no value.
    whole: Vec<u32>,
    origin: Origin,
}

/// Where what is written goes: the type taken there, and as a signature declares it.
#[derive(Clone, Copy)]
struct Place<'a> {
    ty: T,
    decl: Option<&'a Ty>,
    /// What a conversion there is written at.
    at: Option<(&'a Cell, usize)>,
    /// It is what the body of a function written out gives.
    body: bool,
    /// What is written runs in a scope of its own.
    scope: bool,
    /// How a function value there holds the variables around it.
    holds: Kept,
    /// What gives the function taken there is evaluated where that is called.
    tail: bool,
}

impl Place<'_> {
    fn of<'a>(ty: T) -> Place<'a> {
        Place { ty, decl: None, at: None, body: false, scope: false, holds: Kept::Copies, tail: false }
    }

    /// Whether it is declared a type variable, which takes a value as it is.
    fn equal(&self) -> bool {
        matches!(self.decl, Some(Ty::Var(_)))
    }

    /// Whether what a function taken there gives is declared so.
    fn gives_equal(&self) -> bool {
        self.decl.and_then(|t| t.one_param()).is_some_and(|(_, r)| matches!(r, Ty::Var(_)))
    }
}

impl<'a> Reads for Judge<'a> {
    fn read(&mut self, s: &mut Solver, id: Id, how: Reading) {
        let Some(l) = self.later.get(&id).copied() else { return };
        (self.scope, self.body, self.unread) = (l.scope, l.body, l.unread);
        let t = match (l.several, how) {
            (None, Reading::Told) => self.place(s, l.p, l.i, l.v, l.to),
            (None, _) => {
                let t = self.value_at(s, l.p, l.i, l.v, l.to.body);
                self.goes(s, l.i, t, l.to, self.alone(l.p), l.p)
            }
            (Some(c), how) => {
                let Open::Is(t) = self.opened(l.open) else { unreachable!("the function of what a call lacks") };
                match how {
                    Reading::Step => self.lacking_step(s, t, c, &l),
                    _ => self.given(s, l.i, t, l.to, false, l.p),
                }
            }
        };
        self.open[l.open as usize] = Open::Is(t);
    }
}

fn one_param(types: &Types, t: T) -> Option<(T, T)> {
    match types.function(t) {
        Some(([a], r)) => Some((*a, r)),
        _ => None,
    }
}

/// The place of what is asked where the node `i` starts.
fn at(i: u32) -> At {
    At::from(2 * i + 1) << 32 | At::from(i)
}

/// The node whose place is `at`.
fn node_at(at: At) -> u32 {
    if at >> 32 & 1 == 1 { at as u32 } else { !(at as u32) }
}

/// Whether `p` is a name written alone.
fn alone(p: &Pipe) -> bool {
    match p {
        Pipe::Var(_) | Pipe::FnValue(_) => true,
        Pipe::App(_, args) => args.is_empty(),
        Pipe::Apply(a) => match &a.head {
            Head::Call { call: Pipe::App(_, args), .. } => written(args).is_empty(),
            Head::Value(_, args) => args.is_empty(),
            Head::Call { .. } => false,
        },
        _ => false,
    }
}

/// The cell that says how the value before goes to the step `p`.
fn feed_cell(p: &Pipe) -> Option<&Cell> {
    match p {
        Pipe::App(_, args) => Some(&args.cell),
        Pipe::Apply(a) => Some(&a.feed),
        Pipe::Var(Slot::Param(_, _, c) | Slot::Local(_, Holds::Fn(_, c))) => Some(c),
        _ => None,
    }
}

/// Whether what `p` gives is a tuple written out.
fn ends_in_tuple(p: &Pipe) -> bool {
    match p {
        Pipe::Tuple(..) => true,
        Pipe::Seq(ps) => ps.last().is_some_and(|q| deep(|| ends_in_tuple(q))),
        _ => false,
    }
}

impl<'a> Judge<'a> {
    fn wrong(&mut self, s: &mut Solver, i: u32, why: Wrong<'a>) -> Term {
        self.wrong.push((i, why));
        Term::new(Kind::Global(0), ty(s.types.made(Con::Wrong, &[])))
    }

    /// The place of what the value of the node `i` is asked: after all that is written in it.
    fn after(&self, i: u32) -> At {
        At::from(2 * self.mark(i).end) << 32 | At::from(!i)
    }

    fn mark(&self, i: u32) -> Mark {
        self.marks[i as usize]
    }

    /// Whether `p` is a name alone that may hold a function: not a variable without a type written.
    fn alone(&self, p: &Pipe) -> bool {
        let value = |x: &Slot| matches!(x, Slot::Local(_, Holds::Value)) && written_for(self.own.get(self.body).map(|o| o.def), x).is_none();
        alone(p) && !matches!(p, Pipe::Var(x) if value(x))
    }

    fn opened(&mut self, k: u32) -> Open<'a> {
        std::mem::replace(&mut self.open[k as usize], Open::Is(Term::new(Kind::Global(0), Ty::Nothing)))
    }

    /// A term of type `t` that `o` tells once the types are known.
    fn later(&mut self, o: Open<'a>, t: T) -> Term {
        self.open.push(o);
        Term::new(Kind::Later(self.open.len() as u32 - 1), ty(t))
    }

    /// A variable of the body `k`, of type `t`.
    fn variable(&mut self, k: usize, name: Name, t: T) -> VarId {
        let vars = &mut self.codes[k];
        vars.push(Var { name, ty: ty(t) });
        vars.len() as VarId - 1
    }

    fn made(&mut self, k: usize, t: T) -> VarId {
        self.variable(k, crate::sym::Sym::EMPTY.into(), t)
    }

    /// `t` held in a variable.
    fn hold(&mut self, t: Term, out: &mut Vec<Stmt>) -> (VarId, T) {
        let of = type_of(&t);
        let v = self.made(self.body, of);
        out.push(Stmt::Let(v, t));
        (v, of)
    }

    /// How a function value made of `p` at `to` is written.
    fn how(&self, p: &'a Pipe, to: &Place) -> How<'a> {
        let node = to.at.and_then(|(c, k)| crate::host::fun::node(p, Some((c.serial(), k))));
        How { holds: to.holds, tail: to.tail, all: false, node, from: Some(p) }
    }

    /// The value `t` of `p` goes to `to`.
    fn goes(&mut self, s: &mut Solver, i: u32, t: Term, to: Place<'a>, alone: bool, p: &'a Pipe) -> Term {
        let mut t = if to.scope { scope(t) } else { t };
        let have = type_of(&t);
        // The same type, not only one found equal later: nothing to ask.
        if have == to.ty && !matches!(s.types.head(have), None | Some(Con::Fn)) {
            return t;
        }
        if to.equal() {
            s.equal(self.after(i), have, to.ty);
            if let Kind::Fn(f) = &mut t.kind {
                f.node = self.how(p, &to).node;
            }
            return t;
        }
        let id = s.give(self.after(i), have, to.ty, false, alone);
        self.gone(id, t, to, p)
    }

    /// What is written, `t`, goes to `to`, where a function of one parameter is taken.
    fn given(&mut self, s: &mut Solver, i: u32, t: Term, to: Place<'a>, alone: bool, p: &'a Pipe) -> Term {
        let t = if to.scope { scope(t) } else { t };
        let id = s.give(self.after(i), type_of(&t), to.ty, to.gives_equal(), alone);
        self.gone(id, t, to, p)
    }

    fn gone(&mut self, id: Id, term: Term, to: Place<'a>, p: &'a Pipe) -> Term {
        let how = self.how(p, &to);
        self.later(Open::Goes(Goes { id, term, to: to.ty, how }), to.ty)
    }

    /// What `p`, the node at `i`, is at the place `to`, after the value `v`.
    fn place(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        deep(|| self.place_in(s, p, i, v, to))
    }

    fn place_in(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        if to.equal() {
            let t = self.value_at(s, p, i, v, to.body);
            return self.goes(s, i, t, to, false, p);
        }
        match s.types.head(to.ty) {
            None => self.place_open(s, p, i, v, to),
            Some(Con::Fn) if let Some(n) = self.macro_alone(p) => self.wrong(s, i, Wrong::Macro(n)),
            Some(Con::Fn) => match one_param(&s.types, to.ty) {
                Some((a, r)) => self.place_function(s, p, i, to, a, r),
                None => {
                    let t = self.itself(s, p, i);
                    self.goes(s, i, t, to, self.alone(p), p)
                }
            },
            Some(Con::Tuple) if ends_in_tuple(p) => self.place_tuple(s, p, i, v, to),
            Some(_) => {
                let t = self.value_at(s, p, i, v, to.body);
                self.goes(s, i, t, to, false, p)
            }
        }
    }

    /// A place whose type is not known: where that decides how `p` is read, it waits.
    fn place_open(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        let m = self.mark(i);
        let reads = m.reads || !m.gives;
        if !reads && !ends_in_tuple(p) {
            let t = match p {
                Pipe::Var(_) => self.itself(s, p, i),
                _ => self.value_at(s, p, i, v, to.body),
            };
            return self.goes(s, i, t, to, self.alone(p), p);
        }
        let untold = if !reads || to.body || v.is_none() && !m.inner { Untold::Value } else { Untold::Error };
        self.foresee(s, p);
        let id = s.read(self.after(i), to.ty, untold);
        let t = self.later(Open::Is(Term::new(Kind::Global(0), Ty::Nothing)), to.ty);
        self.wait(id, p, i, v, to, None);
        t
    }

    /// `p` is read, as the term made last, once the constraint `id` tells how.
    fn wait(&mut self, id: Id, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>, several: Option<Several>) {
        let open = self.open.len() as u32 - 1;
        self.later.insert(id, Later { p, i, v, to, scope: self.scope, body: self.body, unread: self.unread, open, several });
    }

    /// Binds the variables `p`, read later, binds, for what follows it.
    fn foresee(&mut self, s: &mut Solver, p: &'a Pipe) {
        deep(|| match p {
            Pipe::Bind(x, q, ..) => {
                self.foresee(s, q);
                if let Slot::Local(n, _) = x {
                    self.var(s, *n);
                }
            }
            Pipe::Unpack(xs, q, _) => {
                self.foresee(s, q);
                for x in xs.iter() {
                    if let Slot::Local(n, _) = x {
                        self.var(s, *n);
                    }
                }
            }
            Pipe::Seq(ps) => ps.iter().for_each(|q| self.foresee(s, q)),
            Pipe::Tuple(ps, _) => ps.iter().for_each(|(q, _)| self.foresee(s, q)),
            Pipe::App(_, args) => args.iter().for_each(|q| self.foresee(s, q)),
            Pipe::Apply(a) => match &a.head {
                Head::Call { call, .. } => self.foresee(s, call),
                Head::Value(_, args) => args.iter().for_each(|(q, _)| self.foresee(s, q)),
            },
            _ => {}
        })
    }

    /// `p` where a function of `a` giving `r` is taken.
    fn place_function(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, to: Place<'a>, a: T, r: T) -> Term {
        let m = self.mark(i);
        // A function's name is that function.
        let name = self.alone(p) && !matches!(p, Pipe::Var(Slot::Global(_) | Slot::Given(_)));
        let takes = matches!(s.types.head(a), Some(Con::Fn));
        if name || takes {
            if takes {
                self.whole.push(i);
            }
            let t = self.itself(s, p, i);
            let t = self.given(s, i, t, to, self.alone(p), p);
            if let (false, Some(Open::Goes(g))) = (takes, self.open.last_mut()) {
                g.how.all = true;
            }
            return t;
        }
        if self.lacks_several(p) && !m.inner {
            let t = self.beside(|j| j.value(s, p, i, None));
            let Some((ps, gives)) = s.types.function(type_of(&t)).map(|(ps, r)| (ps.to_vec(), r)) else { return self.given(s, i, t, to, false, p) };
            let takes = s.types.tuple(&ps);
            let id = s.lacks(self.after(i), &ps, gives, to.ty);
            let t = self.later(Open::Is(t), to.ty);
            self.wait(id, p, i, None, to, Some(Several { takes, gives }));
            return t;
        }
        let reads = m.reads || !m.gives;
        if reads || ends_in_tuple(p) {
            let decl = to.decl.and_then(|t| t.one_param()).map(|(_, r)| r);
            let x = self.made(self.body, a);
            self.places.push((i, to.ty));
            let scope = to.holds == Kept::Copies && matches!(p, Pipe::Apply(_));
            let body = Place { ty: r, decl, body: true, scope, holds: Kept::Copies, tail: false, ..to };
            let t = self.copied(to.holds, |j| match reads {
                true => j.body(s, p, i, Before::of(x, a), body),
                false => j.beside(|j| j.place(s, p, i, None, body)),
            });
            return self.how(p, &to).on(function(to.holds, vec![x], t, ty(to.ty)));
        }
        let t = self.beside(|j| j.value(s, p, i, None));
        self.given(s, i, t, to, false, p)
    }

    /// `f`, what it binds its own where the function value it writes copies the variables around it.
    fn copied<R>(&mut self, holds: Kept, f: impl FnOnce(&mut Self) -> R) -> R {
        match holds {
            Kept::Copies => self.inside(f),
            Kept::Shares => f(self),
        }
    }

    /// The function `whole` of what a call lacks, as a step on the value the function taken is given.
    fn lacking_step(&mut self, s: &mut Solver, mut whole: Term, c: Several, l: &Later<'a>) -> Term {
        let Some((a, r)) = one_param(&s.types, l.to.ty) else { return whole };
        let (out, fills) = (s.types.unknown(), s.types.unknown());
        let id = s.join(at(l.i), a, &[Reader { takes: c.takes, equal: false }], c.gives, fills, out);
        let (x, p) = (self.made(self.body, a), self.made(self.body, fills));
        let mut stmts = Vec::new();
        let y = self.later(Open::Fed { join: id, reader: 0, of: p, have: fills, takes: c.takes }, c.takes);
        while let Kind::Block(ss, Some(t)) = &mut whole.kind {
            stmts.append(ss);
            whole = take(t);
        }
        let Kind::Fn(f) = &mut whole.kind else { unreachable!("a function of what is lacked") };
        f.params.iter().for_each(|v| self.codes[self.body][*v as usize].name = crate::sym::Sym::EMPTY.into());
        if self.apart.remove(&(self.body, f.params[0])) && l.to.holds == Kept::Copies {
            self.apart.insert((self.body, x));
        }
        stmts.insert(0, Stmt::Unpack(f.params.iter().map(|v| Some(*v)).collect(), y));
        let mut body = take(&mut f.body);
        body.from.get_or_insert_with(|| l.p.clone());
        let passes = body.ty == Ty::Nothing;
        let step = function(Kept::Shares, vec![p], close(stmts, Some(body)), ty(fills));
        let t = self.later(Open::Join { id, of: x, step, passes }, out);
        let t = if l.to.holds == Kept::Copies { scope(t) } else { t };
        let id = match l.to.gives_equal() {
            true => s.equal(self.after(l.i), out, r),
            false => s.put(self.after(l.i), out, r),
        };
        let t = self.gone(id, t, Place { ty: r, at: l.to.at, ..Place::of(r) }, l.p);
        self.how(l.p, &l.to).on(function(l.to.holds, vec![x], t, ty(l.to.ty)))
    }

    /// `p` where the function it is is taken.
    pub(super) fn itself(&mut self, s: &mut Solver, p: &'a Pipe, i: u32) -> Term {
        match p {
            Pipe::Var(x) => self.slot(s, x).from(p),
            _ => self.value(s, p, i, None),
        }
    }

    /// `f`, what it reads beside a value that it does not take.
    pub(super) fn beside<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let unread = std::mem::replace(&mut self.unread, true);
        let r = f(self);
        self.unread = unread;
        r
    }

    /// What `p`, the body of a function, gives on `v` goes to `to`: it is no body once more where that
    /// is a function.
    fn body(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        if ends_in_tuple(p) {
            return self.place(s, p, i, v, to);
        }
        let t = self.value_at(s, p, i, v, true);
        self.goes(s, i, t, to, false, p)
    }

    /// The `@inline` function `p` is the name of, written alone and lacking parameters.
    fn macro_alone(&self, p: &Pipe) -> Option<crate::sym::Sym> {
        match p {
            Pipe::App(f, args) => Some((f, args)),
            Pipe::Apply(a) => a.written_call(),
            _ => None,
        }
        .and_then(|(f, args)| match f {
            Fun::Def(c) if c.def.inline && written(args).is_empty() && self.lacking(f, 0) > 0 => Some(c.def.name),
            _ => None,
        })
    }

    /// Whether `p` is a call with arguments written that lacks several parameters.
    fn lacks_several(&self, p: &Pipe) -> bool {
        let (f, args) = match p {
            Pipe::App(f, args) => (f, args),
            Pipe::Apply(a) => match &a.head {
                Head::Call { call: Pipe::App(f, args), .. } => (f, args),
                _ => return a.holes.len() > 1,
            },
            _ => return false,
        };
        let (sig, n) = (marks::sig(f), written(args).len());
        self.lacking(f, n) > 1 && n > 0 && sig.params.last().is_none_or(|p| p.rep == Rep::One)
    }

    /// How many parameters a call of `f` with `n` arguments lacks.
    fn lacking(&self, f: &Fun, n: usize) -> usize {
        match self.own_at(f).map(|k| &self.own[k]) {
            Some(o) => (o.params.len() + usize::from(o.last.is_some())).saturating_sub(n),
            None => lacks(marks::sig(f), n),
        }
    }

    /// The place in the group of the function `f` is.
    fn own_at(&self, f: &Fun) -> Option<usize> {
        match f {
            Fun::Def(c) if !self.own.is_empty() => self.own.iter().position(|o| c.def.is_full(o.full)),
            _ => None,
        }
    }

    /// `p`, which ends in a tuple written out, where a tuple is taken: each position is a place.
    fn place_tuple(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        let at = Place { at: None, scope: false, tail: false, holds: Kept::Copies, ..to };
        let t = match p {
            Pipe::Seq(ps) => {
                let last = ps.last().expect("a step");
                let mut out = Vec::new();
                let (v, k) = self.steps(s, ps, i + 1, v, &mut out);
                let t = self.place(s, last, k, v, at);
                scope(close(out, Some(t)))
            }
            Pipe::Tuple(ps, cell) => {
                let ts = s.types.parts(to.ty).to_vec();
                if ts.len() != ps.len() {
                    let t = self.value(s, p, i, v);
                    return self.goes(s, i, t, to, false, p);
                }
                let decls = to.decl.and_then(|t| t.positions());
                let mut k = i + 1;
                let mut all = Vec::with_capacity(ps.len());
                for (n, ((q, _), t)) in ps.iter().zip(ts).enumerate() {
                    all.push(self.place(s, q, k, v, Place { ty: t, decl: decls.map(|d| &d[n]), at: Some((cell, n)), ..at }));
                    k = self.mark(k).end;
                }
                Term::new(Kind::Tuple(all), ty(to.ty)).from(p)
            }
            _ => unreachable!("a tuple written out"),
        };
        if to.scope { scope(t) } else { t }
    }
}

/// The type written for the parameter of `def` a variable is, `Some(None)` for one without; none for
/// another variable.
fn written_for<'a>(def: Option<&'a DefCheck<'a>>, x: &Slot) -> Option<Option<&'a Ty>> {
    let d = def?;
    let k = match x {
        Slot::Param(k, ..) => *k,
        Slot::Local(n, Holds::Value) => d.names.iter().position(|m| Name::from(*m) == *n)?,
        _ => return None,
    };
    Some(d.params.get(k)?.as_ref())
}

/// Whether a function type is written for the variable `x`.
fn typed_fn<'a>(def: Option<&'a DefCheck<'a>>, x: &Slot) -> bool {
    matches!(x, Slot::Local(_, Holds::Fn(..))) || matches!(written_for(def, x), Some(Some(Ty::Fn(..))))
}

/// `t` written in the text, its type variables and each `_` unknowns.
pub(super) fn read_ty(s: &mut Solver, t: &Ty) -> T {
    let mut vars: FastMap<u32, T> = FastMap::default();
    s.types.of(t, &mut |types, k| *vars.entry(k).or_insert_with(|| types.unknown()))
}

/// The steps `ps` read after those that bound the variables `locals` and gave a value of type
/// `previous`; `before`, steps read and solved already, which messages name.
fn steps<'a>(s: &mut Solver, origin: Origin, locals: &[TopLocal], previous: Option<&Ty>, before: &[&'a Pipe], ps: &[&'a Pipe]) -> Judge<'a> {
    let mut j = Judge { origin, codes: vec![Vec::new()], scopes: vec![Scope::default()], ..Judge::default() };
    for (n, t) in locals {
        let t = read_ty(s, t);
        let v = j.variable(0, *n, t);
        j.scopes[0].vars.insert(*n, (v, t));
        j.steps.before.push((*n, v));
    }
    let mut v = previous.and_then(|t| {
        let t = read_ty(s, t);
        Before::of(j.made(0, t), t)
    });
    j.steps.value = v.map(|v| v.var);
    for p in before {
        j.texts.push((j.marks.len() as u32, *p));
        j.marks = Marks::of(&j.own, None, std::mem::take(&mut j.marks), p).1;
    }
    for p in ps {
        let i = j.marks.len() as u32;
        j.texts.push((i, *p));
        j.marks = Marks::of(&j.own, None, std::mem::take(&mut j.marks), p).1;
        let mut out = Vec::new();
        if let Some(t) = j.step(s, p, i, v, &mut out) {
            let (x, t) = j.hold(t, &mut out);
            v = Before::of(x, t);
        }
        j.steps.items.push((out, v.map(|v| v.var)));
    }
    j.left = v;
    j
}

/// The functions `group` read: their types, not solved, and what their bodies ask.
fn group<'a>(s: &mut Solver, group: &'a [DefCheck<'a>]) -> Judge<'a> {
    let mut j = Judge::default();
    for d in group {
        let mut vars: FastMap<u32, T> = FastMap::default();
        let mut of = |s: &mut Solver, t: &Ty| {
            if !d.link {
                vars.clear();
            }
            s.types.of(t, &mut |types, k| *vars.entry(k).or_insert_with(|| types.unknown()))
        };
        let mut ps: Vec<T> = Vec::with_capacity(d.params.len());
        for t in d.params {
            let t = match t {
                Some(t) => of(s, t),
                None => s.types.unknown(),
            };
            ps.push(t);
        }
        let last = match (d.lead, d.last) {
            (Some(i), _) => Some(ps[i]),
            (None, Some(Ty::Nothing)) => None,
            (None, Some(t)) => Some(of(s, t)),
            (None, None) => Some(s.types.unknown()),
        };
        let result = match d.result {
            Some(t) => of(s, t),
            None => s.types.unknown(),
        };
        let k = j.codes.len();
        j.codes.push(Vec::new());
        // The variables of the parameters come first, in the order a call gives them.
        let order = (0..ps.len()).filter(|i| Some(*i) != d.lead).chain(d.lead);
        let vars = order.map(|i| {
            let n = Name::from(d.names[i]);
            (n, (j.variable(k, n, ps[i]), ps[i]))
        });
        let vars = vars.collect();
        j.scopes.push(Scope { up: None, vars });
        if let (None, Some(t)) = (d.lead, last) {
            j.made(k, t);
        }
        let params = ps.iter().enumerate().filter(|(i, _)| Some(*i) != d.lead).map(|(_, t)| *t).collect();
        j.own.push(Own { full: d.full, params, last, result, gives: !d.silent && d.result != Some(&Ty::Nothing), def: d });
    }
    let starts = loop {
        j.marks.clear();
        let mut same = true;
        let mut starts = Vec::with_capacity(group.len());
        for (k, d) in group.iter().enumerate() {
            starts.push(j.marks.len() as u32);
            let (m, all) = Marks::of(&j.own, Some(d), std::mem::take(&mut j.marks), d.body);
            j.marks = all;
            if j.own[k].gives && !m.gives {
                (j.own[k].gives, same) = (false, false);
            }
        }
        if same {
            break starts;
        }
    };
    for o in j.own.iter_mut().filter(|o| !o.gives) {
        o.result = s.types.made(Con::Nothing, &[]);
    }
    for (k, d) in group.iter().enumerate() {
        (j.body, j.scope) = (k, k);
        j.texts.push((starts[k], d.body));
        let (result, i) = (j.own[k].result, starts[k]);
        let x = j.own[k].params.len() as VarId;
        let v = j.own[k].last.filter(|_| d.lead.is_none()).map(|ty| Before { ty, var: x, expr: None, at_call: true });
        let t = if d.result.is_some() && j.own[k].gives {
            j.place(s, d.body, i, v, Place { scope: true, ..Place::of(result) })
        } else {
            let mut out = Vec::new();
            let t = j.step(s, d.body, i, v, &mut out);
            if let Some(t) = &t {
                if !j.own[k].gives && !d.silent && !j.mark(i).gives {
                    j.wrong(s, i, Wrong::Body);
                }
                match d.result == Some(&Ty::Nothing) && !d.silent {
                    true => _ = j.wrong(s, i, Wrong::Gives(type_of(t))),
                    false if j.own[k].gives => _ = s.equal(j.after(i), result, type_of(t)),
                    false => {}
                }
            }
            scope(close(out, t))
        };
        j.bodies.push(t);
    }
    j
}
