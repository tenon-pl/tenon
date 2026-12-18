//! A function where a value is held or read.

use super::words::*;
use super::*;

impl<'a> Faults<'_, 'a> {
    /// The variable or the operand at `k` in `Judge::values` holds a function.
    pub(super) fn held(&mut self, k: usize, all: &[Error]) -> CheckError {
        let (i, t) = self.j.values[k];
        let (n, t) = (self.text.node(i), self.ty(t));
        let nth = self.j.values[..k].iter().filter(|(j, _)| *j == i).count();
        match n.p {
            Pipe::Bind(x @ Slot::Local(..), q, ..) if is_given(q) => match t.no_result() {
                true => format!("{} holds {NO_VALUE}", slot(x)).into(),
                false => {
                    let name = format!("{}:{}", slot(x), t.writable());
                    let pat = self.text.fields(&n).map_or_else(|| name.clone(), |fs| format!("({name} = .{})", fs[0]));
                    function_value(&format!("{} holds {t}", slot(x)), "a branch of case binds", &format!("(TAG {pat})")).into()
                }
            },
            Pipe::Bind(x @ Slot::Carried(..), ..) => self.inner_held(untyped(std::slice::from_ref(x), &None).into_iter().nth(nth), &t).into(),
            Pipe::Bind(x, ..) => {
                let q = self.text.node(i + 1);
                let gives = self.gives(&q, &t);
                let e = match t.no_result() {
                    true => format!("{gives}, where {} is bound", slot(x)),
                    false => function_value(&gives, "a variable holds", &format!("{}:{} = ...", slot(x), t.writable())),
                };
                CheckError::about(q.p.at(), e)
            }
            Pipe::Unpack(xs, q, w) => {
                let leaf = untyped(xs, w).into_iter().nth(nth);
                let Some(at) = leaf.and_then(|x| xs.iter().position(|y| std::ptr::eq(x, y))) else {
                    return match is_given(q) {
                        true => {
                            let part = leaf.and_then(|x| text::pattern_part(n.p.at(), xs, &text::path_of(xs, x)?));
                            CheckError::about(part.as_ref(), self.inner_held(leaf, &t))
                        }
                        false => self.position_held(leaf, n.p, &t),
                    };
                };
                match self.text.fields(&n) {
                    Some(fs) => {
                        let (f, x) = (fs[at], slot(&xs[at]));
                        function_value(&format!("the field {f} gives {t}"), "a branch of case binds", &format!("(TAG ({x}:{} = .{f}))", t.writable())).into()
                    }
                    None => self.position_held(leaf, n.p, &t),
                }
            }
            _ => {
                let (at, e) = self.text.place(&n);
                if let Some((p, x)) = text::position_of(&n.up) {
                    return self.position_held(Some(x), p, &t);
                }
                let parent = |n: &Node| n.up.last().map(|(i, ..)| *i);
                let want = all.iter().find_map(|e| match &e.fault {
                    Fault::Differ { have, .. } if node_at(e.at) != i && parent(&self.text.node(node_at(e.at))) == parent(&n) => Some(*have),
                    _ => None,
                });
                let want = want.map(|t| self.ty(t)).filter(|t| !matches!(t, Ty::Fn(..)));
                let takes = self.takes(at, want.as_ref());
                format!("{takes}; {}{}", self.gives(&e, &t), self.text.unfilled(&e)).into()
            }
        }
    }

    /// So does the name `x` in the pattern of a branch.
    fn inner_held(&self, x: Option<&Slot>, t: &Ty) -> String {
        let x = x.map_or_else(String::new, slot);
        match t.no_result() {
            true => format!("{x} holds {NO_VALUE}"),
            false => function_value(&format!("{x} holds {t}"), "a branch of case binds", &format!("{x}:{}", t.writable())),
        }
    }

    /// So does the name `x` of `(a, b) = q`, the binding `p`; the error is at the value bound to
    /// `x` where `q` writes it, else at `x`.
    fn position_held(&self, x: Option<&Slot>, p: &Pipe, t: &Ty) -> CheckError {
        let Pipe::Unpack(xs, q, w) = p else { unreachable!("a binding of positions") };
        let (of, all) = if is_given(q) { ("the value".to_string(), "...".to_string()) } else { (stage(q), stage(q)) };
        let from = x.and_then(|x| position(xs, x)).map_or_else(String::new, |at| format!("{at}{of}"));
        let part = x.and_then(|x| text::bound_part(p.at(), xs, q, &text::path_of(xs, x)?));
        let e = match t.no_result() {
            true => format!("{from} gives {NO_VALUE}"),
            false => function_value(&format!("{from} gives {t}"), "a variable holds", &format!("{} = {all}", names_with(xs, w, x, t))),
        };
        CheckError::about(part.as_ref(), e)
    }

    /// The parameter at the node `i`, a function and read as a value, which with its type written is called
    /// on the value before it, `at_call` that at the call; and the place of its function in the group.
    pub(in crate::sema::judge) fn called(&mut self, i: u32, at_call: bool) -> (usize, String) {
        let n = self.text.node(i);
        let Pipe::Var(x @ (Slot::Local(m, _) | Slot::Param(_, m, _)), _) = n.p else { unreachable!("a parameter alone") };
        let k = self.text.root(i);
        let t = self.ty(self.j.scopes[k].vars[m].1);
        let called = self.text.applied(x) || self.j.called.iter().any(|(i, _)| matches!(self.text.node(*i).p, Pipe::Var(y, _) if text::same(x, y)));
        let x = text::slot(x);
        let value = if at_call { "at the call" } else { "before it" };
        let or = if called { format!("give {x} where a function is taken, for the one it holds") } else { format!("{x}:_ for the function it holds") };
        (k, format!("{x} is {t} by its other uses, and with that type written it would be called here on the value {value}: write {x}:{} for that, or {or}", t.writable()))
    }

    /// The node `i` as its stage writes it.
    pub(in crate::sema::judge) fn stage(&self, i: u32) -> String {
        stage(self.text.node(i).p)
    }

    /// Where the node `i` is written, or the innermost node around it that is.
    pub(in crate::sema::judge) fn place(&self, i: u32) -> Option<&'a crate::parse::source::Written> {
        super::needs::place_of(&self.text.node(i))
    }
}

