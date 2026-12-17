//! A `case` whose patterns test more than one tag: cases of one tag each, in the order of
//! `patterns::Tree`. A branch that several of its leaves run is written at each where it is small;
//! else the leaves give which branch runs, a value of a sum made for it, and a case on that runs it.

use super::*;
use crate::hash::FastMap;
use crate::sema::core::parts_of;
use crate::types::patterns::{self, Place, Shape, Tests, Tree};

/// How many terms the branches written again may add.
const AGAIN: usize = 32;

/// What patterns tell of locals: the tag one has and the local of what that carries, where a pattern
/// reads it; the locals of the positions of a tuple.
#[derive(Default)]
pub(super) struct Told {
    tags: FastMap<LocalId, (Sym, Option<LocalId>)>,
    positions: FastMap<LocalId, Vec<Option<LocalId>>>,
}

/// The sum whose tags are the branches, and each tag with the parts it carries.
type Picks = (Ty, Vec<(Sym, Vec<u32>)>);

struct Nested<'t> {
    c: &'t core::Case,
    tests: Tests,
    /// The local of each part, where the code is.
    at: FastMap<u32, LocalId>,
    /// The part each branch starts on, where it reads that besides what its pattern names.
    whole: Vec<Option<u32>>,
    ty: &'t Ty,
    tail: bool,
    /// Where the leaves give which branch runs.
    picks: Option<Picks>,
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

    pub(super) fn nested(&mut self, t: &'t Term, c: &'t core::Case, on: Atom, tail: bool) -> R<Atom> {
        let on = match on {
            Atom::Local(l) => l,
            a => match self.let_(c.of.ty.clone(), Rhs::Atom(a), None) {
                Atom::Local(l) => l,
                _ => unreachable!("a local"),
            },
        };
        let shapes: Vec<&Shape> = c.arms.iter().map(|a| &a.shape).collect();
        let mut tests = patterns::tests(&c.of.ty, &shapes);
        let whole = c.arms.iter().map(|a| {
            let v = a.bind.filter(|v| reads_whole(&a.body, *v))?;
            debug_assert_eq!(self.code.vars[v as usize].ty, *tests.parts.ty(0).carried(a.shape.tag().unwrap_or(Sym::EMPTY)).as_ref().unwrap_or(tests.parts.ty(0)));
            Some(a.shape.tag().map_or(0, |t| tests.parts.part(0, Place::Carried(t))))
        });
        let whole: Vec<Option<u32>> = whole.collect();
        let again = c.arms.iter().zip(&tests.leaves).filter(|(_, n)| **n > 1);
        let again = again.fold(0usize, |all, (a, n)| all.saturating_add(size(&a.body, AGAIN + 1).saturating_mul(n - 1)));
        let mut n = Nested { c, tests, at: FastMap::default(), whole, ty: &t.ty, tail, picks: None };
        if again > AGAIN {
            n.picks = Some(picks(&n));
        }
        let tree = std::mem::replace(&mut n.tests.tree, Tree::Fail);
        self.arms += 1;
        let r = self.tests_of(t, &mut n, on, &tree);
        self.arms -= 1;
        r
    }

    fn tests_of(&mut self, t: &'t Term, n: &mut Nested<'t>, on: LocalId, tree: &Tree) -> R<Atom> {
        self.has(n, 0, on);
        let picked = self.tree(n, tree, self.span(t))?;
        let Some((sum, tags)) = n.picks.take() else { return Ok(picked) };
        let mut arms = Vec::with_capacity(tags.len());
        for (k, (tag, carries)) in tags.iter().enumerate() {
            if n.tests.leaves[k] == 0 {
                continue;
            }
            let bind = sum.carried(*tag).map(|ty| self.local(*tag, ty, LocalKind::Temp));
            let body = self.block(|s| {
                n.at.clear();
                n.at.insert(0, on);
                match (&carries[..], bind) {
                    ([p], Some(l)) => _ = n.at.insert(*p, l),
                    (ps, Some(l)) => {
                        let ls: Vec<LocalId> = ps.iter().map(|p| s.local(Sym::EMPTY, n.tests.parts.ty(*p).clone(), LocalKind::Temp)).collect();
                        s.emit(StmtKind::Unpack(ls.iter().map(|l| Some(*l)).collect(), Atom::Local(l)), None);
                        n.at.extend(ps.iter().copied().zip(ls));
                    }
                    (_, None) => {}
                }
                s.branch(n, k)
            })?;
            let form = if bind.is_some() { Form::Carried } else { Form::Bare };
            arms.push(Arm { tag: Some(*tag), bind, form, body, own: Own::Unknown });
        }
        Ok(self.run(n.ty, Rhs::Case(Case { on: picked, arms }), self.span(t)))
    }

    /// The part `p` is in the local `l`: its positions that patterns read are bound.
    fn has(&mut self, n: &mut Nested<'t>, p: u32, l: LocalId) {
        n.at.insert(p, l);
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

    fn tree(&mut self, n: &mut Nested<'t>, tree: &Tree, span: Option<Span>) -> R<Atom> {
        if stack_low() {
            return on_new_stack(|| self.tree(n, tree, span));
        }
        let (on, arms, rest) = match tree {
            Tree::Fail => return Err("a case that leaves out a value".into()),
            Tree::Leaf(k) => return self.leaf(n, *k),
            Tree::Tag { on, arms, rest } => (*on, arms, rest),
        };
        let l = n.at[&on];
        let mut out = Vec::with_capacity(arms.len() + 1);
        for (tag, under) in arms {
            let c = n.tests.parts.find(on, Place::Carried(*tag));
            let bind = c.map(|c| self.local(Sym::of_fmt(format_args!("#{tag}")), n.tests.parts.ty(c).clone(), LocalKind::Temp));
            let body = self.block(|s| {
                if let (Some(c), Some(l)) = (c, bind) {
                    s.has(n, c, l);
                }
                s.tree(n, under, span.clone())
            })?;
            let form = if bind.is_some() { Form::Carried } else { Form::Bare };
            out.push(Arm { tag: Some(*tag), bind, form, body, own: Own::Unknown });
        }
        if let Some(under) = rest {
            let body = self.block(|s| s.tree(n, under, span.clone()))?;
            out.push(Arm { tag: None, bind: None, form: Form::Whole, body, own: Own::Unknown });
        }
        let ty = n.picks.as_ref().map_or(n.ty, |(sum, _)| sum).clone();
        Ok(self.run(&ty, Rhs::Case(Case { on: Atom::Local(l), arms: out }), span))
    }

    /// The branch `k` runs, or is picked.
    fn leaf(&mut self, n: &mut Nested<'t>, k: usize) -> R<Atom> {
        let Some((sum, tags)) = &n.picks else { return self.branch(n, k) };
        let (tag, carries) = &tags[k];
        let mut carried: Vec<Atom> = carries.iter().map(|p| Atom::Local(n.at[p])).collect();
        let value = match carried.len() {
            0 => None,
            1 => carried.pop(),
            _ => {
                let ty = sum.carried(*tag).expect("what it carries");
                Some(self.let_(ty, Rhs::Tuple(carried), None))
            }
        };
        let positions = sum.sum().is_some_and(|s| s.positions(*tag));
        Ok(self.let_(sum.clone(), Rhs::Tag(TagMake { name: *tag, value, positions }), None))
    }

    /// The body of the branch `k`, where the locals of the parts its pattern names are known. What it binds
    /// has locals of its own each time it is written.
    fn branch(&mut self, n: &mut Nested<'t>, k: usize) -> R<Atom> {
        if n.picks.is_some() || n.tests.leaves[k] == 1 {
            return self.branch_once(n, k);
        }
        let mut vars = Vec::new();
        bound(&n.c.arms[k].body, &mut vars);
        let before: Vec<Option<Atom>> = vars.iter().map(|v| self.at[*v as usize].clone()).collect();
        let r = self.branch_once(n, k);
        vars.into_iter().zip(before).for_each(|(v, a)| self.at[v as usize] = a);
        r
    }

    fn branch_once(&mut self, n: &mut Nested<'t>, k: usize) -> R<Atom> {
        let a = &n.c.arms[k];
        self.tell(n, 0, &a.shape);
        if let Some(v) = a.bind {
            let on = match a.shape.tag() {
                None => n.at.get(&0).copied(),
                Some(t) => n.tests.parts.find(0, Place::Carried(t)).and_then(|c| n.at.get(&c).copied()),
            };
            self.at[v as usize] = on.map(Atom::Local);
        }
        self.result(&a.body, n.ty, n.tail)
    }

    /// Notes what the part `p` having the shape `s` tells. A part between, which nothing reads but a
    /// pattern, has a local that nothing binds where it has no other.
    fn tell(&mut self, n: &mut Nested<'t>, p: u32, s: &Shape) {
        crate::interp::eval::deep(|| {
            let within = |me: &mut Self, n: &mut Nested<'t>, at: Place| {
                let q = n.tests.parts.part(p, at);
                let l = match n.at.get(&q) {
                    Some(l) => *l,
                    None => {
                        let l = me.local(Sym::EMPTY, n.tests.parts.ty(q).clone(), LocalKind::Temp);
                        n.at.insert(q, l);
                        l
                    }
                };
                (q, l)
            };
            let l = n.at[&p];
            match s {
                Shape::Any | Shape::Name => {}
                Shape::Tag(t, c) if **c == Shape::Any => _ = self.told.tags.insert(l, (*t, None)),
                Shape::Tag(t, c) => {
                    let (q, x) = within(self, n, Place::Carried(*t));
                    self.told.tags.insert(l, (*t, Some(x)));
                    self.tell(n, q, c);
                }
                Shape::Tuple(ps) => {
                    let mut ls = Vec::with_capacity(ps.len());
                    for (k, s) in ps.iter().enumerate() {
                        ls.push((*s != Shape::Any).then(|| {
                            let (q, x) = within(self, n, Place::Position(k as u32));
                            self.tell(n, q, s);
                            x
                        }));
                    }
                    self.told.positions.insert(l, ls);
                }
            }
        })
    }
}

