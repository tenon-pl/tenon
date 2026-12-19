//! Lowering of a checked program: the functions it calls, each made from its core (`body`), the
//! implementations its dictionaries name and its global variables, numbered; kept with the program,
//! so that later items and calls from a host find what is lowered. And what the IR tells a backend
//! of the registered libraries.

use super::mono::{InstId, InstKey, Insts, Polys};
use super::*;
use crate::error::Error;
use crate::hash::FastMap;
use crate::host::builtins::{BuiltinRef, Impl};
use crate::sema::ast::{self, Cell};
use crate::sema::core;
use crate::sema::defs::Def;
use crate::sema::program::Compiled;
use crate::types::traits::{Core, Method};
use std::sync::Arc;

type R<T> = Result<T, CheckError>;
use crate::error::CheckError;

/// The variables past this one are free: a type nothing tells, which `mono` makes `Nothing`.
pub(super) const FREE: u32 = 1 << 20;

/// Lowers the checked program `c`: its top level and every function it may call, polymorphic.
pub fn lower(c: &Compiled) -> Result<Program, Error> {
    crate::types::traits::read_all().map_err(CheckError::error)?;
    let mut st = State::new(c);
    st.all_globals(c);
    let (st, r) = lower_main(c, st);
    r.map_err(CheckError::error)?;
    let names = st.names.clone();
    names.enter(|| Lowering { c, st, inlines: Default::default() }.all()).map_err(CheckError::error)
}

/// `c` lowered, with the functions of the full names `exports`, and made monomorphic: each
/// function that is reached, of the top level or of a function without type variables, once
/// for each list of types it is called with; a type no code tells made `Nothing`.
pub(super) fn mono_with(c: &Compiled, exports: &[&str]) -> Result<Program, Error> {
    crate::types::traits::read_all().map_err(CheckError::error)?;
    let mut st = State::new(c);
    st.all_globals(c);
    let names = st.names.clone();
    names.enter(|| Lowering { c, st, inlines: Default::default() }.mono(exports)).map_err(CheckError::error)
}

/// What lowering a program has made so far: the functions lowered, those named and not lowered
/// yet, and the numbers given to implementations, globals and function arguments, which later
/// lowering of the program keeps (`Compiled::lower_def`).
pub(crate) struct State {
    fns: Vec<Option<FnDef>>,
    /// The definition and name of each function, by `FnId`.
    named: Vec<(Arc<Def>, Sym)>,
    ids: FastMap<usize, FnId>,
    pending: Vec<FnId>,
    impls: Vec<ImplInfo>,
    impl_ids: FastMap<usize, ImplId>,
    globals: Vec<Global>,
    global_ids: FastMap<usize, GlobalId>,
    keys: FastMap<u64, u32>,
    /// The number `Fun::id` takes for each key, by key.
    serials: Vec<u64>,
    callees: FastMap<usize, Callee>,
    pub(super) names: Arc<text::Names>,
    main: Option<FnDef>,
    /// The position in `vars` of each global, by `GlobalId`.
    global_vars: Vec<usize>,
    /// The implementation of each `ImplId`, and the traits dictionaries name, by full name.
    impl_defs: Vec<Arc<crate::types::traits::ImplDef>>,
    traits: FastMap<Full, Arc<crate::types::traits::Trait>>,
    /// The instances reserved and made so far, and the top level made monomorphic.
    insts: super::mono::Insts,
    main_inst: Option<FnDef>,
}

impl State {
    pub(crate) fn new(c: &Compiled) -> State {
        State {
            fns: Vec::new(),
            named: Vec::new(),
            ids: FastMap::default(),
            pending: Vec::new(),
            impls: Vec::new(),
            impl_ids: FastMap::default(),
            globals: Vec::new(),
            global_ids: FastMap::default(),
            keys: FastMap::default(),
            serials: Vec::new(),
            callees: FastMap::default(),
            names: text::Names::new(c.globals.clone()),
            main: None,
            global_vars: Vec::new(),
            impl_defs: Vec::new(),
            traits: FastMap::default(),
            insts: Default::default(),
            main_inst: None,
        }
    }

    /// Numbers every global variable of `c` in order, as a program lowered whole has them.
    fn all_globals(&mut self, c: &Compiled) {
        let names = self.names.clone();
        names.enter(|| c.globals.vars.iter().for_each(|&i| {
            self.global(i);
        }));
    }

    fn global(&mut self, i: usize) -> GlobalId {
        if let Some(g) = self.global_ids.get(&i) {
            return *g;
        }
        let id = self.globals.len() as GlobalId;
        let ty = crate::interp::vars::type_of(i).unwrap_or(Ty::Nothing);
        let v = crate::interp::vars::var(i);
        self.globals.push(Global { name: v.full(), ty });
        self.global_ids.insert(i, id);
        self.global_vars.push(i);
        id
    }

    /// The position in `vars` of the global `g`.
    pub(crate) fn global_var(&self, g: GlobalId) -> usize {
        self.global_vars[g as usize]
    }

    /// The implementation `i` stands for.
    pub(crate) fn impl_def(&self, i: ImplId) -> &Arc<crate::types::traits::ImplDef> {
        &self.impl_defs[i as usize]
    }

    /// The number `Fun::id` gives for the key `k` of an `IdRule`, before `fun::Ids::of`.
    pub(crate) fn serial(&self, k: u32) -> u64 {
        self.serials[k as usize]
    }

    /// The trait of the full name `tr` a dictionary names.
    pub(crate) fn trait_named(&self, tr: Full) -> Option<&Arc<crate::types::traits::Trait>> {
        self.traits.get(&tr)
    }
}

/// Lowers the top level of `c` into `st` where it is not lowered yet.
fn lower_main(c: &Compiled, st: State) -> (State, R<()>) {
    let names = st.names.clone();
    let mut lw = Lowering { c, st, inlines: Default::default() };
    let r = names.enter(|| match lw.st.main {
        Some(_) => Ok(()),
        None => lw.main().map(|m| lw.st.main = Some(m)),
    });
    (lw.st, r)
}

