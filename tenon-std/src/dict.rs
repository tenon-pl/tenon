//! The Rust of the module `dict`: maps from keys to values (`Dict`) and their functions.

use std::rc::Rc;
use std::sync::Arc;
use tenon_lang::rt::{Conv, Each, Form, FormOut, FormPart, Makes, Out, Part, Same};
use tenon_lang::{Arg, Carrier, Cx, Data, Error, Foreign, Last, Rep, RepRef, Shape, Value};
use super::io::Show;
use super::list::{List, same_type, sorted, written};
use super::num::{Eq, Ord};

/// A map of the language, `(dict k v)`: its entries in ascending key order, then those whose key
/// is not `<=` itself, in the order they were added. A clone shares the entries. Compiled code
/// holds a `Dict` of the Rust types of its keys and values; a run in process holds a
/// `Dict<Value, Value>` in an object (`Values`).
pub struct Dict<K, V> {
    tree: Tree<K, V>,
    /// The number of entries whose key is `<=` itself, which come first.
    ordered: usize,
}

type Tree<K, V> = Option<Rc<Node<K, V>>>;

/// The position of a key, and the entry there where it has one.
type Found<'a, K, V> = (usize, Option<&'a (K, V)>);

/// A node of a tree balanced by size: where its two children hold more than one entry together,
/// neither holds more than `HEAVY` times as many as the other.
struct Node<K, V> {
    size: usize,
    entry: Rc<(K, V)>,
    children: [Tree<K, V>; 2],
}

/// With 3, one `lift`, or two where the inner grandchild is at least twice the outer one, balance
/// a node again after one entry more or less; other pairs of factors need not.
const HEAVY: usize = 3;

impl<K, V> Clone for Dict<K, V> {
    fn clone(&self) -> Dict<K, V> {
        Dict { tree: self.tree.clone(), ordered: self.ordered }
    }
}

impl<K, V> Clone for Node<K, V> {
    fn clone(&self) -> Node<K, V> {
        Node { size: self.size, entry: self.entry.clone(), children: self.children.clone() }
    }
}

impl<K, V> Default for Dict<K, V> {
    fn default() -> Dict<K, V> {
        Dict { tree: None, ordered: 0 }
    }
}

impl<K: std::fmt::Debug, V: std::fmt::Debug> std::fmt::Debug for Dict<K, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter().map(|(k, v)| (k, v))).finish()
    }
}

fn size<K, V>(t: &Tree<K, V>) -> usize {
    t.as_ref().map_or(0, |n| n.size)
}

/// The tree of the next `n` entries of `entries`.
fn build<K, V>(entries: &mut impl Iterator<Item = (K, V)>, n: usize) -> Tree<K, V> {
    if n == 0 {
        return None;
    }
    let left = build(entries, n / 2);
    let entry = Rc::new(entries.next()?);
    let right = build(entries, n - n / 2 - 1);
    Some(Rc::new(Node { size: n, entry, children: [left, right] }))
}

fn insert<K, V>(t: &mut Tree<K, V>, at: usize, entry: Rc<(K, V)>) {
    let Some(n) = t else {
        *t = Some(Rc::new(Node { size: 1, entry, children: [None, None] }));
        return;
    };
    let n = Rc::make_mut(n);
    match at.checked_sub(size(&n.children[0]) + 1) {
        None => insert(&mut n.children[0], at, entry),
        Some(at) => insert(&mut n.children[1], at, entry),
    }
    n.balance();
}

/// The entry at `at`, less than the size of `t`, taken out.
fn take<K, V>(t: &mut Tree<K, V>, at: usize) -> Rc<(K, V)> {
    let n = Rc::make_mut(t.as_mut().expect("a position within the tree"));
    let (left, right) = (size(&n.children[0]), size(&n.children[1]));
    let out = if at < left {
        take(&mut n.children[0], at)
    } else if at > left {
        take(&mut n.children[1], at - left - 1)
    } else if left == 0 || right == 0 {
        let (out, [l, r]) = (n.entry.clone(), std::mem::take(&mut n.children));
        *t = l.or(r);
        return out;
    } else {
        let next = match left > right {
            true => take(&mut n.children[0], left - 1),
            false => take(&mut n.children[1], 0),
        };
        std::mem::replace(&mut n.entry, next)
    };
    n.balance();
    out
}

