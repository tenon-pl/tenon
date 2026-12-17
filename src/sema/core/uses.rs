//! What each function value uses from outside it.

use super::*;
use crate::interp::eval::{on_new_stack, stack_low};

/// Writes `Fn::uses` into each function value of `t`, code of `vars` variables and the parameters
/// `params`; gives `Code::outer` and `Code::again`. A variable a function value uses from outside
/// is one met in it and outside it too.
pub(super) fn uses(t: &mut Term, vars: usize, params: &[VarId]) -> (Vec<u32>, Vec<bool>) {
    let mut w = Walk { of: vec![None; vars], inside: None, fns: Vec::new(), binds: Vec::new() };
    params.iter().for_each(|p| w.bound(*p));
    w.meet(t);
    let Walk { of, fns, binds, .. } = w;
    let depth = |f: Option<usize>| f.map_or(0, |f| fns[f].depth);
    let outer: Vec<u32> = of.iter().map(|o| depth(o.flatten())).collect();
    let mut again = vec![false; vars];
    let mut seen = vec![false; vars];
    for (v, at) in binds {
        let v = v as usize;
        again[v] |= seen[v] || at > outer[v];
        seen[v] = true;
    }
    let mut copies_up: Vec<Option<usize>> = Vec::with_capacity(fns.len());
    for f in &fns {
        copies_up.push(f.up.and_then(|g| if fns[g].copies { Some(g) } else { copies_up[g] }));
    }
    let mut lists: Vec<Vec<VarId>> = vec![Vec::new(); fns.len()];
    let mut met: Vec<(VarId, usize)> = fns.iter().enumerate().flat_map(|(f, x)| x.met.iter().map(move |v| (*v, f))).collect();
    met.sort_unstable();
    for (v, f) in met {
        let mut at = Some(f).filter(|f| fns[*f].copies).or(copies_up[f]);
        while let Some(f) = at.filter(|f| fns[*f].depth > outer[v as usize] && lists[*f].last() != Some(&v)) {
            lists[f].push(v);
            at = copies_up[f];
        }
    }
    let (mut any, mut reads_again) = (vec![u32::MAX; fns.len()], vec![u32::MAX; fns.len()]);
    for f in (0..fns.len()).rev() {
        for v in &fns[f].met {
            any[f] = any[f].min(outer[*v as usize]);
            if again[*v as usize] {
                reads_again[f] = reads_again[f].min(outer[*v as usize]);
            }
        }
        if let Some(g) = fns[f].up {
            any[g] = any[g].min(any[f]);
            reads_again[g] = reads_again[g].min(reads_again[f]);
        }
    }
    let mut out = lists.into_iter().zip(fns.iter().zip(any.into_iter().zip(reads_again))).map(|(list, (f, (any, again)))| Uses { depth: f.depth, list, any: any < f.depth, again: again < f.depth });
    write(t, &mut out);
    (outer, again)
}

struct Walk {
    /// The innermost function value that holds all the places each variable is met in, none in it
    /// for the code around them all.
    of: Vec<Option<Option<usize>>>,
    /// The function value under way, by the order of their starts.
    inside: Option<usize>,
    fns: Vec<Function>,
    /// Each binding of a variable, with the depth of the function value it is in.
    binds: Vec<(VarId, u32)>,
}

struct Function {
    /// The one it is in.
    up: Option<usize>,
    depth: u32,
    copies: bool,
    /// It is under way: `inside` or one around that.
    open: bool,
    /// The variables met in it itself.
    met: rustc_hash::FxHashSet<VarId>,
}

impl Walk {
    fn met(&mut self, v: VarId) {
        if let Some(f) = self.inside {
            self.fns[f].met.insert(v);
        }
        let mut of = self.of[v as usize].unwrap_or(self.inside);
        while let Some(f) = of.map(|f| &self.fns[f]).filter(|f| !f.open) {
            of = f.up;
        }
        self.of[v as usize] = Some(of);
    }

    fn bound(&mut self, v: VarId) {
        self.met(v);
        self.binds.push((v, self.inside.map_or(0, |f| self.fns[f].depth)));
    }

