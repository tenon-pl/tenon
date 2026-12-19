//! Traits (`docs/traits.md`): the items `(trait ...)` and `(impl ...)`, the methods as
//! functions of their module, the constraints of signatures, how they are settled once a source
//! is read (`solve`), and the dictionaries a run passes to the functions with constraints.

use crate::error::CheckError;
use crate::hash::FastMap;
use crate::sema::ast::Cell;
use crate::host::builtins::Impl;
use crate::error::Error;
use crate::parse::lexer::{Tok, Token};
use crate::host::rep::Carrier;
use crate::interp::eval::{Run, Last, Steps, Value};
use crate::parse::source::{Written, shown};
use crate::sym::{Full, Sym};
use crate::types::{OfLiteral, Param, Rep, Sig, Ty};
use std::rc::Rc;
use std::sync::{Arc, OnceLock, RwLock};

/// The operands of a method on words a dictionary calls it with on the stack, at most.
const WORDS: usize = 8;

/// A trait: its methods, each a function of its module whose signature has the constraint
/// `a: NAME` on its variable 0, the trait's parameter.
pub struct Trait {
    pub name: Sym,
    pub module: Sym,
    pub param: Sym,
    pub methods: Vec<crate::host::builtins::BuiltinRef>,
    pub item: Written,
    pub seq: u64,
    /// The role its attribute gives it (`Core::of`).
    pub core: Option<Core>,
    /// The Rust trait its `@rust PATH` declares, which the host functions it constrains take
    /// dictionaries of (`docs/host.md` 3), and the Rust name of each method.
    pub rust: Option<RustTrait>,
}

/// The Rust trait a registered source declares for a trait: its path and its methods' names.
#[derive(Clone, Debug)]
pub struct RustTrait {
    pub path: Sym,
    pub methods: Vec<Sym>,
}

/// The roles a registered source gives a trait by an attribute: `@equality` (its method `==`
/// compares, as `distinct` does), `@order` (its methods `<` and `<=`) and `@display` (its method
/// writes a value for `print` and the program's value). Tuples have them by a rule of the language, and
/// `@derive` makes them for an alias.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Core {
    Eq,
    Ord,
    Show,
}

impl Core {
    const NAMES: [(Core, &'static str); 3] = [(Core::Eq, "equality"), (Core::Ord, "order"), (Core::Show, "display")];

    /// The role the attributes `attrs` of the trait `name` give it; an error with the attribute it is about.
    fn of(attrs: &[Sym], name: &str) -> Result<Option<Core>, (Sym, String)> {
        let mut out = None;
        for a in attrs {
            let Some((c, _)) = Core::NAMES.iter().find(|(_, n)| *a == *n) else {
                let known: Vec<String> = Core::NAMES.iter().map(|(_, n)| format!("@{n}")).collect();
                return Err((*a, format!("unknown attribute @{a}; known: {} @rust", known.join(" "))));
            };
            if let Some(o) = out.replace(*c) {
                return Err((*a, format!("trait {name} has one role; found @{} and @{a}", o.name())));
            }
        }
        Ok(out)
    }

    /// Whether the attribute `a` gives a trait a role.
    pub(crate) fn is_attribute(a: &str) -> bool {
        Core::NAMES.iter().any(|(_, n)| a == *n)
    }

    fn name(self) -> &'static str {
        Core::NAMES.iter().find(|(c, _)| *c == self).map(|(_, n)| *n).unwrap()
    }

    /// Whether `sigs` are the methods a trait of this role has: for `@equality` one operator on
    /// two values of its type giving a type carried as `word`, for `@order` two such (before,
    /// and before or equal), for `@display` one function of a value of its type giving a type
    /// carried as `str`.
    fn fits(self, sigs: &[Sig]) -> bool {
        let a = Ty::Var(0);
        let compares = |s: &Sig| s.last.is_none() && s.params.len() == 2 && s.params.iter().all(|p| p.ty == a) && s.result.carrier() == Some(Carrier::Word);
        match (self, sigs) {
            (Core::Eq, [s]) => compares(s),
            (Core::Ord, [s, t]) => compares(s) && compares(t),
            (Core::Show, [s]) => s.params.is_empty() && s.last.as_ref().is_some_and(|p| p.ty == a) && s.result.carrier() == Some(Carrier::Str),
            _ => false,
        }
    }
}

impl Trait {
    pub fn full(&self) -> String {
        self.full_name().to_string()
    }

    pub fn full_name(&self) -> Full {
        Full::new(self.module, self.name)
    }

    /// The trait as the parse under way writes its name.
    pub fn shown(&self) -> String {
        crate::parse::names::with(|s| s.shown_trait(self.full_name()))
    }

    /// The item that declares it, as listings write it, without its Rust details (`without_rust`).
    pub(crate) fn decl(&self) -> String {
        without_rust(&shown(self.item.as_str()))
    }
}

impl std::fmt::Debug for Trait {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.full())
    }
}

impl PartialEq for Trait {
    fn eq(&self, o: &Trait) -> bool {
        self.module == o.module && self.name == o.name
    }
}

/// The constraints of a signature: each variable and the trait it needs an implementation of,
/// by variable and then by the trait's full name.
pub type Wheres = Vec<(u32, Arc<Trait>)>;

/// `ws` in their order: by variable, then by the trait's full name.
pub fn sorted(mut ws: Wheres) -> Wheres {
    ws.sort_by(|(a, s), (b, t)| a.cmp(b).then_with(|| s.full_name().cmp_dotted(t.full_name())));
    ws.dedup_by(|(a, s), (b, t)| a == b && s == t);
    ws
}

/// The constraints of a `def`, which a source settles once it is read, and its body as the judgement
/// wrote it; shared by the copies of the definition.
#[derive(Clone, Default)]
pub struct WhereCell(Arc<Settled>, pub(crate) Arc<OnceLock<SyncArc<crate::sema::core::draft::Draft>>>);

pub(crate) use sync_arc::SyncArc;

mod sync_arc {
    use std::sync::Arc;

    /// An `Arc` that is `Send` and `Sync` by its trait object, not by the fields of `T`: the
    /// compiler's proof of those traits for the program's types, which hold one another in cycles,
    /// stops here and stays within the default recursion limit.
    pub(crate) struct SyncArc<T>(Arc<dyn Get<T> + Send + Sync>);

    trait Get<T> {
        fn get(&self) -> &T;
    }

    impl<T> Get<T> for T {
        fn get(&self) -> &T {
            self
        }
    }

    impl<T: Send + Sync + 'static> SyncArc<T> {
        pub(crate) fn new(x: T) -> SyncArc<T> {
            SyncArc(Arc::new(x))
        }
    }

    impl<T> Clone for SyncArc<T> {
        fn clone(&self) -> SyncArc<T> {
            SyncArc(self.0.clone())
        }
    }

    impl<T> std::ops::Deref for SyncArc<T> {
        type Target = T;

        fn deref(&self) -> &T {
            (*self.0).get()
        }
    }
}

/// The constraints alone.
#[derive(Default)]
pub(crate) struct Settled {
    list: RwLock<Wheres>,
    pending: std::sync::atomic::AtomicBool,
    /// The variables its calls need a trait of themselves, not through an impl for a type made of them
    /// (`own_needs`), known once its group is checked.
    needs: RwLock<Vec<u32>>,
}

impl Settled {
    pub(crate) fn get(&self) -> Wheres {
        self.list.read().map(|w| w.clone()).unwrap_or_default()
    }

    pub(crate) fn needs(&self) -> Vec<u32> {
        self.needs.read().map(|n| n.clone()).unwrap_or_default()
    }

    /// Whether its source has yet to settle it.
    pub(crate) fn pending(&self) -> bool {
        self.pending.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl WhereCell {
    pub fn get(&self) -> Wheres {
        self.0.get()
    }

    pub fn set(&self, w: Wheres) {
        if let Ok(mut s) = self.0.list.write() {
            *s = w;
        }
    }

    /// The same constraints, without the body of the definition, which may hold this.
    pub(crate) fn alone(&self) -> Arc<Settled> {
        self.0.clone()
    }

    pub(crate) fn needs(&self) -> Vec<u32> {
        self.0.needs()
    }

    /// Sets `needs`; whether that changed it.
    pub(crate) fn set_needs(&self, n: Vec<u32>) -> bool {
        let Ok(mut had) = self.0.needs.write() else { return false };
        let changed = *had != n;
        *had = n;
        changed
    }

    pub(crate) fn set_pending(&self, pending: bool) {
        self.0.pending.store(pending, std::sync::atomic::Ordering::Relaxed);
    }
}

impl std::fmt::Debug for WhereCell {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?}", self.get())
    }
}

impl PartialEq for WhereCell {
    fn eq(&self, o: &WhereCell) -> bool {
        Arc::ptr_eq(&self.0, &o.0) || self.get() == o.get()
    }
}

/// The implementations of every module read, in the order read, and the places of those of each
/// trait for the types one constructor makes.
#[derive(Clone, Default)]
pub(crate) struct Impls {
    all: Vec<Arc<ImplDef>>,
    places: crate::hash::FastMap<(Full, Con), Vec<u32>>,
}

/// What makes a type an implementation can be for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Con {
    Foreign(super::Elem),
    Sum(Full),
}

impl Con {
    fn of(t: &Ty) -> Option<Con> {
        match t {
            Ty::Foreign(e, _) => Some(Con::Foreign(*e)),
            Ty::Sum(s) | Ty::Rec(s) => Some(Con::Sum(s.def)),
            _ => None,
        }
    }

    fn full(self) -> Full {
        match self {
            Con::Foreign(e) => e.full(),
            Con::Sum(f) => f,
        }
    }
}

impl PartialEq for Impls {
    fn eq(&self, o: &Impls) -> bool {
        self.all == o.all
    }
}

impl std::fmt::Debug for Impls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.all.fmt(f)
    }
}

impl Impls {
    pub(crate) fn push(&mut self, i: Arc<ImplDef>) {
        let con = Con::of(&i.head).expect("the type of an impl");
        self.places.entry((Full::new(i.tr.module, i.tr.name), con)).or_default().push(self.all.len() as u32);
        self.all.push(i);
    }

    /// `i` in the place of `old`, an implementation of the same trait for the same type.
    pub(crate) fn replace(&mut self, old: &Arc<ImplDef>, i: Arc<ImplDef>) {
        if let Some(k) = self.all.iter().position(|o| Arc::ptr_eq(o, old)) {
            self.all[k] = i;
        }
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Arc<ImplDef>> {
        self.all.iter()
    }

    /// The implementations of `t` whose type the constructor of `ty` makes, in the order read.
    fn of<'a>(&'a self, t: &Trait, ty: &Ty) -> impl Iterator<Item = &'a Arc<ImplDef>> {
        Con::of(ty).into_iter().flat_map(|c| self.made_by(t, c))
    }

    fn made_by<'a>(&'a self, t: &Trait, con: Con) -> impl Iterator<Item = &'a Arc<ImplDef>> {
        self.places.get(&(t.full_name(), con)).into_iter().flatten().map(|k| &self.all[*k as usize])
    }
}

/// An implementation `(impl (TRAIT TYPE) ...)`: the type with its letters as variables 0, 1,
/// ..., and a method for each of the trait's.
pub struct ImplDef {
    pub tr: Arc<Trait>,
    pub module: Sym,
    pub head: Ty,
    pub letters: Vec<Sym>,
    /// Its methods, read where `lazy` waits until one is first asked for.
    methods: OnceLock<Vec<Method>>,
    lazy: Option<SyncArc<Lazy>>,
    pub item: Written,
    /// The place of its item.
    at: crate::parse::names::Place,
    pub seq: u64,
    /// The constraints on the letters the methods need, settled with the source it is in.
    context: WhereCell,
    /// Of one made by `@derive`, what `context_for` finds before that.
    derives: OnceLock<Wheres>,
    /// Made by `@derive` on the alias of its type.
    pub derived: bool,
    /// Where the definition of the type that derives it is written.
    from: Option<Written>,
    /// Written `@structural`: its `extern` method compares or writes as the carrier does.
    marked: bool,
    structural: OnceLock<bool>,
    _count: crate::interp::live::Counted,
}

/// The methods `extern` of an implementation in a registered source, kept to be read when one
/// is first asked for: the item's tokens and text, the `extern` items `install` read of it, for
/// each method of the trait the place of its part and of its `extern`, and the names seen where
/// the item stands, which its types are read with.
struct Lazy {
    item: &'static str,
    toks: &'static [Token<'static>],
    externs: &'static [crate::parse::reader::ExternHead],
    picks: Vec<(usize, usize)>,
    head_text: Sym,
    own: Sym,
    space: crate::parse::names::Space,
    /// The error of reading them, where they do not fit.
    failed: OnceLock<CheckError>,
}

/// The implementations whose methods are not read yet (`Lazy`), and those whose reading failed.
static LAZY: std::sync::Mutex<Vec<Arc<ImplDef>>> = std::sync::Mutex::new(Vec::new());

/// Reads the methods of every implementation that waits; the first error of one.
pub(crate) fn read_all() -> Result<(), CheckError> {
    let failed = |i: &Arc<ImplDef>| i.lazy.as_ref().and_then(|l| l.failed.get().cloned());
    let mut waiting = LAZY.lock().unwrap_or_else(|e| e.into_inner());
    waiting.retain(|i| {
        i.methods();
        failed(i).is_some()
    });
    waiting.iter().find_map(failed).map_or(Ok(()), Err)
}

