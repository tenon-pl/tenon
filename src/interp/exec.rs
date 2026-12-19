//! The IR (`ir::lower`) made into closures: each function lowered and made on its first call,
//! its statements nested closures over a frame, each local of the IR that is stored at a place
//! of its own (`At`). A temporary read once by the next statements that read it is made part of
//! their code instead of stored. The closures of function arguments run in the frame they are
//! written in, reading it and binding only its cells; function values copy what they read.

use crate::host::builtins::{Builtin, Impl, NativeFn, by_id};
use crate::host::call::{ArgVal, Call, IrArgs};
use crate::error::Error;
use super::eval::{Closure, Fields, Last, Run, Value, no_word_of, scoped};
use crate::hash::FastMap;
use std::collections::{BTreeMap, BTreeSet};
use crate::ir::walk;
use crate::ir::{self, Atom, Block, ClosureKind, Conv, DictExpr, FnDef, FnId, Form, IdRule, LocalId, LocalKind, ParamKind, Rhs, StmtKind, Tail, Ty};
use crate::sema::defs::Def;
use crate::sema::program::Compiled;
use crate::types::traits::{Dict, ImplDef};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

type E = Box<dyn Fn(&mut Ctx) -> Result<Value, Error> + Send + Sync>;
type TagCode = Box<dyn Fn(&Ctx) -> Option<crate::sym::Sym> + Send + Sync>;
pub(crate) type W = Box<dyn Fn(&mut Ctx) -> Result<u64, Error> + Send + Sync>;
type S = Box<dyn Fn(&mut Ctx) -> Result<(), Error> + Send + Sync>;
type R<T> = Result<T, String>;

/// Where a call is written, which an error the call ends with takes where it has no position.
pub(crate) type Site = Option<crate::parse::source::Written>;

/// The error `e` a call at `site` ended with, at `site` where it has no position.
#[cold]
#[inline(never)]
pub(crate) fn at_site(e: Error, site: &Site) -> Error {
    e.placed(|| site.as_ref()?.position())
}

/// The code made so far for a program (`Table`), made where it first runs, and its
/// `Table::reads_changed`.
#[derive(Default)]
pub(crate) struct Made(OnceLock<Arc<Table>>, Arc<std::sync::atomic::AtomicBool>);

/// The code made for a program, its only owner: its instances by `InstId` and the instances
/// of the methods that are `def`s a dictionary runs by dictionary and place. Code names other
/// code by these numbers and keys, never holding it, so recursion makes no cycle; a function value holds the
/// table of its code.
#[derive(Default)]
pub(crate) struct Table {
    fns: Grown<FnCode>,
    methods: Keyed<(Dict, usize), Target>,
    /// A session put a definition in the place of one whose code it may hold: until then every
    /// `Target` runs the definition it was lowered with.
    redefined: std::sync::atomic::AtomicBool,
    /// A session put a definition that may read a global variable in the place of one that code
    /// made before calls: a read that code takes out of its variable is copied instead
    /// (`vars::take`). Shared by the copies of the program, whose tables are new.
    reads_changed: Arc<std::sync::atomic::AtomicBool>,
}

fn table(p: &Compiled) -> &Arc<Table> {
    p.made.0.get_or_init(|| Arc::new(Table { reads_changed: p.made.1.clone(), ..Default::default() }))
}

#[cfg(feature = "testing")]
thread_local! {
    /// See `naively`.
    static NAIVE: Cell<bool> = const { Cell::new(false) };
}

/// `f`, the code made in it (`Cc::naive`) simplest: it stores every value, reads it by copying
/// it and keeps it until its frame ends. Code as it is otherwise made gives the same.
#[cfg(feature = "testing")]
pub fn naively<T>(f: impl FnOnce() -> T) -> T {
    let outer = NAIVE.replace(true);
    let r = f();
    NAIVE.set(outer);
    r
}

fn naive() -> bool {
    #[cfg(feature = "testing")]
    return NAIVE.get();
    #[cfg(not(feature = "testing"))]
    false
}

const FIRST: u32 = 5;

/// Values by number, each set once and never moved: chunk `c` holds `2^(c + FIRST)` of them.
struct Grown<T> {
    chunks: [OnceLock<Box<[OnceLock<T>]>>; 28],
}

impl<T> Default for Grown<T> {
    fn default() -> Grown<T> {
        Grown { chunks: [const { OnceLock::new() }; 28] }
    }
}

impl<T> Grown<T> {
    #[inline]
    fn place(i: u32) -> (usize, usize) {
        let j = u64::from(i) + (1 << FIRST);
        let c = 63 - j.leading_zeros() - FIRST;
        (c as usize, (j - (1 << (c + FIRST))) as usize)
    }

    #[inline]
    fn get(&self, i: u32) -> Option<&T> {
        self.at(Self::place(i))
    }

    /// The value at the place `place` gives.
    #[inline]
    fn at(&self, (c, k): (usize, usize)) -> Option<&T> {
        self.chunks[c].get()?.get(k)?.get()
    }

    /// The value at `i`: `v` where none was set before.
    fn set(&self, i: u32, v: T) -> &T {
        let (c, k) = Self::place(i);
        let chunk = self.chunks[c].get_or_init(|| (0..1usize << (c as u32 + FIRST)).map(|_| OnceLock::new()).collect());
        chunk[k].get_or_init(|| v)
    }
}

/// Values by key, numbered in the order the keys are first asked for.
struct Keyed<K, T> {
    numbers: Mutex<FastMap<K, u32>>,
    values: Grown<T>,
}

impl<K, T> Default for Keyed<K, T> {
    fn default() -> Keyed<K, T> {
        Keyed { numbers: Mutex::new(FastMap::default()), values: Grown::default() }
    }
}

impl<K: std::hash::Hash + Eq, T> Keyed<K, T> {
    /// The number of `k` and its value, made by `make` where it is not yet.
    fn get_or_make<Er>(&self, k: K, make: impl FnOnce() -> Result<T, Er>) -> Result<(u32, &T), Er> {
        let i = {
            let mut numbers = self.numbers.lock().unwrap_or_else(|e| e.into_inner());
            let n = numbers.len() as u32;
            *numbers.entry(k).or_insert(n)
        };
        if let Some(v) = self.values.get(i) {
            return Ok((i, v));
        }
        let v = make()?;
        Ok((i, self.values.set(i, v)))
    }
}

/// A copy makes its own code but shares `Table::reads_changed`: code a session made before an
/// item failed is still told of a later change.
impl Clone for Made {
    fn clone(&self) -> Made {
        Made(OnceLock::new(), self.1.clone())
    }
}

impl PartialEq for Made {
    fn eq(&self, _: &Made) -> bool {
        true
    }
}

impl std::fmt::Debug for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Made")
    }
}

/// The code of the top level of `p`.
fn main_code(p: &Compiled) -> Result<FnCode, Error> {
    p.with_main_instance(|fd, poly, st| Cc::new(fd, poly, st).function())?.map_err(Error::new)
}

/// The code of the instance `f` of `p`, made where it is not yet.
fn function(p: &Compiled, f: FnId) -> Result<&FnCode, Error> {
    let t = table(p);
    if let Some(c) = t.fns.get(f) {
        return Ok(c);
    }
    let code = p.with_instance(f, |fd, poly, st| Cc::new(fd, poly, st).function())?;
    Ok(t.fns.set(f, code.map_err(Error::new)?))
}

/// Runs the top level of `p` (`run::execute_then`).
pub(crate) fn run_program<T>(p: &Compiled, max_depth: u32, f: impl FnOnce() -> T) -> Result<(super::run::Ran, T), Error> {
    crate::host::registry::start();
    scoped(|| {
        let main = main_code(p)?;
        let env = Run::new(p, max_depth, literals(p)?);
        let v = with_frame(&main.size, |own, cells| main.body.run(&mut Ctx { own, v: &View { env: &env, table: table(p), plain: &[], cells, fns: &[], next: None } }))?;
        let value = main.gives.then_some(v);
        let written = super::run::written(&env, value.as_ref(), p.shows.clone())?;
        Ok((super::run::Ran { value, written }, f()))
    })
}

/// The literals of `p`, each converted by the function its `(literal ...)` item names, in order.
pub(crate) fn literals(p: &Compiled) -> Result<Rc<[Value]>, Error> {
    let ls = &p.globals.literals;
    if ls.is_empty() {
        return Ok(Rc::from([]));
    }
    let env = Run::new(p, super::run::DEFAULT_MAX_DEPTH, Rc::from([]));
    ls.iter()
        .map(|l| convert(&env, l.callee, l.text.clone()).unwrap_or_else(|| Err(Error::new(format!("{} has no code to convert {}", l.callee, crate::parse::lexer::quoted(&l.text))))))
        .collect()
}

/// The value the function `callee` converts the literal `text` to; `None` where its code is not
/// installed.
fn convert(env: &Run, callee: crate::sym::Full, text: Arc<str>) -> Option<Result<Value, Error>> {
    match crate::host::builtins::builtin(callee).map(|b| b.imp.clone()) {
        Some(crate::host::builtins::Impl::Native(f)) => Some(f.call(&Call::of_ir(&NoFns::default(), &[], env), Last::Own(Value::Str(Rc::new(text))))),
        _ => None,
    }
}

/// `convert` while a program is read, so that a literal the function refuses is an error there.
pub(crate) fn convert_now(callee: crate::sym::Full, text: &str) -> Option<Result<Value, Error>> {
    thread_local! {
        static EMPTY: Compiled = Compiled::default();
    }
    EMPTY.with(|p| convert(&Run::new(p, super::run::DEFAULT_MAX_DEPTH, Rc::from([])), callee, text.into()))
}

/// The method `m` of the implementation of the dictionary `d`, a `def`, on the values `vals`
/// (function values for its function parameters) and `last`: a call one level deeper.
pub(crate) fn run_method(env: &Run, d: &Dict, m: usize, vals: &[Value], last: Value) -> Result<Value, Error> {
    call_method(env, table(env.passes), method_code(env.passes, d, m)?, vals, last)
}

/// `run_method` of the method's instance `target`, which `t` holds.
fn call_method(env: &Run, t: &Arc<Table>, target: &Target, vals: &[Value], last: Value) -> Result<Value, Error> {
    let (code, t) = target.code(env.passes, t)?;
    with_frame(&code.size, |own, cells| {
        let mut fns = Vec::new();
        for (k, p) in code.params.iter().enumerate() {
            let v = || vals.get(k).cloned().unwrap_or_else(|| last.clone());
            match p {
                ParamAt::Value(Some(at)) => put(own, cells, *at, v()),
                ParamAt::Value(None) => {}
                ParamAt::Fn(_) => fns.push(FnRef::Val(fn_of(v())?)),
            }
        }
        if let Some(at) = code.input {
            put(own, cells, at, last);
        }
        env.deeper(|| ir::short_name(code.name), || code.run(env, t, own, cells, &mut fns))
    })
}

/// The instance of the method `m` of the implementation of `d`, a `def`, for `d`, made once for
/// the program.
fn method_code<'p>(p: &'p Compiled, d: &Dict, m: usize) -> Result<&'p Target, Error> {
    Ok(table(p).methods.get_or_make((d.clone(), m), || p.with_method_instance(d, m, Target::new))?.1)
}

/// The native code `f` of a method that is an `extern`, on the values `vals` (function values
/// for its function parameters) and `last`.
pub(crate) fn call_native(f: &NativeFn, env: &Run, vals: &[Value], last: Last, dicts: &[Dict]) -> Result<Value, Error> {
    let fns = ValFns { vals, env, dicts };
    f.call(&Call::of_ir(&fns, vals, env), last)
}

/// The function arguments of a call that are function values among its values.
struct ValFns<'a> {
    vals: &'a [Value],
    env: &'a Run<'a>,
    dicts: &'a [Dict],
}

impl IrArgs for ValFns<'_> {
    fn len(&self) -> usize {
        self.vals.len()
    }

    fn run(&self, i: usize, v: Value) -> Result<Value, Error> {
        match &self.vals[i] {
            Value::Fn(c) => call_closure(self.env, c, v),
            _ => Err(Error::new(format!("internal error: argument {i} is no function"))),
        }
    }

    fn fun(&self, i: usize) -> crate::host::fun::Fun<'_> {
        let f = match &self.vals[i] {
            Value::Fn(c) => FnRef::Val(c.clone()),
            _ => FnRef::Gone,
        };
        crate::host::fun::Fun::ir(f, self.env)
    }

    fn dicts(&self) -> &[Dict] {
        self.dicts
    }
}

/// The function `d` of `p` without parameters, as a function argument naming it is
/// (`Compiled::function`).
pub(crate) fn function_of<'p>(p: &'p Compiled, d: &Arc<Def>) -> Result<crate::host::fun::Fun<'p>, Error> {
    let code = p.with_value_of(d, |fd, poly, st| Cc::new(fd, poly, st).function())?.map_err(Error::new)?;
    let literals = literals(p)?;
    let env = Run::new(p, super::run::DEFAULT_MAX_DEPTH, literals.clone());
    let v = with_frame(&code.size, |own, cells| code.body.run(&mut Ctx { own, v: &View { env: &env, table: table(p), plain: &[], cells, fns: &[], next: None } }))?;
    Ok(crate::host::fun::Fun::ir_own(FnRef::Val(fn_of(v)?), p, literals))
}

/// Runs the top-level steps of `p` from `from` on, after steps that left in their sequences
/// what `before` says, with the values `values` (`ir::Lowering::items`): what they leave, and
/// its values, sequence by sequence.
pub(crate) fn run_items(p: &Compiled, from: usize, before: &[ir::Left], values: &[Vec<Value>], max_depth: u32) -> Result<(Vec<ir::Left>, Vec<Vec<Value>>), Error> {
    let (code, left) = p.with_items(from, before, |fd, poly, st| Cc::new(fd, poly, st).function())?;
    let code = code.map_err(Error::new)?;
    let env = Run::new(p, max_depth, literals(p)?);
    let v = with_frame(&code.size, |own, cells| {
        for (p, v) in code.params.iter().zip(values.iter().flatten()) {
            if let ParamAt::Value(Some(at)) = p {
                put(own, cells, *at, v.clone());
            }
        }
        code.body.run(&mut Ctx { own, v: &View { env: &env, table: table(p), plain: &[], cells, fns: &[], next: None } })
    })?;
    let Value::Tuple(vs) = v else { return Err(Error::new("internal error: the steps of a session give no tuple")) };
    let mut vs = vs.iter().cloned();
    let values = left.iter().map(|l| vs.by_ref().take(usize::from(l.value.is_some()) + l.vars.len()).collect()).collect();
    Ok((left, values))
}

// Frames.

/// Where a local is kept: among the values of the frame only the run of the function reads
/// and writes, or in a cell, which code that runs while the frame is borrowed (the closure of a
/// step) binds (`mark_cells`): a number's a word, another value's a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum At {
    Own(u32),
    Word(u32),
    Cell(u32),
}

/// A cell of a frame, holding a number as a word or another value.
pub(crate) struct Slot {
    word: Cell<u64>,
    val: RefCell<Value>,
}

impl Slot {
    fn new() -> Slot {
        Slot { word: Cell::new(0), val: RefCell::new(Value::Nothing) }
    }

    #[inline]
    fn get(&self) -> Value {
        self.val.borrow().clone()
    }

    #[inline]
    fn take(&self) -> Value {
        self.val.replace(Value::Nothing)
    }

    #[inline]
    fn set(&self, v: Value) {
        drop_value(self.val.replace(v));
    }
}

/// The sizes of a frame: its own values and its cells.
#[derive(Default, Clone, Copy)]
pub(crate) struct Size {
    own: u32,
    cells: u32,
}

/// `f` on a frame of at least the sizes `size`, its own values on the stack where they are few.
#[inline(always)]
fn with_frame<T>(size: &Size, f: impl FnOnce(&mut [Value], &[Slot]) -> T) -> T {
    match size.cells {
        0 => with_own(size.own, |own| f(own, &[])),
        m => {
            let cells: Vec<Slot> = (0..m).map(|_| Slot::new()).collect();
            with_own(size.own, |own| f(own, &cells))
        }
    }
}

#[inline(always)]
fn with_own<T>(n: u32, f: impl FnOnce(&mut [Value]) -> T) -> T {
    fn new<const N: usize>() -> [Value; N] {
        std::array::from_fn(|_| Value::Nothing)
    }
    match n {
        0 => f(&mut []),
        1..=2 => f(&mut new::<2>()),
        3..=4 => f(&mut new::<4>()),
        5..=8 => f(&mut new::<8>()),
        9..=16 => f(&mut new::<16>()),
        _ => with_kept_own(n as usize, f),
    }
}

thread_local! {
    /// The frames of more than 16 values made so far and no longer in use, cleared.
    static FRAMES: RefCell<Vec<Vec<Value>>> = const { RefCell::new(Vec::new()) };
}

/// `with_own` on a frame of the thread's that is free, made where none is.
#[inline(never)]
fn with_kept_own<T>(n: usize, f: impl FnOnce(&mut [Value]) -> T) -> T {
    let mut frame = FRAMES.with(|p| p.borrow_mut().pop()).unwrap_or_default();
    if frame.len() < n {
        frame.resize_with(n, || Value::Nothing);
    }
    let r = f(&mut frame[..n]);
    frame[..n].iter_mut().for_each(|v| *v = Value::Nothing);
    FRAMES.with(|p| p.borrow_mut().push(frame));
    r
}

/// Puts `v` in `place`, dropping what was there only where it holds anything.
#[inline(always)]
fn replace(place: &mut Value, v: Value) {
    match place {
        Value::Nothing | Value::Word(_) => std::mem::forget(std::mem::replace(place, v)),
        _ => *place = v,
    }
}

/// Puts `v` at `at` of the frame of `own` and `cells`.
#[inline(always)]
fn put(own: &mut [Value], cells: &[Slot], at: At, v: Value) {
    match at {
        At::Own(s) => replace(&mut own[s as usize], v),
        At::Word(s) => {
            let n = match &v {
                Value::Word(n) => *n,
                _ => 0,
            };
            drop_value(v);
            cells[s as usize].word.set(n);
        }
        At::Cell(s) => cells[s as usize].set(v),
    }
}

/// What code runs in: the run, the frame, the function arguments of the call whose frame it
/// is, and where that call loops, the call of itself its body made. The code of a
/// function writes its own values (`own`); the closure of a step, run while the frame is
/// borrowed, reads them (`View::plain`) and writes only cells.
pub(crate) struct Ctx<'a> {
    own: &'a mut [Value],
    /// The rest of the frame; where `own` is not empty, its values are `own`, not `View::plain`.
    v: &'a View<'a>,
}

impl<'a> std::ops::Deref for Ctx<'a> {
    type Target = View<'a>;

    #[inline]
    fn deref(&self) -> &View<'a> {
        self.v
    }
}

impl<'a> Ctx<'a> {
    /// The frame read only, as the closures of its steps take it.
    #[inline]
    fn view(&self) -> View<'_> {
        let plain: &[Value] = match self.own.is_empty() {
            true => self.v.plain,
            false => self.own,
        };
        View { plain, ..*self.v }
    }
}

/// A frame read only: what a closure of a step runs in.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    env: &'a Run<'a>,
    /// The table of the code that runs, which its numbers name.
    table: &'a Arc<Table>,
    plain: &'a [Value],
    cells: &'a [Slot],
    fns: &'a [FnRef<'a>],
    next: Option<&'a Next>,
}

impl<'a> View<'a> {
    /// The same frame in the run `env`.
    fn in_run<'b>(&'b self, env: &'b Run<'b>) -> View<'b> {
        View { env, table: self.table, plain: self.plain, cells: self.cells, fns: self.fns, next: None }
    }

    /// The context of code run in it.
    #[inline]
    fn ctx<'b>(&'b self) -> Ctx<'b> {
        Ctx { own: &mut [], v: self }
    }

    #[inline]
    fn get(&self, at: At) -> Value {
        match at {
            At::Own(s) => self.plain[s as usize].clone(),
            At::Word(s) => Value::Word(self.cells[s as usize].word.get()),
            At::Cell(s) => self.cells[s as usize].get(),
        }
    }
}

/// How a function argument or value finds the number `Fun::id` gives (`ir::IdRule`): `Fixed`
/// holds it before `fun::Ids::of`; `Param` and `Slot` take a function argument's or the function
/// value's a local holds.
#[derive(Clone, Copy, Debug)]
pub(crate) enum IdCode {
    None,
    Fixed(u64),
    Param(u32),
    Slot(At),
}

