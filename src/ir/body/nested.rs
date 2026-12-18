//! A `case` whose patterns test more than one tag: cases of one tag each, in the order of
//! `patterns::Tests`. A test or a branch that several ways lead to is written again for each where it is
//! small; else once (`Plan`), after the tests that all those ways start from, which give where to go on as a
//! value of a sum made for it. A tuple made only to be taken apart is not made.

use super::*;
use crate::hash::FastMap;
use crate::sema::core::parts_of;
use crate::types::patterns::{self, Place, Shape, Test, Tests};

/// How many terms writing a test or a branch again may add.
const AGAIN: usize = 32;

/// What patterns tell of locals: the tag one has and the local of what that carries, where a pattern
/// reads it; the locals of the positions of a tuple.
#[derive(Default)]
pub(super) struct Told {
    tags: FastMap<LocalId, (Sym, Option<LocalId>)>,
    positions: FastMap<LocalId, Vec<Option<LocalId>>>,
}

/// The locals of the parts, where the code is, and what each was before, for `At::back`.
#[derive(Default)]
struct At {
    now: FastMap<u32, LocalId>,
    was: Vec<(u32, Option<LocalId>)>,
}

impl At {
    fn put(&mut self, p: u32, l: LocalId) {
        self.was.push((p, self.now.insert(p, l)));
    }

    fn back(&mut self, to: usize) {
        for (p, l) in self.was.drain(to..).rev() {
            match l {
                Some(l) => self.now.insert(p, l),
                None => self.now.remove(&p),
            };
        }
    }
}

/// Where the tests and branches are written, by the numbers of `Tests::all`.
struct Plan {
    /// How often each is written.
    written: Vec<usize>,
    /// The test that is written once and comes before it on every way, for one that several ways lead to
    /// and that is written once.
    after: Vec<Option<u32>>,
    /// Those each is the `after` of, a test before those it leads to.
    joins: Vec<Vec<u32>>,
    /// The parts read from each on, sorted; no list where nothing has an `after`.
    reads: Vec<Vec<u32>>,
}

impl Plan {
    /// `sizes`: the terms of each branch; `named`: the parts each reads.
    fn of(tests: &Tests, sizes: &[usize], named: &[Vec<u32>]) -> Plan {
        let n = tests.all.len();
        let mut ways = vec![0usize; n];
        tests.all.iter().flat_map(Test::next).for_each(|k| ways[k as usize] += 1);
        let (mut size, mut once): (Vec<usize>, Vec<bool>) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for (k, t) in tests.all.iter().enumerate() {
            let own = if let Test::Leaf(b) = t { sizes[*b] } else { 1 };
            let all = t.next().fold(own, |all, c| all.saturating_add(if once[c as usize] { 1 } else { size[c as usize] }));
            once.push(ways[k] > 1 && all.saturating_mul(ways[k] - 1) > AGAIN);
            size.push(all);
        }
        let mut written = vec![0usize; n];
        written[n - 1] = 1;
        let mut before: Vec<Option<u32>> = vec![None; n];
        for k in (0..n as u32).rev() {
            let mut from = k;
            while written[from as usize] > 1 {
                from = before[from as usize].expect("a test before one written again");
            }
            for c in tests.all[k as usize].next().map(|c| c as usize) {
                written[c] = if once[c] { 1 } else { written[c].saturating_add(written[k as usize]) };
                before[c] = Some(before[c].map_or(from, |mut o| {
                    let mut f = from;
                    while o != f {
                        let last = if o < f { &mut o } else { &mut f };
                        *last = before[*last as usize].expect("a test before all others");
                    }
                    o
                }));
            }
        }
        let mut joins = vec![Vec::new(); n];
        let after: Vec<Option<u32>> = before.into_iter().zip(&once).map(|(b, once)| b.filter(|_| *once)).collect();
        for k in (0..n).rev() {
            if let Some(b) = after[k] {
                joins[b as usize].push(k as u32);
            }
        }
        let reads = if once.contains(&true) { Plan::reads(tests, named) } else { Vec::new() };
        Plan { written, after, joins, reads }
    }

