//! The intermediate form of a checked program (`lower`): every rule of the language decided
//! (junctions and conversions, `@inline` bodies, which arguments are values and which run as
//! steps, captures, the scopes of global variables, the calls that count toward the depth, the
//! numbers `Fun::id` gives, self tail calls), in A-normal form: each operation on atoms, each
//! value named by a local with its type. `mono` makes one function per instance and resolves the
//! dictionaries; `ownership` marks borrowed parameters and the last use of each local; `lint`
//! checks the invariants of each stage; `dump` writes it as text; `walk` holds the walks over it
//! that the passes and both backends share.

mod body;
mod borrow;
mod dump;
mod lint;
mod live;
mod lower;
mod mono;
pub(crate) mod own;
mod reuse;
mod take;
mod text;
mod vars;
pub mod walk;

pub use crate::host::rep::Shape;
pub use crate::types::{Elem, Rep as ParamRep, Sum, Ty};
#[doc(hidden)]
pub use crate::types::KeptAt;
pub use crate::types::sums::{HeldSum, Place, Places, RustSum, held_as};
pub use dump::{dump, dump_with, ty_text};
pub use lint::lint;
pub use vars::{TypeVar, type_var};
pub(crate) use crate::sema::core::Left;
pub(crate) use lower::{Lowered, State, pure_trait};
pub(crate) use mono::InstKey;
pub use lower::{DeclaredType, StructuralImpl, Unstructural, callee, declared_type, extern_decl, extern_methods, extern_path, extern_sig, foreign_path, holds_rc, in_rc, lower, module_externs, module_types, role_of, role_trait, rust_trait};
pub use own::ownership;
pub use text::Text;

use crate::sym::{Full, Sym};
use std::sync::Arc;

pub type LocalId = u32;
pub type FnId = u32;
pub type GlobalId = u32;
pub type ImplId = u32;

#[cfg(test)]
thread_local! {
    /// How many captures lowering and the lint looked up, each a lookup of its own.
    pub(crate) static CAPTURES_LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn capture_looked() {
    CAPTURES_LOOKED.with(|n| n.set(n.get() + 1));
}

/// A program: its global variables, the implementations its dictionaries name, its functions
/// and the code of its top level, which gives the program's value.
#[derive(Clone, Debug)]
pub struct Program {
    pub stage: Stage,
    pub globals: Vec<Global>,
    pub impls: Vec<ImplInfo>,
    pub fns: Vec<FnDef>,
    /// The top-level statements in order, imports in place, as one function without parameters
    /// whose result is the program's value.
    pub main: FnDef,
    /// The program has a value, written by this dictionary of `show` where the check gave one.
    pub value: Option<Option<DictExpr>>,
    /// The literals it converts when it starts, by `LitId`, in that order.
    pub literals: Vec<LitDef>,
    pub(crate) names: Arc<text::Names>,
}

/// The number of a literal the program converts when it starts.
pub type LitId = u32;

/// A literal the program converts when it starts: the text the function `callee` reads (a
/// number's digits, a string's content) and the type of the value it gives.
#[derive(Clone, Debug)]
pub struct LitDef {
    pub text: Arc<str>,
    pub callee: Callee,
    pub ty: Ty,
}

/// What has been done to a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Lowered: functions in the type variables of their signatures, dictionaries as parameters.
    Poly,
    /// One function per instance, no type variable, every dictionary concrete.
    Mono,
    /// `Mono` with ownership marked.
    Owned,
}

/// A global variable: its full name and type.
#[derive(Clone, Debug)]
pub struct Global {
    pub name: Full,
    pub ty: Ty,
}

/// An implementation of a trait, which a dictionary names, and its methods in the trait's order.
#[derive(Clone, Debug)]
pub struct ImplInfo {
    pub tr: Full,
    pub head: Ty,
    pub module: Sym,
    pub methods: Vec<MethodImpl>,
}

