//! The types of Tenon and the signatures of functions: `Ty`, `Param`, `Sig`.

use crate::error::CheckError;
pub(crate) mod declared;
pub mod notation;
pub(crate) mod patterns;
mod shared;
pub(crate) mod sums;
pub(crate) mod traits;
pub(crate) mod tuples;

use crate::parse::reader::TypeCx;
use crate::host::rep::Carrier;
use crate::parse::syntax::TypeToks;
use super::sym::{Full, Sym};
use std::fmt;
use std::sync::{Arc, LazyLock};

/// A foreign type a registered source declares by an item `(foreign NAME CARRIER)` or
/// `(foreign (NAME PARAM ...) CARRIER)`.
#[derive(Debug)]
pub struct ForeignType {
    pub name: Sym,
    pub params: Vec<Sym>,
    pub carrier: Carrier,
    pub module: Sym,
    pub doc: String,
    /// `@clone`: compiled code holds a value of this `obj` type as its Rust type, cloned (a
    /// host's `Foreign + Clone`), not in an `Rc`.
    pub cloned: bool,
    /// The Rust type registered for it, where its library has code.
    pub(crate) rust: Option<crate::host::registry::RustType>,
}

/// The arguments of a foreign type without parameters.
pub(crate) fn no_args() -> Tys {
    Tys::default()
}

/// The types a foreign type or a tuple holds, with what is known of them together, which no walk of them
/// finds: their variables, the references to sums outside them and their hash; none for no types.
#[derive(Clone, Default)]
pub struct Tys(Option<Arc<TysData>>);

/// The lists and the sums mapped (`Ty::map_shared`), by their places: each, held so that its place stays
/// its own, and what it became.
#[derive(Default)]
pub(crate) struct Mapped {
    lists: crate::hash::FastMap<usize, (Tys, Tys)>,
    sums: crate::hash::FastMap<usize, (Arc<Sum>, Arc<Sum>)>,
}

/// Where a large type is kept (`Ty::kept_at`).
#[doc(hidden)]
pub type KeptAt = (std::mem::Discriminant<Ty>, usize, usize);

/// What `Ty::walk` made of the large parts.
#[derive(Default)]
struct Walked {
    /// What it makes of a part that refers to no sum around it is the same at every depth.
    closed: bool,
    /// By the place of the part and the `Rec`s around it: the part, held so that its place stays its own, and
    /// what it became.
    made: crate::hash::FastMap<(KeptAt, u32), (Ty, Ty)>,
}

#[cfg(test)]
thread_local! {
    /// How often a walk of types came to a part.
    pub(crate) static CAME_TO: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a part that a walk of types comes to.
#[inline(always)]
pub(crate) fn came_to() {
    #[cfg(test)]
    CAME_TO.set(CAME_TO.get() + 1);
}

struct TysData {
    /// The largest variable they hold, plus 1; 0 without any.
    vars: u32,
    /// How many `Rec`s around them they refer to the outermost of; 0 where to none.
    outer: u32,
    size: u32,
    hash: u64,
    items: Items,
}

enum Items {
    One(Ty),
    Many(Box<[Ty]>),
}

impl Items {
    fn all(&self) -> &[Ty] {
        match self {
            Items::One(t) => std::slice::from_ref(t),
            Items::Many(ts) => ts,
        }
    }
}

impl Tys {
    /// The list of the one type `t`.
    pub fn one(t: Ty) -> Tys {
        Tys::made(Items::One(t))
    }

    fn made(items: Items) -> Tys {
        let ts = items.all();
        if ts.is_empty() {
            return Tys(None);
        }
        let (mut vars, mut outer, mut size, mut hash) = (0, 0, 0u32, ts.len() as u64);
        for t in ts {
            (vars, outer, size, hash) = (vars.max(t.var_count()), outer.max(t.outer()), size.saturating_add(t.size()), mix(hash, t.shape_hash()));
        }
        let data = TysData { vars, outer, size, hash, items };
        Tys(Some(if size < shared::SIZE { Arc::new(data) } else { shared::list(data) }))
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// The place of the list they share, for a table keyed by it while it holds them; 0 for none.
    pub fn place(&self) -> usize {
        self.0.as_ref().map_or(0, |d| Arc::as_ptr(d) as usize)
    }

    fn mapped(&self, done: &mut Mapped, lists: bool, f: &mut dyn FnMut(u32) -> Ty) -> Tys {
        if !lists && self.size() < shared::SIZE || !self.has_vars() {
            return self.iter().map(|t| t.mapped(done, lists, f)).collect();
        }
        if let Some((_, to)) = done.lists.get(&self.place()) {
            return to.clone();
        }
        let to: Tys = self.iter().map(|t| t.mapped(done, lists, f)).collect();
        done.lists.insert(self.place(), (self.clone(), to.clone()));
        to
    }

    /// Whether they hold a type variable.
    #[inline]
    pub fn has_vars(&self) -> bool {
        self.vars() > 0
    }

    #[inline]
    fn vars(&self) -> u32 {
        self.0.as_ref().map_or(0, |d| d.vars)
    }

    #[inline]
    fn outer(&self) -> u32 {
        self.0.as_ref().map_or(0, |d| d.outer)
    }

    #[inline]
    fn hash(&self) -> u64 {
        self.0.as_ref().map_or(0, |d| d.hash)
    }

    #[inline]
    fn size(&self) -> u32 {
        self.0.as_ref().map_or(0, |d| d.size)
    }
}

/// The one type a function gives, kept as `Tys` keep theirs.
#[derive(Clone, PartialEq, Eq)]
pub struct Of(Tys);

impl From<Ty> for Of {
    fn from(t: Ty) -> Of {
        Of(Tys::one(t))
    }
}

impl std::ops::Deref for Of {
    type Target = Ty;

    #[inline]
    fn deref(&self) -> &Ty {
        &self.0[0]
    }
}

impl fmt::Debug for Of {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

impl std::ops::Deref for Tys {
    type Target = [Ty];

    #[inline]
    fn deref(&self) -> &[Ty] {
        self.0.as_ref().map_or(&[], |d| d.items.all())
    }
}

impl FromIterator<Ty> for Tys {
    fn from_iter<I: IntoIterator<Item = Ty>>(i: I) -> Tys {
        let mut i = i.into_iter();
        match (i.next(), i.next()) {
            (None, _) => Tys(None),
            (Some(t), None) => Tys::one(t),
            (Some(a), Some(b)) => Tys::made(Items::Many([a, b].into_iter().chain(i).collect())),
        }
    }
}

impl From<Vec<Ty>> for Tys {
    fn from(ts: Vec<Ty>) -> Tys {
        ts.into_iter().collect()
    }
}

impl<const N: usize> From<[Ty; N]> for Tys {
    fn from(ts: [Ty; N]) -> Tys {
        ts.into_iter().collect()
    }
}

impl PartialEq for Tys {
    #[inline]
    fn eq(&self, o: &Tys) -> bool {
        match (&self.0, &o.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.hash == b.hash && if a.size < shared::SIZE { **self == **o } else { shared::equal_lists(self, o) },
            _ => false,
        }
    }
}

impl Eq for Tys {}

impl fmt::Debug for Tys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[inline]
fn mix(h: u64, x: u64) -> u64 {
    (h.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95)
}

impl ForeignType {
    /// The item that declares it, without its Rust details (`@rust`, `@clone`).
    pub fn decl(&self) -> String {
        let attr = Elem::of(self.module, self.name).and_then(notation::of_foreign).map_or_else(String::new, |n| format!("@written {:?} ", n.pattern));
        format!("(foreign {attr}{} {})", self.written(), self.carrier.name())
    }

    /// `NAME`, or `(NAME PARAM ...)`.
    pub(crate) fn written(&self) -> String {
        match self.params.is_empty() {
            true => self.name.to_string(),
            false => format!("({} {})", self.name, self.params.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" ")),
        }
    }
}

/// An error where the head of the type `name` writes the parameters `params` other than as
/// distinct names without a module; `places` are where they are written, where known.
pub(crate) fn head_params(name: &str, params: &[Sym], places: &[crate::parse::source::Written]) -> Result<(), CheckError> {
    for (i, p) in params.iter().enumerate() {
        if !crate::parse::names::is_part(p) {
            return Err(CheckError::about(places.get(i), format!("{name}: a parameter of a type is a name without a module, as in ({name} a); found {p}")));
        }
        if params[..i].contains(p) {
            return Err(CheckError::about(places.get(i), format!("{name}: the parameters of a type are distinct; found {p} twice")));
        }
    }
    Ok(())
}

/// Every foreign type of the sources read, in the order read.
pub fn foreign_types() -> impl Iterator<Item = &'static ForeignType> + Clone {
    FOREIGN.iter()
}

/// Whether `w` names a foreign type where it is read (`foreign_named`), one or several.
pub(crate) fn is_foreign_name(w: &str) -> bool {
    !matches!(foreign_named(w), Ok(None))
}

/// The foreign types of the modules seen where a name is read that are named `n`.
fn seen_named(n: &str) -> impl Iterator<Item = Elem> + '_ {
    foreign_types().enumerate().filter(move |(_, t)| t.name == n && crate::parse::names::names_type_of(t.module, t.name)).map(|(i, _)| Elem(i as u8))
}