/// Lowers into `st` the function a call of `d` runs where it is not lowered yet, and gives its
/// number.
fn lower_def(c: &Compiled, st: State, d: &Arc<Def>) -> (State, R<FnId>) {
    if let Some(&f) = st.ids.get(&(Arc::as_ptr(d) as usize))
        && st.fns[f as usize].is_some()
    {
        return (st, Ok(f));
    }
    let names = st.names.clone();
    let mut lw = Lowering { c, st, inlines: Default::default() };
    let r = names.enter(|| {
        let f = lw.fn_of(d);
        lw.function(f).map(|()| f)
    });
    (lw.st, r)
}

pub(super) struct Lowering<'c> {
    pub(super) c: &'c Compiled,
    pub(super) st: State,
    inlines: core::Inlines,
}

/// What lowering a program has made so far, kept with it; a copy of the program starts afresh.
#[derive(Default)]
pub(crate) struct Lowered(std::sync::Mutex<Option<State>>);

impl Clone for Lowered {
    fn clone(&self) -> Lowered {
        Lowered::default()
    }
}

impl PartialEq for Lowered {
    fn eq(&self, _: &Lowered) -> bool {
        true
    }
}

impl std::fmt::Debug for Lowered {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Lowered")
    }
}

impl Compiled {
    /// Lowers the function a call of `d` runs where it is not lowered yet, and gives its number.
    pub(crate) fn lower_def(&self, d: &Arc<Def>) -> Result<FnId, Error> {
        self.lowering(|c, st| lower_def(c, st, d))
    }

    /// What lowering has made so far, kept, writes the names of the program as they are now.
    pub(crate) fn lowered_names_now(&self) {
        if let Some(st) = self.lowered.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            st.names = text::Names::new(self.globals.clone());
        }
    }

    fn lowering<T>(&self, f: impl FnOnce(&Compiled, State) -> (State, R<T>)) -> Result<T, Error> {
        let mut held = self.lowered.0.lock().unwrap_or_else(|e| e.into_inner());
        let st = held.take().unwrap_or_else(|| State::new(self));
        let (st, r) = f(self, st);
        *held = Some(st);
        r.map_err(CheckError::error)
    }
}

impl Compiled {
    /// `f` on the lowering of the program as far as it has gone.
    fn with_lowering<T>(&self, f: impl FnOnce(&mut Lowering) -> R<T>) -> Result<T, Error> {
        let mut held = self.lowered.0.lock().unwrap_or_else(|e| e.into_inner());
        let st = held.take().unwrap_or_else(|| State::new(self));
        let names = st.names.clone();
        let mut lw = Lowering { c: self, st, inlines: Default::default() };
        let r = names.enter(|| f(&mut lw));
        *held = Some(lw.st);
        r.map_err(CheckError::error)
    }

    /// `k` on the function of the top-level steps from `from` on, after steps that left
    /// `before` (`Lowering::items`), made monomorphic, then on it as lowered, and what lowering
    /// has made so far; with what those steps leave.
    pub(crate) fn with_items<T>(&self, from: usize, before: &[Left], k: impl FnOnce(&FnDef, &FnDef, &State) -> T) -> Result<(T, Vec<Left>), Error> {
        self.with_lowering(|lw| {
            let (fd, after) = lw.items(from, before)?;
            Ok((lw.with_made(&fd, k)?, after))
        })
    }

    /// `k` on a function without parameters whose value is the function value of the function
    /// `d` whose one parameter is its last, as an argument naming it is, made monomorphic, then
    /// on it as lowered, and what lowering has made so far.
    pub(crate) fn with_value_of<T>(&self, d: &Arc<Def>, k: impl FnOnce(&FnDef, &FnDef, &State) -> T) -> Result<T, Error> {
        self.with_lowering(|lw| {
            let fd = lw.value_of(d)?;
            lw.with_made(&fd, k)
        })
    }

    /// `k` on the instance, reserved where it is new, of the method `m`, a `def`, of the
    /// implementation of the dictionary `d`, for the types and dictionaries `d` gives, and what
    /// lowering has made so far.
    pub(crate) fn with_method_instance<T>(&self, d: &crate::types::traits::Dict, m: usize, k: impl FnOnce(InstId, &State) -> T) -> Result<T, Error> {
        self.with_lowering(|lw| {
            let DictExpr::Impl { imp, ref subs, .. } = lw.dict(d) else { return Err(format!("the method {m} of a tuple's dictionary is no def").into()) };
            let MethodImpl::Def { f, dicts } = &lw.st.impls[imp as usize].methods[m] else { return Err(format!("the method {m} of implementation {imp} is no def").into()) };
            let (f, ds) = (*f, dicts.iter().map(|x| super::mono::put_dicts(x, subs)).collect());
            let id = lw.with_insts(|ms, lw| ms.reserve(lw, f, d.method_types(m), ds))?;
            Ok(k(id, &lw.st))
        })
    }
}

impl State {
    /// The definition the function `f` is made of.
    pub(crate) fn def_of(&self, f: FnId) -> &Arc<Def> {
        &self.named[f as usize].0
    }

    /// The function the instance `id` is made of, and the types and dictionaries it is made for.
    pub(crate) fn inst_key(&self, id: InstId) -> Option<(FnId, &Arc<InstKey>)> {
        self.insts.key(id)
    }
}

