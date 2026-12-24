//! The typed middle language between the check and lowering (the core): a checked function or
//! statement with every call, function value, conversion and junction written out and typed, the
//! `@inline` calls expanded. The check writes it (`judge`), `draft` ends it once the source is
//! read, and in debug builds `check` proves it. A function keeps the type variables of its
//! signature.

#[cfg(debug_assertions)]
mod check;
pub(crate) mod choices;
pub(crate) mod draft;
mod expand;
pub(crate) mod packed;
pub(crate) mod reads;
pub(crate) mod same;
pub(crate) mod pick;
#[cfg(debug_assertions)]
mod show;
mod writer;
pub(super) mod uses;

use super::ast::{Lit, Pipe, RoleCall};
use super::defs::Def;
use crate::host::builtins::BuiltinRef;
use crate::sym::{Name, Sym};
use crate::types::Ty;
use crate::types::patterns::Shape;
use crate::types::traits::{DictSrc, Wheres};
use std::sync::Arc;

pub(crate) use expand::Inlines;
pub(crate) use uses::{listed, parts_of};
pub(crate) use draft::{def, tops};
pub(crate) use writer::{Ends, Left, Tops, value_of};

/// A variable of a `Code`, by its place in `Code::vars`.
pub(crate) type VarId = u32;

/// The type of what no value reaches, which nothing tells: what a call that never gives one would
/// give, and what is made of it.
pub(crate) const UNREACHED: Ty = Ty::Var(1 << 20);

#[derive(Clone)]
pub(crate) struct Var {
    /// Empty for a variable the judgement makes.
    pub(crate) name: Name,
    pub(crate) ty: Ty,
}

/// The code of a function, or of top-level statements (`Tops`): its variables are those of all its
/// function values too, each with one type.
pub(crate) struct Code {
    /// The module whose `@junction` and `@convert` definitions its sites choose from.
    pub(crate) module: Sym,
    /// The type variables of its signature are those below this.
    pub(crate) tys: u32,
    pub(crate) wheres: Wheres,
    pub(crate) vars: Vec<Var>,
    /// In the order a call gives them, the value the body starts from last.
    pub(crate) params: Vec<VarId>,
    /// `Ty::Nothing` for no result, whatever the body gives.
    pub(crate) result: Ty,
    pub(crate) body: Term,
    /// The nodes of the text its terms are written from (`Term::from`).
    pub(crate) nodes: Vec<Pipe>,
    /// It may assign a global variable no scope in it ends.
    pub(crate) binds: bool,
    /// For each variable, the depth (`Uses::depth`) of the innermost function value holding all the
    /// places it is met, 0 for none.
    pub(crate) outer: Vec<u32>,
    /// For each variable, whether it is bound in two places, or in a function value it is from
    /// outside of, which may run more than once.
    pub(crate) again: Vec<bool>,
}

/// A term and its type.
pub(crate) struct Term {
    pub(crate) kind: Kind,
    /// `Ty::Nothing` where it gives no value.
    pub(crate) ty: Ty,
    /// The node it is written from, which names it in messages: its place in `Code::nodes`, in a `Draft`
    /// its number in the text.
    pub(crate) from: Option<u32>,
}

#[derive(Clone)]
pub(crate) enum Kind {
    Var(VarId),
    /// A global variable, by its place in `vars::VARS`.
    Global(usize),
    Lit(Box<Lit>),
    Call(Box<Call>),
    /// A function value called on all its parameters.
    Apply(Box<Term>, Vec<Term>),
    Fn(Box<Fn>),
    Tuple(Vec<Term>),
    Case(Box<Case>),
    /// Statements, then the value; none for no value.
    Block(Vec<Stmt>, Option<Box<Term>>),
    /// An assignment to a global variable in it holds until its end.
    Scope(Box<Term>),
    /// What the types decide, by its place in the list of the judgement that writes it (`judge`).
    Later(u32),
}

#[derive(Clone)]
pub(crate) enum Stmt {
    /// Binds the variable, or binds it again.
    Let(VarId, Term),
    Global(usize, Term),
    Unpack(Vec<Option<VarId>>, Term),
    /// Run for what it does; its value, where it has one, is dropped.
    Do(Term),
}

/// A call with an argument for each parameter, the last one last.
#[derive(Clone)]
pub(crate) struct Call {
    pub(crate) callee: Callee,
    /// What the variables of the signature are; `UNREACHED` for the one of a parameter that takes
    /// values each of a type of its own (`Sig::each`).
    pub(crate) types: Vec<Ty>,
    /// One for each constraint of the signature, then for each value of such a parameter.
    pub(crate) dicts: Arc<[DictSrc]>,
    pub(crate) args: Vec<Term>,
}

