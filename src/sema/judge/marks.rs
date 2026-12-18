//! What is written, without types: for each node whether it reads the value before it and whether
//! it gives one. Nodes are numbered in the order of the text; those inside a node follow it, up to
//! its `end`.

use super::step::{open_field, reads_alike};
use super::{DefCheck, Judge, Owns, Place, deep, written_for};
use crate::sema::ast::{Args, Builds, Fun, Holds, Pipe, Slot};
use crate::sema::solve::{Head, Solver, T, Types};
use crate::types::sums::Form;
use crate::types::{Rep, Sig, Ty};

/// Whether something reads the value before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Depends {
    #[default]
    No,
    /// Only where no function is taken at a place whose type the text does not tell.
    Hangs,
    Yes,
}

impl Depends {
    pub(super) fn any(self) -> bool {
        self != Depends::No
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mark {
    /// It reads the value before it: a call in it, not in a place that takes a function, lacks a
    /// parameter.
    pub(super) reads: Depends,
    /// So does one of its arguments, a step of it; where none does, a call is the same function
    /// whether it is read as a value or where a function is taken.
    pub(super) inner: Depends,
    /// It gives a value of its own; else the one before it passes on.
    pub(super) gives: bool,
    pub(super) end: u32,
}

pub(super) fn sig(f: &Fun) -> &Sig {
    f.sig()
}

/// What stands before a node.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Before {
    #[default]
    Nothing,
    /// The value at the call of the `@inline` function whose body is read, which a parameter written
    /// alone does not read.
    Call,
    Value,
}

/// Whether `p` gives a value of its own, where a value stands `before` it or none; a call of a
/// function without a result that lacks arguments and has none before it is the function.
pub(crate) fn gives(p: &Pipe, before: bool) -> bool {
    deep(|| match p {
        Pipe::Bind(..) | Pipe::Unpack(..) | Pipe::Name(_) => false,
        Pipe::App(f, args) => !gives_nothing(f) || !before && lacking(f, args.len()) > 0,
        Pipe::Seq(ps) => ps.iter().any(|q| gives(q, before)),
        _ => true,
    })
}

/// Whether the body `p` of `def`, or a step of it, gives a value whatever the functions `own` of its
/// group do; where not, it does if one of those added to `on` gives one.
pub(super) fn giving(own: &Owns, def: &DefCheck, p: &Pipe, on: &mut Vec<usize>) -> bool {
    deep(|| match p {
        Pipe::Seq(ps) => ps.iter().any(|q| giving(own, def, q, on)),
        Pipe::Bind(..) | Pipe::Unpack(..) | Pipe::Name(_) => false,
        Pipe::Apply(x, _) => super::fn_type(Some(def), x).is_none_or(|t| *t.params_of().1 != Ty::Nothing),
        // No step before it gives a value, so it is the function where it lacks arguments.
        Pipe::App(f, args) if def.stands() == Before::Nothing && lacking(f, args.len()) > 0 => true,
        Pipe::App(f, _) => match own.at(f) {
            Some(k) => {
                on.push(k);
                false
            }
            None => !gives_nothing(f),
        },
        Pipe::Tuple(..) | Pipe::Bracket(..) | Pipe::Var(_, _) | Pipe::Lit(_) => true,
    })
}

/// Whether the step `p`, of no function of a group being checked, reads the value before it.
pub(crate) fn reads(p: &Pipe) -> bool {
    Marks::of(&Owns::default(), None, Before::Value, Vec::new(), p).0.reads.any()
}

/// Whether a call of `f` gives no value; of a name the check chooses the function of, whether none does.
fn gives_nothing(f: &Fun) -> bool {
    match f {
        Fun::Open(o) => o.gives_nothing(),
        f => sig(f).gives_nothing(),
    }
}

/// How many parameters a call of `f` with `n` arguments lacks; of a name the check chooses the function
/// of, the most any of them lacks.
pub(super) fn lacking(f: &Fun, n: usize) -> usize {
    match f {
        Fun::Open(o) => open_lacking(o, n),
        f => lacks(sig(f), n),
    }
}

fn open_lacking(o: &crate::sema::ast::OpenName, n: usize) -> usize {
    o.all.iter().map(|g| lacks(sig(g), n)).max().unwrap_or(0)
}

/// How many parameters a call of the signature `s` with `n` arguments lacks.
pub(super) fn lacks(s: &Sig, n: usize) -> usize {
    let all = s.params.len() + usize::from(s.last.is_some());
    match s.params.last().is_some_and(|p| p.rep == Rep::Many) {
        true if s.last.is_some() => 1,
        true if s.gives_nothing() && n == 0 => all,
        true => 0,
        false => all.saturating_sub(n),
    }
}

pub(super) fn cases(f: &Fun) -> Option<&crate::types::sums::Cases> {
    match f {
        Fun::Builtin(b) => crate::types::sums::cases(b),
        Fun::Def(_) | Fun::Open(_) => None,
    }
}

/// The change of fields `f` is.
pub(super) fn changes(f: &Fun) -> Option<&crate::types::sums::Changes> {
    match f {
        Fun::Builtin(b) => crate::types::sums::changes(b),
        Fun::Def(_) | Fun::Open(_) => None,
    }
}

/// Whether the operand `p` in the body of an operator is one of its own, given on as it is.
pub(super) fn handed_on(def: Option<&DefCheck>, p: &Pipe) -> bool {
    def.is_some_and(|d| d.infix) && matches!(p, Pipe::Var(x, _) if written_for(def, x).is_some())
}

/// What is taken where something is written.
#[derive(Clone, Copy)]
enum To<'t> {
    Value,
    /// Nothing tells so far: the type, where it is one of the solver.
    Open(Option<T>),
    /// A function; its `body` is what is written where it has one parameter, no function itself.
    Function { body: bool },
    /// A tuple of these types, declared by a signature or not (`To::of`).
    Tuple(&'t [Ty], bool),
    Found(&'t Types, &'t [T]),
    /// Another type, declared by a signature or not.
    Of(&'t Ty, bool),
    /// Another type the solver knows the head of.
    Known(&'t Types, T),
}

impl<'t> To<'t> {
    /// A type variable a signature declares takes a value; any other, as `_`, is open.
    fn of(t: &'t Ty, declared: bool) -> To<'t> {
        match t {
            Ty::Fn(ps, _) => To::Function { body: ps.len() == 1 && !matches!(ps[0], Ty::Fn(..)) },
            Ty::Var(_) if !declared => To::Open(None),
            t => t.positions().map_or(To::Of(t, declared), |ts| To::Tuple(ts, declared)),
        }
    }

    fn found(types: &'t Types, t: T) -> To<'t> {
        match types.head(t) {
            None if types.untold(t) => To::Open(Some(t)),
            Some(Head::Fn) => To::Function { body: matches!(types.parts(t), [a, _] if types.function(*a).is_none()) },
            Some(Head::Tuple) => To::Found(types, types.parts(t)),
            Some(_) => To::Known(types, t),
            None => To::Value,
        }
    }

    /// What an element of a bracket literal built by `b` takes where the whole goes there.
    fn element(self, b: &Builds) -> To<'t> {
        match self {
            To::Open(_) => self,
            To::Of(t, declared) => b.element_of(t).map_or(To::Value, |e| To::of(e, declared)),
            To::Known(types, t) => super::bracket::element_found(types, b, t).map_or(To::Value, |e| To::found(types, e)),
            _ => To::Value,
        }
    }

    /// What the position `k` of a tuple of `n` takes where the whole goes there.
    fn position(self, n: usize, k: usize) -> To<'t> {
        match self {
            To::Open(_) => self,
            To::Tuple(ts, declared) if ts.len() == n => To::of(&ts[k], declared),
            To::Found(types, ts) if ts.len() == n => To::found(types, ts[k]),
            _ => To::Value,
        }
    }
}

pub(super) struct Marks<'o> {
    own: &'o Owns<'o>,
    def: Option<&'o DefCheck<'o>>,
    before: Before,
    pub(super) all: Vec<Mark>,
    /// The number of the first of `all`.
    first: u32,
    /// The nodes found to be where a function is taken, in order.
    functions: &'o [u32],
    /// The types known so far and the body read, and the open ones that a reading hangs on.
    found: Option<(&'o Judge<'o>, &'o Solver, usize)>,
    on: Vec<T>,
    /// A name whose function is chosen is marked as that function.
    chosen: bool,
}

impl<'o> Marks<'o> {
    /// The marks of `p`, the calls of the functions `own` of the group read by what is said so far of
    /// each giving a value; `def`, the one whose body `p` is.
    pub(super) fn of(own: &'o Owns<'o>, def: Option<&'o DefCheck<'o>>, before: Before, all: Vec<Mark>, p: &Pipe) -> (Mark, Vec<Mark>) {
        let mut m = Marks { own, def, before, all, first: 0, functions: &[], found: None, on: Vec::new(), chosen: false };
        let r = m.mark(p, To::Value);
        (r, m.all)
    }

    /// Those of `p`, a part of the text of the body `k` after the nodes `all` from the node `first` on, by
    /// the types `s` knows, once it is known which nodes are `functions`.
    pub(super) fn solved(j: &'o Judge<'o>, s: &'o Solver, k: usize, functions: &'o [u32], before: Before, (first, all): (u32, Vec<Mark>), p: &Pipe) -> Vec<Mark> {
        let mut m = Marks { own: &j.own, def: j.own.get(k).map(|o| o.def), before, all, first, functions, found: Some((j, s, k)), on: Vec::new(), chosen: true };
        m.mark(p, To::Value);
        m.all
    }

    /// Those of `p`, the node `first`, written in the body under way at the place `to`, none where it is
    /// read in that of the step around it, by the types known so far, and the open ones met where it may read
    /// the value before it. As for every argument, what a signature declares is taken, not what the call
    /// makes of its type variables.
    pub(super) fn again(j: &'o Judge<'o>, s: &'o Solver, first: u32, before: Before, to: Option<&Place>, p: &Pipe) -> (Vec<Mark>, Vec<T>) {
        let mut m = Marks { own: &j.own, def: j.def(), before, all: Vec::new(), first, functions: &[], found: Some((j, s, j.body)), on: Vec::new(), chosen: false };
        m.value(p, to.map_or(To::Value, |to| to.decl.map_or_else(|| To::found(&s.types, to.ty), |t| To::of(t, true))));
        (m.all, m.on)
    }

    /// The mark of `p`, the node `first`, the body of a function of the value given, a name whose function is
    /// chosen marked as that function.
    pub(super) fn picked(j: &'o Judge<'o>, s: &'o Solver, first: u32, p: &Pipe) -> Mark {
        let mut m = Marks { own: &j.own, def: j.def(), before: Before::Value, all: Vec::new(), first, functions: &[], found: Some((j, s, j.body)), on: Vec::new(), chosen: true };
        m.mark(p, To::Value)
    }

    /// The marks of `p`, at the place `to`.
    fn mark(&mut self, p: &Pipe, to: To) -> Mark {
        deep(|| {
            let i = self.all.len();
            self.all.push(Mark::default());
            let (reads, inner, gives) = self.node(p, to);
            let m = Mark { reads, inner, gives, end: self.first + self.all.len() as u32 };
            self.all[i] = m;
            m
        })
    }

    /// `mark` after `before`.
    fn mark_after(&mut self, before: Before, p: &Pipe, to: To) -> Mark {
        let outer = std::mem::replace(&mut self.before, before);
        let m = self.mark(p, to);
        self.before = outer;
        m
    }

    /// Whether the value `p` gives where `to` is taken depends on the one before.
    fn value(&mut self, p: &Pipe, to: To) -> Depends {
        let before = match to {
            To::Function { body: true } => Before::Value,
            To::Function { .. } => Before::Nothing,
            _ => self.before,
        };
        self.value_after(before, p, to)
    }

    /// `value` after `before`.
    fn value_after(&mut self, before: Before, p: &Pipe, to: To) -> Depends {
        let i = self.first + self.all.len() as u32;
        let m = self.mark_after(before, p, to);
        match self.functions.binary_search(&i).is_ok() {
            true => Depends::No,
            false if !m.gives => Depends::Yes,
            false => m.reads,
        }
    }

    /// Whether `p`, written where `to` is taken, reads the value before what it is written in.
    fn placed(&mut self, p: &Pipe, to: To) -> Depends {
        let on = self.on.len();
        let reads = self.value(p, to);
        match to {
            To::Function { .. } => {
                self.on.truncate(on);
                Depends::No
            }
            To::Open(t) if reads.any() => {
                self.on.extend(t);
                Depends::Hangs
            }
            _ => reads,
        }
    }

    fn node(&mut self, p: &Pipe, to: To) -> (Depends, Depends, bool) {
        match p {
            Pipe::Seq(ps) => {
                let (mut reads, mut inner, mut gives, outer) = (Depends::No, Depends::No, false, self.before);
                for (n, q) in ps.iter().enumerate() {
                    let m = self.mark(q, if n + 1 == ps.len() { to } else { To::Value });
                    // A parameter without a type written as a step is a function called on the value.
                    let called = self.before == Before::Value && matches!(q, Pipe::Var(x, _) if written_for(self.def, x) == Some(None));
                    if !gives {
                        reads = reads.max(if called { Depends::Yes } else { m.reads });
                        inner = inner.max(m.reads);
                    }
                    gives |= m.gives;
                    if m.gives {
                        self.before = Before::Value;
                    }
                }
                self.before = outer;
                (reads, inner, gives)
            }
            Pipe::Tuple(ps, _, Some(_)) if ps.len() == 1 => {
                let k = self.all.len();
                let reads = self.value(&ps[0], to);
                (reads, reads, self.all[k].gives)
            }
            Pipe::Tuple(ps, _, fields) => {
                let mut reads = Depends::No;
                for (n, q) in ps.iter().enumerate() {
                    let r = self.placed(q, to.position(ps.len(), position(fields, n)));
                    if !matches!(q, Pipe::Var(_, _)) {
                        reads = reads.max(r);
                    }
                }
                (reads, reads, true)
            }
            Pipe::Bracket(ps, _, b) => {
                let mut reads = Depends::No;
                for q in ps.iter() {
                    let r = self.placed(q, to.element(b));
                    if !matches!(q, Pipe::Var(_, _)) {
                        reads = reads.max(r);
                    }
                }
                (reads, reads, true)
            }
            Pipe::Bind(Slot::Local(_, Holds::Fn(..)), q, ..) if !crate::sema::ast::is_given(q) => {
                self.mark_after(Before::Value, q, To::Value);
                (Depends::No, Depends::No, false)
            }
            Pipe::Bind(Slot::Global(k), q, _, w) => {
                let reads = match crate::interp::vars::type_of(*k) {
                    Some(t) => self.value(q, To::of(&t, true)),
                    None => self.value(q, written(w.as_deref())),
                };
                (reads, reads, false)
            }
            Pipe::Bind(_, q, _, w) | Pipe::Unpack(_, q, w) => {
                let reads = self.value(q, written(w.as_deref()));
                (reads, reads, false)
            }
            Pipe::App(f, args) => self.call(f, args),
            Pipe::Apply(x, args) => {
                let (ps, r) = super::fn_type(self.def, x).map(Ty::params_of).map_or((&[][..], None), |(ps, r)| (ps, Some(r)));
                let mut reads = Depends::No;
                for (n, q) in args.iter().enumerate() {
                    let found = self.found.and_then(|(j, s, k)| Some(To::found(&s.types, j.argument(s, k, x, n)?)));
                    let to = found.unwrap_or(ps.get(n).map_or(To::Open(None), |t| To::of(t, false)));
                    let r = self.placed(q, to);
                    // It may be the function taken there, which reads no value at the call of the body.
                    let open = r == Depends::Hangs && self.before == Before::Call && matches!(to, To::Open(_)) && !crate::sema::ast::is_op(q);
                    reads = reads.max(if open { Depends::No } else { r });
                }
                (if args.len() < ps.len().max(1) { Depends::Yes } else { reads }, reads, r != Some(&Ty::Nothing))
            }
            Pipe::Name(_) => (Depends::Yes, Depends::Yes, false),
            Pipe::Var(x, _) => (if super::typed_fn(self.def, x) { Depends::Yes } else { Depends::No }, Depends::No, true),
            Pipe::Lit(_) => (Depends::No, Depends::No, true),
        }
    }

    fn call(&mut self, f: &Fun, args: &Args) -> (Depends, Depends, bool) {
        if let Fun::Open(o) = f {
            return match self.chosen && o.chosen().is_some() {
                true => self.call(o.callee(), args),
                false => self.open_call(o, args),
            };
        }
        let s = sig(f);
        let branches = cases(f).map_or(0, |c| c.branches.len());
        let operands = matches!(f, Fun::Def(c) if crate::interp::eval::infix(&c.def));
        let own = self.own.at(f);
        let mut reads = Depends::No;
        for (k, a) in args.iter().enumerate() {
            if k < branches {
                let before = if cases(f).is_some_and(|c| c.branches[k].form == Form::Bare) { Before::Nothing } else { Before::Value };
                self.value_after(before, a, To::Value);
                continue;
            }
            let to = match (own, self.found, s.param(k)) {
                (Some(o), Some((_, s, _)), _) if let Some(t) = self.own[o].params.iter().chain(&self.own[o].last).nth(k) => To::found(&s.types, *t),
                (_, _, Some(p)) if branches == 0 => match p.ty {
                    Ty::Var(_) if let Some(o) = open_field(f) && !reads_alike(o, k, a) => To::Open(None),
                    _ => To::of(&p.ty, own.is_none()),
                },
                _ => To::Value,
            };
            reads = reads.max(match operands && !handed_on(self.def, a) {
                // The function an operand is reads what stands before the step the operator is in.
                true => self.value_after(self.before, a, to),
                false => self.placed(a, to),
            });
        }
        let lacks = lacks(s, args.len()) > 0;
        (if lacks { Depends::Yes } else { reads }, reads, own.map_or(!s.gives_nothing(), |o| self.own[o].gives) || lacks && self.before == Before::Nothing)
    }
}

impl Marks<'_> {
    /// `call` of a name the check chooses the function of: an argument is a value where every one of them
    /// takes a value there, and it reads the value before where one of them lacks a parameter.
    fn open_call(&mut self, o: &crate::sema::ast::OpenName, args: &Args) -> (Depends, Depends, bool) {
        let mut reads = Depends::No;
        for (k, a) in args.iter().enumerate() {
            let to = if values_at(o, k) { To::Value } else { To::Open(None) };
            reads = reads.max(self.placed(a, to));
        }
        let lacks = open_lacking(o, args.len()) > 0;
        (if lacks { Depends::Yes } else { reads }, reads, !o.gives_nothing() || lacks && self.before == Before::Nothing)
    }
}

/// Whether every function the name `o` may be takes a value, not a function, as its argument `k`.
pub(super) fn values_at(o: &crate::sema::ast::OpenName, k: usize) -> bool {
    o.all.iter().all(|f| sig(f).param(k).is_some_and(|p| !matches!(p.ty, Ty::Fn(..))))
}

/// The position of the part written as the `n`th of a tuple of `fields`.
pub(super) fn position(fields: &crate::sema::ast::Fields, n: usize) -> usize {
    fields.as_ref().map_or(n, |fs| fs[n].1)
}

/// What a variable takes for which `w` is written.
fn written(w: Option<&Ty>) -> To<'_> {
    w.filter(|w| !w.is_hole()).map_or(To::Value, |w| To::of(w, false))
}
