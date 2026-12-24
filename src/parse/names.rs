//! Modules and the names in them (`docs/modules.md`): every function and global
//! variable belongs to a module and has the full name `MODULE.NAME`. A name written without a
//! module is looked up in the module of the text being read and the modules it opened; one
//! found in more than one of them is an error. The modules of the parse under way are in
//! `vars::PARSED` beside its variables, so that a snapshot of the parse holds both.

use crate::hash::FastMap;
use super::lexer::NumForm;
use crate::sym::{Full, Sym};
use crate::interp::vars::{PARSED, Parsed};

/// The module of a program the caller gives as a text, not read from a file.
pub const PROGRAM: &str = "program";

/// The name with no text, the module of a name that has none.
pub(crate) fn none() -> Sym {
    Sym::EMPTY
}

/// The modules every program opens: those the installed libraries open, in their order.
pub fn core() -> &'static [Sym] {
    crate::host::registry::installed().opened()
}

/// Whether the text of the module `m` opens what every program opens: a registered source does not.
fn opens_core(m: Sym) -> bool {
    crate::host::registry::installed().source(m).is_none()
}

/// The modules of a parse: the module whose text is read, the modules that text opened, every
/// module read and where from, and which modules define each name that is not built in.
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pub own: Sym,
    pub opened: Vec<Sym>,
    /// Each module read, the key of its source (a file, or a source the host registers) and
    /// how the import wrote it.
    pub loaded: std::sync::Arc<Vec<(Sym, String, String)>>,
    /// Each import: the module whose text writes it, then the module it reads.
    pub reads: Vec<(Sym, Sym)>,
    /// For each name a `def`, `let` or variable defines, the modules it is defined in; shared
    /// by the copies of a parse until one defines more.
    defined: std::sync::Arc<FastMap<Sym, Vec<Sym>>>,
    /// For each alias name, the modules that define it.
    types: std::sync::Arc<FastMap<Sym, Vec<Sym>>>,
    /// The aliases by full name.
    pub(crate) aliases: std::sync::Arc<Aliases>,
    /// The tags by full name.
    pub(crate) tags: std::sync::Arc<FastMap<Full, Tag>>,
    /// The traits by full name.
    pub(crate) traits: std::sync::Arc<FastMap<Full, std::sync::Arc<crate::types::traits::Trait>>>,
    /// The methods of the traits by full name.
    pub(crate) methods: std::sync::Arc<FastMap<Full, crate::host::builtins::BuiltinRef>>,
    pub(crate) impls: std::sync::Arc<crate::types::traits::Impls>,
    /// Each `(infix ...)` and `(prefix ...)` item read, in the order read.
    pub(crate) declared: std::sync::Arc<Vec<Declared>>,
    /// Each `(literal ...)` item read, in the order read.
    pub(crate) literals: std::sync::Arc<Vec<LitBinding>>,
    /// Each import that opened a module: the module whose text writes it, the module, and the
    /// place of the import item (`at`).
    pub(crate) opened_at: Vec<(Sym, Sym, Place)>,
    /// Each `@qualified` import of a module every program opens, which its text then does not open, as `opened_at`.
    pub(crate) closed_at: Vec<(Sym, Sym, Place)>,
    /// The place of the item read, which the declarations before it are seen from; past every
    /// place outside a text read, which sees them all.
    pub(crate) at: Place,
    /// The number the next text read is given.
    pub(crate) next_text: usize,
    /// The variables defined by an item read ahead of some above it, with the place of that item among those
    /// of its text; one past `held_from` is no name.
    pub(crate) held: FastMap<Full, usize>,
    pub(crate) held_from: usize,
    /// None while nothing is hidden so.
    pub(crate) below: Option<Box<Below>>,
    /// Some item above the one read may not be read yet.
    pub(crate) below_unread: bool,
}

/// The types, traits and modules that items read before some above them define or open: none of them is a name
/// to an item above.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Below {
    /// The types and traits, and their tags and methods, with the place of the item that defines each.
    types: FastMap<Full, Place>,
    names: FastMap<Full, Place>,
    /// The modules an import opens, with its place: `Space::opened` is without those below the item read.
    opened: Vec<(Sym, Place)>,
    /// The modules an import closes, with its place: `Space::opened` has those below the item read.
    closed: Vec<(Sym, Place)>,
    /// How many modules were read before an import, with its place and that number after it.
    loaded: Vec<(usize, usize, Place)>,
}

/// A tag: its alias, its place in it, and the place of the item that defines them.
type Tag = (std::sync::Arc<crate::types::sums::Alias>, usize, Place);

/// Where an item stands: the number of its text, in the order the texts started to be read,
/// and its position among the items of that text.
pub(crate) type Place = (usize, usize);

/// How a declared operator groups and binds: `(infix left 5 +)` is `Left` at 5.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Assoc {
    Left,
    Right,
    None,
    Prefix,
}

/// The grouping and level `(infix ...)` or `(prefix ...)` gives an operator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fixity {
    pub(crate) assoc: Assoc,
    pub(crate) level: u8,
}

impl Fixity {
    /// The declaration item that gives it to `sym`.
    pub(crate) fn item(&self, syms: &str) -> String {
        match self.assoc {
            Assoc::Prefix => format!("(prefix {} {syms})", self.level),
            a => format!("(infix {} {} {syms})", format!("{a:?}").to_lowercase(), self.level),
        }
    }
}

/// An operator's declaration: its module, its symbol, how it groups and binds, the place of its
/// item and that item's position among the module's declaration items.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Declared {
    pub(crate) module: Sym,
    pub(crate) sym: Sym,
    pub(crate) fixity: Fixity,
    pub(crate) at: Place,
    pub(crate) item: usize,
}

/// A `(literal ...)` item read: what it binds, as written, its module, the place of its item and
/// that item's position among the module's declaration items.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LitBinding {
    pub(crate) binds: Binds,
    pub(crate) written: super::source::Written,
    pub(crate) module: Sym,
    pub(crate) at: Place,
    pub(crate) item: usize,
}

/// The literals a `(literal ...)` item binds: their type, and for a suffix or a string the full
/// name of the function that converts them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Binds {
    Numbers(NumForm, crate::types::Ty),
    Suffix(NumForm, Sym, Full, crate::types::Ty),
    Strings(crate::types::Ty, Full),
    /// What `[...]` or `{...}`, by its opening delimiter, builds: the empty value, and the function
    /// that puts an element after a value.
    Brackets(u8, Full, Full),
}

/// The kind of literal written: an integer or a float without a suffix, one with this suffix,
/// a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LitKind<'a> {
    Number(NumForm),
    Suffix(NumForm, &'a str),
    Str,
    /// `[...]` or `{...}`, by its opening delimiter.
    Bracket(u8),
}

impl LitKind<'_> {
    /// What it is, as messages name it, with the verb after it.
    pub(crate) fn are(self) -> String {
        match self {
            LitKind::Number(f) => format!("{} literals are", f.word()),
            LitKind::Suffix(_, x) => format!("the literal suffix {x} is"),
            LitKind::Str => "string literals are".to_string(),
            LitKind::Bracket(o) => format!("{} literals are", bracket(o)),
        }
    }
}

impl Binds {
    fn binds(&self, k: LitKind) -> bool {
        match (self, k) {
            (Binds::Numbers(f, _), LitKind::Number(g)) => *f == g,
            (Binds::Strings(..), LitKind::Str) => true,
            (Binds::Suffix(f, s, ..), LitKind::Suffix(g, x)) => *f == g && *s == x,
            (Binds::Brackets(o, ..), LitKind::Bracket(p)) => *o == p,
            _ => false,
        }
    }
}

/// The pattern `"[_]"` or `"{_}"` of the bracket opened by `open`, as a `(literal ...)` item writes it.
pub(crate) fn bracket(open: u8) -> String {
    format!("\"{}_{}\"", char::from(open), char::from(super::lexer::closing(open)))
}

/// Aliases by full name, and for each field those with it in some tag, in the order read.
#[derive(Clone, Debug, Default)]
pub(crate) struct Aliases {
    of: FastMap<Full, std::sync::Arc<crate::types::sums::Alias>>,
    with_field: FastMap<Sym, Vec<std::sync::Arc<crate::types::sums::Alias>>>,
}

