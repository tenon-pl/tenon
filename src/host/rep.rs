//! How the core holds values and how Rust code reads and makes them: the carriers, `Rep` for
//! the Rust types of a carrier, the adapters that make a typed host function a built-in
//! (`NativeFn::of`), reading each argument as the type of its parameter, and the dictionaries a
//! run in process gives such a function (`RunDict`, `RunApply`).

use super::builtins::{NativeFn, Typed, Words};
use crate::interp::exec::Opd;
use super::call::Call;
use crate::error::Error;
use crate::interp::eval::{Cx, Last, Value};
use super::step::{RunCond, RunStep, Tail, TailParam};
use crate::types::traits::Dict;
use super::value::{Foreign, Obj};
use std::rc::Rc;
use std::sync::Arc;

/// How the core holds a value: a machine word (`Value::Word`), an IEEE 754 double
/// (`Value::Float`), a text (`Value::Str`) or an opaque object of a library (`Value::Obj`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carrier {
    Word,
    Float,
    Str,
    Obj,
}

impl Carrier {
    const NAMES: [(Carrier, &'static str); 4] = [(Carrier::Word, "word"), (Carrier::Float, "float"), (Carrier::Str, "str"), (Carrier::Obj, "obj")];

    pub fn name(self) -> &'static str {
        Carrier::NAMES.iter().find(|(c, _)| *c == self).unwrap().1
    }

    pub fn named(n: &str) -> Option<Carrier> {
        Carrier::NAMES.iter().find(|(_, m)| *m == n).map(|(c, _)| *c)
    }
}

/// The values a Rust type stands for, which `install` checks against declared types: those of
/// any type, of a type carried as a word, a float or a text (the Rust type's id and name), of the
/// foreign type the Rust type of this id holds (with the shapes of its type arguments, where it
/// says them), of the `@rust Option` or `@rust Result` alias, of a tuple; a reference to such a value (`Ref`); a function from
/// the first to the second (`Step`), a condition on the first (`Cond`), the functions of a
/// parameter written `...` (`Many`), the run's context (`Cx`), a `@tail` parameter called on
/// the first (`TailParam`), a result that has one called on the first (`Tail`), the dictionary
/// of a constraint (`Dict`), a value with the dictionary of its own type whose method gives the
/// first (`Apply`), and no value (`Nothing`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Any,
    Word(std::any::TypeId, &'static str),
    Float(std::any::TypeId, &'static str),
    Str(std::any::TypeId, &'static str),
    Obj(std::any::TypeId, &'static str, Vec<Shape>),
    Opt(Box<Shape>),
    Res(Box<Shape>, Box<Shape>),
    Tuple(Vec<Shape>),
    Ref(Box<Shape>),
    Step(Box<Shape>, Box<Shape>),
    Cond(Box<Shape>),
    Many(Box<Shape>),
    Cx,
    TailParam(Box<Shape>),
    Tail(Box<Shape>),
    Dict,
    Apply(Box<Shape>),
    Nothing,
}

impl Shape {
    /// The shape of the Rust type `T` written `name`, a value of the carrier `c` without parts.
    pub(crate) fn leaf<T: ?Sized + 'static>(c: fn(std::any::TypeId, &'static str) -> Shape, name: &'static str) -> Shape {
        c(std::any::TypeId::of::<T>(), name)
    }

    /// Whether a word, float or text of it is of a Rust type of a library's own, which holds only
    /// the type registered with it.
    pub fn library_own(&self) -> bool {
        match self {
            Shape::Word(id, _) | Shape::Float(id, _) | Shape::Str(id, _) => !of_carrier(*id),
            Shape::Opt(s) | Shape::Ref(s) | Shape::Cond(s) | Shape::Many(s) | Shape::TailParam(s) | Shape::Tail(s) | Shape::Apply(s) => s.library_own(),
            Shape::Obj(_, _, ss) | Shape::Tuple(ss) => ss.iter().any(Shape::library_own),
            Shape::Step(a, b) | Shape::Res(a, b) => a.library_own() || b.library_own(),
            Shape::Any | Shape::Cx | Shape::Dict | Shape::Nothing => false,
        }
    }

    /// Whether a value of any type is in it.
    pub fn has_any(&self) -> bool {
        match self {
            Shape::Any => true,
            Shape::Opt(s) | Shape::Ref(s) | Shape::Cond(s) | Shape::Many(s) | Shape::TailParam(s) | Shape::Tail(s) | Shape::Apply(s) => s.has_any(),
            Shape::Obj(_, _, ss) | Shape::Tuple(ss) => ss.iter().any(Shape::has_any),
            Shape::Step(a, b) | Shape::Res(a, b) => a.has_any() || b.has_any(),
            Shape::Word(..) | Shape::Float(..) | Shape::Str(..) | Shape::Cx | Shape::Dict | Shape::Nothing => false,
        }
    }
}

/// Whether `id` is a Rust type `Rep` is implemented for here, which holds the values of every
/// type of its carrier, not a library's own.
pub(crate) fn of_carrier(id: std::any::TypeId) -> bool {
    use std::any::TypeId;
    int_kind(|t, _| t == id).is_some() || [TypeId::of::<f64>(), TypeId::of::<f32>(), TypeId::of::<str>(), TypeId::of::<String>(), TypeId::of::<Arc<str>>()].contains(&id)
}


/// The width in bits of the Rust integer type `is` picks by its id and name, and whether it has a
/// sign.
pub(crate) fn int_kind(is: impl Fn(std::any::TypeId, &str) -> bool) -> Option<(u32, bool)> {
    macro_rules! kinds {
        ($($t:ty),*) => {
            [$((std::any::TypeId::of::<$t>(), stringify!($t), <$t>::BITS, <$t>::MIN != 0)),*]
        };
    }
    kinds!(u64, u8, u16, u32, i8, i16, i32, i64).into_iter().find(|(id, name, ..)| is(*id, name)).map(|(.., bits, signed)| (bits, signed))
}

impl std::fmt::Display for Shape {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Shape::Any => f.write_str("any value"),
            Shape::Word(..) => f.write_str("a word"),
            Shape::Float(..) => f.write_str("a float"),
            Shape::Str(..) => f.write_str("a text"),
            Shape::Obj(_, n, args) if args.is_empty() => f.write_str(&crate::types::with_article(n)),
            Shape::Obj(_, n, args) => {
                let args: Vec<String> = args.iter().map(Shape::to_string).collect();
                write!(f, "{} of {}", crate::types::with_article(n), args.join(", "))
            }
            Shape::Opt(s) => write!(f, "none or {s}"),
            Shape::Res(a, b) => write!(f, "a Result of {a} or {b}"),
            Shape::Ref(s) => s.fmt(f),
            Shape::Tuple(ss) => {
                let ss: Vec<String> = ss.iter().map(Shape::to_string).collect();
                write!(f, "({})", ss.join(", "))
            }
            Shape::Step(a, b) => write!(f, "a function from {a} to {b}"),
            Shape::Cond(a) => write!(f, "a condition on {a}"),
            Shape::Many(s) => write!(f, "several of {s}"),
            Shape::Cx => f.write_str("the context"),
            Shape::TailParam(a) => write!(f, "a @tail parameter on {a}"),
            Shape::Tail(a) => write!(f, "a @tail parameter's call on {a}"),
            Shape::Dict => f.write_str("a dictionary"),
            Shape::Apply(r) => write!(f, "a value with its dictionary giving {r}"),
            Shape::Nothing => f.write_str("no value"),
        }
    }
}

