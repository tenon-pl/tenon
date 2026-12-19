//! The libraries a process installs (`install`): their sources, the Rust code of their `extern`
//! items by full name, the Rust types of their foreign types, the modules every program opens,
//! and what each does when a program starts.

use super::builtins::Impl;
use crate::error::{CheckError, Error};
use crate::hash::FastMap;
use super::builtins::NativeFn;
use super::rep::{Carrier, Native, Shape, of_carrier};
use crate::sym::{Full, Sym};
use crate::types::{Sig, Ty};
use crate::types::sums::RustSum;
use super::value::Foreign;
use crate::parse::source::{Text, Written, module_path, placing, registered_text, written};
use std::any::{Any, TypeId};
use std::sync::{Arc, Mutex, OnceLock};

type OnStart = Arc<dyn Fn(&Start) + Send + Sync>;

/// The Rust type that holds the values of a foreign type.
#[derive(Debug)]
pub struct RustType {
    /// The foreign type's name as registered: its name, or its full name where two sources of
    /// the library declare that name.
    pub name: Sym,
    /// The module of the foreign type, found as its source is read; none in a `Library`.
    pub module: Sym,
    pub id: TypeId,
    /// Its Rust path as registered, `$NAME` standing for the Rust type of the parameter `NAME`
    /// (`std::collections::BTreeMap<$k, $v>`).
    pub path: &'static str,
    pub carrier: Carrier,
    /// For a type carried by `word`, the word of a number in its width (`rt::Word`).
    pub(crate) in_width: Option<fn(u64) -> u64>,
}

impl RustType {
    fn copy(&self) -> RustType {
        RustType { ..*self }
    }

    /// The word that holds the number `n` cut to the type's width, sign-extended where it has a
    /// sign: the value of an integer literal of the type.
    pub(crate) fn in_width(&self, n: u64) -> u64 {
        self.in_width.map_or(n, |f| f(n))
    }
}

fn word_in_width<T: crate::rt::Word>(n: u64) -> u64 {
    T::from_word(n).word()
}

/// The word of the number `n` as a value of `ty`, as `RustType::in_width` gives it; `n` where `ty`
/// has no Rust type (a library declared without code).
pub(crate) fn in_width(ty: &Ty, n: u64) -> u64 {
    match ty {
        Ty::Foreign(e, _) => installed().rust_type(*e).map_or(n, |r| r.in_width(n)),
        _ => n,
    }
}

/// The width in bits of the Rust integer type that holds the values of `ty`, and whether it has a
/// sign; `None` where that is no integer type of Rust's own. A library declared without code has
/// the Rust path of the type's `foreign` item alone.
pub(crate) fn int_kind(ty: &Ty) -> Option<(u32, bool)> {
    let Ty::Foreign(e, _) = ty else { return None };
    match installed().rust_type(*e) {
        Some(r) => super::rep::int_kind(|id, _| id == r.id),
        None => installed().foreign_path(e.full()).and_then(|p| super::rep::int_kind(|_, name| name == p)),
    }
}

/// What a host registers with the language: its sources, the Rust code of each `extern` item
/// they declare, by full name, the Rust types of the foreign types they declare, the modules
/// every program opens, and what it does when a program starts. The names its methods take are without the
/// library's name, which the module of each source starts with (`module_in`).
pub struct Library {
    name: &'static str,
    /// Its sources alone, without code (`declared`).
    declared: bool,
    /// Its functions are written for the language (`declared_host`).
    host: bool,
    sources: Vec<Registered>,
    opens: Vec<&'static str>,
    optional: Vec<(&'static str, &'static str)>,
    types: Vec<RustType>,
    defs: Vec<(Full, Impl)>,
    /// The source written for the last of `defs`.
    last_source: &'static str,
    on_start: Option<OnStart>,
}

/// A source a library registers.
#[derive(Clone)]
struct Registered {
    /// Its name in the library, and the module it is.
    name: &'static str,
    module: Sym,
    text: &'static str,
    about: &'static str,
    file: Option<std::path::PathBuf>,
}

/// The module that the source `source` of the library `library` is: `LIBRARY.SOURCE`, and `LIBRARY` for
/// the source of the library's own name; none for no source.
fn module_in(library: &'static str, source: &str) -> Sym {
    match source {
        "" => Sym::EMPTY,
        s if s == library => Sym::of_static(library),
        _ => Sym::of_fmt(format_args!("{library}.{source}")),
    }
}

/// Whether `module` is the module of the source `source` of the library `library` (`module_in`).
fn is_module_in(module: Sym, library: &str, source: &str) -> bool {
    match library == source {
        true => module == library,
        false => module.strip_prefix(library).and_then(|m| m.strip_prefix('.')) == Some(source),
    }
}

impl Library {
    fn copy(&self) -> Library {
        Library {
            sources: self.sources.clone(),
            opens: self.opens.clone(),
            optional: self.optional.clone(),
            types: self.types.iter().map(RustType::copy).collect(),
            defs: self.defs.clone(),
            on_start: self.on_start.clone(),
            ..*self
        }
    }

    /// A library named `name`, with nothing registered yet.
    pub fn new(name: &'static str) -> Library {
        Library {
            name,
            declared: false,
            host: false,
            sources: Vec::new(),
            opens: Vec::new(),
            optional: Vec::new(),
            types: Vec::new(),
            defs: Vec::new(),
            last_source: "",
            on_start: None,
        }
    }

    /// A library named `name` of sources alone, for a process that reads, checks and lowers
    /// programs without running them: its `extern` items have no code and its foreign types no
    /// Rust types.
    pub fn declared(name: &'static str) -> Library {
        Library { declared: true, ..Library::new(name) }
    }

    /// `declared`, of a library whose functions are host functions written for the language, as
    /// `typed` takes them where the host runs programs: its `build.rs` compiles programs on it.
    pub fn declared_host(name: &'static str) -> Library {
        Library { host: true, ..Library::declared(name) }
    }

    /// The source `text` named `name`, read in the order sources are registered, and what its module is, in
    /// a few words for listings (`the language`). The module is `LIBRARY.name`, and `LIBRARY` where `name` is
    /// the library's own name.
    pub fn source(&mut self, name: &'static str, text: &'static str, about: &'static str) -> &mut Library {
        self.sources.push(Registered { name, module: module_in(self.name, name), text, about, file: None });
        self
    }

    /// `source`, read from the file `path`: an import of that file as its module reads this source, and
    /// the directories of its `(crate ...)` items are relative to the file's.
    pub fn source_file(&mut self, name: &'static str, path: &std::path::Path, text: &'static str) -> &mut Library {
        self.source(name, text, "");
        self.sources.last_mut().expect("the source added").file = Some(std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()));
        self
    }

    /// Every program opens the module of the source `name`.
    pub fn opens(&mut self, name: &'static str) -> &mut Library {
        let module = module_in(self.name, name).as_str();
        if !self.opens.contains(&module) {
            self.opens.push(module);
        }
        self
    }

    /// The module `LIBRARY.name` is of a library a host may add or leave out: where it is left out, an
    /// import of it says that the host does not provide it, and what it is, `about`.
    pub fn optional(&mut self, name: &'static str, about: &'static str) -> &mut Library {
        self.optional.push((module_in(self.name, name).as_str(), about));
        self
    }

    /// `T` holds the values of the foreign type `T::NAME`, carried as `obj`; `path` is its Rust
    /// path (`rust_path!`), which the type's `foreign` item declares.
    pub fn foreign<T: Foreign>(&mut self, path: &'static str) -> &mut Library {
        self.carried::<T>(T::NAME, path, Carrier::Obj)
    }

    /// `T` holds the values of the foreign type `name`, carried as `carrier`, any but `word`
    /// (`Library::word`); `path` is its Rust path, which the type's `foreign` item declares,
    /// `$NAME` standing for the Rust type of the parameter `NAME` (`std::collections::BTreeMap<$k, $v>`).
    pub fn carried<T: Any>(&mut self, name: &'static str, path: &'static str, carrier: Carrier) -> &mut Library {
        self.types.push(RustType { name: Sym::of_static(name), module: Sym::EMPTY, id: TypeId::of::<T>(), path, carrier, in_width: None });
        self
    }

    /// `T` holds the values of the foreign type `name`, carried as `word` (`rt::Word`); `path` is
    /// its Rust path, which the type's `foreign` item declares.
    pub fn word<T: Any + crate::rt::Word>(&mut self, name: &'static str, path: &'static str) -> &mut Library {
        self.types.push(RustType { name: Sym::of_static(name), module: Sym::EMPTY, id: TypeId::of::<T>(), path, carrier: Carrier::Word, in_width: Some(word_in_width::<T>) });
        self
    }

    /// Whether the code of the `extern` item `name` (`SOURCE.NAME`) is registered: code `tenon_rust`
    /// generates registers what the host has not.
    pub fn has_code(&self, name: &str) -> bool {
        let f = Full::of_text(name);
        self.defs.iter().any(|(d, _)| d.name == f.name && is_module_in(d.module, self.name, &f.module))
    }

    /// Whether a Rust type holds the values of the foreign type `name`.
    pub fn has_type(&self, name: &str) -> bool {
        self.types.iter().any(|t| t.name == name)
    }

    /// The code of the `extern` item `name`, `SOURCE.NAME` (`@prefix SOURCE.SYM` for an operator
    /// written before its operand): the typed host function `f` (`typed!`), whose path the item
    /// declares.
    pub fn typed<M>(&mut self, name: &'static str, f: Named<impl Native<M>>) -> &mut Library {
        self.push_code(name, NativeFn::of(f))
    }

    /// `typed`, for glue that calls a Rust function not written for the language as compiled code
    /// does (`tenonc tenon`, `tenonc python`): the item's parameters may be `@rust TYPE`.
    pub fn glue<M>(&mut self, name: &'static str, f: Named<impl Native<M>>) -> &mut Library {
        self.push_code(name, NativeFn::of(f).into_glue())
    }

    fn push_code(&mut self, full: &'static str, f: NativeFn) -> &mut Library {
        let (prefix, written) = match full.strip_prefix(crate::parse::lexer::PREFIX) {
            Some(f) => (true, f),
            None => (false, full),
        };
        let (source, name) = crate::parse::names::split(written);
        let name = match prefix {
            true => Sym::of_fmt(format_args!("{name}{}", crate::parse::lexer::PREFIX_MARK)),
            false => Sym::of_static(name),
        };
        // Most items are of the module of the one before.
        let module = match self.defs.last() {
            Some((f, _)) if source == self.last_source => f.module,
            _ => self.sources.iter().find(|s| s.name == source).map_or_else(|| module_in(self.name, source), |s| s.module),
        };
        self.last_source = source;
        self.defs.push((Full::new(module, name), Impl::Native(f)));
        self
    }

    /// `f` runs when a program starts, before its first step.
    pub fn on_start(&mut self, f: impl Fn(&Start) + Send + Sync + 'static) -> &mut Library {
        self.on_start = Some(Arc::new(f));
        self
    }
}

/// A typed host function and its Rust path, which `typed!` writes.
pub struct Named<F> {
    pub f: F,
    pub path: &'static str,
}

/// The Rust path of the item `p` written in the module the macro is used in; a path from
/// `crate::` is from the root of the crate it is used in.
#[allow(clippy::crate_in_macro_def)]
#[macro_export]
macro_rules! rust_path {
    (crate :: $($p:tt)+) => {
        concat!(env!("CARGO_CRATE_NAME"), "::", stringify!($($p)+))
    };
    ($($p:tt)+) => {
        concat!(module_path!(), "::", stringify!($($p)+))
    };
}

/// The typed host function `f` with its Rust path, for `Library::typed`; a generic one is
/// written at the types it is registered at (`typed!(id::<Value>)`).
#[macro_export]
macro_rules! typed {
    ($($f:tt)+) => {
        $crate::Named { f: $($f)+, path: $crate::rust_path!($($f)+) }
    };
}

