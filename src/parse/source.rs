//! Reading programs: the caller's source text and the files it imports, their top-level items
//! `(def ...)`, `(import MODULE)`, `NAME = VALUE` and statements, each after the items it uses
//! (`order`).

use crate::error::CheckError;
use crate::sema::ast::{Pipe, Slot};
use crate::sema::defs::{Def, DefKind, Definition, Defs, Named, sig_of};
use crate::hash::FastMap;
use crate::sema::program::Compiled;
use super::lexer::{Line, NO_CRATE, NO_EXTERN, NO_FOREIGN, NO_RUST, Tok, Token, lex};
use crate::sema::elab::{TopNames, parse_assign_on, parse_statement};
use crate::error::Error;
use crate::types::Ty;
use crate::interp::run::{Gives, Top};
use super::names::{PROGRAM, core, split};
use crate::sym::{Full, Sym};
use crate::interp::vars::{PARSED, Parsed, global_slot, parsed_defines, parsing};

/// A program being read: the passes and steps its items define, the names `def`
/// define, and what the parse keeps between items.
pub struct Program {
    pub passes: Compiled,
    defs: Defs,
    state: Lets,
}

impl Default for Program {
    fn default() -> Program {
        Program::new()
    }
}

impl Program {
    /// A program with no items yet but those of the prelude, in the module `program`.
    pub fn new() -> Program {
        let module = Sym::of_static(PROGRAM);
        let mut passes = prelude_read().0.clone();
        passes.globals.space.own = module;
        std::sync::Arc::make_mut(&mut passes.globals.space.loaded).push((module, String::new(), "the program".into()));
        let imported = passes.globals.space.loaded.iter().map(|(_, k, _)| k.clone()).collect();
        Program { passes, defs: prelude(), state: Lets { imported, ..Lets::default() } }
    }

    /// A program whose imported files are counted from the directory `dir`, that of its file;
    /// `new` counts them from the current directory.
    pub fn in_dir(dir: impl Into<std::path::PathBuf>) -> Program {
        let mut p = Program::new();
        p.state.root = Some(dir.into());
        p
    }

    /// The top-level items of `text` added in order; it imports files relative to the current
    /// directory. The text is kept as given: a `String` moved in, a `&'static str` borrowed.
    pub fn read(&mut self, text: impl Into<Text>) -> Result<(), Error> {
        let text = text.into();
        self.parsing(|p, defs, state| p.apply_source(&text, defs, state)).map_err(CheckError::error)
    }

    fn parsing(&mut self, f: impl FnOnce(&mut Compiled, &mut Defs, &mut Lets) -> Result<(), CheckError>) -> Result<(), CheckError> {
        let Program { passes, defs, state } = self;
        let mut globals = std::mem::take(&mut passes.globals);
        let r = parsing(&mut globals, || f(passes, defs, state));
        passes.globals = globals;
        r
    }

    /// A copy to go back to (`Session`).
    pub(crate) fn snapshot(&self) -> Program {
        Program { passes: self.passes.clone(), defs: self.defs.clone(), state: self.state.clone() }
    }

    /// The local variables and the value of the program's own statements so far.
    pub(crate) fn top(&self) -> &TopNames {
        &self.state.top
    }

    /// The warnings of reading the definitions so far.
    pub(crate) fn notes(&self) -> &[String] {
        &self.state.notes
    }

    /// The program read as if no statement so far gave a value: the next one starts with no
    /// previous output.
    pub(crate) fn forget_previous(&mut self) {
        self.state.top.types.previous = None;
    }

    /// The file of the module `module` taken as not imported yet, so that an import of it reads
    /// it again; a registered source stays read.
    pub(crate) fn forget_module(&mut self, module: Sym) {
        let file = crate::host::registry::installed().source(module).is_none();
        let keys: Vec<String> = self.passes.globals.space.loaded.iter().filter(|(m, ..)| file && *m == module).map(|(_, k, _)| k.clone()).collect();
        self.state.imported.retain(|k| !keys.contains(k));
    }

    /// The names `def` defined so far.
    #[cfg(test)]
    pub(crate) fn defs(&self) -> &Defs {
        &self.defs
    }

    /// The program checked (`Compiled::check_uses`), and warnings about parts of it that do
    /// nothing: a `def` of the program's own text never used, and
    /// what `Compiled::warnings_of` finds.
    pub fn finish(self) -> Result<(Compiled, Vec<String>), Error> {
        let Program { mut passes, state: lets, .. } = self;
        passes.shows = Default::default();
        passes.value_ty = Default::default();
        passes.ids.born = crate::host::fun::serial_now();
        let uses = parsing(&mut passes.globals.clone(), || passes.uses());
        parsing(&mut passes.globals.clone(), || passes.check_uses(&uses)).map_err(CheckError::error)?;
        let overlaps = || crate::sema::overlap::check(&passes.defs);
        parsing(&mut passes.globals.clone(), overlaps).map_err(CheckError::error)?;
        parsing(&mut passes.globals.clone(), || crate::types::sums::check_defaults(&passes.defs)).map_err(CheckError::error)?;
        #[cfg(debug_assertions)]
        {
            static PRELUDE_VERIFIED: std::sync::Once = std::sync::Once::new();
            let pre = &prelude_read().0;
            PRELUDE_VERIFIED.call_once(|| parsing(&mut pre.globals.clone(), || crate::sema::core::verify_library(pre, &[])));
            parsing(&mut passes.globals.clone(), || crate::sema::core::verify_program(&passes));
        }
        let used: rustc_hash::FxHashSet<&str> = lets.used.iter().flat_map(|n| [n.as_str(), split(n).1]).collect();
        let unused = lets.defined.iter().filter(|(_, _, name)| !used.contains(name.as_str()));
        let mut notes: Vec<String> = unused
            .map(|(n, k, _)| {
                let inline = if *k == DefKind::Inline { "@inline " } else { "" };
                format!("(def {inline}{n} ...) is never used: it runs only where a later item calls it")
            })
            .collect();
        notes.extend(lets.notes);
        notes.extend(passes.warnings_of(&uses));
        notes.dedup();
        passes.unseen.clear();
        Ok((passes, notes))
    }
}

