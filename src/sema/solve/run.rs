//! What a `Solver` does with its constraints: equalities first, then every constraint whose answer
//! no type still unknown can change, each of which may make others such; when none is left, those
//! that are stuck (`stuck.rs`), and again.

use super::roles::{Site, one_param, ways, wraps};
use super::stuck::Rank;
use super::{Error, Fault, Id, Kind, Outcome, Reader, Reading, Reads, Solver, T, Untold};
use std::cmp::Reverse;
use std::rc::Rc;

/// What one look at a constraint found.
pub(super) enum Look {
    Done(Outcome),
    Fail(Fault),
    /// It waits for the types `on`, gives `gives`, and is of this rank when stuck.
    Wait { rank: Rank, on: Vec<T>, gives: Vec<T> },
}

impl Solver {
    /// Decides every constraint, those `reads` adds too, or finds the errors, by their place in
    /// the text: all that the first step that fails finds.
    pub(crate) fn solve(&mut self, reads: &mut dyn Reads) -> Result<(), Vec<Error>> {
        loop {
            while let Some(Reverse((_, _, id))) = self.queue.pop() {
                self.all[id.0 as usize].queued = false;
                if self.all[id.0 as usize].outcome.is_none() {
                    self.look(id, reads);
                }
            }
            if !self.errors.is_empty() {
                self.errors.sort_by_key(|e| (e.at, e.id));
                return Err(std::mem::take(&mut self.errors));
            }
            let batch = self.next_stuck();
            if batch.is_empty() {
                debug_assert!(self.all.iter().all(|c| c.outcome.is_some()), "a constraint not decided");
                self.look_back();
                if self.errors.is_empty() {
                    self.types.shorten();
                    return Ok(());
                }
                continue;
            }
            self.decide(batch, reads);
        }
    }

    pub(super) fn at(&self, id: Id) -> super::At {
        self.all[id.0 as usize].at
    }

    fn look(&mut self, id: Id, reads: &mut dyn Reads) {
        #[cfg(test)]
        {
            self.looks += 1;
        }
        let kind = self.all[id.0 as usize].kind.clone();
        match &kind {
            Kind::Put { from, to } | Kind::Give { from, to, .. } => self.types.note_closed([*from, *to]),
            Kind::Join { from, readers, gives, .. } => self.types.note_closed([*from, *gives].into_iter().chain(readers.iter().map(|r| r.takes))),
            Kind::Lacks { lacks, first, gives, to } => self.types.note_closed([*lacks, *first, *gives, *to]),
            Kind::Equal { .. } | Kind::Read { .. } => {}
        }
        let m = self.types.mark();
        let found = match &kind {
            Kind::Equal { have, want } => self.equals(*have, *want, *have, *want),
            Kind::Put { from, to } => self.look_put(*from, *to),
            Kind::Give { from, to, equal, alone } => self.look_give(id, *from, *to, *equal, *alone),
            Kind::Join { from, readers, gives, fills, out } => self.look_join(id, *from, readers, *gives, *fills, *out),
            Kind::Read { on, untold } => match on.iter().all(|t| self.types.is_open(*t)) {
                false => Look::Done(Outcome::Read(Reading::Told)),
                true => {
                    let rank = match untold {
                        Untold::Value => Rank::Value,
                        Untold::Error => Rank::Untold,
                        Untold::Written => Rank::Written,
                    };
                    Look::Wait { rank, on: on.to_vec(), gives: Vec::new() }
                }
            },
            Kind::Lacks { lacks, first, gives, to } => self.look_lacks(*lacks, *first, *gives, *to),
        };
        match found {
            Look::Wait { rank, on, gives } => self.wait(id, rank, &on, &gives),
            Look::Done(o) => self.done(id, o, reads),
            Look::Fail(f) => {
                self.types.unlink(m);
                self.fail(id, f);
            }
        }
    }

    /// `a` made equal to `b`, for a constraint that has `have` where `want` is wanted.
    fn equals(&mut self, a: T, b: T, have: T, want: T) -> Look {
        match self.types.unify(a, b) {
            Ok(()) => Look::Done(Outcome::Equal),
            Err(clash) => Look::Fail(Fault::Differ { have, want, clash }),
        }
    }

