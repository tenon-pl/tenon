//! The walks over a function's IR that the passes and both backends share: what a right side
//! reads, the blocks inside it, what a statement binds, and the locals a block reads that it does
//! not bind. Each enumerates the variants of `Rhs` here alone.

use super::*;

/// `f` on each atom written in `r`, not in its blocks, in the order it reads them; a closure's
/// copies are not among them (`atoms`).
#[inline]
pub fn operands(r: &Rhs, f: &mut dyn FnMut(&Atom)) {
    match r {
        Rhs::Atom(a) | Rhs::Freeze(a) | Rhs::Convert(_, a) => f(a),
        Rhs::Global(..) | Rhs::Closure(_) | Rhs::Scope(_) | Rhs::Define(..) => {}
        Rhs::Call(c) => {
            c.args.iter().for_each(&mut *f);
            f(&c.input);
        }
        Rhs::Builtin(c) => c.args.iter().chain(&c.last).for_each(f),
        Rhs::Tuple(xs) => xs.iter().for_each(f),
        Rhs::Same(a, b) => {
            f(a);
            f(b);
        }
        Rhs::Method(m) => m.args.iter().chain(&m.last).for_each(f),
        Rhs::Case(c) => f(&c.on),
        Rhs::Tag(t) => t.value.iter().for_each(f),
        Rhs::Field(x) => f(&x.on),
        Rhs::Change(c) => {
            c.with.iter().for_each(|(a, _)| f(a));
            f(&c.on);
        }
        Rhs::Apply(a) => {
            f(&a.f);
            a.args.iter().for_each(f);
        }
    }
}

/// `f` on each atom `r` reads itself, not in its blocks: its operands, and the locals a closure
/// copies.
pub fn atoms(r: &Rhs, f: &mut dyn FnMut(&Atom)) {
    match r {
        Rhs::Closure(c) => c.captures.iter().for_each(|(o, _)| f(&Atom::Local(*o))),
        r => operands(r, f),
    }
}

/// `atoms`, to change.
pub fn atoms_mut(r: &mut Rhs, f: &mut dyn FnMut(&mut Atom)) {
    match r {
        Rhs::Atom(a) | Rhs::Freeze(a) | Rhs::Convert(_, a) => f(a),
        Rhs::Global(..) | Rhs::Scope(_) | Rhs::Define(..) => {}
        Rhs::Closure(c) => c.captures.iter_mut().for_each(|(o, _)| {
            let mut a = Atom::Local(*o);
            f(&mut a);
            if let Atom::Local(l) = a {
                *o = l;
            }
        }),
        Rhs::Call(c) => c.args.iter_mut().chain([&mut c.input]).for_each(f),
        Rhs::Builtin(c) => c.args.iter_mut().chain(&mut c.last).for_each(f),
        Rhs::Tuple(xs) => xs.iter_mut().for_each(f),
        Rhs::Same(a, b) => {
            f(a);
            f(b);
        }
        Rhs::Method(m) => m.args.iter_mut().chain(&mut m.last).for_each(f),
        Rhs::Case(c) => f(&mut c.on),
        Rhs::Tag(t) => t.value.iter_mut().for_each(f),
        Rhs::Field(x) => f(&mut x.on),
        Rhs::Change(c) => {
            c.with.iter_mut().for_each(|(a, _)| f(a));
            f(&mut c.on);
        }
        Rhs::Apply(a) => {
            f(&mut a.f);
            a.args.iter_mut().for_each(f);
        }
    }
}

/// The blocks right inside `r`.
pub fn blocks(r: &Rhs) -> impl Iterator<Item = &Block> {
    let (one, arms): (Option<&Block>, &[Arm]) = match r {
        Rhs::Case(c) => (None, &c.arms),
        Rhs::Closure(c) => (Some(&c.body), &[]),
        Rhs::Scope(b) | Rhs::Define(_, b) => (Some(b), &[]),
        _ => (None, &[]),
    };
    one.into_iter().chain(arms.iter().map(|a| &a.body))
}

