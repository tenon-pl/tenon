//! The checks of the pipelines a run may use (`Compiled::check_uses`): local variables read before
//! they are bound; and what a pipeline uses, which the warnings read too.

use crate::error::CheckError;
use super::ast::{Elide, Fun, Holds, Pipe, Slot, show};
use crate::parse::source::Written;
use super::defs::Call;
use super::program::Compiled;
use crate::interp::run::Gives;
use crate::sym::{Name, Sym};
use crate::interp::vars::var;
use std::sync::Arc;

impl Compiled {
    /// Rejects pipelines that cannot run, given what each function's body uses (`uses`): a
    /// read of a local variable that is not bound on every way there.
    pub(crate) fn check_uses(&self, all: &[(String, Uses)]) -> Result<(), CheckError> {
        let tops = self.seqs.len() + 1;
        lost_assignments(all)?;
        self.check_top(&all[..tops], 0)?;
        super::roles::told(self.defs.iter(), true, || self.check_flow()).map_err(|e| self.unseen_error(e))?;
        self.check_unseen()?;
        self.check_early(0)?;
        unsaved_in_defs(&all[tops..])
    }

    /// The top-level steps of the program from `from` on, whose uses are `tops`, by sequence: a
    /// local variable read before a step binds it, and a variable read by a step that runs
    /// before the variable's definition, or by that definition.
    fn check_top(&self, tops: &[(String, Uses)], from: usize) -> Result<(), CheckError> {
        let (run, defined) = self.order_run();
        let defined_at = |i: usize| defined.get(&i).copied();
        let first = self.program[..from].iter().filter(|t| t.run).count();
        for (k, t) in run.iter().enumerate().skip(first) {
            let (mut read, mut bound, mut seen) = (Vec::new(), Vec::new(), rustc_hash::FxHashSet::default());
            match &*t.pipe {
                Pipe::Bind(Slot::Global(_), e, ..) if t.defines => globals_read(e, &self.defs, None, &mut read, &mut bound, &mut seen),
                p => globals_read(p, &self.defs, None, &mut read, &mut bound, &mut seen),
            }
            let early = read.into_iter().filter(|(i, _)| !bound.contains(i)).find(|(i, _)| defined_at(*i).is_some_and(|j| j >= k));
            if let Some((i, at)) = early {
                let n = var(i).name;
                let step = super::defs::under_locals(&[], &[&t.pipe], || show(&t.pipe));
                return Err(CheckError::about(at.as_ref(), match defined_at(i) == Some(k) {
                    true => format!("{step} reads {n}, the name it defines"),
                    false => format!("{step} reads {n} before it is defined"),
                })
                .at(t.at.as_ref().or(t.pipe.at())));
            }
        }
        for (name, top) in tops {
            if let Some(r) = &top.unsaved {
                let who = if name.is_empty() { "the program" } else { name };
                return Err(CheckError::from(format!("{who} reads {} {r} where it may be unbound: {}", top.kind(*r), bind_before(top, *r))).at(top.unsaved_at.as_ref()));
            }
        }
        Ok(())
    }

    /// A global variable that a top-level step from `from` on uses before its definition by an implementation, a
    /// `@junction` or a `@convert` (`Early`).
    fn check_early(&self, from: usize) -> Result<(), CheckError> {
        let (run, defined) = self.order_run();
        let Some(end) = defined.values().max() else { return Ok(()) };
        let first = self.program[..from].iter().filter(|t| t.run).count();
        if *end < first {
            return Ok(());
        }
        let mut early = super::core::reads::Early::new(self);
        for (k, t) in run.iter().enumerate().take(end + 1).skip(first) {
            if let Some((i, how, at)) = early.find(&t.pipe, &|i| defined.get(&i).is_some_and(|j| *j >= k)) {
                let how = if how == super::core::reads::Use::Read { "reads" } else { "assigns" };
                let when = if defined[&i] == k { ", the name it defines" } else { " before it is defined" };
                let e = format!("{} {how} {}{when}", show(&t.pipe), var(i).name);
                return Err(CheckError::about(at.as_ref(), e).at(t.at.as_ref().or(t.pipe.at())));
            }
        }
        Ok(())
    }

    /// The top-level steps that run, in order, and the place among them of the definition of each global
    /// variable.
    fn order_run(&self) -> (Vec<&crate::interp::run::Top>, crate::hash::FastMap<usize, usize>) {
        let run: Vec<&crate::interp::run::Top> = self.program.iter().filter(|t| t.run).collect();
        let mut defined: crate::hash::FastMap<usize, usize> = Default::default();
        for (k, t) in run.iter().enumerate() {
            if let (true, Pipe::Bind(Slot::Global(i), ..)) = (t.defines, &*t.pipe) {
                defined.entry(*i).or_insert(k);
            }
        }
        (run, defined)
    }

    /// What the top-level steps use, by sequence (`Top::seq`), each named as `seq_name` gives:
    /// the value of the steps before is dropped where it is in any sequence.
    fn top_uses(&self) -> Vec<(String, Uses)> {
        self.top_uses_from(0, None)
    }