/// How a method of an implementation runs.
#[derive(Clone, Debug)]
pub enum MethodImpl {
    /// A `def`: its function and the dictionaries a call passes it, `DictExpr::Param(k)` the
    /// implementation's dictionary `k` of its context; `Instances` after `mono`.
    Def { f: FnId, dicts: Vec<DictExpr> },
    /// The instances of a `def` that its calls call, each a `Rhs::Call` after `mono`.
    Instances(Vec<FnId>),
    /// An `extern`, by its full name.
    Extern(Full),
    /// Made by `@derive`: the fields `show` writes each tag of the sum by, none where it writes the value
    /// carried as it is.
    Derived(Vec<std::sync::Arc<[Sym]>>),
}

/// Where a node comes from: the module and the step as written.
#[derive(Clone, Debug, Default)]
pub struct Span {
    pub module: Sym,
    pub text: Text,
}

/// A function: a `def` that is not `@inline`, the function of a `@junction` or `@convert`
/// definition, or (`Program::main`) the top level.
#[derive(Clone, Debug)]
pub struct FnDef {
    pub name: Sym,
    pub span: Span,
    /// The type variables of its signature (`Ty::Var(k)`, `k < vars`); a larger one is a type
    /// nothing tells. 0 after `mono`.
    pub vars: u32,
    /// After `mono`, the types its instance is of.
    pub inst: Vec<Ty>,
    /// Its constraints, each a dictionary a call passes; none after `mono`.
    pub dicts: Vec<DictParam>,
    pub params: Vec<Param>,
    /// The value a call feeds the body (the last parameter it starts from); `None` where the body
    /// reads none.
    pub input: Option<LocalId>,
    /// How it takes `input`, as `Param::own`.
    pub input_own: Own,
    /// `Ty::Nothing` for a function without a result.
    pub result: Ty,
    /// A call is a scope of the global variables: the body may bind one outside a sequence, or
    /// it loops (the scope of its rounds).
    pub scope: bool,
    /// It calls itself in tail position (`Tail::Loop`).
    pub loops: bool,
    pub locals: Vec<Local>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct DictParam {
    pub tr: Full,
    pub var: u32,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub local: LocalId,
    pub kind: ParamKind,
    pub own: Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamKind {
    Value,
    /// A function parameter: its argument runs in the caller's run (`Closure::by_ref`).
    Fn,
}

/// How a function takes a parameter, which `ownership` decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Unknown,
    /// Read only: the caller keeps it.
    Borrow,
    /// Kept or passed on, or a word copied: the callee has a value of its own.
    Take,
}

#[derive(Clone, Debug)]
pub struct Local {
    pub name: Sym,
    pub ty: Ty,
    pub kind: LocalKind,
    /// A function argument run in the caller's run assigns it, other than a branch
    /// (`Closure::branch`), or, after `ownership`, it is assigned while one that reads it is still
    /// to be called: it is shared, not copied.
    pub shared: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKind {
    Param,
    Input,
    /// A local variable of the language, which an assignment may bind again.
    Var,
    /// An intermediate value, defined once.
    Temp,
    /// A parameter of a closure.
    ClosureParam,
    /// A closure's copy of a variable of the run it is written in.
    Capture,
}

/// Statements, then the value of the block.
#[derive(Debug, Default)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub ret: Atom,
    /// After `ownership`, whether `ret` is read here for the last time, so the block may move it out.
    pub moves_ret: bool,
}

impl Clone for Block {
    fn clone(&self) -> Block {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.clone());
        }
        Block { stmts: self.stmts.clone(), ret: self.ret.clone(), moves_ret: self.moves_ret }
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        if !self.stmts.is_empty() {
            crate::interp::eval::drop_deep(&mut self.stmts, Vec::new);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Option<Span>,
    /// After `ownership`, the locals read here for the last time, which this statement may move.
    pub moves: Vec<LocalId>,
    /// After `ownership`, on `let x = y` or `let x = global`: `x` is not a copy but its right
    /// side itself, which the one statement reading `x` borrows in place.
    pub in_place: bool,
    /// After `ownership`, on an unpack or a read of a field: the locals it binds that nothing takes,
    /// bound to references into the value.
    pub lends: Vec<LocalId>,
    /// On `let x = global g`, or `let x = y` of a local a closure run by reference reads or binds:
    /// a later statement of the block assigns the variable again before anything may read it, so
    /// the value is taken out of it (`take`); a global one only where the innermost scope has
    /// already kept the value its first assignment hid.
    pub take: bool,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Let(LocalId, Rhs),
    /// Run for what it does; it gives no value.
    Do(Rhs),
    /// Binds the global variable in the innermost scope.
    SetGlobal(GlobalId, Atom),
    /// Binds locals to the positions of a tuple.
    Unpack(Vec<Option<LocalId>>, Atom),
}

/// An operand: a literal, a local, or no value.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Atom {
    /// An integer literal without a suffix, its value a word, of that type.
    Word(u64, Ty),
    /// A float literal without a suffix, its value carried as `float`, of that type.
    Float(f64, Ty),
    /// The literal of that number, which the program converts when it starts (`Program::literals`).
    Lit(LitId),
    Local(LocalId),
    #[default]
    Nothing,
}

