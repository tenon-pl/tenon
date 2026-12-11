//! Notations (`docs/syntax.md`): how a type of a registered source is written in types besides
//! its name, declared on its item by `@written "PATTERN"`, as std's `[X]` and `X?`.

use super::{Elem, Ty};
use crate::sym::{Full, Sym};
use std::sync::{Arc, LazyLock, OnceLock};

/// The characters a notation opens and closes with, in pairs.
pub(crate) const DELIMITERS: [(u8, u8); 2] = [(b'[', b']'), (b'{', b'}')];

/// The symbol characters a notation's fixed parts are made of: those of symbol runs but the ones
/// types write (`-> , | < > : = @ .`; `-` alone is one of them).
pub(crate) fn fixed_char(c: char) -> bool {
    crate::parse::lexer::symbol_char(c) && !matches!(c, ',' | '|' | '<' | '>' | ':' | '=' | '@' | '.')
}

/// A part of a notation between its delimiters: a hole for a type, or symbols written as they
/// are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Hole,
    Fixed(String),
}

/// How a notation is written: closed, `[_]`, an atom; or postfix, `_?`, after an atom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Closed { open: u8, parts: Vec<Part> },
    Postfix(String),
}

/// The type a notation writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Foreign(Elem),
    Alias(Full),
}

/// A notation: its pattern as written, how it reads, the type it writes and that type's name and
/// number of parameters; for an alias, its item, whose body is read where first needed.
pub struct Notation {
    pub pattern: String,
    pub shape: Shape,
    pub target: Target,
    pub name: Sym,
    pub params: usize,
    item: Option<(&'static str, Vec<char>)>,
    alias: OnceLock<Result<Ty, String>>,
}

/// The pattern `p` written on the type `name` of `params` parameters, read: an error where it is
/// no notation.
pub(crate) fn shape_of(p: &str, name: &str, params: usize) -> Result<Shape, String> {
    let bad = |why: String| Err(format!("{name}: @written \"{p}\": {why}"));
    let mut toks: Vec<Part> = Vec::new();
    let (mut open, mut close) = (None, None);
    let cs: Vec<char> = p.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '_' if cs.get(i + 1).is_some_and(|c| crate::parse::lexer::name_char(*c)) => return bad("a notation writes holes _ and symbols, no names or digits".into()),
            '_' => {
                toks.push(Part::Hole);
                i += 1;
            }
            c if DELIMITERS.iter().any(|d| d.0 as char == c) => {
                if i != cs.iter().position(|c| !c.is_whitespace()).unwrap_or(0) {
                    return bad(format!("{c} opens a notation, written first"));
                }
                open = Some(c as u8);
                i += 1;
            }
            c if DELIMITERS.iter().any(|d| d.1 as char == c) => {
                if cs[i + 1..].iter().any(|c| !c.is_whitespace()) {
                    return bad(format!("{c} closes a notation, written last"));
                }
                close = Some(c as u8);
                i += 1;
            }
            c if fixed_char(c) => {
                let start = i;
                while i < cs.len() && fixed_char(cs[i]) {
                    i += 1;
                }
                if matches!(toks.last(), Some(Part::Fixed(_))) {
                    return bad("two runs of symbols stand side by side; write them as one".into());
                }
                toks.push(Part::Fixed(cs[start..i].iter().collect()));
            }
            c if crate::parse::lexer::symbol_char(c) => return bad(format!("{c} is written by types; a notation's symbols are among ! $ % & * + - / ? ^ ~")),
            c if c.is_alphanumeric() => return bad("a notation writes holes _ and symbols, no names or digits".into()),
            c => return bad(format!("{c} is no part of a notation; it writes holes _, symbols and the delimiters [ ] {{ }}")),
        }
    }
    let holes = toks.iter().filter(|t| **t == Part::Hole).count();
    if holes != params {
        return bad(format!("it has {holes} holes _ for {params} type parameters, one hole each"));
    }
    match (open, close, &toks[..]) {
        (Some(o), Some(c), _) if DELIMITERS.contains(&(o, c)) => Ok(Shape::Closed { open: o, parts: toks }),
        (None, None, [Part::Hole, Part::Fixed(s)]) => Ok(Shape::Postfix(s.clone())),
        _ => bad("a notation is closed, between [ ] or { } as in \"[_]\", or postfix, a hole and symbols as in \"_?\"".into()),
    }
}

/// Every notation of the installed sources, in their order.
pub fn notations() -> &'static [Notation] {
    NOTATIONS.as_ref().map_or(&[], Vec::as_slice)
}

/// The notations of the installed sources, or the error of reading them.
pub(crate) fn read_notations() -> Result<(), String> {
    NOTATIONS.as_ref().map(|_| ()).map_err(String::clone)
}