impl IdCode {
    fn eval(self, cx: &View) -> Option<u64> {
        match self {
            IdCode::None => None,
            IdCode::Fixed(n) => Some(cx.env.passes.ids.of(n)),
            IdCode::Param(k) => cx.fns[k as usize].id(),
            IdCode::Slot(at) => match cx.get(at) {
                Value::Fn(c) => c.id(),
                _ => None,
            },
        }
    }
}

/// A self tail call made: `Taken::InFrame` where it put its values in the frame itself, else
/// `Taken::Left` with what it left for the loop in `left`.
struct Next {
    made: Cell<Taken>,
    left: RefCell<Left>,
}

#[derive(Clone, Copy, PartialEq)]
enum Taken {
    No,
    InFrame,
    Left,
}

/// What a self tail call leaves for the loop to put in the frame: the values of the parameters
/// (none for a function parameter or one already put), the function arguments it gives anew by
/// parameter, and the value it is fed where not already put; its lists kept for the next round.
struct Left {
    vals: Vec<Option<Value>>,
    fns: Vec<(usize, Closure)>,
    input: Option<Value>,
}

/// A function argument: the closure of a step written in a frame, run there, or a function value.
#[derive(Clone)]
pub(crate) enum FnRef<'a> {
    ByRef(&'a Arc<ByRef>, &'a View<'a>),
    Val(Closure),
    /// One a function value made of a closure does not read.
    Gone,
}

impl<'a> FnRef<'a> {
    pub(crate) fn name(&self) -> String {
        match self {
            FnRef::ByRef(c, ..) => c.name.to_string(),
            FnRef::Val(c) => c.name(),
            FnRef::Gone => String::new(),
        }
    }

    /// The number `Fun::id` gives.
    pub(crate) fn id(&self) -> Option<u64> {
        match self {
            FnRef::ByRef(c, cx) => c.id.eval(cx),
            FnRef::Val(c) => c.id(),
            FnRef::Gone => None,
        }
    }

    /// The function it passes on where it is the closure of a function written by its name
    /// (`ir::IdRule::Same`), as `fun::Fun::new` finds it; else itself.
    pub(crate) fn resolved(&self) -> FnRef<'a> {
        let mut f = self.clone();
        loop {
            let FnRef::ByRef(c, cx) = &f else { return f };
            f = match &c.through {
                None => return f,
                Some(Through::Param(k)) => cx.fns[*k as usize].clone(),
                Some(Through::Static(s)) => FnRef::ByRef(s, cx),
                Some(Through::Slot(at)) => match cx.get(*at) {
                    Value::Fn(c) => FnRef::Val(c),
                    _ => return f,
                },
            };
        }
    }

    /// It applied to `v`.
    #[inline]
    fn call(&self, env: &Run, v: Value) -> Result<Value, Error> {
        match self {
            FnRef::ByRef(c, cx) => c.call(cx, v),
            FnRef::Val(c) => call_closure(env, c, v),
            FnRef::Gone => Err(Error::new("internal error: a function argument a function value does not hold")),
        }
    }

    /// Its function value: the closure of a step copies what it reads of its frame now; each
    /// call of it starts from those copies, or where `shared`, keeps what the last one bound.
    fn freeze(&self, shared: bool) -> Closure {
        match self {
            FnRef::ByRef(c, cx) => c.freeze(cx, shared),
            FnRef::Val(c) => c.clone(),
            FnRef::Gone => unreachable!("a function argument a function value does not hold"),
        }
    }
}

fn closure_of(v: FnValue) -> Closure {
    Closure(Rc::new(v))
}

/// The closure `c` applied to `v`.
#[inline]
pub(crate) fn call_closure(env: &Run, c: &Closure, v: Value) -> Result<Value, Error> {
    c.0.call(env, v)
}

/// What a closure of a step froze of its frame: the values it reads by place, its cells
/// (`ByRef::cells`, copies of those it reads), the function arguments it reads by place, and the
/// sizes of the frame and of its function arguments.
pub(crate) struct Frozen {
    plain: Box<[(u32, Value)]>,
    cells: Box<[Slot]>,
    fns: Box<[(u32, Closure)]>,
    size: Size,
    fns_len: u32,
    /// Where shared, the cells of the innermost call under way, which a call of it made in that one
    /// starts from and gives back what it binds of the run's variables.
    running: RefCell<Option<Rc<Vec<Slot>>>>,
}

thread_local! {
    /// Frames for calls of frozen closures, no longer in use and cleared.
    static FROZEN_PLAIN: RefCell<Vec<Vec<Value>>> = const { RefCell::new(Vec::new()) };
    static FROZEN_CELLS: RefCell<Vec<Vec<Slot>>> = const { RefCell::new(Vec::new()) };
    static FROZEN_FNS: RefCell<Vec<Vec<FnRef<'static>>>> = const { RefCell::new(Vec::new()) };
}

fn cell(at: At) -> usize {
    match at {
        At::Word(s) | At::Cell(s) => s as usize,
        At::Own(_) => unreachable!("a cell"),
    }
}

fn copy_cell(from: &Slot, to: &Slot) {
    to.word.set(from.word.get());
    to.set(from.get());
}

fn cleared(c: &Slot) -> bool {
    c.word.get() == 0 && matches!(*c.val.borrow(), Value::Nothing)
}

impl Frozen {
    /// `f` on a frame of the thread's holding what it froze: each call starts from the copies, or
    /// where `shared`, from what the last call left of the run's variables, its own locals bound
    /// anew in each. Only the places of `code` are cleared after.
    fn run<T>(&self, code: &ByRef, shared: bool, f: impl FnOnce(&[Value], &[Slot], &[FnRef]) -> T) -> T {
        let (own, n, k) = (self.size.own as usize, self.size.cells as usize, self.fns_len as usize);
        let mut fns = FROZEN_FNS.with(|p| p.borrow_mut().pop()).unwrap_or_default();
        if fns.len() < k {
            fns.resize_with(k, || FnRef::Gone);
        }
        self.fns.iter().for_each(|(at, c)| fns[*at as usize] = FnRef::Val(c.clone()));
        let mut plain = FROZEN_PLAIN.with(|p| p.borrow_mut().pop()).unwrap_or_default();
        if plain.len() < own {
            plain.resize_with(own, || Value::Nothing);
        }
        self.plain.iter().for_each(|(s, v)| plain[*s as usize] = v.clone());
        let mut cells = FROZEN_CELLS.with(|p| p.borrow_mut().pop()).unwrap_or_default();
        if cells.len() < n {
            cells.resize_with(n, Slot::new);
        }
        let outer = if shared { self.running.borrow().clone() } else { None };
        let kept = |k: usize, u: &CellUse| match &outer {
            Some(o) => &o[cell(u.at)],
            None => &self.cells[k],
        };
        if let Some(o) = &outer {
            code.made.clone().for_each(|s| copy_cell(&o[s as usize], &cells[s as usize]));
        }
        code.cells.iter().enumerate().for_each(|(k, u)| copy_cell(kept(k, u), &cells[cell(u.at)]));
        let (r, cells) = match shared {
            true => {
                let cells = Rc::new(cells);
                let before = self.running.replace(Some(cells.clone()));
                let r = f(&plain[..own], &cells[..n], &fns[..k]);
                *self.running.borrow_mut() = before;
                let Ok(cells) = Rc::try_unwrap(cells) else { unreachable!("the cells of the call that ends") };
                code.cells.iter().enumerate().filter(|(_, u)| !u.own).for_each(|(k, u)| copy_cell(&cells[cell(u.at)], kept(k, u)));
                (r, cells)
            }
            false => (f(&plain[..own], &cells[..n], &fns[..k]), cells),
        };
        for s in code.made.clone().chain(code.cells.iter().map(|u| cell(u.at) as u32)) {
            let c = &cells[s as usize];
            c.word.set(0);
            drop_value(c.take());
        }
        debug_assert!(cells.iter().all(cleared), "{} binds a cell it does not list", code.name);
        FROZEN_CELLS.with(|p| p.borrow_mut().push(cells));
        self.plain.iter().for_each(|(s, _)| plain[*s as usize] = Value::Nothing);
        FROZEN_PLAIN.with(|p| p.borrow_mut().push(plain));
        self.fns.iter().for_each(|(at, _)| fns[*at as usize] = FnRef::Gone);
        FROZEN_FNS.with(|p| p.borrow_mut().push(fns));
        r
    }
}

/// A function value the code of the IR makes; one of code holds the table of its code.
pub(crate) enum FnValue {
    /// A closure of its own frame, holding copies of what it reads.
    Copy { code: Arc<CopyCode>, captured: Box<[Value]>, id: Option<u64>, table: Arc<Table> },
    /// The closure of a step, with copies of the locals and function arguments of its frame it
    /// reads (`FnRef::freeze`).
    Frozen { code: Arc<ByRef>, frame: Frozen, shared: bool, id: Option<u64>, table: Arc<Table> },
}

impl FnValue {
    pub(crate) fn name(&self) -> String {
        match self {
            FnValue::Copy { code, .. } => code.name.to_string(),
            FnValue::Frozen { code, .. } => code.name.to_string(),
        }
    }

    /// The number `Fun::id` gives.
    pub(crate) fn id(&self) -> Option<u64> {
        match self {
            FnValue::Copy { id, .. } | FnValue::Frozen { id, .. } => *id,
        }
    }

    pub(crate) fn call(&self, env: &Run, v: Value) -> Result<Value, Error> {
        match self {
            FnValue::Copy { code, captured, table, .. } => with_frame(&code.size, |own, cells| {
                for (s, v) in code.captures.iter().zip(captured.iter()) {
                    if let Some(at) = s {
                        put(own, cells, *at, v.clone());
                    }
                }
                bind(&code.params, own, cells, v);
                code.body.run(&mut Ctx { own, v: &View { env, table, plain: &[], cells, fns: &[], next: None } })
            }),
            FnValue::Frozen { code, frame, shared, table, .. } => {
                frame.run(code, *shared, |plain, cells, fns| {
                    let view = View { env, table, plain, cells, fns, next: None };
                    code.call(&view, v)
                })
            }
        }
    }
}

/// Binds the parameters at `ps` to `v`, the positions of a tuple where there are several.
#[inline(always)]
fn bind(ps: &[Option<At>], own: &mut [Value], cells: &[Slot], v: Value) {
    match ps {
        [Some(at)] => put(own, cells, *at, v),
        [] | [None] => drop_value(v),
        ps => bind_tuple(ps, own, cells, v),
    }
}

/// Drops `v`, a word without a call.
#[inline(always)]
fn drop_value(v: Value) {
    match v {
        Value::Word(_) | Value::Nothing => std::mem::forget(v),
        v => drop(v),
    }
}

fn bind_tuple(ps: &[Option<At>], own: &mut [Value], cells: &[Slot], v: Value) {
    if let Value::Tuple(vs) = v {
        for (p, x) in ps.iter().zip(vs.iter()) {
            if let Some(at) = p {
                put(own, cells, *at, x.clone());
            }
        }
    }
}

// Code.

/// Statements, then the value of the block.
struct BlockCode {
    stmts: Box<[S]>,
    ret: Ex,
}

impl BlockCode {
    #[inline]
    fn run(&self, cx: &mut Ctx) -> Result<Value, Error> {
        for s in self.stmts.iter() {
            s(cx)?;
        }
        self.ret.eval(cx)
    }

    /// The block whose code runs, and is dropped, on a new stack where this one runs low.
    fn nested(self) -> BlockCode {
        let stmts = self.stmts.into_iter().map(|s| -> S {
            let s = Nested(Some(s));
            Box::new(move |cx| crate::interp::eval::nested(|| s.get()(cx)))
        });
        let ret = match self.ret {
            Ex::V(e) => {
                let e = Nested(Some(e));
                Ex::V(Box::new(move |cx| crate::interp::eval::nested(|| e.get()(cx))))
            }
            Ex::W(w) => {
                let w = Nested(Some(w));
                Ex::W(Box::new(move |cx| crate::interp::eval::nested(|| w.get()(cx))))
            }
        };
        BlockCode { stmts: stmts.collect(), ret }
    }
}

/// How many levels of code nested in code (blocks in blocks, operands made part of the
/// statement reading them) run between two checks of the stack: few enough that their frames
/// fit in its red zone, many enough that common programs never check.
const NEST: u32 = 16;

/// Code at a level `NEST` divides, dropped on a new stack where this one runs low.
struct Nested<T>(Option<T>);

impl<T> Nested<T> {
    fn get(&self) -> &T {
        self.0.as_ref().expect("code not yet dropped")
    }
}

impl<T> Drop for Nested<T> {
    fn drop(&mut self) {
        if let Some(t) = self.0.take() {
            crate::interp::eval::deep(|| drop(t));
        }
    }
}

/// A function: its frame's sizes, where its parameters go (a place, none where unread, or a
/// function argument's place), its body.
pub(crate) struct FnCode {
    name: crate::sym::Sym,
    size: Size,
    params: Box<[ParamAt]>,
    input: Option<At>,
    scope: bool,
    loops: bool,
    /// For the top level: it has a value.
    gives: bool,
    body: BlockCode,
}

#[derive(Clone, Copy)]
enum ParamAt {
    Value(Option<At>),
    Fn(u32),
}

impl FnCode {
    /// The call on the frame `own` and `cells` its arguments are bound in, its function
    /// arguments `fns`.
    fn run<'a>(&self, env: &'a Run<'a>, table: &'a Arc<Table>, own: &mut [Value], cells: &'a [Slot], fns: &mut [FnRef<'a>]) -> Result<Value, Error> {
        let mut go = || -> Result<Value, Error> {
            if !self.loops {
                return self.body.run(&mut Ctx { own: &mut *own, v: &View { env, table, plain: &[], cells, fns, next: None } });
            }
            let next = Next { made: Cell::new(Taken::No), left: RefCell::new(Left { vals: Vec::new(), fns: Vec::new(), input: None }) };
            loop {
                let r = self.body.run(&mut Ctx { own: &mut *own, v: &View { env, table, plain: &[], cells, fns, next: Some(&next) } });
                super::vars::left_for_tail_call();
                let made = next.made.replace(Taken::No);
                if r.is_err() || made == Taken::No {
                    return r;
                }
                drop_value(r?);
                if made == Taken::Left {
                    self.take_left(&mut next.left.borrow_mut(), own, cells, fns);
                }
            }
        };
        match self.scope {
            true => scoped(go),
            false => go(),
        }
    }

    #[inline(never)]
    fn take_left<'a>(&self, n: &mut Left, own: &mut [Value], cells: &[Slot], fns: &mut [FnRef<'a>]) {
        for (p, v) in self.params.iter().zip(n.vals.iter_mut()) {
            if let (ParamAt::Value(Some(at)), Some(v)) = (p, v.take()) {
                put(own, cells, *at, v);
            }
        }
        for (k, c) in n.fns.drain(..) {
            if let ParamAt::Fn(j) = self.params[k] {
                fns[j as usize] = FnRef::Val(c);
            }
        }
        match (n.input.take(), self.input) {
            (Some(v), Some(at)) => put(own, cells, at, v),
            (Some(v), None) => drop_value(v),
            (None, _) => {}
        }
    }
}

/// The closure of a step run in the frame it is written in.
pub(crate) struct ByRef {
    params: Box<[Option<At>]>,
    /// Some parameter is read.
    reads: bool,
    body: BlockCode,
    name: ir::Text,
    /// The locals and function arguments of its frame it reads, which its function value copies.
    free: Box<[At]>,
    /// The cells it reads or binds, inside its closures of steps too, but for those of `made` it binds as its
    /// own.
    cells: Box<[CellUse]>,
    /// The cells given out while its code was made; one `cells` does not list is of one of its own locals,
    /// bound only inside it, or one it does not bind.
    made: std::ops::Range<u32>,
    free_fns: Box<[u32]>,
    /// How it finds the number `Fun::id` gives, as the code made before it left it.
    id: IdCode,
    /// The function it passes on (`FnRef::resolved`).
    through: Option<Through>,
}

/// A cell a closure of a step reads or binds: whether it reads it from its frame, and whether it is
/// one of its own locals, bound only inside it.
#[derive(Clone, Copy)]
struct CellUse {
    at: At,
    reads: bool,
    own: bool,
}

/// A function of this code as a host's handle (`fun::Fun`): the function, and the one it passes
/// on (`FnRef::resolved`), whose name it has.
pub(crate) struct IrFun<'a> {
    f: FnRef<'a>,
    r: FnRef<'a>,
}

impl<'a> IrFun<'a> {
    pub(crate) fn new(f: FnRef<'a>) -> IrFun<'a> {
        IrFun { r: f.resolved(), f }
    }

    pub(crate) fn name(&self) -> String {
        self.r.name()
    }

    /// It applied to `x` in the run `env` (`Fun::call`).
    pub(crate) fn call(&self, env: &Run, x: Value) -> Result<Value, Error> {
        match &self.f {
            FnRef::ByRef(c, cx) => c.call(&cx.in_run(env), x),
            FnRef::Val(c) => call_closure(env, c, x),
            FnRef::Gone => Err(Error::new("internal error: a function argument a function value does not hold")),
        }
    }

}

/// Where the function a closure passes on is: a function argument, the closure of a step of
/// the frame, or the function value a local holds.
enum Through {
    Param(u32),
    Static(Arc<ByRef>),
    Slot(At),
}

impl ByRef {
    /// It applied to `v` in the frame `view` it is written in; it binds only cells there.
    #[inline(always)]
    fn call(&self, view: &View, v: Value) -> Result<Value, Error> {
        let mut cx = view.ctx();
        bind(&self.params, &mut [], cx.cells, v);
        self.body.run(&mut cx)
    }

    /// Whether it gives a number other than 0 for `v` in the frame `view`.
    #[inline]
    fn test(&self, view: &View, v: &Value) -> Result<bool, Error> {
        let mut cx = view.ctx();
        if self.reads {
            bind(&self.params, &mut [], cx.cells, v.clone());
        }
        match &self.body.ret {
            Ex::W(w) => {
                for s in self.body.stmts.iter() {
                    s(&mut cx)?;
                }
                Ok(w(&mut cx)? != 0)
            }
            _ => crate::host::call::nonzero(self.body.run(&mut cx)?),
        }
    }

    fn freeze(self: &Arc<ByRef>, cx: &View, shared: bool) -> Closure {
        let id = self.id.eval(cx);
        let plain = self.free.iter().filter_map(|at| match *at {
            At::Own(s) => Some((s, cx.plain[s as usize].clone())),
            _ => None,
        });
        let cells = self.cells.iter().map(|u| {
            let c = Slot::new();
            if u.reads {
                copy_cell(&cx.cells[cell(u.at)], &c);
            }
            c
        });
        let size = Size { own: cx.plain.len() as u32, cells: cx.cells.len() as u32 };
        let fns = self.free_fns.iter().map(|&k| (k, cx.fns[k as usize].freeze(false))).collect();
        let frame = Frozen { plain: plain.collect(), cells: cells.collect(), fns, size, fns_len: cx.fns.len() as u32, running: RefCell::new(None) };
        closure_of(FnValue::Frozen { code: self.clone(), frame, shared, id, table: cx.table.clone() })
    }
}

/// The closure of a function value: its frame's size, where its parameters and its copies go, and
/// its body.
pub(crate) struct CopyCode {
    size: Size,
    params: Box<[Option<At>]>,
    captures: Box<[Option<At>]>,
    body: BlockCode,
    name: ir::Text,
    id: IdCode,
}

/// A conversion of a value.
pub(crate) enum ConvCode {
    Fn(Target),
    Native(NativeFn, Arc<[Dict]>),
}

impl ConvCode {
    fn apply(&self, cx: &Ctx, v: Value) -> Result<Value, Error> {
        match self {
            ConvCode::Fn(t) => {
                let (code, table) = t.code(cx.env.passes, cx.table)?;
                if let [ParamAt::Fn(_)] = &code.params[..] {
                    let f = fn_of(v)?;
                    return with_frame(&code.size, |own, cells| {
                        let mut f = [FnRef::Val(f)];
                        cx.env.deeper(|| ir::short_name(code.name), || code.run(cx.env, table, own, cells, &mut f))
                    });
                }
                with_frame(&code.size, |own, cells| {
                    let ats = code.params.iter().filter_map(|p| match p {
                        ParamAt::Value(at) => *at,
                        ParamAt::Fn(_) => None,
                    });
                    let mut last = None;
                    for at in ats.chain(code.input) {
                        if let Some(at) = last.replace(at) {
                            put(own, cells, at, v.clone());
                        }
                    }
                    match last {
                        Some(at) => put(own, cells, at, v),
                        None => drop_value(v),
                    }
                    cx.env.deeper(|| ir::short_name(code.name), || code.run(cx.env, table, own, cells, &mut []))
                })
            }
            ConvCode::Native(f, ds) => f.call(&Call::of_ir(&NoFns { plain: &[], dicts: ds }, &[], cx.env), Last::Own(v)),
        }
    }
}

/// The instance a call runs: its number, where its code is (`Table::fns`), the definition it
/// was lowered with, the place in `Compiled::defs` a later definition of the same name takes
/// over where it is late bound (`Def::late`), and the types and dictionaries it is made for,
/// which an instance of that later definition is made for too.
pub(crate) struct Target {
    f: FnId,
    at: (usize, usize),
    def: Arc<Def>,
    late: Option<usize>,
    key: Arc<ir::InstKey>,
}

impl Target {
    fn new(f: FnId, st: &ir::State) -> Target {
        let (g, key) = st.inst_key(f).expect("an instance reserved");
        let def = st.def_of(g).clone();
        let late = def.slot.filter(|_| def.late());
        Target { f, at: Grown::<FnCode>::place(f), def, late, key: key.clone() }
    }

