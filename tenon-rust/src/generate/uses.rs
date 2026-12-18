use rustc_hash::{FxHashMap, FxHashSet};
use tenon_lang::ir::walk::{self, atoms};
use tenon_lang::ir::*;
use super::calls::declared;

// The structure of the IR.

/// How a function body uses each local, from `collect_uses`.
#[derive(Default)]
pub(super) struct Uses {
    count: Vec<u32>,
    /// For a local a closure is bound to, some use is not a call: not a function argument of a
    /// built-in, nor the function of an application, or one in a closure's body that the closure
    /// does not only call it in.
    other: Vec<bool>,
    /// (a by-reference closure's local, the local of a closure it only calls).
    pub(super) inner: Vec<(LocalId, LocalId)>,
}

impl Uses {
    pub(super) fn count(&self, l: LocalId) -> u32 {
        self.count.get(l as usize).copied().unwrap_or(0)
    }

    pub(super) fn only_calls(&self, l: LocalId) -> bool {
        !self.other.get(l as usize).copied().unwrap_or(false)
    }
}

/// How `b` uses each local. In a closure's body a local bound outside it is used as a value,
/// unless the closure is by reference and every use of the local in it is such a call, kept so
/// through each closure around until one that binds the local.
pub(super) fn collect_uses(b: &Block) -> Uses {
    let mut w = UseWalk { nodes: vec![Node { parent: 0, by_ref: true, at: None, end: 0 }], here: 0, uses: Vec::new(), binds: Vec::new() };
    w.block(b);
    w.nodes[0].end = w.nodes.len() as u32;
    w.finish()
}

/// A closure of the body walked, numbered in the order the walk starts them, 0 the body itself;
/// those inside it are numbered from it to `end`.
struct Node {
    parent: u32,
    by_ref: bool,
    at: Option<LocalId>,
    end: u32,
}

/// `collect_uses`: each use of a local with the closure it is in and whether it is a call, and
/// each binding with the closure it is in.
struct UseWalk {
    nodes: Vec<Node>,
    here: u32,
    uses: Vec<(LocalId, u32, bool)>,
    binds: Vec<(LocalId, u32)>,
}

impl UseWalk {
    fn bind(&mut self, l: LocalId) {
        self.binds.push((l, self.here));
    }

    fn add(&mut self, a: &Atom, call: bool) {
        if let Atom::Local(l) = a {
            self.uses.push((*l, self.here, call));
        }
    }