#[derive(Clone, Debug)]
pub enum Rhs {
    Atom(Atom),
    /// The value a global variable holds in the scope under way.
    Global(GlobalId),
    Call(Call),
    Builtin(BuiltinCall),
    /// A field of a value of a sum: one read, or one that a `Change` of the same block changes.
    Field(Field),
    /// A value of a sum with other values at some positions of what its tag carries: the value itself
    /// where the statement moves it and nothing else holds it, else a copy; or another value made in its
    /// memory (`Change::from`).
    Change(Change),
    /// `==` compared structurally.
    Same(Atom, Atom),
    Method(MethodCall),
    Case(Case),
    Tag(TagMake),
    Tuple(Vec<Atom>),
    Closure(Box<Closure>),
    /// A function value applied to all its parameters, one call deeper.
    Apply(Apply),
    /// The function value of a function parameter: a closure copying what its argument reads now.
    Freeze(Atom),
    Convert(Conv, Atom),
    /// A sequence that may bind global variables, in a scope of its own.
    Scope(Block),
    /// A top-level definition of a global variable: the value of the block (its right side),
    /// bound in the program's outermost scope. Only a statement of `Program::main`'s body.
    Define(GlobalId, Block),
}

/// A call of a function of `Program::fns`.
#[derive(Clone, Debug)]
pub struct Call {
    pub f: FnId,
    pub types: Vec<Ty>,
    pub dicts: Vec<DictExpr>,
    /// One per parameter of the function.
    pub args: Vec<Atom>,
    pub input: Atom,
    /// The levels of nesting it adds (`Shared::deeper`).
    pub depth: u8,
    pub tail: Tail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tail {
    No,
    /// A call of the function it is in, in tail position: the body runs again in its place, no
    /// deeper; `through`: it passes each function parameter on as it is.
    Loop { through: bool },
}

/// A call of a built-in.
#[derive(Clone, Debug)]
pub struct BuiltinCall {
    pub callee: Callee,
    pub types: Vec<Ty>,
    pub dicts: Vec<DictExpr>,
    /// The arguments before the last one: values, closures for function parameters.
    pub args: Vec<Atom>,
    /// The last argument, also the last operand of an operator; `None` where the call has none or
    /// the last parameter is one written `x:a...` whose arguments each have a type of their own,
    /// all in `args`.
    pub last: Option<Atom>,
    /// In tail position of the function it is in, with its `@tail` parameters' closures made
    /// there.
    pub tail: bool,
}

/// A method of a trait through a dictionary: its declaration's parameter types (`last`'s last)
/// and result in the declaration's type variables, and the types those stand for.
#[derive(Clone, Debug)]
pub struct MethodCall {
    pub tr: Full,
    pub method: Sym,
    pub index: usize,
    pub dict: DictExpr,
    pub types: Vec<Ty>,
    pub params: Vec<Ty>,
    pub result: Ty,
    pub args: Vec<Atom>,
    pub last: Option<Atom>,
}

#[derive(Clone, Debug)]
pub struct Case {
    pub on: Atom,
    pub arms: Vec<Arm>,
}

#[derive(Clone, Debug)]
pub struct Arm {
    /// The tag; `None` for `_`.
    pub tag: Option<Sym>,
    /// The local the arm starts on: the value the tag carries, nothing, or the whole value.
    pub bind: Option<LocalId>,
    pub form: Form,
    pub body: Block,
    /// After `ownership`: `Borrow` where the arm only reads `bind`, which may then refer into
    /// the case's value.
    pub own: Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Carried,
    Bare,
    Whole,
}

#[derive(Clone, Debug)]
pub struct TagMake {
    pub name: Sym,
    pub value: Option<Atom>,
    /// The tag's definition writes a tuple type: the value, a tuple, gives its memory (`Sum::positions`).
    pub positions: bool,
}

/// The value at the place of the tag of `on`.
#[derive(Clone, Debug)]
pub struct Field {
    pub on: Atom,
    pub at: Places,
    /// After `ownership`: nothing reads this place of `on` until the `Change` that puts another value
    /// there and moves `on`, so it is moved out and the place left empty.
    pub takes: bool,
}

/// `on` with each of these values at its places, no two the same.
#[derive(Clone, Debug)]
pub struct Change {
    pub on: Atom,
    pub with: Vec<(Atom, Places)>,
    /// Where it is a value of another tag or type, of the statement's type, made in the memory of `on`:
    /// the tag of `on`, and `with` gives each position of what the tag made carries, at places of it.
    pub from: Option<Sym>,
}

/// A function value or a function argument.
#[derive(Clone, Debug)]
pub struct Closure {
    pub kind: ClosureKind,
    pub params: Vec<LocalId>,
    /// For `Copy`: each variable it reads of the run it is written in, and its own copy.
    pub captures: Vec<(LocalId, LocalId)>,
    pub id: IdRule,
    /// Where it is written, for errors.
    pub name: Text,
    pub body: Block,
    /// A by-reference closure read only as the `@tail` argument of one built-in call in its own
    /// block: it runs at most once, in place, where that call returns, as an arm of a case does.
    pub branch: bool,
    /// After `ownership`, for a `ByRef` closure of one parameter: `Borrow` where its body only
    /// reads the parameter, so a call may give it by reference.
    pub own: Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosureKind {
    /// A function argument: it runs in the run it is written in, reading and binding its
    /// variables there, while the call it is given to lasts.
    ByRef,
    /// A function value: it holds copies of the variables it reads, taken where it is made.
    Copy,
}

/// The number a function argument tells itself apart by (`Fun::id`): what makes `memo` keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdRule {
    None,
    Fixed(u32),
    /// The number of the function value the local holds.
    Same(LocalId),
}

#[derive(Clone, Debug)]
pub struct Apply {
    pub f: Atom,
    pub args: Vec<Atom>,
    /// An application written `(f x)`: `f` as written, a call of its own before the function
    /// value's (`Run::deeper`).
    pub written: Option<Text>,
}

/// A `@convert` applied to a value.
#[derive(Clone, Debug)]
pub enum Conv {
    Fn { f: FnId, types: Vec<Ty>, dicts: Vec<DictExpr> },
    Builtin { callee: Callee, types: Vec<Ty>, dicts: Vec<DictExpr> },
}

/// The built-in a call runs: its full name, its place in `Registry::builtins` (none for one made
/// while the program is read), how it runs, and the Rust function the host registered for it
/// where it has one; shared by the calls of one built-in.
#[derive(Clone, Debug)]
pub struct Callee(Arc<CalleeInfo>);

#[derive(Debug)]
pub struct CalleeInfo {
    pub name: Full,
    pub id: Option<usize>,
    pub kind: ImplKind,
    pub host: Option<HostFn>,
}

/// How a built-in runs. A call of a method, a `case` or a tag's constructor is `Rhs::Method`,
/// `Rhs::Case` or `Rhs::Tag`; a `BuiltinCall` is of the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImplKind {
    /// Rust code of the language or the host; `constrained`: given the dictionaries of its
    /// constraints; `tail`: it gives which `@tail` parameter to call.
    Native { constrained: bool, tail: bool },
    /// Declared by a library without code (`Library::declared`).
    Declared,
}