impl PartialEq for Aliases {
    fn eq(&self, o: &Aliases) -> bool {
        self.of == o.of
    }
}

impl std::ops::Deref for Aliases {
    type Target = FastMap<Full, std::sync::Arc<crate::types::sums::Alias>>;
    fn deref(&self) -> &Self::Target {
        &self.of
    }
}

impl Default for Space {
    fn default() -> Space {
        Space {
            own: none(),
            opened: Vec::new(),
            loaded: Default::default(),
            reads: Vec::new(),
            defined: Default::default(),
            types: Default::default(),
            aliases: Default::default(),
            tags: Default::default(),
            traits: Default::default(),
            methods: Default::default(),
            impls: Default::default(),
            declared: Default::default(),
            literals: Default::default(),
            opened_at: Vec::new(),
            closed_at: Vec::new(),
            at: (usize::MAX, 0),
            next_text: 0,
            held: FastMap::default(),
            held_from: usize::MAX,
            below: None,
            below_unread: false,
        }
    }
}

impl Space {
    /// Whether the operator written `sym` (a prefix operator's where `prefix`) is declared in
    /// the module `m` where the item at `at` reads it: its own declarations before that item,
    /// another module's where an import before it opened that module.
    fn declares_here(&self, d: &Declared, m: Sym, at: Place) -> bool {
        self.seen_from(d.module, d.at, m, at)
    }

    /// Whether an item of the module `module` at `item_at` is seen in the module `m` where the
    /// item at `at` reads it: one of its own module before that item, another module's where an
    /// import before it opened that module, or none before it closed it.
    fn seen_from(&self, module: Sym, item_at: Place, m: Sym, at: Place) -> bool {
        match module == self.own {
            true => item_at < at,
            false => module == m && self.closed_at.iter().any(|(o, n, p)| *o == self.own && *n == m && *p > at) || module == m && self.opened_at.iter().filter(|(o, n, _)| *o == self.own && *n == m).all(|(_, _, p)| *p <= at),
        }
    }

    /// The `(literal ...)` items that bind literals of the kind `k` where the item read stands:
    /// the one that does, `None` where none does, an error where two do.
    pub(crate) fn literal_binding(&self, k: LitKind) -> Result<Option<&LitBinding>, String> {
        let mut seen = self.literals.iter().filter(|b| b.binds.binds(k) && self.visible().any(|m| self.seen_from(b.module, b.at, m, self.at)));
        match (seen.next(), seen.next()) {
            (b, None) => Ok(b),
            (Some(a), Some(b)) => {
                let shown = |b: &LitBinding| super::source::shown(b.written.as_str());
                Err(format!("{} bound twice here: {} {} and {} {}", k.are(), a.module, shown(a), b.module, shown(b)))
            }
            (None, Some(_)) => unreachable!(),
        }
    }

    /// The suffix and the function of the `(literal ...)` item seen where the item read stands that
    /// gives numbers of the form `f` the type `t`.
    pub(crate) fn suffix_of(&self, f: NumForm, t: &crate::types::Ty) -> Option<(Sym, Full)> {
        self.literals.iter().find_map(|b| match &b.binds {
            Binds::Suffix(g, s, by, u) if *g == f && u == t && self.literal_binding(LitKind::Suffix(f, s)).is_ok_and(|x| x == Some(b)) => Some((*s, *by)),
            _ => None,
        })
    }

    /// Records the `(literal ...)` item read, which binds `binds` and is written `written`; one its module
    /// has bound alike before it is kept, and one bound otherwise is an error.
    pub(crate) fn bind_literals(&mut self, binds: Binds, written: super::source::Written) -> Result<(), String> {
        let kind = match &binds {
            Binds::Numbers(f, _) => LitKind::Number(*f),
            Binds::Suffix(f, s, ..) => LitKind::Suffix(*f, s.as_str()),
            Binds::Strings(..) => LitKind::Str,
            Binds::Brackets(o, ..) => LitKind::Bracket(*o),
        };
        let shown = |w: &super::source::Written| super::source::shown(w.as_str());
        if let Some(b) = self.literals.iter().find(|b| b.module == self.own && b.binds.binds(kind) && b.at < self.at) {
            return match b.binds == binds {
                true => Ok(()),
                false => Err(format!("{}: {} bound again in module {}, and differently: before as {}", shown(&written), kind.are(), self.own, shown(&b.written))),
            };
        }
        let item = self.next_item();
        let b = LitBinding { binds, written, module: self.own, at: self.at, item };
        std::sync::Arc::make_mut(&mut self.literals).push(b);
        Ok(())
    }

    /// The position the next declaration item of the module read takes among its declaration
    /// items.
    fn next_item(&self) -> usize {
        let own = |m: &Sym| *m == self.own;
        let ops = self.declared.iter().filter(|d| own(&d.module)).map(|d| d.item + 1);
        ops.chain(self.literals.iter().filter(|b| own(&b.module)).map(|b| b.item + 1)).max().unwrap_or(0)
    }

    /// The declarations of `sym` the item read sees, written prefix where `prefix`.
    fn seen_decls(&self, sym: Sym, prefix: bool, at: Place) -> impl Iterator<Item = &Declared> {
        self.declared.iter().filter(move |d| d.sym == sym && (d.fixity.assoc == Assoc::Prefix) == prefix && self.visible().any(|m| self.declares_here(d, m, at)))
    }

    /// The grouping and level of the operator written `w` (`M.SYM`: its module's declaration)
    /// where the item read stands; `None` where no declaration of it is seen there.
    pub(crate) fn fixity_here(&self, w: Sym, prefix: bool) -> Result<Option<Fixity>, String> {
        if let Some((m, sym)) = split_sym(w) {
            let of = |o: Sym| self.declared.iter().find(|d| d.module == o && d.sym == sym && (d.fixity.assoc == Assoc::Prefix) == prefix);
            return Ok(self.one_at(m, sym, |o| of(o).is_some())?.and_then(|f| of(f.module)).map(|d| d.fixity));
        }
        let mut seen = self.seen_decls(w, prefix, self.at);
        match (seen.next(), seen.next()) {
            (Some(d), None) => Ok(Some(d.fixity)),
            (None, _) => Ok(None),
            (Some(a), Some(b)) => Err(twice(&w, a, b)),
        }
    }

    /// Whether the module `m` declares the operator `sym` (prefix where `prefix`) for the item
    /// read: by an item before it in its own module, by any item in another module.
    pub(crate) fn declares(&self, m: Sym, sym: Sym, prefix: bool) -> bool {
        self.declared.iter().any(|d| d.module == m && d.sym == sym && (d.fixity.assoc == Assoc::Prefix) == prefix && (m != self.own || d.at < self.at))
    }

    /// The grouping and level of the operator `n` of the module `m`, as printing writes its
    /// calls: the declaration of its symbol seen here, else its module's.
    pub(crate) fn fixity(&self, m: Sym, n: &str, prefix: bool) -> Option<Fixity> {
        let sym = Sym::find(super::lexer::written_name(n))?;
        self.seen_decls(sym, prefix, (usize::MAX, 0)).next().or_else(|| self.declared.iter().find(|d| d.module == m && d.sym == sym && (d.fixity.assoc == Assoc::Prefix) == prefix)).map(|d| d.fixity)
    }

    /// Records the declaration item read, `fixity` for `syms`; an error where the item read sees
    /// another declaration of one of them, but for its module's own alike, which it keeps.
    pub(crate) fn declare(&mut self, fixity: Fixity, syms: &[Sym]) -> Result<(), (usize, String)> {
        let prefix = fixity.assoc == Assoc::Prefix;
        let item = self.next_item();
        for (k, &sym) in syms.iter().enumerate() {
            let new = Declared { module: self.own, sym, fixity, at: self.at, item };
            if let Some(d) = self.seen_decls(sym, prefix, self.at).next() {
                if d.module == self.own && d.fixity == fixity {
                    continue;
                }
                return Err((k, twice(&sym, d, &new)));
            }
            std::sync::Arc::make_mut(&mut self.declared).push(new);
        }
        Ok(())
    }

