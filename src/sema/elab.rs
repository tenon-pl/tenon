//! Elaboration: the syntax tree (`syntax`) of a pipeline, a statement, an assignment or a
//! definition made into `ast::Pipe`. Names are resolved by what they name and calls by what they
//! call; what each place takes, and so whether a name, a call that lacks arguments or a step is a
//! value or a function there, only the check says (`judge`).

use crate::error::CheckError;
use super::ast::Lit;
use super::ast::{Cell, Fun, Holds, Pipe, Slot, stage};
use crate::host::builtins::names;
use crate::parse::names::{Binds, LitKind, get, step as resolve};
use super::defs::{Call, Defs};
use crate::parse::lexer::{NO_EXTERN, Token, lex, show_tok};
use crate::parse::reader::NO_ASSIGN;
use crate::sym::{Full, Name, Sym};
use crate::interp::run::{Gives, Top};
use crate::parse::syntax::{Bound, Lhs, Node, Pipeline, Stage, Syn};
use crate::types::{OfLiteral, Rep, Sig, Ty};
use crate::interp::vars::var_index;
use std::rc::Rc;
use std::sync::Arc;

const NO_IMPORT: &str = "(import ...) is a top-level item of a program, not a step";

/// The stages of a pipeline: the items of the first one and the stages after it; none where
/// `first` is empty.
#[derive(Clone, Copy)]
pub(crate) struct Stages<'s> {
    first: &'s [Syn<'s>],
    rest: &'s [Stage<'s>],
}

impl<'s> Stages<'s> {
    pub(crate) fn of(p: &'s Pipeline<'s>) -> Stages<'s> {
        Stages { first: &p.stages[0].items, rest: &p.stages[1..] }
    }

    pub(crate) fn len(&self) -> usize {
        if self.first.is_empty() { 0 } else { 1 + self.rest.len() }
    }

    pub(crate) fn get(&self, i: usize) -> Option<&'s [Syn<'s>]> {
        match i {
            0 => Some(self.first).filter(|f| !f.is_empty()),
            i => self.rest.get(i - 1).map(|s| &s.items[..]),
        }
    }

    pub(crate) fn at(&self, i: usize) -> &'s [Syn<'s>] {
        self.get(i).expect("a stage")
    }

    /// The stages from the one at `i` on.
    pub(crate) fn from(&self, i: usize) -> Stages<'s> {
        match i {
            0 => *self,
            i if i > self.rest.len() => Stages { first: &[], rest: &[] },
            i => Stages { first: &self.rest[i - 1].items, rest: &self.rest[i..] },
        }
    }
}

fn unimplemented(s: &Sig) -> String {
    format!("{s} is declared but nothing implements it")
}

pub(crate) fn seq_of(mut stages: Vec<Pipe>) -> Pipe {
    if stages.len() == 1 { stages.pop().unwrap() } else { Pipe::Seq(stages.into()) }
}
/// The function variables bound so far and their types, in order; a name bound again is in it
/// again.
#[derive(Clone, Default)]
pub(crate) struct FnVars {
    /// Each with whether it is seen: a name of a pattern is not, after its branch.
    list: Vec<(Sym, Ty, bool)>,
    /// By name, the places in `list` where it is seen.
    at: crate::hash::FastMap<Sym, Vec<usize>>,
    /// Where each of `list` is bound.
    written: Vec<Option<crate::parse::source::Written>>,
}

impl PartialEq for FnVars {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
    }
}

impl FnVars {
    pub(crate) fn push(&mut self, f: (Sym, Ty), at: Option<crate::parse::source::Written>) {
        self.at.entry(f.0).or_default().push(self.list.len());
        self.list.push((f.0, f.1, true));
        self.written.push(at);
    }

    pub(crate) fn truncate(&mut self, n: usize) {
        self.written.truncate(n);
        while self.list.len() > n {
            let (f, _, seen) = self.list.pop().expect("a function variable");
            if seen {
                self.drop_last(f);
            }
        }
    }

    fn drop_last(&mut self, f: Sym) {
        let at = self.at.get_mut(&f).expect("a function variable's places");
        at.pop();
        if at.is_empty() {
            self.at.remove(&f);
        }
    }

    /// Ends a branch whose function variables start at `start`: those named `own`, the names of
    /// its pattern, are no longer seen.
    pub(crate) fn end_branch(&mut self, start: usize, own: &[Sym]) {
        for f in own {
            while let Some(&i) = self.at.get(f).and_then(|at| at.last())
                && i >= start
            {
                self.list[i].2 = false;
                self.drop_last(*f);
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&Sym, &Ty)> {
        self.list.iter().filter(|(_, _, seen)| *seen).map(|(f, t, _)| (f, t))
    }

    /// The type of the last binding of `f` among the first `before`.
    pub(crate) fn latest(&self, f: Sym, before: usize) -> Option<&Ty> {
        self.last_of(f, before).map(|i| &self.list[i].1)
    }

    /// Where the last binding of `f` among the first `before` is written.
    pub(crate) fn place(&self, f: Sym, before: usize) -> Option<&crate::parse::source::Written> {
        self.last_of(f, before).and_then(|i| self.written[i].as_ref())
    }

    fn last_of(&self, f: Sym, before: usize) -> Option<usize> {
        let at = self.at.get(&f)?;
        let k = at.partition_point(|&i| i < before);
        k.checked_sub(1).map(|k| at[k])
    }
}

impl IntoIterator for FnVars {
    type Item = (Sym, Ty);
    type IntoIter = std::vec::IntoIter<(Sym, Ty)>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.into_iter().filter(|(_, _, seen)| *seen).map(|(f, t, _)| (f, t)).collect::<Vec<_>>().into_iter()
    }
}

pub(crate) struct Elab<'a> {
    pub(crate) toks: &'a [Token<'a>],
    /// The text `toks` are lexed from.
    pub(crate) src: &'a str,
    pub(crate) defs: &'a Defs,
    /// The names of `defs` expanded.
    pub(crate) used: Vec<Sym>,
    /// The parameters of the function whose body is read, each with the type written for it.
    pub(crate) params: Vec<(Sym, Option<Ty>)>,
    pub(crate) places: crate::hash::Places<Sym>,
    /// The value variables bound so far in the text, which a name reads as its value; the
    /// check gives each its type.
    pub(crate) values: super::scope::Values,
    /// The function variables bound so far in the text (`f:num->num = inc`) and their types.
    pub(crate) fns: FnVars,
    /// How many of `fns` the top-level items before bound, which a later item replaces only
    /// with a function value of the same type.
    pub(crate) earlier_fns: usize,
    /// Reading the top level of a statement, outside parentheses.
    pub(crate) top: bool,
    /// The names the assignments of the item read bind, anywhere in it: a name that names
    /// nothing else is a local variable only where one of them binds it.
    pub(crate) assigned: crate::hash::ListSet<Sym>,
    /// The names the branches of `case` being read bind, each renamed apart from all others.
    pub(crate) apart: Apart,
    /// Where the innermost step being read is written.
    pub(crate) here: Option<crate::parse::source::Written>,
}

/// Names renamed apart, latest last, with the latest renaming of each name at hand.
#[derive(Default)]
pub(crate) struct Apart {
    list: Vec<Sym>,
    by: crate::hash::FastMap<Sym, Vec<Name>>,
}

impl Apart {
    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    pub(crate) fn push(&mut self, n: Sym, to: Name) {
        self.list.push(n);
        self.by.entry(n).or_default().push(to);
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        while self.list.len() > len {
            let n = self.list.pop().expect("a name");
            let v = self.by.get_mut(&n).expect("a renamed name");
            v.pop();
            if v.is_empty() {
                self.by.remove(&n);
            }
        }
    }

