//! Whether a call of a function may read a global variable, for the reads lowering takes out of
//! their variable (`ir::take`); and the global variables that top-level steps use before they are defined.

use super::draft::{Draft, TopDraft};
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::parse::source::Written;
use crate::sema::ast::Pipe;
use crate::sema::judge::nodes;
use crate::sema::program::Compiled;
use crate::types::traits::{ImplDef, Method, Ob, used_by};

/// What the body of a function does itself: whether it reads a global variable or runs code it
/// cannot name, the global variables it reads and those it assigns, and the functions it calls by name.
#[derive(Default)]
pub(crate) struct Reads {
    any: bool,
    globals: Vec<(usize, Use)>,
    calls: Vec<Arc<Def>>,
    /// Of each of `calls`, whether it is a `@junction` or a `@convert`, which no name calls, and the node it
    /// is written as.
    sites: Vec<(bool, Option<u32>)>,
    /// The places in `needs` of the draft of what its calls need.
    needs: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Use {
    Read,
    Assign,
}

/// The functions called keep reads of their own.
impl Drop for Reads {
    fn drop(&mut self) {
        crate::interp::eval::drop_deep(&mut self.calls, Vec::new);
    }
}

impl Reads {
    fn of(draft: &Draft) -> Reads {
        let mut r = Reads::default();
        r.term(&mut draft.body.term(&draft.types));
        r
    }

    /// Code it cannot name: a function value applied, one passed that is not written there, or a
    /// method of a trait whose methods are not all `@pure`.
    fn term(&mut self, t: &mut Term) {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        match &t.kind {
            Kind::Global(i) => {
                self.any = true;
                self.globals.push((*i, Use::Read));
            }
            Kind::Apply(..) => self.any = true,
            Kind::Block(ss, _) => self.globals.extend(ss.iter().filter_map(|s| if let Stmt::Global(i, _) = s { Some((*i, Use::Assign)) } else { None })),
            Kind::Call(c) => {
                self.needs.extend(c.dicts.iter().filter_map(|d| if let DictSrc::Slot(k) = d { Some(*k) } else { None }));
                self.any |= c.args.iter().any(|a| matches!(a.ty, Ty::Fn(..)) && !matches!(a.kind, Kind::Fn(_)));
                match &c.callee {
                    Callee::Def(d) => self.call(d, false, t.from),
                    Callee::Builtin(b) => self.any |= !b.sig.wheres.iter().all(|(_, tr)| crate::ir::pure_trait(tr.full_name())),
                    Callee::Join(r, _) | Callee::Convert(r) => self.call(&r.call.def, true, t.from),
                    Callee::Same(_) => {}
                    Callee::Inline(_) => self.any = true,
                }
            }
            _ => {}
        }
        uses::parts(&mut t.kind, &mut |t| self.term(t));
    }

    fn call(&mut self, d: &Arc<Def>, role: bool, from: Option<u32>) {
        self.calls.push(d.clone());
        self.sites.push((role, from));
    }
}

/// The definition a call of `d` runs in the program whose functions are `defs`.
fn now(defs: &[Arc<Def>], d: &Arc<Def>) -> Arc<Def> {
    match d.open && d.inline {
        true => d.real.get().unwrap_or(d).clone(),
        false => defs.get(d.slot.filter(|_| d.late()).unwrap_or(usize::MAX)).filter(|l| l.name == d.name && l.module == d.module).unwrap_or(d).clone(),
    }
}

/// Whether a call of `d`, in the program whose functions are `defs`, may read a global variable:
/// its body or that of a function it calls does (`Reads`), each call running the definition now
/// in its place.
pub(crate) fn may_read(defs: &[Arc<Def>], d: &Arc<Def>) -> bool {
    let mut seen = rustc_hash::FxHashSet::default();
    let mut left = vec![d.clone()];
    while let Some(d) = left.pop() {
        let d = now(defs, &d);
        if !seen.insert(Arc::as_ptr(&d) as usize) {
            continue;
        }
        let Some(draft) = d.wheres.1.get() else { return true };
        let r = draft.reads.get_or_init(|| Reads::of(draft));
        if r.any {
            return true;
        }
        left.extend(r.calls.iter().cloned());
    }
    false
}

/// What the steps of `Early` run.
enum Runs {
    Def(Arc<Def>),
    Impl(Arc<ImplDef>),
}

/// The search for the global variables that steps use before they are defined, by the implementations their
/// calls need and the `@junction`s and `@convert`s taken there, which no name in the text tells
/// (`source::order` finds the others). The steps are asked for in the order they run, so what an earlier one
/// used well a later one does too.
pub(crate) struct Early<'c> {
    c: &'c Compiled,
    drafts: Vec<Arc<TopDraft>>,
    items: FastMap<usize, (usize, usize)>,
    /// What was met, by its address and whether by such an implementation, `@junction` or `@convert`.
    seen: rustc_hash::FxHashSet<(usize, bool)>,
}

