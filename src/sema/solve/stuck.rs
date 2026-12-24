//! The constraints nothing known decides: what no one tells is taken from the place that wants it,
//! or is an error (`Rank`). First come those that wait for a type no other constraint gives, then
//! those that wait only for each other; all of one rank are decided together, so that no order shows.

use super::roles::{self, Candidate, Roles, Site, one_param, ways};
use super::run::Look;
use super::{Error, Fault, Id, Kind, Outcome, Reader, Reading, Reads, Solver, T, Types};
use crate::hash::FastMap;
use std::rc::Rc;
use std::cmp::Reverse;

/// How a stuck constraint is decided, those of the first rank present before all others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rank {
    /// A value of unknown type is of the type its place takes.
    Wanted,
    /// A value of unknown type that may be a function, where one of one parameter is taken: of the
    /// type of that place, after `Wanted`, so that a place that takes no function tells it first.
    Function,
    /// A place of unknown type takes what it is given.
    Given,
    /// An argument that is the same function whether it is read as a value or where one is taken.
    Value,
    /// Both unknown, or alike but for parts unknown in both: they are one type.
    Same,
    /// A value of known type and a step or a place of one known in part: the unknown parts are
    /// free, so one junction must be left.
    Free,
    /// What is written where a function is taken is no function, so the constant one.
    Constant,
    /// What is written at a known place, whose reading hangs on types that nothing tells.
    Written,
    /// Nothing tells which of several types has the field: the uses of what the field holds are to.
    Field,
    /// They have told all they do.
    Which,
    /// Nothing tells which function of one name a use is.
    Pick,
    /// Nothing tells, and the answers differ.
    Untold,
}

impl Solver {
    /// The stuck constraints to decide next, all of one rank.
    pub(super) fn next_stuck(&mut self) -> Vec<Id> {
        for rank in [Rank::Wanted, Rank::Function, Rank::Given, Rank::Value, Rank::Same, Rank::Free, Rank::Constant, Rank::Written] {
            let ids = self.of_rank(rank);
            let (blocked, free): (Vec<Id>, Vec<Id>) = ids.into_iter().partition(|id| self.waits_for_others(*id));
            self.hold_up(blocked);
            if !free.is_empty() {
                return free;
            }
        }
        let cycles = self.sources();
        let rank = cycles.iter().map(|id| self.all[id.0 as usize].rank).min();
        if let Some(rank) = rank.filter(|r| *r < Rank::Field) {
            return cycles.into_iter().filter(|id| self.all[id.0 as usize].rank == rank).collect();
        }
        for rank in [Rank::Field, Rank::Which, Rank::Pick, Rank::Untold].into_iter().skip(if self.types.any_among() { 0 } else { 2 }) {
            let mut ids = self.of_rank(rank);
            ids.extend(cycles.iter().filter(|id| self.all[id.0 as usize].rank == rank && self.all[id.0 as usize].blocked));
            if ids.is_empty() {
                continue;
            }
            let (free, blocked): (Vec<Id>, Vec<Id>) = ids.into_iter().partition(|id| !self.waits_for_others(*id));
            let plain = |id: &Id| matches!(&self.all[id.0 as usize].kind, Kind::Pick(p) if p.plain.get().is_some());
            if free.is_empty() || !free.iter().any(plain) && blocked.iter().any(plain) {
                return [free, blocked].concat();
            }
            self.hold_up(blocked);
            return free;
        }
        Vec::new()
    }

    /// Notes that the constraints `ids` wait for others.
    #[inline]
    fn hold_up(&mut self, ids: Vec<Id>) {
        if self.types.any_among() {
            self.hold_up_among(&ids);
        }
        for id in ids {
            self.all[id.0 as usize].blocked = true;
            self.blocked.push(id);
        }
    }

    #[cold]
    fn hold_up_among(&mut self, ids: &[Id]) {
        for id in ids {
            for u in self.waited(*id) {
                if self.types.among(u).is_some() {
                    self.of_fields.entry(u).or_default().held_up.push(*id);
                }
            }
        }
    }

    /// Takes the stuck constraints of `rank`, which is the first left, in the order of the text.
    fn of_rank(&mut self, rank: Rank) -> Vec<Id> {
        let mut out = Vec::new();
        while let Some(Reverse((r, _, id, turn))) = self.stuck.peek().copied()
            && r == rank
        {
            self.stuck.pop();
            let c = &self.all[id.0 as usize];
            if c.outcome.is_none() && c.turn == turn && !c.blocked {
                out.push(id);
            }
        }
        out
    }

