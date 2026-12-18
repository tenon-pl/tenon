//! The tree of Tenon and how it is printed back as source.

use super::defs::Call;
use crate::sym::{Full, Name, Sym};
use crate::types::{Param, Ty};
use crate::interp::vars::var;
use std::fmt;
use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

/// A term of Tenon (`crate`): a step, which maps the value it is given
/// to another (`lowbits |> rewrite |> (repeat 3 egglog)`, `size + 1`). Every function, built-in
/// (the operators too) or defined, is applied by an `App`.
#[derive(Clone, Debug, PartialEq)]
pub enum Pipe {
    /// A literal, of the type a `(literal ...)` item seen where it is written binds.
    Lit(Lit),
    /// The value variable a built-in binds or reads (`(label t)`).
    Name(Name),
    /// A read of a variable or parameter, and where it is written.
    Var(Slot, At),
    /// A function applied to its arguments in the order of its parameters; a last parameter
    /// written follows the others (`(minimal lim g)`, `(size (main g))`;
    /// `builtins::Builtin::last_at`). The arguments it lacks, the value it is given fills; where
    /// none is, it is a function value.
    App(Fun, Args),
    /// Each in turn on what the one before gives (`a |> b`), as a scope; it gives what the last
    /// gives (`(lowbits |> size)`).
    Seq(Placed<[Pipe]>),
    /// `NAME = VALUE`, the value it is given passing on unchanged. A global binds in the enclosing
    /// scope to the value the right side gives, a value variable to the value the right side gives
    /// as a scope of its own, in the run's table, a function variable to the right side as a
    /// closure over the values of the variables it reads (`crate::interp::eval::Closure`). The cell
    /// holds the `@convert` the value bound takes, for a function variable the one its result
    /// takes. The right side holds where the whole assignment is written.
    Bind(Slot, Placed<Pipe>, Cell, Written),
    /// A tuple `(a, b, ...)`: its positions, and the cell of the `@convert`s of the results of those
    /// of function type. What a tag carries written by its fields holds them as `fields`, its
    /// positions in the order written; the one field of a tag that carries one value is that value,
    /// not a tuple.
    Tuple(Placed<[Pipe]>, Cell, Fields),
    /// `[a, b, ...]` or `{a, b, ...}`: its elements, the cell of the `@convert`s of those of
    /// function type, and what builds its value.
    Bracket(Placed<[Pipe]>, Cell, Arc<Builds>),
    /// `(a, b, ...) = t`: each local variable bound to its position of the tuple `t`, the value
    /// it is given passing on. The right side holds where the whole assignment is written.
    /// What is written is the tuple's type (`names_written`).
    Unpack(std::sync::Arc<[Slot]>, Placed<Pipe>, Written),
    /// A parameter or a function variable called with the arguments written (`docs/evaluation.md`
    /// section 8).
    Apply(Slot, Args),
}

impl Drop for Pipe {
    fn drop(&mut self) {
        if !matches!(self, Pipe::Lit(_) | Pipe::Name(_) | Pipe::Var(_, _)) {
            crate::interp::eval::drop_deep(self, || Pipe::Var(Slot::Global(0), At::default()));
        }
    }
}

/// What the `(literal ...)` item of a bracket pair builds its values with: the empty value, and
/// the function that puts an element after a value.
#[derive(Debug, PartialEq)]
pub struct Builds {
    pub open: u8,
    pub empty: crate::host::builtins::BuiltinRef,
    pub push: crate::host::builtins::BuiltinRef,
}

impl Builds {
    /// The type variable of `push`'s signature that its element is.
    pub(crate) fn element_var(&self) -> u32 {
        self.push.sig.params.iter().chain(&self.push.sig.last).next().and_then(|x| x.ty.variable()).expect("a variable element")
    }

    /// The type of the elements of a value of type `t`, where `t` is of the type `push` gives.
    pub(crate) fn element_of<'t>(&self, t: &'t Ty) -> Option<&'t Ty> {
        holding(&self.push.sig.result, t, self.element_var())
    }
}

/// The part of `t` at the place of the type variable `k` in `pattern`, where `t` has its shape there.
pub(crate) fn holding<'t>(pattern: &Ty, t: &'t Ty, k: u32) -> Option<&'t Ty> {
    let along = |ps: &[Ty], ts: &'t [Ty]| (ps.len() == ts.len()).then(|| ps.iter().zip(ts).find_map(|(p, t)| holding(p, t, k))).flatten();
    match (pattern, t) {
        (Ty::Var(j), t) => (*j == k).then_some(t),
        (Ty::Foreign(e, ps), Ty::Foreign(f, ts)) if e == f => along(ps, ts),
        (Ty::Tuple(ps), Ty::Tuple(ts)) => along(ps, ts),
        (Ty::Sum(a), Ty::Sum(b)) | (Ty::Rec(a), Ty::Rec(b)) if a.def == b.def => along(&a.args, &b.args),
        _ => None,
    }
}

/// The fields a `Pipe::Tuple` is written by, in the order written, each with its position.
pub type Fields = Option<Arc<[(Sym, usize)]>>;

/// A fact about nodes of programs, each found once for a pass that asks it of a node and of the
/// nodes around it: a call by its arguments and function, a sequence by its steps. The table holds
/// each node it has, so no other node takes the address it is found by while the table lives.
pub(crate) struct Facts<V>(crate::hash::FastMap<(usize, usize), (Pipe, V)>);

impl<V: Copy> Default for Facts<V> {
    fn default() -> Self {
        Facts(Default::default())
    }
}

impl<V: Copy> Facts<V> {
    fn key(p: &Pipe) -> Option<(usize, usize)> {
        match p {
            Pipe::App(f, args) => Some((Arc::as_ptr(&args.list) as *const Pipe as usize, f.addr())),
            Pipe::Seq(ps) => Some((Arc::as_ptr(ps.arc()) as *const Pipe as usize, 0)),
            _ => None,
        }
    }

    pub(crate) fn get(&self, p: &Pipe) -> Option<V> {
        Self::key(p).and_then(|k| self.0.get(&k)).map(|(_, v)| *v)
    }

    pub(crate) fn put(&mut self, p: &Pipe, v: V) {
        if let Some(k) = Self::key(p) {
            self.0.insert(k, (p.clone(), v));
        }
    }

}

impl Pipe {
    /// The steps of a sequence, or the term alone.
    pub(crate) fn into_steps(self) -> Vec<Pipe> {
        match &self {
            Pipe::Seq(ps) => ps.to_vec(),
            _ => vec![self],
        }
    }
}

/// Where a node is written: the part of its source text it is read from, which names it in
/// messages; none for a node the language makes. Nodes compare equal wherever they are written.
#[derive(Clone, Default)]
pub struct At(Option<crate::parse::source::Written>);

impl At {
    pub fn of(w: crate::parse::source::Written) -> At {
        At(Some(w))
    }

    pub fn get(&self) -> Option<&crate::parse::source::Written> {
        self.0.as_ref()
    }
}