    /// `top_uses` of the steps from `from` on; in a session (`top`, the program's own statements
    /// before), each of them runs, after the local variables those bound.
    fn top_uses_from(&self, from: usize, top: Option<&super::elab::TopNames>) -> Vec<(String, Uses)> {
        let mut all: Vec<(Uses, bool)> = (0..=self.seqs.len()).map(|_| (Uses::default(), false)).collect();
        for (n, is_fn) in top.map(super::elab::TopNames::names).unwrap_or_default() {
            let uses = &mut all[0].0;
            uses.earlier += 1;
            uses.saved.push(n.into());
            uses.bound.push(n.into());
            if is_fn {
                uses.kinds.entry(n.into()).or_insert(FUNCTION);
            }
        }
        let mut last: Vec<Option<&Pipe>> = vec![None; all.len()];
        for t in &self.program[from..] {
            let (uses, unread) = &mut all[t.seq];
            if uses.unsaved.is_some() {
                continue;
            }
            let run = t.run || top.is_some();
            let gives = t.gives == Gives::Fn || super::judge::gives(&t.pipe, last[t.seq].is_some());
            if run && gives {
                last[t.seq] = Some(&t.pipe);
            }
            if run {
                *unread = gives || *unread && !super::judge::reads(&t.pipe);
            }
            uses.at = t.at.clone();
            uses.walk(&t.pipe);
        }
        let mut out: Vec<(String, Uses)> = Vec::new();
        for (seq, (mut uses, unread)) in all.into_iter().enumerate() {
            if seq > 0 && unread {
                uses.idle_value = last[seq].map(|p| uses.under_names(|| show(p)));
            }
            out.push((self.seq_name(seq), uses));
        }
        out
    }

    /// The name of the sequence `seq` in messages: empty for the program's own, else
    /// `module NAME`.
    pub(crate) fn seq_name(&self, seq: usize) -> String {
        match seq {
            0 => String::new(),
            s => format!("module {}", self.seqs[s - 1]),
        }
    }

    /// Checks the items of the program's own top level (`judge::Items`), each alone; those of each module
    /// are checked where it is read (`check_module`), each function's body where it is defined.
    fn check_flow(&self) -> Result<(), CheckError> {
        use super::judge::Last;
        let last = match self.program.iter().rfind(|t| t.run && t.seq == 0).map(|t| (t.gives, &*t.pipe)) {
            Some((Gives::Fn, f)) => Last::Function(f),
            _ => Last::Shown,
        };
        let at = self.program.iter().rfind(|t| t.run && t.seq == 0).and_then(|t| t.at.as_ref());
        let mut items = super::judge::Items::new(Default::default(), Default::default());
        items.tops(&mut self.program.iter().filter(|t| t.seq == 0), last, &self.drafts).map_err(|e| e.at(at))?;
        if let Some(t) = items.top.previous {
            self.value_ty.set(t.clone());
            shown(t, &self.shows, "the program writes its value").map_err(|e| e.at(at))?;
        }
        Ok(())
    }

    /// Checks the items of the module read as the sequence `seq`, once as it is read, with the junctions
    /// that count in it (`roles::told`).
    pub(crate) fn check_module(&self, seq: usize, defs: &super::defs::Defs) -> Result<(), CheckError> {
        let origin = super::judge::Origin { module: Some(self.seqs[seq - 1]), session: false };
        let check = || {
            let mut items = super::judge::Items::new(origin, Default::default());
            items.tops(&mut self.program.iter().filter(|t| t.seq == seq), super::judge::Last::Dropped, &self.drafts)
        };
        super::roles::told(defs.roles(), true, check).map_err(|e| self.unseen_error(e))?;
        self.check_unseen()
    }

    /// The check of the top-level steps from `from` on and of the functions at `changed` in
    /// `defs`, which a session read last: the program's own steps continue the statements
    /// before, whose local variables and value `top` gives; the value they give last is written by
    /// its type's `show`, or where `typed` only its type is asked (`Last::Typed`). Its warnings are those of
    /// `Program::finish` but for variables defined and never read and steps that drop the value
    /// of the program's own steps before.
    pub(crate) fn check_new(&self, from: usize, changed: &[usize], top: &super::elab::TopNames, typed: bool) -> Result<Checked, CheckError> {
        let tops = self.seqs.len() + 1;
        let mut all = self.top_uses_from(from, Some(top));
        let defs = changed.iter().map(|&k| &self.defs[k]).filter(|d| d.role.is_none());
        all.extend(defs.map(|d| (d.name.to_string(), body_uses(d))));
        lost_assignments(&all)?;
        self.check_top(&all[..tops], from)?;
        unsaved_in_defs(&all[tops..])?;
        let (value, wheres, shows, by_type) = super::roles::told(self.defs.iter(), true, || self.check_flow_from(from, top, typed)).map_err(|e| self.unseen_error(e))?;
        self.check_unseen()?;
        self.check_early(from)?;
        let warnings = self.warnings_new(from, &all[..tops], &all[tops..]);
        Ok(Checked { warnings, value, wheres, shows, by_type })
    }