/// `value` in place of that of the entry at `at`, whose key stays.
fn replace<K: Clone, V>(t: &mut Tree<K, V>, at: usize, value: V) {
    let n = Rc::make_mut(t.as_mut().expect("a position within the tree"));
    let left = size(&n.children[0]);
    if at < left {
        replace(&mut n.children[0], at, value);
    } else if at > left {
        replace(&mut n.children[1], at - left - 1, value);
    } else if let Some((_, v)) = Rc::get_mut(&mut n.entry) {
        *v = value;
    } else {
        n.entry = Rc::new((n.entry.0.clone(), value));
    }
}

impl<K, V> Node<K, V> {
    fn resize(&mut self) {
        self.size = size(&self.children[0]) + size(&self.children[1]) + 1;
    }

    /// Its size and balance again, where one of its children has an entry more or less.
    fn balance(&mut self) {
        self.resize();
        let sizes = [size(&self.children[0]), size(&self.children[1])];
        if sizes[0] + sizes[1] < 2 {
            return;
        }
        for side in [0, 1] {
            if sizes[side] > HEAVY * sizes[1 - side] {
                let child = Rc::make_mut(self.children[side].as_mut().expect("the larger child"));
                if size(&child.children[1 - side]) >= 2 * size(&child.children[side]) {
                    child.lift(1 - side);
                }
                self.lift(side);
                return;
            }
        }
    }

    /// The child on `side` in the place of this node, which becomes its child on the other side.
    fn lift(&mut self, side: usize) {
        let mut child = self.children[side].take().expect("a child to lift");
        let c = Rc::make_mut(&mut child);
        self.children[side] = c.children[1 - side].take();
        self.resize();
        std::mem::swap(self, c);
        self.children[1 - side] = Some(child);
        self.resize();
    }
}

/// The entries of a tree in order.
struct Iter<'a, K, V> {
    /// The nodes whose entry and right child are still to come, the next one last.
    nodes: Vec<&'a Node<K, V>>,
}

impl<'a, K, V> Iter<'a, K, V> {
    fn down(&mut self, mut t: &'a Tree<K, V>) {
        while let Some(n) = t {
            self.nodes.push(n);
            t = &n.children[0];
        }
    }
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = &'a (K, V);
    fn next(&mut self) -> Option<&'a (K, V)> {
        let n = self.nodes.pop()?;
        self.down(&n.children[1]);
        Some(&n.entry)
    }
}

fn mapped<'a, K, V, A, B>(t: &'a Tree<K, V>, f: &mut impl FnMut(&'a K, &'a V) -> (A, B)) -> Tree<A, B> {
    let n = t.as_ref()?;
    let left = mapped(&n.children[0], f);
    let entry = Rc::new(f(&n.entry.0, &n.entry.1));
    let right = mapped(&n.children[1], f);
    Some(Rc::new(Node { size: n.size, entry, children: [left, right] }))
}

impl<K, V> Dict<K, V> {
    pub fn len(&self) -> usize {
        size(&self.tree)
    }

    pub fn is_empty(&self) -> bool {
        self.tree.is_none()
    }

    /// Its entries in order.
    pub fn iter(&self) -> impl Iterator<Item = &(K, V)> {
        let mut i = Iter { nodes: Vec::new() };
        i.down(&self.tree);
        i
    }

    /// The entries `f` makes of its own, at the same positions.
    fn mapped<'a, A, B>(&'a self, mut f: impl FnMut(&'a K, &'a V) -> (A, B)) -> Dict<A, B> {
        Dict { tree: mapped(&self.tree, &mut f), ordered: self.ordered }
    }

    /// The position of the entry of `key`, a key `<=` itself, and the entry; where there is none,
    /// the position `key` goes to.
    #[inline]
    fn find<O: Ord<K>>(&self, cx: &Cx, ord: &O, key: &K) -> Result<Found<'_, K, V>, Error> {
        let (mut at, mut last, mut t) = (0, None, &self.tree);
        while let Some(n) = t {
            let here = at + size(&n.children[0]);
            if here < self.ordered && ord.lt(cx, key, &n.entry.0)? == 0 {
                (at, last, t) = (here + 1, Some(&*n.entry), &n.children[1]);
            } else {
                t = &n.children[0];
            }
        }
        match last {
            Some(e) if ord.lt(cx, &e.0, key)? == 0 => Ok((at - 1, last)),
            _ => Ok((at, None)),
        }
    }
}

