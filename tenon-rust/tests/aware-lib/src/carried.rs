//! Functions that take and give the types of `carriers`, which implement only what their carriers
//! ask for, and `String`, in each place: `tests/plain/carried.tn`.

use crate::Twin;
use crate::carriers::{Code, Rate, Tick};
use std::collections::BTreeMap;
use std::sync::Arc;
use tenon_lang::{Cx, Error, Step, Tail, TailParam};

pub fn tick(n: i64) -> Tick {
    Tick(n as i32)
}

pub fn count(t: Tick) -> i64 {
    t.0 as i64
}

pub fn count_ref(t: &Tick) -> i64 {
    t.0 as i64
}

pub fn same_ref(t: &Tick) -> &Tick {
    t
}

pub fn rate(x: f64) -> Result<Rate, String> {
    if x < 0.0 { Err(format!("{x} is below 0")) } else { Ok(Rate(x)) }
}

pub fn per(r: &Rate, t: Tick) -> (Rate, Tick) {
    (Rate(r.0 * t.0 as f64), Tick(t.0 + 1))
}

pub fn code(s: &str) -> Code {
    Code(s.to_string())
}

pub fn code_text(c: &Code) -> &str {
    &c.0
}

pub fn joined(a: Code, b: &Code) -> Code {
    Code(a.0 + &b.0)
}

pub fn word(s: String) -> String {
    s
}

pub fn letters(s: &String) -> i64 {
    s.len() as i64
}

pub fn parts(s: &String) -> Vec<String> {
    s.split(' ').map(String::from).collect()
}

pub fn upto(n: i64) -> Vec<Tick> {
    (0..n).map(tick).collect()
}

pub fn each_of(cx: &Cx, n: i64) -> impl Iterator<Item = Tick> {
    (0..n).map(move |k| tick(k + cx.state::<i64>().map_or(0, |s| *s)))
}

pub fn lent(ts: &[Tick]) -> &[Tick] {
    ts.get(1..).unwrap_or(&[])
}

pub fn first(ts: &Vec<Tick>) -> Option<&Tick> {
    ts.first()
}

pub fn sum(ts: Vec<Tick>) -> i64 {
    ts.iter().map(|t| t.0 as i64).sum()
}

pub fn or_zero(t: Option<Tick>) -> i64 {
    t.map_or(0, count)
}

pub fn or_none(t: Option<&Rate>) -> Option<Rate> {
    t.copied().filter(|r| r.0 > 1.0)
}

pub fn pairs(n: i64) -> Vec<(Tick, i64)> {
    (0..n).map(|k| (tick(k), k * k)).collect()
}

pub fn weigh(ps: &[(Tick, i64)]) -> i64 {
    ps.iter().map(|(t, n)| t.0 as i64 * n).sum()
}

pub fn weigh_refs(ps: Vec<(&Tick, &str)>) -> String {
    ps.iter().map(|(t, s)| format!("{}{s}", t.0)).collect()
}

pub fn rows(n: i64) -> Vec<Vec<Tick>> {
    (1..=n).map(upto).collect()
}

pub fn rows_sum(rs: &[Vec<Tick>]) -> i64 {
    rs.iter().flatten().map(count_ref).sum()
}

pub fn rows_refs(rs: Vec<Vec<&Tick>>) -> i64 {
    rs.iter().flatten().map(|t| count_ref(t)).sum()
}

pub fn deep(n: i64) -> Option<Option<Tick>> {
    match n {
        0 => None,
        1 => Some(None),
        n => Some(Some(tick(n))),
    }
}

pub fn depth(t: Option<Option<Tick>>) -> i64 {
    match t {
        None => 0,
        Some(None) => 1,
        Some(Some(t)) => t.0 as i64,
    }
}

pub fn mixed(c: &Code) -> (Vec<Code>, Option<(Rate, String)>, i64) {
    (vec![c.clone(), c.clone()], Some((Rate(0.5), c.0.clone())), 3)
}

#[allow(clippy::type_complexity)]
pub fn unmixed(t: (Vec<Code>, Option<(Rate, String)>, i64)) -> String {
    let (cs, r, n) = t;
    format!("{} {} {n}", cs.iter().map(|c| c.0.as_str()).collect::<String>(), r.map_or(0.0, |(r, _)| r.0))
}

type Wide<A, B> = (A, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, B);

pub fn wide(t: Tick) -> Wide<Tick, Vec<Tick>> {
    (t, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, vec![t])
}

pub fn wide_sum(w: Wide<Tick, Vec<Tick>>) -> i64 {
    w.0.0 as i64 + w.11 + sum(w.12)
}

pub fn named(n: i64) -> BTreeMap<String, i64> {
    (0..n).map(|k| ("n".repeat(k as usize), k)).collect()
}

type Ticks = tenon_std::Dict<Arc<str>, Tick>;