    fn reads(tests: &Tests, named: &[Vec<u32>]) -> Vec<Vec<u32>> {
        let mut out: Vec<Vec<u32>> = Vec::with_capacity(tests.all.len());
        for t in &tests.all {
            let mut all = match t {
                Test::Fail => Vec::new(),
                Test::Leaf(b) => named[*b].clone(),
                Test::Tag { on, arms, rest } => {
                    let mut all = vec![*on];
                    for (t, k) in arms {
                        let c = tests.parts.find(*on, Place::Carried(*t));
                        all.extend(out[*k as usize].iter().filter(|p| c.is_none_or(|c| tests.parts.given_with(**p) != c)));
                    }
                    all.extend(rest.iter().flat_map(|k| &out[*k as usize]));
                    all
                }
            };
            all.sort_unstable();
            all.dedup();
            out.push(all);
        }
        out
    }
}

/// Where a way through some tests goes on: the test or branch, and its tag, which carries the parts read
/// from there on that are not known before those tests.
struct Exit {
    to: u32,
    tag: Sym,
    carries: Vec<u32>,
}

/// The tests being written give one of `exits`, a value of `sum`.
struct Exits {
    sum: Ty,
    at: FastMap<u32, usize>,
    exits: Vec<Exit>,
}

struct Nested<'t> {
    c: &'t core::Case,
    tests: Tests,
    plan: Plan,
    at: At,
    /// The positions of the tuples among the parts that are made only where a branch reads one whole.
    open: FastMap<u32, Vec<Atom>>,
    /// The parts each branch reads: those its pattern names, and the one it starts on where it reads that
    /// besides.
    named: Vec<Vec<u32>>,
    ty: &'t Ty,
    tail: bool,
    exits: Vec<Exits>,
    span: Option<Span>,
}

impl<'t> Body<'_, '_, 't> {
    /// Binds `vs` to the positions of `a` where patterns tell their locals.
    pub(super) fn positions_told(&mut self, a: &Atom, vs: &[Option<VarId>]) -> bool {
        let Atom::Local(l) = a else { return false };
        let Some(ls) = self.told.positions.get(l) else { return false };
        if vs.iter().zip(ls).any(|(v, l)| v.is_some() && l.is_none()) {
            return false;
        }
        for (v, l) in vs.iter().zip(ls.clone()) {
            if let (Some(v), Some(l)) = (v, l) {
                self.name(*v, l);
            }
        }
        true
    }

    /// The variable `v` bound to what the local `l` holds.
    fn name(&mut self, v: VarId, l: LocalId) {
        if self.code.vars[v as usize].name.base.is_empty() && !self.again[v as usize] {
            self.at[v as usize] = Some(Atom::Local(l));
            return;
        }
        let x = self.place(v);
        self.emit(StmtKind::Let(x, Rhs::Atom(Atom::Local(l))), None);
    }

    /// What the tag of the arm `a` carries in `on`, which a pattern around tells has it.
    pub(super) fn carried_told(&mut self, on: &Atom, a: &'t core::Arm) -> R<Atom> {
        let told = if let Atom::Local(l) = on { self.told.tags.get(l).copied() } else { None };
        match (told, a.bind) {
            (Some((t, Some(c))), Some(v)) if a.shape.tag() == Some(t) => {
                self.at[v as usize] = Some(Atom::Local(c));
                self.term(&a.body, false)
            }
            _ => Err(format!("what {} carries is read where no pattern tells it", a.shape)),
        }
    }

    /// Whether the body of the arm `a`, which starts on `v`, reads that after the pattern takes it apart.
    fn reads_whole(&mut self, a: &core::Arm, v: VarId) -> bool {
        let code = self.code;
        let reads = self.arm_reads.get_or_insert_with(|| {
            let mut out = FastMap::default();
            arm_reads(&code.body, &mut vec![0; code.vars.len()], &mut out);
            out
        });
        let is = |t: &Term| matches!(t.kind, Kind::Var(x) if x == v);
        let opens = match &a.body.kind {
            Kind::Block(ss, _) => match ss.first() {
                Some(CoreStmt::Unpack(_, t)) => is(t),
                Some(CoreStmt::Let(_, Term { kind: Kind::Case(c), .. })) => c.known && is(&c.of),
                _ => false,
            },
            _ => false,
        };
        reads[&std::ptr::from_ref(a).addr()] > usize::from(opens)
    }