impl Compiled {
    /// A form of a program: `(def ...)`.
    pub(crate) fn form(&mut self, item: &str, toks: Option<&[Token<'_>]>, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        let d = crate::sema::defs::definition(item, toks, defs, &mut lets.used, true)?;
        self.define(d, false, defs, lets).map(|_| ())
    }

    /// Puts the function `d` defines in the program: a definition of a name defined before
    /// takes its place, with its signature, unless `declared`, where that is the declaration of
    /// a function of a group read together (`forms`).
    fn define(&mut self, mut d: Definition, declared: bool, defs: &mut Defs, lets: &mut Lets) -> Result<std::sync::Arc<Def>, CheckError> {
        lets.notes.extend(d.notes.iter().cloned());
        let obs = std::mem::take(&mut d.obs);
        let before = d.before.take();
        let head = super::lexer::shown_head(&d.name, d.params.iter().map(|p| p.name.as_str()).chain(d.last.map(Sym::as_str)));
        let owner = (!obs.is_empty() || before.is_some()).then(|| head.clone());
        let name = Full::new(d.module, d.name);
        let earlier = match d.role {
            Some(_) => defs.get_role(name),
            None => defs.get_full(name),
        };
        // An @inline one of the library stays as the library's own sites read it.
        let replaced = earlier.and_then(|n| n.def.as_ref()).and_then(|e| e.slot).filter(|i| *i >= self.default_defs || earlier.is_some_and(|n| n.run));
        let earlier = earlier.filter(|n| n.run).and_then(|n| n.def.clone());
        let pipe = std::mem::replace(&mut d.pipe, crate::sema::ast::given_value());
        let body = std::sync::Arc::new(pipe);
        let slot = replaced.or_else(|| lets.reserve(name));
        let def = std::sync::Arc::new(Def::of(&d, body, Some(slot.unwrap_or(self.defs.len()))));
        if let Some(head) = owner {
            let before = before.map(|(w, s, at)| (w, s, def.sig.clone(), at));
            lets.owe(crate::types::traits::Owner { what: format!("def {head}"), wheres: d.wheres.clone(), obs, before, at: def.at.clone() });
        }
        if let Some(r) = d.role.as_ref().filter(|_| !d.role_obs.is_empty()) {
            let obs = std::mem::take(&mut d.role_obs);
            let what = format!("def {} {head}", r.role.attr());
            let wheres = r.wheres.clone();
            lets.owe(crate::types::traits::Owner { what, wheres, obs, before: None, at: def.at.clone() });
        }
        if let Some(e) = earlier.as_ref().filter(|_| !declared) {
            let (was, now) = (sig_of(e), sig_of(&def));
            if !was.same_shape(&now) {
                return Err(format!("{} is defined {} as {was}; a later definition replaces it only with the same signature, not {now}", d.name, crate::sema::elab::defined_at(e.at.as_ref())).into());
            }
        }
        match slot {
            Some(i) => self.replace_def(i, def.clone(), lets.importing.is_empty()),
            None => self.push_def(def.clone()),
        }
        defs.insert(name, Named::of(d.kind == DefKind::Run, d.params, def.clone()));
        // A @junction or @convert def is not called by name.
        if lets.importing.is_empty() && (declared || earlier.is_none()) && d.role.is_none() {
            lets.defined.push((head, d.kind, d.name));
        }
        Ok(def)
    }

    /// The functions of the `def` items `group` (of `items`, lexed as `lexed`), which call each
    /// other: they are declared first with the types their heads write (`defs::declared`), an
    /// `@inline` one once its body is read, which tells whether it takes the value at the call,
    /// so that the bodies read call them; then the bodies are checked together
    /// (`judge::check_defs`), which picks how what depends on the types left open is read; then
    /// they call the functions as defined (`defs::Settled`). An `@inline` one is seen from what
    /// stands after it. An error gives the item it is for.
    fn forms(&mut self, group: &[usize], items: &[(usize, &str)], lexed: &[Lexed<'_>], text_at: usize, defs: &mut Defs, lets: &mut Lets) -> Result<(), (usize, CheckError)> {
        use crate::sema::defs::{self, Settled};
        let toks = |k: usize| lexed[k].as_deref().map_err(|e| (k, e.clone()));
        let mut items_read = Vec::with_capacity(group.len());
        for &k in group {
            let item = super::reader::definition(toks(k)?, items[k].1).map_err(|e| (k, e))?;
            debug_assert!(item.head.role.is_none(), "no name uses a @junction or a @convert");
            let name = super::names::defined(item.head.name).map_err(|e| (k, CheckError::from(e).at(item.head.places.first())))?;
            items_read.push((k, item, name));
        }
        items_read.sort_by_key(|(_, item, _)| item.head.kind != DefKind::Inline);
        let inline = items_read.iter().take_while(|(_, item, _)| item.head.kind == DefKind::Inline).count();
        let mut slots = vec![0; items_read.len()];
        let mut declared = vec![None; inline];
        let declare = |p: &mut Compiled, i: usize, implicit: bool, defs: &mut Defs, lets: &mut Lets| {
            let (k, item, name) = &items_read[i];
            super::names::read_at((text_at, *k));
            let run = i >= inline;
            let earlier = defs.get_full(*name).and_then(|n| n.def.as_ref()).and_then(|d| d.slot).filter(|i| run || *i >= p.default_defs);
            let slot = earlier.or_else(|| lets.reserve(*name)).unwrap_or(p.defs.len());
            let def = std::sync::Arc::new(defs::declared(item, slot, implicit).map_err(|e| (*k, e))?);
            match slot == p.defs.len() {
                true => p.push_def(def.clone()),
                false => p.replace_def(slot, def.clone(), lets.importing.is_empty()),
            }
            defs.insert(*name, Named::of(run, def.params.clone(), def.clone()));
            Ok((slot, def))
        };
        // One defined before keeps its signature, by which the group calls it.
        let mut again = vec![false; items_read.len()];
        for i in inline..items_read.len() {
            let earlier = defs.get_full(items_read[i].2).map(|n| n.def.as_ref().and_then(|d| d.slot));
            again[i] = earlier.is_some();
            slots[i] = match earlier.flatten() {
                Some(slot) => slot,
                None => declare(self, i, false, defs, lets)?.0,
            };
        }
        let mut used = Vec::new();
        // Each is read with the functions declared so far.
        let mut seen = vec![None; inline + 1];
        for i in 0..inline {
            let (k, item, _) = &items_read[i];
            super::names::read_at((text_at, *k));
            let step = super::names::checked(|| defs::read(item, toks(*k).expect("lexed before"), items[*k].1, defs, false).map(|r| r.step)).map_err(|e| (*k, e))?;
            seen[i] = Some(defs.clone());
            let (slot, def) = declare(self, i, step, defs, lets)?;
            (slots[i], declared[i]) = (slot, Some(def));
        }
        seen[inline] = Some(defs.clone());
        let mut reads = Vec::with_capacity(items_read.len());
        for (i, (k, item, _)) in items_read.iter().enumerate() {
            super::names::read_at((text_at, *k));
            let before = items_read[..inline].partition_point(|(j, ..)| j < k);
            let seen = seen[before].as_ref().expect("the functions declared before");
            let mut r = super::names::checked(|| defs::read(item, toks(*k).expect("lexed before"), items[*k].1, seen, again[i])).map_err(|e| (*k, e))?;
            r.declared = declared.get(i).cloned().flatten();
            reads.push(r);
        }
        let checks: Vec<_> = reads.iter().map(|r| r.check()).collect();
        let check = || super::names::checked(|| crate::sema::judge::check_defs(&checks));
        // The functions are checked with the `@inline` ones first, so that a place tells no order among them.
        let types = crate::sema::roles::told(defs.roles(), inline == 0, check).map_err(|e| (items_read[0].0, e))?;
        drop(checks);
        let mut definitions = Vec::with_capacity(reads.len());
        for ((k, ..), (r, t)) in items_read.iter().zip(reads.into_iter().zip(types)) {
            definitions.push(r.finish(t, &mut used).map_err(|e| (*k, e))?);
        }
        let mut settled = Settled::default();
        for (d, slot) in definitions.iter().zip(&slots).skip(inline) {
            let def = || std::sync::Arc::new(Def::of(d, std::sync::Arc::new(crate::sema::ast::given_value()), Some(*slot)));
            settled.real.insert(Some(*slot), def());
        }
        for (i, ((k, ..), d)) in items_read.iter().zip(definitions).enumerate() {
            let d = d.settled(&settled).map_err(|e| (*k, e))?;
            let def = self.define(d, !again[i], defs, lets).map_err(|e| (*k, e))?;
            if let Some(d) = declared.get(i).and_then(|d| d.as_ref()) {
                let _ = d.real.set(def);
            }
        }
        lets.used.extend(used);
        Ok(())
    }

    /// The items of a program's text (`items_of`) applied in the order `order` gives: each
    /// after the items it uses. An error is the first an item meets, about the item where
    /// it names no finer part; the items after it that do not use a failed one are read all the same, their
    /// errors aside, and the constraints settled as far as they hold, so that the signatures it
    /// writes have theirs (`types::settled_text`).
    pub(crate) fn apply_source(&mut self, text: &Text, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        crate::types::deferring(|| {
            let outer = (std::mem::take(&mut lets.owners), std::mem::take(&mut lets.impls));
            let r = self.apply_items(text, defs, lets);
            lets.top.types.known = Default::default();
            let (owners, impls) = (std::mem::replace(&mut lets.owners, outer.0), std::mem::replace(&mut lets.impls, outer.1));
            let r = match r {
                Ok(()) => super::names::checked(|| crate::types::traits::solve(&owners, &impls)),
                Err(e) => {
                    let _ = super::names::checked(|| crate::types::traits::settle(&owners, &impls));
                    Err(e)
                }
            };
            for o in &owners {
                o.wheres.set_pending(false);
            }
            impls.iter().for_each(|i| i.set_pending(false));
            r.map_err(|e| e.map(crate::types::settled_text))
        })
    }

    fn apply_items(&mut self, text: &Text, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        let _reading = Reading::of(text);
        let registered = lets.registered();
        let split;
        let source = registered.then(|| crate::host::registry::items_of_source(text)).flatten();
        let items = match source {
            Some(l) => &l.items[..],
            None => {
                split = items_of(text)?;
                &split[..]
            }
        };
        let own = super::names::own();
        let lexed: Vec<Lexed<'_>> = items
            .iter()
            .map(|&(line, s)| match registered {
                true if declared_only(s) => Ok(std::borrow::Cow::Borrowed(&[][..])),
                true if let Some(t) = matches!(item_word(s), Some(ItemWord::Impl)).then_some(()).and_then(|_| crate::host::registry::impl_tokens(own, line, s)) => Ok(std::borrow::Cow::Borrowed(t)),
                _ if let Some(t) = source.and_then(|l| l.at(s.as_ptr() as usize - text.as_ptr() as usize)) => Ok(std::borrow::Cow::Borrowed(t)),
                _ => lex(s).map(std::borrow::Cow::Owned),
            })
            .collect();
        let (text_at, outer_at) = super::names::parsed_mut(|p| {
            p.space.next_text += 1;
            (p.space.next_text - 1, p.space.at)
        });
        let (below, unread) = super::names::parsed_mut(|p| (p.space.below.take(), std::mem::take(&mut p.space.below_unread)));
        let r = self.apply_ordered(items, lexed, text_at, defs, lets).map_err(|(_, e)| e);
        if super::names::parsed_mut(|p| p.space.end_text(outer_at, below, unread)) {
            super::names::forget_all();
        }
        r
    }

    fn apply_ordered(&mut self, items: &[(usize, &str)], mut lexed: Vec<Lexed<'_>>, text_at: usize, defs: &mut Defs, lets: &mut Lets) -> Result<(), (usize, CheckError)> {
        let at = |(k, e): (usize, CheckError)| (k, e.at(Some(&written(items[k].1))));
        let mut uses = order(items, &lexed, defs, &|m| source_of(m, lets.root.as_deref(), lets.registered()).ok().map(|(_, text, _)| text)).map_err(at)?;
        let mut waits = FastMap::default();
        let mut order = uses.plan(items, &lexed, &waits).map_err(at)?;
        let mut before = (uses.reads_early() && !lets.trying && !lets.registered())
            .then(|| Box::new((self.clone(), defs.clone(), Lets { trying: true, ..lets.clone() }, PARSED.with(|p| p.borrow().clone()))));
        // After the imports the text starts with, which may be libraries (`import`).
        let mut new = Some(if before.is_some() { uses.new.clone() } else { std::mem::take(&mut uses.new) });
        let mut early = uses.reads_early().then(|| EarlyItems::of(&uses));
        let mut below = (order.groups.len() < items.len() || order.groups.items.iter().enumerate().any(|(k, i)| k != *i)).then(BelowUnread::default);
        let mut first = None;
        let mut failed: Vec<bool> = Vec::new();
        let mut read = vec![false; order.early.len()];
        let outer = std::mem::take(&mut lets.ahead);
        let (mut g, mut again) = (0, false);
        while g < order.groups.len() || std::mem::take(&mut again) {
            if g == order.groups.len() {
                order = match uses.plan(items, &lexed, &waits) {
                    Ok(o) => o,
                    Err(e) => {
                        first.get_or_insert(at(e));
                        break;
                    }
                };
                g = 0;
            }
            let group = order.groups.get(g);
            g += 1;
            // The order is made again for all that wait at once.
            if read.get(group[0]) == Some(&true) || again && group.iter().any(|k| order.after.get(*k).iter().any(|j| !read[*j] && !group.contains(j))) {
                continue;
            }
            // After an error, an item that uses one that failed is not read.
            if first.is_some() && group.iter().any(|k| order.deps.get(*k).iter().any(|j| failed[*j])) {
                group.iter().for_each(|k| failed[*k] = true);
                continue;
            }
            self.reserve(items, group, &mut new, lets);
            let o = Ordered { items, uses: &uses, order: &order, read: &read, text_at };
            if let Some(below) = &mut below {
                below.next(&uses, group);
            }
            if let Some(early) = &mut early {
                early.next(&uses, group, defs);
            }
            let steps = self.program.len();
            let r = self.group(&o, g - 1, &lexed, defs, lets);
            if std::mem::take(&mut lets.ahead.waits) {
                waits.insert(group[0], ());
                again = true;
                continue;
            }
            if let Some(below) = &mut below {
                below.read(group);
            }
            if let (Ok(()), Some(early)) = (&r, &mut early) {
                early.read(&o, group, &self.program[steps..], defs, lets);
            }
            group.iter().for_each(|k| lexed[*k] = Ok(Default::default()));
            if let Err((k, e)) = r {
                failed.resize(items.len(), false);
                group.iter().for_each(|k| failed[*k] = true);
                let e = e.at(Some(&written(items[k].1)));
                let e = before.take().and_then(|before| o.explain(g - 1, k, &e, *before)).unwrap_or(e);
                first.get_or_insert((k, e));
            }
            if !read.is_empty() {
                group.iter().for_each(|k| read[*k] = true);
            }
        }
        if !order.early.is_empty() {
            self.put_back(items.len(), lets);
        }
        lets.ahead = outer;
        match first {
            Some(e) => Err(e),
            None => {
                self.unseen.extend(early.and_then(|e| e.unseen(items, uses, order)));
                Ok(())
            }
        }
    }

    /// Keeps the places of the functions `new` in the program before the first group `group` that is no import.
    fn reserve(&mut self, items: &[(usize, &str)], group: &[usize], new: &mut Option<Vec<Full>>, lets: &mut Lets) {
        if group.len() == 1 && items[group[0]].1.starts_with("(import") {
            return;
        }
        for f in new.take().into_iter().flatten() {
            lets.reserved.entry(f).or_default().push_back(self.defs.len());
            self.push_def(std::sync::Arc::new(Def::placeholder(f.name, f.module)));
        }
    }

    /// Every group of `o` but `g` with the items `included`, whatever errors they give, and then `g`.
    fn read_last(&mut self, o: &Ordered<'_>, g: usize, included: &dyn Fn(&usize) -> bool, defs: &mut Defs, lets: &mut Lets) -> Result<(), (usize, CheckError)> {
        let lexed: Vec<Lexed<'_>> = o.items.iter().map(|(_, s)| lex(s).map(std::borrow::Cow::Owned)).collect();
        let mut new = Some(o.uses.new.clone());
        lets.ahead = Ahead::default();
        let groups = &o.order.groups;
        let mut below = BelowUnread::default();
        for other in (0..groups.len()).filter(|h| *h != g).filter(|h| groups.get(*h).iter().all(included)) {
            self.reserve(o.items, groups.get(other), &mut new, lets);
            below.next(o.uses, groups.get(other));
            let _ = self.group(o, other, &lexed, defs, lets);
            below.read(groups.get(other));
        }
        self.group(o, g, &lexed, defs, lets)
    }

    /// The items of the group `g` of `o`, read together where they use each other.
    fn group(&mut self, o: &Ordered<'_>, g: usize, lexed: &[Lexed<'_>], defs: &mut Defs, lets: &mut Lets) -> Result<(), (usize, CheckError)> {
        let (group, items, text_at) = (o.order.groups.get(g), o.items, o.text_at);
        let local = group.iter().find_map(|&k| lets.top.takes_name(items[k].1, lexed[k].as_deref().ok()?).map(|e| (k, e)));
        match local {
            Some(e) => Err(e),
            None if o.order.together[g] => super::names::hiding(Default::default(), || self.forms(group, items, lexed, text_at, defs, lets)),
            None => {
                let k = group[0];
                super::names::read_at((text_at, k));
                if o.order.early.is_empty() {
                    return self.item(items[k].1, lexed[k].as_deref().ok(), defs, lets).map_err(|e| (super::names::with(|s| s.at.1), e));
                }
                let early = o.order.early.get(k) == Some(&true) && {
                    let next = &mut lets.ahead.next;
                    while *next < k && (o.read[*next] || !o.uses.in_order(*next)) {
                        *next += 1;
                    }
                    *next < k
                };
                if o.uses.in_order(k) && !early {
                    self.put_back(k, lets);
                }
                // What is defined below an item is no name to those read in the order of the text.
                let hides = o.uses.in_order(k) && !lets.ahead.held.is_empty();
                if hides {
                    super::names::with_mut(|s| s.held_from = k);
                }
                lets.ahead.reading = early.then(|| o.order.said[k].is_some_and(|j| !o.read[j]));
                let (steps, defines) = (self.program.len(), self.defines.len());
                let r = self.item(items[k].1, lexed[k].as_deref().ok(), defs, lets).map_err(|e| (super::names::with(|s| s.at.1), e));
                lets.ahead.reading = None;
                if let (true, Defines::Global(name)) = (early, &o.uses.kinds[k])
                    && let Some(t) = self.program.drain(steps..).next()
                {
                    let defines = self.defines.drain(defines..).next().is_some();
                    super::names::with_mut(|s| s.held.insert(*name, k));
                    lets.ahead.held.insert(k, (t, defines, *name));
                }
                if hides {
                    super::names::with_mut(|s| s.held_from = usize::MAX);
                }
                r
            }
        }
    }

    /// The definitions read ahead that stand before the item `k`, as the next steps of the program.
    fn put_back(&mut self, k: usize, lets: &mut Lets) {
        while let Some(e) = lets.ahead.held.first_entry().filter(|e| *e.key() < k) {
            let (t, defines, name) = e.remove();
            if defines {
                self.defines.push(self.program.len());
            }
            self.program.push(t);
            super::names::with_mut(|s| _ = s.held.remove(&name));
        }
    }

    /// One top-level item; an error a lookup of a name met ends it (`names::checked`).
    fn item(&mut self, item: &str, toks: Option<&[Token<'_>]>, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        super::names::hiding(Default::default(), || super::names::checked(|| self.item_read(item, toks, defs, lets)))
    }

    fn item_read(&mut self, item: &str, toks: Option<&[Token<'_>]>, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        match item_word(item) {
            Some(ItemWord::Import) => return self.import_item(item, defs, lets),
            _ if lets.registered() && declared_only(item) => return Ok(()),
            Some(ItemWord::Foreign) => return Err(NO_FOREIGN.into()),
            Some(ItemWord::Rust) => return Err(NO_RUST.into()),
            Some(ItemWord::Crate) => return Err(NO_CRATE.into()),
            Some(ItemWord::Extern) => return Err(NO_EXTERN.into()),
            Some(ItemWord::Def) => return self.form(item, toks, defs, lets),
            Some(ItemWord::Type) => {
                for i in crate::types::sums::item(item, toks, defs, lets.registered())? {
                    i.set_pending(true);
                    lets.impls.push(i);
                }
                return Ok(());
            }
            Some(ItemWord::Trait) => return crate::types::traits::trait_item(item, toks, defs, lets.registered()),
            Some(ItemWord::Infix | ItemWord::Prefix) => {
                let lexed;
                let toks = match toks {
                    Some(t) => t,
                    None => {
                        lexed = lex(item)?;
                        &lexed
                    }
                };
                let (fixity, syms) = super::reader::fixity_item(toks, item)?;
                return super::names::with_mut(|s| s.declare(fixity, &syms)).map_err(|(k, e)| {
                    let sym = toks.iter().filter(|t| matches!(t.tok, Tok::Sym(..))).nth(k);
                    CheckError::about(sym.map(|t| written(&item[t.start as usize..t.end as usize])).as_ref(), e)
                });
            }
            Some(ItemWord::Literal) => {
                let lexed;
                let toks = match toks {
                    Some(t) => t,
                    None => {
                        lexed = lex(item)?;
                        &lexed
                    }
                };
                let item = super::reader::literal_item(toks, item)?;
                let binds = literal_binds(&item)?;
                return super::names::with_mut(|s| s.bind_literals(binds, item.written)).map_err(CheckError::from);
            }
            Some(ItemWord::Impl) => return self.impl_item(item, toks, defs, lets),
            None => {}
        }
        let Some(a) = top_assignment(item) else { return self.statement(item, toks, defs, lets) };
        let name = Sym::of(a.name);
        let f = super::names::defined(name).map_err(|e| format!("{}: {e}", shown(item)))?;
        // A name another module seen here has is defined anew in this one, not assigned there.
        let elsewhere = super::names::qualified(&name).is_some() || super::names::with(|s| s.sees(name));
        if !(parsed_defines(f) || elsewhere) {
            let lexed;
            let toks = match toks {
                Some(t) => t,
                None => {
                    lexed = lex(item)?;
                    &lexed
                }
            };
            // `NAME = A |> B` with a new name is a statement that binds a local variable.
            let piped = || {
                let mut depth = 0i32;
                toks.iter().any(|t| {
                    match t.tok {
                        Tok::Open | Tok::OpenDelim(_) => depth += 1,
                        Tok::Close | Tok::CloseDelim(_) => depth -= 1,
                        _ => {}
                    }
                    depth == 0 && t.tok == Tok::Pipe
                })
            };
            if super::reader::statement(toks, item).map_or_else(|_| piped(), |p| p.stages.len() > 1) {
                return self.statement(item, Some(toks), defs, lets);
            }
        }
        if lets.top.has_value(name) && super::names::qualified(&name).is_none() {
            return Err(format!("{}: {name} is a local variable of the statements before; NAME = VALUE defines a global variable", shown(item)).into());
        }
        self.assign_top(f, item, &a, defs, lets).map_err(|e| e.map(|e| format!("{}: {e}", shown(item))))
    }

    /// `(impl ...)`: the implementation, its methods' definitions held in the program.
    fn impl_item(&mut self, item: &str, toks: Option<&[Token<'_>]>, defs: &Defs, lets: &mut Lets) -> Result<(), CheckError> {
        let r = crate::types::traits::impl_item(item, toks, defs, self.defs.len(), lets.registered(), &mut lets.used)?;
        for (d, o) in r.defs {
            match d.slot.filter(|i| *i < self.defs.len()) {
                Some(i) => self.replace_def(i, d, lets.importing.is_empty()),
                None => self.push_def(d),
            }
            lets.owe(o);
        }
        r.imp.set_pending(true);
        lets.impls.push(r.imp);
        Ok(())
    }

    /// A statement: its steps join the program's.
    fn statement(&mut self, item: &str, toks: Option<&[Token<'_>]>, defs: &Defs, lets: &mut Lets) -> Result<(), CheckError> {
        let tops = parse_statement(item, toks, defs, &mut lets.top, &mut lets.used)?;
        let at = written(item);
        self.program.extend(tops.into_iter().enumerate().map(|(k, t)| Top { joins: k > 0, at: Some(at.clone()), ..t }));
        Ok(())
    }

    /// `(import MODULE)`, `@qualified` after `import`.
    fn import_item(&mut self, item: &str, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        let (module, qualified) = import_of(item)?;
        let at = item.rfind(module.as_str()).map(|k| written(&item[k..k + module.as_str().len()]));
        self.import(module, qualified, defs, lets).map_err(|e| e.at(at.as_ref()))
    }

    /// The module `module`, which the text importing it opens unless `qualified`, which closes one every program
    /// opens: the source the
    /// host registers as `module`, or the file its name is the path of, counted from the
    /// program's directory (`Lets::root`); a registered source imports registered sources only.
    /// Nothing is read again when this program read it before. An import at the start of a
    /// program is its library: what it gives is kept per file and text, which later programs
    /// start from.
    pub(crate) fn import(&mut self, module: Sym, qualified: bool, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        let in_registered = lets.registered();
        let (key, text, registered) = source_of(module, lets.root.as_deref(), in_registered)?;
        if !in_registered && !qualified && core().contains(&module) && !super::names::with(|s| s.closed(module)) {
            return Err(format!("import {module}: every program opens {module}").into());
        }
        if registered {
            crate::host::registry::installed().read(module)?;
        }
        let from = match registered {
            true => module.to_string(),
            false => module_path(module.as_str()),
        };
        if let Some(i) = lets.importing.iter().position(|i| i.key == key) {
            let cycle: Vec<&str> = lets.importing[i..].iter().map(|i| &*i.name).chain([text.name()]).collect();
            return Err(format!("import cycle: {}", cycle.join(" -> ")).into());
        }
        let clash = |s: &super::names::Space| s.loaded.iter().find(|(m, k, _)| (*m == module) != (*k == key)).cloned();
        match super::names::with(clash) {
            Some((m, _, other)) if m == module => return Err(format!("module {module} is read from {other} and from {from}").into()),
            Some((m, _, other)) => return Err(format!("module {module} is read from {other}, which is module {m}").into()),
            None => {}
        }
        super::names::with_mut(|s| {
            let edge = (s.own, module);
            if !s.reads.contains(&edge) {
                s.reads.push(edge);
            }
        });
        let open = |s: &mut super::names::Space| {
            let opens = !qualified && !s.opened.contains(&module);
            if opens {
                s.open_here(module)?;
                s.opened.push(module);
            }
            Ok::<bool, String>(opens)
        };
        let own_text = lets.importing.is_empty();
        if !in_registered {
            lets.texts.push((module, key.clone(), text.clone()));
        }
        let record = |p: &mut Compiled, steps: usize, defs_from: usize| {
            if own_text {
                let defs = p.defs[defs_from..].to_vec();
                p.imports.push(crate::sema::program::Import { module, qualified, steps: steps..p.program.len(), defs_from, defs });
            }
        };
        let loaded = super::names::with(|s| s.loaded.len());
        let open = |s: &mut super::names::Space| {
            let opens = open(s)?;
            s.import_read(loaded, opens.then_some(module));
            Ok::<bool, String>(opens || qualified && s.close_here(module))
        };
        if lets.imported.contains(&key) {
            if super::names::with_mut(open)? {
                record(self, self.program.len(), self.defs.len());
            }
            return Ok(());
        }
        let own = super::names::own();
        let library = own_text && !crate::host::registry::is_checking() && {
            let (pre, pre_defs) = prelude_read();
            self.program.len() == pre.program.len() && self.defs.len() == pre.defs.len() && defs.len() == pre_defs.len() && PARSED.with(|g| g.borrow().as_ref().is_none_or(|g| g.vars.len() == pre.globals.vars.len() && g.space.starts(&pre.globals.space)))
        };
        let cached = (key.clone(), text.clone(), own, module, qualified);
        if library {
            let kept = {
                let mut all = libraries();
                all.iter().position(|l| l.0 == cached).map(|i| {
                    let l = all.remove(i);
                    all.push(l.clone());
                    l
                })
            };
            let same = |(m, key, text): &(Sym, String, Text)| *m == module || source_of(*m, lets.root.as_deref(), false).is_ok_and(|(k, t, _)| k == *key && t == *text);
            if let Some(l) = kept.filter(|l| l.6.iter().all(same)) {
                (*self, *defs) = (l.1.clone(), l.2.clone());
                lets.imported.extend(l.3.iter().cloned());
                lets.used.extend(l.4.iter().cloned());
                super::names::forget_all();
                let (at, next_text, unread) = super::names::with(|s| (s.at, s.next_text, s.below_unread));
                PARSED.with(|g| *g.borrow_mut() = Some(l.5.clone()));
                super::names::parsed_mut(|p| {
                    (p.space.at, p.space.next_text) = (at, next_text.max(p.space.next_text));
                    // The program it was kept from may import it at another place.
                    p.space.opened_at.iter_mut().filter(|(by, ..)| *by == own).for_each(|(.., place)| *place = at);
                    (p.space.below, p.space.below_unread) = (None, unread);
                    p.space.import_read(loaded, (!qualified).then_some(module));
                });
                return Ok(());
            }
        }
        let (steps, defs_from) = (self.program.len(), self.defs.len());
        self.read_module(module, key, &text, from, registered, library, defs, lets)?;
        super::names::with_mut(open)?;
        if library {
            let globals = PARSED.with(|g| g.borrow().clone().unwrap_or_default());
            self.defaults = self.program.len();
            self.default_defs = self.defs.len();
            self.default_globals = globals.vars.len();
            #[cfg(debug_assertions)]
            crate::sema::core::verify_library(self, &prelude_read().0.defs);
            let read = std::sync::Arc::new((cached, self.clone(), defs.clone(), lets.imported.clone(), lets.used.clone(), globals, lets.texts.clone()));
            let mut all = libraries();
            all.retain(|l| l.0 != read.0);
            if all.len() == LIBRARIES_KEPT {
                all.remove(0);
            }
            all.push(read);
        } else {
            record(self, steps, defs_from);
        }
        Ok(())
    }

    /// The source `text` read in as the module `module`, a sequence of its own, from the source
    /// `key`, which errors name `from`: a registered source opens only what it imports, a file
    /// what every program opens.
    #[allow(clippy::too_many_arguments)]
    fn read_module(&mut self, module: Sym, key: String, text: &Text, from: String, registered: bool, library: bool, defs: &mut Defs, lets: &mut Lets) -> Result<(), CheckError> {
        lets.imported.push(key.clone());
        let outer = super::names::with_mut(|s| {
            std::sync::Arc::make_mut(&mut s.loaded).push((module, key.clone(), from.clone()));
            let opened = if registered { Vec::new() } else { core().to_vec() };
            (std::mem::replace(&mut s.own, module), std::mem::replace(&mut s.opened, opened))
        });
        lets.importing.push(Importing { key, name: text.name().into(), library, registered });
        self.seqs.push(module);
        let outer_top = std::mem::replace(&mut lets.top, TopNames::start(self.seqs.len()));
        let seq = self.seqs.len();
        // The `impl`s of the text that imports it are none of its own.
        let _reading = Reading(READING.take());
        let outer_unseen = std::mem::take(&mut self.unseen);
        let r = self.apply_source(text, defs, lets).and_then(|_| self.check_module(seq, defs));
        self.unseen = outer_unseen;
        lets.top = outer_top;
        lets.importing.pop();
        super::names::with_mut(|s| (s.own, s.opened) = outer);
        r
    }

    /// `def` as the next of `defs`, listed after the steps read so far.
    fn push_def(&mut self, def: std::sync::Arc<Def>) {
        self.defs.push(def);
        self.def_at.push(self.program.len());
    }

    /// `def` in the place `i` of `defs`; one of the library or prelude the program starts
    /// with, whose nodes other programs share, makes those nodes other functions here. One of
    /// another module the program's own text writes is listed where it is written.
    fn replace_def(&mut self, i: usize, def: std::sync::Arc<Def>, own_text: bool) {
        if i < self.default_defs {
            self.ids.redefines = true;
        }
        if own_text && def.module != super::names::own() {
            self.def_at[i] = self.program.len();
            if i < self.default_defs && !self.redefined.contains(&i) {
                self.redefined.push(i);
            }
        }
        self.defs[i] = def;
    }

    /// `t`, a whole top-level item `NAME = VALUE`, in the program: where an earlier one defines
    /// the name, in its place (it must hold the same kind of value) and kept here only as
    /// written, else here.
    fn place(&mut self, t: Top) -> Result<(), CheckError> {
        let slot = t.defined_slot().expect("a definition");
        let same = |e: &Top| match (e.defined_slot(), slot) {
            (Some(Slot::Global(i)), Slot::Global(j)) => i == j,
            (Some(Slot::Local(m, _)), Slot::Local(n, _)) => m == n && e.seq == t.seq,
            (Some(Slot::Global(i)), Slot::Local(n, _)) | (Some(Slot::Local(n, _)), Slot::Global(i)) => *n == crate::interp::vars::var(*i).name && e.seq == t.seq,
            _ => false,
        };
        let Some(k) = self.program.iter().position(|e| e.run && same(e)) else {
            self.program.push(t);
            return Ok(());
        };
        let ((name, now), (_, was)) = (t.defined().unwrap(), self.program[k].defined().unwrap());
        if was != now {
            return Err(crate::sema::elab::replaced_kind(name, self.program[k].at.as_ref(), &was, &now).into());
        }
        self.program[k] = t.clone();
        self.program.push(Top { run: false, ..t });
        Ok(())
    }

    /// `a` as the top-level item `item`, `name` its full name: the definition of the variable
    /// `name`, in place of an earlier one (`place`), the names it uses added to `lets.used`.
    pub(crate) fn assign_top(&mut self, name: Full, item: &str, a: &TopAssignment<'_>, defs: &Defs, lets: &mut Lets) -> Result<(), CheckError> {
        let (default, top, used) = (lets.in_library(), &mut lets.top, &mut lets.used);
        let new = !parsed_defines(name);
        if new {
            let short = name.name;
            if defs.get_full(name).is_some_and(|d| d.run && d.params.is_empty()) {
                return Err(format!("{short} is a function: a source file defines it as (def ({short} ...) ...)").into());
            }
            if crate::sema::defs::reserved(&short) {
                return Err(format!("{short} is a word of the language, not a variable").into());
            }
            if defs.get_full(name).is_some() || crate::host::builtins::get(name).is_some() {
                return Err(format!("{short} names a function or a definition, not a variable").into());
            }
            global_slot(name);
        }
        let names_used = used.len();
        let pipe = parse_assign_on(Sym::of_fmt(format_args!("{name}")), a.ty, a.value, defs, top, used)?.placed(crate::sema::ast::At::of(written(item)));
        if lets.ahead.reading == Some(true) && crate::sema::judge::reads(&pipe) {
            if new {
                crate::interp::vars::undefine(name);
            }
            used.truncate(names_used);
            lets.ahead.waits = true;
            return Ok(());
        }
        if new && !default {
            self.defines.push(self.program.len());
        }
        let Pipe::Bind(Slot::Global(i), e, ..) = &pipe else { unreachable!("a definition of a global variable") };
        let module = (top.seq != 0).then(super::names::own);
        let check = || crate::sema::judge::defined_type(&mut top.types, &pipe, module);
        if let Some(t) = crate::sema::roles::told(defs.roles(), true, check)? {
            if t.has_vars() || !t.is_value() && !matches!(t, Ty::Tuple(_)) {
                let gives = format!("{} gives {t}", crate::sema::ast::stage(e));
                let e = match t {
                    Ty::Fn(..) if !t.no_result() => format!("{gives}, a function value: a variable holds one where a function type is written for it, as in {}:{} = ...", a.name, t.writable()),
                    t if t.has_vars() => format!("{gives}: a variable holds a value of one type, which its definition decides: write {}:TYPE = ...", a.name),
                    _ => format!("{gives}: a variable holds a value of one type, which its definition decides"),
                };
                return Err(CheckError::about(Some(&written(a.value)), e));
            }
            let (module, short) = (name.module, name.name);
            if let Some(f) = top.fn_type(short).filter(|_| module == super::names::own()) {
                let was = crate::sema::ast::Holds::Fn(f.clone(), Default::default()).what();
                return Err(crate::sema::elab::replaced_kind(&short, top.fn_place(short), &was, &t.to_string()).into());
            }
            crate::interp::vars::set_type(*i, t);
        }
        let t = Top { pipe: std::sync::Arc::new(pipe), gives: Gives::Nothing, defines: true, run: true, seq: top.seq, joins: false, at: Some(written(item)) };
        match new {
            true => self.program.push(t),
            false => self.place(t)?,
        }
        Ok(())
    }
}

/// What each library a program started with gave (`Compiled::import`): the file and its
/// text, the passes, names, imports, names used and globals, and the texts it read (`Lets::texts`).
type Library = ((String, Text, Sym, Sym, bool), Compiled, Defs, Vec<String>, Vec<Sym>, Parsed, Vec<(Sym, String, Text)>);
/// The ones used last, the last last.
static LIBRARIES: std::sync::Mutex<Vec<std::sync::Arc<Library>>> = std::sync::Mutex::new(Vec::new());
pub(crate) const LIBRARIES_KEPT: usize = 8;

fn libraries() -> std::sync::MutexGuard<'static, Vec<std::sync::Arc<Library>>> {
    LIBRARIES.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) fn libraries_kept() -> usize {
    libraries().len()
}

/// What the prelude (the sources of the modules the installed libraries open, in their order)
/// defines, which every program starts with: its variables, and the names of its functions.
static PRELUDE: crate::host::registry::Table<(Compiled, Defs)> = crate::host::registry::Table::new("the prelude", || {
    crate::host::registry::read_first()?;
    crate::types::declared::outside(read_prelude_sources)
});

/// What the prelude defines: the sources the installed libraries open, read in their order.
fn read_prelude_sources() -> Result<(Compiled, Defs), CheckError> {
    let (mut passes, mut defs, mut lets) = (Compiled::default(), Defs::default(), Lets::default());
    let mut globals = Parsed::default();
    let r = crate::host::registry::installed();
    let opened = r.sources().filter(|s| r.opened().contains(&s.module));
    parsing(&mut globals, || {
        for s in opened {
            let key = source_key(s);
            if !lets.imported.contains(&key) {
                let m = s.module;
                let r = passes.read_module(m, key, &registered_text(s), m.to_string(), true, true, &mut defs, &mut lets);
                r.map_err(|e| in_source(m, e))?;
            }
        }
        Ok::<_, CheckError>(())
    })?;
    (globals.space.own, globals.space.opened) = (super::names::none(), core().to_vec());
    let mut p = Compiled { defaults: passes.program.len(), ..Compiled::default() };
    (p.default_globals, p.default_defs) = (globals.vars.len(), passes.defs.len());
    (p.program, p.globals, p.defs, p.def_at, p.seqs) = (passes.program, globals, passes.defs, passes.def_at, passes.seqs);
    Ok((p, defs))
}

/// Reads the registered source of `module` as a program that imports it.
pub(crate) fn read_imported(module: Sym) -> Result<(), Error> {
    crate::Program::new().read(format!("(import @qualified {module})")).map(|_| ())
}

/// The error `e` of the registered source of `module`, which names the module where it has no place.
pub(crate) fn in_source(module: Sym, e: CheckError) -> CheckError {
    match e.place() {
        Some(_) => e,
        None => e.map(|e| format!("the source of {module}: {e}")),
    }
}

/// What `read` makes of `part` of a registered source, whose whole text `text` gives; an error is at its place,
/// at `part` where it names no finer one: `read` runs again to find it.
#[inline]
pub(crate) fn placing<T>(text: impl FnOnce() -> Text, part: Option<&str>, mut read: impl FnMut() -> Result<T, CheckError>) -> Result<T, CheckError> {
    #[cold]
    fn again<T>(text: Text, part: Option<&str>, e: CheckError, read: &mut dyn FnMut() -> Result<T, CheckError>) -> CheckError {
        let _reading = Reading::of(&text);
        let e = read().err().unwrap_or(e);
        e.at(part.map(written).as_ref())
    }
    read().map_err(|e| again(text(), part, e, &mut read))
}

/// Reads the prelude, or gives the error of reading the sources the installed libraries open.
pub(crate) fn read_prelude() -> Result<(), CheckError> {
    PRELUDE.get().as_ref().map(|_| ()).map_err(CheckError::clone)
}

/// The names of the prelude where it has been read.
pub(crate) fn prelude_names_read() -> Option<&'static Parsed> {
    PRELUDE.read_before().map(|p| &p.0.globals)
}

fn prelude_read() -> &'static (Compiled, Defs) {
    PRELUDE.get().as_ref().expect("install reads the prelude")
}

/// The source the module `module` names: its key, its text, and whether the host registers it, for
/// a text that is itself registered where `in_registered`; files are counted from `root`.
fn source_of(module: Sym, root: Option<&std::path::Path>, in_registered: bool) -> Result<(String, Text, bool), CheckError> {
    let r = crate::host::registry::installed();
    let path = module_path(module.as_str());
    let found = (!in_registered).then(|| module_file(root, &path)).flatten();
    Ok(match (r.source(module), found) {
        (Some(s), Some(f)) if s.file.as_deref() != Some(&f) => {
            return Err(format!("import {module}: the source registered as {module} and the file {path} are both module {module}").into());
        }
        (Some(s), _) => {
            (source_key(s), registered_text(s), true)
        }
        (None, Some(f)) => {
            if let Some(s) = r.source_of_file(&f) {
                return Err(format!("import {module}: the file {path} is the source registered as {}", s.module).into());
            }
            let text = std::fs::read_to_string(&f).map_err(|e| format!("import {module}: {e}"))?;
            if library_source(&text) {
                return Err(format!("import {module}: it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it").into());
            }
            let name = root.map_or_else(|| std::path::PathBuf::from(&path), |d| d.join(&path));
            (f.display().to_string(), Text::from(text).named(name.display().to_string()), false)
        }
        (None, None) => {
            let whole = crate::host::registry::whole_names(&module, r.importable(), if in_registered { &[] } else { r.opened() });
            let none = || format!("import {module}: no source is registered as {module}, and there is no file {path}{}", whole.map_or_else(String::new, |w| format!("; {w}")));
            return Err(r.left_out(module.as_str()).unwrap_or_else(none).into());
        }
    })
}

/// The text of the registered source `s`, wherever it was read from; its positions are written with the path its
/// module would have as a file, `std/list.tn` for `std.list`.
pub(crate) fn registered_text(s: &crate::host::registry::Source) -> Text {
    Text::from(s.text).named(module_path(&s.module))
}

/// The key a registered source is imported by: its file where it was read from one, else its
/// module.
fn source_key(s: &crate::host::registry::Source) -> String {
    s.file.as_ref().map_or_else(|| s.module.to_string(), |f| f.display().to_string())
}

/// The file of the module `module`, its parts the directories and the file's name without
/// `.tn`, written with `/` from the program's directory.
pub(crate) fn module_path(module: &str) -> String {
    format!("{}.tn", module.replace('.', "/"))
}

/// The file `path` (`module_path`) in the directory `root`, the current one where none,
/// canonical; `None` where there is none of that spelling: a file system that ignores case gives
/// a file no second name.
fn module_file(root: Option<&std::path::Path>, path: &str) -> Option<std::path::PathBuf> {
    let file = root.map_or_else(|| std::path::PathBuf::from(path), |d| d.join(path));
    let found = file.is_file().then(|| std::fs::canonicalize(&file).unwrap_or(file))?;
    let spelled = |f: &std::path::Path| f.components().rev().map(|c| c.as_os_str().to_string_lossy().into_owned()).take(path.split('/').count()).collect::<Vec<_>>();
    let (on_disk, asked) = (spelled(&found), spelled(std::path::Path::new(path)));
    let other_case = on_disk != asked && on_disk.iter().zip(&asked).all(|(a, b)| a.eq_ignore_ascii_case(b));
    (!other_case).then_some(found)
}

/// Why `w` is no module's name, which is names joined by `.`; `None` where it is one.
pub(crate) fn module_problem(w: &str) -> Option<String> {
    let why = |p: &str| -> Option<String> {
        if p.is_empty() {
            return Some("it has an empty part".into());
        }
        if p.starts_with(|c: char| c.is_ascii_digit()) {
            return Some(format!("{p} starts with a digit"));
        }
        if let Some(c) = p.chars().find(|c| !(c.is_ascii_alphanumeric() || *c == '_')) {
            return Some(format!("{p} has {c:?}"));
        }
        if crate::sema::defs::reserved(p) {
            return Some(format!("{p} is a word of the language"));
        }
        None
    };
    w.split('.').find_map(why).map(|why| format!("a module's name is names joined by '.', and {why}"))
}

/// The import item of the module `module`.
pub(crate) fn import_text(module: Sym, qualified: bool) -> String {
    let q = if qualified { "@qualified " } else { "" };
    format!("(import {q}{module})")
}

/// The module an import item names and whether it is `@qualified`.
pub(crate) fn import_of(item: &str) -> Result<(Sym, bool), CheckError> {
    let expected = || format!("expected (import MODULE), @qualified after import: {}", shown(item));
    let body = item.strip_prefix("(import").and_then(|r| r.trim_end().strip_suffix(')')).ok_or_else(expected)?.trim();
    let (qualified, written) = match body.strip_prefix('@') {
        Some(r) => match r.split_once(char::is_whitespace) {
            Some(("qualified", w)) => (true, w.trim()),
            _ => return Err(CheckError::about(Some(&self::written(body)), format!("unknown attribute @{} of import; known: @qualified", r.split(char::is_whitespace).next().unwrap_or(r)))),
        },
        None => (false, body),
    };
    if written.is_empty() || written.contains(|c: char| c.is_whitespace() || matches!(c, '"' | '(' | ')' | '#')) {
        return Err(CheckError::about(Some(&self::written(body)), expected()));
    }
    match module_problem(written) {
        Some(why) => Err(CheckError::about(Some(&self::written(written)), format!("import {written}: {why}"))),
        None => Ok((Sym::of(written), qualified)),
    }
}

/// The items of a program's text and the lines they start at: forms `(def ...)` and
/// `(import ...)`, `NAME = VALUE` items and statements, each ending at the end of a line
/// outside parentheses and brackets that does not end in `|>` and is not followed by a line that starts with
/// `|>`, blank lines and comments between skipped; `#` starts a comment to the end of the line. Each is the part of `text` from its first
/// code to its last, comments between kept (`shown` writes it without them).
pub(crate) fn items_of(text: &str) -> Result<Vec<(usize, &str)>, CheckError> {
    let codes = super::lexer::line_codes(text);
    match split_items(text, &codes, |l| l.depth) {
        Ok(Split { items, over: None }) => return Ok(items),
        Ok(Split { items, over: Some(item) }) => return match unpaired(item)? {
            Some(at) => Err(CheckError::about(Some(&written(&item[at..at + 1])), "unexpected ): it closes no (")),
            None => Ok(items),
        },
        Err(_) => {}
    }
    // An unclosed bracket may be one of a type written wrong, which the reader names: the items as
    // the parentheses alone divide them.
    let item = match split_items(text, &codes, |l| l.parens) {
        Ok(split) => return Ok(split.items),
        Err(item) => item,
    };
    let form = &item[unpaired(item)?.unwrap_or(0)..];
    Err(CheckError::about(Some(&written(form)), format!("unclosed form: {}", shown(form.lines().next().unwrap_or(form)))))
}

/// The place in `item` of the first `)` that closes no `(`, else of the first `(` left open.
fn unpaired(item: &str) -> Result<Option<usize>, CheckError> {
    let mut open = Vec::new();
    for t in lex(item)? {
        match t.tok {
            Tok::Open => open.push(t.start as usize),
            Tok::Close if open.pop().is_none() => return Ok(Some(t.start as usize)),
            _ => {}
        }
    }
    Ok(open.first().copied())
}

/// The items of a text (`items_of`), and the first that closes more than it opens.
struct Split<'s> {
    items: Vec<(usize, &'s str)>,
    over: Option<&'s str>,
}

/// The items of `text` by its lines `codes` and the delimiters each opens less those it closes, which
/// `depth_of` gives (`items_of`), or the text of the last where it is unclosed.
fn split_items<'s>(text: &'s str, codes: &[Line<'s>], depth_of: fn(&Line) -> i32) -> Result<Split<'s>, &'s str> {
    let (mut open, mut depth, mut start, mut from, mut to) = (false, 0i32, 0, 0, 0);
    let mut items: Vec<(usize, &str)> = Vec::new();
    let mut over = None;
    let at = |l: &str| l.as_ptr() as usize - text.as_ptr() as usize;
    // The code of the next line with any, which continues an item when it starts with `|>`.
    let next_code = |n: usize| codes[n + 1..].iter().map(|l| l.code.trim()).find(|c| !c.is_empty());
    for (n, l) in codes.iter().enumerate() {
        let code = l.code.trim_end();
        if depth == 0 && code.trim().is_empty() && !open {
            continue;
        }
        if !open {
            (open, start, from) = (true, n + 1, at(code.trim_start()));
        }
        depth += depth_of(l);
        to = at(code) + code.len();
        if depth > 0 || l.inside || code.ends_with("|>") || code.trim().is_empty() || next_code(n).is_some_and(|c| c.starts_with("|>")) {
            continue;
        }
        items.push((start, &text[from..to]));
        if depth < 0 && over.is_none() {
            over = Some(&text[from..to]);
        }
        (open, depth) = (false, 0);
    }
    match open {
        true => Err(&text[from..to]),
        false => Ok(Split { items, over }),
    }
}

/// The items of a source text and their tokens, lexed once (`items_lexed`).
#[derive(Default)]
pub(crate) struct LexedItems<'s> {
    /// What `items_of` gives.
    pub(crate) items: Vec<(usize, &'s str)>,
    /// The tokens of every item, each at its place in its item's text.
    toks: Vec<Token<'s>>,
    /// For each item, the place of its text in the source and of its tokens in `toks`.
    spans: Vec<(usize, std::ops::Range<u32>)>,
}

impl<'s> LexedItems<'s> {
    /// The items `items`, without tokens.
    pub(crate) fn unlexed(items: Vec<(usize, &'s str)>) -> LexedItems<'s> {
        LexedItems { items, toks: Vec::new(), spans: Vec::new() }
    }

    /// The tokens of the item whose text starts at `at` in the source.
    pub(crate) fn at(&self, at: usize) -> Option<&[Token<'s>]> {
        let k = self.spans.binary_search_by_key(&at, |s| s.0).ok()?;
        let r = &self.spans[k].1;
        Some(&self.toks[r.start as usize..r.end as usize])
    }
}

/// `items_of(text)` and the tokens of each item, as `lex` gives them, from one lexing of the
/// whole text; `None` where it does not lex or an item is not closed, or closes more than it opens.
pub(crate) fn items_lexed(text: &str) -> Option<LexedItems<'_>> {
    let mut toks = lex(text).ok()?;
    let b = text.as_bytes();
    let mut out = LexedItems { items: Vec::new(), toks: Vec::new(), spans: Vec::new() };
    let (mut depth, mut first, mut line, mut counted) = (0i32, 0usize, 1usize, 0usize);
    for k in 0..toks.len() {
        match toks[k].tok {
            Tok::Open | Tok::OpenDelim(_) => depth += 1,
            Tok::Close | Tok::CloseDelim(_) => depth -= 1,
            _ => {}
        }
        if depth > 0 {
            continue;
        }
        if depth < 0 {
            return None;
        }
        // As `items_of`, an item ends with a line where no `|>` joins the next.
        let end = toks[k].end as usize;
        let next = toks.get(k + 1).map(|t| t.start as usize);
        if next.is_some_and(|n| !b[end..n].contains(&b'\n') || text[n..].starts_with("|>")) || text[..end].ends_with("|>") {
            continue;
        }
        let from = toks[first].start as usize;
        line += super::lexer::newlines(&b[counted..from]);
        counted = from;
        out.items.push((line, &text[from..end]));
        out.spans.push((from, first as u32..k as u32 + 1));
        for t in &mut toks[first..=k] {
            t.start -= from as u32;
            t.end -= from as u32;
        }
        (first, depth) = (k + 1, 0);
    }
    (first == toks.len()).then_some(LexedItems { toks, ..out })
}

/// The item `item` (`items_of`) as messages and listings write it: each line without its
/// comment and the white space at its end, the first without the white space at its start; a string
/// literal that spans lines as it is.
pub(crate) fn shown(item: &str) -> String {
    let mut out = String::with_capacity(item.len());
    for (k, l) in super::lexer::line_codes(item).into_iter().enumerate() {
        let code = if l.inside { l.code } else { l.code.trim_end() };
        match k {
            0 => out.push_str(code.trim_start()),
            _ => {
                out.push('\n');
                out.push_str(code);
            }
        }
    }
    out
}

/// A source text read, kept once: the written forms of its literals are parts of it. A
/// `String` is moved in, a `&'static str` borrowed. Its name is what positions in it are written
/// with: the path of its file, or a name such as `<-e>`; `<source>` where none is given.
#[derive(Clone)]
pub struct Text(std::sync::Arc<Source>);

#[derive(Clone)]
struct Source {
    text: std::borrow::Cow<'static, str>,
    name: Option<std::sync::Arc<str>>,
    /// A copy of a part of a source, at no position.
    copy: bool,
    lines: std::sync::OnceLock<Lines>,
    impls: std::sync::OnceLock<ImplHeads>,
}

/// The heads of the `impl`s a text writes, and the types and traits it defines, each with its place among
/// the items.
#[derive(Clone, Default)]
struct ImplHeads {
    /// By the names of the trait and of the type without a module, the type's empty where it is written by a
    /// notation.
    heads: FastMap<(Sym, Sym), Vec<ImplHead>>,
    types: FastMap<Sym, usize>,
}

/// The place of an `impl`, and its trait and type as written.
#[derive(Clone)]
struct ImplHead {
    at: usize,
    tr: Sym,
    ty: Sym,
}

impl ImplHeads {
    fn of(text: &str) -> ImplHeads {
        let mut out = ImplHeads::default();
        for (k, (_, item)) in items_of(text).unwrap_or_default().into_iter().enumerate() {
            match item_word(item) {
                Some(ItemWord::Impl) => {
                    let head = crate::types::traits::impl_head_part(item);
                    let read = lex(head).and_then(|toks| super::reader::impl_head(&toks, head));
                    if let Ok((_, tr, ty)) = read {
                        let short = |w: Sym| super::names::split_sym(w).map_or(w, |(_, n)| n);
                        let inner = ty.strip_prefix('(').map_or(ty.as_str(), |t| t.trim_start());
                        let named = inner.split(|c: char| c.is_whitespace() || c == ')').next().filter(|w| w.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.'));
                        let name = named.map_or(Sym::EMPTY, |w| short(Sym::of(w)));
                        out.heads.entry((short(tr), name)).or_default().push(ImplHead { at: k, tr, ty });
                    }
                }
                Some(ItemWord::Type | ItemWord::Trait) => {
                    for d in lex(item).map(|toks| Once::of(item, &toks)).unwrap_or_default() {
                        if let Once::Type(f) = d {
                            out.types.insert(f.name, k);
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Whether the source text being read writes an `impl`, read yet or not, of the trait `tr` for the type `ty`,
/// which `is` tells of those as written. One after a type or trait of the same name that the text defines is
/// of that, which may not be read yet.
pub(crate) fn writes_impl(is: impl Fn(Sym, Sym) -> bool, tr: Full, ty: Full) -> bool {
    let Some(text) = READING.with_borrow(|r| r.clone()) else { return false };
    let all = text.0.impls.get_or_init(|| ImplHeads::of(&text));
    let own = super::names::own();
    let hidden = |w: Sym, f: Full, k: usize| f.module != own && super::names::split_sym(w).is_none() && all.types.get(&f.name).is_some_and(|j| *j < k);
    [ty.name, Sym::EMPTY].iter().filter_map(|n| all.heads.get(&(tr.name, *n))).flatten().any(|h| !hidden(h.tr, tr, h.at) && !hidden(h.ty, ty, h.at) && is(h.tr, h.ty))
}

/// Where the lines of a text start, and its bytes that continue a character, each in increasing order.
#[derive(Clone)]
struct Lines {
    starts: Vec<u32>,
    within: Vec<u32>,
}

impl Text {
    fn of(text: std::borrow::Cow<'static, str>) -> Text {
        Text(std::sync::Arc::new(Source { text, name: None, copy: false, lines: Default::default(), impls: Default::default() }))
    }

    /// A text made by the language, at no position.
    pub(crate) fn made(text: String) -> Text {
        Text(std::sync::Arc::new(Source { text: std::borrow::Cow::Owned(text), name: None, copy: true, lines: Default::default(), impls: Default::default() }))
    }

    /// The text named `name`, as its positions are written; a path's separators are `/` on every
    /// platform.
    pub fn named(self, name: impl Into<std::sync::Arc<str>>) -> Text {
        let mut s = std::sync::Arc::unwrap_or_clone(self.0);
        let name = name.into();
        s.name = Some(match cfg!(windows) && name.contains('\\') {
            true => name.replace('\\', "/").into(),
            false => name,
        });
        Text(std::sync::Arc::new(s))
    }

    /// The name its positions are written with.
    pub fn name(&self) -> &str {
        self.0.name.as_deref().unwrap_or("<source>")
    }

    /// The position of the byte `at` of it; none for a copy of a part of a source.
    pub(crate) fn position(&self, at: usize) -> Option<crate::error::Position> {
        if self.0.copy {
            return None;
        }
        let at = at.min(self.0.text.len()) as u32;
        let Lines { starts, within } = self.0.lines.get_or_init(|| {
            let bytes = self.0.text.as_bytes();
            let starts = std::iter::once(0).chain(bytes.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(k, _)| k as u32 + 1)).collect();
            let within = bytes.iter().enumerate().filter(|(_, b)| **b & 0xc0 == 0x80).map(|(k, _)| k as u32).collect();
            Lines { starts, within }
        });
        let line = starts.partition_point(|s| *s <= at);
        let start = starts[line - 1];
        let column = 1 + (at - start) as usize - (within.partition_point(|k| *k < at) - within.partition_point(|k| *k < start));
        Some(crate::error::Position::new(self.name(), line as u32, column as u32))
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Text) -> bool {
        self.0.text == other.0.text
    }
}

impl From<String> for Text {
    fn from(s: String) -> Text {
        Text::of(std::borrow::Cow::Owned(s))
    }
}

impl From<&'static str> for Text {
    fn from(s: &'static str) -> Text {
        Text::of(std::borrow::Cow::Borrowed(s))
    }
}

impl From<std::borrow::Cow<'static, str>> for Text {
    fn from(s: std::borrow::Cow<'static, str>) -> Text {
        Text::of(s)
    }
}

impl std::ops::Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0.text
    }
}

thread_local! {
    static READING: std::cell::RefCell<Option<Text>> = const { std::cell::RefCell::new(None) };
}

/// The source text being read, while it is held; the one read before it after.
struct Reading(Option<Text>);

impl Reading {
    fn of(text: &Text) -> Reading {
        Reading(READING.replace(Some(text.clone())))
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        READING.set(self.0.take());
    }
}

/// A part of a source text read, which it keeps: a literal as written, an item.
#[derive(Clone)]
pub struct Written {
    text: Text,
    at: u32,
    end: u32,
}

impl Written {
    /// The part `at..end` of `text`.
    fn of(text: Text, at: usize, end: usize) -> Written {
        Written { text, at: at as u32, end: end as u32 }
    }

    pub fn as_str(&self) -> &str {
        &self.text[self.at as usize..self.end as usize]
    }

    /// The whole text and where in it this part starts and ends.
    pub(crate) fn parts(&self) -> (&str, usize, usize) {
        (&self.text, self.at as usize, self.end as usize)
    }
}

impl From<&str> for Written {
    fn from(w: &str) -> Written {
        Written::of(Text::made(w.to_string()), 0, w.len())
    }
}

impl Written {
    /// The position it starts at, none where it is no part of a source.
    pub fn position(&self) -> Option<crate::error::Position> {
        self.text.position(self.at as usize)
    }

    /// The part `w` of `text`, where it is one.
    pub(crate) fn within(text: &Text, w: &str) -> Option<Written> {
        let at = (w.as_ptr() as usize).checked_sub(text.as_ptr() as usize).filter(|at| at + w.len() <= text.len())?;
        Some(Written::of(text.clone(), at, at + w.len()))
    }

    /// Whether it ends before the part `w` of its source starts.
    pub(crate) fn before(&self, w: &Written) -> bool {
        self.end <= w.at
    }

    /// Whether it is in the part `w` of its source.
    pub(crate) fn is_in(&self, w: &str) -> bool {
        Written::within(&self.text, w).is_some_and(|w| w.at <= self.at && self.end <= w.end)
    }

    /// Whether it is a part of a source, not a copy of one.
    pub(crate) fn in_source(&self) -> bool {
        !self.text.0.copy
    }

    /// What `f` makes of the text `s` where the source goes on with it from the start of this
    /// part, read as that part of its source, so that the places of its own parts are known;
    /// `None` where the source does not go on with `s` or this is no part of a source.
    pub(crate) fn read_from<T>(&self, s: &str, f: impl FnOnce(&str) -> T) -> Option<T> {
        if !self.in_source() {
            return None;
        }
        let w = self.text[self.at as usize..].get(..s.len()).filter(|w| *w == s)?;
        let _reading = Reading::of(&self.text);
        Some(f(w))
    }

    /// Where the name `n` is first written in the text `s` the source goes on with from the start
    /// of this part.
    pub(crate) fn name_in(&self, s: &str, n: &str) -> Option<Written> {
        let t = self.read_from(s, |w| lex(w).ok()?.into_iter().find(|t| matches!(t.tok, Tok::Name(m) if m == n)).map(|t| (t.start, t.end)))??;
        Some(Written::of(self.text.clone(), self.at as usize + t.0 as usize, self.at as usize + t.1 as usize))
    }

    /// Where the position `path` of the parentheses this part starts with is written, as in the
    /// pattern `(a, (b, c))` or the call `(f x)`: its first token, a name or the `(` of the
    /// parentheses in it; the `(` itself for no path.
    pub(crate) fn group_part(&self, path: &[usize]) -> Option<Written> {
        if !self.in_source() {
            return None;
        }
        let toks = lex(self.as_str()).ok()?;
        let mut first = 0;
        for &k in path {
            if !matches!(toks.get(first)?.tok, Tok::Open) {
                return None;
            }
            let (mut depth, mut count, mut starts, mut found) = (0usize, 0, true, None);
            for (j, t) in toks.iter().enumerate().skip(first + 1) {
                if depth == 0 && starts {
                    if count == k {
                        found = Some(j);
                        break;
                    }
                    starts = false;
                }
                match t.tok {
                    Tok::Open | Tok::OpenDelim(_) => depth += 1,
                    Tok::Close | Tok::CloseDelim(_) if depth == 0 => return None,
                    Tok::Close | Tok::CloseDelim(_) => depth -= 1,
                    Tok::Comma if depth == 0 => (count, starts) = (count + 1, true),
                    _ => {}
                }
            }
            first = found?;
        }
        let t = toks.get(first)?;
        Some(Written::of(self.text.clone(), self.at as usize + t.start as usize, self.at as usize + t.end as usize))
    }

    /// The part `at..end` of `text`.
    #[cfg(test)]
    pub(crate) fn part(text: &Text, at: usize, end: usize) -> Written {
        Written::of(text.clone(), at, end)
    }
}

impl PartialEq for Written {
    fn eq(&self, other: &Written) -> bool {
        self.as_str() == other.as_str()
    }
}

impl std::fmt::Debug for Written {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
    }
}

/// Where the part `w` of the source text being read is, as `PATH:LINE:COL`.
pub(crate) fn place_of(w: &str) -> String {
    written(w).position().map_or_else(|| "a place of no source".into(), |p| p.to_string())
}

/// The text `w`: a part of the source text being read where it is one, else a copy.
pub(crate) fn written(w: &str) -> Written {
    READING.with_borrow(|r| r.as_ref().and_then(|t| Written::within(t, w)).unwrap_or_else(|| w.into()))
}

/// The names the prelude defines.
pub fn prelude() -> Defs {
    prelude_read().1.clone()
}

/// The variables and modules the prelude defines, which a lookup outside a parse sees.
pub(crate) fn prelude_names() -> &'static Parsed {
    &prelude_read().0.globals
}

/// A top-level item `NAME = VALUE` or `NAME:TYPE = VALUE`.
pub(crate) struct TopAssignment<'s> {
    pub(crate) name: &'s str,
    /// The type written, no function type: `f:num->num = inc` is a statement.
    pub(crate) ty: Option<&'s str>,
    pub(crate) value: &'s str,
}

pub(crate) fn top_assignment(item: &str) -> Option<TopAssignment<'_>> {
    let named = |n: &str| super::names::is_name(n) || n == "_";
    if let Some((name, val)) = item.split_once('=')
        && named(name.trim_end())
    {
        return (!val.starts_with(super::lexer::symbol_char)).then_some(TopAssignment { name: name.trim_end(), ty: None, value: val.trim() });
    }
    if !named(item.split_once(':')?.0.trim_end()) {
        return None;
    }
    let toks = lex(item).ok()?;
    let a = super::reader::typed_value(&toks, item)?;
    let part = |s: &str| &item[s.as_ptr() as usize - item.as_ptr() as usize..][..s.len()];
    Some(TopAssignment { name: part(a.name), ty: a.ty.map(part), value: part(a.value) })
}

/// The word after the `(` an item starts with.
/// The words that start a top-level item, `(WORD ...)`.
#[derive(Clone, Copy)]
pub(crate) enum ItemWord {
    Import,
    Foreign,
    Rust,
    Crate,
    Def,
    Extern,
    Type,
    Trait,
    Infix,
    Prefix,
    Literal,
    Impl,
}

pub(crate) const ITEM_WORDS: [(&str, ItemWord); 12] = [
    ("import", ItemWord::Import),
    ("foreign", ItemWord::Foreign),
    ("rust", ItemWord::Rust),
    ("crate", ItemWord::Crate),
    ("def", ItemWord::Def),
    ("extern", ItemWord::Extern),
    ("type", ItemWord::Type),
    ("trait", ItemWord::Trait),
    ("infix", ItemWord::Infix),
    ("prefix", ItemWord::Prefix),
    ("literal", ItemWord::Literal),
    ("impl", ItemWord::Impl),
];

pub(crate) fn item_word(item: &str) -> Option<ItemWord> {
    let h = head(item)?;
    ITEM_WORDS.iter().find(|(w, _)| *w == h).map(|(_, k)| *k)
}

fn head(item: &str) -> Option<&str> {
    item.strip_prefix('(').map(|r| r.split(|c: char| c.is_whitespace() || c == '(' || c == ')').next().unwrap_or(""))
}

/// Whether the item `item` of a registered source is one the registry reads alone, which a
/// program skips.
fn declared_only(item: &str) -> bool {
    matches!(item_word(item), Some(ItemWord::Extern | ItemWord::Foreign | ItemWord::Rust | ItemWord::Crate))
}

/// Whether the source `text` is a library's: it has a `(crate ...)` or `(rust ...)` item.
fn library_source(text: &str) -> bool {
    items_of(text).is_ok_and(|items| items.iter().any(|(_, i)| matches!(item_word(i), Some(ItemWord::Crate | ItemWord::Rust))))
}

/// A library's source a program imports (`library_files`).
#[derive(Clone, Debug)]
pub struct LibraryFile {
    /// Its module: its path as a module's name (`file_module`).
    pub module: String,
    /// The file, canonical.
    pub path: std::path::PathBuf,
    /// Its text.
    pub text: String,
}

/// The module the file `path` is, its path from the directory its names are counted from:
/// the directories and the file's name without `.tn` joined by `.`, each a name.
pub(crate) fn file_module(path: &std::path::Path) -> Result<String, String> {
    use std::path::Component;
    let shown = path.display();
    let mut parts = Vec::new();
    for c in path.components() {
        match c {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return Err(format!("{shown}: a file outside the directory its name is counted from has no module name")),
        }
    }
    let Some(last) = parts.pop() else { return Err(format!("{shown}: no file")) };
    let Some(stem) = last.strip_suffix(".tn") else { return Err(format!("{shown}: a module's file is named NAME.tn")) };
    parts.push(stem.to_string());
    if let Some(p) = parts.iter().find(|p| p.contains('.')) {
        return Err(format!("{shown}: a module's name is names joined by '.', and {p} has '.'"));
    }
    let module = parts.join(".");
    match module_problem(&module) {
        Some(why) => Err(format!("{shown}: {why}")),
        None => Ok(module),
    }
}

/// The sources of libraries (files with a `(crate ...)` or `(rust ...)` item) the files `paths`
/// are or import, directly or through the files they import, each once, a file after those it
/// imports; files are found as `import` finds them, and an import with no file left to the
/// registry. A file of `paths` that is a program counts the files it imports from its own
/// directory; one that is a library is the module its path from the current directory names
/// (`file_module`), and counts the files it imports from there. One file is one module, and one
/// module one file.
pub fn library_files(paths: &[&std::path::Path]) -> Result<Vec<LibraryFile>, Error> {
    type Seen = Vec<(std::path::PathBuf, Sym, String)>;
    /// The file `key` as the module `module`, written `written`: false where it was seen before.
    fn first(key: &std::path::Path, module: Sym, written: &str, seen: &mut Seen) -> Result<bool, String> {
        match seen.iter().find(|(k, m, _)| (*m == module) != (k == key)) {
            Some((_, m, other)) if *m == module => Err(format!("module {module} is read from {other} and from {written}")),
            Some((_, m, other)) => Err(format!("module {module} is read from {other}, which is module {m}")),
            None if seen.iter().any(|(k, ..)| k == key) => Ok(false),
            None => {
                seen.push((key.to_path_buf(), module, written.to_string()));
                Ok(true)
            }
        }
    }
    fn walk(root: &std::path::Path, text: &Text, seen: &mut Seen, out: &mut Vec<LibraryFile>) -> Result<(), CheckError> {
        let _reading = Reading::of(text);
        for (_, item) in items_of(text)? {
            if !matches!(item_word(item), Some(ItemWord::Import)) {
                continue;
            }
            let (module, _) = import_of(item)?;
            let written = module_path(module.as_str());
            let Some(key) = module_file(Some(root), &written) else { continue };
            if !first(&key, module, &written, seen)? {
                continue;
            }
            let text = Text::from(std::fs::read_to_string(&key).map_err(|e| format!("import {module}: {e}"))?).named(&*written);
            walk(root, &text, seen, out).map_err(|e| match e.place() {
                Some(_) => e,
                None => e.map(|e| format!("{written}: {e}")),
            })?;
            if library_source(&text) {
                out.push(LibraryFile { module: module.to_string(), path: key, text: text.to_string() });
            }
        }
        Ok(())
    }
    let (mut seen, mut out): (Seen, _) = (Vec::new(), Vec::new());
    for path in paths {
        let file = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let text = std::fs::read_to_string(&file).map_err(|e| Error::new(format!("cannot read {}: {}", path.display(), e.kind())))?;
        let written = path.display().to_string();
        let text = Text::from(text).named(&*written);
        if !library_source(&text) {
            seen.push((file.clone(), Sym::of_static(PROGRAM), written));
            let root = path.parent().unwrap_or(std::path::Path::new(""));
            walk(root, &text, &mut seen, &mut out).map_err(CheckError::error)?;
            continue;
        }
        let cwd = std::env::current_dir().and_then(std::fs::canonicalize).unwrap_or_default();
        let name = match file.strip_prefix(&cwd) {
            Ok(rel) => file_module(rel).map_err(|e| Error::new(e.replacen(&rel.display().to_string(), &written, 1)))?,
            Err(_) => return Err(Error::new(format!("{written}: a file outside the current directory has no module name"))),
        };
        if first(&file, Sym::of(&name), &written, &mut seen).map_err(Error::new)? {
            walk(std::path::Path::new(""), &text, &mut seen, &mut out).map_err(CheckError::error)?;
            out.push(LibraryFile { module: name, path: file, text: text.to_string() });
        }
    }
    Ok(out)
}

/// An item lexed.
type Lexed<'a> = Result<std::borrow::Cow<'a, [Token<'a>]>, CheckError>;

/// What a source text defines at most once (`order`); a later text may define it again.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Once {
    /// A function, a global variable or a top-level function variable, by full name.
    Name(Full),
    /// A `@junction` or `@convert` function, by full name.
    Role(Full),
    /// A type or a trait, by full name.
    Type(Full),
    /// An operator, written prefix where `true`.
    Operator(Sym, bool),
    Literal(super::names::LitKind<'static>),
}

impl Once {
    /// What the item `item`, lexed as `toks`, defines where it is neither a `def` nor the
    /// definition of a global variable, which `order` tells, nor an `impl`.
    fn of(item: &str, toks: &[Token<'_>]) -> Vec<Once> {
        use super::{names, reader};
        let own = |n: Sym| Full::new(names::own(), n);
        let one = match item_word(item) {
            Some(ItemWord::Type) => reader::type_item(toks, item).ok().map(|t| Once::Type(own(t.name))),
            Some(ItemWord::Trait) => reader::trait_item(toks, item).ok().map(|t| Once::Type(own(t.name))),
            Some(ItemWord::Infix | ItemWord::Prefix) => {
                let Ok((f, syms)) = reader::fixity_item(toks, item) else { return Vec::new() };
                return syms.into_iter().map(|s| Once::Operator(s, f.assoc == names::Assoc::Prefix)).collect();
            }
            Some(ItemWord::Literal) => reader::literal_item(toks, item).ok().map(|l| Once::Literal(l.binds.kind())),
            None => reader::typed_name(toks, item).map(|n| Once::Name(names::written_full(n))),
            _ => None,
        };
        one.into_iter().collect()
    }

    /// The error of an item that defines it after the one at `at` did.
    fn again(self, at: &str) -> String {
        match self {
            Once::Name(f) | Once::Role(f) | Once::Type(f) => {
                let name = if f.module == super::names::own() { f.name.to_string() } else { super::names::shown_full(f) };
                format!("{name} is already defined at {at}: a source text defines a name once")
            }
            Once::Operator(s, prefix) => {
                let kind = if prefix { "prefix" } else { "infix" };
                format!("{s} is already declared {kind} at {at}: a source text declares an operator once")
            }
            Once::Literal(k) => format!("{} already bound at {at}: a source text binds a kind of literal once", k.are()),
        }
    }
}

/// What an item of a source text defines, for the order of its items (`order`).
#[derive(Clone, PartialEq)]
enum Defines {
    /// A `def` that is not `@inline`, of a full name.
    Function(Full),
    /// A `def @inline`, of a full name.
    Inline(Full),
    /// `NAME = VALUE` of a global variable, by full name.
    Global(Full),
    /// `(import ...)`.
    Import,
    /// `(type ...)`, `(trait ...)` or a declaration of operators or literals, which the items after it may use.
    Type,
    /// `(impl ...)`, whose methods' bodies use functions as a `def`'s body does.
    Impl,
    /// A statement, or an item that does not read.
    Other,
}

/// The names `f` finds among those the bodies of the item `toks`, a `def`, an `impl`, a statement or the
/// definition of a variable, use and do not bind themselves, `tag` telling which names are tags; none where a
/// body does not read.
fn used_in<'n>(item: &str, toks: &[Token<'_>], tag: &dyn Fn(Sym) -> bool, f: impl Fn(&str) -> std::borrow::Cow<'n, [Full]>) -> Option<FastMap<Full, ()>> {
    let mut out = FastMap::default();
    let parts = match item_word(item) {
        Some(ItemWord::Impl) => crate::types::traits::inner_token_ranges(toks, 1).0,
        Some(_) => std::iter::once(0..toks.len()).collect(),
        None => {
            let p = super::reader::statement(toks, item).ok()?;
            p.names_used(&mut Default::default(), tag, &mut |n| out.extend(f(&n).iter().map(|f| (*f, ()))));
            return Some(out);
        }
    };
    for p in parts {
        let (params, body) = super::reader::params_and_body(&toks[p], item)?;
        let mut own = crate::sema::scope::Values::default();
        params.into_iter().for_each(|n| own.push(n));
        body.names_used(&mut own, tag, &mut |n| out.extend(f(&n).iter().map(|f| (*f, ()))));
    }
    Some(out)
}

/// The modules the imports of a source text read in, itself or through others, and that are not read yet.
struct Unread<'a> {
    /// The items of the source text.
    items: &'a [(usize, &'a str)],
    /// The text of a module an import names.
    text: &'a dyn Fn(Sym) -> Option<Text>,
    found: std::cell::OnceCell<Vec<UnreadModule>>,
}

