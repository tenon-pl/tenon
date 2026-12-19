//! What the code made from the IR (`exec`) runs on: the values a term gives (a list, an ordered
//! sequence of values of one type; a value of a foreign type; a tuple; a value of a sum; a
//! function value), and the run it is in (`Run`: the program, the libraries' states, the nesting
//! of calls, the values of pure arguments kept).

use crate::sema::ast::{Pipe, Slot};
use crate::error::Error;
use crate::sema::program::Compiled;
use crate::host::value::Obj;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use crate::sym::{Name, Sym};
use crate::types::sums::{RustSum, held_tags};
use std::rc::Rc;
use std::thread::LocalKey;

pub(crate) type Steps = Result<Value, Error>;

/// A run of code of the program `passes`.
pub struct Run<'a> {
    pub(crate) passes: &'a Compiled,
    pub(crate) cx: Cx<'a>,
}

/// What host code sees of the run a call is in: the libraries' states, and the nesting of
/// calls and its limit.
pub struct Cx<'a> {
    /// The libraries' states (`with_state`), innermost last; shared by the runs it starts.
    states: Held<'a, RefCell<States>>,
    pub(crate) shared: Held<'a, Shared>,
    /// The program of an in-process run, whose dictionaries a host function runs (`RunDict`).
    passes: Option<&'a Compiled>,
    /// The call of the typed host function given it in process, whose function arguments
    /// `RunStep` and `RunCond` run.
    call: Option<&'a crate::host::call::Call<'a>>,
}

impl Cx<'static> {
    /// The context of a run of code compiled to Rust, which does not count its calls.
    pub fn new() -> Cx<'static> {
        let shared = Shared { depth: Cell::new(0), max_depth: u32::MAX, compiled: true, literals: Rc::from([]) };
        Cx { states: Default::default(), shared: Held::Own(Rc::new(shared)), passes: None, call: None }
    }
}

impl Default for Cx<'static> {
    fn default() -> Self {
        Cx::new()
    }
}

impl<'a> Cx<'a> {
    /// The context a typed host function is given for the call `c`.
    #[inline]
    pub(crate) fn of_call(c: &'a crate::host::call::Call<'a>) -> Cx<'a> {
        let cx = c.cx();
        Cx { states: Held::Of(&*cx.states), shared: Held::Of(&*cx.shared), passes: cx.passes, call: Some(c) }
    }

    /// The call `of_call` gave it.
    #[inline]
    pub(crate) fn call(&self) -> &'a crate::host::call::Call<'a> {
        self.call.expect("the context of a host function's call")
    }

    /// `f` with `v` as the innermost state of its type, for this run and the runs it starts.
    pub fn with_state<T: Any, R>(&self, v: Rc<T>, f: impl FnOnce() -> R) -> R {
        struct Pop<'s>(&'s RefCell<States>);
        impl Drop for Pop<'_> {
            fn drop(&mut self) {
                self.0.borrow_mut().pop();
            }
        }
        self.states.borrow_mut().push((TypeId::of::<T>(), v));
        let _pop = Pop(&self.states);
        f()
    }

    /// The innermost state of type `T` (`with_state`).
    #[inline]
    pub fn state<T: Any>(&self) -> Option<Rc<T>> {
        let states = self.states.borrow();
        let (_, v) = states.iter().rev().find(|(t, _)| *t == TypeId::of::<T>())?;
        v.clone().downcast().ok()
    }

    /// `f` as a scope: the assignments it makes end with it.
    pub fn scoped<R>(&self, f: impl FnOnce() -> R) -> R {
        match self.shared.compiled {
            true => {
                let _scope = crate::rt::scope::Scope::open();
                f()
            }
            false => scoped(f),
        }
    }

    /// `text` written to the run's output channel.
    pub fn output(&self, text: &str) {
        match OUTPUT.with(|p| p.borrow().clone()) {
            Some(o) => o(text),
            None => crate::shell::note(format_args!("{text}")),
        }
    }

    /// The run's arguments (`Options::args`).
    pub fn args(&self) -> Rc<[String]> {
        ARGS.with(|a| a.borrow().clone()).unwrap_or_default()
    }
}

