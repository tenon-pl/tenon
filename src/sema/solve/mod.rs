//! The solver of the check: the types of a group of functions, or of one top-level item, from what
//! its places ask of them.
//!
//! The check adds constraints on types with unknowns, then calls `solve` and reads the types and,
//! by constraint, what was chosen. What is found depends on the constraints alone, not on the
//! order they are added in; `at`, their place in the text, only orders the errors.
//!
//! - `run.rs`: what the types known decide.
//! - `stuck.rs`: what is decided where they do not.
//! - `roles.rs`: which `@junction` and `@convert` may be the one.
//! - `types.rs`: types, unification.
//! - `needs.rs`: which implementations cannot be there.
//! - `search.rs`: whether one of several functions of one name surely does not fit its use.
//! - `pairs.rs`: questions about two types alone.
//!
//! The implementations a call needs decide no type, but that a function of several of one name is out
//! where none can be there (`needs.rs`): the check keeps them and looks them up once this is done.

mod needs;
mod pairs;
mod roles;
mod run;
mod search;
mod stuck;
#[cfg(test)]
mod tests;
mod types;

use crate::hash::FastMap;
use crate::types::Ty;
use crate::types::traits::Trait;
use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::rc::Rc;
use std::sync::Arc;

#[cfg(test)]
thread_local! {
    /// The times a constraint was looked at, by all solvers.
    pub(crate) static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The trials made, by all solvers (`Types::trial`).
    pub(crate) static TRIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) use pairs::{fits, meet, unifiable};
pub(crate) use roles::{Reader, Roles, Use};
pub(crate) use types::{Among, Clash, Head, Known, T, Types, Written};

/// A constraint of a `Solver`, by its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Id(pub(crate) u32);

/// The place of a constraint in the text: errors are said in its order.
pub(crate) type At = u64;

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Equal { have: T, want: T },
    Put { from: T, to: T },
    Give { from: T, to: T, equal: bool, alone: bool },
    Join { from: T, readers: Rc<[Reader]>, gives: T, fills: T, out: T },
    /// `on`, the type of the place or those that its reading hangs on.
    Read { on: Rc<[T]>, untold: Untold },
    Lacks { lacks: T, first: T, gives: T, to: T },
    Field(Rc<Field>),
    Pick(Rc<Pick>),
}

/// What `Solver::pick` asks: which of the functions of one name a use is (`docs/evaluation.md` section 3.7).
#[derive(Debug)]
pub(crate) struct Pick {
    pub(crate) all: Vec<Choice>,
    /// The type of each argument written, where it is read as a value whichever function it goes to.
    pub(crate) args: Vec<Option<T>>,
    /// The type of each argument that is not in `args` but reads no value and is no name alone: what it
    /// gives where a value is taken, and where a function is taken, what that function gives.
    pub(crate) gives_alike: Vec<Option<T>>,
    /// The value before the use, or before the expression it is a call of that reads it.
    pub(crate) before: Option<T>,
    /// What the use is.
    pub(crate) used: T,
    /// The types that only the choice tells.
    pub(crate) gives: Vec<T>,
    /// Where the use is written where a function of one parameter is taken and its arguments read no
    /// value: that function type, which one that lacks several parameters fits as the function of the
    /// first of them.
    pub(crate) curried: Option<T>,
    /// Of each function, why it was ruled out; none while it is not.
    pub(crate) out: std::cell::RefCell<Vec<Option<Why>>>,
    /// The only one that fits with no `@convert` and no `@junction` by the types known when last looked at.
    plain: Cell<Option<usize>>,
}

/// The types of one of the functions a `Pick` chooses among, as its signature declares them.
#[derive(Clone, Debug)]
pub(crate) struct Choice {
    /// Its parameters, the last one last, its result, then the type variable of each of `needs`, in one
    /// tuple.
    pub(crate) types: Ty,
    /// The traits its type variables need.
    pub(crate) needs: Vec<Arc<Trait>>,
    /// How many parameters the use lacks.
    pub(crate) left: usize,
    /// From this argument on, each goes to its `TYPE...` parameter, which is not looked at.
    pub(crate) many: Option<usize>,
    /// The parameters declared a type variable, which take a value as it is.
    pub(crate) plain: Vec<bool>,
    /// It gives no value, so a call of it goes nowhere.
    pub(crate) nothing: bool,
}

