//! The invariants of the IR, checked after each pass: every local read is defined before, in
//! scope; each statement's types agree with the locals and the functions it uses; closures copy
//! exactly what they read of the run they are written in; self tail calls are of the function
//! they are in; after `mono` no type variable or dictionary parameter is left; after
//! `ownership` each parameter is borrowed or taken, and what is moved, assigned or left is read
//! by nothing that refers into it (`borrow`).

use super::lower::FREE;
use super::*;
use crate::error::Error;

/// Checks `p` as its stage requires: the first error, with the function it is in.
pub fn lint(p: &Program) -> Result<(), Error> {
    for (i, m) in p.impls.iter().enumerate() {
        implementation(p, m).map_err(|e| Error::new(format!("ir lint: i{i} ({} {}): {e}", m.tr, super::dump::ty_text(&m.head))))?;
    }
    for (i, f) in p.fns.iter().enumerate() {
        function(p, f, Some(i as FnId), false).map_err(|e| Error::new(format!("ir lint: f{i} {}: {e}", f.name)))?;
    }
    function(p, &p.main, None, true).map_err(|e| Error::new(format!("ir lint: main: {e}")))?;
    if p.stage == Stage::Owned {
        let binding = super::borrow::Binding::of(p);
        for f in p.all() {
            super::borrow::check(f, &binding).map_err(|e| Error::new(format!("ir lint: {}: {e}", f.name)))?;
        }
    }
    Ok(())
}

/// Checks the function `f`, numbered `me` (none for a top level), as the stage of `env`
/// requires; `top` where it may define global variables.
pub(crate) fn function(env: &dyn Env, f: &FnDef, me: Option<FnId>, top: bool) -> Result<(), String> {
    Lint::new(env, f, me, top).function()
}

/// What a function is checked against: the stage, the globals, literals and implementations of
/// its program, and the signatures of the functions it calls.
pub(crate) trait Env {
    fn stage(&self) -> Stage;
    fn global(&self, g: GlobalId) -> Option<&Global>;
    fn literal_ty(&self, i: LitId) -> Option<Ty>;
    fn implementation(&self, i: ImplId) -> Option<&ImplInfo>;
    fn callee(&self, f: FnId) -> Option<FnSig>;
    /// Whether `a` and `b` are made of the same function.
    fn same_function(&self, a: FnId, b: FnId) -> bool;
}

/// What a call of a function is checked against.
pub(crate) struct FnSig {
    pub(crate) name: Sym,
    pub(crate) params: Vec<Ty>,
    pub(crate) input: Option<Ty>,
    pub(crate) result: Ty,
    pub(crate) vars: u32,
    pub(crate) dicts: usize,
}

impl FnSig {
    pub(crate) fn of(g: &FnDef) -> FnSig {
        FnSig { name: g.name, params: g.params.iter().map(|q| g.local(q.local).ty.clone()).collect(), input: g.input.map(|l| g.local(l).ty.clone()), result: g.result.clone(), vars: g.vars, dicts: g.dicts.len() }
    }
}

impl Env for Program {
    fn stage(&self) -> Stage {
        self.stage
    }

    fn global(&self, g: GlobalId) -> Option<&Global> {
        self.globals.get(g as usize)
    }

    fn literal_ty(&self, i: LitId) -> Option<Ty> {
        self.literals.get(i as usize).map(|l| l.ty.clone())
    }

    fn implementation(&self, i: ImplId) -> Option<&ImplInfo> {
        self.impls.get(i as usize)
    }

    fn callee(&self, f: FnId) -> Option<FnSig> {
        self.fns.get(f as usize).map(FnSig::of)
    }

    fn same_function(&self, a: FnId, b: FnId) -> bool {
        self.fns[a as usize].name == self.fns[b as usize].name
    }
}

