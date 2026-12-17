//! The calls of `@inline` functions expanded: the core of the function put at the call, its type
//! variables and dictionaries those of the call, its variables new ones.

use super::draft::{close, layer};
use super::writer::Writer;
use super::uses::parts;
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use std::borrow::Cow;
use std::cell::RefCell;

/// The `@inline` functions written so far, by the address of their definition, which each keeps.
#[derive(Default)]
pub(crate) struct Inlines {
    written: RefCell<FastMap<usize, Arc<Inline>>>,
    /// The addresses of the definitions whose calls were expanded.
    #[cfg(debug_assertions)]
    pub(super) expanded: RefCell<rustc_hash::FxHashSet<usize>>,
}

/// An `@inline` function, its own calls of such functions `Callee::Inline`. The rest is as if they
/// were expanded.
pub(crate) struct Inline {
    /// Keeps the address `Inlines` knows it by.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub(super) def: Arc<Def>,
    pub(super) code: Code,
    /// How the body reads each of the parameters.
    reads: Vec<Reads>,
    /// It binds a variable.
    lets: bool,
    gives: Given,
    /// It has statements.
    runs: bool,
}

/// A call of an `@inline` function in another, to expand where that one is.
#[derive(Clone)]
pub(crate) struct Site {
    pub(super) f: Arc<Inline>,
    /// For each argument whether it is put where its parameter is read, else held in a variable.
    put: Box<[bool]>,
    gives: Given,
    runs: bool,
}

/// What a term is once the calls in it are expanded, past the statements it runs.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Given {
    Nothing,
    Lit,
    /// This parameter of the function it is in.
    Param(VarId),
    /// Another variable, and whether it is bound once.
    Var(bool),
    Fn(Holds),
    Other,
}

#[derive(Clone, Copy, Default)]
struct Reads {
    times: usize,
    /// In a function value that copies what it reads.
    copied: bool,
}

/// What `count` finds.
struct Found {
    /// Of the first variables.
    reads: Vec<Reads>,
    lets: bool,
}

