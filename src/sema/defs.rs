//! Definitions: `(def ...)`, the functions they define, the types of their
//! parameters inferred from the body, and their calls with the arguments put in place.

use super::ast::{Fun, Holds, Pipe, Slot, WIDTH, pretty_at, show};
use super::elab::{Elab, Stages, list, seq_of};
use crate::parse::names::{get, step as resolve};

use super::infer::ParamUse;
use crate::parse::lexer::{Token, lex};
use crate::sym::{Full, Name, Sym};
use crate::parse::syntax::{DefItem, Head, Node, Syn};
use crate::types::tuples::fill;
use crate::types::{Param, Rep, Sig, Ty};
use crate::interp::vars::var_index;
use std::sync::Arc;

/// A function `(def (NAME PARAM ...) body)` defined in a program or a library.
#[derive(Debug, PartialEq)]
pub struct Def {
    pub name: Sym,
    /// The module it is defined in.
    pub module: Sym,
    /// The module of the text it is read in, which may define a function of another again: the one
    /// whose `@junction` and `@convert` definitions its sites choose from.
    pub(crate) text: Sym,
    /// The parameters written, the last parameter the body starts from aside, their types inferred
    /// from the body or written.
    pub params: Vec<crate::types::Param>,
    /// The body.
    pub body: std::sync::Arc<Pipe>,
    /// The body as a pipeline on the value it is given: without the last parameter it starts from
    /// where it reads it nowhere else, else `body`.
    pub pipeline: std::sync::Arc<Pipe>,
    /// `(def @inline ...)`: a call is expanded (`core`), its steps in the caller's sequence.
    pub inline: bool,
    /// The last parameter when it is the value the body starts from (`(def (f p g) g |> ...)`),
    /// bound to the step's value; `None` where the body runs on that value as it is (the last
    /// parameter left implicit) or reads none.
    pub last: Option<Sym>,
    /// The `@convert` what the body gives takes to be the result an earlier definition of the
    /// name gives.
    pub out: Option<Arc<super::ast::RoleCall>>,
    /// The signature, which the rest of what a call needs follows from.
    pub sig: Sig,
    /// The type of the step's value a call takes, by no parameter written; `None` for none.
    pub(crate) takes: Option<Ty>,
    /// The position in `Compiled::defs`, which a later definition of the name takes over; a call
    /// of one that is not `inline` runs the definition there when it runs.
    pub slot: Option<usize>,
    /// The types its head writes for its parameters, the last one last.
    pub written: Vec<Option<Ty>>,
    /// Declared for the calls of the bodies of a group read together, before their check: the
    /// types its head leaves open are the check's to give (`declared`).
    pub open: bool,
    /// Its constraints, which the source it is in settles.
    pub wheres: crate::types::traits::WhereCell,
    /// A method of an implementation, not a name of its module.
    pub method: bool,
    /// For a `@junction` or `@convert` one, its role and its signature inferred from its body.
    pub role: Option<RoleSig>,
    /// The types the check records on its body.
    pub(crate) recorded: super::infer::Recorded,
    /// What a function argument that is a call of it alone tells itself apart by (`fun::serial`).
    pub(crate) serial: crate::host::fun::Serial,
    pub(crate) count: crate::interp::live::Counted,
}

/// The role of an `@inline` def written `@junction` or `@convert`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Junction,
    Convert,
}

impl Role {
    pub fn attr(self) -> &'static str {
        match self {
            Role::Junction => "@junction",
            Role::Convert => "@convert",
        }
    }

    pub(crate) fn arity(self) -> usize {
        match self {
            Role::Junction => 2,
            Role::Convert => 1,
        }
    }

    /// The parameters it takes, for errors.
    pub(crate) fn shape(self) -> &'static str {
        match self {
            Role::Junction => {
                "a @junction def takes two parameters, the step, a function, and then the value \
                 that flows to it: (NAME step x)"
            }
            Role::Convert => "a @convert def takes one parameter, the value it converts: (NAME x)",
        }
    }
}

/// The role of a `@junction` or `@convert` def and the signature its body gives, checked as
/// that of a def that runs on its own with no data flow between its steps.
#[derive(Clone, Debug, PartialEq)]
pub struct RoleSig {
    pub role: Role,
    pub sig: Sig,
    pub wheres: crate::types::traits::WhereCell,
    /// The item as written, on one line: the body read prints `(step x)` as `x |> step`, which
    /// a junction body cannot have.
    pub text: Arc<str>,
    /// The function its body is, checked on its own, which a run calls where it is chosen.
    pub run: Arc<Def>,
    /// Its calls need implementations, which its constraints may then hold.
    pub needs: bool,
    /// How a run calls it where its constraints need no dictionaries, made once.
    pub shared: Shared,
}

/// A `RoleSig::shared`, which comparisons and copies of the definition do not look at; weak,
/// since the call holds the definition.
#[derive(Debug, Default)]
pub struct Shared(pub std::sync::Mutex<std::sync::Weak<super::ast::RoleCall>>);

impl Clone for Shared {
    fn clone(&self) -> Shared {
        Shared(std::sync::Mutex::new(self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()))
    }
}

impl PartialEq for Shared {
    fn eq(&self, _: &Shared) -> bool {
        true
    }
}

impl RoleSig {
    /// The types it is chosen by: the value that flows and the step for a `@junction`, the type
    /// it converts from and the one it gives for a `@convert`.
    pub(crate) fn pattern(&self) -> (Ty, Ty) {
        let from = self.sig.last.as_ref().map_or(Ty::Nothing, |p| p.ty.clone());
        match self.role {
            Role::Junction => (from, self.sig.params.first().map_or(Ty::Nothing, |p| p.ty.clone())),
            Role::Convert => (from, self.sig.result.clone()),
        }
    }

    pub(crate) fn sig(&self) -> Sig {
        Sig { wheres: self.wheres.get(), ..self.sig.clone() }
    }
}

impl Def {
    /// The function the definition item `d` defines with the body `body` at `slot`.
    pub fn of(d: &Definition, body: Arc<Pipe>, slot: Option<usize>) -> Def {
        let inline = d.kind == DefKind::Inline;
        let pipeline = without_last(d.last, &body).unwrap_or_else(|| body.clone());
        let sig = make_sig(d);
        let takes = sig.last.as_ref().filter(|_| sig.params.len() == d.params.len()).map(|p| p.ty.clone());
        Def {
            name: d.name, module: d.module, text: crate::parse::names::own(), params: d.params.clone(), body,
            pipeline, inline, last: d.last, out: d.out.clone(),
            sig: Sig { settles: crate::types::Settles(Some(d.wheres.clone())), ..sig }, takes, slot, written: d.written.clone(),
            open: false, wheres: d.wheres.clone(), method: false, role: d.role.clone(), recorded: d.recorded.clone(),
            serial: crate::host::fun::Serial::new(), count: crate::interp::live::Counted::new(crate::interp::live::Kind::Def),
        }
    }

    /// The place of the function `name` of `module` kept in the program until its definition
    /// is read.
    pub fn placeholder(name: Sym, module: Sym) -> Def {
        let body = Arc::new(super::ast::given_value());
        let sig = Sig { name, module, params: Vec::new(), last: None, result: Ty::Nothing, pure: false, doc: crate::types::no_doc(), wheres: Vec::new(), settles: Default::default(), op: None };
        Def {
            name, module, text: module, params: Vec::new(), body: body.clone(),
            pipeline: body, inline: false, last: None,
            out: None, sig, takes: None, slot: None, written: Vec::new(), open: false,
            wheres: Default::default(), method: false, role: None, recorded: Default::default(),
            serial: crate::host::fun::Serial::new(), count: crate::interp::live::Counted::new(crate::interp::live::Kind::Def),
        }
    }

