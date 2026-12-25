//! A session of `tenon repl` (`docs/repl.md`): one program that grows an item at a
//! time, each item checked and run where it is read, after the items before.

use crate::interp::eval::{Value, with_options};
use crate::interp::run::{Options, written};
use crate::parse::source::{Program, Text, items_of, shown, top_assignment};
use crate::error::CheckError;
use crate::types::Ty;
use crate::interp::vars::{parsing, with_values};
use crate::{Error, Library, install};

/// A program read and run item by item; it reads and writes nothing itself.
pub struct Session {
    pub(crate) prog: Program,
    /// The values of the global variables.
    pub(crate) globals: Vec<Value>,
    /// What the steps so far left in each sequence (`Top::seq`), and its values
    /// (`exec::run_items`).
    pub(crate) left: Vec<crate::ir::Left>,
    pub(crate) left_values: Vec<Vec<Value>>,
    /// The items fed that were read, in order, as `history` writes them; `info` finds the
    /// comments above the definitions of the program in it.
    pub(crate) history: String,
    /// The import the program started with, which is its library and so not among its items.
    library: Option<String>,
    options: Options,
}

/// What an item fed to a session gave.
pub struct Reply {
    /// The value its statements gave; none for a definition, an import or an assignment.
    pub value: Option<Value>,
    /// The value as the `show` of its type writes it, a text quoted; for a function value, or a
    /// value that holds one, its type.
    pub shown: Option<String>,
    /// The type of the value.
    pub ty: Option<Ty>,
    pub warnings: Vec<String>,
}

impl Session {
    /// Installs `libs` (`install`) and starts a program in the module `program`, its prelude run.
    pub fn new(libs: Vec<Library>) -> Result<Session, Error> {
        install(libs)?;
        let mut prog = Program::new();
        crate::interp::exec::reads_apart(&mut prog.passes);
        let mut s = Session { prog, globals: Vec::new(), left: Vec::new(), left_values: Vec::new(), history: String::new(), library: None, options: Options::default() };
        let before = s.prog.snapshot();
        s.advance(&before, 0)?;
        Ok(s)
    }

    /// Reads the items of `text` as the next items of the program, checks them and runs their
    /// steps on the value the statements before gave; an error, and a panic of a host function, leaves
    /// the session as it was.
    /// The text is kept as given: a `String` moved in, a `&'static str` borrowed.
    pub fn feed(&mut self, text: impl Into<Text>) -> Result<Reply, Error> {
        let before = self.prog.snapshot();
        self.feed_after(before, text.into(), None)
    }

    /// How the items fed from now on run, as `Options` say for `execute`.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// `feed` of `(import MODULE)`, the module read again where it was read before.
    pub fn load(&mut self, module: &str) -> Result<Reply, Error> {
        let before = self.prog.snapshot();
        self.prog.forget_module(crate::Sym::of(module));
        let text = Text::made(format!("(import {module})"));
        self.feed_after(before, text, Some(module))
    }

