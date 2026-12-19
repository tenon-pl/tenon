//! The Rust of std's integer types, a module each (`int::i32`; `num`'s is `int::i64`): the operators
//! of their implementations in `num.tn`, `show` of `io.tn`'s, the literals with their suffix,
//! `number` and the conversion to the type.

macro_rules! int_module {
    ($t:ident, $signed:expr) => {
        pub mod $t {
            use super::super::num::{Number, Wide, wide};
            use tenon_lang::{Cx, Error};
            use std::sync::Arc;

            #[inline]
            pub fn eq(x: $t, y: $t) -> i64 {
                (x == y) as i64
            }

            #[inline]
            pub fn lt(x: $t, y: $t) -> i64 {
                (x < y) as i64
            }

            #[inline]
            pub fn le(x: $t, y: $t) -> i64 {
                (x <= y) as i64
            }

            #[inline]
            pub fn add(x: $t, y: $t) -> $t {
                x.wrapping_add(y)
            }

            #[inline]
            pub fn sub(x: $t, y: $t) -> $t {
                x.wrapping_sub(y)
            }

            #[inline]
            pub fn mul(x: $t, y: $t) -> $t {
                x.wrapping_mul(y)
            }

            /// Toward 0; 0 for a 0 divisor, and the least value divided by -1 is itself.
            #[inline]
            pub fn div(x: $t, y: $t) -> $t {
                match y {
                    0 => 0,
                    _ => x.wrapping_div(y),
                }
            }

            /// With `div`: `x` for a 0 divisor, and 0 for the least value divided by -1.
            #[inline]
            pub fn rem(x: $t, y: $t) -> $t {
                match y {
                    0 => x,
                    _ => x.wrapping_rem(y),
                }
            }

            #[inline]
            pub fn neg(x: $t) -> $t {
                x.wrapping_neg()
            }

            #[inline]
            pub fn and(x: $t, y: $t) -> $t {
                x & y
            }

            #[inline]
            pub fn or(x: $t, y: $t) -> $t {
                x | y
            }

            #[inline]
            pub fn xor(x: $t, y: $t) -> $t {
                x ^ y
            }

            #[inline]
            pub fn not(x: $t) -> $t {
                !x
            }

            /// 0 for an `n` of the width or more; `x` for a negative one.
            #[inline]
            pub fn shl(x: $t, n: $t) -> $t {
                x.checked_shl(count(n)).unwrap_or(0)
            }

            /// The sign kept where the type has one; for an `n` of the width or more 0, or -1
            /// for a negative `x`; `x` for a negative `n`.
            #[inline]
            #[allow(unused_comparisons)]
            pub fn shr(x: $t, n: $t) -> $t {
                x.checked_shr(count(n)).unwrap_or(if x < 0 { !0 } else { 0 })
            }

            /// The bits to shift by for `n`: 0 for a negative one, at most the width.
            #[inline]
            fn count(n: $t) -> u32 {
                (n.max(0) as u64).min($t::BITS as u64) as u32
            }

            #[inline]
            pub fn zero() -> $t {
                0
            }

            /// The least value of a type with a sign is its own `abs`.
            #[inline]
            #[allow(unused_comparisons)]
            pub fn abs(x: $t) -> $t {
                match x < 0 {
                    true => x.wrapping_neg(),
                    false => x,
                }
            }

            /// Wrapping; for a negative `n`, `1 / x^-n` rounded toward 0: 1 for 1, 1 or -1 for -1
            /// by whether `n` is even, else 0.
            #[inline]
            #[allow(unused_comparisons)]
            pub fn pow(x: $t, n: $t) -> $t {
                if n < 0 {
                    return match x as i64 {
                        1 => 1,
                        -1 if (n as i64) % 2 == 0 => 1,
                        -1 => x,
                        _ => 0,
                    };
                }
                let (mut base, mut n, mut out) = (x, n as u64, 1 as $t);
                while n > 0 {
                    if n & 1 == 1 {
                        out = out.wrapping_mul(base);
                    }
                    base = base.wrapping_mul(base);
                    n >>= 1;
                }
                out
            }

            pub fn show(x: $t) -> Arc<str> {
                x.to_string().into()
            }

            /// The digits of a literal, decimal, with a `-` before them where the type has a sign, or
            /// hex after `0x`, the bits of the width.
            pub fn literal(digits: &str) -> Result<$t, Error> {
                tenon_lang::rt::int_literal(digits, <$t>::BITS, $signed, stringify!($t)).map(|v| v as $t)
            }

            /// Sign-extended where the type has a sign.
            #[inline]
            pub fn bits(x: $t) -> i64 {
                x as i64
            }

            #[inline]
            pub fn value(x: $t) -> f64 {
                x as f64
            }

            #[inline]
            pub fn kind(_: $t) -> i64 {
                match $signed {
                    true => super::super::num::SIGNED,
                    false => super::super::num::UNSIGNED,
                }
            }

            /// Rust's `as` from the `u64`, `i64` or `f64` that `x` is.
            #[inline]
            pub fn to<A, N: Number<A>>(cx: &Cx, n: &N, x: A) -> Result<$t, Error> {
                Ok(match wide(cx, n, &x)? {
                    Wide::Unsigned(v) => v as $t,
                    Wide::Signed(v) => v as $t,
                    Wide::Float(v) => v as $t,
                })
            }
        }
    };
}

int_module!(u8, false);
int_module!(u16, false);
int_module!(u32, false);
int_module!(u64, false);
int_module!(i8, true);
int_module!(i16, true);
int_module!(i32, true);
int_module!(i64, true);
