//! A library that knows nothing of Tenon, which `tests/plain/plain.tn` declares for programs
//! compiled by `tenonc build`.

pub fn add(a: i64, b: i64) -> i64 {
    a.wrapping_add(b)
}

pub fn is_even(n: i64) -> i64 {
    (n % 2 == 0) as i64
}

pub fn vowels(s: &str) -> i64 {
    s.chars().filter(|c| "aeiou".contains(*c)).count() as i64
}

#[cfg(not(feature = "formal"))]
pub fn greet(name: &str) -> String {
    format!("hello, {name}")
}

#[cfg(feature = "formal")]
pub fn greet(name: &str) -> String {
    format!("good day, {name}")
}

pub fn shout(s: String) -> String {
    s.to_uppercase()
}

pub fn upto(n: i64) -> Vec<i64> {
    (1..=n).collect()
}

pub fn sum(xs: &[i64]) -> i64 {
    xs.iter().sum()
}

pub fn first_over(k: i64, xs: &[i64]) -> Option<i64> {
    xs.iter().copied().find(|x| *x > k)
}

pub fn diff(a: i64, b: i64) -> i64 {
    a - b
}

#[cfg(feature = "halves")]
pub fn half(x: f64) -> f64 {
    x / 2.0
}

pub mod words {
    pub fn count(s: &str) -> i64 {
        s.split_whitespace().count() as i64
    }
}

pub fn parse(s: &str) -> Result<i64, std::num::ParseIntError> {
    s.parse()
}

pub struct Odd(pub i64);

impl std::fmt::Display for Odd {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} is odd", self.0)
    }
}

pub fn check_even(n: i64) -> Result<(), Odd> {
    match n % 2 {
        0 => Ok(()),
        _ => Err(Odd(n)),
    }
}

pub mod nums {
    pub fn mid(a: u8, b: u8) -> u8 {
        ((a as u16 + b as u16) / 2) as u8
    }

    pub fn swap(x: u16) -> u16 {
        x.swap_bytes()
    }

    pub fn ones(x: u32) -> u32 {
        x.count_ones()
    }

    pub fn neg(x: i8) -> i8 {
        x.wrapping_neg()
    }

    pub fn widen(x: i16) -> i32 {
        x as i32 * 1000
    }

    pub fn total(xs: &[i32]) -> i64 {
        xs.iter().map(|x| *x as i64).sum()
    }

    pub fn smallest(xs: &[i64]) -> Option<i64> {
        xs.iter().copied().min()
    }

    pub fn evens(n: i64) -> Vec<i64> {
        (0..n).map(|k| 2 * k - n).collect()
    }

    pub fn area(r: f32) -> f32 {
        3.0 * r * r
    }

    pub fn offset(i: i64) -> i64 {
        i - 10
    }

    pub fn index(i: i64, xs: &[u8]) -> Option<u8> {
        usize::try_from(i).ok().and_then(|i| xs.get(i)).copied()
    }
}

/// A count that is neither `Clone` nor comparable.
pub struct Tally {
    n: i64,
}

pub fn tally(n: i64) -> Tally {
    Tally { n }
}

pub fn count(t: &Tally) -> i64 {
    t.n
}

pub fn bump(t: Tally) -> Tally {
    Tally { n: t.n + 1 }
}

#[derive(PartialEq, Debug)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl std::fmt::Display for Point {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "<{} {}>", self.x, self.y)
    }
}

pub fn point(x: i64, y: i64) -> Point {
    Point { x, y }
}

pub fn diagonal(n: i64) -> Vec<Point> {
    (0..n).map(|k| Point { x: k, y: k }).collect()
}

pub fn left(p: &Point) -> Option<Point> {
    (p.x > 0).then(|| Point { x: p.x - 1, y: p.y })
}

#[derive(Debug)]
pub enum Shape {
    Dot,
    Line(i64),
}

pub fn shape(n: i64) -> Shape {
    match n {
        0 => Shape::Dot,
        n => Shape::Line(n),
    }
}

impl Point {
    pub fn new(x: i64, y: i64) -> Point {
        Point { x, y }
    }

    pub fn norm(&self) -> i64 {
        self.x.abs() + self.y.abs()
    }

    pub fn moved(self, dx: i64) -> Point {
        Point { x: self.x + dx, ..self }
    }
}

pub fn sum_x(ps: &[Point]) -> i64 {
    ps.iter().map(|p| p.x).sum()
}

pub fn ys(ps: Vec<&Point>) -> Vec<i64> {
    ps.iter().map(|p| p.y).collect()
}

pub fn sum_counts(ts: Vec<Tally>) -> i64 {
    ts.iter().map(|t| t.n).sum()
}

pub fn count_or(t: Option<&Tally>) -> i64 {
    t.map_or(0, |t| t.n)
}

