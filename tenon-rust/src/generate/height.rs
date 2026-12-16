//! Which closures are passed with their Rust type erased: rustc stops at 128 instances of one
//! generic function on a chain it collects, and each closure passed by its own type to a generic
//! function (a host function's step, a `def`'s function parameter) adds one to such a chain.
use rustc_hash::{FxHashMap, FxHashSet};
use tenon_lang::ir::*;

/// The function a closure is written in: a `def`'s number, or the top level.
pub(super) type Owner = Option<FnId>;

/// The height of each step's body, by the function it is written in and its local.
type Below = FxHashMap<(Owner, LocalId), u32>;

/// The `ByRef` closures, by the function they are written in and their local, that have `levels`
/// or more closures passed by type below them on some chain of calls (`Budget::levels`), through
/// the function parameters of their `def` they read too; `cycles` as `Gen::cycles`.
pub(super) fn erased(p: &Program, levels: u32, cycles: &[FxHashSet<FnId>]) -> FxHashSet<(Owner, LocalId)> {
    let n = p.fns.len();
    let (mut terms, mut calls) = (Vec::new(), Vec::new());
    for i in 0..=n {
        let mut s = Summary::default();
        s.block(p, if i < n { &p.fns[i].body } else { &p.main.body });
        s.calls.sort_unstable();
        s.calls.dedup();
        calls.push(std::mem::take(&mut s.calls));
        terms.push(s);
    }
    let sccs = sccs(&calls);
    let mut scc_of = vec![0; n + 1];
    for (k, s) in sccs.iter().enumerate() {
        for &i in s {
            scc_of[i] = k;
        }
    }
    // Callees' components come first (Tarjan's order), so each height reads only settled ones.
    let mut height = vec![0u32; sccs.len()];
    let mut out = Below::default();
    for (k, s) in sccs.iter().enumerate() {
        let owner = |i: usize| (i < n).then_some(i as FnId);
        if let [i] = s[..]
            && calls[i].binary_search(&(i as FnId)).is_err()
        {
            let mut w = Walk { height: &height, scc_of: &scc_of, me: k, hc: Vec::new(), out: Some((owner(i), &mut out)) };
            height[k] = w.terms(&terms[i].terms, &terms[i].args);
            continue;
        }
        let mut sum = 0u32;
        for &i in s {
            let h = Walk { height: &height, scc_of: &scc_of, me: k, hc: Vec::new(), out: None }.terms(&terms[i].terms, &terms[i].args);
            sum = sum.saturating_add(h);
        }
        height[k] = sum;
        for &i in s {
            let mut w = Walk { height: &height, scc_of: &scc_of, me: usize::MAX, hc: Vec::new(), out: Some((owner(i), &mut out)) };
            w.terms(&terms[i].terms, &terms[i].args);
        }
    }
    settle(p, levels, cycles, &sccs, &out)
}

/// The steps erased, given the height of each step's body (`below`): one is erased where its
/// body, or a function parameter of its `def` it reads, has `levels` or more below it. A
/// parameter has below it the most of what the steps it is given have below them, plus one each,
/// so closures wrapping a parameter from `def` to `def` add up until one is erased, which starts
/// again from one: the `dyn` ends the chain rustc walks. Callers come before callees, and the
/// functions of a component are walked until what their parameters are given settles.
fn settle(p: &Program, levels: u32, cycles: &[FxHashSet<FnId>], sccs: &[Vec<usize>], below: &Below) -> FxHashSet<(Owner, LocalId)> {
    let n = p.fns.len();
    let mut given: Vec<Vec<u32>> = p.fns.iter().map(|f| vec![0; f.params.len()]).collect();
    let mut out = FxHashSet::default();
    for s in sccs.iter().rev() {
        let parts: Vec<Part> = s.iter().map(|&i| Part::of(if i < n { &p.fns[i] } else { &p.main }, i, n)).collect();
        loop {
            let mut changed = false;
            for part in &parts {
                changed |= part.give(p, levels, cycles, below, s, &mut given);
            }
            if !changed {
                break;
            }
        }
        for part in &parts {
            let mine = part.me.map_or(&[][..], |f| &given[f as usize][..]);
            out.extend(part.steps.iter().filter(|st| part.step(levels, below, mine, st).0).map(|st| (part.me, st.l)));
        }
    }
    out
}

