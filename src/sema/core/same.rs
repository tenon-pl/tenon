//! The core as a list of what it does, in order: each part on a line of its own, its variables
//! numbered as they come, so that two cores are the same where they do the same in the same order.
//! A name made for a value already had, and a block in another, do nothing.

use super::uses::parts;
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use std::fmt::Write as _;

/// `c` as its lines; types as they are, and for a call, a function value or a function of a function
/// value what names it at run time.
pub(crate) fn lines(c: &Code) -> Vec<String> {
    let mut l = Lines { c, at: FastMap::default(), bound: FastMap::default(), next: 0, out: Vec::new() };
    c.params.iter().for_each(|p| l.bind(*p));
    l.count(&c.body);
    for p in &c.params {
        l.name(*p);
    }
    let r = l.term(&c.body);
    if c.result != Ty::Nothing {
        l.out.push(format!("give {r}"));
    }
    l.out
}

struct Lines<'c> {
    c: &'c Code,
    /// What stands for each variable.
    at: FastMap<VarId, String>,
    /// How often each is bound.
    bound: FastMap<VarId, usize>,
    next: usize,
    out: Vec<String>,
}

impl Lines<'_> {
    fn bind(&mut self, v: VarId) {
        *self.bound.entry(v).or_default() += 1;
    }

    fn count(&mut self, t: &Term) {
        let mut t = t.clone();
        self.count_in(&mut t);
    }

    fn count_in(&mut self, t: &mut Term) {
        if stack_low() {
            return on_new_stack(|| self.count_in(t));
        }
        if let Kind::Block(ss, _) = &t.kind {
            for s in ss {
                match s {
                    Stmt::Let(v, _) => self.bind(*v),
                    Stmt::Unpack(vs, _) => vs.iter().flatten().for_each(|v| self.bind(*v)),
                    Stmt::Global(..) | Stmt::Do(_) => {}
                }
            }
        }
        parts(&mut t.kind, &mut |t| self.count_in(t));
    }

    fn fresh(&mut self) -> String {
        self.next += 1;
        format!("v{}", self.next)
    }

    fn name(&mut self, v: VarId) -> String {
        if let Some(n) = self.at.get(&v) {
            return n.clone();
        }
        let n = self.fresh();
        self.at.insert(v, n.clone());
        n
    }

    /// Whether the variable `v` is only a name for the value bound to it.
    fn alias(&self, v: VarId) -> bool {
        self.c.vars[v as usize].name.base.is_empty() && self.bound.get(&v) == Some(&1)
    }

    fn emit(&mut self, ty: &Ty, what: String) -> String {
        let n = self.fresh();
        self.out.push(format!("{n}:{ty} = {what}"));
        n
    }

    fn terms(&mut self, ts: &[Term]) -> String {
        ts.iter().map(|t| self.term(t)).collect::<Vec<_>>().join(", ")
    }

    /// The lines of `f` within braces.
    fn within(&mut self, head: String, f: impl FnOnce(&mut Self)) {
        self.out.push(format!("{head} {{"));
        f(self);
        self.out.push("}".into());
    }

    fn term(&mut self, t: &Term) -> String {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        let from = |t: &Term| t.from.as_ref().map(|p| p.place().get().map_or_else(|| crate::sema::ast::stage(p), |w| w.as_str().to_string())).unwrap_or_default();
        match &t.kind {
            Kind::Var(v) if self.bound.get(v).is_some_and(|n| *n > 1) => {
                let n = self.name(*v);
                self.emit(&t.ty, format!("read {n}"))
            }
            Kind::Var(v) => self.name(*v),
            Kind::Global(i) => self.emit(&t.ty, crate::interp::vars::var(*i).shown()),
            Kind::Lit(l) => l.written().to_string(),
            Kind::Call(Call { callee: Callee::Join(_, Joins { applies: true, .. }), args, .. }) if let [Term { kind: Kind::Fn(f), .. }, x] = &args[..] => {
                let x = self.term(x);
                self.at.insert(f.params[0], x);
                self.term(&f.body)
            }
            Kind::Call(c) => {
                let args = self.terms(&c.args);
                let types = c.types.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", ");
                let mut what = format!("{}<{types}>[{}]({args})", c.callee.name(), c.dicts.len());
                match &c.callee {
                    Callee::Join(..) | Callee::Convert(_) => {}
                    _ => _ = write!(what, " # {}", from(t)),
                }
                self.emit(&t.ty, what)
            }
            Kind::Apply(f, args) => {
                let f = self.term(f);
                let args = self.terms(args);
                self.emit(&t.ty, format!("({f})({args}) # {}", from(t)))
            }
            Kind::Fn(f) => {
                let n = self.fresh();
                let of = f.of.map(|v| self.name(v)).unwrap_or_default();
                for p in &f.params {
                    let v = self.fresh();
                    self.at.insert(*p, v);
                }
                let head = f.params.iter().map(|p| format!("{}:{}", self.at[p], self.c.vars[*p as usize].ty)).collect::<Vec<_>>().join(", ");
                let on_its_own = |args: &[Term]| args.len() == f.params.len() && args.iter().zip(&f.params).all(|(a, p)| matches!(a.kind, Kind::Var(v) if v == *p));
                let calls = matches!(&f.body.kind, Kind::Call(c) if on_its_own(&c.args));
                let node = f.node.map(|n| n.to_string()).unwrap_or_default();
                self.within(format!("{n}:{} = fn {} node {node} of {of} ({head}){} # {}", t.ty, if f.holds == Holds::Shares && !f.uses.is_empty() { "&" } else { "" }, if calls { " calls" } else { "" }, from(t)), |l| {
                    let r = l.term(&f.body);
                    l.out.push(format!("give {r}"));
                });
                n
            }
            Kind::Tuple(ts) => {
                let ts = self.terms(ts);
                self.emit(&t.ty, format!("({ts}) # {}", from(t)))
            }
            Kind::Case(c) => {
                let of = self.term(&c.of);
                let n = self.fresh();
                self.within(format!("{n}:{} = case {of}", t.ty), |l| {
                    for a in &c.arms {
                        let bind = a.bind.map(|v| format!("{}:{}", l.name(v), l.c.vars[v as usize].ty)).unwrap_or_default();
                        l.within(format!("{} {bind} ->", a.tag.map_or("_", |t| t.as_str())), |l| {
                            let r = l.term(&a.body);
                            if t.ty != Ty::Nothing {
                                l.out.push(format!("give {r}"));
                            }
                        });
                    }
                });
                n
            }
            Kind::Block(ss, r) => {
                for s in ss {
                    self.stmt(s);
                }
                r.as_ref().map(|r| self.term(r)).unwrap_or_default()
            }
            Kind::Scope(x) if !assigns(&mut x.as_ref().clone()) => self.term(x),
            Kind::Scope(x) => {
                let n = self.fresh();
                self.within(format!("{n}:{} = scope", t.ty), |l| {
                    let r = l.term(x);
                    l.out.push(format!("give {r}"));
                });
                n
            }
            Kind::Later(n) => format!("later {n}"),
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let(v, t) => {
                let r = self.term(t);
                match self.alias(*v) {
                    true => _ = self.at.insert(*v, r),
                    false => {
                        let n = self.name(*v);
                        self.out.push(format!("{n}:{} := {r}", t.ty));
                    }
                }
            }
            Stmt::Global(i, t) => {
                let r = self.term(t);
                self.out.push(format!("{} := {r}", crate::interp::vars::var(*i).shown()));
            }
            Stmt::Unpack(vs, t) => {
                let r = self.term(t);
                let vs = vs.iter().map(|v| v.map_or("_".into(), |v| self.name(v))).collect::<Vec<_>>().join(", ");
                self.out.push(format!("({vs}) := {r}"));
            }
            Stmt::Do(t) => _ = self.term(t),
        }
    }
}

