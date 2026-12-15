//! Small random programs as constraints, solved with their constraints in many orders: every order
//! finds the same types and the same choices, or every order finds an error, the same errors where
//! the places in the text are the same. What is found also holds by itself: with each type put in,
//! each constraint alone is decided the same; and a parameter's type written out gives the same
//! types, or an error that asks for another. (One program in some millions gets another type: what
//! is wanted of a type goes before what is given for it, and a reading that waits for its type
//! holds back what it wants.)
//!
//! `SOLVE_ROUNDS` sets how many programs; `SOLVE_SEED` the first of them.

use super::*;

const MORE: Defs = Defs {
    junctions: &[
        ("apply", "a", "a->b", "b"),
        ("map", "[a]", "a->b", "[b]"),
        ("each", "[a]", "a->[b]", "[b]"),
        ("total", "[num]", "[num]->b", "b"),
        ("when", "a?", "a->b", "b?"),
        ("bind", "a?", "a->b?", "b?"),
    ],
    converts: &[("some", "a", "a?"), ("one", "a", "[a]"), ("num_one", "num", "[num]"), ("all", "[a]", "[a]?"), ("shown", "num", "text")],
};

/// No `apply`: nothing takes a value as it is.
const LISTS: Defs = Defs { junctions: &[("map", "[a]", "a->b", "[b]"), ("each", "[a]", "a->[b]", "[b]")], converts: &[("one", "a", "[a]")] };

const APPLY: Defs = Defs { junctions: &[("apply", "a", "a->b", "b")], converts: &[] };

/// The functions called: their parameters and result.
const CALLED: &[(&[&str], &str)] = &[
    (&["num"], "num"),
    (&["num"], "num"),
    (&["[num]"], "[num]"),
    (&["[num]"], "num"),
    (&["num?"], "num"),
    (&["num"], "num?"),
    (&["num"], "[num]"),
    (&["text"], "num"),
    (&["a"], "a"),
    (&["a"], "text"),
    (&["a"], "[a]"),
    (&["num", "num"], "num"),
    (&["num", "num", "num"], "num"),
    (&["num", "[a]"], "a?"),
    (&["a", "a?"], "a"),
    (&["a", "a"], "num"),
    (&["a", "b"], "(a, b)"),
    (&["(a, b)"], "b"),
    (&["a->b", "a"], "b"),
    (&["a->num", "[a]"], "[a]"),
    (&["num->num"], "num"),
    (&["(num, num)->num"], "num"),
    (&["num->num->num"], "num"),
    (&["num"], "num->num"),
    (&["a->b", "a->b", "a"], "b"),
    (&[], "[a]"),
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Callee {
    Known(usize),
    /// A field read, or its type changed, its first parameters what the fields are given.
    Field(usize, bool),
    /// A function of the group, by its place in it.
    Group(usize),
    /// The parameter of the function around, which has no written type.
    Param(usize),
}

#[derive(Clone, Debug)]
enum E {
    Num,
    Text,
    Param(usize),
    Call(Callee, Vec<E>),
    Pipe(Vec<E>),
    /// The sum of two functions of one parameter: where there is a value before, both read it.
    Sum(usize, usize),
}

/// Writes programs: the functions of a group, each with parameters without types.
struct Writer<'r> {
    rng: &'r mut Rng,
    group: usize,
    params: usize,
    fields: bool,
}