impl Choice {
    /// Whether what the function taken as the parameter `k` gives is declared a type variable.
    fn gives_plain(&self, k: usize) -> bool {
        let Ty::Tuple(all) = &self.types else { return false };
        matches!(&all[k], Ty::Fn(_, r) if matches!(**r, Ty::Var(_)))
    }
}

/// What rules out a function of a `Pick`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Why {
    /// The argument at this place fits no parameter there.
    Arg(usize),
    /// The value before fits not what it lacks.
    Before,
    /// What it gives, or the function of what it lacks, fits not where the use goes.
    Used,
    /// It needs the first trait, and the type has no implementation of the second, which is the same or
    /// one that the implementation for a type made of that type needs.
    Needs(Arc<Trait>, Arc<Trait>, Ty),
}

/// What `Solver::field` asks.
#[derive(Debug)]
pub(crate) struct Field {
    pub(super) of: T,
    owners: Owners,
    types: Vec<T>,
    /// Nothing but the uses of what the fields hold tells its type any more.
    by_uses: Cell<bool>,
}

/// A type that has the fields asked for, and the type of each, in its type variables.
#[derive(Debug)]
pub(crate) struct Owner {
    pub(crate) ty: Ty,
    pub(crate) fields: Vec<Ty>,
}

/// The types that have the fields asked for, and those types as one `Among`, in one order.
#[derive(Clone, Debug)]
pub(crate) struct Owners {
    all: Arc<[Owner]>,
    types: Among,
}

impl Owners {
    pub(crate) fn types(&self) -> &Among {
        &self.types
    }
}

impl FromIterator<Owner> for Owners {
    fn from_iter<I: IntoIterator<Item = Owner>>(all: I) -> Owners {
        let all: Arc<[Owner]> = all.into_iter().collect();
        let types = all.iter().map(|o| o.ty.clone()).collect();
        Owners { all, types }
    }
}

impl std::ops::Deref for Owners {
    type Target = [Owner];
    fn deref(&self) -> &[Owner] {
        &self.all
    }
}

/// How a `read` whose place no other use tells the type of is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Untold {
    /// What is written is a value, whichever way it is read.
    Value,
    /// The ways to read it differ: an error that asks for the type.
    Error,
    /// The place is known, and what is open in it is asked there: as the text alone says.
    Written,
}

/// How to read what is written at a place (`Reads::read`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    /// By the outermost constructor of the type of the place, which is known.
    Told,
    /// As the text says, what tells more not being known.
    Written,
    /// As a value, nothing telling that type.
    Value,
    /// A call that lacks parameters, as a step that the value given fills.
    Step,
    /// Such a call, as the function of the parameters it lacks.
    Function,
}

/// What a constraint was decided as.
#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    /// The value goes there as it is.
    Equal,
    Convert(Use),
    /// The junction, and for each reader the `put` that takes the value to it, none where it goes
    /// as it is.
    Join(Use, Rc<[Option<Id>]>),
    /// A value as the function that always gives it, its result taken to that of the function type
    /// by a constraint of its own.
    Constant(Id),
    /// A function of several parameters as the function of the tuple of them.
    Tupled,
    /// A function of several parameters as the function of its first one, which gives the function
    /// of the others.
    Curried,
    Read(Reading),
    /// The function of a `Pick` at this place.
    Picked(usize),
    Failed,
}

