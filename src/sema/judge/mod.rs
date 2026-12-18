//! The check of what is written by one judgement (`Judge::place`): what stands at a place, with or
//! without a value before it, as the constraints on types it makes (`solve`); one walk of the
//! text, after one that looks at no type (`marks`).
//!
//! - `mod.rs`: places, and what a function of a group is checked as.
//! - `step.rs`: what each way of writing gives.
//! - `marks.rs`: the walk before.
//! - `bracket.rs`: bracket literals.
//! - `write.rs`: the core of it.
//! - `end.rs`: the signatures and what is needed, once solved.
//! - `faults.rs`: what is wrong; `text.rs`: the text it names.
//! - `typed.rs`: whether the types found, written, change how the text is read.
//! - `check.rs`: what is checked, a group of functions or an item of a top level.

mod bracket;
mod check;
mod end;
mod faults;
mod marks;
mod step;
mod text;
mod typed;
mod write;

use super::ast::{Args, Cell, Fields, Fun, Holds, Pipe, Slot};
use super::core::draft::{close, take};
use super::core::{Holds as Kept, Kind, Stmt, Term, VarId};
use super::defs::{Call, Def};
use super::solve::{At, Head as Con, Id, Reader, Reading, Reads, Solver, T, Types, Untold};
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::sym::{Full, Name};
use crate::types::traits::Trait;
use crate::types::{Rep, Ty};
use check::OwnKey;
use faults::Wrong;
use marks::{Depends, Mark, Marks, lacks};
use std::sync::Arc;
use write::{Goes, How, Open, function, read, scope, ty, type_of};

pub(crate) use faults::untold_value;
pub(crate) use marks::{Before as Stands, gives, reads};
pub(crate) use check::{DefCheck, DefTypes, Items, Last, TopLocal, TopTypes, check_defs, defined_type, top_types};
pub(crate) use text::{Origin, nodes};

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

impl Own<'_> {
    /// Those of its parameters, in the order of their names, then that of what it reads at the call.
    fn types(&self) -> Vec<T> {
        let mut ts = self.params.clone();
        match self.def.lead {
            Some(i) => ts.insert(i, self.last.expect("the last parameter")),
            None => ts.extend(self.last),
        }
        ts
    }
}

/// The functions of a group, in order.
#[derive(Default)]
struct Owns<'a> {
    all: Vec<Own<'a>>,
    /// Made at the first call of one, once all are here.
    places: std::cell::OnceCell<FastMap<OwnKey, usize>>,
}

impl<'a> Owns<'a> {
    /// The place of the function a call of `f` calls.
    fn at(&self, f: &Fun) -> Option<usize> {
        match f {
            Fun::Def(c) if c.def.open => self.places.get_or_init(|| self.places()).get(&OwnKey::of(&c.def)).copied(),
            _ => None,
        }
    }

    fn places(&self) -> FastMap<OwnKey, usize> {
        let mut out = FastMap::default();
        for (k, o) in self.iter().enumerate() {
            out.entry(o.def.key()).or_insert(k);
        }
        out
    }

    /// Finds those that give no value: each step of the body gives none, or calls another such function.
    fn find_silent(&mut self) {
        let mut callers: FastMap<usize, Vec<usize>> = FastMap::default();
        let mut left: FastMap<usize, usize> = FastMap::default();
        let mut silent = Vec::new();
        for (k, o) in self.iter().enumerate() {
            let mut on = Vec::new();
            if o.gives && marks::giving(self, o.def, o.def.body, &mut on) {
                continue;
            }
            if !o.gives || on.is_empty() {
                silent.push(k);
                continue;
            }
            left.insert(k, on.len());
            on.into_iter().for_each(|c| callers.entry(c).or_default().push(k));
        }
        while let Some(c) = silent.pop() {
            self[c].gives = false;
            for k in callers.remove(&c).unwrap_or_default() {
                let n = left.get_mut(&k).expect("the calls of a caller");
                *n -= 1;
                if *n == 0 {
                    silent.push(k);
                }
            }
        }
    }
}