/// An item of a registered source: the line it starts on, the comment line right before it,
/// and the place of its text in the source, from its first code as `source::items_of` starts it.
pub(crate) struct Item {
    pub(crate) line: usize,
    pub(crate) doc: Option<String>,
    pub(crate) span: std::ops::Range<usize>,
}

/// The items of a registered source the language reads before its definitions, by their head.
#[derive(Default)]
pub(crate) struct Items {
    pub(crate) foreign: Vec<Item>,
    pub(crate) traits: Vec<Item>,
    pub(crate) types: Vec<Item>,
    pub(crate) externs: Vec<Item>,
    pub(crate) impls: Vec<Item>,
    /// Its `(infix ...)` and `(prefix ...)` items.
    pub(crate) fixities: Vec<Item>,
    /// Each of `fixities` read (`read_fixities`): its line, whether it is `prefix`, its symbols.
    fixities_read: Vec<(usize, bool, Vec<Sym>)>,
    /// The source's `(rust MODULE)`, one at most.
    pub(crate) rust: Vec<Item>,
    /// The source's `(crate ...)` items, and each read (`read_names`).
    pub(crate) crates: Vec<Item>,
    pub(crate) crate_read: Vec<crate::parse::reader::CrateItem>,
    /// Its foreign types, each with its carrier and the Rust path it declares (`read_names`).
    pub(crate) foreign_read: Vec<(Sym, Carrier, Option<Sym>)>,
    /// The names of its `extern` items and of the `extern` methods of its `impl` items, in order
    /// (`read_names`).
    declared: Vec<Sym>,
    paths: ModulePaths,
    /// The `extern` items read (`read_externs`), in order.
    pub(crate) read: Vec<crate::parse::reader::Extern>,
    /// What was read of each of `impls`, where it lexes and its parts are those of its text.
    pub(crate) impl_read: Vec<Option<ImplRead>>,
    /// Every item of the source and its line (`source::items_of`), which the prelude reads, and
    /// their tokens where the source lexes (`source::items_lexed`).
    pub(crate) lexed: crate::parse::source::LexedItems<'static>,
    /// The modules its imports open, which its declarations see.
    pub(crate) opens: Vec<Sym>,
    /// The module of each of its imports and the import's text.
    imports: Vec<(&'static str, Sym)>,
}

/// What `install` read of an `impl` item of a registered source, which the prelude's reading of
/// it takes.
pub(crate) struct ImplRead {
    pub(crate) toks: Vec<crate::parse::lexer::Token<'static>>,
    pub(crate) attrs: Vec<Sym>,
    /// The trait's name as written.
    pub(crate) tr: Sym,
    pub(crate) head: Sym,
    /// The places in `toks` of its parts after the head (`traits::inner_tokens`).
    pub(crate) parts: Vec<std::ops::Range<usize>>,
    /// Its `extern` methods, in order, read as far as `install` needs them.
    pub(crate) externs: Vec<crate::parse::reader::ExternHead>,
    /// `traits::spaced_tokens` of `toks`.
    pub(crate) spaced: bool,
}

type Bucket = fn(&mut Items) -> &mut Vec<Item>;

impl Items {
    /// The items of the source `text` of `module`, and what is read of them without the other sources.
    fn read(module: Sym, text: &'static str) -> Result<Items, CheckError> {
        placing(|| named(module, text), None, || {
            let mut items = Items::of(text)?;
            read_names(text, &mut items)?;
            Ok(items)
        })
    }

    /// The items of `text`, read once.
    pub(crate) fn of(text: &'static str) -> Result<Items, CheckError> {
        let lexed = match crate::parse::source::items_lexed(text) {
            Some(l) => l,
            None => crate::parse::source::LexedItems::unlexed(crate::parse::source::items_of(text)?),
        };
        let mut items = Items::default();
        let at = |l: &str| l.as_ptr() as usize - text.as_ptr() as usize;
        for &(line, item) in &lexed.items {
            if item.starts_with("(import") {
                let (m, qualified) = crate::parse::source::import_of(item).map_err(|e| e.at(Some(&written(item))))?;
                items.imports.push((item, m));
                if !qualified && !items.opens.contains(&m) {
                    items.opens.push(m);
                }
            }
            let Some(bucket) = Items::bucket(item) else { continue };
            bucket(&mut items).push(Item { line, doc: doc_before(text, at(item)), span: at(item)..at(item) + item.len() });
        }
        items.lexed = lexed;
        Ok(items)
    }

    /// What `f` reads of the tokens and the text of `item`, one of the source `text`; its error is at the
    /// item where it names no finer place.
    pub(crate) fn read_item<T>(&self, text: &'static str, item: &Item, f: impl FnOnce(&[crate::parse::lexer::Token<'static>], &'static str) -> Result<T, CheckError>) -> Result<T, CheckError> {
        let src = &text[item.span.clone()];
        let read = match self.lexed.at(item.span.start) {
            Some(toks) => f(toks, src),
            None => crate::parse::lexer::lex(src).and_then(|toks| f(&toks, src)),
        };
        read.map_err(|e| e.at(Some(&written(src))))
    }

    /// Reads the `extern` items of the source `text` into `read`.
    pub(crate) fn read_externs(&mut self, text: &'static str) -> Result<(), CheckError> {
        self.read = self.externs.iter().map(|i| self.read_item(text, i, crate::parse::reader::extern_item_static)).collect::<Result<_, _>>()?;
        Ok(())
    }

    /// Reads the `(infix ...)` and `(prefix ...)` items of the source `text`, which `declares` looks in.
    pub(crate) fn read_fixities(&mut self, text: &'static str) -> Result<(), CheckError> {
        let read = |i: &Item| {
            let (f, syms) = self.read_item(text, i, crate::parse::reader::fixity_item)?;
            Ok((i.line, f.assoc == crate::parse::names::Assoc::Prefix, syms))
        };
        self.fixities_read = self.fixities.iter().map(read).collect::<Result<_, CheckError>>()?;
        Ok(())
    }

    /// Whether an `(infix ...)` item, or `(prefix ...)` where `prefix`, before the line `line`
    /// declares the operator `sym`.
    pub(crate) fn declares(&self, sym: &str, prefix: bool, line: usize) -> bool {
        self.fixities_read.iter().any(|(n, p, syms)| *n < line && *p == prefix && syms.iter().any(|s| *s == sym))
    }

    /// Whether an `extern` item of the source declares `name`.
    pub(crate) fn declares_extern(&self, name: Sym) -> bool {
        self.read.iter().any(|e| e.name == name)
    }

    /// Whether a `def` of the source, no `@junction` or `@convert`, defines `name`, read anew: for an error.
    pub(crate) fn defines(&self, name: &str) -> bool {
        let named = |item: &str| {
            let toks = crate::parse::lexer::lex(item).ok()?;
            let (head, _) = crate::parse::reader::head_at(&toks, item)?;
            (head.role.is_none() && head.name == name).then_some(())
        };
        self.lexed.items.iter().any(|(_, item)| named(item).is_some())
    }

    /// The text of the item that declares the `extern` named `name` in the source `text`, its part where it is a
    /// method of an `impl`; the `nth` of that name.
    pub(crate) fn extern_text(&self, text: &'static str, name: Sym, nth: usize) -> Option<&'static str> {
        let items = self.externs.iter().zip(&self.read).filter(|(_, e)| e.name == name).map(|(i, _)| &text[i.span.clone()]);
        let methods = self.impl_read.iter().zip(&self.impls).filter_map(|(r, i)| Some((r.as_ref()?, &text[i.span.clone()]))).flat_map(|(r, src)| {
            let parts = r.parts.iter().map(|p| &r.toks[p.clone()]).filter(|t| crate::types::traits::starts_extern(t));
            let of = move |e: &crate::parse::reader::ExternHead| name == *method_key(r.tr, r.head, e.name);
            parts.zip(&r.externs).filter(move |(_, e)| of(e)).map(|(t, _)| &src[t[0].start as usize..t[t.len() - 1].end as usize]).collect::<Vec<_>>()
        });
        items.chain(methods).nth(nth)
    }

    /// The list an item starting with `code` goes to, by its head.
    fn bucket(code: &str) -> Option<Bucket> {
        let head = code.strip_prefix('(')?;
        let end = head.find(|c: char| c.is_whitespace() || c == '(' || c == ')');
        Some(match &head[..end.unwrap_or(head.len())] {
            "foreign" => |i| &mut i.foreign,
            "trait" => |i| &mut i.traits,
            "type" => |i| &mut i.types,
            "extern" => |i| &mut i.externs,
            "impl" => |i| &mut i.impls,
            "infix" | "prefix" => |i| &mut i.fixities,
            "rust" => |i| &mut i.rust,
            "crate" => |i| &mut i.crates,
            _ => return None,
        })
    }
}

/// The name of the method `name` of the `impl` of the trait written `tr` for the type written `head`:
/// `(TRAIT TYPE).NAME`.
fn method_key(tr: Sym, head: Sym, name: Sym) -> Sym {
    let t = crate::parse::names::split(&tr).1;
    let mut full = String::with_capacity(t.len() + head.len() + name.len() + 4);
    for part in ["(", t, " ", &head, ").", &name] {
        full.push_str(part);
    }
    Sym::of(&full)
}

/// The code of the lines of `item`, each trimmed, joined by a space.
pub(crate) fn one_line(item: &str) -> String {
    let mut decl = String::with_capacity(item.len());
    for (k, l) in item.split('\n').enumerate() {
        if k > 0 {
            decl.push(' ');
        }
        decl.push_str(crate::parse::lexer::code_part(l).trim());
    }
    decl
}

/// The comment of the line right before the line of byte `at` of `text`, where that line is a
/// comment line and the comment is not empty.
fn doc_before(text: &str, at: usize) -> Option<String> {
    let line_start = text[..at].rfind('\n').map_or(0, |k| k + 1);
    let before = text[..line_start.checked_sub(1)?].rfind('\n').map_or(0, |k| k + 1);
    let line = &text[before..line_start - 1];
    let line = line.strip_suffix('\r').unwrap_or(line);
    match crate::parse::lexer::code_part(line).trim().is_empty() {
        true => line.trim().strip_prefix('#').map(str::trim).filter(|d| !d.is_empty()).map(str::to_string),
        false => None,
    }
}

/// A registered source, what its module is, and its items.
pub(crate) struct Source {
    /// The name of the library that registers it.
    pub(crate) library: &'static str,
    /// Its name in the library (`Library::source`).
    pub(crate) name: &'static str,
    pub(crate) module: Sym,
    pub(crate) text: &'static str,
    pub(crate) about: &'static str,
    /// The file it was read from (`Library::source_file`), canonical.
    pub(crate) file: Option<std::path::PathBuf>,
    /// Its library is registered without code.
    declared: bool,
    /// Its library is a host's own, registered without code (`Library::declared_host`).
    host: bool,
    items: OnceLock<Result<Items, CheckError>>,
}

impl Source {
    /// The source `text` of `module`, of no library, with the items `items`.
    #[cfg(test)]
    pub(crate) fn alone(module: Sym, text: &'static str, items: Items) -> Source {
        Source { library: "", name: module.as_str(), module, text, about: "", file: None, declared: false, host: false, items: OnceLock::from(Ok(items)) }
    }

    /// Its items, read where first asked for, whether or not a program reads the source; or the error of
    /// reading them.
    pub(crate) fn items(&self) -> Result<&Items, CheckError> {
        self.items.get_or_init(|| Items::read(self.module, self.text)).as_ref().map_err(CheckError::clone)
    }

    /// Its items where they read, for a list of names or an error.
    pub(crate) fn items_if_read(&self) -> Option<&Items> {
        self.items().ok()
    }

