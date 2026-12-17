//! Tuples in elaboration (`docs/tuples.md`): `(a, b, ...)` and `(a, b) = t`; bracket literals
//! `[a, b, ...]`, whose elements are read as positions are.

use crate::sema::ast::{Builds, Holds, Pipe, Slot, show_tuple_taken, stage};
use crate::sema::elab::Elab;
use crate::sym::Sym;
use crate::parse::syntax::{Lhs, Node, Pipeline, Syn};
use crate::types::Ty;
use crate::interp::vars::var_index;

/// What an item between commas is part of.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Position,
    Field,
    /// An element of a bracket literal, by its opening delimiter.
    Element(u8),
}

impl<'a> Elab<'a> {
    /// `(a, b, ...)`, or a change of several fields.
    pub(crate) fn tuple_literal(&mut self, x: &Syn) -> Result<Pipe, String> {
        let positions = x.tuple().expect("a tuple");
        if positions.iter().any(crate::sema::elab::sets_field) {
            return self.change(positions);
        }
        let ps = positions.iter().map(|pl| self.inside(|e| e.position(pl, false))).collect::<Result<Vec<_>, _>>()?;
        Ok(Pipe::Tuple(ps.into(), Default::default(), None))
    }

    /// A position of a tuple, one item; the right side of `.NAME = VALUE` where it is a `field`.
    pub(crate) fn position(&mut self, pl: &Pipeline, field: bool) -> Result<Pipe, String> {
        self.part(pl, if field { Part::Field } else { Part::Position })
    }

    /// `[a, b, ...]` or `{a, b, ...}`, opened by `open`: built by the `(literal ...)` item of that pair seen here.
    pub(crate) fn bracket_literal(&mut self, x: &Syn, open: u8, elements: &[Pipeline]) -> Result<Pipe, String> {
        use crate::parse::names::{Binds, LitKind, bracket};
        let written = crate::parse::source::shown(&self.src[x.start as usize..x.end as usize]);
        let bound = crate::parse::names::with(|s| s.literal_binding(LitKind::Bracket(open), &written).map(|b| b.map(|b| b.binds.clone())))?;
        let Some(Binds::Brackets(_, e, p)) = bound else { return Err(format!("no (literal {} ...) is visible: {written} has no type", bracket(open))) };
        let built = |f| crate::host::builtins::builtin(f).expect("a function a (literal ...) item names");
        let builds = std::sync::Arc::new(Builds { open, empty: built(e), push: built(p) });
        let ps = elements.iter().map(|pl| self.inside(|e| e.part(pl, Part::Element(open)))).collect::<Result<Vec<_>, _>>()?;
        Ok(Pipe::Bracket(ps.into(), Default::default(), builds))
    }

    fn part(&mut self, pl: &Pipeline, part: Part) -> Result<Pipe, String> {
        let field = part == Part::Field;
        let st = &pl.stages[0];
        let x = match &st.items[0].node {
            Node::Assign(Lhs::Field(_), rhs) if field => rhs,
            _ => &st.items[0],
        };
        let what = match part {
            Part::Field => "what a field is given".to_string(),
            Part::Position => "a position of a tuple".to_string(),
            Part::Element(o) => format!("an element of {}...{}", char::from(o), char::from(crate::parse::lexer::closing(o))),
        };
        if let Node::Assign(Lhs::Name(n) | Lhs::Typed(n, _), _) = &x.node {
            return Err(format!("{what} is a value, not an assignment: {n} = ..."));
        }
        let p = self.stage(x)?;
        if pl.stages.len() > 1 {
            let written = match (&st.items[0].node, part) {
                (Node::Assign(Lhs::Field(n), _), Part::Field) => format!("(.{n} = ({} |> ...))", stage(&p)),
                (_, Part::Element(o)) => format!("{}({} |> ...), 1{}", char::from(o), stage(&p), char::from(crate::parse::lexer::closing(o))),
                _ => format!("(({} |> ...), 1)", stage(&p)),
            };
            return Err(format!("{what} is one value or step: write a pipeline in parentheses, as in {written}"));
        }
        if let Some(y) = st.items.get(1) {
            let at = match part {
                Part::Field => "after what a field is given".to_string(),
                Part::Position => "in a tuple".to_string(),
                Part::Element(o) => format!("in {}...{}", char::from(o), char::from(crate::parse::lexer::closing(o))),
            };
            let close = match part {
                Part::Element(o) => char::from(crate::parse::lexer::closing(o)),
                _ => ')',
            };
            return Err(self.loose_prefix(y).unwrap_or_else(|| format!("expected , or {close} {at}, found {}", self.tok(y.at))));
        }
        Ok(p)
    }

    /// `(a, b, ...) = t`: each name bound to its position of the tuple `t`, of the type written
    /// for it, a function variable where that is a function type.
    pub(crate) fn unpack(&mut self, names: &[(Sym, Option<crate::parse::syntax::TypeToks>)], rhs: &Syn) -> Result<Pipe, String> {
        let mut seen: crate::hash::FastMap<Sym, ()> = Default::default();
        for (i, (n, _)) in names.iter().enumerate() {
            if *n != Sym::UNDERSCORE && seen.insert(*n, ()).is_some() {
                let before: Vec<&str> = names[..i].iter().map(|(m, _)| m.as_str()).collect();
                return Err(format!("{n} is written twice in ({}, {n}, ...) = ...", before.join(", ")));
            }
        }
        let lhs = || format!("({})", names.iter().map(|(n, t)| t.as_ref().map_or_else(|| n.to_string(), |t| format!("{n}:{}", t.text()))).collect::<Vec<_>>().join(", "));
        let mut types = Vec::with_capacity(names.len());
        for (n, t) in names {
            types.push(match t {
                Some(t) if *n == Sym::UNDERSCORE => return Err(crate::types::sums::blank_typed(t, &format!("{} = ...", lhs()))),
                Some(t) => Some(Ty::read(t).map_err(|e| format!("{n}:{} in {} = ...: {e}", t.text(), lhs()))?),
                None => None,
            });
        }
        let written = crate::sema::ast::names_written(types.clone());
        let e = match &rhs.node {
            Node::Name(_) | Node::Tuple(_) | Node::Paren(_) => self.stage(rhs)?,
            _ => {
                let lhs = lhs();
                return Err(format!("{lhs} = ... takes a tuple, as in {lhs} = (1, t), a variable that holds one or a call of a function that gives one; found {}", self.tok(rhs.at)));
            }
        };
        let mut slots = Vec::new();
        for (i, ((n, _), t)) in names.iter().zip(types).enumerate() {
            if *n == Sym::UNDERSCORE {
                slots.push(Slot::Blank);
                continue;
            }
            let holds = match t {
                Some(ty) if ty.is_function() => Holds::Fn(ty, Default::default()),
                _ => Holds::Value,
            };
            let kind = if matches!(holds, Holds::Fn(..)) { "function" } else { "value" };
            if let Some(k) = self.local_kind(*n).filter(|k| *k != kind) {
                return Err(format!("{n} is a {k} variable, so it cannot hold position {i} of {}", show_tuple_taken(&e)));
            }
            if var_index(*n).is_some() {
                return Err(format!("{n} is a global variable; {} = ... binds local variables", lhs()));
            }
            self.local_name(*n)?;
            match &holds {
                Holds::Value if !self.value_var(*n) => self.values.push(*n),
                Holds::Fn(t, _) => self.fns.push((*n, t.clone())),
                _ => {}
            }
            slots.push(Slot::Local((*n).into(), holds));
        }
        Ok(Pipe::Unpack(slots.into(), e.into(), written))
    }
}
