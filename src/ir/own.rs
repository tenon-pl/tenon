//! Ownership: which value parameters a function only reads (borrowed: the caller keeps them)
//! and which it keeps or passes on (taken), found together for all functions as Lean's borrow
//! inference does; in each statement the locals read there for the last time, which it may
//! move instead of copying, the fields taken out of a value that a later statement changes, and in
//! each block whether it moves its result out; the copies and global reads that the one statement
//! reading them may borrow in place; and the scopes of global variables nothing inside can bind
//! in, which it drops.

use super::walk::{Scoped, closure_binds};
use super::*;
use crate::host::rep::Carrier;
use rustc_hash::FxHashSet;
use std::collections::{BTreeMap, BTreeSet};

/// `p`, monomorphic, with the ownership of each parameter and the last use of each local marked.
pub fn ownership(p: &Program) -> Program {
    let mut p = p.clone();
    let binds = binds(&p);
    for f in p.fns.iter_mut().chain([&mut p.main]) {
        unscope(f, &binds);
        share_lent(f);
    }
    for f in &mut p.fns {
        for q in &mut f.params {
            q.own = match q.kind {
                ParamKind::Value if is_word(&f.locals[q.local as usize].ty) => Own::Take,
                _ => Own::Borrow,
            };
        }
        if let Some(l) = f.input {
            f.input_own = if is_word(&f.locals[l as usize].ty) { Own::Take } else { Own::Borrow };
        }
    }
    let callers_of = std::cell::OnceCell::new();
    let mut takes: Vec<Vec<bool>> = p.fns.iter().map(takes_of).collect();
    let (mut left, mut waits): (Vec<usize>, _) = ((0..p.fns.len()).rev().collect(), vec![true; p.fns.len()]);
    while let Some(i) = left.pop() {
        waits[i] = false;
        let taken = taken(&p.fns[i], &takes);
        let f = &mut p.fns[i];
        let mut changed = false;
        for q in &mut f.params {
            if q.kind == ParamKind::Value && q.own == Own::Borrow && taken.contains(&q.local) && !is_word(&f.locals[q.local as usize].ty) {
                q.own = Own::Take;
                changed = true;
            }
        }
        if let Some(l) = f.input
            && f.input_own == Own::Borrow
            && taken.contains(&l)
        {
            f.input_own = Own::Take;
            changed = true;
        }
        if changed {
            takes[i] = takes_of(f);
            let callers = &callers_of.get_or_init(|| callers(&p.fns))[i];
            left.extend(callers.iter().map(|c| *c as usize).filter(|c| !std::mem::replace(&mut waits[*c], true)));
        }
    }
    for f in p.fns.iter_mut().chain([&mut p.main]) {
        closure_params(f, &takes);
        arm_binds(f, &takes);
        lends(f, &takes);
    }
    for f in p.fns.iter_mut().chain([&mut p.main]) {
        let mut borrowed: BTreeSet<LocalId> = lent(f).collect();
        let (mut reads, mut captured) = (vec![0u32; f.locals.len()], vec![false; f.locals.len()]);
        count_reads(&f.body, &mut reads, &mut captured);
        let mut closures = Default::default();
        collect_closures(&f.body, &mut closures);
        borrowed.extend(closures.values().filter(|c| c.own == Own::Borrow).flat_map(|c| c.params.iter().copied()));
        walk_stmts(&f.body, &mut |s| {
            if let StmtKind::Let(_, Rhs::Case(c)) | StmtKind::Do(Rhs::Case(c)) = &s.kind {
                borrowed.extend(c.arms.iter().filter(|a| a.own == Own::Borrow).filter_map(|a| a.bind));
            }
            borrowed.extend(s.lends.iter().copied());
            // What is lent is a part of the tuple, which another read may then not move.
            if let StmtKind::Unpack(_, Atom::Local(t)) = &s.kind
                && !s.lends.is_empty()
                && reads[*t as usize] > 1
            {
                borrowed.insert(*t);
            }
        });
        read_in_arms(&f.body, &mut vec![0; f.locals.len()], &mut borrowed);
        let handed = handed_on(f, &reads, &captured);
        moves(f, &borrowed, &takes, &handed);
        shared_moves(f);
        take_fields(f);
    }
    let lends: Vec<Vec<bool>> = p.fns.iter().map(|f| f.params.iter().map(|q| q.kind == ParamKind::Value && q.own == Own::Borrow).chain(f.input.map(|_| f.input_own == Own::Borrow)).collect()).collect();
    let mut fns = std::mem::take(&mut p.fns);
    for f in fns.iter_mut().chain([&mut p.main]) {
        in_place(f, &takes, &lends, &binds);
    }
    p.fns = fns;
    p.stage = Stage::Owned;
    p
}

/// For each of `fns`, those that call it, each once.
pub(super) fn callers(fns: &[FnDef]) -> Vec<Vec<FnId>> {
    let mut out: Vec<Vec<FnId>> = vec![Vec::new(); fns.len()];
    for (i, f) in (0..).zip(fns) {
        walk_stmts(&f.body, &mut |s| {
            if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind
                && let Rhs::Call(Call { f: g, .. }) | Rhs::Convert(Conv::Fn { f: g, .. }, _) = r
                && out[*g as usize].last() != Some(&i)
            {
                out[*g as usize].push(i);
            }
        });
    }
    out
}

/// Marks shared each local of `f` bound again while a by-reference closure that reads it is still
/// to be read (`Local::shared`): the closure holds a reference to it.
fn share_lent(f: &mut FnDef) {
    let n = f.locals.len();
    let mut bound = vec![0u32; n];
    count_binds(&f.body, &mut bound);
    let again: Vec<bool> = f.locals.iter().zip(&bound).map(|(l, b)| *b > 1 && !l.shared).collect();
    if !again.contains(&true) {
        return;
    }
    let free = Free::of(&f.body, n, Some(&again));
    let refs = Refs::of(&free, &again);
    if refs.sets.iter().all(|s| s.is_empty()) {
        return;
    }
    let mut branches = Default::default();
    branches_of(&f.body, &mut branches);
    let mut w = Lent { refs, free, branches, out: BTreeSet::new() };
    w.block(&f.body, &mut BTreeSet::new());
    for l in w.out {
        f.locals[l as usize].shared = true;
    }
}

/// `share_lent`: a backward walk, `live` the by-reference closures read after the place it is at
/// that read a local bound again (`refs`), `out` those locals bound where one of them is live.
struct Lent<'a> {
    refs: Refs,
    free: Free,
    branches: crate::hash::FastMap<LocalId, &'a Closure>,
    out: BTreeSet<LocalId>,
}

impl Lent<'_> {
    fn block(&mut self, b: &Block, live: &mut BTreeSet<LocalId>) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b, live));
        }
        self.read(&b.ret, live);
        for s in b.stmts.iter().rev() {
            walk::defines(s).for_each(|l| self.bind(l, live));
            match &s.kind {
                StmtKind::Let(_, r) | StmtKind::Do(r) => self.rhs(r, live),
                StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => self.read(a, live),
            }
        }
    }

    fn rhs(&mut self, r: &Rhs, live: &mut BTreeSet<LocalId>) {
        match r {
            Rhs::Case(c) => self.either(c.arms.iter().map(|a| (&a.body, a.bind)), live),
            Rhs::Scope(b) | Rhs::Define(_, b) => self.block(b, live),
            Rhs::Builtin(c) => {
                let branch = |a: &Atom| match a {
                    Atom::Local(l) => self.branches.get(l).copied(),
                    _ => None,
                };
                let given: Vec<&Closure> = c.args.iter().filter_map(branch).collect();
                self.either(given.iter().map(|c| (&c.body, None)), live);
            }
            Rhs::Closure(c) if !c.branch => {
                self.block(&c.body, &mut BTreeSet::new());
                self.free.get(c).iter().for_each(|l| self.read(&Atom::Local(*l), live));
            }
            _ => {}
        }
        walk::atoms(r, &mut |a| self.read(a, live));
    }

    /// One of the blocks `bs` runs, or none, each first binding its local.
    fn either<'b>(&mut self, bs: impl Iterator<Item = (&'b Block, Option<LocalId>)>, live: &mut BTreeSet<LocalId>) {
        let after = live.clone();
        for (b, bind) in bs {
            let mut here = after.clone();
            self.block(b, &mut here);
            bind.into_iter().for_each(|l| self.bind(l, &mut here));
            live.append(&mut here);
        }
    }

    fn read(&self, a: &Atom, live: &mut BTreeSet<LocalId>) {
        if let Atom::Local(l) = a
            && !self.refs.get(*l).is_empty()
            && !self.branches.contains_key(l)
        {
            live.insert(*l);
        }
    }

    fn bind(&mut self, l: LocalId, live: &mut BTreeSet<LocalId>) {
        live.remove(&l);
        if live.iter().any(|c| self.refs.get(*c).binary_search(&l).is_ok()) {
            self.out.insert(l);
        }
    }
}

/// Marks on each unpack and each read of a field of `f` the locals it binds, of types not copied as a
/// word, that nothing takes (`taken`), where the value is not a local bound again: `Stmt::lends`.
fn lends(f: &mut FnDef, takes: &[Vec<bool>]) {
    let taken = taken(f, takes);
    let mut bound = vec![0u32; f.locals.len()];
    count_binds(&f.body, &mut bound);
    let locals = &f.locals;
    let lent = |l: LocalId| {
        let t = &locals[l as usize];
        !taken.contains(&l) && bound[l as usize] == 1 && !t.shared && !is_word(&t.ty) && !matches!(t.ty, Ty::Fn(..) | Ty::Nothing)
    };
    each_stmt_mut(&mut f.body, &mut |s| {
        let of = match &s.kind {
            StmtKind::Unpack(_, a) => a,
            StmtKind::Let(_, Rhs::Field(x)) => &x.on,
            _ => return,
        };
        if !matches!(of, Atom::Local(t) if bound[*t as usize] > 1 || locals[*t as usize].shared) {
            s.lends = walk::defines(s).filter(|l| lent(*l)).collect();
        }
    });
}

