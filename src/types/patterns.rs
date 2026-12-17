//! What the patterns of a `case` test (`Shape`), and the order they are tested in (`Tree`), which
//! tells the values no branch takes and the branches no value reaches.

use crate::hash::FastMap;
use crate::interp::eval::{deep, drop_deep};
use crate::sym::Sym;
use crate::types::Ty;
use std::fmt;
use std::sync::Arc;

/// What a pattern tests.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// Any value, which the pattern does not name.
    Any,
    /// Any value, which the pattern names or takes apart without a test.
    Name,
    /// A value of the tag, and what the tag carries; `Any` there for a tag without a value.
    Tag(Sym, Arc<Shape>),
    Tuple(Arc<[Shape]>),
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

/// Tests one after the other.
pub(crate) enum Tree {
    /// No branch takes the value.
    Fail,
    /// The branch runs.
    Leaf(usize),
    /// The tag of the part `on`; `rest`, where it is none of those of `arms`.
    Tag { on: u32, arms: Vec<(Sym, Tree)>, rest: Option<Box<Tree>> },
}

impl Drop for Tree {
    fn drop(&mut self) {
        if let Tree::Tag { .. } = self {
            drop_deep(self, || Tree::Fail);
        }
    }
}

/// The tests of a `case`.
pub(crate) struct Tests {
    /// The parts some pattern tests or names; the first is the whole value, its own place of no meaning.
    pub(crate) parts: Parts,
    pub(crate) tree: Tree,
    /// How many leaves run each branch.
    pub(crate) leaves: Vec<usize>,
    /// The values no branch takes, as patterns: the first `LISTED`, and how many more there are.
    pub(crate) missing: Vec<String>,
    pub(crate) more: usize,
}

/// How many missing patterns an error lists.
const LISTED: usize = 8;

/// A branch, and the tests of it still to make: the tag a part is to have and what that is to carry.
type Row<'s> = (usize, Vec<(u32, Sym, &'s Shape)>);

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

    /// The parts noted that are directly in the part `of`.
    pub(crate) fn within(&self, of: u32) -> impl Iterator<Item = (u32, Place)> {
        self.all.iter().enumerate().skip(1).filter(move |(_, p)| p.of == of).map(|(k, p)| (k as u32, p.at))
    }
}

struct Builder {
    parts: Parts,
    leaves: Vec<usize>,
    /// The parts tested on the way here, each with the tags it may have.
    known: Vec<(u32, Vec<Sym>)>,
    missing: Vec<String>,
    more: usize,
}

/// The tests that find the first of `branches` that takes a value of type `ty`.
pub(crate) fn tests(ty: &Ty, branches: &[&Shape]) -> Tests {
    let mut b = Builder {
        parts: Parts { all: vec![Part { of: 0, at: Place::Position(0), ty: ty.clone() }], places: FastMap::default() },
        leaves: vec![0; branches.len()],
        known: Vec::new(),
        missing: Vec::new(),
        more: 0,
    };
    let mut rows = Vec::with_capacity(branches.len());
    for (k, s) in branches.iter().enumerate() {
        let mut left = Vec::new();
        b.add(0, s, &mut left);
        rows.push((k, left));
    }
    let tree = b.tree(rows);
    Tests { parts: b.parts, tree, leaves: b.leaves, missing: b.missing, more: b.more }
}

impl Builder {
    /// Adds to `left` the tests that the part `on` has the shape `s`.
    fn add<'s>(&mut self, on: u32, s: &'s Shape, left: &mut Vec<(u32, Sym, &'s Shape)>) {
        deep(|| match s {
            Shape::Any | Shape::Name => {}
            Shape::Tag(t, c) => left.push((on, *t, &**c)),
            Shape::Tuple(ps) => {
                for (k, p) in ps.iter().enumerate().filter(|(_, p)| **p != Shape::Any) {
                    let at = self.parts.part(on, Place::Position(k as u32));
                    self.add(at, p, left);
                }
            }
        })
    }

    fn tree(&mut self, rows: Vec<Row>) -> Tree {
        deep(|| {
            let Some((first, left)) = rows.first() else {
                self.fails();
                return Tree::Fail;
            };
            let Some(&(on, ..)) = left.first() else {
                self.leaves[*first] += 1;
                return Tree::Leaf(*first);
            };
            let test = |left: &[(u32, Sym, &Shape)]| left.iter().position(|(p, ..)| *p == on);
            let mut tags: Vec<Sym> = Vec::new();
            for (_, left) in &rows {
                if let Some(k) = test(left) && !tags.contains(&left[k].1) {
                    tags.push(left[k].1);
                }
            }
            let all = self.parts.ty(on).sum().map_or_else(Vec::new, |s| s.tags.iter().map(|(t, _)| *t).collect::<Vec<_>>());
            let mut arms = Vec::with_capacity(tags.len());
            for t in &tags {
                let mut under = Vec::new();
                for (k, left) in &rows {
                    let mut left = left.clone();
                    if let Some(i) = test(&left) {
                        let (_, has, carries) = left.remove(i);
                        if has != *t {
                            continue;
                        }
                        if *carries != Shape::Any {
                            let at = self.parts.part(on, Place::Carried(*t));
                            let mut inner = Vec::new();
                            self.add(at, carries, &mut inner);
                            left.splice(i..i, inner);
                        }
                    }
                    under.push((*k, left));
                }
                self.known.push((on, vec![*t]));
                arms.push((*t, self.tree(under)));
                self.known.pop();
            }
            let others: Vec<Sym> = all.into_iter().filter(|t| !tags.contains(t)).collect();
            let rest = (!others.is_empty()).then(|| {
                let under = rows.iter().filter(|(_, left)| test(left).is_none()).cloned().collect();
                self.known.push((on, others));
                let t = self.tree(under);
                self.known.pop();
                Box::new(t)
            });
            Tree::Tag { on, arms, rest }
        })
    }

    /// Notes the values that come to where no branch is left.
    fn fails(&mut self) {
        let known = std::mem::take(&mut self.known);
        let all = known.iter().fold(1usize, |n, (_, ts)| n.saturating_mul(ts.len()));
        let listed = all.min(LISTED - self.missing.len());
        for k in 0..listed {
            let mut left = k;
            let one = known.iter().rev().map(|(p, ts)| {
                let t = ts[left % ts.len()];
                left /= ts.len();
                (*p, vec![t])
            });
            self.known = one.collect();
            let text = self.shown(0);
            self.missing.push(text);
        }
        self.more = self.more.saturating_add(all - listed);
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
