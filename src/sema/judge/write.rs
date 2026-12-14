//! The core of what was judged. The judgement writes it as it reads the text, each type one of the
//! solver and what hangs on a constraint left open (`Open`); `Fill` writes the types found and what
//! each constraint was decided as.

use super::end::Scope as Roles;
use super::*;
use crate::sema::ast::{Held, Lit};
use crate::sema::core::draft::{self, Draft, close, take};
use crate::sema::core::packed::Packed;
use crate::sema::core::{Arm, Call as CoreCall, Callee, Case, Fn, Holds as Kept, Joins, Kind, Stmt, Term, UNREACHED, VarId, put};
use crate::sema::solve::{Outcome, Use, Written};
use crate::types::traits::{DictSrc, Ob};

/// What a term is once the constraint of it is decided.
pub(super) enum Open {
    Is(Term),
    /// A value at a place.
    Goes(Goes),
    /// The variable, handed to a step, as the reader at this place of the `join` takes it.
    Fed { join: Id, reader: usize, of: VarId, have: T, takes: T },
    /// The variable handed to a step by a junction, and whether the step gives what it was given.
    Join { id: Id, of: VarId, step: Term, passes: bool },
}

pub(super) struct Goes {
    pub(super) id: Id,
    pub(super) term: Term,
    pub(super) to: T,
    pub(super) how: How,
}

/// The function value made of what is written at a place that takes one.
pub(super) struct How {
    pub(super) holds: Kept,
    /// What gives the function is evaluated where that is called.
    pub(super) tail: bool,
    /// So does one that is a function written out, not as it says itself.
    pub(super) all: bool,
    pub(super) node: Option<u64>,
    pub(super) from: Option<u32>,
}

pub(super) fn ty(t: T) -> Ty {
    Ty::Var(t.number())
}

/// The type of a term not filled yet.
pub(super) fn type_of(t: &Term) -> T {
    match t.ty {
        Ty::Var(n) => T::numbered(n),
        _ => unreachable!("a type of the solver"),
    }
}

pub(super) fn read(v: VarId, t: T) -> Term {
    Term::new(Kind::Var(v), ty(t))
}

/// The function value of `params` that runs `body`.
pub(super) fn function(holds: Kept, params: Vec<VarId>, body: Term, of: Ty) -> Term {
    Term::new(Kind::Fn(Box::new(Fn { holds, uses: Vec::new(), params, body, node: None, of: None })), of)
}

pub(super) fn scope(t: Term) -> Term {
    let ty = t.ty.clone();
    Term::new(Kind::Scope(Box::new(t)), ty)
}

impl How {
    /// The function value `f` written as this says.
    pub(super) fn on(&self, mut f: Term) -> Term {
        if let Kind::Fn(g) = &mut f.kind {
            g.node = self.node;
        }
        f.from = self.from;
        f
    }
}

pub(super) struct Fill<'s, 'j, 'a> {
    j: &'j mut Judge<'a>,
    s: &'s Solver,
    roles: &'s Roles,
    w: Written<'s>,
    /// The types of the terms filled, `Ty::Var(k)` in those the type `k` here.
    types: Vec<Ty>,
    /// The type variables of the signature.
    tys: u32,
    /// The types without the others (`known`).
    mapped: crate::types::Mapped,
    body: usize,
    /// What it needs, first that of the calls in the text, whose places in `Judge::needs` are `asked`.
    needs: Vec<Ob>,
    asked: Vec<usize>,
    /// By function of the group, what the variables of its signature are here.
    own: FastMap<usize, Vec<Ty>>,
    /// The literals named, by the variable.
    lits: FastMap<VarId, (Lit, Ty)>,
}