impl Polys for Lowering<'_> {
    fn ready(&mut self, f: FnId) -> R<()> {
        self.function(f)
    }

    fn poly(&self, f: FnId) -> &FnDef {
        self.st.fns[f as usize].as_ref().expect("a function lowered")
    }

    fn name(&self, f: FnId) -> Sym {
        self.st.named[f as usize].1
    }

    fn written(&self, f: FnId) -> Option<crate::parse::source::Written> {
        self.st.named[f as usize].0.at.clone()
    }

    fn impls(&self) -> &[ImplInfo] {
        &self.st.impls
    }

    fn literal_ty(&self, i: LitId) -> Ty {
        self.c.globals.literals[i as usize].ty.clone()
    }

    /// A function without type variables or constraints has one instance; its body moves there,
    /// the rest kept for what reads its signature and locals.
    fn take(&mut self, f: FnId) -> Option<FnDef> {
        let fd = self.st.fns[f as usize].as_mut().filter(|fd| fd.vars == 0 && fd.dicts.is_empty())?;
        let body = std::mem::take(&mut fd.body);
        Some(FnDef { body, ..fd.clone() })
    }

    fn impl_def(&self, i: ImplId) -> &Arc<crate::types::traits::ImplDef> {
        self.st.impl_def(i)
    }

    fn lower_dict(&mut self, s: &crate::types::traits::DictSrc) -> DictExpr {
        self.dict_src(s)
    }
}

impl Compiled {
    /// `k` on the top level made monomorphic, lowered and made where it is not yet (the
    /// functions it calls reserved), then on it as lowered, and what lowering has made so far.
    pub(crate) fn with_main_instance<T>(&self, k: impl FnOnce(&FnDef, &FnDef, &State) -> T) -> Result<T, Error> {
        self.with_lowering(|lw| {
            if lw.st.main.is_none() {
                lw.st.main = Some(lw.main()?);
            }
            if lw.st.main_inst.is_none() {
                let main = lw.st.main.take().expect("the top level lowered");
                let made = lw.with_insts(|m, lw| m.make_main(lw, &main));
                lw.st.main = Some(main);
                lw.st.main_inst = Some(made?);
                #[cfg(debug_assertions)]
                lw.lint_made(lw.st.main_inst.as_ref().expect("the top level made"), None, true);
            }
            Ok(k(lw.st.main_inst.as_ref().expect("the top level made"), lw.st.main.as_ref().expect("the top level lowered"), &lw.st))
        })
    }

    /// The instance of the function `f` of `types` with `dicts`, reserved where it is new.
    pub(crate) fn reserve_instance(&self, f: FnId, types: Vec<Ty>, dicts: Vec<DictExpr>) -> Result<InstId, Error> {
        self.with_lowering(|lw| lw.with_insts(|m, lw| m.reserve(lw, f, types, dicts)))
    }

    /// `k` on the instance `id`, made where it is not yet (its function lowered where it is
    /// not, the functions it calls reserved), then on its function, and what lowering has made
    /// so far.
    pub(crate) fn with_instance<T>(&self, id: InstId, k: impl FnOnce(&FnDef, &FnDef, &State) -> T) -> Result<T, Error> {
        self.with_lowering(|lw| {
            #[cfg(debug_assertions)]
            let new = lw.st.insts.get(id).is_none();
            lw.with_insts(|m, lw| m.make(lw, id))?;
            #[cfg(debug_assertions)]
            if new {
                lw.lint_made(lw.st.insts.get(id).expect("an instance made"), Some(id), false);
            }
            let (f, _) = lw.st.insts.key(id).expect("an instance reserved");
            Ok(k(lw.st.insts.get(id).expect("an instance made"), lw.poly(f), &lw.st))
        })
    }
}

#[cfg(debug_assertions)]
impl Lowering<'_> {
    /// Checks `f`, an instance (`me`) or a top level just made, panicking on what `lint` finds.
    fn lint_made(&self, f: &FnDef, me: Option<InstId>, top: bool) {
        if let Err(e) = super::lint::function(self, f, me, top) {
            panic!("ir lint: {} {}: {e}", me.map_or("main".to_string(), |i| format!("f{i}")), f.name);
        }
    }
}

#[cfg(debug_assertions)]
impl super::lint::Env for Lowering<'_> {
    fn stage(&self) -> Stage {
        Stage::Mono
    }

    fn global(&self, g: GlobalId) -> Option<&Global> {
        self.st.globals.get(g as usize)
    }

    fn literal_ty(&self, i: LitId) -> Option<Ty> {
        self.c.globals.literals.get(i as usize).map(|l| l.ty.clone())
    }

    fn implementation(&self, i: ImplId) -> Option<&ImplInfo> {
        self.st.impls.get(i as usize)
    }

    /// The signature of the instance `f`: its function's as lowered, else as its definition
    /// declares, its types put in place.
    fn callee(&self, f: FnId) -> Option<super::lint::FnSig> {
        let (g, key) = self.st.insts.key(f)?;
        let d = &self.st.named[g as usize].0;
        let poly = match &self.st.fns[g as usize] {
            Some(fd) => super::lint::FnSig::of(fd),
            None => super::lint::FnSig {
                name: self.st.named[g as usize].1,
                params: d.params.iter().map(|p| p.ty.clone()).collect(),
                input: Some(d.in_ty().clone()).filter(|t| *t != Ty::Nothing),
                result: if d.sig.gives_nothing() { Ty::Nothing } else { d.sig.result.clone() },
                vars: d.sig.vars(),
                dicts: d.wheres.get().len(),
            },
        };
        let vars = poly.vars;
        let ty = |t: &Ty| t.map_vars(&mut |k| if k < vars { key.0.get(k as usize).cloned().unwrap_or(Ty::Nothing) } else { Ty::Nothing });
        Some(super::lint::FnSig { name: poly.name, params: poly.params.iter().map(ty).collect(), input: poly.input.as_ref().map(ty), result: ty(&poly.result), vars: 0, dicts: 0 })
    }

    fn same_function(&self, a: FnId, b: FnId) -> bool {
        self.st.insts.key(a).map(|k| k.0) == self.st.insts.key(b).map(|k| k.0)
    }
}

impl<'c> Lowering<'c> {
    /// The program of the top level, the functions of `exports` and every function they may
    /// call.
    fn all(mut self) -> R<Program> {
        self.exports(&[])?;
        self.program()
    }

