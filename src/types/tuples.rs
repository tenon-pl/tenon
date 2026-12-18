//! Tuples in elaboration (`docs/tuples.md`): `(a, b, ...)` and `(a, b) = t`; bracket literals
//! `[a, b, ...]`, whose elements are read as positions are.

use crate::error::CheckError;
use crate::sema::ast::{Builds, Holds, Pipe, Slot, Written, show_tuple_taken, stage};
use crate::sema::elab::Elab;
use crate::sym::Sym;
use crate::parse::syntax::{Bound, Lhs, Node, Pipeline, Syn};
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
    pub(crate) fn tuple_literal(&mut self, x: &Syn) -> Result<Pipe, CheckError> {
        let positions = x.tuple().expect("a tuple");
        if positions.iter().any(crate::sema::elab::sets_field) {
            return self.change(positions);
        }
        let ps = positions.iter().map(|pl| self.inside(|e| e.position(pl, false))).collect::<Result<Vec<_>, _>>()?;
        Ok(Pipe::Tuple(ps.into(), Default::default(), None))
    }

    /// A position of a tuple, one item; the right side of `.NAME = VALUE` where it is a `field`.
    pub(crate) fn position(&mut self, pl: &Pipeline, field: bool) -> Result<Pipe, CheckError> {
        self.part(pl, if field { Part::Field } else { Part::Position })
    }

    /// `[a, b, ...]` or `{a, b, ...}`, opened by `open`: built by the `(literal ...)` item of that pair seen here.
    pub(crate) fn bracket_literal(&mut self, x: &Syn, open: u8, elements: &[Pipeline]) -> Result<Pipe, CheckError> {
        use crate::parse::names::{Binds, LitKind, bracket};
        // Made for a message only: made at each level of literals nested deep, it copies all those inside.
        let written = || crate::parse::source::shown(&self.src[x.start as usize..x.end as usize]);
        let bound = crate::parse::names::with(|s| s.literal_binding(LitKind::Bracket(open)).map(|b| b.map(|b| b.binds.clone())).map_err(|e| format!("{}: {e}", written())))?;
        let Some(Binds::Brackets(_, e, p)) = bound else { return Err(format!("no (literal {} ...) is visible: {} has no type", bracket(open), written()).into()) };
        let built = |f| crate::host::builtins::builtin(f).expect("a function a (literal ...) item names");
        let builds = std::sync::Arc::new(Builds { open, empty: built(e), push: built(p) });
        let ps = elements.iter().map(|pl| self.inside(|e| e.part(pl, Part::Element(open)))).collect::<Result<Vec<_>, _>>()?;
        Ok(Pipe::Bracket(ps.into(), Default::default(), builds))
    }

    fn part(&mut self, pl: &Pipeline, part: Part) -> Result<Pipe, CheckError> {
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
            return Err(self.about(x, format!("{what} is a value, not an assignment: {n} = ...")));
        }
        let p = self.stage(x)?;
        if pl.stages.len() > 1 {
            let written = match (&st.items[0].node, part) {
                (Node::Assign(Lhs::Field(n), _), Part::Field) => format!("(.{n} = ({} |> ...))", stage(&p)),
                (_, Part::Element(o)) => format!("{}({} |> ...), 1{}", char::from(o), stage(&p), char::from(crate::parse::lexer::closing(o))),
                _ => format!("(({} |> ...), 1)", stage(&p)),
            };
            return Err(self.about(x, format!("{what} is one value or step: write a pipeline in parentheses, as in {written}")));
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
            return Err(self.about(y, self.loose_prefix(y).unwrap_or_else(|| format!("expected , or {close} {at}, found {}", self.tok(y.at)))));
        }
        Ok(p)
    }

    /// `(a, b, ...) = t`: each name bound to its position of the tuple `t`, of the type written
    /// for it, a function variable where that is a function type.
    pub(crate) fn unpack(&mut self, x: &Syn, names: &[Bound], rhs: &Syn) -> Result<Pipe, CheckError> {
        let mut seen: crate::hash::ListSet<Sym> = Default::default();
        let mut twice = None;
        names.iter().for_each(|b| {
            b.names(&mut |n| {
                if n != Sym::UNDERSCORE && twice.is_none() {
                    if seen.has(&n) {
                        twice = Some(n);
                    } else {
                        seen.push(n);
                    }
                }
            })
        });
        if let Some(n) = twice {
            return Err(CheckError::about(self.name_before(x, rhs, n, 1).as_ref(), format!("{n} is written twice in {} = ...", Bound::all(names))));
        }
        let types = types_of(names, names)?;
        let e = match &rhs.node {
            Node::Name(_) | Node::Tuple(_) | Node::Paren(_) => self.stage(rhs)?,
            _ => {
                let lhs = Bound::all(names);
                return Err(self.about(rhs, format!("{lhs} = ... takes a tuple, as in {lhs} = (1, t), a variable that holds one or a call of a function that gives one; found {}", self.tok(rhs.at))));
            }
        };
        let (slots, written) = self.places(names, types, &e, &mut Vec::new(), names).map_err(|(n, e)| e.at(n.and_then(|n| self.name_before(x, rhs, n, 0)).as_ref()))?;
        Ok(Pipe::Unpack(slots, e.into(), written))
    }

    /// The places `names` of the tuple that is `at` of `e`, the positions from the outermost, in `all`,
    /// with the types written for them. An error comes with the name it is about.
    fn places(&mut self, names: &[Bound], types: Vec<Types>, e: &Pipe, at: &mut Vec<usize>, all: &[Bound]) -> Result<Unpacked, (Option<Sym>, CheckError)> {
        let mut slots = Vec::with_capacity(names.len());
        let mut written = Vec::with_capacity(names.len());
        for (i, (b, mut t)) in names.iter().zip(types).enumerate() {
            let (n, ty) = match (b, &mut t) {
                (Bound::Names(bs), Types::Names(ts)) => {
                    let ts = std::mem::take(ts);
                    at.push(i);
                    let inner = crate::interp::eval::deep(|| self.places(bs, ts, e, at, all));
                    at.pop();
                    let (xs, w) = inner?;
                    slots.push(Slot::Names(xs, w));
                    written.push(None);
                    continue;
                }
                (Bound::Name(n, _), Types::Name(t)) => (*n, t.take()),
                _ => unreachable!("the types of these names"),
            };
            if n == Sym::UNDERSCORE {
                slots.push(Slot::Blank);
                written.push(None);
                continue;
            }
            let holds = match &ty {
                Some(ty) if ty.is_function() => Holds::Fn(ty.clone(), Default::default()),
                _ => Holds::Value,
            };
            let kind = if matches!(holds, Holds::Fn(..)) { "function" } else { "value" };
            if let Some(k) = self.local_kind(n).filter(|k| *k != kind) {
                return Err((Some(n), format!("{n} is a {k} variable, so it cannot hold position {i} of {}{}", positions(at), show_tuple_taken(e)).into()));
            }
            if var_index(n).is_some() {
                return Err((Some(n), format!("{n} is a global variable; {} = ... binds local variables", Bound::all(all)).into()));
            }
            self.local_name(n).map_err(|e| (Some(n), e))?;
            match &holds {
                Holds::Value if !self.value_var(n) => self.values.push(n),
                Holds::Fn(t, _) => self.fns.push((n, t.clone()), self.here.clone()),
                _ => {}
            }
            slots.push(Slot::Local(n.into(), holds));
            written.push(ty);
        }
        Ok((slots.into(), crate::sema::ast::names_written(written)))
    }
}