pub fn dict(d: Ticks) -> Ticks {
    d
}

pub fn dicts(d: Vec<Ticks>) -> i64 {
    d.iter().flat_map(|d| d.iter()).map(|(_, t)| t.0 as i64).sum()
}

pub fn bump(t: &mut Tick) {
    t.0 += 1;
}

pub fn scale(r: &mut Rate, by: i64) -> i64 {
    r.0 *= by as f64;
    by
}

pub fn shout(c: &mut Code, s: &mut String) {
    c.0.make_ascii_uppercase();
    s.push('!');
}

pub fn push(ts: &mut Vec<Tick>, t: Tick) -> Option<Tick> {
    ts.push(t);
    ts.first().copied()
}

pub fn reverse(_: &Cx, ts: &mut [Tick]) {
    ts.reverse();
}

pub fn clear(ps: &mut Vec<(Tick, Option<String>)>, t: &mut Option<Tick>) {
    ps.truncate(1);
    *t = None;
}

pub fn generic<T: Into<Code>>(x: T) -> i64 {
    x.into().0.len() as i64
}

pub fn map(f: impl Fn(Tick) -> Tick, ts: &[Tick]) -> Vec<Tick> {
    ts.iter().map(|t| f(*t)).collect()
}

pub fn fold(mut f: impl FnMut(&Code, (Tick, Vec<Tick>)) -> (Tick, i64), c: &Code) -> Tick {
    let (a, _) = f(c, (Tick(1), vec![Tick(2), Tick(3)]));
    f(c, (a, vec![a])).0
}

pub fn all(f: impl Fn(Option<&Tick>) -> Vec<String>, n: i64) -> i64 {
    f(Some(&tick(n))).len() as i64 + f(None).len() as i64
}

pub fn step<S: Step<Tick, Rate>>(cx: &Cx, f: &S, t: Tick) -> Result<Rate, Error> {
    f.call(cx, t)
}

pub fn steps(cx: &Cx, fs: &[&dyn Step<Tick, Tick>], t: Tick) -> Result<Vec<Tick>, Error> {
    fs.iter().map(|f| f.call(cx, t)).collect()
}

pub fn either(p: TailParam<Tick>, q: TailParam<Tick>, t: Tick) -> Tail<Tick> {
    if t.0 > 2 { p.on(t) } else { q.on(t) }
}

pub fn digits(s: &str) -> Result<Tick, std::num::ParseIntError> {
    s.parse().map(Tick)
}

pub fn digit_list(_: &Cx, s: &str) -> impl Iterator<Item = Tick> {
    s.bytes().map(|b| Tick((b - b'0') as i32)).collect::<Vec<_>>().into_iter()
}

pub fn twin(t: Tick) -> Twin<Tick> {
    Twin(t, t)
}

pub fn twins(t: Tick) -> Vec<Twin<Tick>> {
    vec![twin(t)]
}

pub fn twin_sum(ts: Vec<Twin<Tick>>) -> i64 {
    ts.iter().map(|t| (t.0.0 + t.1.0) as i64).sum()
}

pub fn last<T: Clone>(xs: &[T]) -> Option<T> {
    xs.last().cloned()
}

pub fn zero() -> Tick {
    Tick(0)
}

pub fn plus(a: Tick, b: Tick) -> Tick {
    Tick(a.0 + b.0)
}

/// A level, which the library itself converts from an `i32`, as a library may.
#[derive(Clone, Copy)]
pub struct Level(i32);

impl tenon_lang::rt::Word for Level {
    fn from_word(n: u64) -> Level {
        Level(n as i32)
    }
    fn word(self) -> u64 {
        self.0 as u64
    }
}

impl tenon_lang::rt::Out<i32> for Level {
    fn out(n: i32) -> Level {
        Level(n)
    }
}

pub fn level(n: i64) -> i32 {
    n as i32 * 2
}

pub fn levels(n: i64) -> Vec<(i32, i64)> {
    vec![(1, n), (2, n)]
}

pub fn level_itself(l: Level) -> Level {
    l
}

pub fn height(l: Level) -> i64 {
    l.0 as i64
}

/// A type of another crate by its own name.
pub type Port = u16;

pub fn port(n: i64) -> Port {
    n as u16
}

pub fn ports(ps: Vec<(Port, i64)>) -> Vec<Option<Port>> {
    ps.into_iter().map(|(p, n)| (n > 0).then_some(p)).collect()
}

pub fn refs(ts: Vec<&Tick>) -> i64 {
    ts.len() as i64
}

pub fn written(t: &dyn std::fmt::Debug) -> String {
    format!("{t:?}")
}

pub fn name(s: &str) -> Arc<str> {
    s.into()
}

pub fn rename(n: &mut Arc<str>, t: &mut Arc<str>) {
    std::mem::swap(n, t);
}