    /// `text` read after `before`; `history` writes it as fed, or as `:load MODULE` for `load`.
    fn feed_after(&mut self, before: Program, text: Text, load: Option<&str>) -> Result<Reply, Error> {
        let globals = self.globals.clone();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.prog.read(text.clone()).and_then(|_| self.advance(&before, before.passes.program.len()))));
        let r = r.unwrap_or_else(|p| {
            (self.prog, self.globals) = (before.snapshot(), globals);
            std::panic::resume_unwind(p)
        });
        match r {
            Ok(reply) => {
                if self.prog.passes.defaults > before.passes.defaults {
                    self.library = items_of(&text).ok().and_then(|is| is.into_iter().map(|(_, i)| i).find(|i| i.starts_with("(import")).map(shown));
                }
                match load {
                    Some(module) => self.history += &format!(":load {module}\n"),
                    None => replayed(&text, &mut self.history),
                }
                Ok(reply)
            }
            Err(e) => {
                self.prog = before;
                Err(e)
            }
        }
    }

    /// Checks and runs the top-level steps from `from` on and the functions the program read
    /// past `before`. A definition of a variable defined before runs where it is read, as an
    /// assignment, and the earlier one stays as it ran.
    fn advance(&mut self, before: &Program, from: usize) -> Result<Reply, Error> {
        self.prog.passes.program[..from].clone_from_slice(&before.passes.program[..from]);
        self.prog.passes.program[from..].iter_mut().for_each(|t| t.run = true);
        self.prog.passes.ids.born = crate::host::fun::serial_now();
        let p = &self.prog.passes;
        let changed: Vec<usize> = (0..p.defs.len()).filter(|&k| before.passes.defs.get(k).is_none_or(|d| !std::sync::Arc::ptr_eq(d, &p.defs[k]))).collect();
        if changed.iter().any(|&k| k < before.passes.defs.len()) {
            crate::interp::exec::redefined(p);
        }
        if changed.iter().any(|&k| k < before.passes.defs.len() && crate::sema::core::reads::may_read(&p.defs, &p.defs[k])) {
            crate::interp::exec::reads_changed(p);
        }
        let names = || p.globals.clone();
        let checked = parsing(&mut names(), || p.check_new(from, &changed, before.top(), false)).map_err(CheckError::error)?;
        parsing(&mut names(), || crate::sema::overlap::check(&p.defs)).map_err(CheckError::error)?;
        parsing(&mut names(), || crate::types::sums::check_defaults(&p.defs)).map_err(CheckError::error)?;
        #[cfg(debug_assertions)]
        parsing(&mut self.prog.passes.globals.clone(), || crate::sema::core::verify_items(&self.prog.passes, &changed, from, before.top()));
        self.prog.passes.unseen.clear();
        let mut warnings = self.prog.notes()[before.notes().len()..].to_vec();
        warnings.extend(checked.warnings);
        warnings.dedup();
        let (value, text) = self.run(from, checked.value.is_some() && !checked.by_type, checked.shows)?;
        let shown = match (&checked.value, text) {
            (Some(t), _) if checked.by_type => Some(self.prog.passes.in_names(|| t.to_string())),
            (Some(t), Some(w)) if self.prog.passes.in_names(|| is_text(t)) => Some(crate::quoted(&w)),
            (Some(_), w) => w,
            (None, _) => None,
        };
        let value = checked.value.as_ref().and(value);
        Ok(Reply { value, shown, ty: checked.value, warnings })
    }

    /// Runs the top-level steps from `from` on; the functions lowered and made for the items
    /// before are kept, and a call runs the definition now in the place of its own
    /// (`exec::redefined`). The value of the program's own steps, and as `shows` writes it where
    /// `write`. An error puts the values back as they were.
    fn run(&mut self, from: usize, write: bool, shows: crate::sema::ast::Cell) -> Result<(Option<Value>, Option<String>), Error> {
        let p = &self.prog.passes;
        p.lowered_names_now();
        let globals = self.globals.clone();
        let (left, values, options, depth) = (&self.left, &self.left_values, &self.options, self.options.max_depth);
        let r = with_values(&mut self.globals, || {
            parsing(&mut p.globals.clone(), || {
                with_options(options, || {
                    crate::host::registry::start();
                    let (left, values) = crate::interp::exec::run_items(p, from, left, values, depth)?;
                    let value = left.first().and_then(|l| l.value.as_ref()).and_then(|_| values.first()?.first().cloned());
                    let env = crate::interp::eval::Run::new(p, depth, crate::interp::exec::literals(p)?);
                    let w = match write {
                        true => written(&env, value.as_ref(), shows)?,
                        false => None,
                    };
                    Ok((left, values, value, w))
                })
            })
        });
        match r {
            Ok((left, values, value, w)) => {
                (self.left, self.left_values) = (left, values);
                Ok((value, w))
            }
            Err(e) => {
                self.globals = globals;
                Err(e)
            }
        }
    }

    /// The type of what the statement `expr` gives on its own, with no previous output, as the
    /// check records it, with the constraints on its variables as a signature writes them; it is
    /// not run.
    pub fn type_of(&self, expr: impl Into<Text>) -> Result<String, Error> {
        let text = expr.into();
        let expr = text.trim();
        let items = items_of(&text).map_err(CheckError::error)?;
        let [(_, item)] = &items[..] else { return Err(Error::new(format!("expected one expression: {expr}"))) };
        if crate::parse::source::item_word(item).is_some() || top_assignment(item).is_some() {
            return Err(Error::new(format!("{} is an item, not an expression", shown(item))));
        }
        let mut p = self.prog.snapshot();
        p.forget_previous();
        let top = p.top().clone();
        let from = p.passes.program.len();
        p.read(text.clone())?;
        let c = &p.passes;
        let checked = parsing(&mut c.globals.clone(), || c.check_new(from, &[], &top, true)).map_err(CheckError::error)?;
        let Some(ty) = checked.value else {
            return Err(Error::new(format!("{} gives no value", shown(item))));
        };
        Ok(c.in_names(|| {
            let mut names = crate::types::Letters::default();
            format!("{}{}", ty.shown(&mut names), crate::types::where_text(&checked.wheres, &mut names))
        }))
    }

    /// What the name `name` is, each of its meanings here: for a function its module, the comment
    /// above it in its source, its signature and its definition; for a field read (`.FIELD`) the
    /// module of its type and its signature; for a variable its type and value;
    /// for a type or a trait its module, its comment and the item that declares it; for a module
    /// the comment its source starts with, where it was read from and how the program reads it.
    pub fn info(&self, name: &str) -> Result<String, Error> {
        let w = crate::parse::lexer::name_of_shown(name);
        let p = &self.prog.passes;
        if let Some(f) = name.strip_prefix('.').filter(|f| crate::parse::names::is_module(f)) {
            return p.in_names(|| {
                let d = crate::types::sums::getter(crate::Sym::of(f)).map_err(Error::new)?;
                Ok(format!("{name} is a field of a type of module {}\n# {}\n", d.sig.module, d.sig))
            });
        }
        let mut out = self.local(name, w)?;
        let (fulls, types) = p.in_names(|| crate::parse::names::with(|s| (s.all_named(w), s.types_named(w))));
        for full in fulls {
            out += &self.function_or_variable(name, full)?;
        }
        for full in types {
            let (kind, item) = p.in_names(|| declared(full));
            out += &format!("{name} is a {kind} of module {}\n{}{item}\n", full.module, self.comment(full, Defines::Type));
        }
        out += &self.roles(name);
        if let Some(m) = p.globals.space.module_at(w).map_err(Error::new)? {
            out += &self.module(name, m);
        }
        if !out.is_empty() {
            return Ok(out);
        }
        let reached = p.globals.space.reached();
        if let Some(m) = crate::parse::names::unread(name, |m| reached.contains(&m)) {
            return Err(Error::new(format!("unknown name {name}; {m} is a module this program does not import: (import {m})")));
        }
        p.in_names(|| crate::parse::names::with(|s| s.resolve(w))).map_err(Error::new)?;
        Err(Error::new(p.did_you_mean(format!("unknown name {name}"), name, [])))
    }

    /// `info` of the variable of the statements so far `name`; empty where it is none.
    fn local(&self, name: &str, w: crate::Sym) -> Result<String, Error> {
        let top = self.prog.top();
        if crate::parse::names::qualified(name).is_some() {
            return Ok(String::new());
        }
        if let Some(t) = top.fn_type(w) {
            return Ok(format!("{name} is a function variable of the statements so far\n{name}:{t}\n"));
        }
        if top.has_value(w) {
            let (t, v) = self.peek(name)?;
            return Ok(format!("{name} is a variable of the statements so far\n{name}:{t} = {v}\n"));
        }
        Ok(String::new())
    }

    /// `info` of the `@junction` and `@convert` definitions named `name`, which calls do not name.
    fn roles(&self, name: &str) -> String {
        let p = &self.prog.passes;
        let asked = crate::sym::Full::of_text(name);
        let has = |m: crate::Sym| p.defs.iter().any(|d| d.role.is_some() && d.full() == crate::sym::Full::new(m, asked.name()));
        let at = p.globals.space.at(asked.module(), has);
        let is = |n: crate::sym::Full| n.name() == asked.name() && (asked.module().is_empty() || at.contains(&n.module()));
        let mut fulls: Vec<crate::sym::Full> = Vec::new();
        for d in p.defs.iter().filter(|d| d.role.is_some() && is(d.full())) {
            if !fulls.contains(&d.full()) {
                fulls.push(d.full());
            }
        }
        let mut out = String::new();
        for full in fulls {
            let d = p.defs.iter().rev().find(|d| d.role.is_some() && d.full() == full).expect("a definition");
            let attr = d.role.as_ref().expect("a role").role.attr();
            let (sig, def) = p.in_names(|| (crate::sema::defs::sig_comment(d, None), crate::sema::defs::pretty_def(d)));
            out += &format!("{name} is a {attr} definition of module {}\n{}# {sig}\n{def}\n", full.module, self.comment(full, Defines::Def));
        }
        out
    }

    /// `info` of the function, tag, method or global variable `full`.
    fn function_or_variable(&self, name: &str, full: crate::sym::Full) -> Result<String, Error> {
        let p = &self.prog.passes;
        let m = full.module.as_str();
        if let Some(d) = p.defs.iter().rev().find(|d| !d.method && d.full() == full) {
            let (sig, def) = p.in_names(|| (crate::sema::defs::sig_comment(d, None), crate::sema::defs::pretty_def(d)));
            return Ok(format!("{name} is a function of module {m}\n{}# {sig}\n{def}\n", self.comment(full, Defines::Def)));
        }
        let builtin = p.in_names(|| {
            let kind = match () {
                _ if crate::types::sums::ctor_of(full).is_some() => "tag",
                _ if crate::parse::names::with(|s| s.methods.contains_key(&full)) => "method",
                _ => "built-in function",
            };
            let b = crate::parse::names::builtin_of(full)?;
            let decl = if kind == "built-in function" { b.sig.decl_here() } else { format!("# {}", b.sig) };
            Some(format!("{name} is a {kind} of module {m}\n# {}\n{decl}\n", b.sig.doc))
        });
        if let Some(b) = builtin {
            return Ok(b);
        }
        let (t, v) = self.peek(&full.to_string())?;
        Ok(format!("{name} is a variable of module {m}\n{}{name}:{t} = {v}\n", self.comment(full, Defines::Variable)))
    }

    /// `info` of the module `m`, read in.
    fn module(&self, name: &str, m: crate::Sym) -> String {
        let space = &self.prog.passes.globals.space;
        let about = comment_lines(&header(&self.source_text(m)));
        let is = if m == *name { format!("{name} is a module") } else { format!("{name} is the module {m}") };
        let from = match crate::host::registry::installed().source(m) {
            _ if m == space.own => return format!("{is}\n{about}# the program's own module\n"),
            Some(s) if s.about.is_empty() => format!("the registered source {m}"),
            Some(s) => format!("the registered source {m}: {}", s.about),
            None => format!("the file {}", space.loaded.iter().rev().find(|(l, ..)| *l == m).map_or("", |(_, _, from)| from)),
        };
        let how = match () {
            _ if crate::parse::names::core().contains(&m) && space.opened.contains(&m) && !space.imports(space.own, m) => "# every program opens it".to_string(),
            _ if space.reads.contains(&(space.own, m)) => crate::parse::source::import_text(m, !space.opened.contains(&m)),
            _ => {
                let by: Vec<String> = space.reads.iter().filter(|(_, r)| *r == m).map(|(b, _)| b.to_string()).collect();
                format!("# imported by {}", by.join(", "))
            }
        };
        format!("{is}\n{about}# read from {from}\n{how}\n")
    }

    /// The type and value of the variable `name`, read by a copy of the session.
    fn peek(&self, name: &str) -> Result<(String, String), Error> {
        let mut copy = Session { prog: self.prog.snapshot(), globals: self.globals.clone(), left: self.left.clone(), left_values: self.left_values.clone(), history: String::new(), library: None, options: self.options.clone() };
        copy.prog.forget_previous();
        let t = copy.type_of(name.to_string())?;
        let shown = copy.feed(name.to_string())?.shown.unwrap_or_default();
        Ok((t, shown))
    }

    /// The comment lines right above the item that defines `full`, as `info` writes them: a function
    /// as the program defined it last, else by its module's source; a variable as its module defines
    /// it first, which later items assign; a type or a trait by its module's source.
    fn comment(&self, full: crate::sym::Full, what: Defines) -> String {
        let (space, defs) = (&self.prog.passes.globals.space, &self.prog.passes.defs);
        let own = space.own;
        let has = |m: crate::Sym| m == full.module || space.has(m, full.name) || defs.iter().any(|d| d.role.is_some() && d.full() == crate::sym::Full::new(m, full.name));
        let named = |m: &str| space.at(crate::Sym::of(m), has) == [full.module];
        let here = (what == Defines::Def || full.module == own).then(|| comment_in(&self.source_text(own), own, full, what, &named)).flatten();
        let lines = here.or_else(|| comment_in(&self.source_text(full.module), full.module, full, what, &named));
        comment_lines(&lines.unwrap_or_default())
    }

    /// The source of the module `m`: the items fed for the program's own, the registered source, or
    /// the file it was read from as it is now.
    fn source_text(&self, m: crate::Sym) -> String {
        let space = &self.prog.passes.globals.space;
        if m == space.own {
            // The commands `history` writes between the items are no items.
            let lines = crate::parse::lexer::line_codes(&self.history);
            let within = std::iter::once(false).chain(lines.iter().map(|l| l.inside));
            return self.history.lines().zip(within).map(|(l, within)| if l.starts_with(':') && !within { "" } else { l }).collect::<Vec<_>>().join("\n");
        }
        if let Some(s) = crate::host::registry::installed().source(m) {
            return s.text.to_string();
        }
        let file = space.loaded.iter().rev().find(|(l, ..)| *l == m).map(|(_, key, _)| key);
        file.and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default()
    }

    /// The functions, types and variables of the module `m` (the program's own where `None`), as
    /// `:browse` lists them.
    pub fn browse(&self, m: Option<&str>) -> Result<String, Error> {
        let p = &self.prog.passes;
        let space = &p.globals.space;
        let m = match m.map(crate::Sym::of) {
            None => space.own,
            Some(w) => space.module_at(w).map_err(Error::new)?.ok_or_else(|| Error::new(p.in_names(|| space.no_module(w))))?,
        };
        let m = m.as_str();
        let mut out = crate::host::registry::installed().module_listing(m, p);
        let vars = p.variables(m);
        if !vars.is_empty() {
            out += "# variables:\n";
            let ty = |full| crate::interp::vars::defined_at(full).and_then(crate::interp::vars::type_of).map(|t| t.to_string()).unwrap_or_default();
            for v in vars {
                let full = crate::sym::Full::new(crate::Sym::of(m), crate::Sym::of(v));
                out += &p.in_names(|| format!("{}:{}\n", crate::parse::names::shown_full(full), ty(full)));
            }
        }
        Ok(out)
    }

    /// The program so far, an item a line (a definition after its signature comment), from the
    /// import it started with.
    pub fn show(&self) -> String {
        use crate::sema::view::Item;
        let mut out: String = self.library.iter().map(|l| format!("{l}\n")).collect();
        for item in self.prog.passes.items() {
            out += &match item {
                Item::Assign { shown, value } => format!("{shown} = {value}\n"),
                Item::Import { module, qualified } => crate::parse::source::import_text(module, qualified) + "\n",
                Item::Statement(s) | Item::Declaration(s) => format!("{s}\n"),
                Item::Def { comment, pretty } => format!("# {comment}\n{pretty}\n"),
            };
        }
        out
    }

    /// The items fed that were read, in order, as `tenon repl` reads them: a text fed is
    /// written as it is where its lines read as one item, else between `:{` and `:}`; a `load`
    /// is `:load MODULE`.
    pub fn history(&self) -> &str {
        &self.history
    }

    /// The names the program sees that start with `prefix`, sorted: functions and variables as
    /// the program writes them, fields (`.FIELD`) and the local variables of its statements.
    pub fn complete(&self, prefix: &str) -> Vec<String> {
        let p = &self.prog.passes;
        let mut out = p.in_names(|| crate::parse::names::with(|s| s.written_names()));
        out.extend(p.in_names(written_fields));
        out.extend(self.prog.top().names().into_iter().map(|(n, _)| n.to_string()));
        out.retain(|n| n.starts_with(prefix) && !n.contains('#'));
        out.sort();
        out.dedup();
        out
    }
}