/// How a method of an implementation runs.
pub(crate) enum Method {
    /// A `def`: `call` is a call of it whose cell holds the dictionaries of the implementation's
    /// context its constraints are (`vars` maps the variables of its signature to the letters).
    Def { def: Arc<crate::sema::defs::Def>, vars: Vec<u32>, cell: Cell },
    /// An `extern`: its declaration, its constraints on the letters.
    Extern { sig: &'static Sig, imp: Impl },
    /// The method of `eq`, `ord` or `show` that `@derive` makes, by each tag: it runs the
    /// implementation for the type that carries, which `recipes` gives by the tag's place once
    /// the source is settled.
    Derived { tags: Arc<[DerivedTag]>, recipes: OnceLock<SyncArc<Vec<Option<DictSrc>>>> },
}

/// A tag of a type with a derived implementation.
#[derive(Clone)]
pub(crate) struct DerivedTag {
    pub(crate) name: Sym,
    pub(crate) carries: Option<Ty>,
    /// The fields `show` writes it by, in their order; none for another trait.
    pub(crate) fields: Arc<[Sym]>,
}

impl ImplDef {
    /// Where it is written: its item, or the definition of the type that derives it.
    fn written(&self) -> &Written {
        self.from.as_ref().unwrap_or(&self.item)
    }

    /// Whether its source writes `@structural`.
    pub(crate) fn marked(&self) -> bool {
        self.marked
    }

    /// Of an implementation for a sum type, the first tag and the type it carries that has no
    /// structural implementation of the trait where those of the context are.
    pub(crate) fn carries_unstructural(self: &Arc<ImplDef>) -> Option<(Sym, Ty)> {
        let tags = &self.head.sum()?.tags;
        tags.iter().filter_map(|(n, _)| Some((*n, self.head.carried(*n)?))).find(|(_, t)| {
            !src(&self.tr, t, &self.context(), &mut Made::default(), "").is_ok_and(|d| d.structural_with(&mut Structural { impls: vec![self.clone()], ..Structural::default() }))
        })
    }

    /// Whether its methods are the `extern`s of a registered source.
    pub(crate) fn in_rust(&self) -> bool {
        self.lazy.is_some()
    }

    /// Of one made by `@derive`, the implementations it takes for what the tags carry, but those for the types
    /// its letters stand for.
    pub(crate) fn carried(&self) -> Vec<Arc<ImplDef>> {
        let (mut met, mut out) = (Met::default(), Vec::new());
        for m in self.methods() {
            if let Method::Derived { tags, .. } = m {
                tags.iter().filter_map(|t| t.carries.as_ref()).for_each(|t| used(&self.tr, t, &mut met, &mut out));
            }
        }
        out
    }

    /// Its methods, in the order of its trait's. Those that wait and do not fit their trait are
    /// methods of the trait's signatures that fail with the error.
    pub(crate) fn methods(&self) -> &[Method] {
        self.methods.get_or_init(|| {
            let l = self.lazy.as_ref().expect("an implementation without its methods reads them later");
            self.read_lazy(l).unwrap_or_else(|e| {
                let e = l.failed.get_or_init(|| crate::parse::source::in_source(self.module, e));
                self.tr.methods.iter().enumerate().map(|(k, b)| self.failing(&b.sig, l.head_text, k, e)).collect()
            })
        })
    }

    fn read_lazy(&self, l: &Lazy) -> Result<Vec<Method>, CheckError> {
        let parts = inner_tokens(l.toks, 1);
        let texts = std::cell::OnceCell::new();
        let text = |j: usize| texts.get_or_init(|| inner_items(l.item, 1))[j];
        let mut names = crate::interp::vars::Parsed::default();
        names.space = l.space.clone();
        let read = || {
            let picks = l.picks.iter().zip(&self.tr.methods);
            picks.enumerate().map(|(k, (&(j, _), b))| extern_method(|| text(j), parts[j], l.item, &b.sig, &self.head, &self.letters, &self.tr, l.head_text, &l.own, (self.seq, k))).collect()
        };
        crate::interp::vars::parsing(&mut names, || self.item.read_from(l.item, |_| read()).unwrap_or_else(read))
    }

    /// The method `k`, of the signature `sig` in the trait, that fails with the error `e`.
    #[cold]
    fn failing(&self, sig: &Sig, head: Sym, k: usize, e: &CheckError) -> Method {
        let name = method_name(&self.tr, head, sig.name);
        let sig = registered_sig(Sig { name, module: self.module, ..instance(sig, &self.head) }, name, (self.seq, k));
        let e = e.clone().error();
        Method::Extern { sig, imp: Impl::Native(crate::host::builtins::NativeFn::new(move |_, _| Err(e.clone()))) }
    }

    /// Its context: what the methods need of the types its letters stand for.
    pub fn context(&self) -> Wheres {
        self.context.get()
    }

    /// Whether its source has yet to settle its context.
    pub(crate) fn set_pending(&self, pending: bool) {
        self.context.set_pending(pending);
    }

    /// The context the methods need now, as far as their constraints are settled.
    fn needs(&self) -> Result<Wheres, CheckError> {
        let mut out = Needed::default();
        if let Some(l) = &self.lazy {
            for &(_, e) in &l.picks {
                for (v, ts) in &l.externs[e].wheres {
                    for t in ts {
                        let (Some(k), Ok(Some(t))) = (self.letters.iter().position(|c| c == v), lookup(*t)) else {
                            return Err(self.read_lazy(l).err().unwrap_or_else(|| format!("where {v}: {t} names no type variable or no trait").into()));
                        };
                        out.set.push((k as u32, t));
                    }
                }
            }
            return Ok(sorted(out.set));
        }
        for m in self.methods() {
            match m {
                Method::Def { def, vars, .. } => out.set.extend(def.wheres.get().into_iter().map(|(k, t)| (vars[k as usize], t))),
                Method::Extern { sig, .. } => out.set.extend(sig.wheres.iter().cloned()),
                Method::Derived { tags, .. } => {
                    let who = Deriving(&self.tr, &self.head);
                    tags.iter().filter_map(|t| t.carries.as_ref()).try_for_each(|c| need(&self.tr, c, &mut out, &who))?;
                }
            }
        }
        Ok(sorted(out.set))
    }

    /// Whether its method does what `Value::same` or `builtins::shown` does where the
    /// implementations for its letters do: one its source writes `@structural`, or one `@derive`
    /// makes whose tags carry such types, none written by its fields.
    pub fn structural(self: &Arc<ImplDef>) -> bool {
        let mut seen = Structural::default();
        let b = self.structural_with(&mut seen);
        if b {
            seen.impls.iter().for_each(|i| _ = i.structural.set(true));
        }
        b
    }

    /// `structural`, the implementations met before taken as structural: a derived one may carry
    /// itself. Where the walk from the first gives true, every one it met is structural.
    fn structural_with(self: &Arc<ImplDef>, seen: &mut Structural) -> bool {
        if let Some(b) = self.structural.get() {
            return *b;
        }
        if seen.impls.iter().any(|i| Arc::ptr_eq(i, self)) {
            return true;
        }
        seen.impls.push(self.clone());
        if self.methods.get().is_none() && self.lazy.is_some() {
            let b = self.marked && self.tr.methods.len() == 1;
            let _ = self.structural.set(b);
            return b;
        }
        let b = match self.methods() {
            [Method::Extern { .. }] => self.marked,
            [Method::Derived { tags, recipes }] => tags.iter().all(|t| t.fields.is_empty()) && recipes.get().is_some_and(|rs| rs.iter().flatten().all(|r| r.structural_with(seen))),
            _ => false,
        };
        if !b {
            let _ = self.structural.set(false);
        }
        b
    }
}

impl std::fmt::Debug for ImplDef {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} in {}", shown(self.item.as_str()), self.module)
    }
}

impl PartialEq for ImplDef {
    fn eq(&self, o: &ImplDef) -> bool {
        self.tr == o.tr && self.module == o.module && self.item == o.item
    }
}

/// The implementation a run passes for a constraint, with the dictionaries of its context; for
/// a tuple, the language's rule with those of its positions.
#[derive(Clone)]
pub struct Dict(Arc<DictBody>);

struct DictBody {
    tr: Arc<Trait>,
    imp: ImplRef,
    subs: Arc<[Dict]>,
    hash: u64,
    structural: OnceLock<bool>,
    ty: OnceLock<Ty>,
}

/// What a walk for `structural` met before: implementations, and dictionaries by their place.
#[derive(Default)]
struct Structural {
    impls: Vec<Arc<ImplDef>>,
    dicts: rustc_hash::FxHashSet<usize>,
}

impl Drop for DictBody {
    fn drop(&mut self) {
        crate::interp::eval::drop_deep(&mut self.subs, Default::default);
    }
}

impl Dict {
    fn of(tr: Arc<Trait>, imp: ImplRef, subs: Arc<[Dict]>) -> Dict {
        use std::hash::{BuildHasher, Hash, Hasher};
        let mut h = rustc_hash::FxBuildHasher.build_hasher();
        Arc::as_ptr(&tr).hash(&mut h);
        imp.0.as_ref().map(std::sync::Weak::as_ptr).hash(&mut h);
        subs.iter().for_each(|d| h.write_u64(d.0.hash));
        Dict(Arc::new(DictBody { tr, imp, subs, hash: h.finish(), structural: OnceLock::new(), ty: OnceLock::new() }))
    }

    /// Whether `Value::same` compares as its `==` does, or `builtins::shown` writes as its `show`
    /// does.
    pub fn structural(&self) -> bool {
        *self.0.structural.get_or_init(|| crate::interp::eval::deep(|| self.0.imp.get().as_ref().is_none_or(ImplDef::structural) && self.0.subs.iter().all(Dict::structural)))
    }

    fn structural_with(&self, seen: &mut Structural) -> bool {
        if let Some(b) = self.0.structural.get() {
            return *b;
        }
        if !self.0.subs.is_empty() && !seen.dicts.insert(Arc::as_ptr(&self.0) as usize) {
            return true;
        }
        crate::interp::eval::deep(|| self.0.imp.get().is_none_or(|i| i.structural_with(seen)) && self.0.subs.iter().all(|d| d.structural_with(seen)))
    }

    /// The method `m` of its trait on the values `vals` (function values for its function
    /// parameters) and `last`, in the run of `env`.
    pub(crate) fn run(&self, m: usize, vals: &[Value], last: Last, env: &Run) -> Steps {
        if crate::interp::eval::run_low() {
            return crate::interp::eval::on_new_stack(|| self.run(m, vals, last, env));
        }
        let Some(imp) = &self.0.imp.get() else {
            return match self.0.tr.core {
                Some(Core::Eq) => Ok(Value::Word(self.tuple_eq(env, &vals[0], last.get())? as u64)),
                Some(Core::Ord) => Ok(Value::Word(self.tuple_before(env, &vals[0], last.get(), m == 1)? as u64)),
                _ => Ok(Value::Str(Rc::new(self.tuple_show(env, last.get())?.into()))),
            };
        };
        match &imp.methods()[m] {
            Method::Def { .. } => crate::interp::exec::run_method(env, self, m, vals, last.value()),
            Method::Extern { sig, imp: run } => {
                match run {
                    Impl::Native(f) if sig.wheres.is_empty() => match f.words() {
                        Some(w) if vals.len() < WORDS => {
                            let n = sig.params.len() + sig.last.is_some() as usize;
                            let mut ws = [0; WORDS];
                            for (k, v) in vals.iter().chain([last.get()]).take(n).enumerate() {
                                ws[k] = crate::host::rep::word(v);
                            }
                            (w.call)(&ws[..n]).map(Value::Word)
                        }
                        _ => crate::interp::exec::call_native(f, env, vals, last, &[]),
                    },
                    Impl::Native(f) => {
                        let ctx = imp.context();
                        let mine: Vec<Dict> = sig.wheres.iter().map(|w| self.0.subs[ctx.iter().position(|c| c == w).expect("a constraint of the context")].clone()).collect();
                        crate::interp::exec::call_native(f, env, vals, last, &mine)
                    }
                    Impl::Declared => Err(Error::new(format!("{} is declared without code, which a program read to be lowered does not run", sig.name))),
                    _ => unreachable!("an extern method is native"),
                }
            }
            Method::Derived { tags, recipes } => {
                let recipes = recipes.get().expect("the recipes of a settled source");
                let place = |t: Sym| tags.iter().position(|d| d.name == t).expect("a tag of the sum");
                let carried = |t: Sym| recipes[place(t)].as_ref().expect("a tag that carries a value").get(Some(&self.0.subs));
                match self.0.tr.core {
                    Some(Core::Eq) => Ok(Value::Word(match (&vals[0], last.get()) {
                        (Value::Sum(s, x), Value::Sum(t, y)) if s == t => match (x, y) {
                            (Some(x), Some(y)) => carried(*s).eq(env, x, y)?,
                            _ => true,
                        },
                        (Value::Tag(s, x), Value::Tag(t, y)) if s == t => carried(*s).eq(env, &Value::Tuple(x.clone()), &Value::Tuple(y.clone()))?,
                        _ => false,
                    } as u64)),
                    Some(Core::Ord) => Ok(Value::Word(match (&vals[0], last.get()) {
                        (Value::Sum(s, Some(x)), Value::Sum(t, Some(y))) if s == t && m == 1 => carried(*s).le(env, x, y)?,
                        (Value::Sum(s, Some(x)), Value::Sum(t, Some(y))) if s == t => carried(*s).lt(env, x, y)?,
                        (Value::Tag(s, x), Value::Tag(t, y)) if s == t && m == 1 => carried(*s).le(env, &Value::Tuple(x.clone()), &Value::Tuple(y.clone()))?,
                        (Value::Tag(s, x), Value::Tag(t, y)) if s == t => carried(*s).lt(env, &Value::Tuple(x.clone()), &Value::Tuple(y.clone()))?,
                        (x, y) if let (Some(s), Some(t)) = (x.tag_name(), y.tag_name()) => match s == t {
                            true => m == 1,
                            false => s.as_str() < t.as_str(),
                        },
                        _ => false,
                    } as u64)),
                    _ => Ok(Value::Str(Rc::new(match last.get() {
                        Value::Sum(t, None) => t.to_string(),
                        Value::Tag(t, vs) => match &*tags[place(*t)].fields {
                            [] => format!("({t} {})", carried(*t).show(env, &Value::Tuple(vs.clone()))?),
                            [f] => crate::rt::by_field(t.as_str(), &[f.as_str()], &[carried(*t).show(env, &Value::Tuple(vs.clone()))?]),
                            fs => crate::rt::by_field(t.as_str(), &fs.iter().map(|f| f.as_str()).collect::<Vec<_>>(), &carried(*t).tuple_parts(env, vs)?),
                        },
                        Value::Sum(t, Some(v)) => match (&*tags[place(*t)].fields, &***v) {
                            ([], v) => format!("({t} {})", carried(*t).show(env, v)?),
                            ([f], v) => crate::rt::by_field(t.as_str(), &[f.as_str()], &[carried(*t).show(env, v)?]),
                            (fs, Value::Tuple(vs)) => crate::rt::by_field(t.as_str(), &fs.iter().map(|f| f.as_str()).collect::<Vec<_>>(), &carried(*t).tuple_parts(env, vs)?),
                            (_, v) => unreachable!("a tuple, not {}", crate::host::builtins::shown(v)),
                        },
                        v => unreachable!("a derived show of a sum, not {}", crate::host::builtins::shown(v)),
                    }
                    .into()))),
                }
            }
        }
    }