    fn of(&self, n: Sym) -> Option<Name> {
        self.by.get(&n).and_then(|v| v.last().copied())
    }
}

/// The local variables the top-level statements of a program bound so far, which the later
/// ones read.
#[derive(Clone, Default)]
pub(crate) struct TopNames {
    values: super::scope::Values,
    /// The types of the local variables and of the value by the check of the statements before.
    pub(crate) types: super::judge::TopTypes,
    fns: FnVars,
    /// The sequence the statements are steps of (`Top::seq`).
    pub(crate) seq: usize,
}

impl TopNames {
    /// The start of the sequence `seq`: no local variables and no previous output.
    pub(crate) fn start(seq: usize) -> TopNames {
        TopNames { seq, ..TopNames::default() }
    }

    /// What `f` reads with `p` after the statements so far, the local variables it binds added to theirs,
    /// and the names it uses.
    fn read<R>(&mut self, mut p: Elab, f: impl FnOnce(&mut Elab) -> Result<R, CheckError>) -> Result<(R, Vec<Sym>), CheckError> {
        std::mem::swap(&mut p.values, &mut self.values);
        std::mem::swap(&mut p.fns, &mut self.fns);
        p.earlier_fns = p.fns.len();
        p.top = true;
        let r = f(&mut p);
        (self.values, self.fns) = (p.values, p.fns);
        Ok((r?, p.used))
    }

    /// Forgets the local variables but the first `values` and `fns`.
    fn forget(&mut self, values: super::scope::Mark, fns: usize) {
        self.values.truncate(values);
        self.fns.truncate(fns);
    }

    /// Whether `n` is a value variable of the statements so far.
    pub(crate) fn has_value(&self, n: Sym) -> bool {
        self.values.has(&n)
    }