/// A value a run owns, or borrows from the run that started it.
pub(crate) enum Held<'a, T> {
    Own(Rc<T>),
    Of(&'a T),
}

impl<T> Held<'_, T> {
    /// It borrowed, for a run this one starts.
    #[inline]
    pub(crate) fn lend(&self) -> Held<'_, T> {
        Held::Of(self)
    }
}

impl<T> Clone for Held<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            Held::Own(r) => Held::Own(r.clone()),
            Held::Of(r) => Held::Of(r),
        }
    }
}

impl<T> std::ops::Deref for Held<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        match self {
            Held::Own(r) => r,
            Held::Of(r) => r,
        }
    }
}

impl<T: Default> Default for Held<'_, T> {
    fn default() -> Self {
        Held::Own(Rc::default())
    }
}

/// What a run shares with every run it starts, a function argument's (`fun::Fun`) too: the
/// nesting of calls and its limit, and the program's literals.
pub(crate) struct Shared {
    depth: Cell<u32>,
    max_depth: u32,
    /// It is the run of code compiled to Rust, whose global variables `rt::scope` keeps.
    compiled: bool,
    /// The program's literals, converted when it started (`exec::literals`), by number.
    literals: Rc<[Value]>,
}

impl Shared {
    pub(crate) fn new(max_depth: u32, literals: Rc<[Value]>) -> Rc<Shared> {
        Rc::new(Shared { depth: Cell::new(0), max_depth, compiled: false, literals })
    }

    /// The literal of number `i`.
    #[inline]
    pub(crate) fn literal(&self, i: usize) -> Result<Value, Error> {
        self.literals.get(i).cloned().ok_or_else(|| Error::new(format!("internal error: literal {i} is not converted")))
    }

    /// `f` one call deeper, the call one of `name`; past `max_depth` the error that ends the run.
    #[inline]
    pub(crate) fn deeper<R>(&self, name: impl FnOnce() -> String, f: impl FnOnce() -> Result<R, Error>) -> Result<R, Error> {
        let _up = self.enter(name)?;
        nested(f)
    }

    /// One call of `name` deeper until the result is dropped; past `max_depth` the error that ends the run.
    #[inline(always)]
    pub(crate) fn enter(&self, name: impl FnOnce() -> String) -> Result<Up<'_>, Error> {
        let depth = self.depth.get();
        if depth >= self.max_depth {
            return Err(self.too_deep(name()));
        }
        self.depth.set(depth + 1);
        Ok(Up(&self.depth))
    }

    #[cold]
    #[inline(never)]
    fn too_deep(&self, name: String) -> Error {
        Error::new(format!("recursion deeper than {} calls in {name}, the run's limit", self.max_depth))
    }
}

/// A call one level deeper, which ends when it is dropped.
#[must_use]
pub struct Up<'s>(&'s Cell<u32>);

impl Drop for Up<'_> {
    #[inline]
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// What a term of the language gives: a value of a foreign type by its carrier (a machine
/// word, a float, a text, an object of a library), a function value, a tuple of those or a
/// value of a sum, which a value of the `@rust Option` alias is (`Value::none`, `Value::some`) and one of the
/// `@rust Result` alias (`Value::ok`, `Value::err`).
#[derive(Default)]
pub enum Value {
    Word(u64),
    Float(f64),
    Str(Rc<std::sync::Arc<str>>),
    Obj(Obj),
    Fn(Closure),
    Tuple(Rc<Inner<Fields>>),
    /// A value of a sum: its tag and the value it carries.
    Sum(Sym, Option<Rc<Inner<Value>>>),
    /// A value of a tag whose definition writes a tuple type: its tag and the positions it carries, in
    /// the memory a tuple of them has.
    Tag(Sym, Rc<Inner<Fields>>),
    /// The value of `Ty::Nothing`: what a branch of a tag without a value starts on, and the
    /// places of arguments a call does not evaluate.
    #[default]
    Nothing,
}


