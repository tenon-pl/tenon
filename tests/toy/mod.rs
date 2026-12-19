//! The toy host of the language's tests: the library `toy`, with the element type `sym` (module
//! `sym`, which every program opens) and the module `toy` (`(import toy)`): a budget type
//! `tally`, built-ins taking functions, the library state and a time limit, which the built-ins
//! that make or choose symbols check themselves; the module `ops` (`(import toy.ops)`), of
//! operators; and the module `results`, of functions on results. It uses only the public interface of `tenon_lang`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use tenon_lang::{Cond, Cx, Error, Foreign, Full, Global, Library, RepRef, RunCond, RunDict, RunStep, Start, Step, Tail, TailParam, Value, typed};
use tenon_std::List;

pub mod ops;
pub mod results;

/// The value of the toy's `unlimited`: no limit.
const UNLIMITED: i64 = i64::MAX;

/// A symbol: text that is a value of its own type.
#[derive(Clone)]
pub struct Sym(Rc<str>);

impl Foreign for Sym {
    const NAME: &'static str = "sym";

    fn same(&self, o: &Sym) -> bool {
        self.0 == o.0
    }

    fn show(&self) -> String {
        self.0.to_string()
    }
}

struct Node {
    left: Cell<i64>,
    from: Option<Rc<Node>>,
}

/// A budget; one taken from it is also taken from the tally it was made from. A copy is the
/// same tally, and counted (`copies`).
pub struct Tally(Rc<Node>);

impl Clone for Tally {
    fn clone(&self) -> Tally {
        COPIES.with(|n| n.set(n.get() + 1));
        Tally(self.0.clone())
    }
}

impl Tally {
    fn left(&self) -> i64 {
        self.0.left.get()
    }

    /// Takes one, here and from the tallies it was made from; false when none is left.
    fn take(&self) -> bool {
        if self.left() == 0 {
            return false;
        }
        let mut at = Some(&self.0);
        while let Some(n) = at {
            n.left.set((n.left.get() - 1).max(0));
            at = n.from.as_ref();
        }
        true
    }
}

impl Foreign for Tally {
    const NAME: &'static str = "tally";

    fn same(&self, o: &Tally) -> bool {
        Rc::ptr_eq(&self.0, &o.0)
    }

    fn show(&self) -> String {
        match self.left() {
            UNLIMITED => "tally(unlimited)".into(),
            n => format!("tally({n})"),
        }
    }
}

/// The scopes a call is in, the library's state.
struct Depth(i64);

thread_local! {
    static TIME_LIMIT: Cell<Option<Global>> = const { Cell::new(None) };
    static MODE: Cell<Option<Global>> = const { Cell::new(None) };
    static BUDGET: Cell<Option<Global>> = const { Cell::new(None) };
    static MEMO: RefCell<HashMap<(String, u64, String), List<Sym>>> = RefCell::new(HashMap::new());
    static MEMO_HITS: Cell<u64> = const { Cell::new(0) };
    static COPIES: Cell<u64> = const { Cell::new(0) };
}

/// A function on lists of symbols, as a run in process gives it.
type Syms = RunStep<List<Sym>, List<Sym>>;

pub fn sym(s: &str) -> Sym {
    Sym(s.into())
}

/// The symbol of the digits of a literal with the suffix s, written in decimal: `0x1f_s` is `31`.
pub fn sym_of(digits: &str) -> Result<Sym, Error> {
    let n = match digits.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16),
        None => digits.parse(),
    };
    n.map(|n| Sym(n.to_string().into())).map_err(|_| Error::new("a symbol of digits holds a number up to 4294967295"))
}

pub fn size(s: &Sym) -> i64 {
    s.0.chars().count() as i64
}

pub fn vowels(s: &Sym) -> i64 {
    s.0.chars().filter(|c| "aeiouAEIOU".contains(*c)).count() as i64
}

pub fn eq(x: &Sym, y: &Sym) -> i64 {
    x.same(y) as i64
}

pub fn show_sym(s: &Sym) -> String {
    s.show()
}

pub fn show_tally(t: &Tally) -> String {
    t.show()
}