/// `blocks`, to change.
pub fn blocks_mut(r: &mut Rhs) -> impl Iterator<Item = &mut Block> {
    let (one, arms): (Option<&mut Block>, &mut [Arm]) = match r {
        Rhs::Case(c) => (None, &mut c.arms),
        Rhs::Closure(c) => (Some(&mut c.body), &mut []),
        Rhs::Scope(b) | Rhs::Define(_, b) => (Some(b), &mut []),
        _ => (None, &mut []),
    };
    one.into_iter().chain(arms.iter_mut().map(|a| &mut a.body))
}

/// `f` on each right side in `b`, then on those in the blocks inside it.
pub fn each_rhs_mut(b: &mut Block, f: &mut dyn FnMut(&mut Rhs)) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| each_rhs_mut(b, f));
    }
    for s in &mut b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
            f(r);
            blocks_mut(r).for_each(|b| each_rhs_mut(b, f));
        }
    }
}

/// The locals the statement `s` binds for the statements after it.
pub fn defines(s: &Stmt) -> impl Iterator<Item = LocalId> + '_ {
    let (one, many): (Option<LocalId>, &[Option<LocalId>]) = match &s.kind {
        StmtKind::Let(l, _) => (Some(*l), &[]),
        StmtKind::Unpack(ls, _) => (None, ls),
        StmtKind::Do(_) | StmtKind::SetGlobal(..) => (None, &[]),
    };
    one.into_iter().chain(many.iter().flatten().copied())
}

/// The locals a closure's body has bound when it starts: its parameters and its copies.
pub fn closure_binds(c: &Closure) -> impl Iterator<Item = LocalId> + '_ {
    c.params.iter().copied().chain(c.captures.iter().map(|(_, i)| *i))
}

/// Whether `f` holds for a local the statement `s` binds, inside its blocks too (a case's arms,
/// not a closure's parameters), asked in the order they are bound.
pub fn any_bound<F: FnMut(LocalId) -> bool>(s: &Stmt, f: &mut F) -> bool {
    match &s.kind {
        StmtKind::Let(x, r) => f(*x) || rhs_any_bound(r, f),
        StmtKind::Do(r) => rhs_any_bound(r, f),
        StmtKind::Unpack(ls, _) => ls.iter().flatten().any(|l| f(*l)),
        StmtKind::SetGlobal(..) => false,
    }
}

fn rhs_any_bound<F: FnMut(LocalId) -> bool>(r: &Rhs, f: &mut F) -> bool {
    let arms = match r {
        Rhs::Case(c) => c.arms.iter().filter_map(|a| a.bind).any(&mut *f),
        _ => false,
    };
    arms || blocks(r).any(|b| block_any_bound(b, f))
}

/// `any_bound` of the statements of `b`.
pub fn block_any_bound<F: FnMut(LocalId) -> bool>(b: &Block, f: &mut F) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| block_any_bound(b, f));
    }
    b.stmts.iter().any(|s| any_bound(s, f))
}

/// A walk that follows the scopes of a block: what each statement reads, then the blocks inside
/// it, then what it binds for the statements after it.
pub trait Scoped {
    fn read(&mut self, a: &Atom);
    fn bind(&mut self, l: LocalId);
    /// The closure `c`, bound to `at` where a `Let` binds it, after its copies are read.
    fn closure(&mut self, at: Option<LocalId>, c: &Closure);
    /// An arm of a case, after the case's value is read.
    fn arm(&mut self, a: &Arm);

    fn block(&mut self, b: &Block) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b));
        }
        for s in &b.stmts {
            self.stmt(s);
        }
        self.read(&b.ret);
    }

    fn stmt(&mut self, s: &Stmt) {
        let at = match &s.kind {
            StmtKind::Let(l, _) => Some(*l),
            _ => None,
        };
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                atoms(r, &mut |a| self.read(a));
                match r {
                    Rhs::Closure(c) => self.closure(at, c),
                    Rhs::Case(c) => c.arms.iter().for_each(|a| self.arm(a)),
                    Rhs::Scope(b) | Rhs::Define(_, b) => self.block(b),
                    _ => {}
                }
                at.into_iter().for_each(|l| self.bind(l));
            }
            StmtKind::SetGlobal(_, a) => self.read(a),
            StmtKind::Unpack(ls, a) => {
                self.read(a);
                ls.iter().flatten().for_each(|l| self.bind(*l));
            }
        }
    }
}