/// Whether the module `m`, read, has a foreign type named `n`.
pub(crate) fn has_foreign(m: Sym, n: Sym) -> bool {
    foreign_types().any(|t| t.module == m && t.name == n)
}

/// The foreign type the name `w` names where it is read: `M.NAME` the one of a module
/// written `M` there, and `NAME` the one of a module seen there, an error where several are.
pub(crate) fn foreign_named(w: &str) -> Result<Option<Elem>, String> {
    if let Some((m, n)) = crate::parse::names::qualified(w) {
        let n = Sym::of(n);
        return match crate::parse::names::types_at_here(Sym::of(m), n)[..] {
            [] => Ok(None),
            [m] => Ok(Elem::of(m, n)),
            ref all => Err(ambiguous_type(w, all.iter().map(|m| Full::new(*m, n)))),
        };
    }
    let mut found = seen_named(w);
    match (found.next(), found.next()) {
        (Some(e), None) => Ok(Some(e)),
        (None, _) => Ok(None),
        _ => {
            let mut all: Vec<Full> = seen_named(w).map(Elem::full).collect();
            all.sort_by_cached_key(|f| crate::host::registry::installed().order(f.module));
            Err(ambiguous_type(w, all.into_iter()))
        }
    }
}

/// The error of the type name `w` standing for each of `all`.
#[cold]
pub(crate) fn ambiguous_type(w: &str, all: impl Iterator<Item = Full>) -> String {
    let all: Vec<String> = all.map(crate::parse::names::shown_full_type).collect();
    let (last, rest) = all.split_last().expect("two");
    format!("{w} is ambiguous: {} and {last} are both visible; write one of them", rest.join(", "))
}

impl Elem {
    /// The foreign type `name` of the module `module`.
    pub fn of(module: Sym, name: Sym) -> Option<Elem> {
        foreign_types().position(|t| t.module == module && t.name == name).map(|i| Elem(i as u8))
    }

    /// Its full name.
    pub fn full(self) -> Full {
        Full::new(self.ty().module, self.ty().name)
    }

    /// How its name is written here: in full where its module is not seen (`prints_short`) or
    /// another type of its name is seen there.
    pub(crate) fn shown(self) -> String {
        let t = self.ty();
        match crate::parse::names::type_prints_short(t.module, t.name) {
            true => t.name.to_string(),
            false => crate::parse::names::shown_full_type(self.full()),
        }
    }
}

static FOREIGN: crate::host::registry::List<ForeignType> = crate::host::registry::List::new();

/// Adds the foreign types the sources `new` declare, each with the Rust type registered for it.
pub(crate) fn read_foreign_types(new: &[&'static crate::host::registry::Source]) -> Result<(), CheckError> {
    let reg = crate::host::registry::installed();
    let mut out: Vec<ForeignType> = Vec::new();
    for s in new {
        for item in &s.items()?.foreign {
            let t = s.read_item(item, |toks, src| foreign_type(toks, src, s.module, item.doc.as_deref(), &out))?;
            out.push(ForeignType { rust: reg.registered_type(Full::new(t.module, t.name)), ..t });
        }
    }
    if FOREIGN.len() + out.len() > u8::MAX as usize {
        return Err("the installed sources declare more than 255 foreign types".into());
    }
    FOREIGN.add(out);
    Ok(())
}

/// The foreign type the item `toks`, lexed from `src`, of the source of `module` declares, after the types
/// `before`.
pub(crate) fn foreign_type(toks: &[crate::parse::lexer::Token<'static>], src: &'static str, module: Sym, doc: Option<&str>, before: &[ForeignType]) -> Result<ForeignType, CheckError> {
    let crate::parse::reader::ForeignItem { attrs, name, params, carrier, written, .. } = crate::parse::reader::foreign_item_static(toks, src)?;
    let attr = |a: &str, e: String| CheckError::about(crate::parse::reader::attr_at(toks, src, a).as_ref(), e);
    let doc = doc.ok_or_else(|| format!("{name} has no description: write one comment line right before it"))?;
    if before.iter().any(|t| name == t.name && module == t.module) {
        return Err(format!("type {name} is declared twice").into());
    }
    head_params(&name, &params, &[]).or_else(|_| head_params(&name, &params, &crate::parse::reader::params_at(toks, src, params.len())))?;
    let carrier = match Carrier::named(&carrier) {
        Some(c) => c,
        None => return Err(format!("{name}: unknown carrier {carrier}; carriers: word float str obj").into()),
    };
    let mut cloned = false;
    for a in &attrs {
        if *a != "clone" {
            return Err(attr(a, format!("{name}: unknown attribute @{a}; known: @written @clone @rust")));
        }
        if carrier != Carrier::Obj {
            return Err(attr(a, format!("{name}: @clone is for a type carried as obj; found {}", carrier.name())));
        }
        cloned = true;
    }
    if let Some(p) = written {
        notation::shape_of(&p, &name, params.len()).map_err(|e| attr("written", e))?;
    }
    Ok(ForeignType { name, params, carrier, module, doc: doc.into(), cloned, rust: None })
}

/// A foreign type, by its place in `foreign_types`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Elem(u8);

impl Elem {
    pub(crate) fn number(self) -> u32 {
        self.0.into()
    }

    pub fn name(self) -> Sym {
        self.ty().name
    }

    /// Its declaration.
    pub fn ty(self) -> &'static ForeignType {
        FOREIGN.get(self.0 as usize).expect("a foreign type read")
    }

    /// The foreign type of the full name `w` (`io.text`).
    pub fn named(w: &str) -> Option<Elem> {
        let (m, n) = crate::parse::names::qualified(w)?;
        Elem::of(Sym::of(m), Sym::of(n))
    }
}

/// A parameter or result type.
#[derive(Clone, Debug, Eq)]
pub enum Ty {
    /// A value of a type a library registers (`term`), with its type arguments
    /// (`(table term num)`), as many as its parameters.
    Foreign(Elem, Tys),
    /// A type variable: in a declaration, the names by first appearance (`a` is 0); while a
    /// pipeline is checked, a variable of the inference (`infer::Infer`).
    Var(u32),
    /// The parameters, one or more, and the result: `A->B->C` takes `A` and `B` and gives `C`,
    /// `A->(B->C)` takes `A` alone and gives `B->C`.
    Fn(Tys, Of),
    /// `(A, B, ...)`: a tuple of two or more values, each position of its own type.
    Tuple(Tys),
    /// The result of a function declared without one (`print`, `assert`): a step that gives it
    /// passes on the value it is given.
    Nothing,
    /// `<tag: T | tag2 | ...>`: one of its tags, each with the value it carries.
    Sum(Arc<Sum>),
    /// A recursive sum, which refers to itself by `RecVar(0)` (de Bruijn); only an alias makes one.
    Rec(Arc<Sum>),
    /// The recursive sum `k` `Rec`s out.
    RecVar(u32),
}

impl PartialEq for Ty {
    #[inline]
    fn eq(&self, o: &Ty) -> bool {
        match (self, o) {
            (Ty::Foreign(e, ts), Ty::Foreign(f, us)) if ts.is_empty() && us.is_empty() => e == f,
            (Ty::Var(k), Ty::Var(j)) => k == j,
            _ if crate::interp::eval::stack_low() => crate::interp::eval::on_new_stack(|| self.eq(o)),
            (Ty::Foreign(e, ts), Ty::Foreign(f, us)) => e == f && ts == us,
            (Ty::RecVar(k), Ty::RecVar(j)) => k == j,
            (Ty::Fn(a, b), Ty::Fn(c, d)) => a == c && b == d,
            (Ty::Tuple(ts), Ty::Tuple(us)) => ts == us,
            (Ty::Nothing, Ty::Nothing) => true,
            (Ty::Sum(s), Ty::Sum(t)) | (Ty::Rec(s), Ty::Rec(t)) => Arc::ptr_eq(s, t) || s == t,
            _ => false,
        }
    }
}

/// Hashes as `==` compares: a sum by its definition and arguments.
impl std::hash::Hash for Ty {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        h.write_u64(self.shape_hash());
    }
}

/// The first of the variables that stand for the `_`s of a type a program writes, each the place
/// of its token past it: the check gives each of them a type of its own (`judge::read_ty`).
const HOLE: u32 = 1 << 31;

/// Whether the variable `k` stands for a `_` written.
fn is_hole(k: u32) -> bool {
    k >> 30 == HOLE >> 30
}

/// `Ty::Nothing`, where a reference to it outlives the expression that would write it.
pub(crate) static NOTHING: Ty = Ty::Nothing;

impl Drop for Ty {
    #[inline]
    fn drop(&mut self) {
        crate::interp::eval::drop_deep(self, || Ty::Nothing);
    }
}

/// The body of a type definition as read: its type, whether it refers to itself, and for each tag
/// that names the positions of what it carries their names.
pub(crate) struct AliasBody {
    pub(crate) ty: Ty,
    pub(crate) recursive: bool,
    pub(crate) fields: Vec<(Sym, Vec<Sym>)>,
}

