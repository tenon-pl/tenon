//! What is left once every constraint was read: to solve them, and to say what the signatures are and
//! what the calls need of the implementations.

use crate::error::CheckError;
use super::faults::Faults;
use super::typed::Typed;
use super::check::DefTypes;
use super::*;
use crate::sema::core::draft::Draft;
use crate::sema::check::Dropped;
use crate::sema::solve::{Roles, Written};
use crate::types::traits::{FREE, Ob, Want, Who};
use std::borrow::Cow;
use std::rc::Rc;

type Called = (Arc<crate::sema::ast::RoleCall>, bool);

/// The definitions the constraints choose from, with the places of those of `Roles` in them.
pub(super) struct Scope {
    pub(super) defs: Arc<[crate::sema::roles::Counted]>,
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
        let same = |s: &Rc<Scope>| s.defs.len() == defs.len() && s.defs.iter().zip(defs.iter()).all(|(a, b)| Arc::ptr_eq(a, b) && a.near == b.near);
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
    /// Writes to the call of each field whose type the check told the type found, for printing.
    pub(super) fn note_fields(&self) {
        self.fields_found.iter().for_each(|(cell, t)| cell.set_field(*t));
    }

    /// Solves the constraints `s` read: the first thing wrong in the text.
    pub(super) fn solved(&mut self, s: &mut Solver, roles: &Scope) -> Result<(), CheckError> {
        let all = s.solve(self).err().unwrap_or_default();
        let mut faults = Faults::new(self, s, roles);
        let (e, undecided, by_text, failed) = (faults.first(&all), faults.undecided, faults.by_text, faults.failed);
        (self.by_text, self.failed) = (by_text, failed);
        let Some(e) = e else { return Ok(()) };
        Err(match undecided {
            Some(u) if self.function_as_value(s, u.id, u.place) => CheckError::about(e.place(), u.said),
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
    /// them; of the top level, those of the value it leaves where they stay open (`typed`).
    pub(super) fn order(&self, s: &Solver, k: usize) -> Vec<T> {
        let all: Vec<T> = match self.own.get(k) {
            Some(o) => o.params.iter().copied().chain(o.last).chain([o.result]).collect(),
            None => self.left.filter(|_| self.typed).map(|v| v.ty).into_iter().collect(),
        };
        let mut out = Vec::new();
        s.types.variables(&all, &mut out);
        out
    }

    /// What `need` asks, in the variables of the signature, the first `n` of `w`.
    pub(super) fn obligation(&self, s: &Solver, w: &mut Written, n: u32, need: &Need, written: Option<&crate::parse::source::Written>) -> Ob {
        let mut at = |t: T| w.ty(t).map_vars(&mut |v| Ty::Var(if v < n { v } else { FREE + v }));
        let mut all = |ts: &[T]| ts.iter().map(|t| at(*t)).collect::<Arc<[Ty]>>();
        let (want, args, who) = match need {
            Need::Trait(t, of, who) => (Want::Trait(t.clone()), all(&[*of]), *who),
            Need::Compare(of, who) => (Want::Compare, all(&[*of]), *who),
            Need::Def(c, vars) => (Want::Def(c.def.wheres.alone()), all(vars), c.def.full()),
            Need::Own(j) => (Want::Def(self.own[*j].def.wheres.alone()), all(&self.order(s, *j)), self.own[*j].full),
            Need::Role(d, vars) => (Want::Def(d.role.as_ref().expect("a role definition").wheres.alone()), all(vars), d.full()),
        };
        Ob { want, args, who: Who::named(who), at: written.cloned() }
    }

    /// What the body of the function `k` of the group, or the top level, needs of the
    /// implementations, in the variables of its signature.
    pub(super) fn obligations(&self, s: &Solver, k: usize) -> Vec<Ob> {
        let order = self.order(s, k);
        let mut w = s.written(0);
        order.iter().for_each(|t| _ = w.ty(*t));
        self.codes[k].asked.iter().map(|n| self.obligation(s, &mut w, order.len() as u32, &self.needs[*n].1, self.needs[*n].2)).collect()
    }

    /// The type of the value the top level leaves and the constraints its variables need, written
    /// as a signature writes them (`typed`).
    pub(super) fn typed(&self, s: &Solver) -> Result<Option<(Ty, crate::types::traits::Wheres)>, CheckError> {
        let Some(v) = self.left else { return Ok(None) };
        let mut w = s.written(0);
        self.order(s, 0).iter().for_each(|t| _ = w.ty(*t));
        Ok(Some((w.ty(v.ty), crate::types::traits::wheres(&self.obligations(s, 0))?)))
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
        if !functions.is_empty() || self.picked.iter().any(|i| (first..end).contains(i)) {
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
                    Pipe::Var(x, _) => m.reads.any() || written_for(def, x) == Some(None),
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

/// The types and the bodies of the functions `read`, which are the same once the types found for their
/// parameters are written: else an error.
pub(super) fn checked(scope: &Scope, read: &[DefCheck]) -> Result<Vec<(DefTypes, Draft)>, CheckError> {
    let mut s = scope.solver();
    let mut j = group(&mut s, read);
    let r = j.solved(&mut s, scope).map_err(|e| {
        let Some(b) = j.by_text.take() else { return e };
        let mut found: Vec<_> = read.iter().map(|d| (d.params.to_vec(), d.written.to_vec())).collect();
        let mut types = vec![None; read.len()];
        for (k, n) in &b.found {
            let t = types[*k].get_or_insert_with(|| j.written(&s, *k))[*n].clone();
            (found[*k].0[*n], found[*k].1[*n]) = (t.clone(), t);
        }
        let typed: Vec<DefCheck> = read.iter().zip(&found).map(|(d, (params, written))| DefCheck { params, written, ..*d }).collect();
        let mut t = scope.solver();
        let mut with = group(&mut t, &typed);
        let fixed = with.solved(&mut t, scope).is_ok() || with.failed != j.failed;
        drop(with);
        scope.done(t);
        if fixed { CheckError::about(b.at.as_ref(), b.said(&j.own, b.named)) } else { e }
    });
    let r = r.and_then(|()| {
        let may = j.may_change(&mut s);
        let found = j.found(&s, scope);
        if may || cfg!(debug_assertions) {
            let same = Typed::new(scope, read, &j, &s, &found).check();
            debug_assert!(may || same.is_ok(), "`may_change` passes over this: {same:?}");
            same?;
        }
        j.note_fields();
        Ok(found)
    });
    scope.done(s);
    r
}
