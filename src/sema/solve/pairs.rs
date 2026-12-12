//! Questions about two types alone, the type variables of each apart from those of the other.

use super::types::{T, Types};
use super::Roles;
use crate::hash::FastMap;
use crate::types::Ty;

/// `t`, an unknown for each of its type variables.
fn fresh(types: &mut Types, t: &Ty) -> T {
    let mut vars: FastMap<u32, T> = FastMap::default();
    types.of(t, &mut |types, k| *vars.entry(k).or_insert_with(|| types.unknown()))
}

/// Whether the types `a` and `b` can be the same type.
pub(crate) fn unifiable(a: &Ty, b: &Ty) -> bool {
    let mut types = Types::default();
    let (a, b) = (fresh(&mut types, a), fresh(&mut types, b));
    types.unify(a, b).is_ok()
}

/// The most general type both `a` and `b` are instances of; `None` where they do not unify.
pub(crate) fn meet(a: &Ty, b: &Ty) -> Option<Ty> {
    let mut types = Types::default();
    let (a, b) = (fresh(&mut types, a), fresh(&mut types, b));
    types.unify(a, b).ok()?;
    Some(super::Written::new(&types, 0).ty(a))
}

/// Whether a value of type `have` goes where `want` is taken: as it is, through a `@convert` of
/// those the check under way chooses from, or a function of several parameters as the function of
/// their tuple or of the first one.
pub(crate) fn fits(have: &Ty, want: &Ty) -> bool {
    if unifiable(have, want) {
        return true;
    }
    if let (Ty::Fn(..), Ty::Fn(..)) = (have, want) {
        return want.one_param().is_some() && [have.tupled(), have.curried()].iter().flatten().any(|f| unifiable(f, want));
    }
    let mut types = Types::default();
    let (have, want) = (fresh(&mut types, have), fresh(&mut types, want));
    let (roles, ..) = Roles::of(&crate::sema::select::roles());
    !types.alike(have, want) && roles.converts(&mut types, have, want).len() == 1
}
