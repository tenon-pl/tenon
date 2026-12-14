//! The `@junction` and `@convert` definitions: those that apply in a module (`docs/modules.md` 3),
//! which the solver chooses from (`solve::Roles`), and how a run calls one (`core::Callee::Join`).

use super::ast::RoleCall;
use super::defs::{Def, Role};
use crate::types::Ty;
use std::cell::RefCell;
use std::sync::Arc;

thread_local! {
    /// The `@junction` and `@convert` definitions the check under way chooses from (`scope`).
    static ROLES: RefCell<Arc<[Arc<Def>]>> = RefCell::new(Arc::from([]));
}

/// `f` with the definitions of `defs` that apply in the module of the text read
/// (`Space::read_by`) those its checks choose from.
pub(crate) fn scope<'d, R>(defs: impl Iterator<Item = &'d Arc<Def>>, f: impl FnOnce() -> R) -> R {
    let roles = apply_in(defs, None);
    let outer = ROLES.with(|r| std::mem::replace(&mut *r.borrow_mut(), roles));
    let out = f();
    ROLES.with(|r| *r.borrow_mut() = outer);
    out
}

/// The definitions of `defs` that apply in `module`.
#[cfg(debug_assertions)]
pub(crate) fn applying(defs: &[Arc<Def>], module: crate::sym::Sym) -> Arc<[Arc<Def>]> {
    apply_in(defs.iter(), Some(module))
}

/// The definitions of `defs` that apply in `module`, else in that of the text read.
fn apply_in<'d>(defs: impl Iterator<Item = &'d Arc<Def>>, module: Option<crate::sym::Sym>) -> Arc<[Arc<Def>]> {
    let mut roles: Vec<Arc<Def>> = Vec::new();
    crate::parse::names::with(|s| {
        let read = s.read_by(module.unwrap_or(s.own));
        for d in defs.filter(|d| d.role.is_some() && read.contains(&d.module)) {
            roles.retain(|e| e.module != d.module || e.name != d.name);
            roles.push(d.clone());
        }
    });
    roles.sort_by(|a, b| (a.module.as_str(), a.name.as_str()).cmp(&(b.module.as_str(), b.name.as_str())));
    Arc::from(roles)
}

/// The definitions the check under way chooses from.
pub(crate) fn roles() -> Arc<[Arc<Def>]> {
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
    let (Some(step), Some(x)) = (d.params.first(), d.params.get(1)) else { return false };
    let named = |p: &Pipe, n: &str| matches!(p, Pipe::Var(Slot::Param(_, m, _) | Slot::Local(m, _)) if m == n);
    let body = match &*d.body {
        Pipe::Seq(ps) if ps.len() == 1 => &ps[0],
        body => body,
    };
    match body {
        Pipe::Apply(a) => match &a.head {
            super::ast::Head::Value(f, args) => {
                let one = matches!(&args[..], [(v, _)] if named(v, &x.name));
                a.holes.is_empty() && named(f, &step.name) && one
            }
            _ => false,
        },
        _ => false,
    }
}

/// The built-in the body of `run`, a role definition's function, is one call of, its arguments
/// its parameters in order and none of them converted; a run calls it in place of the body.
fn direct(run: &Def) -> Option<crate::host::builtins::BuiltinRef> {
    use super::core::{Callee, Kind};
    let draft = run.wheres.2.get()?;
    let mut t = &draft.body;
    while let Kind::Scope(b) = &t.kind {
        t = b;
    }
    let Kind::Call(c) = &t.kind else { return None };
    let Callee::Builtin(b) = &c.callee else { return None };
    let reads = c.args.len() == draft.params.len() && c.args.iter().zip(&draft.params).all(|(a, p)| matches!(a.kind, Kind::Var(v) if v == *p));
    let shape = b.sig.last.is_some() && b.sig.params.len() + 1 == c.args.len();
    (reads && shape && !b.constrained && c.dicts.is_empty()).then(|| b.clone())
}

/// How a run calls the role definition `d` where its constraints need no dictionaries: one
/// while any cell holds it.
pub(crate) fn shared(d: &Arc<Def>) -> Arc<RoleCall> {
    let r = d.role.as_ref().expect("a role definition");
    let mut held = r.shared.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = held.upgrade() {
        return c;
    }
    let c = made(d, super::ast::Cell::new());
    *held = Arc::downgrade(&c);
    c
}

/// How a run calls the role definition `d`, the dictionaries of its constraints in `cell`.
pub(crate) fn made(d: &Arc<Def>, cell: super::ast::Cell) -> Arc<RoleCall> {
    use super::ast::{Args, Pipe, Slot};
    let r = d.role.as_ref().expect("a role definition");
    let list = match r.role {
        Role::Junction => vec![Pipe::Var(Slot::Given(0))],
        Role::Convert => Vec::new(),
    };
    let args = Args::with_cell(list, cell);
    let call = super::defs::Call::new(&r.run);
    crate::interp::live::made(crate::interp::live::Kind::RoleCall);
    Arc::new(super::ast::RoleCall { def: d.clone(), call: Arc::new(call), args, direct: direct(&r.run) })
}