/// Why a constraint cannot hold. The types are those known when it was found.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fault {
    /// `have` is not `want`: they differ at the parts of the clash.
    Differ { have: T, want: T, clash: Clash },
    /// No `@convert` makes `have` a `want`.
    NoConvert { have: T, want: T },
    /// Several do, none more specific (their places in `Roles`).
    Converts { have: T, want: T, defs: Vec<usize> },
    /// No `@junction` hands `from` on to a step that takes `readers`.
    NoJunction { from: T, readers: Vec<T> },
    /// Several do, none more specific: write the type the step takes.
    Junctions { from: T, readers: Vec<T>, defs: Vec<usize> },
    /// A type only its uses tell, where they tell different ones: each constraint with its type.
    Uses { of: T, uses: Vec<(Id, T)> },
    /// What was chosen while nothing told the type `of`, the value's or what the step gives, is not
    /// what that type, told by what followed, asks for: write it.
    Later { of: T },
    /// A function that lacks several parameters, where nothing tells whether the value `given` is
    /// their tuple or the first one.
    Untold { given: T },
    /// What is written reads a value before it, and nothing tells whether a function is taken.
    UntoldPlace { place: T },
    /// Nothing tells which of several types with the field is `of`, or the uses of the field fit `none`.
    UntoldField { of: T, none: bool },
    /// None of the functions of a name fits its use.
    NoneFits,
    /// Several of them still do once nothing tells more.
    UntoldName,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Error {
    pub(crate) at: At,
    pub(crate) id: Id,
    pub(crate) fault: Fault,
}

/// What reads an argument once the type of its place is known, adding its constraints.
pub(crate) trait Reads {
    fn read(&mut self, s: &mut Solver, id: Id, how: Reading);
}

impl<F: FnMut(&mut Solver, Id, Reading)> Reads for F {
    fn read(&mut self, s: &mut Solver, id: Id, how: Reading) {
        self(s, id, how)
    }
}

struct Constraint {
    at: At,
    /// The one whose answer asks this.
    by: Option<Id>,
    kind: Kind,
    outcome: Option<Outcome>,
    queued: bool,
    /// When stuck, how it is decided and the types it waits for.
    rank: stuck::Rank,
    on: Vec<T>,
    /// Waits for a type another constraint gives.
    blocked: bool,
    /// Of its places among the stuck ones only the one with this number counts.
    turn: u32,
    /// The unknowns it is listed at.
    listed: Vec<T>,
}

/// What is kept of an unknown that a `Field` asks for.
#[derive(Default)]
struct OfFields {
    /// Those of `Solver::blocked` that wait for it, one of `Types::among`.
    held_up: Vec<Id>,
    /// The `Field`s that the uses of what the fields hold are to tell, it being in what one holds.
    by_uses: Vec<Id>,
}

#[derive(Default)]
pub(crate) struct Solver {
    pub(crate) types: Types,
    roles: Rc<Roles>,
    all: Vec<Constraint>,
    /// Constraints to look at: equalities first, then by place in the text.
    queue: BinaryHeap<Reverse<(bool, At, Id)>>,
    /// Constraints nothing known decides, by how they are decided then (`stuck::Rank`).
    stuck: BinaryHeap<Reverse<(stuck::Rank, At, Id, u32)>>,
    /// Those of them that wait for another.
    blocked: Vec<Id>,
    of_fields: FastMap<T, OfFields>,
    /// The constraints that change with an unknown, and those that give it.
    waits: FastMap<T, Vec<Id>>,
    givers: FastMap<T, Vec<Id>>,
    errors: Vec<Error>,
    /// Those decided with a type taken as one nothing tells, to look at again at the end.
    assumed: Vec<Id>,
    /// The junctions that took the type of a value from the step it goes to, with what the step took
    /// and gave then, its unknowns others.
    loose: Vec<(Id, Vec<Reader>, T)>,
    /// Those that waited for the type of the value and for that of its place.
    untold: Vec<Id>,
    /// The types that need a trait, which no function type has, each by its root as of the last `wake`.
    traited: FastMap<T, ()>,
    /// The types without unknowns found to lack no implementation of a trait (`needs.rs`).
    met: needs::Met,
    /// The times a constraint was looked at.
    #[cfg(test)]
    looks: usize,
}