    fn waits_for_others(&mut self, id: Id) -> bool {
        self.waited(id).into_iter().any(|u| self.given(u, Some(id)))
    }

    /// The unknowns `id` waits for.
    fn waited(&mut self, id: Id) -> Vec<T> {
        let mut open = Vec::new();
        let on = std::mem::take(&mut self.all[id.0 as usize].on);
        self.types.unknowns(&on, &mut open);
        self.all[id.0 as usize].on = on;
        open
    }

    /// Of the constraints that wait for others, all that wait only for each other: the members of
    /// every cycle none of whose members waits for one outside it. Those that wait for nobody count
    /// as such a cycle where they are waited for.
    fn sources(&mut self) -> Vec<Id> {
        let mut blocked = std::mem::take(&mut self.blocked);
        blocked.retain(|id| self.all[id.0 as usize].blocked && self.all[id.0 as usize].outcome.is_none());
        blocked.sort_unstable();
        blocked.dedup();
        let mut s = Search::default();
        for id in &blocked {
            if !s.number.contains_key(id) {
                self.search(*id, &mut s);
            }
        }
        self.blocked = blocked;
        s.sources.sort_by_key(|id| (self.at(*id), *id));
        s.sources
    }

    /// Those that give what `id` waits for.
    fn waits_on(&mut self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        for u in self.waited(id) {
            let all = &self.all;
            out.extend(self.givers.get(&u).into_iter().flatten().filter(|g| **g != id && all[g.0 as usize].outcome.is_none()));
        }
        out
    }