impl<'s, 'j, 'a> Fill<'s, 'j, 'a> {
    /// For the function `body` of the group, or the top level, whose calls need `needs`.
    pub(super) fn new(j: &'j mut Judge<'a>, s: &'s Solver, roles: &'s Roles, body: usize, needs: Vec<Ob>) -> Fill<'s, 'j, 'a> {
        let asked = std::mem::take(&mut j.codes[body].asked);
        let order = if j.own.is_empty() { Vec::new() } else { j.order(s, body) };
        let mut w = s.written(0);
        order.iter().for_each(|t| _ = w.ty(*t));
        if j.written.0.is_empty() {
            j.written.0 = vec![0; s.types.len()];
        }
        Fill { j, s, roles, w, types: Vec::new(), tys: order.len() as u32, mapped: Default::default(), body, needs, asked, own: FastMap::default(), lits: FastMap::default() }
    }

    pub(super) fn draft(mut self, mut body: Term, params: Vec<VarId>) -> Draft {
        let (first, text) = self.j.texts[self.body];
        self.term(&mut body);
        let (types, vars, needs) = self.done();
        Draft { text: text.clone(), first, types, vars, params, body: Packed::of(&body), needs, drops: Vec::new() }
    }

    /// The types, the variables and what is needed, once every term is filled.
    pub(super) fn done(mut self) -> (Box<[Ty]>, draft::Vars, Box<[Ob]>) {
        let vars = std::mem::take(&mut self.j.codes[self.body].vars);
        let vars = vars.iter().map(|v| (v.name, self.place(v.ty))).collect();
        self.j.written.1 += self.types.len() as u32;
        (self.types.into(), vars, self.needs.into())
    }

    fn add(&mut self, t: Ty) -> Ty {
        self.types.push(t);
        Ty::Var(self.types.len() as u32 - 1)
    }

    fn place(&mut self, t: T) -> u32 {
        let r = self.s.types.root(t).number() as usize;
        let before = self.j.written.1;
        if self.j.written.0[r] <= before {
            let t = self.known(t);
            self.types.push(t);
            self.j.written.0[r] = before + self.types.len() as u32;
        }
        self.j.written.0[r] - before - 1
    }

    fn at(&mut self, t: T) -> Ty {
        Ty::Var(self.place(t))
    }

    /// The type `t` of a term filled.
    fn real(&self, t: &Ty) -> Ty {
        t.variable().map_or(Ty::Nothing, |k| self.types[k as usize].clone())
    }

    fn known(&mut self, t: T) -> Ty {
        if let Some(t) = self.s.types.only(t) {
            return t;
        }
        let t = self.w.ty(t);
        let tys = self.tys;
        match t.has_vars() {
            true => t.map_shared(&mut self.mapped, &mut |k| if k < tys { Ty::Var(k) } else { UNREACHED }),
            false => t,
        }
    }

    fn ty(&mut self, t: &mut Ty) {
        if let Ty::Var(n) = *t {
            *t = self.at(T::numbered(n));
        }
    }

    fn var(&mut self, t: T) -> VarId {
        self.j.made(self.body, t)
    }

    fn need(&self, k: usize) -> u32 {
        self.asked.binary_search(&k).expect("a need of the body") as u32
    }

    pub(super) fn stmt(&mut self, s: &mut Stmt) {
        match s {
            Stmt::Let(v, t) => {
                self.term(t);
                if let Some(cells) = self.j.functions.get_mut(&(self.body, *v))
                    && !cells.is_empty()
                {
                    let mut f = &*t;
                    while let Kind::Scope(t) | Kind::Block(_, Some(t)) = &f.kind {
                        f = t;
                    }
                    let cell = cells.remove(0);
                    cell.set_held(Held { ty: self.real(&t.ty), once: !matches!(f.kind, Kind::Fn(_)) });
                }
            }
            Stmt::Global(_, t) | Stmt::Unpack(_, t) | Stmt::Do(t) => self.term(t),
        }
    }

    /// Writes the types and the choices in `t`.
    pub(super) fn term(&mut self, t: &mut Term) {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        match &mut t.kind {
            Kind::Later(n) => {
                let open = std::mem::replace(&mut self.j.open[*n as usize], Open::Is(Term::new(Kind::Global(0), Ty::Nothing)));
                *t = self.opened(open);
                return;
            }
            Kind::Var(v) => {
                *v = self.j.codes[self.body].vars[*v as usize].same;
                if let Some((l, ty)) = self.lits.get(v) {
                    *t = Term::new(Kind::Lit(Box::new(l.clone())), ty.clone());
                    return;
                }
            }
            Kind::Global(_) | Kind::Lit(_) => {}
            Kind::Call(c) => {
                c.args.iter_mut().for_each(|t| self.term(t));
                self.call(c);
            }
            Kind::Apply(f, args) => {
                self.term(f);
                args.iter_mut().for_each(|t| self.term(t));
            }
            Kind::Fn(f) => {
                self.term(&mut f.body);
                if !self.j.apart.is_empty() && self.j.apart.contains(&(self.body, f.params[0])) {
                    self.own_names(&mut f.body, &mut FastMap::default());
                }
            }
            Kind::Tuple(ts) => ts.iter_mut().for_each(|t| self.term(t)),
            Kind::Case(c) => {
                self.term(&mut c.of);
                c.arms.iter_mut().for_each(|a| self.term(&mut a.body));
            }
            Kind::Block(ss, r) => {
                ss.retain_mut(|s| self.kept(s));
                r.iter_mut().for_each(|t| self.term(t));
                if let (true, Some(r)) = (ss.is_empty(), r) {
                    *t = take(r);
                    return;
                }
            }
            Kind::Scope(t) => self.term(t),
        }
        self.ty(&mut t.ty);
    }

    /// Fills `s`; whether it does more than name a literal or another name for good, which then stands
    /// where the name is read.
    fn kept(&mut self, s: &mut Stmt) -> bool {
        self.stmt(s);
        let vars = &self.j.codes[self.body].vars;
        let made = |v: VarId| vars[v as usize].name.base.is_empty();
        match s {
            Stmt::Let(v, Term { kind: Kind::Lit(l), ty, .. }) if made(*v) => {
                self.lits.insert(*v, ((**l).clone(), ty.clone()));
                false
            }
            Stmt::Let(v, Term { kind: Kind::Var(w), .. }) if made(*v) && made(*w) => {
                self.j.codes[self.body].vars[*v as usize].same = *w;
                false
            }
            _ => true,
        }
    }

    /// The variables `t`, filled, binds made its own, which then runs in a function value of its own:
    /// `new` is what stands for each bound so far.
    fn own_names(&mut self, t: &mut Term, new: &mut FastMap<VarId, VarId>) {
        if stack_low() {
            return on_new_stack(|| self.own_names(t, new));
        }
        let bind = |f: &mut Self, v: &mut VarId, new: &mut FastMap<VarId, VarId>| {
            *v = *new.entry(*v).or_insert_with(|| {
                let of = f.j.codes[f.body].vars[*v as usize].clone();
                f.j.variable(f.body, of.name, of.ty)
            });
        };
        match &mut t.kind {
            Kind::Var(v) => *v = new.get(v).copied().unwrap_or(*v),
            Kind::Block(ss, r) => {
                for s in ss {
                    match s {
                        Stmt::Let(v, t) => {
                            self.own_names(t, new);
                            bind(self, v, new);
                        }
                        Stmt::Unpack(vs, t) => {
                            self.own_names(t, new);
                            vs.iter_mut().flatten().for_each(|v| bind(self, v, new));
                        }
                        Stmt::Global(_, t) | Stmt::Do(t) => self.own_names(t, new),
                    }
                }
                r.iter_mut().for_each(|t| self.own_names(t, new));
            }
            k => {
                if let Kind::Fn(f) = k {
                    f.of.iter_mut().for_each(|v| *v = new.get(v).copied().unwrap_or(*v));
                }
                crate::sema::core::uses::parts(k, &mut |t| self.own_names(t, new));
            }
        }
    }

    fn call(&mut self, c: &mut CoreCall) {
        if let Some(DictSrc::Slot(k)) = c.dicts.first()
            && let Need::Own(j) = self.j.needs[*k as usize].1
        {
            if !self.own.contains_key(&j) {
                let ts = self.j.order(self.s, j).into_iter().map(|t| self.at(t)).collect();
                self.own.insert(j, ts);
            }
            c.types.clone_from(&self.own[&j]);
        } else {
            for t in &mut c.types {
                match t {
                    Ty::Nothing => *t = self.add(UNREACHED),
                    t => self.ty(t),
                }
            }
        }
        if !c.dicts.is_empty() {
            let slot = |d: &DictSrc| if let DictSrc::Slot(k) = d { *k as usize } else { unreachable!("a need") };
            c.dicts = c.dicts.iter().map(|d| DictSrc::Slot(self.need(slot(d)))).collect();
        }
    }

    fn opened(&mut self, open: Open) -> Term {
        match open {
            Open::Is(mut t) => {
                self.term(&mut t);
                t
            }
            Open::Goes(Goes { id, mut term, to, how }) => {
                let have = type_of(&term);
                self.term(&mut term);
                self.gone(id, term, have, to, &how)
            }
            Open::Fed { join, reader, of, have, takes } => {
                let of = self.j.codes[self.body].vars[of as usize].same;
                let t = Term::new(Kind::Var(of), self.at(have));
                let Outcome::Join(_, puts) = self.s.outcome(join) else { return t };
                match puts[reader] {
                    Some(id) => self.gone(id, t, have, takes, &How { holds: Kept::Copies, tail: false, all: false, node: None, from: None }),
                    None => t,
                }
            }
            Open::Join { id, of, mut step, passes } => {
                let mut x = Term::new(Kind::Var(of), ty(self.j.codes[self.body].vars[of as usize].ty));
                self.term(&mut x);
                self.term(&mut step);
                let Outcome::Join(u, _) = self.s.outcome(id) else { return x };
                let Kind::Fn(f) = &step.kind else { unreachable!("a step") };
                let (gives, at) = (f.body.ty.clone(), self.roles.junctions[u.def]);
                let takes = self.at(self.j.codes[self.body].vars[f.params[0] as usize].ty);
                step.ty = self.add(Ty::function(&[self.real(&takes)], self.real(&gives)));
                let mut types: Vec<Ty> = u.vars.iter().map(|t| self.at(*t)).collect();
                if passes && let Some(Ty::Var(k)) = self.roles.defs[at].role.as_ref().and_then(|r| r.sig.params[0].ty.one_param()).map(|(_, r)| r) {
                    types[*k as usize] = gives;
                }
                self.role(at, types, u, vec![step, x], true)
            }
        }
    }

    /// The call of the role definition `at`.
    fn role(&mut self, at: usize, types: Vec<Ty>, u: &Use, args: Vec<Term>, joins: bool) -> Term {
        let (r, applies) = self.roles.call(at);
        let sig = &r.def.role.as_ref().expect("a role definition").sig;
        let ty = match &sig.result {
            Ty::Var(k) => types[*k as usize].clone(),
            t => {
                let types: Vec<Ty> = types.iter().map(|t| self.real(t)).collect();
                self.add(put(t, &types))
            }
        };
        let mut dicts: Arc<[DictSrc]> = Arc::default();
        if !r.def.role.as_ref().expect("a role definition").wheres.get().is_empty() || r.def.role.as_ref().is_some_and(|r| r.needs) {
            let need = self.j.obligation(self.s, &mut self.w, self.tys, &Need::Role(r.def.clone(), u.vars.clone()));
            self.needs.push(need);
            dicts = Arc::from([DictSrc::Slot(self.needs.len() as u32 - 1)]);
        }
        let callee = match joins {
            true => Callee::Join(r, Joins { applies }),
            false => Callee::Convert(r),
        };
        Term::new(Kind::Call(Box::new(CoreCall { callee, types, dicts, args })), ty)
    }

    /// `t`, filled, of the type `have`, as the constraint `id` took it to the type `to`.
    fn gone(&mut self, id: Id, mut t: Term, have: T, to: T, how: &How) -> Term {
        if let (true, Kind::Fn(f), false) = (how.all, &mut t.kind, matches!(self.s.outcome(id), Outcome::Curried)) {
            f.holds = how.holds;
            let vars = &mut self.j.codes[self.body].vars;
            f.params.iter().for_each(|v| vars[*v as usize].name = crate::sym::Sym::EMPTY.into());
        }
        let wrapped = |s: &Self| match s.s.outcome(id) {
            Outcome::Tupled => Some(true),
            Outcome::Curried => Some(false),
            _ => None,
        };
        match self.s.outcome(id) {
            Outcome::Convert(u) => {
                let at = self.roles.converts[u.def];
                let types = u.vars.iter().map(|t| self.at(*t)).collect();
                self.role(at, types, u, vec![t], false)
            }
            Outcome::Constant(inner) => {
                let (a, r) = one_param(&self.s.types, to).expect("a function taken");
                let a = self.var(a);
                if how.holds == Kept::Copies {
                    self.own_names(&mut t, &mut FastMap::default());
                }
                let body = self.gone(*inner, t, have, r, &How { holds: Kept::Copies, tail: false, all: false, node: None, from: None });
                let whole = self.at(to);
                how.on(function(how.holds, vec![a], body, whole))
            }
            _ if how.tail && !matches!(t.kind, Kind::Fn(_) | Kind::Var(_)) && matches!(self.real(&t.ty), Ty::Fn(..)) => {
                let ps: Vec<T> = self.s.types.function(to).expect("a function").0.to_vec();
                let params: Vec<VarId> = ps.iter().map(|t| self.var(*t)).collect();
                let f = match wrapped(self) {
                    Some(whole) => self.taken(t, have, to, whole, how.holds),
                    None => t,
                };
                let reads = params.iter().zip(&ps).map(|(v, t)| Term::new(Kind::Var(*v), self.at(*t))).collect();
                let gives = self.real(&f.ty).params_of().1.clone();
                let (whole, gives) = (f.ty.clone(), self.add(gives));
                how.on(function(how.holds, params, Term::new(Kind::Apply(Box::new(f), reads), gives), whole))
            }
            _ => match (wrapped(self), &t.kind) {
                (Some(whole), _) => {
                    let (from, node) = (t.from.or(how.from), how.node);
                    let f = self.taken(t, have, to, whole, how.holds);
                    written_as(f, from, node)
                }
                (None, Kind::Fn(_)) => {
                    let from = t.from;
                    written_as(t, from, how.node)
                }
                (None, _) => t,
            },
        }
    }

    /// The function `f` of several parameters, of type `have`, as the one of one parameter `to`: of
    /// the tuple of them where `whole`, else of the first one.
    fn taken(&mut self, mut f: Term, have: T, to: T, whole: bool, holds: Kept) -> Term {
        let (ps, r) = self.s.types.function(have).map(|(ps, r)| (ps.to_vec(), r)).expect("a function");
        let from = f.from;
        let mut out = Vec::new();
        while let Kind::Block(ss, Some(t)) = &mut f.kind {
            out.append(ss);
            f = take(t);
        }
        let (holds, params, body, of) = match &mut f.kind {
            Kind::Fn(g) => (g.holds, std::mem::take(&mut g.params), take(&mut g.body), None),
            _ => {
                let ty = f.ty.clone();
                let v = match f.kind {
                    Kind::Var(v) => v,
                    _ => {
                        let v = self.var(have);
                        out.push(Stmt::Let(v, f));
                        v
                    }
                };
                let params: Vec<VarId> = ps.iter().map(|t| self.var(*t)).collect();
                let args = params.iter().zip(&ps).map(|(v, t)| Term::new(Kind::Var(*v), self.at(*t))).collect();
                let mut body = Term::new(Kind::Apply(Box::new(Term::new(Kind::Var(v), ty)), args), self.at(r));
                body.from = from;
                (holds, params, body, Some(v))
            }
        };
        let (first, body) = match whole {
            true => {
                let a = one_param(&self.s.types, to).expect("a function taken").0;
                let x = self.var(a);
                let unpack = Stmt::Unpack(params.iter().map(|v| Some(*v)).collect(), Term::new(Kind::Var(x), self.at(a)));
                (x, close(vec![unpack], Some(body)))
            }
            false => {
                let rest: Vec<Ty> = ps[1..].iter().map(|t| self.known(*t)).collect();
                let rest = self.add(Ty::function(&rest, self.real(&body.ty)));
                (params[0], function(Kept::Copies, params[1..].to_vec(), body, rest))
            }
        };
        let to = self.at(to);
        let mut f = function(holds, vec![first], body, to);
        if let Kind::Fn(g) = &mut f.kind {
            g.of = of;
        }
        close(out, Some(f))
    }
}