/// `f` on each statement of `b` and the blocks inside it.
fn each_stmt_mut(b: &mut Block, f: &mut dyn FnMut(&mut Stmt)) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| each_stmt_mut(b, f));
    }
    for s in &mut b.stmts {
        f(s);
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
            walk::blocks_mut(r).for_each(|b| each_stmt_mut(b, f));
        }
    }
}

/// Marks `Borrow` each arm of a case of `f` whose bound local, of a type not copied as a word,
/// nothing takes (`taken`) and which does not bind the case's own value again, else `Take`.
fn arm_binds(f: &mut FnDef, takes: &[Vec<bool>]) {
    let taken = taken(f, takes);
    let mut bound = vec![0u32; f.locals.len()];
    count_binds(&f.body, &mut bound);
    let locals = &f.locals;
    walk::each_rhs_mut(&mut f.body, &mut |r| {
        let Rhs::Case(c) = r else { return };
        let again = match c.on {
            Atom::Local(t) if bound[t as usize] > 1 => Some(t),
            _ => None,
        };
        for a in &mut c.arms {
            a.own = match a.bind {
                Some(_) if again.is_some_and(|t| walk::block_any_bound(&a.body, &mut |l| l == t)) => Own::Take,
                Some(l) if !taken.contains(&l) && bound[l as usize] == 1 && !locals[l as usize].shared && !is_word(&locals[l as usize].ty) && !matches!(locals[l as usize].ty, Ty::Fn(..) | Ty::Nothing) => Own::Borrow,
                _ => Own::Take,
            };
        }
    });
}

/// Marks each closure of `f` `Borrow` where it is in `lent_closures`, else `Take`.
fn closure_params(f: &mut FnDef, takes: &[Vec<bool>]) {
    let lent = lent_closures(f, takes);
    mark_closures(&mut f.body, &lent);
}

/// Adds to `out` the locals read in an arm of a case of `b` on them that borrows what it binds,
/// which the read may then not move; `open` counts the arms the walk is in, by that local.
fn read_in_arms(b: &Block, open: &mut [u32], out: &mut BTreeSet<LocalId>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| read_in_arms(b, open, out));
    }
    let mut read = |a: &Atom, open: &[u32]| {
        if let Atom::Local(l) = a
            && open[*l as usize] > 0
        {
            out.insert(*l);
        }
    };
    read(&b.ret, open);
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => walk::atoms(r, &mut |a| read(a, open)),
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => read(a, open),
        }
    }
    for s in &b.stmts {
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
        match r {
            Rhs::Case(Case { on: Atom::Local(t), arms }) => {
                for a in arms {
                    let lent = u32::from(a.own == Own::Borrow);
                    open[*t as usize] += lent;
                    read_in_arms(&a.body, open, out);
                    open[*t as usize] -= lent;
                }
            }
            r => walk::blocks(r).for_each(|b| read_in_arms(b, open, out)),
        }
    }
}

fn mark_closures(b: &mut Block, lent: &BTreeSet<LocalId>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| mark_closures(b, lent));
    }
    for s in &mut b.stmts {
        if let StmtKind::Let(l, Rhs::Closure(c)) = &mut s.kind {
            c.own = if lent.contains(l) { Own::Borrow } else { Own::Take };
        }
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
            walk::blocks_mut(r).for_each(|b| mark_closures(b, lent));
        }
    }
}

/// The locals bound to closures of `f` of one parameter, of a type not copied as a word, that
/// their bodies only read (`taken`): a call or an application may give it by reference.
fn lent_closures(f: &FnDef, takes: &[Vec<bool>]) -> BTreeSet<LocalId> {
    let mut bound = vec![0u32; f.locals.len()];
    count_binds(&f.body, &mut bound);
    let mut all = Vec::new();
    post_order(&f.body, &mut all);
    let one = |c: &Closure| {
        let [x] = c.params[..] else { return None };
        let t = &f.locals[x as usize];
        (!t.shared && bound[x as usize] == 1 && !is_word(&t.ty) && !matches!(t.ty, Ty::Fn(..) | Ty::Nothing)).then_some(x)
    };
    let (mut lent, none) = (BTreeSet::new(), BTreeSet::new());
    if !all.iter().any(|(_, c)| one(c).is_some()) {
        return lent;
    }
    let mut bodies = Bodies::default();
    bodies.block(&f.body, &f.locals, &Taking { takes, params: &[], handed: &Default::default(), lent: &none }, false);
    bodies.taken.sort_unstable();
    bodies.copies.sort_unstable();
    for ((l, c), span) in all.iter().zip(&bodies.spans) {
        if let Some(x) = one(c)
            && !bodies.takes(x, span, &lent)
        {
            lent.insert(*l);
        }
    }
    lent
}

/// What the bodies of the closures of a function take (`taken_here`) and copy (`aliases_here`), at
/// places numbered in the order of the walk, so that each body is a span of them.
#[derive(Default)]
struct Bodies {
    at: u32,
    /// In the order `post_order` gives the closures.
    spans: Vec<std::ops::Range<u32>>,
    /// Each local taken, the place, and the function applied where it is an argument of one.
    taken: Vec<(LocalId, u32, Option<LocalId>)>,
    /// Each local with an alias, the place that binds the alias, and the alias.
    copies: Vec<(LocalId, u32, LocalId)>,
}

impl Bodies {
    fn block(&mut self, b: &Block, locals: &[Local], cx: &Taking, inside: bool) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b, locals, cx, inside));
        }
        for s in &b.stmts {
            self.at += 1;
            let at = self.at;
            if inside {
                taken_here(s, cx, &mut |l, by| self.taken.push((l, at, by)));
                aliases_here(s, locals, &mut |x, y| self.copies.push((y, at, x)));
            }
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            let inside = inside || matches!(r, Rhs::Closure(_));
            for b in walk::blocks(r) {
                self.block(b, locals, cx, inside);
                self.at += 1;
                if let Atom::Local(l) = b.ret
                    && inside
                    && gives_up(r)
                {
                    self.taken.push((l, self.at, None));
                }
            }
            if let StmtKind::Let(_, Rhs::Closure(_)) = &s.kind {
                self.spans.push(at + 1..self.at + 1);
            }
        }
    }

    /// Whether the body at `span` takes `x` or an alias of it, the functions of `lent` borrowing
    /// their argument.
    fn takes(&self, x: LocalId, span: &std::ops::Range<u32>, lent: &BTreeSet<LocalId>) -> bool {
        let (mut left, mut seen) = (vec![x], BTreeSet::from([x]));
        while let Some(y) = left.pop() {
            let from = self.taken.partition_point(|(l, at, _)| (*l, *at) < (y, span.start));
            if self.taken[from..].iter().take_while(|(l, at, _)| *l == y && *at < span.end).any(|(_, _, by)| by.is_none_or(|g| !lent.contains(&g))) {
                return true;
            }
            let from = self.copies.partition_point(|(l, at, _)| (*l, *at) < (y, span.start));
            left.extend(self.copies[from..].iter().take_while(|(l, at, _)| *l == y && *at < span.end).map(|(_, _, a)| *a).filter(|a| seen.insert(*a)));
        }
        false
    }
}

/// The closures bound in `b`, each after those inside it.
fn post_order<'a>(b: &'a Block, out: &mut Vec<(LocalId, &'a Closure)>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| post_order(b, out));
    }
    for s in &b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| post_order(b, out));
            if let (StmtKind::Let(l, _), Rhs::Closure(c)) = (&s.kind, r) {
                out.push((*l, c));
            }
        }
    }
}

/// Whether `f` takes each of its parameters and then its input, in that order: what a call
/// gives at the same place in its arguments followed by its input.
fn takes_of(f: &FnDef) -> Vec<bool> {
    f.params.iter().map(|q| q.own == Own::Take).chain(f.input.map(|_| f.input_own == Own::Take)).collect()
}

/// The value parameters and input `f` borrows.
fn lent(f: &FnDef) -> impl Iterator<Item = LocalId> + '_ {
    f.params.iter().filter(|q| q.kind == ParamKind::Value && q.own == Own::Borrow).map(|q| q.local).chain(f.input.filter(|_| f.input_own == Own::Borrow))
}

/// The locals `f` keeps or passes on where a parameter of a callee is taken (`takes`), and each
/// parameter a self tail call gives another value, which the loop it runs as binds anew.
fn taken(f: &FnDef, takes: &[Vec<bool>]) -> BTreeSet<LocalId> {
    let mut out = BTreeSet::new();
    let params: Vec<LocalId> = f.params.iter().map(|q| q.local).chain(f.input).collect();
    let mut reads = vec![0u32; f.locals.len()];
    let mut captured = vec![false; f.locals.len()];
    count_reads(&f.body, &mut reads, &mut captured);
    let handed = handed_on(f, &reads, &captured);
    let lent = lent_closures(f, takes);
    taken_in(&f.body, &Taking { takes, params: &params, handed: &handed, lent: &lent }, &mut out, true);
    through_aliases(&f.body, &f.locals, &mut out);
    out
}

/// Adds to `out` what the locals in it are aliases of in `b` (`aliases`), and those of, and so on.
fn through_aliases(b: &Block, locals: &[Local], out: &mut BTreeSet<LocalId>) {
    let mut alias = Vec::new();
    aliases(b, locals, &mut alias);
    alias.sort_unstable();
    let mut left: Vec<LocalId> = out.iter().copied().collect();
    while let Some(x) = left.pop() {
        let from = alias.partition_point(|(a, _)| *a < x);
        left.extend(alias[from..].iter().take_while(|(a, _)| *a == x).filter(|(_, y)| out.insert(*y)).map(|(_, y)| *y));
    }
}