    /// Names the functions of `exports` and lowers every function named so far.
    fn exports(&mut self, exports: &[&str]) -> R<()> {
        let c = self.c;
        for e in exports {
            let full = Full::find(e);
            let d = full.and_then(|f| c.defs.iter().find(|d| !d.inline && !d.method && d.is_full(f))).ok_or_else(|| format!("the program defines no function {e}"))?;
            self.fn_of(d);
        }
        while let Some(id) = self.st.pending.pop() {
            self.function(id)?;
        }
        Ok(())
    }

    /// The program of the top level, the functions of `exports` and every function they may
    /// call, made monomorphic: the top level first, then the functions without type variables
    /// in order, then what those reserve.
    fn mono(mut self, exports: &[&str]) -> R<Program> {
        self.st.main = Some(self.main()?);
        self.exports(exports)?;
        let value = self.value()?;
        let main = self.st.main.take().expect("the top level lowered");
        let made = self.with_insts(|m, lw| {
            let made = m.make_main(lw, &main)?;
            if let Some(Some(d)) = &value {
                m.need(lw, d, &made.result)?;
            }
            Ok(made)
        })?;
        let roots: Vec<FnId> = (0..self.st.fns.len() as FnId).filter(|&f| self.st.fns[f as usize].as_ref().is_some_and(|f| f.vars == 0 && f.dicts.is_empty())).collect();
        self.with_insts(|m, lw| {
            for f in roots {
                m.reserve(lw, f, Vec::new(), Vec::new())?;
            }
            m.drain(lw)
        })?;
        let mut impls = self.st.impls;
        self.st.insts.put_instances(&mut impls);
        Ok(Program {
            stage: Stage::Mono,
            globals: self.st.globals,
            impls,
            fns: self.st.insts.made(),
            main: made,
            value,
            literals: literals(self.c),
            names: self.st.names,
        })
    }

    /// The program of what is lowered, each function it names lowered.
    fn program(mut self) -> R<Program> {
        let main = self.st.main.take().ok_or("the top level is not lowered")?;
        let value = self.value()?;
        Ok(Program {
            stage: Stage::Poly,
            globals: self.st.globals,
            impls: self.st.impls,
            fns: self.st.fns.into_iter().map(|f| f.expect("every function lowered")).collect(),
            main,
            value,
            literals: literals(self.c),
            names: self.st.names,
        })
    }

    /// The dictionary that writes the program's value (`Program::value`), each function named
    /// so far lowered.
    fn value(&mut self) -> R<Option<Option<DictExpr>>> {
        let value = self.c.value_ty.get().filter(|t| *t != Ty::Nothing).map(|_| self.c.shows.dicts().map(|ds| self.dict_src(&ds.srcs[0])));
        while let Some(id) = self.st.pending.pop() {
            self.function(id)?;
        }
        Ok(value)
    }

    /// `k` on `fd`, a top level, made monomorphic, then on `fd`, and the state.
    fn with_made<T>(&mut self, fd: &FnDef, k: impl FnOnce(&FnDef, &FnDef, &State) -> T) -> R<T> {
        let made = self.with_insts(|m, lw| m.make_main(lw, fd))?;
        #[cfg(debug_assertions)]
        self.lint_made(&made, None, true);
        Ok(k(&made, fd, &self.st))
    }

    /// `f` on the instances so far, with this lowering as what they are made of.
    fn with_insts<T>(&mut self, f: impl FnOnce(&mut Insts, &mut Lowering) -> R<T>) -> R<T> {
        let mut m = std::mem::take(&mut self.st.insts);
        let r = f(&mut m, self);
        self.st.insts = m;
        r
    }

    /// Lowers the function `f` where it is not lowered yet.
    fn function(&mut self, f: FnId) -> R<()> {
        if self.st.fns[f as usize].is_some() {
            return Ok(());
        }
        let (d, name) = self.st.named[f as usize].clone();
        let code = core::def(&self.c.defs, &d, &self.inlines)?;
        let mut made = super::body::def(self, &d, name, &code)?;
        self.mark_takes(&mut made);
        self.st.fns[f as usize] = Some(made);
        Ok(())
    }

    fn main(&mut self) -> R<FnDef> {
        let t = core::tops(self.c, 0, &[], &self.inlines)?;
        let mut main = super::body::tops(self, &t, false)?.0;
        self.mark_takes(&mut main);
        Ok(main)
    }

    /// The top-level steps from `from` on, after steps that left `before` in their sequences: a
    /// function whose parameters are, sequence by sequence, the value the steps before gave and
    /// their local variables, as `before` lists them, and whose value is the tuple of the same
    /// after its steps, as the `Left` it gives lists them.
    fn items(&mut self, from: usize, before: &[Left]) -> R<(FnDef, Vec<Left>)> {
        let t = core::tops(self.c, from, before, &self.inlines)?;
        let (mut items, left) = super::body::tops(self, &t, true)?;
        self.mark_takes(&mut items);
        Ok((items, left))
    }

    /// Marks the global reads of `f` taken out of their variable (`take::mark`).
    fn mark_takes(&self, f: &mut FnDef) {
        super::take::mark(f, &|g| crate::sema::core::reads::may_read(&self.c.defs, self.st.def_of(g)));
    }

    /// The function value of the function `d` whose one parameter is its last, as an argument
    /// naming it is.
    fn value_of(&mut self, d: &Arc<Def>) -> R<FnDef> {
        let code = core::value_of(&self.c.defs, d, &self.inlines)?;
        let id = IdRule::Fixed(self.key(self.target(d).serial.0));
        super::body::value_of(self, &code, id).map_err(CheckError::from)
    }
}