/// A sum type: the type definition `(type ...)` that defines it, by its full name, with its
/// arguments, and its tags, sorted by name, each with the type of the value it carries. Two sums
/// are the same type when their definitions and arguments are the same.
#[derive(Clone, Debug)]
pub struct Sum {
    pub tags: Arc<[(Sym, Option<Ty>)]>,
    pub def: Full,
    pub args: Arc<[Ty]>,
    /// For each tag, whether its definition writes a tuple type for what it carries, whose positions a
    /// value of it holds in its own memory (`Value::Tag`); `None` where no tag does.
    positions: Option<Arc<[bool]>>,
    /// Of the types its tags carry and its arguments, as `TysData` says: their variables, the `Rec`s they refer
    /// to, the former inside its own where it is one, and their size; and the hash of its definition and arguments.
    vars: u32,
    outer: (u32, u32),
    size: u32,
    hash: u64,
}

impl PartialEq for Sum {
    fn eq(&self, o: &Sum) -> bool {
        self.hash == o.hash && self.def == o.def && if self.size < shared::SIZE { self.args == o.args } else { shared::equal_args(&self.args, &o.args) }
    }
}

impl Eq for Sum {}

impl Sum {
    /// The sum of the definition `def` given `args`, its tags `tags` as the definition writes them.
    pub fn new(tags: Arc<[(Sym, Option<Ty>)]>, def: Full, args: Arc<[Ty]>) -> Sum {
        let hash = args.iter().fold(mix(mix(args.len() as u64, def.module.0 as u64), def.name.0 as u64), |h, t| mix(h, t.shape_hash()));
        let positions = tags.iter().any(|(_, t)| matches!(t, Some(Ty::Tuple(_)))).then(|| tags.iter().map(|(_, t)| matches!(t, Some(Ty::Tuple(_)))).collect());
        let (mut vars, mut outer, mut size) = (0, (0, 0), 0u32);
        for (k, t) in tags.iter().filter_map(|(_, t)| t.as_ref()).map(|t| (0, t)).chain(args.iter().map(|t| (1, t))) {
            (vars, size) = (vars.max(t.var_count()), size.saturating_add(t.size()));
            let of = if k == 0 { &mut outer.0 } else { &mut outer.1 };
            *of = t.outer().max(*of);
        }
        Sum { tags, def, args, positions, vars, outer, size, hash }
    }

    /// The sum, one for all that are equal where it is large.
    pub fn shared(self) -> Arc<Sum> {
        if self.size < shared::SIZE { Arc::new(self) } else { shared::sum(self) }
    }

    /// The types it holds: those its tags carry, then its arguments.
    pub fn parts(&self) -> impl Iterator<Item = &Ty> {
        self.tags.iter().filter_map(|(_, t)| t.as_ref()).chain(self.args.iter())
    }

    /// The sum with `f` on the types its tags carry (`false`) and on its arguments (`true`).
    pub fn map(&self, f: &mut dyn FnMut(&Ty, bool) -> Ty) -> Sum {
        let tags = self.tags.iter().map(|(n, t)| (*n, t.as_ref().map(|t| f(t, false)))).collect();
        let args = self.args.iter().map(|t| f(t, true)).collect();
        Sum { positions: self.positions.clone(), ..Sum::new(tags, self.def, args) }
    }

    /// Whether the definition of its tag `n` writes a tuple type, whose positions a value of it holds in its
    /// own memory (`Value::Tag`).
    pub fn positions(&self, n: Sym) -> bool {
        self.positions.as_ref().is_some_and(|p| self.tags.binary_search_by_key(&n, |(t, _)| *t).is_ok_and(|k| p[k]))
    }

    fn mapped(self: &Arc<Sum>, done: &mut Mapped, lists: bool, f: &mut dyn FnMut(u32) -> Ty) -> Arc<Sum> {
        let at = Arc::as_ptr(self) as usize;
        if let Some((_, to)) = done.sums.get(&at) {
            return to.clone();
        }
        let to = self.map(&mut |t, _| t.mapped(done, lists, f)).shared();
        done.sums.insert(at, (self.clone(), to.clone()));
        to
    }

    /// The type a tag carries: `None` for a tag it lacks, `Some(None)` for one without a value.
    pub fn tag(&self, n: Sym) -> Option<Option<&Ty>> {
        self.tags.binary_search_by_key(&n, |(t, _)| *t).ok().map(|k| self.tags[k].1.as_ref())
    }

    /// The type of Rust compiled code holds its values as, where its definition is marked `@rust`.
    pub fn held_as(&self) -> Option<&'static sums::HeldSum> {
        sums::held_as(self.def)
    }

    /// Whether `o` is a sum of the same definition, whose arguments may differ.
    pub fn same_def(&self, o: &Sum) -> bool {
        self.def == o.def && self.args.len() == o.args.len()
    }
}

/// The description of a function that has none: empty, shared.
pub(crate) fn no_doc() -> Arc<str> {
    static EMPTY: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from(""));
    EMPTY.clone()
}

impl Ty {
    /// The number of a type variable.
    pub(crate) fn variable(&self) -> Option<u32> {
        match self {
            Ty::Var(k) => Some(*k),
            _ => None,
        }
    }

    /// The carrier of its values, for a foreign type.
    pub fn carrier(&self) -> Option<Carrier> {
        match self {
            Ty::Foreign(e, _) => Some(e.ty().carrier),
            _ => None,
        }
    }

    /// `A->B`, of one parameter.
    pub(crate) fn func(a: Ty, b: Ty) -> Ty {
        Ty::Fn(Tys::one(a), b.into())
    }

    /// The type of Rust its values are held as and the types its type parameters stand for, where it is a sum whose
    /// definition is marked `@rust`.
    #[inline]
    pub fn rust_sum(&self) -> Option<(sums::RustSum, &[Ty])> {
        match self {
            Ty::Sum(s) => s.held_as().map(|h| (h.rust, &s.args[..])),
            _ => None,
        }
    }

    /// `X` where it is the `@rust Option` type given `X`.
    #[inline]
    pub fn opt_of(&self) -> Option<&Ty> {
        match self.rust_sum() {
            Some((sums::RustSum::Option, [x])) => Some(x),
            _ => None,
        }
    }

    /// `A` and `E` where it is the `@rust Result` type given them.
    #[inline]
    pub fn result_of(&self) -> Option<(&Ty, &Ty)> {
        match self.rust_sum() {
            Some((sums::RustSum::Result, [a, e])) => Some((a, e)),
            _ => None,
        }
    }

    /// The full name of a foreign type (`io.text`, `num.num`, `list.array`).
    pub fn foreign_name(&self) -> Option<Full> {
        match self {
            Ty::Foreign(e, _) => Some(e.full()),
            _ => None,
        }
    }

    /// Whether an argument of this type is a function, written as a step or a function value.
    pub fn is_step(&self) -> bool {
        matches!(self, Ty::Fn(..))
    }

    /// Whether a value of this type is one a step gives or takes: no function or nothing.
    pub(crate) fn is_value(&self) -> bool {
        matches!(self, Ty::Foreign(..) | Ty::Var(_) | Ty::Sum(_) | Ty::Rec(_))
    }

    /// Whether this is a function value's type: its parameters and its result values, the
    /// result maybe a function value itself.
    pub(crate) fn is_function(&self) -> bool {
        match self {
            Ty::Fn(ps, r) => ps.iter().all(|t| *t != Ty::Nothing) && **r != Ty::Nothing && (!r.is_step() || r.is_function()),
            _ => false,
        }
    }

    /// Whether an argument of this function type is written as a step or an expression on the
    /// value it is given: one parameter, of a type a step gives.
    pub(crate) fn reads_given(&self) -> bool {
        self.one_param().is_some_and(|(a, _)| a.is_argument())
    }

