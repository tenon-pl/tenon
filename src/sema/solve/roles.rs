//! Which `@junction` hands a value to a step and which `@convert` makes it another type, where
//! the types may still be unknown in part.
//!
//! A definition is a candidate while it matches for some types put for the unknowns. One is out
//! where, whenever it matches, another matches too and goes before it: a junction that needs no
//! `@convert` before one that does, then the more specific, then, of those none is more specific than, the
//! nearer (`Near`). More known types only take candidates away, so a single one left is the answer, or the
//! types written are an error.

use super::types::{Among, T, Types, key};
use crate::hash::FastMap;
use crate::sema::defs::{Def, Role};
use crate::sema::roles::{Counted, Near, instance_of};
use crate::types::{Ty, Tys};
use std::cell::RefCell;
use std::rc::Rc;

/// The types of a `@junction` or `@convert` definition, its type variables numbered from 0.
#[derive(Clone)]
pub(crate) struct Pattern {
    /// The value that flows; the type converted from.
    pub(crate) from: Ty,
    /// The step, a function of one parameter; the type converted to.
    pub(crate) to: Ty,
    /// What a junction gives; as `to` for a `@convert`.
    pub(crate) gives: Ty,
    pub(crate) near: Near,
}

/// The definitions of one role in view, with which goes before which.
#[derive(Default)]
struct Set {
    all: Vec<Pattern>,
    /// Those that are chosen from: not one with a nearer one of the same types.
    seen: Vec<usize>,
    /// It is more specific.
    above: Vec<Vec<bool>>,
    /// Neither is more specific and it is nearer, so that it goes before the other where none is above it.
    nearer: Vec<Vec<bool>>,
}

impl Set {
    fn new(all: Vec<Pattern>) -> Set {
        let pair = |p: &Pattern| Ty::Tuple(Tys::from([p.from.clone(), p.to.clone()]));
        let pairs: Vec<Ty> = all.iter().map(pair).collect();
        let n = pairs.len();
        let of: Vec<Vec<bool>> = (0..n).map(|i| (0..n).map(|j| instance_of(&pairs[i], &pairs[j])).collect()).collect();
        let near = |i: usize, j: usize| all[i].near < all[j].near;
        let seen = (0..n).filter(|j| !(0..n).any(|i| of[i][*j] && of[*j][i] && near(i, *j))).collect();
        let above = (0..n).map(|i| (0..n).map(|j| of[i][j] && !of[j][i]).collect()).collect();
        let nearer = (0..n).map(|i| (0..n).map(|j| !of[i][j] && !of[j][i] && near(i, j)).collect()).collect();
        Set { seen, above, nearer, all }
    }

    /// The one of `found`, which all fit a site, that goes before the others.
    fn first(&self, found: &[usize]) -> Option<usize> {
        let top = |i: &&usize| !found.iter().any(|j| self.above[*j][**i]);
        let near = found.iter().filter(top).map(|i| self.all[*i].near).min()?;
        let mut all = found.iter().filter(top).filter(|i| self.all[**i].near == near);
        all.next().copied().filter(|_| all.next().is_none())
    }
}

type Found = FastMap<Box<[u32]>, Rc<[Candidate]>>;

/// The definitions the constraints of one module choose from, each by its place in the list they
/// were given in.
#[derive(Default)]
pub(crate) struct Roles {
    junctions: Set,
    converts: Set,
    /// The candidates found, by the shape of the types asked for (`Types::shape`), which alone
    /// decides them.
    found: RefCell<Found>,
}

/// A definition of `Roles` at one place: its place in its list and what its type variables are.
#[derive(Clone, Debug)]
pub(crate) struct Use {
    pub(crate) def: usize,
    pub(crate) vars: Vec<T>,
}

/// What reads the value a junction hands on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reader {
    pub(crate) takes: T,
    /// Its parameter is declared a type variable, which takes the value as it is.
    pub(crate) equal: bool,
}

/// What a value goes through to a place.
enum Way {
    Equal,
    /// A function of several parameters as the function of their tuple or of the first one.
    Wrapped,
    Convert(usize),
    /// Several of them still may be.
    Open,
}

/// A junction that may be the one, and whether one that needs no `@convert`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Candidate {
    pub(super) def: usize,
    pub(super) plain: bool,
}