/// The variables of `xs`, for which `w` is written, without a type written for them, in order.
fn untyped<'s>(xs: &'s [Slot], w: &'s ast::Written) -> Vec<&'s Slot> {
    fn add<'s>(x: &'s Slot, w: Option<&Ty>, out: &mut Vec<&'s Slot>) {
        deep(|| match x {
            Slot::Names(xs, w) => xs.iter().enumerate().for_each(|(k, x)| add(x, written_at(w, k), out)),
            Slot::Carried(_, x, w) => add(x, w.as_deref(), out),
            Slot::Local(..) if w.is_none_or(Ty::is_hole) => out.push(x),
            _ => {}
        })
    }
    let mut out = Vec::new();
    xs.iter().enumerate().for_each(|(k, x)| add(x, written_at(w, k), &mut out));
    out
}

/// Where `x` is in `xs`: `position 0 of position 1 of `.
fn position(xs: &[Slot], x: &Slot) -> Option<String> {
    xs.iter().enumerate().find_map(|(k, y)| match y {
        y if std::ptr::eq(x, y) => Some(format!("position {k} of ")),
        Slot::Names(ys, _) => deep(|| position(ys, x)).map(|at| format!("{at}position {k} of ")),
        _ => None,
    })
}

/// The names `xs` as written, the type `t` written for `x`.
fn names_with(xs: &[Slot], w: &ast::Written, x: Option<&Slot>, t: &Ty) -> String {
    let one = |(k, y): (usize, &Slot)| match y {
        Slot::Local(n, _) if x.is_some_and(|x| std::ptr::eq(x, y)) => format!("{}:{}", n.written(), t.writable()),
        Slot::Names(ys, w) => deep(|| names_with(ys, w, x, t)),
        y => ast::shown_slot(y, written_at(w, k)),
    };
    format!("({})", xs.iter().enumerate().map(one).collect::<Vec<_>>().join(", "))
}
