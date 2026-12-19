//! One function per instance: from the top level and each function without type variables,
//! every call's types and dictionaries put in place in a copy of the function it calls, each
//! function lowered when an instance of it is first made (`lower::Lowering` is the `Polys`).

use crate::error::CheckError;
use super::*;
use crate::hash::FastMap;

/// The nesting of a type, and the instances of a function, past which each new one is looked at for
/// polymorphic recursion (`Insts::growth`).
const DEEP: usize = 24;
const MANY: usize = 256;
/// How often the types of a function may have grown on the way to a call of it: a deep one, and one of a
/// function of many instances.
const GROWN: usize = 24;
const GROWN_MANY: usize = 4;

/// The number of an instance: a function of a monomorphic program.
pub(crate) type InstId = FnId;

/// The polymorphic functions instances are made of.
pub(crate) trait Polys {
    /// Makes the function `f` ready to read, lowering it where it is not yet.
    fn ready(&mut self, f: FnId) -> Result<(), CheckError>;
    /// The function `f`, ready.
    fn poly(&self, f: FnId) -> &FnDef;
    fn name(&self, f: FnId) -> Sym;
    /// Where the definition of `f` is written.
    fn written(&self, f: FnId) -> Option<crate::parse::source::Written>;
    fn impls(&self) -> &[ImplInfo];
    fn literal_ty(&self, i: LitId) -> Ty;
    /// The function `f`, ready, its body moved out where its only instance may take it, else
    /// none.
    fn take(&mut self, f: FnId) -> Option<FnDef>;
    /// The implementation `i` stands for.
    fn impl_def(&self, i: ImplId) -> &Arc<crate::types::traits::ImplDef>;
    /// The dictionary `s` gives, lowered.
    fn lower_dict(&mut self, s: &crate::types::traits::DictSrc) -> DictExpr;
}

/// An instance: the function it is made of, the types and dictionaries it is made for, and its
/// body once made.
#[derive(Clone)]
struct Inst {
    poly: FnId,
    key: Arc<InstKey>,
    body: Option<FnDef>,
    /// The instance it was first needed in; none for the top level.
    from: Option<InstId>,
}

/// The types and dictionaries an instance is made for.
pub(crate) type InstKey = (Vec<Ty>, Vec<DictExpr>);

/// The instances reserved so far, by the function and types each is made of, and those not
/// made yet in the order reserved.
#[derive(Clone, Default)]
pub(crate) struct Insts {
    keys: FastMap<(FnId, Vec<Ty>), InstId>,
    insts: Vec<Inst>,
    /// The instances reserved of each function, by `FnId`.
    count: Vec<usize>,
    queue: std::collections::VecDeque<InstId>,
    /// The implementations whose dictionaries `need` has followed, by the type of each.
    needed: rustc_hash::FxHashSet<(ImplId, Ty)>,
    /// The tuples whose dictionaries `need` has followed, by the trait of each.
    needed_tuples: rustc_hash::FxHashSet<(Full, Ty)>,
    /// The instance being made.
    making: Option<InstId>,
}

impl Insts {
    /// The instance of `f` of `types` with `dicts`, reserved where it is new.
    pub(crate) fn reserve(&mut self, src: &mut dyn Polys, f: FnId, types: Vec<Ty>, dicts: Vec<DictExpr>) -> Result<InstId, CheckError> {
        let key = (f, types);
        if let Some(id) = self.keys.get(&key) {
            return Ok(*id);
        }
        let (f, types) = key;
        if self.count.len() <= f as usize {
            self.count.resize(f as usize + 1, 0);
        }
        self.count[f as usize] += 1;
        let (many, deep) = (self.count[f as usize] > MANY, depth(&types) > DEEP);
        if many || deep {
            let grown = self.growth(f, &types);
            if grown.len() > if many { GROWN_MANY } else { GROWN } {
                let shown = |id: &InstId| self.insts[*id as usize].key.0.iter().map(super::dump::ty_text).collect::<Vec<_>>().join(", ");
                let shown = grown.iter().take(3).map(shown).collect::<Vec<_>>().join(", then ");
                let e = format!("{} is called with ever larger types ({shown}, ...): a function that calls itself with other types is not made monomorphic", src.name(f));
                return Err(CheckError::about(src.written(f).as_ref(), e));
            }
        }
        let id = self.insts.len() as InstId;
        self.insts.push(Inst { poly: f, key: Arc::new((types.clone(), dicts)), body: None, from: self.making });
        self.keys.insert((f, types), id);
        self.queue.push_back(id);
        Ok(id)
    }

