//! What each way of writing gives, and what it asks of what it is made of.

use super::marks::{cases, sig};
use super::*;
use crate::host::builtins::BuiltinRef;
use crate::interp::eval::infix;
use crate::sema::ast::{Apply, Told};
use crate::types::Sig;
use crate::types::sums::Form;

/// The types of a callee at one call: its parameters, the last one last, and its result.
struct Inst {
    params: Vec<T>,
    result: T,
    /// It gives no value.
    nothing: bool,
    /// It is of the group, whose types are not declared.
    own: bool,
}

/// Whether `b` is `==`.
fn compares(b: &BuiltinRef) -> bool {
    use crate::types::traits::{Core, core};
    b.sig.is_op() && core(Core::Eq).is_some_and(|t| *b == t.methods[0])
}

impl<'a> Judge<'a> {
    // Variables.

    fn held(&self, n: Name) -> Option<T> {
        let mut at = Some(self.scope);
        while let Some(k) = at {
            if let Some(t) = self.scopes[k].vars.get(&n) {
                return Some(*t);
            }
            at = self.scopes[k].up;
        }
        None
    }

    fn held_here(&self, n: Name) -> Option<T> {
        self.scopes[self.scope].vars.get(&n).copied()
    }

    /// The variable `n` read, one of a type not known where nothing bound it.
    pub(super) fn var(&mut self, s: &mut Solver, n: Name) -> T {
        self.held(n).unwrap_or_else(|| self.bound(s, n).0)
    }

    /// The type of the variable `n` bound here, and whether it was bound before.
    fn bound(&mut self, s: &mut Solver, n: Name) -> (T, bool) {
        match self.held_here(n) {
            Some(t) => (t, true),
            None => {
                let t = s.types.unknown();
                self.scopes[self.scope].vars.insert(n, t);
                (t, false)
            }
        }
    }

    /// `f` where the variables bound are those of a function value that copies the others.
    fn inside(&mut self, f: impl FnOnce(&mut Self)) {
        let up = self.scope;
        self.scopes.push(Scope { up: Some(up), ..Scope::default() });
        self.scope = self.scopes.len() - 1;
        f(self);
        self.scope = up;
    }

    fn def(&self) -> Option<&'a DefCheck<'a>> {
        self.own.get(self.body).map(|o| o.def)
    }

    /// Binds here the variable `n`, for which the type `ty` is written.
    fn bound_as(&mut self, s: &mut Solver, n: Name, ty: T, i: u32) {
        match self.held_here(n) {
            Some(had) => _ = s.equal(i, ty, had),
            None => _ = self.scopes[self.scope].vars.insert(n, ty),
        }
    }

    /// The value of type `t` bound to the variable `n`, for which no type is written; none where the
    /// value goes there by a `put`.
    fn first(&mut self, s: &mut Solver, n: Name, t: T, i: u32) -> Option<Id> {
        self.values.push((i, t));
        match self.bound(s, n) {
            (had, true) => Some(s.put(i, t, had)),
            (had, false) => {
                s.equal(i, t, had);
                None
            }
        }
    }

    pub(super) fn slot(&mut self, s: &mut Solver, x: &'a Slot) -> T {
        match x {
            Slot::Global(k) => match crate::interp::vars::type_of(*k) {
                Some(t) => read_ty(s, &t),
                None => s.types.unknown(),
            },
            Slot::Local(n, Holds::Fn(t, _)) => match self.held(*n) {
                Some(t) => t,
                None => {
                    let t = read_ty(s, t);
                    self.scopes[self.scope].vars.insert(*n, t);
                    t
                }
            },
            Slot::Local(n, _) | Slot::Param(_, n, _) => self.var(s, *n),
            Slot::Given(_) | Slot::Blank => s.types.unknown(),
        }
    }

    /// Notes the variable `p` of type `t`, read as a value, where it is a parameter without a type.
    fn untyped(&mut self, p: &Pipe, t: T, i: u32) {
        if let Pipe::Var(x) = p
            && written_for(self.def(), x) == Some(None)
        {
            self.names.push((i, t));
        }
    }

