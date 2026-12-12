//! The answers of the judgement against those of the check in charge. Where they differ a line is
//! added to the file `TENON_JUDGE` names.

use super::end::{Scope, checked};
use super::*;
use crate::sema::ast::{Told, stage};
use crate::sema::flow::{DefTypes, TopLocal};
use crate::sema::solve::Outcome;
use std::io::Write as _;

/// What the value of the last top-level statement is for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Last {
    Dropped,
    /// It is written by its `show`.
    Shown,
    /// It is, or it is written as its type where it holds a function value.
    ShownOrType,
    /// It is a function variable, which is written by no `show`.
    Function,
}

struct Found<'a> {
    scope: &'a Scope,
    solver: &'a Solver,
}

impl Found<'_> {
    fn convert(&self, id: Id) -> Option<String> {
        match self.solver.outcome(id) {
            Outcome::Convert(u) => Some(self.scope.defs[self.scope.converts[u.def]].full().to_string()),
            Outcome::Constant(id) => self.convert(*id),
            _ => None,
        }
    }

    /// How the value before goes on at each node, and each argument, where that is not what the check
    /// wrote there.
    fn sites(&self, j: &Judge) -> Vec<String> {
        let mut out = Vec::new();
        let role = |r: &Option<Arc<crate::sema::ast::RoleCall>>| r.as_ref().map(|r| r.def.full().to_string());
        let mut differ = |what: &str, was: Option<String>, now: Option<String>| {
            if was != now {
                let show = |r: Option<String>| r.unwrap_or_else(|| "none".into());
                out.push(format!("{what} was {} now {}", show(was), show(now)));
            }
        };
        for (id, f) in &j.made {
            match (f, self.solver.outcome(*id)) {
                (For::Feed(c), Outcome::Join(u, puts)) => {
                    let joint = c.joint();
                    let by = &self.scope.defs[self.scope.junctions[u.def]];
                    let was = joint.and_then(|j| role(&j.junction));
                    // None, where the step is the function itself, is as one that applies it.
                    if was.is_some() || !crate::sema::select::applies(by) {
                        differ("junction", was, Some(by.full().to_string()));
                    }
                    differ("convert", joint.and_then(|j| role(&j.convert)), puts[0].and_then(|p| self.convert(p)));
                }
                (For::Expr(c, cells), Outcome::Join(u, puts)) => {
                    let joint = c.joint();
                    differ("junction of an expression", joint.and_then(|j| role(&j.junction)), Some(self.scope.defs[self.scope.junctions[u.def]].full().to_string()));
                    for (c, p) in cells.iter().zip(puts.iter()) {
                        let was = c.and_then(|c| c.joint()).and_then(|j| role(&j.convert));
                        differ("convert in an expression", was, p.and_then(|p| self.convert(p)));
                    }
                }
                (For::Arg(c, k), _) => {
                    let now = self.convert(*id);
                    let was = match *k == Told::FEED {
                        true => c.joint().and_then(|j| role(&j.convert)),
                        // The last argument written goes as the value before does.
                        false => role(&c.wrap_arc(*k)).or_else(|| c.joint().filter(|j| now.is_some() && j.junction.is_none()).and_then(|j| role(&j.convert))),
                    };
                    differ("argument", was, now);
                }
                _ => {}
            }
        }
        out
    }
}