    /// The same function with its body as `settled` puts it.
    pub(crate) fn settled(&self, settled: &Settled) -> Result<Def, String> {
        let body = Arc::new(settled.pipe(&self.body)?);
        let pipeline = without_last(self.last, &body).unwrap_or_else(|| body.clone());
        Ok(Def {
            name: self.name, module: self.module, text: self.text, params: self.params.clone(), body,
            pipeline, inline: self.inline, last: self.last, out: self.out.clone(), sig: self.sig.clone(), takes: self.takes.clone(), slot: self.slot,
            written: self.written.clone(), open: false, wheres: self.wheres.clone(),
            method: self.method, role: self.role.clone(), recorded: self.recorded.clone(),
            serial: crate::host::fun::Serial::new(), count: crate::interp::live::Counted::new(crate::interp::live::Kind::Def),
        })
    }

    /// `MODULE.NAME`.
    pub fn full(&self) -> Full {
        Full::new(self.module, self.name)
    }

    /// Whether its full name is `f`.
    pub(crate) fn is_full(&self, f: Full) -> bool {
        self.module == f.module && self.name == f.name
    }

    /// The name as the parse under way writes it (`names::shown`).
    pub fn shown(&self) -> String {
        crate::parse::names::shown(self.module, self.name)
    }

    /// Whether a call takes the step's value, by no parameter written.
    pub fn step(&self) -> bool {
        self.takes.is_some()
    }

    /// The type of the tuple or the function value the body gives; `None` for a function that
    /// gives any other value.
    pub fn gives(&self) -> Option<&Ty> {
        Some(&self.sig.result).filter(|t| matches!(t, Ty::Tuple(_) | Ty::Fn(..)))
    }

    /// Whether the body of an `@inline` function runs no step of its own: it ends in a call of
    /// a `@pure` built-in that takes no function (`Pipe::picks`).
    pub fn picks(&self) -> bool {
        self.inline && self.gives().is_none() && self.body.picks()
    }

    /// The type of the step's value a call takes (`Ty::Nothing` for none).
    pub fn in_ty(&self) -> &Ty {
        self.takes.as_ref().unwrap_or(&crate::types::NOTHING)
    }

    /// The type of what a call gives.
    pub fn result(&self) -> &Ty {
        &self.sig.result
    }

    /// Whether a call runs the definition at `slot` when it runs, not the one it was read with.
    pub fn late(&self) -> bool {
        self.slot.is_some() && !self.inline
    }

    /// The variables bound when the body starts: the parameters and the last parameter.
    pub fn bound(&self) -> Vec<Sym> {
        self.params.iter().map(|p| p.name).chain(self.last).collect()
    }
}

/// The `Def` an `App` calls. The `App`'s arguments are one per parameter: a value evaluated
/// once at the call on the previous step's output, or a function.
#[derive(Debug)]
pub struct Call {
    pub def: std::sync::Arc<Def>,
    /// For a call of a polymorphic function, what the variables of its signature are there.
    pub types: super::ast::TyCell,
}

/// The `App` compares the arguments. A late call runs the definition at its place.
impl PartialEq for Call {
    fn eq(&self, o: &Call) -> bool {
        match self.def.late() && o.def.late() {
            true => self.def.slot == o.def.slot && self.def.name == o.def.name && self.def.module == o.def.module,
            false => self.def == o.def,
        }
    }
}

impl Call {
    pub fn new(def: &Arc<Def>) -> Call {
        Call { def: def.clone(), types: Default::default() }
    }

    /// The definition the call runs: the one at its place in `defs`.
    pub fn latest_def<'d>(&'d self, defs: &'d [Arc<Def>]) -> &'d Arc<Def> {
        match self.def.slot.filter(|_| !self.def.inline).and_then(|i| defs.get(i)) {
            Some(d) if d.name == self.def.name && d.module == self.def.module => d,
            _ => &self.def,
        }
    }

    /// The call of `def` without arguments.
    pub fn bare(def: &std::sync::Arc<Def>) -> Pipe {
        Pipe::App(Fun::Def(std::sync::Arc::new(Call::new(def))), Vec::new().into())
    }
}

/// What a name `(def ...)` defined stands for.
#[derive(Clone)]
pub struct Named {
    /// Defined by `(def (NAME ...) p)`: a function called as a run of its own.
    pub run: bool,
    /// The parameters, their types inferred from the body.
    pub params: Vec<Param>,
    /// The function `(def (NAME ...) p)` defines.
    pub def: Option<Arc<Def>>,
    /// The signature of the function.
    pub sig: Sig,
    /// The signature its arguments are read by: every parameter, then the last one.
    pub reading: Sig,
}

impl Named {
    /// What the name of the function `def` stands for, its parameters `params`.
    pub fn of(run: bool, params: Vec<Param>, def: Arc<Def>) -> Named {
        let sig = sig_of(&def);
        let mut reading = def_sig(def.name, &params);
        reading.module = def.module;
        Named { run, params, def: Some(def), sig, reading }
    }

    /// The call of the function without arguments.
    pub fn pipe(&self) -> Pipe {
        Call::bare(self.def.as_ref().expect("a function defined"))
    }
}

/// The functions `def` defined, by full name; a name written is looked up by what it stands
/// for (`names::resolve`). The `@junction` and `@convert` ones are apart, under no name a program
/// writes: they are not called by name.
#[derive(Clone, Default)]
pub struct Defs {
    named: crate::hash::FastMap<Full, Arc<Named>>,
    roles: crate::hash::FastMap<Full, Arc<Named>>,
    role_defs: Vec<Arc<Def>>,
}

impl Defs {
    /// The function the name `w` stands for.
    pub fn get(&self, w: Sym) -> Option<&Named> {
        self.named.get(&crate::parse::names::resolve(w)?).map(|n| &**n)
    }

    /// The names the functions defined are written by where they need no module.
    pub fn names(&self) -> impl Iterator<Item = Sym> + '_ {
        self.named.keys().filter(|f| crate::parse::names::resolve(f.name) == Some(**f)).map(|f| f.name)
    }

    /// Whether the name `w` stands for a function defined.
    pub fn contains_key(&self, w: Sym) -> bool {
        self.get(w).is_some()
    }

    /// The function of the full name `f`.
    pub fn get_full(&self, f: Full) -> Option<&Named> {
        self.named.get(&f).map(|n| &**n)
    }

    /// Defines the function of the full name `f`, in its module of the parse under way; a
    /// `@junction` or `@convert` one apart.
    pub fn insert(&mut self, f: Full, n: Named) {
        if let Some(d) = n.def.as_ref().filter(|d| d.role.is_some()) {
            self.role_defs.retain(|e| !e.is_full(f));
            self.role_defs.push(d.clone());
            self.roles.insert(f, Arc::new(n));
            return;
        }
        crate::parse::names::define(f.module, f.name);
        self.named.insert(f, Arc::new(n));
    }

    /// The `@junction` or `@convert` definition of the full name `f`.
    pub(crate) fn get_role(&self, f: Full) -> Option<&Named> {
        self.roles.get(&f).map(|n| &**n)
    }

    pub fn len(&self) -> usize {
        self.named.len() + self.roles.len()
    }

    /// The `@junction` and `@convert` definitions.
    pub(crate) fn roles(&self) -> impl Iterator<Item = &Arc<Def>> {
        self.role_defs.iter()
    }

}

impl std::ops::Index<Sym> for Defs {
    type Output = Named;

    /// The function the name `w` stands for, which must be defined.
    fn index(&self, w: Sym) -> &Named {
        self.get(w).unwrap_or_else(|| panic!("{w} is not defined"))
    }
}

