//! A library written for Tenon, declared by `tests/plain/aware.tn`: its functions take the run's
//! context and the function arguments as `Step`s.

use tenon_lang::{Cx, Error, Step};

pub fn twice<S: Step<u64, u64>>(cx: &Cx, f: &S, x: u64) -> Result<u64, Error> {
    let y = f.call(cx, x)?;
    f.call(cx, y)
}

pub fn each(cx: &Cx, fs: &[&dyn Step<u64, u64>], x: u64) -> Result<Vec<u64>, Error> {
    fs.iter().map(|f| f.call(cx, x)).collect()
}
