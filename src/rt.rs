//! What code compiled to Rust needs of the runtime: the run, the nesting of calls, texts,
//! words, `@tail` results, function arguments and values, host calls, and the scopes of global
//! variables.

use super::error::Error;
use crate::interp::eval::Cx;
use crate::interp::run::Options;
use crate::host::step::{Cond, Step, Tail, TailParam};
use super::sym::Sym;
use std::rc::Rc;
use std::sync::Arc;

pub use crate::interp::eval::{on_new_stack, run_low, stack_low};

mod fit;
pub use fit::*;

/// A value of the tag `tag` as `show` writes it by the fields `fields`, which hold what `values` write.
pub fn by_field(tag: &str, fields: &[&str], values: &[String]) -> String {
    let each: Vec<String> = fields.iter().zip(values).map(|(f, v)| format!(".{f} = {v}")).collect();
    format!("({tag} ({}))", each.join(", "))
}

/// `f` as a program's run, its output and arguments those of `options`; its calls are not counted, so
/// `max_depth` does not bound them.
pub fn run<R>(options: &Options, f: impl FnOnce(&Cx) -> Result<R, Error>) -> Result<R, Error> {
    crate::interp::eval::with_options(options, || f(&Cx::new()))
}

/// `f` on a new stack, called through a pointer the optimizer does not follow, so a function
/// that runs itself again there is not recursive to LLVM and is still inlined into its callers.
#[cold]
#[inline(never)]
pub fn again<R>(f: impl FnOnce() -> R) -> R {
    let mut f = Some(f);
    let mut r = None;
    let g: &mut dyn FnMut() = &mut || r = f.take().map(|f| f());
    let g = std::hint::black_box(g);
    on_new_stack(g);
    r.expect("run once")
}

/// `r`, the result of a call of an `@at` function written at `PATH:LINE:COL`, its error at that
/// position where it has none (`Error::position`).
#[inline(always)]
pub fn at<T>(r: Result<T, Error>, path: &'static str, line: u32, column: u32) -> Result<T, Error> {
    match r {
        Ok(v) => Ok(v),
        Err(e) => Err(e.placed(|| Some(crate::Position::new(path, line, column)))),
    }
}

/// `f` on a new stack, reached through a reference: no generic function lies between the code
/// that calls it and its body, so rustc's chains of instances do not grow through it.
#[cold]
#[inline(never)]
pub fn again_dyn<R>(f: &mut dyn FnMut() -> R) -> R {
    on_new_stack(f)
}

/// The `@tail` parameter at position `i` of a call.
#[inline]
pub fn tail_param<A>(i: usize) -> TailParam<A> {
    TailParam::new(i)
}

/// The position of the `@tail` parameter a host function chose and the value to call it on.
#[inline]
pub fn tail_parts<A>(t: Tail<A>) -> (usize, A) {
    (t.param, t.x)
}

/// The `@tail` parameter `p` as the library function a run in process calls takes it, of the
/// compiled type `B` (code `tenonc` writes registering a library).
#[inline]
pub fn tail_as<A, B>(p: TailParam<A>) -> TailParam<B> {
    TailParam::new(p.index())
}

/// The result `t` of such a library function, its value made the language's.
#[inline]
pub fn tail_value<A: Conv>(t: Tail<A>) -> Tail<crate::interp::eval::Value> {
    Tail { param: t.param, x: t.x.value() }
}

/// A Rust integer type a number is held as, and the word a run in process holds it in: as `as`
/// gives it, sign-extended where the type has a sign.
pub trait Word: Sized {
    fn from_word(n: u64) -> Self;
    fn word(self) -> u64;
}

macro_rules! int_words {
    ($($t:ty),*) => {$(
        impl Word for $t {
            #[inline(always)]
            fn from_word(n: u64) -> $t {
                n as $t
            }
            #[inline(always)]
            fn word(self) -> u64 {
                self as u64
            }
        }
    )*};
}

int_words!(u64, u8, u16, u32, i8, i16, i32, i64);

/// The word of the integer literal of the digits `digits` as one of the type `name`, held by a Rust
/// integer of `bits` bits, with a sign where `signed`: decimal digits, with a `-` before them where
/// it is written so (`@signed`), are a number of the type, and hexadecimal ones after `0x` its bits.
/// The error of one that is neither.
pub fn int_literal(digits: &str, bits: u32, signed: bool, name: &str) -> Result<u64, Error> {
    let ones = u64::MAX >> (64 - bits);
    let greatest = if signed { ones >> 1 } else { ones };
    let error = |size: &str, end: &str, bound: String| Err(Error::new(format!("number too {size}; {name} literals are at {end} {bound}")));
    if let Some(h) = digits.strip_prefix("0x") {
        let past = 64 - bits;
        return match u64::from_str_radix(h, 16) {
            Ok(v) if v <= ones && signed => Ok((((v << past) as i64) >> past) as u64),
            Ok(v) if v <= ones => Ok(v),
            _ if signed => error("large", "most", format!("{ones:#x} in hexadecimal")),
            _ => error("large", "most", ones.to_string()),
        };
    }
    match digits.strip_prefix('-') {
        Some(d) => {
            let least = if signed { greatest + 1 } else { 0 };
            match d.parse::<u64>() {
                Ok(v) if v <= least => Ok(v.wrapping_neg()),
                _ => error("small", "least", if signed { format!("-{least}") } else { "0".into() }),
            }
        }
        None => match digits.parse::<u64>() {
            Ok(v) if v <= greatest => Ok(v),
            _ => error("large", "most", greatest.to_string()),
        },
    }
}

/// A Rust type a float is passed as.
pub trait Float: Sized {
    fn from_float(x: f64) -> Self;
    fn float(self) -> f64;
}

impl Float for f64 {
    #[inline]
    fn from_float(x: f64) -> f64 {
        x
    }
    #[inline]
    fn float(self) -> f64 {
        self
    }
}

impl Float for f32 {
    #[inline]
    fn from_float(x: f64) -> f32 {
        x as f32
    }
    #[inline]
    fn float(self) -> f64 {
        self as f64
    }
}

/// A function a compiled `def` takes or a function value is: called on `x` in the run of
/// `cx`; `freeze` gives the function value of it, copying what it reads now; `name` is its
/// term as written (`Step::name`); `id` tells it apart in memo keys (`Step::id`).
pub trait Func<A, B> {
    fn call(&self, cx: &Cx, x: A) -> Result<B, Error>;
    fn freeze(&self) -> FnVal<A, B>;
    fn name(&self) -> &'static str;
    fn id(&self) -> Option<u64>;
}

/// A function value: a function of the run's context and its parameters (a tuple where it
/// takes several), its name and its number (`Func::id`).
pub struct FnVal<A, B>(Rc<FnCode<A, B>>, &'static str, Option<u64>);

/// The code of a function value.
type FnCode<A, B> = dyn Fn(&Cx, A) -> Result<B, Error>;

impl<A, B> FnVal<A, B> {
    /// The code is made a `dyn` where it is written, so no generic function lies between that
    /// code and the closure's body (section 10.4 of `docs/host.md`).
    #[inline]
    pub fn new(name: &'static str, id: Option<u64>, f: Rc<FnCode<A, B>>) -> FnVal<A, B> {
        FnVal(f, name, id)
    }
}

impl<A, B> Clone for FnVal<A, B> {
    #[inline]
    fn clone(&self) -> Self {
        FnVal(self.0.clone(), self.1, self.2)
    }
}

impl<A, B> Func<A, B> for FnVal<A, B> {
    #[inline]
    fn call(&self, cx: &Cx, x: A) -> Result<B, Error> {
        (self.0)(cx, x)
    }
    #[inline]
    fn freeze(&self) -> FnVal<A, B> {
        self.clone()
    }
    #[inline]
    fn name(&self) -> &'static str {
        self.1
    }
    #[inline]
    fn id(&self) -> Option<u64> {
        self.2
    }
}

/// A function argument run in the run it is written in: its name, its number, its code
/// (`call`) and the maker of its function value (`freeze`).
pub struct Frozen<F, G>(pub &'static str, pub Option<u64>, pub F, pub G);

impl<A, B, F: Fn(&Cx, A) -> Result<B, Error>, G: Fn() -> FnVal<A, B>> Func<A, B> for Frozen<F, G> {
    #[inline]
    fn call(&self, cx: &Cx, x: A) -> Result<B, Error> {
        (self.2)(cx, x)
    }
    #[inline]
    fn freeze(&self) -> FnVal<A, B> {
        (self.3)()
    }
    #[inline]
    fn name(&self) -> &'static str {
        self.0
    }
    #[inline]
    fn id(&self) -> Option<u64> {
        self.1
    }
}

/// The function parameter of a `def` that calls itself in tail position giving it new
/// arguments: the caller's argument, or one such a call made, which keeps what it reads.
pub enum FnArg<'a, F: ?Sized, A, B> {
    Given(&'a F),
    Made(FnVal<A, B>),
}

impl<A, B, F: Func<A, B> + ?Sized> Func<A, B> for FnArg<'_, F, A, B> {
    #[inline]
    fn call(&self, cx: &Cx, x: A) -> Result<B, Error> {
        match self {
            FnArg::Given(f) => f.call(cx, x),
            FnArg::Made(f) => f.call(cx, x),
        }
    }
    fn freeze(&self) -> FnVal<A, B> {
        match self {
            FnArg::Given(f) => f.freeze(),
            FnArg::Made(f) => f.clone(),
        }
    }
    fn name(&self) -> &'static str {
        match self {
            FnArg::Given(f) => f.name(),
            FnArg::Made(f) => f.name(),
        }
    }
    fn id(&self) -> Option<u64> {
        match self {
            FnArg::Given(f) => f.id(),
            FnArg::Made(f) => f.id(),
        }
    }
}

impl<A, B, F: Func<A, B> + ?Sized> Func<A, B> for &F {
    #[inline]
    fn call(&self, cx: &Cx, x: A) -> Result<B, Error> {
        (**self).call(cx, x)
    }
    fn freeze(&self) -> FnVal<A, B> {
        (**self).freeze()
    }
    fn name(&self) -> &'static str {
        (**self).name()
    }
    fn id(&self) -> Option<u64> {
        (**self).id()
    }
}

/// What a part cut out of a function's code gives: the value of the rest of its block, or the
/// arguments of the function's call of itself in tail position, which the function makes.
pub enum Next<T, A> {
    Done(T),
    Again(A),
}

/// A function of the run's context as a `Step`, its number (`Step::id`) and what gives its name
/// (`Step::name`).
pub struct StepFn<F, N>(pub F, pub Option<u64>, pub N);

impl<A, B, F: Fn(&Cx, A) -> Result<B, Error>, T: Into<String>, N: Fn(&Cx) -> T> Step<A, B> for StepFn<F, N> {
    #[inline]
    fn call(&self, cx: &Cx, x: A) -> Result<B, Error> {
        (self.0)(cx, x)
    }
    fn id(&self, _: &Cx) -> Option<u64> {
        self.1
    }
    fn name(&self, cx: &Cx) -> String {
        (self.2)(cx).into()
    }
}

/// A step that gives a word is also a condition: it holds where the word is not 0. The host
/// function's parameter type picks which one a call passes.
impl<A: Clone, B: Word, F: Fn(&Cx, A) -> Result<B, Error>, T: Into<String>, N: Fn(&Cx) -> T> Cond<A> for StepFn<F, N> {
    #[inline]
    fn holds(&self, cx: &Cx, x: &A) -> Result<bool, Error> {
        Ok((self.0)(cx, x.clone())?.word() != 0)
    }
    fn id(&self, _: &Cx) -> Option<u64> {
        self.1
    }
    fn name(&self, cx: &Cx) -> String {
        (self.2)(cx).into()
    }
}

