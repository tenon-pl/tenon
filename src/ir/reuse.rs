//! A value of a sum that a `case` takes apart and nothing reads after it is made again in its own
//! memory where an arm makes one of the same type and tag: the arm reads the positions it uses
//! (`Rhs::Field`) and makes the new value by `Rhs::Change`, which leaves the positions put back where they
//! were and changes the value itself where nothing else holds it.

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

/// A value taken apart: its local, tag and type, the type its tag carries, and the local of each position
/// where one is read, with whether a block around has read it already.
#[derive(Clone)]
struct Open {
    x: LocalId,
    tag: Sym,
    ty: Ty,
    carried: Ty,
    at: Vec<Option<LocalId>>,
    read: Vec<bool>,
    index: crate::hash::FastMap<LocalId, usize>,
}

impl Open {
    fn new(x: LocalId, tag: Sym, ty: Ty, carried: Ty, at: Vec<Option<LocalId>>) -> Open {
        let index = at.iter().enumerate().filter_map(|(k, l)| Some(((*l)?, k))).collect();
        Open { x, tag, ty, carried, read: vec![false; at.len()], at, index }
    }

    fn place(&self, k: usize) -> Places {
        [Place { tag: self.tag, at: k, of: self.at.len() }].into()
    }

    /// The positions not read yet that `b` reads.
    fn read_in(&self, b: &Block) -> Vec<bool> {
        let mut out = vec![false; self.at.len()];
        self.reads(b, &mut out);
        out
    }

    fn reads(&self, b: &Block, out: &mut [bool]) {
        let mut read = |a: &Atom| {
            if let Atom::Local(l) = a
                && let Some(k) = self.index.get(l)
                && !self.read[*k]
            {
                out[*k] = true;
            }
        };
        read(&b.ret);
        b.stmts.iter().for_each(|s| self.stmt_reads(s, true, out));
    }

    /// The positions not read yet that `s` reads, in its blocks too where `inside`.
    fn stmt_reads(&self, s: &Stmt, inside: bool, out: &mut [bool]) {
        let mut read = |a: &Atom| {
            if let Atom::Local(l) = a
                && let Some(k) = self.index.get(l)
                && !self.read[*k]
            {
                out[*k] = true;
            }
        };
        match &s.kind {
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => read(a),
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut read);
                if inside {
                    deep(|| walk::blocks(r).for_each(|b| self.reads(b, out)));
                }
            }
        }
    }

    /// The positions not read yet that `b` reads outside the blocks of the statements at `paths`.
    fn outside(&self, b: &Block, paths: &[usize]) -> Vec<bool> {
        let mut out = vec![false; self.at.len()];
        b.stmts.iter().enumerate().for_each(|(k, s)| self.stmt_reads(s, !paths.contains(&k), &mut out));
        self.reads(&Block { stmts: Vec::new(), ret: b.ret.clone(), moves_ret: false }, &mut out);
        out
    }
}

/// Where a block makes the value: here, by a tag at the second place of a tuple at the first (the same
/// place where the tag carries one value); or in the blocks of the statements at these places, of which
/// one runs.
enum Plan {
    Here(usize, usize),
    Paths(Vec<usize>),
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
        let o = Open::new(x, tag, self.locals[x as usize].ty.clone(), carried, at);
        let unpack = (o.at.len() > 1).then(|| b.stmts.remove(0));
        if self.plan(b, &o).is_none() {
            b.stmts.splice(0..0, unpack);
            return false;
        }
        self.apply(b, &o);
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

    fn plan(&self, b: &Block, o: &Open) -> Option<Plan> {
        deep(|| {
            if let Some((i, k)) = self.made(b, o) {
                return Some(Plan::Here(i, k));
            }
            let paths = self.paths(b, o)?;
            let outside = o.outside(b, &paths);
            let word = |k: usize| o.at[k].is_some_and(|l| super::own::is_word(&self.locals[l as usize].ty));
            (0..o.at.len()).all(|k| !outside[k] || word(k)).then_some(Plan::Paths(paths))
        })
    }

    /// The first value of the tag and type of `o` made in `b` itself from what it makes there.
    fn made(&self, b: &Block, o: &Open) -> Option<(usize, usize)> {
        b.stmts.iter().enumerate().find_map(|(k, s)| {
            let StmtKind::Let(v, Rhs::Tag(TagMake { name, value: Some(value) })) = &s.kind else { return None };
            if *name != o.tag || !same_sum(&self.locals[*v as usize].ty, &o.ty) {
                return None;
            }
            if o.at.len() == 1 {
                return Some((k, k));
            }
            let Atom::Local(u) = value else { return None };
            let i = b.stmts[..k].iter().position(|s| matches!(&s.kind, StmtKind::Let(l, Rhs::Tuple(_)) if l == u))?;
            (self.uses.reads[*u as usize] == 1).then_some((i, k))
        })
    }

