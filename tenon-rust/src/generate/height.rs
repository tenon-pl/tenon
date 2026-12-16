//! Which closures are passed with their Rust type erased: rustc stops at 128 instances of one
//! generic function on a chain it collects, and each closure passed by its own type to a generic
//! function (a host function's step, a `def`'s function parameter) adds one to such a chain.
use rustc_hash::{FxHashMap, FxHashSet};
use tenon_lang::ir::*;

/// The function a closure is written in: a `def`'s number, or the top level.
pub(super) type Owner = Option<FnId>;

/// The `ByRef` closures, by the function they are written in and their local, that have `levels`
/// or more closures passed by type below them on some chain of calls (`Budget::levels`).
pub(super) fn erased(p: &Program, levels: u32) -> FxHashSet<(Owner, LocalId)> {
    let n = p.fns.len();
    let body = |i: usize| if i < n { &p.fns[i].body } else { &p.main.body };
    let calls: Vec<Vec<FnId>> = (0..=n)
        .map(|i| {
            let mut out = FxHashSet::default();
            calls_in(p, body(i), &mut out);
            out.into_iter().collect()
        })
        .collect();
    let sccs = sccs(&calls);
    let mut scc_of = vec![0; n + 1];
    for (k, s) in sccs.iter().enumerate() {
        for &i in s {
            scc_of[i] = k;
        }
    }
    // Callees' components come first (Tarjan's order), so each height reads only settled ones.
    let mut height = vec![0u32; sccs.len()];
    for (k, s) in sccs.iter().enumerate() {
        let mut sum = 0u32;
        for &i in s {
            let h = Walk { p, height: &height, scc_of: &scc_of, me: k, levels, hc: FxHashMap::default(), out: None }.block(body(i));
            sum = sum.saturating_add(h);
        }
        height[k] = sum;
    }
    let mut out = FxHashSet::default();
    for i in 0..=n {
        let owner = (i < n).then_some(i as FnId);
        let mut w = Walk { p, height: &height, scc_of: &scc_of, me: usize::MAX, levels, hc: FxHashMap::default(), out: Some((owner, &mut out)) };
        w.block(body(i));
    }
    out
}

struct Walk<'a> {
    p: &'a Program,
    height: &'a [u32],
    scc_of: &'a [usize],
    /// The component being summed: its own calls count nothing here.
    me: usize,
    levels: u32,
    /// The height of each closure written so far, as an argument a `def` call adds below it.
    hc: FxHashMap<LocalId, u32>,
    out: Option<(Owner, &'a mut FxHashSet<(Owner, LocalId)>)>,
}

impl Walk<'_> {
    /// The most closures passed by their type on a chain of calls starting in `b`.
    fn block(&mut self, b: &Block) -> u32 {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.block(b));
        }
        let mut h = 0;
        for s in &b.stmts {
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            if let (StmtKind::Let(l, _), Rhs::Closure(c)) = (&s.kind, r) {
                let below = self.block(&c.body);
                let level = (c.kind == ClosureKind::ByRef && !c.branch) as u32;
                if level == 1 && below >= self.levels
                    && let Some((owner, out)) = &mut self.out
                {
                    out.insert((*owner, *l));
                }
                let here = below.saturating_add(level);
                h = h.max(here);
                self.hc.insert(*l, here);
                continue;
            }
            if let Rhs::Call(c) = r {
                let args = c.args.iter().filter_map(|a| match a {
                    Atom::Local(l) => self.hc.get(l).copied(),
                    _ => None,
                });
                let k = self.scc_of[c.f as usize];
                let callee = if k == self.me { 0 } else { self.height[k] };
                h = h.max(callee.saturating_add(args.max().unwrap_or(0)));
            }
            let mut fs = FxHashSet::default();
            fns_of(self.p, r, &mut fs);
            for f in fs {
                let k = self.scc_of[f as usize];
                if k != self.me {
                    h = h.max(self.height[k]);
                }
            }
            for blk in walk::blocks(r) {
                h = h.max(self.block(blk));
            }
        }
        h
    }
}

/// The functions `b` calls, inside its blocks and closures too.
fn calls_in(p: &Program, b: &Block, out: &mut FxHashSet<FnId>) {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| calls_in(p, b, out));
    }
    for s in &b.stmts {
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
        fns_of(p, r, out);
        for blk in walk::blocks(r) {
            calls_in(p, blk, out);
        }
    }
}

/// The functions `r` itself calls: a `def`, a conversion, or a method of a dictionary it passes.
fn fns_of(p: &Program, r: &Rhs, out: &mut FxHashSet<FnId>) {
    match r {
        Rhs::Call(c) => {
            out.insert(c.f);
        }
        Rhs::Convert(Conv::Fn { f, .. }, _) => {
            out.insert(*f);
        }
        Rhs::Method(m) => dict_fns(p, &m.dict, out),
        Rhs::Builtin(b) => b.dicts.iter().for_each(|d| dict_fns(p, d, out)),
        _ => {}
    }
}

fn dict_fns(p: &Program, d: &DictExpr, out: &mut FxHashSet<FnId>) {
    match d {
        DictExpr::Impl { imp, subs, .. } => {
            for m in &p.impls[*imp as usize].methods {
                match m {
                    MethodImpl::Def { f, .. } => {
                        out.insert(*f);
                    }
                    MethodImpl::Instances(fs) => out.extend(fs.iter().copied()),
                    _ => {}
                }
            }
            subs.iter().for_each(|s| dict_fns(p, s, out));
        }
        DictExpr::Tuple { subs, .. } => subs.iter().for_each(|s| dict_fns(p, s, out)),
        DictExpr::Param(_) => {}
    }
}

/// The strongly connected components of the graph `calls` (node `n` the top level), callees
/// before callers.
fn sccs(calls: &[Vec<FnId>]) -> Vec<Vec<usize>> {
    let n = calls.len();
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on = vec![false; n];
    let mut stack = Vec::new();
    let mut out = Vec::new();
    let mut next = 0;
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        let mut work = vec![(root, 0usize)];
        while let Some(&mut (v, ref mut k)) = work.last_mut() {
            if *k == 0 {
                index[v] = next;
                low[v] = next;
                next += 1;
                stack.push(v);
                on[v] = true;
            }
            if let Some(&w) = calls[v].get(*k) {
                *k += 1;
                let w = w as usize;
                if index[w] == usize::MAX {
                    work.push((w, 0));
                } else if on[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            work.pop();
            if let Some(&(u, _)) = work.last() {
                low[u] = low[u].min(low[v]);
            }
            if low[v] == index[v] {
                let mut s = Vec::new();
                while let Some(w) = stack.pop() {
                    on[w] = false;
                    s.push(w);
                    if w == v {
                        break;
                    }
                }
                out.push(s);
            }
        }
    }
    out
}