impl Writer<'_> {
    fn expr(&mut self, depth: usize) -> E {
        match self.rng.below(if depth == 0 { 5 } else { 15 }) {
            0 => E::Num,
            1 => E::Text,
            2..=4 => E::Param(self.rng.below(self.params)),
            5..=7 => {
                let n = 2 + self.rng.below(2);
                let mut steps = vec![self.expr(depth - 1)];
                steps.extend((1..n).map(|_| if self.rng.below(6) == 0 { self.sum() } else { self.call(depth - 1, true) }));
                E::Pipe(steps)
            }
            8 => self.sum(),
            _ => self.call(depth - 1, false),
        }
    }

    fn sum(&mut self) -> E {
        let one = |s: &mut Self| loop {
            let f = s.rng.below(CALLED.len());
            if matches!(CALLED[f], ([p], "num" | "a") if !p.contains("->")) {
                return f;
            }
        };
        E::Sum(one(self), one(self))
    }

    /// A call, maybe without its last arguments, one at least where `step`.
    fn call(&mut self, depth: usize, step: bool) -> E {
        let (callee, n) = match self.rng.below(if self.fields { 16 } else { 12 }) {
            12.. => {
                let k = self.rng.below(FIELDS.len());
                let change = self.rng.below(2) == 0;
                (Callee::Field(k, change), if change { FIELDS[k][0].1.len() + 1 } else { 1 })
            }
            0 if self.group > 1 => (Callee::Group(self.rng.below(self.group)), self.params),
            1 => (Callee::Param(self.rng.below(self.params)), 1 + self.rng.below(2)),
            _ => {
                let f = self.rng.below(CALLED.len());
                (Callee::Known(f), CALLED[f].0.len())
            }
        };
        let lacks = match callee {
            // What is written of a parameter called is all it takes; alone as a step it takes one.
            Callee::Field(_, true) => 1,
            Callee::Param(_) => return E::Call(callee, if step { Vec::new() } else { (0..n).map(|_| self.expr(depth)).collect() }),
            _ if step => 1 + if n > 1 && self.rng.below(5) == 0 { 1 } else { 0 },
            _ => [0, 0, 0, 1, 1, 2][self.rng.below(6)],
        };
        E::Call(callee, (0..n.saturating_sub(lacks)).map(|_| self.expr(depth)).collect())
    }
}

/// The type of one function of the group: an unknown for each parameter, and for what it gives.
struct Sig {
    params: Vec<Ty>,
    gives: Ty,
}

/// What the check makes of a program: its constraints.
struct Check {
    n: u32,
    sigs: Vec<Sig>,
    at: usize,
}

/// A place: its type, and whether it is declared a type variable.
type Place = (Ty, bool);

impl Check {
    fn unknown(&mut self) -> Ty {
        self.n += 1;
        Ty::Var(self.n - 1)
    }

    /// The parameters and the result of a call, and the result's unknowns new ones.
    fn called(&mut self, c: Callee, given: usize, cs: &mut Vec<C>) -> (Vec<Place>, Ty) {
        match c {
            Callee::Known(f) => {
                let names = &mut Vec::new();
                let (ps, r) = CALLED[f];
                let ps: Vec<Ty> = ps.iter().map(|p| ty(p, names)).collect();
                let r = ty(r, names);
                let vars: Vec<Ty> = names.iter().map(|_| self.unknown()).collect();
                let inst = |t: &Ty| t.map_vars(&mut |k| vars[k as usize].clone());
                (ps.iter().map(|p| (inst(p), matches!(p, Ty::Var(_)))).collect(), inst(&r))
            }
            Callee::Field(k, change) => {
                let of = self.unknown();
                let types: Vec<Ty> = FIELDS[k][0].1.iter().map(|_| self.unknown()).collect();
                cs.push(C::Field { of: of.clone(), owners: k, types: types.clone() });
                match change {
                    true => (types.into_iter().chain([of.clone()]).map(|t| (t, false)).collect(), of),
                    false => (vec![(of, false)], types[0].clone()),
                }
            }
            Callee::Group(i) => (self.sigs[i].params.iter().map(|p| (p.clone(), false)).collect(), self.sigs[i].gives.clone()),
            Callee::Param(i) => {
                let ps: Vec<Ty> = (0..given.max(1)).map(|_| self.unknown()).collect();
                let r = self.unknown();
                cs.push(C::Equal(self.sigs[self.at].params[i].clone(), Ty::function(&ps, r.clone())));
                (ps.into_iter().map(|p| (p, false)).collect(), r)
            }
        }
    }

