//! The large types of a thread, each kept once, so that equal ones are told by their place and not by
//! a walk of each.

use super::{Sum, Ty, Tys, TysData};
use crate::hash::FastMap;
use std::cell::RefCell;
use std::sync::{Arc, Weak};

/// The size from which a type is kept once; two smaller ones are compared in no more steps.
pub(super) const SIZE: u32 = if cfg!(test) { 4 } else { 64 };

/// Those made, by their hash, as long as anything else holds them.
struct Made<X> {
    all: FastMap<u64, Weak<X>>,
    /// The number of them at which those let go are taken out.
    full: usize,
}

impl<X> Made<X> {
    fn one(&mut self, hash: u64, x: X, same: fn(&X, &X) -> bool) -> Arc<X> {
        if let Some(o) = self.all.get(&hash).and_then(Weak::upgrade)
            && same(&o, &x)
        {
            return o;
        }
        if self.all.len() >= self.full {
            self.all.retain(|_, o| o.strong_count() > 0);
            self.full = 1024.max(2 * self.all.len());
        }
        let x = Arc::new(x);
        self.all.insert(hash, Arc::downgrade(&x));
        x
    }
}

impl<X> Default for Made<X> {
    fn default() -> Self {
        Made { all: FastMap::default(), full: 1024 }
    }
}

thread_local! {
    static LISTS: RefCell<Made<TysData>> = RefCell::default();
    static SUMS: RefCell<Made<Sum>> = RefCell::default();
}

#[cold]
pub(super) fn list(x: TysData) -> Arc<TysData> {
    LISTS.with_borrow_mut(|m| m.one(x.hash, x, |a, b| all(a.items.all(), b.items.all())))
}

#[cold]
pub(super) fn sum(x: Sum) -> Arc<Sum> {
    SUMS.with_borrow_mut(|m| m.one(x.hash, x, same_sum))
}

/// Whether `a` and `b` are the same type, the tags of their sums too, which `==` takes from the name of
/// the definition; large ones in them only where they are kept once.
fn same(a: &Ty, b: &Ty) -> bool {
    let lists = |a: &Tys, b: &Tys| a.place() == b.place() || a.size() < SIZE && all(a, b);
    match (a, b) {
        (Ty::Foreign(e, ts), Ty::Foreign(f, us)) => e == f && lists(ts, us),
        (Ty::Tuple(ts), Ty::Tuple(us)) => lists(ts, us),
        (Ty::Fn(ps, r), Ty::Fn(qs, s)) => lists(ps, qs) && lists(&r.0, &s.0),
        (Ty::Sum(s), Ty::Sum(t)) | (Ty::Rec(s), Ty::Rec(t)) => Arc::ptr_eq(s, t) || s.size < SIZE && same_sum(s, t),
        (Ty::Sum(_) | Ty::Rec(_), _) => false,
        _ => a == b,
    }
}

fn all(a: &[Ty], b: &[Ty]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

fn same_sum(a: &Sum, b: &Sum) -> bool {
    let tag = |((m, s), (n, t)): (&(_, Option<Ty>), &(_, Option<Ty>))| m == n && match (s, t) {
        (Some(s), Some(t)) => same(s, t),
        _ => s.is_none() && t.is_none(),
    };
    a.def == b.def && all(&a.args, &b.args) && a.tags.len() == b.tags.len() && a.tags.iter().zip(b.tags.iter()).all(tag)
}

/// Whether types are the same, the tags of their sums too, whatever their size: each pair of sums is
/// compared once.
#[derive(Default)]
pub(crate) struct Alike(rustc_hash::FxHashSet<(usize, usize)>);

impl Alike {
    pub(crate) fn same(&mut self, a: &Ty, b: &Ty) -> bool {
        crate::interp::eval::deep(|| match (a, b) {
            (Ty::Foreign(e, ts), Ty::Foreign(f, us)) => e == f && self.all(ts, us),
            (Ty::Tuple(ts), Ty::Tuple(us)) => self.all(ts, us),
            (Ty::Fn(ps, r), Ty::Fn(qs, s)) => self.all(ps, qs) && self.same(r, s),
            (Ty::Sum(s), Ty::Sum(t)) | (Ty::Rec(s), Ty::Rec(t)) => Arc::ptr_eq(s, t) || self.sums(s, t),
            (Ty::Sum(_) | Ty::Rec(_), _) => false,
            _ => a == b,
        })
    }

    fn sums(&mut self, a: &Arc<Sum>, b: &Arc<Sum>) -> bool {
        let at = (Arc::as_ptr(a) as usize, Arc::as_ptr(b) as usize);
        if self.0.contains(&at) {
            return true;
        }
        let mut tag = |((m, s), (n, t)): (&(_, Option<Ty>), &(_, Option<Ty>))| m == n && match (s, t) {
            (Some(s), Some(t)) => self.same(s, t),
            _ => s.is_none() && t.is_none(),
        };
        let is = a.def == b.def && a.tags.len() == b.tags.len() && a.tags.iter().zip(b.tags.iter()).all(&mut tag) && self.all(&a.args, &b.args);
        if is {
            self.0.insert(at);
        }
        is
    }

    fn all(&mut self, a: &[Ty], b: &[Ty]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.same(a, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sym::{Full, Sym};

    fn pairs(n: usize) -> Tys {
        (0..n).fold(Tys::one(Ty::Var(0)), |t, _| [Ty::Tuple(t.clone()), Ty::Tuple(t)].into())
    }

    #[test]
    fn equal_large_types_are_one() {
        assert_eq!(pairs(60).place(), pairs(60).place());
        assert_ne!(pairs(60), pairs(61));
    }

    #[test]
    fn sums_of_one_name_with_other_tags_are_not_one() {
        let sum = |tag: &str| {
            let args: Arc<[Ty]> = [Ty::Tuple(pairs(3))].into();
            let tags = vec![(Sym::of(tag), Some(args[0].clone()))];
            Sum::new(tags.into(), Full::new(Sym::of("m"), Sym::of("t")), args).shared()
        };
        let (a, b) = (sum("x"), sum("y"));
        assert_eq!(a, b);
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(Arc::ptr_eq(&b, &sum("y")));
        let held = |s: &Arc<Sum>| Tys::from([Ty::Sum(s.clone()), Ty::Nothing]);
        assert_ne!(held(&a).place(), held(&b).place());
    }

    #[test]
    fn types_let_go_are_taken_out() {
        for k in 0..5000 {
            drop(Tys::from(vec![Ty::Var(k); 5]));
        }
        assert!(LISTS.with_borrow(|m| m.all.len()) <= 1024);
    }
}