    /// Records that the import at the item read opens the module `m`; an error where that
    /// makes two declarations of one operator seen.
    pub(crate) fn open_here(&mut self, m: Sym) -> Result<(), String> {
        let at = self.at;
        for d in self.declared.iter().filter(|d| d.module == m) {
            let prefix = d.fixity.assoc == Assoc::Prefix;
            if let Some(o) = self.seen_decls(d.sym, prefix, at).find(|o| o.module != m) {
                return Err(twice(&d.sym, o, d));
            }
        }
        self.opened_at.push((self.own, m, at));
        Ok(())
    }

    /// Whether the text read opens the module `o`, which every program opens, no more, or does so by an import.
    pub(crate) fn closed(&self, o: Sym) -> bool {
        self.closed_at.iter().any(|(by, c, _)| *by == self.own && *c == o)
    }

    /// Whether the text of the module `m` opens the module `o` by an import.
    pub(crate) fn imports(&self, m: Sym, o: Sym) -> bool {
        self.opened_at.iter().any(|(by, n, _)| *by == m && *n == o)
    }

    /// Closes the module `m` in the text read, where it is open because every program opens it. Gives whether
    /// it was.
    pub(crate) fn close_here(&mut self, m: Sym) -> bool {
        let closes = core().contains(&m) && opens_core(self.own) && !self.closed(m);
        if closes {
            self.opened.retain(|o| *o != m);
            self.closed_at.push((self.own, m, self.at));
            if self.below_unread {
                self.below.get_or_insert_default().closed.push((m, self.at));
            }
            forget_all();
        }
        closes
    }

    /// The declaration items of the module `m`, in the order of its source.
    pub(crate) fn declarations_of(&self, m: Sym) -> Vec<String> {
        let mut items: Vec<(usize, Fixity, Vec<&str>)> = Vec::new();
        for d in self.declared.iter().filter(|d| d.module == m) {
            match items.iter_mut().find(|(i, ..)| *i == d.item) {
                Some((.., syms)) => syms.push(d.sym.as_str()),
                None => items.push((d.item, d.fixity, vec![d.sym.as_str()])),
            }
        }
        let mut out: Vec<(usize, String)> = items.iter().map(|(i, f, syms)| (*i, f.item(&syms.join(" ")))).collect();
        out.extend(self.literals.iter().filter(|b| b.module == m).map(|b| (b.item, super::source::shown(b.written.as_str()))));
        out.sort_by_key(|(i, _)| *i);
        out.into_iter().map(|(_, w)| w).collect()
    }

    /// Whether the module `m` has been read.
    pub fn is_loaded(&self, m: Sym) -> bool {
        self.loaded.iter().position(|(n, ..)| *n == m).is_some_and(|i| self.below.as_ref().is_none_or(|b| !b.loaded.iter().any(|(from, to, at)| (*from..*to).contains(&i) && *at > self.at)))
    }

    /// Opens the modules of `below` whose import is above the item read, or that one below it closes, and no
    /// other of them.
    fn open_above(&mut self) {
        let below = self.below.as_deref();
        let closed = |m: Sym| below.is_some_and(|b| b.closed.iter().any(|(n, at)| *n == m && *at > self.at));
        let opens = below.into_iter().flat_map(|b| b.opened.iter().map(|(m, at)| (m, *at <= self.at || closed(*m))));
        let closes = below.into_iter().flat_map(|b| b.closed.iter().filter(|(m, _)| !b.opened.iter().any(|(n, _)| n == m)).map(|(m, at)| (m, *at > self.at)));
        for (m, open) in opens.chain(closes) {
            match (open, self.opened.contains(m)) {
                (true, false) => self.opened.push(*m),
                (false, true) => self.opened.retain(|o| o != m),
                _ => {}
            }
        }
    }

    /// Ends the text read: nothing in it is hidden from what is read next, at the place `at`, where `below` and
    /// `unread` are what they were before it. Gives whether anything was.
    pub(crate) fn end_text(&mut self, at: Place, below: Option<Box<Below>>, unread: bool) -> bool {
        self.at = (usize::MAX, 0);
        self.open_above();
        (self.at, self.below_unread) = (at, unread);
        std::mem::replace(&mut self.below, below).is_some()
    }

    /// Whether the type or trait `f`, or the tag or method `f` where `name`, is defined below the item read.
    #[inline]
    fn is_below(&self, f: Full, name: bool) -> bool {
        self.below.as_ref().is_some_and(|b| if name { &b.names } else { &b.types }.get(&f).is_some_and(|at| *at > self.at))
    }

    /// Records that the item read is the import that read the modules from `loaded` on and opened `opened`, where
    /// it may hide them from one above it (`Below`).
    pub(crate) fn import_read(&mut self, loaded: usize, opened: Option<Sym>) {
        if self.below_unread {
            let below = self.below.get_or_insert_default();
            below.loaded.push((loaded, self.loaded.len(), self.at));
            below.opened.extend(opened.map(|m| (m, self.at)));
        }
    }

    /// The module a command writes as `w`, as `at` finds it.
    pub(crate) fn module_at(&self, w: Sym) -> Result<Option<Sym>, String> {
        match self.at(w, |_| true)[..] {
            [] => Ok(None),
            [m] => Ok(Some(m)),
            ref all => Err(format!("{w} is ambiguous: the modules {} are read in; write one of them", crate::sema::ast::listed(all.iter().map(Sym::to_string).collect(), " and "))),
        }
    }

    /// The modules whose `@export` definitions count at the sites of `m`: those its own text opens by an
    /// import, and those every program opens but for those it closes, unless `m` is a registered source, which
    /// opens only what it imports.
    pub(crate) fn opened_by(&self, m: Sym) -> Vec<Sym> {
        let opens = opens_core(m);
        let closed = |o: &Sym| self.closed_at.iter().any(|(by, c, _)| *by == m && c == o);
        let all = core().iter().copied().filter(|o| opens && !closed(o));
        all.chain(self.opened_at.iter().filter(|(by, ..)| *by == m).map(|(_, o, _)| *o)).collect()
    }

    /// `m`, those of `opened_by`, and the modules `m` reads, directly or through others.
    pub(crate) fn read_by(&self, m: Sym) -> Vec<Sym> {
        let mut out: Vec<Sym> = std::iter::once(m).chain(self.opened_by(m)).collect();
        let mut i = 0;
        while i < out.len() {
            let by = out[i];
            for &(_, r) in self.reads.iter().filter(|(b, _)| *b == by) {
                if !out.contains(&r) {
                    out.push(r);
                }
            }
            i += 1;
        }
        out
    }

