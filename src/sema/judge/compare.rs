//! The answers of the judgement against those of the check in charge. Where they differ a line is
//! added to the file `TENON_JUDGE` names.

use super::*;
use crate::sema::ast::{Told, stage};
use crate::sema::defs::Def;
use crate::sema::flow::{DefTypes, TopLocal};
use crate::sema::solve::{Outcome, Roles};
use std::io::Write as _;

struct Found {
    roles: Arc<[Arc<Def>]>,
    junctions: Vec<usize>,
    converts: Vec<usize>,
    solver: Solver,
}

impl Found {
    fn new() -> Found {
        let roles = crate::sema::select::roles();
        let (r, junctions, converts) = Roles::of(&roles);
        Found { roles, junctions, converts, solver: Solver::new(std::rc::Rc::new(r)) }
    }

    /// The first thing wrong, with its place, and an implementation no function has that is needed.
    fn solved(&mut self, j: &mut Judge) -> (Option<(u32, String)>, Option<String>) {
        let solved = self.solver.solve(j);
        let mut wrong: Vec<(u32, String)> = j.wrong.iter().map(|(i, e)| (*i, e.to_string())).collect();
        let mut w = self.solver.written(0);
        let held = j.values.iter().filter(|(_, t)| matches!(self.solver.types.head(*t), Some(Con::Fn)));
        wrong.extend(held.map(|(i, t)| (*i, format!("holds the function {}", w.ty(*t)))));
        let mut needs = Vec::new();
        for (_, _, n) in &j.needs {
            if let Need::Trait(t, of) = n
                && let ty @ Ty::Fn(..) = w.ty(*of)
                && !crate::types::traits::has(t, &ty)
            {
                needs.push(format!("no {} of {ty}", t.name));
            }
        }
        for o in &j.own {
            if w.ty(o.result).no_result() {
                wrong.push((u32::MAX, "a function without a result given".into()));
            }
        }
        wrong.extend(solved.err().unwrap_or_default().iter().map(|e| (e.at, fault(&mut w, &e.fault))));
        (wrong.into_iter().min_by_key(|(i, _)| *i), needs.pop())
    }

