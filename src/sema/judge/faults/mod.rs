//! What an error of the judgement says, made from the constraint that cannot hold and the place it
//! was asked for, only where there is one. It names a place, what is there and how to write it:
//!
//! - a value at a place: `inc takes n:num; "a" gives text, not a num`;
//! - the value before a step: `inc takes n:num; here it gets a text`;
//! - no value: `print gives no value, where inc takes n:num`;
//! - a type its uses tell in two ways: `x goes where ... and where ...: write x:TYPE`.
//!
//! Here what is wrong is found and the forms of no value and of types not told are written.
//!
//! - `goes.rs`: a value that does not go to its place; `step.rs`: one no junction hands to a step.
//! - `held.rs`: a function where a value is held or read; `needs.rs`: implementations there are none of.
//! - `words.rs`: the parts of them all.

mod goes;
mod held;
mod needs;
mod step;
mod words;

use super::end::Scope as Roles;
use super::marks::{cases, changes, sig};
use super::step::open_field;
use super::text::{Node, Where, Text, call, operator, slot};
use super::*;
use words::{listed, name, what, with_x};
use crate::sema::ast::{self, ATOM, is_given, no_value_of, show_expr, shown_names, stage, written_at};
use crate::sema::elab::{holds_other, suffixed};
use crate::sema::solve::{Error, Fault, Kind as Asks, Outcome, Written, fits, unifiable};
use crate::error::CheckError;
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
    /// The name of this `@inline` function where a function is taken.
    /// Where the function of the type is taken, if one is.
    Macro(crate::sym::Sym, Option<T>),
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

/// What is found wrong, first where several are at one place.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Found {
    Wrong(usize),
    /// An operand is a function.
    Operand(usize),
    Fault(usize),
    /// A variable holds a function.
    Bound(usize),
    /// The body gives a function without a result.
    Body,
}

const NO_VALUE: &str = "a function without a result, which is no value";

/// Nothing tells the type `t` of the value that `p` gives and that `who` says is written.
pub(crate) fn untold_value(who: &str, t: &Ty, p: &Pipe) -> String {
    let of = match t {
        Ty::Var(_) => "nothing tells its type".into(),
        t => format!("nothing tells its type {t} in full"),
    };
    format!("{who}, and {of}: write it, as in x:TYPE = {}", stage(p))
}

pub(super) struct Faults<'t, 'a> {
    j: &'t Judge<'a>,
    text: Text<'t, 'a>,
    s: &'t Solver,
    roles: &'t Roles,
    w: Written<'t>,
    pub(super) undecided: Option<Undecided>,
    pub(super) by_text: Option<ByText>,
    pub(super) failed: Option<u32>,
}

/// What `Faults::first` said nothing tells how it is read: its constraint, the type of its place and what is
/// said instead where that is a function's whichever way it is read.
pub(super) struct Undecided {
    pub(super) id: Id,
    pub(super) place: T,
    pub(super) said: String,
}

/// The parameters whose types only what is written in an argument told (`Faults::by_text`).
pub(super) struct ByText {
    /// What the error starts with: the function it is in, or nothing.
    start: String,
    /// The argument as written, and where.
    argument: String,
    pub(super) at: Option<crate::parse::source::Written>,
    /// The function of the group it is in.
    body: usize,
    /// Each with its function.
    pub(super) found: Vec<(usize, usize)>,
    /// The one the error names: of the function the argument is in if it has any, the first the reading
    /// waits on itself, else the first.
    pub(super) named: (usize, usize),
}

impl ByText {
    /// The error that asks for the type of the parameter `n` of the function `k` of `own`.
    pub(super) fn said(&self, own: &[super::Own], (k, n): (usize, usize)) -> String {
        let d = own[k].def;
        let of = if k == self.body { String::new() } else { format!(" in {}", d.what) };
        format!("{}nothing outside {} tells the type of {2}, which says how it is read: write {2}:TYPE{of}", self.start, self.argument, d.names[n])
    }
}

impl<'t, 'a> Faults<'t, 'a> {
    pub(super) fn new(j: &'t Judge<'a>, s: &'t Solver, roles: &'t Roles) -> Faults<'t, 'a> {
        let mut w = s.written(0);
        j.elements.iter().for_each(|(e, first)| w.write_as(*e, *first));
        Faults { j, text: Text::of(j), s, roles, w, undecided: None, by_text: None, failed: None }
    }