/// Each local bound to another as it is, to a position of it not copied as a word, or to what a
/// scope or an arm of a case gives, and that other: taking the copy takes it.
fn aliases(b: &Block, locals: &[Local], out: &mut Vec<(LocalId, LocalId)>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| aliases(b, locals, out));
    }
    for s in &b.stmts {
        aliases_here(s, locals, &mut |x, y| out.push((x, y)));
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            for inner in walk::blocks(r) {
                aliases(inner, locals, out);
            }
        }
    }
}

/// `f` on the `aliases` that `s` makes itself, not in its blocks.
fn aliases_here(s: &Stmt, locals: &[Local], f: &mut impl FnMut(LocalId, LocalId)) {
    match &s.kind {
        StmtKind::Let(x, Rhs::Atom(Atom::Local(y))) => f(*x, *y),
        StmtKind::Unpack(ls, Atom::Local(y)) => ls.iter().flatten().filter(|x| !is_word(&locals[**x as usize].ty)).for_each(|x| f(*x, *y)),
        StmtKind::Let(x, Rhs::Scope(b)) => {
            if let Atom::Local(y) = b.ret {
                f(*x, y);
            }
        }
        StmtKind::Let(x, Rhs::Case(c)) => c.arms.iter().filter_map(|a| match a.body.ret {
            Atom::Local(y) => Some(y),
            _ => None,
        }).for_each(|y| f(*x, y)),
        _ => {}
    }
}

/// What `taken_in` reads: which parameters each function takes, the parameters of the function
/// walked and the copies of them handed on as they are (`handed_on`), and the closures that
/// borrow their parameter (`lent_closures`).
struct Taking<'a> {
    takes: &'a [Vec<bool>],
    params: &'a [LocalId],
    handed: &'a BTreeMap<LocalId, LocalId>,
    lent: &'a BTreeSet<LocalId>,
}

/// `taken` in `b`, its result taken where `ret` (else it is that of the local bound to it, `aliases`).
fn taken_in(b: &Block, cx: &Taking, out: &mut BTreeSet<LocalId>, ret: bool) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| taken_in(b, cx, out, ret));
    }
    for s in &b.stmts {
        taken_here(s, cx, &mut |l, by| {
            if by.is_none_or(|g| !cx.lent.contains(&g)) {
                out.insert(l);
            }
        });
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| taken_in(b, cx, out, gives_up(r)));
        }
    }
    if let Atom::Local(l) = b.ret
        && ret
    {
        out.insert(l);
    }
}

/// Whether the results of the blocks of `r` are taken.
fn gives_up(r: &Rhs) -> bool {
    matches!(r, Rhs::Closure(_) | Rhs::Define(..))
}

/// `f` on each local `s` takes itself, not in its blocks, and for an argument of the function a
/// local holds, that local: one of `Taking::lent` does not take it.
fn taken_here(s: &Stmt, cx: &Taking, f: &mut impl FnMut(LocalId, Option<LocalId>)) {
    let Taking { takes, params, handed, .. } = *cx;
    let mut take = |a: &Atom, by: Option<LocalId>| {
        if let Atom::Local(l) = a {
            f(*l, by);
        }
    };
    match &s.kind {
        StmtKind::SetGlobal(_, a) => take(a, None),
        StmtKind::Unpack(..) | StmtKind::Let(_, Rhs::Atom(Atom::Local(_))) => {}
        StmtKind::Let(_, r) | StmtKind::Do(r) => match r {
            Rhs::Closure(c) => c.captures.iter().for_each(|(o, _)| f(*o, None)),
            Rhs::Apply(Apply { f: Atom::Local(g), args, .. }) => args.iter().for_each(|a| take(a, Some(*g))),
            r => {
                if let Rhs::Call(c) = r
                    && matches!(c.tail, Tail::Loop { .. })
                {
                    for (q, a) in params.iter().zip(c.args.iter().chain([&c.input])) {
                        if *a != Atom::Local(*q) && !matches!(a, Atom::Local(x) if handed.contains_key(x)) {
                            take(&Atom::Local(*q), None);
                        }
                    }
                }
                consumed(r, takes, &mut |a| take(a, None));
            }
        },
    }
}

/// `f` on each atom `r` keeps or passes on: given to a parameter the callee takes (a host
/// function's as its `Typed` says; where it has none, taken where the parameter is `@mut` or its
/// declared type holds one held in an `Rc` (`holds_rc`), so the last use can give it up to a
/// function taking `T` or `&mut T`, else borrowed), put in a value, returned.
fn consumed(r: &Rhs, takes: &[Vec<bool>], f: &mut dyn FnMut(&Atom)) {
    let host = |c: &Callee, k: usize| c.host.as_ref().and_then(|h| h.sig.as_ref()?.args().get(k)).is_some_and(|p| !p.borrowed);
    let host_arg = |c: &BuiltinCall, k: usize| match c.callee.host.as_ref().and_then(|h| h.sig.as_ref()) {
        Some(_) => c.host_param(k).is_some_and(|p| !p.borrowed),
        None => declared_param(c, k).is_some_and(|p| p.mutable || super::holds_rc(&p.ty)),
    };
    match r {
        Rhs::Atom(a) | Rhs::Freeze(a) => f(a),
        Rhs::Convert(c, a) => match c {
            Conv::Builtin { callee, .. } if !host(callee, 0) => {}
            _ => f(a),
        },
        Rhs::Call(c) => {
            for (k, a) in c.args.iter().chain([&c.input]).enumerate() {
                if takes.get(c.f as usize).and_then(|t| t.get(k)).copied().unwrap_or(true) {
                    f(a);
                }
            }
        }
        Rhs::Builtin(c) => c.args.iter().chain(&c.last).enumerate().filter(|(k, _)| host_arg(c, *k)).for_each(|(_, a)| f(a)),
        Rhs::Method(m) => m.args.iter().chain(&m.last).for_each(f),
        Rhs::Tuple(xs) => xs.iter().for_each(f),
        Rhs::Tag(t) => t.value.iter().for_each(f),
        Rhs::Change(c) => {
            c.with.iter().for_each(|(a, _)| f(a));
            f(&c.on);
        }
        Rhs::Apply(a) => a.args.iter().for_each(f),
        Rhs::Global(..) | Rhs::Same(..) | Rhs::Case(_) | Rhs::Closure(_) | Rhs::Scope(_) | Rhs::Define(..) | Rhs::Field(_) => {}
    }
}

/// Marks in `f` the moves `last_reads` finds of the locals a statement reads once.
fn moves(f: &mut FnDef, borrowed: &BTreeSet<LocalId>, takes: &[Vec<bool>], handed: &BTreeMap<LocalId, LocalId>) {
    let (mut found, mut rets) = (crate::hash::FastMap::default(), crate::hash::FastMap::default());
    let once = |s: &Stmt, mut m: Vec<LocalId>| {
        let mut here = Vec::new();
        let mut read = |a: &Atom| here.extend(match a {
            Atom::Local(l) => Some(*l),
            _ => None,
        });
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => walk::atoms(r, &mut read),
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => read(a),
        }
        here.sort_unstable();
        m.retain(|l| here.partition_point(|x| x <= l) - here.partition_point(|x| x < l) == 1);
        m
    };
    last_reads(f, borrowed, takes, handed, &mut |s, m| {
        found.insert(std::ptr::from_ref(s) as usize, once(s, m));
    }, &mut |b, m| {
        rets.insert(std::ptr::from_ref(b) as usize, m);
    });
    put_moves(&mut f.body, &mut found, &rets);
}

/// Marks each read of a field of `f` that may move it out (`Field::takes`).
fn take_fields(f: &mut FnDef) {
    let mut found: crate::hash::FastMap<usize, bool> = Default::default();
    let closures = std::cell::OnceCell::new();
    let parts = std::cell::OnceCell::new();
    each_block(&f.body, &mut |b| {
        if !b.stmts.iter().any(|s| matches!(s.kind, StmtKind::Let(_, Rhs::Change(_)))) {
            return;
        }
        let stmts: Vec<&Stmt> = b.stmts.iter().collect();
        let closures = || {
            closures.get_or_init(|| {
                let mut all = Default::default();
                collect_closures(&f.body, &mut all);
                all
            })
        };
        for fields in fields_out(&stmts, &f.locals, closures, &BTreeMap::new(), |i, x| stmts[i].moves.contains(&x)) {
            // No field read before one is moved out refers into the value.
            let last = fields.iter().filter(|(i, out)| *out && stmts[*i].lends.is_empty()).map(|(i, _)| *i).max();
            // Nor does what a block around reads of it, which is read after.
            let first = fields.iter().map(|(i, _)| *i).min();
            let last = last.filter(|_| {
                let first = first.expect("a field read");
                let StmtKind::Let(_, Rhs::Field(Field { on: Atom::Local(x), .. })) = &stmts[first].kind else { return true };
                let parts = parts.get_or_init(|| parts_lent(&f.body));
                let here = |l: &LocalId| stmts.iter().any(|s| matches!(&s.kind, StmtKind::Let(m, Rhs::Field(_)) if m == l));
                let mut all: Vec<LocalId> = vec![*x];
                let mut k = 0;
                while k < all.len() {
                    let of = parts.get(&all[k]).into_iter().flatten().copied().filter(|l| !all.contains(l) && !here(l)).collect::<Vec<_>>();
                    all.extend(of);
                    k += 1;
                }
                all[1..].iter().all(|l| b.ret != Atom::Local(*l) && !stmts[first..].iter().any(|s| touches(s, *l, closures(), &mut Vec::new())))
            });
            let before = fields.into_iter().filter(|(i, _)| last.is_some_and(|last| *i <= last));
            found.extend(before.map(|(i, out)| (std::ptr::from_ref(stmts[i]) as usize, out)));
        }
    });
    if found.is_empty() {
        return;
    }
    each_stmt_mut(&mut f.body, &mut |s| {
        let at = std::ptr::from_ref(&*s) as usize;
        if let StmtKind::Let(_, Rhs::Field(x)) = &mut s.kind
            && let Some(out) = found.get(&at)
        {
            x.takes = *out;
            s.lends.clear();
        }
    });
}

