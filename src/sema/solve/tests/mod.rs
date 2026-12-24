//! The solver on constraints built directly: `rows` for the tables and examples of the design,
//! `defs` for the definitions of a program, `random` for small programs in many orders, `size` for
//! many constraints.

mod defs;
mod random;
mod rows;
mod size;

use super::roles::Pattern;
use crate::sema::roles::Near;
use super::{Error, Fault, Id, Kind, Outcome, Owner, Owners, Reader, Reading, Roles, Solver, T, Untold};
use crate::sym::Sym;
use crate::types::Ty;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A constraint on types whose variables stand for the unknowns of one problem.
#[derive(Clone)]
enum C {
    Equal(Ty, Ty),
    Put(Ty, Ty),
    /// The last: whether the result taken is declared a type variable, and whether a name alone is given.
    Give(Ty, Ty, bool, bool),
    Join { from: Ty, readers: Vec<(Ty, bool)>, gives: Ty, out: Ty },
    /// The constraints of what is written: as a value, and as the body of a function.
    Read { on: Ty, untold: Untold, value: Vec<C>, function: Vec<C> },
    Lacks { lacks: Vec<Ty>, gives: Ty, to: Ty, step: Vec<C>, function: Vec<C> },
    /// The type is one of those of `FIELDS` at this place, its fields of the types.
    Field { of: Ty, owners: usize, types: Vec<Ty> },
}

/// Types that have the same fields, and the type of each field.
const FIELDS: &[&[(&str, &[&str])]] = &[
    &[("num", &["num"]), ("[a]", &["a"]), ("text", &["[num]"])],
    &[("a?", &["a"]), ("[a]", &["num"])],
    &[("(a, b)", &["b"]), ("num", &["num->num"]), ("text", &["text"])],
    &[("num", &["num", "num"]), ("[a]", &["a", "text"]), ("text", &["num->num", "num"])],
    &[("num", &["num"]), ("(a, b)", &["num->a"])],
    &[("a?", &["a?"]), ("text", &["num?"]), ("num", &["text"])],
];

fn owners(k: usize) -> Owners {
    FIELDS[k].iter().map(|(t, fs)| {
        let vars = &mut Vec::new();
        Owner { ty: ty(t, vars), fields: fs.iter().map(|f| ty(f, vars)).collect() }
    }).collect()
}

/// `name: from, step or to, gives` of each definition, junctions first.
struct Defs {
    junctions: &'static [(&'static str, &'static str, &'static str, &'static str)],
    converts: &'static [(&'static str, &'static str, &'static str)],
}

/// Those of `tests/lang/imports/flow.tn`.
const FLOW: Defs = Defs {
    junctions: &[
        ("apply", "a", "a->b", "b"),
        ("map", "[a]", "a->b", "[b]"),
        ("each", "[a]", "a->[b]", "[b]"),
        ("keep_some", "[a]", "a->b?", "[b]"),
    ],
    converts: &[("some", "a", "a?"), ("one", "a", "[a]")],
};

/// `t`, its unknowns named by number: 0 is `a`.
fn named(t: &Ty) -> String {
    let mut names = crate::types::Letters::default();
    (0..1000).for_each(|k| _ = names.of(k));
    t.shown(&mut names)
}

impl std::fmt::Debug for C {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let all = |ts: &[Ty]| ts.iter().map(named).collect::<Vec<_>>().join(" and ");
        match self {
            C::Equal(a, b) => write!(f, "{} = {}", named(a), named(b)),
            C::Put(a, b) => write!(f, "put {} to {}", named(a), named(b)),
            C::Give(a, b, equal, alone) => write!(f, "give{}{} {} to {}", if *equal { " equal" } else { "" }, if *alone { " alone" } else { "" }, named(a), named(b)),
            C::Join { from, readers, gives, out } => {
                let readers: Vec<String> = readers.iter().map(|(t, equal)| format!("{}{}", if *equal { "=" } else { "" }, named(t))).collect();
                write!(f, "join {} to {} -> {} giving {}", named(from), readers.join(" and "), named(gives), named(out))
            }
            C::Read { on, untold, value, function } => write!(f, "read at {} ({untold:?}) {value:?} or {function:?}", named(on)),
            C::Field { of, owners, types } => write!(f, "{} of {owners} has {}", named(of), all(types)),
            C::Lacks { lacks, gives, to, step, function } => write!(f, "lacks {} -> {} at {} {step:?} or {function:?}", all(lacks), named(gives), named(to)),
        }
    }
}

