//! What each way of writing gives, and what it asks of what it is made of.

use super::marks::sig;
use super::*;
use crate::host::builtins::BuiltinRef;
use crate::interp::eval::infix;
use crate::sema::ast::{Written, written_at};
use crate::sema::core::{Arm, Callee, Case};
use crate::types::Sig;
use crate::types::patterns::Shape;
use crate::types::sums::Form;
use crate::types::traits::DictSrc;

/// The types of a callee at one call: its parameters, the last one last, and its result.
struct Inst {
    params: Vec<T>,
    result: T,
    /// What the variables of its signature are, none for one of the group.
    vars: Vec<T>,
    /// The places of what it needs (`Judge::needs`).
    needs: Vec<DictSrc>,
    /// It gives no value.
    nothing: bool,
    of: Of,
}

/// What is called.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    /// One whose signature declares its types.
    Declared,
    /// One of the group, whose types are not declared.
    Own,
    /// A field whose type is to be told (`OpenCall`).
    Field,
}

/// What `f` is, where it is a field whose type is to be told.
pub(super) fn open_field(f: &Fun) -> Option<&crate::types::sums::OpenField> {
    match f {
        Fun::Builtin(b) => crate::types::sums::open_field(b),
        Fun::Def(_) | Fun::Open(_) => None,
    }
}

/// Whether `p`, the argument `k` of the field `f`, is read in the same way whichever type has the field: as a
/// value.
pub(super) fn reads_alike(f: &crate::types::sums::OpenField, k: usize, p: &Pipe) -> bool {
    let (functions, tuples) = f.holds(k);
    f.reads() || !functions && (!tuples || !ends_in_tuple(p))
}

/// `Judge::instance` of the field `f`, whose type is to be told.
#[cold]
fn open_instance(s: &mut Solver, f: &crate::types::sums::OpenField) -> Inst {
    let mut vars = vec![s.types.one_of(f.owners.types())];
    vars.extend(f.owners[0].fields.iter().map(|_| s.types.unknown()));
    let (of, fields) = (vars[0], &vars[1..]);
    let (params, result) = if f.reads() { (vec![of], fields[0]) } else { (fields.iter().copied().chain([of]).collect(), of) };
    Inst { params, result, vars, needs: Vec::new(), nothing: false, of: Of::Field }
}

/// What the call of a name the check chooses the function of is read as where a function is taken, as the
/// function chosen would be (`Judge::place_function`).
#[derive(Clone, Copy, PartialEq)]
enum As {
    /// The function of what it lacks, several parameters, by a `Lacks` constraint.
    Lacks,
    /// The body of a function of the value given.
    Body,
    /// A value given there.
    Value,
}

/// The types of `f` that a `Pick` chooses by, where a use of it lacks `left` parameters.
fn choice(f: &Fun, left: usize) -> crate::sema::solve::Choice {
    let s = sig(f);
    let params: Vec<Ty> = s.params.iter().chain(&s.last).map(|p| p.ty.clone()).collect();
    let plain = params.iter().map(|t| matches!(t, Ty::Var(_))).collect();
    let many = s.params.iter().position(|p| p.rep == Rep::Many);
    let wheres = match f {
        Fun::Def(c) => c.def.wheres.get(),
        _ => s.wheres.clone(),
    };
    let vars = wheres.iter().map(|(k, _)| Ty::Var(*k));
    let types = Ty::Tuple(params.into_iter().chain([s.result.clone()]).chain(vars).collect());
    let needs = wheres.iter().map(|(_, t)| t.clone()).collect();
    crate::sema::solve::Choice { types, needs, left, many, plain, nothing: s.gives_nothing() }
}

/// The type a place of a binding takes, and those of the places in it.
struct PlaceTy {
    ty: T,
    inner: Vec<PlaceTy>,
}

/// What a position of a tuple written out goes to: a variable bound before, one for what is taken
/// further, or a place.
enum Taker<'a> {
    Had(VarId),
    Inner(VarId),
    Place(&'a Slot),
}

/// Whether a type is written in the place `x`, for which `w` is.
fn typed(x: &Slot, w: Option<&Ty>) -> bool {
    deep(|| match x {
        Slot::Names(xs, w) => xs.iter().enumerate().any(|(k, x)| typed(x, written_at(w, k))),
        Slot::Carried(_, x, w) => typed(x, w.as_deref()),
        _ => w.is_some_and(|t| !t.is_hole()),
    })
}

/// Whether `b` is `==`.
fn compares(b: &BuiltinRef) -> bool {
    use crate::types::traits::{Core, core};
    b.sig.is_op() && core(Core::Eq).is_some_and(|t| *b == t.methods[0])
}

/// The function value `f` called on all its parameters, which gives `r`.
fn applied(f: Term, args: Vec<Term>, r: T) -> Term {
    Term::new(Kind::Apply(Box::new(f), args), ty(r))
}

/// `t`, of a call that gives `nothing` or a value: what it gives, run in `out` for what it does.
fn gives(t: Term, nothing: bool, out: &mut Vec<Stmt>) -> Option<Term> {
    if nothing {
        out.push(Stmt::Do(t));
        return None;
    }
    Some(t)
}

impl<'a> Judge<'a> {
    // Variables.

    pub(super) fn held(&self, n: Name) -> Option<(VarId, T)> {
        let mut at = Some(self.scope);
        while let Some(k) = at {
            if let Some(v) = self.scopes[k].vars.get(&n) {
                return Some(*v);
            }
            at = self.scopes[k].up;
        }
        None
    }

    fn held_here(&self, n: Name) -> Option<(VarId, T)> {
        self.scopes[self.scope].vars.get(&n).copied()
    }

    /// The variable `n` read, one of a type not known where nothing bound it.
    pub(super) fn var(&mut self, s: &mut Solver, n: Name) -> (VarId, T) {
        self.held(n).unwrap_or_else(|| self.bound(s, n).0)
    }

    /// The variable `n` bound here by what is read already.
    fn had(&self, n: Name) -> Option<(VarId, T)> {
        self.held_here(n).filter(|(v, _)| !self.foreseen.contains(v))
    }

    /// The variable `n` bound here, and whether it was bound before.
    fn bound(&mut self, s: &mut Solver, n: Name) -> ((VarId, T), bool) {
        match self.held_here(n) {
            Some(v) => (v, !self.foreseen.remove(&v.0)),
            None => {
                let t = s.types.unknown();
                (self.new_here(n, t), false)
            }
        }
    }

    fn new_here(&mut self, n: Name, t: T) -> (VarId, T) {
        let v = (self.variable(self.body, n, t), t);
        self.scopes[self.scope].vars.insert(n, v);
        v
    }