    /// The error of `item`, lexed as `toks`, where it is a `def` whose name a local variable of
    /// the statements so far has. A `@junction` or `@convert` def is under no name a program writes.
    pub(crate) fn takes_name(&self, item: &str, toks: &[Token<'_>]) -> Option<CheckError> {
        let (h, _) = crate::parse::reader::head_at(toks, item).filter(|(h, _)| h.role.is_none())?;
        let f = crate::parse::names::written_full(h.name);
        let has = self.has_value(f.name) || self.fns.latest(f.name, usize::MAX).is_some();
        (f.module == crate::parse::names::own() && has).then(|| CheckError::about(h.places.first(), super::defs::variable_name(&h)))
    }

    /// The local variables of the statements so far, each with whether it is a function variable.
    pub(crate) fn names(&self) -> Vec<(Sym, bool)> {
        let values = self.values.seen().into_iter().map(|n| (n, false));
        values.chain(self.fns.iter().map(|(n, _)| (*n, true))).collect()
    }

    /// Where the function variable `n` of the statements so far is bound last.
    pub(crate) fn fn_place(&self, n: Sym) -> Option<&crate::parse::source::Written> {
        self.fns.place(n, usize::MAX)
    }

    /// The type of the function variable `n` of the statements so far by their check.
    pub(crate) fn fn_type(&self, n: Sym) -> Option<&Ty> {
        self.types.locals.iter().find(|(m, t)| matches!(t, Ty::Fn(..)) && *m == Name::from(n)).map(|(_, t)| t)
    }
}

impl<'a> Elab<'a> {
    pub(crate) fn new(toks: &'a [Token<'a>], src: &'a str, defs: &'a Defs) -> Elab<'a> {
        Elab {
            toks,
            src,
            defs,
            used: Vec::new(),
            params: Vec::new(),
            places: Default::default(),
            values: Default::default(),
            fns: FnVars::default(),
            earlier_fns: 0,
            top: false,
            assigned: Default::default(),
            apart: Apart::default(),
            here: None,
        }
    }

    /// The error that `n` names nothing here, with the nearest of the names this position sees
    /// (functions, tags, global variables, parameters and local variables) it may be a typo of.
    fn unknown_name(&self, n: Sym) -> String {
        if n == Sym::UNDERSCORE {
            return super::defs::BLANK_READ.into();
        }
        let mut known: Vec<&str> = names().chain(crate::interp::vars::var_names()).collect();
        known.extend(self.defs.names().map(Sym::as_str));
        crate::parse::names::with(|s| known.extend(s.tags.keys().map(|k| k.name.as_str())));
        known.extend(self.params.iter().map(|(p, _)| p.as_str()));
        let seen = self.values.seen();
        known.extend(seen.iter().map(|v| v.as_str()).chain(self.fns.iter().map(|(f, _)| f.as_str())));
        super::warn::unknown(format!("unknown name {n}"), &n, known)
    }

    /// Whether an assignment of the item read binds `n`.
    fn assigned_here(&self, n: Sym) -> bool {
        self.assigned.has(&n)
    }

    /// Where the item `x` is written.
    pub(crate) fn at(&self, x: &Syn) -> super::ast::At {
        self.src.get(x.start as usize..x.end as usize).map_or_else(Default::default, |w| super::ast::At::of(crate::parse::source::written(w)))
    }

    /// Where the pipeline `pl` is written, from its first item to its last.
    pub(crate) fn pipeline_at(&self, pl: &Pipeline) -> super::ast::At {
        let first = pl.stages.first().and_then(|s| s.items.first());
        let last = pl.stages.last().and_then(|s| s.items.last());
        match (first, last) {
            (Some(a), Some(b)) => self.src.get(a.start as usize..b.end as usize).map_or_else(Default::default, |w| super::ast::At::of(crate::parse::source::written(w))),
            _ => Default::default(),
        }
    }

    pub(crate) fn tok(&self, i: usize) -> String {
        show_tok(self.toks.get(i).map(|t| &t.tok))
    }

    /// The error `e` about the item `x`.
    pub(crate) fn about(&self, x: &Syn, e: impl Into<CheckError>) -> CheckError {
        e.into().at(self.at(x).get())
    }

    /// Where the `k`th name `n` the item `x` writes before `rhs` is written.
    pub(crate) fn name_before(&self, x: &Syn, rhs: &Syn, n: Sym, k: usize) -> Option<crate::parse::source::Written> {
        let mut names = self.toks.iter().filter(|t| t.start >= x.start && t.start < rhs.start).filter(|t| matches!(t.tok, crate::parse::lexer::Tok::Name(w) if w == n.as_str()));
        names.nth(k).and_then(|t| self.src.get(t.start as usize..t.end as usize)).map(crate::parse::source::written)
    }

    /// The text of the token `i`, where it is a name.
    pub(crate) fn tok_text(&self, i: usize) -> Option<&str> {
        match self.toks.get(i)?.tok {
            crate::parse::lexer::Tok::Name(w) => Some(w),
            _ => None,
        }
    }

    /// The error `e` about the token `i`.
    pub(crate) fn about_tok(&self, i: usize, e: impl Into<CheckError>) -> CheckError {
        let w = self.toks.get(i).and_then(|t| self.src.get(t.start as usize..t.end as usize));
        e.into().at(w.map(crate::parse::source::written).as_ref())
    }

    /// The error for items left after a step: past the end of a top-level statement, or
    /// before the `)`.
    fn leftover(&self, x: &Syn) -> String {
        match self.top {
            true => self.loose_prefix(x).unwrap_or_else(|| format!("unexpected {} after the pipeline", self.tok(x.at))),
            false => self.loose_prefix(x).unwrap_or_else(|| format!("expected ), found {}", self.tok(x.at))),
        }
    }

    fn one_item(&self, s: &[Syn]) -> Result<(), CheckError> {
        match s.get(1) {
            Some(x) => Err(self.about(x, self.leftover(x))),
            None => Ok(()),
        }
    }

    /// The error for the item `x` where it is a prefix operator written after an operand with
    /// white space before it only (`loose_prefix`).
    pub(crate) fn loose_prefix(&self, x: &Syn) -> Option<String> {
        let Node::Ops(parts) = &x.node else { return None };
        crate::parse::reader::loose_prefix(parts, &|at| crate::parse::reader::item_text(self.toks, self.src, at))
    }

    /// `f` read inside parentheses.
    pub(crate) fn inside<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let top = std::mem::replace(&mut self.top, false);
        let r = crate::interp::eval::deep(|| f(self));
        self.top = top;
        r
    }

    /// The position of the parameter `n`.
    pub(crate) fn param(&self, n: Sym) -> Option<usize> {
        self.places.of(&self.params, |(p, _)| *p, n)
    }

    /// The parameter `n` read.
    pub(crate) fn param_read(&self, n: Sym) -> Option<Pipe> {
        self.param(n).map(|i| Pipe::Var(Slot::Param(i, n.into(), Cell::new()), Default::default()))
    }

    /// Whether `n` is a value variable bound before in the text, or a global variable that
    /// holds no number.
    pub(crate) fn value_var(&self, n: Sym) -> bool {
        self.values.has(&n) || var_index(n).is_some()
    }

    /// Whether `n` names no variable, function, definition or word of the language.
    pub(crate) fn unknown(&self, n: Sym) -> bool {
        !(self.defs.contains_key(n) || known_name(n) || resolve(n).is_some() || ["def", "extern", "case", "type"].contains(&n.as_str()))
    }

    /// Whether `n` is a parameter or a name of the pattern of a branch being read.
    pub(crate) fn own_local(&self, n: Sym) -> bool {
        self.param(n).is_some() || self.apart.of(n).is_some()
    }

    /// The global variable an assignment of `n` assigns: the variable `n` names where no parameter
    /// or local variable does; none where it names a function of an opened module, which a local hides.
    pub(crate) fn assigned_var(&self, n: Sym) -> Option<usize> {
        if self.own_local(n) || self.values.has(&n) {
            return None;
        }
        let global = |f: crate::sym::Full| crate::interp::vars::position(f).is_some_and(crate::interp::vars::is_defined);
        let named = crate::parse::names::with(|s| s.named(n));
        named.into_iter().any(global).then(|| var_index(n)).flatten()
    }

    /// The local variable `n` here.
    pub(crate) fn local(&self, n: Sym) -> Name {
        self.apart.of(n).unwrap_or_else(|| n.into())
    }

    /// The global variable `n` read where there is one, else the local variable `n`.
    pub(crate) fn name_read(&self, n: Sym) -> Pipe {
        match var_index(n).filter(|_| !self.values.has(&n)) {
            Some(i) => Pipe::global(i),
            None => Pipe::Var(Slot::Local(self.local(n), Holds::Value), Default::default()),
        }
    }

    /// The type of the function variable `n` bound before in the text.
    pub(crate) fn fn_var(&self, n: Sym) -> Option<Ty> {
        self.fns.latest(n, usize::MAX).cloned()
    }

    /// The function variable `n` read.
    pub(crate) fn fn_read(&self, n: Sym) -> Pipe {
        let t = self.fn_var(n).expect("a function variable");
        Pipe::Var(Slot::Local(self.local(n), Holds::Fn(t, Cell::new())), Default::default())
    }

    /// The call of `f`, a parameter or a function variable, with the arguments `xs`; `ty`, the type
    /// written for it.
    fn value_call(&mut self, x: Slot, ty: Option<Ty>, xs: &[Syn]) -> Result<Pipe, CheckError> {
        let most = ty.as_ref().filter(|t| t.is_function()).map(|t| t.params_of().0.len());
        let mut args = Vec::new();
        for y in xs {
            if let (Some(n), Some(t)) = (most, &ty)
                && args.len() == n
            {
                return Err(self.about(y, self.loose_prefix(y).unwrap_or_else(|| format!("{} takes {n} argument{}: it is {t}", super::ast::show(&Pipe::Var(x.clone(), Default::default())), if n == 1 { "" } else { "s" }))));
            }
            args.push(self.stage(y)?);
        }
        Ok(Pipe::Apply(x, args.into()))
    }

    /// The signature of the function `n` defined.
    pub(crate) fn sig_named(&self, n: Sym) -> &'a Sig {
        let defs: &'a Defs = self.defs;
        &defs[n].sig
    }

    /// An error where `n` cannot be a local variable: a parameter, a word of the language, or, but for a
    /// name of a pattern, the name of a function or definition of this module.
    pub(crate) fn local_name(&self, n: Sym) -> Result<(), CheckError> {
        if n.contains('.') {
            return Err(format!("a local name has no '.': {n}").into());
        }
        if self.param(n).is_some() {
            return Err(format!("parameter {n} cannot be assigned").into());
        }
        let own = self.apart.of(n).is_none() && crate::parse::names::own_has(n);
        if own && self.defs.contains_key(n) {
            return Err(format!("{n} is a function defined by def and cannot be assigned").into());
        }
        if super::defs::reserved(&n) {
            return Err(format!("{n} is a word of the language and cannot be assigned").into());
        }
        if own {
            return Err(assignable(n).err().unwrap_or_else(|| format!("{n} cannot be assigned").into()));
        }
        crate::parse::names::hide(n);
        Ok(())
    }

    /// What kind of local variable `n` is bound as so far in the text.
    pub(crate) fn local_kind(&self, n: Sym) -> Option<&'static str> {
        self.other_kind(n, "")
    }

    /// What kind of local variable other than `kind` `n` is bound as so far in the text.
    fn other_kind(&self, n: Sym, kind: &str) -> Option<&'static str> {
        let kinds = [
            ("value", self.values.has(&n)),
            ("function", self.fn_var(n).is_some()),
        ];
        kinds.into_iter().find(|(k, has)| *has && *k != kind).map(|(k, _)| k)
    }

    /// `n = f`: the function value `f` of type `ty` bound to the local variable `n`.
    fn bind_fn(&mut self, n: Sym, f: Pipe, ty: Ty) -> Result<Pipe, CheckError> {
        if let Some(k) = self.other_kind(n, "function") {
            return Err(format!("{n} is a {k} variable, so it cannot hold a function value").into());
        }
        self.local_name(n)?;
        if let Some(was) = self.fns.latest(n, self.earlier_fns)
            && !super::solve::unifiable(was, &ty)
        {
            return Err(replaced_kind(&n, self.fns.place(n, self.earlier_fns), &Holds::Fn(was.clone(), Cell::new()).what(), &Holds::Fn(ty, Cell::new()).what()).into());
        }
        self.fns.push((n, ty.clone()), self.here.clone());
        Ok(Pipe::Bind(Slot::Local(self.local(n), Holds::Fn(ty, Cell::new())), f.into(), Cell::new(), None))
    }

    /// `n = p`: the value of `p` bound to the value variable `n`, the type `ty` written for it.
    pub(crate) fn bind(&mut self, n: Sym, ty: Option<Ty>, p: Pipe) -> Result<Pipe, CheckError> {
        self.bind_as(n, ty, p, false)
    }

    /// `bind`, where `own` tells that `n` is a name of the pattern of a branch of `case`.
    pub(crate) fn bind_as(&mut self, n: Sym, ty: Option<Ty>, p: Pipe, own: bool) -> Result<Pipe, CheckError> {
        if let Some(k) = self.other_kind(n, "value") {
            return Err(format!("{n} is a {k} variable, so it cannot hold the value {} gives", stage(&p)).into());
        }
        self.local_name(n)?;
        if own {
            self.values.push_own(n);
        } else if !self.values.has(&n) {
            self.values.push(n);
        }
        Ok(Pipe::Bind(Slot::Local(self.local(n), Holds::Value), p.into(), Default::default(), ty.map(Arc::new)))
    }

    /// The call of the function `n` defined with `args`.
    pub(crate) fn call_of(&mut self, n: Sym, args: Vec<Pipe>) -> Pipe {
        self.used.push(n);
        let def = self.defs[n].def.as_ref().expect("every name a definition defines has its function");
        Pipe::App(Fun::Def(Arc::new(Call::new(def))), args.into())
    }

    /// A pipeline, which gives what its last step gives.
    pub(crate) fn pipe(&mut self, ss: Stages) -> Result<Pipe, CheckError> {
        Ok(seq_of(self.stages(ss, Vec::new())?))
    }

    /// A pipeline in parentheses, which gives what its last step gives, or the change of one field.
    fn paren_pipe(&mut self, pl: &Pipeline) -> Result<Pipe, CheckError> {
        if sets_field(pl) {
            return self.change(std::slice::from_ref(pl));
        }
        Ok(seq_of(self.inside(|e| e.stages(Stages::of(pl), Vec::new()))?))
    }

    /// The stages of a pipeline whose first `stages` are elaborated already.
    pub(crate) fn stages(&mut self, ss: Stages, mut stages: Vec<Pipe>) -> Result<Vec<Pipe>, CheckError> {
        for i in 0..ss.len() {
            let s = ss.at(i);
            stages.push(self.stage(&s[0])?);
            self.one_item(s)?;
        }
        Ok(stages)
    }

    /// The item `x`: a step, an argument or the right side of an assignment, whichever the place takes.
    pub(crate) fn stage(&mut self, x: &Syn) -> Result<Pipe, CheckError> {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.stage(x));
        }
        let at = self.at(x);
        let outer = std::mem::replace(&mut self.here, at.get().cloned());
        let failed = crate::parse::names::lookup_failed();
        let r = self.stage_in(x);
        self.here = outer;
        // A lookup error met here is about this step, whatever the step made of the name.
        let r = match (!failed).then(crate::parse::names::take_lookup_failure).flatten() {
            Some(e) => Err(e.into()),
            None => r,
        };
        match r {
            // An assignment in parentheses is where its name or pattern is written.
            Ok(p) if matches!(x.node, Node::Paren(_)) && matches!(p, Pipe::Bind(..) | Pipe::Unpack(..)) && p.at().is_some() => Ok(p),
            Ok(p) => Ok(p.placed(at)),
            Err(e) => Err(e.at(at.get())),
        }
    }

    fn stage_in(&mut self, x: &Syn) -> Result<Pipe, CheckError> {
        match &x.node {
            Node::Assign(Lhs::Name(n), rhs) => return self.assign(*n, None, rhs),
            Node::Assign(Lhs::Typed(n, t), rhs) => return self.typed_bind(*n, t, rhs),
            Node::Assign(Lhs::Names(ns), rhs) => return self.unpack(x, ns, rhs),
            Node::Assign(Lhs::Field(n), _) => return Err(format!("write .{n} = ... in parentheses: (.{n} = ...)").into()),
            Node::Assign(Lhs::Pattern(x), rhs) => {
                return match x.bound() {
                    Ok(Bound::Names(ref bs)) => self.unpack(x, bs, rhs),
                    Ok(Bound::Name(..)) => Err(NO_ASSIGN.into()),
                    Err(_) if !matches!(x.node, Node::Tuple(_)) => Err(NO_ASSIGN.into()),
                    Err(at) => Err(self.about_tok(at, crate::parse::reader::no_name(&self.tok(at)))),
                };
            }
            _ => {}
        }
        self.stage_of(x)
    }

    fn stage_of(&mut self, x: &Syn) -> Result<Pipe, CheckError> {
        match &x.node {
            Node::Tuple(_) => self.tuple_literal(x),
            Node::Bracket(open, ps) => self.bracket_literal(x, *open, ps),
            Node::Name(n) => self.name_step(*n),
            Node::Paren(_) => self.inside(|e| e.paren_step(x)),
            Node::Ops(parts) => self.stage(&*arranged(parts, self.toks, self.src, &|at| crate::parse::reader::item_text(self.toks, self.src, at))?),
            Node::Applied { sym, prefix: false, operands } => self.infix(*sym, operands),
            Node::Applied { sym, prefix: true, operands } => {
                let o = crate::parse::lexer::prefix_sym(*sym);
                match &operands[0].node {
                    Node::Num(n) if self.reads_signed(o, n)? => Ok(Pipe::Lit(number(n, &self.src[x.start as usize..x.end as usize], true)?)),
                    _ => self.infix(o, operands),
                }
            }
            Node::Num(n) => Ok(Pipe::Lit(number(n, n.written, false)?)),
            Node::Str(t) => Ok(Pipe::Lit(string(t)?)),
            Node::Field(n) => self.field_call(*n, &[]),
            Node::Typed(n, t) => Err(format!("expected = after {n}:{}: a type is written after a name where it binds a variable", t.text()).into()),
            _ => Err(format!("expected a name or (, found {}", self.tok(x.at)).into()),
        }
    }

    /// The name `n` written alone.
    fn name_step(&mut self, n: Sym) -> Result<Pipe, CheckError> {
        self.no_dotted(n)?;
        if let Some(p) = self.param_read(n) {
            return Ok(p);
        }
        if self.fn_var(n).is_some() {
            return Ok(self.fn_read(n));
        }
        if !self.values.has(&n) {
            match self.by_types(n, 0)? {
                Some(Ok(w)) => return self.name_step(w),
                Some(Err(all)) => return self.open_call(n, all, &[]),
                None => {}
            }
        }
        if self.value_var(n) || self.unknown(n) && self.assigned_here(n) {
            return Ok(self.name_read(n));
        }
        if let Some(d) = self.defs.get(n) {
            if d.sig.params.iter().any(|p| p.rep == Rep::Many) {
                return Err(format!("{n} needs parentheses: ({n} ...); {}", d.sig).into());
            }
            return Ok(self.call_of(n, Vec::new()));
        }
        match get(n).filter(|s| !s.is_op()) {
            Some(s) => built(&s, Vec::new()),
            None if n == "extern" => Err(NO_EXTERN.into()),
            None => Err(self.unknown_name(n).into()),
        }
    }

    /// A step in parentheses: a call, or a pipeline.
    fn paren_step(&mut self, x: &Syn) -> Result<Pipe, CheckError> {
        let Some(st) = x.head_stage() else { return self.paren_pipe(x.paren().expect("no tuple")) };
        let (head, args) = (&st.items[0], &st.items[1..]);
        let n = match &head.node {
            Node::Assign(Lhs::Name(_) | Lhs::Typed(..), _) => return self.pipe(Stages::of(x.paren().unwrap())),
            Node::Name(n) if *n == "case" => return self.case_form(x),
            Node::Field(n) => return self.field_call(*n, args),
            Node::Name(n) => *n,
            _ => return self.paren_pipe(x.paren().unwrap()),
        };
        self.no_dotted(n).map_err(|e| self.about(head, e))?;
        let n = match self.param(n).is_some() || self.fn_var(n).is_some() || self.values.has(&n) {
            true => n,
            false => match self.by_types(n, args.len()).map_err(|e| self.about(head, e))? {
                Some(Ok(w)) => w,
                Some(Err(all)) => return self.open_call(n, all, args),
                None => n,
            },
        };
        if !crate::parse::names::lookup_failed()
            && resolve(n).is_none()
            && let Some(e) = crate::parse::names::take_lookup_failure()
        {
            return Err(self.about(head, e));
        }
        let p = match () {
            _ if let Some(t) = self.param(n).and_then(|i| self.params[i].1.as_ref()).filter(|t| !t.is_function() && (t.is_hole() || args.is_empty())) => match args.is_empty() {
                true => return self.paren_pipe(x.paren().expect("no tuple")),
                false => return Err(self.about(head, format!("parameter {n}:{t} is a value, which takes no arguments: write {n} alone, or {n}:_->_ for a function"))),
            },
            _ if let Some(i) = self.param(n) => {
                self.value_call(Slot::Param(i, n.into(), Cell::new()), self.params[i].1.clone(), args)?
            }
            _ if let Some(t) = self.fn_var(n) => self.value_call(Slot::Local(self.local(n), Holds::Fn(t.clone(), Cell::new())), Some(t), args)?,
            _ if self.values.has(&n) && args.is_empty() => return self.paren_pipe(x.paren().expect("no tuple")),
            _ if self.value_var(n) && !args.is_empty() => {
                return Err(self.about(head, match var_index(n).filter(|_| !self.values.has(&n)) {
                    Some(_) => format!("{n} is a global variable, which holds a value and takes no arguments: write {n} alone"),
                    None => format!("{n} is a value variable, which takes no arguments: write {n} alone; a variable holds a function where a function type is written for it ({n}:A->B)"),
                }));
            }
            _ if self.defs.contains_key(n) => self.def_call(n, args)?,
            _ if n == "import" => return Err(self.about(head, NO_IMPORT)),
            _ => match get(n) {
                Some(s) => self.call(&s, args)?,
                None => return self.paren_pipe(x.paren().unwrap()),
            },
        };
        Ok(p)
    }

    /// Where several opened modules have the name `n`, written without a module, and this module and the
    /// local names do not, and all of them are functions: the full name of the one that takes `k`
    /// arguments, or all those that do, which the check chooses among (`docs/evaluation.md` section 3.7).
    fn by_types(&self, n: Sym, k: usize) -> Result<Option<Result<Sym, Vec<Fun>>>, CheckError> {
        let Some(all) = crate::parse::names::several(n) else { return Ok(None) };
        let Some(funs) = all.iter().map(|f| self.function_named(*f)).collect::<Option<Vec<Fun>>>() else { return Ok(None) };
        if let Some((f, x)) = all.iter().zip(&funs).find_map(|(f, g)| untyped(g).map(|x| (f, x))) {
            let names = all.iter().map(Full::to_string).collect();
            return Err(format!("{n} is {}; {f} has a parameter with no written type ({x}), so the types do not choose between them: write the full name, or the type of {x} in {}", super::ast::listed(names, " and "), f.module).into());
        }
        let (none, some): (Vec<usize>, Vec<usize>) = (0..funs.len()).partition(|i| funs[*i].sig().gives_nothing());
        if !none.is_empty() && !some.is_empty() {
            let names = all.iter().map(Full::to_string).collect();
            let verb = if none.len() == 1 { "gives" } else { "give" };
            let none = super::ast::listed(none.iter().map(|i| all[*i].to_string()).collect(), " and ");
            return Err(format!("{n} is {}; {none} {verb} no value and the others one, so the types do not choose between them: write the full name", super::ast::listed(names, " and ")).into());
        }
        let (fit, out): (Vec<usize>, Vec<usize>) = (0..funs.len()).partition(|i| takes(funs[*i].sig(), k));
        match fit[..] {
            [] => {
                let why = out.iter().map(|i| format!("{} takes {}, and it gets {k}", super::ast::candidate(&funs[*i]), count(funs[*i].sig())));
                Err(super::ast::fits_none(n, why.collect()).into())
            }
            [i] => Ok(Some(Ok(Sym::of(&all[i].to_string())))),
            _ => Ok(Some(Err(fit.into_iter().map(|i| funs[i].clone()).collect()))),
        }
    }

    /// The function the full name `f` names, where it is a `def` or an `extern` declaration: not a global
    /// variable, a tag, a method of a trait or an operator.
    fn function_named(&self, f: Full) -> Option<Fun> {
        if crate::interp::vars::position(f).is_some_and(crate::interp::vars::is_defined) {
            return None;
        }
        if let Some(d) = self.defs.get_full(f) {
            let def = d.def.as_ref()?;
            return (def.sig.op.is_none() && def.role.is_none() && !def.method).then(|| Fun::Def(Arc::new(Call::new(def))));
        }
        if crate::types::sums::ctor_of(f).is_some() || crate::parse::names::with(|s| s.methods.contains_key(&f)) || crate::host::builtins::converts_literals(f) {
            return None;
        }
        let b = crate::host::builtins::index(f).and_then(|_| crate::host::builtins::builtin(f))?;
        (!b.sig.is_op() && !matches!(b.imp, crate::host::builtins::Impl::Missing)).then_some(Fun::Builtin(b))
    }

    /// The call of the name `n`, one of the functions `all`, with the arguments `xs`, which the check
    /// chooses among.
    fn open_call(&mut self, n: Sym, all: Vec<Fun>, xs: &[Syn]) -> Result<Pipe, CheckError> {
        let mut args = Vec::with_capacity(xs.len());
        for (k, x) in xs.iter().enumerate() {
            let step = all.iter().all(|f| f.sig().param(k).is_some_and(|p| matches!(p.ty, Ty::Fn(..))));
            if matches!(&x.node, Node::Assign(lhs, _) if !matches!(lhs, Lhs::Field(_))) && !step {
                return Err(self.about(x, NO_ASSIGN));
            }
            args.push(self.stage(x)?);
        }
        for f in &all {
            no_zero(&Pipe::App(f.clone(), args.clone().into()))?;
        }
        Ok(Pipe::App(Fun::Open(Arc::new(super::ast::OpenName::new(n, all))), args.into()))
    }

    /// The signature of the function `n` defined as errors write it, with its constraints.
    fn shown_sig(&self, n: Sym) -> std::borrow::Cow<'a, Sig> {
        let sig = self.sig_named(n);
        match self.defs[n].def.as_ref().map(|f| f.wheres.get()).filter(|w| !w.is_empty()) {
            Some(wheres) => std::borrow::Cow::Owned(Sig { wheres, ..sig.clone() }),
            None => std::borrow::Cow::Borrowed(sig),
        }
    }

    /// A top-level statement: its steps, each with what it gives.
    fn statement(&mut self, pl: &Pipeline) -> Result<Vec<Top>, CheckError> {
        let ss = Stages::of(pl);
        let x = &ss.at(0)[0];
        if let (Node::Name(n), 1, 1) = (&x.node, ss.len(), ss.at(0).len())
            && self.fn_var(*n).is_some()
        {
            return Ok(vec![Top { pipe: std::sync::Arc::new(self.fn_read(*n)), gives: Gives::Fn, defines: false, run: true, seq: 0, joins: false, at: None }]);
        }
        Ok(self.stages(ss, Vec::new())?.into_iter().map(Top::step).collect())
    }

    /// `n = ...` or `n:ty = ...`, `ty` no function type.
    pub(crate) fn assign(&mut self, n: Sym, ty: Option<Ty>, rhs: &Syn) -> Result<Pipe, CheckError> {
        if self.param(n).is_some() {
            return Err(format!("parameter {n} cannot be assigned").into());
        }
        if let Some(d) = self.defs.get(n).filter(|d| d.run && !self.own_local(n) && crate::parse::names::own_has(n)) {
            return Err(format!("{n} is a function and cannot be assigned: {}", d.sig).into());
        }
        let global = self.assigned_var(n);
        let shown = global.map_or_else(|| n.to_string(), |i| crate::interp::vars::var(i).shown());
        let had = global.and_then(crate::interp::vars::type_of);
        if let (Some(had), Some(t)) = (&had, &ty)
            && !super::solve::unifiable(had, t)
        {
            return Err(holds_other(&shown, had, t).into());
        }
        let p = self.stage(rhs)?;
        match global {
            Some(_) => Ok(Pipe::assign(assignable(n)?, ty, p)),
            None => self.bind(n, ty, p),
        }
    }

    /// `n:t = rhs`: a function variable where `t` is a function type, else a value.
    fn typed_bind(&mut self, n: Sym, t: &crate::parse::syntax::TypeToks, rhs: &Syn) -> Result<Pipe, CheckError> {
        let ty = Ty::read(t).map_err(|e| e.map(|e| format!("{n}:{} = ...: {e}", t.text())))?;
        if !ty.is_function() {
            return self.assign(n, Some(ty), rhs);
        }
        if let Some(i) = self.assigned_var(n) {
            let had = crate::interp::vars::type_of(i).map_or_else(|| "a value".to_string(), |t| t.to_string());
            return Err(format!("{} holds {had}, so it cannot be bound to {ty}", crate::interp::vars::var(i).shown()).into());
        }
        let f = self.stage(rhs)?;
        self.bind_fn(n, f, ty)
    }

    /// The arguments `xs` of a call of the function `n` of the signature `s`, which errors write
    /// `shown`. One it lacks, the value before the call or the function value of it fills.
    fn args(&mut self, n: Sym, s: &Sig, shown: &dyn std::fmt::Display, xs: &[Syn]) -> Result<Vec<Pipe>, CheckError> {
        let arity = || format!("{n} takes {}: {shown}", s.arity());
        let open = self.defs.get_full(s.full_name()).and_then(|d| d.def.as_ref()).is_some_and(|d| d.open);
        let mut args = Vec::new();
        for x in xs {
            let Some(p) = s.param(args.len()) else {
                return Err(self.about(x, self.loose_prefix(x).unwrap_or_else(arity)));
            };
            if let Some(p) = self.by_fields(n, s, x)? {
                args.push(p);
                continue;
            }
            // An assignment is a step, which only a function taken runs; to a function's name it is none.
            let step = matches!(p.ty, Ty::Fn(..)) || open && matches!(p.ty, Ty::Var(_));
            let function = |y: &Syn| matches!(&y.node, Node::Assign(Lhs::Name(n) | Lhs::Typed(n, _), _) if !self.own_local(*n) && crate::parse::names::own_has(*n) && (get(*n).is_some() || self.defs.contains_key(*n)));
            if matches!(&x.node, Node::Assign(lhs, _) if !matches!(lhs, Lhs::Field(_))) && !step || function(x) || x.paren().and_then(|p| p.single()).is_some_and(function) {
                return Err(self.about(x, NO_ASSIGN));
            }
            args.push(self.stage(x)?);
        }
        let many = s.params.last().is_some_and(|p| p.rep == Rep::Many);
        if s.last.is_none() && !many && !s.gives_nothing() && args.len() < s.params.len() {
            return Err(arity().into());
        }
        Ok(args)
    }

    /// The call of the function the field `.w` is, with the arguments `xs`.
    fn field_call(&mut self, w: Sym, xs: &[Syn]) -> Result<Pipe, CheckError> {
        let f = crate::types::sums::read(w)?;
        let (name, sig) = match &f {
            Fun::Def(c) => (Sym::of(&c.def.shown()), &c.def.sig),
            Fun::Builtin(b) => (Sym::of(&b.shown()), &b.sig),
            Fun::Open(_) => unreachable!("a field is no name of a module"),
        };
        let args = self.args(name, sig, sig, xs)?;
        Ok(Pipe::App(f, args.into()))
    }

    /// `(.FIELD = VALUE, ...)` of the positions `ps`.
    #[inline(never)]
    pub(crate) fn change(&mut self, ps: &[Pipeline]) -> Result<Pipe, CheckError> {
        let mut fs = Vec::with_capacity(ps.len());
        for p in ps {
            let x = &p.stages[0].items[0];
            fs.push(match &x.node {
                Node::Assign(Lhs::Field(n), _) => *n,
                Node::Assign(Lhs::Name(n) | Lhs::Typed(n, _), _) if crate::parse::names::with(|s| !s.with_field(*n).is_empty()) => return Err(self.about(x, format!("write a field with its dot: .{n} = ..."))),
                _ => return Err(self.about(x, "every part of a change writes its field: (.FIELD = VALUE, ...)")),
            });
        }
        let b = crate::types::sums::change(&fs)?;
        let values = ps.iter().map(|p| self.inside(|e| e.position(p, true))).collect::<Result<Vec<_>, _>>()?;
        Ok(Pipe::App(Fun::Builtin(b), values.into()))
    }

    /// The error of `w` written `x.f`, `x` a parameter or a variable and `f` a field seen here.
    fn no_dotted(&self, w: Sym) -> Result<(), CheckError> {
        let Some((m, n)) = crate::parse::names::split_sym(w) else { return Ok(()) };
        let mut parts = w.split('.').map(Sym::of);
        let x = parts.next().expect("a name of several parts");
        let local = self.param(x).is_some() || self.fn_var(x).is_some() || self.value_var(x) || self.assigned_here(x);
        if !local || crate::parse::names::with(|s| s.is_loaded(m) && s.has(m, n)) {
            return Ok(());
        }
        let read = crate::parse::names::with(|s| parts.try_fold(x.to_string(), |x, f| (!s.with_field(f).is_empty()).then(|| format!("(.{f} {x})"))));
        read.map_or(Ok(()), |r| Err(format!("{w} is {n} of a module {m}: a field is read as {r}").into()))
    }

    /// The call of the built-in `s` with the arguments `xs`.
    fn call(&mut self, s: &Sig, xs: &[Syn]) -> Result<Pipe, CheckError> {
        let args = self.args(s.name, s, s, xs)?;
        let p = built(s, args)?;
        no_zero(&p)?;
        Ok(p)
    }

    /// Whether the prefix operator `o` right before the number `n` is the `-` of one literal with
    /// it (`@signed`).
    fn reads_signed(&self, o: Sym, n: &crate::parse::lexer::Number<'_>) -> Result<bool, CheckError> {
        if n.form() != crate::parse::lexer::NumForm::Integer || n.digits().starts_with("0x") || self.defs.contains_key(o) {
            return Ok(false);
        }
        let Some(b) = crate::parse::names::builtin(o) else { return Ok(false) };
        let ty = match number_binding(n)? {
            Some(Binds::Numbers(_, ty) | Binds::Suffix(.., ty)) => ty,
            _ => return Ok(false),
        };
        Ok(of_literal(&b, 0, &ty).is_some_and(|p| p.literal == Some(OfLiteral::Signed) && p.ty == ty))
    }

    /// The call of the function the operator `o` names, with the operands `xs`.
    fn infix(&mut self, o: Sym, xs: &[Rc<Syn>]) -> Result<Pipe, CheckError> {
        let args = xs.iter().map(|x| self.stage(x)).collect::<Result<Vec<_>, _>>()?;
        if self.defs.contains_key(o) {
            return Ok(self.call_of(o, args));
        }
        let b = crate::parse::names::builtin(o).ok_or_else(|| format!("unknown name {o}"))?;
        let p = Pipe::App(Fun::Builtin(b), args.into());
        no_zero(&p)?;
        Ok(p)
    }

    /// The call of the function `n` defined with the arguments `xs`.
    fn def_call(&mut self, n: Sym, xs: &[Syn]) -> Result<Pipe, CheckError> {
        let (sig, shown) = (self.sig_named(n), self.shown_sig(n));
        if xs.is_empty() && !sig.required() && !self.defs[n].def.as_ref().is_some_and(|d| d.step()) {
            return Err(format!("{n} takes {}: {shown}", sig.arity()).into());
        }
        let args = self.args(n, sig, &*shown, xs)?;
        Ok(self.call_of(n, args))
    }
}