    /// Checks the items of the program's own top level from `from` on (`check_new`): the type of the value
    /// they give last, the constraints it keeps open where `typed`, and the cell of its dictionary of
    /// `show`, where not `typed` and that value has one, or holds no function value.
    fn check_flow_from(&self, from: usize, top: &super::elab::TopNames, typed: bool) -> Result<(Option<crate::types::Ty>, crate::types::traits::Wheres, super::ast::Cell, bool), CheckError> {
        use crate::types::traits::{Core, core, has};
        let origin = super::judge::Origin { module: None, session: true };
        let mut items = super::judge::Items::new(origin, top.types.clone());
        let tops = || self.program[from..].iter().filter(|t| t.seq == 0);
        let last = if typed { super::judge::Last::Typed } else { super::judge::Last::Dropped };
        let at = tops().next_back().and_then(|t| t.at.as_ref());
        items.tops(&mut tops(), last, &self.drafts).map_err(|e| e.at(at))?;
        let write = !typed;
        let value = match tops().next_back().map(|t| (&*t.pipe, t.gives)) {
            Some((Pipe::Var(Slot::Local(n, _), _), Gives::Fn)) => items.top.locals.iter().find(|(m, _)| m == n).map(|(_, t)| t.clone()),
            _ => items.top.previous.filter(|_| items.gave),
        };
        let shows = super::ast::Cell::new();
        let by_type = write && value.as_ref().is_some_and(|t| holds_fn(t) && !core(Core::Show).is_some_and(|s| has(&s, t)));
        if let Some(t) = value.clone().filter(|_| write && !by_type) {
            let who = "the session writes its value";
            let free = t.map_vars(&mut |k| crate::types::Ty::Var(crate::types::traits::FREE + k));
            let p = tops().rfind(|t| t.gives != Gives::Nothing).map(|t| &*t.pipe);
            shown(free, &shows, who).map_err(|e| p.filter(|_| t.has_vars()).map_or(e, |p| super::judge::untold_value(who, &t, p).into()).at(at))?;
        }
        Ok((value, items.wheres, shows, by_type))
    }

    /// What the top-level steps use, named by the empty name, then each function's body by
    /// name, with what it uses.
    pub(crate) fn uses(&self) -> Vec<(String, Uses)> {
        let defs = self.defs.iter().filter(|d| d.role.is_none());
        let defs = defs.map(|d| (d.name.to_string(), body_uses(d)));
        self.top_uses().into_iter().chain(defs).collect()
    }
}

/// What the body `p` of a function whose parameters are `bound` uses.
fn body_uses(d: &super::defs::Def) -> Uses {
    let (p, mut uses) = (&*d.body, Uses { at: d.at.clone(), ..Uses::default() });
    let bound = d.bound().into_iter().map(Name::from);
    uses.saved.extend(bound.clone());
    uses.bound.extend(bound.clone());
    uses.reads.extend(bound);
    uses.walk(p);
    uses.draft = Some(d.wheres.clone());
    // What an `@inline` body assigns to a global variable stays at the call; `Uses::seq` reports
    // the last step of the body after its inner sequences, so it is the last one reported.
    match p {
        Pipe::Seq(ps) if d.inline && Joins::of(ps).last.is_some() => _ = uses.idle_assign.pop(),
        Pipe::Seq(_) => {}
        _ if !d.inline => {
            if let Some(i) = Joins::step(p).last {
                let n = uses.under_names(|| var(i).shown());
                uses.idle_assign.push(n);
            }
        }
        _ => {}
    }
    uses
}

/// A function variable of `all` bound to a closure that assigns a variable of the run where it
/// is bound, which the assignment would not reach.
fn lost_assignments(all: &[(String, Uses)]) -> Result<(), CheckError> {
    for (name, uses) in all {
        if let Some((f, r, at)) = uses.lost_assignment() {
            let who = if name.is_empty() { "the program" } else { name };
            return Err(CheckError::from(format!("{who} binds {f} to a function value that assigns {r}, a variable of the run where {f} is bound: {f} holds a copy of the variables it reads, so the assignment would not reach {r}; pass the pipeline as an argument instead")).at(at.as_ref()));
        }
    }
    Ok(())
}

/// A local variable a function's body of `defs` reads where it may be unbound.
fn unsaved_in_defs(defs: &[(String, Uses)]) -> Result<(), CheckError> {
    for (name, uses) in defs {
        if let Some(r) = &uses.unsaved {
            return Err(CheckError::from(format!("{name} reads {} {r} where it may be unbound: {}", uses.kind(*r), bind_before(uses, *r))).at(uses.unsaved_at.as_ref()));
        }
    }
    Ok(())
}

/// What the check of the items a session read last gives (`Compiled::check_new`): its warnings,
/// the type of the value they give (none where they give none), the cell of the dictionary
/// of `show` that writes it.
pub(crate) struct Checked {
    pub(crate) warnings: Vec<String>,
    pub(crate) value: Option<crate::types::Ty>,
    /// The constraints of the variables of `value` where only its type is asked.
    pub(crate) wheres: crate::types::traits::Wheres,
    pub(crate) shows: super::ast::Cell,
    /// Whether the value is written as its type: it holds a function value and has no `show`.
    pub(crate) by_type: bool,
}

/// Writes to `cell` the dictionary of `show` for a value of type `t`, `who` what writes it.
fn shown(t: crate::types::Ty, cell: &super::ast::Cell, who: &str) -> Result<(), CheckError> {
    use crate::types::traits::{Core, Ob, Want, Who, core_for, missing, sources};
    let ob = Ob { want: Want::Trait(core_for(Core::Show, who)?), args: std::sync::Arc::new([t]), who: Who::Text(who.into()), at: None };
    missing(&ob)?;
    cell.set_dicts(sources(&ob.want, &ob.args, &ob.who, &Vec::new())?.into());
    Ok(())
}

/// Whether a value of type `t` is or holds a function value, which has no `show`.
fn holds_fn(t: &crate::types::Ty) -> bool {
    t.holds(false, &mut |t| matches!(t, crate::types::Ty::Fn(..)).then_some(true))
}