    /// Its code and the table that holds it, `t` the table of the code that calls it and `p`
    /// the program that runs: the code `t` holds, unless a session put a definition in an
    /// earlier one's place.
    #[inline]
    fn code<'t>(&self, p: &'t Compiled, t: &'t Arc<Table>) -> Result<(&'t FnCode, &'t Arc<Table>), Error> {
        match self.held(t) {
            Some(c) => Ok((c, t)),
            None => self.find(p, t),
        }
    }

    /// The code `t` holds for it, that of the definition its calls were lowered with, unless a
    /// session put a definition in an earlier one's place.
    #[inline]
    fn held<'t>(&self, t: &'t Table) -> Option<&'t FnCode> {
        if t.redefined.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        t.fns.at(self.at)
    }

    /// `code`: that of the definition that took the place of its own where one did; else made
    /// in `t` where `t` is the table of `p`, else in the table of `p`.
    #[cold]
    fn find<'t>(&self, p: &'t Compiled, t: &'t Arc<Table>) -> Result<(&'t FnCode, &'t Arc<Table>), Error> {
        let home = table(p);
        if let Some(d) = self.late.and_then(|i| p.defs.get(i))
            && !Arc::ptr_eq(d, &self.def)
            && d.name == self.def.name
            && d.module == self.def.module
        {
            return Ok((self.code_of(p, d)?, home));
        }
        if let Some(c) = t.fns.get(self.f) {
            return Ok((c, t));
        }
        match Arc::ptr_eq(t, home) {
            true => Ok((function(p, self.f)?, home)),
            false => Ok((self.code_of(p, &self.def)?, home)),
        }
    }

    /// The code in the table of `p` of the instance of the same types and dictionaries of the
    /// function a call of `d` runs, lowered and made where it is not yet.
    fn code_of<'p>(&self, p: &'p Compiled, d: &Arc<Def>) -> Result<&'p FnCode, Error> {
        let f = p.lower_def(d)?;
        function(p, p.reserve_instance(f, self.key.0.clone(), self.key.1.clone())?)
    }
}

/// Notes that a session put a definition of `p` in the place of an earlier one.
pub(crate) fn redefined(p: &Compiled) {
    table(p).redefined.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Notes that a session put a definition of `p` that may read a global variable in the place of
/// one that code made before calls (`Table::reads_changed`).
pub(crate) fn reads_changed(p: &Compiled) {
    p.made.1.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Gives `p` a `Table::reads_changed` of its own, which copies made after share.
pub(crate) fn reads_apart(p: &mut Compiled) {
    p.made = Made::default();
}

/// The function arguments of a call without arguments.
/// The arguments of a call without function arguments: the frame values lent to it are in and
/// the dictionaries it is given.
#[derive(Default)]
pub(crate) struct NoFns<'a> {
    plain: &'a [Value],
    dicts: &'a [Dict],
}

impl IrArgs for NoFns<'_> {
    fn len(&self) -> usize {
        0
    }

    fn run(&self, i: usize, _: Value) -> Result<Value, Error> {
        Err(Error::new(format!("internal error: argument {i} is no function")))
    }

    fn fun(&self, _: usize) -> crate::host::fun::Fun<'_> {
        unreachable!("a call without function arguments")
    }

    fn dicts(&self) -> &[Dict] {
        self.dicts
    }

    fn plain(&self) -> &[Value] {
        self.plain
    }
}

/// Where a function argument comes from: a closure of a step of the frame, a function argument
/// of the call whose frame it is, or a function value.
enum FnSrc {
    Static(Arc<ByRef>),
    Param(u32),
    Val(E),
}

impl FnSrc {
    /// The function value a source that is one gives, evaluated now; none for the others, which
    /// `get` finds in the frame.
    #[inline]
    fn pre(&self, cx: &mut Ctx) -> Result<Option<Closure>, Error> {
        match self {
            FnSrc::Val(e) => Ok(Some(fn_of(e(cx)?)?)),
            _ => Ok(None),
        }
    }

    /// The function argument, `pre` what `pre` gave.
    #[inline]
    fn get<'a>(&'a self, view: &'a View<'a>, pre: Option<Closure>) -> FnRef<'a> {
        match (self, pre) {
            (_, Some(c)) => FnRef::Val(c),
            (FnSrc::Static(c), None) => FnRef::ByRef(c, view),
            (FnSrc::Param(k), None) => view.fns[*k as usize].clone(),
            (FnSrc::Val(_), None) => FnRef::Gone,
        }
    }

    /// Its function value.
    fn value(&self, cx: &mut Ctx, shared: bool) -> Result<Closure, Error> {
        match self {
            FnSrc::Static(c) => Ok(c.freeze(&cx.view(), shared)),
            FnSrc::Param(k) => Ok(cx.fns[*k as usize].freeze(false)),
            FnSrc::Val(e) => fn_of(e(cx)?),
        }
    }
}

fn fn_of(v: Value) -> Result<Closure, Error> {
    match v {
        Value::Fn(c) => Ok(c),
        v => Err(Error::new(format!("internal error: {} where a function value is read", super::eval::kind_of(&v)))),
    }
}

/// A call's argument: a value, or a function.
enum Arg {
    Val(Ex),
    Fn(FnSrc),
    /// A branch of a built-in that chooses one (`branches`).
    Branch(Arc<BranchCode>),
    /// A value a built-in borrows, lent where it is in the frame (`View::plain`).
    Lend(u32),
}

/// The closure of a step that only a built-in choosing among its branches runs, after it
/// chose: run in the frame as the code around it is, binding its own values there.
struct BranchCode {
    params: Box<[Option<At>]>,
    body: BlockCode,
}

impl BranchCode {
    fn run(&self, cx: &mut Ctx, v: Value) -> Result<Value, Error> {
        bind(&self.params, cx.own, cx.cells, v);
        self.body.run(cx)
    }
}

/// What a statement makes of a value: one code read as a value or as a word.
pub(crate) enum Ex {
    V(E),
    W(W),
}

impl Ex {
    #[inline]
    fn eval(&self, cx: &mut Ctx) -> Result<Value, Error> {
        match self {
            Ex::V(e) => e(cx),
            Ex::W(w) => w(cx).map(Value::Word),
        }
    }

    /// Puts what it gives at `at` of the frame of `cx`.
    #[inline(always)]
    fn put_cx(&self, cx: &mut Ctx, at: At) -> Result<(), Error> {
        match (self, at) {
            (Ex::W(w), At::Own(s)) => {
                let n = w(cx)?;
                replace(&mut cx.own[s as usize], Value::Word(n));
            }
            (Ex::W(w), At::Word(s)) => {
                let n = w(cx)?;
                cx.cells[s as usize].word.set(n);
            }
            (e, at) => {
                let v = e.eval(cx)?;
                set(cx, at, v);
            }
        }
        Ok(())
    }

    /// Puts what it gives at `at` of the frame of `own` and `cells`.
    #[inline(always)]
    fn put(&self, cx: &mut Ctx, own: &mut [Value], cells: &[Slot], at: At) -> Result<(), Error> {
        match (self, at) {
            (Ex::W(w), At::Own(s)) => replace(&mut own[s as usize], Value::Word(w(cx)?)),
            (Ex::W(w), At::Word(s)) => cells[s as usize].word.set(w(cx)?),
            (e, at) => put(own, cells, at, e.eval(cx)?),
        }
        Ok(())
    }

    fn e(self) -> E {
        match self {
            Ex::V(e) => e,
            Ex::W(w) => Box::new(move |cx| w(cx).map(Value::Word)),
        }
    }

    fn w(self) -> W {
        match self {
            Ex::W(w) => w,
            Ex::V(e) => Box::new(move |cx| {
                let v = e(cx)?;
                match v {
                    Value::Word(n) => {
                        std::mem::forget(v);
                        Ok(n)
                    }
                    v => Err(no_word_of("an operand", &v)),
                }
            }),
        }
    }
}

/// The statement that stores what `ex` gives at `at`.
fn store(at: At, ex: Ex) -> S {
    match (at, ex) {
        (At::Own(s), Ex::W(w)) => Box::new(move |cx| {
            let n = w(cx)?;
            replace(&mut cx.own[s as usize], Value::Word(n));
            Ok(())
        }),
        (At::Own(s), Ex::V(e)) => Box::new(move |cx| {
            let v = e(cx)?;
            replace(&mut cx.own[s as usize], v);
            Ok(())
        }),
        (At::Word(s), Ex::W(w)) => Box::new(move |cx| {
            let n = w(cx)?;
            cx.cells[s as usize].word.set(n);
            Ok(())
        }),
        (At::Word(s), Ex::V(e)) => Box::new(move |cx| {
            let v = e(cx)?;
            put(&mut [], cx.cells, At::Word(s), v);
            Ok(())
        }),
        (At::Cell(s), Ex::W(w)) => Box::new(move |cx| {
            let n = w(cx)?;
            cx.cells[s as usize].set(Value::Word(n));
            Ok(())
        }),
        (At::Cell(s), Ex::V(e)) => Box::new(move |cx| {
            let v = e(cx)?;
            cx.cells[s as usize].set(v);
            Ok(())
        }),
    }
}

#[cfg(test)]
thread_local! {
    /// How many tuples were made in the memory of one taken apart.
    pub(crate) static MADE_IN_PLACE: Cell<usize> = const { Cell::new(0) };
    /// How many cells closures of steps bound and statements `Cc::made_after` looked at, in all code made.
    pub(crate) static LOOKED_AT: Cell<usize> = const { Cell::new(0) };
}

/// Puts `v` at `at` of the frame of `cx`.
#[inline]
fn set(cx: &mut Ctx, at: At, v: Value) {
    put(cx.own, cx.cells, at, v);
}

// Making the code of a function.

/// The code of one function being made.
struct Cc<'f> {
    f: &'f FnDef,
    poly: &'f FnDef,
    st: &'f ir::State,
    /// How many times each local is read.
    uses: Vec<u32>,
    /// The locals each statement may move, by its place (`own::last_reads`).
    moves: FastMap<usize, Vec<LocalId>>,
    /// Whether code that runs while the frame is borrowed binds each local (`mark_cells`).
    cells: Vec<bool>,
    /// The code being made is the closure of a step: it writes only cells.
    byref: bool,
    /// The cells the closures of steps being made bind, with their locals, those of the innermost last.
    bound: Vec<(At, LocalId)>,
    /// Where each local is in the frame of the code it belongs to.
    slot: Vec<Option<At>>,
    /// The sizes of the frames being made, innermost last.
    sizes: Vec<Size>,
    /// The place among the function arguments of each function parameter.
    fnp: Vec<Option<u32>>,
    statics: Vec<Option<Arc<ByRef>>>,
    /// The code of each branch (`Closure::branch`).
    branches: Vec<Option<Arc<BranchCode>>>,
    /// The function values applied where they are made, their bodies run in place.
    inline: Vec<Option<&'f ir::Closure>>,
    /// What the body of each closure of `f` reads and binds (`Closures::of`), found when first asked.
    bodies: std::cell::OnceCell<walk::Closures>,
    /// The block each temporary was bound in, by the number `seq` gives each block it makes.
    blk: Vec<u32>,
    blocks: u32,
    /// How deep the block being made is nested in the function's.
    depth: u32,
    /// How deep the code of each temporary made part of the statement reading it nests.
    nest: Vec<u32>,
    /// The locals the code of each temporary made part of the statement reading it reads; none
    /// where it may read any.
    fused_reads: Vec<Option<Box<[LocalId]>>>,
    /// The temporaries in the `fused` of a statement being made, which holds the last read first.
    fusing: Vec<bool>,
    /// The locals the statement being made takes out of their places, and its block.
    moving: Moving,
    /// The locals a function value applied in place copies when it runs (`inline`).
    pinned: Vec<bool>,
    /// The locals a call of a built-in may borrow where they are (`lend`).
    lendable: Vec<bool>,
    /// The fields the ownership pass binds to references (`Stmt::lends`), held nowhere: each read of the
    /// local reads the field of the value again.
    lent: Vec<Option<ir::Field>>,
    /// The fields that may be read so (`kept_in_place`).
    held: BTreeMap<LocalId, LocalId>,
    /// The closures of `f`, found when first asked.
    closures: std::cell::OnceCell<FastMap<LocalId, &'f ir::Closure>>,
    /// The statement being made, a read of a field, moves it out (`ir::own::fields_out`).
    takes_field: bool,
    /// The statement being made takes the value of a global variable out (`ir::Stmt::take`).
    taking: bool,
    /// Where the statement being made is written.
    site: Site,
    /// The registered source `f` is a function of.
    library: Option<&'static str>,
    /// Where each tuple made in the memory of one taken apart before it finds that memory, by the address of
    /// its `Rhs::Tuple` (`pair`).
    spare: FastMap<usize, At>,
    /// What `made_after` may still find in each block, by the block's first statement and the positions of
    /// the tuples.
    spares: FastMap<(usize, usize), Spares<'f>>,
    /// No value but a block's own is taken out of its place, lent, made part of the statement reading
    /// it or put early,
    /// and no function value is applied in place (`naively`).
    naive: bool,
}

/// The locals a statement takes out of their places, and the block it is in.
struct Moving {
    /// Each with which operand of the statement it is, by the local.
    locals: Vec<(LocalId, usize)>,
    /// The first of those operands.
    first: usize,
    block: u32,
}

impl Default for Moving {
    fn default() -> Self {
        Moving { locals: Vec::new(), first: usize::MAX, block: 0 }
    }
}

impl Moving {
    fn place(&self, l: LocalId) -> Option<usize> {
        self.locals.binary_search_by_key(&l, |(m, _)| *m).ok().map(|i| self.locals[i].1)
    }
}

/// The block whose statements are being made, as `Cc::blk` numbers it; 0 for none.
#[derive(Clone, Copy)]
struct Here(u32);