fn ty(s: &str, vars: &mut Vec<Sym>) -> Ty {
    Ty::parse_in(s, Some(vars)).unwrap_or_else(|e| panic!("{s}: {e}"))
}

impl Defs {
    fn roles(&self) -> Rc<Roles> {
        let one = |from: &str, to: &str, gives: &str| {
            let vars = &mut Vec::new();
            Pattern { from: ty(from, vars), to: ty(to, vars), gives: ty(gives, vars), near: Near::Own }
        };
        let junctions = self.junctions.iter().map(|(_, x, step, out)| one(x, step, out)).collect();
        let converts = self.converts.iter().map(|(_, x, out)| one(x, out, out)).collect();
        Rc::new(Roles::new(junctions, converts))
    }
}

/// What the solver found: the type of each unknown asked for, and what each constraint, by its
/// path, was decided as; or the errors.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    types: Vec<Ty>,
    by: BTreeMap<Vec<usize>, String>,
}

/// A problem being solved: the unknowns, and for each constraint added where it is written.
struct Run<'d> {
    defs: &'d Defs,
    vars: BTreeMap<u32, T>,
    added: BTreeMap<Id, (Vec<usize>, C)>,
    /// The order constraints are added in, by their keys; also their places in the text where those
    /// are not given, by path.
    key: &'d mut dyn FnMut() -> u32,
    places: Option<&'d BTreeMap<Vec<usize>, u32>>,
}