/// A Rust type whose values a carrier holds. `from_value` does not fail: the check gives every
/// argument the type of its parameter.
pub trait Rep: Sized {
    const CARRIER: Carrier;
    fn from_value(v: &Value) -> Self;
    /// `from_value` of a value it may take apart.
    #[inline]
    fn from_owned(v: Value) -> Self {
        Self::from_value(&v)
    }
    fn into_value(self) -> Value;
    fn shape() -> Shape;
    /// The value of the word `n`, for a type carried as `word`.
    #[inline]
    fn from_word(n: u64) -> Self {
        Self::from_value(&Value::Word(n))
    }
    /// The word that holds it, for a type carried as `word`.
    #[inline]
    fn into_word(self) -> u64 {
        word(&self.into_value())
    }
}

/// The word a value carried as `word` holds.
#[inline]
pub(crate) fn word(v: &Value) -> u64 {
    match v {
        Value::Word(n) => *n,
        _ => unreachable!("a word, which the check gives"),
    }
}

impl Rep for u64 {
    const CARRIER: Carrier = Carrier::Word;
    fn shape() -> Shape {
        Shape::leaf::<u64>(Shape::Word, "u64")
    }
    #[inline(always)]
    fn from_word(n: u64) -> u64 {
        n
    }
    #[inline(always)]
    fn into_word(self) -> u64 {
        self
    }
    #[inline]
    fn from_value(v: &Value) -> u64 {
        word(v)
    }
    #[inline]
    fn into_value(self) -> Value {
        Value::Word(self)
    }
}

/// The integer types other than `u64`: the word holds the value as `as u64` gives it,
/// sign-extended where the type has a sign.
macro_rules! int_reps {
    ($($t:ty),*) => {$(
        impl Rep for $t {
            const CARRIER: Carrier = Carrier::Word;
            fn shape() -> Shape {
                Shape::leaf::<$t>(Shape::Word, stringify!($t))
            }
            #[inline(always)]
            fn from_word(n: u64) -> $t {
                n as $t
            }
            #[inline(always)]
            fn into_word(self) -> u64 {
                self as u64
            }
            #[inline]
            fn from_value(v: &Value) -> $t {
                word(v) as $t
            }
            #[inline]
            fn into_value(self) -> Value {
                Value::Word(self as u64)
            }
        }
    )*};
}

int_reps!(u8, u16, u32, i8, i16, i32, i64);

/// A value carried by `float` holds an `f32` exactly, widened.
impl Rep for f32 {
    const CARRIER: Carrier = Carrier::Float;
    fn shape() -> Shape {
        Shape::leaf::<f32>(Shape::Float, "f32")
    }
    #[inline]
    fn from_value(v: &Value) -> f32 {
        <f64 as Rep>::from_value(v) as f32
    }
    #[inline]
    fn into_value(self) -> Value {
        Value::Float(self as f64)
    }
}

impl Rep for f64 {
    const CARRIER: Carrier = Carrier::Float;
    fn shape() -> Shape {
        Shape::leaf::<f64>(Shape::Float, "f64")
    }
    #[inline]
    fn from_value(v: &Value) -> f64 {
        match v {
            Value::Float(x) => *x,
            _ => unreachable!("a float, which the check gives"),
        }
    }
    #[inline]
    fn into_value(self) -> Value {
        Value::Float(self)
    }
}

impl Rep for Arc<str> {
    const CARRIER: Carrier = Carrier::Str;
    fn shape() -> Shape {
        Shape::leaf::<Arc<str>>(Shape::Str, "Arc<str>")
    }
    #[inline]
    fn from_value(v: &Value) -> Arc<str> {
        match v {
            Value::Str(t) => (**t).clone(),
            _ => unreachable!("a text, which the check gives"),
        }
    }
    #[inline]
    fn into_value(self) -> Value {
        Value::Str(Rc::new(self))
    }
}

impl Rep for String {
    const CARRIER: Carrier = Carrier::Str;
    fn shape() -> Shape {
        Shape::leaf::<String>(Shape::Str, "String")
    }
    fn from_value(v: &Value) -> String {
        str::from_ref(v).to_string()
    }
    fn into_value(self) -> Value {
        Value::Str(Rc::new(self.into()))
    }
}

impl<T: Foreign + Clone> Rep for T {
    const CARRIER: Carrier = Carrier::Obj;
    fn shape() -> Shape {
        Shape::Obj(std::any::TypeId::of::<T>(), T::NAME, Vec::new())
    }
    #[inline]
    fn from_value(v: &Value) -> T {
        T::from_ref(v).clone()
    }
    #[inline]
    fn from_owned(v: Value) -> T {
        match v {
            Value::Obj(o) => o.take::<T>(),
            v => T::from_value(&v),
        }
    }
    #[inline]
    fn into_value(self) -> Value {
        Value::Obj(Obj::new(self))
    }
}

/// A type whose values a function reads in place: a foreign object, a text, any value.
pub trait RepRef {
    fn from_ref(v: &Value) -> &Self;
    fn shape() -> Shape;
}