impl<'a> std::ops::Deref for Owns<'a> {
    type Target = [Own<'a>];

    fn deref(&self) -> &[Own<'a>] {
        &self.all
    }
}

impl std::ops::DerefMut for Owns<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.all
    }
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
    /// Where its term goes.
    open: u32,
    is: Is,
}

/// The call of a field read or changed, the node at `i`, whose type is not known when it is read.
struct OpenCall<'a> {
    f: &'a crate::types::sums::OpenField,
    i: u32,
    cell: &'a Cell,
    /// The type, and those of the fields.
    vars: Vec<T>,
    body: usize,
    gives: T,
    /// All its arguments and where its term goes; none where no value goes to it.
    filled: Option<(Vec<Term>, u32)>,
}

/// The call of a name the check chooses the function of (`Fun::Open`), the node at `i`, whose arguments are
/// read: the term each is and the type it goes to.
struct OpenPick<'a> {
    o: &'a crate::sema::ast::OpenName,
    p: &'a Pipe,
    args: &'a Args,
    i: u32,
    v: Option<Before>,
    /// What the arguments read: `v`, or what a junction hands on.
    on: Option<Before>,
    terms: Vec<Term>,
    places: Vec<T>,
    /// The value an expression around hands it, where it reads one, and the type that reader takes.
    fed: Option<(Term, T)>,
    used: T,
    body: usize,
    scope: usize,
    open: u32,
    binds: bool,
    function: Option<FnPlace<'a>>,
}

/// The place `to` where a function is taken and the call of a name the check chooses the function of is
/// written: read as the body of a function of `x` until it is known what the call is read as there
/// (`Judge::open_function`).
#[derive(Clone, Copy)]
struct FnPlace<'a> {
    to: Place<'a>,
    body: Place<'a>,
    x: VarId,
    /// The term open until then, holding what the body is read as.
    whole: u32,
}

/// What is read later.
#[derive(Clone, Copy)]
enum Is {
    /// What is written at a place.
    Placed,
    /// An operand of an `@inline` operator (`Judge::operand`).
    Operand,
    /// A call that lacks several parameters, `takes` the tuple of them, where a function is taken.
    Lacks { takes: T, gives: T },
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

#[derive(Clone)]
struct Variable {
    name: Name,
    ty: T,
    /// The variable it only names, itself where it is none.
    same: VarId,
}

/// What an expression asks of the value before it at one call, the cell of that call and the term of
/// the value there.
struct Read<'a> {
    reader: Reader,
    cell: Option<&'a Cell>,
    open: u32,
}

/// What the judgement of one body, or of the top level, makes.
#[derive(Default)]
struct Code {
    vars: Vec<Variable>,
    /// The places in `Judge::needs` of what it needs.
    asked: Vec<usize>,
}

