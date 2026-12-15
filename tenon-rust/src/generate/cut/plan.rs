//! Where the statements of a block too wide for the Rust function being written are cut into parts
//! run one after another: a part may end only where the code after it reads nothing it binds that
//! it cannot give back, a reference or a closure run by reference, and no value a field is taken
//! out of.

use tenon_lang::ir::*;
use super::{Item, Items};
use crate::generate::{R, Gen, Repr};
use crate::generate::body::Fc;

impl<'f> Fc<'f> {
    /// The items `i..to` of `b`, from where they no longer fit in the Rust function being written,
    /// as far as a part may end, written in `out` as one part; the item after it, none where no part
    /// may start at `i`.
    pub(super) fn sequence(&mut self, g: &mut Gen, items: &Items<'f>, i: usize, to: usize, b: &'f Block, out: &mut String) -> R<Option<usize>> {
        let ix = self.index();
        let (lo, hi) = (ix.start(items, i, b), ix.start(items, to, b));
        if self.open.keys().any(|o| ix.read_in(*o, lo, hi)) {
            return Ok(None);
        }
        let mut blocked = 0;
        let mut end = None;
        for k in i..to {
            blocked = blocked.max(self.kept(items[k]));
            if blocked < ix.start(items, k + 1, b) {
                end = Some(k + 1);
            }
        }
        let Some(end) = end else { return Ok(None) };
        let text = self.cut(g, items, i, end, b, self.guards.len(), false)?;
        out.push_str(&text);
        self.cut.width += 1;
        Ok(Some(end))
    }

    /// The items `from..to` of `b` written in `out` in the part being written: past the width, in
    /// parts of about the same size, each called in turn, as many as the width allows.
    pub(super) fn parts(&mut self, g: &mut Gen, items: &Items<'f>, from: usize, to: usize, b: &'f Block, out: &mut String) -> R<()> {
        let w = self.cut.budget.width.max(1);
        let sizes: Vec<u32> = items[from..to].iter().map(|it| self.item_size(*it)).collect();
        let total: u32 = sizes.iter().sum();
        let mut ends = Vec::new();
        if total > w {
            let count = total.div_ceil(w).min(w).max(2);
            let each = total.div_ceil(count);
            let ix = self.index();
            let (mut size, mut blocked) = (0, 0);
            for k in from..to - 1 {
                size += sizes[k - from];
                blocked = blocked.max(self.kept(items[k]));
                if size >= each && blocked < ix.start(items, k + 1, b) {
                    ends.push(k + 1);
                    (size, blocked) = (0, 0);
                }
            }
        }
        if ends.is_empty() {
            return match self.items_in(g, items, from, to, b, self.guards.len(), out)? {
                None => Ok(()),
                Some(_) => Err("a part cut for width ends its block".into()),
            };
        }
        ends.push(to);
        let mut start = from;
        for end in ends {
            let text = self.cut(g, items, start, end, b, self.guards.len(), false)?;
            out.push_str(&text);
            self.cut.width += 1;
            start = end;
        }
        Ok(())
    }

    /// The last place reading what `it` binds that a part ending after it cannot give back, or a
    /// value it takes a field out of; 0 for none.
    fn kept(&mut self, it: Item) -> u32 {
        let ix = self.index();
        match it {
            Item::Open(_) => 0,
            Item::Close(l, _) => match self.owned(l) {
                true => 0,
                false => ix.last_read(l),
            },
            Item::Stmt(s) => {
                let mut last = walk::defines(s).filter(|l| s.lends.contains(l) || !self.owned(*l)).map(|l| ix.last_read(l)).max().unwrap_or(0);
                if let StmtKind::Let(_, Rhs::Field(x)) = &s.kind
                    && let (true, &Atom::Local(o)) = (x.takes, &x.on)
                {
                    last = last.max(ix.last_read(o));
                }
                last
            }
        }
    }

    /// Whether `l` holds a value of its own, which a part may give back.
    pub(super) fn owned(&self, l: LocalId) -> bool {
        !self.in_place(l) && matches!(self.repr[l as usize], Repr::Plain | Repr::Cell | Repr::RefCell | Repr::FnVal)
    }
}
