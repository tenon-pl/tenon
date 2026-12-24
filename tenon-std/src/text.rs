//! The Rust of the module `text`.

use super::List;
use super::num::{Bitwise, Number, SIGNED};
use std::sync::Arc;
use tenon_lang::{Cx, Error};

pub fn length(s: &str) -> i64 {
    s.chars().count() as i64
}

pub fn split(sep: &str, s: &str) -> List<Arc<str>> {
    match sep {
        "" => s.chars().map(|c| Arc::from(c.encode_utf8(&mut [0; 4]) as &str)).collect(),
        _ => s.split(sep).map(Arc::from).collect(),
    }
}

pub fn join(sep: &str, l: List<Arc<str>>) -> Arc<str> {
    l.0.join(sep).into()
}

pub fn find(part: &str, s: &str) -> Option<i64> {
    s.find(part).map(|at| length(&s[..at]))
}

/// The position `n` of something `length` long, a negative one counted from the end, within it.
pub(crate) fn position(n: i64, length: i64) -> i64 {
    if n < 0 { (n + length).max(0) } else { n.min(length) }
}

/// A negative position counts from the end, as in Python.
pub fn slice(from: i64, to: i64, s: &str) -> Arc<str> {
    let length = length(s);
    let (from, to) = (position(from, length), position(to, length));
    if from >= to { return "".into() }
    s[at_char(from, s)..at_char(to, s)].into()
}

pub fn reverse(s: &str) -> Arc<str> {
    s.chars().rev().collect::<String>().into()
}

/// The byte where character `n` starts, the end where `s` has no more; a negative `n` counts as 0.
fn at_char(n: i64, s: &str) -> usize {
    let n = usize::try_from(n.max(0)).unwrap_or(usize::MAX);
    s.char_indices().nth(n).map_or(s.len(), |(at, _)| at)
}

pub fn take(n: i64, s: &str) -> Arc<str> {
    s[..at_char(n, s)].into()
}

pub fn drop(n: i64, s: &str) -> Arc<str> {
    s[at_char(n, s)..].into()
}

pub fn upper(s: &str) -> Arc<str> {
    s.to_uppercase().into()
}

pub fn lower(s: &str) -> Arc<str> {
    s.to_lowercase().into()
}

pub fn trim(s: &str) -> Arc<str> {
    s.trim().into()
}

pub fn starts_with(part: &str, s: &str) -> i64 {
    s.starts_with(part) as i64
}

pub fn ends_with(part: &str, s: &str) -> i64 {
    s.ends_with(part) as i64
}

pub fn contains(part: &str, s: &str) -> i64 {
    s.contains(part) as i64
}

pub fn replace(from: &str, to: &str, s: &str) -> Arc<str> {
    s.replace(from, to).into()
}

pub fn lines(s: &str) -> List<Arc<str>> {
    s.lines().map(Arc::from).collect()
}

/// `s` `n` times; "" for `n` below 1.
pub fn repeat(n: i64, s: &str) -> Arc<str> {
    let n = usize::try_from(n.max(0)).unwrap_or(usize::MAX);
    if s.is_empty() || n == 0 {
        return "".into();
    }
    let bytes = s.len().checked_mul(n).unwrap_or_else(|| super::list::out_of_memory::<u8>(usize::MAX));
    let mut out = String::new();
    if out.try_reserve_exact(bytes).is_err() {
        super::list::out_of_memory::<u8>(bytes);
    }
    for _ in 0..n {
        out.push_str(s);
    }
    out.into()
}

/// Decimal digits with a `+` or `-` before them or not, and nothing else.
pub fn parse(s: &str) -> Option<i64> {
    s.parse().ok()
}

/// A decimal number with or without a sign, a point and an exponent, or `inf`, `infinity` or `nan`.
pub fn parse_f64(s: &str) -> Option<f64> {
    s.parse().ok()
}

/// `-` for a negative integer, else "", and its magnitude.
#[inline]
fn sign_magnitude<A, N: Number<A>>(cx: &Cx, n: &N, x: &A) -> Result<(&'static str, u64), Error> {
    let bits = n.bits(cx, x)?;
    Ok(match bits < 0 && n.kind(cx, x)? == SIGNED {
        true => ("-", bits.unsigned_abs()),
        false => ("", bits as u64),
    })
}

/// `bitwise` keeps floats out.
pub fn hex<A, B: Bitwise<A>, N: Number<A>>(cx: &Cx, _: &B, n: &N, x: A) -> Result<Arc<str>, Error> {
    let (sign, magnitude) = sign_magnitude(cx, n, &x)?;
    Ok(format!("{sign}{magnitude:x}").into())
}