/// Checks that each method of `m` that is a `def` names functions of `p`: its own before `mono`,
/// its instances after.
fn implementation(p: &Program, m: &ImplInfo) -> Result<(), String> {
    for x in &m.methods {
        match x {
            MethodImpl::Def { .. } if p.stage != Stage::Poly => return Err("a method's def after mono, not its instances".into()),
            MethodImpl::Instances(_) if p.stage == Stage::Poly => return Err("instances of a method before mono".into()),
            MethodImpl::Def { f, .. } if (*f as usize) >= p.fns.len() => return Err(format!("method of an unknown function f{f}")),
            MethodImpl::Instances(fs) => {
                if let Some(f) = fs.iter().find(|f| **f as usize >= p.fns.len()) {
                    return Err(format!("method of an unknown function f{f}"));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

struct Lint<'p> {
    p: &'p dyn Env,
    f: &'p FnDef,
    me: Option<FnId>,
    top: bool,
    free: std::cell::OnceCell<super::own::Free>,
    /// The locals whose tag the arms of cases around tell.
    tags: std::cell::RefCell<Vec<(LocalId, Sym)>>,
}

type R = Result<(), String>;

/// The locals defined where a statement is: for each, its place in `log`, those placed before
/// `floor` not seen; `log` the locals in the order defined, with the place each had before.
struct Defined {
    at: Vec<u32>,
    log: Vec<(LocalId, u32)>,
    floor: usize,
}

const UNDEFINED: u32 = u32::MAX;

impl Defined {
    fn new(n: usize) -> Defined {
        Defined { at: vec![UNDEFINED; n], log: Vec::new(), floor: 0 }
    }

    fn contains(&self, l: &LocalId) -> bool {
        self.at.get(*l as usize).is_some_and(|&k| k != UNDEFINED && k as usize >= self.floor)
    }

    fn insert(&mut self, l: LocalId) {
        if self.contains(&l) {
            return;
        }
        if self.at.len() <= l as usize {
            self.at.resize(l as usize + 1, UNDEFINED);
        }
        self.log.push((l, self.at[l as usize]));
        self.at[l as usize] = (self.log.len() - 1) as u32;
    }

    fn mark(&self) -> usize {
        self.log.len()
    }

    /// Takes back the locals defined since `mark`.
    fn undo(&mut self, mark: usize) {
        while self.log.len() > mark {
            let (l, was) = self.log.pop().expect("a local defined");
            self.at[l as usize] = was;
        }
    }
}

impl<'p> Lint<'p> {
    fn new(p: &'p dyn Env, f: &'p FnDef, me: Option<FnId>, top: bool) -> Lint<'p> {
        Lint { p, f, me, top, free: std::cell::OnceCell::new(), tags: Default::default() }
    }
}

impl Lint<'_> {
    fn mono(&self) -> bool {
        self.p.stage() != Stage::Poly
    }

    fn function(&self) -> R {
        let f = self.f;
        let mut defined = Defined::new(f.locals.len());
        for q in &f.params {
            self.exists(q.local)?;
            defined.insert(q.local);
            let t = &f.local(q.local).ty;
            match (q.kind, t) {
                (ParamKind::Fn, Ty::Fn(..)) | (ParamKind::Value, _) => {}
                (ParamKind::Fn, t) => return Err(format!("function parameter {} of type {}", q.local, super::dump::ty_text(t))),
            }
            if self.p.stage() == Stage::Owned && q.own == Own::Unknown {
                return Err(format!("parameter {} neither borrowed nor taken", q.local));
            }
        }
        if let Some(l) = f.input {
            self.exists(l)?;
            defined.insert(l);
            if self.p.stage() == Stage::Owned && f.input_own == Own::Unknown {
                return Err(format!("input {l} neither borrowed nor taken"));
            }
        }
        if self.mono() {
            if f.vars != 0 || !f.dicts.is_empty() {
                return Err("type variables or constraints left".into());
            }
            for (i, l) in f.locals.iter().enumerate() {
                self.concrete(&l.ty).map_err(|e| format!("local {i}: {e}"))?;
            }
            self.concrete(&f.result)?;
        }
        let mut loops = false;
        self.block(&f.body, &mut defined, &mut loops, Scope::Own)?;
        if !self.f.result.eq(&Ty::Nothing) {
            self.same(&self.atom_ty(&f.body.ret), &f.result).map_err(|e| format!("the result: {e}"))?;
        }
        if loops != f.loops {
            return Err(format!("marked {} a loop, with {} self tail call", if f.loops { "" } else { "not" }, if loops { "a" } else { "no" }));
        }
        Ok(())
    }

    fn exists(&self, l: LocalId) -> R {
        match (l as usize) < self.f.locals.len() {
            true => Ok(()),
            false => Err(format!("local {l} undeclared")),
        }
    }

    fn concrete(&self, t: &Ty) -> R {
        match t.has_vars() {
            true => Err(format!("type variable in {}", super::dump::ty_text(t))),
            false => Ok(()),
        }
    }

    fn atom_ty(&self, a: &Atom) -> Ty {
        match a {
            Atom::Lit(i) => self.p.literal_ty(*i).unwrap_or(Ty::Nothing),
            Atom::Word(_, t) | Atom::Float(_, t) => t.clone(),
            Atom::Local(l) => self.f.locals.get(*l as usize).map_or(Ty::Nothing, |x| x.ty.clone()),
            Atom::Nothing => Ty::Nothing,
        }
    }

    fn use_atom(&self, a: &Atom, defined: &Defined) -> R {
        if let Atom::Local(l) = a {
            self.exists(*l)?;
            if !defined.contains(l) {
                return Err(format!("{} read before it is defined", self.name(*l)));
            }
        }
        Ok(())
    }

    fn name(&self, l: LocalId) -> String {
        format!("{}%{l}", self.f.local(l).name)
    }

    /// Whether the types agree: a variable no code tells matches any type before `mono`; a sum
    /// matches its recursive alias of the same tags.
    fn same(&self, a: &Ty, b: &Ty) -> R {
        match agree(a, b, self.mono()) {
            true => Ok(()),
            false => Err(format!("{} where {} is wanted", super::dump::ty_text(a), super::dump::ty_text(b))),
        }
    }

    fn block(&self, b: &Block, defined: &mut Defined, loops: &mut bool, scope: Scope) -> R {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b, defined, loops, scope));
        }
        for (k, s) in b.stmts.iter().enumerate() {
            self.stmt(s, defined, loops, scope).and_then(|()| taken(&b.stmts[k..])).map_err(|e| match &s.span {
                Some(sp) => format!("{e} (at {})", sp.text),
                None => e,
            })?;
        }
        self.use_atom(&b.ret, defined)
    }

    fn stmt(&self, s: &Stmt, defined: &mut Defined, loops: &mut bool, scope: Scope) -> R {
        match &s.kind {
            StmtKind::Let(l, r) => {
                self.exists(*l)?;
                if let Rhs::Tag(t) = r {
                    self.tag(t, &self.f.local(*l).ty).map_err(|e| format!("let {}: {e}", self.name(*l)))?;
                }
                if let Rhs::Change(c @ Change { from: Some(_), .. }) = r {
                    self.made_in(c, &self.f.local(*l).ty).map_err(|e| format!("let {}: {e}", self.name(*l)))?;
                }
                if let Rhs::Closure(c) = r
                    && self.mono()
                    && c.params.len() != self.f.local(*l).ty.params_of().0.len()
                {
                    return Err(format!("let {}: a closure of {} parameters of type {}", self.name(*l), c.params.len(), super::dump::ty_text(&self.f.local(*l).ty)));
                }
                let t = self.rhs(r, defined, loops, scope)?;
                if let Some(t) = t {
                    self.same(&t, &self.f.local(*l).ty).map_err(|e| format!("let {}: {e}", self.name(*l)))?;
                }
                defined.insert(*l);
            }
            StmtKind::Do(r) => {
                self.rhs(r, defined, loops, scope)?;
            }
            StmtKind::SetGlobal(g, a) => {
                self.use_atom(a, defined)?;
                let g = self.p.global(*g).ok_or("an unknown global")?;
                self.same(&self.atom_ty(a), &g.ty).map_err(|e| format!("set {}: {e}", g.name))?;
            }
            StmtKind::Unpack(ls, a) => {
                self.use_atom(a, defined)?;
                let t = self.atom_ty(a);
                let Ty::Tuple(ts) = &t else { return Err("unpack of no tuple".into()) };
                if ts.len() != ls.len() {
                    return Err("unpack of a tuple of another size".into());
                }
                for (l, t) in ls.iter().zip(ts.iter()) {
                    if let Some(l) = l {
                        self.exists(*l)?;
                        self.same(t, &self.f.local(*l).ty)?;
                        defined.insert(*l);
                    }
                }
            }
        }
        Ok(())
    }

    /// Checks `r`; gives its type where it has one to compare.
    fn rhs(&self, r: &Rhs, defined: &mut Defined, loops: &mut bool, scope: Scope) -> Result<Option<Ty>, String> {
        let mut err = Ok(());
        walk::operands(r, &mut |a| {
            if err.is_ok() {
                err = self.use_atom(a, defined);
            }
        });
        err?;
        Ok(match r {
            Rhs::Atom(a) => Some(self.atom_ty(a)),
            Rhs::Global(g) => Some(self.p.global(*g).ok_or("an unknown global")?.ty.clone()),
            Rhs::Call(c) => Some(self.call(c, loops, scope)?),
            Rhs::Builtin(b) => {
                if self.mono() {
                    b.types.iter().try_for_each(|t| self.concrete(t))?;
                    b.dicts.iter().try_for_each(concrete_dict)?;
                }
                self.builtin(b)?
            }
            Rhs::Same(..) => Some(crate::types::traits::core(crate::types::traits::Core::Eq).ok_or("== without a trait @equality")?.methods[0].sig.result.clone()),
            Rhs::Method(m) => self.method(m)?,
            Rhs::Case(c) => {
                if self.atom_ty(&c.on).sum().is_none() {
                    return Err(format!("case on {}", super::dump::ty_text(&self.atom_ty(&c.on))));
                }
                let mut t: Option<Ty> = None;
                for a in &c.arms {
                    let mark = defined.mark();
                    if let Some(l) = a.bind {
                        self.exists(l)?;
                        defined.insert(l);
                    }
                    let told = if let (Atom::Local(l), Some(t)) = (&c.on, a.tag) {
                        self.tags.borrow_mut().push((*l, t));
                        true
                    } else {
                        false
                    };
                    let r = self.block(&a.body, defined, loops, scope);
                    if told {
                        self.tags.borrow_mut().pop();
                    }
                    r?;
                    defined.undo(mark);
                    let at = self.atom_ty(&a.body.ret);
                    match &t {
                        Some(t) if !matches!(a.body.ret, Atom::Nothing) => self.same(&at, t).map_err(|e| format!("an arm of case: {e}"))?,
                        Some(_) => {}
                        None if !matches!(a.body.ret, Atom::Nothing) => t = Some(at),
                        None => {}
                    }
                }
                t
            }
            Rhs::Tag(_) => None,
            Rhs::Field(x) => {
                let on = self.atom_ty(&x.on);
                self.of_tag(&x.on, &on, &x.at)?;
                let mut ts = self.places(&on, &x.at)?.into_iter();
                let t = ts.next().ok_or("a field of no tag")?;
                ts.try_for_each(|u| self.same(&u, &t))?;
                Some(t)
            }
            Rhs::Change(c) if c.from.is_some() => None,
            Rhs::Change(c) => {
                let on = self.atom_ty(&c.on);
                let mut met = rustc_hash::FxHashSet::default();
                for (a, at) in &c.with {
                    self.of_tag(&c.on, &on, at)?;
                    if at.iter().map(|p| p.tag).ne(c.with[0].1.iter().map(|p| p.tag)) {
                        return Err("a change of places in other tags".into());
                    }
                    self.places(&on, at)?.iter().try_for_each(|t| self.same(&self.atom_ty(a), t)).map_err(|e| format!("a change: {e}"))?;
                    if let Some(p) = at.iter().find(|p| !met.insert((p.tag, p.at))) {
                        return Err(format!("a change of {}.{} twice", p.tag, p.at));
                    }
                }
                Some(on)
            }
            Rhs::Tuple(xs) => Some(Ty::Tuple(xs.iter().map(|x| self.atom_ty(x)).collect())),
            Rhs::Closure(c) => self.closure(c, defined, loops)?,
            Rhs::Apply(a) => self.apply(a)?,
            Rhs::Freeze(a) => Some(self.atom_ty(a)),
            Rhs::Convert(c, _) => {
                self.conv(c)?;
                None
            }
            Rhs::Scope(b) => {
                self.block(b, defined, loops, scope)?;
                Some(self.atom_ty(&b.ret))
            }
            Rhs::Define(g, b) => {
                if !self.top {
                    return Err("a definition outside the top level".into());
                }
                self.block(b, defined, loops, scope)?;
                let g = self.p.global(*g).ok_or("an unknown global")?;
                self.same(&self.atom_ty(&b.ret), &g.ty).map_err(|e| format!("define {}: {e}", g.name))?;
                None
            }
        })
    }

    /// Checks the arguments of a call of a registered built-in against its declaration; gives
    /// its result.
    fn builtin(&self, b: &BuiltinCall) -> Result<Option<Ty>, String> {
        let Some(id) = b.callee.id else { return Ok(None) };
        let sig = &crate::host::registry::installed().builtins()[id].sig;
        if b.types.len() != sig.vars() as usize {
            return Err(format!("{} takes {} types, given {}", b.callee.name, sig.vars(), b.types.len()));
        }
        let ty = |t: &Ty| t.map_vars(&mut |k| b.types.get(k as usize).cloned().unwrap_or(Ty::Var(k)));
        let each = sig.each();
        for (k, a) in b.args.iter().enumerate() {
            let Some(p) = sig.param(k) else { return Err(format!("{} takes no argument {k}", b.callee.name)) };
            if p.rep == crate::types::Rep::Many && matches!(p.ty, Ty::Var(v) if Some(v) == each) {
                continue;
            }
            self.same(&self.atom_ty(a), &ty(&p.ty)).map_err(|e| format!("argument {k} of {}: {e}", b.callee.name))?;
        }
        match (sig.last.as_ref().or_else(|| sig.param(b.args.len())), &b.last) {
            (Some(p), Some(l)) => self.same(&self.atom_ty(l), &ty(&p.ty)).map_err(|e| format!("the last argument of {}: {e}", b.callee.name))?,
            (Some(_), None) if sig.each().is_none() => return Err(format!("{} without its last argument", b.callee.name)),
            (None, Some(_)) => return Err(format!("{} takes no last argument", b.callee.name)),
            _ => {}
        }
        Ok((!sig.gives_nothing()).then(|| ty(&sig.result)))
    }

    /// Checks the arguments of a method's call against its declaration and its dictionary's
    /// implementation; gives its result.
    fn method(&self, m: &MethodCall) -> Result<Option<Ty>, String> {
        if self.mono() {
            concrete_dict(&m.dict)?;
            m.types.iter().try_for_each(|t| self.concrete(t))?;
        }
        if let DictExpr::Impl { imp, .. } = &m.dict {
            let i = self.p.implementation(*imp).ok_or("a dictionary of an unknown implementation")?;
            match i.methods.get(m.index) {
                None => return Err(format!("method {} #{} of an implementation of {} methods", m.method, m.index, i.methods.len())),
                Some(MethodImpl::Def { .. } | MethodImpl::Instances(_)) if self.mono() => return Err(format!("method {} of a def by a concrete dictionary, not a call of its instance", m.method)),
                _ => {}
            }
        }
        let ty = |t: &Ty| t.map_vars(&mut |k| m.types.get(k as usize).cloned().unwrap_or(Ty::Var(k)));
        let given: Vec<&Atom> = m.args.iter().chain(&m.last).collect();
        if given.len() != m.params.len() {
            return Err(format!("method {} takes {} arguments, given {}", m.method, m.params.len(), given.len()));
        }
        for (k, (a, p)) in given.iter().zip(&m.params).enumerate() {
            self.same(&self.atom_ty(a), &ty(p)).map_err(|e| format!("argument {k} of method {}: {e}", m.method))?;
        }
        Ok((m.result != Ty::Nothing).then(|| ty(&m.result)))
    }

    /// Checks a function value's application to all its parameters against its type; gives the result.
    fn apply(&self, a: &Apply) -> Result<Option<Ty>, String> {
        let ft = self.atom_ty(&a.f);
        if self.free(&ft) {
            return Ok(None);
        }
        if !matches!(ft, Ty::Fn(..)) {
            return Err(format!("apply of {}", super::dump::ty_text(&ft)));
        }
        let (ps, r) = ft.params_of();
        if a.args.len() != ps.len() {
            return Err(format!("apply of {} to {} arguments", super::dump::ty_text(&ft), a.args.len()));
        }
        for (k, (x, p)) in a.args.iter().zip(ps).enumerate() {
            self.same(&self.atom_ty(x), p).map_err(|e| format!("argument {k} of apply: {e}"))?;
        }
        Ok(Some(r.clone()))
    }

    /// Checks that the sum `t` has the tag `m` makes, carrying what `m` gives it.
    fn tag(&self, m: &TagMake, t: &Ty) -> R {
        if self.free(t) {
            return Ok(());
        }
        let s = t.sum().ok_or_else(|| format!("tag {} of {}", m.name, super::dump::ty_text(t)))?;
        match (s.tag(m.name), &m.value) {
            (None, _) => Err(format!("tag {} of {}, which lacks it", m.name, super::dump::ty_text(t))),
            (Some(Some(c)), Some(v)) => self.same(&self.atom_ty(v), &super::lower::unfold(c, t)).map_err(|e| format!("tag {}: {e}", m.name)),
            (Some(None), None) => Ok(()),
            (Some(_), v) => Err(format!("tag {} with{} a value", m.name, if v.is_some() { "" } else { "out" })),
        }
    }

    /// A change `c` that makes a value of type `t` in the memory of its value, of the tag `c.from` that a case
    /// around tells: `c` gives each position of one tag of `t`, which carries a value, once.
    fn made_in(&self, c: &Change, t: &Ty) -> R {
        let (on, from) = (self.atom_ty(&c.on), c.from.ok_or("a change of no tag")?);
        if self.free(&on) || self.free(t) {
            return Ok(());
        }
        let place = |tag| [Place { tag, at: 0, of: 1 }];
        let s = on.sum().ok_or("a change of no sum")?;
        if !matches!(s.tag(from), Some(Some(_))) || on.opt_of().is_some() {
            return Err(format!("a change of the tag {from} of {}, which carries no value in memory of its own", super::dump::ty_text(&on)));
        }
        self.of_tag(&c.on, &on, &place(from))?;
        let tag = c.with.first().and_then(|(_, at)| at.first()).ok_or("a change of nothing")?.tag;
        let mut met = vec![false; c.with[0].1[0].of];
        for (a, at) in &c.with {
            let [p] = &at[..] else { return Err("a change made of places in several tags".into()) };
            if p.tag != tag || p.of != met.len() || std::mem::replace(met.get_mut(p.at).ok_or("a change past the positions")?, true) {
                return Err(format!("a change made of {} places of {tag} other than each once", c.with.len()));
            }
            let [u] = &self.places(t, at)?[..] else { unreachable!("one place") };
            self.same(&self.atom_ty(a), u).map_err(|e| format!("a change: {e}"))?;
        }
        if t.opt_of().is_some() || met.contains(&false) {
            return Err(format!("a change made of {} places of {tag} other than each once", c.with.len()));
        }
        Ok(())
    }

    /// Places `at` in some of the tags of `t`, the sum of `on`, have the tag of `on`: an arm of a case on
    /// `on` around tells it.
    fn of_tag(&self, on: &Atom, t: &Ty, at: &[Place]) -> R {
        if t.sum().is_none_or(|s| at.len() >= s.tags.len()) {
            return Ok(());
        }
        let told = |l: LocalId| self.tags.borrow().iter().rev().find(|(m, _)| *m == l).map(|(_, t)| *t);
        match on {
            Atom::Local(l) if told(*l).is_some_and(|t| at.iter().any(|p| p.tag == t)) => Ok(()),
            _ => Err(format!("a field in {} of the tags of {}, where no case tells its tag", at.len(), super::dump::ty_text(t))),
        }
    }

    /// The type at each of the places `at`, in tags of the sum `t`, each in one.
    fn places(&self, t: &Ty, at: &[Place]) -> Result<Vec<Ty>, String> {
        let s = t.sum().ok_or_else(|| format!("a field of {}", super::dump::ty_text(t)))?;
        if at.is_empty() || at.iter().enumerate().any(|(k, p)| at[..k].iter().any(|q| q.tag == p.tag)) {
            return Err(format!("a field of {} places in the {} tags of {}", at.len(), s.tags.len(), super::dump::ty_text(t)));
        }
        let one = |p: &Place| match s.tag(p.tag) {
            Some(Some(c)) if p.of == 1 => Ok(c),
            Some(Some(Ty::Tuple(ts))) if p.of == ts.len() && p.at < p.of => Ok(&ts[p.at]),
            _ => Err(format!("no position {} of {} in the tag {} of {}", p.at, p.of, p.tag, super::dump::ty_text(t))),
        };
        at.iter().map(|p| one(p).map(|c| super::lower::unfold(c, t))).collect()
    }

    fn free(&self, t: &Ty) -> bool {
        !self.mono() && matches!(t, Ty::Var(k) if *k >= self.f.vars)
    }

    fn conv(&self, c: &Conv) -> R {
        match c {
            Conv::Fn { f, types, dicts } => {
                let g = self.p.callee(*f).ok_or("a conversion of an unknown function")?;
                if self.mono() && (!types.is_empty() || !dicts.is_empty()) {
                    return Err("a conversion with types after mono".into());
                }
                if !self.mono() && types.len() != g.vars as usize {
                    return Err(format!("{} takes {} types, given {}", g.name, g.vars, types.len()));
                }
            }
            Conv::Builtin { types, dicts, .. } => {
                if self.mono() {
                    types.iter().try_for_each(|t| self.concrete(t))?;
                    dicts.iter().try_for_each(concrete_dict)?;
                }
            }
        }
        Ok(())
    }

    fn call(&self, c: &Call, loops: &mut bool, scope: Scope) -> Result<Ty, String> {
        let g = self.p.callee(c.f).ok_or("a call of an unknown function")?;
        if c.args.len() != g.params.len() {
            return Err(format!("{} takes {} arguments, given {}", g.name, g.params.len(), c.args.len()));
        }
        let ty = |t: &Ty| -> Ty {
            match self.mono() {
                true => t.clone(),
                false => t.map_vars(&mut |k| if k < g.vars { c.types.get(k as usize).cloned().unwrap_or(Ty::Var(k)) } else { Ty::Var(FREE - 1) }),
            }
        };
        match self.mono() {
            true if !c.types.is_empty() || !c.dicts.is_empty() => return Err("a call with types after mono".into()),
            false if c.types.len() != g.vars as usize => return Err(format!("{} takes {} types, given {}", g.name, g.vars, c.types.len())),
            false if c.dicts.len() != g.dicts => return Err(format!("{} takes {} dictionaries, given {}", g.name, g.dicts, c.dicts.len())),
            _ => {}
        }
        for (k, (a, q)) in c.args.iter().zip(&g.params).enumerate() {
            self.same(&self.atom_ty(a), &ty(q)).map_err(|e| format!("argument {k} of {}: {e}", g.name))?;
        }
        if let Some(t) = &g.input {
            self.same(&self.atom_ty(&c.input), &ty(t)).map_err(|e| format!("the input of {}: {e}", g.name))?;
        }
        if let Tail::Loop { .. } = c.tail {
            if self.me != Some(c.f) && !(self.mono() && self.same_poly(c.f)) {
                return Err(format!("a self tail call of {}, another function", g.name));
            }
            if c.depth != 0 {
                return Err("a self tail call counted as a call deeper".into());
            }
            if scope == Scope::Copy {
                return Err("a self tail call inside a function value".into());
            }
            *loops = true;
        }
        Ok(ty(&g.result))
    }

    /// After `mono`, whether `f` is an instance of the same function as the one checked.
    fn same_poly(&self, f: FnId) -> bool {
        self.me.is_some_and(|me| self.p.same_function(me, f))
    }

    fn closure(&self, c: &Closure, defined: &mut Defined, loops: &mut bool) -> Result<Option<Ty>, String> {
        for (o, i) in &c.captures {
            if c.kind == ClosureKind::ByRef {
                return Err("a by-reference closure copies".into());
            }
            self.use_atom(&Atom::Local(*o), defined)?;
            self.exists(*i)?;
            self.same(&self.f.local(*o).ty, &self.f.local(*i).ty)?;
        }
        if let IdRule::Same(l) = c.id {
            self.use_atom(&Atom::Local(l), defined)?;
        }
        let (mark, floor) = (defined.mark(), defined.floor);
        if c.kind == ClosureKind::Copy {
            defined.floor = mark;
        }
        let body = self.closure_body(c, defined, loops);
        defined.undo(mark);
        defined.floor = floor;
        body?;
        if c.kind == ClosureKind::Copy {
            let mut copied: Vec<LocalId> = c.captures.iter().map(|(_, i)| *i).collect();
            copied.sort_unstable();
            if let Some(l) = self.free.get_or_init(|| super::own::Free::of(&self.f.body, self.f.locals.len(), None)).get(c).iter().find(|l| {
                #[cfg(test)]
                super::capture_looked();
                copied.binary_search(l).is_err()
            }) {
                return Err(format!("a function value reads {} of the run it is written in without copying it", self.name(*l)));
            }
        }
        let ps: Vec<Ty> = c.params.iter().map(|p| self.f.local(*p).ty.clone()).collect();
        Ok(Some(Ty::function(&ps, self.atom_ty(&c.body.ret))))
    }

    /// The body of the closure `c` with what it is given defined.
    fn closure_body(&self, c: &Closure, defined: &mut Defined, loops: &mut bool) -> R {
        for (_, i) in &c.captures {
            defined.insert(*i);
        }
        for p in &c.params {
            self.exists(*p)?;
            defined.insert(*p);
        }
        let scope = match c.kind {
            ClosureKind::ByRef => Scope::Inner,
            ClosureKind::Copy => Scope::Copy,
        };
        self.block(&c.body, defined, loops, scope)
    }
}

