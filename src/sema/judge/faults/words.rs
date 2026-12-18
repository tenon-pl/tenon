//! The parts of a message: types, names, what is taken at a place, what stands there and how to write
//! it otherwise.

use super::*;

/// The name of `f`, an operator's without its module.
/// The bracket literal opened by `open`, as messages write it: `[...]`.
pub(super) fn brackets(open: u8) -> String {
    format!("{}...{}", char::from(open), char::from(crate::parse::lexer::closing(open)))
}

pub(super) fn name(f: &Fun) -> String {
    let op = |n: &crate::sym::Sym| crate::parse::lexer::written_name(n).to_string();
    match f {
        Fun::Builtin(b) if b.sig.is_op() => op(&b.name),
        Fun::Builtin(_) if cases(f).is_some() => "case".into(),
        Fun::Builtin(b) => b.shown(),
        Fun::Def(c) if operator(f) => op(&c.def.name),
        Fun::Def(c) => c.def.shown(),
        Fun::Open(o) if o.chosen().is_some() => name(o.callee()),
        Fun::Open(o) => o.name.to_string(),
    }
}

/// Whether `s` takes two values of one type, any one.
pub(super) fn alike(s: &Sig) -> bool {
    let mut ps = s.params.iter().chain(&s.last);
    matches!((ps.next(), ps.next(), ps.next()), (Some(p), Some(q), None) if matches!((&p.ty, &q.ty), (Ty::Var(i), Ty::Var(j)) if i == j))
}

/// A value of type `t`: `a num`, `[num]`, `the function num->num`.
pub(super) fn what(t: &Ty) -> String {
    match t {
        t if t.no_result() => NO_VALUE.into(),
        Ty::Fn(..) => format!("the function {t}"),
        Ty::Nothing => "no value".into(),
        Ty::Foreign(e, ts) if ts.is_empty() => with_article(&e.shown()),
        t => t.to_string(),
    }
}

/// Whether the type variable `v` is in `t`, which is another type.
pub(super) fn holds(t: &Ty, v: &Ty) -> bool {
    let mut found = false;
    t.map_vars(&mut |k| {
        found |= *v == Ty::Var(k);
        Ty::Var(k)
    });
    found && t != v
}

/// `p` at a call that makes it the type `t`.
pub(super) fn param_at(p: &Param, t: &Ty) -> Param {
    match p.ty.has_vars() && !crate::sema::roles::instance_of(&p.ty, t) {
        true => Param { ty: t.clone(), ..p.clone() },
        false => p.clone(),
    }
}

/// The step `p` on `X`.
pub(super) fn with_x(p: &Pipe) -> String {
    let call = show_expr(p, ATOM);
    if ast::is_change(p) {
        return format!("(X |> {call})");
    }
    match call.strip_suffix(')') {
        Some(c) if call.starts_with('(') => format!("{c} X)"),
        _ => format!("({call} X)"),
    }
}