    /// The parameter and the result of a function type of one parameter.
    pub(crate) fn one_param(&self) -> Option<(&Ty, &Ty)> {
        match self {
            Ty::Fn(ps, r) => match &ps[..] {
                [a] => Some((a, r)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether this is the type of a function without a result (`print`'s): errors write it as
    /// such, not as a type.
    pub(crate) fn no_result(&self) -> bool {
        matches!(self, Ty::Fn(..)) && matches!(self.params_of().1, Ty::Nothing)
    }

    /// Whether a value of this type is one an argument of a value parameter gives: no
    /// function or nothing.
    pub(crate) fn is_argument(&self) -> bool {
        !matches!(self, Ty::Fn(..) | Ty::Nothing)
    }

    /// The parameter types of a function type, in order, and its result; none and itself for
    /// another type.
    pub fn params_of(&self) -> (&[Ty], &Ty) {
        match self {
            Ty::Fn(ps, r) => (ps, r),
            t => (&[], t),
        }
    }

    /// The function type that takes `params` in order and gives `result`; `result` itself
    /// without parameters.
    pub(crate) fn function(params: &[Ty], result: Ty) -> Ty {
        match params {
            [] => result,
            ps => Ty::Fn(ps.iter().cloned().collect(), result.into()),
        }
    }

    /// For a function type of several parameters: that of the first alone, which gives the function
    /// of the others.
    pub(crate) fn curried(&self) -> Option<Ty> {
        match self {
            Ty::Fn(ps, r) if ps.len() > 1 => Some(Ty::func(ps[0].clone(), Ty::function(&ps[1..], (**r).clone()))),
            _ => None,
        }
    }

    /// For a function type of several parameters: that of a tuple of them.
    pub(crate) fn tupled(&self) -> Option<Ty> {
        match self {
            Ty::Fn(ps, r) if ps.len() > 1 => Some(Ty::func(Ty::Tuple(ps.clone()), (**r).clone())),
            _ => None,
        }
    }

    /// The types of the positions of a tuple type.
    pub fn positions(&self) -> Option<&[Ty]> {
        match self {
            Ty::Tuple(ts) => Some(ts),
            _ => None,
        }
    }

    /// Whether it holds a type variable.
    pub(crate) fn has_vars(&self) -> bool {
        self.var_count() > 0
    }

    /// How many `Rec`s around it it refers to the outermost of, 0 where to none: it is the same type wherever
    /// it stands.
    pub(crate) fn outer(&self) -> u32 {
        match self {
            Ty::RecVar(k) => k + 1,
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.outer(),
            Ty::Sum(s) => s.outer.0.max(s.outer.1),
            Ty::Rec(s) => s.outer.0.saturating_sub(1).max(s.outer.1),
            Ty::Fn(ps, r) => ps.outer().max(r.0.outer()),
            _ => 0,
        }
    }

    /// The number of its parts, the types the tags of a sum carry among them.
    fn size(&self) -> u32 {
        1u32.saturating_add(match self {
            Ty::Foreign(_, ts) | Ty::Tuple(ts) => ts.size(),
            Ty::Sum(s) | Ty::Rec(s) => s.size,
            Ty::Fn(ps, r) => ps.size().saturating_add(r.0.size()),
            _ => 0,
        })
    }

    /// A hash of its structure, as `==` compares: a sum by its definition and arguments.
    pub(crate) fn shape_hash(&self) -> u64 {
        match self {
            Ty::Foreign(e, ts) => mix(mix(1, e.0 as u64), ts.hash()),
            Ty::Var(k) => mix(2, *k as u64),
            Ty::Tuple(ts) => mix(3, ts.hash()),
            Ty::Sum(s) => mix(4, s.hash),
            Ty::Rec(s) => mix(5, s.hash),
            Ty::RecVar(k) => mix(6, *k as u64),
            Ty::Nothing => 7,
            Ty::Fn(ps, r) => mix(mix(8, ps.hash()), r.0.hash()),
        }
    }

    /// The type of the `_` whose token is at `at`.
    pub(crate) fn hole(at: usize) -> Ty {
        Ty::Var(HOLE + at as u32)
    }

    /// Whether it is a `_` written.
    pub(crate) fn is_hole(&self) -> bool {
        matches!(self, Ty::Var(k) if is_hole(*k))
    }

    /// Whether it holds a `_` written.
    pub(crate) fn has_holes(&self) -> bool {
        self.holds(true, &mut |t| match t {
            Ty::Var(k) => Some(is_hole(*k)),
            t => (t.var_count() <= HOLE).then_some(false),
        })
    }

    /// Whether it, as written, is the type `t`, each `_` some part of it.
    pub(crate) fn written_for(&self, t: &Ty) -> bool {
        came_to();
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.written_for(t));
        }
        let all = |ws: &[Ty], ts: &[Ty]| ws.len() == ts.len() && ws.iter().zip(ts).all(|(w, t)| w.written_for(t));
        match (self, t) {
            (Ty::Var(k), t) if is_hole(*k) => *t != Ty::Nothing,
            (Ty::Fn(ps, r), Ty::Fn(qs, s)) => all(ps, qs) && r.written_for(s),
            (Ty::Tuple(ws), Ty::Tuple(ts)) => all(ws, ts),
            (Ty::Foreign(e, ws), Ty::Foreign(f, ts)) => e == f && all(ws, ts),
            (Ty::Sum(a), Ty::Sum(b)) | (Ty::Rec(a), Ty::Rec(b)) => a.same_def(b) && all(&a.args, &b.args),
            (a, b) => a == b,
        }
    }

    /// The type as a program can write it: `_` for each type variable.
    pub(crate) fn writable(&self) -> Ty {
        self.map_vars(&mut |_| Ty::hole(0))
    }

    /// Whether it holds the variable `k`.
    pub(crate) fn holds_var(&self, k: u32) -> bool {
        self.holds(true, &mut |t| match t {
            Ty::Var(j) => Some(*j == k),
            t => (t.var_count() <= k).then_some(false),
        })
    }

    /// Where it is kept, where it is large: that of equal ones made on one thread, so that a walk looks into
    /// each of its parts once, however often it holds it.
    pub(crate) fn kept_at(&self) -> Option<KeptAt> {
        let (a, b) = match self {
            _ if self.size() <= shared::SIZE => return None,
            Ty::Tuple(ts) => (ts.place(), 0),
            Ty::Foreign(e, ts) => (ts.place(), e.0 as usize),
            Ty::Sum(s) | Ty::Rec(s) => (Arc::as_ptr(s) as usize, 0),
            Ty::Fn(ps, r) => (ps.place(), r.0.place()),
            _ => return None,
        };
        Some((std::mem::discriminant(self), a, b))
    }

    /// `kept_at`, where it refers to no sum around it.
    #[doc(hidden)]
    pub fn closed_at(&self) -> Option<KeptAt> {
        self.kept_at().filter(|_| self.outer() == 0)
    }

    /// Whether `f` holds of a part of it, the types the tags of a sum carry among them, its arguments where
    /// `args`; `f` says of a part whether it does, or nothing where the parts of that one are to tell. Equal
    /// large parts are asked once.
    #[doc(hidden)]
    pub fn holds(&self, args: bool, f: &mut dyn FnMut(&Ty) -> Option<bool>) -> bool {
        self.holds_in(args, &mut Default::default(), f)
    }

    fn holds_in(&self, args: bool, seen: &mut rustc_hash::FxHashSet<KeptAt>, f: &mut dyn FnMut(&Ty) -> Option<bool>) -> bool {
        came_to();
        if let Some(found) = f(self) {
            return found;
        }
        if self.kept_at().is_some_and(|at| !seen.insert(at)) {
            return false;
        }
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.holds_in(args, seen, f));
        }
        let mut all = |ts: &Tys| ts.iter().any(|t| t.holds_in(args, seen, f));
        match self {
            Ty::Fn(ps, r) => all(ps) || all(&r.0),
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => all(ts),
            Ty::Sum(s) | Ty::Rec(s) => {
                s.tags.iter().filter_map(|(_, t)| t.as_ref()).chain(s.args.iter().filter(|_| args)).any(|t| t.holds_in(args, seen, f))
            }
            _ => false,
        }
    }

    /// The largest variable it holds, plus 1; 0 without any.
    pub(crate) fn var_count(&self) -> u32 {
        match self {
            Ty::Var(k) => k.saturating_add(1),
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.vars(),
            Ty::Sum(s) | Ty::Rec(s) => s.vars,
            Ty::Fn(ps, r) => ps.vars().max(r.0.vars()),
            _ => 0,
        }
    }

    /// `f` on each variable, bottom up, where `f` says the same of a variable each time.
    pub fn map_vars(&self, f: &mut dyn FnMut(u32) -> Ty) -> Ty {
        match self {
            Ty::Var(k) => f(*k),
            _ if !self.has_vars() => self.clone(),
            _ => self.mapped(&mut Mapped::default(), false, f),
        }
    }

    /// `map_vars` of types that share parts, each of which is walked once for all that are mapped
    /// with the same `done`.
    pub(crate) fn map_shared(&self, done: &mut Mapped, f: &mut dyn FnMut(u32) -> Ty) -> Ty {
        self.mapped(done, true, f)
    }

    /// `map_vars`, each sum walked once, as it holds its arguments in its tags too, and each large list of
    /// types, or every one with `lists`.
    fn mapped(&self, done: &mut Mapped, lists: bool, f: &mut dyn FnMut(u32) -> Ty) -> Ty {
        came_to();
        if !self.has_vars() {
            return self.clone();
        }
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.mapped(done, lists, f));
        }
        match self {
            Ty::Var(k) => f(*k),
            Ty::Fn(ps, r) => Ty::Fn(ps.mapped(done, lists, f), Of(r.0.mapped(done, lists, f))),
            Ty::Tuple(ts) => Ty::Tuple(ts.mapped(done, lists, f)),
            Ty::Foreign(e, ts) => Ty::Foreign(*e, ts.mapped(done, lists, f)),
            Ty::Sum(s) => Ty::Sum(s.mapped(done, lists, f)),
            Ty::Rec(s) => Ty::Rec(s.mapped(done, lists, f)),
            t => t.clone(),
        }
    }

    /// It with `args[k]` for each variable `k`, moved past the `Rec`s around it.
    pub(crate) fn given(&self, args: &[Ty]) -> Ty {
        if args.iter().enumerate().all(|(k, t)| *t == Ty::Var(k as u32)) {
            return self.clone();
        }
        let closed = args.iter().all(|t| t.outer() == 0);
        self.walk(0, &mut Walked { closed, ..Walked::default() }, &mut |t, d| match t {
            Ty::Var(k) => Some(args[*k as usize].inside(d)),
            t => (!t.has_vars()).then(|| t.clone()),
        })
    }

    /// It put inside `by` more `Rec`s: its references to sums outside it moved out by `by`.
    fn inside(&self, by: u32) -> Ty {
        if by == 0 || self.outer() == 0 {
            return self.clone();
        }
        self.walk(0, &mut Default::default(), &mut |t, d| match t {
            Ty::RecVar(k) if *k >= d => Some(Ty::RecVar(k + by)),
            t => (t.outer() <= d).then(|| t.clone()),
        })
    }

    /// It, which stands in the recursive sum `whole`, with that sum for its references to it.
    #[doc(hidden)]
    pub fn unrolled(&self, whole: &Ty) -> Ty {
        self.walk(0, &mut Default::default(), &mut |t, d| match t {
            Ty::RecVar(k) if *k == d => Some(whole.clone()),
            t => (t.outer() <= d).then(|| t.clone()),
        })
    }

    /// It with `f` on each part, `depth` the `Rec`s around it: where `f` gives a type, that
    /// type, else the part made of its own parts so. A `Rec`'s arguments are outside it. `f` gives the same for
    /// equal parts at one depth, of which large ones are walked once.
    fn walk(&self, depth: u32, done: &mut Walked, f: &mut dyn FnMut(&Ty, u32) -> Option<Ty>) -> Ty {
        came_to();
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.walk(depth, done, f));
        }
        let depth = if done.closed && self.outer() == 0 { 0 } else { depth };
        if let Some(t) = f(self, depth) {
            return t;
        }
        let at = self.kept_at().map(|at| (at, depth));
        if let Some((_, to)) = at.and_then(|at| done.made.get(&at)) {
            return to.clone();
        }
        let to = match self {
            Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(|t| t.walk(depth, done, f)).collect(), r.walk(depth, done, f).into()),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| t.walk(depth, done, f)).collect()),
            Ty::Foreign(_, ts) if ts.is_empty() => self.clone(),
            Ty::Foreign(e, ts) => Ty::Foreign(*e, ts.iter().map(|t| t.walk(depth, done, f)).collect()),
            Ty::Sum(s) => Ty::Sum(s.map(&mut |t, _| t.walk(depth, done, f)).shared()),
            Ty::Rec(s) => Ty::Rec(s.map(&mut |t, arg| t.walk(if arg { depth } else { depth + 1 }, done, f)).shared()),
            t => t.clone(),
        };
        if let Some(at) = at {
            done.made.insert(at, (self.clone(), to.clone()));
        }
        to
    }

    /// The type the tag `n` of this sum carries, the sum put for a recursive one's references to
    /// itself; `None` for no sum, a tag it lacks or one without a value.
    pub fn carried(&self, n: Sym) -> Option<Ty> {
        match self {
            Ty::Sum(s) => s.tag(n).flatten().cloned(),
            Ty::Rec(s) => s.tag(n).flatten().map(|c| c.unrolled(self)),
            _ => None,
        }
    }

    /// The sum of a `Sum` or `Rec`.
    pub(crate) fn sum(&self) -> Option<&Sum> {
        match self {
            Ty::Sum(s) | Ty::Rec(s) => Some(s),
            _ => None,
        }
    }

    /// Reads `num`, `[term]->[term]`, `term->[term]->num`, `num->(num->num)`, `(num, [term])`,
    /// `term?`, `(table term num)`: a type a program writes, without type variables.
    #[cfg(test)]
    pub(crate) fn parse(s: &str) -> Result<Ty, String> {
        Ty::parse_in(s, None)
    }

    /// `parse`, where `vars` is given the names of the type variables of the declaration
    /// read, which a type may hold.
    #[cfg(test)]
    pub(crate) fn parse_in(s: &str, vars: Option<&mut Vec<Sym>>) -> Result<Ty, String> {
        let toks = crate::parse::lexer::lex(s).map_err(|_| format!("unknown type {s}; known: {}", known_types()))?;
        Ty::read_in(&TypeToks::whole(&toks, s), vars).map_err(CheckError::into_message)
    }

    /// `parse_in` of an interned text: the type of a registered declaration, kept as its source
    /// text; lexed into tokens kept for the thread.
    pub(crate) fn parse_sym(s: Sym, vars: Option<&mut Vec<Sym>>) -> Result<Ty, String> {
        thread_local! {
            static TOKS: std::cell::Cell<Vec<crate::parse::lexer::Token<'static>>> = const { std::cell::Cell::new(Vec::new()) };
        }
        let s = s.as_str();
        if crate::parse::names::is_part(s) {
            return Ty::read_in(&TypeToks::whole(&[crate::parse::lexer::name_token(s)], s), vars).map_err(CheckError::into_message);
        }
        let mut toks = TOKS.take();
        toks.clear();
        let read = match crate::parse::lexer::lex_into(s, &mut toks) {
            Ok(()) => Ty::read_in(&TypeToks::whole(&toks, s), vars).map_err(CheckError::into_message),
            Err(_) => Err(format!("unknown type {s}; known: {}", known_types())),
        };
        TOKS.set(toks);
        read
    }

    /// `parse_sym` of the type written from the start of `at`, its error about the part of it the
    /// message is about.
    pub(crate) fn parse_sym_at(s: Sym, mut vars: Option<&mut Vec<Sym>>, at: Option<&crate::parse::source::Written>) -> Result<Ty, CheckError> {
        let had = vars.as_ref().map(|v| v.len());
        let e = match Ty::parse_sym(s, vars.as_deref_mut()) {
            Ok(t) => return Ok(t),
            Err(e) => e,
        };
        if let (Some(v), Some(n)) = (vars.as_deref_mut(), had) {
            v.truncate(n);
        }
        let again = at.and_then(|w| {
            w.read_from(s.as_str(), |w| {
                let toks = crate::parse::lexer::lex(w).ok()?;
                Ty::read_in(&TypeToks::whole(&toks, w), vars).err()
            })
        });
        Err(again.flatten().unwrap_or_else(|| CheckError::new(e)).at(at))
    }

    /// The type `t` as a program writes it for a name it binds: no type variables, and `_` for a
    /// part the check gives.
    pub(crate) fn read(t: &TypeToks<'_>) -> Result<Ty, CheckError> {
        crate::parse::reader::read_type(t, &mut TypeCx { holes: true, ..TypeCx::default() }).map(|(ty, _)| ty)
    }

    /// `read`, where `vars` is given the names of the type variables of the declaration read.
    pub(crate) fn read_in(t: &TypeToks<'_>, vars: Option<&mut Vec<Sym>>) -> Result<Ty, CheckError> {
        crate::parse::reader::read_type(t, &mut TypeCx { vars, ..TypeCx::default() }).map(|(ty, _)| ty)
    }

    /// The body `t` of the type definition `def` with the parameters `params` (as variables in
    /// order), and whether it refers to itself (`RecVar(0)`).
    pub(crate) fn read_alias(t: &TypeToks<'_>, def: Full, params: &[Sym]) -> Result<AliasBody, CheckError> {
        let mut vars: Vec<Sym> = params.to_vec();
        let mut cx = TypeCx { vars: Some(&mut vars), this: Some((def, params.len())), ..TypeCx::default() };
        let (ty, _) = crate::parse::reader::read_type(t, &mut cx)?;
        let (recursive, fields) = (cx.recursive, cx.fields);
        if let Some(v) = vars.get(params.len()) {
            let at = t.toks.iter().filter(|k| (k.start as usize) >= t.start).find_map(|k| match k.tok {
                crate::parse::lexer::Tok::Name(w) if w == v.as_str() => Some(crate::parse::source::written(w)),
                _ => None,
            });
            return Err(CheckError::about(at.as_ref(), format!("unknown type {v}; known: {}", known_types())));
        }
        Ok(AliasBody { ty, recursive, fields })
    }

    /// `read_alias` of the text `s`.
    #[cfg(test)]
    pub(crate) fn parse_alias(s: &str, def: Full, params: &[Sym]) -> Result<(Ty, bool), String> {
        let toks = crate::parse::lexer::lex(s).map_err(CheckError::into_message)?;
        Ty::read_alias(&TypeToks::whole(&toks, s), def, params).map(|b| (b.ty, b.recursive)).map_err(CheckError::into_message)
    }

    /// The tuple type of `ts`.
    pub(crate) fn tuple(ts: Vec<Ty>) -> Result<Ty, CheckError> {
        if let Some(t) = ts.iter().find(|t| **t == Ty::Nothing) {
            return Err(format!("a tuple holds values, not {t}").into());
        }
        Ok(Ty::Tuple(ts.into()))
    }

    /// The type written with its variables named by `names`, which gives each new one the
    /// next letter.
    pub(crate) fn shown(&self, names: &mut Letters) -> String {
        came_to();
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.shown(names));
        }
        match self {
            t if t.no_result() => "a function without a result".to_string(),
            Ty::Fn(ps, r) => {
                let parts: Vec<String> = ps.iter().chain([&**r]).map(|t| if t.is_step() { format!("({})", t.shown(names)) } else { t.shown(names) }).collect();
                parts.join("->")
            }
            Ty::Tuple(ts) => format!("({})", ts.iter().map(|t| t.shown(names)).collect::<Vec<_>>().join(", ")),
            Ty::Nothing => "no value".to_string(),
            Ty::Foreign(e, ts) if ts.is_empty() && notation::of_foreign(*e).is_none() => e.shown(),
            t if let Some((n, args)) = notation::of(t) => {
                let postfix = matches!(n.shape, notation::Shape::Postfix(_));
                let args: Vec<String> = args.iter().map(|t| if postfix && matches!(t, Ty::Fn(..)) { format!("({})", t.shown(names)) } else { t.shown(names) }).collect();
                n.written(&args)
            }
            Ty::Foreign(e, ts) => {
                let args: Vec<String> = ts.iter().map(|t| if matches!(t, Ty::Fn(..)) { format!("({})", t.shown(names)) } else { t.shown(names) }).collect();
                format!("({} {})", e.shown(), args.join(" "))
            }
            Ty::Sum(s) | Ty::Rec(s) if s.args.is_empty() => crate::types::sums::shown_alias(s.def),
            Ty::Sum(s) | Ty::Rec(s) => {
                let args: Vec<String> = s.args.iter().map(|t| if matches!(t, Ty::Fn(..)) { format!("({})", t.shown(names)) } else { t.shown(names) }).collect();
                format!("({} {})", crate::types::sums::shown_alias(s.def), args.join(" "))
            }
            Ty::RecVar(k) => format!("^{k}"),
            Ty::Var(k) if is_hole(*k) => "_".to_string(),
            Ty::Var(k) => names.of(*k).to_string(),
        }
    }
}

