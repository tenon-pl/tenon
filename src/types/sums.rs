//! Sum types (`docs/sums.md`): the aliases `(type NAME STRUCT)` that name them, the
//! constructors of their tags, `case`, which takes their values apart, and the tags of the
//! values at run time.

use crate::error::CheckError;
use crate::sema::ast::{Fun, Holds, Pipe, Slot};
use crate::host::builtins::{Builtin, Impl};
use crate::sema::defs::Defs;
use crate::interp::eval::{Last, Value, deep, drop_deep};
use crate::sym::{Fresh, Full, Name, Sym};
use crate::parse::syntax::{Lhs, Node, Pipeline, Syn, TypeToks};
use crate::types::patterns::{self, Shape};
use crate::types::{Param, Rep, Sig, Ty};
use std::fmt::Write;
use std::sync::Arc;

/// An alias `(type (NAME a ...) <...>)`: its type, `Ty::Sum` or `Ty::Rec`, its parameters the
/// type variables in order, and its tags in the order of the sum.
pub struct Alias {
    pub name: Sym,
    pub module: Sym,
    pub params: Vec<Sym>,
    pub ty: Ty,
    pub tags: Vec<TagDef>,
    /// What `.f` for each field read so far is (`getter`).
    pub(crate) getters: std::sync::Mutex<crate::hash::FastMap<Sym, crate::host::builtins::BuiltinRef>>,
    /// The item that defines it, and its place among the aliases of the process.
    pub item: crate::parse::source::Written,
    pub seq: u64,
    /// The full name of the function its `@default` names, which the hint for a value of it
    /// where what it holds is needed writes: `(else D X)`.
    pub default: Option<Full>,
    /// Where the item writes that function's name.
    pub(crate) default_at: Option<crate::parse::source::Written>,
    pub(crate) attrs: TypeAttrs,
}

/// The attributes a type definition writes besides `@default`, which a definition again writes alike.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TypeAttrs {
    /// In the order of their names.
    pub(crate) derives: Vec<Sym>,
    pub(crate) written: Option<String>,
    pub(crate) rust: Option<Sym>,
}

/// A tag of an alias: the type of the value it carries, unfolded (a `Rec` alias in place of
/// its reference to itself), and its constructor.
pub struct TagDef {
    pub name: Sym,
    pub carries: Option<Ty>,
    /// The names of the positions of that tuple, or the one name of any value; none where they
    /// have no names.
    pub fields: Arc<[Sym]>,
    pub(crate) field_places: crate::hash::Places<Sym>,
    pub ctor: crate::host::builtins::BuiltinRef,
}

impl std::fmt::Debug for Alias {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "(type {} {:?})", self.full(), self.ty)
    }
}

impl PartialEq for Alias {
    fn eq(&self, o: &Alias) -> bool {
        self.full() == o.full() && self.ty == o.ty
    }
}

impl Alias {
    /// `MODULE.NAME`.
    pub fn full(&self) -> Full {
        Full::new(self.module, self.name)
    }

    /// Its type given the arguments `args` for its parameters.
    pub fn instance(&self, args: &[Ty]) -> Ty {
        subst(&self.ty, args)
    }

    /// The alias as its item writes it, `(opt a)`, its parameters the variables.
    pub fn shown(&self) -> String {
        self.ty.to_string()
    }

    /// The item that defines it, as listings write it.
    pub(crate) fn decl(&self) -> String {
        crate::parse::source::shown(self.item.as_str())
    }

    /// What a definition of it again changes, of `params` parameters, the type `ty` whose tags name the
    /// fields `fields`, with `attrs` and `default`; `None` where it is the same.
    fn changed(&self, params: usize, ty: &Ty, fields: &[(Sym, Vec<Sym>)], attrs: &TypeAttrs, default: Option<Full>) -> Option<String> {
        if params != self.params.len() {
            let n = |k: usize| if k == 1 { "1 parameter".to_string() } else { format!("{k} parameters") };
            return Some(format!("it has {}, not {}", n(params), n(self.params.len())));
        }
        let tags: Vec<Sym> = ty.sum().map_or_else(Vec::new, |s| s.tags.iter().map(|(t, _)| *t).collect());
        let had: Vec<Sym> = self.tags.iter().map(|t| t.name).collect();
        if let Some(t) = tags.iter().find(|t| !had.contains(t)) {
            return Some(format!("it adds the tag {t}"));
        }
        if let Some(t) = had.iter().find(|t| !tags.contains(t)) {
            return Some(format!("it has no tag {t}"));
        }
        let carried = |t: &Option<Ty>| t.as_ref().map_or_else(|| "nothing".to_string(), Ty::to_string);
        let named = |fs: &[Sym]| match fs {
            [] => "no fields".to_string(),
            fs => format!("the fields {}", fs.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")),
        };
        for tag in &self.tags {
            let carries = ty.carried(tag.name);
            if carries != tag.carries {
                return Some(format!("the tag {} carries {}, not {}", tag.name, carried(&carries), carried(&tag.carries)));
            }
            let fs = fields.iter().find(|(t, _)| *t == tag.name).map_or(&[][..], |(_, f)| &f[..]);
            if *fs != *tag.fields {
                return Some(format!("the tag {} has {}, not {}", tag.name, named(fs), named(&tag.fields)));
            }
        }
        let derives = |ds: &[Sym]| match ds {
            [] => "nothing".to_string(),
            ds => ds.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" and "),
        };
        if attrs.derives != self.attrs.derives {
            return Some(format!("it derives {}, not {}", derives(&attrs.derives), derives(&self.attrs.derives)));
        }
        let or_none = |f: Option<String>| f.unwrap_or_else(|| "none".into());
        if default != self.default {
            return Some(format!("its @default is {}, not {}", or_none(default.map(crate::parse::names::shown_full)), or_none(self.default.map(crate::parse::names::shown_full))));
        }
        if attrs.written != self.attrs.written {
            return Some(format!("its @written is {}, not {}", or_none(attrs.written.clone()), or_none(self.attrs.written.clone())));
        }
        if attrs.rust != self.attrs.rust {
            return Some(format!("its @rust is {}, not {}", or_none(attrs.rust.map(|r| r.to_string())), or_none(self.attrs.rust.map(|r| r.to_string()))));
        }
        None
    }
}

/// `t` with each type variable `k` replaced by `args[k]`, moved past the `Rec`s around it.
pub(crate) fn subst(t: &Ty, args: &[Ty]) -> Ty {
    t.given(args)
}

/// The type `t` holds where it is a value of a type definition with a `@default`, `X` of `X?`,
/// and the full name of that function.
pub fn defaulted(t: &Ty) -> Option<(Ty, Full)> {
    let Ty::Sum(s) = t else { return None };
    let [x] = &s.args[..] else { return None };
    let f = crate::parse::names::with(|sp| sp.aliases.get(&s.def).and_then(|a| a.default))?;
    Some((x.clone(), f))
}

/// An error where the `@default` of an alias names no function of a default and a value of
/// the alias giving what it holds, `(F d:a x:(T a)) a`; an `@inline` one by its two parameters.
pub(crate) fn check_defaults(defs: &[Arc<crate::sema::defs::Def>]) -> Result<(), CheckError> {
    let mut aliases: Vec<Arc<Alias>> = crate::parse::names::with(|s| s.aliases.values().filter(|a| a.default.is_some()).cloned().collect());
    aliases.sort_by_key(|a| a.seq);
    for a in aliases {
        let f = a.default.expect("an alias with a @default");
        let shown = crate::parse::names::shown(f.module, f.name);
        let want = Ty::function(&[Ty::Var(0), a.ty.clone()], Ty::Var(0));
        let fits = |s: &crate::types::Sig| {
            let ps: Vec<Ty> = s.params.iter().chain(&s.last).map(|p| p.ty.clone()).collect();
            ps.len() == 2 && crate::sema::roles::instance_of(&want, &Ty::function(&ps, s.result.clone()))
        };
        let found = match defs.iter().rfind(|d| d.is_full(f) && d.role.is_none()) {
            Some(d) => Some((fits(&d.sig), d.sig.to_string())),
            None => crate::parse::names::builtin_of(f).map(|b| (fits(&b.sig), b.sig.to_string())),
        };
        let wanted = format!("@default names a function ({shown} D X) of a default and a value of {}, giving what X holds, else D", a.name);
        let e = match found {
            Some((true, _)) => continue,
            Some((false, is)) => format!("{}: @default {shown} is {is}; {wanted}", a.name),
            None => format!("{}: @default {shown} names no function; {wanted}", a.name),
        };
        return Err(CheckError::about(a.default_at.as_ref(), e).at(Some(&a.item)));
    }
    Ok(())
}

/// The items of the aliases the module `m` defines, in the order they were read.
pub fn items_of(m: Sym) -> Vec<String> {
    let mut all: Vec<(u64, String)> = crate::parse::names::with(|s| s.aliases.values().filter(|a| a.module == m).map(|a| (a.seq, a.decl())).collect());
    all.sort();
    all.into_iter().map(|(_, i)| i).collect()
}

/// The alias the written name `w` names where this parse sees it.
pub fn lookup(w: &str) -> Result<Option<Arc<Alias>>, String> {
    let w = Sym::of(w);
    crate::parse::names::with(|s| s.resolve_type(w, false).map(|f| f.and_then(|f| s.aliases.get(&f).cloned())))
}

/// How the alias of full name `f` is written here.
pub fn shown_alias(f: Full) -> String {
    match super::declared::own() {
        Some(_) => super::declared::shown(f),
        None => crate::parse::names::with(|s| s.shown_type(f)),
    }
}