/// `ts` without those said before, joined by `by`.
pub(super) fn listed(ts: Vec<String>, by: &str) -> String {
    let mut out: Vec<String> = Vec::with_capacity(ts.len());
    for t in ts {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out.join(by)
}

/// `write x:TYPE` for the name `x`, which the check finds of type `t`: a program writes no type
/// variable, so where `t` has some in its parts, how to write it with `_`.
pub(super) fn write_found(x: &str, t: &Ty) -> String {
    match t.has_vars() && !matches!(t, Ty::Var(_)) {
        true => format!("write {x}:TYPE, as in {x}:{}, with _ for a part the check infers", t.writable()),
        false => format!("write {x}:TYPE"),
    }
}

pub(super) fn arguments(n: usize) -> String {
    format!("{n} argument{}", if n == 1 { "" } else { "s" })
}

/// `whose` gives a function; what `holds` such a one, and how to write it.
pub(super) fn function_value(whose: &str, holds: &str, as_in: &str) -> String {
    format!("{whose}, a function value: {holds} one where a function type is written for it, as in {as_in}")
}

impl<'a> Faults<'_, 'a> {
    pub(super) fn ty(&mut self, t: T) -> Ty {
        self.w.ty(t)
    }

    /// The signature of `f`, for a function of the group with the types found for it so far.
    pub(super) fn sig(&mut self, f: &Fun) -> Sig {
        let mut s = sig(f).clone();
        let Fun::Def(c) = f else { return s };
        match self.j.own.at(f) {
            Some(k) => {
                let o = &self.j.own[k];
                for (p, t) in s.params.iter_mut().chain(&mut s.last).zip(o.params.iter().chain(&o.last)) {
                    p.ty = self.w.ty(*t);
                }
                s.result = self.w.ty(o.result);
            }
            None => {
                let wheres = c.def.wheres.get();
                if !wheres.is_empty() {
                    s.wheres = wheres;
                }
            }
        }
        s
    }

    /// The parameters of `s`, the signature of `f`, that a call of it with `args` lacks.
    pub(super) fn lacked<'s>(&self, s: &'s Sig, f: &Fun, args: &Args) -> Vec<&'s Param> {
        let all: Vec<&Param> = s.params.iter().chain(&s.last).collect();
        let n = all.len().saturating_sub(self.j.lacking(f, args.len()));
        all[n..].to_vec()
    }

    /// The parameter, one of the function `own` first, else the variable, whose type is the unknown `t`,
    /// or holds it, and the function of the group it is a parameter of.
    pub(super) fn holder(&mut self, t: T, own: Option<usize>) -> Option<(Name, Option<usize>)> {
        let t = self.ty(t);
        if !matches!(t, Ty::Var(_)) {
            return None;
        }
        let mut types: Vec<(Name, Option<usize>, Ty)> = self.names().into_iter().map(|(n, k, t)| (n, k, self.ty(t))).collect();
        types.sort_by_key(|(_, k, _)| if k.is_none() { 2 } else { u8::from(*k != own) });
        let (n, k, _) = types.iter().find(|(.., of)| *of == t).or_else(|| types.iter().find(|(.., of)| holds(of, &t)))?;
        Some((*n, *k))
    }

    /// The parameters without a type written, each with the place of its function in the group, then the
    /// variables, with their types.
    pub(super) fn names(&self) -> Vec<(Name, Option<usize>, T)> {
        let mut all: Vec<(Name, Option<usize>, T)> = Vec::new();
        for (k, o) in self.j.own.iter().enumerate() {
            all.extend(o.def.names.iter().zip(o.types()).zip(o.def.params).filter(|(_, w)| w.is_none()).map(|((n, t), _)| (Name::from(*n), Some(k), t)));
        }
        let mut locals: Vec<(VarId, Name, T)> = self.j.scopes.iter().flat_map(|s| s.vars.iter().map(|(n, (v, t))| (*v, *n, *t))).collect();
        locals.sort_unstable_by_key(|(v, ..)| *v);
        all.extend(locals.into_iter().map(|(_, n, t)| (n, None, t)));
        all
    }

    /// `write x:TYPE` for the variable whose type is `t`, at the node `i`.
    pub(super) fn write_type(&mut self, i: u32, t: T) -> String {
        let own = self.text.own(i).and_then(|o| self.j.own.iter().position(|p| std::ptr::eq(o, p)));
        match self.holder(t, own) {
            None => "write the type of that value".into(),
            Some((n, Some(k))) if own.is_some_and(|o| o != k) => {
                format!("write {}:TYPE in {}", n.written(), self.j.own[k].def.what)
            }
            Some((n, _)) => format!("write {}:TYPE", n.written()),
        }
    }

    /// Whether `p` is a parameter without a type, in the function the node `i` is in.
    pub(super) fn untyped(&self, i: u32, p: &'a Pipe) -> Option<&'a Slot> {
        match p {
            Pipe::Var(x, _) => (written_for(self.text.own(i).map(|o| o.def), x) == Some(None)).then_some(x),
            _ => None,
        }
    }

    /// How to write the parameter without a type `x`, which is a function where it is a step and is a
    /// value too.
    pub(super) fn as_step(&self, x: &Slot) -> String {
        let x = slot(x);
        format!(": {x} alone as a step is a function where no type is written for it; write {x}:TYPE")
    }

    /// The name of the step `n`.
    pub(super) fn step_name(&self, n: &Node<'a>) -> String {
        match (n.p, call(n.p)) {
            (p, Some((f, _))) if operator(f) => show_expr(p, 0),
            (_, Some((f, _))) => name(f),
            (Pipe::Apply(x, _), _) => text::slot(x),
            (p, _) => stage(p),
        }
    }

    /// What is taken there: `inc takes n:num`; of the type `t` where that is known.
    pub(super) fn takes(&mut self, at: Where<'a>, t: Option<&Ty>) -> String {
        match (at, t) {
            (Where::Given(f), Some(t)) => return format!("{} takes {t}", text::slot(f)),
            (Where::Field(n), Some(t)) => return format!("the field {n} takes {t}"),
            (Where::Position(k), Some(t)) => return format!("position {k} of the tuple takes {t}"),
            (Where::Element(k, o), Some(t)) => return format!("element {k} of {} takes {t}", brackets(o)),
            _ => {}
        }
        let t = t.filter(|t| !matches!(t, Ty::Var(_)));
        match at {
            Where::Param(f, _) if operator(f) => match t {
                Some(t) => format!("{} needs {}", name(f), what(t)),
                None => format!("{} needs a value", name(f)),
            },
            Where::Param(f, k) => {
                let s = self.sig(f);
                if let Some(o) = open_field(f) {
                    return t.map_or_else(|| o.said(), |t| format!("{} takes {t}", name(f)));
                }
                let Some(p) = s.param(k) else { return format!("{} takes a value", name(f)) };
                // The types found say more than the signature where it is no instance of them.
                match t.filter(|t| **t != p.ty && !crate::sema::roles::instance_of(&p.ty, t)) {
                    Some(t) => format!("{} takes {} here, for {p}", name(f), Param { ty: t.clone(), ..p.clone() }),
                    None => format!("{} takes {p}", name(f)),
                }
            }
            Where::Given(f) => format!("{} takes a value", text::slot(f)),
            Where::Field(n) => format!("the field {n} takes a value"),
            Where::Position(_) => "a position of the tuple takes a value".into(),
            Where::Element(_, o) => format!("an element of {} takes a value", brackets(o)),
            Where::Bound(x) => t.map_or_else(|| format!("{} is bound", slot(x)), |t| format!("{} holds {t}", slot(x))),
            Where::Names(xs, w) => t.map_or_else(|| format!("{} is bound", shown_names(xs, w)), |t| format!("{} holds {t}", shown_names(xs, w))),
            Where::Branch => t.map_or_else(|| "a branch of case gives a value".into(), |t| format!("another branch of case gives {t}")),
            Where::Step => t.map_or_else(|| "the next step reads it".into(), |t| format!("the next step takes {t}")),
            Where::Body => {
                let before = self.failed.and_then(|i| self.text.own(i)).and_then(|o| o.def.before);
                t.map_or_else(|| "the body gives a value".into(), |t| format!("its definition {} gives {t}", crate::sema::elab::defined_at(before)))
            }
        }
    }

    /// What is written at `n`, of type `g`: `x is num`, `(f 1) gives num`.
    pub(super) fn gives(&self, n: &Node<'a>, g: &Ty) -> String {
        if matches!(n.p, Pipe::Bind(..) | Pipe::Unpack(..)) {
            return format!("{} passes on the value before it, {}", self.text.shown(n), what(g));
        }
        // A name that is a call gives what that does, unless it is the function itself.
        let called = !matches!(g, Ty::Fn(..)) && call(n.p).is_some_and(|(f, args)| self.j.lacking(f, args.len()) > 0);
        let verb = if alone(n.p) && !called { "is" } else { "gives" };
        let g = if g.no_result() { NO_VALUE.to_string() } else { g.to_string() };
        format!("{} {verb} {g}", self.text.shown(n))
    }

    /// How to write what is at `n`, which gives `g`, where a `w` is taken.
    pub(super) fn hint(&mut self, n: &Node<'a>, g: &Ty, w: &Ty) -> Option<String> {
        if let Pipe::Lit(l) = n.p
            && let Some(l) = suffixed(l, w)
        {
            return Some(format!("; write {l}"));
        }
        if let (Pipe::Var(x, _), Some(ts), None) = (n.p, g.positions(), w.positions())
            && !matches!(w, Ty::Var(_) | Ty::Fn(..))
        {
            let names: Vec<String> = (0..ts.len()).map(|k| char::from(b'a' + (k % 26) as u8).to_string()).collect();
            return Some(format!("; read its positions with ({}) = {}", names.join(", "), slot(x)));
        }
        if let Some((x, f)) = sums::defaulted(g)
            && !matches!((&x, w), (_, Ty::Var(_)) | (Ty::Var(_), Ty::Fn(..)))
            && fits(&x, w)
        {
            return Some(format!(": write ({} D {})", crate::parse::names::shown(f.module, f.name), self.text.shown(n)));
        }
        self.one_value(n, w)
    }

    /// Where the last step of `n` runs on each value of a list or the like and gives a `w`: to write
    /// it on one.
    pub(super) fn one_value(&mut self, n: &Node<'a>, w: &Ty) -> Option<String> {
        let n = self.text.last(n);
        call(n.p).filter(|(f, _)| !operator(f))?;
        let id = self.s.joins(at(n.i)).next()?;
        let (Outcome::Join(u, _), Asks::Join { from, readers, gives, .. }) = (self.s.outcome(id), self.s.asks(id)) else { return None };
        let [r] = &readers[..] else { return None };
        let (gives, from, takes) = (self.ty(*gives), self.ty(*from), self.ty(r.takes));
        if crate::sema::roles::applies(&self.roles.defs[self.roles.junctions[u.def]]) || !unifiable(&gives, w) {
            return None;
        }
        let one = if takes.has_vars() { "value".into() } else { takes.to_string() };
        Some(format!(": write {}, X one {one} of {from}", with_x(n.p)))
    }

    /// How to write the function of type `w` that what is at `e`, a `g`, is to be, or the variable
    /// that takes it.
    pub(super) fn write_function(&self, at: Where<'a>, e: &Node<'a>, g: &Ty, w: &Ty) -> Option<String> {
        if !matches!(g, Ty::Fn(..)) {
            return None;
        }
        if let (Where::Bound(x), Some(t)) = (at, w.curried())
            && unifiable(&t, g)
        {
            return Some(format!(": write {}:{t}", slot(x)));
        }
        let (_, r) = w.one_param()?;
        (matches!(r, Ty::Fn(..)) && unifiable(r, g)).then(|| format!(": for a function that gives it, write (def (NAME x) {})", stage(e.p)))
    }

    /// How to write the type of the variable of type `g` that goes where a type that holds its own is
    /// taken, or the other way round.
    pub(super) fn holds_itself(&mut self, i: u32, have: T, want: T) -> Option<String> {
        let (g, w) = (self.ty(have), self.ty(want));
        let of = match (&g, &w) {
            (Ty::Var(_), _) if holds(&w, &g) => have,
            (_, Ty::Var(_)) if holds(&g, &w) => want,
            _ => return None,
        };
        Some(format!(", and no type holds itself: {}", self.write_type(i, of)))
    }
}
