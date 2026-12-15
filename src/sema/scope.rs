//! The value variables a position of the text sees, kept so that a `case` nested N deep costs
//! work in N, not N²: a name bound in a branch and visible after the `case` is not listed again
//! at each enclosing level; its group of names is joined to the enclosing level's instead.

use crate::sym::Sym;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Seen,
    Hidden,
    Gone,
}

/// The groups of one branch being read, or of the text outside every branch.
#[derive(Clone, Copy, Debug)]
struct Level {
    /// Names its own binds and patterns bound; they end with the branch.
    own: u32,
    /// Names `case`s read inside it keep, which outlive the branch.
    kept: u32,
    /// Names those `case`s keep only until this branch ends.
    once: u32,
}

/// A `case` being read.
pub(crate) struct Case {
    /// Holds the names its branches read so far keep after it, hidden until it ends.
    kept: u32,
    /// For each branch read so far, the names its walk reached, each with whether it is the
    /// body or its last step; placed when the `case` ends.
    found: Vec<Vec<(Sym, bool)>>,
}

impl Case {
    pub(crate) fn branches(&self) -> usize {
        self.found.len()
    }
}

/// Where `Values::truncate` goes back to.
#[derive(Clone, Copy)]
pub(crate) struct Mark {
    log: usize,
    groups: usize,
    levels: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Values {
    /// By name, its places: the group and the position in `log`, by position. A place that is
    /// gone, or hidden where a later hidden one is, is taken out when met (`has`).
    sites: RefCell<crate::hash::FastMap<Sym, Vec<(u32, u32)>>>,
    /// Union-find parent of each group; a root holds the state of all under it.
    up: Vec<Cell<u32>>,
    state: Vec<State>,
    log: Vec<Sym>,
    levels: Vec<Level>,
}

impl Values {
    fn group(&mut self, s: State) -> u32 {
        let g = self.up.len() as u32;
        self.up.push(Cell::new(g));
        self.state.push(s);
        g
    }

    fn level(&mut self) -> Level {
        Level { own: self.group(State::Seen), kept: self.group(State::Seen), once: self.group(State::Seen) }
    }

    /// The level being read, the text outside every branch made when first needed.
    fn top(&mut self) -> Level {
        if self.levels.is_empty() {
            let l = self.level();
            self.levels.push(l);
        }
        *self.levels.last().expect("a level")
    }

    fn root(&self, g: u32) -> u32 {
        let mut r = g;
        while self.up[r as usize].get() != r {
            r = self.up[r as usize].get();
        }
        let mut g = g;
        while g != r {
            let next = self.up[g as usize].get();
            self.up[g as usize].set(r);
            g = next;
        }
        r
    }

    /// Puts the group `g` under the root `into`.
    fn join(&mut self, g: u32, into: u32) {
        let r = self.root(g);
        if r != into {
            self.up[r as usize].set(into);
        }
    }

    fn add(&mut self, n: Sym, g: u32) {
        let at = self.log.len() as u32;
        self.log.push(n);
        self.sites.get_mut().entry(n).or_default().push((g, at));
    }

    /// Whether `n` is seen here. A hidden place is in a `case` being read, whose `kept` ends in
    /// the `kept` of every `case` around it, so a later hidden place is seen wherever an
    /// earlier one is: the earlier is dropped.
    pub(crate) fn has(&self, n: &Sym) -> bool {
        let mut sites = self.sites.borrow_mut();
        let Some(s) = sites.get_mut(n) else { return false };
        let (mut keep, mut hidden, mut seen) = (s.len(), false, false);
        while keep > 0 {
            let (g, _) = s[keep - 1];
            match self.state[self.root(g) as usize] {
                State::Seen => {
                    seen = true;
                    break;
                }
                State::Hidden if !hidden => hidden = true,
                _ => {
                    s.remove(keep - 1);
                }
            }
            keep -= 1;
        }
        seen
    }

    /// Binds `n` in the branch or text being read.
    pub(crate) fn push(&mut self, n: Sym) {
        let g = self.top().own;
        self.add(n, g);
    }

    /// The names seen here, each once, in no order.
    pub(crate) fn seen(&self) -> Vec<Sym> {
        let names: Vec<Sym> = self.sites.borrow().keys().copied().collect();
        names.into_iter().filter(|n| self.has(n)).collect()
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark { log: self.log.len(), groups: self.up.len(), levels: self.levels.len() }
    }

