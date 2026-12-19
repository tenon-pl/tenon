//! The types of one solving: a store of terms that share their parts, some of them unknown, and
//! their unification, which can be undone.

use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::types::{Elem, KeptAt, Sum, Ty, Tys};
use std::cell::RefCell;
use std::sync::Arc;

/// A type of a `Types`, by its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct T(pub(super) u32);

impl T {
    pub(crate) fn number(self) -> u32 {
        self.0
    }

    /// The type of the number `n`, which `number` gave.
    pub(crate) fn numbered(n: u32) -> T {
        T(n)
    }
}

/// The outermost constructor of a type; its parts are the arguments of the node.
#[derive(Clone, Debug)]
pub(crate) enum Head {
    Foreign(Elem),
    /// The sum read, its arguments maybe others than those of the node.
    Sum(Arc<Sum>),
    Rec(Arc<Sum>),
    Tuple,
    /// Its parameters, then its result.
    Fn,
    /// The type variable `k` of a signature already fixed, or a type of its own.
    Held(u32),
    /// What a function without a result gives.
    Nothing,
    /// What an error left open: it fits every type.
    Wrong,
}

impl Head {
    fn same(&self, o: &Head) -> bool {
        match (self, o) {
            (Head::Foreign(a), Head::Foreign(b)) => a == b,
            (Head::Sum(a), Head::Sum(b)) | (Head::Rec(a), Head::Rec(b)) => a.same_def(b),
            (Head::Held(a), Head::Held(b)) => a == b,
            (Head::Tuple, Head::Tuple) | (Head::Fn, Head::Fn) | (Head::Nothing, Head::Nothing) => true,
            _ => false,
        }
    }

    const WRONG: u32 = 8;

    /// Adds to `out` what tells it from another one, less than 16 first.
    fn key(&self, out: &mut Vec<u32>) {
        match self {
            Head::Held(k) => out.extend([1, *k]),
            Head::Foreign(e) => out.extend([2, e.number()]),
            Head::Sum(s) => out.extend([3, s.def.module.0, s.def.name.0]),
            Head::Rec(s) => out.extend([4, s.def.module.0, s.def.name.0]),
            Head::Tuple => out.push(5),
            Head::Fn => out.push(6),
            Head::Nothing => out.push(7),
            Head::Wrong => out.push(Head::WRONG),
        }
    }
}

struct Node {
    /// None for an unknown.
    head: Option<Head>,
    /// Its arguments in `Types::args`.
    args: (u32, u32),
    /// The type it was made equal to, itself while to none.
    link: T,
    /// Whether no unknown is in it.
    closed: bool,
    /// A part that all the unknowns in it are in, itself where none is known.
    inner: T,
}

#[derive(Default)]
pub(crate) struct Types {
    nodes: Vec<Node>,
    args: Vec<T>,
    /// The nodes linked since the last `settled`, or since the mark of a trial.
    trail: Vec<T>,
    /// The types without variables read so far.
    read: FastMap<Ty, T>,
    /// Unknowns below this are held: a match of a definition does not bind them.
    floor: u32,
    /// The trials under way.
    trials: u32,
    seen: Vec<u32>,
    stamp: u32,
    held: u32,
    shape: Vec<u32>,
    /// Lists of the walks, kept for the next one; in `walks` each with whether its parts are passed.
    left: Vec<T>,
    walks: Vec<(T, bool)>,
    /// The `inner` parts set while links may be undone, and what they were.
    moved: Vec<(T, T)>,
    pairs: Vec<(T, T, bool)>,
    /// The parts of the types being read (`of`).
    parts: Vec<T>,
    /// The unknowns made as one of some types, in the order made, with those.
    among: Vec<(T, Among)>,
    numbers: Numbers,
    /// The types written out so far that hold no type variable.
    written: RefCell<FastMap<T, Ty>>,
    /// The number of types kept of the items before (`Known`).
    before: u32,
}

/// The types of a top level kept from an item to the next, so that a large one is read and written out
/// once: as long as each name of a type stands for one definition. A copy keeps none.
#[derive(Default)]
pub(crate) struct Known {
    types: Types,
    /// `Judge::written`.
    pub(crate) places: (Vec<u32>, u32),
}

impl Clone for Known {
    fn clone(&self) -> Known {
        Known::default()
    }
}

impl Known {
    /// The types for the next item, `keep` to give them back unless it has an error.
    pub(super) fn take(&mut self) -> Types {
        let mut t = std::mem::take(&mut self.types);
        t.before = t.nodes.len() as u32;
        t.trail.clear();
        t.moved.clear();
        t.among.clear();
        (t.floor, t.held) = (0, 0);
        t
    }

    pub(super) fn keep(&mut self, types: Types, places: (Vec<u32>, u32)) {
        *self = Known { types, places };
    }
}

/// The types an unknown may be, of two or more outermost constructors, each on type variables of its own.
#[derive(Clone)]
pub(crate) struct Among(Arc<AmongOf>);

struct AmongOf {
    all: Box<[Ty]>,
    /// The place of each by its outermost constructor; none where some has no `Key` or two have one.
    at: Option<FastMap<Key, u32>>,
    /// Tells it from every other one made, for `Types::shape`.
    id: u32,
}