/// The full name a definition of `w` defines (`names::defined`); for a `@junction` or `@convert`
/// one, which is no name of its module, also one of another module defined so before.
pub(crate) fn role_defined(w: Sym, role: bool, defs: &Defs) -> Result<Full, String> {
    match crate::parse::names::split_sym(w).filter(|_| role) {
        Some((m, n)) if defs.get_role(Full::new(m, n)).is_some() => Ok(Full::new(m, n)),
        _ => crate::parse::names::defined(w),
    }
}

/// How a definition item defines its name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefKind {
    /// `(def @inline (NAME) p)`: a call runs in the caller's run.
    Inline,
    /// `(def (NAME) p)`: a call is a run of its own.
    Run,
}

/// A definition item read by `parse_definition`.
pub struct Definition {
    pub name: Sym,
    pub module: Sym,
    pub kind: DefKind,
    pub params: Vec<Param>,
    pub pipe: Pipe,
    /// The last parameter when the body starts from it, not among `params`.
    pub last: Option<Sym>,
    /// A call takes the previous step's output.
    pub step: bool,
    /// The types of the value a call takes where `step`, and of the result.
    pub in_ty: Ty,
    pub result: Ty,
    /// The `@convert` what the body gives takes to be the result an earlier definition gives.
    pub out: Option<Arc<super::ast::RoleCall>>,
    /// Warnings of reading it.
    pub notes: Vec<String>,
    /// Its constraints, which the source it is in settles from `obs`, the needs of its calls,
    /// and those of the definition it replaces, with its signature.
    pub wheres: crate::types::traits::WhereCell,
    pub(crate) obs: Vec<crate::types::traits::Ob>,
    pub(crate) before: Option<(crate::types::traits::WhereCell, Sig)>,
    /// The types its head writes for its parameters.
    pub written: Vec<Option<Ty>>,
    /// For a `@junction` or `@convert` def, its role and signature, and what the calls in its
    /// body need of the implementations.
    pub role: Option<RoleSig>,
    pub(crate) role_obs: Vec<crate::types::traits::Ob>,
    /// The types the check records on its body.
    pub(crate) recorded: super::infer::Recorded,
    /// How it is written where its module declares it an operator; `None` for a `@junction` one,
    /// which no program writes.
    pub op: Option<crate::types::Operator>,
}

/// `body` without the last parameter `g` it starts from, where it reads it nowhere else.
fn without_last(g: Option<Sym>, body: &Pipe) -> Option<Arc<Pipe>> {
    let (g, Pipe::Seq(ps)) = (g?, body) else { return None };
    let rest = match ps.split_first() {
        Some((Pipe::Var(Slot::Local(n, Holds::Value)), rest)) if *n == g && !rest.iter().any(|q| names(q, g.into(), true)) => rest,
        _ => return None,
    };
    Some(Arc::new(match rest {
        [q] => q.clone(),
        rest => Pipe::Seq(ps.with_value(rest)),
    }))
}

/// The signature of the function `d` defined: its parameters and its last one (`g` where the
/// last parameter is implicit, none for a value the body gives without one), its result the type of
/// the value the body gives.
pub fn sig_of(d: &Def) -> Sig {
    let mut s = d.sig.clone();
    s.wheres = d.wheres.get();
    s
}

/// The comment written before a `def` (`:browse`, a session's `show`): its signature, after its
/// attribute where it has one; `full`: the name with its module.
pub fn sig_comment(d: &Def, full: bool) -> String {
    let (attr, s) = match &d.role {
        Some(r) => (r.role.attr(), r.sig()),
        None => (if d.inline { "@inline" } else { "" }, sig_of(d)),
    };
    let s = if full { s.full_written() } else { s.to_string() };
    format!("{attr} {s}").trim_start().to_string()
}

/// `(NAME PARAM ...)` of the `@inline` function `d`, each parameter with the type its head
/// writes.
fn written_head(d: &Def, name: String) -> String {
    let names = d.params.iter().map(|p| p.name.as_str()).chain(d.last.map(Sym::as_str));
    let params = names.zip(d.written.iter().chain(std::iter::repeat(&None))).map(|(n, t)| match t {
        Some(t) => format!("{n}:{t}"),
        None => n.to_string(),
    });
    let head = std::iter::once(name).chain(params).collect::<Vec<_>>().join(" ");
    format!("{}({head})", prefix_of(d))
}

/// `@prefix ` before the head of a function written before its operand.
fn prefix_of(d: &Def) -> &'static str {
    match d.sig.op {
        Some(crate::types::Operator::Prefix) => crate::parse::lexer::PREFIX,
        _ => "",
    }
}

/// `sig_of` without a copy.
pub fn sig_ref(d: &Def) -> &Sig {
    &d.sig
}

fn make_sig(d: &Definition) -> Sig {
    let mut sig = def_sig(d.name, &d.params);
    sig.module = d.module;
    sig.op = d.op;
    sig.result = d.result.clone();
    match &mut sig.last {
        Some(l) if d.step => (l.name, l.ty) = (d.last.unwrap_or(l.name), d.in_ty.clone()),
        last if d.op.is_some() => *last = None,
        last => *last = sig.params.pop(),
    }
    sig
}

/// The parameter of the function the `def` item `item` defines that is the value its body starts
/// from: the body starts with it alone and it is written of no type or of a value type. It is the
/// last parameter, which a call that leaves it out takes from the previous step's output, or for an
/// operator (`op`) either operand. It is read from how the head and the body are written, so every
/// call is read alike.
fn starts_from(item: &DefItem, op: bool) -> Option<Sym> {
    let h = &item.head;
    let [Syn { node: Node::Name(n), .. }] = &item.body.as_ref()?.stages[0].items[..] else { return None };
    let i = h.params.iter().position(|p| p == n)?;
    ((op || i + 1 == h.params.len()) && h.types[i].as_ref().is_none_or(Ty::is_argument)).then_some(*n)
}

/// The function the `def` item `item` of a group of functions that call each other declares
/// at `slot`, for the calls the group's bodies make before they are checked together (`open`):
/// its parameters of the types written, each other one a type variable the check of the group
/// gives a type; what it gives a type variable too, none where it has no body. Its last
/// parameter is what the body starts from where the body starts with it alone; the definition
/// read takes it so too. `implicit`: an `@inline` one whose body reads the value at the call.
pub(crate) fn declared(item: &DefItem, slot: usize, implicit: bool) -> Result<Def, String> {
    let h = &item.head;
    let mut next = 0;
    let mut unknown = || {
        next += 1;
        Ty::Var(next - 1)
    };
    let mut open = |t: &Option<Ty>| match t {
        Some(t) => t.map_vars(&mut |_| unknown()),
        None => unknown(),
    };
    let mut params: Vec<Param> = h.params.iter().zip(&h.types).map(|(n, t)| Param { name: *n, ty: open(t), rep: Rep::One, tail: false, literal: false, closure: false, mutable: false, rust: None }).collect();
    let (module, name) = crate::parse::names::split_sym(h.name).unwrap_or((crate::parse::names::own(), h.name));
    let op = operator(Full::new(module, name), h.params.len()).map_err(|e| format!("def {}: {e}", crate::parse::lexer::shown_head(&h.name, &h.params)))?;
    let last = params.pop_if(|_| op.is_none() && starts_from(item, false).is_some());
    let in_ty = match &last {
        Some(p) => p.ty.clone(),
        None if implicit => unknown(),
        None => params.last().map_or(Ty::Nothing, |p| p.ty.clone()),
    };
    let result = if item.body.is_none() { Ty::Nothing } else { unknown() };
    let d = Definition {
        name, module, kind: h.kind, params, pipe: super::ast::given_value(),
        step: last.is_some() || implicit, last: last.map(|p| p.name),
        in_ty: if item.body.is_none() { Ty::Nothing } else { in_ty }, result, out: None,
        notes: Vec::new(), written: h.types.clone(), wheres: Default::default(), obs: Vec::new(),
        before: None, role: None, role_obs: Vec::new(), recorded: Default::default(),
        op,
    };
    Ok(Def { open: true, ..Def::of(&d, Arc::new(super::ast::given_value()), Some(slot)) })
}

