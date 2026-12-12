//! The check of the core: each term's type follows from its parts, types are equal or wrong, and
//! nothing is chosen but the `@junction` and `@convert` of each site once more, on the final types.

use super::*;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::sema::select::{self, Pick};
use crate::types::Rep;
use crate::types::traits::{Dict, ImplDef, Trait};

type R<T> = Result<T, String>;

/// Checks `t`, whose program defines `defs`.
pub(crate) fn tops(defs: &[Arc<Def>], t: &Tops) -> R<()> {
    checked(defs, &t.code, &t.modules)
}

/// Checks `c`, whose program defines `defs`.
pub(crate) fn code(defs: &[Arc<Def>], c: &Code) -> R<()> {
    checked(defs, c, &[])
}

fn checked(defs: &[Arc<Def>], c: &Code, modules: &[(usize, Sym)]) -> R<()> {
    let cx = &mut Check { c, roles: select::applying(defs, c.module), owner: vec![None; c.vars.len()], inside: Vec::new(), fns: 0 };
    for v in &c.vars {
        if known(&v.ty, c.tys) != v.ty {
            return Err(format!("the variable {} is {}, of no type variable of the signature", v.name, v.ty));
        }
    }
    for p in &c.params {
        cx.own(*p)?;
    }
    match &c.body.kind {
        Kind::Block(ss, t) if !modules.is_empty() => {
            for (i, s) in ss.iter().enumerate() {
                if let Some((_, m)) = modules.iter().rfind(|(k, _)| *k == i) {
                    cx.roles = select::applying(defs, *m);
                }
                cx.stmt(s)?;
            }
            t.iter().try_for_each(|t| cx.term(t))?;
        }
        _ => cx.term(&c.body)?,
    }
    match c.result {
        Ty::Nothing => Ok(()),
        _ => cx.same(&c.body, &c.result, || "its result".into()),
    }
}

struct Check<'c> {
    c: &'c Code,
    roles: Arc<[Arc<Def>]>,
    /// The function value each variable is of, by its number, 0 for none.
    owner: Vec<Option<usize>>,
    /// The function values around, each with its number.
    inside: Vec<(usize, &'c Fn)>,
    fns: usize,
}

/// `t` as written, else the term itself, on one short line.
fn at(t: &Term) -> String {
    let mut s = t.from.as_ref().map_or_else(|| t.to_string(), crate::sema::ast::show);
    if let Some((i, _)) = s.char_indices().nth(160) {
        s.truncate(i);
    }
    s
}

impl<'c> Check<'c> {
    fn same(&self, t: &Term, want: &Ty, what: impl std::ops::FnOnce() -> String) -> R<()> {
        match t.ty == *want {
            true => Ok(()),
            false => Err(format!("{} is {}, where {} is {want}", at(t), t.ty, what())),
        }
    }

    /// The variable `v` met here: of the function value around, or one it lists as of outside, which
    /// its start met where it is.
    fn own(&mut self, v: VarId) -> R<()> {
        let here = match self.inside.last() {
            Some((_, f)) if f.uses.binary_search(&v).is_ok() => return Ok(()),
            f => f.map_or(0, |(n, _)| *n),
        };
        let name = &self.c.vars[v as usize].name;
        match self.owner[v as usize].replace(here) {
            Some(o) if o != here => Err(format!("the variable {name} ({v}) is used outside the function value it is of, which does not list it")),
            _ => Ok(()),
        }
    }

    fn binds(&mut self, v: VarId) -> R<()> {
        let mut listing = self.inside.iter().rev().take_while(|(_, f)| f.uses.binary_search(&v).is_ok());
        if listing.any(|(_, f)| f.holds == Holds::Copies) {
            return Err(format!("the variable {} is bound in a function value that copies it", self.c.vars[v as usize].name));
        }
        self.own(v)
    }