/// The constructor of the tag of full name `f`.
pub(crate) fn ctor_of(f: Full) -> Option<crate::host::builtins::BuiltinRef> {
    crate::parse::names::with(|s| s.tags.get(&f).map(|(a, i, _)| a.tags[*i].ctor.clone()))
}

/// The tag of full name `f`: its alias and its place there.
fn tag_of(f: Full) -> Option<(Arc<Alias>, usize)> {
    crate::parse::names::with(|s| s.tags.get(&f).map(|(a, i, _)| (a.clone(), *i)))
}

/// Whether `b` is the constructor of a tag whose positions have names.
pub(crate) fn has_names(b: &Builtin) -> bool {
    tag_of(b.sig.full_name()).is_some_and(|(a, i)| !a.tags[i].fields.is_empty())
}

/// A type of Rust that compiled code and host functions hold the values of a sum as: the alias a registered source
/// marks `@rust Option` or `@rust Result`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RustSum {
    Option,
    Result,
}

impl RustSum {
    pub(crate) const ALL: [RustSum; 2] = [RustSum::Option, RustSum::Result];

    pub fn name(self) -> &'static str {
        match self {
            RustSum::Option => "Option",
            RustSum::Result => "Result",
        }
    }

    /// Its variants, each with the type parameter whose value it holds.
    fn variants(self) -> [(&'static str, Option<u32>); 2] {
        match self {
            RustSum::Option => [("None", None), ("Some", Some(0))],
            RustSum::Result => [("Ok", Some(0)), ("Err", Some(1))],
        }
    }

    /// What a type marked as it is.
    fn rule(self, name: Sym) -> String {
        match self {
            RustSum::Option => format!("one parameter naming two tags, one carrying the parameter and one nothing, as in ({name} a) <none | some: a>"),
            RustSum::Result => format!("two parameters naming two tags, one carrying the first and one the second, as in ({name} a e) <ok: a | err: e>"),
        }
    }
}

/// An alias marked `@rust Option` or `@rust Result`: its full name and its tags in their order, each with the
/// variant its values are held as.
pub struct HeldSum {
    pub rust: RustSum,
    pub alias: Full,
    pub tags: [(Sym, &'static str); 2],
}

impl HeldSum {
    /// The tag held as the variant `v`.
    pub fn tag(&self, v: &str) -> Sym {
        self.tags.iter().find(|(_, n)| *n == v).expect("a variant of its Rust type").0
    }
}

static HELD: crate::host::registry::List<HeldSum> = crate::host::registry::List::new();

/// The alias marked `@rust R`, where a registered source declares one, which is read at the start.
pub fn held_sum(r: RustSum) -> Option<&'static HeldSum> {
    HELD.iter().find(|h| h.rust == r)
}

/// The alias of full name `def`, where it is marked `@rust`.
pub fn held_as(def: Full) -> Option<&'static HeldSum> {
    HELD.iter().find(|h| h.alias == def)
}

/// Reads the `@rust` attributes of the aliases of the sources `new`.
pub(crate) fn read_held_sums(new: &[&'static crate::host::registry::Source]) -> Result<(), CheckError> {
    let marked = |t: &crate::parse::reader::TypeItem| match t.rust {
        None => Ok(None),
        Some(p) => match RustSum::ALL.into_iter().find(|r| p == r.name()) {
            Some(r) => Ok(Some(r)),
            None => Err(format!("{}: @rust on a type names Option or Result, which holds the values of a sum of two tags; found {p}", t.name)),
        },
    };
    let mut found: Vec<HeldSum> = Vec::new();
    for s in new {
        for item in &s.items()?.types {
            let read = s.read_item(item, |toks, src| {
                let t = crate::parse::reader::type_item(toks, src)?;
                let about = |e: String| CheckError::about(t.at.rust.as_ref(), e);
                let Some(r) = marked(&t).map_err(about)? else { return Ok(None) };
                if let Some(o) = held_sum(r).or_else(|| found.iter().find(|h| h.rust == r)) {
                    return Err(about(format!("@rust {} is declared on {} and on {}: one type has it", r.name(), o.alias.name, t.name)));
                }
                read_held_sum(&t, s.module, r).map(Some).map_err(about)
            })?;
            found.extend(read);
        }
    }
    HELD.add(found);
    Ok(())
}

/// The `HeldSum` of the item `t` of the module `module`, marked `@rust R`: a sum that has a tag for each variant
/// of `r`, carrying the parameter that one holds.
fn read_held_sum(t: &crate::parse::reader::TypeItem, module: Sym, r: RustSum) -> Result<HeldSum, String> {
    let name = t.name;
    let bad = || format!("{name}: @rust {} is on a type of {}", r.name(), r.rule(name));
    let variants = r.variants();
    if t.params.len() != variants.iter().filter(|(_, p)| p.is_some()).count() {
        return Err(bad());
    }
    let alias = Full::new(module, name);
    let ty = crate::types::declared::ty_of(alias).map_err(CheckError::into_message)?;
    let Ty::Sum(sum) = &ty else { return Err(bad()) };
    let held = |(tag, c): &(Sym, Option<Ty>)| {
        let carried = match c {
            None => None,
            Some(Ty::Var(k)) => Some(*k),
            Some(_) => return None,
        };
        variants.iter().find(|(_, p)| *p == carried).map(|(v, _)| (*tag, *v))
    };
    match &sum.tags[..] {
        [a, b] => match (held(a), held(b)) {
            (Some(a), Some(b)) if a.1 != b.1 => Ok(HeldSum { rust: r, alias, tags: [a, b] }),
            _ => Err(bad()),
        },
        _ => Err(bad()),
    }
}

/// The tags of the alias marked `@rust R`, by the variants of `r` (`RustSum::variants`).
#[inline]
pub fn held_tags(r: RustSum) -> (Sym, Sym) {
    static TAGS: [std::sync::LazyLock<(Sym, Sym)>; 2] = [std::sync::LazyLock::new(|| tags_of(RustSum::Option)), std::sync::LazyLock::new(|| tags_of(RustSum::Result))];
    *TAGS[r as usize]
}

fn tags_of(r: RustSum) -> (Sym, Sym) {
    let h = held_sum(r).unwrap_or_else(|| panic!("a value held as a Rust {0} is of a type @rust {0}", r.name()));
    let [(a, _), (b, _)] = r.variants();
    (h.tag(a), h.tag(b))
}

/// Whether a value of `t` can be made of finitely many tags, a reference to the sum `depth`
/// `Rec`s out taken as none; `seen`, what was found for each large part.
fn inhabited(t: &Ty, depth: u32, seen: &mut crate::hash::FastMap<(crate::types::KeptAt, u32), bool>) -> bool {
    crate::types::came_to();
    // It refers to none of them.
    if t.outer() <= depth {
        return true;
    }
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| inhabited(t, depth, seen));
    }
    let at = t.kept_at().map(|at| (at, depth));
    if let Some(found) = at.and_then(|at| seen.get(&at)) {
        return *found;
    }
    let mut some = |s: &crate::types::Sum, depth: u32| s.tags.iter().any(|(_, c)| c.as_ref().is_none_or(|c| inhabited(c, depth, seen)));
    let found = match t {
        Ty::RecVar(k) => *k != depth,
        Ty::Sum(s) => some(s, depth),
        Ty::Rec(s) => some(s, depth + 1),
        Ty::Tuple(ts) => ts.iter().all(|t| inhabited(t, depth, seen)),
        _ => true,
    };
    at.map(|at| seen.insert(at, found));
    found
}

/// The type the `(type ...)` item `t` of the full name `full`, written `item`, defines, whether it refers to
/// itself, and the names of the fields of its tags.
pub(crate) fn body(t: &crate::parse::reader::TypeItem<'_>, item: &str, full: Full) -> Result<(Ty, bool, Fields), CheckError> {
    let crate::types::AliasBody { ty, recursive, fields } = Ty::read_alias(&t.body, full, &t.params).map_err(|e| match e.place().is_none_or(|w| w.is_in(item)) {
        true => e.map(|e| super::traits::known_in(e, item)),
        false => e,
    })?;
    let about = |e: String| CheckError::about(Some(&crate::parse::source::written(t.body.text())), e);
    match &ty {
        Ty::Sum(s) if s.def == full => Ok((if recursive { Ty::Rec(s.clone()) } else { ty }, recursive, fields)),
        _ if recursive => Err(about(format!("{} refers to itself outside a sum: {}", t.name, crate::parse::source::shown(item)))),
        _ => {
            let params: String = t.params.iter().map(|p| format!(" {p}")).collect();
            let written = if params.is_empty() { t.name.to_string() } else { format!("({}{params})", t.name) };
            Err(about(format!("(type {written} ...) defines a sum <...>; found {}", t.body.text())))
        }
    }
}

/// The names of the fields of the tags that have some.
type Fields = Vec<(Sym, Vec<Sym>)>;