/// Adds to `bound` the locals the statements `ss` bind for those after them: not the ones bound
/// only in a branch or an argument.
pub(super) fn bound_in(ss: &[Stmt], bound: &mut rustc_hash::FxHashSet<LocalId>) {
    for s in ss {
        match &s.kind {
            StmtKind::Let(l, r) => {
                if let Rhs::Scope(b) = r {
                    bound_in(&b.stmts, bound);
                }
                bound.insert(*l);
            }
            StmtKind::Unpack(ls, _) => bound.extend(ls.iter().flatten()),
            _ => {}
        }
    }
}

impl<'c> Lowering<'c> {
    pub(super) fn global(&mut self, i: usize) -> GlobalId {
        self.st.global(i)
    }

    /// The definition a call of `d` runs: the one at its place where it is late bound.
    fn target(&self, d: &Arc<Def>) -> Arc<Def> {
        match d.slot.filter(|_| d.late()).and_then(|i| self.c.defs.get(i)) {
            Some(l) if l.name == d.name && l.module == d.module => l.clone(),
            _ => d.clone(),
        }
    }

    pub(super) fn fn_of(&mut self, d: &Arc<Def>) -> FnId {
        let key = Arc::as_ptr(d) as usize;
        if let Some(f) = self.st.ids.get(&key) {
            return *f;
        }
        let name = match d.slot {
            Some(_) => Sym::of_fmt(format_args!("{}.{}", d.module, d.name.as_str())),
            None => Sym::of_fmt(format_args!("{}.{} (role)", d.module, d.name.as_str())),
        };
        self.fn_named(d, name)
    }

    /// `fn_of`, the function named `name` where it is new.
    fn fn_named(&mut self, d: &Arc<Def>, name: Sym) -> FnId {
        let key = Arc::as_ptr(d) as usize;
        if let Some(f) = self.st.ids.get(&key) {
            return *f;
        }
        let id = self.st.fns.len() as FnId;
        self.st.fns.push(None);
        self.st.named.push((d.clone(), name));
        self.st.ids.insert(key, id);
        self.st.pending.push(id);
        id
    }

    /// What a call of the built-in `b` runs, made once per built-in.
    pub(super) fn callee(&mut self, b: &crate::host::builtins::Builtin) -> Callee {
        self.st.callees.entry(std::ptr::from_ref(b) as usize).or_insert_with(|| callee(b)).clone()
    }

    pub(super) fn key(&mut self, serial: u64) -> u32 {
        let n = self.st.keys.len() as u32;
        let k = *self.st.keys.entry(serial).or_insert(n);
        if k == n {
            self.st.serials.push(serial);
        }
        k
    }

    fn impl_id(&mut self, imp: &Arc<crate::types::traits::ImplDef>) -> ImplId {
        let k = Arc::as_ptr(imp) as usize;
        if let Some(i) = self.st.impl_ids.get(&k) {
            return *i;
        }
        let id = self.st.impls.len() as ImplId;
        let tr = imp.tr.full_name();
        self.st.impls.push(ImplInfo { tr, head: imp.head.clone(), module: imp.module, methods: Vec::new() });
        self.st.impl_defs.push(imp.clone());
        self.st.traits.entry(tr).or_insert_with(|| imp.tr.clone());
        self.st.impl_ids.insert(k, id);
        let mut methods = Vec::with_capacity(imp.methods().len());
        for m in imp.methods() {
            methods.push(match m {
                Method::Def { def, cell, .. } => {
                    let name = Sym::of_fmt(format_args!("({tr} {}).{}", super::dump::ty_text(&imp.head), def.name.as_str()));
                    let f = self.fn_named(def, name);
                    MethodImpl::Def { f, dicts: self.dicts(cell) }
                }
                Method::Extern { sig, .. } => MethodImpl::Extern(sig.full_name()),
                Method::Derived { tags, recipes } => {
                    for r in recipes.get().into_iter().flat_map(|r| r.iter()).flatten() {
                        self.dict_src(r);
                    }
                    MethodImpl::Derived(tags.iter().map(|t| t.fields.clone()).collect())
                }
            });
        }
        self.st.impls[id as usize].methods = methods;
        id
    }

    fn dict(&mut self, d: &crate::types::traits::Dict) -> DictExpr {
        self.dict_in(d, &mut FastMap::default())
    }

    /// `dict`, `made` those made before, by the places of what gives them.
    fn dict_in(&mut self, d: &crate::types::traits::Dict, made: &mut FastMap<usize, DictExpr>) -> DictExpr {
        let (t, imp, subs) = d.parts();
        let at = std::ptr::from_ref(t) as usize;
        if let Some(d) = made.get(&at).filter(|_| !subs.is_empty()) {
            return d.clone();
        }
        crate::types::traits::walked();
        let made_of = match subs.is_empty() {
            true => super::Dicts::default(),
            false => crate::interp::eval::deep(|| subs.iter().map(|s| self.dict_in(s, made)).collect()),
        };
        let d = self.dict_of(t, imp, made_of);
        if !subs.is_empty() {
            made.insert(at, d.clone());
        }
        d
    }

    fn dict_of(&mut self, t: &Arc<crate::types::traits::Trait>, imp: Option<Arc<crate::types::traits::ImplDef>>, subs: super::Dicts) -> DictExpr {
        let tr = t.full_name();
        self.st.traits.entry(tr).or_insert_with(|| t.clone());
        match imp {
            Some(i) => DictExpr::Impl { tr, imp: self.impl_id(&i), subs },
            None => DictExpr::Tuple { tr, subs },
        }
    }

    pub(super) fn dict_src(&mut self, s: &crate::types::traits::DictSrc) -> DictExpr {
        self.dict_src_in(s, &mut FastMap::default())
    }

    fn dict_src_in(&mut self, s: &crate::types::traits::DictSrc, made: &mut FastMap<usize, DictExpr>) -> DictExpr {
        use crate::types::traits::DictSrc;
        match s {
            DictSrc::Built(d) => self.dict_in(d, made),
            DictSrc::Slot(k) => DictExpr::Param(*k),
            DictSrc::Impl(m) => crate::interp::eval::deep(|| {
                m.mapped(made, |made| {
                    crate::types::traits::walked();
                    let subs = m.subs.iter().map(|s| self.dict_src_in(s, made)).collect();
                    self.dict_of(&m.tr, m.imp.imp(), subs)
                })
            }),
        }
    }