/// The types a program writes: the names but of the types with a notation, then how types are
/// built of them, the notations first.
pub(crate) fn known_types() -> String {
    let built: Vec<String> = notation::notations().map(notation::Notation::shown).chain(["(A, B) and A->B".to_string()]).collect();
    format!("{}, {}", seen_types().join(" "), built.join(", "))
}

/// The types seen here by name, with their parameters (`(table k v)`), but those with a notation.
pub(crate) fn seen_types() -> Vec<String> {
    let seen = |(i, t): &(usize, &ForeignType)| crate::parse::names::sees_module(t.module) && notation::of_foreign(Elem(*i as u8)).is_none();
    let written = |(i, t): (usize, &ForeignType)| match t.params.is_empty() {
        true => Elem(i as u8).shown(),
        false => format!("({} {})", Elem(i as u8).shown(), t.params.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" ")),
    };
    let mut foreign: Vec<(usize, &ForeignType)> = foreign_types().enumerate().filter(seen).collect();
    foreign.sort_by_cached_key(|(_, t)| crate::host::registry::installed().order(t.module));
    let mut foreign: Vec<String> = foreign.into_iter().map(written).collect();
    foreign.extend(declared::seen().unwrap_or_else(|| crate::parse::names::with(|s| s.seen_aliases())));
    foreign
}