/// Each field seen here, also with its type where several types have it.
fn written_fields() -> Vec<String> {
    crate::parse::names::with(|s| {
        let with_types = |f: crate::Sym| {
            let of = s.with_field(f);
            let typed: Vec<String> = of.iter().filter(|_| of.len() > 1).map(|a| format!(".{}.{f}", s.shown_type(a.full()))).collect();
            std::iter::once(format!(".{f}")).chain(typed)
        };
        s.seen_fields().into_iter().flat_map(with_types).collect()
    })
}

/// What an item defines, for the comment above it.
#[derive(Clone, Copy, PartialEq)]
enum Defines {
    Def,
    Variable,
    /// A type definition, a foreign type or a trait.
    Type,
}

/// Whether `full` names a type or a trait, and the item that declares it.
fn declared(full: crate::sym::Full) -> (&'static str, String) {
    if let Some(e) = crate::types::Elem::of(full.module, full.name) {
        return ("type", e.ty().decl());
    }
    crate::parse::names::with(|s| match (s.aliases.get(&full), s.traits.get(&full)) {
        (Some(a), _) => ("type", a.decl()),
        (_, Some(t)) => ("trait", t.decl()),
        _ => unreachable!("{full} names a type or a trait"),
    })
}

/// The comment lines at the start of the source `text` where a blank line or the end comes after
/// them, so that they are no item's comment.
fn header(text: &str) -> Vec<String> {
    let comment: Vec<String> = text.lines().map(str::trim).take_while(|l| l.starts_with('#')).map(String::from).collect();
    match text.lines().nth(comment.len()).is_none_or(|l| l.trim().is_empty()) {
        true => comment,
        false => Vec::new(),
    }
}