/// A function of the run's context taking its argument by reference as a `Cond`, its number
/// (`Cond::id`) and what gives its name (`Cond::name`).
pub struct CondFn<F, N>(pub F, pub Option<u64>, pub N);

impl<A, B: Word, F: Fn(&Cx, &A) -> Result<B, Error>, T: Into<String>, N: Fn(&Cx) -> T> Cond<A> for CondFn<F, N> {
    #[inline]
    fn holds(&self, cx: &Cx, x: &A) -> Result<bool, Error> {
        Ok((self.0)(cx, x)?.word() != 0)
    }
    fn id(&self, _: &Cx) -> Option<u64> {
        self.1
    }
    fn name(&self, cx: &Cx) -> String {
        (self.2)(cx).into()
    }
}

/// The call of a host function `f` on `args` (a tuple), its context given first where it
/// takes one (`WithCx`), else left out (`NoCx`); what it gives may borrow the context.
#[inline(always)]
pub fn host<'c, 's: 'c, M, Args, F: Host<'c, 's, M, Args>>(cx: &'c Cx<'s>, f: F, args: Args) -> F::Out {
    f.host(cx, args)
}

/// A function of Rust callable on a tuple of arguments, with or without the context first.
pub trait Host<'c, 's: 'c, M, Args> {
    type Out;
    fn host(&self, cx: &'c Cx<'s>, args: Args) -> Self::Out;
}

pub struct WithCx;
pub struct NoCx;

macro_rules! hosts {
    ($(($($a:ident $k:tt),*)),*) => {$(
        impl<'c, 's: 'c, F, R, $($a),*> Host<'c, 's, WithCx, ($($a,)*)> for F where F: Fn(&'c Cx<'s>, $($a),*) -> R {
            type Out = R;
            #[inline(always)]
            #[allow(unused_variables)]
            fn host(&self, cx: &'c Cx<'s>, args: ($($a,)*)) -> R {
                self(cx, $(args.$k),*)
            }
        }
        impl<'c, 's: 'c, F, R, $($a),*> Host<'c, 's, NoCx, ($($a,)*)> for F where F: Fn($($a),*) -> R {
            type Out = R;
            #[inline(always)]
            #[allow(unused_variables)]
            fn host(&self, _: &'c Cx<'s>, args: ($($a,)*)) -> R {
                self($(args.$k),*)
            }
        }
    )*};
}

hosts!(
    (),
    (A0 0),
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
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12, A13 13),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12, A13 13, A14 14),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12, A13 13, A14 14, A15 15),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12, A13 13, A14 14, A15 15, A16 16),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12, A13 13, A14 14, A15 15, A16 16, A17 17),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12, A13 13, A14 14, A15 15, A16 16, A17 17, A18 18),
    (A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9, A10 10, A11 11, A12 12, A13 13, A14 14, A15 15, A16 16, A17 17, A18 18, A19 19)
);

/// Structural equality of compiled values, as `==` compares where the check finds it
/// structural: a foreign value by `Foreign::same`, a function value never equal.
pub trait Same {
    fn same(&self, o: &Self) -> bool;
}

impl<T: crate::host::value::Foreign> Same for T {
    #[inline]
    fn same(&self, o: &T) -> bool {
        crate::host::value::Foreign::same(self, o)
    }
}

impl Same for u64 {
    #[inline]
    fn same(&self, o: &u64) -> bool {
        self == o
    }
}

macro_rules! same_eq {
    ($($t:ty),*) => {$(
        impl Same for $t {
            #[inline]
            fn same(&self, o: &$t) -> bool {
                self == o
            }
        }
    )*};
}

same_eq!(u8, u16, u32, i8, i16, i32, i64);

/// As IEEE 754 compares: `NaN` equal to nothing, `0.0` to `-0.0`.
impl Same for f64 {
    #[inline]
    fn same(&self, o: &f64) -> bool {
        self == o
    }
}

/// As IEEE 754 compares.
impl Same for f32 {
    #[inline]
    fn same(&self, o: &f32) -> bool {
        self == o
    }
}

impl Same for Arc<str> {
    #[inline]
    fn same(&self, o: &Arc<str>) -> bool {
        self == o
    }
}

impl Same for () {
    #[inline]
    fn same(&self, _: &()) -> bool {
        true
    }
}

impl<T: Same> Same for Option<T> {
    fn same(&self, o: &Option<T>) -> bool {
        match (self, o) {
            (Some(a), Some(b)) => a.same(b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

impl<T: Same, E: Same> Same for Result<T, E> {
    fn same(&self, o: &Result<T, E>) -> bool {
        match (self, o) {
            (Ok(a), Ok(b)) => a.same(b),
            (Err(a), Err(b)) => a.same(b),
            _ => false,
        }
    }
}

impl<T: Same> Same for Rc<T> {
    #[inline]
    fn same(&self, o: &Rc<T>) -> bool {
        (**self).same(o)
    }
}

impl<T: Same> Same for Carried<T> {
    fn same(&self, o: &Carried<T>) -> bool {
        if stack_low() {
            return on_new_stack(|| self.same(o));
        }
        (**self).same(o)
    }
}

impl<A, B> Same for FnVal<A, B> {
    fn same(&self, _: &FnVal<A, B>) -> bool {
        false
    }
}

macro_rules! same_tuples {
    ($(($($a:ident $k:tt),*)),*) => {$(
        impl<$($a: Same),*> Same for ($($a,)*) {
            fn same(&self, o: &Self) -> bool {
                $(self.$k.same(&o.$k))&&*
            }
        }
    )*};
}

same_tuples!(
    (A0 0),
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

thread_local! {
    static FAILED: std::cell::RefCell<Option<Error>> = const { std::cell::RefCell::new(None) };
}

/// What a Rust closure the generated code passes a Rust library function (`@closure`) unwinds
/// with when the function value it runs fails; the error waits in `FAILED` for `caught`.
struct Failed;

/// Ends the Rust closure running a function value that failed with `e`: unwinds through the
/// library to the `caught` around its call.
#[cold]
pub fn fail(e: Error) -> ! {
    FAILED.with(|f| *f.borrow_mut() = Some(e));
    std::panic::resume_unwind(Box::new(Failed))
}

/// `f`, the call of a Rust library function given Rust closures: the error of a closure that
/// failed (`fail`) where one did; any other panic goes on.
pub fn caught<T>(f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(p) if p.is::<Failed>() => Err(FAILED.with(|f| f.borrow_mut().take()).expect("a closure that failed left its error")),
        Err(p) => std::panic::resume_unwind(p),
    }
}

/// A host function's result, `wrap(r).ok(NAME)`: a `Result` with the language's `Error` as it
/// is, with another error `E: Display` the error `E` writes, any other value `Ok`; `NAME`, the
/// function's full name, is only for the errors of a build (`tenon_rust::diagnose`).
/// `wrap(r).named(NAME)` gives the error `E` as that of the function `NAME`. The three are told apart by
/// method lookup (`Fallible` by value, `Plain` by `&mut`), so the value sits in an `Option` the
/// last takes it out of.
pub struct Wrap<T>(Option<T>);

#[inline(always)]
pub fn wrap<T>(r: T) -> Wrap<T> {
    Wrap(Some(r))
}

impl<T> Wrap<Result<T, Error>> {
    #[inline(always)]
    pub fn ok(self, _: &str) -> Result<T, Error> {
        self.0.unwrap()
    }

    #[inline(always)]
    pub fn named(self, _: &str) -> Result<T, Error> {
        self.0.unwrap()
    }
}

/// A type that is a `Result` in the place of `T`, `N` deep: `()` any type, `(N,)` a `Result` whose `T` is one `N`
/// deep.
pub trait Results<N> {}

impl<T> Results<()> for T {}

impl<N, T: Results<N>, E> Results<(N,)> for Result<T, E> {}

/// `Wrap` of what a library's function gives for a declared `result` whose `ok` carries one, and so on, `N` deep
/// (`Results`): the outermost `Result` ends the run only where there is one more than declared.
pub struct WrapIn<N, T>(Option<T>, std::marker::PhantomData<N>);

#[inline(always)]
pub fn wrap_in<N, T>(r: T) -> WrapIn<N, T> {
    WrapIn(Some(r), std::marker::PhantomData)
}

impl<N, T: Results<N>> WrapIn<N, Result<T, Error>> {
    #[inline(always)]
    pub fn ok(self, _: &str) -> Result<T, Error> {
        self.0.unwrap()
    }

    #[inline(always)]
    pub fn named(self, _: &str) -> Result<T, Error> {
        self.0.unwrap()
    }
}

impl<N, T: Results<N>, E: std::fmt::Display> Fallible for WrapIn<N, Result<T, E>> {
    type T = T;
    #[inline(always)]
    fn ok(self, name: &str) -> Result<T, Error> {
        wrap(self.0.unwrap()).ok(name)
    }
    #[inline(always)]
    fn named(self, name: &str) -> Result<T, Error> {
        wrap(self.0.unwrap()).named(name)
    }
}

impl<N, T> Plain for &mut WrapIn<N, T> {
    type T = T;
    #[inline(always)]
    fn ok(self, _: &str) -> Result<T, Error> {
        Ok(self.0.take().unwrap())
    }
    #[inline(always)]
    fn named(self, _: &str) -> Result<T, Error> {
        Ok(self.0.take().unwrap())
    }
}

/// `Wrap` of what a function written for the language gives for a declared `result`: a `Result` with an `Error` ends
/// the run, any other is the value.
pub struct WrapOwn<T>(Option<T>);

#[inline(always)]
pub fn wrap_own<T>(r: T) -> WrapOwn<T> {
    WrapOwn(Some(r))
}

impl<T> WrapOwn<Result<T, Error>> {
    #[inline(always)]
    pub fn ok(self, _: &str) -> Result<T, Error> {
        self.0.unwrap()
    }
}

impl<T> Plain for &mut WrapOwn<T> {
    type T = T;
    #[inline(always)]
    fn ok(self, _: &str) -> Result<T, Error> {
        Ok(self.0.take().unwrap())
    }
    #[inline(always)]
    fn named(self, _: &str) -> Result<T, Error> {
        Ok(self.0.take().unwrap())
    }
}

/// `Wrap::ok` and `Wrap::named` for a `Result` with an error of the library's own.
pub trait Fallible {
    type T;
    fn ok(self, name: &str) -> Result<Self::T, Error>;
    fn named(self, name: &str) -> Result<Self::T, Error>;
}

impl<T, E: std::fmt::Display> Fallible for Wrap<Result<T, E>> {
    type T = T;
    #[inline(always)]
    fn ok(self, _: &str) -> Result<T, Error> {
        self.0.unwrap().map_err(|e| failed(&e))
    }
    #[inline(always)]
    fn named(self, name: &str) -> Result<T, Error> {
        self.0.unwrap().map_err(|e| failed_in(name, &e))
    }
}

#[cold]
#[inline(never)]
fn failed(e: &dyn std::fmt::Display) -> Error {
    Error::new(e.to_string())
}

#[cold]
#[inline(never)]
fn failed_in(name: &str, e: &dyn std::fmt::Display) -> Error {
    failed(e).of_function(name)
}

/// `Wrap::ok` and `Wrap::named` for a result that is no `Result`.
pub trait Plain {
    type T;
    fn ok(self, name: &str) -> Result<Self::T, Error>;
    fn named(self, name: &str) -> Result<Self::T, Error>;
}

impl<T> Plain for &mut Wrap<T> {
    type T = T;
    #[inline(always)]
    fn ok(self, _: &str) -> Result<T, Error> {
        Ok(self.0.take().unwrap())
    }
    #[inline(always)]
    fn named(self, _: &str) -> Result<T, Error> {
        Ok(self.0.take().unwrap())
    }
}

/// A value parameter of a host function made of the compiled value `x` of type `T`: the
/// value, a reference to it, a text as
/// `&str`, `String`, `&String`, `Box<str>`, `Cow<str>`, `&Path`, `PathBuf`, `&[u8]` or
/// `Vec<u8>`, an option of a reference, and the options of those, `&dyn Display` and
/// `&dyn Debug` of one that implements them; a library implements it for its own types. `s` is a temporary of the call's statement that a reference
/// made of a copy borrows (`&String`); `()` for the others.
pub trait Pass<'a, T>: Sized {
    type Store: Default;
    fn pass(x: &'a T, s: &'a mut Self::Store) -> Self;
}

impl<'a, T: Clone> Pass<'a, T> for T {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a T, _: &'a mut ()) -> T {
        x.clone()
    }
}

impl<'a, T> Pass<'a, T> for &'a T {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a T, _: &'a mut ()) -> &'a T {
        x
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
    Arc<str> => &'a str, |x| x;
    Arc<str> => String, |x| x.to_string();
    Arc<str> => Box<str>, |x| x.as_ref().into();
    Arc<str> => std::borrow::Cow<'a, str>, |x| std::borrow::Cow::Borrowed(x);
    Arc<str> => &'a std::path::Path, |x| std::path::Path::new(&**x);
    Arc<str> => std::path::PathBuf, |x| std::path::PathBuf::from(&**x);
    Arc<str> => &'a [u8], |x| x.as_bytes();
    Arc<str> => Vec<u8>, |x| x.as_bytes().to_vec();
    Option<Arc<str>> => Option<&'a str>, |x| x.as_deref();
    Option<Arc<str>> => Option<String>, |x| x.as_ref().map(|t| t.to_string());
    Option<Arc<str>> => Option<&'a std::path::Path>, |x| x.as_deref().map(std::path::Path::new);
    Option<Arc<str>> => Option<std::path::PathBuf>, |x| x.as_deref().map(std::path::PathBuf::from);
}

