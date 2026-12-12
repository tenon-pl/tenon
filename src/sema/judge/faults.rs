//! What an error of the judgement says, made from the constraint that cannot hold and the place it
//! was asked for, only where there is one. It names a place, what is there and how to write it:
//!
//! - a value at a place: `inc takes n:num; "a" gives text, not a num`;
//! - the value before a step: `inc takes n:num; here it gets a text`;
//! - no value: `print gives no value, where inc takes n:num`;
//! - a type its uses tell in two ways: `x goes where ... and where ...: write x:TYPE`.

use super::end::Scope as Roles;
use super::marks::{cases, sig, written};
use super::text::{Node, Where, Text, call, operator, slot};
use super::*;
use crate::sema::ast::{self, ATOM, is_given, no_value_of, show_expr, shown_names, stage, written_at};
use crate::sema::elab::{holds_other, suffixed};
use crate::sema::solve::{Error, Fault, Kind as Asks, Outcome, Written, fits, unifiable};
use crate::types::traits::{Core, Ob, Want, core, find, missing};
use crate::types::{Param, Sig, sums, with_article};

/// What is wrong whatever the types of the rest are.
#[derive(Clone, Copy)]
pub(super) enum Wrong<'a> {
    /// What stands where a value is taken gives none.
    Nothing,
    /// It gives a function without a result, which is no value.
    NoResult,
    /// It reads a value, and none stands before it.
    Reads,
    /// A value of this type given where the definition before gives none.
    Gives(T),
    /// The body gives a function without a result.
    Body,
    /// So does the step before this one, which reads it so.
    Before(Reader),
    /// The last value is this function variable, of this type.
    Shown(&'a Pipe, T),
    /// The reading of the text lets no such thing through.
    Never(&'static str),
}

const NO_VALUE: &str = "a function without a result, which is no value";

fn name(f: &Fun) -> String {
    let op = |n: &crate::sym::Sym| crate::parse::lexer::written_name(n).to_string();
    match f {
        Fun::Builtin(b) if b.sig.is_op() => op(&b.name),
        Fun::Builtin(_) if cases(f).is_some() => "case".into(),
        Fun::Builtin(b) => b.shown(),
        Fun::Def(c) if operator(f) => op(&c.def.name),
        Fun::Def(c) => c.def.shown(),
    }
}

/// Whether `s` takes two values of one type, any one.
fn alike(s: &Sig) -> bool {
    let mut ps = s.params.iter().chain(&s.last);
    matches!((ps.next(), ps.next(), ps.next()), (Some(p), Some(q), None) if matches!((&p.ty, &q.ty), (Ty::Var(i), Ty::Var(j)) if i == j))
}

/// A value of type `t`: `a num`, `[num]`, `the function num->num`.
fn what(t: &Ty) -> String {
    match t {
        t if t.no_result() => NO_VALUE.into(),
        Ty::Fn(..) => format!("the function {t}"),
        Ty::Nothing => "no value".into(),
        Ty::Foreign(e, ts) if ts.is_empty() => with_article(&e.shown()),
        t => t.to_string(),
    }
}

/// Whether the type variable `v` is in `t`, which is another type.
fn holds(t: &Ty, v: &Ty) -> bool {
    let mut found = false;
    t.map_vars(&mut |k| {
        found |= *v == Ty::Var(k);
        Ty::Var(k)
    });
    found && t != v
}

/// `p` at a call that makes it the type `t`.
fn param_at(p: &Param, t: &Ty) -> Param {
    match p.ty.has_vars() && !crate::sema::select::instance_of(&p.ty, t) {
        true => Param { ty: t.clone(), ..p.clone() },
        false => p.clone(),
    }
}

/// The step written `call` with `X` after it.
fn with_x(call: &str) -> String {
    match call.strip_suffix(')') {
        Some(c) if call.starts_with('(') => format!("{c} X)"),
        _ => format!("({call} X)"),
    }
}

/// `ts` without those said before, joined by `by`.
fn listed(ts: Vec<String>, by: &str) -> String {
    let mut out: Vec<String> = Vec::with_capacity(ts.len());
    for t in ts {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out.join(by)
}

fn arguments(n: usize) -> String {
    format!("{n} argument{}", if n == 1 { "" } else { "s" })
}

/// `: variable` and how to write it with the type `t`.
fn function_value(whose: &str, t: &Ty, as_in: &str) -> String {
    format!("{whose}, a function value: {as_in}", as_in = as_in.replace("TYPE", &t.writable().to_string()))
}

pub(super) struct Faults<'t, 'a> {
    j: &'t Judge<'a>,
    text: Text<'t, 'a>,
    s: &'t Solver,
    roles: &'t Roles,
    w: Written<'t>,
}

impl<'t, 'a> Faults<'t, 'a> {
    pub(super) fn new(j: &'t Judge<'a>, s: &'t Solver, roles: &'t Roles) -> Faults<'t, 'a> {
        Faults { j, text: Text::of(j), s, roles, w: s.written(0) }
    }

    // Types and names.

    fn ty(&mut self, t: T) -> Ty {
        self.w.ty(t)
    }

    /// The signature of `f`, for a function of the group with the types found for it so far.
    fn sig(&mut self, f: &Fun) -> Sig {
        let mut s = sig(f).clone();
        let Fun::Def(c) = f else { return s };
        match self.j.own_at(f) {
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

    /// The parameter, else the variable, whose type is the unknown `t`, or holds it, and the function
    /// of the group it is a parameter of.
    fn holder(&mut self, t: T) -> Option<(Name, Option<usize>)> {
        let t = self.ty(t);
        if !matches!(t, Ty::Var(_)) {
            return None;
        }
        let types: Vec<(Name, Option<usize>, Ty)> = self.names().into_iter().map(|(n, k, t)| (n, k, self.ty(t))).collect();
        let (n, k, _) = types.iter().find(|(.., of)| *of == t).or_else(|| types.iter().find(|(.., of)| holds(of, &t)))?;
        Some((*n, *k))
    }

    /// The parameters without a type written, each with the place of its function in the group, then the
    /// variables, with their types.
    fn names(&self) -> Vec<(Name, Option<usize>, T)> {
        let mut all: Vec<(Name, Option<usize>, T)> = Vec::new();
        for (k, o) in self.j.own.iter().enumerate() {
            let mut ts = o.params.clone();
            match o.def.lead {
                Some(i) => ts.insert(i, o.last.expect("the last parameter")),
                None => ts.extend(o.last),
            }
            all.extend(o.def.names.iter().zip(ts).zip(o.def.params).filter(|(_, w)| w.is_none()).map(|((n, t), _)| (Name::from(*n), Some(k), t)));
        }
        let mut locals: Vec<(VarId, Name, T)> = self.j.scopes.iter().flat_map(|s| s.vars.iter().map(|(n, (v, t))| (*v, *n, *t))).collect();
        locals.sort_unstable_by_key(|(v, ..)| *v);
        all.extend(locals.into_iter().map(|(_, n, t)| (n, None, t)));
        all
    }

    /// `write x:TYPE` for the variable whose type is `t`, at the node `i`.
    fn write_type(&mut self, i: u32, t: T) -> String {
        match self.holder(t) {
            None => "write the type of that value".into(),
            Some((n, Some(k))) if self.text.own(i).is_some_and(|o| !std::ptr::eq(o, &self.j.own[k])) => {
                format!("write {}:TYPE in {}", n.written(), self.j.own[k].def.what)
            }
            Some((n, _)) => format!("write {}:TYPE", n.written()),
        }
    }

    /// Whether `p` is a parameter without a type, in the function the node `i` is in.
    fn untyped(&self, i: u32, p: &'a Pipe) -> Option<&'a Slot> {
        match p {
            Pipe::Var(x) => (written_for(self.text.own(i).map(|o| o.def), x) == Some(None)).then_some(x),
            _ => None,
        }
    }

    /// How to write the parameter without a type `x`, which is a function where it is a step and is a
    /// value too.
    fn as_step(&self, x: &Slot) -> String {
        let x = slot(x);
        format!(": {x} alone as a step is a function where no type is written for it; write {x}:TYPE")
    }

    /// The name of the step `n`.
    fn step_name(&self, n: &Node<'a>) -> String {
        match (n.p, call(n.p)) {
            (p, Some((f, _))) if operator(f) => show_expr(p, 0),
            (_, Some((f, _))) => name(f),
            (Pipe::Apply(a), _) if let Head::Value(f, _) = &a.head => stage(f),
            (p, _) => stage(p),
        }
    }

    // Places.

    /// What is taken there: `inc takes n:num`; of the type `t` where that is known.
    fn takes(&mut self, at: Where<'a>, t: Option<&Ty>) -> String {
        if let (Where::Given(f), Some(t)) = (at, t) {
            return format!("{} takes {t}", stage(f));
        }
        let t = t.filter(|t| !matches!(t, Ty::Var(_)));
        match at {
            Where::Param(f, _) if operator(f) => match t {
                Some(t) => format!("{} needs {}", name(f), what(t)),
                None => format!("{} needs a value", name(f)),
            },
            Where::Param(f, k) => {
                let s = self.sig(f);
                let Some(p) = s.param(k) else { return format!("{} takes a value", name(f)) };
                // The types found say more than the signature where it is no instance of them.
                match t.filter(|t| **t != p.ty && !crate::sema::select::instance_of(&p.ty, t)) {
                    Some(t) => format!("{} takes {} here, for {p}", name(f), Param { ty: t.clone(), ..p.clone() }),
                    None => format!("{} takes {p}", name(f)),
                }
            }
            Where::Given(f) => format!("{} takes a value", stage(f)),
            Where::Position(k) => t.map_or_else(|| "a position of the tuple takes a value".into(), |t| format!("position {k} of the tuple takes {t}")),
            Where::Bound(x) => t.map_or_else(|| format!("{} is bound", slot(x)), |t| format!("{} holds {t}", slot(x))),
            Where::Names(xs, w) => t.map_or_else(|| format!("{} is bound", shown_names(xs, w)), |t| format!("{} holds {t}", shown_names(xs, w))),
            Where::Branch => t.map_or_else(|| "a branch of case gives a value".into(), |t| format!("another branch of case gives {t}")),
            Where::Step => t.map_or_else(|| "the next step reads it".into(), |t| format!("the next step takes {t}")),
            Where::Body => t.map_or_else(|| "the body gives a value".into(), |t| format!("its definition before gives {t}")),
        }
    }

    /// What is written at `n`, of type `g`: `x is num`, `(f 1) gives num`.
    fn gives(&self, n: &Node<'a>, g: &Ty) -> String {
        let g = if g.no_result() { NO_VALUE.to_string() } else { g.to_string() };
        format!("{} {} {g}", self.text.shown(n), if alone(n.p) { "is" } else { "gives" })
    }

    /// How to write what is at `n`, which gives `g`, where a `w` is taken.
    fn hint(&mut self, n: &Node<'a>, g: &Ty, w: &Ty) -> Option<String> {
        if let Pipe::Lit(l) = n.p
            && let Some(l) = suffixed(l, w)
        {
            return Some(format!("; write {l}"));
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
    fn one_value(&mut self, n: &Node<'a>, w: &Ty) -> Option<String> {
        let n = self.text.last(n);
        call(n.p).filter(|(f, _)| !operator(f))?;
        let id = self.s.joins(at(n.i)).next()?;
        let (Outcome::Join(u, _), Asks::Join { from, readers, gives, .. }) = (self.s.outcome(id), self.s.asks(id)) else { return None };
        let [r] = &readers[..] else { return None };
        let (gives, from, takes) = (self.ty(*gives), self.ty(*from), self.ty(r.takes));
        if crate::sema::select::applies(&self.roles.defs[self.roles.junctions[u.def]]) || !unifiable(&gives, w) {
            return None;
        }
        let one = if takes.has_vars() { "value".into() } else { takes.to_string() };
        Some(format!(": write {}, X one {one} of {from}", with_x(&show_expr(n.p, ATOM))))
    }

    /// How to write the function of type `w` that what is at `e`, a `g`, is to be, or the variable
    /// that takes it.
    fn write_function(&self, at: Where<'a>, e: &Node<'a>, g: &Ty, w: &Ty) -> Option<String> {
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

    // What is wrong.

    /// The message of the first of what is wrong in the text, `all` found by the solver, with the
    /// function it is in.
    pub(super) fn first(&mut self, all: &[Error]) -> Option<String> {
        let function = |t: T| matches!(self.s.types.head(t), Some(Con::Fn));
        let nothing = |t: T| self.s.types.function(t).is_some_and(|(_, r)| matches!(self.s.types.head(r), Some(Con::Nothing)));
        let j = self.j;
        let mut found: Vec<(At, u8, usize)> = Vec::new();
        found.extend(j.wrong.iter().enumerate().map(|(k, (i, w))| (if matches!(w, Wrong::Before(_)) { at(*i) } else { j.after(*i) }, 0, k)));
        let held = self.j.values.iter().enumerate().filter(|(_, (_, t))| function(*t));
        found.extend(held.map(|(k, (i, _))| {
            let bound = matches!(self.text.node(*i).p, Pipe::Bind(..) | Pipe::Unpack(..));
            (j.after(*i), if bound { 3 } else { 1 }, k)
        }));
        found.extend(all.iter().enumerate().map(|(k, e)| (e.at, 2, k)));
        found.extend(self.j.names.iter().enumerate().filter(|(_, (_, t))| function(*t)).map(|(k, (i, _))| (j.after(*i), 4, k)));
        found.extend(self.j.own.iter().enumerate().filter(|(_, o)| nothing(o.result)).map(|(k, _)| (j.after(j.texts[k].0), 5, k)));
        let (at, kind, k) = found.into_iter().min()?;
        let i = node_at(at);
        let e = match kind {
            0 => self.wrong(i, self.j.wrong[k].1),
            1 | 3 => self.held(k, all),
            2 => self.fault(&all[k]),
            4 => self.called(i, self.j.names[k].1),
            _ => self.wrong(i, Wrong::Body),
        };
        Some(match self.text.own(i) {
            Some(o) => format!("{}: {e}", o.def.what),
            None => e,
        })
    }

    fn wrong(&mut self, i: u32, w: Wrong<'a>) -> String {
        let n = self.text.node(i);
        let (at, e) = self.text.place(&n);
        match w {
            Wrong::Nothing => {
                let who = match call(self.text.last(&n).p) {
                    Some((f, _)) => name(f),
                    None => no_value_of(n.p).unwrap_or_else(|| self.text.shown(&n)),
                };
                format!("{who} gives no value, where {}", self.takes(at, None))
            }
            Wrong::NoResult => {
                let verb = if alone(e.p) { "is" } else { "gives" };
                let start = if alone(e.p) { String::new() } else { self.text.unfilled(&e) };
                format!("{} {verb} {NO_VALUE}{start}, where {}", self.text.shown(&e), self.takes(at, None))
            }
            Wrong::Before(r) => {
                let takes = self.step_takes(&n, &[r], false).0;
                match self.text.previous(&n) {
                    Ok(q) => format!("{takes}; {} {} {NO_VALUE}{}", self.text.shown(&q), if alone(q.p) { "is" } else { "gives" }, self.text.unfilled(&q)),
                    Err(_) => format!("{takes}; here it gets {NO_VALUE}"),
                }
            }
            Wrong::Reads => {
                if let Pipe::Var(Slot::Local(x, _) | Slot::Param(_, x, _)) = n.p
                    && let Some(t) = self.j.scopes.iter().find_map(|s| s.vars.get(x)).map(|(_, t)| *t)
                {
                    let t = self.ty(t);
                    return format!("{}; {}{}", self.takes(at, None), self.gives(&n, &t), self.text.start(&n));
                }
                let Some(q) = self.text.lacking(&n) else {
                    return format!("{}; {} reads one before it, and none is there{}", self.takes(at, None), self.text.shown(&n), self.text.start(&n));
                };
                let (f, args) = call(q.p).expect("a call");
                let s = self.sig(f);
                let left: Vec<Ty> = s.params.iter().chain(&s.last).skip(written(args).len()).map(|p| p.ty.clone()).collect();
                let at = self.text.place(&q).0;
                format!("{}; {}{}", self.takes(at, None), self.gives(&q, &Ty::function(&left, s.result.clone())), self.text.unfilled(&q))
            }
            Wrong::Gives(t) => format!("the body gives {}, where its definition before gives no value", self.ty(t)),
            Wrong::Body => format!("the body gives a function without a result{}, which is no value", self.text.unfilled(&n)),
            Wrong::Shown(p, t) => format!("the program writes its value {}: {} has no show: function values have no impls", stage(p), self.ty(t)),
            Wrong::Never(e) => format!("internal error: {e}: {}", stage(n.p)),
        }
    }

    /// `the program writes its value E`, `n` being what gives it.
    fn value_of(&self, n: &Node<'a>) -> String {
        match self.j.origin.session {
            true => "the session writes its value".into(),
            false => format!("the program writes its value {}{}", ast::show(n.p), self.text.unfilled(n)),
        }
    }

    /// The variable or the operand at `k` in `Judge::values` holds a function.
    fn held(&mut self, k: usize, all: &[Error]) -> String {
        let (i, t) = self.j.values[k];
        let (n, t) = (self.text.node(i), self.ty(t));
        let nth = self.j.values[..k].iter().filter(|(j, _)| *j == i).count();
        match n.p {
            Pipe::Bind(x, q, ..) if is_given(q) => match t.no_result() {
                true => format!("{} holds {NO_VALUE}", slot(x)),
                false => function_value(&format!("{} holds {t}", slot(x)), &t, &format!("a branch of case binds one where a function type is written for it, as in (TAG {}:TYPE)", slot(x))),
            },
            Pipe::Bind(x, ..) => {
                let gives = self.gives(&self.text.node(i + 1), &t);
                match t.no_result() {
                    true => format!("{gives}, where {} is bound", slot(x)),
                    false => function_value(&gives, &t, &format!("a variable holds one where a function type is written for it, as in {}:TYPE = ...", slot(x))),
                }
            }
            Pipe::Unpack(xs, q, w) => {
                let untyped = xs.iter().enumerate().filter(|(k, x)| matches!(x, Slot::Local(..)) && written_at(w, *k).is_none_or(Ty::is_hole));
                let at = untyped.map(|(k, _)| k).nth(nth).unwrap_or(0);
                self.position_held(at, xs, q, w, &t)
            }
            _ => {
                let (at, e) = self.text.place(&n);
                if let [.., (_, Pipe::Unpack(xs, q, w), _), (_, Pipe::Tuple(..), at)] = n.up[..] {
                    return self.position_held(at, xs, q, w, &t);
                }
                let parent = |n: &Node| n.up.last().map(|(i, ..)| *i);
                let want = all.iter().find_map(|e| match &e.fault {
                    Fault::Differ { have, .. } if node_at(e.at) != i && parent(&self.text.node(node_at(e.at))) == parent(&n) => Some(*have),
                    _ => None,
                });
                let want = want.map(|t| self.ty(t)).filter(|t| !matches!(t, Ty::Fn(..)));
                let takes = self.takes(at, want.as_ref());
                format!("{takes}; {}{}", self.gives(&e, &t), self.text.unfilled(&e))
            }
        }
    }

    fn position_held(&self, at: usize, xs: &[Slot], q: &Pipe, w: &ast::Written, t: &Ty) -> String {
        let (of, all) = if is_given(q) { ("the value".to_string(), "...".to_string()) } else { (stage(q), stage(q)) };
        let from = format!("position {at} of {of}");
        if t.no_result() {
            return format!("{from} gives {NO_VALUE}");
        }
        let names = xs.iter().enumerate().map(|(k, x)| match x {
            Slot::Local(n, _) if k == at => format!("{}:TYPE", n.written()),
            Slot::Local(n, _) => ast::typed_name(&n.written(), written_at(w, k)),
            _ => "_".into(),
        });
        let names = names.collect::<Vec<_>>().join(", ");
        function_value(&format!("{from} gives {t}"), t, &format!("a variable holds one where a function type is written for it, as in ({names}) = {all}"))
    }

    /// The parameter at the node `i`, read as a value, is a function of type `t`.
    fn called(&mut self, i: u32, t: T) -> String {
        let n = self.text.node(i);
        let (x, t) = (stage(n.p), self.ty(t));
        format!("{x} is {t} by its other uses, and with that type written it would be called here on the value before it: write {x}:{}", t.writable())
    }

    fn fault(&mut self, e: &Error) -> String {
        let (id, at, asks) = self.s.source(e.id);
        let n = self.text.node(node_at(at));
        match &e.fault {
            Fault::Uses { of, uses } => return self.uses(*of, uses),
            Fault::UntoldPlace { place } => {
                let (at, e) = self.text.place(&n);
                let who = match at {
                    Where::Param(f, _) => name(f),
                    Where::Given(f) => stage(f),
                    _ => "the place".into(),
                };
                let write = self.write_type(n.i, *place);
                return format!("nothing tells whether {who} takes a value or a function, and {} is read in another way for each: {write}", stage(e.p));
            }
            Fault::Later { of } => {
                let t = self.ty(*of);
                let gives = match asks {
                    Asks::Join { .. } => format!("{} gives {t}", stage(n.p)),
                    _ => self.gives(&n, &t),
                };
                return format!("{gives}, which only what follows tells: write the type before it");
            }
            Fault::Untold { given } => return self.untold(&n, asks, *given),
            Fault::Junctions { from, defs, .. } => {
                let mut by: Vec<String> = defs.iter().map(|d| self.roles.defs[self.roles.junctions[*d]].name.to_string()).collect();
                by.sort_unstable();
                return format!("{} gets {} by @junction {} alike: write the type it takes", self.step_name(&n), self.ty(*from), by.join(" and @junction "));
            }
            Fault::Converts { have, want, defs } => {
                let mut by: Vec<String> = defs.iter().map(|d| self.roles.defs[self.roles.converts[*d]].name.to_string()).collect();
                by.sort_unstable();
                return format!("@convert {} all make {} {}: keep one", by.join(", "), self.ty(*have), self.ty(*want));
            }
            Fault::Differ { .. } | Fault::NoConvert { .. } | Fault::NoJunction { .. } => {}
        }
        match asks {
            Asks::Join { from, readers, fills, out, .. } => {
                let last = self.s.asks(e.id);
                if let Asks::Equal { have: g, want } = last
                    && e.id != id
                {
                    let (have, to) = (self.ty(*g), self.ty(*want));
                    if want == fills {
                        return format!("{} is handed {have}, where its arguments read {to}: write the type of the value it is given", self.step_name(&n));
                    }
                    if want == out {
                        return match self.text.place(&n).0 {
                            Where::Step => format!("{} gives {have} here, where {to} is taken", self.step_name(&n)),
                            _ => self.goes(&n, last, last, *g, *want),
                        };
                    }
                }
                self.step(&n, *from, readers)
            }
            Asks::Equal { have, want } | Asks::Put { from: have, to: want } | Asks::Give { from: have, to: want, .. } => self.goes(&n, asks, self.s.asks(e.id), *have, *want),
            Asks::Read { .. } | Asks::Lacks { .. } => format!("internal error: {} has no reading", stage(n.p)),
        }
    }

    /// A value of type `have` does not go where `want` is taken, as `asks` says at `n`; `last` fails,
    /// for a value taken as a constant function what that gives.
    fn goes(&mut self, n: &Node<'a>, asks: &Asks, last: &Asks, have: T, want: T) -> String {
        let equal = matches!(asks, Asks::Equal { .. });
        match n.p {
            Pipe::Bind(x, q, _, w) => return self.bound(n, asks, x, (q, w), have, want),
            Pipe::Unpack(xs, q, w) => return self.unpacked(equal, xs, q, w, have, want),
            _ => {}
        }
        if equal && let Some(e) = self.called_as(n, have, want) {
            return e;
        }
        let (g, w) = (self.ty(have), self.ty(want));
        let (at, e) = self.text.place(n);
        if let Some(text) = self.arity(&e, &g, &w) {
            return text;
        }
        // The function a place takes, where what is written there is the body of one.
        let (inner, to) = match last {
            Asks::Equal { want, .. } | Asks::Put { to: want, .. } | Asks::Give { to: want, .. } => (matches!(last, Asks::Equal { .. }), self.ty(*want)),
            _ => (equal, w.clone()),
        };
        let whole = self.j.places.iter().rev().find(|(i, _)| *i == n.i).map(|(_, t)| *t).filter(|t| *t != want).map(|t| self.ty(t));
        match at {
            Where::Param(f, k) if equal && operator(f) && alike(sig(f)) => return self.operands(&e, f, k, &g, &w),
            Where::Branch => {
                let (a, b) = if e.up.last().is_some_and(|(.., k)| *k == 0) { (&g, &w) } else { (&w, &g) };
                return format!("the branches of case give {a} and {b}");
            }
            Where::Body => {
                let before = self.text.own(n.i).is_some_and(|o| o.def.result.is_some());
                let (g, w) = if before { (g, w) } else { (w, g) };
                let start = if matches!(g, Ty::Fn(..)) { self.text.unfilled(&e) } else { String::new() };
                return format!("the body gives {g}{start}, where {} {w}", if before { "its definition before gives" } else { "its calls take" });
            }
            Where::Bound(x) if is_given(e.p) => return format!("{} holds {w}; the value it is bound to is {g}", slot(x)),
            Where::Bound(x) if !matches!(w, Ty::Fn(..)) && whole.is_none() => return self.holds(x, &e, have, want),
            _ => {}
        }
        let taken = match at {
            Where::Param(f, _) if operator(f) && !matches!(g, Ty::Fn(..)) => &to,
            _ => whole.as_ref().unwrap_or(&w),
        };
        let takes = self.takes(at, Some(taken));
        if let (Where::Names(xs, w), Asks::Put { .. } | Asks::Give { .. }) = (at, asks) {
            return self.unpacked(true, xs, e.p, w, have, want);
        }
        let given = match &whole {
            Some(Ty::Fn(ps, _)) if matches!(g, Ty::Fn(..)) => format!("on the {} it is given, ", ps[0]),
            _ => String::new(),
        };
        let not = match (at, &to) {
            (Where::Param(f, _), _) if operator(f) => String::new(),
            (_, Ty::Foreign(_, ts)) if ts.is_empty() && (!given.is_empty() || !matches!(g, Ty::Fn(..))) => format!(", not {}", what(&to)),
            _ => String::new(),
        };
        let start = if matches!(g, Ty::Fn(..)) && !matches!(taken, Ty::Fn(..)) { self.text.unfilled(&e) } else { String::new() };
        let declared = |f: &Fun| self.j.own_at(f).is_none();
        let write = self.holds_itself(n.i, have, want).or_else(|| self.hint(&e, &g, &to)).or_else(|| self.write_function(at, &e, &g, taken)).or_else(|| match (self.untyped(e.i, e.p), &g, taken) {
            (Some(x), Ty::Fn(..), w) if !matches!(w, Ty::Fn(..)) && self.text.calls(x, None).contains(&1) => Some(self.as_step(x)),
            (Some(x), Ty::Fn(ps, _), Ty::Fn(qs, _)) if ps.len() != qs.len() => Some(format!(": write {}:TYPE", slot(x))),
            _ => None,
        }).or_else(|| match at {
            Where::Param(f, _) if inner && !to.has_vars() && declared(f) => Some(format!(": write a value of type {to}")),
            _ => None,
        });
        format!("{takes}; {given}{}{not}{start}{}", self.gives(&e, &g), write.unwrap_or_default())
    }

    /// How to write the type of the variable of type `g` that goes where a type that holds its own is
    /// taken, or the other way round.
    fn holds_itself(&mut self, i: u32, have: T, want: T) -> Option<String> {
        let (g, w) = (self.ty(have), self.ty(want));
        let of = match (&g, &w) {
            (Ty::Var(_), _) if holds(&w, &g) => have,
            (_, Ty::Var(_)) if holds(&g, &w) => want,
            _ => return None,
        };
        Some(format!(", and no type holds itself: {}", self.write_type(i, of)))
    }

    /// The operand `k` of the operator `f`, which takes two of one type, is a `g` and the other a `w`.
    fn operands(&mut self, e: &Node<'a>, f: &'a Fun, k: usize, g: &Ty, w: &Ty) -> String {
        let other = self.text.beside(e, 1 - k).expect("the other operand");
        let (a, b, x, y) = if k == 0 { (e, &other, g, w) } else { (&other, e, w, g) };
        for (e, g, w) in [(a, x, y), (b, y, x)] {
            if matches!(g, Ty::Fn(..)) && !matches!(w, Ty::Fn(..)) {
                return format!("{}; {}{}", self.takes(Where::Param(f, k), Some(w)), self.gives(e, g), self.text.unfilled(e));
            }
        }
        let hint = self.hint(a, x, y).or_else(|| self.hint(b, y, x)).unwrap_or_default();
        let shown = show_expr(e.up.last().expect("the call").1, 0);
        let eq = core(Core::Eq);
        match self.sig(f).wheres.iter().any(|(_, t)| eq.as_ref() == Some(t)) {
            true => format!("{shown} compares {x} and {y}{hint}"),
            false => format!("{shown} has operands of two types: {x} and {y}{hint}"),
        }
    }

    /// `x`, which holds a `want`, is bound to what `e` gives, a `have`.
    fn holds(&mut self, x: &Slot, e: &Node<'a>, have: T, want: T) -> String {
        let (g, w) = (&self.ty(have), &self.ty(want));
        let hint = self.holds_itself(e.i, have, want).or_else(|| self.hint(e, g, w)).unwrap_or_default();
        format!("{}: {}{hint}", holds_other(&slot(x), w, g), self.gives(e, g))
    }

    /// The binding `n` of `x` to `q` asks for what cannot be.
    fn bound(&mut self, n: &Node<'a>, asks: &Asks, x: &'a Slot, (q, written): (&'a Pipe, &ast::Written), have: T, want: T) -> String {
        let (g, w) = (self.ty(have), self.ty(want));
        let typed = written.as_ref().is_some_and(|w| !w.is_hole()) || matches!(x, Slot::Local(_, Holds::Fn(..)));
        match asks {
            _ if is_given(q) => format!("{} holds {w}; the value it is bound to is {g}", slot(x)),
            Asks::Equal { .. } if typed => holds_other(&slot(x), &w, &g),
            _ => self.holds(x, &self.text.node(n.i + 1), have, want),
        }
    }

    /// So does `(a, b) = q`.
    fn unpacked(&mut self, equal: bool, xs: &'a [Slot], q: &'a Pipe, w: &ast::Written, have: T, want: T) -> String {
        let of = if is_given(q) { "the value".to_string() } else { stage(q) };
        let (g, t) = (self.ty(have), self.ty(want));
        let names = shown_names(xs, w);
        match (&g, &t) {
            (Ty::Tuple(gs), Ty::Tuple(ts)) if equal && gs.len() == ts.len() && ts.len() == xs.len() => {
                let k = gs.iter().zip(ts.iter()).position(|(g, t)| !unifiable(g, t)).unwrap_or(0);
                format!("{} holds {}; position {k} of {of} gives {}", slot(&xs[k]), ts[k], gs[k])
            }
            (Ty::Tuple(gs), Ty::Tuple(ts)) if equal && ts.len() == xs.len() => {
                format!("{names} = {of} binds {} names, but {of} is {g}, which has {} positions", xs.len(), gs.len())
            }
            (_, Ty::Tuple(ts)) if equal && ts.len() == xs.len() => {
                format!("{names} = ... takes a tuple, as in {names} = (1, t), a variable that holds one or a call of a function that gives one; {of} is {g}")
            }
            _ => {
                let here = |x: &Slot| matches!(x, Slot::Local(n, _) if self.j.scopes.iter().any(|s| s.vars.get(n).is_some_and(|(_, t)| *t == want)));
                let k = xs.iter().position(here).unwrap_or(0);
                let holds = holds_other(&slot(&xs[k]), &t, &g);
                if equal { holds } else { format!("{holds}: position {k} of {of} gives {g}") }
            }
        }
    }

    /// The function variable or parameter called at `n`, of type `have`, is not the function `want`.
    fn called_as(&mut self, n: &Node<'a>, have: T, want: T) -> Option<String> {
        let (f, args) = match n.p {
            Pipe::Var(_) => (n.p, 1),
            Pipe::Apply(a) if let Head::Value(f, args) = &a.head => (f, args.len().max(1)),
            _ => return None,
        };
        let Pipe::Var(x @ (Slot::Local(m, _) | Slot::Param(_, m, _))) = f else { return None };
        let its = self.j.scopes.iter().any(|s| s.vars.get(m).is_some_and(|(_, t)| *t == have));
        if !its || !self.s.types.is_function_made(want) {
            return None;
        }
        let (f, t, w) = (stage(f), self.ty(have), self.ty(want));
        let all = t.params_of().0.len();
        Some(match all {
            _ if all == 0 || all == args => format!("{f} is {t}, and here it is called as {w}"),
            _ if self.text.calls(x, Some(n.p)).contains(&all) => format!("{f} is called with {} and with {args}: write {f}:TYPE", arguments(all)),
            _ => format!("{f} is called with {} here and goes where {t} is taken: write {f}:TYPE", arguments(args)),
        })
    }

    /// The parameter without a type `e` is called with another number of arguments than the function
    /// `w` taken there has.
    fn arity(&mut self, e: &Node<'a>, g: &Ty, w: &Ty) -> Option<String> {
        let (Pipe::Var(x), Ty::Fn(ps, _), Ty::Fn(ws, _)) = (e.p, g, w) else { return None };
        if self.untyped(e.i, e.p).is_none() || ps.len() == ws.len() || !self.text.calls(x, None).contains(&ps.len()) {
            return None;
        }
        let f = stage(e.p);
        Some(format!("{f} is called with {} and goes where {w} is taken: write {f}:TYPE", arguments(ps.len())))
    }

    /// What the step `n` takes and its signature; in the type variables of its value where that has any,
    /// `open`.
    fn step_takes(&mut self, n: &Node<'a>, readers: &[Reader], open: bool) -> (String, String) {
        let name = self.step_name(n);
        let ts: Vec<Ty> = readers.iter().map(|r| self.ty(r.takes)).collect();
        if let ([t], Some((f, args))) = (&ts[..], call(n.p).filter(|(f, _)| !operator(f))) {
            let s = self.sig(f);
            let left: Vec<&Param> = s.params.iter().chain(&s.last).skip(written(args).len()).collect();
            let shown = |p: &Param, t: &Ty| if open && p.ty.has_vars() { Param { ty: t.clone(), ..p.clone() } } else { param_at(p, t) }.to_string();
            let takes = match (&left[..], t) {
                ([p], t) => shown(p, t),
                (ps, Ty::Tuple(ts)) if ps.len() == ts.len() => format!("({})", ps.iter().zip(ts.iter()).map(|(p, t)| shown(p, t)).collect::<Vec<_>>().join(", ")),
                _ => t.to_string(),
            };
            return (format!("{name} takes {takes}"), format!(": {s}"));
        }
        if ts.iter().all(|t| *t == ts[0]) {
            return (format!("{name} takes {}", ts[0]), String::new());
        }
        let whose = self.text.readers(n);
        let each = whose.iter().zip(&ts).map(|(q, t)| format!("{} takes {t}", self.step_name(q))).collect();
        (format!("in {name}: {}", listed(each, ", ")), String::new())
    }

    /// The step `n` is given a value of type `from` that no junction hands it.
    fn step(&mut self, n: &Node<'a>, from: T, readers: &[Reader]) -> String {
        // An unknown value is of the type its step takes.
        let from = match (readers, self.ty(from)) {
            ([r], Ty::Var(_)) if self.holds_itself(n.i, from, r.takes).is_none() => r.takes,
            _ => from,
        };
        let g = self.ty(from);
        let (takes, sig) = self.step_takes(n, readers, g.has_vars());
        let itself = readers.iter().find_map(|r| self.holds_itself(n.i, from, r.takes));
        if matches!(g, Ty::Fn(..))
            && let Ok(q) = self.text.previous(n)
        {
            return format!("{takes}; {}{}{}", self.gives(&q, &g), self.text.unfilled(&q), itself.unwrap_or_default());
        }
        if let Some(itself) = itself {
            return format!("{takes}; here it gets {}{itself}", what(&g));
        }
        let as_is = readers.iter().all(|r| fits(&g, &self.w.ty(r.takes)));
        let none = match !g.no_result() && (self.roles.junctions.is_empty() || as_is) {
            true => " (no @junction here hands it the value it reads)",
            false => "",
        };
        let step = self.untyped(n.i, n.p).filter(|x| self.text.read(x)).map_or_else(String::new, |x| self.as_step(x));
        format!("{takes}; here it gets {}{sig}{none}{step}", what(&g))
    }

    /// What lacks several parameters goes where a function of one is taken, and nothing tells what that
    /// is `given`.
    fn untold(&mut self, n: &Node<'a>, asks: &Asks, given: T) -> String {
        let (all, to) = match asks {
            Asks::Lacks { lacks, to, .. } => (self.s.types.parts(*lacks).to_vec(), *to),
            Asks::Give { from, to, .. } | Asks::Put { from, to } => (self.s.types.function(*from).map_or_else(Vec::new, |(ps, _)| ps.to_vec()), *to),
            _ => (Vec::new(), given),
        };
        let (at, e) = self.text.place(n);
        let to = self.ty(to);
        let all: Vec<Ty> = all.into_iter().map(|t| self.ty(t)).collect();
        let (takes, write) = (self.takes(at, Some(&to)), self.write_type(n.i, given));
        let one = all.first().cloned().unwrap_or(Ty::Nothing);
        format!("{takes}; {} lacks {} parameters, and nothing tells whether it is given {} or {one}: {write}", stage(e.p), all.len(), Ty::Tuple(all.iter().cloned().collect()))
    }

    /// The type `of` is told differently by `uses`.
    fn uses(&mut self, of: T, uses: &[(Id, T)]) -> String {
        // It may be one of the types told by now, so the variable is the one that the uses name.
        let side = |id: &Id| match self.s.asks(*id) {
            Asks::Put { from, to } | Asks::Give { from, to, .. } => vec![*from, *to],
            Asks::Join { from, .. } => vec![*from],
            _ => Vec::new(),
        };
        let named: Vec<T> = [of].into_iter().chain(uses.iter().flat_map(|(id, _)| side(id))).collect();
        let name = self.names().into_iter().find(|(.., t)| named.contains(t)).map(|(n, ..)| n).or_else(|| self.holder(of).map(|(n, _)| n)).map(|n| n.written().to_string());
        let mut at: Vec<(At, u32, Id, T)> = uses.iter().map(|(id, t)| (self.s.source(*id).1, *id, *t)).map(|(at, id, t)| (at, node_at(at), id, t)).collect();
        at.sort_unstable_by_key(|(at, _, id, _)| (*at, *id));
        let ts: Vec<Ty> = at.iter().map(|(.., t)| self.ty(*t)).collect();
        let mut places = Vec::with_capacity(at.len());
        for ((_, i, id, _), t) in at.iter().zip(&ts) {
            let (n, (.., asks)) = (self.text.node(*i), self.s.source(*id));
            places.push(match (asks, n.p) {
                (Asks::Join { readers, .. }, _) if let [_] = readers[..] => self.step_takes(&n, readers, false).0,
                (Asks::Join { readers, .. }, _) => {
                    let whose = self.text.readers(&n);
                    let k = readers.iter().position(|r| self.ty(r.takes) == *t).unwrap_or(0);
                    format!("{} takes {t}", whose.get(k).map_or_else(|| self.step_name(&n), |q| self.step_name(q)))
                }
                (_, Pipe::Bind(x, ..)) => format!("{} holds {t}", slot(x)),
                _ => self.takes(self.text.place(&n).0, Some(t)),
            });
        }
        if let (Some(n), true) = (&name, at.iter().all(|(_, i, ..)| matches!(self.text.node(*i).p, Pipe::Bind(..) | Pipe::Unpack(..)))) {
            return format!("{n} is bound to {}: write {n}:TYPE where it is bound first", listed(ts.iter().map(Ty::to_string).collect(), " and to "));
        }
        if name.is_none()
            && let Some((n, ..)) = self.names().into_iter().find(|(.., t)| self.s.types.mentions(*t, of))
        {
            let n = n.written();
            return format!("the type of {n} is told in two ways: {}: write {n}:TYPE", listed(places, " and "));
        }
        let write = match &name {
            Some(n) if ts.iter().any(|t| ts.iter().all(|u| fits(t, u))) => format!(": write {n}:TYPE"),
            _ => String::new(),
        };
        format!("{} goes where {}{write}", name.unwrap_or_else(|| "a value".into()), listed(places, " and where "))
    }

    // Implementations.

    /// The first implementation that what is read needs and there is none of.
    pub(super) fn unmet(&mut self) -> Option<String> {
        let mut open = None;
        for k in 0..self.j.own.len().max(1) {
            let at = (0..self.j.needs.len()).filter(|n| self.j.needs[*n].0 == k);
            for (mut ob, n) in self.j.obligations(self.s, k).into_iter().zip(at) {
                if missing(&ob).is_ok() {
                    continue;
                }
                let (i, who) = self.who(n);
                ob.who = crate::sema::infer::Who::Text(who.into());
                let e = missing(&ob).err()?;
                let e = match i.and_then(|i| self.part_has(i, &ob)) {
                    Some(hint) => format!("{}{hint}", e.split(": write ").next().unwrap_or_default()),
                    None => e,
                };
                let e = self.j.own.get(k).map_or(e.clone(), |o| format!("{}: {e}", o.def.what));
                // A known type without an implementation says more than one nothing tells.
                if !ob.args.iter().any(|t| matches!(t, Ty::Var(_))) {
                    return Some(e);
                }
                open.get_or_insert(e);
            }
        }
        open
    }

    /// The call whose need is at `n` in `Judge::needs`, and how messages name it.
    fn who(&self, n: usize) -> (Option<u32>, String) {
        let (_, cell, need) = &self.j.needs[n];
        let Some(cell) = cell else {
            return (None, self.text.value().map_or_else(String::new, |n| self.value_of(&n)));
        };
        let full = |f: &Full| crate::parse::names::shown(f.module, f.name);
        let named = match need {
            Need::Trait(_, _, f) | Need::Compare(_, f) => full(f),
            Need::Def(c, _) => c.def.shown(),
            Need::Own(k) => full(&self.j.own[*k].full),
            Need::Role(d, _) => d.shown(),
        };
        let its = |p: &Pipe| call(p).is_some_and(|(_, args)| std::ptr::eq(&args.cell, *cell));
        let Some(i) = self.text.search(&mut |p| its(p)) else { return (None, named) };
        let p = self.text.node(i).p;
        let (f, args) = call(p).expect("a call");
        let each = match f {
            f if operator(f) => return (Some(i), show_expr(p, 0)),
            Fun::Builtin(b) if let Some(each) = b.sig.each() => b.sig.wheres.iter().filter(|(k, _)| *k == each).count(),
            _ => return (Some(i), named),
        };
        // Those for the arguments that each have a type of their own come last, in their order.
        let s = sig(f);
        let before = self.j.needs[..n].iter().filter(|(_, c, _)| c.is_some_and(|c| std::ptr::eq(c, *cell))).count();
        let Some(k) = before.checked_sub(s.wheres.len() - each) else { return (Some(i), named) };
        let of = written(args).get(k / each + s.params.len() - 1).map_or_else(|| "the previous step's output".into(), stage);
        (Some(i), format!("{named} writes {of}"))
    }

    /// Where the operands of the operator at `i` are of a type that has not what it needs, `ob`, and the
    /// one type in that has.
    fn part_has(&mut self, i: u32, ob: &Ob) -> Option<String> {
        let n = self.text.node(i);
        call(n.p).filter(|(f, _)| operator(f) && alike(sig(f)))?;
        let tr = match &ob.want {
            Want::Trait(t) => t.clone(),
            Want::Compare => core(Core::Eq)?,
            Want::Def(w) => w.get().first()?.1.clone(),
        };
        let t = ob.args.first()?;
        let x = match t {
            Ty::Foreign(_, ts) if ts.len() == 1 => &ts[0],
            Ty::Sum(s) | Ty::Rec(s) if s.args.len() == 1 => &s.args[0],
            _ => return None,
        };
        if find(&tr, t).is_some() || find(&tr, x).is_none() {
            return None;
        }
        let hint = self.hint(&self.text.part(&n, 0)?, t, x).unwrap_or_default();
        Some(format!(", and {x} has{hint}"))
    }
}
