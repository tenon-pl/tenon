//! The check of what is written by one judgement (`Judge::place`): what stands at a place, with or
//! without a value before it, as the constraints on types it makes (`solve`); one walk of the
//! text, after one that looks at no type (`marks`).
//!
//! - `mod.rs`: places, and what a function of a group is checked as.
//! - `step.rs`: what each way of writing gives.
//! - `marks.rs`: the walk before.
//! - `end.rs`: what is wrong, the signatures and what is needed, once solved.
//! - `compare.rs`: the answers against those of the check in charge (`flow`).

mod compare;
mod end;
mod marks;
mod step;

use super::ast::{Args, Cell, Fun, Head, Holds, Pipe, Slot};
use super::defs::Call;
use super::flow::{DefCheck, TopLocal};
use super::solve::{Head as Con, Id, Reader, Reading, Reads, Solver, T, Types, Untold};
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::sym::{Full, Name};
use crate::types::traits::Trait;
use crate::types::{Rep, Ty};
use marks::{Mark, Marks, lacks, only, written};
use std::sync::Arc;

pub(crate) use compare::{Last, defs, tops};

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
    /// The expression on it (`Judge::exprs`): the calls that read it share its junction.
    expr: Option<usize>,
    /// It is the value at the call of the `@inline` function whose body is read.
    at_call: bool,
}

impl Before {
    fn of(ty: T) -> Option<Before> {
        Some(Before { ty, expr: None, at_call: false })
    }
}