/// The positions of a tuple, held in place up to three.
#[derive(Clone)]
pub enum Fields {
    Two([Value; 2]),
    Three([Value; 3]),
    Many(Box<[Value]>),
}

impl Default for Fields {
    fn default() -> Fields {
        Fields::Many(Box::new([]))
    }
}

impl Fields {
    /// The positions `f` gives for `0..n`, the first error ended at.
    #[inline]
    pub fn try_of<E>(n: usize, mut f: impl FnMut(usize) -> Result<Value, E>) -> Result<Fields, E> {
        Ok(match n {
            2 => Fields::Two([f(0)?, f(1)?]),
            3 => Fields::Three([f(0)?, f(1)?, f(2)?]),
            n => Fields::Many((0..n).map(f).collect::<Result<_, E>>()?),
        })
    }

    /// The positions `f` gives for `0..n`.
    #[inline]
    pub fn of(n: usize, mut f: impl FnMut(usize) -> Value) -> Fields {
        match Fields::try_of::<std::convert::Infallible>(n, |k| Ok(f(k))) {
            Ok(fs) => fs,
        }
    }
}

impl From<Vec<Value>> for Inner<Fields> {
    fn from(mut vs: Vec<Value>) -> Inner<Fields> {
        Inner(Fields::of(vs.len(), |k| std::mem::take(&mut vs[k])))
    }
}

impl<const N: usize> From<[Value; N]> for Inner<Fields> {
    fn from(mut vs: [Value; N]) -> Inner<Fields> {
        Inner(Fields::of(N, |k| std::mem::take(&mut vs[k])))
    }
}

impl std::ops::Deref for Fields {
    type Target = [Value];
    #[inline]
    fn deref(&self) -> &[Value] {
        match self {
            Fields::Two(vs) => vs,
            Fields::Three(vs) => vs,
            Fields::Many(vs) => vs,
        }
    }
}

impl std::ops::DerefMut for Fields {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Value] {
        match self {
            Fields::Two(vs) => vs,
            Fields::Three(vs) => vs,
            Fields::Many(vs) => vs,
        }
    }
}

/// What a tuple or a value of a sum holds: dropped on a new stack where this one runs
/// low, so no depth of nesting of a value overflows it.
#[derive(Clone, Default)]
pub struct Inner<T: Default>(T);

impl<T: Default> Inner<T> {
    /// What it holds, taken out.
    pub fn take(mut self) -> T {
        std::mem::take(&mut self.0)
    }
}

impl<T: Default> From<T> for Inner<T> {
    fn from(t: T) -> Inner<T> {
        Inner(t)
    }
}

impl<T: Default> std::ops::Deref for Inner<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Default> std::ops::DerefMut for Inner<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T: Default> Drop for Inner<T> {
    fn drop(&mut self) {
        drop_deep(&mut self.0, T::default);
    }
}

const _: () = assert!(size_of::<Fields>() == 48, "three values and no more in the memory of a tuple");
const _: () = assert!(size_of::<Value>() == 16, "a `Result<Value, Error>` returns in registers only at 16 bytes");

impl Clone for Value {
    #[inline]
    fn clone(&self) -> Value {
        match self {
            Value::Word(n) => Value::Word(*n),
            v => v.clone_held(),
        }
    }
}

impl Value {
    #[inline(never)]
    fn clone_held(&self) -> Value {
        match self {
            Value::Word(n) => Value::Word(*n),
            Value::Float(x) => Value::Float(*x),
            Value::Str(s) => Value::Str(s.clone()),
            Value::Obj(o) => Value::Obj(o.clone()),
            Value::Fn(c) => Value::Fn(c.clone()),
            Value::Tuple(t) => Value::Tuple(t.clone()),
            Value::Sum(t, v) => Value::Sum(*t, v.clone()),
            Value::Tag(t, vs) => Value::Tag(*t, vs.clone()),
            Value::Nothing => Value::Nothing,
        }
    }

    /// The name of its tag, where it is a value of a sum.
    #[inline]
    pub fn tag_name(&self) -> Option<Sym> {
        match self {
            Value::Sum(t, _) | Value::Tag(t, _) => Some(*t),
            _ => None,
        }
    }

