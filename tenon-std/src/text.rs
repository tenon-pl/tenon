//! The Rust of the module `text`.

use super::List;
use std::sync::Arc;

pub fn length(s: &str) -> u64 {
    s.chars().count() as u64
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

pub fn find(part: &str, s: &str) -> Option<u64> {
    s.find(part).map(|at| length(&s[..at]))
}

pub fn slice(from: u64, to: u64, s: &str) -> Arc<str> {
    let byte = |n: u64| usize::try_from(n).ok().and_then(|n| s.char_indices().nth(n)).map_or(s.len(), |(at, _)| at);
    s.get(byte(from)..byte(to)).unwrap_or_default().into()
}