    pub(super) fn nested(&mut self, t: &'t Term, c: &'t core::Case, on: Atom, tail: bool) -> R<Atom> {
        let shapes: Vec<&Shape> = c.arms.iter().map(|a| &a.shape).collect();
        let mut tests = patterns::tests(&c.of.ty, &shapes);
        let mut named = Vec::with_capacity(c.arms.len());
        for (a, runs) in c.arms.iter().zip(&tests.runs) {
            let mut ps = Vec::new();
            if *runs {
                names(&tests, 0, &a.shape, &mut ps);
                if let Some(v) = a.bind.filter(|v| self.reads_whole(a, *v)) {
                    debug_assert_eq!(self.code.vars[v as usize].ty, *tests.parts.ty(0).carried(a.shape.tag().unwrap_or(Sym::EMPTY)).as_ref().unwrap_or(tests.parts.ty(0)));
                    ps.push(a.shape.tag().map_or(0, |t| tests.parts.part(0, Place::Carried(t))));
                }
            }
            ps.sort_unstable();
            ps.dedup();
            named.push(ps);
        }
        let sizes: Vec<usize> = c.arms.iter().map(|a| size(&a.body, AGAIN + 1)).collect();
        let plan = Plan::of(&tests, &sizes, &named);
        let first = tests.all.len() as u32 - 1;
        let mut n = Nested { c, tests, plan, at: At::default(), open: FastMap::default(), named, ty: &t.ty, tail, exits: Vec::new(), span: self.span(t) };
        self.given(&mut n, 0, on, &mut Vec::new());
        self.arms += 1;
        let r = self.written_test(&mut n, first);
        self.arms -= 1;
        r
    }

    /// The part `p` is `a`: where that is a tuple made here, its positions are the parts in it. Each part
    /// has a local of its own, `taken` those that have one.
    fn given(&mut self, n: &mut Nested<'t>, p: u32, a: Atom, taken: &mut Vec<LocalId>) {
        if let Atom::Local(l) = &a
            && let Some((depth, at)) = self.tuples.get(l)
            && *depth == self.around.len()
        {
            let at = at.clone();
            let within: Vec<(u32, Place)> = n.tests.parts.within(p).collect();
            for (q, place) in within {
                if let Place::Position(k) = place {
                    crate::interp::eval::deep(|| self.given(n, q, at[k as usize].clone(), taken));
                }
            }
            self.opened.insert(*l);
            n.open.insert(p, at);
            return;
        }
        let l = match a {
            Atom::Local(l) if !taken.contains(&l) => l,
            a => match self.let_(n.tests.parts.ty(p).clone(), Rhs::Atom(a), None) {
                Atom::Local(l) => l,
                _ => unreachable!("a local"),
            },
        };
        taken.push(l);
        self.has(n, p, l);
    }

    /// The part `p` is in the local `l`: its positions that patterns read are bound.
    fn has(&mut self, n: &mut Nested<'t>, p: u32, l: LocalId) {
        n.at.put(p, l);
        let Some(len) = n.tests.parts.ty(p).positions().map(<[Ty]>::len) else { return };
        let mut ls = vec![None; len];
        let within: Vec<(u32, Place)> = n.tests.parts.within(p).collect();
        for (q, at) in &within {
            if let Place::Position(k) = at {
                ls[*k as usize] = Some(self.local(Sym::EMPTY, n.tests.parts.ty(*q).clone(), LocalKind::Temp));
            }
        }
        if within.is_empty() {
            return;
        }
        self.emit(StmtKind::Unpack(ls.clone(), Atom::Local(l)), None);
        for (q, at) in within {
            if let Place::Position(k) = at
                && let Some(l) = ls[k as usize]
            {
                crate::interp::eval::deep(|| self.has(n, q, l));
            }
        }
    }

    /// The test or branch `k`, or that it is where to go on.
    fn go(&mut self, n: &mut Nested<'t>, k: u32) -> R<Atom> {
        if let Some(x) = n.exits.last()
            && let Some(e) = x.at.get(&k)
        {
            let Exit { tag, carries, .. } = &x.exits[*e];
            let mut carried: Vec<Atom> = carries.iter().map(|p| Atom::Local(n.at.now[p])).collect();
            let value = match carried.len() {
                0 => None,
                1 => carried.pop(),
                _ => Some(self.let_(x.sum.carried(*tag).expect("what it carries"), Rhs::Tuple(carried), None)),
            };
            let positions = x.sum.sum().is_some_and(|s| s.positions(*tag));
            return Ok(self.let_(x.sum.clone(), Rhs::Tag(TagMake { name: *tag, value, positions }), None));
        }
        match &n.tests.all[k as usize] {
            Test::Fail => Err("a case that leaves out a value".into()),
            Test::Leaf(b) => self.branch(n, *b, n.plan.written[k as usize] > 1),
            Test::Tag { .. } => self.written_test(n, k),
        }
    }