/// What `Cc::made_after` may still find in a block for tuples of some number of positions.
struct Spares<'f> {
    /// The statements making such a tuple, by place and the address of the tuple.
    tuples: Vec<(usize, usize)>,
    /// For each of `tuples` and one past them, the next at or after it that none took.
    next: Vec<usize>,
    /// The statements with blocks of which one runs, by place, each block with the place of the closure it is
    /// the body of, else of the statement; the last are dropped once none of their blocks makes one.
    holders: Vec<(usize, Vec<(usize, &'f Block)>)>,
}

impl<'f> Spares<'f> {
    fn of(stmts: impl Iterator<Item = &'f ir::Stmt>, n: usize) -> Spares<'f> {
        let (mut tuples, mut holders) = (Vec::new(), Vec::new());
        let mut branches: FastMap<LocalId, Vec<(usize, &'f Block)>> = FastMap::default();
        for (k, s) in stmts.enumerate() {
            #[cfg(test)]
            LOOKED_AT.with(|n| n.set(n.get() + 1));
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            match r {
                Rhs::Tuple(xs) if xs.len() == n => tuples.push((k, std::ptr::from_ref(r) as usize)),
                Rhs::Case(_) | Rhs::Scope(_) => holders.push((k, walk::blocks(r).map(|b| (k, b)).collect())),
                Rhs::Builtin(c) => {
                    let first = |a: &Atom| match a {
                        Atom::Local(l) => branches.get(l).and_then(|ds| ds.first()).copied(),
                        _ => None,
                    };
                    let blocks: Vec<_> = c.args.iter().chain(&c.last).filter_map(first).collect();
                    if !blocks.is_empty() {
                        holders.push((k, blocks));
                    }
                }
                Rhs::Closure(c) if c.branch => {
                    if let StmtKind::Let(l, _) = &s.kind {
                        branches.entry(*l).or_default().push((k, &c.body));
                    }
                }
                _ => {}
            }
        }
        Spares { next: (0..=tuples.len()).collect(), tuples, holders }
    }
}

impl<'f> Cc<'f> {
    /// `f` the instance whose code it makes, `poly` its function as lowered.
    fn new(f: &'f FnDef, poly: &'f FnDef, st: &'f ir::State) -> Cc<'f> {
        let n = f.locals.len();
        let mut uses = vec![0; n];
        count(&f.body, &mut uses);
        let mut moves = FastMap::default();
        let naive = naive();
        let mut cells = vec![false; n];
        mark_cells(&f.body, false, &mut cells);
        let held = held_in(f, &cells, naive);
        crate::ir::own::last_reads(f, &Default::default(), &[], &Default::default(), &mut |s, mut m| {
            if s.take
                && let StmtKind::Let(_, Rhs::Atom(Atom::Local(y))) = s.kind
                && !m.contains(&y)
            {
                m.push(y);
            }
            if !m.is_empty() && !naive {
                m.sort_unstable();
                moves.insert(std::ptr::from_ref(s) as usize, m);
            }
        }, &mut |_, _| {});
        let held = kept_in_place(f, held, &moves);
        let library = crate::host::registry::installed().source(f.span.module).map(|s| s.text);
        let lendable: Vec<bool> = f.locals.iter().map(|l| !naive && matches!(l.kind, LocalKind::Param | LocalKind::Input | LocalKind::Temp | LocalKind::ClosureParam) && !l.shared && l.ty.carrier() != Some(crate::host::rep::Carrier::Word)).collect();
        Cc { f, poly, st, uses, moves, cells, byref: false, bound: Vec::new(), slot: vec![None; n], sizes: Vec::new(), fnp: vec![None; n], statics: vec![None; n], branches: vec![None; n], inline: vec![None; n], bodies: std::cell::OnceCell::new(), blk: vec![u32::MAX; n], blocks: 0, depth: 0, nest: vec![0; n], fused_reads: vec![None; n], fusing: vec![false; n], moving: Moving::default(), pinned: vec![false; n], lendable, lent: vec![None; n], held, closures: std::cell::OnceCell::new(), takes_field: false, taking: false, site: None, library, spare: FastMap::default(), spares: FastMap::default(), naive }
    }

    /// Where an error of the call being made is: in a function of a registered source nowhere, so that it
    /// is at the program's call of that function, but for a built-in declared `@at`.
    fn failure_site(&self, at: bool) -> Site {
        let of_library = |w: &crate::parse::source::Written| self.library.is_some_and(|t| std::ptr::eq(t, w.parts().0));
        self.site.clone().filter(|w| at || !of_library(w))
    }

    fn function(mut self) -> R<FnCode> {
        let f = self.f;
        self.sizes.push(Size::default());
        let mut nfns = 0;
        let mut params = Vec::new();
        for p in &f.params {
            params.push(match p.kind {
                ParamKind::Fn => {
                    self.fnp[p.local as usize] = Some(nfns);
                    nfns += 1;
                    ParamAt::Fn(nfns - 1)
                }
                ParamKind::Value => ParamAt::Value(self.slot_if_read(p.local)),
            });
        }
        let input = f.input.and_then(|l| self.slot_if_read(l));
        let body = self.block(&f.body)?;
        let size = self.sizes.pop().expect("a frame");
        Ok(FnCode { name: f.name, size, params: params.into(), input, scope: f.scope, loops: f.loops, gives: f.body.ret != Atom::Nothing, body })
    }

    fn slot(&mut self, l: LocalId) -> At {
        if let Some(at) = self.slot[l as usize] {
            return at;
        }
        let num = self.local(l).ty.carrier() == Some(crate::host::rep::Carrier::Word);
        let fr = self.sizes.last_mut().expect("a frame");
        let at = match self.cells[l as usize] {
            true if num => {
                fr.cells += 1;
                At::Word(fr.cells - 1)
            }
            true => {
                fr.cells += 1;
                At::Cell(fr.cells - 1)
            }
            false => {
                fr.own += 1;
                At::Own(fr.own - 1)
            }
        };
        self.slot[l as usize] = Some(at);
        at
    }

    fn slot_if_read(&mut self, l: LocalId) -> Option<At> {
        (self.uses[l as usize] > 0).then(|| self.slot(l))
    }

    /// Where the code being made binds `l`: a cell where it is the closure of a step.
    fn target(&mut self, l: LocalId) -> R<At> {
        match self.slot(l) {
            At::Own(_) if self.byref => Err(format!("the closure of a step binds the local {l} of its frame, which is no cell")),
            at => {
                if self.byref {
                    self.bound.push((at, l));
                }
                Ok(at)
            }
        }
    }

    fn target_if_read(&mut self, l: LocalId) -> R<Option<At>> {
        match self.uses[l as usize] > 0 {
            true => self.target(l).map(Some),
            false => Ok(None),
        }
    }

    fn local(&self, l: LocalId) -> &'f ir::Local {
        self.f.local(l)
    }

    /// Whether `l` is a function variable: of a function type as lowered, so that one an
    /// instance gives a function type holds a value; one `mono` adds is as the instance has it.
    fn is_fn(&self, l: LocalId) -> bool {
        let t = self.poly.locals.get(l as usize).unwrap_or_else(|| self.local(l));
        matches!(t.ty, Ty::Fn(..))
    }

    /// A local the code may bind again while a value read of it waits.
    fn mutable(&self, l: LocalId) -> bool {
        matches!(self.local(l).kind, LocalKind::Var | LocalKind::Capture) || self.local(l).shared
    }

    // Blocks.

    fn block(&mut self, b: &'f Block) -> R<BlockCode> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b));
        }
        let stmts: Vec<&'f ir::Stmt> = b.stmts.iter().collect();
        self.depth += 1;
        let code = self.seq(&stmts, &b.ret);
        self.depth -= 1;
        match self.depth % NEST {
            0 if self.depth > 0 => code.map(BlockCode::nested),
            _ => code,
        }
    }

    /// The code of `stmts`, then the value of `ret`.
    fn seq(&mut self, stmts: &[&'f ir::Stmt], ret: &Atom) -> R<BlockCode> {
        self.find_inline(stmts);
        let all_ops: Vec<Vec<Option<LocalId>>> = stmts.iter().map(|st| self.operands(st)).collect();
        let mut direct: Vec<LocalId> = all_ops.iter().flatten().flatten().copied().collect();
        if let Atom::Local(l) = ret {
            direct.push(*l);
        }
        direct.sort_unstable();
        let mut out: Vec<S> = Vec::new();
        let mut pending: Vec<(LocalId, Opd)> = Vec::new();
        self.blocks += 1;
        let here = Here(self.blocks);
        let outer = std::mem::take(&mut self.moving);
        let taken = {
            let closures = || {
                self.closures.get_or_init(|| {
                    let mut all = FastMap::default();
                    crate::ir::own::collect_closures(&self.f.body, &mut all);
                    all
                })
            };
            let fields = crate::ir::own::fields_out(stmts, &self.f.locals, closures, &self.held, |i, x| self.moved(stmts[i], &all_ops[i], here).place(x).is_some());
            let mut out: Vec<usize> = fields.into_iter().flatten().filter(|(_, out)| *out).map(|(i, _)| i).collect();
            out.sort_unstable();
            out
        };
        let mut i = 0;
        while i < stmts.len() {
            let st = stmts[i];
            self.moving = self.moved(st, &all_ops[i], here);
            self.takes_field = taken.binary_search(&i).is_ok();
            self.taking = st.take;
            self.site = st.span.as_ref().and_then(|s| s.text.written()).cloned();
            i += 1;
            match &st.kind {
                StmtKind::Let(l, Rhs::Closure(c)) if c.branch => {
                    let params = c.params.iter().map(|p| self.target_if_read(*p)).collect::<R<_>>()?;
                    let body = self.block(&c.body)?;
                    self.branches[*l as usize] = Some(Arc::new(BranchCode { params, body }));
                    continue;
                }
                StmtKind::Let(l, Rhs::Closure(c)) if c.kind == ClosureKind::ByRef => {
                    let code = self.by_ref(c)?;
                    self.statics[*l as usize] = Some(Arc::new(code));
                    continue;
                }
                StmtKind::Let(l, Rhs::Closure(_)) if self.inline[*l as usize].is_some() => continue,
                StmtKind::Let(l, Rhs::Field(x)) if self.lent_field(*l, x, &pending) => {
                    self.lent[*l as usize] = Some(x.clone());
                    self.blk[*l as usize] = here.0;
                    continue;
                }
                _ => {}
            }
            let k = self.consumable(&pending, &all_ops[i - 1]);
            let mut fused = pending.split_off(pending.len() - k);
            let mut nest = fused.iter().map(|(l, _)| self.nest[*l as usize]).max().map_or(1, |n| n + 1);
            // An error of an argument that is nowhere (`failure_site`) must not be at the `@at` call it is for.
            let placed = matches!(&st.kind, StmtKind::Let(_, Rhs::Builtin(c)) | StmtKind::Do(Rhs::Builtin(c)) if self.library.is_some() && c.callee.id.and_then(by_id).is_some_and(|b| b.sig.at));
            if nest >= NEST || placed {
                pending.append(&mut fused);
                self.store(&mut pending, &mut out)?;
                nest = 1;
            }
            self.fuse(&mut fused);
            let deferred = match &st.kind {
                StmtKind::Let(l, _) => (!self.naive || *ret == Atom::Local(*l)) && self.local(*l).kind == LocalKind::Temp && self.uses[*l as usize] == 1 && direct.binary_search(l).is_ok() && !self.is_static(*l),
                _ => false,
            };
            let code: Option<S> = match &st.kind {
                StmtKind::Let(l, r) if deferred => {
                    self.fused_reads[*l as usize] = self.reads_of(r, &all_ops[i - 1]);
                    let ex = self.rhs(r, &mut fused, here)?;
                    pending.push((*l, ex));
                    self.nest[*l as usize] = nest;
                    None
                }
                StmtKind::Let(l, r) => {
                    let ex = self.rhs(r, &mut fused, here)?.ex();
                    Some(match self.target_if_read(*l)? {
                        Some(at) => store(at, ex),
                        None => {
                            let e = ex.e();
                            Box::new(move |cx| e(cx).map(drop))
                        }
                    })
                }
                StmtKind::Do(r) => {
                    let e = self.rhs(r, &mut fused, here)?.ex().e();
                    Some(Box::new(move |cx| e(cx).map(drop)))
                }
                StmtKind::SetGlobal(g, a) => {
                    let e = self.operand(a, &mut fused, here)?.e();
                    let i = self.st.global_var(*g);
                    Some(Box::new(move |cx| {
                        let v = e(cx)?;
                        super::vars::bind(i, v);
                        Ok(())
                    }))
                }
                StmtKind::Unpack(ls, a) => {
                    let (moved, own) = match a {
                        Atom::Local(l) if self.fusing[*l as usize] => (true, None),
                        Atom::Local(l) if self.takes(*l, here) => (true, self.own_place(*l)),
                        _ => (false, None),
                    };
                    let e = self.operand(a, &mut fused, here)?.e();
                    let at: Vec<Option<At>> = ls.iter().map(|l| l.map_or(Ok(None), |l| self.target_if_read(l))).collect::<R<_>>()?;
                    let spare = match moved && !self.naive {
                        true => self.pair(stmts, i, ls.len(), own),
                        false => None,
                    };
                    #[inline(never)]
                    fn copy(cx: &mut Ctx, at: &[Option<At>], vs: &[Value]) {
                        for (s, v) in at.iter().zip(vs) {
                            if let Some(at) = s {
                                set(cx, *at, v.clone());
                            }
                        }
                    }
                    let no_tuple = || Error::new("internal error: a tuple taken apart is no tuple");
                    Some(match spare {
                        None => Box::new(move |cx| {
                            let Value::Tuple(vs) = e(cx)? else { return Err(no_tuple()) };
                            for (s, v) in at.iter().zip(vs.iter()) {
                                if let Some(at) = s {
                                    set(cx, *at, v.clone());
                                }
                            }
                            Ok(())
                        }),
                        Some(keep) => Box::new(move |cx| {
                            let Value::Tuple(mut vs) = e(cx)? else { return Err(no_tuple()) };
                            let Some(f) = Rc::get_mut(&mut vs) else {
                                copy(cx, &at, &vs);
                                return Ok(());
                            };
                            for (s, v) in at.iter().zip(f.iter_mut()) {
                                let v = std::mem::take(v);
                                match s {
                                    Some(at) => set(cx, *at, v),
                                    None => drop_value(v),
                                }
                            }
                            set(cx, keep, Value::Tuple(vs));
                            Ok(())
                        }),
                    })
                }
            };
            if !fused.is_empty() {
                return Err("an operand made part of a statement that does not read it".into());
            }
            if let Some(code) = code {
                self.store(&mut pending, &mut out)?;
                out.push(code);
            }
            if let StmtKind::Let(l, _) = &st.kind {
                self.blk[*l as usize] = here.0;
            }
        }
        let ops = vec![match ret {
            Atom::Local(l) => Some(*l),
            _ => None,
        }];
        let k = self.consumable(&pending, &ops);
        let mut fused = pending.split_off(pending.len() - k);
        self.store(&mut pending, &mut out)?;
        self.moving = outer;
        self.fuse(&mut fused);
        let ret = self.operand(ret, &mut fused, here)?;
        Ok(BlockCode { stmts: out.into(), ret })
    }

    /// The place where an unpack at `from - 1` of `stmts`, which moves its tuple of `n` positions, keeps the
    /// tuple's memory for the first tuple of as many made after it that no other takes: in `stmts`, else in
    /// the blocks, of which one runs, of the last later statement where one of them makes one.
    fn pair(&mut self, stmts: &[&'f ir::Stmt], from: usize, n: usize, own: Option<At>) -> Option<At> {
        let mut found = Vec::new();
        if !self.made_after(stmts.iter().copied(), from, n, &mut found) {
            return None;
        }
        let fr = self.sizes.last_mut().expect("a frame");
        let at = match (own, self.byref) {
            (Some(at), _) => at,
            (None, false) => {
                fr.own += 1;
                At::Own(fr.own - 1)
            }
            (None, true) => {
                fr.cells += 1;
                let at = At::Cell(fr.cells - 1);
                self.bound.push((at, LocalId::MAX));
                at
            }
        };
        found.into_iter().for_each(|r| _ = self.spare.insert(r, at));
        Some(at)
    }

    /// The own place of the frame of `l`, which the statement being made takes it out of, where no code binds
    /// it again before the statement runs again: the memory of the tuple it holds may be kept there.
    fn own_place(&mut self, l: LocalId) -> Option<At> {
        match self.lent[l as usize].is_none() && !self.mutable(l) && !self.byref {
            true => Some(self.slot(l)).filter(|at| matches!(at, At::Own(_))),
            false => None,
        }
    }

    /// Whether `stmts` from `from` on make a tuple of `n` positions as `pair` finds it, each found added to
    /// `found`.
    fn made_after(&mut self, stmts: impl Iterator<Item = &'f ir::Stmt> + Clone, from: usize, n: usize, found: &mut Vec<usize>) -> bool {
        let Some(first) = stmts.clone().next() else { return false };
        let key = (std::ptr::from_ref(first) as usize, n);
        let s = self.spares.entry(key).or_insert_with(|| Spares::of(stmts, n));
        let mut k = s.tuples.partition_point(|(at, _)| *at < from);
        while s.next[k] != k {
            let up = s.next[s.next[k]];
            s.next[k] = up;
            k = up;
        }
        if k < s.tuples.len() {
            s.next[k] = k + 1;
            found.push(s.tuples[k].1);
            return true;
        }
        let mut h = s.holders.len();
        while h > 0 {
            h -= 1;
            let s = &self.spares[&key];
            let (at, ref blocks) = s.holders[h];
            #[cfg(test)]
            LOOKED_AT.with(|n| n.set(n.get() + 1));
            if at < from {
                break;
            }
            let all = blocks.iter().all(|(made, _)| *made >= from);
            let blocks: Vec<&'f Block> = blocks.iter().filter(|(made, _)| *made >= from).map(|(_, b)| *b).collect();
            let mut any = false;
            for b in blocks {
                any |= crate::interp::eval::deep(|| self.made_after(b.stmts.iter(), 0, n, found));
            }
            if any {
                return true;
            }
            let s = self.spares.get_mut(&key).expect("the spares of the block");
            if all && h + 1 == s.holders.len() {
                s.holders.pop();
            }
        }
        false
    }

    /// Whether `l`, bound to the field `x`, is read from the value at each read (`kept_in_place`), the value
    /// being held in a place of the frame.
    fn lent_field(&self, l: LocalId, x: &ir::Field, pending: &[(LocalId, Opd)]) -> bool {
        let Atom::Local(on) = x.on else { return false };
        self.held.contains_key(&l) && !self.fusing[on as usize] && !pending.iter().any(|(p, _)| *p == on)
    }

    /// The local whose place holds the value a field read in place reads, for `l`.
    fn held_in(&self, mut l: LocalId) -> LocalId {
        while let Some(ir::Field { on: Atom::Local(on), .. }) = &self.lent[l as usize] {
            l = *on;
        }
        l
    }

    /// Whether the statement being made takes a local out of a place the code of the temporary `l` reads,
    /// before the operand `before` of it.
    fn taken_before(&self, l: LocalId, before: usize) -> bool {
        let m = &self.moving;
        m.first < before
            && match &self.fused_reads[l as usize] {
                Some(ls) => ls.iter().any(|l| m.place(*l).is_some_and(|p| p < before)),
                None => true,
            }
    }

    /// How the closure of the rule `id` made here finds its number.
    fn id_code(&mut self, id: IdRule) -> IdCode {
        match id {
            IdRule::None => IdCode::None,
            IdRule::Fixed(k) => IdCode::Fixed(self.st.serial(k)),
            IdRule::Same(l) => {
                if let Some(k) = self.fnp[l as usize] {
                    return IdCode::Param(k);
                }
                if let Some(c) = &self.statics[l as usize] {
                    return c.id;
                }
                IdCode::Slot(self.slot(l))
            }
        }
    }

    /// Makes the values `pending` waited with, in order, the `fused` of a statement.
    fn fuse(&mut self, fused: &mut [(LocalId, Opd)]) {
        fused.reverse();
        fused.iter().for_each(|(l, _)| self.fusing[*l as usize] = true);
    }

    /// The statements that store the values `pending` waits with, in order.
    fn store(&mut self, pending: &mut Vec<(LocalId, Opd)>, out: &mut Vec<S>) -> R<()> {
        for (l, ex) in pending.drain(..) {
            out.push(store(self.target(l)?, ex.ex()));
        }
        Ok(())
    }

    /// How many of the last values `pending` waits with the statement reading `ops` in order may
    /// compute itself, in their order, before any variable it reads, and not after it takes a local
    /// one of them reads out of its place.
    fn consumable(&self, pending: &[(LocalId, Opd)], ops: &[Option<LocalId>]) -> usize {
        let first_var = ops.iter().position(|o| o.is_some_and(|l| self.mutable(l)));
        let mut k = 0;
        let mut before = ops.len();
        for (l, _) in pending.iter().rev() {
            // Nothing reads it a second time.
            match ops[..before].iter().rposition(|o| *o == Some(*l)) {
                Some(p) if first_var.is_none_or(|v| p < v) && !self.taken_before(*l, p) => {
                    k += 1;
                    before = p;
                }
                _ => break,
            }
        }
        k
    }

    /// The locals of the frame the code of `r`, reading `ops`, reads; none where it may read any.
    fn reads_of(&self, r: &Rhs, ops: &[Option<LocalId>]) -> Option<Box<[LocalId]>> {
        if !matches!(r, Rhs::Atom(_) | Rhs::Global(..) | Rhs::Call(_) | Rhs::Builtin(_) | Rhs::Same(..) | Rhs::Method(_) | Rhs::Tag(_) | Rhs::Field(_) | Rhs::Change(_) | Rhs::Tuple(_) | Rhs::Convert(..)) {
            return None;
        }
        let mut out = Vec::new();
        for l in ops.iter().flatten() {
            match self.touch(&Atom::Local(*l)) {
                Touch::Locals(ls) => out.extend(ls),
                Touch::Any => return None,
            }
        }
        Some(out.into())
    }

    fn is_static(&self, l: LocalId) -> bool {
        self.statics[l as usize].is_some() || self.branches[l as usize].is_some() || self.fnp[l as usize].is_some() || self.inline[l as usize].is_some()
    }

    /// Marks the function values of `b` applied once in place, where they are made, as the
    /// next statements apply them (`generate`'s `inline_apply`).
    fn find_inline(&mut self, stmts: &[&'f ir::Stmt]) {
        if self.naive {
            return;
        }
        let mut applied: FastMap<LocalId, usize> = FastMap::default();
        for (j, st) in stmts.iter().enumerate().rev() {
            if let StmtKind::Let(_, Rhs::Apply(a)) = &st.kind
                && let Atom::Local(f) = a.f
            {
                applied.insert(f, j);
            }
        }
        for (i, st) in stmts.iter().enumerate() {
            let StmtKind::Let(l, Rhs::Closure(c)) = &st.kind else { continue };
            if c.kind != ClosureKind::Copy || self.uses[*l as usize] != 1 {
                continue;
            }
            let Some(&j) = applied.get(l).filter(|j| **j > i) else { continue };
            if stmts[i + 1..j].iter().any(|later| c.captures.iter().any(|(o, _)| walk::any_bound(later, &mut |l| l == *o))) {
                continue;
            }
            let StmtKind::Let(_, Rhs::Apply(a)) = &stmts[j].kind else { continue };
            if a.args.len() >= c.params.len() {
                self.inline[*l as usize] = Some(c);
                c.captures.iter().for_each(|(o, _)| self.pinned[*o as usize] = true);
            }
        }
    }

    /// The locals `st`, which reads `ops`, takes out of their places: those `own::last_reads`
    /// finds it may move that it reads once and that no function value applied in place copies,
    /// since that one reads them where it is applied.
    fn moved(&self, st: &ir::Stmt, ops: &[Option<LocalId>], here: Here) -> Moving {
        let mut out = Moving { block: here.0, ..Moving::default() };
        let Some(ms) = self.moves.get(&(std::ptr::from_ref(st) as usize)) else { return out };
        let moved = |l: &LocalId| !self.pinned[*l as usize] && ms.binary_search(l).is_ok();
        out.locals = ops.iter().enumerate().filter_map(|(i, o)| o.filter(moved).map(|l| (l, i))).collect();
        out.locals.sort_unstable();
        if out.locals.windows(2).any(|w| w[0].0 == w[1].0) {
            out.locals = out.locals.chunk_by(|a, b| a.0 == b.0).filter(|r| r.len() == 1).map(|r| r[0]).collect();
        }
        out.first = out.locals.iter().map(|(_, i)| *i).min().unwrap_or(usize::MAX);
        out
    }

    /// The locals a statement reads itself, in the order it reads them; `None` for a literal.
    fn operands(&self, st: &'f ir::Stmt) -> Vec<Option<LocalId>> {
        let mut out = Vec::new();
        let mut add = |a: &Atom| out.push(match a {
            Atom::Local(l) => Some(*l),
            _ => None,
        });
        match &st.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => match r {
                Rhs::Apply(a) => match a.f {
                    Atom::Local(f) if let Some(c) = self.inline[f as usize] => {
                        a.args.iter().for_each(&mut add);
                        c.captures.iter().for_each(|(o, _)| add(&Atom::Local(*o)));
                    }
                    _ => {
                        add(&a.f);
                        a.args.iter().for_each(&mut add);
                    }
                },
                Rhs::Closure(c) if c.kind == ClosureKind::ByRef => {}
                r => walk::atoms(r, &mut add),
            },
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => add(a),
        }
        out
    }

    // Values.

    /// The code of `a` read by a statement: the value waiting for it in `fused`, else its place's,
    /// taken where `here` binds it and nothing else reads it.
    fn operand(&mut self, a: &Atom, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        self.opd(a, fused, here).map(Opd::ex)
    }

    /// `operand`, a number read in place left a `Leaf`.
    fn opd(&mut self, a: &Atom, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Opd> {
        let l = match a {
            Atom::Word(n, _) => return Ok(Opd::L(Leaf::Const(*n))),
            Atom::Float(x, _) => {
                let x = *x;
                return Ok(Opd::Ex(Ex::V(Box::new(move |_| Ok(Value::Float(x))))));
            }
            Atom::Lit(i) => {
                let i = *i as usize;
                return Ok(Opd::Ex(Ex::V(Box::new(move |cx| cx.env.cx.shared.literal(i)))));
            }
            Atom::Nothing => return Ok(Opd::Ex(Ex::V(Box::new(|_| Ok(Value::Nothing))))),
            Atom::Local(l) => *l,
        };
        if self.fusing[l as usize]
            && let Some(i) = fused.iter().rposition(|(x, _)| *x == l)
        {
            self.fusing[l as usize] = false;
            return Ok(fused.remove(i).1);
        }
        if let Some(x) = self.lent[l as usize].clone() {
            let taking = std::mem::replace(&mut self.takes_field, false);
            let e = self.field(&x, fused, here);
            self.takes_field = taking;
            return Ok(Opd::Ex(e?));
        }
        if self.is_fn(l) && (self.statics[l as usize].is_some() || self.fnp[l as usize].is_some()) {
            let src = self.fn_src(a, fused, here)?;
            return Ok(Opd::Ex(Ex::V(Box::new(move |cx| src.value(cx, false).map(Value::Fn)))));
        }
        if self.inline[l as usize].is_some() {
            return Err("a function value applied in place read as a value".into());
        }
        let at = self.slot(l);
        let take = self.takes(l, here);
        Ok(Opd::Ex(match (at, self.byref, take, self.local(l).ty.carrier() == Some(crate::host::rep::Carrier::Word)) {
            (At::Own(s), false, _, true) => return Ok(Opd::L(Leaf::Own(s))),
            (At::Own(s), true, _, true) => return Ok(Opd::L(Leaf::Plain(s))),
            (At::Own(s), false, true, false) => Ex::V(Box::new(move |cx| Ok(std::mem::replace(&mut cx.own[s as usize], Value::Nothing)))),
            (At::Own(s), false, false, false) => Ex::V(Box::new(move |cx| Ok(cx.own[s as usize].clone()))),
            (At::Own(s), true, _, false) => Ex::V(Box::new(move |cx| Ok(cx.plain[s as usize].clone()))),
            (At::Word(s), _, _, _) => Ex::W(Box::new(move |cx| Ok(cx.cells[s as usize].word.get()))),
            (At::Cell(s), _, _, true) => Ex::W(Box::new(move |cx| word(&cx.cells[s as usize].val.borrow()))),
            (At::Cell(s), _, true, false) => Ex::V(Box::new(move |cx| Ok(cx.cells[s as usize].take()))),
            (At::Cell(s), _, false, false) => Ex::V(Box::new(move |cx| Ok(cx.cells[s as usize].get()))),
        }))
    }

    fn fn_src(&mut self, a: &Atom, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<FnSrc> {
        if let Atom::Local(l) = a
            && !self.fusing[*l as usize]
        {
            if let Some(c) = &self.statics[*l as usize] {
                return Ok(FnSrc::Static(c.clone()));
            }
            if let Some(k) = self.fnp[*l as usize] {
                return Ok(FnSrc::Param(k));
            }
        }
        Ok(FnSrc::Val(self.operand(a, fused, here)?.e()))
    }

    fn rhs(&mut self, r: &'f Rhs, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Opd> {
        Ok(Opd::Ex(match r {
            Rhs::Atom(a) => return self.opd(a, fused, here),
            Rhs::Global(g) if !self.taking => {
                let i = self.st.global_var(*g);
                Ex::V(Box::new(move |_| Ok(super::vars::value(i))))
            }
            Rhs::Global(g) => {
                let i = self.st.global_var(*g);
                Ex::V(Box::new(move |cx| Ok(super::vars::take(i, cx.table.reads_changed.load(std::sync::atomic::Ordering::Relaxed)))))
            }
            Rhs::Call(c) => self.call(c, fused, here)?,
            Rhs::Builtin(b) => self.builtin(b, fused, here)?,
            Rhs::Same(a, b) if [a, b].iter().all(|x| match x {
                Atom::Word(..) => true,
                Atom::Local(l) => self.local(*l).ty.carrier() == Some(crate::host::rep::Carrier::Word),
                _ => false,
            }) => {
                let (a, b) = (self.opd(a, fused, here)?, self.opd(b, fused, here)?);
                Ex::W(words2(a, b, |a, b| Ok(u64::from(a == b))))
            }
            Rhs::Same(a, b) => {
                let (a, b) = (self.operand(a, fused, here)?.e(), self.operand(b, fused, here)?.e());
                Ex::W(Box::new(move |cx| Ok(u64::from(a(cx)?.same(&b(cx)?)))))
            }
            Rhs::Method(m) => self.method(m, fused, here)?,
            Rhs::Case(c) => self.case(c, fused, here)?,
            Rhs::Tag(t) => {
                let id = t.name;
                match &t.value {
                    None => Ex::V(Box::new(move |_| Ok(Value::Sum(id, None)))),
                    Some(a) if t.positions => {
                        let e = self.operand(a, fused, here)?.e();
                        Ex::V(Box::new(move |cx| match e(cx)? {
                            Value::Tuple(vs) => Ok(Value::Tag(id, vs)),
                            _ => Err(Error::new("internal error: a tag that holds positions given no tuple")),
                        }))
                    }
                    Some(a) => {
                        let e = self.operand(a, fused, here)?.e();
                        Ex::V(Box::new(move |cx| Ok(Value::Sum(id, Some(Rc::new(e(cx)?.into()))))))
                    }
                }
            }
            Rhs::Field(x) => self.field(x, fused, here)?,
            Rhs::Change(c) => self.change(c, fused, here)?,
            Rhs::Tuple(xs) => {
                let es: Vec<E> = xs.iter().map(|a| self.operand(a, fused, here).map(Ex::e)).collect::<R<_>>()?;
                match self.spare.get(&(std::ptr::from_ref(r) as usize)) {
                    None => Ex::V(Box::new(move |cx| Ok(Value::Tuple(Rc::new(Fields::try_of(es.len(), |k| es[k](cx))?.into()))))),
                    Some(&keep) => Ex::V(Box::new(move |cx| {
                        let kept = match keep {
                            At::Own(s) => std::mem::take(&mut cx.own[s as usize]),
                            at => cx.cells[cell(at)].take(),
                        };
                        let fs = Fields::try_of(es.len(), |k| es[k](cx))?;
                        if let Value::Tuple(mut vs) = kept
                            && let Some(f) = Rc::get_mut(&mut vs)
                        {
                            **f = fs;
                            #[cfg(test)]
                            MADE_IN_PLACE.with(|n| n.set(n.get() + 1));
                            return Ok(Value::Tuple(vs));
                        }
                        Ok(Value::Tuple(Rc::new(fs.into())))
                    })),
                }
            }
            Rhs::Closure(c) => self.copy_value(c, fused, here)?,
            Rhs::Apply(a) => self.apply(a, fused, here)?,
            Rhs::Freeze(a) => {
                let src = self.fn_src(a, fused, here)?;
                Ex::V(Box::new(move |cx| src.value(cx, false).map(Value::Fn)))
            }
            Rhs::Convert(c, a) => {
                let e = self.operand(a, fused, here)?.e();
                let conv = self.conv(c)?;
                Ex::V(Box::new(move |cx| {
                    let v = e(cx)?;
                    conv.apply(cx, v)
                }))
            }
            Rhs::Scope(b) => {
                let b = self.block(b)?;
                Ex::V(Box::new(move |cx| scoped(|| b.run(cx))))
            }
            Rhs::Define(g, b) => {
                let b = self.block(b)?;
                let i = self.st.global_var(*g);
                Ex::V(Box::new(move |cx| {
                    let v = b.run(cx)?;
                    super::vars::bind(i, v);
                    Ok(Value::Nothing)
                }))
            }
        }))
    }

    /// The field `x`, read where its value is.
    fn field(&mut self, x: &ir::Field, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let Atom::Local(l) = x.on else { return Err("a field of no local".into()) };
        let at = x.at.clone();
        if self.fusing[l as usize] || self.lent[l as usize].is_some() {
            let e = self.operand(&x.on, fused, here)?.e();
            return Ok(Ex::V(Box::new(move |cx| field_of(&e(cx)?, &at))));
        }
        Ok(match (self.slot(l), self.byref, self.takes_field) {
            (At::Own(s), false, true) => Ex::V(Box::new(move |cx| field_out(&mut cx.own[s as usize], &at))),
            (At::Own(s), false, false) => Ex::V(Box::new(move |cx| field_of(&cx.own[s as usize], &at))),
            (At::Own(s), true, _) => Ex::V(Box::new(move |cx| field_of(&cx.plain[s as usize], &at))),
            (At::Cell(s), _, true) => Ex::V(Box::new(move |cx| field_out(&mut cx.cells[s as usize].val.borrow_mut(), &at))),
            (At::Cell(s), _, false) => Ex::V(Box::new(move |cx| field_of(&cx.cells[s as usize].val.borrow(), &at))),
            (At::Word(_), ..) => return Err("a field of a number".into()),
        })
    }

    fn change(&mut self, c: &ir::Change, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let es: Vec<E> = c.with.iter().map(|(a, _)| self.operand(a, fused, here).map(Ex::e)).collect::<R<_>>()?;
        let on = self.operand(&c.on, fused, here)?.e();
        let (_, first) = c.with.first().ok_or("a change of nothing")?;
        if c.from.is_some() {
            let mut order = vec![0; first[0].of];
            c.with.iter().enumerate().for_each(|(k, (_, at))| order[at[0].at] = k);
            let (tag, order): (_, Box<[usize]>) = (first[0].tag, order.into());
            return Ok(Ex::V(Box::new(move |cx| with_own(es.len() as u32, |vs| {
                for (v, e) in vs.iter_mut().zip(&es) {
                    *v = e(cx)?;
                }
                made_in(on(cx)?, tag, &order, vs)
            }))));
        }
        let puts: Box<[Puts]> = first.iter().enumerate().map(|(t, p)| {
            let mut at: Vec<(usize, usize)> = c.with.iter().enumerate().map(|(k, (_, at))| (at[t].at, k)).collect();
            at.sort_unstable();
            Puts { tag: p.tag, whole: p.of == 1, at: at.into() }
        }).collect();
        Ok(Ex::V(match <[E; 1]>::try_from(es) {
            Ok([e]) => Box::new(move |cx| {
                let v = e(cx)?;
                changed(on(cx)?, &puts, &mut [v])
            }),
            Err(es) => Box::new(move |cx| with_own(es.len() as u32, |vs| {
                for (v, e) in vs.iter_mut().zip(&es) {
                    *v = e(cx)?;
                }
                changed(on(cx)?, &puts, vs)
            })),
        }))
    }

    // Calls.

    /// Whether the statement being made, in the block `here`, takes `l` out of its place.
    fn takes(&self, l: LocalId, here: Here) -> bool {
        (!self.naive && self.uses[l as usize] == 1 && self.blk[l as usize] == here.0 && self.local(l).kind == LocalKind::Temp) || (self.moving.block == here.0 && self.moving.place(l).is_some())
    }

    /// The place in the frame of what `a` reads, for a call of a built-in that only borrows
    /// it, where reading it would copy it: a local of the frame's own values that `lendable`
    /// allows.
    fn lend(&mut self, a: &Atom, here: Here) -> Option<u32> {
        let Atom::Local(l) = *a else { return None };
        if !self.lends(l) || self.lent[l as usize].is_some() || self.takes(l, here) {
            return None;
        }
        match self.slot(l) {
            At::Own(s) => Some(s),
            _ => None,
        }
    }

    /// Whether a call of a built-in may borrow `l` where it is: bound once, not copied as a
    /// word, held in the frame's own values.
    fn lends(&self, l: LocalId) -> bool {
        self.lendable[l as usize] && !self.cells[l as usize] && !self.is_fn(l) && self.inline[l as usize].is_none()
    }

    fn arg(&mut self, a: &Atom, function: bool, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Arg> {
        Ok(match function {
            true => Arg::Fn(self.fn_src(a, fused, here)?),
            false => Arg::Val(self.operand(a, fused, here)?),
        })
    }

    fn call(&mut self, c: &'f ir::Call, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let site = self.failure_site(false);
        let reads: Vec<Touch> = match c.tail {
            Tail::Loop { .. } => c.args.iter().chain([&c.input]).map(|a| self.touch(a)).collect(),
            Tail::No => Vec::new(),
        };
        let mut args = Vec::new();
        for a in &c.args {
            let function = matches!(a, Atom::Local(l) if self.is_fn(*l));
            args.push(self.arg(a, function, fused, here)?);
        }
        let input = match c.input {
            Atom::Nothing => None,
            ref a => Some(self.operand(a, fused, here)?),
        };
        let code = CallCode { target: Target::new(c.f, self.st), args: args.into(), input, depth: c.depth };
        Ok(Ex::V(match c.tail {
            Tail::No => Box::new(move |cx| code.run(cx).map_err(|e| at_site(e, &site))),
            Tail::Loop { through } => {
                let params: Vec<Option<bool>> = self.f.params.iter().zip(&c.args).map(|(p, a)| match p.kind {
                    ParamKind::Value => None,
                    ParamKind::Fn => Some(through || *a == Atom::Local(p.local)),
                }).collect();
                match self.tail_puts(c, &params, &reads) {
                    Some((mut puts, input)) => {
                        for (p, a) in puts.iter_mut().zip(&code.args) {
                            if let (Put::Later(at), Arg::Val(Ex::W(_))) = (*p, a) {
                                *p = Put::LaterWord(at);
                            }
                        }
                        let vals = puts.iter().any(|p| matches!(p, Put::Later(_)));
                        let words = puts.iter().any(|p| matches!(p, Put::LaterWord(_)));
                        match (vals, words) {
                            (false, false) => Box::new(move |cx| code.tail_in_frame::<0, 0>(cx, &puts, input)),
                            (false, true) => Box::new(move |cx| code.tail_in_frame::<0, LATER>(cx, &puts, input)),
                            (true, false) => Box::new(move |cx| code.tail_in_frame::<LATER, 0>(cx, &puts, input)),
                            (true, true) => Box::new(move |cx| code.tail_in_frame::<LATER, LATER>(cx, &puts, input)),
                        }
                    }
                    None => Box::new(move |cx| code.tail(cx, &params)),
                }
            }
        }))
    }

    /// What evaluating `a` as an operand of the statement being made may read of the frame.
    fn touch(&self, a: &Atom) -> Touch {
        match a {
            Atom::Local(l) if self.is_fn(*l) => Touch::Any,
            Atom::Local(l) if self.fusing[*l as usize] => self.fused_reads[*l as usize].as_ref().map_or(Touch::Any, |ls| Touch::Locals(ls.to_vec())),
            Atom::Local(l) if self.lent[*l as usize].is_some() => Touch::Locals(vec![*l, self.held_in(*l)]),
            Atom::Local(l) => Touch::Locals(vec![*l]),
            _ => Touch::Locals(Vec::new()),
        }
    }

    /// Where the self tail call `c` puts its arguments and the value it is fed, writing the frame
    /// itself; none where its code runs in a frame it cannot write or waits on too many values.
    /// `reads` says what each argument, then the value fed, reads.
    fn tail_puts(&self, c: &ir::Call, params: &[Option<bool>], reads: &[Touch]) -> Option<(Box<[Put]>, Put)> {
        if self.byref || self.sizes.len() != 1 || self.naive {
            return None;
        }
        let f = self.f;
        let mut puts: Vec<Put> = f.params.iter().zip(&c.args).zip(params).map(|((p, a), k)| match k {
            Some(true) => Put::Keep,
            Some(false) => Put::Fn,
            None if *a == Atom::Local(p.local) && !self.mutable(p.local) => Put::Keep,
            None => self.slot[p.local as usize].map_or(Put::Drop, Put::Now),
        }).collect();
        let input = match (&c.input, f.input.and_then(|l| self.slot[l as usize])) {
            (_, Some(at)) => Put::Now(at),
            (Atom::Nothing, None) => Put::Keep,
            (_, None) => Put::Drop,
        };
        // What those evaluated after one may read.
        let (mut any, mut read) = (false, vec![false; f.locals.len()]);
        let add = |t: &Touch, any: &mut bool, read: &mut [bool]| match t {
            Touch::Locals(ls) => ls.iter().for_each(|l| read[*l as usize] = true),
            Touch::Any => *any = true,
        };
        if !matches!(input, Put::Keep) {
            add(&reads[puts.len()], &mut any, &mut read);
        }
        let mut later = 0;
        for (k, put) in puts.iter_mut().enumerate().rev() {
            let evaluated = !matches!(put, Put::Keep);
            if let Put::Now(at) = *put
                && (!matches!(at, At::Own(_)) || any || read[f.params[k].local as usize])
            {
                *put = Put::Later(at);
                later += 1;
            }
            if evaluated {
                add(&reads[k], &mut any, &mut read);
            }
        }
        (later <= LATER).then(|| (puts.into(), input))
    }

    fn builtin(&mut self, bc: &'f ir::BuiltinCall, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let id = bc.callee.id.ok_or_else(|| format!("the built-in {} made while the program was read", bc.callee.name))?;
        let b: &'static Builtin = by_id(id).expect("a built-in function read");
        let site = self.failure_site(b.sig.at);
        let mut args = Vec::new();
        for (k, a) in bc.args.iter().enumerate() {
            if let Atom::Local(l) = a
                && let Some(c) = &self.branches[*l as usize]
            {
                args.push(Arg::Branch(c.clone()));
                continue;
            }
            let function = b.sig.param(k).is_some_and(|p| matches!(p.ty, Ty::Fn(..)));
            if !function
                && bc.host_param(k).is_some_and(|p| p.borrowed)
                && let Some(s) = self.lend(a, here)
            {
                args.push(Arg::Lend(s));
                continue;
            }
            args.push(self.arg(a, function, fused, here)?);
        }
        let last = match &bc.last {
            Some(a) if bc.host_param(bc.args.len()).is_some_and(|p| p.borrowed) && let Some(s) = self.lend(a, here) => LastArg { val: None, lent: Some(s) },
            Some(a) => LastArg { val: Some(self.operand(a, fused, here)?), lent: None },
            None => LastArg { val: None, lent: None },
        };
        let dicts = dicts_of(self.st, &bc.dicts)?;
        let f = match &b.imp {
            Impl::Native(f) => f.clone(),
            Impl::Declared => {
                let msg = format!("{} is declared without code, which a program read to be lowered does not run", b.name);
                return Ok(Ex::V(Box::new(move |_| Err(at_site(Error::new(msg.clone()), &site)))));
            }
            _ => return Err(format!("the built-in {} has no code", bc.callee.name)),
        };
        if !b.constrained && f.choose().is_none() && f.words().is_some() && last.lent.is_none() && args.iter().all(|a| matches!(a, Arg::Val(_))) {
            let ws = args.into_iter().filter_map(|a| if let Arg::Val(e) = a { Some(Opd::Ex(e)) } else { None }).chain(last.val.map(Opd::Ex)).collect();
            return Ok(Ex::W((f.words().expect("its code on words").code)(ws, site)));
        }
        if !b.constrained && f.choose().is_none() && args.iter().all(|a| matches!(a, Arg::Val(_) | Arg::Lend(_))) {
            return Ok(Ex::V(plain_code(f, bc, args, last, site)));
        }
        let evaluates = args.iter().any(|a| matches!(a, Arg::Val(_) | Arg::Fn(FnSrc::Val(_)) | Arg::Lend(_)));
        let given = gives(bc, &args);
        let code = BuiltinCode { choose: f.choose().cloned(), f, args: args.into(), evaluates, last, dicts };
        Ok(Ex::V(match (lends_before_last(&code.args), given) {
            (false, false) => Box::new(move |cx| code.run::<Value>(cx).map_err(|e| at_site(e, &site))),
            (false, true) => Box::new(move |cx| code.run::<Cell<Value>>(cx).map_err(|e| at_site(e, &site))),
            (true, _) => Box::new(move |cx| code.run::<ArgVal>(cx).map_err(|e| at_site(e, &site))),
        }))
    }

    fn method(&mut self, m: &'f ir::MethodCall, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let site = self.failure_site(false);
        if let DictExpr::Impl { imp, subs, .. } = &m.dict
            && subs.is_empty()
            && let Some(f) = on_words(self.st.impl_def(*imp), m.index)
        {
            let mut ws = Vec::new();
            for a in m.args.iter().chain(&m.last) {
                ws.push(self.opd(a, fused, here)?);
            }
            return Ok(Ex::W((f.words().expect("its code on words").code)(ws, site)));
        }
        let call = MethodAt::of(dict(self.st, &m.dict)?, m.index);
        let mut args = Vec::new();
        for a in &m.args {
            args.push(match a {
                Atom::Local(l) if self.is_fn(*l) => self.capture(*l, fused, here)?,
                a => self.operand(a, fused, here)?.e(),
            });
        }
        let last = match &m.last {
            Some(a) => Some(self.operand(a, fused, here)?.e()),
            None => None,
        };
        let index = m.index;
        Ok(Ex::V(Box::new(move |cx| {
            let mut vals = Vec::with_capacity(args.len());
            for e in &args {
                vals.push(e(cx)?);
            }
            let last = match &last {
                Some(e) => e(cx)?,
                None => Value::Nothing,
            };
            call.run(cx, index, &vals, last).map_err(|e| at_site(e, &site))
        })))
    }

    fn case(&mut self, c: &'f ir::Case, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let tag = match c.on {
            Atom::Local(l) if !self.fusing[l as usize] && c.arms.iter().all(|a| a.bind.is_none()) && !self.takes(l, here) => self.tag_of(l),
            _ => None,
        };
        let on = match tag {
            Some(_) => None,
            None => Some(self.operand(&c.on, fused, here)?.e()),
        };
        let mut arms: Vec<(Option<crate::sym::Sym>, Form, Option<At>, BlockCode)> = Vec::new();
        for a in &c.arms {
            let bind = match a.bind {
                Some(l) => self.target_if_read(l)?,
                None => None,
            };
            let body = self.block(&a.body)?;
            arms.push((a.tag, a.form, bind, body));
        }
        if let Some(tag) = tag {
            return Ok(Ex::V(Box::new(move |cx| {
                let t = tag(cx);
                match arms.iter().find(|a| a.0.is_some() && a.0 == t).or_else(|| arms.iter().find(|a| a.0.is_none())) {
                    Some((.., body)) => body.run(cx),
                    None => Err(Error::new("internal error: a case without the branch")),
                }
            })));
        }
        let on = on.expect("the value taken apart");
        Ok(Ex::V(Box::new(move |cx| {
            let v = on(cx)?;
            let Some(t) = v.tag_name() else { return Err(Error::new("internal error: case takes apart a value of no sum")) };
            let k = arms.iter().position(|a| a.0 == Some(t)).or_else(|| arms.iter().position(|a| a.0.is_none()));
            let Some((_, form, bind, body)) = k.map(|k| &arms[k]) else { return Err(Error::new("internal error: a case without the branch")) };
            if let Some(at) = bind {
                match (form, v) {
                    (Form::Carried, Value::Sum(_, Some(c))) => set(cx, *at, Rc::try_unwrap(c).map_or_else(|c| (**c).clone(), super::eval::Inner::take)),
                    (Form::Carried, Value::Tag(_, vs)) => set(cx, *at, Value::Tuple(vs)),
                    (Form::Whole, v) => set(cx, *at, v),
                    _ => {}
                }
            }
            body.run(cx)
        })))
    }

    /// The code that reads the tag of the value of a sum `l` holds, where it can without a copy.
    fn tag_of(&mut self, l: LocalId) -> Option<TagCode> {
        let tag = Value::tag_name;
        if self.lent[l as usize].is_some() {
            return None;
        }
        Some(match (self.slot(l), self.byref) {
            (At::Own(s), false) => Box::new(move |cx| tag(&cx.own[s as usize])),
            (At::Own(s), true) => Box::new(move |cx| tag(&cx.plain[s as usize])),
            (At::Cell(s), _) => Box::new(move |cx| tag(&cx.cells[s as usize].val.borrow())),
            (At::Word(_), _) => return None,
        })
    }

    fn apply(&mut self, a: &'f ir::Apply, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let site = self.failure_site(false);
        let Atom::Local(fl) = a.f else { return Err("an application of no function".into()) };
        if let Some(c) = self.inline[fl as usize] {
            return self.applied(a, c, fused, here);
        }
        let f = self.fn_src(&a.f, fused, here)?;
        let args: Vec<E> = a.args.iter().map(|x| self.operand(x, fused, here).map(Ex::e)).collect::<R<_>>()?;
        Ok(Ex::V(match a.written.clone() {
            None => Box::new(move |cx| {
                let pre = f.pre(cx)?;
                let x = pack(cx, &args)?;
                let view = cx.view();
                let fr = f.get(&view, pre);
                view.env.deeper(|| fr.name(), || fr.call(view.env, x)).map_err(|e| at_site(e, &site))
            }),
            Some(w) => Box::new(move |cx| {
                let pre = f.pre(cx)?;
                let x = pack(cx, &args)?;
                let view = cx.view();
                let fr = f.get(&view, pre);
                view.env.deeper(|| w.to_string(), || view.env.deeper(|| fr.name(), || fr.call(view.env, x))).map_err(|e| at_site(e, &site))
            }),
        }))
    }

    /// The function value `c`, made where `a` applies it, run in place: one call deeper, its
    /// parameters and copies bound in this frame.
    fn applied(&mut self, a: &'f ir::Apply, c: &'f ir::Closure, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let site = self.failure_site(false);
        let params: Vec<Option<At>> = c.params.iter().map(|p| self.target_if_read(*p)).collect::<R<_>>()?;
        let mut vals = Vec::new();
        for (k, x) in a.args.iter().enumerate() {
            vals.push((self.operand(x, fused, here)?, params.get(k).copied().flatten()));
        }
        let mut caps = Vec::new();
        for (o, i) in &c.captures {
            let e = self.capture(*o, fused, here)?;
            caps.push((e, self.target_if_read(*i)?));
        }
        let body = self.block(&c.body)?;
        let name = c.name.clone();
        let bind = move |cx: &mut Ctx| -> Result<(), Error> {
            for (e, at) in &vals {
                match at {
                    Some(at) => e.put_cx(cx, *at)?,
                    None => drop_value(e.eval(cx)?),
                }
            }
            for (e, s) in &caps {
                let v = e(cx)?;
                if let Some(at) = s {
                    set(cx, *at, v);
                }
            }
            Ok(())
        };
        Ok(Ex::V(match a.written.clone() {
            None => Box::new(move |cx| {
                bind(cx)?;
                let env = cx.env;
                env.deeper(|| name.to_string(), || body.run(cx)).map_err(|e| at_site(e, &site))
            }),
            Some(w) => Box::new(move |cx| {
                bind(cx)?;
                let env = cx.env;
                env.deeper(|| w.to_string(), || env.deeper(|| name.to_string(), || body.run(cx))).map_err(|e| at_site(e, &site))
            }),
        }))
    }

    /// The copy a function value takes of the local `o`: a function's value, frozen.
    fn capture(&mut self, o: LocalId, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<E> {
        let a = Atom::Local(o);
        match self.is_fn(o) {
            true => {
                let src = self.fn_src(&a, fused, here)?;
                Ok(Box::new(move |cx| src.value(cx, false).map(Value::Fn)))
            }
            false => Ok(self.operand(&a, fused, here)?.e()),
        }
    }

    fn copy_value(&mut self, c: &'f ir::Closure, fused: &mut Vec<(LocalId, Opd)>, here: Here) -> R<Ex> {
        let mut caps = Vec::new();
        for (o, _) in &c.captures {
            caps.push(self.capture(*o, fused, here)?);
        }
        let same = match c.id {
            IdRule::Same(l) => c.captures.iter().position(|(o, _)| *o == l),
            _ => None,
        };
        self.sizes.push(Size::default());
        let (byref, mark) = (std::mem::replace(&mut self.byref, false), self.bound.len());
        let code = self.copy_code(c);
        self.bound.truncate(mark);
        self.byref = byref;
        let size = self.sizes.pop().expect("a frame");
        let code = Arc::new(CopyCode { size, ..code? });
        Ok(Ex::V(Box::new(move |cx| {
            let mut captured = Vec::with_capacity(caps.len());
            for e in &caps {
                captured.push(e(cx)?);
            }
            let id = match same.map(|k| &captured[k]) {
                Some(Value::Fn(f)) => f.id(),
                _ => code.id.eval(&cx.view()),
            };
            Ok(Value::Fn(closure_of(FnValue::Copy { code: code.clone(), captured: captured.into(), id, table: cx.table.clone() })))
        })))
    }

    fn copy_code(&mut self, c: &'f ir::Closure) -> R<CopyCode> {
        let captures = c.captures.iter().map(|(_, i)| self.slot_if_read(*i)).collect();
        let params = c.params.iter().map(|p| self.slot_if_read(*p)).collect();
        let body = self.block(&c.body)?;
        let id = match c.id {
            IdRule::Fixed(k) => IdCode::Fixed(self.st.serial(k)),
            _ => IdCode::None,
        };
        Ok(CopyCode { size: Size::default(), params, captures, body, name: c.name.clone(), id })
    }

    fn by_ref(&mut self, c: &'f ir::Closure) -> R<ByRef> {
        let (byref, mark) = (std::mem::replace(&mut self.byref, true), self.bound.len());
        let r = self.by_ref_code(c, mark);
        if !byref {
            self.bound.truncate(mark);
        }
        self.byref = byref;
        r
    }

    /// The code of `c`, whose cells are bound from `mark` of `bound` on.
    fn by_ref_code(&mut self, c: &'f ir::Closure, mark: usize) -> R<ByRef> {
        let start = self.sizes.last().expect("a frame").cells;
        let params: Box<[Option<At>]> = c.params.iter().map(|p| self.target_if_read(*p)).collect::<R<_>>()?;
        let id = self.id_code(c.id);
        let f = self.f;
        let bodies = self.bodies.get_or_init(|| walk::Closures::of(f));
        let used = bodies.reads(c).to_vec();
        let mut outside = bodies.binds(c).to_vec();
        outside.sort_unstable();
        let body = self.block(&c.body)?;
        let made = start..self.sizes.last().expect("a frame").cells;
        let through = match c.id {
            IdRule::Same(l) => Some(match (self.fnp[l as usize], &self.statics[l as usize]) {
                (Some(k), _) => Through::Param(k),
                (None, Some(s)) => Through::Static(s.clone()),
                (None, None) => Through::Slot(self.slot(l)),
            }),
            _ => None,
        };
        let (mut free, mut free_fns) = (Vec::new(), Vec::new());
        for l in used {
            let l = self.held_in(l);
            if let Some(s) = &self.statics[l as usize] {
                free.extend_from_slice(&s.free);
                free_fns.extend_from_slice(&s.free_fns);
            } else if let Some(k) = self.fnp[l as usize] {
                free_fns.push(k);
            } else if let Some(s) = self.slot[l as usize] {
                free.push(s);
            }
        }
        free.sort_unstable();
        free.dedup();
        free_fns.sort_unstable();
        free_fns.dedup();
        let read = free.iter().filter(|at| !matches!(at, At::Own(_))).map(|at| CellUse { at: *at, reads: true, own: false });
        let mut cells: Vec<CellUse> = read.collect();
        #[cfg(test)]
        LOOKED_AT.with(|n| n.set(n.get() + self.bound.len() - mark));
        let mut k = mark;
        for j in mark..self.bound.len() {
            let (at, l) = self.bound[j];
            let own = outside.binary_search(&l).is_err();
            if !(own && made.contains(&(cell(at) as u32))) {
                cells.push(CellUse { at, reads: false, own });
                self.bound[k] = (at, l);
                k += 1;
            }
        }
        self.bound.truncate(k);
        cells.sort_unstable_by_key(|u| u.at);
        cells.dedup_by(|u, kept| {
            let same = u.at == kept.at;
            if same {
                kept.reads |= u.reads;
                kept.own &= u.own;
            }
            same
        });
        Ok(ByRef { reads: params.iter().any(Option::is_some), params, body, name: c.name.clone(), free: free.into(), cells: cells.into(), made, free_fns: free_fns.into(), id, through })
    }

    fn conv(&mut self, c: &Conv) -> R<ConvCode> {
        Ok(match c {
            Conv::Fn { f, .. } => ConvCode::Fn(Target::new(*f, self.st)),
            Conv::Builtin { callee, dicts, .. } => match callee.id.and_then(by_id) {
                Some(b) => match &b.imp {
                    Impl::Native(f) => ConvCode::Native(f.clone(), dicts_of(self.st, dicts)?),
                    _ => return Err(format!("the conversion {} runs in place", callee.name)),
                },
                None => return Err(format!("the conversion {} has no code", callee.name)),
            },
        })
    }
}

/// The dictionary `d` of an instance.
fn dict(st: &ir::State, d: &DictExpr) -> R<Dict> {
    dict_in(st, d, &mut FastMap::default())
}

/// `dict`, `made` the lists of dictionaries made before, by the places of what gives them.
fn dict_in(st: &ir::State, d: &DictExpr, made: &mut FastMap<usize, Arc<[Dict]>>) -> R<Dict> {
    let mut subs = |ss: &ir::Dicts| -> R<Arc<[Dict]>> {
        let at = ss.as_ptr() as usize;
        if let Some(ds) = made.get(&at).filter(|_| !ss.is_empty()) {
            return Ok(ds.clone());
        }
        crate::types::traits::walked();
        let ds: Arc<[Dict]> = crate::interp::eval::deep(|| ss.iter().map(|s| dict_in(st, s, made)).collect::<R<_>>())?;
        if !ss.is_empty() {
            made.insert(at, ds.clone());
        }
        Ok(ds)
    };
    Ok(match d {
        DictExpr::Param(k) => return Err(format!("the dictionary parameter {k} in an instance")),
        DictExpr::Impl { imp, subs: ss, .. } => {
            let def = st.impl_def(*imp).clone();
            Dict::make(def.tr.clone(), Some(&def), subs(ss)?)
        }
        DictExpr::Tuple { tr, subs: ss } => {
            let t = st.trait_named(*tr).ok_or_else(|| format!("the trait {tr}"))?.clone();
            Dict::make(t, None, subs(ss)?)
        }
    })
}

fn dicts_of(st: &ir::State, ds: &[DictExpr]) -> R<Arc<[Dict]>> {
    ds.iter().map(|d| dict(st, d)).collect()
}

/// What a call of a method mono leaves runs: its `extern`'s native code and the dictionaries its
/// constraints are, else the method of the dictionary.
enum MethodAt {
    Native(NativeFn, Arc<[Dict]>),
    Fixed(Dict),
}

impl MethodAt {
    fn of(d: Dict, m: usize) -> MethodAt {
        let (_, imp, subs) = d.parts();
        let Some(imp) = imp else { return MethodAt::Fixed(d) };
        match &imp.methods()[m] {
            crate::types::traits::Method::Extern { sig, imp: Impl::Native(f) } => {
                let ctx = imp.context();
                let mine = sig.wheres.iter().map(|w| subs[ctx.iter().position(|c| c == w).expect("a constraint of the context")].clone()).collect();
                MethodAt::Native(f.clone(), mine)
            }
            _ => MethodAt::Fixed(d),
        }
    }

    fn run(&self, cx: &Ctx, m: usize, vals: &[Value], last: Value) -> Result<Value, Error> {
        match self {
            MethodAt::Native(f, mine) => call_native(f, cx.env, vals, Last::Own(last), mine),
            MethodAt::Fixed(d) => d.run(m, vals, Last::Own(last), cx.env),
        }
    }
}

/// A call of a function.
struct CallCode {
    target: Target,
    args: Box<[Arg]>,
    input: Option<Ex>,
    depth: u8,
}

/// Binds the parameter `p` of a call's frame `own` and `cells` to the argument `a`; a function
/// parameter's closure goes to `pres`. A macro, so an error returns from the caller directly: through
/// a function's result every call runs longer.
macro_rules! give {
    ($cx:expr, $a:expr, $p:expr, $own:expr, $cells:expr, $pres:expr) => {
        match ($a, $p) {
            (Arg::Val(e), ParamAt::Value(Some(at))) => e.put($cx, $own, $cells, *at)?,
            (Arg::Val(e), ParamAt::Value(None)) => drop(e.eval($cx)?),
            (Arg::Fn(f), ParamAt::Fn(_)) => $pres.push(f.pre($cx)?),
            (Arg::Val(e), ParamAt::Fn(_)) => $pres.push(Some(fn_of(e.eval($cx)?)?)),
            (Arg::Fn(f), ParamAt::Value(s)) => {
                let v = Value::Fn(f.value($cx, false)?);
                if let Some(at) = s {
                    put($own, $cells, *at, v);
                }
            }
            (Arg::Branch(_) | Arg::Lend(_), _) => return Err(Error::new("internal error: a branch passed to a function")),
        }
    };
}

impl CallCode {
    #[inline]
    fn run(&self, cx: &mut Ctx) -> Result<Value, Error> {
        match self.target.held(cx.table) {
            Some(code) => {
                let table = cx.table;
                with_frame(&code.size, |own, cells| self.in_frame::<false>(cx, code, table, own, cells))
            }
            None => self.run_found(cx),
        }
    }

    /// `run` of the code `Target::find` finds, which may be that of a definition a session put
    /// in the place of the one the call was lowered with.
    #[cold]
    #[inline(never)]
    fn run_found(&self, cx: &mut Ctx) -> Result<Value, Error> {
        let (code, table) = self.target.find(cx.env.passes, cx.table)?;
        match self.args.len() == code.params.len() {
            true => with_frame(&code.size, |own, cells| self.in_frame::<false>(cx, code, table, own, cells)),
            false => with_frame(&code.size, |own, cells| self.in_frame::<true>(cx, code, table, own, cells)),
        }
    }

    /// `SPLIT` where the call takes a different number of arguments than `code` has parameters
    /// (`split`).
    // Out of line, so `with_frame`'s arms pass the captures as arguments, not as an aggregate copy that stalls store forwarding.
    #[inline(never)]
    fn in_frame<const SPLIT: bool>(&self, cx: &mut Ctx, code: &FnCode, table: &Arc<Table>, own: &mut [Value], cells: &[Slot]) -> Result<Value, Error> {
        let mut pres = Vec::new();
        if SPLIT {
            self.split(cx, code, own, cells, &mut pres)?;
        } else {
            for (a, p) in self.args.iter().zip(code.params.iter()) {
                give!(cx, a, p, own, cells, pres);
            }
            match (&self.input, code.input) {
                (Some(e), Some(at)) => e.put(cx, own, cells, at)?,
                (Some(e), None) => drop(e.eval(cx)?),
                (None, _) => {}
            }
        }
        let env = cx.env;
        let view;
        let mut fns = Vec::new();
        if !pres.is_empty() {
            view = cx.view();
            fns.reserve(pres.len());
            let mut pres = pres.into_iter();
            if SPLIT {
                for (k, p) in code.params.iter().enumerate() {
                    if let ParamAt::Fn(_) = p {
                        let pre = pres.next().flatten();
                        fns.push(match self.args.get(k) {
                            Some(Arg::Fn(f)) => f.get(&view, pre),
                            _ => pre.map_or(FnRef::Gone, FnRef::Val),
                        });
                    }
                }
            } else {
                for (a, p) in self.args.iter().zip(code.params.iter()) {
                    if let ParamAt::Fn(_) = p {
                        let pre = pres.next().flatten();
                        fns.push(match a {
                            Arg::Fn(f) => f.get(&view, pre),
                            Arg::Val(_) | Arg::Branch(_) | Arg::Lend(_) => pre.map_or(FnRef::Gone, FnRef::Val),
                        });
                    }
                }
            }
        }
        if code.loops || code.scope {
            return match self.depth {
                0 => code.run(env, table, own, cells, &mut fns),
                1 => env.deeper(|| ir::short_name(code.name), || code.run(env, table, own, cells, &mut fns)),
                k => {
                    let mut once = Some(move || code.run(env, table, own, cells, &mut fns));
                    deeper_by(env, code.name, k, &mut || once.take().expect("one call")())
                }
            };
        }
        let view = View { env, table, plain: &[], cells, fns: &fns, next: None };
        match self.depth {
            0 => code.body.run(&mut Ctx { own, v: &view }),
            1 => env.deeper(|| ir::short_name(code.name), || code.body.run(&mut Ctx { own, v: &view })),
            k => {
                let mut once = Some(move || code.body.run(&mut Ctx { own, v: &view }));
                deeper_by(env, code.name, k, &mut || once.take().expect("one call")())
            }
        }
    }

    /// Binds the values of a call that takes a different number of arguments than `code` has
    /// parameters by position, the value fed last; a function parameter's closure goes to `pres`.
    /// A late call splits them as the definition it was lowered with, whose last parameter may be
    /// the value the body starts from where that of `code` is not, or the reverse (`Def::last`).
    /// A value past them all is evaluated and dropped.
    fn split(&self, cx: &mut Ctx, code: &FnCode, own: &mut [Value], cells: &[Slot], pres: &mut Vec<Option<Closure>>) -> Result<(), Error> {
        let mut params = code.params.iter().copied().chain(code.input.map(|at| ParamAt::Value(Some(at))));
        for a in self.args.iter() {
            give!(cx, a, &params.next().unwrap_or(ParamAt::Value(None)), own, cells, pres);
        }
        if let Some(e) = &self.input {
            match params.next() {
                Some(ParamAt::Value(Some(at))) => e.put(cx, own, cells, at)?,
                Some(ParamAt::Value(None)) | None => drop(e.eval(cx)?),
                Some(ParamAt::Fn(_)) => pres.push(Some(fn_of(e.eval(cx)?)?)),
            }
        }
        Ok(())
    }

    /// The call of the function whose body runs, made in tail position: kept for that body's
    /// next round. `params` says which parameters are function parameters, and of those which
    /// it passes on as they are.
    fn tail(&self, cx: &mut Ctx, params: &[Option<bool>]) -> Result<Value, Error> {
        let next = cx.next.ok_or_else(outside_body)?;
        let (mut vals, mut fns) = {
            let mut n = next.left.borrow_mut();
            (std::mem::take(&mut n.vals), std::mem::take(&mut n.fns))
        };
        vals.clear();
        fns.clear();
        for (k, (a, p)) in self.args.iter().zip(params).enumerate() {
            match (a, p) {
                (Arg::Val(e), None) => vals.push(Some(e.eval(cx)?)),
                (Arg::Fn(f), None) => vals.push(Some(Value::Fn(f.value(cx, false)?))),
                (_, Some(true)) => vals.push(None),
                (Arg::Fn(f), Some(false)) => {
                    vals.push(None);
                    fns.push((k, f.value(cx, matches!(f, FnSrc::Static(_)))?));
                }
                (Arg::Val(e), Some(false)) => {
                    vals.push(None);
                    fns.push((k, fn_of(e.eval(cx)?)?));
                }
                (Arg::Branch(_) | Arg::Lend(_), _) => return Err(Error::new("internal error: a branch passed to a function")),
            }
        }
        let input = match &self.input {
            Some(e) => e.eval(cx)?,
            None => Value::Nothing,
        };
        let mut n = next.left.borrow_mut();
        n.vals = vals;
        n.fns = fns;
        n.input = Some(input);
        drop(n);
        next.made.set(Taken::Left);
        super::vars::leaving_for_tail_call();
        Ok(Value::Nothing)
    }

    /// `tail` writing the frame itself as `puts` and `input` say: every argument is evaluated
    /// before a parameter another one reads is put, the `V` values and `W` numbers at most it
    /// keeps till then.
    fn tail_in_frame<const V: usize, const W: usize>(&self, cx: &mut Ctx, puts: &[Put], input: Put) -> Result<Value, Error> {
        let next = cx.next.ok_or_else(outside_body)?;
        let mut later: [Value; V] = [const { Value::Nothing }; V];
        let mut words = [0u64; W];
        let (mut n, mut m) = (0, 0);
        let mut made = Taken::InFrame;
        for (k, (a, p)) in self.args.iter().zip(puts).enumerate() {
            match (a, *p) {
                (_, Put::Keep) => {}
                (Arg::Val(e), Put::Now(at)) => e.put_cx(cx, at)?,
                (Arg::Val(e), Put::Later(_)) => {
                    replace(&mut later[n], e.eval(cx)?);
                    n += 1;
                }
                (Arg::Val(Ex::W(w)), Put::LaterWord(_)) => {
                    words[m] = w(cx)?;
                    m += 1;
                }
                (Arg::Val(e), Put::Drop) => drop_value(e.eval(cx)?),
                (Arg::Fn(f), Put::Now(at)) => {
                    let v = Value::Fn(f.value(cx, false)?);
                    set(cx, at, v);
                }
                (Arg::Fn(f), Put::Later(_)) => {
                    replace(&mut later[n], Value::Fn(f.value(cx, false)?));
                    n += 1;
                }
                (Arg::Fn(f), Put::Drop) => drop(f.value(cx, false)?),
                (Arg::Fn(f), Put::Fn) => {
                    let c = f.value(cx, matches!(f, FnSrc::Static(_)))?;
                    next.left.borrow_mut().fns.push((k, c));
                    made = Taken::Left;
                }
                (Arg::Val(e), Put::Fn) => {
                    let c = fn_of(e.eval(cx)?)?;
                    next.left.borrow_mut().fns.push((k, c));
                    made = Taken::Left;
                }
                (_, Put::LaterWord(_)) => return Err(Error::new("internal error: a number kept that is no word")),
                (Arg::Branch(_) | Arg::Lend(_), _) => return Err(Error::new("internal error: a branch passed to a function")),
            }
        }
        match (&self.input, input) {
            (Some(e), Put::Now(at)) => e.put_cx(cx, at)?,
            (Some(e), _) => drop_value(e.eval(cx)?),
            (None, Put::Now(at)) => set(cx, at, Value::Nothing),
            (None, _) => {}
        }
        if n + m > 0 {
            let (mut i, mut j) = (0, 0);
            for p in puts {
                match *p {
                    Put::Later(at) => {
                        set(cx, at, std::mem::replace(&mut later[i], Value::Nothing));
                        i += 1;
                    }
                    Put::LaterWord(at) => {
                        match at {
                            At::Word(s) => cx.cells[s as usize].word.set(words[j]),
                            at => set(cx, at, Value::Word(words[j])),
                        }
                        j += 1;
                    }
                    _ => {}
                }
            }
        }
        next.made.set(made);
        super::vars::leaving_for_tail_call();
        Ok(Value::Nothing)
    }
}

fn outside_body() -> Error {
    Error::new("internal error: a self tail call outside its function's body")
}

/// The most values a self tail call writing the frame itself keeps until every argument is
/// evaluated.
const LATER: usize = 4;

/// Where a self tail call writing the frame itself puts an argument or the value it is fed.
#[derive(Clone, Copy)]
enum Put {
    /// A function parameter passed on as it is, a value parameter given itself, no value fed.
    Keep,
    /// Evaluated and dropped, its parameter never read.
    Drop,
    /// Put once evaluated: the value fed, or an own value of the frame that nothing evaluated
    /// after it reads, so a failure after it leaves no cell changed.
    Now(At),
    /// Put once every argument is evaluated.
    Later(At),
    /// `Later` of a number its code gives as a word.
    LaterWord(At),
    /// A function argument given anew, which the loop puts.
    Fn,
}

/// What an operand may read of the frame: these locals, or anything.
enum Touch {
    Locals(Vec<LocalId>),
    Any,
}

fn deeper_by(env: &Run, name: crate::sym::Sym, k: u8, f: &mut dyn FnMut() -> Result<Value, Error>) -> Result<Value, Error> {
    match k {
        0 => f(),
        k => env.deeper(|| ir::short_name(name), || deeper_by(env, name, k - 1, f)),
    }
}

/// The value of the arguments `args`: the one, or a tuple of several.
fn pack(cx: &mut Ctx, args: &[E]) -> Result<Value, Error> {
    match args {
        [e] => e(cx),
        es => Ok(Value::Tuple(Rc::new(Fields::try_of(es.len(), |k| es[k](cx))?.into()))),
    }
}

/// The places a call of a built-in puts the values of its arguments in: `Value` where no
/// parameter before the last takes its value (`gives`), else `Cell<Value>` where it lends none
/// before the last, `ArgVal` where it does.
trait ArgSlot: Sized {
    fn new() -> Self;
    fn set(&mut self, v: Value);
    fn lend(&mut self, s: u32);
    fn call<'c>(args: &'c dyn IrArgs, vals: &'c [Self], env: &'c Run<'c>) -> Call<'c>;
    fn slots(vals: &[Self]) -> Slots<'_>;
    fn drop_value(self);
}

/// The values of a call, whichever `ArgSlot` holds them, as its function value arguments read
/// them; it keeps `ArgFns` one type, so the code it inlines is made once.
#[derive(Clone, Copy)]
enum Slots<'a> {
    Lent(&'a [Value]),
    Given(&'a [Cell<Value>]),
    Each(&'a [ArgVal]),
}

impl Slots<'_> {
    /// `f` on the function value at `i`, lent from the frame `plain` where it is.
    fn with_fn<R>(self, i: usize, plain: &[Value], f: impl FnOnce(&Value) -> R) -> R {
        match self {
            Slots::Lent(vs) => f(&vs[i]),
            Slots::Given(vs) => with_taken(&vs[i], f),
            Slots::Each(vs) => match &vs[i] {
                ArgVal::Own(c) => with_taken(c, f),
                ArgVal::Lent(s) => f(&plain[*s as usize]),
            },
        }
    }
}

/// `f` on the value of `c`, taken out for it and put back.
fn with_taken<R>(c: &Cell<Value>, f: impl FnOnce(&Value) -> R) -> R {
    let v = c.take();
    let r = f(&v);
    c.set(v);
    r
}

impl ArgSlot for Value {
    #[inline(always)]
    fn new() -> Self {
        Value::Nothing
    }
    #[inline(always)]
    fn set(&mut self, v: Value) {
        *self = v;
    }
    fn lend(&mut self, _: u32) {
        unreachable!("a value lent before the last argument of a call that lends none")
    }
    #[inline(always)]
    fn call<'c>(args: &'c dyn IrArgs, vals: &'c [Self], env: &'c Run<'c>) -> Call<'c> {
        Call::of_ir(args, vals, env)
    }
    fn slots(vals: &[Self]) -> Slots<'_> {
        Slots::Lent(vals)
    }
    #[inline(always)]
    fn drop_value(self) {
        drop_value(self);
    }
}

impl ArgSlot for Cell<Value> {
    #[inline(always)]
    fn new() -> Self {
        Cell::new(Value::Nothing)
    }
    #[inline(always)]
    fn set(&mut self, v: Value) {
        *self.get_mut() = v;
    }
    fn lend(&mut self, _: u32) {
        unreachable!("a value lent before the last argument of a call that lends none")
    }
    #[inline(always)]
    fn call<'c>(args: &'c dyn IrArgs, vals: &'c [Self], env: &'c Run<'c>) -> Call<'c> {
        Call::given(args, vals, env)
    }
    fn slots(vals: &[Self]) -> Slots<'_> {
        Slots::Given(vals)
    }
    #[inline(always)]
    fn drop_value(self) {
        drop_value(self.into_inner());
    }
}

impl ArgSlot for ArgVal {
    #[inline(always)]
    fn new() -> Self {
        ArgVal::Own(Cell::new(Value::Nothing))
    }
    #[inline(always)]
    fn set(&mut self, v: Value) {
        *self = ArgVal::Own(Cell::new(v));
    }
    #[inline(always)]
    fn lend(&mut self, s: u32) {
        *self = ArgVal::Lent(s);
    }
    #[inline(always)]
    fn call<'c>(args: &'c dyn IrArgs, vals: &'c [Self], env: &'c Run<'c>) -> Call<'c> {
        Call::each(args, vals, env)
    }
    fn slots(vals: &[Self]) -> Slots<'_> {
        Slots::Each(vals)
    }
    #[inline(always)]
    fn drop_value(self) {
        if let ArgVal::Own(v) = self {
            drop_value(v.into_inner());
        }
    }
}

/// Whether a call of a built-in gives up a value before its last argument to a parameter that
/// takes it (`Arg::arg_owned`); the others read their values as well lent.
fn gives(bc: &ir::BuiltinCall, args: &[Arg]) -> bool {
    // A parameter of any value that does not take it whole (`rt::Taken`) still reads the given value as its own.
    let takes = |p: &ir::HostParam| p.takes || p.shape == crate::host::rep::Shape::Any;
    args.iter().enumerate().any(|(k, a)| matches!(a, Arg::Val(_)) && bc.host_param(k).is_none_or(|p| !p.borrowed && takes(p)))
}

/// Whether a call of a built-in lends a value before its last argument.
fn lends_before_last(args: &[Arg]) -> bool {
    args.iter().any(|a| matches!(a, Arg::Lend(_)))
}

/// The code of a call of the built-in `f` that takes no function, chooses no branch and has no
/// constraints, its places for the values before the last chosen for how many there are and
/// what `ArgSlot` they need.
fn plain_code(f: NativeFn, bc: &ir::BuiltinCall, args: Vec<Arg>, last: LastArg, site: Site) -> E {
    fn by_count<S: ArgSlot + 'static>(f: NativeFn, args: Box<[Arg]>, last: LastArg, site: Site) -> E {
        match args.len() {
            0 => Box::new(move |cx| plain_call::<S, 0>(&f, &args, &last, cx).map_err(|e| at_site(e, &site))),
            1 => Box::new(move |cx| plain_call::<S, 1>(&f, &args, &last, cx).map_err(|e| at_site(e, &site))),
            2 => Box::new(move |cx| plain_call::<S, 2>(&f, &args, &last, cx).map_err(|e| at_site(e, &site))),
            3 => Box::new(move |cx| plain_call::<S, 3>(&f, &args, &last, cx).map_err(|e| at_site(e, &site))),
            _ => Box::new(move |cx| plain_call_many::<S>(&f, &args, &last, cx).map_err(|e| at_site(e, &site))),
        }
    }
    let gives = gives(bc, &args);
    let args: Box<[Arg]> = args.into();
    match (lends_before_last(&args), gives) {
        (false, false) => by_count::<Value>(f, args, last, site),
        (false, true) => by_count::<Cell<Value>>(f, args, last, site),
        (true, _) => by_count::<ArgVal>(f, args, last, site),
    }
}

/// A call of a built-in that takes no function, chooses no branch and has no constraints, its
/// `N` values before the last in `S`.
#[inline(always)]
fn plain_call<S: ArgSlot, const N: usize>(f: &NativeFn, args: &[Arg], last: &LastArg, cx: &mut Ctx) -> Result<Value, Error> {
    let mut vs: [S; N] = std::array::from_fn(|_| S::new());
    fill_vals(args, &mut vs, cx)?;
    let l = last.eval(cx)?;
    let view = cx.view();
    let r = f.call(&S::call(&NoFns { plain: view.plain, dicts: &[] }, &vs, view.env), last.of(l, view.plain));
    vs.into_iter().for_each(S::drop_value);
    r
}

/// `plain_call` of more values than `plain_code` makes places for on the stack.
fn plain_call_many<S: ArgSlot>(f: &NativeFn, args: &[Arg], last: &LastArg, cx: &mut Ctx) -> Result<Value, Error> {
    let mut vs: Vec<S> = (0..args.len()).map(|_| S::new()).collect();
    fill_vals(args, &mut vs, cx)?;
    let l = last.eval(cx)?;
    let view = cx.view();
    let r = f.call(&S::call(&NoFns { plain: view.plain, dicts: &[] }, &vs, view.env), last.of(l, view.plain));
    vs.into_iter().for_each(S::drop_value);
    r
}

/// The values the call gives for `args`, put in `vals`.
#[inline(always)]
fn fill_vals<S: ArgSlot>(args: &[Arg], vals: &mut [S], cx: &mut Ctx) -> Result<(), Error> {
    for (a, v) in args.iter().zip(vals) {
        match a {
            Arg::Val(e) => v.set(e.eval(cx)?),
            Arg::Fn(FnSrc::Val(e)) => v.set(e(cx)?),
            Arg::Lend(s) => v.lend(*s),
            Arg::Fn(_) | Arg::Branch(_) => {}
        }
    }
    Ok(())
}

/// The last argument of a call of a built-in: evaluated, lent from the frame, or not written.
struct LastArg {
    val: Option<Ex>,
    lent: Option<u32>,
}

impl LastArg {
    /// Its value where it is evaluated, else `Value::Nothing`.
    #[inline]
    fn eval(&self, cx: &mut Ctx) -> Result<Value, Error> {
        match &self.val {
            Some(e) => e.eval(cx),
            None => Ok(Value::Nothing),
        }
    }

    /// The last argument: lent from the frame `plain`, else the value `v` evaluated.
    #[inline]
    fn of<'v>(&self, v: Value, plain: &'v [Value]) -> Last<'v> {
        match self.lent {
            Some(s) => Last::Ref(&plain[s as usize]),
            None => Last::Own(v),
        }
    }
}


/// A call of a built-in.
struct BuiltinCode {
    f: NativeFn,
    choose: Option<Arc<crate::host::builtins::Choose>>,
    args: Box<[Arg]>,
    /// Some argument is evaluated: a value, or a function value.
    evaluates: bool,
    last: LastArg,
    dicts: Arc<[Dict]>,
}

impl BuiltinCode {
    #[inline]
    fn run<S: ArgSlot>(&self, cx: &mut Ctx) -> Result<Value, Error> {
        match (self.evaluates, self.args.len()) {
            (false, _) => self.go::<S>(cx, &[]),
            (true, n @ 1..=4) => {
                let mut vals: [S; 4] = std::array::from_fn(|_| S::new());
                fill_vals(&self.args, &mut vals[..n], cx)?;
                self.go(cx, &vals[..n])
            }
            (true, n) => {
                let mut vals: Vec<S> = (0..n).map(|_| S::new()).collect();
                fill_vals(&self.args, &mut vals, cx)?;
                self.go(cx, &vals)
            }
        }
    }

    #[inline]
    fn go<S: ArgSlot>(&self, cx: &mut Ctx, given: &[S]) -> Result<Value, Error> {
        let l = self.last.eval(cx)?;
        let env = cx.env;
        let (i, v) = {
            let view = cx.view();
            let last = self.last.of(l, view.plain);
            let args = ArgFns { code: self, cx: &view, vals: S::slots(given) };
            let call = S::call(&args, given, env);
            let Some(choose) = &self.choose else { return self.f.call(&call, last) };
            let (i, v) = choose(&call, last)?;
            if !matches!(self.args[i], Arg::Branch(_)) {
                return args.run(i, v);
            }
            (i, v)
        };
        match &self.args[i] {
            Arg::Branch(b) => b.run(cx, v),
            _ => unreachable!("a branch"),
        }
    }
}

/// The code of the method `m` of `imp`, where it is a typed host function on words given no
/// dictionary.
fn on_words(imp: &ImplDef, m: usize) -> Option<NativeFn> {
    match &imp.methods()[m] {
        crate::types::traits::Method::Extern { sig, imp: Impl::Native(f) } if sig.wheres.is_empty() && f.words().is_some() => Some(f.clone()),
        _ => None,
    }
}

/// The function arguments of a call of `code`, a function value's in `vals`.
struct ArgFns<'a> {
    code: &'a BuiltinCode,
    cx: &'a View<'a>,
    vals: Slots<'a>,
}

impl ArgFns<'_> {
    /// `f` on the function value argument `i` holds.
    fn with_fn<R>(&self, i: usize, f: impl FnOnce(&Value) -> R) -> R {
        self.vals.with_fn(i, self.cx.plain, f)
    }
}

