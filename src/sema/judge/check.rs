//! The check of a group of functions and of the items of a top level: what they are read as, solved, is
//! written for those who called.

use crate::error::CheckError;
use super::end::{Scope, checked};
use super::faults::Faults;
use super::write::Fill;
use super::*;
use crate::interp::run::{Gives, Top};
use crate::sema::check::Dropped;
use crate::sema::core::draft::{Draft, Drafts, Item, TopDraft};
use crate::sema::core::packed::Packed;
use crate::sema::solve::Known;
use crate::sym::Sym;
use crate::types::traits::{Ob, Who};

/// A function's body to check (`check_defs`): `what` names it in errors, `full` is its full
/// name; `names` and `params` are its parameters, their types written or given by their uses
/// (`None` for one to infer), `lead` the one that is its last parameter; `last`, that parameter's
/// type where it is known (the value an expression reads implicitly, the earlier definition's),
/// else what the body takes; `result`, the earlier definition's result, which the body must give.
/// `body` is checked on a value of that type.
pub(crate) struct DefCheck<'a> {
    /// Its constraints, which the calls of it in the group need, and its body as written (`Draft`).
    pub(crate) wheres: &'a crate::types::traits::WhereCell,
    /// The type variables of the types written are shared by all of them (a method's).
    pub(crate) link: bool,
    pub(crate) what: &'a str,
    pub(crate) full: Full,
    /// The value at its call stands before its body: it is an `@inline` one, no `@junction` or `@convert`.
    pub(crate) at_call: bool,
    /// A printed program writes the types found for its parameters (`defs::def_head`).
    pub(crate) printed: bool,
    /// It is an `@inline` one named by an operator.
    pub(crate) infix: bool,
    pub(crate) names: &'a [Sym],
    pub(crate) places: &'a crate::hash::Places<Sym>,
    pub(crate) params: &'a [Option<Ty>],
    /// The types written for them, which alone say how each is read.
    pub(crate) written: &'a [Option<Ty>],
    pub(crate) lead: Option<usize>,
    pub(crate) last: Option<&'a Ty>,
    pub(crate) result: Option<&'a Ty>,
    pub(crate) body: &'a Pipe,
    /// What the calls in the group name, of an `@inline` one.
    pub(crate) declared: Option<&'a Def>,
    /// Where the definition of the name before it is written, whose result `result` is.
    pub(crate) before: Option<&'a crate::parse::source::Written>,
}

/// What tells the functions of a group apart where they are called.
#[derive(PartialEq, Eq, Hash)]
pub(super) enum OwnKey {
    Full(Full),
    /// An `@inline` one, as it is declared: a group may hold several of one name.
    Inline(*const Def),
}

impl OwnKey {
    pub(super) fn of(d: &Def) -> OwnKey {
        if d.inline { OwnKey::Inline(d) } else { OwnKey::Full(d.full()) }
    }
}

impl DefCheck<'_> {
    pub(super) fn key(&self) -> OwnKey {
        self.declared.map_or(OwnKey::Full(self.full), OwnKey::of)
    }

    /// What stands before its body.
    pub(super) fn stands(&self) -> Stands {
        match self.lead.is_some() || self.last == Some(&Ty::Nothing) {
            true => Stands::Nothing,
            false => Stands::Call,
        }
    }

    /// It with types written for its parameters, which tell what its body starts from.
    pub(super) fn typed(self) -> Self {
        if !self.at_call {
            return self;
        }
        let lead = self.lead.filter(|i| !matches!(self.written[*i], Some(Ty::Fn(..))));
        let d = DefCheck { lead, last: if lead.is_some() { self.last } else { None }, ..self };
        DefCheck { last: d.last.or((lead.is_none() && !d.marks().0).then_some(&crate::types::NOTHING)), ..d }
    }

    /// Whether its body reads the value at a call of it, and whether it gives one.
    pub(crate) fn marks(&self) -> (bool, bool) {
        let m = Marks::of(&Owns::default(), Some(self), self.stands(), Vec::new(), self.body).0;
        (m.reads.any(), m.gives)
    }
}

/// The types found for a function, its type variables those of its signature.
pub(crate) struct DefTypes {
    pub(crate) params: Vec<Ty>,
    pub(crate) last: Ty,
    pub(crate) result: Ty,
    /// What its calls need of the implementations.
    pub(crate) obs: Vec<Ob>,
}