impl PartialEq for At {
    fn eq(&self, _: &At) -> bool {
        true
    }
}

impl fmt::Debug for At {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("At")
    }
}

/// A part of a node held shared, and where the node is written.
pub struct Placed<T: ?Sized> {
    of: Arc<T>,
    pub at: At,
}

impl<T: ?Sized> Placed<T> {
    /// `of` written at `at`.
    pub fn new(of: Arc<T>, at: At) -> Placed<T> {
        Placed { of, at }
    }

    pub fn arc(&self) -> &Arc<T> {
        &self.of
    }

    /// `v` written where this is.
    pub fn with_value<U: ?Sized>(&self, v: impl Into<Arc<U>>) -> Placed<U> {
        Placed { of: v.into(), at: self.at.clone() }
    }
}

impl<T: ?Sized> Clone for Placed<T> {
    fn clone(&self) -> Placed<T> {
        Placed { of: self.of.clone(), at: self.at.clone() }
    }
}

impl<T: ?Sized> std::ops::Deref for Placed<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.of
    }
}

impl<T: ?Sized + PartialEq> PartialEq for Placed<T> {
    fn eq(&self, o: &Placed<T>) -> bool {
        *self.of == *o.of
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Placed<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.of.fmt(f)
    }
}

impl<T> From<T> for Placed<T> {
    fn from(v: T) -> Placed<T> {
        Placed { of: Arc::new(v), at: At::default() }
    }
}

impl<T: ?Sized> From<Arc<T>> for Placed<T> {
    fn from(of: Arc<T>) -> Placed<T> {
        Placed { of, at: At::default() }
    }
}

impl<E> From<Vec<E>> for Placed<[E]> {
    fn from(v: Vec<E>) -> Placed<[E]> {
        Placed { of: v.into(), at: At::default() }
    }
}

impl<E: Clone> From<&[E]> for Placed<[E]> {
    fn from(v: &[E]) -> Placed<[E]> {
        Placed { of: v.into(), at: At::default() }
    }
}

impl<E, const N: usize> From<[E; N]> for Placed<[E]> {
    fn from(v: [E; N]) -> Placed<[E]> {
        Placed { of: Arc::new(v), at: At::default() }
    }
}

impl<E> FromIterator<E> for Placed<[E]> {
    fn from_iter<I: IntoIterator<Item = E>>(it: I) -> Placed<[E]> {
        Placed { of: it.into_iter().collect(), at: At::default() }
    }
}

/// A literal as written (`0x1f`, `3u8`, `"abc"`), with its type.
#[derive(Clone, Debug, PartialEq)]
pub enum Lit {
    /// An integer without a suffix, of the type `(literal integer TYPE)` binds, carried as a word.
    Word(u64, Ty, crate::parse::source::Written),
    /// A float without a suffix, of the type `(literal float TYPE)` binds, carried as `float`.
    Float(f64, Ty, crate::parse::source::Written),
    /// A number with a suffix, or a string: the number of the literal the program converts
    /// when it starts (`Literal`).
    Conv(usize, Ty, crate::parse::source::Written),
}

impl Lit {
    pub fn ty(&self) -> &Ty {
        match self {
            Lit::Word(_, t, _) | Lit::Float(_, t, _) | Lit::Conv(_, t, _) => t,
        }
    }

    pub fn written(&self) -> &str {
        match self {
            Lit::Word(_, _, w) | Lit::Float(_, _, w) | Lit::Conv(_, _, w) => w.as_str(),
        }
    }

    /// The prefix operator written before the digits of a number read with it (`OfLiteral::Signed`).
    pub(crate) fn sign(&self) -> &str {
        let w = self.written();
        match w.starts_with(|c: char| c == '"' || c.is_ascii_digit()) {
            true => "",
            false => w.trim_end_matches(crate::parse::lexer::name_char),
        }
    }

    /// Whether it is a number, the number 0.
    pub(crate) fn is_zero(&self) -> bool {
        let w = &self.written()[self.sign().len()..];
        matches!(crate::parse::lexer::lex(w).as_deref(), Ok([t]) if matches!(t.tok, crate::parse::lexer::Tok::Num(n) if n.is_zero()))
    }

    pub fn written_as(&self) -> &crate::parse::source::Written {
        match self {
            Lit::Word(_, _, w) | Lit::Float(_, _, w) | Lit::Conv(_, _, w) => w,
        }
    }
}

/// A literal a program converts when it starts: the text the function `callee` reads, a
/// number's digits or a string's content, and the type it gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    pub text: Arc<str>,
    pub callee: Full,
    pub ty: Ty,
}

/// A `@junction` or `@convert` definition chosen at a site, as lowering calls it: the call of its
/// body checked on its own (`defs::RoleSig::run`), and the
/// built-in its body is one call of, its parameters its arguments in order, which then runs
/// without a call of the body.
pub struct RoleCall {
    pub def: std::sync::Arc<super::defs::Def>,
    pub call: std::sync::Arc<Call>,
    pub direct: Option<crate::host::builtins::BuiltinRef>,
}

impl PartialEq for RoleCall {
    fn eq(&self, o: &RoleCall) -> bool {
        std::ptr::eq(self, o)
    }
}

impl Drop for RoleCall {
    fn drop(&mut self) {
        crate::interp::live::freed(crate::interp::live::Kind::RoleCall);
    }
}

impl fmt::Debug for RoleCall {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.def.full())
    }
}

/// Where the check writes, for a call of a function with constraints, the dictionaries it passes,
/// for the binding of a function variable what it holds, and for a field of several types the one
/// found: shared by the copies of the node.
#[derive(Clone)]
pub struct Cell(Arc<CellData>);

pub struct CellData {
    dicts: OnceLock<crate::types::traits::SyncArc<CallDicts>>,
    /// What the functions this node is tell themselves apart by (`fun::serial`).
    serial: u64,
    found: std::sync::Mutex<Option<Found>>,
}

/// What the check finds of a node.
#[derive(Clone)]
enum Found {
    Held(Held),
    /// The type a field read or changed is of, where several types have it.
    Field(Full),
}

/// What a function variable is bound to, as the check finds it.
#[derive(Clone)]
pub(crate) struct Held {
    pub(crate) ty: Ty,
    /// The right side is evaluated once and gives the function; else it is the body of one.
    pub(crate) once: bool,
}

/// The dictionaries a call passes: how each is got.
pub struct CallDicts {
    pub srcs: Arc<[crate::types::traits::DictSrc]>,
}

impl Cell {
    pub fn new() -> Cell {
        crate::interp::live::made(crate::interp::live::Kind::Cell);
        Cell(Arc::new(CellData {
            dicts: OnceLock::new(),
            serial: crate::host::fun::serial(),
            found: Default::default(),
        }))
    }

    fn found(&self) -> std::sync::MutexGuard<'_, Option<Found>> {
        self.0.found.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn set_held(&self, h: Held) {
        *self.found() = Some(Found::Held(h));
    }

    pub(crate) fn held(&self) -> Option<Held> {
        match &*self.found() {
            Some(Found::Held(h)) => Some(h.clone()),
            _ => None,
        }
    }