    fn tuple_eq(&self, env: &Run, x: &Value, y: &Value) -> Result<bool, Error> {
        match (x, y) {
            (Value::Tuple(a), Value::Tuple(b)) => {
                for ((d, a), b) in self.0.subs.iter().zip(a.iter()).zip(b.iter()) {
                    if !d.eq(env, a, b)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Whether the tuple `x` comes before `y`, or with `or_equal` before or equal to it: by its
    /// first position, then by the next where those are equal, each by the dictionary of `ord`
    /// of its position; positions neither before, after nor equal (NaN) end it with 0.
    fn tuple_before(&self, env: &Run, x: &Value, y: &Value, or_equal: bool) -> Result<bool, Error> {
        if let (Value::Tuple(a), Value::Tuple(b)) = (x, y) {
            for ((d, a), b) in self.0.subs.iter().zip(a.iter()).zip(b.iter()) {
                if d.lt(env, a, b)? {
                    return Ok(true);
                }
                if !d.le(env, a, b)? {
                    return Ok(false);
                }
            }
        }
        Ok(or_equal)
    }

    fn tuple_show(&self, env: &Run, x: &Value) -> Result<String, Error> {
        match x {
            Value::Tuple(vs) => Ok(format!("({})", self.tuple_parts(env, vs)?.join(", "))),
            v => unreachable!("a tuple, not {}", crate::host::builtins::shown(v)),
        }
    }

    /// The positions `vs` of a tuple, each as `show` writes it.
    fn tuple_parts(&self, env: &Run, vs: &[Value]) -> Result<Vec<String>, Error> {
        self.0.subs.iter().zip(vs).map(|(d, v)| d.show(env, v)).collect()
    }

    /// `x == y` by this dictionary of `eq`.
    pub fn eq(&self, env: &Run, x: &Value, y: &Value) -> Result<bool, Error> {
        if self.structural() {
            return Ok(x.same(y));
        }
        Ok(crate::host::rep::word(&self.run(0, std::slice::from_ref(x), Last::Ref(y), env)?) != 0)
    }

    /// `x < y` by this dictionary of `ord`.
    pub fn lt(&self, env: &Run, x: &Value, y: &Value) -> Result<bool, Error> {
        Ok(crate::host::rep::word(&self.run(0, std::slice::from_ref(x), Last::Ref(y), env)?) != 0)
    }

    /// `x <= y` by this dictionary of `ord`.
    pub fn le(&self, env: &Run, x: &Value, y: &Value) -> Result<bool, Error> {
        Ok(crate::host::rep::word(&self.run(1, std::slice::from_ref(x), Last::Ref(y), env)?) != 0)
    }

    /// `x` as this dictionary of `show` writes it.
    pub fn show(&self, env: &Run, x: &Value) -> Result<String, Error> {
        if self.structural() {
            return Ok(crate::host::builtins::shown(x));
        }
        match self.run(0, &[], Last::Ref(x), env)? {
            Value::Str(t) => Ok(t.to_string()),
            v => unreachable!("show gives a text, not {}", crate::host::builtins::shown(&v)),
        }
    }
}

impl Dict {
    /// The method `m` of its trait on the values `vals` and `last`, as a host function's
    /// dictionary calls it (`RunDict`): `==` of a structural `eq` is `Value::same`, `show` of a
    /// structural one `builtins::shown`.
    pub(crate) fn apply(&self, m: usize, vals: &[Value], last: &Value, env: &Run) -> Steps {
        if self.structural() {
            match self.0.tr.core {
                Some(Core::Eq) => return Ok(Value::Word(vals[0].same(last) as u64)),
                Some(Core::Show) => return Ok(Value::Str(Rc::new(crate::host::builtins::shown(last).into()))),
                _ => {}
            }
        }
        self.run(m, vals, Last::Ref(last), env)
    }
}

/// How a call gets the dictionary of one constraint: made before the run, the run's own at a
/// position, or an implementation of the trait (none for a tuple, by the language's rule) with
/// dictionaries got so.
#[derive(Clone)]
pub enum DictSrc {
    Built(Dict),
    Slot(u32),
    Impl(Arc<DictOf>),
}

/// The trait, the implementation and the dictionaries of its context.
pub struct DictOf {
    pub(crate) tr: Arc<Trait>,
    pub(crate) imp: ImplRef,
    pub(crate) subs: Box<[DictSrc]>,
}

impl Drop for DictOf {
    fn drop(&mut self) {
        crate::interp::eval::drop_deep(&mut self.subs, Default::default);
    }
}

/// The implementation a dictionary runs (none for a tuple's), held by the program that has it:
/// one held here would hold itself through the cells of its methods' bodies.
#[derive(Clone)]
pub struct ImplRef(Option<std::sync::Weak<ImplDef>>);

impl ImplRef {
    fn of(i: Option<&Arc<ImplDef>>) -> ImplRef {
        ImplRef(i.map(Arc::downgrade))
    }

    fn get(&self) -> Option<Arc<ImplDef>> {
        self.0.as_ref().map(|w| w.upgrade().expect("an implementation of a program that is held"))
    }

    fn same(&self, other: &ImplRef) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => std::sync::Weak::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

impl Dict {
    /// The dictionary of `tr` by the implementation `imp` (none for a tuple's), the dictionaries
    /// of its context `subs`.
    pub(crate) fn make(tr: Arc<Trait>, imp: Option<&Arc<ImplDef>>, subs: Arc<[Dict]>) -> Dict {
        Dict::of(tr, ImplRef::of(imp), subs)
    }

    /// Its trait, its implementation (none for a tuple's) and the dictionaries of its context.
    pub(crate) fn parts(&self) -> (&Arc<Trait>, Option<Arc<ImplDef>>, &Arc<[Dict]>) {
        (&self.0.tr, self.0.imp.get(), &self.0.subs)
    }

    /// The type it is a dictionary for, as far as its implementations and theirs tell: a letter
    /// of an implementation no constraint of its context names is `Nothing`.
    pub(crate) fn ty(&self) -> Ty {
        let ty = || match self.0.imp.get() {
            Some(i) => {
                let ls = i.letter_tys(&self.0.subs);
                i.head.map_vars(&mut |k| ls.get(k as usize).cloned().unwrap_or(Ty::Nothing))
            }
            None => Ty::Tuple(self.0.subs.iter().map(Dict::ty).collect()),
        };
        self.0.ty.get_or_init(|| crate::interp::eval::deep(ty)).clone()
    }

    /// The types the variables of the method `m` stand for where it is a `def` of its
    /// implementation (`Method::Def::vars`), `Nothing` where the implementation does not tell.
    pub(crate) fn method_types(&self, m: usize) -> Vec<Ty> {
        let Some(i) = self.0.imp.get() else { return Vec::new() };
        let Method::Def { vars, .. } = &i.methods()[m] else { return Vec::new() };
        let ls = i.letter_tys(&self.0.subs);
        vars.iter().map(|l| ls.get(*l as usize).cloned().unwrap_or(Ty::Nothing)).collect()
    }
}

impl PartialEq for Dict {
    fn eq(&self, other: &Dict) -> bool {
        self.same(other, &mut Default::default())
    }
}

impl Eq for Dict {}

impl std::hash::Hash for Dict {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        h.write_u64(self.0.hash);
    }
}

impl Dict {
    /// `==`, the pairs of places in `met` found the same before.
    fn same(&self, other: &Dict, met: &mut rustc_hash::FxHashSet<(usize, usize)>) -> bool {
        let (a, b) = (&self.0, &other.0);
        if Arc::ptr_eq(a, b) {
            return true;
        }
        if a.hash != b.hash || !Arc::ptr_eq(&a.tr, &b.tr) || !a.imp.same(&b.imp) || a.subs.len() != b.subs.len() {
            return false;
        }
        a.subs.is_empty() || !met.insert((Arc::as_ptr(a) as usize, Arc::as_ptr(b) as usize)) || crate::interp::eval::deep(|| a.subs.iter().zip(&*b.subs).all(|(x, y)| x.same(y, met)))
    }
}

impl ImplDef {
    /// The type each letter stands for, given the dictionaries `subs` of its context: that of
    /// the first constraint on it, else `Nothing`.
    fn letter_tys(&self, subs: &[Dict]) -> Vec<Ty> {
        let mut out: Vec<Option<Ty>> = vec![None; self.letters.len()];
        for ((l, _), d) in self.context().iter().zip(subs) {
            if let Some(t) = out.get_mut(*l as usize).filter(|t| t.is_none()) {
                *t = Some(d.ty());
            }
        }
        out.into_iter().map(|t| t.unwrap_or(Ty::Nothing)).collect()
    }
}

impl ImplRef {
    /// The implementation; none for a tuple's.
    pub(crate) fn imp(&self) -> Option<Arc<ImplDef>> {
        self.get()
    }
}

impl DictSrc {
    /// The dictionary, `run` the dictionaries of the run the call is in.
    pub fn get(&self, run: Option<&[Dict]>) -> Dict {
        self.get_in(run, &mut FastMap::default())
    }

    /// `get`, `made` the dictionaries made before, by the places of what gives them.
    fn get_in(&self, run: Option<&[Dict]>, made: &mut FastMap<usize, Dict>) -> Dict {
        match self {
            DictSrc::Built(d) => d.clone(),
            DictSrc::Slot(i) => run.expect("the dictionaries of the run")[*i as usize].clone(),
            DictSrc::Impl(m) => crate::interp::eval::deep(|| m.mapped(made, |made| Dict::of(m.tr.clone(), m.imp.clone(), m.subs.iter().map(|s| s.get_in(run, made)).collect()))),
        }
    }

    /// The dictionary in a place where those of the run are `run`.
    pub(crate) fn with(&self, run: &[DictSrc]) -> DictSrc {
        self.with_in(run, &mut FastMap::default())
    }

    fn with_in(&self, run: &[DictSrc], made: &mut FastMap<usize, DictSrc>) -> DictSrc {
        match self {
            DictSrc::Slot(i) => run[*i as usize].clone(),
            DictSrc::Impl(m) => crate::interp::eval::deep(|| {
                m.mapped(made, |made| {
                    let subs = m.subs.iter().map(|s| s.with_in(run, made)).collect();
                    DictSrc::Impl(Arc::new(DictOf { tr: m.tr.clone(), imp: m.imp.clone(), subs }))
                })
            }),
            DictSrc::Built(_) => self.clone(),
        }
    }

    /// Whether the dictionary it gives is structural where those of the run's constraints are,
    /// what was met before taken as structural.
    fn structural_with(&self, seen: &mut Structural) -> bool {
        match self {
            DictSrc::Slot(_) => true,
            DictSrc::Built(d) => d.structural_with(seen),
            DictSrc::Impl(m) => {
                if !seen.dicts.insert(Arc::as_ptr(m) as usize) {
                    return true;
                }
                crate::interp::eval::deep(|| m.imp.get().is_none_or(|i| i.structural_with(seen)) && m.subs.iter().all(|s| s.structural_with(seen)))
            }
        }
    }
}

impl DictOf {
    /// What `f` makes of it, once for each place: `made` holds what was made before.
    pub(crate) fn mapped<T: Clone>(self: &Arc<DictOf>, made: &mut FastMap<usize, T>, f: impl FnOnce(&mut FastMap<usize, T>) -> T) -> T {
        let at = Arc::as_ptr(self) as usize;
        if let Some(d) = made.get(&at) {
            return d.clone();
        }
        let d = f(made);
        made.insert(at, d.clone());
        d
    }
}

/// The variables of an obligation past this one are not of the signature: a type nothing tells.
pub(crate) const FREE: u32 = 1 << 24;

/// What an obligation needs: an implementation of a trait for its one type, or those a `def`'s
/// constraints need for the types its variables stand for.
#[derive(Clone)]
pub(crate) enum Want {
    Trait(Arc<Trait>),
    /// `eq` for a comparison `==`, whose cell holds no dictionary where it is structural: the
    /// run compares by `Value::same` then.
    Compare,
    Def(Arc<Settled>),
}

/// What a need is of, as its errors write it: a text, or a function.
#[derive(Clone)]
pub(crate) enum Who {
    Text(Arc<str>),
    /// A function by its full name, written as the parse writes it when an error needs it.
    Named(crate::sym::Full),
}

impl Who {
    /// The function `f`, as a text where a local name hides it, which only its item knows.
    pub(crate) fn named(f: crate::sym::Full) -> Who {
        match crate::parse::names::hidden(f.name) {
            true => Who::Text(crate::parse::names::shown(f.module, f.name).into()),
            false => Who::Named(f),
        }
    }
}

impl std::fmt::Display for Who {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Who::Text(t) => f.write_str(t),
            Who::Named(n) => f.write_str(&crate::parse::names::shown(n.module, n.name)),
        }
    }
}

/// A need of a call of the function `who`, its types in the variables of the signature
/// of the function it is in (past `FREE` those of no variable of it).
#[derive(Clone)]
pub(crate) struct Ob {
    pub(crate) want: Want,
    pub(crate) args: Arc<[Ty]>,
    pub(crate) who: Who,
    /// Where the call that needs it is written.
    pub(crate) at: Option<crate::parse::source::Written>,
}

/// The variables of a signature, of the first `FREE`, that the needs `obs` ask a trait of themselves:
/// those of its calls and operators, and those the `needs` of the functions it calls give them.
pub(crate) fn own_needs(obs: &[Ob]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut var = |t: Option<&Ty>| {
        if let Some(Ty::Var(k)) = t
            && *k < FREE
        {
            out.push(*k);
        }
    };
    for ob in obs {
        match &ob.want {
            Want::Trait(_) | Want::Compare => var(ob.args.first()),
            Want::Def(d) => d.needs().into_iter().for_each(|j| var(ob.args.get(j as usize))),
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// A function whose constraints a source settles: what it is for errors, its constraints, the
/// needs of its calls, and the constraints of the definition it replaces.
#[derive(Clone)]
pub(crate) struct Owner {
    pub(crate) what: String,
    pub(crate) wheres: WhereCell,
    pub(crate) obs: Vec<Ob>,
    pub(crate) before: Option<(WhereCell, Sig, Sig, Option<crate::parse::source::Written>)>,
    /// Where it is written.
    pub(crate) at: Option<crate::parse::source::Written>,
}

/// Settles the constraints of the functions `owners` and the contexts of the implementations
/// `impls` read with them: the least ones their needs hold with; then writes the dictionaries
/// each call passes.
pub(crate) fn solve(owners: &[Owner], impls: &[Arc<ImplDef>]) -> Result<(), CheckError> {
    loop {
        let mut changed = false;
        for i in impls {
            let w = i.needs().map_err(|e| e.at(Some(i.written())))?;
            if w != i.context() {
                i.context.set(w);
                changed = true;
            }
        }
        for o in owners {
            let mut set = needed(&o.obs).map_err(|e| at(o, e))?;
            // A definition again keeps the constraints of the one it replaces, which its callers pass.
            if let Some((before, ..)) = &o.before {
                set.extend(before.get());
            }
            let set = sorted(set);
            if set != o.wheres.get() {
                o.wheres.set(set);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for o in owners {
        if let Some((before, old, new, old_at)) = &o.before {
            let now = needed(&o.obs).map_err(|e| at(o, e))?;
            let (was, now) = (before.get(), sorted(now));
            if now.iter().any(|w| !was.contains(w)) {
                let new = Sig { wheres: now, ..new.clone() };
                return Err(at(o, format!("{} is defined {} as {old}; a later definition replaces it only with the same signature, not {new}", old.name, crate::sema::elab::defined_at(old_at.as_ref()))));
            }
        }
    }
    for i in impls.iter().filter(|i| i.lazy.is_none()) {
        for m in i.methods() {
            match m {
                Method::Def { def, vars, cell } => {
                    let ctx = i.context();
                    let srcs: Arc<[DictSrc]> = def.wheres.get().iter().map(|(k, t)| DictSrc::Slot(ctx.iter().position(|(j, s)| *j == vars[*k as usize] && s == t).expect("a constraint of the context") as u32)).collect();
                    if !srcs.is_empty() {
                        cell.set_dicts(srcs);
                    }
                }
                Method::Derived { tags, recipes } => {
                    let (who, context, mut made) = (Deriving(&i.tr, &i.head), i.context(), Made::default());
                    let made = tags.iter().map(|t| t.carries.as_ref().map(|c| src(&i.tr, c, &context, &mut made, &who)).transpose()).collect::<Result<Vec<_>, _>>().map_err(|e| CheckError::about(Some(i.written()), e))?;
                    let _ = recipes.set(SyncArc::new(made));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// `solve` for the messages of a source whose reading failed: the constraints its needs give as
/// far as they hold, each kept once found; nothing reported, no dictionaries written.
pub(crate) fn settle(owners: &[Owner], impls: &[Arc<ImplDef>]) -> Result<(), CheckError> {
    let grow = |cell: &WhereCell, found: Wheres| {
        let all = sorted(cell.get().into_iter().chain(found).collect());
        let changed = all != cell.get();
        cell.set(all);
        changed
    };
    loop {
        let mut changed = false;
        for i in impls {
            if let Ok(w) = i.needs() {
                changed |= grow(&i.context, w);
            }
        }
        for o in owners {
            let mut found = Needed::default();
            for ob in &o.obs {
                let _ = needs(ob, &mut found);
            }
            changed |= grow(&o.wheres, found.set);
        }
        if !changed {
            break;
        }
    }
    for (before, now) in owners.iter().filter_map(|o| Some((&o.before.as_ref()?.0, &o.wheres))) {
        let was = before.get();
        if now.get().iter().all(|w| was.contains(w)) {
            now.set(was);
        }
    }
    Ok(())
}

/// Counts a step of a walk over the traits a type needs or their dictionaries, for the tests.
#[inline(always)]
pub(crate) fn walked() {
    #[cfg(test)]
    WALKED.with(|w| w.set(w.get() + 1));
}

#[cfg(test)]
thread_local! {
    pub(crate) static WALKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn at(o: &Owner, e: impl Into<CheckError>) -> CheckError {
    let e = match o.what.is_empty() {
        true => e.into(),
        false => e.into().map(|e| format!("{}: {e}", o.what)),
    };
    e.at(o.at.as_ref())
}

/// The dictionaries a call of `who` that needs `want` of the types `args` passes in a run with the
/// constraints `wheres`; none for a comparison by structure.
pub(crate) fn sources(want: &Want, args: &[Ty], who: &impl std::fmt::Display, wheres: &Wheres) -> Result<Vec<DictSrc>, String> {
    let mut made = Made::default();
    Ok(match want {
        Want::Trait(t) => vec![src(t, &args[0], wheres, &mut made, who)?],
        Want::Compare => match src(&core_for(Core::Eq, who)?, &args[0], wheres, &mut made, who)? {
            DictSrc::Built(ref d) if d.structural() => Vec::new(),
            s => vec![s],
        },
        Want::Def(w) => w.get().iter().map(|(k, t)| src(t, &args[*k as usize], wheres, &mut made, who)).collect::<Result<_, _>>()?,
    })
}

/// The dictionaries found, each of one trait for one type.
type Made = FastMap<(Full, Ty), DictSrc>;

/// How a call in a run with the constraints `wheres` gets the dictionary of `t` for `ty`; `made`, those
/// found before in the same run.
fn src(t: &Arc<Trait>, ty: &Ty, wheres: &Wheres, made: &mut Made, who: &(impl std::fmt::Display + ?Sized)) -> Result<DictSrc, String> {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| src(t, ty, wheres, made, who));
    }
    if let Ty::Var(k) = ty {
        debug_assert!(wheres.is_sorted_by_key(|(j, _)| *j));
        let first = wheres.partition_point(|(j, _)| j < k);
        let i = wheres[first..].iter().take_while(|(j, _)| j == k).position(|(_, s)| s == t);
        return i.map(|i| DictSrc::Slot((first + i) as u32)).ok_or_else(|| ambiguous(t, who));
    }
    let key = nested(ty).then(|| (t.full_name(), ty.clone()));
    if let Some(d) = key.as_ref().and_then(|k| made.get(k)) {
        return Ok(d.clone());
    }
    walked();
    let (imp, subs) = match ty {
        Ty::Tuple(ts) if t.core.is_some() => (None, ts.iter().map(|u| src(t, u, wheres, made, who)).collect::<Result<Box<[_]>, _>>()?),
        _ => {
            let (imp, args) = find_for(t, ty, who)?;
            let subs = imp.context().iter().map(|(j, s)| src(s, letter(&args, *j, s, who)?, wheres, made, who)).collect::<Result<_, _>>()?;
            (Some(imp), subs)
        }
    };
    let built = |d: &DictSrc| if let DictSrc::Built(d) = d { Some(d.clone()) } else { None };
    let imp = ImplRef::of(imp.as_ref());
    let d = match subs.iter().map(built).collect::<Option<Arc<[Dict]>>>() {
        Some(subs) => DictSrc::Built(Dict::of(t.clone(), imp, subs)),
        None => DictSrc::Impl(Arc::new(DictOf { tr: t.clone(), imp, subs })),
    };
    if let Some(k) = key {
        made.insert(k, d.clone());
    }
    Ok(d)
}

/// Whether a walk keeps `ty` to look at it once: some type in it holds others in turn. The walk over any other
/// type ends at the types in it.
fn nested(ty: &Ty) -> bool {
    fn parts(ty: &Ty) -> &[Ty] {
        match ty {
            Ty::Foreign(_, ts) | Ty::Tuple(ts) => ts,
            Ty::Sum(s) | Ty::Rec(s) => &s.args,
            _ => &[],
        }
    }
    parts(ty).iter().any(|t| !parts(t).is_empty())
}

/// The traits and types looked at.
type Met = FastMap<(Full, Ty), ()>;

/// Whether `t` for `ty` is to be looked at: not where `met` has it from before.
fn first(met: &mut Met, t: &Trait, ty: &Ty) -> bool {
    !nested(ty) || met.insert((t.full_name(), ty.clone()), ()).is_none()
}

/// The constraints found on the variables of a signature, and what was looked at for them.
#[derive(Default)]
struct Needed {
    set: Wheres,
    met: Met,
}

/// Adds to `to` the constraints on the signature's variables the obligation `ob` needs.
fn needs(ob: &Ob, to: &mut Needed) -> Result<(), CheckError> {
    let r = match &ob.want {
        Want::Trait(t) => need(t, &ob.args[0], to, &ob.who),
        Want::Compare => need(&core_for(Core::Eq, &ob.who)?, &ob.args[0], to, &ob.who),
        Want::Def(w) => w.get().iter().try_for_each(|(k, t)| need(t, &ob.args[*k as usize], to, &ob.who)),
    };
    r.map_err(|e| CheckError::about(ob.at.as_ref(), e))
}

fn needed(obs: &[Ob]) -> Result<Wheres, CheckError> {
    let mut to = Needed::default();
    obs.iter().try_for_each(|ob| needs(ob, &mut to))?;
    Ok(to.set)
}

/// The constraints on the signature's variables the obligations `obs` need.
pub(crate) fn wheres(obs: &[Ob]) -> Result<Wheres, CheckError> {
    needed(obs).map(sorted)
}

/// The error where `ob`, of the top level or of a checked function, needs what no implementation has.
pub(crate) fn missing(ob: &Ob) -> Result<(), CheckError> {
    needs(ob, &mut Needed::default())
}

fn need(t: &Arc<Trait>, ty: &Ty, to: &mut Needed, who: &(impl std::fmt::Display + ?Sized)) -> Result<(), String> {
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| need(t, ty, to, who));
    }
    if let Ty::Var(k) = ty {
        if *k >= FREE {
            return Err(ambiguous(t, who));
        }
        to.set.push((*k, t.clone()));
        return Ok(());
    }
    if !first(&mut to.met, t, ty) {
        return Ok(());
    }
    walked();
    if let (Ty::Tuple(ts), Some(_)) = (ty, t.core) {
        return ts.iter().try_for_each(|u| need(t, u, to, who));
    }
    let (imp, args) = match find(t, ty) {
        Some(f) => f,
        None if Con::of(ty).is_some_and(|c| writes(t, c)) => return Ok(()),
        None => find_for(t, ty, who)?,
    };
    imp.context().iter().try_for_each(|(j, s)| need(s, letter(&args, *j, s, who)?, to, who))
}

/// Adds to `out` the implementations `ob` takes, but those its caller gives it.
pub(crate) fn used_by(ob: &Ob, out: &mut Vec<Arc<ImplDef>>) {
    let mut met = Met::default();
    match &ob.want {
        Want::Trait(t) => used(t, &ob.args[0], &mut met, out),
        Want::Compare => core(Core::Eq).iter().for_each(|t| used(t, &ob.args[0], &mut met, out)),
        Want::Def(w) => w.get().iter().for_each(|(k, t)| used(t, &ob.args[*k as usize], &mut met, out)),
    }
}

/// `used_by` for an implementation of `t` for `ty`; `met`, those looked at before.
fn used(t: &Arc<Trait>, ty: &Ty, met: &mut Met, out: &mut Vec<Arc<ImplDef>>) {
    if !first(met, t, ty) {
        return;
    }
    walked();
    crate::interp::eval::deep(|| {
        if let (Ty::Tuple(ts), Some(_)) = (ty, t.core) {
            return ts.iter().for_each(|u| used(t, u, met, out));
        }
        let Some((imp, args)) = find(t, ty) else { return };
        imp.context().iter().filter_map(|(j, s)| Some((s, args[*j as usize].as_ref()?))).for_each(|(s, u)| used(s, u, met, out));
        out.push(imp);
    })
}

/// The type the letter `j` of an implementation stands for (`find`), which needs `t`.
fn letter<'t>(args: &'t [Option<Ty>], j: u32, t: &Trait, who: &(impl std::fmt::Display + ?Sized)) -> Result<&'t Ty, String> {
    args[j as usize].as_ref().ok_or_else(|| ambiguous(t, who))
}

/// Whether a value of type `ty` has an implementation of `t`.
pub(crate) fn has(t: &Arc<Trait>, ty: &Ty) -> bool {
    need(t, ty, &mut Needed::default(), "").is_ok()
}

/// The trait `0` derived for the type `1`, as the errors of deriving it write it.
struct Deriving<'a>(&'a Trait, &'a Ty);

impl std::fmt::Display for Deriving<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "cannot derive {} for {}", self.0.shown(), pattern(self.1))
    }
}

fn ambiguous(t: &Trait, who: &(impl std::fmt::Display + ?Sized)) -> String {
    format!("{who} needs {} for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE", t.shown())
}

/// The implementation of `t` for `ty` and the types its letters stand for there; the error
/// where there is none.
fn find_for(t: &Arc<Trait>, ty: &Ty, who: &(impl std::fmt::Display + ?Sized)) -> Result<(Arc<ImplDef>, Vec<Option<Ty>>), String> {
    if let Some(f) = find(t, ty) {
        return Ok(f);
    }
    let (tn, shown) = (t.shown(), ty.to_string());
    Err(match ty {
        Ty::Fn(..) => format!("{who}: {shown} has no {tn}: function values have no impls"),
        Ty::Tuple(_) => format!("{who}: {shown} has no {tn}: a tuple has no impls"),
        Ty::Foreign(e, _) if ![e.full().module, t.module].contains(&crate::parse::names::own()) => format!("{who}: {shown} has no {tn}"),
        Ty::Sum(s) | Ty::Rec(s) if ![s.def.module, t.module].contains(&crate::parse::names::own()) => format!("{who}: {shown} has no {tn}: take the value apart with case"),
        _ => format!("{who}: {shown} has no {tn}: write (impl ({tn} {}) ...)", pattern(ty)),
    })
}

/// The implementation of `t` for `ty` among those of the modules read, and the types its
/// letters stand for; `None` for a letter no part of `ty` fixes.
pub(crate) fn find(t: &Arc<Trait>, ty: &Ty) -> Option<(Arc<ImplDef>, Vec<Option<Ty>>)> {
    crate::parse::names::with(|s| {
        s.impls.of(t, ty).find_map(|i| {
            let mut got = vec![None; i.letters.len()];
            matches(&i.head, ty, &mut got).then(|| (i.clone(), got))
        })
    })
}

/// What the implementation of `t` for the types `con` makes needs of the types its letters stand for; none
/// where there is no such implementation and the source text under way writes none. That of an `impl` of
/// this text is told only once the text is read, so it needs nothing here.
pub(crate) fn context_for(t: &Arc<Trait>, con: Con) -> Option<Wheres> {
    context_in(t, con, &mut Vec::new())
}

/// `context_for`, `under` the derived implementations whose contexts are being found.
fn context_in(t: &Arc<Trait>, con: Con, under: &mut Vec<Arc<ImplDef>>) -> Option<Wheres> {
    if writes(t, con) {
        return Some(Vec::new());
    }
    let i = crate::parse::names::with(|s| s.impls.made_by(t, con).next().cloned())?;
    Some(match i.context.0.pending() {
        false => i.context(),
        true if !i.derived || under.iter().any(|u| Arc::ptr_eq(u, &i)) => Vec::new(),
        true => {
            if let Some(w) = i.derives.get() {
                return Some(w.clone());
            }
            under.push(i.clone());
            let mut out = Needed::default();
            if let Some(Method::Derived { tags, .. }) = i.methods().first() {
                tags.iter().filter_map(|t| t.carries.as_ref()).for_each(|c| letters_in(t, c, &mut out, under));
            }
            under.pop();
            i.derives.get_or_init(|| sorted(out.set)).clone()
        }
    })
}

/// Adds to `out` what an implementation of `t` for `ty` needs of the variables in `ty`.
fn letters_in(t: &Arc<Trait>, ty: &Ty, out: &mut Needed, under: &mut Vec<Arc<ImplDef>>) {
    if !first(&mut out.met, t, ty) {
        return;
    }
    walked();
    crate::interp::eval::deep(|| match (ty, Con::of(ty)) {
        (Ty::Var(k), _) => out.set.push((*k, t.clone())),
        (Ty::Tuple(ts), _) if t.core.is_some() => ts.iter().for_each(|u| letters_in(t, u, out, under)),
        (Ty::Foreign(_, args), Some(c)) => carried(t, c, args, out, under),
        (Ty::Sum(s) | Ty::Rec(s), Some(c)) => carried(t, c, &s.args, out, under),
        _ => {}
    })
}

fn carried(t: &Arc<Trait>, con: Con, args: &[Ty], out: &mut Needed, under: &mut Vec<Arc<ImplDef>>) {
    for (k, s) in context_in(t, con, under).unwrap_or_default() {
        if let Some(u) = args.get(k as usize) {
            letters_in(&s, u, out, under);
        }
    }
}

/// Whether the source text under way writes an `impl` of `t` for the types `con` makes, read yet or not.
fn writes(t: &Trait, con: Con) -> bool {
    crate::parse::source::writes_impl(|tr, ty| heads(t, con, tr, ty), t.full_name(), con.full())
}

/// Whether `(impl (TR TY) ...)`, read here, is of `t` for the types `con` makes.
fn heads(t: &Trait, con: Con, tr: Sym, ty: Sym) -> bool {
    lookup(tr).is_ok_and(|u| u.is_some_and(|u| *u == *t)) && Ty::parse_sym(ty, Some(&mut Vec::new())).is_ok_and(|ty| Con::of(&ty) == Some(con))
}

/// Whether `ty` is `head` with its variables standing for the types `got` gives them.
pub(crate) fn matches(head: &Ty, ty: &Ty, got: &mut Vec<Option<Ty>>) -> bool {
    matches_in(head, ty, got, &mut Default::default())
}

/// `matches`, `seen` the pairs of large parts found to match.
fn matches_in(head: &Ty, ty: &Ty, got: &mut Vec<Option<Ty>>, seen: &mut rustc_hash::FxHashSet<(crate::types::KeptAt, crate::types::KeptAt)>) -> bool {
    crate::types::came_to();
    if let Ty::Var(k) = head {
        return match &got[*k as usize] {
            Some(u) => u == ty,
            None => {
                got[*k as usize] = Some(ty.clone());
                true
            }
        };
    }
    if !head.has_vars() {
        return head == ty;
    }
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| matches_in(head, ty, got, seen));
    }
    let at = head.kept_at().zip(ty.kept_at());
    if at.is_some_and(|at| seen.contains(&at)) {
        return true;
    }
    let mut all = |xs: &[Ty], ys: &[Ty]| xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| matches_in(x, y, got, seen));
    let is = match (head, ty) {
        (Ty::Fn(ps, r), Ty::Fn(qs, s)) => all(ps, qs) && all(std::slice::from_ref(r), std::slice::from_ref(s)),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => all(xs, ys),
        (Ty::Foreign(e, xs), Ty::Foreign(f, ys)) => e == f && all(xs, ys),
        (Ty::Sum(a), Ty::Sum(b)) | (Ty::Rec(a), Ty::Rec(b)) => a.same_def(b) && all(&a.args, &b.args),
        _ => false,
    };
    at.filter(|_| is).map(|at| seen.insert(at));
    is
}

/// Whether the heads `a` and `b` of two implementations have an instance in common.
fn overlaps(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Foreign(e, _), Ty::Foreign(f, _)) if e != f => false,
        (Ty::Foreign(..), Ty::Sum(_) | Ty::Rec(_)) | (Ty::Sum(_) | Ty::Rec(_), Ty::Foreign(..)) => false,
        _ => crate::sema::solve::unifiable(a, b),
    }
}