impl<'a> Pass<'a, Arc<str>> for &'a String {
    type Store = Option<String>;
    #[inline(always)]
    fn pass(x: &'a Arc<str>, s: &'a mut Option<String>) -> &'a String {
        s.insert(x.to_string())
    }
}

impl<'a, T> Pass<'a, Option<T>> for Option<&'a T> {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a Option<T>, _: &'a mut ()) -> Option<&'a T> {
        x.as_ref()
    }
}

macro_rules! pass_dyn {
    ($($t:ty),*) => {$(
        pass! {
            $t => &'a dyn std::fmt::Display, |x| x;
            $t => &'a dyn std::fmt::Debug, |x| x;
        }
    )*};
}

pass_dyn!(u64, u8, u16, u32, i8, i16, i32, i64, f32, f64, Arc<str>);

impl<'a, T: crate::host::value::Foreign + std::fmt::Display> Pass<'a, T> for &'a dyn std::fmt::Display {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a T, _: &'a mut ()) -> &'a dyn std::fmt::Display {
        x
    }
}

impl<'a, T: crate::host::value::Foreign + std::fmt::Debug> Pass<'a, T> for &'a dyn std::fmt::Debug {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a T, _: &'a mut ()) -> &'a dyn std::fmt::Debug {
        x
    }
}

impl<'a, T: std::fmt::Debug> Pass<'a, Option<T>> for &'a dyn std::fmt::Debug {
    type Store = ();
    #[inline(always)]
    fn pass(x: &'a Option<T>, _: &'a mut ()) -> &'a dyn std::fmt::Debug {
        x
    }
}

/// A value parameter of a Rust library function made of the compiled value `x` of an option, or
/// of a result or a library type with type parameters, that holds options, tuples or such library types:
/// built as a whole (`Part`), or as the library type implements it (std's lists: a slice of such
/// elements, which `s`, a temporary of the call's statement, holds).
pub trait Deep<'a, X>: Sized {
    type Store: Default;
    fn deep(x: &'a X, s: &'a mut Self::Store) -> Self;
}

impl<'a, X, A: Part<'a, X>> Deep<'a, X> for A {
    type Store = ();
    #[inline(always)]
    fn deep(x: &'a X, _: &'a mut ()) -> A {
        A::part(x)
    }
}

impl<'a, X, Y, A: Part<'a, X> + 'a, B: Part<'a, Y> + 'a> Deep<'a, Result<X, Y>> for &'a Result<A, B> {
    type Store = Option<Result<A, B>>;
    #[inline(always)]
    fn deep(x: &'a Result<X, Y>, s: &'a mut Option<Result<A, B>>) -> &'a Result<A, B> {
        s.insert(Part::part(x))
    }
}

impl<'a, X: std::fmt::Debug, Y: std::fmt::Debug> Deep<'a, Result<X, Y>> for &'a dyn std::fmt::Debug {
    type Store = ();
    #[inline(always)]
    fn deep(x: &'a Result<X, Y>, _: &'a mut ()) -> &'a dyn std::fmt::Debug {
        x
    }
}

/// A part of a `Deep` value made of the compiled value `x`: a number as it is, a text as `&str`, `String`, `Box<str>`, `Cow<str>`, `&Path`, `PathBuf` or
/// `Arc<str>`, a foreign value held in an `Rc` borrowed, one stored directly copied, and the
/// options, results and tuples of those; a library type implements it for its own types.
pub trait Part<'a, X>: Sized {
    fn part(x: &'a X) -> Self;
}

macro_rules! part {
    ($($from:ty => $to:ty, |$x:ident| $e:expr;)*) => {$(
        impl<'a> Part<'a, $from> for $to {
            #[inline(always)]
            fn part($x: &'a $from) -> $to {
                $e
            }
        }
    )*};
}

macro_rules! part_same {
    ($($t:ty),*) => {$(
        part! { $t => $t, |x| *x; }
    )*};
}

part_same!(u64, u8, u16, u32, i8, i16, i32, i64, f32, f64);

part! {
    Arc<str> => Arc<str>, |x| x.clone();
    Arc<str> => &'a str, |x| x;
    Arc<str> => String, |x| x.to_string();
    Arc<str> => Box<str>, |x| x.as_ref().into();
    Arc<str> => std::borrow::Cow<'a, str>, |x| std::borrow::Cow::Borrowed(x);
    Arc<str> => &'a std::path::Path, |x| std::path::Path::new(&**x);
    Arc<str> => std::path::PathBuf, |x| std::path::PathBuf::from(&**x);
}

impl<'a, T> Part<'a, Rc<T>> for &'a T {
    #[inline(always)]
    fn part(x: &'a Rc<T>) -> &'a T {
        x
    }
}

impl<'a, T: crate::host::value::Foreign + Clone> Part<'a, T> for T {
    #[inline(always)]
    fn part(x: &'a T) -> T {
        x.clone()
    }
}

impl<'a, T: crate::host::value::Foreign> Part<'a, T> for &'a T {
    #[inline(always)]
    fn part(x: &'a T) -> &'a T {
        x
    }
}

impl<'a, X, A: Part<'a, X>> Part<'a, Option<X>> for Option<A> {
    #[inline(always)]
    fn part(x: &'a Option<X>) -> Option<A> {
        x.as_ref().map(A::part)
    }
}

impl<'a, X, Y, A: Part<'a, X>, B: Part<'a, Y>> Part<'a, Result<X, Y>> for Result<A, B> {
    #[inline(always)]
    fn part(x: &'a Result<X, Y>) -> Result<A, B> {
        x.as_ref().map(A::part).map_err(B::part)
    }
}

macro_rules! part_tuples {
    ($(($($x:ident $a:ident $k:tt),*)),*) => {$(
        impl<'a, $($x, $a: Part<'a, $x>),*> Part<'a, ($($x,)*)> for ($($a,)*) {
            #[inline(always)]
            fn part(x: &'a ($($x,)*)) -> ($($a,)*) {
                ($($a::part(&x.$k),)*)
            }
        }
    )*};
}

part_tuples!(
    (X0 A0 0),
    (X0 A0 0, X1 A1 1),
    (X0 A0 0, X1 A1 1, X2 A2 2),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8, X9 A9 9),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8, X9 A9 9, X10 A10 10),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8, X9 A9 9, X10 A10 10, X11 A11 11)
);

/// A value parameter of a host function made of the compiled value `x` of a type that holds a
/// foreign type held in an `Rc` (`ir::holds_rc`): of `Rc<T>`, `&T` borrowed or `T` taken out
/// where `x` holds the only `Rc`, of `Rc<Box<T>>` also `&T` (a `Box<dyn Trait>` as
/// `&dyn Trait`); of `Option<Rc<T>>`, `Option<&T>` or `Option<T>`; of a
/// library's own type that holds one, as the library implements it. Taking a shared one is the error `NAME takes ...`. `s` is a temporary of the call's statement that a
/// reference borrows.
pub trait Given<'a, C>: Sized {
    type Store: Default;
    fn given(x: C, s: &'a mut Self::Store, name: &str) -> Result<Self, Error>;
}

impl<'a, T> Given<'a, Rc<T>> for &'a T {
    type Store = Option<Rc<T>>;
    #[inline(always)]
    fn given(x: Rc<T>, s: &'a mut Option<Rc<T>>, _: &str) -> Result<&'a T, Error> {
        Ok(s.insert(x))
    }
}

impl<'a, T: ?Sized> Given<'a, Rc<Box<T>>> for &'a T {
    type Store = Option<Rc<Box<T>>>;
    #[inline(always)]
    fn given(x: Rc<Box<T>>, s: &'a mut Option<Rc<Box<T>>>, _: &str) -> Result<&'a T, Error> {
        Ok(&**s.insert(x))
    }
}

impl<'a, T> Given<'a, Rc<T>> for T {
    type Store = ();
    #[inline(always)]
    fn given(x: Rc<T>, _: &'a mut (), name: &str) -> Result<T, Error> {
        taken(x, name)
    }
}

impl<'a, T> Given<'a, Option<Rc<T>>> for Option<&'a T> {
    type Store = Option<Rc<T>>;
    #[inline(always)]
    fn given(x: Option<Rc<T>>, s: &'a mut Option<Rc<T>>, _: &str) -> Result<Option<&'a T>, Error> {
        *s = x;
        Ok(s.as_deref())
    }
}

impl<'a, T> Given<'a, Option<Rc<T>>> for Option<T> {
    type Store = ();
    #[inline(always)]
    fn given(x: Option<Rc<T>>, _: &'a mut (), name: &str) -> Result<Option<T>, Error> {
        x.map(|r| taken(r, name)).transpose()
    }
}

/// A Rust value made of the compiled value `x`, owned, which a Rust library function borrows as
/// `&mut` (`@mut`) and `Out` makes a compiled value again after the call: a number as it is,
/// a text as `Arc<str>`, `String` or `PathBuf`, a foreign value held in an `Rc`
/// taken out (the error `NAME takes ...` where it is shared), one stored directly as it is, and
/// the options, results and tuples of those; a library type implements it for its own types (std's
/// lists).
pub trait Owned<C>: Sized {
    fn owned(x: C, name: &str) -> Result<Self, Error>;
}

macro_rules! owned {
    ($($from:ty => $to:ty, |$x:ident| $e:expr;)*) => {$(
        impl Owned<$from> for $to {
            #[inline(always)]
            fn owned($x: $from, _: &str) -> Result<$to, Error> {
                Ok($e)
            }
        }
    )*};
}

