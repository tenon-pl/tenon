//! The core as the judgement writes it (`judge`): every type and choice in it known, but not the
//! dictionaries of its calls, its calls of `@inline` functions as they are, and a scope wherever
//! one may be needed. `def` and `tops` make it the core, once the source it is in is read.

use super::expand::{Given, acts, runs};
use super::writer::{Writer, global_ty};
use super::packed::Packed;
use super::uses::parts;
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::interp::run::Gives;
use crate::sema::ast::Slot;
use crate::sema::check::Dropped;
use crate::sema::judge::nodes;
use crate::sema::program::Compiled;
use crate::types::traits::{Ob, Want, sources};
use std::sync::Mutex;

type R<T> = Result<T, String>;

/// Variables, each with the place of its type in a list.
pub(crate) type Vars = Box<[(Name, u32)]>;

/// A function; the variable `k` of its types is that of its signature.
pub(crate) struct Draft {
    /// What it is written from and the number of its first node.
    pub(crate) text: Pipe,
    pub(crate) first: u32,
    pub(crate) types: Box<[Ty]>,
    pub(crate) vars: Vars,
    pub(crate) params: Vec<VarId>,
    pub(crate) body: Packed,
    /// What its calls need of the implementations: in it `Call::dicts` are the places here.
    pub(crate) needs: Box<[Ob]>,
    /// The steps that drop the value before them.
    pub(crate) drops: Vec<Dropped>,
    pub(crate) reads: std::sync::OnceLock<super::reads::Reads>,
}

/// Steps of one sequence.
pub(crate) struct TopDraft {
    pub(crate) types: Box<[Ty]>,
    pub(crate) vars: Vars,
    pub(crate) needs: Box<[Ob]>,
    /// The value and the variables before them.
    pub(crate) value: Option<VarId>,
    pub(crate) before: Vec<(Name, VarId)>,
    pub(crate) items: Vec<Item>,
    pub(crate) after: Vec<(Name, VarId)>,
    pub(crate) drops: Vec<Dropped>,
}

pub(crate) struct Item {
    /// The address of the step (`Top::pipe`).
    pub(crate) at: usize,
    /// The number of its first node.
    pub(crate) first: u32,
    /// A `Block` of its statements.
    pub(crate) stmts: Packed,
    /// The value before the next step.
    pub(crate) value: Option<VarId>,
}

/// The drafts of the statements of a program, the last judged last.
#[derive(Default)]
pub(crate) struct Drafts(Mutex<Vec<Arc<TopDraft>>>);

impl Drafts {
    pub(crate) fn all(&self) -> Vec<Arc<TopDraft>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn push(&self, d: TopDraft) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::new(d));
    }
}

impl Clone for Drafts {
    fn clone(&self) -> Drafts {
        Drafts(Mutex::new(self.all()))
    }
}

impl PartialEq for Drafts {
    fn eq(&self, _: &Drafts) -> bool {
        true
    }
}

impl std::fmt::Debug for Drafts {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Drafts")
    }
}

/// The core of the function `d`, whose program defines `defs`, its calls of `@inline` functions
/// expanded by those of `inlines`; the body of an `@inline` one in no scope.
pub(crate) fn def(defs: &[Arc<Def>], d: &Arc<Def>, inlines: &Inlines) -> R<Code> {
    written(defs, d, inlines, false)
}

/// The core of the function `d`, its calls of `@inline` functions left as `Callee::Inline`.
pub(super) fn layer(defs: &[Arc<Def>], d: &Arc<Def>, inlines: &Inlines) -> R<Code> {
    written(defs, d, inlines, true)
}

fn written(defs: &[Arc<Def>], d: &Arc<Def>, inlines: &Inlines, layer: bool) -> R<Code> {
    let draft = d.wheres.1.get().ok_or_else(|| format!("{}: its body is not checked", d.full()))?;
    let Draft { text, first, params, needs, .. } = &**draft;
    let mut body = draft.body.term(&draft.types);
    let mut vars: Vec<Var> = typed(&draft.vars, &draft.types).collect();
    for (v, n) in params.iter().zip(d.params.iter().map(|p| p.name).chain(d.last)) {
        vars[*v as usize].name = n.into();
    }
    if d.inline {
        loop {
            body = match &mut body.kind {
                Kind::Scope(t) => take(t),
                Kind::Block(ss, None) if matches!(&ss[..], [Stmt::Do(_)]) => match ss.pop() {
                    Some(Stmt::Do(t)) => t,
                    _ => unreachable!("a statement run"),
                },
                _ => break,
            };
        }
    }
    let mut tr = Writer::new(defs, d.sig.vars(), inlines);
    (tr.vars, tr.params) = (vars, params.clone());
    let mut f = Finish { needs, wheres: &d.wheres.get(), text: nodes(text), first: *first, layer, here: None, tr };
    f.value(&mut body)?;
    Ok(f.tr.finish(d.text, d.wheres.get(), params.clone(), d.sig.result.clone(), body))
}