/// The type of an implementation for a type like `t`: `num`, `(opt a)`, `[a]`, `a?`.
fn pattern(t: &Ty) -> String {
    let letters = |n: usize| {
        let mut names = crate::types::Letters::default();
        (0..n as u32).map(|i| names.of(i).to_string()).collect::<Vec<_>>().join(" ")
    };
    match t {
        t if let Some((n, args)) = super::notation::of(t) => n.instance((0..args.len() as u32).map(Ty::Var).collect()).map_or_else(|_| t.to_string(), |t| t.to_string()),
        Ty::Foreign(e, ts) if !ts.is_empty() => format!("({} {})", e.shown(), letters(ts.len())),
        Ty::Sum(s) | Ty::Rec(s) if s.args.is_empty() => super::sums::shown_alias(s.def),
        Ty::Sum(s) | Ty::Rec(s) => format!("({} {})", super::sums::shown_alias(s.def), letters(s.args.len())),
        t => t.to_string(),
    }
}

/// The method of full name `f`.
pub fn method(f: Full) -> Option<crate::host::builtins::BuiltinRef> {
    crate::parse::names::with(|s| s.methods.get(&f).cloned())
}

/// The trait the written name `w` names where this parse sees it.
pub fn lookup(w: Sym) -> Result<Option<Arc<Trait>>, String> {
    crate::parse::names::with(|s| s.resolve_type(w, true).map(|f| f.and_then(|f| s.traits.get(&f).cloned())))
}