/// The sum whose tags are the branches of `n`, and the parts each carries: those its pattern names and the
/// one it starts on, but the whole value.
fn picks(n: &Nested) -> Picks {
    fn named(n: &Nested, p: u32, s: &Shape, out: &mut Vec<u32>) {
        crate::interp::eval::deep(|| {
            let at = |at: Place| n.tests.parts.find(p, at).expect("a part the pattern names");
            match s {
                Shape::Any => {}
                Shape::Name => out.push(p),
                Shape::Tag(_, c) if **c == Shape::Any => {}
                Shape::Tag(t, c) => named(n, at(Place::Carried(*t)), c, out),
                Shape::Tuple(ps) => ps.iter().enumerate().filter(|(_, s)| **s != Shape::Any).for_each(|(k, s)| named(n, at(Place::Position(k as u32)), s, out)),
            }
        })
    }
    let width = n.c.arms.len().to_string().len();
    let (mut tags, mut all) = (Vec::new(), Vec::new());
    let mut kinds = String::from("case#");
    for (k, a) in n.c.arms.iter().enumerate() {
        let mut ps = Vec::new();
        if n.tests.leaves[k] > 0 {
            named(n, 0, &a.shape, &mut ps);
            ps.extend(n.whole[k]);
        }
        ps.sort_unstable();
        ps.dedup();
        ps.retain(|p| *p != 0);
        let ty = |p: &u32| n.tests.parts.ty(*p).clone();
        let carries = match &ps[..] {
            [] => None,
            [p] => Some(ty(p)),
            ps => Some(Ty::Tuple(ps.iter().map(ty).collect())),
        };
        kinds.push(match &carries {
            None => '0',
            Some(Ty::Tuple(_)) => '2',
            Some(_) => '1',
        });
        let tag = Sym::of_fmt(format_args!("#{k:0width$}"));
        tags.push((tag, carries));
        all.push((tag, ps));
    }
    let args: Arc<[Ty]> = tags.iter().filter_map(|(_, t)| t.clone()).collect();
    (Ty::Sum(Arc::new(crate::types::Sum::new(tags.into(), Full::new(Sym::EMPTY, Sym::of(&kinds)), args))), all)
}

/// Whether `t`, the body of an arm that starts on `v`, reads that after the pattern takes it apart.
fn reads_whole(t: &Term, v: VarId) -> bool {
    let is = |t: &Term| matches!(t.kind, Kind::Var(x) if x == v);
    let opens = match &t.kind {
        Kind::Block(ss, _) => match ss.first() {
            Some(CoreStmt::Unpack(_, t)) => is(t),
            Some(CoreStmt::Let(_, Term { kind: Kind::Case(c), .. })) => c.known && is(&c.of),
            _ => false,
        },
        _ => false,
    };
    reads(t, v) > usize::from(opens)
}

fn reads(t: &Term, v: VarId) -> usize {
    crate::interp::eval::deep(|| {
        let mut n = usize::from(matches!(t.kind, Kind::Var(x) if x == v));
        parts_of(&t.kind, &mut |t| n += reads(t, v));
        n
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
