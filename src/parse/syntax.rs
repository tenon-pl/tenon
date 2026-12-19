//! The syntax tree of Tenon, as `reader` reads it from the tokens: calls,
//! pipelines, tuples, literals, names, operators and assignments, each with the tokens it
//! spans. What a node means (a number, a list, a tuple, a function value) is decided by
//! `elab` from the names it holds.

use crate::sema::defs::DefKind;
use crate::sym::Sym;
use crate::types::Ty;

/// A node, the token `at` it is read from and the bytes `start..end` of the text it is written as.
#[derive(Clone, Debug)]
pub(crate) struct Syn<'t> {
    pub(crate) node: Node<'t>,
    pub(crate) at: usize,
    pub(crate) start: u32,
    pub(crate) end: u32,
}

impl Drop for Syn<'_> {
    fn drop(&mut self) {
        if !matches!(self.node, Node::Num(_) | Node::Str(_) | Node::Name(_) | Node::Field(_)) {
            crate::interp::eval::drop_deep(&mut self.node, || Node::Name(Sym::EMPTY));
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Node<'t> {
    Num(super::lexer::Number<'t>),
    /// A string literal as written, its quotes included.
    Str(&'t str),
    Name(Sym),
    /// `.NAME`, a field.
    Field(Sym),
    /// Operands and operators written in a row (`a + b * -c`), as read: no precedence yet,
    /// which `elab` gives by the declarations visible where the item stands.
    Ops(Vec<OpPart<'t>>),
    /// The call of the function the operator `SYM` names, the one written before its operand
    /// where `prefix`, with its operands, as `elab` arranges `Ops`.
    Applied { sym: Sym, prefix: bool, operands: Vec<std::rc::Rc<Syn<'t>>> },
    /// `( ... )` holding a pipeline.
    Paren(Pipeline<'t>),
    /// `(a, b, ...)`: the positions of a tuple.
    Tuple(Vec<Pipeline<'t>>),
    /// `[a, b, ...]` or `{a, b, ...}`, by its opening delimiter: the elements of what a
    /// `(literal ...)` item of that pair builds.
    Bracket(u8, Vec<Pipeline<'t>>),
    Assign(Lhs<'t>, Box<Syn<'t>>),
    /// `NAME:TYPE` in a pattern of a `case` (`(some f:num->num)`).
    Typed(Sym, TypeToks<'t>),
}

/// An operand or an operator of `Node::Ops`, each operator with its token.
#[derive(Clone, Debug)]
pub(crate) enum OpPart<'t> {
    Operand(std::rc::Rc<Syn<'t>>),
    /// A symbol before its operand; `loose` where it stands after an operand of the same step
    /// with white space before it (`a -b`): the token that operand starts at.
    Prefix { sym: Sym, at: usize, loose: Option<usize> },
    Infix { sym: Sym, at: usize },
}

/// The left side of an assignment.
#[derive(Clone, Debug)]
pub(crate) enum Lhs<'t> {
    Name(Sym),
    /// `NAME:TYPE`.
    Typed(Sym, TypeToks<'t>),
    /// `(a, b, ...)`.
    Names(Vec<Bound<'t>>),
    /// Parentheses where a pattern of a `case` may stand: one (`(acc ((some v) = .owner))`), or `Names` in
    /// the value the `case` takes.
    Pattern(Box<Syn<'t>>),
    /// `.NAME`, a field of what a tag carries.
    Field(Sym),
}

/// A position of `(a, b, ...) = ...`.
#[derive(Clone, Debug)]
pub(crate) enum Bound<'t> {
    /// A name, or `_`, with the type written for it.
    Name(Sym, Option<TypeToks<'t>>),
    Names(Vec<Bound<'t>>),
}

impl Drop for Bound<'_> {
    fn drop(&mut self) {
        if let Bound::Names(bs) = self {
            crate::interp::eval::drop_deep(bs, Vec::new);
        }
    }
}

impl Bound<'_> {
    /// `f` on the names in it, in the order written.
    pub(crate) fn names(&self, f: &mut dyn FnMut(Sym)) {
        crate::interp::eval::deep(|| match self {
            Bound::Name(n, _) => f(*n),
            Bound::Names(bs) => bs.iter().for_each(|b| b.names(f)),
        })
    }

    pub(crate) fn text(&self) -> String {
        crate::interp::eval::deep(|| match self {
            Bound::Name(n, t) => t.as_ref().map_or_else(|| n.to_string(), |t| format!("{n}:{}", t.text())),
            Bound::Names(bs) => Bound::all(bs),
        })
    }

    /// `(a, b, ...)`.
    pub(crate) fn all(bs: &[Bound]) -> String {
        format!("({})", bs.iter().map(Bound::text).collect::<Vec<_>>().join(", "))
    }
}

/// A type as written: its tokens, from the one it starts in to the one it ends in (the first
/// may start with the `:` of `:<`, the last end with the `=` of `?=`), the text they are lexed
/// from and the bytes `start..end` of it the type takes, its text, which messages write.
#[derive(Clone, Debug)]
pub(crate) struct TypeToks<'t> {
    pub(crate) toks: &'t [super::lexer::Token<'t>],
    pub(crate) src: &'t str,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl<'t> TypeToks<'t> {
    /// The type `toks` lexed from all of `src`.
    pub(crate) fn whole(toks: &'t [super::lexer::Token<'t>], src: &'t str) -> TypeToks<'t> {
        TypeToks { toks, src, start: 0, end: src.len() }
    }

    pub(crate) fn text(&self) -> &'t str {
        &self.src[self.start..self.end]
    }
}

/// The items of a step written side by side (`fix 3 p` in `(repeat 3 p)`), and the token that
/// ends them: a `|>`, `)`, `,` or the end.
#[derive(Clone, Debug)]
pub(crate) struct Stage<'t> {
    pub(crate) items: Vec<Syn<'t>>,
    pub(crate) end: usize,
}

/// The steps of `a |> b |> ...`.
#[derive(Clone, Debug)]
pub(crate) struct Pipeline<'t> {
    pub(crate) stages: Vec<Stage<'t>>,
}

/// The head of a definition item: how it defines its name, the name, the parameters and the
/// types written for them.
#[derive(Clone, Debug)]
pub(crate) struct Head {
    pub(crate) kind: DefKind,
    /// `@junction` or `@convert`, which make it `@inline` too.
    pub(crate) role: Option<crate::sema::defs::Role>,
    /// `@export`, of a `role` only.
    pub(crate) export: bool,
    pub(crate) name: Sym,
    pub(crate) params: Vec<Sym>,
    pub(crate) types: Vec<Option<Ty>>,
    /// Where the name is written, then each parameter.
    pub(crate) places: Vec<super::source::Written>,
    /// Where the first attribute is written, if any.
    pub(crate) attr: Option<super::source::Written>,
}

/// A definition item `(def ... (NAME ...) body)`.
#[derive(Clone, Debug)]
pub(crate) struct DefItem<'t> {
    pub(crate) head: Head,
    /// `None` for `(def (NAME PARAMS))`, a function without a result.
    pub(crate) body: Option<Pipeline<'t>>,
    /// Where the item is written.
    pub(crate) at: super::source::Written,
}

impl<'t> Pipeline<'t> {
    /// The names its assignments bind, at any depth.
    pub(crate) fn assigned(&self, out: &mut crate::hash::ListSet<Sym>) {
        self.stages.iter().flat_map(|s| &s.items).for_each(|x| x.assigned(out));
    }

    /// `f` on each name in it read, called or assigned that is none of `own` or of a pattern of the `case`
    /// branch it stands in, where a name that `tag` tells is a tag is not bound.
    pub(crate) fn names_used(&self, own: &mut crate::sema::scope::Values, tag: &dyn Fn(Sym) -> bool, f: &mut dyn FnMut(Sym)) {
        for s in &self.stages {
            let branches = match &s.items[..] {
                [Syn { node: Node::Name(n), .. }, rest @ ..] if *n == "case" => &rest[..rest.len() / 2 * 2],
                _ => &[],
            };
            for b in branches.chunks(2) {
                let outer = own.mark();
                b[0].binds(false, tag, own);
                b[1].names_used(own, tag, f);
                own.truncate(outer);
            }
            let rest = if branches.is_empty() { 0 } else { 1 + branches.len() };
            s.items[rest..].iter().for_each(|x| x.names_used(own, tag, f));
        }
    }
}

impl<'t> Syn<'t> {
    /// `f` on the names of the tuple it is, and of those in it.
    fn names(&self, f: &mut dyn FnMut(Sym)) {
        crate::interp::eval::deep(|| match &self.node {
            Node::Name(n) | Node::Typed(n, _) => f(*n),
            Node::Tuple(ps) => ps.iter().filter_map(Pipeline::single).for_each(|x| x.names(f)),
            _ => {}
        })
    }

    /// The places of `(a, b, ...) = ...` it is; `Err`, the token where it is none.
    pub(crate) fn bound(&self) -> Result<Bound<'t>, usize> {
        crate::interp::eval::deep(|| match &self.node {
            Node::Name(n) => Ok(Bound::Name(*n, None)),
            Node::Typed(n, t) => Ok(Bound::Name(*n, Some(t.clone()))),
            Node::Tuple(ps) => {
                let one = |p: &Pipeline<'t>| p.single().map_or(Err(p.stages[0].items[0].at), Syn::bound);
                Ok(Bound::Names(ps.iter().map(one).collect::<Result<_, _>>()?))
            }
            _ => Err(self.at),
        })
    }

    /// The names the assignments in it bind, at any depth.
    pub(crate) fn assigned(&self, out: &mut crate::hash::ListSet<Sym>) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.assigned(out));
        }
        match &self.node {
            Node::Assign(lhs, rhs) => {
                match lhs {
                    Lhs::Name(n) | Lhs::Typed(n, _) => out.push(*n),
                    Lhs::Names(bs) => bs.iter().for_each(|b| b.names(&mut |n| out.push(n))),
                    Lhs::Pattern(x) => x.names(&mut |n| out.push(n)),
                    Lhs::Field(_) => {}
                }
                rhs.assigned(out);
            }
            Node::Ops(parts) => parts.iter().for_each(|p| {
                if let OpPart::Operand(x) = p {
                    x.assigned(out)
                }
            }),
            Node::Applied { operands, .. } => operands.iter().for_each(|x| x.assigned(out)),
            Node::Paren(pl) => pl.assigned(out),
            Node::Tuple(ps) | Node::Bracket(_, ps) => ps.iter().for_each(|pl| pl.assigned(out)),
            Node::Num(_) | Node::Str(_) | Node::Name(_) | Node::Field(_) | Node::Typed(..) => {}
        }
    }

    /// Binds in `own` the names of the pattern it is, a part of another where `inner`, but those alone that
    /// `tag` tells are tags.
    fn binds(&self, inner: bool, tag: &dyn Fn(Sym) -> bool, own: &mut crate::sema::scope::Values) {
        crate::interp::eval::deep(|| match &self.node {
            Node::Name(n) if inner && !tag(*n) => own.push(*n),
            Node::Typed(n, _) if inner => own.push(*n),
            Node::Tuple(ps) => ps.iter().filter_map(Pipeline::single).for_each(|x| x.binds(true, tag, own)),
            Node::Paren(p) => {
                let Some(st) = p.stages.first() else { return };
                st.items.iter().skip(usize::from(st.items.len() > 1)).for_each(|x| x.binds(true, tag, own));
            }
            Node::Assign(Lhs::Name(n), _) if !tag(*n) => own.push(*n),
            Node::Assign(Lhs::Typed(n, _), _) => own.push(*n),
            Node::Assign(Lhs::Names(bs), _) => bs.iter().for_each(|b| b.names(&mut |n| own.push(n))),
            Node::Assign(Lhs::Pattern(x), _) => x.binds(true, tag, own),
            _ => {}
        })
    }

    fn names_used(&self, own: &mut crate::sema::scope::Values, tag: &dyn Fn(Sym) -> bool, f: &mut dyn FnMut(Sym)) {
        crate::interp::eval::deep(|| {
            let mut used = |n: Sym, own: &crate::sema::scope::Values| {
                if !own.has(&n) {
                    f(n);
                }
            };
            match &self.node {
                Node::Name(n) => used(*n, own),
                Node::Assign(lhs, rhs) => {
                    match lhs {
                        Lhs::Name(n) | Lhs::Typed(n, _) => used(*n, own),
                        Lhs::Names(bs) => bs.iter().for_each(|b| b.names(&mut |n| used(n, own))),
                        Lhs::Pattern(x) => x.names(&mut |n| used(n, own)),
                        Lhs::Field(_) => {}
                    }
                    rhs.names_used(own, tag, f);
                }
                Node::Ops(parts) => parts.iter().for_each(|p| {
                    if let OpPart::Operand(x) = p {
                        x.names_used(own, tag, f)
                    }
                }),
                Node::Applied { operands, .. } => operands.iter().for_each(|x| x.names_used(own, tag, f)),
                Node::Paren(pl) => pl.names_used(own, tag, f),
                Node::Tuple(ps) | Node::Bracket(_, ps) => ps.iter().for_each(|pl| pl.names_used(own, tag, f)),
                Node::Num(_) | Node::Str(_) | Node::Field(_) | Node::Typed(..) => {}
            }
        })
    }

    /// The item as an error writes it: a name or a literal as written, an operator's call with
    /// its operands, `(...)` for anything in parentheses.
    pub(crate) fn text(&self) -> String {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.text());
        }
        match &self.node {
            Node::Name(n) => n.to_string(),
            Node::Field(n) => format!(".{n}"),
            Node::Num(n) => n.written.to_string(),
            Node::Str(t) => t.to_string(),
            Node::Applied { sym, operands, .. } => match &operands[..] {
                [a] => format!("{sym}{}", a.text()),
                xs => xs.iter().map(|x| x.text()).collect::<Vec<_>>().join(&format!(" {sym} ")),
            },
            Node::Ops(parts) => parts
                .iter()
                .map(|p| match p {
                    OpPart::Operand(x) => x.text(),
                    OpPart::Prefix { sym, .. } => sym.to_string(),
                    OpPart::Infix { sym, .. } => format!(" {sym} "),
                })
                .collect(),
            Node::Bracket(open, _) => format!("{}...{}", char::from(*open), char::from(super::lexer::closing(*open))),
            _ => "(...)".into(),
        }
    }

    /// The pipeline inside parentheses that hold no tuple.
    pub(crate) fn paren(&self) -> Option<&Pipeline<'t>> {
        match &self.node {
            Node::Paren(p) => Some(p),
            _ => None,
        }
    }

    /// The positions of a tuple written out.
    pub(crate) fn tuple(&self) -> Option<&[Pipeline<'t>]> {
        match &self.node {
            Node::Tuple(ps) => Some(ps),
            _ => None,
        }
    }

    /// The one stage of the pipeline inside parentheses that hold no `|>`: a call, or one item.
    pub(crate) fn head_stage(&self) -> Option<&Stage<'t>> {
        self.paren().filter(|p| p.stages.len() == 1).map(|p| &p.stages[0])
    }
}

impl<'t> Pipeline<'t> {
    /// The one item of a pipeline of one step.
    pub(crate) fn single(&self) -> Option<&Syn<'t>> {
        match &self.stages[..] {
            [s] if s.items.len() == 1 => Some(&s.items[0]),
            _ => None,
        }
    }
}