/// Reads the item `(type ...)` of the module of the parse under way, `registered` where a
/// registered source writes it: the alias, its tags as functions of the module; the
/// implementations its `@derive` attributes make.
pub(crate) fn item(item: &str, toks: Option<&[crate::parse::lexer::Token<'_>]>, defs: &Defs, registered: bool) -> Result<Vec<Arc<super::traits::ImplDef>>, CheckError> {
    let toks = match toks {
        Some(t) => std::borrow::Cow::Borrowed(t),
        None => std::borrow::Cow::Owned(crate::parse::lexer::lex(item)?),
    };
    let read = crate::parse::reader::type_item(&toks, item)?;
    let crate::parse::reader::TypeItem { name, params, body: toks, derives, written: notation, default, rust, at: places } = &read;
    let (name, rust) = (*name, *rust);
    if rust.is_some() && !registered {
        return Err(CheckError::about(places.rust.as_ref(), crate::parse::lexer::NO_RUST));
    }
    let own = crate::parse::names::own();
    let name_at = places.names.first();
    if !crate::parse::names::is_part(&name) {
        return Err(CheckError::about(name_at, format!("a type is defined in its own module: write (type {} ...)", crate::parse::names::split(&name).1)));
    }
    let written = match params.is_empty() {
        true => name.to_string(),
        false => format!("({name} {})", params.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" ")),
    };
    crate::types::head_params(&name, params, places.names.get(1..).unwrap_or_default())?;
    let letters = params.clone();
    if crate::types::Elem::of(own, name).is_some() {
        return Err(CheckError::about(name_at, format!("type {name} is a foreign type of module {own}")));
    }
    if let Some(f) = default.as_ref().filter(|_| params.len() != 1) {
        return Err(CheckError::about(places.default.as_ref(), format!("{name}: @default {f} is on a type of one parameter, whose value the function gives with a default, as in (type @default {f} ({name} a) ...)")));
    }
    let default = default.map(|f| crate::parse::names::named_later(f).map_err(|e| CheckError::about(places.default.as_ref(), format!("{name}: {e}")))).transpose()?;
    let full = Full::new(own, name);
    let (ty, recursive, mut fields) = body(&read, item, full)?;
    let (Ty::Sum(sum) | Ty::Rec(sum)) = &ty else { unreachable!("the type of a definition is a sum") };
    if notation.is_some() && !registered {
        return Err(CheckError::about(places.written.as_ref(), format!("{name}: @written is declared by a registered source")));
    }
    if recursive && !inhabited(&Ty::Sum(sum.clone()), 0, &mut Default::default()) {
        return Err(CheckError::about(name_at, format!("{name} has no finite value: some tag must carry no {name}")));
    }
    let mut sorted = derives.clone();
    sorted.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let attrs = TypeAttrs { derives: sorted, written: notation.clone(), rust };
    if let Some(had) = crate::parse::names::with(|s| s.aliases.get(&full).cloned()) {
        return match had.changed(letters.len(), &ty, &fields, &attrs, default) {
            None => Ok(Vec::new()),
            Some(what) => Err(format!("type {name} is defined again in module {own}, and differently: {what}").into()),
        };
    }
    let mut tags = Vec::with_capacity(sum.tags.len());
    let mut derived = Vec::with_capacity(sum.tags.len());
    for &(t, _) in sum.tags.iter() {
        let tag = t;
        let tag_full = Full::new(own, tag);
        if crate::parse::names::with(|s| s.has(own, tag)) {
            let kind = match () {
                _ if let Some((a, _)) = tag_of(tag_full) => format!("a tag of {}", a.name),
                _ if defs.get_full(tag_full).is_some() => "a def".to_string(),
                _ if let Some(b) = super::traits::method(tag_full) => format!("a method of {}", b.sig.wheres.first().map_or("", |(_, w)| w.name.as_str())),
                _ if crate::interp::vars::defined_at(tag_full).is_some() => "a variable".to_string(),
                _ => "a function".to_string(),
            };
            // The tag as its body writes it.
            let at = toks.toks.iter().filter(|k| (k.start as usize) >= toks.start).find_map(|k| match k.tok {
                crate::parse::lexer::Tok::Name(w) if w == t.as_str() => Some(crate::parse::source::written(w)),
                _ => None,
            });
            return Err(CheckError::about(at.as_ref(), format!("{t} is defined in module {own} as a tag of {name} and as {kind}")));
        }
        let carries = ty.carried(t);
        let sig = Sig { name: tag, module: own, params: Vec::new(), last: carries.clone().map(|ty| Param { name: Sym::V, ty, rep: Rep::One, tail: false, literal: None, closure: false, mutable: false, rust: None }), result: ty.clone(), pure: true, at: false, doc: format!("The tag {t} of {written}.").into(), wheres: Vec::new(), settles: Default::default(), names: Default::default(), op: None };
        let id = tag;
        let (some, positions) = (carries.is_some(), matches!(carries, Some(Ty::Tuple(_))));
        let ctor = crate::host::builtins::made(crate::host::builtins::Maker::Tag(tag), sig, || match some {
            true => Impl::native(move |_, x: Last| Ok(Value::tagged(id, Some(x.value()), positions))),
            false => Impl::native(move |_, _| Ok(Value::Sum(id, None))),
        }, true);
        let fields: Arc<[Sym]> = fields.iter_mut().find(|(t, _)| *t == tag).map_or_else(Vec::new, |(_, names)| std::mem::take(names)).into();
        derived.push(super::traits::DerivedTag { name: id, carries: carries.clone(), fields: fields.clone() });
        tags.push(TagDef { name: tag, carries, fields, field_places: Default::default(), ctor });
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let at = crate::parse::source::written(item);
    let alias = Arc::new(Alias { name: full.name, module: own, params: letters.clone(), ty: ty.clone(), tags, getters: Default::default(), item: at.clone(), seq, default, default_at: places.default.clone(), attrs });
    crate::parse::names::parsed_mut(|p| p.space.add_alias(own, alias));
    let mut made = Vec::new();
    for (i, w) in derives.iter().enumerate() {
        if derives[..i].contains(w) {
            return Err(CheckError::about(places.derives.get(i), format!("{written} derives {w} twice")));
        }
        let from = places.derives.get(i).unwrap_or(&at);
        made.push(super::traits::derive(*w, &written, &ty, &letters, &derived, from).map_err(|e| e.at(Some(from)))?);
    }
    Ok(made)
}

/// What a branch of a `case` runs on: the value its tag carries, nothing, or the whole value
/// (`_`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    Carried,
    Bare,
    Whole,
}

/// A branch of a `case`: what its pattern tests, what it runs on, its pattern as written,
/// whether its argument starts with the binding the pattern makes, and the fields of the tag in
/// their order where the pattern takes them by name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Branch {
    pub shape: Shape,
    pub form: Form,
    pub pat: String,
    pub binds: bool,
    pub fields: Option<Arc<[Sym]>>,
    /// The names `pat` binds with no type written, each with where it ends in `pat`.
    pub(crate) names: Vec<(usize, Sym)>,
}

impl Branch {
    /// The pattern, a name that would be read as a tag here written `NAME:_`.
    pub(crate) fn shown(&self) -> std::borrow::Cow<'_, str> {
        let mut out = std::borrow::Cow::Borrowed(self.pat.as_str());
        for (end, _) in self.names.iter().rev().filter(|(_, n)| !matches!(crate::parse::names::with(|s| s.pattern_tag(*n)), Ok(None))) {
            out.to_mut().insert_str(*end, ":_");
        }
        out
    }
}

/// A `case` of one shape: its branches, whether they give no value (`case` then passes on
/// what it is given), and whether `_` takes no tag.
#[derive(Debug)]
pub struct Cases {
    pub branches: Vec<Branch>,
    pub nothing: bool,
    pub idle: bool,
}

impl Cases {
}

/// The step `(.FIELD = VALUE, ...)`, whose arguments are the values in the order written.
#[derive(Debug)]
pub struct Changes {
    pub fields: Vec<Sym>,
    /// None where the check is to tell the type (`OpenField`).
    pub(crate) of: Option<Changed>,
}

/// What a change is of.
#[derive(Debug)]
pub(crate) struct Changed {
    pub(crate) alias: Arc<Alias>,
    /// Where each field stands.
    pub(crate) places: Vec<Places>,
}

/// `.FIELD` or `(.FIELD = VALUE, ...)` where several types seen have the fields: the check tells which.
/// Its signature takes and gives type variables, the first the type, the others those of the fields.
pub struct OpenField {
    /// As a change; none where it reads its one field.
    change: Option<Changes>,
    fields: Vec<Sym>,
    pub(crate) owners: crate::sema::solve::Owners,
    /// For each field, whether some owner holds a function there, and whether some holds a tuple.
    holds: Vec<(bool, bool)>,
    aliases: Vec<Arc<Alias>>,
    /// The place of each of `aliases` by its full name.
    at: crate::hash::FastMap<Full, usize>,
}

impl std::fmt::Debug for OpenField {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?} of {:?}", self.fields, self.aliases)
    }
}

impl OpenField {
    /// `(.FIELD = VALUE, ...)` of the fields `fields`, or `.FIELD` of the one, of one of `aliases`.
    fn made(fields: &[Sym], change: bool, aliases: Vec<Arc<Alias>>) -> crate::host::builtins::BuiltinRef {
        let param = |name, k: usize| Param { name, ty: Ty::Var(k as u32), rep: Rep::One, tail: false, literal: None, closure: false, mutable: false, rust: None };
        let params = if change { fields.iter().enumerate().map(|(k, f)| param(*f, k + 1)).collect() } else { Vec::new() };
        let sig = Sig {
            name: Sym::of_fmt(format_args!(".{}", fields[0])), module: Sym::EMPTY, params, last: Some(param(Sym::X, 0)), result: Ty::Var(if change { 0 } else { 1 }),
            pure: true, at: false, doc: crate::types::no_doc(), wheres: Vec::new(), settles: Default::default(), names: Default::default(), op: None,
        };
        let maker = crate::host::builtins::Maker::OpenField(change, aliases.iter().map(|a| a.seq).collect());
        crate::host::builtins::made(maker, sig, || {
            let owner = |a: &Arc<Alias>| {
                let types = fields.iter().map(|f| a.field_type(*f, "read").expect("a field every tag has").clone()).collect();
                crate::sema::solve::Owner { ty: a.ty.clone(), fields: types }
            };
            let owners: crate::sema::solve::Owners = aliases.iter().map(owner).collect();
            let holds = (0..fields.len()).map(|k| {
                let at = || owners.iter().map(|o| &o.fields[k]);
                (at().any(Ty::is_function), at().any(|t| t.positions().is_some()))
            }).collect();
            Impl::OpenField(Arc::new(OpenField {
                change: change.then(|| Changes { fields: fields.to_vec(), of: None }),
                fields: fields.to_vec(),
                owners,
                holds,
                at: aliases.iter().enumerate().map(|(k, a)| (a.full(), k)).collect(),
                aliases,
            }))
        }, false)
    }