impl<T: Foreign> RepRef for T {
    fn shape() -> Shape {
        Shape::Obj(std::any::TypeId::of::<T>(), T::NAME, Vec::new())
    }
    #[inline]
    fn from_ref(v: &Value) -> &T {
        match v {
            Value::Obj(o) => o.get::<T>(),
            _ => None,
        }
        .unwrap_or_else(|| unreachable!("a value of type {}, which the check gives", T::NAME))
    }
}

impl RepRef for str {
    fn shape() -> Shape {
        Shape::leaf::<str>(Shape::Str, "str")
    }
    #[inline]
    fn from_ref(v: &Value) -> &str {
        match v {
            Value::Str(t) => t,
            _ => unreachable!("a text, which the check gives"),
        }
    }
}

impl RepRef for Value {
    fn shape() -> Shape {
        Shape::Any
    }
    #[inline]
    fn from_ref(v: &Value) -> &Value {
        v
    }
}

/// The type of a value parameter of a built-in written as a Rust function: `Of<'a>` is what
/// the function takes, read from a value that lives for `'a`.
pub trait Arg {
    type Of<'a>;
    /// The function borrows the value rather than taking it.
    const BORROWED: bool = false;
    fn arg(v: &Value) -> Self::Of<'_>;
    /// The argument of the word `n`, for a parameter whose shape is a word.
    fn of_word<'a>(_: u64) -> Self::Of<'a> {
        unreachable!("a parameter that is no word")
    }
    /// The value of the last parameter `l`, taken where the function takes it whole; an owned
    /// value it borrows is kept in `keep`.
    #[inline]
    fn last<'x, 's: 'x>(l: Last<'s>, keep: &'x mut Option<Value>) -> Self::Of<'x> {
        match l {
            Last::Ref(v) => Self::arg(v),
            Last::Own(v) => Self::arg(keep.insert(v)),
        }
    }
    /// The function takes the value whole (`arg_owned`), so a call that gives it up hands it over.
    const TAKES: bool = false;
    /// The argument of `v`, a value the call gives up, for a type that `TAKES`.
    fn arg_owned<'a>(_: Value) -> Self::Of<'a> {
        unreachable!("a parameter that does not take its value")
    }
    fn shape() -> Shape;
}

impl<T: RepRef + ?Sized + 'static> Arg for &T {
    type Of<'a> = &'a T;
    const BORROWED: bool = true;
    fn shape() -> Shape {
        Shape::Ref(Box::new(T::shape()))
    }
    #[inline]
    fn arg(v: &Value) -> &T {
        T::from_ref(v)
    }
}

macro_rules! owned_args {
    ($($t:ty),*) => {
        $(impl Arg for $t {
            type Of<'a> = $t;
            fn shape() -> Shape {
                <$t as Rep>::shape()
            }
            #[inline]
            fn arg(v: &Value) -> $t {
                <$t as Rep>::from_value(v)
            }
            #[inline(always)]
            fn of_word<'a>(n: u64) -> Self::Of<'a> {
                <$t as Rep>::from_word(n)
            }
            #[inline]
            fn last<'x, 's: 'x>(l: Last<'s>, _: &'x mut Option<Value>) -> $t {
                <$t as Rep>::from_value(l.get())
            }
        })*
    };
}

owned_args!(u64, u32, u8, u16, i8, i16, i32, i64, f64, f32, Arc<str>, String);

/// Any value, which a generic host function takes at `Value` (`typed!(id::<Value>)`).
impl Arg for Value {
    type Of<'a> = Value;
    fn shape() -> Shape {
        Shape::Any
    }
    #[inline]
    fn arg(v: &Value) -> Value {
        v.clone()
    }
    #[inline]
    fn last<'x, 's: 'x>(l: Last<'s>, _: &'x mut Option<Value>) -> Value {
        l.value()
    }
    const TAKES: bool = true;
    #[inline]
    fn arg_owned<'a>(v: Value) -> Self::Of<'a> {
        v
    }
}

/// The `@rust Option` alias: none or the value its `some` carries.
impl<A: Arg> Arg for Option<A> {
    type Of<'a> = Option<A::Of<'a>>;
    const BORROWED: bool = A::BORROWED;
    fn shape() -> Shape {
        Shape::Opt(Box::new(A::shape()))
    }
    #[inline]
    fn arg(v: &Value) -> Option<A::Of<'_>> {
        v.as_some().map(A::arg)
    }
    const TAKES: bool = A::TAKES;
    #[inline]
    fn arg_owned<'a>(v: Value) -> Option<A::Of<'a>> {
        v.into_some().map(A::arg_owned)
    }
}

/// The `@rust Result` alias: the value its tag of `Ok` or of `Err` carries.
impl<A: Arg, B: Arg> Arg for Result<A, B> {
    type Of<'a> = Result<A::Of<'a>, B::Of<'a>>;
    const BORROWED: bool = A::BORROWED || B::BORROWED;
    fn shape() -> Shape {
        Shape::Res(Box::new(A::shape()), Box::new(B::shape()))
    }
    #[inline]
    fn arg(v: &Value) -> Result<A::Of<'_>, B::Of<'_>> {
        match v.as_result() {
            Ok(v) => Ok(A::arg(v)),
            Err(e) => Err(B::arg(e)),
        }
    }
    const TAKES: bool = A::TAKES && B::TAKES;
    #[inline]
    fn arg_owned<'a>(v: Value) -> Result<A::Of<'a>, B::Of<'a>> {
        match v.into_result() {
            Ok(v) => Ok(A::arg_owned(v)),
            Err(e) => Err(B::arg_owned(e)),
        }
    }
}