    /// `f` where the variables bound are those of a function value that copies the others.
    pub(super) fn inside<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let up = self.scope;
        self.scopes.push(Scope { up: Some(up), ..Scope::default() });
        self.scope = self.scopes.len() - 1;
        let r = f(self);
        self.scope = up;
        r
    }

    pub(super) fn def(&self) -> Option<&'a DefCheck<'a>> {
        self.own.get(self.body).map(|o| o.def)
    }

    /// Binds here the variable `n`, for which the type `ty` is written.
    fn bound_as(&mut self, s: &mut Solver, n: Name, ty: T, i: u32) -> VarId {
        match self.held_here(n) {
            Some((v, had)) => {
                s.equal(self.after(i), ty, had);
                self.foreseen.remove(&v);
                v
            }
            None => self.new_here(n, ty).0,
        }
    }

    /// The value of type `t` bound to the variable `n`, for which no type is written; the `put` by
    /// which it goes there and the type it has there, where it was bound before.
    fn first(&mut self, s: &mut Solver, n: Name, t: T, i: u32) -> (VarId, Option<(Id, T)>) {
        self.values.push((i, t));
        match self.bound(s, n) {
            ((v, had), true) => (v, Some((s.put(self.after(i), t, had), had))),
            ((v, had), false) => {
                s.equal(self.after(i), t, had);
                (v, None)
            }
        }
    }

    pub(super) fn slot(&mut self, s: &mut Solver, x: &'a Slot) -> Term {
        let (v, t) = match x {
            Slot::Global(k) => {
                let t = match crate::interp::vars::type_of(*k) {
                    Some(t) => read_ty(s, &t),
                    None => s.types.unknown(),
                };
                return Term::new(Kind::Global(*k), ty(t));
            }
            Slot::Local(n, Holds::Fn(t, _)) => match self.held(*n) {
                Some(v) => v,
                None => {
                    let t = read_ty(s, t);
                    self.new_here(*n, t)
                }
            },
            Slot::Local(n, _) | Slot::Param(_, n, _) => self.var(s, *n),
            Slot::Blank | Slot::Names(..) | Slot::Carried(..) => return Term::new(Kind::Global(0), ty(s.types.unknown())),
        };
        read(v, t)
    }

    /// The variable `x` alone, the node at `i`, read as a value.
    pub(super) fn alone_read(&mut self, s: &mut Solver, x: &'a Slot, i: u32) -> Term {
        let t = self.slot(s, x).from(i);
        if written_for(self.def(), x) == Some(None) {
            self.alone_values.push(type_of(&t));
        }
        t
    }

    // Steps.

    /// What `p` gives where a value is taken, the one before it where it gives none.
    pub(super) fn value(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>) -> Term {
        if let Pipe::Var(x, _) = p
            && !(v.is_some() && typed_fn(self.def(), x))
        {
            return self.alone_read(s, x, i);
        }
        let mut out = Vec::new();
        let t = match (self.step(s, p, i, v, &mut out), v) {
            (Some(t), _) if s.types.function(type_of(&t)).is_some_and(|(_, r)| matches!(s.types.head(r), Some(Con::Nothing))) => self.wrong(s, i, Wrong::NoResult),
            (Some(t), _) => t,
            (None, Some(v)) if !matches!(p, Pipe::App(..) | Pipe::Apply(..)) => read(v.var, v.ty),
            (None, _) => self.wrong(s, i, Wrong::Nothing),
        };
        close(out, Some(t))
    }

    /// `value`, where `p` is the body of a function for `body`: a call without a result passes the value
    /// before it on.
    pub(super) fn value_at(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, body: bool) -> Term {
        match v {
            Some(v) if body && !self.mark(i).gives => {
                let mut out = Vec::new();
                self.step(s, p, i, Some(v), &mut out);
                close(out, Some(read(v.var, v.ty)))
            }
            v => self.value(s, p, i, v),
        }
    }

    /// Runs the steps `ps` but the last, the first of them the node at `i`: the value before that one and
    /// its number.
    pub(super) fn steps(&mut self, s: &mut Solver, ps: &'a [Pipe], mut i: u32, mut v: Option<Before>, out: &mut Vec<Stmt>) -> (Option<Before>, u32) {
        for (n, p) in ps[..ps.len() - 1].iter().enumerate() {
            let next = self.mark(i).end;
            if let Some(t) = self.step(s, p, i, v, out) {
                let (x, t) = self.hold(t, out);
                v = Before::of(x, t);
                // A variable whose value the next step drops is not read, as it may not be bound yet.
                if matches!(out.last(), Some(Stmt::Let(_, Term { kind: Kind::Var(_), .. })))
                    && !matches!(&ps[n + 1], Pipe::Var(_, _))
                    && self.mark(next).gives
                    && !self.mark(next).reads.any()
                {
                    out.pop();
                }
            }
            i = next;
        }
        (v, i)
    }

    /// The value the step `p` gives after `v`, none where it gives none; `out` takes what runs before.
    pub(super) fn step(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) -> Option<Term> {
        deep(|| self.step_in(s, p, i, v, out))
    }

    fn step_in(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) -> Option<Term> {
        match p {
            Pipe::Seq(ps) => {
                let last = ps.last()?;
                let mut inner = Vec::new();
                let (now, k) = self.steps(s, ps, i + 1, v, &mut inner);
                let t = self.step(s, last, k, now, &mut inner).or_else(|| now.filter(|n| v.is_none_or(|v| v.var != n.var)).map(|n| read(n.var, n.ty)));
                let nothing = t.is_none();
                gives(scope(close(inner, t)), nothing, out)
            }
            Pipe::Lit(l) => Some(Term::new(Kind::Lit(Box::new(l.clone())), ty(read_ty(s, l.ty()))).from(i)),
            Pipe::Name(_) => None,
            Pipe::Var(x, _) => {
                let typed = typed_fn(self.def(), x);
                match v {
                    Some(v) if typed || !v.at_call && written_for(self.def(), x) == Some(None) => {
                        self.called.push((i, v.at_call));
                        let f = self.slot(s, x).from(i);
                        Some(self.called(s, p, f, typed, None, i, v, out))
                    }
                    _ => Some(self.alone_read(s, x, i)),
                }
            }
            Pipe::Tuple(.., Some(_)) => unreachable!("fields are written only where a tag takes them"),
            Pipe::Tuple(ps, ..) => {
                let mut k = i + 1;
                let mut ts = Vec::with_capacity(ps.len());
                for q in ps.iter() {
                    // A function's name is that function there.
                    ts.push(match q {
                        Pipe::Var(x, _) => self.slot(s, x).from(k),
                        _ => self.value(s, q, k, v),
                    });
                    k = self.mark(k).end;
                }
                let t = s.types.tuple(&ts.iter().map(type_of).collect::<Vec<_>>());
                Some(Term::new(Kind::Tuple(ts), ty(t)).from(i))
            }
            Pipe::Bracket(ps, cell, b) => Some(self.bracket(s, ps, cell, b, i, v)),
            Pipe::App(f, args) => self.call(s, p, f, args, i, v, out),
            Pipe::Apply(x, args) => self.apply(s, p, x, args, i, v, out),
            Pipe::Bind(x, q, cell, w) => {
                self.bind(s, x, q, cell, w.as_deref(), i, v, out);
                None
            }
            Pipe::Unpack(xs, q, w) => {
                self.unpack(s, xs, q, w, i, v, out);
                None
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn bind(&mut self, s: &mut Solver, x: &'a Slot, q: &'a Pipe, cell: &'a Cell, w: Option<&'a Ty>, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) {
        self.binds += 1;
        let w = w.filter(|w| !w.is_hole());
        let place = |ty: T| Place { at: Some((cell, usize::MAX)), scope: true, ..Place::of(ty) };
        match x {
            Slot::Global(k) => {
                let t = match crate::interp::vars::type_of(*k).as_ref().or(w) {
                    Some(t) => {
                        let want = read_ty(s, t);
                        self.place(s, q, i + 1, v, place(want))
                    }
                    None => scope(self.value(s, q, i + 1, v)),
                };
                out.push(Stmt::Global(*k, t));
            }
            Slot::Local(n, Holds::Fn(t, _)) => {
                let ty = read_ty(s, t);
                let t = match (crate::sema::ast::is_given(q), v) {
                    (true, Some(v)) => {
                        s.equal(at(i), v.ty, ty);
                        read(v.var, v.ty)
                    }
                    _ => scope(self.place(s, q, i + 1, None, Place { scope: false, ..place(ty) })),
                };
                let v = self.bound_as(s, *n, ty, i);
                self.functions.entry((self.body, v)).or_default().push(cell);
                out.push(Stmt::Let(v, t));
            }
            Slot::Local(n, _) => {
                let (x, t) = match w {
                    Some(w) => {
                        let ty = read_ty(s, w);
                        let t = self.place(s, q, i + 1, v, place(ty));
                        (self.bound_as(s, *n, ty, i), t)
                    }
                    None => match self.had(*n).filter(|_| ends_written(q)) {
                        Some((x, had)) => (x, self.place(s, q, i + 1, v, place(had))),
                        None => {
                            let t = scope(self.value(s, q, i + 1, v));
                            match self.first(s, *n, type_of(&t), i) {
                                (x, Some((id, had))) => (x, self.gone(id, t, place(had), q, i + 1)),
                                (x, None) => (x, t),
                            }
                        }
                    },
                };
                out.push(Stmt::Let(x, t));
            }
            Slot::Names(..) | Slot::Carried(..) => {
                let p = self.place_ty(s, x, None, None, i);
                let t = scope(self.value(s, q, i + 1, v));
                s.equal(self.after(i), type_of(&t), p.ty);
                let mut after = Vec::new();
                let y = self.take_place(s, x, None, p, (q, i + 1), i, &mut after);
                out.push(Stmt::Let(y, t));
                out.append(&mut after);
            }
            _ => _ = self.wrong(s, i, Wrong::Never("a parameter assigned")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn unpack(&mut self, s: &mut Solver, xs: &'a [Slot], q: &'a Pipe, w: &'a Written, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) {
        self.binds += 1;
        let typed = xs.iter().enumerate().any(|(k, x)| typed(x, written_at(w, k)));
        let had = |x: &Slot| x.any(&mut |n| self.had(n).is_some());
        if let Pipe::Tuple(ps, at, _) = q
            && !typed
            && ps.len() == xs.len()
            && xs.iter().any(had)
        {
            let mut after = Vec::new();
            let (vars, t) = self.unpack_tuple(s, xs, ps, at, i + 1, v, &mut after);
            out.push(Stmt::Unpack(vars, scope(t)));
            out.append(&mut after);
            return;
        }
        let parts: Vec<PlaceTy> = xs.iter().enumerate().map(|(k, x)| self.place_ty(s, x, written_at(w, k), None, i)).collect();
        let want = s.types.tuple(&parts.iter().map(|p| p.ty).collect::<Vec<_>>());
        let whole = match typed && ends_in_tuple(q) {
            true => self.place(s, q, i + 1, v, Place { scope: true, ..Place::of(want) }),
            false => {
                let t = scope(self.value(s, q, i + 1, v));
                s.equal(self.after(i), type_of(&t), want);
                t
            }
        };
        self.take_apart(s, xs, w, parts, whole, (q, i + 1), i, out);
    }

    /// The type of the place `x`, for which `w` is written, and of those in it; `has`, what its value is of.
    fn place_ty(&mut self, s: &mut Solver, x: &'a Slot, w: Option<&'a Ty>, has: Option<T>, i: u32) -> PlaceTy {
        deep(|| {
            let (ty, inner) = match x {
                Slot::Names(xs, w) => {
                    let inner: Vec<PlaceTy> = xs.iter().enumerate().map(|(k, x)| self.place_ty(s, x, written_at(w, k), None, i)).collect();
                    (s.types.tuple(&inner.iter().map(|p| p.ty).collect::<Vec<_>>()), inner)
                }
                Slot::Carried(b, x, w) => {
                    let vars: Vec<T> = (0..b.sig.vars()).map(|_| s.types.unknown()).collect();
                    let mut of = |t: &Ty| s.types.of(t, &mut |_, k| vars[k as usize]);
                    let (whole, carried) = (of(&b.sig.result), of(&b.sig.last.as_ref().expect("what the tag carries").ty));
                    (whole, vec![self.place_ty(s, x, w.as_deref(), Some(carried), i)])
                }
                _ => match (w.filter(|_| typed(x, w)), has) {
                    (Some(w), _) => (read_ty(s, w), Vec::new()),
                    (None, Some(t)) => return PlaceTy { ty: t, inner: Vec::new() },
                    (None, None) => (s.types.unknown(), Vec::new()),
                },
            };
            if let Some(has) = has {
                s.equal(self.after(i), has, ty);
            }
            PlaceTy { ty, inner }
        })
    }

    /// Binds the places `xs` to the positions of the tuple `t`.
    #[allow(clippy::too_many_arguments)]
    fn take_apart(&mut self, s: &mut Solver, xs: &'a [Slot], w: &'a Written, parts: Vec<PlaceTy>, t: Term, q: (&'a Pipe, u32), i: u32, out: &mut Vec<Stmt>) {
        // What takes the places further follows the `Unpack`, written into `out` at once: nested deep,
        // statements moved from level to level would be moved once for each level.
        let at = out.len();
        out.push(Stmt::Unpack(Vec::new(), t));
        let mut vars = Vec::with_capacity(xs.len());
        for (k, (x, p)) in xs.iter().zip(parts).enumerate() {
            vars.push(match x {
                Slot::Blank => None,
                x => Some(self.take_place(s, x, written_at(w, k), p, q, i, out)),
            });
        }
        if let Stmt::Unpack(all, _) = &mut out[at] {
            *all = vars;
        }
    }

    /// The variable the value of the place `x`, a part of what the node `q` gives, is bound to before `after`
    /// takes it further.
    #[allow(clippy::too_many_arguments)]
    fn take_place(&mut self, s: &mut Solver, x: &'a Slot, w: Option<&'a Ty>, p: PlaceTy, q: (&'a Pipe, u32), i: u32, after: &mut Vec<Stmt>) -> VarId {
        let PlaceTy { ty: t, mut inner } = p;
        match x {
            Slot::Names(xs, w) => {
                let y = self.made(self.body, t);
                deep(|| self.take_apart(s, xs, w, inner, read(y, t), q, i, after));
                y
            }
            Slot::Carried(b, x, w) => {
                let y = self.made(self.body, t);
                let c = inner.pop().expect("what the tag carries");
                let (z, v) = (c.ty, self.made(self.body, c.ty));
                let arm = Arm { shape: Shape::Tag(b.name, Arc::new(Shape::Name)), bind: Some(v), body: read(v, z) };
                let at = after.len();
                after.push(Stmt::Let(v, Term::new(Kind::Case(Box::new(Case { of: read(y, t), arms: vec![arm], known: true })), ty(z))));
                let x = deep(|| self.take_place(s, x, w.as_deref(), c, q, i, after));
                if let Stmt::Let(bound, _) = &mut after[at] {
                    *bound = x;
                }
                y
            }
            Slot::Local(n, _) if typed(x, w) => self.bound_as(s, *n, t, i),
            Slot::Local(n, _) => match self.first(s, *n, t, i) {
                (x, None) => x,
                (x, Some((id, had))) => {
                    let y = self.made(self.body, t);
                    after.push(Stmt::Let(x, self.gone(id, read(y, t), Place::of(had), q.0, q.1)));
                    y
                }
            },
            Slot::Blank | Slot::Global(_) | Slot::Param(..) => unreachable!("a place that binds a local variable"),
        }
    }

    /// The variables of the places `xs` and the tuple written out as `ps`, the node `i`, that they take, some
    /// of them bound before: a position goes to such a one as to any place.
    #[allow(clippy::too_many_arguments)]
    fn unpack_tuple(&mut self, s: &mut Solver, xs: &'a [Slot], ps: &'a [Pipe], at: &'a Cell, i: u32, v: Option<Before>, after: &mut Vec<Stmt>) -> (Vec<Option<VarId>>, Term) {
        let (mut k, mut ts) = (i + 1, Vec::with_capacity(ps.len()));
        let mut vars = Vec::with_capacity(ps.len());
        for (n, (x, p)) in xs.iter().zip(ps).enumerate() {
            let had = if let Slot::Local(x, _) = x { self.had(*x) } else { None };
            let (var, t) = match (x, had, p) {
                (Slot::Names(xs, _), _, Pipe::Tuple(ps, at, _)) if xs.len() == ps.len() => {
                    let first = after.len();
                    after.push(Stmt::Do(Term::new(Kind::Global(0), Ty::Nothing)));
                    let (vars, t) = deep(|| self.unpack_tuple(s, xs, ps, at, k, v, after));
                    let y = self.made(self.body, type_of(&t));
                    after[first] = Stmt::Unpack(vars, read(y, type_of(&t)));
                    (Taker::Inner(y), t)
                }
                (_, Some((x, had)), _) => (Taker::Had(x), self.place(s, p, k, v, Place { at: Some((at, n)), ..Place::of(had) })),
                (_, None, Pipe::Var(y, _)) => (Taker::Place(x), self.slot(s, y).from(k)),
                _ => (Taker::Place(x), self.value(s, p, k, v)),
            };
            vars.push((var, type_of(&t), p, k));
            ts.push(t);
            k = self.mark(k).end;
        }
        let vars = vars.into_iter().map(|(var, t, p, k)| match var {
            Taker::Inner(y) => Some(y),
            Taker::Had(x) => {
                self.values.push((k, t));
                Some(x)
            }
            Taker::Place(Slot::Blank) => None,
            Taker::Place(Slot::Local(x, _)) => Some(self.first(s, *x, t, k).0),
            Taker::Place(x) => {
                let p1 = self.place_ty(s, x, None, None, k);
                s.equal(self.after(k), t, p1.ty);
                Some(self.take_place(s, x, None, p1, (p, k), k, after))
            }
        });
        let vars = vars.collect();
        let t = s.types.tuple(&ts.iter().map(type_of).collect::<Vec<_>>());
        (vars, Term::new(Kind::Tuple(ts), ty(t)).from(i))
    }

    // Calls.

    /// The call of the field that `id` asked the type of, now known: as if that was written.
    #[cold]
    pub(super) fn read_field(&mut self, s: &mut Solver, id: Id) {
        let Some(OpenCall { f, i, cell, mut vars, body, gives, filled }) = self.fields.remove(&id) else { return };
        self.field_waited |= s.was_stuck(id);
        let Some((args, open)) = filled else { return };
        self.body = body;
        let (of, given) = (vars[0], vars.split_off(1));
        let Some(Con::Sum(sum) | Con::Rec(sum)) = s.types.head(of) else { return };
        let (to, owner) = f.of(sum.def);
        self.fields_found.push((cell, sum.def));
        for (t, declared) in args.iter().zip(&owner.fields).filter(|_| !f.reads()) {
            let Kind::Later(k) = t.kind else { continue };
            self.declared.insert(k, declared);
            if let (Open::Goes(g), Ty::Var(_)) = (&self.open[k as usize], declared) {
                s.as_it_is(g.id);
            }
        }
        let vars = s.types.parts(of).to_vec();
        let mut inst = Inst { params: given.into_iter().chain([of]).collect(), result: gives, vars, needs: Vec::new(), nothing: false, of: Of::Declared };
        let t = self.filled(i, &to, &mut inst, args, None);
        self.open[open as usize] = Open::Is(t);
    }

    fn instance(&mut self, s: &mut Solver, f: &'a Fun, args: &'a Args) -> Inst {
        let at = self.needs.len() as u32;
        let cell = Some(&args.cell);
        if let Some(k) = self.own.at(f) {
            self.need(cell, args.at.get(), Need::Own(k));
            let o = &self.own[k];
            return Inst { params: o.params.iter().copied().chain(o.last).collect(), result: o.result, vars: Vec::new(), needs: vec![DictSrc::Slot(at)], nothing: !o.gives, of: Of::Own };
        }
        if let Some(o) = open_field(f) {
            return open_instance(s, o);
        }
        let sig: &'a Sig = sig(f);
        let vars: Vec<T> = (0..sig.vars()).map(|_| s.types.unknown()).collect();
        let mut of = |t: &Ty| s.types.of(t, &mut |_, k| vars[k as usize]);
        let params = sig.params.iter().chain(&sig.last).map(|p| of(&p.ty)).collect();
        let result = of(&sig.result);
        match f {
            Fun::Def(_) if vars.is_empty() => {}
            Fun::Def(c) => {
                c.def.wheres.needs().into_iter().for_each(|k| s.has_trait(vars[k as usize]));
                self.need(cell, args.at.get(), Need::Def(c, vars.clone()));
            }
            Fun::Builtin(b) if compares(b) => {
                s.has_trait(vars[0]);
                self.need(cell, args.at.get(), Need::Compare(vars[0], Full::new(b.module, b.name)));
            }
            Fun::Builtin(b) => {
                for (k, t) in b.sig.wheres.iter().filter(|(k, _)| Some(*k) != b.sig.each()) {
                    s.has_trait(vars[*k as usize]);
                    self.need(cell, args.at.get(), Need::Trait(t.clone(), vars[*k as usize], Full::new(b.module, b.name)));
                }
            }
            Fun::Open(_) => unreachable!("a name chosen"),
        }
        let needs = (at..self.needs.len() as u32).map(DictSrc::Slot).collect();
        Inst { params, result, vars, needs, nothing: sig.gives_nothing(), of: Of::Declared }
    }

    /// `place` of `p`, the argument `n` of the field `f`, whose type is to be told.
    #[cold]
    #[allow(clippy::too_many_arguments)]
    fn open_place(&mut self, s: &mut Solver, f: &Fun, n: usize, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>) -> Term {
        if !reads_alike(open_field(f).expect("a field"), n, p) {
            return self.place(s, p, i, v, to);
        }
        deep(|| {
            let t = self.value_at(s, p, i, v, false);
            self.goes(s, i, t, to, false, p)
        })
    }

    /// Asks for the type of the field `f`, the node at `i`, whose arguments `args` are read.
    #[cold]
    fn ask_field(&mut self, s: &mut Solver, f: &'a Fun, args: &'a Args, i: u32, inst: &mut Inst) {
        let f = open_field(f).expect("a field");
        let id = s.field(self.after(i), inst.vars[0], &f.owners, &inst.vars[1..]);
        self.fields.insert(id, OpenCall { f, i, cell: &args.cell, vars: std::mem::take(&mut inst.vars), body: self.body, gives: inst.result, filled: None });
        self.unfilled.push(id);
    }

    /// `filled`, of a field whose type is to be told.
    #[cold]
    fn open_filled(&mut self, args: Vec<Term>, gives: T) -> Term {
        let t = self.later(Open::Is(Term::new(Kind::Global(0), Ty::Nothing)), gives);
        let id = self.unfilled.pop().expect("a field asked for");
        self.fields.get_mut(&id).expect("a field asked for").filled = Some((args, self.open.len() as u32 - 1));
        t
    }

    /// The call of `f`, the node at `i`, with every argument.
    fn filled(&mut self, i: u32, f: &Fun, inst: &mut Inst, args: Vec<Term>, arms: Option<Vec<Arm>>) -> Term {
        if inst.of == Of::Field {
            return self.open_filled(args, inst.result);
        }
        let mut types: Vec<Ty> = inst.vars.iter().map(|t| ty(*t)).collect();
        let callee = match f {
            Fun::Builtin(b) => {
                if let Some(k) = b.sig.each() {
                    types[k as usize] = Ty::Nothing;
                }
                Callee::Builtin(b.clone())
            }
            Fun::Def(c) => Callee::Def(c.def.clone()),
            Fun::Open(_) => unreachable!("a name chosen"),
        };
        let gives = if inst.nothing { Ty::Nothing } else { ty(inst.result) };
        let needs = std::mem::take(&mut inst.needs);
        let needs = if needs.is_empty() { Arc::default() } else { needs.into() };
        write::called(callee, types, needs, args, arms, gives, i)
    }

    /// The function value of the call of `f`, the node at `i`, its last `left` parameters those of the function.
    #[allow(clippy::too_many_arguments)]
    fn function_of(&mut self, s: &mut Solver, i: u32, f: &Fun, mut inst: Inst, mut args: Vec<Term>, arms: Option<Vec<Arm>>, left: usize) -> Term {
        let sig = sig(f);
        let n = inst.params.len() - left;
        let mut names = sig.params.iter().chain(&sig.last).skip(n).map(|p| Name::from(p.name));
        let mut params = Vec::with_capacity(left);
        for t in &inst.params[n..] {
            let v = self.variable(self.body, names.next().unwrap_or_else(|| crate::sym::Sym::EMPTY.into()), *t);
            params.push(v);
            args.push(read(v, *t));
        }
        let t = self.filled(i, f, &mut inst, args, arms);
        let body = if inst.nothing { close(vec![Stmt::Do(t)], None) } else { t };
        let of = s.types.func(&inst.params[n..], inst.result);
        function(Kept::Copies, params, body, ty(of)).from(i)
    }

    /// The call `p` of `f` with the arguments `args`. One written with an operator is one function of
    /// the value before, however many calls in it read that.
    #[allow(clippy::too_many_arguments)]
    fn call(&mut self, s: &mut Solver, p: &'a Pipe, f: &'a Fun, args: &'a Args, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) -> Option<Term> {
        let operator = match f {
            Fun::Builtin(b) => b.sig.is_op(),
            Fun::Def(c) => infix(&c.def),
            Fun::Open(o) => return self.open_call(s, p, o, args, i, v, out),
        };
        let Some(v) = v.filter(|v| operator && v.expr.is_none()) else { return self.call_on(s, p, f, args, i, v, out) };
        let fills = s.types.unknown();
        let x = self.made(self.body, fills);
        self.exprs.push(Vec::new());
        self.expr_from.push(v.ty);
        let expr = Some(self.exprs.len() - 1);
        let mut inner = Vec::new();
        let t = self.call_on(s, p, f, args, i, Some(Before { ty: fills, var: x, expr, at_call: v.at_call }), &mut inner);
        let all = self.exprs.pop().expect("an expression");
        self.expr_from.pop();
        if all.is_empty() {
            s.equal(at(i), fills, v.ty);
            self.codes[self.body].vars[x as usize].same = v.var;
            out.append(&mut inner);
            return t;
        }
        let t = t?;
        let to = s.types.unknown();
        let readers: Vec<Reader> = all.iter().map(|r| r.reader).collect();
        let id = s.join(at(i), v.ty, &readers, type_of(&t), fills, to);
        for (k, r) in all.iter().enumerate() {
            if let Open::Fed { join, reader, .. } = &mut self.open[r.open as usize] {
                (*join, *reader) = (id, k);
            }
        }
        self.made.push((&args.cell, all.into_iter().map(|r| r.cell).collect()));
        let step = function(Kept::Shares, vec![x], close(inner, Some(t)), ty(fills));
        Some(self.later(Open::Join { id, of: v.var, step }, to))
    }

    #[allow(clippy::too_many_arguments)]
    fn call_on(&mut self, s: &mut Solver, p: &'a Pipe, f: &'a Fun, args: &'a Args, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) -> Option<Term> {
        let sig: &'a Sig = sig(f);
        let mut inst = self.instance(s, f, args);
        let n = args.len();
        let left = if inst.of == Of::Own { inst.params.len().saturating_sub(n) } else { lacks(sig, n) };
        let each = sig.each().is_some();
        let on = self.handed(s, v, left > 0 && !inst.nothing);
        let binds = self.binds;
        let (mut all, arms) = self.call_args(s, f, args, i, &mut inst, on);
        let binds = self.binds != binds;
        let nothing = inst.nothing;
        if left == 0 {
            return gives(self.filled(i, f, &mut inst, all, arms), nothing, out);
        }
        let first = inst.params.len() - left;
        let Some(v) = v else {
            if let Some(n) = self.macro_alone(p) {
                return Some(self.wrong(s, i, Wrong::Macro(n, None)));
            }
            if let Fun::Builtin(b) = f
                && each
            {
                self.each(s, b, args, inst.params[first], &mut inst.needs);
            }
            let t = self.function_of(s, i, f, inst, all, arms, left);
            if let (true, Kind::Fn(f)) = (binds, &t.kind) {
                self.apart.insert((self.body, f.params[0]));
            }
            return Some(t);
        };
        let decl = sig.last.as_ref().or(sig.params.last()).map(|p| &p.ty).filter(|_| left == 1 && inst.of == Of::Declared);
        if nothing {
            match f {
                Fun::Builtin(b) if each => {
                    self.each(s, b, args, v.ty, &mut inst.needs);
                    all.push(read(v.var, v.ty));
                }
                _ => match self.take_as_written(s, i, v, &inst.params[first..], decl, out) {
                    Ok(ts) => all.extend(ts),
                    Err(t) => return Some(t),
                },
            }
            return gives(self.filled(i, f, &mut inst, all, arms), true, out);
        }
        let result = inst.result;
        let params = std::mem::take(&mut inst.params);
        Some(self.feed(s, i, v, &params[first..], matches!(decl, Some(Ty::Var(_))), result, on, feed_cell(p), out, all, |j, all| j.filled(i, f, &mut inst, all, arms)))
    }

    /// The arguments written of a call of `f` after the value `on`, and the branches of a `case`.
    fn call_args(&mut self, s: &mut Solver, f: &'a Fun, args: &'a Args, i: u32, inst: &mut Inst, on: Option<Before>) -> (Vec<Term>, Option<Vec<Arm>>) {
        let sig: &'a Sig = sig(f);
        let each = sig.each().map(|_| sig.params.len() - 1);
        let (cases, changes) = (marks::cases(f), marks::changes(f).is_some());
        let branches = cases.map_or(0, |c| c.branches.len());
        let mut arms = cases.map(|_| Vec::with_capacity(branches));
        let operands = matches!(f, Fun::Def(c) if infix(&c.def));
        let many = inst.of != Of::Own && sig.params.last().is_some_and(|p| p.rep == Rep::Many);
        // The place of a parameter that holds a function as a value, not one of the run of the call.
        let kept = match f {
            Fun::Builtin(b) => b.last_at(args).or(b.last_fn(args)),
            Fun::Def(c) => match self.own.at(f) {
                Some(k) => Some(self.own[k].params.len()),
                None => Some(c.def.params.len()),
            },
            Fun::Open(_) => unreachable!("a name chosen"),
        };
        let mut ts = Vec::with_capacity(inst.params.len());
        let mut k = i + 1;
        for (n, a) in args.iter().enumerate() {
            match f {
                Fun::Builtin(b) if each.is_some_and(|e| n >= e) => {
                    let t = self.value(s, a, k, on);
                    self.each(s, b, args, type_of(&t), &mut inst.needs);
                    ts.push(t);
                }
                Fun::Builtin(b) if n < branches => {
                    let arm = self.branch(s, b, a, k, inst, n);
                    arms.as_mut().expect("the branches of a case").push(arm);
                }
                _ => {
                    let param = sig.param(n).filter(|_| inst.of == Of::Declared);
                    let ty = inst.params[if many { n.min(sig.params.len() - 1) } else { n }];
                    let holds = if kept == Some(n) || changes { Kept::Copies } else { Kept::Shares };
                    let place = Place { ty, decl: param.map(|p| &p.ty), at: Some((&args.cell, n)), body: false, scope: false, holds, tail: param.is_some_and(|p| p.tail) };
                    ts.push(if operands && one_param(&s.types, ty).is_some() {
                        self.operand(s, a, k, on, place, true)
                    } else {
                        if operands || matches!(f, Fun::Builtin(b) if b.sig.is_op()) {
                            self.values.push((k, ty));
                        }
                        match inst.of {
                            Of::Field => self.open_place(s, f, n, a, k, on, place),
                            _ => self.place(s, a, k, on, place),
                        }
                    });
                }
            }
            k = self.mark(k).end;
        }
        if inst.of == Of::Field {
            self.ask_field(s, f, args, i, inst);
        }
        (ts, arms)
    }

    /// The call `p` of the name `o`, one of several functions that the types choose among
    /// (`docs/evaluation.md` section 3.7): its arguments are read once, each where every one of them takes a
    /// value as a value, else as the place it goes to tells once it is known; its term is made once one is
    /// chosen (`read_pick`).
    #[cold]
    #[allow(clippy::too_many_arguments)]
    fn open_call(&mut self, s: &mut Solver, p: &'a Pipe, o: &'a crate::sema::ast::OpenName, args: &'a Args, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) -> Option<Term> {
        let n = args.len();
        let left: Vec<usize> = o.all.iter().map(|f| lacks(sig(f), n)).collect();
        let reads = left.iter().any(|l| *l > 0);
        let nothing = sig(o.callee()).gives_nothing();
        let on = if reads && !nothing { self.handed(s, v, true) } else { v };
        let binds = self.binds;
        let (mut terms, mut places, mut types, mut alike) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        let mut k = i + 1;
        for (m, a) in args.iter().enumerate() {
            let to = s.types.unknown();
            let place = Place { at: Some((&args.cell, m)), ..Place::of(to) };
            let mark = self.mark(k);
            // As `place_open` reads it: what reads no value gives one, a function taken or not.
            let given = !mark.reads.any() && mark.gives && !super::ends_written(a) && !matches!(a, Pipe::App(_, xs) | Pipe::Apply(_, xs) if xs.is_empty());
            terms.push(match marks::values_at(o, m) {
                true => {
                    let t = self.value_at(s, a, k, on, false);
                    types.push(Some(type_of(&t)));
                    alike.push(None);
                    self.goes(s, k, t, place, false, a)
                }
                false if given => {
                    let t = match a {
                        Pipe::Var(x, _) => self.alone_read(s, x, k),
                        _ => self.value_at(s, a, k, on, false),
                    };
                    types.push(None);
                    alike.push(Some(type_of(&t)));
                    self.goes(s, k, t, place, self.alone(a), a)
                }
                false => {
                    types.push(None);
                    alike.push(None);
                    self.place(s, a, k, on, place)
                }
            });
            places.push(to);
            k = self.mark(k).end;
        }
        let binds = self.binds != binds;
        let used = s.types.unknown();
        let mut told = places.clone();
        told.extend(on.filter(|on| v.is_some_and(|v| v.var != on.var)).map(|on| on.ty));
        let fed = match v.and_then(|v| v.expr.filter(|e| reads && !nothing && *e < self.exprs.len()).map(|e| (v, e))) {
            Some((v, e)) => {
                let takes = s.types.unknown();
                let y = self.later(Open::Fed { join: Id(0), reader: 0, of: v.var, have: v.ty, takes }, takes);
                let open = self.open.len() as u32 - 1;
                self.exprs[e].push(Read { reader: Reader { takes, equal: false }, cell: feed_cell(p), open });
                told.push(takes);
                Some((y, takes, self.expr_from[e]))
            }
            None => None,
        };
        let all = o.all.iter().zip(&left).map(|(f, l)| choice(f, *l)).collect();
        let before = fed.as_ref().map(|(.., from)| *from).or(v.map(|v| v.ty));
        let fed = fed.map(|(y, takes, _)| (y, takes));
        let function = self.function_at.take_if(|(j, _)| *j == i).map(|(_, f)| f);
        let curried = function.filter(|_| !self.mark(i).inner.any()).map(|f| f.to.ty);
        let id = s.pick(self.after(i), all, types, alike, before, used, told, curried);
        let t = self.later(Open::Is(Term::new(Kind::Global(0), Ty::Nothing)), used);
        let open = self.open.len() as u32 - 1;
        self.picks.insert(id, OpenPick { o, p, args, i, v, on, terms, places, fed, used, body: self.body, scope: self.scope, open, binds, function });
        gives(t, nothing, out)
    }

    /// The call of the name that `id` asked which function it is, now chosen: as if that was written.
    #[cold]
    pub(super) fn read_pick(&mut self, s: &mut Solver, id: Id) {
        let Some(OpenPick { o, p, args, i, v, on, terms, places, fed, used, body, scope, open, binds, function }) = self.picks.remove(&id) else { return };
        let crate::sema::solve::Outcome::Picked(k) = *s.outcome(id) else { return };
        (self.body, self.scope) = (body, scope);
        o.choose(k);
        self.picked.push(i);
        let f: &'a Fun = &o.all[k];
        let sig: &'a Sig = sig(f);
        let mut inst = self.instance(s, f, args);
        let (n, at) = (args.len(), self.after(i));
        let left = lacks(sig, n);
        let many = sig.params.last().is_some_and(|q| q.rep == Rep::Many);
        let each = sig.each().map(|_| sig.params.len() - 1);
        for (m, (t, to)) in terms.iter().zip(&places).enumerate() {
            if let (Fun::Builtin(b), Some(e)) = (f, each)
                && m >= e
            {
                self.each(s, b, args, *to, &mut inst.needs);
                continue;
            }
            let declared = &sig.param(m).expect("a parameter for each argument").ty;
            s.equal(at, *to, inst.params[if many { m.min(sig.params.len() - 1) } else { m }]);
            if let Kind::Later(j) = t.kind {
                self.declared.insert(j, declared);
                if let (Open::Goes(g), Ty::Var(_)) = (&self.open[j as usize], declared) {
                    s.as_it_is(g.id);
                }
            }
        }
        let reading = function.map(|_| {
            let m = Marks::picked(self, s, i, p);
            match (self.several(f, n) && !m.inner.any(), m.reads.any() || !m.gives) {
                (true, _) => As::Lacks,
                (false, true) => As::Body,
                (false, false) => As::Value,
            }
        });
        if reading == Some(As::Lacks)
            && let (Some(v), Some(on)) = (v, on.filter(|on| v.is_some_and(|v| v.var != on.var)))
        {
            s.equal(at, on.ty, v.ty);
            self.codes[self.body].vars[on.var as usize].same = v.var;
        }
        let mut out = Vec::new();
        let mut all = terms;
        let first = inst.params.len() - left;
        let t = match (left, v.filter(|_| reading != Some(As::Lacks)), fed) {
            (0, v, fed) => {
                if let (Some(v), Some(on)) = (v, on.filter(|on| v.is_some_and(|v| v.var != on.var))) {
                    s.equal(at, on.ty, v.ty);
                    self.codes[self.body].vars[on.var as usize].same = v.var;
                }
                if let Some((y, _)) = fed {
                    self.withdraw(s, y);
                }
                let nothing = inst.nothing;
                gives(self.filled(i, f, &mut inst, all, None), nothing, &mut out)
            }
            (_, Some(_), Some((y, takes))) => {
                let lacking = inst.params[first..].to_vec();
                let whole = match &lacking[..] {
                    [t] => *t,
                    ts => s.types.tuple(ts),
                };
                s.equal(at, takes, whole);
                let (y, _) = self.hold(y, &mut out);
                match &lacking[..] {
                    [t] => all.push(read(y, *t)),
                    ts => {
                        let vs: Vec<VarId> = ts.iter().map(|t| self.made(self.body, *t)).collect();
                        out.push(Stmt::Unpack(vs.iter().map(|v| Some(*v)).collect(), read(y, takes)));
                        all.extend(vs.into_iter().zip(ts).map(|(v, t)| read(v, *t)));
                    }
                }
                Some(self.filled(i, f, &mut inst, all, None))
            }
            (_, Some(v), None) => {
                let decl = sig.last.as_ref().or(sig.params.last()).map(|p| &p.ty).filter(|_| left == 1);
                match inst.nothing {
                    true => match self.take_as_written(s, i, v, &inst.params[first..], decl, &mut out) {
                        Ok(ts) => {
                            all.extend(ts);
                            gives(self.filled(i, f, &mut inst, all, None), true, &mut out)
                        }
                        Err(t) => Some(t),
                    },
                    false => {
                        let result = inst.result;
                        let params = std::mem::take(&mut inst.params);
                        Some(self.feed(s, i, v, &params[first..], matches!(decl, Some(Ty::Var(_))), result, on, feed_cell(p), &mut out, all, |j, all| j.filled(i, f, &mut inst, all, None)))
                    }
                }
            }
            (_, None, _) => {
                let t = self.function_of(s, i, f, inst, all, None, left);
                if let (true, Kind::Fn(g)) = (binds, &t.kind) {
                    self.apart.insert((self.body, g.params[0]));
                }
                Some(t)
            }
        };
        if let Some(t) = &t {
            s.equal(at, used, type_of(t));
        }
        let t = close(out, t);
        let (Some(fp), Some(reading)) = (function, reading) else {
            self.open[open as usize] = Open::Is(t);
            return;
        };
        let Open::Is(body) = std::mem::replace(&mut self.open[fp.whole as usize], Open::Is(Term::new(Kind::Global(0), Ty::Nothing))) else { unreachable!("the body of a function") };
        let whole = match reading {
            As::Body => {
                self.open[open as usize] = Open::Is(t);
                self.as_body(s, p, i, fp, body)
            }
            As::Lacks => match s.types.function(type_of(&t)).map(|(ps, r)| (ps.to_vec(), r)) {
                Some((ps, gives)) => {
                    let takes = s.types.tuple(&ps);
                    let id = s.lacks(self.after(i), &ps, gives, fp.to.ty);
                    let t = self.later(Open::Is(t), fp.to.ty);
                    self.wait(id, p, i, None, fp.to, Is::Lacks { takes, gives });
                    t
                }
                None => self.given(s, i, t, fp.to, false, p),
            },
            As::Value => self.given(s, i, t, fp.to, false, p),
        };
        self.open[fp.whole as usize] = Open::Is(whole);
    }

    /// The call `p` of a name the check chooses the function of, the node at `i`, where a function of `a`
    /// giving `r` is taken, read as what writing the function chosen is read as there: the body of a function
    /// of the value given, or a function value itself.
    pub(super) fn open_function(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, to: Place<'a>, a: T, r: T) -> Term {
        let decl = to.decl.and_then(|t| t.one_param()).map(|(_, r)| r);
        let x = self.made(self.body, a);
        let body = Place { ty: r, decl, body: true, scope: false, holds: Kept::Copies, tail: false, ..to };
        let whole = self.later(Open::Is(Term::new(Kind::Global(0), Ty::Nothing)), to.ty);
        let fp = FnPlace { to, body, x, whole: self.open.len() as u32 - 1 };
        self.function_at = Some((i, fp));
        let t = self.copied(to.holds, |j| j.value_at(s, p, i, Before::of(x, a), true));
        self.open[fp.whole as usize] = match self.function_at.take() {
            Some(_) => Open::Is(self.as_body(s, p, i, fp, t)),
            None => Open::Is(t),
        };
        whole
    }

    /// `t`, read from `p` with the value given, as the body of the function at `fp`.
    fn as_body(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, fp: FnPlace<'a>, t: Term) -> Term {
        self.places.push((i, fp.to.ty));
        let t = self.goes(s, i, t, fp.body, false, p);
        self.how(p, i, &fp.to).on(function(fp.to.holds, vec![fp.x], t, ty(fp.to.ty)))
    }

    /// The reader of the value an expression around hands on, `y`, reads nothing.
    fn withdraw(&mut self, s: &mut Solver, y: Term) {
        let Kind::Later(j) = y.kind else { unreachable!("a value fed") };
        let Open::Fed { join, reader, .. } = self.open[j as usize] else { unreachable!("a value fed") };
        s.withdraw(join, reader);
        for o in &mut self.open {
            if let Open::Fed { join: id, reader: k, .. } = o
                && *id == join
                && *k > reader
            {
                *k -= 1;
            }
        }
    }

    /// What the arguments of a step read, the value `v` before it: what the step is handed, where a
    /// junction of its own hands it one.
    fn handed(&mut self, s: &mut Solver, v: Option<Before>, junction: bool) -> Option<Before> {
        match v.filter(|v| junction && v.expr.is_none()) {
            Some(v) => {
                let t = s.types.unknown();
                Some(Before { ty: t, var: self.made(self.body, t), ..v })
            }
            None => v,
        }
    }

    /// The arguments that a call without a result lacks, of the types `lacking`: the value `v` before it as if
    /// it was written there, their tuple where they are several; else the error.
    fn take_as_written(&mut self, s: &mut Solver, i: u32, v: Before, lacking: &[T], decl: Option<&'a Ty>, out: &mut Vec<Stmt>) -> Result<Vec<Term>, Term> {
        let takes = match lacking {
            [t] => *t,
            ts => s.types.tuple(ts),
        };
        let to = Place { decl, ..Place::of(takes) };
        self.no_result_before(s, i, v, Reader { takes, equal: to.equal() })?;
        let mut t = read(v.var, v.ty);
        if to.equal() {
            s.equal(at(i), v.ty, takes);
        } else {
            let id = s.give(at(i), v.ty, takes, to.gives_equal(), false);
            let how = How { holds: Kept::Copies, tail: false, all: false, node: None, from: Some(i) };
            t = self.later(Open::Goes(Goes { id, term: t, to: takes, how }), takes);
        }
        let [_, _, ..] = lacking else { return Ok(vec![t]) };
        let (y, _) = self.hold(t, out);
        let vs: Vec<VarId> = lacking.iter().map(|t| self.made(self.body, *t)).collect();
        out.push(Stmt::Unpack(vs.iter().map(|v| Some(*v)).collect(), read(y, takes)));
        Ok(vs.into_iter().zip(lacking).map(|(v, t)| read(v, *t)).collect())
    }

    /// The error where the value `v` before the step `i` is a function without a result.
    fn no_result_before(&mut self, s: &mut Solver, i: u32, v: Before, reader: Reader) -> Result<(), Term> {
        match s.types.function(v.ty).is_some_and(|(_, r)| matches!(s.types.head(r), Some(Con::Nothing))) {
            true => Err(self.wrong(s, i, Wrong::Before(reader))),
            false => Ok(()),
        }
    }

    /// The value `v` goes to the step that lacks the parameters `lacking`, which `fill` writes with them
    /// after the arguments `all` and which gives `result`; `on`, what it is handed (`handed`): what comes of it.
    #[allow(clippy::too_many_arguments)]
    fn feed(&mut self, s: &mut Solver, i: u32, v: Before, lacking: &[T], equal: bool, result: T, on: Option<Before>, cell: Option<&'a Cell>, out: &mut Vec<Stmt>, mut all: Vec<Term>, fill: impl FnOnce(&mut Self, Vec<Term>) -> Term) -> Term {
        let takes = match lacking {
            [t] => *t,
            ts => s.types.tuple(ts),
        };
        let reader = Reader { takes, equal };
        if let Err(t) = self.no_result_before(s, i, v, reader) {
            return t;
        }
        let expr = v.expr.filter(|e| *e < self.exprs.len());
        let on = match (expr, on) {
            (Some(_), _) => v,
            (None, Some(on)) if on.var != v.var => on,
            _ => {
                let t = s.types.unknown();
                Before { var: self.made(self.body, t), ty: t, ..v }
            }
        };
        let mut inner = Vec::new();
        let y = self.later(Open::Fed { join: Id(0), reader: 0, of: on.var, have: on.ty, takes }, takes);
        let open = self.open.len() as u32 - 1;
        let (y, _) = self.hold(y, &mut inner);
        match lacking {
            [t] => all.push(read(y, *t)),
            ts => {
                let vs: Vec<VarId> = ts.iter().map(|t| self.made(self.body, *t)).collect();
                inner.push(Stmt::Unpack(vs.iter().map(|v| Some(*v)).collect(), read(y, takes)));
                all.extend(vs.into_iter().zip(ts).map(|(v, t)| read(v, *t)));
            }
        }
        let t = fill(self, all);
        if let Some(e) = expr {
            self.exprs[e].push(Read { reader, cell, open });
            out.append(&mut inner);
            return t;
        }
        let to = s.types.unknown();
        let id = s.join(at(i), v.ty, &[reader], result, on.ty, to);
        if let Open::Fed { join, .. } = &mut self.open[open as usize] {
            *join = id;
        }
        let step = function(Kept::Shares, vec![on.var], close(inner, Some(t)), ty(on.ty));
        self.later(Open::Join { id, of: v.var, step }, to)
    }

    /// A value for a `TYPE...` parameter whose values each have a type of their own.
    fn each(&mut self, s: &mut Solver, b: &'a BuiltinRef, args: &'a Args, t: T, needs: &mut Vec<DictSrc>) {
        for (_, tr) in b.sig.wheres.iter().filter(|(k, _)| Some(*k) == b.sig.each()) {
            s.has_trait(t);
            needs.push(DictSrc::Slot(self.needs.len() as u32));
            self.need(Some(&args.cell), args.at.get(), Need::Trait(tr.clone(), t, Full::new(b.module, b.name)));
        }
    }

    /// The branch `n` of the `case` `b`.
    fn branch(&mut self, s: &mut Solver, b: &'a BuiltinRef, p: &'a Pipe, i: u32, inst: &Inst, n: usize) -> Arm {
        let c = crate::types::sums::cases(b).expect("a case");
        let br = &c.branches[n];
        let carried = match (br.form, one_param(&s.types, inst.params[n])) {
            (Form::Bare, _) => None,
            (_, Some((a, _))) => Some(a),
            (_, None) => Some(inst.params[n]),
        };
        let bind = carried.map(|t| (self.made(self.body, t), t));
        let v = bind.and_then(|(v, t)| Before::of(v, t));
        let mut out = Vec::new();
        // The binding the pattern makes and the body are no sequence written: they open no scope.
        let (p, i, v) = match p {
            Pipe::Seq(ps) if br.binds => {
                let (v, k) = self.steps(s, ps, i + 1, v, &mut out);
                (ps.last().expect("the body"), k, v)
            }
            p => (p, i, v),
        };
        let body = match c.nothing {
            true => {
                let t = self.step(s, p, i, v, &mut out);
                out.extend(t.map(Stmt::Do));
                close(out, None)
            }
            false if matches!(p, Pipe::Var(_, _)) => {
                let t = self.step(s, p, i, v, &mut out).expect("a value");
                s.equal(self.after(i), type_of(&t), inst.result);
                close(out, Some(t))
            }
            false => {
                let t = self.place(s, p, i, v, Place { decl: Some(&b.sig.result), ..Place::of(inst.result) });
                close(out, Some(t))
            }
        };
        Arm { shape: br.shape.clone(), bind: bind.map(|(v, _)| v), body }
    }

    /// An operand of an `@inline` operator where a function is taken: what that function gives, read
    /// after the value before the step it is written in, not after the one the operator's body gives it;
    /// or a function value, which is that function.
    pub(super) fn operand(&mut self, s: &mut Solver, p: &'a Pipe, i: u32, v: Option<Before>, to: Place<'a>, wait: bool) -> Term {
        if marks::handed_on(self.def(), p) {
            let t = self.itself(s, p, i);
            return self.given(s, i, t, to, self.alone(p), p);
        }
        if wait && let on = self.hangs(s, p, i, v, None, false) && !on.is_empty() {
            return self.read_later(s, on, Untold::Written, p, i, v, to, Is::Operand);
        }
        let m = self.mark(i);
        let reads = if matches!(p, Pipe::Seq(_)) { m.inner } else { m.reads };
        let reads = reads.any() && v.is_none() && {
            let text = text::Text::of(self);
            text.lacking(&text.node(i)).is_some()
        };
        if reads || !m.gives {
            return self.wrong(s, i, if m.gives { Wrong::Reads } else { Wrong::Nothing });
        }
        if !m.reads.any() {
            let t = self.value(s, p, i, None);
            return self.given(s, i, t, Place { scope: true, ..to }, false, p);
        }
        let (a, r) = one_param(&s.types, to.ty).expect("a function taken");
        let x = self.made(self.body, a);
        let decl = to.decl.and_then(|t| t.one_param()).map(|(_, r)| r);
        let t = self.body(s, p, i, v, Place { ty: r, decl, body: true, scope: true, holds: Kept::Copies, tail: false, ..to });
        self.how(p, i, &to).on(function(to.holds, vec![x], t, ty(to.ty)))
    }

    /// The variable `x` called with `args`, the node `p` at `i`.
    #[allow(clippy::too_many_arguments)]
    fn apply(&mut self, s: &mut Solver, p: &'a Pipe, x: &'a Slot, args: &'a Args, i: u32, v: Option<Before>, out: &mut Vec<Stmt>) -> Option<Term> {
        let (f, typed) = (self.slot(s, x).from(i), typed_fn(self.def(), x));
        if let Some(v) = v {
            return Some(self.called(s, p, f, typed, Some(args), i, v, out));
        }
        if args.is_empty() {
            return Some(f);
        }
        let (ps, r) = self.function(s, type_of(&f), typed, args.len(), i);
        let mut all = self.arguments(s, args, &ps, i, None);
        let left = ps.get(args.len()..).unwrap_or(&[]);
        if left.is_empty() {
            return Some(applied(f, all, r).from(i));
        }
        // The arguments written are evaluated here, once.
        for t in all.iter_mut().filter(|t| !matches!(t.kind, Kind::Var(_) | Kind::Lit(_))) {
            let (v, of) = self.hold(take(t), out);
            *t = read(v, of);
        }
        let params: Vec<VarId> = left.iter().map(|t| self.made(self.body, *t)).collect();
        all.extend(params.iter().zip(left).map(|(v, t)| read(*v, *t)));
        let of = s.types.func(left, r);
        Some(function(Kept::Copies, params, applied(f, all, r), ty(of)).from(i))
    }

    /// The parameters and the result of the function type `f` called with `n` arguments, as many as it
    /// is to have where no type is written for it.
    fn function(&mut self, s: &mut Solver, f: T, typed: bool, n: usize, i: u32) -> (Vec<T>, T) {
        match s.types.function(f) {
            Some((ps, r)) if typed || ps.len() == n => (ps.to_vec(), r),
            _ => {
                let ps: Vec<T> = (0..n).map(|_| s.types.unknown()).collect();
                let r = s.types.unknown();
                let t = s.types.func(&ps, r);
                s.equal(at(i), f, t);
                (ps, r)
            }
        }
    }

    fn arguments(&mut self, s: &mut Solver, args: &'a Args, ps: &[T], i: u32, v: Option<Before>) -> Vec<Term> {
        if args.len() > ps.len() {
            self.wrong(s, i, Wrong::Never("too many arguments"));
            return Vec::new();
        }
        let mut k = i + 1;
        let mut all = Vec::with_capacity(ps.len());
        for (n, q) in args.iter().enumerate() {
            all.push(self.place(s, q, k, v, Place { at: Some((&args.cell, n)), ..Place::of(ps[n]) }));
            k = self.mark(k).end;
        }
        all
    }

    /// The step `p`, the function `f` with the arguments `args`, after `v`.
    #[allow(clippy::too_many_arguments)]
    fn called(&mut self, s: &mut Solver, p: &'a Pipe, f: Term, typed: bool, args: Option<&'a Args>, i: u32, v: Before, out: &mut Vec<Stmt>) -> Term {
        let n = args.map_or(0, |a| a.len());
        let (ps, r) = self.function(s, type_of(&f), typed, n.max(1), i);
        let left = ps.get(n..).unwrap_or(&[]);
        let on = self.handed(s, Some(v), !left.is_empty());
        let all = args.map_or_else(Vec::new, |a| self.arguments(s, a, &ps, i, on));
        if left.is_empty() {
            return applied(f, all, r).from(i);
        }
        self.feed(s, i, v, left, false, r, on, feed_cell(p), out, all, |_, all| applied(f, all, r).from(i))
    }
}
