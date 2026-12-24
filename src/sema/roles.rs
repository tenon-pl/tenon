//! The `@junction` and `@convert` definitions: those that count in a module (`docs/modules.md` 3),
//! which the solver chooses from (`solve::Roles`), and how a run calls one (`core::Callee::Join`).

use super::ast::RoleCall;
use super::defs::Def;
use crate::error::CheckError;
use crate::parse::names::{self, Space};
use crate::sym::Sym;
use crate::types::Ty;
use std::cell::RefCell;
use std::sync::Arc;

/// Where a definition that counts in a module comes from; of two that fit a site alike, the first here is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Near {
    Own,
    /// Of a module its text opens by an import.
    Imported,
    /// Of a module every program opens.
    Every,
}

/// A `@junction` or `@convert` definition that counts in a module.
#[derive(Clone)]
pub(crate) struct Counted {
    pub(crate) def: Arc<Def>,
    pub(crate) near: Near,
}

impl std::ops::Deref for Counted {
    type Target = Arc<Def>;
    fn deref(&self) -> &Arc<Def> {
        &self.def
    }
}

impl AsRef<Def> for Counted {
    fn as_ref(&self) -> &Def {
        &self.def
    }
}

thread_local! {
    /// The `@junction` and `@convert` definitions the check under way chooses from (`scope`).
    static ROLES: RefCell<Arc<[Counted]>> = RefCell::new(Arc::from([]));
}

/// `f` with `roles` those its checks choose from.
fn choosing<R>(roles: Arc<[Counted]>, f: impl FnOnce() -> R) -> R {
    struct Back(Arc<[Counted]>);
    impl Drop for Back {
        fn drop(&mut self) {
            ROLES.with(|r| std::mem::swap(&mut *r.borrow_mut(), &mut self.0));
        }
    }
    let _back = Back(ROLES.replace(roles));
    f()
}

/// `f` with the definitions of `defs` that count in the module of the text read those its checks choose from.
pub(crate) fn scope<'d, R>(defs: impl Iterator<Item = &'d Arc<Def>>, f: impl FnOnce() -> R) -> R {
    choosing(names::with(|s| InModule::of(s, s.own, defs)).count.into(), f)
}

/// `scope`; the error of `f` also tells which definitions that do not count there would fit, found by `f`
/// again with them. `in_order`: what `f` checks stands in the text in the order it is checked.
pub(crate) fn told<'d, R>(defs: impl Iterator<Item = &'d Arc<Def>>, in_order: bool, mut f: impl FnMut() -> Result<R, CheckError>) -> Result<R, CheckError> {
    let all = names::with(|s| InModule::of(s, s.own, defs));
    let e = match choosing(all.count.clone().into(), &mut f) {
        Err(e) if !all.others.is_empty() => e,
        r => return r,
    };
    let mut mends = |with: &[Arc<Def>]| {
        let with = with.iter().map(|d| Counted { def: d.clone(), near: Near::Imported });
        let roles = sorted(all.count.iter().cloned().chain(with).collect());
        match choosing(roles.into(), &mut f) {
            Ok(_) => true,
            Err(again) => in_order && follows(&again, &e),
        }
    };
    match all.mending(&mut mends) {
        Some(with) => Err(e.map(|e| format!("{e}; {}", names::with(|s| why_not(s, &with))))),
        None => Err(e),
    }
}

/// Whether the part of the text `again` is about stands after that of `e`.
fn follows(again: &CheckError, e: &CheckError) -> bool {
    match (again.place().map(|w| w.parts()), e.place().map(|w| w.parts())) {
        (Some((a, from, _)), Some((b, _, to))) => std::ptr::eq(a.as_ptr(), b.as_ptr()) && from >= to,
        _ => false,
    }
}

/// The definitions a module may be meant to choose from.
struct InModule {
    count: Vec<Counted>,
    /// Those of the modules it reads, directly or through others, that do not count in it.
    others: Vec<Arc<Def>>,
}

impl InModule {
    /// Those of `defs` for the module `m`, the last of each name.
    fn of<'d>(s: &Space, m: Sym, defs: impl Iterator<Item = &'d Arc<Def>>) -> InModule {
        let mut all: Vec<Arc<Def>> = Vec::new();
        for d in defs.filter(|d| d.role.is_some()) {
            all.retain(|e| e.module != d.module || e.name != d.name);
            all.push(d.clone());
        }
        if all.is_empty() {
            return InModule { count: Vec::new(), others: Vec::new() };
        }
        let (opened, read) = (s.opened_by(m), s.read_by(m));
        all.retain(|d| read.contains(&d.module));
        let (count, others): (Vec<_>, Vec<_>) = sorted(all).into_iter().partition(|d| d.module == m || exported(d) && opened.contains(&d.module));
        let near = |o: Sym| match () {
            _ if o == m => Near::Own,
            _ if s.imports(m, o) => Near::Imported,
            _ => Near::Every,
        };
        InModule { count: count.into_iter().map(|def| Counted { near: near(def.module), def }).collect(), others }
    }

    /// The fewest of `others` found with which `mends` holds: one alone, else those needed of one module, else of all.
    fn mending(&self, mends: &mut dyn FnMut(&[Arc<Def>]) -> bool) -> Option<Vec<Arc<Def>>> {
        let each = self.others.chunks(1);
        let modules = self.others.chunk_by(|a, b| a.module == b.module).chain([&self.others[..]]).filter(|g| g.len() > 1);
        let mut with = each.chain(modules).find(|g| mends(g))?.to_vec();
        for k in (0..with.len()).rev().filter(|_| with.len() > 1).collect::<Vec<_>>() {
            let one = with.remove(k);
            if with.is_empty() || !mends(&with) {
                with.insert(k, one);
            }
        }
        Some(with)
    }
}

