//! Functions that take the run's context, each kind of signature with a function beside it that
//! takes none, declared by `tests/plain/context.tn`.

use std::rc::Rc;
use tenon_lang::{Cond, Cx, Error, Step, Tail, TailParam};

/// How many calls of `deeper` the call is in.
struct Depth(i64);

pub fn depth(cx: &Cx) -> i64 {
    cx.state::<Depth>().map_or(0, |d| d.0)
}

pub fn seven() -> i64 {
    7
}

pub fn depth_told(cx: &Cx) -> Result<String, Error> {
    Ok(format!("depth {}", depth(cx)))
}

pub fn mark(cx: &Cx) {
    cx.output(&format!("mark {}\n", depth(cx)));
}

pub fn unmarked() {}

pub fn added(cx: &Cx, a: i64, b: i64) -> i64 {
    a + b + 100 * depth(cx)
}

pub fn added_plain(a: i64, b: i64) -> i64 {
    a + b
}

pub fn even(cx: &Cx, n: i64) -> Result<i64, String> {
    match n % 2 {
        0 => Ok(n + depth(cx)),
        _ => Err(format!("{n} is odd at depth {}", depth(cx))),
    }
}

pub fn even_plain(n: i64) -> Result<i64, String> {
    if n % 2 == 0 { Ok(n) } else { Err(format!("{n} is odd")) }
}

pub fn say(cx: &Cx, s: &str) {
    cx.output(&format!("{s} {}\n", depth(cx)));
}

pub fn say_some(cx: &Cx, s: Option<String>, ns: &[i64]) -> Result<(), Error> {
    cx.output(&format!("{s:?} {ns:?}\n"));
    Ok(())
}

pub fn first_word<'a>(_: &Cx, s: &'a str) -> Option<&'a str> {
    s.split(' ').next()
}

pub fn popped(cx: &Cx, l: &mut Vec<i64>) -> i64 {
    l.pop().unwrap_or(0) + depth(cx)
}

pub fn chars_of<S: AsRef<str>>(cx: &Cx, s: S) -> i64 {
    s.as_ref().chars().count() as i64 + depth(cx)
}

pub fn deeper<S: Step<i64, i64>>(cx: &Cx, f: &S, x: i64) -> Result<i64, Error> {
    cx.with_state(Rc::new(Depth(depth(cx) + 1)), || f.call(cx, x))
}

pub fn called(cx: &Cx, f: &dyn Step<i64, i64>, g: &dyn Step<i64, i64>, x: i64) -> Result<i64, Error> {
    g.call(cx, f.call(cx, x)?)
}

pub fn unused<S: Step<i64, i64>>(_: &S, x: i64) -> i64 {
    x
}

pub fn applied(f: impl Fn(i64) -> i64, x: i64) -> i64 {
    f(x) + 1
}

pub fn chosen(cx: &Cx, p: TailParam<i64>, q: TailParam<i64>, x: i64) -> Tail<i64> {
    if depth(cx) > 0 { p.on(x) } else { q.on(x) }
}

pub fn chosen_by<C: Cond<i64>>(cx: &Cx, c: &C, p: TailParam<i64>, q: TailParam<i64>, x: i64) -> Result<Tail<i64>, Error> {
    Ok(if c.holds(cx, &x)? { p.on(x) } else { q.on(x) })
}

pub fn joined(cx: &Cx, a: &str, b: &str) -> String {
    format!("{a}{b}{}", depth(cx))
}

pub fn joined_plain(a: &str, b: &str) -> String {
    format!("{a}{b}")
}

pub fn lifted(cx: &Cx, n: i64) -> Result<i64, Error> {
    Ok(n + 10 * depth(cx))
}

#[allow(clippy::too_many_arguments)]
pub fn sum20(cx: &Cx, p0: i64, p1: i64, p2: i64, p3: i64, p4: i64, p5: i64, p6: i64, p7: i64, p8: i64, p9: i64, p10: i64, p11: i64, p12: i64, p13: i64, p14: i64, p15: i64, p16: i64, p17: i64, p18: i64, p19: i64) -> i64 {
    depth(cx) + p0 + p1 + p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9 + p10 + p11 + p12 + p13 + p14 + p15 + p16 + p17 + p18 + p19
}

/// A length, which is not `Clone`.
pub struct Length(i64);

pub fn length(cx: &Cx, n: i64) -> Length {
    Length(n + depth(cx))
}

pub fn length_of_digits(cx: &Cx, digits: &str) -> Result<Length, std::num::ParseIntError> {
    digits.parse().map(|n: i64| Length(n + depth(cx)))
}

pub fn show_length(cx: &Cx, l: &Length) -> String {
    format!("{}m at {}", l.0, depth(cx))
}

pub fn eq_length(_: &Cx, a: &Length, b: &Length) -> i64 {
    (a.0 == b.0) as i64
}

/// A weight, which is not `Clone`.
pub struct Weight(i64);

pub fn weight(n: i64) -> Weight {
    Weight(n)
}

pub fn show_weight(w: &Weight) -> String {
    format!("{}kg", w.0)
}

pub fn eq_weight(a: &Weight, b: &Weight) -> i64 {
    (a.0 == b.0) as i64
}

pub fn turned(cx: &Cx, l: &mut [i64]) -> i64 {
    l.reverse();
    depth(cx)
}

pub fn loud(_: &Cx, a: i64, s: &mut str) {
    if a > 0 {
        s.make_ascii_uppercase();
    }
}

pub fn with_more(cx: &Cx, l: &mut impl Extend<i64>, n: i64) {
    l.extend([n, depth(cx)]);
}

/// Reads the context while its items are read.
pub fn depths(cx: &Cx, n: i64) -> impl Iterator<Item = i64> {
    (0..n).map(|k| k + 10 * depth(cx))
}

pub fn words<'a>(cx: &Cx, s: &'a str) -> Result<impl Iterator<Item = (&'a str, i64)>, String> {
    match s.is_empty() {
        true => Err("no words".into()),
        false => Ok(s.split(' ').map(|w| (w, depth(cx)))),
    }
}
