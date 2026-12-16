//! The cut of a function's code into Rust functions that each hold at most `Budget` levels of
//! blocks and statements. Past the depth, the rest of a block, its statements and its value, is a
//! function `c{n}` of its own that the block ends by calling (`write`); past the width, the rest of
//! the block's statements are functions called one after another, each giving back the variables
//! it binds that the code after it reads (`plan`).

mod index;
mod plan;
mod write;

use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt::Write as _;
use tenon_lang::ir::*;
use super::{R, Gen, PIECE, CX_ARG};
use super::body::{Declared, Fc};
use index::Index;

/// The most levels of blocks one Rust function the generator writes holds, and the most
/// statements, those of its blocks and closures written in it counted; the most closures passed
/// by their own Rust type on one chain of calls (`levels`, 0 erasing every one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub depth: u32,
    pub width: u32,
    pub levels: u32,
}

impl Budget {
    pub const DEFAULT: Budget = Budget { depth: 32, width: 64, levels: 32 };

    /// `DEFAULT`, or the environment variable `TENON_RUST_BUDGET`: `DEPTH,WIDTH,LEVELS`,
    /// `DEPTH,WIDTH`, or one number for depth and width.
    pub fn from_env() -> Budget {
        static B: std::sync::OnceLock<Budget> = std::sync::OnceLock::new();
        *B.get_or_init(|| {
            let Ok(v) = std::env::var("TENON_RUST_BUDGET") else { return Budget::DEFAULT };
            let ns: Vec<u32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            match ns[..] {
                [n] => Budget { depth: n, width: n, ..Budget::DEFAULT },
                [depth, width] => Budget { depth, width, ..Budget::DEFAULT },
                [depth, width, levels] => Budget { depth, width, levels },
                _ => Budget::DEFAULT,
            }
        })
    }
}

/// What a block writes in order: a statement, or the start or end of a scope inside it, the end
/// binding the local to the value of the scope's block.
#[derive(Clone, Copy)]
pub(super) enum Item<'f> {
    Stmt(&'f Stmt),
    Open(&'f Block),
    Close(LocalId, &'f Block),
}

fn items_of<'f>(b: &'f Block, out: &mut Vec<Item<'f>>) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(l, Rhs::Scope(inner)) => {
                out.push(Item::Open(inner));
                items_of(inner, out);
                out.push(Item::Close(*l, inner));
            }
            _ => out.push(Item::Stmt(s)),
        }
    }
}

type Items<'f> = std::rc::Rc<[Item<'f>]>;

/// The items of a block being written and the one being written, `usize::MAX` once the rest is
/// written in a part; none for the start of a closure's body.
type Cont<'f> = Option<(Items<'f>, usize, &'f Block)>;

/// The variables of the code around a part cut where no bundle is passed, the root, that it and
/// the parts inside it read by reference or as copies: the fields of one struct `E{n}` those parts
/// take, so that a variable read deep inside is not a parameter of each part on the way. `direct`:
/// the others they take of that code, sorted; `level`: the first block of `declared` inside the
/// root; `used`: the fields the parts read; `asked`: whether a part inside takes the struct;
/// `frames`: the root and the parts inside it being written.
struct Bundle {
    n: usize,
    level: usize,
    fields: std::rc::Rc<FxHashSet<LocalId>>,
    direct: std::rc::Rc<[LocalId]>,
    used: FxHashSet<LocalId>,
    asked: bool,
    frames: Vec<Frame>,
}

/// The root or a part inside it being written: its places `lo..hi`, the first block of `declared`
/// inside it, and what it reads, moves or binds of `direct` and of the locals of the blocks below
/// that inside the root (all of `direct` for the root).
struct Frame {
    lo: u32,
    hi: u32,
    base: usize,
    found: std::rc::Rc<[LocalId]>,
}

impl Bundle {
    /// What the places `lo..hi` of a part inside the innermost frame read, move and bind of
    /// `direct` and of the locals declared inside the root: of those the frame found, and of those
    /// declared inside it.
    fn reads(&self, ix: &Index, declared: &Declared, lo: u32, hi: u32) -> index::Reads {
        let fr = self.frames.last().expect("the root's frame");
        assert!(fr.lo <= lo && hi <= fr.hi, "a part outside the part it is written in");
        let kept = fr.found.iter().copied().filter(|l| self.direct.binary_search(l).is_ok() || declared.level(*l) >= Some(self.level));
        ix.reads_of(kept.chain(declared.since(fr.base, self.level)), lo, hi)
    }
}

/// For each local, the copies read in place that copy it (`alias`) and the closures other than
/// branches whose bodies read it.
struct Holders {
    aliases: FxHashMap<LocalId, Vec<LocalId>>,
    readers: FxHashMap<LocalId, Vec<LocalId>>,
}