    /// The test `k`, and after it the tests and branches that several ways from it lead to.
    fn written_test(&mut self, n: &mut Nested<'t>, k: u32) -> R<Atom> {
        if stack_low() {
            return on_new_stack(|| self.written_test(n, k));
        }
        if n.plan.joins[k as usize].is_empty() {
            return self.test(n, k);
        }
        let (x, between) = exits(n, k);
        let sum = x.sum.clone();
        n.exits.push(x);
        let mut on = self.test(n, k)?;
        for j in &between {
            let x = n.exits.last().expect("those of this test");
            let (tag, carries) = (x.exits[x.at[j]].tag, x.exits[x.at[j]].carries.clone());
            let arm = self.exit(n, &sum, tag, &carries, |s, n| s.written_test(n, *j))?;
            let body = self.block(|_| Ok(on.clone()))?;
            let rest = Arm { tag: None, bind: None, form: Form::Whole, body, own: Own::Unknown };
            on = self.run(&sum, Rhs::Case(Case { on, arms: vec![arm, rest] }), n.span.clone());
        }
        let x = n.exits.pop().expect("those of this test");
        let mut arms = Vec::with_capacity(x.exits.len());
        for e in x.exits.iter().filter(|e| !between.contains(&e.to)) {
            arms.push(self.exit(n, &sum, e.tag, &e.carries, |s, n| match n.tests.all[e.to as usize] {
                Test::Tag { .. } if n.plan.after[e.to as usize] == Some(k) => s.written_test(n, e.to),
                _ => s.go(n, e.to),
            })?);
        }
        let ty = n.exits.last().map_or(n.ty, |x| &x.sum).clone();
        Ok(self.run(&ty, Rhs::Case(Case { on, arms }), n.span.clone()))
    }

