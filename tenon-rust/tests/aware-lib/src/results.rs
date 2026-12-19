//! Functions that give and take a `Result` of `Error`, of types copied by `Clone` or carried, or in a `Step`:
//! `tests/plain/aware_results.tn` and `carried_results.tn`.

use crate::Coin;
use crate::carriers::{Code, Tick};
use std::num::ParseIntError;
use std::sync::Arc;
use tenon_lang::{Cond, Cx, Error, Step, Tail, TailParam};
use tenon_std::List;

pub fn half(n: i64) -> Result<i64, Error> {
    if n % 2 == 0 { Ok(n / 2) } else { Err(Error::new(format!("{n} is odd"))) }
}

pub fn halves(cx: &Cx, l: &[i64]) -> Vec<Result<i64, Error>> {
    cx.output("halves\n");
    l.iter().map(|n| half(*n)).collect()
}

pub fn half_in(n: i64) -> Result<Result<i64, String>, Error> {
    if n < 0 { Err(Error::new("below 0")) } else { Ok(half(n).map_err(|e| e.message().to_string())) }
}

pub fn change(n: i64) -> Result<Coin, Coin> {
    if n > 0 { Ok(Coin(n)) } else { Err(Coin(-n)) }
}

pub fn worth(r: &Result<Coin, Coin>) -> i64 {
    match r {
        Ok(c) => c.0,
        Err(c) => -c.0,
    }
}

pub fn pay(r: &mut Result<Coin, String>, n: i64) {
    if let Ok(c) = r {
        c.0 -= n;
    }
    if r.as_ref().is_ok_and(|c| c.0 < 0) {
        *r = Err("broke".into());
    }
}

pub fn chain<S: Step<i64, Result<i64, Arc<str>>>>(cx: &Cx, f: &S, n: i64) -> Result<Result<i64, Arc<str>>, Error> {
    match f.call(cx, n)? {
        Ok(n) => f.call(cx, n),
        e => Ok(e),
    }
}

pub fn kept<A: Clone, C: Cond<Result<A, Arc<str>>>>(cx: &Cx, c: &C, l: &List<Result<A, Arc<str>>>) -> Result<i64, Error> {
    let mut n = 0;
    for r in l {
        n += c.holds(cx, r)? as i64;
    }
    Ok(n)
}

pub fn on(p: TailParam<Result<i64, Arc<str>>>, n: i64) -> Tail<Result<i64, Arc<str>>> {
    p.on(half(n).map_err(|e| e.message().into()))
}

pub fn even_or(p: TailParam<i64>, q: TailParam<i64>, n: i64) -> Result<Tail<i64>, String> {
    match n {
        ..0 => Err(format!("{n} is below 0")),
        _ if n % 2 == 0 => Ok(p.on(n)),
        _ => Ok(q.on(n)),
    }
}

pub fn half_literal(s: &str) -> Result<i64, Error> {
    half(s.parse().unwrap_or(1))
}

/// What has a half.
pub trait Halved<A> {
    fn halved(&self, cx: &Cx, x: &A) -> Result<Result<i64, Arc<str>>, Error>;
}

pub fn half_text(s: &str) -> Result<i64, ParseIntError> {
    s.parse::<i64>().map(|n| n / 2)
}

pub fn half_length<A>(x: &[A]) -> Result<i64, Error> {
    half(x.len() as i64)
}

pub fn half_ok<A, E>(x: &Result<A, E>) -> Result<i64, Error> {
    half(x.is_ok() as i64 * 2)
}

/// What holds a number of values.
pub trait Counted<A> {
    fn half_count(&self, cx: &Cx, x: &A) -> Result<Result<i64, Arc<str>>, Error>;
}

pub fn half_counts<A, H: Counted<A>>(cx: &Cx, h: &H, x: A, y: A) -> Result<Vec<Result<i64, Arc<str>>>, Error> {
    Ok(vec![h.half_count(cx, &x)?, h.half_count(cx, &y)?])
}

pub fn half_both<A, H: Halved<A>>(cx: &Cx, h: &H, x: A, y: A) -> Result<Vec<Result<i64, Arc<str>>>, Error> {
    Ok(vec![h.halved(cx, &x)?, h.halved(cx, &y)?])
}

pub fn listed<A>(x: A) -> Result<Vec<A>, ParseIntError> {
    Ok(vec![x])
}

pub fn tick(s: &str) -> Result<Tick, ParseIntError> {
    s.parse().map(Tick)
}

pub fn ticks(l: &[&str]) -> Vec<(Result<Tick, ParseIntError>, i64)> {
    l.iter().map(|s| (tick(s), s.len() as i64)).collect()
}

pub fn code(s: &str) -> Result<i64, Code> {
    s.parse().map_err(|_| Code(s.into()))
}

pub fn beats(r: Result<Tick, &str>) -> i64 {
    r.map_or_else(|e| e.len() as i64, |t| t.0 as i64)
}

pub fn all_beats(l: &[Result<Tick, String>]) -> i64 {
    l.iter().map(|r| beats(r.as_ref().map(|t| *t).map_err(|e| &**e))).sum()
}

pub fn code_ref(r: &Result<i64, Code>) -> String {
    match r {
        Ok(n) => n.to_string(),
        Err(c) => c.0.clone(),
    }
}

pub fn turn(r: &mut Result<Tick, Code>) {
    let t = match r {
        Ok(t) => t.0,
        Err(c) => c.0.len() as i32,
    };
    *r = Ok(Tick(t + 1));
}

pub fn by_tick(f: impl Fn(Result<Tick, ParseIntError>) -> Result<Tick, String>, s: &str) -> String {
    f(tick(s)).map_or_else(|e| e, |t| format!("{t:?}"))
}