/// The Rust function a built-in runs: its path, as its item declares it (`crate::` the crate
/// that registers it), and its parameters and result where the process has them.
#[derive(Clone, Debug)]
pub struct HostFn {
    pub path: Sym,
    /// `None` where the process has no typed host function for it: a library declared without
    /// code (`Library::declared`).
    pub sig: Option<HostSig>,
}

/// The parameters of a typed host function (`Typed`), the last one last, each borrowed or
/// taken, and its result: a `Shape::Dict` for each dictionary first, then one for each declared
/// parameter.
#[derive(Clone, Debug)]
pub struct HostSig {
    pub params: Vec<HostParam>,
    pub result: Shape,
    /// It gives a `Result`.
    pub fallible: bool,
    /// It takes the run's context first.
    pub takes_cx: bool,
}

#[derive(Clone, Debug)]
pub struct HostParam {
    pub shape: Shape,
    pub borrowed: bool,
    /// The function takes the value whole (`Arg::TAKES`), so a call may give it up.
    pub takes: bool,
}

/// The role a registered source gives a trait by its attribute: `@equality`, `@order`,
/// `@display` (`role_of`, `role_trait`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Eq,
    Ord,
    Show,
}

/// The Rust trait a library declares for a trait (`rust_trait`): its path and its methods.
#[derive(Clone, Debug)]
pub struct RustTrait {
    pub path: Sym,
    pub methods: Vec<RustMethod>,
}

