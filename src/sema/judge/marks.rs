//! What is written, without types: for each node whether it reads the value before it and whether
//! it gives one. Nodes are numbered in the order of the text; those inside a node follow it, up to
//! its `end`.

use super::{DefCheck, Own, deep, written_for};
use crate::sema::ast::{Args, Fun, Head, Holds, Pipe, Slot};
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

/// The reading the walks take of one written in several: they differ only in what the value before
/// is, which the walks know themselves. Where the check picked one its cells say how.
pub(super) fn only(p: &Pipe) -> &Pipe {
    match p {
        Pipe::Choice(c) if let Some(Ok(r)) = c.pick().map(|k| &c.readings[k]) => only(r),
        Pipe::Choice(c) => c.readings.iter().find_map(|r| r.as_ref().ok()).map_or(p, only),
        p => p,
    }
}

/// The arguments written of the call of `f` with `args`: the others are those a function value of it
/// takes (`Slot::Given`).
pub(super) fn written(args: &Args) -> &[Pipe] {
    let n = args.iter().position(|a| matches!(a, Pipe::Var(Slot::Given(_)))).unwrap_or(args.len());
    &args[..n]
}

pub(super) fn sig(f: &Fun) -> &Sig {
    match f {
        Fun::Builtin(b) => &b.sig,
        Fun::Def(c) => &c.def.sig,
    }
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
    def.is_some_and(|d| d.infix) && matches!(only(p), Pipe::Var(x) if written_for(def, x).is_some())
}

pub(super) type Tell<'o> = dyn FnMut(&Pipe, Mark) + 'o;

pub(super) struct Marks<'o> {
    own: &'o [Own<'o>],
    def: Option<&'o DefCheck<'o>>,
    pub(super) all: Vec<Mark>,
    /// Told each node marked.
    tell: Option<&'o mut Tell<'o>>,
    /// The nodes found to be where a function is taken.
    functions: &'o [u32],
}

impl<'o> Marks<'o> {
    /// The marks of `p`, the calls of the functions `own` of the group read by what is said so far of
    /// each giving a value; `def`, the one whose body `p` is.
    pub(super) fn of(own: &'o [Own<'o>], def: Option<&'o DefCheck<'o>>, all: Vec<Mark>, p: &Pipe) -> (Mark, Vec<Mark>) {
        let mut m = Marks { own, def, all, tell: None, functions: &[] };
        let r = m.mark(p, None);
        (r, m.all)
    }

    /// `tell` each node of `p` with its marks.
    pub(super) fn each(own: &'o [Own<'o>], def: Option<&'o DefCheck<'o>>, p: &Pipe, tell: &'o mut Tell<'o>) {
        Marks { own, def, all: Vec::new(), tell: Some(tell), functions: &[] }.mark(p, None);
    }

    /// Those of `p`, after the nodes `all`, once it is known which nodes are `functions`.
    pub(super) fn solved(own: &'o [Own<'o>], def: Option<&'o DefCheck<'o>>, functions: &'o [u32], all: Vec<Mark>, p: &Pipe) -> Vec<Mark> {
        let mut m = Marks { own, def, all, tell: None, functions };
        m.mark(p, None);
        m.all
    }

    /// The marks of `p`, at a place of type `to` where that is told.
    fn mark(&mut self, p: &Pipe, to: Option<&Ty>) -> Mark {
        deep(|| {
            let i = self.all.len();
            self.all.push(Mark::default());
            let (reads, inner, gives) = self.node(only(p), to);
            let m = Mark { reads, inner, gives, end: self.all.len() as u32 };
            self.all[i] = m;
            if let Some(tell) = &mut self.tell {
                tell(only(p), m);
            }
            m
        })
    }

    /// Whether the value `p` gives where one of type `to` is taken depends on the one before.
    fn value(&mut self, p: &Pipe, to: Option<&Ty>) -> bool {
        let i = self.all.len() as u32;
        let m = self.mark(p, to);
        (m.reads || !m.gives) && !self.functions.contains(&i)
    }

    fn node(&mut self, p: &Pipe, to: Option<&Ty>) -> (bool, bool, bool) {
        match p {
            Pipe::Seq(ps) => {
                let (mut reads, mut inner, mut gives) = (false, false, false);
                for (n, q) in ps.iter().enumerate() {
                    let m = self.mark(q, to.filter(|_| n + 1 == ps.len()));
                    // A parameter without a type written as a step is a function called on the value.
                    let called = matches!(only(q), Pipe::Var(x) if written_for(self.def, x) == Some(None));
                    reads |= !gives && (m.reads || called);
                    inner |= !gives && m.reads;
                    gives |= m.gives;
                }
                (reads, inner, gives)
            }
            Pipe::Tuple(ps, _) => {
                let to = to.and_then(Ty::positions).filter(|ts| ts.len() == ps.len());
                let mut reads = false;
                for (n, (q, _)) in ps.iter().enumerate() {
                    let t = to.map(|ts| &ts[n]);
                    reads |= self.value(q, t) && !matches!(t, Some(Ty::Fn(..))) && !matches!(only(q), Pipe::Var(_));
                }
                (reads, reads, true)
            }
            Pipe::Bind(Slot::Local(_, Holds::Fn(..)), q, ..) if !crate::sema::ast::is_given(q) => {
                self.mark(q, None);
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
            Pipe::Apply(a) => match &a.head {
                Head::Call { call: Pipe::App(f, args), .. } => self.call(f, args),
                Head::Call { call, .. } => {
                    let m = self.mark(call, None);
                    (m.reads, m.inner, m.gives)
                }
                Head::Value(f, args) => {
                    let typed = match f {
                        Pipe::Var(x) => written_for(self.def, x).flatten().map(Ty::params_of),
                        _ => None,
                    };
                    let mut reads = false;
                    for (n, (q, t)) in args.iter().enumerate() {
                        let t = typed.and_then(|(ps, _)| ps.get(n)).unwrap_or(t);
                        reads |= self.value(q, Some(t)) && !matches!(t, Ty::Fn(..));
                    }
                    (reads || !a.holes.is_empty() || args.is_empty(), reads, a.result != Ty::Nothing)
                }
            },
            Pipe::Name(_) => (true, true, false),
            Pipe::Var(x) => (super::typed_fn(self.def, x), false, true),
            Pipe::Lit(_) | Pipe::FnValue(_) | Pipe::Choice(_) => (false, false, true),
        }
    }

    fn call(&mut self, f: &Fun, args: &Args) -> (bool, bool, bool) {
        let s = sig(f);
        let args = written(args);
        let branches = cases(f).map_or(0, |c| c.branches.len());
        let operands = matches!(f, Fun::Def(c) if crate::interp::eval::infix(&c.def));
        let mut reads = false;
        for (k, a) in args.iter().enumerate() {
            let value = self.value(a, s.param(k).map(|p| &p.ty).filter(|_| branches == 0));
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
        (reads || lacks(s, args.len()) > 0, reads, own.map_or(!s.gives_nothing(), |o| o.gives))
    }
}
