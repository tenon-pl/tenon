//! Reads tokens into the syntax tree (`syntax`): `a |> b` separates steps, items written side by
//! side in parentheses are a call, `,` separates the positions of a tuple, `NAME = VALUE`
//! assigns, and expressions bind tighter than the side by side items (`(any mul > 1)`).

use crate::error::CheckError;
use crate::sema::defs::{DefKind, Role};
use super::lexer::{self, NumForm, Spacing, Tok, Token, show_tok, sym_tok};
use crate::sym::{Full, Sym};
use crate::host::registry::{Git, GitRef};
use super::syntax::{Bound, DefItem, Head, Lhs, Node, OpPart, Pipeline, Stage, Syn, TypeToks};
use crate::types::{Elem, Ty};
use std::sync::Arc;

/// The error of `found` where `(a, b, ...) = ...` takes a name.
pub(crate) fn no_name(found: &str) -> String {
    format!("expected a name in (a, b, ...) = ..., found {found}")
}

pub(crate) const NO_ASSIGN: &str = "an assignment is a step; compare with ==";

/// Attributes, the path of `@rust PATH` and the pattern of `@written "PATTERN"` among them.
type WrittenAttrs = (Vec<Sym>, Option<Sym>, Option<String>);

struct Reader<'t> {
    toks: &'t [Token<'t>],
    /// The text `toks` are lexed from, which gives a type's text as written.
    src: &'t str,
    /// The text a message of a type read writes: the type's, or `src`.
    whole: &'t str,
    at: usize,
    /// Reading a pattern of a `case`, where `NAME:TYPE` binds a function variable.
    pattern: bool,
    /// What is left of the symbol run at `at` where a type took the start of it (`>` of `?>` in
    /// `<a: num?>`), and where in `src` it starts.
    rest: Option<(Tok<'t>, usize)>,
    /// The token the item before starts at, where the item read follows one in its step.
    loose: Option<usize>,
    /// `toks` and `src` where they are a registered source's, whose names are interned without a
    /// copy.
    statics: Option<(&'t [Token<'static>], &'static str)>,
    /// Where in `src` the token read or looked at last starts, where an error stops reading.
    seen: std::cell::Cell<usize>,
    /// Where the type of each parameter of the signature read last is written.
    types_at: Vec<super::source::Written>,
    /// `names_at` read from each token it was tried at: so each level of `(((a, b), c), d)` or of
    /// parentheses nested deep is tried once, not once more for each level around it.
    names_read: crate::hash::FastMap<usize, NamesRead>,
}

/// What `names_at` read from a token: where the names end and whether a type is written in them,
/// `None` where they are not names; and `seen` after it.
#[derive(Clone, Copy)]
struct NamesRead {
    names: Option<(usize, bool)>,
    seen: usize,
}

impl<'t> Reader<'t> {
    fn new(toks: &'t [Token<'t>], src: &'t str) -> Reader<'t> {
        Reader { toks, src, whole: src, at: 0, pattern: false, rest: None, loose: None, statics: None, seen: std::cell::Cell::new(0), types_at: Vec::new(), names_read: Default::default() }
    }

    fn of_static(toks: &'t [Token<'static>], src: &'static str) -> Reader<'t> {
        Reader { toks, src, whole: src, at: 0, pattern: false, rest: None, loose: None, statics: Some((toks, src)), seen: std::cell::Cell::new(0), types_at: Vec::new(), names_read: Default::default() }
    }

    fn tok(&self, i: usize) -> Option<&'t Tok<'t>> {
        self.toks.get(i).map(|t| &t.tok)
    }

    /// What `f` reads, its error about where reading stopped, the token read or looked at last,
    /// where it names no finer part.
    fn run<T>(mut self, f: impl FnOnce(&mut Reader<'t>) -> Result<T, CheckError>) -> Result<T, CheckError> {
        f(&mut self).map_err(|e| {
            let at = self.seen.get().min(self.src.len());
            e.at(Some(&super::source::written(&self.src[at..])))
        })
    }
}

/// What a type's names are read by: the names of the type variables of the declaration read,
/// and the alias whose body is read with its number of parameters, whose name refers to itself
/// (`recursive` set where it does).
#[derive(Default)]
pub(crate) struct TypeCx<'v> {
    pub(crate) vars: Option<&'v mut Vec<Sym>>,
    /// The type is of a name a program binds, which writes `_` for a part the check gives.
    pub(crate) holes: bool,
    /// The type definition whose body is read, and its number of parameters.
    pub(crate) this: Option<(Full, usize)>,
    pub(crate) recursive: bool,
    /// Where the body of `this` starts: the one place a sum `<...>` is written.
    pub(crate) sum_at: Option<usize>,
    /// The names written for what the tags of that sum carry.
    pub(crate) fields: Vec<(Sym, Vec<Sym>)>,
}

/// The type definition whose body is read where `w` names it: by its name, or with its module as
/// `names::by_tail` finds it.
fn this_named(cx: &TypeCx<'_>, w: &str) -> Option<Named> {
    let (this, n) = cx.this?;
    let named = match super::names::qualified(w) {
        None => this.name == w,
        Some((m, name)) => this.name == name && super::names::is_tail(&this.module, m) && (this.module == m || !super::names::types_at_here(Sym::of(m), this.name).iter().any(|o| *o == m)),
    };
    named.then_some(Named::This(n))
}

/// What a name in a type names besides a foreign type.
enum Named {
    /// The alias whose body is read, which has that many parameters.
    This(usize),
    Alias(Arc<crate::types::sums::Alias>),
    /// An alias of a registered source, named where its declarations are read: its full name,
    /// its parameters and its type.
    Declared(Full, Vec<Sym>, Ty),
}

/// The type `t` holds, its names read by `cx`, and whether it is a function in parentheses.
pub(crate) fn read_type(t: &TypeToks<'_>, cx: &mut TypeCx<'_>) -> Result<(Ty, bool), CheckError> {
    let mut r = Reader::new(t.toks, t.src);
    r.whole = t.text();
    r.seen.set(t.start);
    if let Some(Token { tok: Tok::Sym(s, sp), start, .. }) = t.toks.first()
        && t.start > *start as usize
    {
        r.rest = Some((sym_tok(&s[t.start - *start as usize..], Spacing { before: false, after: sp.after }), t.start));
    }
    if cx.this.is_some() {
        cx.sum_at = Some(r.pos());
    }
    r.run(|r| {
        let read = r.ty(Some(cx), "a type")?;
        let done = match &r.rest {
            Some((_, at)) => r.at + 1 == t.toks.len() && *at == t.end,
            None => r.at == t.toks.len() && t.toks.last().is_none_or(|l| l.end as usize <= t.end),
        };
        match done {
            true => Ok(read),
            false => {
                r.seen.set(t.start);
                Err(r.unknown_whole().into())
            }
        }
    })
}

/// The error of `_` in a type of an item that defines a type, a trait or a declared function.
const HOLE_DEFINES: &str = "_ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type";

/// The error of the type `w`, which names no type.
fn unknown(w: &str) -> String {
    format!("unknown type {w}; known: {}", crate::types::known_types())
}

/// Whether `w` is a type variable the item read has already written, which is its own there
/// whatever type that name names elsewhere.
fn own_var(cx: &TypeCx<'_>, w: &str) -> bool {
    cx.vars.as_ref().is_some_and(|v| v.iter().any(|v| *v == w))
}

/// The type variable the word `w` is where `cx` takes new ones.
fn word(cx: &mut TypeCx<'_>, w: &str) -> Result<Ty, CheckError> {
    if let Some(vars) = cx.vars.as_mut()
        && super::names::is_part(w)
    {
        let i = vars.iter().position(|v| *v == w).unwrap_or_else(|| {
            vars.push(Sym::of(w));
            vars.len() - 1
        });
        return Ok(Ty::Var(i as u32));
    }
    Err(unknown(w).into())
}

/// The pipeline `toks` hold, a top-level statement or the text of a pipeline, lexed from `src`.
pub(crate) fn statement<'t>(toks: &'t [Token<'t>], src: &'t str) -> Result<Pipeline<'t>, CheckError> {
    let r = Reader::new(toks, src);
    r.run(|r| {
        let p = r.pipeline()?;
        r.end()?;
        Ok(p)
    })
}

/// The right side of an assignment `toks` hold, lexed from `src`.
pub(crate) fn value<'t>(toks: &'t [Token<'t>], src: &'t str) -> Result<Syn<'t>, CheckError> {
    let r = Reader::new(toks, src);
    r.run(|r| {
        let e = r.rhs()?;
        if starts_item(r.peek()) && r.rest.is_none() {
            let at = r.at;
            r.loose = Some(last_operand(&e));
            if let Ok(x) = r.item()
                && let Node::Ops(parts) = &x.node
                && let Some(err) = loose_prefix(parts, &|at| item_text(toks, src, at))
            {
                return Err(err.into());
            }
            (r.at, r.rest) = (at, None);
        }
        r.end()?;
        Ok(e)
    })
}

/// The item `NAME:TYPE = VALUE` `toks` hold, lexed from `src`; `None` for any other, and for one
/// whose type is a function type.
pub(crate) fn typed_value<'t>(toks: &'t [Token<'t>], src: &'t str) -> Option<super::source::TopAssignment<'t>> {
    let mut r = Reader::new(toks, src);
    let Some(Tok::Name(name)) = r.tok(0) else { return None };
    r.bump();
    if !(r.typed_at(1) && r.type_sym(":")) {
        return None;
    }
    let start = r.pos();
    if let (Ty::Fn(..), _) = r.ty(None, "a type").ok()? {
        return None;
    }
    let ty = &src[start..r.end_pos()];
    r.expect(Tok::Assign, "=").ok()?;
    Some(super::source::TopAssignment { name, ty: Some(ty), value: src[r.end_pos()..].trim() })
}

