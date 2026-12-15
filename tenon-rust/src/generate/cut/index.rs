//! The places of a function's code numbered in one walk, and where each local is read, bound and
//! moved, so that what a part of the code reads is found without walking it again.

use rustc_hash::{FxHashMap, FxHashSet};
use tenon_lang::ir::*;
use super::Item;

/// The locals some code reads, in its blocks too, those it may move and those it binds.
#[derive(Default)]
pub(super) struct Reads {
    pub(super) used: FxHashSet<LocalId>,
    pub(super) moved: FxHashSet<LocalId>,
    pub(super) bound: FxHashSet<LocalId>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Read,
    Bind,
    Move,
}

/// A statement takes one place for what it reads and moves, then those of its blocks, then one for
/// what it binds; an arm of a case one for what it binds before its block; a block those of its
/// statements and one for its value.
pub(super) struct Index {
    stmts: FxHashMap<usize, (u32, u32)>,
    blocks: FxHashMap<usize, (u32, u32)>,
    events: Vec<(u32, LocalId, Kind)>,
    reads: Vec<Vec<u32>>,
    binds: Vec<Vec<u32>>,
    moves: Vec<Vec<u32>>,
    /// The places of the statement binding each closure.
    defs: FxHashMap<LocalId, (u32, u32)>,
    /// The same places with the closure, by where they start.
    closures: Vec<(u32, u32, LocalId)>,
    alias: FxHashMap<LocalId, LocalId>,
    at: u32,
}

impl Index {
    /// The index of `f`'s code, a read of a copy read in place (`alias`) a read of what it copies too.
    pub(super) fn of(f: &FnDef, alias: &FxHashMap<LocalId, LocalId>) -> Index {
        let n = f.locals.len();
        let mut ix = Index {
            stmts: FxHashMap::default(),
            blocks: FxHashMap::default(),
            events: Vec::new(),
            reads: vec![Vec::new(); n],
            binds: vec![Vec::new(); n],
            moves: vec![Vec::new(); n],
            defs: FxHashMap::default(),
            closures: Vec::new(),
            alias: alias.clone(),
            at: 0,
        };
        ix.block(&f.body);
        ix.closures.sort_unstable();
        ix
    }

    fn add(&mut self, l: LocalId, k: Kind) {
        let list = match k {
            Kind::Read => &mut self.reads,
            Kind::Bind => &mut self.binds,
            Kind::Move => &mut self.moves,
        };
        if list[l as usize].last() != Some(&self.at) {
            list[l as usize].push(self.at);
            self.events.push((self.at, l, k));
        }
    }

    fn read(&mut self, a: &Atom) {
        let Atom::Local(mut l) = *a else { return };
        self.add(l, Kind::Read);
        while let Some(y) = self.alias.get(&l).copied() {
            l = y;
            self.add(l, Kind::Read);
        }
    }