/// The items of the traits and implementations the module `m` defines, in the order read; the
/// implementations `@derive` makes are written by the alias.
pub fn items_of(m: &str) -> Vec<String> {
    let mut all: Vec<(u64, String)> = crate::parse::names::with(|s| {
        let traits = s.traits.values().filter(|t| t.module == m).map(|t| (t.seq, t.decl()));
        traits.chain(s.impls.iter().filter(|i| i.module == m && !i.derived).map(|i| (i.seq, without_rust(&shown(i.item.as_str()))))).collect()
    });
    all.sort();
    all.into_iter().map(|(_, i)| i).collect()
}

/// The item `item` without its attributes `@rust PATH` and `@rust NAME`, which only the registry
/// and the Rust backend read.
fn without_rust(item: &str) -> String {
    let mut out = String::with_capacity(item.len());
    let mut rest = item;
    while let Some(at) = rest.find("@rust ") {
        out += &rest[..at];
        let path = rest[at + "@rust ".len()..].trim_start();
        let mut depth = 0;
        let end = path.find(|c: char| {
            match c {
                '<' => depth += 1,
                '>' => depth -= 1,
                _ => return depth == 0 && !(c.is_ascii_alphanumeric() || c == '_' || c == ':'),
            }
            false
        });
        rest = path[end.unwrap_or(path.len())..].trim_start();
    }
    out + rest
}

fn next_seq() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Reads the item `(trait ...)` of the module of the parse under way: the trait, its methods as
/// functions of the module; in a source the language or the host registers (`registered`), the
/// trait made before its declarations were read (`registered_trait`).
pub(crate) fn trait_item(item: &str, toks: Option<&[Token<'_>]>, defs: &crate::sema::defs::Defs, registered: bool) -> Result<(), CheckError> {
    let toks = match toks {
        Some(t) => std::borrow::Cow::Borrowed(t),
        None => std::borrow::Cow::Owned(crate::parse::lexer::lex(item)?),
    };
    let crate::parse::reader::TraitDecl { attrs, rust, name, params, methods, name_at, attr_at } = crate::parse::reader::trait_item(&toks, item)?;
    let rusts = rust.iter().map(|_| (Sym::RUST, attr_at.as_ref())).chain(methods.iter().filter(|m| m.rust.is_some()).map(|m| (Sym::RUST, Some(&m.name_at))));
    if !registered && let Some((a, at)) = attrs.into_iter().map(|a| (a, attr_at.as_ref())).chain(rusts).next() {
        return Err(CheckError::about(at, format!("trait {name}: @{a} is written only in the sources the language and the host register")));
    }
    let own = crate::parse::names::own();
    let name_at = Some(&name_at);
    if !crate::parse::names::is_part(&name) {
        return Err(CheckError::about(name_at, format!("a trait is defined in its own module: write (trait ({} a) ...)", crate::parse::names::split(&name).1)));
    }
    let param = param_of(&name, own, &params).map_err(|e| e.at(name_at))?;
    let full = Full::new(own, name);
    if crate::parse::names::with(|s| s.aliases.contains_key(&full)) {
        return Err(CheckError::about(name_at, format!("{name} is defined in module {own} as a type and as a trait")));
    }
    let known = registered.then(|| registered_trait(full).cloned()).flatten();
    let sigs = match known {
        Some(_) => Vec::new(),
        None => method_sigs(&name, own, param, &methods, item, &|sym, prefix| crate::parse::names::with(|s| s.declares(own, Sym::of(sym), prefix)))?,
    };
    if let Some(had) = crate::parse::names::with(|s| s.traits.get(&full).cloned()) {
        return match changed(&had, known.as_ref(), &sigs) {
            None => Ok(()),
            Some(what) => Err(format!("trait {name} is defined again in module {own}, and differently: {what}").into()),
        };
    }
    for m in &methods {
        let mf = Full::new(own, m.name);
        let taken = crate::parse::names::with(|s| s.has(own, mf.name));
        if taken {
            let kind = match () {
                _ if super::sums::ctor_of(mf).is_some() => "a tag".to_string(),
                _ if defs.get_full(mf).is_some() => "a def".to_string(),
                _ if let Some(b) = method(mf) => format!("a method of {}", b.sig.wheres.first().map_or("", |(_, t)| t.name.as_str())),
                _ if crate::interp::vars::defined_at(mf).is_some() => "a variable".to_string(),
                _ => "a function".to_string(),
            };
            return Err(CheckError::about(Some(&m.name_at), format!("{} is defined in module {own} as a method of {name} and as {kind}", m.name)));
        }
    }
    let tr = match known {
        Some(t) => t,
        None => made(name, own, param, sigs, item, None, None),
    };
    crate::parse::names::parsed_mut(|p| p.space.add_trait(own, tr));
    Ok(())
}

/// What a definition again of the trait `had` changes, `known` the trait a registered source made and else
/// `sigs` the signatures of its methods; `None` where it is the same.
fn changed(had: &Arc<Trait>, known: Option<&Arc<Trait>>, sigs: &[Sig]) -> Option<String> {
    if let Some(k) = known {
        return (!Arc::ptr_eq(k, had)).then(|| "its declaration differs".to_string());
    }
    if had.core.is_some() || had.rust.is_some() {
        return Some("it has no attributes".into());
    }
    let names: Vec<Sym> = sigs.iter().map(|s| s.name).collect();
    let before: Vec<Sym> = had.methods.iter().map(|b| b.sig.name).collect();
    let shown = |n: &Sym| crate::parse::lexer::written_name(n).to_string();
    if let Some(n) = names.iter().find(|n| !before.contains(n)) {
        return Some(format!("it adds the method {}", shown(n)));
    }
    if let Some(n) = before.iter().find(|n| !names.contains(n)) {
        return Some(format!("it has no method {}", shown(n)));
    }
    if names != before {
        return Some("its methods are in another order".into());
    }
    sigs.iter().zip(&had.methods).find_map(|(s, b)| {
        let s = Sig { wheres: b.sig.wheres.clone(), doc: b.sig.doc.clone(), ..s.clone() };
        (s != b.sig).then(|| format!("the method {} is {s}, not {}", shown(&s.name), b.sig))
    })
}

/// The parameter of the trait `name` of the module `module` whose head writes the parameters
/// `params`.
fn param_of(name: &str, module: Sym, params: &[Sym]) -> Result<Sym, CheckError> {
    let param = match params {
        [p] if crate::parse::names::is_part(p) => *p,
        _ => return Err(format!("{name}: a trait has one parameter, a name without a module, as in ({name} a); found ({name} {})", params.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" ")).into()),
    };
    if crate::types::Elem::of(module, Sym::of(name)).is_some() {
        return Err(format!("trait {name} has the name of a type of module {module}").into());
    }
    Ok(param)
}