struct UnreadModule {
    module: Sym,
    text: Text,
    /// The place of the first import that reads it.
    import: usize,
    /// Whether that import names it.
    direct: bool,
}

impl Unread<'_> {
    /// The full names the name `m.n` in the item `k` stands for once the imports above it are read, as
    /// `Space::named`, those of `@junction` and `@convert` definitions where `roles` gives the ones read;
    /// `here` tells the modules the text itself gives `n`.
    fn named(&self, m: Sym, n: Sym, k: usize, roles: Option<&Defs>, here: impl Fn(Sym) -> bool) -> Vec<Full> {
        let reached = super::names::with(|s| s.reached());
        let unread = self.found.get_or_init(|| {
            let mut unread: Vec<UnreadModule> = Vec::new();
            let imported = |i: &str| matches!(item_word(i), Some(ItemWord::Import)).then(|| import_of(i).ok()).flatten().map(|(m, _)| m);
            for (import, (_, item)) in self.items.iter().enumerate() {
                let mut left: Vec<(Sym, bool)> = imported(item).into_iter().map(|m| (m, true)).collect();
                while let Some((module, direct)) = left.pop() {
                    if let Some(u) = unread.iter_mut().find(|u| u.module == module) {
                        u.direct |= direct;
                        continue;
                    }
                    if reached.contains(&module) {
                        continue;
                    }
                    let Some(text) = (self.text)(module) else { continue };
                    left.extend(items_of(&text).unwrap_or_default().into_iter().filter_map(|(_, i)| imported(i)).map(|m| (m, false)));
                    unread.push(UnreadModule { module, text, import, direct });
                }
            }
            unread
        });
        let own = super::names::own();
        let read = |m: Sym| here(m) || match roles {
            Some(defs) => defs.get_role(Full::new(m, n)).is_some(),
            None => super::names::with(|s| s.has(m, n)),
        };
        let built = |m: Sym| roles.is_none() && crate::host::registry::installed().items_of(m).is_some_and(|i| i.declares_extern(n));
        let gives = |m: Sym| read(m) || built(m) || unread.iter().any(|u| u.module == m && gives_name(&u.text, n, roles.is_some()));
        let all = reached.iter().copied().chain(unread.iter().filter(|u| u.import < k && (u.direct || u.module == m)).map(|u| u.module));
        let found = match super::names::by_tail(&m, own, all, gives) {
            none if none.is_empty() => super::names::with(|s| s.at(m, read)),
            found => found,
        };
        found.into_iter().map(|m| Full::new(m, n)).collect()
    }
}

