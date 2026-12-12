//! The text that was judged, for messages: the node of a number (`marks`), what it is in and what
//! stands before it.

use super::marks::{cases, written};
use super::*;
use crate::sema::ast::{self, is_given, show_expr, stage};
use crate::types::sums::Form;

/// Which steps were judged, where they are no function's.
#[derive(Clone, Copy, Default)]
pub(crate) struct Origin {
    pub(crate) module: Option<crate::sym::Sym>,
    pub(crate) session: bool,
}

/// A node of the text and what it is in, each with which of its parts comes next.
#[derive(Clone)]
pub(super) struct Node<'a> {
    pub(super) i: u32,
    pub(super) p: &'a Pipe,
    pub(super) up: Vec<(u32, &'a Pipe, usize)>,
}

/// Where a value goes.
#[derive(Clone, Copy)]
pub(super) enum Where<'a> {
    Param(&'a Fun, usize),
    /// An argument of this function value.
    Given(&'a Pipe),
    Position(usize),
    Bound(&'a Slot),
    Names(&'a [Slot], &'a ast::Written),
    Branch,
    Body,
    /// Before the next step.
    Step,
}

/// What is written in `p`, in the order of the numbers.
fn parts(p: &Pipe) -> Vec<&Pipe> {
    match p {
        Pipe::Seq(ps) => ps.iter().collect(),
        Pipe::Tuple(ps, _) => ps.iter().map(|(q, _)| q).collect(),
        Pipe::Bind(_, q, ..) | Pipe::Unpack(_, q, _) => vec![q],
        Pipe::App(_, args) => written(args).iter().collect(),
        Pipe::Apply(a) => match &a.head {
            Head::Call { call: Pipe::App(_, args), .. } => written(args).iter().collect(),
            Head::Call { call, .. } => vec![call],
            Head::Value(_, args) => args.iter().map(|(q, _)| q).collect(),
        },
        _ => Vec::new(),
    }
}

/// The call `p` is.
pub(super) fn call(p: &Pipe) -> Option<(&Fun, &Args)> {
    match p {
        Pipe::App(f, args) => Some((f, args)),
        Pipe::Apply(a) => match &a.head {
            Head::Call { call: Pipe::App(f, args), .. } => Some((f, args)),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn operator(f: &Fun) -> bool {
    super::marks::sig(f).is_op()
}

/// The name of the variable `x`.
pub(super) fn slot(x: &Slot) -> String {
    match x {
        Slot::Local(n, _) | Slot::Param(_, n, _) => n.written().to_string(),
        Slot::Global(k) => crate::interp::vars::var(*k).shown(),
        Slot::Given(_) | Slot::Blank => "_".into(),
    }
}

pub(super) struct Text<'t, 'a> {
    j: &'t Judge<'a>,
}

impl<'t, 'a> Text<'t, 'a> {
    pub(super) fn of(j: &'t Judge<'a>) -> Text<'t, 'a> {
        Text { j }
    }

    /// The place in `Judge::texts` of the one the node `i` is in.
    fn root(&self, i: u32) -> usize {
        self.j.texts.iter().rposition(|(start, _)| *start <= i).unwrap_or(0)
    }

    /// The function of the group whose body the node `i` is in.
    pub(super) fn own(&self, i: u32) -> Option<&'t Own<'a>> {
        self.j.own.get(self.root(i))
    }

    /// The parts of the node `i`, `p`, with their numbers.
    pub(super) fn parts(&self, i: u32, p: &'a Pipe) -> Vec<(u32, &'a Pipe)> {
        let mut k = i + 1;
        let mut next = || {
            let i = k;
            k = self.j.mark(i).end;
            i
        };
        parts(p).into_iter().map(|q| (next(), only(q))).collect()
    }

    pub(super) fn node(&self, i: u32) -> Node<'a> {
        let (at, p) = self.j.texts[self.root(i)];
        let mut n = Node { i: at, p: only(p), up: Vec::new() };
        while n.i < i {
            let parts = self.parts(n.i, n.p);
            let Some(k) = parts.iter().rposition(|(at, _)| *at <= i) else { break };
            n.up.push((n.i, n.p, k));
            (n.i, n.p) = parts[k];
        }
        n
    }

    /// The part `k` of `n`.
    pub(super) fn part(&self, n: &Node<'a>, k: usize) -> Option<Node<'a>> {
        let (i, p) = *self.parts(n.i, n.p).get(k)?;
        let up = n.up.iter().copied().chain([(n.i, n.p, k)]).collect();
        Some(Node { i, p, up })
    }

    /// The part `k` of what `n` is in.
    pub(super) fn beside(&self, n: &Node<'a>, k: usize) -> Option<Node<'a>> {
        self.part(&out(n)?, k)
    }

    /// The last step of `n`.
    pub(super) fn last(&self, n: &Node<'a>) -> Node<'a> {
        let mut n = n.clone();
        while let Pipe::Seq(ps) = n.p
            && let Some(q) = self.part(&n, ps.len().saturating_sub(1))
        {
            n = q;
        }
        n
    }

    /// `f` on each node of `texts`.
    pub(super) fn each(&self, texts: &[(u32, &'a Pipe)], f: &mut dyn FnMut(u32, &'a Pipe)) {
        let mut left: Vec<(u32, &'a Pipe)> = texts.iter().map(|(i, p)| (*i, only(p))).collect();
        while let Some((i, p)) = left.pop() {
            f(i, p);
            left.extend(self.parts(i, p));
        }
    }

    /// The first node `f` holds for.
    pub(super) fn search(&self, f: &mut dyn FnMut(&'a Pipe) -> bool) -> Option<u32> {
        for (at, p) in &self.j.texts {
            let mut left = vec![(*at, only(p))];
            while let Some((i, p)) = left.pop() {
                if f(p) {
                    return Some(i);
                }
                left.extend(self.parts(i, p).into_iter().rev());
            }
        }
        None
    }

    /// The step of the top level that leaves the last value.
    pub(super) fn value(&self) -> Option<Node<'a>> {
        let (i, _) = self.j.texts.iter().rev().find(|(i, _)| self.j.mark(*i).gives).or(self.j.texts.last())?;
        Some(self.node(*i))
    }

    /// The step that gives the value before `n`; where none does, whether there is one.
    pub(super) fn previous(&self, n: &Node<'a>) -> Result<Node<'a>, bool> {
        self.giving(n).or_else(|there| if there { Err(true) } else { self.silent(n).ok_or(false) })
    }

    /// The first step before `n` that is a function without a result, which nothing fills.
    fn silent(&self, n: &Node<'a>) -> Option<Node<'a>> {
        let tops = if self.j.own.is_empty() { self.root(n.i) } else { 0 };
        let before = (0..tops).map(|k| self.node(self.j.texts[k].0));
        let mut at = Node { i: n.i, p: n.p, up: Vec::new() };
        let within = n.up.iter().flat_map(|(i, p, k)| {
            let here = Node { i: *i, p, up: at.up.clone() };
            at.up.push((*i, p, *k));
            let steps = if matches!(p, Pipe::Seq(_)) { *k } else { 0 };
            (0..steps).filter_map(|j| self.part(&here, j)).collect::<Vec<_>>()
        });
        before.chain(within).find(|q| call(q.p).is_some_and(|(f, args)| self.j.lacking(f, written(args).len()) > 0))
    }

    fn giving(&self, n: &Node<'a>) -> Result<Node<'a>, bool> {
        let mut at = n.clone();
        while let Some(up) = out(&at) {
            let k = at.up.last().expect("what it is in").2;
            match up.p {
                Pipe::Seq(_) => {
                    for j in (0..k).rev() {
                        let q = self.part(&up, j).expect("a step");
                        if matches!(q.p, Pipe::Bind(_, q, ..) if is_given(q)) {
                            return Err(true);
                        }
                        if self.j.mark(q.i).gives {
                            return Ok(q);
                        }
                    }
                }
                p => {
                    if let Some(c) = call(p).and_then(|(f, _)| cases(f)).filter(|c| k < c.branches.len()) {
                        return Err(c.branches[k].form != Form::Bare);
                    }
                }
            }
            if self.j.mark(at.i).reads && self.j.places.iter().any(|(i, _)| *i == at.i) {
                return Err(true);
            }
            at = up;
        }
        if let Some(o) = self.own(n.i) {
            return Err(o.def.lead.is_none() && o.last.is_some());
        }
        match self.j.texts[..self.root(n.i)].iter().rev().find(|(i, _)| self.j.mark(*i).gives) {
            Some((i, _)) => Ok(self.node(*i)),
            None => Err(self.j.steps.value.is_some()),
        }
    }

    /// Why nothing stands before `n`, where nothing does.
    pub(super) fn start(&self, n: &Node<'a>) -> String {
        match (self.previous(n), self.j.own.is_empty(), self.j.origin.module) {
            (Ok(_) | Err(true), ..) => String::new(),
            (_, false, _) => " (the body starts with no previous output)".into(),
            (_, true, Some(m)) => format!(" (module {m} starts with no previous output)"),
            (_, true, None) => " (the program starts with no previous output)".into(),
        }
    }

    /// `start` where a value before the last step of `n` would fill it.
    pub(super) fn unfilled(&self, n: &Node<'a>) -> String {
        let n = self.last(n);
        let lacks = match (n.p, call(n.p)) {
            (_, Some((f, args))) => self.j.lacking(f, written(args).len()) > 0,
            (Pipe::Apply(a), _) => !a.holes.is_empty(),
            (Pipe::Var(x), _) => typed_fn(self.own(n.i).map(|o| o.def), x),
            _ => false,
        };
        if lacks { self.start(&n) } else { String::new() }
    }

    /// The first call in `n` that a value before it would fill, where nothing stands before it.
    pub(super) fn lacking(&self, n: &Node<'a>) -> Option<Node<'a>> {
        let end = self.j.mark(n.i).end;
        (n.i..end).map(|i| self.node(i)).find(|q| !matches!(q.p, Pipe::Seq(_)) && !self.unfilled(q).is_empty() && self.takes_value(q))
    }

    /// Whether `n` is an operand, or an argument for a parameter not declared a function.
    fn takes_value(&self, n: &Node<'a>) -> bool {
        matches!(self.place(n).0, Where::Param(f, k) if operator(f) || super::marks::sig(f).param(k).is_some_and(|p| !matches!(p.ty, Ty::Fn(..))))
    }

    /// Where the value of `n` goes, and all that is written there.
    pub(super) fn place(&self, n: &Node<'a>) -> (Where<'a>, Node<'a>) {
        let mut n = n.clone();
        loop {
            let Some((_, p, k)) = n.up.last().copied() else { return (Where::Body, n) };
            let at = match p {
                Pipe::Seq(ps) if k + 1 == ps.len() => {
                    n = out(&n).expect("steps");
                    continue;
                }
                Pipe::Seq(_) => Where::Step,
                Pipe::Tuple(..) => match n.up.iter().rev().nth(1) {
                    Some((_, Pipe::Unpack(xs, ..), _)) if !matches!(xs.get(k), None | Some(Slot::Blank)) => Where::Bound(&xs[k]),
                    _ => Where::Position(k),
                },
                Pipe::Bind(x, ..) => Where::Bound(x),
                Pipe::Unpack(xs, _, w) => Where::Names(xs, w),
                Pipe::Apply(a) if let Head::Value(f, _) = &a.head => Where::Given(f),
                p => match call(p) {
                    Some((f, _)) if cases(f).is_some_and(|c| k < c.branches.len()) => Where::Branch,
                    Some((f, _)) => Where::Param(f, k),
                    None => Where::Body,
                },
            };
            return (at, n);
        }
    }

    /// What is written at `n`.
    pub(super) fn shown(&self, n: &Node<'a>) -> String {
        match n.up.last() {
            Some((_, p, _)) if call(p).is_some_and(|(f, _)| operator(f)) => show_expr(n.p, 0),
            _ => stage(n.p),
        }
    }

    /// With how many arguments `x` is called, but by `but`.
    pub(super) fn calls(&self, x: &Slot, but: Option<&Pipe>) -> Vec<usize> {
        let named = |p: &Pipe| matches!((x, p), (Slot::Local(n, _) | Slot::Param(_, n, _), Pipe::Var(Slot::Local(m, _) | Slot::Param(_, m, _))) if n == m);
        let mut out = Vec::new();
        self.search(&mut |p| {
            match p {
                p if but.is_some_and(|b| std::ptr::eq(b, p)) => {}
                Pipe::Apply(a) if let Head::Value(f, args) = &a.head && named(f) => out.push(args.len().max(1)),
                Pipe::Seq(ps) if ps.iter().skip(1).any(|q| named(only(q))) => out.push(1),
                _ => {}
            }
            false
        });
        out
    }

    /// Whether the variable `x` is read as a value: not as the step of a sequence.
    pub(super) fn read(&self, x: &Slot) -> bool {
        let is = |p: &Pipe| matches!((x, only(p)), (Slot::Local(n, _) | Slot::Param(_, n, _), Pipe::Var(Slot::Local(m, _) | Slot::Param(_, m, _))) if n == m);
        self.search(&mut |p| !matches!(p, Pipe::Seq(_)) && parts(p).into_iter().any(is)).is_some()
    }

    /// The calls in the expression `n` that read the value before it.
    pub(super) fn readers(&self, n: &Node<'a>) -> Vec<Node<'a>> {
        let Some((_, args)) = call(n.p) else { return Vec::new() };
        let cells = self.j.made.iter().find_map(|(_, f)| match f {
            For::Expr(c, all) if std::ptr::eq(*c, &args.cell) => Some(all),
            _ => None,
        });
        let at = |c: &&'a Cell| self.search(&mut |p| feed_cell(p).is_some_and(|d| std::ptr::eq(*c, d)));
        cells.into_iter().flatten().flatten().filter_map(at).map(|i| self.node(i)).collect()
    }
}

/// What `n` is in.
fn out<'a>(n: &Node<'a>) -> Option<Node<'a>> {
    let mut up = n.up.clone();
    let (i, p, _) = up.pop()?;
    Some(Node { i, p, up })
}