static NOTATIONS: LazyLock<Result<Vec<Notation>, String>> = LazyLock::new(|| {
    let mut out: Vec<Notation> = Vec::new();
    for s in crate::host::registry::installed().sources() {
        let module = s.module;
        let at = |n: usize| move |e: String| format!("the source of {module}, line {n}: {e}");
        for (n, _, item) in &s.items.foreign {
            let toks = crate::parse::lexer::lex(item).map_err(at(*n))?;
            let f = crate::parse::reader::foreign_item(&toks, item).map_err(at(*n))?;
            let Some(p) = f.written else { continue };
            let e = Elem::named(&f.name).expect("a foreign type read");
            let shape = shape_of(&p, &f.name, f.params.len()).map_err(at(*n))?;
            add(&mut out, Notation { pattern: p.to_string(), shape, target: Target::Foreign(e), name: f.name, params: f.params.len(), item: None, alias: OnceLock::new() }).map_err(at(*n))?;
        }
        for (n, _, item) in &s.items.types {
            let toks = crate::parse::lexer::lex(item).map_err(at(*n))?;
            let t = crate::parse::reader::type_item(&toks, item).map_err(at(*n))?;
            let Some(p) = t.written else { continue };
            let shape = shape_of(&p, &t.name, t.params.len()).map_err(at(*n))?;
            let letters = t.params.iter().filter_map(|p| p.chars().next()).collect();
            let target = Target::Alias(Full::new(Sym::of(module), t.name));
            add(&mut out, Notation { pattern: p.to_string(), shape, target, name: t.name, params: t.params.len(), item: Some((item.as_str(), letters)), alias: OnceLock::new() }).map_err(at(*n))?;
        }
    }
    Ok(out)
});

/// Adds `n` to the notations `all`: an error where it reads as one of them does.
fn add(all: &mut Vec<Notation>, n: Notation) -> Result<(), String> {
    for o in all.iter() {
        if o.shape == n.shape {
            return Err(format!("@written \"{}\" is declared on {} and on {}: one type has it", n.pattern, o.name, n.name));
        }
        if let Some((a, b)) = clash(&o.shape, &n.shape).or_else(|| clash(&n.shape, &o.shape)) {
            return Err(format!("the notations \"{}\" of {} and \"{}\" of {} start alike: {a} is read where {b} is written", o.pattern, o.name, n.pattern, n.name));
        }
    }
    all.push(n);
    Ok(())
}

/// Where the postfix `p` would be read in what `q` writes: the symbols of each.
fn clash(p: &Shape, q: &Shape) -> Option<(String, String)> {
    let Shape::Postfix(s) = p else { return None };
    let alike = |t: &str| (t.starts_with(s.as_str()) || s.starts_with(t)).then(|| (s.clone(), t.to_string()));
    match q {
        Shape::Postfix(t) => alike(t),
        Shape::Closed { parts, .. } => parts.windows(2).find_map(|w| match w {
            [Part::Hole, Part::Fixed(t)] => alike(t),
            _ => None,
        }),
    }
}

/// The notation of the foreign type `e`.
pub fn of_foreign(e: Elem) -> Option<&'static Notation> {
    notations().iter().find(|n| n.target == Target::Foreign(e))
}

/// The notation of the alias of full name `f`.
pub fn of_alias(f: Full) -> Option<&'static Notation> {
    notations().iter().find(|n| n.target == Target::Alias(f))
}

/// The notation of a type: of its foreign type, or of the alias its hint names; with the
/// arguments it is written with.
pub fn of(t: &Ty) -> Option<(&'static Notation, &[Ty])> {
    match t {
        Ty::Foreign(e, ts) => of_foreign(*e).map(|n| (n, &ts[..])),
        Ty::Sum(s) | Ty::Rec(s) => s.hint.0.as_ref().and_then(|h| of_alias(h.0).map(|n| (n, &h.1[..]))),
        _ => None,
    }
}

/// The closed notation that opens with `open` and reads `parts`.
pub(crate) fn closed(open: u8, parts: &[Part]) -> Option<&'static Notation> {
    notations().iter().find(|n| matches!(&n.shape, Shape::Closed { open: o, parts: ps } if *o == open && ps == parts))
}

/// The postfix notation the symbol run `s` starts with, not where `->` is split.
pub(crate) fn postfix_at(s: &str) -> Option<&'static Notation> {
    notations().iter().find(|n| matches!(&n.shape, Shape::Postfix(p) if s.starts_with(p.as_str()) && !s[p.len()..].starts_with('>')))
}

/// The closing delimiter of `open`.
pub(crate) fn closing(open: u8) -> u8 {
    DELIMITERS.iter().find(|d| d.0 == open).map_or(0, |d| d.1)
}