impl IrArgs for ArgFns<'_> {
    fn len(&self) -> usize {
        self.code.args.len()
    }

    #[inline]
    fn run(&self, i: usize, v: Value) -> Result<Value, Error> {
        match &self.code.args[i] {
            Arg::Fn(FnSrc::Static(c)) => c.call(self.cx, v),
            Arg::Fn(FnSrc::Param(k)) => self.cx.fns[*k as usize].call(self.cx.env, v),
            Arg::Fn(FnSrc::Val(_)) => self.with_fn(i, |f| match f {
                Value::Fn(c) => call_closure(self.cx.env, c, v),
                _ => Err(Error::new(format!("internal error: argument {i} is no function"))),
            }),
            Arg::Val(_) | Arg::Branch(_) | Arg::Lend(_) => Err(Error::new(format!("internal error: argument {i} is no function to run here"))),
        }
    }

    #[inline]
    fn test(&self, i: usize, v: &Value) -> Result<bool, Error> {
        match &self.code.args[i] {
            Arg::Fn(FnSrc::Static(c)) => c.test(self.cx, v),
            _ => crate::host::call::nonzero(self.run(i, v.clone())?),
        }
    }

    fn fun(&self, i: usize) -> crate::host::fun::Fun<'_> {
        let f = match &self.code.args[i] {
            Arg::Fn(FnSrc::Static(c)) => FnRef::ByRef(c, self.cx),
            Arg::Fn(FnSrc::Param(k)) => self.cx.fns[*k as usize].clone(),
            Arg::Fn(FnSrc::Val(_)) => self.with_fn(i, |f| match f {
                Value::Fn(c) => FnRef::Val(c.clone()),
                _ => FnRef::Gone,
            }),
            Arg::Val(_) | Arg::Branch(_) | Arg::Lend(_) => FnRef::Gone,
        };
        crate::host::fun::Fun::ir(f, self.cx.env)
    }

    fn dicts(&self) -> &[Dict] {
        &self.code.dicts
    }

    fn plain(&self) -> &[Value] {
        self.cx.plain
    }
}