pub fn shorter(k: i32, s: &Sym) -> i32 {
    (size(s) as i32).wrapping_sub(k)
}

pub fn first_of_two<A, B>(t: (A, B)) -> A {
    t.0
}

pub fn twin<A>(x: A, _: A) -> A {
    x
}

pub fn turned<A>(mut l: List<A>) -> List<A> {
    l.reverse();
    l
}

pub fn counts<A>(l: &List<A>) -> i64 {
    l.len() as i64
}

pub fn swapped<A, B>(t: (A, B)) -> (B, A) {
    (t.1, t.0)
}

pub fn or<A>(x: Option<A>, y: A) -> A {
    x.unwrap_or(y)
}

/// `x` where `f` gives a value for it.
pub fn held_for<A: Clone, S: Step<A, A>>(cx: &Cx, f: &S, x: A) -> Result<A, Error> {
    f.call(cx, x.clone())?;
    Ok(x)
}

pub fn low32(n: i64) -> i64 {
    n as u32 as i64
}

pub fn byte_at(i: i64, s: &Sym) -> u8 {
    let b = s.0.as_bytes();
    let at = if i < 0 { b.len() as i64 + i } else { i };
    usize::try_from(at).ok().and_then(|at| b.get(at)).copied().unwrap_or(0)
}

pub fn total(xs: List<i16>) -> i64 {
    xs.iter().map(|x| *x as i64).sum()
}

pub fn scaled(n: i8, x: f32) -> f32 {
    x * n as f32
}

pub fn stop(msg: &str) -> Result<(), Error> {
    Err(Error::new(msg))
}

pub fn abort(msg: &str) -> Result<(), Error> {
    Err(Error::new(msg))
}

pub fn r#yield(s: &Sym) -> Sym {
    Sym(format!("{0}{0}", s.0).into())
}

pub fn upper(s: &Sym) -> Sym {
    if past() {
        return s.clone();
    }
    Sym(s.0.to_uppercase().into())
}

/// The count `n`, 0 where it is negative.
fn count(n: i64) -> usize {
    usize::try_from(n.max(0)).unwrap_or(usize::MAX)
}

fn capitals(n: usize, s: &Sym) -> Sym {
    let (head, tail): (String, String) = (s.0.chars().take(n).collect(), s.0.chars().skip(n).collect());
    Sym(format!("{}{tail}", head.to_uppercase()).into())
}

pub fn caps(n: i64, s: &Sym) -> Sym {
    if past() {
        return s.clone();
    }
    capitals(count(n), s)
}

fn cut(n: usize, s: &Sym) -> Sym {
    Sym(s.0.chars().take(n).collect::<String>().into())
}

pub fn trim(n: i64, s: &Sym) -> Sym {
    if past() {
        return s.clone();
    }
    cut(count(n), s)
}

pub fn clip(t: &Tally, s: &Sym) -> Sym {
    if past() {
        return s.clone();
    }
    cut(count(t.left()), s)
}

pub fn drop_first(s: &Sym) -> Option<Sym> {
    if past() {
        return Some(s.clone());
    }
    let mut c = s.0.chars();
    c.next().map(|_| Sym(c.as_str().into()))
}

fn each_char(s: &Sym) -> List<Sym> {
    s.0.chars().map(|c| Sym(c.to_string().into())).collect()
}

pub fn chars(s: &Sym) -> List<Sym> {
    if past() {
        return List(vec![s.clone()]);
    }
    each_char(s)
}

pub fn every(n: i64, g: List<Sym>) -> List<Sym> {
    match count(n) {
        0 => List::default(),
        n => g.into_iter().step_by(n).collect(),
    }
}

pub fn new_tally(n: i64) -> Tally {
    Tally(Rc::new(Node { left: Cell::new(n.max(0)), from: None }))
}

pub fn tally(n: i64, from: &Tally) -> Tally {
    Tally(Rc::new(Node { left: Cell::new(n.max(0).min(from.left())), from: Some(from.0.clone()) }))
}

pub fn copies() -> i64 {
    COPIES.with(Cell::get) as i64
}

pub fn left(t: &Tally) -> i64 {
    t.left()
}