/// How the function `full`, defined with `n` parameters, is written as an operator: as its
/// module's declaration in effect here gives it (`builtins::operator`).
fn operator(full: Full, n: usize) -> Result<Option<crate::types::Operator>, String> {
    let sym = Sym::of(crate::parse::lexer::written_name(&full.name));
    let declared = |prefix| crate::parse::names::with(|s| s.declares(full.module, sym, prefix));
    crate::host::builtins::operator(&full.name, n, full.module, declared)
}

/// The error where `_` is read as a value.
pub(crate) const BLANK_READ: &str = "_ is a word of the language, which a pattern writes to bind nothing, and no value";

/// Whether `n` is a word a function, a parameter or a variable is never named by: one that
/// starts an item, `case`, `where` or `_`.
pub(crate) fn reserved(n: &str) -> bool {
    crate::parse::source::ITEM_WORDS.iter().any(|(w, _)| *w == n) || matches!(n, "case" | "where" | "_")
}

/// The definition item `s`, lexed as `toks` or here when `None`; the names of `defs` it uses
/// are added to `used`. A `def` may define a function `defs` has again; the caller checks the
/// signatures agree. `redefines`: a function of the name defined before is one whose types the
/// body must give, not one its head declared for the calls read before it.
pub(crate) fn definition(s: &str, toks: Option<&[Token<'_>]>, defs: &Defs, used: &mut Vec<Sym>, redefines: bool) -> Result<Definition, String> {
    let go = || {
        let lexed;
        let toks = match toks {
            Some(t) => t,
            None => {
                lexed = lex(s)?;
                &lexed
            }
        };
        let item = crate::parse::reader::definition(toks, s)?;
        elaborate(&item, s, toks, defs, used, redefines)
    };
    crate::parse::names::checked(go)
}

fn elaborate(
    item: &DefItem, s: &str, toks: &[Token<'_>], defs: &Defs, used: &mut Vec<Sym>, redefines: bool,
) -> Result<Definition, String> {
    let r = read(item, toks, s, defs, redefines)?;
    let check = || super::flow::check_defs(&[r.check()]);
    let types = super::select::scope(defs.roles(), check)?;
    let types = types.into_iter().next().expect("the types of the definition");
    let what = r.what.clone();
    let mut d = r.finish(types, used)?;
    if let Some(role) = item.head.role {
        let (r, obs) = role_sig(item, s, toks, defs, role, &what)?;
        (d.role, d.role_obs) = (Some(r), obs);
    }
    Ok(d)
}

/// The signature of the `@junction` or `@convert` def `item`, written `s` (`what` in errors):
/// its body read and checked once as that of a def that runs on its own, its steps without data
/// flow between them, and generalized; and what the calls in it need of the implementations.
fn role_sig(
    item: &DefItem, s: &str, toks: &[Token<'_>], defs: &Defs, role: Role, what: &str,
) -> Result<(RoleSig, Vec<crate::types::traits::Ob>), String> {
    let mut plain = item.clone();
    plain.head.kind = DefKind::Run;
    let r = read(&plain, toks, s, defs, false)?;
    let types = super::flow::check_defs(&[r.check()])?.pop().expect("the types of the definition");
    let d = r.finish(types, &mut Vec::new())?;
    let mut sig = make_sig(&d);
    sig.module = d.module;
    if let (Role::Junction, Some(p)) = (role, sig.params.first())
        && !matches!(p.ty, Ty::Fn(..))
    {
        let (n, t) = (&p.name, &p.ty);
        return Err(format!("{what}: its first parameter {n} is the step, a function; here {t}"));
    }
    if let (Role::Convert, Some(p)) = (role, &sig.last)
        && super::select::same_constructor(&p.ty, &sig.result)
    {
        return Err(format!("{what}: a value goes to a place of its own outermost type only as it is, so no @convert makes {} {}: write a def and call it", p.ty, sig.result));
    }
    let lines: Vec<&str> = s.lines().map(|l| crate::parse::lexer::code_part(l).trim()).filter(|l| !l.is_empty()).collect();
    let text = lines.join(" ").into();
    let mut d = d;
    let obs = std::mem::take(&mut d.obs);
    let body = Arc::new(std::mem::replace(&mut d.pipe, super::ast::given_value()));
    let run = Arc::new(Def::of(&d, body, None));
    let needs = !obs.is_empty();
    Ok((RoleSig { role, sig, wheres: d.wheres, text, run, needs, shared: Shared::default() }, obs))
}

/// The `def` item `s` of the method `sig` (its types those of the implementation's type) of the
/// implementation `inside`: the definition, and for each variable of its signature the one of
/// `sig` it stands for; the names of the functions it uses are added to `used`.
pub(crate) fn method_definition(s: &str, defs: &Defs, sig: &Sig, inside: &str, used: &mut Vec<Sym>) -> Result<(Definition, Vec<u32>), String> {
    let go = || {
        let toks = lex(s)?;
        let mut item = crate::parse::reader::definition(&toks, s)?;
        let h = &item.head;
        let head = crate::parse::lexer::shown_head(&h.name, &h.params);
        let what = format!("def {head} in {inside}");
        if h.kind != DefKind::Run {
            return Err(format!("{what}: the def of a method has no attributes"));
        }
        let want: Vec<Ty> = sig.params.iter().chain(&sig.last).map(|p| p.ty.clone()).collect();
        if h.params.len() != want.len() {
            let n = want.len();
            return Err(format!("{what}: {} takes {n} argument{}: {sig}", sig.name, if n == 1 { "" } else { "s" }));
        }
        for ((n, t), w) in h.params.iter().zip(&h.types).zip(&want) {
            if let Some(t) = t.as_ref().filter(|t| !t.written_for(w)) {
                return Err(format!("{what}: parameter {n}:{t} is {w} in {inside}"));
            }
        }
        item.head.types = want.iter().cloned().map(Some).collect();
        let mut r = read_as(&item, &toks, s, defs, false, Some(sig)).map_err(|e| e.replacen(&format!("def {head}"), &what, 1))?;
        r.what = what.clone();
        r.link = true;
        if sig.result != Ty::Nothing {
            r.result = Some(sig.result.clone());
        }
        let check = || super::flow::check_defs(&[r.check()]);
        let types = super::select::scope(defs.roles(), check)?;
        let types = types.into_iter().next().expect("the types of the definition");
        let mut others = types.params.iter();
        let got: Vec<Ty> = (0..want.len()).map(|i| if Some(i) == r.lead_at { types.last.clone() } else { others.next().cloned().unwrap_or(Ty::Nothing) }).collect();
        let mut vars: Vec<Option<u32>> = Vec::new();
        for (g, w) in got.iter().zip(&want).chain([(&types.result, &sig.result)]) {
            if !same_up_to_vars(w, g, &mut vars) {
                return Err(format!("{what}: the body of {} takes {g}, where {} in {inside} takes {w}", sig.name, sig.name));
            }
        }
        let vars = vars.into_iter().map(|v| v.unwrap_or(0)).collect();
        Ok((r.finish(types, used)?, vars))
    };
    crate::parse::names::checked(go)
}

/// Whether `got` is `want` with its variables renamed one to one: `vars[k]`, the variable of
/// `want` the variable `k` of `got` stands for.
pub(crate) fn same_up_to_vars(want: &Ty, got: &Ty, vars: &mut Vec<Option<u32>>) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| same_up_to_vars(want, got, vars));
    }
    match (want, got) {
        (Ty::Var(w), Ty::Var(g)) => {
            let i = *g as usize;
            if vars.len() <= i {
                vars.resize(i + 1, None);
            }
            match vars[i] {
                Some(v) => v == *w,
                None if vars.contains(&Some(*w)) => false,
                None => {
                    vars[i] = Some(*w);
                    true
                }
            }
        }
        (Ty::Returned(a), Ty::Returned(b)) => same_up_to_vars(a, b, vars),
        (Ty::Fn(a, b), Ty::Fn(c, d)) => same_up_to_vars(a, c, vars) && same_up_to_vars(b, d, vars),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| same_up_to_vars(x, y, vars)),
        (Ty::Foreign(e, xs), Ty::Foreign(f, ys)) => e == f && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| same_up_to_vars(x, y, vars)),
        (Ty::Sum(a), Ty::Sum(b)) | (Ty::Rec(a), Ty::Rec(b)) => a.same_def(b) && a.args.iter().zip(b.args.iter()).all(|(x, y)| same_up_to_vars(x, y, vars)),
        (a, b) => a == b,
    }
}

