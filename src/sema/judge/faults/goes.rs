//! A value that does not go to the place it is written at.

use super::words::*;
use super::*;

impl<'a> Faults<'_, 'a> {
    /// A value of type `have` does not go where `want` is taken, as `asks` says at `n`; `last` fails,
    /// for a value taken as a constant function what that gives.
    pub(super) fn goes(&mut self, n: &Node<'a>, asks: &Asks, last: &Asks, have: T, want: T) -> CheckError {
        let equal = matches!(asks, Asks::Equal { .. });
        // A binding goes nowhere itself: the value before it does.
        let passes = matches!(asks, Asks::Give { .. });
        match n.p {
            Pipe::Bind(x, q, _, w) if !passes => return self.bound(n, asks, x, (q, w), have, want),
            Pipe::Unpack(xs, q, w) if !passes => return self.unpacked(equal, (xs, n.p.at()), q, (w, self.text.fields(n)), have, want),
            _ => {}
        }
        if equal && let Some(e) = self.called_as(n, have, want) {
            return e.into();
        }
        let (g, w) = (self.ty(have), self.ty(want));
        let (at, e) = self.text.place(n);
        if let Where::Param(f, _) = at
            && let Some(text) = sums::not_in_every_tag(f, &g)
        {
            return text.into();
        }
        if let Some(text) = self.arity(&e, &g, &w) {
            return text.into();
        }
        // The function a place takes, where what is written there is the body of one.
        let (inner, to) = match last {
            Asks::Equal { want, .. } | Asks::Put { to: want, .. } | Asks::Give { to: want, .. } => (matches!(last, Asks::Equal { .. }), self.ty(*want)),
            _ => (equal, w.clone()),
        };
        let whole = self.j.places.iter().rev().find(|(i, _)| *i == n.i).map(|(_, t)| *t).filter(|t| *t != want).map(|t| self.ty(t));
        match at {
            Where::Param(f, k) if equal && operator(f) && alike(sig(f)) => return self.operands(&e, f, k, &g, &w).into(),
            Where::Param(f, k) if cases(f).is_some_and(|c| k == c.branches.len())
                && let Some((_, p, _)) = e.up.last()
                && let Some((_, args)) = call(p)
                && let Some(text) = self.branches(f, args, &g, &w) =>
            {
                return text.into();
            }
            Where::Branch => {
                let (a, b) = if e.up.last().is_some_and(|(.., k)| *k == 0) { (&g, &w) } else { (&w, &g) };
                return format!("the branches of case give {a} and {b}").into();
            }
            Where::Body => {
                let own = self.text.own(n.i);
                let before = own.is_some_and(|o| o.def.result.is_some());
                let (g, w) = if before { (g, w) } else { (w, g) };
                let start = if matches!(g, Ty::Fn(..)) { self.text.unfilled(&e) } else { String::new() };
                return match before {
                    true => format!("the body gives {g}{start}, where its definition {} gives {w}", crate::sema::elab::defined_at(own.and_then(|o| o.def.before))),
                    false => format!("the body gives {g}{start}, where its calls take {w}"),
                }
                .into();
            }
            Where::Bound(x) if is_given(e.p) => return format!("{} holds {w}; the value it is bound to is {g}", slot(x)).into(),
            Where::Bound(x) if !matches!(w, Ty::Fn(..)) && whole.is_none() => return self.holds(x, &e, have, want),
            _ => {}
        }
        let taken = match at {
            Where::Param(f, _) if operator(f) && !matches!(g, Ty::Fn(..)) => &to,
            _ => whole.as_ref().unwrap_or(&w),
        };
        let takes = self.takes(at, Some(taken));
        if let (Where::Names(xs, w), Asks::Put { .. } | Asks::Give { .. }) = (at, asks) {
            return self.unpacked(true, (xs, e.up.last().and_then(|(_, p, _)| p.at())), e.p, (w, None), have, want);
        }
        let given = match &whole {
            Some(Ty::Fn(ps, _)) if matches!(g, Ty::Fn(..)) => format!("on the {} it is given, ", ps[0]),
            _ => String::new(),
        };
        let not = match (at, &to) {
            (Where::Param(f, _), _) if operator(f) => String::new(),
            (_, Ty::Foreign(_, ts)) if ts.is_empty() && (!given.is_empty() || !matches!(g, Ty::Fn(..))) => format!(", not {}", what(&to)),
            _ => String::new(),
        };
        let start = if matches!(g, Ty::Fn(..)) && !matches!(taken, Ty::Fn(..)) { self.text.unfilled(&e) } else { String::new() };
        let declared = |f: &Fun| self.j.own.at(f).is_none();
        let write = self.holds_itself(n.i, have, want).or_else(|| self.hint(&e, &g, &to)).or_else(|| self.write_function(at, &e, &g, taken)).or_else(|| match (self.untyped(e.i, e.p), &g, taken) {
            (Some(x), Ty::Fn(..), w) if !matches!(w, Ty::Fn(..)) && self.text.calls(x, None).contains(&1) => Some(self.as_step(x)),
            (Some(x), Ty::Fn(ps, _), Ty::Fn(qs, _)) if ps.len() != qs.len() => Some(format!(": write {}:TYPE", slot(x))),
            (Some(x), ..) if self.s.types.among(want).is_some() => Some(format!(": write {}:TYPE", slot(x))),
            _ => None,
        }).or_else(|| match at {
            Where::Param(f, _) if inner && !to.has_vars() && declared(f) => Some(format!(": write a value of type {to}")),
            _ => None,
        });
        format!("{takes}; {given}{}{not}{start}{}", self.gives(&e, &g), write.unwrap_or_default()).into()
    }

    /// The operand `k` of the operator `f`, which takes two of one type, is a `g` and the other a `w`.
    pub(super) fn operands(&mut self, e: &Node<'a>, f: &'a Fun, k: usize, g: &Ty, w: &Ty) -> String {
        let other = self.text.beside(e, 1 - k).expect("the other operand");
        let (a, b, x, y) = if k == 0 { (e, &other, g, w) } else { (&other, e, w, g) };
        for (e, g, w) in [(a, x, y), (b, y, x)] {
            if matches!(g, Ty::Fn(..)) && !matches!(w, Ty::Fn(..)) {
                return format!("{}; {}{}", self.takes(Where::Param(f, k), Some(w)), self.gives(e, g), self.text.unfilled(e));
            }
        }
        let hint = self.hint(a, x, y).or_else(|| self.hint(b, y, x)).unwrap_or_default();
        let shown = show_expr(e.up.last().expect("the call").1, 0);
        let eq = core(Core::Eq);
        match self.sig(f).wheres.iter().any(|(_, t)| eq.as_ref() == Some(t)) {
            true => format!("{shown} compares {x} and {y}{hint}"),
            false => format!("{shown} has operands of two types: {x} and {y}{hint}"),
        }
    }

    /// `x`, which holds a `want`, is bound to what `e` gives, a `have`; the error is at `e`.
    pub(super) fn holds(&mut self, x: &Slot, e: &Node<'a>, have: T, want: T) -> CheckError {
        let (g, w) = (&self.ty(have), &self.ty(want));
        if let (Slot::Names(xs, written), Ty::Tuple(ts)) = (x, w)
            && ts.len() == xs.len()
        {
            return CheckError::about(e.p.at(), apart(xs, written, &self.text.shown(e), None, g, ts).0);
        }
        let hint = self.holds_itself(e.i, have, want).or_else(|| self.hint(e, g, w)).unwrap_or_default();
        CheckError::about(e.p.at(), format!("{}: {}{hint}", holds_other(&slot(x), w, g), self.gives(e, g)))
    }

    /// The binding `n` of `x` to `q` asks for what cannot be.
    pub(super) fn bound(&mut self, n: &Node<'a>, asks: &Asks, x: &'a Slot, (q, written): (&'a Pipe, &ast::Written), have: T, want: T) -> CheckError {
        let (g, w) = (self.ty(have), self.ty(want));
        let typed = written.as_ref().is_some_and(|w| !w.is_hole()) || matches!(x, Slot::Local(_, Holds::Fn(..)));
        match asks {
            _ if matches!(x, Slot::Carried(..)) => carried(x, &g, &w).into(),
            _ if is_given(q) => format!("{} holds {w}; the value it is bound to is {g}", slot(x)).into(),
            Asks::Equal { .. } if typed => holds_other(&slot(x), &w, &g).into(),
            _ => self.holds(x, &self.text.node(n.i + 1), have, want),
        }
    }

    /// So does `(a, b) = q`, the pattern `xs` written at `at`.
    pub(super) fn unpacked(&mut self, equal: bool, (xs, at): (&'a [Slot], Option<&'a crate::parse::source::Written>), q: &'a Pipe, (w, fields): (&ast::Written, Option<&[crate::sym::Sym]>), have: T, want: T) -> CheckError {
        let of = if is_given(q) { "the value".to_string() } else { stage(q) };
        let (g, t) = (self.ty(have), self.ty(want));
        match &t {
            Ty::Tuple(ts) if equal && ts.len() == xs.len() => {
                let (e, path) = apart(xs, w, &of, fields, &g, ts);
                CheckError::about(text::pattern_part(at, xs, &path).as_ref(), e)
            }
            _ => {
                let mut here = None;
                let mut find = |x: &'a Slot| {
                    let is = |n: &Name| self.j.scopes.iter().any(|s| s.vars.get(n).is_some_and(|(_, t)| *t == want));
                    if here.is_none() && matches!(x, Slot::Local(n, _) if is(n)) {
                        here = Some(x);
                    }
                };
                xs.iter().for_each(|x| x.leaves(&mut find));
                let x = here.unwrap_or(&xs[0]);
                let holds = holds_other(&slot(x), &t, &g);
                let path = text::path_of(xs, x).unwrap_or_default();
                match xs.iter().position(|y| std::ptr::eq(x, y)) {
                    _ if equal => CheckError::about(text::pattern_part(at, xs, &path).as_ref(), holds),
                    Some(k) => CheckError::about(text::bound_part(at, xs, q, &path).as_ref(), format!("{holds}: {} gives {g}", part_at(k, &of, fields))),
                    None => CheckError::about(text::pattern_part(at, xs, &path).as_ref(), format!("{holds}: {of} gives {g} there")),
                }
            }
        }
    }

    /// The function variable or parameter called at `n`, of type `have`, is not the function `want`.
    pub(super) fn called_as(&mut self, n: &Node<'a>, have: T, want: T) -> Option<String> {
        let (x, args) = match n.p {
            Pipe::Var(x, _) => (x, 1),
            Pipe::Apply(x, args) => (x, args.len().max(1)),
            _ => return None,
        };
        let (Slot::Local(m, _) | Slot::Param(_, m, _)) = x else { return None };
        let its = self.j.scopes.iter().any(|s| s.vars.get(m).is_some_and(|(_, t)| *t == have));
        if !its || !self.s.types.is_function_made(want) {
            return None;
        }
        let (f, t, w) = (text::slot(x), self.ty(have), self.ty(want));
        let all = t.params_of().0.len();
        Some(match all {
            _ if all == 0 || all == args => format!("{f} is {t}, and here it is called as {w}"),
            _ if self.text.calls(x, Some(n.p)).contains(&all) => format!("{f} is called with {} and with {args}: write {f}:TYPE", arguments(all)),
            _ => format!("{f} is called with {} here and goes where {t} is taken: {}", arguments(args), write_found(&f, &t)),
        })
    }

    /// The parameter without a type `e` is called with another number of arguments than the function
    /// `w` taken there has.
    pub(super) fn arity(&mut self, e: &Node<'a>, g: &Ty, w: &Ty) -> Option<String> {
        let (Pipe::Var(x, _), Ty::Fn(ps, _), Ty::Fn(ws, _)) = (e.p, g, w) else { return None };
        if self.untyped(e.i, e.p).is_none() || ps.len() == ws.len() || !self.text.calls(x, None).contains(&ps.len()) {
            return None;
        }
        let f = stage(e.p);
        Some(format!("{f} is called with {} and goes where {w} is taken: {}", arguments(ps.len()), write_found(&f, w)))
    }
}

