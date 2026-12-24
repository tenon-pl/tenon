//! Whether a function of a `Pick` surely does not fit its use, where a value of unknown type may go to its
//! place in one of several ways (`docs/evaluation.md` section 3.7).

use super::roles::{Reader, Roles, Site};
use super::{Choice, Pick, Solver, T, Types};
use std::rc::Rc;

/// Whether a value of type `from` goes to `to`, as it is, which is kept then, or, where `joined` and not `plain`,
/// through a `@convert`.
pub(super) fn goes(t: &mut Types, roles: &Roles, from: T, to: T, joined: bool, plain: bool) -> bool {
    if t.trial(|t| t.unify(from, to).is_ok()) {
        return t.unify(from, to).is_ok();
    }
    joined && !plain && !t.alike(from, to) && !roles.converts(t, from, to).is_empty()
}

/// What a function asks of its use, its types in the trial under way.
#[derive(Clone, Copy)]
enum Ask {
    /// A value of the first type goes to a place of the second, as it is where `plain`.
    Goes { from: T, to: T, plain: bool },
    /// What a written argument gives goes to a place that takes the function type `to`, whose result is
    /// `gives`, declared a type variable where `plain`.
    Given { from: T, to: T, gives: T, plain: bool },
    /// What the call gives goes where the use goes, after the value before where there is one.
    Used,
}

struct Search<'p> {
    p: &'p Pick,
    c: &'p Choice,
    joined: bool,
    /// The use is of a type that no function type is.
    value: bool,
    roles: Rc<Roles>,
    params: Vec<T>,
    result: T,
}

impl Solver {
    /// Whether `fits` may hold once more types are known. Each thing asked is looked at alone: one that holds in
    /// no way rules the function out, one that holds in one way tells its types to the others, and of several
    /// ways none is taken. For `n` things asked that is `n * n` looks at most, each at all its ways.
    #[cold]
    pub(super) fn may_fit(&mut self, p: &Pick, c: &Choice, joined: bool) -> bool {
        let (roles, value) = (self.roles.clone(), self.no_function(p.used));
        self.types.trial(|t| {
            let all = t.fresh(&c.types);
            let mut params = t.parts(all).to_vec();
            params.truncate(params.len() - c.needs.len());
            let result = params.pop().expect("a result");
            let s = Search { p, c, joined, value, roles, params, result };
            let mut left = s.asks(t);
            loop {
                let before = left.len();
                let mut fits = true;
                left.retain(|ask| {
                    if !fits {
                        return false;
                    }
                    let found: Vec<usize> = s.ways(*ask).filter(|way| t.trial(|t| s.holds(t, *ask, *way))).take(2).collect();
                    match found[..] {
                        [] => fits = false,
                        [way] => _ = s.holds(t, *ask, way),
                        _ => return true,
                    }
                    false
                });
                if !fits || left.len() == before {
                    return fits;
                }
            }
        })
    }
}

impl Search<'_> {
    fn asks(&self, t: &Types) -> Vec<Ask> {
        let (p, c) = (self.p, self.c);
        let mut out = Vec::new();
        for k in (0..p.args.len()).filter(|k| c.many.is_none_or(|m| *k < m)) {
            let (to, plain) = (self.params[k], c.plain[k]);
            out.extend(p.args[k].map(|from| Ask::Goes { from, to, plain }));
            out.extend(p.gives_alike.get(k).copied().flatten().map(|from| match t.function(to) {
                Some((_, gives)) => Ask::Given { from, to, gives, plain: c.gives_plain(k) },
                None => Ask::Goes { from, to, plain },
            }));
        }
        out.push(Ask::Used);
        out
    }

    fn converts(&self) -> usize {
        if self.joined { self.roles.all_converts() } else { 0 }
    }

    fn ways(&self, ask: Ask) -> std::ops::Range<usize> {
        let converts = |plain: bool| if plain { 0 } else { self.converts() };
        0..match ask {
            Ask::Goes { plain, .. } => 1 + converts(plain),
            Ask::Given { plain, .. } => 2 + converts(false) + converts(plain),
            Ask::Used => 3,
        }
    }

    /// Whether `ask` holds in this one of its `ways`; what that tells is kept.
    fn holds(&self, t: &mut Types, ask: Ask, way: usize) -> bool {
        let goes = |t: &mut Types, from: T, to: T, way: usize| match way {
            0 => t.unify(from, to).is_ok(),
            c => !t.alike(from, to) && self.roles.convert(t, c - 1, from, to).is_some(),
        };
        match ask {
            Ask::Goes { from, to, .. } => goes(t, from, to, way),
            Ask::Given { from, to, .. } if way == 0 => t.unify(from, to).is_ok(),
            // A function goes where one is taken as it is, if it can.
            Ask::Given { from, to, .. } if t.function(from).is_some() && t.trial(|t| t.unify(from, to).is_ok()) => false,
            Ask::Given { from, to, gives, .. } => match way.checked_sub(2 + self.converts()) {
                Some(c) => goes(t, from, gives, c + 1),
                None if way == 1 => goes(t, from, gives, 0),
                None => goes(t, from, to, way - 1),
            },
            Ask::Used => self.used(t, way),
        }
    }

    fn used(&self, t: &mut Types, way: usize) -> bool {
        let (p, c) = (self.p, self.c);
        let first = self.params.len() - c.left;
        let lacked = &self.params[first..];
        let whole = match (lacked, p.before, way) {
            ([], _, 0) => self.result,
            (_, None, 0) => t.func(lacked, self.result),
            ([_, _, ..], None, 1) => {
                let all = t.tuple(lacked);
                t.func(&[all], self.result)
            }
            (_, Some(before), _) if c.left > 0 => {
                let takes = match lacked {
                    [one] => *one,
                    all => t.tuple(all),
                };
                match (way, p.curried) {
                    (0, _) if t.unify(before, takes).is_err() => return false,
                    (0, _) if self.joined => return true,
                    (0, _) => self.result,
                    (1, _) if c.nothing => return self.joined && !(c.left == 1 && c.plain[first]) && !t.alike(before, takes) && !self.roles.converts(t, before, takes).is_empty(),
                    (1, _) => {
                        let reader = [Reader { takes, equal: c.left == 1 && c.plain[first] }];
                        return self.joined && !self.roles.junctions(t, &Site { from: before, readers: &reader, gives: self.result }, false).is_empty();
                    }
                    (_, Some(to)) if c.left > 1 && c.many.is_none() && !p.args.is_empty() => {
                        let rest = t.func(&lacked[1..], self.result);
                        let f = t.func(&lacked[..1], rest);
                        return t.unify(f, to).is_ok();
                    }
                    _ => return false,
                }
            }
            _ => return false,
        };
        let called = c.left == 0 || p.before.is_some();
        c.nothing && called || !(self.value && t.function(whole).is_some()) && t.unify(whole, p.used).is_ok()
    }
}
