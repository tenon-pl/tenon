//! The core written from the checked tree: what each node is follows from how it is written and
//! from what the check wrote on its cell (`ast::Cell`, `ast::Told`); no type is inferred here.

use super::uses::uses;
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{infix, on_new_stack, stack_low, written_at};
use crate::sema::ast::{self, Apply, Args, Cell, Fun, Head, Holds as Held, Reads, Slot, Told, Types};
use crate::sema::defs::{self, Call as DefCall, Role, RoleSig};
use crate::sema::program::Compiled;
use crate::types::{Rep, Sig};

type R<T> = Result<T, String>;

/// What a step gives: a value, or none, so that the value before it passes on.
enum Gives {
    Value(Term),
    Passed,
}

/// What `Slot::Param(i)` reads.
#[derive(Clone)]
enum Param {
    Var(VarId),
    /// The function written as an argument, put where the one read of it is.
    Place(Arc<Place>),
}

/// The function of type `ty` written as the argument `i` of `args`, where `frame` and `givens` are
/// those of `Translate`; `operand`, for one of an `@inline` operator, what the call is on.
struct Place {
    args: Args,
    i: usize,
    ty: Ty,
    operand: Option<Option<VarId>>,
    frame: usize,
    givens: Vec<VarId>,
}

/// The function called, by its signature.
enum SigOf {
    Builtin(BuiltinRef),
    Def(Arc<Def>),
}

impl std::ops::Deref for SigOf {
    type Target = Sig;

    fn deref(&self) -> &Sig {
        match self {
            SigOf::Builtin(b) => &b.sig,
            SigOf::Def(d) => &d.sig,
        }
    }
}

struct Translate<'c> {
    defs: &'c [Arc<Def>],
    tys: u32,
    vars: Vec<Var>,
    /// The variables bound by name: of the run, then of each function value around that copies
    /// what it reads.
    names: Vec<FastMap<Name, VarId>>,
    /// The parameters of the function and of each `@inline` body put in place so far; `frame`
    /// the ones read here.
    frames: Vec<Vec<Param>>,
    frame: usize,
    /// How many functions written as arguments were put in the body of each of `frames`.
    placed: Vec<usize>,
    /// What `Slot::Given(k)` reads.
    givens: Vec<VarId>,
    /// How many assignments to global variables, and calls of function values, which may hold
    /// one, no scope written so far ends.
    binds: usize,
}

/// What the top-level statements of one sequence leave: their local variables, and the type of the
/// value the last to give one gave.
#[derive(Clone, Debug, Default)]
pub(crate) struct Left {
    pub(crate) vars: Vec<(Name, Ty)>,
    pub(crate) value: Option<Ty>,
}

/// Top-level statements. The parameters of `code` are, sequence by sequence, the value and the
/// variables the statements before left; its body a `Block` of them, the value of the program's own.
pub(crate) struct Tops {
    pub(crate) code: Code,
    /// From which place in the body on its statements are of which module.
    pub(crate) modules: Vec<(usize, Sym)>,
    pub(crate) left: Vec<Ends>,
}

/// What a sequence leaves: its value, and its variables by name, those bound nowhere but in a
/// function value too.
pub(crate) struct Ends {
    pub(crate) value: Option<VarId>,
    pub(crate) vars: Vec<(Name, VarId)>,
}

/// The function `d`, whose program defines `defs`.
pub(crate) fn def(defs: &[Arc<Def>], d: &Arc<Def>) -> R<Code> {
    let mut tr = Translate::new(defs, d.sig.vars());
    let mut params = Vec::new();
    for p in &d.params {
        let v = tr.var(p.name.into(), p.ty.clone());
        tr.names[0].insert(p.name.into(), v);
        params.push(v);
    }
    let mut on = None;
    if *d.in_ty() != Ty::Nothing {
        let v = tr.var(d.last.unwrap_or(Sym::EMPTY).into(), d.in_ty().clone());
        if let Some(n) = d.last {
            tr.names[0].insert(n.into(), v);
        }
        params.push(v);
        on = Some(v);
    }
    tr.frames[0] = params.iter().map(|v| Param::Var(*v)).collect();
    let mut body = tr.scoped(&d.body, on)?;
    if let Some(r) = &d.out {
        body = tr.out(r, body, &d.sig.result)?;
    }
    Ok(tr.finish(d.text, d.wheres.get(), params, d.sig.result.clone(), body))
}

