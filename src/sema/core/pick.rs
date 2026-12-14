//! The `@junction` and the `@convert` of a site chosen from its final types alone, by a matcher
//! of its own: what the solver chose is checked against it in debug builds (`core::check`) and in
//! the solver's tests.

use crate::sema::defs::{Def, Role};
use crate::sema::roles::{instance_of, same_constructor};
use crate::types::Ty;
use std::sync::Arc;

/// What a choice found: one, none, or several none of which is the most specific (their names).
#[derive(Clone)]
pub(crate) enum Pick<T> {
    One(T),
    Zero,
    Many(Vec<crate::sym::Sym>),
}

/// A junction chosen, and the `@convert` its filled value takes.
#[derive(Clone)]
pub(crate) struct Chosen {
    pub(crate) junction: Arc<Def>,
    pub(crate) convert: Option<Arc<Def>>,
}

/// The variables of the types compared: rigid ones stand for a type the site does not choose.
#[derive(Clone, Default)]
struct M {
    binds: Vec<Option<Ty>>,
    rigid: Vec<bool>,
}

impl M {
    fn fresh(&mut self, rigid: bool) -> u32 {
        self.binds.push(None);
        self.rigid.push(rigid);
        self.binds.len() as u32 - 1
    }

    fn top<'t>(&'t self, mut t: &'t Ty) -> &'t Ty {
        while let Ty::Var(k) = t {
            match &self.binds[*k as usize] {
                Some(u) => t = u,
                None => break,
            }
        }
        t
    }

    fn occurs(&self, k: u32, t: &Ty) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.occurs(k, t));
        }
        match self.top(t) {
            Ty::Var(j) => *j == k,
            Ty::Fn(ps, r) => ps.iter().any(|t| self.occurs(k, t)) || self.occurs(k, r),
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.iter().any(|t| self.occurs(k, t)),
            Ty::Sum(s) | Ty::Rec(s) => s.args.iter().any(|t| self.occurs(k, t)),
            _ => false,
        }
    }

    fn bind(&mut self, k: u32, t: &Ty) -> bool {
        if matches!(t, Ty::Nothing) || self.occurs(k, t) {
            return false;
        }
        self.binds[k as usize] = Some(t.clone());
        true
    }

    fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.unify(a, b));
        }
        let (a, b) = (self.top(a).clone(), self.top(b).clone());
        match (&a, &b) {
            (Ty::Var(x), Ty::Var(y)) if x == y => true,
            (Ty::Var(x), t) if !self.rigid[*x as usize] => self.bind(*x, t),
            (t, Ty::Var(x)) if !self.rigid[*x as usize] => self.bind(*x, t),
            (Ty::Var(_), _) | (_, Ty::Var(_)) => false,
            (Ty::Fn(ps, r), Ty::Fn(qs, s)) => self.all(ps, qs) && self.unify(r, s),
            (Ty::Tuple(xs), Ty::Tuple(ys)) => self.all(xs, ys),
            (Ty::Foreign(e, xs), Ty::Foreign(f, ys)) => e == f && self.all(xs, ys),
            (Ty::Sum(x), Ty::Sum(y)) | (Ty::Rec(x), Ty::Rec(y)) => x.same_def(y) && self.all(&x.args, &y.args),
            (x, y) => x == y,
        }
    }

    fn all(&mut self, xs: &[Ty], ys: &[Ty]) -> bool {
        xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.unify(x, y))
    }

    /// `t`, its variables `Var(i)` each a new one of these, rigid where `rigid` says.
    fn renamed(&mut self, t: &Ty, rigid: &dyn Fn(u32) -> bool, map: &mut Vec<(u32, u32)>) -> Ty {
        t.map_vars(&mut |k| {
            let v = match map.iter().find(|(o, _)| *o == k) {
                Some((_, v)) => *v,
                None => {
                    let v = self.fresh(rigid(k));
                    map.push((k, v));
                    v
                }
            };
            Ty::Var(v)
        })
    }

    /// The first `n` variables, of the site, made rigid where not bound yet: a type the rest
    /// of a match does not choose.
    fn freeze(&mut self, n: usize) {
        for (b, r) in self.binds.iter().zip(self.rigid.iter_mut()).take(n) {
            if b.is_none() {
                *r = true;
            }
        }
    }
}

fn pair((x, y): (Ty, Ty)) -> Ty {
    Ty::Tuple(crate::types::Tys::from([x, y]))
}

