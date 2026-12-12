//! What is left once every constraint was read: to solve them, and to say what is wrong, what the
//! signatures are and what the calls need of the implementations.

use super::*;
use crate::sema::infer::Who;
use crate::sema::solve::{Fault, Roles, Written};
use crate::types::traits::{FREE, Ob, Want};
use std::rc::Rc;

/// What is wrong, at a node of the text.
pub(super) type Wrong = (u32, String);

/// The definitions the constraints choose from, with the places of those of `Roles` in them.
pub(super) struct Scope {
    pub(super) defs: Arc<[Arc<crate::sema::defs::Def>]>,
    pub(super) junctions: Vec<usize>,
    pub(super) converts: Vec<usize>,
    pub(super) roles: Rc<Roles>,
}

impl Scope {
    /// Those the check under way chooses from, the last ones asked for kept.
    pub(super) fn now() -> Rc<Scope> {
        thread_local!(static LAST: std::cell::RefCell<Option<Rc<Scope>>> = const { std::cell::RefCell::new(None) });
        let defs = crate::sema::select::roles();
        let same = |s: &Rc<Scope>| s.defs.len() == defs.len() && s.defs.iter().zip(defs.iter()).all(|(a, b)| Arc::ptr_eq(a, b));
        if let Some(s) = LAST.with_borrow(|l| l.as_ref().filter(|s| same(s)).cloned()) {
            return s;
        }
        let (roles, junctions, converts) = Roles::of(&defs);
        let s = Rc::new(Scope { defs, junctions, converts, roles: Rc::new(roles) });
        LAST.set(Some(s.clone()));
        s
    }
}

impl Judge<'_> {
    /// Solves the constraints `s` read: what is wrong, by its place in the text.
    pub(super) fn solved(&mut self, s: &mut Solver) -> Result<(), Vec<Wrong>> {
        let solved = s.solve(self);
        let mut w = s.written(0);
        let mut wrong: Vec<Wrong> = self.wrong.iter().map(|(i, e)| (*i, e.to_string())).collect();
        let function = |t: T| matches!(s.types.head(t), Some(Con::Fn));
        wrong.extend(self.values.iter().filter(|(_, t)| function(*t)).map(|(i, t)| (*i, format!("holds the function {}", w.ty(*t)))));
        wrong.extend(self.names.iter().filter(|(_, t)| function(*t)).map(|(i, t)| (*i, format!("is the function {}, which the value before it would be given to: write its type", w.ty(*t)))));
        let nothing = |t: T| s.types.function(t).is_some_and(|(_, r)| matches!(s.types.head(r), Some(Con::Nothing)));
        wrong.extend(self.own.iter().filter(|o| nothing(o.result)).map(|_| (u32::MAX, "a function without a result given".to_string())));
        if let Err(all) = solved {
            wrong.extend(all.iter().map(|e| (e.at, fault(&mut w, &e.fault))));
        }
        match wrong.is_empty() {
            true => Ok(()),
            false => {
                wrong.sort_by_key(|(i, _)| *i);
                Err(wrong)
            }
        }
    }

    /// The type variables of the signature of the function `k` of the group, as `Written` numbers
    /// them.
    fn order(&self, s: &Solver, k: usize) -> Vec<T> {
        let o = &self.own[k];
        let all: Vec<T> = o.params.iter().copied().chain(o.last).chain([o.result]).collect();
        let mut out = Vec::new();
        s.types.variables(&all, &mut out);
        out
    }

    /// What the body of the function `k` of the group, or the top level, needs of the
    /// implementations, in the variables of its signature.
    pub(super) fn obligations(&self, s: &Solver, k: usize) -> Vec<Ob> {
        let order = if self.own.is_empty() { Vec::new() } else { self.order(s, k) };
        let mut w = s.written(0);
        order.iter().for_each(|t| _ = w.ty(*t));
        let n = order.len() as u32;
        let mut at = |t: T| w.ty(t).map_vars(&mut |v| Ty::Var(if v < n { v } else { FREE + v }));
        let mut out = Vec::new();
        for (body, cell, need) in self.needs.iter().filter(|(b, ..)| *b == k) {
            debug_assert_eq!(*body, k);
            let (want, args, who) = match need {
                Need::Trait(t, of, who) => (Want::Trait(t.clone()), vec![at(*of)], *who),
                Need::Compare(of, who) => (Want::Compare, vec![at(*of)], *who),
                Need::Def(c, vars) => (Want::Def(c.def.wheres.clone()), vars.iter().map(|t| at(*t)).collect(), c.def.full()),
                Need::Own(j) => {
                    let vars = self.order(s, *j);
                    if vars.is_empty() {
                        continue;
                    }
                    (Want::Def(self.own[*j].def.wheres.clone()), vars.iter().map(|t| at(*t)).collect(), self.own[*j].full)
                }
            };
            out.push(Ob { want, args, cell: (*cell).clone(), who: Who::Named(who) });
        }
        out
    }

    /// The parameters of the function `k` of the group, the types found for them written.
    pub(super) fn written(&self, s: &Solver, k: usize) -> Vec<Option<Ty>> {
        let (o, mut w) = (&self.own[k], s.written(0));
        let mut ps: Vec<Option<Ty>> = o.params.iter().map(|t| Some(w.ty(*t))).collect();
        if let (Some(i), Some(t)) = (o.def.lead, o.last) {
            ps.insert(i, Some(w.ty(t)));
        }
        ps
    }
}

/// Reads and solves `read`, once more with the types found written where a choice hangs on their
/// not being so; `f` with the one that says what is wrong, or with the first.
pub(super) fn checked<R>(scope: &Scope, read: &[DefCheck], f: impl FnOnce(&Solver, &Judge, Result<(), Vec<Wrong>>) -> R) -> R {
    let mut s = Solver::new(scope.roles.clone());
    let mut j = group(&mut s, read);
    let r = j.solved(&mut s);
    if r.is_ok() && s.hangs_on_order() {
        let params: Vec<_> = (0..read.len()).map(|k| j.written(&s, k)).collect();
        let typed: Vec<DefCheck> = read.iter().zip(&params).map(|(d, params)| DefCheck { params, link: true, ..*d }).collect();
        let mut t = Solver::new(scope.roles.clone());
        let mut k = group(&mut t, &typed);
        let r = k.solved(&mut t);
        if r.is_err() {
            return f(&t, &k, r);
        }
    }
    f(&s, &j, r)
}

fn fault(w: &mut Written, f: &Fault) -> String {
    let all = |w: &mut Written, ts: &[T]| ts.iter().map(|t| w.ty(*t).to_string()).collect::<Vec<_>>().join(" and ");
    match f {
        Fault::Differ { have, want, .. } => format!("{} is not {}", w.ty(*have), w.ty(*want)),
        Fault::NoConvert { have, want } => format!("{} to {}", w.ty(*have), w.ty(*want)),
        Fault::Converts { have, want, .. } => format!("{} to {} by several", w.ty(*have), w.ty(*want)),
        Fault::NoJunction { from, readers } => format!("nothing hands {} to {}", w.ty(*from), all(w, readers)),
        Fault::Junctions { from, readers, .. } => format!("several hand {} to {}", w.ty(*from), all(w, readers)),
        Fault::Uses { uses, .. } => format!("used as {}", all(w, &uses.iter().map(|(_, t)| *t).collect::<Vec<_>>())),
        Fault::Later { of } => format!("{} told too late", w.ty(*of)),
        Fault::Untold { given } => format!("nothing tells whether {} is a tuple", w.ty(*given)),
        Fault::UntoldPlace { .. } => "nothing tells whether a function is taken".into(),
    }
}