/// Functions of the Rust types a text, a list and a tuple are passed as and given back from.
pub mod shapes {
    use std::borrow::Cow;
    use std::path::{Path, PathBuf};

    #[allow(clippy::ptr_arg)]
    pub fn len_of(s: &String) -> i64 {
        s.len() as i64
    }

    pub fn ext(p: &Path) -> Option<String> {
        p.extension().map(|e| e.to_string_lossy().into_owned())
    }

    pub fn join(dir: PathBuf, file: &str) -> PathBuf {
        dir.join(file)
    }

    pub fn label(n: i64) -> Cow<'static, str> {
        match n {
            0 => Cow::Borrowed("none"),
            n => Cow::Owned(format!("{n} of them")),
        }
    }

    pub fn trimmed(s: Cow<str>) -> Box<str> {
        s.trim().into()
    }

    pub fn checksum(b: &[u8]) -> i64 {
        b.iter().map(|x| *x as i64).sum()
    }

    pub fn name() -> &'static str {
        "plain"
    }

    pub fn split(s: &str) -> Vec<String> {
        s.split(',').map(String::from).collect()
    }

    pub fn joined(xs: &[String]) -> String {
        xs.join("+")
    }

    pub fn longest(xs: &[&str]) -> Option<String> {
        xs.iter().max_by_key(|x| x.len()).map(|x| x.to_string())
    }

    pub fn upper_all(xs: Vec<String>) -> Vec<String> {
        xs.into_iter().map(|x| x.to_uppercase()).collect()
    }

    pub fn first_word(s: Option<&str>) -> Option<String> {
        s?.split_whitespace().next().map(String::from)
    }

    pub fn pair(s: &str) -> (String, i64) {
        (s.to_uppercase(), s.len() as i64)
    }

    pub fn weigh(p: (&str, i64)) -> i64 {
        p.0.len() as i64 * p.1
    }

    pub fn widest(xs: &[i64]) -> i64 {
        xs.iter().copied().max().unwrap_or(0)
    }

    pub fn chars_of<S: AsRef<str>>(s: S) -> i64 {
        s.as_ref().chars().count() as i64
    }
}

/// Functions that `tests/plain/literals.tn` and `words.tn` declare as converting literals.
pub mod literals {
    use super::{Point, Tally};

    /// The number of hexadecimal digits after `0x`, else of decimal ones, each worth its value.
    pub fn digit_sum(digits: &str) -> Result<i64, String> {
        let (digits, base) = digits.strip_prefix("0x").map_or((digits, 10), |d| (d, 16));
        match digits.chars().filter_map(|c| c.to_digit(base)).sum::<u32>() {
            0 => Err("its digits are all 0".into()),
            n => Ok(n as i64),
        }
    }

    pub fn tally(digits: &str) -> Result<Tally, std::num::ParseIntError> {
        digits.parse().map(|n| Tally { n })
    }

    pub fn percent(digits: &str) -> f64 {
        digits.parse::<f64>().unwrap_or(0.0) / 100.0
    }

    pub fn point(digits: &str) -> Option<Point> {
        let (x, y) = digits.split_once('.')?;
        Some(Point { x: x.parse().ok()?, y: y.parse().ok()? })
    }

    pub fn places(digits: &str) -> Vec<i64> {
        digits.chars().filter_map(|c| c.to_digit(10)).map(i64::from).collect()
    }

    pub fn told(digits: &str) -> (&str, i64) {
        (digits, digits.len() as i64)
    }

    /// A word, which a string literal is.
    pub struct Word(String);

    pub fn word(s: &str) -> Result<Word, String> {
        if s.contains(' ') { Err(format!("{s:?} is several words")) } else { Ok(Word(s.to_string())) }
    }

    pub fn letters(w: &Word) -> i64 {
        w.0.chars().count() as i64
    }

    pub fn text_of(w: &Word) -> &str {
        &w.0
    }
}

/// Functions that `tests/plain/ops.tn` declares as operators.
pub mod ops {
    use super::{Point, Tally};

    pub fn join(a: &str, b: &str) -> String {
        format!("{a}{b}")
    }

    pub fn chars_of_both<S: AsRef<str>, T: AsRef<str>>(a: S, b: T) -> i64 {
        (a.as_ref().chars().count() + b.as_ref().chars().count()) as i64
    }

    pub fn product(a: f64, b: f64) -> f64 {
        a * b
    }

    pub fn dot(a: &[i64], b: &[i64]) -> i64 {
        a.iter().zip(b).map(|(x, y)| x * y).sum()
    }

    pub fn both(a: (i64, String), b: (i64, &str)) -> (i64, String) {
        (a.0 + b.0, a.1 + b.1)
    }

    pub fn or_text(a: Option<&str>, b: &str) -> String {
        a.unwrap_or(b).to_string()
    }

