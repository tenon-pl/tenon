//! The aliases the registered sources declare by `(type ...)` items, as the sources' own
//! declarations name them: their `extern` items, the methods of their traits and the notations
//! are read before the prelude, which reads the sources as programs, so a name in one of them
//! is looked up here, among the items, not in a parse.

use super::Ty;
use crate::error::CheckError;
use crate::host::registry::{Item, Source};
use crate::sym::{Full, Sym};
use std::rc::Rc;
use std::sync::OnceLock;

/// An alias a registered source declares: its full name, its parameters, its
/// notation, its item in its source, and its type, read where first named.
pub(crate) struct Declared {
    full: Full,
    params: Vec<Sym>,
    written: Option<String>,
    item: (&'static Source, &'static Item),
    ty: OnceLock<Result<Ty, CheckError>>,
}

/// The aliases the source `s` declares, in their order.
pub(crate) fn of_source(s: &'static Source) -> Result<Vec<Declared>, CheckError> {
    let module = Sym::of_static(s.module);
    let mut out: Vec<Declared> = Vec::with_capacity(s.items.types.len());
    for item in &s.items.types {
        let read = s.read_item(item, |toks, src| {
            let t = crate::parse::reader::type_item(toks, src)?;
            if let Some(d) = out.iter().find(|d| d.full.name == t.name) {
                return Err(s.defined_at(d.item.1, t.name));
            }
            crate::types::head_params(&t.name, &t.params, t.at.names.get(1..).unwrap_or_default())?;
            if crate::host::registry::installed_now().is_some() && crate::types::read_foreign_types().is_ok() && crate::types::Elem::of(module, t.name).is_some() {
                return Err(CheckError::about(t.at.names.first(), format!("type {} is a foreign type of module {module}", t.name)));
            }
            Ok(Declared { full: Full::new(module, t.name), params: t.params, written: t.written, item: (s, item), ty: OnceLock::new() })
        })?;
        out.push(read);
    }
    Ok(out)
}

static INSTALLED: crate::host::registry::Table<Vec<Declared>> = crate::host::registry::Table::new("the type definitions", || {
    let mut out = Vec::new();
    for s in crate::host::registry::installed().sources() {
        out.extend(of_source(s)?);
    }
    Ok(out)
});

/// The aliases of the installed sources, or the error of reading their items.
pub(crate) fn read_installed() -> Result<(), CheckError> {
    INSTALLED.get().as_ref().map(|_| ()).map_err(CheckError::clone)
}

/// Reads the type of every alias of the installed sources: the first error of one.
pub(crate) fn read_types() -> Result<(), CheckError> {
    installed().iter().try_for_each(|d| ty(d, &(d.full.module, None, installed_opens(d.full.module))).map(|_| ()))
}

fn installed() -> &'static [Declared] {
    match crate::host::registry::installed_now() {
        Some(_) => INSTALLED.get().as_ref().map_or(&[], Vec::as_slice),
        None => &[],
    }
}

/// The module whose declarations are read, the aliases of its items where they are not those of
/// an installed source, and the modules its imports open.
type Scope = (Sym, Option<Rc<[Declared]>>, Rc<[Sym]>);

thread_local! {
    static SCOPES: std::cell::RefCell<Vec<Scope>> = const { std::cell::RefCell::new(Vec::new()) };
    static READING: std::cell::RefCell<Vec<Full>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `f` with the names of types read as the declarations of the module `module` name them, its
/// own aliases `own` where given, else those of its installed source.
pub(crate) fn reading<R>(module: Sym, own: Option<Rc<[Declared]>>, f: impl FnOnce() -> R) -> R {
    reading_opens(module, own, installed_opens(module), f)
}

/// The modules the installed source of `module` opens; none where it is not installed.
fn installed_opens(module: Sym) -> Rc<[Sym]> {
    crate::host::registry::installed_now().and_then(|r| r.opens_of(module)).unwrap_or(&[]).into()
}

/// `reading`, the declarations seeing the modules `opens`.
pub(crate) fn reading_opens<R>(module: Sym, own: Option<Rc<[Declared]>>, opens: Rc<[Sym]>, f: impl FnOnce() -> R) -> R {
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            SCOPES.with_borrow_mut(|s| s.pop());
        }
    }
    SCOPES.with_borrow_mut(|s| s.push((module, own, opens)));
    let _pop = Pop;
    f()
}