impl Dict<Value, Value> {
    /// The map `v` holds, where it is one.
    pub fn of_value(v: &Value) -> Option<&Dict<Value, Value>> {
        match v {
            Value::Obj(o) => o.get::<Values>().map(|d| &d.0),
            _ => None,
        }
    }
}

/// The object a run in process holds a map in.
#[derive(Clone)]
pub(crate) struct Values(Dict<Value, Value>);

impl Foreign for Values {
    const NAME: &'static str = "dict";

    fn same(&self, o: &Values) -> bool {
        self.0.len() == o.0.len() && self.0.iter().zip(o.0.iter()).all(|((k, v), (l, w))| k.same(l) && v.same(w))
    }

    fn show(&self) -> String {
        format!("{{{}}}", self.0.iter().map(|(k, v)| format!("{}: {}", written(k), written(v))).collect::<Vec<_>>().join(", "))
    }
}

fn shape_of(key: Shape, value: Shape) -> Shape {
    Shape::Obj(std::any::TypeId::of::<Values>(), Values::NAME, vec![key, value])
}

impl RepRef for Dict<Value, Value> {
    fn shape() -> Shape {
        shape_of(Shape::Any, Shape::Any)
    }
    #[inline]
    fn from_ref(v: &Value) -> &Dict<Value, Value> {
        &<Values as RepRef>::from_ref(v).0
    }
}

impl<K: Data + 'static, V: Data + 'static> Rep for Dict<K, V> {
    const CARRIER: Carrier = Carrier::Obj;
    fn shape() -> Shape {
        shape_of(K::shape(), V::shape())
    }
    #[inline]
    fn from_value(v: &Value) -> Dict<K, V> {
        Rep::from_owned(v.clone())
    }
    #[inline]
    fn from_owned(v: Value) -> Dict<K, V> {
        same_type(<Values as Rep>::from_owned(v).0).unwrap_or_else(|d: Dict<Value, Value>| d.mapped(|k, v| (K::read(k.clone()), V::read(v.clone()))))
    }
    #[inline]
    fn into_value(self) -> Value {
        let value = |d: Dict<K, V>| d.mapped(|k, v| (k.with_value(Value::clone), v.with_value(Value::clone)));
        Values(same_type(self).unwrap_or_else(value)).into_value()
    }
}

impl<K: Data + 'static, V: Data + 'static> Arg for Dict<K, V> {
    type Of<'a> = Dict<K, V>;
    const TAKES: bool = true;
    fn shape() -> Shape {
        <Dict<K, V> as Rep>::shape()
    }
    #[inline]
    fn arg(v: &Value) -> Dict<K, V> {
        Rep::from_value(v)
    }
    #[inline]
    fn last<'x, 's: 'x>(l: Last<'s>, _: &'x mut Option<Value>) -> Dict<K, V> {
        match l {
            Last::Own(v) => Rep::from_owned(v),
            Last::Ref(v) => Rep::from_value(v),
        }
    }
    #[inline]
    fn arg_owned<'a>(v: Value) -> Self::Of<'a> {
        Rep::from_owned(v)
    }
}

impl<K: Conv, V: Conv> Conv for Dict<K, V> {
    fn value(&self) -> Value {
        Values(self.mapped(|k, v| (k.value(), v.value()))).into_value()
    }
    fn of(v: &Value) -> Dict<K, V> {
        Dict::<Value, Value>::from_ref(v).mapped(|k, v| (K::of(k), V::of(v)))
    }
}