/// The name of the first parameter of `f` with no type written, all of them where `f` is a `def`.
fn untyped(f: &Fun) -> Option<Sym> {
    let Fun::Def(c) = f else { return None };
    let d = &c.def;
    let all = d.sig.params.iter().chain(&d.sig.last);
    let mut written = d.written.iter();
    all.map(|p| (p.name, written.next().cloned().flatten())).find(|(_, t)| t.as_ref().is_none_or(Ty::is_hole)).map(|(n, _)| n)
}

/// Whether a call of the signature `s` takes `k` arguments: it has as many parameters, or a `TYPE...` one.
pub(crate) fn takes(s: &Sig, k: usize) -> bool {
    s.params.len() + usize::from(s.last.is_some()) >= k || s.params.last().is_some_and(|p| p.rep == Rep::Many)
}

/// How many arguments a call of the signature `s` takes at most.
fn count(s: &Sig) -> String {
    match s.params.len() + usize::from(s.last.is_some()) {
        1 => "1 argument".into(),
        n => format!("{n} arguments"),
    }
}

/// Whether `p` starts with `.FIELD = ...`.
pub(crate) fn sets_field(p: &Pipeline) -> bool {
    matches!(p.stages[0].items[0].node, Node::Assign(Lhs::Field(_), _))
}