/// The state of the cut of the function being written.
pub(super) struct Cutting<'f> {
    budget: Budget,
    /// The levels of blocks open and the statements written in the Rust function being written.
    depth: u32,
    width: u32,
    /// The number of the part being written, none in the function itself, and the block of
    /// `declared` it starts.
    pub(super) piece: Option<usize>,
    pub(super) piece_base: usize,
    /// Whether the part being written may end with a call of the function itself in tail position.
    pub(super) again: bool,
    /// The parts written, and the functions of frozen closures written outside the part being
    /// written that it calls again.
    pub(super) cuts: String,
    pub(super) extra: String,
    /// The text of each frozen closure's function and the part it is written in.
    pub(super) b_fns: FxHashMap<LocalId, (Option<usize>, String)>,
    /// The locals a part takes by reference that the code around may move.
    pub(super) pinned: FxHashSet<LocalId>,
    /// For a local bound to a reference into the value of another local, that one, and for that
    /// one the locals bound so.
    lent: FxHashMap<LocalId, LocalId>,
    lent_to: FxHashMap<LocalId, Vec<LocalId>>,
    /// The number of times `lent` changed, and the answers of `live_block` for each block and
    /// local with that number when found.
    lends: u32,
    live: FxHashMap<(usize, LocalId), (u32, (bool, bool))>,
    holders: Option<std::rc::Rc<Holders>>,
    conts: Vec<Cont<'f>>,
    /// For each part being written, the length of `conts` where it starts, and for the locals
    /// asked whether the code after it that `conts` below that length holds reads them.
    outs: Vec<(usize, FxHashMap<LocalId, bool>)>,
    /// The number of statements of each block, by its address (`size`).
    sizes: FxHashMap<usize, u32>,
    /// The first block of `declared` inside the closure that borrows global variables around the
    /// statement being written (`with_globals`), 0 for none.
    pub(super) captured_below: usize,
    index: Option<std::rc::Rc<Index>>,
    /// Whether the whole function fits in the budget, so that no cut falls in it.
    fits: Option<bool>,
    bundle: Option<Bundle>,
}

impl Cutting<'_> {
    pub(super) fn new(budget: Budget) -> Self {
        Cutting {
            budget,
            depth: 0,
            width: 0,
            piece: None,
            piece_base: 0,
            again: false,
            cuts: String::new(),
            extra: String::new(),
            b_fns: FxHashMap::default(),
            pinned: FxHashSet::default(),
            lent: FxHashMap::default(),
            lent_to: FxHashMap::default(),
            lends: 0,
            live: FxHashMap::default(),
            holders: None,
            conts: Vec::new(),
            outs: Vec::new(),
            sizes: FxHashMap::default(),
            captured_below: 0,
            index: None,
            fits: None,
            bundle: None,
        }
    }
}

impl Cutting<'_> {
    /// Notes that `l` is bound to a reference into the value of `o`.
    pub(super) fn lend(&mut self, l: LocalId, o: LocalId) {
        if self.lent.insert(l, o) != Some(o) {
            self.lent_to.entry(o).or_default().push(l);
            self.lends += 1;
        }
    }
}

/// The bundle `closure_start` takes from the code around, to put back.
pub(super) struct Outside(Option<Option<Bundle>>);

impl<'f> Fc<'f> {
    /// Starts the body of a closure: the code after it is none of the body's, and the parts cut in it
    /// take the bundle around only where `keep`.
    pub(super) fn closure_start(&mut self, keep: bool) -> Outside {
        self.cut.conts.push(None);
        Outside((!keep).then(|| self.cut.bundle.take()))
    }

    pub(super) fn closure_end(&mut self, o: Outside) {
        self.cut.conts.pop();
        if let Some(b) = o.0 {
            self.cut.bundle = b;
        }
    }

    fn holders(&mut self) -> std::rc::Rc<Holders> {
        if let Some(h) = &self.cut.holders {
            return h.clone();
        }
        let mut h = Holders { aliases: FxHashMap::default(), readers: FxHashMap::default() };
        for (&x, &y) in &self.alias {
            h.aliases.entry(y).or_default().push(x);
        }
        for (&m, c) in self.all.iter().filter(|(_, c)| !c.branch) {
            for &r in self.bodies().reads(c) {
                h.readers.entry(r).or_default().push(m);
            }
        }
        self.cut.holders.insert(std::rc::Rc::new(h)).clone()
    }

    fn index(&mut self) -> std::rc::Rc<Index> {
        let (f, alias) = (self.f, &self.alias);
        self.cut.index.get_or_insert_with(|| std::rc::Rc::new(Index::of(f, alias))).clone()
    }