/// The signatures of the methods `methods` of the trait `name` of the module `module`, whose
/// item is `item`; a method its module declares an operator, as `declared(sym, prefix)` tells, is
/// that operator (`num.==`).
fn method_sigs(name: &str, module: Sym, param: Sym, methods: &[crate::parse::reader::MethodDecl], item: &str, declared: &dyn Fn(&str, bool) -> bool) -> Result<Vec<Sig>, CheckError> {
    let mut built = Vec::new();
    for (i, m) in methods.iter().enumerate() {
        let sig = || -> Result<Sig, CheckError> {
            if methods[..i].iter().any(|n| n.name == m.name) {
                return Err(format!("{name} has two methods named {}", m.name).into());
            }
            if let Some(a) = m.attrs.iter().find(|a| **a != "pure") {
                return Err(format!("a method takes the attributes @prefix and @pure; found @{a}").into());
            }
            let written = crate::parse::lexer::written_name(&m.name);
            let op = crate::host::builtins::operator(&m.name, m.params.len(), module, |prefix| declared(written, prefix)).map_err(|e| format!("{}: {e}", m.name))?;
            let mut vars = vec![param];
            let mut params = Vec::new();
            // The type that first writes a name the trait's parameter is not, and where.
            let mut stray = None;
            for (k, (n, t, many)) in m.params.iter().enumerate() {
                let at = m.types_at.get(k);
                if *many {
                    return Err(CheckError::about(at, format!("{}: a method's parameter is written once, not {n}:{t}...", m.name)));
                }
                let ty = Ty::parse_sym_at(*t, Some(&mut vars), at).map_err(|e| e.map(|e| known_in(e, item)))?;
                if vars.len() > 1 && stray.is_none() {
                    stray = Some((*t, at));
                }
                params.push(Param { name: *n, ty, rep: Rep::One, tail: false, literal: None, closure: false, mutable: false, rust: None });
            }
            let result = match &m.result {
                Some(r) => Ty::parse_sym_at(*r, Some(&mut vars), m.result_at.as_ref()).map_err(|e| e.map(|e| known_in(e, item)))?,
                None => return Err(format!("{}: a method gives a value: write its type after {}", m.name, crate::parse::lexer::shown_head(&m.name, ["..."])).into()),
            };
            if let Some(c) = vars.get(1) {
                let (t, at) = stray.unwrap_or((m.result.unwrap_or(Sym::EMPTY), m.result_at.as_ref()));
                let at = at.and_then(|w| w.name_in(t.as_str(), c.as_str()));
                return Err(CheckError::about(at.as_ref(), format!("unknown type {c} in {}; known: {}", shown(item), crate::types::known_types())));
            }
            let last = if op.is_some() { None } else { params.pop() };
            Ok(Sig { name: m.name, module, params, last, result, pure: m.attrs.iter().any(|a| *a == "pure"), at: false, doc: format!("A method of {name}.").into(), wheres: Vec::new(), settles: Default::default(), names: Default::default(), op })
        };
        built.push(sig().map_err(|e| e.at(Some(&m.name_at)))?);
    }
    Ok(built)
}

/// The trait `name` of the module `module` with the methods `sigs`; `core` for the language's.
fn made(name: Sym, module: Sym, param: Sym, sigs: Vec<Sig>, item: &str, core: Option<Core>, rust: Option<RustTrait>) -> Arc<Trait> {
    let seq = next_seq();
    let light = Arc::new(Trait { name, module, param, methods: Vec::new(), item: crate::parse::source::written(item), seq, core, rust: rust.clone() });
    let methods: Vec<crate::host::builtins::BuiltinRef> = sigs
        .into_iter()
        .enumerate()
        .map(|(k, mut sig)| {
            sig.wheres = vec![(0, light.clone())];
            crate::host::builtins::made(crate::host::builtins::Maker::Method(k, seq), sig, || Impl::Method(k), true)
        })
        .collect();
    Arc::new(Trait { methods, name, module, param, item: light.item.clone(), seq, core, rust })
}

/// The traits the sources the language and the host register declare, made once, before their
/// `extern` declarations are read, which name them in `where`.
static REGISTERED: crate::host::registry::List<Arc<Trait>> = crate::host::registry::List::new();

/// Adds the traits the sources `new` declare.
pub(crate) fn read_registered(new: &[&'static crate::host::registry::Source]) -> Result<(), CheckError> {
    let mut out: Vec<Arc<Trait>> = Vec::new();
    for s in new {
        let (module, items) = (s.module, s.items()?);
        let before = out.len();
        for item in &items.traits {
            let read = |toks: &[Token<'static>], src: &'static str| -> Result<Arc<Trait>, CheckError> {
                let crate::parse::reader::TraitDecl { attrs, rust, name, params, methods, name_at, .. } = crate::parse::reader::trait_item_static(toks, src)?;
                let attr = |c: Core| crate::parse::reader::attr_at(toks, src, c.name());
                let item_text = crate::host::registry::one_line(src);
                if let Some(k) = out[before..].iter().position(|t: &Arc<Trait>| t.name == name) {
                    return Err(s.defined_at(&items.traits[k], name));
                }
                let param = param_of(&name, module, &params).map_err(|e| e.at(Some(&name_at)))?;
                let sigs = method_sigs(&name, module, param, &methods, &item_text, &|sym, prefix| items.declares(sym, prefix, item.line))?;
                let rust = match rust {
                    Some(path) => {
                        let mut names = Vec::new();
                        for m in &methods {
                            let here = |e: String| CheckError::about(Some(&m.name_at), e);
                            let n = match m.rust {
                                Some(n) if is_rust_name(&n) => n,
                                Some(n) => return Err(here(format!("trait {name}: {n} is no Rust name: write @rust NAME before the method"))),
                                None => match crate::host::registry::rust_ident(&m.name) {
                                    Ok(Some(n)) => Sym::of(&n),
                                    Ok(None) => return Err(here(format!("trait {name}: {} is no Rust name: write @rust NAME before the method", m.name))),
                                    Err(e) => return Err(here(format!("trait {name}: {e}: write @rust NAME before the method"))),
                                },
                            };
                            names.push(n);
                        }
                        Some(RustTrait { path, methods: names })
                    }
                    None if let Some(m) = methods.iter().find(|m| m.rust.is_some()) => {
                        return Err(CheckError::about(Some(&m.name_at), format!("trait {name}: {} has a Rust name, and the trait no @rust PATH", m.name)));
                    }
                    None => None,
                };
                let core = Core::of(&attrs, &name).map_err(|(a, e)| CheckError::about(crate::parse::reader::attr_at(toks, src, &a).as_ref(), e))?;
                if let Some(c) = core.filter(|c| !c.fits(&sigs)) {
                    return Err(CheckError::about(attr(c).as_ref(), format!("trait {name}: @{} is on a trait whose methods are (== x:a y:a), or (< x:a y:a) and (<= x:a y:a), giving a type carried as word, or (show x:a) giving one carried as str", c.name())));
                }
                let same = |t: &&Arc<Trait>| t.core.is_some() && t.core == core;
                if let Some(t) = registered().find(same).or_else(|| out.iter().find(same)) {
                    let c = core.expect("the role of both");
                    return Err(CheckError::about(attr(c).as_ref(), format!("@{} is declared on {} and on {name}: one trait has it", c.name(), t.name)));
                }
                Ok(made(name, module, param, sigs, &item_text.split_whitespace().collect::<Vec<_>>().join(" "), core, rust))
            };
            out.push(s.read_item(item, |toks, src| crate::types::declared::reading(module, None, || read(toks, src)))?);
        }
    }
    REGISTERED.add(out);
    Ok(())
}

fn is_rust_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// The traits the registered sources read declare.
pub(crate) fn registered() -> impl Iterator<Item = &'static Arc<Trait>> {
    REGISTERED.iter()
}

/// The trait of full name `full` a registered source read declares.
pub(crate) fn registered_trait(full: Full) -> Option<&'static Arc<Trait>> {
    registered().find(|t| t.full_name() == full)
}

/// The trait a `where` of a declaration read (`declared::reading`) names `w`: by its full name,
/// or by its name in the source's module or a module it imports.
pub(crate) fn registered_named(w: &str) -> Result<Option<Arc<Trait>>, String> {
    let mut seen: Vec<&Arc<Trait>> = match crate::parse::names::split_sym(Sym::of(w)) {
        Some((m, n)) => {
            let all = crate::types::declared::at(m, |o| registered_trait(Full::new(o, n)).is_some()).unwrap_or_default();
            registered().filter(|t| t.name == n && all.contains(&t.module)).collect()
        }
        None => registered().filter(|t| t.name == w && crate::types::declared::sees(t.module) == Some(true)).collect(),
    };
    if let Some(own) = crate::types::declared::own()
        && seen.iter().any(|t| t.module == own)
    {
        seen.retain(|t| t.module == own);
    }
    match seen[..] {
        [] => Ok(None),
        [t] => Ok(Some(t.clone())),
        _ => {
            seen.sort_by_cached_key(|t| crate::host::registry::installed().order(t.module));
            Err(crate::types::ambiguous_type(w, seen.iter().map(|t| t.full_name())))
        }
    }
}

/// The trait of the role `c`, where an installed source declares one, which is read at the start.
pub(crate) fn core(c: Core) -> Option<Arc<Trait>> {
    registered().find(|t| t.core == Some(c)).cloned()
}

/// The trait of the role `c`, else the error that `what` needs one.
pub(crate) fn core_for(c: Core, what: &(impl std::fmt::Display + ?Sized)) -> Result<Arc<Trait>, String> {
    core(c).ok_or_else(|| format!("{what}: no installed source declares a trait @{}", c.name()))
}

/// The message `e` of a type read in `item`, which an unknown type is said to be in.
pub(crate) fn known_in(e: String, item: &str) -> String {
    match e.split_once("; known:") {
        Some((a, b)) if e.starts_with("unknown type") => format!("{a} in {}; known:{b}", shown(item)),
        None if e.starts_with("unknown type") => format!("{e} in {}", shown(item)),
        _ => e,
    }
}

/// The item `(impl (TRAIT TYPE) ...)` up to the end of its head `(TRAIT TYPE)`, which
/// `reader::impl_head` reads.
pub(crate) fn impl_head_part(item: &str) -> &str {
    let (mut depth, mut at) = (0, 0);
    for line in item.split_inclusive('\n') {
        for (i, c) in crate::parse::lexer::code_part(line).bytes().enumerate() {
            match c {
                b'(' => depth += 1,
                b')' if depth == 2 => return &item[..=at + i],
                b')' => depth -= 1,
                _ => {}
            }
        }
        at += line.len();
    }
    item
}