impl Among {
    /// Whether one of them is of the outermost constructor of `p`, as `same_head` tells.
    fn has(&self, p: &Ty) -> bool {
        match &self.0.at {
            Some(at) => key(p).is_some_and(|k| at.contains_key(&k)),
            None => self.iter().any(|q| same_head(q, p)),
        }
    }

    /// The place of the one of the outermost constructor `k`, where they are told by it.
    pub(super) fn find(&self, k: Option<Key>) -> Option<Option<usize>> {
        let at = self.0.at.as_ref()?;
        Some(k.and_then(|k| at.get(&k)).map(|i| *i as usize))
    }
}

impl FromIterator<Ty> for Among {
    fn from_iter<I: IntoIterator<Item = Ty>>(all: I) -> Among {
        static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let all: Box<[Ty]> = all.into_iter().collect();
        let mut at = FastMap::default();
        let indexed = all.iter().enumerate().all(|(i, t)| key(t).is_some_and(|k| at.insert(k, i as u32).is_none()));
        let id = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Among(Arc::new(AmongOf { all, at: indexed.then_some(at), id }))
    }
}

impl std::ops::Deref for Among {
    type Target = [Ty];
    fn deref(&self) -> &[Ty] {
        &self.0.all
    }
}

impl std::fmt::Debug for Among {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.all.fmt(f)
    }
}

/// The outermost constructor of a type of an `Among`, by which `same_head` tells them apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Foreign(Elem),
    Sum(crate::sym::Full, usize),
    Rec(crate::sym::Full, usize),
    Tuple(usize),
}

/// The `Key` of `t`, where it has one.
pub(super) fn key(t: &Ty) -> Option<Key> {
    match t {
        Ty::Foreign(e, _) => Some(Key::Foreign(*e)),
        Ty::Sum(s) => Some(Key::Sum(s.def, s.args.len())),
        Ty::Rec(s) => Some(Key::Rec(s.def, s.args.len())),
        Ty::Tuple(ts) => Some(Key::Tuple(ts.len())),
        _ => None,
    }
}

/// Whether the types `a` and `b` of two `Among` are of one outermost constructor.
fn same_head(a: &Ty, b: &Ty) -> bool {
    key(a).is_some_and(|k| key(b) == Some(k))
}

/// Types without unknowns told apart by a number, the same for equal ones: only those that a `unify`
/// of many parts comes to.
#[derive(Default)]
struct Numbers {
    /// By the outermost constructor and the numbers of the parts.
    made: FastMap<Box<[u32]>, u32>,
    /// By the place of the type, 0 where it is not told yet.
    of: Vec<u32>,
    used: bool,
}

impl Numbers {
    /// The number of a type that holds a `Head::Wrong`, which no other is equal to or differs from.
    const WRONG: u32 = u32::MAX;
}

/// A state of the store to go back to.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    nodes: usize,
    args: usize,
    trail: usize,
    moved: usize,
    floor: u32,
}

/// The first two parts of two types that differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Clash(pub(crate) T, pub(crate) T);

impl Types {
    fn add(&mut self, head: Option<Head>, args: &[T]) -> T {
        let t = T(self.nodes.len() as u32);
        let mut open = args.iter().filter(|a| !self.nodes[self.root(**a).0 as usize].closed);
        let first = open.next();
        let closed = head.is_some() && first.is_none();
        let inner = first.filter(|a| open.all(|b| b == *a)).map_or(t, |a| self.nodes[a.0 as usize].inner);
        let from = self.args.len() as u32;
        self.args.extend_from_slice(args);
        self.nodes.push(Node { head, args: (from, self.args.len() as u32), link: t, closed, inner });
        t
    }

    pub(crate) fn unknown(&mut self) -> T {
        self.add(None, &[])
    }

