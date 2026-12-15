//! The cut of a function's code into Rust functions that each hold at most `Budget` levels of
//! blocks and statements: past either, the rest of a block, its statements and its value, is a
//! function `c{n}` of its own taking the variables of the code around it that it reads, which the
//! block ends by calling.

use rustc_hash::FxHashSet;
use std::fmt::Write;
use tenon_lang::ir::*;
use super::{R, Gen, Repr, PIECE, CX_ARG};
use super::body::Fc;
use super::types::copy;

/// The most levels of blocks one Rust function the generator writes holds, and the most
/// statements, those of its blocks and closures written in it counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub depth: u32,
    pub width: u32,
}

impl Budget {
    pub const DEFAULT: Budget = Budget { depth: 32, width: 64 };

    /// `DEFAULT`, or the environment variable `TENON_RUST_BUDGET`: `DEPTH,WIDTH`, or one number for both.
    pub fn from_env() -> Budget {
        static B: std::sync::OnceLock<Budget> = std::sync::OnceLock::new();
        *B.get_or_init(|| {
            let Ok(v) = std::env::var("TENON_RUST_BUDGET") else { return Budget::DEFAULT };
            let ns: Vec<u32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            match ns[..] {
                [n] => Budget { depth: n, width: n },
                [depth, width] => Budget { depth, width },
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
    Open,
    Close(LocalId, &'f Block),
}

fn items_of<'f>(b: &'f Block, out: &mut Vec<Item<'f>>) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let(l, Rhs::Scope(inner)) => {
                out.push(Item::Open);
                items_of(inner, out);
                out.push(Item::Close(*l, inner));
            }
            _ => out.push(Item::Stmt(s)),
        }
    }
}

/// The items of `b`.
pub(super) fn items(b: &Block) -> std::rc::Rc<[Item<'_>]> {
    let mut out = Vec::new();
    items_of(b, &mut out);
    out.into()
}

/// The locals `items` read, in their blocks too, those they may move and those they bind.
#[derive(Default)]
struct Reads {
    used: FxHashSet<LocalId>,
    moved: FxHashSet<LocalId>,
    bound: FxHashSet<LocalId>,
}

impl Reads {
    fn of(items: &[Item]) -> Reads {
        let mut r = Reads::default();
        for it in items {
            match it {
                Item::Stmt(s) => r.stmt(s),
                Item::Open => {}
                Item::Close(l, b) => {
                    r.ret(b);
                    r.bound.insert(*l);
                }
            }
        }
        r
    }

    fn of_block(b: &Block) -> Reads {
        let mut r = Reads::default();
        r.block(b);
        r
    }

    fn stmt(&mut self, s: &Stmt) {
        self.moved.extend(s.moves.iter().copied());
        self.bound.extend(walk::defines(s));
        if let StmtKind::Let(_, Rhs::Case(c)) | StmtKind::Do(Rhs::Case(c)) = &s.kind {
            self.bound.extend(c.arms.iter().filter_map(|a| a.bind));
        }
        let mut add = |a: &Atom| {
            if let Atom::Local(l) = a {
                self.used.insert(*l);
            }
        };
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                walk::atoms(r, &mut add);
                for b in walk::blocks(r) {
                    self.block(b);
                }
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => add(a),
        }
    }

    fn block(&mut self, b: &Block) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.block(b));
        }
        b.stmts.iter().for_each(|s| self.stmt(s));
        self.ret(b);
    }

    fn ret(&mut self, b: &Block) {
        if let Atom::Local(l) = b.ret {
            self.used.insert(l);
            if b.moves_ret {
                self.moved.insert(l);
            }
        }
    }
}

type Slot = (LocalId, Option<(String, String)>);

/// A local of the code around a part that the part may read, as it is held around it; one taken
/// by value the part gives `back` where it binds it and the code after the part reads it.
/// One the part binds before reading it is `fresh`, declared in the part; one `captured` by the
/// closure around a statement reading a global variable in place is given as a copy.
struct Outer {
    l: LocalId,
    repr: Repr,
    by_value: bool,
    back: bool,
    captured: bool,
    fresh: bool,
}