/// The type that `name`, which names none seen here, may be meant for: the foreign type of that name in a module not
/// opened, else one seen here whose name is near.
pub(crate) fn near_type(name: &str) -> Option<String> {
    let installed = || Some((crate::host::registry::installed().sources(), Sym::find(name)?));
    let other = installed().and_then(|(mut all, n)| all.find(|s| s.items_if_read().is_some_and(|i| i.foreign_read.iter().any(|(f, ..)| *f == n))).map(|s| Full::new(s.module, n)));
    let other = other.map(crate::parse::names::shown_full_type);
    let seen = seen_types();
    let names = seen.iter().map(|t| t.trim_start_matches('(').split(' ').next().unwrap_or_default());
    other.or_else(|| crate::sema::warn::nearest(name, names).map(String::from))
}

/// `what` after its article: `an` before a, e, i or o and before an f read as a letter (`an f64`),
/// `a` otherwise (`a num`, `an array`, `a u8`).
pub(crate) fn with_article(what: &str) -> String {
    let letter_f = what.strip_prefix('f').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    match letter_f || what.starts_with(['a', 'e', 'i', 'o', 'A', 'E', 'I', 'O']) {
        true => format!("an {what}"),
        false => format!("a {what}"),
    }
}

/// The names of the type variables of a signature, each new one the next of `a` to `z`, `a1` to `z1`,
/// `a2`, ... that names no type seen here, so that the signature reads back.
#[derive(Default)]
pub(crate) struct Letters {
    /// By variable, when it was first named and its name.
    of: crate::hash::FastMap<u32, (usize, String)>,
    /// The next letter to try.
    next: usize,
}

impl Letters {
    pub(crate) fn of(&mut self, k: u32) -> &str {
        let at = self.of.len();
        let next = &mut self.next;
        &self.of.entry(k).or_insert_with(|| loop {
            let l = letter(*next);
            *next += 1;
            if !crate::parse::names::names_type(&l) {
                break (at, l);
            }
        }).1
    }
}

fn letter(i: usize) -> String {
    let c = char::from(b'a' + (i % 26) as u8);
    match i / 26 {
        0 => c.to_string(),
        n => format!("{c}{n}"),
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.shown(&mut Letters::default()))
    }
}

/// How often a parameter is written: once, or one or more times (`TYPE...`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rep {
    One,
    Many,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: Sym,
    pub ty: Ty,
    pub rep: Rep,
    /// `@tail` on a function parameter of an `extern`: the built-in's result is what a call of
    /// it gives (`Tail`).
    pub tail: bool,
    /// `@closure` on a function parameter of an `extern`: the Rust function takes a Rust closure
    /// (`impl Fn`), which the generated code passes it.
    pub closure: bool,
    /// `@mut` on a value parameter of an `extern`: the Rust function takes `&mut` of a value made
    /// of the argument, and the call gives that value after it (copy in, copy out).
    pub mutable: bool,
    /// `@rust TYPE` on a value parameter of an `extern` of a library declared by its source
    /// alone: the Rust type the argument is converted to.
    pub rust: Option<Sym>,
    /// What a literal written there is to an `extern`.
    pub literal: Option<OfLiteral>,
}

/// An attribute of a parameter of an `extern` about a literal written there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OfLiteral {
    /// `@literal` on the one parameter of an `extern` that converts literals: it has no type,
    /// and the host reads the literal's text.
    Text,
    /// `@signed` on the operand of a prefix operator: a decimal integer literal of its type right
    /// after the operator is one literal with a `-` before its digits, and the operator is not called.
    Signed,
    /// `@nonzero`: the literal 0 written there is an error of the check.
    Nonzero,
}

impl OfLiteral {
    pub(crate) const NAMES: [(&'static str, OfLiteral); 3] = [("literal", OfLiteral::Text), ("signed", OfLiteral::Signed), ("nonzero", OfLiteral::Nonzero)];

    /// The attribute as written, without its `@`.
    pub(crate) fn name(self) -> &'static str {
        OfLiteral::NAMES.iter().find(|(_, a)| *a == self).expect("every attribute has a name").0
    }
}

impl Param {
    fn shown(&self, names: &mut Letters) -> String {
        if self.literal == Some(OfLiteral::Text) {
            return format!("@literal {}", self.name);
        }
        let suffix = match self.rep {
            Rep::One => "",
            Rep::Many => "...",
        };
        format!("{}:{}{suffix}", self.name, self.ty.shown(names))
    }
}

impl fmt::Display for Param {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.shown(&mut Letters::default()))
    }
}

/// How an operator's function is written, as its module's `(infix ...)` or `(prefix ...)`
/// declares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Infix,
    Prefix,
}

/// The signature of a built-in function.
#[derive(Clone, Debug, PartialEq)]
pub struct Sig {
    pub name: Sym,
    /// The module that declares or defines it.
    pub module: Sym,
    /// The parameters before the last one.
    pub params: Vec<Param>,
    /// The last parameter, which the previous step's output fills where a call leaves it out;
    /// `None` for an operator and a built-in without a result, whose last parameter is the
    /// last of `params` (a `def` without a result has it here).
    pub last: Option<Param>,
    /// `Ty::Nothing` for a function declared without one.
    pub result: Ty,
    /// `@pure`: a call gives the same value for the same arguments and values of the variables,
    /// and does nothing else.
    pub pure: bool,
    /// `@at`: an error the function gives is at the call, in compiled code too.
    pub at: bool,
    /// The comment line before the declaration.
    pub doc: Arc<str>,
    /// The constraints on its type variables (`where a: pretty`).
    pub wheres: crate::types::traits::Wheres,
    /// For a `def`'s signature, the constraints its source settles (`traits::WhereCell`).
    pub settles: Settles,
    /// The names its declaration writes its type variables with, where an `extern`.
    pub names: VarNames,
    /// How it is written where its module declares it an operator.
    pub op: Option<Operator>,
}

impl Sig {
    /// Whether `o` is the same, the tags of the sums in its types too.
    pub(crate) fn same(&self, o: &Sig) -> bool {
        let types = |s: &Sig| s.params.iter().chain(&s.last).map(|p| p.ty.clone()).chain([s.result.clone()]).collect::<Vec<_>>();
        let mut alike = shared::Alike::default();
        self == o && types(self).iter().zip(&types(o)).all(|(a, b)| alike.same(a, b))
    }

