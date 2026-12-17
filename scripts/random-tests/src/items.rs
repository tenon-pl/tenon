//! The top-level items of a generated module, each with a key that is the same for items rustc accepts
//! alike: the item's text with its numbered names counted from 0 and the values of its literals left
//! out, then the text of what it names of the module (of functions, the signature).

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

pub struct Item {
    pub key: String,
    pub text: String,
    /// The text with the body of each function left out, for an item known to be accepted.
    pub bare: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Name,
    Number,
    Text,
    /// A comment, which no key counts.
    Comment,
    Sign,
}

#[derive(Clone, Copy, Debug)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    start: usize,
}

const NUMBERS: [&str; 14] = ["u8", "u16", "u32", "u64", "u128", "i8", "i16", "i32", "i64", "i128", "f32", "f64", "usize", "isize"];

fn tokens(s: &str) -> Vec<Token<'_>> {
    let b = s.as_bytes();
    let word = |mut i: usize| {
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        i
    };
    let quoted = |mut i: usize, q: u8| {
        while b[i] != q {
            i += if b[i] == b'\\' { 2 } else { 1 };
        }
        i + 1
    };
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let next = |n: usize| b.get(i + n).copied().unwrap_or(0);
        // A negative number, `(-5i64)`, is a number as `5i64` is.
        if b[i] == b'(' && next(1) == b'-' && next(2).is_ascii_digit() {
            let end = word(i + 2);
            if b.get(end) == Some(&b')') {
                out.push(Token { kind: Kind::Number, text: &s[i + 2..end], start: i });
                i = end + 1;
                continue;
            }
        }
        let (kind, end) = match b[i] {
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b'/' if next(1) == b'/' => (Kind::Comment, s[i..].find('\n').map_or(b.len(), |n| i + n)),
            b'"' => (Kind::Text, quoted(i + 1, b'"')),
            b'\'' if next(1) == b'\\' || next(2) == b'\'' || !next(1).is_ascii() => (Kind::Text, quoted(i + 1, b'\'')),
            b'\'' => (Kind::Name, word(i + 1)),
            c if c.is_ascii_digit() => {
                let mut end = word(i);
                let place = out.last().is_some_and(|t| t.text == ".");
                if !place && b.get(end) == Some(&b'.') && b.get(end + 1).is_some_and(u8::is_ascii_digit) {
                    end = word(end + 1);
                }
                if !place && b[end - 1] == b'e' && b.get(end) == Some(&b'-') {
                    end = word(end + 1);
                }
                (Kind::Number, end)
            }
            c if c.is_ascii_alphabetic() || c == b'_' => (Kind::Name, word(i)),
            _ => (Kind::Sign, i + 1),
        };
        out.push(Token { kind, text: &s[i..end], start: i });
        i = end;
    }
    out
}

fn opens(t: &Token) -> bool {
    t.kind == Kind::Sign && matches!(t.text, "{" | "(" | "[")
}

fn closes(t: &Token) -> bool {
    t.kind == Kind::Sign && matches!(t.text, "}" | ")" | "]")
}

/// The place after the bracket that closes the one at `open`.
fn closed(ts: &[Token], open: usize) -> usize {
    let mut depth = 0;
    for (i, t) in ts.iter().enumerate().skip(open) {
        depth += opens(t) as usize;
        depth -= closes(t) as usize;
        if depth == 0 {
            return i + 1;
        }
    }
    panic!("an unclosed bracket in generated Rust")
}

/// The tokens of each item: an item ends with a `;` or a `}` outside brackets.
fn split(ts: &[Token]) -> Vec<Range<usize>> {
    let (mut out, mut start, mut i) = (Vec::new(), 0, 0);
    while i < ts.len() {
        let end = if opens(&ts[i]) { closed(ts, i) } else { i + 1 };
        let end = if ts[end - 1].text == "}" && ts.get(end).is_some_and(|t| t.text == ";") { end + 1 } else { end };
        if matches!(ts[end - 1].text, "}" | ";") && ts[end - 1].kind == Kind::Sign {
            out.push(start..end);
            start = end;
        }
        i = end;
    }
    out
}

