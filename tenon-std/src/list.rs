//! The Rust of the module `list`: the language's lists (`List`) and their functions.

use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;
use tenon_lang::rt::{Conv, Deep, Each, Form, FormDeep, FormOut, FormOwned, FormPart, Given, Makes, MakesDeep, MakesOwned, Out, Owned, Part, Pass, Same, Whole};
use tenon_lang::{Arg, Carrier, Cond, Cx, Data, Error, Foreign, Last, Rep, RepRef, Shape, Step, Value};
use super::num::{Eq, Ord, Plus, Zero};

/// A list of the language, `[a]`: its elements in order. Compiled code holds a `List` of the
/// Rust type of its elements; a run in process holds a `List<Value>` in an object (`Values`), and
/// gives a host function the `List` of the Rust type it takes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct List<T>(pub Vec<T>);

impl<T> Default for List<T> {
    fn default() -> List<T> {
        List(Vec::new())
    }
}

impl<T> std::ops::Deref for List<T> {
    type Target = Vec<T>;
    #[inline]
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T> std::ops::DerefMut for List<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.0
    }
}

impl<T> From<Vec<T>> for List<T> {
    #[inline]
    fn from(v: Vec<T>) -> List<T> {
        List(v)
    }
}

impl<T> FromIterator<T> for List<T> {
    #[inline]
    fn from_iter<I: IntoIterator<Item = T>>(i: I) -> List<T> {
        List(i.into_iter().collect())
    }
}

impl<T> IntoIterator for List<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    #[inline]
    fn into_iter(self) -> std::vec::IntoIter<T> {
        self.0.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a List<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    #[inline]
    fn into_iter(self) -> std::slice::Iter<'a, T> {
        self.0.iter()
    }
}

impl<T> Extend<T> for List<T> {
    #[inline]
    fn extend<I: IntoIterator<Item = T>>(&mut self, i: I) {
        self.0.extend(i)
    }
}

impl List<Value> {
    /// The list `v` holds, where it is one.
    pub fn of_value(v: &Value) -> Option<&List<Value>> {
        match v {
            Value::Obj(o) => o.get::<Values>().map(|l| &l.0),
            _ => None,
        }
    }
}

/// The object a run in process holds a list in.
#[derive(Clone)]
pub(crate) struct Values(List<Value>);

impl Foreign for Values {
    const NAME: &'static str = "array";

    fn same(&self, o: &Values) -> bool {
        self.0.len() == o.0.len() && self.0.iter().zip(o.0.iter()).all(|(a, b)| a.same(b))
    }

    fn show(&self) -> String {
        format!("[{}]", self.0.iter().map(written).collect::<Vec<_>>().join(", "))
    }
}

/// `v` as the structural `show` writes it.
pub(super) fn written(v: &Value) -> String {
    match v {
        Value::Word(n) => (*n as i64).to_string(),
        Value::Float(x) => format!("{x:?}"),
        Value::Str(t) => t.to_string(),
        Value::Obj(o) => o.show(),
        Value::Tuple(vs) => format!("({})", vs.iter().map(written).collect::<Vec<_>>().join(", ")),
        Value::Sum(t, None) => t.to_string(),
        Value::Sum(t, Some(x)) => format!("({t} {})", written(x)),
        Value::Tag(t, vs) => format!("({t} ({}))", vs.iter().map(written).collect::<Vec<_>>().join(", ")),
        Value::Fn(_) | Value::Nothing => String::new(),
    }
}

/// `a` as a `B` where `A` is `B`, so a list of values passes without a walk over its elements.
#[inline(always)]
pub(super) fn same_type<A: 'static, B: 'static>(a: A) -> Result<B, A> {
    let mut a = Some(a);
    if let Some(b) = (&mut a as &mut dyn Any).downcast_mut::<Option<B>>() {
        return Ok(b.take().expect("a value just put in"));
    }
    Err(a.expect("a value just put in"))
}