    // Steps.

    /// The type of the value `p` gives where one is taken, the one before it where it gives none.
    pub(super) fn value(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>) -> T {
        let p = only(p);
        if let Pipe::Var(x) = p
            && !(v.is_some() && typed_fn(self.def(), x))
        {
            let t = self.slot(s, x);
            if v.is_some() || self.unread {
                self.untyped(p, t, i);
            }
            return t;
        }
        match (self.step(s, p, i, v), v) {
            (Some(t), _) if s.types.function(t).is_some_and(|(_, r)| matches!(s.types.head(r), Some(Con::Nothing))) => self.wrong(s, i, "a function without a result"),
            (Some(t), _) => t,
            (None, Some(v)) if !matches!(p, Pipe::App(..) | Pipe::Apply(_)) => v.ty,
            (None, _) => self.wrong(s, i, "no value"),
        }
    }

    /// `value`, where `p` is the body of a function for `body`: a call without a result passes the value
    /// before it on.
    pub(super) fn value_at(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, body: bool) -> T {
        match v {
            Some(v) if body && !self.mark(i).gives => {
                self.step(s, p, i, Some(v));
                v.ty
            }
            v => self.value(s, p, i, v),
        }
    }

    /// Runs the steps `ps`, the first of them the node at `i`: the value after them, what they give
    /// and the number of the next node.
    pub(super) fn steps(&mut self, s: &mut Solver, ps: &'a [Pipe], mut i: u32, mut v: Option<Before>) -> (Option<Before>, Option<T>, u32) {
        let mut gives = None;
        for p in ps {
            if let Some(t) = self.step(s, p, i, v) {
                (v, gives) = (Before::of(t), Some(t));
            }
            i = self.mark(i).end;
        }
        (v, gives, i)
    }

    /// The type of the value the step `p` gives after `v`; none where it gives none.
    pub(super) fn step(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>) -> Option<T> {
        deep(|| self.step_in(s, only(p), i, v))
    }