impl<K: Same, V: Same> Same for Dict<K, V> {
    fn same(&self, o: &Dict<K, V>) -> bool {
        self.len() == o.len() && self.iter().zip(o.iter()).all(|(a, b)| a.0.same(&b.0) && a.1.same(&b.1))
    }
}

impl<K: Clone, V: Clone, B> Each<0, B> for Dict<K, V> {
    type Part = K;
    type Of = Dict<B, V>;
    fn each(self, mut f: impl FnMut(K) -> B) -> Dict<B, V> {
        self.mapped(|k, v| (f(k.clone()), v.clone()))
    }
}

impl<K: Clone, V: Clone, B> Each<1, B> for Dict<K, V> {
    type Part = V;
    type Of = Dict<K, B>;
    fn each(self, mut f: impl FnMut(V) -> B) -> Dict<K, B> {
        self.mapped(|k, v| (k.clone(), f(v.clone())))
    }
}

impl<'a, K, V: Clone, B> Each<0, B> for &'a Dict<K, V> {
    type Part = &'a K;
    type Of = Dict<B, V>;
    fn each(self, mut f: impl FnMut(&'a K) -> B) -> Dict<B, V> {
        self.mapped(|k, v| (f(k), v.clone()))
    }
}

impl<'a, K: Clone, V, B> Each<1, B> for &'a Dict<K, V> {
    type Part = &'a V;
    type Of = Dict<K, B>;
    fn each(self, mut f: impl FnMut(&'a V) -> B) -> Dict<K, B> {
        self.mapped(|k, v| (k.clone(), f(v)))
    }
}

impl<'a, X, Y, K: Part<'a, X>, V: Part<'a, Y>> Part<'a, Dict<X, Y>> for Dict<K, V> {
    fn part(x: &'a Dict<X, Y>) -> Dict<K, V> {
        x.mapped(|k, v| (K::part(k), V::part(v)))
    }
}

impl<'a, K, V> Part<'a, Dict<K, V>> for &'a Dict<K, V> {
    fn part(x: &'a Dict<K, V>) -> &'a Dict<K, V> {
        x
    }
}

impl<K: Form, V: Form> Form for Dict<K, V> {
    type Held = Dict<K::Held, V::Held>;
}

impl<'a, F: Form, G: Form, K: FormPart<'a, F>, V: FormPart<'a, G>> FormPart<'a, Dict<F, G>> for Dict<K, V>
where
    F::Held: 'a,
    G::Held: 'a,
{
    fn part_of(x: &'a Dict<F::Held, G::Held>) -> Dict<K, V> {
        x.mapped(|k, v| (K::part_of(k), V::part_of(v)))
    }
}

impl<'a, K, V, F: Makes<'a, K>, G: Makes<'a, V>> Makes<'a, Dict<K, V>> for Dict<F, G>
where
    F::Held: 'a,
    G::Held: 'a,
{
    fn make(x: &'a Dict<F::Held, G::Held>) -> Dict<K, V> {
        x.mapped(|k, v| (F::make(k), G::make(v)))
    }
}

impl<'a, F: Form, G: Form> FormPart<'a, Dict<F, G>> for &'a Dict<F::Held, G::Held> {
    fn part_of(x: &'a Dict<F::Held, G::Held>) -> &'a Dict<F::Held, G::Held> {
        x
    }
}

impl<X: Clone, Y: Clone, M, N, K: FormOut<X, M>, V: FormOut<Y, N>> FormOut<Dict<X, Y>, (M, N)> for Dict<K, V> {
    fn out_of(a: Dict<X, Y>) -> Dict<K::Held, V::Held> {
        a.mapped(|k, v| (K::out_of(k.clone()), V::out_of(v.clone())))
    }
}

impl<X: Clone, Y: Clone, K: Out<X>, V: Out<Y>> Out<Dict<X, Y>> for Dict<K, V> {
    fn out(a: Dict<X, Y>) -> Dict<K, V> {
        a.mapped(|k, v| (K::out(k.clone()), V::out(v.clone())))
    }
}

/// Of equal keys the first stays, with the value of the last, as `put` one after another gives.
#[inline]
pub fn of<K, V, O: Ord<K>>(cx: &Cx, ord: &O, l: List<(K, V)>) -> Result<Dict<K, V>, Error> {
    let (sorted, unordered) = sorted(cx, ord, l.0, |(k, _)| k)?;
    let mut entries: Vec<(K, V)> = Vec::with_capacity(sorted.len() + unordered.len());
    for (k, v) in sorted {
        match entries.last_mut() {
            Some(e) if ord.lt(cx, &e.0, &k)? == 0 && ord.lt(cx, &k, &e.0)? == 0 => e.1 = v,
            _ => entries.push((k, v)),
        }
    }
    let ordered = entries.len();
    entries.extend(unordered);
    let n = entries.len();
    Ok(Dict { tree: build(&mut entries.into_iter(), n), ordered })
}

#[inline]
pub fn get<K, V: Clone, O: Ord<K>>(cx: &Cx, ord: &O, key: &K, d: &Dict<K, V>) -> Result<Option<V>, Error> {
    if ord.le(cx, key, key)? == 0 {
        return Ok(None);
    }
    Ok(d.find(cx, ord, key)?.1.map(|(_, v)| v.clone()))
}

#[inline]
pub fn put<K: Clone, V, O: Ord<K>>(cx: &Cx, ord: &O, key: K, value: V, mut d: Dict<K, V>) -> Result<Dict<K, V>, Error> {
    if ord.le(cx, &key, &key)? == 0 {
        let end = d.len();
        insert(&mut d.tree, end, Rc::new((key, value)));
        return Ok(d);
    }
    match d.find(cx, ord, &key)? {
        (at, Some(_)) => replace(&mut d.tree, at, value),
        (at, None) => {
            insert(&mut d.tree, at, Rc::new((key, value)));
            d.ordered += 1;
        }
    }
    Ok(d)
}

#[inline]
pub fn remove<K, V, O: Ord<K>>(cx: &Cx, ord: &O, key: &K, mut d: Dict<K, V>) -> Result<Dict<K, V>, Error> {
    if ord.le(cx, key, key)? != 0 && let (at, Some(_)) = d.find(cx, ord, key)? {
        take(&mut d.tree, at);
        d.ordered -= 1;
    }
    Ok(d)
}

pub fn length<K, V>(d: &Dict<K, V>) -> i64 {
    d.len() as i64
}

pub fn entries<K: Clone, V: Clone>(d: &Dict<K, V>) -> List<(K, V)> {
    d.iter().cloned().collect()
}

pub fn keys<K: Clone, V>(d: &Dict<K, V>) -> List<K> {
    d.iter().map(|(k, _)| k.clone()).collect()
}

pub fn values<K, V: Clone>(d: &Dict<K, V>) -> List<V> {
    d.iter().map(|(_, v)| v.clone()).collect()
}

#[inline]
pub fn eq<K, V, E: Eq<K>, F: Eq<V>>(cx: &Cx, keys: &E, values: &F, x: &Dict<K, V>, y: &Dict<K, V>) -> Result<i64, Error> {
    if x.len() != y.len() {
        return Ok(0);
    }
    for ((k, v), (l, w)) in x.iter().zip(y.iter()) {
        if keys.eq(cx, k, l)? == 0 || values.eq(cx, v, w)? == 0 {
            return Ok(0);
        }
    }
    Ok(1)
}

#[inline]
pub fn show<K, V, E: Show<K>, F: Show<V>>(cx: &Cx, keys: &E, values: &F, d: &Dict<K, V>) -> Result<Arc<str>, Error> {
    let entry = |(k, v): &(K, V)| Ok(format!("{}: {}", keys.show(cx, k)?, values.show(cx, v)?));
    Ok(format!("{{{}}}", d.iter().map(entry).collect::<Result<Vec<_>, Error>>()?.join(", ")).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The order `less` gives, with the number of comparisons asked of it.
    struct Counted<F> {
        less: F,
        asked: Cell<usize>,
    }

    impl<F> Counted<F> {
        fn new(less: F) -> Counted<F> {
            Counted { less, asked: Cell::new(0) }
        }
    }

    /// A key is `<=` itself where it is not negative.
    impl<F: Fn(i64, i64) -> bool> Ord<i64> for Counted<F> {
        fn lt(&self, _: &Cx, x: &i64, y: &i64) -> Result<i64, Error> {
            self.asked.set(self.asked.get() + 1);
            Ok((self.less)(*x, *y) as i64)
        }
        fn le(&self, _: &Cx, x: &i64, _: &i64) -> Result<i64, Error> {
            self.asked.set(self.asked.get() + 1);
            Ok((*x >= 0) as i64)
        }
    }

    /// A pseudo-random number below `n`.
    fn next(seed: &mut u64, n: u64) -> u64 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) % n
    }