#[derive(Default)]
struct Judge<'a> {
    own: Owns<'a>,
    marks: Vec<Mark>,
    /// The function of the group whose body is read.
    body: usize,
    scopes: Vec<Scope>,
    scope: usize,
    /// The readers of each expression under way, with the cell of each.
    exprs: Vec<Vec<Read<'a>>>,
    /// The type of the value before each of `exprs`.
    expr_from: Vec<T>,
    later: FastMap<Id, Later<'a>>,
    fields: FastMap<Id, OpenCall<'a>>,
    picks: FastMap<Id, OpenPick<'a>>,
    /// The nodes of the names whose function is chosen, in the order chosen.
    picked: Vec<u32>,
    /// The node of a name the check chooses the function of, read next where a function is taken.
    function_at: Option<(u32, FnPlace<'a>)>,
    /// Those whose arguments are read and whose term is not made yet, the last one last.
    unfilled: Vec<Id>,
    /// What the definition of its type, once told, says that a field takes, by the term of what it is given.
    declared: FastMap<u32, &'a Ty>,
    /// The type of a field was not known when it was first asked for.
    field_waited: bool,
    /// The type found for each field read or changed whose type was to be told, by the cell of its call.
    fields_found: Vec<(&'a Cell, Full)>,
    /// The variables that only what is read later binds.
    foreseen: rustc_hash::FxHashSet<VarId>,
    /// The expressions that take one value before them, each with the nodes of its readers.
    made: Vec<(&'a Cell, Vec<Option<&'a Cell>>)>,
    /// Each with the cell of the call.
    needs: Vec<(Option<&'a Cell>, Need<'a>, Option<&'a crate::parse::source::Written>)>,
    /// By body.
    codes: Vec<Code>,
    /// The terms of the bodies of the group.
    bodies: Vec<Term>,
    steps: Steps,
    /// How many assignments were read.
    binds: usize,
    /// The function values, by the body and the first parameter, that bind variables of their own by
    /// the names of those around them.
    apart: rustc_hash::FxHashSet<(usize, VarId)>,
    /// What the terms `Kind::Later` are.
    open: Vec<Open>,
    /// The types of variables that hold no function, as none is written for them.
    values: Vec<(u32, T)>,
    /// The element type of each bracket literal read where nothing told it, and the type of its first
    /// element, which an error writes it as while the element type is not decided yet.
    elements: Vec<(T, T)>,
    /// The parameters written alone that are called on what stands before them, and whether that is the
    /// value at the call.
    called: Vec<(u32, bool)>,
    /// The types of the parameters without one written that are read alone as a value.
    alone_values: Vec<T>,
    /// The bindings of the function variables, by body and variable, in the order of the text: the node
    /// and the type it is bound with.
    functions: FastMap<(usize, VarId), Vec<&'a Cell>>,
    /// The value the steps read leave.
    left: Option<Before>,
    /// For `Fill`: by type of the solver, 1 more than its place among the types written of all the bodies
    /// so far, and how many those are.
    written: (Vec<u32>, u32),
    /// What is wrong whatever the types are.
    wrong: Vec<(u32, Wrong<'a>)>,
    /// What was read, each with its first node: the bodies of the group, or the steps.
    texts: Vec<(u32, &'a Pipe)>,
    /// The functions taken where what is written is the body of one, by its node.
    places: Vec<(u32, T)>,
    /// The nodes written where a function that takes a function is taken, which read no value.
    whole: Vec<u32>,
    origin: Origin,
    /// The variables of the type of the value the steps leave are those of a signature, whose
    /// constraints stay open (`Last::Typed`).
    typed: bool,
    /// What is wrong where it is that a parameter, at this place of a function of the group, has no type
    /// written.
    by_text: Option<faults::ByText>,
    /// The node where the first thing wrong is.
    failed: Option<u32>,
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
        let Some(mut l) = self.later.get(&id).copied() else {
            return match self.picks.contains_key(&id) {
                true => self.read_pick(s, id),
                false => self.read_field(s, id),
            };
        };
        if !self.declared.is_empty() {
            l.to.decl = l.to.decl.or(self.declared.get(&l.open).copied());
        }
        (self.scope, self.body) = (l.scope, l.body);
        let told = how == Reading::Told;
        if !matches!(l.is, Is::Lacks { .. }) {
            self.again(s, l.p, l.i, l.v, matches!(l.is, Is::Placed).then_some(&l.to));
        }
        let t = match (l.is, one_param(&s.types, l.to.ty)) {
            (Is::Lacks { takes, gives }, _) => {
                let Open::Is(t) = self.opened(l.open) else { unreachable!("the function of what a call lacks") };
                match how {
                    Reading::Step => self.lacking_step(s, t, takes, gives, &l),
                    _ => self.given(s, l.i, t, l.to, false, l.p),
                }
            }
            (Is::Operand, _) => self.operand(s, l.p, l.i, l.v, l.to, told),
            (Is::Placed, Some((a, r))) if how == Reading::Written => self.place_function(s, l.p, l.i, l.to, a, r, false),
            (Is::Placed, _) if told => self.place(s, l.p, l.i, l.v, l.to),
            (Is::Placed, _) => {
                let t = self.value_at(s, l.p, l.i, l.v, l.to.body);
                self.goes(s, l.i, t, l.to, self.alone(l.p), l.p)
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
        Pipe::Var(_, _) => true,
        Pipe::App(_, args) | Pipe::Apply(_, args) => args.is_empty(),
        _ => false,
    }
}

/// The cell that says how the value before goes to the step `p`.
fn feed_cell(p: &Pipe) -> Option<&Cell> {
    match p {
        Pipe::App(_, args) | Pipe::Apply(_, args) => Some(&args.cell),
        Pipe::Var(Slot::Param(_, _, c) | Slot::Local(_, Holds::Fn(_, c)), _) => Some(c),
        _ => None,
    }
}

/// Whether what `p` gives is a tuple or a bracket literal written out, whose parts are places of their own.
fn ends_written(p: &Pipe) -> bool {
    ends_in_tuple(p) || bracket::ends_in_bracket(p).is_some()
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

    /// Whether `p` is a name alone that may hold a function: not a variable without a type written,
    /// nor a parameter written `x:_`.
    fn alone(&self, p: &Pipe) -> bool {
        let value = |x: &Slot| match written_for(self.own.get(self.body).map(|o| o.def), x) {
            None => matches!(x, Slot::Local(_, Holds::Value)),
            Some(t) => t.is_some_and(Ty::is_hole),
        };
        alone(p) && !matches!(p, Pipe::Var(x, _) if value(x))
    }

    fn opened(&mut self, k: u32) -> Open {
        std::mem::replace(&mut self.open[k as usize], Open::Is(Term::new(Kind::Global(0), Ty::Nothing)))
    }

    /// A term of type `t` that `o` tells once the types are known.
    fn later(&mut self, o: Open, t: T) -> Term {
        self.open.push(o);
        Term::new(Kind::Later(self.open.len() as u32 - 1), ty(t))
    }

    /// Notes what the call at `cell`, written at `at`, in the body under way needs.
    fn need(&mut self, cell: Option<&'a Cell>, at: Option<&'a crate::parse::source::Written>, what: Need<'a>) {
        self.codes[self.body].asked.push(self.needs.len());
        self.needs.push((cell, what, at));
    }

    /// A variable of the body `k`, of type `t`.
    fn variable(&mut self, k: usize, name: Name, t: T) -> VarId {
        let vars = &mut self.codes[k].vars;
        let v = vars.len() as VarId;
        vars.push(Variable { name, ty: t, same: v });
        v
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

    /// How a function value made of `p`, the node at `i`, at `to` is written.
    fn how(&self, p: &Pipe, i: u32, to: &Place) -> How {
        let node = to.at.and_then(|(c, k)| crate::host::fun::node(p, Some((c.serial(), k))));
        How { holds: to.holds, tail: to.tail, all: false, node, from: Some(i) }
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
                f.node = self.how(p, i, &to).node;
            }
            return t;
        }
        let id = s.give(self.after(i), have, to.ty, false, alone);
        self.gone(id, t, to, p, i)
    }

    /// What is written, `t`, goes to `to`, where a function of one parameter is taken.
    fn given(&mut self, s: &mut Solver, i: u32, t: Term, to: Place<'a>, alone: bool, p: &'a Pipe) -> Term {
        let t = if to.scope { scope(t) } else { t };
        let id = s.give(self.after(i), type_of(&t), to.ty, to.gives_equal(), alone);
        self.gone(id, t, to, p, i)
    }

    fn gone(&mut self, id: Id, term: Term, to: Place<'a>, p: &Pipe, i: u32) -> Term {
        let how = self.how(p, i, &to);
        self.later(Open::Goes(Goes { id, term, to: to.ty, how }), to.ty)
    }

    /// What `p`, the node at `i`, is at the place `to`, after the value `v`.
    fn place(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        deep(|| self.place_in(s, p, i, v, to))
    }

    fn place_in(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        if let Pipe::Tuple(ps, _, Some(_)) = p
            && let [q] = &ps[..]
        {
            return self.place_in(s, q, i + 1, v, to);
        }
        if to.equal() {
            let t = self.value_at(s, p, i, v, to.body);
            return self.goes(s, i, t, to, false, p);
        }
        match s.types.head(to.ty) {
            None if s.types.untold(to.ty) => self.place_open(s, p, i, v, to),
            Some(Con::Fn) if let Some(n) = self.macro_alone(p) => self.wrong(s, i, Wrong::Macro(n, Some(to.ty))),
            Some(Con::Fn) => match one_param(&s.types, to.ty) {
                Some((a, r)) => self.place_function(s, p, i, to, a, r, true),
                None => {
                    let t = self.itself(s, p, i);
                    self.goes(s, i, t, to, self.alone(p), p)
                }
            },
            Some(Con::Tuple) if ends_in_tuple(p) => self.place_tuple(s, p, i, v, to),
            Some(_) if bracket::ends_in_bracket(p).is_some_and(|b| bracket::element_found(&s.types, b, to.ty).is_some()) => self.place_bracket(s, p, i, v, to),
            // One of several types with a field is no function.
            _ => {
                let t = self.value_at(s, p, i, v, to.body);
                self.goes(s, i, t, to, false, p)
            }
        }
    }

    /// A place whose type is not known: where that decides how `p` is read, it waits.
    fn place_open(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        let mut on = self.hangs(s, p, i, v, Some(&to), false);
        on.insert(0, to.ty);
        let m = self.mark(i);
        let reads = m.reads.any() || !m.gives;
        if !reads && !ends_written(p) {
            let t = match p {
                Pipe::Var(x, _) => self.alone_read(s, x, i),
                _ => self.value_at(s, p, i, v, to.body),
            };
            return self.goes(s, i, t, to, self.alone(p), p);
        }
        let untold = if !reads || to.body || v.is_none() && !m.inner.any() { Untold::Value } else { Untold::Error };
        self.read_later(s, on, untold, p, i, v, to, Is::Placed)
    }

    /// `p` is read once one of the types `on` is known.
    #[allow(clippy::too_many_arguments)]
    fn read_later(&mut self, s: &mut Solver, on: Vec<T>, untold: Untold, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>, is: Is) -> Term {
        self.foresee(s, p);
        let id = s.read(self.after(i), on.into(), untold);
        let t = self.later(Open::Is(Term::new(Kind::Global(0), Ty::Nothing)), to.ty);
        self.wait(id, p, i, v, to, is);
        t
    }

    /// The types not known yet that the reading of `p` hangs on, or that of its arguments where it lacks
    /// `several` parameters.
    fn hangs(&mut self, s: &Solver, p: &Pipe, i: u32, v: Option<Before>, to: Option<&Place>, several: bool) -> Vec<T> {
        let hangs = |j: &Self| Depends::Hangs == if several { j.mark(i).inner } else { j.mark(i).reads };
        if ends_written(p) || !hangs(self) {
            return Vec::new();
        }
        let on = self.again(s, p, i, v, to);
        if hangs(self) { on } else { Vec::new() }
    }

    /// Finds the marks of `p` again, after `v` at the place `to`, or where the step around
    /// it is, by the types known now: the open ones met.
    fn again(&mut self, s: &Solver, p: &Pipe, i: u32, v: Option<Before>, to: Option<&Place>) -> Vec<T> {
        let (all, on) = Marks::again(self, s, i, stands(v), to, p);
        let i = i as usize;
        self.marks[i..i + all.len()].copy_from_slice(&all);
        on
    }

    /// The type that the variable `x`, called in the body `k`, takes for the argument `n`, or its
    /// own where that is not known.
    fn argument(&self, s: &Solver, k: usize, x: &Slot, n: usize) -> Option<T> {
        written_for(Some(self.own.get(k)?.def), x)?;
        let (Slot::Param(_, name, _) | Slot::Local(name, _)) = x else { return None };
        let (_, t) = *self.scopes[k].vars.get(name)?;
        match s.types.function(t) {
            Some((ps, _)) => ps.get(n).copied(),
            None => s.types.head(t).is_none().then_some(t),
        }
    }

    /// `p` is read, as the term made last, once the constraint `id` tells how.
    fn wait(&mut self, id: Id, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>, is: Is) {
        let open = self.open.len() as u32 - 1;
        self.later.insert(id, Later { p, i, v, to, scope: self.scope, body: self.body, open, is });
    }

    /// Binds the variables `p`, read later, binds, for what follows it.
    fn foresee(&mut self, s: &mut Solver, p: &'a Pipe) {
        deep(|| match p {
            Pipe::Bind(x, q, ..) => {
                self.foresee(s, q);
                self.foresee_var(s, x);
            }
            Pipe::Unpack(xs, q, _) => {
                self.foresee(s, q);
                xs.iter().for_each(|x| self.foresee_var(s, x));
            }
            Pipe::Seq(ps) => ps.iter().for_each(|q| self.foresee(s, q)),
            Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => ps.iter().for_each(|q| self.foresee(s, q)),
            Pipe::App(_, args) | Pipe::Apply(_, args) => args.iter().for_each(|q| self.foresee(s, q)),
            _ => {}
        })
    }

    fn foresee_var(&mut self, s: &mut Solver, x: &Slot) {
        x.leaves(&mut |x| {
            if let Slot::Local(n, _) = x
                && self.held(*n).is_none()
            {
                let (v, _) = self.var(s, *n);
                self.foreseen.insert(v);
            }
        })
    }

    /// `p` where a function of `a` giving `r` is taken; it may `wait` for the types its reading hangs on.
    #[allow(clippy::too_many_arguments)]
    fn place_function(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, to: Place<'a>, a: T, r: T, wait: bool) -> Term {
        // A function's name is that function.
        let name = self.alone(p) && !matches!(p, Pipe::Var(Slot::Global(_), _));
        let takes = match to.decl.and_then(|t| t.one_param()) {
            Some((a, _)) => matches!(a, Ty::Fn(..)),
            None => matches!(s.types.head(a), Some(Con::Fn)),
        };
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
        let several = self.lacks_several(p);
        if wait {
            let mut on = self.hangs(s, p, i, None, Some(&to), several);
            if to.decl.is_none() && s.types.untold(a) && self.is_body(p, i, several) {
                on.push(a);
            }
            if !on.is_empty() {
                return self.read_later(s, on, Untold::Written, p, i, None, to, Is::Placed);
            }
        }
        if several && !self.mark(i).inner.any() {
            let t = self.value(s, p, i, None);
            let Some((ps, gives)) = s.types.function(type_of(&t)).map(|(ps, r)| (ps.to_vec(), r)) else { return self.given(s, i, t, to, false, p) };
            let takes = s.types.tuple(&ps);
            let id = s.lacks(self.after(i), &ps, gives, to.ty);
            let t = self.later(Open::Is(t), to.ty);
            self.wait(id, p, i, None, to, Is::Lacks { takes, gives });
            return t;
        }
        if let Pipe::App(Fun::Open(_), _) = p
            && self.is_body(p, i, several)
        {
            return self.open_function(s, p, i, to, a, r);
        }
        if self.is_body(p, i, several) {
            let m = self.mark(i);
            let reads = m.reads.any() || !m.gives;
            let decl = to.decl.and_then(|t| t.one_param()).map(|(_, r)| r);
            let x = self.made(self.body, a);
            self.places.push((i, to.ty));
            let scope = to.holds == Kept::Copies && matches!(p, Pipe::Apply(..));
            let body = Place { ty: r, decl, body: true, scope, holds: Kept::Copies, tail: false, ..to };
            let t = self.copied(to.holds, |j| match reads {
                true => j.body(s, p, i, Before::of(x, a), body),
                false => j.place(s, p, i, None, body),
            });
            return self.how(p, i, &to).on(function(to.holds, vec![x], t, ty(to.ty)));
        }
        let t = self.value(s, p, i, None);
        self.given(s, i, t, to, false, p)
    }

    /// Whether `p`, where a function of a value is taken, is the body of one; not a call that lacks `several`
    /// parameters and is one function either way.
    fn is_body(&self, p: &Pipe, i: u32, several: bool) -> bool {
        let m = self.mark(i);
        !(several && !m.inner.any()) && (m.reads.any() || !m.gives || ends_written(p))
    }

    /// `f`, what it binds its own where the function value it writes copies the variables around it.
    fn copied<R>(&mut self, holds: Kept, f: impl FnOnce(&mut Self) -> R) -> R {
        match holds {
            Kept::Copies => self.inside(f),
            Kept::Shares => f(self),
        }
    }

    /// The function `whole` of what a call lacks, as a step on the value the function taken is given.
    fn lacking_step(&mut self, s: &mut Solver, mut whole: Term, takes: T, gives: T, l: &Later<'a>) -> Term {
        let Some((a, r)) = one_param(&s.types, l.to.ty) else { return whole };
        let (out, fills) = (s.types.unknown(), s.types.unknown());
        let id = s.join(at(l.i), a, &[Reader { takes, equal: false }], gives, fills, out);
        let (x, p) = (self.made(self.body, a), self.made(self.body, fills));
        let mut stmts = Vec::new();
        let y = self.later(Open::Fed { join: id, reader: 0, of: p, have: fills, takes }, takes);
        while let Kind::Block(ss, Some(t)) = &mut whole.kind {
            stmts.append(ss);
            whole = take(t);
        }
        let Kind::Fn(f) = &mut whole.kind else { unreachable!("a function of what is lacked") };
        f.params.iter().for_each(|v| self.codes[self.body].vars[*v as usize].name = crate::sym::Sym::EMPTY.into());
        if self.apart.remove(&(self.body, f.params[0])) && l.to.holds == Kept::Copies {
            self.apart.insert((self.body, x));
        }
        stmts.insert(0, Stmt::Unpack(f.params.iter().map(|v| Some(*v)).collect(), y));
        let mut body = take(&mut f.body);
        body.from.get_or_insert(l.i);
        let passes = body.ty == Ty::Nothing;
        let step = function(Kept::Shares, vec![p], close(stmts, Some(body)), ty(fills));
        let t = self.later(Open::Join { id, of: x, step, passes }, out);
        let t = if l.to.holds == Kept::Copies { scope(t) } else { t };
        let id = match l.to.gives_equal() {
            true => s.equal(self.after(l.i), out, r),
            false => s.put(self.after(l.i), out, r),
        };
        let t = self.gone(id, t, Place { ty: r, at: l.to.at, ..Place::of(r) }, l.p, l.i);
        self.how(l.p, l.i, &l.to).on(function(l.to.holds, vec![x], t, ty(l.to.ty)))
    }

    /// `p` where the function it is is taken.
    pub(super) fn itself(&mut self, s: &mut Solver, p: &'a Pipe, i: u32) -> Term {
        match p {
            Pipe::Var(x, _) => self.slot(s, x).from(i),
            _ => self.value(s, p, i, None),
        }
    }

    /// What `p`, the body of a function, gives on `v` goes to `to`: it is no body once more where that
    /// is a function.
    fn body(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        if ends_written(p) {
            return self.place(s, p, i, v, to);
        }
        let t = self.value_at(s, p, i, v, true);
        self.goes(s, i, t, to, false, p)
    }

    /// The `@inline` function `p` is the name of, written alone and lacking parameters.
    fn macro_alone(&self, p: &Pipe) -> Option<crate::sym::Sym> {
        match p {
            Pipe::App(Fun::Def(c), args) if c.def.inline && args.is_empty() && self.lacking(&Fun::Def(c.clone()), 0) > 0 => Some(c.def.name),
            _ => None,
        }
    }

    /// Whether `p` is a call with arguments written that lacks several parameters.
    fn lacks_several(&self, p: &Pipe) -> bool {
        match p {
            Pipe::App(Fun::Open(_), _) => false,
            Pipe::App(f, args) => self.several(f, args.len()),
            Pipe::Apply(x, args) => fn_type(self.own.get(self.body).map(|o| o.def), x).is_some_and(|t| t.params_of().0.len() > args.len() + 1),
            _ => false,
        }
    }

    /// Whether a call of `f` with `n` arguments written lacks several parameters.
    fn several(&self, f: &Fun, n: usize) -> bool {
        self.lacking(f, n) > 1 && n > 0 && marks::sig(f).params.last().is_none_or(|p| p.rep == Rep::One)
    }

    /// How many parameters a call of `f` with `n` arguments lacks.
    fn lacking(&self, f: &Fun, n: usize) -> usize {
        match self.own.at(f).map(|k| &self.own[k]) {
            Some(o) => (o.params.len() + usize::from(o.last.is_some())).saturating_sub(n),
            None => marks::lacking(f, n),
        }
    }

    /// The tuple of type `t` of the positions `ts` as written, by `fields`: run in that order.
    fn ordered(&mut self, ts: Vec<Term>, fields: &Fields, t: T) -> Term {
        let Some(fs) = fields.as_ref().filter(|fs| !fs.is_sorted_by_key(|(_, k)| *k)) else {
            return Term::new(Kind::Tuple(ts), ty(t));
        };
        let mut out = Vec::with_capacity(ts.len());
        let mut all: Vec<Term> = ts.iter().map(|_| Term::new(Kind::Global(0), Ty::Nothing)).collect();
        for ((_, k), t) in fs.iter().zip(ts) {
            let (v, t) = self.hold(t, &mut out);
            all[*k] = read(v, t);
        }
        close(out, Some(Term::new(Kind::Tuple(all), ty(t))))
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
            Pipe::Tuple(ps, cell, fields) => {
                let ts = s.types.parts(to.ty).to_vec();
                if ts.len() != ps.len() {
                    let t = self.value(s, p, i, v);
                    return self.goes(s, i, t, to, false, p);
                }
                let decls = to.decl.and_then(|t| t.positions());
                let mut k = i + 1;
                let mut all = Vec::with_capacity(ps.len());
                for (n, q) in ps.iter().enumerate() {
                    let m = marks::position(fields, n);
                    all.push(self.place(s, q, k, v, Place { ty: ts[m], decl: decls.map(|d| &d[m]), at: Some((cell, n)), ..at }));
                    k = self.mark(k).end;
                }
                self.ordered(all, fields, to.ty).from(i)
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
        Slot::Local(n, Holds::Value) => d.places.of(d.names, |m| Name::from(*m).base, n.base).filter(|_| !n.is_fresh())?,
        _ => return None,
    };
    Some(d.written.get(k)?.as_ref())
}

/// The function type written for the variable `x`.
fn fn_type<'t>(def: Option<&'t DefCheck<'_>>, x: &'t Slot) -> Option<&'t Ty> {
    match x {
        Slot::Local(_, Holds::Fn(t, _)) => Some(t),
        x => written_for(def, x)?.filter(|t| matches!(t, Ty::Fn(..))),
    }
}

/// Whether a function type is written for the variable `x`.
fn typed_fn(def: Option<&DefCheck<'_>>, x: &Slot) -> bool {
    fn_type(def, x).is_some()
}

/// What stands before what is read on `v`.
fn stands(v: Option<Before>) -> Stands {
    match v {
        Some(v) if v.at_call => Stands::Call,
        Some(_) => Stands::Value,
        None => Stands::Nothing,
    }
}

/// `t` written in the text, its type variables and each `_` unknowns.
pub(super) fn read_ty(s: &mut Solver, t: &Ty) -> T {
    let mut vars: FastMap<u32, T> = FastMap::default();
    s.types.of(t, &mut |types, k| *vars.entry(k).or_insert_with(|| types.unknown()))
}

/// The steps `ps` read after those that bound the variables `locals` and gave a value of type
/// `previous`; `before`, steps read and solved already, which messages name.
fn steps<'a>(s: &mut Solver, origin: Origin, locals: &[TopLocal], previous: Option<&Ty>, before: &[&'a Pipe], ps: &[&'a Pipe]) -> Judge<'a> {
    let mut j = Judge { origin, codes: vec![Code::default()], scopes: vec![Scope::default()], ..Judge::default() };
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
        j.marks = Marks::of(&j.own, None, stands(v), std::mem::take(&mut j.marks), p).1;
    }
    for p in ps {
        let i = j.marks.len() as u32;
        j.texts.push((i, *p));
        j.marks = Marks::of(&j.own, None, stands(v), std::mem::take(&mut j.marks), p).1;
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
        j.codes.push(Code::default());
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
        j.own.all.push(Own { full: d.full, params, last, result, gives: d.result != Some(&Ty::Nothing), def: d });
    }
    j.own.find_silent();
    let mut starts = Vec::with_capacity(group.len());
    for (k, d) in group.iter().enumerate() {
        starts.push(j.marks.len() as u32);
        let (m, all) = Marks::of(&j.own, Some(d), d.stands(), std::mem::take(&mut j.marks), d.body);
        j.marks = all;
        debug_assert!(m.gives == j.own[k].gives || d.result == Some(&Ty::Nothing), "{}", d.what);
    }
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
                match d.result == Some(&Ty::Nothing) {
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