/// Adds a line to the file that takes the differences.
fn note(kind: &str, what: &str, found: &str) {
    let Some(f) = std::env::var_os("TENON_JUDGE") else { return };
    let line = format!("{kind}\t{what}\t{found}\n").replace(['\r', '\x0c'], "");
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(f) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Reads the top-level steps `ps` again (`steps`) and compares what comes of it with what the check
/// wrote, or with its error `was`.
pub(crate) fn tops(locals: &[TopLocal], previous: Option<&Ty>, ps: Vec<&Pipe>, last: Last, was: Option<&String>) {
    if ps.is_empty() || std::env::var_os("TENON_JUDGE").is_none() {
        return;
    }
    let scope = Scope::now();
    let text = format!("top {}", ps.iter().map(|p| stage(p)).collect::<Vec<_>>().join(" ;; "));
    let mut solver = Solver::new(scope.roles.clone());
    let mut j = steps(&mut solver, locals, previous, &ps);
    j.shows(last);
    let wrong = j.solved(&mut solver).map_err(|w| w[0].1.clone()).and_then(|()| unmet(&j, &solver));
    match (was, wrong) {
        (Some(_), Err(_)) => return note("refused", &text, ""),
        (None, Err(e)) => return note("only new refuses", &text, &e),
        (Some(e), Ok(())) => return note("only old refuses", &text, e),
        (None, Ok(())) => {}
    }
    if let Err(e) = one_by_one(&scope, locals, previous, &ps, last) {
        note("one by one", &text, &e);
    }
    ps.iter().for_each(|p| marked(&[], None, p, &text));
    let sites = Found { scope: &scope, solver: &solver }.sites(&j);
    match sites.is_empty() {
        true => note("same", "", &j.made.len().to_string()),
        false => note("choice", &text, &sites.join(", ")),
    }
}

/// The first thing the needs of the functions read lack.
fn unmet(j: &Judge, s: &Solver) -> Result<(), String> {
    (0..j.own.len().max(1)).flat_map(|k| j.obligations(s, k)).try_for_each(|ob| crate::types::traits::missing(&ob))
}

/// The steps `ps` each read and solved alone, on the variables and the value those before leave,
/// whose types nothing after them tells.
fn one_by_one(scope: &Scope, locals: &[TopLocal], previous: Option<&Ty>, ps: &[&Pipe], last: Last) -> Result<(), String> {
    let mut locals = locals.to_vec();
    let mut previous = previous.cloned();
    for (n, p) in ps.iter().enumerate() {
        let mut s = Solver::new(scope.roles.clone());
        let mut j = steps(&mut s, &locals, previous.as_ref(), std::slice::from_ref(p));
        if n + 1 == ps.len() {
            j.shows(last);
        }
        j.solved(&mut s).map_err(|w| w[0].1.clone())?;
        unmet(&j, &s)?;
        let mut w = s.written(0);
        for (x, v) in &j.scopes[0].vars {
            let t = w.ty(*v);
            if t.has_vars() {
                return Err(format!("{x} holds {t}: write {x}:TYPE"));
            }
            match locals.iter_mut().find(|(y, ..)| y == x) {
                Some(l) => l.1 = t,
                None => locals.push((*x, t, false)),
            }
        }
        previous = j.left.map(|v| w.ty(v.ty));
        if previous.as_ref().is_some_and(Ty::has_vars) && ps.get(n + 1).is_some_and(|p| Marks::of(&[], None, Vec::new(), p).0.reads) {
            return Err(format!("a value of type {} left", previous.expect("a value")));
        }
    }
    Ok(())
}

/// Reads `group` again and compares what comes of it with `was`.
pub(crate) fn defs(read: &[DefCheck], was: &Result<Vec<DefTypes>, String>) {
    if std::env::var_os("TENON_JUDGE").is_none() {
        return;
    }
    let scope = Scope::now();
    let shown = |d: &DefCheck| {
        let names: Vec<String> = d.names.iter().zip(d.params).map(|(n, t)| t.as_ref().map_or(n.to_string(), |t| format!("{n}:{t}"))).collect();
        format!("{} {names:?} = {}", d.what, stage(d.body))
    };
    let names = read.iter().map(shown).collect::<Vec<_>>().join(" ;; ");
    let lacks = |t: &DefTypes| t.obs.iter().find_map(|ob| crate::types::traits::missing(ob).err());
    let was = match was {
        Ok(was) => was.iter().find_map(lacks).map_or(Ok(was), Err),
        Err(e) => Err(e.clone()),
    };
    let was = was.map(|was| was.iter().map(|t| signature(&t.params, &t.last, &t.result)).collect::<Vec<_>>());
    checked(&scope, read, |s, j, r| {
        let r = r.and_then(|()| unmet(j, s).map_err(|e| vec![(u32::MAX, e)]));
        let was = match (was, r) {
            (Ok(was), Ok(())) => was,
            (Err(_), Err(_)) => return note("refused", &names, ""),
            (Ok(was), Err(w)) => return note("only new refuses", &names, &format!("{} | {}", was.join(" ;; "), w[0].1)),
            (Err(e), Ok(())) => return note("only old refuses", &names, &format!("{} | {e}", signatures(s, j).join(" ;; "))),
        };
        let now = signatures(s, j);
        again(&scope, read, s, j, &names);
        if was != now {
            return note("signature", &names, &format!("was {} now {}", was.join(" ;; "), now.join(" ;; ")));
        }
        if let [d] = read {
            marked(&j.own, Some(d), d.body, &names);
        }
        let sites = Found { scope: &scope, solver: s }.sites(j);
        match sites.is_empty() {
            true => note("same", "", &j.made.len().to_string()),
            false => note("choice", &names, &format!("{} | {}", now.join(" ;; "), sites.join(", "))),
        }
    })
}

/// Compares the marks of the nodes of `p`, which the check read, with what they are after it: whether
/// they read the value before where every type is written, as a name without one is read by its uses.
fn marked(own: &[Own], def: Option<&DefCheck>, p: &Pipe, names: &str) {
    let mut now = crate::sema::check::Previous::default();
    let typed = own.iter().all(|o| o.def.params.iter().all(Option::is_some));
    let mut tell = |p: &Pipe, m: marks::Mark| {
        let gives = now.kind(p) != crate::interp::eval::StepKind::Nothing;
        if gives != m.gives && !matches!(p, Pipe::Name(_)) {
            note("marks", names, &format!("{} gives {gives}", stage(p)));
        }
        let reads = now.uses(p);
        if typed && reads != m.reads && !matches!(p, Pipe::Var(_)) {
            note("marks", names, &format!("{} reads {reads}", stage(p)));
        }
    };
    Marks::each(own, def, p, &mut tell);
}

/// Reads `read` once more with the types found written for its parameters, which is to find the same.
fn again(scope: &Scope, read: &[DefCheck], s: &Solver, j: &Judge, names: &str) {
    if read.iter().all(|d| d.params.iter().all(Option::is_some)) {
        return;
    }
    let params: Vec<_> = (0..read.len()).map(|k| j.written(s, k)).collect();
    let typed: Vec<DefCheck> = read.iter().zip(&params).map(|(d, params)| DefCheck { params, link: true, ..*d }).collect();
    let mut t = Solver::new(scope.roles.clone());
    let mut k = group(&mut t, &typed);
    let was = signatures(s, j);
    let now = match k.solved(&mut t) {
        Err(w) => vec![format!("error: {}", w[0].1)],
        Ok(()) => signatures(&t, &k),
    };
    if was != now {
        note("written out", names, &format!("{} now {}", was.join(" ;; "), now.join(" ;; ")));
    }
}

fn signature(params: &[Ty], last: &Ty, result: &Ty) -> String {
    Ty::Tuple(params.iter().chain([last, result]).cloned().collect()).to_string()
}

fn signatures(s: &Solver, j: &Judge) -> Vec<String> {
    let one = |o: &Own| {
        let mut w = s.written(0);
        let params: Vec<Ty> = o.params.iter().map(|t| w.ty(*t)).collect();
        let last = o.last.map_or(Ty::Nothing, |t| w.ty(t));
        signature(&params, &last, &w.ty(o.result))
    };
    j.own.iter().map(one).collect()
}

impl Judge<'_> {
    /// Notes what the value the last statement leaves is to have.
    fn shows(&mut self, last: Last) {
        use crate::types::traits::{Core, core};
        let cell: &'static Cell = Box::leak(Box::default());
        if let (Last::Shown, Some(v), Some(t)) = (last, self.left, core(Core::Show)) {
            let full = t.full_name();
            self.needs.push((0, cell, Need::Trait(t, v.ty, full)));
        }
        if last == Last::Function {
            self.wrong.push((u32::MAX, "a function variable has no show"));
        }
    }
}