fn typed(vars: &[(Name, u32)], types: &[Ty]) -> impl Iterator<Item = Var> {
    vars.iter().map(|(name, k)| Var { name: *name, ty: types[*k as usize].clone() })
}

/// The core of the item `i` of `d` alone, written from `text` in the module `module`, its calls of `@inline`
/// functions left as `Callee::Inline`.
#[cfg(debug_assertions)]
pub(super) fn item(defs: &[Arc<Def>], d: &TopDraft, i: usize, text: &Pipe, module: Sym, inlines: &Inlines) -> R<Code> {
    let mut tr = Writer::new(defs, 0, inlines);
    tr.vars = typed(&d.vars, &d.types).collect();
    let item = &d.items[i];
    let mut f = Finish { needs: &d.needs, wheres: &Vec::new(), text: nodes(text), first: item.first, layer: true, here: None, tr };
    let mut body = item.stmts.term(&d.types);
    let mut out = Vec::new();
    if let Kind::Block(ss, _) = &mut body.kind {
        std::mem::take(ss).into_iter().try_for_each(|s| f.stmt(s, &mut out))?;
    }
    Ok(f.tr.finish(module, Vec::new(), Vec::new(), Ty::Nothing, Term::new(Kind::Block(out, None), Ty::Nothing)))
}

/// The top-level statements of `c` from `from` on that run, after those that left `before` in each
/// sequence.
pub(crate) fn tops(c: &Compiled, from: usize, before: &[Left], inlines: &Inlines) -> R<Tops> {
    let drafts = c.drafts.all();
    let items: FastMap<usize, (&TopDraft, usize)> = drafts.iter().flat_map(|d| d.items.iter().enumerate().map(|(i, t)| (t.at, (&**d, i)))).collect();
    let mut tr = Writer::new(&c.defs, 0, inlines);
    let mut params = Vec::new();
    let mut seqs: Vec<(Option<VarId>, FastMap<Name, VarId>)> = Vec::new();
    for seq in 0..=c.seqs.len() {
        let left = before.get(seq);
        let value = left.and_then(|l| l.value.as_ref()).map(|t| tr.made(known(t, 0)));
        let vars: Vec<(Name, VarId)> = left.map_or(&[][..], |l| &l.vars).iter().map(|(n, t)| (*n, tr.var(*n, known(t, 0)))).collect();
        params.extend(value.into_iter().chain(vars.iter().map(|(_, v)| *v)));
        seqs.push((value, vars.into_iter().collect()));
    }
    let module = |seq: usize| if seq == 0 { c.globals.space.own } else { c.seqs[seq - 1] };
    let mut modules: Vec<(usize, Sym)> = Vec::new();
    let mut out = Vec::new();
    let mut now: Vec<Option<(*const TopDraft, Vec<VarId>)>> = vec![None; c.seqs.len() + 1];
    let mut f = Finish { needs: &[], wheres: &Vec::new(), text: Vec::new(), first: 0, layer: false, here: None, tr };
    for t in c.program[from..].iter().filter(|t| t.run) {
        if modules.last().is_none_or(|(_, m)| *m != module(t.seq)) {
            modules.push((out.len(), module(t.seq)));
        }
        let (x, names) = &mut seqs[t.seq];
        if t.gives == Gives::Fn {
            let Pipe::Var(Slot::Local(n, _), _) = &*t.pipe else { return Err(format!("{} is no function variable", crate::sema::ast::stage(&t.pipe))) };
            let v = names.get(n).ok_or_else(|| format!("{n} is read before it is bound"))?;
            *x = Some(f.tr.hold(f.tr.read(*v), &mut out));
            continue;
        }
        let Some((d, i)) = items.get(&(Arc::as_ptr(&t.pipe) as usize)).copied() else { return Err(format!("{}: a statement not checked", crate::sema::ast::stage(&t.pipe))) };
        if now[t.seq].as_ref().is_none_or(|(p, _)| !std::ptr::eq(*p, d)) {
            let mut at: Vec<VarId> = (0..d.vars.len() as VarId).map(|k| k + f.tr.vars.len() as VarId).collect();
            f.tr.vars.extend(typed(&d.vars, &d.types));
            if let (Some(v), Some(x)) = (d.value, *x) {
                at[v as usize] = x;
            }
            for (n, v) in &d.before {
                if let Some(w) = names.get(n) {
                    at[*v as usize] = *w;
                }
            }
            names.extend(d.after.iter().map(|(n, v)| (*n, at[*v as usize])));
            now[t.seq] = Some((d, at));
        }
        let at = &now[t.seq].as_ref().expect("a draft begun").1;
        f.needs = &d.needs;
        let item = &d.items[i];
        (f.text, f.first) = (nodes(&t.pipe), item.first);
        let mut body = item.stmts.term(&d.types);
        renumber(&mut body, at);
        if let Kind::Block(ss, _) = &mut body.kind {
            std::mem::take(ss).into_iter().try_for_each(|s| f.stmt(s, &mut out))?;
        }
        *x = item.value.map(|v| at[v as usize]);
    }
    let tr = f.tr;
    let value = seqs[0].0.map(|x| Box::new(tr.read(x)));
    let result = value.as_ref().map_or(Ty::Nothing, |t| t.ty.clone());
    let body = Term::new(Kind::Block(out, value), result.clone());
    let left = seqs.into_iter().map(|(x, names)| {
        let mut vars: Vec<(Name, VarId)> = names.into_iter().collect();
        vars.sort_by_key(|(_, v)| *v);
        Ends { value: x, vars }
    });
    let left = left.collect();
    Ok(Tops { code: tr.finish(module(0), Vec::new(), params, result, body), modules, left })
}