    /// The depth of `t`, its sizes and balance checked.
    fn depth<K, V>(t: &Tree<K, V>) -> usize {
        let Some(n) = t else { return 0 };
        let (left, right) = (size(&n.children[0]), size(&n.children[1]));
        assert_eq!(n.size, left + right + 1);
        assert!(left + right < 2 || left <= HEAVY * right && right <= HEAVY * left, "{left} and {right} entries");
        1 + depth(&n.children[0]).max(depth(&n.children[1]))
    }

    fn all(d: &Dict<i64, u64>) -> Vec<(i64, u64)> {
        depth(&d.tree);
        d.iter().copied().collect()
    }

    #[test]
    fn many_operations_give_what_a_sorted_vector_gives() {
        let cx = Cx::new();
        let ord = Counted::new(|x: i64, y: i64| x >= 0 && y >= 0 && x / 2 < y / 2);
        let same = |x: i64, y: i64| x >= 0 && y >= 0 && x / 2 == y / 2;
        for (seed, range) in [(1, 8), (2, 60), (3, 3000), (4, 1 << 30)] {
            let mut seed = seed;
            let (mut d, mut model) = (Dict::default(), Vec::<(i64, u64)>::new());
            let mut kept = Vec::new();
            for step in 0..6000u64 {
                let key = next(&mut seed, range) as i64 - range as i64 / 20;
                let at = model.iter().position(|e| same(e.0, key));
                assert_eq!(get(&cx, &ord, &key, &d).unwrap(), at.map(|i| model[i].1));
                // More entries in the first half of every 2000 steps, fewer in the second.
                match next(&mut seed, 4) + (step / 1000 % 2) * 2 {
                    0..=2 => {
                        d = put(&cx, &ord, key, step, d).unwrap();
                        match at {
                            Some(i) => model[i].1 = step,
                            None if key < 0 => model.push((key, step)),
                            None => model.insert(model.iter().position(|e| e.0 < 0 || key / 2 < e.0 / 2).unwrap_or(model.len()), (key, step)),
                        }
                    }
                    _ => {
                        // A key it has, for most.
                        let key = model.get(next(&mut seed, range) as usize).map_or(key, |e| e.0);
                        d = remove(&cx, &ord, &key, d).unwrap();
                        model.retain(|e| !same(e.0, key));
                    }
                }
                if step % 50 == 0 {
                    assert_eq!(all(&d), model);
                    let made = of(&cx, &ord, model.iter().copied().collect()).unwrap();
                    assert_eq!((all(&made), made.ordered), (model.clone(), d.ordered));
                }
                if step % 500 == 0 {
                    kept.push((d.clone(), model.clone()));
                }
            }
            for (d, model) in kept {
                assert_eq!(all(&d), model);
            }
        }
    }