#[derive(Clone)]
pub(crate) enum Callee {
    Def(Arc<Def>),
    /// A built-in, a tag or the method of a trait.
    Builtin(BuiltinRef),
    /// `==` of a type whose values compare by their structure, with no dictionary.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    Same(BuiltinRef),
    /// A `@junction`, its first argument the step, a function value of one parameter.
    Join(Arc<RoleCall>, Joins),
    Convert(Arc<RoleCall>),
    /// An `@inline` function, only in the code of another kept to expand its calls (`Inlines`).
    Inline(Box<expand::Site>),
}

#[derive(Clone, Copy)]
pub(crate) struct Joins {
    /// It gives what the step gives on the value, and does nothing else.
    pub(crate) applies: bool,
}

/// How a function value holds the variables around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holds {
    /// It runs in the run it is written in, whose variables it reads and binds.
    Shares,
    /// It copies those it reads when it is made.
    Copies,
}

#[derive(Clone)]
pub(crate) struct Fn {
    pub(crate) holds: Holds,
    pub(crate) uses: Uses,
    pub(crate) params: Vec<VarId>,
    pub(crate) body: Term,
    /// The number of the node it is written as (`host::fun::node`), where that is the same
    /// function wherever it is put.
    pub(crate) node: Option<u64>,
    /// The variable whose function value it is, taken by other parameters (`Writer::taken`).
    pub(crate) of: Option<VarId>,
}

/// What a function value uses from outside it, written by `uses::uses`. A variable met in it is
/// from outside where `Code::outer` of it is below `depth`.
#[derive(Clone, Default)]
pub(crate) struct Uses {
    /// The number of function values it is in, itself included.
    pub(crate) depth: u32,
    /// Those variables, in increasing order, written only where it `Holds::Copies`.
    pub(crate) list: Vec<VarId>,
    /// It uses some.
    pub(crate) any: bool,
    /// It uses one that `Code::again` marks.
    pub(crate) again: bool,
}

#[derive(Clone)]
pub(crate) struct Case {
    pub(crate) of: Term,
    /// The first that takes the value runs.
    pub(crate) arms: Vec<Arm>,
    /// Its one arm, of a tag, reads what that carries of a value the arm of a `case` around tells has it.
    pub(crate) known: bool,
}

/// `bind`, the value its tag carries, or for another pattern the whole one.
#[derive(Clone)]
pub(crate) struct Arm {
    pub(crate) shape: Shape,
    pub(crate) bind: Option<VarId>,
    pub(crate) body: Term,
}

impl Clone for Term {
    fn clone(&self) -> Term {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.clone());
        }
        Term { kind: self.kind.clone(), ty: self.ty.clone(), from: self.from }
    }
}

impl Term {
    pub(crate) fn new(kind: Kind, ty: Ty) -> Term {
        Term { kind, ty, from: None }
    }

    pub(crate) fn from(mut self, node: u32) -> Term {
        self.from = Some(node);
        self
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        if !matches!(self.kind, Kind::Var(_) | Kind::Global(_) | Kind::Lit(_)) {
            crate::interp::eval::drop_deep(&mut self.kind, || Kind::Global(0));
        }
    }
}

impl Callee {
    #[cfg(debug_assertions)]
    pub(crate) fn name(&self) -> String {
        match self {
            Callee::Def(d) => d.full().to_string(),
            Callee::Builtin(b) | Callee::Same(b) => format!("{}.{}", b.module, b.name),
            Callee::Join(r, _) => format!("@junction {}", r.def.full()),
            Callee::Convert(r) => format!("@convert {}", r.def.full()),
            Callee::Inline(s) => format!("@inline {}", s.f.def.full()),
        }
    }