fn renumber_stmt(s: &mut Stmt, at: &[VarId]) {
    match s {
        Stmt::Let(v, t) => {
            *v = at[*v as usize];
            renumber(t, at);
        }
        Stmt::Unpack(vs, t) => {
            vs.iter_mut().flatten().for_each(|v| *v = at[*v as usize]);
            renumber(t, at);
        }
        Stmt::Global(_, t) | Stmt::Do(t) => renumber(t, at),
    }
}

/// Each variable `v` of `t` made `at[v]`.
fn renumber(t: &mut Term, at: &[VarId]) {
    if stack_low() {
        return on_new_stack(|| renumber(t, at));
    }
    match &mut t.kind {
        Kind::Var(v) => *v = at[*v as usize],
        Kind::Block(ss, r) => {
            ss.iter_mut().for_each(|s| renumber_stmt(s, at));
            r.iter_mut().for_each(|t| renumber(t, at));
        }
        k => {
            match k {
                Kind::Fn(f) => {
                    f.params.iter_mut().for_each(|v| *v = at[*v as usize]);
                    f.of.iter_mut().for_each(|v| *v = at[*v as usize]);
                }
                Kind::Case(c) => c.arms.iter_mut().filter_map(|a| a.bind.as_mut()).for_each(|v| *v = at[*v as usize]),
                _ => {}
            }
            parts(k, &mut |t| renumber(t, at));
        }
    }
}

pub(crate) fn take(t: &mut Term) -> Term {
    std::mem::replace(t, Term::new(Kind::Global(0), Ty::Nothing))
}

/// `out`, then what `t` gives.
pub(crate) fn close(out: Vec<Stmt>, t: Option<Term>) -> Term {
    match t {
        Some(t) if out.is_empty() => t,
        t => {
            let ty = t.as_ref().map_or(Ty::Nothing, |t| t.ty.clone());
            Term::new(Kind::Block(out, t.map(Box::new)), ty)
        }
    }
}

struct Finish<'d, 'c> {
    tr: Writer<'c>,
    needs: &'d [Ob],
    wheres: &'d Wheres,
    /// The nodes of the text under way, and the number of the first.
    text: Vec<&'d Pipe>,
    first: u32,
    /// The calls of `@inline` functions are left as `Callee::Inline`.
    layer: bool,
    /// The variable bound last to a function value that shares this run.
    here: Option<VarId>,
}

impl Finish<'_, '_> {
    /// `t` with the statements it runs before its value in it.
    fn value(&mut self, t: &mut Term) -> R<()> {
        if matches!(t.kind, Kind::Var(_) | Kind::Global(_) | Kind::Lit(_)) {
            t.from = self.node(t.from);
            return Ok(());
        }
        let mut out = Vec::new();
        let x = self.step(take(t), &mut out)?;
        *t = close(out, x);
        Ok(())
    }

