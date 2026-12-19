//! Whether a function of a `Pick` fits its use for some types put for the unknowns, where a value of unknown
//! type goes to its place in one of several ways (`docs/evaluation.md` section 3.7).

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
    /// What a written argument gives goes to a place that takes the function type `to`, whose result is `gives`.
    Given { from: T, to: T, gives: T },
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
    /// `fits`, with every way a value of unknown type may go.
    #[cold]
    pub(super) fn may_fit(&mut self, p: &Pick, c: &Choice, joined: bool) -> bool {
        let (roles, value) = (self.roles.clone(), self.no_function(p.used));
        self.types.trial(|t| {
            let all = t.fresh(&c.types);
            let mut params = t.parts(all).to_vec();
            params.truncate(params.len() - c.needs.len());
            let result = params.pop().expect("a result");
            let s = Search { p, c, joined, value, roles, params, result };
            let (open, known): (Vec<Ask>, Vec<Ask>) = s.asks(t).into_iter().partition(|a| match a {
                Ask::Goes { from, .. } | Ask::Given { from, .. } => t.is_open(*from),
                Ask::Used => true,
            });
            known.into_iter().all(|a| s.known(t, a)) && s.apart(t, open).iter().all(|asks| s.all(t, asks))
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
                Some((_, gives)) => Ask::Given { from, to, gives },
                None => Ask::Goes { from, to, plain },
            }));
        }
        out.push(Ask::Used);
        out
    }

    /// Those of `asks` that share no unknown, each group on its own: what one tells is nothing to another.
    fn apart(&self, t: &mut Types, asks: Vec<Ask>) -> Vec<Vec<Ask>> {
        let mut out: Vec<(Vec<T>, Vec<Ask>)> = Vec::new();
        for a in asks {
            let of = match a {
                Ask::Goes { from, to, .. } | Ask::Given { from, to, .. } => vec![from, to],
                Ask::Used => {
                    let lacked = self.params[self.params.len() - self.c.left..].iter().copied();
                    lacked.chain([self.result, self.p.used]).chain(self.p.before).chain(self.p.curried).collect()
                }
            };
            let mut group = (Vec::new(), vec![a]);
            t.unknowns(&of, &mut group.0);
            let (with, rest): (Vec<_>, Vec<_>) = out.into_iter().partition(|(us, _)| us.iter().any(|u| group.0.contains(u)));
            for (us, mut asks) in with {
                group.0.extend(us);
                asks.append(&mut group.1);
                group.1 = asks;
            }
            out = rest;
            out.push(group);
        }
        out.into_iter().map(|(_, asks)| asks).collect()
    }

    /// Whether what a value of known type asks holds; what that tells is kept.
    fn known(&self, t: &mut Types, ask: Ask) -> bool {
        let goes = |t: &mut Types, from: T, to: T, plain: bool| goes(t, &self.roles, from, to, self.joined, plain);
        match ask {
            Ask::Goes { from, to, plain } => goes(t, from, to, plain),
            Ask::Given { from, to, gives } => goes(t, from, to, false) || goes(t, from, gives, false),
            Ask::Used => unreachable!("not a value"),
        }
    }

    /// Whether `asks` hold together.
    fn all(&self, t: &mut Types, asks: &[Ask]) -> bool {
        let Some((first, rest)) = asks.split_first() else { return true };
        self.ways(*first).any(|way| t.trial(|t| self.holds(t, *first, way) && self.all(t, rest)))
    }

    fn ways(&self, ask: Ask) -> std::ops::Range<usize> {
        let converts = if self.joined { self.roles.all_converts() } else { 0 };
        0..match ask {
            Ask::Goes { plain: true, .. } => 1,
            Ask::Goes { .. } => 1 + converts,
            Ask::Given { .. } => 2 * (1 + converts),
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
            Ask::Given { from, to, gives } => goes(t, from, [to, gives][way % 2], way / 2),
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