/// For each local, those that a case or a tuple taken apart in `b` lends as parts of it.
fn parts_lent(b: &Block) -> crate::hash::FastMap<LocalId, Vec<LocalId>> {
    let mut out: crate::hash::FastMap<LocalId, Vec<LocalId>> = Default::default();
    walk_stmts(b, &mut |s| match &s.kind {
        StmtKind::Let(_, Rhs::Case(Case { on: Atom::Local(x), arms })) | StmtKind::Do(Rhs::Case(Case { on: Atom::Local(x), arms })) => {
            out.entry(*x).or_default().extend(arms.iter().filter(|a| a.own == Own::Borrow).filter_map(|a| a.bind));
        }
        StmtKind::Unpack(_, Atom::Local(x)) | StmtKind::Let(_, Rhs::Field(Field { on: Atom::Local(x), .. })) => out.entry(*x).or_default().extend(&s.lends),
        _ => {}
    });
    out
}

/// For each change in `stmts`, the statements of a block, of a local that it moves (`moved`, of a place and
/// a local), the places of those that read its fields before and after all others that touch it, and
/// whether each may move the field out: it is the last to read it, the change fills it (one that makes
/// another value fills all), and the value may be one that is changed itself where nothing else holds it.
/// A read of a local of `through` touches the value it maps to.
pub(crate) fn fields_out<'a>(stmts: &[&Stmt], locals: &[Local], closures: impl Fn() -> &'a crate::hash::FastMap<LocalId, &'a Closure>, through: &BTreeMap<LocalId, LocalId>, moved: impl Fn(usize, LocalId) -> bool) -> Vec<Vec<(usize, bool)>> {
    let alone = |t: &Ty| !matches!(t, Ty::Fn(..)) && !matches!(t.carrier(), Some(Carrier::Word | Carrier::Float | Carrier::Str));
    let (mut all, mut first): (_, crate::hash::FastMap<LocalId, usize>) = (Vec::new(), Default::default());
    for (i, s) in stmts.iter().enumerate() {
        match &s.kind {
            StmtKind::Let(_, Rhs::Field(Field { on: Atom::Local(x), .. })) => _ = first.entry(*x).or_insert(i),
            StmtKind::Let(_, Rhs::Change(Change { on: Atom::Local(x), with, from: made })) => {
                let Some(from) = first.remove(x).filter(|_| moved(i, *x)) else { continue };
                let changed: FxHashSet<usize> = with.iter().map(|(_, at)| at[0].at).collect();
                let changed = |at: &usize| made.is_some() || changed.contains(at);
                let (mut out, mut read): (_, FxHashSet<usize>) = (Vec::new(), Default::default());
                for k in (from..i).rev() {
                    match &stmts[k].kind {
                        StmtKind::Let(l, Rhs::Field(f)) if f.on == Atom::Local(*x) => {
                            let at = f.at[0].at;
                            out.push((k, read.insert(at) && changed(&at) && alone(&locals[*l as usize].ty)));
                        }
                        _ if touches(stmts[k], *x, closures(), &mut Vec::new()) || through.iter().any(|(l, r)| r == x && touches(stmts[k], *l, closures(), &mut Vec::new())) => break,
                        _ => {}
                    }
                }
                all.push(out);
            }
            _ => {}
        }
    }
    all
}

/// `f` on `b` and the blocks inside it.
fn each_block(b: &Block, f: &mut dyn FnMut(&Block)) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| each_block(b, f));
    }
    f(b);
    for s in &b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| each_block(b, f));
        }
    }
}

/// `put` on each statement of `f` and the locals read there for the last time that it may move: not one borrowed, shared with a function argument, read inside a closure, of a type
/// copied as a word, nor a variable bound more than once other than into a copy something takes;
/// a branch's body is walked as an arm of
/// the call given it (`Closure::branch`). `put_ret` on each block and whether its result is such
/// a local.
pub(crate) fn last_reads(f: &FnDef, borrowed: &BTreeSet<LocalId>, takes: &[Vec<bool>], handed: &BTreeMap<LocalId, LocalId>, put: &mut dyn FnMut(&Stmt, Vec<LocalId>), put_ret: &mut dyn FnMut(&Block, bool)) {
    let n = f.locals.len();
    let movable: Vec<bool> = f
        .locals
        .iter()
        .enumerate()
        .map(|(i, l)| l.kind != LocalKind::Capture && !l.shared && !borrowed.contains(&(i as LocalId)) && !is_word(&l.ty) && !matches!(l.ty, Ty::Fn(..) | Ty::Nothing))
        .collect();
    let mut bound = vec![0u32; n];
    count_binds(&f.body, &mut bound);
    // Its other copies are borrowed in place (`in_place`), which moving it into one only read would stop.
    let copied: Vec<bool> = f.locals.iter().zip(&bound).zip(&movable).map(|((l, b), m)| *m && l.kind == LocalKind::Var && *b > 1).collect();
    let taken = match copied.contains(&true) {
        true => taken(f, takes),
        false => BTreeSet::new(),
    };
    let free = Free::of(&f.body, n, Some(&movable));
    let refs = Refs::of(&free, &movable);
    let live = super::live::Set::new(n);
    let mut branches = crate::hash::FastMap::default();
    branches_of(&f.body, &mut branches);
    let mut w = Moves { movable, copied, taken, refs, free, branches, takes, handed, live, back: Vec::new(), mark: vec![0; n], stamp: 0, held: Vec::new(), direct: Vec::new(), put, put_ret };
    w.block(&f.body);
}

/// Adds to `bound` the bindings of each local in `b`, inside its blocks and closures too.
pub(crate) fn count_binds(b: &Block, bound: &mut [u32]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| count_binds(b, bound));
    }
    for s in &b.stmts {
        walk::defines(s).for_each(|l| bound[l as usize] += 1);
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            match r {
                Rhs::Case(c) => c.arms.iter().filter_map(|a| a.bind).for_each(|l| bound[l as usize] += 1),
                Rhs::Closure(c) => walk::closure_binds(c).for_each(|l| bound[l as usize] += 1),
                _ => {}
            }
            walk::blocks(r).for_each(|b| count_binds(b, bound));
        }
    }
}

/// The moves `last_reads` found, by the place of each statement and block, put on those of `b`.
fn put_moves(b: &mut Block, found: &mut crate::hash::FastMap<usize, Vec<LocalId>>, rets: &crate::hash::FastMap<usize, bool>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| put_moves(b, found, rets));
    }
    b.moves_ret = rets.get(&(std::ptr::from_ref(&*b) as usize)).copied().unwrap_or(false);
    for s in &mut b.stmts {
        s.moves = found.remove(&(std::ptr::from_ref(&*s) as usize)).unwrap_or_default();
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
            walk::blocks_mut(r).for_each(|b| put_moves(b, found, rets));
        }
    }
}

/// The branches of `b` (`Closure::branch`), inside its blocks too, by the local each is bound to.
fn branches_of<'a>(b: &'a Block, out: &mut crate::hash::FastMap<LocalId, &'a Closure>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| branches_of(b, out));
    }
    for s in &b.stmts {
        if let StmtKind::Let(l, Rhs::Closure(c)) = &s.kind
            && c.branch
        {
            out.insert(*l, c);
        }
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| branches_of(b, out));
        }
    }
}

pub(super) fn is_word(t: &Ty) -> bool {
    matches!(t, Ty::Foreign(e, _) if e.ty().carrier == Carrier::Word)
}

/// For each closure of a body other than a branch, by its place, the locals its body reads that
/// the body does not bind, its parameters left out, in order, of those kept; and those of them by
/// reference by the local each is bound to.
pub(super) struct Free {
    of: crate::hash::FastMap<usize, Vec<LocalId>>,
    by_ref: Vec<(LocalId, usize)>,
}

impl Free {
    /// The closures of `b`, a body of a function of `n` locals; `keep` the locals kept, those bound
    /// to by-reference closures too, else all.
    pub(super) fn of(b: &Block, n: usize, keep: Option<&[bool]>) -> Free {
        let keep = keep.map(|k| k.to_vec());
        let mut w = FreeWalk { at: 0, bound: vec![0; n], inside: 0, keep, reads: Vec::new(), free: Free { of: Default::default(), by_ref: Vec::new() } };
        w.block(b);
        w.free
    }

    pub(super) fn get(&self, c: &Closure) -> &[LocalId] {
        &self.of[&(std::ptr::from_ref(c) as usize)]
    }
}

/// `Free::of`: each binding numbered in the order of the walk (0 for none), so that a closure's
/// body binds a local where the local's last binding so far is numbered after the body's start;
/// `reads` what the closures being walked, `inside` deep, read.
struct FreeWalk {
    at: u32,
    bound: Vec<u32>,
    inside: u32,
    keep: Option<Vec<bool>>,
    reads: Vec<LocalId>,
    free: Free,
}

impl Scoped for FreeWalk {
    fn read(&mut self, a: &Atom) {
        if let Atom::Local(l) = a
            && self.inside > 0
            && self.keep.as_ref().is_none_or(|k| k.get(*l as usize).copied().unwrap_or(false))
        {
            self.reads.push(*l);
        }
    }

    fn bind(&mut self, l: LocalId) {
        self.at += 1;
        if l as usize >= self.bound.len() {
            self.bound.resize(l as usize + 1, 0);
        }
        self.bound[l as usize] = self.at;
    }

