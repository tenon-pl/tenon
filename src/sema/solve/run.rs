//! What a `Solver` does with its constraints: equalities first, then every constraint whose answer
//! no type still unknown can change, each of which may make others such; when none is left, those
//! that are stuck (`stuck.rs`), and again.

use super::roles::{Candidate, Site, one_param, ways, wraps};
use super::search::goes;
use super::stuck::Rank;
use super::{Choice, Error, Fault, Field, Id, Kind, Outcome, Owner, Pick, Reader, Reading, Reads, Solver, T, Untold, Why};
use crate::types::Ty;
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
            super::LOOKED.with(|n| n.set(n.get() + 1));
        }
        let kind = self.all[id.0 as usize].kind.clone();
        match &kind {
            Kind::Put { from, to } | Kind::Give { from, to, .. } => self.types.note_closed([*from, *to]),
            Kind::Join { from, readers, gives, .. } => self.types.note_closed([*from, *gives].into_iter().chain(readers.iter().map(|r| r.takes))),
            Kind::Lacks { lacks, first, gives, to } => self.types.note_closed([*lacks, *first, *gives, *to]),
            Kind::Equal { .. } | Kind::Read { .. } | Kind::Field(_) | Kind::Pick(_) => {}
        }
        let m = self.types.mark();
        let found = match &kind {
            Kind::Equal { have, want } => self.equals(*have, *want, *have, *want),
            Kind::Put { from, to } => self.look_put(*from, *to),
            Kind::Give { from, to, equal, alone } => self.look_give(id, *from, *to, *equal, *alone),
            Kind::Join { from, readers, gives, fills, out } => self.look_join(id, *from, readers, *gives, *fills, *out),
            Kind::Read { on, untold } => match on.iter().all(|t| self.types.untold(*t)) {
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
            Kind::Field(f) => self.look_field(id, f),
            Kind::Pick(p) => self.look_pick(id, p),
        };
        match found {
            Look::Wait { rank, on, gives } => {
                self.wait(id, rank, &on, &gives);
                // A place may be left fewer types.
                if self.types.any_among() {
                    self.wake();
                }
            }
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
            (true, _) | (_, true) if self.types.any_among() && let Some(l) = self.put_among(from, to) => return l,
            // A place that needs a trait takes no function, so it tells first, as one of a known type.
            (true, true) if self.no_function(from) || self.no_function(to) => Rank::Wanted,
            (true, true) => Rank::Same,
            (true, false) => Rank::Wanted,
            (false, true) => Rank::Given,
            (false, false) if wraps(&self.types, from, to) => return self.wrap(from, to),
            (false, false) if self.types.alike(from, to) => return self.equals(from, to, from, to),
            (false, false) => return self.convert(from, to),
        };
        let mut on = Vec::new();
        on.extend([from, to].into_iter().filter(|t| self.types.is_open(*t)));
        Look::Wait { rank, on, gives: self.told(&[to]) }
    }

    /// The `@convert` that makes `from` a `to`, types of different outermost constructors.
    #[inline]
    fn convert(&mut self, from: T, to: T) -> Look {
        let roles = self.roles.clone();
        match roles.converts(&mut self.types, from, to)[..] {
            [] => Look::Fail(Fault::NoConvert { have: from, want: to }),
            [c] => match roles.convert(&mut self.types, c, from, to) {
                Some(u) => Look::Done(Outcome::Convert(u)),
                None => Look::Fail(Fault::NoConvert { have: from, want: to }),
            },
            _ => Look::Wait { rank: Rank::Free, on: vec![from, to], gives: Vec::new() },
        }
    }

    /// `look_put` where the types that one unknown may be decide it.
    #[cold]
    fn put_among(&mut self, from: T, to: T) -> Option<Look> {
        if self.types.barred(from, to) {
            return Some(self.convert(from, to));
        }
        if self.types.is_open(from) {
            return None;
        }
        let one = self.roles.clone().narrow_to(&mut self.types, from, to)?;
        let one = self.types.one_of(&one);
        let _ = self.types.unify(to, one);
        Some(self.look_put(from, to))
    }

    /// Those of `ts`, the types of places, that a `Field` waits for, which what goes there tells.
    #[inline]
    fn told(&self, ts: &[T]) -> Vec<T> {
        if self.types.any_among() { self.told_among(ts) } else { Vec::new() }
    }

    #[cold]
    fn told_among(&self, ts: &[T]) -> Vec<T> {
        ts.iter().copied().filter(|t| self.types.among(*t).is_some()).collect()
    }

    /// The type `of`, one of `owners`, has fields of the types `types`.
    #[cold]
    fn look_field(&mut self, id: Id, f: &Field) -> Look {
        let Field { of, owners, types, by_uses } = f;
        let (of, by_uses) = (*of, by_uses.get());
        // Nothing below makes the way to these shorter.
        types.iter().for_each(|t| _ = self.types.short(*t));
        if by_uses && self.types.is_open(of) {
            let may = |s: &mut Solver, o: &Owner| {
                s.types.trial(|t| {
                    let all = t.fresh(&Ty::Tuple([&o.ty].into_iter().chain(&o.fields).cloned().collect()));
                    let parts = t.parts(all).to_vec();
                    [of].iter().chain(types).zip(parts).all(|(a, b)| t.unify(*a, b).is_ok())
                })
            };
            let left: Vec<&Owner> = owners.iter().filter(|o| may(self, o)).collect();
            match left[..] {
                [] => return Look::Fail(Fault::UntoldField { of, none: true }),
                [o] => {
                    let t = self.types.fresh(&o.ty);
                    let _ = self.types.unify(of, t);
                }
                _ => {}
            }
        }
        if self.types.is_open(of) {
            let (rank, gives) = if by_uses { (Rank::Which, Vec::new()) } else { (Rank::Field, types.to_vec()) };
            return Look::Wait { rank, on: vec![of], gives };
        }
        let Some(o) = self.types.like(of, owners.types()).map(|k| &owners[k]).filter(|_| !self.types.is_wrong(of)) else {
            let wrong = self.types.made(super::Head::Wrong, &[]);
            types.iter().for_each(|t| _ = self.types.unify(*t, wrong));
            return Look::Done(Outcome::Failed);
        };
        let whole = self.types.parts(of).to_vec();
        let (args, at) = (owner_args(&o.ty), self.at(id));
        for (f, t) in o.fields.iter().zip(types) {
            let f = self.types.of(f, &mut |types, k| match args.iter().position(|a| *a == Ty::Var(k)) {
                Some(n) => whole[n],
                None => types.unknown(),
            });
            let m = self.types.mark();
            if self.types.unify(f, *t).is_err() {
                self.types.unlink(m);
                let same = self.equal(at, f, *t);
                self.all[same.0 as usize].by = Some(id);
            }
        }
        Look::Done(Outcome::Read(Reading::Told))
    }

    /// Which function of `p` its use is: the one left that fits with no `@convert` and no `@junction`, else
    /// the one left that fits with them; those that fit neither way are out for good. One does not fit where
    /// an implementation it needs cannot be there.
    #[cold]
    fn look_pick(&mut self, id: Id, p: &Pick) -> Look {
        let mut out = p.out.borrow().clone();
        let (mut plain, mut joined) = (Vec::new(), Vec::new());
        for k in (0..p.all.len()).filter(|k| out[*k].is_none()).collect::<Vec<_>>() {
            let c = &p.all[k];
            match self.fits(p, c, false, false).and_then(|()| self.needs_met(p, c, false)) {
                Ok(()) => plain.push(k),
                Err(_) => match self.fits(p, c, true, false).and_then(|()| self.needs_met(p, c, true)) {
                    Ok(()) => joined.push(k),
                    Err(why) => out[k] = Some(why),
                },
            }
        }
        *p.out.borrow_mut() = out;
        let had = p.plain.replace(if let [k] = plain[..] { Some(k) } else { None });
        if had.is_some() && plain.is_empty() {
            let used = self.types.root(p.used);
            if let Some(l) = self.givers.get_mut(&used) {
                l.retain(|g| *g != id);
            }
            self.gave(vec![used]);
        }
        match (&plain[..], &joined[..]) {
            ([k], []) | ([], [k]) => Look::Done(Outcome::Picked(*k)),
            // A type still unknown may leave it fit only as the others do.
            ([k], _) if self.fits(p, &p.all[*k], false, true).is_ok() => Look::Done(Outcome::Picked(*k)),
            ([], []) => Look::Fail(Fault::NoneFits),
            _ => {
                let mut on = Vec::new();
                self.types.unknowns(&pick_types(p), &mut on);
                // Where one is left whose result is to go to its place, through a `@convert` too, the place does
                // not tell that result.
                let used = p.plain.get().map(|_| p.used);
                Look::Wait { rank: Rank::Pick, on, gives: p.gives.iter().copied().chain(used).collect() }
            }
        }
    }

    /// Whether the function `c` of `p` fits its use with the types known, through `@convert`s and a
    /// `@junction` where `joined`, whatever the unknowns are but what the use is where `always`; else what does
    /// not fit.
    fn fits(&mut self, p: &Pick, c: &Choice, joined: bool, always: bool) -> Result<(), Why> {
        let roles = self.roles.clone();
        let value = self.no_function(p.used);
        let found = self.types.trial(|t| {
            if always {
                t.hold();
            }
            let all = t.fresh(&c.types);
            let parts = t.parts(all).to_vec();
            let (params, result) = parts.split_at(parts.len() - 1 - c.needs.len());
            let result = result[0];
            let goes = |t: &mut super::Types, from: T, to: T, plain: bool| goes(t, &roles, from, to, joined, plain);
            for (k, a) in p.args.iter().enumerate() {
                if c.many.is_some_and(|m| k >= m) {
                    continue;
                }
                if let Some(a) = a
                    && !goes(t, *a, params[k], c.plain[k])
                {
                    return Err(Why::Arg(k));
                }
                if let Some(Some(g)) = p.gives_alike.get(k) {
                    let fits = match t.function(params[k]).map(|(_, r)| r) {
                        Some(r) => goes(t, *g, params[k], false) || goes(t, *g, r, c.gives_plain(k)),
                        None => goes(t, *g, params[k], c.plain[k]),
                    };
                    if !fits {
                        return Err(Why::Arg(k));
                    }
                }
            }
            let first = params.len().saturating_sub(c.left);
            let lacked = &params[first..];
            let whole = match (c.left, p.before) {
                (0, _) => result,
                (_, Some(before)) => {
                    let takes = match lacked {
                        [one] => *one,
                        all => t.tuple(all),
                    };
                    let equal = c.left == 1 && c.plain[first];
                    let fits = match t.trial(|t| t.unify(before, takes).is_ok()) {
                        _ if c.nothing => goes(t, before, takes, equal),
                        true => t.unify(before, takes).is_ok(),
                        false if !joined => false,
                        false => !roles.junctions(t, &Site { from: before, readers: &[Reader { takes, equal }], gives: result }, false).is_empty(),
                    };
                    if !fits {
                        let several = c.left > 1 && c.many.is_none() && !p.args.is_empty();
                        return match p.curried.filter(|_| several) {
                            Some(to) => {
                                let rest = t.func(&lacked[1..], result);
                                let first = t.func(&lacked[..1], rest);
                                t.unify(first, to).map_err(|_| Why::Before)
                            }
                            None => Err(Why::Before),
                        };
                    }
                    if joined {
                        return Ok(());
                    }
                    result
                }
                (_, None) => lacking(t, lacked, result, p.used),
            };
            let called = c.left == 0 || p.before.is_some();
            if c.nothing && called || always && t.is_open(p.used) {
                return Ok(());
            }
            if value && t.function(whole).is_some() || t.unify(whole, p.used).is_err() {
                return Err(Why::Used);
            }
            Ok(())
        });
        // That took the first way for each value of unknown type.
        match found {
            Err(_) if !always && self.waits_open(p) && self.may_fit(p, c, joined) => Ok(()),
            found => found,
        }
    }

    /// Whether `p` is chosen by a value of unknown type.
    fn waits_open(&self, p: &Pick) -> bool {
        p.args.iter().chain(&p.gives_alike).flatten().chain(&p.before).any(|t| self.types.is_open(*t))
    }

    fn look_give(&mut self, id: Id, from: T, to: T, equal: bool, alone: bool) -> Look {
        let Some((_, r)) = one_param(&self.types, to) else { return self.look_put(from, to) };
        if self.types.is_wrong(from) {
            return Look::Done(Outcome::Failed);
        }
        if self.types.untold(from) {
            let rank = match alone {
                _ if self.types.any_among() && let Some(rank) = self.rank_held(from) => rank,
                true => Rank::Function,
                false => Rank::Constant,
            };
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
        if readers.is_empty() {
            return match self.types.unify(fills, from).and_then(|()| self.types.unify(out, gives)) {
                Ok(()) => Look::Done(Outcome::Equal),
                Err(clash) => Look::Fail(Fault::Differ { have: from, want: fills, clash }),
            };
        }
        let s = Site { from, readers, gives };
        let found = self.roles.clone().junctions(&mut self.types, &s, false);
        if self.types.any_among() && !self.types.is_open(from) {
            self.narrow(id, &found, &s);
        }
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
                let mut gives = vec![out, fills];
                self.told_readers(readers, &mut gives);
                Look::Wait { rank, on, gives }
            }
        }
    }

    /// Adds to `gives` what `told` finds of what the `readers` take.
    #[inline(always)]
    fn told_readers(&self, readers: &[Reader], gives: &mut Vec<T>) {
        if self.types.any_among() {
            gives.append(&mut self.told_among(&readers.iter().map(|r| r.takes).collect::<Vec<_>>()));
        }
    }

    /// Leaves what the readers of `s`, which `id` asks for, take only the types that the junctions `found` hand
    /// on.
    #[cold]
    fn narrow(&mut self, id: Id, found: &[Candidate], s: &Site) {
        for r in s.readers {
            if let Some(left) = self.roles.clone().narrow(&mut self.types, found, s, r) {
                let to = self.types.one_of(&left);
                let _ = self.types.unify(r.takes, to);
                // Not listed at what it waits for yet.
                self.look_again([id]);
            }
        }
        self.wake();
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
            Kind::Field(f) => {
                open.push(self.types.root(f.of));
                if f.by_uses.get() {
                    self.types.unknowns(&f.types, &mut open);
                }
            }
            Kind::Pick(p) => self.types.unknowns(&pick_types(p), &mut open),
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
        let read = match o {
            Outcome::Read(how) => Some(how),
            Outcome::Picked(_) => Some(Reading::Told),
            _ => None,
        };
        let was = (self.all[id.0 as usize].turn > 0 && !self.blocked.is_empty()).then(|| self.gives(id));
        self.all[id.0 as usize].outcome = Some(o);
        self.wake();
        if let Some(was) = was {
            self.gave(was);
        }
        if let Some(how) = read {
            reads.read(self, id, how);
        }
    }

    /// The type only `id` would tell.
    fn gives(&self, id: Id) -> Vec<T> {
        match &self.all[id.0 as usize].kind {
            Kind::Join { fills, out, readers, .. } => {
                let mut all = vec![*out, *fills];
                self.told_readers(readers, &mut all);
                all
            }
            Kind::Give { to, .. } | Kind::Lacks { to, .. } if self.types.among(*to).is_none() => one_param(&self.types, *to).map(|(_, r)| r).into_iter().collect(),
            Kind::Put { to, .. } | Kind::Give { to, .. } => self.told(&[*to]),
            Kind::Field(f) => f.types.clone(),
            Kind::Pick(p) => p.gives.iter().copied().chain(p.plain.get().map(|_| p.used)).collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn fail(&mut self, id: Id, fault: Fault) {
        let at = self.at(id);
        let untold = if let Fault::UntoldField { of, .. } = fault { Some(of) } else { None };
        self.errors.push(Error { at, id, fault });
        self.all[id.0 as usize].outcome = Some(Outcome::Failed);
        let gives = self.gives(id);
        let wrong = self.types.made(super::Head::Wrong, &[]);
        for t in &gives {
            if self.types.untold(*t) {
                let _ = self.types.unify(*t, wrong);
            }
        }
        if let Some(of) = untold {
            let _ = self.types.unify(of, wrong);
        }
        self.wake();
    }

    /// Looks again at the constraints the unknowns bound since the last call may change.
    pub(super) fn wake(&mut self) {
        let bound = self.types.settled();
        for u in &bound {
            if self.traited.remove(u).is_some() {
                self.traited.insert(self.types.root(*u), ());
            }
        }
        let nobody = self.waits.is_empty() && self.givers.is_empty();
        for u in bound.iter().copied().filter(|_| !nobody) {
            let to = self.types.short(u);
            let mut waits = self.waits.remove(&u).unwrap_or_default();
            let mut givers = self.givers.remove(&u).unwrap_or_default();
            if self.types.is_open(to) {
                if self.types.any_among() {
                    self.wake_among(u, to, waits.iter().chain(&givers));
                }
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

    /// The unknown `u` was made equal to the unknown `to`: the constraints `ids` at `u` have a new answer
    /// where `u` may be fewer types there, and those at each where a field is to be told by the uses of the
    /// other, as `rank_held` has.
    #[cold]
    fn wake_among<'i>(&mut self, u: T, to: T, ids: impl Iterator<Item = &'i Id>) {
        let by_uses = |s: &Solver, t: T| s.of_fields.get(&t).is_some_and(|of| !of.by_uses.is_empty());
        if by_uses(self, u) {
            let waits = self.waits.get(&to).cloned().unwrap_or_default();
            self.look_again(waits);
        }
        if self.types.fewer(u, to) || by_uses(self, to) {
            self.look_again(ids.copied());
        }
        if let Some(mut of) = self.of_fields.remove(&u) {
            let had = self.of_fields.entry(to).or_default();
            for (had, all) in [(&mut had.held_up, &mut of.held_up), (&mut had.by_uses, &mut of.by_uses)] {
                if had.len() < all.len() {
                    std::mem::swap(had, all);
                }
                had.append(all);
            }
        }
    }

    /// How `t` goes where a function is taken, where it is what a field holds that the uses are to tell: as it
    /// is where all the types that may have the field hold a function there, as the constant one where none
    /// does, and where some do nothing tells.
    #[cold]
    fn rank_held(&self, t: T) -> Option<Rank> {
        let r = self.types.root(t);
        let open = self.of_fields.get(&r)?.by_uses.iter().filter(|id| self.all[id.0 as usize].outcome.is_none());
        let (mut functions, mut values) = (false, false);
        for id in open {
            let Kind::Field(f) = &self.all[id.0 as usize].kind else { unreachable!("a field") };
            for o in f.owners.iter().filter(|o| !self.types.unlike(f.of, &o.ty)) {
                for (t, _) in o.fields.iter().zip(&f.types).filter(|(_, u)| self.types.root(**u) == r) {
                    functions |= matches!(t, Ty::Fn(..) | Ty::Var(_));
                    values |= !matches!(t, Ty::Fn(..));
                }
            }
        }
        match (functions, values) {
            (true, true) => Some(Rank::Untold),
            (true, false) => Some(Rank::Function),
            (false, true) => Some(Rank::Constant),
            (false, false) => None,
        }
    }

    /// The types of the stuck `Field`s `ids` are told by the uses of their fields, which wait for them no more.
    #[cold]
    pub(super) fn tell_by_uses(&mut self, ids: Vec<Id>) {
        let mut given = Vec::new();
        for id in &ids {
            let Kind::Field(f) = self.all[id.0 as usize].kind.clone() else { unreachable!("a field") };
            f.by_uses.set(true);
            let mut open = Vec::new();
            self.types.unknowns(&f.types, &mut open);
            for u in &open {
                self.givers.entry(*u).or_default().retain(|g| g != id);
                self.of_fields.entry(*u).or_default().by_uses.push(*id);
                // How it goes where a function is taken may be another now.
                let waits = self.waits.get(u).cloned().unwrap_or_default();
                self.look_again(waits);
            }
            given.append(&mut open);
            self.look_again([*id]);
        }
        self.gave(given);
    }

    /// Lets those that waited only for a constraint now decided, which gave `ts`, take their turn.
    #[inline]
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
            let mut held;
            let waits = if self.types.among(u).is_some() {
                held = self.of_fields.get_mut(&u).map(|of| std::mem::take(&mut of.held_up)).unwrap_or_default();
                &mut held
            } else if let Some(waits) = self.waits.get_mut(&u) { waits } else { continue };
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

/// The function of the parameters `lacked` that gives `result`, as it goes to `used`: of the tuple of them
/// where that of each does not.
pub(super) fn lacking(t: &mut super::Types, lacked: &[T], result: T, used: T) -> T {
    let f = t.func(lacked, result);
    let tupled = t.tuple(lacked);
    let tupled = t.func(&[tupled], result);
    match lacked.len() > 1 && t.trial(|t| t.unify(f, used).is_err()) {
        true => tupled,
        false => f,
    }
}

/// The types a `Pick` is chosen by.
fn pick_types(p: &Pick) -> Vec<T> {
    p.args.iter().chain(&p.gives_alike).flatten().copied().chain(p.before).chain([p.used]).collect()
}

/// The arguments of the type `t` of a `Owner`.
fn owner_args(t: &Ty) -> Vec<Ty> {
    match t {
        Ty::Sum(s) | Ty::Rec(s) => s.args.to_vec(),
        Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.to_vec(),
        _ => Vec::new(),
    }
}