/// `f` read outside the declarations being read, as a source's items are.
pub(crate) fn outside<R>(f: impl FnOnce() -> R) -> R {
    struct Back(Vec<Scope>);
    impl Drop for Back {
        fn drop(&mut self) {
            SCOPES.with_borrow_mut(|s| *s = std::mem::take(&mut self.0));
        }
    }
    let _back = Back(SCOPES.with_borrow_mut(std::mem::take));
    f()
}

fn scope() -> Option<Scope> {
    SCOPES.with_borrow(|s| s.last().cloned())
}

/// The alias of full name `f` as the scope `(module, own)` sees it.
fn find(f: Full, (module, own, _): &Scope) -> Option<&Declared> {
    match own {
        Some(own) if f.module == *module => own.iter().find(|d| d.full == f),
        _ => installed().iter().find(|d| d.full == f),
    }
}

/// The modules whose names the declarations of the scope `s` write without a module: its own and
/// those its imports open.
fn visible(s: &Scope) -> impl Iterator<Item = Sym> + '_ {
    let module = s.0;
    std::iter::once(module).chain(s.2.iter().copied().filter(move |m| *m != module))
}

/// Where declarations are read, whether they see the module `m`, its names written without a
/// module; `None` elsewhere.
pub(crate) fn sees(m: Sym) -> Option<bool> {
    let s = scope()?;
    Some(visible(&s).any(|v| v == m))
}

/// The modules the scope `s` sees whose alias or foreign type the type name `n` written without a
/// module names: its own module alone where it has one, else those its imports open that do.
fn having(s: &Scope, n: Sym) -> Vec<Sym> {
    let has = |m: Sym| find(Full::new(m, n), s).is_some() || crate::types::has_foreign(m, n);
    match has(s.0) {
        true => vec![s.0],
        false => visible(s).filter(|m| has(*m)).collect(),
    }
}

/// Where declarations are read, the modules a type name `n` written without a module names a type
/// of (`having`); `None` elsewhere.
pub(crate) fn types_having(n: Sym) -> Option<Vec<Sym>> {
    scope().map(|s| having(&s, n))
}

