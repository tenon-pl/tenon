//! The check of what `ownership` marks as borrowed, from the marks alone: where a local refers
//! into another local or a global variable (a copy read `in_place`, the positions an unpack or a
//! read of a field `lends`, what an arm of a case or a by-reference closure reads without taking),
//! that one is not assigned, moved or left by a self tail call while the local may still be read;
//! what belongs to a caller is never moved or assigned; and a place a field is taken out of is not
//! read before a change fills it.

use super::*;

type R = Result<(), String>;

/// Which code of a program may bind a global variable.
pub(super) struct Binding {
    /// Some function or closure of the program binds one.
    any: bool,
    /// For each function, whether a call of it may.
    fns: Vec<bool>,
    /// By implementation and method, whether a host function implements it.
    externs: Vec<Vec<bool>>,
}

impl Binding {
    pub(super) fn of(p: &Program) -> Binding {
        let externs = p.impls.iter().map(|i| i.methods.iter().map(|m| matches!(m, MethodImpl::Extern(_))).collect()).collect();
        let mut b = Binding { any: p.all().any(|f| sets(&f.body)), fns: vec![false; p.fns.len()], externs };
        if b.any {
            let callers = super::own::callers(&p.fns);
            let mut left: Vec<usize> = (0..p.fns.len()).rev().collect();
            while let Some(i) = left.pop() {
                if !b.fns[i] && Run::new(&b, &p.fns[i]).block(&p.fns[i].body) {
                    b.fns[i] = true;
                    left.extend(callers[i].iter().map(|c| *c as usize).filter(|c| !b.fns[*c]));
                }
            }
        }
        b
    }
}

/// Whether `b` binds a global variable, inside its blocks and closures too.
fn sets(b: &Block) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| sets(b));
    }
    b.stmts.iter().any(|s| match &s.kind {
        StmtKind::SetGlobal(..) => true,
        StmtKind::Unpack(..) => false,
        StmtKind::Let(_, r) | StmtKind::Do(r) => walk::blocks(r).any(sets),
    })
}

/// Whether code of a function may bind a global variable when it runs; a closure binds nothing
/// where it is made, but where it is read.
struct Run<'a> {
    binding: &'a Binding,
    f: &'a FnDef,
    closures: crate::hash::FastMap<LocalId, &'a Closure>,
    /// By closure, `None` for one being found.
    known: std::cell::RefCell<crate::hash::FastMap<LocalId, Option<bool>>>,
    /// How many closures are being found.
    open: std::cell::Cell<u32>,
    blocks: Answers,
}

/// What was found of blocks, by the place of each.
#[derive(Default)]
struct Answers(std::cell::RefCell<crate::hash::FastMap<usize, bool>>);

impl Answers {
    fn get(&self, b: &Block) -> Option<bool> {
        self.0.borrow().get(&(std::ptr::from_ref(b) as usize)).copied()
    }

    fn put(&self, b: &Block, is: bool) {
        self.0.borrow_mut().insert(std::ptr::from_ref(b) as usize, is);
    }
}

