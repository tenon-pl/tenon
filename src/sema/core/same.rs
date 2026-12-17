//! Whether two drafts of one text run alike: the same calls, function values and junctions, whatever
//! the numbers of their variables are.

use super::draft::Draft;
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};

/// What of the text of `a` and `b` is read in another way in the other: the node of the innermost term
/// that differs, none where that is of no node.
pub(crate) fn differ(a: &Draft, b: &Draft) -> Option<Option<u32>> {
    let (x, y) = (a.body.term(&a.types), b.body.term(&b.types));
    let changing = [&x, &y].map(|t| {
        let mut m = Met::default();
        m.term(t);
        m.binds.sort_unstable();
        m.binds.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0]).collect()
    });
    let mut s = Same { of: FastMap::default(), back: FastMap::default(), at: None, changing, named: Default::default() };
    let same = s.vars(&a.params, &b.params) && s.term(&x, &y);
    (!same).then_some(s.at)
}

struct Same {
    of: FastMap<VarId, VarId>,
    back: FastMap<VarId, VarId>,
    at: Option<u32>,
    /// The variables that each of the two binds more than once.
    changing: [rustc_hash::FxHashSet<VarId>; 2],
    /// Those that only name another.
    named: [FastMap<VarId, VarId>; 2],
}

/// What `t` reads and binds.
#[derive(Default)]
struct Met {
    reads: Vec<VarId>,
    /// Once for each time.
    binds: Vec<VarId>,
}

impl Met {
    fn all<'t>(&mut self, ts: impl IntoIterator<Item = &'t Term>) {
        ts.into_iter().for_each(|t| self.term(t));
    }

    fn term(&mut self, t: &Term) {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        match &t.kind {
            Kind::Var(v) => self.reads.push(*v),
            Kind::Global(_) | Kind::Lit(_) | Kind::Later(_) => {}
            Kind::Call(c) => self.all(&c.args),
            Kind::Apply(f, args) => self.all(std::iter::once(&**f).chain(args)),
            Kind::Fn(f) => self.term(&f.body),
            Kind::Tuple(ts) => self.all(ts),
            Kind::Case(c) => self.all(std::iter::once(&c.of).chain(c.arms.iter().map(|a| &a.body))),
            Kind::Block(ss, r) => {
                for s in ss {
                    let (Stmt::Let(_, t) | Stmt::Unpack(_, t) | Stmt::Global(_, t) | Stmt::Do(t)) = s;
                    self.term(t);
                    match s {
                        Stmt::Let(v, _) => self.binds.push(*v),
                        Stmt::Unpack(vs, _) => self.binds.extend(vs.iter().flatten()),
                        Stmt::Global(..) | Stmt::Do(_) => {}
                    }
                }
                self.all(r.as_deref());
            }
            Kind::Scope(t) => self.term(t),
        }
    }
}

impl Same {
    /// The variable that `v`, of the `k`th of the two, names.
    fn name(&self, v: VarId, k: usize) -> VarId {
        self.named[k].get(&v).copied().unwrap_or(v)
    }

