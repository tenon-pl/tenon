//! The check of a pipeline by types: what each step gives, of which type, and how each value
//! is fed to the function it goes to (`infer::Infer::junction`), written into the node's cell
//! for the run (`ast::Joint`). The same walk infers the types of a function's parameters: a
//! junction whose rule depends on a type not known yet waits until a later use fixes it.

use super::ast::{Apply, Args, Cell, Choice, Fun, Head, Holds, On, Pipe, Reads, Slot, show_expr};
use crate::host::builtins::{Builtin, BuiltinRef};
use super::defs::Call;
use super::infer::{Allow, At, Fault, Infer, Inst, Kind, Left, Own, Rule, Take, TupleUse, Who};
use crate::sym::{Name, Sym};
use crate::types::{Rep, Sig, Ty};

/// The function a call calls, for the messages of its junctions.
#[derive(Clone, Copy)]
enum Callee<'a> {
    Builtin(&'a BuiltinRef),
    Def(&'a Call),
}

impl<'a> Callee<'a> {
    fn name(self) -> Sym {
        match self {
            Callee::Builtin(b) => b.name,
            Callee::Def(c) => c.def.name,
        }
    }

    /// The parameter an argument at position `i` is for, as its signature writes it.
    fn param(self, cx: &Infer, i: usize) -> String {
        match self {
            Callee::Builtin(b) => b.sig.param(i).map(|p| p.to_string()).unwrap_or_default(),
            Callee::Def(c) => def_sig(cx, c).0.param(i).map(|p| p.to_string()).unwrap_or_default(),
        }
    }

    fn params(self, cx: &Infer) -> Vec<crate::types::Param> {
        match self {
            Callee::Builtin(b) => b.sig.params.clone(),
            Callee::Def(c) => def_sig(cx, c).0.params.clone(),
        }
    }

    fn sig(self, cx: &Infer) -> String {
        match self {
            Callee::Builtin(b) => b.sig.to_string(),
            Callee::Def(c) => def_sig(cx, c).0.to_string(),
        }
    }
}

/// The parameter an argument goes to, for messages: `f takes p:TYPE`.
#[derive(Clone)]
enum Owner<'a> {
    Param(Callee<'a>, usize),
    Last(&'a Call),
    Apply(&'a Apply, Ty),
}

impl Owner<'_> {
    fn show(&self, cx: &Infer) -> String {
        match self {
            Owner::Param(c, i) => format!("{} takes {}", c.name(), c.param(cx, *i)),
            Owner::Last(c) => format!("{} takes {}", c.def.name, def_sig(cx, c).0.last.as_ref().unwrap()),
            Owner::Apply(a, t) => format!("{} takes {}", a.name(), cx.zonk(t)),
        }
    }

    /// `show` where the argument is taken as a `t`: for a parameter declared with type variables,
    /// what the call makes it.
    fn show_as(&self, cx: &Infer, t: &Ty) -> String {
        let (n, p) = match self {
            Owner::Param(c, i) => (c.name(), c.params(cx).get(*i).cloned()),
            Owner::Last(c) => (c.def.name, def_sig(cx, c).0.last.clone()),
            Owner::Apply(..) => return self.show(cx),
        };
        let t = cx.zonk(t);
        match p {
            Some(p) if p.ty.has_vars() && !t.has_vars() => format!("{n} takes {} here, for {p}", crate::types::Param { ty: t, ..p.clone() }),
            _ => self.show(cx),
        }
    }
}

/// The error where `g`, the function value of a call with no previous step's output to fill
/// it, goes where `wanted` (`size takes t:term`, `+ needs a num`).
fn no_output(cx: &Infer, g: &Ty, wanted: &str) -> String {
    format!("{} gives {} here, where {wanted} {}", cx.unfilled_name(g).unwrap_or_default(), cx.zonk(g), no_output_note(cx))
}

/// Why a step has no previous output: it starts a function's body, a module's statements or the
/// program.
pub(crate) fn no_output_note(cx: &Infer) -> String {
    match (&cx.module, cx.own.is_empty()) {
        (_, false) => "(the body starts with no previous output)".into(),
        (Some(m), true) => format!("(module {m} starts with no previous output)"),
        (None, true) => "(the program starts with no previous output)".into(),
    }
}

/// Whether messages name `t` by a noun, `a NAME` (`a num`, `a term`): a foreign type without
/// parameters, which an error for a value given where it is read says the value is not.
fn noun(cx: &Infer, t: &Ty) -> bool {
    matches!(&cx.resolve(t), Ty::Foreign(_, ts) if ts.is_empty())
}

/// `, not a NAME` where `t` is a type `noun` names, else nothing.
fn not_what(cx: &Infer, t: &Ty) -> String {
    match noun(cx, t) {
        true => format!(", not {}", what(cx, t)),
        false => String::new(),
    }
}

/// `a gives g` where `w` is taken, the place declared a type variable where `equal`.
fn step_gives(cx: &Infer, a: &Pipe, g: &Ty, w: &Ty, equal: bool) -> String {
    let write = match write_suffix(cx, a, w) {
        s if equal && s.is_empty() && !cx.zonk(w).has_vars() => format!(": write a value of type {}", cx.zonk(w)),
        s => s,
    };
    format!("{} gives {}{}{write}", super::ast::stage(a), cx.zonk(g), not_what(cx, w))
}

/// `start` (`no_output_note`) where `a` gives the function value `g` because it is a call with no
/// previous output.
pub(crate) fn at_start(cx: &Infer, a: &Pipe, g: &Ty, start: Option<&str>) -> String {
    match (start, a, cx.resolve(g)) {
        (Some(s), Pipe::App(..) | Pipe::Apply(_), Ty::Fn(..)) => format!(" {s}"),
        _ => String::new(),
    }
}

/// A value of type `t`, for messages: `a num`, `[num]`, ...
fn what(cx: &Infer, t: &Ty) -> String {
    match &cx.resolve(t) {
        Ty::Fn(..) if cx.zonk(t).no_result() => "a function without a result, which is no value".into(),
        Ty::Fn(..) => "a function".into(),
        Ty::Nothing => "no value".into(),
        Ty::Foreign(e, ts) if ts.is_empty() => crate::types::with_article(&e.shown()),
        t => cx.zonk(t).to_string(),
    }
}

/// The error where the step after one that gives `given` (`f gives num`, `f got 1 of its 2
/// arguments, so it gives num->num`) does not take it (`g takes t:term`).
pub(crate) fn mismatch(given: &str, takes: &str) -> String {
    format!("{given}; {takes}")
}

/// The error where `e` gives `g`, of a type with a `@default` (`X?`), where what it holds is
/// needed.
fn opt_needed(cx: &Infer, e: &str, g: &Ty) -> String {
    let g = cx.zonk(g);
    let x = crate::types::sums::defaulted(&g).map_or_else(|| g.clone(), |(x, _)| x);
    let x = crate::types::with_article(&x.to_string());
    format!("{e} gives {g}, where {x} is needed: {}", write_default(cx, &g, e))
}

/// `; write 3u8` where `e` is a number written without a suffix and one gives it the type `w`,
/// else nothing.
fn write_suffix(cx: &Infer, e: &Pipe, w: &Ty) -> String {
    match e {
        Pipe::Lit(l) => super::elab::suffixed(l, &cx.zonk(w)).map_or_else(String::new, |s| format!("; write {s}")),
        _ => String::new(),
    }
}

/// `write_suffix` of the one of the sides `args`, giving `g0` and `g1`, that a suffix gives the
/// type of the other.
fn write_side(cx: &Infer, args: &[Pipe], g0: &Ty, g1: &Ty) -> String {
    let first = write_suffix(cx, &written(&args[0]), g1);
    if first.is_empty() { write_suffix(cx, &written(&args[1]), g0) } else { first }
}

/// The hint that writes the `@default` of the type of `g` around `e`: `write (else D e)`.
fn write_default(cx: &Infer, g: &Ty, e: &str) -> String {
    let g = cx.zonk(g);
    let f = crate::types::sums::defaulted(&g).map_or_else(String::new, |(_, f)| crate::parse::names::shown(f.module, f.name));
    format!("write ({f} D {e})")
}

/// `t` with fresh variables of `cx` for its type variables.
pub(crate) fn fresh_vars(cx: &mut Infer, t: &Ty) -> Ty {
    match t.has_vars() {
        true => seed(cx, t),
        false => t.clone(),
    }
}

/// Whether the types `a` and `b`, their variables apart, can be the same type.
pub(crate) fn unifiable(a: &Ty, b: &Ty) -> bool {
    let mut cx = Infer::none();
    let a = fresh_vars(&mut cx, a);
    let b = fresh_vars(&mut cx, b);
    cx.unify(&a, &b)
}

/// The most general type both `a` and `b` are instances of, their variables apart; `None`
/// where they do not unify.
pub(crate) fn meet(a: &Ty, b: &Ty) -> Option<Ty> {
    let mut cx = Infer::none();
    let a = fresh_vars(&mut cx, a);
    let b = fresh_vars(&mut cx, b);
    cx.unify(&a, &b).then(|| cx.zonk(&a))
}

/// Whether a value of type `have` goes where `want` is taken, the type variables of either
/// taken as unknown types: a function as a junction converts it.
pub(crate) fn fits(have: &Ty, want: &Ty) -> bool {
    let mut cx = Infer::none();
    let have = fresh_vars(&mut cx, have);
    let want = fresh_vars(&mut cx, want);
    match (&have, &want) {
        (Ty::Fn(..), Ty::Fn(..)) => cx.fn_fits(&have, &want),
        _ => cx.fits(&have, &want, false),
    }
}

/// Whether `a`, where a function is taken, is a function written alone, which is its function
/// value; not an `@inline` one, whose body is put in place.
fn bare(a: &Pipe) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| bare(a));
    }
    let given = |args: &[Pipe]| args.iter().all(|q| matches!(q, Pipe::Var(Slot::Given(_))));
    let inline = |f: &Fun| matches!(f, Fun::Def(c) if c.def.inline);
    match a {
        Pipe::App(f, args) => args.is_empty() && !inline(f),
        Pipe::Apply(x) => match &x.head {
            Head::Call { call: Pipe::App(f, args), .. } => given(args) && !inline(f),
            Head::Value(f, args) => args.is_empty() && bare(f),
            _ => false,
        },
        Pipe::Var(Slot::Param(..) | Slot::Local(_, Holds::Fn(..))) => true,
        _ => false,
    }
}

/// The signature of a call of the `def` `c`; for a call of the function whose body is
/// checked, with the types it has there, and true.
fn def_sig<'c>(cx: &Infer, c: &'c Call) -> (std::borrow::Cow<'c, Sig>, bool) {
    let s = super::defs::sig_ref(&c.def);
    let Some(own) = cx.own.iter().find(|o| c.def.is_full(o.full)) else {
        let ws = c.def.wheres.get();
        return match ws.is_empty() {
            true => (std::borrow::Cow::Borrowed(s), false),
            false => (std::borrow::Cow::Owned(Sig { wheres: ws, ..s.clone() }), false),
        };
    };
    let mut s = crate::types::Sig { settles: Default::default(), ..s.clone() };
    let k = s.params.len();
    let (params, previous) = match own.params.len() {
        n if n == k => (&own.params[..], own.last.clone()),
        n if n == k + 1 && s.last.is_some() => (&own.params[..k], own.params[k].clone()),
        _ => return (std::borrow::Cow::Owned(s), false),
    };
    for (p, t) in s.params.iter_mut().zip(params) {
        p.ty = cx.zonk(t);
    }
    if let Some(i) = s.last.as_mut() {
        i.ty = cx.zonk(&previous);
    }
    s.result = cx.zonk(&own.result);
    (std::borrow::Cow::Owned(s), true)
}

/// What the step `p` gives on a value of type `previous` (`Ty::Nothing` where the step has no
/// previous output: the top level of a program before a step gives a value).
pub(crate) fn step<'a>(cx: &mut Infer<'a>, p: &'a Pipe, previous: &Ty) -> Result<Ty, String> {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| step(cx, p, previous));
    }
    let t = match p {
        Pipe::Seq(ps) => {
            let mut t = previous.clone();
            for (i, q) in ps.iter().enumerate() {
                t = step(cx, q, &t).map_err(|e| {
                    let mut kinds = super::check::Previous::default();
                    let before = ps[..i].iter().rfind(|q| kinds.kind(q) != crate::interp::eval::StepKind::Nothing);
                    fn_given(cx, before, e)
                })?;
            }
            Ok(t)
        }
        Pipe::App(Fun::Builtin(b), args) if b.sig.is_op() => {
            expression(cx, previous, p, &args.cell, |cx, on| infix_call(cx, b, args, on, p))
        }
        Pipe::App(Fun::Builtin(b), args) => builtin_call(cx, b, args, previous, None),
        Pipe::App(Fun::Def(c), args) => def_call(cx, c, args, previous, p),
        Pipe::Tuple(ps, cell) => positions(cx, ps, cell.clone(), previous, None),
        Pipe::Unpack(slots, e, written) => {
            let want = match written.as_deref() {
                Some(w) => {
                    let w = fresh_vars(cx, w);
                    for (x, t) in slots.iter().zip(w.positions().expect("a tuple type")) {
                        if let Slot::Local(n, _) = x {
                            holds_written(cx, *n, t)?;
                        }
                    }
                    Some(w)
                }
                None => None,
            };
            let t = match &want {
                Some(w) => value_as(cx, e, w, previous, |_| format!("{} is bound", super::ast::shown_names(slots, written)))?,
                None => value_step(cx, e, previous, |_| format!("{} is bound", super::ast::shown_names(slots, written)))?,
            };
            let mut takes = Vec::new();
            for (i, x) in slots.iter().enumerate() {
                match x {
                    Slot::Local(n, _) if super::ast::written_at(written, i).is_some_and(|t| !t.is_hole()) => {
                        let want = want.as_ref().and_then(|w| w.positions()?.get(i)).expect("a type written").clone();
                        takes.push((i, Take::Typed(*n, bind_typed(cx, x, &want)?)));
                    }
                    Slot::Local(n, Holds::Value) => {
                        let v = cx.fresh();
                        match cx.bound_before(*n, &v)? {
                            None => {
                                cx.bind_local(*n, v.clone());
                                takes.push((i, Take::New(v)));
                            }
                            Some(had) => takes.push((i, Take::Again(*n, had))),
                        }
                    }
                    _ => {}
                }
            }
            cx.tuple_use(TupleUse { ty: t, takes, slots, written, of: e })?;
            Ok(previous.clone())
        }
        Pipe::Var(Slot::Local(n, Holds::Value)) => match param_value(cx, n) {
            Some(t) => Ok(t),
            None => Ok(cx.local(*n).unwrap_or_else(|| cx.fresh())),
        },
        Pipe::Var(Slot::Param(i, _, cell)) => param_step(cx, *i, previous, cell.clone()),
        Pipe::Var(Slot::Local(n, Holds::Fn(written, cell))) => {
            let t = &cx.fn_held(*n, written);
            match t {
                _ if matches!(cx.resolve(previous), Ty::Nothing) => Ok(cx.unfilled(&n.written(), t)),
                t if written.one_param().is_some() && let Some((a, r)) = t.one_param() => {
                    cx.site(Kind::Filled, None, || n.written().to_string());
                    let why = move |cx: &Infer, _, g: &Ty, a: &Ty| {
                        Some(format!("{} takes {a}; here it gets {}", n.written(), what(cx, g)))
                    };
                    cx.junction(Rule::Last, previous, a, r, At::Feed(cell.clone()), Allow::Any, None, why)
                }
                t => Ok(t.clone()),
            }
        }
        Pipe::Var(Slot::Global(i)) => Ok(global_type(cx, *i)),
        Pipe::Var(Slot::Given(_)) => Ok(cx.fresh()),
        Pipe::Var(Slot::Blank) => unreachable!("_ is read by no step"),
        Pipe::Bind(x @ Slot::Local(n, Holds::Value), q, cell, Some(w)) if !w.is_hole() => {
            let want = fresh_vars(cx, w);
            holds_written(cx, *n, &want)?;
            bind_value(cx, n.written().to_string(), q, &want, previous, cell)?;
            bind_typed(cx, x, &want)?;
            Ok(previous.clone())
        }
        Pipe::Bind(Slot::Local(n, Holds::Value), q, cell, _) => {
            let t = match cx.held(*n) {
                Some(had) => value_as(cx, q, &had, previous, |_| format!("{} is bound", n.written()))?,
                None => value_step(cx, q, previous, |_| format!("{} is bound", n.written()))?,
            };
            if let Some(had) = cx.bound_before(*n, &t)? {
                let n = n.written().to_string();
                let shown = n.clone();
                cx.site(Kind::Value, None, move || shown.clone());
                cx.rebind(&had, &t, At::Feed(cell.clone()), bound_error(n, q))?;
                return Ok(previous.clone());
            }
            if cx.unfilled_name(&t).is_some() {
                let f = cx.zonk(&t);
                if f.no_result() {
                    return Err(format!("{} gives {f}, which is no value, where {} is bound", super::ast::stage(q), n.written()));
                }
                return Err(format!("{} gives {f}, a function value: a variable holds one where a function type is written for it, as in {}:{} = ...", super::ast::stage(q), n.written(), f.writable()));
            }
            cx.bind_local(*n, t);
            Ok(previous.clone())
        }
        Pipe::Bind(Slot::Local(n, Holds::Fn(t, at)), q, ..) if super::ast::is_given(q) => {
            let t = bind_fn(cx, *n, t)?;
            if !cx.fn_runs_as(previous, &t) {
                return Err(format!("{} holds {}; the value it is bound to is {}", n.written(), cx.zonk(&t), cx.zonk(previous)));
            }
            cx.record(at, &t);
            Ok(previous.clone())
        }
        Pipe::Bind(Slot::Local(n, Holds::Fn(written, at)), q, cell, _) if written.reads_given() => {
            let t = bind_fn(cx, *n, written)?;
            let Ty::Fn(a, r) = &t else { unreachable!("a function type") };
            let held = t.clone();
            fn_arg(cx, q, a, r, At::Feed(cell.clone()), move |cx, _| format!("{} holds {}", n.written(), cx.zonk(&held)))?;
            cx.record(at, &t);
            Ok(previous.clone())
        }
        Pipe::Bind(Slot::Local(n, Holds::Fn(t, at)), q, ..) => {
            let g = step(cx, q, previous)?;
            let t = bind_fn(cx, *n, t)?;
            if !cx.fn_runs_as(&g, &t) {
                return Err(format!("{} holds {}; {} gives {}", n.written(), cx.zonk(&t), super::ast::stage(q), cx.zonk(&g)));
            }
            cx.record(at, &t);
            Ok(previous.clone())
        }
        Pipe::Bind(Slot::Global(i), e, cell, w) => {
            let shown = crate::interp::vars::var(*i).shown();
            match (crate::interp::vars::type_of(*i), w) {
                (Some(had), _) => bind_value(cx, shown, e, &had, previous, cell)?,
                (None, Some(w)) if !w.is_hole() => {
                    let want = fresh_vars(cx, w);
                    bind_value(cx, shown, e, &want, previous, cell)?;
                    cx.defined = Some(want);
                }
                _ => cx.defined = Some(value_step(cx, e, previous, |_| format!("{shown} is bound"))?),
            }
            Ok(previous.clone())
        }
        Pipe::Bind(..) => unreachable!("a parameter is not assigned"),
        Pipe::Apply(a) => apply(cx, a, previous),
        Pipe::Choice(c) => previous_choice(cx, c, previous),
        Pipe::Lit(l) => Ok(l.ty().clone()),
        Pipe::Name(_) => Ok(previous.clone()),
        Pipe::FnValue(f) => match &**f {
            Pipe::App(Fun::Builtin(b), args) => {
                let inst = cx.instance(&b.sig);
                cx.tell_call(&args.cell, &inst, None);
                if b.constrained {
                    cx.wants(&inst, args.cell.clone(), || Who::Named(crate::sym::Full::new(b.module, b.name)));
                }
                if let Some(p) = b.sig.params.last().filter(|_| b.sig.each().is_some()) {
                    cx.wants_each_last(&b.sig, &inst.ty(&p.ty), args.cell.clone(), || b.shown());
                }
                Ok(inst.ty(&fn_type(&b.sig)).into_owned())
            }
            Pipe::App(Fun::Def(c), args) => match def_sig(cx, c) {
                (s, true) => {
                    wants_call(cx, c, &Inst::plain(&s), true, args.cell.clone());
                    Ok(fn_type(&s))
                }
                (s, false) => {
                    let inst = cx.instance(&s);
                    cx.tell_call(&args.cell, &inst, None);
                    if !c.def.inline {
                        wants_call(cx, c, &inst, false, args.cell.clone());
                    }
                    Ok(inst.ty(&fn_type(&s)).into_owned())
                }
            },
            _ => Ok(cx.fresh()),
        },
    }?;
    if cx.record
        && let Some(c) = p.cell()
    {
        cx.nodes.push((c, t.clone(), cx.body));
    }
    Ok(t)
}