    /// Whether some owner holds a function at the field `k`, and whether some holds a tuple.
    pub(crate) fn holds(&self, k: usize) -> (bool, bool) {
        self.holds.get(k).copied().unwrap_or_default()
    }

    /// The function it is where its type is that of the definition `def`, and what that declares.
    pub(crate) fn of(&self, def: Full) -> (Fun, &crate::sema::solve::Owner) {
        let k = self.at[&def];
        let a = &self.aliases[k];
        let f = match self.change {
            Some(_) => Fun::Builtin(change_of(a.clone(), self.fields.clone()).expect("fields every tag has")),
            None => Fun::Builtin(a.getter(self.fields[0]).expect("a field every tag has")),
        };
        (f, &self.owners[k])
    }

    pub(crate) fn reads(&self) -> bool {
        self.change.is_none()
    }

    /// The fields as written.
    pub(crate) fn shown(&self) -> String {
        self.change.as_ref().map_or_else(|| format!(".{}", self.fields[0]), |c| c.shown(None))
    }

    /// The field it reads as written here, of the type `found` where the check told it.
    pub(crate) fn read_written(&self, found: Option<Full>) -> String {
        written(&self.fields, found).swap_remove(0)
    }

    /// `.name is a field of person and dog`.
    pub(crate) fn said(&self) -> String {
        let are = if self.fields.len() == 1 { "is a field" } else { "are fields" };
        format!("{} {are} of {}", listed(self.fields.iter().map(|f| format!(".{f}"))), shown_types(&self.aliases))
    }

    /// Its first field as written with its type.
    pub(crate) fn typed(&self) -> String {
        format!(".TYPE.{}", self.fields[0])
    }
}

/// The names of `all` as a message lists them: four at most, then how many others.
fn shown_types(all: &[Arc<Alias>]) -> String {
    const MOST: usize = 4;
    let others = all.len().saturating_sub(MOST);
    let more = match others {
        0 => None,
        1 => Some("1 other".to_string()),
        n => Some(format!("{n} others")),
    };
    listed(all.iter().take(MOST).map(|a| shown_alias(a.full())).chain(more))
}

/// The error where `f` reads or changes fields of a `t`, which has one of them, but not in every tag with
/// one type.
pub(crate) fn not_in_every_tag(f: &Fun, t: &Ty) -> Option<String> {
    let a = t.sum().and_then(|s| crate::parse::names::with(|n| n.aliases.get(&s.def).cloned()))?;
    let (fields, verb) = match f {
        Fun::Builtin(b) if let Impl::Field(_) = &b.imp => (vec![Sym::of(crate::parse::names::split(&b.name[1..]).1)], "read"),
        Fun::Builtin(b) => match (changes(b), open_field(b)) {
            (Some(c), _) => (c.fields.clone(), "change"),
            (None, o) => (o?.fields.clone(), "read"),
        },
        Fun::Def(_) | Fun::Open(_) => return None,
    };
    fields.into_iter().filter(|f| a.has_field(*f)).find_map(|f| a.field_type(f, verb).err())
}

/// What `b` is, where the check is to tell the type of its fields.
pub(crate) fn open_field(b: &Builtin) -> Option<&OpenField> {
    match &b.imp {
        Impl::OpenField(o) => Some(o),
        _ => None,
    }
}

/// Where a field stands in a value of each tag it names: every tag of its type, in their order, but in an arm
/// of a `case` that tells the tag (`ir::reuse`).
pub type Places = Arc<[Place]>;

/// The position `at` of the `of` ones of what `tag` carries; the whole of it where `of` is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub tag: Sym,
    pub at: usize,
    pub of: usize,
}

impl Changes {
    /// How its fields are written here, of its type or else of the type `found` where the check told it.
    pub(crate) fn written(&self, found: Option<Full>) -> Vec<String> {
        written(&self.fields, self.of.as_ref().map(|c| c.alias.full()).or(found))
    }

    /// The step without its values, for messages.
    pub(crate) fn shown(&self, found: Option<Full>) -> String {
        const MOST: usize = 4;
        let mut all: Vec<String> = self.written(found).into_iter().take(MOST).map(|f| format!("{f} = ...")).collect();
        if self.fields.len() > MOST {
            all.push("...".into());
        }
        format!("({})", all.join(", "))
    }
}

/// The fields `fields`, read or changed together, of the type `of`, as written here with the dot: with
/// their type where they alone do not tell it.
pub(crate) fn written(fields: &[Sym], of: Option<Full>) -> Vec<String> {
    let typed = of.filter(|t| !matches!(together(fields), Ok((all, _)) if all.len() == 1 && all[0].full() == *t));
    let written = |f: &Sym| match typed {
        Some(t) => format!(".{}.{f}", shown_alias(t)),
        None => format!(".{f}"),
    };
    fields.iter().map(written).collect()
}

/// The `Changes` of the built-in `b`, where it changes fields.
pub(crate) fn changes(b: &Builtin) -> Option<&Changes> {
    match &b.imp {
        Impl::Change(c) => Some(c),
        Impl::OpenField(o) => o.change.as_ref(),
        _ => None,
    }
}

/// The `Cases` of the built-in `b`, where it is a `case`.
pub(crate) fn cases(b: &Builtin) -> Option<&Cases> {
    match &b.imp {
        Impl::Case(c) => Some(c),
        _ => None,
    }
}
/// A pattern of a `case`, or a part of one, as read.
enum Pat<'s> {
    Blank,
    /// A name bound, with the type written for it, a function variable where that is a function type.
    Name(Sym, Option<&'s TypeToks<'s>>),
    Tuple(Vec<Pat<'s>>),
    Tag(Box<Tagged<'s>>),
}

impl Drop for Pat<'_> {
    fn drop(&mut self) {
        if let Pat::Tuple(_) | Pat::Tag(_) = self {
            drop_deep(self, || Pat::Blank);
        }
    }
}

/// The tag `alias.tags[at]`, written as `name`, and the pattern of what it carries.
struct Tagged<'s> {
    name: Sym,
    alias: Arc<Alias>,
    at: usize,
    carries: Option<Pat<'s>>,
    /// The positions of the fields it takes by name, in the order written.
    fields: Option<Vec<usize>>,
}

impl Pat<'_> {
    fn text(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, &mut Vec::new());
        out
    }

    /// `text`, written into `out`, with the names it binds with no type written and where each ends in it
    /// added to `names`: the text of each part is written once, not copied into each around it.
    fn write(&self, out: &mut String, names: &mut Vec<(usize, Sym)>) {
        deep(|| match self {
            Pat::Blank => out.push('_'),
            Pat::Name(n, None) => {
                out.push_str(n);
                if *n != Sym::UNDERSCORE {
                    names.push((out.len(), *n));
                }
            }
            Pat::Name(n, Some(t)) => _ = write!(out, "{n}:{}", t.text()),
            Pat::Tuple(ps) => {
                out.push('(');
                for (k, p) in ps.iter().enumerate() {
                    out.push_str(if k == 0 { "" } else { ", " });
                    p.write(out, names);
                }
                out.push(')');
            }
            Pat::Tag(t) => match (&t.carries, &t.fields) {
                (None, _) => _ = write!(out, "{}", t.name),
                (Some(p), None) => {
                    _ = write!(out, "({} ", t.name);
                    p.write(out, names);
                    out.push(')');
                }
                (Some(p), Some(fs)) => {
                    let of = |k: usize| if let Pat::Tuple(ps) = p && t.alias.tags[t.at].fields.len() > 1 { &ps[k] } else { p };
                    _ = write!(out, "({} (", t.name);
                    for (j, k) in fs.iter().enumerate() {
                        out.push_str(if j == 0 { "" } else { ", " });
                        of(*k).write(out, names);
                        _ = write!(out, " = .{}", t.alias.tags[t.at].fields[*k]);
                    }
                    out.push_str("))");
                }
            },
        })
    }

    fn shape(&self) -> Shape {
        deep(|| match self {
            Pat::Blank => Shape::Any,
            Pat::Name(..) => Shape::Name,
            Pat::Tuple(ps) => {
                let ps: Arc<[Shape]> = ps.iter().map(Pat::shape).collect();
                if ps.iter().all(|p| *p == Shape::Any) { Shape::Any } else { Shape::Tuple(ps) }
            }
            Pat::Tag(t) => Shape::Tag(t.alias.tags[t.at].name, Arc::new(t.carries.as_ref().map_or(Shape::Any, Pat::shape))),
        })
    }

    /// The names it binds, in the order of the positions.
    fn names(&self, out: &mut Vec<Sym>) {
        deep(|| match self {
            Pat::Blank => {}
            Pat::Name(n, _) => out.push(*n),
            Pat::Tuple(ps) => ps.iter().for_each(|p| p.names(out)),
            Pat::Tag(t) => t.carries.iter().for_each(|p| p.names(out)),
        })
    }
}

/// The type the patterns of a `case` take apart, each variable what the patterns tell of it.
#[derive(Default)]
struct Told(Vec<Option<Ty>>);

impl Told {
    fn unknown(&mut self) -> Ty {
        self.0.push(None);
        Ty::Var(self.0.len() as u32 - 1)
    }