    /// The instances of `f` on the way from the top level to a call of it for `types` in the instance being
    /// made, each of types nested deeper than those before; none where `types` are not nested deeper than
    /// all. A function has no end of instances only where these have none.
    fn growth(&self, f: FnId, types: &[Ty]) -> Vec<InstId> {
        let (mut way, mut at) = (Vec::new(), self.making);
        while let Some(id) = at {
            let i = &self.insts[id as usize];
            if i.poly == f {
                way.push(id);
            }
            at = i.from;
        }
        let (mut most, mut out) = (None, Vec::new());
        for id in way.into_iter().rev() {
            let d = Some(depth(&self.insts[id as usize].key.0));
            if d > most {
                most = d;
                out.push(id);
            }
        }
        if Some(depth(types)) > most { out } else { Vec::new() }
    }

    /// Makes the instance `id` where it is not made yet, the functions it calls only reserved.
    pub(crate) fn make(&mut self, src: &mut dyn Polys, id: InstId) -> Result<(), CheckError> {
        let inst = &self.insts[id as usize];
        if inst.body.is_some() {
            return Ok(());
        }
        let (f, key) = (inst.poly, inst.key.clone());
        let (types, dicts) = &*key;
        src.ready(f)?;
        let mut g = src.take(f).unwrap_or_else(|| src.poly(f).clone());
        let outer = self.making.replace(id);
        let made = self.instantiate(src, &mut g, types, dicts);
        self.making = outer;
        made?;
        g.inst = types.clone();
        self.insts[id as usize].body = Some(g);
        Ok(())
    }

    /// The top level `main` made monomorphic, the functions it calls reserved.
    pub(crate) fn make_main(&mut self, src: &mut dyn Polys, main: &FnDef) -> Result<FnDef, CheckError> {
        let mut main = main.clone();
        self.instantiate(src, &mut main, &[], &[])?;
        Ok(main)
    }

    /// Makes every instance reserved and not made, in the order reserved.
    pub(crate) fn drain(&mut self, src: &mut dyn Polys) -> Result<(), CheckError> {
        while let Some(id) = self.next() {
            self.make(src, id)?;
        }
        Ok(())
    }

    /// The instance reserved first among those not made yet.
    pub(crate) fn next(&mut self) -> Option<InstId> {
        self.queue.pop_front()
    }

    /// The function the instance `id` is made of, and the types and dictionaries it is made for.
    pub(crate) fn key(&self, id: InstId) -> Option<(FnId, &Arc<InstKey>)> {
        self.insts.get(id as usize).map(|i| (i.poly, &i.key))
    }

    /// The instance `id`, made.
    pub(crate) fn get(&self, id: InstId) -> Option<&FnDef> {
        self.insts.get(id as usize)?.body.as_ref()
    }

    /// Every instance, each made.
    pub(crate) fn made(self) -> Vec<FnDef> {
        self.insts.into_iter().map(|i| i.body.expect("each instance made")).collect()
    }

    /// Each `def` method of `impls` made the list of its instances.
    pub(crate) fn put_instances(&self, impls: &mut [ImplInfo]) {
        for x in impls.iter_mut().flat_map(|i| i.methods.iter_mut()) {
            if let MethodImpl::Def { f, .. } = x {
                let mut fs: Vec<InstId> = self.keys.iter().filter(|((g, _), _)| g == f).map(|(_, id)| *id).collect();
                fs.sort_unstable();
                *x = MethodImpl::Instances(fs);
            }
        }
    }