    fn arity(&self, e: &E) -> usize {
        match e {
            E::Call(Callee::Known(f), _) => CALLED[*f].0.len(),
            E::Call(Callee::Group(i), _) => self.sigs[*i].params.len(),
            E::Call(Callee::Field(k, change), _) => if *change { FIELDS[*k][0].1.len() + 1 } else { 1 },
            E::Call(Callee::Param(_), args) => args.len().max(1),
            _ => 0,
        }
    }

    fn lacks(&self, e: &E) -> usize {
        match e {
            E::Call(_, args) => self.arity(e) - args.len(),
            _ => 0,
        }
    }

    /// Whether a call in `e` without its last arguments reads the value before it.
    fn reads(&self, e: &E) -> bool {
        match e {
            E::Call(c, args) => self.lacks(e) > 0 || self.arguments_read(*c, args),
            E::Pipe(es) => self.reads(&es[0]),
            E::Sum(..) => true,
            _ => false,
        }
    }

    fn arguments_read(&self, c: Callee, args: &[E]) -> bool {
        let takes_fn = |i: usize| matches!(c, Callee::Known(f) if CALLED[f].0[i].contains("->"));
        args.iter().enumerate().any(|(i, a)| !takes_fn(i) && self.reads(a))
    }

    /// The type of `e` as a value, `before` the type of the value before it.
    fn value(&mut self, e: &E, before: Option<&Ty>, cs: &mut Vec<C>) -> Ty {
        match e {
            E::Num => ty("num", &mut Vec::new()),
            E::Text => ty("text", &mut Vec::new()),
            E::Param(i) => self.sigs[self.at].params[*i].clone(),
            E::Pipe(es) => {
                let mut v = before.cloned();
                for e in es {
                    v = Some(self.value(e, v.as_ref(), cs));
                }
                v.expect("a step")
            }
            E::Sum(f, g) => {
                let each = [*f, *g].map(|f| self.called(Callee::Known(f), 0, cs));
                let num = ty("num", &mut Vec::new());
                for (_, r) in &each {
                    cs.push(C::Equal(r.clone(), num.clone()));
                }
                let readers: Vec<Place> = each.iter().map(|(ps, _)| ps[0].clone()).collect();
                let Some(g) = before else { return num };
                let out = self.unknown();
                cs.push(C::Join { from: g.clone(), readers, gives: num, out: out.clone() });
                out
            }
            E::Call(c, args) => {
                let (ps, r) = self.called(*c, args.len(), cs);
                let (given, lacking) = ps.split_at(args.len());
                for (a, p) in args.iter().zip(given) {
                    self.arg(a, p, before, cs);
                }
                match (lacking, before) {
                    ([], _) => r,
                    (_, None) => Ty::function(&lacking.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>(), r),
                    (_, Some(g)) => {
                        let out = self.unknown();
                        let reader = match lacking {
                            [p] => p.clone(),
                            ps => (Ty::Tuple(ps.iter().map(|(t, _)| t.clone()).collect()), false),
                        };
                        cs.push(C::Join { from: g.clone(), readers: vec![reader], gives: r, out: out.clone() });
                        out
                    }
                }
            }
        }
    }

    fn arg(&mut self, e: &E, (to, equal): &Place, before: Option<&Ty>, cs: &mut Vec<C>) {
        if *equal {
            let t = self.value(e, before, cs);
            return cs.push(C::Equal(t, to.clone()));
        }
        if to.one_param().is_some() {
            return self.function(e, to, before, cs);
        }
        if !matches!(to, Ty::Var(_)) || !self.reads(e) {
            let t = self.value(e, before, cs);
            return cs.push(C::Give(t, to.clone(), false, matches!(e, E::Param(_))));
        }
        let mut value = Vec::new();
        let t = self.value(e, before, &mut value);
        value.push(C::Put(t, to.clone()));
        let w = Ty::func(self.unknown(), self.unknown());
        let mut function = vec![C::Equal(to.clone(), w.clone())];
        self.function(e, &w, before, &mut function);
        // A call that only lacks parameters is the same function either way where it reads nothing.
        let same = before.is_none() && matches!(e, E::Call(c, args) if self.lacks(e) > 0 && !self.arguments_read(*c, args));
        let untold = if same { Untold::Value } else { Untold::Error };
        cs.push(C::Read { on: to.clone(), untold, value, function });
    }