    /// The statements of `b` and the expression of its value.
    pub(super) fn block_parts(&mut self, g: &mut Gen, b: &'f Block) -> R<(String, String)> {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.block_parts(g, b));
        }
        if *self.cut.fits.get_or_insert_with(|| extent(&self.f.body).is_some_and(|(w, d)| w <= self.cut.budget.width && d <= self.cut.budget.depth)) {
            let mut out = String::new();
            self.plain(g, b, &mut out)?;
            self.moves.clear();
            if let Atom::Local(l) = b.ret
                && b.moves_ret
            {
                self.moves.push(l);
            }
            let ret = self.read(g, &b.ret)?;
            return Ok((g.piece(out), ret));
        }
        self.cut.depth += 1;
        let base = self.guards.len();
        let mut items = Vec::new();
        items_of(b, &mut items);
        let r = self.items(g, &items.into(), 0, b, base);
        self.cut.depth -= 1;
        r
    }

    /// The statements of `b` written in `out` in a function that no cut falls in.
    fn plain(&mut self, g: &mut Gen, b: &'f Block, out: &mut String) -> R<()> {
        for s in &b.stmts {
            match &s.kind {
                StmtKind::Let(l, Rhs::Scope(inner)) => {
                    self.item(g, Item::Open(inner), out)?;
                    self.plain(g, inner, out)?;
                    self.item(g, Item::Close(*l, inner), out)?;
                }
                _ => self.stmt(g, s, out)?,
            }
        }
        Ok(())
    }

    /// `items`, from `from` on, of the block `b` written, and the expression of the block's value;
    /// `base` the number of the guards of scopes opened outside the block.
    fn items(&mut self, g: &mut Gen, items: &Items<'f>, from: usize, b: &'f Block, base: usize) -> R<(String, String)> {
        let mut out = String::new();
        self.cut.conts.push(Some((items.clone(), from, b)));
        let r = self.items_in(g, items, from, items.len(), b, base, &mut out);
        self.cut.conts.pop();
        if let Some(ret) = r? {
            return Ok((g.piece(out), ret));
        }
        self.moves.clear();
        if let Atom::Local(l) = b.ret
            && b.moves_ret
        {
            self.moves.push(l);
        }
        let ret = self.read(g, &b.ret)?;
        Ok((g.piece(out), ret))
    }

    /// The items `from..to` written in `out`; where the depth is spent, the expression calling the
    /// part the rest is cut out to, and where the width is, the rest written as parts called in
    /// turn.
    #[allow(clippy::too_many_arguments)]
    fn items_in(&mut self, g: &mut Gen, items: &Items<'f>, from: usize, to: usize, b: &'f Block, base: usize, out: &mut String) -> R<Option<String>> {
        let mut held = None;
        let mut i = from;
        while i < to {
            if self.over(items[i]) {
                let h = match held {
                    Some(h) => h,
                    None => items[from..i].iter().map(|it| self.held(*it)).max().unwrap_or(0),
                };
                held = Some(h);
                if h < self.index().start(items, i, b) {
                    if self.cut.depth > self.cut.budget.depth {
                        if to == items.len() && self.may_cut(items, i, b) {
                            return self.cut(g, items, i, to, b, base, true).map(Some);
                        }
                    } else if let Some(next) = self.sequence(g, items, i, to, b, out)? {
                        i = next;
                        continue;
                    }
                }
            }
            if let Some(Some(c)) = self.cut.conts.last_mut() {
                c.1 = i;
            }
            self.cut.width += 1;
            if let Some(h) = held {
                held = Some(h.max(self.held(items[i])));
            }
            self.item(g, items[i], out)?;
            i += 1;
        }
        Ok(None)
    }

    fn item(&mut self, g: &mut Gen, it: Item<'f>, out: &mut String) -> R<()> {
        match it {
            Item::Stmt(s) => self.stmt(g, s, out),
            Item::Open(_) => {
                let guard = self.fresh("scope");
                writeln!(out, "{guard} = rt::scope::Scope::open();").unwrap();
                self.declared.head(guard.clone(), "_".into());
                self.guards.push(guard);
                Ok(())
            }
            Item::Close(l, b) => {
                self.moves.clear();
                if let Atom::Local(r) = b.ret
                    && b.moves_ret
                {
                    self.moves.push(r);
                }
                let v = self.read(g, &b.ret)?;
                let tmp = self.fresh("v");
                let guard = self.guards.pop().ok_or("the end of a scope not opened")?;
                writeln!(out, "{tmp} = {v};\ndrop({guard});").unwrap();
                self.declared.head(tmp.clone(), "_".into());
                self.bind(g, l, &tmp, out)
            }
        }
    }

    /// The last place reading a local `it` binds that has no Rust variable of its own, which code
    /// cut out after `it` cannot take: a closure written where it is called, or a copy or global
    /// read in place; 0 for none.
    fn held(&mut self, it: Item) -> u32 {
        let Item::Stmt(s) = it else { return 0 };
        let ls: Vec<LocalId> = walk::defines(s).filter(|l| self.in_place(*l)).collect();
        match ls.is_empty() {
            true => 0,
            false => ls.iter().map(|l| self.index().last_read(*l)).max().unwrap_or(0),
        }
    }

    fn in_place(&self, l: LocalId) -> bool {
        self.inline_tail.contains_key(&l) || self.inline_apply.contains_key(&l) || self.alias.contains_key(&l) || self.global_alias.contains_key(&l)
    }

    /// Whether the budget of the Rust function being written leaves no room for `it`: its block
    /// is too deep, or `it` does not fit in the statements left but would in a function of its own.
    fn over(&mut self, it: Item) -> bool {
        if self.cut.depth > self.cut.budget.depth {
            return true;
        }
        let size = self.item_size(it);
        self.cut.width > 0 && self.cut.width + size > self.cut.budget.width && size <= self.cut.budget.width
    }

    fn item_size(&mut self, it: Item) -> u32 {
        match it {
            Item::Stmt(s) => self.size(s),
            _ => 1,
        }
    }

    /// The number of statements of `s`, those of its blocks counted.
    fn size(&mut self, s: &Stmt) -> u32 {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.size(s));
        }
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { return 1 };
        let mut n = 1;
        for b in walk::blocks(r) {
            n += match self.cut.sizes.get(&std::ptr::from_ref(b).addr()) {
                Some(k) => *k,
                None => {
                    let k = b.stmts.iter().map(|s| self.size(s)).sum::<u32>();
                    self.cut.sizes.insert(std::ptr::from_ref(b).addr(), k);
                    k
                }
            };
        }
        n
    }

    /// Whether the rest of the block from item `i` on may be cut out: it reads no value a field is
    /// taken out of (`open`), which a variable of the code around holds.
    fn may_cut(&mut self, items: &[Item], i: usize, b: &Block) -> bool {
        if self.open.is_empty() {
            return true;
        }
        let ix = self.index();
        let (lo, hi) = (ix.start(items, i, b), ix.block_end(b));
        !self.open.keys().any(|o| ix.read_in(*o, lo, hi))
    }
}