/// A definition item read, its types not yet checked (`flow::check_defs`).
pub(crate) struct Read<'a> {
    p: Elab<'a>,
    wheres: crate::types::traits::WhereCell,
    link: bool,
    what: String,
    full: Full,
    pub(crate) kind: DefKind,
    pipe: Pipe,
    holes: Vec<Sym>,
    last: Option<Sym>,
    pub(crate) step: bool,
    notes: Vec<String>,
    names: Vec<Sym>,
    seeds: Vec<Option<Ty>>,
    lead_at: Option<usize>,
    before: Option<Arc<Def>>,
    in_seed: Option<Ty>,
    silent: bool,
    result: Option<Ty>,
    written: Vec<Option<Ty>>,
    op: Option<crate::types::Operator>,
}

/// Reads the definition item `item` lexed as `toks` (`definition`), up to the check of its types.
pub(crate) fn read<'a>(item: &DefItem, toks: &'a [Token<'a>], s: &'a str, defs: &'a Defs, redefines: bool) -> Result<Read<'a>, String> {
    read_as(item, toks, s, defs, redefines, None)
}

/// `read`; for the `def` of the method `method` of an implementation, which is no name of its
/// module, without the checks of its name.
fn read_as<'a>(item: &DefItem, toks: &'a [Token<'a>], s: &'a str, defs: &'a Defs, redefines: bool, method: Option<&Sig>) -> Result<Read<'a>, String> {
    let Head { kind, name, params, types, .. } = &item.head;
    let (kind, name) = (*kind, *name);
    let head = crate::parse::lexer::shown_head(&name, params);
    let role = item.head.role;
    let what = match (role, kind) {
        (Some(r), _) => format!("def {} {head}", r.attr()),
        (None, DefKind::Inline) => format!("def @inline {head}"),
        (None, DefKind::Run) => format!("def {head}"),
    };
    let full = match method {
        Some(_) => Full::new(crate::parse::names::own(), name),
        None => role_defined(name, role.is_some(), defs).map_err(|e| format!("{what}: {e}"))?,
    };
    // A @junction or @convert def is under no name a program writes, so no other name is taken.
    let named = method.is_none() && role.is_none();
    let function = crate::host::builtins::get(full).filter(|_| named);
    if let Some(b) = crate::types::traits::method(full).filter(|_| named) {
        let tr = b.sig.wheres.first().map(|(_, t)| t.name).unwrap_or_default();
        return Err(format!("{what}: {} is a method of {tr}; impls give it, not a definition", b.name));
    }
    if let Some(b) = crate::types::sums::ctor_of(full).filter(|_| named) {
        let alias = crate::parse::names::with(|s| s.tags.get(&full).map(|(a, _)| a.name.as_str())).unwrap_or_default();
        return Err(format!("{what}: {} is defined in module {} as a tag of {alias} and as a def", b.name, b.module));
    }
    let op = match method {
        Some(m) => m.op,
        // A @junction def needs the declaration but is called by no name, so it is no operator.
        None => operator(full, params.len()).map_err(|e| format!("{what}: {e}"))?.filter(|_| role.is_none()),
    };
    if reserved(&name) {
        return Err(format!("{what}: {name} is a word of the language"));
    }
    if function.is_some() {
        return Err(format!("{what}: {full} is a built-in function"));
    }
    if crate::interp::vars::position(full).is_some_and(crate::interp::vars::is_defined) {
        return Err(format!("{what}: the name of a variable"));
    }
    let had = match role {
        Some(_) => defs.get_role(full),
        None => defs.get_full(full),
    };
    match had {
        Some(d)
            if d.run != (kind == DefKind::Run && role.is_none())
                || d.def.as_ref().is_some_and(|f| f.role.as_ref().map(|r| r.role) != role) =>
        {
            let had = match (d.run, d.def.as_ref().and_then(|f| f.role.as_ref())) {
                (true, _) => "that runs on its own",
                (false, Some(r)) => r.role.attr(),
                (false, None) => "@inline",
            };
            return Err(format!(
                "{what}: {name} is already defined as a function {had}; a later definition \
                 replaces it only with the same attributes"
            ));
        }
        _ => {}
    }
    for (i, n) in params.iter().enumerate() {
        if n.contains('.') {
            return Err(format!("{what}: a local name has no '.': {n}"));
        }
        let taken = var_index(*n).is_some() || get(*n).is_some() || resolve(*n).is_some() || defs.contains_key(*n) || *n == name;
        if reserved(n) {
            return Err(format!("{what}: parameter {n} is a word of the language"));
        }
        if taken {
            return Err(format!("{what}: parameter {n} is the name of a variable, function or definition"));
        }
        if *n == name || params[..i].contains(n) {
            return Err(format!("{what}: parameter {n} is written twice"));
        }
    }
    let mut p = Elab::new(toks, s, defs);
    if let Some(b) = &item.body {
        b.assigned(&mut p.assigned);
    }
    p.params = params.iter().zip(types).map(|(name, ty)| ParamUse { name: *name, annotated: ty.is_some(), ty: ty.clone(), uses: 0, function: false }).collect();
    // The body of a function that runs on its own starts with no previous step's output; an
    // `@inline` one runs in the caller's sequence on its output.
    let inline = kind == DefKind::Inline;
    (p.has_previous, p.at_call) = (inline, inline);
    p.body = !inline;
    let read = (|| -> Result<_, String> {
        let Some(body) = &item.body else { return Ok((Pipe::Seq([].into()), None)) };
        let ss = Stages::of(body);
        let lead = starts_from(item, op.is_some());
        let pipe = match lead {
            Some(g) => {
                p.count_param(g);
                let first = vec![list(g.into())];
                let stages = if ss.len() == 1 { first } else { p.stages(ss.from(1), first)? };
                seq_of(stages)
            }
            None => seq_of(p.stages(ss, Vec::new())?),
        };
        Ok((pipe.placed(p.pipeline_at(body)), lead))
    })();
    let (pipe, lead) = read?;
    // A body whose steps give no value, or none, makes a function without a result.
    let silent = crate::interp::eval::step_kind(&pipe) == crate::interp::eval::StepKind::Nothing;
    let holes = std::mem::take(&mut p.holes);
    let last = lead.filter(|_| op.is_none());
    let step = last.is_some() || inline && super::check::body_reads(&pipe, op.is_some());
    let (mut read_names, mut read_params) = (Vec::new(), Vec::new());
    crate::interp::eval::reads(&pipe, &mut read_names, &mut read_params);
    let notes: Vec<String> = p.params.iter().enumerate().filter(|(i, u)| !read_params.contains(i) && !read_names.contains(&Name::from(u.name)) && lead != Some(u.name)).map(|(_, u)| format!("{what}: parameter {} is never used in the body", u.name)).collect();
    let names: Vec<Sym> = p.params.iter().map(|u| u.name).collect();
    let mut seeds: Vec<Option<Ty>> = p.params.iter().map(ParamUse::seed).collect();
    let lead_at = last.as_ref().map(|_| names.len() - 1);
    let before = match item.head.role {
        Some(_) => defs.get_role(full),
        None => defs.get_full(full),
    };
    let before = before.filter(|_| redefines && !inline).and_then(|d| d.def.clone());
    // A definition again takes its last parameter as the earlier one does.
    if let (Some(i), Some(t)) = (lead_at, before.as_ref().map(|d| d.in_ty()).filter(|t| **t != Ty::Nothing))
    {
        seeds[i] = match &seeds[i] {
            None => Some(t.clone()),
            Some(s) if s.has_holes() => super::flow::meet(s, t).or_else(|| seeds[i].clone()),
            s => s.clone(),
        };
    }
    let in_seed = match !step {
        true => Some(Ty::Nothing),
        false => before.as_ref().map(|d| d.in_ty().clone()).filter(|t| *t != Ty::Nothing).or_else(|| p.params.last().and_then(|u| u.ty.clone()).filter(|t| last.is_some() && t.is_argument())),
    };
    let result = match silent {
        true => Some(Ty::Nothing),
        false => before.as_ref().map(|d| d.result().clone()),
    };
    let written = types.clone();
    Ok(Read { wheres: Default::default(), link: false, written, p, what, full, kind, pipe, holes, last, step, notes, names, seeds, lead_at, before, in_seed, silent, result, op })
}

impl<'a> Read<'a> {
    /// What the check of the types takes.
    pub(crate) fn check(&self) -> super::flow::DefCheck<'_> {
        super::flow::DefCheck {
            wheres: &self.wheres, link: self.link, what: &self.what, full: self.full, infix: self.kind == DefKind::Inline && self.op.is_some(), silent: self.silent,
            names: &self.names, params: &self.seeds, lead: self.lead_at,
            last: self.in_seed.as_ref(), result: self.result.as_ref(), body: &self.pipe,
        }
    }

    /// The definition, its types `types` by the check; the names of the functions it uses are
    /// added to `used`.
    pub(crate) fn finish(self, types: super::flow::DefTypes, used: &mut Vec<Sym>) -> Result<Definition, String> {
    let Read { wheres, link: _, written, mut p, what, full, kind, mut pipe, holes, last, step, notes, names: _, seeds: _, lead_at, before, in_seed: _, silent: _, result: _, op } = self;
    let name = full.name;
    let mut others = types.params.into_iter();
    for (i, u) in p.params.iter_mut().enumerate() {
        u.ty = Some(match Some(i) == lead_at {
            true => types.last.clone(),
            false => others.next().expect("a type for each parameter"),
        });
    }
    if let Some(n) = holes.iter().find(|n| p.param(**n).is_none()) {
        return Err(format!("{what}: cannot infer the type of {n} in {name}: write {n}:TYPE"));
    }
    if !holes.is_empty() {
        pipe = fill(&pipe, &p.params);
    }
    check_tuple(&types.result)?;
    let mut params = std::mem::take(&mut p.params);
    if last.is_some() {
        params.pop();
    }
    let params: Vec<Param> = params.into_iter().map(|u| Param { name: u.name, ty: u.ty.expect("the check gives every parameter its type"), rep: Rep::One, tail: false, literal: false, closure: false, mutable: false, rust: None }).collect();
    let in_ty = if step { types.last } else { Ty::Nothing };
    used.extend(p.used);
    let (module, name) = (full.module, full.name);
    let result = types.result;
    // A definition again of a function whose body starts from its last parameter names it too.
    let (last, pipe) = match before.as_ref().and_then(|d| d.last) {
        Some(g) if last.is_none() && step && params.is_empty() => {
            let at = pipe.place();
            (Some(g), Pipe::Seq(super::ast::Placed::new(std::iter::once(list(g.into())).chain(pipe.into_steps()).collect(), at)))
        }
        _ => (last, pipe),
    };
    let before = before.map(|d| (d.wheres.clone(), sig_of(&d)));
    Ok(Definition {
        name, module, kind, params, pipe, last, step, in_ty, result, out: types.out,
        notes, written, wheres, obs: types.obs, before, role: None, role_obs: Vec::new(), recorded: types.recorded, op,
    })
    }
}

impl Definition {
    /// The same definition with its body as `settled` puts it.
    pub(crate) fn settled(mut self, settled: &Settled) -> Result<Definition, String> {
        self.pipe = settled.pipe(&self.pipe)?;
        Ok(self)
    }
}

/// An error for a tuple type with a position that holds no value a tuple holds.
fn check_tuple(t: &Ty) -> Result<(), String> {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| check_tuple(t));
    }
    match t.positions() {
        Some(ts) => {
            ts.iter().try_for_each(check_tuple)?;
            Ty::tuple(ts.to_vec()).map(|_| ())
        }
        None => Ok(()),
    }
}