/// The call of the built-in of the signature `s` with `args`.
fn built(s: &Sig, args: Vec<Pipe>) -> Result<Pipe, CheckError> {
    let b = crate::parse::names::builtin_of(s.full_name()).filter(|b| !matches!(b.imp, crate::host::builtins::Impl::Missing));
    Ok(Pipe::App(Fun::Builtin(b.ok_or_else(|| unimplemented(s))?), args.into()))
}

/// The parameter `i` of the function `b`, of the method of the implementation for `t` where `b` is
/// a method: the parameter a literal of type `t` is written for. An attribute `OfLiteral` of a
/// method's is on one of the type the trait is for (`traits::extern_method`).
fn of_literal(b: &crate::host::builtins::Builtin, i: usize, t: &crate::types::Ty) -> Option<crate::types::Param> {
    let crate::host::builtins::Impl::Method(k) = b.imp else { return b.sig.param(i).cloned() };
    let (imp, _) = crate::types::traits::find(&b.sig.wheres.first()?.1, t)?;
    match &imp.methods()[k] {
        crate::types::traits::Method::Extern { sig, .. } => sig.param(i).cloned(),
        _ => None,
    }
}

/// The error where the call `p` of a built-in writes the literal 0 for a `@nonzero` parameter.
fn no_zero(p: &Pipe) -> Result<(), CheckError> {
    let Pipe::App(Fun::Builtin(b), args) = p else { return Ok(()) };
    for (i, a) in args.iter().enumerate() {
        if let Pipe::Lit(l) = a
            && l.is_zero()
            && let Some(q) = of_literal(b, i, l.ty()).filter(|q| q.literal == Some(OfLiteral::Nonzero))
        {
            return Err(CheckError::about(a.at(), format!("{}: {} takes no literal 0 as its {}", super::ast::show(p), crate::parse::lexer::written_name(&b.name), q.name)));
        }
    }
    Ok(())
}

