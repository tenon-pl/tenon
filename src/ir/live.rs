//! The set of locals read after a place, as `own` and `borrow` walk a function backward. Each arm
//! of a case starts from the set after the case, and what it adds is in the set before the case;
//! each closure's body starts from a clear set of its own, undone after it. An entry is the epoch
//! it was put in: the epochs of a case's arms walked so far are out of the set while its next arm
//! is walked, so what an arm adds stays where it is and is never put in again around it. Only what
//! an arm or a body changes at its own level is put back at its end, each change through the chain
//! of what each local's entry was before (`hist`).

use super::LocalId;

const NONE: u32 = u32::MAX;

enum Open {
    Case,
    Arm(Marks),
    /// A walk all of whose changes are undone at its end.
    Whole(Marks, usize),
}

/// Where an arm or a whole walk starts.
struct Marks {
    touched: usize,
    hist: u32,
    base: u32,
    bases: usize,
    start: u32,
}

pub(super) struct Set {
    /// The epoch of each local's entry, 0 for none.
    at: Vec<u32>,
    /// The place in `hist` of what each local's entry was before it changed in an open arm or
    /// whole walk, `NONE` for none.
    prev: Vec<u32>,
    hist: Vec<(u32, u32)>,
    /// The locals changed by the innermost open arm or whole walk itself.
    touched: Vec<LocalId>,
    /// The locals an arm inside a whole walk left in the set, which the walk puts back.
    kept: Vec<LocalId>,
    epoch: u32,
    /// An entry of an epoch below it is out of the set (`clear`).
    base: u32,
    /// The bases raised, each with the depth in `opens` of the arm or whole walk whose end lowers it,
    /// `NONE` for none.
    bases: Vec<(u32, u32)>,
    /// For each open case, the epochs of its arms walked so far, and its depth in `opens`.
    hidden: Vec<(u32, u32)>,
    cases: Vec<u32>,
    /// The epochs of an arm before a `clear` in it, never in the set again.
    dead: Vec<(u32, u32)>,
    opens: Vec<Open>,
    wholes: u32,
}

/// The range of `rs`, sorted and apart, that holds `e`.
fn find(rs: &[(u32, u32)], e: u32) -> Option<usize> {
    if rs.last().is_none_or(|r| e >= r.1) {
        return None;
    }
    let i = rs.partition_point(|r| r.0 <= e);
    (i > 0 && e < rs[i - 1].1).then(|| i - 1)
}

impl Set {
    pub(super) fn new(n: usize) -> Set {
        Set { at: vec![0; n], prev: vec![NONE; n], hist: Vec::new(), touched: Vec::new(), kept: Vec::new(), epoch: 1, base: 1, bases: Vec::new(), hidden: Vec::new(), cases: Vec::new(), dead: Vec::new(), opens: Vec::new(), wholes: 0 }
    }

    fn seen(&self, e: u32, base: u32) -> bool {
        e >= base && find(&self.hidden, e).is_none() && find(&self.dead, e).is_none()
    }

    pub(super) fn has(&self, l: LocalId) -> bool {
        self.seen(self.at[l as usize], self.base)
    }

    fn set(&mut self, l: LocalId, e: u32) {
        if self.opens.len() > self.cases.len() {
            self.hist.push((self.at[l as usize], self.prev[l as usize]));
            self.prev[l as usize] = (self.hist.len() - 1) as u32;
            self.touched.push(l);
        }
        self.at[l as usize] = e;
    }

    pub(super) fn add(&mut self, l: LocalId) {
        if !self.has(l) {
            self.set(l, self.epoch);
        }
    }

    pub(super) fn remove(&mut self, l: LocalId) {
        if self.has(l) {
            self.set(l, 0);
        }
    }

    /// Takes everything out, until the innermost open arm or whole walk ends.
    pub(super) fn clear(&mut self) {
        self.epoch += 1;
        let depth = self.opens.iter().rposition(|o| !matches!(o, Open::Case)).map_or(NONE, |d| d as u32);
        if let Some(Open::Arm(m)) = self.opens.last() {
            let start = m.start;
            while self.dead.last().is_some_and(|d| d.0 >= start) {
                self.dead.pop();
            }
            self.dead.push((start, self.epoch));
        }
        match self.bases.last_mut() {
            Some(b) if b.1 == depth => b.0 = self.epoch,
            _ => self.bases.push((self.epoch, depth)),
        }
        self.base = self.epoch;
    }

    fn marks(&mut self) -> Marks {
        self.epoch += 1;
        Marks { touched: self.touched.len(), hist: self.hist.len() as u32, base: self.base, bases: self.bases.len(), start: self.epoch }
    }

