//! The module `util` of the crate of random libraries (`library_runs.py`): a number read of a value of any
//! type (`Dig`) and a value of any type made of a number (`Make`), so a function of any signature shows
//! what it is given.
#![allow(warnings)]

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tenon_std::List;

pub trait Dig {
    fn dig(&self) -> i64;
}

pub trait Make: Sized {
    fn make(h: i64) -> Self;
}

pub fn mix(ds: &[i64]) -> i64 {
    ds.iter().fold(7, |a, d| (a * 31 + d).rem_euclid(9973))
}

macro_rules! ints {
    ($($t:ty),*) => {$(
        impl Dig for $t { fn dig(&self) -> i64 { (*self as i64) % 9973 } }
        impl Make for $t { fn make(h: i64) -> $t { h.rem_euclid(100) as $t } }
    )*};
}
ints!(i64, u8, u16, u32, u64, i8, i16, i32);

macro_rules! floats {
    ($($t:ty),*) => {$(
        impl Dig for $t { fn dig(&self) -> i64 { if self.is_nan() { -1 } else { (*self * 8.0) as i64 % 9973 } } }
        impl Make for $t { fn make(h: i64) -> $t { if h == 11 { <$t>::NAN } else { h.rem_euclid(100) as $t / 4.0 } } }
    )*};
}
floats!(f64, f32);

impl Dig for str {
    fn dig(&self) -> i64 {
        mix(&self.bytes().map(|b| b as i64).collect::<Vec<_>>())
    }
}

impl Dig for Path {
    fn dig(&self) -> i64 {
        self.to_string_lossy().dig()
    }
}

impl Dig for PathBuf {
    fn dig(&self) -> i64 {
        self.as_path().dig()
    }
}

impl Dig for String {
    fn dig(&self) -> i64 {
        self.as_str().dig()
    }
}

impl Dig for Cow<'_, str> {
    fn dig(&self) -> i64 {
        (**self).dig()
    }
}

macro_rules! texts {
    ($($t:ty),*) => {$(
        impl Make for $t {
            fn make(h: i64) -> $t {
                let s: &'static str = Make::make(h);
                s.into()
            }
        }
    )*};
}
texts!(String, Box<str>, Cow<'static, str>, PathBuf, Arc<str>);

impl Make for &'static str {
    fn make(h: i64) -> &'static str {
        ["a", "", "one two", "\u{e9}t\u{e9}", "a/b.c", "\"q\"", "z\\"][h.rem_euclid(7) as usize]
    }
}

impl Make for Duration {
    fn make(h: i64) -> Duration {
        Duration::from_secs(h.rem_euclid(100) as u64)
    }
}

impl Dig for Duration {
    fn dig(&self) -> i64 {
        self.as_secs() as i64
    }
}

macro_rules! through {
    ($($t:ty),*) => {$( impl<T: Dig + ?Sized> Dig for $t { fn dig(&self) -> i64 { (**self).dig() } } )*};
}
through!(&T, &mut T, Box<T>, Arc<T>, std::rc::Rc<T>);

impl<T: Dig> Dig for [T] {
    fn dig(&self) -> i64 {
        mix(&self.iter().map(T::dig).collect::<Vec<_>>())
    }
}

impl<T: Dig> Dig for Vec<T> {
    fn dig(&self) -> i64 {
        self.as_slice().dig()
    }
}

impl<T: Dig> Dig for List<T> {
    fn dig(&self) -> i64 {
        (**self).dig()
    }
}

impl<T: Dig> Dig for Option<T> {
    fn dig(&self) -> i64 {
        self.as_ref().map_or(-7, |x| x.dig() + 1)
    }
}

impl<T: Dig, E: Dig> Dig for Result<T, E> {
    fn dig(&self) -> i64 {
        self.as_ref().map_or_else(|e| -e.dig() - 3, |x| x.dig() + 2)
    }
}

/// An error that only `Display` writes.
pub struct Refused(i64);

impl Make for Refused {
    fn make(h: i64) -> Refused {
        Refused(h.rem_euclid(100))
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "refused: {}", self.0)
    }
}

impl<K: Dig, V: Dig> Dig for tenon_std::Dict<K, V> {
    fn dig(&self) -> i64 {
        mix(&self.iter().map(|(k, v)| k.dig() * 7 + v.dig()).collect::<Vec<_>>())
    }
}

macro_rules! lists {
    ($($t:ident)*) => {$( impl<T: Make> Make for $t<T> { fn make(h: i64) -> $t<T> { (0..h.rem_euclid(3)).map(|k| T::make(h + k)).collect() } } )*};
}
lists!(Vec VecDeque List);

impl<T: Make + Ord> Make for BTreeSet<T> {
    fn make(h: i64) -> BTreeSet<T> {
        (0..h.rem_euclid(4)).map(|k| T::make(h + k)).collect()
    }
}

impl<K: Make + Ord, V: Make> Make for BTreeMap<K, V> {
    fn make(h: i64) -> BTreeMap<K, V> {
        (0..h.rem_euclid(4)).map(|k| (K::make(h + k), V::make(h + 2 * k))).collect()
    }
}

