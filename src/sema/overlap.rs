//! The check that the `@junction` definitions, and the `@convert` ones, that count in a module leave no
//! types where two of them match, neither is more specific and neither is nearer (`docs/functions.md` 10).

use crate::error::CheckError;
use super::defs::{Def, Role};
use super::roles::{Counted, instance_of};
use super::solve::meet;
use crate::sym::Sym;
use crate::types::Ty;
use std::sync::Arc;

/// An error where two definitions of one role that count in one module of the program match types in common and
/// no third one there is exactly what they meet at, unless one of them is more specific than the other or
/// nearer (`Near`); also where two as near match the same types. A later definition of a name replaces the earlier one.
pub(crate) fn check(defs: &[Arc<Def>]) -> Result<(), CheckError> {
    let all: Vec<&Arc<Def>> = defs.iter().filter(|d| d.role.is_some()).collect();
    if all.len() < 2 {
        return Ok(());
    }
    let modules: Vec<Sym> = crate::parse::names::with(|s| s.loaded.iter().map(|(m, ..)| *m).chain([s.own]).collect());
    for m in modules {
        let here = super::roles::applying(defs, m);
        for role in [Role::Junction, Role::Convert] {
            let of = |d: &&Arc<Def>| here.iter().find(|e| Arc::ptr_eq(d, e)).filter(|_| d.role.as_ref().is_some_and(|r| r.role == role));
            check_role(role, m, &all.iter().filter_map(of).collect::<Vec<_>>())?;
        }
    }
    Ok(())
}

/// `check` of the definitions `defs` of `role` that count in `module`.
fn check_role(role: Role, module: Sym, defs: &[&Counted]) -> Result<(), CheckError> {
    let ds: Vec<(&Def, Ty)> = defs.iter().map(|d| (&*d.def, pair(d.role.as_ref().expect("a role definition").pattern()))).collect();
    for (i, (a, pa)) in ds.iter().enumerate() {
        for (_, (b, pb)) in defs.iter().zip(&ds).skip(i + 1).filter(|(d, _)| d.near == defs[i].near) {
            let Some(m) = meet(pa, pb) else { continue };
            let full = |d: &Def| crate::parse::names::with(|s| s.shown_full_role(d.full(), |m| defs.iter().any(|e| e.name == d.name && e.module == m)));
            let name = |d: &Def| if a.module == b.module { d.shown() } else { full(d) };
            let both = || format!("{} {} and {}", role.attr(), name(a), name(b));
            let mut closed: Vec<String> = [a, b].iter().filter(|d| d.module != module).map(|d| format!("(import @qualified {})", d.module)).collect();
            closed.dedup();
            let or = if closed.is_empty() { String::new() } else { format!(", or write {} in {module}", closed.join(" or ")) };
            let at = |e: String| CheckError::from(e).at(b.at.as_ref());
            if variant(pa, pb) {
                return Err(at(format!("{} both {}; keep one{or}", both(), matched(role, pa))));
            }
            if variant(&m, pa) || variant(&m, pb) || ds.iter().any(|(_, pc)| variant(&m, pc)) {
                continue;
            }
            let (m, one) = (matched(role, &m), role.attr());
            let e = format!("{} both {m}, and neither is more specific", both());
            return Err(at(format!("{e}: define a {one} for that{or}")));
        }
    }
    Ok(())
}

fn pair((x, y): (Ty, Ty)) -> Ty {
    Ty::Tuple(crate::types::Tys::from([x, y]))
}

/// Whether `a` and `b` are the same type up to the names of their variables.
fn variant(a: &Ty, b: &Ty) -> bool {
    instance_of(a, b) && instance_of(b, a)
}

/// What a definition of `role` matching the pair `p` matches: `take a step S on G`,
/// `convert G to T`.
fn matched(role: Role, p: &Ty) -> String {
    let Some([x, y]) = p.positions().and_then(|ts| <&[Ty; 2]>::try_from(ts).ok()) else {
        unreachable!("a pair")
    };
    let names = &mut crate::types::Letters::default();
    let x = x.shown(names);
    match role {
        Role::Junction => format!("take a step {} on {x}", y.shown(names)),
        Role::Convert => format!("convert {x} to {}", y.shown(names)),
    }
}