    pub fn moved(a: &Point, b: &Point) -> Point {
        Point { x: a.x + b.x, y: a.y + b.y }
    }

    pub fn merged(a: Tally, b: Tally) -> Tally {
        Tally { n: a.n + b.n }
    }

    pub fn divided(a: i64, b: i64) -> Result<i64, String> {
        a.checked_div(b).ok_or_else(|| format!("{a} over {b}"))
    }

    pub fn pushed(l: &mut Vec<i64>, x: i64) {
        l.push(x);
    }

    pub fn popped(x: i64, l: &mut Vec<i64>) -> i64 {
        l.pop().unwrap_or(x)
    }

    pub fn agree(a: i64, b: i64) -> Result<(), String> {
        if a == b { Ok(()) } else { Err(format!("{a} is not {b}")) }
    }
}

/// Functions of lists, options and tuples nested in each other.
pub mod nested {
    use super::Point;

    pub fn lengths(s: &str) -> Vec<(String, i64)> {
        s.split(',').map(|w| (w.to_string(), w.len() as i64)).collect()
    }

    pub fn total(ps: &[(&str, i64)]) -> i64 {
        ps.iter().map(|(w, n)| w.len() as i64 * n).sum()
    }

    pub fn words(s: &str) -> Option<Vec<String>> {
        (!s.is_empty()).then(|| s.split(' ').map(String::from).collect())
    }

    pub fn count_words(ws: Option<Vec<String>>) -> i64 {
        ws.map_or(0, |ws| ws.len() as i64)
    }

    pub fn rows(n: i64) -> Vec<Vec<i64>> {
        (1..=n).map(|k| (1..=k).collect()).collect()
    }

    pub fn row_sums(rs: Vec<Vec<i64>>) -> Vec<i64> {
        rs.iter().map(|r| r.iter().sum()).collect()
    }

    pub fn firsts(xs: &[Option<(i64, String)>]) -> Vec<Option<i64>> {
        xs.iter().map(|x| x.as_ref().map(|(n, _)| *n)).collect()
    }

    pub fn tagged(ps: Vec<(&Point, &str)>) -> Vec<String> {
        ps.iter().map(|(p, t)| format!("{t}{p}")).collect()
    }
}

/// Functions giving values borrowed from their parameters.
pub mod borrowed {
    use std::path::Path;

    pub fn first_of(xs: &[String]) -> Option<&String> {
        xs.first()
    }

    pub fn rest(xs: &[i64]) -> &[i64] {
        xs.get(1..).unwrap_or(&[])
    }

    pub fn kept(xs: &[String], n: i64) -> &[String] {
        &xs[..usize::try_from(n).unwrap_or(0).min(xs.len())]
    }

    pub fn word_at(s: &str, i: i64) -> Option<&str> {
        s.split(' ').nth(usize::try_from(i).ok()?)
    }

    pub fn longest(ps: &[(String, i64)]) -> Option<&(String, i64)> {
        ps.iter().max_by_key(|p| p.1)
    }

    pub fn parent(p: &Path) -> &Path {
        p.parent().unwrap_or(p)
    }
}

/// Functions giving what Rust iterates over.
pub mod iters {
    pub fn below(n: i64) -> impl Iterator<Item = i64> {
        0..n
    }

    pub fn words_in(s: &str) -> impl Iterator<Item = &str> {
        s.split(' ')
    }

    pub fn indexed(xs: &[String]) -> impl Iterator<Item = (i64, &String)> {
        xs.iter().enumerate().map(|(k, x)| (k as i64, x))
    }

    pub fn sorted(xs: &[i64]) -> std::collections::BTreeSet<i64> {
        xs.iter().copied().collect()
    }
}

/// Functions taking Rust closures.
pub mod callbacks {
    pub fn apply(f: impl Fn(i64) -> i64, x: i64) -> i64 {
        f(x)
    }

    pub fn count_if(f: impl Fn(&str) -> i64, xs: &[String]) -> i64 {
        xs.iter().filter(|x| f(x) != 0).count() as i64
    }

    pub fn fold_with<F: FnMut(i64, i64) -> i64>(mut f: F, init: i64, xs: &[i64]) -> i64 {
        xs.iter().fold(init, |a, x| f(a, *x))
    }

    pub fn once(f: impl FnOnce(String) -> String, s: String) -> String {
        f(s)
    }

    pub fn norm_with(f: impl Fn(i64) -> super::Point, x: i64) -> i64 {
        f(x).norm()
    }
}

/// Functions whose signatures a declaration does not fit (`tests/plain/unfit.tn`).
pub mod unfit {
    pub fn bump(x: &mut i64) -> i64 {
        *x += 1;
        *x
    }

    pub fn shown(x: &dyn std::fmt::Display) -> String {
        x.to_string()
    }

    pub fn len(s: &str) -> i64 {
        s.len() as i64
    }

