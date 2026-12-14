//! The calls of `@inline` functions expanded: the core of the function put at the call, its type
//! variables and dictionaries those of the call, its variables new ones.

use super::writer::Writer;
use super::uses::parts;
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use std::cell::RefCell;
use std::rc::Rc;

/// The `@inline` functions written so far, by address, which the `Arc` beside each keeps.
#[derive(Default)]
pub(crate) struct Inlines {
    written: RefCell<FastMap<usize, Kept>>,
}

type Kept = (Arc<Def>, Rc<Inline>);

struct Inline {
    code: Code,
    /// How the body reads each of the parameters.
    reads: Vec<Reads>,
}

#[derive(Clone, Copy, Default)]
struct Reads {
    times: usize,
    /// In a function value that copies what it reads.
    copied: bool,
}

impl Writer<'_> {
    /// The call of the `@inline` function `d` with `args`, its type variables `types` and its
    /// dictionaries `dicts`: what it gives, `out` taking what runs before.
    pub(super) fn expand(&mut self, d: &Arc<Def>, types: &[Ty], dicts: &[DictSrc], args: Vec<Term>, out: &mut Vec<Stmt>) -> Result<Option<Term>, String> {
        let f = self.inline(d)?;
        let mut places = vec![None; f.code.vars.len()];
        let mut functions: Vec<Option<Term>> = Vec::new();
        for ((p, reads), mut t) in f.code.params.iter().zip(&f.reads).zip(args) {
            let put = match &t.kind {
                Kind::Var(_) => matches!(t.ty, Ty::Fn(..)) && self.unchanged(&t),
                _ => is_fn(&t) && reads.times <= 1 && !(reads.copied && binds(&mut t)),
            };
            match put {
                true => {
                    places[*p as usize] = Some(Place::Term(functions.len()));
                    functions.push(Some(t));
                }
                false => places[*p as usize] = Some(Place::Var(self.hold(t, out))),
            }
        }
        self.binds += usize::from(f.code.binds);
        let mut put = Put { tr: self, code: &f.code, types, mapped: Default::default(), dicts, places, functions };
        Ok(match &f.code.body.kind {
            Kind::Block(ss, t) => {
                for s in ss {
                    let s = put.stmt(s);
                    out.push(s);
                }
                t.as_ref().map(|t| put.term(t))
            }
            _ => Some(put.term(&f.code.body)),
        })
    }

    /// Whether the variable `t` reads is bound once.
    fn unchanged(&self, t: &Term) -> bool {
        matches!(t.kind, Kind::Var(v) if (v as usize) < self.params.len() || self.vars[v as usize].name.base.is_empty())
    }

    fn inline(&self, d: &Arc<Def>) -> Result<Rc<Inline>, String> {
        let key = Arc::as_ptr(d) as usize;
        if let Some((_, f)) = self.inlines.written.borrow().get(&key) {
            return Ok(f.clone());
        }
        let mut code = def(self.defs, d, self.inlines)?;
        let mut reads = vec![Reads::default(); code.params.len()];
        count(&mut code.body, false, &mut reads);
        let f = Rc::new(Inline { code, reads });
        self.inlines.written.borrow_mut().insert(key, (d.clone(), f.clone()));
        Ok(f)
    }
}

/// What stands for a variable of the function expanded: one of the call, or the function at this
/// place in `Put::functions`.
#[derive(Clone, Copy)]
enum Place {
    Var(VarId),
    Term(usize),
}

struct Put<'t, 'c, 'f> {
    tr: &'t mut Writer<'c>,
    code: &'f Code,
    types: &'f [Ty],
    mapped: crate::types::Mapped,
    dicts: &'f [DictSrc],
    places: Vec<Option<Place>>,
    functions: Vec<Option<Term>>,
}