    fn dicts(&mut self, cell: &Cell) -> Vec<DictExpr> {
        match cell.dicts() {
            Some(ds) => ds.srcs.iter().map(|s| self.dict_src(s)).collect(),
            None => Vec::new(),
        }
    }
}


/// The full name of the built-in `b`; its name alone for one of no module (a `case`).
fn full_name(b: &crate::host::builtins::Builtin) -> Full {
    Full::new(b.module, b.name)
}

/// The Rust type the `foreign` item of the foreign type of `t` declares (`crate::` the crate
/// that registers it), each of its parameters replaced by the Rust type of the same place in
/// `args` (`std::collections::BTreeSet<$a>` with `u64` is `std::collections::BTreeSet<u64>`).
pub fn foreign_path(t: &Ty, args: &[String]) -> Option<String> {
    let Ty::Foreign(e, _) = t else { return None };
    let path = crate::host::registry::installed().paths().foreign(e.full())?;
    let params = &e.ty().params;
    if params.len() != args.len() {
        return None;
    }
    Some(with_args(path, params, args))
}

/// The Rust path `path` with each word it marks `$NAME` replaced by the argument of the
/// parameter `NAME` in `args`; the rest is Rust text.
fn with_args(path: &str, params: &[Sym], args: &[String]) -> String {
    let mut parts = path.split('$');
    let mut out = parts.next().unwrap_or_default().to_string();
    for (part, name) in parts.zip(crate::parse::lexer::marked(path)) {
        match params.iter().position(|p| p == name) {
            Some(k) => out.push_str(&args[k]),
            None => out.push_str(name),
        }
        out.push_str(&part[name.len()..]);
    }
    out
}

/// The `extern` items of the registered source of `module`, the methods of its implementations
/// too, each with its full name and the Rust path it declares: what code registering the
/// library in process is written for.
pub fn module_externs(module: Sym) -> Vec<(Full, &'static crate::types::Sig, Option<Sym>)> {
    let reg = crate::host::registry::installed();
    let items = reg.builtins().iter().filter(|b| b.module == module).map(|b| &b.sig);
    let methods = crate::types::traits::method_sigs_of(module);
    items.chain(methods).map(|s| (s.full_name(), s, extern_path(s.full_name()))).collect()
}

/// A foreign type as a registered source declares it.
pub struct DeclaredType {
    pub name: Sym,
    pub carrier: crate::host::rep::Carrier,
    /// Whether it is `@clone`.
    pub cloned: bool,
    /// Its type parameters.
    pub params: &'static [Sym],
    /// The Rust path it declares.
    pub path: Option<&'static str>,
}

/// The foreign type of full name `full`, of a registered source.
pub fn declared_type(full: Full) -> Option<DeclaredType> {
    module_types(full.module).into_iter().find(|t| t.name == full.name)
}

/// The foreign types the registered source of `module` declares.
pub fn module_types(module: Sym) -> Vec<DeclaredType> {
    let paths = crate::host::registry::installed().paths();
    crate::types::foreign_types().iter().filter(|t| t.module == module).map(|t| DeclaredType { name: t.name, carrier: t.carrier, cloned: t.cloned, params: &t.params, path: paths.foreign(Full::new(t.module, t.name)) }).collect()
}

/// Whether compiled code holds the values of the foreign type `t` in an `Rc`: carried as `obj`
/// and not declared `@clone`.
pub fn in_rc(t: &Ty) -> bool {
    matches!(t, Ty::Foreign(e, _) if e.ty().carrier == crate::host::rep::Carrier::Obj && !e.ty().cloned)
}

/// Whether a host function's argument of type `t` is given through `rt::Given`: a type held in
/// an `Rc` (`in_rc`), an option of one, or a foreign type with such a type argument.
pub fn holds_rc(t: &Ty) -> bool {
    in_rc(t) || t.opt_of().is_some_and(in_rc) || matches!(t, Ty::Foreign(_, xs) if xs.iter().any(in_rc))
}

/// The Rust path the `extern` item of full name `full` declares, a method of an implementation
/// too.
pub fn extern_path(full: Full) -> Option<Sym> {
    crate::host::registry::installed().paths().named(full)
}

/// The registered trait of full name `full`.
fn registered_trait(full: Full) -> Option<&'static Arc<crate::types::traits::Trait>> {
    crate::types::traits::registered().iter().find(|t| t.full_name() == full)
}

/// Whether every method of the registered trait of full name `full` is `@pure`.
pub(crate) fn pure_trait(full: Full) -> bool {
    registered_trait(full).is_some_and(|t| t.methods.iter().all(|m| m.sig.pure))
}

/// The Rust trait the registered trait of full name `full` declares (`@rust PATH`), with each
/// method's Rust name and its parameter and result types in the trait's variable 0.
pub fn rust_trait(full: Full) -> Option<RustTrait> {
    let t = registered_trait(full)?;
    let r = t.rust.as_ref()?;
    let methods = t.methods.iter().zip(&r.methods).map(|(b, name)| RustMethod { name: *name, params: b.sig.params.iter().chain(&b.sig.last).map(|p| p.ty.clone()).collect(), result: b.sig.result.clone() });
    Some(RustTrait { path: r.path, methods: methods.collect() })
}

fn role(t: &crate::types::traits::Trait) -> Option<Role> {
    Some(match t.core? {
        Core::Eq => Role::Eq,
        Core::Ord => Role::Ord,
        Core::Show => Role::Show,
    })
}

/// The role of the registered trait of full name `full`.
pub fn role_of(full: Full) -> Option<Role> {
    role(registered_trait(full)?)
}