/// The function value `f`, or the one it gives last, written as `from`; `node` where it is one.
fn written_as(mut f: Term, from: Option<u32>, node: Option<u64>) -> Term {
    if let Kind::Fn(g) = &mut f.kind
        && g.of.is_none()
    {
        g.node = node;
    }
    let mut at = &mut f;
    while let Kind::Block(_, Some(_)) = &at.kind {
        let Kind::Block(_, Some(t)) = &mut at.kind else { unreachable!("a block") };
        at = t;
    }
    if let Kind::Fn(_) = &at.kind {
        at.from = from;
    }
    f
}

/// The arms of a `case`, and the variables that hold the arguments before the value taken apart.
pub(super) struct Arms {
    pub(super) held: Vec<VarId>,
    pub(super) arms: Vec<Arm>,
    /// What gives those arguments where several arms take the value apart.
    pub(super) values: Option<Values>,
}

/// The function value of `params`, of type `ty`, bound to `var`, that gives `gives` of the arguments held.
pub(super) struct Values {
    pub(super) var: VarId,
    pub(super) ty: T,
    pub(super) params: Vec<VarId>,
    pub(super) gives: Term,
}

/// The call of `callee`, or the `case` `arms`, the node `i`, on every argument; `types` the variables of its
/// signature, `dicts` the places of its needs.
pub(super) fn called(callee: Callee, types: Vec<Ty>, dicts: Arc<[DictSrc]>, mut args: Vec<Term>, arms: Option<Box<Arms>>, gives: Ty, i: u32) -> Term {
    let Some(arms) = arms else {
        return Term::new(Kind::Call(Box::new(CoreCall { callee, types, dicts, args })), gives).from(i);
    };
    let Arms { held, mut arms, values } = *arms;
    let of = args.pop().expect("a value taken apart");
    let mut held: Vec<Stmt> = held.into_iter().zip(args).map(|(v, t)| Stmt::Let(v, t)).collect();
    if let Some(Values { var, ty: t, params, gives }) = values {
        let body = close(std::mem::take(&mut held), Some(gives));
        held.push(Stmt::Let(var, function(Kept::Shares, params, body, ty(t)).from(i)));
    } else if let [Arm { body, .. }] = &mut arms[..]
        && !held.is_empty()
    {
        let mut made = take(body);
        let (mut ss, last) = match &mut made.kind {
            Kind::Block(ss, Some(t)) => (std::mem::take(ss), take(t)),
            _ => (Vec::new(), made),
        };
        ss.append(&mut held);
        *body = close(ss, Some(last));
    }
    close(held, Some(Term::new(Kind::Case(Box::new(Case { of, arms })), gives).from(i))).from(i)
}
