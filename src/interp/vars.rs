//! The global variables of the runs on a thread: their positions and types, their values,
//! dynamically scoped by shallow binding.

use super::eval::Value;
use crate::parse::source::prelude_names;
use crate::sym::{Full, Sym};
use crate::types::Ty;

/// A variable of the runs on this thread, one the source files define.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Var {
    pub name: Sym,
    pub module: Sym,
}

impl Var {
    /// `MODULE.NAME`.
    pub fn full(&self) -> Full {
        Full::new(self.module, self.name)
    }

    /// The name as the parse under way writes it (`names::shown`).
    pub fn shown(&self) -> String {
        crate::parse::names::shown(self.module, self.name)
    }
}

/// The modules and names of the variables, in the order the source files first defined them in
/// this process; each keeps its position. Programs share it, so that a name has one says nothing
/// of the program read (`defined_at`).
static GLOBALS: std::sync::RwLock<Vec<Full>> = std::sync::RwLock::new(Vec::new());

/// The position in `GLOBALS` of each full name.
type Index = std::sync::RwLock<crate::hash::FastMap<Full, usize>>;
static GLOBAL_INDEX: std::sync::LazyLock<Index> = std::sync::LazyLock::new(Default::default);

/// The variable at position `i`.
pub fn var(i: usize) -> Var {
    let f = GLOBALS.read().unwrap()[i];
    Var { name: f.name, module: f.module }
}

/// What a parse defines that its later items and the runs of its program read: the variables
/// the source files define, by position, their types (by position; `None` until the check of a
/// definition gives one), and the modules (`names::Space`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub(crate) vars: crate::hash::ListSet<usize>,
    pub types: std::sync::Arc<Vec<Option<Ty>>>,
    pub space: crate::parse::names::Space,
    /// The literals the program converts when it starts, by number, in the order first read.
    pub(crate) literals: std::sync::Arc<Vec<crate::sema::ast::Literal>>,
    /// The numbers of the literals by a hash of their function and text.
    literal_at: std::sync::Arc<crate::hash::FastMap<u64, Vec<usize>>>,
}

/// The number of the literal `callee` converts from `text` to a value of `ty` in the parse under
/// way, which it records where it is new.
pub(crate) fn literal_id(text: &str, callee: Full, ty: &Ty) -> usize {
    use std::hash::BuildHasher;
    let key = rustc_hash::FxBuildHasher.hash_one((callee, text));
    crate::parse::names::parsed_mut(|p| {
        let at = p.literal_at.get(&key).and_then(|is| is.iter().copied().find(|&i| *p.literals[i].text == *text && p.literals[i].callee == callee && p.literals[i].ty == *ty));
        match at {
            Some(i) => i,
            None => {
                let ls = std::sync::Arc::make_mut(&mut p.literals);
                ls.push(crate::sema::ast::Literal { text: text.into(), callee, ty: ty.clone() });
                let i = ls.len() - 1;
                std::sync::Arc::make_mut(&mut p.literal_at).entry(key).or_default().push(i);
                i
            }
        }
    })
}

thread_local! {
    /// What the parse under way on this thread defines (`Compiled::globals`), while one is.
    pub(crate) static PARSED: std::cell::RefCell<Option<Parsed>> = const { std::cell::RefCell::new(None) };
}

/// The position of the variable the name `w` stands for (`names::resolve`) where the source
/// files of the parse under way, else the prelude, define it.
pub fn var_index(w: Sym) -> Option<usize> {
    defaults_read();
    defined_at(crate::parse::names::resolve(w)?)
}

/// The position of the variable of the full name `f` where the parse under way, else the prelude, defines it.
pub(crate) fn defined_at(f: Full) -> Option<usize> {
    position(f).filter(|i| is_defined(*i))
}

/// Whether the parse under way, else the prelude, defines the variable at `i`.
fn is_defined(i: usize) -> bool {
    match PARSED.with(|p| p.borrow().as_ref().map(|g| g.vars.has(&i))) {
        Some(found) => found,
        None => prelude_names().vars.has(&i),
    }
}