impl Run<'_> {
    fn ty(&mut self, s: &mut Solver, t: &Ty) -> T {
        let vars = &mut self.vars;
        s.types.of(t, &mut |types, k| *vars.entry(k).or_insert_with(|| types.unknown()))
    }

    fn add(&mut self, s: &mut Solver, c: &C, path: Vec<usize>) {
        let at = u64::from(self.places.map_or_else(|| (self.key)(), |p| p[&path]));
        let id = match c {
            C::Equal(a, b) => {
                let (a, b) = (self.ty(s, a), self.ty(s, b));
                s.equal(at, a, b)
            }
            C::Put(a, b) => {
                let (a, b) = (self.ty(s, a), self.ty(s, b));
                s.put(at, a, b)
            }
            C::Give(a, b, equal, alone) => {
                let (a, b) = (self.ty(s, a), self.ty(s, b));
                s.give(at, a, b, *equal, *alone)
            }
            C::Join { from, readers, gives, out } => {
                let readers: Vec<Reader> = readers.iter().map(|(t, equal)| Reader { takes: self.ty(s, t), equal: *equal }).collect();
                let (from, gives, out) = (self.ty(s, from), self.ty(s, gives), self.ty(s, out));
                let fills = s.types.unknown();
                s.join(at, from, &readers, gives, fills, out)
            }
            C::Read { on, untold, .. } => {
                let on = self.ty(s, on);
                s.read(at, [on].into(), *untold)
            }
            C::Lacks { lacks, gives, to, .. } => {
                let lacks: Vec<T> = lacks.iter().map(|t| self.ty(s, t)).collect();
                let (gives, to) = (self.ty(s, gives), self.ty(s, to));
                s.lacks(at, &lacks, gives, to)
            }
            C::Field { of, owners: k, types } => {
                let owners = owners(*k);
                let one = s.types.one_of(&owners.iter().map(|o| o.ty.clone()).collect());
                let of = self.ty(s, of);
                s.equal(at, of, one);
                let types: Vec<T> = types.iter().map(|t| self.ty(s, t)).collect();
                s.field(at, of, &owners, &types)
            }
        };
        self.added.insert(id, (path, c.clone()));
    }

    fn add_all(&mut self, s: &mut Solver, cs: &[C], path: &[usize]) {
        let mut each: Vec<(u32, usize)> = (0..cs.len()).map(|i| ((self.key)(), i)).collect();
        each.sort_unstable();
        for (_, i) in each {
            self.add(s, &cs[i], [path, &[i]].concat());
        }
    }

    fn solve(&mut self, s: &mut Solver, cs: &[C]) -> Result<(), Vec<Error>> {
        self.add_all(s, cs, &[]);
        s.solve(&mut |s: &mut Solver, id: Id, how: Reading| {
            let (path, c) = self.added[&id].clone();
            if let C::Field { .. } = c {
                return;
            }
            let (C::Read { value, function, .. } | C::Lacks { step: value, function, .. }) = &c else { unreachable!("a reading") };
            let as_function = match (how, &c) {
                (Reading::Function, _) => true,
                (Reading::Told, C::Read { on, .. }) => {
                    let on = self.ty(s, on);
                    s.types.function(on).is_some_and(|(ps, _)| ps.len() == 1)
                }
                _ => false,
            };
            let (cs, n) = if as_function { (function, 1) } else { (value, 0) };
            self.add_all(s, cs, &[&path[..], &[n]].concat());
        })
    }

    /// What `o` is, by the names of the definitions.
    fn shown(&self, s: &Solver, o: &Outcome) -> String {
        let convert = |u: &super::Use| self.defs.converts[u.def].0.to_string();
        match o {
            Outcome::Equal => "=".into(),
            Outcome::Convert(u) => convert(u),
            Outcome::Join(u, puts) => {
                let puts: Vec<String> = puts.iter().map(|p| p.map_or("=".into(), |id| self.shown(s, s.outcome(id)))).collect();
                format!("{} {}", self.defs.junctions[u.def].0, puts.join(" "))
            }
            Outcome::Constant(id) => format!("constant {}", self.shown(s, s.outcome(*id))),
            o => format!("{o:?}").to_lowercase(),
        }
    }

    /// The types of the unknowns below `n`, and what was decided.
    fn found(&self, s: &Solver, n: u32) -> Found {
        let mut w = s.written(0);
        let types = (0..n).map(|k| self.vars.get(&k).map_or(Ty::Nothing, |t| w.ty(*t))).collect();
        let by = self.added.iter().map(|(id, (path, _))| (path.clone(), self.shown(s, s.outcome(*id)))).collect();
        Found { types, by }
    }
}

/// The kind of a fault and the types it is about.
fn fault(s: &Solver, e: &Error) -> String {
    let mut w = s.written(0);
    match &e.fault {
        Fault::Differ { have, want, .. } => format!("{} is not {}", w.ty(*have), w.ty(*want)),
        Fault::NoConvert { have, want } => format!("{} goes to no {}", w.ty(*have), w.ty(*want)),
        Fault::Converts { have, want, .. } => format!("{} to {} several ways", w.ty(*have), w.ty(*want)),
        Fault::NoJunction { from, readers } => format!("nothing hands {} to {}", w.ty(*from), readers.iter().map(|t| w.ty(*t).to_string()).collect::<Vec<_>>().join(" and ")),
        Fault::Junctions { from, defs, .. } => format!("{} by {} junctions", w.ty(*from), defs.len()),
        Fault::Uses { uses, .. } => format!("used as {}", uses.iter().map(|(_, t)| w.ty(*t).to_string()).collect::<Vec<_>>().join(" and ")),
        Fault::Later { of } => format!("{} told too late", w.ty(*of)),
        Fault::Untold { .. } => "write the type of the value given".into(),
        Fault::UntoldPlace { .. } => "write the type of the place".into(),
        Fault::UntoldField { .. } => "write the type that has the field".into(),
        Fault::NoneFits => "no function fits".into(),
        Fault::UntoldName => "write which function".into(),
    }
}