macro_rules! tuple_args {
    ($(($($a:ident $k:tt),*)),*) => {$(
        impl<$($a: Arg),*> Arg for ($($a,)*) {
            type Of<'a> = ($($a::Of<'a>,)*);
            const BORROWED: bool = false $(|| $a::BORROWED)*;
            fn shape() -> Shape {
                Shape::Tuple(vec![$($a::shape()),*])
            }
            fn arg(v: &Value) -> ($($a::Of<'_>,)*) {
                match v {
                    Value::Tuple(vs) => ($($a::arg(&vs[$k]),)*),
                    _ => unreachable!("a tuple, which the check gives"),
                }
            }
        }

        impl<$($a: Data + Clone),*> Data for ($($a,)*) {
            #[inline]
            fn make(self) -> Value {
                Value::Tuple(Rc::new([$(self.$k.make()),*].into()))
            }
            #[inline]
            fn with_value<R>(&self, f: impl FnOnce(&Value) -> R) -> R {
                f(&self.clone().make())
            }
            #[inline]
            fn read(v: Value) -> ($($a,)*) {
                match v {
                    Value::Tuple(vs) => ($($a::read(vs[$k].clone()),)*),
                    _ => unreachable!("a tuple, which the check gives"),
                }
            }
            fn shape() -> Shape {
                Shape::Tuple(vec![$($a::shape()),*])
            }
        }

        impl<$($a: Ret),*> Ret for ($($a,)*) {
            fn shape() -> Shape {
                Shape::Tuple(vec![$($a::shape()),*])
            }
            fn ret(self) -> Result<Value, Error> {
                Ok(Value::Tuple(Rc::new([$(self.$k.ret()?),*].into())))
            }
        }
    )*};
}

tuple_args!(
    (A0 0, A1 1),
    (A0 0, A1 1, A2 2),
    (A0 0, A1 1, A2 2, A3 3),
    (A0 0, A1 1, A2 2, A3 3, A4 4),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11)
);

/// A value a built-in written as a Rust function gives: its result, the value of one that is a
/// `Result` (`HostRet`), or a part of one.
pub trait Ret {
    fn ret(self) -> Result<Value, Error>;
    fn shape() -> Shape;
    /// The word that holds it, for a result carried as `word`.
    #[inline]
    fn word(self) -> Result<u64, Error>
    where
        Self: Sized,
    {
        self.ret().map(|v| word(&v))
    }
}

impl<T: Rep> Ret for T {
    fn shape() -> Shape {
        T::shape()
    }
    #[inline]
    fn ret(self) -> Result<Value, Error> {
        Ok(self.into_value())
    }
    #[inline(always)]
    fn word(self) -> Result<u64, Error> {
        Ok(self.into_word())
    }
}

impl Ret for Value {
    fn shape() -> Shape {
        Shape::Any
    }
    #[inline]
    fn ret(self) -> Result<Value, Error> {
        Ok(self)
    }
}

/// No value: a function without a result.
impl Ret for () {
    fn shape() -> Shape {
        Shape::Nothing
    }
    #[inline]
    fn ret(self) -> Result<Value, Error> {
        Ok(Value::Nothing)
    }
}

/// The `@rust Option` alias: none or the `some` of a value.
impl<T: Ret> Ret for Option<T> {
    fn shape() -> Shape {
        Shape::Opt(Box::new(T::shape()))
    }
    #[inline]
    fn ret(self) -> Result<Value, Error> {
        match self {
            Some(x) => Ok(Value::some(x.ret()?)),
            None => Ok(Value::none()),
        }
    }
}

/// The `@rust Result` alias. An `Error` is no value, so a `Result` with one is a function's own failure
/// (`HostRet`), not a value it gives.
impl<T: Ret, E: Ret> Ret for Result<T, E> {
    fn shape() -> Shape {
        Shape::Res(Box::new(T::shape()), Box::new(E::shape()))
    }
    #[inline]
    fn ret(self) -> Result<Value, Error> {
        match self {
            Ok(x) => Ok(Value::ok(x.ret()?)),
            Err(e) => Ok(Value::err(e.ret()?)),
        }
    }
}

/// A value a function argument takes or gives: one of a carrier's Rust types, or any value.
pub trait Data: Sized {
    fn make(self) -> Value;
    fn read(v: Value) -> Self;
    /// `f` on the value it is.
    fn with_value<R>(&self, f: impl FnOnce(&Value) -> R) -> R;
    fn shape() -> Shape;
}

impl<T: Rep + Clone> Data for T {
    #[inline]
    fn make(self) -> Value {
        Rep::into_value(self)
    }
    #[inline]
    fn with_value<R>(&self, f: impl FnOnce(&Value) -> R) -> R {
        f(&self.clone().into_value())
    }
    #[inline]
    fn read(v: Value) -> T {
        Rep::from_owned(v)
    }
    fn shape() -> Shape {
        <T as Rep>::shape()
    }
}

impl Data for Value {
    #[inline]
    fn make(self) -> Value {
        self
    }
    #[inline]
    fn with_value<R>(&self, f: impl FnOnce(&Value) -> R) -> R {
        f(self)
    }
    #[inline]
    fn read(v: Value) -> Value {
        v
    }
    fn shape() -> Shape {
        Shape::Any
    }
}

/// The `@rust Option` alias: none or the `some` of a value.
impl<T: Data + Clone> Data for Option<T> {
    #[inline]
    fn make(self) -> Value {
        Value::opt(self.map(Data::make))
    }
    #[inline]
    fn with_value<R>(&self, f: impl FnOnce(&Value) -> R) -> R {
        f(&self.clone().make())
    }
    #[inline]
    fn read(v: Value) -> Option<T> {
        v.into_some().map(T::read)
    }
    fn shape() -> Shape {
        Shape::Opt(Box::new(T::shape()))
    }
}

/// The `@rust Result` alias.
impl<T: Data + Clone, E: Data + Clone> Data for Result<T, E> {
    #[inline]
    fn make(self) -> Value {
        match self {
            Ok(x) => Value::ok(x.make()),
            Err(e) => Value::err(e.make()),
        }
    }
    #[inline]
    fn with_value<R>(&self, f: impl FnOnce(&Value) -> R) -> R {
        f(&self.clone().make())
    }
    #[inline]
    fn read(v: Value) -> Result<T, E> {
        v.into_result().map(T::read).map_err(E::read)
    }
    fn shape() -> Shape {
        Shape::Res(Box::new(T::shape()), Box::new(E::shape()))
    }
}