    pub(crate) fn made(&mut self, head: Head, args: &[T]) -> T {
        self.add(Some(head), args)
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// One of the types `all`, or the only one, the type variables of it unknowns.
    pub(crate) fn one_of(&mut self, all: &Among) -> T {
        if let [t] = &all[..] {
            return self.fresh(t);
        }
        let u = self.unknown();
        self.among.push((u, all.clone()));
        u
    }

    /// `t`, an unknown for each of its type variables.
    pub(crate) fn fresh(&mut self, t: &Ty) -> T {
        let mut vars: Vec<(u32, T)> = Vec::new();
        self.of(t, &mut |types, k| match vars.iter().find(|(j, _)| *j == k) {
            Some((_, t)) => *t,
            None => {
                let t = types.unknown();
                vars.push((k, t));
                t
            }
        })
    }

    /// Whether some unknown was made as one of some types.
    #[inline]
    pub(super) fn any_among(&self) -> bool {
        !self.among.is_empty()
    }

    /// Those the node `t` was made as one of.
    fn made_among(&self, t: T) -> Option<&Among> {
        if self.among.is_empty() {
            return None;
        }
        self.among.binary_search_by_key(&t, |(u, _)| *u).ok().map(|k| &self.among[k].1)
    }

    /// The types that `t`, while unknown, may be, where those are told.
    #[inline]
    pub(crate) fn among(&self, t: T) -> Option<&Among> {
        if self.among.is_empty() { None } else { self.made_among(self.root(t)) }
    }

    /// Whether nothing tells if `t` is a function: it is unknown and not one of some types, which are none.
    #[inline]
    pub(crate) fn untold(&self, t: T) -> bool {
        self.is_open(t) && self.among(t).is_none()
    }

    /// Whether the unknown `u`, made equal to `to`, may be fewer types there.
    pub(super) fn fewer(&self, u: T, to: T) -> bool {
        self.any_among() && self.made_among(u).map(|a| a.len()) != self.among(to).map(|a| a.len())
    }

    /// Whether `a` or `b` is unknown and known to be of no outermost constructor that the other, known, has.
    #[inline]
    pub(crate) fn barred(&self, a: T, b: T) -> bool {
        self.any_among() && self.bars(a, b)
    }

    #[cold]
    fn bars(&self, a: T, b: T) -> bool {
        let out = |a: T, b: T| !self.is_open(b) && self.among(a).is_some_and(|all| self.like(b, all).is_none());
        out(a, b) || out(b, a)
    }

    /// The first place in `all` of a type that `t` is not `unlike`.
    pub(super) fn like(&self, t: T, all: &Among) -> Option<usize> {
        match self.head(t) {
            None | Some(Head::Wrong) => all.iter().position(|p| !self.unlike(t, p)),
            Some(_) => all.find(self.key_of(t)).unwrap_or_else(|| all.iter().position(|p| !self.unlike(t, p))),
        }
    }

    /// The `Key` of the outermost constructor of `t`, known.
    pub(super) fn key_of(&self, t: T) -> Option<Key> {
        match self.head(t)? {
            Head::Foreign(e) => Some(Key::Foreign(*e)),
            Head::Sum(s) => Some(Key::Sum(s.def, s.args.len())),
            Head::Rec(s) => Some(Key::Rec(s.def, s.args.len())),
            Head::Tuple => Some(Key::Tuple(self.parts(t).len())),
            _ => None,
        }
    }

    /// Makes the unknowns `old` and `new` one; whether some type is left for it.
    #[cold]
    fn link_open(&mut self, old: T, new: T) -> bool {
        let held = old.0 < self.floor;
        let (a, b) = match (self.made_among(old), self.made_among(new)) {
            (_, None) => {
                self.link(new, old);
                return true;
            }
            (None, Some(_)) => {
                if !held {
                    self.link(old, new);
                }
                return !held;
            }
            (Some(a), Some(b)) => (a.clone(), b.clone()),
        };
        let both: Vec<Ty> = a.iter().filter(|p| b.has(p)).cloned().collect();
        match both.len() {
            0 => return false,
            n if n == a.len() => self.link(new, old),
            _ if held => return false,
            n if n == b.len() => self.link(old, new),
            _ => {
                let to = self.one_of(&both.into_iter().collect());
                self.link(old, to);
                self.link(new, to);
            }
        }
        true
    }

    /// The function type of `params` giving `result`.
    pub(crate) fn func(&mut self, params: &[T], result: T) -> T {
        self.made_of(Head::Fn, |all| {
            all.extend_from_slice(params);
            all.push(result);
        })
    }

    /// The type of the outermost constructor `head` on the parts `f` lists.
    fn made_of(&mut self, head: Head, f: impl FnOnce(&mut Vec<T>)) -> T {
        let mut all = std::mem::take(&mut self.left);
        all.clear();
        f(&mut all);
        let t = self.made(head, &all);
        self.left = all;
        t
    }

    pub(crate) fn tuple(&mut self, ts: &[T]) -> T {
        self.made(Head::Tuple, ts)
    }

    /// Forgets every type, its space kept for others.
    pub(super) fn clear(&mut self) {
        self.nodes.clear();
        self.args.clear();
        self.trail.clear();
        self.moved.clear();
        self.read.clear();
        self.written.get_mut().clear();
        self.seen.clear();
        self.among.clear();
        if self.numbers.used {
            self.numbers = Numbers::default();
        }
        (self.floor, self.trials, self.stamp, self.held) = (0, 0, 0, 0);
    }

    /// A type equal to no other.
    pub(crate) fn own(&mut self) -> T {
        self.held += 1;
        self.made(Head::Held(u32::MAX - self.held), &[])
    }

    /// The type `t`, its variable `k` the type `vars` gives it.
    pub(crate) fn of(&mut self, t: &Ty, vars: &mut dyn FnMut(&mut Types, u32) -> T) -> T {
        self.of_in(t, &mut FastMap::default(), vars)
    }

    /// `of`, `done` the large types with variables read so far, by their places.
    fn of_in(&mut self, t: &Ty, done: &mut FastMap<KeptAt, T>, vars: &mut dyn FnMut(&mut Types, u32) -> T) -> T {
        crate::types::came_to();
        if stack_low() {
            return on_new_stack(|| self.of_in(t, done, vars));
        }
        let closed = !t.has_vars();
        if closed && let Some(r) = self.read.get(t) {
            return *r;
        }
        let at = if closed { None } else { t.kept_at() };
        if let Some(r) = at.and_then(|at| done.get(&at)) {
            return *r;
        }
        let r = match t {
            Ty::Var(k) => return vars(self, *k),
            Ty::Foreign(e, ts) => self.of_all(Head::Foreign(*e), ts.iter(), done, vars),
            Ty::Tuple(ts) => self.of_all(Head::Tuple, ts.iter(), done, vars),
            Ty::Sum(s) => self.of_all(Head::Sum(s.clone()), &*s.args, done, vars),
            Ty::Rec(s) => self.of_all(Head::Rec(s.clone()), &*s.args, done, vars),
            Ty::Fn(ps, r) => self.of_all(Head::Fn, ps.iter().chain([&**r]), done, vars),
            Ty::Nothing => self.made(Head::Nothing, &[]),
            Ty::RecVar(_) => unreachable!("a type inside a recursive sum"),
        };
        if closed && self.trials == 0 {
            self.read.insert(t.clone(), r);
        }
        at.map(|at| done.insert(at, r));
        r
    }

    fn of_all<'t>(&mut self, head: Head, ts: impl IntoIterator<Item = &'t Ty>, done: &mut FastMap<KeptAt, T>, vars: &mut dyn FnMut(&mut Types, u32) -> T) -> T {
        let from = self.parts.len();
        for t in ts {
            let t = self.of_in(t, done, vars);
            self.parts.push(t);
        }
        let parts = std::mem::take(&mut self.parts);
        let t = self.made(head, &parts[from..]);
        self.parts = parts;
        self.parts.truncate(from);
        t
    }