    /// The none of the `@rust Option` alias.
    #[inline]
    pub fn none() -> Value {
        Value::Sum(held_tags(RustSum::Option).0, None)
    }

    /// The `some` of `v`.
    #[inline]
    pub fn some(v: Value) -> Value {
        Value::Sum(held_tags(RustSum::Option).1, Some(Rc::new(v.into())))
    }

    /// The value of the tag `tag` carrying `v`, a tuple where the tag's definition writes a tuple type
    /// (`positions`).
    pub(crate) fn tagged(tag: Sym, v: Option<Value>, positions: bool) -> Value {
        match (v, positions) {
            (Some(Value::Tuple(vs)), true) => Value::Tag(tag, vs),
            (v, _) => Value::Sum(tag, v.map(|v| Rc::new(v.into()))),
        }
    }

    /// The value of the `@rust Option` alias that `v` is.
    #[inline]
    pub fn opt(v: Option<Value>) -> Value {
        v.map_or_else(Value::none, Value::some)
    }

    /// The value a `some` carries; `None` for none. Of the two tags of the `@rust Option` alias,
    /// only `some` carries a value.
    #[inline]
    pub fn as_some(&self) -> Option<&Value> {
        match self {
            Value::Sum(_, Some(v)) => Some(v),
            _ => None,
        }
    }

    /// `as_some`, owned.
    #[inline]
    pub fn into_some(self) -> Option<Value> {
        match self {
            Value::Sum(_, Some(v)) => Some(Rc::try_unwrap(v).map_or_else(|v| (**v).clone(), Inner::take)),
            _ => None,
        }
    }

    /// The value of the `@rust Result` alias held as `Ok(v)`.
    #[inline]
    pub fn ok(v: Value) -> Value {
        Value::Sum(held_tags(RustSum::Result).0, Some(Rc::new(v.into())))
    }

    /// The value of the `@rust Result` alias held as `Err(v)`.
    #[inline]
    pub fn err(v: Value) -> Value {
        Value::Sum(held_tags(RustSum::Result).1, Some(Rc::new(v.into())))
    }

    /// What a value of the `@rust Result` alias carries, as the Rust type holds it.
    #[inline]
    pub fn as_result(&self) -> Result<&Value, &Value> {
        match self {
            Value::Sum(t, Some(v)) if *t == held_tags(RustSum::Result).0 => Ok(v),
            Value::Sum(_, Some(v)) => Err(v),
            _ => unreachable!("a value held as a Result, which the check gives"),
        }
    }

    /// `as_result`, owned.
    #[inline]
    pub fn into_result(self) -> Result<Value, Value> {
        let ok = self.as_result().is_ok();
        let v = self.into_some().expect("a value held as a Result carries one");
        if ok { Ok(v) } else { Err(v) }
    }
}

impl Value {
    /// Equal values: numbers and texts by value, floats as IEEE 754 compares them (`NaN` equal
    /// to nothing, `0.0` to `-0.0`), tuples position by position, values
    /// of sums by tag and value, foreign values by `Obj::same`; function values are never equal.
    pub fn same(&self, o: &Value) -> bool {
        match (self, o) {
            (Value::Word(a), Value::Word(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Obj(a), Value::Obj(b)) => a.same(b),
            _ if run_low() => on_new_stack(|| self.same(o)),
            (Value::Tuple(a), Value::Tuple(b)) => a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.same(y)),
            (Value::Sum(s, x), Value::Sum(t, y)) => s == t && match (x, y) {
                (Some(x), Some(y)) => x.same(y),
                (x, y) => x.is_none() && y.is_none(),
            },
            (Value::Tag(s, x), Value::Tag(t, y)) => s == t && x.iter().zip(y.iter()).all(|(x, y)| x.same(y)),
            _ => false,
        }
    }
}

/// A function value: a closure the code made from the IR made (`exec::FnValue`).
#[derive(Clone)]
pub struct Closure(pub(crate) Rc<super::exec::FnValue>);

impl Closure {
    /// The term it runs, for errors.
    pub(crate) fn name(&self) -> String {
        self.0.name()
    }