/// The type of the variable at `i` where the parse under way, else the prelude, gives it one.
pub(crate) fn type_of(i: usize) -> Option<Ty> {
    match PARSED.with(|p| p.borrow().as_ref().map(|g| g.types.get(i).cloned().flatten())) {
        Some(t) => t,
        None => prelude_names().types.get(i).cloned().flatten(),
    }
}

/// Records `t` as the type of the variable at `i` in the parse under way.
pub(crate) fn set_type(i: usize, t: Ty) {
    crate::parse::names::parsed_mut(|p| {
        let types = std::sync::Arc::make_mut(&mut p.types);
        if types.len() <= i {
            types.resize(i + 1, None);
        }
        types[i] = Some(t);
    });
}

/// The position of the variable of the full name `f`, whichever program defined it.
fn position(f: Full) -> Option<usize> {
    GLOBAL_INDEX.read().unwrap().get(&f).copied()
}

/// Whether the parse under way has defined the variable of the full name `f`.
pub(crate) fn parsed_defines(f: Full) -> bool {
    let Some(i) = position(f) else { return false };
    PARSED.with(|p| p.borrow().as_ref().is_some_and(|g| g.vars.has(&i)))
}

/// `f` with what `globals` holds defined, as a parse that defines it sees it; `f` may add more.
pub(crate) fn parsing<R>(globals: &mut Parsed, f: impl FnOnce() -> R) -> R {
    let mut parse = Some(std::mem::take(globals));
    let r = in_parse(&mut parse, f);
    *globals = parse.unwrap_or_default();
    r
}

/// `f` as outside any parse.
pub(crate) fn outside_parse<R>(f: impl FnOnce() -> R) -> R {
    crate::parse::names::hiding(Default::default(), || in_parse(&mut None, f))
}

/// `f` with `parse` as the parse under way, which is what `f` left of it after.
fn in_parse<R>(parse: &mut Option<Parsed>, f: impl FnOnce() -> R) -> R {
    crate::parse::names::forget_all();
    struct Back<'a>(&'a mut Option<Parsed>, Option<Parsed>);
    impl Drop for Back<'_> {
        fn drop(&mut self) {
            crate::parse::names::forget_all();
            *self.0 = PARSED.with(|p| p.replace(self.1.take()));
        }
    }
    let outer = PARSED.with(|p| p.replace(parse.take()));
    let _back = Back(parse, outer);
    f()
}

/// Records the variable at `i` as defined by the parse under way, in its module.
pub(crate) fn define(i: usize) {
    let v = var(i);
    crate::parse::names::parsed_mut(|p| {
        p.vars.push(i);
        p.space.define(v.module, v.name);
    });
}

/// Takes back the last `define`, that of the variable of the full name `f`.
pub(crate) fn undefine(f: Full) {
    crate::parse::names::parsed_mut(|p| {
        p.vars.truncate(p.vars.len() - 1);
        p.space.undefine(f.module, f.name);
    });
}

/// The position of the variable of the full name `f`, given one when it has
/// none, and recorded as defined by the parse under way.
pub(crate) fn global_slot(f: Full) -> usize {
    let i = {
        let mut g = GLOBALS.write().unwrap();
        let mut index = GLOBAL_INDEX.write().unwrap();
        match index.get(&f) {
            Some(i) => *i,
            None => {
                index.insert(f, g.len());
                g.push(f);
                g.len() - 1
            }
        }
    };
    define(i);
    i
}

/// Outside a parse, the variables the prelude defines read first, as `var_index` finds them.
fn defaults_read() {
    if PARSED.with(|p| p.borrow().is_none()) {
        prelude_names();
    }
}

/// The names of all variables `var_index` finds, in order.
pub fn var_names() -> Vec<&'static str> {
    defined_vars().into_iter().map(|v| v.name.as_str()).collect()
}