    #[allow(clippy::type_complexity)]
    pub fn wide(x: (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64)) -> (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) {
        x
    }

    pub fn pairs() -> Vec<(String, i64)> {
        Vec::new()
    }

    pub fn first(ps: &[super::Point]) -> &super::Point {
        &ps[0]
    }

    pub fn weigh(ps: &[(String, i64)]) -> i64 {
        ps.iter().map(|(s, n)| s.len() as i64 * n).sum()
    }

    pub fn one(a: i64) -> i64 {
        a
    }

    pub fn apply(f: impl Fn(i64) -> i64, x: i64) -> i64 {
        f(x)
    }

    pub fn keep(f: impl Fn(i64) -> i64 + 'static, x: i64) -> i64 {
        f(x)
    }

    pub fn plus(a: i64, b: i64) -> i64 {
        a + b
    }

    pub fn both(a: &mut i64, b: &mut i64) -> i64 {
        *a + *b
    }

    pub fn width<T>() -> i64 {
        std::mem::size_of::<T>() as i64
    }

    pub fn pick<'a>(f: impl Fn(i64) -> i64, xs: &'a [&'a str]) -> &'a str {
        xs[f(0) as usize]
    }

    pub unsafe fn risky(x: i64) -> i64 {
        x
    }

    pub fn sized(n: usize) -> usize {
        n
    }

    pub fn flag(n: u32) -> bool {
        n != 0
    }

    pub fn widths(xs: &[u32]) -> Vec<u32> {
        xs.to_vec()
    }

    pub fn count_true(f: impl Fn(&str) -> bool, xs: &[String]) -> i64 {
        xs.iter().filter(|x| f(x)).count() as i64
    }

    pub fn halved(x: &mut u32) {
        *x /= 2;
    }
}

/// Functions of trait objects.
pub mod dyns {
    use std::fmt::{Debug, Display};

    pub fn shown(x: &dyn Display) -> String {
        format!("<{x}>")
    }

    pub fn debugged(x: &dyn Debug) -> String {
        format!("{x:?}")
    }

    pub trait Figure: Debug {
        fn area(&self) -> i64;
    }

    #[derive(Debug)]
    pub struct Square(pub i64);

    #[derive(Debug)]
    pub struct Rect(pub i64, pub i64);

    impl Figure for Square {
        fn area(&self) -> i64 {
            self.0 * self.0
        }
    }

    impl Figure for Rect {
        fn area(&self) -> i64 {
            self.0 * self.1
        }
    }

    pub fn figure(w: i64, h: i64) -> Box<dyn Figure> {
        match w == h {
            true => Box::new(Square(w)),
            false => Box::new(Rect(w, h)),
        }
    }

    pub fn area_of(f: &dyn Figure) -> i64 {
        f.area()
    }

    pub fn into_area(f: Box<dyn Figure>) -> i64 {
        f.area()
    }
}

/// Generic functions, on values of any Rust type.
pub mod generic {
    pub fn count<T>(xs: &[T]) -> i64 {
        xs.len() as i64
    }

    pub fn twice<T: Clone>(x: &T) -> Vec<T> {
        vec![x.clone(), x.clone()]
    }

    pub fn last<T: Clone>(xs: &[T]) -> Option<T> {
        xs.last().cloned()
    }
}

/// Functions changing what a `&mut` parameter borrows.
pub mod muts {
    pub fn push(x: i64, xs: &mut Vec<i64>) {
        xs.push(x);
    }

    pub fn bump(n: &mut i64) -> i64 {
        *n += 1;
        *n * 10
    }

    pub fn upper(s: &mut String) {
        s.make_ascii_uppercase();
    }

    pub fn zero(xs: &mut [i64]) {
        xs.fill(0);
    }

    pub fn lower(s: &mut str) {
        s.make_ascii_lowercase();
    }

    pub fn grow(t: &mut super::Tally) -> i64 {
        t.n += 1;
        t.n
    }

    pub fn halve(a: &mut Vec<i64>, b: &mut Vec<i64>) {
        let half = a.len() / 2;
        b.extend(a.drain(half..));
    }

    pub fn tick(n: &mut i64, s: &mut String) -> i64 {
        *n += 1;
        s.push('!');
        *n * 100
    }

    pub fn fill(s: &mut Option<String>) -> Result<(), String> {
        match s {
            Some(_) => Err("already full".into()),
            None => {
                *s = Some("full".into());
                Ok(())
            }
        }
    }
}

/// Functions whose parameters rustc infers no Rust type for, declared with `@rust TYPE`.
pub mod impls {
    pub fn chars(s: impl AsRef<str>) -> i64 {
        s.as_ref().chars().count() as i64
    }

    pub fn sum_all(xs: impl AsRef<[i64]>) -> i64 {
        xs.as_ref().iter().sum()
    }

    pub fn doubled(n: impl Into<i64>) -> i64 {
        n.into() * 2
    }