    #[test]
    fn of_gives_what_putting_one_after_another_gives() {
        let cx = Cx::new();
        let ord = Counted::new(|x: i64, y: i64| x >= 0 && y >= 0 && x / 3 < y / 3);
        for n in 0..200 {
            let mut seed = n;
            let l: List<(i64, u64)> = (0..n).map(|i| (next(&mut seed, 90) as i64 - 9, i)).collect();
            let one_by_one = l.iter().try_fold(Dict::default(), |d, (k, v)| put(&cx, &ord, *k, *v, d)).unwrap();
            assert_eq!(all(&of(&cx, &ord, l).unwrap()), all(&one_by_one));
        }
    }

    #[test]
    fn each_operation_asks_a_number_of_comparisons_that_grows_as_the_logarithm() {
        let cx = Cx::new();
        let ord = Counted::new(|x, y| x < y);
        for n in [10i64, 1000, 100_000] {
            for step in [1, n - 1, 2 * n / 5 - 1] {
                let mut d: Dict<i64, i64> = (0..n).try_fold(Dict::default(), |d, i| put(&cx, &ord, i * step % n * 2, i, d)).unwrap();
                let levels = depth(&d.tree);
                assert!(levels as f64 <= 2.41 * (n as f64 + 1.0).log2(), "{levels} levels of {n}");
                for key in [0, 1, n / 2, n, 2 * n - 2, 2 * n] {
                    let asked = |f: &dyn Fn()| {
                        ord.asked.set(0);
                        f();
                        assert!(ord.asked.get() <= levels + 2, "{} comparisons of {n}", ord.asked.get());
                    };
                    asked(&|| _ = get(&cx, &ord, &key, &d).unwrap());
                    asked(&|| _ = put(&cx, &ord, key, 0, d.clone()).unwrap());
                    asked(&|| _ = remove(&cx, &ord, &key, d.clone()).unwrap());
                }
                ord.asked.set(0);
                d = of(&cx, &ord, entries(&d)).unwrap();
                assert!(ord.asked.get() as f64 <= n as f64 * ((n as f64).log2() + 4.0));
                assert_eq!(depth(&d.tree), (n as f64 + 1.0).log2().ceil() as usize);
            }
        }
    }