/// The name of the item `NAME:TYPE = VALUE` `toks` hold, lexed from `src`; `None` for any other,
/// and for one of more steps.
pub(crate) fn typed_name(toks: &[Token<'_>], src: &str) -> Option<Sym> {
    let r = Reader::new(toks, src);
    if !matches!(r.tok(0), Some(Tok::Name(_))) || !r.typed_at(1) {
        return None;
    }
    match statement(toks, src).ok()?.single()?.node {
        Node::Assign(Lhs::Typed(name, _), _) => Some(name),
        _ => None,
    }
}

/// Where `parts` start with a prefix operator written after an operand of the same step with
/// white space before it only, and the operator is also infix here: the error that asks for the
/// infix call or parentheses, `a -b: write a - b or a (-b)`; `before` writes the item at a token.
pub(crate) fn loose_prefix(parts: &[OpPart<'_>], before: &dyn Fn(usize) -> String) -> Option<String> {
    let OpPart::Prefix { sym, loose: Some(b), .. } = parts.first()? else { return None };
    crate::parse::names::with(|s| s.fixity_here(*sym, false)).ok().flatten()?;
    let before = before(*b);
    let operand = parts.get(1).map_or_else(String::new, |p| match p {
        OpPart::Operand(x) => x.text(),
        _ => "...".into(),
    });
    Some(format!("{before} {sym}{operand}: write {before} {sym} {operand} or {before} ({sym}{operand})"))
}


/// The item that starts at the token `at` of `toks` (lexed from `src`) as an error writes it
/// (`Syn::text`).
pub(crate) fn item_text(toks: &[Token<'_>], src: &str, at: usize) -> String {
    let mut r = Reader::new(toks, src);
    r.at = at;
    r.item().map_or_else(|_| show_tok(r.tok(at)), |x| x.text())
}

/// The definition item `toks` hold, `s` its text.
pub(crate) fn definition<'t>(toks: &'t [Token<'t>], s: &'t str) -> Result<DefItem<'t>, CheckError> {
    let r = Reader::new(toks, s);
    r.run(|r| {
        let head = r.head(s, true)?;
        let body = match r.tok(r.at) {
            Some(Tok::Close) => None,
            _ => Some(r.pipeline()?),
        };
        r.expect(Tok::Close, ")")?;
        r.end()?;
        if let Some(role) = head.role {
            r.seen.set(0);
            let what = || format!("def {} {}", role.attr(), lexer::shown_head(&head.name, &head.params));
            if head.params.len() != role.arity() {
                return Err(CheckError::about(head.places.first(), format!("{}: {}", what(), role.shape())));
            }
            if body.is_none() {
                return Err(format!("{}: a {} def has a body, the value it gives", what(), role.attr()).into());
            }
        }
        Ok(DefItem { head, body, at: super::source::written(s) })
    })
}

/// The key of the function the operator `name` names written before its operand (`@prefix`).
fn prefixed_sym(name: Sym, what: &str) -> Result<Sym, CheckError> {
    match lexer::is_operator_name(&name) {
        true => Ok(lexer::prefix_sym(name)),
        false => Err(format!("{what} @prefix ({name} ...): only an operator's name is written before its operand").into()),
    }
}

/// The error of a def written with `@inline` and the attribute of `role`.
fn inline_role(role: Role) -> String {
    let a = role.attr();
    format!("def {a}: a {a} def is @inline already; write {a} alone, without @inline")
}

/// An `extern` declaration as written: its attributes, its name, each parameter's name, type
/// and whether it is written one or more times (`...`), the positions of the parameters written
/// `@tail`, and its result.
pub(crate) struct Extern {
    pub(crate) attrs: Vec<Sym>,
    /// The Rust path written after `@rust`.
    pub(crate) path: Option<Sym>,
    pub(crate) name: Sym,
    /// Each parameter's name, its type as written (empty for `@literal`) and whether it is
    /// written `...`.
    pub(crate) params: Vec<(Sym, Sym, bool)>,
    pub(crate) tails: Vec<usize>,
    /// The function parameters written `@closure`.
    pub(crate) closures: Vec<usize>,
    /// The value parameters written `@mut`.
    pub(crate) muts: Vec<usize>,
    /// The parameters written `@rust TYPE`, each with the Rust type.
    pub(crate) rusts: Vec<(usize, Sym)>,
    /// The parameters written `@literal NAME`, without a type, `@signed` or `@nonzero`.
    pub(crate) literals: Vec<(usize, crate::types::OfLiteral)>,
    pub(crate) result: Option<Sym>,
    /// The constraints after `where`: each type variable and the trait names it needs.
    pub(crate) wheres: Vec<(Sym, Vec<Sym>)>,
}

/// A method of a `trait` item as written, with the Rust name its `@rust NAME` gives.
pub(crate) struct MethodDecl {
    pub(crate) attrs: Vec<Sym>,
    pub(crate) rust: Option<Sym>,
    pub(crate) name: Sym,
    pub(crate) params: Vec<(Sym, Sym, bool)>,
    pub(crate) result: Option<Sym>,
    /// Where its name is written, the type of each parameter, and its result.
    pub(crate) name_at: super::source::Written,
    pub(crate) types_at: Vec<super::source::Written>,
    pub(crate) result_at: Option<super::source::Written>,
}

/// A `trait` item as written: its attributes, the Rust path of its `@rust PATH`, its name, its
/// parameters and its methods.
pub(crate) struct TraitDecl {
    pub(crate) attrs: Vec<Sym>,
    pub(crate) rust: Option<Sym>,
    pub(crate) name: Sym,
    pub(crate) params: Vec<Sym>,
    pub(crate) methods: Vec<MethodDecl>,
    /// Where its name is written, and its first attribute.
    pub(crate) name_at: super::source::Written,
    pub(crate) attr_at: Option<super::source::Written>,
}

/// The `trait` item `toks` hold, `(trait [@ATTR] (NAME a) METHOD ...)`, lexed from `src`.
pub(crate) fn trait_item(toks: &[Token<'_>], src: &str) -> Result<TraitDecl, CheckError> {
    Reader::new(toks, src).run(trait_of)
}

/// `trait_item` of a registered source's tokens.
pub(crate) fn trait_item_static(toks: &[Token<'static>], src: &'static str) -> Result<TraitDecl, CheckError> {
    Reader::of_static(toks, src).run(trait_of)
}

fn trait_of(r: &mut Reader<'_>) -> Result<TraitDecl, CheckError> {
    let bad = |r: &Reader| format!("expected (trait [@ATTR] (NAME a) (METHOD PARAM:TYPE ...) RESULT ...), found {}", r.found());
    if !matches!(r.next().as_deref(), Some(Tok::Open)) || !matches!(r.next().as_deref(), Some(Tok::Name(n)) if *n == "trait") {
        return Err(bad(r).into());
    }
    let attr_at = matches!(r.peek(), Some(Tok::At)).then(|| r.place_at(r.at));
    let (attrs, rust) = r.attrs()?;
    if !matches!(r.next().as_deref(), Some(Tok::Open)) {
        return Err(bad(r).into());
    }
    let name_at = r.place_at(r.at);
    let name = r.name_sym("a trait name after (trait (")?;
    let mut params = Vec::new();
    while !matches!(r.peek(), Some(Tok::Close)) {
        params.push(r.name_sym(|| format!("a parameter or ) in (trait ({name} ...)"))?);
    }
    r.bump();
    let mut methods = Vec::new();
    while !matches!(r.peek(), Some(Tok::Close)) {
        let (mut attrs, method_rust) = r.attrs()?;
        let name_at = r.place_at(r.at + 1);
        let (mut name, params, param_attrs, _) = r.signature("(trait")?;
        let types_at = std::mem::take(&mut r.types_at);
        if let Some(i) = attrs.iter().position(|a| *a == "prefix") {
            attrs.remove(i);
            name = prefixed_sym(name, "method")?;
        }
        if let Some((_, a)) = param_attrs.first() {
            return Err(format!("{name}: @{a}: the parameters of a method take no attributes").into());
        }
        let result_at = (!matches!(r.peek(), Some(Tok::Close | Tok::At) | None)).then(|| r.place_from(r.pos()));
        let result = match result_at {
            Some(_) => Some(r.type_sym_text()?),
            None => None,
        };
        methods.push(MethodDecl { attrs, rust: method_rust, name, params, result, name_at, types_at, result_at });
    }
    r.bump();
    r.end()?;
    if methods.is_empty() {
        return Err(format!("trait {name} has no methods: write (trait ({name} a) (METHOD PARAM:TYPE ...) RESULT)").into());
    }
    Ok(TraitDecl { attrs, rust, name, params, methods, name_at, attr_at })
}

/// The head of the `impl` item `toks` hold, `(impl @ATTR ... (TRAIT TYPE) ...)`: its attributes,
/// the trait's name and the type as written; `src` the text `toks` are lexed from.
pub(crate) fn impl_head(toks: &[Token<'_>], src: &str) -> Result<(Vec<Sym>, Sym, Sym), CheckError> {
    Reader::new(toks, src).run(impl_head_of)
}

/// `impl_head` of a registered source's tokens.
pub(crate) fn impl_head_static(toks: &[Token<'static>], src: &'static str) -> Result<(Vec<Sym>, Sym, Sym), CheckError> {
    Reader::of_static(toks, src).run(impl_head_of)
}

fn impl_head_of(r: &mut Reader<'_>) -> Result<(Vec<Sym>, Sym, Sym), CheckError> {
    let bad = |r: &Reader| format!("expected (impl (TRAIT TYPE) (def ...) ...), found {}", r.found());
    if !matches!(r.next().as_deref(), Some(Tok::Open)) || !matches!(r.next().as_deref(), Some(Tok::Name(n)) if *n == "impl") {
        return Err(bad(r).into());
    }
    let mut attrs = Vec::new();
    while matches!(r.peek(), Some(Tok::At)) {
        r.bump();
        attrs.push(r.name_sym("an attribute after @")?);
    }
    if !matches!(r.next().as_deref(), Some(Tok::Open)) {
        return Err(bad(r).into());
    }
    let name = r.name_sym("a trait name after (impl (")?;
    let start = r.pos();
    let ty = match r.plain_type() {
        Some(t) if matches!(r.peek(), Some(Tok::Close) | None) => t,
        Some(_) => r.type_args(start)?,
        None => {
            r.postfix(None, "a type after the trait")?;
            r.type_args(start)?
        }
    };
    r.expect(Tok::Close, ") after the type of the impl")?;
    Ok((attrs, name, ty))
}

/// The `extern` declaration `toks` hold, lexed from `src`.
pub(crate) fn extern_item(toks: &[Token<'_>], src: &str) -> Result<Extern, CheckError> {
    Reader::new(toks, src).run(|r| r.extern_item())
}

/// `extern_item` of a registered source's tokens.
pub(crate) fn extern_item_static(toks: &[Token<'static>], src: &'static str) -> Result<Extern, CheckError> {
    Reader::of_static(toks, src).run(|r| r.extern_item())
}

/// What `install` reads of an `extern` method of an implementation in a registered source, its
/// parameters and result read when the method is first asked for.
pub(crate) struct ExternHead {
    pub(crate) name: Sym,
    /// The Rust path written after `@rust`.
    pub(crate) path: Option<Sym>,
    /// The constraints after `where`: each type variable and the trait names it needs.
    pub(crate) wheres: Vec<(Sym, Vec<Sym>)>,
}

/// The `extern` item `toks` hold, lexed from `src`, read as far as `ExternHead` needs.
pub(crate) fn extern_head(toks: &[Token<'_>], src: &str) -> Result<ExternHead, CheckError> {
    Reader::new(toks, src).run(|r| r.extern_head())
}

/// `extern_head` of a registered source's tokens.
pub(crate) fn extern_head_static(toks: &[Token<'static>], src: &'static str) -> Result<ExternHead, CheckError> {
    Reader::of_static(toks, src).run(|r| r.extern_head())
}

/// A `foreign` item as read: its attributes, the Rust path after `@rust`, the type's name, its
/// parameters and its carrier.
pub(crate) struct ForeignItem {
    pub(crate) attrs: Vec<Sym>,
    pub(crate) path: Option<Sym>,
    /// The pattern of its `@written`.
    pub(crate) written: Option<String>,
    pub(crate) name: Sym,
    pub(crate) params: Vec<Sym>,
    pub(crate) carrier: Sym,
}

/// The `foreign` item `toks` hold, `(foreign [@ATTR ...] NAME CARRIER)` or
/// `(foreign [@ATTR ...] (NAME PARAM ...) CARRIER)`, lexed from `src`.
pub(crate) fn foreign_item(toks: &[Token<'_>], src: &str) -> Result<ForeignItem, CheckError> {
    Reader::new(toks, src).run(foreign_of)
}

/// `foreign_item` of a registered source's tokens.
pub(crate) fn foreign_item_static(toks: &[Token<'static>], src: &'static str) -> Result<ForeignItem, CheckError> {
    Reader::of_static(toks, src).run(foreign_of)
}

fn foreign_of(r: &mut Reader<'_>) -> Result<ForeignItem, CheckError> {
    let bad = |r: &Reader| format!("expected (foreign [@ATTR ...] NAME CARRIER) or (foreign [@ATTR ...] (NAME PARAM ...) CARRIER), found {}", r.found());
    if !matches!(r.next().as_deref(), Some(Tok::Open)) || !matches!(r.next().as_deref(), Some(Tok::Name(n)) if *n == "foreign") {
        return Err(bad(r).into());
    }
    let (attrs, path, written) = r.attrs_written()?;
    let (name, params) = match r.peek() {
        Some(Tok::Open) => {
            r.bump();
            let name = r.name_sym("a type name after (foreign (")?;
            let mut params = Vec::new();
            while !matches!(r.peek(), Some(Tok::Close)) {
                params.push(r.name_sym(|| format!("a type parameter or ) in (foreign ({name} ...)"))?);
            }
            r.bump();
            if params.is_empty() {
                return Err(format!("(foreign ({name}) ...): a type without parameters is written (foreign {name} CARRIER)").into());
            }
            (name, params)
        }
        Some(Tok::Name(_)) => (r.name_sym("a type name")?, Vec::new()),
        _ => return Err(bad(r).into()),
    };
    let carrier = r.name_sym(|| format!("a carrier after (foreign {name} ...)"))?;
    r.expect(Tok::Close, || format!(") after the carrier of {name}"))?;
    r.end()?;
    only_params(path, &params, name).map_err(|e| e.at(attr_at(r.toks, r.src, "rust").as_ref()))?;
    Ok(ForeignItem { attrs, path, written, name, params, carrier })
}

/// An error where the Rust path `path` of the item `name` marks a word `$NAME` that is none of
/// `params`.
fn only_params(path: Option<Sym>, params: &[Sym], name: Sym) -> Result<(), CheckError> {
    match path.iter().flat_map(|p| lexer::marked(p)).find(|m| !params.iter().any(|p| p == m)) {
        Some(m) => Err(format!("{name}: ${m} in its Rust path names no type parameter of {name}").into()),
        None => Ok(()),
    }
}

/// The declaration item `toks` hold, `(infix left|right|none N SYM ...)` or
/// `(prefix N SYM ...)`: how its operators group and bind, and their symbols.
pub(crate) fn fixity_item(toks: &[Token<'_>], src: &str) -> Result<(super::names::Fixity, Vec<Sym>), CheckError> {
    Reader::new(toks, src).run(fixity_of)
}

fn fixity_of(r: &mut Reader<'_>) -> Result<(super::names::Fixity, Vec<Sym>), CheckError> {
    use super::names::{Assoc, Fixity};
    let shape = "(infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9";
    let bad = |r: &Reader| format!("expected {shape}, found {}", r.found());
    let prefix = match (r.next().as_deref().cloned(), r.next().as_deref().cloned()) {
        (Some(Tok::Open), Some(Tok::Name("infix"))) => false,
        (Some(Tok::Open), Some(Tok::Name("prefix"))) => true,
        _ => return Err(bad(r).into()),
    };
    let assoc = match prefix {
        true => Assoc::Prefix,
        false => match r.next().as_deref() {
            Some(Tok::Name(a)) if *a == "left" => Assoc::Left,
            Some(Tok::Name(a)) if *a == "right" => Assoc::Right,
            Some(Tok::Name(a)) if *a == "none" => Assoc::None,
            _ => {
                r.at -= 1;
                return Err(bad(r).into());
            }
        },
    };
    let level = match r.next().as_deref() {
        Some(Tok::Num(n)) if n.value().is_some_and(|v| v <= 9) => n.value().unwrap_or(0) as u8,
        _ => {
            r.at -= 1;
            return Err(bad(r).into());
        }
    };
    let mut syms: Vec<Sym> = Vec::new();
    while let Some(Tok::Sym(s, _)) = r.peek() {
        if super::names::qualified(s).is_some() {
            return Err(format!("{s}: a declaration names the operators of its own module, without one").into());
        }
        let sym = r.sym_at(r.at, s);
        if syms.contains(&sym) {
            return Err(format!("{s} is written twice in one declaration").into());
        }
        syms.push(sym);
        r.bump();
    }
    if syms.is_empty() || !matches!(r.peek(), Some(Tok::Close)) {
        return Err(bad(r).into());
    }
    r.bump();
    r.end()?;
    Ok((Fixity { assoc, level }, syms))
}

/// A `(literal ...)` item: the type of the literals it binds, written as a name, and for a
/// suffix or a string the function that converts them, written `MODULE.FN`, for a bracket pair the
/// functions that build them; and its text.
pub(crate) struct LiteralItem {
    pub(crate) binds: Literals,
    pub(crate) written: super::source::Written,
    /// Where each part after `literal` is written: the kind, then the names or functions.
    pub(crate) parts: Vec<super::source::Written>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Literals {
    /// `(literal integer TYPE)`, `(literal float TYPE)`.
    Numbers(NumForm, Sym),
    /// `(literal integer SUFFIX MODULE.FN)`, `(literal float SUFFIX MODULE.FN)`.
    Suffix(NumForm, Sym, Sym),
    /// `(literal string TYPE MODULE.FN)`.
    Strings(Sym, Sym),
    /// `(literal "[_]" MODULE.EMPTY MODULE.PUSH)` and `(literal "{_}" ...)`, by the opening delimiter.
    Brackets(u8, Sym, Sym),
}

impl Literals {
    /// The kind of literal it binds.
    pub(crate) fn kind(&self) -> super::names::LitKind<'static> {
        use super::names::LitKind;
        match self {
            Literals::Numbers(f, _) => LitKind::Number(*f),
            Literals::Suffix(f, s, _) => LitKind::Suffix(*f, s.as_str()),
            Literals::Strings(..) => LitKind::Str,
            Literals::Brackets(o, ..) => LitKind::Bracket(*o),
        }
    }
}

/// The `(literal ...)` item `toks` hold, lexed from `item`.
pub(crate) fn literal_item(toks: &[Token<'_>], item: &str) -> Result<LiteralItem, CheckError> {
    let shape = "(literal integer TYPE), (literal integer SUFFIX MODULE.FN), (literal float TYPE), (literal float SUFFIX MODULE.FN), (literal string TYPE MODULE.FN) or (literal \"[_]\" MODULE.EMPTY MODULE.PUSH)";
    let names: Option<Vec<&str>> = match toks {
        [first, inner @ .., last] if matches!(first.tok, Tok::Open) && matches!(last.tok, Tok::Close) => inner
            .iter()
            .map(|t| match t.tok {
                Tok::Name(n) => Some(n),
                _ => None,
            })
            .collect(),
        _ => None,
    };
    let about = |w: &str, e: String| CheckError::about(Some(&super::source::written(w)), e);
    let parts = toks.get(2..toks.len().saturating_sub(1)).unwrap_or(&[]).iter().map(|t| super::source::written(&item[t.start as usize..t.end as usize])).collect();
    let full = |f: &str| match super::names::qualified(f) {
        Some(_) => Ok(Sym::of(f)),
        None => Err(about(f, format!("{f}: the function that converts literals is written MODULE.FN"))),
    };
    let form = |n: &str| match n {
        "float" => NumForm::Float,
        _ => NumForm::Integer,
    };
    let plain = |w: &str, what: &str| match super::names::is_part(w) {
        true => Ok(Sym::of(w)),
        false => Err(about(w, format!("{w}: {what} is a name without a module"))),
    };
    if let [Token { tok: Tok::Open, .. }, Token { tok: Tok::Name("literal"), .. }, Token { tok: Tok::Str(w), .. }, e, p, Token { tok: Tok::Close, .. }] = toks
        && let (Tok::Name(e), Tok::Name(p)) = (e.tok, p.tok)
    {
        let open = match &*super::lexer::string_text(w) {
            "[_]" => b'[',
            "{_}" => b'{',
            _ => return Err(about(w, format!("(literal {w} ...): a bracket literal is written \"[_]\" or \"{{_}}\""))),
        };
        let built = |f: &str| match super::names::qualified(f) {
            Some(_) => Ok(Sym::of(f)),
            None => Err(about(f, format!("{f}: the functions that build a bracket literal are written MODULE.FN"))),
        };
        return Ok(LiteralItem { binds: Literals::Brackets(open, built(e)?, built(p)?), written: super::source::written(item), parts });
    }
    let binds = match names.as_deref() {
        Some(["literal", n @ ("integer" | "float"), t]) => Literals::Numbers(form(n), Sym::of(t)),
        Some(["literal", n @ ("integer" | "float"), s, f]) => Literals::Suffix(form(n), plain(s, "a suffix")?, full(f)?),
        Some(["literal", "string", t, f]) => Literals::Strings(Sym::of(t), full(f)?),
        _ => return Err(format!("expected {shape}, found {}", toks.iter().map(|t| show_tok(Some(&t.tok))).collect::<Vec<_>>().join(" ").replace("( ", "(").replace(" )", ")")).into()),
    };
    Ok(LiteralItem { binds, written: super::source::written(item), parts })
}

/// Where the item `toks`, lexed from `src`, writes the attribute `@name`.
pub(crate) fn attr_at(toks: &[Token<'_>], src: &str, name: &str) -> Option<super::source::Written> {
    let t = toks.windows(2).find(|w| matches!(w[0].tok, Tok::At) && matches!(w[1].tok, Tok::Name(n) if n == name))?;
    Some(super::source::written(&src[t[0].start as usize..t[1].end as usize]))
}

/// Where the item `toks`, lexed from `src`, writes its `n` type parameters: the names before its first `)`
/// outside attributes.
pub(crate) fn params_at(toks: &[Token<'_>], src: &str, n: usize) -> Vec<super::source::Written> {
    let first = after_attrs(toks, 2) + 2;
    toks.iter().skip(first).take(n).map(|t| super::source::written(&src[t.start as usize..t.end as usize])).collect()
}

/// A part of an `extern` item, which an error is about.
#[derive(Clone, Copy)]
pub(crate) enum ExternPart {
    Name,
    /// A parameter, by its place: its name, or its type.
    Param(usize),
    Type(usize),
    Result,
    Attr(Sym),
    /// A name after `where`.
    Where(Sym),
}

/// Where the `extern` item `toks`, lexed from `src`, writes its part `part`.
pub(crate) fn extern_part(toks: &[Token<'_>], src: &str, part: ExternPart) -> Option<super::source::Written> {
    let mut r = Reader::new(toks, src);
    r.at = after_attrs(toks, 2);
    let name = r.place_at(r.at + 1);
    r.signature("(extern").ok()?;
    match part {
        ExternPart::Name => Some(name),
        ExternPart::Type(i) => r.types_at.get(i).cloned(),
        // What stands before its type, and a `:`.
        ExternPart::Param(i) => {
            let ty = r.types_at.get(i)?;
            (0..r.at).rev().filter(|k| matches!(toks[*k].tok, Tok::Name(_))).map(|k| r.place_at(k)).find(|w| w.before(ty))
        }
        ExternPart::Result => Some(r.place_from(r.pos())),
        ExternPart::Attr(a) => attr_at(toks, src, &a),
        ExternPart::Where(w) => {
            let at = (r.at..toks.len()).find(|k| matches!(toks[*k].tok, Tok::Name("where")))?;
            (at + 1..toks.len()).find(|k| matches!(toks[*k].tok, Tok::Name(n) if w == *n)).map(|k| r.place_at(k))
        }
    }
}

/// The position of the token after the attributes `@ATTR ...` of an item from `at`, a
/// `@rust PATH` with its path.
pub(crate) fn after_attrs(toks: &[Token<'_>], at: usize) -> usize {
    let mut r = Reader::new(toks, "");
    r.at = at;
    while matches!(r.peek(), Some(Tok::At)) {
        r.bump();
        if let Some(Tok::Name(n)) = r.next().as_deref()
            && *n == "rust"
        {
            let _ = r.rust_path_into(None);
        }
    }
    r.at
}

/// The Rust path of the item `(rust PATH)` `toks`, a registered source's, hold.
pub(crate) fn rust_item_static(toks: &[Token<'static>], src: &'static str) -> Result<Sym, CheckError> {
    Reader::of_static(toks, src).run(rust_of)
}

fn rust_of(r: &mut Reader<'_>) -> Result<Sym, CheckError> {
    if !matches!(r.next().as_deref(), Some(Tok::Open)) || !matches!(r.next().as_deref(), Some(Tok::Name(n)) if *n == "rust") {
        return Err(format!("expected (rust PATH), found {}", r.found()).into());
    }
    let path = r.rust_path()?;
    r.expect(Tok::Close, "the ) of (rust PATH)")?;
    r.end()?;
    Ok(path)
}

/// The item `(crate "NAME" ["VERSION"] ATTRIBUTE ...)` `toks` hold: its attributes are `@path
/// "DIR"`, `@git "URL"` with at most one of `@branch`, `@tag`, `@rev "REF"`, `@feature "F"` (any
/// number) and `@no_default_features`.
pub(crate) fn crate_item(toks: &[Token<'_>], src: &str) -> Result<CrateItem, CheckError> {
    let r = Reader::new(toks, src);
    r.run(|r| {
        let shape = "(crate \"NAME\" [\"VERSION\"] ATTRIBUTE ...)";
        const KNOWN: &str = "@path @git @branch @tag @rev @feature @no_default_features";
        if !matches!(r.next().as_deref(), Some(Tok::Open)) || !matches!(r.next().as_deref(), Some(Tok::Name(n)) if *n == "crate") {
            return Err(format!("expected {shape}, found {}", r.found()).into());
        }
        let text = |r: &mut Reader<'_>| match r.next().as_deref() {
            Some(Tok::Str(s)) => Some(super::lexer::string_text(s).into_owned()),
            _ => None,
        };
        let Some(name) = text(r) else {
            return Err(format!("expected {shape}: the package's name is a string").into());
        };
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
            return Err(format!("(crate \"{name}\" ...): a package's name has letters, digits, - and _").into());
        }
        let what = format!("(crate \"{name}\" ...)");
        let mut c = CrateItem { name, version: None, path: None, git: None, features: Vec::new(), default_features: true };
        let (mut git, mut reference): (Option<String>, Option<GitRef>) = (None, None);
        loop {
            match r.next().as_deref() {
                Some(Tok::Close) => break,
                Some(Tok::Str(s)) if c.version.is_none() => {
                    c.version = Some(super::lexer::string_text(s).into_owned());
                    continue;
                }
                Some(Tok::Str(_)) => return Err(format!("expected {shape}: {what} has one version").into()),
                Some(Tok::At) => {}
                _ => return Err(format!("expected {shape}, found {}", r.found()).into()),
            }
            let attr = match r.next().as_deref() {
                Some(Tok::Name(a)) => a.to_string(),
                _ => return Err(format!("expected {shape}: an attribute name after @").into()),
            };
            let once = |written: bool| match written {
                true => Err(format!("{what}: @{attr} is written twice")),
                false => Ok(()),
            };
            if attr == "no_default_features" {
                once(!c.default_features)?;
                c.default_features = false;
                continue;
            }
            if !KNOWN.split(' ').any(|k| k[1..] == attr) {
                return Err(format!("unknown attribute @{attr} of crate; known: {KNOWN}").into());
            }
            let Some(value) = text(r) else {
                return Err(format!("{what}: @{attr} takes a string").into());
            };
            match attr.as_str() {
                "path" => {
                    once(c.path.is_some())?;
                    c.path = Some(value);
                }
                "git" => {
                    once(git.is_some())?;
                    git = Some(value);
                }
                "feature" => {
                    if c.features.contains(&value) {
                        return Err(format!("{what}: feature \"{value}\" is written twice").into());
                    }
                    c.features.push(value);
                }
                _ => {
                    if reference.is_some() {
                        return Err(format!("{what}: a git repository takes one of @branch, @tag and @rev").into());
                    }
                    reference = Some(match attr.as_str() {
                        "branch" => GitRef::Branch(value),
                        "tag" => GitRef::Tag(value),
                        _ => GitRef::Rev(value),
                    });
                }
            }
        }
        r.end()?;
        if c.path.is_some() && git.is_some() {
            return Err(CheckError::about(Some(&super::source::written(src)), format!("{what}: @path and @git are two places for the package; write one")));
        }
        if reference.is_some() && git.is_none() {
            return Err(CheckError::about(Some(&super::source::written(src)), format!("{what}: @branch, @tag and @rev choose a commit of @git, which is not written")));
        }
        if c.version.is_none() && c.path.is_none() && git.is_none() {
            return Err(CheckError::about(Some(&super::source::written(src)), format!("{what} needs a version, @path or @git")));
        }
        c.git = git.map(|url| Git { url, reference });
        Ok(c)
    })
}

/// A `(crate ...)` item: a Rust package the code of a library's source calls.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CrateItem {
    pub(crate) name: String,
    pub(crate) version: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) git: Option<Git>,
    pub(crate) features: Vec<String>,
    pub(crate) default_features: bool,
}

/// The head of the definition item `item` lexed as `toks`, and the position of the token after it.
pub(crate) fn head_at(toks: &[Token<'_>], item: &str) -> Option<(Head, usize)> {
    let mut r = Reader::new(toks, item);
    let h = r.head(item, false).ok()?;
    Some((h, r.at))
}

/// The parameters of the `def` `toks` hold, lexed from `src`, and its body, none where it has none or does
/// not read.
pub(crate) fn params_and_body<'t>(toks: &'t [Token<'t>], src: &'t str) -> Option<(Vec<Sym>, Pipeline<'t>)> {
    let mut r = Reader::new(toks, src);
    let h = r.head(src, false).ok()?;
    Some((h.params, r.pipeline().ok()?))
}

/// The `type` item `toks` hold, `(type NAME STRUCT)` or `(type (NAME PARAM ...) STRUCT)`, lexed
/// from `src`: the alias's name, its parameters and the type it names, as written.
pub(crate) fn type_item<'t>(toks: &'t [Token<'t>], src: &'t str) -> Result<TypeItem<'t>, CheckError> {
    let r = Reader::new(toks, src);
    r.run(|r| {
        let bad = |r: &Reader| format!("expected (type NAME <...>) or (type (NAME PARAM ...) <...>), found {}", r.found());
        if !matches!(r.next().as_deref(), Some(Tok::Open)) || !matches!(r.next().as_deref(), Some(Tok::Name(n)) if *n == "type") {
            return Err(bad(r).into());
        }
        let (mut derives, mut written, mut default, mut rust) = (Vec::new(), None, None, None);
        let mut at = TypeItemAt::default();
        while matches!(r.peek(), Some(Tok::At)) {
            let attr = r.place_at(r.at);
            r.bump();
            match r.name_sym("an attribute after @")?.as_str() {
                "rust" if rust.is_some() => return Err(CheckError::about(Some(&attr), "@rust is written once")),
                "rust" => (rust, at.rust) = (Some(r.rust_path()?), Some(attr)),
                "derive" => {
                    at.derives.push(r.place_at(r.at));
                    derives.push(r.name_sym("a trait after @derive")?);
                }
                "written" if written.is_some() => return Err(CheckError::about(Some(&attr), "a type has @written once")),
                "written" => (written, at.written) = (Some(r.written_pattern()?), Some(attr)),
                "default" if default.is_some() => return Err(CheckError::about(Some(&attr), "a type has @default once")),
                "default" => {
                    at.default = Some(r.place_at(r.at));
                    default = Some(r.name_sym("the function after @default")?);
                }
                a => return Err(CheckError::about(Some(&attr), format!("unknown attribute @{a} of a type; known: @derive @written @default @rust"))),
            }
        }
        let (name, params) = match r.peek() {
            Some(Tok::Open) => {
                r.bump();
                at.names.push(r.place_at(r.at));
                let name = r.name_sym("a type name after (type (")?;
                let mut params = Vec::new();
                while !matches!(r.peek(), Some(Tok::Close)) {
                    at.names.push(r.place_at(r.at));
                    params.push(r.name_sym(|| format!("a type parameter or ) in (type ({name} ...)"))?);
                }
                r.bump();
                if params.is_empty() {
                    return Err(format!("(type ({name}) ...): a type without parameters is written (type {name} <...>)").into());
                }
                (name, params)
            }
            Some(Tok::Name(_)) => {
                at.names.push(r.place_at(r.at));
                (r.name_sym("a type name")?, Vec::new())
            }
            _ => return Err(bad(r).into()),
        };
        let body = r.type_toks("a type after :")?;
        r.expect(Tok::Close, || format!(") after the type {name} names"))?;
        r.end()?;
        Ok(TypeItem { name, params, body, derives, written, default, rust, at })
    })
}

/// An item `(type ...)` as read: its name, parameters, body, the traits of its `@derive`s, the
/// pattern of its `@written`, the function its `@default` names and the Rust type its `@rust`
/// names.
pub(crate) struct TypeItem<'t> {
    pub name: Sym,
    pub params: Vec<Sym>,
    pub body: TypeToks<'t>,
    pub derives: Vec<Sym>,
    pub written: Option<String>,
    pub default: Option<Sym>,
    pub rust: Option<Sym>,
    pub at: TypeItemAt,
}

/// Where the parts of a `(type ...)` item are written: its name, then its parameters; each
/// trait of `@derive`, the function of `@default`, and the `@` of `@rust` and `@written`.
#[derive(Default)]
pub(crate) struct TypeItemAt {
    pub names: Vec<super::source::Written>,
    pub derives: Vec<super::source::Written>,
    pub default: Option<super::source::Written>,
    pub rust: Option<super::source::Written>,
    pub written: Option<super::source::Written>,
}

/// Where the operand of the item `x` that stands last starts: the right side of an assignment.
fn last_operand(x: &Syn) -> usize {
    match &x.node {
        Node::Assign(_, rhs) => last_operand(rhs),
        _ => x.at,
    }
}

fn starts_item(t: Option<&Tok<'_>>) -> bool {
    matches!(t, Some(Tok::Num(_) | Tok::Str(_) | Tok::Name(_) | Tok::Field(_) | Tok::Sym(..) | Tok::Open | Tok::OpenDelim(_)))
}

/// The length of the run of a notation's symbols `run` starts with, not taking the `-` of `->`.
fn fixed_len(run: &str) -> usize {
    let n = run.chars().take_while(|c| crate::types::notation::fixed_char(*c)).count();
    if run[..n].ends_with('-') && run[n..].starts_with('>') { n - 1 } else { n }
}

/// The error of a field of the tag `tag` written twice.
pub(crate) fn has_twice(tag: &str, field: Sym) -> String {
    format!("{tag} has the field {field} twice")
}

/// The symbols of a reserved token.
/// The error where `_` stands for the name `what` describes.
fn blank(what: &str) -> String {
    format!("expected {what}, found _, a word of the language, which is no name")
}

fn reserved(t: &Tok<'_>) -> Option<&'static str> {
    Some(match t {
        Tok::Colon => ":",
        Tok::Comma => ",",
        Tok::Arrow => "->",
        Tok::Ellipsis => "...",
        Tok::Assign => "=",
        Tok::Pipe => "|>",
        Tok::At => "@",
        Tok::Dot => ".",
        _ => return None,
    })
}

/// The operand token `t` as an error writes it after an operator: `(...)` for parentheses.
/// The error of the operator `sym` written where an operand starts with white space after it,
/// `next` the token after: by the declarations seen, a prefix operator written apart from its
/// operand, an infix one written before its operands as a function is called, or neither.
fn spaced_operator(sym: Sym, next: &str) -> Result<String, CheckError> {
    let declared = |prefix| super::names::with(|s| s.fixity_here(sym, prefix)).map(|f| f.is_some());
    Ok(match (declared(true)?, declared(false)?) {
        (true, _) => format!("write {sym}{next}: a prefix operator stands right before its operand"),
        (false, true) => format!("write a {sym} b: an infix operator stands between its operands"),
        (false, false) => format!("{sym} is no operator here: no visible (infix ...) or (prefix ...) declares it"),
    })
}

fn written_next(t: Option<&Tok<'_>>) -> String {
    match t {
        Some(Tok::Open) => "(...)".into(),
        t => show_tok(t),
    }
}

/// The pipeline `p` in parentheses opened at token `at`: items side by side before its first
/// `|>` are a call of their own, `(f x |> g)` is `((f x) |> g)`.
fn call_first(mut p: Pipeline<'_>, at: usize) -> Pipeline<'_> {
    if p.stages.len() > 1 && p.stages[0].items.len() > 1 {
        let s = p.stages[0].clone();
        let end = s.end;
        let (start, last) = (s.items[0].start, s.items[s.items.len() - 1].end);
        p.stages[0] = Stage { items: vec![Syn { node: Node::Paren(Pipeline { stages: vec![s] }), at, start, end: last }], end };
    }
    p
}

impl<'t> Reader<'t> {
    fn peek(&self) -> Option<&Tok<'t>> {
        self.seen.set(self.pos());
        self.rest.as_ref().map(|r| &r.0).or_else(|| self.tok(self.at))
    }

    fn bump(&mut self) {
        self.rest = None;
        self.at += 1;
    }

    /// Takes the symbols `s` a type is written with (`:`, `->`, `<`, `>`, `|`, `?`, `,`, `...`)
    /// from the start of the next token, a symbol run split where it holds more.
    fn type_sym(&mut self, s: &str) -> bool {
        let rest = match self.peek() {
            Some(Tok::Sym(r, sp)) if r.len() > s.len() && r.starts_with(s) => sym_tok(&r[s.len()..], Spacing { before: false, after: sp.after }),
            Some(Tok::Sym(r, _)) if *r == s => {
                self.bump();
                return true;
            }
            Some(t) if reserved(t) == Some(s) => {
                self.bump();
                return true;
            }
            _ => return false,
        };
        self.rest = Some((rest, self.pos() + s.len()));
        true
    }

    /// Whether the next token starts with the symbols `s` (`type_sym`).
    fn at_type_sym(&self, s: &str) -> bool {
        match self.peek() {
            Some(Tok::Sym(r, _)) => r.starts_with(s),
            Some(t) => reserved(t) == Some(s),
            None => false,
        }
    }

    fn found(&self) -> String {
        show_tok(self.peek())
    }

    /// Where the text from the byte `at` of `src` is written.
    fn place_from(&self, at: usize) -> super::source::Written {
        super::source::written(&self.src[at.min(self.src.len())..])
    }

    /// Where the token `i` is written.
    fn place_at(&self, i: usize) -> super::source::Written {
        let (from, to) = self.toks.get(i).map_or((self.src.len(), self.src.len()), |t| (t.start as usize, t.end as usize));
        super::source::written(&self.src[from..to])
    }

    fn next(&mut self) -> Option<std::borrow::Cow<'t, Tok<'t>>> {
        self.seen.set(self.pos());
        let t = match self.rest.take() {
            Some((t, _)) => Some(std::borrow::Cow::Owned(t)),
            None => self.tok(self.at).map(std::borrow::Cow::Borrowed),
        };
        self.at += 1;
        t
    }

    fn expect(&mut self, t: Tok<'static>, what: impl Expected) -> Result<(), CheckError> {
        match self.next().as_deref() {
            Some(x) if *x == t => Ok(()),
            x => Err(format!("expected {}, found {}", what.text(), show_tok(x)).into()),
        }
    }

    /// The name the token at `at`, whose text is `n`, writes, interned.
    fn sym_at(&self, at: usize, n: &str) -> Sym {
        match self.statics.and_then(|(t, _)| t.get(at)).map(|t| &t.tok) {
            Some(Tok::Name(s) | Tok::Path(s) | Tok::Sym(s, _)) => Sym::of_static(s),
            _ => Sym::of(n),
        }
    }

    /// The name at the reader, interned.
    fn name_sym(&mut self, what: impl Expected) -> Result<Sym, CheckError> {
        match self.peek() {
            Some(Tok::Name("_")) => Err(blank(&what.text()).into()),
            _ => self.word_sym(what),
        }
    }

    /// `name_sym`, which reads `_` too, for a `def`'s head, whose check reports it.
    fn word_sym(&mut self, what: impl Expected) -> Result<Sym, CheckError> {
        let at = self.rest.is_none().then_some(self.at);
        match self.next().as_deref() {
            Some(Tok::Name(n)) => Ok(match at {
                Some(at) => self.sym_at(at, n),
                None => Sym::of(n),
            }),
            x => Err(format!("expected {}, found {}", what.text(), show_tok(x)).into()),
        }
    }

    /// `defined_name`, interned.
    fn defined_name_sym(&mut self, what: impl Expected) -> Result<Sym, CheckError> {
        match self.peek() {
            Some(Tok::Name("_")) => Err(blank(&what.text()).into()),
            _ => self.defined_word_sym(what),
        }
    }

    /// `defined_name_sym`, which reads `_` too, for a `def`'s head, whose check reports it.
    fn defined_word_sym(&mut self, what: impl Expected) -> Result<Sym, CheckError> {
        let (at, fresh) = (self.at, self.rest.is_none());
        let name = self.defined_name(what)?;
        Ok(match fresh {
            true => self.sym_at(at, name),
            false => Sym::of(name),
        })
    }

    /// The type at the reader where it is a name alone, read.
    fn plain_type(&mut self) -> Option<Sym> {
        if self.rest.is_some() {
            return None;
        }
        let Some(Tok::Name(n)) = self.tok(self.at) else { return None };
        match self.tok(self.at + 1) {
            Some(Tok::Arrow) => return None,
            Some(Tok::Sym(..) | Tok::OpenDelim(_)) => return None,
            _ => {}
        }
        let s = self.sym_at(self.at, n);
        self.bump();
        Some(s)
    }

    /// The type at the reader, read past: its text as written, interned.
    fn type_sym_text(&mut self) -> Result<Sym, CheckError> {
        if let Some(s) = self.plain_type() {
            return Ok(s);
        }
        let start = self.pos();
        self.ty(None, "a type after :")?;
        Ok(self.text_sym(start, self.end_pos()))
    }

    /// The text `start..end` of the source, interned.
    fn text_sym(&self, start: usize, end: usize) -> Sym {
        match self.statics {
            Some((_, src)) => Sym::of_static(&src[start..end]),
            None => Sym::of(&self.src[start..end]),
        }
    }

    /// The type of an impl's head, written from `start`, with its type arguments, up to its `)`.
    fn type_args(&mut self, start: usize) -> Result<Sym, CheckError> {
        while !matches!(self.peek(), Some(Tok::Close) | None) {
            self.postfix(None, "a type")?;
        }
        Ok(self.text_sym(start, self.end_pos()))
    }

    /// The type at the reader, read past: its tokens and its text as written.
    fn type_toks(&mut self, what: &str) -> Result<TypeToks<'t>, CheckError> {
        let (first, start) = (self.at, self.pos());
        self.ty(None, what)?;
        let last = if self.rest.is_some() { self.at } else { self.at - 1 };
        Ok(TypeToks { toks: &self.toks[first..=last], src: self.src, start, end: self.end_pos() })
    }

    /// The name a definition or declaration defines: a name, or an operator's symbol, which
    /// white space parts from what follows.
    fn defined_name(&mut self, what: impl Expected) -> Result<&'t str, CheckError> {
        let (name, glued) = match self.next().as_deref() {
            Some(Tok::Name(n)) => (*n, false),
            Some(Tok::Sym(n, sp)) => (*n, !sp.after),
            t => return Err(format!("expected {}, found {}", what.text(), show_tok(t)).into()),
        };
        match self.peek() {
            Some(Tok::Sym(s, sp)) if !sp.before => Err(format!("a name is letters, digits and _, an operator name only symbols: {name}{s}").into()),
            Some(t @ (Tok::Name(_) | Tok::Num(_))) if glued => Err(format!("a name is letters, digits and _, an operator name only symbols: {name}{}", show_tok(Some(t))).into()),
            _ => Ok(name),
        }
    }

    fn end(&self) -> Result<(), CheckError> {
        match self.peek() {
            None => Ok(()),
            t => Err(format!("unexpected {} after the pipeline", show_tok(t)).into()),
        }
    }

    fn pipeline(&mut self) -> Result<Pipeline<'t>, CheckError> {
        let mut stages = vec![self.stage()?];
        while matches!(self.peek(), Some(Tok::Pipe)) {
            self.bump();
            stages.push(self.stage()?);
        }
        Ok(Pipeline { stages })
    }

    fn stage(&mut self) -> Result<Stage<'t>, CheckError> {
        if !starts_item(self.peek()) {
            return Err(format!("expected a name or (, found {}", self.found()).into());
        }
        let mut items: Vec<Syn<'t>> = Vec::new();
        while starts_item(self.peek()) {
            let pattern = match items.first().map(|x| &x.node) {
                Some(Node::Name(n)) if *n == "case" => items.len() % 2 == 1,
                _ => self.pattern,
            };
            let outer = std::mem::replace(&mut self.pattern, pattern);
            self.apart()?;
            self.loose = items.last().map(last_operand);
            let x = self.item();
            self.loose = None;
            self.pattern = outer;
            items.push(x?);
        }
        Ok(Stage { items, end: self.at })
    }

    /// An error where a field stands right after a value, `(f x).b`, which is two items.
    fn apart(&self) -> Result<(), CheckError> {
        let Some(Token { tok: Tok::Field(f), start, .. }) = self.toks.get(self.at) else { return Ok(()) };
        match self.at.checked_sub(1).map(|i| &self.toks[i]) {
            Some(Token { tok: t @ (Tok::Close | Tok::CloseDelim(_) | Tok::Num(_) | Tok::Str(_)), end, .. }) if end == start => {
                let x = match t {
                    Tok::Close => "(...)".into(),
                    Tok::CloseDelim(c) => format!("{}...{}", char::from(super::lexer::opening(*c)), char::from(*c)),
                    t => show_tok(Some(t)),
                };
                Err(format!("{x}.{f} reads no field: write (.{f} {x}) or {x} |> .{f}").into())
            }
            _ => Ok(()),
        }
    }

    /// An error where the symbols at the reader end in the `.` of a field right after them (`,.b`),
    /// and are no operator here; `prefix` where an operand is taken.
    fn field_apart(&self, prefix: bool) -> Result<(), CheckError> {
        let (Some(Token { tok: Tok::Sym(sym, _), end, .. }), Some(Token { tok: Tok::Name(f), start, .. })) = (self.toks.get(self.at), self.toks.get(self.at + 1)) else { return Ok(()) };
        let Some(rest) = sym.strip_suffix('.').filter(|_| end == start && sym.len() > 1) else { return Ok(()) };
        if super::names::with(|s| s.fixity_here(Sym::of(sym), prefix))?.is_some() {
            return Ok(());
        }
        let operand = reserved(&sym_tok(rest, Spacing { before: true, after: true })).is_none();
        let write = if operand { format!("{rest}(.{f})") } else { format!("{rest} .{f}") };
        Err(format!("{sym}{f} is the symbols {sym} and the name {f}: write {write}").into())
    }

    /// Whether the token after a name at `at` writes its type: `:`, or a symbol run that starts
    /// with it right after the name (`:<` of `g:<a | b>`, which then reads a sum).
    fn typed_at(&self, at: usize) -> bool {
        match self.tok(at) {
            Some(Tok::Colon) => true,
            Some(Tok::Sym(s, sp)) => s.starts_with(':') && !sp.before,
            _ => false,
        }
    }

    fn item(&mut self) -> Result<Syn<'t>, CheckError> {
        let at = self.at;
        let start = self.pos() as u32;
        if let Some(Tok::Name(n)) = self.tok(self.at)
            && self.rest.is_none()
            && self.typed_at(self.at + 1)
        {
            let s = self.sym_at(self.at, n);
            self.bump();
            self.type_sym(":");
            let t = self.type_toks("a type after :")?;
            if self.pattern && matches!(self.peek(), Some(Tok::Close | Tok::Comma)) {
                return Ok(Syn { node: Node::Typed(s, t), at, start, end: self.end_pos() as u32 });
            }
            self.expect(Tok::Assign, || format!("= after {n}:{}", t.text()))?;
            let rhs = self.rhs()?;
            return Ok(Syn { node: Node::Assign(Lhs::Typed(s, t), Box::new(rhs)), at, start, end: self.end_pos() as u32 });
        }
        if !self.pattern
            && let Some(names) = self.typed_names()
        {
            self.bump();
            let rhs = self.rhs()?;
            return Ok(Syn { node: Node::Assign(Lhs::Names(names), Box::new(rhs)), at, start, end: self.end_pos() as u32 });
        }
        let e = self.ops()?;
        if !matches!(self.peek(), Some(Tok::Assign)) {
            return Ok(e);
        }
        let lhs = match &e.node {
            Node::Name(n) => Lhs::Name(*n),
            Node::Field(n) => Lhs::Field(*n),
            Node::Tuple(_) | Node::Paren(_) if self.pattern => Lhs::Pattern(Box::new(e)),
            Node::Tuple(_) => match e.bound() {
                Ok(Bound::Names(ref mut bs)) => Lhs::Names(std::mem::take(bs)),
                Ok(Bound::Name(..)) => unreachable!("a tuple"),
                Err(at) => return Err(CheckError::about(Some(&self.place_at(at)), no_name(&show_tok(self.tok(at))))),
            },
            _ => return Err(NO_ASSIGN.into()),
        };
        self.bump();
        let rhs = self.rhs()?;
        Ok(Syn { node: Node::Assign(lhs, Box::new(rhs)), at, start, end: self.end_pos() as u32 })
    }

    /// `(a:TYPE, b, ...)` before `=`, a type written for some name, read up to the `=`;
    /// `None`, nothing read, for anything else.
    fn typed_names(&mut self) -> Option<Vec<Bound<'t>>> {
        let start = self.at;
        if let Some(read) = self.names_read.get(&start).copied().filter(|_| self.rest.is_none()) {
            self.seen.set(read.seen);
            let Some((end, true)) = read.names else { return None };
            self.at = end;
            let assign = matches!(self.peek(), Some(Tok::Assign));
            self.at = start;
            if !assign {
                return None;
            }
        }
        let mut typed = false;
        let names = self.names_at(&mut typed).filter(|_| typed && matches!(self.peek(), Some(Tok::Assign)));
        if names.is_none() {
            self.at = start;
            self.rest = None;
        }
        names
    }

    /// `(a, b, ...)`, whether with a type written in it, `typed`.
    fn names_at(&mut self, typed: &mut bool) -> Option<Vec<Bound<'t>>> {
        if !matches!(self.peek(), Some(Tok::Open)) {
            return None;
        }
        let start = self.at;
        if let Some(NamesRead { names: None, seen }) = self.names_read.get(&start).copied() {
            self.seen.set(seen);
            return None;
        }
        let mut own = false;
        let names = self.names_in(&mut own);
        let read = NamesRead { names: names.as_ref().map(|_| (self.at, own)), seen: self.seen.get() };
        self.names_read.insert(start, read);
        *typed |= own;
        names
    }

    /// `names_at` past its `(`.
    fn names_in(&mut self, typed: &mut bool) -> Option<Vec<Bound<'t>>> {
        self.bump();
        let mut names = Vec::new();
        loop {
            if self.rest.is_some() {
                return None;
            }
            names.push(match self.tok(self.at) {
                Some(Tok::Name(n)) => {
                    let written = self.typed_at(self.at + 1);
                    let s = self.sym_at(self.at, n);
                    self.bump();
                    let t = match written {
                        true => {
                            self.type_sym(":");
                            Some(self.type_toks("a type after :").ok()?)
                        }
                        false => None,
                    };
                    *typed |= written;
                    Bound::Name(s, t)
                }
                _ => Bound::Names(crate::interp::eval::deep(|| self.names_at(typed))?),
            });
            match self.peek() {
                Some(Tok::Comma) => self.bump(),
                Some(Tok::Close) => break,
                _ => return None,
            }
        }
        self.bump();
        (names.len() >= 2).then_some(names)
    }

    fn rhs(&mut self) -> Result<Syn<'t>, CheckError> {
        if !starts_item(self.peek()) {
            return Err(format!("expected an expression, found {}", self.found()).into());
        }
        self.item()
    }

    /// Operands and operators written in a row, read as written: a symbol right before an
    /// operand is written prefix, one between two operands with white space on both sides or
    /// neither infix; one after an operand with white space before it only starts the next item.
    fn ops(&mut self) -> Result<Syn<'t>, CheckError> {
        let at = self.at;
        let start = self.pos() as u32;
        let mut parts = Vec::new();
        let mut loose = self.loose.take();
        loop {
            while let Some(Tok::Sym(sym, sp)) = self.tok(self.at).filter(|_| self.rest.is_none()) {
                self.field_apart(true)?;
                if sp.after {
                    return Err(spaced_operator(self.sym_at(self.at, sym), &written_next(self.tok(self.at + 1)))?.into());
                }
                parts.push(OpPart::Prefix { sym: self.sym_at(self.at, sym), at: self.at, loose: loose.take() });
                self.bump();
            }
            loose = None;
            let x = self.atom()?;
            let infix = match self.tok(self.at).filter(|_| self.rest.is_none()) {
                Some(Tok::Sym(sym, sp)) if !(sp.before && !sp.after) => Some((sym, sp)),
                _ => None,
            };
            if infix.is_some() {
                self.field_apart(false)?;
            }
            let Some((sym, sp)) = infix else {
                if parts.is_empty() {
                    return Ok(x);
                }
                parts.push(OpPart::Operand(std::rc::Rc::new(x)));
                break;
            };
            parts.push(OpPart::Operand(std::rc::Rc::new(x)));
            if !sp.before && sp.after {
                let before = show_tok(self.tok(self.at - 1));
                return Err(format!("write {before} {sym} {}: an infix operator has space on both sides or neither", written_next(self.tok(self.at + 1))).into());
            }
            parts.push(OpPart::Infix { sym: self.sym_at(self.at, sym), at: self.at });
            self.bump();
        }
        Ok(Syn { node: Node::Ops(parts), at, start, end: self.end_pos() as u32 })
    }

    fn atom(&mut self) -> Result<Syn<'t>, CheckError> {
        let at = self.at;
        let start = self.pos() as u32;
        let node = match self.tok(self.at) {
            Some(Tok::Num(n)) => Node::Num(*n),
            Some(Tok::Str(s)) => Node::Str(s),
            Some(Tok::Name(n)) if *n == "where" => return Err("a program writes no constraints: the check gives them".into()),
            Some(Tok::Name(n)) => Node::Name(self.sym_at(self.at, n)),
            Some(Tok::Field("_")) => return Err(blank("a field after .").into()),
            Some(Tok::Field(n)) => Node::Field(Sym::of(n)),
            Some(Tok::Open) => return crate::interp::eval::deep(|| self.paren()),
            Some(&Tok::OpenDelim(open)) => return crate::interp::eval::deep(|| self.bracket(open)),
            _ => return Err(format!("expected an expression, found {}", self.found()).into()),
        };
        self.bump();
        Ok(Syn { node, at, start, end: self.end_pos() as u32 })
    }

    fn paren(&mut self) -> Result<Syn<'t>, CheckError> {
        let at = self.at;
        let start = self.pos() as u32;
        self.bump();
        if matches!(self.peek(), Some(Tok::Name(n)) if *n == "extern") {
            return Err(super::lexer::NO_EXTERN.into());
        }
        let first = self.pipeline()?;
        let node = match self.peek() {
            Some(Tok::Comma) => {
                let mut ps = vec![first];
                while matches!(self.peek(), Some(Tok::Comma)) {
                    self.bump();
                    ps.push(self.pipeline()?);
                }
                if !matches!(self.peek(), Some(Tok::Close)) {
                    return Err(format!("expected , or ) in a tuple, found {}", self.found()).into());
                }
                Node::Tuple(ps)
            }
            // A name in parentheses is the same call as the name alone: parentheses only write
            // arguments.
            Some(Tok::Close) if matches!(&first.stages[..], [s] if matches!(&s.items[..], [Syn { node: Node::Name(n), .. }] if *n != "case")) => {
                self.bump();
                return Ok(first.stages.into_iter().next().unwrap().items.into_iter().next().unwrap());
            }
            Some(Tok::Close) => Node::Paren(call_first(first, at)),
            t => return Err(format!("expected ), found {}", show_tok(t)).into()),
        };
        self.bump();
        Ok(Syn { node, at, start, end: self.end_pos() as u32 })
    }

    /// `[a, b, ...]` or `{a, b, ...}`, opened by `open`; `[]` and `{}` have no elements.
    fn bracket(&mut self, open: u8) -> Result<Syn<'t>, CheckError> {
        let at = self.at;
        let start = self.pos() as u32;
        let close = Tok::CloseDelim(super::lexer::closing(open));
        self.bump();
        let mut ps = Vec::new();
        if self.peek() != Some(&close) {
            ps.push(self.pipeline()?);
            while matches!(self.peek(), Some(Tok::Comma)) {
                self.bump();
                ps.push(self.pipeline()?);
            }
            if self.peek() != Some(&close) {
                return Err(format!("expected , or {} in {}...{}, found {}", show_tok(Some(&close)), char::from(open), show_tok(Some(&close)), self.found()).into());
            }
        }
        self.bump();
        Ok(Syn { node: Node::Bracket(open, ps), at, start, end: self.end_pos() as u32 })
    }

    /// Where the reader is in `src`: where the token at it, or what is left of it, starts.
    fn pos(&self) -> usize {
        match &self.rest {
            Some((_, at)) => *at,
            None => self.toks.get(self.at).map_or(self.src.len(), |t| t.start as usize),
        }
    }

    /// Where the last token or part of one read ends in `src`.
    fn end_pos(&self) -> usize {
        match &self.rest {
            Some((_, at)) => *at,
            None => self.at.checked_sub(1).and_then(|i| self.toks.get(i)).map_or(0, |t| t.end as usize),
        }
    }

    /// The text read from `start` on.
    fn text_from(&self, start: usize) -> &'t str {
        self.src.get(start..self.end_pos()).unwrap_or_default().trim()
    }

    /// The error of a type that does not read: what was expected, where the type is only read
    /// past, else the type as written.
    fn bad(&self, read: bool, expected: &str) -> String {
        match read {
            true => self.unknown_whole(),
            false => format!("expected {expected}, found {}", self.found()),
        }
    }

    /// The type read, `whole`, as an unknown type.
    fn unknown_whole(&self) -> String {
        unknown(self.whole)
    }

    /// A type: a name, a sum `<...>`, a tuple type `(A, B, ...)`, a foreign type or an alias with
    /// its arguments `(NAME A ...)`, a notation (`[X]`, `X?`), or `A->B`; and whether it is a
    /// function in parentheses, which a postfix notation may follow. Without `cx` it is
    /// only read past, the type given a `Ty::Fn` where it is a function type, else
    /// `Ty::Nothing`, an error naming what was expected (`what` for its first part); with it,
    /// its names are read by `cx` and an error names the type, `src`.
    fn ty(&mut self, mut cx: Option<&mut TypeCx<'_>>, what: &str) -> Result<(Ty, bool), CheckError> {
        let (first, closed) = self.postfix(cx.as_deref_mut(), what)?;
        if !self.type_sym("->") {
            return Ok((first, closed));
        }
        let mut parts = vec![first];
        loop {
            let (t, _) = self.postfix(cx.as_deref_mut(), "a type after ->")?;
            if !self.type_sym("->") {
                return Ok((if cx.is_some() { Ty::function(&parts, t) } else { Ty::func(Ty::Nothing, Ty::Nothing) }, false));
            }
            parts.push(t);
        }
    }

    /// An atom and the postfix notations after it; only read past, any run of a notation's
    /// symbols.
    fn postfix(&mut self, mut cx: Option<&mut TypeCx<'_>>, what: &str) -> Result<(Ty, bool), CheckError> {
        let (mut t, mut closed) = crate::interp::eval::deep(|| self.type_atom(cx.as_deref_mut(), what))?;
        while let Some(Tok::Sym(run, _)) = self.peek() {
            let run = *run;
            let n = match cx {
                Some(_) => match crate::types::notation::postfix_at(run) {
                    Some(n) => Some(n),
                    None => break,
                },
                None => None,
            };
            let len = match n {
                Some(n) => n.postfix_len(),
                None => fixed_len(run),
            };
            if len == 0 {
                break;
            }
            self.type_sym(&run[..len]);
            t = match n {
                Some(n) => n.instance(vec![t])?,
                None => Ty::Nothing,
            };
            closed = false;
        }
        Ok((t, closed))
    }

    /// After an opening delimiter `open`: a closed notation, up to its closing one.
    fn closed_type(&mut self, mut cx: Option<&mut TypeCx<'_>>, open: u8) -> Result<Ty, CheckError> {
        use crate::types::notation::{Part, closed, closing};
        let close = closing(open);
        let (mut parts, mut args) = (Vec::new(), Vec::new());
        loop {
            match self.peek() {
                Some(Tok::CloseDelim(c)) if *c == close => {
                    self.bump();
                    break;
                }
                None | Some(Tok::Close | Tok::CloseDelim(_)) => return Err(self.bad(cx.is_some(), &format!("{} after a type", char::from(close))).into()),
                Some(Tok::Sym(run, _)) if run.starts_with(crate::types::notation::fixed_char) => {
                    parts.push(Part::Fixed(run.to_string()));
                    self.bump();
                }
                _ => {
                    args.push(self.ty(cx.as_deref_mut(), "a type")?.0);
                    parts.push(Part::Hole);
                }
            }
        }
        if cx.is_none() {
            return Ok(Ty::Nothing);
        }
        match closed(open, &parts) {
            Some(n) => n.instance(args),
            None => Err(self.unknown_whole().into()),
        }
    }

    fn type_atom(&mut self, cx: Option<&mut TypeCx<'_>>, what: &str) -> Result<(Ty, bool), CheckError> {
        let start = self.pos();
        if let Some(&Tok::Name(w)) = self.tok(self.at).filter(|_| self.rest.is_none()) {
            let here = self.at;
            self.bump();
            let Some(cx) = cx else { return Ok((Ty::Nothing, false)) };
            if w == "_" {
                return match cx.holes {
                    true => Ok((Ty::hole(self.at), false)),
                    false => Err(CheckError::about(Some(&self.place_at(here)), HOLE_DEFINES)),
                };
            }
            let mut named = || -> Result<(Ty, bool), CheckError> {
                if own_var(cx, w) {
                    return Ok((word(cx, w)?, false));
                }
                match self.type_named(cx, w)? {
                    Some(Err(e)) => Ok((self.foreign(e, Vec::new(), start)?, false)),
                    Some(Ok(n)) => Ok((self.applied_alias(cx, n, Vec::new(), start)?, false)),
                    None => Ok((word(cx, w)?, false)),
                }
            };
            let r = named();
            return r.map_err(|e| e.at(Some(&self.place_at(here))));
        }
        if let Some(&Tok::OpenDelim(open)) = self.peek() {
            self.bump();
            return Ok((self.closed_type(cx, open)?, false));
        }
        if self.type_sym("<") {
            return match cx {
                Some(cx) if cx.sum_at != Some(start) => {
                    self.sum(None, start)?;
                    let text = self.text_from(start);
                    Err(CheckError::about(Some(&self.place_from(start)), format!("a sum type is defined by (type NAME {text}) and written by its name")))
                }
                cx => Ok((self.sum(cx, start)?, false)),
            };
        }
        if matches!(self.peek(), Some(Tok::Open)) {
            self.bump();
            return self.type_paren(cx, start);
        }
        Err(self.bad(cx.is_some(), what).into())
    }

    /// After a `(` at `start`: a foreign type or an alias with its arguments, or a tuple type, or
    /// a type in parentheses, up to its `)`.
    fn type_paren(&mut self, mut cx: Option<&mut TypeCx<'_>>, start: usize) -> Result<(Ty, bool), CheckError> {
        if let Some(t) = self.applied(cx.as_deref_mut(), start)? {
            return Ok((t, false));
        }
        let first = self.at;
        let mut ts = vec![self.ty(cx.as_deref_mut(), "a type after :")?.0];
        // Arguments of a name that names no type.
        let unknown = cx.is_some() && self.at == first + 1 && matches!(self.tok(first), Some(Tok::Name(_)));
        while self.type_sym(",") {
            ts.push(self.ty(cx.as_deref_mut(), "a type after :")?.0);
        }
        if !matches!(self.peek(), Some(Tok::Close)) {
            let at = if unknown { first } else { self.at };
            return Err(CheckError::about(Some(&self.place_at(at)), self.bad(cx.is_some(), ") after a tuple type")));
        }
        self.bump();
        if cx.is_none() {
            return Ok((if ts.len() == 1 { ts.swap_remove(0) } else { Ty::Nothing }, false));
        }
        match ts.len() {
            1 => {
                let t = ts.pop().unwrap();
                let closed = matches!(t, Ty::Fn(..));
                Ok((t, closed))
            }
            _ => Ok((Ty::tuple(ts)?, false)),
        }
    }

    /// After a `(` at `start`: a type written with its arguments, `(NAME A ...)`, up to its `)`;
    /// `None`, nothing read, where no name of one follows: a foreign type's or an alias's where
    /// `cx` reads names, any otherwise.
    fn applied(&mut self, mut cx: Option<&mut TypeCx<'_>>, start: usize) -> Result<Option<Ty>, CheckError> {
        let Some(&Tok::Name(w)) = self.tok(self.at).filter(|_| self.rest.is_none()) else { return Ok(None) };
        let follows = match self.tok(self.at + 1) {
            Some(Tok::Close | Tok::Open | Tok::OpenDelim(_) | Tok::Name(_)) => true,
            Some(Tok::Sym(s, _)) => s.starts_with('<'),
            _ => false,
        };
        if !follows {
            return Ok(None);
        }
        let head = match cx.as_deref_mut() {
            None => None,
            Some(cx) if own_var(cx, w) => return Ok(None),
            Some(cx) => match self.type_named(cx, w).map_err(|e| e.at(Some(&self.place_at(self.at))))? {
                Some(n) => Some(n),
                None => return Ok(None),
            },
        };
        self.bump();
        let mut args = Vec::new();
        while !matches!(self.peek(), Some(Tok::Close) | None) {
            args.push(self.postfix(cx.as_deref_mut(), "a type argument")?.0);
        }
        if !matches!(self.peek(), Some(Tok::Close)) {
            return Err(self.bad(cx.is_some(), ") after a tuple type").into());
        }
        self.bump();
        let made = match (head, cx) {
            (Some(Err(e)), Some(_)) => self.foreign(e, args, start),
            (Some(Ok(n)), Some(cx)) => self.applied_alias(cx, n, args, start),
            _ => Ok(Ty::Nothing),
        };
        made.map(Some).map_err(|e| e.at(Some(&self.place_from(start))))
    }

    /// `<tag: T | tag2 | ...>` after its `<`, written from `start`.
    fn sum(&mut self, mut cx: Option<&mut TypeCx<'_>>, start: usize) -> Result<Ty, CheckError> {
        if self.at_type_sym(">") {
            if cx.is_none() {
                return Err("a sum has one or more tags: <>".into());
            }
            self.type_sym(">");
            return Err(format!("a sum has one or more tags: {}", self.text_from(start)).into());
        }
        let mut tags: Vec<(Sym, Option<Ty>)> = Vec::new();
        loop {
            let (at, w) = match self.peek() {
                Some(Tok::Name(n)) if self.rest.is_none() => (self.at, *n),
                _ if cx.is_none() => return Err(format!("expected a tag in <...>, found {}", self.found()).into()),
                _ => return Err(self.unknown_whole().into()),
            };
            if cx.is_some() && w == "_" {
                return Err(format!("_ is no tag, it is the branch of case for the tags not written: {}", self.whole).into());
            }
            if cx.is_some() && !super::names::is_part(w) {
                return Err(self.unknown_whole().into());
            }
            self.bump();
            let t = match self.type_sym(":") {
                true => {
                    let (t, names) = self.carried(cx.as_deref_mut(), w)?;
                    if let Some(cx) = cx.as_mut().filter(|_| !names.is_empty()) {
                        cx.fields.push((self.sym_at(at, w), names));
                    }
                    Some(t)
                }
                false => None,
            };
            if cx.is_some() {
                let tag = self.sym_at(at, w);
                if tags.iter().any(|(m, _)| *m == tag) {
                    return Err(CheckError::about(Some(&self.place_at(at)), format!("tag {w} appears twice in {}", self.whole)));
                }
                tags.push((tag, t));
            }
            if self.type_sym("|") {
                continue;
            }
            if self.type_sym(">") {
                break;
            }
            return Err(match cx.is_some() {
                true => self.unknown_whole().into(),
                false => format!("expected | or > in <...>, found {}", self.found()).into(),
            });
        }
        if cx.is_none() {
            return Ok(Ty::Nothing);
        }
        tags.sort_by_key(|t| t.0);
        let (def, n) = cx.and_then(|cx| cx.this).expect("a sum is read in the body of its definition");
        Ok(Ty::Sum(Arc::new(crate::types::Sum::new(tags.into(), def, (0..n as u32).map(Ty::Var).collect()))))
    }

    /// The type of what the tag `tag` carries, and the names of its positions where they have some.
    fn carried(&mut self, mut cx: Option<&mut TypeCx<'_>>, tag: &str) -> Result<(Ty, Vec<Sym>), CheckError> {
        if !self.names_positions() {
            return Ok((self.ty(cx, "a type after :")?.0, Vec::new()));
        }
        self.bump();
        let (mut names, mut ts): (crate::hash::ListSet<Sym>, Vec<Ty>) = Default::default();
        loop {
            let Some(Tok::Name(n)) = self.tok(self.at).filter(|_| self.typed_at(self.at + 1)) else {
                return Err(CheckError::about(Some(&self.place_at(self.at)), format!("{tag} names some of its positions: name all of them or none")));
            };
            if !super::names::is_part(n) {
                let e = match *n {
                    "_" => blank(&format!("the name of a field of {tag}")),
                    n => format!("the name of a field has no '.': {n}"),
                };
                return Err(CheckError::about(Some(&self.place_at(self.at)), e));
            }
            let name = self.sym_at(self.at, n);
            if names.has(&name) {
                return Err(CheckError::about(Some(&self.place_at(self.at)), has_twice(tag, name)));
            }
            names.push(name);
            self.bump();
            self.type_sym(":");
            ts.push(self.ty(cx.as_deref_mut(), "a type after :")?.0);
            if !self.type_sym(",") {
                break;
            }
        }
        if !matches!(self.peek(), Some(Tok::Close)) {
            return Err(self.bad(cx.is_some(), &format!(", or ) after a field of {tag}")).into());
        }
        self.bump();
        let t = match ts.len() {
            _ if cx.is_none() => Ty::Nothing,
            1 => ts.swap_remove(0),
            _ => Ty::tuple(ts)?,
        };
        Ok((t, names.into_iter().collect()))
    }

    /// Whether the parentheses at the reader write a name with a `:` for one of their positions.
    fn names_positions(&self) -> bool {
        if self.rest.is_some() || !matches!(self.peek(), Some(Tok::Open)) {
            return false;
        }
        let mut depth = 0;
        for k in self.at.. {
            match self.tok(k) {
                Some(Tok::Open) => depth += 1,
                Some(Tok::Close) if depth == 1 => return false,
                Some(Tok::Close) => depth -= 1,
                Some(Tok::Name(_)) if depth == 1 && self.typed_at(k + 1) => {
                    let starts = match self.tok(k - 1) {
                        Some(Tok::Open | Tok::Comma) => true,
                        Some(Tok::Sym(s, _)) => s.ends_with(','),
                        _ => false,
                    };
                    if starts {
                        return true;
                    }
                }
                None => return false,
                _ => {}
            }
        }
        false
    }

    /// What the name `w` names besides a foreign type or a type variable of the item read: the
    /// alias whose body is read, or a type seen here; `None` for a name that names none of them.
    /// The type the name `w` names: a foreign type, or an alias or trait (`named`); an error
    /// where both are seen.
    fn type_named(&self, cx: &TypeCx<'_>, w: &str) -> Result<Option<Result<Named, Elem>>, CheckError> {
        if cx.this.is_some()
            && super::names::qualified(w).is_some()
            && let Some(this) = this_named(cx, w)
        {
            return Ok(Some(Ok(this)));
        }
        let foreign = crate::types::foreign_named(w)?;
        let alias = match foreign {
            Some(e) if crate::parse::names::qualified(w).is_some() => return Ok(Some(Err(e))),
            _ => self.named(cx, w)?,
        };
        match (foreign, alias) {
            (Some(e), Some(n)) => {
                let other = match &n {
                    Named::This(_) => Full::new(super::names::own(), Sym::of(w)),
                    Named::Alias(a) => a.full(),
                    Named::Declared(f, ..) => *f,
                };
                Err(crate::types::ambiguous_type(w, [e.full(), other].into_iter()).into())
            }
            (Some(e), None) => Ok(Some(Err(e))),
            (None, n) => Ok(n.map(Ok)),
        }
    }

    fn named(&self, cx: &TypeCx<'_>, w: &str) -> Result<Option<Named>, CheckError> {
        if w.is_empty() {
            return Ok(None);
        }
        if let Some(this) = this_named(cx, w) {
            return Ok(Some(this));
        }
        if let Some(found) = crate::types::declared::lookup(w) {
            return found.map(|d| d.map(|(f, letters, ty)| Named::Declared(f, letters, ty)));
        }
        Ok(crate::types::sums::lookup(w)?.map(Named::Alias))
    }

    /// The alias `n` given the arguments `args`, written from `start` on.
    fn applied_alias(&self, cx: &mut TypeCx<'_>, n: Named, args: Vec<Ty>, start: usize) -> Result<Ty, CheckError> {
        let count = match &n {
            Named::This(k) => *k,
            Named::Alias(a) => a.params.len(),
            Named::Declared(_, letters, _) => letters.len(),
        };
        let texts = |cx: &TypeCx<'_>| {
            let found = self.text_from(start);
            let (name, params) = match &n {
                Named::This(k) => (cx.this.map_or_else(String::new, |t| t.0.name.to_string()), cx.vars.as_ref().map(|v| v.iter().take(*k).map(Sym::to_string).collect::<Vec<_>>()).unwrap_or_default()),
                Named::Alias(a) => (super::names::with(|s| s.shown_type(a.full())), a.params.iter().map(Sym::to_string).collect()),
                Named::Declared(f, letters, _) => (crate::types::declared::shown(*f), letters.iter().map(Sym::to_string).collect()),
            };
            let written = if params.is_empty() { name.clone() } else { format!("({name} {})", params.join(" ")) };
            (found, name, written)
        };
        if args.len() != count {
            let (found, name, written) = texts(cx);
            return Err(match count {
                0 => format!("{name} has no type parameters; found {found}").into(),
                1 => format!("{name} has 1 type parameter, as in {written}; found {found}").into(),
                k => format!("{name} has {k} type parameters, as in {written}; found {found}").into(),
            });
        }
        match &n {
            Named::This(_) => {
                if args.iter().enumerate().any(|(i, t)| *t != Ty::Var(i as u32)) {
                    let (found, name, written) = texts(cx);
                    return Err(format!("{name} refers to itself as {found}; a recursive type refers to itself with its parameters as written: {written}").into());
                }
                cx.recursive = true;
                Ok(Ty::RecVar(0))
            }
            Named::Alias(a) => Ok(a.instance(&args)),
            Named::Declared(_, _, ty) => Ok(crate::types::sums::subst(ty, &args)),
        }
    }

    /// The foreign type `e` given the arguments `args`, written from `start` on.
    fn foreign(&self, e: Elem, args: Vec<Ty>, start: usize) -> Result<Ty, CheckError> {
        let t = e.ty();
        if args.len() != t.params.len() {
            let found = self.text_from(start);
            return Err(match t.params.len() {
                0 => format!("{} has no type parameters; found {found}", t.name).into(),
                1 => format!("{} has 1 type parameter, as in {}; found {found}", t.name, t.written()).into(),
                n => format!("{} has {n} type parameters, as in {}; found {found}", t.name, t.written()).into(),
            });
        }
        Ok(Ty::Foreign(e, if args.is_empty() { crate::types::no_args() } else { args.into() }))
    }

    /// `( extern @ATTR ... ( NAME PARAM:TYPE[...] ... ) [RESULT] )`, the name an operator's
    /// symbol where it is one.
    fn extern_item(&mut self) -> Result<Extern, CheckError> {
        let bad = |r: &Self| format!("expected (extern [@ATTR ...] (NAME PARAM:TYPE ... LAST:TYPE) RESULT), found {}", r.found());
        if !matches!(self.next().as_deref(), Some(Tok::Open)) || !matches!(self.next().as_deref(), Some(Tok::Name(n)) if *n == "extern") {
            self.at = self.at.saturating_sub(1);
            return Err(bad(self).into());
        }
        let (mut attrs, path) = self.attrs()?;
        if !matches!(self.peek(), Some(Tok::Open)) {
            return Err(bad(self).into());
        }
        let (mut name, params, param_attrs, rusts) = self.signature("(extern")?;
        if let Some(i) = attrs.iter().position(|a| *a == "prefix") {
            attrs.remove(i);
            name = prefixed_sym(name, "extern")?;
        }
        let (mut tails, mut closures, mut muts) = (Vec::new(), Vec::new(), Vec::new());
        let mut literals: Vec<(usize, crate::types::OfLiteral)> = Vec::new();
        for (i, a) in param_attrs {
            match a.as_str() {
                "tail" => tails.push(i),
                "closure" => closures.push(i),
                "mut" => muts.push(i),
                "rust" => {}
                "literal" if !params[i].1.is_empty() => return Err(format!("{name}: @literal {}: a @literal parameter has no type; the host reads the literal's text", params[i].0).into()),
                a => {
                    let Some((_, l)) = crate::types::OfLiteral::NAMES.iter().find(|(n, _)| *n == a) else {
                        return Err(format!("{name}: unknown attribute @{a} of a parameter; known: @tail @closure @mut @rust @literal @signed @nonzero").into());
                    };
                    if let Some((_, b)) = literals.last().filter(|(k, _)| *k == i) {
                        return Err(format!("{name}: @{} @{a} {}: a parameter has one of them", b.name(), params[i].0).into());
                    }
                    literals.push((i, *l));
                }
            }
        }
        let result = match self.peek() {
            Some(Tok::Close) => None,
            Some(Tok::Name(w)) if *w == "where" => None,
            _ => Some(self.type_sym_text()?),
        };
        let wheres = self.wheres()?;
        self.expect(Tok::Close, || format!(") after the declaration of {name}"))?;
        self.end()?;
        for p in std::iter::once(path).chain(rusts.iter().map(|(_, t)| Some(*t))) {
            only_params(p, &[], name).map_err(|e| e.at(attr_at(self.toks, self.src, "rust").as_ref()))?;
        }
        Ok(Extern { attrs, path, name, params, tails, closures, muts, rusts, literals, result, wheres })
    }

    /// `extern_item`'s name, Rust path and constraints, its parameters and result read past.
    fn extern_head(&mut self) -> Result<ExternHead, CheckError> {
        let bad = |r: &Self| format!("expected (extern [@ATTR ...] (NAME PARAM:TYPE ... LAST:TYPE) RESULT), found {}", r.found());
        if !matches!(self.next().as_deref(), Some(Tok::Open)) || !matches!(self.next().as_deref(), Some(Tok::Name(n)) if *n == "extern") {
            self.at = self.at.saturating_sub(1);
            return Err(bad(self).into());
        }
        // The attributes but `@rust` and `@prefix` are read with the method, not interned here.
        let (mut path, mut prefix) = (None, false);
        while matches!(self.peek(), Some(Tok::At)) {
            self.bump();
            match self.peek() {
                Some(Tok::Name("rust")) if path.is_some() => return Err("@rust is written once".into()),
                Some(Tok::Name("rust")) => {
                    self.bump();
                    path = Some(self.rust_path()?);
                }
                Some(Tok::Name(a)) => {
                    prefix |= *a == "prefix";
                    self.bump();
                }
                _ => {
                    self.name_sym("an attribute after @")?;
                }
            }
        }
        if !matches!(self.peek(), Some(Tok::Open)) {
            return Err(bad(self).into());
        }
        self.bump();
        let mut name = self.defined_name_sym("a name after (extern (")?;
        if prefix {
            name = prefixed_sym(name, "extern")?;
        }
        let mut depth = 1;
        loop {
            match self.peek() {
                None => return Err(bad(self).into()),
                Some(Tok::Open | Tok::OpenDelim(_)) => depth += 1,
                Some(Tok::Close | Tok::CloseDelim(_)) if depth == 0 => break,
                Some(Tok::Close | Tok::CloseDelim(_)) => depth -= 1,
                Some(Tok::Name("where")) if depth == 0 => break,
                _ => {}
            }
            self.bump();
        }
        let wheres = self.wheres()?;
        self.expect(Tok::Close, || format!(") after the declaration of {name}"))?;
        self.end()?;
        Ok(ExternHead { name, path, wheres })
    }

    /// The constraints after `where`, where the reader is at one: each type variable and its traits.
    fn wheres(&mut self) -> Result<Vec<(Sym, Vec<Sym>)>, CheckError> {
        let mut wheres: Vec<(Sym, Vec<Sym>)> = Vec::new();
        if matches!(self.peek(), Some(Tok::Name(w)) if *w == "where") {
            self.bump();
            loop {
                let v = self.name_sym("a type variable after where")?;
                if !self.type_sym(":") {
                    return Err(format!("expected : after {v}, found {}", self.found()).into());
                }
                let mut ts = vec![self.name_sym(|| format!("a trait after {v}:"))?];
                while self.type_sym("+") {
                    ts.push(self.name_sym("a trait after +")?);
                }
                wheres.push((v, ts));
                if !self.type_sym(",") {
                    break;
                }
            }
        }
        Ok(wheres)
    }

    /// `attrs`, and the pattern of a `@written "PATTERN"` among them.
    fn attrs_written(&mut self) -> Result<WrittenAttrs, CheckError> {
        let (mut attrs, mut path, mut written) = (Vec::new(), None, None);
        loop {
            let (a, p) = self.attrs()?;
            attrs.extend(a);
            if p.is_some() && path.is_some() {
                return Err("@rust is written once".into());
            }
            path = path.or(p);
            if attrs.last().is_none_or(|a| *a != "written") {
                return Ok((attrs, path, written));
            }
            attrs.pop();
            if written.is_some() {
                return Err("a type has @written once".into());
            }
            written = Some(self.written_pattern()?);
        }
    }

    /// The string after `@written`.
    fn written_pattern(&mut self) -> Result<String, CheckError> {
        match self.next().as_deref() {
            Some(Tok::Str(w)) => Ok(lexer::string_text(w).into_owned()),
            t => Err(format!("@written takes the pattern of a notation in quotes, as in @written \"[_]\"; found {}", show_tok(t)).into()),
        }
    }

    /// The attributes `@ATTR ...` of an `extern`, `foreign` or `trait` item or a method, and the
    /// Rust path of its `@rust PATH`.
    fn attrs(&mut self) -> Result<(Vec<Sym>, Option<Sym>), CheckError> {
        let (mut attrs, mut path) = (Vec::with_capacity(2), None);
        while matches!(self.peek(), Some(Tok::At)) {
            self.bump();
            if matches!(self.peek(), Some(Tok::Name("rust"))) {
                if path.is_some() {
                    return Err("@rust is written once".into());
                }
                self.bump();
                path = Some(self.rust_path()?);
                continue;
            }
            let a = self.name_sym("an attribute after @")?;
            attrs.push(a);
            if a == "written" {
                break;
            }
        }
        Ok((attrs, path))
    }

    /// A Rust path, `NAME::NAME...` with type arguments in `<...>`, as written without spaces.
    fn rust_path(&mut self) -> Result<Sym, CheckError> {
        let at = self.at;
        if self.rest.is_none()
            && let Some(Tok::Name(n) | Tok::Path(n)) = self.tok(at)
            && !n.contains('.')
            && !matches!(self.tok(at + 1), Some(Tok::Sym(s, _)) if s.starts_with('<'))
        {
            self.bump();
            return Ok(self.sym_at(at, n));
        }
        let mut out = String::new();
        self.rust_path_into(Some(&mut out))?;
        Ok(Sym::of(&out))
    }

    fn rust_path_into(&mut self, mut out: Option<&mut String>) -> Result<(), CheckError> {
        match self.next().as_deref() {
            Some(Tok::Name(n)) if n.contains('.') => return Err(format!("a Rust path is written with ::, not .: {n}").into()),
            Some(Tok::Name(n) | Tok::Path(n)) => out.iter_mut().for_each(|o| o.push_str(n)),
            x => return Err(format!("expected a Rust path, found {}", show_tok(x)).into()),
        }
        if self.type_sym("<") {
            out.iter_mut().for_each(|o| o.push('<'));
            loop {
                self.rust_type_into(out.as_deref_mut())?;
                if self.type_sym(",") {
                    out.iter_mut().for_each(|o| o.push(','));
                    continue;
                }
                if self.type_sym(">") {
                    break;
                }
                return Err(format!("expected , or > in the type arguments of a Rust path, found {}", self.found()).into());
            }
            out.iter_mut().for_each(|o| o.push('>'));
        }
        Ok(())
    }

    /// A Rust type: a path as `rust_path` reads it, `dyn PATH`, `&TYPE`, `[TYPE]`, a lifetime or
    /// `$NAME`, a parameter of the foreign type, as written without spaces but the one after `dyn`.
    fn rust_type_into(&mut self, mut out: Option<&mut String>) -> Result<(), CheckError> {
        if let Some(&Tok::Lifetime(l)) = self.peek() {
            out.iter_mut().for_each(|o| o.push_str(l));
            self.bump();
            return Ok(());
        }
        if self.type_sym("$") {
            let n = self.name_sym("a parameter's name after $")?;
            out.iter_mut().for_each(|o| **o += &format!("${n}"));
            return Ok(());
        }
        if self.type_sym("&") {
            if matches!(self.peek(), Some(Tok::Name("mut"))) {
                return Err("&mut is not written in a Rust type: write @mut before the parameter, and @rust the type it borrows".into());
            }
            out.iter_mut().for_each(|o| o.push('&'));
            return self.rust_type_into(out);
        }
        if matches!(self.peek(), Some(Tok::OpenDelim(b'['))) {
            self.bump();
            out.iter_mut().for_each(|o| o.push('['));
            self.rust_type_into(out.as_deref_mut())?;
            if !matches!(self.peek(), Some(Tok::CloseDelim(b']'))) {
                return Err(format!("expected ] after the element type of a Rust slice, found {}", self.found()).into());
            }
            self.bump();
            out.iter_mut().for_each(|o| o.push(']'));
            return Ok(());
        }
        if matches!(self.peek(), Some(Tok::Name("dyn"))) {
            self.bump();
            out.iter_mut().for_each(|o| o.push_str("dyn "));
        }
        self.rust_path_into(out)
    }

    /// `( NAME [@ATTR ...] PARAM:TYPE[...] ... )`, the name an operator's symbol where it is one,
    /// the attributes written before the parameters, each with its parameter's position, and the
    /// Rust type of each `@rust TYPE` among them.
    #[allow(clippy::type_complexity)]
    fn signature(&mut self, after: &str) -> Result<(Sym, Vec<(Sym, Sym, bool)>, Vec<(usize, Sym)>, Vec<(usize, Sym)>), CheckError> {
        self.expect(Tok::Open, || format!("( of a signature after {after}"))?;
        let name = self.defined_name_sym(|| format!("a name after {after} ("))?;
        let (mut params, mut attrs, mut rusts) = (Vec::with_capacity(4), Vec::new(), Vec::new());
        self.types_at.clear();
        while !matches!(self.peek(), Some(Tok::Close)) {
            while matches!(self.peek(), Some(Tok::At)) {
                self.bump();
                let a = self.name_sym("an attribute after @")?;
                if a == "rust" {
                    if rusts.last().is_some_and(|(i, _)| *i == params.len()) {
                        return Err(format!("{name}: @rust is written once on a parameter").into());
                    }
                    let mut t = String::new();
                    self.rust_type_into(Some(&mut t))?;
                    rusts.push((params.len(), Sym::of(&t)));
                }
                attrs.push((params.len(), a));
            }
            let n = self.name_sym(|| format!("a parameter NAME:TYPE or ) in {}", lexer::shown_head(&name, ["..."])))?;
            if attrs.iter().rev().take_while(|(i, _)| *i == params.len()).any(|(_, a)| *a == "literal") && !self.at_type_sym(":") {
                self.types_at.push(self.place_from(self.pos()));
                params.push((n, Sym::EMPTY, false));
                continue;
            }
            if !self.type_sym(":") {
                return Err(format!("expected : after {n}, found {}", self.found()).into());
            }
            self.types_at.push(self.place_from(self.pos()));
            let t = self.type_sym_text()?;
            let many = self.type_sym("...");
            params.push((n, t, many));
        }
        self.bump();
        Ok((name, params, attrs, rusts))
    }

    /// The head of a definition item; the types of its parameters read where `typed`, else only
    /// read past.
    fn head(&mut self, s: &str, typed: bool) -> Result<Head, CheckError> {
        self.expect(Tok::Open, "(def")?;
        match self.next().as_deref() {
            Some(Tok::Name(n)) if *n == "def" => {}
            Some(Tok::Name(_)) => return Err(format!("expected (def (NAME ...) body): {}", super::source::shown(s)).into()),
            x => return Err(format!("expected def, found {}", show_tok(x)).into()),
        }
        let mut params: Vec<Sym> = Vec::new();
        let mut types: Vec<Option<Ty>> = Vec::new();
        let mut role = None;
        let mut kind = DefKind::Run;
        let (mut prefix, mut export) = (false, false);
        let attr = matches!(self.peek(), Some(Tok::At)).then(|| self.place_at(self.at));
        while matches!(self.peek(), Some(Tok::At)) {
            self.bump();
            let a: &'t str = match self.next().as_deref() {
                Some(Tok::Name(a)) => a,
                x => return Err(format!("expected an attribute after @, found {}", show_tok(x)).into()),
            };
            let r = match a {
                "prefix" => {
                    prefix = true;
                    continue;
                }
                "export" => {
                    export = true;
                    continue;
                }
                "inline" if let Some(r) = role => return Err(inline_role(r).into()),
                "inline" => {
                    kind = DefKind::Inline;
                    continue;
                }
                "junction" => Role::Junction,
                "convert" => Role::Convert,
                a => {
                    let known = "@inline @prefix @junction @convert @export";
                    return Err(format!("unknown attribute @{a} of def; known: {known}").into());
                }
            };
            match role {
                Some(o) => {
                    let (o, r) = (o.attr(), r.attr());
                    let e = "a def is @junction or @convert, not both";
                    return Err(format!("def {o} {r}: {e}").into());
                }
                None if kind == DefKind::Inline => return Err(inline_role(r).into()),
                None => role = Some(r),
            }
            kind = DefKind::Inline;
        }
        if export && role.is_none() {
            return Err("def @export: only a @junction or a @convert def is exported; an importer calls any other def by its name, so leave out @export".into());
        }
        self.expect(Tok::Open, "(NAME) after def")?;
        let mut places = vec![self.place_at(self.at)];
        let mut name = self.defined_word_sym(|| "a name after (def (".into())?;
        if role == Some(Role::Convert) && lexer::is_operator_name(&name) {
            return Err(format!("def @convert {}: a @convert def is no operator, so its name is letters, digits and _", lexer::shown_head(&name, ["..."])).into());
        }
        if prefix && role.is_some() {
            return Err("def @prefix: a @junction or @convert def is called by no name".into());
        }
        if prefix {
            name = prefixed_sym(name, "def")?;
        }
        while !matches!(self.peek(), Some(Tok::Close)) {
            places.push(self.place_at(self.at));
            let n = self.word_sym(|| format!("a parameter name or ) in (def {}", lexer::shown_head(&name, ["..."])))?;
            let ty = match self.type_sym(":") {
                false => None,
                true if !typed => {
                    self.ty(None, "a type after :")?;
                    None
                }
                true => {
                    let (at, rest) = (self.at, self.rest);
                    if let Ok((ty, _)) = self.ty(Some(&mut TypeCx { holes: true, ..TypeCx::default() }), "a type after :")
                        && matches!(self.peek(), Some(Tok::Name(_) | Tok::Close))
                    {
                        params.push(n);
                        types.push(Some(ty));
                        continue;
                    }
                    (self.at, self.rest) = (at, rest);
                    let t = self.type_toks("a type after :")?;
                    let w = t.text();
                    match Ty::read(&t) {
                        Ok(ty) => Some(ty),
                        Err(e) if w.contains('(') || !e.message().starts_with("unknown type") => return Err(e.map(|e| format!("type {w} of parameter {n}: {e}"))),
                        Err(_) => return Err(CheckError::about(Some(&super::source::written(w)), format!("unknown type {w} of parameter {n}; known: {}", crate::types::known_types()))),
                    }
                }
            };
            params.push(n);
            types.push(ty);
        }
        self.bump();
        Ok(Head { kind, role, export, name, params, types, places, attr })
    }
}

