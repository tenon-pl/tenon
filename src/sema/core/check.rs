//! The check of the core: each term's type follows from its parts, types are equal or wrong, and
//! nothing is chosen but the `@junction` and `@convert` of each site once more, on the final types.

use super::*;
use crate::interp::eval::{on_new_stack, stack_low};
use super::pick::{self, Pick};
use crate::sema::roles;
use crate::types::Rep;
use crate::types::patterns::tests;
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
    let cx = &mut Check { c, roles: roles::applying(defs, c.module), owner: vec![None; c.vars.len()], inside: Vec::new(), fns: 0 };
    let mut done = crate::types::Mapped::default();
    for v in &c.vars {
        if v.ty.has_vars() && v.ty.map_shared(&mut done, &mut |k| if k < c.tys { Ty::Var(k) } else { UNREACHED }) != v.ty {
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
                    cx.roles = roles::applying(defs, *m);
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

impl<'c> Check<'c> {
    /// `t` as written, else the term itself, on one short line.
    fn at(&self, t: &Term) -> String {
        let mut s = t.from.map_or_else(|| t.to_string(), |n| crate::sema::ast::show(&self.c.nodes[n as usize]));
        if let Some((i, _)) = s.char_indices().nth(160) {
            s.truncate(i);
        }
        s
    }

    fn same(&self, t: &Term, want: &Ty, what: impl std::ops::FnOnce() -> String) -> R<()> {
        match t.ty == *want {
            true => Ok(()),
            false => Err(format!("{} is {}, where {} is {want}", self.at(t), t.ty, what())),
        }
    }

    /// The variable `v` met here: of the function value around, or one it lists as of outside, which
    /// its start met where it is.
    fn own(&mut self, v: VarId) -> R<()> {
        let here = match self.inside.last() {
            Some((_, f)) if self.c.outer[v as usize] < f.uses.depth => return Ok(()),
            f => f.map_or(0, |(n, _)| *n),
        };
        let name = &self.c.vars[v as usize].name;
        match self.owner[v as usize].replace(here) {
            Some(o) if o != here => Err(format!("the variable {name} ({v}) is used outside the function value it is of, which does not list it")),
            _ => Ok(()),
        }
    }

    fn binds(&mut self, v: VarId) -> R<()> {
        let outside = self.inside.get(self.c.outer[v as usize] as usize..).unwrap_or_default();
        if outside.iter().any(|(_, f)| f.holds == Holds::Copies) {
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
            false => Err(format!("{} is {}, not {} as written", self.at(t), ty, t.ty)),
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
                if args.is_empty() || args.len() != ps.len() {
                    return Err(format!("{} is {}, called with {} arguments", self.at(f), f.ty, args.len()));
                }
                for (a, p) in args.iter().zip(ps) {
                    self.term(a)?;
                    self.same(a, p, || format!("a parameter of {}: {}", self.at(f), f.ty))?;
                }
                r.clone()
            }
            Kind::Fn(f) => {
                for v in &f.uses.list {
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
            Kind::Scope(t) => {
                self.term(t)?;
                t.ty.clone()
            }
            Kind::Later(_) => return Err(format!("{} is not decided", self.at(t))),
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
                let ts = t.ty.positions().filter(|ts| ts.len() == vs.len()).ok_or_else(|| format!("{} is {}, no tuple of {}", self.at(t), t.ty, vs.len()))?;
                for (v, p) in vs.iter().zip(ts) {
                    let Some(v) = v else { continue };
                    self.binds(*v)?;
                    if self.var(*v) != p {
                        return Err(format!("{} holds {}, its position of {} is {p}", self.c.vars[*v as usize].name, self.var(*v), self.at(t)));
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
        for a in &c.arms {
            takes(whole, &a.shape).map_err(|e| format!("{}: {e}", self.at(t)))?;
            let carried = match a.shape.tag() {
                None => Some(whole.clone()),
                Some(n) => whole.carried(n),
            };
            if let Some(v) = a.bind {
                self.binds(v)?;
                if Some(self.var(v)) != carried.as_ref() {
                    return Err(format!("{}: the arm of {} binds {}, not {carried:?}", self.at(t), a.shape, self.var(v)));
                }
            }
            self.term(&a.body)?;
            if t.ty != Ty::Nothing {
                self.same(&a.body, &t.ty, || format!("what {} gives", self.at(t)))?;
            }
        }
        if c.known {
            return match &c.arms[..] {
                [a] if a.shape.tag().is_some() && a.shape.flat() => Ok(t.ty.clone()),
                _ => Err(format!("{} reads what no one tag carries", self.at(t))),
            };
        }
        let tests = tests(whole, &c.arms.iter().map(|a| &a.shape).collect::<Vec<_>>());
        if let Some(p) = tests.missing.first() {
            return Err(format!("{} leaves out {p} of {whole}", self.at(t)));
        }
        if let Some((a, _)) = c.arms.iter().zip(&tests.runs).find(|(a, runs)| !**runs && !matches!(a.shape, Shape::Any)) {
            return Err(format!("{} never runs the arm of {}", self.at(t), a.shape));
        }
        Ok(t.ty.clone())
    }

    fn call(&mut self, t: &'c Term, c: &'c Call) -> R<Ty> {
        let sig = c.callee.sig();
                c.args.iter().try_for_each(|a| self.term(a))?;
        let who = || format!("{} in {}", c.callee.name(), self.at(t));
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
            self.source(d, tr, ty, &mut Met::default()).map_err(|e| format!("{}: {e}", who()))?;
        }
        match &c.callee {
            Callee::Join(r, _) => self.joins(r, c).map_err(|e| format!("{}: {e}", self.at(t)))?,
            Callee::Convert(r) => {
                let [x] = &c.args[..] else { return Err(format!("{} takes one value", who())) };
                if matches!(&x.kind, Kind::Call(c) if matches!(c.callee, Callee::Convert(_))) {
                    return Err(format!("{} converts twice", self.at(t)));
                }
                self.converts(r, &x.ty, &t.ty).map_err(|e| format!("{}: {e}", self.at(t)))?;
            }
            _ => {}
        }
        Ok(put(&sig.result, &c.types))
    }

    /// The `@convert` chosen from `from` to `to` is `r`.
    fn converts(&self, r: &RoleCall, from: &Ty, to: &Ty) -> R<()> {
        if unreached(from) || unreached(to) {
            return Ok(());
        }
        match pick::convert(&self.roles, from, to) {
            Pick::One(d) if d.full() == r.def.full() => Ok(()),
            p => Err(format!("@convert {} is chosen for {from} to {to}, not {}", picked(p, |d| d.full().to_string()), r.def.full())),
        }
    }

    /// The `@junction` chosen for the value and the step of `c` is `r`.
    fn joins(&self, r: &RoleCall, c: &Call) -> R<()> {
        let [step, x] = &c.args[..] else { return Err("a junction takes its step and a value".into()) };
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
        if unreached(&x.ty) || unreached(takes) || unreached(gives) || *gives == Ty::Nothing {
            return Ok(());
        }
        let is = |j: &pick::Chosen| j.junction.full() == r.def.full() && j.convert.as_ref().map(|d| d.full()) == convert.map(|(r, _)| r.def.full());
        match pick::junction(&self.roles, &x.ty, takes, gives) {
            Pick::One(j) if is(&j) => Ok(()),
            p => {
                let name = |j: pick::Chosen| format!("{}{}", j.junction.full(), j.convert.map_or(String::new(), |d| format!(" and @convert {}", d.full())));
                Err(format!("@junction {} is chosen for {} to {takes}->{gives}, not {}{}", picked(p, name), x.ty, r.def.full(), convert.map_or(String::new(), |(r, _)| format!(" and @convert {}", r.def.full()))))
            }
        }
    }

    /// `d` is a dictionary of `tr` for `ty`.
    fn source(&self, d: &DictSrc, tr: &Arc<Trait>, ty: &Ty, met: &mut Met) -> R<()> {
        if stack_low() {
            return on_new_stack(|| self.source(d, tr, ty, met));
        }
        match d {
            DictSrc::Built(d) => dict(d, tr, ty, met),
            DictSrc::Slot(k) => match self.c.wheres.get(*k as usize) {
                Some((v, t)) if *ty == Ty::Var(*v) && t.full_name() == tr.full_name() => Ok(()),
                w => Err(format!("the constraint {k} is {}, where {} of {ty} is needed", w.map_or("none".into(), |(v, t)| format!("{} of {}", t.full_name(), Ty::Var(*v))), tr.full_name())),
            },
            DictSrc::Impl(m) => {
                if !met.insert((Arc::as_ptr(m) as usize, ty.clone())) {
                    return Ok(());
                }
                let needs = needs(&m.tr, m.imp.imp().as_deref(), tr, ty)?;
                each(&needs, &m.subs, |d, t, ty| self.source(d, t, ty, met))
            }
        }
    }
}

/// Whether the shape `s` is one a value of type `t` may have.
fn takes(t: &Ty, s: &Shape) -> R<()> {
    crate::interp::eval::deep(|| match s {
        Shape::Any | Shape::Name => Ok(()),
        Shape::Tuple(ps) => match t.positions() {
            Some(ts) if ts.len() == ps.len() => ts.iter().zip(ps.iter()).try_for_each(|(t, p)| takes(t, p)),
            _ => Err(format!("{t} has no shape {s}")),
        },
        Shape::Tag(n, c) => match (t.sum().and_then(|s| s.tag(*n)), &**c) {
            (None, _) => Err(format!("{t} has no tag {n}")),
            (Some(None), Shape::Any) => Ok(()),
            (Some(None), _) => Err(format!("{n} carries no value")),
            (Some(Some(_)), c) => takes(&t.carried(*n).expect("a value"), c),
        },
    })
}

/// The dictionaries checked, by their places, each for the type it is taken for.
type Met = rustc_hash::FxHashSet<(usize, Ty)>;

fn dict(d: &Dict, tr: &Arc<Trait>, ty: &Ty, met: &mut Met) -> R<()> {
    if stack_low() {
        return on_new_stack(|| dict(d, tr, ty, met));
    }
    let (t, imp, subs) = d.parts();
    let needs = needs(t, imp.as_deref(), tr, ty)?;
    if !met.insert((std::ptr::from_ref(t) as usize, ty.clone())) {
        return Ok(());
    }
    each(&needs, subs, |d, t, ty| dict(d, t, ty, met))
}

fn each<D>(needs: &[(Arc<Trait>, Ty)], subs: &[D], mut f: impl FnMut(&D, &Arc<Trait>, &Ty) -> R<()>) -> R<()> {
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
        true => Ok(i.context().into_iter().map(|(k, t)| (t, got[k as usize].clone().unwrap_or(UNREACHED))).collect()),
        false => Err(format!("the implementation of {} for {} is not of {ty}", tr.full_name(), i.head)),
    }
}

fn unreached(t: &Ty) -> bool {
    t.holds_var(1 << 20)
}

fn picked<T>(p: Pick<T>, name: impl std::ops::Fn(T) -> String) -> String {
    match p {
        Pick::One(t) => name(t),
        Pick::Zero => "none".into(),
        Pick::Many(ns) => format!("one of {}", ns.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ")),
    }
}