// Fields.

/// The positions of what `tag` carries that a change puts values at, in order, and which value each.
struct Puts {
    tag: crate::sym::Sym,
    /// It carries one value, which is the field.
    whole: bool,
    at: Box<[(usize, usize)]>,
}

fn no_field() -> Error {
    Error::new("internal error: a field of a value without it")
}

/// The place in `at` of the tag `t`.
#[inline]
fn of_tag<T>(at: &[T], t: crate::sym::Sym, tag: impl Fn(&T) -> crate::sym::Sym) -> Result<&T, Error> {
    match at {
        [one] => Ok(one),
        at => at.iter().find(|p| tag(p) == t).ok_or_else(no_field),
    }
}

fn field_of(v: &Value, at: &[ir::Place]) -> Result<Value, Error> {
    match v {
        Value::Sum(t, Some(c)) if of_tag(at, *t, |p| p.tag)?.of == 1 => Ok((***c).clone()),
        Value::Tag(t, vs) => match of_tag(at, *t, |p| p.tag)? {
            p if p.of == 1 => Ok(Value::Tuple(vs.clone())),
            p => vs.get(p.at).cloned().ok_or_else(no_field),
        },
        _ => Err(no_field()),
    }
}

/// `field_of`, moved out of `v` where nothing else holds it.
fn field_out(v: &mut Value, at: &[ir::Place]) -> Result<Value, Error> {
    match v {
        Value::Sum(_, Some(c)) => {
            if let Some(c) = Rc::get_mut(c) {
                return Ok(std::mem::take(&mut **c));
            }
        }
        Value::Tag(t, vs) => {
            let p = of_tag(at, *t, |p| p.tag)?;
            if p.of > 1
                && let Some(vs) = Rc::get_mut(vs)
            {
                return vs.get_mut(p.at).map(std::mem::take).ok_or_else(no_field);
            }
        }
        _ => {}
    }
    field_of(v, at)
}