/// The expression `e`, a call written with an operator whose cell is `cell`, given a value of
/// type `previous` and checked by `f` on the value it takes (`Infer::end_expression`).
fn expression<'a>(
    cx: &mut Infer<'a>, previous: &Ty, e: &'a Pipe, cell: &Cell,
    f: impl FnOnce(&mut Infer<'a>, &Ty) -> Result<Ty, String>,
) -> Result<Ty, String> {
    if matches!(cx.resolve(previous), Ty::Nothing) || cx.in_expression(previous) {
        return f(cx, previous);
    }
    let on = cx.start_expression();
    let t = f(cx, &on);
    let why = move |cx: &Infer, _, g: &Ty, p: &Ty| {
        Some(format!("{} takes {}; here it gets {}", show_expr(e, 0), cx.zonk(p), what(cx, g)))
    };
    cx.end_expression(previous, t, At::Feed(cell.clone()), || show_expr(e, 0), why)
}

/// The error `e` of a step given a function value by the step `before`, as that step says
/// what it gives: `f1 got 2 of its 3 arguments, so it gives ...; f2 takes g:[term]`.
pub(crate) fn fn_given(cx: &Infer, before: Option<&Pipe>, e: String) -> String {
    let Some((takes, _)) = e.split_once("; here it gets a function") else { return e };
    if let Some(Pipe::Var(Slot::Local(n, Holds::Fn(t, _)))) = before {
        return format!("{} gives {} here, where {takes} {}", n.written(), cx.zonk(&cx.local(*n).unwrap_or_else(|| t.clone())), no_output_note(cx));
    }
    let Some(p) = before.filter(|p| super::elab::gives_fn(p).is_some()) else { return e };
    match p {
        Pipe::Apply(a) if a.unfilled() => format!("{}, where {takes} {}", super::elab::says_fn(p), no_output_note(cx)),
        p => mismatch(&super::elab::says_fn(p), takes),
    }
}

/// What the steps `c` after a call that may give no value give on `previous`: those read
/// without a previous step's output where that is none, else those read with one; once that is
/// known, as the group's bodies are checked (`Infer::choose`). An argument's readings are
/// picked where the call is checked (`chosen`).
fn previous_choice<'a>(cx: &mut Infer<'a>, c: &'a Choice, previous: &Ty) -> Result<Ty, String> {
    if c.on == On::Arg {
        return Err(format!("internal error: the argument {} is read apart from its call", super::ast::show(&Pipe::Choice(std::sync::Arc::new(c.clone())))));
    }
    if let Some(k) = previous_reading(cx, previous) {
        c.picked.set_pick(k);
        return step(cx, c.reading(k)?, previous);
    }
    if cx.reader == 0 {
        c.readings.iter().flatten().for_each(|q| cx.binds_first(q));
    }
    let out = cx.fresh();
    let (on, gives) = (previous.clone(), out.clone());
    cx.wait(previous.clone(), previous_reading, |_, _| Left::Last(Choice::PREVIOUS), Box::new(move |cx, k| {
        c.picked.set_pick(k);
        let q = c.reading(k)?;
        let t = step(cx, q, &on)?;
        match cx.unify_step(&gives, &t) {
            true => Ok(()),
            false => Err(format!("{} gives {}, where {} is taken", super::ast::stage(q), cx.zonk(&t), cx.zonk(&gives))),
        }
    }));
    Ok(out)
}

/// Whether a step on a value of type `t` has a previous step's output: `None` while `t` is not
/// known.
fn previous_reading(cx: &Infer, t: &Ty) -> Option<usize> {
    match cx.resolve(t) {
        Ty::Var(_) => None,
        Ty::Nothing => Some(Choice::NO_PREVIOUS),
        _ => Some(Choice::PREVIOUS),
    }
}

/// What the step `p`, written where a value is taken (`wanted`, `id takes x:a`), gives on
/// `previous`; an error where it gives none.
fn value_step<'a>(cx: &mut Infer<'a>, p: &'a Pipe, previous: &Ty, wanted: impl FnOnce(&Infer) -> String) -> Result<Ty, String> {
    if let Some(f) = super::ast::no_value_of(p) {
        return Err(format!("{f} gives no value, where {}", wanted(cx)));
    }
    if let Pipe::App(Fun::Def(c), _) = p
        && c.def.open
    {
        let r = def_sig(cx, c).0.result.clone();
        let error = format!("{} gives no value, where {}", c.def.shown(), wanted(cx));
        match cx.resolve(&r) {
            Ty::Nothing => return Err(error),
            Ty::Var(_) => {
                let decide = |cx: &Infer, r: &Ty| match cx.resolve(r) {
                    Ty::Var(_) => None,
                    Ty::Nothing => Some(0),
                    _ => Some(1),
                };
                cx.wait(r, decide, |_, _| Left::Last(1), Box::new(move |_, k| if k == 0 { Err(error) } else { Ok(()) }));
            }
            _ => {}
        }
        return step(cx, p, previous);
    }
    let t = step(cx, p, previous)?;
    match p {
        _ if matches!(cx.resolve(&t), Ty::Nothing) => Err(format!("{} gives no value, where {}", super::ast::stage(p), wanted(cx))),
        Pipe::FnValue(f) if let Some(n) = super::ast::no_value_of(f) => Err(format!("{n} has no result, and a function without a result is no value, where {}", wanted(cx))),
        _ => Ok(t),
    }
}

/// What the argument `p` written for a parameter of type `want` gives on `previous`: a tuple
/// written out has its positions read by those of `want`, each the place of a value.
fn value_as<'a>(cx: &mut Infer<'a>, p: &'a Pipe, want: &Ty, previous: &Ty, wanted: impl FnOnce(&Infer) -> String) -> Result<Ty, String> {
    match p {
        Pipe::Tuple(..) => tuple_as(cx, p, want, previous),
        p => value_step(cx, p, previous, wanted),
    }
}

/// What the position or argument `p` read for the type `want` gives on `previous`.
fn tuple_as<'a>(cx: &mut Infer<'a>, p: &'a Pipe, want: &Ty, previous: &Ty) -> Result<Ty, String> {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| tuple_as(cx, p, want, previous));
    }
    match (p, &cx.resolve(want)) {
        (Pipe::Tuple(ps, cell), Ty::Tuple(ws)) if ps.len() == ws.len() && !cx.declared_var(want) => {
            let t = positions(cx, ps, cell.clone(), previous, Some(ws))?;
            if cx.record {
                cx.nodes.push((cell.clone(), t.clone(), cx.body));
            }
            Ok(t)
        }
        _ => value_step(cx, p, previous, |_| POSITION.into()),
    }
}

/// What the body `p` of a function whose result is `want` gives on `previous`.
fn value_body<'a>(cx: &mut Infer<'a>, p: &'a Pipe, want: &Ty, previous: &Ty) -> Result<Ty, String> {
    match p {
        Pipe::Tuple(..) => tuple_as(cx, p, want, previous),
        p => step(cx, p, previous),
    }
}

/// What a position of a tuple takes, for errors.
const POSITION: &str = "a position of the tuple takes a value";

/// The type of the function value of `s`: its parameters, its last parameter last, to its result.
pub(crate) fn fn_type(s: &Sig) -> Ty {
    let ps: Vec<Ty> = s.params.iter().chain(&s.last).map(|p| p.ty.clone()).collect();
    Ty::function(&ps, s.result.clone())
}

/// Checks `q`, which gives the variable `n` of type `want` its value, as an argument of a
/// parameter of that type; the `@convert` it takes is written at `cell`.
fn bind_value<'a>(cx: &mut Infer<'a>, n: String, q: &'a Pipe, want: &Ty, previous: &Ty, cell: &Cell) -> Result<(), String> {
    let t = value_as(cx, q, want, previous, |_| format!("{n} is bound"))?;
    let shown = n.clone();
    cx.site(Kind::Value, None, move || shown.clone());
    cx.junction(Rule::Arg, &t, want, want, At::Feed(cell.clone()), Allow::Whole, None, bound_error(n, q))?;
    Ok(())
}