/// The variables the parse under way, else the prelude, defines, in the order defined.
pub(crate) fn defined_vars() -> Vec<Var> {
    defaults_read();
    let all = |g: &Parsed| g.vars.iter().map(|i| var(*i)).collect();
    PARSED.with(|p| p.borrow().as_ref().map(all)).unwrap_or_else(|| all(prelude_names()))
}

thread_local! {
    /// The current values of the variables, by position. Shallow binding:
    /// `bind` keeps the outer value in `SAVED` for the innermost scope, which puts it back when
    /// it ends.
    static GLOBAL_VALS: std::cell::RefCell<Vec<Value>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The variables bound in the scopes under way and their values outside, innermost last, each
    /// with the depth of its scope.
    static SAVED: std::cell::RefCell<Vec<(u32, usize, Value)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The depth of the scope of the last entry of `SAVED`, 0 for none.
    static TOP: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// By variable, the depth of the scope `SAVED` last kept its value for, 0 for none: the
    /// scope under way at that depth has kept it. A scope that ends sets those it kept to 0.
    static KEPT: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    /// How many scopes are under way.
    static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The scopes ending now end for a call in tail position (`leaving_for_tail_call`).
    static TAIL_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The number variable `i` holds; `None` where it holds none.
pub fn get(i: usize) -> Option<u64> {
    GLOBAL_VALS.with(|g| match g.borrow().get(i) {
        Some(Value::Word(n)) => Some(*n),
        _ => None,
    })
}

/// The value of variable `i`, a placeholder where it holds none.
pub fn value(i: usize) -> Value {
    GLOBAL_VALS.with(|g| g.borrow().get(i).cloned().unwrap_or(Value::Nothing))
}

/// The value of variable `i` for a read whose block assigns it again before anything may read a
/// global variable: taken out where no binding of it has to keep the value now (`keeps`), no host
/// reads it and the calls of the code are as it was made (`changed` false), else a copy.
pub fn take(i: usize, changed: bool) -> Value {
    if changed || keeps(i) || host_reads(i) {
        return value(i);
    }
    GLOBAL_VALS.with(|g| g.borrow_mut().get_mut(i).map_or(Value::Nothing, |v| std::mem::replace(v, Value::Nothing)))
}

/// Whether a binding of variable `i` now has to keep the value it hides: inside a scope that has
/// not kept one of it.
fn keeps(i: usize) -> bool {
    let d = DEPTH.with(|d| d.get());
    d > 0 && (TOP.with(|t| t.get()) < d || KEPT.with(|k| k.borrow().get(i) != Some(&d)))
}

/// By position, the variables a host may read during a run through a `Global`.
static HOST_READS: std::sync::RwLock<Vec<bool>> = std::sync::RwLock::new(Vec::new());

/// Records that a host may read variable `i` (`Global`), which `take` then copies.
pub(crate) fn read_by_host(i: usize) {
    let mut h = HOST_READS.write().unwrap_or_else(|e| e.into_inner());
    if i >= h.len() {
        h.resize(i + 1, false);
    }
    h[i] = true;
}

fn host_reads(i: usize) -> bool {
    HOST_READS.read().unwrap_or_else(|e| e.into_inner()).get(i) == Some(&true)
}

/// Binds variable `i` to `v` in the innermost scope (`in_scope`) until it ends.
pub fn bind(i: usize, v: Value) {
    let d = DEPTH.with(|d| d.get());
    let keeps = keeps(i);
    let old = GLOBAL_VALS.with(|g| {
        let mut g = g.borrow_mut();
        if i >= g.len() {
            g.resize(i + 1, Value::Nothing);
        }
        std::mem::replace(&mut g[i], v)
    });
    if keeps {
        SAVED.with(|s| s.borrow_mut().push((d, i, old)));
        TOP.with(|t| t.set(d));
        mark(i, d);
    }
}

/// Records in `KEPT` that the scope at depth `d` keeps the value of variable `i`.
fn mark(i: usize, d: u32) {
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if i >= k.len() {
            k.resize(i + 1, 0);
        }
        k[i] = d;
    });
}

