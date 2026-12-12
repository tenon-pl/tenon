//! The typed middle language between the check and lowering (the core): a checked function or
//! statement with every call, function value, conversion and junction written out and typed, the
//! `@inline` calls expanded. `translate` writes it from the checked tree, in debug builds the
//! judgement writes it too (`draft`), the same by `same`, and `check` proves it. A function keeps
//! the type variables of its signature.
//!
//! Two things in it are of the rules of today and go with them: `UNTOLD` and the flag of
//! `Callee::Join` (a new solver leaves no type open and chooses none early).

#[cfg(debug_assertions)]
mod check;
#[cfg(debug_assertions)]
pub(crate) mod draft;
mod expand;
#[cfg(debug_assertions)]
mod same;
#[cfg(debug_assertions)]
mod show;
mod translate;
pub(super) mod uses;

use super::ast::{Lit, Pipe, RoleCall};
use super::defs::Def;
use crate::host::builtins::BuiltinRef;
use crate::sym::{Name, Sym};
use crate::types::Ty;
use crate::types::traits::{DictSrc, Wheres};
use std::sync::Arc;

pub(crate) use expand::Inlines;
pub(crate) use translate::{Ends, Left, Tops, value_of};

/// A variable of a `Code`, by its place in `Code::vars`.
pub(crate) type VarId = u32;

/// The type of what nothing tells the type of.
pub(crate) const UNTOLD: Ty = Ty::Var(1 << 20);

#[derive(Clone)]
pub(crate) struct Var {
    /// Empty for a variable the translation makes.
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
    /// It may assign a global variable no scope in it ends.
    pub(crate) binds: bool,
}

/// A term, its type, and the node it is written from, which names it in messages.
pub(crate) struct Term {
    pub(crate) kind: Kind,
    /// `Ty::Nothing` where it gives no value.
    pub(crate) ty: Ty,
    pub(crate) from: Option<Pipe>,
}

#[derive(Clone)]
pub(crate) enum Kind {
    Var(VarId),
    /// A global variable, by its place in `vars::VARS`.
    Global(usize),
    Lit(Lit),
    Call(Call),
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
    #[cfg(debug_assertions)]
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
    /// What the variables of the signature are; `UNTOLD` for the one of a parameter that takes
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
    Same(BuiltinRef),
    /// A `@junction`, its first argument the step, a function value of one parameter.
    Join(Arc<RoleCall>, Joins),
    Convert(Arc<RoleCall>),
}

#[derive(Clone, Copy)]
pub(crate) struct Joins {
    /// It was chosen while the type its step gives was not known.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub(crate) early: bool,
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
    /// The variables from outside it uses, in increasing order.
    pub(crate) uses: Vec<VarId>,
    pub(crate) params: Vec<VarId>,
    pub(crate) body: Term,
    /// The number of the node it is written as (`host::fun::node`), where that is the same
    /// function wherever it is put.
    pub(crate) node: Option<u64>,
    /// The variable whose function value it is, taken by other parameters (`Translate::taken`).
    pub(crate) of: Option<VarId>,
}

#[derive(Clone)]
pub(crate) struct Case {
    pub(crate) of: Term,
    pub(crate) arms: Vec<Arm>,
}

/// `tag: None` for `_`; `bind`, the value the tag carries, or for `_` the whole one.
#[derive(Clone)]
pub(crate) struct Arm {
    pub(crate) tag: Option<Sym>,
    pub(crate) bind: Option<VarId>,
    pub(crate) body: Term,
}

impl Clone for Term {
    fn clone(&self) -> Term {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.clone());
        }
        Term { kind: self.kind.clone(), ty: self.ty.clone(), from: self.from.clone() }
    }
}

impl Term {
    pub(crate) fn new(kind: Kind, ty: Ty) -> Term {
        Term { kind, ty, from: None }
    }