/// The names the items of a source text define, found as the text writes them.
struct DefinedNames<'a> {
    own: Sym,
    /// The modules of `all`, each once.
    modules: Vec<Sym>,
    unread: &'a Unread<'a>,
    all: Vec<Full>,
    /// The places in `all`, by module and name.
    names: FastMap<(&'static str, &'static str), usize>,
    /// Those of opened modules by the name alone, where the text's own module has none.
    opened: FastMap<&'static str, Vec<Full>>,
    /// The first bytes of what the modules may be written as, and of the names written without one.
    firsts: [bool; 256],
    bare_firsts: [bool; 256],
}

impl<'a> DefinedNames<'a> {
    /// `imported` gives the modules the text opens.
    fn of<I: Iterator<Item = Sym>>(own: Sym, all: Vec<Full>, unread: &'a Unread<'a>, imported: impl Fn() -> I) -> DefinedNames<'a> {
        let names = all.iter().enumerate().map(|(i, f)| ((f.module.as_str(), f.name.as_str()), i)).collect();
        let mut d = DefinedNames { own, modules: Vec::new(), unread, all: Vec::new(), names, opened: FastMap::default(), firsts: [false; 256], bare_firsts: [false; 256] };
        let mut opened = None;
        for f in &all {
            if !d.modules.contains(&f.module) {
                d.modules.push(f.module);
                f.module.split('.').for_each(|p| d.firsts[p.as_bytes().first().map_or(b'.', |b| *b) as usize] = true);
            }
            let seen = f.module == own || {
                let opened = opened.get_or_insert_with(|| super::names::with(|s| s.opened.iter().copied().chain(imported()).map(|m| (m, ())).collect::<FastMap<Sym, ()>>()));
                let seen = opened.contains_key(&f.module) && !super::names::own_has(f.name);
                if seen {
                    d.opened.entry(f.name.as_str()).or_default().push(*f);
                }
                seen
            };
            if seen && !f.name.is_empty() {
                d.bare_firsts[f.name.as_bytes()[0] as usize] = true;
            }
        }
        d.all = all;
        d
    }

    fn get(&self, w: &str) -> std::borrow::Cow<'_, [Full]> {
        match super::names::qualified(w) {
            Some(_) if !self.firsts[w.as_bytes()[0] as usize] => Default::default(),
            Some((m, n)) => match self.names.get(&(m, n)) {
                Some(i) => std::slice::from_ref(&self.all[*i]).into(),
                None => self.by_tail(m, n).into(),
            },
            None if !w.is_empty() && !self.bare_firsts[w.as_bytes()[0] as usize] => Default::default(),
            None => match self.names.get(&(self.own.as_str(), w)) {
                Some(i) => std::slice::from_ref(&self.all[*i]).into(),
                None => self.opened.get(w).map_or(&[][..], Vec::as_slice).into(),
            },
        }
    }

    /// Those of `all` that `m.n` stands for, `m` the whole name of no module that defines `n` here.
    fn by_tail(&self, m: &str, n: &str) -> Vec<Full> {
        let here = |o: &Sym| super::names::is_tail(o, m) && self.names.contains_key(&(o.as_str(), n));
        if !self.modules.iter().any(here) {
            return Vec::new();
        }
        let mut found = self.unread.named(Sym::of(m), Sym::of(n), usize::MAX, None, |o| self.modules.contains(&o) && here(&o));
        found.retain(|f| here(&f.module));
        found
    }
}