/// The signature of a function `(def (NAME PARAM ...) p)` before its body is checked: its
/// parameters, then a value it takes, the types of that value and the result left open.
pub fn def_sig(name: Sym, params: &[Param]) -> Sig {
    Sig {
        name,
        module: Sym::EMPTY,
        params: params.to_vec(),
        last: Some(Param { name: Sym::G, ty: Ty::Var(0), rep: Rep::One, tail: false, literal: false, closure: false, mutable: false, rust: None }),
        result: Ty::Var(1),
        pure: false,
        doc: crate::types::no_doc(),
        wheres: Vec::new(),
        settles: Default::default(),
        op: None,
    }
}

fn def_head(d: &Def) -> String {
    if d.inline {
        let attr = d.role.as_ref().map_or("@inline", |r| r.role.attr());
        let name = crate::parse::names::shown_defined(d.module, d.name);
        return format!("{attr} {}", written_head(d, name));
    }
    // A type with `_` is as the head writes it, which its body is read by; another with variables
    // is not written, and the body gives it again.
    let types = d.params.iter().map(|p| (p.name, &p.ty)).chain(d.last.map(|g| (g, d.in_ty())));
    let params = types.enumerate().map(|(i, (n, t))| match d.written.get(i) {
        Some(Some(w)) if w.has_holes() => format!("{n}:{w}"),
        _ if t.has_vars() => n.to_string(),
        _ => format!("{n}:{t}"),
    });
    let head = std::iter::once(crate::parse::names::shown_defined(d.module, d.name)).chain(params).collect::<Vec<_>>().join(" ");
    format!("{}({head})", prefix_of(d))
}

/// `(def (NAME PARAM ...) body)` on one line.
pub fn show_def(d: &Def) -> String {
    if let Some(r) = &d.role {
        return r.text.to_string();
    }
    match &*d.body {
        Pipe::Seq(ps) if ps.is_empty() => format!("(def {})", def_head(d)),
        body => format!("(def {} {})", def_head(d), show(body)),
    }
}

/// `show_def` over several lines when it is wider than `WIDTH`.
pub fn pretty_def(d: &Def) -> String {
    let one = show_def(d);
    if one.len() <= WIDTH || d.role.is_some() {
        return one;
    }
    format!("(def {}\n  {})", def_head(d), pretty_at(&d.body, 2))
}

