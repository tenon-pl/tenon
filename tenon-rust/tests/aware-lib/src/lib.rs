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

pub fn either(k: u64, p: tenon_lang::TailParam<u64>, q: tenon_lang::TailParam<u64>, x: u64) -> tenon_lang::Tail<u64> {
    match k {
        0 => q.on(x),
        _ => p.on(x),
    }
}