pub fn memo_hits() -> i64 {
    MEMO_HITS.with(Cell::get) as i64
}

pub fn mode_seen() -> String {
    match MODE.with(Cell::get).map(Global::value) {
        Some(Value::Str(s)) => s.to_string(),
        _ => String::new(),
    }
}

pub fn budget_seen() -> i64 {
    BUDGET.with(Cell::get).map_or(0, |g| Tally::from_ref(&g.value()).left())
}

fn joined(g: &[Sym]) -> Sym {
    Sym(g.iter().map(|s| s.0.to_string()).collect::<String>().into())
}

pub fn best<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, k: i64, ps: &[S], g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let mut out: List<Sym> = List::default();
    for p in ps {
        for v in p.call(cx, g.clone())? {
            if !out.iter().any(|o| o.same(&v)) {
                out.push(v);
            }
        }
    }
    out.sort_by_key(size);
    out.truncate(count(k).max(1));
    Ok(out)
}

pub fn on_chars<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, p: &S, s: &Sym) -> Result<Sym, Error> {
    if past() {
        return Ok(s.clone());
    }
    Ok(joined(&p.call(cx, each_char(s))?))
}

pub fn retry<C: Cond<List<Sym>>, P: Step<List<Sym>, List<Sym>>, Q: Step<List<Sym>, List<Sym>>>(cx: &Cx, c: &C, a: &P, b: &Q, g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let out = a.call(cx, g.clone())?;
    if !c.holds(cx, &out)? {
        return Ok(out);
    }
    let again = b.call(cx, g)?;
    let take = match (again.first(), out.first()) {
        (Some(b), Some(a)) => size(b) <= size(a),
        (b, _) => b.is_some(),
    };
    Ok(if take { again } else { out })
}

pub fn relate<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, t: &Tally, k: (i64, i64), sub: &S, s: &Sym) -> Result<Sym, Error> {
    if past() {
        return Ok(s.clone());
    }
    let (a, b) = k;
    let s = cut(count(a).saturating_add(count(b)), &cut(count(t.left()), s));
    Ok(joined(&sub.call(cx, each_char(&s))?))
}

pub fn scope<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, p: &S, g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let d = cx.state::<Depth>().map_or(0, |d| d.0);
    cx.with_state(Rc::new(Depth(d + 1)), || p.call(cx, g))
}

pub fn scopes(cx: &Cx) -> i64 {
    cx.state::<Depth>().map_or(0, |d| d.0)
}

pub fn tag<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, _: &str, p: &S, g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    p.call(cx, g)
}

pub fn counted<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, p: &S, g: List<Sym>) -> Result<(List<Sym>, i64), Error> {
    let out = p.call(cx, g)?;
    let n = out.len() as i64;
    Ok((out, n))
}

pub fn memo<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, k: &str, t: &Tally, p: &S, g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let key = p.id(cx).map(|id| (k.to_string(), id, format!("{:?}", g.iter().map(Sym::show).collect::<Vec<_>>())));
    if let Some(v) = key.as_ref().and_then(|k| MEMO.with(|m| m.borrow().get(k).cloned())) {
        MEMO_HITS.with(|h| h.set(h.get() + 1));
        return Ok(v);
    }
    if !t.take() {
        return Ok(g);
    }
    let out = p.call(cx, g)?;
    if let Some(k) = key {
        MEMO.with(|m| m.borrow_mut().insert(k, out.clone()));
    }
    Ok(out)
}

pub fn hour(n: i64) -> u64 {
    n as u64
}

pub fn eq_hour(x: u64, y: u64) -> i64 {
    (x % 12 == y % 12) as i64
}

pub fn show_hour(h: u64) -> String {
    format!("{h}h")
}

pub fn closed<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, p: &S, g: List<Sym>) -> Result<List<Sym>, Error> {
    cx.scoped(|| p.call(cx, g))
}

pub fn kept<C: Cond<Sym>>(cx: &Cx, c: &C, mut g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let mut error = None;
    g.retain(|s| {
        error.is_some()
            || c.holds(cx, s).unwrap_or_else(|e| {
                error = Some(e);
                true
            })
    });
    error.map_or(Ok(g), Err)
}