/// Whether the type item `item` has the tag `tag`.
fn has_tag(item: &str, tag: Sym) -> bool {
    let after = |w: &[Token<'_>]| matches!(w[0].tok, Tok::Sym(s, _) if s.ends_with(['<', '|'])) && matches!(w[1].tok, Tok::Name(n) if tag == *n);
    lex(item).is_ok_and(|toks| toks.windows(2).any(after))
}

/// Whether an item of the source `text` gives its module the name `n`: a function, a global variable, a tag
/// or a method of a trait; a `@junction` or a `@convert` where `role`.
fn gives_name(text: &str, n: Sym, role: bool) -> bool {
    use super::reader;
    let short = super::lexer::written_name(&n);
    let gives = |item: &str| match item_word(item) {
        Some(ItemWord::Def) => lex(item).is_ok_and(|toks| reader::head_at(&toks, item).is_some_and(|(h, _)| h.role.is_some() == role && h.name == n)),
        _ if role => false,
        Some(ItemWord::Type) => has_tag(item, n),
        Some(ItemWord::Trait) => lex(item).and_then(|toks| reader::trait_item(&toks, item)).is_ok_and(|t| t.methods.iter().any(|m| m.name == n)),
        Some(_) => false,
        None => lex(item).is_ok_and(|toks| match top_assignment(item) {
            Some(a) => n == *a.name && reader::statement(&toks, item).is_ok_and(|p| p.stages.len() == 1),
            None => reader::typed_name(&toks, item) == Some(n),
        }),
    };
    items_of(text).unwrap_or_default().into_iter().any(|(_, i)| i.contains(short) && gives(i))
}

/// Whether the source text being read gives its module the name `n` (`gives_name`).
pub(crate) fn text_defines(n: Sym) -> bool {
    READING.with_borrow(|r| r.clone()).is_some_and(|text| gives_name(&text, n, false))
}

/// What the items of a source text define and use. The functions (`def` without `@inline`) of the text are
/// seen from every item, and a global variable's definition from the bodies of `def`s; statements, definitions
/// of variables and imports keep their order, and an `@inline` function is seen from the items
/// after it, an item before it that uses one of an earlier text or of another module read first. Where an item defines
/// what one before it does (`Once`), an error. `text` gives the text of a module an import names. Two
/// `impl`s of a trait for a type are found where their types are read (`traits::impl_item`).
fn order(items: &[(usize, &str)], lexed: &[Lexed<'_>], defs: &Defs, text: &dyn Fn(Sym) -> Option<Text>) -> Result<Uses, (usize, CheckError)> {
    let n = items.len();
    let own = super::names::own();
    let mut kinds = Vec::with_capacity(n);
    // Where each item's body starts: after the head of a `def`, whose parameters it names, or
    // the `=` of a variable's definition.
    let mut starts = Vec::with_capacity(n);
    let mut params: Vec<Vec<Sym>> = Vec::with_capacity(n);
    let mut once: FastMap<Once, usize> = FastMap::default();
    let mut roles = Vec::with_capacity(n);
    let mut import = false;
    let unread = Unread { items, text, found: Default::default() };
    for (k, (_, item)) in items.iter().enumerate() {
        let toks = lexed[k].as_deref().unwrap_or(&[]);
        let mut own_params = Vec::new();
        let mut role = false;
        let mut defines = Vec::new();
        let word = item_word(item);
        // The full name a definition of `w` defines, which a module that an import before reads in may have.
        let defined = |w: Sym, role: bool| match super::names::split_sym(w) {
            None => Some(Full::new(own, w)),
            Some((m, n)) if import && m != own => match unread.named(m, n, k, role.then_some(defs), |m| m == own && !role && text_defines(n))[..] {
                [f] => Some(f),
                _ => None,
            },
            _ => crate::sema::defs::role_defined(w, role, defs).ok(),
        };
        let full_of = |w: Sym| defined(w, false).unwrap_or_else(|| super::names::written_full(w));
        let (kind, start) = if matches!(word, Some(ItemWord::Import)) {
            import = true;
            (Defines::Import, 0)
        } else if matches!(word, Some(ItemWord::Impl)) {
            (Defines::Impl, 0)
        } else if matches!(word, Some(ItemWord::Def)) {
            match super::reader::head_at(toks, item) {
                Some((h, at)) => {
                    role = h.role.is_some();
                    let full = defined(h.name, role);
                    let named = full.unwrap_or_else(|| super::names::written_full(h.name));
                    defines.push(if role { Once::Role(named) } else { Once::Name(named) });
                    match full {
                        Some(f) => {
                            own_params = h.params;
                            (if h.kind == DefKind::Run { Defines::Function(f) } else { Defines::Inline(f) }, at)
                        }
                        None => (Defines::Other, 0),
                    }
                }
                None => (Defines::Other, 0),
            }
        } else if let Some((name, value)) = top_assignment(item).map(|a| (Sym::of(a.name), a.value)).filter(|(name, _)| {
            let full = full_of(*name);
            let known = once.contains_key(&Once::Name(full)) || parsed_defines(full) || super::names::qualified(name).is_some() || super::names::with(|s| s.sees(*name));
            known || !super::reader::statement(toks, item).is_ok_and(|p| p.stages.len() > 1)
        }) {
            defines.push(Once::Name(full_of(name)));
            match super::names::defined(name) {
                Ok(f) => {
                    let at = value.as_ptr() as usize - item.as_ptr() as usize;
                    (Defines::Global(f), toks.partition_point(|t| (t.start as usize) < at))
                }
                Err(_) => (Defines::Other, 0),
            }
        } else {
            defines = Once::of(item, toks);
            let declares = matches!(word, Some(ItemWord::Type | ItemWord::Trait | ItemWord::Infix | ItemWord::Prefix | ItemWord::Literal));
            (if declares { Defines::Type } else { Defines::Other }, 0)
        };
        for d in defines {
            if let Some(j) = once.insert(d, k) {
                return Err((k, d.again(&place_of(items[j].1)).into()));
            }
        }
        kinds.push(kind);
        roles.push(role);
        starts.push(start);
        params.push(own_params);
    }
    let (mut functions, mut globals, mut inline) = (FastMap::<Full, usize>::default(), FastMap::<Full, usize>::default(), FastMap::<Full, usize>::default());
    for (k, d) in kinds.iter().enumerate() {
        match d {
            Defines::Function(f) => {
                functions.insert(*f, k);
            }
            Defines::Global(f) => {
                globals.insert(*f, k);
            }
            // A @junction or @convert def is under no name a program writes.
            Defines::Inline(_) if roles[k] => {}
            Defines::Inline(f) => {
                inline.insert(*f, k);
            }
            _ => {}
        }
    }
    let all: Vec<Full> = functions.keys().chain(globals.keys()).chain(inline.keys()).copied().collect();
    let imported = || (0..n).filter(|j| kinds[*j] == Defines::Import).filter_map(|j| import_of(items[j].1).ok()).filter(|(_, qualified)| !qualified).map(|(m, _)| m);
    let operators = all.iter().any(|f| super::lexer::is_operator_name(&f.name));
    let names = DefinedNames::of(own, all, &unread, imported);
    let defined = |w: &str| names.get(w);
    // A function of another module has its signature, which a definition here keeps, from that module.
    let known = |f: &Full| f.module != own || defs.get_full(*f).is_some();
    // Whether the name `n` in a pattern of the item `k` is a tag (`Space::pattern_tag`).
    let tag = |k: usize, n: Sym| {
        let opened = || (0..k).filter(|j| kinds[*j] == Defines::Import).filter_map(|j| import_of(items[j].1).ok()).filter(|(_, qualified)| !qualified);
        let has = |m: Sym| match super::names::with(|s| s.is_loaded(m)) {
            true => super::names::with(|s| s.tags.contains_key(&Full::new(m, n))),
            false => text(m).is_some_and(|t| items_of(&t).unwrap_or_default().into_iter().any(|(_, i)| matches!(item_word(i), Some(ItemWord::Type)) && has_tag(i, n))),
        };
        !defined(&n).is_empty() && (super::names::with(|s| s.pattern_tag(n)).is_ok_and(|t| t.is_some()) || opened().any(|(m, _)| has(m)))
    };
    let mentions: Vec<Vec<Full>> = (0..n)
        .map(|k| {
            // An implementation whose methods are all `extern` uses nothing a body would.
            let toks = lexed[k].as_deref().unwrap_or(&[]);
            if kinds[k] == Defines::Impl && !toks.iter().any(|t| matches!(t.tok, Tok::Name("def"))) {
                return Vec::new();
            }
            let body = &toks[starts[k].min(toks.len())..];
            let many: FastMap<&str, ()> = params[k].iter().filter(|_| params[k].len() > 8).map(|p| (p.as_str(), ())).collect();
            let local = |m: &str| match params[k].len() > 8 {
                true => many.contains_key(m),
                false => params[k].iter().any(|p| *p == m),
            };
            let mut ns: Vec<Full> = match kinds[k] {
                Defines::Global(f) => vec![f],
                _ => Vec::new(),
            };
            let mut prefixed = String::new();
            for t in body {
                match &t.tok {
                    Tok::Name(m) if !local(m) => ns.extend(defined(m).iter()),
                    Tok::Sym(m, _) if operators => {
                        ns.extend(defined(m).iter());
                        prefixed.clear();
                        prefixed.push_str(m);
                        prefixed.push(super::lexer::PREFIX_MARK);
                        ns.extend(defined(&prefixed).iter());
                    }
                    _ => {}
                }
            }
            let binds = kinds[k] == Defines::Impl || body.iter().any(|t| matches!(t.tok, Tok::Name("case") | Tok::Colon));
            let reads = matches!(kinds[k], Defines::Function(_) | Defines::Inline(_) | Defines::Impl | Defines::Global(_)) || item_word(items[k].1).is_none();
            if binds && reads && !ns.is_empty()
                && let Some(used) = used_in(items[k].1, toks, &|n| tag(k, n), defined)
            {
                ns.retain(|m| used.contains_key(m) || super::lexer::is_operator_name(&m.name) || kinds[k] == Defines::Global(*m));
            }
            ns.sort_unstable_by(|a, b| (a.module.as_str(), a.name.as_str()).cmp(&(b.module.as_str(), b.name.as_str())));
            ns.dedup();
            ns
        })
        .collect();
    let mut inlines = FastMap::<Full, ()>::default();
    for d in &kinds {
        if let Defines::Inline(f) = d {
            inlines.insert(*f, ());
        }
    }
    let mut mentioned = FastMap::<Full, Vec<usize>>::default();
    for (j, ms) in mentions.iter().enumerate() {
        for m in ms.iter().filter(|m| inlines.contains_key(*m)) {
            mentioned.entry(*m).or_default().push(j);
        }
    }
    let mut deps = Lists::with_capacity(n, 2 * n);
    let others = kinds.iter().position(|k| !matches!(k, Defines::Type | Defines::Import)).unwrap_or(n);
    let changes = |k: &usize| kinds[*k] == Defines::Import && import_of(items[*k].1).is_ok_and(|(m, qualified)| !qualified || core().contains(&m));
    let late: Vec<usize> = (others..n).filter(changes).collect();
    let ordered = roles.contains(&true) || !late.is_empty();
    let mut chain: Vec<Option<usize>> = if ordered { vec![None; n] } else { Vec::new() };
    let mut last: Option<usize> = None;
    let mut import: Option<usize> = None;
    // Each type item uses the one before it, so using the last uses them all, which leaves the
    // order the same.
    let mut last_type: Option<usize> = None;
    for k in 0..n {
        let body = matches!(kinds[k], Defines::Function(_) | Defines::Inline(_) | Defines::Impl);
        deps.items.extend(last_type);
        if kinds[k] == Defines::Type {
            deps.items.extend(import);
            last_type = Some(k);
            deps.close();
            continue;
        }
        match body {
            true => deps.items.extend(import),
            false => {
                let before = last.replace(k);
                match ordered {
                    true => chain[k] = before,
                    false => deps.items.extend(before),
                }
            }
        }
        match &kinds[k] {
            Defines::Import => import = Some(k),
            Defines::Inline(f) if !roles[k] => deps.items.extend(mentioned.get(f).into_iter().flatten().filter(|j| **j < k)),
            _ => {}
        }
        for m in &mentions[k] {
            if let Some(&j) = functions.get(m)
                && !known(m)
                && (j != k || matches!(kinds[k], Defines::Function(_)))
            {
                deps.push(j);
            }
            match inline.get(m) {
                Some(&j) if j < k => deps.push(j),
                Some(_) if body && !known(m) => {
                    let what = match matches!(&kinds[k], Defines::Inline(f) if f == m) {
                        true => "it cannot call itself: define it without @inline",
                        false => {
                            "it is used only after its definition: define it before this item, or \
                             without @inline"
                        }
                    };
                    let e = format!("{} is @inline, a macro put in place where it is written", m.name);
                    let toks = lexed[k].as_deref().unwrap_or(&[]);
                    let used = toks[starts[k].min(toks.len())..].iter().find_map(|t| match t.tok {
                        Tok::Name(w) | Tok::Sym(w, _) if defined(w).contains(m) => Some(written(w)),
                        _ => None,
                    });
                    return Err((k, CheckError::about(used.as_ref(), format!("{e}, so {what}"))));
                }
                _ => {}
            }
            if body && m.module == own && let Some(&j) = globals.get(m) {
                deps.push(j);
            }
        }
        deps.close();
    }
    let new = kinds.iter().zip(&roles).filter_map(|(d, role)| match d {
        Defines::Function(f) | Defines::Inline(f) if f.module == own => {
            let earlier = if *role { defs.get_role(*f) } else { defs.get_full(*f) };
            earlier.is_none().then_some(*f)
        }
        _ => None,
    });
    let new = new.collect();
    let roles: Vec<usize> = (0..n).filter(|k| roles[*k]).collect();
    let mut uses = Uses { own, kinds, starts, mentions, globals, deps, chain, alone: Vec::new(), roles, late, new };
    uses.alone = uses.needing_none();
    Ok(uses)
}

/// What the items of a source text define and use (`order`).
struct Uses {
    own: Sym,
    kinds: Vec<Defines>,
    /// Where each item's body starts.
    starts: Vec<usize>,
    mentions: Vec<Vec<Full>>,
    globals: FastMap<Full, usize>,
    /// The items each item uses, those of `chain` apart where there are `roles` or `late` imports.
    deps: Lists,
    /// The item before each of those that keep their order: statements, definitions of variables and imports;
    /// empty where there are no `roles` and no `late` imports.
    chain: Vec<Option<usize>>,
    /// The `@junction` and `@convert` definitions, in order.
    roles: Vec<usize>,
    /// Those of them that need nothing but types and the imports the text starts with.
    alone: Vec<usize>,
    /// The imports that open or close a module and stand below another item than an import or a declaration of
    /// types, operators or literals: they may bring `@junction`s and `@convert`s or take them away.
    late: Vec<usize>,
    /// The full names of the functions the items define anew, in the order of the items, which take their
    /// places in the program in that order.
    new: Vec<Full>,
}

/// The order the items of a source text are read in (`Uses::plan`).
struct Order {
    /// The items, each after those it uses.
    groups: Lists,
    /// For each group whether it is `def` items that call each other (through `@inline` ones too), which are
    /// read together.
    together: Vec<bool>,
    /// The items each item uses.
    deps: Lists,
    /// The items each item is read after; empty where `Uses::chain` is.
    after: Lists,
    /// The definitions of variables that may be read ahead of the statements before them; empty as `after` is.
    early: Vec<bool>,
    /// For each item the last statement above it; empty as `after` is.
    said: Vec<Option<usize>>,
    /// For each item the first `@junction` or `@convert` that needs it; empty as `after` is.
    by: Vec<Option<usize>>,
}

/// The walk that tells which items a `@junction` or a `@convert` needs (`Uses::plan`).
struct Needs<'a, 't> {
    uses: &'a Uses,
    items: &'a [(usize, &'a str)],
    lexed: &'a [Lexed<'t>],
    waits: &'a FastMap<usize, ()>,
    /// For each item the first `@junction` or `@convert` that needs it, else the first of the `late` imports.
    by: Vec<Option<usize>>,
    early: Vec<bool>,
    /// The imports, in order, made with `bound`.
    imports: std::cell::OnceCell<Vec<usize>>,
    /// The first item that binds each local variable of the top level, made at the first question.
    bound: std::cell::OnceCell<FastMap<Sym, usize>>,
}