    /// The modules a name written without one is looked up in: its own first, then those it
    /// opened.
    fn visible(&self) -> impl Iterator<Item = Sym> + '_ {
        std::iter::once(self.own).chain(self.opened.iter().copied().filter(move |m| *m != self.own))
    }

    /// The modules whose names the text read writes by the end of the module's name: its own, those every
    /// program opens and those it imports itself, opened or not.
    pub(crate) fn reached(&self) -> Vec<Sym> {
        let mut out: Vec<Sym> = self.visible().collect();
        for (_, m) in self.reads.iter().filter(|(by, m)| *by == self.own && self.is_loaded(*m)) {
            if !out.contains(m) {
                out.push(*m);
            }
        }
        out
    }

    /// The modules whose `n` the name `w.n` names, `has` telling which have `n`: those of `reached` by
    /// `by_tail`, else the module `w` that another text read in.
    pub(crate) fn at(&self, w: Sym, has: impl Fn(Sym) -> bool) -> Vec<Sym> {
        let named: Vec<Sym> = std::iter::once(self.own).chain(self.loaded.iter().map(|(m, ..)| *m).filter(|m| *m != self.own)).filter(|m| is_tail(m, &w) && (*m == self.own || self.is_loaded(*m)) && has(*m)).collect();
        if named.is_empty() || named[..] == [self.own] {
            return named;
        }
        let reached = self.reached();
        let whole = named.iter().copied().find(|m| *m == w);
        match by_tail(&w, self.own, named.into_iter().filter(|m| reached.contains(m)), |_| true) {
            none if none.is_empty() => whole.into_iter().collect(),
            found => found,
        }
    }

    /// The full name written `w.n`, `has` telling which modules have `n`; an error where no module is
    /// written `w` or several are that have `n`.
    pub(crate) fn one_at(&self, w: Sym, n: Sym, has: impl Fn(Sym) -> bool) -> Result<Option<Full>, String> {
        match self.at(w, &has)[..] {
            [m] => Ok(Some(Full::new(m, n))),
            [] if self.at(w, |_| true).is_empty() => Err(self.no_module(w)),
            [] => Ok(None),
            ref all => Err(self.ambiguous(Sym::of(&full_text(&w, &n)), n, all, has)),
        }
    }

    /// The error that no module the text read reaches is written `w`.
    #[cold]
    pub(crate) fn no_module(&self, w: Sym) -> String {
        let known = self.reached();
        if let Some(m) = by_tail(&w, self.own, self.modules(), |m| self.is_loaded(m)).first() {
            return format!("no module {w}; this program does not import {m}: (import {m})");
        }
        if let Some(e) = not_imported(&w, &known) {
            return e;
        }
        crate::sema::warn::unknown(format!("no module {w}"), &w, known.iter().map(|m| shortest(*m, self.own, &known, |_| true)))
    }

    /// The error of the name `w` standing for the `n` of each of `found`, `has` telling which modules have it.
    #[cold]
    fn ambiguous(&self, w: Sym, n: Sym, found: &[Sym], has: impl Fn(Sym) -> bool) -> String {
        let found: Vec<String> = found.iter().map(|m| self.with_module(Full::new(*m, n), &has)).collect();
        let (last, rest) = found.split_last().unwrap();
        format!("{w} is ambiguous: {} and {last} are both visible; write one of them", rest.join(", "))
    }

    /// The full name `f` with as much of its module's name as it takes to name it here, `has` telling which
    /// modules have its name.
    fn with_module(&self, f: Full, has: impl Fn(Sym) -> bool) -> String {
        let mut reached = self.reached();
        if !reached.contains(&f.module) {
            if self.is_loaded(f.module) {
                return f.to_string();
            }
            reached.push(f.module);
        }
        Full::new(Sym::of(shortest(f.module, self.own, &reached, |m| m == f.module || has(m))), f.name).to_string()
    }

    /// The function, variable or tag `f` written with its module, as little of its name as names it here.
    pub(crate) fn shown_full(&self, f: Full) -> String {
        self.with_module(f, |m| self.has(m, f.name))
    }

    /// The `@junction` or `@convert` definition `f` as `shown_full`, beside those of its name in the modules `has` tells.
    pub(crate) fn shown_full_role(&self, f: Full, has: impl Fn(Sym) -> bool) -> String {
        self.with_module(f, |m| has(m) || self.has(m, f.name))
    }

    /// The type or trait `f` as `shown_full`.
    pub(crate) fn shown_full_type(&self, f: Full) -> String {
        self.with_module(f, |m| self.has_type(m, f.name))
    }

    /// Whether the module `m` has an alias, trait or foreign type named `n`.
    fn has_type(&self, m: Sym, n: Sym) -> bool {
        self.types.get(&n).is_some_and(|ms| ms.contains(&m)) && !self.is_below(Full::new(m, n), false) || crate::types::has_foreign(m, n)
    }

    /// Whether the module `m` has a type `n`, an alias or a foreign one, or a trait where `traits`.
    fn has_kind(&self, m: Sym, n: Sym, traits: bool) -> bool {
        match traits {
            true => self.traits.contains_key(&Full::new(m, n)) && !self.is_below(Full::new(m, n), false),
            false => self.aliases.contains_key(&Full::new(m, n)) && !self.is_below(Full::new(m, n), false) || crate::types::has_foreign(m, n),
        }
    }

    /// The modules a name written without one names something of, `has` telling which have it:
    /// this module alone where it has it, else the opened modules that do.
    fn first<'s>(&'s self, has: impl Fn(Sym) -> bool + 's) -> impl Iterator<Item = Sym> + 's {
        let own = has(self.own);
        self.visible().filter(move |m| if own { *m == self.own } else { has(*m) })
    }

    /// The modules whose alias, trait or foreign type named `n` a name written without a module
    /// may be (`first`), as a name is printed.
    fn types_having(&self, n: Sym) -> impl Iterator<Item = Sym> + '_ {
        let having = self.types.get(&n).map_or(&[][..], Vec::as_slice);
        self.first(move |m| having.contains(&m) && !self.is_below(Full::new(m, n), false) || crate::types::has_foreign(m, n))
    }

    /// The modules a name `n` written without a module names a type of (`first`): an alias or a
    /// foreign type where a type is written, a trait where `traits`.
    fn kind_having(&self, n: Sym, traits: bool) -> impl Iterator<Item = Sym> + '_ {
        self.first(move |m| self.has_kind(m, n, traits))
    }

    /// Whether a definition read gives the module `m` the name `n`.
    fn defines(&self, m: Sym, n: Sym) -> bool {
        self.defined.get(&n).is_some_and(|ms| ms.contains(&m)) && !self.holds(m, n)
    }

    /// Whether `m.n` is a variable (`held`), a tag or a method defined below the item read.
    fn holds(&self, m: Sym, n: Sym) -> bool {
        self.held_from != usize::MAX && self.held.get(&Full::new(m, n)).is_some_and(|k| *k > self.held_from) || self.is_below(Full::new(m, n), true)
    }

    /// Whether the module `m` has the name `n`: a built-in declared there, or a definition.
    pub fn has(&self, m: Sym, n: Sym) -> bool {
        self.defines(m, n) || self.is_loaded(m) && crate::host::builtins::index(Full::new(m, n)).is_some()
    }

    /// Whether this is the space of a program that has imported, defined and declared nothing yet,
    /// `o` the prelude's.
    pub(crate) fn starts(&self, o: &Space) -> bool {
        use std::sync::Arc;
        self.closed_at.is_empty()
            && self.loaded.len() == o.loaded.len() + 1
            && Arc::ptr_eq(&self.defined, &o.defined)
            && Arc::ptr_eq(&self.types, &o.types)
            && Arc::ptr_eq(&self.traits, &o.traits)
            && Arc::ptr_eq(&self.impls, &o.impls)
            && Arc::ptr_eq(&self.declared, &o.declared)
            && Arc::ptr_eq(&self.literals, &o.literals)
    }

    /// Records that the module `m` defines `n`.
    pub(crate) fn define(&mut self, m: Sym, n: Sym) {
        RESOLVED.with(|r| r.borrow_mut().forget(m, n));
        if !self.defined.get(&n).is_some_and(|ms| ms.contains(&m)) {
            std::sync::Arc::make_mut(&mut self.defined).entry(n).or_default().push(m);
        }
    }

    /// Takes back `define` of `n` by `m`, the last one.
    pub(crate) fn undefine(&mut self, m: Sym, n: Sym) {
        RESOLVED.with(|r| r.borrow_mut().forget(m, n));
        if let Some(ms) = std::sync::Arc::make_mut(&mut self.defined).get_mut(&n) {
            ms.retain(|o| *o != m);
        }
    }

    /// Records the alias `a` and its tags, which the module `m` defines.
    pub(crate) fn add_alias(&mut self, m: Sym, a: std::sync::Arc<crate::types::sums::Alias>) {
        std::sync::Arc::make_mut(&mut self.types).entry(a.name).or_default().push(m);
        if self.below_unread {
            let below = self.below.get_or_insert_default();
            below.types.insert(Full::new(m, a.name), self.at);
            below.names.extend(a.tags.iter().map(|t| (Full::new(m, t.name), self.at)));
        }
        for (i, t) in a.tags.iter().enumerate() {
            self.define(m, t.name);
            std::sync::Arc::make_mut(&mut self.tags).insert(Full::new(m, t.name), (a.clone(), i, self.at));
        }
        RESOLVED.with(|r| r.borrow_mut().fields.clear());
        let all = std::sync::Arc::make_mut(&mut self.aliases);
        for f in a.fields() {
            let of = all.with_field.entry(f).or_default();
            if of.last().is_none_or(|last| !std::sync::Arc::ptr_eq(last, &a)) {
                of.push(a.clone());
            }
        }
        all.of.insert(a.full(), a);
    }

    /// Records the trait `t` and its methods, which the module `m` defines.
    pub(crate) fn add_trait(&mut self, m: Sym, t: std::sync::Arc<crate::types::traits::Trait>) {
        let name = t.name;
        std::sync::Arc::make_mut(&mut self.types).entry(name).or_default().push(m);
        if self.below_unread {
            let below = self.below.get_or_insert_default();
            below.types.insert(Full::new(m, name), self.at);
            below.names.extend(t.methods.iter().map(|b| (Full::new(m, b.name), self.at)));
        }
        for b in &t.methods {
            let n = b.name;
            self.define(m, n);
            std::sync::Arc::make_mut(&mut self.methods).insert(Full::new(m, n), b.clone());
        }
        std::sync::Arc::make_mut(&mut self.traits).insert(Full::new(t.module, name), t);
    }

    /// Records the implementation `i`.
    pub(crate) fn add_impl(&mut self, i: std::sync::Arc<crate::types::traits::ImplDef>) {
        std::sync::Arc::make_mut(&mut self.impls).push(i);
    }

    /// Records the implementation `i` in the place of `old`, which its module defines again.
    pub(crate) fn replace_impl(&mut self, old: &std::sync::Arc<crate::types::traits::ImplDef>, i: std::sync::Arc<crate::types::traits::ImplDef>) {
        std::sync::Arc::make_mut(&mut self.impls).replace(old, i);
    }

    /// How the full name of the trait `f` is written here, as `shown_type`.
    pub fn shown_trait(&self, f: Full) -> String {
        let (m, n) = (f.module, f.name);
        let mut found = self.types_having(n);
        match found.next() == Some(m) && found.next().is_none() {
            true => n.to_string(),
            false => self.shown_full_type(f),
        }
    }

    /// The full name of the alias, or the trait where `traits`, the written name `w` stands for, as
    /// `resolve` for functions.
    pub fn resolve_type(&self, w: Sym, traits: bool) -> Result<Option<Full>, String> {
        let Some((m, n)) = split_sym(w) else {
            let mut found = self.kind_having(w, traits);
            return match (found.next(), found.next()) {
                (None, _) => Ok(None),
                (Some(m), None) => Ok(Some(Full::new(m, w)).filter(|f| traits || self.aliases.contains_key(f))),
                _ => Err(self.ambiguous(w, w, &self.kind_having(w, traits).collect::<Vec<_>>(), |m| self.has_kind(m, w, traits))),
            };
        };
        Ok(self.one_at(m, n, |o| self.has_kind(o, n, traits))?.filter(|f| traits || self.aliases.contains_key(f)))
    }

    /// The full name of the tag the written name `w` stands for, as `resolve` among tags alone.
    pub fn resolve_tag(&self, w: Sym) -> Result<Option<Full>, String> {
        let Some((m, n)) = split_sym(w) else {
            let found: Vec<Sym> = self.first(|m| self.has_tag(m, w)).collect();
            return match found[..] {
                [] => Ok(None),
                [m] => Ok(Some(Full::new(m, w))),
                _ => Err(self.ambiguous(w, w, &found, |m| self.has_tag(m, w))),
            };
        };
        self.one_at(m, n, |o| self.has_tag(o, n))
    }

    fn has_tag(&self, m: Sym, n: Sym) -> bool {
        self.tags.contains_key(&Full::new(m, n)) && !self.is_below(Full::new(m, n), true)
    }

    /// The tag a name `w` in a pattern is: one `resolve_tag` finds that an item before the one read gives,
    /// its type definition or the import that opens its module.
    pub(crate) fn pattern_tag(&self, w: Sym) -> Result<Option<Full>, String> {
        if split_sym(w).is_some() {
            return self.resolve_tag(w);
        }
        let found: Vec<Sym> = self.first(|m| self.tags.get(&Full::new(m, w)).is_some_and(|(.., at)| self.seen_from(m, *at, m, self.at))).collect();
        match found[..] {
            [] => Ok(None),
            [m] => Ok(Some(Full::new(m, w))),
            _ => Err(self.ambiguous(w, w, &found, |m| self.has_tag(m, w))),
        }
    }

    /// The aliases seen here as written with their parameters, `(list a)`, in the order read;
    /// not those with a notation, which are written by it.
    pub fn seen_aliases(&self) -> Vec<String> {
        let mut all: Vec<&std::sync::Arc<crate::types::sums::Alias>> = self.aliases.values().filter(|a| self.visible().any(|v| v == a.module) && !self.is_below(a.full(), false) && crate::types::notation::of_alias(a.full()).is_none()).collect();
        all.sort_by_key(|a| a.seq);
        all.iter().map(|a| a.shown()).collect()
    }

    /// The types whose fields are read here by the field alone: those of the modules seen here and of
    /// the modules this one imports, opened or not; in the order read.
    pub(crate) fn fielded(&self) -> Vec<&std::sync::Arc<crate::types::sums::Alias>> {
        let mut all: Vec<_> = self.aliases.values().filter(|a| self.fielded_here(a)).collect();
        all.sort_by_key(|a| a.seq);
        all
    }

    fn fielded_here(&self, a: &crate::types::sums::Alias) -> bool {
        let m = a.module;
        let seen = self.visible().any(|v| v == m) || self.reads.iter().any(|(by, r)| *by == self.own && *r == m) && self.is_loaded(m);
        seen && !self.is_below(a.full(), false)
    }

    /// The types of `fielded` with the field `f` in some tag.
    pub(crate) fn with_field(&self, f: Sym) -> Vec<std::sync::Arc<crate::types::sums::Alias>> {
        self.aliases.with_field.get(&f).into_iter().flatten().filter(|a| self.fielded_here(a)).cloned().collect()
    }

    /// The fields of the types of `fielded`.
    pub(crate) fn seen_fields(&self) -> Vec<Sym> {
        let mut all: Vec<Sym> = self.fielded().iter().flat_map(|a| a.fields()).collect();
        all.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        all.dedup();
        all
    }

    /// How the function that reads a field, `n` (`.TYPE.f`) of the module `m`, is written here.
    fn shown_field(&self, m: Sym, n: Sym) -> String {
        let (t, f) = split(&n[1..]);
        crate::types::sums::written(&[Sym::of(f)], Some(Full::new(m, Sym::of(t)))).swap_remove(0)
    }

    /// How the full name of the alias `f` is written here: short where its name alone may be no
    /// other alias, trait or foreign type (`types_having`).
    pub fn shown_type(&self, f: Full) -> String {
        let (m, n) = (f.module, f.name);
        let mut found = self.types_having(n);
        match found.next() == Some(m) && found.next().is_none() {
            true => n.to_string(),
            false => self.shown_full_type(f),
        }
    }

    /// The modules seen here that have `n`.
    fn having(&self, n: Sym) -> impl Iterator<Item = Sym> + '_ {
        let defined = self.defined.get(&n).map_or(&[][..], Vec::as_slice);
        let built = crate::host::builtins::modules_of(n);
        let any = !defined.is_empty() || !built.is_empty();
        self.first(move |m| any && (defined.contains(&m) && !self.holds(m, n) || built.contains(&m) && self.is_loaded(m)))
    }

    /// Whether a module seen here has `n`.
    pub fn sees(&self, n: Sym) -> bool {
        self.having(n).next().is_some()
    }

    /// The full names `n` written without a module stands for here.
    pub fn candidates(&self, n: Sym) -> Vec<Full> {
        self.having(n).map(|m| Full::new(m, n)).collect()
    }

    /// The full names of the functions and variables `w` stands for here, `N` or `M.N`.
    pub(crate) fn named(&self, w: Sym) -> Vec<Full> {
        match split_sym(w) {
            None => self.candidates(w),
            Some((m, n)) => self.at(m, |o| self.has(o, n)).into_iter().map(|o| Full::new(o, n)).collect(),
        }
    }

    /// `named`, also with the functions and variables a name of this module hides.
    pub(crate) fn all_named(&self, w: Sym) -> Vec<Full> {
        match split_sym(w) {
            None => self.visible().filter(|m| self.has(*m, w)).map(|m| Full::new(m, w)).collect(),
            Some(_) => self.named(w),
        }
    }

    /// The full names of the types and traits of the modules seen here with the name `w`, also
    /// those a type of this module hides; those `M.N` stands for.
    pub(crate) fn types_named(&self, w: Sym) -> Vec<Full> {
        let (m, n) = split_sym(w).map_or((None, w), |(m, n)| (Some(m), n));
        let has = |m: &Sym| self.has_type(*m, n);
        match m {
            None => self.visible().filter(has).map(|m| Full::new(m, n)).collect(),
            Some(m) => self.at(m, |o| has(&o)).into_iter().map(|o| Full::new(o, n)).collect(),
        }
    }

    /// Every module read, by name.
    fn modules(&self) -> impl Iterator<Item = Sym> + '_ {
        self.loaded.iter().map(|(m, ..)| *m)
    }

    /// The names of the module `m`, built in or defined, in the order of their texts.
    fn members(&self, m: Sym) -> Vec<Sym> {
        let mut out: Vec<Sym> = crate::host::builtins::all().filter(|s| m == s.module && !s.is_op()).map(|s| s.name).collect();
        out.extend(self.defined.iter().filter(|(n, ms)| ms.contains(&m) && !self.holds(m, **n)).map(|(n, _)| *n));
        out.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        out
    }

    /// The names of every module read, built in or defined, each as it is written here.
    pub(crate) fn written_names(&self) -> Vec<String> {
        self.modules().flat_map(|m| self.members(m).into_iter().map(move |n| self.shown(m, n))).collect()
    }

    /// The full name the written name `w` stands for (`named`); `None` for a name without a module that
    /// none has. An error for an unknown module, a name its module lacks, or a name of several modules.
    pub fn resolve(&self, w: Sym) -> Result<Option<Full>, String> {
        let Some((m, n)) = split_sym(w) else {
            let mut found = self.having(w);
            return match (found.next(), found.next()) {
                (None, _) => Ok(None),
                (Some(m), None) => Ok(Some(Full::new(m, w))),
                _ => Err(self.ambiguous(w, w, &self.having(w).collect::<Vec<_>>(), |m| self.has(m, w))),
            };
        };
        if let Some(f) = self.one_at(m, n, |o| self.has(o, n))? {
            return Ok(Some(f));
        }
        let members: Vec<Full> = self.at(m, |_| true).into_iter().flat_map(|o| self.members(o).into_iter().map(move |g| Full::new(o, g))).collect();
        let near = crate::sema::warn::nearest(&n, members.iter().map(|f| f.name.as_str())).filter(|_| self.hint(&n).is_none());
        Err(match near.and_then(|g| members.iter().find(|f| f.name == *g)) {
            Some(f) => format!("{m} has no {n}; did you mean {}?", self.shown_full(*f)),
            None => format!("{m} has no {n}"),
        })
    }

    /// How the full name `M.n` is written here: `n` where `M` is seen here, no other module seen here
    /// has `n` and no local name hides it (`hiding`), else with its module (`with_module`).
    pub fn shown(&self, m: Sym, n: Sym) -> String {
        if super::lexer::is_field(&n) {
            return self.shown_field(m, n);
        }
        let w = super::lexer::written_name(&n);
        match m.is_empty() || self.visible().any(|v| v == m) && self.having(n).all(|c| c == m) && !hidden(n) {
            true => w.to_string(),
            false => self.written_full(m, n),
        }
    }

    /// `shown_full` of `m.n` without the `@prefix` of a prefix operator.
    pub(crate) fn written_full(&self, m: Sym, n: Sym) -> String {
        let f = self.shown_full(Full::new(m, n));
        f.strip_prefix(super::lexer::PREFIX).map(str::to_string).unwrap_or(f)
    }

    /// How the head of a definition of `M.n` is written here: `n` in the module of the text
    /// read, which a definition written without a module defines.
    pub fn shown_defined(&self, m: Sym, n: Sym) -> String {
        if m == self.own || m.is_empty() { super::lexer::written_name(&n).to_string() } else { self.written_full(m, n) }
    }

    /// What a name `n` written without a module that names nothing here may be: a name of a
    /// module read but not opened, or of a module the host registers that the program does
    /// not import.
    pub fn hint(&self, n: &str) -> Option<String> {
        if qualified(n).is_some() {
            return None;
        }
        if let Some(s) = Sym::find(n)
            && let Some(m) = self.modules().find(|m| self.has(*m, s) && !self.visible().any(|v| v == *m))
        {
            return Some(format!("{s} is not opened: write {}", self.shown_full(Full::new(m, s))));
        }
        let s = Sym::find(n)?;
        let unread = || crate::host::registry::installed().sources().filter(|r| !self.is_loaded(r.module));
        let with = |has: &dyn Fn(&crate::host::registry::Items) -> bool| unread().find(|r| r.items_if_read().is_some_and(has)).map(|r| r.module);
        let m = with(&|i| i.declares_extern(s)).or_else(|| with(&|i| i.defines(&s)))?;
        Some(format!("{s} is {}, which this program does not import: (import {m})", self.shown_full(Full::new(m, s))))
    }
}