    /// What `read` makes of the tokens and the text of its item `item`; an error is at its place.
    pub(crate) fn read_item<T>(&self, item: &Item, mut read: impl FnMut(&[crate::parse::lexer::Token<'static>], &'static str) -> Result<T, CheckError>) -> Result<T, CheckError> {
        let items = self.items()?;
        placing(|| registered_text(self), None, || items.read_item(self.text, item, &mut read))
    }

    /// The error that an item defines `name` again, which its item `first` defines.
    #[cold]
    pub(crate) fn defined_at(&self, first: &Item, name: Sym) -> CheckError {
        let at = Written::within(&registered_text(self), &self.text[first.span.clone()]).and_then(|w| w.position());
        format!("{name} is already defined at {}: a source text defines a name once", at.map_or_else(String::new, |p| p.to_string())).into()
    }
}

fn left_out(optional: &[(&'static str, &'static str)], module: &str) -> Option<String> {
    let (_, about) = optional.iter().find(|(m, _)| *m == module)?;
    Some(format!("import {module}: this host does not provide the module {module} ({about})"))
}

/// What an import of `module`, which no module of `known` is named, is told where some are written so by the
/// end of their names: to write one whole, or that every program opens it, as it does those of `opened`.
pub(crate) fn whole_names(module: &str, mut known: Vec<&'static str>, opened: &[Sym]) -> Option<String> {
    known.sort_unstable();
    known.dedup();
    known.retain(|m| crate::parse::names::is_tail(m, module));
    let (open, others): (Vec<&str>, Vec<&str>) = known.into_iter().partition(|m| opened.iter().any(|o| o == m));
    match (&others[..], &open[..]) {
        ([], []) => None,
        ([], open) => Some(format!("every program opens {}", open.join(" and "))),
        (others, _) => Some(format!("an import writes the whole name of a module: {}", others.iter().map(|m| format!("(import {m})")).collect::<Vec<_>>().join(" or "))),
    }
}

/// What a library registers besides its sources.
struct Registration {
    name: &'static str,
    /// How many sources it registers.
    sources: usize,
    declared: bool,
    opens: Vec<Sym>,
    defs: Vec<(Full, Impl)>,
    types: Vec<RustType>,
    on_start: Option<OnStart>,
}

/// A registered source and how far it is read.
struct Entry {
    source: Arc<Source>,
    library: Arc<Registration>,
    /// The code of its `extern` items, once checked to be theirs.
    code: OnceLock<FastMap<Sym, Impl>>,
    /// Whether its declarations are read, or their error.
    read: OnceLock<Result<(), CheckError>>,
}

/// The libraries installed. The declarations of a source are read where a program first needs them: at the
/// start those `at_start` gives, any other with the first import that reaches it (`read`).
pub struct Registry {
    libraries: Vec<Arc<Registration>>,
    sources: Vec<Entry>,
    opened: Vec<Sym>,
    optional: Vec<(&'static str, &'static str)>,
    /// The places of the sources read at the start.
    first: Vec<usize>,
    /// Held while the declarations of sources are read after the start.
    reading: Mutex<()>,
    /// `builtins`.
    all: OnceLock<Vec<&'static super::builtins::Builtin>>,
    outcome: OnceLock<Result<(), Error>>,
}

impl Registry {
    fn empty() -> Registry {
        Registry {
            libraries: Vec::new(),
            sources: Vec::new(),
            opened: Vec::new(),
            optional: Vec::new(),
            first: Vec::new(),
            reading: Mutex::new(()),
            all: OnceLock::new(),
            outcome: OnceLock::new(),
        }
    }

    fn add(&mut self, lib: Library) {
        let Library { name, declared, host, sources, opens, optional, types, defs, last_source: _, on_start } = lib;
        let opens: Vec<Sym> = opens.into_iter().map(Sym::of_static).collect();
        self.opened.extend(&opens);
        self.optional.extend(optional);
        let library = Arc::new(Registration { name, sources: sources.len(), declared, opens, defs, types, on_start });
        for Registered { name: source, module, text, about, file } in sources {
            let source = Source { library: name, name: source, module, text, about, file, declared, host, items: OnceLock::new() };
            self.add_source(Arc::new(source), library.clone());
        }
        self.libraries.push(library);
    }

    fn add_source(&mut self, source: Arc<Source>, library: Arc<Registration>) {
        self.sources.push(Entry { source, library, code: OnceLock::new(), read: OnceLock::new() });
    }

    /// It without the libraries of the names `libs` and without the modules `modules`, nothing read yet.
    fn without(&self, libs: &[&str], modules: &[Sym]) -> Registry {
        let mut r = Registry { optional: self.optional.clone(), ..Registry::empty() };
        r.libraries = self.libraries.iter().filter(|l| !libs.contains(&l.name)).cloned().collect();
        for e in self.sources.iter().filter(|e| !libs.contains(&e.source.library) && !modules.contains(&e.source.module)) {
            r.add_source(e.source.clone(), e.library.clone());
        }
        r.opened = self.opened.iter().copied().filter(|m| r.source(*m).is_some()).collect();
        r
    }

    /// The places of the sources to read at the start: all of them where `all`; else those of `roots`, those
    /// every program opens and those that declare something for every program (`for_every_program`), with
    /// what they need.
    fn at_start(&self, all: bool, roots: &[Sym]) -> Result<Vec<usize>, CheckError> {
        let first = |e: &Entry| all || roots.contains(&e.source.module) || self.opened.contains(&e.source.module) || for_every_program(e.source.text);
        let mut out: Vec<usize> = self.sources.iter().enumerate().filter(|(_, e)| first(e)).map(|(i, _)| i).collect();
        match all {
            true => self.sources.iter().try_for_each(|e| e.source.items().map(|_| ()))?,
            false => _ = self.needed(&mut out)?,
        }
        out.sort_unstable();
        Ok(out)
    }

    /// Adds to the places `at` those of the sources not read yet that reading them needs, directly or through
    /// others; gives for each what it needs itself, by places in `at`.
    fn needed(&self, at: &mut Vec<usize>) -> Result<crate::parse::source::Lists, CheckError> {
        let mut deps = crate::parse::source::Lists::with_capacity(at.len(), 4 * at.len());
        let mut k = 0;
        while k < at.len() {
            let e = &self.sources[at[k]];
            let imported = e.source.items()?.imports.iter().map(|(_, m)| *m);
            for m in imported.chain(modules_written(e.source.text).filter_map(Sym::find)) {
                let Some(i) = self.place(m) else { continue };
                match self.sources[i].read.get() {
                    Some(read) => read.clone()?,
                    None => deps.push(at.iter().position(|j| *j == i).unwrap_or_else(|| {
                        at.push(i);
                        at.len() - 1
                    })),
                }
            }
            deps.close();
            k += 1;
        }
        Ok(deps)
    }

    /// Reads the declarations of the registered source of `module`, and first of those it needs, where they
    /// are not read; the error of reading them, each time. Does nothing for a module no library registers.
    pub(crate) fn read(&'static self, module: Sym) -> Result<(), CheckError> {
        let Some(i) = self.place(module) else { return Ok(()) };
        let read = || self.sources[i].read.get();
        if let Some(r) = read() {
            return r.clone();
        }
        let _held = self.reading.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = read() {
            return r.clone();
        }
        let mut at = vec![i];
        let deps = self.needed(&mut at)?;
        let groups = crate::parse::source::components(&deps);
        // Sources that name each other are read together; any other alone, so that the error of one is not
        // that of those it needs.
        for g in 0..groups.len() {
            let mut new: Vec<usize> = groups.get(g).iter().map(|k| at[*k]).collect();
            new.sort_unstable();
            let read = || {
                check_sources(self, &new, false)?;
                let declared = self.read_tables(&new)?;
                self.check_declared(declared.iter())?;
                super::builtins::add_declared(declared);
                Ok(())
            };
            let r = crate::interp::vars::outside_parse(|| crate::types::declared::outside(read));
            for i in new {
                let _ = self.sources[i].read.set(r.clone());
            }
            r?;
        }
        Ok(())
    }

    /// Adds the declarations of the sources at `new` to the language's tables: the foreign types, the aliases,
    /// the notations, the types of the aliases and the traits; and gives their `extern` items, to be added. So
    /// an item is read after every item it may name, whose error is at that item.
    fn read_tables(&'static self, new: &[usize]) -> Result<Vec<super::builtins::Builtin>, CheckError> {
        let new: Vec<&'static Source> = new.iter().map(|i| &*self.sources[*i].source).collect();
        crate::types::read_foreign_types(&new)?;
        crate::types::declared::read_items(&new)?;
        let notations = crate::types::notation::read_notations(&new)?;
        crate::types::declared::read_types(&new)?;
        crate::types::traits::read_registered(&new)?;
        crate::types::sums::read_held_sums(&new)?;
        if notations {
            crate::types::notation::check()?;
        }
        super::builtins::read_declared(&new)
    }

    /// Checks the code of the `extern` items `all`.
    fn check_declared<'a>(&self, all: impl Iterator<Item = &'a super::builtins::Builtin>) -> Result<(), CheckError> {
        for b in all {
            let full = b.sig.full_name();
            check_code(&b.sig, full, &b.imp).map_err(|e| match self.source(full.module) {
                Some(s) => at_extern(s, full.name, 0, e),
                None => e.into(),
            })?;
        }
        Ok(())
    }

    /// Whether the declarations of the source of `module` are read.
    #[cfg(test)]
    pub(crate) fn is_read(&self, module: &str) -> bool {
        let i = self.place(Sym::of(module)).expect("a registered module");
        matches!(self.sources[i].read.get(), Some(Ok(())))
    }

    /// The place of the source of `module`.
    fn place(&self, module: Sym) -> Option<usize> {
        self.sources.iter().position(|e| e.source.module == module)
    }

    /// The place of `module` among the registered ones, past them all for another, to list names in the order
    /// of the sources whenever each was read.
    pub(crate) fn order(&self, module: Sym) -> usize {
        self.place(module).unwrap_or(usize::MAX)
    }

    /// Every `extern` item of the installed sources whose declarations read, by `Builtin::id`; reads those
    /// not read yet.
    pub fn builtins(&'static self) -> &'static [&'static super::builtins::Builtin] {
        self.all.get_or_init(|| {
            self.sources().for_each(|s| _ = self.read(s.module));
            super::builtins::builtins().collect()
        })
    }

    /// Every registered source, in the order of the libraries and of their registration.
    pub(crate) fn sources(&self) -> impl Iterator<Item = &Source> {
        self.sources.iter().map(|e| &*e.source)
    }

    /// The modules every program opens, in the order of the libraries and of their `opens`.
    pub(crate) fn opened(&self) -> &[Sym] {
        &self.opened
    }

    /// The error of an import of `module`, of no installed library, where it is one a host leaves out
    /// (`Library::optional`).
    pub(crate) fn left_out(&self, module: &str) -> Option<String> {
        left_out(&self.optional, module)
    }

    /// The names a source or a program may import a module of a library by, also one a host leaves out.
    pub(crate) fn importable(&self) -> Vec<&'static str> {
        self.sources().map(|s| s.module.as_str()).chain(self.optional.iter().map(|(m, _)| *m)).collect()
    }

    /// The modules the registered source of `module` opens.
    pub(crate) fn opens_of(&self, module: Sym) -> Option<&[Sym]> {
        self.items_of(module).map(|i| &i.opens[..])
    }

    /// The modules the registered source of `module` imports, opened or not.
    pub(crate) fn imports_of(&self, module: Sym) -> Vec<Sym> {
        self.items_of(module).map_or_else(Vec::new, |i| i.imports.iter().map(|(_, m)| *m).collect())
    }

    /// The registered source of `module`.
    pub(crate) fn source(&self, module: Sym) -> Option<&Source> {
        self.sources().find(|s| s.module == module)
    }

    /// The items of the registered source of `module`, where they read.
    pub(crate) fn items_of(&self, module: Sym) -> Option<&Items> {
        self.source(module)?.items_if_read()
    }

