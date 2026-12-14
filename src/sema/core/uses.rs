//! The variables from outside each function value uses.

use super::*;
use crate::interp::eval::{on_new_stack, stack_low};

/// Writes into each function value of `t`, code of `vars` variables and the parameters `params`,
/// the variables from outside it that it uses: those met outside it too.
pub(super) fn uses(t: &mut Term, vars: usize, params: &[VarId]) {
    let mut w = Walk { of: vec![None; vars], inside: None, fns: Vec::new() };
    params.iter().for_each(|p| w.met(*p));
    w.meet(t);
    let Walk { of, fns, .. } = w;
    let mut lists: Vec<Vec<VarId>> = vec![Vec::new(); fns.len()];
    let mut met: Vec<(VarId, usize)> = fns.iter().enumerate().flat_map(|(f, x)| x.met.iter().map(move |v| (*v, f))).collect();
    met.sort_unstable();
    for (v, f) in met {
        let of = of[v as usize].expect("a variable met");
        let mut at = Some(f);
        while let Some(f) = at.filter(|f| at != of && lists[*f].last() != Some(&v)) {
            lists[f].push(v);
            at = fns[f].up;
        }
    }
    write(t, &mut lists.into_iter());
}

struct Walk {
    /// The innermost function value that holds all the places each variable is met in, none in it
    /// for the code around them all.
    of: Vec<Option<Option<usize>>>,
    /// The function value under way, by the order of their starts.
    inside: Option<usize>,
    fns: Vec<Function>,
}

struct Function {
    /// The one it is in.
    up: Option<usize>,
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

    fn meet(&mut self, t: &mut Term) {
        if stack_low() {
            return on_new_stack(|| self.meet(t));
        }
        match &mut t.kind {
            Kind::Var(v) => self.met(*v),
            Kind::Fn(f) => {
                let here = self.fns.len();
                self.fns.push(Function { up: self.inside, open: true, met: Default::default() });
                let outer = self.inside.replace(here);
                f.params.iter().for_each(|p| self.met(*p));
                self.meet(&mut f.body);
                self.fns[here].open = false;
                self.inside = outer;
            }
            k => {
                match k {
                    Kind::Case(c) => c.arms.iter().filter_map(|a| a.bind).for_each(|v| self.met(v)),
                    Kind::Block(ss, _) => ss.iter().for_each(|s| match s {
                        Stmt::Let(v, _) => self.met(*v),
                        Stmt::Unpack(vs, _) => vs.iter().flatten().for_each(|v| self.met(*v)),
                        Stmt::Global(..) | Stmt::Do(_) => {}
                    }),
                    _ => {}
                }
                parts(k, &mut |t| self.meet(t));
            }
        }
    }
}

/// Writes `lists`, by the order the function values start.
fn write(t: &mut Term, lists: &mut std::vec::IntoIter<Vec<VarId>>) {
    if stack_low() {
        return on_new_stack(|| write(t, lists));
    }
    if let Kind::Fn(f) = &mut t.kind {
        f.uses = lists.next().expect("a list for each function value");
    }
    parts(&mut t.kind, &mut |t| write(t, lists));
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