fn exported(d: &Def) -> bool {
    d.role.as_ref().is_some_and(|r| r.export)
}

fn sorted<D: AsRef<Def>>(mut roles: Vec<D>) -> Vec<D> {
    let key = |d: &D| (d.as_ref().module.as_str(), d.as_ref().name.as_str());
    roles.sort_by(|a, b| key(a).cmp(&key(b)));
    roles
}

/// That the definitions `with` would fit in the module read, why they do not count there and what to write.
fn why_not(s: &Space, with: &[Arc<Def>]) -> String {
    let full = |d: &Arc<Def>| s.shown_full_role(d.full(), |m| with.iter().any(|e| e.name == d.name && e.module == m));
    let role = |d: &Arc<Def>| format!("{} {}", d.role.as_ref().expect("a role definition").role.attr(), full(d));
    let opened = s.opened_by(s.own);
    let mut whys: Vec<String> = Vec::new();
    for of in with.chunk_by(|a, b| a.module == b.module) {
        let m = of[0].module;
        let hidden: Vec<String> = of.iter().filter(|d| !exported(d)).map(full).collect();
        match hidden.len() {
            0 => {}
            1 if with.len() == 1 => whys.push(format!("{m} does not export it: write @export on it")),
            n if n == with.len() => whys.push(format!("{m} does not export them: write @export on each")),
            _ => whys.push(format!("{m} does not export {0}: write @export on {0}", hidden.join(" and "))),
        }
        if !opened.contains(&m) {
            let how = if s.reads.contains(&(s.own, m)) { "only with @qualified" } else { "only by other modules" };
            whys.push(format!("{m} is imported {how}: write (import {m})"));
        }
    }
    let names: Vec<String> = with.iter().map(role).collect();
    let together = if with.len() == 1 { "" } else { " together" };
    format!("{} would fit{together}, but {}", names.join(" and "), whys.join(", and "))
}

/// How many of `defs` count in the module of the text read.
pub(crate) fn counting<'d>(defs: impl Iterator<Item = &'d Arc<Def>>) -> usize {
    names::with(|s| InModule::of(s, s.own, defs)).count.len()
}

/// The definitions of `defs` that count in `module`.
pub(crate) fn applying(defs: &[Arc<Def>], module: Sym) -> Arc<[Counted]> {
    names::with(|s| InModule::of(s, module, defs.iter())).count.into()
}

/// The definitions the check under way chooses from.
pub(crate) fn roles() -> Arc<[Counted]> {
    ROLES.with(|r| r.borrow().clone())
}

/// Whether the pattern `a` is an instance of `b`.
pub(crate) fn instance_of(a: &Ty, b: &Ty) -> bool {
    crate::types::traits::matches(b, a, &mut vec![None; b.var_count() as usize])
}

/// Whether `a` and `b` have one outermost constructor, so that no `@convert` is between them.
pub(crate) fn same_constructor(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Foreign(e, _), Ty::Foreign(f, _)) => e == f,
        (Ty::Sum(x) | Ty::Rec(x), Ty::Sum(y) | Ty::Rec(y)) => x.same_def(y),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => xs.len() == ys.len(),
        _ => false,
    }
}

/// Whether the body of the junction `d` is its step applied to the value that flows: a run
/// applies the step itself.
pub(crate) fn applies(d: &Def) -> bool {
    use super::ast::{Pipe, Slot};
    let Some(x) = d.params.get(1) else { return false };
    let named = |p: &Pipe, n: &str| matches!(p, Pipe::Var(Slot::Param(_, m, _) | Slot::Local(m, _), _) if m == n);
    let body = match &*d.body {
        Pipe::Seq(ps) if ps.len() == 1 => &ps[0],
        body => body,
    };
    match body {
        Pipe::Apply(Slot::Param(0, ..), args) => matches!(&args[..], [v] if named(v, &x.name)),
        _ => false,
    }
}

/// The built-in the body of `run`, a role definition's function, is one call of, its arguments
/// its parameters in order and none of them converted, run by its code; a run calls it in place of the body.
fn direct(run: &Def) -> Option<crate::host::builtins::BuiltinRef> {
    use super::core::{Callee, Kind};
    let draft = run.wheres.1.get()?;
    let body = draft.body.term(&draft.types);
    let mut t = &body;
    while let Kind::Scope(b) = &t.kind {
        t = b;
    }
    let Kind::Call(c) = &t.kind else { return None };
    let Callee::Builtin(b) = &c.callee else { return None };
    let reads = c.args.len() == draft.params.len() && c.args.iter().zip(&draft.params).all(|(a, p)| matches!(a.kind, Kind::Var(v) if v == *p));
    let shape = b.sig.last.is_some() && b.sig.params.len() + 1 == c.args.len();
    let code = matches!(b.imp, crate::host::builtins::Impl::Native(_) | crate::host::builtins::Impl::Declared);
    (reads && shape && code && !b.constrained && c.dicts.is_empty()).then(|| b.clone())
}

/// How a run calls the role definition `d`: one while any cell holds it.
pub(crate) fn shared(d: &Arc<Def>) -> Arc<RoleCall> {
    let r = d.role.as_ref().expect("a role definition");
    let mut held = r.shared.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = held.upgrade() {
        return c;
    }
    let call = super::defs::Call::new(&r.run);
    crate::interp::live::made(crate::interp::live::Kind::RoleCall);
    let c = Arc::new(super::ast::RoleCall { def: d.clone(), call: Arc::new(call), direct: direct(&r.run) });
    *held = Arc::downgrade(&c);
    c
}