    /// The number `Fun::id` gives.
    pub(crate) fn id(&self) -> Option<u64> {
        self.0.id()
    }
}

/// The value a function is applied to for its last parameter: the value a step takes, or the one an
/// expression reads.
pub enum Last<'s> {
    Own(Value),
    Ref(&'s Value),
}

impl Last<'_> {
    #[inline]
    pub fn get(&self) -> &Value {
        match self {
            Last::Own(v) => v,
            Last::Ref(v) => v,
        }
    }

    #[inline]
    pub fn value(self) -> Value {
        match self {
            Last::Own(v) => v,
            Last::Ref(v) => v.clone(),
        }
    }
}

pub(crate) fn kind_of(v: &Value) -> String {
    match v {
        Value::Word(_) => "a word".into(),
        Value::Float(_) => "a float".into(),
        Value::Str(_) => "a str".into(),
        Value::Obj(o) => crate::types::with_article(o.type_name()),
        Value::Fn(_) => "a function".into(),
        Value::Tuple(_) => "a tuple".into(),
        Value::Sum(..) | Value::Tag(..) => "a value of a sum".into(),
        Value::Nothing => "no value".into(),
    }
}

impl<'a> Run<'a> {
    /// A run of `passes` that starts no deeper than `max_depth` calls allow, its literals
    /// `literals`.
    pub(crate) fn new(passes: &'a Compiled, max_depth: u32, literals: Rc<[Value]>) -> Run<'a> {
        Run::nested(passes, Held::Own(Shared::new(max_depth, literals)))
    }

    /// A run of its own with no states, sharing `shared`.
    pub(crate) fn nested(passes: &'a Compiled, shared: Held<'a, Shared>) -> Run<'a> {
        Run { passes, cx: Cx { states: Default::default(), shared, passes: Some(passes), call: None } }
    }

    /// The in-process run whose context is `cx`, its states and what it shares borrowed.
    pub(crate) fn of_cx(cx: &'a Cx<'_>) -> Run<'a> {
        let passes = cx.passes.expect("the context of a run in process");
        Run { passes, cx: Cx { states: Held::Of(&*cx.states), shared: Held::Of(&*cx.shared), passes: Some(passes), call: None } }
    }

    #[inline]
    pub(crate) fn deeper<R>(&self, name: impl FnOnce() -> String, f: impl FnOnce() -> Result<R, Error>) -> Result<R, Error> {
        self.cx.shared.deeper(name, f)
    }

    /// `f` with `v` as the innermost state of its type, for this run and the runs it starts.
    #[inline]
    pub fn with_state<T: Any, R>(&self, v: Rc<T>, f: impl FnOnce() -> R) -> R {
        self.cx.with_state(v, f)
    }
}

/// The error where the expression written `e` gives a value that is no word, which the check
/// rules out.
pub(crate) fn no_word_of(e: &str, v: &Value) -> Error {
    let k = kind_of(v);
    Error::new(format!("internal error: {e} gives {k}, no word, which the check should have \
        reported"))
}

/// `f` as a scope (a sequence, `scope` or a pipeline run): an assignment inside it ends
/// with it.
pub(crate) fn scoped<R>(f: impl FnOnce() -> R) -> R {
    super::vars::in_scope(f)
}

/// The stack a call of a run needs left, else it continues on a new one of `STACK_SEGMENT`
/// bytes: more than the work between two nested calls takes (an egglog run, a pass), which ran
/// on 1 MB stacks (a Windows main thread) before.
const RED_ZONE: usize = 1 << 20;
/// What a walk over a program's tree needs left at each level, its frames to the next level
/// in a debug build included.
const WALK_ZONE: usize = 256 << 10;
const STACK_SEGMENT: usize = 8 << 20;

