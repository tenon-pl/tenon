//! Whether an implementation that a function of a `Pick` needs cannot be there, whatever the types still
//! unknown turn out to be (`docs/evaluation.md` section 3.7).

use super::roles::{Reader, Roles, Site};
use super::{Choice, Head, Pick, Solver, T, Types, Why};
use crate::hash::FastMap;
use crate::sym::Full;
use crate::types::traits::{Con, Trait, context_for};
use std::sync::Arc;

/// Types, each with a trait by name.
pub(super) type Met = FastMap<(T, Full), ()>;

/// How the types of one use of a function are told, through `@convert`s and a `@junction` where `joined`.
struct Tell<'r> {
    roles: &'r Roles,
    joined: bool,
}

impl Tell<'_> {
    /// `from` goes to `to`, as it is where `plain`: nothing is told where a `@convert` may still be taken.
    fn goes(&self, t: &mut Types, from: T, to: T, plain: bool) {
        if !self.joined || plain || t.alike(from, to) {
            equal(t, from, to);
        } else if !t.is_open(from)
            && !t.is_open(to)
            && let [c] = self.roles.converts(t, from, to)[..]
        {
            let _ = self.roles.convert(t, c, from, to);
        }
    }
}

fn equal(t: &mut Types, a: T, b: T) -> bool {
    t.trial(|t| t.unify(a, b).is_ok()) && t.unify(a, b).is_ok()
}

impl Solver {
    /// Whether the implementations that the function `c` of `p`, which fits its use (`fits`), needs may be
    /// there; else one that cannot.
    pub(super) fn needs_met(&mut self, p: &Pick, c: &Choice, joined: bool) -> Result<(), Why> {
        if c.needs.is_empty() {
            return Ok(());
        }
        let roles = self.roles.clone();
        let tell = Tell { roles: &roles, joined };
        let (before, mut passed) = (self.types.len() as u32, Vec::new());
        let met = &self.met;
        let out = self.types.trial(|t| {
            let all = t.fresh(&c.types);
            let mut params = t.parts(all).to_vec();
            let vars = params.split_off(params.len() - c.needs.len());
            let result = params.pop().expect("a result");
            let mut missing = |t: &Types| {
                let mut seen = Met::default();
                let why = c.needs.iter().zip(&vars).find_map(|(tr, v)| lacks(t, *v, tr, met, &mut seen).map(|(has, of)| Why::Needs(tr.clone(), has, t.shown(of))));
                if why.is_none() {
                    passed.extend(seen.into_keys().filter(|(of, _)| of.number() < before && t.closed(*of)).map(|k| (k, ())));
                }
                why
            };
            for k in (0..p.args.len()).filter(|k| c.many.is_none_or(|m| *k < m)) {
                if let Some(a) = p.args[k] {
                    tell.goes(t, a, params[k], c.plain[k]);
                }
                if let Some(Some(g)) = p.gives_alike.get(k) {
                    match t.function(params[k]).map(|(_, r)| r) {
                        None => tell.goes(t, *g, params[k], c.plain[k]),
                        Some(r) if !t.is_open(*g) && t.function(*g).is_none() => tell.goes(t, *g, r, false),
                        Some(_) => {}
                    }
                }
            }
            let first = params.len().saturating_sub(c.left);
            let lacked = &params[first..];
            let gives = match (lacked, p.before) {
                ([], _) => result,
                (_, None) => super::run::lacking(t, lacked, result, p.used),
                (_, Some(b)) => {
                    let takes = match lacked {
                        [one] => *one,
                        all => t.tuple(all),
                    };
                    if c.nothing {
                        tell.goes(t, b, takes, lacked.len() == 1 && c.plain[first]);
                        return missing(t);
                    }
                    if joined {
                        if t.is_open(b) {
                            return missing(t);
                        }
                        let s = Site { from: b, readers: &[Reader { takes, equal: lacked.len() == 1 && c.plain[first] }], gives: result };
                        let found = roles.junctions(t, &s, false);
                        let mut why = None;
                        for j in found.iter() {
                            let one = t.trial(|t| {
                                if let Some((_, handed, _)) = roles.join(t, j.def, &s) {
                                    tell.goes(t, handed, takes, j.plain);
                                }
                                missing(t)
                            });
                            match one {
                                Some(w) => _ = why.get_or_insert(w),
                                None => return None,
                            }
                        }
                        return why;
                    }
                    if t.is_open(b) && p.curried.is_some() && lacked.len() > 1 {
                        return missing(t);
                    }
                    match equal(t, b, takes) {
                        true => result,
                        false => {
                            let rest = t.func(&lacked[1..], result);
                            let f = t.func(&lacked[..1], rest);
                            if let Some(to) = p.curried {
                                equal(t, f, to);
                            }
                            return missing(t);
                        }
                    }
                }
            };
            if !(c.nothing && (lacked.is_empty() || p.before.is_some())) {
                equal(t, gives, p.used);
            }
            missing(t)
        });
        self.met.extend(passed);
        out.map_or(Ok(()), Err)
    }
}

/// The type in `of`, or `of` itself, that has no implementation of a trait where one of `tr` is needed for `of`,
/// with that trait; none where one may be there: of a type still unknown, and of a type variable of a
/// signature, which can have the constraint. Those passed before are in `met` and `seen`.
fn lacks(t: &Types, of: T, tr: &Arc<Trait>, met: &Met, seen: &mut Met) -> Option<(Arc<Trait>, T)> {
    crate::interp::eval::deep(|| {
        let of = t.root(of);
        let key = (of, tr.full_name());
        let con = match t.head(of)? {
            Head::Held(_) | Head::Wrong | Head::Nothing => return None,
            _ if met.contains_key(&key) || seen.insert(key, ()).is_some() => return None,
            Head::Tuple if tr.core.is_some() => return t.parts(of).iter().find_map(|p| lacks(t, *p, tr, met, seen)),
            Head::Fn | Head::Tuple => return Some((tr.clone(), of)),
            Head::Foreign(e) => Con::Foreign(*e),
            Head::Sum(s) | Head::Rec(s) => Con::Sum(s.def),
        };
        match context_for(tr, con) {
            None => Some((tr.clone(), of)),
            Some(needs) => needs.iter().find_map(|(k, s)| lacks(t, *t.parts(of).get(*k as usize)?, s, met, seen)),
        }
    })
}
