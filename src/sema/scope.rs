//! The value variables a position of the text sees: each binding from where it is written to the
//! end of the run, and the names of the patterns of the `case` branches being read.

use crate::sym::Sym;

/// Where `Values::truncate` goes back to.
#[derive(Clone, Copy)]
pub(crate) struct Mark {
    log: usize,
    own: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Values {
    /// By name, how many of `log` and `own` hold it.
    count: crate::hash::FastMap<Sym, u32>,
    /// The names bound, in order.
    log: Vec<Sym>,
    /// The names the patterns of the branches being read bind, which end with their branch.
    own: Vec<Sym>,
}

impl Values {
    fn add(&mut self, n: Sym) {
        *self.count.entry(n).or_default() += 1;
    }

    fn take(&mut self, n: Sym) {
        let c = self.count.get_mut(&n).expect("a name seen");
        *c -= 1;
        if *c == 0 {
            self.count.remove(&n);
        }
    }

    /// Whether `n` is seen here.
    pub(crate) fn has(&self, n: &Sym) -> bool {
        self.count.contains_key(n)
    }

    /// Binds `n` for the rest of the run.
    pub(crate) fn push(&mut self, n: Sym) {
        self.log.push(n);
        self.add(n);
    }

    /// Binds `n`, a name of the pattern of the branch being read, until the branch ends.
    pub(crate) fn push_own(&mut self, n: Sym) {
        self.own.push(n);
        self.add(n);
    }

    /// The names seen here, each once, in no order.
    pub(crate) fn seen(&self) -> Vec<Sym> {
        self.count.keys().copied().collect()
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark { log: self.log.len(), own: self.own.len() }
    }

    pub(crate) fn truncate(&mut self, m: Mark) {
        while self.log.len() > m.log {
            let n = self.log.pop().expect("a name");
            self.take(n);
        }
        self.end_branch(m);
    }

    /// Ends a branch opened at `m`: the names of its pattern are no longer seen.
    pub(crate) fn end_branch(&mut self, m: Mark) {
        while self.own.len() > m.own {
            let n = self.own.pop().expect("a name");
            self.take(n);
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
    fn a_binding_is_seen_after_its_branch_and_a_pattern_name_is_not() {
        let mut v = Values::default();
        let m = v.mark();
        v.push_own(s("p"));
        v.push(s("y"));
        assert!(v.has(&s("p")) && v.has(&s("y")));
        v.end_branch(m);
        assert!(!v.has(&s("p")) && v.has(&s("y")));
        assert_eq!(v.seen(), vec![s("y")]);
    }

    #[test]
    fn truncate_forgets_what_came_after_the_mark() {
        let mut v = Values::default();
        v.push(s("a"));
        let m = v.mark();
        v.push(s("b"));
        v.push_own(s("a"));
        v.push(s("c"));
        v.truncate(m);
        assert!(v.has(&s("a")) && !v.has(&s("b")) && !v.has(&s("c")));
        v.push(s("b"));
        assert!(v.has(&s("b")));
    }
}