owned! {
    i64 => i64, |x| x;
    u64 => u64, |x| x;
    u8 => u8, |x| x;
    u16 => u16, |x| x;
    u32 => u32, |x| x;
    i8 => i8, |x| x;
    i16 => i16, |x| x;
    i32 => i32, |x| x;
    f32 => f32, |x| x;
    f64 => f64, |x| x;
    Arc<str> => Arc<str>, |x| x;
    Arc<str> => String, |x| x.to_string();
    Arc<str> => std::path::PathBuf, |x| std::path::PathBuf::from(&*x);
}

impl<T> Owned<Rc<T>> for T {
    #[inline(always)]
    fn owned(x: Rc<T>, name: &str) -> Result<T, Error> {
        taken(x, name)
    }
}

impl<T: crate::host::value::Foreign + Clone> Owned<T> for T {
    #[inline(always)]
    fn owned(x: T, _: &str) -> Result<T, Error> {
        Ok(x)
    }
}

impl<C, X: Owned<C>> Owned<Option<C>> for Option<X> {
    #[inline(always)]
    fn owned(x: Option<C>, name: &str) -> Result<Option<X>, Error> {
        x.map(|c| X::owned(c, name)).transpose()
    }
}

impl<C, D, X: Owned<C>, Y: Owned<D>> Owned<Result<C, D>> for Result<X, Y> {
    #[inline(always)]
    fn owned(x: Result<C, D>, name: &str) -> Result<Result<X, Y>, Error> {
        Ok(match x {
            Ok(x) => Ok(X::owned(x, name)?),
            Err(e) => Err(Y::owned(e, name)?),
        })
    }
}

macro_rules! owned_tuples {
    ($(($($c:ident $x:ident $k:tt),*)),*) => {$(
        impl<$($c, $x: Owned<$c>),*> Owned<($($c,)*)> for ($($x,)*) {
            #[inline(always)]
            fn owned(c: ($($c,)*), name: &str) -> Result<($($x,)*), Error> {
                Ok(($($x::owned(c.$k, name)?,)*))
            }
        }
    )*};
}

owned_tuples!(
    (C0 X0 0),
    (C0 X0 0, C1 X1 1),
    (C0 X0 0, C1 X1 1, C2 X2 2),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4, C5 X5 5),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4, C5 X5 5, C6 X6 6),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4, C5 X5 5, C6 X6 6, C7 X7 7),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4, C5 X5 5, C6 X6 6, C7 X7 7, C8 X8 8),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4, C5 X5 5, C6 X6 6, C7 X7 7, C8 X8 8, C9 X9 9),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4, C5 X5 5, C6 X6 6, C7 X7 7, C8 X8 8, C9 X9 9, C10 X10 10),
    (C0 X0 0, C1 X1 1, C2 X2 2, C3 X3 3, C4 X4 4, C5 X5 5, C6 X6 6, C7 X7 7, C8 X8 8, C9 X9 9, C10 X10 10, C11 X11 11)
);

#[inline(always)]
fn taken<T>(x: Rc<T>, name: &str) -> Result<T, Error> {
    Rc::try_unwrap(x).map_err(|_| shared(name))
}

#[cold]
#[inline(never)]
fn shared(name: &str) -> Error {
    Error::new(format!("{name} takes its argument, which the program still holds: a value of a type held in an Rc is taken only at its last use"))
}

/// `x == y` by Rust's `PartialEq`: an implementation of `eq` a library declares without code of
/// its own, `(extern @rust tenon_lang::rt::eq (== x:T y:T) num)`.
pub fn eq<T: PartialEq + ?Sized>(x: &T, y: &T) -> i64 {
    (x == y) as i64
}

/// `x` written by Rust's `Display`: an implementation of `show` without code of its own.
pub fn display<T: std::fmt::Display + ?Sized>(x: &T) -> String {
    x.to_string()
}

/// `x` written by Rust's `Debug`: an implementation of `show` without code of its own.
pub fn debug<T: std::fmt::Debug + ?Sized>(x: &T) -> String {
    format!("{x:?}")
}

/// The compiled value of type `T` a host function's result `self` stands for: the same, a text from `String`, `&str`, `Box<str>`, `Cow<str>`
/// or `PathBuf` (lossy), a foreign value into its `Rc`, and the options of those; a library
/// implements it for its own types.
pub trait Back<T> {
    fn back(self) -> T;
}

impl<T> Back<T> for T {
    #[inline(always)]
    fn back(self) -> T {
        self
    }
}

impl<T> Back<Rc<T>> for T {
    #[inline(always)]
    fn back(self) -> Rc<T> {
        Rc::new(self)
    }
}

impl<T> Back<Option<Rc<T>>> for Option<T> {
    #[inline(always)]
    fn back(self) -> Option<Rc<T>> {
        self.map(Rc::new)
    }
}

macro_rules! back {
    ($($from:ty => $to:ty, |$x:ident| $e:expr;)*) => {$(
        impl<'a> Back<$to> for $from {
            #[inline(always)]
            fn back(self) -> $to {
                let $x = self;
                $e
            }
        }
    )*};
}

back! {
    String => Arc<str>, |x| x.into();
    &'a str => Arc<str>, |x| x.into();
    Box<str> => Arc<str>, |x| x.into();
    std::borrow::Cow<'a, str> => Arc<str>, |x| x.as_ref().into();
    std::path::PathBuf => Arc<str>, |x| x.to_string_lossy().as_ref().into();
    Option<String> => Option<Arc<str>>, |x| x.map(Into::into);
    Option<&'a str> => Option<Arc<str>>, |x| x.map(Into::into);
    Option<std::path::PathBuf> => Option<Arc<str>>, |x| x.map(Back::back);
}

/// A value of a library's type with type parameters whose parts of the `K`th one `each` makes a
/// `B` of, in order: a list of the Rust type a typed host function takes or gives from one of the
/// type compiled code holds, and back. A library implements it for its type by value, and for a
/// reference to it, whose parts are references.
pub trait Each<const K: usize, B>: Sized {
    type Part;
    type Of;
    fn each(self, f: impl FnMut(Self::Part) -> B) -> Self::Of;
}

/// A compiled value made of a Rust library function's result `a`: a number as it is, a text of `String`, `&str`, `Box<str>`, `Cow<str>`, `Path`, `PathBuf`
/// (lossy) or `Arc<str>`, a foreign value put in its `Rc` or as it is, a copy of what a
/// reference to one of those (but a value held in an `Rc`) points to, and the options, results and tuples
/// of those; a library type implements it for itself (std's lists).
pub trait Out<A>: Sized {
    fn out(a: A) -> Self;
}

/// `x`, the compiled value of the result of the Rust library function of the `extern` item
/// `name`, which the errors of a build name.
#[inline(always)]
pub fn back_of<T>(name: &str, x: T) -> T {
    let _ = name;
    x
}

/// `x` at the type `T`, which rustc then infers the rest from: an argument of a Rust library
/// function at the type its `@rust T` names, a typed host function's result whose type no
/// argument tells.
#[inline(always)]
pub fn arg_as<T>(x: T) -> T {
    x
}

macro_rules! out {
    ($($from:ty => $to:ty, |$x:ident| $e:expr;)*) => {$(
        impl<'a> Out<$from> for $to {
            #[inline(always)]
            fn out($x: $from) -> $to {
                $e
            }
        }
    )*};
}

macro_rules! out_same {
    ($($t:ty),*) => {$(
        out! { $t => $t, |x| x; &'a $t => $t, |x| *x; }
    )*};
}

out_same!(u64, u8, u16, u32, i8, i16, i32, i64, f32, f64, ());

out! {
    Arc<str> => Arc<str>, |x| x;
    &'a Arc<str> => Arc<str>, |x| x.clone();
    &'a String => Arc<str>, |x| x.as_str().into();
    &'a Box<str> => Arc<str>, |x| x.as_ref().into();
    &'a std::path::Path => Arc<str>, |x| x.to_string_lossy().as_ref().into();
    &'a std::path::PathBuf => Arc<str>, |x| x.to_string_lossy().as_ref().into();
    String => Arc<str>, |x| x.into();
    &'a str => Arc<str>, |x| x.into();
    Box<str> => Arc<str>, |x| x.into();
    std::borrow::Cow<'a, str> => Arc<str>, |x| x.as_ref().into();
    std::path::PathBuf => Arc<str>, |x| x.to_string_lossy().as_ref().into();
}

impl<T> Out<T> for Rc<T> {
    #[inline(always)]
    fn out(a: T) -> Rc<T> {
        Rc::new(a)
    }
}

impl<T> Out<Rc<T>> for Rc<T> {
    #[inline(always)]
    fn out(a: Rc<T>) -> Rc<T> {
        a
    }
}

impl<T: crate::host::value::Foreign + Clone> Out<T> for T {
    #[inline(always)]
    fn out(a: T) -> T {
        a
    }
}

impl<'a, T: crate::host::value::Foreign + Clone> Out<&'a T> for T {
    #[inline(always)]
    fn out(a: &'a T) -> T {
        a.clone()
    }
}

impl<A, X: Out<A>> Out<Option<A>> for Option<X> {
    #[inline(always)]
    fn out(a: Option<A>) -> Option<X> {
        a.map(X::out)
    }
}

impl<A, B, X: Out<A>, Y: Out<B>> Out<Result<A, B>> for Result<X, Y> {
    #[inline(always)]
    fn out(a: Result<A, B>) -> Result<X, Y> {
        a.map(X::out).map_err(Y::out)
    }
}

macro_rules! out_tuples {
    ($(($($x:ident $a:ident $k:tt),*)),*) => {$(
        impl<$($a, $x: Out<$a>),*> Out<($($a,)*)> for ($($x,)*) {
            #[inline(always)]
            fn out(a: ($($a,)*)) -> ($($x,)*) {
                ($($x::out(a.$k),)*)
            }
        }
        impl<'a, $($a, $x: Out<&'a $a>),*> Out<&'a ($($a,)*)> for ($($x,)*) {
            #[inline(always)]
            fn out(a: &'a ($($a,)*)) -> ($($x,)*) {
                ($($x::out(&a.$k),)*)
            }
        }
    )*};
}

out_tuples!(
    (X0 A0 0),
    (X0 A0 0, X1 A1 1),
    (X0 A0 0, X1 A1 1, X2 A2 2),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8, X9 A9 9),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8, X9 A9 9, X10 A10 10),
    (X0 A0 0, X1 A1 1, X2 A2 2, X3 A3 3, X4 A4 4, X5 A5 5, X6 A6 6, X7 A7 7, X8 A8 8, X9 A9 9, X10 A10 10, X11 A11 11)
);

/// The cell of a global variable of compiled code holding a number: the number, and whether
/// the variable holds one, which only hosts read (`Global::word`).
pub struct WordCell {
    value: std::cell::Cell<u64>,
    bound: std::cell::Cell<bool>,
}

impl WordCell {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> WordCell {
        WordCell { value: std::cell::Cell::new(0), bound: std::cell::Cell::new(false) }
    }

    #[inline(always)]
    pub fn get(&self) -> u64 {
        self.value.get()
    }

    #[inline(always)]
    pub fn set(&self, v: u64) {
        self.value.set(v);
        self.bound.set(true);
    }

    /// The number it holds, `None` where it holds none.
    #[inline]
    pub fn held(&self) -> Option<u64> {
        self.bound.get().then(|| self.value.get())
    }

    /// Puts back what `held` gave.
    #[inline]
    pub fn put(&self, v: Option<u64>) {
        self.value.set(v.unwrap_or(0));
        self.bound.set(v.is_some());
    }
}