/// A method of a Rust trait: its Rust name, the types of its parameters and its result, in the
/// trait's variable 0; the Rust method takes each parameter by reference after the context and
/// gives a `Result` of the result.
#[derive(Clone, Debug)]
pub struct RustMethod {
    pub name: Sym,
    pub params: Vec<Ty>,
    pub result: Ty,
}

/// A dictionary of a trait.
#[derive(Clone, Debug)]
pub enum DictExpr {
    /// An implementation, with the dictionaries of its context.
    Impl { tr: Full, imp: ImplId, subs: Dicts },
    /// The language's own implementation for tuples, by position.
    Tuple { tr: Full, subs: Dicts },
    /// The dictionary the function it is in is given for its constraint `k`.
    Param(u32),
}

/// The dictionaries of a context or of the positions of a tuple, each list of them kept once where several
/// dictionaries have it.
pub type Dicts = std::sync::Arc<[DictExpr]>;

/// The lists of dictionaries met, by their places: a walk goes into each once.
pub type DictsMet = rustc_hash::FxHashSet<usize>;

impl PartialEq for DictExpr {
    fn eq(&self, o: &DictExpr) -> bool {
        self.same(o, &mut Default::default())
    }
}

impl Drop for DictExpr {
    fn drop(&mut self) {
        if let DictExpr::Impl { subs, .. } | DictExpr::Tuple { subs, .. } = self {
            crate::interp::eval::drop_deep(subs, Default::default);
        }
    }
}

impl std::ops::Deref for Callee {
    type Target = CalleeInfo;

    fn deref(&self) -> &CalleeInfo {
        &self.0
    }
}