/// The position `k` of `of`, or the field that is.
fn part_at(k: usize, of: &str, fields: Option<&[crate::sym::Sym]>) -> String {
    fields.map_or_else(|| format!("position {k} of {of}"), |fs| format!("the field {}", fs[k]))
}

/// Why `of`, a `g`, is not taken apart into the places `xs`, for which `w` is written and which take `ts`;
/// and the positions to the part of `xs` it is about.
fn apart(xs: &[Slot], w: &ast::Written, of: &str, fields: Option<&[crate::sym::Sym]>, g: &Ty, ts: &[Ty]) -> (String, Vec<usize>) {
    let names = shown_names(xs, w);
    let Ty::Tuple(gs) = g else {
        return (format!("{names} = ... takes a tuple, as in {names} = (1, t), a variable that holds one or a call of a function that gives one; {of} is {g}"), Vec::new());
    };
    if gs.len() != ts.len() {
        return (format!("{names} = {of} binds {} names, but {of} is {g}, which has {} positions", xs.len(), gs.len()), Vec::new());
    }
    let k = gs.iter().zip(ts).position(|(g, t)| !unifiable(g, t)).unwrap_or(0);
    let at = part_at(k, of, fields);
    let (e, path) = match (&xs[k], &ts[k]) {
        (Slot::Names(ys, w), Ty::Tuple(ts)) => deep(|| apart(ys, w, &at, None, &gs[k], ts)),
        (x @ Slot::Carried(..), t) => (carried(x, &gs[k], t), Vec::new()),
        (x, t) => (format!("{} holds {t}; {at} gives {}", slot(x), gs[k]), Vec::new()),
    };
    (e, [k].into_iter().chain(path).collect())
}

/// Why a `g` is not what the pattern `x` takes, a `t`.
fn carried(x: &Slot, g: &Ty, t: &Ty) -> String {
    deep(|| match x {
        Slot::Carried(b, y, _) => match (g.carried(b.name), t.carried(b.name)) {
            (Some(g), Some(t)) => carried(y, &g, &t),
            _ => carried(y, g, t),
        },
        Slot::Names(xs, w) => match t {
            Ty::Tuple(ts) if ts.len() == xs.len() => apart(xs, w, "the value", None, g, ts).0,
            _ => {
                let at = xs.iter().enumerate().position(|(k, _)| written_at(w, k) == Some(t)).or_else(|| xs.iter().position(|x| matches!(x, Slot::Names(..) | Slot::Carried(..))));
                at.map_or_else(|| format!("{} holds {t}; the value it is bound to is {g}", shown_names(xs, w)), |k| carried(&xs[k], g, t))
            }
        },
        x => format!("{} holds {t}; the value it is bound to is {g}", slot(x)),
    })
}