pub fn skip<T>(x: T) -> T {
    x
}

pub fn alt<A>(k: i64, p: TailParam<A>, q: TailParam<A>, x: A) -> Tail<A> {
    match k.rem_euclid(2) {
        1 => p.on(x),
        _ => q.on(x),
    }
}

pub fn through<A, M, R, F: Step<M, R>, G: Step<A, M>>(cx: &Cx, f: &F, g: &G, x: A) -> Result<R, Error> {
    f.call(cx, g.call(cx, x)?)
}

pub fn ask<F: Step<Sym, Option<i64>>>(cx: &Cx, f: &F, s: &Sym) -> Result<i64, Error> {
    Ok(f.call(cx, s.clone())?.unwrap_or(0) + f.call(cx, s.clone())?.unwrap_or(0))
}

pub fn step_name<P: Step<List<Sym>, List<Sym>>>(cx: &Cx, p: &P, _: List<Sym>) -> Arc<str> {
    p.name(cx).into()
}

pub fn cond_name<C: Cond<Sym>>(cx: &Cx, c: &C, _: &Sym) -> Arc<str> {
    c.name(cx).into()
}

pub fn same_cond<C: Cond<Sym>, D: Cond<Sym>>(cx: &Cx, c: &C, d: &D, _: &Sym) -> i64 {
    (c.id(cx).is_some() && c.id(cx) == d.id(cx)) as i64
}

pub fn same_step<A, B, F: Step<A, B>, G: Step<A, B>>(cx: &Cx, f: &F, g: &G, _: A) -> i64 {
    (f.id(cx).is_some() && f.id(cx) == g.id(cx)) as i64
}

pub fn place(c: &str, s: &Sym) -> Option<i64> {
    s.0.chars().position(|x| c.starts_with(x)).map(|at| at as i64)
}

pub fn pair_name<A, P: Step<A, i64>>(cx: &Cx, p: &P, _: i64) -> Arc<str> {
    p.name(cx).into()
}

pub fn step_names<P: Step<List<Sym>, List<Sym>>>(cx: &Cx, ps: &[P], _: List<Sym>) -> Arc<str> {
    ps.iter().map(|p| p.name(cx)).collect::<Vec<_>>().join(" ").into()
}

pub fn clock() -> i64 {
    (clock_ns() / 1_000_000) as i64
}

/// Nanoseconds since the process first read the clock.
fn clock_ns() -> u64 {
    static EPOCH: LazyLock<std::time::Instant> = LazyLock::new(std::time::Instant::now);
    EPOCH.elapsed().as_nanos() as u64
}

fn past() -> bool {
    let Some(g) = TIME_LIMIT.with(Cell::get) else { return false };
    let Some(at) = g.word().map(|at| at as i64).filter(|at| *at != UNLIMITED) else { return false };
    clock_ns() as i64 >= at.saturating_mul(1_000_000)
}

fn start(s: &Start) {
    static NAMES: LazyLock<[Full; 3]> = LazyLock::new(|| ["toy.time_limit", "toy.mode", "toy.budget"].map(Full::of_text));
    let [time_limit, mode, budget] = *NAMES;
    TIME_LIMIT.with(|t| t.set(s.global(time_limit)));
    MODE.with(|m| m.set(s.global(mode)));
    BUDGET.with(|b| b.set(s.global(budget)));
    MEMO.with(|m| m.borrow_mut().clear());
    MEMO_HITS.with(|h| h.set(0));
}

include!("registered.rs");

