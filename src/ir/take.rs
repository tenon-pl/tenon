//! The reads of global variables taken out of the variable instead of copied: those that the same
//! block assigns again later, nothing between reading a global variable.

use super::*;

/// Marks taken each read `let x = global g` of `f`, `x` not a word, where a later statement of the
/// same block assigns `g` and none between may read a global variable (`Reads::stmt`); `calls`
/// tells whether a call of a function may.
pub(super) fn mark(f: &mut FnDef, calls: &dyn Fn(FnId) -> bool) {
    let mut at = Vec::new();
    let mut r = Reads { f, calls, closures: Default::default(), known: Default::default(), passed: Default::default() };
    let mut n = 0;
    each_block(&f.body, &mut |b| {
        at.extend(r.takes(b).into_iter().map(|k| (n, k)));
        n += 1;
    });
    if at.is_empty() {
        return;
    }
    let (mut n, mut at) = (0, at.into_iter().peekable());
    each_block_mut(&mut f.body, &mut |b| {
        while let Some((_, k)) = at.next_if(|(m, _)| *m == n) {
            if let StmtKind::Let(_, Rhs::Global(_, take)) = &mut b.stmts[k].kind {
                *take = true;
            }
        }
        n += 1;
    });
}

fn each_block<'b>(b: &'b Block, f: &mut dyn FnMut(&'b Block)) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| each_block(b, f));
    }
    f(b);
    for s in &b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| each_block(b, f));
        }
    }
}

fn each_block_mut(b: &mut Block, f: &mut dyn FnMut(&mut Block)) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| each_block_mut(b, f));
    }
    f(b);
    for s in &mut b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
            walk::blocks_mut(r).for_each(|b| each_block_mut(b, f));
        }
    }
}

struct Reads<'a> {
    f: &'a FnDef,
    calls: &'a dyn Fn(FnId) -> bool,
    closures: std::cell::OnceCell<crate::hash::FastMap<LocalId, &'a Closure>>,
    known: crate::hash::FastMap<FnId, bool>,
    /// By local, whether the function it holds, passed to a call, may read a global variable.
    passed: crate::hash::FastMap<LocalId, bool>,
}

impl<'a> Reads<'a> {
    /// The places in `b` of the reads to take. A scan ends at the next read, so each statement is
    /// looked at once.
    fn takes(&mut self, b: &'a Block) -> Vec<usize> {
        let mut out = Vec::new();
        for (k, s) in b.stmts.iter().enumerate() {
            let StmtKind::Let(x, Rhs::Global(g, _)) = &s.kind else { continue };
            if super::own::is_word(&self.f.local(*x).ty) {
                continue;
            }
            for t in &b.stmts[k + 1..] {
                match &t.kind {
                    StmtKind::SetGlobal(h, _) if h == g => {
                        out.push(k);
                        break;
                    }
                    _ if self.stmt(t) => break,
                    _ => {}
                }
            }
        }
        out
    }

    /// Whether running `s` may read a global variable: it reads one, calls a function that may,
    /// applies a function value, passes a function that is not a closure of `f` that cannot, or
    /// calls a method of a trait whose methods are not all `@pure`.
    fn stmt(&mut self, s: &'a Stmt) -> bool {
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { return false };
        match r {
            Rhs::Global(..) | Rhs::Apply(_) => true,
            Rhs::Call(c) => c.tail != Tail::No || self.passes_any(c.args.iter().chain([&c.input])) || self.calls(c.f),
            Rhs::Builtin(c) => c.tail || c.dicts.iter().any(super::own::runs_code) || self.passes_any(c.args.iter().chain(&c.last)),
            Rhs::Method(m) => super::own::runs_code(&m.dict) || self.passes_any(m.args.iter().chain(&m.last)),
            Rhs::Convert(Conv::Fn { f, .. }, _) => self.calls(*f),
            Rhs::Convert(Conv::Builtin { dicts, .. }, _) => dicts.iter().any(super::own::runs_code),
            Rhs::Case(_) | Rhs::Scope(_) | Rhs::Define(..) => walk::blocks(r).any(|b| self.block(b)),
            _ => false,
        }
    }

    fn block(&mut self, b: &'a Block) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b));
        }
        b.stmts.iter().any(|s| self.stmt(s))
    }

    fn calls(&mut self, g: FnId) -> bool {
        let calls = self.calls;
        *self.known.entry(g).or_insert_with(|| calls(g))
    }

    fn passes_any(&mut self, mut args: impl Iterator<Item = &'a Atom>) -> bool {
        args.any(|a| self.passes(a))
    }

    /// Whether `a`, passed to a call, is a function that may read a global variable.
    fn passes(&mut self, a: &'a Atom) -> bool {
        let Atom::Local(l) = a else { return false };
        if !matches!(self.f.local(*l).ty, Ty::Fn(..)) {
            return false;
        }
        if let Some(known) = self.passed.get(l) {
            return *known;
        }
        self.passed.insert(*l, true);
        let f = self.f;
        let c = self.closures.get_or_init(|| {
            let mut all = Default::default();
            super::own::collect_closures(&f.body, &mut all);
            all
        });
        let reads = c.get(l).copied().is_none_or(|c| self.block(&c.body));
        self.passed.insert(*l, reads);
        reads
    }
}