fn shape_of(elem: Shape) -> Shape {
    Shape::Obj(std::any::TypeId::of::<Values>(), Values::NAME, vec![elem])
}

impl RepRef for List<Value> {
    fn shape() -> Shape {
        shape_of(Shape::Any)
    }
    #[inline]
    fn from_ref(v: &Value) -> &List<Value> {
        &<Values as RepRef>::from_ref(v).0
    }
}

impl<T: Data + 'static> Rep for List<T> {
    const CARRIER: Carrier = Carrier::Obj;
    fn shape() -> Shape {
        shape_of(T::shape())
    }
    #[inline]
    fn from_value(v: &Value) -> List<T> {
        List::<Value>::from_ref(v).iter().map(|x| T::read(x.clone())).collect()
    }
    #[inline]
    fn from_owned(v: Value) -> List<T> {
        match same_type(<Values as Rep>::from_owned(v).0) {
            Ok(l) => l,
            Err(l) => l.into_iter().map(T::read).collect(),
        }
    }
    #[inline]
    fn into_value(self) -> Value {
        let l = same_type(self).unwrap_or_else(|l: List<T>| l.into_iter().map(Data::make).collect());
        Values(l).into_value()
    }
}

impl<T: Data + 'static> Arg for List<T> {
    type Of<'a> = List<T>;
    const TAKES: bool = true;
    fn shape() -> Shape {
        <List<T> as Rep>::shape()
    }
    #[inline]
    fn arg(v: &Value) -> List<T> {
        Rep::from_value(v)
    }
    #[inline]
    fn last<'x, 's: 'x>(l: Last<'s>, _: &'x mut Option<Value>) -> List<T> {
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

impl<T: Conv> Conv for List<T> {
    fn value(&self) -> Value {
        Values(self.iter().map(Conv::value).collect()).into_value()
    }
    fn of(v: &Value) -> List<T> {
        List::<Value>::from_ref(v).iter().map(T::of).collect()
    }
    fn of_taken(v: &Value, only: bool) -> List<T> {
        let only = only && matches!(v, Value::Obj(o) if o.only());
        List::<Value>::from_ref(v).iter().map(|x| T::of_taken(x, only)).collect()
    }
}

impl<T: Same> Same for List<T> {
    fn same(&self, o: &List<T>) -> bool {
        self.len() == o.len() && self.iter().zip(o.iter()).all(|(a, b)| a.same(b))
    }
}

impl<'a, T> Pass<'a, List<T>> for &'a [T] {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a List<T>, _: &'a mut ()) -> &'a [T] {
        x
    }
}

impl<'a, T> Pass<'a, List<T>> for &'a Vec<T> {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a List<T>, _: &'a mut ()) -> &'a Vec<T> {
        x
    }
}

impl<'a, T: Clone> Pass<'a, List<T>> for Vec<T> {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a List<T>, _: &'a mut ()) -> Vec<T> {
        x.0.clone()
    }
}

impl<'a, T> Whole<'a, List<T>> for &'a [T] {
    #[inline(always)]
    fn whole(x: &'a List<T>) -> &'a [T] {
        x
    }
}

impl<'a, T> Whole<'a, List<T>> for &'a Vec<T> {
    #[inline(always)]
    fn whole(x: &'a List<T>) -> &'a Vec<T> {
        x
    }
}

impl<'a, T: Clone> Whole<'a, List<T>> for Vec<T> {
    #[inline(always)]
    fn whole(x: &'a List<T>) -> Vec<T> {
        x.0.clone()
    }
}

impl<C, X: Owned<C>> Owned<List<C>> for Vec<X> {
    #[inline(always)]
    fn owned(x: List<C>, name: &str) -> Result<Vec<X>, Error> {
        x.0.into_iter().map(|c| X::owned(c, name)).collect()
    }
}

impl<'a, T: std::fmt::Debug> Pass<'a, List<T>> for &'a dyn std::fmt::Debug {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a List<T>, _: &'a mut ()) -> &'a dyn std::fmt::Debug {
        &x.0
    }
}

