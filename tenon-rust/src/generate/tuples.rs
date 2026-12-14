//! The Rust text of tuples: a Rust tuple up to 12 positions, more an `rt::Long`.

/// The most positions of a Rust tuple that Rust and `rt` implement their traits for.
pub(super) const FLAT: usize = 12;

/// The field holding position `k` of a tuple of `n`.
pub(super) fn field(k: usize, n: usize) -> String {
    let (parts, last) = match n {
        ..=FLAT => return k.to_string(),
        _ => (k / FLAT, (n - 1) / FLAT),
    };
    let at = "1.".repeat(parts);
    match parts == last {
        true => format!("{at}{}", k % FLAT),
        false => format!("{at}0.{}", k % FLAT),
    }
}

/// The type of a tuple of the types `xs`.
pub(super) fn tuple_ty(xs: &[String]) -> String {
    grouped(xs, spaced, '<', '>')
}

/// The tuple, an expression or a pattern, of the positions `xs`, `flat` writing a Rust tuple.
pub(super) fn tuple_of(xs: &[String], flat: fn(&[String]) -> String) -> String {
    grouped(xs, flat, '(', ')')
}

fn grouped(xs: &[String], flat: fn(&[String]) -> String, open: char, close: char) -> String {
    let parts: Vec<String> = xs.chunks(FLAT).map(flat).collect();
    let Some((last, first)) = parts.split_last() else { return flat(xs) };
    let first: String = first.iter().map(|p| format!("rt::Long{open}{p}, ")).collect();
    format!("{first}{last}{}", close.to_string().repeat(parts.len() - 1))
}

/// The names that the pattern it gives binds the positions of a tuple of `n` to: one for all of
/// more than 12, where the path `field` writes is the longer the later the position is.
pub(super) fn named(n: usize, mut name: impl FnMut(usize) -> String) -> Option<(String, Vec<String>)> {
    (n > FLAT).then(|| {
        let names: Vec<String> = (0..n).map(&mut name).collect();
        (tuple_of(&names, joined), names)
    })
}

pub(super) fn spaced(xs: &[String]) -> String {
    let xs: String = xs.iter().map(|x| format!("{x}, ")).collect();
    format!("({xs})")
}

pub(super) fn joined(xs: &[String]) -> String {
    format!("({},)", xs.join(", "))
}

/// Without the last comma, but for one position.
pub(super) fn bare(xs: &[String]) -> String {
    match xs.len() {
        1 => joined(xs),
        _ => format!("({})", xs.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_those_of_the_tuple_written() {
        for n in 2..=40 {
            let xs: Vec<String> = (0..n).map(|k| format!("x{k}")).collect();
            let t = tuple_of(&xs, joined);
            for (k, x) in xs.iter().enumerate() {
                let mut at = t.as_str();
                for f in field(k, n).split('.') {
                    let inner = at.strip_prefix("rt::Long(").or(at.strip_prefix('(')).unwrap();
                    at = part(inner, f.parse().unwrap());
                }
                assert_eq!(at, x, "{t}");
            }
        }
    }

    fn part(s: &str, k: usize) -> &str {
        let (mut depth, mut from, mut at) = (0, 0, 0);
        for (i, c) in s.char_indices() {
            match c {
                '(' => depth += 1,
                ')' if depth > 0 => depth -= 1,
                ',' | ')' if depth == 0 => {
                    if at == k {
                        return s[from..i].trim();
                    }
                    (from, at) = (i + 1, at + 1);
                }
                _ => {}
            }
        }
        panic!("{s} has no field {k}")
    }
}