    /// What `t` gives, `out` taking what it runs before; none where it gives no value.
    fn step(&mut self, mut t: Term, out: &mut Vec<Stmt>) -> R<Option<Term>> {
        if stack_low() {
            return on_new_stack(|| self.step(t, out));
        }
        match &mut t.kind {
            Kind::Var(_) | Kind::Global(_) | Kind::Lit(_) => {}
            Kind::Later(_) => return Err("a term not decided".into()),
            Kind::Block(ss, r) => {
                for s in std::mem::take(ss) {
                    self.stmt(s, out)?;
                }
                return match r {
                    Some(r) => self.step(take(r), out),
                    None => Ok(None),
                };
            }
            Kind::Scope(inner) => {
                let (binds, from) = (self.tr.binds, out.len());
                let x = self.step(take(inner), out)?;
                // To make a function value runs nothing.
                let made = !out[from..].iter().any(acts) && x.as_ref().is_some_and(|x| !runs(x) && self.tr.gives(x) == Given::Fn(Holds::Copies));
                if made {
                    self.tr.binds = binds;
                }
                if self.tr.binds == binds {
                    return Ok(x);
                }
                self.tr.binds = binds;
                let nothing = x.is_none();
                **inner = close(out.split_off(from), x);
                if nothing {
                    out.push(Stmt::Do(t));
                    return Ok(None);
                }
            }
            Kind::Call(c) => {
                c.args.iter_mut().try_for_each(|a| self.value(a))?;
                let mut same = false;
                let mut dicts = Vec::new();
                for d in c.dicts.iter() {
                    let DictSrc::Slot(k) = d else { unreachable!("a need of the draft") };
                    let need = &self.needs[*k as usize];
                    let found = sources(&need.want, &need.args, &need.who, self.wheres)?;
                    same |= found.is_empty() && matches!(need.want, Want::Compare);
                    dicts.extend(found);
                }
                match &mut c.callee {
                    Callee::Def(d) => {
                        let now = self.latest(d);
                        if now.inline {
                            let nothing = now.sig.gives_nothing();
                            if self.layer {
                                c.callee = Callee::Inline(Box::new(self.tr.site(&now, &mut c.args)?));
                                c.dicts = dicts.into();
                                t.from = self.node(t.from);
                                if nothing {
                                    out.push(Stmt::Do(t));
                                    return Ok(None);
                                }
                                return Ok(Some(t));
                            }
                            let x = self.tr.expand(&now, &c.types, &dicts, std::mem::take(&mut c.args), out)?;
                            return Ok(match x {
                                Some(x) if !nothing => Some(x),
                                Some(x) => {
                                    if !matches!(x.kind, Kind::Var(_) | Kind::Lit(_)) {
                                        out.push(Stmt::Do(x));
                                    }
                                    None
                                }
                                None => None,
                            });
                        }
                        *d = now;
                    }
                    Callee::Builtin(b) if same => c.callee = Callee::Same(b.clone()),
                    _ => {}
                }
                if !c.dicts.is_empty() {
                    c.dicts = dicts.into();
                }
            }
            Kind::Apply(f, args) => {
                // What a function value made here binds is counted where it is written.
                if !matches!(f.kind, Kind::Var(v) if self.here == Some(v)) {
                    self.tr.binds += 1;
                }
                self.value(f)?;
                args.iter_mut().try_for_each(|a| self.value(a))?;
            }
            Kind::Fn(f) => self.value(&mut f.body)?,
            Kind::Tuple(ts) => ts.iter_mut().try_for_each(|t| self.value(t))?,
            Kind::Case(c) => {
                self.value(&mut c.of)?;
                c.arms.iter_mut().try_for_each(|a| self.value(&mut a.body))?;
            }
        }
        t.from = self.node(t.from);
        Ok(Some(t))
    }

    /// The place in the `Code` of the node of this number.
    fn node(&mut self, n: Option<u32>) -> Option<u32> {
        n.map(|n| self.tr.node(self.text[(n - self.first) as usize]))
    }

    fn stmt(&mut self, s: Stmt, out: &mut Vec<Stmt>) -> R<()> {
        match s {
            Stmt::Let(v, t) => {
                let t = self.given(t, out)?;
                if matches!(&t.kind, Kind::Fn(f) if f.holds == Holds::Shares) {
                    self.here = Some(v);
                }
                out.push(Stmt::Let(v, t));
            }
            Stmt::Global(i, t) => {
                let t = self.given(t, out)?;
                out.push(Stmt::Global(i, t));
                self.tr.binds += 1;
                debug_assert!(global_ty(i) != Ty::Nothing);
            }
            Stmt::Unpack(vs, t) => {
                let t = self.given(t, out)?;
                out.push(Stmt::Unpack(vs, t));
            }
            Stmt::Do(t) => {
                let t = self.step(t, out)?;
                out.extend(t.filter(|t| !matches!(t.kind, Kind::Var(_) | Kind::Lit(_))).map(Stmt::Do));
            }
        }
        Ok(())
    }

    fn given(&mut self, t: Term, out: &mut Vec<Stmt>) -> R<Term> {
        self.step(t, out)?.ok_or_else(|| "no value where one is bound".into())
    }

    /// The definition a call of `d` runs, which may stand for one read with it.
    fn latest(&self, d: &Arc<Def>) -> Arc<Def> {
        match d.open && d.inline {
            true => d.real.get().unwrap_or(d).clone(),
            false => self.tr.latest(d),
        }
    }
}
