//! The functions of the module `ops`, which programs write as operators.

use super::Sym;
use std::sync::Arc;
use tenon_lang::{Cx, Error};
use tenon_std::List;
use tenon_std::io::Show;
use tenon_std::num::Eq;

pub fn digit(a: i64, b: i64) -> i64 {
    a * 10 + b
}

pub fn nines(a: i64) -> i64 {
    9 - a
}

pub fn divided(a: i64, b: i64) -> Result<i64, Error> {
    a.checked_div(b).ok_or_else(|| Error::new(format!("{a} over {b}")))
}

pub fn scoped(cx: &Cx, a: i64, b: i64) -> i64 {
    a + b + super::scopes(cx)
}

pub fn scoped_one(cx: &Cx, a: i64) -> i64 {
    a + super::scopes(cx)
}

pub fn join(a: &str, b: &str) -> String {
    format!("{a}{b}")
}

pub fn loud(a: &str) -> String {
    a.to_uppercase()
}

pub fn turned_join(a: String, b: Arc<str>) -> Arc<str> {
    format!("{b}{a}").into()
}

pub fn turned(a: String) -> String {
    a.chars().rev().collect()
}

pub fn far(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

pub fn halved(a: f64) -> f64 {
    a / 2.0
}

pub fn times(a: f32, b: f32) -> f32 {
    a * b
}

pub fn numbered(a: &str, b: i64) -> String {
    format!("{a}{}", b.to_string().repeat(usize::try_from(b).unwrap_or(0)))
}

pub fn number_last(a: i64, b: &str) -> String {
    format!("{b}{a}")
}

pub fn dot(a: List<i64>, b: List<i64>) -> i64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub fn dot_pairs(a: (i64, i64), b: (i64, i64)) -> i64 {
    a.0 * b.0 + a.1 * b.1
}

pub fn in_turn<A>(a: List<A>, b: List<A>) -> List<A> {
    a.into_iter().zip(b).flat_map(|(x, y)| [x, y]).collect()
}

pub fn reversed<A>(mut a: List<A>) -> List<A> {
    a.reverse();
    a
}

pub fn equals<A, E: Eq<A>>(cx: &Cx, eq: &E, x: &A, a: &List<A>) -> Result<i64, Error> {
    let mut n = 0;
    for y in a {
        n += eq.eq(cx, x, y)?;
    }
    Ok(n)
}

pub fn or_text(a: Option<&str>, b: &str) -> String {
    a.unwrap_or(b).to_string()
}

pub fn no_text(a: Option<&str>) -> i64 {
    a.is_none() as i64
}

pub fn or_else<A>(a: Option<A>, b: Option<A>) -> Option<A> {
    a.or(b)
}

pub fn told<A>(a: Option<A>) -> Result<A, Error> {
    a.ok_or_else(|| Error::new("none to tell"))
}

pub fn first<A, B>(a: A, _: B) -> A {
    a
}

pub fn second<A, B>(_: A, b: B) -> B {
    b
}

pub fn swapped<A, B>(a: (A, B)) -> (B, A) {
    (a.1, a.0)
}

pub fn compared<A, S: Show<A>, E: Eq<A>>(cx: &Cx, show: &S, eq: &E, a: &A, b: &A) -> Result<String, Error> {
    let sign = if eq.eq(cx, a, b)? != 0 { "=" } else { "/" };
    Ok(format!("{}{sign}{}", show.show(cx, a)?, show.show(cx, b)?))
}

pub fn shown<A, S: Show<A>>(cx: &Cx, show: &S, a: &A) -> Result<String, Error> {
    Ok(format!("<{}>", show.show(cx, a)?))
}

pub fn both_shown<A, B, S: Show<A>, T: Show<B>>(cx: &Cx, s: &S, t: &T, a: &A, b: &B) -> Result<String, Error> {
    Ok(format!("{} {}", s.show(cx, a)?, t.show(cx, b)?))
}

pub fn glued(a: &Sym, b: &Sym) -> Sym {
    Sym(format!("{}{}", a.0, b.0).into())
}

pub fn turned_sym(a: &Sym) -> Sym {
    Sym(a.0.chars().rev().collect::<String>().into())
}

pub fn agree(a: &str, b: &str) -> Result<(), Error> {
    match a == b {
        true => Ok(()),
        false => Err(Error::new(format!("{a} is not {b}"))),
    }
}

pub fn filled(a: &str) -> Result<(), Error> {
    match a.is_empty() {
        true => Err(Error::new("an empty text")),
        false => Ok(()),
    }
}