impl Solver {
    pub(crate) fn new(roles: Rc<Roles>) -> Solver {
        Solver { roles, ..Solver::default() }
    }

    /// One for the next item of a top level, which knows the types of those before.
    pub(crate) fn after(roles: Rc<Roles>, known: &mut Known) -> Solver {
        Solver { roles, types: known.take(), ..Solver::default() }
    }

    /// Leaves its types to the next item, and `places` (`Known::places`).
    pub(crate) fn leave(self, known: &mut Known, places: (Vec<u32>, u32)) {
        known.keep(self.types, places);
    }

    /// One without constraints, the space of this one kept; none where that is large.
    pub(crate) fn cleared(mut self) -> Option<Solver> {
        if self.all.len() > 1024 {
            return None;
        }
        self.types.clear();
        self.all.clear();
        self.queue.clear();
        self.stuck.clear();
        self.blocked.clear();
        self.waits.clear();
        self.of_fields.clear();
        self.givers.clear();
        self.errors.clear();
        self.assumed.clear();
        self.loose.clear();
        self.untold.clear();
        self.traited.clear();
        self.met.clear();
        Some(self)
    }

    /// `have` is `want`, as at a place declared a type variable.
    pub(crate) fn equal(&mut self, at: At, have: T, want: T) -> Id {
        self.add(at, Kind::Equal { have, want })
    }

    /// A value goes to a place: as it is or through one `@convert`.
    pub(crate) fn put(&mut self, at: At, from: T, to: T) -> Id {
        self.add(at, Kind::Put { from, to })
    }

    /// What is written goes to a place that may take a function: as `put`; a function where one is
    /// taken as it is, its parameters in a tuple or one by one where it has several; and a value
    /// where a function of one parameter is taken as the function that always gives it, the result
    /// of that function type declared a type variable where `equal`. A type nothing tells is that of
    /// the function taken for a name written `alone`, where no place of a value tells it first, and of
    /// no function for anything else.
    pub(crate) fn give(&mut self, at: At, from: T, to: T, equal: bool, alone: bool) -> Id {
        self.add(at, Kind::Give { from, to, equal, alone })
    }

    /// The value of type `from` goes by a junction to the step whose parts `readers` read it and
    /// which gives `gives` (`Types::own` for a step without a value); `fills` is the value the
    /// junction hands the step, `out` what comes of it.
    pub(crate) fn join(&mut self, at: At, from: T, readers: &[Reader], gives: T, fills: T, out: T) -> Id {
        self.add(at, Kind::Join { from, readers: readers.into(), gives, fills, out })
    }

    /// Asks how what is written at a place of type `on[0]`, or one known, is read: once one of `on` is told.
    pub(crate) fn read(&mut self, at: At, on: Rc<[T]>, untold: Untold) -> Id {
        self.add(at, Kind::Read { on, untold })
    }

    /// Asks how a call that lacks the parameters `lacks`, two or more, and then gives `gives` is
    /// read where the function type `to` of one parameter is taken.
    pub(crate) fn lacks(&mut self, at: At, lacks: &[T], gives: T, to: T) -> Id {
        let rest = self.types.func(&lacks[1..], gives);
        let first = self.types.func(&[lacks[0]], rest);
        let lacks = self.types.tuple(lacks);
        self.add(at, Kind::Lacks { lacks, first, gives, to })
    }

    /// `of`, one of the types of `owners` (`Types::one_of`), has fields of the types `types`; what asks
    /// is read (`Reads::read`) once it is known.
    pub(crate) fn field(&mut self, at: At, of: T, owners: &Owners, types: &[T]) -> Id {
        self.add(at, Kind::Field(Rc::new(Field { of, owners: owners.clone(), types: types.into(), by_uses: Cell::new(false) })))
    }