/// The library `toy`: the sources `sym`, which every program opens, and `toy`.
pub fn library() -> Library {
    let mut l = Library::new("toy");
    l.source("sym", include_str!("sym.tn"), "the toy host's element type");
    l.source("toy", include_str!("toy.tn"), "the toy host's library");
    l.source("ops", include_str!("ops.tn"), "the toy host's operators");
    l.source("results", include_str!("results.tn"), "the toy host's functions on results");
    l.opens("sym");
    register(&mut l);
    l.typed("ops.<++>", typed!(ops::in_turn::<Value>));
    l.typed("@prefix ops.<++>", typed!(ops::reversed::<Value>));
    l.typed("ops.<**>", typed!(ops::equals::<Value, RunDict>));
    l.typed("ops.<|~>", typed!(ops::or_else::<Value>));
    l.typed("@prefix ops.<|~>", typed!(ops::told::<Value>));
    l.typed("ops.<->", typed!(ops::first::<Value, Value>));
    l.typed("ops.<-/>", typed!(ops::second::<Value, Value>));
    l.typed("@prefix ops.<->", typed!(ops::swapped::<Value, Value>));
    l.typed("ops.<=>", typed!(ops::compared::<Value, RunDict, RunDict>));
    l.typed("@prefix ops.<=>", typed!(ops::shown::<Value, RunDict>));
    l.typed("ops.<=/>", typed!(ops::both_shown::<Value, Value, RunDict, RunDict>));
    l.typed("results.all", typed!(results::all::<Value, Value>));
    l.typed("results.turned", typed!(results::turned::<Value, Value>));
    l.typed("results.value", typed!(results::value::<Value, Value>));
    l.typed("results.same", typed!(results::same::<Value>));
    l.typed("results.twice", typed!(results::twice::<RunStep<i64, Result<i64, Arc<str>>>>));
    l.typed("results.with_half", typed!(results::with_half::<Value, RunStep<Result<i64, String>, Value>>));
    l.typed("results.inner", typed!(results::inner::<Value, Value>));
    l.typed("results.or_else", typed!(results::or_else::<Value, Value, RunStep<Value, Result<Value, Value>>>));
    l.typed("results.either", typed!(results::either));
    l.typed("toy.on_chars", typed!(on_chars::<Syms>));
    l.typed("toy.best", typed!(best::<Syms>));
    l.typed("toy.retry", typed!(retry::<RunCond<List<Sym>>, Syms, Syms>));
    l.typed("toy.relate", typed!(relate::<Syms>));
    l.typed("toy.scope", typed!(scope::<Syms>));
    l.typed("toy.closed", typed!(closed::<Syms>));
    l.typed("toy.tag", typed!(tag::<Syms>));
    l.typed("toy.counted", typed!(counted::<Syms>));
    l.typed("toy.memo", typed!(memo::<Syms>));
    l.typed("toy.kept", typed!(kept::<RunCond<Sym>>));
    l.typed("toy.skip", typed!(skip::<Value>));
    l.typed("toy.held_num", typed!(held_for::<Value, RunStep<Value, Value>>));
    l.typed("toy.held_long", typed!(held_for::<Value, RunStep<Value, Value>>));
    l.typed("toy.turned_long", typed!(turned::<Value>));
    l.typed("toy.counts_long", typed!(counts::<Value>));
    l.typed("toy.swap_long", typed!(swapped::<Value, Value>));
    l.typed("toy.or_long", typed!(or::<Value>));
    l.typed("toy.keep_long", typed!(skip::<Value>));
    l.typed("toy.first_of_two", typed!(first_of_two::<Value, Value>));
    l.typed("toy.twin", typed!(twin::<Value>));
    l.typed("toy.alt", typed!(alt::<Value>));
    l.typed("toy.through", typed!(through::<Value, Value, Value, RunStep<Value, Value>, RunStep<Value, Value>>));
    l.typed("toy.ask", typed!(ask::<RunStep<Sym, Option<i64>>>));
    l.typed("toy.step_name", typed!(step_name::<RunStep<List<Sym>, List<Sym>>>));
    l.typed("toy.cond_name", typed!(cond_name::<RunCond<Sym>>));
    l.typed("toy.same_cond", typed!(same_cond::<RunCond<Sym>, RunCond<Sym>>));
    l.typed("toy.same_step", typed!(same_step::<Value, Value, RunStep<Value, Value>, RunStep<Value, Value>>));
    l.typed("toy.pair_name", typed!(pair_name::<Value, RunStep<Value, i64>>));
    l.typed("toy.step_names", typed!(step_names::<RunStep<List<Sym>, List<Sym>>>));
    l.on_start(start);
    l
}