    fn step_in(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>) -> Option<T> {
        match p {
            Pipe::Seq(ps) => self.steps(s, ps, i + 1, v).1,
            Pipe::Lit(l) => Some(read_ty(s, l.ty())),
            Pipe::Name(_) => None,
            Pipe::Var(x) => {
                let f = self.slot(s, x);
                let typed = typed_fn(self.def(), x);
                match v {
                    Some(v) if typed || !v.at_call && written_for(self.def(), x) == Some(None) => Some(self.called(s, p, f, typed, &[], i, v)),
                    v => {
                        if v.is_some() || self.unread {
                            self.untyped(p, f, i);
                        }
                        Some(f)
                    }
                }
            }
            Pipe::FnValue(q) => match &**q {
                Pipe::App(f, args) => {
                    let inst = self.instance(s, f, args);
                    if let (Fun::Builtin(b), Some(t)) = (f, inst.params.last()) {
                        self.each(b, args, *t);
                    }
                    Some(s.types.func(&inst.params, inst.result))
                }
                _ => Some(self.wrong(s, i, "no function")),
            },
            Pipe::Tuple(ps, _) => {
                let mut k = i + 1;
                let mut ts = Vec::with_capacity(ps.len());
                for (q, _) in ps.iter() {
                    // A function's name is that function there.
                    ts.push(match only(q) {
                        Pipe::Var(x) => self.slot(s, x),
                        _ => self.value(s, q, k, v),
                    });
                    k = self.mark(k).end;
                }
                Some(s.types.tuple(&ts))
            }
            Pipe::App(f, args) => self.call(s, p, f, args, i, v),
            Pipe::Apply(a) => self.apply(s, p, a, i, v),
            Pipe::Bind(x, q, cell, w) => {
                self.bind(s, x, q, cell, w.as_deref(), i, v);
                None
            }
            Pipe::Unpack(xs, q, w) => {
                self.unpack(s, xs, q, w.as_deref(), i, v);
                None
            }
            Pipe::Choice(_) => Some(self.wrong(s, i, "no reading")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn bind(&mut self, s: &mut Solver, x: &'a Slot, q: &'a Pipe, cell: &'a Cell, w: Option<&'a Ty>, i: u32, v: Option<Before>) {
        let w = w.filter(|w| !w.is_hole());
        let place = |ty: T| Place { ty, decl: None, at: Some((cell, Told::FEED)), body: false };
        let want = match x {
            Slot::Global(k) => match crate::interp::vars::type_of(*k).as_ref().or(w) {
                Some(t) => read_ty(s, t),
                None => {
                    self.value(s, q, i + 1, v);
                    return;
                }
            },
            Slot::Local(n, Holds::Fn(t, _)) => {
                let ty = read_ty(s, t);
                match (crate::sema::ast::is_given(q), v) {
                    (true, Some(v)) => _ = s.equal(i, v.ty, ty),
                    _ => self.inside(|j| j.place(s, q, i + 1, None, place(ty))),
                }
                return self.bound_as(s, *n, ty, i);
            }
            Slot::Local(n, _) => match w {
                Some(w) => {
                    let ty = read_ty(s, w);
                    self.bound_as(s, *n, ty, i);
                    ty
                }
                None => match self.held_here(*n).filter(|_| ends_in_tuple(q)) {
                    Some(had) => had,
                    None => {
                        let t = self.value(s, q, i + 1, v);
                        let id = self.first(s, *n, t, i);
                        self.made.extend(id.map(|id| (id, For::Arg(cell, Told::FEED))));
                        return;
                    }
                },
            },
            _ => {
                self.wrong(s, i, "a parameter assigned");
                return;
            }
        };
        self.place(s, q, i + 1, v, place(want));
    }

    fn unpack(&mut self, s: &mut Solver, xs: &'a [Slot], q: &'a Pipe, w: Option<&'a Ty>, i: u32, v: Option<Before>) {
        let typed = |k: usize| w.and_then(|w| w.positions()?.get(k)).is_some_and(|t| !t.is_hole());
        let ts: Vec<T> = match w {
            Some(w) => {
                let w = read_ty(s, w);
                s.types.parts(w).to_vec()
            }
            None => xs.iter().map(|_| s.types.unknown()).collect(),
        };
        let want = s.types.tuple(&ts);
        match (0..xs.len()).any(typed) && ends_in_tuple(q) {
            true => self.place(s, q, i + 1, v, Place::of(want)),
            false => {
                let t = self.value(s, q, i + 1, v);
                s.equal(i, t, want);
            }
        }
        for (k, (x, t)) in xs.iter().zip(ts).enumerate() {
            if let Slot::Local(n, _) = x {
                match typed(k) {
                    true => self.bound_as(s, *n, t, i),
                    false => _ = self.first(s, *n, t, i),
                }
            }
        }
    }

    // Calls.

    fn instance(&mut self, s: &mut Solver, f: &'a Fun, args: &'a Args) -> Inst {
        if let Some(k) = self.own_at(f) {
            self.needs.push((self.body, &args.cell, Need::Own(k)));
            let o = &self.own[k];
            return Inst { params: o.params.iter().copied().chain(o.last).collect(), result: o.result, nothing: !o.gives, own: true };
        }
        let sig: &'a Sig = sig(f);
        let vars: Vec<T> = (0..sig.vars()).map(|_| s.types.unknown()).collect();
        let mut of = |t: &Ty| s.types.of(t, &mut |_, k| vars[k as usize]);
        let params = sig.params.iter().chain(&sig.last).map(|p| of(&p.ty)).collect();
        let result = of(&sig.result);
        match f {
            Fun::Def(_) if vars.is_empty() => {}
            Fun::Def(c) => self.needs.push((self.body, &args.cell, Need::Def(c, vars))),
            Fun::Builtin(b) if compares(b) => self.needs.push((self.body, &args.cell, Need::Compare(vars[0], Full::new(b.module, b.name)))),
            Fun::Builtin(b) => {
                for (k, t) in b.sig.wheres.iter().filter(|(k, _)| Some(*k) != b.sig.each()) {
                    self.needs.push((self.body, &args.cell, Need::Trait(t.clone(), vars[*k as usize], Full::new(b.module, b.name))));
                }
            }
        }
        Inst { params, result, nothing: sig.gives_nothing(), own: false }
    }

    /// The call `p` of `f` with the arguments `args`. One written with an operator is one function of
    /// the value before, however many calls in it read that.
    fn call(&mut self, s: &mut Solver, p: &'a Pipe, f: &'a Fun, args: &'a Args, i: u32, v: Option<Before>) -> Option<T> {
        let operator = match f {
            Fun::Builtin(b) => b.sig.is_op(),
            Fun::Def(c) => infix(&c.def),
        };
        let Some(v) = v.filter(|v| operator && v.expr.is_none()) else { return self.call_on(s, p, f, args, i, v) };
        let fills = s.types.unknown();
        self.exprs.push(Vec::new());
        let expr = Some(self.exprs.len() - 1);
        let gives = self.call_on(s, p, f, args, i, Some(Before { ty: fills, expr, at_call: v.at_call }));
        let readers = self.exprs.pop().expect("an expression");
        if readers.is_empty() {
            s.equal(i, fills, v.ty);
            return gives;
        }
        let (gives, out) = (gives?, s.types.unknown());
        let (readers, cells): (Vec<Reader>, Vec<_>) = readers.into_iter().unzip();
        let id = s.join(i, v.ty, &readers, gives, fills, out);
        self.made.push((id, For::Expr(&args.cell, cells)));
        Some(out)
    }

    fn call_on(&mut self, s: &mut Solver, p: &'a Pipe, f: &'a Fun, args: &'a Args, i: u32, v: Option<Before>) -> Option<T> {
        let sig: &'a Sig = sig(f);
        let inst = self.instance(s, f, args);
        let all = written(args);
        let left = if inst.own { inst.params.len().saturating_sub(all.len()) } else { lacks(sig, all.len()) };
        let each = sig.each().map(|_| sig.params.len() - 1);
        let branches = cases(f).map_or(0, |c| c.branches.len());
        let operands = matches!(f, Fun::Def(c) if infix(&c.def));
        let junction = left > 0 && each.is_none();
        let (on, fills) = self.handed(s, v, junction);
        let mut k = i + 1;
        for (n, a) in all.iter().enumerate() {
            match f {
                Fun::Builtin(b) if each.is_some_and(|e| n >= e) => {
                    let t = self.value(s, a, k, v.filter(|_| !matches!(only(a), Pipe::Var(_))));
                    self.each(b, args, t);
                }
                Fun::Builtin(b) if n < branches => self.branch(s, b, a, k, &inst, n),
                _ => {
                    let decl = sig.param(n).map(|p| &p.ty).filter(|_| !inst.own);
                    let many = !inst.own && sig.params.last().is_some_and(|p| p.rep == Rep::Many);
                    let ty = inst.params[if many { n.min(sig.params.len() - 1) } else { n }];
                    let place = Place { ty, decl, at: Some((&args.cell, n)), body: false };
                    if operands && one_param(&s.types, ty).is_some() {
                        self.operand(s, a, k, on, place);
                    } else {
                        if operands || matches!(f, Fun::Builtin(b) if b.sig.is_op()) {
                            self.values.push((k, ty));
                        }
                        self.place(s, a, k, on, place);
                    }
                }
            }
            k = self.mark(k).end;
        }
        if left == 0 {
            return (!inst.nothing).then_some(inst.result);
        }
        let lacking = &inst.params[inst.params.len() - left..];
        let Some(v) = v else {
            if let Fun::Builtin(b) = f
                && each.is_some()
            {
                self.each(b, args, lacking[0]);
            }
            return Some(s.types.func(lacking, inst.result));
        };
        if let Fun::Builtin(b) = f
            && each.is_some()
        {
            self.each(b, args, v.ty);
            return None;
        }
        let equal = left == 1 && !inst.own && matches!(sig.last.as_ref().or(sig.params.last()).map(|p| &p.ty), Some(Ty::Var(_)));
        let gives = if inst.nothing { s.types.own() } else { inst.result };
        let t = self.feed(s, i, v, lacking, equal, gives, fills, feed_cell(p));
        (!inst.nothing).then_some(t)
    }

    /// What the arguments of a step read, the value `v` before it: what the step is handed, where a
    /// junction of its own hands it one.
    fn handed(&self, s: &mut Solver, v: Option<Before>, junction: bool) -> (Option<Before>, Option<T>) {
        match v.filter(|v| junction && v.expr.is_none()) {
            Some(_) => {
                let t = s.types.unknown();
                (Before::of(t), Some(t))
            }
            None => (v, None),
        }
    }

    /// The value `v` goes to the step that lacks the parameters `lacking` and then gives `gives`:
    /// what comes of it.
    #[allow(clippy::too_many_arguments)]
    fn feed(&mut self, s: &mut Solver, i: u32, v: Before, lacking: &[T], equal: bool, gives: T, fills: Option<T>, cell: Option<&'a Cell>) -> T {
        let takes = match lacking {
            [t] => *t,
            ts => s.types.tuple(ts),
        };
        let reader = Reader { takes, equal };
        if s.types.function(v.ty).is_some_and(|(_, r)| matches!(s.types.head(r), Some(Con::Nothing))) {
            return self.wrong(s, i, "a function without a result");
        }
        if let Some(e) = v.expr.filter(|e| *e < self.exprs.len()) {
            self.exprs[e].push((reader, cell));
            return gives;
        }
        let (fills, out) = (fills.unwrap_or_else(|| s.types.unknown()), s.types.unknown());
        let id = s.join(i, v.ty, &[reader], gives, fills, out);
        self.made.extend(cell.map(|c| (id, For::Feed(c))));
        out
    }

    /// A value for a `TYPE...` parameter whose values each have a type of their own.
    fn each(&mut self, b: &'a BuiltinRef, args: &'a Args, t: T) {
        for (_, tr) in b.sig.wheres.iter().filter(|(k, _)| Some(*k) == b.sig.each()) {
            self.needs.push((self.body, &args.cell, Need::Trait(tr.clone(), t, Full::new(b.module, b.name))));
        }
    }

    /// The branch `n` of the `case` `b`.
    fn branch(&mut self, s: &mut Solver, b: &'a BuiltinRef, p: &'a Pipe, i: u32, inst: &Inst, n: usize) {
        let c = crate::types::sums::cases(b).expect("a case");
        let v = match (c.branches[n].form, one_param(&s.types, inst.params[n])) {
            (Form::Bare, _) => None,
            (_, Some((a, _))) => Before::of(a),
            (_, None) => Before::of(inst.params[n]),
        };
        let unread = std::mem::replace(&mut self.unread, false);
        match c.nothing {
            true => _ = self.step(s, p, i, v),
            false if matches!(only(p), Pipe::Var(_)) => {
                let t = self.step(s, p, i, v).expect("a value");
                s.equal(i, t, inst.result);
            }
            false => self.place(s, p, i, v, Place { ty: inst.result, decl: Some(&b.sig.result), at: None, body: false }),
        }
        self.unread = unread;
    }

    /// An operand of an `@inline` operator where a function is taken: it reads the value before the
    /// step it is written in, not the one the operator's body gives it.
    fn operand(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) {
        let m = self.mark(i);
        let handed_on = marks::handed_on(self.def(), p);
        let reads = if matches!(only(p), Pipe::Seq(_)) { m.inner } else { m.reads };
        if !handed_on && (v.is_none() && reads || !m.gives) {
            self.wrong(s, i, if m.gives { "no value before it" } else { "no value" });
            return;
        }
        if !handed_on && let Pipe::Var(x) = only(p) && !typed_fn(self.def(), x) {
            let t = self.slot(s, x);
            self.untyped(only(p), t, i);
            return self.given(s, i, t, to, self.alone(only(p)));
        }
        if v.is_none() || !m.reads || handed_on {
            let t = match handed_on {
                true => self.itself(s, only(p), i),
                false => self.beside(|j| j.value(s, p, i, None)),
            };
            return self.given(s, i, t, to, self.alone(p));
        }
        let (_, r) = one_param(&s.types, to.ty).expect("a function taken");
        let decl = to.decl.and_then(|t| t.one_param()).map(|(_, r)| r);
        self.body(s, p, i, v, Place { ty: r, decl, at: to.at, body: true })
    }

    /// The application `a`, the node `p` at `i`.
    fn apply(&mut self, s: &mut Solver, p: &'a Pipe, a: &'a Apply, i: u32, v: Option<Before>) -> Option<T> {
        let (x, args) = match &a.head {
            Head::Call { call: Pipe::App(f, args), .. } => return self.call(s, p, f, args, i, v),
            Head::Value(Pipe::Var(x), args) => (x, args),
            _ => return Some(self.wrong(s, i, "no function applied")),
        };
        let (f, typed) = (self.slot(s, x), typed_fn(self.def(), x));
        match v {
            None if args.is_empty() => Some(f),
            Some(v) => Some(self.called(s, p, f, typed, args, i, v)),
            None => {
                let (ps, r) = self.function(s, f, typed, args.len(), i);
                self.arguments(s, a, args, &ps, i, None);
                let left = ps.get(args.len()..).unwrap_or(&[]);
                Some(if left.is_empty() { r } else { s.types.func(left, r) })
            }
        }
    }

    /// The parameters and the result of the function `f` called with `n` arguments, as many as it
    /// has where no type is written for it.
    fn function(&mut self, s: &mut Solver, f: T, typed: bool, n: usize, i: u32) -> (Vec<T>, T) {
        match s.types.function(f) {
            Some((ps, r)) if typed => (ps.to_vec(), r),
            _ => {
                let ps: Vec<T> = (0..n).map(|_| s.types.unknown()).collect();
                let r = s.types.unknown();
                let t = s.types.func(&ps, r);
                s.equal(i, f, t);
                (ps, r)
            }
        }
    }

    fn arguments(&mut self, s: &mut Solver, a: &'a Apply, args: &'a [(Pipe, Ty)], ps: &[T], i: u32, v: Option<Before>) {
        if args.len() > ps.len() {
            self.wrong(s, i, "too many arguments");
            return;
        }
        let mut k = i + 1;
        for (n, (q, _)) in args.iter().enumerate() {
            self.place(s, q, k, v, Place { ty: ps[n], decl: None, at: Some((&a.feed, n)), body: false });
            k = self.mark(k).end;
        }
    }

    /// The step `p`, the function `f` with the arguments `args`, after `v`.
    #[allow(clippy::too_many_arguments)]
    fn called(&mut self, s: &mut Solver, p: &'a Pipe, f: T, typed: bool, args: &'a [(Pipe, Ty)], i: u32, v: Before) -> T {
        let (ps, r) = self.function(s, f, typed, args.len().max(1), i);
        let left = ps.get(args.len()..).unwrap_or(&[]);
        let (on, fills) = self.handed(s, Some(v), !left.is_empty());
        if let Pipe::Apply(a) = p {
            self.arguments(s, a, args, &ps, i, on);
        }
        match left.is_empty() {
            true => r,
            false => self.feed(s, i, v, left, false, r, fills, feed_cell(p)),
        }
    }
}