    fn meet(&mut self, t: &mut Term) {
        if stack_low() {
            return on_new_stack(|| self.meet(t));
        }
        match &mut t.kind {
            Kind::Var(v) => self.met(*v),
            Kind::Fn(f) => {
                let here = self.fns.len();
                let depth = self.inside.map_or(0, |f| self.fns[f].depth) + 1;
                self.fns.push(Function { up: self.inside, depth, copies: f.holds == Holds::Copies, open: true, met: Default::default() });
                let outer = self.inside.replace(here);
                f.params.iter().for_each(|p| self.bound(*p));
                self.meet(&mut f.body);
                self.fns[here].open = false;
                self.inside = outer;
            }
            k => {
                match k {
                    Kind::Case(c) => c.arms.iter().filter_map(|a| a.bind).for_each(|v| self.bound(v)),
                    Kind::Block(ss, _) => ss.iter().for_each(|s| match s {
                        Stmt::Let(v, _) => self.bound(*v),
                        Stmt::Unpack(vs, _) => vs.iter().flatten().for_each(|v| self.bound(*v)),
                        Stmt::Global(..) | Stmt::Do(_) => {}
                    }),
                    _ => {}
                }
                parts(k, &mut |t| self.meet(t));
            }
        }
    }
}

/// Writes `out`, by the order the function values start.
fn write(t: &mut Term, out: &mut dyn Iterator<Item = Uses>) {
    if stack_low() {
        return on_new_stack(|| write(t, out));
    }
    if let Kind::Fn(f) = &mut t.kind {
        f.uses = out.next().expect("the uses of each function value");
    }
    parts(&mut t.kind, &mut |t| write(t, out));
}

/// The variables `f` uses from outside it, in increasing order, where `Fn::uses` does not list them;
/// `outer` is `Code::outer`.
pub(crate) fn listed<'f>(f: &'f Fn, outer: &[u32]) -> std::borrow::Cow<'f, [VarId]> {
    fn meet(t: &Term, out: &mut Vec<VarId>) {
        if stack_low() {
            return on_new_stack(|| meet(t, out));
        }
        match &t.kind {
            Kind::Var(v) => out.push(*v),
            Kind::Fn(f) => out.extend_from_slice(&f.params),
            Kind::Case(c) => out.extend(c.arms.iter().filter_map(|a| a.bind)),
            Kind::Block(ss, _) => ss.iter().for_each(|s| match s {
                Stmt::Let(v, _) => out.push(*v),
                Stmt::Unpack(vs, _) => out.extend(vs.iter().flatten()),
                Stmt::Global(..) | Stmt::Do(_) => {}
            }),
            _ => {}
        }
        parts_of(&t.kind, &mut |t| meet(t, out));
    }
    if f.holds == Holds::Copies {
        return (&f.uses.list[..]).into();
    }
    let mut out = Vec::new();
    meet(&f.body, &mut out);
    out.retain(|v| outer[*v as usize] < f.uses.depth);
    out.sort_unstable();
    out.dedup();
    out.into()
}

/// `parts` on a term only read.
pub(crate) fn parts_of<'t>(k: &'t Kind, f: &mut dyn FnMut(&'t Term)) {
    match k {
        Kind::Var(_) | Kind::Global(_) | Kind::Lit(_) | Kind::Later(_) => {}
        Kind::Call(c) => c.args.iter().for_each(f),
        Kind::Apply(g, args) => {
            f(g);
            args.iter().for_each(f);
        }
        Kind::Fn(g) => f(&g.body),
        Kind::Tuple(ts) => ts.iter().for_each(f),
        Kind::Case(c) => {
            f(&c.of);
            c.arms.iter().for_each(|a| f(&a.body));
        }
        Kind::Block(ss, t) => {
            for s in ss {
                match s {
                    Stmt::Let(_, t) | Stmt::Global(_, t) | Stmt::Unpack(_, t) | Stmt::Do(t) => f(t),
                }
            }
            if let Some(t) = t {
                f(t);
            }
        }
        Kind::Scope(t) => f(t),
    }
}

/// `f` on each term directly in `k`, in the order written.
pub(in crate::sema) fn parts(k: &mut Kind, f: &mut dyn FnMut(&mut Term)) {
    match k {
        Kind::Var(_) | Kind::Global(_) | Kind::Lit(_) => {}
        Kind::Call(c) => c.args.iter_mut().for_each(f),
        Kind::Apply(g, args) => {
            f(g);
            args.iter_mut().for_each(f);
        }
        Kind::Fn(g) => f(&mut g.body),
        Kind::Tuple(ts) => ts.iter_mut().for_each(f),
        Kind::Case(c) => {
            f(&mut c.of);
            c.arms.iter_mut().for_each(|a| f(&mut a.body));
        }
        Kind::Block(ss, t) => {
            for s in ss {
                match s {
                    Stmt::Let(_, t) | Stmt::Global(_, t) | Stmt::Unpack(_, t) | Stmt::Do(t) => f(t),
                }
            }
            if let Some(t) = t {
                f(t);
            }
        }
        Kind::Scope(t) => f(t),
        Kind::Later(_) => {}
    }
}