    /// The type `t` was made equal to.
    pub(crate) fn root(&self, mut t: T) -> T {
        loop {
            let l = self.nodes[t.0 as usize].link;
            if l == t {
                return t;
            }
            t = l;
        }
    }

    /// `root`, the way there made short for later ones.
    pub(super) fn short(&mut self, t: T) -> T {
        let next = self.nodes[t.0 as usize].link;
        if self.nodes[next.0 as usize].link == next {
            return next;
        }
        let r = self.root(next);
        if self.trials == 0 && self.trail.is_empty() {
            let mut t = t;
            while t != r {
                t = std::mem::replace(&mut self.nodes[t.0 as usize].link, r);
            }
        }
        r
    }

    /// Makes every link go to the root, outside trials, as no link is undone any more; not in a small
    /// store, where no way there is long.
    pub(super) fn shorten(&mut self) {
        const SMALL: usize = 1000;
        debug_assert_eq!(self.trials, 0);
        if self.nodes.len() - (self.before as usize) < SMALL {
            return;
        }
        for i in self.before..self.nodes.len() as u32 {
            let mut t = T(i);
            let next = self.nodes[i as usize].link;
            if self.nodes[next.0 as usize].link == next {
                continue;
            }
            let r = self.root(next);
            while t != r {
                t = std::mem::replace(&mut self.nodes[t.0 as usize].link, r);
            }
        }
    }

    /// The innermost part of `t` known to hold all the unknowns in it, the way there made short for
    /// later ones.
    fn inner(&mut self, t: T) -> T {
        let from = self.root(t);
        let mut r = from;
        while self.nodes[r.0 as usize].inner != r {
            r = self.root(self.nodes[r.0 as usize].inner);
        }
        // While links may be undone, the way is made short as `passed` sets `inner`, to be undone with
        // them, and nothing is noted closed.
        let stable = self.trials == 0 && self.trail.is_empty();
        let mut t = from;
        while t != r {
            let closed = self.nodes[r.0 as usize].closed;
            let n = &mut self.nodes[t.0 as usize];
            let next = std::mem::replace(&mut n.inner, r);
            match stable {
                true => n.closed = closed,
                false => self.moved.push((t, next)),
            }
            t = self.root(next);
        }
        r
    }

    /// Whether `part` is in `t`, or what either was made equal to on the way.
    pub(crate) fn mentions(&self, t: T, part: T) -> bool {
        let mut left = vec![t];
        while let Some(mut t) = left.pop() {
            loop {
                let l = self.nodes[t.0 as usize].link;
                if t == part {
                    return true;
                }
                if l == t {
                    break;
                }
                t = l;
            }
            left.extend_from_slice(self.own_parts(t));
        }
        false
    }

    /// The outermost constructor of `t`, none while it is unknown.
    pub(crate) fn head(&self, t: T) -> Option<&Head> {
        self.nodes[self.root(t).0 as usize].head.as_ref()
    }

    /// The type `t` where it is one without arguments, written out.
    pub(crate) fn only(&self, t: T) -> Option<Ty> {
        match self.head(t) {
            Some(Head::Foreign(e)) if self.parts(t).is_empty() => Some(Ty::Foreign(*e, Tys::default())),
            _ => None,
        }
    }

    /// The arguments of `t`: what a type holds, the positions of a tuple, the parameters of a
    /// function and then its result.
    pub(crate) fn parts(&self, t: T) -> &[T] {
        self.own_parts(self.root(t))
    }

    fn own_parts(&self, r: T) -> &[T] {
        let (a, b) = self.nodes[r.0 as usize].args;
        &self.args[a as usize..b as usize]
    }

    /// The parameters and the result of the function type `t`.
    pub(crate) fn function(&self, t: T) -> Option<(&[T], T)> {
        match self.head(t) {
            Some(Head::Fn) => self.parts(t).split_last().map(|(r, ps)| (ps, *r)),
            _ => None,
        }
    }