/// The error where `q` gives the variable `n` a value that is not of the type it holds.
fn bound_error<'a>(n: String, q: &'a Pipe) -> impl Fn(&Infer<'a>, Fault, &Ty, &Ty) -> Option<String> + 'a {
    move |cx, f, g, w| {
        let (g, w) = (cx.zonk(g), cx.zonk(w));
        if matches!(g, Ty::Var(_)) {
            return Some(format!("{n} holds {w}"));
        }
        let held = super::elab::holds_other(&n, &w, &g);
        if super::ast::is_given(q) {
            return Some(held);
        }
        let e = show_expr(q, 0);
        let write = if f == Fault::Default { format!("; {}", write_default(cx, &g, &e)) } else { write_suffix(cx, q, &w) };
        Some(format!("{held}: {e} gives {g}{write}"))
    }
}

/// An error where the local variable `n` is bound before to a type other than `t`, the one
/// written for it now; the two made one.
fn holds_written(cx: &mut Infer, n: Name, t: &Ty) -> Result<(), String> {
    match cx.bound_before(n, t)? {
        Some(had) if !cx.same_type(&had, t) => Err(super::elab::holds_other(&n.written(), &cx.zonk(&had), &cx.zonk(t))),
        _ => Ok(()),
    }
}

/// Binds the local variable `x` to a value of the type `t` written for it (`holds_written`);
/// `t`.
fn bind_typed(cx: &mut Infer, x: &Slot, t: &Ty) -> Result<Ty, String> {
    if let Slot::Local(n, holds) = x {
        // What gives its value may have bound it.
        holds_written(cx, *n, t)?;
        if cx.local(*n).is_none() {
            if matches!(holds, Holds::Fn(..)) {
                cx.fns.insert((cx.body, *n));
            }
            cx.bind_local(*n, t.clone());
        }
    }
    Ok(t.clone())
}

/// Binds the function variable `n`, its type written as `t`; its type: that of its earlier
/// binding where there is one, which `t` must be too.
fn bind_fn(cx: &mut Infer, n: Name, t: &Ty) -> Result<Ty, String> {
    let had = cx.local(n);
    let t = match &had {
        Some(_) => fresh_vars(cx, t),
        None => cx.fn_held(n, t),
    };
    match had {
        Some(had) if !cx.same_type(&had, &t) => Err(format!("{} holds {}, so it cannot be bound to {}", n.written(), cx.zonk(&had), cx.zonk(&t))),
        _ => Ok(t),
    }
}

/// Why the value `e`, which gives `g`, does not go where `w` is read (`wanted`): an `X?` where an
/// `X` goes, what a call gave through a junction where what the step gives goes, or a value of
/// another type.
fn value_error(cx: &Infer, f: Fault, g: &Ty, w: &Ty, e: &Pipe, wanted: &str) -> String {
    match e {
        e if f == Fault::Default => opt_needed(cx, &show_expr(e, 0), g),
        _ if f == Fault::NoPrevious => no_output(cx, g, wanted),
        _ if let Some(m) = mapped(cx, e, g, w) => m,
        Pipe::Apply(a) if a.unfilled() => format!("{} gives {} here, where {wanted} {}", a.name(), cx.zonk(g), no_output_note(cx)),
        Pipe::Apply(_) if matches!(cx.resolve(g), Ty::Fn(..)) => mismatch(&super::elab::says_fn(e), wanted),
        Pipe::Var(Slot::Local(n, _)) => format!("{} holds {}, not {}", n.written(), cx.zonk(g), what(cx, w)),
        Pipe::Var(Slot::Global(i)) => format!("{} holds {}, not {}", crate::interp::vars::var(*i).shown(), cx.zonk(g), what(cx, w)),
        e => format!("{} gives {}, not {}{}", show_expr(e, 0), cx.zonk(g), what(cx, w), write_suffix(cx, e, w)),
    }
}

/// The error where the call `e` gave `g` through a junction that does not apply the step
/// whole, and what the step gives there, by the junction's signature, is the `w` taken: write
/// the step on one value of what the junction was given.
fn mapped(cx: &Infer, e: &Pipe, g: &Ty, w: &Ty) -> Option<String> {
    let g = cx.zonk(g);
    let w = cx.zonk(w);
    let fed = |j: Option<&super::ast::Joint>, p: Option<&Ty>| {
        let j = j.filter(|j| !j.applies)?.junction.as_ref()?;
        let (x, given) = stepped(&j.def, &g, p)?;
        unifiable(&x, &w).then_some(given)
    };
    match e {
        Pipe::App(Fun::Builtin(b), args) if b.sig.last.is_some() => {
            let given = fed(args.cell.joint(), b.sig.last.as_ref().map(|i| &i.ty))?;
            Some(element(b, &args[..written_last_at(b, args).unwrap_or(args.len())], &given))
        }
        Pipe::App(Fun::Def(c), args) => {
            let given = fed(args.cell.joint(), def_sig(cx, c).0.last.as_ref().map(|i| &i.ty))?;
            def_element(cx, c, &given)
        }
        Pipe::Seq(ps) => ps.last().and_then(|q| mapped(cx, q, &g, &w)),
        // A name written alone is the same call as the name in parentheses.
        Pipe::Apply(a) => match &a.head {
            Head::Call { written: Pipe::App(Fun::Builtin(b), args), .. } if b.sig.last.is_some() => Some(element(b, args, &fed(a.feed.joint(), b.sig.last.as_ref().map(|i| &i.ty))?)),
            Head::Call { written: Pipe::App(Fun::Def(c), _), .. } => def_element(cx, c, &fed(a.feed.joint(), def_sig(cx, c).0.last.as_ref().map(|i| &i.ty))?),
            _ => None,
        },
        _ => None,
    }
}

/// By the signature of the `@junction` `j`, which gives `g` and runs a step that takes `p`: what
/// the step gives, and what the junction is given (its last parameter); their variables bound by
/// matching the junction's result with `g` and its step's parameter with `p` where `p` holds
/// no variable.
fn stepped(j: &crate::sema::defs::Def, g: &Ty, p: Option<&Ty>) -> Option<(Ty, Ty)> {
    let sig = j.role.as_ref()?.sig();
    let Ty::Fn(a, b) = &sig.params.first()?.ty else { return None };
    let mut binds = Vec::new();
    if !bound(&sig.result, g, &mut binds) || p.is_some_and(|p| !p.has_vars() && !bound(a, p, &mut binds)) {
        return None;
    }
    let of = |t: &Ty| {
        t.walk(0, &mut |t, _| match t {
            Ty::Var(k) => Some(binds.get(*k as usize).cloned().flatten().unwrap_or(Ty::Var(*k))),
            _ => None,
        })
    };
    Some((of(b), of(&sig.last.as_ref()?.ty)))
}

/// Whether `t` is an instance of `pat`, its variables bound in `binds`.
fn bound(pat: &Ty, t: &Ty, binds: &mut Vec<Option<Ty>>) -> bool {
    match (pat, t) {
        (Ty::Var(k), t) => {
            let k = *k as usize;
            if binds.len() <= k {
                binds.resize(k + 1, None);
            }
            match &binds[k] {
                Some(u) => u == t,
                None => {
                    binds[k] = Some(t.clone());
                    true
                }
            }
        }
        (Ty::Foreign(e, ps), Ty::Foreign(f, qs)) => e == f && ps.len() == qs.len() && ps.iter().zip(qs.iter()).all(|(p, q)| bound(p, q, binds)),
        (Ty::Tuple(ps), Ty::Tuple(qs)) => ps.len() == qs.len() && ps.iter().zip(qs.iter()).all(|(p, q)| bound(p, q, binds)),
        (Ty::Fn(a, b), Ty::Fn(c, d)) => bound(a, c, binds) && bound(b, d, binds),
        (Ty::Returned(a), Ty::Returned(b)) => bound(a, b, binds),
        (Ty::Sum(a), Ty::Sum(b)) | (Ty::Rec(a), Ty::Rec(b)) => a.same_def(b) && a.args.iter().zip(b.args.iter()).all(|(p, q)| bound(p, q, binds)),
        (p, t) => p == t,
    }
}

/// The error where the function of the call `c` is given `g` where it takes one value.
fn def_element(cx: &Infer, c: &Call, g: &Ty) -> Option<String> {
    let d = &c.def;
    let sig = def_sig(cx, c).0;
    let last = sig.last.as_ref()?;
    Some(format!("{} takes {last} and gives {}; here it gets {g}: write ({} X), X {} of it", d.name, sig.result, d.name, one_of(Some(&last.ty))))
}

/// `one T` for the type `p` of a value a step takes, `one value` where it is not known.
fn one_of(p: Option<&Ty>) -> String {
    match p {
        Some(p) if !p.has_vars() => format!("one {p}"),
        _ => "one value".into(),
    }
}

/// The check of the call `e` of the built-in `b` written with an operator, with `args` on
/// `previous`: `==` with its sides of one type, compared by `Value::same` where the implementation
/// of `eq` it finds is structural; a method whose two operands are of its trait's type has
/// their types compared first, so an error names an operand; any other as a call without a
/// last parameter.
fn infix_call<'a>(cx: &mut Infer<'a>, b: &'a BuiltinRef, args: &'a Args, previous: &Ty, e: &'a Pipe) -> Result<Ty, String> {
    let (written, name) = cx.infix.unwrap_or_else(|| (e, crate::parse::lexer::written_name(&b.name)));
    let who = Who::Expr(written.clone());
    if crate::types::traits::core(crate::types::traits::Core::Eq).is_some_and(|t| *b == t.methods[0]) {
        let wanted = |_: &Infer| format!("{name} takes a value");
        let (x, y) = (value_step(cx, &args[0], previous, wanted)?, value_step(cx, &args[1], previous, wanted)?);
        // A side whose type is not known yet takes the other's, once the check tells it.
        let (g, w, first) = match cx.resolve(&x) {
            Ty::Var(_) => (x.clone(), y.clone(), true),
            _ => (y.clone(), x.clone(), false),
        };
        let ops = [operand_of(cx, &args[0]), operand_of(cx, &args[1])];
        cx.site(Kind::Value, None, move || show_expr(written, 0));
        cx.junction(Rule::Arg, &g, &w, &w, At::Nowhere, Allow::AsIs, None, move |cx, _, g, w| Some(match first {
            true => compares(cx, &show_expr(written, 0), args, &ops, g, w),
            false => compares(cx, &show_expr(written, 0), args, &ops, w, g),
        }))?;
        if cx.tells() {
            let inst = cx.instance(&b.sig);
            cx.unify(&inst.ty(&b.sig.params[0].ty), &x);
            cx.tell_call(&args.cell, &inst, None);
        }
        cx.want(super::infer::Need::Compare, vec![x], args.cell.clone(), who);
        return Ok(b.sig.result.clone());
    }
    let [p, q] = &b.sig.params[..] else { return builtin_call(cx, b, args, previous, Some(who)) };
    if !matches!((&p.ty, &q.ty), (Ty::Var(i), Ty::Var(j)) if i == j) {
        return builtin_call(cx, b, args, previous, Some(who));
    }
    let wanted = |_: &Infer| format!("{} takes {p}", b.name);
    let g0 = value_step(cx, &args[0], previous, wanted)?;
    let g1 = value_step(cx, &args[1], previous, wanted)?;
    for (g, w) in [(&g0, &g1), (&g1, &g0)] {
        if cx.unfilled_name(g).is_some() {
            let needs = match cx.resolve(w) {
                Ty::Var(_) => format!("{name} needs a value"),
                _ => format!("{name} needs {}", what(cx, w)),
            };
            return Err(no_output(cx, g, &needs));
        }
    }
    // An operand whose type is not known yet takes the other's as an argument does, once the
    // check of the group tells it.
    let (g, w) = match cx.resolve(&g0) {
        Ty::Var(_) => (g0.clone(), g1.clone()),
        _ => (g1.clone(), g0.clone()),
    };
    let first = matches!(cx.resolve(&g0), Ty::Var(_));
    let ops = [operand_of(cx, &args[0]), operand_of(cx, &args[1])];
    cx.site(Kind::Value, None, move || show_expr(written, 0));
    cx.junction(Rule::Arg, &g, &w, &w, At::Nowhere, Allow::AsIs, None, move |cx, _, g, w| Some(match first {
        true => operands(cx, name, &show_expr(written, 0), args, &ops, g, w),
        false => operands(cx, name, &show_expr(written, 0), args, &ops, w, g),
    }))?;
    if let Some(err) = element_has(cx, b, name, args, &g0) {
        return Err(err);
    }
    let inst = cx.instance(&b.sig);
    cx.tell_call(&args.cell, &inst, None);
    cx.wants(&inst, args.cell.clone(), || who);
    let a = inst.ty(&p.ty).into_owned();
    cx.unify(&a, &g0);
    Ok(inst.result().into_owned())
}

/// The error where the sides `args` of the comparison `shown` give `x` and `y`, two types: where
/// one is the `X?` of the other, how to write them of one type.
fn compares(cx: &Infer, shown: &str, args: &[Pipe], ops: &[Operand<'_>; 2], x: &Ty, y: &Ty) -> String {
    let (x, y) = (cx.zonk(x), cx.zonk(y));
    if let Some(e) = one_operand(cx, ops, &x, &y) {
        return e;
    }
    for (i, (g, other)) in [(&x, &y), (&y, &x)].into_iter().enumerate() {
        if let Some((v, _)) = crate::types::sums::defaulted(g)
            && unifiable(&v, other)
        {
            return format!("{shown} compares {x} and {y}: {}", write_default(cx, g, &show_expr(&written(&args[i]), 0)));
        }
    }
    format!("{shown} compares {x} and {y}{}", write_side(cx, args, &x, &y))
}

/// The error where the operands `args` of the call `shown` of `b`, which takes two values of one
/// type, give `g0` and `g1`: an `X?` or a type of the one parameter `X` where the other gives
/// `X`, a function value where
/// there is no previous output to fill it, or two types.
fn operands(cx: &Infer, name: &str, shown: &str, args: &[Pipe], ops: &[Operand<'_>; 2], g0: &Ty, g1: &Ty) -> String {
    let needs = |t: &Ty| match cx.resolve(t) {
        Ty::Var(_) => format!("{name} needs a value"),
        _ => format!("{name} needs {}", what(cx, t)),
    };
    for (a, g, other) in [(written(&args[0]), g0, g1), (written(&args[1]), g1, g0)] {
        match cx.resolve(g) {
            t if crate::types::sums::defaulted(&t).is_some_and(|(x, _)| unifiable(&cx.zonk(&x), &cx.zonk(other))) => return opt_needed(cx, &show_expr(&a, 0), g),
            ref t if one_param(t).is_some_and(|x| unifiable(&cx.zonk(x), &cx.zonk(other))) => return value_error(cx, Fault::NoRule, g, other, &a, &needs(other)),
            _ if cx.unfilled_name(g).is_some() => return no_output(cx, g, &needs(other)),
            _ => {}
        }
    }
    if let Some(e) = one_operand(cx, ops, g0, g1) {
        return e;
    }
    let write = write_side(cx, args, g0, g1);
    // The types in the order the operands are written, which the body of an `@inline`
    // function named by an operator may swap.
    let (g0, g1) = match ops {
        [Some((_, i, _)), Some((_, j, _))] if i > j => (g1, g0),
        _ => (g0, g1),
    };
    format!("{shown} has operands of two types: {} and {}{write}", cx.zonk(g0), cx.zonk(g1))
}

/// An operand of the call written with an operator whose `@inline` body is under check: the
/// operator's name, the operand's position and the operand as written.
type Operand<'a> = Option<(&'a str, usize, Pipe)>;

/// The operand of the call written with an operator (`Infer::infix`) that `a` reads in its
/// body, also through the bodies of the operators it calls; `None` for a value such a body writes.
fn operand_of<'a>(cx: &Infer<'a>, a: &Pipe) -> Operand<'a> {
    let (_, name) = cx.infix?;
    let mut a = a.clone();
    for &(key, base) in cx.operators.iter().rev() {
        let n = match a {
            Pipe::Var(Slot::Local(n, _)) => n,
            Pipe::Var(Slot::Param(i, ..)) => *cx.names.get(base + i)?,
            _ => return None,
        };
        if n.fresh != crate::sym::Fresh::Operand(key?) {
            return None;
        }
        let (i, o) = super::ast::operand(n)?;
        if base == cx.operators[0].1 {
            return Some((name, i, o));
        }
        a = o;
    }
    None
}

/// Where one of the two sides, giving `g0` and `g1`, reads an operand (`ops`) and the other does
/// not: the error of that operand meeting the type the body fixes.
fn one_operand(cx: &Infer, ops: &[Operand<'_>; 2], g0: &Ty, g1: &Ty) -> Option<String> {
    match ops {
        [Some((name, _, o)), None] => Some(operand_error(cx, name, o, g0, g1)),
        [None, Some((name, _, o))] => Some(operand_error(cx, name, o, g1, g0)),
        _ => None,
    }
}

/// The error where the operand `o` of the operator `name`, of type `g`, is read where the
/// body takes `w`: as for an argument of a builtin.
fn operand_error(cx: &Infer, name: &str, o: &Pipe, g: &Ty, w: &Ty) -> String {
    match crate::types::sums::defaulted(&cx.zonk(g)) {
        Some((x, _)) if unifiable(&x, &cx.zonk(w)) => opt_needed(cx, &show_expr(o, 0), g),
        _ => value_error(cx, Fault::NoRule, g, w, o, &format!("{name} needs {}", what(cx, w))),
    }
}

/// The operand `a` as written: in the body of an `@inline` function named by an operator, the
/// operand its parameter names (`ast::Operands`).
fn written(a: &Pipe) -> std::borrow::Cow<'_, Pipe> {
    match a {
        Pipe::Var(Slot::Local(n, Holds::Value)) if let Some((_, o)) = super::ast::operand(*n) => std::borrow::Cow::Owned(o),
        _ => std::borrow::Cow::Borrowed(a),
    }
}

/// For the operands `args` of `b`, of type `t`: where `t` is an `X?` or another type of the one
/// parameter `X` that has no implementation of the trait of `b` and `X` has one, the error that
/// says to write the `X`.
fn element_has(cx: &Infer, b: &Builtin, name: &str, args: &[Pipe], t: &Ty) -> Option<String> {
    let tr = b.sig.wheres.first().map(|(_, t)| t.clone())?;
    let t = cx.zonk(t);
    let x = match &t {
        t if let Some(x) = one_param(t).filter(|x| !x.has_vars()) => x.clone(),
        t if let Some((x, _)) = crate::types::sums::defaulted(t).filter(|(x, _)| !x.has_vars()) => x,
        _ => return None,
    };
    if crate::types::traits::find(&tr, &t).is_some() || crate::types::traits::find(&tr, &x).is_none() {
        return None;
    }
    let a = written(&args[0]);
    Some(match &t {
        t if crate::types::sums::defaulted(t).is_some() => opt_needed(cx, &show_expr(&a, 0), t),
        _ => value_error(cx, Fault::NoRule, &t, &x, &a, &format!("{name} needs {}", crate::types::with_article(&x.to_string()))),
    })
}

/// `X` where `t` is a foreign type or an alias given the one type argument `X`.
fn one_param(t: &Ty) -> Option<&Ty> {
    match t {
        Ty::Foreign(_, ts) if ts.len() == 1 => ts.first(),
        Ty::Sum(s) | Ty::Rec(s) if s.args.len() == 1 => s.args.first(),
        _ => None,
    }
}

/// The type of the parameter `n` where a name reads it as a value: the function value it holds
/// where that is a function type.
fn param_value(cx: &Infer, n: &Name) -> Option<Ty> {
    let i = cx.names[cx.base..cx.base + cx.span].iter().position(|m| *n == *m)?;
    Some(cx.params[cx.base + i].clone())
}