    pub(crate) fn set_field(&self, t: Full) {
        *self.found() = Some(Found::Field(t));
    }

    /// The type the check found for the field this node reads or changes, where several types have it.
    pub(crate) fn field(&self) -> Option<Full> {
        match &*self.found() {
            Some(Found::Field(t)) => Some(*t),
            _ => None,
        }
    }

    /// The number no other node made in the process has (`fun::serial`).
    #[inline]
    pub(crate) fn serial(&self) -> u64 {
        self.0.serial
    }

    /// The dictionaries a call passes, one for each constraint of the function it calls.
    #[inline]
    pub fn dicts(&self) -> Option<&CallDicts> {
        self.0.dicts.get().map(|d| &**d)
    }

    /// Writes the dictionaries the check gives the call, once.
    pub fn set_dicts(&self, srcs: Arc<[crate::types::traits::DictSrc]>) {
        if self.dicts().is_none() {
            crate::interp::live::made(crate::interp::live::Kind::CallDicts);
            _ = self.0.dicts.set(crate::types::traits::SyncArc::new(CallDicts { srcs }));
        }
    }
}

impl Drop for CellData {
    fn drop(&mut self) {
        crate::interp::live::freed(crate::interp::live::Kind::Cell);
    }
}

impl Drop for CallDicts {
    fn drop(&mut self) {
        crate::interp::live::freed(crate::interp::live::Kind::CallDicts);
    }
}

impl Default for Cell {
    fn default() -> Cell {
        Cell::new()
    }
}

impl PartialEq for Cell {
    fn eq(&self, _: &Cell) -> bool {
        true
    }
}

impl fmt::Debug for Cell {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Cell")
    }
}

/// Where the check writes the type of a node: shared by the copies of the node.
#[derive(Clone)]
pub struct TyCell(Arc<TyData>);

struct TyData(std::sync::RwLock<Option<Ty>>);

impl TyCell {
    pub fn get(&self) -> Option<Ty> {
        self.0.0.read().ok().and_then(|t| t.clone())
    }

    pub fn set(&self, t: Ty) {
        if let Ok(mut s) = self.0.0.write() {
            *s = Some(t);
        }
    }
}

impl Default for TyCell {
    fn default() -> TyCell {
        crate::interp::live::made(crate::interp::live::Kind::TyCell);
        TyCell(Arc::new(TyData(std::sync::RwLock::new(None))))
    }
}

impl Drop for TyData {
    fn drop(&mut self) {
        crate::interp::live::freed(crate::interp::live::Kind::TyCell);
    }
}

impl PartialEq for TyCell {
    fn eq(&self, _: &TyCell) -> bool {
        true
    }
}

impl fmt::Debug for TyCell {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}", self.get())
    }
}

/// The arguments of an application, the cell of how it is fed and where the application is
/// written.
#[derive(Clone)]
pub struct Args {
    list: std::sync::Arc<[Pipe]>,
    pub cell: Cell,
    pub at: At,
}

impl Args {
    /// `list` with the cell `cell`, as a copy of an application keeps it.
    pub fn with_cell(list: Vec<Pipe>, cell: Cell) -> Args {
        Args { list: list.into(), cell, at: At::default() }
    }

    /// The same written at `at`.
    pub fn placed(self, at: At) -> Args {
        Args { at, ..self }
    }

    /// `list` with this cell and place.
    pub fn with_list(&self, list: Vec<Pipe>) -> Args {
        Args { list: list.into(), cell: self.cell.clone(), at: self.at.clone() }
    }
}

impl std::ops::Deref for Args {
    type Target = [Pipe];

    #[inline]
    fn deref(&self) -> &[Pipe] {
        &self.list
    }
}

impl From<Vec<Pipe>> for Args {
    fn from(v: Vec<Pipe>) -> Args {
        Args::with_cell(v, Cell::new())
    }
}

impl From<&[Pipe]> for Args {
    fn from(v: &[Pipe]) -> Args {
        Args::with_cell(v.to_vec(), Cell::new())
    }
}

impl FromIterator<Pipe> for Args {
    fn from_iter<I: IntoIterator<Item = Pipe>>(it: I) -> Args {
        it.into_iter().collect::<Vec<_>>().into()
    }
}

impl PartialEq for Args {
    fn eq(&self, o: &Args) -> bool {
        self.list == o.list
    }
}

impl fmt::Debug for Args {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.list.fmt(f)
    }
}

/// A variable or parameter, resolved when parsed.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    /// A global variable, by its position in `VARS`, looked up along the calls.
    Global(usize),
    /// A local variable of the run, looked up in the text. A value variable read gives its
    /// value whatever the step is given; a function variable is applied to that value.
    Local(Name, Holds),
    /// A parameter of the function whose body this is, by its position, and its name. The cell holds
    /// how a step of it is fed the value it is given.
    Param(usize, Name, Cell),
    /// A position of a destructuring binding written `_`, which binds nothing.
    Blank,
    /// The positions of a tuple, and the types written for them (`names_written`).
    Names(Arc<[Slot]>, Written),
    /// What the tag of this constructor carries, in a pattern of a `case`, and the type written for it.
    Carried(crate::host::builtins::BuiltinRef, Arc<Slot>, Written),
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Slot::Names(..) | Slot::Carried(..) = self {
            crate::interp::eval::drop_deep(self, || Slot::Blank);
        }
    }
}

impl Slot {
    /// `f` on each variable it binds and each `_` in it, in the order written.
    pub(crate) fn leaves<'s>(&'s self, f: &mut dyn FnMut(&'s Slot)) {
        crate::interp::eval::deep(|| match self {
            Slot::Names(xs, _) => xs.iter().for_each(|x| x.leaves(f)),
            Slot::Carried(_, x, _) => x.leaves(f),
            x => f(x),
        })
    }

    /// Whether `f` holds for a variable it binds.
    pub(crate) fn any(&self, f: &mut dyn FnMut(Name) -> bool) -> bool {
        let mut any = false;
        self.leaves(&mut |x| any |= matches!(x, Slot::Local(n, _) if f(*n)));
        any
    }
}

/// The type written for the value a binding gives, its `_` as type variables; a function
/// variable's is in its `Holds::Fn`.
pub type Written = Option<std::sync::Arc<crate::types::Ty>>;

/// What a local variable holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Holds {
    /// The value its binding gives, of the type the check gives that binding.
    Value,
    /// A function value of the type; the cell of a read holds how it is fed the value it is given.
    Fn(crate::types::Ty, Cell),
}

impl Holds {
    /// The value it holds, for messages.
    pub fn what(&self) -> String {
        match self {
            Holds::Value => "a value".into(),
            Holds::Fn(t, _) => format!("a function {t}"),
        }
    }
}

/// The function an `App` applies: a built-in or a `def`, or one of several of one name that the
/// check chooses.
#[derive(Clone, Debug, PartialEq)]
pub enum Fun {
    Builtin(crate::host::builtins::BuiltinRef),
    Def(std::sync::Arc<Call>),
    Open(std::sync::Arc<OpenName>),
}