    fn block(&mut self, b: &Block) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.block(b));
        }
        for s in &b.stmts {
            let at = match &s.kind {
                StmtKind::Let(l, _) => Some(*l),
                _ => None,
            };
            match &s.kind {
                StmtKind::Let(_, r) | StmtKind::Do(r) => match r {
                    Rhs::Builtin(c) => {
                        let sig = declared(&c.callee);
                        for (k, a) in c.args.iter().enumerate() {
                            self.add(a, !sig.and_then(|s| s.param(k)).is_some_and(|p| p.tail));
                        }
                        if let Some(a) = &c.last {
                            self.add(a, false);
                        }
                    }
                    Rhs::Apply(a) => {
                        self.add(&a.f, true);
                        a.args.iter().for_each(|x| self.add(x, false));
                    }
                    Rhs::Closure(c) => {
                        c.captures.iter().for_each(|(o, _)| self.add(&Atom::Local(*o), false));
                        let outer = self.here;
                        self.here = self.nodes.len() as u32;
                        self.nodes.push(Node { parent: outer, by_ref: c.kind == ClosureKind::ByRef, at, end: 0 });
                        walk::closure_binds(c).for_each(|l| self.bind(l));
                        self.block(&c.body);
                        self.nodes[self.here as usize].end = self.nodes.len() as u32;
                        self.here = outer;
                    }
                    r => {
                        atoms(r, &mut |a| self.add(a, false));
                        if let Rhs::Case(c) = r {
                            c.arms.iter().filter_map(|a| a.bind).for_each(|l| self.bind(l));
                        }
                        for blk in walk::blocks(r) {
                            self.block(blk);
                        }
                    }
                },
                StmtKind::SetGlobal(_, a) => self.add(a, false),
                StmtKind::Unpack(ls, a) => {
                    self.add(a, false);
                    ls.iter().flatten().for_each(|l| self.bind(*l));
                }
            }
            if let Some(l) = at {
                self.bind(l);
            }
        }
        self.add(&b.ret, false);
    }

    /// A use in a closure goes on to the closure around it while the closure does not bind the
    /// local; a closure only calls a local where it is by reference and so are those between it
    /// and each use there, each a call. Each local's closures are visited once, or twice where
    /// found not only calling it.
    fn finish(mut self) -> Uses {
        self.uses.sort_unstable_by_key(|u| u.0);
        self.binds.sort_unstable();
        let size = self.uses.last().map_or(0, |u| u.0 as usize + 1);
        let mut out = Uses { count: vec![0; size], other: vec![false; size], inner: Vec::new() };
        let (mut seen, mut other) = (vec![u32::MAX; self.nodes.len()], vec![false; self.nodes.len()]);
        let mut visited = Vec::new();
        let mut closure = vec![false; size];
        self.nodes.iter().filter_map(|n| n.at).filter(|l| (*l as usize) < size).for_each(|l| closure[l as usize] = true);
        let mut i = 0;
        while i < self.uses.len() {
            let l = self.uses[i].0;
            let j = i + self.uses[i..].partition_point(|u| u.0 == l);
            let uses = &self.uses[i..j];
            out.count[l as usize] = uses.len() as u32;
            if !closure[l as usize] || !uses.iter().any(|u| u.2) {
                out.other[l as usize] = true;
                i = j;
                continue;
            }
            let at = self.binds.partition_point(|b| b.0 < l);
            let binds = &self.binds[at..at + self.binds[at..].partition_point(|b| b.0 == l)];
            let binds_in = |c: u32| {
                let k = binds.partition_point(|b| b.1 < c);
                k < binds.len() && binds[k].1 < self.nodes[c as usize].end
            };
            visited.clear();
            for &(_, site, call) in uses {
                let (mut c, mut bad) = (site, !call);
                out.other[l as usize] |= bad;
                while c != 0 && !binds_in(c) {
                    let n = &self.nodes[c as usize];
                    bad |= !n.by_ref;
                    out.other[l as usize] |= bad;
                    if seen[c as usize] == i as u32 {
                        if !bad || other[c as usize] {
                            break;
                        }
                    } else {
                        seen[c as usize] = i as u32;
                        visited.push(c);
                    }
                    other[c as usize] = bad;
                    c = n.parent;
                }
            }
            for &c in &visited {
                if let (false, Some(a)) = (other[c as usize], self.nodes[c as usize].at) {
                    out.inner.push((a, l));
                }
            }
            i = j;
        }
        out
    }
}

/// `b` and the blocks inside it.
pub(super) fn all_blocks<'f>(b: &'f Block, out: &mut Vec<&'f Block>) {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| all_blocks(b, out));
    }
    out.push(b);
    for s in &b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            for blk in walk::blocks(r) {
                all_blocks(blk, out);
            }
        }
    }
}

/// The closures `b` binds, inside its blocks too.
pub(super) fn walk_closures<'f>(b: &'f Block, out: &mut Vec<(LocalId, &'f Closure)>) {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| walk_closures(b, out));
    }
    for s in &b.stmts {
        if let StmtKind::Let(l, Rhs::Closure(c)) = &s.kind {
            out.push((*l, c));
        }
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            for blk in walk::blocks(r) {
                walk_closures(blk, out);
            }
        }
    }
}

/// How many times statement `s` reads each local itself.
pub(super) fn count_atoms(s: &Stmt, out: &mut FxHashMap<LocalId, u32>) {
    let mut add = |a: &Atom| {
        if let Atom::Local(l) = a {
            *out.entry(*l).or_default() += 1;
        }
    };
    match &s.kind {
        StmtKind::Let(_, r) | StmtKind::Do(r) => atoms(r, &mut add),
        StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => add(a),
    }
}