    fn convert(&self, id: Id) -> Option<String> {
        match self.solver.outcome(id) {
            Outcome::Convert(u) => Some(self.roles[self.converts[u.def]].full().to_string()),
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
                    differ("junction", joint.and_then(|j| role(&j.junction)), Some(self.roles[self.junctions[u.def]].full().to_string()));
                    differ("convert", joint.and_then(|j| role(&j.convert)), puts[0].and_then(|p| self.convert(p)));
                }
                (For::Expr(c, cells), Outcome::Join(u, puts)) => {
                    let joint = c.joint();
                    differ("junction of an expression", joint.and_then(|j| role(&j.junction)), Some(self.roles[self.junctions[u.def]].full().to_string()));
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

fn fault(w: &mut super::super::solve::Written, f: &super::super::solve::Fault) -> String {
    use super::super::solve::Fault;
    match f {
        Fault::Differ { have, want, .. } => format!("{} is not {}", w.ty(*have), w.ty(*want)),
        Fault::NoConvert { have, want } => format!("{} to {}", w.ty(*have), w.ty(*want)),
        Fault::Converts { have, want, .. } => format!("{} to {} by several", w.ty(*have), w.ty(*want)),
        Fault::NoJunction { from, readers } => format!("nothing hands {} to {}", w.ty(*from), readers.iter().map(|t| w.ty(*t).to_string()).collect::<Vec<_>>().join(" and ")),
        Fault::Junctions { from, readers, .. } => format!("several hand {} to {}", w.ty(*from), readers.iter().map(|t| w.ty(*t).to_string()).collect::<Vec<_>>().join(" and ")),
        Fault::Uses { uses, .. } => format!("used as {}", uses.iter().map(|(_, t)| w.ty(*t).to_string()).collect::<Vec<_>>().join(" and ")),
        Fault::Later { of } => format!("{} told too late", w.ty(*of)),
        Fault::Untold { given } => format!("nothing tells whether {} is a tuple", w.ty(*given)),
        Fault::UntoldPlace { .. } => "nothing tells whether a function is taken".into(),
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
pub(crate) fn tops(locals: &[TopLocal], previous: Option<&Ty>, ps: Vec<&Pipe>, was: Option<&String>) {
    if ps.is_empty() || std::env::var_os("TENON_JUDGE").is_none() {
        return;
    }
    let mut found = Found::new();
    let mut j = steps(&mut found.solver, locals, previous, &ps);
    let (wrong, needs) = found.solved(&mut j);
    let text = format!("top {}", ps.iter().map(|p| stage(p)).collect::<Vec<_>>().join(" ;; "));
    match (was, wrong) {
        (Some(_), w) if w.is_some() || needs.is_some() => note("refused", &text, ""),
        (None, Some((_, e))) => note("only new refuses", &text, &e),
        (Some(e), None) => note("only old refuses", &text, e),
        _ => {
            let sites = found.sites(&j);
            match sites.is_empty() {
                true => note("same", "", &j.made.len().to_string()),
                false => note("choice", &text, &sites.join(", ")),
            }
        }
    }
}

/// Reads `group` again and compares what comes of it with `was`.
pub(crate) fn defs(read: &[DefCheck], was: &Result<Vec<DefTypes>, String>) {
    if std::env::var_os("TENON_JUDGE").is_none() {
        return;
    }
    let mut found = Found::new();
    let mut j = group(&mut found.solver, read);
    let (wrong, needs) = found.solved(&mut j);
    let names = read.iter().map(|d| format!("{} {:?} = {}", d.what, d.names.iter().zip(d.params).map(|(n, t)| t.as_ref().map_or(n.to_string(), |t| format!("{n}:{t}"))).collect::<Vec<_>>(), stage(d.body))).collect::<Vec<_>>().join(" ;; ");
    let was = match (was, wrong) {
        (Ok(was), None) => was,
        (Err(_), _) if needs.is_some() => return note("refused", &names, ""),
        (Err(_), Some(_)) => return note("refused", &names, ""),
        (Ok(was), Some((_, e))) => {
            let sigs: Vec<String> = was.iter().map(|t| signature(&t.params, &t.last, &t.result)).collect();
            return note("only new refuses", &names, &format!("{} | {e}", sigs.join(" ;; ")));
        }
        (Err(e), None) => return note("only old refuses", &names, &format!("{} | {e}", signatures(&found, &j).join(" ;; "))),
    };
    let was: Vec<String> = was.iter().map(|t| signature(&t.params, &t.last, &t.result)).collect();
    let now = signatures(&found, &j);
    again(read, &found, &j, &names);
    if was != now {
        return note("signature", &names, &format!("was {} now {}", was.join(" ;; "), now.join(" ;; ")));
    }
    let sites = found.sites(&j);
    match sites.is_empty() {
        true => note("same", "", &j.made.len().to_string()),
        false => note("choice", &names, &format!("{} | {}", now.join(" ;; "), sites.join(", "))),
    }
}

/// Reads `read` once more with the types found written for its parameters, which is to find the same.
fn again(read: &[DefCheck], found: &Found, j: &Judge, names: &str) {
    if read.iter().all(|d| d.params.iter().all(Option::is_some)) {
        return;
    }
    let of = |d: &DefCheck, o: &Own| -> Vec<Option<Ty>> {
        let mut w = found.solver.written(0);
        let mut ps: Vec<Option<Ty>> = o.params.iter().map(|t| Some(w.ty(*t))).collect();
        if let (Some(i), Some(t)) = (d.lead, o.last) {
            ps.insert(i, Some(w.ty(t)));
        }
        ps
    };
    let params: Vec<_> = read.iter().zip(&j.own).map(|(d, o)| of(d, o)).collect();
    let typed: Vec<DefCheck> = read.iter().zip(&params).map(|(d, params)| DefCheck { params, link: true, ..*d }).collect();
    let mut other = Found::new();
    let mut k = group(&mut other.solver, &typed);
    let (was, now) = (signatures(found, j), match other.solved(&mut k).0 {
        Some((_, e)) => vec![format!("error: {e}")],
        None => signatures(&other, &k),
    });
    if was != now {
        note("written out", names, &format!("{} now {}", was.join(" ;; "), now.join(" ;; ")));
    }
}

fn signature(params: &[Ty], last: &Ty, result: &Ty) -> String {
    Ty::Tuple(params.iter().chain([last, result]).cloned().collect()).to_string()
}

fn signatures(found: &Found, j: &Judge) -> Vec<String> {
    let one = |o: &Own| {
        let mut w = found.solver.written(0);
        let params: Vec<Ty> = o.params.iter().map(|t| w.ty(*t)).collect();
        let last = o.last.map_or(Ty::Nothing, |t| w.ty(t));
        signature(&params, &last, &w.ty(o.result))
    };
    j.own.iter().map(one).collect()
}