/// A local of compiled code that a closure run by reference shares: empty only from a read that
/// takes its value out to the assignment after it (`ir::Stmt::take`), which nothing reads between.
pub struct Shared<T>(std::cell::RefCell<Option<T>>);

impl<T> Shared<T> {
    #[inline(always)]
    pub fn new(v: T) -> Shared<T> {
        Shared(std::cell::RefCell::new(Some(v)))
    }

    #[inline(always)]
    pub fn borrow(&self) -> std::cell::Ref<'_, T> {
        std::cell::Ref::map(self.0.borrow(), |v| v.as_ref().expect("internal error: a shared local read while taken out"))
    }

    #[inline(always)]
    pub fn set(&self, v: T) {
        *self.0.borrow_mut() = Some(v);
    }

    #[inline(always)]
    pub fn take(&self) -> T {
        self.0.borrow_mut().take().expect("internal error: a shared local taken out twice")
    }

    #[inline(always)]
    pub fn into_inner(self) -> T {
        self.0.into_inner().expect("internal error: a shared local read while taken out")
    }
}

/// The global variable `i` of compiled code holding a number in the cell `cell`, as hosts
/// read it (`Start::global`).
pub const fn global(i: usize, cell: &'static std::thread::LocalKey<WordCell>) -> crate::host::registry::Global {
    crate::host::registry::Global::compiled(i, cell)
}

/// The global variable `i` of compiled code of any type without function values, read as a
/// value by `read` and bound to one by `bind` (`Start::global`); `handed` is set once a host
/// holds it.
pub const fn global_value(i: usize, read: fn() -> crate::interp::eval::Value, bind: fn(crate::interp::eval::Value), handed: &'static std::sync::atomic::AtomicBool) -> crate::host::registry::Global {
    crate::host::registry::Global::compiled_value(i, read, bind, handed)
}

/// A compiled value as a run in process holds it, and back: what `Global` reads and
/// binds of a global variable of compiled code.
pub trait Conv: Sized {
    fn value(&self) -> crate::interp::eval::Value;
    fn of(v: &crate::interp::eval::Value) -> Self;
    /// `of` a value a call is given (`Taken`), `only` where nothing but the call holds what
    /// holds it: a foreign value held in an `Rc` nothing else holds is moved out, so a host
    /// function taking it gets the only `Rc`.
    #[inline]
    fn of_taken(v: &crate::interp::eval::Value, only: bool) -> Self {
        let _ = only;
        Self::of(v)
    }
}

/// A value parameter of an `extern` item's host function given the argument's value as the call
/// holds it, the parameter taken (ownership moves the argument's last use in), so
/// `Conv::of_taken` may move out what nothing else holds: an argument before the last is in the
/// call's own values, the last is the call's where given owned.
pub struct Taken<'a>(&'a crate::interp::eval::Value, bool);

impl crate::host::rep::Arg for Taken<'static> {
    type Of<'a> = Taken<'a>;
    fn arg(v: &crate::interp::eval::Value) -> Taken<'_> {
        Taken(v, true)
    }
    fn last<'x, 's: 'x>(l: crate::interp::eval::Last<'s>, keep: &'x mut Option<crate::interp::eval::Value>) -> Taken<'x> {
        match l {
            crate::interp::eval::Last::Ref(v) => Taken(v, false),
            crate::interp::eval::Last::Own(v) => Taken(keep.insert(v), true),
        }
    }
    fn shape() -> crate::host::rep::Shape {
        crate::host::rep::Shape::Any
    }
}

impl Taken<'_> {
    /// The compiled value of type `T` it holds.
    #[inline]
    pub fn of<T: Conv>(&self) -> T {
        T::of_taken(self.0, self.1)
    }
}

impl Conv for f64 {
    fn value(&self) -> crate::interp::eval::Value {
        crate::interp::eval::Value::Float(*self)
    }
    fn of(v: &crate::interp::eval::Value) -> f64 {
        <f64 as crate::host::rep::Rep>::from_value(v)
    }
}

impl Conv for f32 {
    fn value(&self) -> crate::interp::eval::Value {
        crate::host::rep::Rep::into_value(*self)
    }
    fn of(v: &crate::interp::eval::Value) -> f32 {
        crate::host::rep::Rep::from_value(v)
    }
}

macro_rules! word_convs {
    ($($t:ty),*) => {$(
        impl Conv for $t {
            fn value(&self) -> crate::interp::eval::Value {
                crate::interp::eval::Value::Word(Word::word(*self))
            }
            fn of(v: &crate::interp::eval::Value) -> $t {
                Word::from_word(crate::host::rep::word(v))
            }
        }
    )*};
}

word_convs!(u64, u8, u16, u32, i8, i16, i32, i64);

impl Conv for Arc<str> {
    fn value(&self) -> crate::interp::eval::Value {
        crate::interp::eval::Value::Str(Rc::new(self.clone()))
    }
    fn of(v: &crate::interp::eval::Value) -> Arc<str> {
        <Arc<str> as crate::host::rep::Rep>::from_value(v)
    }
}

impl Conv for () {
    fn value(&self) -> crate::interp::eval::Value {
        crate::interp::eval::Value::Nothing
    }
    fn of(_: &crate::interp::eval::Value) {}
}

impl<T: crate::host::value::Foreign + Clone> Conv for T {
    fn value(&self) -> crate::interp::eval::Value {
        crate::host::rep::Rep::into_value(self.clone())
    }
    fn of(v: &crate::interp::eval::Value) -> T {
        crate::host::rep::Rep::from_value(v)
    }
}

impl<T: Conv> Conv for Option<T> {
    fn value(&self) -> crate::interp::eval::Value {
        crate::interp::eval::Value::opt(self.as_ref().map(Conv::value))
    }
    fn of(v: &crate::interp::eval::Value) -> Option<T> {
        v.as_some().map(T::of)
    }
    fn of_taken(v: &crate::interp::eval::Value, only: bool) -> Option<T> {
        let only = only && matches!(v, crate::interp::eval::Value::Sum(_, Some(x)) if Rc::strong_count(x) == 1);
        v.as_some().map(|x| T::of_taken(x, only))
    }
}

impl<T: Conv, E: Conv> Conv for Result<T, E> {
    fn value(&self) -> crate::interp::eval::Value {
        match self {
            Ok(x) => crate::interp::eval::Value::ok(x.value()),
            Err(e) => crate::interp::eval::Value::err(e.value()),
        }
    }
    fn of(v: &crate::interp::eval::Value) -> Result<T, E> {
        v.as_result().map(T::of).map_err(E::of)
    }
    fn of_taken(v: &crate::interp::eval::Value, only: bool) -> Result<T, E> {
        let only = only && matches!(v, crate::interp::eval::Value::Sum(_, Some(x)) if Rc::strong_count(x) == 1);
        v.as_result().map(|x| T::of_taken(x, only)).map_err(|e| E::of_taken(e, only))
    }
}

/// A value of a library's foreign type that compiled code holds in an `Rc` (`ir::in_rc`), as a
/// run in process holds it: the same `Rc` in an `Obj`, moved out by a call given the only `Obj`
/// (`Conv::of_taken`), which leaves it empty. Registered by code `tenonc` writes for a library
/// declared by its source alone.
pub struct Held<T>(std::cell::RefCell<Option<Rc<T>>>);

/// The wrapper of a held type's `show`.
pub type HeldShow = fn(&crate::interp::eval::Value) -> Result<crate::interp::eval::Value, Error>;

/// The wrapper of a held type's `==`.
pub type HeldEq = fn(&crate::interp::eval::Value, &crate::interp::eval::Value) -> Result<crate::interp::eval::Value, Error>;

/// What a library's source says of a type whose values are `Held`, registered by the code
/// `tenonc` writes (`held`): its name, and the code of its `show` and `==` where the source
/// implements them, which `Obj::show` and `Obj::same` run (Python's `str` and `==`).
#[derive(Clone, Copy)]
pub struct HeldType {
    pub name: &'static str,
    pub show: Option<HeldShow>,
    pub eq: Option<HeldEq>,
}

static HELD_TYPES: std::sync::LazyLock<std::sync::RwLock<std::collections::HashMap<std::any::TypeId, HeldType>>> = std::sync::LazyLock::new(Default::default);

/// Registers what the values of `Held<T>` are (`HeldType`).
pub fn held<T: 'static>(t: HeldType) {
    HELD_TYPES.write().unwrap_or_else(|e| e.into_inner()).insert(std::any::TypeId::of::<T>(), t);
}

fn held_type<T: 'static>() -> Option<HeldType> {
    HELD_TYPES.read().unwrap_or_else(|e| e.into_inner()).get(&std::any::TypeId::of::<T>()).copied()
}

impl<T: 'static> crate::host::value::Foreign for Held<T> {
    const NAME: &'static str = "a library's value";
    fn same(&self, o: &Held<T>) -> bool {
        let (a, b) = (self.0.borrow().clone(), o.0.borrow().clone());
        let (Some(a), Some(b)) = (a, b) else { return false };
        Rc::ptr_eq(&a, &b)
            || held_type::<T>().and_then(|h| h.eq).is_some_and(|eq| matches!(eq(&a.value(), &b.value()), Ok(crate::interp::eval::Value::Word(n)) if n != 0))
    }
    fn show(&self) -> String {
        let held = self.0.borrow().clone();
        let h = held_type::<T>();
        match (h.and_then(|h| h.show), held) {
            (Some(show), Some(rc)) => match show(&rc.value()) {
                Ok(crate::interp::eval::Value::Str(s)) => s.to_string(),
                Ok(_) => unreachable!("show gives a text, which the check gives"),
                Err(e) => e.to_string(),
            },
            _ => self.type_name().into(),
        }
    }
    fn type_name(&self) -> &'static str {
        held_type::<T>().map_or(Self::NAME, |h| h.name)
    }
}

impl<T: 'static> Conv for Rc<T> {
    fn value(&self) -> crate::interp::eval::Value {
        crate::interp::eval::Value::Obj(crate::host::value::Obj::new(Held(std::cell::RefCell::new(Some(self.clone())))))
    }
    fn of(v: &crate::interp::eval::Value) -> Rc<T> {
        Self::of_taken(v, false)
    }
    fn of_taken(v: &crate::interp::eval::Value, only: bool) -> Rc<T> {
        let held = <Held<T> as crate::host::rep::RepRef>::from_ref(v);
        let only = only && matches!(v, crate::interp::eval::Value::Obj(o) if o.only());
        let mut inner = held.0.borrow_mut();
        let rc = match only {
            true => inner.take(),
            false => inner.clone(),
        };
        rc.expect("a value no call has moved out, which ownership gives")
    }
}

/// What the Rust type `T` of the foreign type of full name `name` declared with the carrier
/// `word` implements: a constant of generated code checks it, whose errors a build names the
/// type by (`tenonc`).
pub const fn declared_word<T: Word + Copy + 'static>(name: &str) {
    let _ = name;
}

/// `declared_word` for the carrier `float`.
pub const fn declared_float<T: Float + Copy + 'static>(name: &str) {
    let _ = name;
}

/// `declared_word` for the carrier `str`.
pub const fn declared_str<T: Clone + for<'a> From<&'a str> + 'static>(name: &str) {
    let _ = name;
}

/// `declared_word` for the carrier `obj` with `@clone`.
pub const fn declared_clone<T: crate::host::value::Foreign + Clone>(name: &str) {
    let _ = name;
}

/// `declared_word` for the carrier `obj` without `@clone`.
pub const fn declared_obj<T: 'static>(name: &str) {
    let _ = name;
}