impl<'a> Run<'a> {
    fn new(binding: &'a Binding, f: &'a FnDef) -> Run<'a> {
        let mut closures = Default::default();
        closures_of(&f.body, &mut closures);
        Run { binding, f, closures, known: Default::default(), open: Default::default(), blocks: Default::default() }
    }

    fn block(&self, b: &Block) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b));
        }
        if let Some(is) = self.blocks.get(b) {
            return is;
        }
        let is = b.stmts.iter().any(|s| self.stmt(s));
        // `function` gives false for a closure being found, whatever it will be.
        if is || self.open.get() == 0 {
            self.blocks.put(b, is);
        }
        is
    }

    fn stmt(&self, s: &Stmt) -> bool {
        match &s.kind {
            StmtKind::SetGlobal(..) => true,
            StmtKind::Unpack(..) => false,
            StmtKind::Let(_, r) | StmtKind::Do(r) => self.rhs(r),
        }
    }

    fn rhs(&self, r: &Rhs) -> bool {
        let b = self.binding;
        // A function given to a host function; one given to a function of the program is run there by an `Apply`.
        let given = || {
            let mut runs = false;
            walk::operands(r, &mut |a| runs |= matches!(a, Atom::Local(l) if self.function(*l)));
            runs
        };
        let method = |d: &DictExpr| !d.tr().is_some_and(lower::pure_trait);
        match r {
            Rhs::Define(..) => true,
            Rhs::Call(Call { f, .. }) | Rhs::Convert(Conv::Fn { f, .. }, _) => b.fns[*f as usize],
            Rhs::Apply(_) => b.any,
            Rhs::Builtin(c) => b.any && (c.dicts.iter().any(method) || given()),
            // What it converts is the last parameter, which no host function runs.
            Rhs::Convert(Conv::Builtin { dicts, .. }, _) => b.any && dicts.iter().any(method),
            Rhs::Method(m) => {
                let host = matches!(&m.dict, DictExpr::Impl { imp, subs, .. } if subs.is_empty() && b.externs[*imp as usize][m.index]);
                b.any && (!host && method(&m.dict) || given())
            }
            Rhs::Case(_) | Rhs::Scope(_) => walk::blocks(r).any(|b| self.block(b)),
            Rhs::Atom(_) | Rhs::Global(..) | Rhs::Closure(_) | Rhs::Freeze(_) | Rhs::Same(..) | Rhs::Tuple(_) | Rhs::Tag(_) | Rhs::Field(_) | Rhs::Change(_) => false,
        }
    }

    /// Whether the local `l` holds a function that may bind a global variable.
    fn function(&self, l: LocalId) -> bool {
        if !matches!(self.f.local(l).ty, Ty::Fn(..)) {
            return false;
        }
        let Some(c) = self.closures.get(&l) else { return true };
        if let Some(k) = self.known.borrow().get(&l) {
            return k.unwrap_or(false);
        }
        self.known.borrow_mut().insert(l, None);
        self.open.set(self.open.get() + 1);
        let k = self.block(&c.body);
        self.open.set(self.open.get() - 1);
        self.known.borrow_mut().insert(l, Some(k));
        k
    }
}

/// The closures bound in `b`, inside its blocks too, by the local each is bound to.
fn closures_of<'a>(b: &'a Block, out: &mut crate::hash::FastMap<LocalId, &'a Closure>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| closures_of(b, out));
    }
    for s in &b.stmts {
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
        if let (StmtKind::Let(l, _), Rhs::Closure(c)) = (&s.kind, r) {
            out.insert(*l, c);
        }
        walk::blocks(r).for_each(|b| closures_of(b, out));
    }
}

/// For each closure of a function, by its place, the shared locals that running it binds, also by the
/// closures it reads, each once.
#[derive(Default)]
struct SharedBinds {
    of: crate::hash::FastMap<usize, Vec<LocalId>>,
    /// Those bound by what the walk is in.
    now: Vec<LocalId>,
    seen: Vec<u32>,
    serial: u32,
}

impl SharedBinds {
    fn of(f: &FnDef, run: &Run, reads: &walk::Closures) -> SharedBinds {
        let mut s = SharedBinds { seen: vec![0; f.locals.len()], ..Default::default() };
        if f.locals.iter().any(|l| l.shared) {
            s.block(f, &f.body, run, reads);
        }
        s
    }

