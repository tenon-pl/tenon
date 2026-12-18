//! What the patterns of a `case` test (`Shape`), and the order they are tested in (`Tests`), which
//! tells the values no branch takes and the branches no value reaches.

use crate::hash::FastMap;
use crate::interp::eval::{deep, drop_deep};
use crate::sym::Sym;
use crate::types::Ty;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// What a pattern tests.
#[derive(Clone, Debug, Eq)]
pub enum Shape {
    /// Any value, which the pattern does not name.
    Any,
    /// Any value, which the pattern names or takes apart without a test.
    Name,
    /// A value of the tag, and what the tag carries; `Any` there for a tag without a value.
    Tag(Sym, Arc<Shape>),
    Tuple(Arc<[Shape]>),
}

impl PartialEq for Shape {
    fn eq(&self, o: &Shape) -> bool {
        deep(|| match (self, o) {
            (Shape::Any, Shape::Any) | (Shape::Name, Shape::Name) => true,
            (Shape::Tag(t, c), Shape::Tag(u, d)) => t == u && c == d,
            (Shape::Tuple(ps), Shape::Tuple(qs)) => ps == qs,
            _ => false,
        })
    }
}

impl std::hash::Hash for Shape {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        deep(|| {
            std::mem::discriminant(self).hash(h);
            match self {
                Shape::Any | Shape::Name => {}
                Shape::Tag(t, c) => (t, c).hash(h),
                Shape::Tuple(ps) => ps.hash(h),
            }
        })
    }
}

impl Drop for Shape {
    fn drop(&mut self) {
        if let Shape::Tag(..) | Shape::Tuple(_) = self {
            drop_deep(self, || Shape::Any);
        }
    }
}

impl Shape {
    /// Its tag, where it is one.
    pub(crate) fn tag(&self) -> Option<Sym> {
        match self {
            Shape::Tag(t, _) => Some(*t),
            _ => None,
        }
    }

    /// Whether every value has it.
    pub(crate) fn total(&self) -> bool {
        deep(|| match self {
            Shape::Any | Shape::Name => true,
            Shape::Tag(..) => false,
            Shape::Tuple(ps) => ps.iter().all(Shape::total),
        })
    }

    /// Whether it tests no more than one tag, that of the whole value.
    pub(crate) fn flat(&self) -> bool {
        match self {
            Shape::Tag(_, c) => c.total(),
            Shape::Tuple(_) => false,
            Shape::Any | Shape::Name => true,
        }
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        deep(|| match self {
            Shape::Any => f.write_str("_"),
            Shape::Name => f.write_str("*"),
            Shape::Tag(t, c) if **c == Shape::Any => f.write_str(t.as_str()),
            Shape::Tag(t, c) => write!(f, "({t} {c})"),
            Shape::Tuple(ps) => {
                for (k, p) in ps.iter().enumerate() {
                    write!(f, "{}{p}", if k == 0 { "(" } else { ", " })?;
                }
                f.write_str(")")
            }
        })
    }
}

/// Where a part is in the part it is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Place {
    /// What the tag carries.
    Carried(Sym),
    Position(u32),
}

/// A part of the value taken apart.
struct Part {
    of: u32,
    at: Place,
    ty: Ty,
}

/// One test of a `case`, by its number among them, which is larger than those of the tests after it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum Test {
    /// No branch takes the value.
    Fail,
    /// The branch runs.
    Leaf(usize),
    /// The tag of the part `on`, and the test after each; `rest`, where it is none of those of `arms`.
    Tag { on: u32, arms: Vec<(Sym, u32)>, rest: Option<u32> },
}

impl Test {
    /// The tests that come after it, one for each way there.
    pub(crate) fn next(&self) -> impl Iterator<Item = u32> {
        let (arms, rest) = match self {
            Test::Tag { arms, rest, .. } => (&arms[..], *rest),
            Test::Fail | Test::Leaf(_) => (&[][..], None),
        };
        arms.iter().map(|(_, k)| *k).chain(rest)
    }
}

/// The tests of a `case`.
pub(crate) struct Tests {
    /// The parts some pattern tests or names; the first is the whole value, its own place of no meaning.
    pub(crate) parts: Parts,
    /// The first test is the last. Equal tests are one, however many ways lead there.
    pub(crate) all: Vec<Test>,
    /// Whether some value runs each branch.
    pub(crate) runs: Vec<bool>,
    /// The values no branch takes, as patterns: the first `LISTED`, and how many more there are.
    pub(crate) missing: Vec<String>,
    pub(crate) more: usize,
}

/// How many missing patterns an error lists.
const LISTED: usize = 8;

/// A shape told from others by its place.
#[derive(Clone, Copy)]
struct At<'s>(&'s Shape);

impl PartialEq for At<'_> {
    fn eq(&self, o: &Self) -> bool {
        std::ptr::eq(self.0, o.0)
    }
}

impl Eq for At<'_> {}