/// Checks that `T::NAME`, the name of the values of `T` in process, is that of the foreign type
/// `name` of `module`, or its full name.
#[track_caller]
pub const fn declared_name<T: crate::host::value::Foreign>(module: &str, name: &str) {
    const fn ends(s: &[u8], end: &[u8]) -> bool {
        let mut k = 0;
        while k < end.len() {
            if s.len() < end.len() || s[s.len() - end.len() + k] != end[k] {
                return false;
            }
            k += 1;
        }
        true
    }
    let (n, m) = (T::NAME.as_bytes(), module.as_bytes());
    let full = n.len() == m.len() + 1 + name.len() && ends(n, name.as_bytes()) && n[m.len()] == b'.' && ends(n.split_at(m.len()).0, m);
    if !full && (n.len() != name.len() || !ends(n, name.as_bytes())) {
        panic!("{}", T::NAME);
    }
}

impl<T: Conv> Conv for Carried<T> {
    fn value(&self) -> crate::interp::eval::Value {
        if stack_low() {
            return on_new_stack(|| self.value());
        }
        (**self).value()
    }
    fn of(v: &crate::interp::eval::Value) -> Carried<T> {
        if stack_low() {
            return on_new_stack(|| Carried::of(v));
        }
        Carried::new(T::of(v))
    }
}

macro_rules! conv_tuples {
    ($(($($a:ident $k:tt),*)),*) => {$(
        impl<$($a: Conv),*> Conv for ($($a,)*) {
            fn value(&self) -> crate::interp::eval::Value {
                crate::interp::eval::Value::Tuple(Rc::new([$(self.$k.value()),*].into()))
            }
            fn of(v: &crate::interp::eval::Value) -> Self {
                match v {
                    crate::interp::eval::Value::Tuple(vs) => ($($a::of(&vs[$k]),)*),
                    _ => unreachable!("a tuple, which the check gives"),
                }
            }
            fn of_taken(v: &crate::interp::eval::Value, only: bool) -> Self {
                match v {
                    crate::interp::eval::Value::Tuple(vs) => {
                        let only = only && Rc::strong_count(vs) == 1;
                        ($($a::of_taken(&vs[$k], only),)*)
                    }
                    _ => unreachable!("a tuple, which the check gives"),
                }
            }
        }

        impl<$($a: Conv),*> Positions for ($($a,)*) {
            const N: usize = [$(stringify!($k)),*].len();
            fn values(&self, out: &mut Vec<crate::interp::eval::Value>) {
                $(out.push(self.$k.value());)*
            }
            fn read(vs: &[crate::interp::eval::Value], only: bool) -> Self {
                ($($a::of_taken(&vs[$k], only),)*)
            }
        }

        impl<$($a: std::fmt::Debug),*> Fields for ($($a,)*) {
            fn fields(&self, d: &mut std::fmt::DebugTuple) {
                $(d.field(&self.$k);)*
            }
        }
    )*};
}

conv_tuples!(
    (A0 0),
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

/// The Rust type of a tuple type of more than 12 positions: its groups of 12 (the last of 1 to 12),
/// the first half of them in `H` and the rest in `T`, each a Rust tuple where it is one group, else
/// a `Long` again. It compares, orders, hashes and is written as one tuple of all the positions.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Long<H, T>(pub H, pub T);

impl<H: Same, T: Same> Same for Long<H, T> {
    fn same(&self, o: &Self) -> bool {
        self.0.same(&o.0) && self.1.same(&o.1)
    }
}

impl<'a, X, Y, H: Part<'a, X>, T: Part<'a, Y>> Part<'a, Long<X, Y>> for Long<H, T> {
    #[inline(always)]
    fn part(x: &'a Long<X, Y>) -> Long<H, T> {
        Long(H::part(&x.0), T::part(&x.1))
    }
}

impl<C, D, H: Owned<C>, T: Owned<D>> Owned<Long<C, D>> for Long<H, T> {
    #[inline(always)]
    fn owned(c: Long<C, D>, name: &str) -> Result<Long<H, T>, Error> {
        Ok(Long(H::owned(c.0, name)?, T::owned(c.1, name)?))
    }
}

impl<A, B, H: Out<A>, T: Out<B>> Out<Long<A, B>> for Long<H, T> {
    #[inline(always)]
    fn out(a: Long<A, B>) -> Long<H, T> {
        Long(H::out(a.0), T::out(a.1))
    }
}

impl<'a, A, B, H: Out<&'a A>, T: Out<&'a B>> Out<&'a Long<A, B>> for Long<H, T> {
    #[inline(always)]
    fn out(a: &'a Long<A, B>) -> Long<H, T> {
        Long(H::out(&a.0), T::out(&a.1))
    }
}

/// What a compiled type is made of, for the conversions of one that holds a Rust type of a library's own
/// carried by `word`, `float` or `str`, for which `Part`, `Owned` and `Out` are not implemented and
/// the code `tenonc` writes may not implement them: `Carrying<T>` for such a type, `AsIs<T>` for a
/// type they convert, and the options, results, tuples and library types with type parameters of those
/// (std's lists and maps), no value of which is ever made. `Held` is the compiled type.
pub trait Form {
    type Held;
}

/// A compiled type `T` that `Part`, `Owned` and `Out` convert (`Form`).
pub struct AsIs<T>(std::marker::PhantomData<T>);

/// A Rust type `T` of a library's own carried by `word`, `float` or `str` (`Form`).
pub struct Carrying<T>(std::marker::PhantomData<T>);

/// The text that the error of a `Result` a library function gives is declared as (`Form`): what `Display` writes of
/// the error, or the text a path is.
pub struct Shown;

/// A type `T` held in an `Rc`, borrowed or taken out (`Gives`).
pub struct InRc<T>(std::marker::PhantomData<T>);

/// A value of the form `F` beside an `InRc`, made of a reference to it (`Makes`).
pub struct Beside<F>(std::marker::PhantomData<F>);

/// `Given` of a result that holds a type held in an `Rc`, by the form, as `Makes`.
pub trait Gives<'a, A>: Form {
    type Store: Default;
    fn give(x: Self::Held, s: &'a mut Self::Store, name: &str) -> Result<A, Error>;
}

impl<'a, T: 'a> Gives<'a, &'a T> for InRc<T> {
    type Store = Option<Rc<T>>;
    #[inline(always)]
    fn give(x: Rc<T>, s: &'a mut Option<Rc<T>>, _: &str) -> Result<&'a T, Error> {
        Ok(s.insert(x))
    }
}

impl<'a, T> Gives<'a, T> for InRc<T> {
    type Store = ();
    #[inline(always)]
    fn give(x: Rc<T>, _: &'a mut (), name: &str) -> Result<T, Error> {
        taken(x, name)
    }
}

impl<'a, A, F: Makes<'a, A>> Gives<'a, A> for Beside<F>
where
    F::Held: 'a,
{
    type Store = Option<F::Held>;
    #[inline(always)]
    fn give(x: F::Held, s: &'a mut Option<F::Held>, _: &str) -> Result<A, Error> {
        Ok(F::make(s.insert(x)))
    }
}

impl<'a, A, B, F: Gives<'a, A>, G: Gives<'a, B>> Gives<'a, Result<A, B>> for Result<F, G> {
    type Store = (F::Store, G::Store);
    #[inline(always)]
    fn give(x: Result<F::Held, G::Held>, s: &'a mut Self::Store, name: &str) -> Result<Result<A, B>, Error> {
        Ok(match x {
            Ok(x) => Ok(F::give(x, &mut s.0, name)?),
            Err(e) => Err(G::give(e, &mut s.1, name)?),
        })
    }
}

impl<'a, A: 'a, B: 'a, F: Gives<'a, A>, G: Gives<'a, B>> Gives<'a, &'a Result<A, B>> for Result<F, G> {
    type Store = (F::Store, G::Store, Option<Result<A, B>>);
    #[inline(always)]
    fn give(x: Result<F::Held, G::Held>, s: &'a mut Self::Store, name: &str) -> Result<&'a Result<A, B>, Error> {
        let made = match x {
            Ok(x) => Ok(F::give(x, &mut s.0, name)?),
            Err(e) => Err(G::give(e, &mut s.1, name)?),
        };
        Ok(s.2.insert(made))
    }
}

/// `Part` of a value of the form `F`; of a carried one the value copied, or a reference to it.
pub trait FormPart<'a, F: Form>: Sized {
    fn part_of(x: &'a F::Held) -> Self;
}

/// `Deep` of a value of the form `F`.
pub trait FormDeep<'a, F: Form>: Sized {
    type Store: Default;
    fn deep_of(x: &'a F::Held, s: &'a mut Self::Store) -> Self;
}

/// `Owned` of a value of the form `F`.
pub trait FormOwned<F: Form>: Sized {
    fn owned_of(x: F::Held, name: &str) -> Result<Self, Error>;
}

/// `Out` giving a value of this form; `M` tells apart the ways `Shown` makes a text.
pub trait FormOut<A, M = ()>: Form {
    fn out_of(a: A) -> Self::Held;
}

/// A Rust library function's result or what it gives a Rust closure, `held` the compiled value of
/// the form `F` made of it: by `Out` where the compiled type has it (`ByOut`, found by value), as of
/// a library that implements it for its type, else by `FormOut` (`ByForm`, found by `&mut`).
pub struct Formed<F, A>(Option<A>, std::marker::PhantomData<F>);

#[inline(always)]
pub fn formed<F: Form, A>(a: A) -> Formed<F, A> {
    Formed(Some(a), std::marker::PhantomData)
}

pub trait ByOut {
    type Held;
    fn held(self) -> Self::Held;
}

impl<F: Form, A> ByOut for Formed<F, A>
where
    F::Held: Out<A>,
{
    type Held = F::Held;
    #[inline(always)]
    fn held(self) -> F::Held {
        Out::out(self.0.unwrap())
    }
}

pub trait ByForm<F: Form, A> {
    fn held<M>(self) -> F::Held
    where
        F: FormOut<A, M>;
}

impl<F: Form, A> ByForm<F, A> for &mut Formed<F, A> {
    #[inline(always)]
    fn held<M>(self) -> F::Held
    where
        F: FormOut<A, M>,
    {
        F::out_of(self.0.take().unwrap())
    }
}

impl<T> Form for AsIs<T> {
    type Held = T;
}

impl<T> Form for Carrying<T> {
    type Held = T;
}

impl<F: Form> Form for Option<F> {
    type Held = Option<F::Held>;
}

impl<F: Form, G: Form> Form for Result<F, G> {
    type Held = Result<F::Held, G::Held>;
}

impl Form for Shown {
    type Held = Arc<str>;
}

impl<T> Form for InRc<T> {
    type Held = Rc<T>;
}

impl<F: Form> Form for Beside<F> {
    type Held = F::Held;
}

impl<F: Form, G: Form> Form for Long<F, G> {
    type Held = Long<F::Held, G::Held>;
}

impl<'a, X: 'a, A: Part<'a, X>> FormPart<'a, AsIs<X>> for A {
    #[inline(always)]
    fn part_of(x: &'a X) -> A {
        A::part(x)
    }
}

impl<'a, T: Clone + 'a> FormPart<'a, Carrying<T>> for T {
    #[inline(always)]
    fn part_of(x: &'a T) -> T {
        x.clone()
    }
}

impl<'a, T> FormPart<'a, Carrying<T>> for &'a T {
    #[inline(always)]
    fn part_of(x: &'a T) -> &'a T {
        x
    }
}

impl<'a, F: Form, A: FormPart<'a, F>> FormPart<'a, Option<F>> for Option<A>
where
    F::Held: 'a,
{
    #[inline(always)]
    fn part_of(x: &'a Option<F::Held>) -> Option<A> {
        x.as_ref().map(A::part_of)
    }
}