    fn look_put(&mut self, from: T, to: T) -> Look {
        let rank = match (self.types.is_open(from), self.types.is_open(to)) {
            _ if self.types.is_wrong(from) || self.types.is_wrong(to) => return Look::Done(Outcome::Failed),
            _ if self.types.root(from) == self.types.root(to) => return Look::Done(Outcome::Equal),
            (true, true) => Rank::Same,
            (true, false) => Rank::Wanted,
            (false, true) => Rank::Given,
            (false, false) if wraps(&self.types, from, to) => return self.wrap(from, to),
            (false, false) if self.types.alike(from, to) => return self.equals(from, to, from, to),
            (false, false) => {
                let roles = self.roles.clone();
                match roles.converts(&mut self.types, from, to)[..] {
                    [] => return Look::Fail(Fault::NoConvert { have: from, want: to }),
                    [c] => return match roles.convert(&mut self.types, c, from, to) {
                        Some(u) => Look::Done(Outcome::Convert(u)),
                        None => Look::Fail(Fault::NoConvert { have: from, want: to }),
                    },
                    _ => return Look::Wait { rank: Rank::Free, on: vec![from, to], gives: Vec::new() },
                }
            }
        };
        let mut on = Vec::new();
        on.extend([from, to].into_iter().filter(|t| self.types.is_open(*t)));
        Look::Wait { rank, on, gives: Vec::new() }
    }

    fn look_give(&mut self, id: Id, from: T, to: T, equal: bool, alone: bool) -> Look {
        let Some((_, r)) = one_param(&self.types, to) else { return self.look_put(from, to) };
        if self.types.is_wrong(from) {
            return Look::Done(Outcome::Failed);
        }
        if self.types.is_open(from) {
            let rank = if alone { Rank::Wanted } else { Rank::Constant };
            return Look::Wait { rank, on: vec![from], gives: vec![r] };
        }
        match self.types.function(from) {
            None => Look::Done(self.constant(id, from, r, equal)),
            Some(([_], _)) => self.equals(from, to, from, to),
            Some(_) => self.wrap(from, to),
        }
    }

    /// The function `from` of several parameters where `to`, of one, is taken.
    fn wrap(&mut self, from: T, to: T) -> Look {
        let (a, r) = one_param(&self.types, to).expect("one parameter");
        let [tupled, curried] = ways(&mut self.types, from);
        let may = |s: &mut Solver, t: T| s.types.trial(|types| types.unify(t, to).is_ok());
        match (may(self, tupled), may(self, curried)) {
            (true, false) => {
                let _ = self.types.unify(tupled, to);
                Look::Done(Outcome::Tupled)
            }
            (false, true) => {
                let _ = self.types.unify(curried, to);
                Look::Done(Outcome::Curried)
            }
            (false, false) => self.equals(tupled, to, from, to),
            (true, true) => {
                // The value given is a tuple of as many, its parts not all known.
                let tuple = one_param(&self.types, tupled).is_some_and(|(all, _)| self.types.alike(a, all));
                let rank = if tuple { Rank::Free } else { Rank::Untold };
                Look::Wait { rank, on: vec![a], gives: vec![r] }
            }
        }
    }

    /// The function `from` of several parameters as that of their tuple, where `to` is taken.
    pub(super) fn tupled(&mut self, from: T, to: T) -> Look {
        let [tupled, _] = ways(&mut self.types, from);
        match self.types.unify(tupled, to) {
            Ok(()) => Look::Done(Outcome::Tupled),
            Err(clash) => Look::Fail(Fault::Differ { have: from, want: to, clash }),
        }
    }

    /// A value of type `from` as the constant function whose result is `r`.
    pub(super) fn constant(&mut self, id: Id, from: T, r: T, equal: bool) -> Outcome {
        let at = self.at(id);
        let gives = if equal { self.equal(at, from, r) } else { self.put(at, from, r) };
        self.all[gives.0 as usize].by = Some(id);
        Outcome::Constant(gives)
    }