/// The full name of the registered trait of the role `r`.
pub fn role_trait(r: Role) -> Option<Full> {
    crate::types::traits::registered().iter().find(|t| role(t) == Some(r)).map(|t| t.full_name())
}

/// The declaration of the `extern` method of an implementation of full name `full`.
pub fn extern_decl(full: Full) -> Option<&'static crate::types::Sig> {
    crate::types::traits::method_sig(full)
}

/// The `extern` methods of the implementations of the trait of full name `full` the sources
/// read: each one's full name and the type of its first parameter, or its result where it has
/// none, the implementation's head in its letters; only those of its method at place `m`.
pub fn extern_methods(full: Full, m: usize) -> Vec<(Full, Ty)> {
    let Some(t) = registered_trait(full) else { return Vec::new() };
    let Some(name) = t.methods.get(m).map(|b| b.name) else { return Vec::new() };
    let of = |s: &crate::types::Sig| s.name.rsplit_once(").").is_some_and(|(_, n)| name == n);
    crate::types::traits::extern_methods_of(&t.name).into_iter().filter(|s| of(s)).map(|s| (s.full_name(), s.params.first().or(s.last.as_ref()).map_or(&s.result, |p| &p.ty).clone())).collect()
}

/// An implementation a source writes `@structural`.
pub struct StructuralImpl {
    /// The role of its trait.
    pub role: Role,
    /// The full name of its `extern` method.
    pub method: Full,
    /// The type it is for, in its letters.
    pub head: Ty,
    pub unstructural: Option<Unstructural>,
}

/// What an implementation for a sum type written `@structural` carries that has no structural
/// implementation of its trait.
pub struct Unstructural {
    pub tag: Sym,
    /// The type `tag` carries, as `ty_text` writes it.
    pub ty: String,
    /// A type parameter in it that the implementation's `where` does not constrain by the trait.
    pub letter: Option<Sym>,
}

/// `Program::structural_impls` of the program whose names the parse under way has.
pub(super) fn structural_impls() -> Vec<StructuralImpl> {
    let marked: Vec<_> = crate::parse::names::with(|s| s.impls.iter().filter(|i| i.marked()).cloned().collect());
    let mut out = Vec::new();
    for i in marked {
        let ([Method::Extern { sig, .. }], Some(role)) = (i.methods(), role(&i.tr)) else { continue };
        let unstructural = i.carries_unstructural().map(|(tag, t)| {
            let met: Vec<u32> = i.context().iter().filter(|(_, c)| *c == i.tr).map(|(k, _)| *k).collect();
            let mut letter = None;
            t.map_vars(&mut |k| {
                if letter.is_none() && !met.contains(&k) {
                    letter = i.letters.get(k as usize).copied();
                }
                Ty::Var(k)
            });
            Unstructural { tag, ty: super::dump::ty_text_in(&t, &i.letters), letter }
        });
        out.push(StructuralImpl { role, method: sig.full_name(), head: i.head.clone(), unstructural });
    }
    out
}

/// The `@rust Option` type definition; `None` where no installed source declares one.
pub fn opt_def() -> Option<Full> {
    crate::types::sums::rust_option().map(|p| p.alias)
}

/// The tags of the `@rust Option` alias, in order, each with whether it carries a value;
/// `None` where no installed source declares one.
pub fn opt_tags() -> Option<[(Sym, bool); 2]> {
    let p = crate::types::sums::rust_option()?;
    let (v, e) = ((p.value, true), (p.empty, false));
    Some(match p.value_at {
        0 => [v, e],
        _ => [e, v],
    })
}

/// The parameters and result of the typed host function the `extern` method of an implementation
/// of full name `full` runs, where the process has one.
pub fn extern_sig(full: Full) -> Option<HostSig> {
    match crate::host::registry::installed().code(full)? {
        Impl::Native(f) => f.typed().map(host_sig),
        _ => None,
    }
}

fn host_sig(t: &crate::host::builtins::Typed) -> HostSig {
    HostSig {
        params: t.params.iter().enumerate().map(|(i, s)| HostParam { shape: s.clone(), borrowed: i < 32 && t.borrowed >> i & 1 != 0, takes: i < 32 && t.takes >> i & 1 != 0 }).collect(),
        result: t.result.clone(),
        fallible: t.fallible,
        takes_cx: t.takes_cx,
    }
}

/// What a call of the built-in `b` runs.
pub fn callee(b: &crate::host::builtins::Builtin) -> Callee {
    let kind = match &b.imp {
        Impl::Declared => ImplKind::Declared,
        Impl::Native(f) => ImplKind::Native { constrained: b.constrained, tail: f.choose().is_some() },
        _ => ImplKind::Native { constrained: b.constrained, tail: false },
    };
    let host = match b.typed() {
        Some(t) => Some(HostFn {
            path: crate::host::registry::installed().paths().of(&b.sig).unwrap_or_else(|| Sym::of(&crate::host::registry::plain_path(t.path))),
            sig: Some(host_sig(t)),
        }),
        None => crate::host::registry::installed().paths().of(&b.sig).map(|path| HostFn { path, sig: None }),
    };
    Callee(Arc::new(CalleeInfo { name: full_name(b), id: (b.id != usize::MAX).then_some(b.id), kind, host }))
}

/// The tag `b` makes a value of, where it is a tag's constructor.
pub(super) fn tag_of_ctor(b: &BuiltinRef) -> Option<Sym> {
    let c = crate::types::sums::ctor_of(Full::new(b.module, b.name))?;
    (c == *b).then_some(b.name)
}

/// The type of the atom `a` in a function whose locals are `locals`, of a program whose literals
/// are `literals`.
pub(super) fn atom_ty(a: &Atom, locals: &[Local], literals: &[ast::Literal]) -> Ty {
    match a {
        Atom::Word(_, t) | Atom::Float(_, t) => t.clone(),
        Atom::Lit(i) => literals.get(*i as usize).map_or(Ty::Nothing, |l| l.ty.clone()),
        Atom::Local(l) => locals.get(*l as usize).map_or(Ty::Nothing, |x| x.ty.clone()),
        Atom::Nothing => Ty::Nothing,
    }
}

