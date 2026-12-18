//! The Rust of the module `opt`.

use tenon_lang::{Cx, Error, Step};

#[inline]
pub fn then<A, B, S: Step<A, Option<B>>>(cx: &Cx, f: &S, x: Option<A>) -> Result<Option<B>, Error> {
    match x {
        Some(v) => f.call(cx, v),
        None => Ok(None),
    }
}

pub fn is_some<A>(x: Option<&A>) -> i64 {
    x.is_some() as i64
}