impl DictExpr {
    /// `==`, the pairs of places in `met` found the same before.
    fn same(&self, o: &DictExpr, met: &mut rustc_hash::FxHashSet<(usize, usize)>) -> bool {
        let (a, b) = match (self, o) {
            (DictExpr::Param(j), DictExpr::Param(k)) => return j == k,
            (DictExpr::Impl { imp: i, subs: a, .. }, DictExpr::Impl { imp: j, subs: b, .. }) if i == j => (a, b),
            (DictExpr::Tuple { tr: s, subs: a }, DictExpr::Tuple { tr: t, subs: b }) if s == t => (a, b),
            _ => return false,
        };
        a.len() == b.len()
            && (a.is_empty() || std::sync::Arc::ptr_eq(a, b) || !met.insert((a.as_ptr() as usize, b.as_ptr() as usize)) || crate::interp::eval::deep(|| a.iter().zip(&**b).all(|(x, y)| x.same(y, met))))
    }

    /// The dictionaries it is made of where they are met for the first time, none else.
    pub fn parts(&self, met: &mut DictsMet) -> &[DictExpr] {
        match self {
            DictExpr::Impl { subs, .. } | DictExpr::Tuple { subs, .. } if !subs.is_empty() && met.insert(subs.as_ptr() as usize) => subs,
            _ => &[],
        }
    }

    /// The trait it is of; none for a parameter.
    pub(crate) fn tr(&self) -> Option<Full> {
        match self {
            DictExpr::Impl { tr, .. } | DictExpr::Tuple { tr, .. } => Some(*tr),
            DictExpr::Param(_) => None,
        }
    }
}

impl Program {
    /// `f` with the names of the program it was lowered from, which its texts are written with.
    pub fn with_names<R>(&self, f: impl FnOnce() -> R) -> R {
        self.names.enter(f)
    }

    /// The implementations written `@structural` in the sources it reads, used or not, in the
    /// order read.
    pub fn structural_impls(&self) -> Vec<StructuralImpl> {
        self.with_names(lower::structural_impls)
    }

    /// The function `f`.
    pub fn function(&self, f: FnId) -> &FnDef {
        &self.fns[f as usize]
    }

    /// Every function, the top level last.
    pub fn all(&self) -> impl Iterator<Item = &FnDef> {
        self.fns.iter().chain(std::iter::once(&self.main))
    }
}

impl HostSig {
    /// The parameters for the declared ones, past the dictionaries.
    pub fn args(&self) -> &[HostParam] {
        let d = self.params.iter().take_while(|p| p.shape == Shape::Dict).count();
        &self.params[d..]
    }
}

impl BuiltinCall {
    /// The parameter of the host function that argument `k` (the last parameter's value after
    /// `args`) goes to: one written `...` takes the arguments past those before it.
    pub fn host_param(&self, k: usize) -> Option<&HostParam> {
        let ps = self.callee.host.as_ref()?.sig.as_ref()?.args();
        let given = self.args.len() + usize::from(self.last.is_some());
        let Some(m) = ps.iter().position(|p| matches!(p.shape, Shape::Many(_))) else { return ps.get(k) };
        let many = (given + 1).checked_sub(ps.len())?;
        match k {
            k if k < m => ps.get(k),
            k if k < m + many => ps.get(m),
            k => ps.get(k + 1 - many),
        }
    }
}

impl FnDef {
    pub fn local(&self, id: LocalId) -> &Local {
        &self.locals[id as usize]
    }
}

/// The name of the function of the program named `full` (`FnDef::name`) as the depth error
/// writes it: its definition's own name.
pub fn short_name(full: crate::Sym) -> String {
    let f = full.trim_end_matches(" (role)");
    let own = f.rsplit_once(").").map_or_else(|| crate::parse::names::split(f).1, |(_, n)| n);
    crate::parse::lexer::shown_name(own).into_owned()
}

/// Lowers `c` and makes it monomorphic, then marks ownership, checking the program after each
/// pass.
pub fn compile(c: &crate::Compiled) -> Result<Program, crate::Error> {
    compile_with(c, &[])
}

/// `compile`, with the functions of the full names `exports` and what they call too.
pub fn compile_with(c: &crate::Compiled, exports: &[&str]) -> Result<Program, crate::Error> {
    let p = lower::mono_with(c, exports)?;
    lint(&p)?;
    let p = ownership(&p);
    lint(&p)?;
    Ok(p)
}