macro_rules! pass {
    ($($from:ty => $to:ty, |$x:ident| $e:expr;)*) => {$(
        impl<'a> Pass<'a, $from> for $to {
            type Store = ();
            #[inline(always)]
            fn pass($x: &'a $from, _: &'a mut ()) -> $to {
                $e
            }
        }
    )*};
}

pass! {
    List<Arc<str>> => Vec<&'a str>, |x| x.iter().map(|t| &**t).collect();
    List<Arc<str>> => Vec<String>, |x| x.iter().map(|t| t.to_string()).collect();
    List<Arc<str>> => Vec<std::path::PathBuf>, |x| x.iter().map(|t| std::path::PathBuf::from(&**t)).collect();
}

impl<'a> Pass<'a, List<Arc<str>>> for &'a [String] {
    type Store = Vec<String>;
    #[inline(always)]
    fn pass(x: &'a List<Arc<str>>, s: &'a mut Vec<String>) -> &'a [String] {
        *s = x.iter().map(|t| t.to_string()).collect();
        s
    }
}

impl<'a> Pass<'a, List<Arc<str>>> for &'a [&'a str] {
    type Store = Vec<&'a str>;
    #[inline(always)]
    fn pass(x: &'a List<Arc<str>>, s: &'a mut Vec<&'a str>) -> &'a [&'a str] {
        *s = x.iter().map(|t| &**t).collect();
        s
    }
}

impl<'a, T> Given<'a, List<Rc<T>>> for Vec<&'a T> {
    type Store = List<Rc<T>>;
    #[inline(always)]
    fn given(x: List<Rc<T>>, s: &'a mut List<Rc<T>>, _: &str) -> Result<Vec<&'a T>, Error> {
        *s = x;
        Ok(s.iter().map(|r| &**r).collect())
    }
}

impl<'a, T> Given<'a, List<Rc<T>>> for Vec<T> {
    type Store = ();
    #[inline(always)]
    fn given(x: List<Rc<T>>, _: &'a mut (), name: &str) -> Result<Vec<T>, Error> {
        x.into_iter().map(|r| T::given(r, &mut (), name)).collect()
    }
}

impl<'a, T> Given<'a, List<Rc<T>>> for &'a [T] {
    type Store = Vec<T>;
    #[inline(always)]
    fn given(x: List<Rc<T>>, s: &'a mut Vec<T>, name: &str) -> Result<&'a [T], Error> {
        *s = x.into_iter().map(|r| T::given(r, &mut (), name)).collect::<Result<_, _>>()?;
        Ok(s)
    }
}

impl<'a, X, A: Part<'a, X>> Part<'a, List<X>> for Vec<A> {
    #[inline(always)]
    fn part(x: &'a List<X>) -> Vec<A> {
        x.iter().map(A::part).collect()
    }
}

impl<'a, X, A: Part<'a, X>> Part<'a, List<X>> for List<A> {
    #[inline(always)]
    fn part(x: &'a List<X>) -> List<A> {
        x.iter().map(A::part).collect()
    }
}

impl<'a, X> Part<'a, List<X>> for &'a List<X> {
    #[inline(always)]
    fn part(x: &'a List<X>) -> &'a List<X> {
        x
    }
}

impl<'a, X, A: Part<'a, X>> Deep<'a, List<X>> for &'a [A] {
    type Store = Vec<A>;
    #[inline(always)]
    fn deep(x: &'a List<X>, s: &'a mut Vec<A>) -> &'a [A] {
        *s = x.iter().map(A::part).collect();
        s
    }
}

impl<F: Form> Form for List<F> {
    type Held = List<F::Held>;
}

impl<'a, F: Form, A: FormPart<'a, F>> FormPart<'a, List<F>> for Vec<A>
where
    F::Held: 'a,
{
    #[inline(always)]
    fn part_of(x: &'a List<F::Held>) -> Vec<A> {
        x.iter().map(A::part_of).collect()
    }
}