/// The top-level statements of `c` from `from` on that run, after those that left `before` in each
/// sequence.
pub(crate) fn tops(c: &Compiled, from: usize, before: &[Left]) -> R<Tops> {
    let mut tr = Translate::new(&c.defs, 0);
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
    for t in c.program[from..].iter().filter(|t| t.run) {
        let (x, names) = std::mem::take(&mut seqs[t.seq]);
        tr.names[0] = names;
        if modules.last().is_none_or(|(_, m)| *m != module(t.seq)) {
            modules.push((out.len(), module(t.seq)));
        }
        let r = match t.gives {
            crate::interp::run::Gives::Fn => tr.value(&t.pipe, None).map(Gives::Value),
            _ => tr.step(&t.pipe, x, &mut out),
        };
        let x = match r.map_err(|e| format!("{}: {}: {e}", c.seq_name(t.seq), ast::show(&t.pipe)))? {
            Gives::Value(v) => Some(tr.hold(v, &mut out)),
            Gives::Passed => x,
        };
        seqs[t.seq] = (x, std::mem::take(&mut tr.names[0]));
    }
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

/// The function value of `d`, whose one parameter is its last, as an argument naming it is.
pub(crate) fn value_of(defs: &[Arc<Def>], d: &Arc<Def>) -> R<Code> {
    let mut tr = Translate::new(defs, 0);
    let last = d.sig.last.as_ref().ok_or_else(|| format!("{} without a last parameter", d.full()))?;
    let x = tr.var(last.name.into(), known(&last.ty, 0));
    let types = vec![UNTOLD; d.sig.vars() as usize];
    let call = Call { callee: Callee::Def(tr.latest(d)), types, dicts: Arc::from([]), args: vec![tr.read(x)] };
    let name = DefCall::bare(d);
    let body = Term::new(Kind::Call(call), known(&d.sig.result, 0)).from(&name);
    let f = tr.function_of(Holds::Copies, vec![x], body).from(&name);
    Ok(tr.finish(d.text, Vec::new(), Vec::new(), f.ty.clone(), f))
}

/// What a node does with the value fed to it: given the value handed on before its `@convert`,
/// which the node's arguments read, and the value it takes.
type Fill<'f, 'c> = dyn FnMut(&mut Translate<'c>, Option<VarId>, Option<VarId>, &mut Vec<Stmt>) -> R<Gives> + 'f;

impl<'c> Translate<'c> {
    fn new(defs: &'c [Arc<Def>], tys: u32) -> Translate<'c> {
        Translate { defs, tys, vars: Vec::new(), names: vec![Default::default()], frames: vec![Vec::new()], frame: 0, placed: vec![0], givens: Vec::new(), binds: 0 }
    }

    fn finish(self, module: Sym, wheres: Wheres, params: Vec<VarId>, result: Ty, mut body: Term) -> Code {
        uses(&mut body, self.vars.len(), &params);
        Code { module, tys: self.tys, wheres, vars: self.vars, params, result, body }
    }

    // Variables.

    fn var(&mut self, name: Name, ty: Ty) -> VarId {
        self.vars.push(Var { name, ty });
        self.vars.len() as VarId - 1
    }

    fn made(&mut self, ty: Ty) -> VarId {
        self.var(Sym::EMPTY.into(), ty)
    }

    fn read(&self, v: VarId) -> Term {
        Term::new(Kind::Var(v), self.vars[v as usize].ty.clone())
    }

    fn bound(&mut self, n: Name, ty: &Ty) -> VarId {
        if let Some(v) = self.names.last().expect("the names of a run").get(&n) {
            return *v;
        }
        let v = self.var(n, ty.clone());
        self.names.last_mut().expect("the names of a run").insert(n, v);
        v
    }

    fn named(&self, n: Name) -> R<VarId> {
        self.names.iter().rev().find_map(|l| l.get(&n)).copied().ok_or_else(|| format!("{n} is read before it is bound"))
    }

    fn hold(&mut self, t: Term, out: &mut Vec<Stmt>) -> VarId {
        let v = self.made(t.ty.clone());
        out.push(Stmt::Let(v, t));
        v
    }

    /// The statements `out`, then what `g` gives after a step on `x`.
    fn close(&mut self, out: Vec<Stmt>, g: Gives, x: Option<VarId>) -> Term {
        let t = match g {
            Gives::Value(t) => Some(t),
            Gives::Passed => x.map(|x| self.read(x)),
        };
        match t {
            Some(t) if out.is_empty() => t,
            t => {
                let ty = t.as_ref().map_or(Ty::Nothing, |t| t.ty.clone());
                Term::new(Kind::Block(out, t.map(Box::new)), ty)
            }
        }
    }

    // Steps.

    /// What `p` gives on `x`, in one term; `x` itself where it gives no value.
    fn value(&mut self, p: &Pipe, x: Option<VarId>) -> R<Term> {
        let mut out = Vec::new();
        let g = self.step(p, x, &mut out)?;
        Ok(self.close(out, g, x))
    }

    /// `value`, in a scope of its own where it may assign a global variable.
    fn scoped(&mut self, p: &Pipe, x: Option<VarId>) -> R<Term> {
        let binds = self.binds;
        let t = self.value(p, x)?;
        Ok(self.ended(t, binds))
    }

    fn ended(&mut self, t: Term, binds: usize) -> Term {
        if std::mem::replace(&mut self.binds, binds) == binds {
            return t;
        }
        let ty = t.ty.clone();
        Term::new(Kind::Scope(Box::new(t)), ty)
    }

    /// The step `p` on `x`, none for no previous step's output; `out` takes what runs before its
    /// value.
    fn step(&mut self, p: &Pipe, x: Option<VarId>, out: &mut Vec<Stmt>) -> R<Gives> {
        if stack_low() {
            return on_new_stack(|| self.step(p, x, out));
        }
        let read = p.as_read();
        let p = &*read;
        if x.is_none() && lacks_last(p) {
            return self.lacking(p).map(Gives::Value);
        }
        let t = match p {
            Pipe::Lit(l) => Term::new(Kind::Lit(l.clone()), l.ty().clone()),
            Pipe::Name(_) => return Ok(Gives::Passed),
            Pipe::Var(Slot::Global(i)) => Term::new(Kind::Global(*i), global_ty(*i)),
            Pipe::Var(Slot::Local(n, Held::Value)) => self.read(self.named(*n)?),
            Pipe::Var(Slot::Local(n, Held::Fn(t, cell))) => {
                let f = self.read(self.named(*n)?);
                match x {
                    Some(_) if t.one_param().is_some() => return self.called(f, cell, x, out, p),
                    _ => f,
                }
            }
            Pipe::Var(Slot::Param(i, _, cell)) => {
                let f = self.param(*i)?;
                match x {
                    Some(_) if matches!(f.ty, Ty::Fn(..)) => return self.called(f, cell, x, out, p),
                    _ => f,
                }
            }
            Pipe::Var(Slot::Given(k)) => self.read(*self.givens.get(*k).ok_or_else(|| format!("argument {k} given outside a function value"))?),
            Pipe::Var(Slot::Blank) => unreachable!("_ is read by no step"),
            Pipe::App(Fun::Def(c), args) if c.def.inline => return self.inline(c, args, x, None, out),
            Pipe::App(f, args) => return self.call(f, args, x, None, out, p),
            Pipe::Seq(ps) => return self.seq(ps, x, out),
            Pipe::Choice(c) => {
                let k = c.pick().ok_or("a reading the check did not pick")?;
                return self.step(c.reading(k)?, x, out);
            }
            Pipe::Apply(a) => return self.apply(a, x, out, p),
            Pipe::Tuple(ps, cell) => self.tuple(ps, cell, x)?,
            Pipe::FnValue(q) => self.alone(q)?,
            Pipe::Bind(Slot::Global(i), e, cell, _) => {
                let t = self.bound_value(e, cell, x)?;
                out.push(Stmt::Global(*i, t));
                self.binds += 1;
                return Ok(Gives::Passed);
            }
            Pipe::Bind(Slot::Local(n, held), e, cell, _) => {
                let t = match (held, reads(cell, Told::FEED)) {
                    (Held::Fn(t, at), Some(_)) => {
                        let t = known(&ast::held_ty(t, at), self.tys);
                        let binds = self.binds;
                        let convert = cell.joint().and_then(|j| j.convert.clone());
                        let f = self.function(e, cell, Told::FEED, convert, &t, Holds::Copies, false)?;
                        self.ended(f, binds)
                    }
                    // What an `@inline` call binds its parameter to is the argument, evaluated before.
                    _ if defs::param_local(*n) && matches!(**e, Pipe::Var(Slot::Param(..))) => self.value(e, None)?,
                    _ => self.bound_value(e, cell, x)?,
                };
                let v = self.bound(*n, &t.ty);
                out.push(Stmt::Let(v, t));
                return Ok(Gives::Passed);
            }
            Pipe::Bind(..) => return Err("a parameter is not assigned".into()),
            Pipe::Unpack(slots, e, _) => {
                let t = self.scoped(e, x)?;
                let ts = t.ty.positions().ok_or_else(|| format!("{} is {}, no tuple", ast::show(e), t.ty))?.to_vec();
                let vs = slots.iter().zip(&ts).map(|(s, ty)| match s {
                    Slot::Local(n, _) => Some(self.bound(*n, ty)),
                    _ => None,
                });
                let vs = vs.collect();
                out.push(Stmt::Unpack(vs, t));
                return Ok(Gives::Passed);
            }
        };
        Ok(Gives::Value(t.from(p)))
    }

    /// The right side `e` of an assignment, its site `cell`.
    fn bound_value(&mut self, e: &Pipe, cell: &Cell, x: Option<VarId>) -> R<Term> {
        let t = self.scoped(e, x)?;
        self.converted(t, cell, Told::FEED, cell.joint().and_then(|j| j.convert.as_ref()))
    }

    /// The steps `ps`, a scope where one may assign a global variable.
    fn seq(&mut self, ps: &[Pipe], x: Option<VarId>, out: &mut Vec<Stmt>) -> R<Gives> {
        let binds = self.binds;
        let mut inner = Vec::new();
        let g = self.steps(ps, x, &mut inner)?;
        if self.binds == binds {
            out.extend(inner);
            return Ok(g);
        }
        let passed = matches!(g, Gives::Passed);
        let t = self.close(inner, g, None);
        Ok(give(self.ended(t, binds), passed, out))
    }

    fn steps(&mut self, ps: &[Pipe], x: Option<VarId>, out: &mut Vec<Stmt>) -> R<Gives> {
        let mut now = x;
        for (i, q) in ps.iter().enumerate() {
            match self.step(q, now, out)? {
                Gives::Value(t) if i + 1 == ps.len() => return Ok(Gives::Value(t)),
                Gives::Value(t) => now = Some(self.hold(t, out)),
                Gives::Passed => {}
            }
        }
        Ok(match now {
            Some(v) if now != x => Gives::Value(self.read(v)),
            _ => Gives::Passed,
        })
    }

    /// The function value `f` called on `x` as `cell` feeds it.
    fn called(&mut self, f: Term, cell: &Cell, x: Option<VarId>, out: &mut Vec<Stmt>, p: &Pipe) -> R<Gives> {
        self.binds += 1;
        let mut f = Some(f);
        self.feed(cell, x, out, &mut |tr, _, y, _| {
            let y = tr.read(y.expect("the value fed"));
            Ok(Gives::Value(apply(f.take().expect("fed once"), vec![y])?.from(p)))
        })
    }

    /// What the parameter `i` holds.
    fn param(&mut self, i: usize) -> R<Term> {
        match self.frames[self.frame].get(i).cloned() {
            Some(Param::Var(v)) => Ok(self.read(v)),
            Some(Param::Place(p)) => {
                self.placed[self.frame] += 1;
                let here = (std::mem::replace(&mut self.frame, p.frame), std::mem::replace(&mut self.givens, p.givens.clone()));
                let f = self.fn_arg(&p.args, p.i, &p.ty, Holds::Shares, false, p.operand);
                (self.frame, self.givens) = here;
                f
            }
            None => Err(format!("parameter {i} of no function")),
        }
    }

    /// The tuple `ps`, whose positions' types the check gives at `cell`.
    fn tuple(&mut self, ps: &[(Pipe, Ty)], cell: &Cell, x: Option<VarId>) -> R<Term> {
        let ty = cell.told(|t| t.types.first().cloned()).ok_or("a tuple the check gives no type")?;
        let want = ty.positions().ok_or("a tuple of no tuple type")?;
        let mut ts = Vec::with_capacity(ps.len());
        for (i, (q, _)) in ps.iter().enumerate() {
            let held = matches!(q, Pipe::Var(Slot::Param(..) | Slot::Local(_, Held::Fn(..))));
            ts.push(match reads(cell, i) {
                Some(_) => self.function(q, cell, i, cell.wrap_arc(i), &want[i], Holds::Copies, false)?,
                None => {
                    let t = self.value(q, x.filter(|_| !held))?;
                    let t = self.converted(t, cell, i, cell.wrap_arc(i).as_ref())?;
                    self.taken(t, &want[i], Holds::Copies)
                }
            });
        }
        // The type the check gives where it is the same: those of nested tuples share their parts.
        let ty = match ts.iter().zip(want).all(|(t, w)| t.ty == *w) {
            true => ty,
            false => Ty::Tuple(ts.iter().map(|t| t.ty.clone()).collect()),
        };
        Ok(Term::new(Kind::Tuple(ts), ty))
    }

    // How a value goes on.

    /// `fill` on `x` as the check feeds the node of `cell` (`ast::Joint`).
    fn feed(&mut self, cell: &Cell, x: Option<VarId>, out: &mut Vec<Stmt>, fill: &mut Fill<'_, 'c>) -> R<Gives> {
        let (Some(j), Some(v)) = (cell.joint(), x) else { return fill(self, None, x, out) };
        let (junction, convert) = cell.told(|t| (t.junction(), t.convert(Told::FEED)));
        let mut filled = |tr: &mut Self, v: VarId, out: &mut Vec<Stmt>| match &j.convert {
            None => fill(tr, None, Some(v), out).map(|g| (g, v)),
            Some(c) => {
                let made = tr.role(c, convert.clone(), Joins { early: false, applies: false }, vec![tr.read(v)])?;
                let y = tr.hold(made, out);
                fill(tr, Some(v), Some(y), out).map(|g| (g, y))
            }
        };
        let Some(r) = &j.junction else { return filled(self, v, out).map(|(g, _)| g) };
        let sig = &role_sig(r).sig;
        let mut types = self.told(&junction, sig.vars(), &|| r.def.full().to_string())?;
        let Some((takes, gives)) = sig.params.first().and_then(|p| p.ty.one_param()) else { return Err("a junction takes its step, a function, first".into()) };
        let p = self.made(put(takes, &types));
        let mut inner = Vec::new();
        let (g, y) = filled(self, p, &mut inner)?;
        let passed = matches!(g, Gives::Passed);
        let body = self.close(inner, g, Some(y));
        // A step without a result gives what it is given, which the check leaves open.
        if let Ty::Var(k) = *gives
            && passed
        {
            types[k as usize] = body.ty.clone();
        }
        let joins = Joins { early: cell.told(|t| t.early()), applies: j.applies };
        let f = self.function_of(Holds::Shares, vec![p], body);
        let t = self.role(r, types.into_iter().collect(), joins, vec![f, self.read(v)])?;
        Ok(give(t, passed, out))
    }

    /// The call of the `@junction` or `@convert` `r` with `args`, its variables `types`; `joins` for
    /// a `@junction`.
    fn role(&mut self, r: &Arc<RoleCall>, types: Types, joins: Joins, args: Vec<Term>) -> R<Term> {
        let d = role_sig(r);
        let types = self.told(&types, d.sig.vars(), &|| r.def.full().to_string())?;
        let callee = match d.role {
            Role::Junction => Callee::Join(r.clone(), joins),
            Role::Convert => Callee::Convert(r.clone()),
        };
        let ty = put(&d.sig.result, &types);
        Ok(Term::new(Kind::Call(Call { callee, types, dicts: dicts(&r.args.cell), args }), ty))
    }

    /// `t` made by the `@convert` `r` written for the argument `i` of `cell`.
    fn converted(&mut self, t: Term, cell: &Cell, i: usize, r: Option<&Arc<RoleCall>>) -> R<Term> {
        match r {
            None => Ok(t),
            Some(r) => {
                self.role(r, cell.told(|t| t.convert(i)), Joins { early: false, applies: false }, vec![t])
            }
        }
    }

    /// `body`, what a `def` gives, made `result` by `r`, for which the check keeps no types: they
    /// follow from the two types it goes between.
    fn out(&mut self, r: &Arc<RoleCall>, body: Term, result: &Ty) -> R<Term> {
        let sig = &role_sig(r).sig;
        let mut got = vec![None; sig.vars() as usize];
        crate::ir::match_ty(&sig.last.as_ref().ok_or("a conversion takes a value")?.ty, &body.ty, &mut got);
        crate::ir::match_ty(&sig.result, result, &mut got);
        let types = got.into_iter().map(|t| t.unwrap_or(UNTOLD)).collect();
        self.role(r, types, Joins { early: false, applies: false }, vec![body])
    }

    /// The types `ts` the check says of the `n` variables of a signature.
    fn told(&self, ts: &Types, n: u32, who: &dyn std::ops::Fn() -> String) -> R<Vec<Ty>> {
        match ts.len() == n as usize {
            _ if n == 0 => Ok(Vec::new()),
            true => Ok(ts.to_vec()),
            false => Err(format!("the check does not say the types of {}", who())),
        }
    }

    // Functions.

    fn function_of(&self, holds: Holds, params: Vec<VarId>, body: Term) -> Term {
        let ps: Vec<Ty> = params.iter().map(|p| self.vars[*p as usize].ty.clone()).collect();
        let ty = Ty::function(&ps, body.ty.clone());
        Term::new(Kind::Fn(Box::new(Fn { holds, uses: Vec::new(), params, body, node: None, of: None })), ty)
    }

    /// The argument `i` of the call `args` for a function parameter of type `t`; `operand` as
    /// `Place::operand`.
    fn fn_arg(&mut self, args: &Args, i: usize, t: &Ty, holds: Holds, tail: bool, operand: Option<Option<VarId>>) -> R<Term> {
        let (q, cell) = (&args[i], &args.cell);
        let Some(on) = operand else { return self.function(q, cell, i, cell.wrap_arc(i), t, holds, tail) };
        // One given on from another operator is the function it is.
        if reads(cell, i).is_none() {
            return self.value(q, None);
        }
        if once(cell, i) {
            return self.value(q, on);
        }
        // It reads the value at the call, not the one the operator's body gives it.
        let params: Vec<VarId> = params_of(t).into_iter().map(|t| self.made(t)).collect();
        if params.is_empty() {
            return Err(format!("{} is written for a function where {t} is taken", ast::show(q)));
        }
        let placed = self.placed[self.frame];
        let body = self.scoped(q, on)?;
        let body = self.converted(body, cell, i, cell.wrap_arc(i).as_ref())?;
        Ok(self.numbered(self.function_of(holds, params, body).from(q), q, cell, i, placed))
    }

    /// The function of type `t` that `q`, written for one, is: argument `i` of `cell`, its result
    /// made by `convert`. `tail`: what gives it is evaluated where it is called.
    #[allow(clippy::too_many_arguments)]
    fn function(&mut self, q: &Pipe, cell: &Cell, i: usize, convert: Option<Arc<RoleCall>>, t: &Ty, holds: Holds, tail: bool) -> R<Term> {
        let placed = self.placed[self.frame];
        let as_it_is = |c: &Cell| convert.is_none() && c.read().is_none() && c.joint().is_none_or(|j| j.plain);
        let given = match q {
            Pipe::Var(Slot::Given(_)) => true,
            Pipe::Var(Slot::Param(_, _, c) | Slot::Local(_, Held::Fn(_, c))) if as_it_is(c) => self.value(q, None)?.ty == *t,
            _ => false,
        };
        let body = reads(cell, i) == Some(Reads::Body) && !once(cell, i);
        if given || !body && !(tail && once(cell, i)) {
            let f = self.value(q, None)?;
            let f = self.numbered(f, q, cell, i, placed);
            return Ok(self.taken(f, t, holds));
        }
        let params: Vec<VarId> = params_of(t).into_iter().map(|t| self.made(t)).collect();
        if params.is_empty() {
            return Err(format!("{} is written for a function where {t} is taken", ast::show(q)));
        }
        if holds == Holds::Copies {
            self.names.push(Default::default());
        }
        let made = match body {
            true => self.body_of(q, params.first().copied(), holds).and_then(|b| self.converted(b, cell, i, convert.as_ref())),
            false => self.value(q, None).and_then(|f| {
                let f = self.taken(f, t, holds);
                self.binds += 1;
                apply(f, params.iter().map(|v| self.read(*v)).collect())
            }),
        };
        if holds == Holds::Copies {
            self.names.pop();
        }
        Ok(self.numbered(self.function_of(holds, params, made?).from(q), q, cell, i, placed))
    }

    /// The body `q` of a function on `x`: what it assigns to a global variable holds in the scope it is
    /// called in, unless it is a sequence, or a call that lacks several parameters in a value.
    fn body_of(&mut self, q: &Pipe, x: Option<VarId>, holds: Holds) -> R<Term> {
        match &*q.as_read() {
            Pipe::Apply(a) if holds == Holds::Copies && a.takes_previous => self.scoped(q, x),
            _ => self.value(q, x),
        }
    }

    /// `f` with the number of the node it is written as, `q` for the argument `i` of `cell`, where no
    /// function of the call around is put in it since there were `placed`.
    fn numbered(&self, mut f: Term, q: &Pipe, cell: &Cell, i: usize, placed: usize) -> Term {
        if let Kind::Fn(g) = &mut f.kind
            && self.placed[self.frame] == placed
        {
            g.node = crate::host::fun::node(&q.as_read(), Some((cell.serial(), i)));
        }
        f
    }

    /// The function value `f` where one of type `want` is taken: where that is of one parameter and
    /// `f` of several, the function that calls `f` on the tuple of them it is given, or that gives the
    /// function of the others for the first one it is given.
    fn taken(&mut self, f: Term, want: &Ty, holds: Holds) -> Term {
        let (ps, _) = f.ty.params_of();
        let Some((a, _)) = want.one_param().filter(|_| ps.len() > 1) else { return f };
        let (a, whole) = (a.clone(), a.positions() == Some(ps));
        let (ps, from) = (ps.to_vec(), f.from.clone());
        let mut out = Vec::new();
        let (holds, params, body, node, of) = match f.kind {
            Kind::Fn(_) => {
                let mut f = f;
                let Kind::Fn(g) = &mut f.kind else { unreachable!("a function value written out") };
                let body = std::mem::replace(&mut g.body, Term::new(Kind::Global(0), Ty::Nothing));
                (g.holds, std::mem::take(&mut g.params), body, g.node, None)
            }
            _ => {
                let v = match f.kind {
                    Kind::Var(v) => v,
                    _ => self.hold(f, &mut out),
                };
                let params: Vec<VarId> = ps.iter().map(|t| self.made(t.clone())).collect();
                let body = apply(self.read(v), params.iter().map(|p| self.read(*p)).collect()).expect("a call with every parameter");
                self.binds += 1;
                (holds, params, body, None, Some(v))
            }
        };
        let (first, body) = match whole {
            true => {
                let x = self.made(a);
                let (ty, unpack) = (body.ty.clone(), Stmt::Unpack(params.iter().map(|v| Some(*v)).collect(), self.read(x)));
                (x, Term::new(Kind::Block(vec![unpack], Some(Box::new(body))), ty))
            }
            false => (params[0], self.function_of(Holds::Copies, params[1..].to_vec(), body)),
        };
        let mut f = self.function_of(holds, vec![first], body);
        if let Kind::Fn(g) = &mut f.kind {
            (g.node, g.of) = (node, of);
        }
        f.from = from;
        self.close(out, Gives::Value(f), None)
    }

    /// The function value with the parameters `holes` whose body `f` writes, given them.
    fn lambda(&mut self, holes: Vec<(Name, Ty)>, f: impl FnOnce(&mut Self, &[VarId], &mut Vec<Stmt>) -> R<Gives>) -> R<Term> {
        let params: Vec<VarId> = holes.into_iter().map(|(n, t)| self.var(n, t)).collect();
        self.names.push(Default::default());
        let givens = std::mem::replace(&mut self.givens, params.clone());
        let mut out = Vec::new();
        let g = f(self, &params, &mut out);
        self.givens = givens;
        self.names.pop();
        let body = self.close(out, g?, None);
        Ok(self.function_of(Holds::Copies, params, body))
    }

    /// The function value of the call `p`, which has no value to take its last parameter from.
    fn lacking(&mut self, p: &Pipe) -> R<Term> {
        let (f, args) = match p {
            Pipe::Apply(a) => return self.partial(a, p),
            Pipe::App(f, args) => (f, args),
            _ => unreachable!("a call that lacks its last parameter"),
        };
        let (name, last) = match f {
            Fun::Def(c) if c.def.inline => {
                let (ps, on, _) = self.expansion(c)?;
                let t = if c.def.step() { on } else { ps[c.def.sig.params.len()].clone() };
                (c.def.sig.last.as_ref().map_or(Sym::EMPTY, |p| p.name), t)
            }
            f => {
                let (sig, types) = self.instance(f, args)?;
                // A `case` without a result has the value it takes apart last of `params`.
                let p = sig.last.as_ref().or(sig.params.last()).ok_or("a call that lacks no parameter")?;
                (p.name, put(&p.ty, &types))
            }
        };
        let t = self.lambda(vec![(name.into(), last)], |tr, ps, out| match f {
            Fun::Def(c) if c.def.inline => tr.inline(c, args, Some(ps[0]), Some(None), out),
            f => tr.call(f, args, Some(ps[0]), Some(None), out, p),
        })?;
        Ok(t.from(p))
    }

    /// The function value of the function the call `q`, without arguments, names.
    fn alone(&mut self, q: &Pipe) -> R<Term> {
        let Pipe::App(f, args) = q else { return self.value(q, None) };
        let (sig, types) = self.instance(f, args)?;
        let holes = sig.params.iter().chain(&sig.last).map(|p| (p.name.into(), put(&p.ty, &types))).collect();
        let t = self.lambda(holes, |tr, ps, out| match f {
            Fun::Def(c) if c.def.inline => {
                let on = ps.last().copied().filter(|_| c.def.step());
                tr.body(&with_all(c)?, ps.iter().take(c.def.params.len()).map(|v| Param::Var(*v)).collect(), on, out)
            }
            f => {
                let all = ps.iter().map(|v| tr.read(*v)).collect();
                Ok(give(tr.made_call(f, args, types, all, q), sig.gives_nothing(), out))
            }
        })?;
        Ok(t.from(q))
    }

    // Calls.

    fn latest(&self, d: &Arc<Def>) -> Arc<Def> {
        match d.slot.filter(|_| d.late()).and_then(|i| self.defs.get(i)) {
            Some(l) if l.name == d.name && l.module == d.module => l.clone(),
            _ => d.clone(),
        }
    }

    /// The signature of `f` and what its variables are at the call `args`.
    fn instance(&self, f: &Fun, args: &Args) -> R<(SigOf, Vec<Ty>)> {
        let sig = match f {
            Fun::Builtin(b) => SigOf::Builtin(b.clone()),
            Fun::Def(c) => SigOf::Def(self.latest(&c.def)),
        };
        let mut types = self.told(&args.cell.told(|t| t.types.clone()), sig.vars(), &|| sig.full_name().to_string())?;
        if let Some(k) = sig.each() {
            types[k as usize] = UNTOLD;
        }
        Ok((sig, types))
    }

    /// The call of `f` with every argument, `all`, `args` those written.
    fn made_call(&mut self, f: &Fun, args: &Args, types: Vec<Ty>, all: Vec<Term>, p: &Pipe) -> Term {
        let (callee, dicts) = match f {
            Fun::Builtin(b) if crate::interp::eval::compares_structurally(b, args) => (Callee::Same(b.clone()), Arc::from([])),
            Fun::Builtin(b) => (Callee::Builtin(b.clone()), dicts(&args.cell)),
            Fun::Def(c) => (Callee::Def(self.latest(&c.def)), dicts(&args.cell)),
        };
        let ty = put(&callee.sig().result, &types);
        Term::new(Kind::Call(Call { callee, types, dicts, args: all }), ty).from(p)
    }

    /// The call of `f`, no `@inline` one, with `args` on `x`; `read`, where given, what its
    /// arguments read in place of `x`.
    fn call(&mut self, f: &Fun, args: &Args, x: Option<VarId>, read: Option<Option<VarId>>, out: &mut Vec<Stmt>, p: &Pipe) -> R<Gives> {
        if let Fun::Builtin(b) = f
            && let Some(c) = crate::types::sums::cases(b)
        {
            return self.case(f, c, args, x, read, out, p);
        }
        let (sig, types) = self.instance(f, args)?;
        let (n, nothing) = (sig.params.len(), sig.gives_nothing());
        let (written, last, fed) = match f {
            Fun::Builtin(b) => (b.last_at(args), b.last_at(args).or(b.last_fn(args)), b.takes_previous(args)),
            Fun::Def(c) => (written_at(&self.latest(&c.def), args), (args.len() > n).then_some(n), sig.last.is_some() && args.len() <= n),
        };
        // The place of a parameter that holds a function as a value, not one of the run of the call.
        let kept = match f {
            Fun::Builtin(_) => last,
            Fun::Def(c) => Some(self.latest(&c.def).params.len()),
        };
        let many = sig.params.last().is_some_and(|p| p.rep == Rep::Many);
        // Only a built-in without a result has the parameter fed among `params`.
        let fed = fed || sig.last.is_none() && nothing && (args.is_empty() && n > 0 || !many && args.len() < n);
        let x = match (x, sig.last.as_ref().or(sig.params.last())) {
            (Some(v), Some(p)) if fed => {
                let t = self.taken(self.read(v), &put(&p.ty, &types), Holds::Copies);
                Some(if matches!(t.kind, Kind::Var(_)) { v } else { self.hold(t, out) })
            }
            _ => x,
        };
        let Some(k) = written else {
            return self.feed(&args.cell, x, out, &mut |tr, before, y, out| {
                let on = read.unwrap_or(before.or(y));
                let mut all = (0..args.len()).map(|i| tr.arg(&sig, &types, args, i, (last, kept), on)).collect::<R<Vec<_>>>()?;
                if fed {
                    all.push(tr.read(y.ok_or_else(|| format!("{} is fed no value", sig.full_name()))?));
                }
                Ok(give(tr.made_call(f, args, types.clone(), all, p), nothing, out))
            });
        };
        let on = read.unwrap_or(x);
        if args.cell.joint().is_none() {
            let all = (0..args.len()).map(|i| self.arg(&sig, &types, args, i, (last, kept), on)).collect::<R<_>>()?;
            return Ok(give(self.made_call(f, args, types, all, p), nothing, out));
        }
        // The arguments before are evaluated once, before the value fed.
        let mut vals = Vec::new();
        for i in 0..k {
            let t = self.arg(&sig, &types, args, i, (last, kept), on)?;
            vals.push(match &t.kind {
                Kind::Fn(_) => Some(t),
                _ => Some(self.hold(t, out)).map(|v| self.read(v)),
            });
        }
        let l = self.value(&args[k], on)?;
        let l = self.hold(l, out);
        self.feed(&args.cell, Some(l), out, &mut |tr, _, y, out| {
            let mut all: Vec<Term> = vals.iter_mut().map(|t| t.take().expect("fed once")).collect();
            all.push(tr.read(y.expect("the value fed")));
            Ok(give(tr.made_call(f, args, types.clone(), all, p), nothing, out))
        })
    }

    /// The argument `i` of the call `args` of the signature `sig`, `types` there, on `x`; `last` the
    /// place of the one written for the last parameter, `kept` of one that is a value.
    #[allow(clippy::too_many_arguments)]
    fn arg(&mut self, sig: &Sig, types: &[Ty], args: &Args, i: usize, (last, kept): (Option<usize>, Option<usize>), x: Option<VarId>) -> R<Term> {
        let last = sig.last.as_ref().filter(|_| last == Some(i));
        let p = last.or(sig.param(i)).ok_or_else(|| format!("{} takes no argument {i}", sig.full_name()))?;
        if last.is_none() && sig.each().is_some() && i + 1 >= sig.params.len() {
            return self.value(&args[i], x.filter(|_| !args[i].is_function_value()));
        }
        if reads(&args.cell, i).is_some() {
            let holds = if kept == Some(i) { Holds::Copies } else { Holds::Shares };
            return self.fn_arg(args, i, &put(&p.ty, types), holds, p.tail, None);
        }
        let t = self.value(&args[i], x.filter(|_| !matches!(p.ty, Ty::Fn(..))))?;
        let t = self.converted(t, &args.cell, i, args.cell.wrap_arc(i).as_ref())?;
        Ok(self.taken(t, &put(&p.ty, types), if kept == Some(i) { Holds::Copies } else { Holds::Shares }))
    }

    /// The `case` `c`, the call of `f` with `args`.
    #[allow(clippy::too_many_arguments)]
    fn case(&mut self, f: &Fun, c: &crate::types::sums::Cases, args: &Args, x: Option<VarId>, read: Option<Option<VarId>>, out: &mut Vec<Stmt>, p: &Pipe) -> R<Gives> {
        use crate::types::sums::Form;
        let n = c.branches.len();
        let (sig, types) = self.instance(f, args)?;
        let result = put(&sig.result, &types);
        let x = match args.get(n) {
            None => x,
            Some(a) => {
                let t = self.value(a, read.unwrap_or(x))?;
                let t = self.converted(t, &args.cell, n, args.cell.wrap_arc(n).as_ref())?;
                Some(self.hold(t, out))
            }
        };
        self.feed(&args.cell, x, out, &mut |tr, _, y, out| {
            let of = tr.read(y.ok_or("case is fed no value")?);
            let sum = of.ty.sum().cloned().ok_or_else(|| format!("case takes apart {}, no sum", of.ty))?;
            let mut arms = Vec::new();
            for (br, a) in c.branches.iter().zip(args.iter()) {
                let carried = match br.form {
                    Form::Bare => None,
                    Form::Whole => Some(of.ty.clone()),
                    Form::Carried => Some(br.tag.and_then(|n| sum.tag(n)?).map(|t| crate::ir::unfold(t, &of.ty)).ok_or("a tag that carries no value")?),
                };
                let bind = carried.map(|t| tr.made(t));
                let body = match c.nothing {
                    false => tr.value(a, bind)?,
                    true => {
                        let mut out = Vec::new();
                        if let Gives::Value(t) = tr.step(a, bind, &mut out)? {
                            out.push(Stmt::Do(t));
                        }
                        tr.close(out, Gives::Passed, None)
                    }
                };
                arms.push(Arm { tag: br.tag.filter(|_| br.form != Form::Whole), bind, body });
            }
            let t = Term::new(Kind::Case(Box::new(Case { of, arms })), result.clone()).from(p);
            Ok(give(t, c.nothing, out))
        })
    }

    /// The application `a` on `x`.
    fn apply(&mut self, a: &Arc<Apply>, x: Option<VarId>, out: &mut Vec<Stmt>, p: &Pipe) -> R<Gives> {
        if !a.takes_previous {
            let t = match &a.head {
                Head::Call { .. } => self.partial(a, p),
                Head::Value(f, args) if args.is_empty() => self.value(f, None),
                Head::Value(..) => self.held(a, Vec::new(), x.filter(|_| a.holes.is_empty()), p),
            };
            return t.map(Gives::Value);
        }
        self.feed(&a.feed, x, out, &mut |tr, before, y, out| {
            let y = y.ok_or("a call is fed no value")?;
            let given = match a.holes.len() {
                1 => vec![y],
                n => {
                    let ts = tr.vars[y as usize].ty.positions().filter(|ts| ts.len() == n).ok_or("several parameters take a tuple")?.to_vec();
                    let vs: Vec<VarId> = ts.into_iter().map(|t| tr.made(t)).collect();
                    out.push(Stmt::Unpack(vs.iter().map(|v| Some(*v)).collect(), tr.read(y)));
                    vs
                }
            };
            let on = before.or(Some(y));
            if let Head::Value(..) = &a.head {
                let more = given.iter().map(|v| tr.read(*v)).collect();
                return tr.held(a, more, on, p).map(Gives::Value);
            }
            let givens = std::mem::replace(&mut tr.givens, given);
            let g = tr.filled(a, on, out, p);
            tr.givens = givens;
            g
        })
    }

    /// The function value `a` applies called with the arguments written, reading `x`, and `more`.
    fn held(&mut self, a: &Apply, more: Vec<Term>, x: Option<VarId>, p: &Pipe) -> R<Term> {
        let Head::Value(f, args) = &a.head else { unreachable!("a function value applied") };
        self.binds += 1;
        let f = self.value(f, None)?;
        let ps = params_of(&f.ty);
        let mut all = Vec::with_capacity(args.len() + more.len());
        for (k, (q, _)) in args.iter().enumerate() {
            let want = ps.get(k).ok_or_else(|| format!("{} takes no argument {k}", f.ty))?;
            all.push(match reads(&a.feed, k) {
                Some(_) => self.function(q, &a.feed, k, a.feed.wrap_arc(k), want, Holds::Copies, false)?,
                None if matches!(want, Ty::Fn(..)) => self.value(q, None)?,
                None => {
                    let t = self.value(q, x)?;
                    self.converted(t, &a.feed, k, a.feed.wrap_arc(k).as_ref())?
                }
            });
        }
        all.extend(more);
        if ps.len() <= all.len() {
            return Ok(apply(f, all)?.from(p));
        }
        // The arguments written are evaluated here, once.
        let mut out = Vec::new();
        for t in &mut all {
            if !matches!(t.kind, Kind::Var(_) | Kind::Lit(_)) {
                let v = self.hold(std::mem::replace(t, Term::new(Kind::Global(0), Ty::Nothing)), &mut out);
                *t = self.read(v);
            }
        }
        let params: Vec<VarId> = ps[all.len()..].iter().map(|t| self.made(t.clone())).collect();
        all.extend(params.iter().map(|v| self.read(*v)));
        let body = apply(f, all)?;
        let f = self.function_of(Holds::Copies, params, body).from(p);
        Ok(self.close(out, Gives::Value(f), None))
    }

    /// The call of the application `a` with its parameters left given, its arguments reading `on`.
    fn filled(&mut self, a: &Apply, on: Option<VarId>, out: &mut Vec<Stmt>, p: &Pipe) -> R<Gives> {
        let Head::Call { call: Pipe::App(f, args), on_set, .. } = &a.head else { return Err("an application of no call".into()) };
        let x = self.givens.last().copied().filter(|_| *on_set);
        match f {
            Fun::Def(c) if c.def.inline => self.inline(c, args, x, Some(on), out),
            f => self.call(f, args, x, Some(on), out, p),
        }
    }

    /// The function value of the parameters the application `a` lacks.
    fn partial(&mut self, a: &Arc<Apply>, p: &Pipe) -> R<Term> {
        let (f, args) = match &a.head {
            Head::Call { call: Pipe::App(f, args), .. } => (f, args),
            Head::Value(f, args) if args.is_empty() => return self.value(f, None),
            _ => return self.held(a, Vec::new(), None, p),
        };
        let given = |j: usize| args.iter().position(|q| matches!(q, Pipe::Var(Slot::Given(k)) if *k == j));
        let n = a.holes.len();
        let tys: Vec<Ty> = match f {
            Fun::Def(c) if c.def.inline => {
                let (ps, on, _) = self.expansion(c)?;
                (0..n).map(|j| given(j).and_then(|i| ps.get(i).cloned()).unwrap_or_else(|| on.clone())).collect()
            }
            f => {
                let (sig, types) = self.instance(f, args)?;
                let last = sig.last.as_ref().or(sig.params.last());
                (0..n).map(|j| given(j).and_then(|i| sig.param(i)).or(last).map_or(UNTOLD, |p| put(&p.ty, &types))).collect()
            }
        };
        let holes = a.holes.iter().zip(tys).map(|(h, t)| (h.name.into(), t)).collect();
        let t = self.lambda(holes, |tr, _, out| tr.filled(a, None, out, p))?;
        Ok(t.from(p))
    }

    // `@inline` calls.

    /// The types of the parameters of the `@inline` call `c`, of the value its body starts on and
    /// of its result.
    fn expansion(&self, c: &DefCall) -> R<(Vec<Ty>, Ty, Ty)> {
        let (ps, on, result) = c.checked().ok_or_else(|| format!("the check does not say the types of {}", c.def.full()))?;
        Ok((ps.iter().map(|t| known(t, self.tys)).collect(), known(&on, self.tys), known(&result, self.tys)))
    }

    /// The call of the `@inline` function `c` with `args` on `x`, its body put in place; `read` as
    /// for `call`.
    fn inline(&mut self, c: &Arc<DefCall>, args: &Args, x: Option<VarId>, read: Option<Option<VarId>>, out: &mut Vec<Stmt>) -> R<Gives> {
        let d = &c.def;
        let (types, ..) = self.expansion(c)?;
        let n = d.sig.params.len();
        let Some(k) = written_at(d, args) else {
            let fed = d.sig.last.is_some() && args.len() <= n;
            return self.feed(&args.cell, x, out, &mut |tr, before, y, out| {
                let on = read.unwrap_or(before.or(y));
                let mut frame = tr.frame(c, args, args.len(), &types, on, out)?;
                if fed && d.params.len() == n + 1 {
                    frame.push(Param::Var(y.ok_or_else(|| format!("{} is fed no value", d.full()))?));
                    return tr.body(&with_all(c)?, frame, on, out);
                }
                tr.body(c, frame, if d.step() { y } else { on }, out)
            });
        };
        let on = read.unwrap_or(x);
        let frame = self.frame(c, args, k, &types, on, out)?;
        let l = self.value(&args[k], on)?;
        let l = self.hold(l, out);
        self.feed(&args.cell, Some(l), out, &mut |tr, _, y, out| {
            let mut frame = frame.clone();
            if !d.step() {
                frame.extend(y.map(Param::Var));
            }
            tr.body(c, frame, if d.step() { y } else { on }, out)
        })
    }

    /// What the first `n` of `args` give the parameters of the `@inline` call `c`, read on `x`:
    /// each value evaluated here, each function put where the body reads it once.
    fn frame(&mut self, c: &DefCall, args: &Args, n: usize, types: &[Ty], x: Option<VarId>, out: &mut Vec<Stmt>) -> R<Vec<Param>> {
        let operand = infix(&c.def).then_some(x);
        let mut frame = Vec::new();
        for (i, t) in types.iter().enumerate().take(n) {
            let function = matches!(c.def.params[i].ty, Ty::Fn(..)) || reads(&args.cell, i).is_some();
            if function && !once(&args.cell, i) && read_once(&c.body, i) {
                let place = Place { args: args.clone(), i, ty: t.clone(), operand, frame: self.frame, givens: self.givens.clone() };
                frame.push(Param::Place(Arc::new(place)));
                continue;
            }
            let v = match function {
                true => self.fn_arg(args, i, t, Holds::Shares, false, operand)?,
                false => {
                    let t = self.value(&args[i], x)?;
                    self.converted(t, &args.cell, i, args.cell.wrap_arc(i).as_ref())?
                }
            };
            frame.push(Param::Var(self.hold(v, out)));
        }
        Ok(frame)
    }

    /// The body of the `@inline` call `c` with its parameters `frame`, on `on`.
    fn body(&mut self, c: &Arc<DefCall>, mut frame: Vec<Param>, on: Option<VarId>, out: &mut Vec<Stmt>) -> R<Gives> {
        let d = &c.def;
        if d.last.is_some() {
            frame.extend(on.map(Param::Var));
        }
        self.frames.push(frame);
        self.placed.push(0);
        let outer = std::mem::replace(&mut self.frame, self.frames.len() - 1);
        let g = match (d.expr || d.gives().is_some(), &*c.body) {
            (true, b) => self.scoped(b, on).map(Gives::Value),
            (false, Pipe::Seq(ps)) => self.steps(ps, on, out),
            (false, b) => self.step(b, on, out),
        };
        self.frame = outer;
        Ok(match (g?, d.sig.gives_nothing()) {
            (Gives::Value(t), true) => give(t, true, out),
            (Gives::Passed, false) => on.map_or(Gives::Passed, |v| Gives::Value(self.read(v))),
            (g, _) => g,
        })
    }
}

/// Whether the step `p` is a call that leaves its last parameter to the previous step's output:
/// where there is none the check makes it its function value (`flow`).
fn lacks_last(p: &Pipe) -> bool {
    match p {
        Pipe::Apply(a) => a.takes_previous,
        Pipe::App(Fun::Builtin(b), args) => match crate::types::sums::cases(b) {
            Some(c) => args.len() == c.branches.len(),
            None => !b.sig.is_op() && b.takes_previous(args),
        },
        Pipe::App(Fun::Def(c), args) => {
            let (d, n) = (&c.def, c.def.sig.params.len());
            !d.sig.is_op() && d.sig.last.is_some() && args.len() <= n && (d.step() || args.len() == n && d.params.len() == n + 1)
        }
        _ => false,
    }
}

/// `t` as what a step gives, run for what it does where it gives `nothing`.
fn give(t: Term, nothing: bool, out: &mut Vec<Stmt>) -> Gives {
    if nothing {
        out.push(Stmt::Do(t));
        return Gives::Passed;
    }
    Gives::Value(t)
}

fn apply(f: Term, args: Vec<Term>) -> R<Term> {
    let (ps, r) = f.ty.params_of();
    if args.len() != ps.len() {
        return Err(format!("{} called with {} arguments", f.ty, args.len()));
    }
    let ty = r.clone();
    Ok(Term::new(Kind::Apply(Box::new(f), args), ty))
}

fn params_of(t: &Ty) -> Vec<Ty> {
    t.params_of().0.to_vec()
}

fn global_ty(i: usize) -> Ty {
    crate::interp::vars::type_of(i).unwrap_or(Ty::Nothing)
}

fn role_sig(r: &RoleCall) -> &RoleSig {
    r.def.role.as_ref().expect("a role definition")
}

fn dicts(cell: &Cell) -> Arc<[DictSrc]> {
    cell.dicts().map_or_else(|| Arc::from([]), |d| d.srcs.clone())
}

fn reads(cell: &Cell, i: usize) -> Option<Reads> {
    cell.reads(i)
}

/// Whether what is written for the function argument `i` of `cell` is evaluated once and gives it.
fn once(cell: &Cell, i: usize) -> bool {
    cell.evaluated(i)
}

/// The `@inline` call `c` with a body that reads each of its parameters, those not written too.
fn with_all(c: &DefCall) -> R<Arc<DefCall>> {
    Ok(Arc::new(c.with_args(&vec![ast::given_value(); c.def.params.len()])?))
}

/// Whether the `@inline` body `p` is written to read the parameter `i` once or not at all.
fn read_once(p: &Pipe, i: usize) -> bool {
    let mut n = 0;
    !defs::any(p, false, &mut |q| {
        n += usize::from(matches!(q, Pipe::Var(Slot::Param(j, ..)) if *j == i));
        n > 1
    })
}