    fn look_lacks(&mut self, lacks: T, first: T, gives: T, to: T) -> Look {
        let Some((a, r)) = one_param(&self.types, to) else { return Look::Done(Outcome::Failed) };
        let reader = [Reader { takes: lacks, equal: false }];
        let s = Site { from: a, readers: &reader, gives };
        let roles = self.roles.clone();
        let step = !roles.junctions(&mut self.types, &s, false).is_empty();
        let function = self.types.trial(|types| types.unify(first, to).is_ok());
        match (step, function) {
            (false, true) => {
                let _ = self.types.unify(first, to);
                Look::Done(Outcome::Read(Reading::Function))
            }
            (true, true) if !roles.always_joins(&mut self.types, &s) => Look::Wait { rank: Rank::Untold, on: vec![a], gives: vec![r] },
            _ => Look::Done(Outcome::Read(Reading::Step)),
        }
    }

    fn look_join(&mut self, id: Id, from: T, readers: &[Reader], gives: T, fills: T, out: T) -> Look {
        if self.types.is_wrong(from) || self.types.is_wrong(gives) || readers.iter().any(|r| self.types.is_wrong(r.takes)) {
            let wrong = self.types.made(super::Head::Wrong, &[]);
            for t in [out, fills] {
                let _ = self.types.unify(t, wrong);
            }
            return Look::Done(Outcome::Failed);
        }
        let s = Site { from, readers, gives };
        let found = self.roles.clone().junctions(&mut self.types, &s, false);
        match found[..] {
            [] => Look::Fail(Fault::NoJunction { from, readers: readers.iter().map(|r| r.takes).collect() }),
            [c] => self.join_by(id, c.def, &s, fills, out),
            _ => {
                let (rank, mut on) = match self.types.is_open(from) {
                    true if readers.iter().any(|r| !self.types.is_open(r.takes)) => (Rank::Wanted, vec![from]),
                    true if readers.iter().any(|r| self.types.root(r.takes) != self.types.root(from)) => (Rank::Same, vec![from]),
                    false if readers.iter().all(|r| self.types.both_unknown(from, r.takes)) => (Rank::Same, vec![from]),
                    _ => (Rank::Free, vec![from, gives]),
                };
                if rank != Rank::Wanted {
                    on.extend(readers.iter().map(|r| r.takes));
                }
                Look::Wait { rank, on, gives: vec![out, fills] }
            }
        }
    }

    /// The junction `def` at `s`, `fills` what it hands the step, `out` what it gives.
    pub(super) fn join_by(&mut self, id: Id, def: usize, s: &Site, fills: T, out: T) -> Look {
        let at = self.at(id);
        let none = |s: &Site| Look::Fail(Fault::NoJunction { from: s.from, readers: s.readers.iter().map(|r| r.takes).collect() });
        let Some((by, takes, given)) = self.roles.clone().join(&mut self.types, def, s) else { return none(s) };
        let mut puts = Vec::new();
        for r in s.readers {
            let same = r.equal || self.types.alike(takes, r.takes) && !wraps(&self.types, takes, r.takes);
            if same && self.types.unify(takes, r.takes).is_err() {
                return none(s);
            }
            puts.push((!same).then_some(r.takes));
        }
        for (known, t) in [(takes, fills), (given, out)] {
            let m = self.types.mark();
            if self.types.unify(known, t).is_err() {
                self.types.unlink(m);
                let same = self.equal(at, known, t);
                self.all[same.0 as usize].by = Some(id);
            }
        }
        let puts: Rc<[Option<Id>]> = puts.into_iter().map(|p| p.map(|to| {
            let put = self.put(at, takes, to);
            self.all[put.0 as usize].by = Some(id);
            put
        })).collect();
        Look::Done(Outcome::Join(by, puts))
    }

    /// Lists `id` at the unknowns it waits for and gives.
    fn wait(&mut self, id: Id, rank: Rank, on: &[T], gives: &[T]) {
        let (kind, mut open) = (self.all[id.0 as usize].kind.clone(), Vec::new());
        match &kind {
            Kind::Join { from, readers, gives, fills, out } => {
                let all: Vec<T> = [*from, *gives, *fills, *out].into_iter().chain(readers.iter().map(|r| r.takes)).collect();
                self.types.unknowns(&all, &mut open);
            }
            _ if rank < Rank::Free => open.extend(on.iter().map(|t| self.types.root(*t))),
            Kind::Give { from, to, .. } | Kind::Put { from, to } => self.types.unknowns(&[*from, *to], &mut open),
            Kind::Lacks { lacks, gives, to, .. } => self.types.unknowns(&[*lacks, *gives, *to], &mut open),
            _ => open.extend(on.iter().map(|t| self.types.root(*t))),
        }
        let c = &mut self.all[id.0 as usize];
        let listed: Vec<T> = c.listed.iter().map(|t| self.types.root(*t)).collect();
        for u in open.iter().filter(|u| !listed.contains(u)) {
            self.waits.entry(*u).or_default().push(id);
        }
        c.listed = open;
        c.rank = rank;
        c.on = on.to_vec();
        c.turn += 1;
        c.blocked = false;
        self.stuck.push(Reverse((rank, c.at, id, c.turn)));
        if rank == Rank::Same {
            self.untold.push(id);
        }
        let mut given = Vec::new();
        self.types.unknowns(gives, &mut given);
        for u in given {
            let l = self.givers.entry(u).or_default();
            if !l.contains(&id) {
                l.push(id);
            }
        }
    }

