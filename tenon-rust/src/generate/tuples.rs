//! The Rust text of tuples: a Rust tuple up to 12 positions, more a balanced tree of `rt::Long`
//! over the groups of 12, so its types nest as deep as the logarithm of the length.

/// The most positions of a Rust tuple that Rust and `rt` implement their traits for.
pub(super) const FLAT: usize = 12;

/// The field holding position `k` of a tuple of `n`.
pub(super) fn field(k: usize, n: usize) -> String {
    if n <= FLAT {
        return k.to_string();
    }
    let (mut group, mut groups, mut at) = (k / FLAT, n.div_ceil(FLAT), String::new());
    while groups > 1 {
        let left = groups.div_ceil(2);
        match group < left {
            true => (at, groups) = (at + "0.", left),
            false => (at, group, groups) = (at + "1.", group - left, groups - left),
        }
    }
    format!("{at}{}", k % FLAT)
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
    match xs {
        [] => flat(xs),
        xs => nested(xs.chunks(FLAT).map(flat).collect(), open, close),
    }
}

/// The groups `parts` of the positions of a tuple, the first half of them the first of an
/// `rt::Long` and the rest the second.
fn nested(parts: Vec<String>, open: char, close: char) -> String {
    fn tree(parts: &[String], open: char, close: char) -> String {
        match parts {
            [one] => one.clone(),
            _ => {
                let (a, b) = parts.split_at(parts.len().div_ceil(2));
                format!("rt::Long{open}{}, {}{close}", tree(a, open, close), tree(b, open, close))
            }
        }
    }
    tree(&parts, open, close)
}

/// The pattern that takes a tuple of `n` apart and the expression of one with `puts`, each a position, its
/// pattern and its expression, in the place of those positions, in order: only the groups of 12 they are in are
/// taken apart.
pub(super) fn put_in(n: usize, puts: &[(usize, String, String)]) -> (String, String) {
    if n == 1 {
        return (puts[0].1.clone(), puts[0].2.clone());
    }
    let (mut pattern, mut expr, mut left) = (Vec::new(), Vec::new(), puts);
    for from in (0..n).step_by(FLAT) {
        let to = n.min(from + FLAT);
        let (here, rest) = left.split_at(left.iter().take_while(|p| p.0 < to).count());
        left = rest;
        if here.is_empty() {
            let name = format!("a{from}");
            pattern.push(name.clone());
            expr.push(name);
            continue;
        }
        let (mut ps, mut es): (Vec<String>, Vec<String>) = (from..to).map(|k| (format!("a{k}"), format!("a{k}"))).unzip();
        for (k, p, e) in here {
            (ps[k - from], es[k - from]) = (p.clone(), e.clone());
        }
        pattern.push(joined(&ps));
        expr.push(joined(&es));
    }
    (nested(pattern, '(', ')'), nested(expr, '(', ')'))
}

/// The names that the pattern it gives binds the positions of a tuple of `n` to: one for all of
/// more than 12, which `field` would reach by a path through the tree.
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
    fn values_are_put_in_the_tuple_written() {
        for (n, at) in [(1, vec![0]), (2, vec![1]), (12, vec![0, 11]), (13, vec![12]), (30, vec![3, 13, 14])] {
            let puts: Vec<(usize, String, String)> = at.iter().map(|k| (*k, "_".to_string(), format!("v{k}"))).collect();
            let (pattern, expr) = put_in(n, &puts);
            if n == 1 {
                assert_eq!((pattern.as_str(), expr.as_str()), ("_", "v0"));
                continue;
            }
            for k in 0..n {
                let (p, e) = (at_field(&pattern, k, n), at_field(&expr, k, n));
                match at.contains(&k) {
                    true => assert_eq!((p.as_deref(), e), (Some("_"), Some(format!("v{k}")))),
                    false => assert_eq!(p, e),
                }
            }
        }
    }

    /// The text of position `k` of the tuple `t` of `n`; none where its group is named whole.
    fn at_field(t: &str, k: usize, n: usize) -> Option<String> {
        let mut at = t;
        for f in field(k, n).split('.') {
            let inner = at.strip_prefix("rt::Long(").or(at.strip_prefix('('))?;
            at = part(inner, f.parse().unwrap());
        }
        Some(at.to_string())
    }

    #[test]
    fn fields_are_those_of_the_tuple_written() {
        for n in (2..=40).chain([61, 100, 3001]) {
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