/// What the `(literal integer ...)` and `(literal float ...)` items seen here bind the number `n` to.
fn number_binding(n: &crate::parse::lexer::Number<'_>) -> Result<Option<Binds>, CheckError> {
    let form = n.form();
    let kind = n.suffix().map_or(LitKind::Number(form), |x| LitKind::Suffix(form, x));
    crate::parse::names::with(|s| s.literal_binding(kind).map(|b| b.map(|b| b.binds.clone())).map_err(|e| format!("{}: {e}", n.written))).map_err(CheckError::from)
}

/// The literal the number `n` is (`number_binding`), written `written`, with a `-` before its digits
/// where `minus`; one its type does not hold, or the function of its suffix refuses, is an error here.
fn number(n: &crate::parse::lexer::Number<'_>, written: &str, minus: bool) -> Result<Lit, CheckError> {
    let digits: std::borrow::Cow<str> = if minus { format!("-{}", n.digits()).into() } else { n.digits().into() };
    let w = || crate::parse::source::written(written);
    match (number_binding(n)?, n.float()) {
        (Some(Binds::Numbers(crate::parse::lexer::NumForm::Integer, ty)), _) => {
            let (bits, signed) = crate::host::registry::int_kind(&ty).unwrap_or((64, false));
            let v = crate::rt::int_literal(&digits, bits, signed, &ty.to_string()).map_err(|e| format!("{written}: {}", e.message()))?;
            Ok(Lit::Word(crate::host::registry::in_width(&ty, v), ty, w()))
        }
        (Some(Binds::Numbers(_, ty)), Some(x)) => Ok(Lit::Float(x, ty, w())),
        (Some(Binds::Suffix(_, _, f, ty)), _) => match crate::interp::exec::convert_now(f, &digits) {
            Some(Err(e)) => Err(format!("{written}: {}", e.message()).into()),
            _ => Ok(converted(&digits, f, ty, written)),
        },
        _ => Err(match n.suffix() {
            Some(s) => format!("unknown literal suffix {s} in {}", n.written).into(),
            None => format!("no (literal {} ...) is visible: {} has no type", n.form().word(), n.written).into(),
        }),
    }
}