    /// Whether `t` was made as a function type, not found to be one.
    pub(crate) fn is_function_made(&self, t: T) -> bool {
        self.root(t) == t && matches!(self.head(t), Some(Head::Fn))
    }

    pub(super) fn is_open(&self, t: T) -> bool {
        self.head(t).is_none()
    }

    /// Whether `t` is known to hold no unknown.
    pub(super) fn closed(&self, t: T) -> bool {
        self.nodes[self.root(t).0 as usize].closed
    }

    pub(super) fn is_wrong(&self, t: T) -> bool {
        matches!(self.head(t), Some(Head::Wrong))
    }

    /// Whether `a` and `b` are of one outermost constructor, all functions being so.
    pub(super) fn alike(&self, a: T, b: T) -> bool {
        let n = self.parts(a).len() == self.parts(b).len();
        match (self.head(a), self.head(b)) {
            (Some(Head::Fn), Some(Head::Fn)) | (Some(Head::Wrong), _) | (_, Some(Head::Wrong)) => true,
            (Some(x), Some(y)) => n && x.same(y),
            _ => false,
        }
    }

    /// Whether `t` is known to be no instance of `pattern` by their outermost constructors.
    pub(super) fn unlike(&self, t: T, pattern: &Ty) -> bool {
        match (self.head(t), pattern) {
            (_, Ty::Var(_)) | (Some(Head::Wrong), _) => false,
            (None, _) => self.among(t).is_some_and(|all| !all.has(pattern)),
            (Some(Head::Foreign(a)), Ty::Foreign(b, _)) => a != b,
            (Some(Head::Sum(a)), Ty::Sum(b)) | (Some(Head::Rec(a)), Ty::Rec(b)) => !a.same_def(b),
            (Some(Head::Tuple), Ty::Tuple(ts)) => ts.len() != self.parts(t).len(),
            (Some(Head::Fn), Ty::Fn(ps, _)) => ps.len() + 1 != self.parts(t).len(),
            _ => true,
        }
    }

    /// Whether `a` and `b` differ, and only where both are unknown.
    pub(super) fn both_unknown(&self, a: T, b: T) -> bool {
        let (mut left, mut differ) = (vec![(a, b)], false);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some((a, b)) = left.pop() {
            let (a, b) = (self.root(a), self.root(b));
            if a == b || self.is_open(a) && self.is_open(b) {
                differ |= a != b;
                continue;
            }
            if !seen.insert((a, b)) {
                continue;
            }
            if self.is_open(a) || self.is_open(b) || !self.alike(a, b) || self.own_parts(a).len() != self.own_parts(b).len() {
                return false;
            }
            left.extend(self.own_parts(a).iter().copied().zip(self.own_parts(b).iter().copied()));
        }
        differ
    }

    /// The unknowns in `ts`, each once, added to `out`.
    pub(super) fn unknowns(&mut self, ts: &[T], out: &mut Vec<T>) {
        self.walk(ts, &mut |t| out.push(t));
    }

    /// `unknowns`, in the order `Written` meets them.
    pub(crate) fn variables(&self, ts: &[T], out: &mut Vec<T>) {
        let mut left: Vec<T> = ts.iter().rev().copied().collect();
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(t) = left.pop() {
            let r = self.root(t);
            if self.nodes[r.0 as usize].closed || !seen.insert(r) {
                continue;
            }
            match self.is_open(r) {
                true => out.push(r),
                false => left.extend(self.own_parts(r).iter().rev()),
            }
        }
    }

    /// The types `ts` in the order written, each unknown and each type of its own by when it is first
    /// met, after `first`: the same for lists of types that differ only in those; none for long ones.
    pub(super) fn shape(&mut self, first: u32, ts: impl DoubleEndedIterator<Item = T>) -> Option<&[u32]> {
        const MOST: usize = 64;
        let mut out = std::mem::take(&mut self.shape);
        out.clear();
        out.push(first);
        let mut met: Vec<(bool, u32)> = Vec::new();
        let mut left = std::mem::take(&mut self.left);
        left.clear();
        left.extend(ts.rev());
        while let Some(t) = left.pop().filter(|_| out.len() < MOST) {
            let r = self.root(t);
            let parts = self.own_parts(r);
            let mut own = |tag: u32, x: (bool, u32)| {
                let k = met.iter().position(|m| *m == x).unwrap_or_else(|| {
                    met.push(x);
                    met.len() - 1
                });
                out.push(tag | (k as u32) << 4);
            };
            let n = (parts.len() as u32) << 4;
            match &self.nodes[r.0 as usize].head {
                None => {
                    own(0, (false, r.0));
                    if let Some(all) = self.made_among(r) {
                        out.extend([9 | (all.len() as u32) << 4, all.0.id]);
                    }
                }
                Some(Head::Held(k)) => own(1, (true, *k)),
                Some(h) => {
                    let at = out.len();
                    h.key(&mut out);
                    out[at] |= n;
                }
            }
            left.extend(parts.iter().rev());
        }
        (self.shape, self.left) = (out, left);
        (self.shape.len() < MOST).then_some(&self.shape)
    }

