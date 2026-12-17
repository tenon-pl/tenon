//! The Rust of the module `list`: the language's lists (`List`) and their functions.

use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;
use tenon_lang::rt::{Conv, Deep, Each, Given, Out, Owned, Part, Pass, Same, Word};
use tenon_lang::{Arg, Carrier, Cond, Cx, Data, Error, Foreign, Last, Rep, RepRef, Shape, Step, Value};
use super::num::Eq;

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
fn written(v: &Value) -> String {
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
fn same_type<A: 'static, B: 'static>(a: A) -> Result<B, A> {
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

macro_rules! words {
    ($($t:ty),*) => {$(
        pass! {
            List<i64> => Vec<$t>, |x| x.iter().map(|n| <$t as Word>::from_word(n.word())).collect();
        }
        impl<'a> Pass<'a, List<i64>> for &'a [$t] {
            type Store = Vec<$t>;
            #[inline(always)]
            fn pass(x: &'a List<i64>, s: &'a mut Vec<$t>) -> &'a [$t] {
                *s = x.iter().map(|n| <$t as Word>::from_word(n.word())).collect();
                s
            }
        }
    )*};
}

words!(u64, usize, isize, u32, bool);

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

impl<'a, X, A: Part<'a, X>> Deep<'a, List<X>> for &'a [A] {
    type Store = Vec<A>;
    #[inline(always)]
    fn deep(x: &'a List<X>, s: &'a mut Vec<A>) -> &'a [A] {
        *s = x.iter().map(A::part).collect();
        s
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
pub fn any<A, C: Cond<A>>(cx: &Cx, c: &C, l: &List<A>) -> Result<bool, Error> {
    for x in l {
        if c.holds(cx, x)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[inline]
pub fn all<A, C: Cond<A>>(cx: &Cx, c: &C, l: &List<A>) -> Result<bool, Error> {
    if l.is_empty() {
        return Ok(false);
    }
    for x in l {
        if !c.holds(cx, x)? {
            return Ok(false);
        }
    }
    Ok(true)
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