    fn block(&mut self, b: &Block) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.block(b));
        }
        let start = self.at;
        b.stmts.iter().for_each(|s| self.stmt(s));
        self.read(&b.ret);
        if let (Atom::Local(l), true) = (&b.ret, b.moves_ret) {
            let l = *l;
            self.add(l, Kind::Move);
        }
        self.at += 1;
        self.blocks.insert(std::ptr::from_ref(b).addr(), (start, self.at));
    }

    fn stmt(&mut self, s: &Stmt) {
        let start = self.at;
        s.moves.iter().for_each(|l| self.add(*l, Kind::Move));
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut |a| self.read(a));
                self.at += 1;
                if let Rhs::Case(c) = r {
                    for a in &c.arms {
                        if let Some(l) = a.bind {
                            self.add(l, Kind::Bind);
                            self.at += 1;
                        }
                        self.block(&a.body);
                    }
                } else {
                    walk::blocks(r).for_each(|b| self.block(b));
                }
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => {
                self.read(a);
                self.at += 1;
            }
        }
        walk::defines(s).for_each(|l| self.add(l, Kind::Bind));
        self.at += 1;
        self.stmts.insert(std::ptr::from_ref(s).addr(), (start, self.at));
        if let StmtKind::Let(l, Rhs::Closure(_)) = &s.kind {
            self.defs.insert(*l, (start, self.at));
            self.closures.push((start, self.at, *l));
        }
    }

    pub(super) fn block_end(&self, b: &Block) -> u32 {
        self.blocks[&std::ptr::from_ref(b).addr()].1
    }

    /// The first place of item `k` of `items` of `b`, that of the block's value for the end.
    pub(super) fn start(&self, items: &[Item], k: usize, b: &Block) -> u32 {
        match items.get(k) {
            None => self.block_end(b) - 1,
            Some(Item::Stmt(s)) => self.stmts[&std::ptr::from_ref(*s).addr()].0,
            Some(Item::Open(inner)) => self.blocks[&std::ptr::from_ref(*inner).addr()].0 - 1,
            Some(Item::Close(_, inner)) => self.block_end(inner) - 1,
        }
    }

    /// The place after item `k`.
    pub(super) fn end(&self, items: &[Item], k: usize, b: &Block) -> u32 {
        match items.get(k) {
            None => self.block_end(b),
            Some(Item::Stmt(s)) => self.stmts[&std::ptr::from_ref(*s).addr()].1,
            Some(Item::Open(inner)) => self.blocks[&std::ptr::from_ref(*inner).addr()].0,
            Some(Item::Close(_, inner)) => self.block_end(inner) + 1,
        }
    }

    /// The locals read, moved and bound at the places `lo..hi`, and the closures there whose
    /// statements `skip` leaves out, which the caller counts as a whole.
    pub(super) fn scan(&self, lo: u32, hi: u32, skip: &dyn Fn(LocalId) -> bool) -> (Reads, Vec<LocalId>) {
        let mut r = Reads::default();
        let mut skipped = Vec::new();
        let (mut at, mut k) = (lo, self.closures.partition_point(|c| c.0 < lo));
        loop {
            while k < self.closures.len() && (self.closures[k].0 < at || !skip(self.closures[k].2)) && self.closures[k].0 < hi {
                k += 1;
            }
            let stop = self.closures.get(k).map_or(hi, |c| c.0.min(hi));
            let from = self.events.partition_point(|e| e.0 < at);
            for &(_, l, kind) in self.events[from..].iter().take_while(|e| e.0 < stop) {
                match kind {
                    Kind::Read => r.used.insert(l),
                    Kind::Move => r.moved.insert(l),
                    Kind::Bind => r.bound.insert(l),
                };
            }
            if stop == hi {
                return (r, skipped);
            }
            skipped.push(self.closures[k].2);
            at = self.closures[k].1;
            k += 1;
        }
    }

    fn any(list: &[u32], lo: u32, hi: u32) -> bool {
        let k = list.partition_point(|p| *p < lo);
        k < list.len() && list[k] < hi
    }

    pub(super) fn read_in(&self, l: LocalId, lo: u32, hi: u32) -> bool {
        Index::any(&self.reads[l as usize], lo, hi)
    }

    /// What of `ls` is read, moved and bound at the places `lo..hi`.
    pub(super) fn reads_of(&self, ls: impl IntoIterator<Item = LocalId>, lo: u32, hi: u32) -> Reads {
        let mut r = Reads::default();
        for l in ls {
            let i = l as usize;
            if [&self.reads[i], &self.moves[i], &self.binds[i]].iter().all(|list| list.last().is_none_or(|p| *p < lo)) {
                continue;
            }
            for (list, set) in [(&self.reads[i], &mut r.used), (&self.moves[i], &mut r.moved), (&self.binds[i], &mut r.bound)] {
                if Index::any(list, lo, hi) {
                    set.insert(l);
                }
            }
        }
        r
    }

    /// Whether the places `lo..hi` move the value of `l` after they last bind it, so that no code
    /// after them reads it before binding it again.
    pub(super) fn moved_last(&self, l: LocalId, lo: u32, hi: u32) -> bool {
        let last = |list: &[u32]| list[..list.partition_point(|p| *p < hi)].last().copied().filter(|p| *p >= lo);
        last(&self.moves[l as usize]) > last(&self.binds[l as usize])
    }

    /// Whether the places `lo..hi` read `l` before any of them binds it.
    pub(super) fn read_first(&self, l: LocalId, lo: u32, hi: u32) -> bool {
        let first = |list: &[u32]| list.get(list.partition_point(|p| *p < lo)).copied().filter(|p| *p < hi);
        first(&self.reads[l as usize]).is_some_and(|r| first(&self.binds[l as usize]).is_none_or(|b| r < b))
    }

    /// The last place reading `l`.
    pub(super) fn last_read(&self, l: LocalId) -> u32 {
        self.reads[l as usize].last().copied().unwrap_or(0)
    }

    /// Whether the statement binding the closure `x` reads `l`.
    pub(super) fn def_reads(&self, x: LocalId, l: LocalId) -> bool {
        self.defs.get(&x).is_some_and(|&(lo, hi)| self.read_in(l, lo, hi))
    }
}