/// What the reader expects next, as an error writes it; a closure where the text is built.
trait Expected {
    fn text(self) -> String;
}

impl Expected for &str {
    fn text(self) -> String {
        self.to_string()
    }
}

impl<F: FnOnce() -> String> Expected for F {
    fn text(self) -> String {
        self()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sema::ast::{Fun, Pipe, Slot};
    use crate::parse::lexer::lex;
    use crate::parse::source::{Program, items_of, top_assignment};
    use crate::interp::vars::var;

    /// How a program divides into steps, calls and arguments, without what the items are. A
    /// call takes the step before it as its last argument (`steps`), so a long pipeline is a deep
    /// shape: it compares and drops on a new stack where the stack runs low.
    #[derive(Debug)]
    enum Shape {
        /// A name; `N`, `S` and `E` for a number, a text and an expression.
        Leaf(String),
        /// Items side by side in parentheses: the function and its arguments.
        Call(Vec<Shape>),
        Steps(Vec<Shape>),
        Tuple(Vec<Shape>),
        List(Vec<Shape>),
        Assign(String, Box<Shape>),
    }

    impl PartialEq for Shape {
        fn eq(&self, o: &Shape) -> bool {
            if crate::interp::eval::stack_low() {
                return crate::interp::eval::on_new_stack(|| self == o);
            }
            match (self, o) {
                (Shape::Leaf(a), Shape::Leaf(b)) => a == b,
                (Shape::Call(a), Shape::Call(b)) | (Shape::Steps(a), Shape::Steps(b)) | (Shape::Tuple(a), Shape::Tuple(b)) | (Shape::List(a), Shape::List(b)) => a == b,
                (Shape::Assign(a, x), Shape::Assign(b, y)) => a == b && x == y,
                _ => false,
            }
        }
    }

    impl Drop for Shape {
        fn drop(&mut self) {
            if !matches!(self, Shape::Leaf(_)) {
                crate::interp::eval::drop_deep(self, || Shape::Leaf(String::new()));
            }
        }
    }

    fn leaf(s: &str) -> Shape {
        Shape::Leaf(s.into())
    }

    fn call(mut xs: Vec<Shape>) -> Shape {
        if xs.len() == 1 {
            return xs.pop().unwrap();
        }
        if let Shape::Leaf(n) = &xs[0]
            && let Some(f) = by_count(n, xs.len() - 1)
        {
            xs[0] = leaf(&f);
        }
        Shape::Call(xs)
    }

    /// The one built-in among those of several opened modules named `n` that takes `k`
    /// arguments, which the elaboration names as if written in full.
    fn by_count(n: &str, k: usize) -> Option<String> {
        let all = crate::parse::names::several(Sym::of(n))?;
        let fit: Vec<Full> = all.into_iter().filter(|f| crate::host::builtins::builtin(*f).is_some_and(|b| crate::sema::elab::takes(&b.sig, k))).collect();
        match fit[..] {
            [f] => Some(f.to_string()),
            _ => None,
        }
    }

    /// The steps `ss` of a pipeline: a call or a name after a step other than an assignment
    /// takes that step as its last argument, since `g |> (f x)` is the call `(f x g)`.
    fn steps(ss: impl IntoIterator<Item = Shape>) -> Shape {
        let mut out: Vec<Shape> = Vec::new();
        for mut s in ss {
            let given = out.last().is_some_and(|l| !matches!(l, Shape::Assign(..)));
            match &mut s {
                Shape::Call(xs) if given => {
                    let mut xs = std::mem::take(xs);
                    xs.push(out.pop().unwrap());
                    out.push(Shape::Call(xs));
                }
                Shape::Leaf(n) if given && !matches!(n.as_str(), "N" | "S" | "E") => {
                    let n = std::mem::take(n);
                    let last = out.pop().unwrap();
                    out.push(Shape::Call(vec![Shape::Leaf(n), last]));
                }
                _ => out.push(s),
            }
        }
        if out.len() == 1 { out.pop().unwrap() } else { Shape::Steps(out) }
    }

    fn written(p: &Pipeline) -> Shape {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| written(p));
        }
        steps(p.stages.iter().map(|s| call(s.items.iter().map(item).collect())))
    }

    fn item(x: &Syn) -> Shape {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| item(x));
        }
        match &x.node {
            Node::Num(_) => leaf("N"),
            Node::Str(_) => leaf("S"),
            Node::Name(n) | Node::Typed(n, _) => leaf(&full_name(n)),
            Node::Field(n) => leaf(&crate::types::sums::getter(*n).map_or_else(|_| format!(".{n}"), |d| d.sig.full_name().to_string())),
            Node::Ops(_) | Node::Applied { .. } => leaf("E"),
            Node::Paren(_) if x.head_stage().is_some_and(|s| matches!(&s.items[0].node, Node::Name(n) if *n == "case")) => leaf("case"),
            Node::Paren(p) => written(p),
            Node::Tuple(ps) => Shape::Tuple(ps.iter().map(written).collect()),
            Node::Bracket(_, ps) => Shape::List(ps.iter().map(written).collect()),
            Node::Assign(lhs, rhs) => {
                let n = match lhs {
                    Lhs::Name(n) | Lhs::Typed(n, _) => full_name(n),
                    Lhs::Names(bs) => {
                        let mut all = Vec::new();
                        bs.iter().for_each(|b| b.names(&mut |n| all.push(n.to_string())));
                        all.join(",")
                    }
                    Lhs::Pattern(_) => unreachable!("a pattern of a case is not divided"),
                    Lhs::Field(n) => format!(".{}", crate::parse::names::split(n).1),
                };
                Shape::Assign(n, Box::new(item(rhs)))
            }
        }
    }

    thread_local! {
        /// The parameters of the definition whose body is read.
        static PARAMS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// The full name a name written stands for in the parse under way; a local name or a
    /// parameter as it is.
    fn full_name(n: &str) -> String {
        if PARAMS.with(|p| p.borrow().iter().any(|q| q == n)) {
            return n.to_string();
        }
        crate::parse::names::with(|s| s.resolve(Sym::of(n))).ok().flatten().map_or_else(|| n.to_string(), |f| f.to_string())
    }

    fn slot(s: &Slot) -> String {
        match s {
            Slot::Global(i) => var(*i).full().to_string(),
            Slot::Local(n, _) | Slot::Param(_, n, _) => n.to_string(),
            Slot::Blank => "_".into(),
            Slot::Names(xs, _) => xs.iter().map(slot).collect::<Vec<_>>().join(","),
            Slot::Carried(..) => unreachable!("a pattern of a case is not divided"),
        }
    }

    /// The division the elaborated `p` holds: what a call, a sequence or a binding is applied
    /// to, as written.
    fn built(p: &Pipe) -> Shape {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| built(p));
        }
        let applied = |f: &str, args: &[Pipe]| call(std::iter::once(leaf(f)).chain(args.iter().map(built)).collect());
        match p {
            Pipe::Lit(l) if l.written().starts_with('"') => leaf("S"),
            Pipe::Lit(l) if !l.sign().is_empty() => leaf("E"),
            Pipe::Lit(_) => leaf("N"),
            Pipe::Name(n) => leaf(&n.to_string()),
            Pipe::Var(s, _) => leaf(&slot(s)),
            p if crate::sema::ast::is_op(p) => leaf("E"),
            Pipe::App(Fun::Builtin(b), _) if crate::types::sums::cases(b).is_some() => leaf("case"),
            Pipe::App(Fun::Builtin(b), args) if let Some(c) = crate::types::sums::changes(b) => {
                let mut all: Vec<Shape> = c.fields.iter().zip(args.iter()).map(|(n, q)| Shape::Assign(format!(".{n}"), Box::new(built(q)))).collect();
                if all.len() == 1 { all.swap_remove(0) } else { Shape::Tuple(all) }
            }
            Pipe::App(Fun::Builtin(b), args) => applied(&b.sig.full(), args),
            Pipe::App(Fun::Def(c), args) => applied(&c.def.full().to_string(), args),
            Pipe::App(Fun::Open(o), args) => applied(&o.name, args),
            Pipe::Seq(ps) => steps(ps.iter().map(built).collect::<Vec<_>>()),
            Pipe::Bind(s, rhs, ..) => Shape::Assign(slot(s), Box::new(built(rhs))),
            Pipe::Tuple(ps, _, Some(fields)) => {
                let mut all: Vec<Shape> = fields.iter().zip(ps.iter()).map(|((n, _), q)| Shape::Assign(format!(".{n}"), Box::new(built(q)))).collect();
                if all.len() == 1 { all.swap_remove(0) } else { Shape::Tuple(all) }
            }
            Pipe::Tuple(ps, ..) => Shape::Tuple(ps.iter().map(built).collect()),
            Pipe::Bracket(ps, ..) => Shape::List(ps.iter().map(built).collect()),
            Pipe::Unpack(ss, q, _) => Shape::Assign(ss.iter().map(slot).collect::<Vec<_>>().join(","), Box::new(built(q))),
            Pipe::Apply(x, args) => applied(&slot(x), args),
        }
    }

    /// Where `text` reads, the division of its definitions' bodies and of its top-level
    /// statements as the reader gives it, against the one the elaborated program holds;
    /// whether it reads. `std M` is the source of the module `M` of std, which the prelude holds.
    fn compare(what: &str, text: &str) -> bool {
        let mut prog = Program::new();
        let std = what.strip_prefix("std ");
        if std.is_none() && prog.read(text.to_string()).is_err() {
            return false;
        }
        let mut globals = prog.passes.globals.clone();
        if let Some(m) = std {
            globals.space.own = Sym::of(m);
        }
        crate::interp::vars::parsing(&mut globals, || compare_read(what, text, &prog));
        true
    }

    fn compare_read(what: &str, text: &str, prog: &Program) {
        let mut last = std::collections::HashMap::new();
        let mut tops = Vec::new();
        for (_, it) in items_of(text).unwrap() {
            if ["(extern", "(rust", "(foreign", "(type", "(trait", "(impl", "(infix", "(prefix", "(literal"].iter().any(|h| it.starts_with(h)) {
                continue;
            }
            let toks = lex(it).unwrap();
            if it.starts_with("(def") {
                let d = definition(&toks, it).unwrap();
                PARAMS.with(|p| *p.borrow_mut() = d.head.params.iter().map(|p| p.to_string()).collect());
                let body = d.body.as_ref().map_or_else(|| steps(std::iter::empty()), written);
                last.insert(crate::parse::names::defined(d.head.name).unwrap(), body);
                PARAMS.with(|p| p.borrow_mut().clear());
            } else if !it.starts_with("(import") {
                let p = statement(&toks, it).unwrap();
                // A whole item `NAME = VALUE` defines `NAME`.
                if top_assignment(it).is_none() || p.stages.len() > 1 {
                    tops.extend(p.stages.iter().map(|s| call(s.items.iter().map(item).collect())));
                }
            }
        }
        for (name, want) in &last {
            let name = *name;
            let named = prog.defs().get_full(name).or_else(|| prog.defs().get_role(name)).unwrap();
            let d = named.def.as_ref().expect("a function defined");
            let got = match built(&d.body) {
                b if b != *want => built(&d.pipeline),
                b => b,
            };
            assert_eq!(&got, want, "{what}: def {name}");
        }
        let program = &prog.passes.program[prog.passes.defaults..];
        let got = steps(program.iter().filter(|t| !t.defines).map(|t| built(&t.pipe)));
        assert_eq!(got, steps(tops), "{what}: the top-level statements");
    }

    #[test]
    fn elaboration_keeps_the_division_the_reader_gives() {
        crate::tests::install();
        for (m, text) in crate::tenon_std::SOURCES {
            assert!(compare(&format!("std std.{m}"), text), "{m}");
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lang");
        let mut read = 0;
        for f in std::fs::read_dir(dir).unwrap() {
            let path = f.unwrap().path();
            if path.extension().is_none_or(|e| e != "tn") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let mut part = String::new();
            let mut n = 1;
            for line in text.lines().chain(["# ---"]) {
                if line.trim_end() == "# ---" {
                    read += usize::from(compare(&format!("{} [{n}]", path.display()), &part));
                    part.clear();
                    n += 1;
                } else {
                    part.push_str(line);
                    part.push('\n');
                }
            }
        }
        assert!(read > 50, "{read} programs read");
    }
}
