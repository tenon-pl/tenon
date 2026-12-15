//! The reads of global variables, and of locals closures run by reference share, taken out of the
//! variable instead of copied: those that the same block assigns again later, nothing between
//! reading the variable (`Stmt::take`).

use super::*;

/// A variable a read may take its value out of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Var {
    Global(GlobalId),
    Local(LocalId),
}

impl Var {
    /// The variable `s` reads, where it is a read `let x = global g` or `let x = y`.
    pub(super) fn read_by(s: &Stmt) -> Option<Var> {
        match &s.kind {
            StmtKind::Let(_, Rhs::Global(g)) => Some(Var::Global(*g)),
            StmtKind::Let(_, Rhs::Atom(Atom::Local(y))) => Some(Var::Local(*y)),
            _ => None,
        }
    }

    /// Whether `s` assigns it, not inside its blocks.
    pub(super) fn assigned_by(self, s: &Stmt) -> bool {
        match (self, &s.kind) {
            (Var::Global(g), StmtKind::SetGlobal(h, _)) => g == *h,
            (Var::Local(y), _) => walk::defines(s).any(|l| l == y),
            _ => false,
        }
    }
}

/// Marks taken each read of `f` of a variable that a later statement of the same block assigns,
/// where none between may read it: a read `let x = global g`, `x` not a word, none between possibly
/// reading a global variable (`Reads::stmt`; `calls` tells whether a call of a function may), and a
/// read `let x = y` of a local a closure run by reference reads or binds, not a word or a function,
/// none between possibly reaching it (`Reads::reaches`).
pub(super) fn mark(f: &mut FnDef, calls: &dyn Fn(FnId) -> bool) {
    let mut at = Vec::new();
    let mut r = Reads { f, calls, closures: Default::default(), known: Default::default(), passed: Default::default(), reach: Default::default(), cells: Default::default() };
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
            b.stmts[k].take = true;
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

/// The locals the closures of `f` run by reference read or bind.
fn by_ref(f: &FnDef) -> rustc_hash::FxHashSet<LocalId> {
    let mut out = Default::default();
    let mut closures = Default::default();
    super::own::collect_closures(&f.body, &mut closures);
    for c in closures.values().filter(|c| c.kind == ClosureKind::ByRef) {
        uses(&c.body, &mut out);
    }
    out
}

/// Adds to `out` the locals `b` and the blocks inside it read or bind.
fn uses(b: &Block, out: &mut rustc_hash::FxHashSet<LocalId>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| uses(b, out));
    }
    let mark = |a: &Atom, out: &mut rustc_hash::FxHashSet<LocalId>| {
        if let Atom::Local(l) = a {
            out.insert(*l);
        }
    };
    mark(&b.ret, out);
    for s in &b.stmts {
        walk::defines(s).for_each(|l| mark(&Atom::Local(l), out));
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut |a| mark(a, out));
                walk::blocks(r).for_each(|b| uses(b, out));
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => mark(a, out),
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
    /// By closure and local, whether running the closure may reach the local (`runs`).
    reach: std::cell::RefCell<crate::hash::FastMap<(LocalId, LocalId), bool>>,
    /// The locals a closure run by reference reads or binds (`by_ref`).
    cells: std::cell::OnceCell<rustc_hash::FxHashSet<LocalId>>,
}

impl<'a> Reads<'a> {
    /// The places in `b` of the reads to take. A scan for a global variable ends at the next
    /// statement that may read one, so each statement is looked at once.
    fn takes(&mut self, b: &'a Block) -> Vec<usize> {
        let mut out = Vec::new();
        for (k, s) in b.stmts.iter().enumerate() {
            let Some(var) = Var::read_by(s) else { continue };
            let f = self.f;
            let held = match (var, &s.kind) {
                (Var::Global(_), StmtKind::Let(x, _)) => !super::own::is_word(&f.local(*x).ty),
                (Var::Local(y), _) => {
                    let ty = &f.local(y).ty;
                    !super::own::is_word(ty) && !matches!(ty, Ty::Fn(..) | Ty::Nothing) && self.cells.get_or_init(|| by_ref(f)).contains(&y)
                }
                _ => false,
            };
            if !held {
                continue;
            }
            for t in &b.stmts[k + 1..] {
                let stops = match var {
                    Var::Global(_) => self.stmt(t),
                    Var::Local(y) => self.reaches(t, y),
                };
                if stops {
                    break;
                }
                if var.assigned_by(t) {
                    out.push(k);
                    break;
                }
            }
        }
        out
    }

    /// Whether running `s` may read `y`: it reads it, makes a tail call, or reads a function that
    /// may reach it (`runs`), inside its blocks too.
    fn reaches(&self, s: &Stmt, y: LocalId) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.reaches(s, y));
        }
        let r = match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => r,
            StmtKind::Unpack(_, a) | StmtKind::SetGlobal(_, a) => return *a == Atom::Local(y),
        };
        match r {
            Rhs::Call(c) if c.tail != Tail::No => return true,
            Rhs::Closure(c) if c.kind == ClosureKind::ByRef => return false,
            _ => {}
        }
        let mut hit = false;
        walk::atoms(r, &mut |a| hit = hit || matches!(a, Atom::Local(l) if *l == y || self.runs(*l, y)));
        hit || (!matches!(r, Rhs::Closure(_)) && walk::blocks(r).any(|b| b.ret == Atom::Local(y) || b.stmts.iter().any(|s| self.reaches(s, y))))
    }

    /// Whether the function `l` holds, applied, passed or frozen, may reach the local `y`: a
    /// closure of `f` run by reference that reads or binds it, or one that is neither a closure of
    /// `f` nor its parameter.
    fn runs(&self, l: LocalId, y: LocalId) -> bool {
        if !matches!(self.f.local(l).ty, Ty::Fn(..)) {
            return false;
        }
        let f = self.f;
        let all = self.closures.get_or_init(|| {
            let mut all = Default::default();
            super::own::collect_closures(&f.body, &mut all);
            all
        });
        match all.get(&l) {
            Some(c) if c.kind == ClosureKind::ByRef => {
                if let Some(r) = self.reach.borrow().get(&(l, y)) {
                    return *r;
                }
                let r = c.body.ret == Atom::Local(y) || c.body.stmts.iter().any(|s| super::own::touches(s, y, all, &mut vec![l]));
                self.reach.borrow_mut().insert((l, y), r);
                r
            }
            Some(_) => false,
            None => !f.params.iter().any(|q| q.local == l) && f.input != Some(l),
        }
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