thread_local! {
    /// The address above which the stack has `RED_ZONE` bytes left, and `WALK_ZONE`; `usize::MAX`
    /// where it is not known, on a stack `stacker::grow` made.
    static RUN_LOW: Cell<usize> = const { Cell::new(usize::MAX) };
    static WALK_LOW: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// Whether the stack has less than `WALK_ZONE` bytes left: a walk over a program's tree then
/// goes on with the level it is at `on_new_stack`, so no depth of nesting overflows it.
#[inline(always)]
pub fn stack_low() -> bool {
    low(&WALK_LOW, WALK_ZONE)
}

/// `f` one level deeper in a walk over a program's tree, on a new stack where this one runs low.
#[inline(always)]
pub fn deep<R>(f: impl FnOnce() -> R) -> R {
    match stack_low() {
        true => on_new_stack(f),
        false => f(),
    }
}

/// `f`, code of a run nested in the code that runs it, on a new stack where this one has less
/// than `RED_ZONE` left, as a call one level deeper.
#[inline(always)]
pub(crate) fn nested<R>(f: impl FnOnce() -> R) -> R {
    match !past(&RUN_LOW) || stack_left(&RUN_LOW, RED_ZONE) {
        true => f(),
        false => on_new_stack(f),
    }
}

/// Whether the stack has less than `RED_ZONE` bytes left: code of a run that recurses once per
/// level of a value then goes on `on_new_stack`.
#[inline(always)]
pub fn run_low() -> bool {
    low(&RUN_LOW, RED_ZONE)
}

/// Whether the stack has less than `zone` bytes left, the address above which it has them kept
/// in `low`.
#[inline(always)]
fn low(low: &'static LocalKey<Cell<usize>>, zone: usize) -> bool {
    past(low) && !stack_left(low, zone)
}

/// Whether the stack is at or past the address `low` keeps.
#[inline(always)]
fn past(low: &'static LocalKey<Cell<usize>>) -> bool {
    let here = 0u8;
    std::ptr::from_ref(&here).addr() <= low.with(Cell::get)
}

/// Drops `t` on a new stack where this one runs low, `empty()` left in its place: a part of a
/// program's tree or of a value, whose drop goes on to its parts.
#[inline(always)]
pub(crate) fn drop_deep<T>(t: &mut T, empty: fn() -> T) {
    if past(&WALK_LOW) {
        drop_low(t, empty);
    }
}

#[cold]
#[inline(never)]
fn drop_low<T>(t: &mut T, empty: fn() -> T) {
    if !stack_left(&WALK_LOW, WALK_ZONE) {
        let t = std::mem::replace(t, empty());
        on_new_stack(|| drop(t));
    }
}

/// `f` on a new stack of `STACK_SEGMENT` bytes.
#[cold]
#[inline(never)]
pub fn on_new_stack<R>(f: impl FnOnce() -> R) -> R {
    let _back = Lows::unknown();
    stacker::grow(STACK_SEGMENT, f)
}

/// What `RUN_LOW` and `WALK_LOW` hold for the stack left, put back when it is gone on with.
struct Lows(usize, usize);

impl Lows {
    #[inline(never)]
    fn unknown() -> Lows {
        Lows(RUN_LOW.with(|l| l.replace(usize::MAX)), WALK_LOW.with(|l| l.replace(usize::MAX)))
    }
}

impl Drop for Lows {
    #[inline(never)]
    fn drop(&mut self) {
        RUN_LOW.with(|l| l.set(self.0));
        WALK_LOW.with(|l| l.set(self.1));
    }
}

/// Whether the stack has `zone` bytes left, the address above which it has them kept in `low`.
#[cold]
#[inline(never)]
fn stack_left(low: &'static LocalKey<Cell<usize>>, zone: usize) -> bool {
    let here = 0u8;
    let at = std::ptr::from_ref(&here).addr();
    match stacker::remaining_stack() {
        Some(left) if left >= zone => {
            low.with(|l| l.set(at - (left - zone)));
            true
        }
        _ => false,
    }
}

/// The run's output channel: `None` is the process's stderr.
pub(crate) type Output = Option<Rc<dyn Fn(&str)>>;

/// The libraries' states of a run (`Cx::with_state`), each by its type, innermost last.
type States = Vec<(TypeId, Rc<dyn Any>)>;

thread_local! {
    static OUTPUT: RefCell<Output> = const { RefCell::new(None) };
    static ARGS: RefCell<Args> = const { RefCell::new(None) };
}

/// The run's arguments: `None` is none.
pub(crate) type Args = Option<Rc<[String]>>;

/// `f` with the output channel and the arguments of `options`; where it has none, those of the run
/// under way stay.
pub(crate) fn with_options<R>(options: &crate::interp::run::Options, f: impl FnOnce() -> R) -> R {
    struct Back<T: 'static>(&'static LocalKey<RefCell<Option<T>>>, Option<Option<T>>);
    impl<T> Back<T> {
        fn put(key: &'static LocalKey<RefCell<Option<T>>>, v: Option<T>) -> Back<T> {
            Back(key, v.map(|v| key.with(|k| k.replace(Some(v)))))
        }
    }
    impl<T> Drop for Back<T> {
        fn drop(&mut self) {
            if let Some(v) = self.1.take() {
                self.0.with(|k| *k.borrow_mut() = v);
            }
        }
    }
    let _output = Back::put(&OUTPUT, options.output.clone());
    let _args = Back::put(&ARGS, options.args.clone());
    f()
}