/// A parameter of a typed host function before its last: a value (`Arg`), a function
/// (`&RunStep`), a condition (`&RunCond`), the functions of a parameter written `...`
/// (`&[RunStep]`), a `@tail` parameter (`TailParam`), the run's context (`&Cx`, first) or the
/// dictionary of a constraint (`&RunDict`, after the context, one per `where` in order). The
/// derived code holds what the call gives for it (`Hold`), views it (`View`) and passes the view
/// on (`Of`).
pub trait HostArg {
    type Hold<'c>;
    type View<'h>;
    type Of<'v>;
    /// The arguments of the call it takes: 0 for the context and a dictionary.
    const TAKES: usize = 1;
    /// The dictionaries of the call it takes.
    const DICTS: usize = 0;
    const BORROWED: bool = false;
    /// It takes the value whole (`Arg::TAKES`).
    const WHOLE: bool = false;
    /// What the call `c` gives for it: argument `i`, dictionary `d`.
    fn hold<'c>(c: &'c Call<'c>, i: usize, d: usize) -> Self::Hold<'c>;
    fn view<'h>(h: &'h Self::Hold<'_>) -> Self::View<'h>;
    fn of<'v>(v: &'v Self::View<'_>) -> Self::Of<'v>;
    fn shape() -> Shape;
    /// The argument of the word `n`, for a parameter whose shape is a word.
    fn of_word<'v>(_: u64) -> Self::Of<'v> {
        unreachable!("a parameter that is no word")
    }
}

/// What a call gives for a value parameter before its last (`Call::value`): a value lent, one
/// given up and kept for the call, or one given up to a parameter that takes it, read once.
pub enum HeldArg<'c> {
    Lent(&'c Value),
    Kept(Value),
    Taken(std::cell::Cell<Value>),
}

impl<A: Arg> HostArg for A {
    type Hold<'c> = HeldArg<'c>;
    type View<'h> = &'h HeldArg<'h>;
    type Of<'v> = A::Of<'v>;
    const BORROWED: bool = A::BORROWED;
    const WHOLE: bool = A::TAKES;
    #[inline(always)]
    fn hold<'c>(c: &'c Call<'c>, i: usize, _: usize) -> HeldArg<'c> {
        match c.value(i) {
            Last::Ref(x) => HeldArg::Lent(x),
            Last::Own(x) if A::TAKES => HeldArg::Taken(std::cell::Cell::new(x)),
            Last::Own(x) => HeldArg::Kept(x),
        }
    }
    #[inline]
    fn view<'h>(h: &'h HeldArg<'_>) -> &'h HeldArg<'h> {
        h
    }
    #[inline(always)]
    fn of<'v>(v: &'v &HeldArg<'_>) -> A::Of<'v> {
        match v {
            HeldArg::Lent(x) => A::arg(x),
            HeldArg::Kept(x) => A::arg(x),
            HeldArg::Taken(x) => A::arg_owned(x.take()),
        }
    }
    fn shape() -> Shape {
        A::shape()
    }
    #[inline(always)]
    fn of_word<'v>(n: u64) -> A::Of<'v> {
        A::of_word(n)
    }
}

impl<X: Data + 'static, Y: Data + 'static> HostArg for &RunStep<X, Y> {
    type Hold<'c> = RunStep<X, Y>;
    type View<'h> = &'h RunStep<X, Y>;
    type Of<'v> = &'v RunStep<X, Y>;
    const BORROWED: bool = true;
    #[inline]
    fn hold<'c>(_: &'c Call<'c>, i: usize, _: usize) -> RunStep<X, Y> {
        RunStep::new(i)
    }
    #[inline]
    fn view(h: &RunStep<X, Y>) -> &RunStep<X, Y> {
        h
    }
    #[inline]
    fn of<'v>(v: &'v &RunStep<X, Y>) -> &'v RunStep<X, Y> {
        v
    }
    fn shape() -> Shape {
        Shape::Step(Box::new(X::shape()), Box::new(Y::shape()))
    }
}

impl<X: Data + 'static> HostArg for &RunCond<X> {
    type Hold<'c> = RunCond<X>;
    type View<'h> = &'h RunCond<X>;
    type Of<'v> = &'v RunCond<X>;
    const BORROWED: bool = true;
    #[inline]
    fn hold<'c>(_: &'c Call<'c>, i: usize, _: usize) -> RunCond<X> {
        RunCond::new(i)
    }
    #[inline]
    fn view(h: &RunCond<X>) -> &RunCond<X> {
        h
    }
    #[inline]
    fn of<'v>(v: &'v &RunCond<X>) -> &'v RunCond<X> {
        v
    }
    fn shape() -> Shape {
        Shape::Cond(Box::new(X::shape()))
    }
}

/// The functions of a parameter written `...`: the arguments from its position to the last
/// written.
impl<X: Data + 'static, Y: Data + 'static> HostArg for &[RunStep<X, Y>] {
    type Hold<'c> = Vec<RunStep<X, Y>>;
    type View<'h> = &'h [RunStep<X, Y>];
    type Of<'v> = &'v [RunStep<X, Y>];
    const BORROWED: bool = true;
    fn hold<'c>(c: &'c Call<'c>, i: usize, _: usize) -> Vec<RunStep<X, Y>> {
        (i..c.arg_count()).map(RunStep::new).collect()
    }
    #[inline]
    fn view(h: &Vec<RunStep<X, Y>>) -> &[RunStep<X, Y>] {
        h
    }
    #[inline]
    fn of<'v>(v: &'v &[RunStep<X, Y>]) -> &'v [RunStep<X, Y>] {
        v
    }
    fn shape() -> Shape {
        Shape::Many(Box::new(Shape::Step(Box::new(X::shape()), Box::new(Y::shape()))))
    }
}

impl<X: Data + 'static> HostArg for TailParam<X> {
    type Hold<'c> = usize;
    type View<'h> = usize;
    type Of<'v> = TailParam<X>;
    const BORROWED: bool = true;
    #[inline]
    fn hold<'c>(_: &'c Call<'c>, i: usize, _: usize) -> usize {
        i
    }
    #[inline]
    fn view(h: &usize) -> usize {
        *h
    }
    #[inline]
    fn of(v: &usize) -> TailParam<X> {
        TailParam::new(*v)
    }
    fn shape() -> Shape {
        Shape::TailParam(Box::new(X::shape()))
    }
}

impl<'s, 't> HostArg for &'s Cx<'t> {
    type Hold<'c> = Cx<'c>;
    type View<'h> = &'h Cx<'h>;
    type Of<'v> = &'v Cx<'v>;
    const TAKES: usize = 0;
    const BORROWED: bool = true;
    #[inline]
    fn hold<'c>(c: &'c Call<'c>, _: usize, _: usize) -> Cx<'c> {
        Cx::of_call(c)
    }
    #[inline]
    fn view<'h>(h: &'h Cx<'_>) -> &'h Cx<'h> {
        h
    }
    #[inline]
    fn of<'v>(v: &'v &Cx<'_>) -> &'v Cx<'v> {
        v
    }
    fn shape() -> Shape {
        Shape::Cx
    }
}