impl Fun {
    /// The address of the built-in or the call, which tells two functions apart.
    fn addr(&self) -> usize {
        match self {
            Fun::Builtin(b) => &**b as *const crate::host::builtins::Builtin as usize,
            Fun::Def(c) => Arc::as_ptr(c) as usize,
            Fun::Open(o) => o.callee().addr(),
        }
    }

    /// The function called: for a name the check chooses, the one chosen.
    pub fn callee(&self) -> &Fun {
        match self {
            Fun::Open(o) => o.callee(),
            f => f,
        }
    }
}

/// A name written without a module where several opened modules have functions of that name, each
/// with the types of all its parameters written: the check chooses one by the types
/// (`docs/evaluation.md` section 3.7). Shared by the copies of the node.
pub struct OpenName {
    /// As written.
    pub name: Sym,
    /// The functions it may be, those that take as many arguments as are written.
    pub all: Vec<Fun>,
    chosen: std::sync::atomic::AtomicUsize,
}

impl OpenName {
    pub fn new(name: Sym, all: Vec<Fun>) -> OpenName {
        OpenName { name, all, chosen: std::sync::atomic::AtomicUsize::new(usize::MAX) }
    }

    /// The one the check chose, by its place in `all`.
    pub fn chosen(&self) -> Option<usize> {
        Some(self.chosen.load(std::sync::atomic::Ordering::Relaxed)).filter(|k| *k < self.all.len())
    }

    pub(crate) fn choose(&self, k: usize) {
        self.chosen.store(k, std::sync::atomic::Ordering::Relaxed);
    }

    /// The function chosen; the first while none is.
    pub fn callee(&self) -> &Fun {
        &self.all[self.chosen().unwrap_or(0)]
    }

    /// Whether none of them gives a value.
    pub fn gives_nothing(&self) -> bool {
        self.all.iter().all(|f| f.sig().gives_nothing())
    }
}

impl PartialEq for OpenName {
    fn eq(&self, o: &OpenName) -> bool {
        std::ptr::eq(self, o)
    }
}

impl fmt::Debug for OpenName {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} of {:?}", self.name, self.all)
    }
}

impl Fun {
    /// Its signature; of a name the check chooses, that of the one chosen or else of the first.
    pub fn sig(&self) -> &crate::types::Sig {
        match self.callee() {
            Fun::Builtin(b) => &b.sig,
            Fun::Def(c) => &c.def.sig,
            Fun::Open(_) => unreachable!("a function chosen"),
        }
    }
}

/// The function `f`, one a name may stand for, as messages list it: `list.min (l:[a]) a?`.
pub(crate) fn candidate(f: &Fun) -> String {
    let s = f.sig();
    let head = s.written("#");
    let rest = head.strip_prefix("(#").unwrap_or(&head);
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    format!("{} ({rest}", s.full_name())
}

/// `all` joined: `a`, `a and b`, `a, b and c`; `and` as `last`.
pub(crate) fn listed(all: Vec<String>, last: &str) -> String {
    match all.split_last() {
        None => String::new(),
        Some((one, [])) => one.clone(),
        Some((l, rest)) => format!("{}{last}{l}", rest.join(", ")),
    }
}

/// The error that the name `n` fits none of the functions it may be, one reason for each, four at most.
pub(crate) fn fits_none(n: Sym, why: Vec<String>) -> String {
    const MOST: usize = 4;
    let others = why.len().saturating_sub(MOST);
    let mut said: Vec<String> = why.into_iter().take(MOST).collect();
    match others {
        0 => {}
        1 => said.push("1 other".into()),
        k => said.push(format!("{k} others")),
    }
    format!("{n} fits none of its functions here: {}", said.join("; "))
}

/// `p` as the call of the function a name the check chose stands for; none for any other node.
pub(crate) fn chosen(p: &Pipe) -> Option<Pipe> {
    match p {
        Pipe::App(Fun::Open(o), args) => Some(Pipe::App(o.callee().clone(), args.clone())),
        _ => None,
    }
}

impl Pipe {
    /// Whether this runs no step of its own (`(index i r)`, `(main r)` of an `@inline` body
    /// that calls one): a call of a `@pure` built-in that takes no function.
    pub fn picks(&self) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.picks());
        }
        match self {
            Pipe::App(Fun::Builtin(b), _) => b.sig.pure && !b.sig.params.iter().chain(&b.sig.last).any(|p| p.ty.is_step()),
            Pipe::Seq(ps) => ps.last().is_some_and(Pipe::picks),
            Pipe::App(Fun::Def(c), _) => c.def.picks(),
            Pipe::App(Fun::Open(o), _) => o.chosen().is_some() && chosen(self).is_some_and(|p| p.picks()),
            _ => false,
        }
    }

    /// The global variable at `i`, read.
    pub fn global(i: usize) -> Pipe {
        Pipe::Var(Slot::Global(i), At::default())
    }

    /// `x = e` for the global variable at `i`.
    pub fn assign(i: usize, ty: Option<Ty>, e: Pipe) -> Pipe {
        Pipe::Bind(Slot::Global(i), e.into(), Default::default(), ty.map(Arc::new))
    }

    /// Where the node is written; none for a name alone and for a node the language makes.
    pub fn at(&self) -> Option<&crate::parse::source::Written> {
        match self {
            Pipe::App(_, args) => args.at.get(),
            Pipe::Seq(ps) => ps.at.get(),
            Pipe::Apply(_, args) => args.at.get(),
            Pipe::Bind(_, q, ..) | Pipe::Unpack(_, q, _) => q.at.get(),
            Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => ps.at.get(),
            Pipe::Lit(l) => Some(l.written_as()),
            Pipe::Var(_, at) => at.get(),
            Pipe::Name(_) => None,
        }
    }

    /// Where the node is written, for a node made from it.
    pub fn place(&self) -> At {
        At(self.at().cloned())
    }

    /// The same node written at `at`.
    pub fn placed(mut self, at: At) -> Pipe {
        match &mut self {
            Pipe::App(_, args) => args.at = at,
            Pipe::Seq(ps) => ps.at = at,
            Pipe::Apply(_, args) => args.at = at,
            Pipe::Bind(_, q, ..) | Pipe::Unpack(_, q, _) => q.at = at,
            Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => ps.at = at,
            Pipe::Var(_, place) => *place = at,
            Pipe::Lit(_) | Pipe::Name(_) => {}
        }
        self
    }
}

impl fmt::Display for Pipe {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", show(self))
    }
}

/// The module and name of the operator `p` is a call of, how it is written, and its operands.
pub(crate) fn op_of(p: &Pipe) -> Option<(Sym, Sym, crate::types::Operator, &[Pipe])> {
    match p {
        Pipe::App(Fun::Builtin(b), args) => b.sig.op.map(|k| (b.module, b.name, k, &args[..])),
        Pipe::App(Fun::Def(c), args) => c.def.sig.op.map(|k| (c.def.module, c.def.name, k, &args[..])),
        _ => None,
    }
}