    /// The message of the first of what is wrong in the text, `all` found by the solver, with the
    /// function it is in.
    pub(super) fn first(&mut self, all: &[Error]) -> Option<CheckError> {
        let function = |t: T| matches!(self.s.types.head(t), Some(Con::Fn));
        let nothing = |t: T| self.s.types.function(t).is_some_and(|(_, r)| matches!(self.s.types.head(r), Some(Con::Nothing)));
        let j = self.j;
        let mut found: Vec<(At, Found)> = Vec::new();
        found.extend(j.wrong.iter().enumerate().map(|(k, (i, w))| (if matches!(w, Wrong::Before(_)) { at(*i) } else { j.after(*i) }, Found::Wrong(k))));
        let held = j.values.iter().enumerate().filter(|(_, (_, t))| function(*t));
        found.extend(held.map(|(k, (i, _))| (j.after(*i), k, *i)).min().map(|(at, k, i)| {
            let bound = matches!(self.text.node(i).p, Pipe::Bind(..) | Pipe::Unpack(..));
            (at, if bound { Found::Bound(k) } else { Found::Operand(k) })
        }));
        found.extend(all.iter().enumerate().map(|(k, e)| (e.at, Found::Fault(k))));
        found.extend(j.own.iter().enumerate().filter(|(_, o)| nothing(o.result)).map(|(k, _)| (j.after(j.texts[k].0), Found::Body)));
        let (at, what) = found.into_iter().min()?;
        let i = node_at(at);
        self.failed = Some(i);
        let e = match what {
            Found::Wrong(k) => self.wrong(i, j.wrong[k].1).into(),
            Found::Operand(k) | Found::Bound(k) => self.held(k, all),
            Found::Fault(k) => self.fault(&all[k]),
            Found::Body => self.wrong(i, Wrong::Body).into(),
        };
        let whole = |e: String| match self.text.own(i) {
            Some(o) => format!("{}: {e}", o.def.what),
            None => e,
        };
        if let Some(u) = &mut self.undecided {
            u.said = whole(std::mem::take(&mut u.said));
        }
        self.by_text = self.by_text(i, whole(String::new()));
        let n = self.text.node(i);
        // Which function a name is, is said at the name.
        let picks = matches!(what, Found::Fault(k) if matches!(all[k].fault, Fault::NoneFits | Fault::UntoldName));
        let name = picks.then(|| n.p.at().and_then(|w| w.group_part(&[0]))).flatten();
        let at = name.as_ref().or(n.p.at()).or_else(|| n.up.iter().rev().find_map(|(_, p, _)| p.at()));
        Some(e.map(whole).at(at))
    }