impl<'a, F: Form, A: FormPart<'a, F>> FormPart<'a, List<F>> for List<A>
where
    F::Held: 'a,
{
    #[inline(always)]
    fn part_of(x: &'a List<F::Held>) -> List<A> {
        x.iter().map(A::part_of).collect()
    }
}

impl<'a, F: Form> FormPart<'a, List<F>> for &'a List<F::Held> {
    #[inline(always)]
    fn part_of(x: &'a List<F::Held>) -> &'a List<F::Held> {
        x
    }
}

impl<'a, F: Form, A: FormPart<'a, F>> FormDeep<'a, List<F>> for &'a [A]
where
    F::Held: 'a,
{
    type Store = Vec<A>;
    #[inline(always)]
    fn deep_of(x: &'a List<F::Held>, s: &'a mut Vec<A>) -> &'a [A] {
        *s = x.iter().map(A::part_of).collect();
        s
    }
}

impl<'a, A, F: Makes<'a, A>> Makes<'a, Vec<A>> for List<F>
where
    F::Held: 'a,
{
    #[inline(always)]
    fn make(x: &'a List<F::Held>) -> Vec<A> {
        x.iter().map(F::make).collect()
    }
}

impl<'a, A, F: Makes<'a, A>> Makes<'a, List<A>> for List<F>
where
    F::Held: 'a,
{
    #[inline(always)]
    fn make(x: &'a List<F::Held>) -> List<A> {
        x.iter().map(F::make).collect()
    }
}

impl<'a, A, F: Makes<'a, A>> MakesDeep<'a, &'a [A]> for List<F>
where
    F::Held: 'a,
{
    type Store = Vec<A>;
    #[inline(always)]
    fn make_deep(x: &'a List<F::Held>, s: &'a mut Vec<A>) -> &'a [A] {
        *s = x.iter().map(F::make).collect();
        s
    }
}

impl<A, F: MakesOwned<A>> MakesOwned<Vec<A>> for List<F> {
    #[inline(always)]
    fn make_owned(x: List<F::Held>, name: &str) -> Result<Vec<A>, Error> {
        x.0.into_iter().map(|x| F::make_owned(x, name)).collect()
    }
}

impl<F: Form, A: FormOwned<F>> FormOwned<List<F>> for Vec<A> {
    #[inline(always)]
    fn owned_of(x: List<F::Held>, name: &str) -> Result<Vec<A>, Error> {
        x.0.into_iter().map(|x| A::owned_of(x, name)).collect()
    }
}

impl<I: IntoIterator, M, F: FormOut<I::Item, M>> FormOut<I, M> for List<F> {
    #[inline(always)]
    fn out_of(a: I) -> List<F::Held> {
        a.into_iter().map(F::out_of).collect()
    }
}

impl<T, B> Each<0, B> for List<T> {
    type Part = T;
    type Of = List<B>;
    #[inline(always)]
    fn each(self, f: impl FnMut(T) -> B) -> List<B> {
        self.into_iter().map(f).collect()
    }
}