    /// The type of `alias`, its parameters new variables.
    fn of(&mut self, alias: &Alias) -> Ty {
        let from = self.0.len() as u32;
        self.0.extend(alias.params.iter().map(|_| None));
        alias.ty.map_vars(&mut |k| Ty::Var(from + k))
    }

    /// `t` as far as it is told at its head.
    fn head(&self, t: &Ty) -> Ty {
        let mut t = t.clone();
        while let Ty::Var(k) = t
            && let Some(u) = &self.0[k as usize]
        {
            t = u.clone();
        }
        t
    }

    /// All that is told of `t`, the variables left numbered from 0, and how many those are.
    fn all(&self, t: &Ty) -> (Ty, u32) {
        let t = self.whole(t, &mut Default::default());
        let mut left = Vec::new();
        t.map_vars(&mut |k| {
            left.push(k);
            Ty::Var(k)
        });
        left.sort_unstable();
        left.dedup();
        let t = t.map_vars(&mut |k| Ty::Var(left.binary_search(&k).expect("a variable of the type") as u32));
        (t, left.len() as u32)
    }

    /// `t` with all that is told of its variables, `done` what those met are.
    fn whole(&self, t: &Ty, done: &mut crate::hash::FastMap<u32, Ty>) -> Ty {
        deep(|| {
            t.map_vars(&mut |k| {
                if let Some(t) = done.get(&k) {
                    return t.clone();
                }
                let t = self.0[k as usize].as_ref().map_or(Ty::Var(k), |u| self.whole(u, done));
                done.insert(k, t.clone());
                t
            })
        })
    }

    /// Tells that a value of type `t` is taken apart by `p`, or the pattern that cannot and why.
    fn take(&mut self, t: &Ty, p: &Pat) -> Result<(), (String, Ty, String)> {
        deep(|| {
            let has = self.head(t);
            let told = |me: &mut Self, u: Ty| {
                if let Ty::Var(k) = has {
                    me.0[k as usize] = Some(u.clone());
                }
                u
            };
            match p {
                Pat::Blank | Pat::Name(..) => Ok(()),
                Pat::Tuple(ps) => {
                    let has = match &has {
                        Ty::Var(_) => {
                            let u = Ty::Tuple(ps.iter().map(|_| self.unknown()).collect());
                            told(self, u)
                        }
                        Ty::Tuple(ts) if ts.len() == ps.len() => has.clone(),
                        Ty::Tuple(_) => return Err((p.text(), has.clone(), format!("{} has {} positions", p.text(), ps.len()))),
                        _ => return Err((p.text(), has.clone(), format!("{} is the pattern of a tuple", p.text()))),
                    };
                    let ts = has.positions().expect("a tuple");
                    ps.iter().zip(ts).try_for_each(|(p, t)| self.take(t, p))
                }
                Pat::Tag(tag) => {
                    let has = match &has {
                        Ty::Var(_) => {
                            let u = self.of(&tag.alias);
                            told(self, u)
                        }
                        Ty::Sum(s) | Ty::Rec(s) if s.def == tag.alias.full() => has.clone(),
                        _ => {
                            let of = crate::parse::names::shown(tag.alias.module, tag.alias.tags[tag.at].name);
                            return Err((p.text(), has.clone(), format!("{of} is a tag of {}", tag.alias.shown())));
                        }
                    };
                    match (&tag.carries, has.carried(tag.alias.tags[tag.at].name)) {
                        (Some(p), Some(c)) => self.take(&c, p),
                        _ => Ok(()),
                    }
                }
            }
        })
    }
}