/// The tokens between the braces of each function of the item `ts`.
fn bodies(ts: &[Token]) -> Vec<Range<usize>> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i + 1 < ts.len() {
        if ts[i].text == "fn" && ts[i + 1].kind == Kind::Name {
            while ts[i].text != "{" {
                i = if matches!(ts[i].text, "(" | "[") { closed(ts, i) } else { i + 1 };
            }
            let end = closed(ts, i);
            out.push(i + 1..end - 1);
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// Whether `name` is one the generator counts, as `f0`, `show_3` or `'a1`.
fn counted(name: &str) -> bool {
    name.ends_with(|c: char| c.is_ascii_digit()) && !NUMBERS.contains(&name)
}

/// The names the item `ts` defines; for an `impl`, the counted names of the type it is of.
fn defines<'a>(ts: &[Token<'a>]) -> Vec<&'a str> {
    let Some(at) = ts.iter().position(|t| t.kind == Kind::Name && matches!(t.text, "impl" | "fn" | "struct" | "enum" | "static" | "const" | "type" | "trait")) else { return Vec::new() };
    if ts[at].text != "impl" {
        return vec![ts[at + 1].text];
    }
    let head = &ts[at..ts.iter().position(|t| t.text == "{").unwrap_or(ts.len())];
    let names = |ts: &[Token<'a>]| ts.iter().filter(|t| t.kind == Kind::Name && counted(t.text)).map(|t| t.text).collect::<Vec<_>>();
    let of = head.iter().rposition(|t| t.text == "for").map_or(Vec::new(), |i| names(&head[i..]));
    if of.is_empty() { names(head) } else { of }
}

/// The key under construction: the numbers given to names, and the names still to be described.
struct Key<'a> {
    hash: DefaultHasher,
    names: HashMap<&'a str, usize>,
    counts: HashMap<&'a str, usize>,
    named: VecDeque<&'a str>,
}