    #[cfg(debug_assertions)]
    /// The signature it is called by.
    pub(crate) fn sig(&self) -> &crate::types::Sig {
        match self {
            Callee::Def(d) => &d.sig,
            Callee::Inline(s) => &s.f.def.sig,
            Callee::Builtin(b) | Callee::Same(b) => &b.sig,
            Callee::Join(r, _) | Callee::Convert(r) => &r.def.role.as_ref().expect("a role definition").sig,
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn wheres(&self) -> Wheres {
        match self {
            Callee::Def(d) => d.wheres.get(),
            Callee::Inline(s) => s.f.def.wheres.get(),
            Callee::Builtin(b) => b.sig.wheres.clone(),
            Callee::Same(_) => Vec::new(),
            Callee::Join(r, _) | Callee::Convert(r) => r.def.role.as_ref().expect("a role definition").wheres.get(),
        }
    }
}

/// `t` of a signature with its variables what `types` says.
pub(crate) fn put(t: &Ty, types: &[Ty]) -> Ty {
    match t.has_vars() {
        true => t.map_vars(&mut |k| types.get(k as usize).cloned().unwrap_or(UNREACHED)),
        false => t.clone(),
    }
}

/// `t` with each variable past the first `tys` one that nothing tells.
fn known(t: &Ty, tys: u32) -> Ty {
    match t.has_vars() {
        true => t.map_vars(&mut |k| if k < tys { Ty::Var(k) } else { UNREACHED }),
        false => t.clone(),
    }
}

#[cfg(debug_assertions)]
/// Writes and checks the functions of `c` at the places `defs`: the first thing wrong, with
/// where it is. The names of `c` are those read.
fn verify_defs(c: &super::program::Compiled, defs: impl Iterator<Item = usize>) -> Result<(), String> {
    let inlines = Inlines::default();
    let runs = defs.flat_map(|i| {
        let d = &c.defs[i];
        d.role.as_ref().map(|r| &r.run).into_iter().chain(Some(d).filter(|d| d.role.is_none()))
    });
    let (inline, others): (Vec<_>, Vec<_>) = runs.partition(|d| d.inline);
    let at = |d: &Arc<Def>, e: String| format!("{}: {e}", d.full());
    for d in &inline {
        writer::Writer::new(&c.defs, 0, &inlines).inline(d).and_then(|f| check::code(&f.code)).map_err(|e| at(d, e))?;
    }
    for d in inline.iter().chain(&others) {
        if let Some(roles) = roles_of(c, d.text) {
            taken(choices::of_def(&c.defs, d, &roles, &inlines)).map_err(|e| at(d, e))?;
        }
    }
    // One expanded in another is checked there.
    let inline = inline.into_iter().rev().filter(|d| !inlines.expanded.borrow().contains(&(Arc::as_ptr(d) as usize)));
    for d in inline.chain(others) {
        def(&c.defs, d, &inlines).and_then(|code| check::code(&code)).map_err(|e| at(d, e))?;
    }
    Ok(())
}

#[cfg(debug_assertions)]
/// `verify_defs`, then the same of the top-level statements from `from` on after `before`.
pub(crate) fn verify(c: &super::program::Compiled, defs: impl Iterator<Item = usize>, from: usize, before: &[Left]) -> Result<(), String> {
    verify_defs(c, defs)?;
    let (inlines, steps) = (Inlines::default(), choices::Steps::new(c));
    for t in c.program[from..].iter().filter(|t| t.run) {
        let module = if t.seq == 0 { c.globals.space.own } else { c.seqs[t.seq - 1] };
        if let Some(roles) = roles_of(c, module) {
            taken(steps.find(&t.pipe, module, &roles, &inlines))?;
        }
    }
    check::tops(&tops(c, from, before, &inlines)?)
}

/// The definitions the sites of `module` chose from; none where another module's text has defined one of them
/// anew since, as the sites keep what they took of those before.
#[cfg(debug_assertions)]
fn roles_of(c: &super::program::Compiled, module: crate::sym::Sym) -> Option<Arc<[crate::sema::roles::Counted]>> {
    let roles = crate::sema::roles::applying(&c.defs, module);
    roles.iter().all(|d| d.text == d.module || d.text == module).then_some(roles)
}

/// An error where `found` is a site that takes another `@junction` or `@convert` than it is to.
#[cfg(debug_assertions)]
fn taken(found: Result<Option<choices::Other>, String>) -> Result<(), String> {
    match found? {
        Some(o) => Err(format!("{}{}: {} {} is taken, where {:?} fits", o.at.and_then(|w| w.position()).map_or(String::new(), |p| format!("{p}: ")), o.site, o.role.attr(), o.taken, o.fits.iter().map(|f| f.to_string()).collect::<Vec<_>>())),
        None => Ok(()),
    }
}

#[cfg(debug_assertions)]
/// `verify` of the functions at `changed` and the top-level statements from `from` on that a session
/// read last, after those that left `before`.
pub(crate) fn verify_items(c: &super::program::Compiled, changed: &[usize], from: usize, before: &super::elab::TopNames) {
    let before = Left { vars: before.types.locals.iter().map(|(n, t)| (*n, t.clone())).collect(), value: before.types.previous.clone() };
    if let Err(e) = verify(c, changed.iter().copied(), from, &[before]) {
        panic!("core: {e}");
    }
}

#[cfg(debug_assertions)]
/// `verify_defs` of those of the library `c` that are not of `prelude`, the one it starts with.
pub(crate) fn verify_library(c: &super::program::Compiled, prelude: &[Arc<Def>]) {
    let own = |i: &usize| prelude.get(*i).is_none_or(|d| !Arc::ptr_eq(d, &c.defs[*i]));
    if let Err(e) = verify_defs(c, (0..c.defs.len()).filter(own)) {
        panic!("core: {e}");
    }
}

#[cfg(debug_assertions)]
/// `verify` of a program: its functions past those of the library it starts with, which are
/// verified where that is kept (`verify_library`), and all its statements.
pub(crate) fn verify_program(c: &super::program::Compiled) {
    let redefined = c.redefined.iter().copied().filter(|i| *i < c.default_defs);
    if let Err(e) = verify(c, (c.default_defs..c.defs.len()).chain(redefined), 0, &[]) {
        panic!("core: {e}");
    }
}