/// The steps and `def` calls of a function, for `settle`.
struct Part<'p> {
    me: Owner,
    steps: Vec<Step>,
    calls: Vec<&'p Call>,
    /// The function parameters by local, as their place among the parameters.
    params: FxHashMap<LocalId, usize>,
}

struct Step {
    l: LocalId,
    /// The places of the function parameters it reads.
    reads: Vec<usize>,
}

impl<'p> Part<'p> {
    fn of(f: &'p FnDef, i: usize, n: usize) -> Part<'p> {
        let params: FxHashMap<LocalId, usize> = f.params.iter().enumerate().filter(|(_, q)| q.kind == ParamKind::Fn).map(|(k, q)| (q.local, k)).collect();
        let mut closures = Vec::new();
        let mut calls = Vec::new();
        scan(&f.body, &mut closures, &mut calls);
        let bodies = (!params.is_empty()).then(|| walk::Closures::reads_of(f));
        let steps = closures
            .into_iter()
            .map(|(l, c)| Step { l, reads: bodies.as_ref().map_or_else(Vec::new, |b| b.reads(c).iter().filter_map(|x| params.get(x).copied()).collect()) })
            .collect();
        Part { me: (i < n).then_some(i as FnId), steps, calls, params }
    }

    /// Whether `st` is erased, and what it has below it, counted as an argument: one where erased.
    fn step(&self, levels: u32, below: &Below, mine: &[u32], st: &Step) -> (bool, u32) {
        let b = below.get(&(self.me, st.l)).copied().unwrap_or(0);
        let through = st.reads.iter().map(|&k| mine[k]).max().unwrap_or(0);
        match b >= levels || through >= levels {
            true => (true, 1),
            false => (false, 1 + b.max(through)),
        }
    }

    /// Raises what the function parameters of the functions it calls are given; true where one of
    /// the component `s` changed.
    fn give(&self, p: &Program, levels: u32, cycles: &[FxHashSet<FnId>], below: &Below, s: &[usize], given: &mut [Vec<u32>]) -> bool {
        let mine = self.me.map_or_else(Vec::new, |f| given[f as usize].clone());
        let steps: FxHashMap<LocalId, u32> = self.steps.iter().map(|st| (st.l, self.step(levels, below, &mine, st).1)).collect();
        let mut changed = false;
        for c in &self.calls {
            if matches!(c.tail, Tail::Loop { .. }) {
                continue;
            }
            let erased = self.me.is_some_and(|me| cycles[me as usize].contains(&c.f));
            for (k, (q, a)) in p.function(c.f).params.iter().zip(&c.args).enumerate() {
                if q.kind != ParamKind::Fn {
                    continue;
                }
                let v = match a {
                    Atom::Local(x) if self.params.contains_key(x) => mine[self.params[x]],
                    Atom::Local(x) if !erased && steps.contains_key(x) => steps[x],
                    _ => 1,
                };
                let at = &mut given[c.f as usize][k];
                if v.min(levels) > *at {
                    *at = v.min(levels);
                    changed |= s.contains(&(c.f as usize));
                }
            }
        }
        changed
    }
}

/// The steps (closures `ByRef`, no branch) and `def` calls of `b`, inside its closures too.
fn scan<'p>(b: &'p Block, steps: &mut Vec<(LocalId, &'p Closure)>, calls: &mut Vec<&'p Call>) {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| scan(b, steps, calls));
    }
    for s in &b.stmts {
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
        match (&s.kind, r) {
            (StmtKind::Let(l, _), Rhs::Closure(c)) if c.kind == ClosureKind::ByRef && !c.branch => steps.push((*l, c)),
            (_, Rhs::Call(c)) => calls.push(c),
            _ => {}
        }
        for blk in walk::blocks(r) {
            scan(blk, steps, calls);
        }
    }
}

/// What the height of a function's code is made of, its blocks flattened: the steps written in
/// it, each followed by the terms of its body, and the functions it calls.
#[derive(Default)]
struct Summary {
    terms: Vec<Term>,
    /// The locals `def` calls are given, which `Term::Call` ranges over.
    args: Vec<LocalId>,
    /// The functions called, inside its closures too.
    calls: Vec<FnId>,
}