    pub(super) fn done(&mut self, id: Id, o: Outcome, reads: &mut dyn Reads) {
        let read = if let Outcome::Read(how) = o { Some(how) } else { None };
        let was = (self.all[id.0 as usize].turn > 0).then(|| self.gives(id));
        self.all[id.0 as usize].outcome = Some(o);
        self.wake();
        self.gave(was.unwrap_or_default());
        if let Some(how) = read {
            reads.read(self, id, how);
        }
    }

    /// The type only `id` would tell.
    fn gives(&self, id: Id) -> Vec<T> {
        match &self.all[id.0 as usize].kind {
            Kind::Join { fills, out, .. } => vec![*out, *fills],
            Kind::Give { to, .. } | Kind::Lacks { to, .. } => one_param(&self.types, *to).map(|(_, r)| r).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn fail(&mut self, id: Id, fault: Fault) {
        let at = self.at(id);
        self.errors.push(Error { at, id, fault });
        self.all[id.0 as usize].outcome = Some(Outcome::Failed);
        let gives = self.gives(id);
        let wrong = self.types.made(super::Head::Wrong, &[]);
        for t in &gives {
            if self.types.is_open(*t) {
                let _ = self.types.unify(*t, wrong);
            }
        }
        self.wake();
    }

    /// Looks again at the constraints the unknowns bound since the last call may change.
    pub(super) fn wake(&mut self) {
        let bound = self.types.settled();
        let nobody = self.waits.is_empty() && self.givers.is_empty();
        for u in bound.iter().copied().filter(|_| !nobody) {
            let to = self.types.short(u);
            let mut waits = self.waits.remove(&u).unwrap_or_default();
            let mut givers = self.givers.remove(&u).unwrap_or_default();
            if self.types.is_open(to) {
                // Only a constraint on both has a new answer, so one on the shorter list.
                let l = self.waits.entry(to).or_default();
                if l.len() < waits.len() {
                    std::mem::swap(l, &mut waits);
                }
                l.extend_from_slice(&waits);
                let g = self.givers.entry(to).or_default();
                if g.len() < givers.len() {
                    std::mem::swap(g, &mut givers);
                }
                g.append(&mut givers);
            }
            waits.into_iter().chain(givers).for_each(|id| self.look_at(id));
        }
        self.types.kept(bound);
    }

    /// Lets those that waited only for a constraint now decided, which gave `ts`, take their turn.
    fn gave(&mut self, ts: Vec<T>) {
        if ts.is_empty() {
            return;
        }
        let mut open = Vec::new();
        self.types.unknowns(&ts, &mut open);
        for u in open {
            if self.given(u, None) {
                continue;
            }
            let Some(waits) = self.waits.get_mut(&u) else { continue };
            waits.retain(|id| self.all[id.0 as usize].outcome.is_none());
            for id in waits {
                let c = &mut self.all[id.0 as usize];
                if std::mem::take(&mut c.blocked) {
                    self.stuck.push(Reverse((c.rank, c.at, *id, c.turn)));
                }
            }
        }
    }

    /// Whether a constraint not decided yet, other than `but`, gives the unknown `u`.
    pub(super) fn given(&mut self, u: T, but: Option<Id>) -> bool {
        let Some(l) = self.givers.get_mut(&u) else { return false };
        let all = &self.all;
        while l.last().is_some_and(|g| all[g.0 as usize].outcome.is_some()) {
            l.pop();
        }
        l.iter().rev().any(|g| Some(*g) != but && all[g.0 as usize].outcome.is_none())
    }
}