/// The parameter `i` written as a step on `previous`: a function of that value, fed as the junction
/// feeds it (`cell`).
fn param_step(cx: &mut Infer, i: usize, previous: &Ty, cell: Cell) -> Result<Ty, String> {
    let i = cx.base + i;
    let n = cx.names[i];
    let t = cx.params[i].clone();
    let (a, r) = match param_fn(cx, &t) {
        Ok(ar) => ar,
        Err(t) => return Err(format!("parameter {n} is used as {} and as a step", cx.zonk(&t))),
    };
    let r = match &cx.resolve(&r) {
        Ty::Returned(f) => (**f).clone(),
        _ => r,
    };
    if matches!(cx.resolve(previous), Ty::Nothing) {
        return Ok(cx.unfilled(&n.written(), &Ty::func(a, r)));
    }
    cx.site(Kind::Filled, None, move || n.to_string());
    cx.junction(Rule::Last, previous, &a, &r, At::Feed(cell), Allow::Any, None, move |cx, _, g, _| Some(format!("parameter {} is used as {} and as a step on {}", cx.names[i], cx.zonk(&cx.params[i]), what(cx, g))))
}

/// The parameter and result types of the function the parameter of type `t` holds, else the type
/// it has. A parameter without a written type gives variables, which take what they are given
/// as it is, though another use bound them already.
fn param_fn(cx: &mut Infer, t: &Ty) -> Result<(Ty, Ty), Ty> {
    let resolved = cx.resolve(t);
    match (t, &resolved) {
        (Ty::Var(_), Ty::Var(_) | Ty::Fn(..)) => {
            let (a, r) = (cx.fresh(), cx.fresh());
            cx.unify(t, &Ty::func(a.clone(), r.clone()));
            Ok((a, r))
        }
        (_, Ty::Fn(a, r)) => Ok(((**a).clone(), (**r).clone())),
        _ => Err(resolved),
    }
}

/// The position of the last parameter of the call of `b` written in its arguments: after the
/// other parameters, or the text of `parse`.
pub(crate) fn written_last_at(b: &Builtin, args: &[Pipe]) -> Option<usize> {
    b.last_at(args)
}

/// What a call of the built-in `b` with `args` gives on `previous`; `who` the operator
/// expression it is written as, which errors of its constraints name.
fn builtin_call<'a>(cx: &mut Infer<'a>, b: &'a BuiltinRef, args: &'a Args, previous: &Ty, who: Option<Who>) -> Result<Ty, String> {
    if let Some(c) = crate::types::sums::cases(b) {
        return case_call(cx, b, c, args, previous);
    }
    let written = written_last_at(b, args);
    let inst = cx.instance(&b.sig);
    let given = match (written, inst.last()) {
        (Some(k), Some(want)) => value_as(cx, &args[k], &want, previous, |_| format!("{} takes {}", b.shown(), b.sig.last.as_ref().map_or_else(String::new, |i| i.to_string())))?,
        _ => previous.clone(),
    };
    let own = &args[..written.unwrap_or(args.len())];
    cx.tell_call(&args.cell, &inst, None);
    if b.constrained {
        cx.wants(&inst, args.cell.clone(), || who.unwrap_or_else(|| Who::Named(crate::sym::Full::new(b.module, b.name))));
    }
    let result = inst.result().into_owned();
    let Some(want) = inst.last().filter(|_| written.is_some() || b.takes_previous(args)).map(|t| t.into_owned()) else {
        call_args(cx, &inst, Callee::Builtin(b), own, previous, &args.cell)?;
        if own.is_empty() && b.sig.each().is_some() {
            cx.wants_each(&b.sig, previous, args.cell.clone(), || format!("{} writes the previous step's output", b.shown()));
        }
        if let Some(p) = b.sig.params.last().filter(|p| b.sig.gives_nothing() && p.rep == Rep::One && own.len() + 1 == b.sig.params.len()) {
            let want = inst.ty(&p.ty).into_owned();
            cx.site(Kind::NoResult, Some(&inst), || b.shown());
            return cx.junction(Rule::Last, previous, &want, &Ty::Nothing, At::Feed(args.cell.clone()), Allow::Any, None, move |cx, _, g, w| Some(format!("{} takes {}; here it gets {}: {}", b.shown(), param_at(cx, p, w), what(cx, g), b.sig)));
        }
        return Ok(if b.sig.gives_nothing() { previous.clone() } else { result });
    };
    if matches!(cx.resolve(&given), Ty::Nothing) {
        let left: Vec<Ty> = inst.sig.params.iter().skip(own.len()).map(|p| inst.ty(&p.ty).into_owned()).chain([want]).collect();
        call_args(cx, &inst, Callee::Builtin(b), own, &given, &args.cell)?;
        return Ok(cx.unfilled(&b.shown(), &Ty::function(&left, result)));
    }
    // Beside a written last parameter the arguments read the previous step's output; else what
    // the junction gives the last parameter (each element where it maps).
    let reads = (!own.is_empty() && written.is_none()).then(|| cx.fresh());
    let kind = if written.is_some() { Kind::Written } else { Kind::Filled };
    cx.site(kind, Some(&inst), || b.shown());
    let gives = cx.junction(Rule::Last, &given, &want, &result, At::Feed(args.cell.clone()), Allow::Any, reads.as_ref(), move |cx, f, g, w| {
        Some(match f {
            Fault::NoPrevious => no_output(cx, g, &format!("{} takes {}", b.shown(), b.sig.last.as_ref().unwrap())),
            Fault::Default if let Some(a) = written.map(|k| &args[k]) => opt_needed(cx, &super::ast::stage(a), g),
            _ if let Some(a) = written.map(|k| &args[k]).filter(|a| matches!(a, Pipe::Apply(_)) && matches!(cx.resolve(g), Ty::Fn(..))) => mismatch(&super::elab::says_fn(a), &format!("{} takes {}", b.shown(), b.sig.last.as_ref().unwrap())),
            _ => takes_error(cx, &b.shown(), &b.sig, g, w, written.map(|k| &args[k])),
        })
    })?;
    match &reads {
        Some(reads) => call_args(cx, &inst, Callee::Builtin(b), own, reads, &args.cell)?,
        None if written.is_some() => call_args(cx, &inst, Callee::Builtin(b), own, previous, &args.cell)?,
        None => {}
    }
    Ok(gives)
}

/// What the `case` `b` (branches `c`) with `args` gives on `previous`: the value it takes apart is
/// fed to it as to a last parameter of the alias's type; each branch is checked on the value
/// its tag carries, on no previous output for a tag that carries none, on the whole value for
/// `_`; the branches give one type, or all no value.
fn case_call<'a>(cx: &mut Infer<'a>, b: &'a BuiltinRef, c: &'a crate::types::sums::Cases, args: &'a Args, previous: &Ty) -> Result<Ty, String> {
    let n = c.branches.len();
    let x = b.sig.last.as_ref().unwrap_or_else(|| &b.sig.params[n]);
    let inst = cx.instance(&b.sig);
    let sum = inst.ty(&x.ty).into_owned();
    cx.tell_call(&args.cell, &inst, None);
    let written = if c.nothing { args.get(n) } else { written_last_at(b, args).map(|k| &args[k]) };
    let given = match written {
        Some(a) => value_step(cx, a, previous, |_| format!("case takes {x}"))?,
        None => previous.clone(),
    };
    let result = inst.result().into_owned();
    let why = move |cx: &Infer<'a>, f: Fault, g: &Ty, w: &Ty| {
        Some(match f {
            Fault::NoPrevious => no_output(cx, g, &format!("case takes {x}")),
            _ => takes_error(cx, "case", &b.sig, g, w, written),
        })
    };
    let gives = match () {
        _ if matches!(cx.resolve(&given), Ty::Nothing) => cx.unfilled("case", &Ty::function(std::slice::from_ref(&sum), result.clone())),
        _ if c.nothing && written.is_some() => {
            cx.site(Kind::Written, Some(&inst), || "case".into());
            cx.junction(Rule::Last, &given, &sum, &Ty::Nothing, At::Wrap(args.cell.clone(), n), Allow::Any, None, why)?;
            previous.clone()
        }
        _ if c.nothing => {
            cx.site(Kind::NoResult, Some(&inst), || "case".into());
            cx.junction(Rule::Last, &given, &sum, &Ty::Nothing, At::Feed(args.cell.clone()), Allow::Any, None, why)?
        }
        _ => {
            let kind = if written.is_some() { Kind::Written } else { Kind::Filled };
            cx.site(kind, Some(&inst), || "case".into());
            let at = At::Feed(args.cell.clone());
            cx.junction(Rule::Last, &given, &sum, &result, at, Allow::Any, None, why)?
        }
    };
    case_branches(cx, b, c, args, &inst, &result)?;
    Ok(gives)
}

/// Checks the branches of the `case` `b`, whose signature is `inst` there, each on what its tag
/// carries, against the one type `result` they give.
fn case_branches<'a>(cx: &mut Infer<'a>, b: &'a BuiltinRef, c: &'a crate::types::sums::Cases, args: &'a Args, inst: &Inst, result: &Ty) -> Result<(), String> {
    for (i, br) in c.branches.iter().enumerate() {
        let t = inst.ty(&b.sig.params[i].ty).into_owned();
        let on = match (br.form, &t) {
            (crate::types::sums::Form::Bare, _) => Ty::Nothing,
            (_, Ty::Fn(a, _)) => (**a).clone(),
            _ => t,
        };
        let g = step(cx, &args[i], &on)?;
        if !c.nothing && !cx.same_type(&g, result) {
            return Err(format!("the branches of case give {} and {}", cx.zonk(result), cx.zonk(&g)));
        }
    }
    Ok(())
}

/// The parameter `p` as messages write it where a value does not go to it: with its type `t` at the
/// call where that is known, else as its signature declares it.
fn param_at(cx: &Infer, p: &crate::types::Param, t: &Ty) -> String {
    match cx.zonk(t) {
        t if p.ty.has_vars() && !t.has_vars() => crate::types::Param { ty: t, ..p.clone() }.to_string(),
        _ => p.to_string(),
    }
}

/// The error where the function `n` (signature `s`) is given a value of type `given` it does
/// not take, its last parameter being of type `want` there.
fn takes_error(cx: &Infer, n: &str, s: &Sig, given: &Ty, want: &Ty, written: Option<&Pipe>) -> String {
    let i = s.last.as_ref().map_or_else(String::new, |i| param_at(cx, i, want));
    let write = written.map_or_else(String::new, |a| write_suffix(cx, a, want));
    format!("{n} takes {i}; here it gets {}: {s}{write}", what(cx, given))
}

/// The error for `b` with `args` given `g` where it takes one value.
fn element(b: &BuiltinRef, args: &[Pipe], g: &Ty) -> String {
    let call = show_expr(&Pipe::App(Fun::Builtin(b.clone()), args.into()), super::ast::ATOM);
    let with = |x: &str| match call.strip_suffix(')') {
        Some(c) => format!("{c} {x})"),
        None => format!("({call} {x})"),
    };
    let last = b.sig.last.as_ref().unwrap();
    format!("{} takes {last} and gives {}; here it gets {g}: write {}, X {} of it", b.name, b.sig.result, with("X"), one_of(Some(&last.ty)))
}

/// Checks the arguments `args` of a call of `inst` (of `callee`) on the value `previous` the
/// function takes; `cell` records how each argument's result is made the value its parameter
/// takes.
fn call_args<'a>(cx: &mut Infer<'a>, inst: &Inst, callee: Callee<'a>, args: &'a [Pipe], previous: &Ty, cell: &Cell) -> Result<(), String> {
    let sig = inst.sig;
    let each = sig.each().map(|_| sig.params.len() - 1);
    for (i, a) in args.iter().enumerate() {
        let Some(p) = sig.param(i) else { continue };
        if each.is_some_and(|e| i >= e) {
            let a = match a {
                Pipe::Choice(c) => {
                    c.picked.set_pick(Choice::VALUE);
                    c.reading(Choice::VALUE)?
                }
                a => a,
            };
            each_arg(cx, a, previous, callee, i, cell.clone())?;
            continue;
        }
        let decl = inst.ty(&p.ty).into_owned();
        let at = At::Wrap(cell.clone(), i);
        match a {
            Pipe::Choice(c) => {
                let previous = previous.clone();
                chosen(cx, c, decl, move |cx, k, t| {
                    one_arg(cx, &t, c.reading(k)?, &previous, callee, i, at)
                })?;
            }
            a => {
                // A type variable of the signature takes a value, whatever the other arguments make it.
                let t = match inst.vars().is_empty() || !matches!(decl, Ty::Var(_)) {
                    true => arg_ty(cx, &decl),
                    false => decl,
                };
                one_arg(cx, &t, a, previous, callee, i, at)?;
            }
        }
    }
    Ok(())
}

/// The type an argument for a parameter declared `decl` is read by: a variable of it, though
/// bound, takes the value as it is.
fn arg_ty(cx: &mut Infer, decl: &Ty) -> Ty {
    match (decl, cx.resolve(decl)) {
        (Ty::Var(_), Ty::Fn(..)) => {
            let (a, r) = param_fn(cx, decl).expect("a function type");
            Ty::func(a, r)
        }
        (Ty::Var(_) | Ty::Fn(..) | Ty::Tuple(_), _) => decl.clone(),
        _ => cx.zonk(decl),
    }
}

/// The reading of an argument (`ast::Choice`) the type `t` of its parameter picks: a value,
/// unless `t` is a function type: a step on the value it is given where it takes one value
/// and gives no function, else a function value; `None` while what decides it is not known.
fn arg_reading(cx: &Infer, t: &Ty) -> Option<usize> {
    match &cx.zonk(t) {
        t if super::elab::leaves_reading(t) => None,
        t => Some(super::elab::reading_of(t)),
    }
}

/// `arg_reading` where nothing tells it: a type left a variable is no function.
fn arg_reading_left(cx: &Infer, t: &Ty) -> Left {
    Left::Last(super::elab::reading_of(&cx.zonk(t)))
}

/// Checks the reading of the argument `c` for a parameter declared `decl` that its type picks
/// (`arg_reading`), by `run` with the type the argument is read by; once that is known, as the
/// group's bodies are checked (`Infer::choose`).
fn chosen<'a>(cx: &mut Infer<'a>, c: &'a Choice, decl: Ty, run: impl FnOnce(&mut Infer<'a>, usize, Ty) -> Result<(), String> + 'a) -> Result<(), String> {
    let pick = move |cx: &mut Infer<'a>, k: usize, decl: &Ty| {
        c.picked.set_pick(k);
        let t = arg_ty(cx, decl);
        run(cx, k, t)
    };
    if let Some(k) = arg_reading(cx, &decl) {
        return pick(cx, k, &decl);
    }
    c.readings.iter().flatten().for_each(|q| cx.binds_first(q));
    cx.wait(decl.clone(), arg_reading, arg_reading_left, Box::new(move |cx, k| pick(cx, k, &decl)));
    Ok(())
}

/// Checks the argument `a` of a call of `callee` for its parameter `i` whose arguments each
/// have a type of their own (`Sig::each`), on the value `previous` the function takes; the call
/// `cell` passes a dictionary for its constraints for each.
fn each_arg<'a>(cx: &mut Infer<'a>, a: &'a Pipe, previous: &Ty, callee: Callee<'a>, i: usize, cell: Cell) -> Result<(), String> {
    let g = match a {
        Pipe::Lit(l) => l.ty().clone(),
        Pipe::Name(_) => previous.clone(),
        a if a.is_function_value() => step(cx, a, &Ty::Nothing)?,
        a => value_step(cx, a, previous, |cx| format!("{} takes {}", callee.name(), callee.param(cx, i)))?,
    };
    if let Callee::Builtin(b) = callee {
        cx.wants_each(&b.sig, &g, cell, || format!("{} writes {}", b.shown(), super::ast::stage(a)));
    }
    Ok(())
}

/// Checks the argument `a` of a call of `callee` for its parameter `i` of type `t`, on the
/// value `previous` the function takes; how its result is made the value its parameter takes is
/// written at `at`.
fn one_arg<'a>(cx: &mut Infer<'a>, t: &Ty, a: &'a Pipe, previous: &Ty, callee: Callee<'a>, i: usize, at: At) -> Result<(), String> {
    match t {
        Ty::Fn(..) if !t.reads_given() && !matches!(a, Pipe::Var(Slot::Param(..))) => {
            let g = fn_value(cx, a, &at)?;
            if !cx.fn_runs_as(&g, t) {
                return Err(format!("{} takes {}: {}; {} is {}", callee.name(), callee.param(cx, i), callee.sig(cx), super::ast::stage(a), cx.zonk(&g)));
            }
        }
        Ty::Fn(w, v) if t.reads_given() => {
            fn_arg(cx, a, w, v, at, move |cx, t| {
                let owner = Owner::Param(callee, i);
                t.map_or_else(|| owner.show(cx), |t| owner.show_as(cx, t))
            })?;
        }
        t => arg(cx, t, a, previous, Owner::Param(callee, i), at)?,
    }
    Ok(())
}