    /// `e` where the function type `to` of one parameter is taken.
    fn function(&mut self, e: &E, to: &Ty, before: Option<&Ty>, cs: &mut Vec<C>) {
        let (a, r) = to.one_param().map(|(a, r)| (a.clone(), r.clone())).expect("a function of one parameter");
        let equal = matches!(r, Ty::Var(_));
        let bare = matches!(e, E::Call(_, args) if args.is_empty() && self.lacks(e) > 0);
        if bare || !self.reads(e) {
            let t = self.value(e, if bare { None } else { before }, cs);
            return cs.push(C::Give(t, to.clone(), equal, bare || matches!(e, E::Param(_))));
        }
        let body = |s: &mut Check, cs: &mut Vec<C>| {
            let t = s.value(e, Some(&a), cs);
            cs.push(if equal { C::Equal(t, r.clone()) } else { C::Put(t, r.clone()) });
        };
        if self.lacks(e) < 2 {
            return body(self, cs);
        }
        let (mut step, mut function) = (Vec::new(), Vec::new());
        body(self, &mut step);
        let t = self.value(e, None, &mut function);
        function.push(C::Give(t, to.clone(), equal, false));
        let E::Call(c, args) = e else { unreachable!("a call that lacks parameters") };
        let (ps, gives) = self.called(*c, args.len(), cs);
        cs.push(C::Lacks { lacks: ps[args.len()..].iter().map(|(t, _)| t.clone()).collect(), gives, to: to.clone(), step, function });
    }
}

/// The constraints of a random program, the types of its parameters, and the program.
fn program(rng: &mut Rng, fields: bool) -> (Vec<C>, u32, Vec<E>) {
    let group = 1 + rng.below(2);
    let params = 1 + rng.below(2);
    let mut bodies: Vec<E> = Vec::new();
    for _ in 0..group {
        let depth = 2 + rng.below(3);
        bodies.push(Writer { rng, group, params, fields }.expr(depth));
    }
    let mut c = Check { n: 0, sigs: Vec::new(), at: 0 };
    for _ in 0..group {
        let params = (0..params).map(|_| c.unknown()).collect();
        let gives = c.unknown();
        c.sigs.push(Sig { params, gives });
    }
    let sig = c.n;
    let mut cs = Vec::new();
    for s in &c.sigs {
        for p in &s.params {
            let types = ["num", "[num]", "num?", "text", "num->num", "num->num->num"];
            if let Some(t) = types.get(rng.below(types.len() * 5)) {
                cs.push(C::Equal(p.clone(), ty(t, &mut Vec::new())));
            }
        }
    }
    for (i, b) in bodies.iter().enumerate() {
        c.at = i;
        let t = c.value(b, None, &mut cs);
        cs.push(C::Equal(t, c.sigs[i].gives.clone()));
    }
    (cs, sig, bodies)
}

/// The paths of `cs` and of what their readings add, in the order written.
fn places(cs: &[C], path: &[usize], out: &mut BTreeMap<Vec<usize>, u32>) {
    for (i, c) in cs.iter().enumerate() {
        let path = [path, &[i]].concat();
        out.insert(path.clone(), out.len() as u32);
        if let C::Read { value, function, .. } | C::Lacks { step: value, function, .. } = c {
            places(value, &[&path[..], &[0]].concat(), out);
            places(function, &[&path[..], &[1]].concat(), out);
        }
    }
}

/// Solves `cs` added in an order `rng` gives, in the order written without it, at `places` in the
/// text or in places of that order too.
fn solved(defs: &Defs, cs: &[C], n: u32, rng: Option<&mut Rng>, places: Option<&BTreeMap<Vec<usize>, u32>>) -> Result<Found, Vec<String>> {
    let mut s = Solver::new(defs.roles());
    let mut count = 0;
    let mut rng = rng;
    let mut key = || {
        count += 1;
        rng.as_mut().map_or(count, |r| r.next() as u32)
    };
    let mut run = Run { defs, vars: BTreeMap::new(), added: BTreeMap::new(), key: &mut key, places };
    match run.solve(&mut s, cs) {
        Ok(()) => Ok(run.found(&s, n)),
        Err(es) => Err(es.iter().map(|e| fault(&s, e)).collect()),
    }
}