    pub(crate) fn truncate(&mut self, m: Mark) {
        let sites = self.sites.get_mut();
        while self.log.len() > m.log {
            let n = self.log.pop().expect("a place");
            let at = self.log.len() as u32;
            let Some(s) = sites.get_mut(&n) else { continue };
            if s.last().is_some_and(|(_, i)| *i == at) {
                s.pop();
            }
            if s.is_empty() {
                sites.remove(&n);
            }
        }
        self.up.truncate(m.groups);
        self.state.truncate(m.groups);
        self.levels.truncate(m.levels);
    }

    pub(crate) fn open_case(&mut self) -> Case {
        self.top();
        Case { kept: self.group(State::Hidden), found: Vec::new() }
    }

    pub(crate) fn open_branch(&mut self) {
        let l = self.level();
        self.levels.push(l);
    }

    /// Ends the branch read last of `case`; `found` are the names of the binds its walk reaches,
    /// each with whether it is the body or its last step.
    pub(crate) fn close_branch(&mut self, case: &mut Case, found: Vec<(Sym, bool)>) {
        let l = self.levels.pop().expect("a branch");
        self.state[l.own as usize] = State::Gone;
        self.state[l.once as usize] = State::Gone;
        self.join(l.kept, case.kept);
        case.found.push(found);
    }

    /// Ends `case`; `reached` tells for each branch whether the walk of an enclosing branch
    /// reaches its body itself, not only what is in it.
    pub(crate) fn close_case(&mut self, case: Case, reached: &[bool]) {
        let l = self.top();
        self.join(case.kept, l.kept);
        for (found, r) in case.found.into_iter().zip(reached) {
            for (n, last) in found {
                self.add(n, if last && !*r { l.once } else { l.kept });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: &str) -> Sym {
        Sym::of(n)
    }

    #[test]
    fn a_branch_sees_its_own_names_and_not_its_siblings() {
        let mut v = Values::default();
        v.push(s("top"));
        let mut c = v.open_case();
        v.open_branch();
        v.push(s("y"));
        assert!(v.has(&s("y")) && v.has(&s("top")));
        v.close_branch(&mut c, vec![(s("y"), false)]);
        v.open_branch();
        assert!(!v.has(&s("y")), "a sibling does not see it");
        v.push(s("u"));
        v.close_branch(&mut c, Vec::new());
        assert!(!v.has(&s("y")), "nor does the value of the case");
        v.close_case(c, &[true, true]);
        assert!(v.has(&s("y")), "a name the walk reaches is kept after the case");
        assert!(!v.has(&s("u")), "one it does not reach is not");
    }

    #[test]
    fn a_kept_name_passes_every_level_and_a_last_step_of_a_branch_not_reached_one() {
        let mut v = Values::default();
        let mut outer = v.open_case();
        v.open_branch();
        let mut inner = v.open_case();
        v.open_branch();
        v.close_branch(&mut inner, vec![(s("k"), false), (s("z"), true)]);
        v.close_case(inner, &[false]);
        assert!(v.has(&s("k")) && v.has(&s("z")));
        v.close_branch(&mut outer, Vec::new());
        v.close_case(outer, &[true]);
        assert!(v.has(&s("k")));
        assert!(!v.has(&s("z")), "the enclosing branch's walk does not reach it");
        assert_eq!(v.seen(), vec![s("k")]);
    }

    #[test]
    fn names_hidden_on_many_levels_are_seen_again_when_their_cases_end() {
        let mut v = Values::default();
        let mut open = Vec::new();
        for _ in 0..50 {
            let mut c = v.open_case();
            v.open_branch();
            v.push(s("y"));
            v.close_branch(&mut c, vec![(s("y"), false)]);
            v.open_branch();
            assert!(!v.has(&s("y")));
            open.push(c);
        }
        while let Some(mut c) = open.pop() {
            v.close_branch(&mut c, Vec::new());
            v.close_case(c, &[true, true]);
            assert!(v.has(&s("y")));
        }
    }

    #[test]
    fn truncate_forgets_what_came_after_the_mark() {
        let mut v = Values::default();
        v.push(s("a"));
        let m = v.mark();
        v.push(s("b"));
        let _ = v.open_case();
        v.open_branch();
        v.push(s("a"));
        v.push(s("c"));
        v.truncate(m);
        assert!(v.has(&s("a")) && !v.has(&s("b")) && !v.has(&s("c")));
        v.push(s("b"));
        assert!(v.has(&s("b")));
    }

    #[test]
    fn truncate_passes_places_taken_out_already() {
        let mut v = Values::default();
        let m = v.mark();
        let mut c = v.open_case();
        v.open_branch();
        v.push(s("y"));
        v.close_branch(&mut c, Vec::new());
        v.open_branch();
        assert!(!v.has(&s("y")), "the place that is gone is taken out");
        v.push(s("y"));
        v.truncate(m);
        assert!(!v.has(&s("y")));
    }
}