    fn block(&mut self, f: &FnDef, b: &Block, run: &Run, reads: &walk::Closures) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(f, b, run, reads));
        }
        for s in &b.stmts {
            self.now.extend(walk::defines(s).filter(|l| f.local(*l).shared));
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            if let Rhs::Case(c) = r {
                self.now.extend(c.arms.iter().filter_map(|a| a.bind).filter(|l| f.local(*l).shared));
            }
            let from = self.now.len();
            walk::blocks(r).for_each(|b| self.block(f, b, run, reads));
            if let Rhs::Closure(c) = r {
                for k in reads.closures_read(c).iter().filter_map(|l| run.closures.get(l)) {
                    self.now.extend(self.of.get(&(std::ptr::from_ref::<Closure>(k) as usize)).into_iter().flatten());
                }
                self.serial += 1;
                let all = self.now.split_off(from);
                self.now.extend(all.into_iter().filter(|l| std::mem::replace(&mut self.seen[*l as usize], self.serial) != self.serial));
                self.of.insert(std::ptr::from_ref::<Closure>(c) as usize, self.now[from..].to_vec());
            }
        }
    }

    fn get(&self, c: &Closure) -> &[LocalId] {
        self.of.get(&(std::ptr::from_ref(c) as usize)).map_or(&[], |ls| ls)
    }
}

/// What a local refers into.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Local(LocalId),
    Global,
}

struct Check<'a> {
    run: Run<'a>,
    f: &'a FnDef,
    params: Vec<LocalId>,
    reads: walk::Closures,
    /// What each local refers into, `global` for a global variable.
    into: Vec<Vec<LocalId>>,
    global: LocalId,
    globals: bool,
    /// The global reads and copies in place, and what the copies copy.
    in_place: crate::hash::FastMap<LocalId, Place>,
    /// The references given by what is outside the body, or into a value of the body.
    lent: Vec<bool>,
    binds: SharedBinds,
    looping: Answers,
}

/// The locals read after a place, in a set whose changes can be undone, and those that refer into each.
struct Live {
    /// `now` for those in it.
    at: Vec<u32>,
    now: u32,
    /// The last `now` so far, as each of them stands for one clear set.
    made: u32,
    /// What `at` was at each change.
    log: Vec<(LocalId, u32)>,
    /// For each place, the locals that refer into it and may be in the set or referred into by one in it:
    /// all that are, and others until `Check::reader` meets them.
    by: Vec<Vec<LocalId>>,
    /// Whether each local is in `by` of all it refers into.
    noted: Vec<bool>,
    /// Those taken out of a `by` that are in the set of that `now`, which is not the one of the search.
    dropped: crate::hash::FastMap<u32, Vec<LocalId>>,
    /// The last search of `Check::reader` that met each place, `OPEN` while it is at what refers into that.
    met: Vec<u64>,
    search: u64,
}

impl Live {
    const OPEN: u64 = u64::MAX;

    fn new(n: usize) -> Live {
        Live { at: vec![0; n], now: 1, made: 1, log: Vec::new(), by: vec![Vec::new(); n + 1], noted: vec![false; n], dropped: Default::default(), met: vec![0; n + 1], search: 0 }
    }

    fn contains(&self, l: &LocalId) -> bool {
        self.at[*l as usize] == self.now
    }

    fn set(&mut self, l: LocalId, to: u32) {
        let was = std::mem::replace(&mut self.at[l as usize], to);
        if was != to {
            self.log.push((l, was));
        }
    }

    fn insert(&mut self, l: LocalId, into: &[Vec<LocalId>]) {
        self.set(l, self.now);
        self.note(l, into);
    }

    fn note(&mut self, l: LocalId, into: &[Vec<LocalId>]) {
        if self.noted.get(l as usize).is_none_or(|n| *n) {
            return;
        }
        if into[l as usize].is_empty() {
            self.noted[l as usize] = true;
            return;
        }
        let mut todo = vec![l];
        while let Some(x) = todo.pop() {
            if self.noted.get(x as usize).is_some_and(|n| !n) {
                self.noted[x as usize] = true;
                into[x as usize].iter().for_each(|y| self.by[*y as usize].push(x));
                todo.extend(&into[x as usize]);
            }
        }
    }

    fn remove(&mut self, l: &LocalId) {
        if self.contains(l) {
            self.set(*l, 0);
        }
    }