/// The global variables `p` reads into `read` and binds into `bound`, also in the bodies of the
/// functions it calls (`seen`, each once).
fn globals_read(p: &Pipe, defs: &[std::sync::Arc<super::defs::Def>], site: Option<&Written>, read: &mut Vec<(usize, Option<Written>)>, bound: &mut Vec<usize>, seen: &mut rustc_hash::FxHashSet<Sym>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| globals_read(p, defs, site, read, bound, seen));
    }
    let all = |ps: &[Pipe], read: &mut Vec<(usize, Option<Written>)>, bound: &mut Vec<usize>, seen: &mut rustc_hash::FxHashSet<Sym>| ps.iter().for_each(|q| globals_read(q, defs, site, read, bound, seen));
    match p {
        Pipe::Var(Slot::Global(i), at) => read.push((*i, site.or(at.get()).cloned())),
        Pipe::Bind(x, q, ..) => {
            globals_read(q, defs, site, read, bound, seen);
            if let Slot::Global(i) = x {
                bound.push(*i);
            }
        }
        Pipe::App(f, ps) => {
            all(ps, read, bound, seen);
            if let Fun::Def(c) = f.callee()
                && seen.insert(c.def.name)
            {
                let d = c.latest_def(defs);
                let body = if std::sync::Arc::ptr_eq(d, &c.def) { c.def.body.clone() } else { d.body.clone() };
                // A read in the body of a function called here is at the call.
                globals_read(&body, defs, site.or(ps.at.get()), read, bound, seen);
            }
        }
        Pipe::Seq(ps) => all(ps, read, bound, seen),
        Pipe::Unpack(_, q, _) => globals_read(q, defs, site, read, bound, seen),
        Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => all(ps, read, bound, seen),
        Pipe::Apply(_, args) => all(args, read, bound, seen),
        Pipe::Lit(_) | Pipe::Name(_) | Pipe::Var(_, _) => {}
    }
}

/// How to bind `r` before its read: outside the arguments of calls, which may not run.
fn bind_before(uses: &Uses, r: Name) -> String {
    let how = if uses.kind(r) == FUNCTION { format!("{r}:TYPE = ...") } else { format!("{r} = ...") };
    format!("bind it ({how}) before the read, not in an argument of a call")
}

/// What steps of a sequence run there, the `@inline` calls expanded, for the warnings about
/// assignments (`Uses::seq`).
#[derive(Debug, Default)]
pub(crate) struct Joins {
    /// The global variables assigned before any other step, each once, with whether the right side
    /// of its first assignment may read it.
    first: Vec<(usize, bool)>,
    /// Whether another step runs.
    other: bool,
    /// The global variables assigned after the last other step.
    after: Vec<usize>,
    /// The one the last step assigns.
    last: Option<usize>,
}

/// `Joins` once found, which equality does not look at.
#[derive(Debug, Default)]
pub(crate) struct JoinsCell(std::sync::OnceLock<Arc<Joins>>);

impl PartialEq for JoinsCell {
    fn eq(&self, _: &JoinsCell) -> bool {
        true
    }
}

impl Joins {
    fn assign(&mut self, var: usize, reads: bool) {
        match self.other {
            false if !self.first.iter().any(|(v, _)| *v == var) => self.first.push((var, reads)),
            true if !self.after.contains(&var) => self.after.push(var),
            _ => {}
        }
        self.last = Some(var);
    }

    fn other(&mut self) {
        self.other = true;
        self.after.clear();
        self.last = None;
    }

    fn join(&mut self, j: &Joins) {
        j.first.iter().for_each(|(v, r)| self.assign(*v, *r));
        if j.other {
            self.other();
            j.after.iter().for_each(|v| self.assign(*v, false));
        }
        if !j.first.is_empty() || j.other {
            self.last = j.last;
        }
    }

    /// The steps `ps`, one after another.
    fn of(ps: &[Pipe]) -> Joins {
        let mut j = Joins::default();
        ps.iter().for_each(|p| j.join(&Joins::step(p)));
        j
    }

    /// The step `p` of a sequence: an `@inline` call is its arguments, then the steps of its body.
    fn step(p: &Pipe) -> Joins {
        let mut j = Joins::default();
        match p {
            Pipe::Bind(Slot::Global(i), v, ..) => j.assign(*i, reads_var(v, *i)),
            Pipe::App(Fun::Open(_), _) => return Joins::step(&super::ast::chosen(p).expect("a name chosen")),
            Pipe::App(Fun::Def(c), args) if c.def.inline => {
                // A function argument runs where the body calls it, a step of its own there.
                let runs = |(k, a): (usize, &Pipe)| !c.def.params.get(k).is_some_and(|q| matches!(q.ty, crate::types::Ty::Fn(..))) && !matches!(a, Pipe::Lit(_) | Pipe::Var(Slot::Local(_, Holds::Value) | Slot::Param(..), _));
                if args.iter().enumerate().any(runs) {
                    j.other();
                }
                j.join(&Joins::body(&c.def));
            }
            _ => j.other(),
        }
        j
    }

