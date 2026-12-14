//! What is left once every constraint was read: to solve them, and to say what the signatures are and
//! what the calls need of the implementations.

use super::faults::Faults;
use super::*;
use crate::sema::check::Dropped;
use crate::sema::solve::{Roles, Written};
use crate::types::traits::{FREE, Ob, Want, Who};
use std::borrow::Cow;
use std::rc::Rc;

type Called = (Arc<crate::sema::ast::RoleCall>, bool);

/// The definitions the constraints choose from, with the places of those of `Roles` in them.
pub(super) struct Scope {
    pub(super) defs: Arc<[Arc<crate::sema::defs::Def>]>,
    pub(super) junctions: Vec<usize>,
    pub(super) converts: Vec<usize>,
    pub(super) roles: Rc<Roles>,
    /// How each is called, and whether it only applies its step.
    calls: std::cell::RefCell<Vec<Option<Called>>>,
    /// A solver done with, for the next one.
    spare: std::cell::Cell<Option<Solver>>,
}

thread_local!(static LAST: std::cell::RefCell<Option<Rc<Scope>>> = const { std::cell::RefCell::new(None) });

impl Scope {
    /// Lets the last ones go, which hold the definitions of their program.
    pub(super) fn forget() {
        LAST.set(None);
    }

    /// Those the check under way chooses from, the last ones asked for kept.
    pub(super) fn now() -> Rc<Scope> {
        let defs = crate::sema::roles::roles();
        let same = |s: &Rc<Scope>| s.defs.len() == defs.len() && s.defs.iter().zip(defs.iter()).all(|(a, b)| Arc::ptr_eq(a, b));
        if let Some(s) = LAST.with_borrow(|l| l.as_ref().filter(|s| same(s)).cloned()) {
            return s;
        }
        let (roles, junctions, converts) = Roles::of(&defs);
        let s = Rc::new(Scope { calls: std::cell::RefCell::new(vec![None; defs.len()]), spare: Default::default(), defs, junctions, converts, roles: Rc::new(roles) });
        LAST.set(Some(s.clone()));
        s
    }

    pub(super) fn solver(&self) -> Solver {
        self.spare.take().unwrap_or_else(|| Solver::new(self.roles.clone()))
    }

    pub(super) fn done(&self, s: Solver) {
        self.spare.set(s.cleared());
    }

    pub(super) fn call(&self, at: usize) -> Called {
        use crate::sema::roles::{applies, shared};
        self.calls.borrow_mut()[at].get_or_insert_with(|| (shared(&self.defs[at]), applies(&self.defs[at]))).clone()
    }
}

