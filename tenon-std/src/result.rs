//! The Rust of the module `result`.

use super::io::Show;
use tenon_lang::{Cx, Error};

pub fn must<A, E, S: Show<E>>(cx: &Cx, show: &S, r: Result<A, E>) -> Result<A, Error> {
    match r {
        Ok(x) => Ok(x),
        Err(e) => Err(Error::new(&*show.show(cx, &e)?)),
    }
}

pub fn check<A, E, S: Show<E>>(cx: &Cx, show: &S, r: Result<A, E>) -> Result<(), Error> {
    must(cx, show, r).map(|_| ())
}