/// The one of `found` more specific than every other, by their patterns; else all of them.
fn most_specific<T: Clone>(found: Vec<(T, Ty, crate::sym::Sym)>) -> Pick<T> {
    if found.is_empty() {
        return Pick::Zero;
    }
    let pick = found.iter().find(|(_, p, _)| found.iter().all(|(_, q, _)| instance_of(p, q)));
    match pick {
        Some((t, ..)) => Pick::One(t.clone()),
        None => Pick::Many(found.into_iter().map(|(_, _, n)| n).collect()),
    }
}

fn of_role(d: &Def, role: Role) -> Option<(Ty, Ty)> {
    d.role.as_ref().filter(|r| r.role == role).map(|r| r.pattern())
}

/// The `@convert` of `roles` that makes a value of `from` one of `to` in `m`, its bindings
/// kept; none between types of one constructor.
fn convert_in(m: &mut M, roles: &[Arc<Def>], from: &Ty, to: &Ty) -> Pick<Arc<Def>> {
    if same_constructor(m.top(from), m.top(to)) {
        return Pick::Zero;
    }
    let mut found = Vec::new();
    for d in roles {
        let Some((f, g)) = of_role(d, Role::Convert) else { continue };
        let mut t = m.clone();
        let mut map = Vec::new();
        let (f, g) = (t.renamed(&f, &|_| false, &mut map), t.renamed(&g, &|_| false, &mut map));
        if t.unify(&f, from) && t.unify(&g, to) {
            found.push(((t, d.clone()), pair((f, g)), d.name));
        }
    }
    match most_specific(found) {
        Pick::One((t, d)) => {
            *m = t;
            Pick::One(d)
        }
        Pick::Zero => Pick::Zero,
        Pick::Many(ns) => Pick::Many(ns),
    }
}

/// The `@convert` of `roles` from `from` to `to`, types of the check: the variables of `from`
/// held, those of `to` chosen by the match.
pub(crate) fn convert(roles: &[Arc<Def>], from: &Ty, to: &Ty) -> Pick<Arc<Def>> {
    let mut m = M::default();
    let mut map = Vec::new();
    let from = m.renamed(from, &|_| true, &mut map);
    let to = m.renamed(to, &|_| false, &mut map);
    convert_in(&mut m, roles, &from, &to)
}

/// The junction of `roles` for a value of type `g` and a step taking `param` and giving
/// `result`, types of the check: the variables of the step's parameter not in `g` are chosen
/// by the match, the others held. A junction that
/// fills the step with no `@convert` is taken before one that needs one.
pub(crate) fn junction(roles: &[Arc<Def>], g: &Ty, param: &Ty, result: &Ty) -> Pick<Chosen> {
    let mut in_g = Vec::new();
    g.map_vars(&mut |k| {
        in_g.push(k);
        Ty::Var(k)
    });
    let mut base = M::default();
    let mut map = Vec::new();
    let g = base.renamed(g, &|_| true, &mut map);
    let param = base.renamed(param, &|k| in_g.contains(&k), &mut map);
    let result = base.renamed(result, &|_| true, &mut map);
    let site = base.binds.len();
    let mut many = None;
    for converts in [false, true] {
        let mut found = Vec::new();
        for d in roles {
            let Some((flow, step)) = of_role(d, Role::Junction) else { continue };
            let mut t = base.clone();
            let mut map = Vec::new();
            let flow = t.renamed(&flow, &|_| false, &mut map);
            let step = t.renamed(&step, &|_| false, &mut map);
            let Some((takes, gives)) = step.one_param() else { continue };
            if !t.unify(&flow, &g) {
                continue;
            }
            let mut trial = t.clone();
            let convert = match trial.unify(takes, &param) {
                true => {
                    t = trial;
                    None
                }
                false if !converts => continue,
                false => match convert_in(&mut t, roles, takes, &param) {
                    Pick::One(c) => Some(c),
                    Pick::Zero => continue,
                    Pick::Many(ns) => {
                        many.get_or_insert(ns);
                        continue;
                    }
                },
            };
            t.freeze(site);
            if t.unify(gives, &result) {
                let chosen = Chosen { junction: d.clone(), convert };
                found.push((chosen, pair((flow, step.clone())), d.name));
            }
        }
        match most_specific(found) {
            Pick::Zero => {}
            p => return p,
        }
    }
    many.map_or(Pick::Zero, Pick::Many)
}