    fn closure(&mut self, at: Option<LocalId>, c: &Closure) {
        // A branch's reads, read only where its call runs it as an arm, count for the closures around.
        if c.branch {
            closure_binds(c).for_each(|l| self.bind(l));
            return self.block(&c.body);
        }
        if let Some(l) = at
            && c.kind == ClosureKind::ByRef
        {
            self.free.by_ref.push((l, std::ptr::from_ref::<Closure>(c) as usize));
            if let Some(k) = &mut self.keep {
                if l as usize >= k.len() {
                    k.resize(l as usize + 1, false);
                }
                k[l as usize] = true;
            }
        }
        let before = self.at;
        closure_binds(c).for_each(|l| self.bind(l));
        let start = self.at;
        // The parameters are the first it binds.
        let params = before + 1..before + 1 + c.params.len() as u32;
        let mark = self.reads.len();
        self.inside += 1;
        self.block(&c.body);
        self.inside -= 1;
        let mut free: Vec<LocalId> = self.reads.drain(mark..).filter(|l| self.bound.get(*l as usize).is_none_or(|at| *at <= start && !params.contains(at))).collect();
        free.sort_unstable();
        free.dedup();
        if self.inside > 0 {
            self.reads.extend_from_slice(&free);
        }
        self.free.of.insert(std::ptr::from_ref(c) as usize, free);
    }

    fn arm(&mut self, a: &Arm) {
        a.bind.iter().for_each(|l| self.bind(*l));
        self.block(&a.body);
    }
}

/// For each local a by-reference closure is bound to, the movable locals of the run it reads,
/// also through the closures it reads, and those they read, and so on.
struct Refs {
    /// The place in `sets` of each local's, `u32::MAX` for none.
    at: Vec<u32>,
    sets: Vec<Vec<LocalId>>,
}

impl Refs {
    fn of(free: &Free, movable: &[bool]) -> Refs {
        if free.by_ref.is_empty() {
            return Refs { at: Vec::new(), sets: Vec::new() };
        }
        let mut reads: Vec<Option<&[LocalId]>> = vec![None; movable.len()];
        for (l, c) in &free.by_ref {
            if *l as usize >= reads.len() {
                reads.resize(*l as usize + 1, None);
            }
            reads[*l as usize] = Some(&free.of[c]);
        }
        let mut w = Through { reads, movable, all: Vec::new(), done: Vec::new(), on: Vec::new() };
        w.done = vec![u32::MAX; w.reads.len()];
        for l in 0..w.reads.len() as LocalId {
            w.one(l);
        }
        Refs { at: w.done, sets: w.all }
    }

    fn get(&self, l: LocalId) -> &[LocalId] {
        match self.at.get(l as usize) {
            Some(i) if *i != u32::MAX => &self.sets[*i as usize],
            _ => &[],
        }
    }
}

/// `Refs::of`: `reads` the free locals of the closure each local is bound to, `done` the place
/// in `all` of those found, `on` those being found.
struct Through<'a> {
    reads: Vec<Option<&'a [LocalId]>>,
    movable: &'a [bool],
    all: Vec<Vec<LocalId>>,
    done: Vec<u32>,
    on: Vec<LocalId>,
}

impl<'a> Through<'a> {
    fn reads(&self, l: LocalId) -> Option<&'a [LocalId]> {
        self.reads.get(l as usize).copied().flatten()
    }

    fn movable(&self, l: LocalId) -> bool {
        self.movable.get(l as usize).copied().unwrap_or(false)
    }

    fn one(&mut self, l: LocalId) {
        if self.done[l as usize] != u32::MAX {
            return;
        }
        let Some(used) = self.reads(l) else { return };
        let mut out: Vec<LocalId> = used.iter().copied().filter(|x| self.movable(*x)).collect();
        self.on.push(l);
        for k in used.iter().copied() {
            if self.reads(k).is_none() {
                continue;
            }
            if self.on.contains(&k) {
                let mut todo: Vec<LocalId> = vec![k];
                let mut seen = BTreeSet::new();
                while let Some(j) = todo.pop() {
                    if seen.insert(j)
                        && let Some(js) = self.reads(j)
                    {
                        out.extend(js.iter().copied().filter(|x| self.movable(*x)));
                        todo.extend_from_slice(js);
                    }
                }
                continue;
            }
            crate::interp::eval::deep(|| self.one(k));
            out.extend_from_slice(&self.all[self.done[k as usize] as usize]);
        }
        out.sort_unstable();
        out.dedup();
        self.on.pop();
        self.done[l as usize] = self.all.len() as u32;
        self.all.push(out);
    }
}

/// `last_reads` of a function, its movable locals alone tracked. A statement's blocks are walked
/// in `live` as it is after the statement: a case's arms and a scope as arms (`live::Set::arm`), a
/// closure's body as a whole walk with its free locals read after it; `mark` numbers by `stamp`
/// what is already in `held`.
struct Moves<'a> {
    movable: Vec<bool>,
    /// The variables bound more than once, moved only into a copy in `taken`.
    copied: Vec<bool>,
    taken: BTreeSet<LocalId>,
    refs: Refs,
    free: Free,
    branches: crate::hash::FastMap<LocalId, &'a Closure>,
    takes: &'a [Vec<bool>],
    /// A read of each local reads the one it maps to: the parameter a copy handed on copies
    /// (`handed_on`), or the value the interpreter reads a field of again at each read.
    handed: &'a BTreeMap<LocalId, LocalId>,
    live: super::live::Set,
    back: Vec<LocalId>,
    mark: Vec<u32>,
    stamp: u32,
    held: Vec<LocalId>,
    direct: Vec<LocalId>,
    put: &'a mut dyn FnMut(&Stmt, Vec<LocalId>),
    put_ret: &'a mut dyn FnMut(&Block, bool),
}

impl Moves<'_> {
    fn movable(&self, l: LocalId) -> bool {
        self.movable.get(l as usize).copied().unwrap_or(false)
    }

    fn block(&mut self, b: &Block) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b));
        }
        let ret = match b.ret {
            Atom::Local(l) if self.movable(l) => Some(l),
            _ => None,
        };
        (self.put_ret)(b, ret.is_some_and(|l| !self.live.has(l)));
        if let Some(l) = ret {
            self.live.add(l);
        }
        if let Atom::Local(l) = b.ret
            && let Some(q) = self.handed.get(&l)
            && self.movable(*q)
        {
            self.live.add(*q);
        }
        for s in b.stmts.iter().rev() {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        let from = self.held.len();
        let mut closure = None;
        let mut arms = false;
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            match r {
                Rhs::Case(c) => arms = self.arms(c.arms.iter().map(|a| (&a.body, a.bind.as_slice()))),
                Rhs::Scope(b) | Rhs::Define(_, b) => arms = self.arms([(b, &[][..])].into_iter()),
                Rhs::Builtin(bc) => {
                    let branches: Vec<&Closure> = bc.args.iter().filter_map(|a| match a {
                        Atom::Local(l) => self.branches.get(l).copied(),
                        _ => None,
                    }).collect();
                    arms = self.arms(branches.into_iter().map(|c| (&c.body, c.params.as_slice())));
                }
                Rhs::Closure(c) if c.branch => {}
                Rhs::Closure(c) => {
                    self.body(c);
                    closure = Some(c);
                }
                _ => {}
            }
        }
        self.stamp += 1;
        let st = self.stamp;
        let mut direct = std::mem::take(&mut self.direct);
        direct.clear();
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => walk::atoms(r, &mut |a| {
                if let Atom::Local(l) = a {
                    direct.push(*l);
                }
            }),
            StmtKind::SetGlobal(_, Atom::Local(l)) | StmtKind::Unpack(_, Atom::Local(l)) => direct.push(*l),
            _ => {}
        }
        let (mark, held, movable, live) = (&mut self.mark, &mut self.held, &self.movable, &self.live);
        let mut hold = |l: LocalId| {
            if movable.get(l as usize).copied().unwrap_or(false) && mark[l as usize] != st && !(arms && live.by_arms(l)) {
                mark[l as usize] = st;
                held.push(l);
            }
        };
        for l in &direct {
            self.refs.get(*l).iter().for_each(|x| hold(*x));
            self.handed.get(l).into_iter().for_each(|q| hold(*q));
        }
        if let Some(c) = closure {
            // What a closure bound in the body reads through others, the body reads too.
            for k in self.free.get(c) {
                self.refs.get(*k).iter().for_each(|x| hold(*x));
                self.handed.get(k).into_iter().for_each(|q| hold(*q));
                hold(*k);
            }
        }
        let mut moved = Vec::new();
        let into_taken = |l: LocalId| matches!(&s.kind, StmtKind::Let(x, Rhs::Atom(Atom::Local(y))) if *y == l && self.taken.contains(x));
        let mut keep = |a: &Atom| {
            if let Atom::Local(l) = a
                && self.movable(*l)
                && !self.live.has(*l)
                && !(arms && self.live.by_arms(*l))
                && self.mark[*l as usize] != st
                && (!self.copied[*l as usize] || into_taken(*l))
            {
                moved.push(*l);
            }
        };
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                consumed(r, self.takes, &mut keep);
                if let Rhs::Closure(c) = r {
                    c.captures.iter().for_each(|(o, _)| keep(&Atom::Local(*o)));
                }
                // Moving the value lets an arm take what it carries without a copy.
                if let Rhs::Case(c) = r
                    && c.arms.iter().any(|a| a.bind.is_some() && a.own != Own::Borrow)
                {
                    keep(&c.on);
                }
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => keep(a),
        }
        moved.sort_unstable();
        moved.dedup();
        (self.put)(s, moved);
        for l in walk::defines(s) {
            if self.movable(l) {
                self.live.remove(l);
            }
        }
        for l in &direct {
            if self.movable(*l) {
                self.live.add(*l);
            }
        }
        for l in self.held.drain(from..) {
            self.live.add(l);
        }
        if arms {
            self.live.end_case();
        }
        self.direct = direct;
    }

    /// Walks the arms given, each a scope, an arm of a case or the body of a branch with what it
    /// binds, leaving their case open and `shut`; whether there was one.
    fn arms<'b>(&mut self, arms: impl Iterator<Item = (&'b Block, &'b [LocalId])>) -> bool {
        let mut arms = arms.peekable();
        if arms.peek().is_none() {
            return false;
        }
        self.live.case();
        for (b, params) in arms {
            self.live.arm();
            self.block(b);
            params.iter().for_each(|p| self.live.remove(*p));
            self.live.end_arm(&mut self.back);
            self.back.clear();
        }
        self.live.shut();
        true
    }

    /// Walks the body of `c` with its free locals read after it, then puts back `live`.
    fn body(&mut self, c: &Closure) {
        self.live.whole();
        self.live.clear();
        for l in self.free.get(c) {
            if self.movable.get(*l as usize).copied().unwrap_or(false) {
                self.live.add(*l);
            }
        }
        self.block(&c.body);
        self.live.end_whole(&mut self.back);
        self.back.clear();
    }
}