/// Whether `p` is a call written infix or prefix (`op_of`).
pub(crate) fn is_op(p: &Pipe) -> bool {
    match p {
        Pipe::App(Fun::Builtin(b), _) => b.sig.is_op(),
        Pipe::App(Fun::Def(c), _) => c.def.sig.is_op(),
        _ => false,
    }
}

/// Whether `p` is written as a value: a literal or a call written infix or prefix.
pub(crate) fn written_value(p: &Pipe) -> bool {
    matches!(p, Pipe::Lit(_)) || is_op(p)
}

/// The name of the value variable or the global variable `p` reads, as written.
pub(crate) fn value_name(p: &Pipe) -> Option<String> {
    match p {
        Pipe::Var(Slot::Local(n, Holds::Value) | Slot::Param(_, n, _), _) => Some(n.written().to_string()),
        Pipe::Var(Slot::Global(i), _) => Some(var(*i).shown()),
        _ => None,
    }
}

/// The name of the value a step is given, which the arms of `case` bind: no name of the
/// language.
pub(crate) const GIVEN: &str = "#given";

/// `GIVEN`.
pub(crate) fn given() -> Sym {
    static G: std::sync::LazyLock<Sym> = std::sync::LazyLock::new(|| Sym::of_static(GIVEN));
    *G
}

/// The tuple the step is given, read: a name, which a step reads as the value it is given.
pub(crate) fn given_value() -> Pipe {
    Pipe::Name(given().into())
}

/// Whether `p` reads the tuple the step is given (`given_value`).
pub(crate) fn is_given(p: &Pipe) -> bool {
    matches!(p, Pipe::Name(n) if *n == given())
}

/// The function without a result the step `p` calls where `p` gives no value of its own (a
/// call of it, or steps that are all such), for errors; `None` where it gives one.
pub(crate) fn no_value_of(p: &Pipe) -> Option<String> {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| no_value_of(p));
    }
    match p {
        Pipe::App(Fun::Builtin(b), _) if b.sig.gives_nothing() => Some(b.shown()),
        Pipe::App(Fun::Def(c), _) if c.def.sig.gives_nothing() => Some(c.def.shown()),
        Pipe::App(Fun::Open(_), _) => no_value_of(&chosen(p)?),
        Pipe::Seq(ps) if !super::judge::gives(p, true) => ps.iter().rev().find_map(no_value_of),
        _ => None,
    }
}

/// The right side of an assignment.
pub fn show_assigned(e: &Pipe) -> String {
    show_expr(e, 0)
}

/// Above every level an operator is declared at: what a name, a literal or a call in
/// parentheses binds at.
pub(crate) const ATOM: u8 = 10;

/// Steps with a warning of their own, which the warning of a step they are in writes `(...)`.
/// Each is found by the list its sequence or call holds, or else by its address, which the
/// caller keeps from being taken by another node while this lives.
#[derive(Default)]
pub(crate) struct Elide(rustc_hash::FxHashSet<(usize, usize)>);

impl Elide {
    pub(crate) fn key(p: &Pipe) -> (usize, usize) {
        match p {
            Pipe::App(f, args) => (Arc::as_ptr(&args.list) as *const Pipe as usize, f.addr()),
            Pipe::Seq(ps) => (Arc::as_ptr(ps.arc()) as *const Pipe as usize, 0),
            p => (p as *const Pipe as usize, usize::MAX),
        }
    }

    pub(crate) fn insert(&mut self, key: (usize, usize)) {
        self.0.insert(key);
    }

    /// `p` as `show` writes it, the steps of `self` in it but `p` itself written `(...)`.
    pub(crate) fn show(&self, p: &Pipe, key: (usize, usize)) -> String {
        let mut o = Out { s: String::new(), elide: Some((self, key)) };
        w_show(&mut o, p);
        o.s
    }
}

/// Where `show` and the functions beside it write, and the steps it writes `(...)`.
struct Out<'e> {
    s: String,
    elide: Option<(&'e Elide, (usize, usize))>,
}

impl Out<'_> {
    /// Writes `(...)` where `p` is one of the steps it writes so: true where it did.
    fn elided(&mut self, p: &Pipe) -> bool {
        let Some((e, root)) = self.elide else { return false };
        let k = Elide::key(p);
        if k == root || !e.0.contains(&k) {
            return false;
        }
        self.s.push_str("(...)");
        true
    }
}

fn text(f: impl FnOnce(&mut Out)) -> String {
    let mut o = Out { s: String::new(), elide: None };
    f(&mut o);
    o.s
}

/// Ends the call written from `at` on with ` `, so that `g` and `)` follow: its last `)`
/// dropped where it is written in parentheses, else a `(` put before it.
fn open_call(o: &mut Out, at: usize) {
    let t = &o.s[at..];
    if t.len() >= 2 && t.starts_with('(') && t.ends_with(')') {
        o.s.pop();
    } else {
        o.s.insert(at, '(');
    }
    o.s.push(' ');
}

/// `e` where an operand of level `need` stands: in parentheses where it is a call of an operator
/// of a lower level, as the declarations seen here give them (`Space::fixity`).
pub(crate) fn show_expr(e: &Pipe, need: u8) -> String {
    text(|o| w_expr(o, e, need))
}