    /// Where the node `i` is in an argument read as the text says, as only what is written there told the types
    /// of some parameters: so of each, and which it is.
    fn by_text(&self, i: u32, start: String) -> Option<ByText> {
        let (j, types) = (self.j, &self.s.types);
        let read = |id: &Id| matches!(self.s.outcome(*id), Outcome::Read(Reading::Written));
        let (id, l) = j.later.iter().filter(|(id, l)| read(id) && (l.i..j.mark(l.i).end).contains(&i)).max_by_key(|(_, l)| l.i)?;
        let Asks::Read { on: waits, .. } = self.s.asks(*id) else { return None };
        let on = |t: &T| waits.iter().any(|o| types.root(*o) == types.root(*t));
        let itself = |t: T| waits.contains(&t) || types.function(t).is_some_and(|(ps, _)| ps.iter().any(|p| waits.contains(p)));
        let mut found = Vec::new();
        for (k, o) in j.own.iter().enumerate() {
            let open = o.def.written.iter().zip(o.types()).enumerate().filter(|(_, (w, _))| w.as_ref().is_none_or(Ty::has_vars));
            let hung = open.filter(|(_, (_, t))| types.function(*t).is_some_and(|(ps, _)| ps.iter().any(|p| types.head(*p).is_some() && (on(t) || on(p)))));
            found.extend(hung.map(|(n, (_, t))| (k, n, itself(t))));
        }
        let named = found.iter().enumerate().min_by_key(|(at, f)| (f.0 != l.body, !f.2, *at)).map(|(_, f)| (f.0, f.1))?;
        let arg = self.text.place(&self.text.node(l.i)).1;
        let (argument, at) = (stage(arg.p), needs::place_of(&arg).cloned());
        Some(ByText { start, argument, at, body: l.body, named, found: found.into_iter().map(|(k, n, _)| (k, n)).collect() })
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
                let found = self.text.lacking(&n).and_then(|q| Some((self.left(&q)?, q)));
                let Some((t, q)) = found else {
                    return format!("{}; {} reads one before it, and none is there{}", self.takes(at, None), self.text.shown(&n), self.text.start(&n));
                };
                let at = self.text.place(&q).0;
                format!("{}; {}{}", self.takes(at, None), self.gives(&q, &t), self.text.unfilled(&q))
            }
            Wrong::Macro(m, t) => {
                let place = match at {
                    Where::Step | Where::Body if t.is_none() => "it is written alone with no previous step's output".into(),
                    at => {
                        // What a call has found for a parameter says no more of a macro.
                        let t = t.filter(|_| !matches!(at, Where::Param(..))).map(|t| self.ty(t));
                        let sig = match at {
                            Where::Param(f, _) if !operator(f) => format!(": {}", self.sig(f)),
                            _ => String::new(),
                        };
                        format!("{}{sig}", self.takes(at, t.as_ref()))
                    }
                };
                crate::sema::elab::macro_value(&m, &place)
            }
            Wrong::Gives(t) => format!("the body gives {}, where its definition {} gives no value", self.ty(t), crate::sema::elab::defined_at(self.text.own(i).and_then(|o| o.def.before))),
            Wrong::Body => format!("the body gives a function without a result{}, which is no value", self.text.unfilled(&n)),
            Wrong::Shown(p, t) => {
                let t = self.ty(t);
                self.unshown(&Node { p, ..n }, &t)
            }
            Wrong::Never(e) => format!("internal error: {e}: {}", stage(n.p)),
        }
    }

    /// The function of the parameters that the call or the function variable at `n` lacks.
    fn left(&mut self, n: &Node<'a>) -> Option<Ty> {
        let (f, args) = match (n.p, call(n.p)) {
            (_, Some((f, args))) => {
                let s = self.sig(f);
                let left: Vec<Ty> = self.lacked(&s, f, args).into_iter().map(|p| p.ty.clone()).collect();
                return Some(Ty::function(&left, s.result.clone()));
            }
            (Pipe::Apply(x, args), _) => (x, args.len()),
            (Pipe::Var(x, _), _) => (x, 0),
            _ => return None,
        };
        let (Slot::Local(x, _) | Slot::Param(_, x, _)) = f else { return None };
        let (_, t) = *self.j.scopes.iter().find_map(|s| s.vars.get(x))?;
        let t = self.ty(t);
        let (ps, r) = t.params_of();
        Some(Ty::function(ps.get(args..)?, r.clone()))
    }

    /// `the program writes its value E`, `n` being what gives it.
    fn value_of(&self, n: &Node<'a>) -> String {
        match self.j.origin.session {
            true => "the session writes its value".into(),
            false => format!("the program writes its value {}{}", ast::show(n.p), self.text.unfilled(n)),
        }
    }

    /// The value the program writes is the function of type `t` that `n` gives.
    fn unshown(&self, n: &Node<'a>, t: &Ty) -> String {
        let who = if self.j.origin.session { "session" } else { "program" };
        let no_show = if t.no_result() { "" } else { ": function values have no show" };
        format!("the {who} writes its value, and {}{}{no_show}", self.gives(n, t), self.text.unfilled(n))
    }

    /// Nothing tells the type `t` of the value of the program, which `n` gives.
    fn untold_value(&mut self, n: &Node<'a>, t: T) -> String {
        untold_value(&self.value_of(n), &self.ty(t), n.p)
    }

    /// The value of the program that nothing can write, as no source declares how.
    pub(super) fn unwritten(&self) -> Option<String> {
        let who = self.value_of(&self.text.value()?);
        crate::types::traits::core_for(Core::Show, &who).err()
    }

    /// The variable that the step `n` calls.
    fn variable(&self, n: &Node<'a>) -> Option<&'a Slot> {
        match n.p {
            Pipe::Var(x, _) => Some(x),
            Pipe::Apply(x, _) => Some(x),
            _ => None,
        }
    }

    /// The names of the definitions at `defs` in `of`, those of one name with their modules.
    fn role_names(&self, defs: &[usize], of: &[usize]) -> Vec<String> {
        let all: Vec<_> = defs.iter().map(|d| &self.roles.defs[of[*d]]).collect();
        let same = |d: &Def, m: crate::Sym| all.iter().any(|e| e.name == d.name && e.module == m);
        let full = |d: &Def| crate::parse::names::with(|s| s.shown_full_role(d.full(), |m| same(d, m)));
        let named = |d: &Def| if all.iter().filter(|e| e.name == d.name).count() > 1 { full(d) } else { d.name.to_string() };
        let mut by: Vec<String> = all.iter().map(|d| named(d)).collect();
        by.sort_unstable();
        by
    }

    fn fault(&mut self, e: &Error) -> CheckError {
        let (id, when, asks) = self.s.source(e.id);
        let n = self.text.node(node_at(when));
        let fed = self.fed(&n, when, asks);
        match &e.fault {
            Fault::Uses { of, uses } => return self.uses(*of, uses).into(),
            Fault::UntoldPlace { place } => {
                let (at, e) = self.text.place(&n);
                let who = match at {
                    Where::Param(f, _) => name(f),
                    Where::Given(f) => text::slot(f),
                    _ => "the place".into(),
                };
                let own = match at {
                    Where::Param(f, k) => self.j.own.at(f).and_then(|o| Some((o, self.sig(f).param(k)?.name.to_string()))),
                    _ => None,
                };
                let write = match (own, at) {
                    (Some((o, x)), _) if self.text.own(n.i).is_some_and(|d| std::ptr::eq(d, &self.j.own[o])) => format!("write {x}:TYPE"),
                    (Some((o, x)), _) => format!("write {x}:TYPE in {}", self.j.own[o].def.what),
                    (None, Where::Given(x)) => format!("write {}:TYPE", text::slot(x)),
                    _ => self.write_type(n.i, *place),
                };
                let e = stage(e.p);
                let said = format!("{who} takes a function, and nothing tells whether {e} is that function or what it gives: {write}");
                self.undecided = Some(Undecided { id, place: *place, said });
                return format!("nothing tells whether {who} takes a value or a function, and {e} is read in another way for each: {write}").into();
            }
            Fault::Later { of } => {
                let t = self.ty(*of);
                let gives = match asks {
                    _ if fed.is_some() => format!("{} gives {t}", stage(n.p)),
                    _ => self.gives(&n, &t),
                };
                let write = match self.variable(&n) {
                    Some(x) => format!("write {}:TYPE", slot(x)),
                    None => "write the type of the parameter or variable that tells it, as in x:TYPE".into(),
                };
                return format!("{gives}, which only what follows tells: {write}").into();
            }
            Fault::UntoldField { of, none } => {
                let f = call(n.p).and_then(|(f, _)| open_field(f)).expect("a field of several types");
                let why = if *none { "none of them fits the uses of it here" } else { "nothing tells which it is here" };
                return format!("{}, and {why}: {} or {}", f.said(), self.write_type(n.i, *of), f.typed()).into();
            }
            Fault::Untold { given } => return self.untold(&n, asks, fed, *given).into(),
            Fault::Junctions { from, defs, .. } => {
                let by = self.role_names(defs, &self.roles.junctions);
                let from = self.ty(*from);
                let whole = defs.iter().any(|d| crate::sema::roles::applies(&self.roles.defs[self.roles.junctions[*d]]));
                let write = match call(n.p) {
                    Some(_) if whole && ast::is_change(n.p) => format!("write f:{0} = {1}, then (f X), X the whole {from}", Ty::func(from.clone(), from.clone()), show_expr(n.p, ATOM)),
                    Some((f, _)) if whole && !operator(f) => format!("write {}, X the whole {from}", with_x(n.p)),
                    _ => "write the type it takes".into(),
                };
                return format!("{} gets {from} by @junction {} alike: {write}", self.step_name(&n), by.join(" and @junction ")).into();
            }
            Fault::Converts { have, want, defs } => {
                let by = self.role_names(defs, &self.roles.converts);
                let taken = match (&fed, self.text.place(&n).0) {
                    (Some(_), _) => call(n.p).map(|(f, _)| f),
                    (_, Where::Param(f, _)) => Some(f),
                    _ => None,
                };
                if self.s.types.among(*want).is_some()
                    && let Some(f) = taken.and_then(open_field)
                {
                    return format!("{}, and @convert {} each turn {} into one: write {}", f.said(), by.join(" and "), self.ty(*have), f.typed()).into();
                }
                return format!("@convert {} each turn {} into {}: keep one", by.join(" and "), self.ty(*have), self.ty(*want)).into();
            }
            Fault::NoneFits | Fault::UntoldName => {
                let Asks::Pick(p) = asks else { return format!("internal error: {} chooses no function", stage(n.p)).into() };
                return self.pick(&n, p, e.fault == Fault::NoneFits).into();
            }
            Fault::Differ { .. } | Fault::NoConvert { .. } | Fault::NoJunction { .. } => {}
        }
        match asks {
            Asks::Join { fills, out, .. } => {
                let last = self.s.asks(e.id);
                if let Asks::Equal { have: g, want } = last
                    && e.id != id
                {
                    let (have, to) = (self.ty(*g), self.ty(*want));
                    if want == fills {
                        return format!("{} is handed {have}, where its arguments read {to}: write the type of the value it is given", self.step_name(&n)).into();
                    }
                    if want == out {
                        return match self.text.place(&n).0 {
                            Where::Step => format!("{} gives {have} here, where {to} is taken", self.step_name(&n)).into(),
                            _ => self.goes(&n, last, last, *g, *want),
                        };
                    }
                }
                let (from, readers) = fed.expect("the value before a junction");
                self.step(&n, from, &readers).into()
            }
            _ if let Some((from, readers)) = fed => self.step(&n, from, &readers).into(),
            Asks::Equal { have, want } | Asks::Put { from: have, to: want } | Asks::Give { from: have, to: want, .. } => self.goes(&n, asks, self.s.asks(e.id), *have, *want),
            Asks::Field { .. } => {
                let Asks::Equal { have, want } = self.s.asks(e.id) else { return format!("internal error: {} has no field", stage(n.p)).into() };
                format!("{} gives {}, where {} is taken", self.step_name(&n), self.ty(*have), self.ty(*want)).into()
            }
            Asks::Read { .. } | Asks::Lacks { .. } | Asks::Pick(_) => format!("internal error: {} has no reading", stage(n.p)).into(),
        }
    }

    /// The value before the step `n` and what reads it, where `asks`, at `when`, is that the value goes there.
    fn fed(&self, n: &Node<'a>, when: At, asks: &Asks) -> Option<(T, Vec<Reader>)> {
        let (from, takes) = match asks {
            Asks::Join { from, readers, .. } => return Some((*from, readers.to_vec())),
            Asks::Equal { have, want } => (*have, *want),
            Asks::Put { from, to } | Asks::Give { from, to, .. } => (*from, *to),
            _ => return None,
        };
        let equal = matches!(asks, Asks::Equal { .. });
        (when == at(n.i) && self.no_result(n)).then(|| (from, vec![Reader { takes, equal }]))
    }

    /// Whether `n` is a call of a function without a result.
    pub(super) fn no_result(&self, n: &Node<'a>) -> bool {
        call(n.p).is_some_and(|(f, _)| self.j.own.at(f).map_or_else(|| sig(f).gives_nothing(), |k| !self.j.own[k].gives))
    }

    /// The name at `n` is none of its functions where `none`, else several of them: each with what rules it
    /// out, or those left and the type to write.
    fn pick(&mut self, n: &Node<'a>, p: &crate::sema::solve::Pick, none: bool) -> String {
        use crate::sema::solve::Why;
        let Some((Fun::Open(o), _)) = call(n.p) else { return format!("internal error: {} chooses no function", stage(n.p)) };
        let out = p.out.borrow().clone();
        if !none {
            let left = o.all.iter().zip(&out).filter(|(_, w)| w.is_none()).map(|(f, _)| ast::candidate(f)).collect();
            let own = self.text.own(n.i).and_then(|d| self.j.own.iter().position(|q| std::ptr::eq(d, q)));
            let all: Vec<T> = p.args.iter().flatten().copied().chain(p.before).chain([p.used]).collect();
            let write = match all.into_iter().find_map(|t| self.holder(t, own)) {
                Some((x, Some(k))) if own.is_some_and(|o| o != k) => format!(", or {}:TYPE in {}", x.written(), self.j.own[k].def.what),
                Some((x, _)) => format!(", or {}:TYPE", x.written()),
                None => String::new(),
            };
            return format!("{} is {} here, and the types do not tell which: write one of them{write}", o.name, ast::listed(left, " or "));
        }
        let used = match self.s.types.untold(p.used) {
            true => "a value".to_string(),
            false => self.ty(p.used).to_string(),
        };
        let mut why = Vec::with_capacity(o.all.len());
        for (f, w) in o.all.iter().zip(&out) {
            let (c, s) = (ast::candidate(f), f.sig());
            let params: Vec<&Param> = s.params.iter().chain(&s.last).collect();
            let left = super::marks::lacks(s, p.args.len());
            why.push(match w {
                Some(Why::Arg(k)) if let Some(a) = p.args[*k].or(p.gives_alike[*k]) => format!("{c} takes {}:{}, and it gets {}", params[*k].name, params[*k].ty, self.ty(a)),
                Some(Why::Before) if let Some(b) = p.before => {
                    let lacked: Vec<String> = params[params.len() - left..].iter().map(|q| format!("{}:{}", q.name, q.ty)).collect();
                    format!("{c} lacks {}, and the value before is {}", lacked.join(" "), self.ty(b))
                }
                Some(Why::Needs(needs, has, of)) => format!("{c} needs {}, and {of} has no {}", needs.shown(), has.shown()),
                _ if left > 0 && p.before.is_none() => format!("{c} is a function here, where {used} is taken"),
                _ => format!("{c} gives {}, where {used} is taken", s.result),
            });
        }
        ast::fits_none(o.name, why)
    }

    /// What lacks several parameters goes where a function of one is taken, and nothing tells what that
    /// is `given`.
    fn untold(&mut self, n: &Node<'a>, asks: &Asks, fed: Option<(T, Vec<Reader>)>, given: T) -> String {
        let params = |t: T| self.s.types.function(t).map_or_else(Vec::new, |(ps, _)| ps.to_vec());
        let (all, what, takes) = match (&fed, asks) {
            (Some((from, readers)), _) => {
                let q = self.text.previous(n).map_or_else(|_| "what it is given".into(), |q| self.text.shown(&q));
                (params(*from), q, self.step_takes(n, readers, false).0)
            }
            (None, Asks::Lacks { to, .. } | Asks::Give { to, .. } | Asks::Put { to, .. } | Asks::Equal { want: to, .. }) => {
                let all = match asks {
                    Asks::Lacks { lacks, .. } => self.s.types.parts(*lacks).to_vec(),
                    Asks::Give { from, .. } | Asks::Put { from, .. } => params(*from),
                    _ => Vec::new(),
                };
                let (at, e) = self.text.place(n);
                let to = self.ty(*to);
                (all, stage(e.p), self.takes(at, Some(&to)))
            }
            (None, _) => unreachable!("what is read later"),
        };
        let all: Vec<Ty> = all.into_iter().map(|t| self.ty(t)).collect();
        let write = self.write_type(n.i, given);
        let one = all.first().cloned().unwrap_or(Ty::Nothing);
        format!("{takes}; {} lacks {} parameters, and nothing tells whether it is given {} or {one}: {write}", what, all.len(), Ty::Tuple(all.iter().cloned().collect()))
    }

    /// Where the nodes `at` are the elements of one bracket literal, whose types `ts` differ: the
    /// first that differs from the first element.
    fn elements(&self, at: &[u32], ts: &[Ty]) -> Option<String> {
        let mut of: Option<(u32, &crate::sema::ast::Builds, Vec<usize>)> = None;
        for i in at {
            let (_, e) = self.text.place(&self.text.node(*i));
            let Some((j, Pipe::Bracket(_, _, b), k)) = e.up.last().copied() else { return None };
            match of {
                Some((o, ..)) if o != j => return None,
                None => of = Some((j, b, Vec::new())),
                _ => {}
            }
            of.as_mut()?.2.push(k);
        }
        let (_, b, ks) = of?;
        let n = ts.iter().position(|t| *t != ts[0])?;
        let element = b.element_var();
        let whole = b.push.sig.result.map_vars(&mut |v| if v == element { ts[0].clone() } else { Ty::Var(v) });
        let brackets = words::brackets(b.open);
        Some(format!("element {} of {brackets} is {}, where element {} makes it {}", ks[n], what(&ts[n]), ks[0], crate::types::with_article(&whole.to_string())))
    }

    /// The type `of` is told differently by `uses`.
    fn uses(&mut self, of: T, uses: &[(Id, T)]) -> String {
        let nodes: Vec<Node> = uses.iter().map(|(id, _)| self.text.node(node_at(self.s.source(*id).1))).collect();
        let bound = match &nodes[..] {
            [Node { p: Pipe::Bind(x, ..), .. }, rest @ ..] if rest.iter().all(|n| matches!(n.p, Pipe::Bind(y, ..) if y == x)) => Some(slot(x)),
            _ => None,
        };
        // It may be one of the types told by now, so the variable is the one that the uses name.
        let side = |id: &Id| match self.s.asks(*id) {
            Asks::Put { from, to } | Asks::Give { from, to, .. } => vec![*from, *to],
            Asks::Join { from, .. } => vec![*from],
            _ => Vec::new(),
        };
        let named: Vec<T> = [of].into_iter().chain(uses.iter().flat_map(|(id, _)| side(id))).collect();
        let held = self.names().into_iter().find(|(.., t)| named.contains(t)).map(|(n, k, _)| (n, k)).or_else(|| self.holder(of, None));
        if let (None, Some((x, Some(k)))) = (&bound, held)
            && nodes.iter().all(|n| matches!(self.text.place(n).0, Where::Param(f, _) if self.j.own.at(f) == Some(k)))
        {
            let mut at: Vec<(At, T)> = uses.iter().map(|(id, t)| (self.s.source(*id).1, *t)).collect();
            at.sort_unstable();
            let ts = at.into_iter().map(|(_, t)| what(&self.ty(t))).collect();
            let (f, x) = (self.j.own[k].full, x.written());
            return format!("{x} of {} is given {}: among functions that call each other it has one type", crate::parse::names::shown(f.module, f.name), listed(ts, " and "));
        }
        let name = bound.or_else(|| held.map(|(n, _)| n.written().to_string()));
        let mut at: Vec<(At, u32, Id, T)> = uses.iter().map(|(id, t)| (self.s.source(*id).1, *id, *t)).map(|(at, id, t)| (at, node_at(at), id, t)).collect();
        at.sort_unstable_by_key(|(at, _, id, _)| (*at, *id));
        let ts: Vec<Ty> = at.iter().map(|(.., t)| self.ty(*t)).collect();
        if let Some(e) = self.elements(&at.iter().map(|(_, i, ..)| *i).collect::<Vec<_>>(), &ts) {
            return e;
        }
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
        if places.iter().all(|p| *p == places[0]) {
            places = ts.iter().map(|t| format!("{} for {t}", places[0])).collect();
        }
        if name.is_none()
            && let Some((n, ..)) = self.names().into_iter().find(|(.., t)| self.s.types.mentions(*t, of))
        {
            let n = n.written();
            return format!("the type of {n} is told in two ways: {}: write {n}:TYPE", listed(places, " and "));
        }
        let write = match (&name, ts.iter().find(|t| ts.iter().all(|u| fits(t, u)))) {
            (Some(n), Some(t)) => format!(": {}", words::write_found(n, t)),
            _ => String::new(),
        };
        format!("{} goes where {}{write}", name.unwrap_or_else(|| "a value".into()), listed(places, " and where "))
    }
}
