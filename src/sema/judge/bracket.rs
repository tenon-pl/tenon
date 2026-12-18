//! Bracket literals (`[a, b, ...]`): each element a place of the element type, the value built by
//! the functions of the `(literal ...)` item of its pair.

use super::*;
use crate::sema::ast::Builds;
use crate::sema::core::Callee;
use crate::types::traits::DictSrc;

/// The type of the elements of the value of type `t`, where the solver knows `t` to have the shape of
/// what `b` builds there.
pub(super) fn element_found(types: &Types, b: &Builds, t: T) -> Option<T> {
    found(types, &b.push.sig.result, t, b.element_var())
}

fn found(types: &Types, pattern: &Ty, t: T, k: u32) -> Option<T> {
    let along = |ps: &[Ty], ts: &[T]| (ps.len() == ts.len()).then(|| ps.iter().zip(ts).find_map(|(p, t)| found(types, p, *t, k))).flatten();
    match (pattern, types.head(t)) {
        (Ty::Var(j), _) => (*j == k).then_some(t),
        (Ty::Foreign(e, ps), Some(Con::Foreign(f))) if e == f => along(ps, types.parts(t)),
        (Ty::Tuple(ps), Some(Con::Tuple)) => along(ps, types.parts(t)),
        (Ty::Sum(a), Some(Con::Sum(b))) | (Ty::Rec(a), Some(Con::Rec(b))) if a.def == b.def => along(&a.args, types.parts(t)),
        _ => None,
    }
}

/// The types of one bracket literal: those of the variables of `push`'s signature, of an element and
/// of the whole, and the dictionaries of the constraints of `push` and of `empty`.
struct Inst {
    vars: Vec<T>,
    element: T,
    whole: T,
    push: Arc<[DictSrc]>,
    empty: Arc<[DictSrc]>,
}

impl<'a> Judge<'a> {
    fn bracket_inst(&mut self, s: &mut Solver, b: &'a Builds, cell: &'a Cell) -> Inst {
        let vars: Vec<T> = (0..b.push.sig.vars()).map(|_| s.types.unknown()).collect();
        let element = vars[b.element_var() as usize];
        let whole = s.types.of(&b.push.sig.result, &mut |_, k| vars[k as usize]);
        let mut needs = |j: &mut Self, f: &crate::host::builtins::BuiltinRef| -> Arc<[DictSrc]> {
            let at = j.needs.len() as u32;
            for (k, t) in f.sig.wheres.iter() {
                s.has_trait(vars[*k as usize]);
                j.need(Some(cell), None, Need::Trait(t.clone(), vars[*k as usize], Full::new(f.module, f.name)));
            }
            (at..j.needs.len() as u32).map(DictSrc::Slot).collect()
        };
        let (push, empty) = (needs(self, &b.push), needs(self, &b.empty));
        Inst { vars, element, whole, push, empty }
    }

    /// The value `elements` build, after the value of `empty`, in order.
    fn built(&mut self, b: &Builds, inst: &Inst, elements: Vec<Term>, i: u32) -> Term {
        let types = |n: u32| inst.vars[..n as usize].iter().map(|t| ty(*t)).collect();
        let whole = ty(inst.whole);
        let mut t = write::called(Callee::Builtin(b.empty.clone()), types(b.empty.sig.vars()), inst.empty.clone(), Vec::new(), None, whole.clone(), i);
        let mut out = Vec::new();
        for e in elements {
            let (l, _) = self.hold(t, &mut out);
            t = write::called(Callee::Builtin(b.push.clone()), types(b.push.sig.vars()), inst.push.clone(), vec![e, read(l, inst.whole)], None, whole.clone(), i);
        }
        close(out, Some(t))
    }

    /// The bracket literal `p`, the node at `i`, read where nothing tells its type: each element as a
    /// position of a tuple is, which then goes to the element type.
    pub(super) fn bracket(&mut self, s: &mut Solver, ps: &'a [Pipe], cell: &'a Cell, b: &'a Builds, i: u32, v: Option<Before>) -> Term {
        let inst = self.bracket_inst(s, b, cell);
        let mut k = i + 1;
        let mut all = Vec::with_capacity(ps.len());
        for (n, q) in ps.iter().enumerate() {
            // A function's name is that function there.
            let t = match q {
                Pipe::Var(x, _) => self.slot(s, x).from(k),
                _ => self.value(s, q, k, v),
            };
            if n == 0 {
                self.elements.push((inst.element, type_of(&t)));
            }
            let to = Place { at: Some((cell, n)), ..Place::of(inst.element) };
            all.push(self.goes(s, k, t, to, self.alone(q), q));
            k = self.mark(k).end;
        }
        self.built(b, &inst, all, i).from(i)
    }

    /// `p`, which ends in a bracket literal, where a value of the type it builds is taken: each element
    /// is a place of the element type.
    pub(super) fn place_bracket(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        let at = Place { at: None, scope: false, tail: false, holds: Kept::Copies, ..to };
        let t = match p {
            Pipe::Seq(ps) => {
                let last = ps.last().expect("a step");
                let mut out = Vec::new();
                let (v, k) = self.steps(s, ps, i + 1, v, &mut out);
                let t = self.place(s, last, k, v, at);
                scope(close(out, Some(t)))
            }
            Pipe::Bracket(ps, cell, b) => {
                let inst = self.bracket_inst(s, b, cell);
                s.equal(self.after(i), inst.whole, to.ty);
                let element = element_found(&s.types, b, to.ty).expect("the element type of a bracket literal's place");
                let decl = to.decl.and_then(|d| b.element_of(d));
                let mut k = i + 1;
                let mut all = Vec::with_capacity(ps.len());
                for (n, q) in ps.iter().enumerate() {
                    all.push(self.place(s, q, k, v, Place { ty: element, decl, at: Some((cell, n)), ..at }));
                    k = self.mark(k).end;
                }
                self.built(b, &inst, all, i).from(i)
            }
            _ => unreachable!("a bracket literal written out"),
        };
        if to.scope { scope(t) } else { t }
    }
}

/// The bracket literal `p` ends in.
pub(super) fn ends_in_bracket(p: &Pipe) -> Option<&Builds> {
    match p {
        Pipe::Bracket(_, _, b) => Some(b),
        Pipe::Seq(ps) => ps.last().and_then(|q| deep(|| ends_in_bracket(q))),
        _ => None,
    }
}