/// The number `l`, written without a suffix, with the suffix that gives it the type `t`; `None`
/// where none does or the function of that suffix refuses it.
pub(crate) fn suffixed(l: &Lit, t: &Ty) -> Option<String> {
    let (Lit::Word(_, _, w) | Lit::Float(_, _, w)) = l else { return None };
    let w = w.as_str();
    let form = if matches!(l, Lit::Word(..)) { crate::parse::lexer::NumForm::Integer } else { crate::parse::lexer::NumForm::Float };
    let (s, f) = crate::parse::names::with(|n| n.suffix_of(form, t))?;
    let apart = if s.starts_with(|c: char| matches!(c, 'a'..='f')) { "_" } else { "" };
    (!matches!(crate::interp::exec::convert_now(f, w), Some(Err(_)))).then(|| format!("{w}{apart}{s}"))
}

/// The literal the string written `w` (quotes included) is, as the `(literal string ...)` item
/// seen here binds it.
fn string(w: &str) -> Result<Lit, CheckError> {
    match crate::parse::names::with(|s| s.literal_binding(crate::parse::names::LitKind::Str).map(|b| b.map(|b| b.binds.clone())).map_err(|e| format!("{w}: {e}")))? {
        Some(crate::parse::names::Binds::Strings(ty, f)) => Ok(converted(&crate::parse::lexer::string_text(w), f, ty, w)),
        _ => Err(format!("no (literal string ...) is visible: {w} has no type").into()),
    }
}

/// The literal written `written` that the function `f` converts from `text` to a value of `ty`
/// when the program starts.
fn converted(text: &str, f: Full, ty: crate::types::Ty, written: &str) -> Lit {
    let id = crate::interp::vars::literal_id(text, f, &ty);
    Lit::Conv(id, ty, crate::parse::source::written(written))
}

