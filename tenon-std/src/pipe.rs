//! The Rust of the module `pipe`.

use tenon_lang::{Cond, Cx, Error, Step, Tail, TailParam};
use super::list::List;
use super::num::{Eq, eq_list};

pub fn id<T>(x: T) -> T {
    x
}

#[inline]
pub fn union<A: Clone, B, S: Step<List<A>, List<B>>>(cx: &Cx, ps: &[S], l: List<A>) -> Result<List<B>, Error> {
    let mut out = List::default();
    let Some((last, rest)) = ps.split_last() else { return Ok(out) };
    for p in rest {
        out.extend(p.call(cx, l.clone())?);
    }
    out.extend(last.call(cx, l)?);
    Ok(out)
}

/// The first result of `ps` on `l` that is not empty and differs from `l`, else `l`; without
/// `ps`, the empty list.
#[inline]
pub fn first<A: Clone, E: Eq<A>, S: Step<List<A>, List<A>>>(cx: &Cx, eq: &E, ps: &[S], l: List<A>) -> Result<List<A>, Error> {
    if ps.is_empty() {
        return Ok(List::default());
    }
    for p in ps {
        let out = p.call(cx, l.clone())?;
        if !out.is_empty() && eq_list(cx, eq, &out, &l)? == 0 {
            return Ok(out);
        }
    }
    Ok(l)
}

/// `p` on `x` where `c` holds for it, else `q`.
#[inline]
pub fn if_then<A, C: Cond<A>>(cx: &Cx, c: &C, p: TailParam<A>, q: TailParam<A>, x: A) -> Result<Tail<A>, Error> {
    // A local of its own: `&x` escapes into the condition's code, which keeps the whole
    // argument list in memory where `x` is part of it.
    let x = x;
    match c.holds(cx, &x)? {
        true => Ok(p.on(x)),
        false => Ok(q.on(x)),
    }
}

#[inline]
pub fn same<A, E: Eq<A>>(cx: &Cx, eq: &E, r: Option<&A>, x: Option<&A>) -> Result<i64, Error> {
    match (r, x) {
        (Some(r), Some(x)) => eq.eq(cx, r, x),
        _ => Ok(0),
    }
}