    pub(super) fn case(&mut self) {
        self.epoch += 1;
        self.hidden.push((self.epoch, self.epoch));
        self.cases.push(self.opens.len() as u32);
        self.opens.push(Open::Case);
    }

    /// Starts an arm of the innermost open case.
    pub(super) fn arm(&mut self) {
        let m = self.marks();
        self.hidden.last_mut().expect("an open case").1 = m.start;
        self.opens.push(Open::Arm(m));
    }

    /// Ends an arm: what it put in that is still in stays, out of the set until its case ends; all
    /// else it changed is put back, those locals added to `back`.
    pub(super) fn end_arm(&mut self, back: &mut Vec<LocalId>) {
        let Some(Open::Arm(m)) = self.opens.pop() else { panic!("an open arm") };
        for i in m.touched..self.touched.len() {
            let l = self.touched[i];
            let Some(first) = self.first(l, m.hist) else { continue };
            let (was, before) = self.hist[first];
            if !self.seen(was, m.base) && self.has(l) {
                let top = self.prev[l as usize] as usize;
                self.hist[top] = (was, before);
                if self.wholes > 0 {
                    self.kept.push(l);
                }
            } else {
                self.at[l as usize] = was;
                self.prev[l as usize] = before;
                back.push(l);
            }
        }
        self.close(&m);
    }

    /// Hides the arms of the innermost open case, all walked, while their statement is.
    pub(super) fn shut(&mut self) {
        self.epoch += 1;
        self.hidden.last_mut().expect("an open case").1 = self.epoch;
    }

    /// Whether `l` is in the set by an arm of the innermost open case, `shut`.
    pub(super) fn by_arms(&self, l: LocalId) -> bool {
        let (lo, hi) = *self.hidden.last().expect("an open case");
        (lo..hi).contains(&self.at[l as usize])
    }

    /// Ends the innermost open case: what its arms put in is in the set.
    pub(super) fn end_case(&mut self) {
        let Some(Open::Case) = self.opens.pop() else { panic!("an open case") };
        self.hidden.pop();
        self.cases.pop();
        self.epoch += 1;
    }

    /// Starts a walk all of whose changes `end_whole` undoes.
    pub(super) fn whole(&mut self) {
        let m = self.marks();
        self.wholes += 1;
        self.opens.push(Open::Whole(m, self.kept.len()));
    }

    /// Puts back all the walk changed, adding those locals to `back`.
    pub(super) fn end_whole(&mut self, back: &mut Vec<LocalId>) {
        let Some(Open::Whole(m, kept)) = self.opens.pop() else { panic!("an open whole walk") };
        self.wholes -= 1;
        let mut undo = |s: &mut Set, l: LocalId| {
            if let Some(first) = s.first(l, m.hist) {
                (s.at[l as usize], s.prev[l as usize]) = s.hist[first];
                back.push(l);
            }
        };
        for i in m.touched..self.touched.len() {
            undo(self, self.touched[i]);
        }
        for i in kept..self.kept.len() {
            undo(self, self.kept[i]);
        }
        self.kept.truncate(kept);
        self.hist.truncate(m.hist as usize);
        self.close(&m);
    }

    fn close(&mut self, m: &Marks) {
        self.touched.truncate(m.touched);
        self.base = m.base;
        self.bases.truncate(m.bases);
    }

    /// The oldest change of `l` at `from` or after in `hist`, by the chain of its entries.
    fn first(&self, l: LocalId, from: u32) -> Option<usize> {
        let mut i = self.prev[l as usize];
        if i == NONE || i < from {
            return None;
        }
        loop {
            let p = self.hist[i as usize].1;
            if p == NONE || p < from {
                return Some(i as usize);
            }
            i = p;
        }
    }

    /// How many cases, arms and whole walks are open.
    pub(super) fn depth(&self) -> usize {
        self.opens.len()
    }

    /// The depth in `opens` of what, when it ends, puts `l`, out of the set, in again unless it
    /// changes; `None` for nothing.
    pub(super) fn back_at(&self, l: LocalId) -> Option<usize> {
        let e = self.at[l as usize];
        if e == 0 || find(&self.dead, e).is_some() {
            return None;
        }
        let case = find(&self.hidden, e).map(|i| self.cases[i]);
        let base = self.bases.get(self.bases.partition_point(|b| b.0 <= e)).map(|b| b.1);
        match (case, base) {
            (_, Some(NONE)) | (None, None) => None,
            (Some(c), Some(b)) => Some(c.min(b) as usize),
            (Some(d), None) | (None, Some(d)) => Some(d as usize),
        }
    }
}