/// A value of type `from` read by the `readers` of a step that gives `gives`.
#[derive(Clone, Copy)]
pub(super) struct Site<'a> {
    pub(super) from: T,
    pub(super) readers: &'a [Reader],
    pub(super) gives: T,
}

/// A pattern with types for its variables: from, to, gives.
struct Open {
    from: T,
    to: T,
    gives: T,
    vars: Vec<T>,
}

impl Pattern {
    /// Whether, by the outermost constructors known, it matches no step from `from` that gives
    /// `gives`.
    fn out_of_step(&self, types: &Types, from: T, gives: T) -> bool {
        types.unlike(from, &self.from) || self.to.one_param().is_some_and(|(_, r)| types.unlike(gives, r))
    }

    /// Whether it makes no `from` a `to`.
    fn out_of_convert(&self, types: &Types, from: T, to: T) -> bool {
        types.unlike(from, &self.from) || types.unlike(to, &self.to)
    }

    /// The role of `d`, where it has one, and its types.
    fn of(d: &Def, near: Near) -> Option<(Role, Pattern)> {
        let r = d.role.as_ref()?;
        let (from, to) = r.pattern();
        // One whose definition is an error may take no step.
        if r.role == Role::Junction && to.one_param().is_none() {
            return None;
        }
        Some((r.role, Pattern { from, to, gives: r.sig.result.clone(), near }))
    }

    fn open(&self, types: &mut Types) -> Open {
        let mut vars: Vec<T> = Vec::new();
        let mut read = |types: &mut Types, t: &Ty| {
            types.of(t, &mut |types, k| {
                while vars.len() <= k as usize {
                    vars.push(types.unknown());
                }
                vars[k as usize]
            })
        };
        let (from, to, gives) = (read(types, &self.from), read(types, &self.to), read(types, &self.gives));
        Open { from, to, gives, vars }
    }
}

/// The parameter and the result of the step `t` of a junction.
fn step(types: &Types, t: T) -> (T, T) {
    match types.function(t) {
        Some(([takes], gives)) => (*takes, gives),
        _ => unreachable!("the step of a junction has one parameter"),
    }
}

