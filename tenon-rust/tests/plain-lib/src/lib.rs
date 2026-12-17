//! A library that knows nothing of Tenon, which `tests/plain/plain.tn` declares for programs
//! compiled by `tenonc build`.

pub fn add(a: u64, b: u64) -> u64 {
    a.wrapping_add(b)
}

pub fn is_even(n: u64) -> bool {
    n % 2 == 0
}

pub fn vowels(s: &str) -> usize {
    s.chars().filter(|c| "aeiou".contains(*c)).count()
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

pub fn upto(n: u64) -> Vec<u64> {
    (1..=n).collect()
}

pub fn sum(xs: &[u64]) -> u64 {
    xs.iter().sum()
}

pub fn first_over(k: u64, xs: &[u64]) -> Option<u64> {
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
    pub fn count(s: &str) -> usize {
        s.split_whitespace().count()
    }
}

pub fn parse(s: &str) -> Result<u64, std::num::ParseIntError> {
    s.parse()
}

pub struct Odd(pub u64);

impl std::fmt::Display for Odd {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} is odd", self.0)
    }
}

pub fn check_even(n: u64) -> Result<(), Odd> {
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

    pub fn offset(i: isize) -> isize {
        i - 10
    }

    pub fn index(i: usize, xs: &[u8]) -> Option<u8> {
        xs.get(i).copied()
    }
}

/// A count that is neither `Clone` nor comparable.
pub struct Tally {
    n: u64,
}

pub fn tally(n: u64) -> Tally {
    Tally { n }
}

pub fn count(t: &Tally) -> u64 {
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
    Line(u64),
}