impl Put<'_, '_, '_> {
    fn ty(&mut self, t: &Ty) -> Ty {
        t.map_shared(&mut self.mapped, &mut |k| self.types.get(k as usize).cloned().unwrap_or(UNREACHED))
    }

    fn var(&mut self, v: VarId) -> VarId {
        match self.places[v as usize] {
            Some(Place::Var(w)) => w,
            Some(Place::Term(_)) => unreachable!("a parameter is not bound again"),
            None => {
                let of = &self.code.vars[v as usize];
                let ty = self.ty(&of.ty);
                let w = self.tr.var(of.name, ty);
                self.places[v as usize] = Some(Place::Var(w));
                w
            }
        }
    }

    /// A function put where the one read of it is, or a variable read any number of times.
    fn read(&mut self, v: VarId) -> Term {
        match self.places[v as usize] {
            Some(Place::Term(i)) => match &self.functions[i] {
                Some(Term { kind: Kind::Var(w), .. }) => self.tr.read(*w),
                _ => self.functions[i].take().expect("a function read once"),
            },
            _ => {
                let w = self.var(v);
                self.tr.read(w)
            }
        }
    }

    fn term(&mut self, t: &Term) -> Term {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        let mut named = None;
        let kind = match &t.kind {
            Kind::Var(v) => return self.read(*v),
            Kind::Global(i) => Kind::Global(*i),
            Kind::Lit(l) => Kind::Lit(l.clone()),
            Kind::Call(c) => Kind::Call(Box::new(Call {
                callee: c.callee.clone(),
                types: c.types.iter().map(|t| self.ty(t)).collect(),
                dicts: if c.dicts.is_empty() { c.dicts.clone() } else { c.dicts.iter().map(|d| d.with(self.dicts)).collect() },
                args: self.terms(&c.args),
            })),
            Kind::Apply(f, args) => Kind::Apply(Box::new(self.term(f)), self.terms(args)),
            Kind::Fn(f) => {
                let (node, of) = match f.of {
                    Some(v) => {
                        named = self.written(v);
                        self.held(v)
                    }
                    None => (f.node.filter(|_| !self.functions.iter().any(Option::is_some)), None),
                };
                let params = f.params.iter().map(|p| self.var(*p)).collect();
                Kind::Fn(Box::new(Fn { holds: f.holds, uses: Vec::new(), params, body: self.term(&f.body), node, of }))
            }
            Kind::Tuple(ts) => Kind::Tuple(self.terms(ts)),
            Kind::Case(c) => Kind::Case(Box::new(Case {
                of: self.term(&c.of),
                arms: c.arms.iter().map(|a| Arm { tag: a.tag, bind: a.bind.map(|v| self.var(v)), body: self.term(&a.body) }).collect(),
            })),
            Kind::Block(ss, t) => {
                let ss = ss.iter().map(|s| self.stmt(s)).collect();
                Kind::Block(ss, t.as_ref().map(|t| Box::new(self.term(t))))
            }
            Kind::Scope(t) => Kind::Scope(Box::new(self.term(t))),
            Kind::Later(_) => unreachable!("a function written"),
        };
        Term { kind, ty: self.ty(&t.ty), from: named.or_else(|| t.from.map(|n| self.tr.node(&self.code.nodes[n as usize]))) }
    }

    /// The node the function put for the variable `v` is written as.
    fn written(&self, v: VarId) -> Option<u32> {
        match self.places[v as usize] {
            Some(Place::Term(i)) => self.functions[i].as_ref().filter(|t| is_fn(t))?.from,
            _ => None,
        }
    }

    /// The function the variable `v` holds: the number of the node written for it, or the variable of
    /// the call.
    fn held(&mut self, v: VarId) -> (Option<u64>, Option<VarId>) {
        if let Some(Place::Term(i)) = self.places[v as usize] {
            match &self.functions[i] {
                Some(Term { kind: Kind::Fn(f), .. }) => return (f.node, f.of),
                Some(Term { kind: Kind::Var(w), .. }) => return (None, Some(*w)),
                _ => return (None, None),
            }
        }
        (None, Some(self.var(v)))
    }

    fn terms(&mut self, ts: &[Term]) -> Vec<Term> {
        ts.iter().map(|t| self.term(t)).collect()
    }

    fn stmt(&mut self, s: &Stmt) -> Stmt {
        match s {
            Stmt::Let(v, t) => {
                let t = self.term(t);
                Stmt::Let(self.var(*v), t)
            }
            Stmt::Global(i, t) => Stmt::Global(*i, self.term(t)),
            Stmt::Unpack(vs, t) => {
                let t = self.term(t);
                Stmt::Unpack(vs.iter().map(|v| v.map(|v| self.var(v))).collect(), t)
            }
            Stmt::Do(t) => Stmt::Do(self.term(t)),
        }
    }
}

fn is_fn(t: &Term) -> bool {
    matches!(t.kind, Kind::Fn(_))
}

/// Adds to `reads` the reads in `t` of the first variables; `copied` as in `Reads`.
fn count(t: &mut Term, copied: bool, reads: &mut [Reads]) {
    if stack_low() {
        return on_new_stack(|| count(t, copied, reads));
    }
    if let Kind::Var(v) = &t.kind
        && let Some(r) = reads.get_mut(*v as usize)
    {
        (r.times, r.copied) = (r.times + 1, r.copied || copied);
    }
    let copied = copied || matches!(&t.kind, Kind::Fn(f) if f.holds == Holds::Copies);
    parts(&mut t.kind, &mut |t| count(t, copied, reads));
}

/// Whether `t` binds a variable for what is after it.
fn binds(t: &mut Term) -> bool {
    if stack_low() {
        return on_new_stack(|| binds(t));
    }
    let mut found = matches!(&t.kind, Kind::Block(ss, _) if ss.iter().any(|s| matches!(s, Stmt::Let(..) | Stmt::Unpack(..))));
    parts(&mut t.kind, &mut |t| found = found || binds(t));
    found
}
