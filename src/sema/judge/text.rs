//! The text that was judged, for messages: the node of a number (`marks`), what it is in and what
//! stands before it.

use super::marks::{cases, changes};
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
    Given(&'a Slot),
    Position(usize),
    /// An element of a bracket literal, by its place and the opening delimiter.
    Element(usize, u8),
    /// The field of a tag.
    Field(crate::sym::Sym),
    Bound(&'a Slot),
    Names(&'a [Slot], &'a ast::Written),
    Branch,
    Body,
    /// Before the next step.
    Step,
}

/// `f` on what is written in `p`, in the order of the numbers.
fn each_part<'a>(p: &'a Pipe, f: &mut dyn FnMut(&'a Pipe)) {
    match p {
        Pipe::Seq(ps) => ps.iter().for_each(f),
        Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => ps.iter().for_each(f),
        Pipe::Bind(_, q, ..) | Pipe::Unpack(_, q, _) => f(q),
        Pipe::App(_, args) | Pipe::Apply(_, args) => args.iter().for_each(f),
        _ => {}
    }
}

/// The nodes of `p` by their number, that of `p` the first.
pub(crate) fn nodes(p: &Pipe) -> Vec<&Pipe> {
    fn add<'a>(p: &'a Pipe, out: &mut Vec<&'a Pipe>) {
        out.push(p);
        each_part(p, &mut |q| deep(|| add(q, out)));
    }
    let mut out = Vec::new();
    add(p, &mut out);
    out
}

/// Adds the local variables `p` names to `out`.
pub(super) fn names(p: &Pipe, out: &mut rustc_hash::FxHashSet<Name>) {
    let mut left = vec![p];
    while let Some(p) = left.pop() {
        let mut add = |x: &Slot| if let Slot::Local(n, _) = x { _ = out.insert(*n) };
        match p {
            Pipe::Var(x, _) | Pipe::Bind(x, ..) | Pipe::Apply(x, _) => x.leaves(&mut add),
            Pipe::Unpack(xs, ..) => xs.iter().for_each(|x| x.leaves(&mut add)),
            _ => {}
        }
        each_part(p, &mut |q| left.push(q));
    }
}

/// The call `p` is.
pub(super) fn call(p: &Pipe) -> Option<(&Fun, &Args)> {
    match p {
        Pipe::App(f, args) => Some((f, args)),
        _ => None,
    }
}

pub(super) fn operator(f: &Fun) -> bool {
    super::marks::sig(f).is_op()
}

/// The binding `(a, b, ...) = q` the positions `up` of tuples written in each other are directly in, and
/// the place there that the last goes to.
pub(super) fn position_of<'a>(up: &[(u32, &'a Pipe, usize)]) -> Option<(&'a Pipe, &'a Slot)> {
    let k = up.iter().rposition(|(_, p, _)| !matches!(p, Pipe::Tuple(..)))?;
    let (_, p @ Pipe::Unpack(xs, ..), _) = up[k] else { return None };
    let (first, rest) = up[k + 1..].split_first()?;
    let x = rest.iter().try_fold(xs.get(first.2)?, |x, (.., at)| match x {
        Slot::Names(xs, _) => xs.get(*at),
        _ => None,
    })?;
    Some((p, x))
}

/// The positions from the pattern `xs` to its part `x`, outermost first.
pub(super) fn path_of(xs: &[Slot], x: &Slot) -> Option<Vec<usize>> {
    xs.iter().enumerate().find_map(|(k, y)| match y {
        y if std::ptr::eq(x, y) => Some(vec![k]),
        Slot::Names(ys, _) => deep(|| path_of(ys, x)).map(|p| [k].into_iter().chain(p).collect()),
        _ => None,
    })
}

/// Where the part at `path` of the value bound to a pattern of `(a, b, ...) = q`, written at `at`,
/// is: the value written at that position of `q` where `q` writes the tuple, else the part of the
/// pattern bound to it.
pub(super) fn bound_part(at: Option<&crate::parse::source::Written>, xs: &[Slot], q: &Pipe, path: &[usize]) -> Option<crate::parse::source::Written> {
    let value = path.iter().try_fold(q, |p, k| match p {
        Pipe::Tuple(ps, ..) => ps.get(*k),
        _ => None,
    });
    value.and_then(Pipe::at).cloned().or_else(|| pattern_part(at, xs, path))
}