impl<'a, F: Form, G: Form, A: FormPart<'a, F>, B: FormPart<'a, G>> FormPart<'a, Result<F, G>> for Result<A, B>
where
    F::Held: 'a,
    G::Held: 'a,
{
    #[inline(always)]
    fn part_of(x: &'a Result<F::Held, G::Held>) -> Result<A, B> {
        x.as_ref().map(A::part_of).map_err(B::part_of)
    }
}

impl<'a, F: Form, G: Form, A: FormPart<'a, F> + 'a, B: FormPart<'a, G> + 'a> FormDeep<'a, Result<F, G>> for &'a Result<A, B>
where
    F::Held: 'a,
    G::Held: 'a,
{
    type Store = Option<Result<A, B>>;
    #[inline(always)]
    fn deep_of(x: &'a Result<F::Held, G::Held>, s: &'a mut Option<Result<A, B>>) -> &'a Result<A, B> {
        s.insert(FormPart::<Result<F, G>>::part_of(x))
    }
}

impl<'a, F: Form, G: Form, H: FormPart<'a, F>, T: FormPart<'a, G>> FormPart<'a, Long<F, G>> for Long<H, T>
where
    F::Held: 'a,
    G::Held: 'a,
{
    #[inline(always)]
    fn part_of(x: &'a Long<F::Held, G::Held>) -> Long<H, T> {
        Long(H::part_of(&x.0), T::part_of(&x.1))
    }
}

impl<'a, F: Form, A: FormPart<'a, F>> FormDeep<'a, F> for A {
    type Store = ();
    #[inline(always)]
    fn deep_of(x: &'a F::Held, _: &'a mut ()) -> A {
        A::part_of(x)
    }
}

impl<X, A: Owned<X>> FormOwned<AsIs<X>> for A {
    #[inline(always)]
    fn owned_of(x: X, name: &str) -> Result<A, Error> {
        A::owned(x, name)
    }
}

impl<T> FormOwned<Carrying<T>> for T {
    #[inline(always)]
    fn owned_of(x: T, _: &str) -> Result<T, Error> {
        Ok(x)
    }
}

impl<F: Form, A: FormOwned<F>> FormOwned<Option<F>> for Option<A> {
    #[inline(always)]
    fn owned_of(x: Option<F::Held>, name: &str) -> Result<Option<A>, Error> {
        x.map(|x| A::owned_of(x, name)).transpose()
    }
}

impl<F: Form, G: Form, A: FormOwned<F>, B: FormOwned<G>> FormOwned<Result<F, G>> for Result<A, B> {
    #[inline(always)]
    fn owned_of(x: Result<F::Held, G::Held>, name: &str) -> Result<Result<A, B>, Error> {
        Ok(match x {
            Ok(x) => Ok(A::owned_of(x, name)?),
            Err(e) => Err(B::owned_of(e, name)?),
        })
    }
}

impl<F: Form, G: Form, H: FormOwned<F>, T: FormOwned<G>> FormOwned<Long<F, G>> for Long<H, T> {
    #[inline(always)]
    fn owned_of(x: Long<F::Held, G::Held>, name: &str) -> Result<Long<H, T>, Error> {
        Ok(Long(H::owned_of(x.0, name)?, T::owned_of(x.1, name)?))
    }
}

impl<A, X: Out<A>> FormOut<A> for AsIs<X> {
    #[inline(always)]
    fn out_of(a: A) -> X {
        X::out(a)
    }
}

impl<T> FormOut<T> for Carrying<T> {
    #[inline(always)]
    fn out_of(a: T) -> T {
        a
    }
}

impl<'a, T: Clone> FormOut<&'a T> for Carrying<T> {
    #[inline(always)]
    fn out_of(a: &'a T) -> T {
        a.clone()
    }
}

pub struct ByDisplay;
pub struct ByPath;

impl<E: std::fmt::Display> FormOut<E, ByDisplay> for Shown {
    #[inline(always)]
    fn out_of(e: E) -> Arc<str> {
        shown(&e)
    }
}

macro_rules! shown_paths {
    ($($t:ty),*) => {$(
        impl<'a> FormOut<$t, ByPath> for Shown {
            #[inline(always)]
            fn out_of(e: $t) -> Arc<str> {
                Out::out(e)
            }
        }
    )*};
}

shown_paths!(std::path::PathBuf, &'a std::path::PathBuf, &'a std::path::Path);

#[cold]
#[inline(never)]
fn shown(e: &dyn std::fmt::Display) -> Arc<str> {
    e.to_string().into()
}

impl<A, B, M, N, F: FormOut<A, M>, G: FormOut<B, N>> FormOut<Result<A, B>, (M, N)> for Result<F, G> {
    #[inline(always)]
    fn out_of(a: Result<A, B>) -> Result<F::Held, G::Held> {
        a.map(F::out_of).map_err(G::out_of)
    }
}

impl<A, M, F: FormOut<A, M>> FormOut<Option<A>, M> for Option<F> {
    #[inline(always)]
    fn out_of(a: Option<A>) -> Option<F::Held> {
        a.map(F::out_of)
    }
}

impl<A, B, M, N, F: FormOut<A, M>, G: FormOut<B, N>> FormOut<Long<A, B>, (M, N)> for Long<F, G> {
    #[inline(always)]
    fn out_of(a: Long<A, B>) -> Long<F::Held, G::Held> {
        Long(F::out_of(a.0), G::out_of(a.1))
    }
}

impl<'a, A, B, M, N, F: FormOut<&'a A, M>, G: FormOut<&'a B, N>> FormOut<&'a Long<A, B>, (M, N)> for Long<F, G> {
    #[inline(always)]
    fn out_of(a: &'a Long<A, B>) -> Long<F::Held, G::Held> {
        Long(F::out_of(&a.0), G::out_of(&a.1))
    }
}

macro_rules! form_tuples {
    ($(($($f:ident $a:ident $m:ident $k:tt),*)),*) => {$(
        impl<$($f: Form),*> Form for ($($f,)*) {
            type Held = ($($f::Held,)*);
        }
        impl<'a, $($f: Form, $a: FormPart<'a, $f>),*> FormPart<'a, ($($f,)*)> for ($($a,)*)
        where
            $($f::Held: 'a),*
        {
            #[inline(always)]
            fn part_of(x: &'a ($($f::Held,)*)) -> ($($a,)*) {
                ($($a::part_of(&x.$k),)*)
            }
        }
        impl<$($f: Form, $a: FormOwned<$f>),*> FormOwned<($($f,)*)> for ($($a,)*) {
            #[inline(always)]
            fn owned_of(x: ($($f::Held,)*), name: &str) -> Result<($($a,)*), Error> {
                Ok(($($a::owned_of(x.$k, name)?,)*))
            }
        }
        impl<$($a, $m, $f: FormOut<$a, $m>),*> FormOut<($($a,)*), ($($m,)*)> for ($($f,)*) {
            #[inline(always)]
            fn out_of(a: ($($a,)*)) -> ($($f::Held,)*) {
                ($($f::out_of(a.$k),)*)
            }
        }
        impl<'a, $($a, $m, $f: FormOut<&'a $a, $m>),*> FormOut<&'a ($($a,)*), ($($m,)*)> for ($($f,)*) {
            #[inline(always)]
            fn out_of(a: &'a ($($a,)*)) -> ($($f::Held,)*) {
                ($($f::out_of(&a.$k),)*)
            }
        }
    )*};
}

form_tuples!(
    (F0 A0 M0 0),
    (F0 A0 M0 0, F1 A1 M1 1),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4, F5 A5 M5 5),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4, F5 A5 M5 5, F6 A6 M6 6),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4, F5 A5 M5 5, F6 A6 M6 6, F7 A7 M7 7),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4, F5 A5 M5 5, F6 A6 M6 6, F7 A7 M7 7, F8 A8 M8 8),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4, F5 A5 M5 5, F6 A6 M6 6, F7 A7 M7 7, F8 A8 M8 8, F9 A9 M9 9),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4, F5 A5 M5 5, F6 A6 M6 6, F7 A7 M7 7, F8 A8 M8 8, F9 A9 M9 9, F10 A10 M10 10),
    (F0 A0 M0 0, F1 A1 M1 1, F2 A2 M2 2, F3 A3 M3 3, F4 A4 M4 4, F5 A5 M5 5, F6 A6 M6 6, F7 A7 M7 7, F8 A8 M8 8, F9 A9 M9 9, F10 A10 M10 10, F11 A11 M11 11)
);

/// The positions of a compiled tuple among those of the tuple it is part of (`Long`).
pub trait Positions: Sized {
    /// How many positions it holds.
    const N: usize;
    fn values(&self, out: &mut Vec<crate::interp::eval::Value>);
    /// The positions from the first of `vs` on, `only` as `Conv::of_taken`.
    fn read(vs: &[crate::interp::eval::Value], only: bool) -> Self;
}

impl<H: Positions, T: Positions> Positions for Long<H, T> {
    const N: usize = H::N + T::N;
    fn values(&self, out: &mut Vec<crate::interp::eval::Value>) {
        self.0.values(out);
        self.1.values(out);
    }
    fn read(vs: &[crate::interp::eval::Value], only: bool) -> Self {
        Long(H::read(vs, only), T::read(&vs[H::N..], only))
    }
}

impl<H: Positions, T: Positions> Conv for Long<H, T> {
    fn value(&self) -> crate::interp::eval::Value {
        let mut vs = Vec::new();
        self.values(&mut vs);
        crate::interp::eval::Value::Tuple(Rc::new(vs.into()))
    }
    fn of(v: &crate::interp::eval::Value) -> Self {
        Self::of_taken(v, false)
    }
    fn of_taken(v: &crate::interp::eval::Value, only: bool) -> Self {
        match v {
            crate::interp::eval::Value::Tuple(vs) => Self::read(vs, only && Rc::strong_count(vs) == 1),
            _ => unreachable!("a tuple, which the check gives"),
        }
    }
}

/// The positions of a tuple written by `Debug` among those of the tuple it is part of (`Long`).
pub trait Fields {
    fn fields(&self, d: &mut std::fmt::DebugTuple);
}

impl<H: Fields, T: Fields> Fields for Long<H, T> {
    fn fields(&self, d: &mut std::fmt::DebugTuple) {
        self.0.fields(d);
        self.1.fields(d);
    }
}

impl<H: Fields, T: Fields> std::fmt::Debug for Long<H, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut d = f.debug_tuple("");
        self.fields(&mut d);
        d.finish()
    }
}

/// What a value of a compiled sum carries, shared: dropped on a new stack where this one runs
/// low, so no depth of nesting of a value overflows it.
pub struct Carried<T>(Option<Rc<T>>);

impl<T> Carried<T> {
    pub fn new(t: T) -> Carried<T> {
        Carried(Some(Rc::new(t)))
    }

    /// What it carries, taken where no other value shares it, else a copy.
    pub fn into_inner(mut self) -> T
    where
        T: Clone,
    {
        Rc::unwrap_or_clone(self.0.take().expect("a carried value is dropped only once"))
    }

    /// It with what `f` writes in what it carries: itself where no other value shares it, else a copy.
    pub fn changed(mut self, f: impl FnOnce(&mut T)) -> Carried<T>
    where
        T: Clone,
    {
        f(Rc::make_mut(self.0.as_mut().expect("a carried value is dropped only once")));
        self
    }

    /// One that carries `t`: itself where no other value shares it.
    pub fn put(mut self, t: T) -> Carried<T> {
        match self.alone() {
            Some(at) => {
                *at = t;
                self
            }
            None => Carried::new(t),
        }
    }