/// `bitwise` keeps floats out.
pub fn bin<A, B: Bitwise<A>, N: Number<A>>(cx: &Cx, _: &B, n: &N, x: A) -> Result<Arc<str>, Error> {
    let (sign, magnitude) = sign_magnitude(cx, n, &x)?;
    Ok(format!("{sign}{magnitude:b}").into())
}

/// The most digits after the point an `f64` has in decimal.
const F64_DIGITS: usize = 1074;

/// Rust's `{:.N}` rounds the exact value, but halves to even; `round` takes them away from 0.
pub fn fixed(digits: i64, x: f64) -> Arc<str> {
    if !x.is_finite() {
        return super::float::show(x);
    }
    let digits = usize::try_from(digits.max(0)).unwrap_or(usize::MAX);
    let exact = digits.min(F64_DIGITS);
    let mut shown = format!("{x:.exact$}");
    if is_half(exact, x) && format!("{x:.0$}", exact + 1).starts_with(&shown) {
        // Rounded toward 0 to an even last digit, so one more never carries.
        let last = shown.pop().map_or('1', |c| (c as u8 + 1) as char);
        shown.push(last);
    }
    match digits - exact {
        0 => shown.into(),
        zeros => [&*shown, &*repeat(i64::try_from(zeros).unwrap_or(i64::MAX), "0")].concat().into(),
    }
}

/// Whether `x` lies halfway between two numbers of `digits` decimals: its last binary digit after the
/// point is then the one at `digits + 1`. Two factors, since 2^(digits + 1) may be past `f64`.
fn is_half(digits: usize, x: f64) -> bool {
    let places = digits as i32 + 1;
    let first = places / 2;
    (x.abs() * 2f64.powi(first) * 2f64.powi(places - first)) % 2.0 == 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `x`'s exact decimal text cut at `digits`, one added to the last where the rest is a half or more.
    fn rounded(digits: usize, x: f64) -> String {
        let exact = format!("{:.1080}", x.abs());
        let point = exact.find('.').unwrap();
        let mut kept: Vec<u8> = exact.bytes().filter(|b| *b != b'.').take(point + digits).collect();
        if exact.as_bytes()[point + 1 + digits] >= b'5' {
            let nines = kept.iter().rev().take_while(|b| **b == b'9').count();
            let at = kept.len() - nines;
            kept[at..].fill(b'0');
            match at {
                0 => kept.insert(0, b'1'),
                _ => kept[at - 1] += 1,
            }
        }
        let mut out = String::from_utf8(kept).unwrap();
        if digits > 0 {
            out.insert(out.len() - digits, '.');
        }
        if x.is_sign_negative() { format!("-{out}") } else { out }
    }

    #[test]
    fn fixed_rounds_the_exact_value_halves_away_from_0() {
        let mut xs = vec![0.0, 5e-324, 2.2250738585072014e-308, f64::MAX, 9.995, 0.35, 1.005, 4503599627370495.5];
        xs.extend((0..4000).map(|i| i as f64 / 64.0));
        xs.extend((0..4000).map(|i| i as f64 / 1000.0));
        let mut bits = 1u64;
        for _ in 0..2000 {
            bits = bits.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            xs.push(f64::from_bits(bits));
        }
        for x in xs.into_iter().filter(|x| x.is_finite()) {
            for digits in [0, 1, 2, 3, 5, 17, 1073, 1074] {
                assert_eq!(&*fixed(digits as i64, x), rounded(digits, x), "{digits} {x:?}");
                assert_eq!(&*fixed(digits as i64, -x), rounded(digits, -x), "{digits} -{x:?}");
            }
        }
    }

    #[test]
    fn fixed_pads_past_the_digits_of_an_f64() {
        let t = fixed(70000, -0.5);
        assert_eq!(t.len(), 70003);
        assert!(t.starts_with("-0.5") && t[4..].bytes().all(|b| b == b'0'));
    }

    fn texts(l: &List<Arc<str>>) -> Vec<&str> {
        l.iter().map(|t| &**t).collect()
    }

    #[test]
    fn lines_end_at_each_line_end_and_drop_a_return_before_it() {
        assert_eq!(texts(&lines("a\nb\r\n\nc\n")), ["a", "b", "", "c"]);
        assert_eq!(texts(&lines("a\n\n")), ["a", ""]);
        assert_eq!(texts(&lines("\n")), [""]);
        assert_eq!(texts(&lines("a\rb")), ["a\rb"]);
        assert!(lines("").is_empty());
    }

    #[test]
    fn trim_drops_line_ends_and_tabs() {
        assert_eq!(&*trim("\t a \r\n"), "a");
    }
}