    pub fn norm_of(p: impl std::borrow::Borrow<super::Point>) -> i64 {
        p.borrow().norm()
    }

    pub fn framed(x: impl std::fmt::Display) -> String {
        format!("[{x}]")
    }

    pub fn extend_to(xs: &mut impl Extend<i64>, n: i64) {
        xs.extend(1..=n);
    }
}

/// A function per Rust type a value is passed as or given from (`tests/plain/forms.tn`), each
/// writing what it is given by Debug.
pub mod forms {
    use super::Tally;
    use std::borrow::Cow;
    use std::collections::VecDeque;
    use std::fmt::Display;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    macro_rules! takes {
        ($($name:ident($t:ty);)*) => {$(
            #[allow(clippy::ptr_arg)]
            pub fn $name(x: $t) -> String {
                format!("{x:?}")
            }
        )*};
    }

    takes! {
        num_ref(&i64);
        num_i64(i64);
        i64_ref(&i64);
        u64_own(u64);
        u64_ref(&u64);
        f32_ref(&f32);
        text_box(Box<str>);
        text_bytes(Vec<u8>);
        text_arc(Arc<str>);
        text_arc_ref(&Arc<str>);
        opt_str(Option<&str>);
        opt_string(Option<String>);
        opt_path(Option<&Path>);
        opt_path_buf(Option<PathBuf>);
        opt_arc(Option<Arc<str>>);
        opt_arc_ref(Option<&Arc<str>>);
        strs(Vec<&str>);
        strings(Vec<String>);
        path_bufs(Vec<PathBuf>);
        arcs(Vec<Arc<str>>);
        arc_slice(&[Arc<str>]);
        num_slice(&[i64]);
        u64_own_slice(&[u64]);
        opt_u64_own(Option<u64>);
        u32s(Vec<u32>);
        u8_slice(&[u8]);
        opt_num(Option<i64>);
        opt_num_ref(Option<&i64>);
        opt_u32(Option<u32>);
        i64s(Vec<i64>);
        f64s(&Vec<f64>);
        opt_i8(Option<i8>);
        opt_i8_ref(Option<&i8>);
        tuple((i64, u8, &Path, Option<&str>));
        nested_texts(Vec<(Box<str>, Cow<str>, &Path, PathBuf, Arc<str>)>);
        nested_nums(&[Option<(i64, u32, u8)>]);
        nested_opt(Option<Option<Vec<i64>>>);
        tuple12((i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64));
        tuples12(Vec<(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64)>);
    }

    macro_rules! changes {
        ($($name:ident($t:ty);)*) => {$(
            pub fn $name(x: &mut $t) -> String {
                format!("{x:?}")
            }
        )*};
    }

    changes! {
        mut_i64(i64);
        mut_u64(u64);
        mut_u32(u32);
        mut_i16(i16);
        mut_path(PathBuf);
        mut_tuple((i64, String, Option<u8>, Vec<PathBuf>, i64, i64, i64));
    }

    macro_rules! gives {
        ($($name:ident($t:ty);)*) => {$(
            pub fn $name(x: $t) -> $t {
                x
            }
        )*};
    }

    gives! {
        back_i64(i64);
        back_u64(u64);
        back_u32(u32);
        back_opt(Option<i64>);
        back_opt_u64(Option<u64>);
        back_list(Vec<i64>);
        back_list_u64(Vec<u64>);
    }

    /// `f` of `x`, a closure on `i64`.
    pub fn back_by(f: impl Fn(i64) -> i64, x: i64) -> i64 {
        f(x)
    }

    pub fn displayed(x: &dyn Display) -> String {
        format!("{x}")
    }

    pub fn taken(t: Option<Tally>) -> i64 {
        t.map_or(0, |t| super::count(&t))
    }

    pub fn all<T>(xs: Vec<T>) -> Vec<T> {
        xs
    }

    pub fn arc() -> Arc<str> {
        "arc".into()
    }

    /// A path with a part that is not UTF-8.
    pub fn odd_path() -> PathBuf {
        #[cfg(windows)]
        let odd: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x61, 0xd800]);
        #[cfg(not(windows))]
        let odd: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0x61, 0xff]);
        odd.into()
    }

    #[allow(clippy::borrowed_box)]
    pub fn first_box(_: &str) -> &'static Box<str> {
        static B: std::sync::LazyLock<Box<str>> = std::sync::LazyLock::new(|| "box".into());
        &B
    }

    pub fn path_ref() -> &'static PathBuf {
        static P: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(|| "path".into());
        &P
    }

    pub fn largest(xs: &[i64]) -> &i64 {
        xs.iter().max().unwrap_or(&0)
    }

    pub fn whole(xs: &Vec<i64>) -> &Vec<i64> {
        xs
    }

    pub fn last_f64(xs: &[f64]) -> Option<&f64> {
        xs.last()
    }

    pub fn queue(n: i64) -> VecDeque<(i64, Option<i64>)> {
        (0..n).map(|k| (k, (k > 0).then_some((k % 2 == 0) as i64))).collect()
    }
}

