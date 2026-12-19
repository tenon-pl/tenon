//! The type variables of `extern` declarations as their sources write them, for the errors of a
//! declaration its Rust function does not fit.

use crate::error::Position;
use crate::parse::lexer::{Tok, Token, lex};
use crate::sym::{Full, Sym};
use crate::types::{Sig, declared};

/// A name in the types of an `extern` that names no type its source sees, so a type variable.
pub struct TypeVar {
    pub name: Sym,
    /// Where the declaration first writes it.
    pub at: Option<Position>,
    /// The type the name may be meant for (`types::near_type`).
    pub near: Option<String>,
}

/// The type variable `k` of the `extern` item or method declared `sig`; none where the source writes it
/// with no name of its own.
pub fn type_var(sig: &Sig, k: u32) -> Option<TypeVar> {
    let name = sig.type_var(k)?;
    Some(TypeVar { name, at: place(sig.full_name(), name), near: declared::reading(sig.module, None, || crate::types::near_type(&name)) })
}

/// Where the declaration of full name `full` first writes the type variable `name`.
fn place(full: Full, name: Sym) -> Option<Position> {
    let s = crate::host::registry::installed().source(full.module)?;
    let items = s.items_if_read()?;
    let at = match items.read.iter().position(|e| e.name == full.name) {
        Some(k) => {
            let span = items.externs.get(k)?.span.clone();
            span.start + in_extern(&lex(&s.text[span]).ok()?, name)?
        }
        None => {
            let (head, method) = full.name.as_str().rsplit_once(").")?;
            let (r, span) = items.impl_read.iter().zip(&items.impls).filter_map(|(r, i)| Some((r.as_ref()?, &i.span))).find(|(r, _)| head.strip_prefix('(').and_then(|h| h.split_once(' ')).is_some_and(|(_, h)| r.head == h) && r.externs.iter().any(|e| e.name == method))?;
            let k = r.externs.iter().position(|e| e.name == method)?;
            let part = r.parts.iter().filter(|p| matches!(r.toks[p.start..p.end], [_, Token { tok: Tok::Name("extern"), .. }, ..])).nth(k)?;
            span.start + in_extern(&r.toks[part.clone()], name)?
        }
    };
    crate::parse::source::registered_text(s).position(at)
}

/// The byte of the first type of the `extern` item `toks` that writes the name `name`: a type is what
/// follows the `:` of a parameter, and what stands between the head and `where`.
fn in_extern(toks: &[Token<'_>], name: Sym) -> Option<usize> {
    let head = 1 + toks.iter().skip(1).position(|t| matches!(t.tok, Tok::Open))?;
    let mut depth = 0;
    let (mut ty, mut ty_depth) = (false, 0);
    for (k, t) in toks.iter().enumerate().skip(head) {
        let next = toks.get(k + 1).map(|t| &t.tok);
        match &t.tok {
            Tok::Open | Tok::OpenDelim(_) => depth += 1,
            Tok::Close | Tok::CloseDelim(_) => {
                depth -= 1;
                if depth == 0 {
                    (ty, ty_depth) = (true, 0);
                } else if depth < ty_depth {
                    ty = false;
                }
            }
            Tok::Colon if depth == 1 => (ty, ty_depth) = (true, 1),
            Tok::At => ty = false,
            Tok::Name("where") if depth == 0 => return None,
            Tok::Name(_) if depth == 1 && ty_depth == 1 && matches!(next, Some(Tok::Colon)) => ty = false,
            Tok::Name(n) if ty && name == *n => return Some(t.start as usize),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_variable_is_placed_where_a_type_first_writes_it() {
        let at = |text: &str, name: &'static str| in_extern(&lex(text).unwrap(), Sym::of_static(name));
        let col = |text: &str, part: &str| Some(text.find(part).unwrap() + part.len() - 1);
        for (text, part) in [
            ("(extern (f v:v) num)", "v:v"),
            ("(extern (v v:num w:v) v)", "w:v"),
            ("(extern @rust a::v @pure (v v:num) v)", ") v"),
            ("(extern (f @rust v x:num xs:[v]) num)", "[v"),
            ("(extern (f @mut x:(num, v)) (num, v))", "(num, v"),
            ("(extern (f @closure g:num->v x:num) num)", "->v"),
            ("(extern (f g:(v, num)->num... x:num) num)", "g:(v"),
            ("(extern (f x:num) v? where v: eq)", ") v"),
        ] {
            assert_eq!(at(text, "v"), col(text, part), "{text}");
        }
        assert_eq!(at("(extern (f @rust v v:num) num)", "v"), None);
    }
}
