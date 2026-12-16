//! A value of a sum that a `case` takes apart and nothing reads after it gives its memory to a value
//! an arm makes of a tag that carries one: the arm reads the positions it uses (`Rhs::Field`) and makes the
//! new value by `Rhs::Change`, which, for the same type and tag, leaves the positions put back where they
//! were, and changes the value itself where nothing else holds it.

use super::*;
use crate::interp::eval::deep;

pub(super) fn reuse(locals: &mut Vec<Local>, body: &mut Block) {
    let n = locals.len();
    let mut uses = Uses { reads: vec![0; n], binds: vec![0; n], bound_at: vec![0; n], read_at: vec![0; n], closures: 0 };
    uses.block(body, 0);
    Reuse { locals, uses }.block(body);
}

/// How often each local is read and bound, and in which closure, counting from the function itself as 0;
/// a branch is in the closure around it.
struct Uses {
    reads: Vec<u32>,
    binds: Vec<u32>,
    bound_at: Vec<u32>,
    read_at: Vec<u32>,
    closures: u32,
}

impl Uses {
    fn read(&mut self, a: &Atom, at: u32) {
        if let Atom::Local(l) = a {
            self.reads[*l as usize] += 1;
            self.read_at[*l as usize] = at;
        }
    }

    fn bind(&mut self, l: LocalId, at: u32) {
        self.binds[l as usize] += 1;
        self.bound_at[l as usize] = at;
    }

    fn block(&mut self, b: &Block, at: u32) {
        for s in &b.stmts {
            match &s.kind {
                StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => self.read(a, at),
                StmtKind::Let(_, r) | StmtKind::Do(r) => walk::atoms(r, &mut |a| self.read(a, at)),
            }
            walk::defines(s).for_each(|l| self.bind(l, at));
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            let inner = match r {
                Rhs::Closure(c) if !c.branch => {
                    self.closures += 1;
                    self.closures
                }
                _ => at,
            };
            match r {
                Rhs::Closure(c) => walk::closure_binds(c).for_each(|l| self.bind(l, inner)),
                Rhs::Case(c) => c.arms.iter().filter_map(|a| a.bind).for_each(|l| self.bind(l, at)),
                _ => {}
            }
            deep(|| walk::blocks(r).for_each(|b| self.block(b, inner)));
        }
        self.read(&b.ret, at);
    }
}

/// A value taken apart: its local, tag and type, the type its tag carries, the local of each position
/// where one is read, and whether the value of each is a word.
struct Open {
    x: LocalId,
    tag: Sym,
    ty: Ty,
    carried: Ty,
    at: Vec<Option<LocalId>>,
    word: Vec<bool>,
    index: FastMap<LocalId, usize>,
}

type FastMap<K, V> = crate::hash::FastMap<K, V>;

impl Open {
    fn place(&self, k: usize) -> Places {
        [Place { tag: self.tag, at: k, of: self.at.len() }].into()
    }

    /// Whether `a` is a position whose value is not a word.
    fn other(&self, a: &Atom) -> bool {
        matches!(a, Atom::Local(l) if self.index.get(l).is_some_and(|k| !self.word[*k]))
    }

    fn atom(&self, a: &Atom, seen: &mut Seen) {
        if let Atom::Local(l) = a
            && let Some(k) = self.index.get(l)
            && !seen.read.at[*k]
            && seen.found.insert(*k)
        {
            seen.left -= 1;
        }
    }

    /// The positions not `read` yet that `b` reads, in order.
    fn read_in(&self, b: &Block, read: &Read) -> Vec<usize> {
        let mut seen = Seen::of(read);
        self.reads(b, &mut seen);
        seen.sorted()
    }

    fn reads(&self, b: &Block, seen: &mut Seen) {
        self.atom(&b.ret, seen);
        b.stmts.iter().for_each(|s| self.stmt_reads(s, true, seen));
    }