impl Judge<'_> {
    /// Solves the constraints `s` read: the first thing wrong in the text.
    pub(super) fn solved(&mut self, s: &mut Solver, roles: &Scope) -> Result<(), String> {
        let all = s.solve(self).err().unwrap_or_default();
        let mut faults = Faults::new(self, s, roles);
        let (e, undecided, by_text, failed) = (faults.first(&all), faults.undecided, faults.by_text, faults.failed);
        (self.by_text, self.failed) = (by_text, failed);
        let Some(e) = e else { return Ok(()) };
        Err(match undecided {
            Some(u) if self.function_as_value(s, u.id, u.place) => u.said,
            _ => e,
        })
    }

    /// Whether what `id` asks how to read, at a place of type `place`, is a function where it is read as
    /// a value; what else is wrong is not told any more.
    fn function_as_value(&mut self, s: &mut Solver, id: Id, place: T) -> bool {
        self.read(s, id, Reading::Value);
        while s.solve(self).is_err() {}
        s.types.function(place).is_some()
    }

    /// The type variables of the signature of the function `k` of the group, as `Written` numbers
    /// them.
    pub(super) fn order(&self, s: &Solver, k: usize) -> Vec<T> {
        let o = &self.own[k];
        let all: Vec<T> = o.params.iter().copied().chain(o.last).chain([o.result]).collect();
        let mut out = Vec::new();
        s.types.variables(&all, &mut out);
        out
    }

    /// What `need` asks, in the variables of the signature, the first `n` of `w`.
    pub(super) fn obligation(&self, s: &Solver, w: &mut Written, n: u32, need: &Need) -> Ob {
        let mut at = |t: T| w.ty(t).map_vars(&mut |v| Ty::Var(if v < n { v } else { FREE + v }));
        let mut all = |ts: &[T]| ts.iter().map(|t| at(*t)).collect::<Arc<[Ty]>>();
        let (want, args, who) = match need {
            Need::Trait(t, of, who) => (Want::Trait(t.clone()), all(&[*of]), *who),
            Need::Compare(of, who) => (Want::Compare, all(&[*of]), *who),
            Need::Def(c, vars) => (Want::Def(c.def.wheres.alone()), all(vars), c.def.full()),
            Need::Own(j) => (Want::Def(self.own[*j].def.wheres.alone()), all(&self.order(s, *j)), self.own[*j].full),
            Need::Role(d, vars) => (Want::Def(d.role.as_ref().expect("a role definition").wheres.alone()), all(vars), d.full()),
        };
        Ob { want, args, who: Who::Named(who) }
    }

    /// What the body of the function `k` of the group, or the top level, needs of the
    /// implementations, in the variables of its signature.
    pub(super) fn obligations(&self, s: &Solver, k: usize) -> Vec<Ob> {
        let order = if self.own.is_empty() { Vec::new() } else { self.order(s, k) };
        let mut w = s.written(0);
        order.iter().for_each(|t| _ = w.ty(*t));
        self.codes[k].asked.iter().map(|n| self.obligation(s, &mut w, order.len() as u32, &self.needs[*n].1)).collect()
    }

    /// The nodes read later that turned out to be where a function is taken, in order.
    pub(super) fn functions_taken(&self, s: &Solver) -> Vec<u32> {
        let function = |l: &Later| matches!(l.is, Is::Placed) && matches!(s.types.head(l.to.ty), Some(Con::Fn));
        let mut out: Vec<u32> = self.later.values().filter(|l| function(l)).map(|l| l.i).collect();
        out.sort_unstable();
        out
    }

    /// The steps of the function `k` of the group, or of the top level, that drop the value before them,
    /// which none read; `unread`, whether those of a top level before them leave one so.
    /// `functions` is `functions_taken`.
    pub(super) fn drops(&self, s: &Solver, k: usize, functions: &[u32], unread: &mut bool) -> Vec<Dropped> {
        let texts = if self.own.is_empty() { &self.texts[..] } else { std::slice::from_ref(&self.texts[k]) };
        let def = self.own.get(k).map(|o| o.def);
        let first = texts.first().map_or(0, |(i, _)| *i);
        let mut marks = Cow::Borrowed(&self.marks[first as usize..]);
        let end = texts.last().map_or(0, |(i, _)| self.mark(*i).end);
        let functions = &functions[functions.partition_point(|i| *i < first)..functions.partition_point(|i| *i < end)];
        if !functions.is_empty() {
            let mut all = Vec::new();
            let mut before = match def {
                Some(d) => d.stands(),
                None if self.steps.value.is_some() => Stands::Value,
                None => Stands::Nothing,
            };
            for (i, p) in texts {
                all = Marks::solved(self, s, k, functions, before, (first, all), p);
                if all[(*i - first) as usize].gives {
                    before = Stands::Value;
                }
            }
            marks = Cow::Owned(all);
        }
        let mut out = Vec::new();
        let text = text::Text::of(self);
        let mut steps = |ps: Vec<(u32, &'_ Pipe)>, unread: &mut bool| {
            for (i, p) in ps {
                let m = marks[(i - first) as usize];
                let reads = match p {
                    Pipe::Var(x) => m.reads.any() || written_for(def, x) == Some(None),
                    _ => m.reads.any(),
                };
                if m.gives && *unread && !reads {
                    out.push((i, Dropped::of(p)));
                }
                *unread = m.gives || *unread && !reads;
            }
        };
        if self.own.is_empty() {
            steps(texts.to_vec(), unread);
        }
        text.each(texts, &mut |i, p| {
            if let Pipe::Seq(_) = p {
                steps(text.parts(i, p), &mut false);
            }
        });
        out.sort_by_key(|(i, _)| *i);
        out.into_iter().map(|(_, d)| d).collect()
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
pub(super) fn checked<R>(scope: &Scope, read: &[DefCheck], f: impl FnOnce(&Solver, &mut Judge, Result<(), String>) -> R) -> R {
    let mut s = scope.solver();
    let mut j = group(&mut s, read);
    let r = j.solved(&mut s, scope);
    if r.is_ok() && s.hangs_on_order() {
        let found = |(k, d): (usize, &DefCheck)| {
            let params = j.written(&s, k);
            let hole = |t: &&Option<Ty>| t.as_ref().is_some_and(Ty::is_hole);
            let written: Vec<_> = d.written.iter().zip(&params).map(|(w, t)| Some(w).filter(hole).unwrap_or(t).clone()).collect();
            (params, written)
        };
        let found: Vec<_> = read.iter().enumerate().map(found).collect();
        let typed: Vec<DefCheck> = read.iter().zip(&found).map(|(d, (params, written))| DefCheck { params, written, link: true, ..*d }).collect();
        let mut t = Solver::new(scope.roles.clone());
        let mut k = group(&mut t, &typed);
        let r = k.solved(&mut t, scope);
        if r.is_err() {
            return f(&t, &mut k, r);
        }
    }
    let r = r.map_err(|e| {
        // The first whose type, written too, leaves no error or one elsewhere.
        let mut found: Vec<_> = read.iter().map(|d| (d.params.to_vec(), d.written.to_vec())).collect();
        let Some(b) = j.by_text.take() else { return e };
        let said = b.found.iter().find(|(k, n)| {
            let t = j.written(&s, *k).swap_remove(*n);
            (found[*k].0[*n], found[*k].1[*n]) = (t.clone(), t);
            let typed: Vec<DefCheck> = read.iter().zip(&found).map(|(d, (params, written))| DefCheck { params, written, ..*d }).collect();
            let mut t = Solver::new(scope.roles.clone());
            let mut with = group(&mut t, &typed);
            with.solved(&mut t, scope).is_ok() || with.failed != j.failed
        });
        said.map_or(e, |at| b.said(&j.own, *at))
    });
    let r = f(&s, &mut j, r);
    scope.done(s);
    r
}
