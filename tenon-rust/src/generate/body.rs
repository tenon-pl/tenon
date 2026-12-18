use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt::Write;
use tenon_lang::{Carrier, Sym};
use tenon_lang::ir::*;
use super::{R, Gen, Repr, Pass, pass_of, input_pass, CX_ARG};
use super::types::{copy, sum_of, word};
use super::calls::{HostLast, declared};
use super::closures::Env;
use super::cut::Cutting;
use super::tuples::{field, named, put_in, spaced, tuple_of};
use super::uses::{all_blocks, collect_uses, count_atoms, stmt_binds, walk_closures};

/// What the code of one function needs while it is written.
pub(super) struct Fc<'f> {
    pub(super) f: &'f FnDef,
    /// The number of the function, none for the top level.
    pub(super) me: Option<FnId>,
    /// The type of each literal of the program.
    lit_tys: Vec<Ty>,
    pub(super) repr: Vec<Repr>,
    pub(super) used_cx: bool,
    pub(super) closure_depth: u32,
    pub(super) declared: Declared,
    pub(super) inline_tail: FxHashMap<LocalId, &'f Closure>,
    /// The function values applied where they are made, written in place.
    pub(super) inline_apply: FxHashMap<LocalId, &'f Closure>,
    /// The copies marked `in_place`, read as the local they copy.
    pub(super) alias: FxHashMap<LocalId, LocalId>,
    /// The global reads marked `in_place`, borrowed where they are (`with_gN`).
    pub(super) global_alias: FxHashMap<LocalId, GlobalId>,
    /// What holds each local that a field is taken out of, until a change fills it.
    pub(super) open: FxHashMap<LocalId, Open>,
    /// The scope guards opened in the body of the function since its loop started.
    pub(super) guards: Vec<String>,
    fresh: u32,
    /// What the statement being written moves, in order.
    pub(super) moves: Vec<LocalId>,
    /// Every closure of the function by the local it is bound to.
    pub(super) all: FxHashMap<LocalId, &'f Closure>,
    /// What the function of each frozen closure takes of the run, by the local it is bound to.
    pub(super) envs: FxHashMap<LocalId, Vec<Env>>,
    /// What the body of each closure reads and binds, found when first asked.
    pub(super) bodies: std::cell::OnceCell<walk::Closures>,
    pub(super) cut: Cutting<'f>,
    /// The statement being written.
    pub(super) span: Option<&'f Span>,
}

/// A value that a field is taken out of, held in the Rust variable `name`.
#[derive(Clone)]
pub(super) struct Open {
    name: String,
    /// The value itself, a value without use in the place of the field; else what it carries, `()` in
    /// that place.
    whole: bool,
}

/// The locals declared in the Rust blocks open, innermost last.
pub(super) struct Declared {
    blocks: Vec<Vec<LocalId>>,
    /// The variables each block declares in one `let` at its start, by name and Rust type (`_`
    /// where the assignment gives it): debug information nests a scope per `let`, and a long run
    /// of them overflows the stack of the Rust compiler.
    heads: Vec<Vec<(String, String)>>,
    /// For each local, the blocks it is declared in, outermost first.
    at: Vec<Vec<usize>>,
}

impl Declared {
    fn new(locals: usize) -> Declared {
        Declared { blocks: vec![Vec::new()], heads: vec![Vec::new()], at: vec![Vec::new(); locals] }
    }

    pub(super) fn push(&mut self, ls: impl IntoIterator<Item = LocalId>) {
        self.blocks.push(Vec::new());
        self.heads.push(Vec::new());
        ls.into_iter().for_each(|l| self.insert(l));
    }

    pub(super) fn pop(&mut self) {
        self.heads.pop();
        let k = self.blocks.len() - 1;
        for l in self.blocks.pop().unwrap_or_default() {
            if self.at[l as usize].last() == Some(&k) {
                self.at[l as usize].pop();
            }
        }
    }

    /// Declares `l` in the innermost block.
    pub(super) fn insert(&mut self, l: LocalId) {
        let k = self.blocks.len() - 1;
        if self.at[l as usize].last() != Some(&k) {
            self.at[l as usize].push(k);
            self.blocks[k].push(l);
        }
    }

    /// Declares the variable `name` of Rust type `ty` at the start of the innermost block.
    pub(super) fn head(&mut self, name: String, ty: String) {
        self.heads.last_mut().unwrap().push((name, ty));
    }

    /// The `let` declaring the variables of the innermost block, which its code assigns.
    pub(super) fn take_head(&mut self) -> String {
        let hs = std::mem::take(self.heads.last_mut().unwrap());
        match &hs[..] {
            [] => String::new(),
            [(n, t)] => format!("let mut {n}: {t};\n"),
            _ => {
                let names: Vec<String> = hs.iter().map(|(n, _)| format!("mut {n}")).collect();
                let tys: Vec<&str> = hs.iter().map(|(_, t)| t.as_str()).collect();
                format!("let ({}): ({});\n", names.join(", "), tys.join(", "))
            }
        }
    }

    pub(super) fn any(&self, l: LocalId) -> bool {
        !self.at[l as usize].is_empty()
    }

    pub(super) fn depth(&self) -> usize {
        self.blocks.len()
    }

    /// The innermost block `l` is declared in.
    pub(super) fn level(&self, l: LocalId) -> Option<usize> {
        self.at[l as usize].last().copied()
    }