/// The items inside the parentheses of `item` after its first `skip` items, as written.
pub(crate) fn inner_items(item: &str, skip: usize) -> Vec<&str> {
    let (mut out, mut depth, mut start, mut seen) = (Vec::new(), 0i32, 0, 0);
    let (mut in_str, mut esc, mut comment) = (false, false, false);
    for (i, c) in item.bytes().enumerate() {
        if comment {
            comment = c != b'\n';
            continue;
        }
        if in_str {
            match c {
                _ if esc => esc = false,
                b'\\' => esc = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'#' => comment = true,
            b'(' => {
                if depth == 1 {
                    start = i;
                }
                depth += 1;
            }
            b')' => {
                depth -= 1;
                match depth {
                    0 => break,
                    1 => {
                        seen += 1;
                        if seen > skip {
                            out.push(&item[start..=i]);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether white space follows a `(` in `item`; where none does, a sub-item's text starts with
/// `(extern` where its tokens do (`starts_extern`).
pub(crate) fn spaced(item: &str) -> bool {
    item.split('(').skip(1).any(|r| r.starts_with(|c: char| c.is_ascii_whitespace()))
}

/// `spaced` of the text the tokens `toks` are lexed from: a `(` whose next token does not start
/// right after it.
pub(crate) fn spaced_tokens(toks: &[Token<'_>]) -> bool {
    toks.iter().enumerate().any(|(i, t)| matches!(t.tok, Tok::Open) && toks.get(i + 1).is_none_or(|n| n.start != t.end))
}

/// Whether the tokens `toks` of a sub-item start `(extern`, as its text does where it is not
/// `spaced`.
pub(crate) fn starts_extern(toks: &[Token<'_>]) -> bool {
    matches!(toks.get(1).map(|t| &t.tok), Some(Tok::Name(n) | Tok::Path(n) | Tok::Sym(n, _)) if n.starts_with("extern"))
}

/// The tokens of the items `inner_items` finds in the item lexed as `toks`.
pub(crate) fn inner_tokens<'a, 's>(toks: &'a [Token<'s>], skip: usize) -> Vec<&'a [Token<'s>]> {
    inner_token_ranges(toks, skip).0.into_iter().map(|r| &toks[r]).collect()
}

/// A token of an item that is in none of its `inner_tokens`, by its place: between them, or
/// after the item's end.
#[derive(Clone, Copy)]
pub(crate) enum Stray {
    Between(usize),
    After(usize),
}

/// The places in `toks` of `inner_tokens`, and the first token after the skipped items that is in
/// none of them.
pub(crate) fn inner_token_ranges(toks: &[Token<'_>], skip: usize) -> (Vec<std::ops::Range<usize>>, Option<Stray>) {
    let (mut out, mut depth, mut start, mut seen) = (Vec::new(), 0i32, 0, 0);
    let mut stray = None;
    for (i, t) in toks.iter().enumerate() {
        match t.tok {
            Tok::Open => {
                if depth == 1 {
                    start = i;
                }
                depth += 1;
            }
            Tok::Close => {
                depth -= 1;
                match depth {
                    0 => {
                        stray = stray.or((i + 1 < toks.len()).then_some(Stray::After(i + 1)));
                        break;
                    }
                    1 => {
                        seen += 1;
                        if seen > skip {
                            out.push(start..i + 1);
                        }
                    }
                    _ => {}
                }
            }
            _ if depth == 1 && seen >= skip && stray.is_none() => stray = Some(Stray::Between(i)),
            _ => {}
        }
    }
    (out, stray)
}

/// An implementation read: it, and the definitions of its methods written as `def`, which the
/// program holds at their places, with what the source settles of each.
pub(crate) struct Read {
    pub(crate) imp: Arc<ImplDef>,
    pub(crate) defs: Vec<(Arc<crate::sema::defs::Def>, Owner)>,
}

/// Reads the item `(impl ...)` of the module of the parse under way, its `def` methods to be
/// held from the place `slot` of the program; `registered` where the source may write
/// `extern` methods; the names of the functions its methods use are added to `used`. One a later
/// text of its module defines again takes the place of the earlier one, and its methods the places
/// of theirs; one its own text defines again is an error at the item written last (`names::read_at`).
pub(crate) fn impl_item(item: &str, toks: Option<&[Token<'_>]>, defs: &crate::sema::defs::Defs, slot: usize, registered: bool, used: &mut Vec<Sym>) -> Result<Read, CheckError> {
    // What `install` read of an item of a registered source: its head and parts as read here.
    let installed = toks.filter(|_| registered).and_then(|t| crate::host::registry::impl_read(t, item));
    let lexed;
    let toks = match toks {
        Some(t) => t,
        None => {
            lexed = crate::parse::lexer::lex(item)?;
            &lexed[..]
        }
    };
    let (attrs, tname, head_text) = match installed {
        Some((r, _)) => (r.attrs.clone(), r.tr, r.head),
        None => crate::parse::reader::impl_head(toks, item)?,
    };
    let own = crate::parse::names::own();
    // Where the head writes the trait (0) and the type (1), found again for an error.
    let place = |k: usize| {
        let head = impl_head_part(item);
        let toks = crate::parse::lexer::lex(head).ok()?;
        let t = toks.get(crate::parse::reader::after_attrs(&toks, 2) + 1 + k)?;
        Some(crate::parse::source::written(&head[t.start as usize..t.end as usize]))
    };
    let tr = match lookup(tname).map_err(|e| CheckError::about(place(0).as_ref(), e))? {
        Some(t) => t,
        None => {
            let known: Vec<String> = crate::parse::names::with(|s| s.traits.values().map(|t| t.name.to_string()).collect());
            return Err(CheckError::about(place(0).as_ref(), crate::sema::warn::unknown(format!("unknown trait {tname}"), &tname, known.iter().map(String::as_str))));
        }
    };
    let mut letters = Vec::new();
    let head = Ty::parse_sym_at(head_text, Some(&mut letters), place(1).as_ref()).map_err(|e| e.map(|e| known_in(e, item)))?;
    let shown_text = std::cell::OnceCell::new();
    let shown = || shown_text.get_or_init(|| format!("(impl ({} {head_text}))", tr.shown())).as_str();
    let marked = match &attrs[..] {
        [] => false,
        [a] if *a == "structural" => true,
        [a] => return Err(format!("{}: unknown attribute @{a}; known: @structural", shown()).into()),
        _ => return Err(format!("{}: an impl takes one attribute, @structural", shown()).into()),
    };
    if marked && !matches!(tr.core, Some(Core::Eq | Core::Show)) {
        return Err(format!("{}: @structural marks an implementation of a trait @equality or @display, which a run may compare or write by the values' carrier", shown()).into());
    }
    let bad = || format!("the type of an impl is a type with distinct names as its parameters, as in (opt a); found {head_text}");
    let distinct = |ts: &[Ty]| ts.len() == letters.len() && ts.iter().enumerate().all(|(i, t)| *t == Ty::Var(i as u32));
    let module = match &head {
        Ty::Foreign(e, ts) if distinct(ts) => e.ty().module,
        Ty::Sum(s) | Ty::Rec(s) if distinct(&s.args) => s.def.module,
        _ => return Err(CheckError::about(place(1).as_ref(), bad())),
    };
    if own != tr.module && own != module {
        return Err(CheckError::about(place(1).as_ref(), format!("{} is written in module {own}; an impl is written in the module of {} ({}) or of {head_text} ({module})", shown(), tr.shown(), tr.module)));
    }
    let at = crate::parse::names::with(|s| s.at);
    let again = match crate::parse::names::with(|s| s.impls.of(&tr, &head).find(|i| overlaps(&i.head, &head)).cloned()) {
        Some(o) if o.module == own && o.head == head && !o.derived => {
            if o.at.0 == at.0 {
                // The items of a text are read by what they use, so this may be the one written first.
                let this = crate::parse::source::written(item);
                let (first, second, later) = if o.at < at { (o.item.clone(), this, at) } else { (this, o.item.clone(), o.at) };
                crate::parse::names::read_at(later);
                let first = first.position().map_or_else(String::new, |p| p.to_string());
                let e = format!("{} is already defined at {first}: a source text implements a trait for a type once", shown());
                return Err(CheckError::about(Some(&second), e));
            }
            if o.marked != marked {
                return Err(format!("{} is defined again in module {own}, and differently: it is {}@structural", shown(), if marked { "" } else { "not " }).into());
            }
            Some(o)
        }
        Some(o) if o.derived => return Err(format!("{} {} is made by @derive and written again: one impl for a type", tr.shown(), pattern(&head)).into()),
        Some(o) => return Err(format!("{} {} is implemented in {} and in {own}: one impl for a type", tr.shown(), pattern(&head), o.module).into()),
        None => None,
    };
    let seq = again.as_ref().map_or_else(next_seq, |o| o.seq);
    let put = |imp: &Arc<ImplDef>| {
        crate::parse::names::parsed_mut(|p| match &again {
            Some(o) => p.space.replace_impl(o, imp.clone()),
            None => p.space.add_impl(imp.clone()),
        })
    };
    let names: Vec<&str> = tr.methods.iter().map(|b| b.name.as_str()).collect();
    let mut written: Vec<Option<WrittenMethod<'_, '_>>> = vec![None; tr.methods.len()];
    let expected = || format!("expected (def (METHOD PARAM ...) BODY) in {}", shown());
    let ranges;
    let parts = match installed {
        Some((r, _)) => &r.parts,
        None => {
            let stray;
            (ranges, stray) = inner_token_ranges(toks, 1);
            if let Some(Stray::Between(i) | Stray::After(i)) = stray {
                let found = crate::parse::lexer::show_tok(Some(&toks[i].tok));
                let e = match stray {
                    Some(Stray::Between(_)) => format!("{}, found {found}", expected()),
                    _ => format!("unexpected {found} after the pipeline"),
                };
                return Err(CheckError::about(Some(&crate::parse::source::written(&item[toks[i].start as usize..toks[i].end as usize])), e));
            }
            &ranges
        }
    };
    let text = |j: usize| &item[toks[parts[j].start].start as usize..toks[parts[j].end - 1].end as usize];
    let spaced = match installed {
        Some((r, _)) => r.spaced,
        None => spaced_tokens(toks),
    };
    let is_extern = |j: usize, stoks: &[Token<'_>]| match spaced {
        true => text(j).starts_with("(extern"),
        false => starts_extern(stoks),
    };
    let mut read = installed.map(|(r, _)| r.externs.iter());
    for (j, p) in parts.iter().enumerate() {
        let stoks = &toks[p.clone()];
        let found = || CheckError::about(Some(&crate::parse::source::written(text(j))), format!("{}, found {}", expected(), crate::parse::source::shown(text(j))));
        let (method, prefix) = match stoks.get(1).map(|t| &t.tok) {
            Some(Tok::Name(k)) if *k == "def" || *k == "extern" => {
                let i = crate::parse::reader::after_attrs(stoks, 2);
                let prefix = stoks[2..i].windows(2).any(|w| matches!(w[0].tok, Tok::At) && matches!(&w[1].tok, Tok::Name(a) if *a == "prefix"));
                match (stoks.get(i).map(|t| &t.tok), stoks.get(i + 1).map(|t| &t.tok)) {
                    (Some(Tok::Open), Some(Tok::Name(n))) => (*n, false),
                    (Some(Tok::Open), Some(Tok::Sym(n, _))) => (*n, prefix),
                    _ => return Err(found()),
                }
            }
            _ => return Err(found()),
        };
        let is = |n: &str| match prefix {
            true => n.strip_suffix(crate::parse::lexer::PREFIX_MARK) == Some(method),
            false => n == method,
        };
        let name = || match prefix {
            true => format!("@prefix {method}"),
            false => method.to_string(),
        };
        let Some(k) = names.iter().position(|n| is(n)) else {
            let name = name();
            let names: Vec<_> = names.iter().map(|n| crate::parse::lexer::shown_name(n)).collect();
            return Err(CheckError::about(Some(&crate::parse::source::written(method)), format!("{name} is no method of {}; its methods: {}", tr.shown(), names.join(" "))));
        };
        if written[k].is_some() {
            return Err(CheckError::about(Some(&crate::parse::source::written(method)), format!("{} writes {} twice", shown(), name())));
        }
        let e = match is_extern(j, stoks) {
            true => read.as_mut().and_then(Iterator::next),
            false => None,
        };
        written[k] = Some((j, stoks, e));
    }
    let waits = installed.filter(|_| crate::parse::source::prelude_names_read().is_none() && !crate::host::registry::is_checking());
    if let Some(lazy) = waits.and_then(|i| lazy_methods(i, &written, head_text, own)) {
        let imp = Arc::new(ImplDef { tr, module: own, head, letters, methods: OnceLock::new(), lazy: Some(SyncArc::new(lazy)), item: crate::parse::source::written(item), at, seq, context: WhereCell::default(), derives: OnceLock::new(), derived: false, from: None, marked, structural: OnceLock::new(), _count: crate::interp::live::Counted::new(crate::interp::live::Kind::ImplDef) });
        LAZY.lock().unwrap_or_else(|e| e.into_inner()).push(imp.clone());
        put(&imp);
        return Ok(Read { imp, defs: Vec::new() });
    }
    let mut methods = Vec::with_capacity(names.len());
    let (mut out, mut fresh) = (Vec::new(), 0);
    for (k, (b, sub)) in tr.methods.iter().zip(written).enumerate() {
        let Some((j, stoks, _)) = sub else {
            let head = crate::parse::lexer::shown_head(&b.name, b.sig.params.iter().chain(&b.sig.last).map(|p| p.name.as_str()));
            let name = crate::parse::lexer::written_name(&b.name);
            return Err(format!("{} has no {name}: write (def {head} ...)", shown()).into());
        };
        if is_extern(j, stoks) {
            if !registered {
                return Err(CheckError::about(Some(&crate::parse::source::written(text(j))), crate::parse::lexer::NO_EXTERN));
            }
            methods.push(extern_method(|| text(j), stoks, item, &b.sig, &head, &letters, &tr, head_text, &own, (seq, k))?);
            continue;
        }
        let sig = instance(&b.sig, &head);
        if marked {
            return Err(format!("{}: @structural marks an implementation whose method is an extern", shown()).into());
        }
        let (d, vars) = crate::sema::defs::method_definition(text(j), defs, &sig, shown(), used)?;
        let body = d.pipe.clone();
        let what = format!("def {} in {}", crate::parse::lexer::shown_head(&d.name, d.params.iter().map(|p| p.name.as_str()).chain(d.last.as_deref())), shown());
        let earlier = again.as_ref().and_then(|o| earlier_method(o, k));
        let place = match earlier.as_ref().and_then(|(e, _)| e.slot) {
            Some(i) => i,
            None => {
                fresh += 1;
                slot + fresh - 1
            }
        };
        let def = Arc::new(crate::sema::defs::Def { method: true, ..crate::sema::defs::Def::of(&d, Arc::new(body), Some(place)) });
        if sig.pure && !crate::sema::check::pure_body(&def.body, &[]) {
            return Err(CheckError::about(def.at.as_ref(), format!("{}: {} is @pure in {}, and its body is not pure", shown(), b.name, tr.shown())));
        }
        let before = earlier.map(|(e, was)| (kept_wheres(&e, &was, &vars), crate::sema::defs::sig_of(&e), def.sig.clone(), e.at.clone()));
        out.push((def.clone(), Owner { what, wheres: def.wheres.clone(), obs: d.obs, before, at: def.at.clone() }));
        methods.push(Method::Def { def, vars, cell: Default::default() });
    }
    let imp = Arc::new(ImplDef { tr, module: own, head, letters, methods: OnceLock::from(methods), lazy: None, item: crate::parse::source::written(item), at, seq, context: WhereCell::default(), derives: OnceLock::new(), derived: false, from: None, marked, structural: OnceLock::new(), _count: crate::interp::live::Counted::new(crate::interp::live::Kind::ImplDef) });
    put(&imp);
    Ok(Read { imp, defs: out })
}

/// The method `k` of `o`, an implementation defined again, where it is a `def`: it and the letters its type variables stand for.
#[cold]
fn earlier_method(o: &ImplDef, k: usize) -> Option<(Arc<crate::sema::defs::Def>, Vec<u32>)> {
    match &o.methods()[k] {
        Method::Def { def, vars, .. } => Some((def.clone(), vars.clone())),
        _ => None,
    }
}

/// The constraints of `e`, a method whose type variables stand for the letters `was`, on the type
/// variables of the method defined again in its place, which stand for `vars`.
#[cold]
fn kept_wheres(e: &crate::sema::defs::Def, was: &[u32], vars: &[u32]) -> WhereCell {
    let mine = |k: u32| vars.iter().position(|v| *v == was[k as usize]).map(|j| j as u32);
    let wheres = WhereCell::default();
    wheres.set(sorted(e.wheres.get().into_iter().filter_map(|(k, t)| Some((mine(k)?, t))).collect()));
    wheres
}

/// A method an `impl` item writes: the place of its part, its tokens and, for an `extern` one
/// `install` read, that.
type WrittenMethod<'a, 's> = (usize, &'a [Token<'s>], Option<&'a crate::parse::reader::ExternHead>);

/// The methods of an `impl` item of a registered source to be read when first asked for, where
/// each is an `extern` that `install` read, its tokens and text the installed source's: for each
/// method of the trait (`written`, all of them) the place of its part and of its `extern`.
fn lazy_methods(installed: (&'static crate::host::registry::ImplRead, &'static str), written: &[Option<WrittenMethod<'_, '_>>], head_text: Sym, own: Sym) -> Option<Lazy> {
    let (read, item) = installed;
    let (toks, externs) = (&read.toks[..], &read.externs[..]);
    let at = |e: &crate::parse::reader::ExternHead| externs.iter().position(|x| std::ptr::eq(x, e));
    let picks = written.iter().map(|w| w.as_ref().and_then(|(j, _, e)| Some((*j, at((*e)?)?)))).collect::<Option<Vec<_>>>()?;
    // Reading an `extern` method reads no implementation; without them the space shares none, so
    // the next `add_impl` copies none.
    let space = crate::parse::names::with(|s| {
        let mut space = s.clone();
        space.impls = Default::default();
        space
    });
    Some(Lazy { item, toks, externs, picks, head_text, own, space, failed: OnceLock::new() })
}

/// The signature `s` of a method of a trait for the type `head`.
fn instance(s: &Sig, head: &Ty) -> Sig {
    let on = |t: &Ty| super::sums::subst(t, std::slice::from_ref(head));
    let param = |p: &Param| Param { name: p.name, ty: on(&p.ty), rep: p.rep, tail: p.tail, literal: p.literal, closure: p.closure, mutable: p.mutable, rust: p.rust };
    Sig { name: s.name, module: s.module, params: s.params.iter().map(param).collect(), last: s.last.as_ref().map(param), result: on(&s.result), pure: s.pure, at: s.at, doc: s.doc.clone(), wheres: Vec::new(), settles: s.settles.clone(), names: Default::default(), op: s.op }
}

/// The name of the method `name` of the implementation of `tr` for the type written `head`.
fn method_name(tr: &Trait, head: Sym, name: Sym) -> Sym {
    Sym::of_fmt(format_args!("({} {head}).{}", tr.name, name.as_str()))
}

/// The `extern` method whose text `sub` gives, lexed `toks` from `src`, of the implementation of
/// `tr` for `head_ty`, written `head`, whose signature is to be `trait_sig` for it, its letters
/// `letters`; an error is about its text where about no finer part.
#[allow(clippy::too_many_arguments)]
fn extern_method<'s>(sub: impl Fn() -> &'s str, toks: &[Token<'_>], src: &str, trait_sig: &Sig, head_ty: &Ty, letters: &[Sym], tr: &Trait, head: Sym, own: &str, at: (u64, usize)) -> Result<Method, CheckError> {
    let read = || {
        let got = extern_sig(&sub, toks, src, trait_sig, head_ty, letters, tr, head, own)?;
        let full = got.full_name();
        let imp = crate::host::builtins::implementation(full).ok_or_else(|| format!("{}: no implementation", got.full()))?;
        crate::host::registry::check_rust(&got, full, &imp)?;
        Ok(Method::Extern { sig: registered_sig(got, full.name, at), imp })
    };
    read().map_err(|e: CheckError| e.at(Some(&crate::parse::source::written(sub()))))
}

/// The signature of an `extern` method (`extern_method`).
#[allow(clippy::too_many_arguments)]
fn extern_sig<'s>(sub: impl Fn() -> &'s str, toks: &[Token<'_>], src: &str, trait_sig: &Sig, head_ty: &Ty, letters: &[Sym], tr: &Trait, head: Sym, own: &str) -> Result<Sig, CheckError> {
    use crate::parse::reader::ExternPart;
    let e = &crate::parse::reader::extern_item(toks, src)?;
    let about = |part: ExternPart, m: String| CheckError::about(crate::host::builtins::extern_place(toks, src, e, part).as_ref(), m);
    if let Some(a) = e.attrs.iter().find(|a| **a != "pure") {
        return Err(about(ExternPart::Attr(*a), format!("{}: the extern of a method takes the attributes @prefix, @pure and @rust; found @{a}", e.name)));
    }
    let text = e.literals.iter().any(|(_, l)| *l == OfLiteral::Text);
    if !e.tails.is_empty() || !e.closures.is_empty() || !e.muts.is_empty() || !e.rusts.is_empty() || text {
        let a = if !e.tails.is_empty() { "@tail" } else if !e.closures.is_empty() { "@closure" } else if !e.muts.is_empty() { "@mut" } else if text { "@literal" } else { "@rust" };
        return Err(about(ExternPart::Attr(Sym::of(&a[1..])), format!("{}: {a}: the parameters of a method take no attributes but @signed and @nonzero", e.name)));
    }
    let mut vars: Vec<Sym> = letters.to_vec();
    let mut params = Vec::new();
    for (i, (n, t, many)) in e.params.iter().enumerate() {
        let literal = e.literals.iter().find(|(k, _)| *k == i).map(|(_, l)| *l);
        let p = Param { name: *n, ty: Ty::parse_sym(*t, Some(&mut vars)).map_err(|m| about(ExternPart::Type(i), m))?, rep: if *many { Rep::Many } else { Rep::One }, tail: false, literal, closure: false, mutable: false, rust: None };
        // A literal has the type it is written with, which tells the implementation only there.
        if let Some(l) = literal
            && let Some(q) = trait_sig.param(i).filter(|q| q.ty != Ty::Var(0))
        {
            return Err(about(ExternPart::Param(i), format!("{}: @{} {n}: trait {} writes {} for this parameter, and a literal tells the implementation only where it writes {}", e.name, l.name(), tr.name, q.ty, tr.param)));
        }
        crate::host::builtins::literal_fits(&e.name, &p, trait_sig.op).map_err(|m| about(ExternPart::Param(i), m))?;
        params.push(p);
    }
    let result = match &e.result {
        Some(r) => Ty::parse_sym(*r, Some(&mut vars)).map_err(|m| about(ExternPart::Result, m))?,
        None => Ty::Nothing,
    };
    let last = if trait_sig.last.is_none() { None } else { params.pop() };
    let mut wheres = Vec::new();
    for (v, ts) in &e.wheres {
        let Some(k) = vars.iter().position(|c| c == v) else { return Err(about(ExternPart::Where(*v), format!("{v} in where is no type variable of {}", crate::parse::source::shown(sub())))) };
        for t in ts {
            let at = |m: String| about(ExternPart::Where(*t), m);
            let t = lookup(*t).map_err(at)?.ok_or_else(|| at(format!("unknown trait {t}")))?;
            wheres.push((k as u32, t));
        }
    }
    let got = Sig { name: method_name(tr, head, e.name), module: Sym::of(own), params, last, result, pure: e.attrs.iter().any(|a| *a == "pure"), at: false, doc: crate::types::no_doc(), wheres: sorted(wheres), settles: Default::default(), names: crate::types::VarNames::of(&vars), op: trait_sig.op };
    if !got.same_shape_on(trait_sig, std::slice::from_ref(head_ty)) {
        return Err(format!("{}: the method {} of ({} {head}) is declared {}", shown(sub()), e.name, tr.name, instance(trait_sig, head_ty)).into());
    }
    if trait_sig.pure && !got.pure {
        return Err(format!("(impl ({} {head})): {} is @pure in {}, and its extern is not", tr.name, e.name, tr.name).into());
    }
    Ok(got)
}

/// The declarations `registered_sig` keeps, by the place of their implementation (`ImplDef::seq`)
/// and of their method, so that the order is the order read whenever a lazy one is read.
static SIGS: std::sync::Mutex<Vec<((u64, usize), &'static Sig)>> = std::sync::Mutex::new(Vec::new());

static SIGS_NAMED: std::sync::LazyLock<std::sync::Mutex<crate::hash::FastMap<Sym, Vec<&'static Sig>>>> = std::sync::LazyLock::new(Default::default);

/// The declaration `s`, named `name`, of a method `extern` in a registered source, for the rest
/// of the process: the code registered for it takes one so; the same source read again gives the
/// same. One of a library `check` reads is not listed.
fn registered_sig(s: Sig, name: Sym, at: (u64, usize)) -> &'static Sig {
    if crate::host::registry::is_checking() {
        return Box::leak(Box::new(s));
    }
    let mut named = SIGS_NAMED.lock().unwrap_or_else(|e| e.into_inner());
    let same = named.entry(name).or_default();
    if let Some(&k) = same.iter().find(|k| k.module == s.module && **k == &s) {
        return k;
    }
    let k = Box::leak(Box::new(s));
    same.push(k);
    let mut sigs = SIGS.lock().unwrap_or_else(|e| e.into_inner());
    let i = sigs.partition_point(|(a, _)| *a < at);
    sigs.insert(i, (at, k));
    k
}

/// The declarations `registered_sig` keeps, every implementation's methods read first; of those
/// that do not fit their trait, the trait's (`ImplDef::methods`).
fn sigs() -> std::sync::MutexGuard<'static, Vec<((u64, usize), &'static Sig)>> {
    let _ = read_all();
    SIGS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The declarations of the `extern` methods of the trait named `name` the sources read, by
/// their full names.
pub(crate) fn extern_methods_of(name: &str) -> Vec<&'static Sig> {
    let head = format!("({name} ");
    sigs().iter().map(|(_, k)| *k).filter(|k| k.name.starts_with(&head)).collect()
}

/// The declarations of the methods `extern` of the implementations the source of `module` writes,
/// in the order read.
pub(crate) fn method_sigs_of(module: Sym) -> Vec<&'static Sig> {
    sigs().iter().map(|(_, k)| *k).filter(|k| k.module == module).collect()
}

/// The declaration of the method `extern` of full name `full` a source read.
pub(crate) fn method_sig(full: Full) -> Option<&'static Sig> {
    sigs().iter().map(|(_, k)| *k).find(|k| k.full_name() == full)
}

/// The implementation of the trait the alias item `alias` names `w` after `@derive`, for its
/// type `head` (its letters `letters`) of the tags `tags` (carrying the alias itself where it refers
/// to itself): by the tag, then by the implementations for the types they carry.
pub(crate) fn derive(w: Sym, alias: &str, head: &Ty, letters: &[Sym], tags: &[DerivedTag], from: &Written) -> Result<Arc<ImplDef>, CheckError> {
    let tr = match lookup(w)? {
        Some(t) => t,
        None => {
            let known: Vec<String> = crate::parse::names::with(|s| s.traits.values().map(|t| t.name.to_string()).collect());
            return Err(crate::sema::warn::unknown(format!("unknown trait {w}"), &w, known.iter().map(String::as_str)).into());
        }
    };
    if tr.core.is_none() {
        let mut roles: Vec<String> = crate::parse::names::with(|s| s.traits.values().filter(|t| t.core.is_some()).map(|t| t.name.to_string()).collect());
        roles.sort();
        roles.dedup();
        let takes = match roles.split_last() {
            None => "no trait: no installed source declares one of a role".to_string(),
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        };
        return Err(format!("@derive takes {takes}; found {w}: write (impl ({w} {alias}) ...)").into());
    }
    let written = |t: &DerivedTag| if tr.core == Some(Core::Show) { t.clone() } else { DerivedTag { fields: Arc::default(), ..t.clone() } };
    let tags: Arc<[DerivedTag]> = tags.iter().map(written).collect();
    let imp = Arc::new(ImplDef {
        tr: tr.clone(),
        module: crate::parse::names::own(),
        head: head.clone(),
        letters: letters.to_vec(),
        methods: OnceLock::from(tr.methods.iter().map(|_| Method::Derived { tags: tags.clone(), recipes: OnceLock::new() }).collect::<Vec<_>>()),
        lazy: None,
        item: format!("(impl ({} {alias}))", tr.shown()).as_str().into(),
        at: crate::parse::names::with(|s| s.at),
        seq: next_seq(),
        context: WhereCell::default(),
        derives: OnceLock::new(),
        derived: true,
        from: Some(from.clone()),
        marked: false,
        structural: OnceLock::new(),
        _count: crate::interp::live::Counted::new(crate::interp::live::Kind::ImplDef),
    });
    crate::parse::names::parsed_mut(|p| p.space.add_impl(imp.clone()));
    Ok(imp)
}