/// Where a block is: the body of the function, inside a block of it, or inside a function value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Own,
    Inner,
    Copy,
}

fn concrete_dict(d: &DictExpr) -> R {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| concrete_dict(d));
    }
    match d {
        DictExpr::Param(_) => Err("a dictionary parameter after mono".into()),
        DictExpr::Impl { subs, .. } | DictExpr::Tuple { subs, .. } => subs.iter().try_for_each(concrete_dict),
    }
}

/// Whether `a` and `b` agree; before `mono` a variable past the signature's agrees with any type.
fn agree(a: &Ty, b: &Ty, mono: bool) -> bool {
    if a == b {
        return true;
    }
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| agree(a, b, mono));
    }
    match (a, b) {
        (Ty::Var(k), _) | (_, Ty::Var(k)) if !mono && *k >= FREE - 64 => true,
        (Ty::Var(x), Ty::Var(y)) => x == y,
        (Ty::Var(_), _) | (_, Ty::Var(_)) => !mono,
        (Ty::Fn(xs, r), Ty::Fn(ys, s)) => xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| agree(x, y, mono)) && agree(r, s, mono),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| agree(x, y, mono)),
        (Ty::Foreign(e, xs), Ty::Foreign(f, ys)) => e == f && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| agree(x, y, mono)),
        (Ty::Sum(x) | Ty::Rec(x), Ty::Sum(y) | Ty::Rec(y)) => {
            x.def == y.def
                && x.tags.len() == y.tags.len()
                && x.tags.iter().zip(y.tags.iter()).all(|((n, s), (m, t))| {
                    n == m
                        && match (s, t) {
                            (Some(s), Some(t)) => matches!(s, Ty::RecVar(_)) || matches!(t, Ty::RecVar(_)) || agree(s, t, mono) || contains_rec(s) || contains_rec(t),
                            (None, None) => true,
                            _ => false,
                        }
                })
        }
        (Ty::RecVar(_), _) | (_, Ty::RecVar(_)) => true,
        (Ty::Nothing, Ty::Nothing) => true,
        _ => false,
    }
}