impl Roles {
    /// The definitions `defs`, and the places in it of the junctions and of the converts.
    pub(crate) fn of(defs: &[Counted]) -> (Roles, Vec<usize>, Vec<usize>) {
        let (mut junctions, mut converts) = ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()));
        for (i, (role, p)) in defs.iter().enumerate().filter_map(|(i, d)| Some((i, Pattern::of(d, d.near)?))) {
            let to = if role == Role::Junction { &mut junctions } else { &mut converts };
            to.0.push(p);
            to.1.push(i);
        }
        (Roles::new(junctions.0, converts.0), junctions.1, converts.1)
    }

    pub(crate) fn new(junctions: Vec<Pattern>, converts: Vec<Pattern>) -> Roles {
        Roles { junctions: Set::new(junctions), converts: Set::new(converts), found: RefCell::default() }
    }

    /// Whether the junction `def` matches `s` whatever the unknowns of `s` are, with no
    /// `@convert` where `plain`.
    fn always(&self, types: &mut Types, def: usize, s: &Site, plain: bool) -> bool {
        if self.junctions.all[def].out_of_step(types, s.from, s.gives) {
            return false;
        }
        types.trial(|types| {
            types.hold();
            let o = self.junctions.all[def].open(types);
            let (takes, gives) = step(types, o.to);
            let fits = |types: &mut Types, r: &Reader| {
                types.trial(|types| types.unify(takes, r.takes).is_ok()) || !r.equal && self.always_converts(types, takes, r.takes)
            };
            let reads = |types: &mut Types, r: &Reader| match plain {
                true => types.unify(takes, r.takes).is_ok(),
                false => fits(types, r),
            };
            types.unify(o.from, s.from).is_ok() && types.unify(gives, s.gives).is_ok() && s.readers.iter().all(|r| reads(types, r))
        })
    }

    /// Whether a `@convert` makes `from` a `to` whatever their unknowns are.
    fn always_converts(&self, types: &mut Types, from: T, to: T) -> bool {
        self.apart(types, from, to) && (0..self.converts.all.len()).any(|c| self.always_by(types, c, from, to))
    }

    fn always_by(&self, types: &mut Types, c: usize, from: T, to: T) -> bool {
        if self.converts.all[c].out_of_convert(types, from, to) {
            return false;
        }
        types.trial(|types| {
            types.hold();
            let o = self.converts.all[c].open(types);
            types.unify(o.from, from).is_ok() && types.unify(o.to, to).is_ok()
        })
    }

    /// Whether `from` and `to` are known to be of different outermost constructors.
    fn apart(&self, types: &Types, from: T, to: T) -> bool {
        !types.is_open(from) && !types.is_open(to) && !types.alike(from, to) || types.barred(from, to)
    }

    /// The `@convert`s one of which makes `from` a `to`, types known to be apart.
    pub(super) fn converts(&self, types: &mut Types, from: T, to: T) -> Vec<usize> {
        let all = self.converts.seen.iter().copied();
        let may = |types: &mut Types, c: usize| {
            types.trial(|types| {
                let o = self.converts.all[c].open(types);
                let fits = types.unify(o.from, from).is_ok() && types.unify(o.to, to).is_ok();
                fits && !all.clone().any(|d| {
                    (self.converts.above[d][c] || self.converts.nearer[d][c] && !all.clone().any(|e| self.converts.above[e][d] && self.may_convert(types, e, from, to)))
                        && self.always_by(types, d, from, to)
                })
            })
        };
        all.clone().filter(|c| !self.converts.all[*c].out_of_convert(types, from, to) && may(types, *c)).collect()
    }

    fn may_convert(&self, types: &mut Types, c: usize, from: T, to: T) -> bool {
        !self.converts.all[c].out_of_convert(types, from, to) && types.trial(|types| self.convert(types, c, from, to).is_some())
    }

    /// The one of the `@convert`s `found` that goes before the others.
    pub(super) fn first_convert(&self, found: &[usize]) -> Option<usize> {
        self.converts.first(found)
    }

    /// The one of the junctions `found` for one site that goes before the others.
    pub(super) fn first_junction(&self, found: &[Candidate]) -> Option<usize> {
        let plain = found.iter().any(|c| c.plain);
        let all: Vec<usize> = found.iter().filter(|c| c.plain == plain).map(|c| c.def).collect();
        self.junctions.first(&all)
    }

    /// How many `@convert`s there are, `convert` taking each by its place.
    pub(super) fn all_converts(&self) -> usize {
        self.converts.all.len()
    }

    /// Makes the types of the `@convert` `c` those of `from` and `to`.
    pub(super) fn convert(&self, types: &mut Types, c: usize, from: T, to: T) -> Option<Use> {
        let o = self.converts.all[c].open(types);
        (types.unify(o.from, from).is_ok() && types.unify(o.to, to).is_ok()).then_some(Use { def: c, vars: o.vars })
    }

    /// How a value of type `from` gets to the reader `r`; none where nothing hands it over.
    fn way(&self, types: &mut Types, from: T, r: &Reader) -> Option<Way> {
        if !r.equal && wraps(types, from, r.takes) {
            return Some(Way::Wrapped);
        }
        if r.equal || types.alike(from, r.takes) {
            return Some(Way::Equal);
        }
        if (types.is_open(from) || types.is_open(r.takes)) && !types.barred(from, r.takes) {
            return Some(Way::Open);
        }
        match self.converts(types, from, r.takes)[..] {
            [] => None,
            [c] => Some(Way::Convert(c)),
            _ => Some(Way::Open),
        }
    }

    /// The candidates for `s`; `plain` only those that need no `@convert`.
    pub(super) fn junctions(&self, types: &mut Types, s: &Site, plain: bool) -> Rc<[Candidate]> {
        let equal = s.readers.iter().fold(u32::from(plain) + 2, |n, r| n << 1 | u32::from(r.equal));
        let all = [s.from, s.gives].into_iter().chain(s.readers.iter().map(|r| r.takes));
        let Some(key) = types.shape(equal, all).filter(|_| s.readers.len() < 16) else { return self.junctions_of(types, s, plain).into() };
        let kept = self.found.borrow().get(key).cloned();
        if let Some(found) = kept {
            debug_assert_eq!(found[..], self.junctions_of(types, s, plain)[..]);
            return found;
        }
        let (key, found): (Box<[u32]>, Rc<[Candidate]>) = (key.into(), self.junctions_of(types, s, plain).into());
        self.found.borrow_mut().insert(key, found.clone());
        found
    }

    fn junctions_of(&self, types: &mut Types, s: &Site, plain: bool) -> Vec<Candidate> {
        let mut out = Vec::new();
        for &def in &self.junctions.seen {
            if self.junctions.all[def].out_of_step(types, s.from, s.gives) {
                continue;
            }
            types.trial(|types| {
                let o = self.junctions.all[def].open(types);
                let (takes, gives) = step(types, o.to);
                if types.unify(o.from, s.from).is_err() || types.unify(gives, s.gives).is_err() {
                    return;
                }
                let found = types.trial(|types| {
                    s.readers.iter().all(|r| types.unify(takes, r.takes).is_ok()) && !self.beaten(types, def, s, true)
                });
                if found {
                    out.push(Candidate { def, plain: true });
                } else if !plain && self.by_converts(types, takes, s) && !self.beaten(types, def, s, false) {
                    out.push(Candidate { def, plain: false });
                }
            });
        }
        out
    }

    /// Whether a value of type `takes` gets to every reader of `s`, one of them through a
    /// `@convert`; what that tells of the types is kept.
    fn by_converts(&self, types: &mut Types, takes: T, s: &Site) -> bool {
        let mut converts = false;
        s.readers.iter().all(|r| match self.way(types, takes, r) {
            None => false,
            Some(Way::Equal) => types.unify(takes, r.takes).is_ok(),
            Some(Way::Wrapped) => {
                converts = true;
                true
            }
            Some(Way::Convert(c)) => {
                converts = true;
                self.convert(types, c, takes, r.takes).is_some()
            }
            Some(Way::Open) => {
                converts = true;
                true
            }
        }) && converts
    }

    /// Whether another junction goes before `def` whatever the unknowns of `s` are.
    fn beaten(&self, types: &mut Types, def: usize, s: &Site, plain: bool) -> bool {
        let all = || self.junctions.seen.iter().copied();
        let above = |j: usize| self.junctions.above[j][def];
        all().any(|j| (above(j) || !plain) && self.always(types, j, s, true))
            || !plain && all().any(|j| above(j) && self.always(types, j, s, false))
            || all().any(|j| self.junctions.nearer[j][def] && self.always(types, j, s, plain) && !all().any(|k| self.junctions.above[k][j] && self.may(types, k, s, plain)))
    }

    /// Whether the junction `def` matches `s` for some types put for the unknowns of `s`, with no `@convert`
    /// where `plain`.
    fn may(&self, types: &mut Types, def: usize, s: &Site, plain: bool) -> bool {
        !self.junctions.all[def].out_of_step(types, s.from, s.gives)
            && types.trial(|types| {
                let o = self.junctions.all[def].open(types);
                let (takes, gives) = step(types, o.to);
                types.unify(o.from, s.from).is_ok()
                    && types.unify(gives, s.gives).is_ok()
                    && (types.trial(|types| s.readers.iter().all(|r| types.unify(takes, r.takes).is_ok())) || !plain && self.by_converts(types, takes, s))
            })
    }

    /// What the reader `r` of `s` takes by the junctions `found`, where they leave fewer of the types it may
    /// be: those that what is handed on goes to as it is or through a `@convert`.
    pub(super) fn narrow(&self, types: &mut Types, found: &[Candidate], s: &Site, r: &Reader) -> Option<Among> {
        let all = types.among(r.takes)?.clone();
        let mut may = FastMap::default();
        for c in found {
            types.trial(|types| {
                let o = self.junctions.all[c.def].open(types);
                let (takes, _) = step(types, o.to);
                if types.unify(o.from, s.from).is_err() {
                    return;
                }
                for k in self.reach(types, takes, &all, r.equal) {
                    if !may.contains_key(&k) && self.goes_to(types, takes, &all[k], r.equal) {
                        may.insert(k, ());
                    }
                }
            });
        }
        left(&all, may.into_keys().collect())
    }

    /// Those of the types `to` may be that a value of type `from` goes to, where they are fewer.
    pub(super) fn narrow_to(&self, types: &mut Types, from: T, to: T) -> Option<Among> {
        let all = types.among(to)?.clone();
        let may = self.reach(types, from, &all, false).into_iter().filter(|k| self.goes_to(types, from, &all[*k], false)).collect();
        left(&all, may)
    }

    /// The places in `all` of the types that a value of type `from` may go to: by their outermost
    /// constructors, those of `from` and of what a `@convert` from it makes, where they tell.
    fn reach(&self, types: &Types, from: T, all: &Among, equal: bool) -> Vec<usize> {
        let every = || (0..all.len()).collect();
        if types.is_open(from) || types.is_wrong(from) {
            return every();
        }
        let Some(same) = all.find(types.key_of(from)) else { return every() };
        let mut at: Vec<usize> = same.into_iter().collect();
        for c in self.converts.all.iter().filter(|c| !equal && !types.unlike(from, &c.from)) {
            match &c.to {
                Ty::Var(_) => return every(),
                to => at.extend(all.find(key(to)).flatten()),
            }
        }
        at
    }

    /// `goes` to a type of an `Among`.
    fn goes_to(&self, types: &mut Types, from: T, to: &Ty, equal: bool) -> bool {
        types.trial(|types| {
            let t = types.fresh(to);
            self.goes(types, from, t, equal)
        })
    }

    /// Whether a value of type `from` may go to `to`, of a known outermost constructor, as it is, or, where
    /// not `equal`, through a `@convert`.
    fn goes(&self, types: &mut Types, from: T, to: T, equal: bool) -> bool {
        match equal || types.alike(from, to) || types.is_open(from) && !types.barred(from, to) {
            true => !equal || types.trial(|types| types.unify(from, to).is_ok()),
            false => !self.converts(types, from, to).is_empty(),
        }
    }

    /// Makes the types of the junction `def` those of `s`: its use, what it fills the step with
    /// and what it gives.
    pub(super) fn join(&self, types: &mut Types, def: usize, s: &Site) -> Option<(Use, T, T)> {
        let o = self.junctions.all[def].open(types);
        let (takes, gives) = step(types, o.to);
        let fits = types.unify(o.from, s.from).is_ok() && types.unify(gives, s.gives).is_ok();
        fits.then_some((Use { def, vars: o.vars }, takes, o.gives))
    }

    /// Whether a junction hands the value of `s` on whatever its unknowns are.
    pub(super) fn always_joins(&self, types: &mut Types, s: &Site) -> bool {
        (0..self.junctions.all.len()).any(|j| self.always(types, j, s, false))
    }
}