/// `p` with the local variables of `names` renamed, each to the name beside it, the cells of its
/// nodes shared.
pub(crate) fn renamed(p: &Pipe, names: Vec<(Name, Name)>) -> Result<Pipe, String> {
    if names.is_empty() {
        return Ok(p.clone());
    }
    Subst { names, touches: Default::default(), copies: Default::default() }.pipe(p)
}

/// `renamed`: what it found of each node readings share (`Pipe::shared`), found once. Each holds
/// its node, so no other takes its address meanwhile.
struct Subst {
    names: Vec<(Name, Name)>,
    touches: std::cell::RefCell<crate::hash::FastMap<usize, (Pipe, bool)>>,
    copies: std::cell::RefCell<crate::hash::FastMap<usize, (Pipe, Pipe)>>,
}

impl Subst {
    fn renamed(&self, n: Name) -> Option<Name> {
        self.names.iter().find(|(p, _)| *p == n).map(|(_, a)| *a)
    }

    fn name(&self, n: Name) -> Name {
        self.renamed(n).unwrap_or(n)
    }

    fn slot(&self, x: &Slot) -> Slot {
        match x {
            Slot::Local(n, h) => Slot::Local(self.name(*n), h.clone()),
            Slot::Param(i, n, c) => Slot::Param(*i, self.name(*n), c.clone()),
            x => x.clone(),
        }
    }

    /// Whether `p` has one of the names.
    fn touches(&self, p: &Pipe) -> bool {
        let Some(k) = p.shared() else { return self.touches_node(p) };
        if let Some((_, b)) = self.touches.borrow().get(&k) {
            return *b;
        }
        let b = self.touches_node(p);
        self.touches.borrow_mut().insert(k, (p.clone(), b));
        b
    }

    fn touches_node(&self, p: &Pipe) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.touches_node(p));
        }
        let one = |q: &Pipe| self.touches(q);
        let named = |x: &Slot| matches!(x, Slot::Local(n, _) | Slot::Param(_, n, _) if self.renamed(*n).is_some());
        match p {
            Pipe::Name(n) => self.renamed(*n).is_some(),
            Pipe::Var(x) => named(x),
            Pipe::App(_, ps) => ps.iter().any(one),
            Pipe::Seq(ps) => ps.iter().any(one),
            Pipe::Tuple(ps, _) => ps.iter().any(|(q, _)| one(q)),
            Pipe::Unpack(slots, q, _) => slots.iter().any(named) || one(q),
            Pipe::Bind(x, q, ..) => named(x) || one(q),
            Pipe::FnValue(q) => one(q),
            Pipe::Apply(a) => match &a.head {
                super::ast::Head::Call { call, written, .. } => one(call) || one(written),
                super::ast::Head::Value(h, args) => one(h) || args.iter().any(|(q, _)| one(q)),
            },
            Pipe::Choice(c) => c.readings.iter().flatten().any(one),
            Pipe::Lit(_) => false,
        }
    }

    fn pipe(&self, p: &Pipe) -> Result<Pipe, String> {
        let Some(k) = p.shared() else { return self.pipe_node(p) };
        if let Some((_, q)) = self.copies.borrow().get(&k) {
            return Ok(q.clone());
        }
        let q = self.pipe_node(p)?;
        self.copies.borrow_mut().insert(k, (p.clone(), q.clone()));
        Ok(q)
    }

    fn pipe_node(&self, p: &Pipe) -> Result<Pipe, String> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.pipe_node(p));
        }
        if !self.touches(p) {
            return Ok(p.clone());
        }
        let all = |ps: &[Pipe]| ps.iter().map(|q| self.pipe(q)).collect::<Result<Vec<_>, String>>();
        Ok(match p {
            Pipe::Name(n) => Pipe::Name(self.name(*n)),
            Pipe::Var(x) => Pipe::Var(self.slot(x)),
            Pipe::App(f, args) => Pipe::App(f.clone(), super::ast::Args::with_cell(all(args)?, args.cell.clone()).placed(args.at.clone())),
            Pipe::Seq(ps) => Pipe::Seq(ps.with_value(all(ps)?)),
            Pipe::Tuple(ps, cell) => Pipe::Tuple(ps.with_value(ps.iter().map(|(q, t)| Ok((self.pipe(q)?, t.clone()))).collect::<Result<Vec<_>, String>>()?), cell.clone()),
            Pipe::Unpack(slots, q, w) => Pipe::Unpack(slots.iter().map(|x| self.slot(x)).collect(), q.with_value(self.pipe(q)?), w.clone()),
            Pipe::Bind(x, q, c, w) => Pipe::Bind(self.slot(x), q.with_value(self.pipe(q)?), c.clone(), w.clone()),
            Pipe::FnValue(q) => Pipe::FnValue(Arc::new(self.pipe(q)?)),
            Pipe::Choice(c) => match c.pick() {
                Some(k) => self.pipe(&c.steps(k)?)?,
                None => {
                    let readings = c.readings.iter().map(|r| match r {
                        Ok(q) => self.pipe(q).map(Ok),
                        Err(e) => Ok(Err(e.clone())),
                    });
                    Pipe::Choice(Arc::new(super::ast::Choice { on: c.on, readings: readings.collect::<Result<_, String>>()?, picked: c.picked.clone() }))
                }
            },
            Pipe::Apply(a) => Pipe::Apply(Arc::new(a.map(|q| self.pipe(q))?)),
            Pipe::Lit(_) => p.clone(),
        })
    }
}

/// What a body read in a group of functions that call each other runs once the group is
/// checked: each `ast::Choice` its reading the check picked, or for one no check picked the
/// reading the types of the function as defined pick; each call of a function of the group (`Def::open`) a call of
/// `real` at its place, each `@inline` function of the group one of `inline`.
pub(crate) struct Settled<'s> {
    pub(crate) real: &'s [Arc<Def>],
    pub(crate) inline: &'s [Arc<Def>],
}