/// Functions whose Rust tuples have more than 12 positions.
pub mod long {
    use super::Tally;
    use std::fmt::Write;

    type Nums = (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64);

    /// Each position passed as another Rust type.
    #[allow(clippy::type_complexity)]
    pub fn told(t: (&i64, &str, String, i64, i64, i64, Option<&str>, Vec<String>, i64, i64, i64, i64, (i64, i64))) -> String {
        let mut s = format!("{} {} {} {} {} {}", t.0, t.1, t.2, t.3, t.4, t.5);
        write!(s, " {:?} {:?} {} {} {} {} {:?}", t.6, t.7, t.8, t.9, t.10, t.11, t.12).unwrap();
        s
    }

    pub fn from(n: i64) -> Nums {
        (n, n + 1, n + 2, n + 3, n + 4, n + 5, n + 6, n + 7, n + 8, n + 9, n + 10, n + 11, n + 12)
    }

    /// Positions borrowed from `s`.
    #[allow(clippy::type_complexity)]
    pub fn pieces(s: &str) -> Result<(&str, Option<&str>, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, (Vec<&str>, Nums)), std::num::ParseIntError> {
        let n = s.split(' ').next().unwrap_or("").parse()?;
        Ok((s, s.split(' ').nth(1), s.len() as i64, 1, 1, 2, 3, 4, 5, 6, 7, 8, (s.split(' ').collect(), from(n))))
    }

    /// The sum of both, the long one inside a short one.
    pub fn both(t: (i64, Nums)) -> (Nums, i64) {
        let n = t.1;
        (n, t.0 + n.0 + n.12)
    }

    /// The count of the last position, a value held in an `Rc`.
    pub fn counted(t: (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, &Tally)) -> i64 {
        t.0 + super::count(t.12)
    }

    pub fn swap<A, B>(t: (A, B)) -> (B, A) {
        (t.1, t.0)
    }

    pub fn apply(f: impl Fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64, x: i64) -> i64 {
        f(x, x + 1, x + 2, x + 3, x + 4, x + 5, x + 6, x + 7, x + 8, x + 9, x + 10, x + 11, x + 12)
    }

    /// A long tuple beside the value after the call of a `&mut`.
    pub fn step(n: &mut i64) -> Nums {
        *n += 1;
        from(*n)
    }

    /// Values after the call that make a long tuple with the result.
    #[allow(clippy::too_many_arguments)]
    pub fn steps(a: &mut i64, b: &mut i64, c: &mut i64, d: &mut i64, e: &mut i64, f: &mut i64, g: &mut i64, h: &mut i64, i: &mut i64, j: &mut i64, k: &mut i64, l: &mut i64) -> i64 {
        let all = [a, b, c, d, e, f, g, h, i, j, k, l];
        let n = all.len();
        all.into_iter().for_each(|x| *x += 1);
        n as i64
    }

    /// A label of `t`, which a conversion of a program calls.
    pub fn label(t: (&str, i64)) -> String {
        format!("{}{}", t.0, t.1)
    }

    pub fn labels(ts: &[(&str, i64)]) -> String {
        ts.iter().map(|t| label(*t)).collect()
    }

    pub fn pushed(xs: &mut Vec<i64>) {
        xs.push(xs.len() as i64)
    }

    pub fn size(xs: impl AsRef<[i64]>) -> String {
        format!("size {}", xs.as_ref().len())
    }
}

/// Types declared with what they are not (`tests/plain/unfit_path.tn`, `unfit_type.tn`), and
/// other names of the types of `same.tn`.
pub mod kinds {
    pub use super::Point as Spot;
    pub type Place = super::Point;
    pub type Figure = Box<dyn super::dyns::Figure>;

    #[allow(dead_code)]
    struct Hidden;

    pub struct Pair<A, B>(pub A, pub B);

    pub struct Borrowed<'a>(pub &'a str);

    /// A count that is `Copy`, no `Word`.
    #[derive(Clone, Copy)]
    pub struct Count(pub i64);

    pub fn new<T>() -> T {
        unimplemented!()
    }

    pub fn used<T>(_: &T) -> i64 {
        0
    }
}

/// A type whose `==` and `show` are not those of every value: `tests/plain/lengths.tn`.
pub mod lengths {
    #[derive(PartialEq)]
    pub struct Length(f64);

    pub fn metres(x: f64) -> Length {
        Length(x)
    }

    pub fn shown(l: &Length) -> Result<String, &'static str> {
        match l.0.is_nan() {
            true => Err("no length"),
            false => Ok(format!("{}m", l.0)),
        }
    }
}