/// Whether the module `m` may be written `w`: `w` is its name, or the end of it after a `.`.
#[inline]
pub(crate) fn is_tail(m: &str, w: &str) -> bool {
    m.strip_suffix(w).is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

/// The modules among `all` whose `n` the name `w.n` names, `has` telling which have `n`: the one named `w`,
/// else `own`, the module of the text that writes it, where it may be written `w`, else every one that may.
pub(crate) fn by_tail(w: &str, own: Sym, all: impl IntoIterator<Item = Sym>, has: impl Fn(Sym) -> bool) -> Vec<Sym> {
    let found: Vec<Sym> = all.into_iter().filter(|m| is_tail(m, w) && has(*m)).collect();
    match found.iter().find(|m| **m == w).or_else(|| found.iter().find(|m| **m == own)) {
        Some(m) => vec![*m],
        None => found,
    }
}

/// The least of the module `m`'s name that names it, among `all`, for a name that `has` tells which modules
/// have, in a text of the module `own`.
pub(crate) fn shortest(m: Sym, own: Sym, all: &[Sym], has: impl Fn(Sym) -> bool) -> &'static str {
    let whole = m.as_str();
    whole.rmatch_indices('.').map(|(i, _)| &whole[i + 1..]).find(|w| by_tail(w, own, all.iter().copied(), &has)[..] == [m]).unwrap_or(whole)
}