    /// The steps of the body of the `@inline` function `d`, as they join the sequence at a call.
    fn body(d: &Arc<super::defs::Def>) -> Arc<Joins> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| Joins::body(d));
        }
        let d = if d.open { d.real.get().unwrap_or(d) } else { d };
        if let Some(j) = d.joins.0.get() {
            return j.clone();
        }
        let n = d.params.len();
        let j = Arc::new(match &*d.body {
            // The value at the call the body starts from is no step.
            Pipe::Seq(ps) => {
                let mut j = Joins::default();
                ps.iter().filter(|q| !matches!(q, Pipe::Var(Slot::Param(k, ..), _) if *k >= n)).for_each(|q| j.join(&Joins::step(q)));
                j
            }
            b => Joins::step(b),
        });
        if !d.open {
            let _ = d.joins.0.set(j.clone());
        }
        j
    }
}

/// What a pipeline uses, for `Compiled::check_uses` and `Compiled::warnings_of`.
#[derive(Default)]
pub(crate) struct Uses {
    /// The local variables bound by now on every way here: by a step before in the sequence
    /// or in one enclosing it, not in an argument of a call; each pipeline has its own.
    pub(crate) saved: crate::hash::ListSet<Name>,
    /// Every local variable bound, in order, also in arguments.
    pub(crate) bound: Vec<Name>,
    /// How many of `bound`, first, the statements a session read before bound.
    pub(crate) earlier: usize,
    /// The first local variable read where it may be unbound.
    pub(crate) unsaved: Option<Name>,
    /// Every local variable read.
    pub(crate) reads: Vec<Name>,
    /// Where in `reads` each variable that `seen` records was read last.
    last_read: crate::hash::FastMap<Name, usize>,
    /// The global variables assigned as the last step of their sequence, a binding nothing reads.
    pub(crate) idle_assign: Vec<String>,
    /// The variables assigned twice in a sequence with no read or other step between.
    pub(crate) reassigned: Vec<String>,
    /// The local variables bound and not read since on every path that reaches this point,
    /// from bindings at the same level of `if`s and other parts that may not run.
    pub(crate) pending: rustc_hash::FxHashSet<Name>,
    /// The local variables bound again where they are `pending`: the earlier value is never
    /// read.
    pub(crate) dead: Vec<Name>,
    /// Of a function: its constraints, with its body as the check wrote it.
    pub(crate) draft: Option<crate::types::traits::WhereCell>,
    /// The local variables bound or read as function values; the others are value variables.
    pub(crate) kinds: crate::hash::FastMap<Name, &'static str>,
    /// Each function variable bound to a closure, with the positions in `bound` of the bindings
    /// in its body; inner ones first.
    pub(crate) closures: Vec<(Name, std::ops::Range<usize>)>,
    /// Where each of `closures` is bound.
    closures_at: Vec<Option<Written>>,
    /// Where the innermost node walked that is written is.
    at: Option<Written>,
    /// Where `unsaved` is read.
    unsaved_at: Option<Written>,
    /// The `case`s whose `_` takes no tag.
    pub(crate) idle_cases: Vec<String>,
    /// The step whose value ends a module's statements, where nothing reads it.
    pub(crate) idle_value: Option<String>,
}

/// A step that drops the value of the step before, and the key a warning of a step it is in
/// finds it by (`Elide`).
#[derive(Clone)]
pub(crate) struct Dropped {
    step: Pipe,
    key: (usize, usize),
}

impl Dropped {
    /// The steps `all` as warnings write them: one that has a warning of its own written `(...)` in a step
    /// it is in; `uses`, what the body they are in uses.
    pub(crate) fn shown(all: &[Dropped], uses: &Uses) -> Vec<String> {
        if all.is_empty() {
            return Vec::new();
        }
        let mut e = Elide::default();
        all.iter().for_each(|d| e.insert(d.key));
        uses.under_names(|| all.iter().map(|d| e.show(&d.step, d.key)).collect())
    }

    pub(crate) fn of(step: &Pipe) -> Dropped {
        Dropped { step: step.clone(), key: Elide::key(step) }
    }
}

/// What `Uses::lost_assignment` sees of each place in order: the closure that opens there (and
/// `usize::MAX`) or closes (and `None`), or the binding there and its innermost closure; and the
/// closures open.
type Visit<'v> = dyn FnMut(Option<usize>, &[usize], Option<usize>) + 'v;

const VALUE: &str = "variable";
const FUNCTION: &str = "function variable";