/// The dictionary of a constraint a typed host function is given in a run in process: the
/// type `E: TRAIT` of a function generic in its dictionaries is registered at it
/// (`typed!(distinct::<Value, RunDict>)`), and a library implements its Rust trait of each
/// Tenon trait for it with `run_dict!`. The method runs in the run of the context it is given.
pub struct RunDict(Dict);

impl RunDict {
    /// The method at place `k` of its trait on `args`, the values of its parameters in order.
    #[inline]
    pub fn call<P: DictArgs, R: Data>(&self, cx: &Cx, k: usize, args: P) -> Result<R, Error> {
        args.with(|vals, last| self.0.apply(k, vals, last, &crate::interp::eval::Run::of_cx(cx))).map(R::read)
    }
}

impl HostArg for &RunDict {
    type Hold<'c> = RunDict;
    type View<'h> = &'h RunDict;
    type Of<'v> = &'v RunDict;
    const TAKES: usize = 0;
    const DICTS: usize = 1;
    const BORROWED: bool = true;
    #[inline]
    fn hold<'c>(c: &'c Call<'c>, _: usize, d: usize) -> RunDict {
        RunDict(c.dicts()[d].clone())
    }
    #[inline]
    fn view(h: &RunDict) -> &RunDict {
        h
    }
    #[inline]
    fn of<'v>(v: &'v &RunDict) -> &'v RunDict {
        v
    }
    fn shape() -> Shape {
        Shape::Dict
    }
}

/// The values a method of a dictionary is called on (`RunDict::call`): a tuple of references.
pub trait DictArgs {
    /// `f` on the values of all but the last and the value of the last.
    fn with<T>(self, f: impl FnOnce(&[Value], &Value) -> T) -> T;
}

impl DictArgs for () {
    #[inline]
    fn with<T>(self, f: impl FnOnce(&[Value], &Value) -> T) -> T {
        f(&[], &Value::Nothing)
    }
}

impl<A: Data> DictArgs for (&A,) {
    #[inline]
    fn with<T>(self, f: impl FnOnce(&[Value], &Value) -> T) -> T {
        self.0.with_value(|a| f(&[], a))
    }
}

impl<A: Data, B: Data> DictArgs for (&A, &B) {
    #[inline]
    fn with<T>(self, f: impl FnOnce(&[Value], &Value) -> T) -> T {
        self.0.with_value(|a| self.1.with_value(|b| f(std::slice::from_ref(a), b)))
    }
}

impl<A: Data, B: Data, C: Data> DictArgs for (&A, &B, &C) {
    #[inline]
    fn with<T>(self, f: impl FnOnce(&[Value], &Value) -> T) -> T {
        self.0.with_value(|a| self.1.with_value(|b| self.2.with_value(|c| f(&[a.clone(), b.clone()], c))))
    }
}

/// The implementation of the Rust traits `TRAIT<A>` of a library for `RunDict`, each method
/// the method at its place of the Tenon trait, its parameters references and its result a
/// `Result` (`docs/host.md` 3):
/// `run_dict! { impl<A> Eq<A> { fn eq(x: &A, y: &A) -> u64; } }`.
#[macro_export]
macro_rules! run_dict {
    ($(impl<$a:ident> $tr:path { $($m:tt)* })*) => {$(
        impl<$a: $crate::Data> $tr for $crate::RunDict {
            $crate::run_dict!(@methods 0usize; $($m)*);
        }
    )*};
    (@methods $k:expr;) => {};
    (@methods $k:expr; fn $m:ident($($x:ident: $t:ty),*) -> $r:ty; $($rest:tt)*) => {
        #[inline]
        fn $m(&self, cx: &$crate::Cx, $($x: $t),*) -> Result<$r, $crate::Error> {
            self.call(cx, $k, ($($x,)*))
        }
        $crate::run_dict!(@methods $k + 1; $($rest)*);
    };
}

/// An argument of a parameter `x:a...` whose arguments each have a type of their own (`print`),
/// with the dictionary of the constraint on its type: `apply` is the method at place `k` of
/// that trait, a method of one parameter, on it.
pub trait Apply<R> {
    fn apply(&self, cx: &Cx, k: usize) -> Result<R, Error>;
}

/// An argument and its dictionary in a run in process (`Apply`).
pub struct RunApply {
    v: Value,
    dict: RunDict,
}

impl<R: Data> Apply<R> for RunApply {
    #[inline]
    fn apply(&self, cx: &Cx, k: usize) -> Result<R, Error> {
        self.dict.call(cx, k, (&self.v,))
    }
}

/// The last parameter of a typed host function for a parameter `x:a...` whose arguments each
/// have a type of their own: what the call gives for it from argument `i` and dictionary `d`
/// on (`hold`), the value it is given where it writes none, viewed and passed on as `HostArg`
/// does.
pub trait EachArg {
    type Hold<'c>;
    type View<'h>;
    type Of<'v>;
    fn hold<'c>(c: &'c Call<'c>, i: usize, d: usize, last: &Value) -> Self::Hold<'c>;
    fn view<'h>(h: &'h Self::Hold<'_>) -> Self::View<'h>;
    fn of<'v>(v: &'v Self::View<'_>) -> Self::Of<'v>;
    fn shape() -> Shape;
}

impl<'s, R: Data + 'static> EachArg for &'s [&'s (dyn Apply<R> + 's)] {
    type Hold<'c> = Vec<RunApply>;
    type View<'h> = Vec<&'h (dyn Apply<R> + 'h)>;
    type Of<'v> = &'v [&'v (dyn Apply<R> + 'v)];
    fn hold<'c>(c: &'c Call<'c>, i: usize, d: usize, last: &Value) -> Vec<RunApply> {
        let mut vals: Vec<Value> = (i..c.value_count()).map(|j| c.value(j).value()).collect();
        if vals.is_empty() && !matches!(last, Value::Nothing) {
            vals.push(last.clone());
        }
        let dicts = c.dicts();
        vals.into_iter().zip(dicts.get(d..).unwrap_or(&[])).map(|(v, dict)| RunApply { v, dict: RunDict(dict.clone()) }).collect()
    }
    fn view<'h>(h: &'h Vec<RunApply>) -> Vec<&'h (dyn Apply<R> + 'h)> {
        h.iter().map(|a| a as &dyn Apply<R>).collect()
    }
    #[inline]
    fn of<'v>(v: &'v Vec<&(dyn Apply<R> + '_)>) -> &'v [&'v (dyn Apply<R> + 'v)] {
        v
    }
    fn shape() -> Shape {
        Shape::Many(Box::new(Shape::Apply(Box::new(R::shape()))))
    }
}