/// The error of a name with the module `w`, as none of `known`, the modules read, is written, where a registered
/// module is.
pub(crate) fn not_imported(w: &str, known: &[Sym]) -> Option<String> {
    let m = unread(w, |m| known.contains(&m)).filter(|_| !known.iter().any(|m| is_tail(m, w)))?;
    Some(format!("no module {w}; this program does not import {m}: (import {m})"))
}

/// The registered module written `w` that `read` tells is not read in, where there is one.
pub(crate) fn unread(w: &str, read: impl Fn(Sym) -> bool) -> Option<Sym> {
    let all: Vec<Sym> = crate::host::registry::installed().sources().map(|s| s.module).filter(|m| !read(*m)).collect();
    by_tail(w, Sym::EMPTY, all, |_| true).first().copied()
}

/// The error of two declarations `a` and `b` of the operator `sym` seen in one place.
fn twice(sym: &str, a: &Declared, b: &Declared) -> String {
    let kind = if a.fixity.assoc == Assoc::Prefix { "prefix" } else { "infix" };
    let shown = |d: &Declared| {
        let f = d.fixity.item("");
        format!("{} {}", d.module, f.replace(" )", ")"))
    };
    format!("{sym} is declared {kind} twice here: {} and {}", shown(a), shown(b))
}

/// The module and name of `w` written `M.n`: `M` is one or more parts joined by `.`, each
/// starting with a letter or `_`, and `n` the rest, a name without `.`, an operator's symbol
/// (which may hold a `.`: `+.`, `m.+.`) or an implementation's method (`(eq text).==`).
#[inline]
pub fn qualified(w: &str) -> Option<(&str, &str)> {
    let part = |s: &str| s.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
    let starts = |s: &str| s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    let mut at = 0;
    loop {
        let rest = &w[at..];
        let len = part(rest);
        if !starts(rest) {
            return None;
        }
        let name = rest[len..].strip_prefix('.').filter(|n| !n.is_empty())?;
        let next = part(name);
        if !starts(name) || name.as_bytes().get(next) != Some(&b'.') {
            return Some((&w[..at + len], name));
        }
        at += len + 1;
    }
}

