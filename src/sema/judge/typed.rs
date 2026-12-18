//! The rule that the types found for the parameters of a group, all written for them or those a printed
//! program writes, change nothing in how its bodies are read.

use crate::error::CheckError;
use super::check::DefTypes;
use super::end::Scope;
use super::faults::Faults;
use super::text::Text;
use super::*;
use crate::sema::core::draft::Draft;
use crate::sema::core::same::differ;

/// A parameter: the place of its function in the group and its own there.
type Param = (usize, usize);

/// What the types written change.
enum Change {
    /// The parameter at this node, where it is read as a value, is called on what stands before it, the
    /// value at the call or not.
    Called(u32, bool),
    /// This is wrong in the function.
    Wrong(CheckError),
    /// This node, in the function, is read in another way.
    Read(usize, u32),
    /// The `@inline` function reads the value at the call, by this node.
    AtCall(usize, u32),
}

pub(super) struct Typed<'j, 'a> {
    scope: &'j Scope,
    read: &'a [DefCheck<'a>],
    j: &'j Judge<'a>,
    s: &'j Solver,
    found: &'j [(DefTypes, Draft)],
    /// The types found for the parameters of each function, in the order of their names.
    types: Vec<Vec<Option<Ty>>>,
}

impl Judge<'_> {
    /// Whether the types found, once written, may change how a body is read: a reading waited for a type, a
    /// parameter read as a value is a function, or where a value goes told its type. All else is read by the
    /// text and the types written, and more known types only narrow what its constraints leave.
    pub(super) fn may_change(&self, s: &mut Solver) -> bool {
        !self.later.is_empty() || self.field_waited || self.alone_values.iter().any(|t| s.types.function(*t).is_some()) || s.told_by_use()
    }
}