/// A use of a global variable: its place, how, and where what uses it is called.
pub(crate) type Found = (usize, Use, Option<Written>);

impl<'c> Early<'c> {
    pub(crate) fn new(c: &'c Compiled) -> Early<'c> {
        let drafts = c.drafts.all();
        let items = drafts.iter().enumerate().flat_map(|(k, d)| d.items.iter().enumerate().map(move |(i, t)| (t.at, (k, i)))).collect();
        Early { c, drafts, items, seen: Default::default() }
    }

    /// The first use, by the step `p`, of a global variable that `late` says is not defined yet.
    pub(crate) fn find(&mut self, p: &Arc<Pipe>, late: &dyn std::ops::Fn(usize) -> bool) -> Option<Found> {
        let (k, i) = *self.items.get(&(Arc::as_ptr(p) as usize))?;
        let d = self.drafts[k].clone();
        let item = &d.items[i];
        let mut r = Reads::default();
        r.term(&mut item.stmts.term(&d.types));
        let nodes = nodes(p);
        let at = |from: Option<u32>| from.and_then(|n| nodes.get((n - item.first) as usize)).and_then(|p| p.at().cloned());
        for (d, (role, from)) in r.calls.iter().zip(&r.sites) {
            if let Some((g, how)) = self.run(Runs::Def(d.clone()), *role, late) {
                return Some((g, how, at(*from)));
            }
        }
        // Not all needs of the draft: the program's value is written once all has run.
        r.needs.iter().find_map(|k| {
            let ob = &d.needs[*k as usize];
            impls(ob).find_map(|(i, by)| self.run(i, by, late)).map(|(g, how)| (g, how, ob.at.clone()))
        })
    }

    fn run(&mut self, first: Runs, by: bool, late: &dyn std::ops::Fn(usize) -> bool) -> Option<(usize, Use)> {
        let mut left = vec![(first, by)];
        while let Some((r, by)) = left.pop() {
            match r {
                Runs::Def(d) => {
                    let d = now(&self.c.defs, &d);
                    if !self.seen.insert((Arc::as_ptr(&d) as usize, by)) {
                        continue;
                    }
                    let Some(draft) = d.wheres.1.get() else { continue };
                    let r = draft.reads.get_or_init(|| Reads::of(draft));
                    if let Some(found) = r.globals.iter().find(|(g, _)| by && late(*g)) {
                        return Some(*found);
                    }
                    left.extend(r.calls.iter().zip(&r.sites).map(|(d, (role, _))| (Runs::Def(d.clone()), by || *role)));
                    left.extend(draft.needs.iter().flat_map(impls));
                }
                Runs::Impl(i) => {
                    if i.in_rust() || !self.seen.insert((Arc::as_ptr(&i) as usize, by)) {
                        continue;
                    }
                    left.extend(i.carried().into_iter().map(|i| (Runs::Impl(i), true)));
                    left.extend(i.methods().iter().filter_map(|m| if let Method::Def { def, .. } = m { Some((Runs::Def(def.clone()), true)) } else { None }));
                }
            }
        }
        None
    }
}

/// The implementations `ob` takes.
fn impls(ob: &Ob) -> impl Iterator<Item = (Runs, bool)> + use<> {
    let mut out = Vec::new();
    used_by(ob, &mut out);
    out.into_iter().map(|i| (Runs::Impl(i), true))
}