impl std::hash::Hash for At<'_> {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        std::ptr::hash(self.0, h);
    }
}

/// A branch, and the tests of it still to make: the tag a part is to have and what that is to carry.
type Row<'s> = Rc<(usize, Vec<(u32, Sym, At<'s>)>)>;

/// The parts of a value taken apart, by the part each is in.
pub(crate) struct Parts {
    all: Vec<Part>,
    places: FastMap<(u32, Place), u32>,
}

impl Parts {
    /// The part at `at` of the part `of`, noted where it is new.
    pub(crate) fn part(&mut self, of: u32, at: Place) -> u32 {
        if let Some(k) = self.places.get(&(of, at)) {
            return *k;
        }
        let whole = &self.all[of as usize].ty;
        let ty = match at {
            Place::Position(k) => whole.positions().and_then(|ts| ts.get(k as usize)).cloned(),
            Place::Carried(t) => whole.carried(t),
        };
        let k = self.all.len() as u32;
        self.all.push(Part { of, at, ty: ty.unwrap_or(Ty::Nothing) });
        self.places.insert((of, at), k);
        k
    }

    pub(crate) fn find(&self, of: u32, at: Place) -> Option<u32> {
        self.places.get(&(of, at)).copied()
    }

    pub(crate) fn ty(&self, k: u32) -> &Ty {
        &self.all[k as usize].ty
    }

    /// The tags a value of the part `k` may have.
    fn tags(&self, k: u32) -> impl Iterator<Item = Sym> {
        self.ty(k).sum().into_iter().flat_map(|s| s.tags.iter().map(|(t, _)| *t))
    }

    /// The part `k` or the one around it that a test of a tag gives, 0 for the whole value.
    pub(crate) fn given_with(&self, mut k: u32) -> u32 {
        while k != 0 && matches!(self.all[k as usize].at, Place::Position(_)) {
            k = self.all[k as usize].of;
        }
        k
    }

    /// The parts noted that are directly in the part `of`.
    pub(crate) fn within(&self, of: u32) -> impl Iterator<Item = (u32, Place)> {
        self.all.iter().enumerate().skip(1).filter(move |(_, p)| p.of == of).map(|(k, p)| (k as u32, p.at))
    }
}

struct Builder<'s> {
    parts: Parts,
    all: Vec<Test>,
    at: FastMap<Test, u32>,
    /// The test that tells the first of some branches left.
    of: FastMap<Vec<Row<'s>>, u32>,
}

/// The tests that find the first of `branches` that takes a value of type `ty`.
pub(crate) fn tests(ty: &Ty, branches: &[&Shape]) -> Tests {
    let parts = Parts { all: vec![Part { of: 0, at: Place::Position(0), ty: ty.clone() }], places: FastMap::default() };
    let mut b = Builder { parts, all: Vec::new(), at: FastMap::default(), of: FastMap::default() };
    let mut rows = Vec::with_capacity(branches.len());
    for (k, s) in branches.iter().enumerate() {
        let mut left = Vec::new();
        b.add(0, s, &mut left);
        rows.push(Rc::new((k, left)));
    }
    b.test(rows);
    let Builder { parts, all, .. } = b;
    let mut runs = vec![false; branches.len()];
    for t in &all {
        if let Test::Leaf(k) = t {
            runs[*k] = true;
        }
    }
    let (missing, more) = Missing::of(&parts, &all);
    Tests { parts, all, runs, missing, more }
}

impl<'s> Builder<'s> {
    /// Adds to `left` the tests that the part `on` has the shape `s`.
    fn add(&mut self, on: u32, s: &'s Shape, left: &mut Vec<(u32, Sym, At<'s>)>) {
        deep(|| match s {
            Shape::Any | Shape::Name => {}
            Shape::Tag(t, c) => left.push((on, *t, At(c))),
            Shape::Tuple(ps) => {
                for (k, p) in ps.iter().enumerate().filter(|(_, p)| **p != Shape::Any) {
                    let at = self.parts.part(on, Place::Position(k as u32));
                    self.add(at, p, left);
                }
            }
        })
    }

    fn one(&mut self, t: Test) -> u32 {
        if let Some(k) = self.at.get(&t) {
            return *k;
        }
        let k = self.all.len() as u32;
        self.all.push(t.clone());
        self.at.insert(t, k);
        k
    }

    /// The test that tells the first of `rows` that takes the value; those after one that takes every
    /// value left are none of them.
    fn test(&mut self, mut rows: Vec<Row<'s>>) -> u32 {
        if let Some(k) = rows.iter().position(|r| r.1.is_empty()) {
            rows.truncate(k + 1);
        }
        let Some(first) = rows.first() else { return self.one(Test::Fail) };
        let Some(&(on, ..)) = first.1.first() else { return self.one(Test::Leaf(first.0)) };
        if let Some(k) = self.of.get(&rows) {
            return *k;
        }
        let t = deep(|| self.tag(on, &rows));
        let k = self.one(t);
        self.of.insert(rows, k);
        k
    }

    fn tag(&mut self, on: u32, rows: &[Row<'s>]) -> Test {
        let asked: Vec<Option<usize>> = rows.iter().map(|r| r.1.iter().position(|(p, ..)| *p == on)).collect();
        let mut tags: Vec<Sym> = Vec::new();
        for (r, i) in rows.iter().zip(&asked) {
            if let Some(i) = i
                && !tags.contains(&r.1[*i].1)
            {
                tags.push(r.1[*i].1);
            }
        }
        let mut arms = Vec::with_capacity(tags.len());
        for t in &tags {
            let mut under = Vec::new();
            for (r, i) in rows.iter().zip(&asked) {
                let Some(i) = *i else {
                    under.push(r.clone());
                    continue;
                };
                let (_, has, At(carries)) = r.1[i];
                if has != *t {
                    continue;
                }
                let mut left = r.1.clone();
                let mut inner = Vec::new();
                if *carries != Shape::Any {
                    let at = self.parts.part(on, Place::Carried(*t));
                    self.add(at, carries, &mut inner);
                }
                left.splice(i..=i, inner);
                under.push(Rc::new((r.0, left)));
            }
            arms.push((*t, self.test(under)));
        }
        let rest = (self.parts.tags(on).count() > tags.len()).then(|| {
            let under = rows.iter().zip(&asked).filter(|(_, i)| i.is_none()).map(|(r, _)| r.clone()).collect();
            self.test(under)
        });
        Test::Tag { on, arms, rest }
    }
}