fn contains_rec(t: &Ty) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| contains_rec(t));
    }
    match t {
        Ty::RecVar(_) | Ty::Rec(_) => true,
        Ty::Fn(ps, r) => ps.iter().any(contains_rec) || contains_rec(r),
        Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.iter().any(contains_rec),
        Ty::Sum(s) => s.parts().any(contains_rec),
        _ => false,
    }
}

/// Where `ss` starts with a read taken out of its variable, a later statement assigns the variable
/// and none between reads it or makes a tail call, nor, for a global variable, reads another one or
/// applies a function value.
fn taken(ss: &[Stmt]) -> R {
    let Some(first) = ss.first().filter(|s| s.take) else { return Ok(()) };
    let Some(var) = super::take::Var::read_by(first) else { return Err("a statement taken that reads no variable".into()) };
    fn reads(s: &Stmt, var: super::take::Var) -> bool {
        use super::take::Var;
        let r = match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => r,
            StmtKind::Unpack(_, a) | StmtKind::SetGlobal(_, a) => return matches!(var, Var::Local(y) if *a == Atom::Local(y)),
        };
        let mut hit = matches!(r, Rhs::Call(c) if c.tail != Tail::No) || matches!((var, r), (Var::Global(_), Rhs::Global(_) | Rhs::Apply(_)));
        if let Var::Local(y) = var {
            walk::atoms(r, &mut |a| hit |= *a == Atom::Local(y));
        }
        hit || (!matches!(r, Rhs::Closure(_)) && walk::blocks(r).any(|b| matches!(var, Var::Local(y) if b.ret == Atom::Local(y)) || b.stmts.iter().any(|s| reads(s, var))))
    }
    let name = match var {
        super::take::Var::Global(g) => format!("global g{g}"),
        super::take::Var::Local(y) => format!("local {y}"),
    };
    for s in &ss[1..] {
        if reads(s, var) {
            return Err(format!("a read of {name} taken, then one that may read it before it is assigned again"));
        }
        if var.assigned_by(s) {
            return Ok(());
        }
    }
    Err(format!("a read of {name} taken, not assigned again in its block"))
}