    /// The arm of the tag `tag` of `sum`, which carries the parts `carries`.
    fn exit(&mut self, n: &mut Nested<'t>, sum: &Ty, tag: Sym, carries: &[u32], f: impl FnOnce(&mut Self, &mut Nested<'t>) -> R<Atom>) -> R<Arm> {
        let bind = sum.carried(tag).map(|ty| self.local(tag, ty, LocalKind::Temp));
        let before = n.at.was.len();
        let body = self.block(|s| {
            match (carries, bind) {
                ([p], Some(l)) => n.at.put(*p, l),
                (ps, Some(l)) => {
                    let ls: Vec<LocalId> = ps.iter().map(|p| s.local(Sym::EMPTY, n.tests.parts.ty(*p).clone(), LocalKind::Temp)).collect();
                    s.emit(StmtKind::Unpack(ls.iter().map(|l| Some(*l)).collect(), Atom::Local(l)), None);
                    ps.iter().zip(ls).for_each(|(p, l)| n.at.put(*p, l));
                }
                (_, None) => {}
            }
            f(s, n)
        })?;
        n.at.back(before);
        Ok(Arm { tag: Some(tag), bind, form: if bind.is_some() { Form::Carried } else { Form::Bare }, body, own: Own::Unknown })
    }

    fn test(&mut self, n: &mut Nested<'t>, k: u32) -> R<Atom> {
        let Test::Tag { on, arms, rest } = n.tests.all[k as usize].clone() else { return self.go(n, k) };
        let l = n.at.now[&on];
        let mut out = Vec::with_capacity(arms.len() + 1);
        for (tag, next) in arms {
            let c = n.tests.parts.find(on, Place::Carried(tag));
            let bind = c.map(|c| self.local(Sym::of_fmt(format_args!("#{tag}")), n.tests.parts.ty(c).clone(), LocalKind::Temp));
            let before = n.at.was.len();
            let body = self.block(|s| {
                if let (Some(c), Some(l)) = (c, bind) {
                    s.has(n, c, l);
                }
                s.go(n, next)
            })?;
            n.at.back(before);
            let form = if bind.is_some() { Form::Carried } else { Form::Bare };
            out.push(Arm { tag: Some(tag), bind, form, body, own: Own::Unknown });
        }
        if let Some(next) = rest {
            let body = self.block(|s| s.go(n, next))?;
            out.push(Arm { tag: None, bind: None, form: Form::Whole, body, own: Own::Unknown });
        }
        let ty = n.exits.last().map_or(n.ty, |x| &x.sum).clone();
        Ok(self.run(&ty, Rhs::Case(Case { on: Atom::Local(l), arms: out }), n.span.clone()))
    }

    /// The body of the branch `k`, where the locals of the parts it reads are known. Where it is written
    /// `again`, what it binds has locals of its own each time.
    fn branch(&mut self, n: &mut Nested<'t>, k: usize, again: bool) -> R<Atom> {
        let mut vars = Vec::new();
        if again {
            bound(&n.c.arms[k].body, &mut vars);
        }
        let was: Vec<Option<Atom>> = vars.iter().map(|v| self.at[*v as usize].clone()).collect();
        let before = n.at.was.len();
        let r = self.branch_once(n, k);
        n.at.back(before);
        vars.into_iter().zip(was).for_each(|(v, a)| self.at[v as usize] = a);
        r
    }

    fn branch_once(&mut self, n: &mut Nested<'t>, k: usize) -> R<Atom> {
        let a = &n.c.arms[k];
        for p in n.named[k].clone() {
            if let Some(at) = n.open.get(&p) {
                let l = self.made(n.tests.parts.ty(p).clone(), at.clone(), None);
                n.at.put(p, l);
            }
        }
        self.tell(n, 0, &a.shape);
        if let Some(v) = a.bind {
            let on = match a.shape.tag() {
                None => Some(0),
                Some(t) => n.tests.parts.find(0, Place::Carried(t)),
            };
            self.at[v as usize] = on.and_then(|p| n.at.now.get(&p)).map(|l| Atom::Local(*l));
        }
        self.result(&a.body, n.ty, n.tail)
    }

    /// Notes what the part `p` having the shape `s` tells. A part between, which nothing reads but a
    /// pattern, has a local that nothing binds where it has no other.
    fn tell(&mut self, n: &mut Nested<'t>, p: u32, s: &Shape) -> LocalId {
        crate::interp::eval::deep(|| {
            let l = match n.at.now.get(&p) {
                Some(l) => *l,
                None => {
                    let l = self.local(Sym::EMPTY, n.tests.parts.ty(p).clone(), LocalKind::Temp);
                    n.at.put(p, l);
                    l
                }
            };
            match s {
                Shape::Any | Shape::Name => {}
                Shape::Tag(t, c) if **c == Shape::Any => _ = self.told.tags.insert(l, (*t, None)),
                Shape::Tag(t, c) => {
                    let q = n.tests.parts.part(p, Place::Carried(*t));
                    let x = self.tell(n, q, c);
                    self.told.tags.insert(l, (*t, Some(x)));
                }
                Shape::Tuple(ps) => {
                    let mut ls = Vec::with_capacity(ps.len());
                    for (k, s) in ps.iter().enumerate() {
                        ls.push((*s != Shape::Any).then(|| {
                            let q = n.tests.parts.part(p, Place::Position(k as u32));
                            self.tell(n, q, s)
                        }));
                    }
                    self.told.positions.insert(l, ls);
                }
            }
            l
        })
    }
}

/// Adds to `out` the parts the shape `s` of the part `p` names.
fn names(tests: &Tests, p: u32, s: &Shape, out: &mut Vec<u32>) {
    crate::interp::eval::deep(|| {
        let at = |at: Place| tests.parts.find(p, at).expect("a part the pattern names");
        match s {
            Shape::Any => {}
            Shape::Name => out.push(p),
            Shape::Tag(_, c) if **c == Shape::Any => {}
            Shape::Tag(t, c) => names(tests, at(Place::Carried(*t)), c, out),
            Shape::Tuple(ps) => ps.iter().enumerate().filter(|(_, s)| **s != Shape::Any).for_each(|(k, s)| names(tests, at(Place::Position(k as u32)), s, out)),
        }
    })
}