/// Checks what is written where a function of one parameter of type `w` and a result of type `v`,
/// no function, is taken (`whose`, `tk takes g:num->num`): the body of that function where a call
/// in it lacks a parameter, which the value given fills; else the function it gives, or the
/// constant function of the value it gives (`Infer::evaluated_site`). A call in it that lacks
/// several parameters is read once `w` tells how (`several_told`).
fn fn_arg<'a>(cx: &mut Infer<'a>, a: &'a Pipe, w: &Ty, v: &Ty, at: At, whose: impl Fn(&Infer<'a>, Option<&Ty>) -> String + 'a) -> Result<(), String> {
    if let Some((cell, given)) = held_fn(a) {
        return held_arg(cx, a, cell, given, w, v, at, whose);
    }
    let Pipe::Apply(call) = a else { return fn_written(cx, a, w, v, at, whose) };
    if !call.takes_previous || call.holes.len() < 2 || call.result == Ty::Nothing {
        return fn_written(cx, a, w, v, at, whose);
    }
    let (holes, result) = holes_of(cx, call);
    let rest = Ty::function(&holes[1..], result.clone());
    let on = Ty::Tuple([w.clone(), v.clone(), Ty::Tuple(holes.iter().cloned().collect()), holes[0].clone(), rest, result].into_iter().collect());
    let (w, v) = (w.clone(), v.clone());
    let run = move |cx: &mut Infer<'a>, k: usize| match k {
        UNTOLD => Err(untold(cx, a, &holes, &w, &whose(cx, None))),
        FILLED => fn_written(cx, a, &w, &v, at, whose),
        _ => fn_itself(cx, a, &w, &v, at, whose),
    };
    let decide: super::infer::Decide = if bare(a) { name_told } else { several_told };
    match decide(cx, &on) {
        Some(k) => run(cx, k),
        None => {
            cx.binds_first(a);
            cx.wait(on, decide, if bare(a) { name_left } else { several_left }, Box::new(run));
            Ok(())
        }
    }
}

/// The readings of a call that lacks several parameters where a function of one, `a->b`, is
/// taken: the value given fills them all, as a tuple of them.
const FILLED: usize = 0;
/// It is the function itself, `a` its first parameter left and `b` the function of the others.
const ITSELF: usize = 1;
/// Nothing tells which: an error.
const UNTOLD: usize = 2;

/// The error where nothing tells the type `given` of the value that `a`, which lacks the parameters
/// `holes`, is given where `whose` takes it.
fn untold(cx: &Infer, a: &Pipe, holes: &[Ty], given: &Ty, whose: &str) -> String {
    let all = Ty::Tuple(holes.iter().map(|t| cx.zonk(t)).collect());
    let write = cx.param_with(given).map_or_else(|| "write the type of that value".to_string(), |n| format!("write {n}:TYPE"));
    format!("{whose}; {} lacks {} parameters, and nothing tells whether it is given {all} or {}: {write}", super::ast::stage(a), holes.len(), cx.zonk(&holes[0]))
}

/// `fn_arg` for a function variable or parameter `a`, or a call of one with `given` arguments: what
/// it lacks is told by its type, which the check may find only from its other uses. Read as more than
/// it is written, it is that application, kept at `cell`.
#[allow(clippy::too_many_arguments)]
fn held_arg<'a>(cx: &mut Infer<'a>, a: &'a Pipe, cell: &'a Cell, given: usize, w: &Ty, v: &Ty, at: At, whose: impl Fn(&Infer<'a>, Option<&Ty>) -> String + 'a) -> Result<(), String> {
    cell.set_read(None);
    let have = match a {
        Pipe::Var(x) => held_type(cx, x),
        Pipe::Apply(call) => match &call.head {
            Head::Value(Pipe::Var(x), _) => held_type(cx, x),
            _ => unreachable!("a function variable or parameter called"),
        },
        _ => unreachable!("a function variable or parameter"),
    };
    let rest = cx.fresh();
    let called = (0..given).fold(Vec::new(), |mut ts, _| {
        ts.push(cx.fresh());
        ts
    }).iter().rev().fold(rest.clone(), |r, t| Ty::func(t.clone(), r));
    if !cx.same_type(&have, &called) {
        return fn_written(cx, a, w, v, at, whose);
    }
    let on = Ty::Tuple([w.clone(), v.clone(), rest.clone()].into_iter().collect());
    let (w, v) = (w.clone(), v.clone());
    let run = move |cx: &mut Infer<'a>, k: usize| {
        let (holes, result) = lacked(cx, &rest);
        let (alone, written) = match a {
            Pipe::Apply(call) => (given == 0 && call.holes.is_empty(), call.takes_previous && call.holes.len() == holes.len()),
            _ => (true, false),
        };
        if holes.is_empty() || alone && holes.len() == 1 {
            return fn_written(cx, a, &w, &v, at, whose);
        }
        if k == UNTOLD {
            return Err(untold(cx, a, &holes, &w, &whose(cx, None)));
        }
        if !written && !(alone && k == ITSELF) {
            cell.set_read(Some(a.filled(&holes, result)));
        }
        let a = cell.read().unwrap_or(a);
        match k {
            FILLED => fn_written(cx, a, &w, &v, at, whose),
            _ => fn_itself(cx, a, &w, &v, at, whose),
        }
    };
    let (decide, left): (super::infer::Decide, super::infer::Fallback) = match given {
        0 => (held_told, held_left),
        _ => (called_told, called_left),
    };
    match decide(cx, &on) {
        Some(k) => run(cx, k),
        None => {
            cx.binds_first(a);
            cx.wait(on, decide, left, Box::new(run));
            Ok(())
        }
    }
}

/// The cell of a function variable or parameter, or of a call of one, and how many arguments it is
/// given; `None` for anything else.
fn held_fn(a: &Pipe) -> Option<(&Cell, usize)> {
    let held = |x: &Pipe| matches!(x, Pipe::Var(Slot::Param(..) | Slot::Local(_, Holds::Fn(..))));
    let given = match a {
        Pipe::Apply(call) => match &call.head {
            Head::Value(f, args) if held(f) => args.len(),
            _ => return None,
        },
        a if held(a) => 0,
        _ => return None,
    };
    Some((a.read_cell()?, given))
}

/// The type of the function variable or parameter `x`.
fn held_type(cx: &mut Infer, x: &Slot) -> Ty {
    match x {
        Slot::Param(i, ..) => cx.params[cx.base + *i].clone(),
        Slot::Local(n, Holds::Fn(t, _)) => cx.fn_held(*n, t),
        _ => unreachable!("a function variable or parameter"),
    }
}

/// The parameters a function of type `t` lacks and its result.
fn lacked(cx: &Infer, t: &Ty) -> (Vec<Ty>, Ty) {
    let t = cx.zonk(t);
    let (ps, r) = t.params_of();
    (ps.into_iter().cloned().collect(), r.clone())
}

/// The reading the types `on` of a function variable or parameter written alone tell: what is
/// taken, `a` and `b`, and its type. A value that is no tuple fills no several parameters, so it goes
/// to the first one, however many there are.
fn held_told(cx: &Infer, on: &Ty) -> Option<usize> {
    let on = cx.zonk(on);
    let Some([a, _, have]) = on.positions() else { unreachable!("the types of a function held") };
    let (holes, result) = lacked(cx, have);
    match (a, result) {
        (Ty::Var(_) | Ty::Tuple(_), Ty::Var(_)) => None,
        (_, Ty::Var(_)) => Some(ITSELF),
        _ => lacks_told(cx, &on, holes.len(), name_told),
    }
}

/// `held_told` for a call with arguments written.
fn called_told(cx: &Infer, on: &Ty) -> Option<usize> {
    let on = cx.zonk(on);
    let Some([.., have]) = on.positions() else { unreachable!("the types of a function held") };
    match lacked(cx, have) {
        (_, Ty::Var(_)) => None,
        (holes, _) => lacks_told(cx, &on, holes.len(), several_told),
    }
}

fn lacks_told(cx: &Infer, on: &Ty, lacks: usize, told: super::infer::Decide) -> Option<usize> {
    if lacks < 2 { Some(FILLED) } else { told(cx, &several_on(cx, on)) }
}

/// The types `told` reads for `on`, those of a function held that lacks several parameters.
fn several_on(cx: &Infer, on: &Ty) -> Ty {
    let Some([a, b, have]) = on.positions() else { unreachable!("the types of a function held") };
    let (holes, result) = lacked(cx, have);
    let rest = Ty::function(&holes[1..], result.clone());
    Ty::Tuple([a.clone(), b.clone(), Ty::Tuple(holes.iter().cloned().collect()), holes[0].clone(), rest, result].into_iter().collect())
}

fn held_left(cx: &Infer, on: &Ty) -> Left {
    lacks_left(cx, on, name_told)
}

fn called_left(cx: &Infer, on: &Ty) -> Left {
    lacks_left(cx, on, several_told)
}

/// `held_told` at the end of the check, where the type of the function is still open: it has the
/// parameters its type gives then.
fn lacks_left(cx: &Infer, on: &Ty, told: super::infer::Decide) -> Left {
    let on = cx.zonk(on);
    let Some([a, _, have]) = on.positions() else { unreachable!("the types of a function held") };
    if lacked(cx, have).0.len() < 2 {
        return Left::First(FILLED);
    }
    match (a, left(cx, &several_on(cx, &on), told)) {
        (Ty::Var(_), k) => k,
        (_, Left::First(k) | Left::Last(k) | Left::Untold(k)) => Left::First(k),
    }
}

/// The types of the parameters the call `a` leaves and of its result, in fresh variables.
fn holes_of(cx: &mut Infer, a: &Apply) -> (Vec<Ty>, Ty) {
    let all = Ty::Tuple(a.holes.iter().map(|p| p.ty.clone()).chain([a.result.clone()]).collect());
    let all = match &a.head {
        Head::Call { call: Pipe::App(Fun::Builtin(b), _), .. } => cx.instance(&b.sig).ty(&all).into_owned(),
        Head::Call { call: Pipe::App(Fun::Def(c), _), .. } => match def_sig(cx, c) {
            (_, true) => all,
            (s, false) => cx.instance(&s).ty(&all).into_owned(),
        },
        _ => fresh_vars(cx, &all),
    };
    let (result, holes) = all.positions().expect("a tuple of the types").split_last().expect("a result");
    (holes.to_vec(), result.clone())
}

fn name_told(cx: &Infer, on: &Ty) -> Option<usize> {
    told(cx, on, &|given, all, _| may_be(given, all))
}

fn several_told(cx: &Infer, on: &Ty) -> Option<usize> {
    told(cx, on, &junction_fits)
}

fn name_left(cx: &Infer, on: &Ty) -> Left {
    left(cx, on, name_told)
}

fn several_left(cx: &Infer, on: &Ty) -> Left {
    left(cx, on, several_told)
}

/// The reading (`FILLED`, `ITSELF`) the types `on` tell: what is taken, `a` and `b`; the tuple of
/// the parameters left, the first one, the function of the others and the result. The value fills
/// them all where it can (`fits`).
fn told(cx: &Infer, on: &Ty, fits: &dyn Fn(&Ty, &Ty, &Ty) -> bool) -> Option<usize> {
    let on = cx.zonk(on);
    let Some([a, b, all, first, rest, result]) = on.positions() else { unreachable!("the types of a call that lacks several parameters") };
    let itself = may_be(b, rest) && may_be(a, first);
    match (a, b) {
        (Ty::Var(_), Ty::Var(_)) => None,
        (Ty::Var(_), _) if may_be(b, result) == itself => None,
        (Ty::Var(_), _) => Some(if itself { ITSELF } else { FILLED }),
        _ => Some(if itself && !fits(a, all, result) { ITSELF } else { FILLED }),
    }
}

/// `told` at the end of the check, where `a` is still unknown: by the value a step waits to give
/// it.
fn left(cx: &Infer, on: &Ty, decide: super::infer::Decide) -> Left {
    let on = cx.zonk(on);
    let [a, b, all, first, rest, _] = on.positions().expect("the types of the call") else { unreachable!() };
    if !matches!(a, Ty::Var(_)) {
        return Left::Last(decide(cx, &on).unwrap_or(FILLED));
    }
    let fits = |g: &Ty, p: &Ty| may_be(g, p) || junction_fits(g, p, &Ty::Var(u32::MAX));
    match cx.awaited(a) {
        Some(g) if may_be(b, rest) && !fits(&g, all) && fits(&g, first) => Left::Last(ITSELF),
        Some(_) => Left::Last(FILLED),
        None => Left::Untold(UNTOLD),
    }
}

fn junction_fits(given: &Ty, takes: &Ty, result: &Ty) -> bool {
    !matches!(super::select::junction(&super::select::roles(), given, takes, result, true), super::select::Pick::Zero)
}

/// Whether some types for their variables make `a` and `b` one, each variable taken on its own.
fn may_be(a: &Ty, b: &Ty) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| may_be(a, b));
    }
    let all = |xs: &[Ty], ys: &[Ty]| xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| may_be(x, y));
    match (a, b) {
        (Ty::Var(_), _) | (_, Ty::Var(_)) => true,
        (Ty::Fn(a1, r1), Ty::Fn(a2, r2)) => may_be(a1, a2) && may_be(r1, r2),
        (Ty::Returned(x), Ty::Returned(y)) => may_be(x, y),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => all(xs, ys),
        (Ty::Foreign(e, xs), Ty::Foreign(f, ys)) => e == f && all(xs, ys),
        (Ty::Sum(x) | Ty::Rec(x), Ty::Sum(y) | Ty::Rec(y)) => x.same_def(y) && all(&x.args, &y.args),
        (a, b) => a == b,
    }
}

/// `fn_arg` where what is written is the function itself, whose arguments written read no value.
fn fn_itself<'a>(cx: &mut Infer<'a>, a: &'a Pipe, w: &Ty, v: &Ty, at: At, whose: impl Fn(&Infer<'a>, Option<&Ty>) -> String + 'a) -> Result<(), String> {
    let g = step(cx, a, &Ty::Nothing)?;
    cx.tell_read(&at, Reads::Itself);
    at.evaluated(true);
    match cx.fn_runs_as(&g, &Ty::func(w.clone(), v.clone())) {
        true => Ok(()),
        false => Err(format!("{}; {} is {}", whose(cx, None), super::ast::stage(a), cx.zonk(&g))),
    }
}

/// `fn_arg` where what is written is read as a step on the value given.
fn fn_written<'a>(cx: &mut Infer<'a>, a: &'a Pipe, w: &Ty, v: &Ty, at: At, whose: impl Fn(&Infer<'a>, Option<&Ty>) -> String + 'a) -> Result<(), String> {
    let alone = bare(a);
    cx.tell_read(&at, Reads::Body);
    if alone {
        cx.bare_next();
    }
    let gives = value_body(cx, a, v, w);
    let as_is = alone && cx.bare_done();
    let gives = gives?;
    let known = cx.resolve(&gives);
    if matches!(known, Ty::Nothing) {
        return Err(format!("{} has no result, and a function without a result is no value, where {}", super::ast::stage(a), whose(cx, None)));
    }
    // A function variable of several parameters is its function value where one of them is taken.
    let whole = alone && !as_is && matches!(a, Pipe::Var(_));
    let evaluated = !as_is && matches!(known, Ty::Fn(..) | Ty::Var(_)) && (whole || !super::check::fn_body(a));
    let op = operand_of(cx, a);
    let named = || super::ast::stage(a);
    match evaluated {
        true => cx.evaluated_site(Ty::func(w.clone(), v.clone()), named),
        false => {
            at.evaluated(false);
            cx.site(if as_is { Kind::AsIs } else { Kind::Result }, None, named)
        }
    }
    let (takes, equal) = (w.clone(), cx.declared_var(v));
    cx.junction(Rule::Arg, &gives, v, v, at, Allow::Any, None, move |cx, f, g, w| Some(match f {
        Fault::Default => opt_needed(cx, &super::ast::stage(a), g),
        _ if let Some(m) = mapped(cx, a, g, w) => m,
        _ if let Some((name, _, o)) = &op => operand_error(cx, name, o, g, w),
        _ if matches!(cx.resolve(g), Ty::Fn(..)) => match () {
            _ if as_is => format!("{}; {} is {}", whose(cx, equal.then(|| Ty::func(takes.clone(), w.clone())).as_ref()), super::ast::stage(a), Ty::function(&[cx.zonk(&takes)], cx.zonk(g))),
            _ if evaluated => {
                let (e, t) = (super::ast::stage(a), cx.zonk(g));
                let write = match cx.zonk(w) {
                    Ty::Var(_) if matches!(t.params_of().1, Ty::Fn(..)) => format!(": write h:{} = {e} and give h", t.writable()),
                    Ty::Var(_) => String::new(),
                    w if unifiable(&t, &w) => format!(": for a function that gives it, write (def (NAME x) {e})"),
                    _ => String::new(),
                };
                format!("{}; {e} gives {t}{write}", whose(cx, Some(&Ty::func(takes.clone(), w.clone()))))
            }
            _ if matches!(a, Pipe::Apply(_)) && super::elab::gives_fn(a).is_some() => mismatch(&super::elab::says_fn(a), &whose(cx, None)),
            _ => format!("{}; on the {} it is given, {}", whose(cx, None), cx.zonk(&takes), step_gives(cx, a, g, w, equal)),
        },
        _ => format!("{}; {}", whose(cx, equal.then(|| Ty::func(takes.clone(), w.clone())).as_ref()), step_gives(cx, a, g, w, equal)),
    }))?;
    Ok(())
}