/// The constraints of `cs` that were decided on, those of the readings taken too, by their paths.
fn taken<'c>(cs: &'c [C], by: &BTreeMap<Vec<usize>, String>, path: &[usize], out: &mut Vec<(Vec<usize>, &'c C)>) {
    for (i, c) in cs.iter().enumerate() {
        let path = [path, &[i]].concat();
        if let C::Read { value, function, .. } | C::Lacks { step: value, function, .. } = c {
            taken(value, by, &[&path[..], &[0]].concat(), out);
            taken(function, by, &[&path[..], &[1]].concat(), out);
        }
        if by.contains_key(&path) {
            out.push((path, c));
        }
    }
}

/// `c` alone, the types of its unknowns those `found`, the unknowns left each a type of its own.
fn alone(defs: &Defs, c: &C, types: &[Ty]) -> String {
    let mut s = Solver::new(defs.roles());
    let mut own: BTreeMap<u32, T> = BTreeMap::new();
    let mut key = || 0;
    let mut run = Run { defs, vars: BTreeMap::new(), added: BTreeMap::new(), key: &mut key, places: None };
    for (k, t) in types.iter().enumerate() {
        let t = s.types.of(t, &mut |types, k| *own.entry(k).or_insert_with(|| types.own()));
        run.vars.insert(k as u32, t);
    }
    let c = match c {
        C::Read { on, untold, .. } => C::Read { on: on.clone(), untold: *untold, value: Vec::new(), function: Vec::new() },
        C::Lacks { lacks, gives, to, .. } => C::Lacks { lacks: lacks.clone(), gives: gives.clone(), to: to.clone(), step: Vec::new(), function: Vec::new() },
        c => c.clone(),
    };
    match run.solve(&mut s, std::slice::from_ref(&c)) {
        Ok(()) => run.found(&s, 0).by.into_values().next().expect("one"),
        Err(es) => es.iter().map(|e| fault(&s, e)).collect::<Vec<_>>().join("; "),
    }
}

fn unknowns(cs: &[C]) -> u32 {
    let mut n = 0;
    fn all(c: &C, f: &mut dyn FnMut(&Ty)) {
        let inner = |cs: &[C], f: &mut dyn FnMut(&Ty)| cs.iter().for_each(|c| all(c, f));
        match c {
            C::Equal(a, b) | C::Put(a, b) | C::Give(a, b, ..) => [a, b].into_iter().for_each(f),
            C::Join { from, readers, gives, out } => [from, gives, out].into_iter().chain(readers.iter().map(|(t, _)| t)).for_each(f),
            C::Read { on, value, function, .. } => {
                f(on);
                inner(value, f);
                inner(function, f);
            }
            C::Field { of, types, .. } => [of].into_iter().chain(types).for_each(f),
            C::Lacks { lacks, gives, to, step, function } => {
                lacks.iter().chain([gives, to]).for_each(&mut *f);
                inner(step, f);
                inner(function, f);
            }
        }
    }
    cs.iter().for_each(|c| {
        all(c, &mut |t| {
            t.map_vars(&mut |k| {
                n = n.max(k + 1);
                Ty::Var(k)
            });
        })
    });
    n
}

fn shown(f: &Result<Found, Vec<String>>) -> String {
    match f {
        Ok(f) => {
            let types: Vec<String> = f.types.iter().map(Ty::to_string).collect();
            let by: Vec<String> = f.by.iter().map(|(p, b)| format!("{p:?} {b}")).collect();
            format!("{} | {}", types.join("; "), by.join("; "))
        }
        Err(es) => es.join("; "),
    }
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default)
}

#[test]
fn every_order_finds_the_same() {
    programs(false, &[]);
}