impl Uses {
    fn walk(&mut self, p: &Pipe) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.walk(p));
        }
        match p.at() {
            Some(w) => {
                let outer = self.at.replace(w.clone());
                self.walk_in(p);
                self.at = outer;
            }
            None => self.walk_in(p),
        }
    }

    fn walk_in(&mut self, p: &Pipe) {
        match p {
            Pipe::App(Fun::Open(_), _) => self.walk_in(&super::ast::chosen(p).expect("a name chosen")),
            Pipe::App(Fun::Builtin(b), args) => self.app(b, args),
            Pipe::Bind(Slot::Local(r, Holds::Value), p, ..) => {
                self.walk(p);
                self.bound(*r);
                if let Some(i) = Joins::step(p).last {
                    self.idle_assign.push(var(i).shown());
                }
            }
            Pipe::Var(Slot::Local(r, Holds::Value), _) => self.read(*r),
            Pipe::Var(Slot::Local(r, Holds::Fn(..)), _) => self.read_as(*r, FUNCTION),
            Pipe::Bind(Slot::Local(r, Holds::Fn(t, _)), p, cell, _) => {
                let start = self.bound.len();
                self.walk(p);
                if t.reads_given() && !super::ast::is_given(p) && !cell.held().is_some_and(|h| h.once) {
                    self.closures.push((*r, start..self.bound.len()));
                    self.closures_at.push(self.at.clone());
                }
                self.bound_as(*r, FUNCTION);
            }
            Pipe::Bind(x, v, ..) => {
                self.walk(v);
                self.slot(x);
            }
            Pipe::Tuple(ps, ..) | Pipe::Bracket(ps, ..) => ps.iter().for_each(|q| self.walk(q)),
            Pipe::Unpack(slots, e, _) => {
                self.walk(e);
                slots.iter().for_each(|x| self.slot(x));
            }
            Pipe::Seq(ps) => self.seq(ps),
            // A pipeline argument runs with the caller's local variables, at any point of the call
            // and any number of times.
            Pipe::App(Fun::Def(c), args) => {
                if let Some(p) = args.get(c.def.sig.params.len()).filter(|_| c.def.step()) {
                    match c.def.in_ty() {
                        crate::types::Ty::Fn(..) => self.maybe(p),
                        _ => self.arg(|u| u.walk(p)),
                    }
                }
                self.call_args(c, args);
            }
            Pipe::Var(Slot::Param(..), _) => {}
            // The arguments of a function value run where it is applied.
            Pipe::Apply(x, args) => {
                self.walk(&Pipe::Var(x.clone(), Default::default()));
                args.iter().for_each(|q| self.arg(|u| u.walk(q)));
            }
            _ => {}
        }
    }

    /// The local variables a binding to `x` binds.
    fn slot(&mut self, x: &Slot) {
        x.leaves(&mut |x| match x {
            Slot::Local(r, Holds::Value) => self.bound(*r),
            Slot::Local(r, Holds::Fn(..)) => self.bound_as(*r, FUNCTION),
            _ => {}
        });
    }

    /// The steps `ps` of a sequence.
    fn seq(&mut self, ps: &[Pipe]) {
        // Each with the step written it is in: two of one `@inline` call are its body's to report.
        let mut pending: Vec<(usize, usize)> = Vec::new();
        let mut last = None;
        for (k, p) in ps.iter().enumerate() {
            let j = Joins::step(p);
            for (i, reads) in &j.first {
                if *reads {
                    pending.retain(|(v, _)| v != i);
                }
                self.assigned(&mut pending, *i, k);
            }
            if j.other {
                pending.clear();
                j.after.iter().for_each(|i| self.assigned(&mut pending, *i, k));
            }
            if !j.first.is_empty() || j.other {
                last = j.last;
            }
        }
        ps.iter().for_each(|p| self.walk(p));
        if let Some(i) = last {
            self.idle_assign.push(var(i).shown());
        }
    }

    /// `f` on an argument of a call: what it binds counts in it only, since the call may not
    /// run it, or run it after the others.
    fn arg(&mut self, f: impl FnOnce(&mut Self)) {
        let n = self.saved.len();
        f(self);
        self.saved.truncate(n);
    }

    /// `f`, with the local variables bound as local names (`names::hiding`).
    fn under_names<R>(&self, f: impl FnOnce() -> R) -> R {
        let mut all = crate::hash::ListSet::default();
        all.extend(self.bound.iter().map(|n| n.written_sym()));
        crate::parse::names::hiding(all, f)
    }

    /// A call of `b`, by its signature alone: a function argument may run any number of times
    /// or not at all, a value argument runs once.
    fn app(&mut self, b: &crate::host::builtins::BuiltinRef, args: &[Pipe]) {
        if let Some(c) = crate::types::sums::cases(b) {
            if c.idle && args.len() >= c.branches.len() {
                let shown = self.under_names(|| show(&Pipe::App(Fun::Builtin(b.clone()), args.into())));
                self.idle_cases.push(shown);
            }
            if let Some(x) = args.get(c.branches.len()) {
                self.arg(|u| u.walk(x));
            }
            let (before, n) = (std::mem::take(&mut self.pending), self.reads.len());
            // The binding a pattern makes and the body are no sequence written (`Judge::branch`).
            args.iter().zip(&c.branches).for_each(|(a, br)| {
                self.arg(|u| match a {
                    Pipe::Seq(ps) if br.binds => ps.iter().for_each(|q| u.walk(q)),
                    a => u.walk(a),
                })
            });
            self.pending = self.unread_since(before, n);
            return;
        }
        if crate::types::sums::changes(b).is_some() {
            return self.arg(|u| args.iter().for_each(|a| u.walk(a)));
        }
        if let Some(k) = b.last_at(args) {
            self.arg(|u| u.walk(&args[k]));
            return self.app(b, &args[..k]);
        }
        for (i, a) in args.iter().enumerate() {
            match b.sig.param(i) {
                Some(p) if p.ty.is_step() => self.maybe(a),
                _ => self.arg(|u| u.walk(a)),
            }
        }
    }

    fn call_args(&mut self, c: &Call, args: &[Pipe]) {
        use crate::types::Ty;
        // An `@inline` call evaluates each value argument once, in order, in the sequence it is in.
        let once = c.def.inline && !c.def.step();
        for (a, p) in args.iter().zip(&c.def.params) {
            match &p.ty {
                Ty::Fn(..) => self.maybe(a),
                _ if once => self.walk(a),
                _ => self.arg(|u| u.walk(a)),
            }
        }
    }

    /// The global variable `i` assigned by the step written `k`.
    fn assigned(&mut self, pending: &mut Vec<(usize, usize)>, i: usize, k: usize) {
        match pending.iter_mut().find(|(j, _)| *j == i) {
            Some((_, at)) => {
                if *at != k {
                    let n = self.under_names(|| var(i).shown());
                    self.reassigned.push(n);
                }
                *at = k;
            }
            None => pending.push((i, k)),
        }
    }

    /// A function argument `p`, which may run any number of times or not at all: a binding in
    /// `p` does not make an earlier one dead (`t = id |> (if c (t = id) id)` keeps a default),
    /// nor is it pending after the call.
    fn maybe(&mut self, p: &Pipe) {
        let (before, n) = (std::mem::take(&mut self.pending), self.reads.len());
        self.arg(|u| u.walk(p));
        self.pending = self.unread_since(before, n);
    }

    /// `pending` without the variables read since `reads` held `n`.
    fn unread_since(&self, mut pending: rustc_hash::FxHashSet<Name>, n: usize) -> rustc_hash::FxHashSet<Name> {
        match pending.len() < self.reads.len() - n {
            true => pending.retain(|r| self.last_read.get(r).is_none_or(|&at| at < n)),
            false => self.reads[n..].iter().for_each(|r| {
                pending.remove(r);
            }),
        }
        pending
    }

    fn bound(&mut self, r: Name) {
        self.saved.push(r);
        self.bound.push(r);
        if !self.pending.insert(r) {
            self.dead.push(r);
        }
    }

    fn seen(&mut self, r: Name) {
        self.last_read.insert(r, self.reads.len());
        self.reads.push(r);
        self.pending.remove(&r);
    }

    fn bound_as(&mut self, r: Name, kind: &'static str) {
        self.kinds.entry(r).or_insert(kind);
        self.bound(r);
    }

    fn read_as(&mut self, r: Name, kind: &'static str) {
        self.kinds.entry(r).or_insert(kind);
        self.read(r);
    }

    /// A function variable whose closure assigns a variable that the run it is bound in binds
    /// too, and that variable: the closure holds a copy, so the assignment is lost.
    /// A binding at `j` inside a closure counts for the closures around it below the outermost
    /// run, of those around it, whose own bindings (not those of its closures) bind that name too.
    fn lost_assignment(&self) -> Option<(Name, Name, Option<Written>)> {
        let n = self.bound.len();
        // The closures that bind something, outer ones first where they start at one place.
        let mut order: Vec<usize> = (0..self.closures.len()).filter(|&k| !self.closures[k].1.is_empty()).collect();
        order.sort_by_key(|&k| (self.closures[k].1.start, std::cmp::Reverse(self.closures[k].1.end)));
        // Each binding's innermost closure (`None` for the run itself), found by a sweep.
        let sweep = |each: &mut Visit| {
            let (mut open, mut next) = (Vec::new(), 0);
            for i in 0..=n {
                while open.last().is_some_and(|&k: &usize| self.closures[k].1.end <= i) {
                    let k = open.pop().expect("an open closure");
                    each(Some(k), &open, None);
                }
                if i == n {
                    break;
                }
                while next < order.len() && self.closures[order[next]].1.start == i {
                    open.push(order[next]);
                    each(Some(order[next]), &open, Some(usize::MAX));
                    next += 1;
                }
                each(open.last().copied(), &open, Some(i));
            }
        };
        // The names each run binds itself: the closures' and, last, the outermost run's.
        let top = self.closures.len();
        let mut own: Vec<rustc_hash::FxHashSet<Name>> = (0..=top).map(|_| Default::default()).collect();
        sweep(&mut |k, _, at| {
            if let Some(i) = at.filter(|&i| i != usize::MAX) {
                own[k.unwrap_or(top)].insert(self.bound[i]);
            }
        });
        // For each name, the depths of the runs around the binding swept that bind it themselves.
        let mut depths: crate::hash::FastMap<Name, Vec<usize>> = Default::default();
        for r in &own[top] {
            depths.entry(*r).or_default().push(0);
        }
        let mut first: Vec<Option<usize>> = vec![None; self.closures.len()];
        let mut skip: Vec<usize> = vec![0];
        sweep(&mut |k, open, at| match (k, at) {
            (Some(k), Some(usize::MAX)) => {
                skip.push(open.len());
                for r in &own[k] {
                    depths.entry(*r).or_default().push(open.len());
                }
            }
            (Some(k), None) => {
                skip.pop();
                for r in &own[k] {
                    depths.get_mut(r).expect("a name bound").pop();
                }
            }
            (_, Some(j)) => {
                let outermost = depths[&self.bound[j]][0];
                let find = |skip: &mut Vec<usize>, mut e: usize| {
                    let mut path = Vec::new();
                    while skip[e] != e {
                        path.push(e);
                        e = skip[e];
                    }
                    path.into_iter().for_each(|p| skip[p] = e);
                    e
                };
                let mut e = find(&mut skip, open.len());
                while e > outermost {
                    first[open[e - 1]] = Some(j);
                    skip[e] = e - 1;
                    e = find(&mut skip, e - 1);
                }
            }
            _ => {}
        });
        self.closures.iter().zip(&first).zip(&self.closures_at).find_map(|(((f, _), j), at)| j.map(|j| (*f, self.bound[j], at.clone())))
    }

    /// What `r` is, for messages: a value variable unless bound or read as another kind.
    pub(crate) fn kind(&self, r: Name) -> &'static str {
        self.kinds.get(&r).copied().unwrap_or(VALUE)
    }

    /// `kind` of the variable written `r`.
    pub(crate) fn kind_text(&self, r: &str) -> &'static str {
        Sym::find(r).and_then(|s| self.kinds.get(&Name::from(s))).copied().unwrap_or(VALUE)
    }

    fn read(&mut self, r: Name) {
        self.seen(r);
        if self.unsaved.is_none() && !self.saved.has(&r) {
            self.unsaved = Some(r);
            self.unsaved_at = self.at.clone();
        }
    }
}