/// Functions that give and take a `Result`, which `tests/plain/results.tn` declares.
pub mod results {
    use std::num::ParseIntError;
    use std::path::PathBuf;

    /// Neither `Clone` nor `Display`.
    pub struct Job(pub i64);

    pub fn job(n: i64) -> Job {
        Job(n)
    }

    pub fn number(j: &Job) -> i64 {
        j.0
    }

    pub struct Refused(pub i64);

    impl std::fmt::Display for Refused {
        fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "refused: {}", self.0)
        }
    }

    pub fn parse(s: &str) -> Result<i64, ParseIntError> {
        s.parse()
    }

    /// Refuses what is longer than three characters.
    pub fn parse_short(s: &str) -> Result<Result<i64, ParseIntError>, Refused> {
        match s.len() {
            ..4 => Ok(s.parse()),
            n => Err(Refused(n as i64)),
        }
    }

    pub fn each(l: &[String]) -> Vec<Result<i64, ParseIntError>> {
        l.iter().map(|s| s.parse()).collect()
    }

    pub fn numbered<'a>(l: &'a [&'a str]) -> impl Iterator<Item = (i64, Option<Result<i64, &'a str>>)> {
        l.iter().enumerate().map(|(k, s)| (k as i64, (!s.is_empty()).then(|| s.parse().map_err(|_| *s))))
    }

    pub fn all(l: &[&str]) -> Result<Vec<i64>, ParseIntError> {
        l.iter().map(|s| s.parse()).collect()
    }

    pub fn found(k: i64, l: &[i64]) -> Result<Option<i64>, Refused> {
        match k < 0 {
            true => Err(Refused(k)),
            false => Ok(l.iter().copied().find(|x| *x > k)),
        }
    }

    pub fn job_of(n: i64) -> Result<Job, i64> {
        if n > 0 { Ok(Job(n)) } else { Err(n) }
    }

    pub fn no_job(n: i64) -> Result<i64, Job> {
        if n > 0 { Ok(n) } else { Err(Job(n)) }
    }

    pub fn paired(n: i64) -> Result<String, (i64, String)> {
        if n > 0 { Ok("x".repeat(n as usize)) } else { Err((n, "low".into())) }
    }

    pub fn perhaps(n: i64) -> Result<Vec<String>, Option<String>> {
        match n {
            1.. => Ok(vec!["a".into(); n as usize]),
            0 => Err(None),
            _ => Err(Some("low".into())),
        }
    }

    pub fn path_of(s: &str) -> Result<i64, PathBuf> {
        s.parse().map_err(|_| PathBuf::from(s))
    }

    pub fn same_text(s: &str) -> Result<&str, &str> {
        if s.len() % 2 == 0 { Ok(s) } else { Err(s) }
    }

    /// Errors of which one is written by `Display` and one is a path.
    pub fn both(s: &str) -> (Result<i64, PathBuf>, Vec<Result<i64, ParseIntError>>) {
        (path_of(s), vec![parse(s)])
    }

    pub fn deep(s: &str) -> Result<Result<i64, ParseIntError>, &'static str> {
        if s.is_empty() { Err("empty") } else { Ok(s.parse()) }
    }

    pub fn by_value(r: Result<i64, String>) -> String {
        format!("{r:?}")
    }

    pub fn by_ref(r: &Result<i64, String>) -> String {
        format!("{r:?}")
    }

    pub fn of_str(r: Result<i64, &str>) -> i64 {
        r.unwrap_or_else(|e| e.len() as i64)
    }

    pub fn job_ref(r: Result<&Job, &str>) -> i64 {
        r.map_or_else(|e| e.len() as i64, |j| j.0)
    }

    pub fn job_taken(r: Result<Job, String>) -> Job {
        r.unwrap_or_else(|e| Job(e.len() as i64))
    }

    pub fn job_in(r: &Result<Job, Job>) -> i64 {
        match r {
            Ok(j) => j.0,
            Err(j) => -j.0,
        }
    }

    pub fn list(rs: &[Result<i64, String>]) -> i64 {
        rs.iter().flatten().sum()
    }

    pub fn jobs(rs: Vec<Result<&Job, i64>>) -> i64 {
        rs.into_iter().map(|r| r.map_or_else(|n| n, |j| j.0)).sum()
    }

    pub fn perhaps_one(r: Option<Result<i64, &str>>) -> String {
        format!("{r:?}")
    }

    pub fn nested(r: Result<Vec<i64>, (i64, String)>) -> String {
        format!("{r:?}")
    }

    pub fn written(r: &dyn std::fmt::Debug) -> String {
        format!("{r:?}")
    }

    pub fn map_each(f: impl Fn(i64) -> Result<i64, String>, n: i64) -> Vec<Result<i64, String>> {
        (0..n).map(f).collect()
    }

    pub fn read_by(mut f: impl FnMut(Result<i64, ParseIntError>) -> String, l: &[&str]) -> Vec<String> {
        l.iter().map(|s| f(s.parse())).collect()
    }

    pub fn lists_by(f: impl Fn(i64) -> Vec<Result<String, i64>>, n: i64) -> i64 {
        (0..n).flat_map(f).map(|r| r.map_or_else(|n| n, |s| s.len() as i64)).sum()
    }

    pub fn rows_by(f: impl Fn(i64) -> Vec<(String, Option<i64>)>, n: i64) -> String {
        format!("{:?}", (0..n).map(f).collect::<Vec<_>>())
    }

    pub fn jobs_by(f: impl Fn(i64) -> Result<Job, i64>, n: i64) -> i64 {
        (0..n).map(|n| f(n).map_or_else(|n| n, |j| j.0)).sum()
    }

    pub fn settle(r: &mut Result<i64, String>) {
        if let Err(e) = r {
            *r = Ok(e.len() as i64);
        }
    }

    pub fn bump(r: &mut Result<i64, String>, by: &str) -> Result<i64, ParseIntError> {
        let n = by.parse::<i64>()?;
        let old = r.clone().unwrap_or(-1);
        *r = r.clone().map(|k| k + n);
        Ok(old)
    }

    pub fn or_why<A>(x: Option<A>, why: i64) -> Result<A, Refused> {
        x.ok_or(Refused(why))
    }

    pub fn turned<A, E>(r: Result<A, E>) -> Result<E, A> {
        match r {
            Ok(x) => Err(x),
            Err(e) => Ok(e),
        }
    }

    pub fn is_ok<A, E>(r: &Result<A, E>) -> i64 {
        r.is_ok() as i64
    }

    pub fn ok_in<A>(r: Result<&A, &str>, k: i64) -> i64 {
        r.map_or_else(|e| e.len() as i64, |_| k)
    }

    pub fn refs<A, E>(r: Result<&A, &E>) -> i64 {
        r.is_ok() as i64
    }

    pub fn job_or<A>(r: Result<&Job, A>, n: i64) -> i64 {
        r.map_or(n, |j| j.0)
    }

    pub fn texts<A>(r: Result<A, String>) -> i64 {
        r.err().map_or(0, |e| e.len() as i64)
    }

    pub fn oks<A>(rs: Vec<Result<A, String>>) -> i64 {
        rs.iter().filter(|r| r.is_ok()).count() as i64
    }

    pub fn same<A>(x: A) -> A {
        x
    }

    pub fn same_if<A>(k: i64, x: A) -> Result<A, Refused> {
        if k > 0 { Ok(x) } else { Err(Refused(k)) }
    }

    pub fn settled<A: Clone>(r: &mut Result<A, i64>, x: A) -> Result<A, Refused> {
        match std::mem::replace(r, Ok(x)) {
            Ok(x) => Ok(x),
            Err(n) => Err(Refused(n)),
        }
    }

    pub fn shown(r: impl std::fmt::Debug) -> String {
        format!("{r:?}")
    }
}