thread_local! {
    static READING: std::cell::RefCell<Vec<Full>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Notation {
    /// The type it writes given `args`, one for each hole in order.
    pub fn instance(&self, args: Vec<Ty>) -> Result<Ty, String> {
        match self.target {
            Target::Foreign(e) => Ok(Ty::Foreign(e, args.into())),
            Target::Alias(f) => Ok(super::sums::subst(self.alias_ty(f)?, &args)),
        }
    }

    /// The type of its alias, of full name `f`, its parameters the variables in order.
    fn alias_ty(&self, f: Full) -> Result<&Ty, String> {
        if let Some(t) = self.alias.get() {
            return t.as_ref().map_err(String::clone);
        }
        if READING.with(|r| r.borrow().contains(&f)) {
            return Err(format!("{}: the body of a type with a notation does not write it by \"{}\"", self.name, self.pattern));
        }
        READING.with(|r| r.borrow_mut().push(f));
        let read = self.read_alias(f);
        READING.with(|r| r.borrow_mut().retain(|g| *g != f));
        let _ = self.alias.set(read);
        self.alias.get().expect("set").as_ref().map_err(String::clone)
    }

    fn read_alias(&self, f: Full) -> Result<Ty, String> {
        let (item, letters) = self.item.as_ref().expect("an alias's item");
        let toks = crate::parse::lexer::lex(item)?;
        let t = crate::parse::reader::type_item(&toks, item)?;
        let (ty, recursive) = Ty::read_alias(&t.body, &t.name, letters)?;
        let Some(s) = ty.sum().filter(|_| matches!(ty, Ty::Sum(_))) else { return Err(format!("a type alias names a sum <...>; {ty} is no sum")) };
        let vars: Arc<[Ty]> = (0..letters.len() as u32).map(Ty::Var).collect();
        let sum = Arc::new(super::Sum::new(s.tags.clone(), super::Hint(Some(Arc::new((f, vars))))));
        Ok(if recursive { Ty::Rec(sum) } else { Ty::Sum(sum) })
    }

    /// The length of its symbols, for a postfix one.
    pub(crate) fn postfix_len(&self) -> usize {
        match &self.shape {
            Shape::Postfix(p) => p.len(),
            Shape::Closed { .. } => 0,
        }
    }

    /// It written with the texts `args` in its holes.
    pub fn written(&self, args: &[String]) -> String {
        let mut args = args.iter();
        self.pattern.chars().map(|c| if c == '_' { args.next().cloned().unwrap_or_default() } else { c.to_string() }).collect()
    }

    /// It with its holes written `X`, `Y`, ..., as an error lists the types.
    pub fn shown(&self) -> String {
        let holes: Vec<String> = (0..self.params).map(|i| ["X", "Y", "Z", "W"].get(i).map_or_else(|| format!("X{i}"), |s| s.to_string())).collect();
        self.written(&holes)
    }
}

/// An error where a notation does not read back as the type it prints, given type variables, or
/// function types, or each notation's type in its holes.
pub(crate) fn check() -> Result<(), String> {
    let all = notations();
    let vars = |n: usize| (0..n as u32).map(Ty::Var).collect::<Vec<_>>();
    let mut fills: Vec<Vec<Ty>> = Vec::new();
    for n in all {
        fills.push(vars(n.params));
        fills.push((0..n.params as u32).map(|i| Ty::func(Ty::Var(2 * i), Ty::Var(2 * i + 1))).collect());
        for o in all {
            let inner = o.instance(vars(o.params)).map_err(|e| format!("{}: {e}", o.name))?;
            fills.push(vec![inner; n.params]);
        }
        for args in fills.drain(..) {
            let t = n.instance(args).map_err(|e| format!("{}: {e}", n.name))?;
            let shown = t.to_string();
            let mut letters = Vec::new();
            let read = crate::parse::lexer::lex(&shown).and_then(|toks| Ty::read_in(&crate::parse::syntax::TypeToks::whole(&toks, &shown), Some(&mut letters)));
            match read {
                Ok(u) if u == t => {}
                Ok(u) => return Err(format!("{}: @written \"{}\": {shown} reads back as {u}", n.name, n.pattern)),
                Err(e) => return Err(format!("{}: @written \"{}\": {shown} does not read back: {e}", n.name, n.pattern)),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn added(ps: &[(&str, usize)]) -> Result<(), String> {
        let mut all = Vec::new();
        for (i, (p, params)) in ps.iter().enumerate() {
            let name = Sym::of(&format!("t{i}"));
            let shape = shape_of(p, &name, *params)?;
            add(&mut all, Notation { pattern: p.to_string(), shape, target: Target::Foreign(Elem(i as u8)), name, params: *params, item: None, alias: OnceLock::new() })?;
        }
        Ok(())
    }

    #[test]
    fn notations_that_read_alike_are_an_error() {
        assert!(added(&[("[_]", 1), ("[_ * _]", 2), ("{_}", 1), ("{* _}", 1), ("_?", 1), ("_!", 1), ("[_ _]", 2)]).is_ok());
        assert_eq!(added(&[("[_]", 1), ("[ _ ]", 1)]).unwrap_err(), "@written \"[ _ ]\" is declared on t0 and on t1: one type has it");
        assert_eq!(added(&[("_?", 1), ("_??", 1)]).unwrap_err(), "the notations \"_?\" of t0 and \"_??\" of t1 start alike: ? is read where ?? is written");
        assert_eq!(added(&[("{_ ?* _}", 2), ("_?", 1)]).unwrap_err(), "the notations \"{_ ?* _}\" of t0 and \"_?\" of t1 start alike: ? is read where ?* is written");
        assert_eq!(added(&[("[_ * _]", 2), ("[_ *_]", 2)]).unwrap_err(), "@written \"[_ *_]\" is declared on t0 and on t1: one type has it");
    }
}