/// `on` with the values `with`, which it leaves empty, where `puts` says: changed itself where nothing
/// else holds what it carries.
fn changed(on: Value, puts: &[Puts], with: &mut [Value]) -> Result<Value, Error> {
    let mut value = |k: usize| std::mem::take(&mut with[k]);
    match on {
        Value::Tag(t, mut vs) => {
            let puts = of_tag(puts, t, |p| p.tag)?;
            if puts.whole {
                let Value::Tuple(new) = value(0) else { return Err(no_field()) };
                return Ok(Value::Tag(t, new));
            }
            match Rc::get_mut(&mut vs) {
                Some(f) => {
                    let f: &mut [Value] = f;
                    puts.at.iter().for_each(|(at, k)| replace(&mut f[*at], value(*k)));
                }
                None => {
                    let new = Fields::of(vs.len(), |i| match puts.at.iter().find(|(at, _)| *at == i) {
                        Some((_, k)) => value(*k),
                        None => vs[i].clone(),
                    });
                    vs = Rc::new(new.into());
                }
            }
            Ok(Value::Tag(t, vs))
        }
        Value::Sum(t, Some(mut c)) => {
            of_tag(puts, t, |p| p.tag)?;
            match Rc::get_mut(&mut c) {
                Some(c) => **c = value(0),
                None => c = Rc::new(value(0).into()),
            }
            Ok(Value::Sum(t, Some(c)))
        }
        _ => Err(no_field()),
    }
}