/// Whether `e` reads the variable at `i`.
fn reads_var(e: &Pipe, i: usize) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| reads_var(e, i));
    }
    let list = |p: &Pipe| matches!(p, Pipe::Var(Slot::Local(_, Holds::Value) | Slot::Param(..), _));
    match e {
        Pipe::Var(Slot::Global(j), _) => *j == i,
        Pipe::App(Fun::Open(_), _) => reads_var(&super::ast::chosen(e).expect("a name chosen"), i),
        Pipe::App(Fun::Builtin(b), cs) => match b.last_at(cs) {
            Some(k) => !list(&cs[k]) && (!cs[k].picks() || reads_var(&cs[k], i)) || cs[..k].iter().any(|c| reads_var(c, i)),
            None => cs.iter().any(|c| reads_var(c, i)),
        },
        Pipe::Seq(ps) => !matches!(&ps[..ps.len() - 1], [p] if list(p)) || reads_var(&ps[ps.len() - 1], i),
        Pipe::App(Fun::Def(c), args) => {
            let num = args.iter().zip(&c.def.params).filter(|(_, p)| !matches!(p.ty, crate::types::Ty::Fn(..)));
            args.get(c.def.params.len()).is_some_and(|p| !list(p)) || num.into_iter().any(|(e, _)| reads_var(e, i))
        }
        _ => false,
    }
}