/// What a constraint was made for, to read its answer by.
enum For<'a> {
    /// The value before goes to the node of the cell.
    Feed(&'a Cell),
    /// It goes to the expression of the first cell, its readers the nodes of the others.
    Expr(&'a Cell, Vec<Option<&'a Cell>>),
    /// The argument of the cell.
    Arg(&'a Cell, usize),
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
    /// For a call that lacks several parameters where a function is taken.
    several: Option<Several>,
}

#[derive(Clone, Copy)]
struct Several {
    /// The type of the call as the function of the parameters it lacks.
    whole: T,
    /// The tuple of them.
    takes: T,
    gives: T,
}

/// The variables of a run, or of a function value that keeps copies of those around it.
#[derive(Default)]
struct Scope {
    up: Option<usize>,
    vars: FastMap<Name, T>,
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
    exprs: Vec<Vec<(Reader, Option<&'a Cell>)>>,
    later: FastMap<Id, Later<'a>>,
    made: Vec<(Id, For<'a>)>,
    /// Each with the function whose body needs it and the cell of the call.
    needs: Vec<(usize, &'a Cell, Need<'a>)>,
    /// The types of variables that hold no function, as none is written for them.
    values: Vec<(u32, T)>,
    /// Those of parameters read as values where one with a function type written would be called.
    names: Vec<(u32, T)>,
    /// A value stands before what is read, though nothing written in it reads that.
    unread: bool,
    /// The value the steps read leave.
    left: Option<Before>,
    /// What is wrong whatever the types are.
    wrong: Vec<(u32, &'static str)>,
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
}

impl Place<'_> {
    fn of<'a>(ty: T) -> Place<'a> {
        Place { ty, decl: None, at: None, body: false }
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
        match (l.several, how) {
            (None, Reading::Told) => self.place(s, l.p, l.i, l.v, l.to),
            (None, _) => {
                let t = self.value_at(s, l.p, l.i, l.v, l.to.body);
                self.goes(s, l.i, t, l.to, self.alone(l.p));
            }
            (Some(c), Reading::Step) => {
                let Some((a, r)) = one_param(&s.types, l.to.ty) else { return };
                let (out, fills) = (s.types.unknown(), s.types.unknown());
                let id = s.join(l.i, a, &[Reader { takes: c.takes, equal: false }], c.gives, fills, out);
                if let Some(c) = feed_cell(l.p) {
                    self.made.push((id, For::Feed(c)));
                }
                let id = match l.to.gives_equal() {
                    true => s.equal(l.i, out, r),
                    false => s.put(l.i, out, r),
                };
                self.made.extend(l.to.at.map(|(c, k)| (id, For::Arg(c, k))));
            }
            (Some(c), _) => self.given(s, l.i, c.whole, l.to, false),
        }
    }
}

fn one_param(types: &Types, t: T) -> Option<(T, T)> {
    match types.function(t) {
        Some(([a], r)) => Some((*a, r)),
        _ => None,
    }
}

/// Whether `p` is a name written alone.
fn alone(p: &Pipe) -> bool {
    match only(p) {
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
    match only(p) {
        Pipe::App(_, args) => Some(&args.cell),
        Pipe::Apply(a) => Some(&a.feed),
        Pipe::Var(Slot::Param(_, _, c) | Slot::Local(_, Holds::Fn(_, c))) => Some(c),
        _ => None,
    }
}

/// Whether what `p` gives is a tuple written out.
fn ends_in_tuple(p: &Pipe) -> bool {
    match only(p) {
        Pipe::Tuple(..) => true,
        Pipe::Seq(ps) => ps.last().is_some_and(|q| deep(|| ends_in_tuple(q))),
        _ => false,
    }
}

impl<'a> Judge<'a> {
    fn wrong(&mut self, s: &mut Solver, i: u32, why: &'static str) -> T {
        self.wrong.push((i, why));
        s.types.made(Con::Wrong, &[])
    }

    fn mark(&self, i: u32) -> Mark {
        self.marks[i as usize]
    }

    /// Whether `p` is a name alone that may hold a function: not a variable without a type written.
    fn alone(&self, p: &Pipe) -> bool {
        let value = |x: &Slot| matches!(x, Slot::Local(_, Holds::Value)) && written_for(self.own.get(self.body).map(|o| o.def), x).is_none();
        alone(p) && !matches!(only(p), Pipe::Var(x) if value(x))
    }

    /// A value of type `t` goes to `to`.
    fn goes(&mut self, s: &mut Solver, i: u32, t: T, to: Place<'a>, alone: bool) {
        let id = match to.equal() {
            true => s.equal(i, t, to.ty),
            false => s.give(i, t, to.ty, false, alone),
        };
        self.made.extend(to.at.map(|(c, k)| (id, For::Arg(c, k))));
    }

    /// What is written, of type `t`, goes to `to`, where a function of one parameter is taken.
    fn given(&mut self, s: &mut Solver, i: u32, t: T, to: Place<'a>, alone: bool) {
        let id = s.give(i, t, to.ty, to.gives_equal(), alone);
        self.made.extend(to.at.map(|(c, k)| (id, For::Arg(c, k))));
    }

    /// What `p`, the node at `i`, is at the place `to`, after the value `v`.
    fn place(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) {
        deep(|| self.place_in(s, only(p), i, v, to))
    }

    fn place_in(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) {
        if to.equal() {
            let t = self.value_at(s, p, i, v, to.body);
            return self.goes(s, i, t, to, false);
        }
        match s.types.head(to.ty) {
            None => self.place_open(s, p, i, v, to),
            Some(Con::Fn) => match one_param(&s.types, to.ty) {
                Some((a, r)) => self.place_function(s, p, i, to, a, r),
                None => {
                    let t = self.itself(s, p, i);
                    self.goes(s, i, t, to, self.alone(p));
                }
            },
            Some(Con::Tuple) if ends_in_tuple(p) => self.place_tuple(s, p, i, v, to),
            Some(_) => {
                let t = self.value_at(s, p, i, v, to.body);
                self.goes(s, i, t, to, false);
            }
        }
    }

    /// A place whose type is not known: where that decides how `p` is read, it waits.
    fn place_open(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) {
        let m = self.mark(i);
        let reads = m.reads || !m.gives;
        if !reads && !ends_in_tuple(p) {
            let t = match only(p) {
                Pipe::Var(_) => self.itself(s, only(p), i),
                _ => self.value_at(s, p, i, v, to.body),
            };
            return self.goes(s, i, t, to, self.alone(p));
        }
        let untold = if !reads || to.body || v.is_none() && !m.inner { Untold::Value } else { Untold::Error };
        self.foresee(s, p);
        let id = s.read(i, to.ty, untold);
        self.later.insert(id, Later { p, i, v, to, scope: self.scope, body: self.body, unread: self.unread, several: None });
    }

    /// Binds the variables `p`, read later, binds, for what follows it.
    fn foresee(&mut self, s: &mut Solver, p: &'a Pipe) {
        deep(|| match only(p) {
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
    fn place_function(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, to: Place<'a>, a: T, r: T) {
        let m = self.mark(i);
        // A function's name is that function.
        let name = self.alone(p) && !matches!(p, Pipe::Var(Slot::Global(_) | Slot::Given(_)));
        if name || matches!(s.types.head(a), Some(Con::Fn)) {
            let t = self.itself(s, p, i);
            return self.given(s, i, t, to, self.alone(p));
        }
        if self.lacks_several(p) && !m.inner {
            let t = self.beside(|j| j.value(s, p, i, None));
            let Some((ps, gives)) = s.types.function(t).map(|(ps, r)| (ps.to_vec(), r)) else { return self.given(s, i, t, to, false) };
            let takes = s.types.tuple(&ps);
            let id = s.lacks(i, &ps, gives, to.ty);
            let several = Some(Several { whole: t, takes, gives });
            self.later.insert(id, Later { p, i, v: None, to, scope: self.scope, body: self.body, unread: self.unread, several });
            return;
        }
        let body = Place { ty: r, decl: to.decl.and_then(|t| t.one_param()).map(|(_, r)| r), at: to.at, body: true };
        if m.reads || !m.gives {
            return self.body(s, p, i, Before::of(a), body);
        }
        if ends_in_tuple(p) {
            return self.beside(|j| j.place(s, p, i, None, body));
        }
        let t = self.beside(|j| j.value(s, p, i, None));
        self.given(s, i, t, to, false);
    }

    /// The type of `p` where the function it is is taken.
    pub(super) fn itself(&mut self, s: &mut Solver, p: &'a Pipe, i: u32) -> T {
        match p {
            Pipe::Var(x) => self.slot(s, x),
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
    fn body(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) {
        if ends_in_tuple(p) {
            return self.place(s, p, i, v, to);
        }
        let t = self.value_at(s, p, i, v, true);
        self.goes(s, i, t, to, false);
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
        let left = match self.own_at(f).map(|k| &self.own[k]) {
            Some(o) => (o.params.len() + usize::from(o.last.is_some())).saturating_sub(n),
            None => lacks(sig, n),
        };
        left > 1 && n > 0 && sig.params.last().is_none_or(|p| p.rep == Rep::One)
    }

    /// The place in the group of the function `f` is.
    fn own_at(&self, f: &Fun) -> Option<usize> {
        match f {
            Fun::Def(c) if !self.own.is_empty() => self.own.iter().position(|o| c.def.is_full(o.full)),
            _ => None,
        }
    }

    /// `p`, which ends in a tuple written out, where a tuple is taken: each position is a place.
    fn place_tuple(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) {
        match p {
            Pipe::Seq(ps) => {
                let (last, before) = ps.split_last().expect("a step");
                let (v, _, k) = self.steps(s, before, i + 1, v);
                self.place(s, last, k, v, Place { at: None, ..to });
            }
            Pipe::Tuple(ps, cell) => {
                let ts = s.types.parts(to.ty).to_vec();
                if ts.len() != ps.len() {
                    let t = self.value(s, p, i, v);
                    return self.goes(s, i, t, to, false);
                }
                let decls = to.decl.and_then(|t| t.positions());
                let mut k = i + 1;
                for (n, ((q, _), ty)) in ps.iter().zip(ts).enumerate() {
                    self.place(s, q, k, v, Place { ty, decl: decls.map(|d| &d[n]), at: Some((cell, n)), body: to.body });
                    k = self.mark(k).end;
                }
            }
            _ => unreachable!("a tuple written out"),
        }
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
/// `previous`.
fn steps<'a>(s: &mut Solver, locals: &[TopLocal], previous: Option<&Ty>, ps: &[&'a Pipe]) -> Judge<'a> {
    let mut j = Judge::default();
    let vars = locals.iter().map(|(n, t, _)| (*n, read_ty(s, t))).collect();
    j.scopes.push(Scope { up: None, vars });
    let mut v = previous.and_then(|t| Before::of(read_ty(s, t)));
    for p in ps {
        let i = j.marks.len() as u32;
        j.marks = Marks::of(&j.own, None, std::mem::take(&mut j.marks), p).1;
        if let Some(t) = j.step(s, p, i, v) {
            v = Before::of(t);
        }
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
        j.scopes.push(Scope { up: None, vars: d.names.iter().map(|n| Name::from(*n)).zip(ps.iter().copied()).collect() });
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
        let (result, i) = (j.own[k].result, starts[k]);
        let v = j.own[k].last.filter(|_| d.lead.is_none()).map(|ty| Before { ty, expr: None, at_call: true });
        if d.result.is_some() && j.own[k].gives {
            j.place(s, d.body, i, v, Place::of(result));
        } else if let Some(t) = j.step(s, d.body, i, v) {
            if !j.own[k].gives && !d.silent && !j.mark(i).gives {
                j.wrong(s, i, "a function without a result given");
            }
            match d.result == Some(&Ty::Nothing) && !d.silent {
                true => _ = j.wrong(s, i, "a value where the definition before gives none"),
                false if j.own[k].gives => _ = s.equal(i, result, t),
                false => {}
            }
        }
    }
    j
}
