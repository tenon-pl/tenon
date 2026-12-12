//! One function per instance: from the top level and each function without type variables,
//! every call's types and dictionaries put in place in a copy of the function it calls, each
//! function lowered when an instance of it is first made (`lower::Lowering` is the `Polys`).

use super::*;
use crate::hash::FastMap;

/// The instances a function may have before its calls are taken as polymorphic recursion.
const MAX_INSTANCES: usize = 256;
/// The nesting of a type past which a function's instances are taken as polymorphic recursion.
const MAX_DEPTH: usize = 24;

/// The number of an instance: a function of a monomorphic program.
pub(crate) type InstId = FnId;

/// The polymorphic functions instances are made of.
pub(crate) trait Polys {
    /// Makes the function `f` ready to read, lowering it where it is not yet.
    fn ready(&mut self, f: FnId) -> Result<(), String>;
    /// The function `f`, ready.
    fn poly(&self, f: FnId) -> &FnDef;
    fn name(&self, f: FnId) -> Sym;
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
}

impl Insts {
    /// The instance of `f` of `types` with `dicts`, reserved where it is new.
    pub(crate) fn reserve(&mut self, src: &mut dyn Polys, f: FnId, types: Vec<Ty>, dicts: Vec<DictExpr>) -> Result<InstId, String> {
        let key = (f, types);
        if let Some(id) = self.keys.get(&key) {
            return Ok(*id);
        }
        let (f, types) = key;
        if self.count.len() <= f as usize {
            self.count.resize(f as usize + 1, 0);
        }
        self.count[f as usize] += 1;
        if self.count[f as usize] > MAX_INSTANCES || types.iter().any(|t| depth(t) > MAX_DEPTH) {
            let shown = types.iter().map(super::dump::ty_text).collect::<Vec<_>>().join(",");
            return Err(format!("{} is called with ever larger types ({shown}): a function that calls itself with other types is not made monomorphic", src.name(f)));
        }
        let id = self.insts.len() as InstId;
        self.insts.push(Inst { poly: f, key: Arc::new((types.clone(), dicts)), body: None });
        self.keys.insert((f, types), id);
        self.queue.push_back(id);
        Ok(id)
    }

    /// Makes the instance `id` where it is not made yet, the functions it calls only reserved.
    pub(crate) fn make(&mut self, src: &mut dyn Polys, id: InstId) -> Result<(), String> {
        let inst = &self.insts[id as usize];
        if inst.body.is_some() {
            return Ok(());
        }
        let (f, key) = (inst.poly, inst.key.clone());
        let (types, dicts) = &*key;
        src.ready(f)?;
        let mut g = src.take(f).unwrap_or_else(|| src.poly(f).clone());
        self.instantiate(src, &mut g, types, dicts)?;
        g.inst = types.clone();
        self.insts[id as usize].body = Some(g);
        Ok(())
    }

    /// The top level `main` made monomorphic, the functions it calls reserved.
    pub(crate) fn make_main(&mut self, src: &mut dyn Polys, main: &FnDef) -> Result<FnDef, String> {
        let mut main = main.clone();
        self.instantiate(src, &mut main, &[], &[])?;
        Ok(main)
    }

