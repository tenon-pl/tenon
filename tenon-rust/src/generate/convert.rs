//! The conversions between the Rust types compiled code holds values as and those a typed host
//! function takes and gives, where its shapes are known (`HostSig`): the same conversions by
//! carrier as a run in process makes (`tenon_lang::Arg`, `Ret`, `Data`). Where `rt::Pass` or
//! `rt::Back` makes the type it is used; else the conversion is written out by the shape.

use std::any::TypeId;
use tenon_lang::Full;
use tenon_lang::ir::*;
use super::calls::{given, pass};
use super::tuples::{field, joined, spaced, tuple_of};
use super::{Gen, R};

/// Whether compiled code holds a value of `t` as the Rust type of the shape `s`, owned.
pub(super) fn same(s: &Shape, t: &Ty) -> bool {
    match (s, t) {
        (Shape::Any, _) => true,
        (Shape::Word(id, _) | Shape::Float(id, _) | Shape::Str(id, _), _) => holds(t, *id),
        (Shape::Obj(_, _, ss), Ty::Foreign(_, ts)) => !in_rc(t) && ss.iter().zip(ts.iter()).all(|(s, t)| same(s, t)),
        (Shape::Tuple(ss), Ty::Tuple(ts)) => ss.iter().zip(ts.iter()).all(|(s, t)| same(s, t)),
        (Shape::Opt(s), _) => t.opt_of().is_some_and(|t| same(s, t)),
        _ => false,
    }
}

/// Whether the Rust type registered for the foreign type `t` is `id`.
fn holds(t: &Ty, id: TypeId) -> bool {
    matches!(t, Ty::Foreign(e, _) if tenon_lang::installed().rust_type(*e).is_some_and(|r| r.id == id))
}

/// Whether a part `rt::Pass` and `rt::Back` convert, alone or in an option, has the Rust type of
/// `s`: the type itself, an `i64` as `u64`, `usize`, `isize`, `u32` or `bool`, a text, a foreign value
/// into or out of its `Rc`.
fn converts(s: &Shape, t: &Ty) -> bool {
    let cut = [TypeId::of::<u64>(), TypeId::of::<usize>(), TypeId::of::<isize>(), TypeId::of::<u32>(), TypeId::of::<bool>()];
    match s {
        Shape::Word(id, _) => holds(t, *id) || holds(t, TypeId::of::<i64>()) && cut.contains(id),
        Shape::Str(..) => true,
        s => same(s, t),
    }
}

fn passes(s: &Shape, t: &Ty) -> bool {
    let part = |s: &Shape, t: &Ty| match s {
        Shape::Ref(s) => matches!(**s, Shape::Str(..)) || same(s, t),
        s => converts(s, t),
    };
    match (s, t.opt_of()) {
        // An option of a type only the function's other arguments tell fits several conversions.
        (Shape::Opt(s), Some(t)) => part(s, t) && !s.has_any(),
        _ => part(s, t),
    }
}

fn backs(s: &Shape, t: &Ty) -> bool {
    let part = |s: &Shape, t: &Ty| matches!(s, Shape::Obj(_, _, ss) if ss.is_empty()) || converts(s, t);
    match (s, t.opt_of()) {
        (Shape::Opt(s), Some(t)) => part(s, t),
        _ => part(s, t),
    }
}

/// Whether `rt::Out` makes the compiled value of type `t` of one of the shape `s`, a method's
/// result.
pub(super) fn out_makes(s: &Shape, t: &Ty) -> bool {
    !s.library_own() && backs(s, t)
}

/// Whether a value of the shape `s` and type `t` borrows one held in an `Rc`, or an option of
/// one, which `rt::Given` keeps for the call.
pub(super) fn lent_rc(s: &Shape, t: &Ty) -> bool {
    let lent = |s: &Shape, t: &Ty| in_rc(t) && matches!(s, Shape::Ref(s) if matches!(**s, Shape::Obj(..)));
    lent(s, t) || matches!(s, Shape::Opt(s) if t.opt_of().is_some_and(|t| lent(s, t)))
}