/// Functions whose `Result` does not fit the declarations of `tests/plain/unfit_results.tn`.
pub mod unfit_results {
    use super::results::{Job, Refused};

    pub fn checked(n: i64) -> Result<(), Refused> {
        if n > 0 { Ok(()) } else { Err(Refused(n)) }
    }

    pub fn all_checked(n: i64) -> Vec<Result<(), Refused>> {
        (0..n).map(checked).collect()
    }

    pub fn plain(n: i64) -> i64 {
        n
    }

    pub fn perhaps(n: i64) -> Option<i64> {
        Some(n)
    }

    pub fn size(n: i64) -> Result<usize, Refused> {
        usize::try_from(n).map_err(|_| Refused(n))
    }

    pub fn coded(n: i64) -> Result<i64, u8> {
        Err(n as u8)
    }

    pub fn silent(n: i64) -> Result<i64, Job> {
        Err(Job(n))
    }

    pub fn inside(n: i64) -> Vec<Result<i64, Refused>> {
        vec![Err(Refused(n))]
    }

    pub fn takes(r: Result<i64, i64>) -> i64 {
        r.unwrap_or_else(|e| e)
    }

    pub fn takes_plain(r: i64) -> i64 {
        r
    }

    pub fn takes_jobs(r: Result<&Job, i64>) -> i64 {
        r.map_or_else(|e| e, |j| j.0)
    }

    pub fn changes(r: &mut Result<i64, i64>) {
        *r = Ok(0);
    }

    pub fn giving(f: impl Fn(i64) -> Result<i64, i64>, n: i64) -> i64 {
        f(n).unwrap_or_else(|e| e)
    }

    pub fn taking(f: impl Fn(Result<i64, Job>) -> i64, n: i64) -> i64 {
        f(Err(Job(n)))
    }
}