    /// `f`, a function of `types` given `dicts` for its constraints, with its types and
    /// dictionaries put in place and its calls made calls of instances.
    fn instantiate(&mut self, src: &mut dyn Polys, f: &mut FnDef, types: &[Ty], dicts: &[DictExpr]) -> Result<(), CheckError> {
        let vars = f.vars;
        let mapped = std::cell::RefCell::new(crate::types::Mapped::default());
        let ty = |t: &Ty| t.map_shared(&mut mapped.borrow_mut(), &mut |k| if k < vars { types.get(k as usize).cloned().unwrap_or(Ty::Nothing) } else { Ty::Nothing });
        let dict = |d: &DictExpr| put_dicts(d, dicts);
        for l in &mut f.locals {
            l.ty = ty(&l.ty);
        }
        f.result = ty(&f.result);
        f.vars = 0;
        f.dicts.clear();
        let mut err = None;
        let mut body = std::mem::take(&mut f.body);
        let locals = &f.locals;
        walk::each_rhs_mut(&mut body, &mut |r| {
            if err.is_some() {
                return;
            }
            if let Rhs::Method(m) = r {
                m.dict = dict(&m.dict);
                m.types = m.types.iter().map(ty).collect();
                match self.method_call(src, m, locals) {
                    Ok(Some(c)) => *r = Rhs::Call(c),
                    Ok(None) => {
                        if let Some(a) = m.args.first().or(m.last.as_ref()) {
                            let t = atom_ty(src, locals, a);
                            if let Err(e) = self.need(src, &m.dict, &t) {
                                err = Some(e);
                            }
                        }
                    }
                    Err(e) => err = Some(e),
                }
                return;
            }
            match r {
                Rhs::Call(c) => {
                    let ts: Vec<Ty> = c.types.iter().map(ty).collect();
                    let ds: Vec<DictExpr> = c.dicts.iter().map(dict).collect();
                    match self.reserve(src, c.f, ts, ds) {
                        Ok(id) => {
                            c.f = id;
                            c.types.clear();
                            c.dicts.clear();
                        }
                        Err(e) => err = Some(e),
                    }
                }
                Rhs::Builtin(b) => {
                    b.types = b.types.iter().map(ty).collect();
                    b.dicts = b.dicts.iter().map(dict).collect();
                    let given: Vec<Ty> = b.args.iter().map(|a| atom_ty(src, locals, a)).collect();
                    let last = b.last.as_ref().map(|a| atom_ty(src, locals, a));
                    if let Err(e) = self.builtin_needs(src, &b.callee, &b.types, &b.dicts, given, last) {
                        err = Some(e);
                    }
                }
                Rhs::Convert(c, _) => conv(self, src, c, &ty, &dict, &mut err),
                _ => {}
            }
        });
        f.body = body;
        err.map_or(Ok(()), Err)
    }

    /// The call of the instance of the `def` the method `m` runs, by its concrete dictionary,
    /// on the arguments of `m`, whose locals are `locals`; none for a method of another kind.
    fn method_call(&mut self, src: &mut dyn Polys, m: &MethodCall, locals: &[Local]) -> Result<Option<Call>, CheckError> {
        let DictExpr::Impl { imp, subs, .. } = &m.dict else { return Ok(None) };
        let info = src.impls().get(*imp as usize).ok_or("a dictionary of an unknown implementation")?;
        let Some(MethodImpl::Def { f, dicts }) = info.methods.get(m.index) else { return Ok(None) };
        let (f, dicts) = (*f, dicts.clone());
        src.ready(f)?;
        let g = src.poly(f);
        let mut args: Vec<Atom> = m.args.clone();
        let input = match (g.params.len() == args.len() + 1, &m.last) {
            (true, Some(l)) => {
                args.push(l.clone());
                Atom::Nothing
            }
            (false, Some(l)) if g.input.is_some() => l.clone(),
            _ => Atom::Nothing,
        };
        if args.len() != g.params.len() {
            return Err(format!("{} takes {} arguments; the call of method {} gives {}", g.name, g.params.len(), m.method, args.len()).into());
        }
        let mut s = vec![None; g.vars as usize];
        for (q, a) in g.params.iter().zip(&args) {
            super::lower::match_ty(&g.local(q.local).ty, &atom_ty(src, locals, a), &mut s);
        }
        if let Some(l) = g.input {
            super::lower::match_ty(&g.local(l).ty, &atom_ty(src, locals, &input), &mut s);
        }
        let types = s.into_iter().map(|t| t.unwrap_or(Ty::Nothing)).collect();
        let ds = dicts.iter().map(|d| put_dicts(d, subs)).collect();
        let id = self.reserve(src, f, types, ds)?;
        Ok(Some(Call { f: id, types: Vec::new(), dicts: Vec::new(), args, input, depth: 1, tail: Tail::No }))
    }