/// `position i of ` for each position of `at`, the innermost first.
fn positions(at: &[usize]) -> String {
    at.iter().rev().map(|i| format!("position {i} of ")).collect()
}

/// The slots of the names of `(a, b, ...) = ...` and the types written for them.
type Unpacked = (std::sync::Arc<[Slot]>, Written);

/// The types written for names.
enum Types {
    Name(Option<Ty>),
    Names(Vec<Types>),
}

impl Drop for Types {
    fn drop(&mut self) {
        if let Types::Names(ts) = self {
            crate::interp::eval::drop_deep(ts, Vec::new);
        }
    }
}

/// Those for `names`, written in `all`.
fn types_of(names: &[Bound], all: &[Bound]) -> Result<Vec<Types>, CheckError> {
    let one = |b: &Bound| -> Result<Types, CheckError> {
        Ok(match b {
            Bound::Names(bs) => Types::Names(crate::interp::eval::deep(|| types_of(bs, all))?),
            Bound::Name(_, None) => Types::Name(None),
            Bound::Name(n, Some(t)) if *n == Sym::UNDERSCORE => return Err(crate::types::sums::blank_typed(t, &format!("{} = ...", Bound::all(all)))),
            Bound::Name(n, Some(t)) => Types::Name(Some(Ty::read(t).map_err(|e| e.map(|e| format!("{n}:{} in {} = ...: {e}", t.text(), Bound::all(all))))?)),
        })
    };
    names.iter().map(one).collect()
}