    /// The nodes of `d`.
    fn nodes(d: &Dict<i64, i64>) -> std::collections::HashSet<*const Node<i64, i64>> {
        let mut i = Iter { nodes: Vec::new() };
        i.down(&d.tree);
        let mut out = std::collections::HashSet::new();
        while let Some(n) = i.nodes.last().copied() {
            out.insert(std::ptr::from_ref(n));
            i.next();
        }
        out
    }

    #[test]
    fn a_map_nothing_else_holds_is_changed_in_place_and_one_held_shares_its_nodes() {
        let cx = Cx::new();
        let ord = Counted::new(|x, y| x < y);
        let mut d = of(&cx, &ord, (0..1000).map(|i| (2 * i, i)).collect()).unwrap();
        let was = nodes(&d);
        d = put(&cx, &ord, 501, 0, d).unwrap();
        d = put(&cx, &ord, 500, 0, d).unwrap();
        assert!(was.is_subset(&nodes(&d)));
        d = remove(&cx, &ord, &501, d).unwrap();
        assert!(nodes(&d).difference(&was).count() <= 1);
        let same = remove(&cx, &ord, &501, d.clone()).unwrap();
        assert_eq!(nodes(&same), nodes(&d));
        for changed in [put(&cx, &ord, 7, 0, d.clone()), put(&cx, &ord, 8, 0, d.clone()), remove(&cx, &ord, &8, d.clone())] {
            let new = nodes(&changed.unwrap()).difference(&nodes(&d)).count();
            assert!((1..=2 * depth(&d.tree)).contains(&new), "{new} new nodes");
        }
    }

    #[test]
    fn an_order_that_is_none_keeps_the_tree_balanced() {
        let cx = Cx::new();
        let orders: [fn(i64, i64) -> bool; 4] = [|_, _| true, |_, _| false, |x, y| (x - y).rem_euclid(3) == 1, |x, y| (x * 7 + y * 13) % 5 < 2];
        for less in orders {
            let ord = Counted::new(less);
            let mut seed = 1;
            let mut d = Dict::default();
            for i in 0..5000 {
                let key = next(&mut seed, 500) as i64 - 20;
                let n = d.len();
                d = match next(&mut seed, 3) {
                    0 => remove(&cx, &ord, &key, d).unwrap(),
                    _ => put(&cx, &ord, key, i, d).unwrap(),
                };
                assert!(d.len().abs_diff(n) <= 1 && d.ordered <= d.len());
                if i % 100 == 0 {
                    assert_eq!(all(&d).len(), d.len());
                    assert!(all(&of(&cx, &ord, entries(&d)).unwrap()).len() <= d.len());
                }
            }
        }
    }
}
