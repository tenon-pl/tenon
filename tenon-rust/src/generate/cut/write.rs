//! The parts cut out of a function's code written as Rust functions `c{n}`, with what each takes
//! of the code around it and what it gives back.

use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt::Write;
use tenon_lang::ir::*;
use super::{Bundle, Frame, Item, Items, names, tuple};
use super::index::Index;
use crate::generate::{R, Gen, Repr};
use crate::generate::body::Fc;
use crate::generate::types::copy;

type Slot = (LocalId, Option<(String, String)>);

/// A local of the code around a part that the part may read, as it is held around it; one taken
/// by value the part gives `back` where it binds it and the code after the part reads it.
/// One the part binds before reading it is `fresh`, declared in the part; one `captured` by the
/// closure around a statement reading a global variable in place is given as a copy; a `field` is
/// taken in the bundle.
struct Outer {
    l: LocalId,
    repr: Repr,
    by_value: bool,
    back: bool,
    captured: bool,
    fresh: bool,
    field: bool,
}

impl<'f> Fc<'f> {
    /// The items `from..to` of `b` written as the function `c{n}`, and the code calling it: where
    /// `rest`, the rest of the block and its value, the call the expression of the value; else a
    /// part run in turn, the call a statement binding what it gives back. `base`: the number of
    /// guards of scopes opened outside the block.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cut(&mut self, g: &mut Gen, items: &Items<'f>, from: usize, to: usize, b: &'f Block, base: usize, rest: bool) -> R<String> {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.cut(g, items, from, to, b, base, rest));
        }
        let n = g.cuts;
        g.cuts += 1;
        let ix = self.index();
        let lo = ix.start(items, from, b);
        let hi = if rest { ix.block_end(b) } else { ix.start(items, to, b) };
        let fields = self.cut.bundle.as_ref().map(|bd| bd.fields.clone());
        let mut touched = None;
        let mut reads = match &self.cut.bundle {
            Some(bd) => {
                let r = bd.reads(&ix, &self.declared, lo, hi);
                let mut all: Vec<LocalId> = r.used.iter().chain(&r.moved).chain(&r.bound).copied().collect();
                all.sort_unstable();
                all.dedup();
                touched = Some(std::rc::Rc::from(all));
                r
            }
            None => {
                let (mut r, whole) = ix.scan(lo, hi, &|x| self.all.contains_key(&x) && !self.inline_tail.contains_key(&x) && !self.inline_apply.contains_key(&x));
                for x in whole {
                    let c = self.all[&x];
                    r.used.extend(self.bodies().reads(c).iter().chain(c.captures.iter().map(|(o, _)| o)));
                    r.bound.extend(self.bodies().binds(c).iter().chain([&x]));
                }
                r
            }
        };
        let made: Vec<LocalId> = reads.used.iter().filter(|l| self.all.contains_key(l) && self.declared.any(**l)).copied().collect();
        for c in made {
            reads.used.extend(self.bodies().reads(self.all[&c]).iter().copied());
        }
        if let Some(Some(c)) = self.cut.conts.last_mut() {
            c.1 = usize::MAX;
        }
        let opened = self.cut.conts.len();
        let mut ls: Vec<LocalId> = reads.used.iter().chain(&reads.moved).chain(&reads.bound).copied().filter(|l| self.declared.any(*l) && !fields.as_ref().is_some_and(|fields| fields.contains(l))).collect();
        ls.sort_unstable();
        ls.dedup();
        let lent: FxHashSet<LocalId> = ls.iter().copied().filter(|l| reads.moved.contains(l) && self.repr[*l as usize] == Repr::Plain && !copy(&self.f.local(*l).ty) && self.lent_out(*l)).collect();
        let next = (!rest).then(|| (hi, ix.block_end(b)));
        let root = fields.is_none();
        let (mut outer, mut pinned, mut hidden) = (Vec::new(), Vec::new(), Vec::new());
        for l in ls {
            let repr = self.repr[l as usize];
            let ty = &self.f.local(l).ty;
            let captured = self.declared.level(l) < Some(self.cut.captured_below);
            let bound = reads.bound.contains(&l) && matches!(repr, Repr::Plain | Repr::FnVal);
            let back = bound && !ix.moved_last(l, lo, hi) && (next.is_some_and(|(a, z)| ix.read_in(l, a, z)) || self.read_after(&ix, l));
            if bound && !(ix.read_first(l, lo, hi) || (back || ix.read_in(l, lo, hi)) && self.live_in(&ix, &items[from..to], l, back)) {
                hidden.push((l, self.declared.hide(l)));
                outer.push(Outer { l, repr, by_value: false, back, captured, fresh: true, field: false });
                continue;
            }
            let by_value = bound || repr == Repr::Plain && (copy(ty) || reads.moved.contains(&l) && !captured && !lent.contains(&l));
            let field = root && !back && !captured && !bound && (!by_value || copy(ty));
            self.repr[l as usize] = match repr {
                Repr::Plain if !by_value => Repr::Borrowed,
                Repr::FnVal if !by_value => Repr::FnValRef,
                r => r,
            };
            if (repr == Repr::RefCell || captured) && self.cut.pinned.insert(l) {
                pinned.push(l);
            }
            outer.push(Outer { l, repr, by_value, back, captured, fresh: false, field });
        }
        let closes = match rest {
            true => self.guards.len() - base,
            false => items[from..to].iter().fold((0, 0), |(open, k), it| match it {
                Item::Open(_) => (open + 1, k),
                Item::Close(..) if open > 0 => (open - 1, k),
                Item::Close(..) => (open, k + 1),
                Item::Stmt(_) => (open, k),
            }).1,
        };
        let guards = self.guards.split_off(self.guards.len() - closes);
        let saved = (self.cut.depth, self.cut.width, self.cut.piece, self.cut.piece_base, self.cut.again, std::mem::take(&mut self.cut.extra), std::mem::take(&mut self.guards), self.cut.captured_below);
        (self.cut.depth, self.cut.width, self.cut.piece, self.cut.again, self.cut.captured_below) = (1, 0, Some(n), false, 0);
        self.guards = guards.clone();
        self.declared.push(hidden.iter().map(|(l, _)| *l));
        self.cut.piece_base = self.declared.depth() - 1;
        self.cut.outs.push((opened, FxHashMap::default()));
        for (l, _) in &hidden {
            let t = g.rty(&self.f.local(*l).ty)?;
            self.declared.head(self.name(*l), t);
        }
        if root {
            let fields = std::rc::Rc::new(outer.iter().filter(|o| o.field).map(|o| o.l).collect());
            let direct: std::rc::Rc<[LocalId]> = outer.iter().filter(|o| !o.field && !o.fresh).map(|o| o.l).collect();
            let frame = Frame { lo, hi, base: self.cut.piece_base, found: direct.clone() };
            self.cut.bundle = Some(Bundle { n, level: self.cut.piece_base, fields, direct, used: FxHashSet::default(), asked: false, frames: vec![frame] });
        } else if let (Some(bd), Some(found)) = (self.cut.bundle.as_mut(), touched) {
            bd.frames.push(Frame { lo, hi, base: self.cut.piece_base, found });
        }
        let r = match rest {
            true => self.items(g, items, from, b, 0),
            false => {
                let mut out = String::new();
                self.cut.conts.push(Some((items.clone(), from, b)));
                let r = self.parts(g, items, from, to, b, &mut out);
                self.cut.conts.pop();
                r.map(|_| (g.piece(out), String::new()))
            }
        };
        self.cut.outs.pop();
        if !root && let Some(bd) = self.cut.bundle.as_mut() {
            bd.frames.pop();
        }
        let made: Vec<LocalId> = match rest {
            true => Vec::new(),
            false => self.declared.innermost().into_iter().filter(|l| !hidden.iter().any(|(h, _)| h == l) && !ix.moved_last(*l, lo, hi) && ix.read_in(*l, hi, ix.block_end(b))).collect(),
        };
        let given = std::mem::take(&mut self.guards);
        let head = self.declared.take_head();
        self.declared.pop();
        let again = self.cut.again;
        let extra = std::mem::replace(&mut self.cut.extra, saved.5);
        (self.cut.depth, self.cut.width, self.cut.piece, self.cut.piece_base, self.cut.again, self.guards, self.cut.captured_below) = (saved.0, saved.1, saved.2, saved.3, saved.4, saved.6, saved.7);
        for o in &outer {
            self.repr[o.l as usize] = o.repr;
        }
        for (l, ks) in hidden {
            self.declared.unhide(l, ks);
        }
        for l in pinned {
            self.cut.pinned.remove(&l);
        }
        let (stmts, ret) = r?;
        let mut found = FxHashSet::default();
        let (mut cx, mut settings, mut env) = (false, false, false);
        names(g, &stmts, &mut found, [&mut cx, &mut settings, &mut env]);
        names(g, &ret, &mut found, [&mut cx, &mut settings, &mut env]);
        let (mut params, mut args) = (Vec::new(), Vec::new());
        if cx {
            params.push("cx: &Cx".to_string());
            args.push(self.cx().to_string());
        }
        if settings {
            params.push("settings: &Settings".to_string());
            args.push("settings".to_string());
        }
        let mut takes = String::new();
        let mut bundle = self.cut.bundle.take();
        let (mut plain, mut takes_env) = (false, false);
        if let Some(bd) = bundle.as_mut() {
            let mut own: Vec<LocalId> = found.iter().copied().filter(|l| bd.fields.contains(l)).collect();
            own.sort_unstable();
            bd.used.extend(own.iter().copied());
            plain = root && !bd.asked;
            if !plain && (root || !own.is_empty() || env) {
                for l in &own {
                    writeln!(takes, "let {0} = env.{0};", self.name(*l)).unwrap();
                }
                params.push(format!("env: &E{}", bd.n));
                takes_env = true;
                bd.asked = true;
            }
            if root && !plain {
                let (mut decl, mut init, mut life) = (String::new(), Vec::new(), "");
                for o in outer.iter().filter(|o| bd.used.contains(&o.l)) {
                    let (ty, arg) = self.passed(g, o)?;
                    let name = self.name(o.l);
                    let ty = match ty.strip_prefix('&') {
                        Some(t) => {
                            life = "<'a>";
                            format!("&'a {t}")
                        }
                        None => ty,
                    };
                    writeln!(decl, "{name}: {ty},").unwrap();
                    init.push(if arg == name { name } else { format!("{name}: {arg}") });
                }
                write!(self.cut.cuts, "struct E{n}{life} {{\n{decl}}}\n\n").unwrap();
                args.push(format!("&E{n} {{ {} }}", init.join(", ")));
            } else if takes_env {
                args.push("env".into());
            }
        }
        if !root {
            self.cut.bundle = bundle;
        }
        for o in outer.iter().filter(|o| (found.contains(&o.l) || o.back) && !o.fresh && (!o.field || plain)) {
            let (ty, arg) = self.passed(g, o)?;
            let m = if o.by_value { "mut " } else { "" };
            params.push(format!("{m}{}: {ty}", self.name(o.l)));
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
        let back: Vec<LocalId> = outer.iter().filter(|o| o.back).map(|o| o.l).chain(made.iter().copied()).collect();
        let (mut tys, mut outs) = (Vec::new(), Vec::new());
        if rest {
            tys.push(g.rty(&self.atom_ty(&b.ret))?);
            outs.push(ret);
        }
        for l in &back {
            if !self.owned(*l) {
                return Err(format!("a part cut out of a function gives back {}, which it cannot", self.name(*l)));
            }
            tys.push(self.held_ty(g, *l)?);
            outs.push(self.name(*l));
        }
        for guard in &given {
            tys.push("rt::scope::Scope".into());
            outs.push(guard.clone());
        }
        let (mut ty, mut done) = match rest && back.is_empty() {
            true => (tys.remove(0), outs.remove(0)),
            false => (tuple(&tys), tuple(&outs)),
        };
        if again {
            ty = format!("rt::Next<{ty}, {}>", self.slots_ty(g)?);
            done = format!("rt::Next::Done({done})");
        }
        write!(self.cut.cuts, "#[inline(never)]\nfn c{n}({}) -> Result<{ty}, Error> {{\n{check}{extra}{head}{takes}{stmts}Ok({done})\n}}\n\n", params.join(", ")).unwrap();
        for l in &made {
            self.declared.insert(*l);
            let t = self.held_ty(g, *l)?;
            self.declared.head(self.name(*l), t);
        }
        for guard in &given {
            self.declared.head(guard.clone(), "rt::scope::Scope".into());
        }
        self.guards.extend(given.iter().cloned());
        let call = format!("c{n}({})", args.join(", "));
        let mut got: Vec<String> = back.iter().map(|l| format!("r{l}")).collect();
        let mut sets: String = back.iter().map(|l| format!("{0} = r{1};\n", self.name(*l), l)).collect();
        for guard in &given {
            got.push(format!("r{guard}"));
            writeln!(sets, "{guard} = r{guard};").unwrap();
        }
        if rest {
            got.insert(0, "v".into());
        }
        let (bind, value) = match (rest, back.is_empty() && given.is_empty()) {
            (true, true) => (String::new(), "v"),
            (true, false) => (format!("let {} = v;\n{sets}", tuple(&got)), "v"),
            (false, true) => (String::new(), ""),
            (false, false) => (format!("let {} = v;\n{sets}", tuple(&got)), ""),
        };
        if !again {
            return Ok(match (rest, bind.is_empty()) {
                (true, true) => format!("{call}?"),
                (true, false) => format!("{{\nlet v = {call}?;\n{bind}v\n}}"),
                (false, true) => format!("{call}?;\n"),
                (false, false) => format!("let v = {call}?;\n{bind}"),
            });
        }
        let done = format!("rt::Next::Done(v) => {{\n{bind}{value}\n}}");
        let mut hand = String::new();
        for guard in self.guards.iter().rev().filter(|g| !given.contains(g)) {
            writeln!(hand, "{guard}.hand_over();").unwrap();
        }
        let end = if rest { "" } else { ";\n" };
        if self.cut.piece.is_some() {
            self.cut.again = true;
            return Ok(format!("match {call}? {{\n{done}\nrt::Next::Again(a) => {{\n{hand}return Ok(rt::Next::Again(a));\n}}\n}}{end}"));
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
        Ok(format!("match {call}? {{\n{done}\nrt::Next::Again({}) => {{\n{sets}{hand}continue 'top\n}}\n}}{end}", tuple(&parts)))
    }

    /// The Rust type of the variable holding `l`.
    fn held_ty(&mut self, g: &mut Gen, l: LocalId) -> R<String> {
        let t = g.rty(&self.f.local(l).ty)?;
        Ok(match self.repr[l as usize] {
            Repr::Cell => format!("Cell<{t}>"),
            Repr::RefCell => format!("rt::Shared<{t}>"),
            _ => t,
        })
    }

    /// The Rust type a part takes `o` as and the argument the code around gives it: a function as a
    /// `dyn` reference, since a type parameter per closure type makes rustc's collection of
    /// instances slow.
    fn passed(&mut self, g: &mut Gen, o: &Outer) -> R<(String, String)> {
        let n = self.name(o.l);
        let ty = self.f.local(o.l).ty.clone();
        if o.by_value {
            let arg = if o.captured { format!("{n}.clone()") } else { n.clone() };
            return Ok((g.rty(&ty)?, arg));
        }
        Ok(match o.repr {
            Repr::Plain => (format!("&{}", g.rty(&ty)?), format!("&{n}")),
            Repr::Borrowed => (format!("&{}", g.rty(&ty)?), n),
            Repr::Cell => (format!("&Cell<{}>", g.rty(&ty)?), format!("&{n}")),
            Repr::RefCell => (format!("&rt::Shared<{}>", g.rty(&ty)?), format!("&{n}")),
            Repr::FnVal | Repr::FnValRef => {
                let (a, b) = g.fn_parts(&ty)?;
                let arg = if o.repr == Repr::FnVal { format!("&{n}") } else { n };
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
        })
    }

    /// Whether a local declared borrows the value of `l`: a reference into it, or a closure run by
    /// reference reading it or a reference into it, through references into references.
    fn lent_out(&mut self, l: LocalId) -> bool {
        if self.cut.lent.contains_key(&l) || self.alias.contains_key(&l) {
            return false;
        }
        let h = self.holders();
        let mut todo = vec![l];
        while let Some(x) = todo.pop() {
            if self.cut.lent.contains_key(&x) && self.declared.any(x) {
                return true;
            }
            if h.readers.get(&x).is_some_and(|ms| ms.iter().any(|m| self.declared.any(*m) && matches!(self.repr[*m as usize], Repr::ByRef | Repr::Frozen))) {
                return true;
            }
            let lent = &self.cut.lent;
            todo.extend(self.cut.lent_to.get(&x).into_iter().flatten().copied().filter(|y| lent.get(y) == Some(&x)));
            todo.extend(h.aliases.get(&x).into_iter().flatten().copied().filter(|y| !lent.contains_key(y)));
        }
        false
    }

    /// Whether the code after the part being cut out that `conts` holds, as far as the start of a
    /// closure's body, reads `l`: of the parts around it, each looks at the blocks it opened and
    /// keeps the answer.
    fn read_after(&mut self, ix: &Index, l: LocalId) -> bool {
        let super::Cutting { conts, outs, .. } = &mut self.cut;
        let ranges = |from: usize, to: usize| -> Option<bool> {
            for c in conts[from..to].iter().rev() {
                let Some((its, at, blk)) = c else { return Some(false) };
                if *at != usize::MAX && ix.read_in(l, ix.end(its, *at, blk), ix.block_end(blk)) {
                    return Some(true);
                }
            }
            None
        };
        if let Some(read) = ranges(outs.last().map_or(0, |o| o.0), conts.len()) {
            return read;
        }
        let (mut seen, mut read) = (Vec::new(), false);
        for k in (0..outs.len()).rev() {
            if let Some(r) = outs[k].1.get(&l) {
                read = *r;
                break;
            }
            seen.push(k);
            if let Some(r) = ranges(if k == 0 { 0 } else { outs[k - 1].0 }, outs[k].0) {
                read = r;
                break;
            }
        }
        for k in seen {
            outs[k].1.insert(l, read);
        }
        read
    }

    /// The local whose value `l` is a reference into, through references into references.
    fn root(&self, mut l: LocalId) -> LocalId {
        while let Some(x) = self.cut.lent.get(&l).or_else(|| self.alias.get(&l)) {
            l = *x;
        }
        l
    }

    /// Whether `items` may read `l` before binding it, `after` whether the code after them reads it.
    fn live_in(&mut self, ix: &Index, items: &[Item], l: LocalId, after: bool) -> bool {
        let (read, through) = self.live_seq(items.iter().map(|it| match it {
            Item::Stmt(s) => Live::Stmt(s),
            Item::Open(_) => Live::Pass,
            Item::Close(x, b) => Live::Close(*x, &b.ret),
        }), ix, l);
        read || through && after
    }

    /// Whether `a` reads `l`.
    fn reads_local(&self, ix: &Index, a: &Atom, l: LocalId) -> bool {
        matches!(a, Atom::Local(x) if self.root(*x) == l || (self.inline_tail.contains_key(x) || self.inline_apply.contains_key(x)) && ix.def_reads(*x, l))
    }

    /// For code run in the order of `code`: whether it may read `l` before binding it, and whether
    /// it may end without binding it; each in turn until one reads or binds it on every path.
    fn live_seq<'a>(&mut self, code: impl Iterator<Item = Live<'a>>, ix: &Index, l: LocalId) -> (bool, bool) {
        for c in code {
            let (read, through) = match c {
                Live::Stmt(s) => self.live_stmt(ix, s, l),
                Live::Block(b) => self.live_block(ix, b, l),
                Live::Pass => (false, true),
                Live::Close(x, a) => (self.reads_local(ix, a, l), x != l),
            };
            if read || !through {
                return (read, through);
            }
        }
        (false, true)
    }

    /// `live_seq` of the block `b`, kept for each block and local while the references noted stay.
    fn live_block(&mut self, ix: &Index, b: &Block, l: LocalId) -> (bool, bool) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.live_block(ix, b, l));
        }
        let key = (std::ptr::from_ref(b).addr(), l);
        if let Some(&(lends, r)) = self.cut.live.get(&key)
            && lends == self.cut.lends
        {
            return r;
        }
        let r = match self.live_seq(b.stmts.iter().map(Live::Stmt), ix, l) {
            (false, true) => (self.reads_local(ix, &b.ret, l), true),
            r => r,
        };
        self.cut.live.insert(key, (self.cut.lends, r));
        r
    }

    fn live_stmt(&mut self, ix: &Index, s: &Stmt, l: LocalId) -> (bool, bool) {
        let kept = !walk::defines(s).any(|x| x == l);
        match &s.kind {
            StmtKind::Let(_, r) | StmtKind::Do(r) => {
                let mut read = false;
                walk::atoms(r, &mut |a| read |= self.reads_local(ix, a, l));
                if read {
                    return (true, true);
                }
                match (r, &s.kind) {
                    (Rhs::Case(c), _) => {
                        let mut through = false;
                        for a in c.arms.iter().filter(|a| a.bind != Some(l)) {
                            match self.live_block(ix, &a.body, l) {
                                (true, _) => return (true, true),
                                (false, t) => through |= t,
                            }
                        }
                        (false, through && kept)
                    }
                    (Rhs::Closure(_), StmtKind::Let(x, _)) => (ix.def_reads(*x, l), kept),
                    (r, _) => {
                        let blocks: Vec<&Block> = walk::blocks(r).collect();
                        match self.live_seq(blocks.into_iter().rev().map(Live::Block), ix, l) {
                            (false, true) => (false, kept),
                            r => r,
                        }
                    }
                }
            }
            StmtKind::SetGlobal(_, a) | StmtKind::Unpack(_, a) => (self.reads_local(ix, a, l), kept),
        }
    }

    /// The parameters a call of the function itself in tail position gives new values, each with
    /// the types of a function parameter's function where it is one (an `Option` of its value).
    pub(in crate::generate) fn slots(&self, g: &mut Gen) -> R<Vec<Slot>> {
        let mut out = Vec::new();
        for q in &self.f.params {
            match (crate::generate::pass_of(q), self.repr[q.local as usize]) {
                (crate::generate::Pass::Value, _) => out.push((q.local, None)),
                (crate::generate::Pass::Fn, Repr::FnArg) => out.push((q.local, Some(g.fn_parts(&self.f.local(q.local).ty)?))),
                _ => {}
            }
        }
        if let Some(l) = self.f.input
            && crate::generate::input_pass(self.f) == crate::generate::Pass::Value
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

/// A piece of code `live_seq` looks at: a scope's end binds the local to the value of its block.
enum Live<'a> {
    Stmt(&'a Stmt),
    Block(&'a Block),
    Pass,
    Close(LocalId, &'a Atom),
}