/// Whether to run `t` may assign a global variable or call a function value, which may.
fn assigns(t: &mut Term) -> bool {
    if stack_low() {
        return on_new_stack(|| assigns(t));
    }
    match &t.kind {
        Kind::Apply(..) => return true,
        Kind::Fn(f) if f.holds == Holds::Copies => return false,
        Kind::Block(ss, _) if ss.iter().any(|s| matches!(s, Stmt::Global(..))) => return true,
        _ => {}
    }
    let mut found = false;
    parts(&mut t.kind, &mut |t| found = found || assigns(t));
    found
}

/// Whether the line `b` is `a`, or the same function value with a number or a variable that tells it
/// apart where `a` has none.
fn alike(a: &str, b: &str) -> bool {
    if a.ends_with("# ") && b.starts_with(a) {
        return true;
    }
    let parts = |l: &str| {
        let (head, rest) = l.split_once(" node ")?;
        let (node, rest) = rest.split_once(" of ")?;
        let (of, rest) = rest.split_once(" (")?;
        Some((head.to_string(), node.to_string(), of.to_string(), rest.to_string()))
    };
    a == b || matches!((parts(a), parts(b)), (Some(a), Some(b)) if a.0 == b.0 && a.3 == b.3 && (a.1.is_empty() && a.2.is_empty() || !b.2.is_empty()))
}

/// The first lines where `a` and `b` differ; none where they are the same.
pub(crate) fn differ(a: &Code, b: &Code) -> Option<String> {
    let (a, b) = (lines(a), lines(b));
    let k = a.iter().zip(&b).take_while(|(x, y)| alike(x, y)).count();
    let at = |l: &[String]| l.get(k).cloned().unwrap_or_else(|| "nothing".into());
    (k < a.len().max(b.len())).then(|| format!("line {k}: was {} now {}", at(&a), at(&b)))
}
