//! The Rust of std's `f64`: the operators of `num.tn`'s implementations, `show` of `io.tn`'s, and
//! the module `f64`; `f32`'s in the module `f32`.

use super::num::{Number, Wide, wide};
use tenon_lang::{Cx, Error};
use std::sync::Arc;

/// As IEEE 754 compares: `NaN` equal to nothing, `0.0` to `-0.0`.
#[inline]
pub fn eq(x: f64, y: f64) -> i64 {
    (x == y) as i64
}

/// As IEEE 754 compares: 0 where either is `NaN`.
#[inline]
pub fn less(x: f64, y: f64) -> i64 {
    (x < y) as i64
}

/// As IEEE 754 compares: 0 where either is `NaN`.
#[inline]
pub fn le(x: f64, y: f64) -> i64 {
    (x <= y) as i64
}

#[inline]
pub fn add(x: f64, y: f64) -> f64 {
    x + y
}

#[inline]
pub fn sub(x: f64, y: f64) -> f64 {
    x - y
}

#[inline]
pub fn mul(x: f64, y: f64) -> f64 {
    x * y
}

/// A 0 divisor gives an infinity, or `NaN` for `0.0 / 0.0`.
#[inline]
pub fn div(x: f64, y: f64) -> f64 {
    x / y
}

/// The sign of `x`, as IEEE 754's `fmod`: `NaN` for a 0 divisor.
#[inline]
pub fn rem(x: f64, y: f64) -> f64 {
    x % y
}

#[inline]
pub fn neg(x: f64) -> f64 {
    -x
}

/// The shortest text that reads back as `x` (Rust's `{:?}`), with `.0` before an exponent where
/// the digits have no point (`1.0e20`), so it reads as a float literal; `inf`, `-inf`, `nan`.
pub fn show(x: f64) -> Arc<str> {
    shown(x.is_nan(), format!("{x:?}"))
}

/// `show` of the text `{:?}` writes of a float, `nan` where it is NaN.
fn shown(nan: bool, t: String) -> Arc<str> {
    if nan {
        return "nan".into();
    }
    match t.split_once('e') {
        Some((m, e)) if !m.contains('.') => format!("{m}.0e{e}").into(),
        _ => t.into(),
    }
}

pub fn inf() -> f64 {
    f64::INFINITY
}

pub fn nan() -> f64 {
    f64::NAN
}

/// To the nearest integral value, halves away from 0.
pub fn round(x: f64) -> f64 {
    x.round()
}

pub fn floor(x: f64) -> f64 {
    x.floor()
}

pub fn ceil(x: f64) -> f64 {
    x.ceil()
}

/// The functions of `libm` from here on, so that a run in process and compiled code, on any
/// machine, give the same bits.
pub fn sqrt(x: f64) -> f64 {
    libm::sqrt(x)
}

pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}

pub fn ln(x: f64) -> f64 {
    libm::log(x)
}

pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

pub fn pi() -> f64 {
    std::f64::consts::PI
}

#[inline]
pub fn zero() -> f64 {
    0.0
}

#[inline]
pub fn abs(x: f64) -> f64 {
    libm::fabs(x)
}

pub fn pow(x: f64, n: f64) -> f64 {
    libm::pow(x, n)
}

/// The bits of `x` as IEEE 754 stores them.
#[inline]
pub fn bits(x: f64) -> i64 {
    x.to_bits() as i64
}

#[inline]
pub fn value(x: f64) -> f64 {
    x
}

#[inline]
pub fn kind(_: f64) -> i64 {
    super::num::FLOAT
}

/// Rust's `as` from the `u64`, `i64` or `f64` that `x` is.
#[inline]
pub fn to<A, N: Number<A>>(cx: &Cx, n: &N, x: A) -> Result<f64, Error> {
    Ok(match wide(cx, n, &x)? {
        Wide::Unsigned(v) => v as f64,
        Wide::Signed(v) => v as f64,
        Wide::Float(v) => v,
    })
}

/// std's `f32`, rounded to `f32` by each operation.
pub mod f32 {
    use super::super::num::{Number, Wide, wide};
    use tenon_lang::{Cx, Error};
    use std::sync::Arc;

    #[inline]
    pub fn eq(x: f32, y: f32) -> i64 {
        (x == y) as i64
    }

    #[inline]
    pub fn less(x: f32, y: f32) -> i64 {
        (x < y) as i64
    }

    #[inline]
    pub fn le(x: f32, y: f32) -> i64 {
        (x <= y) as i64
    }

    #[inline]
    pub fn add(x: f32, y: f32) -> f32 {
        x + y
    }

    #[inline]
    pub fn sub(x: f32, y: f32) -> f32 {
        x - y
    }

    #[inline]
    pub fn mul(x: f32, y: f32) -> f32 {
        x * y
    }

    #[inline]
    pub fn div(x: f32, y: f32) -> f32 {
        x / y
    }

    #[inline]
    pub fn rem(x: f32, y: f32) -> f32 {
        x % y
    }

    #[inline]
    pub fn neg(x: f32) -> f32 {
        -x
    }

    /// As `f64`'s `show`, with the shortest digits that read back as this `f32`.
    pub fn show(x: f32) -> Arc<str> {
        super::shown(x.is_nan(), format!("{x:?}"))
    }

    /// The digits of a literal, correctly rounded; an error past the largest finite `f32`.
    pub fn literal(digits: &str) -> Result<f32, Error> {
        match digits.parse::<f32>() {
            Ok(x) if x.is_finite() => Ok(x),
            _ => Err(Error::new(format!("number too large; f32 literals are at most {:?}", f32::MAX))),
        }
    }

    #[inline]
    pub fn zero() -> f32 {
        0.0
    }

    #[inline]
    pub fn abs(x: f32) -> f32 {
        libm::fabsf(x)
    }

    pub fn pow(x: f32, n: f32) -> f32 {
        libm::powf(x, n)
    }

    /// The bits of `x` widened to `f64`, as IEEE 754 stores them.
    #[inline]
    pub fn bits(x: f32) -> i64 {
        (x as f64).to_bits() as i64
    }

    #[inline]
    pub fn value(x: f32) -> f64 {
        x as f64
    }

    #[inline]
    pub fn kind(_: f32) -> i64 {
        super::super::num::FLOAT
    }

    /// Rust's `as` from the `u64`, `i64` or `f64` that `x` is.
    #[inline]
    pub fn to<A, N: Number<A>>(cx: &Cx, n: &N, x: A) -> Result<f32, Error> {
        Ok(match wide(cx, n, &x)? {
            Wide::Unsigned(v) => v as f32,
            Wide::Signed(v) => v as f32,
            Wide::Float(v) => v as f32,
        })
    }
}