/// The value of `tag` carrying `with` at the positions `order` gives each, which it leaves empty, made in the
/// memory of `on` where nothing else holds it and it holds the same: one value, or positions.
fn made_in(on: Value, tag: crate::sym::Sym, order: &[usize], with: &mut [Value]) -> Result<Value, Error> {
    let mut value = |p: usize| std::mem::take(&mut with[order[p]]);
    Ok(match (on, order.len()) {
        (Value::Sum(_, Some(mut c)), 1) => {
            match Rc::get_mut(&mut c) {
                Some(c) => **c = value(0),
                None => c = Rc::new(value(0).into()),
            }
            Value::Sum(tag, Some(c))
        }
        (_, 1) => Value::Sum(tag, Some(Rc::new(value(0).into()))),
        (Value::Tag(_, mut vs), n) => {
            match Rc::get_mut(&mut vs) {
                Some(f) if f.len() == n => {
                    let f: &mut [Value] = f;
                    f.iter_mut().enumerate().for_each(|(k, x)| replace(x, value(k)));
                }
                Some(f) => **f = Fields::of(n, value),
                None => vs = Rc::new(Fields::of(n, value).into()),
            }
            Value::Tag(tag, vs)
        }
        (_, n) => Value::Tag(tag, Rc::new(Fields::of(n, value).into())),
    })
}

// The IR read.

/// How many times each local of `b` is read, inside its blocks too.
fn count(b: &Block, uses: &mut [u32]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| count(b, uses));
    }
    let add = |a: &Atom, uses: &mut [u32]| {
        if let Atom::Local(l) = a {
            uses[*l as usize] += 1;
        }
    };
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut |a| add(a, uses));
                for blk in walk::blocks(r) {
                    count(blk, uses);
                }
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => add(a, uses),
        }
    }
    add(&b.ret, uses);
}

/// Marks the locals code run while the frame is borrowed binds: inside the closure of a step,
/// where `inside`, every local bound, the closures' parameters and copies too.
/// The reads of fields, other than numbers, of values bound once outside cells, each with the local
/// whose place holds the value it reads a field of; not those in a block that changes the value, which
/// may move them out (`own::fields_out`).
fn held_in(f: &FnDef, cells: &[bool], naive: bool) -> BTreeMap<LocalId, LocalId> {
    fn block(b: &Block, f: &FnDef, cells: &[bool], bound: &[u32], out: &mut BTreeMap<LocalId, LocalId>) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| block(b, f, cells, bound, out));
        }
        let changed: Vec<LocalId> = b.stmts.iter().filter_map(|s| match &s.kind {
            StmtKind::Let(_, Rhs::Change(ir::Change { on: Atom::Local(x), .. })) => Some(*x),
            _ => None,
        }).collect();
        for s in &b.stmts {
            if let StmtKind::Let(l, Rhs::Field(ir::Field { on: Atom::Local(on), .. })) = &s.kind
                && !changed.contains(on)
                && !cells[*l as usize]
                && !matches!(f.local(*l).ty, Ty::Fn(..))
                && f.local(*l).ty.carrier() != Some(crate::host::rep::Carrier::Word)
            {
                let root = out.get(on).copied().unwrap_or(*on);
                if !cells[root as usize] && bound[root as usize] <= 1 {
                    out.insert(*l, root);
                }
            }
            if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
                walk::blocks(r).for_each(|b| block(b, f, cells, bound, out));
            }
        }
    }
    let mut out = BTreeMap::new();
    if !naive {
        let mut bound = vec![0u32; f.locals.len()];
        crate::ir::own::count_binds(&f.body, &mut bound);
        block(&f.body, f, cells, &bound, &mut out);
    }
    out
}

/// Of the fields `held`, those read again from the value at each read (`Cc::lent_field`): no statement
/// moves the value while they may still be read, the value being moved where `moves` says either way.
fn kept_in_place(f: &FnDef, mut held: BTreeMap<LocalId, LocalId>, moves: &FastMap<usize, Vec<LocalId>>) -> BTreeMap<LocalId, LocalId> {
    if held.is_empty() {
        return held;
    }
    let roots: BTreeSet<LocalId> = held.values().copied().collect();
    let mut later = BTreeSet::new();
    crate::ir::own::last_reads(f, &Default::default(), &[], &held, &mut |s, m| {
        let before = moves.get(&(std::ptr::from_ref(s) as usize));
        for r in &roots {
            if m.contains(r) != before.is_some_and(|b| b.contains(r)) {
                later.insert(*r);
            }
        }
    }, &mut |_, _| {});
    held.retain(|_, r| !later.contains(r));
    held
}

fn mark_cells(b: &Block, inside: bool, cells: &mut [bool]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| mark_cells(b, inside, cells));
    }
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(l, r) => {
                if inside {
                    cells[*l as usize] = true;
                }
                let inside = inside || matches!(r, Rhs::Closure(c) if c.kind == ClosureKind::ByRef && !c.branch);
                mark_rhs_cells(r, inside, cells);
            }
            StmtKind::Do(r) => mark_rhs_cells(r, inside || matches!(r, Rhs::Closure(c) if c.kind == ClosureKind::ByRef), cells),
            StmtKind::Unpack(ls, _) => {
                if inside {
                    ls.iter().flatten().for_each(|l| cells[*l as usize] = true);
                }
            }
            StmtKind::SetGlobal(..) => {}
        }
    }
}

/// `mark_cells` of `r`, `inside` for a closure where its body runs while the frame is borrowed.
fn mark_rhs_cells(r: &Rhs, inside: bool, cells: &mut [bool]) {
    match r {
        Rhs::Closure(c) => {
            if inside {
                walk::closure_binds(c).for_each(|l| cells[l as usize] = true);
            }
            mark_cells(&c.body, inside, cells);
        }
        Rhs::Case(c) => {
            for a in &c.arms {
                if inside && let Some(l) = a.bind {
                    cells[l as usize] = true;
                }
                mark_cells(&a.body, inside, cells);
            }
        }
        r => walk::blocks(r).for_each(|b| mark_cells(b, inside, cells)),
    }
}


/// What a statement reads in place: a number where it is kept or a constant, or other code.
pub(crate) enum Opd {
    L(Leaf),
    Ex(Ex),
}

/// A number read in place: a constant, or a value of the frame `Ctx::own` or `View::plain`.
#[derive(Clone, Copy)]
pub(crate) enum Leaf {
    Const(u64),
    Own(u32),
    Plain(u32),
}

impl Opd {
    fn ex(self) -> Ex {
        match self {
            Opd::Ex(e) => e,
            Opd::L(Leaf::Const(n)) => Ex::W(Box::new(move |_| Ok(n))),
            Opd::L(Leaf::Own(s)) => Ex::W(Box::new(move |cx| word(&cx.own[s as usize]))),
            Opd::L(Leaf::Plain(s)) => Ex::W(Box::new(move |cx| word(&cx.plain[s as usize]))),
        }
    }

    pub(crate) fn w(self) -> W {
        self.ex().w()
    }

    fn slot(&self) -> Option<u32> {
        match self {
            Opd::L(Leaf::Own(s) | Leaf::Plain(s)) => Some(*s),
            _ => None,
        }
    }
}

#[inline(always)]
fn word(v: &Value) -> Result<u64, Error> {
    match v {
        Value::Word(n) => Ok(*n),
        _ => Err(Error::new("internal error: a number read is no word")),
    }
}

/// A number an operand of a statement on numbers reads, its kind known when the code is made.
trait Get: Send + Sync + 'static {
    fn get(&self, cx: &mut Ctx) -> Result<u64, Error>;
}

struct Const(u64);
struct InFrame(u32);

impl Get for Const {
    #[inline(always)]
    fn get(&self, _: &mut Ctx) -> Result<u64, Error> {
        Ok(self.0)
    }
}

impl Get for InFrame {
    #[inline(always)]
    fn get(&self, cx: &mut Ctx) -> Result<u64, Error> {
        let frame: &[Value] = match cx.own.is_empty() {
            true => cx.plain,
            false => cx.own,
        };
        word(&frame[self.0 as usize])
    }
}

impl Get for W {
    #[inline(always)]
    fn get(&self, cx: &mut Ctx) -> Result<u64, Error> {
        self(cx)
    }
}

/// `ws` where they are two operands and one is read in place, else `ws` again.
pub(crate) fn two_leaves(ws: Vec<Opd>) -> Result<(Opd, Opd), Vec<Opd>> {
    if ws.len() != 2 || !ws.iter().any(|o| matches!(o, Opd::L(_))) {
        return Err(ws);
    }
    let mut ws = ws.into_iter();
    Ok((ws.next().expect("two operands"), ws.next().expect("two operands")))
}

/// `op` on the numbers `a` and `b` give, read in that order.
pub(crate) fn words2<F: Fn(u64, u64) -> Result<u64, Error> + Send + Sync + 'static>(a: Opd, b: Opd, op: F) -> W {
    fn both<A: Get, B: Get, F: Fn(u64, u64) -> Result<u64, Error> + Send + Sync + 'static>(a: A, b: B, op: F) -> W {
        Box::new(move |cx| {
            let x = a.get(cx)?;
            let y = b.get(cx)?;
            op(x, y)
        })
    }
    match (a, b) {
        (Opd::L(Leaf::Const(x)), b) if let Some(y) = b.slot() => both(Const(x), InFrame(y), op),
        (a, Opd::L(Leaf::Const(y))) if let Some(x) = a.slot() => both(InFrame(x), Const(y), op),
        (a, b) if let (Some(x), Some(y)) = (a.slot(), b.slot()) => both(InFrame(x), InFrame(y), op),
        (Opd::L(Leaf::Const(x)), b @ Opd::Ex(_)) => both(Const(x), b.w(), op),
        (a, b @ Opd::Ex(_)) if let Some(x) = a.slot() => both(InFrame(x), b.w(), op),
        (a @ Opd::Ex(_), Opd::L(Leaf::Const(y))) => both(a.w(), Const(y), op),
        (a @ Opd::Ex(_), b) if let Some(y) = b.slot() => both(a.w(), InFrame(y), op),
        (a, b) => both(a.w(), b.w(), op),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sym::Sym;

    fn text(s: &str) -> Value {
        Value::Str(Rc::new(s.into()))
    }

    fn held(v: &Value) -> &Rc<super::super::eval::Inner<Fields>> {
        match v {
            Value::Tag(_, vs) => vs,
            _ => panic!("no value of a tag that holds positions"),
        }
    }

    fn layer(v: &Value) -> usize {
        match v {
            Value::Sum(_, Some(c)) => Rc::as_ptr(c) as usize,
            v => Rc::as_ptr(held(v)) as usize,
        }
    }

    fn all(v: &Value) -> Vec<String> {
        held(v).iter().map(|v| match v {
            Value::Str(s) => s.to_string(),
            Value::Word(n) => n.to_string(),
            _ => "-".into(),
        }).collect()
    }

    fn tuple(vs: Vec<Value>) -> Value {
        Value::Tuple(Rc::new(vs.into()))
    }

    /// A value of the tag `b` of two, that carries two texts and a number.
    fn sum() -> Value {
        Value::tagged(Sym::of("b"), Some(tuple(vec![text("x"), text("y"), Value::Word(1)])), true)
    }

    fn at(k: usize) -> Vec<ir::Place> {
        vec![ir::Place { tag: Sym::of("a"), at: 0, of: 1 }, ir::Place { tag: Sym::of("b"), at: k, of: 3 }]
    }

    fn put(v: Value, with: &mut [Value], at: &[(usize, usize)]) -> Value {
        let puts = [Puts { tag: Sym::of("a"), whole: true, at: [(0, 0)].into() }, Puts { tag: Sym::of("b"), whole: false, at: at.into() }];
        changed(v, &puts, with).unwrap()
    }

    #[test]
    fn a_value_held_alone_is_changed_itself() {
        let v = sum();
        let was = layer(&v);
        let v = put(v, &mut [Value::Word(2), text("z")], &[(1, 1), (2, 0)]);
        assert_eq!((layer(&v), all(&v)), (was, vec!["x".into(), "z".into(), "2".into()]));
    }

    #[test]
    fn what_is_shared_is_copied() {
        let v = sum();
        let (was, old) = (layer(&v), v.clone());
        let new = put(v, &mut [text("z")], &[(0, 0)]);
        assert!(layer(&new) != was && layer(&old) == was);
        assert_eq!((all(&old)[0].as_str(), all(&new)[0].as_str()), ("x", "z"));
    }

    #[test]
    fn a_field_is_moved_out_where_the_value_is_held_alone() {
        let mut v = sum();
        assert!(matches!(field_out(&mut v, &at(0)).unwrap(), Value::Str(s) if Rc::strong_count(&s) == 1));
        assert_eq!(all(&v)[0], "-");
        let mut v = sum();
        let old = v.clone();
        assert!(matches!(field_out(&mut v, &at(0)).unwrap(), Value::Str(s) if Rc::strong_count(&s) == 2));
        drop(old);
        assert!(matches!(field_of(&v, &at(2)).unwrap(), Value::Word(1)));
    }

    #[test]
    fn what_a_tag_carries_whole_is_one_field() {
        let one = |v: Value| Value::tagged(Sym::of("a"), Some(v), false);
        let carried = |v: &Value| (layer(v), matches!(v.as_some(), Some(Value::Str(s)) if &***s == "z"));
        let mut v = one(text("x"));
        let was = carried(&v).0;
        assert!(matches!(field_out(&mut v, &at(0)).unwrap(), Value::Str(_)));
        let v = put(v, &mut [text("z")], &[]);
        assert_eq!(carried(&v), (was, true));
        let new = put(v.clone(), &mut [text("y")], &[]);
        assert!(carried(&new).0 != was && carried(&v).1);
    }

    #[test]
    fn a_tag_made_of_a_tuple_holds_its_memory() {
        let t = tuple(vec![Value::Word(1), Value::Word(2)]);
        let Value::Tuple(r) = &t else { unreachable!() };
        let was = Rc::as_ptr(r) as usize;
        let v = Value::tagged(Sym::of("b"), Some(t.clone()), true);
        assert_eq!(layer(&v), was);
        // A tag whose definition writes no tuple type holds the tuple as one value.
        let one = Value::tagged(Sym::of("a"), Some(t), false);
        assert!(matches!(one.as_some(), Some(Value::Tuple(r)) if Rc::as_ptr(r) as usize == was));
    }

    #[test]
    fn a_value_is_made_in_the_memory_of_one_that_holds_the_same() {
        let made = |on: Value, n: usize| {
            let mut with: Vec<Value> = (0..n as u64).map(Value::Word).collect();
            made_in(on, Sym::of("c"), &(0..n).collect::<Vec<_>>(), &mut with).unwrap()
        };
        let v = sum();
        let was = layer(&v);
        let new = made(v, 2);
        assert_eq!((layer(&new), all(&new)), (was, vec!["0".into(), "1".into()]));
        let v = Value::tagged(Sym::of("a"), Some(text("x")), false);
        let was = layer(&v);
        assert_eq!(layer(&made(v, 1)), was);
        // One value and positions are held apart: a value of the other is made anew.
        assert!(matches!(made(sum(), 1), Value::Sum(_, Some(_))));
        assert!(matches!(made(Value::tagged(Sym::of("a"), Some(text("x")), false), 2), Value::Tag(..)));
    }
}