/// A local variable of the top-level statements so far, its type by their check.
pub(crate) type TopLocal = (Name, Ty);

/// The type `top_types` gives the value of steps that have an error, which no item reads as one its giver
/// leaves open.
const FAILED: Ty = Ty::Var(u32::MAX);

/// What the value of the last top-level statement is for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Last<'a> {
    Dropped,
    /// It is written by its `show`.
    Shown,
    /// It is a function variable, which is written by no `show`.
    Function(&'a Pipe),
    /// Its type is asked and nothing runs: the constraints of the variables of that type stay open, as
    /// those of a signature.
    Typed,
}

/// The types of the functions `read`, which call each other, checked together: a call inside the group
/// with the types the callee has there; a type no body tells is a type variable of the signature. The
/// body of each is left in its `DefCheck::wheres`.
pub(crate) fn check_defs(read: &[DefCheck]) -> Result<Vec<DefTypes>, CheckError> {
    let scope = Scope::now();
    let all = checked(&scope, read)?;
    // Those of the group call each other: what they need grows until it stays.
    read.iter().for_each(|d| _ = d.wheres.set_needs(Vec::new()));
    while read.iter().zip(&all).fold(false, |changed, (d, (types, _))| d.wheres.set_needs(crate::types::traits::own_needs(&types.obs)) | changed) {}
    Ok(read.iter().zip(all).map(|(d, (types, draft))| {
        let _ = d.wheres.1.set(crate::types::traits::SyncArc::new(draft));
        types
    }).collect())
}

impl Judge<'_> {
    /// The types found for the functions of the group and their bodies.
    pub(super) fn found(&mut self, s: &Solver, scope: &Scope) -> Vec<(DefTypes, Draft)> {
        let functions = self.functions_taken(s);
        let bodies = std::mem::take(&mut self.bodies);
        bodies.into_iter().enumerate().map(|(k, body)| {
            let o = &self.own[k];
            let mut w = s.written(0);
            let params: Vec<Ty> = o.params.iter().map(|t| w.ty(*t)).collect();
            let last = o.last.map_or(Ty::Nothing, |t| w.ty(t));
            let result = w.ty(o.result);
            let vars = (0..(o.def.params.len() + usize::from(o.def.lead.is_none() && o.last.is_some())) as VarId).collect();
            let mut obs = self.obligations(s, k);
            let needs = obs.clone();
            for (ob, n) in obs.iter_mut().zip(&self.codes[k].asked) {
                if crate::types::traits::missing(ob).is_err() {
                    ob.who = Who::Text(Faults::new(self, s, scope).who(*n).1.into());
                }
            }
            let drops = self.drops(s, k, &functions, &mut false);
            let draft = Draft { drops, ..Fill::new(self, s, scope, k, needs).draft(body, vars) };
            (DefTypes { params, last, result, obs }, draft)
        }).collect()
    }
}

/// The items of a top level, each read and solved alone on the variables and the value that those before
/// leave, whose types nothing after them tells.
pub(crate) struct Items<'a> {
    origin: Origin,
    pub(crate) top: TopTypes,
    /// One of the items gave a value.
    pub(crate) gave: bool,
    read: Vec<&'a Pipe>,
    /// A step before gave a value that none read.
    unread: bool,
    /// The constraints of the variables of `top.previous` where the last item is `Last::Typed`.
    pub(crate) wheres: crate::types::traits::Wheres,
}

/// What the items of a top level so far leave to the later ones.
#[derive(Clone, Default)]
pub(crate) struct TopTypes {
    pub(crate) locals: Vec<TopLocal>,
    /// The place of each in `locals`.
    places: FastMap<Name, usize>,
    /// The type of the value they give; `None` before one gives one.
    pub(crate) previous: Option<Ty>,
    pub(crate) known: Known,
}