    /// The statements `ss` of the `k`th, but those that only name a variable.
    fn kept<'t>(&mut self, ss: &'t [Stmt], k: usize) -> Vec<&'t Stmt> {
        let mut out = Vec::with_capacity(ss.len());
        for s in ss {
            match s {
                Stmt::Let(v, Term { kind: Kind::Var(w), .. }) if !self.changing[k].contains(v) && !self.changing[k].contains(w) => {
                    let w = self.name(*w, k);
                    self.named[k].insert(*v, w);
                }
                s => out.push(s),
            }
        }
        out
    }

    /// `t` of the `k`th, or what it is made of where that is all it does: the value after statements that
    /// name variables, the step that a junction only applies to a variable.
    fn plain<'t>(&mut self, mut t: &'t Term, k: usize) -> &'t Term {
        loop {
            t = match &t.kind {
                Kind::Block(ss, Some(r)) if self.kept(ss, k).is_empty() => r,
                Kind::Call(c) => match (&c.callee, &c.args[..]) {
                    (Callee::Join(_, Joins { applies: true }), [Term { kind: Kind::Fn(f), .. }, Term { kind: Kind::Var(x), .. }]) => {
                        let x = self.name(*x, k);
                        self.named[k].insert(f.params[0], x);
                        &f.body
                    }
                    _ => return t,
                },
                _ => return t,
            }
        }
    }

    fn var(&mut self, a: VarId, b: VarId) -> bool {
        let (a, b) = (self.name(a, 0), self.name(b, 1));
        *self.of.entry(a).or_insert(b) == b && *self.back.entry(b).or_insert(a) == a
    }

    /// Whether `f`, of the first, reads a variable bound again: only there shows how it holds them.
    fn reads_changing(&self, f: &Fn) -> bool {
        if self.changing[0].is_empty() {
            return false;
        }
        let mut m = Met::default();
        m.term(&f.body);
        m.reads.iter().any(|v| self.changing[0].contains(v))
    }

    fn vars(&mut self, a: &[VarId], b: &[VarId]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.var(*a, *b))
    }

    fn bound(&mut self, a: Option<VarId>, b: Option<VarId>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => self.var(a, b),
            (a, b) => a == b,
        }
    }

    fn terms(&mut self, a: &[Term], b: &[Term]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.term(a, b))
    }

    fn term(&mut self, a: &Term, b: &Term) -> bool {
        if stack_low() {
            return on_new_stack(|| self.term(a, b));
        }
        let (a, b) = (self.plain(a, 0), self.plain(b, 1));
        let same = self.kinds(&a.kind, &b.kind);
        if !same {
            self.at = self.at.or(a.from).or(b.from);
        }
        same
    }

    fn kinds(&mut self, a: &Kind, b: &Kind) -> bool {
        match (a, b) {
            (Kind::Var(a), Kind::Var(b)) => self.var(*a, *b),
            (Kind::Global(a), Kind::Global(b)) => a == b,
            (Kind::Lit(a), Kind::Lit(b)) => a == b,
            (Kind::Call(a), Kind::Call(b)) => callees(&a.callee, &b.callee) && self.terms(&a.args, &b.args),
            (Kind::Apply(f, a), Kind::Apply(g, b)) => self.term(f, g) && self.terms(a, b),
            (Kind::Fn(a), Kind::Fn(b)) => (a.holds == b.holds || !self.reads_changing(a)) && self.vars(&a.params, &b.params) && self.term(&a.body, &b.body),
            (Kind::Tuple(a), Kind::Tuple(b)) => self.terms(a, b),
            (Kind::Case(a), Kind::Case(b)) => {
                self.term(&a.of, &b.of)
                    && a.arms.len() == b.arms.len()
                    && a.known == b.known
                    && a.arms.iter().zip(&b.arms).all(|(a, b)| a.shape == b.shape && self.bound(a.bind, b.bind) && self.term(&a.body, &b.body))
            }
            (Kind::Block(ss, r), Kind::Block(ts, q)) => {
                let (ss, ts) = (self.kept(ss, 0), self.kept(ts, 1));
                ss.len() == ts.len()
                    && ss.into_iter().zip(ts).all(|(s, t)| self.stmt(s, t))
                    && match (r, q) {
                        (Some(r), Some(q)) => self.term(r, q),
                        (r, q) => r.is_none() && q.is_none(),
                    }
            }
            (Kind::Scope(a), Kind::Scope(b)) => self.term(a, b),
            _ => false,
        }
    }

    fn stmt(&mut self, a: &Stmt, b: &Stmt) -> bool {
        match (a, b) {
            (Stmt::Let(v, a), Stmt::Let(w, b)) => self.term(a, b) && self.var(*v, *w),
            (Stmt::Global(i, a), Stmt::Global(k, b)) => i == k && self.term(a, b),
            (Stmt::Unpack(vs, a), Stmt::Unpack(ws, b)) => self.term(a, b) && vs.len() == ws.len() && vs.iter().zip(ws).all(|(v, w)| self.bound(*v, *w)),
            (Stmt::Do(a), Stmt::Do(b)) => self.term(a, b),
            _ => false,
        }
    }
}

fn callees(a: &Callee, b: &Callee) -> bool {
    match (a, b) {
        (Callee::Def(a), Callee::Def(b)) => Arc::ptr_eq(a, b),
        (Callee::Builtin(a), Callee::Builtin(b)) | (Callee::Same(a), Callee::Same(b)) => a == b,
        (Callee::Join(a, _), Callee::Join(b, _)) | (Callee::Convert(a), Callee::Convert(b)) => Arc::ptr_eq(&a.def, &b.def),
        _ => false,
    }
}