    /// One that carries `u`: in the memory of this one where no other value shares it and `U` has the size
    /// and alignment of `T`, else new.
    #[inline]
    #[allow(unsafe_code)]
    pub fn put_as<U>(mut self, u: U) -> Carried<U> {
        if size_of::<T>() == size_of::<U>() && align_of::<T>() == align_of::<U>() {
            let mut rc = self.0.take().expect("a carried value is dropped only once");
            if Rc::get_mut(&mut rc).is_some() {
                let at = Rc::into_raw(rc).cast_mut();
                // SAFETY: `get_mut` gave no other `Rc` or `Weak`, so the `T` is dropped once by its only owner, and `Rc::from_raw` takes an `Rc<T>`'s pointer as an `Rc<U>`'s of the same size and alignment.
                unsafe {
                    std::ptr::drop_in_place(at);
                    let at = at.cast::<U>();
                    at.write(u);
                    return Carried(Some(Rc::from_raw(at)));
                }
            }
            self.0 = Some(rc);
        }
        Carried::new(u)
    }

    /// A copy of it with what `f` writes in what it carries.
    #[inline(always)]
    pub fn copied(&self, f: impl FnOnce(&mut T)) -> Carried<T>
    where
        T: Clone,
    {
        let mut t = T::clone(self);
        f(&mut t);
        Carried::new(t)
    }

    /// What it carries where no other value shares it.
    pub fn alone(&mut self) -> Option<&mut T> {
        self.0.as_mut().and_then(Rc::get_mut)
    }

    /// One that carries nothing, left in a place a value is moved out of until another is put there;
    /// only dropped.
    pub fn empty() -> Carried<T> {
        Carried(None)
    }
}

impl<T> Clone for Carried<T> {
    fn clone(&self) -> Carried<T> {
        Carried(self.0.clone())
    }
}

impl<T> std::ops::Deref for Carried<T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0.as_deref().expect("a carried value is dropped only once")
    }
}

impl<T> Drop for Carried<T> {
    fn drop(&mut self) {
        if self.0.as_ref().is_some_and(|r| Rc::strong_count(r) == 1) && stack_low() {
            let r = self.0.take();
            on_new_stack(|| drop(r));
        }
    }
}

/// The value of a sum's tag `tag` carrying `carried` (`Conv` of a compiled sum); `positions` as
/// `Value::tagged` takes it.
pub fn sum_value(tag: Sym, carried: Option<crate::interp::eval::Value>, positions: bool) -> crate::interp::eval::Value {
    crate::interp::eval::Value::tagged(tag, carried, positions)
}

/// The tag of the value of a sum `v` and the value it carries.
pub fn sum_parts(v: &crate::interp::eval::Value) -> (Sym, Option<std::borrow::Cow<'_, crate::interp::eval::Value>>) {
    match v {
        crate::interp::eval::Value::Sum(t, c) => (*t, c.as_deref().map(|v| std::borrow::Cow::Borrowed(&**v))),
        crate::interp::eval::Value::Tag(t, vs) => (*t, Some(std::borrow::Cow::Owned(crate::interp::eval::Value::Tuple(vs.clone())))),
        _ => unreachable!("a value of a sum, which the check gives"),
    }
}

/// The tags of a compiled sum in the order of its variants, interned once per process.
pub struct Tags<const N: usize> {
    names: [&'static str; N],
    syms: std::sync::OnceLock<[Sym; N]>,
}

impl<const N: usize> Tags<N> {
    pub const fn new(names: [&'static str; N]) -> Tags<N> {
        Tags { names, syms: std::sync::OnceLock::new() }
    }

    /// The tag of variant `k`.
    #[inline]
    pub fn get(&self, k: usize) -> Sym {
        self.syms.get_or_init(|| self.names.map(Sym::of_static))[k]
    }

    /// The variant of the tag `t`.
    #[inline]
    pub fn at(&self, t: Sym) -> Option<usize> {
        self.syms.get_or_init(|| self.names.map(Sym::of_static)).iter().position(|s| *s == t)
    }
}

/// Runs the `on_start` of each library installed, the global variables hosts read being
/// `globals`.
pub fn start<const N: usize>(globals: &'static Globals<N>) {
    if crate::host::registry::starts() {
        crate::host::registry::start_compiled(globals.all());
    }
}

/// The global variables of compiled code that hosts read, by module and name, their full names
/// interned once per process.
pub struct Globals<const N: usize> {
    named: [(&'static str, &'static str, crate::host::registry::Global); N],
    full: std::sync::OnceLock<[(super::sym::Full, crate::host::registry::Global); N]>,
}

impl<const N: usize> Globals<N> {
    pub const fn new(named: [(&'static str, &'static str, crate::host::registry::Global); N]) -> Globals<N> {
        Globals { named, full: std::sync::OnceLock::new() }
    }

    /// Each variable by its full name.
    pub fn all(&self) -> &[(super::sym::Full, crate::host::registry::Global)] {
        self.full.get_or_init(|| self.named.map(|(m, n, g)| (super::sym::Full::new(Sym::of_static(m), Sym::of_static(n)), g)))
    }

    /// The variable of full name `full`, as `Start::global` gives it.
    pub fn get(&self, full: super::sym::Full) -> Option<crate::host::registry::Global> {
        match self.full.get() {
            Some(all) => all.iter().find(|(f, _)| *f == full).map(|(_, g)| *g),
            None => self.named.iter().find(|(m, n, _)| full.module() == *m && full.name() == *n).map(|(.., g)| *g),
        }
        .map(crate::host::registry::Global::handed)
    }
}

/// The scopes of the global variables of compiled code: a binding keeps the value it hides
/// for the innermost scope (`keeps`, `keep`), which puts it back when it ends.
pub mod scope {
    use std::cell::{Cell, RefCell};

    /// What puts back the value a binding hid.
    enum Back {
        Word(&'static std::thread::LocalKey<super::WordCell>, Option<u64>),
        /// A function that takes the value off the variable's own stack: `true` puts it back,
        /// `false` drops it.
        Kept(fn(bool)),
    }

    type Saved = (u32, usize, Back);

    thread_local! {
        static DEPTH: Cell<u32> = const { Cell::new(0) };
        /// The depth of the scope of the last value kept, 0 for none.
        static TOP: Cell<u32> = const { Cell::new(0) };
        static SAVED: RefCell<Vec<Saved>> = const { RefCell::new(Vec::new()) };
        /// By variable, the depth of the scope `SAVED` last kept its value for, 0 for none: the
        /// scope under way at that depth has kept it. A scope that ends sets those it kept to 0.
        static KEPT: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }

    /// A scope under way, which ends when it is dropped.
    pub struct Scope(u32);

    impl Scope {
        #[inline]
        pub fn open() -> Scope {
            Scope(DEPTH.with(|d| {
                d.set(d.get() + 1);
                d.get()
            }))
        }
    }

    impl Drop for Scope {
        #[inline]
        fn drop(&mut self) {
            DEPTH.with(|d| d.set(self.0 - 1));
            if TOP.with(Cell::get) >= self.0 {
                put_back(self.0);
            }
        }
    }

    /// Puts back the values the scope at depth `d` and those inside it kept.
    #[cold]
    fn put_back(d: u32) {
        while let Some((_, g, back)) = SAVED.with(|s| s.borrow_mut().pop_if(|e| e.0 >= d)) {
            mark(g, 0);
            match back {
                Back::Word(cell, old) => cell.with(|c| c.put(old)),
                Back::Kept(f) => f(true),
            }
        }
        settle_top();
    }

    fn settle_top() {
        TOP.with(|t| t.set(SAVED.with(|s| s.borrow().last().map_or(0, |e| e.0))));
    }

    /// Records in `KEPT` that the scope at depth `d` keeps the value of the variable `g`.
    fn mark(g: usize, d: u32) {
        KEPT.with(|k| {
            let mut k = k.borrow_mut();
            if g >= k.len() {
                k.resize(g + 1, 0);
            }
            k[g] = d;
        });
    }

    impl Scope {
        /// Ends the scope for a call in tail position, which runs in its place: what it kept
        /// goes to the scope around it, which keeps the oldest value of each variable.
        pub fn hand_over(self) {
            let d = self.0;
            std::mem::forget(self);
            DEPTH.with(|x| x.set(d - 1));
            if TOP.with(Cell::get) < d {
                return;
            }
            SAVED.with(|s| {
                let mut s = s.borrow_mut();
                let start = s.iter().rposition(|e| e.0 < d).map_or(0, |k| k + 1);
                let outer = s[..start].iter().rposition(|e| e.0 < d - 1).map_or(0, |k| k + 1);
                let inner: Vec<Saved> = s.drain(start..).collect();
                for (_, g, back) in inner {
                    mark(g, d - 1);
                    if !s[outer..].iter().any(|e| e.1 == g) {
                        s.push((d - 1, g, back));
                    } else if let Back::Kept(f) = back {
                        f(false);
                    }
                }
            });
            settle_top();
        }
    }

    /// Whether a binding of the variable `g` now has to keep the value it hides: inside a
    /// scope that has not kept one of it.
    #[inline]
    pub fn keeps(g: usize) -> bool {
        let d = DEPTH.with(Cell::get);
        d > 0 && (TOP.with(Cell::get) < d || KEPT.with(|k| k.borrow().get(g) != Some(&d)))
    }

    /// Keeps the value of the variable `g` for the innermost scope, the value pushed on a stack
    /// of the variable's own that `back` pops: `back(true)` puts it back, `back(false)` drops it.
    pub fn keep(g: usize, back: fn(bool)) {
        push(g, Back::Kept(back));
    }

    fn push(g: usize, back: Back) {
        let d = DEPTH.with(Cell::get);
        SAVED.with(|s| s.borrow_mut().push((d, g, back)));
        TOP.with(|t| t.set(d));
        mark(g, d);
    }

    /// Binds the variable `g` holding a number in `cell` to `v` in the innermost scope.
    #[inline]
    pub fn set_word(g: usize, cell: &'static std::thread::LocalKey<super::WordCell>, v: u64) {
        if keeps(g) {
            push(g, Back::Word(cell, cell.with(super::WordCell::held)));
        }
        cell.with(|c| c.set(v));
    }
}

#[cfg(test)]
mod tests {
    use super::Carried;
    use std::rc::Rc;

    fn at<T>(c: &Carried<T>) -> *const u8 {
        std::ptr::from_ref::<T>(c).cast()
    }

    #[test]
    fn put_as_same_size_reuses() {
        let a = Carried::new((1u64, 2u32));
        let p = at(&a);
        let b = a.put_as((3.5f64, 4i32));
        assert_eq!(at(&b), p);
        assert_eq!(*b, (3.5, 4));
    }

    #[test]
    fn put_as_other_size_makes_new() {
        let b = Carried::new(7u32).put_as((1u64, 2u64));
        assert_eq!(*b, (1, 2));
        let c = Carried::new(1u64).put_as(2u16);
        assert_eq!(*c, 2);
    }

    #[test]
    fn put_as_shared_makes_new() {
        let a = Carried::new(5u64);
        let kept = a.clone();
        let b = a.put_as(6i64);
        assert_ne!(at(&b), at(&kept));
        assert_eq!((*kept, *b), (5, 6));
    }

    #[test]
    fn put_as_drops_what_is_left() {
        let (old, new) = (Rc::new(()), Rc::new(()));
        let a = Carried::new((Rc::clone(&old), 1u64));
        let p = at(&a);
        let b = a.put_as((2u64, Rc::clone(&new)));
        assert_eq!(at(&b), p);
        assert_eq!((Rc::strong_count(&old), Rc::strong_count(&new)), (1, 2));
        drop(b);
        assert_eq!(Rc::strong_count(&new), 1);
    }
}
