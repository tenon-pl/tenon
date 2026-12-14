//! What is written, without types: for each node whether it reads the value before it and whether
//! it gives one. Nodes are numbered in the order of the text; those inside a node follow it, up to
//! its `end`.

use super::{DefCheck, Own, deep, written_for};
use crate::sema::ast::{Args, Fun, Holds, Pipe, Slot};
use crate::types::sums::Form;
use crate::types::{Rep, Sig, Ty};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mark {
    /// It reads the value before it: a call in it, not in a place that takes a function, lacks a
    /// parameter. A place whose type only the check tells counts as one that takes a value.
    pub(super) reads: bool,
    /// So does one of its arguments, a step of it; where none does, a call is the same function
    /// whether it is read as a value or where a function is taken.
    pub(super) inner: bool,
    /// It gives a value of its own; else the one before it passes on.
    pub(super) gives: bool,
    pub(super) end: u32,
}

pub(super) fn sig(f: &Fun) -> &Sig {
    match f {
        Fun::Builtin(b) => &b.sig,
        Fun::Def(c) => &c.def.sig,
    }
}

/// What stands before a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Before {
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
        Pipe::App(f, args) => !sig(f).gives_nothing() || !before && lacks(sig(f), args.len()) > 0,
        Pipe::Seq(ps) => ps.iter().any(|q| gives(q, before)),
        _ => true,
    })
}

/// Whether the step `p`, of no function of a group being checked, reads the value before it.
pub(crate) fn reads(p: &Pipe) -> bool {
    Marks::of(&[], None, Before::Value, Vec::new(), p).0.reads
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
        Fun::Def(_) => None,
    }
}

/// Whether the operand `p` in the body of an operator is one of its own, given on as it is.
pub(super) fn handed_on(def: Option<&DefCheck>, p: &Pipe) -> bool {
    def.is_some_and(|d| d.infix) && matches!(p, Pipe::Var(x) if written_for(def, x).is_some())
}

pub(super) struct Marks<'o> {
    own: &'o [Own<'o>],
    def: Option<&'o DefCheck<'o>>,
    before: Before,
    pub(super) all: Vec<Mark>,
    /// The nodes found to be where a function is taken.
    functions: &'o [u32],
}