    /// `t` with an unknown of its own for each of it; `done`, what each part that holds one became.
    pub(super) fn copied(&mut self, t: T, done: &mut FastMap<T, T>) -> T {
        crate::types::came_to();
        if stack_low() {
            return on_new_stack(|| self.copied(t, done));
        }
        let r = self.root(t);
        if self.nodes[r.0 as usize].closed {
            return r;
        }
        if let Some(t) = done.get(&r) {
            return *t;
        }
        let t = match (self.nodes[r.0 as usize].head.clone(), self.made_among(r).cloned()) {
            (Some(head), _) => {
                let parts: Vec<T> = self.own_parts(r).to_vec().into_iter().map(|t| self.copied(t, done)).collect();
                self.made(head, &parts)
            }
            (None, Some(all)) => self.one_of(&all),
            (None, None) => self.unknown(),
        };
        done.insert(r, t);
        t
    }

    /// `f` on each unknown in `ts`; notes the types found without any, and of each other one the part
    /// that holds all its unknowns (`Node::inner`).
    fn walk(&mut self, ts: &[T], f: &mut dyn FnMut(T)) {
        if ts.iter().all(|t| self.nodes[self.root(*t).0 as usize].closed) {
            return;
        }
        // `seen` is the stamp where a walk came to a node, one more where it holds no unknown.
        self.stamp += 2;
        self.seen.resize(self.nodes.len(), 0);
        let mut left = std::mem::take(&mut self.walks);
        left.clear();
        left.extend(ts.iter().rev().map(|t| (*t, false)));
        while let Some((t, done)) = left.pop() {
            if done {
                self.passed(t);
                continue;
            }
            let r = self.inner(t);
            let n = &self.nodes[r.0 as usize];
            if n.closed || std::mem::replace(&mut self.seen[r.0 as usize], self.stamp) >= self.stamp {
                continue;
            }
            match n.head {
                None => f(r),
                Some(_) => {
                    left.push((r, true));
                    left.extend(self.own_parts(r).iter().rev().map(|p| (*p, false)));
                }
            }
        }
        self.walks = left;
    }

    /// `walk` came to all the parts of `r`: it is closed where none holds an unknown, and where one holds all,
    /// that is its `inner` one, to be undone with the links it rests on.
    fn passed(&mut self, r: T) {
        let (from, to) = self.nodes[r.0 as usize].args;
        let mut open = None;
        for k in from..to {
            let q = self.inner(self.args[k as usize]);
            if self.nodes[q.0 as usize].closed || self.seen[q.0 as usize] == self.stamp + 1 {
                continue;
            }
            match open {
                Some(o) if o != q => return,
                _ => open = Some(q),
            }
        }
        let stable = self.trials == 0 && self.trail.is_empty();
        match open {
            None => {
                self.seen[r.0 as usize] = self.stamp + 1;
                self.nodes[r.0 as usize].closed |= stable;
            }
            Some(q) => {
                if !stable {
                    self.moved.push((r, self.nodes[r.0 as usize].inner));
                }
                self.nodes[r.0 as usize].inner = q;
            }
        }
    }

    fn occurs(&mut self, u: T, t: T) -> bool {
        let mut found = false;
        self.walk(&[t], &mut |v| found |= v == u);
        found
    }

    /// Notes which of `ts` hold no unknown, which the trials that compare them cannot, where some
    /// take long.
    pub(super) fn note_closed(&mut self, ts: impl IntoIterator<Item = T>) {
        if self.numbers.used {
            ts.into_iter().for_each(|t| self.walk(&[t], &mut |_| ()));
        }
    }

    /// The number of `t`, which is `closed` (`Numbers`).
    fn number(&mut self, t: T) -> u32 {
        let Numbers { mut made, mut of, .. } = std::mem::take(&mut self.numbers);
        of.resize(self.nodes.len(), 0);
        let mut left = vec![t];
        let mut key = Vec::new();
        while let Some(&t) = left.last() {
            let r = self.root(t);
            let (from, parts) = (left.len(), self.own_parts(r));
            if of[r.0 as usize] == 0 {
                left.extend(parts.iter().filter(|p| of[self.root(**p).0 as usize] == 0));
            }
            if left.len() > from {
                continue;
            }
            left.pop();
            if of[r.0 as usize] != 0 {
                continue;
            }
            key.clear();
            self.nodes[r.0 as usize].head.as_ref().unwrap_or(&Head::Wrong).key(&mut key);
            let head = key.len();
            key.extend(parts.iter().map(|p| of[self.root(*p).0 as usize]));
            let next = made.len() as u32 + 1;
            of[r.0 as usize] = match key[0] == Head::WRONG || key[head..].contains(&Numbers::WRONG) {
                true => Numbers::WRONG,
                false => *made.entry(key.as_slice().into()).or_insert(next),
            };
        }
        let n = of[self.root(t).0 as usize];
        self.numbers = Numbers { made, of, used: true };
        n
    }

    /// Makes `a` and `b` equal as far as they can be; where they cannot, the caller goes back to
    /// its mark.
    pub(super) fn unify(&mut self, a: T, b: T) -> Result<(), Clash> {
        let (a, b) = (self.short(a), self.short(b));
        let mut left = std::mem::take(&mut self.pairs);
        left.clear();
        left.push((a, b, false));
        let r = self.unify_all(&mut left);
        self.pairs = left;
        r
    }