/// The module and name of the name `w` written `M.n` (`qualified`).
pub(crate) fn split_sym(w: Sym) -> Option<(Sym, Sym)> {
    thread_local! {
        static SPLIT: std::cell::RefCell<crate::hash::FastMap<Sym, Option<(Sym, Sym)>>> = Default::default();
    }
    if let Some(s) = SPLIT.with_borrow(|t| t.get(&w).copied()) {
        return s;
    }
    let s = qualified(&w).map(|(m, n)| (Sym::of(m), Sym::of(n)));
    SPLIT.with_borrow_mut(|t| t.insert(w, s));
    s
}

/// `m.n` written out, for the declarations whose names are texts.
pub fn full_text(m: &str, n: &str) -> String {
    let mut f = String::with_capacity(m.len() + 1 + n.len());
    f.push_str(m);
    f.push('.');
    f.push_str(n);
    f
}

/// The module and name of the full name `f`; no module for a name without one.
pub fn split(f: &str) -> (&str, &str) {
    qualified(f).unwrap_or(("", f))
}

/// `f` on the modules of the parse under way on this thread, else of the
/// prelude.
pub fn with<R>(f: impl FnOnce(&Space) -> R) -> R {
    if PARSED.with(|p| p.borrow().is_none()) {
        super::source::prelude_names();
    }
    PARSED.with(|p| match p.borrow().as_ref() {
        Some(p) => f(&p.space),
        None => f(&super::source::prelude_names().space),
    })
}

/// Whether the module `m` is seen here, its names written without a module: where declarations
/// are read, by them, else by the parse under way, or the prelude outside one.
pub(crate) fn sees_module(m: Sym) -> bool {
    if let Some(seen) = crate::types::declared::sees(m) {
        return seen;
    }
    let seen = |s: &Space| s.visible().any(|v| v == m);
    PARSED.with(|p| match p.try_borrow().as_deref() {
        Ok(Some(p)) => seen(&p.space),
        Ok(None) => super::source::prelude_names_read().is_none_or(|p| seen(&p.space)),
        Err(_) => true,
    })
}

/// The modules a type name `n` written without one may name where a name is read
/// (`Space::types_having` where `printed`, else `Space::kind_having` of a type): as the declarations
/// read see them, else the parse under way, or the prelude outside one; `None` outside any, where
/// every module is seen.
fn types_having_here(n: Sym, printed: bool) -> Option<Vec<Sym>> {
    if let Some(found) = crate::types::declared::types_having(n) {
        return Some(found);
    }
    let having = |s: &Space| match printed {
        true => s.types_having(n).collect(),
        false => s.kind_having(n, false).collect(),
    };
    PARSED.with(|p| match p.try_borrow().as_deref() {
        Ok(Some(p)) => Some(having(&p.space)),
        Ok(None) => super::source::prelude_names_read().map(|p| having(&p.space)),
        Err(_) => None,
    })
}

/// Whether the name `n` written without a module where a type is written names the type `n` of the
/// module `m`, the only one or among others.
pub(crate) fn names_type_of(m: Sym, n: Sym) -> bool {
    types_having_here(n, false).is_none_or(|ms| ms.contains(&m))
}

/// Whether the type `n` of the module `m` is written without its module where a name is read: no
/// other alias, trait or foreign type `n` written so may be meant; always outside a parse, where
/// nothing reads it back.
pub(crate) fn type_prints_short(m: Sym, n: Sym) -> bool {
    if PARSED.with(|p| matches!(p.try_borrow().as_deref(), Ok(None))) && crate::types::declared::own().is_none() {
        return true;
    }
    types_having_here(n, true).is_none_or(|ms| ms == [m])
}

/// The modules whose type `n` the name `m.n` names where a name is read, an alias or a foreign type, as
/// `types_having_here` for a name without a module.
pub(crate) fn types_at_here(m: Sym, n: Sym) -> Vec<Sym> {
    if let Some(found) = crate::types::declared::types_at(m, n) {
        return found;
    }
    let found = |s: &Space| s.at(m, |o| s.has_kind(o, n, false));
    let installed = || {
        let all = crate::host::registry::installed_now().map_or_else(Vec::new, |r| r.sources().map(|s| s.module).collect());
        by_tail(&m, Sym::EMPTY, all, |o| crate::types::has_foreign(o, n))
    };
    PARSED.with(|p| match p.try_borrow().as_deref() {
        Ok(Some(p)) => found(&p.space),
        Ok(None) => super::source::prelude_names_read().map_or_else(installed, |p| found(&p.space)),
        Err(_) => installed(),
    })
}

/// The type `f` written with its module where a name is read (`Space::shown_full_type`).
pub(crate) fn shown_full_type(f: Full) -> String {
    if let Some(shown) = crate::types::declared::shown_full(f) {
        return shown;
    }
    PARSED.with(|p| match p.try_borrow().as_deref() {
        Ok(Some(p)) => p.space.shown_full_type(f),
        Ok(None) => super::source::prelude_names_read().map_or_else(|| f.to_string(), |p| p.space.shown_full_type(f)),
        Err(_) => f.to_string(),
    })
}

/// Whether the letter `w` names a type seen here: a foreign type of a module seen here, or an
/// alias of the declarations read, else an alias or trait of the parse under way, or of the
/// prelude outside one, as `with` sees them.
pub(crate) fn names_type(w: &str) -> bool {
    if crate::types::is_foreign_name(w) {
        return true;
    }
    let Some(w) = Sym::find(w) else { return false };
    if let Some(found) = crate::types::declared::names(w) {
        return found;
    }
    let seen = |s: &Space| !matches!(s.resolve_type(w, false), Ok(None)) || !matches!(s.resolve_type(w, true), Ok(None));
    PARSED.with(|p| match p.try_borrow().as_deref() {
        Ok(Some(p)) => seen(&p.space),
        Ok(None) => super::source::prelude_names_read().is_some_and(|p| seen(&p.space)),
        Err(_) => false,
    })
}

/// `f` on the modules of the parse under way, which it may change.
pub(crate) fn with_mut<R>(f: impl FnOnce(&mut Space) -> R) -> R {
    forget_all();
    PARSED.with(|p| f(&mut p.borrow_mut().get_or_insert_with(Parsed::default).space))
}

/// Sets the place of the item read (`Space::at`).
pub(crate) fn read_at(at: Place) {
    let moved = parsed_mut(|p| {
        p.space.at = at;
        p.space.open_above();
        p.space.below.is_some()
    });
    if moved {
        forget_all();
    }
}

/// Records that the module `m` of the parse under way defines `n`.
pub(crate) fn define(m: Sym, n: Sym) {
    parsed_mut(|p| p.space.define(m, n));
}

/// `f` on the parse under way, a new one where there is none.
pub(crate) fn parsed_mut<R>(f: impl FnOnce(&mut Parsed) -> R) -> R {
    PARSED.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_none() {
            forget_all();
        }
        f(p.get_or_insert_with(Parsed::default))
    })
}

/// What `resolve` found for each name written.
struct Resolved {
    found: FastMap<Sym, Option<Full>>,
    /// Those of `found` written with a module, by the name after it.
    with_module: FastMap<Sym, Vec<Sym>>,
    /// The field functions of several types that `keep_field` kept, by the fields written and whether a change.
    fields: FastMap<(Box<[Sym]>, bool), crate::host::builtins::BuiltinRef>,
}

impl Resolved {
    /// Forgets what a lookup of `n` or `m.n` found.
    fn forget(&mut self, m: Sym, n: Sym) {
        if self.found.is_empty() {
            return;
        }
        self.found.remove(&n);
        if let Some(ws) = self.with_module.get_mut(&n) {
            for w in ws.extract_if(.., |w| split_sym(*w).is_some_and(|(o, _)| is_tail(&m, &o))) {
                self.found.remove(&w);
            }
        }
    }
}

thread_local! {
    /// What `resolve` found since the modules of the parse under way were last replaced or
    /// changed other than by `Space::define`, which forgets its name.
    static RESOLVED: std::cell::RefCell<Resolved> = const {
        std::cell::RefCell::new(Resolved { found: std::collections::HashMap::with_hasher(rustc_hash::FxBuildHasher), with_module: std::collections::HashMap::with_hasher(rustc_hash::FxBuildHasher), fields: std::collections::HashMap::with_hasher(rustc_hash::FxBuildHasher) })
    };
}