    /// The code registered for the `extern` item of full name `full` of a source read.
    pub(crate) fn code(&self, full: Full) -> Option<&Impl> {
        self.sources[self.place(full.module)?].code.get()?.get(&full.name)
    }

    /// The code of the `extern` item of full name `full`: `Impl::Declared` in a library declared
    /// without code.
    pub(crate) fn implementation(&self, full: Full) -> Option<Impl> {
        let e = &self.sources[self.place(full.module)?];
        match e.code.get().and_then(|c| c.get(&full.name)) {
            Some(imp) => Some(imp.clone()),
            None => e.source.declared.then_some(Impl::Declared),
        }
    }

    /// Whether `module` is of a host's own library declared without code
    /// (`Library::declared_host`).
    pub fn declares_host(&self, module: Sym) -> bool {
        self.source(module).is_some_and(|s| s.host)
    }

    /// The Rust path the `extern` item declared `sig` declares.
    pub fn rust_path(&self, sig: &Sig) -> Option<String> {
        self.path_of(sig.full_name()).map(|p| p.to_string())
    }

    /// The Rust type its library registers for the foreign type `f` of a registered source.
    pub(crate) fn registered_type(&self, f: Full) -> Option<RustType> {
        let l = &self.sources[self.place(f.module)?].library;
        let t = l.types.iter().find(|t| registered_as(f, l.name, t.name))?;
        Some(RustType { module: f.module, ..t.copy() })
    }

    /// The Rust type registered for the foreign type `e`.
    pub fn rust_type(&self, e: crate::types::Elem) -> Option<&'static RustType> {
        e.ty().rust.as_ref()
    }

    /// The Rust packages the installed sources' `(crate ...)` items name, in the order of the
    /// sources and of their items.
    pub fn crates(&self) -> Vec<Crate> {
        let mut out = Vec::new();
        for s in self.sources() {
            for c in s.items_if_read().map_or(&[][..], |i| &i.crate_read) {
                let path = c.path.as_ref().map(|p| match s.file.as_ref().and_then(|f| f.parent()) {
                    Some(dir) => dir.join(p),
                    None => std::path::PathBuf::from(p),
                });
                out.push(Crate {
                    module: s.module.as_str(),
                    name: c.name.clone(),
                    version: c.version.clone(),
                    path,
                    git: c.git.clone(),
                    features: c.features.clone(),
                    default_features: c.default_features,
                });
            }
        }
        out
    }

    /// The sources of the library `library`, in the order registered: the name of each there and its module.
    pub fn library_sources(&self, library: &str) -> Vec<(&'static str, Sym)> {
        self.sources().filter(|s| s.library == library).map(|s| (s.name, s.module)).collect()
    }

    /// The registered source read from the file `file` (canonical).
    pub(crate) fn source_of_file(&self, file: &std::path::Path) -> Option<&Source> {
        self.sources().find(|s| s.file.as_deref() == Some(file))
    }
}

/// A Rust package a registered source's code is in, by its `(crate ...)` item.
#[derive(Clone, Debug, PartialEq)]
pub struct Crate {
    /// The module of the source that names it.
    pub module: &'static str,
    /// The package's name, as Cargo writes it.
    pub name: String,
    /// Cargo's version requirement, where written.
    pub version: Option<String>,
    /// The package's directory (`@path`): relative to the directory of the source's file where it
    /// was read from one (`Library::source_file`), else as written.
    pub path: Option<std::path::PathBuf>,
    /// The git repository the package is fetched from (`@git`).
    pub git: Option<Git>,
    /// The features turned on (`@feature`), in written order.
    pub features: Vec<String>,
    /// Whether the package's default features are on: false with `@no_default_features`.
    pub default_features: bool,
}

/// A git repository of a `(crate ...)` item: its URL and the commit to take, the default branch's
/// head when `reference` is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Git {
    pub url: String,
    pub reference: Option<GitRef>,
}

/// The commit of a git repository a `(crate ...)` item takes: `@branch`, `@tag` or `@rev`.
#[derive(Clone, Debug, PartialEq)]
pub enum GitRef {
    Branch(String),
    Tag(String),
    Rev(String),
}

/// Whether the source `text` declares something that holds in every program, whatever it imports: a notation
/// (`@written`), a type `@rust Option` or `@rust Result` or a trait of a role; it may say so of one that does not.
fn for_every_program(text: &str) -> bool {
    /// `s` from its next token on.
    fn token(s: &str) -> &str {
        let s = s.trim_start();
        match s.strip_prefix('#') {
            Some(comment) => token(comment.split_once('\n').map_or("", |(_, rest)| rest)),
            None => s,
        }
    }
    text.match_indices('@').any(|(at, _)| {
        let rest = token(&text[at + 1..]);
        let word = &rest[..rest.find(|c: char| !crate::parse::lexer::name_char(c)).unwrap_or(rest.len())];
        match word {
            "written" => true,
            "rust" => crate::types::sums::RustSum::ALL.iter().any(|r| token(&rest[word.len()..]).starts_with(r.name())),
            _ => crate::types::traits::Core::is_attribute(word),
        }
    })
}

/// What the source `text` writes before the last `.` of each of its names with one: the modules it names are
/// among them.
fn modules_written(text: &str) -> impl Iterator<Item = &str> {
    let name = |c: &u8| crate::parse::lexer::name_char(*c as char);
    let part = move |c: &u8| name(c) || *c == b'.';
    let b = text.as_bytes();
    let mut end = 0;
    text.match_indices('.').filter_map(move |(at, _)| {
        if at < end || !b.get(at + 1).is_some_and(name) {
            return None;
        }
        let from = b[end..at].iter().rposition(|c| !part(c)).map_or(end, |k| end + k + 1);
        end = b[at..].iter().position(|c| !part(c)).map_or(b.len(), |k| at + k);
        text[from..end].trim_end_matches('.').rsplit_once('.').map(|(m, _)| m)
    })
}

static INSTALLED: OnceLock<&'static Registry> = OnceLock::new();

/// A table of the installed sources, read once where first asked for. Asked for again
/// on the thread that reads it, it is the error naming it, which ends `install`, not a wait.
pub(crate) struct Table<T: 'static> {
    what: &'static str,
    read: fn() -> Result<T, CheckError>,
    cell: OnceLock<Result<T, CheckError>>,
}

/// The unwinding from a table asked for while it is read, to the frame reading it.
struct Reentered(usize);