    /// Notes that `l`, taken out of a `by`, is to be put back where the set it is in is the one again.
    fn keep(&mut self, l: LocalId) {
        let at = self.at[l as usize];
        if at != 0 && !self.noted[l as usize] {
            self.dropped.entry(at).or_default().push(l);
        }
    }

    fn clear(&mut self) {
        self.made += 1;
        self.now = self.made;
    }

    /// What `f` does to the set, undone after it; gives the locals it put in that are still there.
    fn trial(&mut self, into: &[Vec<LocalId>], f: impl FnOnce(&mut Live) -> R) -> Result<Vec<LocalId>, String> {
        let (now, mark) = (self.now, self.log.len());
        f(self)?;
        let added = self.log[mark..].iter().map(|(l, _)| *l).filter(|l| self.contains(l)).collect();
        self.now = now;
        let undone = self.log.split_off(mark);
        undone.iter().rev().for_each(|(l, was)| self.at[*l as usize] = *was);
        let dropped = self.dropped.remove(&now).into_iter().flatten();
        for l in undone.into_iter().map(|(l, _)| l).chain(dropped) {
            match self.contains(&l) {
                true => self.note(l, into),
                false => self.keep(l),
            }
        }
        Ok(added)
    }
}

/// Checks the function `f`, which `binding` covers.
pub(super) fn check(f: &FnDef, binding: &Binding) -> R {
    let n = f.locals.len();
    let params = f.params.iter().map(|q| q.local).chain(f.input).collect();
    let (run, reads) = (Run::new(binding, f), walk::Closures::reads_of(f));
    let binds = SharedBinds::of(f, &run, &reads);
    let mut c = Check { run, f, params, reads, into: vec![Vec::new(); n], global: n as LocalId, globals: false, in_place: Default::default(), lent: vec![false; n], binds, looping: Default::default() };
    let borrowed = f.params.iter().filter(|q| q.kind == ParamKind::Value && q.own == Own::Borrow).map(|q| q.local);
    borrowed.chain(f.input.filter(|_| f.input_own == Own::Borrow)).for_each(|l| c.lent[l as usize] = true);
    c.places(&f.body)?;
    c.block(&f.body, &mut Live::new(n))
}

impl<'a> Check<'a> {
    fn name(&self, l: LocalId) -> String {
        format!("{}%{l}", self.f.local(l).name)
    }

