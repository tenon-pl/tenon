//! The functions of the module `results`.

use super::{Sym, Tally};
use std::sync::Arc;
use tenon_lang::{Cx, Error, Step, Tail, TailParam};
use tenon_std::List;

pub fn halved(n: i64) -> Result<i64, String> {
    match n % 2 {
        0 => Ok(n / 2),
        _ => Err(format!("{n} is odd")),
    }
}

pub fn halved_from(n: i64) -> Result<Result<i64, String>, Error> {
    match n < 0 {
        true => Err(Error::new(format!("{n} is negative"))),
        false => Ok(halved(n)),
    }
}

pub fn named(s: &str) -> Result<Sym, Arc<str>> {
    match s.starts_with(char::is_alphabetic) {
        true => Ok(super::sym(s)),
        false => Err(s.into()),
    }
}

pub fn short(s: &Sym) -> Result<Sym, Tally> {
    match super::size(s) {
        ..3 => Ok(s.clone()),
        n => Err(super::new_tally(n)),
    }
}

pub fn all_halved(l: List<i64>) -> List<Result<i64, String>> {
    l.iter().map(|n| halved(*n)).collect()
}

pub fn all<A: Clone, E: Clone>(l: List<Result<A, E>>) -> Result<List<A>, E> {
    l.iter().cloned().collect()
}

pub fn weight(r: Result<i64, &str>) -> i64 {
    r.unwrap_or_else(|e| -(e.len() as i64))
}

pub fn length(r: Result<&Sym, &Sym>) -> i64 {
    super::size(r.unwrap_or_else(|s| s))
}

pub fn turned<A, E>(r: Result<A, E>) -> Result<E, A> {
    match r {
        Ok(x) => Err(x),
        Err(e) => Ok(e),
    }
}

pub fn value<A: Clone, E>(r: Result<&A, &E>) -> Option<A> {
    r.ok().cloned()
}

pub fn same<A>(x: A) -> A {
    x
}

pub fn twice<F: Step<i64, Result<i64, Arc<str>>>>(cx: &Cx, f: &F, n: i64) -> Result<Result<i64, Arc<str>>, Error> {
    match f.call(cx, n)? {
        Ok(n) => f.call(cx, n),
        Err(e) => Ok(Err(e)),
    }
}

pub fn with_half<A, F: Step<Result<i64, String>, A>>(cx: &Cx, f: &F, n: i64) -> Result<A, Error> {
    f.call(cx, halved(n))
}

pub fn inner<A, E>(r: Result<Result<A, E>, E>) -> Result<A, E> {
    r.and_then(|r| r)
}

pub fn or_else<A, E, F: Step<E, Result<A, E>>>(cx: &Cx, f: &F, r: Result<A, E>) -> Result<Result<A, E>, Error> {
    match r {
        Ok(x) => Ok(Ok(x)),
        Err(e) => f.call(cx, e),
    }
}

pub fn either(p: TailParam<i64>, q: TailParam<i64>, r: Result<i64, i64>) -> Tail<i64> {
    match r {
        Ok(x) => p.on(x),
        Err(e) => q.on(e),
    }
}