/// The variable `n` names, where an assignment to it is allowed.
fn assignable(n: Sym) -> Result<usize, CheckError> {
    if let Some(i) = var_index(n) {
        return Ok(i);
    }
    Err(if let Some(s) = get(n) {
        format!("{n} is a function and cannot be assigned: {s}").into()
    } else {
        super::warn::unknown(format!("unknown variable {n}"), &n, crate::interp::vars::var_names()).into()
    })
}

pub(crate) fn known_name(n: Sym) -> bool {
    var_index(n).is_some() || get(n).is_some()
}

/// The assignment `name = val`, `name:ty = val`, as a top-level item of a program: the names of `defs` and the local
/// variables of the statements before (`top`) are known. The names of the functions it calls are added to `used`.
pub(crate) fn parse_assign_on(name: Sym, ty: Option<&str>, val: &str, defs: &Defs, top: &mut TopNames, used: &mut Vec<Sym>) -> Result<Pipe, CheckError> {
    let (values, fns) = (top.values.mark(), top.fns.len());
    let go = || {
        assignable(name)?;
        let ty = match ty {
            Some(t) => Some(Ty::read(&crate::parse::syntax::TypeToks::whole(&lex(t)?, t))?),
            None => None,
        };
        let toks = lex(val)?;
        let rhs = crate::parse::reader::value(&toks, val)?;
        top.read(Elab::new(&toks, val, defs), |p| {
            rhs.assigned(&mut p.assigned);
            p.assign(name, ty, &rhs)
        })
    };
    let r = crate::parse::names::checked(go);
    top.forget(values, fns);
    let (a, names) = r?;
    used.extend(names);
    Ok(a)
}

/// The top-level statement `s` of a program: its steps, each with what it gives; `top` the
/// local variables the statements before bound, to which it adds its own.
/// `toks`: `s` lexed, or `None` to lex it here.
pub(crate) fn parse_statement(s: &str, toks: Option<&[Token<'_>]>, defs: &Defs, top: &mut TopNames, used: &mut Vec<Sym>) -> Result<Vec<Top>, CheckError> {
    let lexed;
    let toks = match toks {
        Some(t) => t,
        None => {
            lexed = lex(s)?;
            &lexed
        }
    };
    let (values, fns) = (top.values.mark(), top.fns.len());
    let go = || {
        let pl = crate::parse::reader::statement(toks, s)?;
        top.read(Elab::new(toks, s, defs), |p| {
            pl.assigned(&mut p.assigned);
            p.statement(&pl)
        })
    };
    let r = crate::parse::names::checked(go);
    if r.is_err() {
        top.forget(values, fns);
    }
    let (mut tops, names) = r?;
    tops.iter_mut().for_each(|t| t.seq = top.seq);
    used.extend(names);
    super::roles::scope(defs.roles(), || super::judge::top_types(&mut top.types, &tops));
    Ok(tops)
}

/// The error where a top-level item defines `n`, which an earlier one, written at `at`, defines
/// as `was`, as `now`.
pub(crate) fn replaced_kind(n: &str, at: Option<&crate::parse::source::Written>, was: &str, now: &str) -> String {
    format!("{n} is defined {} as {was}; a later definition replaces it only with the same kind of value, not {now}", defined_at(at))
}

/// Where an earlier definition is, `at PATH:LINE:COL`, as an error that names it writes it.
pub(crate) fn defined_at(at: Option<&crate::parse::source::Written>) -> String {
    at.and_then(|w| w.position()).map_or_else(|| "before".into(), |p| format!("at {p}"))
}

/// The error for the type `now` written for the variable `n`, which holds `had`.
pub(crate) fn holds_other(n: &str, had: &Ty, now: &Ty) -> String {
    format!("{n} holds {had}, so it cannot be bound to {now}")
}

/// The error for the `@inline` function `n` taken as a function value by `place`.
pub(crate) fn macro_value(n: &str, place: &str) -> String {
    format!("{n} is @inline, a macro put in place where it is written, which is no function value: {place}; write the steps it stands for, or define {n} without @inline")
}

/// The operands and operators `parts` arranged into calls by the `(infix ...)` and
/// `(prefix ...)` declarations the item read sees: a higher level binds tighter, `left` and
/// `right` group a row of one level from that side, `none` takes no row, and a prefix operator
/// takes the infix ones above its level into its operand (`!a < b` is `!(a < b)` for `!` at 3
/// and `<` at 4).
fn arranged<'t>(parts: &[crate::parse::syntax::OpPart<'t>], toks: &[Token<'_>], src: &str, before: &dyn Fn(usize) -> String) -> Result<Rc<Syn<'t>>, CheckError> {
    let mut at = 0;
    let e = arrange(parts, (toks, src), &mut at, 0, before)?;
    Ok(e)
}

/// The fixity of the operator written `sym` where the item read stands, an error where none is
/// declared there.
fn fixity_of(sym: Sym, prefix: bool) -> Result<crate::parse::names::Fixity, CheckError> {
    let kind = if prefix { "prefix" } else { "infix" };
    crate::parse::names::with(|s| s.fixity_here(sym, prefix))?.ok_or_else(|| format!("{sym} is no {kind} operator here: no visible ({kind} ...) declares it")).map_err(CheckError::from)
}

fn arrange<'t>(parts: &[crate::parse::syntax::OpPart<'t>], (toks, src): (&[Token<'_>], &str), at: &mut usize, min: u8, before: &dyn Fn(usize) -> String) -> Result<Rc<Syn<'t>>, CheckError> {
    use crate::parse::names::Assoc;
    use crate::parse::syntax::OpPart;
    // Where the operator at the token `t` is written.
    let place = |t: usize| toks.get(t).and_then(|k| src.get(k.start as usize..k.end as usize)).map(crate::parse::source::written);
    let mut lhs = match &parts[*at] {
        OpPart::Operand(x) => {
            *at += 1;
            x.clone()
        }
        OpPart::Prefix { sym, at: t, .. } => {
            if let Some(e) = crate::parse::reader::loose_prefix(&parts[*at..], before) {
                return Err(CheckError::about(place(*t).as_ref(), e));
            }
            let f = fixity_of(*sym, true).map_err(|e| e.at(place(*t).as_ref()))?;
            *at += 1;
            let x = crate::interp::eval::deep(|| arrange(parts, (toks, src), at, f.level + 1, before))?;
            let (start, end) = (toks[*t].start, x.end);
            Rc::new(Syn { node: Node::Applied { sym: *sym, prefix: true, operands: vec![x] }, at: *t, start, end })
        }
        OpPart::Infix { .. } => unreachable!("an infix operator after an operand"),
    };
    while let Some(OpPart::Infix { sym, at: t }) = parts.get(*at) {
        let f = fixity_of(*sym, false).map_err(|e| e.at(place(*t).as_ref()))?;
        if f.level < min {
            break;
        }
        *at += 1;
        let next = match f.assoc {
            Assoc::Right => f.level,
            _ => f.level + 1,
        };
        let rhs = crate::interp::eval::deep(|| arrange(parts, (toks, src), at, next, before))?;
        if f.assoc == Assoc::None
            && let Some(OpPart::Infix { sym: o, at: t2 }) = parts.get(*at)
            && fixity_of(*o, false).map_err(|e| e.at(place(*t2).as_ref()))?.level == f.level
        {
            let third = match parts.get(*at + 1) {
                Some(OpPart::Operand(x)) => x.text(),
                _ => "...".into(),
            };
            return Err(CheckError::about(place(*t2).as_ref(), format!("{} {sym} {} {o} {third}: {sym} does not chain; write parentheses", lhs.text(), rhs.text())));
        }
        let (start, end) = (lhs.start, rhs.end);
        lhs = Rc::new(Syn { node: Node::Applied { sym: *sym, prefix: false, operands: vec![lhs, rhs] }, at: *t, start, end });
    }
    Ok(lhs)
}