    fn unify_all(&mut self, left: &mut Vec<(T, T, bool)>) -> Result<(), Clash> {
        // A pair, or one whose parts were made equal before it is come to again: linked sooner, the
        // parts of one would be hidden from `occurs`, as they are where one fits by a wrong part.
        let mut wrong = false;
        const LONG: u32 = if cfg!(test) { 0 } else { 64 };
        let mut steps = 0;
        while let Some((a, b, parts)) = left.pop() {
            let (a, b) = (self.root(a), self.root(b));
            if a == b {
                continue;
            }
            let (old, new) = (a.min(b), a.max(b));
            if parts {
                if !wrong {
                    self.link(new, old);
                }
                continue;
            }
            let clash = Err(Clash(a, b));
            match (self.is_open(a), self.is_open(b)) {
                (true, true) if new.0 < self.floor => return clash,
                (true, true) if !self.any_among() => self.link(new, old),
                (true, true) if self.link_open(old, new) => {}
                (true, true) => return clash,
                (false, false) => {
                    if self.is_wrong(a) || self.is_wrong(b) {
                        wrong = true;
                        continue;
                    }
                    if !self.alike(a, b) || self.parts(a).len() != self.parts(b).len() {
                        return clash;
                    }
                    steps += 1;
                    if steps > LONG && self.nodes[a.0 as usize].closed && self.nodes[b.0 as usize].closed {
                        match (self.number(a), self.number(b)) {
                            (Numbers::WRONG, _) | (_, Numbers::WRONG) => {}
                            (x, y) if x == y => {
                                self.link(new, old);
                                continue;
                            }
                            _ if self.trials > 0 => return clash,
                            _ => {}
                        }
                    }
                    left.push((a, b, true));
                    let pairs = self.own_parts(a).iter().zip(self.own_parts(b));
                    left.extend(pairs.rev().map(|(x, y)| (*x, *y, false)));
                }
                (open, _) => {
                    let (u, t) = if open { (a, b) } else { (b, a) };
                    if u.0 < self.floor || matches!(self.head(t), Some(Head::Nothing)) || self.barred(u, t) || self.occurs(u, t) {
                        return clash;
                    }
                    self.link(u, t);
                }
            }
        }
        Ok(())
    }

    fn link(&mut self, from: T, to: T) {
        self.nodes[from.0 as usize].link = to;
        self.trail.push(from);
    }

    pub(super) fn mark(&mut self) -> Mark {
        Mark { nodes: self.nodes.len(), args: self.args.len(), trail: self.trail.len(), moved: self.moved.len(), floor: self.floor }
    }

    /// Undoes the links made since `m`; what was made since stays.
    pub(super) fn unlink(&mut self, m: Mark) {
        for t in self.trail.drain(m.trail..) {
            self.nodes[t.0 as usize].link = t;
        }
        // What was made since may hold an unknown that was linked to a type without.
        self.numbers.of.truncate(m.nodes);
        if self.moved.len() > m.moved {
            for (t, inner) in self.moved.drain(m.moved..).rev() {
                self.nodes[t.0 as usize].inner = inner;
            }
            // What was made since may have taken the `inner` of a part.
            for (k, n) in self.nodes.iter_mut().enumerate().skip(m.nodes) {
                n.inner = T(k as u32);
            }
        }
    }

    /// Goes back to `m`, without what was made and linked since.
    fn back(&mut self, m: Mark) {
        self.unlink(m);
        self.nodes.truncate(m.nodes);
        self.args.truncate(m.args);
        while self.among.last().is_some_and(|(t, _)| t.0 as usize >= m.nodes) {
            self.among.pop();
        }
        self.floor = m.floor;
    }

    /// What `f` finds, the store after it as before.
    pub(super) fn trial<R>(&mut self, f: impl FnOnce(&mut Types) -> R) -> R {
        #[cfg(test)]
        super::TRIED.with(|n| n.set(n.get() + 1));
        let m = self.mark();
        self.trials += 1;
        let r = f(self);
        self.trials -= 1;
        self.back(m);
        r
    }

    /// `t`, a type of the trial under way, written out; none of `written` is of types gone after it.
    pub(super) fn shown(&self, t: T) -> Ty {
        let kept = self.written.take();
        let out = Written::new(self, 0).ty(t);
        self.written.replace(kept);
        out
    }

    /// From here on only unknowns not made yet are bound, until the trial ends.
    pub(super) fn hold(&mut self) {
        self.floor = self.nodes.len() as u32;
    }

    /// Whether no unknown was bound since `settled`.
    pub(super) fn is_settled(&self) -> bool {
        self.trail.is_empty()
    }

    /// The unknowns bound since the last call, whose links stay; the list is given back by `kept`.
    pub(super) fn settled(&mut self) -> Vec<T> {
        let mut bound = std::mem::take(&mut self.trail);
        self.moved.clear();
        bound.retain(|t| self.nodes[t.0 as usize].head.is_none());
        bound
    }

    /// Uses the space of `list` for the links to come; there are none yet.
    pub(super) fn kept(&mut self, mut list: Vec<T>) {
        list.clear();
        self.trail = list;
    }
}