fn comment_lines(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// The comment lines right above the item of `text`, a source of the module `module`, that defines
/// `full` (`Session::comment`), `named` telling the modules as written that are its; none where no item does.
fn comment_in(text: &str, module: crate::Sym, full: crate::sym::Full, what: Defines, named: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    use crate::parse::{lexer::lex, reader, source::{ItemWord, item_word}};
    let defines = |item: &str| {
        let name = match (what, item_word(item)) {
            (Defines::Def, Some(ItemWord::Def)) => reader::head_at(&lex(item).ok()?, item)?.0.name,
            (Defines::Type, Some(ItemWord::Type)) => reader::type_item(&lex(item).ok()?, item).ok()?.name,
            (Defines::Type, Some(ItemWord::Trait)) => reader::trait_item(&lex(item).ok()?, item).ok()?.name,
            (Defines::Type, Some(ItemWord::Foreign)) => reader::foreign_item(&lex(item).ok()?, item).ok()?.name,
            (Defines::Variable, _) => crate::Sym::of(top_assignment(item)?.name),
            _ => return None,
        };
        let (m, n) = crate::parse::names::split(name.as_str());
        Some(full.name == n && if m.is_empty() { full.module == module } else { named(m) })
    };
    let items = items_of(text).ok()?;
    let mut found = (0..items.len()).filter(|k| defines(items[*k].1) == Some(true));
    let k = if what == Defines::Def { found.next_back() } else { found.next() }?;
    let before = k.checked_sub(1).map_or(0, |p| items[p].0 - 1 + items[p].1.split('\n').count());
    let lines: Vec<&str> = text.lines().take(items[k].0 - 1).skip(before).collect();
    let start = lines.iter().rposition(|l| !l.trim_start().starts_with('#')).map_or(0, |k| k + 1);
    Some(lines[start..].iter().map(|l| l.trim().to_string()).collect())
}

/// `fed` added to `history` as it writes it, with a line end.
fn replayed(fed: &str, history: &mut String) {
    let fed = fed.trim_end_matches('\n');
    let lines: Vec<&str> = fed.lines().collect();
    let first = lines.first().map_or("", |l| l.trim());
    let start = |l: &str| l.as_ptr() as usize - fed.as_ptr() as usize;
    let one = first.starts_with(':') || !first.is_empty() && lines[1..].iter().all(|l| crate::shell::open(&fed[..start(l)]));
    if !one {
        history.push_str(if lines.is_empty() { ":{\n\n" } else { ":{\n" });
    }
    for l in &lines {
        history.push_str(l);
        history.push('\n');
    }
    if !one {
        history.push_str(":}\n");
    }
}

/// Whether a value of type `t` is of the type the `(literal string ...)` item seen binds,
/// which a literal in quotes writes.
fn is_text(t: &Ty) -> bool {
    use crate::parse::names::{Binds, LitKind};
    crate::parse::names::with(|s| matches!(s.literal_binding(LitKind::Str), Ok(Some(b)) if matches!(&b.binds, Binds::Strings(x, _) if x == t)))
}