fn w_expr(o: &mut Out, e: &Pipe, need: u8) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| w_expr(o, e, need));
    }
    if o.elided(e) {
        return;
    }
    use crate::parse::names::Assoc;
    let op = match e {
        Pipe::Lit(l) if l.sign().is_empty() => None,
        Pipe::Lit(l) => {
            let f = crate::parse::names::with(|s| s.fixity_here(Sym::of(l.sign()), true)).ok().flatten();
            Some((String::new(), Assoc::Prefix, f.map_or(0, |f| f.level), &[][..]))
        }
        _ => op_of(e).map(|(m, n, k, args)| {
            let prefix = k == crate::types::Operator::Prefix;
            let fixity = crate::parse::names::with(|s| s.fixity(m, &n, prefix));
            let (assoc, p) = fixity.map_or((Assoc::None, 0), |f| (f.assoc, f.level));
            (crate::parse::names::shown(m, n), assoc, p, args)
        }),
    };
    let wrap = op.as_ref().map_or(ATOM, |f| f.2) < need;
    if wrap {
        o.s.push('(');
    }
    match (e, op) {
        (Pipe::Lit(l), _) => o.s.push_str(l.written()),
        (_, Some((name, assoc, p, args))) => match (args, assoc) {
            ([x], _) => {
                o.s.push_str(&name);
                w_expr(o, x, ATOM);
            }
            ([x, y], Assoc::Left | Assoc::Right) => {
                let left = matches!(assoc, Assoc::Left);
                w_expr(o, x, if left { p } else { p + 1 });
                let _ = write!(o.s, " {name} ");
                w_expr(o, y, if left { p + 1 } else { p });
            }
            (xs, _) => {
                for (i, c) in xs.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(o.s, " {name} ");
                    }
                    w_expr(o, c, p + 1);
                }
            }
        },
        (Pipe::App(Fun::Builtin(b), args), _) if let Some(c) = crate::types::sums::cases(b) => w_cases(o, c, args),
        (Pipe::App(Fun::Builtin(b), args), _) if let Some(c) = crate::types::sums::changes(b) => w_change(o, c, args),
        (Pipe::App(Fun::Builtin(b), args), _) if carries_change(b, args) => w_carried(o, b, &args[0]),
        (Pipe::App(Fun::Builtin(b), args), _) if args.is_empty() => o.s.push_str(&named(b, args)),
        (Pipe::App(Fun::Builtin(b), args), _) => w_form(o, &named(b, args), args, |o, _, a| match a {
            Pipe::Name(n) => {
                let _ = write!(o.s, "{n}");
            }
            a => w_expr(o, a, 0),
        }),
        (Pipe::Var(Slot::Global(i), _), _) => o.s.push_str(&var(*i).shown()),
        (Pipe::Var(Slot::Param(_, n, _), _), _) => {
            let _ = write!(o.s, "{n}");
        }
        (Pipe::Seq(ps), _) => match &ps[..] {
            [g, f] if let Some(r) = value_name(g)
                && !is_change(f)
                && (matches!(f, Pipe::App(Fun::Builtin(b), _) if b.sig.last.as_ref().is_some_and(|i| i.ty.is_value())) || matches!(f, Pipe::Var(Slot::Param(..) | Slot::Local(_, Holds::Fn(..)), _))) =>
            {
                let at = o.s.len();
                w_expr(o, f, ATOM);
                open_call(o, at);
                o.s.push_str(&r);
                o.s.push(')');
            }
            ps => {
                o.s.push('(');
                w_piped(o, ps);
                o.s.push(')');
            }
        },
        (p, _) => w_show(o, p),
    }
    if wrap {
        o.s.push(')');
    }
}

fn w_piped(o: &mut Out, ps: &[Pipe]) {
    let Some((last, steps)) = ps.split_last() else { unreachable!("a sequence of steps") };
    match steps {
        [p] => w_show(o, p),
        ps => w_steps(o, ps),
    }
    o.s.push_str(" |> ");
    w_expr(o, last, 0);
}

/// The steps `ps` as `show` writes a sequence of them.
fn w_steps(o: &mut Out, ps: &[Pipe]) {
    if ps.len() <= 1 {
        o.s.push('(');
    }
    for (i, q) in ps.iter().enumerate() {
        if i > 0 {
            o.s.push_str(" |> ");
        }
        w_stage(o, q);
    }
    if ps.len() <= 1 {
        o.s.push(')');
    }
}

/// `e` as an argument of a form.
fn w_arg(o: &mut Out, e: &Pipe) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| w_arg(o, e));
    }
    if o.elided(e) {
        return;
    }
    if let Pipe::Lit(l) = e {
        return o.s.push_str(l.written());
    }
    match op_of(e) {
        Some((m, n, crate::types::Operator::Prefix, [x])) => {
            o.s.push_str(&crate::parse::names::shown(m, n));
            w_arg(o, x);
        }
        _ => w_expr(o, e, ATOM),
    }
}

pub(crate) fn stage(p: &Pipe) -> String {
    text(|o| w_stage(o, p))
}

fn w_stage(o: &mut Out, p: &Pipe) {
    if o.elided(p) {
        return;
    }
    match p {
        Pipe::Seq(ps) if ps.len() > 1 => {
            o.s.push('(');
            w_show(o, p);
            o.s.push(')');
        }
        _ => w_show(o, p),
    }
}

/// The steps `ps` as a stage, as `stage` writes a sequence of them or the one step.
fn w_stage_steps(o: &mut Out, ps: &[Pipe]) {
    match ps {
        [p] => w_stage(o, p),
        ps if ps.len() > 1 => {
            o.s.push('(');
            w_steps(o, ps);
            o.s.push(')');
        }
        ps => w_steps(o, ps),
    }
}

/// A pipeline argument of a call: a stage, an assignment in parentheses, a value written out as
/// an argument.
fn w_arg_stage(o: &mut Out, p: &Pipe) {
    match p {
        Pipe::Bind(..) => {
            if o.elided(p) {
                return;
            }
            o.s.push('(');
            w_show(o, p);
            o.s.push(')');
        }
        p if written_value(p) => w_arg(o, p),
        _ => w_stage(o, p),
    }
}

/// `(head a b ...)`, each of `args` written by `f` with its position.
fn w_form<T>(o: &mut Out, head: &str, args: &[T], mut f: impl FnMut(&mut Out, usize, &T)) {
    o.s.push('(');
    o.s.push_str(head);
    o.s.push(' ');
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            o.s.push(' ');
        }
        f(o, i, a);
    }
    o.s.push(')');
}

/// A `case` with its branches `args`.
fn w_cases(o: &mut Out, c: &crate::types::sums::Cases, args: &[Pipe]) {
    o.s.push_str("(case");
    for (b, a) in c.branches.iter().zip(args) {
        o.s.push(' ');
        o.s.push_str(&b.pat);
        o.s.push(' ');
        match (b.binds, a) {
            (true, Pipe::Seq(ps)) => w_stage_steps(o, &ps[1..]),
            _ => w_stage(o, a),
        }
    }
    if let Some(x) = args.get(c.branches.len()) {
        o.s.push(' ');
        w_stage(o, x);
    }
    o.s.push(')');
}

/// Whether `p` is a change of fields, whose last parameter is never written.
pub(crate) fn is_change(p: &Pipe) -> bool {
    matches!(p, Pipe::App(Fun::Builtin(b), _) if crate::types::sums::changes(b).is_some())
}

/// Whether `b` with `args` is a tag with field names that carries a change of fields, which right
/// after the tag would be the fields of the value made.
fn carries_change(b: &crate::Builtin, args: &[Pipe]) -> bool {
    matches!(args, [a] if is_change(a)) && crate::types::sums::has_names(b)
}

/// The tag `b` with the change `a` it carries.
fn w_carried(o: &mut Out, b: &crate::Builtin, a: &Pipe) {
    let _ = write!(o.s, "({} (", b.shown());
    w_show(o, a);
    o.s.push_str("))");
}

/// How the built-in `b` called with `args` is written: a field read of the type the check found.
fn named(b: &crate::Builtin, args: &Args) -> String {
    match crate::types::sums::open_field(b) {
        Some(f) if f.reads() => f.read_written(args.cell.field()),
        _ => b.shown(),
    }
}

/// The change `c` of fields to `args`.
fn w_change(o: &mut Out, c: &crate::types::sums::Changes, args: &Args) {
    o.s.push('(');
    for (k, (f, a)) in c.written(args.cell.field()).iter().zip(args.iter()).enumerate() {
        if k > 0 {
            o.s.push_str(", ");
        }
        let _ = write!(o.s, "{f} = ");
        w_position(o, a);
    }
    o.s.push(')');
}