impl<'a> Items<'a> {
    pub(crate) fn new(origin: Origin, top: TopTypes) -> Items<'a> {
        Items { origin, top, gave: false, read: Vec::new(), unread: false, wheres: Vec::new() }
    }

    /// Checks those of `tops` that run, `last` what the value of the last one is for, and leaves the core
    /// of each in `to`.
    pub(crate) fn tops(&mut self, tops: &mut dyn Iterator<Item = &'a Top>, last: Last<'a>, to: &Drafts) -> Result<(), CheckError> {
        let mut items: Vec<Vec<&'a Pipe>> = Vec::new();
        let mut at: Vec<Option<&'a crate::parse::source::Written>> = Vec::new();
        for t in tops.filter(|t| t.run && t.gives != Gives::Fn) {
            match items.last_mut() {
                Some(i) if t.joins => i.push(&t.pipe),
                _ => {
                    items.push(vec![&t.pipe]);
                    at.push(t.at.as_ref());
                }
            }
        }
        let n = items.len();
        let to = (last != Last::Typed).then_some(to);
        for (k, ps) in items.iter().enumerate() {
            let last = if k + 1 == n && matches!(last, Last::Shown | Last::Typed) { last } else { Last::Dropped };
            crate::sema::defs::under_locals(&[], ps, || self.item(ps, last, to, true)).map_err(|e| e.at(at[k]))?;
        }
        match last {
            Last::Function(_) => self.item(&[], last, None, true).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// Checks the item of the steps `ps`; the type it gives the global variable it defines, where none is
    /// recorded. Later items read what it leaves where `leaves`.
    fn item(&mut self, ps: &[&'a Pipe], last: Last<'a>, to: Option<&Drafts>, leaves: bool) -> Result<Option<Ty>, CheckError> {
        let scope = Scope::now();
        Scope::forget();
        let reads = || ps.first().is_some_and(|p| marks::reads(p));
        if let Some(t) = self.top.previous.as_ref().filter(|t| t.has_vars() && **t != FAILED)
            && reads()
        {
            return Err(format!("{} reads the value before it, whose type {t} the item that gives it does not decide: write its type there, as in x:TYPE = ...", crate::sema::ast::stage(ps[0])).into());
        }
        let mut names = rustc_hash::FxHashSet::default();
        ps.iter().for_each(|p| text::names(p, &mut names));
        if let Last::Function(p) = last {
            text::names(p, &mut names);
        }
        let mut named: Vec<usize> = names.iter().filter_map(|n| self.top.places.get(n).copied()).collect();
        named.sort_unstable();
        let locals: Vec<TopLocal> = named.into_iter().map(|k| self.top.locals[k].clone()).collect();
        let mut s = Solver::after(scope.roles.clone(), &mut self.top.known);
        let before = if ps.is_empty() { &self.read[..] } else { &[] };
        let mut j = steps(&mut s, self.origin, &locals, self.top.previous.as_ref(), before, ps);
        j.written = std::mem::take(&mut self.top.known.places);
        j.typed = last == Last::Typed;
        j.shows(last);
        let mut r = judged(&mut j, &mut s, &scope, last);
        if r.is_err() && !self.read.is_empty() {
            let mut s = Solver::new(scope.roles.clone());
            let mut j = steps(&mut s, self.origin, &locals, self.top.previous.as_ref(), &self.read, ps);
            j.typed = last == Last::Typed;
            j.shows(last);
            r = judged(&mut j, &mut s, &scope, last).and(r);
        }
        let mut w = s.written(0);
        let mut open = None;
        let mut bound: Vec<(VarId, Name, T)> = j.scopes[0].vars.iter().map(|(n, (v, t))| (*v, *n, *t)).collect();
        bound.sort_unstable_by_key(|(v, ..)| *v);
        for (_, n, t) in bound {
            let t = w.ty(t);
            if t.has_vars() && !n.is_fresh() && open.is_none() {
                open = Some((n, format!("{n} holds {t}: a variable later items can read holds a value of one type, which the item that binds it decides: write {n}:TYPE")));
            }
            let top = &mut self.top;
            match top.places.get(&n) {
                _ if !leaves => {}
                Some(k) => top.locals[*k].1 = t,
                None => {
                    top.places.insert(n, top.locals.len());
                    top.locals.push((n, t));
                }
            }
        }
        r?;
        if let Some((n, e)) = open {
            return Err(CheckError::about(ps.iter().find_map(|p| bound_at(p, n)), e));
        }
        j.note_fields();
        let defined = j.steps.items.iter().flat_map(|(ss, _)| ss).find_map(|s| match s {
            Stmt::Global(k, t) if crate::interp::vars::type_of(*k).is_none() => Some(w.ty(type_of(t))),
            _ => None,
        });
        self.gave |= j.left.map(|v| v.var) != j.steps.value;
        if leaves {
            self.top.previous = j.left.map(|v| w.ty(v.ty));
        }
        if j.typed
            && let Some((t, wheres)) = j.typed(&s)?
        {
            (self.top.previous, self.wheres) = (Some(t), wheres);
        }
        self.read.extend(ps);
        if let Some(to) = to {
            let drops = j.drops(&s, 0, &j.functions_taken(&s), &mut self.unread);
            to.push(j.draft(&s, &scope, ps, drops));
        }
        let places = std::mem::take(&mut j.written);
        s.leave(&mut self.top.known, places);
        Ok(defined)
    }
}

fn judged(j: &mut Judge, s: &mut Solver, scope: &Scope, last: Last) -> Result<(), CheckError> {
    j.solved(s, scope)?;
    let shown = last == Last::Shown && j.left.is_some();
    let mut faults = Faults::new(j, s, scope);
    let e = faults.unmet();
    e.or_else(|| faults.unwritten().filter(|_| shown).map(CheckError::from)).map_or(Ok(()), Err)
}

/// Makes `top` what the items leave after the statement `tops`, the value `FAILED` after an error.
pub(crate) fn top_types(top: &mut TopTypes, tops: &[Top]) {
    let ps: Vec<&Pipe> = tops.iter().filter(|t| t.gives != Gives::Fn).map(|t| &*t.pipe).collect();
    if ps.is_empty() {
        return;
    }
    let mut all = Items::new(Origin::default(), std::mem::take(top));
    let r = all.item(&ps, Last::Dropped, None, true);
    *top = all.top;
    if r.is_err() {
        top.previous = Some(FAILED);
    }
}

/// The type the top-level definition `p` of a global variable gives it where none is recorded yet; else
/// `p` is checked against the type recorded, and `None`.
pub(crate) fn defined_type(top: &mut TopTypes, p: &Pipe, module: Option<Sym>) -> Result<Option<Ty>, CheckError> {
    let mut all = Items::new(Origin { module, session: false }, std::mem::take(top));
    let t = all.item(&[p], Last::Dropped, None, false);
    *top = all.top;
    t
}

impl<'a> Judge<'a> {
    /// Notes what the value the last statement leaves is to have.
    fn shows(&mut self, last: Last<'a>) {
        use crate::types::traits::{Core, core};
        if let (Last::Shown, Some(v), Some(t)) = (last, self.left, core(Core::Show)) {
            let full = t.full_name();
            self.need(None, None, Need::Trait(t, v.ty, full));
        }
        if let Last::Function(p @ Pipe::Var(Slot::Local(n, _), _)) = last
            && let Some((_, t)) = self.scopes[0].vars.get(n)
        {
            let (i, _) = *self.texts.last().expect("a statement");
            self.wrong.push((i, Wrong::Shown(p, *t)));
        }
    }

    /// The core of the steps `ps`, solved.
    fn draft(&mut self, s: &Solver, scope: &Scope, ps: &[&'a Pipe], drops: Vec<Dropped>) -> TopDraft {
        let steps = std::mem::take(&mut self.steps);
        let firsts: Vec<u32> = self.texts[self.texts.len() - ps.len()..].iter().map(|(i, _)| *i).collect();
        let needs = self.obligations(s, 0);
        let mut fill = Fill::new(self, s, scope, 0, needs);
        let mut items = Vec::with_capacity(ps.len());
        for ((p, first), (mut stmts, value)) in ps.iter().zip(firsts).zip(steps.items) {
            stmts.iter_mut().for_each(|s| fill.stmt(s));
            items.push(Item { at: std::ptr::from_ref(*p) as usize, first, stmts: Packed::of(&close(stmts, None)), value });
        }
        let (types, vars, needs) = fill.done();
        let after = self.scopes[0].vars.iter().map(|(n, (v, _))| (*n, *v)).collect();
        TopDraft { types, vars, needs, value: steps.value, before: steps.before, items, after, drops }
    }
}

/// Where the step that binds the local variable `n` in `p` is written.
fn bound_at(p: &Pipe, n: Name) -> Option<&crate::parse::source::Written> {
    crate::interp::eval::deep(|| match p {
        Pipe::Bind(Slot::Local(m, _), q, ..) if *m == n => q.at.get(),
        Pipe::Bind(_, q, ..) | Pipe::Unpack(_, q, _) => bound_at(q, n),
        Pipe::App(_, ps) | Pipe::Apply(_, ps) => ps.iter().find_map(|q| bound_at(q, n)),
        Pipe::Seq(ps) | Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => ps.iter().find_map(|q| bound_at(q, n)),
        Pipe::Lit(_) | Pipe::Name(_) | Pipe::Var(..) => None,
    })
}