/// Whether the parameter of shape `s` takes a value of `t` as compiled code holds it, given up
/// or copied, rather than one made of a reference to it.
pub(super) fn whole(s: &Shape, t: &Ty) -> bool {
    same(s, t) && !passes(s, t) || *s == Shape::Any
}

/// Whether a dictionary of the call tells the type of the part of the option `p` declares, of a
/// variable the constraints `wheres` are on, so `rt::Pass` makes it whatever its shape.
pub(super) fn told<T>(p: &Ty, wheres: &[(u32, T)]) -> bool {
    matches!(p.opt_of(), Some(Ty::Var(v)) if wheres.iter().any(|(w, _)| w == v))
}

/// The argument of shape `s` of the host function `name` made of the value of type `t` the
/// reference `r` reads, a tuple's positions each made one, what they borrow a temporary of the
/// call's statement.
pub(super) fn argument(s: &Shape, t: &Ty, r: &str, name: Full) -> String {
    match (s, t) {
        (Shape::Tuple(ss), Ty::Tuple(ts)) => {
            let part = |(k, (s, t)): (usize, (&Shape, &Ty))| {
                let at = format!("(*{r}).{}", field(k, ts.len()));
                match s {
                    s if lent_rc(s, t) => given(&format!("{at}.clone()"), name),
                    s if whole(s, t) => format!("{at}.clone()"),
                    s => argument(s, t, &format!("&{at}"), name),
                }
            };
            tuple_of(&ss.iter().zip(ts.iter()).enumerate().map(part).collect::<Vec<_>>(), joined)
        }
        (Shape::Ref(s), _) if **s == Shape::Any => r.to_string(),
        _ if passes(s, t) => pass(r),
        _ => take(s, t, r),
    }
}

/// The value of shape `s` made of the value of type `t` the reference `r` reads.
pub(super) fn take(s: &Shape, t: &Ty, r: &str) -> String {
    match (s, t) {
        (s, t) if same(s, t) => format!("Clone::clone({r})"),
        (Shape::Ref(s), _) => match **s {
            Shape::Str(..) => format!("&**{r}"),
            Shape::Obj(..) if in_rc(t) => format!("&**{r}"),
            _ => r.to_string(),
        },
        (Shape::Word(_, n), _) => format!("<{n} as rt::Word>::from_word(rt::Word::word(*{r}))"),
        (Shape::Float(_, n), _) => format!("<{n} as rt::Float>::from_float(rt::Float::float(*{r}))"),
        (Shape::Str(..), _) => format!("String::from(&**{r})"),
        (Shape::Opt(s), _) if let Some(x) = t.opt_of() => format!("Option::as_ref({r}).map(|x| {})", take(s, x, "x")),
        (Shape::Tuple(ss), Ty::Tuple(ts)) => {
            let parts: Vec<String> = ss.iter().zip(ts.iter()).enumerate().map(|(k, (s, t))| take(s, t, &format!("&(*{r}).{}", field(k, ts.len())))).collect();
            tuple_of(&parts, joined)
        }
        (Shape::Obj(_, _, ss), Ty::Foreign(_, ts)) => {
            let r = match in_rc(t) {
                true => format!("&**{r}"),
                false => r.to_string(),
            };
            let mut parts = ss.iter().zip(ts.iter()).enumerate().filter(|(_, (s, t))| !same(s, t));
            let Some((k, (s, t))) = parts.next() else { return format!("Clone::clone({r})") };
            let first = format!("rt::Each::<{k}, _>::each({r}, |x| {})", take(s, t, "x"));
            parts.fold(first, |e, (k, (s, t))| format!("rt::Each::<{k}, _>::each({e}, |x| {})", take(s, t, "&x")))
        }
        _ => unreachable!("a shape that fits the type, which install checks"),
    }
}