/// What `a`, written where a function of several parameters or one giving a function is taken,
/// gives: the function itself, evaluated once where it is no function written alone or partly
/// applied. It is given no value, so no call in it reads one.
fn fn_value<'a>(cx: &mut Infer<'a>, a: &'a Pipe, at: &At) -> Result<Ty, String> {
    let g = step(cx, a, &Ty::Nothing)?;
    cx.tell_read(at, Reads::Itself);
    let partial = matches!(a, Pipe::FnValue(_)) || matches!(a, Pipe::Apply(x) if !x.holes.is_empty());
    at.evaluated(!bare(a) && !partial);
    Ok(g)
}

/// What a call of the `def` `c` with `args`, `at` as written, gives on `previous`; `value` where
/// it is an expression.
fn def_call<'a>(cx: &mut Infer<'a>, c: &'a Call, args: &'a Args, previous: &Ty, at: &'a Pipe) -> Result<Ty, String> {
    if c.def.inline && c.def.sig.is_op() {
        let f = |cx: &mut Infer<'a>, on: &Ty| infix_def_call(cx, c, args, on, at);
        return expression(cx, previous, at, &args.cell, f);
    }
    if c.def.inline {
        let sig = expanded_sig(&c.def);
        let inst = cx.unknowns_of(&sig);
        let result = if c.def.sig.gives_nothing() { Ty::Nothing } else { cx.fresh() };
        let (gives, on) = def_call_on(cx, c, &inst, &result, args, previous, None)?;
        let unfilled = cx.unfilled_name(&gives).is_some();
        expansion(cx, c, at, param_types(c, &inst, &on), &on, &result, unfilled)?;
        return Ok(gives);
    }
    if c.def.open {
        return open_call(cx, c, args, previous);
    }
    let (sig, own) = def_sig(cx, c);
    let inst = if own { Inst::plain(&sig) } else { cx.instance(&sig) };
    wants_call(cx, c, &inst, own, args.cell.clone());
    cx.record_instance(c, &inst, own);
    let result = inst.result().into_owned();
    def_call_on(cx, c, &inst, &result, args, previous, None).map(|(t, _)| t)
}

/// The types of the parameters of the `@inline` call `c` of the signature `inst`, its last
/// parameter taking `on`.
fn param_types(c: &Call, inst: &Inst, on: &Ty) -> Vec<Ty> {
    let k = inst.sig.params.len();
    let last = inst.last().map_or_else(|| on.clone(), |t| t.into_owned());
    (0..c.def.params.len()).map(|i| if i < k { inst.ty(&inst.sig.params[i].ty).into_owned() } else { last.clone() }).collect()
}

/// What the call `at` of the `@inline` function `c` named by an operator gives on `previous`: each
/// operand a value on `previous`, as those of a built-in written with an operator, or for a
/// function parameter a step on `previous` whatever the body gives it; then its body put in place
/// with the operands' types.
fn infix_def_call<'a>(cx: &mut Infer<'a>, c: &'a Call, args: &'a Args, previous: &Ty, at: &'a Pipe) -> Result<Ty, String> {
    let mut types = Vec::with_capacity(args.len());
    for (i, (a, p)) in args.iter().zip(&c.def.params).enumerate() {
        types.push(match &p.ty {
            // A function operand given on is the step it holds, not that step run on `previous`.
            Ty::Fn(..) if cx.infix.is_some() && let Pipe::Var(Slot::Param(j, ..)) = a => cx.params[cx.base + *j].clone(),
            Ty::Fn(..) => {
                let gives = value_step(cx, a, previous, |_| format!("{} needs a value", c.def.name))?;
                if cx.unfilled_name(&gives).is_some() {
                    return Err(no_output(cx, &gives, &format!("{} needs a value", c.def.name)));
                }
                let at = At::Wrap(args.cell.clone(), i);
                cx.tell_read(&at, Reads::Body);
                match matches!(cx.resolve(&gives), Ty::Fn(..) | Ty::Var(_)) && !super::check::fn_body(a) {
                    true => {
                        let (w, v) = (cx.fresh(), cx.fresh());
                        let t = Ty::func(w, v.clone());
                        let name = crate::parse::lexer::written_name(&c.def.name);
                        cx.evaluated_site(t.clone(), || super::ast::stage(a));
                        cx.junction(Rule::Arg, &gives, &v, &v, at, Allow::AsIs, None, move |cx, _, g, w| Some(operand_error(cx, name, a, g, w)))?;
                        t
                    }
                    false => {
                        at.evaluated(false);
                        Ty::func(cx.fresh(), gives)
                    }
                }
            }
            _ => value_step(cx, a, previous, |_| format!("{} takes a value", c.def.name))?,
        });
    }
    if let Some(g) = types.iter().find(|g| cx.unfilled_name(g).is_some()) {
        return Err(no_output(cx, g, &format!("{} needs a value", c.def.name)));
    }
    let result = cx.fresh();
    expansion(cx, c, at, types, previous, &result, false)?;
    Ok(result)
}

/// Records what the call `cell` of `c`, of the signature `inst`, needs of the implementations.
fn wants_call(cx: &mut Infer, c: &Call, inst: &Inst, own: bool, cell: super::ast::Cell) {
    if cx.tells() {
        let group = cx.own.iter().position(|o| c.def.is_full(o.full)).filter(|_| own);
        cx.tell_call(&cell, inst, group);
    }
    match own {
        true => {
            if let Some(j) = cx.own.iter().position(|o| c.def.is_full(o.full)) {
                cx.wants_own(j, cell, c.def.full());
            }
        }
        false => cx.wants_def(inst, &c.def, cell),
    }
}

/// What a call of `c`, a function of the group read together whose head leaves types open
/// (`Def::open`), gives on `previous`: its last argument written read as its parameter's type
/// picks (`chosen`); `previous` where the function turns out to give no value.
fn open_call<'a>(cx: &mut Infer<'a>, c: &'a Call, args: &'a Args, previous: &Ty) -> Result<Ty, String> {
    if let Some(j) = cx.own.iter().position(|o| c.def.is_full(o.full)) {
        cx.tell_call(&args.cell, &Inst::plain(&c.def.sig), Some(j));
        cx.wants_own(j, args.cell.clone(), c.def.full());
    }
    let on = move |cx: &mut Infer<'a>, previous: &Ty, last: Option<&'a Pipe>| {
        let (sig, _) = def_sig(cx, c);
        let inst = Inst::plain(&sig);
        let result = inst.result().into_owned();
        def_call_on(cx, c, &inst, &result, args, previous, last).map(|(t, _)| t)
    };
    let (sig, _) = def_sig(cx, c);
    let gives = match (args.get(sig.params.len()), &sig.last) {
        (Some(Pipe::Choice(k)), Some(l)) => {
            let out = cx.fresh();
            let (gives, previous) = (out.clone(), previous.clone());
            args.iter().for_each(|a| cx.binds_first(a));
            chosen(cx, k, l.ty.clone(), move |cx, j, _| {
                let t = on(cx, &previous, Some(k.reading(j)?))?;
                match cx.unify(&gives, &t) {
                    true => Ok(()),
                    false => Err(format!("{} gives {}, where {} is taken", c.def.shown(), cx.zonk(&t), cx.zonk(&gives))),
                }
            })?;
            out
        }
        _ => on(cx, previous, None)?,
    };
    Ok(gives_or_previous(cx, sig.result.clone(), gives, previous))
}

/// What a step that calls a function giving `r` gives: `gives`, or `previous` where `r`
/// is no value; once `r` is known, as the group's bodies are checked, else `gives`.
fn gives_or_previous<'a>(cx: &mut Infer<'a>, r: Ty, gives: Ty, previous: &Ty) -> Ty {
    let decide = |cx: &Infer, r: &Ty| match cx.resolve(r) {
        Ty::Var(_) => None,
        Ty::Nothing => Some(0),
        _ => Some(1),
    };
    match decide(cx, &r) {
        Some(0) => previous.clone(),
        Some(_) => gives,
        None => {
            let out = cx.fresh();
            let (o, previous) = (out.clone(), previous.clone());
            cx.wait(r, decide, |_, _| Left::Last(1), Box::new(move |cx, k| {
                let t = if k == 0 { previous } else { gives };
                match cx.unify_step(&o, &t) {
                    true => Ok(()),
                    false => Err(format!("a step gives {}, where {} is taken", cx.zonk(&t), cx.zonk(&o))),
                }
            }));
            out
        }
    }
}

/// The signature the check of a call of the `@inline` function `d` starts from: the types its
/// head writes, the function types its body's uses give its parameters and the value a body
/// that gives a number or a text reads (`size <= k`), a fresh variable for each other type.
fn expanded_sig(d: &super::defs::Def) -> Sig {
    let mut sig = d.sig.clone();
    let mut next = sig.vars();
    let mut fresh = || {
        next += 1;
        Ty::Var(next - 1)
    };
    let kept = |i: usize, t: &Ty| d.written.get(i).is_some_and(Option::is_some) || matches!(t, Ty::Fn(..));
    for (i, p) in sig.params.iter_mut().enumerate() {
        if !kept(i, &p.ty) {
            p.ty = fresh();
        }
    }
    let k = sig.params.len();
    let own = d.params.len() + usize::from(d.last.is_some()) > k;
    if let Some(l) = sig.last.as_mut()
        && !(own && kept(k, &l.ty))
    {
        l.ty = fresh();
    }
    if !sig.gives_nothing() {
        sig.result = fresh();
    }
    sig
}

/// Checks the body of the `@inline` call `c`, written `at`, where it is put in place: its
/// parameters of the types `inst` gives them at the call, on a value of type `on`, giving
/// `result`; `unfilled` where it is a function value at the start of a program. An error in
/// it names the call.
fn expansion<'a>(cx: &mut Infer<'a>, c: &'a Call, at: &'a Pipe, mut types: Vec<Ty>, on: &Ty, result: &Ty, unfilled: bool) -> Result<(), String> {
    let d = &c.def;
    let mut names: Vec<Name> = d.params.iter().map(|p| p.name.into()).collect();
    if let Some(g) = d.last {
        types.push(on.clone());
        names.push(g.into());
    }
    let infix = d.sig.is_op();
    let mut own: &'a Pipe = &c.own;
    let mut key = None;
    if let (true, Pipe::App(_, args)) = (infix, at) {
        let renamed = match c.operands.get() {
            Some(r) => r,
            None => {
                let params: Vec<Sym> = d.params.iter().map(|p| p.name).collect();
                let r = std::sync::Arc::new(super::ast::Operands::new(&c.own, &params, args)?);
                c.operands.get_or_init(|| r)
            }
        };
        own = &renamed.body;
        key = Some(renamed.key());
        names[..renamed.names.len()].copy_from_slice(&renamed.names);
    }
    let base = cx.params.len();
    let span = names.len();
    cx.params.extend(types.iter().cloned());
    cx.names.extend(names);
    let outer = (cx.base, cx.span);
    (cx.base, cx.span) = (base, span);
    let k = cx.expand((!infix).then_some(at));
    // An operator in the body of another keeps the call written outside them all.
    let written = match cx.infix {
        Some(o) if infix => Some(o),
        _ => infix.then(|| (at, crate::parse::lexer::written_name(&d.name))),
    };
    let outer_infix = std::mem::replace(&mut cx.infix, written);
    let outer_operators = match infix {
        true => {
            cx.operators.push((key, base));
            None
        }
        false => Some(std::mem::take(&mut cx.operators)),
    };
    let gives = step(cx, own, on);
    match outer_operators {
        Some(o) => cx.operators = o,
        None => _ = cx.operators.pop(),
    }
    cx.infix = outer_infix;
    cx.expanded();
    (cx.base, cx.span) = outer;
    let inside = |e: String| if infix { e } else { super::infer::within(&[Some(at)], &[], e) };
    let gives = gives.map_err(inside)?;
    if *result != Ty::Nothing && !cx.unify(result, &gives) {
        return Err(inside(format!("the body gives {}, where {} is taken", cx.zonk(&gives), cx.zonk(result))));
    }
    if unfilled {
        cx.decide_expansion(k)?;
    }
    let body = cx.body;
    cx.checked.push((c.types.clone(), Ty::Tuple(types.into_iter().chain([on.clone(), result.clone()]).collect()), body));
    Ok(())
}

/// What a call of the `def` `c` with `args` gives on `previous`, `inst` the instance of its
/// signature there and `result` what the function gives; and the value its body starts on.
#[allow(clippy::too_many_arguments)]
fn def_call_on<'a>(cx: &mut Infer<'a>, c: &'a Call, inst: &Inst, result: &Ty, args: &'a Args, previous: &Ty, last: Option<&'a Pipe>) -> Result<(Ty, Ty), String> {
    let d = &c.def;
    let sig = inst.sig;
    let n = sig.params.len();
    let at_n = last.or(args.get(n));
    let lacks_last = !d.step() && args.len() == n && d.params.len() == n + 1;
    let result = result.clone();
    let written = &args[..n.min(args.len())];
    // A function written as the last argument is an argument, not a step.
    if let (Some(q), Some(i)) = (at_n.filter(|_| !(d.inline && d.step())), inst.last().filter(|i| matches!(**i, Ty::Fn(..))))
        && args.len() == n + 1
    {
        let i = i.into_owned();
        call_args(cx, inst, Callee::Def(c), written, previous, &args.cell)?;
        arg(cx, &i, q, previous, Owner::Last(c), At::Wrap(args.cell.clone(), n))?;
        return Ok((if d.sig.gives_nothing() { previous.clone() } else { result }, previous.clone()));
    }
    if !(d.step() || lacks_last || args.len() > n) || inst.last().is_none() {
        call_args(cx, inst, Callee::Def(c), written, previous, &args.cell)?;
        return Ok((if d.sig.gives_nothing() { previous.clone() } else { result }, previous.clone()));
    }
    let want = inst.last().unwrap().into_owned();
    let given = match at_n {
        Some(q) => value_as(cx, q, &want, previous, |cx| format!("{} takes {}", d.shown(), def_sig(cx, c).0.last.as_ref().unwrap()))?,
        None => previous.clone(),
    };
    if matches!(cx.resolve(&given), Ty::Nothing) {
        call_args(cx, inst, Callee::Def(c), written, &given, &args.cell)?;
        let left: Vec<Ty> = inst.sig.params.iter().skip(written.len()).map(|p| inst.ty(&p.ty).into_owned()).chain([want.clone()]).collect();
        return Ok((cx.unfilled(&d.shown(), &Ty::function(&left, result)), want));
    }
    let on_call = d.inline && !d.step();
    let reads = ((!written.is_empty() || on_call) && args.len() <= n).then(|| cx.fresh());
    let kind = match () {
        _ if d.inline && (d.step() || !d.sig.gives_nothing()) => Kind::Inline,
        _ if at_n.is_some() => Kind::Written,
        _ if d.sig.gives_nothing() => Kind::NoResult,
        _ => Kind::Filled,
    };
    cx.site(kind, Some(inst), || d.shown());
    let gives = cx.junction(Rule::Last, &given, &want, &result, At::Feed(args.cell.clone()), Allow::Any, reads.as_ref(), move |cx, f, g, w| {
        let d = &c.def;
        let sig = def_sig(cx, c).0;
        Some(match f {
            Fault::NoPrevious => no_output(cx, g, &format!("{} takes {}", d.shown(), sig.last.as_ref().unwrap())),
            Fault::Default if let Some(a) = at_n => opt_needed(cx, &super::ast::stage(a), g),
            _ if let Some(a) = at_n.filter(|a| matches!(a, Pipe::Apply(_)) && matches!(cx.resolve(g), Ty::Fn(..))) => mismatch(&super::elab::says_fn(a), &format!("{} takes {}", d.shown(), sig.last.as_ref().unwrap())),
            _ => takes_error(cx, &d.shown(), &sig, g, w, at_n),
        })
    })?;
    match &reads {
        Some(reads) => call_args(cx, inst, Callee::Def(c), written, reads, &args.cell)?,
        None if args.len() > n => call_args(cx, inst, Callee::Def(c), written, previous, &args.cell)?,
        None => {}
    }
    // The body of an `@inline` one that takes no value but its parameters runs on the value at the call.
    let on = if on_call { reads.unwrap_or_else(|| previous.clone()) } else { want };
    Ok((if d.sig.gives_nothing() && kind != Kind::NoResult { previous.clone() } else { gives }, on))
}