/// Whether evaluating `e` gives the same value wherever the variables have the same values,
/// and does nothing else: literals, reads of global variables, value variables and parameters
/// (a parameter's argument is judged at the call), tuples, operators, calls of `@pure`
/// built-ins and of functions whose bodies are pure, all on pure arguments. A late-bound
/// function is judged by its definition in `defs`.
#[cfg(test)]
pub(crate) fn pure(e: &Pipe, defs: &[std::sync::Arc<super::defs::Def>]) -> bool {
    Pure::default().pure_in(e, defs, &mut Vec::new(), false)
}

/// `pure` for the body of a function that runs on its own, whose local variables are its own.
pub(crate) fn pure_body(e: &Pipe, defs: &[std::sync::Arc<super::defs::Def>]) -> bool {
    Pure::default().pure_in(e, defs, &mut Vec::new(), true)
}

/// Whether `x` is a local renamed apart for the expression that binds it (a branch of a `case`),
/// which nothing outside that expression reads.
fn own_local(x: &Slot) -> bool {
    match x {
        Slot::Local(n, _) => n.is_fresh(),
        Slot::Names(..) | Slot::Carried(..) => !x.any(&mut |n| !n.is_fresh()),
        _ => false,
    }
}

/// `pure_in` of the nodes asked so far, for a pass in which no cell of a call and no definition
/// changes.
#[derive(Default)]
struct Pure {
    /// `pure_in` by `run`: false wherever found, true where found with no definition assumed pure.
    pure: [super::ast::Facts<bool>; 2],
}

impl Pure {
    fn pure_in(&mut self, e: &Pipe, defs: &[std::sync::Arc<super::defs::Def>], seen: &mut Vec<*const super::defs::Def>, run: bool) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.pure_in(e, defs, seen, run));
        }
        if let Some(b) = self.pure[run as usize].get(e) {
            return b;
        }
        let sure = seen.is_empty();
        let b = match e {
            Pipe::Lit(_) | Pipe::Name(_) => true,
            Pipe::Var(Slot::Global(_) | Slot::Local(_, Holds::Value) | Slot::Param(..), _) => true,
            Pipe::Var(_, _) => false,
            Pipe::Seq(ps) | Pipe::Tuple(ps, ..) => ps.iter().all(|q| self.pure_in(q, defs, seen, run)),
            Pipe::Bracket(ps, _, b) => b.empty.sig.pure && b.push.sig.pure && ps.iter().all(|q| self.pure_in(q, defs, seen, run)),
            Pipe::App(Fun::Open(_), _) => self.pure_in(&super::ast::chosen(e).expect("a name chosen"), defs, seen, run),
            Pipe::App(Fun::Builtin(b), args) => b.sig.pure && args.iter().all(|q| self.pure_in(q, defs, seen, run)),
            Pipe::App(Fun::Def(c), args) => {
                let d = c.latest_def(defs);
                if !args.iter().all(|q| self.pure_in(q, defs, seen, run)) {
                    false
                } else if seen.contains(&std::sync::Arc::as_ptr(d)) {
                    true
                } else {
                    seen.push(std::sync::Arc::as_ptr(d));
                    self.pure_in(&d.body, defs, seen, run || !d.inline)
                }
            }
            Pipe::Apply(..) => false,
            Pipe::Bind(x, q, ..) if run && matches!(x, Slot::Local(..)) || own_local(x) => self.pure_in(q, defs, seen, run),
            Pipe::Unpack(xs, q, _) if run || xs.iter().all(own_local) => self.pure_in(q, defs, seen, run),
            Pipe::Bind(..) | Pipe::Unpack(..) => false,
        };
        if !b || sure {
            self.pure[run as usize].put(e, b);
        }
        b
    }
}