    /// The last statement of `b` whose blocks, of which one runs, make the value somewhere: a case, a scope,
    /// or a call given branches made in `b`; the places of the statements those blocks are in.
    fn paths(&self, b: &Block, o: &Open) -> Option<Vec<usize>> {
        (0..b.stmts.len()).rev().find_map(|k| {
            let paths: Vec<usize> = match &b.stmts[k].kind {
                StmtKind::Let(_, Rhs::Case(_) | Rhs::Scope(_)) | StmtKind::Do(Rhs::Case(_) | Rhs::Scope(_)) => vec![k],
                StmtKind::Let(_, Rhs::Builtin(c)) | StmtKind::Do(Rhs::Builtin(c)) => {
                    let given = |l: &LocalId| c.args.iter().chain(&c.last).any(|a| *a == Atom::Local(*l));
                    (0..k).filter(|i| matches!(&b.stmts[*i].kind, StmtKind::Let(l, Rhs::Closure(f)) if f.branch && given(l))).collect()
                }
                _ => return None,
            };
            paths.iter().any(|i| self.blocks_of(&b.stmts[*i]).any(|b| self.plan(b, o).is_some())).then_some(paths)
        })
    }

    fn blocks_of<'s>(&self, s: &'s Stmt) -> impl Iterator<Item = &'s Block> {
        let r = match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => Some(r),
            _ => None,
        };
        r.into_iter().flat_map(walk::blocks)
    }

    /// Makes the value of `o` in place in `b`, which `plan` finds does.
    fn apply(&mut self, b: &mut Block, o: &Open) {
        match self.plan(b, o) {
            Some(Plan::Here(i, k)) => {
                let StmtKind::Let(v, Rhs::Tag(TagMake { value: Some(value), .. })) = &b.stmts[k].kind else { unreachable!("a value made") };
                let v = *v;
                let xs = match &b.stmts[i].kind {
                    StmtKind::Let(_, Rhs::Tuple(xs)) if i < k => xs.clone(),
                    _ => vec![value.clone()],
                };
                let with: Vec<(Atom, Places)> = xs.into_iter().enumerate().filter(|(k, a)| o.at[*k].is_none_or(|l| *a != Atom::Local(l))).map(|(k, a)| (a, o.place(k))).collect();
                b.stmts[k].kind = StmtKind::Let(v, match with.is_empty() {
                    true => Rhs::Atom(Atom::Local(o.x)),
                    false => Rhs::Change(Change { on: Atom::Local(o.x), with }),
                });
                if i < k {
                    b.stmts.remove(i);
                }
                self.read_first(b, o, &o.read_in(b));
            }
            Some(Plan::Paths(paths)) => {
                let outside = o.outside(b, &paths);
                let mut inner = o.clone();
                (0..o.at.len()).filter(|k| outside[*k]).for_each(|k| inner.read[k] = true);
                for p in paths {
                    let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &mut b.stmts[p].kind else { continue };
                    for path in walk::blocks_mut(r) {
                        self.path(path, &inner);
                    }
                }
                self.read_first(b, o, &outside);
            }
            None => unreachable!("a block that makes the value"),
        }
    }

    /// `b`, one of the blocks of which one runs, given locals of its own for the positions it reads first.
    fn path(&mut self, b: &mut Block, o: &Open) {
        let mut own = o.clone();
        let mut to = crate::hash::FastMap::default();
        for (k, read) in o.read_in(b).into_iter().enumerate() {
            if let Some(l) = o.at[k].filter(|_| read) {
                let m = self.local(l);
                to.insert(l, m);
                own.at[k] = Some(m);
            }
        }
        own.index = own.at.iter().enumerate().filter_map(|(k, l)| Some(((*l)?, k))).collect();
        rename(b, &to);
        match self.plan(b, &own) {
            Some(_) => self.apply(b, &own),
            None => self.take_apart(b, &own),
        }
    }

    /// Takes the value of `o` apart at the start of `b`, which does not make it, where `b` reads a position.
    fn take_apart(&mut self, b: &mut Block, o: &Open) {
        let read = o.read_in(b);
        if !read.contains(&true) {
            return;
        }
        let ls: Vec<Option<LocalId>> = o.at.iter().zip(&read).map(|(l, r)| l.filter(|_| *r)).collect();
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

    /// Reads at the start of `b` the positions of `o` marked in `read`.
    fn read_first(&self, b: &mut Block, o: &Open, read: &[bool]) {
        let reads = (0..o.at.len()).filter(|k| read[*k] && !o.read[*k]).filter_map(|k| {
            let l = o.at[k]?;
            Some(stmt(StmtKind::Let(l, Rhs::Field(Field { on: Atom::Local(o.x), at: o.place(k), takes: false }))))
        });
        let reads: Vec<Stmt> = reads.collect();
        b.stmts.splice(0..0, reads);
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

/// Whether `a` and `b` are the same sum, written out once or not.
fn same_sum(a: &Ty, b: &Ty) -> bool {
    matches!((a.sum(), b.sum()), (Some(s), Some(t)) if s == t)
}

fn stmt(kind: StmtKind) -> Stmt {
    Stmt { kind, span: None, moves: Vec::new(), in_place: false, lends: Vec::new() }
}

/// Reads each local of `to` in `b` as the one it maps to.
fn rename(b: &mut Block, to: &crate::hash::FastMap<LocalId, LocalId>) {
    if to.is_empty() {
        return;
    }
    let mut put = |a: &mut Atom| {
        if let Atom::Local(l) = a
            && let Some(m) = to.get(l)
        {
            *l = *m;
        }
    };
    put(&mut b.ret);
    for s in &mut b.stmts {
        match &mut s.kind {
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => put(a),
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms_mut(r, &mut put);
                deep(|| walk::blocks_mut(r).for_each(|b| rename(b, to)));
            }
        }
    }
}