/// Checks the application `a` on `previous`: its arguments, and `previous` where it fills the
/// last parameter left; what it gives, which is written into `a` for the run.
fn apply<'a>(cx: &mut Infer<'a>, a: &'a Apply, previous: &Ty) -> Result<Ty, String> {
    let sig = match &a.head {
        Head::Call { call: Pipe::App(Fun::Builtin(b), _), .. } => Some((std::borrow::Cow::Borrowed(&b.sig), false)),
        Head::Call { call: Pipe::App(Fun::Def(c), _), .. } if c.def.inline => Some((std::borrow::Cow::Owned(expanded_sig(&c.def)), false)),
        Head::Call { call: Pipe::App(Fun::Def(c), _), .. } => Some(def_sig(cx, c)),
        _ => None,
    };
    let inst = match &sig {
        Some((s, false)) if matches!(&a.head, Head::Call { call: Pipe::App(Fun::Def(c), _), .. } if c.def.inline) => Some(cx.unknowns_of(s)),
        Some((s, false)) => Some(cx.instance(s)),
        Some((s, true)) => Some(Inst::plain(s)),
        None => None,
    };
    match (&inst, &a.head) {
        (Some(i), Head::Call { call: Pipe::App(Fun::Builtin(b), args), .. }) if b.constrained => cx.wants(i, args.cell.clone(), || Who::Named(crate::sym::Full::new(b.module, b.name))),
        (Some(i), Head::Call { call: Pipe::App(Fun::Def(c), args), .. }) if !c.def.inline => {
            let own = matches!(sig, Some((_, true)));
            wants_call(cx, c, i, own, args.cell.clone());
            cx.record_instance(c, i, own);
        }
        _ => {}
    }
    if let (Some(i), Head::Call { call: Pipe::App(Fun::Builtin(_), args), .. }) = (&inst, &a.head) {
        cx.tell_call(&args.cell, i, None);
    }
    // The holes and the result in the variables of the call's instance, or fresh ones alike.
    let all = Ty::Tuple(a.holes.iter().map(|p| p.ty.clone()).chain([a.result.clone()]).collect());
    let all = match (&inst, &a.head) {
        (Some(i), Head::Call { call: Pipe::App(Fun::Def(c), args), .. }) if c.def.inline => inline_holes(cx, a, c, args, i),
        (Some(i), _) => i.ty(&all).into_owned(),
        (None, _) => fresh_vars(cx, &all),
    };
    let (result, holes) = all.positions().expect("a tuple of the types").split_last().expect("a result");
    let (holes, result) = (holes.to_vec(), result.clone());
    // Those of a function value are the ones its type has, whose `_`s `fresh_vars` made anew.
    let held = match &a.head {
        Head::Value(Pipe::Var(Slot::Local(n, Holds::Fn(t, _))), args) => Some((cx.fn_held(*n, t), args.len())),
        Head::Value(Pipe::Var(Slot::Param(i, ..)), args) => Some((cx.params[cx.base + *i].clone(), args.len())),
        _ => None,
    };
    if let Some((t, given)) = held {
        let all: Vec<Ty> = (0..given).map(|_| cx.fresh()).chain(holes.iter().cloned()).collect();
        cx.same_type(&t, &Ty::function(&all, result.clone()));
    }
    let gives = Ty::function(&holes, result.clone());
    if a.takes_previous
        && let Some(last) = a.holes.last()
    {
        let at_last = holes.last().cloned().expect("a hole");
        if matches!(cx.resolve(previous), Ty::Nothing) {
            head(cx, a, &at_last, &crate::types::NOTHING, inst.as_ref(), &result)?;
            return Ok(cx.unfilled(&a.name(), &gives));
        }
        // The parameters left take one value, a tuple of them where there are several.
        let want = match &holes[..] {
            [h] => h.clone(),
            hs => Ty::Tuple(hs.iter().cloned().collect()),
        };
        let whole = matches!(a.head, Head::Value(..)) && !gives_whole_fn(a);
        let nothing = matches!(result, Ty::Nothing);
        let in_place = matches!(&a.head, Head::Call { call: Pipe::App(Fun::Def(c), _), .. } if c.def.inline && (c.def.step() || !nothing));
        match () {
            _ if in_place => cx.site(Kind::Inline, None, || a.name()),
            _ if nothing => cx.site(Kind::NoResult, inst.as_ref(), || a.name()),
            _ => cx.site(Kind::Filled, inst.as_ref(), || a.name()),
        }
        // Its arguments read the value the junction hands it, before a `@convert` (16-X).
        let reads = cx.fresh();
        let allow = if whole { Allow::AsIs } else { Allow::Any };
        let (at, r) = (At::Feed(a.feed.clone()), &result);
        let t = cx.junction(Rule::Last, previous, &want, r, at, allow, Some(&reads), move |cx, _, g, w| {
            let named = |h: &crate::types::Param, w: &Ty| match h.name.is_empty() {
                true => h.ty.to_string(),
                false => param_at(cx, h, w),
            };
            let shown = match (&a.holes[..], &cx.resolve(w)) {
                ([_], w) => named(last, w),
                (hs, Ty::Tuple(ws)) => format!("({})", hs.iter().zip(ws.iter()).map(|(h, w)| named(h, w)).collect::<Vec<_>>().join(", ")),
                _ => unreachable!("the parameters left take a tuple"),
            };
            let sig = match &a.head {
                Head::Call { call: Pipe::App(Fun::Builtin(b), _), .. } => format!(": {}", b.sig),
                Head::Call { call: Pipe::App(Fun::Def(c), _), .. } => format!(": {}", def_sig(cx, c).0),
                _ => String::new(),
            };
            Some(format!("{} takes {shown}; here it gets {}{sig}", a.name(), what(cx, g)))
        })?;
        head(cx, a, &at_last, &reads, inst.as_ref(), &result)?;
        // A function without a result passes on the value it is given.
        return Ok(if nothing && in_place { previous.clone() } else { t });
    }
    // With parameters left it has no previous step's output, so its arguments read none.
    let (want, reads) = match holes.last() {
        Some(h) => (h.clone(), &crate::types::NOTHING),
        None => (previous.clone(), previous),
    };
    head(cx, a, &want, reads, inst.as_ref(), &result)?;
    Ok(match matches!(cx.resolve(previous), Ty::Nothing) && !holes.is_empty() {
        true => cx.unfilled(&a.name(), &gives),
        false => gives,
    })
}

/// The types of the parameters left of the call `a` of the `@inline` function `c` with `args`
/// (some of them `Slot::Given`), the last parameter last, and its result, as a tuple: those of
/// `inst`, the instance of the signature its expansion is checked by.
fn inline_holes(cx: &mut Infer, a: &Apply, c: &Call, args: &[Pipe], inst: &Inst) -> Ty {
    let k = inst.sig.params.len();
    let last = inst.last().map_or_else(|| cx.fresh(), |t| t.into_owned());
    let mut holes: Vec<Option<Ty>> = vec![None; a.holes.len()];
    for (j, q) in args.iter().enumerate() {
        if let Pipe::Var(Slot::Given(h)) = q
            && let Some(slot) = holes.get_mut(*h)
        {
            *slot = Some(if j < k { inst.ty(&inst.sig.params[j].ty).into_owned() } else { last.clone() });
        }
    }
    let result = if c.def.sig.gives_nothing() { Ty::Nothing } else { cx.fresh() };
    Ty::Tuple(holes.into_iter().map(|t| t.unwrap_or_else(|| last.clone())).chain([result]).collect())
}

/// Whether the function value `a` applies takes the previous step's output as a step does: its type
/// reads the value it is given (`Ty::reads_given`).
fn gives_whole_fn(a: &Apply) -> bool {
    a.holes.last().is_some_and(|p| matches!(p.ty, Ty::Foreign(..) | Ty::Sum(_) | Ty::Rec(_) | Ty::Var(_)))
}

/// Checks the head of the application `a`, whose call takes `previous`, by the instance `inst`
/// of the function it calls; its arguments read `reads`.
fn head<'a>(cx: &mut Infer<'a>, a: &'a Apply, previous: &Ty, reads: &Ty, inst: Option<&Inst>, result: &Ty) -> Result<(), String> {
    match (&a.head, inst) {
        (Head::Call { call: Pipe::App(Fun::Builtin(b), args), .. }, Some(inst)) => {
            let want = inst.last().map_or_else(|| previous.clone(), |t| t.into_owned());
            cx.fits(previous, &want, false);
            if let Some(c) = crate::types::sums::cases(b) {
                return case_branches(cx, b, c, args, inst, &inst.result());
            }
            let n = match b.sig.params.last().is_some_and(|p| p.rep == Rep::Many) {
                true => args.len(),
                false => b.sig.params.len().min(args.len()),
            };
            call_args(cx, inst, Callee::Builtin(b), &args[..n], reads, &args.cell)
        }
        (Head::Call { call: Pipe::App(Fun::Def(c), args), written, .. }, Some(inst)) => {
            let want = inst.last().map_or_else(|| previous.clone(), |t| t.into_owned());
            let n = inst.sig.params.len().min(args.len());
            call_args(cx, inst, Callee::Def(c), &args[..n], reads, &args.cell)?;
            let on = if c.def.step() { &want } else { reads };
            match c.def.inline {
                true => expansion(cx, c, written, param_types(c, inst, &want), on, result, a.unfilled()),
                false => Ok(()),
            }
        }
        (Head::Call { .. }, _) => Ok(()),
        (Head::Value(f, args), _) => {
            let ts: Vec<Ty> = args.iter().map(|(_, t)| fresh_vars(cx, t)).collect();
            if let Pipe::Var(Slot::Local(n, Holds::Fn(t, _))) = f {
                let r = cx.fresh();
                let f = ts.iter().rev().fold(r.clone(), |r, t| Ty::func(t.clone(), r));
                let t = cx.fn_held(*n, t);
                if !cx.unify(&t, &f) {
                    return Err(format!("{} holds {}; here it is used as {}", n.written(), cx.zonk(&t), cx.zonk(&f)));
                }
                if a.holes.is_empty() {
                    cx.unify(&r, result);
                }
            }
            if let Pipe::Var(Slot::Param(i, ..)) = f {
                let i = cx.base + *i;
                let r = cx.fresh();
                let f = ts.iter().rev().fold(r.clone(), |r, t| Ty::func(t.clone(), r));
                let t = cx.params[i].clone();
                if !cx.unify(&t, &f) {
                    let n = cx.names[i];
                    let n = if super::ast::operand(n).is_some() { n.to_string() } else { format!("parameter {n}") };
                    return Err(format!("{n} is used as {} and as {}", cx.zonk(&t), cx.zonk(&f)));
                }
                if a.holes.is_empty() {
                    cx.unify(&r, result);
                }
            }
            for (k, ((q, _), t)) in args.iter().zip(ts).enumerate() {
                arg(cx, &t, q, reads, Owner::Apply(a, t.clone()), At::Wrap(a.feed.clone(), k))?;
            }
            Ok(())
        }
    }
}

/// The type of the global variable at `i`, which its definition gives; one to be found while
/// that definition is checked.
fn global_type(cx: &mut Infer, i: usize) -> Ty {
    crate::interp::vars::type_of(i).unwrap_or_else(|| cx.fresh())
}

/// Checks the positions of a tuple evaluated on `previous`: expressions, function values, and
/// steps whose values the positions hold; the tuple's type. A position read in each way its
/// type may pick (`ast::Choice`) is checked in the reading the type the check gives it picks.
/// `want`: the types of the positions at the call the tuple is an argument of.
fn positions<'a>(cx: &mut Infer<'a>, ps: &'a [(Pipe, Ty)], cell: Cell, previous: &Ty, want: Option<&[Ty]>) -> Result<Ty, String> {
    let mut ts = Vec::with_capacity(ps.len());
    for (i, (q, t)) in ps.iter().enumerate() {
        let at = At::Wrap(cell.clone(), i);
        let want = want.map(|ws| &ws[i]);
        ts.push(match q {
            Pipe::Choice(c) => {
                let v = want.cloned().unwrap_or_else(|| cx.fresh());
                let (previous, out, placed) = (previous.clone(), v.clone(), want.is_some());
                chosen(cx, c, v.clone(), move |cx, k, _| {
                    let q = c.reading(k)?;
                    if k != Choice::VALUE {
                        // The type written out, as outside a group: what the position gives is
                        // converted to it.
                        let t = cx.zonk(&out);
                        return fn_position(cx, q, &t, at);
                    }
                    if placed {
                        return position(cx, q, t, Some(&out), &previous, at).map(|_| ());
                    }
                    let g = position(cx, q, t, None, &previous, at)?;
                    match cx.unify(&out, &g) {
                        true => Ok(()),
                        false => Err(format!("{} gives {}, where {} is taken", super::ast::stage(q), cx.zonk(&g), cx.zonk(&out))),
                    }
                })?;
                v
            }
            q => position(cx, q, t, want, previous, at)?,
        });
    }
    Ok(Ty::Tuple(ts.into()))
}

/// Checks the position `q` of a tuple read as `t` says, evaluated on `previous`; its type. `t`
/// is in the variables of the signature it was read by, which `want` gives at the call.
fn position<'a>(cx: &mut Infer<'a>, q: &'a Pipe, t: &Ty, want: Option<&Ty>, previous: &Ty, at: At) -> Result<Ty, String> {
    Ok(match (t, q) {
        (Ty::Var(super::elab::ELEM), Pipe::Var(Slot::Param(i, ..))) => {
            let g = cx.params[cx.base + *i].clone();
            match want {
                Some(w) => place(cx, q, &g, w, at)?,
                None => g,
            }
        }
        (t, q @ Pipe::Var(Slot::Param(..) | Slot::Local(_, Holds::Fn(..)))) if want.unwrap_or(t).reads_given() && t.is_function() => {
            let t = want.cloned().unwrap_or_else(|| fresh_vars(cx, t));
            fn_position(cx, q, &t, at)?;
            t
        }
        (t, Pipe::Var(Slot::Param(i, ..))) if t.is_function() => {
            let (t, i) = (want.cloned().unwrap_or_else(|| fresh_vars(cx, t)), cx.base + *i);
            let have = cx.params[i].clone();
            if !cx.fn_runs_as(&have, &t) {
                return Err(format!("parameter {} is used as {} and as {}", cx.names[i], cx.zonk(&have), cx.zonk(&t)));
            }
            have
        }
        (_, Pipe::Var(Slot::Local(n, Holds::Fn(t, _)))) => cx.fn_held(*n, t),
        (t, q) if t.is_function() => {
            let t = want.cloned().unwrap_or_else(|| fresh_vars(cx, t));
            fn_position(cx, q, &t, at)?;
            t
        }
        _ => {
            let g = match want {
                Some(w) => tuple_as(cx, q, w, previous)?,
                None => value_step(cx, q, previous, |_| POSITION.into())?,
            };
            if matches!(cx.resolve(&g), Ty::Fn(..)) && cx.zonk(&g).no_result() {
                return Err(format!("{} gives {}", super::ast::stage(q), what(cx, &g)));
            }
            match want {
                Some(w) => place(cx, q, &g, w, at)?,
                None => g,
            }
        }
    })
}