    /// The positions not `read` yet that `s` reads, in its blocks too where `inside`.
    fn stmt_reads(&self, s: &Stmt, inside: bool, seen: &mut Seen) {
        if seen.left == 0 {
            return;
        }
        match &s.kind {
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => self.atom(a, seen),
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut |a| self.atom(a, seen));
                if inside {
                    deep(|| walk::blocks(r).for_each(|b| self.reads(b, seen)));
                }
            }
        }
    }

    /// The positions not `read` yet that `b` reads outside the blocks of the statements at `paths`, both in
    /// order.
    fn outside(&self, b: &Block, paths: &[usize], read: &Read) -> Vec<usize> {
        let mut seen = Seen::of(read);
        b.stmts.iter().enumerate().for_each(|(k, s)| self.stmt_reads(s, paths.binary_search(&k).is_err(), &mut seen));
        self.atom(&b.ret, &mut seen);
        seen.sorted()
    }
}

/// The positions a block around reads, and how many it does not.
struct Read {
    at: Vec<bool>,
    left: usize,
}

impl Read {
    fn set(&mut self, ks: &[usize], to: bool) {
        for k in ks {
            self.at[*k] = to;
        }
        self.left = if to { self.left - ks.len() } else { self.left + ks.len() };
    }
}

/// The positions found read that a block around does not, and how many are still to find.
struct Seen<'a> {
    read: &'a Read,
    found: rustc_hash::FxHashSet<usize>,
    left: usize,
}

impl Seen<'_> {
    fn of(read: &Read) -> Seen<'_> {
        Seen { read, found: Default::default(), left: read.left }
    }

    fn sorted(self) -> Vec<usize> {
        let mut out: Vec<usize> = self.found.into_iter().collect();
        out.sort_unstable();
        out
    }
}

/// Where a block makes the value: here, by a tag at the second place of a tuple at the first (the same
/// place where the tag carries one value); or in the blocks of the statements at these places, of which
/// one runs, each with where it makes the value if it does.
enum Plan {
    Here(usize, usize),
    Paths(Vec<(usize, Vec<Option<Plan>>)>),
}

/// By the place of each block planned, whether it reads a position whose value is not a word.
type Others = FastMap<usize, bool>;

/// Where `Reuse::apply` is: the positions a block around reads, the local each position is read into
/// where that is not its own, and whether the block is one of several of which one runs, which reads
/// positions into locals of its own.
struct Walk {
    read: Read,
    to: FastMap<LocalId, LocalId>,
    own: bool,
}

struct Reuse<'a> {
    locals: &'a mut Vec<Local>,
    uses: Uses,
}