enum Term {
    /// A step, the next `len` terms its body's.
    Closure { l: LocalId, level: bool, len: usize },
    Call { f: FnId, args: (usize, usize) },
    Uses(FnId),
}

impl Summary {
    fn block(&mut self, p: &Program, b: &Block) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.block(p, b));
        }
        for s in &b.stmts {
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            match (&s.kind, r) {
                (StmtKind::Let(l, _), Rhs::Closure(c)) => {
                    let at = self.terms.len();
                    self.terms.push(Term::Closure { l: *l, level: c.kind == ClosureKind::ByRef && !c.branch, len: 0 });
                    self.block(p, &c.body);
                    let end = self.terms.len();
                    if let Term::Closure { len, .. } = &mut self.terms[at] {
                        *len = end - at - 1;
                    }
                    continue;
                }
                (_, Rhs::Call(c)) => {
                    self.calls.push(c.f);
                    let from = self.args.len();
                    self.args.extend(c.args.iter().filter_map(|a| if let Atom::Local(l) = a { Some(*l) } else { None }));
                    self.terms.push(Term::Call { f: c.f, args: (from, self.args.len()) });
                }
                _ => fns_of(p, r, &mut |f| {
                    self.calls.push(f);
                    self.terms.push(Term::Uses(f));
                }),
            }
            for blk in walk::blocks(r) {
                self.block(p, blk);
            }
        }
    }
}

struct Walk<'a> {
    height: &'a [u32],
    scc_of: &'a [usize],
    /// The component being summed: its own calls count nothing here.
    me: usize,
    /// The height of each closure written so far, as an argument a `def` call adds below it.
    hc: Vec<(LocalId, u32)>,
    /// Where the height of each step's body goes.
    out: Option<(Owner, &'a mut Below)>,
}

impl Walk<'_> {
    /// The most closures passed by their type on a chain of calls starting in the code of `ts`.
    fn terms(&mut self, ts: &[Term], args: &[LocalId]) -> u32 {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.terms(ts, args));
        }
        let (mut h, mut i) = (0, 0);
        while let Some(t) = ts.get(i) {
            i += 1;
            let here = match t {
                Term::Closure { l, level, len } => {
                    let below = self.terms(&ts[i..i + len], args);
                    i += len;
                    if *level && let Some((owner, out)) = &mut self.out {
                        out.insert((*owner, *l), below);
                    }
                    let here = below.saturating_add(*level as u32);
                    self.hc.push((*l, here));
                    here
                }
                Term::Call { f, args: (from, to) } => {
                    let given = args[*from..*to].iter().filter_map(|a| self.hc.iter().rev().find(|(l, _)| l == a).map(|(_, h)| *h)).max();
                    self.callee(*f).saturating_add(given.unwrap_or(0))
                }
                Term::Uses(f) => self.callee(*f),
            };
            h = h.max(here);
        }
        h
    }

    fn callee(&self, f: FnId) -> u32 {
        let k = self.scc_of[f as usize];
        if k == self.me { 0 } else { self.height[k] }
    }
}

/// The functions `r` itself calls: a `def`, a conversion, or a method of a dictionary it passes.
fn fns_of(p: &Program, r: &Rhs, f: &mut dyn FnMut(FnId)) {
    match r {
        Rhs::Call(c) => f(c.f),
        Rhs::Convert(Conv::Fn { f: g, .. }, _) => f(*g),
        Rhs::Method(m) => dict_fns(p, &m.dict, f),
        Rhs::Builtin(b) => b.dicts.iter().for_each(|d| dict_fns(p, d, f)),
        _ => {}
    }
}

fn dict_fns(p: &Program, d: &DictExpr, f: &mut dyn FnMut(FnId)) {
    match d {
        DictExpr::Impl { imp, subs, .. } => {
            for m in &p.impls[*imp as usize].methods {
                match m {
                    MethodImpl::Def { f: g, .. } => f(*g),
                    MethodImpl::Instances(fs) => fs.iter().for_each(|g| f(*g)),
                    _ => {}
                }
            }
            subs.iter().for_each(|s| dict_fns(p, s, f));
        }
        DictExpr::Tuple { subs, .. } => subs.iter().for_each(|s| dict_fns(p, s, f)),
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