    /// Makes every instance reserved and not made, in the order reserved.
    pub(crate) fn drain(&mut self, src: &mut dyn Polys) -> Result<(), String> {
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
    fn instantiate(&mut self, src: &mut dyn Polys, f: &mut FnDef, types: &[Ty], dicts: &[DictExpr]) -> Result<(), String> {
        let vars = f.vars;
        let ty = |t: &Ty| t.map_vars(&mut |k| if k < vars { types.get(k as usize).cloned().unwrap_or(Ty::Nothing) } else { Ty::Nothing });
        let dict = |d: &DictExpr| put_dicts(d, dicts);
        let lowered: Vec<usize> = f.locals.iter().map(|l| l.ty.params_of().0.len()).collect();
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
                Rhs::Convert(c, _) | Rhs::Then(_, c) => conv(self, src, c, &ty, &dict, &mut err),
                Rhs::Closure(c) => {
                    if let Some(o) = &mut c.out {
                        conv(self, src, o, &ty, &dict, &mut err);
                    }
                }
                _ => {}
            }
        });
        let mut read = vec![false; f.locals.len()];
        read_as_values(&body, &lowered, &mut read);
        flat_arity(&mut body, &mut f.locals, &lowered, &read);
        f.body = body;
        err.map_or(Ok(()), Err)
    }

    /// The call of the instance of the `def` the method `m` runs, by its concrete dictionary,
    /// on the arguments of `m`, whose locals are `locals`; none for a method of another kind.
    fn method_call(&mut self, src: &mut dyn Polys, m: &MethodCall, locals: &[Local]) -> Result<Option<Call>, String> {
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
            return Err(format!("{} takes {} arguments; the call of method {} gives {}", g.name, g.params.len(), m.method, args.len()));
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
    fn builtin_needs(&mut self, src: &mut dyn Polys, callee: &Callee, types: &[Ty], dicts: &[DictExpr], mut given: Vec<Ty>, last: Option<Ty>) -> Result<(), String> {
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
    pub(crate) fn need(&mut self, src: &mut dyn Polys, d: &DictExpr, t: &Ty) -> Result<(), String> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.need(src, d, t));
        }
        use crate::types::traits::Method;
        match d {
            DictExpr::Param(_) => Ok(()),
            DictExpr::Tuple { subs, .. } => {
                if let Ty::Tuple(ts) = t {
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
                            for ((_, c), r) in sum.tags.iter().zip(recipes.get().into_iter().flatten()) {
                                if let (Some(c), Some(r)) = (c, r) {
                                    let d = put_dicts(&src.lower_dict(r), subs);
                                    self.need(src, &d, &super::lower::unfold(c, t))?;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                for ((l, _), sub) in def.context().iter().zip(subs) {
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

/// The function values of `b` read at the parameters of their instance types, which an
/// instance may make flat (`a->b` at `b = B->C` is `A->B->C`), the locals as lowered taking
/// `lowered` parameters each. A closure lowered with fewer is typed by those it takes; where its
/// local is `read` as a value, the closure is kept in a local of its own and the local holds a
/// closure of all of them calling it and the function value it gives on the rest. An application
/// made flat gives its arguments the places it gave them, and each function
/// value given to a built-in whose declared parameter takes fewer is given as a closure taking
/// those and giving the function value of the rest.
fn flat_arity(b: &mut Block, locals: &mut Vec<Local>, lowered: &[usize], read: &[bool]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| flat_arity(b, locals, lowered, read));
    }
    let mut i = 0;
    while i < b.stmts.len() {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut b.stmts[i].kind {
            for b in super::walk::blocks_mut(r) {
                flat_arity(b, locals, lowered, read);
            }
        }
        if let StmtKind::Let(l, Rhs::Closure(c)) = &mut b.stmts[i].kind
            && !read[*l as usize]
        {
            let n = c.params.len();
            let t = &locals[*l as usize].ty;
            let (ps, r) = t.params_of();
            if ps.len() > n {
                let first: Vec<Ty> = ps[..n].iter().map(|t| (*t).clone()).collect();
                let rest = Ty::function(&ps[n..].iter().map(|t| (*t).clone()).collect::<Vec<_>>(), r.clone());
                locals[*l as usize].ty = Ty::function(&first, rest);
            }
        } else if let StmtKind::Let(l, Rhs::Closure(c)) = &mut b.stmts[i].kind
            && let Some(all) = take_all(*l, c, locals)
        {
            let (l, kept) = (*l, all.1);
            if let StmtKind::Let(m, _) = &mut b.stmts[i].kind {
                *m = kept;
            }
            b.stmts.insert(i + 1, let_stmt(l, Rhs::Closure(Box::new(all.0))));
            i += 1;
        }
        if let StmtKind::Let(_, Rhs::Apply(a)) | StmtKind::Do(Rhs::Apply(a)) = &mut b.stmts[i].kind
            && let Atom::Local(f) = a.f
            && lowered.get(f as usize).is_some_and(|n| *n == a.args.len() + usize::from(a.last.is_some()))
            && locals[f as usize].ty.params_of().0.len() > lowered[f as usize]
        {
            a.args.extend(a.last.take());
        }
        let adapted = match &b.stmts[i].kind {
            StmtKind::Let(_, Rhs::Builtin(c)) | StmtKind::Do(Rhs::Builtin(c)) => host_args(c, locals),
            _ => Vec::new(),
        };
        for (k, l, wanted) in adapted {
            let at = b.stmts[..i].iter().position(|s| matches!(&s.kind, StmtKind::Let(m, Rhs::Closure(_)) if *m == l));
            let (name, branch) = match at.map(|j| &mut b.stmts[j].kind) {
                Some(StmtKind::Let(_, Rhs::Closure(c))) => (c.name.clone(), std::mem::take(&mut c.branch)),
                _ => (Text::default(), false),
            };
            let w = given_first(l, wanted, name, branch, locals);
            if let StmtKind::Let(_, Rhs::Builtin(c)) | StmtKind::Do(Rhs::Builtin(c)) = &mut b.stmts[i].kind {
                c.args[k] = Atom::Local(w.0);
            }
            b.stmts.insert(i, w.1);
            i += 1;
        }
        i += 1;
    }
}

/// Marks in `read` each local `b` reads other than as a function called on the parameters it was
/// lowered with (`lowered`): by an application, or by a built-in it is given to.
fn read_as_values(b: &Block, lowered: &[usize], read: &mut [bool]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| read_as_values(b, lowered, read));
    }
    fn mark(read: &mut [bool], a: &Atom) {
        if let Atom::Local(l) = a {
            read[*l as usize] = true;
        }
    }
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(_, Rhs::Apply(a)) | StmtKind::Do(Rhs::Apply(a)) if matches!(a.f, Atom::Local(f) if lowered.get(f as usize) == Some(&(a.args.len() + usize::from(a.last.is_some())))) => {
                a.args.iter().chain(&a.last).chain(&a.handed).for_each(|a| mark(read, a));
            }
            StmtKind::Let(_, Rhs::Builtin(c)) | StmtKind::Do(Rhs::Builtin(c)) => {
                let sig = c.callee.id.and_then(|id| crate::host::registry::installed().builtins().get(id)).map(|b| &b.sig);
                for (k, a) in c.args.iter().enumerate() {
                    let calls = sig.and_then(|s| s.param(k)).map_or(0, |p| p.ty.params_of().0.len());
                    if !matches!(a, Atom::Local(l) if calls > 0 && lowered.get(*l as usize) == Some(&calls)) {
                        mark(read, a);
                    }
                }
                c.last.iter().for_each(|a| mark(read, a));
            }
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                super::walk::atoms(r, &mut |a| mark(read, a));
                if let Rhs::Closure(c) = r
                    && let IdRule::Same(l) = c.id
                {
                    mark(read, &Atom::Local(l));
                }
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => mark(read, a),
        }
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            for b in super::walk::blocks(r) {
                read_as_values(b, lowered, read);
            }
        }
    }
    mark(read, &b.ret);
}