/// The declared parameter of argument `k` of the built-in call `c`, the last one where `k` is
/// past the others.
fn declared_param(c: &BuiltinCall, k: usize) -> Option<&'static crate::types::Param> {
    let sig = &crate::host::registry::installed().builtins().get(c.callee.id?)?.sig;
    let p = match (k >= c.args.len(), &sig.last) {
        (true, Some(l)) => l,
        _ => sig.param(k)?,
    };
    Some(p)
}

/// Which code may bind a global variable.
struct Bound {
    /// For each function, whether a call of it may.
    fns: Vec<bool>,
    /// Some function or closure of the program binds one.
    any: bool,
    /// By implementation and method, whether it is an `extern`, which runs no code of the program.
    externs: Vec<Vec<bool>>,
}

impl Bound {
    /// Whether code of `facts` may bind a global variable: it binds or defines one itself, calls a function
    /// that may, or, where `any`, runs code it cannot name (a function value, a function argument, a
    /// dictionary's method other than a `@pure` one or an `extern` of an implementation without
    /// constraints).
    fn may(&self, facts: &Binds, calls: bool) -> bool {
        facts.sets || facts.defines || (self.any && facts.unknown) || calls
    }

    /// Whether running the body of `f` may bind a global variable, that of each closure of it by the local
    /// bound to it, and each sequence scope in it, in order, those inside one after it.
    fn of(&self, f: &FnDef) -> (bool, Vec<Option<bool>>, Vec<bool>) {
        let (mut closures, mut scopes) = (vec![None; f.locals.len()], Vec::new());
        let body = self.block(f, &f.body, &mut closures, &mut scopes);
        (body, closures, scopes)
    }

    /// `of` for `b`, `closures` and `scopes` given those in it.
    fn block(&self, f: &FnDef, b: &Block, closures: &mut [Option<bool>], scopes: &mut Vec<bool>) -> bool {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(f, b, closures, scopes));
        }
        let mut may = false;
        for s in &b.stmts {
            may |= self.stmt(f, s, closures);
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            let at = matches!(r, Rhs::Scope(_)).then(|| {
                scopes.push(false);
                scopes.len() - 1
            });
            let inner = walk::blocks(r).fold(false, |may, b| self.block(f, b, closures, scopes) | may);
            if let Some(k) = at {
                scopes[k] = inner;
            }
            if let StmtKind::Let(l, Rhs::Closure(_)) = &s.kind {
                closures[*l as usize] = Some(inner);
            }
            may |= inner;
        }
        may
    }

    /// Whether `s` itself, not its blocks, may bind a global variable.
    fn stmt(&self, f: &FnDef, s: &Stmt, closures: &[Option<bool>]) -> bool {
        let (mut facts, mut calls) = (Binds::default(), false);
        facts.stmt(f, s, &self.externs, closures, &mut |h| calls |= self.fns[h as usize]);
        self.may(&facts, calls)
    }
}

/// `Bound` of `p`.
fn binds(p: &Program) -> Bound {
    let externs: Vec<Vec<bool>> = p.impls.iter().map(|i| i.methods.iter().map(|m| matches!(m, MethodImpl::Extern(_))).collect()).collect();
    let mut bound = Bound { fns: vec![false; p.fns.len()], any: false, externs };
    let of = |f: &FnDef| {
        let mut closures = vec![None; f.locals.len()];
        let mut facts = Binds::default();
        // The code of a closure is among the statements walked, so nothing is added where one is given.
        walk_stmts(&f.body, &mut |s| {
            facts.stmt(f, s, &bound.externs, &closures, &mut |_| {});
            if let StmtKind::Let(l, Rhs::Closure(_)) = &s.kind {
                closures[*l as usize] = Some(false);
            }
        });
        facts
    };
    let facts: Vec<Binds> = p.fns.iter().map(of).collect();
    if !of(&p.main).sets && !facts.iter().any(|b| b.sets) {
        return bound;
    }
    bound.any = true;
    bound.fns = facts.iter().map(|b| b.sets || b.unknown).collect();
    let callers = callers(&p.fns);
    let mut left: Vec<usize> = (0..p.fns.len()).filter(|i| bound.fns[*i]).collect();
    while let Some(i) = left.pop() {
        left.extend(callers[i].iter().map(|c| *c as usize).filter(|c| !std::mem::replace(&mut bound.fns[*c], true)));
    }
    bound
}

/// Drops the scopes of `f` nothing inside can bind a global variable in (`Bound::may`): the
/// call's own, and each sequence's, whose statements then run in the block around it.
fn unscope(f: &mut FnDef, bound: &Bound) {
    let (body, _, keep) = bound.of(f);
    f.scope = f.scope && body;
    if keep.iter().all(|k| *k) {
        return;
    }
    splice_scopes(&mut f.body, &mut keep.into_iter());
}

/// Puts the statements of each `let x = scope` of `b` that does not stay (`keep`, in the order
/// `Bound::of` gives them) in its place, followed by `let x = ` its result.
fn splice_scopes(b: &mut Block, keep: &mut impl Iterator<Item = bool>) {
    let stmts = std::mem::take(&mut b.stmts);
    b.stmts.reserve_exact(stmts.len());
    spliced(stmts, keep, &mut b.stmts);
}

/// `splice_scopes` of `stmts`, put after those in `out`.
fn spliced(stmts: Vec<Stmt>, keep: &mut impl Iterator<Item = bool>, out: &mut Vec<Stmt>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| spliced(stmts, keep, out));
    }
    for mut s in stmts {
        let stays = match &s.kind {
            StmtKind::Let(_, Rhs::Scope(_)) | StmtKind::Do(Rhs::Scope(_)) => keep.next().unwrap_or(true),
            _ => true,
        };
        match s.kind {
            StmtKind::Let(x, Rhs::Scope(mut inner)) if !stays => {
                spliced(std::mem::take(&mut inner.stmts), keep, out);
                out.push(Stmt { kind: StmtKind::Let(x, Rhs::Atom(std::mem::take(&mut inner.ret))), span: s.span, moves: Vec::new(), lends: Vec::new(), in_place: false, take: false });
            }
            StmtKind::Do(Rhs::Scope(mut inner)) if !stays => spliced(std::mem::take(&mut inner.stmts), keep, out),
            _ => {
                if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
                    walk::blocks_mut(r).for_each(|b| splice_scopes(b, keep));
                }
                out.push(s);
            }
        }
    }
}

#[derive(Default)]
struct Binds {
    sets: bool,
    /// A top-level definition, which binds a global variable too.
    defines: bool,
    unknown: bool,
}

/// Whether a method of the dictionary `d` may bind a global variable: not where every method of
/// its trait is `@pure`.
pub(super) fn runs_code(d: &DictExpr) -> bool {
    !d.tr().is_some_and(super::lower::pure_trait)
}

impl Binds {
    /// Adds the facts of `s` of `f` itself, not of its blocks. A function argument that is a closure of `f`
    /// is code it names: `closures` holds whether each of them may bind a global variable. `call` is given
    /// each function it calls.
    fn stmt(&mut self, f: &FnDef, s: &Stmt, externs: &[Vec<bool>], closures: &[Option<bool>], call: &mut impl FnMut(FnId)) {
        let mut given = |a: &Atom| {
            if let Atom::Local(l) = a
                && matches!(f.local(*l).ty, Ty::Fn(..))
            {
                match closures[*l as usize] {
                    Some(sets) => self.sets |= sets,
                    None => self.unknown = true,
                }
            }
        };
        match &s.kind {
            StmtKind::SetGlobal(..) => self.sets = true,
            StmtKind::Unpack(..) => {}
            StmtKind::Let(_, r) | StmtKind::Do(r) => match r {
                Rhs::Call(c) => {
                    c.args.iter().for_each(given);
                    call(c.f);
                }
                Rhs::Builtin(c) => {
                    c.args.iter().chain(&c.last).for_each(given);
                    self.unknown |= c.dicts.iter().any(runs_code);
                }
                Rhs::Method(m) => {
                    m.args.iter().chain(&m.last).for_each(&mut given);
                    let named = matches!(&m.dict, DictExpr::Impl { imp, subs, .. } if subs.is_empty() && externs[*imp as usize][m.index]);
                    self.unknown |= !named && runs_code(&m.dict);
                }
                Rhs::Apply(_) => self.unknown = true,
                Rhs::Define(..) => self.defines = true,
                Rhs::Convert(Conv::Fn { f: h, .. }, _) => call(*h),
                Rhs::Convert(Conv::Builtin { dicts, .. }, _) => self.unknown |= dicts.iter().any(runs_code),
                _ => {}
            },
        }
    }
}

/// The places in a function that read, bind or move each local, or may bind a global variable. Its
/// statements are numbered in the order of the walk, and after those of a block its result, so that a
/// statement and all inside it are a span of numbers.
#[derive(Default)]
struct Sites {
    /// By number: for a statement its block, its place there and the end of its span.
    stmts: Vec<(usize, u32, u32)>,
    /// By number, the local of the closure the place is in.
    inside: Vec<Option<LocalId>>,
    /// The number of each statement, by its place.
    number: crate::hash::FastMap<usize, u32>,
    /// Each local with the places that read it, and which of the atoms read there it is; a closure reads
    /// what it copies.
    reads: Vec<(LocalId, u32, u32)>,
    /// Those bound as `walk::any_bound` meets them.
    bound: Vec<(LocalId, u32)>,
    moved: Vec<(LocalId, u32)>,
    sets: Vec<u32>,
    loops: Vec<u32>,
}