/// The modules the declarations of the scope `s` name with a module: their own and those its source imports,
/// itself or through others.
fn reached(s: &Scope) -> Vec<Sym> {
    let mut out: Vec<Sym> = visible(s).collect();
    let mut i = 0;
    while i < out.len() {
        for m in crate::host::registry::installed_now().map_or_else(Vec::new, |r| r.imports_of(out[i])) {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        i += 1;
    }
    out
}

/// Where declarations are read, the modules the name `w.n` written there names the `n` of, `has` telling which
/// have it (`names::by_tail`), else the module `w` of any source; `None` elsewhere.
pub(crate) fn at(w: Sym, has: impl Fn(Sym) -> bool) -> Option<Vec<Sym>> {
    let s = scope()?;
    Some(match crate::parse::names::by_tail(&w, s.0, reached(&s), &has) {
        none if none.is_empty() && has(w) => vec![w],
        found => found,
    })
}

/// `at` of the alias or foreign type `m.n`.
pub(crate) fn types_at(m: Sym, n: Sym) -> Option<Vec<Sym>> {
    let s = scope()?;
    at(m, |o| find(Full::new(o, n), &s).is_some() || crate::types::has_foreign(o, n))
}

/// Where declarations are read, the type `f` written with as little of its module's name as names it there;
/// `None` elsewhere.
pub(crate) fn shown_full(f: Full) -> Option<String> {
    let s = scope()?;
    let all = reached(&s);
    if !all.contains(&f.module) {
        return Some(f.to_string());
    }
    let has = |m: Sym| m == f.module || find(Full::new(m, f.name), &s).is_some() || crate::types::has_foreign(m, f.name);
    Some(Full::new(Sym::of(crate::parse::names::shortest(f.module, s.0, &all, has)), f.name).to_string())
}

/// Where declarations are read, the module whose declarations they are; `None` elsewhere.
pub(crate) fn own() -> Option<Sym> {
    scope().map(|s| s.0)
}

/// An alias a name names: its full name, its parameters and its type.
type Alias = (Full, Vec<Sym>, Ty);

/// Where declarations are read, the alias the written name `w` names; `None` elsewhere.
pub(crate) fn lookup(w: &str) -> Option<Result<Option<Alias>, CheckError>> {
    let s = scope()?;
    let written = crate::parse::names::qualified(w);
    let found: Vec<Full> = match written {
        Some((m, n)) => {
            let n = Sym::of(n);
            types_at(Sym::of(m), n)?.into_iter().map(|m| Full::new(m, n)).collect()
        }
        None => having(&s, Sym::of(w)).into_iter().map(|m| Full::new(m, Sym::of(w))).collect(),
    };
    let found: Vec<&Declared> = found.into_iter().filter_map(|f| find(f, &s)).collect();
    let unread = || crate::parse::names::not_imported(written?.0, &reached(&s));
    Some(match found[..] {
        [] if let Some(e) = unread() && crate::types::foreign_named(w) == Ok(None) => Err(e.into()),
        [] => Ok(None),
        [d] => ty(d, &s).map(|t| Some((d.full, d.params.clone(), t))),
        _ => {
            let (last, rest) = found.split_last().expect("two");
            let rest: Vec<String> = rest.iter().map(|d| crate::parse::names::shown_full_type(d.full)).collect();
            Err(format!("{w} is ambiguous: {} and {} are both visible; write one of them", rest.join(", "), crate::parse::names::shown_full_type(last.full)).into())
        }
    })
}

/// Where declarations are read, whether the name `w` without a module names an alias they see;
/// `None` elsewhere.
pub(crate) fn names(w: Sym) -> Option<bool> {
    let s = scope()?;
    Some(having(&s, w).into_iter().any(|m| find(Full::new(m, w), &s).is_some()))
}

/// How the alias `f` is written where declarations are read.
pub(crate) fn shown(f: Full) -> String {
    match scope().is_some_and(|s| having(&s, f.name) == [f.module]) {
        true => f.name.to_string(),
        false => crate::parse::names::shown_full_type(f),
    }
}

/// Where declarations are read, the aliases they name without a module, written with their
/// parameters, but those with a notation, which are written by it.
pub(crate) fn seen() -> Option<Vec<String>> {
    let s = scope()?;
    let modules: Vec<Sym> = visible(&s).collect();
    let own = s.1.as_deref().unwrap_or(&[]);
    let all = own.iter().chain(installed().iter().filter(|d| s.1.is_none() || d.full.module != s.0));
    let shown = |d: &Declared| match d.params.is_empty() {
        true => d.full.name.to_string(),
        false => format!("({} {})", d.full.name, d.params.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" ")),
    };
    Some(all.filter(|d| d.written.is_none() && modules.contains(&d.full.module)).map(shown).collect())
}

/// The type of the alias of full name `f` of an installed source, its parameters the variables
/// in order.
pub(crate) fn ty_of(f: Full) -> Result<Ty, CheckError> {
    let s: Scope = (f.module, None, installed_opens(f.module));
    let d = find(f, &s).ok_or_else(|| format!("unknown type {f}"))?;
    ty(d, &s)
}

/// The type of `d`, an alias the scope `s` sees.
fn ty(d: &Declared, s: &Scope) -> Result<Ty, CheckError> {
    if let Some(t) = d.ty.get() {
        return t.clone();
    }
    let name = d.full.name;
    if READING.with_borrow(|r| r.contains(&d.full)) {
        let e = match &d.written {
            Some(p) => format!("{name}: the body of a type with a notation does not write it by \"{p}\""),
            None => format!("{name}: its body names a type whose body names {name}"),
        };
        return Err(e.into());
    }
    READING.with_borrow_mut(|r| r.push(d.full));
    let read = match s.1.clone().filter(|_| d.full.module == s.0) {
        Some(own) => reading_opens(s.0, Some(own), s.2.clone(), || read_body(d)),
        None => reading(d.full.module, None, || read_body(d)),
    };
    READING.with_borrow_mut(|r| r.retain(|f| *f != d.full));
    let _ = d.ty.set(read);
    d.ty.get().expect("set").clone()
}

fn read_body(d: &Declared) -> Result<Ty, CheckError> {
    let (s, item) = d.item;
    s.read_item(item, |toks, src| {
        let t = crate::parse::reader::type_item(toks, src)?;
        Ok(super::sums::body(&t, src, d.full)?.0)
    })
}