    /// The name this declaration writes its type variable `k` with.
    pub(crate) fn type_var(&self, k: u32) -> Option<Sym> {
        self.names.0.as_ref()?.get(k as usize).copied()
    }

    /// The type `t` of this declaration as its source writes it: its type variables by their names
    /// there, its types by the names the source sees.
    pub fn type_text(&self, t: &Ty) -> String {
        let names = self.names.0.iter().flat_map(|n| n.iter()).enumerate().map(|(k, n)| (k as u32, (k, n.to_string()))).collect();
        declared::reading(self.module, None, || t.shown(&mut Letters { of: names, next: 0 }))
    }
}

/// The names a declaration writes its type variables with, by their numbers; equal to any others,
/// so that signatures compare by what they declare.
#[derive(Clone, Debug, Default)]
pub struct VarNames(pub(crate) Option<Arc<[Sym]>>);

impl VarNames {
    pub(crate) fn of(names: &[Sym]) -> VarNames {
        VarNames((!names.is_empty()).then(|| names.into()))
    }
}

impl PartialEq for VarNames {
    fn eq(&self, _: &VarNames) -> bool {
        true
    }
}

/// The constraints a `def`'s signature takes from its definition once its source settles them;
/// equal to any other, so that signatures compare by what they declare.
#[derive(Clone, Default)]
pub struct Settles(pub(crate) Option<Arc<crate::types::traits::Settled>>);

impl PartialEq for Settles {
    fn eq(&self, _: &Settles) -> bool {
        true
    }
}

impl fmt::Debug for Settles {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Settles")
    }
}

/// How deep the reading of sources goes, and the signatures written into messages before their
/// constraints were settled, each with the name it is written with.
type Waiting = (u32, Vec<(Sig, String)>);

thread_local! {
    static WAITING: std::cell::RefCell<Waiting> = const { std::cell::RefCell::new((0, Vec::new())) };
}

const MARK: char = '\u{1}';
const MARK_END: char = '\u{2}';

/// `f`, reading a source: the signatures its messages write before their constraints are settled
/// are kept for `settled_text` until the outermost source is read.
pub(crate) fn deferring<R>(f: impl FnOnce() -> R) -> R {
    struct Read;
    impl Drop for Read {
        fn drop(&mut self) {
            WAITING.with(|w| {
                let mut w = w.borrow_mut();
                w.0 -= 1;
                if w.0 == 0 {
                    w.1.clear();
                }
            });
        }
    }
    WAITING.with(|w| w.borrow_mut().0 += 1);
    let _read = Read;
    f()
}

/// The message `msg` with each signature written before its constraints were settled written
/// with them as they are now.
pub(crate) fn settled_text(msg: String) -> String {
    if !msg.contains(MARK) {
        return msg;
    }
    let mut out = String::with_capacity(msg.len());
    let mut rest = msg.as_str();
    while let Some(at) = rest.find(MARK) {
        out += &rest[..at];
        let after = &rest[at + MARK.len_utf8()..];
        let end = after.find(MARK_END).expect("a mark is closed");
        let i: usize = after[..end].parse().expect("a mark holds an index");
        out += &WAITING.with(|w| {
            let w = w.borrow();
            let (s, name) = &w.1[i];
            let wheres = s.settles.0.as_ref().map(|c| c.get()).unwrap_or_default();
            Sig { wheres, settles: Settles::default(), ..s.clone() }.written(name)
        });
        rest = &after[end + MARK_END.len_utf8()..];
    }
    out + rest
}

impl Sig {
    /// Whether it converts literals: its one parameter is `@literal`, which no program calls.
    pub fn converts_literals(&self) -> bool {
        self.last.as_ref().is_some_and(|p| p.literal == Some(OfLiteral::Text))
    }

    /// Whether a call written for `self` fits `o`: the same parameter and last parameter types and
    /// result, the names aside.
    pub(crate) fn same_shape(&self, o: &Sig) -> bool {
        self.same_shape_on(o, &[])
    }

    /// `same_shape` against `o` with its type variables standing for `args`.
    pub(crate) fn same_shape_on(&self, o: &Sig, args: &[Ty]) -> bool {
        let on = |t: &Ty, u: &Ty| match t.has_vars() && !args.is_empty() {
            true => crate::types::sums::subst(t, args) == *u,
            false => t == u,
        };
        let same = |p: &Param, q: &Param| p.rep == q.rep && on(&q.ty, &p.ty);
        let lasts = match (&self.last, &o.last) {
            (Some(p), Some(q)) => same(p, q),
            (None, None) => true,
            _ => false,
        };
        self.params.len() == o.params.len() && self.params.iter().zip(&o.params).all(|(p, q)| same(p, q)) && lasts && on(&o.result, &self.result)
    }

    /// The type of what its `@mut` parameters hold after a call: the one's type, or the tuple of
    /// theirs in order; `None` where it has none.
    pub fn mut_values(&self) -> Option<Ty> {
        let ts: Vec<Ty> = self.params.iter().chain(&self.last).filter(|p| p.mutable).map(|p| p.ty.clone()).collect();
        match ts.len() {
            0 => None,
            1 => ts.into_iter().next(),
            _ => Some(Ty::Tuple(ts.into())),
        }
    }

    /// Whether its declared result is only what its `@mut` parameters hold after a call, so the
    /// Rust function gives `()`; else the result is `(R, T1, ..., Tn)`.
    pub fn mut_values_alone(&self) -> bool {
        self.mut_values().is_some_and(|v| v == self.result)
    }

    /// The type variable of its last `TYPE...` parameter where no other parameter and not the
    /// result has it: each argument there gives it a type of its own (`print`).
    pub fn each(&self) -> Option<u32> {
        let (p, rest) = self.params.split_last()?;
        let Ty::Var(k) = p.ty else { return None };
        let mut others = rest.iter().chain(&self.last).map(|p| &p.ty).chain([&self.result]);
        (p.rep == Rep::Many && !others.any(|t| t.holds_var(k))).then_some(k)
    }

    /// How many type variables it holds.
    pub(crate) fn vars(&self) -> u32 {
        self.params.iter().chain(&self.last).map(|p| p.ty.var_count()).chain([self.result.var_count()]).max().unwrap_or(0)
    }

    /// Whether it is an operator's function, written infix (`a + b`) or prefix (`!a`), not by
    /// name.
    pub fn is_op(&self) -> bool {
        self.op.is_some()
    }

    /// Whether it gives no value, so a step of it passes on the value it is given.
    pub(crate) fn gives_nothing(&self) -> bool {
        self.result == Ty::Nothing
    }

    /// The parameter an argument at position `i` of a call is for: the last one for the
    /// arguments of a `TYPE...` parameter, the last parameter for the one past the others.
    pub fn param(&self, i: usize) -> Option<&Param> {
        self.params.get(i).or_else(|| self.params.last().filter(|p| p.rep == Rep::Many)).or_else(|| self.last.as_ref().filter(|_| i == self.params.len()))
    }

    /// Whether a call must write an argument.
    pub(crate) fn required(&self) -> bool {
        !self.params.is_empty()
    }

    /// How many arguments a call takes, the last parameter among them: `3 arguments; |> gives the
    /// last`.
    pub(crate) fn arity(&self) -> String {
        let last = usize::from(self.last.is_some());
        let count = self.params.len() + last;
        let n = match count {
            1 => "1 argument".into(),
            _ => format!("{count} arguments"),
        };
        match &self.last {
            Some(i) if i.ty.is_value() => format!("{n}; |> gives the last"),
            _ => n,
        }
    }

    /// `MODULE.NAME`.
    pub(crate) fn full(&self) -> String {
        self.full_name().to_string()
    }

    pub fn full_name(&self) -> Full {
        Full::new(self.module, self.name)
    }

    /// The declaration as its source writes it.
    #[cfg(test)]
    pub(crate) fn decl(&self) -> String {
        self.decl_as(&self.name)
    }

    /// The declaration with the full name.
    pub(crate) fn decl_full(&self) -> String {
        self.decl_as(&self.full_name().written())
    }

    /// The declaration with its name as the parse under way writes it with its module.
    pub(crate) fn decl_here(&self) -> String {
        self.decl_as(&crate::parse::names::with(|s| s.written_full(self.module, self.name)))
    }

    /// The declaration named `name`, its types written as its installed source sees them, else
    /// as outside any program.
    fn decl_as(&self, name: &str) -> String {
        let attrs = format!("{}{}", if self.at { "@at " } else { "" }, if self.pure { "@pure " } else { "" });
        let w = match crate::host::registry::installed_now().and_then(|r| r.opens_of(self.module)) {
            Some(_) => declared::reading(self.module, None, || self.written_as(name, true)),
            None => self.written_as(name, true),
        };
        match w.strip_prefix(PREFIX) {
            Some(w) => format!("(extern {PREFIX}{attrs}{w})"),
            None => format!("(extern {attrs}{w})"),
        }
    }

    /// `(NAME PARAM:TYPE ... LAST:TYPE) RESULT` with the name `name`, the type variables
    /// named by first appearance.
    pub(crate) fn written(&self, name: &str) -> String {
        self.written_as(name, false)
    }