impl Settled<'_> {
    fn def(&self, d: &Def) -> Option<&Arc<Def>> {
        match d.open {
            true if !d.inline => self.real.iter().find(|r| r.slot == d.slot),
            _ => self.inline.iter().rfind(|r| r.module == d.module && r.name == d.name),
        }
    }

    pub(crate) fn pipe(&self, p: &Pipe) -> Result<Pipe, String> {
        Ok(self.changed(p)?.unwrap_or_else(|| p.clone()))
    }

    /// `pipe` of each of `ps`, the steps of a sequence where `seq`; `None` where each is as it is.
    fn list(&self, ps: &[Pipe], seq: bool) -> Result<Option<Vec<Pipe>>, String> {
        let mut out: Option<Vec<Pipe>> = None;
        for (i, q) in ps.iter().enumerate() {
            if seq
                && let (Pipe::Choice(c), Some(Pipe::App(Fun::Def(f), _))) = (q, i.checked_sub(1).map(|j| &ps[j]))
                && c.pick().is_none()
                && f.def.open
            {
                let gives = self.def(&f.def).is_none_or(|d| !d.sig.gives_nothing());
                c.picked.set_pick(if gives { super::ast::Choice::PREVIOUS } else { super::ast::Choice::NO_PREVIOUS });
            }
            match (self.changed(q)?, &mut out) {
                (Some(n), Some(o)) => o.push(n),
                (Some(n), None) => {
                    let mut o = Vec::with_capacity(ps.len());
                    o.extend_from_slice(&ps[..i]);
                    o.push(n);
                    out = Some(o);
                }
                (None, Some(o)) => o.push(q.clone()),
                (None, None) => {}
            }
        }
        Ok(out)
    }

    /// `pipe` of `p`; `None` where it is `p` as it is, which then keeps its nodes.
    fn changed(&self, p: &Pipe) -> Result<Option<Pipe>, String> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.changed(p));
        }
        let all = |ps: &[Pipe]| ps.iter().map(|q| self.pipe(q)).collect::<Result<Vec<_>, String>>();
        Ok(Some(match p {
            Pipe::Choice(c) => self.pipe(&c.steps(c.pick().unwrap_or(c.default()))?)?,
            Pipe::Seq(ps) => return Ok(self.list(ps, true)?.map(|v| Pipe::Seq(ps.with_value(v)))),
            Pipe::App(Fun::Def(c), args) => {
                let real = self.def(&c.def);
                let args = match real.filter(|_| c.def.open) {
                    Some(d) => {
                        let types: Vec<&Ty> = d.params.iter().map(|p| &p.ty).chain(d.sig.last.iter().map(|l| &l.ty)).collect();
                        args.iter().enumerate().map(|(i, a)| match types.get(i) {
                            Some(t) => self.arg(a, t),
                            None => self.pipe(a),
                        }).collect::<Result<Vec<_>, String>>()?
                    }
                    None => all(args)?,
                };
                let call = match real {
                    Some(d) => Call::new(d),
                    None => Call { def: c.def.clone(), types: c.types.clone() },
                };
                Pipe::App(Fun::Def(Arc::new(call)), super::ast::Args::with_cell(args, args_cell(p)).placed(p.place()))
            }
            Pipe::App(f, args) => return Ok(self.list(args, false)?.map(|v| Pipe::App(f.clone(), args.with_list(v)))),
            Pipe::Tuple(ps, cell) => {
                let new = ps.iter().map(|(q, _)| self.changed(q)).collect::<Result<Vec<_>, String>>()?;
                if new.iter().all(Option::is_none) {
                    return Ok(None);
                }
                let out: Vec<(Pipe, Ty)> = ps.iter().zip(new).map(|((q, t), n)| (n.unwrap_or_else(|| q.clone()), t.clone())).collect();
                Pipe::Tuple(ps.with_value(out), cell.clone())
            }
            Pipe::Unpack(slots, q, w) => return Ok(self.changed(q)?.map(|n| Pipe::Unpack(slots.clone(), q.with_value(n), w.clone()))),
            Pipe::Bind(x, q, c, w) => return Ok(self.changed(q)?.map(|n| Pipe::Bind(x.clone(), q.with_value(n), c.clone(), w.clone()))),
            Pipe::FnValue(q) => return Ok(self.changed(q)?.map(|n| Pipe::FnValue(Arc::new(n)))),
            Pipe::Apply(a) => Pipe::Apply(Arc::new(a.map(|q| self.pipe(q))?)),
            Pipe::Lit(_) | Pipe::Name(_) | Pipe::Var(_) => return Ok(None),
        }))
    }

    /// The argument `a` of a call of a function of the group for its parameter of type `t`,
    /// each reading (`ast::Choice`) the one the check picked, or else the one `t` picks; in a
    /// tuple written out, each position's by the type of that position.
    fn arg(&self, a: &Pipe, t: &Ty) -> Result<Pipe, String> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.arg(a, t));
        }
        // A parameter read as a value before the check gave it a function type is that function.
        let named = |c: &super::ast::Choice| matches!(c.reading(super::ast::Choice::VALUE), Ok(Pipe::Var(Slot::Local(_, Holds::Value))));
        let pick = |c: &super::ast::Choice, t: Option<&Ty>| match (c.pick(), t) {
            (Some(super::ast::Choice::VALUE), Some(t @ Ty::Fn(..))) if named(c) => super::elab::reading_of(t),
            (Some(k), _) => k,
            (None, t) => t.map_or(c.default(), super::elab::reading_of),
        };
        let (ps, cell) = match a {
            Pipe::Choice(c) if c.on == super::ast::On::Arg => return self.arg(c.reading(pick(c, Some(t)))?, t),
            Pipe::Tuple(ps, cell) => (ps, cell.clone()),
            a => return self.pipe(a),
        };
        let ts = t.positions();
        let mut out = Vec::with_capacity(ps.len());
        for (i, (q, held)) in ps.iter().enumerate() {
            let w = ts.and_then(|ts| ts.get(i));
            out.push(match (q, w) {
                (Pipe::Choice(c), _) => match (pick(c, w), w) {
                    (super::ast::Choice::VALUE, _) => (self.pipe(c.reading(super::ast::Choice::VALUE)?)?, held.clone()),
                    (k, Some(w)) => (self.pipe(c.reading(k)?)?, w.clone()),
                    (_, None) => return Err(format!("internal error: position {i} of {} is read as a function of no type", super::ast::show(a))),
                },
                (Pipe::Tuple(..), Some(w)) => (self.arg(q, w)?, held.clone()),
                _ => (self.pipe(q)?, held.clone()),
            });
        }
        Ok(Pipe::Tuple(ps.with_value(out), cell))
    }
}

fn args_cell(p: &Pipe) -> super::ast::Cell {
    match p {
        Pipe::App(_, args) => args.cell.clone(),
        _ => unreachable!("an application"),
    }
}

/// Whether `p` names the local variable `n`: reads it (`reads`), or else only binds it.
fn names(p: &Pipe, n: Name, reads: bool) -> bool {
    let named = |m: &Name| *m == n;
    any(p, false, &mut |q| match q {
        Pipe::Bind(Slot::Local(m, _), ..) => named(m),
        Pipe::Name(m) => n == *m,
        Pipe::Unpack(slots, _, _) => slots.iter().any(|x| matches!(x, Slot::Local(m, _) if named(m))),
        Pipe::Var(Slot::Local(m, _)) => reads && named(m),
        _ => false,
    })
}

/// Whether `f` holds for `p` or a term inside it; with `bodies` also inside the bodies of the
/// `@inline` calls, which run in the same run.
pub(crate) fn any(p: &Pipe, bodies: bool, f: &mut dyn FnMut(&Pipe) -> bool) -> bool {
    any_in(p, bodies, f, &mut Default::default())
}

/// `any`, `seen` the shared nodes walked (`Pipe::shared`): one walked found nothing.
fn any_in(p: &Pipe, bodies: bool, f: &mut dyn FnMut(&Pipe) -> bool, seen: &mut rustc_hash::FxHashSet<usize>) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| any_in(p, bodies, f, seen));
    }
    if p.shared().is_some_and(|k| !seen.insert(k)) {
        return false;
    }
    if f(p) {
        return true;
    }
    match p {
        Pipe::App(fun, args) => {
            any_of(args.iter(), bodies, f, seen)
                || match fun {
                    Fun::Def(c) if bodies && c.def.inline => any_in(&c.def.body, bodies, f, seen),
                    _ => false,
                }
        }
        Pipe::Seq(ps) => any_of(ps.iter(), bodies, f, seen),
        Pipe::Tuple(ps, _) => any_of(ps.iter().map(|(q, _)| q), bodies, f, seen),
        Pipe::Bind(_, q, ..) | Pipe::Unpack(_, q, _) => any_in(q, bodies, f, seen),
        Pipe::FnValue(q) => any_in(q, bodies, f, seen),
        Pipe::Apply(a) => match &a.head {
            super::ast::Head::Call { call, .. } => any_in(call, bodies, f, seen),
            super::ast::Head::Value(h, args) => any_of(std::iter::once(h).chain(args.iter().map(|(q, _)| q)), bodies, f, seen),
        },
        Pipe::Choice(c) => any_of(c.readings.iter().flatten(), bodies, f, seen),
        Pipe::Lit(_) | Pipe::Name(_) | Pipe::Var(_) => false,
    }
}

fn any_of<'p>(mut ps: impl Iterator<Item = &'p Pipe>, bodies: bool, f: &mut dyn FnMut(&Pipe) -> bool, seen: &mut rustc_hash::FxHashSet<usize>) -> bool {
    ps.any(|q| any_in(q, bodies, f, seen))
}