impl<'a> Key<'a> {
    fn add(&mut self, ts: &[Token<'a>]) {
        for (i, t) in ts.iter().enumerate() {
            let before = |n: usize| i.checked_sub(n).map_or("", |i| ts[i].text);
            match t.kind {
                Kind::Comment => {}
                Kind::Name if counted(t.text) && !matches!(before(1), "." | ":") => {
                    let letters = t.text.trim_end_matches(|c: char| c.is_ascii_digit());
                    let n = *self.names.entry(t.text).or_insert_with(|| {
                        self.named.push_back(t.text);
                        let n = self.counts.entry(letters).or_insert(0);
                        *n += 1;
                        *n
                    });
                    (letters, n).hash(&mut self.hash);
                }
                // A source range (`&S0[3..7]`) and the number of a closure (`Some(2)`) are values too.
                Kind::Number => match NUMBERS.iter().find(|n| t.text.ends_with(*n)) {
                    Some(n) => n.hash(&mut self.hash),
                    None if before(3) == "Some" || before(2) == "Some" || is_range(ts, i) => "#".hash(&mut self.hash),
                    None => t.text.hash(&mut self.hash),
                },
                // The braces of a format string stand for its arguments.
                Kind::Text => (&t.text[..1], t.text.chars().filter(|c| matches!(c, '{' | '}')).collect::<String>()).hash(&mut self.hash),
                Kind::Name | Kind::Sign => t.text.hash(&mut self.hash),
            }
        }
    }
}

/// Whether the number at `i` is an end of the range of a source text, `S0[3..7]`.
fn is_range(ts: &[Token], i: usize) -> bool {
    let source = |k: usize| k > 0 && ts[k].text == "[" && ts[k - 1].text.strip_prefix('S').is_some_and(|n| n.parse::<usize>().is_ok());
    i > 0 && source(i - 1) || i > 3 && ts[i - 1].text == "." && ts[i - 2].text == "." && source(i - 4)
}

pub fn items(module: &str) -> Vec<Item> {
    let all = tokens(module);
    let parts: Vec<&[Token]> = split(&all).into_iter().map(|r| &all[r]).collect();
    let mut defined: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, ts) in parts.iter().enumerate() {
        for n in defines(ts) {
            defined.entry(n).or_default().push(i);
        }
    }
    let bodies: Vec<Vec<Range<usize>>> = parts.iter().map(|ts| bodies(ts)).collect();
    let span = |ts: &[Token], r: &Range<usize>| ts[r.start - 1].start + 1..ts[r.end].start;
    parts
        .iter()
        .enumerate()
        .map(|(i, ts)| {
            let mut key = Key { hash: DefaultHasher::new(), names: HashMap::new(), counts: HashMap::new(), named: VecDeque::new() };
            key.add(ts);
            let mut done = HashSet::new();
            while let Some(n) = key.named.pop_front() {
                for &j in defined.get(n).into_iter().flatten() {
                    if done.insert(j) {
                        let mut from = 0;
                        for r in &bodies[j] {
                            key.add(&parts[j][from..r.start]);
                            from = r.end;
                        }
                        key.add(&parts[j][from..]);
                    }
                }
            }
            let (start, end) = (ts[0].start, ts[ts.len() - 1].start + 1);
            let (mut bare, mut from) = (String::new(), start);
            for r in &bodies[i] {
                let body = span(ts, r);
                bare += &module[from..body.start];
                bare += " loop {} ";
                from = body.end;
            }
            bare += &module[from..end];
            Item { key: format!("{:016x}", key.hash.finish()), text: module[start..end].to_string(), bare }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(module: &str) -> Vec<String> {
        items(module).into_iter().map(|i| i.key).collect()
    }

    #[test]
    fn names_and_values_do_not_count() {
        let a = keys("fn f1(l2: u64) -> u64 { let l3 = g(l2, 5u64, \"a\"); l3 }");
        assert_eq!(a, keys("/// Doc.\nfn f4(l0: u64) -> u64 { let l7 = g(l0, 6u64, \"b;\"); l7 }"));
        assert_eq!(keys("fn f0() { g(5i64) }"), keys("fn f0() { g((-5i64)) }"));
        assert_ne!(keys("fn f0() { g(5i64) }"), keys("fn f0() { g((-l0)) }"));
        for other in [
            "fn f1(l2: u64) -> u64 { let l3 = g(l3, 5u64, \"a\"); l3 }",
            "fn f1(l2: u64) -> u64 { let l3 = g(l2, 5u32, \"a\"); l3 }",
            "fn f1(l2: u64) -> u64 { let l3 = g(l2, 5u64, \"{}\"); l3 }",
        ] {
            assert_ne!(a, keys(other));
        }
        assert_ne!(keys("fn f0(t0: T) { t0.0.1 }"), keys("fn f0(t0: T) { t0.0.2 }"));
        assert_eq!(keys("fn f0() { &S0[1..2], 1.5f64 }"), keys("fn f0() { &S0[3..44], 1e-5f64 }"));
    }

    #[test]
    fn the_signatures_of_what_is_named_count() {
        let top = |m: &str| keys(m).pop().unwrap();
        let a = top("fn f0(x: &u64) -> S0 { a } pub struct S0(u64); fn top() { f0(1) }");
        assert_eq!(a, top("pub struct S3(u64); fn f5(x: &u64) -> S3 { b } fn top() { f5(1) }"));
        assert_ne!(a, top("fn f0(x: u64) -> S0 { a } pub struct S0(u64); fn top() { f0(1) }"));
        assert_ne!(a, top("fn f0(x: &u64) -> S0 { a } pub struct S0(u32); fn top() { f0(1) }"));
        assert_ne!(a, top("fn f0(x: &u64) -> S0 { a } pub struct S0(u64); impl Copy for S0 {} fn top() { f0(1) }"));
    }

    #[test]
    fn bare_items_keep_signatures() {
        let i = items("use a::{b, c};\nimpl<'a> T for D0<'a> {\n    fn g(&self, c: char) -> [u8; 2] { if c == '}' { 1 } }\n}\n\nfn h() {}");
        let bare: Vec<&str> = i.iter().map(|i| i.bare.as_str()).collect();
        assert_eq!(bare, ["use a::{b, c};", "impl<'a> T for D0<'a> {\n    fn g(&self, c: char) -> [u8; 2] { loop {} }\n}", "fn h() { loop {} }"]);
    }
}