/// Forgets what `resolve` found and `keep_field` kept: the modules of the parse under way are replaced or change.
pub(crate) fn forget_all() {
    RESOLVED.with(|m| {
        let mut m = m.borrow_mut();
        m.found.clear();
        m.with_module.clear();
        m.fields.clear();
    });
}

/// The function of several types that `keep_field` kept for the fields `ws`, a change where `change`.
pub(crate) fn kept_field(ws: &[Sym], change: bool) -> Option<crate::host::builtins::BuiltinRef> {
    RESOLVED.with(|m| m.borrow().fields.get(&(ws.into(), change)).cloned())
}

/// Keeps `b`, the function of several types that the fields `ws` written alone are, a change where `change`,
/// until the types or the modules seen change.
pub(crate) fn keep_field(ws: &[Sym], change: bool, b: &crate::host::builtins::BuiltinRef) {
    RESOLVED.with(|m| m.borrow_mut().fields.insert((ws.into(), change), b.clone()));
}

/// The full names `w` stands for where they are several (`Space::named`); none where one module has it, as
/// a name looked up before tells.
pub(crate) fn several(w: Sym) -> Option<Vec<Full>> {
    if RESOLVED.with(|m| m.borrow().found.contains_key(&w)) {
        return None;
    }
    let all = with(|s| s.named(w));
    (all.len() > 1).then_some(all)
}

thread_local! {
    /// The local names of the item read or printed, which hide other names of the same text.
    static HIDDEN: std::cell::RefCell<crate::hash::ListSet<Sym>> = Default::default();
}

/// `f`, with `names` and those `hide` adds in it as the local names that `Space::shown` writes no other
/// name as.
pub(crate) fn hiding<R>(names: crate::hash::ListSet<Sym>, f: impl FnOnce() -> R) -> R {
    struct Outer(crate::hash::ListSet<Sym>);
    impl Drop for Outer {
        fn drop(&mut self) {
            HIDDEN.set(std::mem::take(&mut self.0));
        }
    }
    let _outer = Outer(HIDDEN.replace(names));
    f()
}

/// Adds the local name `n` (`hiding`).
pub(crate) fn hide(n: Sym) {
    HIDDEN.with_borrow_mut(|h| {
        if !h.has(&n) {
            h.push(n);
        }
    });
}

/// Whether a local name hides the name `n` (`hiding`).
pub(crate) fn hidden(n: Sym) -> bool {
    HIDDEN.with_borrow(|h| h.has(&n))
}

/// Whether the module of the text being read has the name `n`: a function, variable or tag of its own,
/// which no assignment may bind as a local variable.
pub(crate) fn own_has(n: Sym) -> bool {
    with(|s| s.has(s.own, n))
}

/// The module of the text being read.
pub fn own() -> Sym {
    with(|s| s.own)
}

thread_local! {
    /// The first error a lookup of a name met in the item read (`checked`).
    static FAILED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The full name `w` stands for, as `Space::resolve`; an error is kept for `checked`, which
/// ends the item read with it.
pub fn resolve(w: Sym) -> Option<Full> {
    let r = match RESOLVED.with(|m| m.borrow().found.get(&w).copied()) {
        Some(f) => Ok(f),
        None => with(|s| s.resolve(w)).inspect(|f| {
            RESOLVED.with(|m| {
                let mut m = m.borrow_mut();
                m.found.insert(w, *f);
                if let Some(f) = f.filter(|f| f.name != w) {
                    m.with_module.entry(f.name).or_default().push(w);
                }
            });
        }),
    };
    let r = r.and_then(|f| match f {
        Some(f) if crate::host::builtins::converts_literals(f) => Err(format!("{} converts literals; a program does not call it", f.name)),
        f => Ok(f),
    });
    match r {
        Ok(f) => f,
        Err(e) => {
            FAILED.with(|f| {
                f.borrow_mut().get_or_insert(e);
            });
            None
        }
    }
}

/// Whether a lookup of a name met an error that `checked` has not taken yet.
pub(crate) fn lookup_failed() -> bool {
    FAILED.with(|f| f.borrow().is_some())
}

/// The error a lookup of a name met, taken: an elaborated step that met it gives it as its own.
pub(crate) fn take_lookup_failure() -> Option<String> {
    FAILED.with(|f| f.borrow_mut().take())
}

/// `f`, then the error a lookup of a name met, which takes the place of what `f` gave.
pub(crate) fn checked<R>(f: impl FnOnce() -> Result<R, crate::error::CheckError>) -> Result<R, crate::error::CheckError> {
    let outer = FAILED.with(|f| f.borrow_mut().take());
    let r = f();
    let failed = FAILED.with(|f| std::mem::replace(&mut *f.borrow_mut(), outer));
    match failed {
        Some(e) => Err(e.into()),
        None => r,
    }
}

/// The full name written as `w` where a definition stands: `n` in the module of the text read, also with
/// that module's whole name, else the one `M.n` names.
pub fn defined(w: Sym) -> Result<Full, String> {
    with(|s| match split_sym(w) {
        None => Ok(Full::new(s.own, w)),
        Some((m, n)) if m == s.own => Ok(Full::new(m, n)),
        Some((m, n)) => s.one_at(m, n, |o| s.has(o, n))?.ok_or_else(|| format!("{m} has no {n}: a program defines new names only in its own module")),
    })
}

/// The full name `w` stands for in an item that may stand above the definition of `w` in its text: that of the
/// text read where none has it.
pub(crate) fn named_later(w: Sym) -> Result<Full, String> {
    let Some((m, n)) = split_sym(w) else { return Ok(Full::new(own(), w)) };
    let here = super::source::text_defines(n);
    let found = with(|s| s.one_at(m, n, |o| s.has(o, n) || here && o == s.own))?;
    Ok(found.unwrap_or_else(|| Full::new(m, n)))
}

/// The full name `defined` gives for `w`, as written where it gives none.
pub(crate) fn written_full(w: Sym) -> Full {
    defined(w).unwrap_or_else(|_| split_sym(w).map_or_else(|| Full::new(own(), w), |(m, n)| Full::new(m, n)))
}

/// The built-in function of the full name `f`: a declared one, a tag's constructor or a method.
pub(crate) fn builtin_of(f: Full) -> Option<crate::host::builtins::BuiltinRef> {
    crate::host::builtins::index(f).and_then(|_| crate::host::builtins::builtin(f))
        .or_else(|| crate::types::sums::ctor_of(f))
        .or_else(|| with(|s| s.methods.get(&f).cloned()))
}

/// The built-in function `w` names.
pub fn builtin(w: Sym) -> Option<crate::host::builtins::BuiltinRef> {
    builtin_of(resolve(w)?)
}

/// The declaration of the built-in function `w` names.
pub fn get(w: Sym) -> Option<crate::host::builtins::SigOf> {
    let f = resolve(w)?;
    builtin_of(f)?;
    crate::host::builtins::get(f)
}

/// The step a built-in function `w` names called without arguments is.
pub fn step(w: Sym) -> Option<crate::sema::ast::Pipe> {
    let f = resolve(w)?;
    builtin_of(f)?;
    crate::host::builtins::resolve(f)
}

/// How the full name of module `m` and name `n` is written in the parse under way.
pub fn shown(m: Sym, n: Sym) -> String {
    with(|s| s.shown(m, n))
}

/// The function, variable or tag `f` written with its module in the parse under way (`Space::shown_full`).
pub fn shown_full(f: Full) -> String {
    with(|s| s.shown_full(f))
}

/// How the head of a definition of `m.n` is written in the parse under way.
pub fn shown_defined(m: Sym, n: Sym) -> String {
    with(|s| s.shown_defined(m, n))
}

/// Whether `s` is one part of a name: a letter or `_`, then letters, digits and `_`; not `_`
/// alone, a word of the language.
pub fn is_part(s: &str) -> bool {
    s != "_" && s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `s` is a name: a part, or a module name and a part joined by `.`.
pub fn is_name(s: &str) -> bool {
    match qualified(s) {
        Some((m, n)) => is_module(m) && is_part(n),
        None => is_part(s),
    }
}

/// Whether `s` is a module's name: parts joined by `.`.
pub fn is_module(s: &str) -> bool {
    s.split('.').all(is_part)
}