    /// The locals of blocks `from` on declared innermost in block `k` or one inside it.
    pub(super) fn since(&self, from: usize, k: usize) -> impl Iterator<Item = LocalId> + '_ {
        self.blocks[from..].iter().flatten().copied().filter(move |l| self.level(*l) >= Some(k))
    }

    /// The locals declared innermost in the innermost block.
    pub(super) fn innermost(&self) -> Vec<LocalId> {
        let k = self.blocks.len() - 1;
        self.blocks[k].iter().copied().filter(|l| self.level(*l) == Some(k)).collect()
    }


    /// Takes `l` out of every block, giving those it was in.
    pub(super) fn hide(&mut self, l: LocalId) -> Vec<usize> {
        std::mem::take(&mut self.at[l as usize])
    }

    pub(super) fn unhide(&mut self, l: LocalId, ks: Vec<usize>) {
        let at = &mut self.at[l as usize];
        at.extend(ks);
        at.sort_unstable();
        at.dedup();
    }
}

/// A reference to the caller's value of the local `l` of `f`.
pub(super) fn borrowed(f: &FnDef, l: LocalId) -> Repr {
    match f.local(l).ty {
        Ty::Fn(..) => Repr::FnValRef,
        _ => Repr::Borrowed,
    }
}

impl<'f> Fc<'f> {
    pub(super) fn atom_ty(&self, a: &Atom) -> Ty {
        match a {
            Atom::Local(l) => self.f.local(*l).ty.clone(),
            Atom::Word(_, t) | Atom::Float(_, t) => t.clone(),
            Atom::Lit(i) => self.lit_tys[*i as usize].clone(),
            Atom::Nothing => Ty::Nothing,
        }
    }