impl Uses {
    /// Whether the item `k` is read in the order of the text: a statement, a definition of a variable or an import.
    fn in_order(&self, k: usize) -> bool {
        !matches!(self.kinds[k], Defines::Type | Defines::Function(_) | Defines::Inline(_) | Defines::Impl)
    }

    /// Whether an item may be read before a `@junction` or a `@convert` that counts for it.
    fn reads_early(&self) -> bool {
        self.alone.len() < self.roles.len() || !self.late.is_empty()
    }

    /// Whether the body of `j` uses the item `k`, itself or through functions and global variables.
    fn needs(&self, j: usize, k: usize) -> bool {
        let mut seen = vec![false; self.kinds.len()];
        let mut left = vec![j];
        while let Some(i) = left.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            if i == k {
                return true;
            }
            left.extend(self.deps.get(i));
            if let Defines::Global(_) = self.kinds[i] {
                left.extend(self.mentions[i].iter().filter_map(|m| self.globals.get(m)));
            }
        }
        false
    }

    /// The `@junction` and `@convert` items that `alone` holds.
    fn needing_none(&self) -> Vec<usize> {
        if self.roles.is_empty() {
            return Vec::new();
        }
        let mut clear: Vec<bool> = Vec::with_capacity(self.kinds.len());
        for k in 0..self.kinds.len() {
            let uses = self.deps.get(k).iter().copied().chain(self.chain[k]).all(|j| clear.get(j) == Some(&true));
            clear.push(uses && (matches!(self.kinds[k], Defines::Type | Defines::Import) || self.roles.binary_search(&k).is_ok()));
        }
        self.roles.iter().copied().filter(|k| clear[*k]).collect()
    }

    /// The order of the items: each after the items it uses, and after every `@junction` and `@convert`, which no
    /// name in it tells that it takes, also from an import, which is after the statements above it. These are read first, those of `alone` before the others, else in the order
    /// of the text. What one of them needs, itself or through others, comes before it, and so after only those read
    /// before the first that needs it. The definition of a variable that one of them needs waits, of the statements
    /// above it, only for those that bind a local variable it uses, but for one of `waits`. An error for one of the
    /// items that use each other where they are no functions.
    fn plan(&mut self, items: &[(usize, &str)], lexed: &[Lexed<'_>], waits: &FastMap<usize, ()>) -> Result<Order, (usize, CheckError)> {
        let n = self.kinds.len();
        let (deps, groups, early, after, by) = if self.chain.is_empty() {
            let deps = std::mem::replace(&mut self.deps, Lists::with_capacity(0, 0));
            let groups = components(&deps);
            (deps, groups, Vec::new(), Lists::with_capacity(0, 0), Vec::new())
        } else {
            let mut deps = Lists::with_capacity(n, self.deps.items.len() + 2 * n);
            let mut needs = Needs { uses: self, items, lexed, waits, by: vec![None; n], early: vec![false; n], imports: Default::default(), bound: Default::default() };
            self.roles.iter().for_each(|r| needs.walk(*r, true));
            let by_role = needs.by.clone();
            self.late.iter().for_each(|i| needs.walk(*i, false));
            let mut all = Lists::with_capacity(n, self.deps.items.len() + 4 * n);
            let others: Vec<usize> = self.roles.iter().copied().filter(|r| self.alone.binary_search(r).is_err()).collect();
            for k in 0..n {
                let from = deps.items.len();
                needs.of(k, &mut |j| deps.push(j));
                all.items.extend_from_slice(&deps.items[from..]);
                if !matches!(self.kinds[k], Defines::Type | Defines::Import) {
                    let last = |all: &[usize], k: usize| all[..all.partition_point(|r| *r < k)].last().copied();
                    if self.alone.binary_search(&k).is_ok() {
                        all.items.extend(last(&self.alone, k));
                    } else {
                        let role = self.roles.binary_search(&k).is_ok();
                        all.items.extend(last(&others, if role { k } else { by_role[k].unwrap_or(n) }));
                        all.items.extend(self.alone.last());
                        if !role && by_role[k].is_none() {
                            all.items.extend(last(&self.late, needs.by[k].unwrap_or(n)));
                        }
                    }
                }
                deps.close();
                all.close();
            }
            (deps, components(&all), needs.early, all, by_role)
        };
        let mut said = Vec::with_capacity(early.len());
        for k in 1..=early.len() {
            let above = said.last().copied().flatten();
            said.push(if k > 1 && self.kinds[k - 2] == Defines::Other { Some(k - 2) } else { above });
        }
        let mut together = Vec::with_capacity(groups.len());
        for g in 0..groups.len() {
            let c = groups.get(g);
            let both = c.len() > 1 || deps.get(c[0]).contains(&c[0]);
            if both && let Some(&k) = c.iter().find(|k| !matches!(self.kinds[**k], Defines::Function(_) | Defines::Inline(_))) {
                let other = c.iter().find(|j| **j != k).copied().unwrap_or(k);
                return Err((k, format!("this item uses the item at {}, which uses it: only functions (def without @inline) may use each other", place_of(items[other].1)).into()));
            }
            together.push(both);
        }
        Ok(Order { groups, together, deps, after, early, said, by })
    }
}

