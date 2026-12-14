//! A function where a value is held or read.

use super::words::*;
use super::*;

impl<'a> Faults<'_, 'a> {
    /// The variable or the operand at `k` in `Judge::values` holds a function.
    pub(super) fn held(&mut self, k: usize, all: &[Error]) -> String {
        let (i, t) = self.j.values[k];
        let (n, t) = (self.text.node(i), self.ty(t));
        let nth = self.j.values[..k].iter().filter(|(j, _)| *j == i).count();
        match n.p {
            Pipe::Bind(x, q, ..) if is_given(q) => match t.no_result() {
                true => format!("{} holds {NO_VALUE}", slot(x)),
                false => {
                    let name = format!("{}:{}", slot(x), t.writable());
                    let pat = self.text.fields(&n).map_or_else(|| name.clone(), |fs| format!("({name} = .{})", fs[0]));
                    function_value(&format!("{} holds {t}", slot(x)), "a branch of case binds", &format!("(TAG {pat})"))
                }
            },
            Pipe::Bind(x, ..) => {
                let gives = self.gives(&self.text.node(i + 1), &t);
                match t.no_result() {
                    true => format!("{gives}, where {} is bound", slot(x)),
                    false => function_value(&gives, "a variable holds", &format!("{}:{} = ...", slot(x), t.writable())),
                }
            }
            Pipe::Unpack(xs, q, w) => {
                let untyped = xs.iter().enumerate().filter(|(k, x)| matches!(x, Slot::Local(..)) && written_at(w, *k).is_none_or(Ty::is_hole));
                let at = untyped.map(|(k, _)| k).nth(nth).unwrap_or(0);
                match self.text.fields(&n) {
                    Some(fs) => {
                        let (f, x) = (fs[at], slot(&xs[at]));
                        function_value(&format!("the field {f} gives {t}"), "a branch of case binds", &format!("(TAG ({x}:{} = .{f}))", t.writable()))
                    }
                    None => self.position_held(at, xs, q, w, &t),
                }
            }
            _ => {
                let (at, e) = self.text.place(&n);
                if let [.., (_, Pipe::Unpack(xs, q, w), _), (_, Pipe::Tuple(..), at)] = n.up[..] {
                    return self.position_held(at, xs, q, w, &t);
                }
                let parent = |n: &Node| n.up.last().map(|(i, ..)| *i);
                let want = all.iter().find_map(|e| match &e.fault {
                    Fault::Differ { have, .. } if node_at(e.at) != i && parent(&self.text.node(node_at(e.at))) == parent(&n) => Some(*have),
                    _ => None,
                });
                let want = want.map(|t| self.ty(t)).filter(|t| !matches!(t, Ty::Fn(..)));
                let takes = self.takes(at, want.as_ref());
                format!("{takes}; {}{}", self.gives(&e, &t), self.text.unfilled(&e))
            }
        }
    }

    /// So does the position `at` of `(a, b) = q`, the names `xs`.
    fn position_held(&self, at: usize, xs: &[Slot], q: &Pipe, w: &ast::Written, t: &Ty) -> String {
        let (of, all) = if is_given(q) { ("the value".to_string(), "...".to_string()) } else { (stage(q), stage(q)) };
        let from = format!("position {at} of {of}");
        if t.no_result() {
            return format!("{from} gives {NO_VALUE}");
        }
        let names = xs.iter().enumerate().map(|(k, x)| match x {
            Slot::Local(n, _) if k == at => format!("{}:{}", n.written(), t.writable()),
            Slot::Local(n, _) => ast::typed_name(&n.written(), written_at(w, k)),
            _ => "_".into(),
        });
        let names = names.collect::<Vec<_>>().join(", ");
        function_value(&format!("{from} gives {t}"), "a variable holds", &format!("({names}) = {all}"))
    }

    /// The parameter at the node `i`, a function and read as a value, which with its type written is called
    /// on the value before it, `at_call` that at the call; and the place of its function in the group.
    pub(in crate::sema::judge) fn called(&mut self, i: u32, at_call: bool) -> (usize, String) {
        let n = self.text.node(i);
        let Pipe::Var(x @ (Slot::Local(m, _) | Slot::Param(_, m, _))) = n.p else { unreachable!("a parameter alone") };
        let k = self.text.root(i);
        let t = self.ty(self.j.scopes[k].vars[m].1);
        let called = self.text.applied(x) || self.j.called.iter().any(|(i, _)| matches!(self.text.node(*i).p, Pipe::Var(y) if text::same(x, y)));
        let x = text::slot(x);
        let value = if at_call { "at the call" } else { "before it" };
        let or = if called { format!("give {x} where a function is taken, for the one it holds") } else { format!("{x}:_ for the function it holds") };
        (k, format!("{x} is {t} by its other uses, and with that type written it would be called here on the value {value}: write {x}:{} for that, or {or}", t.writable()))
    }

    /// The node `i` as its stage writes it.
    pub(in crate::sema::judge) fn stage(&self, i: u32) -> String {
        stage(self.text.node(i).p)
    }
}