pub fn shape(n: u64) -> Shape {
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

pub fn sum_counts(ts: Vec<Tally>) -> u64 {
    ts.iter().map(|t| t.n).sum()
}

pub fn count_or(t: Option<&Tally>) -> u64 {
    t.map_or(0, |t| t.n)
}

/// Functions of the Rust types a text, a list and a tuple are passed as and given back from.
pub mod shapes {
    use std::borrow::Cow;
    use std::path::{Path, PathBuf};

    #[allow(clippy::ptr_arg)]
    pub fn len_of(s: &String) -> usize {
        s.len()
    }

    pub fn ext(p: &Path) -> Option<String> {
        p.extension().map(|e| e.to_string_lossy().into_owned())
    }

    pub fn join(dir: PathBuf, file: &str) -> PathBuf {
        dir.join(file)
    }

    pub fn label(n: u64) -> Cow<'static, str> {
        match n {
            0 => Cow::Borrowed("none"),
            n => Cow::Owned(format!("{n} of them")),
        }
    }

    pub fn trimmed(s: Cow<str>) -> Box<str> {
        s.trim().into()
    }

    pub fn checksum(b: &[u8]) -> u64 {
        b.iter().map(|x| *x as u64).sum()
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

    pub fn pair(s: &str) -> (String, usize) {
        (s.to_uppercase(), s.len())
    }

    pub fn weigh(p: (&str, u64)) -> u64 {
        p.0.len() as u64 * p.1
    }

    pub fn widest(xs: &[usize]) -> usize {
        xs.iter().copied().max().unwrap_or(0)
    }

    pub fn chars_of<S: AsRef<str>>(s: S) -> usize {
        s.as_ref().chars().count()
    }
}

/// Functions of lists, options and tuples nested in each other.
pub mod nested {
    use super::Point;

    pub fn lengths(s: &str) -> Vec<(String, usize)> {
        s.split(',').map(|w| (w.to_string(), w.len())).collect()
    }

    pub fn total(ps: &[(&str, usize)]) -> usize {
        ps.iter().map(|(w, n)| w.len() * n).sum()
    }

    pub fn words(s: &str) -> Option<Vec<String>> {
        (!s.is_empty()).then(|| s.split(' ').map(String::from).collect())
    }

    pub fn count_words(ws: Option<Vec<String>>) -> usize {
        ws.map_or(0, |ws| ws.len())
    }

    pub fn rows(n: u64) -> Vec<Vec<u64>> {
        (1..=n).map(|k| (1..=k).collect()).collect()
    }

    pub fn row_sums(rs: Vec<Vec<usize>>) -> Vec<usize> {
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

    pub fn rest(xs: &[u64]) -> &[u64] {
        xs.get(1..).unwrap_or(&[])
    }

    pub fn kept(xs: &[String], n: usize) -> &[String] {
        &xs[..n.min(xs.len())]
    }

    pub fn word_at(s: &str, i: usize) -> Option<&str> {
        s.split(' ').nth(i)
    }

    pub fn longest(ps: &[(String, usize)]) -> Option<&(String, usize)> {
        ps.iter().max_by_key(|p| p.1)
    }

    pub fn parent(p: &Path) -> &Path {
        p.parent().unwrap_or(p)
    }
}

/// Functions giving what Rust iterates over.
pub mod iters {
    pub fn below(n: u64) -> impl Iterator<Item = u64> {
        0..n
    }

    pub fn words_in(s: &str) -> impl Iterator<Item = &str> {
        s.split(' ')
    }

    pub fn indexed(xs: &[String]) -> impl Iterator<Item = (usize, &String)> {
        xs.iter().enumerate()
    }

    pub fn sorted(xs: &[u64]) -> std::collections::BTreeSet<u64> {
        xs.iter().copied().collect()
    }
}

/// Functions taking Rust closures.
pub mod callbacks {
    pub fn apply(f: impl Fn(u64) -> u64, x: u64) -> u64 {
        f(x)
    }

    pub fn count_if(f: impl Fn(&str) -> bool, xs: &[String]) -> usize {
        xs.iter().filter(|x| f(x)).count()
    }

    pub fn fold_with<F: FnMut(u64, u64) -> u64>(mut f: F, init: u64, xs: &[u64]) -> u64 {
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
    pub fn bump(x: &mut u64) -> u64 {
        *x += 1;
        *x
    }

    pub fn shown(x: &dyn std::fmt::Display) -> String {
        x.to_string()
    }

    pub fn len(s: &str) -> usize {
        s.len()
    }

    #[allow(clippy::type_complexity)]
    pub fn wide(x: (u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64)) -> (u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) {
        x
    }

    pub fn pairs() -> Vec<(String, usize)> {
        Vec::new()
    }

    pub fn first(ps: &[super::Point]) -> &super::Point {
        &ps[0]
    }

    pub fn weigh(ps: &[(String, u64)]) -> u64 {
        ps.iter().map(|(s, n)| s.len() as u64 * n).sum()
    }

    pub fn one(a: u64) -> u64 {
        a
    }

    pub fn apply(f: impl Fn(u64) -> u64, x: u64) -> u64 {
        f(x)
    }

    pub fn keep(f: impl Fn(u64) -> u64 + 'static, x: u64) -> u64 {
        f(x)
    }

    pub fn plus(a: u64, b: u64) -> u64 {
        a + b
    }

    pub fn both(a: &mut u64, b: &mut u64) -> u64 {
        *a + *b
    }

    pub fn width<T>() -> usize {
        std::mem::size_of::<T>()
    }

    pub fn pick<'a>(f: impl Fn(u64) -> u64, xs: &'a [&'a str]) -> &'a str {
        xs[f(0) as usize]
    }

    pub unsafe fn risky(x: u64) -> u64 {
        x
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
        fn area(&self) -> u64;
    }

    #[derive(Debug)]
    pub struct Square(pub u64);

    #[derive(Debug)]
    pub struct Rect(pub u64, pub u64);

    impl Figure for Square {
        fn area(&self) -> u64 {
            self.0 * self.0
        }
    }

    impl Figure for Rect {
        fn area(&self) -> u64 {
            self.0 * self.1
        }
    }

    pub fn figure(w: u64, h: u64) -> Box<dyn Figure> {
        match w == h {
            true => Box::new(Square(w)),
            false => Box::new(Rect(w, h)),
        }
    }

    pub fn area_of(f: &dyn Figure) -> u64 {
        f.area()
    }

    pub fn into_area(f: Box<dyn Figure>) -> u64 {
        f.area()
    }
}

/// Generic functions, on values of any Rust type.
pub mod generic {
    pub fn count<T>(xs: &[T]) -> usize {
        xs.len()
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
    pub fn push(x: u64, xs: &mut Vec<u64>) {
        xs.push(x);
    }

    pub fn bump(n: &mut u64) -> u64 {
        *n += 1;
        *n * 10
    }

    pub fn upper(s: &mut String) {
        s.make_ascii_uppercase();
    }

    pub fn zero(xs: &mut [u64]) {
        xs.fill(0);
    }

    pub fn lower(s: &mut str) {
        s.make_ascii_lowercase();
    }

    pub fn grow(t: &mut super::Tally) -> u64 {
        t.n += 1;
        t.n
    }

    pub fn halve(a: &mut Vec<u64>, b: &mut Vec<u64>) {
        let half = a.len() / 2;
        b.extend(a.drain(half..));
    }

    pub fn tick(n: &mut u64, s: &mut String) -> u64 {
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
    pub fn chars(s: impl AsRef<str>) -> usize {
        s.as_ref().chars().count()
    }

    pub fn sum_all(xs: impl AsRef<[u64]>) -> u64 {
        xs.as_ref().iter().sum()
    }

    pub fn doubled(n: impl Into<u64>) -> u64 {
        n.into() * 2
    }

    pub fn norm_of(p: impl std::borrow::Borrow<super::Point>) -> i64 {
        p.borrow().norm()
    }

    pub fn framed(x: impl std::fmt::Display) -> String {
        format!("[{x}]")
    }

    pub fn extend_to(xs: &mut impl Extend<u64>, n: u64) {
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
        num_u64(u64);
        num_usize(usize);
        num_isize(isize);
        num_u32(u32);
        num_bool(bool);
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
        nums(Vec<u64>);
        u64_slice(&[u64]);
        u64_own_slice(&[u64]);
        opt_u64_own(Option<u64>);
        usizes(Vec<usize>);
        isizes(Vec<isize>);
        u32s(Vec<u32>);
        bools(Vec<bool>);
        isize_slice(&[isize]);
        u32_slice(&[u32]);
        bool_slice(&[bool]);
        opt_num(Option<u64>);
        opt_num_ref(Option<&i64>);
        opt_usize(Option<usize>);
        opt_isize(Option<isize>);
        opt_u32(Option<u32>);
        opt_bool(Option<bool>);
        i64s(Vec<i64>);
        f64s(&Vec<f64>);
        opt_i8(Option<i8>);
        opt_i8_ref(Option<&i8>);
        tuple((u32, bool, &Path, Option<&str>));
        nested_texts(Vec<(Box<str>, Cow<str>, &Path, PathBuf, Arc<str>)>);
        nested_nums(&[Option<(isize, u32, bool)>]);
        nested_opt(Option<Option<Vec<usize>>>);
        tuple12((u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64));
        tuples12(Vec<(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64)>);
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
        mut_u64_own(u64);
        mut_usize(usize);
        mut_isize(isize);
        mut_u32(u32);
        mut_bool(bool);
        mut_i16(i16);
        mut_path(PathBuf);
        mut_tuple((u64, String, Option<bool>, Vec<PathBuf>, u64, u64, u64));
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
        back_usize(usize);
        back_isize(isize);
        back_u32(u32);
        back_bool(bool);
        back_opt(Option<u64>);
        back_list(Vec<u64>);
        back_usizes(Vec<usize>);
    }

    /// `f` of `x`, a closure on `u64`.
    pub fn back_by(f: impl Fn(u64) -> u64, x: u64) -> u64 {
        f(x)
    }

    pub fn displayed(x: &dyn Display) -> String {
        format!("{x}")
    }

    pub fn taken(t: Option<Tally>) -> u64 {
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

    pub fn largest(xs: &[u64]) -> &u64 {
        xs.iter().max().unwrap_or(&0)
    }

    pub fn whole(xs: &Vec<i64>) -> &Vec<i64> {
        xs
    }

    pub fn last_f64(xs: &[f64]) -> Option<&f64> {
        xs.last()
    }

    pub fn queue(n: u64) -> VecDeque<(usize, Option<bool>)> {
        (0..n).map(|k| (k as usize, (k > 0).then_some(k % 2 == 0))).collect()
    }
}

/// Functions whose Rust tuples have more than 12 positions.
pub mod long {
    use super::Tally;
    use std::fmt::Write;

    type Nums = (u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64);

    /// Each position passed as another Rust type.
    #[allow(clippy::type_complexity)]
    pub fn told(t: (&i64, &str, String, usize, bool, u32, Option<&str>, Vec<String>, u64, u64, u64, u64, (u64, isize))) -> String {
        let mut s = format!("{} {} {} {} {} {}", t.0, t.1, t.2, t.3, t.4, t.5);
        write!(s, " {:?} {:?} {} {} {} {} {:?}", t.6, t.7, t.8, t.9, t.10, t.11, t.12).unwrap();
        s
    }

    pub fn from(n: u64) -> Nums {
        (n, n + 1, n + 2, n + 3, n + 4, n + 5, n + 6, n + 7, n + 8, n + 9, n + 10, n + 11, n + 12)
    }

    /// Positions borrowed from `s`.
    #[allow(clippy::type_complexity)]
    pub fn pieces(s: &str) -> Result<(&str, Option<&str>, usize, bool, u64, u64, u64, u64, u64, u64, u64, u64, (Vec<&str>, Nums)), std::num::ParseIntError> {
        let n = s.split(' ').next().unwrap_or("").parse()?;
        Ok((s, s.split(' ').nth(1), s.len(), true, 1, 2, 3, 4, 5, 6, 7, 8, (s.split(' ').collect(), from(n))))
    }

    /// The sum of both, the long one inside a short one.
    pub fn both(t: (u64, Nums)) -> (Nums, u64) {
        let n = t.1;
        (n, t.0 + n.0 + n.12)
    }

    /// The count of the last position, a value held in an `Rc`.
    pub fn counted(t: (u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, &Tally)) -> u64 {
        t.0 + super::count(t.12)
    }

    pub fn swap<A, B>(t: (A, B)) -> (B, A) {
        (t.1, t.0)
    }

    pub fn apply(f: impl Fn(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) -> u64, x: u64) -> u64 {
        f(x, x + 1, x + 2, x + 3, x + 4, x + 5, x + 6, x + 7, x + 8, x + 9, x + 10, x + 11, x + 12)
    }

    /// A long tuple beside the value after the call of a `&mut`.
    pub fn step(n: &mut u64) -> Nums {
        *n += 1;
        from(*n)
    }

    /// Values after the call that make a long tuple with the result.
    #[allow(clippy::too_many_arguments)]
    pub fn steps(a: &mut u64, b: &mut u64, c: &mut u64, d: &mut u64, e: &mut u64, f: &mut u64, g: &mut u64, h: &mut u64, i: &mut u64, j: &mut u64, k: &mut u64, l: &mut u64) -> usize {
        let all = [a, b, c, d, e, f, g, h, i, j, k, l];
        let n = all.len();
        all.into_iter().for_each(|x| *x += 1);
        n
    }

    /// A label of `t`, which a conversion of a program calls.
    pub fn label(t: (&str, usize)) -> String {
        format!("{}{}", t.0, t.1)
    }

    pub fn labels(ts: &[(&str, usize)]) -> String {
        ts.iter().map(|t| label(*t)).collect()
    }

    pub fn pushed(xs: &mut Vec<u64>) {
        xs.push(xs.len() as u64)
    }

    pub fn size(xs: impl AsRef<[u64]>) -> String {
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
    pub struct Count(pub u64);

    pub fn new<T>() -> T {
        unimplemented!()
    }

    pub fn used<T>(_: &T) -> u64 {
        0
    }
}