impl Sites {
    /// Those of `f`, `sets` whether a statement itself may bind a global variable.
    fn of(f: &FnDef, sets: &dyn Fn(&Stmt) -> bool) -> Sites {
        let mut w = Sites::default();
        w.block(&f.body, None, sets);
        w.reads.sort_unstable();
        w.bound.sort_unstable();
        w.moved.sort_unstable();
        w
    }

    fn place(&mut self, of: (usize, u32, u32), inside: Option<LocalId>) -> u32 {
        self.stmts.push(of);
        self.inside.push(inside);
        self.stmts.len() as u32 - 1
    }

    fn block(&mut self, b: &Block, inside: Option<LocalId>, sets: &dyn Fn(&Stmt) -> bool) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.block(b, inside, sets));
        }
        for (i, s) in b.stmts.iter().enumerate() {
            let at = self.place((std::ptr::from_ref(b) as usize, i as u32, 0), inside);
            self.number.insert(std::ptr::from_ref(s) as usize, at);
            let mut k = 0;
            let mut read = |a: &Atom| {
                if let Atom::Local(l) = a {
                    self.reads.push((*l, at, k));
                }
                k += 1;
            };
            match &s.kind {
                StmtKind::Let(_, r) | StmtKind::Do(r) => walk::atoms(r, &mut read),
                StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => read(a),
            }
            self.bound.extend(walk::defines(s).map(|l| (l, at)));
            self.moved.extend(s.moves.iter().map(|l| (*l, at)));
            if sets(s) {
                self.sets.push(at);
            }
            if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
                let mut inside = inside;
                match r {
                    Rhs::Case(c) => self.bound.extend(c.arms.iter().filter_map(|a| a.bind).map(|l| (l, at))),
                    Rhs::Closure(_) => inside = walk::defines(s).next(),
                    Rhs::Field(Field { on: Atom::Local(y), takes: true, .. }) => self.moved.push((*y, at)),
                    Rhs::Call(Call { tail: Tail::Loop { .. }, .. }) | Rhs::Builtin(BuiltinCall { tail: true, .. }) => self.loops.push(at),
                    _ => {}
                }
                walk::blocks(r).for_each(|b| self.block(b, inside, sets));
            }
            self.stmts[at as usize].2 = self.stmts.len() as u32;
        }
        let at = self.place((0, 0, 0), inside);
        if let Atom::Local(l) = b.ret {
            self.reads.push((l, at, 0));
            if b.moves_ret {
                self.moved.push((l, at));
            }
        }
    }

    /// The span of `s`.
    fn span(&self, s: &Stmt) -> std::ops::Range<u32> {
        let at = self.number[&(std::ptr::from_ref(s) as usize)];
        at..self.stmts[at as usize].2
    }

    /// Whether `places` has `l` in `span`.
    fn has(places: &[(LocalId, u32)], l: LocalId, span: &std::ops::Range<u32>) -> bool {
        places.get(places.partition_point(|p| *p < (l, span.start))).is_some_and(|p| p.0 == l && p.1 < span.end)
    }

    fn within(places: &[u32], span: &std::ops::Range<u32>) -> bool {
        places.get(places.partition_point(|p| *p < span.start)).is_some_and(|p| *p < span.end)
    }

    fn reads(&self, l: LocalId) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.reads[self.reads.partition_point(|r| r.0 < l)..].iter().take_while(move |r| r.0 == l).map(|r| (r.1, r.2))
    }

    fn read_at(&self, l: LocalId, at: u32) -> bool {
        self.reads.get(self.reads.partition_point(|r| *r < (l, at, 0))).is_some_and(|r| (r.0, r.1) == (l, at))
    }

    fn bound(&self, l: LocalId) -> impl Iterator<Item = u32> + '_ {
        self.bound[self.bound.partition_point(|b| b.0 < l)..].iter().take_while(move |b| b.0 == l).map(|b| b.1)
    }

    /// `places`, and in order those that read a closure whose body has one of them, and so on.
    fn run(&self, mut places: Vec<u32>) -> Vec<u32> {
        let (mut k, mut met) = (0, FxHashSet::default());
        while k < places.len() {
            let mut at = self.inside[places[k] as usize];
            while let Some(c) = at.filter(|c| met.insert(*c)) {
                places.extend(self.reads(c).map(|r| r.0));
                at = self.bound(c).next().and_then(|b| self.inside[b as usize]);
            }
            k += 1;
        }
        places.sort_unstable();
        places
    }
}

/// Marks `in_place` the copies `let x = y` and global reads `let x = global` of `f` whose `x` is
/// read once, by a later statement of the same block that borrows it there: a call of a builtin
/// or a function, a case on `x` or an unpack of it; or, for a copy of a parameter, a self tail call handing it on
/// as it is (`handed_on`); or, for a copy of a function value, an application of it. The
/// statements in between neither bind nor move `y`, or for a global
/// cannot bind a global variable. A copy is not made where the copy is the last read of `y`, and
/// the statement reading `x` does not read `y`. A global is borrowed where nothing in that
/// statement can bind a global variable: a builtin given only closures
/// that cannot and dictionaries of traits whose methods are all `@pure`, a function that borrows
/// `x` (`lends`) and cannot bind one (`binds`), or a case where no code binds one, and the statement makes no self tail call, which would leave the borrow.
fn in_place(f: &mut FnDef, takes: &[Vec<bool>], lends: &[Vec<bool>], binds: &Bound) {
    let (_, closures_may, _) = binds.of(f);
    let sites = std::cell::OnceCell::new();
    let sites = || {
        sites.get_or_init(|| {
            Sites::of(f, &|s| binds.stmt(f, s, &closures_may))
        })
    };
    let assigned = std::cell::RefCell::new(crate::hash::FastMap::<LocalId, Vec<u32>>::default());
    // Whether running what is in `span` may bind `y`, also by a closure it runs.
    let assigns = |y: LocalId, span: &std::ops::Range<u32>| Sites::within(assigned.borrow_mut().entry(y).or_insert_with(|| sites().run(sites().bound(y).collect())), span);
    let quiets = std::cell::RefCell::new(crate::hash::FastMap::<u32, bool>::default());
    let mut reads = vec![0u32; f.locals.len()];
    let mut captured = vec![false; f.locals.len()];
    count_reads(&f.body, &mut reads, &mut captured);
    let handed = handed_on(f, &reads, &captured);
    let taken = taken(f, takes);
    let mut bound = vec![0u32; f.locals.len()];
    count_binds(&f.body, &mut bound);
    let mut in_closures = vec![false; f.locals.len()];
    closure_reads(&f.body, false, &mut in_closures);
    let mut moved = vec![0u32; f.locals.len()];
    walk_stmts(&f.body, &mut |s| {
        s.moves.iter().for_each(|l| moved[*l as usize] += 1);
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).filter(|b| b.moves_ret).for_each(|b| {
                if let Atom::Local(l) = b.ret {
                    moved[l as usize] += 1;
                }
            });
        }
    });
    if f.body.moves_ret
        && let Atom::Local(l) = f.body.ret
    {
        moved[l as usize] += 1;
    }
    let held = |l: LocalId| {
        let x = &f.locals[l as usize];
        !x.shared && !is_word(&x.ty) && !matches!(x.ty, Ty::Fn(..))
    };
    let shared = |l: LocalId| {
        let x = &f.locals[l as usize];
        x.shared && !is_word(&x.ty) && !matches!(x.ty, Ty::Fn(..))
    };
    let mut closures: crate::hash::FastMap<LocalId, &Closure> = Default::default();
    collect_closures(&f.body, &mut closures);
    let params: Vec<LocalId> = f.params.iter().map(|q| q.local).collect();
    // A function value: applying a copy of it applies it, which a closure run by reference is not.
    let value_fn = |y: LocalId| {
        matches!(f.locals[y as usize].ty, Ty::Fn(..)) && bound[y as usize] == 1 && !params.contains(&y) && closures.get(&y).is_none_or(|c| c.kind == ClosureKind::Copy)
    };
    let quiet = |a: &Atom| match a {
        Atom::Local(l) if matches!(f.locals[*l as usize].ty, Ty::Fn(..)) => closures_may[*l as usize] == Some(false),
        _ => true,
    };
    let mut marks = Vec::new();
    mark_in_place(&f.body, &mut |b: &Block, i: usize| {
        let s = &b.stmts[i];
        if let StmtKind::Let(x, Rhs::Atom(Atom::Local(y))) = &s.kind
            && value_fn(*y)
            && bound[*x as usize] == 1
            && reads[*x as usize] == 1
            && !captured[*x as usize]
            && let Some((at, 0)) = sites().reads(*x).next()
            && let (of, k, _) = sites().stmts[at as usize]
            && of == std::ptr::from_ref(b) as usize
            && let StmtKind::Let(_, Rhs::Apply(_)) | StmtKind::Do(Rhs::Apply(_)) = &b.stmts[k as usize].kind
        {
            return true;
        }
        // A copy nothing takes reads its source where it is read, unless something else moves it.
        if let StmtKind::Let(x, Rhs::Atom(Atom::Local(y))) = &s.kind
            && held(*x)
            && held(*y)
            && !taken.contains(x)
            && bound[*x as usize] == 1
            && bound[*y as usize] <= 1
            && !captured[*x as usize]
            && !in_closures[*x as usize]
            && moved[*y as usize] == u32::from(s.moves.contains(y))
        {
            return true;
        }
        let (x, global, from) = match &s.kind {
            StmtKind::Let(x, Rhs::Global(..)) => (*x, true, None),
            StmtKind::Let(x, Rhs::Atom(Atom::Local(y))) if !s.moves.contains(y) && !s.take && (held(*y) || shared(*y)) => (*x, false, Some(*y)),
            _ => return false,
        };
        if handed.contains_key(&x) {
            return true;
        }

        if !held(x) || captured[x as usize] || reads[x as usize] != 1 {
            return false;
        }
        let Some((at, nth)) = sites().reads(x).next() else { return false };
        let (of, k, end) = sites().stmts[at as usize];
        if of != std::ptr::from_ref(b) as usize {
            return false;
        }
        let next = &b.stmts[k as usize];
        // A read of the variable taken out before `next` leaves nothing to borrow there.
        let taken = |t: &Stmt| {
            t.take
                && match (&s.kind, &t.kind) {
                    (StmtKind::Let(_, Rhs::Global(g)), StmtKind::Let(_, Rhs::Global(h))) => g == h,
                    (_, StmtKind::Let(_, Rhs::Atom(a))) => from.is_some_and(|y| *a == Atom::Local(y)),
                    _ => false,
                }
        };
        if (global || from.is_some_and(shared)) && b.stmts[i + 1..k as usize].iter().any(taken) {
            return false;
        }
        let (between, inner) = (sites().span(s).end..at, at..end);
        match from {
            Some(y) => {
                if sites().read_at(y, at) || Sites::has(&sites().bound, y, &between) || Sites::has(&sites().moved, y, &between) {
                    return false;
                }
                // What `next` lends of `y` is read after it, or in its arms.
                let again = match &next.kind {
                    StmtKind::Unpack(..) => !next.lends.is_empty() && (bound[y as usize] > 1 || moved[y as usize] > 0),
                    StmtKind::Let(_, Rhs::Case(c)) | StmtKind::Do(Rhs::Case(c)) if c.arms.iter().any(|a| a.own == Own::Borrow) => {
                        Sites::has(&sites().bound, y, &inner) || Sites::has(&sites().moved, y, &inner)
                    }
                    _ => false,
                };
                if again {
                    return false;
                }
                // A shared local is borrowed in its cell while `next` runs, which then must not assign it.
                if shared(y) && (!matches!(&next.kind, StmtKind::Let(_, Rhs::Builtin(_) | Rhs::Call(_)) | StmtKind::Do(Rhs::Builtin(_) | Rhs::Call(_))) || assigns(y, &(between.start..end))) {
                    return false;
                }
            }
            None if (f.loops && Sites::within(&sites().loops, &inner)) || Sites::within(&sites().sets, &between) => return false,
            None => {}
        }
        let r = match &next.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => r,
            StmtKind::Unpack(..) => return !global,
            StmtKind::SetGlobal(..) => return false,
        };
        match r {
            Rhs::Builtin(c) => !global || !binds.any || *quiets.borrow_mut().entry(at).or_insert_with(|| c.args.iter().chain(&c.last).all(quiet) && !c.dicts.iter().any(runs_code)),
            Rhs::Case(_) => !global || !binds.any,
            Rhs::Call(c) if c.tail == Tail::No => {
                !global || (!binds.fns[c.f as usize] && lends[c.f as usize].get(nth as usize) == Some(&true))
            }
            _ => false,
        }
    }, &mut marks);
    let mut marks = marks.into_iter();
    put_in_place(&mut f.body, &mut marks);
}