/// The value of type `g` that the position `q` of a tuple gives, made the type `w` the place of
/// that position takes, as an argument is; `w`.
fn place<'a>(cx: &mut Infer<'a>, q: &'a Pipe, g: &Ty, w: &Ty, at: At) -> Result<Ty, String> {
    let (equal, i) = (cx.declared_var(w), at.position());
    cx.site(Kind::Value, None, || super::ast::stage(q));
    cx.junction(Rule::Arg, g, w, w, at, Allow::Whole, None, move |cx, f, g, w| {
        let takes = format!("position {i} of the tuple takes {}", cx.zonk(w));
        Some(match f {
            Fault::Default => opt_needed(cx, &super::ast::stage(q), g),
            Fault::NoPrevious => no_output(cx, g, &takes),
            _ => format!("{takes}; {}", step_gives(cx, q, g, w, equal)),
        })
    })?;
    Ok(w.clone())
}

/// Checks the position `q` of a tuple that holds a function of type `t`: a step on the value
/// it is given where `t` takes one value and gives no function, its result made the type `t`
/// gives by a `@convert` written at `at` where it is another, a function written alone given as
/// it is; else a function value.
fn fn_position<'a>(cx: &mut Infer<'a>, q: &'a Pipe, t: &Ty, at: At) -> Result<(), String> {
    let i = at.position();
    let takes = move |cx: &Infer, t: &Ty| format!("position {i} of the tuple takes {}", cx.zonk(t));
    match t {
        Ty::Fn(a, r) if t.reads_given() => {
            let t = t.clone();
            fn_arg(cx, q, a, r, at, move |cx, as_| takes(cx, as_.unwrap_or(&t)))
        }
        _ => {
            let g = fn_value(cx, q, &at)?;
            match cx.fn_runs_as(&g, t) {
                true => Ok(()),
                false => Err(format!("{}; {} is {}", takes(cx, t), super::ast::stage(q), cx.zonk(&g))),
            }
        }
    }
}

/// Checks an argument for a parameter of type `t` (a function, a list, an element or a
/// tuple) of a call whose function takes `previous`: a function of that value is given
/// it, and what it gives goes where its result is. How its result is made the value its
/// parameter takes is written at `at`.
fn arg<'a>(cx: &mut Infer<'a>, t: &Ty, a: &'a Pipe, previous: &Ty, owner: Owner<'a>, at: At) -> Result<(), String> {
    let gives = match t {
        Ty::Fn(w, v) if t.reads_given() => {
            return fn_arg(cx, a, w, v, at, move |cx, t| t.map_or_else(|| owner.show(cx), |t| owner.show_as(cx, t)));
        }
        Ty::Fn(..) => {
            if let Pipe::Var(Slot::Param(i, ..)) = a {
                let i = cx.base + *i;
                let have = cx.params[i].clone();
                let fits = match have {
                    Ty::Var(_) => cx.unify(&have, t),
                    _ => cx.fn_runs_as(&have, t),
                };
                if !fits {
                    return Err(format!("parameter {} is used as {} and as {t}", cx.names[i], cx.zonk(&have)));
                }
                return Ok(());
            }
            let g = fn_value(cx, a, &at)?;
            if !cx.fn_runs_as(&g, t) {
                return Err(format!("{}; {} is {}", owner.show(cx), super::ast::stage(a), cx.zonk(&g)));
            }
            return Ok(());
        }
        Ty::Foreign(..) | Ty::Sum(_) | Ty::Rec(_) | Ty::Var(_) | Ty::Tuple(_) => match a {
            Pipe::Name(n) => cx.local(*n).unwrap_or_else(|| cx.fresh()),
            a => value_as(cx, a, t, previous, |cx| owner.show(cx))?,
        },
        _ => return Ok(()),
    };
    let (base, equal) = (cx.base, cx.declared_var(t));
    let op = operand_of(cx, a);
    cx.site(Kind::Value, None, || super::ast::stage(a));
    cx.junction(Rule::Arg, &gives, t, t, at, Allow::Any, None, move |cx, f, g, w| {
        Some(match a {
            a if f == Fault::Default => opt_needed(cx, &super::ast::stage(a), g),
            _ if let Some((name, _, o)) = &op => operand_error(cx, name, o, g, w),
            Pipe::Var(Slot::Local(n, Holds::Value)) if cx.names[base..base + cx.span].contains(n) => format!("{}; parameter {n} is {}", owner.show(cx), cx.zonk(g)),
            a if noun(cx, w) => value_error(cx, f, g, w, a, &owner.show(cx)),
            _ if let Some(m) = mapped(cx, a, g, w) => m,
            Pipe::Var(Slot::Param(i, ..)) => format!("{}; parameter {} is {}", owner.show(cx), cx.names[base + *i], cx.zonk(g)),
            a => format!("{}; {}", owner.show_as(cx, w), step_gives(cx, a, g, w, equal)),
        })
    })?;
    Ok(())
}

/// The types of a function's parameters (those of `params` that are not its last one), its last
/// parameter and its result by the check of its body.
pub(crate) struct DefTypes {
    pub(crate) params: Vec<Ty>,
    pub(crate) last: Ty,
    pub(crate) result: Ty,
    pub(crate) out: Option<std::sync::Arc<super::ast::RoleCall>>,
    /// What its calls need of the implementations, in the variables of its signature.
    pub(crate) obs: Vec<crate::types::traits::Ob>,
    /// The types the check records on its body.
    pub(crate) recorded: super::infer::Recorded,
}

/// A function's body to check (`check_defs`): `what` names it in errors, `full` is its full
/// name; `names` and `params` are its parameters, their types written or given by their uses
/// (`None` for one to infer), `lead` the one that is its last parameter; `last`, that parameter's
/// type where it is known (the value an expression reads implicitly, the earlier definition's),
/// else what the body takes; `result`, the earlier definition's result, which the body must give.
/// `body` is checked on a value of that type.
pub(crate) struct DefCheck<'a> {
    /// Its constraints, which the calls of it in the group need.
    pub(crate) wheres: &'a crate::types::traits::WhereCell,
    /// The type variables of the types written are shared by all of them (a method's).
    pub(crate) link: bool,
    pub(crate) what: &'a str,
    pub(crate) full: crate::sym::Full,
    pub(crate) names: &'a [crate::sym::Sym],
    pub(crate) params: &'a [Option<Ty>],
    pub(crate) lead: Option<usize>,
    pub(crate) last: Option<&'a Ty>,
    pub(crate) result: Option<&'a Ty>,
    pub(crate) body: &'a Pipe,
}

/// What the bodies of a group of functions that call each other say of their types
/// (`DefTypes`), one each. They are inferred together, a call inside the group with the types
/// the callee has there, and generalized after the whole group; a type no body fixes is a type
/// variable of the signature.
pub(crate) fn check_defs(group: &[DefCheck]) -> Result<Vec<DefTypes>, String> {
    let names: Vec<Name> = group.iter().flat_map(|d| d.names.iter().map(|n| Name::from(*n))).collect();
    let cx = &mut Infer::none();
    cx.record = true;
    cx.reserve(64 * group.len());
    cx.names = names;
    let mut parts = Vec::with_capacity(group.len());
    for d in group {
        let base = cx.params.len();
        let mut linked: Vec<(u32, Ty)> = Vec::new();
        let mut seed = |cx: &mut Infer, t: &Ty| match d.link {
            true => seed_in(cx, t, &mut linked),
            false => seed(cx, t),
        };
        let ps: Vec<Ty> = d.params.iter().map(|t| match t {
            Some(t) => seed(cx, t),
            None => cx.fresh(),
        }).collect();
        let previous = match (d.lead, d.last) {
            (Some(i), _) => ps[i].clone(),
            (None, Some(t)) => seed(cx, t),
            (None, None) => cx.fresh(),
        };
        let result = match d.result {
            Some(t) => seed(cx, t),
            None => cx.fresh(),
        };
        let others: Vec<Ty> = ps.iter().enumerate().filter(|(i, _)| Some(*i) != d.lead).map(|(_, t)| t.clone()).collect();
        cx.params.extend(ps);
        cx.own.push(Own { full: d.full, params: others.clone(), last: previous.clone(), result: result.clone() });
        cx.out.push(None);
        parts.push((base, others, previous, result));
    }
    let mut gives = Vec::with_capacity(group.len());
    for (k, (d, (base, ..))) in group.iter().zip(&parts).enumerate() {
        if k > 0 {
            cx.start_body();
        }
        (cx.base, cx.span, cx.body) = (*base, d.names.len(), k);
        let (_, _, previous, result) = &parts[k];
        let t = match d.result {
            Some(_) => value_body(cx, d.body, result, previous),
            None => step(cx, d.body, previous),
        }
        .and_then(|t| cx.settle().map(|_| t))
        .map_err(|e| format!("{}: {e}", group[cx.failed.unwrap_or(k)].what))?;
        if d.result.is_none() {
            cx.bodies.push((t.clone(), parts[k].3.clone()));
        }
        gives.push(t);
    }
    let what = |cx: &Infer, e: String| match cx.failed {
        Some(k) => format!("{}: {e}", group[k].what),
        None => format!("{}: {e}", group.iter().map(|d| d.what).collect::<Vec<_>>().join(", ")),
    };
    cx.choose().map_err(|(k, e)| format!("{}: {e}", group[k].what))?;
    cx.finish().map_err(|e| what(cx, e))?;
    for (k, (d, (_, _, previous, result))) in group.iter().zip(&mut parts).enumerate() {
        // A result only a call of itself gives is what it takes.
        if d.result.is_none() && matches!((cx.resolve(&gives[k]), cx.resolve(result)), (Ty::Var(a), Ty::Var(b)) if a == b) {
            cx.unify(&gives[k], previous);
        }
        cx.body = k;
        let (body, start) = (d.body, d.lead.is_none().then_some("(the body starts with no previous output)"));
        let wanted = match d.result {
            Some(_) => "its definition before gives",
            None if group.len() > 1 => "its calls in the functions it calls each other with take",
            None => "its calls in itself take",
        };
        let wrong = move |cx: &Infer, g: &Ty, r: &Ty| format!("the body gives {}{}, where {wanted} {}", cx.zonk(g), at_start(cx, body, g, start), cx.zonk(r));
        let none = |cx: &Infer, t: &Ty| matches!(cx.resolve(t), Ty::Nothing);
        if none(cx, &gives[k]) != none(cx, result) {
            return Err(format!("{}: {}", d.what, wrong(cx, &gives[k], result)));
        }
        cx.site(Kind::Result, None, || d.what.to_string());
        cx.junction(Rule::Arg, &gives[k], result, result, At::Out(k), Allow::Any, None, move |cx, _, g, r| Some(match cx.zonk(g).no_result() {
            true => format!("the body gives a function without a result{}, which is no value", at_start(cx, body, g, start)),
            false => wrong(cx, g, r),
        }))
            .map_err(|e| format!("{}: {e}", group[cx.failed.unwrap_or(k)].what))?;
    }
    cx.finish().map_err(|e| what(cx, e))?;
    let general: Vec<(Vec<Ty>, Vec<u32>)> = parts
        .into_iter()
        .map(|(_, others, previous, result)| {
            let mut all = others;
            all.push(previous);
            all.push(result);
            cx.generalize(&all)
        })
        .collect();
    let orders: Vec<&[u32]> = general.iter().map(|g| &g.1[..]).collect();
    let obs: Vec<Vec<crate::types::traits::Ob>> = (0..group.len()).map(|k| obligations(cx, k, &orders, group)).collect();
    let recorded = cx.write_checked_in(general.iter().map(|g| g.1.clone()).collect());
    Ok(general
        .into_iter()
        .zip(obs)
        .enumerate()
        .map(|(k, ((mut ts, _), obs))| {
            let result = ts.pop().unwrap();
            let previous = ts.pop().unwrap();
            DefTypes { params: ts, last: previous, result, out: cx.out[k].clone(), obs, recorded: recorded.clone() }
        })
        .collect())
}

/// What the calls in the body of the function at `k` of the group need of the
/// implementations, in the variables of its signature (`orders[k]`, the variables of the check
/// they stand for), those of no variable of it past `traits::FREE`.
fn obligations(cx: &Infer, k: usize, orders: &[&[u32]], group: &[DefCheck]) -> Vec<crate::types::traits::Ob> {
    use crate::types::traits::{FREE, Ob, Want};
    let mut memo = Default::default();
    let mut at = |t: &Ty| cx.zonk_memo(t, &mut memo).map_vars(&mut |v| Ty::Var(orders[k].iter().position(|o| *o == v).map_or(FREE + v, |i| i as u32)));
    cx.needs()
        .filter(|w| w.body == k)
        .filter_map(|w| {
            let (want, args) = match &w.need {
                super::infer::Need::Trait(t) => (Want::Trait(t.clone()), w.args.iter().map(&mut at).collect()),
                super::infer::Need::Compare => (Want::Compare, w.args.iter().map(&mut at).collect()),
                super::infer::Need::Def(c) => (Want::Def(c.clone()), w.args.iter().map(&mut at).collect()),
                super::infer::Need::Own(j) if orders[*j].is_empty() => return None,
                super::infer::Need::Own(j) => (Want::Def(group[*j].wheres.clone()), orders[*j].iter().map(|v| at(&Ty::Var(*v))).collect()),
            };
            Some(Ob { want, args, cell: w.cell.clone(), who: w.who.clone() })
        })
        .collect()
}

/// `seed` with the variables of the types read before (`seen`) the same.
fn seed_in(cx: &mut Infer, t: &Ty, seen: &mut Vec<(u32, Ty)>) -> Ty {
    t.map_vars(&mut |k| match seen.iter().find(|(j, _)| *j == k) {
        Some((_, v)) => v.clone(),
        None => {
            let v = cx.fresh();
            seen.push((k, v.clone()));
            v
        }
    })
}

/// The type `t` a definition is read with, its type variables (from a signature, or an
/// element type elaboration left open) fresh variables of `cx`.
fn seed(cx: &mut Infer, t: &Ty) -> Ty {
    let mut fresh: Vec<(u32, Ty)> = Vec::new();
    t.map_vars(&mut |k| match fresh.iter().find(|(j, _)| *j == k) {
        Some((_, v)) => v.clone(),
        None => {
            let v = cx.fresh();
            fresh.push((k, v.clone()));
            v
        }
    })
}

/// A local variable of the top-level statements so far, its type by their check, and whether it
/// is a function variable.
pub(crate) type TopLocal = (Name, Ty, bool);

/// Binds the top-level local variables `locals` of the statements before.
pub(crate) fn bind_tops(cx: &mut Infer, locals: &[TopLocal]) {
    for (n, t, function) in locals {
        match function {
            true => _ = cx.fn_held(*n, t),
            false => {
                let t = fresh_vars(cx, t);
                cx.bind_local(*n, t);
            }
        }
    }
}

/// The types of the top-level local variables `locals` and of the value `previous` the steps
/// before give, after the top-level steps `tops`; after an error the value's type is a
/// variable.
pub(crate) fn top_types(locals: &mut Vec<TopLocal>, previous: &mut Ty, tops: &[crate::interp::run::Top]) {
    let cx = &mut Infer::none();
    bind_tops(cx, locals);
    let mut t = fresh_vars(cx, previous);
    let mut ok = true;
    for top in tops.iter().filter(|top| top.gives != crate::interp::run::Gives::Fn) {
        match step(cx, &top.pipe, &t) {
            Ok(g) => t = g,
            Err(_) => {
                ok = false;
                break;
            }
        }
    }
    ok = ok && cx.finish().is_ok();
    *locals = cx.locals.iter().into_iter().map(|(n, t)| (n, cx.zonk(&t), cx.fns.contains(&(0, n)))).collect();
    *previous = if ok { cx.zonk(&t) } else { Ty::Var(0) };
}

/// The type the top-level definition `p` of a global variable gives it where none is recorded
/// yet, `p` checked as `top_types` checks a statement; else `p` checked against the type
/// recorded, and `None`.
pub(crate) fn defined_type(locals: &[TopLocal], previous: &Ty, p: &Pipe, module: Option<Sym>) -> Result<Option<Ty>, String> {
    let cx = &mut Infer::none();
    cx.module = module;
    bind_tops(cx, locals);
    let t = fresh_vars(cx, previous);
    step(cx, p, &t)?;
    cx.finish()?;
    Ok(cx.defined.take().map(|g| cx.zonk(&g)))
}