/// The literals of the parse of `c`, as the program converts them.
fn literals(c: &Compiled) -> Vec<LitDef> {
    let callee_of = |f: crate::sym::Full| callee(&crate::host::builtins::builtin(f).expect("a literal's function is a built-in"));
    c.globals.literals.iter().map(|l| LitDef { text: l.text.clone(), callee: callee_of(l.callee), ty: l.ty.clone() }).collect()
}

/// The type a tag of the sum `whole` carries, a reference to the recursive sum made `whole`.
pub(crate) fn unfold(t: &Ty, whole: &Ty) -> Ty {
    match whole {
        Ty::Rec(_) => t.unrolled(whole),
        _ => t.clone(),
    }
}

/// Matches the type `p` of a signature against `a`, writing into `s` what its variables stand
/// for; a variable bound keeps its first type.
pub(crate) fn match_ty(p: &Ty, a: &Ty, s: &mut [Option<Ty>]) {
    match_in(p, a, s, &mut Default::default())
}

/// `match_ty`, `seen` the pairs of large parts come to.
fn match_in(p: &Ty, a: &Ty, s: &mut [Option<Ty>], seen: &mut rustc_hash::FxHashSet<(KeptAt, KeptAt)>) {
    crate::types::came_to();
    if !p.has_vars() || p.kept_at().zip(a.kept_at()).is_some_and(|at| !seen.insert(at)) {
        return;
    }
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| match_in(p, a, s, seen));
    }
    let mut match_ty = |p: &Ty, a: &Ty, s: &mut [Option<Ty>]| match_in(p, a, s, seen);
    match (p, a) {
        (Ty::Var(k), _) if (*k as usize) < s.len() => {
            if s[*k as usize].is_none() && !matches!(a, Ty::Nothing) {
                s[*k as usize] = Some(a.clone());
            }
        }
        (Ty::Fn(ps, r), Ty::Fn(xs, t)) if ps.len() == xs.len() => {
            ps.iter().zip(xs.iter()).for_each(|(p, x)| match_ty(p, x, s));
            match_ty(r, t, s);
        }
        (Ty::Tuple(ps), Ty::Tuple(xs)) if ps.len() == xs.len() => ps.iter().zip(xs.iter()).for_each(|(p, x)| match_ty(p, x, s)),
        (Ty::Foreign(e, ps), Ty::Foreign(f, xs)) if e == f => ps.iter().zip(xs.iter()).for_each(|(p, x)| match_ty(p, x, s)),
        (Ty::Sum(ps) | Ty::Rec(ps), Ty::Sum(xs) | Ty::Rec(xs)) if ps.same_def(xs) => ps.args.iter().zip(xs.args.iter()).for_each(|(p, x)| match_ty(p, x, s)),
        _ => {}
    }
}

/// Marks in `out` the closures of `b` that are branches (`Closure::branch`); `n` locals.
pub(super) fn find_branches(b: &Block, n: usize, out: &mut [bool]) {
    let mut reads = vec![0u32; n];
    count_reads(b, &mut reads);
    branches_in(b, &reads, out);
}

/// The reads of each local in `b`, inside its blocks too.
fn count_reads(b: &Block, reads: &mut [u32]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| count_reads(b, reads));
    }
    let add = |a: &Atom, reads: &mut [u32]| {
        if let Atom::Local(l) = a {
            reads[*l as usize] += 1;
        }
    };
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut |a| add(a, reads));
                walk::blocks(r).for_each(|b| count_reads(b, reads));
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => add(a, reads),
        }
    }
    add(&b.ret, reads);
}

fn branches_in(b: &Block, reads: &[u32], out: &mut [bool]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| branches_in(b, reads, out));
    }
    let mut tail: Vec<LocalId> = Vec::new();
    for s in &b.stmts {
        if let StmtKind::Let(_, Rhs::Builtin(c)) | StmtKind::Do(Rhs::Builtin(c)) = &s.kind
            && let Some(sig) = c.callee.id.and_then(|id| crate::host::registry::installed().builtins().get(id)).map(|b| &b.sig)
        {
            for (k, a) in c.args.iter().enumerate() {
                if let Atom::Local(l) = a
                    && sig.param(k).is_some_and(|p| p.tail)
                {
                    tail.push(*l);
                }
            }
        }
    }
    tail.sort_unstable();
    for s in &b.stmts {
        if let StmtKind::Let(l, Rhs::Closure(c)) = &s.kind
            && c.kind == ClosureKind::ByRef
            && reads[*l as usize] == 1
            && tail.binary_search(l).is_ok()
        {
            out[*l as usize] = true;
        }
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| branches_in(b, reads, out));
        }
    }
}

pub(super) fn put_branches(b: &mut Block, branch: &[bool]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| put_branches(b, branch));
    }
    for s in &mut b.stmts {
        if let StmtKind::Let(l, Rhs::Closure(c)) = &mut s.kind {
            c.branch = branch[*l as usize];
        }
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
            walk::blocks_mut(r).for_each(|b| put_branches(b, branch));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rust_path_takes_the_arguments_by_parameter_name() {
        let params = [Sym::of("key"), Sym::of("a1")];
        let args = ["u64".to_string(), "Value".to_string()];
        assert_eq!(with_args("std::collections::BTreeMap<$key,$a1>", &params, &args), "std::collections::BTreeMap<u64,Value>");
        assert_eq!(with_args("key::Map<key,$a1>", &params, &args), "key::Map<key,Value>", "an unmarked word is Rust text");
        let (params, args) = ([Sym::of("a"), Sym::of("str")], ["u8".to_string(), "u16".to_string()]);
        assert_eq!(with_args("m::T<'a,$a,str,$str>", &params, &args), "m::T<'a,u8,str,u16>", "a lifetime and a Rust name are no parameters");
    }
}