    pub(crate) fn from(mut self, p: &Pipe) -> Term {
        self.from = Some(p.clone());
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
        }
    }

    /// The signature it is called by.
    pub(crate) fn sig(&self) -> &crate::types::Sig {
        match self {
            Callee::Def(d) => &d.sig,
            Callee::Builtin(b) | Callee::Same(b) => &b.sig,
            Callee::Join(r, _) | Callee::Convert(r) => &r.def.role.as_ref().expect("a role definition").sig,
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn wheres(&self) -> Wheres {
        match self {
            Callee::Def(d) => d.wheres.get(),
            Callee::Builtin(b) => b.sig.wheres.clone(),
            Callee::Same(_) => Vec::new(),
            Callee::Join(r, _) | Callee::Convert(r) => r.def.role.as_ref().expect("a role definition").wheres.get(),
        }
    }
}

/// The core of the function `d`, whose program defines `defs`, its calls of `@inline` functions
/// expanded by those of `inlines`; the body of an `@inline` one in no scope.
pub(crate) fn def(defs: &[Arc<Def>], d: &Arc<Def>, inlines: &Inlines) -> Result<Code, String> {
    #[cfg(debug_assertions)]
    if inlines.judged {
        match draft::def(defs, d, inlines)? {
            Some(code) => return Ok(code),
            None => super::judge::note("old core", &d.full().to_string(), ""),
        }
    }
    translate::def(defs, d, inlines)
}

/// The top-level statements of `c` from `from` on that run, after those that left `before` in each
/// sequence.
pub(crate) fn tops(c: &super::program::Compiled, from: usize, before: &[Left], inlines: &Inlines) -> Result<Tops, String> {
    #[cfg(debug_assertions)]
    if inlines.judged {
        match draft::tops(c, from, before, inlines)? {
            Some(t) => return Ok(t),
            None => super::judge::note("old core", "top", ""),
        }
    }
    translate::tops(c, from, before, inlines)
}

/// `t` of a signature with its variables what `types` says.
pub(crate) fn put(t: &Ty, types: &[Ty]) -> Ty {
    match t.has_vars() {
        true => t.map_vars(&mut |k| types.get(k as usize).cloned().unwrap_or(UNTOLD)),
        false => t.clone(),
    }
}

/// `t` with each variable past the first `tys` one that nothing tells.
fn known(t: &Ty, tys: u32) -> Ty {
    match t.has_vars() {
        true => t.map_vars(&mut |k| if k < tys { Ty::Var(k) } else { UNTOLD }),
        false => t.clone(),
    }
}

#[cfg(debug_assertions)]
/// Translates and checks the functions of `c` at the places `defs`: the first thing wrong, with
/// where it is. The names of `c` are those read.
fn verify_defs(c: &super::program::Compiled, defs: impl Iterator<Item = usize>) -> Result<(), String> {
    let (inlines, judged) = (Inlines::judged(false), Inlines::judged(true));
    for i in defs {
        let d = &c.defs[i];
        let run = d.role.as_ref().map(|r| &r.run);
        for d in run.into_iter().chain(Some(d).filter(|d| d.role.is_none())) {
            let code = def(&c.defs, d, &inlines).map_err(|e| format!("{}: {e}", d.full()))?;
            check::code(&c.defs, &code).map_err(|e| format!("{}: {e}", d.full()))?;
            let what = || format!("{} = {}", d.full(), super::ast::stage(&d.body));
            match d.wheres.2.get() {
                Some(draft::Judged::Refused) => {}
                None if super::judge::judges() => super::judge::note("core", &what(), "not written"),
                None => {}
                Some(draft::Judged::Written(_)) => compare(&what, &code, draft::def(&c.defs, d, &judged).map(|c| c.expect("a draft")), |c2| check::code(&c.defs, c2)),
            }
        }
    }
    Ok(())
}

#[cfg(debug_assertions)]
/// `verify_defs`, then the same of the top-level statements from `from` on after `before`.
pub(crate) fn verify(c: &super::program::Compiled, defs: impl Iterator<Item = usize>, from: usize, before: &[Left]) -> Result<(), String> {
    verify_defs(c, defs)?;
    let t = tops(c, from, before, &Inlines::judged(false))?;
    check::tops(&c.defs, &t)?;
    let what = || format!("top {}", c.program[from..].iter().filter(|t| t.run).map(|t| super::ast::stage(&t.pipe)).collect::<Vec<_>>().join(" ;; "));
    if let Some(now) = draft::tops(c, from, before, &Inlines::judged(true)).transpose() {
        let (now, modules) = match now {
            Ok(n) => (Ok(n.code), n.modules),
            Err(e) => (Err(e), Vec::new()),
        };
        compare(&what, &t.code, now, |code| check::statements(&c.defs, code, &modules));
    }
    Ok(())
}

#[cfg(debug_assertions)]
/// Notes where the core `now` the judgement writes of `what` is not `was`, or is wrong by `check`.
fn compare(what: &dyn std::ops::Fn() -> String, was: &Code, now: Result<Code, String>, check: impl FnOnce(&Code) -> Result<(), String>) {
    let found = now.and_then(|now| check(&now).map(|()| same::differ(was, &now)));
    match found {
        Err(e) => super::judge::note("core", &what(), &format!("error: {e}")),
        Ok(Some(d)) => super::judge::note("core", &what(), &d),
        Ok(None) => super::judge::note("same core", "", ""),
    }
}

#[cfg(debug_assertions)]
/// `verify` of the functions at `changed` and the top-level statements from `from` on that a session
/// read last, after those that left `before`.
pub(crate) fn verify_items(c: &super::program::Compiled, changed: &[usize], from: usize, before: &super::elab::TopNames) {
    let before = Left { vars: before.types.iter().map(|(n, t, _)| (*n, t.clone())).collect(), value: before.previous.clone() };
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