/// A position of a tuple.
fn w_position(o: &mut Out, q: &Pipe) {
    match written_value(q) {
        true => w_expr(o, q, 0),
        false => w_bound(o, q),
    }
}

/// An argument of a step that is not a pipeline.
fn w_fixed(o: &mut Out, a: &Pipe) {
    match a {
        Pipe::Name(n) => {
            let _ = write!(o.s, "{n}");
        }
        a => w_arg(o, a),
    }
}

/// The argument `a` of a call for the parameter `p`.
fn w_call_arg(o: &mut Out, a: &Pipe, p: &Param) {
    match (&p.ty, a) {
        (_, Pipe::Name(n)) => {
            let _ = write!(o.s, "{n}");
        }
        (t, a) if !t.is_step() && let Some(n) = value_name(a) => o.s.push_str(&n),
        (t, a) if t.is_step() => w_arg_stage(o, a),
        (_, a) => w_arg(o, a),
    }
}

/// `p` in Tenon, on one line.
pub fn show(p: &Pipe) -> String {
    text(|o| w_show(o, p))
}

fn w_show(o: &mut Out, p: &Pipe) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| w_show(o, p));
    }
    if o.elided(p) {
        return;
    }
    match p {
        p if is_op(p) => w_expr(o, p, 0),
        Pipe::App(Fun::Open(f), args) => match f.chosen() {
            Some(_) => w_show(o, &chosen(p).expect("a name chosen")),
            None if args.is_empty() => o.s.push_str(&f.name),
            None => w_form(o, &f.name, args, |o, _, a| w_expr(o, a, ATOM)),
        },
        Pipe::App(Fun::Builtin(b), args) if let Some(c) = crate::types::sums::cases(b) => w_cases(o, c, args),
        Pipe::App(Fun::Builtin(b), args) if let Some(c) = crate::types::sums::changes(b) => w_change(o, c, args),
        Pipe::App(Fun::Builtin(b), args) if carries_change(b, args) => w_carried(o, b, &args[0]),
        Pipe::App(Fun::Builtin(b), args) if b.sig.params.is_empty() && !args.is_empty() => w_form(o, &named(b, args), args, |o, _, a| w_expr(o, a, ATOM)),
        Pipe::App(Fun::Builtin(b), args) if args.is_empty() => o.s.push_str(&named(b, args)),
        Pipe::App(Fun::Builtin(b), args) => w_form(o, &b.shown(), args, |o, i, a| match b.sig.param(i).is_some_and(|p| p.ty.is_step()) {
            true => w_arg_stage(o, a),
            false => w_fixed(o, a),
        }),
        Pipe::Seq(ps) => w_steps(o, ps),
        Pipe::Apply(x, args) => {
            o.s.push('(');
            w_show(o, &Pipe::Var(x.clone(), At::default()));
            for q in args.iter() {
                o.s.push(' ');
                w_value_arg(o, q);
            }
            o.s.push(')');
        }
        Pipe::Tuple(ps, _, fields) => {
            o.s.push('(');
            for (i, q) in ps.iter().enumerate() {
                if i > 0 {
                    o.s.push_str(", ");
                }
                if let Some(fs) = fields {
                    let _ = write!(o.s, ".{} = ", fs[i].0);
                }
                w_position(o, q);
            }
            o.s.push(')');
        }
        Pipe::Bracket(ps, _, b) => {
            o.s.push(char::from(b.open));
            for (i, q) in ps.iter().enumerate() {
                if i > 0 {
                    o.s.push_str(", ");
                }
                w_position(o, q);
            }
            o.s.push(char::from(crate::parse::lexer::closing(b.open)));
        }
        Pipe::Unpack(slots, q, t) => {
            o.s.push_str(&shown_names(slots, t));
            o.s.push_str(" = ");
            w_tuple_taken(o, q);
        }
        Pipe::App(Fun::Def(c), args) => {
            let params = &c.def.params;
            let n = args.len().min(params.len());
            let last = args.get(c.def.params.len());
            if n == 0 && last.is_none() {
                return o.s.push_str(&c.def.shown());
            }
            o.s.push('(');
            o.s.push_str(&c.def.shown());
            o.s.push(' ');
            for (i, (a, p)) in args.iter().zip(params.iter()).enumerate() {
                if i > 0 {
                    o.s.push(' ');
                }
                w_call_arg(o, a, p);
            }
            if let Some(a) = last {
                if n > 0 {
                    o.s.push(' ');
                }
                w_arg_stage(o, a);
            }
            o.s.push(')');
        }
        Pipe::Var(Slot::Param(_, n, _), _) | Pipe::Name(n) => o.s.push_str(&n.written()),
        Pipe::Var(Slot::Local(n, _), _) => o.s.push_str(&n.written()),
        Pipe::Bind(Slot::Local(n, Holds::Value), q, _, t) => {
            o.s.push_str(&typed_name(&n.written(), t.as_deref()));
            o.s.push_str(" = ");
            w_bound(o, q);
        }
        Pipe::Bind(Slot::Local(n, Holds::Fn(t, _)), q, ..) => {
            let _ = write!(o.s, "{}:{t} = ", n.written());
            match t.is_step() {
                true => w_stage(o, q),
                false => w_expr(o, q, 0),
            }
        }
        Pipe::Bind(Slot::Global(i), v, _, t) => {
            o.s.push_str(&typed_name(&var(*i).shown(), t.as_deref()));
            o.s.push_str(" = ");
            w_expr(o, v, 0);
        }
        Pipe::Bind(Slot::Param(..), ..) => unreachable!("a parameter is not assigned"),
        Pipe::Bind(Slot::Blank | Slot::Names(..) | Slot::Carried(..), ..) => unreachable!("the pattern of a branch, which is not written as a step"),
        e => w_expr(o, e, 0),
    }
}

/// The argument `q` of a function value.
fn w_value_arg(o: &mut Out, q: &Pipe) {
    match q {
        q if written_value(q) => w_arg(o, q),
        Pipe::Var(Slot::Local(n, _), _) => o.s.push_str(&n.written()),
        q => w_stage(o, q),
    }
}

/// `n`, with the type `t` written for it.
pub(crate) fn typed_name(n: &str, t: Option<&Ty>) -> String {
    t.map_or_else(|| n.to_string(), |t| format!("{n}:{t}"))
}

/// The names of `(a, b, ...) = ...`, each with the type written for it.
pub(crate) fn shown_names(slots: &[Slot], written: &Written) -> String {
    let names: Vec<String> = slots.iter().enumerate().map(|(i, x)| shown_slot(x, written_at(written, i))).collect();
    format!("({})", names.join(", "))
}

/// The place `x` of a binding, with the type `t` written for it.
pub(crate) fn shown_slot(x: &Slot, t: Option<&Ty>) -> String {
    crate::interp::eval::deep(|| match x {
        Slot::Local(n, Holds::Fn(t, _)) => typed_name(&n.written(), Some(t)),
        Slot::Local(n, Holds::Value) => typed_name(&n.written(), t),
        Slot::Blank => "_".into(),
        Slot::Names(xs, w) => shown_names(xs, w),
        Slot::Carried(b, x, w) => format!("({} {})", b.shown(), shown_slot(x, w.as_deref())),
        Slot::Global(_) | Slot::Param(..) => unreachable!("a tuple binds local variables"),
    })
}

