//! The aliases the registered sources declare by `(type ...)` items, as the sources' own
//! declarations name them: their `extern` items, the methods of their traits and the notations
//! are read before the prelude, which reads the sources as programs, so a name in one of them
//! is looked up here, among the items, not in a parse.

use super::Ty;
use crate::sym::{Full, Sym};
use std::rc::Rc;
use std::sync::OnceLock;

/// An alias a registered source declares: its full name, its parameters, its
/// notation, its item, and its type, read where first named.
pub(crate) struct Declared {
    full: Full,
    params: Vec<Sym>,
    written: Option<String>,
    item: String,
    ty: OnceLock<Result<Ty, String>>,
}

/// The aliases of the items `items` of the module `module`, in their order.
pub(crate) fn of_items(items: &crate::host::registry::Items, module: Sym) -> Result<Vec<Declared>, String> {
    let mut out = Vec::with_capacity(items.types.len());
    for (n, _, item) in &items.types {
        let read = || -> Result<Declared, String> {
            let toks = crate::parse::lexer::lex(item).map_err(crate::error::CheckError::into_message)?;
            let t = crate::parse::reader::type_item(&toks, item).map_err(crate::error::CheckError::into_message)?;
            crate::types::head_params(&t.name, &t.params, &[]).map_err(crate::error::CheckError::into_message)?;
            if crate::host::registry::installed_now().is_some() && crate::types::read_foreign_types().is_ok() && crate::types::Elem::of(module, t.name).is_some() {
                return Err(format!("type {} is a foreign type of module {module}", t.name));
            }
            Ok(Declared { full: Full::new(module, t.name), params: t.params, written: t.written, item: item.clone(), ty: OnceLock::new() })
        };
        out.push(read().map_err(|e| format!("line {n}: {e}"))?);
    }
    Ok(out)
}

static INSTALLED: crate::host::registry::Table<Vec<Declared>> = crate::host::registry::Table::new("the type definitions", || {
    let mut out = Vec::new();
    for s in crate::host::registry::installed().sources() {
        let module = s.module;
        out.extend(of_items(&s.items, Sym::of_static(module)).map_err(|e| format!("the source of {module}: {e}"))?);
    }
    Ok(out)
});

/// The aliases of the installed sources, or the error of reading their items.
pub(crate) fn read_installed() -> Result<(), String> {
    INSTALLED.get().as_ref().map(|_| ()).map_err(String::clone)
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

/// Where declarations are read, the module whose declarations they are; `None` elsewhere.
pub(crate) fn own() -> Option<Sym> {
    scope().map(|s| s.0)
}

/// An alias a name names: its full name, its parameters and its type.
type Alias = (Full, Vec<Sym>, Ty);

/// Where declarations are read, the alias the written name `w` names; `None` elsewhere.
pub(crate) fn lookup(w: &str) -> Option<Result<Option<Alias>, String>> {
    let s = scope()?;
    let found: Vec<Full> = match crate::parse::names::qualified(w) {
        Some((m, n)) => vec![Full::new(Sym::of(m), Sym::of(n))],
        None => having(&s, Sym::of(w)).into_iter().map(|m| Full::new(m, Sym::of(w))).collect(),
    };
    let found: Vec<&Declared> = found.into_iter().filter_map(|f| find(f, &s)).collect();
    Some(match found[..] {
        [] => Ok(None),
        [d] => ty(d, &s).map(|t| Some((d.full, d.params.clone(), t))),
        _ => {
            let (last, rest) = found.split_last().expect("two");
            let rest: Vec<String> = rest.iter().map(|d| d.full.to_string()).collect();
            Err(format!("{w} is ambiguous: {} and {} are both visible; write one of them", rest.join(", "), last.full))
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
        false => f.to_string(),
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
pub(crate) fn ty_of(f: Full) -> Result<Ty, String> {
    let s: Scope = (f.module, None, installed_opens(f.module));
    let d = find(f, &s).ok_or_else(|| format!("unknown type {f}"))?;
    ty(d, &s)
}

/// The type of `d`, an alias the scope `s` sees.
fn ty(d: &Declared, s: &Scope) -> Result<Ty, String> {
    if let Some(t) = d.ty.get() {
        return t.clone();
    }
    let name = d.full.name;
    if READING.with_borrow(|r| r.contains(&d.full)) {
        return Err(match &d.written {
            Some(p) => format!("{name}: the body of a type with a notation does not write it by \"{p}\""),
            None => format!("{name}: its body names a type whose body names {name}"),
        });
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

fn read_body(d: &Declared) -> Result<Ty, String> {
    let toks = crate::parse::lexer::lex(&d.item).map_err(crate::error::CheckError::into_message)?;
    let t = crate::parse::reader::type_item(&toks, &d.item).map_err(crate::error::CheckError::into_message)?;
    let super::AliasBody { ty, recursive, .. } = Ty::read_alias(&t.body, d.full, &d.params).map_err(crate::error::CheckError::into_message)?;
    match &ty {
        Ty::Sum(s) if s.def == d.full => Ok(if recursive { Ty::Rec(s.clone()) } else { ty }),
        _ => Err(format!("(type {} ...) defines a sum <...>; found {}", d.full.name, t.body.text())),
    }
}