/// The items of a block being written and the one being written, `usize::MAX` once the rest is cut
/// out; none for the start of a closure's body.
pub(super) type Cont<'f> = Option<(std::rc::Rc<[Item<'f>]>, usize, &'f Block)>;

impl<'f> Fc<'f> {
    /// Whether the budget of the Rust function being written leaves no room for `it`: its block
    /// is too deep, or `it` does not fit in the statements left but would in a function of its own.
    pub(super) fn over(&mut self, it: Item) -> bool {
        if self.depth > self.budget.depth {
            return true;
        }
        let size = match it {
            Item::Stmt(s) => self.size(s),
            _ => 1,
        };
        self.width > 0 && self.width + size > self.budget.width && size <= self.budget.width
    }

    /// The number of statements of `s`, those of its blocks counted.
    fn size(&mut self, s: &Stmt) -> u32 {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.size(s));
        }
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { return 1 };
        let mut n = 1;
        for b in walk::blocks(r) {
            n += match self.sizes.get(&std::ptr::from_ref(b).addr()) {
                Some(k) => *k,
                None => {
                    let k = b.stmts.iter().map(|s| self.size(s)).sum::<u32>();
                    self.sizes.insert(std::ptr::from_ref(b).addr(), k);
                    k
                }
            };
        }
        n
    }

    /// Whether `rest` may be cut out: it reads no value a field is taken out of (`open`), which a
    /// variable of the code around holds.
    pub(super) fn may_cut(&self, rest: &[Item]) -> bool {
        self.open.is_empty() || !self.reads(rest).used.iter().any(|l| self.open.contains_key(l))
    }

    /// `Reads::of(items)`, the bodies of the closures written in place where they are called read too.
    fn reads(&self, items: &[Item]) -> Reads {
        let mut r = Reads::of(items);
        let mut seen = r.bound.clone();
        loop {
            let more: Vec<&Closure> = r.used.iter().filter(|l| seen.insert(**l)).filter_map(|l| self.inline_tail.get(l).or_else(|| self.inline_apply.get(l))).copied().collect();
            if more.is_empty() {
                return r;
            }
            more.into_iter().for_each(|c| r.block(&c.body));
        }
    }

    /// The locals the code after the block being written reads, up to the start of the closure's
    /// body or the function's it is in.
    fn read_after(&self) -> FxHashSet<LocalId> {
        let mut r = Reads::default();
        for (items, at, b) in self.conts.iter().rev().map_while(|c| c.as_ref()) {
            if *at != usize::MAX {
                let more = self.reads(&items[at + 1..]);
                r.used.extend(more.used);
                r.ret(b);
            }
        }
        r.used
    }

    /// The items of `rest`, from `from` on, of `b` left, written as the function `c{n}`, and the expression of the
    /// block's value that calls it; `base` the number of guards of scopes opened outside the block.
    pub(super) fn cut(&mut self, g: &mut Gen, rest: &std::rc::Rc<[Item<'f>]>, from: usize, b: &'f Block, base: usize) -> R<String> {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.cut(g, rest, from, b, base));
        }
        let n = g.cuts;
        g.cuts += 1;
        let reads = self.reads(&rest[from..]);
        if let Some(Some(c)) = self.conts.last_mut() {
            c.1 = usize::MAX;
        }
        let after = match reads.bound.iter().any(|l| self.declared.any(*l)) {
            true => self.read_after(),
            false => FxHashSet::default(),
        };
        let lent = self.lent_roots();
        let (mut outer, mut pinned, mut hidden) = (Vec::new(), Vec::new(), Vec::new());
        for l in 0..self.f.locals.len() as LocalId {
            if !self.declared.any(l) {
                continue;
            }
            let repr = self.repr[l as usize];
            let ty = &self.f.local(l).ty;
            let captured = self.declared.level(l) < Some(self.captured_below);
            let bound = reads.bound.contains(&l) && matches!(repr, Repr::Plain | Repr::FnVal);
            let back = bound && after.contains(&l);
            if bound && !live_in(&rest[from..], l, &|a| matches!(a, Atom::Local(x) if self.root(*x) == l || self.inline_reads(*x, l)), back) {
                hidden.push((l, self.declared.hide(l)));
                outer.push(Outer { l, repr, by_value: false, back, captured, fresh: true });
                continue;
            }
            let by_value = bound || repr == Repr::Plain && (copy(ty) || reads.moved.contains(&l) && !captured && !lent.contains(&l));
            self.repr[l as usize] = match repr {
                Repr::Plain if !by_value => Repr::Borrowed,
                Repr::FnVal if !by_value => Repr::FnValRef,
                r => r,
            };
            if (repr == Repr::RefCell || captured) && self.pinned.insert(l) {
                pinned.push(l);
            }
            outer.push(Outer { l, repr, by_value, back, captured, fresh: false });
        }
        let guards = self.guards.split_off(base);
        let saved = (self.depth, self.width, self.piece, self.piece_base, self.again, std::mem::take(&mut self.extra), std::mem::take(&mut self.guards), self.captured_below);
        (self.depth, self.width, self.piece, self.again, self.captured_below) = (1, 0, Some(n), false, 0);
        self.guards = guards.clone();
        self.declared.push(hidden.iter().map(|(l, _)| *l));
        self.piece_base = self.declared.depth() - 1;
        for (l, _) in &hidden {
            let t = g.rty(&self.f.local(*l).ty)?;
            self.declared.head(self.name(*l), t);
        }
        let r = self.items(g, rest, from, b, 0);
        let head = self.declared.take_head();
        self.declared.pop();
        let again = self.again;
        let extra = std::mem::replace(&mut self.extra, saved.5);
        (self.depth, self.width, self.piece, self.piece_base, self.again, self.guards, self.captured_below) = (saved.0, saved.1, saved.2, saved.3, saved.4, saved.6, saved.7);
        for o in &outer {
            self.repr[o.l as usize] = o.repr;
        }
        for (l, ks) in hidden {
            self.declared.unhide(l, ks);
        }
        for l in pinned {
            self.pinned.remove(&l);
        }
        let (stmts, ret) = r?;
        let mut found = FxHashSet::default();
        let (mut cx, mut settings) = (false, false);
        names(g, &stmts, &mut found, &mut cx, &mut settings);
        names(g, &ret, &mut found, &mut cx, &mut settings);
        let (mut params, mut args) = (Vec::new(), Vec::new());
        if cx {
            params.push("cx: &Cx".to_string());
            args.push(self.cx().to_string());
        }
        if settings {
            params.push("settings: &Settings".to_string());
            args.push("settings".to_string());
        }
        for o in outer.iter().filter(|o| (found.contains(&o.l) || o.back) && !o.fresh) {
            let (param, arg) = self.passed(g, o)?;
            params.push(param);
            args.push(arg);
        }
        for guard in guards {
            params.push(format!("{guard}: rt::scope::Scope"));
            args.push(guard);
        }
        let names: Vec<&str> = params.iter().map(|p| p.split(':').next().unwrap_or("").trim_start_matches("mut ")).collect();
        let check = match cx {
            true => format!("if rt::run_low() {{\nreturn rt::again(|| c{n}({}));\n}}\n", names.join(", ")),
            false => String::new(),
        };
        let back: Vec<&Outer> = outer.iter().filter(|o| o.back).collect();
        let mut ty = g.rty(&self.atom_ty(&b.ret))?;
        let mut done = ret;
        if !back.is_empty() {
            let mut ts = vec![ty];
            for o in &back {
                ts.push(g.rty(&self.f.local(o.l).ty)?);
            }
            ty = tuple(&ts);
            done = tuple(&[vec![done], back.iter().map(|o| self.name(o.l)).collect()].concat());
        }
        if again {
            ty = format!("rt::Next<{ty}, {}>", self.slots_ty(g)?);
            done = format!("rt::Next::Done({done})");
        }
        write!(self.cuts, "#[inline(never)]\nfn c{n}({}) -> Result<{ty}, Error> {{\n{check}{extra}{head}{stmts}Ok({done})\n}}\n\n", params.join(", ")).unwrap();
        let call = format!("c{n}({})", args.join(", "));
        let (got, sets) = match back.is_empty() {
            true => ("v".to_string(), String::new()),
            false => {
                let names: Vec<String> = back.iter().map(|o| format!("r{}", o.l)).collect();
                let sets: String = back.iter().map(|o| format!("{0} = r{1};\n", self.name(o.l), o.l)).collect();
                (tuple(&[vec!["v".to_string()], names].concat()), sets)
            }
        };
        if !again {
            return Ok(match back.is_empty() {
                true => format!("{call}?"),
                false => format!("{{\nlet {got} = {call}?;\n{sets}v\n}}"),
            });
        }
        let done = format!("rt::Next::Done({got}) => {{\n{sets}v\n}}");
        let mut back = String::new();
        for guard in self.guards.iter().rev() {
            writeln!(back, "{guard}.hand_over();").unwrap();
        }
        if self.piece.is_some() {
            self.again = true;
            return Ok(format!("match {call}? {{\n{done}\nrt::Next::Again(a) => {{\n{back}return Ok(rt::Next::Again(a));\n}}\n}}"));
        }
        let mut sets = String::new();
        let mut parts = Vec::new();
        for (l, f) in self.slots(g)? {
            let a = self.fresh("a");
            match f {
                Some(_) => writeln!(sets, "if let Some(f) = {a} {{\n{} = rt::FnArg::Made(f);\n}}", self.name(l)).unwrap(),
                None => writeln!(sets, "{} = {a};", self.name(l)).unwrap(),
            }
            parts.push(a);
        }
        Ok(format!("match {call}? {{\n{done}\nrt::Next::Again({}) => {{\n{sets}{back}continue 'top\n}}\n}}", tuple(&parts)))
    }

    /// The parameter of a part for `o` and the argument the code around gives it: a function as a
    /// `dyn` reference, since a type parameter per closure type makes rustc's collection of
    /// instances slow.
    fn passed(&mut self, g: &mut Gen, o: &Outer) -> R<(String, String)> {
        let n = self.name(o.l);
        let ty = self.f.local(o.l).ty.clone();
        if o.by_value {
            let arg = if o.captured { format!("{n}.clone()") } else { n.clone() };
            return Ok((format!("mut {n}: {}", g.rty(&ty)?), arg));
        }
        let (param, arg) = match o.repr {
            Repr::Plain => (format!("&{}", g.rty(&ty)?), format!("&{n}")),
            Repr::Borrowed => (format!("&{}", g.rty(&ty)?), n.clone()),
            Repr::Cell => (format!("&Cell<{}>", g.rty(&ty)?), format!("&{n}")),
            Repr::RefCell => (format!("&rt::Shared<{}>", g.rty(&ty)?), format!("&{n}")),
            Repr::FnVal | Repr::FnValRef => {
                let (a, b) = g.fn_parts(&ty)?;
                let arg = if o.repr == Repr::FnVal { format!("&{n}") } else { n.clone() };
                (format!("&rt::FnVal<{a}, {b}>"), arg)
            }
            Repr::FnRef | Repr::Frozen | Repr::FnArg => {
                let (a, b) = g.fn_parts(&ty)?;
                (format!("&dyn rt::Func<{a}, {b}>"), format!("&{n}"))
            }
            Repr::ByRef => {
                let (a, b) = g.fn_parts(&ty)?;
                let a = if self.lends_param(o.l) { format!("&{a}") } else { a };
                (format!("&dyn Fn(&Cx, {a}) -> Result<{b}, Error>"), format!("&{n}"))
            }
        };
        Ok((format!("{n}: {param}"), arg))
    }

    /// Whether `x` is a closure written in place where it is called whose body reads `l`.
    fn inline_reads(&self, x: LocalId, l: LocalId) -> bool {
        self.inline_tail.get(&x).or_else(|| self.inline_apply.get(&x)).is_some_and(|c| {
            let mut r = Reads::of_block(&c.body);
            r.used.extend(c.captures.iter().map(|(o, _)| *o));
            r.used.contains(&l) || r.used.iter().any(|y| *y != x && self.inline_reads(*y, l))
        })
    }

    /// The locals whose values a local declared borrows: one it is a reference into, or one a
    /// closure run by reference reads or a reference it reads is into.
    fn lent_roots(&self) -> FxHashSet<LocalId> {
        let mut out = FxHashSet::default();
        for (&m, _) in self.lent.iter().filter(|(m, _)| self.declared.any(**m)) {
            out.insert(self.root(m));
        }
        for (_, c) in self.all.iter().filter(|(m, _)| self.declared.any(**m) && matches!(self.repr[**m as usize], Repr::ByRef | Repr::Frozen)) {
            out.extend(self.bodies().reads(c).iter().map(|&r| self.root(r)));
        }
        out
    }

    /// The local whose value `l` is a reference into, through references into references.
    fn root(&self, mut l: LocalId) -> LocalId {
        while let Some(x) = self.lent.get(&l).or_else(|| self.alias.get(&l)) {
            l = *x;
        }
        l
    }

    /// The parameters a call of the function itself in tail position gives new values, each with
    /// the types of a function parameter's function where it is one (an `Option` of its value).
    pub(super) fn slots(&self, g: &mut Gen) -> R<Vec<Slot>> {
        let mut out = Vec::new();
        for q in &self.f.params {
            match (super::pass_of(q), self.repr[q.local as usize]) {
                (super::Pass::Value, _) => out.push((q.local, None)),
                (super::Pass::Fn, Repr::FnArg) => out.push((q.local, Some(g.fn_parts(&self.f.local(q.local).ty)?))),
                _ => {}
            }
        }
        if let Some(l) = self.f.input
            && super::input_pass(self.f) == super::Pass::Value
        {
            out.push((l, None));
        }
        Ok(out)
    }

    fn slots_ty(&self, g: &mut Gen) -> R<String> {
        let mut ts = Vec::new();
        for (l, f) in self.slots(g)? {
            ts.push(match f {
                Some((a, b)) => format!("Option<rt::FnVal<{a}, {b}>>"),
                None => g.rty(&self.f.local(l).ty)?,
            });
        }
        Ok(tuple(&ts))
    }
}