impl<T: Make> Make for [T; 2] {
    fn make(h: i64) -> [T; 2] {
        [T::make(h), T::make(h + 1)]
    }
}

impl<T: Make> Make for Option<T> {
    fn make(h: i64) -> Option<T> {
        (h.rem_euclid(3) != 0).then(|| T::make(h + 1))
    }
}

impl<T: Make, E: Make> Make for Result<T, E> {
    fn make(h: i64) -> Result<T, E> {
        if h.rem_euclid(4) != 0 { Ok(T::make(h + 1)) } else { Err(E::make(h + 2)) }
    }
}

macro_rules! tuples {
    ($(($($t:ident $k:tt),*))*) => {$(
        impl<$($t: Dig),*> Dig for ($($t,)*) { fn dig(&self) -> i64 { mix(&[$(self.$k.dig()),*]) } }
        impl<$($t: Make),*> Make for ($($t,)*) { fn make(h: i64) -> Self { ($($t::make(h + $k),)*) } }
    )*};
}
tuples! {
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12)
}

/// A trait whose objects are a library type.
pub trait Figure: std::fmt::Debug {
    fn size(&self) -> i64;
}

#[derive(Debug)]
pub struct Square(i64);

impl Figure for Square {
    fn size(&self) -> i64 {
        self.0
    }
}

impl Dig for dyn Figure {
    fn dig(&self) -> i64 {
        self.size()
    }
}

impl Make for Box<dyn Figure> {
    fn make(h: i64) -> Box<dyn Figure> {
        Box::new(Square(h.rem_euclid(100)))
    }
}

macro_rules! generic {
    ($($name:ident<$($t:ident $(: $bound:path)?),*>($($x:ident: $ty:ty),*) $(-> $gives:ty)? $body:block)*) => {
        $(pub fn $name<$($t $(: $bound)?),*>($($x: $ty),*) $(-> $gives)? $body)*
        /// The same, each taking the context of the run.
        pub mod cx {
            use super::*;
            $(pub fn $name<$($t $(: $bound)?),*>(_: &tenon_lang::Cx, $($x: $ty),*) $(-> $gives)? $body)*
        }
    };
}

generic! {
    count<T>(xs: &[T]) -> i64 { xs.len() as i64 }
    counted<T>(xs: Vec<T>) -> i64 { xs.len() as i64 }
    twice<T: Clone>(x: &T) -> Vec<T> { vec![x.clone(), x.clone()] }
    last<T: Clone>(xs: &[T]) -> Option<T> { xs.last().cloned() }
    turned<T>(xs: Vec<T>) -> Vec<T> { xs.into_iter().rev().collect() }
    flat<T: Clone>(xs: &[Vec<T>]) -> List<T> { xs.concat().into() }
    first<T>(xs: Vec<Vec<T>>) -> Option<T> { xs.into_iter().flatten().next() }
    either<T>(x: Option<T>, y: T) -> T { x.unwrap_or(y) }
    given<T>(x: Option<&T>) -> i64 { x.is_some() as i64 }
    present<T: Clone>(xs: &[Option<T>]) -> List<T> { xs.iter().flatten().cloned().collect() }
    named<T>(xs: Vec<(T, String)>) -> i64 { xs.len() as i64 }
    why<T>(x: Option<T>) -> Result<T, Refused> { x.ok_or(Refused(3)) }
    is_ok<T>(x: Result<&T, &str>) -> i64 { x.is_ok() as i64 }
    oks<T>(xs: &[Result<T, String>]) -> i64 { xs.iter().filter(|x| x.is_ok()).count() as i64 }
    other<T>(x: Result<T, i64>) -> Result<i64, T> { match x { Ok(x) => Err(x), Err(e) => Ok(e) } }
    put<T>(x: T, y: &mut Result<T, i64>) { if y.is_ok() { *y = Ok(x) } }
    beside<T: Clone>(x: (&[T], i64)) -> (List<T>, i64) { (x.0.to_vec().into(), x.1) }
    stored<T: Clone>(xs: &tenon_std::Dict<i64, T>) -> List<T> { xs.iter().map(|x| x.1.clone()).collect() }
    kept<T>(xs: tenon_std::Dict<Arc<str>, Vec<T>>) -> i64 { xs.len() as i64 }
    added<T>(x: T, xs: &mut Vec<T>) { xs.push(x) }
    swapped<T>(x: &mut Option<T>, y: &mut Option<T>) { std::mem::swap(x, y) }
}

pub fn mapped<T>(f: impl FnMut(&T) -> i64, xs: &[T]) -> List<i64> {
    xs.iter().map(f).collect()
}

pub fn summed<T: Clone, S: tenon_lang::Step<T, i64>>(cx: &tenon_lang::Cx, f: &S, xs: &[Vec<T>]) -> Result<i64, tenon_lang::Error> {
    xs.concat().into_iter().map(|x| f.call(cx, x)).sum()
}