    /// Which of the functions `all` a use is, the types of its arguments `args`, after the value `before`,
    /// where `used` is taken; what asks is read (`Reads::read`) once it is known. The types `gives` are
    /// only the choice's to tell.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pick(&mut self, at: At, all: Vec<Choice>, args: Vec<Option<T>>, gives_alike: Vec<Option<T>>, before: Option<T>, used: T, gives: Vec<T>, curried: Option<T>) -> Id {
        let out = std::cell::RefCell::new(vec![None; all.len()]);
        self.add(at, Kind::Pick(Rc::new(Pick { all, args, gives_alike, before, used, gives, curried, out, plain: Cell::new(None) })))
    }

    /// The place that `id` takes a value to turned out to be declared a type variable (`equal`).
    pub(crate) fn as_it_is(&mut self, id: Id) {
        let c = &mut self.all[id.0 as usize];
        if let (Kind::Put { from, to } | Kind::Give { from, to, .. }, None) = (&c.kind, &c.outcome) {
            c.kind = Kind::Equal { have: *from, want: *to };
            self.look_again([id]);
        }
    }

    /// The reader `k` of the junction `id` turned out to read nothing.
    pub(crate) fn withdraw(&mut self, id: Id, k: usize) {
        let c = &mut self.all[id.0 as usize];
        if let (Kind::Join { readers, .. }, None) = (&mut c.kind, &c.outcome) {
            *readers = readers.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, r)| *r).collect();
            self.look_again([id]);
        }
    }

    /// `t` needs a trait, so it is no function.
    pub(crate) fn has_trait(&mut self, t: T) {
        self.traited.insert(self.types.root(t), ());
    }

    /// Whether `t` is of a type that needs a trait.
    pub(super) fn no_function(&self, t: T) -> bool {
        let r = self.types.root(t);
        match self.types.is_settled() {
            true => self.traited.contains_key(&r),
            false => self.traited.keys().any(|u| self.types.root(*u) == r),
        }
    }

    fn add(&mut self, at: At, kind: Kind) -> Id {
        let id = Id(self.all.len() as u32);
        self.all.push(Constraint { at, by: None, kind, outcome: None, queued: false, rank: stuck::Rank::Untold, on: Vec::new(), blocked: false, turn: 0, listed: Vec::new() });
        self.look_at(id);
        id
    }

    fn look_at(&mut self, id: Id) {
        let c = &mut self.all[id.0 as usize];
        if c.outcome.is_none() && !c.queued {
            c.queued = true;
            self.queue.push(Reverse((!matches!(c.kind, Kind::Equal { .. }), c.at, id)));
        }
    }

    /// `look_at` of each of `ids`, kept out of the way of the others.
    #[cold]
    #[inline(never)]
    fn look_again(&mut self, ids: impl IntoIterator<Item = Id>) {
        ids.into_iter().for_each(|id| self.look_at(id));
    }

    /// What `id` was decided as, once solved.
    pub(crate) fn outcome(&self, id: Id) -> &Outcome {
        self.all[id.0 as usize].outcome.as_ref().unwrap_or(&Outcome::Failed)
    }

    /// Whether `id` was not decided when it was first looked at.
    pub(crate) fn was_stuck(&self, id: Id) -> bool {
        self.all[id.0 as usize].turn > 0
    }

    /// What `id` asks, or the constraint whose answer asked it: its number, its place in the text and
    /// what it asks.
    pub(crate) fn source(&self, mut id: Id) -> (Id, At, &Kind) {
        while let Some(by) = self.all[id.0 as usize].by {
            id = by;
        }
        let c = &self.all[id.0 as usize];
        (id, c.at, &c.kind)
    }

    pub(crate) fn asks(&self, id: Id) -> &Kind {
        &self.all[id.0 as usize].kind
    }

    /// The junctions asked for at the place `at` of the text.
    pub(crate) fn joins(&self, at: At) -> impl Iterator<Item = Id> {
        (0..self.all.len() as u32).map(Id).filter(move |id| {
            let c = &self.all[id.0 as usize];
            c.at == at && matches!(c.kind, Kind::Join { .. })
        })
    }

    /// The types written out, the first type variable numbered `first`.
    pub(crate) fn written(&self, first: u32) -> Written<'_> {
        Written::new(&self.types, first)
    }
}