impl Reuse<'_> {
    fn block(&mut self, b: &mut Block) {
        for s in &mut b.stmts {
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &mut s.kind else { continue };
            deep(|| walk::blocks_mut(r).for_each(|b| self.block(b)));
            if let Rhs::Case(Case { on: Atom::Local(x), arms }) = r
                && self.open(*x)
            {
                let mut made = false;
                for a in arms.iter_mut() {
                    made |= self.arm(*x, a);
                }
                if made {
                    arms.iter_mut().for_each(|a| self.leave(*x, a));
                }
            }
        }
    }

    /// Whether `x` may be taken apart in place: a value of a sum held in memory of its own, read only by one
    /// case, which runs once for each value it is bound to.
    fn open(&self, x: LocalId) -> bool {
        let (u, l) = (&self.uses, &self.locals[x as usize]);
        let i = x as usize;
        u.reads[i] == 1 && u.read_at[i] == u.bound_at[i] && u.binds[i] <= 1 && !l.shared && l.kind != LocalKind::Capture && l.ty.sum().is_some() && l.ty.opt_of().is_none()
    }

    fn arm(&mut self, x: LocalId, a: &mut Arm) -> bool {
        let (Some(tag), Some(c), Form::Carried) = (a.tag, a.bind, a.form) else { return false };
        let carried = self.locals[c as usize].ty.clone();
        let b = match carried {
            Ty::Tuple(_) => unpacked(&mut a.body, c),
            _ => &mut a.body,
        };
        let at = match (&carried, b.stmts.first().map(|s| &s.kind)) {
            (Ty::Tuple(_), Some(StmtKind::Unpack(ls, Atom::Local(y)))) if *y == c && self.uses.reads[c as usize] == 1 => ls.clone(),
            (Ty::Tuple(_), _) => return false,
            _ => vec![Some(c)],
        };
        if at.iter().flatten().any(|l| self.uses.binds[*l as usize] != 1 || self.locals[*l as usize].shared) {
            return false;
        }
        let word = at.iter().map(|l| l.is_some_and(|l| super::own::is_word(&self.locals[l as usize].ty))).collect();
        let index = at.iter().enumerate().filter_map(|(k, l)| Some(((*l)?, k))).collect();
        let o = Open { x, tag, ty: self.locals[x as usize].ty.clone(), carried, at, word, index };
        let unpack = (o.at.len() > 1).then(|| b.stmts.remove(0));
        let Some(plan) = self.plan(b, &o, &mut Others::default()) else {
            b.stmts.splice(0..0, unpack);
            return false;
        };
        self.apply(b, &o, plan, &mut Walk { read: Read { at: vec![false; o.at.len()], left: o.at.len() }, to: FastMap::default(), own: false });
        (a.bind, a.form) = (None, Form::Bare);
        true
    }

    /// An arm of a case of which another makes its value in place: it takes the value apart itself, so the
    /// case only reads the tag.
    fn leave(&mut self, x: LocalId, a: &mut Arm) {
        match (a.form, a.bind) {
            (Form::Carried, Some(_)) => {
                let inner = Arm { tag: a.tag, bind: a.bind.take(), form: Form::Carried, body: std::mem::take(&mut a.body), own: Own::Unknown };
                a.body = self.nested(x, inner);
                a.form = Form::Bare;
            }
            (Form::Whole, Some(w)) => {
                a.body.stmts.insert(0, stmt(StmtKind::Let(w, Rhs::Atom(Atom::Local(x)))));
                a.bind = None;
            }
            _ => {}
        }
    }

    /// A block that runs `arm` of a case of its own on `x`.
    fn nested(&mut self, x: LocalId, mut arm: Arm) -> Block {
        let inside = |l: LocalId| arm.bind == Some(l) || arm.body.stmts.iter().any(|s| walk::defines(s).any(|d| d == l));
        let (ret, r) = match arm.body.ret {
            Atom::Local(l) if inside(l) => {
                let r = self.local(l);
                (Atom::Local(r), Some(r))
            }
            _ => (std::mem::take(&mut arm.body.ret), None),
        };
        let case = Rhs::Case(Case { on: Atom::Local(x), arms: vec![arm] });
        let kind = match r {
            Some(r) => StmtKind::Let(r, case),
            None => StmtKind::Do(case),
        };
        Block { stmts: vec![stmt(kind)], ret, moves_ret: false }
    }

    /// A new local of the type of `l`.
    fn local(&mut self, l: LocalId) -> LocalId {
        let Local { name, ty, .. } = self.locals[l as usize].clone();
        self.fresh(name, ty)
    }

    fn fresh(&mut self, name: Sym, ty: Ty) -> LocalId {
        self.locals.push(Local { name, ty, kind: LocalKind::Temp, shared: false });
        for v in [&mut self.uses.reads, &mut self.uses.binds, &mut self.uses.bound_at, &mut self.uses.read_at] {
            v.push(0);
        }
        self.locals.len() as LocalId - 1
    }

    /// Where `b` makes the value of `o`, if it does with no position whose value is not a word read outside
    /// the blocks that make it.
    fn plan(&self, b: &Block, o: &Open, others: &mut Others) -> Option<Plan> {
        deep(|| {
            if let Some((i, k)) = self.made(b, o) {
                return Some(Plan::Here(i, k));
            }
            let paths = self.paths(b, o, others)?;
            let at: Vec<usize> = paths.iter().map(|(i, _)| *i).collect();
            let other = o.other(&b.ret) || b.stmts.iter().enumerate().any(|(k, s)| self.stmt_reads_other(s, at.binary_search(&k).is_err(), o, others));
            (!other).then_some(Plan::Paths(paths))
        })
    }

    /// Whether `b` reads a position of `o` whose value is not a word, inside its blocks too.
    fn reads_other(&self, b: &Block, o: &Open, others: &mut Others) -> bool {
        let place = std::ptr::from_ref(b) as usize;
        if let Some(is) = others.get(&place) {
            return *is;
        }
        let is = deep(|| o.other(&b.ret) || b.stmts.iter().any(|s| self.stmt_reads_other(s, true, o, others)));
        others.insert(place, is);
        is
    }

    /// `reads_other` of `s`, in its blocks too where `inside`.
    fn stmt_reads_other(&self, s: &Stmt, inside: bool, o: &Open, others: &mut Others) -> bool {
        match &s.kind {
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => o.other(a),
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                let mut is = false;
                walk::atoms(r, &mut |a| is |= o.other(a));
                is || inside && walk::blocks(r).any(|b| self.reads_other(b, o, others))
            }
        }
    }

    /// The first value of the tag and type of `o` made in `b` itself from what it makes there, else the first
    /// of another tag that carries one, of a sum held in memory of its own.
    fn made(&self, b: &Block, o: &Open) -> Option<(usize, usize)> {
        let (mut tuples, mut other) = (FastMap::default(), None);
        for (k, s) in b.stmts.iter().enumerate() {
            match &s.kind {
                StmtKind::Let(l, Rhs::Tuple(xs)) => {
                    tuples.entry(*l).or_insert((k, xs.len()));
                }
                StmtKind::Let(v, Rhs::Tag(TagMake { name, value: Some(value) })) => {
                    let t = &self.locals[*v as usize].ty;
                    let same = *name == o.tag && same_sum(t, &o.ty);
                    let Some(n) = (if same { Some(o.at.len()) } else { positions(t, *name) }) else { continue };
                    let at = match (n, value) {
                        (1, _) => k,
                        (_, Atom::Local(u)) if let Some((i, m)) = tuples.get(u) && *m == n && self.uses.reads[*u as usize] == 1 => *i,
                        _ => continue,
                    };
                    if same {
                        return Some((at, k));
                    }
                    other = other.or(Some((at, k)));
                }
                _ => {}
            }
        }
        other
    }

    /// The last statement of `b` whose blocks, of which one runs, make the value somewhere: a case, a scope,
    /// or a call given branches made in `b`; the places of the statements those blocks are in, with the plan
    /// of each block.
    fn paths(&self, b: &Block, o: &Open, others: &mut Others) -> Option<Vec<(usize, Vec<Option<Plan>>)>> {
        let mut branches: FastMap<LocalId, Vec<usize>> = FastMap::default();
        for (i, s) in b.stmts.iter().enumerate() {
            if let StmtKind::Let(l, Rhs::Closure(f)) = &s.kind
                && f.branch
            {
                branches.entry(*l).or_default().push(i);
            }
        }
        for k in (0..b.stmts.len()).rev() {
            let at: Vec<usize> = match &b.stmts[k].kind {
                StmtKind::Let(_, Rhs::Case(_) | Rhs::Scope(_)) | StmtKind::Do(Rhs::Case(_) | Rhs::Scope(_)) => vec![k],
                StmtKind::Let(_, Rhs::Builtin(c)) | StmtKind::Do(Rhs::Builtin(c)) => {
                    let given = c.args.iter().chain(&c.last).filter_map(|a| match a {
                        Atom::Local(l) => branches.get(l),
                        _ => None,
                    });
                    let mut at: Vec<usize> = given.flatten().copied().filter(|i| *i < k).collect();
                    at.sort_unstable();
                    at.dedup();
                    at
                }
                _ => continue,
            };
            let plans: Vec<(usize, Vec<Option<Plan>>)> = at.into_iter().map(|i| (i, self.blocks_of(&b.stmts[i]).map(|b| self.plan(b, o, others)).collect())).collect();
            if plans.iter().any(|(_, ps)| ps.iter().any(Option::is_some)) {
                return Some(plans);
            }
        }
        None
    }

    fn blocks_of<'s>(&self, s: &'s Stmt) -> impl Iterator<Item = &'s Block> {
        let r = match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => Some(r),
            _ => None,
        };
        r.into_iter().flat_map(walk::blocks)
    }

    /// Makes the value of `o` in place in `b` as `plan` says.
    fn apply(&mut self, b: &mut Block, o: &Open, plan: Plan, w: &mut Walk) {
        deep(|| match plan {
            Plan::Here(i, k) => {
                let StmtKind::Let(v, Rhs::Tag(TagMake { name, value: Some(value) })) = &b.stmts[k].kind else { unreachable!("a value made") };
                let (v, name) = (*v, *name);
                let xs = match &b.stmts[i].kind {
                    StmtKind::Let(_, Rhs::Tuple(xs)) if i < k => xs.clone(),
                    _ => vec![value.clone()],
                };
                let rhs = match name == o.tag && same_sum(&self.locals[v as usize].ty, &o.ty) {
                    true => {
                        let with: Vec<(Atom, Places)> = xs.into_iter().enumerate().filter(|(k, a)| o.at[*k].is_none_or(|l| *a != Atom::Local(l))).map(|(k, a)| (a, o.place(k))).collect();
                        match with.is_empty() {
                            true => Rhs::Atom(Atom::Local(o.x)),
                            false => Rhs::Change(Change { on: Atom::Local(o.x), with, from: None }),
                        }
                    }
                    false => {
                        let n = xs.len();
                        let with = xs.into_iter().enumerate().map(|(k, a)| (a, [Place { tag: name, at: k, of: n }].into())).collect();
                        Rhs::Change(Change { on: Atom::Local(o.x), with, from: Some(o.tag) })
                    }
                };
                b.stmts[k].kind = StmtKind::Let(v, rhs);
                if i < k {
                    b.stmts.remove(i);
                }
                let (reads, added) = self.read_first(o, &o.read_in(b, &w.read), w);
                rename(b, &w.to);
                added.iter().for_each(|l| _ = w.to.remove(l));
                b.stmts.splice(0..0, reads);
            }
            Plan::Paths(paths) => {
                let at: Vec<usize> = paths.iter().map(|(i, _)| *i).collect();
                let outside = o.outside(b, &at, &w.read);
                let (reads, added) = self.read_first(o, &outside, w);
                if !w.to.is_empty() {
                    put(&mut b.ret, &w.to);
                    b.stmts.iter_mut().enumerate().for_each(|(k, s)| rename_stmt(s, &w.to, at.binary_search(&k).is_err()));
                }
                w.read.set(&outside, true);
                let own = std::mem::replace(&mut w.own, true);
                for (p, plans) in paths {
                    let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &mut b.stmts[p].kind else { continue };
                    for (path, plan) in walk::blocks_mut(r).zip(plans) {
                        match plan {
                            Some(plan) => self.apply(path, o, plan, w),
                            None => self.take_apart(path, o, w),
                        }
                    }
                }
                w.own = own;
                w.read.set(&outside, false);
                added.iter().for_each(|l| _ = w.to.remove(l));
                b.stmts.splice(0..0, reads);
            }
        })
    }

    /// Takes the value of `o` apart at the start of `b`, one of several blocks of which one runs, which does
    /// not make it, where `b` reads a position.
    fn take_apart(&mut self, b: &mut Block, o: &Open, w: &mut Walk) {
        let read = o.read_in(b, &w.read);
        let mut ls = vec![None; if read.is_empty() { 0 } else { o.at.len() }];
        let mut added = Vec::new();
        for k in read {
            let Some(l) = o.at[k] else { continue };
            let m = self.local(l);
            w.to.insert(l, m);
            added.push(l);
            ls[k] = Some(m);
        }
        rename(b, &w.to);
        added.iter().for_each(|l| _ = w.to.remove(l));
        if ls.is_empty() {
            return;
        }
        let mut body = std::mem::take(b);
        let bind = match ls[..] {
            [Some(l)] => l,
            _ => {
                let c = self.fresh(Sym::EMPTY, o.carried.clone());
                body.stmts.insert(0, stmt(StmtKind::Unpack(ls, Atom::Local(c))));
                c
            }
        };
        *b = self.nested(o.x, Arm { tag: Some(o.tag), bind: Some(bind), form: Form::Carried, body, own: Own::Unknown });
    }

    /// The statements that read the positions of `o` at `read`, into locals of their own where `w.own`,
    /// which are added to `w.to`; and the locals of the positions so added.
    fn read_first(&mut self, o: &Open, read: &[usize], w: &mut Walk) -> (Vec<Stmt>, Vec<LocalId>) {
        let (mut reads, mut added) = (Vec::new(), Vec::new());
        for &k in read {
            let Some(l) = o.at[k] else { continue };
            let into = match w.own {
                true => {
                    let m = self.local(l);
                    w.to.insert(l, m);
                    added.push(l);
                    m
                }
                false => l,
            };
            reads.push(stmt(StmtKind::Let(into, Rhs::Field(Field { on: Atom::Local(o.x), at: o.place(k), takes: false }))));
        }
        (reads, added)
    }
}