/// `f` as a scope: the variables bound inside it are back after, also where a host function panics.
#[inline]
pub fn in_scope<R>(f: impl FnOnce() -> R) -> R {
    struct End(u32);
    impl Drop for End {
        #[inline]
        fn drop(&mut self) {
            DEPTH.with(|x| x.set(self.0 - 1));
            if TOP.with(|t| t.get()) >= self.0 {
                end_scope(self.0);
            }
        }
    }
    let _end = End(DEPTH.with(|d| {
        d.set(d.get() + 1);
        d.get()
    }));
    f()
}

/// Ends the scope at depth `d`, which has bindings: puts back the values they hid, or, where it
/// ends for a call in tail position, hands them to the scope around it, which keeps the oldest
/// value of each variable, so the rounds of a body keep one per variable however often they bind.
#[inline(never)]
fn end_scope(d: u32) {
    if !TAIL_CALL.with(|t| t.get()) {
        SAVED.with(|s| {
            KEPT.with(|k| {
                GLOBAL_VALS.with(|g| {
                    let (mut s, mut k, mut g) = (s.borrow_mut(), k.borrow_mut(), g.borrow_mut());
                    while let Some((_, i, old)) = s.pop_if(|e| e.0 >= d) {
                        k[i] = 0;
                        g[i] = old;
                    }
                })
            })
        });
    } else {
        SAVED.with(|s| {
            let mut s = s.borrow_mut();
            let start = s.iter().rposition(|e| e.0 < d).map_or(0, |k| k + 1);
            let outer = s[..start].iter().rposition(|e| e.0 < d - 1).map_or(0, |k| k + 1);
            let inner: Vec<(u32, usize, Value)> = s.drain(start..).collect();
            for (_, i, old) in inner {
                mark(i, d - 1);
                if !s[outer..].iter().any(|e| e.1 == i) {
                    s.push((d - 1, i, old));
                }
            }
        });
    }
    TOP.with(|t| t.set(SAVED.with(|s| s.borrow().last().map_or(0, |e| e.0))));
}

/// The scopes that end from now until `left_for_tail_call` end for a call in tail position,
/// which runs in place of the body they are in (`Tail::Loop`): their bindings stay with the
/// scope of that body's rounds.
pub(crate) fn leaving_for_tail_call() {
    TAIL_CALL.with(|t| t.set(true));
}

/// The scopes end as usual again.
pub(crate) fn left_for_tail_call() {
    TAIL_CALL.with(|t| t.set(false));
}

/// `f` with `vals` as the values of the variables and no scope under way, so that its
/// assignments outside scopes stay; `vals` holds the values it leaves.
pub(crate) fn with_values<R>(vals: &mut Vec<Value>, f: impl FnOnce() -> R) -> R {
    struct Other<'a> {
        vals: &'a mut Vec<Value>,
        saved: Vec<(u32, usize, Value)>,
        kept: Vec<u32>,
        depth: u32,
        top: u32,
    }
    impl Other<'_> {
        fn swap(&mut self) {
            GLOBAL_VALS.with(|g| std::mem::swap(&mut *g.borrow_mut(), self.vals));
            SAVED.with(|s| std::mem::swap(&mut *s.borrow_mut(), &mut self.saved));
            KEPT.with(|k| std::mem::swap(&mut *k.borrow_mut(), &mut self.kept));
            DEPTH.with(|d| self.depth = d.replace(self.depth));
            TOP.with(|t| self.top = t.replace(self.top));
        }
    }
    impl Drop for Other<'_> {
        fn drop(&mut self) {
            self.swap();
        }
    }
    let mut other = Other { vals, saved: Vec::new(), kept: Vec::new(), depth: 0, top: 0 };
    other.swap();
    let _other = other;
    f()
}