    /// `need` for the dictionaries `dicts` of a call of the built-in `callee` of `types`, given
    /// arguments of the types `given` and `last`: those of its constraints, then of each argument
    /// of a parameter whose arguments each have a type of their own.
    fn builtin_needs(&mut self, src: &mut dyn Polys, callee: &Callee, types: &[Ty], dicts: &[DictExpr], mut given: Vec<Ty>, last: Option<Ty>) -> Result<(), CheckError> {
        let Some(sig) = callee.id.and_then(|id| crate::host::registry::installed().builtins().get(id)).map(|b| &b.sig) else { return Ok(()) };
        if sig.last.is_none() {
            given.extend(last);
        }
        let each = sig.each();
        let mut wanted: Vec<Ty> = sig.wheres.iter().filter(|(v, _)| Some(*v) != each).map(|(v, _)| types.get(*v as usize).cloned().unwrap_or(Ty::Nothing)).collect();
        if let Some(v) = each {
            let n = sig.wheres.iter().filter(|(w, _)| *w == v).count();
            let many = given.iter().enumerate().filter(|(k, _)| sig.param(*k).is_some_and(|p| p.rep == ParamRep::Many && p.ty == Ty::Var(v)));
            wanted.extend(many.flat_map(|(_, t)| std::iter::repeat_n(t.clone(), n)));
        }
        for (d, t) in dicts.iter().zip(&wanted) {
            self.need(src, d, t)?;
        }
        Ok(())
    }