    /// Tarjan's search for strongly connected components from `id`, which waits for what it has
    /// edges to.
    fn search(&mut self, id: Id, s: &mut Search) {
        let mut path = vec![(id, self.waits_on(id), false)];
        s.enter(id);
        while let Some((id, to, leaves)) = path.last_mut() {
            let id = *id;
            match to.pop() {
                Some(g) => match s.number.get(&g) {
                    None => {
                        let to = self.waits_on(g);
                        s.enter(g);
                        path.push((g, to, false));
                    }
                    Some(n) if s.open.contains(&g) => {
                        let n = *n;
                        s.lower(id, n);
                    }
                    Some(_) => *leaves = true,
                },
                None => {
                    let (leaves, low, number) = (*leaves, s.low[&id], s.number[&id]);
                    path.pop();
                    let root = low == number;
                    if let Some((p, _, out)) = path.last_mut() {
                        *out |= root || leaves;
                        s.lower(*p, low);
                    }
                    if root {
                        let from = s.stack.iter().position(|x| *x == id).expect("on the stack");
                        let members = s.stack.split_off(from);
                        members.iter().for_each(|m| {
                            s.open.remove(m);
                        });
                        if !leaves {
                            s.sources.extend(members);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn decide(&mut self, batch: Vec<Id>, reads: &mut dyn Reads) {
        match self.all[batch[0].0 as usize].rank {
            Rank::Function => {
                let (values, functions): (Vec<Id>, Vec<Id>) = batch.into_iter().partition(|id| match self.all[id.0 as usize].kind {
                    Kind::Give { from, .. } => self.no_function(from),
                    _ => false,
                });
                self.constants(values, reads);
                if !functions.is_empty() {
                    self.assume(&functions);
                }
            }
            Rank::Wanted | Rank::Given | Rank::Same => self.assume(&batch),
            Rank::Free => {
                let found: Vec<(Id, Result<usize, Fault>)> = batch.into_iter().map(|id| (id, self.free(id))).collect();
                found.into_iter().for_each(|(id, f)| self.take(id, f, reads));
            }
            Rank::Value => batch.into_iter().for_each(|id| self.done(id, Outcome::Read(Reading::Value), reads)),
            Rank::Written => batch.into_iter().for_each(|id| self.done(id, Outcome::Read(Reading::Written), reads)),
            Rank::Field => self.tell_by_uses(batch),
            Rank::Which => {
                for id in batch {
                    let Kind::Field(f) = &self.all[id.0 as usize].kind else { unreachable!("a field") };
                    self.fail(id, Fault::UntoldField { of: f.of, none: false });
                }
            }
            Rank::Pick => {
                let plain = |id: &Id| if let Kind::Pick(p) = &self.all[id.0 as usize].kind { p.plain.get().map(|k| (*id, k)) } else { None };
                let found: Vec<(Id, usize)> = batch.iter().filter_map(plain).collect();
                if found.is_empty() {
                    return batch.into_iter().for_each(|id| self.fail(id, Fault::UntoldName));
                }
                found.into_iter().for_each(|(id, k)| self.done(id, Outcome::Picked(k), reads));
                // Those whose types that told something of are looked at again; the others wait on.
                for id in batch {
                    let c = &mut self.all[id.0 as usize];
                    if c.outcome.is_none() {
                        c.blocked = false;
                        self.stuck.push(Reverse((Rank::Pick, c.at, id, c.turn)));
                    }
                }
            }
            Rank::Constant => self.constants(batch, reads),
            Rank::Untold => {
                let mut found: Vec<(Id, usize)> = batch.iter().flat_map(|id| self.by_place(*id)).collect();
                found.sort_unstable();
                found.dedup();
                if !found.is_empty() {
                    found.into_iter().for_each(|(id, def)| self.take(id, Ok(def), reads));
                    return batch.into_iter().for_each(|id| self.look_at(id));
                }
                for id in batch {
                    let on = self.all[id.0 as usize].on[0];
                    let read = matches!(self.all[id.0 as usize].kind, Kind::Read { .. });
                    self.fail(id, if read { Fault::UntoldPlace { place: on } } else { Fault::Untold { given: on } });
                }
            }
        }
    }

    /// What `batch` gives where a function is taken is no function: the constant one.
    fn constants(&mut self, batch: Vec<Id>, reads: &mut dyn Reads) {
        for id in batch {
            let Kind::Give { from, to, equal, .. } = self.all[id.0 as usize].kind else { unreachable!("a value given") };
            let (_, r) = one_param(&self.types, to).expect("a function of one parameter");
            let o = self.constant(id, from, r, equal);
            self.assumed.push(id);
            self.done(id, o, reads);
        }
    }

    /// Decides the stuck `id` by the junction or `@convert` found, or a function given the tuple of its
    /// parameters by that.
    fn take(&mut self, id: Id, found: Result<usize, Fault>, reads: &mut dyn Reads) {
        if self.all[id.0 as usize].outcome.is_some() {
            return;
        }
        let m = self.types.mark();
        let look = match (found, self.all[id.0 as usize].kind.clone()) {
            (Ok(c), Kind::Give { from, to, .. } | Kind::Put { from, to }) if !roles::wraps(&self.types, from, to) => match self.roles.clone().convert(&mut self.types, c, from, to) {
                Some(u) => Look::Done(Outcome::Convert(u)),
                None => Look::Fail(Fault::NoConvert { have: from, want: to }),
            },
            (Ok(def), Kind::Join { from, readers, gives, fills, out }) => self.join_by(id, def, &Site { from, readers: &readers, gives }, fills, out),
            (Ok(_), Kind::Give { from, to, .. } | Kind::Put { from, to }) => self.tupled(from, to),
            (Err(f), _) => Look::Fail(f),
            _ => unreachable!("a value that goes on"),
        };
        match look {
            Look::Done(o) => {
                self.assumed.push(id);
                self.done(id, o, reads);
            }
            Look::Fail(f) => {
                self.types.unlink(m);
                self.fail(id, f);
            }
            Look::Wait { .. } => unreachable!("a way taken"),
        }
    }

    /// The junctions that hand on what the stuck `id` waits for, each by the only definition that
    /// leaves `id` an answer.
    fn by_place(&mut self, id: Id) -> Vec<(Id, usize)> {
        let on = self.types.root(self.all[id.0 as usize].on[0]);
        let waits = self.waits.get(&on).cloned().unwrap_or_default();
        let (kind, roles) = (self.all[id.0 as usize].kind.clone(), self.roles.clone());
        let mut out = Vec::new();
        for j in waits {
            let c = &self.all[j.0 as usize];
            let Kind::Join { from, readers, gives, .. } = &c.kind.clone() else { continue };
            if c.outcome.is_some() || !readers.iter().any(|r| self.types.root(r.takes) == on) {
                continue;
            }
            let s = Site { from: *from, readers, gives: *gives };
            let found = roles.junctions(&mut self.types, &s, false);
            let mut left = found.iter().filter(|c| {
                self.types.trial(|types| match roles.join(types, c.def, &s) {
                    Some((_, takes, _)) => types.unify(takes, on).is_ok() && possible(types, &roles, &kind),
                    None => false,
                })
            });
            if let (Some(c), None) = (left.next(), left.next()) {
                out.push((j, c.def));
            }
        }
        out
    }

    /// Makes the unknown type each of `batch` waits for the one its place, or the value, has.
    fn assume(&mut self, batch: &[Id]) {
        let mut uses: Vec<(Id, T, T)> = Vec::new();
        let mut joins: Vec<Id> = Vec::new();
        for id in batch {
            let c = &self.all[id.0 as usize];
            match (&c.kind, c.rank) {
                (Kind::Put { from, to } | Kind::Give { from, to, .. }, Rank::Given) => uses.push((*id, *to, *from)),
                (Kind::Put { from, to } | Kind::Give { from, to, .. }, _) => uses.push((*id, *from, *to)),
                (Kind::Join { from, readers, .. }, rank) => {
                    let known = |r: &&Reader| rank == Rank::Same || !self.types.is_open(r.takes);
                    uses.extend(readers.iter().filter(known).map(|r| (*id, *from, r.takes)));
                    joins.push(*id);
                }
                _ => unreachable!("a constraint with a value"),
            }
        }
        for id in joins {
            let Kind::Join { readers, gives, .. } = self.all[id.0 as usize].kind.clone() else { unreachable!("a junction") };
            let mut vars = FastMap::default();
            let readers = readers.iter().map(|r| Reader { takes: self.types.copied(r.takes, &mut vars), ..*r }).collect();
            let gives = self.types.copied(gives, &mut vars);
            self.loose.push((id, readers, gives));
        }
        // A place that takes a function of several parameters says more than one that takes a function
        // of one, which that function goes to too.
        let count = |s: &Solver, t: T| s.types.function(t).map_or(0, |(ps, _)| ps.len());
        let several: Vec<T> = uses.iter().filter(|(_, _, t)| count(self, *t) > 1).map(|(_, u, _)| self.types.root(*u)).collect();
        if !several.is_empty() {
            let (kept, left): (Vec<_>, Vec<_>) = uses.into_iter().partition(|(_, u, t)| count(self, *t) != 1 || !several.contains(&self.types.root(*u)));
            uses = kept;
            // Those kept may all fail and tell no type.
            left.into_iter().for_each(|(id, ..)| self.look_at(id));
        }
        let mut by: FastMap<T, Vec<(Id, T)>> = FastMap::default();
        for (id, u, t) in &uses {
            by.entry(self.types.root(*u)).or_default().push((*id, *t));
        }
        let of: Vec<T> = uses.iter().map(|(_, u, _)| self.types.root(*u)).collect();
        for ((id, u, t), of) in uses.into_iter().zip(of) {
            let m = self.types.mark();
            if let Err(clash) = self.types.unify(u, t) {
                self.types.unlink(m);
                self.all[id.0 as usize].outcome = Some(Outcome::Failed);
                let fault = match by.get_mut(&of).map(std::mem::take) {
                    Some(l) if l.len() > 1 => Fault::Uses { of, uses: l },
                    Some(l) if l.is_empty() => continue,
                    _ => Fault::Differ { have: u, want: t, clash },
                };
                self.errors.push(Error { at: self.at(id), id, fault });
            }
        }
        self.wake();
    }

    /// The junction of the stuck `id`, the types only its step's result would tell taken as types
    /// of their own, and no `@convert` where one could do without; or its `@convert`. Of several left the one
    /// that goes before the others.
    fn free(&mut self, id: Id) -> Result<usize, Fault> {
        let Kind::Join { from, readers, gives, .. } = self.all[id.0 as usize].kind.clone() else {
            let (Kind::Put { from, to } | Kind::Give { from, to, .. }) = self.all[id.0 as usize].kind else { unreachable!("a value that goes to a place") };
            if roles::wraps(&self.types, from, to) {
                return Ok(0);
            }
            let defs = self.roles.clone().converts(&mut self.types, from, to);
            if let Some(c) = self.roles.first_convert(&defs) {
                return Ok(c);
            }
            return Err(Fault::Converts { have: from, want: to, defs });
        };
        let takes: Vec<T> = readers.iter().map(|r| r.takes).collect();
        // A value of the type the step takes but for parts of it that nothing tells is of that type.
        let same = self.types.trial(|types| {
            let mut open = Vec::new();
            types.unknowns(&takes, &mut open);
            roles::hold_all(types, &open);
            match readers.iter().all(|r| types.alike(from, r.takes) && types.unify(from, r.takes).is_ok()) {
                true => self.roles.junctions(types, &Site { from, readers: &readers, gives }, true),
                false => Rc::default(),
            }
        });
        if let [c] = same[..] {
            return Ok(c.def);
        }
        let (mut own, mut shared) = (Vec::new(), Vec::new());
        self.types.unknowns(&[gives], &mut own);
        self.types.unknowns(&[&[from], &takes[..]].concat(), &mut shared);
        own.retain(|u| !shared.contains(u));
        let s = Site { from, readers: &readers, gives };
        let roles = self.roles.clone();
        let mut left: Rc<[Candidate]> = Rc::default();
        for (held, plain) in [(true, false), (true, true), (false, true), (false, false)] {
            let found = self.types.trial(|types| {
                if held {
                    roles::hold_all(types, &own);
                }
                roles.junctions(types, &s, plain)
            });
            match found[..] {
                [c] => return Ok(c.def),
                [] => {}
                _ => left = found,
            }
            if plain && !left.is_empty() {
                break;
            }
        }
        if let Some(def) = self.roles.first_junction(&left) {
            return Ok(def);
        }
        Err(Fault::Junctions { from, readers: takes, defs: left.iter().map(|c| c.def).collect() })
    }

    /// Whether where a value goes told its type and may do otherwise with the types found written: a
    /// junction that was one of several with that type known from the start, or a constraint that waited
    /// for both the value and its place and would be decided by what one of them is then.
    pub(crate) fn told_by_use(&mut self) -> bool {
        let roles = self.roles.clone();
        std::mem::take(&mut self.loose).into_iter().any(|(id, readers, gives)| {
            let Kind::Join { from, .. } = self.all[id.0 as usize].kind else { return false };
            !self.types.is_open(from) && roles.junctions(&mut self.types, &Site { from, readers: &readers, gives }, false).len() != 1
        }) || std::mem::take(&mut self.untold).into_iter().any(|id| {
            let c = &self.all[id.0 as usize];
            match (&c.kind, &c.outcome) {
                // A value of a type nothing tells is the constant function there, unless a name.
                (Kind::Give { to, alone, .. }, Some(Outcome::Equal)) => !alone && one_param(&self.types, *to).is_some(),
                (_, Some(Outcome::Equal)) => false,
                (Kind::Join { from, readers, .. }, _) => {
                    let types = &mut self.types;
                    !types.trial(|types| {
                        types.hold();
                        readers.iter().all(|r| types.unify(*from, r.takes).is_ok())
                    })
                }
                _ => true,
            }
        })
    }

    /// An error for each constraint that what is known now decides in another way than it was.
    pub(super) fn look_back(&mut self) {
        for id in std::mem::take(&mut self.assumed) {
            let c = &self.all[id.0 as usize];
            let (of, same) = match (&c.kind.clone(), &c.outcome) {
                (Kind::Give { .. } | Kind::Put { .. }, Some(Outcome::Tupled)) => continue,
                (Kind::Give { from, to, .. } | Kind::Put { from, to }, Some(Outcome::Convert(u))) => {
                    let found = self.roles.clone().converts(&mut self.types, *from, *to);
                    (*from, self.roles.first_convert(&found) == Some(u.def))
                }
                (Kind::Give { from, .. }, _) => (*from, self.types.function(*from).is_none()),
                (Kind::Join { from, readers, gives, .. }, Some(Outcome::Join(by, _))) => {
                    let (def, s) = (by.def, Site { from: *from, readers, gives: *gives });
                    let found = self.roles.clone().junctions(&mut self.types, &s, false);
                    (*gives, found.iter().any(|c| c.def == def) && (found.len() == 1 || self.free(id).is_ok_and(|d| d == def)))
                }
                _ => continue,
            };
            if !same {
                self.errors.push(Error { at: self.at(id), id, fault: Fault::Later { of } });
            }
        }
    }
}

/// Whether the constraint `kind`, which waits for how a function is given, still has an answer.
fn possible(types: &mut Types, roles: &Roles, kind: &Kind) -> bool {
    match kind {
        Kind::Give { from, to, .. } | Kind::Put { from, to } => ways(types, *from).iter().any(|f| types.trial(|types| types.unify(*f, *to).is_ok())),
        Kind::Lacks { lacks, first, gives, to } => {
            let Some((a, _)) = one_param(types, *to) else { return true };
            let reader = [Reader { takes: *lacks, equal: false }];
            !roles.junctions(types, &Site { from: a, readers: &reader, gives: *gives }, false).is_empty() || types.trial(|types| types.unify(*first, *to).is_ok())
        }
        _ => true,
    }
}

/// The state of `Solver::search`.
#[derive(Default)]
struct Search {
    number: FastMap<Id, u32>,
    low: FastMap<Id, u32>,
    stack: Vec<Id>,
    open: rustc_hash::FxHashSet<Id>,
    sources: Vec<Id>,
}

impl Search {
    fn enter(&mut self, id: Id) {
        let n = self.number.len() as u32;
        self.number.insert(id, n);
        self.low.insert(id, n);
        self.stack.push(id);
        self.open.insert(id);
    }

    fn lower(&mut self, id: Id, n: u32) {
        let l = self.low.get_mut(&id).expect("entered");
        *l = n.min(*l);
    }
}