/// The values that come to where no branch is left.
struct Missing<'t> {
    parts: &'t Parts,
    all: &'t [Test],
    /// How many come there by each test.
    count: Vec<usize>,
    /// The parts tested on the way here, each with the tags it may have.
    known: Vec<(u32, Vec<Sym>)>,
    listed: Vec<String>,
}

impl Missing<'_> {
    /// The first `LISTED`, and how many more there are.
    fn of(parts: &Parts, all: &[Test]) -> (Vec<String>, usize) {
        let mut count: Vec<usize> = Vec::with_capacity(all.len());
        for t in all {
            count.push(match t {
                Test::Fail => 1,
                Test::Leaf(_) => 0,
                Test::Tag { on, arms, rest } => {
                    let others = || parts.tags(*on).count() - arms.len();
                    let rest = rest.map_or(0, |k| count[k as usize]);
                    let rest = if rest == 0 { 0 } else { rest.saturating_mul(others()) };
                    arms.iter().fold(rest, |n, (_, k)| n.saturating_add(count[*k as usize]))
                }
            });
        }
        let first = all.len() as u32 - 1;
        let n = count[first as usize];
        let mut m = Missing { parts, all, count, known: Vec::new(), listed: Vec::new() };
        m.by(first);
        let more = n - m.listed.len();
        (m.listed, more)
    }

    fn by(&mut self, k: u32) {
        if self.count[k as usize] == 0 || self.listed.len() == LISTED {
            return;
        }
        let all = self.all;
        let Test::Tag { on, arms, rest } = &all[k as usize] else { return self.fails() };
        for (t, k) in arms {
            self.known.push((*on, vec![*t]));
            deep(|| self.by(*k));
            self.known.pop();
        }
        if let Some(k) = rest {
            let others = self.parts.tags(*on).filter(|t| arms.iter().all(|(a, _)| a != t)).collect();
            self.known.push((*on, others));
            deep(|| self.by(*k));
            self.known.pop();
        }
    }

    /// Lists those of what is known here.
    fn fails(&mut self) {
        let known = std::mem::take(&mut self.known);
        let all = known.iter().fold(1usize, |n, (_, ts)| n.saturating_mul(ts.len()));
        for k in 0..all.min(LISTED - self.listed.len()) {
            let mut left = k;
            let one = known.iter().rev().map(|(p, ts)| {
                let t = ts[left % ts.len()];
                left /= ts.len();
                (*p, vec![t])
            });
            self.known = one.collect();
            let text = self.shown(0);
            self.listed.push(text);
        }
        self.known = known;
    }

    /// The part `on` as the pattern of what is known of it here.
    fn shown(&self, on: u32) -> String {
        deep(|| {
            let under = |at: Place| self.parts.find(on, at).map_or_else(|| "_".into(), |k| self.shown(k));
            if let Some((_, tags)) = self.known.iter().find(|(p, _)| *p == on) {
                return match under(Place::Carried(tags[0])) {
                    c if c == "_" => tags[0].to_string(),
                    c => format!("({} {c})", tags[0]),
                };
            }
            let Some(ts) = self.parts.ty(on).positions() else { return "_".into() };
            let ps: Vec<String> = (0..ts.len() as u32).map(|k| under(Place::Position(k))).collect();
            match ps.iter().all(|p| p == "_") {
                true => "_".into(),
                false => format!("({})", ps.join(", ")),
            }
        })
    }
}