/// Where the part at `path` of the pattern of `(a, b, ...) = ...`, written at `at`, is: its name,
/// or the `(` of a pattern; the whole pattern for no path.
pub(super) fn pattern_part(at: Option<&crate::parse::source::Written>, xs: &[Slot], path: &[usize]) -> Option<crate::parse::source::Written> {
    let x = match path.split_first() {
        None => None,
        Some((k, rest)) => Some(rest.iter().try_fold(xs.get(*k)?, |x, k| match x {
            Slot::Names(ys, _) => ys.get(*k),
            _ => None,
        })?),
    };
    let w = at?.pattern_part(path)?;
    let fits = match x {
        Some(Slot::Local(n, _)) => w.as_str() == n.written(),
        Some(Slot::Blank) => w.as_str() == "_",
        _ => w.as_str() == "(",
    };
    fits.then_some(w)
}

/// The name of the variable `x`.
pub(super) fn slot(x: &Slot) -> String {
    match x {
        Slot::Local(n, _) | Slot::Param(_, n, _) => n.written().to_string(),
        Slot::Global(k) => crate::interp::vars::var(*k).shown(),
        Slot::Blank | Slot::Names(..) | Slot::Carried(..) => ast::shown_slot(x, None),
    }
}

pub(super) struct Text<'t, 'a> {
    j: &'t Judge<'a>,
}

/// Whether `x` and `y` are one variable of a body.
pub(super) fn same(x: &Slot, y: &Slot) -> bool {
    matches!((x, y), (Slot::Local(n, _) | Slot::Param(_, n, _), Slot::Local(m, _) | Slot::Param(_, m, _)) if n == m)
}

impl<'t, 'a> Text<'t, 'a> {
    pub(super) fn of(j: &'t Judge<'a>) -> Text<'t, 'a> {
        Text { j }
    }

    /// The place in `Judge::texts` of the one the node `i` is in.
    pub(super) fn root(&self, i: u32) -> usize {
        self.j.texts.partition_point(|(start, _)| *start <= i).saturating_sub(1)
    }

    /// The function of the group whose body the node `i` is in.
    pub(super) fn own(&self, i: u32) -> Option<&'t Own<'a>> {
        self.j.own.get(self.root(i))
    }

    /// The parts of the node `i`, `p`, with their numbers.
    pub(super) fn parts(&self, i: u32, p: &'a Pipe) -> Vec<(u32, &'a Pipe)> {
        let (mut k, mut out) = (i + 1, Vec::new());
        each_part(p, &mut |q| {
            out.push((k, q));
            k = self.j.mark(k).end;
        });
        out
    }