/// What a typed host function gives: a value (`Ret`), or a `@tail` parameter's call (`Tail`),
/// which the code that called it makes, or a `Result` of one with an `Error`, which ends the run. `Out` is what the code of its built-in makes of it
/// (`out`), and `native` makes that code from `f`, the call and the value of its last parameter
/// to `Out`.
pub trait HostRet: Sized {
    type Out;
    const FALLIBLE: bool;
    fn out(self) -> Result<Self::Out, Error>;
    fn native(f: impl Fn(&Call, Last<'_>) -> Result<Self::Out, Error> + Send + Sync + 'static, typed: Typed) -> NativeFn;
    fn shape() -> Shape;
    /// The word that holds it, for a result whose shape is a word.
    fn word_out(self) -> Result<u64, Error> {
        unreachable!("a result that is no word")
    }
}

impl<T: Ret> HostRet for T {
    type Out = Value;
    const FALLIBLE: bool = false;
    #[inline(always)]
    fn out(self) -> Result<Value, Error> {
        self.ret()
    }
    #[inline(always)]
    fn word_out(self) -> Result<u64, Error> {
        self.word()
    }
    fn native(f: impl Fn(&Call, Last<'_>) -> Result<Value, Error> + Send + Sync + 'static, typed: Typed) -> NativeFn {
        NativeFn::with_typed(f, typed)
    }
    fn shape() -> Shape {
        <T as Ret>::shape()
    }
}

impl<T: Ret> HostRet for Result<T, Error> {
    type Out = Value;
    const FALLIBLE: bool = true;
    #[inline(always)]
    fn out(self) -> Result<Value, Error> {
        self?.ret()
    }
    #[inline(always)]
    fn word_out(self) -> Result<u64, Error> {
        self?.word()
    }
    fn native(f: impl Fn(&Call, Last<'_>) -> Result<Value, Error> + Send + Sync + 'static, typed: Typed) -> NativeFn {
        NativeFn::with_typed(f, typed)
    }
    fn shape() -> Shape {
        <T as Ret>::shape()
    }
}

impl<A: Data + 'static> HostRet for Tail<A> {
    type Out = (usize, Value);
    const FALLIBLE: bool = false;
    #[inline(always)]
    fn out(self) -> Result<(usize, Value), Error> {
        Ok((self.param, self.x.make()))
    }
    fn native(f: impl Fn(&Call, Last<'_>) -> Result<(usize, Value), Error> + Send + Sync + 'static, typed: Typed) -> NativeFn {
        NativeFn::with_tail(f, typed)
    }
    fn shape() -> Shape {
        Shape::Tail(Box::new(A::shape()))
    }
}

impl<A: Data + 'static> HostRet for Result<Tail<A>, Error> {
    type Out = (usize, Value);
    const FALLIBLE: bool = true;
    #[inline(always)]
    fn out(self) -> Result<(usize, Value), Error> {
        self?.out()
    }
    fn native(f: impl Fn(&Call, Last<'_>) -> Result<(usize, Value), Error> + Send + Sync + 'static, typed: Typed) -> NativeFn {
        NativeFn::with_tail(f, typed)
    }
    fn shape() -> Shape {
        Shape::Tail(Box::new(A::shape()))
    }
}

/// A typed host function: its parameters in order (the run's context first where it takes it),
/// the last the declared last parameter, and its result. `M` is its signature, which tells the
/// impls apart.
pub trait Native<M> {
    /// The built-in, `path` the function's Rust path.
    fn native(self, path: &'static str) -> NativeFn;
}

// `$two`: the function takes two words, so its code on words may read operands in place (`exec::words2`).
macro_rules! natives {
    ($two:literal; $($a:ident)* ; $($last:ident)?) => {
        impl<F, $($a: HostArg + 'static,)* $($last: Arg + 'static,)? R: HostRet + 'static>
            Native<fn($($a,)*) -> ($($last,)? R,)> for F
        where
            F: Fn($($a,)* $($last)?) -> R
                + for<'x> Fn($($a::Of<'x>,)* $($last::Of<'x>)?) -> R
                + Copy + Send + Sync + 'static,
        {
            #[allow(non_snake_case, unused_variables, unused_mut, unused_assignments)]
            fn native(self, path: &'static str) -> NativeFn {
                let shapes = [$((<$a as HostArg>::shape(), <$a as HostArg>::BORROWED, <$a as HostArg>::WHOLE),)* $((<$last as Arg>::shape(), <$last as Arg>::BORROWED, <$last as Arg>::TAKES))?];
                let typed = typed(path, std::any::type_name::<fn($($a,)* $($last)?) -> R>(), shapes, <R as HostRet>::shape(), <R as HostRet>::FALLIBLE);
                let words = (!typed.takes_cx && typed.params.iter().all(|p| matches!(p, Shape::Word(..))) && matches!(typed.result, Shape::Word(..))).then(|| Words {
                    call: Box::new(move |ws: &[u64]| {
                        let mut k = 0;
                        $(let $a = <$a as HostArg>::of_word(ws[k]);
                        k += 1;)*
                        $(let $last = <$last as Arg>::of_word(ws[k]);)?
                        self($($a,)* $($last)?).word_out()
                    }),
                    code: Box::new(move |ws: Vec<Opd>, site: crate::interp::exec::Site| {
                        let at = move |r: Result<u64, Error>| match <R as HostRet>::FALLIBLE {
                            true => r.map_err(|e| crate::interp::exec::at_site(e, &site)),
                            false => r,
                        };
                        let ws = match crate::interp::exec::two_leaves(ws) {
                            Ok((a, b)) if $two => return crate::interp::exec::words2(a, b, move |x, y| {
                                let ws = [x, y];
                                let mut k = 0;
                                $(let $a = <$a as HostArg>::of_word(ws[k]);
                                k += 1;)*
                                $(let $last = <$last as Arg>::of_word(ws[k]);)?
                                at(self($($a,)* $($last)?).word_out())
                            }),
                            Ok((a, b)) => vec![a, b],
                            Err(ws) => ws,
                        };
                        let mut ws = ws.into_iter().map(Opd::w);
                        $(let $a = ws.next().expect("an operand");)*
                        $(let $last = ws.next().expect("an operand");)?
                        Box::new(move |cx| {
                            $(let $a = <$a as HostArg>::of_word($a(cx)?);)*
                            $(let $last = <$last as Arg>::of_word($last(cx)?);)?
                            at(self($($a,)* $($last)?).word_out())
                        })
                    }),
                });
                R::native(#[inline(always)] move |c, last| {
                    let mut keep: Option<Value> = None;
                    let mut k = 0;
                    let mut d = 0;
                    $(let $a = <$a as HostArg>::hold(c, k, d);
                    k += <$a as HostArg>::TAKES;
                    d += <$a as HostArg>::DICTS;)*
                    $(let $a = <$a as HostArg>::view(&$a);)*
                    $(let $a = <$a as HostArg>::of(&$a);)*
                    self($($a,)* $(<$last as Arg>::last(last, &mut keep))?).out()
                }, typed).with_words(words)
            }
        }
    };
}

natives!(false; ;);
natives!(false; ; L);
natives!(true; A; L);
natives!(false; A B; L);
natives!(false; A B C; L);
natives!(false; A B C D; L);
natives!(false; A B C D E; L);
natives!(false; A B C D E G; L);
natives!(false; A B C D E G H; L);
natives!(false; A B C D E G H I; L);
natives!(false; A B C D E G H I J; L);
natives!(false; A B C D E G H I J K; L);
natives!(false; A B C D E G H I J K M; L);
natives!(false; A B C D E G H I J K M N; L);
natives!(false; A B C D E G H I J K M N O; L);
natives!(false; A B C D E G H I J K M N O P; L);
natives!(false; A B C D E G H I J K M N O P Q; L);
natives!(false; A B C D E G H I J K M N O P Q S; L);
natives!(false; A B C D E G H I J K M N O P Q S T; L);
natives!(false; A B C D E G H I J K M N O P Q S T U; L);
natives!(false; A B C D E G H I J K M N O P Q S T U V; L);
natives!(false; A B C D E G H I J K M N O P Q S T U V W; L);

/// `Native` of a function whose last parameter is an `EachArg` (`print`).
macro_rules! natives_each {
    ($($a:ident)*) => {
        impl<F, $($a: HostArg + 'static,)* X: EachArg + 'static, R: HostRet + 'static>
            Native<fn($($a,)*) -> (R, X, ())> for F
        where
            F: Fn($($a,)* X) -> R
                + for<'x> Fn($($a::Of<'x>,)* X::Of<'x>) -> R
                + Copy + Send + Sync + 'static,
        {
            #[allow(non_snake_case, unused_variables, unused_mut, unused_assignments)]
            fn native(self, path: &'static str) -> NativeFn {
                let shapes = [$((<$a as HostArg>::shape(), <$a as HostArg>::BORROWED, <$a as HostArg>::WHOLE),)* (<X as EachArg>::shape(), true, false)];
                let typed = typed(path, std::any::type_name::<fn($($a,)* X) -> R>(), shapes, <R as HostRet>::shape(), <R as HostRet>::FALLIBLE);
                R::native(move |c, last| {
                    let mut k = 0;
                    let mut d = 0;
                    $(let $a = <$a as HostArg>::hold(c, k, d);
                    k += <$a as HostArg>::TAKES;
                    d += <$a as HostArg>::DICTS;)*
                    let x = <X as EachArg>::hold(c, k, d, last.get());
                    $(let $a = <$a as HostArg>::view(&$a);)*
                    let x = <X as EachArg>::view(&x);
                    $(let $a = <$a as HostArg>::of(&$a);)*
                    self($($a,)* <X as EachArg>::of(&x)).out()
                }, typed)
            }
        }
    };
}

natives_each!();
natives_each!(A);
natives_each!(A B);
natives_each!(A B C);

/// The `Typed` of the function `f` at `path` of the signature `sig`, its parameters' shapes and
/// whether each is borrowed and taken whole `shapes`, the context first where it takes it.
fn typed<const N: usize>(path: &'static str, sig: &'static str, shapes: [(Shape, bool, bool); N], result: Shape, fallible: bool) -> Typed {
    let takes_cx = shapes.first().is_some_and(|(s, ..)| *s == Shape::Cx);
    let mut params = Vec::with_capacity(N - takes_cx as usize);
    let (mut borrowed, mut takes) = (0u32, 0u32);
    for (i, (s, b, w)) in shapes.into_iter().skip(takes_cx as usize).enumerate() {
        if i < 32 {
            borrowed |= (b as u32) << i;
            takes |= (w as u32) << i;
        }
        params.push(s);
    }
    Typed { path, sig, params, borrowed, takes, result, fallible, takes_cx }
}

/// A function of the run's context alone.
impl<F, R: HostRet<Out = Value> + 'static> Native<fn(&'static Cx<'static>) -> (R,)> for F
where
    F: for<'x> Fn(&'x Cx<'x>) -> R + Copy + Send + Sync + 'static,
{
    fn native(self, path: &'static str) -> NativeFn {
        let typed = Typed {
            path,
            sig: std::any::type_name::<fn(&Cx) -> R>(),
            params: Vec::new(),
            borrowed: 0,
            takes: 0,
            result: R::shape(),
            fallible: R::FALLIBLE,
            takes_cx: true,
        };
        NativeFn::with_typed(move |c, _| self(c.cx()).out(), typed)
    }
}

impl NativeFn {
    /// The typed host function `f` (`typed!`) as a built-in: each argument read as its
    /// parameter's type, a function argument as a `Step` or `Cond`, the last from the value the
    /// call is given, the result made a value.
    pub fn of<M>(f: super::registry::Named<impl Native<M>>) -> NativeFn {
        f.f.native(f.path)
    }
}