/// Whether `d` is an `@inline` function named by an operator, whose call is an expression: the
/// junction at its cell hands the value its operands read, not its last operand.
pub(crate) fn infix(d: &crate::sema::defs::Def) -> bool {
    d.inline && d.sig.is_op()
}

/// The names `p` may read as variables of the run, not those a sequence in it binds before, and
/// notes the parameters it reads, by position, in `params`.
pub(crate) fn reads(p: &Pipe, names: &mut Vec<Name>, params: &mut [bool]) {
    let mut seen = names.iter().copied().collect();
    reads_in(p, names, &mut seen, params);
}

/// `reads`, `seen` the names in `names`.
fn reads_in(p: &Pipe, names: &mut Vec<Name>, seen: &mut rustc_hash::FxHashSet<Name>, params: &mut [bool]) {
    if stack_low() {
        return on_new_stack(|| reads_in(p, names, seen, params));
    }
    match p {
        Pipe::Name(n) if *n == crate::sema::ast::given() => {}
        Pipe::Name(n) | Pipe::Var(Slot::Local(n, _), _) if seen.insert(*n) => names.push(*n),
        Pipe::Var(Slot::Param(i, _, _), _) => params[*i] = true,
        Pipe::Name(_) | Pipe::Var(Slot::Local(..), _) => {}
        Pipe::App(_, ps) => {
            ps.iter().for_each(|q| reads_in(q, names, seen, params));
        }
        Pipe::Seq(ps) => {
            let mut bound: rustc_hash::FxHashSet<Name> = Default::default();
            for q in ps.iter() {
                let mut step = Vec::new();
                reads(q, &mut step, params);
                for n in &step {
                    if !bound.contains(n) && seen.insert(*n) {
                        names.push(*n);
                    }
                }
                bound.extend(bound_locals(q));
            }
        }
        Pipe::Bind(_, q, ..) | Pipe::Unpack(_, q, _) => reads_in(q, names, seen, params),
        Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => ps.iter().for_each(|q| reads_in(q, names, seen, params)),
        Pipe::Apply(x, args) => {
            reads_in(&Pipe::Var(x.clone(), Default::default()), names, seen, params);
            args.iter().for_each(|q| reads_in(q, names, seen, params));
        }
        Pipe::Lit(_) | Pipe::Var(Slot::Global(_) | Slot::Blank | Slot::Names(..) | Slot::Carried(..), _) => {}
    }
}

/// The local variables the step `q` of a sequence binds for the steps after it.
pub(crate) fn bound_locals(q: &Pipe) -> Vec<Name> {
    let mut names = Vec::new();
    let mut add = |x: &Slot| if let Slot::Local(n, _) = x { names.push(*n) };
    match q {
        Pipe::Bind(x, ..) => x.leaves(&mut add),
        Pipe::Unpack(slots, _, _) => slots.iter().for_each(|x| x.leaves(&mut add)),
        _ => {}
    }
    names
}