/// `Gen::cycles` of the program `p`.
pub(super) fn cycles(p: &Program) -> Vec<FxHashSet<FnId>> {
    let generic = |f: &FnDef| f.params.iter().any(|q| q.kind == ParamKind::Fn);
    let calls: Vec<FxHashSet<FnId>> = p
        .fns
        .iter()
        .map(|f| {
            let mut out = FxHashSet::default();
            if generic(f) {
                calls_in(&f.body, &mut out);
                out.retain(|&h| generic(p.function(h)));
            }
            out
        })
        .collect();
    let reach: Vec<FxHashSet<FnId>> = (0..calls.len())
        .map(|i| {
            let mut seen = FxHashSet::default();
            let mut todo: Vec<FnId> = calls[i].iter().copied().collect();
            while let Some(h) = todo.pop() {
                if seen.insert(h) {
                    todo.extend(calls[h as usize].iter().copied());
                }
            }
            seen
        })
        .collect();
    (0..calls.len()).map(|i| calls[i].iter().copied().filter(|&h| reach[h as usize].contains(&(i as FnId))).collect()).collect()
}

/// The functions `b` calls, inside its blocks too, self tail calls left out.
fn calls_in(b: &Block, out: &mut FxHashSet<FnId>) {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| calls_in(b, out));
    }
    for s in &b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            if let Rhs::Call(c) = r
                && !matches!(c.tail, Tail::Loop { .. })
            {
                out.insert(c.f);
            }
            for blk in walk::blocks(r) {
                calls_in(blk, out);
            }
        }
    }
}

/// Whether `b`, a block of `p`, inside its blocks too, runs code that may call the function it
/// is in again: a call of a function but a self tail call, a function value, a method but an
/// `extern` one without constraints, a conversion, or a builtin given functions or dictionaries.
pub(super) fn may_recurse(p: &Program, b: &Block) -> bool {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| may_recurse(p, b));
    }
    b.stmts.iter().any(|s| match &s.kind {
        StmtKind::Let(_, r) | StmtKind::Do(r) => reenters(p, r) || walk::blocks(r).any(|b| may_recurse(p, b)),
        _ => false,
    })
}

fn reenters(p: &Program, r: &Rhs) -> bool {
    match r {
        Rhs::Call(c) => !matches!(c.tail, Tail::Loop { .. }),
        Rhs::Method(m) => !matches!(&m.dict, DictExpr::Impl { imp, subs, .. } if subs.is_empty() && matches!(p.impls.get(*imp as usize).and_then(|i| i.methods.get(m.index)), Some(MethodImpl::Extern(_)))),
        Rhs::Apply(_) | Rhs::Convert(..) => true,
        Rhs::Builtin(b) => !b.dicts.is_empty() || declared(&b.callee).is_none_or(|s| s.params.iter().chain(&s.last).any(|p| matches!(p.ty, Ty::Fn(..)))),
        _ => false,
    }
}

/// Notes in `new` which of the parameters `params` of the function `me` a call of it in tail position in
/// `b` gives an argument other than the parameter itself.
pub(super) fn given_new(b: &Block, me: FnId, params: &[Param], new: &mut [bool]) {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| given_new(b, me, params, new));
    }
    for s in &b.stmts {
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
        if let Rhs::Call(c) = r
            && c.f == me
            && c.tail == (Tail::Loop { through: false })
        {
            params.iter().zip(&mut *new).enumerate().for_each(|(k, (q, new))| *new |= c.args.get(k) != Some(&Atom::Local(q.local)));
        }
        walk::blocks(r).for_each(|b| given_new(b, me, params, new));
    }
}

/// Whether the statement `s` binds the local `l`, inside its blocks too.
pub(super) fn stmt_binds(s: &Stmt, l: LocalId) -> bool {
    walk::any_bound(s, &mut |x| x == l)
}