#[test]
fn so_it_does_for_fields_of_several_types() {
    // A junction that leaves one type with the field and is to be looked at again for it.
    programs(true, &[523859]);
}

fn programs(fields: bool, more: &[u64]) {
    crate::tests::install();
    let (rounds, first) = (number("SOLVE_ROUNDS", 3000), number("SOLVE_SEED", 1));
    let (mut solved_ones, mut errors, mut holes) = (0, 0, BTreeMap::<&str, (u64, String)>::new());
    for seed in more.iter().copied().chain(first..first + rounds) {
        let mut rng = Rng(seed.wrapping_mul(0x1_0000_0001));
        let (cs, sig, bodies) = program(&mut rng, fields);
        let n = unknowns(&cs).max(sig);
        let defs = [&FLOW, &FLOW, &MORE, &LISTS, &APPLY][rng.below(5)];
        let found = solved(defs, &cs, n, None, None);
        let mut hole = |kind: &'static str, what: String| {
            let len = cs.len();
            let e = holes.entry(kind).or_insert((0, String::new()));
            e.0 += 1;
            let text = format!("{len:03} seed {seed}: {what}\n  {bodies:?}\n  {cs:?}\n  {}", shown(&found));
            if e.1.is_empty() || text.len() < e.1.len() {
                e.1 = text;
            }
        };
        for _ in 0..6 {
            let other = solved(defs, &cs, n, Some(&mut rng), None);
            match (&found, &other) {
                (Ok(a), Ok(b)) if a != b => hole("order", shown(&other)),
                (Ok(_), Err(_)) | (Err(_), Ok(_)) => hole("an error in some orders", shown(&other)),
                _ => {}
            }
        }
        let mut at = BTreeMap::new();
        places(&cs, &[], &mut at);
        let first = solved(defs, &cs, n, None, Some(&at));
        for _ in 0..2 {
            let other = solved(defs, &cs, n, Some(&mut rng), Some(&at));
            if other != first {
                hole("errors", format!("{} and {}", shown(&first), shown(&other)));
            }
        }
        let Ok(f) = &found else { continue };
        solved_ones += 1;
        let mut each = Vec::new();
        taken(&cs, &f.by, &[], &mut each);
        for (path, c) in each {
            let (was, is) = (&f.by[&path], alone(defs, c, &f.types));
            if *was != is && was != "read(value)" {
                hole("alone", format!("{path:?} {was} alone {is}"));
            }
        }
        // Where no junction hands a value on as it is, a value of unknown type has no such rule.
        let sigs = if std::ptr::eq(defs, &LISTS) { 0..0 } else { 0..sig };
        let written: Vec<C> = sigs.filter_map(|k| Some((k, &f.types[k as usize])).filter(|(_, t)| !t.has_vars() && **t != Ty::Nothing)).map(|(k, t)| C::Equal(Ty::Var(k), t.clone())).collect();
        if !written.is_empty() {
            let more: Vec<C> = cs.iter().cloned().chain(written.iter().cloned()).collect();
            match solved(defs, &more, n, None, None) {
                Ok(mut o) => {
                    (cs.len()..more.len()).for_each(|k| _ = o.by.remove(&vec![k]));
                    // What was read as a value, nothing telling, may be read as the function it gives.
                    let same = o.by.iter().all(|(path, b)| f.by.get(path).is_none_or(|a| a == b || a == "read(value)"));
                    if o.types[..sig as usize] != f.types[..sig as usize] || !same {
                        hole("written", format!("{written:?}: {}", shown(&Ok(o))));
                    }
                }
                // What is taken for a type nothing tells is told sooner, so it meets other uses:
                // `(takes_list (g |> id))`, or two places that want different types.
                Err(_) => errors += 1,
            }
        }
    }
    eprintln!("{solved_ones} of {rounds} programs have types; {errors} times writing them out asks for another");
    let text: Vec<String> = holes.iter().map(|(k, (n, t))| format!("{k}, {n} times; {t}")).collect();
    assert!(holes.is_empty(), "{}", text.join("\n\n"));
}