impl<'j, 'a> Typed<'j, 'a> {
    /// Of the functions `read`, read as `j` and solved as `s`, whose types and bodies are `found`.
    pub(super) fn new(scope: &'j Scope, read: &'a [DefCheck<'a>], j: &'j Judge<'a>, s: &'j Solver, found: &'j [(DefTypes, Draft)]) -> Typed<'j, 'a> {
        let types = (0..read.len()).map(|k| j.written(s, k)).collect();
        Typed { scope, read, j, s, found, types }
    }

    /// An error where the types found, written, change how a body is read.
    pub(super) fn check(&self) -> Result<(), CheckError> {
        let all: Vec<Param> = self.read.iter().enumerate().flat_map(|(k, d)| (0..d.written.len()).map(move |n| (k, n))).filter(|p| self.open(*p)).collect();
        if all.is_empty() {
            return Ok(());
        }
        if let Some(c) = self.change(&all) {
            return Err(self.said(all, c));
        }
        // A printed program writes only those without type variables (`defs::def_head`).
        let printed: Vec<Param> = all.iter().copied().filter(|p| self.printed(*p)).collect();
        if printed.is_empty() || printed.len() == all.len() {
            return Ok(());
        }
        match self.change(&printed) {
            None => Ok(()),
            Some(c) => Err(self.said(printed, c)),
        }
    }

    /// Whether a printed program writes the type found for `p`.
    fn printed(&self, (k, n): Param) -> bool {
        self.read[k].printed && self.read[k].written[n].is_none() && self.types[k][n].as_ref().is_some_and(|t| !t.has_vars())
    }

    /// Whether `p` has a type to write that leaves it read as it is: not a type variable, which says nothing
    /// of that, nor that of a function where `_` is written, which is a value.
    fn open(&self, (k, n): Param) -> bool {
        match (&self.read[k].written[n], &self.types[k][n]) {
            (_, Some(Ty::Var(_))) => false,
            (Some(w), t) if w.is_hole() => !matches!(t, Some(Ty::Fn(..))),
            (w, _) => w.as_ref().is_none_or(Ty::has_vars),
        }
    }

    /// What the types found of the parameters `of` change, where they alone are written.
    fn change(&self, of: &[Param]) -> Option<Change> {
        let mut written: Vec<_> = self.read.iter().map(|d| (d.params.to_vec(), d.written.to_vec())).collect();
        for (k, n) in of {
            let t = &self.types[*k][*n];
            (written[*k].0[*n], written[*k].1[*n]) = (t.clone(), t.clone());
        }
        let typed: Vec<DefCheck> = self.read.iter().zip(&written).map(|(d, (params, written))| DefCheck { params, written, link: true, ..*d }.typed()).collect();
        let mut s = Solver::new(self.scope.roles.clone());
        let mut j = group(&mut s, &typed);
        let r = j.solved(&mut s, self.scope);
        let reads = |d: &DefCheck| d.last != Some(&Ty::Nothing);
        let at_call = self.read.iter().zip(&typed).position(|(a, b)| !reads(a) && reads(b));
        let changed = match (at_call, r) {
            (Some(k), _) => Change::AtCall(k, reader(&j, &s, k)),
            (None, Err(e)) => Change::Wrong(e),
            (None, Ok(())) => {
                let again = j.found(&s, self.scope);
                let mut all = self.found.iter().zip(&again).enumerate();
                all.find_map(|(k, ((_, a), (_, b)))| match a.params.len() == b.params.len() {
                    true => differ(a, b).map(|at| Change::Read(k, at.unwrap_or(j.texts[k].0))),
                    false => Some(Change::AtCall(k, reader(&j, &s, k))),
                })?
            }
        };
        let before: rustc_hash::FxHashSet<u32> = self.j.called.iter().map(|(i, _)| *i).collect();
        let called = j.called.iter().filter(|(i, _)| !before.contains(i)).min();
        Some(called.map_or(changed, |(i, at_call)| Change::Called(*i, *at_call)))
    }

    /// The fewest of `of`, whose types change `c`, that do, and what they change.
    fn fewest(&self, mut of: Vec<Param>, mut c: Change) -> (Vec<Param>, Change) {
        let mut size = of.len().div_ceil(2);
        loop {
            let mut k = 0;
            while k < of.len() {
                let mut left = of.clone();
                left.drain(k..(k + size).min(of.len()));
                let part = if left.is_empty() { None } else { self.change(&left) };
                match part {
                    Some(d) => (of, c) = (left, d),
                    None => k += size,
                }
            }
            if size == 1 {
                break;
            }
            size = size.div_ceil(2);
        }
        (of, c)
    }

    /// The error of the change `c` that the types of `of` make, about the node it names.
    fn said(&self, of: Vec<Param>, c: Change) -> CheckError {
        let (of, c) = self.fewest(of, c);
        let mut faults = Faults::new(self.j, self.s, self.scope);
        let them = if of.len() == 1 { "it" } else { "them" };
        let (k, e, at) = match c {
            Change::Called(i, at_call) => {
                let (k, e) = faults.called(i, at_call);
                return CheckError::about(faults.place(i), format!("{}: {e}", self.read[k].what));
            }
            Change::Wrong(e) => {
                let at = e.place().cloned();
                let e = e.into_message();
                match self.read.iter().position(|d| e.strip_prefix(d.what).is_some_and(|e| e.starts_with(": "))) {
                    Some(k) => (k, e[self.read[k].what.len() + 2..].to_string(), at),
                    None => (of[0].0, e, at),
                }
            }
            Change::Read(k, i) => (k, format!("{} is read in another way: write {them}", faults.stage(i)), faults.place(i).cloned()),
            Change::AtCall(k, i) => (k, format!("{} reads the value at the call: write {them}", faults.stage(i)), faults.place(i).cloned()),
        };
        let names = of.iter().map(|(j, n)| {
            let t = format!("{}:{}", self.read[*j].names[*n], self.types[*j][*n].as_ref().expect("a type found").writable());
            if *j == k { t } else { format!("{t} in {}", self.read[*j].what) }
        });
        let names = names.collect::<Vec<_>>().join(" and ");
        let found = if of.len() == 1 { "the type found for it" } else { "the types found for them" };
        // It asks for the type of another one, which tells nothing alone.
        let too = if e.ends_with(":TYPE") { format!(" and {names}") } else { String::new() };
        CheckError::about(at.as_ref(), format!("{}: with {names} written, {found}, {e}{too}", self.read[k].what))
    }
}

/// The innermost node of the body `k`, as `j` and `s` read it, that reads the value at the call.
fn reader(j: &Judge, s: &Solver, k: usize) -> u32 {
    let (text, (mut i, mut p)) = (Text::of(j), j.texts[k]);
    loop {
        let mut parts = text.parts(i, p);
        if matches!(p, Pipe::Seq(_)) {
            let to = parts.iter().position(|(i, _)| j.mark(*i).gives).map_or(parts.len(), |n| n + 1);
            parts.truncate(to);
        }
        let reads = |n: usize, i: u32, q: &Pipe| {
            let m = j.mark(i);
            match p {
                Pipe::Seq(_) => m.reads.any(),
                Pipe::Tuple(_, _, None) | Pipe::Bracket(..) if matches!(q, Pipe::Var(_, _)) => false,
                _ => (m.reads.any() || !m.gives) && !takes_function(j, s, k, p, n) && !j.whole.contains(&i) && !j.places.iter().any(|(at, _)| *at == i),
            }
        };
        match parts.iter().enumerate().find(|(n, (i, q))| reads(*n, *i, q)) {
            Some((_, (at, q))) => (i, p) = (*at, q),
            None => return i,
        }
    }
}

/// Whether the part `n` of `p`, in the body `k`, is the branch of a `case` or goes where a value is not
/// known to be taken: it reads no value at the call.
fn takes_function(j: &Judge, s: &Solver, k: usize, p: &Pipe, n: usize) -> bool {
    let value = |t: T| s.types.head(t).is_some() && s.types.function(t).is_none();
    match (p, text::call(p)) {
        (Pipe::Apply(x, _), _) => j.argument(s, k, x, n).is_some_and(|t| !value(t)),
        (_, Some((f, _))) => match j.own.at(f).map(|o| &j.own[o]) {
            Some(o) => o.params.iter().chain(&o.last).nth(n).is_some_and(|t| !value(*t)),
            None => marks::cases(f).is_some_and(|c| n < c.branches.len()) || marks::sig(f).param(n).is_some_and(|q| matches!(q.ty, Ty::Fn(..))),
        },
        _ => false,
    }
}