/// What the body of each closure of a function other than a branch reads and binds, and the
/// closures the body of each closure reads, by the closure's place, found in one walk of the
/// function (and one before it numbering the places that bind each local).
pub struct Closures {
    of: crate::hash::FastMap<usize, (Vec<LocalId>, Vec<LocalId>)>,
    closures: crate::hash::FastMap<usize, Vec<LocalId>>,
}

impl Closures {
    pub fn of(f: &FnDef) -> Closures {
        Closures::walk(f, true)
    }

    /// `of` without `binds`, which are left empty: one walk.
    pub fn reads_of(f: &FnDef) -> Closures {
        Closures::walk(f, false)
    }

    fn walk(f: &FnDef, binds: bool) -> Closures {
        let n = f.locals.len();
        let mut w = ClosureWalk {
            at: 0,
            count: binds,
            with_binds: binds,
            first: vec![0; if binds { n } else { 0 }],
            last: vec![0; if binds { n } else { 0 }],
            effect: vec![0; n],
            log: Vec::new(),
            inside: None,
            reads: Vec::new(),
            binds: Vec::new(),
            run: None,
            closure: vec![false; n],
            read_closures: Vec::new(),
            seen: vec![0; n],
            serial: 0,
            of: Default::default(),
            closures: Default::default(),
        };
        if binds {
            w.function(f);
            w.count = false;
        }
        w.function(f);
        Closures { of: w.of, closures: w.closures }
    }

    /// The locals the body of `c`, no branch, reads that it does not bind, its parameters bound,
    /// each once, in the order first read.
    pub fn reads(&self, c: &Closure) -> &[LocalId] {
        &self.of[&(std::ptr::from_ref(c) as usize)].0
    }

    /// The locals the body of `c`, no branch, binds, inside its blocks too, that are also bound
    /// outside it, each once, in the order `block_any_bound` meets them.
    pub fn binds(&self, c: &Closure) -> &[LocalId] {
        &self.of[&(std::ptr::from_ref(c) as usize)].1
    }

    /// Those of `reads` that closures are bound to, of any closure.
    pub fn closures_read(&self, c: &Closure) -> &[LocalId] {
        &self.closures[&(std::ptr::from_ref(c) as usize)]
    }
}

/// `Closures::of`: what a closure's body reads that it does not bind is found with the bindings in
/// effect kept with their places in `log`, so that a binding made in the body is one after the
/// body's start. A read or binding goes to the innermost closure around that is no branch, and each
/// such closure gives those of the run around it on to the one around it; the reads of locals
/// closures are bound to go so through every closure.
struct ClosureWalk {
    /// The places that bind locals, numbered in the order of the walk; `count` notes the first
    /// and last of each local.
    at: u32,
    count: bool,
    with_binds: bool,
    first: Vec<u32>,
    last: Vec<u32>,
    /// The place in `log` of each local's binding in effect, 0 for none.
    effect: Vec<u32>,
    log: Vec<(LocalId, u32)>,
    /// The length of `log` where the body of the innermost closure walked that is no branch starts.
    inside: Option<u32>,
    reads: Vec<LocalId>,
    binds: Vec<LocalId>,
    /// The same for the innermost closure walked, and the locals closures are bound to.
    run: Option<u32>,
    closure: Vec<bool>,
    read_closures: Vec<LocalId>,
    seen: Vec<u32>,
    serial: u32,
    of: crate::hash::FastMap<usize, (Vec<LocalId>, Vec<LocalId>)>,
    closures: crate::hash::FastMap<usize, Vec<LocalId>>,
}

impl ClosureWalk {
    fn function(&mut self, f: &FnDef) {
        self.at = 0;
        self.log.clear();
        self.effect.fill(0);
        for l in f.params.iter().map(|q| q.local).chain(f.input) {
            self.place(l);
            self.bind(l);
        }
        self.block(&f.body);
    }

    fn place(&mut self, l: LocalId) {
        self.at += 1;
        if self.count {
            let k = l as usize;
            if self.first[k] == 0 {
                self.first[k] = self.at;
            }
            self.last[k] = self.at;
        }
    }

    fn bind(&mut self, l: LocalId) {
        self.log.push((l, self.effect[l as usize]));
        self.effect[l as usize] = self.log.len() as u32;
    }

    fn back(&mut self, mark: usize) {
        while self.log.len() > mark {
            let (l, e) = self.log.pop().expect("a bound local");
            self.effect[l as usize] = e;
        }
    }