/// A Rust tuple of `xs`, of any length.
pub(super) fn tuple(xs: &[String]) -> String {
    match xs {
        [] => "()".into(),
        xs => format!("({},)", xs.join(", ")),
    }
}

/// The locals the Rust text `text` names (`l{k}`), the pieces it marks read too, and whether it
/// names the context, the settings or the bundle; a call that may give the context counts as naming it.
fn names(g: &Gen, text: &str, found: &mut FxHashSet<LocalId>, flags: [&mut bool; 3]) {
    let [cx, settings, env] = flags;
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == PIECE as u8 || c == CX_ARG as u8 {
            let end = i + 1 + b[i + 1..].iter().position(|x| *x == c).expect("a closed mark");
            match c == PIECE as u8 {
                true => names(g, &g.pieces[text[i + 1..end].parse::<usize>().expect("a number")], found, [&mut *cx, &mut *settings, &mut *env]),
                false => *cx = true,
            }
            i = end + 1;
            continue;
        }
        if !(c.is_ascii_alphabetic() || c == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        match &text[start..i] {
            "cx" => *cx = true,
            "settings" => *settings = true,
            "env" => *env = true,
            w if w.len() > 1 && w.as_bytes()[0] == b'l' && w[1..].bytes().all(|d| d.is_ascii_digit()) => {
                if let Ok(l) = w[1..].parse() {
                    found.insert(l);
                }
            }
            _ => {}
        }
    }
}

/// The most statements and levels of blocks a Rust function holding all of `b` would have, as
/// `items_in` counts them; none past `u32`.
fn extent(b: &Block) -> Option<(u32, u32)> {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| extent(b));
    }
    let (mut w, mut d) = (0u32, 1u32);
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(_, Rhs::Scope(inner)) => {
                let (iw, id) = extent(inner)?;
                w = w.checked_add(iw)?.checked_add(2)?;
                d = d.max(id);
            }
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                w = w.checked_add(1)?;
                for blk in walk::blocks(r) {
                    let (bw, bd) = extent(blk)?;
                    w = w.checked_add(bw)?;
                    d = d.max(bd + 1);
                }
            }
            _ => w = w.checked_add(1)?,
        }
    }
    Some((w, d))
}
