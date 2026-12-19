//! The Rust of the module `num`.

use std::sync::Arc;
use tenon_lang::{Cx, Error};

/// The Rust trait of `eq` (`num.tn`): `eq` is `==`.
pub trait Eq<A> {
    fn eq(&self, cx: &Cx, x: &A, y: &A) -> Result<i64, Error>;
}

/// The Rust trait of `ord`: `lt` is `<`, `le` is `<=`.
pub trait Ord<A> {
    fn lt(&self, cx: &Cx, x: &A, y: &A) -> Result<i64, Error>;
    fn le(&self, cx: &Cx, x: &A, y: &A) -> Result<i64, Error>;
}

/// The Rust trait of `plus`: `add` is `+`.
pub trait Plus<A> {
    fn add(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
}

/// The Rust trait of `arith`: `- * / %` and the prefix `-`.
pub trait Arith<A> {
    fn sub(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
    fn mul(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
    fn div(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
    fn rem(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
    fn neg(&self, cx: &Cx, x: &A) -> Result<A, Error>;
}

/// The Rust trait of `bitwise`: `& | ^ << >>` and the prefix `~`.
pub trait Bitwise<A> {
    fn and(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
    fn or(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
    fn xor(&self, cx: &Cx, x: &A, y: &A) -> Result<A, Error>;
    fn shl(&self, cx: &Cx, x: &A, n: &A) -> Result<A, Error>;
    fn shr(&self, cx: &Cx, x: &A, n: &A) -> Result<A, Error>;
    fn not(&self, cx: &Cx, x: &A) -> Result<A, Error>;
}

/// The Rust trait of `number`: `bits`, `value` (`float_value`) and `kind`.
pub trait Number<A> {
    fn bits(&self, cx: &Cx, x: &A) -> Result<i64, Error>;
    fn value(&self, cx: &Cx, x: &A) -> Result<f64, Error>;
    fn kind(&self, cx: &Cx, x: &A) -> Result<i64, Error>;
}

/// The Rust trait of `zero`.
pub trait Zero<A> {
    fn zero(&self, cx: &Cx) -> Result<A, Error>;
}

/// The Rust trait of `power`: `abs` and `pow`.
pub trait Power<A> {
    fn abs(&self, cx: &Cx, x: &A) -> Result<A, Error>;
    fn pow(&self, cx: &Cx, x: &A, n: &A) -> Result<A, Error>;
}

/// The `kind` of a type without a sign.
pub const UNSIGNED: i64 = 0;
/// The `kind` of a type with a sign.
pub const SIGNED: i64 = 1;
/// The `kind` of a float type.
pub const FLOAT: i64 = 2;

/// A number as the Rust type a conversion casts from, by its kind.
pub enum Wide {
    Unsigned(u64),
    Signed(i64),
    Float(f64),
}

#[inline]
pub fn wide<A, N: Number<A>>(cx: &Cx, n: &N, x: &A) -> Result<Wide, Error> {
    Ok(match n.kind(cx, x)? {
        UNSIGNED => Wide::Unsigned(n.bits(cx, x)? as u64),
        SIGNED => Wide::Signed(n.bits(cx, x)?),
        _ => Wide::Float(n.value(cx, x)?),
    })
}

/// `a / b`, none where `b` is 0.
#[inline]
pub fn div(a: i64, b: i64) -> Option<i64> {
    (b != 0).then(|| super::int::i64::div(a, b))
}

/// `y` where it comes before `x`, else `x`.
#[inline]
pub fn min<A, O: Ord<A>>(cx: &Cx, ord: &O, x: A, y: A) -> Result<A, Error> {
    Ok(match ord.lt(cx, &y, &x)? {
        0 => x,
        _ => y,
    })
}

/// `y` where `x` comes before it, else `x`.
#[inline]
pub fn max<A, O: Ord<A>>(cx: &Cx, ord: &O, x: A, y: A) -> Result<A, Error> {
    Ok(match ord.lt(cx, &x, &y)? {
        0 => x,
        _ => y,
    })
}

#[inline]
pub fn not(a: i64) -> i64 {
    (a == 0) as i64
}

pub fn eq_text(x: &str, y: &str) -> i64 {
    (x == y) as i64
}

pub fn concat_text(x: &str, y: &str) -> Arc<str> {
    let mut s = String::with_capacity(x.len() + y.len());
    s.push_str(x);
    s.push_str(y);
    s.into()
}

pub fn less_text(x: &str, y: &str) -> i64 {
    (x.as_bytes() < y.as_bytes()) as i64
}

pub fn le_text(x: &str, y: &str) -> i64 {
    (x.as_bytes() <= y.as_bytes()) as i64
}

#[inline]
pub fn eq_list<A, E: Eq<A>>(cx: &Cx, eq: &E, x: &super::list::List<A>, y: &super::list::List<A>) -> Result<i64, Error> {
    if x.len() != y.len() {
        return Ok(0);
    }
    for (a, b) in x.iter().zip(y) {
        if eq.eq(cx, a, b)? == 0 {
            return Ok(0);
        }
    }
    Ok(1)
}

#[inline]
pub fn eq_opt<A, E: Eq<A>>(cx: &Cx, eq: &E, x: Option<&A>, y: Option<&A>) -> Result<i64, Error> {
    match (x, y) {
        (None, None) => Ok(1),
        (Some(x), Some(y)) => eq.eq(cx, x, y),
        _ => Ok(0),
    }
}