/// Those at the places `may` in `all`, where they are fewer and some.
fn left(all: &Among, mut may: Vec<usize>) -> Option<Among> {
    may.sort_unstable();
    may.dedup();
    (!may.is_empty() && may.len() < all.len()).then(|| may.iter().map(|k| all[*k].clone()).collect())
}

/// Puts a type of its own for each of `ts` still unknown, in a trial.
pub(super) fn hold_all(types: &mut Types, ts: &[T]) {
    for t in ts {
        let own = types.own();
        if types.is_open(*t) {
            let _ = types.unify(*t, own);
        }
    }
}

/// Whether `from` is a function of several parameters and `to` one of a single one.
pub(super) fn wraps(types: &Types, from: T, to: T) -> bool {
    types.function(from).is_some_and(|(ps, _)| ps.len() > 1) && one_param(types, to).is_some()
}

/// The function `from` of several parameters as the function of the tuple of them, and as that of the
/// first one which gives the function of the others.
pub(super) fn ways(types: &mut Types, from: T) -> [T; 2] {
    let (params, result) = types.function(from).map(|(ps, r)| (ps.to_vec(), r)).expect("a function");
    let all = types.tuple(&params);
    let rest = types.func(&params[1..], result);
    [types.func(&[all], result), types.func(&[params[0]], rest)]
}

/// Whether `t` is a function type of one parameter: its parameter and its result.
pub(super) fn one_param(types: &Types, t: T) -> Option<(T, T)> {
    types.function(t).and_then(|(ps, r)| match ps {
        [a] => Some((*a, r)),
        _ => None,
    })
}