impl<'a, T, B> Each<0, B> for &'a List<T> {
    type Part = &'a T;
    type Of = List<B>;
    #[inline(always)]
    fn each(self, f: impl FnMut(&'a T) -> B) -> List<B> {
        self.iter().map(f).collect()
    }
}

impl<I, X> Out<I> for List<X>
where
    I: IntoIterator,
    X: Out<I::Item>,
{
    #[inline(always)]
    fn out(a: I) -> List<X> {
        a.into_iter().map(X::out).collect()
    }
}

#[inline]
pub fn filter<A, C: Cond<A>>(cx: &Cx, c: &C, mut l: List<A>) -> Result<List<A>, Error> {
    let mut failed = None;
    l.retain(|x| failed.is_none() && c.holds(cx, x).unwrap_or_else(|e| {
        failed = Some(e);
        false
    }));
    failed.map_or(Ok(l), Err)
}

#[inline]
pub fn any<A, C: Cond<A>>(cx: &Cx, c: &C, l: &List<A>) -> Result<i64, Error> {
    for x in l {
        if c.holds(cx, x)? {
            return Ok(1);
        }
    }
    Ok(0)
}

#[inline]
pub fn all<A, C: Cond<A>>(cx: &Cx, c: &C, l: &List<A>) -> Result<i64, Error> {
    if l.is_empty() {
        return Ok(0);
    }
    for x in l {
        if !c.holds(cx, x)? {
            return Ok(0);
        }
    }
    Ok(1)
}

pub fn empty<T>() -> List<T> {
    List::default()
}

pub fn length<T>(l: &List<T>) -> i64 {
    l.0.len() as i64
}

/// None for a negative `i`.
pub fn index<T: Clone>(i: i64, l: &List<T>) -> Option<T> {
    usize::try_from(i).ok().and_then(|i| l.get(i).cloned())
}

#[inline]
pub fn distinct<A, E: Eq<A>>(cx: &Cx, eq: &E, l: List<A>) -> Result<List<A>, Error> {
    let mut out: List<A> = List::default();
    for c in l {
        let mut seen = false;
        for o in &out {
            if eq.eq(cx, o, &c)? != 0 {
                seen = true;
                break;
            }
        }
        if !seen {
            out.push(c);
        }
    }
    Ok(out)
}

#[inline]
pub fn map<A, B, S: Step<A, B>>(cx: &Cx, f: &S, l: List<A>) -> Result<List<B>, Error> {
    l.into_iter().map(|x| f.call(cx, x)).collect()
}

#[inline]
pub fn flat_map<A, B, S: Step<A, List<B>>>(cx: &Cx, f: &S, l: List<A>) -> Result<List<B>, Error> {
    let mut out = List::default();
    for x in l {
        out.extend(f.call(cx, x)?);
    }
    Ok(out)
}

#[inline]
pub fn filter_map<A, B, S: Step<A, Option<B>>>(cx: &Cx, f: &S, l: List<A>) -> Result<List<B>, Error> {
    let mut out = List::default();
    for x in l {
        out.extend(f.call(cx, x)?);
    }
    Ok(out)
}

pub fn one<T>(x: T) -> List<T> {
    List(vec![x])
}

pub fn push<T>(x: T, mut l: List<T>) -> List<T> {
    l.push(x);
    l
}

pub fn concat<T>(mut x: List<T>, y: List<T>) -> List<T> {
    x.extend(y);
    x
}

/// Ends the process as an allocation the system refuses does, where `n` values of `T` are more
/// than memory holds or than a size can count.
pub(crate) fn out_of_memory<T>(n: usize) -> ! {
    let align = std::mem::align_of::<T>();
    let bytes = n.saturating_mul(std::mem::size_of::<T>()).min(isize::MAX as usize + 1 - align);
    std::alloc::handle_alloc_error(std::alloc::Layout::from_size_align(bytes, align).expect("a size within isize::MAX"))
}

#[inline]
pub fn fold<A, B, S: Step<(B, A), B>>(cx: &Cx, f: &S, init: B, l: List<A>) -> Result<B, Error> {
    let mut acc = init;
    for x in l {
        acc = f.call(cx, (acc, x))?;
    }
    Ok(acc)
}

pub fn reverse<T>(mut l: List<T>) -> List<T> {
    l.reverse();
    l
}

/// At most `n` of the elements, the first; none for a negative `n`.
pub fn take<T>(n: i64, mut l: List<T>) -> List<T> {
    l.truncate(usize::try_from(n.max(0)).unwrap_or(usize::MAX));
    l
}

/// The elements after the first `n`; all of them for a negative `n`.
pub fn drop<T>(n: i64, mut l: List<T>) -> List<T> {
    let n = usize::try_from(n.max(0)).unwrap_or(usize::MAX).min(l.len());
    l.drain(..n);
    l
}

/// The elements from `from` up to `to`, `to` left out, by the positions of `text::slice`.
pub fn slice<T>(from: i64, to: i64, l: List<T>) -> List<T> {
    let length = length(&l);
    let (from, to) = (super::text::position(from, length), super::text::position(to, length));
    drop(from, take(to, l))
}

pub fn enumerate<T>(l: List<T>) -> List<(i64, T)> {
    (0..).zip(l).collect()
}

/// The numbers from `from` up to `to`, `to` left out.
pub fn range(from: i64, to: i64) -> List<i64> {
    if from >= to {
        return List::default();
    }
    let n = usize::try_from(to.abs_diff(from)).unwrap_or(usize::MAX);
    let mut v = Vec::new();
    if v.try_reserve_exact(n).is_err() {
        out_of_memory::<i64>(n);
    }
    v.extend(from..to);
    List(v)
}

/// Pairs of the elements at the same position, as many as the shorter list has.
pub fn zip<A, B>(x: List<A>, y: List<B>) -> List<(A, B)> {
    x.into_iter().zip(y).collect()
}

#[inline]
pub fn find<A: Clone, C: Cond<A>>(cx: &Cx, c: &C, l: &List<A>) -> Result<Option<A>, Error> {
    for x in l {
        if c.holds(cx, x)? {
            return Ok(Some(x.clone()));
        }
    }
    Ok(None)
}

pub fn last<T: Clone>(l: &List<T>) -> Option<T> {
    l.last().cloned()
}

#[inline]
pub fn contains<A, E: Eq<A>>(cx: &Cx, eq: &E, x: &A, l: &List<A>) -> Result<i64, Error> {
    for y in l {
        if eq.eq(cx, y, x)? != 0 {
            return Ok(1);
        }
    }
    Ok(0)
}

#[inline]
pub fn starts_with<A, E: Eq<A>>(cx: &Cx, eq: &E, part: &List<A>, l: &List<A>) -> Result<i64, Error> {
    match l.get(..part.len()) {
        Some(head) => all_equal(cx, eq, part, head),
        None => Ok(0),
    }
}

#[inline]
pub fn ends_with<A, E: Eq<A>>(cx: &Cx, eq: &E, part: &List<A>, l: &List<A>) -> Result<i64, Error> {
    match l.len().checked_sub(part.len()) {
        Some(from) => all_equal(cx, eq, part, &l[from..]),
        None => Ok(0),
    }
}

/// 1 where each of `x` equals the one of `y` at its position; as long as each other.
fn all_equal<A, E: Eq<A>>(cx: &Cx, eq: &E, x: &[A], y: &[A]) -> Result<i64, Error> {
    for (a, b) in x.iter().zip(y) {
        if eq.eq(cx, a, b)? == 0 {
            return Ok(0);
        }
    }
    Ok(1)
}

#[inline]
pub fn count<A, C: Cond<A>>(cx: &Cx, c: &C, l: &List<A>) -> Result<i64, Error> {
    let mut n = 0;
    for x in l {
        n += c.holds(cx, x)? as i64;
    }
    Ok(n)
}

/// The zero of the type, then each element added after what is summed so far.
#[inline]
pub fn sum<A, P: Plus<A>, Z: Zero<A>>(cx: &Cx, plus: &P, zero: &Z, l: &List<A>) -> Result<A, Error> {
    let mut acc = zero.zero(cx)?;
    for x in l {
        acc = plus.add(cx, &acc, x)?;
    }
    Ok(acc)
}

/// The first element that no later one comes before.
#[inline]
pub fn min<A: Clone, O: Ord<A>>(cx: &Cx, ord: &O, l: &List<A>) -> Result<Option<A>, Error> {
    let Some((first, rest)) = l.split_first() else { return Ok(None) };
    let mut m = first;
    for x in rest {
        if ord.lt(cx, x, m)? != 0 {
            m = x;
        }
    }
    Ok(Some(m.clone()))
}

/// The first element that comes before no later one.
#[inline]
pub fn max<A: Clone, O: Ord<A>>(cx: &Cx, ord: &O, l: &List<A>) -> Result<Option<A>, Error> {
    let Some((first, rest)) = l.split_first() else { return Ok(None) };
    let mut m = first;
    for x in rest {
        if ord.lt(cx, m, x)? != 0 {
            m = x;
        }
    }
    Ok(Some(m.clone()))
}

#[inline]
pub fn sort<A, O: Ord<A>>(cx: &Cx, ord: &O, l: List<A>) -> Result<List<A>, Error> {
    let (mut out, unordered) = sorted(cx, ord, l.0, |x| x)?;
    out.extend(unordered);
    Ok(List(out))
}

#[inline]
pub fn sort_by<A: Clone, B, O: Ord<B>, S: Step<A, B>>(cx: &Cx, ord: &O, key: &S, l: List<A>) -> Result<List<A>, Error> {
    let (ordered, unordered) = sorted(cx, ord, keyed(cx, key, l)?, |(k, _)| k)?;
    Ok(ordered.into_iter().chain(unordered).map(|(_, x)| x).collect())
}

/// An element joins the last group where neither its key nor the group's, that of its first
/// element, comes before the other; one with an unordered key is a group of its own.
#[inline]
pub fn group_by<A: Clone, B, O: Ord<B>, S: Step<A, B>>(cx: &Cx, ord: &O, key: &S, l: List<A>) -> Result<List<(B, List<A>)>, Error> {
    let (ordered, unordered) = sorted(cx, ord, keyed(cx, key, l)?, |(k, _)| k)?;
    let mut out: List<(B, List<A>)> = List::default();
    for (k, x) in ordered {
        match out.last_mut() {
            Some((g, xs)) if ord.lt(cx, g, &k)? == 0 && ord.lt(cx, &k, g)? == 0 => xs.push(x),
            _ => out.push((k, List(vec![x]))),
        }
    }
    out.extend(unordered.into_iter().map(|(k, x)| (k, List(vec![x]))));
    Ok(out)
}

/// The elements with the key of each.
#[inline]
fn keyed<A: Clone, B, S: Step<A, B>>(cx: &Cx, key: &S, l: List<A>) -> Result<Vec<(B, A)>, Error> {
    l.into_iter().map(|x| Ok((key.call(cx, x.clone())?, x))).collect()
}

/// The elements of `v` sorted by the key `key` gives of each, and apart from them, in the order
/// of `v`, those whose key is not `<=` itself, as NaN is not.
#[inline]
pub(super) fn sorted<A, B, O: Ord<B>>(cx: &Cx, ord: &O, v: Vec<A>, key: impl Fn(&A) -> &B) -> Result<(Vec<A>, Vec<A>), Error> {
    let (mut ordered, mut unordered) = (Vec::with_capacity(v.len()), Vec::new());
    for x in v {
        match ord.le(cx, key(&x), key(&x))? {
            0 => unordered.push(x),
            _ => ordered.push(x),
        }
    }
    Ok((merge_sort(ordered, &mut |x, y| Ok(ord.lt(cx, key(x), key(y))? != 0))?, unordered))
}

/// Stable: an element of the right half goes before one of the left only where `before` holds
/// for it and that one, so any answers of `before`, consistent or not, give an order of `v`.
fn merge_sort<A>(mut v: Vec<A>, before: &mut impl FnMut(&A, &A) -> Result<bool, Error>) -> Result<Vec<A>, Error> {
    if v.len() < 2 {
        return Ok(v);
    }
    let right = v.split_off(v.len() / 2);
    let left = merge_sort(v, before)?;
    let right = merge_sort(right, before)?;
    let mut out = Vec::with_capacity(left.len() + right.len());
    let mut left = left.into_iter().peekable();
    let mut right = right.into_iter().peekable();
    while let (Some(x), Some(y)) = (left.peek(), right.peek()) {
        let next = match before(y, x)? {
            true => right.next(),
            false => left.next(),
        };
        out.extend(next);
    }
    out.extend(left);
    out.extend(right);
    Ok(out)
}