    fn read(&mut self, a: &Atom) {
        let Atom::Local(l) = a else { return };
        if let Some(m) = self.inside
            && self.effect[*l as usize] <= m
        {
            self.reads.push(*l);
        }
        if let Some(m) = self.run
            && self.closure[*l as usize]
            && self.effect[*l as usize] <= m
        {
            self.read_closures.push(*l);
        }
    }

    /// A binding `block_any_bound` meets.
    fn bound(&mut self, l: LocalId) {
        self.place(l);
        if self.with_binds && self.inside.is_some() {
            self.binds.push(l);
        }
    }

    fn block(&mut self, b: &Block) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b));
        }
        for s in &b.stmts {
            self.stmt(s);
        }
        self.read(&b.ret);
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                let at = match &s.kind {
                    StmtKind::Let(l, _) => Some(*l),
                    _ => None,
                };
                at.into_iter().for_each(|l| self.bound(l));
                atoms(r, &mut |a| self.read(a));
                match r {
                    Rhs::Closure(c) => {
                        at.into_iter().for_each(|l| self.closure[l as usize] = true);
                        self.closure(c);
                    }
                    Rhs::Case(c) => {
                        c.arms.iter().filter_map(|a| a.bind).for_each(|l| self.bound(l));
                        for a in &c.arms {
                            let mark = self.log.len();
                            a.bind.into_iter().for_each(|l| self.bind(l));
                            self.block(&a.body);
                            self.back(mark);
                        }
                    }
                    Rhs::Scope(b) | Rhs::Define(_, b) => self.block(b),
                    _ => {}
                }
                at.into_iter().for_each(|l| self.bind(l));
            }
            StmtKind::SetGlobal(_, a) => self.read(a),
            StmtKind::Unpack(ls, a) => {
                self.read(a);
                for l in ls.iter().flatten() {
                    self.bound(*l);
                    self.bind(*l);
                }
            }
        }
    }

    fn closure(&mut self, c: &Closure) {
        let before = self.log.len();
        for (_, i) in &c.captures {
            self.place(*i);
            self.bind(*i);
        }
        let mark = self.log.len() as u32;
        for p in &c.params {
            self.place(*p);
            self.bind(*p);
        }
        let start = self.at;
        let outer = match c.branch {
            true => self.inside,
            false => self.inside.replace(mark),
        };
        let outer_run = self.run.replace(mark);
        let (r, b, k) = (self.reads.len(), self.binds.len(), self.read_closures.len());
        self.block(&c.body);
        self.inside = outer;
        self.run = outer_run;
        self.back(before);
        let read_closures = self.read_closures.split_off(k);
        if self.count {
            self.reads.truncate(r);
            self.binds.truncate(b);
            return;
        }
        let read_closures = self.once(read_closures);
        if let Some(m) = outer_run {
            self.serial += 1;
            c.captures.iter().for_each(|(_, i)| self.seen[*i as usize] = self.serial);
            self.read_closures.extend(read_closures.iter().filter(|l| self.seen[**l as usize] != self.serial && self.effect[**l as usize] <= m));
        }
        self.closures.insert(std::ptr::from_ref(c) as usize, read_closures);
        if c.branch {
            return;
        }
        let reads = self.reads.split_off(r);
        let binds = self.binds.split_off(b);
        let end = self.at;
        let reads = self.once(reads);
        let binds = self.once(binds.into_iter().filter(|l| self.first[*l as usize] <= start || self.last[*l as usize] > end).collect());
        if let Some(m) = outer {
            self.serial += 1;
            c.captures.iter().for_each(|(_, i)| self.seen[*i as usize] = self.serial);
            self.reads.extend(reads.iter().filter(|l| self.seen[**l as usize] != self.serial && self.effect[**l as usize] <= m));
            self.binds.extend_from_slice(&binds);
        }
        self.of.insert(std::ptr::from_ref(c) as usize, (reads, binds));
    }

    /// `ls` with each local only where first met.
    fn once(&mut self, mut ls: Vec<LocalId>) -> Vec<LocalId> {
        self.serial += 1;
        ls.retain(|l| std::mem::replace(&mut self.seen[*l as usize], self.serial) != self.serial);
        ls
    }
}
