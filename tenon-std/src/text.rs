//! The Rust of the module `text`.

use super::List;
use std::sync::Arc;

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

/// A negative position counts from the end, as in Python.
pub fn slice(from: i64, to: i64, s: &str) -> Arc<str> {
    let length = length(s);
    let at = |n: i64| if n < 0 { (n + length).max(0) } else { n.min(length) };
    let byte = |n: i64| s.char_indices().nth(n as usize).map_or(s.len(), |(at, _)| at);
    let (from, to) = (at(from), at(to));
    if from >= to { return "".into() }
    s[byte(from)..byte(to)].into()
}