/// Whether `items` may read `l` before binding it, `after` whether the code after them reads it;
/// `of` tells the locals whose reads read `l`.
fn live_in(items: &[Item], l: LocalId, of: &dyn Fn(&Atom) -> bool, after: bool) -> bool {
    let mut live = after;
    for it in items.iter().rev() {
        live = match it {
            Item::Stmt(s) => live_stmt(s, l, of, live),
            Item::Open => live,
            Item::Close(x, b) => of(&b.ret) || *x != l && live,
        };
    }
    live
}

fn live_block(b: &Block, l: LocalId, of: &dyn Fn(&Atom) -> bool, after: bool) -> bool {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| live_block(b, l, of, after));
    }
    let mut live = of(&b.ret) || after;
    for s in b.stmts.iter().rev() {
        live = live_stmt(s, l, of, live);
    }
    live
}

fn live_stmt(s: &Stmt, l: LocalId, of: &dyn Fn(&Atom) -> bool, after: bool) -> bool {
    let live = !walk::defines(s).any(|x| x == l) && after;
    match &s.kind {
        StmtKind::Let(_, r) | StmtKind::Do(r) => {
            let mut read = false;
            walk::atoms(r, &mut |a| read |= of(a));
            read || match r {
                Rhs::Case(c) => c.arms.iter().any(|a| a.bind != Some(l) && live_block(&a.body, l, of, live)),
                Rhs::Closure(c) => live || Reads::of_block(&c.body).used.iter().any(|x| of(&Atom::Local(*x))),
                r => walk::blocks(r).fold(live, |live, b| live_block(b, l, of, live)),
            }
        }
        StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => of(a) || live,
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
/// names the context or the settings; a call that may give the context counts as naming it.
fn names(g: &Gen, text: &str, found: &mut FxHashSet<LocalId>, cx: &mut bool, settings: &mut bool) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == PIECE as u8 || c == CX_ARG as u8 {
            let end = i + 1 + b[i + 1..].iter().position(|x| *x == c).expect("a closed mark");
            match c == PIECE as u8 {
                true => names(g, &g.pieces[text[i + 1..end].parse::<usize>().expect("a number")], found, cx, settings),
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
            w if w.len() > 1 && w.as_bytes()[0] == b'l' && w[1..].bytes().all(|d| d.is_ascii_digit()) => {
                if let Ok(l) = w[1..].parse() {
                    found.insert(l);
                }
            }
            _ => {}
        }
    }
}