impl<'o> Marks<'o> {
    /// The marks of `p`, the calls of the functions `own` of the group read by what is said so far of
    /// each giving a value; `def`, the one whose body `p` is.
    pub(super) fn of(own: &'o [Own<'o>], def: Option<&'o DefCheck<'o>>, before: Before, all: Vec<Mark>, p: &Pipe) -> (Mark, Vec<Mark>) {
        let mut m = Marks { own, def, before, all, functions: &[] };
        let r = m.mark(p, None);
        (r, m.all)
    }

    /// Those of `p`, after the nodes `all`, once it is known which nodes are `functions`.
    pub(super) fn solved(own: &'o [Own<'o>], def: Option<&'o DefCheck<'o>>, functions: &'o [u32], before: Before, all: Vec<Mark>, p: &Pipe) -> Vec<Mark> {
        let mut m = Marks { own, def, before, all, functions };
        m.mark(p, None);
        m.all
    }

    /// The marks of `p`, at a place of type `to` where that is told.
    fn mark(&mut self, p: &Pipe, to: Option<&Ty>) -> Mark {
        deep(|| {
            let i = self.all.len();
            self.all.push(Mark::default());
            let (reads, inner, gives) = self.node(p, to);
            let m = Mark { reads, inner, gives, end: self.all.len() as u32 };
            self.all[i] = m;
            m
        })
    }

    /// `mark` after `before`.
    fn mark_after(&mut self, before: Before, p: &Pipe, to: Option<&Ty>) -> Mark {
        let outer = std::mem::replace(&mut self.before, before);
        let m = self.mark(p, to);
        self.before = outer;
        m
    }

    /// Whether the value `p` gives where one of type `to` is taken depends on the one before.
    fn value(&mut self, p: &Pipe, to: Option<&Ty>) -> bool {
        let before = match to {
            Some(Ty::Fn(ps, _)) if ps.len() == 1 && !matches!(ps[0], Ty::Fn(..)) => Before::Value,
            Some(Ty::Fn(..)) => Before::Nothing,
            _ => self.before,
        };
        self.value_after(before, p, to)
    }

    /// `value` after `before`.
    fn value_after(&mut self, before: Before, p: &Pipe, to: Option<&Ty>) -> bool {
        let i = self.all.len() as u32;
        let m = self.mark_after(before, p, to);
        (m.reads || !m.gives) && !self.functions.contains(&i)
    }

    fn node(&mut self, p: &Pipe, to: Option<&Ty>) -> (bool, bool, bool) {
        match p {
            Pipe::Seq(ps) => {
                let (mut reads, mut inner, mut gives, outer) = (false, false, false, self.before);
                for (n, q) in ps.iter().enumerate() {
                    let m = self.mark(q, to.filter(|_| n + 1 == ps.len()));
                    // A parameter without a type written as a step is a function called on the value.
                    let called = self.before == Before::Value && matches!(q, Pipe::Var(x) if written_for(self.def, x) == Some(None));
                    reads |= !gives && (m.reads || called);
                    inner |= !gives && m.reads;
                    gives |= m.gives;
                    if m.gives {
                        self.before = Before::Value;
                    }
                }
                self.before = outer;
                (reads, inner, gives)
            }
            Pipe::Tuple(ps, _) => {
                let to = to.and_then(Ty::positions).filter(|ts| ts.len() == ps.len());
                let mut reads = false;
                for (n, q) in ps.iter().enumerate() {
                    let t = to.map(|ts| &ts[n]);
                    reads |= self.value(q, t) && !matches!(t, Some(Ty::Fn(..))) && !matches!(q, Pipe::Var(_));
                }
                (reads, reads, true)
            }
            Pipe::Bind(Slot::Local(_, Holds::Fn(..)), q, ..) if !crate::sema::ast::is_given(q) => {
                self.mark_after(Before::Value, q, None);
                (false, false, false)
            }
            Pipe::Bind(Slot::Global(k), q, _, w) => {
                let reads = match crate::interp::vars::type_of(*k) {
                    Some(t) => self.value(q, Some(&t)),
                    None => self.value(q, w.as_deref()),
                };
                (reads, reads, false)
            }
            Pipe::Bind(_, q, _, w) | Pipe::Unpack(_, q, w) => {
                let reads = self.value(q, w.as_deref());
                (reads, reads, false)
            }
            Pipe::App(f, args) => self.call(f, args),
            Pipe::Apply(x, args) => {
                let (ps, r) = super::fn_type(self.def, x).map(Ty::params_of).map_or((&[][..], None), |(ps, r)| (ps, Some(r)));
                let mut reads = false;
                for (n, q) in args.iter().enumerate() {
                    let t = ps.get(n);
                    // It may be the function taken there, which reads no value at the call of the body.
                    let open = t.is_none() && self.before == Before::Call && !crate::sema::ast::is_op(q);
                    reads |= self.value(q, t) && !matches!(t, Some(Ty::Fn(..))) && !open;
                }
                (reads || args.len() < ps.len().max(1), reads, r != Some(&Ty::Nothing))
            }
            Pipe::Name(_) => (true, true, false),
            Pipe::Var(x) => (super::typed_fn(self.def, x), false, true),
            Pipe::Lit(_) => (false, false, true),
        }
    }

    fn call(&mut self, f: &Fun, args: &Args) -> (bool, bool, bool) {
        let s = sig(f);
        let branches = cases(f).map_or(0, |c| c.branches.len());
        let operands = matches!(f, Fun::Def(c) if crate::interp::eval::infix(&c.def));
        let mut reads = false;
        for (k, a) in args.iter().enumerate() {
            let to = s.param(k).map(|p| &p.ty);
            let value = match cases(f) {
                Some(c) if k < branches => {
                    let before = if c.branches[k].form == Form::Bare { Before::Nothing } else { Before::Value };
                    self.value_after(before, a, None)
                }
                // The function an operand is reads what stands before the step the operator is in.
                _ if operands => self.value_after(self.before, a, to),
                _ => self.value(a, to.filter(|_| branches == 0)),
            };
            let takes = match s.param(k) {
                Some(_) if branches > 0 => k >= branches,
                Some(p) => !matches!(p.ty, Ty::Fn(..)) || operands && !handed_on(self.def, a),
                None => true,
            };
            reads |= value && takes;
        }
        let own = match f {
            Fun::Def(c) if c.def.open => self.own.iter().find(|o| c.def.is_full(o.full)),
            _ => None,
        };
        let lacks = lacks(s, args.len()) > 0;
        (reads || lacks, reads, own.map_or(!s.gives_nothing(), |o| o.gives) || lacks && self.before == Before::Nothing)
    }
}