/// Types written out once solved, the unknowns left in them made type variables numbered in
/// the order met.
pub(crate) struct Written<'s> {
    types: &'s Types,
    /// The number of its first type variable, after those a `Head::Held` stands for.
    first: u32,
    vars: FastMap<T, u32>,
    done: FastMap<T, Ty>,
    /// Unknowns written as another type.
    as_of: FastMap<T, T>,
    /// What `vars_of` finds, from no variable known, for a sum of a pattern, by its place, at a type.
    bound: FastMap<(usize, T), (Arc<Sum>, Vars)>,
    /// What `sum` made with each set of variables: sums nested deep share their parts.
    mapped: FastMap<Vars, crate::types::Mapped>,
}

/// The types of the variables of a pattern, in the order met.
type Vars = Vec<(u32, Ty)>;

impl<'s> Written<'s> {
    pub(super) fn new(types: &'s Types, first: u32) -> Written<'s> {
        Written { types, first, vars: FastMap::default(), done: FastMap::default(), as_of: FastMap::default(), bound: FastMap::default(), mapped: FastMap::default() }
    }

    /// Writes `t`, while it is not known, as `u`.
    pub(crate) fn write_as(&mut self, t: T, u: T) {
        let (t, u) = (self.types.root(t), self.types.root(u));
        if t != u && self.types.head(t).is_none() {
            self.as_of.insert(t, u);
        }
    }

    /// The number of type variables so far: those of a signature where only it was written out.
    pub(crate) fn vars(&self) -> u32 {
        self.first + self.vars.len() as u32
    }

    pub(crate) fn ty(&mut self, t: T) -> Ty {
        crate::types::came_to();
        if stack_low() {
            return on_new_stack(|| self.ty(t));
        }
        let r = self.types.root(t);
        let Some(head) = self.types.head(r) else {
            if let Some(u) = self.as_of.remove(&r) {
                let out = self.ty(u);
                self.as_of.insert(r, u);
                return out;
            }
            let next = self.vars();
            return Ty::Var(*self.vars.entry(r).or_insert(next));
        };
        if let Head::Wrong = head {
            let next = self.vars();
            return Ty::Var(*self.vars.entry(r).or_insert(next));
        }
        let closed = self.types.nodes[r.0 as usize].closed;
        let done = if closed { self.types.written.borrow().get(&r).cloned() } else { None };
        if let Some(t) = done.or_else(|| self.done.get(&r).cloned()) {
            return t;
        }
        let parts = self.types.own_parts(r);
        let out = match head {
            Head::Foreign(e) => Ty::Foreign(*e, self.all(parts)),
            Head::Tuple => Ty::Tuple(self.all(parts)),
            Head::Sum(s) => self.sum(&Ty::Sum(s.clone()), &s.args, parts),
            Head::Rec(s) => self.sum(&Ty::Rec(s.clone()), &s.args, parts),
            Head::Fn => {
                let (result, params) = parts.split_last().expect("a result");
                Ty::Fn(self.all(params), self.ty(*result).into())
            }
            Head::Held(k) => Ty::Var(*k),
            Head::Nothing | Head::Wrong => Ty::Nothing,
        };
        match closed && !out.has_vars() {
            true => _ = self.types.written.borrow_mut().insert(r, out.clone()),
            false => _ = self.done.insert(r, out.clone()),
        }
        out
    }

    fn all(&mut self, ts: &[T]) -> Tys {
        ts.iter().map(|t| self.ty(*t)).collect()
    }

    /// The sum `whole`, read with the arguments `args`, given the arguments `parts`.
    fn sum(&mut self, whole: &Ty, args: &[Ty], parts: &[T]) -> Ty {
        let mut vars: Vars = Vec::new();
        args.iter().zip(parts).for_each(|(a, t)| self.vars_of(a, *t, &mut vars));
        let f = vars.clone();
        let done = self.mapped.entry(vars).or_default();
        whole.map_shared(done, &mut |k| f.iter().find(|(j, _)| *j == k).map_or(Ty::Nothing, |(_, t)| t.clone()))
    }

    /// Puts in `vars` what each variable of `pattern` is where the whole is `t`.
    fn vars_of(&mut self, pattern: &Ty, t: T, vars: &mut Vec<(u32, Ty)>) {
        crate::types::came_to();
        if !pattern.has_vars() {
            return;
        }
        if stack_low() {
            return on_new_stack(|| self.vars_of(pattern, t, vars));
        }
        let types = self.types;
        let each: Vec<&Ty> = match pattern {
            Ty::Var(k) => {
                if vars.iter().all(|(j, _)| j != k) {
                    vars.push((*k, self.ty(t)));
                }
                return;
            }
            Ty::Fn(ps, r) => ps.iter().chain([&**r]).collect(),
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.iter().collect(),
            Ty::Sum(s) | Ty::Rec(s) if vars.is_empty() => {
                let at = (Arc::as_ptr(s) as usize, types.root(t));
                if let Some((_, found)) = self.bound.get(&at) {
                    vars.clone_from(found);
                    return;
                }
                s.args.iter().zip(types.parts(t)).for_each(|(p, t)| self.vars_of(p, *t, vars));
                self.bound.insert(at, (s.clone(), vars.clone()));
                return;
            }
            Ty::Sum(s) | Ty::Rec(s) => s.args.iter().collect(),
            Ty::Nothing | Ty::RecVar(_) => return,
        };
        each.into_iter().zip(types.parts(t)).for_each(|(p, t)| self.vars_of(p, *t, vars));
    }
}
