//! The aliases the registered sources declare by `(type ...)` items, as the sources' own
//! declarations name them: their `extern` items, the methods of their traits and the notations
//! are read before the prelude, which reads the sources as programs, so a name in one of them
//! is looked up here, among the items, not in a parse.

use super::{Hint, Sum, Ty};
use crate::sym::{Full, Sym};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, OnceLock};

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
            let toks = crate::parse::lexer::lex(item)?;
            let t = crate::parse::reader::type_item(&toks, item)?;
            crate::types::head_params(&t.name, &t.params)?;
            if crate::host::registry::installed_now().is_some() && crate::types::read_foreign_types().is_ok() && crate::types::Elem::of(module, t.name).is_some() {
                return Err(format!("type {} is a foreign type of module {module}", t.name));
            }
            Ok(Declared { full: Full::new(module, t.name), params: t.params, written: t.written, item: item.clone(), ty: OnceLock::new() })
        };
        out.push(read().map_err(|e| format!("line {n}: {e}"))?);
    }
    Ok(out)
}

static INSTALLED: LazyLock<Result<Vec<Declared>, String>> = LazyLock::new(|| {
    let mut out = Vec::new();
    for s in crate::host::registry::installed().sources() {
        let module = s.module;
        out.extend(of_items(&s.items, Sym::of_static(module)).map_err(|e| format!("the source of {module}: {e}"))?);
    }
    Ok(out)
});

/// The aliases of the installed sources, or the error of reading their items.
pub(crate) fn read_installed() -> Result<(), String> {
    INSTALLED.as_ref().map(|_| ()).map_err(String::clone)
}

fn installed() -> &'static [Declared] {
    match crate::host::registry::installed_now() {
        Some(_) => INSTALLED.as_ref().map_or(&[], Vec::as_slice),
        None => &[],
    }
}

/// The module whose declarations are read, and the aliases of its items where they are not
/// those of an installed source.
type Scope = (Sym, Option<Rc<[Declared]>>);

thread_local! {
    static SCOPES: std::cell::RefCell<Vec<Scope>> = const { std::cell::RefCell::new(Vec::new()) };
    static READING: std::cell::RefCell<Vec<Full>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `f` with the names of types read as the declarations of the module `module` name them, its
/// own aliases `own` where given, else those of its installed source.
pub(crate) fn reading<R>(module: Sym, own: Option<Rc<[Declared]>>, f: impl FnOnce() -> R) -> R {
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            SCOPES.with_borrow_mut(|s| s.pop());
        }
    }
    SCOPES.with_borrow_mut(|s| s.push((module, own)));
    let _pop = Pop;
    f()
}

fn scope() -> Option<Scope> {
    SCOPES.with_borrow(|s| s.last().cloned())
}

/// The alias of full name `f` as the scope `(module, own)` sees it.
fn find<'a>(f: Full, (module, own): &'a Scope) -> Option<&'a Declared> {
    match own {
        Some(own) if f.module == *module => own.iter().find(|d| d.full == f),
        _ => installed().iter().find(|d| d.full == f),
    }
}

/// The modules whose names a declaration of `module` writes without a module: its own and
/// those its source opens.
fn visible(module: Sym) -> impl Iterator<Item = Sym> {
    let opened = crate::host::registry::installed_now().map_or(&[][..], |r| r.opens_of(module));
    std::iter::once(module).chain(opened.iter().copied().filter(move |m| *m != module))
}

/// Where declarations are read, whether they see the module `m`, its names written without a
/// module; `None` elsewhere.
pub(crate) fn sees(m: Sym) -> Option<bool> {
    let s = scope()?;
    Some(visible(s.0).any(|v| v == m))
}

/// Where declarations are read, whether they see an alias named `n` of a module other than `m`;
/// `None` elsewhere.
pub(crate) fn seen_elsewhere(m: Sym, n: Sym) -> Option<bool> {
    let s = scope()?;
    Some(visible(s.0).any(|v| v != m && find(Full::new(v, n), &s).is_some()))
}

/// Where declarations are read, the alias the written name `w` names: its full name, the
/// parameters and its type; `None` elsewhere.
pub(crate) fn lookup(w: &str) -> Option<Result<Option<(Full, Vec<Sym>, Ty)>, String>> {
    let s = scope()?;
    let found: Vec<Full> = match crate::parse::names::qualified(w) {
        Some((m, n)) => vec![Full::new(Sym::of(m), Sym::of(n))],
        None => visible(s.0).map(|m| Full::new(m, Sym::of(w))).collect(),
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
    Some(visible(s.0).any(|m| find(Full::new(m, w), &s).is_some()))
}

/// How the alias `f` is written where declarations are read.
pub(crate) fn shown(f: Full) -> String {
    match scope().is_some_and(|s| visible(s.0).any(|m| m == f.module)) && !crate::types::foreign_seen(f.name) {
        true => f.name.to_string(),
        false => f.to_string(),
    }
}

/// Where declarations are read, the aliases they name without a module, written with their
/// parameters, but those with a notation, which are written by it.
pub(crate) fn seen() -> Option<Vec<String>> {
    let s = scope()?;
    let modules: Vec<Sym> = visible(s.0).collect();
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
    let s: Scope = (f.module, None);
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
    let own = s.1.clone().filter(|_| d.full.module == s.0);
    let read = reading(d.full.module, own, || read_body(d));
    READING.with_borrow_mut(|r| r.retain(|f| *f != d.full));
    let _ = d.ty.set(read);
    d.ty.get().expect("set").clone()
}

fn read_body(d: &Declared) -> Result<Ty, String> {
    let toks = crate::parse::lexer::lex(&d.item)?;
    let t = crate::parse::reader::type_item(&toks, &d.item)?;
    let (ty, recursive) = Ty::read_alias(&t.body, &t.name, &d.params)?;
    let Some(s) = ty.sum().filter(|_| matches!(ty, Ty::Sum(_))) else { return Err(format!("a type alias names a sum <...>; {ty} is no sum")) };
    let vars: Arc<[Ty]> = (0..d.params.len() as u32).map(Ty::Var).collect();
    let sum = Arc::new(Sum::new(s.tags.clone(), Hint(Some(Arc::new((d.full, vars))))));
    Ok(if recursive { Ty::Rec(sum) } else { Ty::Sum(sum) })
}