    /// Reserves the instances of the `def` methods the concrete dictionary `d` for the type `t`
    /// runs, and those of the dictionaries it runs: of its implementation's context and, for a
    /// method `@derive` makes, of each tag's type. Compiled code finds an implementation's
    /// instance by its type, also where a dictionary is passed and not called here.
    pub(crate) fn need(&mut self, src: &mut dyn Polys, d: &DictExpr, t: &Ty) -> Result<(), CheckError> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.need(src, d, t));
        }
        use crate::types::traits::Method;
        match d {
            DictExpr::Param(_) => Ok(()),
            DictExpr::Tuple { tr, subs } => {
                if let Ty::Tuple(ts) = t
                    && self.needed_tuples.insert((*tr, t.clone()))
                {
                    crate::types::traits::walked();
                    for (s, t) in subs.iter().zip(ts.iter()) {
                        self.need(src, s, t)?;
                    }
                }
                Ok(())
            }
            DictExpr::Impl { imp, subs, .. } => {
                if !self.needed.insert((*imp, t.clone())) {
                    return Ok(());
                }
                crate::types::traits::walked();
                let def = src.impl_def(*imp).clone();
                let mut s = vec![None; def.letters.len()];
                super::lower::match_ty(&def.head, t, &mut s);
                let letters: Vec<Ty> = s.into_iter().map(|t| t.unwrap_or(Ty::Nothing)).collect();
                for (k, m) in def.methods().iter().enumerate() {
                    match (m, src.impls()[*imp as usize].methods.get(k).cloned()) {
                        (Method::Def { vars, .. }, Some(MethodImpl::Def { f, dicts })) => {
                            let types = vars.iter().map(|l| letters[*l as usize].clone()).collect();
                            let ds = dicts.iter().map(|x| put_dicts(x, subs)).collect();
                            self.reserve(src, f, types, ds)?;
                        }
                        (Method::Derived { recipes, .. }, _) => {
                            let (Ty::Sum(sum) | Ty::Rec(sum)) = t else { continue };
                            for ((_, c), r) in sum.tags.iter().zip(recipes.get().into_iter().flat_map(|r| r.iter())) {
                                if let (Some(c), Some(r)) = (c, r) {
                                    let d = put_dicts(&src.lower_dict(r), subs);
                                    self.need(src, &d, &super::lower::unfold(c, t))?;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                for ((l, _), sub) in def.context().iter().zip(&**subs) {
                    self.need(src, sub, &letters[*l as usize])?;
                }
                Ok(())
            }
        }
    }
}

/// The type of the value `a` in a function whose locals are `locals`.
fn atom_ty(src: &dyn Polys, locals: &[Local], a: &Atom) -> Ty {
    match a {
        Atom::Word(_, t) | Atom::Float(_, t) => t.clone(),
        Atom::Lit(i) => src.literal_ty(*i),
        Atom::Local(l) => locals[*l as usize].ty.clone(),
        Atom::Nothing => Ty::Nothing,
    }
}

fn conv(m: &mut Insts, src: &mut dyn Polys, c: &mut Conv, ty: &dyn Fn(&Ty) -> Ty, dict: &dyn Fn(&DictExpr) -> DictExpr, err: &mut Option<CheckError>) {
    match c {
        Conv::Fn { f, types, dicts } => {
            let ts: Vec<Ty> = types.iter().map(ty).collect();
            let ds: Vec<DictExpr> = dicts.iter().map(dict).collect();
            match m.reserve(src, *f, ts, ds) {
                Ok(id) => {
                    *f = id;
                    types.clear();
                    dicts.clear();
                }
                Err(e) => *err = Some(e),
            }
        }
        Conv::Builtin { callee, types, dicts } => {
            *types = types.iter().map(ty).collect();
            *dicts = dicts.iter().map(dict).collect();
            if let Err(e) = m.builtin_needs(src, callee, types, dicts, Vec::new(), None) {
                *err = Some(e);
            }
        }
    }
}

/// `d` with the dictionaries of the constraints of the function it is in put in place.
pub(super) fn put_dicts(d: &DictExpr, given: &[DictExpr]) -> DictExpr {
    fn put(d: &DictExpr, given: &[DictExpr], made: &mut FastMap<usize, Dicts>) -> DictExpr {
        match d {
            DictExpr::Param(k) => given.get(*k as usize).cloned().unwrap_or(DictExpr::Param(*k)),
            DictExpr::Impl { tr, imp, subs } => DictExpr::Impl { tr: *tr, imp: *imp, subs: all(subs, given, made) },
            DictExpr::Tuple { tr, subs } => DictExpr::Tuple { tr: *tr, subs: all(subs, given, made) },
        }
    }
    /// `made`, the lists put in place before, by the places of those they are made of.
    fn all(ds: &Dicts, given: &[DictExpr], made: &mut FastMap<usize, Dicts>) -> Dicts {
        if ds.is_empty() || given.is_empty() {
            return ds.clone();
        }
        let at = ds.as_ptr() as usize;
        if let Some(ds) = made.get(&at) {
            return ds.clone();
        }
        crate::types::traits::walked();
        let new: Dicts = crate::interp::eval::deep(|| ds.iter().map(|d| put(d, given, made)).collect());
        made.insert(at, new.clone());
        new
    }
    put(d, given, &mut FastMap::default())
}

/// The nesting of the deepest of `ts`.
fn depth(ts: &[Ty]) -> usize {
    fn list(ts: &[Ty], met: &mut FastMap<usize, usize>) -> usize {
        ts.iter().map(|t| of(t, met)).max().unwrap_or(0)
    }
    fn of(t: &Ty, met: &mut FastMap<usize, usize>) -> usize {
        crate::interp::eval::deep(|| {
            let (at, parts): (usize, [&[Ty]; 2]) = match t {
                Ty::Fn(ps, r) => (ps.as_ptr() as usize, [ps, std::slice::from_ref(r)]),
                Ty::Tuple(ts) | Ty::Foreign(_, ts) => (ts.as_ptr() as usize, [ts, &[]]),
                Ty::Sum(s) | Ty::Rec(s) => (s.args.as_ptr() as usize, [&s.args, &[]]),
                _ => return 0,
            };
            if parts.iter().all(|p| p.is_empty()) {
                return 1;
            }
            // A function type shares its parameters with others of another result.
            let shared = !matches!(t, Ty::Fn(..));
            if let Some(d) = met.get(&at).filter(|_| shared) {
                return *d;
            }
            let d = 1 + parts.iter().map(|p| list(p, met)).max().unwrap_or(0);
            if shared {
                met.insert(at, d);
            }
            d
        })
    }
    list(ts, &mut FastMap::default())
}