thread_local! {
    static READING: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl<T: Send + Sync + 'static> Table<T> {
    /// The table of `what` (`the prelude`) that `read` reads.
    pub(crate) const fn new(what: &'static str, read: fn() -> Result<T, CheckError>) -> Table<T> {
        Table { what, read, cell: OnceLock::new() }
    }

    fn cell(&'static self) -> &'static OnceLock<Result<T, CheckError>> {
        checking().map_or(&self.cell, |c| c.cell(std::ptr::from_ref(self) as usize))
    }

    /// The table where it has been read.
    #[inline]
    pub(crate) fn read_before(&'static self) -> Option<&'static T> {
        self.cell().get()?.as_ref().ok()
    }

    /// The table, or the error of reading it: that of the libraries being checked (`check`) where
    /// some are.
    #[inline]
    pub(crate) fn get(&'static self) -> &'static Result<T, CheckError> {
        match (checking(), self.cell.get()) {
            (None, Some(t)) => t,
            _ => self.read_now(self.cell()),
        }
    }

    fn read_now(&'static self, cell: &'static OnceLock<Result<T, CheckError>>) -> &'static Result<T, CheckError> {
        if let Some(t) = cell.get() {
            return t;
        }
        let me = self as *const Table<T> as usize;
        if READING.with_borrow(|r| r.contains(&me)) {
            std::panic::resume_unwind(Box::new(Reentered(me)));
        }
        cell.get_or_init(|| {
            READING.with_borrow_mut(|r| r.push(me));
            let read = std::panic::catch_unwind(self.read);
            READING.with_borrow_mut(|r| r.retain(|t| *t != me));
            match read {
                Ok(t) => t,
                Err(p) if p.downcast_ref::<Reentered>().is_some_and(|r| r.0 == me) => Err(format!("{} is needed while it is read", self.what).into()),
                Err(p) => std::panic::resume_unwind(p),
            }
        })
    }
}

/// What the registered sources read so far declare of one kind, in the order read (`Registry::read_tables`):
/// the place of each stays while more are added.
pub(crate) struct List<T: 'static>(OnceLock<Part<T>>);

struct Part<T> {
    items: Vec<T>,
    next: OnceLock<Box<Part<T>>>,
}

impl<T: Send + Sync + 'static> List<T> {
    pub(crate) const fn new() -> List<T> {
        List(OnceLock::new())
    }

    /// Those of the libraries installed, or of the ones being checked (`check`) where some are.
    #[inline]
    fn cell(&'static self) -> &'static OnceLock<Part<T>> {
        checking().map_or(&self.0, |c| c.cell(std::ptr::from_ref(self) as usize))
    }

    #[inline]
    pub(crate) fn parts(&'static self) -> impl Iterator<Item = &'static [T]> + Clone {
        std::iter::successors(self.cell().get(), |p| p.next.get().map(|n| &**n)).map(|p| &p.items[..])
    }

    #[inline]
    pub(crate) fn iter(&'static self) -> impl Iterator<Item = &'static T> + Clone {
        self.parts().flatten()
    }

    pub(crate) fn len(&'static self) -> usize {
        self.parts().map(<[T]>::len).sum()
    }

    #[inline]
    pub(crate) fn get(&'static self, mut i: usize) -> Option<&'static T> {
        for p in self.parts() {
            match p.get(i) {
                Some(x) => return Some(x),
                None => i -= p.len(),
            }
        }
        None
    }

    /// Adds `items` after the others; by one thread at a time.
    pub(crate) fn add(&'static self, items: Vec<T>) {
        if items.is_empty() {
            return;
        }
        let new = Part { items, next: OnceLock::new() };
        match std::iter::successors(self.cell().get(), |p| p.next.get().map(|n| &**n)).last() {
            Some(last) => _ = last.next.set(Box::new(new)),
            None => _ = self.cell().set(new),
        }
    }
}

/// The libraries `check` reads on this thread, which stand for those installed there, and the
/// tables of them, each by the place of its `Table` or `List`.
struct Checking {
    registry: &'static Registry,
    tables: std::cell::RefCell<FastMap<usize, &'static dyn Any>>,
}

thread_local! {
    static CHECKING: std::cell::Cell<Option<&'static Checking>> = const { std::cell::Cell::new(None) };
}

#[inline]
fn checking() -> Option<&'static Checking> {
    CHECKING.get()
}

/// Whether the libraries read on this thread are those `check` is given.
pub(crate) fn is_checking() -> bool {
    checking().is_some()
}

impl Checking {
    /// What holds the table at the place `at` of these libraries.
    fn cell<C: Default + Send + Sync>(&'static self, at: usize) -> &'static C {
        let mut tables = self.tables.borrow_mut();
        let cell = *tables.entry(at).or_insert_with(|| Box::leak(Box::new(C::default())));
        cell.downcast_ref().expect("the cell of its table")
    }
}

/// `f` with the libraries of `registry` read in place of those installed.
fn checked<R>(registry: Registry, f: impl FnOnce() -> R) -> R {
    struct Back(Option<&'static Checking>);
    impl Drop for Back {
        fn drop(&mut self) {
            CHECKING.set(self.0);
        }
    }
    let c: &'static Checking = Box::leak(Box::new(Checking { registry: Box::leak(Box::new(registry)), tables: Default::default() }));
    let _back = Back(CHECKING.replace(Some(c)));
    f()
}

/// The libraries installed.
#[inline]
pub fn installed() -> &'static Registry {
    match installed_now() {
        Some(r) => r,
        None => not_installed(),
    }
}

/// The libraries installed, where some are.
pub(crate) fn installed_now() -> Option<&'static Registry> {
    match checking() {
        Some(c) => Some(c.registry),
        None => INSTALLED.get().copied(),
    }
}

/// The items of the installed source whose text is `text`, where `install` split it into some.
pub(crate) fn items_of_source(text: &str) -> Option<&'static crate::parse::source::LexedItems<'static>> {
    let s = installed_now()?.sources().find(|s| std::ptr::eq(s.text, text))?;
    let lexed = &s.items_if_read()?.lexed;
    (!lexed.items.is_empty()).then_some(lexed)
}

/// The tokens `install` lexed of the `impl` item at line `line` of the installed source of
/// `module`, where `text` is that item's text in the source.
pub(crate) fn impl_tokens(module: Sym, line: usize, text: &str) -> Option<&'static [crate::parse::lexer::Token<'static>]> {
    let source = installed_now()?.source(module)?;
    let items = source.items_if_read()?;
    let i = items.impls.binary_search_by_key(&line, |i| i.line).ok()?;
    let read = items.impl_read[i].as_ref()?;
    std::ptr::eq(&source.text[items.impls[i].span.clone()], text).then_some(&read.toks[..])
}

/// What `install` read of the `impl` item it lexed as `toks`, and the text `item` as the installed
/// sources hold it, for the rest of the process; where they are those.
pub(crate) fn impl_read(toks: &[crate::parse::lexer::Token<'_>], item: &str) -> Option<(&'static ImplRead, &'static str)> {
    let s = installed_now()?.sources().find(|s| s.text.as_bytes().as_ptr_range().contains(&item.as_ptr()))?;
    let items = s.items_if_read()?;
    let at = item.as_ptr() as usize - s.text.as_ptr() as usize;
    let i = items.impls.binary_search_by_key(&at, |i| i.span.start).ok()?;
    let read = items.impl_read[i].as_ref().filter(|r| std::ptr::eq(&r.toks[..], toks))?;
    Some((read, &s.text[at..at + item.len()]))
}

#[cold]
fn not_installed() -> ! {
    panic!("no libraries are installed: call tenon_lang::install first")
}

/// The declarations of the sources read at the start (`Registry::at_start`), which the prelude is read with.
static FIRST: Table<()> = Table::new("the table of declarations", || {
    let r = installed();
    super::builtins::add_declared(r.read_tables(&r.first)?);
    r.first.iter().for_each(|i| _ = r.sources[*i].read.set(Ok(())));
    Ok(())
});

/// Reads the declarations of the sources read at the start, or gives the error of reading them.
pub(crate) fn read_first() -> Result<(), CheckError> {
    FIRST.get().clone()
}

/// Reads the sources that every program starts with and what they need: their declarations, whose code is then
/// checked, and the prelude.
fn read_start() -> Result<(), CheckError> {
    read_first()?;
    // An error names things as a program sees them, which reads the prelude.
    installed().check_declared(super::builtins::builtins())?;
    crate::parse::source::read_prelude()
}

/// Installs `libs`, in their order, for the rest of the process, after `check`ing them; the
/// language's own library (`tenon_std::library`) is one of them where programs use it. Installing the
/// same libraries again does nothing; others are an error.
pub fn install(libs: Vec<Library>) -> Result<(), Error> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let names: Vec<&'static str> = libs.iter().map(|l| l.name).collect();
    if let Some(r) = INSTALLED.get() {
        let had: Vec<&'static str> = r.libraries.iter().map(|l| l.name).collect();
        if had != names {
            let (had, got) = (had.join(" "), names.join(" "));
            let msg = format!("the libraries {had} are installed; {got} cannot be installed too");
            return Err(Error::new(msg));
        }
        return r.outcome.get().cloned().unwrap_or(Ok(()));
    }
    // Reading every source and the methods of every implementation would make the start of a program much
    // longer, so a release build that runs programs leaves them until first asked for.
    let all = cfg!(debug_assertions) || libs.iter().any(|l| l.declared);
    let mut r = Registry::empty();
    libs.into_iter().for_each(|l| r.add(l));
    r.check_first(all, &[]).map_err(CheckError::error)?;
    let r: &'static Registry = Box::leak(Box::new(r));
    INSTALLED.set(r).unwrap_or_else(|_| unreachable!("installed under the lock"));
    let methods = || if all { crate::types::traits::read_all() } else { Ok(()) };
    let outcome = read_start().and_then(|_| methods()).map_err(CheckError::error);
    r.outcome.set(outcome.clone()).unwrap_or_else(|_| unreachable!("installed under the lock"));
    outcome
}

/// Checks the libraries `libs` as `install` does without installing them: beside the libraries
/// installed, in place of those of their names and modules. Reads every source of theirs, also one
/// no program opens, as a program that imports it does.
pub fn check(libs: &[Library]) -> Result<(), Error> {
    let names: Vec<&str> = libs.iter().map(|l| l.name).collect();
    let modules: Vec<Sym> = libs.iter().flat_map(|l| l.sources.iter().map(|s| s.module)).collect();
    let mut r = INSTALLED.get().map_or_else(Registry::empty, |r| r.without(&names, &modules));
    libs.iter().for_each(|l| r.add(l.copy()));
    r.check_first(false, &modules).map_err(CheckError::error)?;
    let read = || {
        read_start().map_err(CheckError::error)?;
        modules.iter().filter(|m| !installed().opened().contains(m)).try_for_each(|m| crate::parse::source::read_imported(*m))
    };
    checked(r, read)
}

/// `f` where the libraries `libs` alone are installed as in a release build, whose sources are read where first
/// needed, also those without code.
#[cfg(test)]
pub(crate) fn installed_late<R>(libs: &[Library], f: impl FnOnce() -> Result<R, Error>) -> Result<R, Error> {
    let mut r = Registry::empty();
    libs.iter().for_each(|l| r.add(l.copy()));
    r.check_first(false, &[]).map_err(CheckError::error)?;
    checked(r, || {
        read_start().map_err(CheckError::error)?;
        f()
    })
}

impl Registry {
    /// Finds the sources to read at the start (`at_start`) and checks the libraries with them: that the modules
    /// are distinct, that each library opens only its own, and what `check_sources` does.
    fn check_first(&mut self, all: bool, roots: &[Sym]) -> Result<(), CheckError> {
        for (i, e) in self.sources.iter().enumerate() {
            let (name, module) = (e.library.name, e.source.module);
            if let Some(why) = crate::parse::source::module_problem(&module) {
                return Err(format!("library {name}: module {module}: {why}").into());
            }
            if self.place(module) != Some(i) {
                return Err(format!("library {name}: module {module} has two sources").into());
            }
        }
        let opens = self.libraries.iter().flat_map(|l| l.opens.iter().map(move |m| (l, *m)));
        for (l, m) in opens.filter(|(l, _)| self.whole(l)) {
            if !self.sources.iter().any(|e| e.source.module == m && Arc::ptr_eq(&e.library, l)) {
                return Err(format!("library {} opens module {m}, which is none of its sources", l.name).into());
            }
        }
        self.first = self.at_start(all, roots)?;
        check_sources(self, &self.first, true)
    }

    /// Whether `l` has every source it registered: `without` takes some away.
    fn whole(&self, l: &Arc<Registration>) -> bool {
        self.sources.iter().filter(|e| Arc::ptr_eq(&e.library, l)).count() == l.sources
    }
}

/// Checks the sources of `r` at `new`, which are about to be read beside those read before: that every
/// `extern` item, an `impl`'s too, has its code in its library and every code an `extern` item, each once, that
/// the Rust types are those of the `foreign` items of their library, each once, with its carrier and the path
/// its item declares, and that they import only registered sources (`check_imports`). What is registered for no
/// source's item is an error once every source of the library is read. At the `start` every library is checked,
/// also one with none of `new`.
fn check_sources(r: &Registry, new: &[usize], start: bool) -> Result<(), CheckError> {
    for lib in &r.libraries {
        let name = lib.name;
        let theirs = |i: &usize| Arc::ptr_eq(&r.sources[*i].library, lib);
        let new: Vec<usize> = new.iter().copied().filter(theirs).collect();
        if new.is_empty() && !start {
            continue;
        }
        let items = |i: usize| r.sources[i].source.items();
        let read: Vec<usize> = (0..r.sources.len()).filter(theirs).filter(|i| new.contains(i) || matches!(r.sources[*i].read.get(), Some(Ok(())))).collect();
        let every = read.len() == lib.sources;
        for i in &new {
            let s = &r.sources[*i].source;
            let declared = &items(*i)?.declared;
            let mut seen: FastMap<Sym, ()> = FastMap::with_capacity_and_hasher(declared.len(), Default::default());
            if let Some(d) = declared.iter().find(|d| seen.insert(**d, ()).is_some()) {
                return Err(at_extern(s, *d, 1, format!("{} is declared twice", Full::new(s.module, *d))));
            }
        }
        let mut code: Vec<FastMap<Sym, Impl>> = new.iter().map(|_| FastMap::default()).collect();
        // Most code is of the module of the one before.
        let mut last = None;
        for (f, imp) in &lib.defs {
            let place = || (new.iter().position(|i| r.sources[*i].source.module == f.module), r.place(f.module).is_some());
            let (_, (k, registered)) = match last {
                Some((m, at)) if m == f.module => (m, at),
                _ => *last.insert((f.module, place())),
            };
            let undeclared = match k {
                Some(k) if code[k].insert(f.name, imp.clone()).is_some() => return Err(format!("library {name}: the code of {f} is registered twice").into()),
                Some(k) => !items(new[k])?.paths.externs.contains_key(&f.name),
                None => !registered && every,
            };
            if undeclared {
                return Err(format!("library {name}: the code of {f} is registered, and its sources declare no extern {f}").into());
            }
        }
        if lib.declared && let Some((n, _)) = lib.defs.first() {
            return Err(format!("library {name} is declared without code, and the code of {n} is registered").into());
        }
        if lib.declared && let Some(t) = lib.types.first() {
            return Err(format!("library {name} is declared without code, and a Rust type is registered for {}", t.name).into());
        }
        for (i, code) in new.iter().zip(code) {
            let e = &r.sources[*i];
            if let Some(d) = items(*i)?.declared.iter().find(|d| !lib.declared && !code.contains_key(*d)) {
                return Err(format!("library {name}: extern {} has no code: register it", Full::new(e.source.module, *d)).into());
            }
            let _ = e.code.set(code);
        }
        if every || start || new.iter().any(|i| items(*i).is_ok_and(|i| !i.foreign_read.is_empty())) {
            check_types(r, lib, &read, every)?;
        }
    }
    check_imports(r, new)
}

/// Checks the Rust types of the library `lib` against the foreign types of its sources at `read`, all it has
/// where `every` (`check_sources`).
fn check_types(r: &Registry, lib: &Registration, read: &[usize], every: bool) -> Result<(), CheckError> {
    let name = lib.name;
    let mut foreign: Vec<(Full, Carrier, Option<Sym>)> = Vec::new();
    for i in read {
        let s = &r.sources[*i].source;
        foreign.extend(s.items()?.foreign_read.iter().map(|(n, c, p)| (Full::new(s.module, *n), *c, *p)));
    }
    let mut typed: Vec<Full> = Vec::new();
    for t in &lib.types {
        let (n, path) = (t.name, t.path);
        if t.carrier == Carrier::Word && t.in_width.is_none() {
            return Err(format!("library {name}: {path} ({n}) is carried as word: register it with Library::word").into());
        }
        let named: Vec<&(Full, Carrier, Option<Sym>)> = foreign.iter().filter(|(f, ..)| registered_as(*f, name, n)).collect();
        if let [a, b, ..] = named[..] {
            let written = |f: Full| format!("{}.{}", r.source(f.module).map_or("", |s| s.name), f.name);
            return Err(format!("library {name}: {path} ({n}) names the foreign types {} and {}: register it with its source, {} or {}", a.0, b.0, written(a.0), written(b.0)).into());
        }
        if let Some(f) = named.first().map(|f| f.0) {
            if typed.contains(&f) {
                return Err(format!("library {name}: the Rust type of {n} is registered twice").into());
            }
            typed.push(f);
        }
        match named.first().copied() {
            None if every => {
                let what = format!("the foreign type {n}, which its sources do not declare");
                return Err(format!("library {name}: {path} ({n}) is registered for {what}").into());
            }
            Some((_, c, _)) if *c != t.carrier => {
                let (c, rc) = (c.name(), t.carrier.name());
                let rust = format!("{c}; its Rust type {path} is carried as {rc}");
                let msg = format!("the foreign type {n} is carried as {rust}");
                return Err(format!("library {name}: {msg}").into());
            }
            Some((_, _, None)) => {
                return Err(format!("library {name}: the foreign type {n} declares no Rust path: write (foreign @rust {path} ...)").into());
            }
            Some((_, _, Some(d))) if !same_path(d, path) => {
                return Err(format!("library {name}: the foreign type {n} is declared @rust {d}, and its Rust type is {path}").into());
            }
            _ => {}
        }
    }
    if let Some((t, ..)) = foreign.iter().find(|(n, ..)| !lib.declared && !typed.contains(n)) {
        let none = "has no Rust type: register it (Library::foreign)";
        return Err(format!("library {name}: the foreign type {t} {none}").into());
    }
    Ok(())
}

/// The text of the source `text` of the module `module`, as positions name it.
fn named(module: Sym, text: &'static str) -> Text {
    Text::from(text).named(module_path(&module))
}

/// The error `e` at the `nth` item or method of an `impl` that declares the `extern` named `name` in the source
/// `s`.
#[cold]
fn at_extern(s: &Source, name: Sym, nth: usize, e: String) -> CheckError {
    let at = s.items_if_read().and_then(|i| i.extern_text(s.text, name, nth)).and_then(|t| Written::within(&registered_text(s), t));
    CheckError::about(at.as_ref(), e)
}

/// Checks that the sources of `r` at `new` import only registered sources, and each other in no cycle.
fn check_imports(r: &Registry, new: &[usize]) -> Result<(), CheckError> {
    let mut sources: Vec<(&Source, &Items)> = Vec::with_capacity(new.len());
    for i in new {
        let s = &*r.sources[*i].source;
        sources.push((s, s.items()?));
    }
    for (s, items) in &sources {
        for (item, m) in &items.imports {
            if r.place(*m).is_none() {
                let at = item.rfind(m.as_str()).and_then(|k| Written::within(&registered_text(s), &item[k..k + m.len()]));
                let none = || match whole_names(m, r.importable(), &[]) {
                    Some(whole) => format!("import {m}: no source is registered as {m}; {whole}"),
                    None => format!("import {m}: no source is registered as {m}; a registered source imports only registered sources"),
                };
                return Err(CheckError::about(at.as_ref(), r.left_out(m).unwrap_or_else(none)));
            }
        }
    }
    fn visit(at: usize, path: &mut Vec<usize>, done: &mut [bool], next: &dyn Fn(usize) -> Vec<usize>) -> bool {
        if let Some(i) = path.iter().position(|p| *p == at) {
            path.drain(..i);
            path.push(at);
            return true;
        }
        if done[at] {
            return false;
        }
        path.push(at);
        if next(at).into_iter().any(|n| visit(n, path, done, next)) {
            return true;
        }
        path.pop();
        done[at] = true;
        false
    }
    let next = |i: usize| sources[i].1.imports.iter().filter_map(|(_, m)| sources.iter().position(|(s, _)| s.module == *m)).collect();
    let (mut path, mut done) = (Vec::new(), vec![false; sources.len()]);
    for i in 0..sources.len() {
        if visit(i, &mut path, &mut done, &next) {
            let names: Vec<&str> = path.iter().map(|p| sources[*p].0.module.as_str()).collect();
            return Err(format!("library {}: import cycle: {}", sources[path[0]].0.library, names.join(" -> ")).into());
        }
    }
    Ok(())
}

/// Whether a Rust type registered in the library `library` for the name `n`, `NAME` or `SOURCE.NAME`, is that
/// of the foreign type `f`.
fn registered_as(f: Full, library: &str, n: Sym) -> bool {
    match crate::parse::names::qualified(&n) {
        Some((m, n)) => is_module_in(f.module, library, m) && f.name == n,
        None => f.name == n,
    }
}

/// Whether the Rust path `registered` (`rust_path!`) is the path `declared`, written without
/// spaces: equal, a declared `crate::` standing for the crate it is registered from, the type
/// arguments of a generic function registered at them left out.
fn same_path(declared: &str, registered: &str) -> bool {
    if declared == registered {
        return true;
    }
    let (declared, mut registered) = match declared.strip_prefix("crate::") {
        Some(rest) => match registered.split_once("::") {
            Some((_, r)) => (rest, r),
            None => return false,
        },
        None => (declared, registered),
    };
    let r = registered.as_bytes();
    let mut i = 0;
    for d in declared.bytes() {
        while r.get(i) == Some(&b' ') {
            i += 1;
        }
        match r.get(i) {
            Some(c) if *c == d => i += 1,
            _ => return false,
        }
    }
    registered = &registered[i..];
    let rest = registered.trim();
    rest.is_empty() || rest.strip_prefix("::").is_some_and(|r| r.trim_start().starts_with('<') && r.ends_with('>'))
}

/// The Rust path `p` (`rust_path!`) without spaces and without the type arguments a generic
/// function is registered at.
pub(crate) fn plain_path(p: &str) -> String {
    let p: String = p.chars().filter(|c| !c.is_whitespace()).collect();
    match p.find("::<") {
        Some(at) if p.ends_with('>') => p[..at].to_string(),
        _ => p,
    }
}

/// The Rust paths a registered source declares: those of its `extern` items, each with the
/// path its `@rust` writes, and the source's `(rust MODULE)`.
#[derive(Default)]
struct ModulePaths {
    module: Option<Sym>,
    externs: FastMap<Sym, Option<Sym>>,
    /// The Rust paths of the foreign types it declares, by name.
    foreign: FastMap<Sym, Sym>,
}

impl Registry {
    /// The Rust path of the `extern` item of full name `full`: its `@rust PATH`, else `MODULE::NAME`
    /// of its source's `(rust MODULE)` for a name, a method's without its impl, that is a Rust
    /// identifier; none for a name no `extern` item declares.
    pub(crate) fn path_of(&self, full: Full) -> Option<Sym> {
        thread_local! {
            static MADE: std::cell::RefCell<FastMap<Full, Option<Sym>>> = Default::default();
        }
        let m = &self.items_of(full.module)?.paths;
        m.externs.get(&full.name)?.or_else(|| {
            if let Some(p) = MADE.with_borrow(|t| t.get(&full).copied()).filter(|_| !is_checking()) {
                return p;
            }
            let name = method_name(&full.name);
            let p = m.module.zip(rust_ident(name).ok().flatten()).map(|(m, n)| Sym::of_fmt(format_args!("{m}::{n}")));
            if !is_checking() {
                MADE.with_borrow_mut(|t| t.insert(full, p));
            }
            p
        })
    }

    /// The Rust path the `foreign` item of the type `f` declares.
    pub(crate) fn foreign_path(&self, f: Full) -> Option<&'static str> {
        self.items_of(f.module)?.paths.foreign.get(&f.name).map(|p| p.as_str())
    }

    /// Whether the Rust path the `extern` item of full name `full` declares (`path_of`) is
    /// `registered`: else the path it declares, `None` where it declares none.
    fn check_path(&self, full: Full, registered: &str) -> Result<(), Option<String>> {
        let m = &self.items_of(full.module).ok_or(None)?.paths;
        if let Some(Some(p)) = m.externs.get(&full.name) {
            return if same_path(without_args(p), registered) { Ok(()) } else { Err(Some(p.to_string())) };
        }
        let name = method_name(&full.name);
        let (module, name) = m.module.zip(rust_ident(name).ok().flatten()).ok_or(None)?;
        let r = without_args(registered).strip_suffix(&*name).and_then(|r| r.trim_end().strip_suffix("::"));
        match r.is_some_and(|r| same_path(&module, r)) {
            true => Ok(()),
            false => Err(Some(format!("{module}::{name}"))),
        }
    }
}

/// The Rust path `r` (`rust_path!`) without the type arguments a generic function is
/// registered at.
fn without_args(r: &str) -> &str {
    let r = r.trim_end();
    match r.find('<') {
        Some(i) if r.ends_with('>') => r[..i].trim_end().strip_suffix("::").map_or(r, str::trim_end),
        _ => r,
    }
}

/// The name of a method `(TRAIT TYPE).NAME` without its impl, any other name as it is.
fn method_name(name: &str) -> &str {
    name.rsplit_once(").").map_or(name, |(_, n)| n)
}

/// The Rust identifier a path or method gets for the name `name` where no `@rust` names it:
/// `name`, or `r#name` for a Rust keyword; `None` where it is no identifier; an error for the
/// keywords that have no raw form.
pub(crate) fn rust_ident(name: &str) -> Result<Option<std::borrow::Cow<'_, str>>, String> {
    const RAW: &[&str] = &[
        "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let",
        "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "static", "struct", "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "where",
        "while", "yield",
    ];
    let ident = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') && name != "_";
    match name {
        _ if !ident => Ok(None),
        "self" | "Self" | "super" | "crate" => Err(format!("{name} is a Rust keyword with no raw form r#{name}")),
        _ if RAW.contains(&name) => Ok(Some(format!("r#{name}").into())),
        _ => Ok(Some(name.into())),
    }
}

/// Reads of `items`, those of a source `text`, its `extern` items, the heads of its `impl` items and of their
/// `extern` methods, its foreign types and the Rust paths it writes.
fn read_names(text: &'static str, items: &mut Items) -> Result<(), CheckError> {
    use crate::parse::lexer::lex;
    use crate::parse::reader::{foreign_item_static, impl_head, impl_head_static, rust_item_static};
    let at = |src: &str, e: String| CheckError::about(Some(&written(src)), e);
    if let Some(i) = items.rust.get(1) {
        return Err(at(&text[i.span.clone()], "a source has one (rust MODULE)".into()));
    }
    let module_path = items.rust.first().map(|i| items.read_item(text, i, rust_item_static)).transpose()?;
    for i in &items.crates {
        let c = items.read_item(text, i, crate::parse::reader::crate_item)?;
        if items.crate_read.iter().any(|d| d.name == c.name) {
            return Err(at(&text[i.span.clone()], format!("crate \"{}\" is written twice", c.name)));
        }
        items.crate_read.push(c);
    }
    items.read_fixities(text)?;
    let mut own = ModulePaths { module: module_path, externs: FastMap::default(), foreign: FastMap::default() };
    items.read_externs(text)?;
    let unnamed = |name: &str| matches!(rust_ident(crate::parse::lexer::written_name(name)), Ok(None));
    let symbol = |name: Sym| format!("extern {name}: {} is no Rust name: write @rust PATH", crate::parse::lexer::written_name(&name));
    let keyword = |name: &str, e: String| format!("extern {name}: {e}: write @rust PATH");
    for (e, i) in items.read.iter_mut().zip(&items.externs) {
        let src = &text[i.span.clone()];
        items.declared.push(e.name);
        if e.path.is_none() && unnamed(&e.name) {
            return Err(at(src, symbol(e.name)));
        }
        if e.path.is_none() && own.module.is_some() {
            rust_ident(&e.name).map_err(|r| at(src, keyword(&e.name, r)))?;
        }
        own.externs.insert(e.name, e.path.take());
    }
    for i in &items.impls {
        // Read from its text, as the prelude's reading of it does.
        let src = &text[i.span.clone()];
        let here = |e: CheckError| e.at(Some(&written(src)));
        let item = src;
        let head_part = crate::types::traits::impl_head_part(item);
        let whole = items.lexed.at(i.span.start).map_or_else(|| lex(src).ok(), |t| Some(t.to_vec())).filter(|_| !head_part.contains('"'));
        let (attrs, written_tr, head) = match &whole {
            Some(t) => impl_head_static(t, src),
            None => impl_head(&lex(head_part).map_err(here)?, head_part),
        }
        .map_err(here)?;
        let spaced = whole.as_deref().map_or_else(|| crate::types::traits::spaced(item), crate::types::traits::spaced_tokens);
        // Without a string, the parentheses of the tokens are those of the text.
        let texts = (whole.is_none() || spaced || item.contains('"')).then(|| crate::types::traits::inner_items(item, 1));
        let (ranges, stray) = whole.as_deref().map(|t| crate::types::traits::inner_token_ranges(t, 1)).filter(|(p, _)| texts.as_ref().is_none_or(|s| p.len() == s.len())).unzip();
        let parts: Option<Vec<&[crate::parse::lexer::Token<'static>]>> = ranges.as_ref().map(|rs| rs.iter().map(|r| &whole.as_deref().expect("the tokens of the parts")[r.clone()]).collect());
        let count = parts.as_ref().map_or_else(|| texts.as_ref().map_or(0, Vec::len), Vec::len);
        let mut read = Vec::new();
        for j in 0..count {
            let is_extern = match (&parts, &texts) {
                (_, Some(s)) => s[j].starts_with("(extern"),
                (Some(p), None) => crate::types::traits::starts_extern(p[j]),
                (None, None) => false,
            };
            if !is_extern {
                continue;
            }
            let mut e = match &parts {
                Some(p) => crate::parse::reader::extern_head_static(p[j], src),
                None => {
                    let sub = texts.as_ref().expect("the items as written")[j];
                    crate::parse::reader::extern_head(&lex(sub).map_err(here)?, sub)
                }
            }
            .map_err(here)?;
            let method = || match (&parts, &texts) {
                (Some(p), _) => &src[p[j][0].start as usize..p[j][p[j].len() - 1].end as usize],
                (_, s) => s.as_ref().map_or(src, |s| s[j]),
            };
            if e.path.is_none() && unnamed(&e.name) {
                return Err(at(method(), symbol(e.name)));
            }
            if e.path.is_none() && own.module.is_some() {
                rust_ident(&e.name).map_err(|r| at(method(), keyword(&e.name, r)))?;
            }
            let name = method_key(written_tr, head, e.name);
            items.declared.push(name);
            own.externs.insert(name, e.path.take());
            read.push(e);
        }
        drop(parts);
        let read = match (whole, ranges) {
            // With a stray token it is read again, for the error at its place.
            (Some(toks), Some(parts)) if stray.flatten().is_none() => Some(ImplRead { toks, attrs, tr: written_tr, head, parts, externs: read, spaced }),
            _ => None,
        };
        items.impl_read.push(read);
    }
    for i in &items.foreign {
        let src = &text[i.span.clone()];
        let f = items.read_item(text, i, foreign_item_static)?;
        let unknown = || at(&src[src.rfind(f.carrier.as_str()).unwrap_or(0)..], format!("{}: unknown carrier {}", f.name, f.carrier));
        let carrier = Carrier::named(&f.carrier).ok_or_else(unknown)?;
        let ident = match (own.module, f.path) {
            (Some(_), None) => rust_ident(&f.name).map_err(|e| at(src, format!("foreign {}: {e}: write @rust PATH", f.name)))?,
            _ => None,
        };
        let path = f.path.or_else(|| own.module.zip(ident).map(|(m, i)| Sym::of_fmt(format_args!("{m}::{i}"))));
        if let Some(p) = path {
            own.foreign.insert(f.name, p);
        }
        items.foreign_read.push((f.name, carrier, path));
    }
    items.paths = own;
    Ok(())
}

/// Checks that the code of the `extern` item declared `sig` fits it: it gives a `Tail` where a
/// parameter is `@tail`, is glue (`Library::glue`) where a parameter is `@rust TYPE`, `@mut` or `@closure`, and runs a
/// typed host function as `check_rust` checks.
fn check_code(sig: &Sig, full: Full, imp: &Impl) -> Result<(), String> {
    let tails = sig.params.iter().any(|p| p.tail);
    if let Impl::Native(f) = imp
        && !f.glue()
        && let Some((attr, p)) = sig.params.iter().chain(&sig.last).find_map(|p| match p {
            p if p.rust.is_some() => Some(("@rust", p)),
            p if p.mutable => Some(("@mut", p)),
            p if p.closure => Some(("@closure", p)),
            _ => None,
        })
    {
        return Err(format!(
            "{}: {attr} {}: its code is a host function written for the language, which takes the language's values; {attr} is for a library declared by its source alone",
            sig.decl_full(),
            p.name
        ));
    }
    match imp {
        Impl::Native(f) if tails && f.choose().is_none() => {
            let how = "a parameter is @tail, so its code is a typed host function that gives a Tail";
            return Err(format!("{}: {how}", sig.decl_full()));
        }
        Impl::Native(f) if !tails && f.choose().is_some() => {
            let how = "its code gives a Tail, so a function parameter is @tail";
            return Err(format!("{}: {how}", sig.decl_full()));
        }
        _ => {}
    }
    check_rust(sig, full, imp)
}

/// Checks that each trait a constraint of `sig` names declares its Rust trait, and that the
/// typed host function `imp` runs, where it runs one, is the one at the Rust path its item
/// declares, takes a dictionary for each constraint (but one on the type of a parameter
/// `x:a...` whose arguments each have a type of their own, which come with theirs) after the
/// context, then the carriers, functions, and Rust types of foreign types that `sig` declares,
/// and gives what it declares.
pub(crate) fn check_rust(sig: &Sig, full: Full, imp: &Impl) -> Result<(), String> {
    if let Some((_, t)) = sig.wheres.iter().find(|(_, t)| t.rust.is_none()) {
        return Err(format!("{}: trait {} declares no Rust trait: write (trait @rust PATH ({} a) ...) in its source", sig.decl_full(), t.full(), t.name));
    }
    let Impl::Native(f) = imp else { return Ok(()) };
    let Some(typed) = f.typed() else { return Ok(()) };
    let bad = |what: String| Err(format!("{}: {} ({}) {what}", sig.decl_full(), typed.path, typed.sig));
    let without = |r: &RustSum| crate::types::sums::held_sum(*r).is_none() && typed.params.iter().chain([&typed.result]).any(|s| has_sum(s, *r));
    if let Some(r) = RustSum::ALL.iter().find(|r| without(r)) {
        return bad(format!("takes or gives {} {1}, and no installed source declares a type @rust {1}", if *r == RustSum::Option { "an" } else { "a" }, r.name()));
    }
    if let Some(i) = typed.params.iter().position(|s| *s == Shape::Cx) {
        return bad(format!("takes the context as parameter {}: a host function takes it first", i + 1));
    }
    let each = sig.each();
    let dicts = sig.wheres.iter().filter(|(v, _)| Some(*v) != each).count();
    let taken = typed.params.iter().take_while(|s| **s == Shape::Dict).count();
    if taken != dicts || typed.params[taken..].contains(&Shape::Dict) {
        return bad(format!("takes {taken} dictionaries right after the context; it takes one for each constraint of the declaration, {dicts}"));
    }
    let given = &typed.params[taken..];
    let declared: Vec<&crate::types::Param> = sig.params.iter().chain(&sig.last).collect();
    if declared.len() != given.len() {
        return bad(format!("takes {} parameters", given.len()));
    }
    let mut params = given.iter().zip(&declared).enumerate();
    if let Some((i, (s, _))) = params.find(|(_, (s, p))| !fits_param(s, p, each)) {
        return bad(format!("takes {s} as parameter {}", i + 1));
    }
    let gives = match &typed.result {
        Shape::Tail(a) => sig.params.iter().filter(|p| p.tail).all(|p| p.ty.one_param().is_some_and(|(x, _)| fits(a, x))),
        r => fits(r, &sig.result),
    };
    if !gives {
        return bad(format!("gives {}", typed.result));
    }
    for (i, (s, p)) in given.iter().zip(&declared).enumerate() {
        let applied = || sig.wheres.iter().find(|(v, _)| Some(*v) == each).and_then(|(_, t)| applied_misfit(s, t));
        match misfit(s, &p.ty, false).or_else(applied) {
            Some((false, what)) => return bad(format!("takes as parameter {} {what}", i + 1)),
            Some((true, what)) => return bad(format!("gives parameter {} {what}", i + 1)),
            None => {}
        }
    }
    if let Some((_, what)) = misfit(&typed.result, &sig.result, true) {
        return bad(format!("gives {what}"));
    }
    match installed().check_path(full, typed.path) {
        Ok(()) => Ok(()),
        Err(None) => bad("is registered, and its item declares no Rust path: write (rust MODULE) in its source or @rust PATH on it".into()),
        Err(Some(p)) => bad(format!("is registered, and its item declares the Rust path {p}")),
    }
}

/// Whether a host function's parameter of the shape `s` takes the arguments of `p`: a
/// parameter written `...` takes them as a slice, a `@tail` one as a `TailParam`, one whose
/// arguments each have a type of their own (of the variable `each`) as values with their
/// dictionaries.
fn fits_param(s: &Shape, p: &crate::types::Param, each: Option<u32>) -> bool {
    match (s, p.rep, &p.ty) {
        _ if p.literal == Some(crate::types::OfLiteral::Text) => match s {
            Shape::Ref(s) => matches!(**s, Shape::Str(..)),
            Shape::Str(id, _) => of_carrier(*id),
            _ => false,
        },
        (Shape::TailParam(a), _, t) if let Some((x, _)) = t.one_param() => p.tail && fits(a, x),
        (Shape::TailParam(_), ..) => false,
        _ if p.tail => false,
        (Shape::Many(a), crate::types::Rep::Many, Ty::Var(v)) if Some(*v) == each => matches!(**a, Shape::Apply(_)),
        (Shape::Many(s), crate::types::Rep::Many, t) => fits(s, t),
        (Shape::Many(_), ..) | (_, crate::types::Rep::Many, _) => false,
        // A call has no value of it.
        (Shape::Any | Shape::Ref(_), _, Ty::Fn(..)) => false,
        (s, _, t) => fits(s, t),
    }
}

/// Whether values of the shape `s` hold one of the Rust type `r`.
fn has_sum(s: &Shape, r: RustSum) -> bool {
    let has = |s: &Shape| has_sum(s, r);
    match s {
        Shape::Opt(a) => r == RustSum::Option || has(a),
        Shape::Res(a, b) => r == RustSum::Result || has(a) || has(b),
        Shape::Cond(a) | Shape::Many(a) | Shape::TailParam(a) | Shape::Tail(a) | Shape::Apply(a) | Shape::Ref(a) => has(a),
        Shape::Step(a, b) => has(a) || has(b),
        Shape::Tuple(ss) | Shape::Obj(_, _, ss) => ss.iter().any(has),
        Shape::Any | Shape::Word(..) | Shape::Float(..) | Shape::Str(..) | Shape::Cx | Shape::Dict | Shape::Nothing => false,
    }
}

/// The type of the value a function of the parameters `ps` is given.
fn given(ps: &crate::types::Tys) -> Ty {
    match &ps[..] {
        [p] => p.clone(),
        _ => Ty::Tuple(ps.clone()),
    }
}

/// Whether Rust values of the shape `s` are the values of the type `t`.
fn fits(s: &Shape, t: &Ty) -> bool {
    let carried = |c: Carrier| matches!(t, Ty::Foreign(e, _) if e.ty().carrier == c);
    match (s, t) {
        (Shape::Any, _) => true,
        (Shape::Ref(s), t) => fits(s, t),
        (Shape::Nothing, t) => *t == Ty::Nothing,
        (Shape::Opt(s), t) => t.opt_of().is_some_and(|x| fits(s, x)),
        (Shape::Res(a, b), t) => t.result_of().is_some_and(|(x, e)| fits(a, x) && fits(b, e)),
        (Shape::Tuple(ss), Ty::Tuple(ts)) => {
            ss.len() == ts.len() && ss.iter().zip(ts.iter()).all(|(s, t)| fits(s, t))
        }
        (Shape::Word(..), _) => carried(Carrier::Word),
        (Shape::Float(..), _) => carried(Carrier::Float),
        (Shape::Str(..), _) => carried(Carrier::Str),
        (Shape::Obj(id, _, ss), Ty::Foreign(e, args)) => {
            let rust = installed().rust_type(*e);
            let args_fit = ss.is_empty() || ss.len() == args.len() && ss.iter().zip(args.iter()).all(|(s, a)| fits(s, a));
            carried(Carrier::Obj) && rust.is_some_and(|r| r.id == *id) && args_fit
        }
        // One of several parameters is given a tuple of them.
        (Shape::Step(a, b), Ty::Fn(ps, y)) => fits(a, &given(ps)) && fits(b, y),
        (Shape::Cond(a), Ty::Fn(ps, y)) => fits(a, &given(ps)) && y.carrier() == Some(Carrier::Word),
        _ => false,
    }
}

/// Where Rust values of the shape `s`, which fits the type `t` (`fits`), are not the values of `t`:
/// the Rust type and why, and whether the host function gives them, as `gives` says of the whole:
/// a number is of the Rust type registered for its type alone; a Rust type of a library's own
/// holds only the type registered with it; a type of the carrier `str` held as another Rust type
/// than `Arc<str>` is only that.
fn misfit(s: &Shape, t: &Ty, gives: bool) -> Option<(bool, String)> {
    match (s, t) {
        (Shape::Ref(s), _) => misfit(s, t, gives),
        (Shape::Opt(s), _) => t.opt_of().and_then(|x| misfit(s, x, gives)),
        (Shape::Res(a, b), _) => t.result_of().and_then(|(x, e)| misfit(a, x, gives).or_else(|| misfit(b, e, gives))),
        (Shape::Tuple(ss), Ty::Tuple(ts)) | (Shape::Obj(_, _, ss), Ty::Foreign(_, ts)) => ss.iter().zip(ts.iter()).find_map(|(s, t)| misfit(s, t, gives)),
        (Shape::Many(s), _) => misfit(s, t, gives),
        (Shape::Step(a, b), Ty::Fn(ps, y)) => misfit(a, &given(ps), !gives).or_else(|| misfit(b, y, gives)),
        (Shape::Cond(a), Ty::Fn(ps, _)) | (Shape::TailParam(a), Ty::Fn(ps, _)) => misfit(a, &given(ps), !gives),
        (Shape::Word(id, name) | Shape::Float(id, name) | Shape::Str(id, name), Ty::Foreign(e, _)) => {
            let held = installed().rust_type(*e).filter(|r| r.id != *id)?;
            let why = match s {
                Shape::Word(..) | Shape::Float(..) => format!("{t} is {}", held.path),
                _ if s.library_own() => "a Rust type of the host's own holds only the type registered with it".to_string(),
                Shape::Str(..) if held.id != TypeId::of::<Arc<str>>() => format!("{t} is held as {}, not as Arc<str>", held.path),
                _ => return None,
            };
            Some((gives, format!("{name} for {t}: {why}")))
        }
        _ => None,
    }
}

/// `misfit` of the `R` of the parameter `&[&dyn Apply<R>]` of shape `s`, what each method of one
/// parameter of the trait `t` gives.
fn applied_misfit(s: &Shape, t: &crate::types::traits::Trait) -> Option<(bool, String)> {
    let Shape::Many(a) = s else { return None };
    let Shape::Apply(r) = &**a else { return None };
    t.methods.iter().filter(|m| m.sig.params.len() + m.sig.last.iter().count() == 1).find_map(|m| match fits(r, &m.sig.result) {
        true => misfit(r, &m.sig.result, false),
        false => Some((false, format!("{r} for {}, which {} gives", m.sig.result, m.name))),
    })
}

/// What a library's `on_start` is given: the global variables of the program starting, those
/// of code compiled to Rust where it is that program.
pub struct Start(Option<&'static [(Full, Global)]>);

impl Start {
    /// The global variable of full name `full` where the program defines it; of a compiled
    /// program, one whose type holds no function value.
    pub fn global(&self, full: Full) -> Option<Global> {
        match self.0 {
            None => crate::interp::vars::defined_at(full).map(|i| Global(GlobalAt::Var(i))),
            Some(gs) => gs.iter().find(|(n, _)| *n == full).map(|(_, g)| *g),
        }
        .map(Global::handed)
    }
}

/// A global variable a program defines (`Start::global`, `Compiled::global`): one of the
/// in-process run's table, or of code compiled to Rust.
#[derive(Clone, Copy, Debug)]
pub struct Global(pub(crate) GlobalAt);

#[derive(Clone, Copy)]
pub(crate) enum GlobalAt {
    Var(usize),
    /// The variable of that number of compiled code, a number in the cell.
    Word(usize, &'static std::thread::LocalKey<crate::rt::WordCell>),
    /// The variable of that number of compiled code of another type, read and bound as a value,
    /// and whether a host was handed it (`Global::handed`).
    Value(usize, fn() -> crate::interp::eval::Value, fn(crate::interp::eval::Value), &'static std::sync::atomic::AtomicBool),
}

impl std::fmt::Debug for GlobalAt {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            GlobalAt::Var(i) => write!(f, "Var({i})"),
            GlobalAt::Word(i, _) => write!(f, "Word({i})"),
            GlobalAt::Value(i, ..) => write!(f, "Value({i})"),
        }
    }
}

impl Global {
    pub(crate) const fn compiled(i: usize, cell: &'static std::thread::LocalKey<crate::rt::WordCell>) -> Global {
        Global(GlobalAt::Word(i, cell))
    }

    pub(crate) const fn compiled_value(i: usize, read: fn() -> crate::interp::eval::Value, bind: fn(crate::interp::eval::Value), handed: &'static std::sync::atomic::AtomicBool) -> Global {
        Global(GlobalAt::Value(i, read, bind, handed))
    }

    /// It, noted as handed to a host, which may read it during any call: a run then copies the
    /// variable where it would take its value out (`docs/host.md` 10.5).
    pub(crate) fn handed(self) -> Global {
        match self.0 {
            GlobalAt::Var(i) => crate::interp::vars::read_by_host(i),
            GlobalAt::Value(.., h) => h.store(true, std::sync::atomic::Ordering::Relaxed),
            GlobalAt::Word(..) => {}
        }
        self
    }

    /// The number it holds in the scope under way; `None` where it holds none, as outside any
    /// run.
    #[inline]
    pub fn word(self) -> Option<u64> {
        match self.0 {
            GlobalAt::Var(i) => crate::interp::vars::get(i),
            GlobalAt::Word(_, c) => c.with(crate::rt::WordCell::held),
            GlobalAt::Value(_, read, ..) => match read() {
                crate::interp::eval::Value::Word(n) => Some(n),
                _ => None,
            },
        }
    }

    /// The value it holds in the scope under way, a placeholder where it holds none.
    pub fn value(self) -> crate::interp::eval::Value {
        match self.0 {
            GlobalAt::Var(i) => crate::interp::vars::value(i),
            GlobalAt::Word(..) => self.word().map_or(crate::interp::eval::Value::Nothing, crate::interp::eval::Value::Word),
            GlobalAt::Value(_, read, ..) => read(),
        }
    }

    /// `f` with the variable holding `v`, as an assignment in a sequence of its own would run
    /// it: the value it held comes back after `f`.
    pub fn with<R>(self, v: crate::interp::eval::Value, f: impl FnOnce() -> R) -> R {
        match self.0 {
            GlobalAt::Var(i) => crate::interp::vars::in_scope(|| {
                crate::interp::vars::bind(i, v);
                f()
            }),
            GlobalAt::Word(i, c) => {
                let _scope = crate::rt::scope::Scope::open();
                crate::rt::scope::set_word(i, c, super::rep::word(&v));
                f()
            }
            GlobalAt::Value(_, _, bind, _) => {
                let _scope = crate::rt::scope::Scope::open();
                bind(v);
                f()
            }
        }
    }
}

/// Runs the `on_start` of each library, as a program starts.
pub(crate) fn start() {
    for f in installed().libraries.iter().filter_map(|l| l.on_start.as_ref()) {
        f(&Start(None));
    }
}

/// Whether a library installed has an `on_start`.
pub(crate) fn starts() -> bool {
    INSTALLED.get().is_some_and(|r| r.libraries.iter().any(|l| l.on_start.is_some()))
}

/// Runs the `on_start` of each library installed, as a program compiled to Rust whose global
/// variables hosts read are `globals` starts.
pub(crate) fn start_compiled(globals: &'static [(Full, Global)]) {
    if let Some(r) = INSTALLED.get() {
        for f in r.libraries.iter().filter_map(|l| l.on_start.as_ref()) {
            f(&Start(Some(globals)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{List, Table, for_every_program, modules_written};

    static NUMBERS: List<u32> = List::new();

    #[test]
    fn a_list_keeps_the_places_of_what_it_has() {
        assert_eq!((NUMBERS.len(), NUMBERS.get(0)), (0, None));
        let first = {
            NUMBERS.add(vec![5, 6]);
            NUMBERS.get(1).unwrap()
        };
        NUMBERS.add(Vec::new());
        NUMBERS.add(vec![7]);
        NUMBERS.add(vec![8, 9]);
        assert_eq!(NUMBERS.iter().copied().collect::<Vec<_>>(), [5, 6, 7, 8, 9]);
        assert_eq!((0..6).map(|i| NUMBERS.get(i).copied()).collect::<Vec<_>>(), [Some(5), Some(6), Some(7), Some(8), Some(9), None]);
        assert!(std::ptr::eq(first, NUMBERS.get(1).unwrap()));
        assert_eq!((NUMBERS.len(), NUMBERS.parts().count()), (5, 3));
    }

    #[test]
    fn what_holds_in_every_program_is_found_in_the_text() {
        for t in ["(type @written \"_?\" (o a) <n | s: a>)", "(type @rust Option (o a) <n>)", "(type @ # why\n # more\n rust\n  Option (o a) <n>)", "(trait @equality (eq a))", "(trait @rust a::B @order (o a))", "(trait @display (s a))"] {
            assert!(for_every_program(t), "{t}");
        }
        for t in ["", "@", "(extern @pure @rust a::Option (f) num)", "(type @derive eq t <a>)", "written equality", "(def @export @junction (a s x) (s x))"] {
            assert!(!for_every_program(t), "{t}");
        }
    }

    #[test]
    fn the_modules_a_text_names_are_found() {
        let of = |t| modules_written(t).collect::<Vec<_>>();
        assert_eq!(of("(extern (f x:std.num.num y:[a.b.t]... z:m.t...) lib.w.u) # é.ü"), ["std.num", "a.b", "m", "lib.w"]);
        assert_eq!(of("x:a.t"), ["a"]);
        assert_eq!(of("a... . x:num... 1. End.\n# a.b"), ["a"]);
        assert!(of("no dot").is_empty());
    }

    static LOOP: Table<u32> = Table::new("the loop", || LOOP.get().clone().map(|n| n + 1));
    static AFTER: Table<u32> = Table::new("the table after the loop", || LOOP.get().clone());

    #[test]
    fn a_table_asked_for_while_it_is_read_is_an_error() {
        for t in [&AFTER, &LOOP] {
            assert_eq!(t.get().as_ref().unwrap_err().message(), "the loop is needed while it is read");
        }
    }
}