fn new_local(locals: &mut Vec<Local>, ty: Ty, kind: LocalKind) -> LocalId {
    locals.push(Local { name: Sym::X_LOCAL, ty, kind, shared: false });
    (locals.len() - 1) as LocalId
}

fn let_stmt(l: LocalId, r: Rhs) -> Stmt {
    Stmt { kind: StmtKind::Let(l, r), span: None, moves: Vec::new(), in_place: false, lends: Vec::new() }
}

/// Where the closure `c` of the local `l` takes fewer parameters than the type of `l`: a closure
/// of them all, calling `c` on its own and the function value it gives on the rest, and the
/// local `c` is kept in, typed by the parameters `c` takes; `c` gives up its place on a `@tail`
/// parameter to it.
fn take_all(l: LocalId, c: &mut Closure, locals: &mut Vec<Local>) -> Option<(Closure, LocalId)> {
    let t = locals[l as usize].ty.clone();
    let (ps, r) = t.params_of();
    let n = c.params.len();
    if ps.len() <= n {
        return None;
    }
    let first: Vec<Ty> = ps[..n].iter().map(|t| (*t).clone()).collect();
    let rest = Ty::function(&ps[n..].iter().map(|t| (*t).clone()).collect::<Vec<_>>(), r.clone());
    let kept = new_local(locals, Ty::function(&first, rest.clone()), LocalKind::Temp);
    let params: Vec<LocalId> = ps.iter().map(|t| new_local(locals, (*t).clone(), LocalKind::ClosureParam)).collect();
    let (f, captures) = match c.kind {
        ClosureKind::ByRef => (kept, Vec::new()),
        ClosureKind::Copy => {
            let k = new_local(locals, locals[kept as usize].ty.clone(), LocalKind::Capture);
            (k, vec![(kept, k)])
        }
    };
    let v = new_local(locals, rest, LocalKind::Temp);
    let w = new_local(locals, r.clone(), LocalKind::Temp);
    let args = |ls: &[LocalId]| ls.iter().map(|l| Atom::Local(*l)).collect();
    let stmts = vec![
        let_stmt(v, Rhs::Apply(Apply { f: Atom::Local(f), args: args(&params[..n]), last: None, handed: None, written: None })),
        let_stmt(w, Rhs::Apply(Apply { f: Atom::Local(v), args: args(&params[n..]), last: None, handed: None, written: None })),
    ];
    let body = Block { stmts, ret: Atom::Local(w), moves_ret: false };
    let all = Closure { kind: c.kind, params, handed: None, captures, id: c.id, name: c.name.clone(), body, out: None, branch: std::mem::take(&mut c.branch), own: Own::Unknown };
    Some((all, kept))
}