/// The block of `b`, or of the scopes it starts with, that starts by taking apart the tuple `c`.
fn unpacked(b: &mut Block, c: LocalId) -> &mut Block {
    let inner = match b.stmts.first().map(|s| &s.kind) {
        Some(StmtKind::Unpack(_, Atom::Local(y))) if *y == c => false,
        Some(StmtKind::Let(_, Rhs::Scope(_)) | StmtKind::Do(Rhs::Scope(_))) => true,
        _ => false,
    };
    if !inner {
        return b;
    }
    match &mut b.stmts[0].kind {
        StmtKind::Let(_, Rhs::Scope(s)) | StmtKind::Do(Rhs::Scope(s)) => unpacked(s, c),
        _ => unreachable!("a scope"),
    }
}

/// The number of positions of what the tag `tag` of `t` carries, where `t` is a sum held in memory of its
/// own and the tag carries a value.
fn positions(t: &Ty, tag: Sym) -> Option<usize> {
    let s = t.sum().filter(|_| t.opt_of().is_none())?;
    match s.tag(tag)?? {
        Ty::Tuple(ts) => Some(ts.len()),
        _ => Some(1),
    }
}

/// Whether `a` and `b` are the same sum, written out once or not.
fn same_sum(a: &Ty, b: &Ty) -> bool {
    matches!((a.sum(), b.sum()), (Some(s), Some(t)) if s == t)
}

fn stmt(kind: StmtKind) -> Stmt {
    Stmt { kind, span: None, moves: Vec::new(), in_place: false, lends: Vec::new(), take: false }
}

fn put(a: &mut Atom, to: &FastMap<LocalId, LocalId>) {
    if let Atom::Local(l) = a
        && let Some(m) = to.get(l)
    {
        *l = *m;
    }
}

/// Reads each local of `to` in `b` as the one it maps to.
fn rename(b: &mut Block, to: &FastMap<LocalId, LocalId>) {
    if to.is_empty() {
        return;
    }
    put(&mut b.ret, to);
    b.stmts.iter_mut().for_each(|s| rename_stmt(s, to, true));
}

/// `rename` of `s`, in its blocks too where `inside`.
fn rename_stmt(s: &mut Stmt, to: &FastMap<LocalId, LocalId>, inside: bool) {
    match &mut s.kind {
        StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => put(a, to),
        StmtKind::Let(_, r) | StmtKind::Do(r) => {
            walk::atoms_mut(r, &mut |a| put(a, to));
            if inside {
                deep(|| walk::blocks_mut(r).for_each(|b| rename(b, to)));
            }
        }
    }
}