    /// `written`, with `@tail`, `@closure`, `@mut` and `@rust TYPE` before the parameters that have
    /// them where `tails`.
    fn written_as(&self, name: &str, tails: bool) -> String {
        if self.wheres.is_empty() && self.settles.0.as_ref().is_some_and(|c| c.pending()) {
            let mark = WAITING.with(|w| {
                let mut w = w.borrow_mut();
                (w.0 > 0).then(|| {
                    w.1.push((self.clone(), name.to_string()));
                    format!("{MARK}{}{MARK_END}", w.1.len() - 1)
                })
            });
            if let Some(m) = mark {
                return m;
            }
        }
        let names = &mut Letters::default();
        let at = if self.op == Some(Operator::Prefix) { PREFIX } else { "" };
        let mut s = format!("{at}({}", crate::parse::lexer::written_name(name));
        for p in self.params.iter().chain(&self.last) {
            if tails && p.tail {
                s += " @tail";
            }
            if tails && p.closure {
                s += " @closure";
            }
            if tails && p.mutable {
                s += " @mut";
            }
            if let (true, Some(t)) = (tails, p.rust) {
                s += &format!(" @rust {t}");
            }
            s += &format!(" {}", p.shown(names));
        }
        let s = match self.result {
            Ty::Nothing => s + ")",
            ref r => format!("{s}) {}", r.shown(names)),
        };
        s + &where_text(&self.wheres, names)
    }
}

/// What a declaration of a function written before its operand starts with.
use crate::parse::lexer::PREFIX;

/// ` where a: s + t, b: u` for the constraints `ws`, the variables named by `names`; nothing
/// without constraints.
pub(crate) fn where_text(ws: &crate::types::traits::Wheres, names: &mut Letters) -> String {
    if ws.is_empty() {
        return String::new();
    }
    let mut vars: Vec<u32> = ws.iter().map(|(k, _)| *k).collect();
    vars.sort_by_key(|k| names.of.get(k).map_or(usize::MAX, |(at, _)| *at));
    vars.dedup();
    let parts: Vec<String> = vars
        .iter()
        .map(|k| {
            let v = Ty::Var(*k).shown(names);
            let mut ts: Vec<String> = ws.iter().filter(|(j, _)| j == k).map(|(_, t)| t.shown()).collect();
            ts.sort();
            format!("{v}: {}", ts.join(" + "))
        })
        .collect();
    format!(" where {}", parts.join(", "))
}

/// `(NAME PARAM:TYPE ... LAST:TYPE) RESULT`, the name as the parse under way writes it.
impl fmt::Display for Sig {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = if self.module.is_empty() { crate::parse::lexer::written_name(&self.name).to_string() } else { crate::parse::names::shown(self.module, self.name) };
        f.write_str(&self.written(&name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_variable_names() {
        assert_eq!([letter(0), letter(25), letter(26), letter(52)], ["a", "z", "a1", "a2"]);
    }

    #[test]
    fn types() {
        crate::tests::install();
        for (s, shown) in [
            ("num", "num"),
            ("text?", "text?"),
            ("[text]->[text]", "[text]->[text]"),
            ("text->num", "text->num"),
            ("text->[text]->num", "text->[text]->num"),
            ("([text]->[text])->num", "([text]->[text])->num"),
            ("text->text?", "text->text?"),
            ("[text]->[text]->[text]", "[text]->[text]->[text]"),
            ("(num,[text])", "(num, [text])"),
            ("(num, ([text], text), text->num)", "(num, ([text], text), text->num)"),
            ("(text->num)->num", "(text->num)->num"),
            ("num->(([text]->[text])->[text])", "num->(([text]->[text])->[text])"),
            ("[text]->([text]->[text])", "[text]->([text]->[text])"),
            ("num->(num->num)->num", "num->(num->num)->num"),
            ("[[text]]", "[[text]]"),
            ("[num]", "[num]"),
            ("[(num, text)]", "[(num, text)]"),
            ("(num, text)", "(num, text)"),
            ("text?->num", "text?->num"),
            ("[text?]", "[text?]"),
            ("(text->num)?", "(text->num)?"),
        ] {
            let t = Ty::parse(s).unwrap();
            assert_eq!(t.to_string(), shown, "{s}");
            assert_eq!(Ty::parse(shown).unwrap(), t, "{s}");
        }
        let two = Ty::parse("text->[text]->num").unwrap();
        let num = Ty::parse("num").unwrap();
        assert_eq!(two, Ty::function(&[Ty::parse("text").unwrap(), Ty::parse("[text]").unwrap()], num.clone()));
        assert_eq!(two.curried().unwrap(), Ty::parse("text->([text]->num)").unwrap());
        assert_eq!(Ty::func(Ty::Var(0), Ty::Var(1)).map_vars(&mut |k| if k == 0 { num.clone() } else { Ty::parse("num->num").unwrap() }), Ty::parse("num->(num->num)").unwrap());
        let returned = Ty::parse("num->(num->num)").unwrap();
        assert_ne!(returned, Ty::parse("num->num->num").unwrap());
        assert_eq!(returned.params_of(), (&[num.clone()][..], &Ty::parse("num->num").unwrap()));
        assert_eq!(Ty::function(&[num], Ty::parse("num->num").unwrap()), returned);
        assert!(Ty::parse("pipe").is_err());
        for (bad, msg) in [("int", "unknown type int"), ("group", "unknown type group"), ("a", "unknown type a; known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 text (result a b), "), ("any", "unknown type any"), ("text->", "unknown type text->"), ("->num", "unknown type ->num"), ("(num, [text]", "unknown type (num, [text]"), ("(num, int)", "unknown type int")] {
            let e = Ty::parse(bad).unwrap_err();
            assert!(e.contains(msg), "{bad}: {e}");
        }
        assert_eq!(Ty::parse("text??").unwrap(), Ty::parse("(opt.opt (opt.opt text))").unwrap(), "X?? is a type of its own");
        assert_eq!(Ty::parse("text?").unwrap(), Ty::parse("(opt.opt text)").unwrap(), "X? is the type its definition writes");
        assert_ne!(Ty::parse("text??").unwrap(), Ty::parse("text?").unwrap());
        assert_eq!(Ty::parse("text??").unwrap().to_string(), "text??");
        for (bad, msg) in [("<a | b: num>", "a sum type is defined by (type NAME <a | b: num>) and written by its name"), ("[<a>]", "a sum type is defined by (type NAME <a>)"), ("<a | b", "expected | or > in <...>, found the end")] {
            let e = Ty::parse(bad).unwrap_err();
            assert!(e.contains(msg), "{bad}: {e}");
        }
        let list_def = Full::new(Sym::of("m"), Sym::of("list"));
        let (body, recursive) = Ty::parse_alias("<nil | cons: (a, (list a))>", list_def, &[Sym::of("a")]).unwrap();
        assert!(recursive);
        let list = Ty::Rec(Arc::new(body.sum().unwrap().clone()));
        for (bad, msg) in [("<>", "a sum has one or more tags: <>"), ("<a | a>", "tag a appears twice in <a | a>"), ("<x: <y>>", "a sum type is defined by (type NAME <y>)")] {
            let e = Ty::parse_alias(bad, list_def, &[]).unwrap_err();
            assert!(e.contains(msg), "{bad}: {e}");
        }
        let (a, _) = Ty::parse_alias("<x | y: num>", list_def, &[]).unwrap();
        let (b, _) = Ty::parse_alias("<x | y: num>", Full::new(Sym::of("n"), Sym::of("list")), &[]).unwrap();
        assert_ne!(a, b, "sums of the same tags in two definitions are two types");
        let (p, _) = Ty::parse_alias("<x>", list_def, &[Sym::of("a")]).unwrap();
        assert_ne!(crate::types::sums::subst(&p, &[Ty::parse("num").unwrap()]), crate::types::sums::subst(&p, &[Ty::parse("text").unwrap()]), "the arguments are part of the type");
        let rose_body = Ty::Sum(Arc::new(Sum::new(vec![("node".into(), Some(Ty::Tuple(vec![Ty::Var(0), crate::types::sums::subst(&list, &[Ty::RecVar(0)])].into())))].into(), Full::new(Sym::of("m"), Sym::of("rose")), [Ty::Var(0)].into())));
        let Ty::Sum(s) = &rose_body else { unreachable!() };
        let Some(Ty::Tuple(ts)) = &s.tags[0].1 else { unreachable!() };
        let Ty::Rec(inner) = &ts[1] else { unreachable!("the list inside") };
        let Some(Ty::Tuple(cons)) = &inner.tags[0].1 else { unreachable!() };
        assert_eq!(cons[0], Ty::RecVar(1), "the rose's reference moves past the list's Rec");
        assert_eq!(cons[1], Ty::RecVar(0));
        let mut vars = Vec::new();
        let t = Ty::parse_in("(b->num)->[a]->[b]", Some(&mut vars)).unwrap();
        assert_eq!((t.to_string(), vars), ("(a->num)->[b]->[a]".to_string(), vec![Sym::of("b"), Sym::of("a")]));
    }
}