/// The arguments of `c` that are function values of more parameters than the built-in's
/// declared parameter calls them on: each one's place, local and that number.
fn host_args(c: &BuiltinCall, locals: &[Local]) -> Vec<(usize, LocalId, usize)> {
    let Some(sig) = c.callee.id.and_then(|id| crate::host::registry::installed().builtins().get(id)).map(|b| &b.sig) else { return Vec::new() };
    c.args
        .iter()
        .enumerate()
        .filter_map(|(k, a)| {
            let Atom::Local(l) = a else { return None };
            let wanted = sig.param(k)?.ty.params_of().0.len();
            let has = locals[*l as usize].ty.params_of().0.len();
            (wanted > 0 && has > wanted).then_some((k, *l, wanted))
        })
        .collect()
}

/// A closure taking the first `n` parameters of the function value `f` and giving the function
/// value of the rest, and the statement that makes it.
fn given_first(f: LocalId, n: usize, name: Text, branch: bool, locals: &mut Vec<Local>) -> (LocalId, Stmt) {
    let t = locals[f as usize].ty.clone();
    let (ps, r) = t.params_of();
    let first: Vec<Ty> = ps[..n].iter().map(|t| (*t).clone()).collect();
    let rest = Ty::function(&ps[n..].iter().map(|t| (*t).clone()).collect::<Vec<_>>(), r.clone());
    let params: Vec<LocalId> = first.iter().map(|t| new_local(locals, t.clone(), LocalKind::ClosureParam)).collect();
    let v = new_local(locals, rest.clone(), LocalKind::Temp);
    let args = params.iter().map(|l| Atom::Local(*l)).collect();
    let apply = Apply { f: Atom::Local(f), args, last: None, handed: None, written: None };
    let body = Block { stmts: vec![let_stmt(v, Rhs::Apply(apply))], ret: Atom::Local(v), moves_ret: false };
    let c = Closure { kind: ClosureKind::ByRef, params, handed: None, captures: Vec::new(), id: IdRule::Same(f), name, body, out: None, branch, own: Own::Unknown };
    let w = new_local(locals, Ty::function(&first, rest), LocalKind::Temp);
    (w, let_stmt(w, Rhs::Closure(Box::new(c))))
}

fn conv(m: &mut Insts, src: &mut dyn Polys, c: &mut Conv, ty: &dyn Fn(&Ty) -> Ty, dict: &dyn Fn(&DictExpr) -> DictExpr, err: &mut Option<String>) {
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
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| put_dicts(d, given));
    }
    match d {
        DictExpr::Param(k) => given.get(*k as usize).cloned().unwrap_or(DictExpr::Param(*k)),
        DictExpr::Impl { tr, imp, subs } => DictExpr::Impl { tr: *tr, imp: *imp, subs: subs.iter().map(|s| put_dicts(s, given)).collect() },
        DictExpr::Tuple { tr, subs } => DictExpr::Tuple { tr: *tr, subs: subs.iter().map(|s| put_dicts(s, given)).collect() },
    }
}

fn depth(t: &Ty) -> usize {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| depth(t));
    }
    match t {
        Ty::Fn(a, b) => 1 + depth(a).max(depth(b)),
        Ty::Returned(t) => depth(t),
        Ty::Tuple(ts) | Ty::Foreign(_, ts) => 1 + ts.iter().map(depth).max().unwrap_or(0),
        Ty::Sum(s) | Ty::Rec(s) => 1 + s.args.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}