/// Where the ways from the test `k` go on, and those of them that others lead to, which are written between:
/// the branches, what `k` is the `Plan::after` of, and what a test before it is.
fn exits(n: &Nested, k: u32) -> (Exits, Vec<u32>) {
    let (tests, plan) = (&n.tests, &n.plan);
    // The exits among the ways from `from`, which go on through those `through` holds.
    let ends = |from: u32, through: &dyn std::ops::Fn(u32) -> bool| {
        let (mut met, mut out, mut left) = (rustc_hash::FxHashSet::default(), Vec::new(), vec![from]);
        while let Some(t) = left.pop() {
            for c in tests.all[t as usize].next().filter(|c| met.insert(*c)) {
                let ends = matches!(tests.all[c as usize], Test::Leaf(_)) || plan.after[c as usize].is_some_and(|b| b >= k);
                if ends {
                    out.push(c);
                }
                if !ends || through(c) {
                    left.push(c);
                }
            }
        }
        out
    };
    let joins = &plan.joins[k as usize];
    let leads = |j: &u32| joins.len() > 1 && ends(*j, &|_| false).iter().any(|e| plan.after[*e as usize] == Some(k));
    let between: Vec<u32> = joins.iter().copied().filter(leads).collect();
    let mut to = ends(k, &|c| between.contains(&c));
    to.sort_unstable_by_key(|c| match tests.all[*c as usize] {
        Test::Leaf(b) => (0, b),
        _ => (1, tests.all.len() - *c as usize),
    });
    let width = to.len().to_string().len();
    let mut tags = Vec::with_capacity(to.len());
    let mut kinds = String::from("case#");
    let mut exits = Vec::with_capacity(to.len());
    for (i, c) in to.iter().enumerate() {
        let carries: Vec<u32> = plan.reads[*c as usize].iter().copied().filter(|p| !n.at.now.contains_key(p) && !n.open.contains_key(p)).collect();
        let ty = |p: &u32| tests.parts.ty(*p).clone();
        let carried = match &carries[..] {
            [] => None,
            [p] => Some(ty(p)),
            ps => Some(Ty::Tuple(ps.iter().map(ty).collect())),
        };
        kinds.push(match &carried {
            None => '0',
            Some(Ty::Tuple(_)) => '2',
            Some(_) => '1',
        });
        let tag = Sym::of_fmt(format_args!("#{i:0width$}"));
        tags.push((tag, carried));
        exits.push(Exit { to: *c, tag, carries });
    }
    let args: Arc<[Ty]> = tags.iter().filter_map(|(_, t)| t.clone()).collect();
    let sum = Ty::Sum(Arc::new(crate::types::Sum::new(tags.into(), Full::new(Sym::EMPTY, Sym::of(&kinds)), args)));
    (Exits { sum, at: to.into_iter().zip(0..).collect(), exits }, between)
}

/// Adds to `out` how often the body of each arm in `t` that binds a variable reads it, `reads` counting
/// the reads of each variable so far.
fn arm_reads(t: &Term, reads: &mut [usize], out: &mut FastMap<usize, usize>) {
    crate::interp::eval::deep(|| match &t.kind {
        Kind::Var(v) => reads[*v as usize] += 1,
        Kind::Case(c) => {
            arm_reads(&c.of, reads, out);
            for a in &c.arms {
                let before = a.bind.map(|v| reads[v as usize]);
                arm_reads(&a.body, reads, out);
                if let (Some(v), Some(n)) = (a.bind, before) {
                    out.insert(std::ptr::from_ref(a).addr(), reads[v as usize] - n);
                }
            }
        }
        k => parts_of(k, &mut |t| arm_reads(t, reads, out)),
    })
}

/// Adds to `out` the variables `t` binds.
fn bound(t: &Term, out: &mut Vec<VarId>) {
    crate::interp::eval::deep(|| {
        match &t.kind {
            Kind::Fn(f) => out.extend(&f.params),
            Kind::Case(c) => out.extend(c.arms.iter().filter_map(|a| a.bind)),
            Kind::Block(ss, _) => ss.iter().for_each(|s| match s {
                CoreStmt::Let(v, _) => out.push(*v),
                CoreStmt::Unpack(vs, _) => out.extend(vs.iter().flatten()),
                CoreStmt::Global(..) | CoreStmt::Do(_) => {}
            }),
            _ => {}
        }
        parts_of(&t.kind, &mut |t| bound(t, out));
    })
}

/// The terms in `t`, counted up to `most`.
fn size(t: &Term, most: usize) -> usize {
    let mut n = 1;
    parts_of(&t.kind, &mut |t| {
        if n < most {
            n += crate::interp::eval::deep(|| size(t, most - n));
        }
    });
    n
}