impl Needs<'_, '_> {
    /// Notes the items that the `@junction` or `@convert` `role`, else the import, needs and those above it do not.
    fn walk(&mut self, role: usize, ahead: bool) {
        let mut left = Vec::new();
        self.of(role, &mut |j| left.push(j));
        while let Some(k) = left.pop() {
            if self.by[k].is_some() || k == role {
                continue;
            }
            self.early[k] = ahead && self.ahead(k);
            let mut at = self.uses.chain[k].filter(|_| !self.early[k]);
            while let Some(j) = at {
                if self.by[j].is_none() {
                    self.early[j] = ahead && self.ahead(j);
                }
                at = self.uses.chain[j].filter(|_| self.early[j]);
            }
            self.by[k] = Some(role);
            self.of(k, &mut |j| left.push(j));
        }
    }

    /// Whether `k`, which a `@junction` or a `@convert` needs, waits for no statement by their order alone.
    fn ahead(&self, k: usize) -> bool {
        matches!(self.uses.kinds[k], Defines::Global(name) if name.module == self.uses.own) && !self.waits.contains_key(&k)
    }

    /// The first statement that binds the local variable `n` of the top level.
    fn binder(&self, n: Sym) -> Option<usize> {
        let bound = self.bound.get_or_init(|| {
            let mut out = FastMap::default();
            for (j, (_, item)) in self.items.iter().enumerate().filter(|(j, _)| self.uses.kinds[*j] == Defines::Other) {
                if let Ok(toks) = &self.lexed[j]
                    && let Ok(p) = super::reader::statement(toks, item)
                {
                    let mut names = crate::hash::ListSet::default();
                    p.assigned(&mut names);
                    names.iter().for_each(|m| _ = out.entry(*m).or_insert(j));
                }
            }
            out
        });
        bound.get(&n).copied()
    }

    /// `f` on each item that `k` uses.
    fn of(&self, k: usize, f: &mut dyn FnMut(usize)) {
        self.uses.deps.get(k).iter().for_each(|j| f(*j));
        let Defines::Global(name) = self.uses.kinds[k] else { return self.in_the_way(k, f) };
        if !self.early[k] {
            return self.in_the_way(k, f);
        }
        let mut above = |j: Option<usize>| j.filter(|j| *j < k).into_iter().for_each(&mut *f);
        self.uses.mentions[k].iter().for_each(|m| above(self.uses.globals.get(m).copied()));
        let toks = self.lexed[k].as_deref().unwrap_or(&[]);
        let names = toks[self.uses.starts[k].min(toks.len())..].iter().filter_map(|t| if let Tok::Name(m) = t.tok { Sym::find(m) } else { None });
        names.chain([name.name]).for_each(|m| above(self.binder(m)));
        let imports = self.imports.get_or_init(|| (0..self.uses.kinds.len()).filter(|j| self.uses.kinds[*j] == Defines::Import).collect());
        above(imports[..imports.partition_point(|j| *j < k)].last().copied());
    }

    /// `f` on the item that `k` is read after by the order of the text alone, and on those read ahead of it.
    fn in_the_way(&self, k: usize, f: &mut dyn FnMut(usize)) {
        let mut at = self.uses.chain[k];
        while let Some(j) = at {
            f(j);
            at = self.uses.chain[j].filter(|_| self.early[j]);
        }
    }
}

/// The items of a source text, what they use and the order they are read in.
struct Ordered<'a> {
    items: &'a [(usize, &'a str)],
    uses: &'a Uses,
    order: &'a Order,
    /// Whether each is read so far; empty where `Order::early` is.
    read: &'a [bool],
    text_at: usize,
}

impl Ordered<'_> {
    /// The first definition of a global variable below the item `k` that the body of the item `j` uses, itself or
    /// through the functions it calls, else the first import there that one of them stands below.
    fn needed_below(&self, j: usize, k: usize) -> Option<usize> {
        let mut seen = vec![false; self.items.len()];
        let (mut left, mut found) = (vec![j], None);
        while let Some(i) = left.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            match self.uses.kinds[i] {
                Defines::Function(_) | Defines::Inline(_) | Defines::Impl => left.extend(self.order.deps.get(i)),
                Defines::Global(_) | Defines::Import if i > k => {
                    let at = (self.uses.kinds[i] == Defines::Import, i);
                    found = Some(found.map_or(at, |f: (bool, usize)| f.min(at)));
                }
                _ => {}
            }
        }
        found.map(|(_, i)| i)
    }

    /// Why the `@junction` or `@convert` item `j` is read after the item `k`, as what follows `which` and tells what
    /// to change.
    fn why_after(&self, j: usize, k: usize) -> String {
        if self.uses.needs(j, k) {
            return "uses this item: write the call of a function there instead".into();
        }
        if let Some(below) = self.needed_below(j, k).filter(|_| self.reached(j)[k]) {
            return match top_assignment(self.items[below].1) {
                Some(a) => format!("uses {0} before it is defined: define {0} before this item", a.name),
                None => {
                    let what = if j > below { "is defined" } else { "uses what is defined" };
                    format!("{what} below the import at {}: write that import before this item", place_of(self.items[below].1))
                }
            };
        }
        match self.order.by.get(k).copied().flatten().filter(|r| *r != j).and_then(|r| role_head(self.items[r].1)) {
            Some(first) => format!("is read after {first}, which uses this item: define it above {first}"),
            None => "is read after this item".into(),
        }
    }

    /// The error of the group `g`, whose item `k` gave `e`, where a `@junction` or `@convert` that is read later,
    /// or an import below it, would mend the place of `e`; `start` is the program before the text.
    fn explain(&self, g: usize, k: usize, e: &CheckError, start: Start) -> Option<CheckError> {
        let within = |k: &usize| {
            let item = written(self.items[*k].1);
            let (_, from, to) = item.parts();
            e.place().is_some_and(|at| (from..to).contains(&at.parts().1))
        };
        let k = self.order.groups.get(g).iter().copied().find(within).unwrap_or(k);
        if matches!(item_word(self.items[k].1), Some(ItemWord::Import)) {
            return None;
        }
        let mut read = vec![0; self.items.len()];
        (0..self.order.groups.len()).for_each(|g| self.order.groups.get(g).iter().for_each(|k| read[*k] = g));
        let is_role = |j: usize| self.uses.roles.binary_search(&j).is_ok();
        let roles = self.uses.roles.iter().copied().filter(|j| read[*j] > g && !self.uses.needs(*j, k));
        let imports = self.uses.late.iter().copied().filter(|j| *j >= k && read[*j] > g);
        let mut needed: Vec<(usize, Vec<bool>)> = roles.chain(imports).map(|j| (j, self.reached(j))).collect();
        let mends = |with: &[(usize, Vec<bool>)]| !with.is_empty() && {
            let (mut passes, mut defs, mut lets, globals) = start.clone();
            let left_out = |k: usize| read[k] > g && (is_role(k) || self.uses.kinds[k] == Defines::Import);
            let included = |k: &usize| !left_out(*k) || with.iter().any(|(_, needs)| needs[*k]);
            let read = || passes.read_last(self, g, &included, &mut defs, &mut lets);
            match parsing(&mut globals.unwrap_or_default(), read) {
                Ok(()) => true,
                Err((_, again)) => again.place() != e.place(),
            }
        };
        if !mends(&needed) {
            return None;
        }
        for j in (0..needed.len()).rev() {
            let one = needed.remove(j);
            if !mends(&needed) {
                needed.insert(j, one);
            }
        }
        let j = needed.first()?.0;
        let what = match item_word(self.items[k].1) {
            Some(_) => e.message().split_once(": ")?.0.to_string(),
            None => shown(self.items[k].1),
        };
        Some(CheckError::about(e.place(), match role_head(self.items[j].1) {
            Some(role) => format!("{what} takes {role}, which {}", self.why_after(j, k)),
            None => format!("{what} takes a @junction or a @convert of the import at {}: write that import before this item", place_of(self.items[j].1)),
        }))
    }

    /// The items that `j` is read after through what it uses, and `j`.
    fn reached(&self, j: usize) -> Vec<bool> {
        let mut seen = vec![false; self.items.len()];
        let mut left = vec![j];
        while let Some(i) = left.pop() {
            if !std::mem::replace(&mut seen[i], true) {
                left.extend(self.order.deps.get(i));
            }
        }
        seen
    }
}

/// `@junction NAME` or `@convert NAME` of the item `item` that defines one.
fn role_head(item: &str) -> Option<String> {
    let toks = lex(item).ok()?;
    let (head, _) = super::reader::head_at(&toks, item)?;
    Some(format!("{} {}", head.role?.attr(), head.name))
}

/// What reading a source text starts from: the program, its names, the rest of the parse and the globals.
type Start = (Compiled, Defs, Lets, Option<Parsed>);

/// The code of an item read (`EarlyItems`).
enum Code {
    Def(Full),
    /// The methods of an `impl`.
    Impl(std::sync::Arc<crate::types::traits::ImplDef>),
    /// The steps of a statement or the definition of a variable.
    Steps(Vec<std::sync::Arc<Pipe>>),
}

/// What tells whether a declaration or an import may be read before an item above it (`names::Below`).
#[derive(Default)]
struct BelowUnread {
    /// How many items are read, and the place past the last of them.
    read: usize,
    end: usize,
    now: bool,
}

impl BelowUnread {
    /// Before the items `group` are read.
    fn next(&mut self, uses: &Uses, group: &[usize]) {
        let k = group[0];
        let now = (self.read != k || self.end > k) && matches!(uses.kinds[k], Defines::Type | Defines::Import);
        if std::mem::replace(&mut self.now, now) != now {
            super::names::parsed_mut(|p| p.space.below_unread = now);
        }
    }

    fn read(&mut self, group: &[usize]) {
        self.read += group.len();
        self.end = self.end.max(group[group.len() - 1] + 1);
    }
}

/// The items read while a `@junction` or a `@convert` of the text, or an import that may bring some, was not.
struct EarlyItems {
    /// How many `@junction` and `@convert` items, and imports below other items, are not read.
    roles: usize,
    imports: usize,
    items: Vec<(usize, Code, bool)>,
    /// How many `@junction` and `@convert` definitions counted for the text before the import read.
    known: usize,
    /// The imports that brought some or took some away, with how many of `items` are before each.
    brought: Vec<(usize, usize)>,
}

impl EarlyItems {
    fn of(uses: &Uses) -> EarlyItems {
        EarlyItems { roles: uses.roles.len(), imports: uses.late.len(), items: Vec::new(), known: 0, brought: Vec::new() }
    }

    /// Before the items `group` are read.
    fn next(&mut self, uses: &Uses, group: &[usize], defs: &Defs) {
        if self.imports > 0 && uses.kinds[group[0]] == Defines::Import {
            self.known = crate::sema::roles::counting(defs.roles());
        }
    }

    /// After the items `group` were read, `steps` the steps they gave.
    fn read(&mut self, o: &Ordered<'_>, group: &[usize], steps: &[Top], defs: &Defs, lets: &Lets) {
        if self.roles == 0 && self.imports == 0 {
            return;
        }
        for &k in group {
            if o.uses.roles.binary_search(&k).is_ok() {
                self.roles -= 1;
                continue;
            }
            if o.uses.kinds[k] == Defines::Import {
                if crate::sema::roles::counting(defs.roles()) != self.known && !self.items.is_empty() {
                    self.brought.push((k, self.items.len()));
                }
                self.imports -= usize::from(o.uses.late.binary_search(&k).is_ok());
                continue;
            }
            let code = match &o.uses.kinds[k] {
                Defines::Function(f) | Defines::Inline(f) => Code::Def(*f),
                Defines::Impl => match lets.impls.last() {
                    Some(i) => Code::Impl(i.clone()),
                    None => continue,
                },
                Defines::Type | Defines::Import => continue,
                Defines::Global(_) | Defines::Other => {
                    let at = o.items[k].1.as_ptr() as usize - READING.with_borrow(|r| r.as_ref().map_or(0, |t| t.as_ptr() as usize));
                    let held = lets.ahead.held.get(&k).map(|(t, ..)| t);
                    Code::Steps(steps.iter().filter(|t| t.at.as_ref().is_some_and(|w| w.parts().1 == at)).chain(held).map(|t| t.pipe.clone()).collect())
                }
            };
            self.items.push((k, code, self.roles > 0));
        }
    }

    /// Those that all the `@junction`s and `@convert`s may fit otherwise.
    fn unseen(self, items: &[(usize, &str)], uses: Uses, order: Order) -> Option<Unseen> {
        let until = self.brought.last().map_or(0, |(_, n)| *n);
        let early: Vec<(usize, Code)> = self.items.into_iter().enumerate().filter(|(i, (.., role))| *role || *i < until).map(|(_, (k, code, _))| (k, code)).collect();
        (!early.is_empty()).then(|| Unseen(std::sync::Arc::new(UnseenBy { uses, order, texts: items.iter().map(|(_, s)| written(s)).collect(), early, brought: self.brought.into_iter().map(|(k, _)| k).collect() })))
    }
}

/// What is to be checked once a source text is read: its items that were read before some `@junction` or `@convert` that counts for the text:
/// each must take what it would with them all.
#[derive(Clone)]
pub(crate) struct Unseen(std::sync::Arc<UnseenBy>);

struct UnseenBy {
    uses: Uses,
    order: Order,
    texts: Vec<Written>,
    early: Vec<(usize, Code)>,
    /// The imports that brought some or took some away.
    brought: Vec<usize>,
}