    fn var(&self, v: VarId) -> &'c Ty {
        &self.c.vars[v as usize].ty
    }

    fn term(&mut self, t: &'c Term) -> R<()> {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        let ty = self.ty(t)?;
        match ty == t.ty {
            true => Ok(()),
            false => Err(format!("{} is {}, not {} as written", at(t), ty, t.ty)),
        }
    }

    fn ty(&mut self, t: &'c Term) -> R<Ty> {
        Ok(match &t.kind {
            Kind::Var(v) => {
                self.own(*v)?;
                self.var(*v).clone()
            }
            Kind::Global(i) => crate::interp::vars::type_of(*i).unwrap_or(Ty::Nothing),
            Kind::Lit(l) => l.ty().clone(),
            Kind::Call(c) => self.call(t, c)?,
            Kind::Apply(f, args) => {
                self.term(f)?;
                let (ps, r) = f.ty.params_of();
                if args.is_empty() || args.len() > ps.len() {
                    return Err(format!("{} is {}, called with {} arguments", at(f), f.ty, args.len()));
                }
                for (a, p) in args.iter().zip(&ps) {
                    self.term(a)?;
                    self.same(a, p, || format!("a parameter of {}: {}", at(f), f.ty))?;
                }
                let left: Vec<Ty> = ps[args.len()..].iter().map(|p| (*p).clone()).collect();
                Ty::function(&left, r.clone())
            }
            Kind::Fn(f) => {
                for v in &f.uses {
                    self.own(*v)?;
                }
                self.fns += 1;
                self.inside.push((self.fns, f));
                let r = f.params.iter().try_for_each(|p| self.binds(*p)).and_then(|()| self.term(&f.body));
                self.inside.pop();
                r?;
                let ps: Vec<Ty> = f.params.iter().map(|p| self.var(*p).clone()).collect();
                Ty::function(&ps, f.body.ty.clone())
            }
            Kind::Tuple(ts) => {
                ts.iter().try_for_each(|t| self.term(t))?;
                Ty::Tuple(ts.iter().map(|t| t.ty.clone()).collect())
            }
            Kind::Case(c) => self.case(t, c)?,
            Kind::Block(ss, r) => {
                ss.iter().try_for_each(|s| self.stmt(s))?;
                match r {
                    Some(r) => {
                        self.term(r)?;
                        r.ty.clone()
                    }
                    None => Ty::Nothing,
                }
            }
            Kind::Flat(g) => {
                self.term(g)?;
                match flat(&g.ty, &t.ty) {
                    true => t.ty.clone(),
                    false => return Err(format!("{} is {}, which is not {}", at(g), g.ty, t.ty)),
                }
            }
            Kind::Scope(t) => {
                self.term(t)?;
                t.ty.clone()
            }
        })
    }

    fn stmt(&mut self, s: &'c Stmt) -> R<()> {
        let holds = |cx: &Self, t: &Term, v: VarId| cx.same(t, cx.var(v), || format!("the variable {} it is bound to", cx.c.vars[v as usize].name));
        match s {
            Stmt::Let(v, t) => {
                self.term(t)?;
                self.binds(*v)?;
                holds(self, t, *v)
            }
            Stmt::Global(i, t) => {
                self.term(t)?;
                self.same(t, &crate::interp::vars::type_of(*i).unwrap_or(Ty::Nothing), || "the global variable it is bound to".into())
            }
            Stmt::Unpack(vs, t) => {
                self.term(t)?;
                let ts = t.ty.positions().filter(|ts| ts.len() == vs.len()).ok_or_else(|| format!("{} is {}, no tuple of {}", at(t), t.ty, vs.len()))?;
                for (v, p) in vs.iter().zip(ts) {
                    let Some(v) = v else { continue };
                    self.binds(*v)?;
                    if self.var(*v) != p {
                        return Err(format!("{} holds {}, its position of {} is {p}", self.c.vars[*v as usize].name, self.var(*v), at(t)));
                    }
                }
                Ok(())
            }
            Stmt::Do(t) => self.term(t),
        }
    }

    fn case(&mut self, t: &'c Term, c: &'c Case) -> R<Ty> {
        self.term(&c.of)?;
        let whole = &c.of.ty;
        let sum = whole.sum().ok_or_else(|| format!("{} is {whole}, no sum", at(&c.of)))?;
        let mut seen: Vec<Sym> = Vec::new();
        for a in &c.arms {
            let carried = match a.tag {
                None => Some(whole.clone()),
                Some(n) if seen.contains(&n) => return Err(format!("{} takes the tag {n} twice", at(t))),
                Some(n) => {
                    seen.push(n);
                    sum.tag(n).ok_or_else(|| format!("{whole} has no tag {n}"))?.map(|t| crate::ir::unfold(t, whole))
                }
            };
            if let Some(v) = a.bind {
                self.binds(v)?;
                if Some(self.var(v)) != carried.as_ref() {
                    return Err(format!("{}: the arm of {:?} binds {}, not {carried:?}", at(t), a.tag, self.var(v)));
                }
            }
            self.term(&a.body)?;
            if t.ty != Ty::Nothing {
                self.same(&a.body, &t.ty, || format!("what {} gives", at(t)))?;
            }
        }
        if c.arms.iter().all(|a| a.tag.is_some()) && seen.len() != sum.tags.len() {
            return Err(format!("{} leaves out a tag of {whole}", at(t)));
        }
        Ok(t.ty.clone())
    }

    fn call(&mut self, t: &'c Term, c: &'c Call) -> R<Ty> {
        let sig = c.callee.sig();
        let who = || format!("{} in {}", c.callee.name(), at(t));
        c.args.iter().try_for_each(|a| self.term(a))?;
        if c.types.len() != sig.vars() as usize {
            return Err(format!("{}: {} types for {} variables", who(), c.types.len(), sig.vars()));
        }
        let each = sig.each();
        let many = sig.params.last().is_some_and(|p| p.rep == Rep::Many);
        let n = sig.params.len() + usize::from(sig.last.is_some());
        if !(c.args.len() == n || many && c.args.len() + 1 >= n) {
            return Err(format!("{} is called with {} arguments of {n}", who(), c.args.len()));
        }
        let mut dicts: Vec<(Arc<Trait>, Ty)> = Vec::new();
        for (k, tr) in c.callee.wheres() {
            match Some(k) == each {
                true => {}
                false => dicts.push((tr, c.types[k as usize].clone())),
            }
        }
        for (i, a) in c.args.iter().enumerate() {
            let last = sig.last.as_ref().filter(|_| i + 1 == c.args.len());
            let p = last.or(sig.param(i)).ok_or_else(|| format!("{} takes no argument {i}", who()))?;
            if each.is_some() && last.is_none() && i + 1 >= sig.params.len() {
                dicts.extend(c.callee.wheres().into_iter().filter(|(k, _)| Some(*k) == each).map(|(_, tr)| (tr, a.ty.clone())));
                continue;
            }
            self.same(a, &put(&p.ty, &c.types), || format!("the parameter {} of {}", p.name, who()))?;
        }
        if dicts.len() != c.dicts.len() {
            return Err(format!("{}: {} dictionaries for {} constraints", who(), c.dicts.len(), dicts.len()));
        }
        for ((tr, ty), d) in dicts.iter().zip(c.dicts.iter()) {
            self.source(d, tr, ty).map_err(|e| format!("{}: {e}", who()))?;
        }
        match &c.callee {
            Callee::Join(r, j) => self.joins(r, c).or_else(|e| if j.early { Ok(()) } else { Err(e) }).map_err(|e| format!("{}: {e}", at(t)))?,
            Callee::Convert(r) => {
                let [x] = &c.args[..] else { return Err(format!("{} takes one value", who())) };
                if matches!(&x.kind, Kind::Call(c) if matches!(c.callee, Callee::Convert(_))) {
                    return Err(format!("{} converts twice", at(t)));
                }
                self.converts(r, &x.ty, &t.ty).map_err(|e| format!("{}: {e}", at(t)))?;
            }
            _ => {}
        }
        Ok(put(&sig.result, &c.types))
    }

    /// The `@convert` chosen from `from` to `to` is `r`.
    fn converts(&self, r: &RoleCall, from: &Ty, to: &Ty) -> R<()> {
        if untold(from) || untold(to) {
            return Ok(());
        }
        match select::convert(&self.roles, from, to) {
            Pick::One(d) if d.full() == r.def.full() => Ok(()),
            p => Err(format!("@convert {} is chosen for {from} to {to}, not {}", picked(p, |d| d.full().to_string()), r.def.full())),
        }
    }

    /// The `@junction` chosen for the value and the step of `c` is `r`.
    fn joins(&self, r: &RoleCall, c: &Call) -> R<()> {
        let [step, x] = &c.args[..] else { return Err("a junction takes its step and a value".into()) };
        let step = if let Kind::Flat(f) = &step.kind { f } else { step };
        let Kind::Fn(f) = &step.kind else { return Err("the step of a junction is no function value written out".into()) };
        let [v] = &f.params[..] else { return Err("the step of a junction takes one value".into()) };
        // The type the step takes is past the `@convert` it starts with.
        let convert = match &f.body.kind {
            Kind::Block(ss, _) => match ss.first() {
                Some(Stmt::Let(_, t)) => match &t.kind {
                    Kind::Call(k) if matches!(&k.args[..], [a] if matches!(a.kind, Kind::Var(w) if w == *v)) => match &k.callee {
                        Callee::Convert(r) => Some((r, &t.ty)),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        let takes = convert.map_or(self.var(*v), |(_, t)| t);
        let gives = &f.body.ty;
        if untold(&x.ty) || untold(takes) || untold(gives) || *gives == Ty::Nothing {
            return Ok(());
        }
        let is = |j: &select::Chosen| j.junction.full() == r.def.full() && j.convert.as_ref().map(|d| d.full()) == convert.map(|(r, _)| r.def.full());
        match select::junction(&self.roles, &x.ty, takes, gives, true) {
            Pick::One(j) if is(&j) => Ok(()),
            p => {
                let name = |j: select::Chosen| format!("{}{}", j.junction.full(), j.convert.map_or(String::new(), |d| format!(" and @convert {}", d.full())));
                Err(format!("@junction {} is chosen for {} to {takes}->{gives}, not {}{}", picked(p, name), x.ty, r.def.full(), convert.map_or(String::new(), |(r, _)| format!(" and @convert {}", r.def.full()))))
            }
        }
    }

    /// `d` is a dictionary of `tr` for `ty`.
    fn source(&self, d: &DictSrc, tr: &Arc<Trait>, ty: &Ty) -> R<()> {
        if stack_low() {
            return on_new_stack(|| self.source(d, tr, ty));
        }
        match d {
            DictSrc::Built(d) => dict(d, tr, ty),
            DictSrc::Slot(k) => match self.c.wheres.get(*k as usize) {
                Some((v, t)) if *ty == Ty::Var(*v) && t.full_name() == tr.full_name() => Ok(()),
                w => Err(format!("the constraint {k} is {}, where {} of {ty} is needed", w.map_or("none".into(), |(v, t)| format!("{} of {}", t.full_name(), Ty::Var(*v))), tr.full_name())),
            },
            DictSrc::Impl(t, imp, subs) => {
                let needs = needs(t, imp.imp().as_deref(), tr, ty)?;
                each(&needs, subs, |d, t, ty| self.source(d, t, ty))
            }
        }
    }
}

fn dict(d: &Dict, tr: &Arc<Trait>, ty: &Ty) -> R<()> {
    if stack_low() {
        return on_new_stack(|| dict(d, tr, ty));
    }
    let (t, imp, subs) = d.parts();
    each(&needs(t, imp.as_deref(), tr, ty)?, subs, dict)
}

fn each<D>(needs: &[(Arc<Trait>, Ty)], subs: &[D], f: impl std::ops::Fn(&D, &Arc<Trait>, &Ty) -> R<()>) -> R<()> {
    match needs.len() == subs.len() {
        true => needs.iter().zip(subs).try_for_each(|((t, ty), d)| f(d, t, ty)),
        false => Err(format!("{} dictionaries for the {} constraints of an implementation", subs.len(), needs.len())),
    }
}

/// What the dictionary of `t` by the implementation `imp` (none for a tuple's) needs to be one of
/// `tr` for `ty`.
fn needs(t: &Arc<Trait>, imp: Option<&ImplDef>, tr: &Arc<Trait>, ty: &Ty) -> R<Vec<(Arc<Trait>, Ty)>> {
    if t.full_name() != tr.full_name() {
        return Err(format!("a dictionary of {}, where one of {} is needed", t.full_name(), tr.full_name()));
    }
    let Some(i) = imp else {
        let ts = ty.positions().ok_or_else(|| format!("a tuple's dictionary for {ty}"))?;
        return Ok(ts.iter().map(|p| (tr.clone(), p.clone())).collect());
    };
    let mut got = vec![None; i.letters.len()];
    match crate::types::traits::matches(&i.head, ty, &mut got) {
        true => Ok(i.context().into_iter().map(|(k, t)| (t, got[k as usize].clone().unwrap_or(UNTOLD))).collect()),
        false => Err(format!("the implementation of {} for {} is not of {ty}", tr.full_name(), i.head)),
    }
}

fn untold(t: &Ty) -> bool {
    t.holds_var(1 << 20)
}

fn picked<T>(p: Pick<T>, name: impl std::ops::Fn(T) -> String) -> String {
    match p {
        Pick::One(t) => name(t),
        Pick::Zero => "none".into(),
        Pick::Many(ns) | Pick::Converts(ns, ..) => format!("one of {}", ns.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ")),
    }
}