    /// Notes what each local of `b` refers into.
    fn places(&mut self, b: &Block) -> R {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.places(b));
        }
        for (i, s) in b.stmts.iter().enumerate() {
            let owned = |c: &Check, a: &Atom| matches!(a, Atom::Local(l) if s.moves.contains(l) && !c.in_place.contains_key(l));
            match &s.kind {
                StmtKind::Let(x, Rhs::Atom(Atom::Local(y))) if s.in_place => {
                    self.in_place.insert(*x, Place::Local(*y));
                    self.refer(*x, &Atom::Local(*y));
                }
                StmtKind::Let(x, Rhs::Global(..)) if s.in_place => {
                    self.in_place.insert(*x, Place::Global);
                    self.into[*x as usize].push(self.global);
                    self.globals = true;
                }
                StmtKind::Let(x, Rhs::Closure(c)) if c.kind == ClosureKind::ByRef && !c.branch => {
                    for l in self.reads.reads(c).to_vec() {
                        self.refer(*x, &Atom::Local(l));
                    }
                    c.params.iter().filter(|_| c.own == Own::Borrow).for_each(|p| self.lent[*p as usize] = true);
                }
                StmtKind::Let(_, Rhs::Case(c)) | StmtKind::Do(Rhs::Case(c)) => {
                    for a in c.arms.iter().filter(|a| a.own == Own::Borrow) {
                        let Some(l) = a.bind else { continue };
                        self.lend(l, &c.on, owned(self, &c.on))?;
                    }
                }
                StmtKind::Unpack(_, a) => {
                    for l in &s.lends {
                        self.lend(*l, a, owned(self, a))?;
                    }
                }
                StmtKind::Let(_, Rhs::Field(x)) => {
                    for l in &s.lends {
                        self.lend(*l, &x.on, false)?;
                    }
                    if x.takes {
                        self.filled(x, &b.stmts[i + 1..])?;
                    }
                }
                _ if s.in_place => return Err("a statement in place that is no copy of a local or a global variable".into()),
                _ => {}
            }
            if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
                walk::blocks(r).try_for_each(|b| self.places(b))?;
            }
        }
        Ok(())
    }

    /// Checks that of the statements `after` the one that takes the field `x` out, the first to touch its
    /// value but to read other fields changes that one and moves the value.
    fn filled(&self, x: &Field, after: &[Stmt]) -> R {
        let Atom::Local(y) = x.on else { return Err("a field taken out of no local".into()) };
        let other = |s: &Stmt| matches!(&s.kind, StmtKind::Let(_, Rhs::Field(z)) if z.on == x.on && z.at != x.at);
        let next = after.iter().find(|s| !other(s) && super::own::touches(s, y, &self.run.closures, &mut Vec::new()));
        match next.map(|s| (&s.kind, s)) {
            Some((StmtKind::Let(_, Rhs::Change(c)), s)) if c.on == x.on && s.moves.contains(&y) && c.with.iter().any(|(_, at)| *at == x.at) => Ok(()),
            _ => Err(format!("a field taken out of {}, which is read before a change fills it", self.name(y))),
        }
    }

    fn refer(&mut self, x: LocalId, to: &Atom) {
        if let Atom::Local(y) = to {
            self.into[x as usize].push(*y);
        }
    }

    /// Notes that `l` is a part of `of`, or where `owned` of the value moved out of it.
    fn lend(&mut self, l: LocalId, of: &Atom, owned: bool) -> R {
        self.lent[l as usize] = true;
        if owned {
            return Ok(());
        }
        let mut at = of.clone();
        while let Atom::Local(x) = at {
            if self.f.local(x).shared {
                return Err(format!("{} refers into {}, a local held in a cell", self.name(l), self.name(x)));
            }
            at = match self.in_place.get(&x) {
                Some(Place::Local(y)) => Atom::Local(*y),
                _ => break,
            };
        }
        self.refer(l, of);
        Ok(())
    }

    /// A local of `live` that refers into `y`, through others too; where `!closures`, a closure only where
    /// it does so through a copy in place.
    fn reader(&self, y: LocalId, live: &mut Live, closures: bool) -> Option<LocalId> {
        live.search += 1;
        self.search(y, live, closures)
    }

    fn search(&self, y: LocalId, live: &mut Live, closures: bool) -> Option<LocalId> {
        if live.by[y as usize].is_empty() {
            return None;
        }
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.search(y, live, closures));
        }
        let met = live.search * 2 + u64::from(closures);
        match live.met[y as usize] {
            // It refers into itself.
            Live::OPEN => return Some(y),
            before if before >= met => return None,
            _ => {}
        }
        live.met[y as usize] = Live::OPEN;
        let (mut by, mut found) = (std::mem::take(&mut live.by[y as usize]), None);
        by.retain(|x| {
            if found.is_some() {
                return true;
            }
            let is = live.contains(x);
            let closures = closures || self.in_place.contains_key(x);
            found = if is && (closures || !self.run.closures.contains_key(x)) { Some(*x) } else { self.search(*x, live, closures) };
            let stays = is || !live.by[*x as usize].is_empty();
            if !stays {
                live.noted[*x as usize] = false;
                live.keep(*x);
            }
            stays
        });
        live.by[y as usize] = by;
        live.met[y as usize] = met;
        found
    }

    /// Checks that `y` may be assigned where `live` is read after.
    fn assign(&self, y: LocalId, live: &mut Live) -> R {
        if self.lent[y as usize] {
            return Err(format!("{}, a reference, assigned", self.name(y)));
        }
        // A closure reads a shared local in its cell as it is when it runs.
        match self.reader(y, live, !self.f.local(y).shared) {
            Some(x) => Err(format!("{} assigned while {}, which refers into it, may be read", self.name(y), self.name(x))),
            None => Ok(()),
        }
    }

    /// Checks that nothing of `live` refers into `y`, which is moved.
    fn moved(&self, y: LocalId, live: &mut Live) -> R {
        match self.reader(y, live, true) {
            Some(x) => Err(format!("{} moved while {}, which refers into it, may be read", self.name(y), self.name(x))),
            None => Ok(()),
        }
    }

    /// Checks that `y` may be moved where `live` is read after.
    fn movable(&self, y: LocalId, live: &Live) -> R {
        if self.lent[y as usize] {
            return Err(format!("{}, a reference, moved", self.name(y)));
        }
        if live.contains(&y) {
            return Err(format!("{} moved and read after", self.name(y)));
        }
        Ok(())
    }

    /// Checks `b`, `live` the locals read after it, which it makes those read from its start on.
    fn block(&self, b: &Block, live: &mut Live) -> R {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b, live));
        }
        if let Atom::Local(l) = b.ret {
            self.not_global(l)?;
            if b.moves_ret && !self.in_place.contains_key(&l) {
                self.movable(l, live)?;
                self.moved(l, live)?;
            }
            live.insert(l, &self.into);
        }
        for s in b.stmts.iter().rev() {
            self.stmt(s, live).map_err(|e| match &s.span {
                Some(sp) => format!("{e} (at {})", sp.text),
                None => e,
            })?;
        }
        Ok(())
    }

    /// Checks that `l`, read where a global variable is not borrowed, is no read of one in place.
    fn not_global(&self, l: LocalId) -> R {
        match self.in_place.get(&l) {
            Some(Place::Global) => Err(format!("{}, a global variable in place, read where nothing borrows it", self.name(l))),
            _ => Ok(()),
        }
    }

    fn stmt(&self, s: &Stmt, live: &mut Live) -> R {
        let mut here: Vec<LocalId> = Vec::new();
        let mut read = |a: &Atom| here.extend(match a {
            Atom::Local(l) => Some(*l),
            _ => None,
        });
        let r = match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut read);
                Some(r)
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => {
                read(a);
                here.iter().try_for_each(|l| self.not_global(*l))?;
                None
            }
        };
        if matches!(r, Some(Rhs::Call(Call { tail: Tail::Loop { .. }, .. }))) {
            live.clear();
        }
        let mut lends = s.lends.clone();
        lends.sort_unstable();
        for l in walk::defines(s) {
            live.remove(&l);
            if self.in_place.contains_key(&l) || self.run.closures.contains_key(&l) {
                continue;
            }
            match lends.binary_search(&l).is_ok() {
                true if live.contains(&l) && self.params.contains(&l) => return Err(format!("{}, a parameter, bound to a reference", self.name(l))),
                true => {}
                false => self.assign(l, live)?,
            }
        }
        let given: Vec<&Closure> = match r {
            Some(Rhs::Closure(_)) | None => Vec::new(),
            Some(_) => here.iter().filter_map(|l| self.run.closures.get(l).copied()).collect(),
        };
        let bound = || given.iter().filter(|c| !c.branch).flat_map(|c| self.binds.get(c));
        let global = self.globals && (self.run.stmt(s) || r.is_some_and(|r| self.loops(r)));
        if global || bound().next().is_some() {
            // What runs in this statement binds while what it reads and what is read after it are in use.
            live.trial(&self.into, |held| {
                here.iter().for_each(|l| held.insert(*l, &self.into));
                bound().try_for_each(|y| self.assign(*y, held))?;
                match global.then(|| self.reader(self.global, held, true)).flatten() {
                    Some(x) => Err(format!("a global variable may be bound, or its borrow left, while {}, which refers into it, may be read", self.name(x))),
                    None => Ok(()),
                }
            })?;
        }
        match r {
            Some(Rhs::Case(c)) => {
                let arms: Vec<_> = c.arms.iter().map(|a| self.arm(&a.body, a.bind.as_slice(), live)).collect::<Result<_, _>>()?;
                arms.into_iter().flatten().for_each(|l| live.insert(l, &self.into));
            }
            Some(Rhs::Scope(b) | Rhs::Define(_, b)) => self.block(b, live)?,
            Some(Rhs::Closure(c)) if !c.branch => {
                let free = self.reads.reads(c);
                live.trial(&self.into, |end| {
                    end.clear();
                    free.iter().for_each(|l| end.insert(*l, &self.into));
                    self.block(&c.body, end)
                })?;
                free.iter().for_each(|l| live.insert(*l, &self.into));
            }
            _ => {}
        }
        let arms: Vec<_> = given.iter().filter(|c| c.branch).map(|c| self.arm(&c.body, &c.params, live)).collect::<Result<_, _>>()?;
        arms.into_iter().flatten().for_each(|l| live.insert(l, &self.into));
        if let Some(Rhs::Field(Field { on: Atom::Local(y), takes: true, .. })) = r
            && let Some(x) = self.reader(*y, live, true)
        {
            return Err(format!("a field taken out of {} while {}, which refers into it, may be read", self.name(*y), self.name(x)));
        }
        if let Some(Rhs::Call(c @ Call { tail: Tail::Loop { .. }, .. })) = r {
            for (q, a) in self.params.iter().zip(c.args.iter().chain([&c.input])) {
                let same = match a {
                    Atom::Local(x) if x == q => true,
                    Atom::Local(x) => self.in_place.get(x) == Some(&Place::Local(*q)),
                    _ => false,
                };
                if !same && self.lent[*q as usize] {
                    return Err(format!("{}, a borrowed parameter, given another value by a self tail call", self.name(*q)));
                }
            }
        }
        here.sort_unstable();
        let moves: Vec<LocalId> = s.moves.iter().copied().filter(|m| !s.in_place && !self.in_place.contains_key(m)).collect();
        for m in &moves {
            match here.partition_point(|l| l <= m) - here.partition_point(|l| l < m) {
                0 => return Err(format!("{} moved where it is not read", self.name(*m))),
                1 => {}
                _ => return Err(format!("{} moved by a statement that reads it twice", self.name(*m))),
            }
            self.movable(*m, live)?;
        }
        here.into_iter().for_each(|l| live.insert(l, &self.into));
        moves.into_iter().try_for_each(|m| self.moved(m, live))
    }

    /// Checks `b`, an arm that binds `bind`: the locals read in it that are not in `live`.
    fn arm(&self, b: &Block, bind: &[LocalId], live: &mut Live) -> Result<Vec<LocalId>, String> {
        live.trial(&self.into, |live| {
            self.block(b, live)?;
            bind.iter().for_each(|l| live.remove(l));
            Ok(())
        })
    }

    /// Whether `r` makes a self tail call, in its arms or the branches given to it too.
    fn loops(&self, r: &Rhs) -> bool {
        fn block(c: &Check, b: &Block) -> bool {
            if crate::interp::eval::stack_low() {
                return crate::interp::eval::on_new_stack(|| block(c, b));
            }
            if let Some(is) = c.looping.get(b) {
                return is;
            }
            let is = b.stmts.iter().any(|s| match &s.kind {
                StmtKind::Let(_, r) | StmtKind::Do(r) => c.loops(r),
                _ => false,
            });
            c.looping.put(b, is);
            is
        }
        match r {
            Rhs::Call(c) => c.tail != Tail::No,
            Rhs::Closure(_) => false,
            Rhs::Builtin(b) => b.args.iter().any(|a| matches!(a, Atom::Local(l) if self.run.closures.get(l).is_some_and(|c| c.branch && block(self, &c.body)))),
            r => walk::blocks(r).any(|b| block(self, b)),
        }
    }
}