impl PartialEq for Unseen {
    fn eq(&self, _: &Unseen) -> bool {
        true
    }
}

impl std::fmt::Debug for Unseen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Unseen")
    }
}

impl Compiled {
    /// The error `e` of checking the steps again with every `@junction` and `@convert`, told as what it is of the
    /// definition of a variable, which was right without those it was read before.
    pub(crate) fn unseen_error(&self, e: CheckError) -> CheckError {
        let at = e.place().map(|w| (w.parts().0.as_ptr(), w.parts().1));
        let within = |w: &Written| at.is_some_and(|(text, at)| text == w.parts().0.as_ptr() && (w.parts().1..w.parts().2).contains(&at));
        let found = self.unseen.iter().find_map(|Unseen(u)| u.early.iter().find(|(k, _)| matches!(u.uses.kinds[*k], Defines::Global(_)) && within(&u.texts[*k])).map(|(k, _)| u.read_before(*k)));
        found.map_or(e.clone(), |why| CheckError::about(e.place(), why))
    }

    /// An item that takes another `@junction` or `@convert` than it would if it were read after them all
    /// (`Unseen`).
    pub(crate) fn check_unseen(&self) -> Result<(), CheckError> {
        use crate::sema::core::choices;
        if self.unseen.is_empty() {
            return Ok(());
        }
        let steps = choices::Steps::new(self);
        let defs: FastMap<Full, &std::sync::Arc<Def>> = self.defs.iter().filter(|d| d.role.is_none()).map(|d| (d.full(), d)).collect();
        for Unseen(u) in &self.unseen {
            let roles = crate::sema::roles::applying(&self.defs, u.uses.own);
            let inlines = crate::sema::core::Inlines::default();
            for (k, code) in &u.early {
                let of = |d: &std::sync::Arc<Def>| choices::of_def(&self.defs, d, &roles, &inlines);
                let found = match code {
                    Code::Def(f) => defs.get(f).copied().map(of),
                    Code::Impl(i) => i.methods().iter().filter_map(|m| if let crate::types::traits::Method::Def { def, .. } = m { Some(of(def)) } else { None }).find(|r| !matches!(r, Ok(None))),
                    Code::Steps(ps) => ps.iter().map(|p| steps.find(p, u.uses.own, &roles, &inlines)).find(|r| !matches!(r, Ok(None))),
                };
                if let Some(other) = found.transpose()?.flatten() {
                    return Err(u.error(*k, other));
                }
            }
        }
        Ok(())
    }
}

impl UnseenBy {
    /// `f` on the items, the text they are of read.
    fn with<R>(&self, f: impl FnOnce(&Ordered<'_>) -> R) -> R {
        let items: Vec<(usize, &str)> = self.texts.iter().map(|w| (0, w.as_str())).collect();
        let _reading = self.texts.first().map(|w| Reading::of(&w.text));
        f(&Ordered { items: &items, uses: &self.uses, order: &self.order, read: &[], text_at: 0 })
    }

    /// The import that brought `@junction`s or `@convert`s, or took them away, which the item `k` was read before.
    fn import_after(&self, k: usize) -> Option<usize> {
        self.brought.iter().copied().find(|j| *j > k).or(self.brought.last().copied())
    }

    /// The item `k` told as read before the first `@junction` or `@convert` read after it.
    fn read_before(&self, k: usize) -> String {
        self.with(|o| {
            let groups = &self.order.groups;
            let read = (0..groups.len()).flat_map(|g| groups.get(g)).skip_while(|i| **i != k);
            let role = read.copied().find(|i| self.uses.roles.binary_search(i).is_ok());
            let item = shown(o.items[k].1);
            match role.and_then(|j| Some((role_head(o.items[j].1)?, j))) {
                Some((role, j)) => format!("{item} is read before {role}, which {}", o.why_after(j, k)),
                None => {
                    let at = self.import_after(k).map_or_else(String::new, |j| place_of(o.items[j].1));
                    let does = self.import_after(k).and_then(|j| import_of(o.items[j].1).ok()).filter(|(_, qualified)| *qualified);
                    let does = does.map_or("brings a @junction or a @convert".into(), |(m, _)| format!("closes {m}"));
                    format!("{item} is read before the import at {at}, which {does}: write that import before this item")
                }
            }
        })
    }

    fn error(&self, k: usize, other: crate::sema::core::choices::Other) -> CheckError {
        self.with(|o| self.error_of(o, k, other))
    }

    fn error_of(&self, o: &Ordered<'_>, k: usize, other: crate::sema::core::choices::Other) -> CheckError {
        let items = o.items;
        let is = |j: &usize| matches!(self.uses.kinds[*j], Defines::Inline(f) if other.fits.contains(&f));
        let item = items[k].1;
        let what = match item_word(item) {
            Some(ItemWord::Def) => lex(item).ok().and_then(|toks| super::reader::definition(&toks, item).ok().map(|i| crate::sema::defs::shown_def(&i.head))),
            Some(_) => None,
            None => Some(shown(item)),
        };
        let what = what.unwrap_or_else(|| shown(item.lines().next().unwrap_or(item)));
        let role = |n: &str| format!("{} {n}", other.role.attr());
        let taken = role(&super::names::shown_defined(other.taken.module, other.taken.name));
        let closes = |j: &usize| import_of(items[*j].1).is_ok_and(|(m, qualified)| qualified && m == other.taken.module);
        if let Some(j) = self.brought.iter().copied().find(closes) {
            let at = place_of(items[j].1);
            return CheckError::about(other.at.as_ref(), format!("{what} takes {taken}, and the import at {at} closes {}: write that import before this item", other.taken.module)).at(Some(&self.texts[k]));
        }
        let (which, why) = match self.uses.roles.iter().copied().find(is) {
            Some(j) => (role_head(items[j].1).unwrap_or_default(), o.why_after(j, k)),
            None => {
                let at = self.import_after(k).map_or_else(String::new, |j| place_of(items[j].1));
                (role(&other.fits.last().map(|f| super::names::shown_defined(f.module, f.name)).unwrap_or_default()), format!("comes with the import at {at}: write that import before this item"))
            }
        };
        CheckError::about(other.at.as_ref(), format!("{what} takes {taken} where {which} fits too, which {why}")).at(Some(&self.texts[k]))
    }
}

/// Lists of numbers kept one after another in one list, so that making one allocates nothing:
/// list `k` is `items[starts[k]..starts[k + 1]]`.
pub(crate) struct Lists {
    items: Vec<usize>,
    starts: Vec<usize>,
}

impl Lists {
    pub(crate) fn with_capacity(lists: usize, items: usize) -> Lists {
        let mut starts = Vec::with_capacity(lists + 1);
        starts.push(0);
        Lists { items: Vec::with_capacity(items), starts }
    }

    /// Adds `x` to the list being made.
    pub(crate) fn push(&mut self, x: usize) {
        self.items.push(x);
    }

    /// Ends the list being made.
    pub(crate) fn close(&mut self) {
        self.starts.push(self.items.len());
    }

    pub(crate) fn len(&self) -> usize {
        self.starts.len() - 1
    }

    pub(crate) fn get(&self, k: usize) -> &[usize] {
        &self.items[self.starts[k]..self.starts[k + 1]]
    }
}

#[cfg(test)]
thread_local! {
    /// How many uses of one item by another the orders made so far went by.
    pub(crate) static ORDERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The strongly connected components of the graph whose node `k` uses the nodes `deps.get(k)`,
/// each sorted, in an order where a component comes after those it uses and else by its
/// first node.
pub(crate) fn components(deps: &Lists) -> Lists {
    #[cfg(test)]
    ORDERED.set(ORDERED.get() + deps.items.len());
    struct Tarjan<'d> {
        deps: &'d Lists,
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        comp: Vec<usize>,
        comps: Lists,
    }
    impl Tarjan<'_> {
        fn visit(&mut self, v: usize) {
            self.index[v] = Some(self.next);
            self.low[v] = self.next;
            self.next += 1;
            self.stack.push(v);
            self.on[v] = true;
            for &w in self.deps.get(v) {
                match self.index[w] {
                    None => {
                        crate::interp::eval::deep(|| self.visit(w));
                        self.low[v] = self.low[v].min(self.low[w]);
                    }
                    Some(i) if self.on[w] => self.low[v] = self.low[v].min(i),
                    Some(_) => {}
                }
            }
            if Some(self.low[v]) == self.index[v] {
                let (c, from) = (self.comps.len(), self.comps.items.len());
                while let Some(w) = self.stack.pop() {
                    self.on[w] = false;
                    self.comp[w] = c;
                    self.comps.push(w);
                    if w == v {
                        break;
                    }
                }
                self.comps.items[from..].sort_unstable();
                self.comps.close();
            }
        }
    }
    let n = deps.len();
    // Where no node uses a later one, each is a component of its own, in the order of the nodes.
    if (0..n).all(|v| deps.get(v).iter().all(|w| *w <= v)) {
        return Lists { items: (0..n).collect(), starts: (0..=n).collect() };
    }
    let comps = Lists::with_capacity(n, n);
    let mut t = Tarjan { deps, index: vec![None; n], low: vec![0; n], on: vec![false; n], stack: Vec::with_capacity(n), next: 0, comp: vec![0; n], comps };
    for v in 0..n {
        if t.index[v].is_none() {
            t.visit(v);
        }
    }
    let m = t.comps.len();
    let mut waits = vec![0usize; m];
    // Each component that uses another, by the one it uses, as (used, user).
    let mut uses: Vec<(usize, usize)> = Vec::with_capacity(deps.items.len());
    let mut seen: Vec<usize> = Vec::new();
    for v in 0..n {
        seen.clear();
        seen.extend(deps.get(v).iter().map(|w| t.comp[*w]).filter(|c| *c != t.comp[v]));
        seen.sort_unstable();
        seen.dedup();
        waits[t.comp[v]] += seen.len();
        uses.extend(seen.iter().map(|&c| (c, t.comp[v])));
    }
    uses.sort_unstable_by_key(|(c, _)| *c);
    let mut users = Lists::with_capacity(m, uses.len());
    let mut at = 0;
    for c in 0..m {
        while at < uses.len() && uses[at].0 == c {
            users.push(uses[at].1);
            at += 1;
        }
        users.close();
    }
    let mut ready: std::collections::BinaryHeap<std::cmp::Reverse<(usize, usize)>> = (0..m).filter(|c| waits[*c] == 0).map(|c| std::cmp::Reverse((t.comps.get(c)[0], c))).collect();
    let mut out = Lists::with_capacity(m, n);
    while let Some(std::cmp::Reverse((_, c))) = ready.pop() {
        for &u in users.get(c) {
            waits[u] -= 1;
            if waits[u] == 0 {
                ready.push(std::cmp::Reverse((t.comps.get(u)[0], u)));
            }
        }
        for &k in t.comps.get(c) {
            out.push(k);
        }
        out.close();
    }
    out
}

/// What the parse of a program keeps between its items: the `def` names its own text defines
/// and the names used, for the warnings; the local variables the statements of the sequence
/// read bound; the files being imported and those imported.
#[derive(Clone, Default)]
pub(crate) struct Lets {
    pub(crate) defined: Vec<(String, DefKind, Sym)>,
    pub(crate) used: Vec<Sym>,
    /// The warnings of reading the definitions.
    pub(crate) notes: Vec<String>,
    pub(crate) top: TopNames,
    /// The files being imported, innermost last.
    pub(crate) importing: Vec<Importing>,
    pub(crate) imported: Vec<String>,
    /// What each import in a text not registered found: the module, the key of its source, its text.
    pub(crate) texts: Vec<(Sym, String, Text)>,
    /// The directory the paths of imported files are counted from; the current one where none.
    pub(crate) root: Option<std::path::PathBuf>,
    /// The places in the program kept for the functions the source read defines, by full name.
    pub(crate) reserved: FastMap<Full, std::collections::VecDeque<usize>>,
    /// The functions and implementations of the source read whose constraints it settles once
    /// read (`traits::solve`).
    pub(crate) owners: Vec<crate::types::traits::Owner>,
    pub(crate) impls: Vec<std::sync::Arc<crate::types::traits::ImplDef>>,
    /// The text is read again only to tell what an error is about (`Later::explain`).
    pub(crate) trying: bool,
    ahead: Ahead,
}

/// The definitions of variables read ahead of the statements before them (`Order::early`).
#[derive(Clone, Default)]
struct Ahead {
    /// One is read now; whether a statement above it is not read yet.
    reading: Option<bool>,
    /// The items above this one that are read in the order of the text are read.
    next: usize,
    /// It reads the value of those statements, so it is to wait for them.
    waits: bool,
    /// The steps of those read, by item, with whether each defines a new variable (`Compiled::defines`) and its
    /// name, until the items above them are read.
    held: std::collections::BTreeMap<usize, (Top, bool, Full)>,
}

/// A source being imported.
#[derive(Clone)]
pub(crate) struct Importing {
    /// A path, or the name of a source the host registers.
    pub(crate) key: String,
    /// The name its positions are written with (`Text::name`).
    pub(crate) name: std::sync::Arc<str>,
    /// Imported at the start of the program, or the prelude.
    pub(crate) library: bool,
    /// A source the language or the host registers, which may declare `extern` functions.
    pub(crate) registered: bool,
}

impl Lets {
    /// The function `o`, whose constraints the source read settles once read.
    fn owe(&mut self, o: crate::types::traits::Owner) {
        o.wheres.set_pending(true);
        self.owners.push(o);
    }

    /// The place kept for the function `f` (`reserved`), taken.
    fn reserve(&mut self, f: Full) -> Option<usize> {
        self.reserved.get_mut(&f)?.pop_front()
    }

    /// Whether the item read is in a library: an import at the start of the program, or the prelude.
    pub(crate) fn in_library(&self) -> bool {
        self.importing.iter().any(|i| i.library)
    }

    /// Whether the item read is in a source the language or the host registers.
    pub(crate) fn registered(&self) -> bool {
        self.importing.last().is_some_and(|i| i.registered)
    }
}

/// What the `(literal ...)` item `item` binds: its type, which an integer without a suffix has
/// carried by `word` and a float without one by `float`, and the function that converts the
/// others, a `@pure` `extern` with one `@literal` parameter, which gives a value of the string
/// type; for a bracket pair the `extern`s that build its values.
fn literal_binds(item: &super::reader::LiteralItem) -> Result<super::names::Binds, CheckError> {
    use super::lexer::NumForm;
    use super::names::Binds;
    use super::reader::Literals;
    let w = || shown(item.written.as_str());
    // The part `k` after `literal` (`LiteralItem::parts`).
    let about = |k: usize, e: String| CheckError::about(item.parts.get(k), e);
    let ty = |t: Sym| crate::types::Ty::parse_sym_at(t, None, item.parts.get(1)).map_err(|e| e.map(|e| format!("{}: {e}", w())));
    let function = |f: Sym, k: usize| {
        let found = super::names::with(|s| s.resolve(f)).map_err(|e| about(k, format!("{}: {e}", w())))?;
        Ok::<_, CheckError>(found.and_then(|f| Some((f, crate::host::builtins::builtin(f)?))))
    };
    let found = |f: Sym, k: usize| function(f, k)?.ok_or_else(|| about(k, format!("{}: unknown function {f}: the functions of a bracket literal are externs", w())));
    let conv = |f: Sym, k: usize| {
        let (full, b) = function(f, k)?.ok_or_else(|| about(k, format!("{}: unknown function {f}", w())))?;
        match b.sig.converts_literals() {
            true => Ok((full, b.sig.result.clone())),
            false => Err(about(k, format!("{}: {f} converts no literals: a function that does is a @pure extern with one @literal parameter", w()))),
        }
    };
    Ok(match &item.binds {
        Literals::Numbers(n, t) => {
            let t = ty(*t)?;
            let c = match n {
                NumForm::Integer => crate::host::rep::Carrier::Word,
                NumForm::Float => crate::host::rep::Carrier::Float,
            };
            if t.carrier() != Some(c) {
                return Err(about(1, format!("{}: {t} is not carried by {}, as {} literals without a suffix are", w(), c.name(), n.word())));
            }
            Binds::Numbers(*n, t)
        }
        Literals::Suffix(n, s, f) => {
            let (full, t) = conv(*f, 2)?;
            Binds::Suffix(*n, *s, full, t)
        }
        Literals::Strings(t, f) => {
            let (t, (full, r)) = (ty(*t)?, conv(*f, 2)?);
            if r != t {
                return Err(about(2, format!("{}: {f} gives {r}, not {t}", w())));
            }
            Binds::Strings(t, full)
        }
        Literals::Brackets(o, e, p) => {
            let ((empty, eb), (push, pb)) = (found(*e, 1)?, found(*p, 2)?);
            let (es, ps) = (&eb.sig, &pb.sig);
            if !es.params.is_empty() || es.last.is_some() || es.gives_nothing() {
                return Err(about(1, format!("{}: {e} is {es}: it takes no parameters and gives the empty value", w())));
            }
            let all: Vec<&crate::types::Param> = ps.params.iter().chain(&ps.last).collect();
            if !matches!(&all[..], [x, l] if x.rep == crate::types::Rep::One && l.rep == crate::types::Rep::One && l.ty == ps.result && x.ty.variable().is_some_and(|k| crate::sema::ast::holding(&ps.result, &ps.result, k).is_some())) {
                return Err(about(2, format!("{}: {p} is {ps}: it takes an element, of a type variable of the value's type, and a value and gives that value with the element after the others, as (push x:a l:[a]) [a]", w())));
            }
            if es.result != ps.result {
                return Err(about(1, format!("{}: {e} gives {}, where {p} takes and gives {}", w(), es.result, ps.result)));
            }
            Binds::Brackets(*o, empty, push)
        }
    })
}