/// A branch's names are renamed apart per `case`, so each holds its own type.
static RENAMED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The name a branch of a `case` binds as `n` (`v` or `v#c1`) renamed apart from all others.
pub(crate) fn apart(n: Name) -> Name {
    Name::new(n.base, Fresh::Case(RENAMED.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
}

impl TagDef {
    /// The places of the fields `fs` written with the tag `tag`, none of them twice; an error
    /// with the one of `fs` it is about.
    fn places(&self, tag: Sym, fs: impl Iterator<Item = Sym>) -> Result<Vec<usize>, (usize, String)> {
        if self.fields.is_empty() {
            return Err((0, self.no_names(tag)));
        }
        let (mut at, mut seen) = (Vec::with_capacity(self.fields.len()), vec![false; self.fields.len()]);
        for (i, f) in fs.enumerate() {
            let Some(k) = self.position(f) else {
                return Err((i, no_field(tag.as_str(), f, &self.fields)));
            };
            if std::mem::replace(&mut seen[k], true) {
                return Err((i, crate::parse::reader::has_twice(&tag, f)));
            }
            at.push(k);
        }
        Ok(at)
    }

    fn no_names(&self, tag: Sym) -> String {
        format!("{tag} has no fields with names: write what it carries by position")
    }

    /// Whether a change of fields, or what one gives, may be what it carries as it is.
    fn may_take_change(&self) -> bool {
        let fielded = |t: &Ty| t.sum().is_some_and(|s| crate::parse::names::with(|n| n.aliases.get(&s.def).is_some_and(|a| !a.fields().is_empty())));
        self.carries.as_ref().is_some_and(|t| t.is_function() || matches!(t, Ty::Var(_)) || fielded(t))
    }
}

/// The error of the field `f`, which `what` of the fields `known` lacks.
fn no_field(what: &str, f: Sym, known: &[Sym]) -> String {
    let known = match crate::sema::warn::nearest(&f, known.iter().map(|g| g.as_str())) {
        Some(g) => format!("did you mean .{g}?"),
        None => format!("it has {}", listed(known.iter().map(|g| format!(".{g}")))),
    };
    format!("{what} has no field {f}; {known}")
}

impl TagDef {
    fn position(&self, f: Sym) -> Option<usize> {
        self.field_places.of(&self.fields, |g| *g, f)
    }

    /// The type of what it carries as `f`.
    fn field(&self, f: Sym) -> Option<&Ty> {
        self.position(f).map(|k| self.place(k))
    }

    /// Where its field `f` stands.
    fn place_of(&self, f: Sym) -> Option<Place> {
        self.position(f).map(|at| Place { tag: self.name, at, of: self.fields.len() })
    }

    /// The type of its field `k`.
    fn place(&self, k: usize) -> &Ty {
        let carried = self.carries.as_ref().expect("fields name what a tag carries");
        if self.fields.len() == 1 { carried } else { &carried.positions().expect("several fields name a tuple")[k] }
    }
}

impl Alias {
    /// Whether some tag has the field `f`.
    pub(crate) fn has_field(&self, f: Sym) -> bool {
        self.tags.iter().any(|t| t.position(f).is_some())
    }

    /// The fields of its tags.
    pub(crate) fn fields(&self) -> Vec<Sym> {
        self.tags.iter().flat_map(|t| t.fields.iter().copied()).collect()
    }

    /// The name of the function `.f` is, `.TYPE.f`, which is no name of the module.
    pub(crate) fn getter_name(&self, f: Sym) -> Sym {
        Sym::of_fmt(format_args!(".{}.{f}", self.name))
    }

    /// The type of the field `f`, which every tag has with that type; `verb`, what is done with it.
    fn field_type(&self, f: Sym, verb: &str) -> Result<&Ty, String> {
        let of: Vec<(Sym, &Ty)> = self.tags.iter().filter_map(|t| Some((t.name, t.field(f)?))).collect();
        let shown = || shown_alias(self.full());
        let (_, ty) = of[0];
        if of.len() < self.tags.len() {
            let tags = listed(of.iter().map(|(t, _)| t.to_string()));
            return Err(format!(".{f}: {} has the field {f} only in its tag{} {tags}: {verb} it with case", shown(), if of.len() == 1 { "" } else { "s" }));
        }
        if of.iter().any(|(_, t)| *t != ty) {
            let mut letters = crate::types::Letters::default();
            return Err(format!(".{f}: the field {f} of {} is {}: {verb} it with case", shown(), listed(of.iter().map(|(n, t)| format!("{} in {n}", t.shown(&mut letters))))));
        }
        Ok(ty)
    }

    /// The function `.f` is.
    fn getter(&self, f: Sym) -> Result<crate::host::builtins::BuiltinRef, String> {
        if let Some(b) = self.getters.lock().unwrap_or_else(|e| e.into_inner()).get(&f) {
            return Ok(b.clone());
        }
        let ty = self.field_type(f, "read")?.clone();
        let last = Some(Param { name: Sym::X, ty: self.ty.clone(), rep: Rep::One, tail: false, literal: None, closure: false, mutable: false, rust: None });
        let sig = Sig { name: self.getter_name(f), module: self.module, params: Vec::new(), last, result: ty, pure: true, at: false, doc: crate::types::no_doc(), wheres: Vec::new(), settles: Default::default(), names: Default::default(), op: None };
        let places: Places = self.tags.iter().map(|t| t.place_of(f).expect("a field of every tag")).collect();
        let b = crate::host::builtins::made(crate::host::builtins::Maker::Field(places.clone()), sig, || Impl::Field(places), false);
        self.getters.lock().unwrap_or_else(|e| e.into_inner()).insert(f, b.clone());
        Ok(b)
    }
}

/// The function the field written `.w` is here.
pub(crate) fn getter(w: Sym) -> Result<crate::host::builtins::BuiltinRef, String> {
    let (a, f) = field_here(w, "read")?;
    a.getter(f)
}

/// The function `.w` is, whichever type has the field.
pub(crate) fn read(w: Sym) -> Result<Fun, String> {
    if let Some(b) = crate::parse::names::kept_field(&[w], false) {
        return Ok(Fun::Builtin(b));
    }
    let (mut all, f) = owners(w, "read")?;
    if all.len() > 1 {
        let b = OpenField::made(&[f], false, all);
        crate::parse::names::keep_field(&[w], false, &b);
        return Ok(Fun::Builtin(b));
    }
    Ok(Fun::Builtin(all.pop().expect("a type").getter(f)?))
}

/// The types that the field written `.w` may be of, and the field: the one written with it or the only one
/// that has it, else those that have it in every tag with one type.
fn owners(w: Sym, verb: &str) -> Result<(Vec<Arc<Alias>>, Sym), String> {
    if crate::parse::names::split_sym(w).is_none() {
        let mut found = crate::parse::names::with(|s| s.with_field(w));
        if found.len() > 1 {
            let whole: Vec<Arc<Alias>> = found.iter().filter(|a| a.field_type(w, verb).is_ok()).cloned().collect();
            if whole.is_empty() {
                return Err(format!(".{w} is a field of {}, and none of them has it in every tag with one type: {verb} it with case", shown_types(&found)));
            }
            found = whole;
        }
        if !found.is_empty() {
            return Ok((found, w));
        }
    }
    let (a, f) = field_here(w, verb)?;
    Ok((vec![a], f))
}

/// The error where no type of `had` that has the fields `fields` in every tag is one of `of` that have `f` so.
#[cold]
fn not_of_one(fields: &[Sym], f: Sym, had: &[Arc<Alias>], of: &[Arc<Alias>]) -> String {
    let all = |a: &Arc<Alias>| a.has_field(f) && fields.iter().all(|g| a.has_field(*g));
    let in_part = had.iter().chain(of).filter(|a| all(a)).find_map(|a| fields.iter().chain([&f]).find_map(|g| a.field_type(*g, "change").err()));
    in_part.unwrap_or_else(|| format!(".{} is a field of {} and .{f} of {}: one change is of one type", fields[0], shown_types(had), shown_types(of)))
}

/// The step that changes the fields written `.w` for each `w` of `ws`.
pub(crate) fn change(ws: &[Sym]) -> Result<crate::host::builtins::BuiltinRef, String> {
    if let Some(b) = crate::parse::names::kept_field(ws, true) {
        return Ok(b);
    }
    let (mut all, at) = together(ws)?;
    let mut fields = vec![Sym::EMPTY; ws.len()];
    at.iter().for_each(|(f, k)| fields[*k] = *f);
    match all.len() {
        1 => change_of(all.pop().expect("a type"), fields),
        _ => {
            let b = OpenField::made(&fields, true, all);
            crate::parse::names::keep_field(ws, true, &b);
            Ok(b)
        }
    }
}

/// The types that the fields written `.w` for each `w` of `ws` may be of, and the place of each field.
fn together(ws: &[Sym]) -> Result<(Vec<Arc<Alias>>, FieldPlaces), String> {
    let mut all: Vec<Arc<Alias>> = Vec::new();
    let mut at: FieldPlaces = Default::default();
    for w in ws {
        let (of, f) = owners(*w, "change")?;
        if at.is_empty() {
            all = of;
        } else {
            let has: crate::hash::FastMap<Full, ()> = of.iter().map(|b| (b.full(), ())).collect();
            let both = |a: &Arc<Alias>| has.contains_key(&a.full());
            if !all.iter().any(both) {
                let before: Vec<Sym> = ws.iter().take(at.len()).map(|w| crate::parse::names::split_sym(*w).map_or(*w, |(_, f)| f)).collect();
                return Err(not_of_one(&before, f, &all, &of));
            }
            all.retain(both);
        }
        if at.insert(f, at.len()).is_some() {
            return Err(format!(".{f} is written twice in one change"));
        }
    }
    Ok((all, at))
}

/// The place of each field changed in the order written.
type FieldPlaces = crate::hash::FastMap<Sym, usize>;

/// The step that changes the fields `fields` of a value of `alias`.
fn change_of(alias: Arc<Alias>, fields: Vec<Sym>) -> Result<crate::host::builtins::BuiltinRef, String> {
    let mut params = Vec::with_capacity(fields.len());
    for f in &fields {
        params.push(Param { name: *f, ty: alias.field_type(*f, "change")?.clone(), rep: Rep::One, tail: false, literal: None, closure: false, mutable: false, rust: None });
    }
    let places = fields.iter().map(|f| alias.tags.iter().map(|t| t.place_of(*f).expect("a field of every tag")).collect()).collect();
    let last = Some(Param { name: Sym::X, ty: alias.ty.clone(), rep: Rep::One, tail: false, literal: None, closure: false, mutable: false, rust: None });
    let name = alias.getter_name(Sym::UNDERSCORE);
    let sig = Sig { name, module: alias.module, params, last, result: alias.ty.clone(), pure: true, at: false, doc: crate::types::no_doc(), wheres: Vec::new(), settles: Default::default(), names: Default::default(), op: None };
    let maker = crate::host::builtins::Maker::Change(alias.seq, fields.clone());
    Ok(crate::host::builtins::made(maker, sig, move || Impl::Change(Arc::new(Changes { fields, of: Some(Changed { alias, places }) })), false))
}

/// The type that has the field written `.w` here, `w` being `FIELD`, `TYPE.FIELD` or
/// `MODULE.TYPE.FIELD`, and the field; `verb`, what is done with it.
fn field_here(w: Sym, verb: &str) -> Result<(Arc<Alias>, Sym), String> {
    let Some((t, f)) = crate::parse::names::split_sym(w) else {
        let found = crate::parse::names::with(|s| s.with_field(w));
        return match &found[..] {
            [a] => Ok((a.clone(), w)),
            [] => {
                let known = crate::parse::names::with(|s| s.seen_fields());
                let near = crate::sema::warn::nearest(&w, known.iter().map(|g| g.as_str())).map_or_else(String::new, |g| format!("; did you mean .{g}?"));
                Err(format!("no type here has a field {w}{near}"))
            }
            many => {
                Err(format!(".{w} is a field of {}: write .TYPE.{w}", shown_types(many)))
            }
        };
    };
    let Some(a) = lookup(&t).map_err(|e| format!(".{w}: {e}"))? else {
        let (named, known) = crate::parse::names::with(|s| {
            let all: Vec<_> = s.fielded().into_iter().filter(|a| !a.fields().is_empty()).collect();
            (all.iter().find(|a| a.name == t).map(|a| a.full()), all.iter().map(|a| s.shown_type(a.full())).collect::<Vec<_>>())
        });
        if crate::parse::names::with(|s| !s.with_field(t).is_empty()) {
            let step = if verb == "change" { format!("(.{t} = (.{t} |> (.{f} = ...)))") } else { format!(".{t} |> .{f}") };
            return Err(format!(".{w}: {t} is a field, not a type: write {step}"));
        }
        let said = format!(".{w}: no type {t} is seen here");
        return Err(match named {
            Some(g) => format!("{said}; {t} is not opened: write .{}.{f}", crate::parse::names::shown_full_type(g)),
            None => crate::sema::warn::unknown(said, &t, known.iter().map(String::as_str)),
        });
    };
    match a.fields()[..] {
        [] => Err(format!("{t} has no fields with names: {verb} it with case")),
        _ if a.has_field(f) => Ok((a, f)),
        ref known => Err(no_field(&t, f, known)),
    }
}

/// `all` as a sentence lists them: `a, b and c`.
fn listed(all: impl Iterator<Item = String>) -> String {
    let mut all: Vec<String> = all.collect();
    let last = all.pop().unwrap_or_default();
    if all.is_empty() { last } else { format!("{} and {last}", all.join(", ")) }
}

impl<'a> crate::sema::elab::Elab<'a> {
    /// The argument `x` of the tag `tag` of the signature `s` written by its fields, `.NAME = VALUE`;
    /// `None` for any other, also after a tag without fields.
    pub(crate) fn by_fields(&mut self, tag: Sym, s: &Sig, x: &Syn) -> Result<Option<Pipe>, CheckError> {
        let ps = match &x.node {
            Node::Tuple(ps) => &ps[..],
            Node::Paren(p) => std::slice::from_ref(p),
            _ => return Ok(None),
        };
        let lhs = |p: &'_ crate::parse::syntax::Pipeline| match &p.stages[0].items[0].node {
            Node::Assign(Lhs::Field(n), _) => Some((*n, true)),
            Node::Assign(Lhs::Name(n) | Lhs::Typed(n, _), _) => Some((*n, false)),
            _ => None,
        };
        if ps.iter().all(|p| lhs(p).is_none()) {
            return Ok(None);
        }
        let Some((alias, i)) = tag_of(s.full_name()) else { return Ok(None) };
        let names: Vec<Option<(Sym, bool)>> = ps.iter().map(lhs).collect();
        let def = &alias.tags[i];
        let dotted = names.iter().flatten().any(|(_, dot)| *dot);
        // An error about the tag is at its name, written before what it is given.
        let about_tag = |e: String| match x.at.checked_sub(1).map(|k| self.tok_text(k)) {
            Some(Some(w)) if w.rsplit('.').next() == Some(tag.as_str()) => self.about_tok(x.at - 1, e),
            _ => e.into(),
        };
        if def.fields.is_empty() {
            let unseen = |n: Sym| crate::parse::names::with(|s| crate::parse::names::split_sym(n).is_none() && s.with_field(n).is_empty());
            let wrong = names.iter().flatten().any(|(n, dot)| *dot && unseen(*n)) && !def.may_take_change();
            return if wrong { Err(about_tag(def.no_names(tag))) } else { Ok(None) };
        }
        let part = |i: usize| &ps[i].stages[0].items[0];
        if (dotted || ps.len() > 1) && let Some((i, (n, _))) = names.iter().enumerate().find_map(|(i, n)| n.filter(|(n, dot)| !dot && def.fields.contains(n)).map(|n| (i, n))) {
            return Err(self.about(part(i), format!("write a field with its dot: .{n} = ...")));
        }
        if !dotted {
            return Ok(None);
        }
        let fs: Option<Vec<Sym>> = names.iter().map(|n| n.filter(|(_, dot)| *dot).map(|(n, _)| n)).collect();
        let Some(fs) = fs else {
            let plain = names.iter().position(|n| !n.is_some_and(|(_, dot)| dot)).unwrap_or(0);
            return Err(self.about(part(plain), format!("{tag} takes every position by its field or none: ({tag} (.FIELD = VALUE, ...))")));
        };
        let at = def.places(tag, fs.iter().copied()).map_err(|(i, e)| self.about(part(i), e))?;
        let mut given = vec![false; def.fields.len()];
        at.iter().for_each(|k| given[*k] = true);
        let missing: Vec<String> = (0..def.fields.len()).filter(|k| !given[*k]).map(|k| def.fields[k].to_string()).collect();
        if !missing.is_empty() {
            return Err(about_tag(format!("{tag} needs the field{} {}", if missing.len() == 1 { "" } else { "s" }, listed(missing.into_iter()))));
        }
        let values = ps.iter().map(|p| self.inside(|e| e.position(p, true))).collect::<Result<Vec<_>, _>>()?;
        let p = Pipe::Tuple(values.into(), Default::default(), Some(fs.into_iter().zip(at).collect()));
        Ok(Some(p.placed(self.at(x))))
    }

    /// The item that starts at token `at` as written.
    fn item_text(&self, at: usize) -> String {
        let mut s = String::new();
        let mut depth = 0;
        for k in at.. {
            let t = self.tok(k);
            match t.as_str() {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ => {}
            }
            if !(s.is_empty() || s.ends_with('(') || t == ")" || t == ",") {
                s.push(' ');
            }
            s += &t;
            if depth <= 0 {
                return s;
            }
        }
        s
    }

    /// The pattern `x` of a branch of a `case`.
    fn pattern<'s>(&self, x: &'s Syn<'s>) -> Result<Pat<'s>, CheckError> {
        let r = match &x.node {
            Node::Name(t) if *t == "_" => Ok(Pat::Blank),
            Node::Name(t) => self.tagged(*t, None, None),
            Node::Tuple(ps) => self.positions(ps),
            Node::Paren(_) => self.with_tag(x, true),
            _ => Err(self.no_pattern(x, true).into()),
        };
        r.map_err(|e| self.about(x, e))
    }

    /// The error of `x`, no pattern of a branch (`whole`) or in one.
    fn no_pattern(&self, x: &Syn, whole: bool) -> String {
        let expected = if whole { "a branch of case: TAG, (TAG PATTERN), (PATTERN, ...) or _" } else { "a pattern: NAME, _, TAG, (TAG PATTERN) or (PATTERN, ...)" };
        format!("expected {expected}; found {}", self.item_text(x.at))
    }

    /// The pattern `x` in another, where a name that is no tag is bound.
    fn inner<'s>(&self, x: &'s Syn<'s>) -> Result<Pat<'s>, CheckError> {
        deep(|| match &x.node {
            Node::Name(t) if *t == "_" => Ok(Pat::Blank),
            Node::Name(n) => self.named(*n, None),
            Node::Typed(n, t) => Ok(Pat::Name(*n, Some(t))),
            Node::Tuple(ps) => self.positions(ps),
            Node::Paren(_) => self.with_tag(x, false),
            _ => Err(CheckError::from(self.no_pattern(x, false))),
        })
        .map_err(|e| self.about(x, e))
    }

    fn named<'s>(&self, n: Sym, t: Option<&'s TypeToks<'s>>) -> Result<Pat<'s>, CheckError> {
        // A hidden tag that the pattern cannot bind as a name either is `tagged`'s error.
        let tag = t.is_none() && (self.param(n).is_some() || !self.own_local(n)) && crate::parse::names::with(|s| s.pattern_tag(n))?.is_some();
        if tag { self.tagged(n, None, None) } else { Ok(Pat::Name(n, t)) }
    }

    fn positions<'s>(&self, ps: &'s [Pipeline<'s>]) -> Result<Pat<'s>, CheckError> {
        let one = |p: &'s Pipeline<'s>| match p.single() {
            Some(x) => self.inner(x),
            None => Err(self.about(&p.stages[0].items[0], format!("expected one pattern at each position of (PATTERN, ...), found {}", self.item_text(p.stages[0].items[0].at)))),
        };
        Ok(Pat::Tuple(ps.iter().map(one).collect::<Result<_, _>>()?))
    }

    /// The pattern `(TAG PATTERN)`.
    fn with_tag<'s>(&self, x: &'s Syn<'s>, whole: bool) -> Result<Pat<'s>, CheckError> {
        let Some([head @ Syn { node: Node::Name(t), .. }, v]) = x.head_stage().map(|s| &s.items[..]) else { return Err(self.no_pattern(x, whole).into()) };
        let by_field = |p: &Pipeline| matches!(p.single(), Some(Syn { node: Node::Assign(..), .. }));
        let taken = match &v.node {
            Node::Paren(p) if by_field(p) => std::slice::from_ref(p),
            Node::Tuple(ps) if ps.iter().any(by_field) => &ps[..],
            Node::Assign(..) => return Err(self.no_pattern(x, whole).into()),
            _ => {
                let p = self.inner(v)?;
                return self.tagged(*t, Some(p), None).map_err(|e| self.about(head, e));
            }
        };
        let taken = taken.iter().map(|p| self.taken_field(*t, p).map_err(|e| self.about(&p.stages[0].items[0], e))).collect::<Result<Vec<_>, _>>()?;
        self.tagged(*t, None, Some(taken)).map_err(|e| self.about(head, e))
    }

    /// `PATTERN = .FIELD` in a pattern of the tag `tag`.
    fn taken_field<'s>(&self, tag: Sym, p: &'s Pipeline<'s>) -> Result<(Pat<'s>, Sym), CheckError> {
        let (lhs, rhs) = match p.single().map(|x| &x.node) {
            Some(Node::Assign(Lhs::Field(f), _)) => return Err(format!("a pattern writes the new name first: ({tag} (NAME = .{f}))").into()),
            Some(Node::Assign(lhs, rhs)) => (lhs, rhs),
            _ => return Err(format!("a pattern takes every position by its field or none: ({tag} (NAME = .FIELD, ...))").into()),
        };
        let pat = match lhs {
            Lhs::Name(n) if *n == "_" => Pat::Blank,
            Lhs::Name(n) => self.named(*n, None)?,
            Lhs::Typed(n, t) => Pat::Name(*n, Some(t)),
            Lhs::Pattern(x) => self.inner(x)?,
            Lhs::Names(_) | Lhs::Field(_) => unreachable!("read as a pattern"),
        };
        match &rhs.node {
            Node::Field(f) => Ok((pat, *f)),
            Node::Name(f) => Err(format!("write a field with its dot: {} = .{f}", pat.text()).into()),
            _ => Err(format!("a pattern takes a field as ({tag} ({} = .FIELD))", pat.text()).into()),
        }
    }

    /// The pattern of the tag written as `tag`, with the pattern `carries` of what it carries, or those of the
    /// fields `taken`.
    fn tagged<'s>(&self, tag: Sym, carries: Option<Pat<'s>>, taken: Option<Vec<(Pat<'s>, Sym)>>) -> Result<Pat<'s>, CheckError> {
        let found = crate::parse::names::with(|s| match s.pattern_tag(tag)? {
            None => s.resolve_tag(tag),
            found => Ok(found),
        })?;
        if let Some(f) = found.filter(|_| self.own_local(tag)) {
            let what = if self.param(tag).is_some() { "parameter" } else { "variable" };
            return Err(format!("{tag} is a {what} here, which hides the tag: write {}", crate::parse::names::shown_full(f)).into());
        }
        let found = found.and_then(tag_of);
        if found.is_none() && crate::parse::names::resolve(tag).is_some() {
            return Err(format!("{tag} is no tag: expected TAG or (TAG PATTERN)").into());
        }
        let Some((alias, at)) = found else {
            let all: Vec<&str> = crate::parse::names::with(|s| s.tags.keys().map(|k| k.name.as_str()).collect());
            return Err(crate::sema::warn::unknown(format!("unknown name {tag}"), &tag, all).into());
        };
        let def = &alias.tags[at];
        let (carries, fields) = match taken {
            None => (carries, None),
            Some(taken) if def.carries.is_none() => {
                let all: Vec<String> = taken.iter().map(|(p, f)| format!("{} = .{f}", p.text())).collect();
                return Err(format!("{tag} carries no value: write {tag}, not ({tag} ({}))", all.join(", ")).into());
            }
            Some(taken) => {
                let places = def.places(tag, taken.iter().map(|(_, f)| *f)).map_err(|(_, e)| e)?;
                let mut ps: Vec<Pat> = def.fields.iter().map(|_| Pat::Blank).collect();
                for ((p, _), k) in taken.into_iter().zip(&places) {
                    ps[*k] = p;
                }
                let p = if ps.len() == 1 { ps.pop().expect("a field") } else { Pat::Tuple(ps) };
                (Some(p), Some(places))
            }
        };
        let none = def.carries.is_none();
        let p = Pat::Tag(Box::new(Tagged { name: tag, alias, at, carries, fields }));
        match &p {
            Pat::Tag(t) if none && t.carries.is_some() => Err(format!("{tag} carries no value: write {tag}, not {}", p.text()).into()),
            _ => Ok(p),
        }
    }

    /// The place that binds what `p`, a part of the pattern `pat`, names, and the type written for it.
    fn bound_place(&mut self, p: &Pat, pat: &str) -> Result<(Slot, Option<Ty>), CheckError> {
        deep(|| -> Result<_, CheckError> {
            Ok(match p {
                Pat::Blank => (Slot::Blank, None),
                Pat::Name(n, Some(t)) if *n == Sym::UNDERSCORE => return Err(blank_typed(t, pat)),
                Pat::Name(n, t) => {
                    let t = self.branch_type(*n, *t, pat)?;
                    (self.branch_slot(*n, t.as_ref())?, t)
                }
                Pat::Tuple(ps) => {
                    let all = ps.iter().map(|p| self.bound_place(p, pat)).collect::<Result<Vec<_>, _>>()?;
                    if all.iter().all(|(x, _)| matches!(x, Slot::Blank)) {
                        return Ok((Slot::Blank, None));
                    }
                    let (slots, types): (Vec<Slot>, Vec<Option<Ty>>) = all.into_iter().unzip();
                    (Slot::Names(slots.into(), crate::sema::ast::names_written(types)), None)
                }
                Pat::Tag(t) => match t.carries.as_ref().map(|p| self.bound_place(p, pat)).transpose()? {
                    None | Some((Slot::Blank, _)) => (Slot::Blank, None),
                    Some((x, ty)) => (Slot::Carried(t.alias.tags[t.at].ctor.clone(), Arc::new(x), ty.map(Arc::new)), None),
                },
            })
        })}

    /// The type `t` written for `n` in the branch `pat` of a `case`.
    fn branch_type(&self, n: Sym, t: Option<&TypeToks>, pat: &str) -> Result<Option<Ty>, CheckError> {
        t.map(|t| Ty::read(t).map_err(|e| e.map(|e| format!("{n}:{} in {pat}: {e}", t.text())))).transpose()
    }

    /// The variable a branch of a `case` binds as `n`: a function variable where the type `t`
    /// written for it is a function type, else a value variable.
    fn branch_slot(&mut self, n: Sym, t: Option<&Ty>) -> Result<Slot, CheckError> {
        self.local_name(n)?;
        let Some(ty) = t.filter(|t| t.is_function()) else {
            self.values.push_own(n);
            return Ok(Slot::Local(self.local(n), Holds::Value));
        };
        if let Some(k) = self.local_kind(n).filter(|k| *k != "function") {
            return Err(format!("{n} is a {k} variable, so it cannot hold a function value").into());
        }
        self.fns.push((n, ty.clone()), self.here.clone());
        Ok(Slot::Local(self.local(n), Holds::Fn(ty.clone(), Default::default())))
    }

    /// `(case PAT BODY ... [X])`, the items after `case` in `x`.
    pub(crate) fn case_form(&mut self, x: &Syn) -> Result<Pipe, CheckError> {
        let items = &x.head_stage().expect("a call").items[1..];
        let (branches, value) = match items.len() % 2 {
            1 => (&items[..items.len() - 1], items.last()),
            _ => (items, None),
        };
        let mut pats = Vec::with_capacity(branches.len() / 2);
        for pair in branches.chunks(2) {
            pats.push(self.pattern(&pair[0])?);
        }
        if let Some(k) = pats.iter().position(|p| matches!(p, Pat::Blank))
            && k + 1 < pats.len()
        {
            return Err("the branch _ of case comes last".into());
        }
        if matches!(pats.first(), None | Some(Pat::Blank)) {
            return Err("case needs a branch for a tag or a tuple, which tells the type it takes apart".into());
        }
        let mut told = Told::default();
        let whole = told.unknown();
        for p in &pats {
            let Err((part, has, why)) = told.take(&whole, p) else { continue };
            let all = p.text();
            let has = told.all(&has).0;
            return Err(match part == all {
                true => format!("case takes {has}; {why}").into(),
                false => format!("in {all}, {part} stands for {has}; {why}").into(),
            });
        }
        let (of, vars) = told.all(&whole);
        let shapes: Vec<Shape> = pats.iter().map(Pat::shape).collect();
        let tests = patterns::tests(&of, &shapes.iter().collect::<Vec<_>>());
        if let Some(k) = (0..pats.len()).find(|k| !tests.runs[*k] && !matches!(pats[*k], Pat::Blank)) {
            return Err(format!("the branch {} of case never runs: the branches before it take all it matches", pats[k].text()).into());
        }
        if let Some(first) = tests.missing.first() {
            let more = if tests.more == 0 { String::new() } else { format!(" and {} more", tests.more) };
            return Err(format!("case on {of} has no branch for {}{more}: write {first} BODY, or _ BODY", tests.missing.join(" and ")).into());
        }
        let idle = matches!(pats.last(), Some(Pat::Blank)) && tests.runs.last() == Some(&false);
        let outer = self.apart.len();
        let mut out: Vec<(Branch, Option<Ty>, Pipe)> = Vec::with_capacity(pats.len());
        for ((p, shape), pair) in pats.iter().zip(shapes).zip(branches.chunks(2)) {
            let (mut text, mut names) = (String::new(), Vec::new());
            p.write(&mut text, &mut names);
            let (form, on, part) = match p {
                Pat::Tag(t) => match of.carried(t.alias.tags[t.at].name) {
                    Some(c) => (Form::Carried, Some(c), t.carries.as_ref()),
                    None => (Form::Bare, None, None),
                },
                p => (Form::Whole, Some(of.clone()), Some(p)),
            };
            let mut steps = Vec::new();
            let (values, fns) = (self.values.mark(), self.fns.len());
            let mut own = Vec::new();
            p.names(&mut own);
            for n in own.iter().filter(|n| **n != Sym::UNDERSCORE) {
                self.apart.push(*n, apart((*n).into()));
            }
            let given = crate::sema::ast::given_value();
            match part {
                None => {}
                Some(Pat::Name(v, t)) if *v != Sym::UNDERSCORE => steps.push(match self.branch_type(*v, *t, &text)? {
                    Some(t) if t.is_function() => Pipe::Bind(self.branch_slot(*v, Some(&t))?, given.into(), Default::default(), None),
                    t => self.bind_as(*v, t, given, true)?,
                }),
                Some(p) => match self.bound_place(p, &text)?.0 {
                    Slot::Blank => {}
                    Slot::Names(ref slots, ref written) => steps.push(Pipe::Unpack(slots.clone(), given.into(), written.clone())),
                    x => steps.push(Pipe::Bind(x, given.into(), Default::default(), None)),
                },
            }
            if matches!(form, Form::Bare) && matches!(pair[1].node, Node::Assign(..)) {
                return Err(crate::parse::reader::NO_ASSIGN.into());
            }
            steps.push(self.inside(|e| e.stage(&pair[1]))?);
            let binds = steps.len() > 1;
            self.apart.truncate(outer);
            let body = crate::sema::elab::seq_of(steps);
            self.values.end_branch(values);
            self.fns.end_branch(fns, &own);
            let fields = if let Pat::Tag(t) = p { t.fields.as_ref().map(|_| t.alias.tags[t.at].fields.clone()) } else { None };
            out.push((Branch { shape, form, pat: text, binds, fields, names }, on, body));
        }
        let nothing_at: Vec<bool> = out.iter().map(|(s, _, b)| !crate::sema::judge::gives(b, s.form != Form::Bare)).collect();
        let nothing = nothing_at.iter().all(|n| *n);
        if !nothing && let Some(k) = nothing_at.iter().position(|n| *n) {
            return Err(format!("the branch {} of case gives no value, where the others give one", out[k].0.pat).into());
        }
        let value = value.map(|v| self.stage(v)).transpose()?;
        Ok(case_on(of, vars, out, nothing, idle, value))
    }
}

/// The `case` on a value of type `of`, of `vars` type variables, of the branches `branches`, each with the
/// type of what it runs on and its body, applied to `value` where one is written.
fn case_on(of: Ty, vars: u32, branches: Vec<(Branch, Option<Ty>, Pipe)>, nothing: bool, idle: bool, value: Option<Pipe>) -> Pipe {
    let r = Ty::Var(vars);
    let param = |name, ty| Param { name, ty, rep: Rep::One, tail: false, literal: None, closure: false, mutable: false, rust: None };
    let (mut params, mut shape, mut out) = (Vec::with_capacity(branches.len() + 1), Vec::with_capacity(branches.len()), Vec::with_capacity(branches.len() + 1));
    for (b, on, body) in branches {
        params.push(param(b.shape.tag().unwrap_or(Sym::UNDERSCORE), on.map_or(r.clone(), |t| Ty::func(t, r.clone()))));
        shape.push(b);
        out.push(body);
    }
    let x = param(Sym::X, of);
    let (last, result) = match nothing {
        true => {
            params.push(x);
            (None, Ty::Nothing)
        }
        false => (Some(x), r),
    };
    let sig = Sig { name: Sym::CASE, module: Sym::EMPTY, params, last, result, pure: true, at: false, doc: crate::types::no_doc(), wheres: Vec::new(), settles: Default::default(), names: Default::default(), op: None };
    let maker = crate::host::builtins::Maker::Case(shape.clone(), idle);
    let cases = Arc::new(Cases { branches: shape, nothing, idle });
    let b = crate::host::builtins::made(maker, sig, move || Impl::Case(cases), false);
    out.extend(value);
    Pipe::App(Fun::Builtin(b), out.into())
}

/// The error of `_:T` in the pattern `pat`.
pub(crate) fn blank_typed(t: &TypeToks, pat: &str) -> CheckError {
    CheckError::about(Some(&crate::parse::source::written(t.text())), format!("_:{} in {pat}: _ binds nothing, so no type is written for it", t.text()))
}