pub(super) fn site(t: &Term) -> Option<&Site> {
    match &t.kind {
        Kind::Call(c) => match &c.callee {
            Callee::Inline(s) => Some(s),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `t` has statements once expanded.
pub(super) fn runs(t: &Term) -> bool {
    site(t).is_some_and(|s| s.runs)
}

/// Whether anything is left of the statement `s` once expanded.
pub(super) fn acts(s: &Stmt) -> bool {
    match s {
        Stmt::Do(t) => site(t).is_none_or(|s| s.runs || matches!(s.gives, Given::Fn(_) | Given::Other)),
        _ => true,
    }
}

/// What `t` gives in code of the variables `vars`, the first `params` of them its parameters.
fn gives(t: &Term, params: usize, vars: &[Var]) -> Given {
    match &t.kind {
        Kind::Var(v) if (*v as usize) < params => Given::Param(*v),
        Kind::Var(v) => Given::Var(vars[*v as usize].name.base.is_empty()),
        Kind::Lit(_) => Given::Lit,
        Kind::Fn(f) => Given::Fn(f.holds),
        _ => site(t).map_or(Given::Other, |s| s.gives),
    }
}

impl Writer<'_> {
    /// The call of the `@inline` function `d` with `args`, its type variables `types` and its
    /// dictionaries `dicts`: what it gives, `out` taking what runs before.
    pub(super) fn expand(&mut self, d: &Arc<Def>, types: &[Ty], dicts: &[DictSrc], args: Vec<Term>, out: &mut Vec<Stmt>) -> Result<Option<Term>, String> {
        let f = self.inline(d)?;
        let mut env = Env::new(&f, types.into(), dicts.into(), 0);
        for ((p, reads), mut t) in f.code.params.iter().zip(&f.reads).zip(args) {
            let put = self.puts(&mut t, *reads);
            env.waiting += usize::from(put);
            env.places[*p as usize] = Some(match t.kind {
                Kind::Var(v) if put => Place::Var(v),
                _ if put => env.function(0, Function::Made(t)),
                _ => Place::Var(self.hold(t, out)),
            });
        }
        self.binds += usize::from(f.code.binds);
        Ok(Put { tr: self, envs: vec![env], at: 0 }.body(&f, out))
    }

    /// The same call in an `@inline` function, as it is kept there.
    pub(super) fn site(&mut self, d: &Arc<Def>, args: &mut [Term]) -> Result<Site, String> {
        let f = self.inline(d)?;
        self.binds += usize::from(f.code.binds);
        let put: Box<[bool]> = args.iter_mut().zip(&f.reads).map(|(t, r)| self.puts(t, *r)).collect();
        let gives = match f.gives {
            Given::Param(p) if put[p as usize] => self.gives(&args[p as usize]),
            Given::Param(_) => Given::Var(true),
            g => g,
        };
        let runs = f.runs || put.contains(&false);
        Ok(Site { f, put, gives, runs })
    }

    pub(super) fn gives(&self, t: &Term) -> Given {
        gives(t, self.params.len(), &self.vars)
    }

    /// Whether the argument `t` is put where its parameter is read: a function read once, or a
    /// variable that holds one and is bound once.
    fn puts(&self, t: &mut Term, reads: Reads) -> bool {
        !runs(t)
            && match self.gives(t) {
                Given::Param(_) | Given::Var(true) => matches!(t.ty, Ty::Fn(..)),
                Given::Fn(_) => reads.times <= 1 && !(reads.copied && binds(t)),
                _ => false,
            }
    }

    pub(super) fn inline(&self, d: &Arc<Def>) -> Result<Arc<Inline>, String> {
        let key = Arc::as_ptr(d) as usize;
        if let Some(f) = self.inlines.written.borrow().get(&key) {
            return Ok(f.clone());
        }
        let mut code = layer(self.defs, d, self.inlines)?;
        let mut found = Found { reads: vec![Reads::default(); code.params.len()], lets: false };
        count(&mut code.body, false, 1, &mut found);
        let (ss, value) = match &code.body.kind {
            Kind::Block(ss, t) => (&ss[..], t.as_deref()),
            _ => (&[][..], Some(&code.body)),
        };
        let runs = ss.iter().any(acts) || value.is_some_and(runs);
        let gives = value.map_or(Given::Nothing, |t| gives(t, code.params.len(), &code.vars));
        let f = Arc::new(Inline { def: d.clone(), code, reads: found.reads, lets: found.lets, gives, runs });
        self.inlines.written.borrow_mut().insert(key, f.clone());
        Ok(f)
    }
}

/// What stands for a variable of a function expanded: one of the call, or the function at this
/// place in `Env::functions` of this one in `Put::envs`.
#[derive(Clone, Copy)]
enum Place {
    Var(VarId),
    Fn(usize, usize),
}

/// A function put where it is read.
enum Function<'f> {
    Made(Term),
    /// The term of the function expanded at this place in `Put::envs`.
    Written(&'f Term, usize),
    Read,
}

/// A call under way.
struct Env<'f> {
    code: &'f Code,
    types: Cow<'f, [Ty]>,
    mapped: crate::types::Mapped,
    dicts: Cow<'f, [DictSrc]>,
    places: Vec<Option<Place>>,
    functions: Vec<Function<'f>>,
    /// How many of its arguments are put and not read so far; a variable is never read.
    waiting: usize,
    /// The call it is written in, or one around that where none between is waiting; itself for the
    /// first.
    up: usize,
}

impl<'f> Env<'f> {
    fn new(f: &'f Inline, types: Cow<'f, [Ty]>, dicts: Cow<'f, [DictSrc]>, up: usize) -> Env<'f> {
        Env { code: &f.code, types, mapped: Default::default(), dicts, places: vec![None; f.code.vars.len()], functions: Vec::new(), waiting: 0, up }
    }

    /// The place of `f`, an argument of this call, which is at `here` in `Put::envs`.
    fn function(&mut self, here: usize, f: Function<'f>) -> Place {
        self.functions.push(f);
        Place::Fn(here, self.functions.len() - 1)
    }
}

struct Put<'t, 'c, 'f> {
    tr: &'t mut Writer<'c>,
    /// Each made by the one it is in or by one put there.
    envs: Vec<Env<'f>>,
    /// The one the term under way is written in.
    at: usize,
}

impl<'f> Put<'_, '_, 'f> {
    fn ty(&mut self, t: &Ty) -> Ty {
        if !t.has_vars() {
            return t.clone();
        }
        let Env { types, mapped, .. } = &mut self.envs[self.at];
        t.map_shared(mapped, &mut |k| types.get(k as usize).cloned().unwrap_or(UNREACHED))
    }

    fn dicts(&self, c: &Call) -> Vec<DictSrc> {
        c.dicts.iter().map(|d| d.with(&self.envs[self.at].dicts)).collect()
    }

    fn place(&self, v: VarId) -> Option<Place> {
        self.envs[self.at].places[v as usize]
    }

    fn var(&mut self, v: VarId) -> VarId {
        match self.place(v) {
            Some(Place::Var(w)) => w,
            Some(Place::Fn(..)) => unreachable!("a parameter is not bound again"),
            None => {
                let of = &self.envs[self.at].code.vars[v as usize];
                let ty = self.ty(&of.ty);
                let w = self.tr.var(of.name, ty);
                self.envs[self.at].places[v as usize] = Some(Place::Var(w));
                w
            }
        }
    }

    /// A function put where the one read of it is, or a variable read any number of times.
    fn read(&mut self, v: VarId) -> Term {
        match self.place(v) {
            Some(Place::Fn(e, i)) => {
                self.made(e, i);
                self.envs[e].waiting -= 1;
                match std::mem::replace(&mut self.envs[e].functions[i], Function::Read) {
                    Function::Made(t) => t,
                    _ => unreachable!("a function read once"),
                }
            }
            _ => {
                let w = self.var(v);
                self.tr.read(w)
            }
        }
    }

    /// The function at this place, written by now.
    fn made(&mut self, e: usize, i: usize) -> Option<&Term> {
        if let Function::Written(t, of) = self.envs[e].functions[i] {
            let back = std::mem::replace(&mut self.at, of);
            let t = self.term(t);
            self.at = back;
            self.envs[e].functions[i] = Function::Made(t);
        }
        match &self.envs[e].functions[i] {
            Function::Made(t) => Some(t),
            _ => None,
        }
    }

    /// Whether the call under way, or one it is written in, has a function not read so far.
    fn waiting(&mut self) -> bool {
        let mut e = self.at;
        while self.envs[e].waiting == 0 {
            let up = self.envs[e].up;
            if up == e {
                return false;
            }
            if self.envs[up].waiting == 0 {
                self.envs[e].up = self.envs[up].up;
            }
            e = self.envs[e].up;
        }
        true
    }

    /// What the body of `f` gives, whose call is the one under way.
    fn body(&mut self, f: &'f Inline, out: &mut Vec<Stmt>) -> Option<Term> {
        #[cfg(debug_assertions)]
        self.tr.inlines.expanded.borrow_mut().insert(Arc::as_ptr(&f.def) as usize);
        self.step(&f.code.body, out)
    }

    /// What `t` gives, `out` taking what it runs before.
    fn step(&mut self, t: &'f Term, out: &mut Vec<Stmt>) -> Option<Term> {
        if stack_low() {
            return on_new_stack(|| self.step(t, out));
        }
        match &t.kind {
            Kind::Block(ss, t) => {
                ss.iter().for_each(|s| self.stmt(s, out));
                t.as_ref().and_then(|t| self.step(t, out))
            }
            Kind::Call(c) if let Callee::Inline(s) = &c.callee => self.call(c, s, out),
            _ => Some(self.term(t)),
        }
    }

    /// `t` with what it runs in it.
    fn closed(&mut self, t: &'f Term) -> Term {
        let mut out = Vec::new();
        let x = self.step(t, &mut out);
        close(out, x)
    }

    fn call(&mut self, c: &'f Call, s: &'f Site, out: &mut Vec<Stmt>) -> Option<Term> {
        let types = c.types.iter().map(|t| self.ty(t)).collect();
        let mut env = Env::new(&s.f, Cow::Owned(types), Cow::Owned(self.dicts(c)), self.at);
        let here = self.envs.len();
        for ((p, put), a) in s.f.code.params.iter().zip(&s.put).zip(&c.args) {
            env.waiting += usize::from(*put);
            env.places[*p as usize] = Some(match put {
                true => self.known(a).unwrap_or_else(|f| env.function(here, Function::Written(f, self.at))),
                false => {
                    let t = self.term(a);
                    Place::Var(self.tr.hold(t, out))
                }
            });
        }
        self.envs.push(env);
        let back = std::mem::replace(&mut self.at, here);
        let x = self.body(&s.f, out);
        self.at = back;
        self.envs.pop();
        x
    }

    /// The place of the variable that `t`, an argument put, gives, or the function it writes.
    fn known(&mut self, mut t: &'f Term) -> Result<Place, &'f Term> {
        loop {
            t = match &t.kind {
                Kind::Var(v) => return Ok(self.place(*v).unwrap_or_else(|| Place::Var(self.var(*v)))),
                Kind::Call(c) if let Callee::Inline(s) = &c.callee && let Given::Param(p) = s.f.gives => &c.args[p as usize],
                _ => return Err(t),
            }
        }
    }

    fn term(&mut self, t: &'f Term) -> Term {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        let mut named = None;
        let kind = match &t.kind {
            Kind::Var(v) => return self.read(*v),
            Kind::Global(i) => Kind::Global(*i),
            Kind::Lit(l) => Kind::Lit(l.clone()),
            Kind::Block(..) => return self.closed(t),
            Kind::Call(c) if matches!(c.callee, Callee::Inline(_)) => return self.closed(t),
            Kind::Call(c) => Kind::Call(Box::new(Call {
                callee: c.callee.clone(),
                types: c.types.iter().map(|t| self.ty(t)).collect(),
                dicts: if c.dicts.is_empty() { c.dicts.clone() } else { self.dicts(c).into() },
                args: self.terms(&c.args),
            })),
            Kind::Apply(f, args) => Kind::Apply(Box::new(self.term(f)), self.terms(args)),
            Kind::Fn(f) => {
                let (node, of) = match f.of {
                    Some(v) => {
                        let (from, node, of) = self.held(v);
                        named = from;
                        (node, of)
                    }
                    None => (f.node.filter(|_| !self.waiting()), None),
                };
                let params = f.params.iter().map(|p| self.var(*p)).collect();
                Kind::Fn(Box::new(Fn { holds: f.holds, uses: Uses::default(), params, body: self.term(&f.body), node, of }))
            }
            Kind::Tuple(ts) => Kind::Tuple(self.terms(ts)),
            Kind::Case(c) => Kind::Case(Box::new(Case {
                of: self.term(&c.of),
                arms: c.arms.iter().map(|a| Arm { shape: a.shape.clone(), bind: a.bind.map(|v| self.var(v)), body: self.term(&a.body) }).collect(),
                known: c.known,
            })),
            Kind::Scope(t) => Kind::Scope(Box::new(self.term(t))),
            Kind::Later(_) => unreachable!("a function written"),
        };
        let from = named.or_else(|| t.from.map(|n| self.tr.node(&self.envs[self.at].code.nodes[n as usize])));
        Term { kind, ty: self.ty(&t.ty), from }
    }

    /// The function the variable `v` holds: the node it is written as and the number of that, or the
    /// variable of the call.
    fn held(&mut self, v: VarId) -> (Option<u32>, Option<u64>, Option<VarId>) {
        match self.place(v) {
            Some(Place::Fn(e, i)) => match self.made(e, i) {
                Some(Term { kind: Kind::Fn(f), from, .. }) => (*from, f.node, f.of),
                _ => (None, None, None),
            },
            _ => (None, None, Some(self.var(v))),
        }
    }

    fn terms(&mut self, ts: &'f [Term]) -> Vec<Term> {
        ts.iter().map(|t| self.term(t)).collect()
    }

    fn stmt(&mut self, s: &'f Stmt, out: &mut Vec<Stmt>) {
        let s = match s {
            Stmt::Let(v, t) => {
                let t = self.bound(t, out);
                Stmt::Let(self.var(*v), t)
            }
            Stmt::Global(i, t) => Stmt::Global(*i, self.bound(t, out)),
            Stmt::Unpack(vs, t) => {
                let t = self.bound(t, out);
                Stmt::Unpack(vs.iter().map(|v| v.map(|v| self.var(v))).collect(), t)
            }
            Stmt::Do(t) => match self.step(t, out) {
                Some(t) if !matches!(t.kind, Kind::Var(_) | Kind::Lit(_)) => Stmt::Do(t),
                _ => return,
            },
        };
        out.push(s);
    }

    fn bound(&mut self, t: &'f Term, out: &mut Vec<Stmt>) -> Term {
        self.step(t, out).expect("a value bound")
    }
}

/// Adds to `found` what is in `t`, which is there `times` times once the calls are expanded;
/// `copied` as in `Reads`.
fn count(t: &mut Term, copied: bool, times: usize, found: &mut Found) {
    if stack_low() {
        return on_new_stack(|| count(t, copied, times, found));
    }
    match &mut t.kind {
        Kind::Var(v) => {
            if let Some(r) = found.reads.get_mut(*v as usize) {
                (r.times, r.copied) = (r.times.saturating_add(times), r.copied || copied);
            }
        }
        Kind::Call(c) if matches!(c.callee, Callee::Inline(_)) => {
            let Call { callee: Callee::Inline(s), args, .. } = &mut **c else { unreachable!("matched above") };
            found.lets |= s.f.lets || s.put.contains(&false);
            for ((a, put), r) in args.iter_mut().zip(&s.put).zip(&s.f.reads) {
                match put {
                    true if r.times == 0 => {}
                    true => count(a, copied || r.copied, times.saturating_mul(r.times), found),
                    false => count(a, copied, times, found),
                }
            }
        }
        k => {
            found.lets |= matches!(k, Kind::Block(ss, _) if ss.iter().any(|s| matches!(s, Stmt::Let(..) | Stmt::Unpack(..))));
            let copied = copied || matches!(k, Kind::Fn(f) if f.holds == Holds::Copies);
            parts(k, &mut |t| count(t, copied, times, found));
        }
    }
}

/// Whether `t` binds a variable for what is after it.
fn binds(t: &mut Term) -> bool {
    let mut found = Found { reads: Vec::new(), lets: false };
    count(t, false, 1, &mut found);
    found.lets
}