/// The type `written` for the name at position `i` of `(a, b, ...) = ...`, where there is one.
pub(crate) fn written_at(written: &Written, i: usize) -> Option<&Ty> {
    written.as_ref()?.positions()?.get(i).filter(|t| t.is_hole() || !matches!(t, Ty::Var(_)))
}

/// The type `(a, b, ...) = ...` is given by `types`, those written for its names; a variable for
/// each of the others.
pub(crate) fn names_written(types: Vec<Option<Ty>>) -> Written {
    let typed = types.iter().any(Option::is_some);
    typed.then(|| Arc::new(Ty::Tuple(types.into_iter().enumerate().map(|(i, t)| t.unwrap_or(Ty::Var(i as u32))).collect())))
}

/// `q` written where a value is taken: a call with its last parameter written as written
/// (`(f x g)`), else as a stage.
fn w_taken(o: &mut Out, q: &Pipe) {
    match q {
        Pipe::Seq(ps) if matches!(&ps[..], [g, f @ Pipe::App(..)] if value_name(g).is_some() && !is_change(f)) => {
            let g = value_name(&ps[0]).expect("a value's name");
            let at = o.s.len();
            w_show(o, &ps[1]);
            open_call(o, at);
            o.s.push_str(&g);
            o.s.push(')');
        }
        q => w_show(o, q),
    }
}

/// `q` written where a tuple is taken: as `show_taken`, a sequence in parentheses.
pub(crate) fn show_tuple_taken(q: &Pipe) -> String {
    text(|o| w_tuple_taken(o, q))
}

fn w_tuple_taken(o: &mut Out, q: &Pipe) {
    match q {
        Pipe::Seq(ps) if ps.len() == 2 && value_name(&ps[0]).is_some() => w_taken(o, q),
        q => w_stage(o, q),
    }
}

/// The right side `q` of a `Bind`, or a position of a tuple, as a stage: an assignment in parentheses.
fn w_bound(o: &mut Out, q: &Pipe) {
    if o.elided(q) {
        return;
    }
    match q {
        Pipe::Seq(ps) if ps.len() > 1 => {
            o.s.push('(');
            w_show(o, q);
            o.s.push(')');
        }
        Pipe::Bind(..) => {
            o.s.push('(');
            w_show(o, q);
            o.s.push(')');
        }
        _ => w_show(o, q),
    }
}

fn show_fixed(a: &Pipe) -> String {
    text(|o| w_fixed(o, a))
}

fn show_call_arg(a: &Pipe, p: &Param) -> String {
    text(|o| w_call_arg(o, a, p))
}

/// The right side `q` of a `Bind`, written `s`, as a stage: an assignment in parentheses.
fn bound(q: &Pipe, s: String) -> String {
    match q {
        Pipe::Seq(ps) if ps.len() > 1 => format!("({s})"),
        Pipe::Bind(..) => format!("({s})"),
        _ => s,
    }
}

pub(crate) const WIDTH: usize = 100;

/// `p` in Tenon over several lines from the column `indent`, each at most about `WIDTH` wide,
/// nested pipelines indented.
pub(crate) fn pretty_at(p: &Pipe, indent: usize) -> String {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| pretty_at(p, indent));
    }
    let one = show(p);
    if indent + one.len() <= WIDTH {
        return one;
    }
    let pad = " ".repeat(indent + 2);
    let nested = |head: &str, fixed: Vec<String>, ps: Vec<&Pipe>| {
        let mut s = format!("({head}");
        for f in fixed {
            s += &format!(" {f}");
        }
        for q in ps {
            let body = pretty_stage(q, indent + 2);
            s += &format!("\n{pad}{}", if matches!(q, Pipe::Bind(..)) { format!("({body})") } else { body });
        }
        s + ")"
    };
    match p {
        Pipe::Seq(ps) if ps.len() > 1 => {
            let lines: Vec<String> = ps.iter().enumerate().map(|(i, q)| pretty_stage(q, if i == 0 { indent } else { indent + 2 })).collect();
            lines.join(&format!("\n{}|> ", " ".repeat(indent)))
        }
        Pipe::Seq(ps) => format!("({})", pretty_at(&ps[0], indent + 1)),
        Pipe::App(Fun::Open(f), _) if f.chosen().is_some() => pretty_at(&chosen(p).expect("a name chosen"), indent),
        Pipe::App(Fun::Builtin(b), _) if crate::types::sums::cases(b).is_some() || crate::types::sums::changes(b).is_some() => one,
        Pipe::App(Fun::Builtin(b), args) if b.sig.params.iter().any(|q| nests(&q.ty)) => {
            let step = |i: usize| b.sig.param(i).is_some_and(|p| nests(&p.ty));
            // The arguments after the first on a line of its own each get one, in order.
            let first = (0..args.len()).find(|i| step(*i)).unwrap_or(args.len());
            let fixed = args[..first].iter().map(show_fixed).collect();
            nested(&b.shown(), fixed, args[first..].iter().collect())
        }
        Pipe::App(Fun::Def(c), args) if !args.is_empty() && args.len() <= c.def.params.len() => {
            let params = &c.def.params;
            let names = args.iter().zip(params).take_while(|(a, p)| !p.ty.is_step() && (written_value(a) || matches!(a, Pipe::Var(Slot::Global(_), _)))).count();
            let pipes: Vec<&Pipe> = args.iter().zip(params).skip(names).filter(|(_, p)| nests(&p.ty)).map(|(q, _)| q).collect();
            if names + pipes.len() < args.len() {
                return one;
            }
            nested(&c.def.shown(), args[..names].iter().zip(params).map(|(a, p)| show_call_arg(a, p)).collect(), pipes)
        }
        Pipe::Bind(Slot::Local(n, Holds::Value), q, _, t) => format!("{} = {}", typed_name(&n.written(), t.as_deref()), bound(q, pretty_at(q, indent + 2))),
        Pipe::Unpack(slots, q, t) if matches!(&**q, Pipe::App(..)) => format!("{} = {}", shown_names(slots, t), pretty_at(q, indent + 2)),
        _ => one,
    }
}

/// Whether an argument for a parameter of type `t` is written on a line of its own where a call
/// is spread over several: a function that gives no value of a foreign type without parameters.
fn nests(t: &Ty) -> bool {
    matches!(t, Ty::Fn(ps, r) if ps.len() > 1 || !matches!(&**r, Ty::Foreign(_, ts) if ts.is_empty()))
}

/// A stage of a sequence: a nested sequence in parentheses.
fn pretty_stage(p: &Pipe, indent: usize) -> String {
    let s = pretty_at(p, indent);
    if matches!(p, Pipe::Seq(ps) if ps.len() > 1) { format!("({s})") } else { s }
}