/// Marks in `out` each local a closure in `b`, or where `inside` one `b` itself, reads.
fn closure_reads(b: &Block, inside: bool, out: &mut [bool]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| closure_reads(b, inside, out));
    }
    let mark = |a: &Atom, out: &mut [bool]| {
        if let Atom::Local(l) = a {
            out[*l as usize] |= inside;
        }
    };
    mark(&b.ret, out);
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut |a| mark(a, out));
                let inside = inside || matches!(r, Rhs::Closure(_));
                walk::blocks(r).for_each(|b| closure_reads(b, inside, out));
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => mark(a, out),
        }
    }
}

/// Marks a move of each shared local, not a word or a function, at its last read in `f`: a
/// copy `let x = y` of the body's own statements after which nothing reads or binds `y`, or
/// runs a closure that may. Not in a function that loops.
fn shared_moves(f: &mut FnDef) {
    if f.loops {
        return;
    }
    let shared: Vec<LocalId> = (0..).zip(&f.locals).filter(|(_, l)| l.shared && !is_word(&l.ty) && !matches!(l.ty, Ty::Fn(..))).map(|(y, _)| y).collect();
    if shared.is_empty() {
        return;
    }
    let sites = Sites::of(f, &|_| false);
    let ends: Vec<u32> = f.body.stmts.iter().map(|s| sites.span(s).end).collect();
    let mut at = Vec::new();
    for y in shared {
        let touched = sites.run(sites.bound(y).chain(sites.reads(y).map(|r| r.0)).collect());
        let i = touched.last().map_or(ends.len(), |last| ends.partition_point(|end| end <= last));
        // The result of the body is past its statements.
        if i < ends.len() && matches!(&f.body.stmts[i].kind, StmtKind::Let(_, Rhs::Atom(Atom::Local(z))) if *z == y) {
            at.push((i, y));
        }
    }
    for (i, y) in at {
        f.body.stmts[i].moves.push(y);
    }
}

/// Whether `s` reads or binds `y`, inside its blocks and the closures it runs too.
pub(super) fn touches(s: &Stmt, y: LocalId, closures: &crate::hash::FastMap<LocalId, &Closure>, seen: &mut Vec<LocalId>) -> bool {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| touches(s, y, closures, seen));
    }
    if walk::any_bound(s, &mut |l| l == y) {
        return true;
    }
    let r = match &s.kind {
        StmtKind::Let(_, r) | StmtKind::Do(r) => r,
        StmtKind::Unpack(_, a) | StmtKind::SetGlobal(_, a) => return *a == Atom::Local(y),
    };
    let mut hit = false;
    let mut run = Vec::new();
    walk::atoms(r, &mut |a| {
        if let Atom::Local(l) = a {
            hit |= *l == y;
            if closures.contains_key(l) && !seen.contains(l) {
                run.push(*l);
            }
        }
    });
    seen.extend(&run);
    let block = |b: &Block, seen: &mut Vec<LocalId>| b.ret == Atom::Local(y) || b.stmts.iter().any(|s| touches(s, y, closures, seen));
    hit || run.iter().any(|l| block(&closures[l].body, seen)) || walk::blocks(r).any(|b| block(b, seen))
}

/// The closures bound in `b` and the blocks inside it, by the local each is bound to.
pub(crate) fn collect_closures<'a>(b: &'a Block, out: &mut crate::hash::FastMap<LocalId, &'a Closure>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| collect_closures(b, out));
    }
    for s in &b.stmts {
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            if let (StmtKind::Let(l, _), Rhs::Closure(c)) = (&s.kind, r) {
                out.insert(*l, c);
            }
            walk::blocks(r).for_each(|b| collect_closures(b, out));
        }
    }
}

/// The copies `let x = q` of a value parameter or the input `q` of `f`, which its body never
/// binds, whose one read hands `x` to a self tail call in the place of `q`: the call hands `q`
/// on as it is.
fn handed_on(f: &FnDef, reads: &[u32], captured: &[bool]) -> BTreeMap<LocalId, LocalId> {
    let params: Vec<LocalId> = f.params.iter().map(|q| q.local).chain(f.input).collect();
    let mut param = vec![false; f.locals.len()];
    params.iter().for_each(|q| param[*q as usize] = true);
    let mut bound = vec![0u32; f.locals.len()];
    count_binds(&f.body, &mut bound);
    let mut copies: crate::hash::FastMap<LocalId, LocalId> = Default::default();
    let mut out = BTreeMap::new();
    walk_stmts(&f.body, &mut |s| match &s.kind {
        StmtKind::Let(x, Rhs::Atom(Atom::Local(q))) if param[*q as usize] && bound[*q as usize] == 0 && bound[*x as usize] == 1 && reads[*x as usize] == 1 && !captured[*x as usize] => {
            copies.insert(*x, *q);
        }
        StmtKind::Let(_, Rhs::Call(c)) | StmtKind::Do(Rhs::Call(c)) if matches!(c.tail, Tail::Loop { .. }) => {
            for (q, a) in params.iter().zip(c.args.iter().chain([&c.input])) {
                if let Atom::Local(x) = a
                    && copies.get(x) == Some(q)
                {
                    out.insert(*x, *q);
                }
            }
        }
        _ => {}
    });
    out
}

/// `f` on each statement of `b` and the blocks inside it, in order.
fn walk_stmts(b: &Block, f: &mut dyn FnMut(&Stmt)) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| walk_stmts(b, f));
    }
    for s in &b.stmts {
        f(s);
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| walk_stmts(b, f));
        }
    }
}

/// The reads of each local in `b`, inside its blocks and closures too, a block's result
/// included; and the locals a closure copies.
fn count_reads(b: &Block, reads: &mut [u32], captured: &mut [bool]) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| count_reads(b, reads, captured));
    }
    for s in &b.stmts {
        let mut add = |a: &Atom| {
            if let Atom::Local(l) = a {
                reads[*l as usize] += 1;
            }
        };
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut add);
                if let Rhs::Closure(c) = r {
                    c.captures.iter().for_each(|(o, _)| captured[*o as usize] = true);
                }
                walk::blocks(r).for_each(|b| count_reads(b, reads, captured));
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => add(a),
        }
    }
    if let Atom::Local(l) = b.ret {
        reads[l as usize] += 1;
    }
}

/// `is` on each statement of `b` and the blocks inside it, in order, its answers put in `out`.
fn mark_in_place(b: &Block, is: &mut dyn FnMut(&Block, usize) -> bool, out: &mut Vec<bool>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| mark_in_place(b, is, out));
    }
    for (i, s) in b.stmts.iter().enumerate() {
        out.push(is(b, i));
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind {
            walk::blocks(r).for_each(|b| mark_in_place(b, is, out));
        }
    }
}

fn put_in_place(b: &mut Block, marks: &mut impl Iterator<Item = bool>) {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| put_in_place(b, marks));
    }
    for s in &mut b.stmts {
        s.in_place = marks.next().unwrap_or(false);
        if let StmtKind::Let(_, r) | StmtKind::Do(r) = &mut s.kind {
            walk::blocks_mut(r).for_each(|b| put_in_place(b, marks));
        }
    }
}