    pub(super) fn new(g: &mut Gen, f: &'f FnDef) -> R<Fc<'f>> {
        let mut repr = vec![Repr::Plain; f.locals.len()];
        for (i, l) in f.locals.iter().enumerate() {
            repr[i] = match (&l.ty, l.shared) {
                (t, true) if copy(t) => Repr::Cell,
                (_, true) => Repr::RefCell,
                (Ty::Fn(..), _) => Repr::FnVal,
                _ => Repr::Plain,
            };
        }
        for q in &f.params {
            repr[q.local as usize] = match pass_of(q) {
                Pass::Fn => Repr::FnRef,
                Pass::Ref => borrowed(f, q.local),
                Pass::Value => match f.local(q.local).ty {
                    Ty::Fn(..) => Repr::FnVal,
                    _ => Repr::Plain,
                },
            };
        }
        if let Some(l) = f.input
            && input_pass(f) == Pass::Ref
        {
            repr[l as usize] = borrowed(f, l);
        }
        let mut fc = Fc {
            f,
            me: None,
            lit_tys: g.p.literals.iter().map(|l| l.ty.clone()).collect(),
            repr,
            used_cx: false,
            closure_depth: 0,
            declared: Declared::new(f.locals.len()),
            inline_tail: FxHashMap::default(),
            inline_apply: FxHashMap::default(),
            alias: FxHashMap::default(),
            global_alias: FxHashMap::default(),
            open: FxHashMap::default(),
            guards: Vec::new(),
            fresh: 0,
            moves: Vec::new(),
            all: FxHashMap::default(),
            envs: FxHashMap::default(),
            bodies: std::cell::OnceCell::new(),
            cut: Cutting::new(g.budget),
            span: None,
        };
        let mut lets = Vec::new();
        walk_closures(&f.body, &mut lets);
        fc.all = lets.into_iter().collect();
        fc.closures(&f.body);
        fc.aliases(&f.body);
        let lent: Vec<LocalId> = fc.all.keys().copied().filter(|l| fc.lends_param(*l)).collect();
        for l in lent {
            let p = fc.all[&l].params[0];
            fc.repr[p as usize] = borrowed(f, p);
        }
        Ok(fc)
    }

    /// Where the statement being written is, as the arguments of `rt::at` after the result.
    pub(super) fn site(&self) -> Option<String> {
        let p = self.span?.text.position()?;
        Some(format!("{:?}, {}, {}", p.path(), p.line(), p.column()))
    }

    /// `f` writing a call of the statement being written (`calls::here`).
    pub(super) fn at_here(&mut self, f: impl FnOnce(&mut Self) -> R<String>) -> R<String> {
        let site = self.site();
        super::calls::with_here(site, || f(self))
    }

    /// Whether the closure bound to `l` takes its parameter by reference (`Closure::own`); one
    /// written in place where a `@tail` parameter takes it binds the value itself.
    pub(super) fn lends_param(&self, l: LocalId) -> bool {
        !self.inline_tail.contains_key(&l) && self.all.get(&l).is_some_and(|c| c.kind == ClosureKind::ByRef && c.own == Own::Borrow)
    }

    /// Decides how each closure of `b` is held: called by the code (`ByRef`), inlined where a
    /// `@tail` parameter takes it, or `Frozen` where a function takes it or a function value
    /// copies it.
    fn closures(&mut self, b: &'f Block) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.closures(b));
        }
        let uses = collect_uses(b);
        let mut lets: Vec<(LocalId, &'f Closure)> = Vec::new();
        walk_closures(b, &mut lets);
        for (l, c) in lets {
            if c.kind != ClosureKind::ByRef {
                continue;
            }
            if c.branch {
                self.inline_tail.insert(l, c);
                continue;
            }
            self.repr[l as usize] = match uses.only_calls(l) {
                true => Repr::ByRef,
                false => Repr::Frozen,
            };
        }
        // A closure a frozen one calls is frozen too: a function value copies what it reads.
        let mut changed = true;
        while changed {
            changed = false;
            for (c, l) in &uses.inner {
                if self.repr[*c as usize] == Repr::Frozen && self.repr[*l as usize] == Repr::ByRef && self.all.get(l).is_some_and(|k| k.kind == ClosureKind::ByRef) {
                    self.repr[*l as usize] = Repr::Frozen;
                    changed = true;
                }
            }
        }
        let mut blocks = Vec::new();
        all_blocks(b, &mut blocks);
        for blk in blocks {
            for (i, st) in blk.stmts.iter().enumerate() {
                let StmtKind::Let(l, Rhs::Closure(c)) = &st.kind else { continue };
                if c.kind != ClosureKind::Copy || uses.count(*l) != 1 {
                    continue;
                }
                for later in &blk.stmts[i + 1..] {
                    if let StmtKind::Let(_, Rhs::Apply(a)) = &later.kind
                        && a.f == Atom::Local(*l)
                    {
                        if a.args.len() >= c.params.len() {
                            self.inline_apply.insert(*l, c);
                        }
                        break;
                    }
                    if c.captures.iter().any(|(o, _)| stmt_binds(later, *o)) {
                        break;
                    }
                }
            }
        }
    }

    /// The copies and global reads the ownership pass marks `in_place`.
    fn aliases(&mut self, b: &'f Block) {
        let mut blocks = Vec::new();
        all_blocks(b, &mut blocks);
        let mut all_sites: Option<Vec<u32>> = None;
        for (blk, i) in blocks.iter().flat_map(|b| (0..b.stmts.len()).map(move |i| (*b, i))).filter(|(b, i)| b.stmts[*i].in_place) {
            match &blk.stmts[i].kind {
                StmtKind::Let(x, Rhs::Global(gi)) => {
                    // The closure of `with_globals` cannot assign a variable around it that may be moved or unassigned.
                    let sites = all_sites.get_or_insert_with(|| {
                        let mut n = vec![0u32; self.f.locals.len()];
                        let mut seen = FxHashSet::default();
                        b.stmts.iter().for_each(|s| self.bind_sites(s, &mut seen, &mut |l| n[l as usize] += 1));
                        n
                    });
                    let reader = blk.stmts[i + 1..].iter().find_map(|s| match &s.kind {
                        StmtKind::Let(_, r) | StmtKind::Do(r) if { let mut found = false; walk::atoms(r, &mut |a| found |= matches!(a, Atom::Local(l) if l == x)); found } => Some(r),
                        _ => None,
                    });
                    let mut inside = FxHashMap::<LocalId, u32>::default();
                    if let Some(r) = reader {
                        self.rhs_sites(r, &mut FxHashSet::default(), &mut |l| *inside.entry(l).or_default() += 1);
                    }
                    if inside.iter().all(|(l, k)| *k == sites[*l as usize]) {
                        self.global_alias.insert(*x, *gi);
                    }
                }
                StmtKind::Let(x, Rhs::Atom(Atom::Local(y))) => {
                    self.alias.insert(*x, *y);
                }
                _ => {}
            }
        }
    }

    /// `f` of each local at each place the code written for `s` binds it, in the bodies of the
    /// closures written in place that it reads too; `seen`: the closures already walked.
    fn bind_sites(&self, s: &Stmt, seen: &mut FxHashSet<LocalId>, f: &mut dyn FnMut(LocalId)) {
        match &s.kind {
            StmtKind::Let(l, Rhs::Closure(_)) if !seen.insert(*l) => {}
            StmtKind::Let(_, r) | StmtKind::Do(r) => self.rhs_sites(r, seen, f),
            _ => {}
        }
        walk::defines(s).for_each(&mut *f);
    }

    /// `bind_sites` of the right side `r`, not of the local it is bound to.
    fn rhs_sites(&self, r: &Rhs, seen: &mut FxHashSet<LocalId>, f: &mut dyn FnMut(LocalId)) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.rhs_sites(r, seen, f));
        }
        let mut in_place = Vec::new();
        walk::atoms(r, &mut |a| {
            if let Atom::Local(c) = a
                && (self.inline_tail.contains_key(c) || self.inline_apply.contains_key(c))
            {
                in_place.push(*c);
            }
        });
        for c in in_place {
            if seen.insert(c) {
                self.all[&c].body.stmts.iter().for_each(|s| self.bind_sites(s, seen, f));
            }
        }
        if let Rhs::Case(c) = r {
            c.arms.iter().filter_map(|a| a.bind).for_each(&mut *f);
        }
        for b in walk::blocks(r) {
            b.stmts.iter().for_each(|s| self.bind_sites(s, seen, f));
        }
    }

    /// Whether the statement being written moves `l`.
    pub(super) fn moved(&self, l: LocalId) -> bool {
        self.moves.binary_search(&l).is_ok() && (self.cut.pinned.is_empty() || !self.cut.pinned.contains(&l))
    }

    /// Whether `l` is read as the local it copies (`Stmt::in_place`).
    pub(super) fn is_alias(&self, l: LocalId) -> bool {
        self.alias.contains_key(&l)
    }

    /// `a`, or the local it copies where it is read as that (`Stmt::in_place`).
    pub(super) fn resolve(&self, a: &Atom) -> Atom {
        match a {
            Atom::Local(l) if let Some(y) = self.alias.get(l) => Atom::Local(*y),
            a => a.clone(),
        }
    }

    pub(super) fn name(&self, l: LocalId) -> String {
        format!("l{l}")
    }

    /// The expression `e` makes for the statement `s`, inside a borrow of each global variable
    /// `global_alias` reads in it, the local a reference to it there.
    fn with_globals(&mut self, s: &Stmt, e: impl FnOnce(&mut Self) -> R<String>) -> R<String> {
        let mut here = FxHashMap::default();
        count_atoms(s, &mut here);
        let mut ls: Vec<(LocalId, GlobalId)> = here.keys().filter_map(|l| self.global_alias.get(l).map(|g| (*l, *g))).collect();
        ls.sort_unstable();
        for (l, _) in &ls {
            self.repr[*l as usize] = borrowed(self.f, *l);
        }
        let below = self.cut.captured_below;
        if !ls.is_empty() && below == 0 {
            self.cut.captured_below = self.declared.depth();
        }
        for (l, _) in &ls {
            self.declared.insert(*l);
        }
        let r = e(self);
        self.cut.captured_below = below;
        for (l, _) in &ls {
            self.repr[*l as usize] = Repr::Plain;
            self.declared.hide(*l);
        }
        let mut e = r?;
        for (l, gi) in ls.into_iter().rev() {
            e = format!("with_g{gi}(|{}| -> Result<_, Error> {{ Ok({e}) }})?", self.name(l));
        }
        Ok(e)
    }

    pub(super) fn cx(&mut self) -> &'static str {
        if self.closure_depth == 0 {
            self.used_cx = true;
        }
        "cx"
    }

    pub(super) fn fresh(&mut self, base: &str) -> String {
        self.fresh += 1;
        format!("{base}{}", self.fresh)
    }

    fn is_declared(&self, l: LocalId) -> bool {
        self.declared.any(l)
    }

    // Atoms.

    /// The value of `a`, moved where this statement reads it for the last time and once.
    pub(super) fn read(&mut self, _g: &mut Gen, a: &Atom) -> R<String> {
        if let Atom::Local(l) = a
            && let Some(y) = self.alias.get(l).copied()
        {
            return self.read(_g, &Atom::Local(y));
        }
        Ok(match a {
            Atom::Word(n, t) => match _g.rty(t)?.as_str() {
                "u64" => format!("{n}u64"),
                "i64" if (*n as i64) < 0 => format!("({}i64)", *n as i64),
                "i64" => format!("{n}i64"),
                r => format!("<{r} as rt::Word>::from_word({n}u64)"),
            },
            Atom::Float(x, t) => match _g.rty(t)?.as_str() {
                "f64" => format!("{x:?}f64"),
                r => format!("<{r} as rt::Float>::from_float({x:?}f64)"),
            },
            Atom::Lit(i) => format!("lit{i}()"),
            Atom::Nothing => "()".into(),
            Atom::Local(l) => {
                let n = self.name(*l);
                let ty = &self.f.local(*l).ty;
                match self.repr[*l as usize] {
                    Repr::Plain if word(ty) || *ty == Ty::Nothing => n,
                    Repr::Plain if self.moved(*l) => n,
                    Repr::Plain | Repr::Borrowed => format!("{n}.clone()"),
                    Repr::Cell => format!("{n}.get()"),
                    Repr::RefCell if self.moved(*l) => format!("{n}.into_inner()"),
                    Repr::RefCell => format!("{n}.borrow().clone()"),
                    Repr::FnVal | Repr::FnValRef => format!("{n}.clone()"),
                    Repr::FnRef | Repr::Frozen | Repr::FnArg => format!("{n}.freeze()"),
                    Repr::ByRef => return Err(format!("the closure {n} read as a value")),
                }
            }
        })
    }

    /// A reference to the value of `a`.
    pub(super) fn refer(&mut self, g: &mut Gen, a: &Atom) -> R<String> {
        if let Atom::Local(l) = a
            && let Some(y) = self.alias.get(l).copied()
        {
            if self.repr[y as usize] == Repr::RefCell {
                return Ok(format!("&*{}.borrow()", self.name(y)));
            }
            return self.refer(g, &Atom::Local(y));
        }
        Ok(match a {
            Atom::Local(l) => {
                let n = self.name(*l);
                match self.repr[*l as usize] {
                    Repr::Plain | Repr::FnVal | Repr::Frozen | Repr::FnArg => format!("&{n}"),
                    Repr::Borrowed | Repr::FnRef | Repr::FnValRef => n,
                    Repr::Cell => format!("&{n}.get()"),
                    Repr::RefCell => format!("&{n}.borrow().clone()"),
                    Repr::ByRef => return Err(format!("the closure {n} read as a value")),
                }
            }
            a => format!("&{}", self.read(g, a)?),
        })
    }

    /// The function value the local `l` holds, of its own.
    pub(super) fn frozen(&self, l: LocalId) -> String {
        let n = self.name(l);
        match self.repr[l as usize] {
            Repr::FnVal | Repr::FnValRef => format!("{n}.clone()"),
            Repr::RefCell => format!("{n}.borrow().clone()"),
            _ => format!("{n}.freeze()"),
        }
    }

    /// The call of the function `a` on `x`.
    pub(super) fn call_fn(&mut self, a: &Atom, x: &str) -> R<String> {
        let Atom::Local(l) = a else { return Err("a call of no function".into()) };
        let n = self.name(*l);
        let cx = self.cx();
        Ok(match self.repr[*l as usize] {
            Repr::ByRef if self.lends_param(*l) => format!("{n}({cx}, &{x})"),
            Repr::ByRef => format!("{n}({cx}, {x})"),
            Repr::FnRef | Repr::Frozen | Repr::FnVal | Repr::FnValRef | Repr::FnArg => format!("{n}.call({cx}, {x})"),
            // The call may bind it again.
            Repr::RefCell => format!("{{ let f = {n}.borrow().clone(); f.call({cx}, {x}) }}"),
            r => return Err(format!("a call of {n} held as {r:?}")),
        })
    }

    /// `a` as the argument of a function parameter, `&dyn rt::Func` where `erase` and its Rust
    /// type is made from the type parameters of the function written.
    pub(super) fn fn_arg(&mut self, g: &mut Gen, a: &Atom, erase: bool) -> R<String> {
        let Atom::Local(l) = a else { return Err("a function argument that is no local".into()) };
        let n = self.name(*l);
        Ok(match self.repr[*l as usize] {
            Repr::FnRef | Repr::FnValRef => n,
            Repr::FnVal => format!("&{n}"),
            Repr::RefCell => format!("&{n}.borrow().clone()"),
            Repr::Frozen | Repr::FnArg if erase => {
                let (pa, pr) = g.fn_parts(&self.f.local(*l).ty)?;
                format!("&{n} as &dyn rt::Func<{pa}, {pr}>")
            }
            Repr::Frozen | Repr::FnArg => format!("&{n}"),
            r => return Err(format!("the function argument {n} held as {r:?}")),
        })
    }

    /// Binds `l` to the value `v` in the current Rust scope: a `let` where it is new, else an
    /// assignment.
    pub(super) fn bind(&mut self, g: &mut Gen, l: LocalId, v: &str, out: &mut String) -> R<()> {
        let n = self.name(l);
        let ty = self.f.local(l).ty.clone();
        if self.is_declared(l) {
            if self.declared.level(l) < Some(self.cut.piece_base) && !matches!(self.repr[l as usize], Repr::Plain | Repr::FnVal | Repr::Cell | Repr::RefCell) {
                return Err(format!("a part cut out of a function binds {n} of the code around it"));
            }
            match self.repr[l as usize] {
                Repr::Cell => writeln!(out, "{n}.set({v});").unwrap(),
                Repr::RefCell => writeln!(out, "{n}.set({v});").unwrap(),
                _ => writeln!(out, "{n} = {v};").unwrap(),
            }
            return Ok(());
        }
        self.declared.insert(l);
        let rt = self.local_ty(g, l, &ty)?;
        match self.repr[l as usize] {
            Repr::Cell => {
                writeln!(out, "{n} = Cell::new({v});").unwrap();
                self.declared.head(n, format!("Cell<{rt}>"));
            }
            Repr::RefCell => {
                writeln!(out, "{n} = rt::Shared::new({v});").unwrap();
                self.declared.head(n, format!("rt::Shared<{rt}>"));
            }
            _ => {
                writeln!(out, "{n} = {v};").unwrap();
                self.declared.head(n, rt);
            }
        }
        Ok(())
    }

    fn local_ty(&mut self, g: &mut Gen, l: LocalId, ty: &Ty) -> R<String> {
        match self.repr[l as usize] {
            Repr::FnRef => {
                let (a, b) = g.fn_parts(ty)?;
                Ok(format!("&dyn rt::Func<{a}, {b}>"))
            }
            Repr::FnValRef => {
                let (a, b) = g.fn_parts(ty)?;
                Ok(format!("&rt::FnVal<{a}, {b}>"))
            }
            _ => g.rty(ty),
        }
    }

    // Blocks and statements.

    /// `b` as a Rust block expression, its locals its own.
    fn block_expr(&mut self, g: &mut Gen, b: &'f Block) -> R<String> {
        self.declared.push([]);
        let r = self.block_parts(g, b);
        let head = self.declared.take_head();
        self.declared.pop();
        let (stmts, ret) = r?;
        Ok(format!("{{\n{head}{stmts}{ret}\n}}"))
    }

    pub(super) fn stmt(&mut self, g: &mut Gen, s: &'f Stmt, out: &mut String) -> R<()> {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.stmt(g, s, out));
        }
        self.moves.clone_from(&s.moves);
        self.moves.sort_unstable();
        self.span = s.span.as_ref();
        match &s.kind {
            StmtKind::Let(l, r) => {
                if self.inline_tail.contains_key(l) || self.inline_apply.contains_key(l) || self.alias.contains_key(l) || self.global_alias.contains_key(l) {
                    return Ok(());
                }
                if let Rhs::Closure(c) = r
                    && c.kind == ClosureKind::ByRef
                {
                    let e = self.by_ref(g, *l, c, out)?;
                    let n = self.name(*l);
                    self.declared.insert(*l);
                    writeln!(out, "{n} = {e};").unwrap();
                    self.declared.head(n, "_".into());
                    return Ok(());
                }
                if let Rhs::Field(x) = r
                    && self.field_at(g, *l, x, !s.lends.is_empty(), out)?
                {
                    return Ok(());
                }
                let taken = match r {
                    Rhs::Global(i) if s.take => Some(format!("take_g{i}()")),
                    Rhs::Atom(Atom::Local(y)) if s.take && self.repr[*y as usize] == Repr::RefCell => Some(format!("{}.take()", self.name(*y))),
                    _ => None,
                };
                if let Some(v) = taken {
                    return self.bind(g, *l, &v, out);
                }
                let ty = self.f.local(*l).ty.clone();
                let e = self.with_globals(s, |fc| fc.rhs(g, r, &ty))?;
                self.bind(g, *l, &e, out)
            }
            StmtKind::Do(Rhs::Define(gl, b)) => {
                let v = self.block_expr(g, b)?;
                let t = &g.p.globals[*gl as usize].ty;
                match matches!(t.carrier(), Some(Carrier::Word | Carrier::Float | Carrier::Str)) {
                    true => writeln!(out, "set_g{gl}(match &settings.g{gl} {{\nSome(v) => v.clone(),\nNone => {v}\n}});").unwrap(),
                    false => writeln!(out, "set_g{gl}({v});").unwrap(),
                }
                Ok(())
            }
            StmtKind::Do(r) => {
                let e = self.with_globals(s, |fc| fc.rhs(g, r, &Ty::Nothing))?;
                writeln!(out, "let _ = {e};").unwrap();
                Ok(())
            }
            StmtKind::SetGlobal(gl, a) => {
                let v = self.read(g, a)?;
                writeln!(out, "set_g{gl}({v});").unwrap();
                Ok(())
            }
            StmtKind::Unpack(ls, a) => {
                let moved = matches!(a, Atom::Local(l) if self.moved(*l) && self.repr[*l as usize] == Repr::Plain && !self.is_alias(*l));
                let v = match moved {
                    true => self.read(g, a)?,
                    false => self.refer(g, a)?,
                };
                let name = |k: usize| ls[k].map_or("_".to_string(), |_| self.fresh("t"));
                let (parts, at) = match named(ls.len(), name) {
                    Some((pattern, names)) => {
                        writeln!(out, "let {pattern} = {v};").unwrap();
                        // Of a tuple not moved the names are references.
                        (names, if moved { ["&", ""] } else { ["", "*"] })
                    }
                    None => {
                        let tmp = self.fresh("t");
                        writeln!(out, "{tmp} = {v};").unwrap();
                        self.declared.head(tmp.clone(), "_".into());
                        ((0..ls.len()).map(|k| format!("{tmp}.{k}")).collect(), ["&", ""])
                    }
                };
                let mut lends = s.lends.clone();
                lends.sort_unstable();
                for (l, part) in ls.iter().zip(parts) {
                    let Some(l) = *l else { continue };
                    if lends.binary_search(&l).is_ok() {
                        writeln!(out, "let {} = {}{part};", self.name(l), at[0]).unwrap();
                        if let (false, Atom::Local(o)) = (moved, a) {
                            self.cut.lend(l, *o);
                        }
                        self.declared.insert(l);
                        self.repr[l as usize] = borrowed(self.f, l);
                        continue;
                    }
                    let v = match moved || word(&self.f.local(l).ty) {
                        true => format!("{}{part}", at[1]),
                        false => format!("{part}.clone()"),
                    };
                    self.bind(g, l, &v, out)?;
                }
                Ok(())
            }
        }
    }

    /// The variant of each tag of the sum `t` at the places `at`.
    fn variants(&mut self, g: &mut Gen, t: &Ty, at: &[Place]) -> R<Vec<String>> {
        let name = g.rty(t)?;
        let s = sum_of(t).ok_or("a field of no sum")?;
        let one = |p: &Place| s.tags.iter().position(|(n, _)| *n == p.tag).map(|k| format!("{name}::V{k}"));
        at.iter().map(|p| one(p).ok_or_else(|| "a field of a tag the sum lacks".into())).collect()
    }

    /// A reference, in parentheses, to the field `x`.
    fn field_ref(&mut self, g: &mut Gen, x: &Field) -> R<String> {
        let path = |of: &str, p: &Place| if p.of == 1 { format!("&{of}") } else { format!("&({of}).{}", field(p.at, p.of)) };
        if let Atom::Local(l) = &x.on
            && let Some(Open { name: h, whole: false }) = self.open.get(l)
        {
            let arms: Vec<String> = x.at.iter().enumerate().map(|(k, p)| format!("{} => {}", one_of(k, x.at.len(), "p"), path("*p", p))).collect();
            return Ok(format!("(match &{h} {{ {} }})", arms.join(", ")));
        }
        let vs = self.variants(g, &self.atom_ty(&x.on), &x.at)?;
        let arms: Vec<String> = vs.iter().zip(x.at.iter()).map(|(v, p)| format!("{v}(p) => {}", path("**p", p))).chain(self.others(&x.on, &x.at)).collect();
        let of = match &x.on {
            Atom::Local(l) if let Some(o) = self.open.get(l) => format!("&{}", o.name),
            on => self.refer(g, on)?,
        };
        Ok(format!("(match {of} {{ {} }})", arms.join(", ")))
    }

    /// Binds `l` to the field `x`: a reference to it where `lent`, or the value moved out, the rest then
    /// held in a local of its own (`open`), where it may be; else false.
    fn field_at(&mut self, g: &mut Gen, l: LocalId, x: &Field, lent: bool, out: &mut String) -> R<bool> {
        if lent {
            let v = self.field_ref(g, x)?;
            writeln!(out, "let {} = {v};", self.name(l)).unwrap();
            if let Atom::Local(o) = x.on {
                self.cut.lend(l, o);
            }
            self.declared.insert(l);
            self.repr[l as usize] = borrowed(self.f, l);
            return Ok(true);
        }
        let Atom::Local(on) = x.on else { return Ok(false) };
        if !x.takes {
            return Ok(false);
        }
        let had = self.open.get(&on).cloned();
        // A part may hold `on` by reference, where it takes apart a copy.
        let whole = match self.repr[on as usize] {
            Repr::Borrowed => format!("{}.clone()", self.name(on)),
            _ => self.name(on),
        };
        if had.as_ref().is_none_or(|o| o.whole)
            && let Some(left) = self.left_in(g, l)?
        {
            let name = match had {
                Some(o) => o.name,
                None => {
                    let name = self.fresh("t");
                    writeln!(out, "let mut {name} = {whole};").unwrap();
                    self.open.insert(on, Open { name: name.clone(), whole: true });
                    name
                }
            };
            let vs = self.variants(g, &self.atom_ty(&x.on), &x.at)?;
            let arms: Vec<String> = vs.iter().zip(x.at.iter()).map(|(v, p)| {
                let path = if p.of == 1 { String::new() } else { format!(".{}", field(p.at, p.of)) };
                format!("{v}(p) => match rt::Carried::alone(p) {{ Some(t) => std::mem::replace(&mut (*t){path}, {left}), None => (**p){path}.clone() }}")
            }).chain(self.others(&x.on, &x.at)).collect();
            self.bind(g, l, &format!("match &mut {name} {{ {} }}", arms.join(", ")), out)?;
            return Ok(true);
        }
        let n = x.at.len();
        let puts: Vec<(String, String)> = x.at.iter().map(|p| put_in(p.of, &[(p.at, "v".into(), "()".into())])).collect();
        let arms: Vec<String> = match &had {
            Some(Open { whole: false, .. }) => puts.iter().enumerate().map(|(k, (p, e))| format!("{} => (v, {})", one_of(k, n, p), one_of(k, n, e))).collect(),
            _ => {
                let vs = self.variants(g, &self.atom_ty(&x.on), &x.at)?;
                vs.iter().zip(&puts).enumerate().map(|(k, (v, (p, e)))| format!("{v}(p) => {{ let {p} = rt::Carried::into_inner(p); (v, {}) }}", one_of(k, n, e))).chain(self.others(&x.on, &x.at)).collect()
            }
        };
        let of = had.map_or(whole, |o| o.name);
        let (v, rest) = (self.fresh("t"), self.fresh("t"));
        writeln!(out, "let ({v}, {rest}) = match {of} {{ {} }};", arms.join(", ")).unwrap();
        self.open.insert(on, Open { name: rest, whole: false });
        self.bind(g, l, &v, out)?;
        Ok(true)
    }

    /// A value of the type of `l`, a sum, to leave where the one of `l` is moved out: the empty one of a tag
    /// that carries nothing, or one of `rt::Carried::empty`.
    fn left_in(&mut self, g: &mut Gen, l: LocalId) -> R<Option<String>> {
        let ty = &self.f.local(l).ty;
        if ty.opt_of().is_some() {
            return Ok(Some("None".into()));
        }
        let Some(s) = sum_of(ty) else { return Ok(None) };
        let name = g.rty(ty)?;
        Ok(Some(match s.tags.iter().position(|(_, c)| c.is_none()) {
            Some(k) => format!("{name}::V{k}"),
            None => format!("{name}::V0(rt::Carried::empty())"),
        }))
    }

    /// The arm of a `match` on `on` for the tags without a place in `at`, which the value has not.
    fn others(&self, on: &Atom, at: &[Place]) -> Option<String> {
        (sum_of(&self.atom_ty(on))?.tags.len() > at.len()).then(|| "_ => unreachable!(\"a field of another tag\")".to_string())
    }

    fn change(&mut self, g: &mut Gen, c: &Change, ty: &Ty) -> R<String> {
        if let Some(from) = c.from {
            return self.made_in(g, c, from, ty);
        }
        let (_, first) = c.with.first().ok_or("a change of nothing")?;
        let vs = self.variants(g, &self.atom_ty(&c.on), first)?;
        let mut with: Vec<String> = c.with.iter().map(|(a, _)| self.read(g, a)).collect::<R<_>>()?;
        let names: Vec<String> = if vs.len() > 1 { with.iter().map(|_| self.fresh("t")).collect() } else { std::mem::take(&mut with) };
        let open = match &c.on {
            Atom::Local(l) => self.open.remove(l),
            _ => None,
        };
        let moved = open.is_some() || matches!(self.resolve(&c.on), Atom::Local(l) if self.moved(l));
        let how = if moved { "changed" } else { "copied" };
        let mut arms = Vec::new();
        for (k, v) in vs.iter().enumerate() {
            let mut puts: Vec<(Place, &String)> = c.with.iter().zip(&names).map(|((_, at), x)| (at[k], x)).collect();
            puts.sort_unstable_by_key(|(p, _)| p.at);
            let of = first[k].of;
            arms.push(match open {
                Some(Open { whole: false, .. }) => {
                    let puts: Vec<_> = puts.iter().map(|(p, x)| (p.at, "_".to_string(), x.to_string())).collect();
                    let (p, e) = put_in(of, &puts);
                    format!("{} => {v}(rt::Carried::new({e}))", one_of(k, vs.len(), &p))
                }
                _ if puts.len() == of => {
                    let puts: Vec<_> = puts.iter().map(|(p, x)| (p.at, String::new(), x.to_string())).collect();
                    let e = put_in(of, &puts).1;
                    match moved {
                        true => format!("{v}(p) => {v}(rt::Carried::put(p, {e}))"),
                        false => format!("{v}(_) => {v}(rt::Carried::new({e}))"),
                    }
                }
                _ => {
                    let path = |p: &Place| if of == 1 { String::new() } else { format!(".{}", field(p.at, of)) };
                    let sets: String = puts.iter().map(|(p, x)| format!(" (*t){} = {x};", path(p))).collect();
                    format!("{v}(p) => {v}(rt::Carried::{how}(p, |t| {{{sets} }}))")
                }
            });
        }
        if !matches!(open, Some(Open { whole: false, .. })) {
            arms.extend(self.others(&c.on, first));
        }
        let of = match open {
            Some(h) => h.name,
            None if moved => self.read(g, &c.on)?,
            None => self.refer(g, &c.on)?,
        };
        let held = if with.is_empty() { String::new() } else { format!("let {} = {}; ", spaced(&names), spaced(&with)) };
        Ok(format!("{{ {held}match {of} {{ {} }} }}", arms.join(", ")))
    }

    /// The value of type `ty` that `c` makes in the memory of its value, of the tag `from`.
    fn made_in(&mut self, g: &mut Gen, c: &Change, from: Sym, ty: &Ty) -> R<String> {
        let with: Vec<String> = c.with.iter().map(|(a, _)| self.read(g, a)).collect::<R<_>>()?;
        let mut puts: Vec<(usize, String, String)> = c.with.iter().zip(with).map(|((_, at), x)| (at[0].at, String::new(), x)).collect();
        puts.sort_unstable_by_key(|p| p.0);
        let e = put_in(puts.len(), &puts).1;
        let v = &self.variants(g, ty, &c.with[0].1)?[0];
        let open = match &c.on {
            Atom::Local(l) => self.open.remove(l),
            _ => None,
        };
        let moved = matches!(open, Some(Open { whole: true, .. })) || open.is_none() && matches!(self.resolve(&c.on), Atom::Local(l) if self.moved(l));
        if !moved {
            return Ok(format!("{v}(rt::Carried::new({e}))"));
        }
        let at = [Place { tag: from, at: 0, of: 1 }];
        let old = &self.variants(g, &self.atom_ty(&c.on), &at)?[0];
        let others = self.others(&c.on, &at).map_or_else(String::new, |o| format!(", {o}"));
        let of = match open {
            Some(h) => h.name,
            None => self.read(g, &c.on)?,
        };
        let t = self.fresh("t");
        Ok(format!("{{ let {t} = {e}; match {of} {{ {old}(p) => {v}(rt::Carried::put_as(p, {t})){others} }} }}"))
    }

    /// The expression of `r`, a value of type `ty`.
    fn rhs(&mut self, g: &mut Gen, r: &'f Rhs, ty: &Ty) -> R<String> {
        Ok(match r {
            Rhs::Atom(a) => match a {
                Atom::Local(l) if matches!(self.f.local(*l).ty, Ty::Fn(..)) => self.frozen(*l),
                a => self.read(g, a)?,
            },
            Rhs::Global(i) => format!("g{i}()"),
            Rhs::Call(c) => self.at_here(|fc| fc.call(g, c))?,
            Rhs::Builtin(b) => self.at_here(|fc| fc.builtin(g, b, ty))?,
            Rhs::Same(a, b) => {
                let a = self.refer(g, a)?;
                let b = self.refer(g, b)?;
                g.truth(ty, &format!("rt::Same::same({a}, {b})"))?
            }
            Rhs::Method(m) => self.at_here(|fc| fc.method(g, m, ty))?,
            Rhs::Case(c) => self.case(g, c)?,
            Rhs::Tag(t) => {
                let tt = ty.clone();
                match tt.opt_of() {
                    Some(_) => match &t.value {
                        Some(v) => format!("Some({})", self.read(g, v)?),
                        None => "None".into(),
                    },
                    None => {
                        let name = g.rty(&tt)?;
                        let s = sum_of(&tt).ok_or("a tag of no sum")?;
                        let k = s.tags.iter().position(|(n, _)| **n == *t.name).ok_or("a tag the sum lacks")?;
                        match &t.value {
                            Some(v) => format!("{name}::V{k}(rt::Carried::new({}))", self.read(g, v)?),
                            None => format!("{name}::V{k}"),
                        }
                    }
                }
            }
            Rhs::Field(x) => {
                let v = self.field_ref(g, x)?;
                match word(ty) {
                    true => format!("*{v}"),
                    false => format!("{v}.clone()"),
                }
            }
            Rhs::Change(c) => self.change(g, c, ty)?,
            Rhs::Tuple(xs) => {
                let xs: Vec<String> = xs.iter().map(|x| self.read(g, x)).collect::<R<_>>()?;
                tuple_of(&xs, spaced)
            }
            Rhs::Closure(c) => self.copy_closure(g, c, ty)?,
            Rhs::Apply(a) => self.at_here(|fc| fc.apply(g, a))?,
            Rhs::Freeze(a) => match a {
                Atom::Local(l) => self.frozen(*l),
                _ => return Err("a freeze of no local".into()),
            },
            Rhs::Convert(c, a) => {
                let v = self.read(g, a)?;
                let tmp = self.fresh("c");
                let e = self.conv_expr(g, c, &tmp, &self.atom_ty(a), ty)?;
                format!("{{ let {tmp} = {v}; {e} }}")
            }
            Rhs::Scope(_) => return Err("a scope outside a binding".into()),
            Rhs::Define(..) => return Err("a definition inside an expression".into()),
        })
    }

    /// The conversion `c` of the value the Rust expression `v` gives, a value of `in_ty`, to a
    /// value of `out`.
    pub(super) fn conv_expr(&mut self, g: &mut Gen, c: &Conv, v: &str, in_ty: &Ty, out: &Ty) -> R<String> {
        match c {
            Conv::Fn { f, .. } => {
                let h = g.p.function(*f);
                let short = tenon_lang::ir::short_name(h.name);
                let mut args = Vec::new();
                for q in &h.params {
                    args.push(match pass_of(q) {
                        Pass::Ref => format!("&{v}"),
                        Pass::Value => v.to_string(),
                        Pass::Fn => format!("&{v}"),
                    });
                }
                if h.input.is_some() {
                    args.push(match input_pass(h) {
                        Pass::Ref => format!("&{v}"),
                        _ => v.to_string(),
                    });
                }
                let cx = self.cx();
                Ok(format!("{}?", super::calls::entered(cx, &format!("{short:?}"), 1, format!("f{f}({CX_ARG}{f}{CX_ARG}{})", args.join(", ")), None)))
            }
            Conv::Builtin { callee, .. } if callee.host.is_none() => {
                let tag = callee.name.name();
                match out.opt_of() {
                    Some(_) if opt_tags().is_some_and(|o| o.contains(&(tag, true))) => Ok(format!("Some({v})")),
                    _ => {
                        let name = g.rty(out)?;
                        let s = sum_of(out).ok_or_else(|| format!("the built-in {} without a Rust function", callee.name))?;
                        let k = s.tags.iter().position(|(n, c)| **n == *tag && c.is_some()).ok_or_else(|| format!("the built-in {} without a Rust function", callee.name))?;
                        Ok(format!("{name}::V{k}(rt::Carried::new({v}))"))
                    }
                }
            }
            Conv::Builtin { callee, .. } => {
                let b = BuiltinCall { callee: callee.clone(), types: Vec::new(), dicts: Vec::new(), args: Vec::new(), last: None, tail: false };
                let r = super::calls::with_here(None, || self.host_call(g, &b, &[], Some(HostLast::Expr(v.to_string(), in_ty.clone())), out))?;
                let whole = declared(callee).and_then(|s| s.param(0)).is_some_and(|p| matches!(p.ty, Ty::Var(_)));
                // What the call borrows of `v` ends with the statement, before `v` is dropped.
                Ok(if whole { r } else { format!("{{ let r = {r}; r }}") })
            }
        }
    }
}

/// The pattern or expression `x`, the one of number `k` of `n` types held in one value.
fn one_of(k: usize, n: usize, x: &str) -> String {
    let errs = "Err(".repeat(k);
    match k + 1 == n {
        true => format!("{errs}{x}{}", ")".repeat(k)),
        false => format!("{errs}Ok({x}){}", ")".repeat(k)),
    }
}

pub(super) fn local(a: &Atom) -> R<LocalId> {
    match a {
        Atom::Local(l) => Ok(*l),
        _ => Err("an atom that is no local".into()),
    }
}