    pub(super) fn node(&self, i: u32) -> Node<'a> {
        let (at, p) = self.j.texts[self.root(i)];
        let mut n = Node { i: at, p, up: Vec::new() };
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
        let mut up = n.up.clone();
        let (i, p, _) = up.pop()?;
        self.part(&Node { i, p, up }, k)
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
        texts.iter().for_each(|(i, p)| self.within(*i, p, f));
    }

    fn within(&self, i: u32, p: &'a Pipe, f: &mut dyn FnMut(u32, &'a Pipe)) {
        f(i, p);
        let mut k = i + 1;
        each_part(p, &mut |q| {
            deep(|| self.within(k, q, f));
            k = self.j.mark(k).end;
        });
    }

    /// The first node `f` holds for.
    pub(super) fn search(&self, f: &mut dyn FnMut(&'a Pipe) -> bool) -> Option<u32> {
        for at in &self.j.texts {
            let mut left = vec![*at];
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
        let before = self.j.texts[..tops].iter().copied();
        let within = n.up.iter().filter(|(_, p, _)| matches!(p, Pipe::Seq(_))).flat_map(|(i, p, k)| self.parts(*i, p).into_iter().take(*k));
        let lacks = |p: &Pipe| call(p).is_some_and(|(f, args)| self.j.lacking(f, args.len()) > 0);
        before.chain(within).find(|(_, p)| lacks(p)).map(|(i, _)| self.node(i))
    }

    fn giving(&self, n: &Node<'a>) -> Result<Node<'a>, bool> {
        // The node that each of `up` is left by.
        let mut inner = n.i;
        for (at, p, k) in n.up.iter().rev() {
            match p {
                Pipe::Seq(_) => {
                    for (i, q) in self.parts(*at, p).into_iter().take(*k).rev() {
                        if matches!(q, Pipe::Bind(_, q, ..) if is_given(q)) {
                            return Err(true);
                        }
                        if self.j.mark(i).gives {
                            return Ok(self.node(i));
                        }
                    }
                }
                p => {
                    if let Some(c) = call(p).and_then(|(f, _)| cases(f)).filter(|c| *k < c.branches.len()) {
                        return Err(c.branches[*k].form != Form::Bare);
                    }
                }
            }
            if self.j.mark(inner).reads.any() && self.j.places.iter().any(|(i, _)| *i == inner) {
                return Err(true);
            }
            inner = *at;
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
        let before = self.previous(n);
        let whole = n.up.iter().map(|(i, ..)| *i).chain([n.i]).filter(|i| self.j.whole.contains(i)).max();
        if whole.is_some_and(|i| before.as_ref().map_or(true, |q| q.i < i)) {
            return " (what is written for a function that takes a function is that function, and reads no value)".into();
        }
        if self.j.steps.value.is_some() {
            return String::new();
        }
        match (before, self.j.own.is_empty(), self.j.origin.module) {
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
            (_, Some((f, args))) => self.j.lacking(f, args.len()) > 0,
            (Pipe::Apply(x, args), _) => args.len() < fn_type(self.own(n.i).map(|o| o.def), x).map_or(1, |t| t.params_of().0.len()),
            (Pipe::Var(x, _), _) => typed_fn(self.own(n.i).map(|o| o.def), x),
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
            let Some((i, p, k)) = n.up.last().copied() else { return (Where::Body, n) };
            let at = match p {
                Pipe::Seq(ps) if k + 1 == ps.len() => {
                    n.up.pop();
                    (n.i, n.p) = (i, p);
                    continue;
                }
                Pipe::Seq(_) => Where::Step,
                Pipe::Tuple(.., Some(fields)) => Where::Field(fields[k].0),
                Pipe::Tuple(..) => match position_of(&n.up) {
                    Some((_, x)) if !matches!(x, Slot::Blank) => Where::Bound(x),
                    _ => Where::Position(k),
                },
                Pipe::Bracket(_, _, b) => Where::Element(k, b.open),
                Pipe::Bind(x, ..) => Where::Bound(x),
                Pipe::Unpack(xs, _, w) => Where::Names(xs, w),
                Pipe::Apply(x, _) => Where::Given(x),
                p => match call(p) {
                    Some((f, _)) if cases(f).is_some_and(|c| k < c.branches.len()) => Where::Branch,
                    Some((f, _)) if let Some(c) = changes(f) => Where::Field(c.fields[k]),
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

    /// The fields of the tag whose branch of a `case` starts with the binding `n`, where its pattern
    /// takes them by name.
    pub(super) fn fields(&self, n: &Node<'a>) -> Option<&'a [crate::sym::Sym]> {
        let [.., (_, c, k), (_, Pipe::Seq(_), 0)] = n.up[..] else { return None };
        cases(call(c)?.0)?.branches.get(k)?.fields.as_deref()
    }

    /// Whether `x` is called with arguments written.
    pub(super) fn applied(&self, x: &Slot) -> bool {
        self.search(&mut |p| matches!(p, Pipe::Apply(y, _) if same(x, y))).is_some()
    }

    /// With how many arguments `x` is called, but by `but`.
    pub(super) fn calls(&self, x: &Slot, but: Option<&Pipe>) -> Vec<usize> {
        let same = |y: &Slot| same(x, y);
        let named = |p: &Pipe| matches!(p, Pipe::Var(y, _) if same(y));
        let mut out = Vec::new();
        self.search(&mut |p| {
            match p {
                p if but.is_some_and(|b| std::ptr::eq(b, p)) => {}
                Pipe::Apply(y, args) if same(y) => out.push(args.len().max(1)),
                Pipe::Seq(ps) if ps.iter().skip(1).any(named) => out.push(1),
                _ => {}
            }
            false
        });
        out
    }

    /// Whether the variable `x` is read as a value: not as the step of a sequence.
    pub(super) fn read(&self, x: &Slot) -> bool {
        let is = |p: &Pipe| matches!(p, Pipe::Var(y, _) if same(x, y));
        let within = |p: &'a Pipe| {
            let mut found = false;
            each_part(p, &mut |q| found |= is(q));
            found
        };
        self.search(&mut |p| !matches!(p, Pipe::Seq(_)) && within(p)).is_some()
    }

    /// The calls in the expression `n` that read the value before it.
    pub(super) fn readers(&self, n: &Node<'a>) -> Vec<Node<'a>> {
        let Some((_, args)) = call(n.p) else { return Vec::new() };
        let cells = self.j.made.iter().find(|(c, _)| std::ptr::eq(*c, &args.cell)).map(|(_, all)| all);
        let at = |c: &&'a Cell| self.search(&mut |p| feed_cell(p).is_some_and(|d| std::ptr::eq(*c, d)));
        cells.into_iter().flatten().flatten().filter_map(at).map(|i| self.node(i)).collect()
    }
}