impl Gen<'_> {
    /// The compiled value of type `t` of the result `e` of shape `s` of a host function, a tuple's
    /// positions each made one; `told`: the types of the arguments tell that of a part of any type.
    pub(super) fn result(&mut self, s: &Shape, t: &Ty, e: &str, told: bool) -> R<String> {
        Ok(match (s, t) {
            (Shape::Tuple(ss), Ty::Tuple(ts)) => {
                let mut parts = Vec::new();
                for (k, (s, t)) in ss.iter().zip(ts.iter()).enumerate() {
                    parts.push(self.result(s, t, &format!("r.{}", field(k, ts.len())), told)?);
                }
                format!("{{ let r = {e}; {} }}", tuple_of(&parts, joined))
            }
            (Shape::Opt(_), _) if !told && s.has_any() && same(s, t) => format!("rt::arg_as::<{}>({e})", self.rty(t)?),
            _ if backs(s, t) => format!("rt::Back::back({e})"),
            _ => self.give(s, t, e)?,
        })
    }

    /// The compiled value of type `t` made of the value `e` of shape `s`.
    pub(super) fn give(&mut self, s: &Shape, t: &Ty, e: &str) -> R<String> {
        Ok(match (s, t) {
            (s, t) if same(s, t) => e.to_string(),
            (Shape::Word(..), _) => format!("<{} as rt::Word>::from_word(rt::Word::word({e}))", self.rty(t)?),
            (Shape::Float(..), _) => format!("<{} as rt::Float>::from_float(rt::Float::float({e}))", self.rty(t)?),
            (Shape::Str(..), _) => format!("Arc::<str>::from({e})"),
            (Shape::Opt(s), _) if let Some(x) = t.opt_of() => format!("({e}).map(|x| {})", self.give(s, x, "x")?),
            (Shape::Tuple(ss), Ty::Tuple(ts)) => {
                let mut parts = Vec::new();
                for (k, (s, t)) in ss.iter().zip(ts.iter()).enumerate() {
                    parts.push(self.give(s, t, &format!("r.{}", field(k, ts.len())))?);
                }
                format!("{{ let r = {e}; {} }}", tuple_of(&parts, joined))
            }
            (Shape::Obj(_, _, ss), Ty::Foreign(_, ts)) => {
                let mut e = e.to_string();
                for (k, (s, t)) in ss.iter().zip(ts.iter()).enumerate().filter(|(_, (s, t))| !same(s, t)) {
                    e = format!("rt::Each::<{k}, _>::each({e}, |x| {})", self.give(s, t, "x")?);
                }
                match in_rc(t) {
                    true => format!("Rc::new({e})"),
                    false => e,
                }
            }
            _ => unreachable!("a shape that fits the type, which install checks"),
        })
    }

    /// The Rust type of the shape `s`, an owned value, where it holds values of the type `t`.
    pub(super) fn shape_ty(&mut self, s: &Shape, t: &Ty) -> R<String> {
        Ok(match (s, t) {
            (s, t) if same(s, t) => self.rty(t)?,
            (Shape::Word(_, n) | Shape::Float(_, n) | Shape::Str(_, n), _) => n.to_string(),
            (Shape::Opt(s), _) if let Some(x) = t.opt_of() => format!("Option<{}>", self.shape_ty(s, x)?),
            (Shape::Tuple(ss), Ty::Tuple(ts)) => {
                let parts = ss.iter().zip(ts.iter()).map(|(s, t)| self.shape_ty(s, t)).collect::<R<Vec<_>>>()?;
                spaced(&parts)
            }
            (Shape::Obj(_, _, ss), Ty::Foreign(_, ts)) => {
                let args = match ss.len() == ts.len() {
                    true => ss.iter().zip(ts.iter()).map(|(s, t)| self.shape_ty(s, t)).collect::<R<Vec<_>>>()?,
                    false => ts.iter().map(|t| self.rty(t)).collect::<R<Vec<_>>>()?,
                };
                foreign_path(t, &args).ok_or_else(|| format!("the foreign type {} without a Rust path", ty_text(t)))?
            }
            _ => return Err(format!("{s} as a value of {}", ty_text(t))),
        })
    }
}
