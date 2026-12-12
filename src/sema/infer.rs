//! The types of a pipeline while it is checked (`flow`): the variables of the inference and
//! what they are bound to, the junctions where a value is fed to a function and the definitions
//! chosen there (`docs/archive/core-design.md` 16), the instantiation of a signature with type variables
//! at each call, and the generalization of a `def`'s inferred types. Elaboration records the
//! uses of a parameter whose position fixes a type (`ParamUse`), which the check starts from.

use super::ast::{Cell, Joint, RoleCall};

use super::elab::Elab;
use super::select::Pick;
use crate::sym::{Full, Name, Sym};
use crate::types::{Sig, Ty};
use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

/// A parameter of the function whose body is read, and the type the uses read so far give it.
#[derive(Clone, PartialEq)]
pub(crate) struct ParamUse {
    pub(crate) name: crate::sym::Sym,
    pub(crate) ty: Option<Ty>,
    pub(crate) annotated: bool,
    pub(crate) uses: usize,
    /// Used as a function where its type is not written: a step, or called with arguments.
    pub(crate) function: bool,
}

impl ParamUse {
    /// The type the check of the body starts from: the one written, or the function type a use
    /// as a function fixes; a value's comes from the check of its uses.
    pub(crate) fn seed(&self) -> Option<Ty> {
        self.ty.clone().filter(|t| self.annotated || matches!(t, Ty::Fn(..)))
    }

    /// Whether neither the head nor a use read so far gives it a type: its uses as a value
    /// leave that to the check, which may find a function type.
    pub(crate) fn untyped(&self) -> bool {
        self.ty.as_ref().is_none_or(|t| *t == super::elab::some_value())
    }
}

impl<'a> Elab<'a> {
    pub(crate) fn param(&self, n: crate::sym::Sym) -> Option<usize> {
        self.params.iter().position(|p| p.name == n)
    }

    /// Records a use of `n` as `ty` where `n` is a parameter; an error where an earlier use
    /// gave it another kind of argument.
    pub(crate) fn use_param(&mut self, n: crate::sym::Sym, ty: Ty) -> Result<(), String> {
        let Some(i) = self.param(n) else { return Ok(()) };
        let p = &mut self.params[i];
        p.uses += 1;
        match &p.ty {
            Some(t) if *t == ty || matches!(t, Ty::Fn(..)) && t.fits(&ty) => Ok(()),
            Some(t) if t.is_argument() && ty.is_argument() => Ok(()),
            Some(t) if p.annotated && matches!(t, Ty::Fn(..)) => Err(format!("parameter {n}:{t} is used where {ty} is wanted")),
            Some(t) => Err(format!("parameter {n} is used as {t} and as {ty}")),
            None => {
                p.ty = Some(ty);
                Ok(())
            }
        }
    }

    /// Records `n` written as a step: one with a type must fit a pipeline; one without gets
    /// its type from the check of the body.
    pub(crate) fn step_param(&mut self, n: crate::sym::Sym) -> Result<(), String> {
        match self.param(n).filter(|i| !self.params[*i].untyped()).and_then(|i| self.params[i].ty.clone()) {
            Some(Ty::Fn(..)) => {
                self.count_param(n);
                Ok(())
            }
            Some(t) => Err(format!("parameter {n} is used as {t} and as a function")),
            None => {
                self.count_param(n);
                self.called_param(n);
                Ok(())
            }
        }
    }

    /// Records `n`, a parameter without a type, used as a function.
    pub(crate) fn called_param(&mut self, n: crate::sym::Sym) {
        if let Some(i) = self.param(n) {
            self.params[i].function = true;
        }
    }

    /// Counts a use of the parameter `n` whose type the check of the body gives.
    pub(crate) fn count_param(&mut self, n: crate::sym::Sym) {
        if let Some(i) = self.param(n) {
            self.params[i].uses += 1;
        }
    }
}

/// A change `Infer` can take back: a variable bound, or a need of an implementation recorded.
#[derive(Clone, Copy)]
enum Undo {
    Bound(u32),
    Wanted,
}

/// What a call needs of the implementations: of a trait for one type, the constraints of a
/// `def` for the types its variables stand for, or those of the function of the group checked
/// at that place.
#[derive(Clone)]
pub(crate) enum Need {
    Trait(std::sync::Arc<crate::types::traits::Trait>),
    /// `==` or `!=`: `eq` for its one type.
    Compare,
    Def(crate::types::traits::WhereCell),
    Own(usize),
}

/// A need of the call whose dictionaries `cell` holds, of the function `who`, in the body
/// `body` of the group checked.
#[derive(Clone)]
pub(crate) struct Wanted {
    pub(crate) need: Need,
    pub(crate) args: Vec<Ty>,
    pub(crate) cell: Cell,
    pub(crate) who: Who,
    pub(crate) body: usize,
}

/// What a need is of, as its errors write it: a text, or a call written with an operator.
#[derive(Clone)]
pub(crate) enum Who {
    Text(std::rc::Rc<str>),
    /// A function by its full name, written as the parse writes it when an error needs it.
    Named(Full),
    Expr(super::ast::Pipe),
}

impl std::fmt::Display for Who {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Who::Text(t) => f.write_str(t),
            Who::Named(n) => f.write_str(&crate::parse::names::shown(n.module, n.name)),
            Who::Expr(p) => f.write_str(&super::ast::show_expr(p, 0)),
        }
    }
}

/// A function of the group whose bodies are checked together, which a call of it inside them
/// calls with the types it has there, not generalized.
pub(crate) struct Own {
    pub(crate) full: Full,
    pub(crate) params: Vec<Ty>,
    pub(crate) last: Ty,
    pub(crate) result: Ty,
}

/// What a site is, which says how a value goes there (`docs/archive/core-design.md` 16): a step that
/// lacks its last parameter or reads the value it is given (`Filled`, by a `@junction`), a last
/// parameter written (`Written`), the last parameter of an `@inline` call, which its body put in
/// place reads (`Inline`), a step that gives no value (`NoResult`, by a `@junction`, the value
/// it was given passing on), a function written alone where a function is taken or a position of
/// a tuple a variable bound before takes (`AsIs`), an argument, an operand or the value a
/// variable of known type is bound to (`Value`), what a step
/// where a function is taken gives or a `def`'s body (`Result`); the last four and `Inline` by a
/// `@convert` where the type is not the one taken. An argument for a function parameter that
/// lacks no parameter (`Evaluated`) is the function taken where it gives one, else goes as a
/// `Result`. An expression read as a step (`Expression`) is handed its value by a `@junction`
/// alone: its calls that read it convert it each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Filled,
    Expression,
    Written,
    Inline,
    NoResult,
    AsIs,
    Value,
    Result,
    Evaluated,
}

/// What the next site checked is, as `Infer::site` says it: its kind, what it is named in
/// errors, and the variables of the signature of the function called there.
pub(crate) struct Next<'a> {
    kind: Kind,
    what: What<'a>,
    generic: std::ops::Range<u32>,
    /// The function type an `Evaluated` argument is for.
    whole: Option<Ty>,
}

/// Which way a junction's step is read: a value fed to a function's last parameter (`Last`), a
/// result or an argument made the value a parameter takes (`Arg`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rule {
    Last,
    Arg,
}

/// Where the junction and the `@convert` a site is decided with are written.
#[derive(Clone)]
pub(crate) enum At {
    Feed(Cell),
    Wrap(Cell, usize),
    /// The `@convert` of the result of the `def` at that place in the group checked, `Infer::out`.
    Out(usize),
    Nowhere,
}

impl At {
    /// The cell and the position of the argument whose `@convert` is written here.
    fn arg(&self) -> Option<(&Cell, usize)> {
        match self {
            At::Feed(c) => Some((c, 0)),
            At::Wrap(c, i) => Some((c, *i)),
            At::Out(_) | At::Nowhere => None,
        }
    }

    /// The position of the argument, or of the tuple, written here.
    pub(crate) fn position(&self) -> usize {
        self.arg().map_or(0, |(_, i)| i)
    }

    /// Writes whether the argument is evaluated once and gives the function taken.
    pub(crate) fn evaluated(&self, b: bool) {
        if let Some((c, i)) = self.arg() {
            c.set_evaluated(i, b);
        }
    }
}

/// Why a junction is an error: none fits, the value is of a type with a default (`X?`) where
/// its place takes what it holds, or the one that fits is not one its place takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    NoRule,
    Default,
    /// The value is the function value of a call with no previous step's output to fill it.
    NoPrevious,
    Feed,
}

/// What a place takes: any junction and `@convert`; the value as it is or through a `@convert`,
/// by no junction or one that applies the step to it (`Whole`); or that without a `@convert`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Allow {
    Any,
    Whole,
    AsIs,
}

impl Allow {
    fn takes(self, j: Option<&Joint>) -> bool {
        match (self, j) {
            (_, None) | (Allow::Any, _) => true,
            (Allow::Whole, Some(j)) => j.junction.is_none() || j.applies,
            (Allow::AsIs, Some(j)) => (j.junction.is_none() || j.applies) && j.convert.is_none(),
        }
    }
}

/// The message of a junction that is an error, made where it is decided from the value and
/// the parameter; `None` where its failure is no error.
type Why<'a> = Box<dyn Fn(&Infer<'a>, Fault, &Ty, &Ty) -> Option<String> + 'a>;

/// What unpacking a tuple does with a position: takes its type for a new variable, binds a
/// variable that holds a type already again to it, or binds a variable of a type written to
/// it.
pub(crate) enum Take {
    New(Ty),
    Again(Name, Ty),
    Typed(Name, Ty),
}

/// `(a, b) = of`, the value `of` of type `ty` unpacked into the variables `slots`, each of
/// `takes` done on its position.
pub(crate) struct TupleUse<'a> {
    pub(crate) ty: Ty,
    pub(crate) takes: Vec<(usize, Take)>,
    pub(crate) slots: &'a [super::ast::Slot],
    pub(crate) written: &'a super::ast::Written,
    pub(crate) of: &'a super::ast::Pipe,
}

impl TupleUse<'_> {
    /// The names as written, `(a, b)`, the name at `typed` with the type written.
    fn shown(&self, typed: Option<(usize, &Ty)>) -> String {
        let names: Vec<String> = self
            .slots
            .iter()
            .enumerate()
            .map(|(i, x)| match (x, typed) {
                (super::ast::Slot::Local(n, _), Some((k, t))) if k == i => format!("{}:{t}", n.written()),
                (super::ast::Slot::Local(n, _), _) => super::ast::typed_name(&n.written(), super::ast::written_at(self.written, i)),
                _ => "_".into(),
            })
            .collect();
        format!("({})", names.join(", "))
    }

    /// The value read as a tuple, as written.
    fn of_shown(&self) -> String {
        match super::ast::is_given(self.of) {
            true => "the previous step's output".into(),
            false => super::ast::show_tuple_taken(self.of),
        }
    }
}

/// A junction waiting for a variable its choice depends on: the value `g` fed to a step taking
/// `p` and giving `r`, and `gives`, the variable the step's type was given meanwhile.
struct Junction<'a> {
    kind: Kind,
    g: Ty,
    p: Ty,
    r: Ty,
    gives: Ty,
    at: At,
    allow: Allow,
    reads: Option<Ty>,
    /// The variables it waits on: it is tried again once one of them is bound.
    on: Vec<u32>,
    why: Why<'a>,
    what: What<'a>,
    generic: std::ops::Range<u32>,
    whole: Option<Ty>,
    /// The body it is in, by its place in the group (`Infer::body`).
    body: usize,
    /// The `@inline` calls whose bodies put in place it is in (`Infer::expanding`).
    inside: Vec<Expanding<'a>>,
    /// The innermost of them, by `Infer::expansions`, 0 for none.
    from: usize,
    /// For an expression, the sites of its calls that read its value, fed once the type it is
    /// handed is decided.
    readers: std::cell::RefCell<Vec<Junction<'a>>>,
    /// When it was last made to wait (`Classes::clock`): the marks of then are its own.
    since: u64,
    /// The place is declared a type variable of the signature called: it takes the value as it is.
    equal: bool,
    /// The variables its choice reads, whether it waits on each, and the class root it was
    /// marked at.
    read: Vec<(u32, bool, u32)>,
    /// A variable of `read` was bound other than to a variable it does not read, so it is tried
    /// again whenever one it waits on is bound.
    dirty: bool,
}

/// A reading the check picks once the type `on` is known (`ast::Choice`, or whether a call of a
/// function of the group gives a value): `decide` gives the reading where `on` tells it, `run`
/// checks that reading; where no type tells it by the end of the group's bodies, `default` is
/// taken. It is checked where it was met: the body's parameters, local variables and `@inline`
/// calls are those of then.
struct Pending<'a> {
    on: Ty,
    /// The variables of `on` not bound when `decide` last gave none: it is asked again once one
    /// of them is bound.
    vars: Vec<u32>,
    decide: Decide,
    run: Run<'a>,
    default: Fallback,
    base: usize,
    span: usize,
    locals: Locals,
    inside: Vec<Expanding<'a>>,
    /// The body it is in, by its place in the group (`Infer::body`).
    body: usize,
    reader: u64,
}

pub(crate) type Decide = fn(&Infer<'_>, &Ty) -> Option<usize>;
pub(crate) type Fallback = fn(&Infer<'_>, &Ty) -> Left;

/// The reading taken where no type tells it: how many parameters a function has (`First`) is
/// settled before the readings that rest on the types of values (`Last`), and those before what is
/// an error where nothing else tells it (`Untold`).
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Left {
    First(usize),
    Last(usize),
    Untold(usize),
}
type Run<'a> = Box<dyn FnOnce(&mut Infer<'a>, usize) -> Result<(), String> + 'a>;

enum Outcome {
    Wait,
    Fail,
    /// What the step gives, what the junction fills its step with, and the junction and the
    /// `@convert` chosen.
    Fed(Ty, Ty, Option<std::sync::Arc<Joint>>),
    /// The argument gives the function taken.
    Whole,
    Error(String),
}

/// What the variables of the signature of a call are: types, or the variables of the function at
/// a place of the group checked.
enum Called {
    Types(Ty),
    Own(usize),
}

/// The types of one check: the variables of the inference, the junctions that wait, the
/// parameters of the function whose body it is, and the local variables bound so far.
pub(crate) struct Infer<'a> {
    vars: Vec<Option<Ty>>,
    /// For each variable `wake` found bound to another, a variable bound to one further along
    /// the same chain, the walks moving it on (`far`).
    renames: Vec<std::cell::Cell<u32>>,
    /// The variables that stand for those of signatures (`instance`), in ranges in order.
    declared: Vec<std::ops::Range<u32>>,
    trail: Vec<Undo>,
    /// The junctions that wait, by a number in the order they are tried in.
    waiting: std::collections::BTreeMap<u64, Junction<'a>>,
    next_waiting: u64,
    /// The variables the junctions of `waiting` read, by class.
    classes: Classes,
    /// The junctions `settle` is to try, woken by the bindings `wake` scanned (`Classes`).
    woken: std::collections::BTreeSet<u64>,
    /// The length of `trail` whose bindings have woken their junctions.
    scanned: usize,
    /// The length of `trail` at the last `settle`: nothing new is bound while it is the same.
    settled: usize,
    /// The length of `trail` when `settle` last started: the junctions it puts back hold their
    /// types written out with the bindings then, so no rollback goes below it.
    settling: usize,
    /// The parameters of the functions checked together, and where those of the body under
    /// check start: its `Slot::Param(i)` is `params[base + i]`.
    pub(crate) params: Vec<Ty>,
    pub(crate) names: Vec<crate::sym::Name>,
    pub(crate) base: usize,
    pub(crate) span: usize,
    /// The local variables that hold a value a step gives, and its type, the latest last.
    pub(crate) locals: Locals,
    /// Those of the bodies of the group checked before.
    earlier: Vec<Locals>,
    /// The variables, by body, first bound, in the text, in a waiting reading, whose later
    /// bindings may be checked before it: the `reader` that reading is checked under.
    first_in: crate::hash::FastMap<(usize, Name), u64>,
    /// The waiting reading under check, 0 for none; the steps after a call in it are part of it.
    pub(crate) reader: u64,
    /// The local variables, by body, that are function variables.
    pub(crate) fns: rustc_hash::FxHashSet<(usize, Name)>,
    pub(crate) own: Vec<Own>,
    /// What each body of `own` whose result its calls do not know gives, and that result.
    pub(crate) bodies: Vec<(Ty, Ty)>,
    /// The module whose top-level statements are checked, where they are not the program's.
    pub(crate) module: Option<Sym>,
    /// The `@convert` of the result of each `def` checked (`At::Out`).
    pub(crate) out: Vec<Option<std::sync::Arc<RoleCall>>>,
    /// The nodes whose types the run reads, and their types.
    pub(crate) checked: Vec<(super::ast::TyCell, Ty, usize)>,
    /// For the core (`sema::core`), in debug builds: each call and what the variables of its
    /// signature are; each site (`ast::Told::roles`) and those of the `@junction` and `@convert`
    /// chosen there; and those of the ones chosen last.
    calls: Vec<(super::ast::Cell, Called, usize)>,
    sites: Vec<(super::ast::Cell, usize, [Option<Ty>; 2], usize)>,
    chosen: [Option<Ty>; 2],
    /// The cells fed by a `@junction` chosen while the type its step gives was not known.
    early: Vec<super::ast::Cell>,
    chosen_early: bool,
    /// Whether the check records the type of each node (`nodes`): the checks of a program's
    /// steps and of definitions, not the ones the reader makes on the way.
    pub(crate) record: bool,
    /// The cell of each node checked, what it gives and the body it is in (`body`).
    pub(crate) nodes: Vec<(super::ast::Cell, Ty, usize)>,
    /// The junctions of the values local variables are bound to again while the type they hold
    /// (`Junction::p`) is unknown: each is decided once that is known, by the binding before and
    /// the uses. They are numbered as `waiting` is.
    rebinds: std::collections::BTreeMap<u64, Junction<'a>>,
    /// The rebinds that wait on each variable, by number; some no longer do.
    rebind_watch: Vec<Vec<u64>>,
    /// The rebinds a variable they wait on was bound for.
    rebind_woken: std::collections::BTreeSet<u64>,
    /// What the definition of a global variable without a type gives (`flow::defined_type`).
    pub(crate) defined: Option<Ty>,
    /// The variables that stand for the function values of calls the previous step's output
    /// would fill where there is none (the start of a program), and the functions' names.
    unfilled: crate::hash::FastMap<u32, String>,
    /// The `@inline` calls whose bodies put in place are being checked, outermost first.
    pub(crate) expanding: Vec<Expanding<'a>>,
    /// The number of `@inline` calls whose bodies were put in place, and the one of each of
    /// `expanding`.
    expansions: usize,
    expanding_at: Vec<usize>,
    /// The readings waiting for a type (`Pending`), by a number in the order they were met.
    pending: std::collections::BTreeMap<u64, Pending<'a>>,
    next_pending: u64,
    /// The readings of `pending` that wait on each variable, by number; some no longer do.
    pending_watch: Vec<Vec<u64>>,
    /// The readings not asked since they were met or a variable they wait on was bound.
    pending_woken: std::collections::BTreeSet<u64>,
    /// The body under check, by its place in the group.
    pub(crate) body: usize,
    /// The body the junction that failed last is in.
    pub(crate) failed: Option<usize>,
    /// What the calls checked need of the implementations.
    pub(crate) wanted: Vec<Wanted>,
    /// Those told only where none of `wanted` is an error.
    wanted_last: Vec<Wanted>,
    /// The call written with an operator whose `@inline` body is under check, as written,
    /// which errors in that body name, outside the operators its body calls.
    pub(crate) infix: Option<(&'a super::ast::Pipe, &'a str)>,
    /// The `@inline` operators whose bodies are under check inside `infix`, outermost first:
    /// the key of each one's `Operands` and the place of its parameters in `params`.
    pub(crate) operators: Vec<(Option<u32>, usize)>,
    /// What the next junction decided is (`site`).
    next: Option<Next<'a>>,
    /// The expressions under check, innermost last: the variable of the value each is given,
    /// and the sites of the calls in it that read that value (`docs/archive/core-design.md` 16-T).
    exprs: Vec<(u32, Vec<Junction<'a>>)>,
    /// The next step checked is a function written alone where a function is taken.
    bare: bool,
    /// The calls that read the value of the expression whose junction is made next.
    readers: Vec<Junction<'a>>,
}

impl<'a> Infer<'a> {
    pub(crate) fn none() -> Infer<'a> {
        Infer {
            vars: Vec::new(), renames: Vec::new(), declared: Vec::new(), trail: Vec::new(), waiting: Default::default(), next_waiting: 0,
            classes: Classes::default(),
            woken: Default::default(), scanned: 0, settled: 0, settling: 0,
            params: Vec::new(), names: Vec::new(), base: 0, span: 0,
            locals: Locals::default(), fns: Default::default(), own: Vec::new(), bodies: Vec::new(), module: None, out: Vec::new(), checked: Vec::new(), calls: Vec::new(), sites: Vec::new(), chosen: [None, None], early: Vec::new(), chosen_early: false, record: false, nodes: Vec::new(),
            rebinds: Default::default(), rebind_watch: Vec::new(), rebind_woken: Default::default(), defined: None, unfilled: Default::default(), expanding: Vec::new(),
            expansions: 0, expanding_at: Vec::new(), pending: Default::default(), next_pending: 0,
            pending_watch: Vec::new(), pending_woken: Default::default(), body: 0, failed: None,
            wanted: Vec::new(), wanted_last: Vec::new(), infix: None, operators: Vec::new(), next: None, exprs: Vec::new(),
            bare: false, readers: Vec::new(), earlier: Vec::new(), first_in: Default::default(), reader: 0,
        }
    }

    /// Room for `n` variables, so that a check of a body grows its tables once.
    pub(crate) fn reserve(&mut self, n: usize) {
        self.vars.reserve(n);
        self.trail.reserve(n);
    }

    pub(crate) fn fresh(&mut self) -> Ty {
        self.vars.push(None);
        Ty::Var(self.vars.len() as u32 - 1)
    }

    /// `t` with the variable it is bound to written out, at the top only.
    pub(crate) fn resolve(&self, t: &Ty) -> Ty {
        self.top(t).clone()
    }

    fn top<'t>(&'t self, mut t: &'t Ty) -> &'t Ty {
        while let Ty::Var(k) = t {
            match &self.vars[*k as usize] {
                Some(Ty::Var(w)) if jumps(&self.renames, *w) => t = self.far(*w),
                Some(u) => t = u,
                None => break,
            }
        }
        t
    }

    /// The last variable reached from `w`, one `wake` found bound to another, by such bindings.
    fn far(&self, w: u32) -> &Ty {
        self.vars[far(&self.vars, &self.renames, w) as usize].as_ref().expect("a variable bound to another")
    }

    /// `t` with every variable bound written out.
    pub(crate) fn zonk(&self, t: &Ty) -> Ty {
        zonk_in(&self.vars, &self.renames, t, &mut ())
    }

    /// `zonk`, each variable bound written out once into `memo` for the later calls; valid
    /// while no variable is bound or unbound.
    pub(crate) fn zonk_memo(&self, t: &Ty, memo: &mut crate::hash::FastMap<u32, Ty>) -> Ty {
        zonk_in(&self.vars, &self.renames, t, memo)
    }

    /// Whether `t` holds no variable bound: `zonk` gives it as it is.
    fn written_out(&self, t: &Ty) -> bool {
        match t {
            Ty::Var(k) => self.vars[*k as usize].is_none(),
            _ if !t.has_vars() => true,
            _ if crate::interp::eval::stack_low() => crate::interp::eval::on_new_stack(|| self.written_out(t)),
            Ty::Returned(t) => self.written_out(t),
            Ty::Fn(a, b) => self.written_out(a) && self.written_out(b),
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.iter().all(|t| self.written_out(t)),
            Ty::Sum(s) | Ty::Rec(s) => s.parts().all(|t| self.written_out(t)),
            _ => true,
        }
    }

    /// Whether the variable `k`, not bound, is in `t`.
    fn occurs(&self, k: u32, t: &Ty) -> bool {
        match t {
            Ty::Var(_) => match self.top(t) {
                Ty::Var(j) => *j == k,
                u => self.occurs(k, u),
            },
            _ if !t.has_vars() => false,
            _ if crate::interp::eval::stack_low() => crate::interp::eval::on_new_stack(|| self.occurs(k, t)),
            Ty::Returned(t) => self.occurs(k, t),
            Ty::Fn(a, b) => self.occurs(k, a) || self.occurs(k, b),
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.iter().any(|t| self.occurs(k, t)),
            Ty::Sum(s) | Ty::Rec(s) => s.parts().any(|t| self.occurs(k, t)),
            _ => false,
        }
    }

    fn bind(&mut self, k: u32, t: Ty) -> bool {
        if matches!(t, Ty::Nothing) || self.occurs(k, &t) || t.has_free_rec() {
            return false;
        }
        self.vars[k as usize] = Some(self.zonk(&t));
        self.trail.push(Undo::Bound(k));
        true
    }

    /// Makes `out`, what a step gives, the type `t`, also where that is no value.
    pub(crate) fn unify_step(&mut self, out: &Ty, t: &Ty) -> bool {
        if let (Ty::Var(k), Ty::Nothing) = (self.resolve(out), self.resolve(t)) {
            self.vars[k as usize] = Some(Ty::Nothing);
            self.trail.push(Undo::Bound(k));
            return true;
        }
        self.unify(out, t)
    }

    /// Makes `a` and `b` the same type; false where they cannot be, some variables maybe bound.
    pub(crate) fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let (ra, rb) = (self.resolve(a), self.resolve(b));
        if let (Ty::Var(x), Ty::Var(y)) = (&ra, &rb)
            && x == y
        {
            return true;
        }
        if let Ty::Var(x) = ra {
            return self.bind(x, rb);
        }
        if let Ty::Var(y) = rb {
            return self.bind(y, ra);
        }
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.unify(a, b));
        }
        match (&ra, &rb) {
            (Ty::Returned(x), Ty::Returned(y)) => self.unify(x, y),
            (Ty::Fn(a, b), Ty::Fn(c, d)) => self.unify(a, c) && self.unify(b, d),
            (Ty::Tuple(xs), Ty::Tuple(ys)) => xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| self.unify(x, y)),
            (Ty::Foreign(e, xs), Ty::Foreign(f, ys)) => e == f && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| self.unify(x, y)),
            (Ty::Sum(a), Ty::Sum(b)) | (Ty::Rec(a), Ty::Rec(b)) => a.same_def(b) && a.args.iter().zip(b.args.iter()).all(|(x, y)| self.unify(x, y)),
            (x, y) => x == y,
        }
    }

    pub(crate) fn snapshot(&self) -> usize {
        self.trail.len()
    }

    pub(crate) fn rollback(&mut self, at: usize) {
        debug_assert!(at >= self.settling, "a rollback past the bindings a settle wrote out");
        debug_assert!(at >= self.scanned, "a rollback past the bindings the classes have joined");
        while self.trail.len() > at {
            match self.trail.pop().unwrap() {
                Undo::Bound(k) => self.vars[k as usize] = None,
                Undo::Wanted => {
                    self.wanted.pop();
                }
            }
        }
    }

    /// `f`, its bindings taken back where it gives false.
    fn attempt(&mut self, f: impl FnOnce(&mut Infer<'a>) -> bool) -> bool {
        let at = self.snapshot();
        let ok = f(self);
        if !ok {
            self.rollback(at);
        }
        ok
    }

    /// Whether `a` and `b` are made one type; nothing bound where they are not.
    pub(crate) fn same_type(&mut self, a: &Ty, b: &Ty) -> bool {
        self.attempt(|cx| cx.unify(a, b))
    }

    /// Whether a value of type `g` goes where `p` is taken: the same type, or one a `@convert`
    /// makes it, which a place declared a type variable (`equal`) takes none by.
    pub(crate) fn fits(&mut self, g: &Ty, p: &Ty, equal: bool) -> bool {
        if self.same_type(g, p) {
            return true;
        }
        if equal {
            return false;
        }
        let roles = super::select::roles();
        match super::select::convert(&roles, &self.zonk(g), &self.zonk(p)) {
            Pick::One(c) => {
                let at = self.snapshot();
                let ok = self.converted(&c, g, p).is_some();
                if !ok {
                    self.rollback(at);
                }
                ok
            }
            _ => false,
        }
    }

    /// Makes `g` the type the `@convert` `c` takes and `p` the one it gives: how a run calls it
    /// there.
    fn converted(&mut self, c: &std::sync::Arc<super::defs::Def>, g: &Ty, p: &Ty) -> Option<std::sync::Arc<RoleCall>> {
        let r = c.role.as_ref()?;
        let inst = self.instance(&r.sig);
        let (from, to) = (inst.last().map(Cow::into_owned), inst.result().into_owned());
        let ok = from.is_some_and(|f| self.unify(&f, g)) && self.unify(&to, p);
        self.chosen[1] = self.types_of(&inst);
        ok.then(|| self.role_at(c, &inst))
    }

    /// How a run calls the role definition `d` at a call of the signature `inst`: with the
    /// dictionaries its constraints need there, where its calls need any.
    fn role_at(&mut self, d: &std::sync::Arc<super::defs::Def>, inst: &Inst) -> std::sync::Arc<RoleCall> {
        let r = d.role.as_ref().expect("a role definition");
        if !r.needs {
            return super::select::shared(d);
        }
        let role = super::select::made(d, Cell::new());
        let n = inst.sig.vars();
        let args = (0..n).map(|k| inst.ty(&Ty::Var(k)).into_owned()).collect();
        self.want(Need::Def(r.wheres.clone()), args, role.args.cell.clone(), Who::Named(d.full()));
        role
    }

    /// The way a value of type `s.g` goes to the site `s` (`Kind`), and what the step then
    /// gives. Where that depends on a variable not bound yet it waits, unless `forced`: at the
    /// end of a check, where an unknown type of the value is taken as the one the step takes,
    /// and an unknown type the step takes that is not its function's own as the value's
    /// (`docs/archive/core-design.md` 16-J).
    fn decide(&mut self, s: &Site<'a>, forced: bool) -> Outcome {
        match s.kind {
            Kind::AsIs => match self.same_type(&s.g, &s.p) {
                true => Outcome::Fed(s.r.clone(), s.p.clone(), None),
                false => Outcome::Fail,
            },
            Kind::Value | Kind::Written | Kind::Inline | Kind::Result => {
                self.convert_only(s, forced)
            }
            Kind::Evaluated => self.function_or_constant(s, forced),
            Kind::Filled | Kind::Expression => self.choose_junction(s, forced),
            Kind::NoResult => {
                let s = Site { r: self.fresh(), ..s.clone() };
                self.choose_junction(&s, forced)
            }
        }
    }

    /// The argument as the function taken where it gives a function, else its value as the result
    /// of a constant function, once the type of the value tells which.
    fn function_or_constant(&mut self, s: &Site<'a>, forced: bool) -> Outcome {
        let whole = s.whole.as_ref().expect("the function type taken");
        match self.resolve(&s.g) {
            Ty::Var(_) if !forced => Outcome::Wait,
            Ty::Fn(..) if self.fn_runs_as(&s.g, whole) => Outcome::Whole,
            Ty::Fn(..) => Outcome::Fail,
            _ => self.convert_only(s, forced),
        }
    }

    /// The value as it is, or made the type taken by a `@convert`, which none does for a place
    /// declared a type variable or a type of the same constructor.
    fn convert_only(&mut self, s: &Site<'a>, forced: bool) -> Outcome {
        if !forced && !s.equal && !matches!(s.p, Ty::Var(_)) && matches!(self.resolve(&s.g), Ty::Var(_)) {
            return Outcome::Wait;
        }
        if self.same_type(&s.g, &s.p) {
            return Outcome::Fed(s.r.clone(), s.p.clone(), None);
        }
        if s.equal || super::select::same_constructor(self.top(&s.g), self.top(&s.p)) {
            return Outcome::Fail;
        }
        let roles = super::select::roles();
        let open = !forced && self.unbound_in(&[&s.g, &s.p]);
        match super::select::convert(&roles, &self.zonk(&s.g), &self.zonk(&s.p)) {
            Pick::One(c) => {
                let at = self.snapshot();
                match self.converted(&c, &s.g, &s.p) {
                    Some(r) => Outcome::Fed(s.r.clone(), s.g.clone(), super::select::joint(None, Some(r))),
                    None => {
                        self.rollback(at);
                        Outcome::Fail
                    }
                }
            }
            Pick::Zero if open => Outcome::Wait,
            Pick::Zero => Outcome::Fail,
            Pick::Many(_) | Pick::Converts(..) if open => Outcome::Wait,
            Pick::Many(ns) | Pick::Converts(ns, ..) => Outcome::Error(converts_alike(&ns, &self.zonk(&s.g), &self.zonk(&s.p))),
        }
    }

    /// The `@junction` the value takes to the step (`select::junction`); none: an
    /// error. A step taking a type no other use has
    /// given yet waits for one; at the end of a check the definitions decide it, or it is an
    /// error (`docs/archive/core-design.md` 16-J).
    fn choose_junction(&mut self, s: &Site<'a>, forced: bool) -> Outcome {
        // An expression's parameter is the type the junction hands it.
        if s.kind != Kind::Expression && self.own_unknown(&s.p, &s.generic) {
            if !forced {
                return Outcome::Wait;
            }
        } else if let Ty::Var(_) = self.resolve(&s.g) {
            if !forced {
                return Outcome::Wait;
            }
            self.unify(&s.g, &s.p);
        }
        let roles = super::select::roles();
        let (g, p, r) = (self.zonk(&s.g), self.zonk(&s.p), self.zonk(&s.r));
        let open = !forced && (g.has_vars() || p.has_vars());
        match super::select::junction(&roles, &g, &p, &r, s.kind != Kind::Expression && !s.equal) {
            Pick::One(c) => {
                let at = self.snapshot();
                match self.joined(&c, s) {
                    Some((t, fills, j)) => Outcome::Fed(t, fills, j),
                    None => {
                        self.rollback(at);
                        Outcome::Fail
                    }
                }
            }
            Pick::Many(_) | Pick::Converts(..) if open => Outcome::Wait,
            Pick::Converts(ns, g, p) => Outcome::Error(converts_alike(&ns, &g, &p)),
            Pick::Many(ns) => {
                let names = ns.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(" and @junction ");
                let what = (s.what)();
                let e = format!("{what} gets {g} by @junction {names} alike");
                let e = format!("{e}: write the type it takes");
                Outcome::Error(e)
            }
            Pick::Zero if open => Outcome::Wait,
            Pick::Zero => Outcome::Fail,
        }
    }

    /// Whether `p` is a variable not bound yet that is no variable of the signature called
    /// (`generic`): a type the check gives from elsewhere.
    fn own_unknown(&self, p: &Ty, generic: &std::ops::Range<u32>) -> bool {
        matches!(self.resolve(p), Ty::Var(k) if !generic.contains(&k))
    }

    /// Whether `t` is a variable that stands for one of a signature.
    pub(crate) fn declared_var(&self, t: &Ty) -> bool {
        let Ty::Var(k) = t else { return false };
        let i = self.declared.partition_point(|r| r.end <= *k);
        self.declared.get(i).is_some_and(|r| r.contains(k))
    }

    /// Whether any of `ts` holds a variable not bound yet.
    fn unbound_in(&self, ts: &[&Ty]) -> bool {
        ts.iter().any(|t| self.zonk(t).has_vars())
    }

    /// The junction `c` made at the site `s`: the value its pattern's, the step's parameter
    /// what it fills (through its `@convert`), its result the step's; what it gives, what it
    /// fills the step with, and how a run calls them.
    fn joined(&mut self, c: &super::select::Chosen, s: &Site<'a>) -> Option<(Ty, Ty, Option<std::sync::Arc<Joint>>)> {
        let r = c.junction.role.as_ref()?;
        let open = self.tells() && self.zonk(&s.r).has_vars();
        let inst = self.instance(&r.sig);
        let flow = inst.last()?.into_owned();
        let (takes, gives) = match &*inst.ty(&r.sig.params.first()?.ty) {
            Ty::Fn(a, b) => ((**a).clone(), (**b).clone()),
            _ => return None,
        };
        let out = inst.result().into_owned();
        if !self.unify(&flow, &s.g) {
            return None;
        }
        let convert = match &c.convert {
            None => self.unify(&takes, &s.p).then_some(None),
            Some(k) => self.converted(k, &takes, &s.p).map(Some),
        };
        let convert = convert?;
        if !self.unify(&gives, &s.r) {
            return None;
        }
        let j = self.role_at(&c.junction, &inst);
        self.chosen[0] = self.types_of(&inst);
        self.chosen_early = open;
        Some((out, takes, super::select::joint(Some(j), convert)))
    }

    /// The junction of a value of type `g` fed to `p`, the function giving `r`, decided now or,
    /// while that depends on a variable, later (`settle`, `finish`), by the kind of the site
    /// `site` said last: what the step gives. The junction and `@convert` chosen are written at
    /// `at`; ones `allow` does not take, or none, are the error `why` gives. `reads`, where
    /// given, is made the type the call's arguments read: what the junction fills the step
    /// with, before a `@convert`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn junction(&mut self, rule: Rule, g: &Ty, p: &Ty, r: &Ty, at: At, allow: Allow, reads: Option<&Ty>, why: impl Fn(&Infer<'a>, Fault, &Ty, &Ty) -> Option<String> + 'a) -> Result<Ty, String> {
        self.settle_new()?;
        let j = self.made(rule, g, p, r, at, allow, reads, Box::new(why));
        if matches!(j.kind, Kind::Filled | Kind::Inline)
            && let Some((v, _)) = self.exprs.last()
            && matches!(self.resolve(&j.g), Ty::Var(k) if k == *v)
        {
            let r = j.r.clone();
            self.exprs.last_mut().expect("an expression").1.push(j);
            return Ok(r);
        }
        self.start(j)
    }

    #[allow(clippy::too_many_arguments)]
    fn made(&mut self, rule: Rule, g: &Ty, p: &Ty, r: &Ty, at: At, allow: Allow, reads: Option<&Ty>, why: Why<'a>) -> Junction<'a> {
        let kind = if rule == Rule::Last { Kind::Filled } else { Kind::Value };
        let named = || std::rc::Rc::new(String::new) as What<'a>;
        let next = self.next.take();
        let next =
            next.unwrap_or_else(|| Next { kind, what: named(), generic: 0..0, whole: None });
        let kind = if std::mem::take(&mut self.bare) { Kind::AsIs } else { next.kind };
        Junction {
            kind, g: g.clone(), p: p.clone(), r: r.clone(), gives: Ty::Nothing, at, allow,
            reads: reads.cloned(), on: Vec::new(), why, what: next.what,
            generic: next.generic, whole: next.whole, body: self.body, inside: self.expanding.clone(),
            from: self.expanding_at.last().copied().unwrap_or(0),
            readers: std::cell::RefCell::new(std::mem::take(&mut self.readers)),
            since: 0, equal: self.declared_var(p), read: Vec::new(), dirty: false,
        }
    }

    /// Decides the junction `j`, now or later; what the step gives.
    fn start(&mut self, j: Junction<'a>) -> Result<Ty, String> {
        match self.outcome(&j, false) {
            Outcome::Wait => {
                let gives = self.fresh();
                let n = self.next_waiting;
                self.next_waiting += 1;
                self.wait_for(n, Junction { gives: gives.clone(), ..j });
                Ok(gives)
            }
            o => self.taken(&j, o).map(|t| t.unwrap_or_else(|| j.r.clone())),
        }
    }

    /// Keeps the junction `j`, to be decided later, as number `n`.
    fn wait_for(&mut self, n: u64, mut j: Junction<'a>) {
        j.on = self.unknowns(&j.g, &j.p);
        // Later tries read `g`, `p`, `r` as stored, written out by a try that waits: until then it wakes as before.
        let raw = !(self.written_out(&j.g) && self.written_out(&j.p) && self.written_out(&j.r));
        self.enlist(n, &mut j, raw);
        self.waiting.insert(n, j);
    }

    fn outcome(&mut self, j: &Junction<'a>, forced: bool) -> Outcome {
        self.chosen = [None, None];
        let s = Site {
            kind: j.kind, g: j.g.clone(), p: j.p.clone(), r: j.r.clone(),
            generic: j.generic.clone(), what: j.what.clone(), whole: j.whole.clone(), equal: j.equal,
        };
        // A function without a result is no value, so it goes to no parameter of one.
        if matches!(self.resolve(&j.g), Ty::Fn(..)) && self.zonk(&j.g).no_result() {
            return Outcome::Fail;
        }
        if let Some(o) = self.expression_outcome(j, &s, forced) {
            return o;
        }
        self.decide(&s, forced)
    }

    /// What the error of the step at `j` adds where the type of the value is not why no junction
    /// hands it on: the step takes it, or there is no junction at all.
    fn no_junction(&mut self, j: &Junction<'a>) -> &'static str {
        if !matches!(j.kind, Kind::Filled | Kind::Expression | Kind::NoResult) || self.zonk(&j.g).no_result() {
            return "";
        }
        let at = self.snapshot();
        let none = !super::select::roles().iter().any(|d| d.role.as_ref().is_some_and(|r| r.role == super::defs::Role::Junction)) || self.fits(&j.g, &j.p, j.equal);
        self.rollback(at);
        if none { " (no @junction here hands it the value it reads)" } else { "" }
    }

    /// What the junction `j` decided as `o` gives, written where it is; `None` where it
    /// failed with no error.
    fn taken(&mut self, j: &Junction<'a>, o: Outcome) -> Result<Option<Ty>, String> {
        let fail = |cx: &mut Infer<'a>| {
            let f = cx.fault(j.kind, &j.g, &j.p);
            match (j.why)(cx, f, &j.g, &j.p) {
                Some(e) => Err(format!("{e}{}", if f == Fault::NoPrevious { "" } else { cx.no_junction(j) })),
                None => Ok(None),
            }
        };
        if j.whole.is_some() {
            j.at.evaluated(matches!(o, Outcome::Whole));
        }
        match o {
            Outcome::Wait => unreachable!("a junction decided"),
            Outcome::Whole => {
                if let At::Wrap(c, i) = &j.at {
                    c.set_wrap(*i, None);
                }
                Ok(Some(j.r.clone()))
            }
            Outcome::Fail => fail(self),
            Outcome::Error(e) => Err(e),
            Outcome::Fed(t, fills, joint) => {
                self.fed(joint, &j.at, j.allow, &j.g, &j.p, j.reads.as_ref(), &fills, &*j.why, &*j.what)?;
                Ok(Some(if j.kind == Kind::NoResult { j.g.clone() } else { t }))
            }
        }
    }

    /// Starts the check of an expression: the variable of the value it is given, which the
    /// calls in it that read it take as they are checked (`end_expression`).
    pub(crate) fn start_expression(&mut self) -> Ty {
        let v = self.fresh();
        let Ty::Var(k) = v else { unreachable!("a fresh variable") };
        self.exprs.push((k, Vec::new()));
        v
    }

    /// Ends the check of the expression `start_expression` started last, which gives `t` and
    /// is given a value of type `previous`: the type it takes is the one every call in it that
    /// reads that value takes as it is or through one `@convert`, which each is then fed; and
    /// the expression is a step taking it, fed by a junction at `at` (`why` its error). One
    /// with no such call reads no value.
    pub(crate) fn end_expression(
        &mut self, previous: &Ty, t: Result<Ty, String>, at: At, what: impl Fn() -> String + 'a,
        why: impl Fn(&Infer<'a>, Fault, &Ty, &Ty) -> Option<String> + 'a,
    ) -> Result<Ty, String> {
        let (k, reads) = self.exprs.pop().expect("an expression started");
        let t = t?;
        let p = Ty::Var(k);
        if reads.is_empty() {
            self.unify(&p, previous);
            return Ok(t);
        }
        self.readers = reads;
        self.site(Kind::Expression, None, what);
        self.junction(Rule::Last, previous, &p, &t, at, Allow::Any, None, why)
    }

    /// The way the value of type `j.g` goes to the expression `j`: its parameter made the type a
    /// junction hands it, then the calls in it that read that value fed it, each through a
    /// `@convert` where it takes another; `None` for no expression.
    fn expression_outcome(&mut self, j: &Junction<'a>, s: &Site<'a>, forced: bool) -> Option<Outcome> {
        if j.readers.borrow().is_empty() {
            return None;
        }
        let ps: Vec<Ty> = j.readers.borrow().iter().map(|r| r.p.clone()).collect();
        // It waits for the type of the value, and for one of the calls that read it where they
        // take any type yet.
        if !forced && (matches!(self.resolve(&j.g), Ty::Var(_)) || matches!(self.direct(&ps), Some(Ty::Var(_)))) {
            return Some(Outcome::Wait);
        }
        let at = self.snapshot();
        if let Err(e) = self.takes_one(&j.p, &j.readers.borrow(), &*j.what, &j.g, &j.r) {
            return Some(Outcome::Error(e));
        }
        let o = self.decide(s, forced);
        if matches!(o, Outcome::Wait) {
            self.rollback(at);
        }
        if !matches!(o, Outcome::Fed(..)) {
            return Some(o);
        }
        let reads = std::mem::take(&mut *j.readers.borrow_mut());
        let chosen = std::mem::take(&mut self.chosen);
        for (r, rp) in reads.iter().zip(ps) {
            let s = Site {
                kind: Kind::Value, g: j.p.clone(), p: rp, r: r.r.clone(), generic: 0..0,
                what: r.what.clone(), whole: None, equal: r.equal,
            };
            self.chosen = [None, None];
            let o = self.convert_only(&s, true);
            if let Err(e) = self.taken(r, o) {
                return Some(Outcome::Error(within(&r.inside, &self.expanding, e)));
            }
        }
        self.chosen = chosen;
        Some(o)
    }

    /// Whether `t` is the value the expression under check is given: an expression in it reads
    /// that value as its own calls do.
    pub(crate) fn in_expression(&self, t: &Ty) -> bool {
        self.exprs.last().is_some_and(|(k, _)| matches!(self.resolve(t), Ty::Var(v) if v == *k))
    }

    /// Makes `p`, the value the expression `shown` (giving `t`) is handed from one of type
    /// `previous`, the one type the calls `reads` of it take as it is or through one `@convert`
    /// each: of those a `@junction` hands, one all of them take as it is, else the one each takes
    /// as it is or by a `@convert` (16-X); where no junction hands any or the value is not known
    /// yet, the one they all take as it is or the only one they take.
    fn takes_one(&mut self, p: &Ty, reads: &[Junction<'a>], shown: &dyn Fn() -> String, previous: &Ty, t: &Ty) -> Result<(), String> {
        let at = self.snapshot();
        let direct = reads.iter().all(|j| self.unify(p, &j.p)).then(|| self.zonk(p));
        self.rollback(at);
        let roles = super::select::roles();
        let mut tried: Vec<Ty> = reads.iter().map(|j| self.zonk(&j.p)).collect();
        let converts = |d: &&std::sync::Arc<super::defs::Def>| {
            d.role.as_ref().is_some_and(|r| r.role == super::defs::Role::Convert)
        };
        for c in roles.iter().filter(converts) {
            let Some(r) = &c.role else { continue };
            for j in reads {
                let at = self.snapshot();
                let inst = self.instance(&r.sig);
                let (from, to) = (inst.last().map(Cow::into_owned), inst.result().into_owned());
                if let Some(from) = from.filter(|_| self.unify(&to, &j.p)) {
                    tried.push(self.zonk(&from));
                }
                self.rollback(at);
            }
        }
        let mut found: Vec<Ty> = Vec::new();
        for c in tried {
            let at = self.snapshot();
            if self.unify(p, &c) && reads.iter().all(|j| self.fits(p, &j.p, j.equal)) {
                let t = self.zonk(p);
                if !found.contains(&t) {
                    found.push(t);
                }
            }
            self.rollback(at);
        }
        let wants = reads.iter().map(|j| format!("{} takes {}", (j.what)(), self.zonk(&j.p)));
        let wants = wants.collect::<Vec<_>>().join(", ");
        let all_go = |ts: &[Ty]| {
            let ts = ts.iter().map(Ty::to_string).collect::<Vec<_>>().join(", ");
            Err(format!("in {}: {wants}; {ts} all go to them: write the type", shown()))
        };
        let g = self.zonk(previous);
        if !matches!(g, Ty::Var(_)) {
            let r = self.zonk(t);
            let handed = |c: &Ty| !matches!(super::select::junction(&roles, &g, c, &r, false), Pick::Zero);
            if let Some(d) = direct.as_ref().filter(|d| handed(d)) {
                self.unify(p, d);
                return Ok(());
            }
            let hits: Vec<Ty> = found.iter().filter(|c| Some(*c) != direct.as_ref() && handed(c)).cloned().collect();
            match &hits[..] {
                [c] => {
                    self.unify(p, c);
                    return Ok(());
                }
                [] => {}
                ts => return all_go(ts),
            }
        }
        if let Some(d) = &direct {
            self.unify(p, d);
            return Ok(());
        }
        match &found[..] {
            [t] => {
                self.unify(p, t);
                Ok(())
            }
            [] => {
                let e = "no one type goes to all of them as it is or by one @convert";
                Err(format!("in {}: {wants}; {e}", shown()))
            }
            ts => all_go(ts),
        }
    }

    /// Says what the next junction decided is (`Kind`), named `what`; `inst`, the signature of
    /// the function called there, whose variables the step may choose.
    pub(crate) fn site(&mut self, kind: Kind, inst: Option<&Inst>, what: impl Fn() -> String + 'a) {
        let generic = inst.map_or(0..0, Inst::vars);
        self.next = Some(Next { kind, what: std::rc::Rc::new(what), generic, whole: None });
    }

    /// Says that the next site is the argument named `what` for a parameter of the function type
    /// `whole`, which lacks no parameter.
    pub(crate) fn evaluated_site(&mut self, whole: Ty, what: impl Fn() -> String + 'a) {
        self.site(Kind::Evaluated, None, what);
        self.next.as_mut().expect("a site").whole = Some(whole);
    }

    /// Says that the next step checked is a function written alone where a function is taken:
    /// its function value, taken as it is.
    pub(crate) fn bare_next(&mut self) {
        self.bare = true;
    }

    /// Ends what `bare_next` said; whether a site took the function value, which a constant,
    /// meeting none, does not give: its value is a step's result.
    pub(crate) fn bare_done(&mut self) -> bool {
        !std::mem::take(&mut self.bare)
    }

    /// A variable of the function value `t` of the call of `name` there is no previous step's
    /// output to fill.
    pub(crate) fn unfilled(&mut self, name: &str, t: &Ty) -> Ty {
        self.bare = false;
        let v = self.fresh();
        self.unify(&v, t);
        if let Ty::Var(k) = v {
            self.unfilled.insert(k, name.to_string());
        }
        v
    }

    /// The name of the function whose call with nothing to fill it `g` stands for.
    pub(crate) fn unfilled_name(&self, g: &Ty) -> Option<&str> {
        let Ty::Var(k) = g else { return None };
        self.unfilled.get(k).map(String::as_str)
    }

    /// Why a junction of `g` to `p` at a site of kind `kind` fails: `g` is of a type with a
    /// `@default` where what it holds fits, or else none.
    fn fault(&mut self, kind: Kind, g: &Ty, p: &Ty) -> Fault {
        if self.unfilled_name(g).is_some() {
            return Fault::NoPrevious;
        }
        let want = p.clone();
        let arg = !matches!(kind, Kind::Filled | Kind::Expression | Kind::NoResult);
        match self.resolve(g) {
            ref g if arg && let Some((x, _)) = crate::types::sums::defaulted(g) => {
                let at = self.snapshot();
                let fits = self.unify(&x, &want);
                self.rollback(at);
                if fits { Fault::Default } else { Fault::NoRule }
            }
            _ => Fault::NoRule,
        }
    }

    /// Writes the junction and `@convert` `joint` a site of `g` and `p` is decided with at `at`,
    /// and binds the type its arguments read to `fills`, what it fills the step with; an error
    /// where `allow` does not take it.
    #[allow(clippy::too_many_arguments)]
    fn fed(
        &mut self, joint: Option<std::sync::Arc<Joint>>, at: &At, allow: Allow, g: &Ty, p: &Ty, reads: Option<&Ty>, fills: &Ty,
        why: &dyn Fn(&Infer<'a>, Fault, &Ty, &Ty) -> Option<String>, what: &dyn Fn() -> String,
    ) -> Result<(), String> {
        if !allow.takes(joint.as_deref())
            && let Some(e) = why(self, Fault::Feed, g, p)
        {
            return Err(e);
        }
        let convert = joint.as_ref().and_then(|j| j.convert.clone());
        let chosen = std::mem::take(&mut self.chosen);
        if self.tells() {
            match at {
                At::Feed(c) => {
                    if chosen[0].is_some() && self.chosen_early {
                        self.early.push(c.clone());
                    }
                    self.sites.push((c.clone(), super::ast::Told::FEED, chosen, self.body));
                }
                At::Wrap(c, i) => self.sites.push((c.clone(), *i, chosen, self.body)),
                At::Out(_) | At::Nowhere => {}
            }
        }
        match at {
            At::Feed(c) => c.set_joint(joint),
            At::Wrap(c, i) => {
                if !c.set_wrap(*i, convert.clone()) {
                    return Err(format!("an argument past the {}th is converted (@convert {}), which a call does not record", super::ast::WRAPPED, convert.as_ref().map_or(String::new(), |r| r.def.shown())));
                }
            }
            At::Out(i) => self.out[*i] = convert,
            At::Nowhere => {}
        }
        if let Some(a) = reads
            && !self.unify(a, fills)
        {
            return Err(format!("{} is handed {}, where its arguments read {}: write the type of the value it is given", what(), self.zonk(fills), self.zonk(a)));
        }
        Ok(())
    }

    /// Starts the check of the body of the `@inline` call shown as `call` put in place; its
    /// number, for `decide_expansion`.
    pub(crate) fn expand(&mut self, call: Expanding<'a>) -> usize {
        self.expansions += 1;
        self.expanding.push(call);
        self.expanding_at.push(self.expansions);
        self.expansions
    }

    /// Ends the check of the body put in place `expand` started last.
    pub(crate) fn expanded(&mut self) {
        self.expanding.pop();
        self.expanding_at.pop();
    }

    /// Decides the junctions the body put in place numbered `k` waits on, as `finish` does: for
    /// its function value at the start of a program, which goes nowhere a step can tell them.
    pub(crate) fn decide_expansion(&mut self, k: usize) -> Result<(), String> {
        let (js, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|(_, j)| j.from == k);
        self.waiting = rest.into_iter().collect();
        for (_, j) in &js {
            self.take(j, true)?;
        }
        self.settle()
    }

    /// Decides the waiting junction `j`: true where it was.
    fn take(&mut self, j: &Junction<'a>, forced: bool) -> Result<bool, String> {
        self.take_in(j, forced).map_err(|e| {
            self.failed = Some(j.body);
            within(&j.inside, &self.expanding, e)
        })
    }

    fn take_in(&mut self, j: &Junction<'a>, forced: bool) -> Result<bool, String> {
        let t = match self.outcome(j, forced) {
            Outcome::Wait => return Ok(false),
            o => match self.taken(j, o)? {
                Some(t) => t,
                None => return Ok(true),
            },
        };
        if self.unify_step(&j.gives, &t) {
            return Ok(true);
        }
        if let Some(e) = (j.why)(self, Fault::NoRule, &j.g, &j.p)
        {
            return Err(match e.split_once(" takes ") {
                Some((f, _)) if f == (j.what)() => format!("{f} gives {} here, where {} is taken", self.zonk(&t), self.zonk(&j.gives)),
                _ => e,
            });
        }
        Ok(true)
    }

    /// The value of type `g` given to a local variable that holds the type `had` already, as the
    /// kind of the site `site` said last takes it, once that type is known.
    pub(crate) fn rebind(&mut self, had: &Ty, g: &Ty, at: At, why: impl Fn(&Infer<'a>, Fault, &Ty, &Ty) -> Option<String> + 'a) -> Result<(), String> {
        self.settle_new()?;
        let p = self.resolve(had);
        let j = Junction { equal: false, ..self.made(Rule::Arg, g, &p, &p, at, Allow::Whole, None, Box::new(why)) };
        let Ty::Var(v) = p else { return self.start(j).map(|_| ()) };
        let k = self.next_waiting;
        self.next_waiting += 1;
        watch(&mut self.rebind_watch, v, k);
        self.rebinds.insert(k, Junction { gives: p, ..j });
        Ok(())
    }

    /// Decides each of `rebinds` whose variable's type is known, the first in order each time.
    fn rebind_known(&mut self) -> Result<(), String> {
        loop {
            self.wake();
            let Some(k) = self.rebind_woken.pop_first() else { return Ok(()) };
            let Some(j) = self.rebinds.get(&k) else { continue };
            if let Ty::Var(v) = self.resolve(&j.p) {
                watch(&mut self.rebind_watch, v, k);
                continue;
            }
            let j = self.rebinds.remove(&k).expect("a rebind");
            self.rebound(k, j)?;
        }
    }

    /// Decides the junction `j` of `rebinds`, numbered `k`, or makes it wait as any other.
    fn rebound(&mut self, k: u64, mut j: Junction<'a>) -> Result<(), String> {
        j.p = self.resolve(&j.p);
        j.r = j.p.clone();
        if !self.take(&j, false)? {
            self.wait_for(k, j);
        }
        Ok(())
    }

    /// Gives each variable of `rebinds`, whose type neither its first binding nor its uses tell,
    /// the one type of the values assigned to it later.
    fn rebinds_tell(&mut self) -> Result<(), String> {
        for j in std::mem::take(&mut self.rebinds).into_values() {
            if !self.same_type(&j.p, &j.g) {
                self.failed = Some(j.body);
                let (n, w, g) = ((j.what)(), self.zonk(&j.p), self.zonk(&j.g));
                let e = format!("{n} is bound to {w} and to {g}, and its first binding does not tell its type: write {n}:TYPE there");
                return Err(within(&j.inside, &self.expanding, e));
            }
            let fed = Outcome::Fed(j.r.clone(), j.p.clone(), None);
            self.taken(&j, fed)?;
        }
        Ok(())
    }

    /// `(a, b) = t`: the value made a tuple of as many positions as names where its type is
    /// not known yet, each name bound to its position.
    pub(crate) fn tuple_use(&mut self, u: TupleUse<'a>) -> Result<(), String> {
        if let Ty::Var(_) = self.top(&u.ty) {
            let ts = u.slots.iter().map(|_| self.fresh()).collect();
            self.unify(&u.ty, &Ty::Tuple(ts));
        }
        let t = self.resolve(&u.ty);
        let Some(ts) = t.positions().map(<[Ty]>::to_vec) else {
            let lhs = u.shown(None);
            return Err(format!("{lhs} = ... takes a tuple, as in {lhs} = (1, t), a variable that holds one or a call of a function that gives one; {} is {}", u.of_shown(), self.zonk(&t)));
        };
        if u.slots.len() != ts.len() {
            let of = u.of_shown();
            return Err(format!("{} = {of} binds {} names, but {of} is {}, which has {} positions", u.shown(None), u.slots.len(), self.zonk(&t), ts.len()));
        }
        for (i, take) in &u.takes {
            let p = &ts[*i];
            let from = || format!("position {i} of {}", u.of_shown());
            match take {
                Take::New(v) => {
                    if let Ty::Fn(..) = self.resolve(p) {
                        let t = self.zonk(p);
                        if t.no_result() {
                            return Err(format!("{} gives {t}, which is no value", from()));
                        }
                        return Err(format!("{} gives {t}, a function value: a variable holds one where a function type is written for it, as in {} = {}", from(), u.shown(Some((*i, &t.writable()))), u.of_shown()));
                    }
                    self.unify(v, p);
                }
                Take::Again(n, had) => {
                    let (n, i, of) = (*n, *i, u.of_shown());
                    // A position of a tuple written out is converted there, as a value of its own.
                    let (kind, at) = match u.of {
                        super::ast::Pipe::Tuple(_, cell) => (Kind::Value, At::Wrap(cell.clone(), i)),
                        _ => (Kind::AsIs, At::Nowhere),
                    };
                    self.site(kind, None, move || n.written().to_string());
                    self.rebind(had, p, at, move |cx, _, g, w| {
                        let g = cx.zonk(g);
                        Some(format!("{}: position {i} of {of} gives {g}", super::elab::holds_other(&n.written(), &cx.zonk(w), &g)))
                    })?;
                }
                Take::Typed(n, f) => {
                    if !self.fn_runs_as(p, f) {
                        return Err(format!("{} holds {}; {} gives {}", n.written(), self.zonk(f), from(), self.zonk(p)));
                    }
                }
            }
        }
        Ok(())
    }

    /// An error for a value variable that holds a function value, which only a variable with
    /// its type written holds.
    fn no_fn_values(&self) -> Result<(), String> {
        let mut memo = Default::default();
        for (n, held) in self.earlier.iter().chain([&self.locals]).enumerate().flat_map(|(k, ls)| ls.iter().into_iter().filter(move |(n, _)| !self.fns.contains(&(k, *n)))).filter(|(n, _)| !super::defs::param_local(*n) && !crate::types::sums::copy_local(*n)) {
            if let t @ Ty::Fn(..) = self.zonk_memo(&held, &mut memo) {
                let (branch, n) = (crate::types::sums::branch_local(n), n.written());
                return Err(match branch {
                    _ if t.no_result() => format!("{n} holds {t}, which is no value"),
                    true => format!("{n} holds {t}, a function value: a branch of case binds one where a function type is written for it, as in (TAG {n}:{})", t.writable()),
                    false => format!("{n} holds {t}, a function value: a variable holds one where a function type is written for it, as in {n}:{} = ...", t.writable()),
                });
            }
        }
        Ok(())
    }

    /// Starts the next body of the group, whose local variables are its own.
    pub(crate) fn start_body(&mut self) {
        let done = std::mem::take(&mut self.locals);
        self.earlier.push(done);
    }

    /// Says that the argument `a`, whose reading is to wait, binds the variables in it not bound
    /// before: the value it gives each is the first in the text.
    pub(crate) fn binds_first(&mut self, a: &super::ast::Pipe) {
        if self.reader != 0 && !self.first_in.values().any(|r| *r == self.reader) {
            return;
        }
        let reader = self.next_pending + 1;
        let mut names = Vec::new();
        super::ast::bound_in(a, &Default::default(), &mut names);
        for n in names {
            match self.local(n) {
                None => {
                    let t = self.fresh();
                    self.bind_local(n, t);
                }
                Some(_) if self.first_in.get(&(self.body, n)).is_some_and(|r| *r == self.reader) => {}
                Some(_) => continue,
            }
            self.first_in.insert((self.body, n), reader);
        }
    }

    /// Whether the waiting reading under check holds the first binding of `n`, not met yet.
    fn first_here(&self, n: Name) -> bool {
        self.reader != 0 && self.first_in.get(&(self.body, n)) == Some(&self.reader)
    }

    /// The type of the local variable `n` where it is bound before in the text.
    pub(crate) fn held(&self, n: Name) -> Option<Ty> {
        self.local(n).filter(|_| !self.first_here(n))
    }

    /// The type the local variable `n`, now bound to a value of type `t`, holds where it is bound
    /// before in the text. Where this is its first binding and a later one was met before, `n` is
    /// made to hold `t`, an error where it holds another type.
    pub(crate) fn bound_before(&mut self, n: Name, t: &Ty) -> Result<Option<Ty>, String> {
        let Some(had) = self.local(n) else { return Ok(None) };
        if !self.first_here(n) {
            return Ok(Some(had));
        }
        self.first_in.remove(&(self.body, n));
        match self.same_type(&had, t) {
            true => Ok(None),
            false => Err(super::elab::holds_other(&n.written(), &self.zonk(t), &self.zonk(&had))),
        }
    }

    /// Waits with the reading `run` checks until `decide` tells which from `on`, or the end of
    /// the group's bodies, where `default` is taken.
    pub(crate) fn wait(&mut self, on: Ty, decide: Decide, default: Fallback, run: Run<'a>) {
        let rest = self.reader != 0 && !self.first_in.values().any(|r| *r == self.next_pending + 1);
        let reader = if rest { self.reader } else { self.next_pending + 1 };
        let p = Pending { on, vars: Vec::new(), decide, run, default, base: self.base, span: self.span, locals: self.locals.snapshot(), inside: self.expanding.clone(), body: self.body, reader };
        let n = self.next_pending;
        self.next_pending += 1;
        self.pending.insert(n, p);
        self.pending_woken.insert(n);
    }

    /// The first waiting reading a type tells, and the reading: of those woken, the others
    /// asked wait again on the variables left in their types.
    fn told(&mut self) -> Option<(u64, usize)> {
        while let Some(n) = self.pending_woken.pop_first() {
            let Some(p) = self.pending.get(&n) else { continue };
            if let Some(k) = (p.decide)(self, &p.on) {
                return Some((n, k));
            }
            let on = self.zonk(&p.on);
            let mut vars = Vec::new();
            self.each_var(&on, &mut |k| vars.push(k));
            for &k in &vars {
                watch(&mut self.pending_watch, k, n);
            }
            let p = self.pending.get_mut(&n).expect("a waiting reading");
            (p.on, p.vars) = (on, vars);
        }
        None
    }

    /// Checks the waiting readings: each one a type tells, until none is told; then every one
    /// left whose type a step takes has that type (`taken_as`), or takes its
    /// default, all of them before any is checked, and so on until none waits. So the order
    /// they were met in does not count. An error gives the body it is in.
    pub(crate) fn choose(&mut self) -> Result<(), (usize, String)> {
        loop {
            self.settle().map_err(|e| (self.failed.unwrap_or(self.body), e))?;
            let told = self.told();
            debug_assert_eq!(told, self.pending.iter().find_map(|(&n, p)| (p.decide)(self, &p.on).map(|k| (n, k))), "the woken readings miss one a type tells");
            let picks: Vec<(Pending<'a>, usize)> = match told {
                Some((n, k)) => vec![(self.pending.remove(&n).expect("a reading told"), k)],
                None if self.pending.is_empty() => {
                    self.no_results();
                    return Ok(());
                }
                None if self.no_results() || self.taken_as(false) => continue,
                None => {
                    let left: Vec<(u64, Left)> = self.pending.iter().map(|(&n, p)| (n, (p.default)(self, &p.on))).collect();
                    let kind = |k: &Left| std::mem::discriminant(k);
                    let next = left.iter().map(|(_, k)| k).min().map(kind);
                    let untold = next == Some(kind(&Left::Untold(0)));
                    if untold && self.taken_as(true) {
                        continue;
                    }
                    if untold && !self.rebinds.is_empty() {
                        self.rebinds_tell().map_err(|e| (self.failed.unwrap_or(self.body), e))?;
                        continue;
                    }
                    left.into_iter().filter(|(_, k)| Some(kind(k)) == next).filter_map(|(n, k)| match k {
                        Left::First(k) | Left::Last(k) | Left::Untold(k) => Some((self.pending.remove(&n)?, k)),
                    }).collect()
                }
            };
            for (p, k) in picks {
                let outer = (self.base, self.span, std::mem::replace(&mut self.locals, p.locals.child()), std::mem::replace(&mut self.expanding, p.inside.clone()), self.body);
                (self.base, self.span, self.body) = (p.base, p.span, p.body);
                let reader = std::mem::replace(&mut self.reader, p.reader);
                let r = (p.run)(self, k);
                (self.base, self.span, self.locals, self.expanding, self.body) = outer;
                self.reader = reader;
                r.map_err(|e| (p.body, within(&p.inside, &self.expanding, e)))?;
            }
        }
    }

    /// The type of the value that waits for a step taking the unknown type `t`, where one is known.
    pub(crate) fn awaited(&self, t: &Ty) -> Option<Ty> {
        let t = self.resolve(t);
        self.waiting.values().filter(|j| self.resolve(&j.p) == t).map(|j| self.zonk(&j.g)).find(|g| !matches!(g, Ty::Var(_)))
    }

    /// Makes the result of each body that gives no value none; whether there was one.
    fn no_results(&mut self) -> bool {
        let bodies = std::mem::take(&mut self.bodies);
        let (none, left): (Vec<_>, Vec<_>) = bodies.into_iter().partition(|(gives, _)| matches!(self.resolve(gives), Ty::Nothing));
        self.bodies = left;
        none.iter().fold(false, |any, (gives, result)| matches!(self.resolve(result), Ty::Var(_)) && self.unify_step(result, gives) || any)
    }

    /// Makes each unknown type a waiting reading is told by, or with `all` any, that is the value's
    /// of a waiting junction, and that no waiting step gives, the type the step takes, as `finish`
    /// does; but not where a function given would be no such value. Whether there was one.
    fn taken_as(&mut self, all: bool) -> bool {
        let ons: Vec<Ty> = self.pending.values().flat_map(|p| match &self.resolve(&p.on) {
            Ty::Tuple(ts) => ts.iter().map(|t| self.resolve(t)).collect(),
            t => vec![t.clone()],
        }).filter(|t| matches!(t, Ty::Var(_))).collect();
        let given: Vec<Ty> = self.waiting.values().map(|j| self.resolve(&j.gives)).collect();
        let takes = self.takes();
        let takes: Vec<(Ty, Ty)> = self.waiting.values().zip(takes).filter(|(j, _)| j.whole.is_none()).map(|(j, p)| (self.resolve(&j.g), self.resolve(&p))).filter(|(g, p)| matches!(g, Ty::Var(_)) && (all || ons.contains(g)) && !given.contains(g) && !matches!(p, Ty::Var(_))).collect();
        takes.iter().fold(false, |any, (g, p)| self.attempt(|cx| cx.unify(g, p)) || any)
    }

    /// What the step of each waiting junction takes: an expression, until a junction hands it
    /// another, the type all the calls that read its value take as they are.
    fn takes(&mut self) -> Vec<Ty> {
        let readers: Vec<(Vec<Ty>, Ty)> = self.waiting.values().map(|w| (w.readers.borrow().iter().map(|r| r.p.clone()).collect(), w.p.clone())).collect();
        readers.into_iter().map(|(rs, p)| self.direct(&rs).unwrap_or(p)).collect()
    }

    /// `settle` where a variable was bound since.
    fn settle_new(&mut self) -> Result<(), String> {
        match (!self.waiting.is_empty() || !self.rebinds.is_empty()) && self.trail.len() != self.settled {
            true => self.settle(),
            false => Ok(()),
        }
    }

    /// Decides the waiting junctions whose variables are now bound, until none is.
    /// Each one is tried in order from the one after the last tried, or from the first after
    /// one was decided.
    pub(crate) fn settle(&mut self) -> Result<(), String> {
        self.settling = self.trail.len();
        self.classes.began = self.classes.tick();
        self.classes.tried.clear();
        self.rebind_known()?;
        let mut from = 0;
        loop {
            self.wake();
            let Some(&n) = self.woken.range(from..).next() else { break };
            self.woken.remove(&n);
            self.classes.tried(n);
            if !self.waiting.get(&n).is_some_and(|j| j.on.iter().any(|&k| self.vars[k as usize].is_some())) {
                continue;
            }
            let mut j = self.waiting.remove(&n).expect("a waiting junction");
            match self.take(&j, false)? {
                true => from = 0,
                false => {
                    (j.g, j.p, j.r) = (self.zonk(&j.g), self.zonk(&j.p), self.zonk(&j.r));
                    j.on = self.unknowns(&j.g, &j.p);
                    self.enlist(n, &mut j, false);
                    self.waiting.insert(n, j);
                    from = n + 1;
                }
            }
        }
        self.settled = self.trail.len();
        Ok(())
    }

    /// Marks the variables the junction `j` numbered `n`, now waiting, reads, on their classes;
    /// `dirty` where it is to be tried again whenever a variable it waits on is bound.
    fn enlist(&mut self, n: u64, j: &mut Junction<'a>, dirty: bool) {
        let since = self.classes.tick();
        let mut read = std::mem::take(&mut j.read);
        read.clear();
        read.extend(j.on.iter().map(|&k| (k, true, NONE)));
        let mut add = |k| read.push((k, false, NONE));
        self.each_var(&j.r, &mut add);
        if let Some(t) = &j.whole {
            self.each_var(t, &mut add);
        }
        for r in j.readers.borrow().iter() {
            self.each_var(&r.p, &mut add);
        }
        read.sort_unstable_by_key(|&(k, on, _)| (k, !on));
        read.dedup_by_key(|e| e.0);
        for (k, on, at) in &mut read {
            *at = self.classes.mark(*k, Mark { n, since, on: *on });
        }
        j.read = read;
        for k in j.generic.clone() {
            self.classes.generic(k, n, since);
        }
        (j.since, j.dirty) = (since, false);
        if dirty {
            self.classes.dirty(n, j);
        }
    }

    fn live(&self, n: u64, since: u64) -> Option<&Junction<'a>> {
        self.waiting.get(&n).filter(|j| j.since == since)
    }

    /// Whether the junction `j` waits on a variable of the class whose root is `r`.
    fn waits_in(&self, j: &Junction<'a>, r: u32) -> bool {
        j.read.iter().any(|&(k, on, _)| on && self.classes.root(k) == r)
    }

    /// The variable `k` was bound to the variable `w`, not bound yet: a junction reading one but
    /// not the other reads the same types renamed, so it waits as it did and only moves with its
    /// class (`docs/infer-linear-design.md` 3.4). Those that may now be decided wake as they did
    /// before: those reading both (now one), dirty ones, ones whose `generic` holds `w`, and all
    /// where `k` or `w` stands for an unfilled call.
    fn renamed(&mut self, k: u32, w: u32) {
        let Some(rk) = self.classes.class(k) else { return };
        let rw = self.classes.root(w);
        let t = self.classes.tick();
        let size = |r| self.classes.nodes.get(&r).map_or(0, |n: &Node| n.size);
        let (small, big) = if size(rk) <= size(rw) { (rk, rw) } else { (rw, rk) };
        let other = if small == rk { rw } else { rk };
        let (mut wake, mut soil) = (Vec::new(), Vec::new());
        for m in self.classes.marks(small) {
            let Some(j) = self.live(m.n, m.since) else { continue };
            if j.read.iter().any(|&(x, _, _)| self.classes.root(x) == other) {
                match self.waits_in(j, rk) {
                    true => wake.push(m.n),
                    false => soil.push(m.n),
                }
            }
        }
        let alert = self.classes.alerted(rk);
        wake.extend(self.classes.items(alert).filter(|m| self.live(m.n, m.since).is_some()).map(|m| m.n));
        if self.unfilled.contains_key(&k) || self.unfilled.contains_key(&w) {
            wake.extend(self.classes.marks(rk).filter(|m| m.on && self.live(m.n, m.since).is_some()).map(|m| m.n));
        } else if let Some(&gs) = self.classes.generic.get(&w) {
            wake.extend(self.classes.items(gs).filter(|m| self.live(m.n, m.since).is_some_and(|j| self.waits_in(j, rk))).map(|m| m.n));
        }
        self.classes.nodes.get_mut(&rk).expect("a class").stamp = t;
        self.classes.link(small, big, t);
        self.woken.extend(wake);
        for n in soil {
            self.soil(n);
        }
    }

    /// The variable `k` was bound to a type that is no variable: the junctions waiting on its
    /// class wake, the others reading it are dirty.
    fn fixed(&mut self, k: u32) {
        let Some(r) = self.classes.class(k) else { return };
        let marks = self.classes.close(r);
        let marks: Vec<Mark> = self.classes.items(marks).filter(|m| self.live(m.n, m.since).is_some()).collect();
        let woken: Vec<u64> = marks.iter().filter(|m| m.on).map(|m| m.n).collect();
        self.woken.extend(woken.iter().copied());
        for m in marks {
            if !woken.contains(&m.n) {
                self.soil(m.n);
            }
        }
    }

    /// A variable the waiting junction numbered `n` reads, but does not wait on, was bound
    /// other than to a variable it does not read: it is not tried for that, but it is no
    /// longer known to wait as it did. Where it was to be tried for a variable it waits on
    /// bound to another and `settle` has not come to it since, it is now tried.
    fn soil(&mut self, n: u64) {
        let Some(j) = self.waiting.get(&n) else { return };
        if j.dirty {
            return;
        }
        let s = j.read.iter().filter(|e| e.1).map(|&(_, _, at)| self.classes.stamp(at, j.since)).max().unwrap_or(0);
        if s > self.classes.began && self.classes.tried_after(s).is_none_or(|m| m < n) {
            self.woken.insert(n);
            return;
        }
        self.classes.dirty(n, self.waiting.get_mut(&n).expect("a waiting junction"));
    }

    /// Wakes the junctions that wait on the variables bound since it last ran.
    fn wake(&mut self) {
        while self.scanned < self.trail.len() {
            if let Undo::Bound(k) = self.trail[self.scanned]
                && let Some(Ty::Var(_)) = self.vars[k as usize]
            {
                if self.renames.len() <= k as usize {
                    self.renames.resize_with(k as usize + 1, || std::cell::Cell::new(NONE));
                }
                self.renames[k as usize].set(k);
            }
            if let Undo::Bound(k) = self.trail[self.scanned]
                && !self.classes.nodes.is_empty()
            {
                match &self.vars[k as usize] {
                    &Some(Ty::Var(w)) => self.renamed(k, w),
                    _ => self.fixed(k),
                }
            }
            if let Undo::Bound(k) = self.trail[self.scanned]
                && let Some(ns) = self.rebind_watch.get_mut(k as usize)
            {
                let rebinds = &self.rebinds;
                ns.retain(|n| rebinds.contains_key(n));
                self.rebind_woken.extend(ns.iter().copied());
            }
            if let Undo::Bound(k) = self.trail[self.scanned]
                && let Some(ns) = self.pending_watch.get_mut(k as usize)
            {
                let pending = &self.pending;
                ns.retain(|n| pending.get(n).is_some_and(|p| p.vars.contains(&k)));
                self.pending_woken.extend(ns.iter().copied());
            }
            self.scanned += 1;
        }
    }

    /// The unknown variables a junction of the value `g` to a step taking `p` waits on; it is
    /// tried again once one of them is bound.
    fn unknowns(&self, g: &Ty, p: &Ty) -> Vec<u32> {
        let mut on = Vec::new();
        self.each_var(g, &mut |k| on.push(k));
        self.each_var(p, &mut |k| on.push(k));
        on
    }

    /// Decides every junction left at the end of a check, in rounds: the unknown types of the
    /// values no waiting step gives are made the ones their steps take there, all of a round
    /// before any of its junctions is decided, then the junctions they decide, and the rest are
    /// decided by the types that gives. So the order junctions were made in does not count; a
    /// type that cannot be both is an error asking for it to be written.
    pub(crate) fn finish(&mut self) -> Result<(), String> {
        self.choose().map_err(|(_, e)| e)?;
        loop {
            self.settle()?;
            if self.waiting.is_empty() {
                if self.rebinds.is_empty() {
                    return self.no_fn_values();
                }
                self.rebinds_tell()?;
                continue;
            }
            // A step whose parameter's type is still unknown is decided last (16-J): the sites
            // whose value is of that type, its own steps, decide it first.
            let takes = self.takes();
            let open: Vec<bool> = takes.iter().map(|p| matches!(self.resolve(p), Ty::Var(_))).collect();
            // For each variable a waiting step gives: the first that gives it, and whether another does.
            let mut given: crate::hash::FastMap<u32, (usize, bool)> = Default::default();
            for (i, w) in self.waiting.values().enumerate() {
                let p = (!open[i] || w.whole.is_some() && matches!(self.resolve(&w.g), Ty::Fn(..))).then_some(&takes[i]);
                for t in [Some(&w.gives), w.reads.as_ref(), p].into_iter().flatten() {
                    self.each_var(t, &mut |k| {
                        let g = given.entry(k).or_insert((i, false));
                        g.1 |= g.0 != i;
                    });
                }
            }
            let needs = self.waiting.values().zip(takes).map(|(j, p)| (self.resolve(&j.g), p));
            let needs: Vec<(Ty, Ty)> = needs.collect();
            let root = |i: usize, a: &Ty| !matches!(a, Ty::Var(k) if given.get(k).is_some_and(|&(j, other)| j != i || other));
            let all = !needs.iter().enumerate().any(|(i, (a, _))| root(i, a));
            let only_open = needs.iter().enumerate().all(|(i, (a, _))| open[i] || !(all || root(i, a)));
            let mut js = Vec::new();
            let mut assumed = Vec::new();
            for (i, ((key, j), n)) in std::mem::take(&mut self.waiting).into_iter().zip(needs).enumerate() {
                match (all || root(i, &n.0)) && (only_open || !open[i]) {
                    true => {
                        js.push(j);
                        assumed.push(n);
                    }
                    false => {
                        self.waiting.insert(key, j);
                    }
                }
            }
            // No `@convert` is between function types, so one known in part is the one its step takes.
            for (a, b) in &assumed {
                if matches!((a, self.resolve(b)), (Ty::Fn(..), Ty::Fn(..))) {
                    self.attempt(|cx| cx.unify(a, b));
                }
            }
            assumed.retain(|(a, _)| matches!(a, Ty::Var(_)));
            let at = self.snapshot();
            for (a, b) in &assumed {
                if !self.attempt(|cx| cx.unify(a, b)) {
                    self.rollback(at);
                    return Err(self.conflict(a, &js, &assumed).unwrap_or_else(|| self.open_type(a, &js, &assumed)));
                }
            }
            for j in &js {
                self.take(j, true)?;
            }
        }
    }

    /// The one type the calls that read an expression's value, taking `readers`, all take as it
    /// is, where there is one.
    fn direct(&mut self, readers: &[Ty]) -> Option<Ty> {
        if readers.is_empty() {
            return None;
        }
        let at = self.snapshot();
        let p = self.fresh();
        let t = readers.iter().all(|r| self.unify(&p, r)).then(|| self.zonk(&p));
        self.rollback(at);
        t
    }

    /// The variables `t` holds, its bound variables written out.
    fn each_var(&self, t: &Ty, f: &mut impl FnMut(u32)) {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.each_var(t, f));
        }
        match self.top(t) {
            Ty::Var(k) => f(*k),
            Ty::Returned(t) => self.each_var(t, f),
            Ty::Fn(a, b) => {
                self.each_var(a, f);
                self.each_var(b, f);
            }
            Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.iter().for_each(|t| self.each_var(t, f)),
            Ty::Sum(s) | Ty::Rec(s) => s.parts().for_each(|t| self.each_var(t, f)),
            _ => {}
        }
    }

    /// Where no type the junctions `js` take the unknown type `a` as (`assumed`) lets them all
    /// be decided, the error the first such type gives: the uses clash, so no written type helps.
    fn conflict(&mut self, a: &Ty, js: &[Junction<'a>], assumed: &[(Ty, Ty)]) -> Option<String> {
        let mut first = None;
        let mut failed = None;
        for (_, b) in assumed.iter().filter(|(x, _)| x == a) {
            let at = self.snapshot();
            let r = self.unify(a, b).then(|| js.iter().try_for_each(|j| self.take(j, true).map(|_| ())));
            self.rollback(at);
            match r {
                Some(Ok(())) => {
                    self.failed = None;
                    return None;
                }
                Some(Err(e)) => {
                    first.get_or_insert(e);
                    failed = failed.or(self.failed.take());
                }
                None => {}
            }
        }
        self.failed = failed;
        first
    }

    /// The parameter whose type is the unknown type `a`.
    fn param_of(&self, a: &Ty) -> Option<&crate::sym::Name> {
        let a = self.top(a);
        self.params.iter().position(|t| self.top(t) == a).map(|i| &self.names[i])
    }

    /// The parameter whose type is, else holds, the unknown type `a`.
    pub(crate) fn param_with(&self, a: &Ty) -> Option<&crate::sym::Name> {
        let Ty::Var(k) = self.top(a) else { return None };
        let holds = |t: &Ty| {
            let mut found = false;
            self.each_var(t, &mut |v| found |= v == *k);
            found
        };
        self.param_of(a).or_else(|| self.params.iter().position(holds).map(|i| &self.names[i]))
    }

    /// The error where the unknown type `a` the junctions `js` wait on is taken (`assumed`) as
    /// types that differ.
    fn open_type(&self, a: &Ty, js: &[Junction<'a>], assumed: &[(Ty, Ty)]) -> String {
        let place = |j: &Junction<'a>| {
            let e = (j.why)(self, Fault::NoRule, &j.g, &j.p).unwrap_or_default();
            let e = e.split(';').next().unwrap_or_default().to_string();
            shown_calls(&j.inside).iter().rev().fold(e, |e, n| format!("{e} in @inline {n}"))
        };
        let takes: Vec<String> = js.iter().zip(assumed).filter(|(_, (b, _))| b == a).map(|(j, _)| place(j)).collect();
        let mut by: Vec<&str> = takes.iter().map(String::as_str).collect();
        by.sort_unstable();
        by.dedup();
        let param = self.param_of(a);
        let what = param.map_or_else(|| "a value".to_string(), |n| format!("parameter {n}"));
        let write = param.map_or_else(|| "write the type".to_string(), |n| format!("write {n}:TYPE"));
        format!("{what} goes where {}; the types written do not tell which it is: {write}", by.join(" and where "))
    }

    /// Whether a function value of type `have` goes where `want` is taken: as it is, no
    /// junction or `@convert` between function types.
    pub(crate) fn fn_fits(&mut self, have: &Ty, want: &Ty) -> bool {
        self.same_type(have, want)
    }

    /// `fn_fits` for a function value that runs as it is. One that gives a function value
    /// (`A->(B->C)`) is of no type `A->a`, which is flat where `a` is a function type.
    pub(crate) fn fn_runs_as(&mut self, have: &Ty, want: &Ty) -> bool {
        let open = matches!(self.zonk(want).params_of().1, Ty::Var(_));
        let gives_fn = matches!(self.zonk(have).params_of().1, Ty::Fn(..));
        !(open && gives_fn) && self.same_type(have, want)
    }

    /// Whether the check says what it decides for the core (`ast::Told`).
    pub(crate) fn tells(&self) -> bool {
        self.record
    }

    /// What the variables of the signature of `inst` are, as a tuple, where the check says it.
    fn types_of(&self, inst: &Inst) -> Option<Ty> {
        self.tells().then(|| Ty::Tuple((0..inst.sig.vars()).map(|k| inst.ty(&Ty::Var(k)).into_owned()).collect()))
    }

    /// Says what the variables of the signature `inst` of the call `cell` are; `own` the place in
    /// the group checked of the function called, where it is one.
    pub(crate) fn tell_call(&mut self, cell: &Cell, inst: &Inst, own: Option<usize>) {
        if inst.sig.vars() > 0
            && let Some(t) = self.types_of(inst)
        {
            self.calls.push((cell.clone(), own.map_or(Called::Types(t), Called::Own), self.body));
        }
    }

    /// Says how the argument at `at`, written for a function, is read.
    pub(crate) fn tell_read(&self, at: &At, r: super::ast::Reads) {
        if self.tells() {
            let (c, i) = match at {
                At::Feed(c) => (c, super::ast::Told::FEED),
                At::Wrap(c, i) => (c, *i),
                At::Out(_) | At::Nowhere => return,
            };
            c.tell(|t| super::ast::Told::put(&mut t.reads, i, r));
        }
    }

    /// Writes what `calls` and `sites` hold, `orders` as in `write_checked_in`.
    fn write_told(&mut self, orders: &[Vec<u32>]) {
        let here = |cx: &Infer, t: &Ty, body: usize| named_as_signature(cx.zonk(t), orders.get(body));
        for (c, called, body) in &self.calls {
            let t = match called {
                Called::Types(t) => here(self, t, *body),
                Called::Own(j) => here(self, &Ty::Tuple(orders[*j].iter().map(|k| Ty::Var(*k)).collect()), *body),
            };
            c.tell(|d| d.types = Some(t));
        }
        self.early.iter().for_each(|c| c.tell(|d| d.early = true));
        for (c, i, ts, body) in &self.sites {
            let ts = ts.each_ref().map(|t| t.as_ref().map(|t| here(self, t, *body)));
            c.tell(|d| match ts {
                [None, None] if d.roles.is_empty() => {}
                ts => super::ast::Told::put(&mut d.roles, *i, ts),
            });
        }
    }

    /// The signature `s` with fresh variables for its type variables; `s` itself without any.
    pub(crate) fn instance<'s>(&mut self, s: &'s Sig) -> Inst<'s> {
        let inst = self.unknowns_of(s);
        self.declared.extend(inst.base.map(|b| b..b + s.vars()));
        inst
    }

    /// `instance` for a signature whose variables are types not known yet, not type variables:
    /// those an `@inline` call starts from (`flow::expanded_sig`).
    pub(crate) fn unknowns_of<'s>(&mut self, s: &'s Sig) -> Inst<'s> {
        let n = s.vars();
        if n == 0 {
            return Inst { sig: s, base: None };
        }
        let base = self.vars.len() as u32;
        for _ in 0..n {
            self.fresh();
        }
        Inst { sig: s, base: Some(base) }
    }

    /// Records what the call `cell` of `f`, of the signature `inst`, needs of the
    /// implementations: those of its constraints.
    pub(crate) fn wants(&mut self, inst: &Inst, cell: Cell, f: impl FnOnce() -> Who) {
        let each = inst.sig.each();
        let mut wheres = inst.sig.wheres.iter().filter(|(k, _)| Some(*k) != each).peekable();
        if wheres.peek().is_none() {
            return;
        }
        let f = f();
        for (k, t) in wheres {
            let ty = inst.ty(&Ty::Var(*k)).into_owned();
            self.want(Need::Trait(t.clone()), vec![ty], cell.clone(), f.clone());
        }
    }

    /// Records that the call `cell` of the function of the signature `s`, a parameter of which
    /// takes values each of a type of its own (`Sig::each`), needs the constraints on that
    /// parameter's type for `t`, the type of one of them; `who` says the value in errors.
    pub(crate) fn wants_each(&mut self, s: &Sig, t: &Ty, cell: Cell, who: impl FnOnce() -> String) {
        let each = s.each();
        let mut wheres = s.wheres.iter().filter(|(k, _)| Some(*k) == each).peekable();
        if wheres.peek().is_none() {
            return;
        }
        let who = Who::Text(who().into());
        for (_, tr) in wheres {
            self.want(Need::Trait(tr.clone()), vec![t.clone()], cell.clone(), who.clone());
        }
    }

    /// `wants_each` for a function value, whose other errors say more.
    pub(crate) fn wants_each_last(&mut self, s: &Sig, t: &Ty, cell: Cell, who: impl FnOnce() -> String) {
        let who = Who::Text(who().into());
        let needs = s.wheres.iter().filter(|(k, _)| Some(*k) == s.each());
        self.wanted_last.extend(needs.map(|(_, tr)| Wanted { need: Need::Trait(tr.clone()), args: vec![t.clone()], cell: cell.clone(), who: who.clone(), body: self.body }));
    }

    /// Every need recorded.
    pub(crate) fn needs(&self) -> impl Iterator<Item = &Wanted> {
        self.wanted.iter().chain(&self.wanted_last)
    }

    /// Records the need `n` of the call `cell` of `f`.
    pub(crate) fn want(&mut self, need: Need, args: Vec<Ty>, cell: Cell, who: Who) {
        self.wanted.push(Wanted { need, args, cell, who, body: self.body });
        self.trail.push(Undo::Wanted);
    }

    /// Records that the call `cell` of the `def` `d`, of the signature `inst`, needs what its
    /// constraints need.
    pub(crate) fn wants_def(&mut self, inst: &Inst, d: &super::defs::Def, cell: Cell) {
        let n = inst.sig.vars();
        if n > 0 {
            let args = (0..n).map(|k| inst.ty(&Ty::Var(k)).into_owned()).collect();
            self.want(Need::Def(d.wheres.clone()), args, cell, Who::Named(d.full()));
        }
    }

    /// Records that the call `cell` of the function at `j` of the group checked needs what its
    /// constraints need.
    pub(crate) fn wants_own(&mut self, j: usize, cell: Cell, f: Full) {
        self.want(Need::Own(j), Vec::new(), cell, Who::Named(f));
    }

    /// The needs of the calls checked, their types with every variable not of a signature: the
    /// top level of a program.
    pub(crate) fn top_needs(&self) -> Vec<crate::types::traits::Ob> {
        use crate::types::traits::{FREE, Ob, Want};
        let free = |t: &Ty| self.zonk(t).map_vars(&mut |k| Ty::Var(FREE + k));
        self.needs()
            .filter_map(|w| {
                let want = match &w.need {
                    Need::Trait(t) => Want::Trait(t.clone()),
                    Need::Compare => Want::Compare,
                    Need::Def(c) => Want::Def(c.clone()),
                    Need::Own(_) => return None,
                };
                Some(Ob { want, args: w.args.iter().map(free).collect(), cell: w.cell.clone(), who: w.who.clone() })
            })
            .collect()
    }

    /// Writes the types the check gives into the cells of `checked` and `nodes`; the last use of
    /// the check, whose variables the nodes' types keep (`Solved`) while what holds the nodes
    /// keeps what this gives.
    pub(crate) fn write_checked(&mut self) -> Recorded {
        self.write_checked_in(Vec::new())
    }

    /// `write_checked` for the bodies of a group of definitions, whose signatures' variables
    /// are `orders` (`generalize`).
    pub(crate) fn write_checked_in(&mut self, orders: Vec<Vec<u32>>) -> Recorded {
        self.write_told(&orders);
        for (c, t, body) in &self.checked {
            c.set(named_as_signature(self.zonk(t), orders.get(*body)));
        }
        if self.nodes.is_empty() {
            return Recorded::default();
        }
        let (mut vars, mut nodes) = (std::mem::take(&mut self.vars), std::mem::take(&mut self.nodes));
        vars.shrink_to_fit();
        nodes.shrink_to_fit();
        Recorded { _solved: Some(Solved::keep(vars, orders, nodes)) }
    }

    /// The types `ts` of a function's signature with their variables left made the type
    /// variables of the signature, by first appearance, and the variables made the signature's,
    /// in order.
    pub(crate) fn generalize(&self, ts: &[Ty]) -> (Vec<Ty>, Vec<u32>) {
        let zonked: Vec<Ty> = ts.iter().map(|t| self.zonk(t)).collect();
        let mut order: Vec<u32> = Vec::new();
        let out = zonked
            .iter()
            .map(|t| {
                t.map_vars(&mut |k| {
                    let i = order.iter().position(|o| *o == k).unwrap_or_else(|| {
                        order.push(k);
                        order.len() - 1
                    });
                    Ty::Var(i as u32)
                })
            })
            .collect();
        (out, order)
    }

    /// The type a local variable holds.
    pub(crate) fn local(&self, n: Name) -> Option<Ty> {
        self.locals.get(n)
    }

    pub(crate) fn bind_local(&mut self, n: Name, t: Ty) {
        self.locals.bind(n, t);
    }

    /// The type the function variable `n` holds, its type written as `t`: each `_` of it one
    /// type of the check's, the same at every place that reads `n`.
    pub(crate) fn fn_held(&mut self, n: Name, t: &Ty) -> Ty {
        self.local(n).unwrap_or_else(|| {
            let t = super::flow::fresh_vars(self, t);
            self.fns.insert((self.body, n));
            self.bind_local(n, t.clone());
            t
        })
    }

    /// Records in the call `c` of a `def`, of the signature `inst`, what the variables of its
    /// signature are there; not for a call of a function of the group checked (`own`), whose
    /// variables are the group's.
    pub(crate) fn record_instance(&mut self, c: &super::defs::Call, inst: &Inst, own: bool) {
        let n = inst.sig.vars();
        if self.record && !own && n > 0 {
            let ts = (0..n).map(|k| inst.ty(&Ty::Var(k)).into_owned()).collect();
            self.checked.push((c.types.clone(), Ty::Tuple(ts), self.body));
        }
    }

    /// Records in `cell` the type `t` a function variable bound there holds, where a part of it
    /// is the check's to give.
    pub(crate) fn record(&mut self, cell: &Cell, t: &Ty) {
        if self.record && t.has_vars() {
            self.nodes.push((cell.clone(), t.clone(), self.body));
        }
    }
}

/// The local variables bound and their types: the entries of `log` before `upto`, the latest
/// of a name the one it holds, then those of `parent` for the names `log` has none of.
#[derive(Default)]
pub(crate) struct Locals {
    log: Option<std::rc::Rc<std::cell::RefCell<LocalLog>>>,
    upto: u32,
    parent: Option<std::rc::Rc<Locals>>,
}

/// The bindings of local variables, only added to: the type of each, the numbers of each
/// name's, and the names in the order first bound with the number of that binding.
#[derive(Default)]
struct LocalLog {
    types: Vec<Ty>,
    at: crate::hash::FastMap<Name, Entries>,
    first: Vec<(Name, u32)>,
}

/// The numbers of the bindings of a name, in order.
enum Entries {
    One(u32),
    Many(Vec<u32>),
}

impl Entries {
    fn all(&self) -> &[u32] {
        match self {
            Entries::One(e) => std::slice::from_ref(e),
            Entries::Many(es) => es,
        }
    }
}

impl Locals {
    /// The variables as they are now, which later bindings do not change.
    fn snapshot(&self) -> Locals {
        Locals { log: self.log.clone(), upto: self.upto, parent: self.parent.clone() }
    }

    /// Variables that start as `self` and bind apart from it.
    fn child(self) -> Locals {
        Locals { log: Default::default(), upto: 0, parent: Some(std::rc::Rc::new(self)) }
    }

    fn get(&self, n: Name) -> Option<Ty> {
        let mut v = self;
        loop {
            if let Some(t) = v.own(n) {
                return Some(t);
            }
            v = v.parent.as_deref()?;
        }
    }

    fn own(&self, n: Name) -> Option<Ty> {
        let log = self.log.as_ref()?.borrow();
        let es = log.at.get(&n)?.all();
        let i = es.partition_point(|&e| e < self.upto);
        (i > 0).then(|| log.types[es[i - 1] as usize].clone())
    }

    fn bind(&mut self, n: Name, t: Ty) {
        let mut log = self.log.get_or_insert_with(Default::default).borrow_mut();
        debug_assert_eq!(log.types.len(), self.upto as usize, "a binding of local variables a later one was made on");
        let e = self.upto;
        log.types.push(t);
        match log.at.entry(n) {
            std::collections::hash_map::Entry::Occupied(mut o) => {
                let es = o.get_mut();
                match es {
                    Entries::One(d) => *es = Entries::Many(vec![*d, e]),
                    Entries::Many(v) => v.push(e),
                }
            }
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert(Entries::One(e));
                log.first.push((n, e));
            }
        }
        self.upto += 1;
    }

    /// The variables and their types, in the order first bound.
    pub(crate) fn iter(&self) -> Vec<(Name, Ty)> {
        let mut names = Vec::new();
        self.names(&mut names, &mut self.parent.as_ref().map(|_| Default::default()));
        names.into_iter().map(|n| (n, self.get(n).expect("a local variable bound"))).collect()
    }

    /// The names bound, in the order first bound, each once where `seen` is given.
    fn names(&self, out: &mut Vec<Name>, seen: &mut Option<rustc_hash::FxHashSet<Name>>) {
        if let Some(p) = &self.parent {
            p.names(out, seen);
        }
        let Some(log) = &self.log else { return };
        let log = log.borrow();
        let new = log.first.iter().take_while(|&&(_, e)| e < self.upto).map(|&(n, _)| n);
        match seen {
            Some(seen) => out.extend(new.filter(|&n| seen.insert(n))),
            None => out.extend(new),
        }
    }
}

/// Records in `lists` that what is numbered `n` waits on the variable `k`.
fn watch(lists: &mut Vec<Vec<u64>>, k: u32, n: u64) {
    let k = k as usize;
    if lists.len() <= k {
        lists.resize_with(k + 1, Vec::new);
    }
    lists[k].push(n);
}

/// A waiting junction's mark on a class of variables: its number, its `Junction::since`, and
/// whether it waits on the variable or only reads it.
#[derive(Clone, Copy)]
struct Mark {
    n: u64,
    since: u64,
    on: bool,
}

/// A list of marks in `Classes::items`, by its first and last item; `NONE` for none.
#[derive(Clone, Copy)]
struct List {
    head: u32,
    tail: u32,
}

const NONE: u32 = u32::MAX;

impl List {
    const EMPTY: List = List { head: NONE, tail: NONE };
}

/// A variable of `Classes` with marks or a class under it.
#[derive(Clone, Copy)]
struct Node {
    parent: u32,
    /// When it was linked under `parent`.
    joined: u64,
    /// When the variable its class stood for was last bound to another while it was a root.
    stamp: u64,
    /// At a root, the number of marks of its class, the marks, and the dirty junctions that
    /// wait on a variable of the class; at a root whose class was bound to a type that is no
    /// variable, `size` is `NONE`.
    size: u32,
    marks: List,
    alert: List,
}

/// The variables the waiting junctions read, in classes of those bound to one another
/// (`docs/infer-linear-design.md` 3.4): a variable bound to another links the smaller class
/// under the larger, so a mark is walked over O(log n) times. Not undone by `rollback`, so
/// only the bindings `wake` scanned join classes.
#[derive(Default)]
struct Classes {
    nodes: crate::hash::FastMap<u32, Node>,
    /// The items of every list, each with the next one.
    items: Vec<(Mark, u32)>,
    clock: u64,
    /// The junctions `settle` took since it last started, by when and number, each kept only
    /// while no later one has a number as large.
    tried: Vec<(u64, u64)>,
    /// When `settle` last started.
    began: u64,
    /// The junctions whose `generic` holds each variable.
    generic: crate::hash::FastMap<u32, List>,
}

impl Classes {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn root(&self, mut k: u32) -> u32 {
        while let Some(n) = self.nodes.get(&k).filter(|n| n.parent != NONE) {
            k = n.parent;
        }
        k
    }

    /// The root of the class of `k` where it has marks and is not bound to a type that is no
    /// variable.
    fn class(&self, mut k: u32) -> Option<u32> {
        loop {
            let n = self.nodes.get(&k)?;
            match n.parent {
                NONE => return (n.size != NONE).then_some(k),
                p => k = p,
            }
        }
    }

    fn push(items: &mut Vec<(Mark, u32)>, l: &mut List, m: Mark) {
        let i = items.len() as u32;
        items.push((m, NONE));
        match l.tail {
            NONE => l.head = i,
            t => items[t as usize].1 = i,
        }
        l.tail = i;
    }

    fn append(items: &mut [(Mark, u32)], l: &mut List, more: List) {
        match (l.tail, more.head) {
            (_, NONE) => {}
            (NONE, _) => *l = more,
            (t, _) => {
                items[t as usize].1 = more.head;
                l.tail = more.tail;
            }
        }
    }

    fn items(&self, l: List) -> impl Iterator<Item = Mark> + '_ {
        let mut i = l.head;
        std::iter::from_fn(move || {
            let (m, next) = *self.items.get(i as usize)?;
            i = next;
            Some(m)
        })
    }

    /// Puts `m` on the class of `k`; the root it is put at.
    fn mark(&mut self, k: u32, m: Mark) -> u32 {
        let r = self.root(k);
        let node = self.nodes.entry(r).or_insert(Node { parent: NONE, joined: 0, stamp: 0, size: 0, marks: List::EMPTY, alert: List::EMPTY });
        Self::push(&mut self.items, &mut node.marks, m);
        node.size += 1;
        r
    }

    /// Marks the junction `j` numbered `n` dirty on the classes of the variables it waits on.
    fn dirty(&mut self, n: u64, j: &mut Junction) {
        j.dirty = true;
        for &(k, on, _) in &j.read {
            let r = self.root(k);
            if on && let Some(node) = self.nodes.get_mut(&r).filter(|n| n.size != NONE) {
                Self::push(&mut self.items, &mut node.alert, Mark { n, since: j.since, on: false });
            }
        }
    }

    fn generic(&mut self, k: u32, n: u64, since: u64) {
        let l = self.generic.entry(k).or_insert(List::EMPTY);
        Self::push(&mut self.items, l, Mark { n, since, on: false });
    }

    /// The marks of the class whose root is `r`.
    fn marks(&self, r: u32) -> impl Iterator<Item = Mark> + '_ {
        self.items(self.nodes.get(&r).map_or(List::EMPTY, |n| n.marks))
    }

    /// Takes the dirty junctions of the class whose root is `r`.
    fn alerted(&mut self, r: u32) -> List {
        self.nodes.get_mut(&r).map_or(List::EMPTY, |n| std::mem::replace(&mut n.alert, List::EMPTY))
    }

    /// The marks of the class whose root is `r`, now bound to a type that is no variable.
    fn close(&mut self, r: u32) -> List {
        let node = self.nodes.get_mut(&r).expect("a class");
        node.size = NONE;
        node.alert = List::EMPTY;
        std::mem::replace(&mut node.marks, List::EMPTY)
    }

    /// Links the class whose root is `small` under the one whose root is `big`, at `t`.
    fn link(&mut self, small: u32, big: u32, t: u64) {
        let empty = Node { parent: NONE, joined: 0, stamp: 0, size: 0, marks: List::EMPTY, alert: List::EMPTY };
        let s = self.nodes.entry(small).or_insert(empty);
        let (size, marks, alert) = (s.size, s.marks, s.alert);
        (s.parent, s.joined, s.marks, s.alert) = (big, t, List::EMPTY, List::EMPTY);
        let b = self.nodes.entry(big).or_insert(empty);
        b.size += size;
        Self::append(&mut self.items, &mut b.marks, marks);
        Self::append(&mut self.items, &mut b.alert, alert);
    }

    /// When a variable of the class of the mark put at the root `at` at `since` was last
    /// bound to another, 0 for never.
    fn stamp(&self, mut at: u32, mut since: u64) -> u64 {
        let mut s = 0;
        while let Some(n) = self.nodes.get(&at) {
            if n.stamp > since {
                s = s.max(n.stamp);
            }
            if n.parent == NONE {
                break;
            }
            (at, since) = (n.parent, n.joined);
        }
        s
    }

    /// `settle` took the junction numbered `n`.
    fn tried(&mut self, n: u64) {
        let t = self.tick();
        while self.tried.last().is_some_and(|&(_, m)| m <= n) {
            self.tried.pop();
        }
        self.tried.push((t, n));
    }

    /// The largest number `settle` took after `t`.
    fn tried_after(&self, t: u64) -> Option<u64> {
        let i = self.tried.partition_point(|&(c, _)| c <= t);
        self.tried.get(i).map(|&(_, n)| n)
    }
}

/// For `k`, one `wake` found bound to another, the variable bound to the last variable
/// reached from it by such bindings, moving each one walked over on to it; they stay bound,
/// since no rollback goes below what `wake` scanned.
#[cold]
fn far(vars: &[Option<Ty>], renames: &[std::cell::Cell<u32>], k: u32) -> u32 {
    let to = |p: u32| match &vars[p as usize] {
        Some(Ty::Var(w)) => *w,
        _ => unreachable!("a variable bound to another"),
    };
    let next = |k: u32| renames.get(k as usize).map(std::cell::Cell::get).filter(|&p| p != NONE);
    let mut p = next(k).expect("a variable bound to another");
    while let Some(q) = next(to(p)) {
        p = q;
    }
    let mut k = k;
    while let Some(q) = next(k).filter(|&q| q != p) {
        renames[k as usize].set(p);
        k = to(q);
    }
    p
}

/// Whether `wake` found `k` bound to another variable (`far`).
#[inline]
fn jumps(renames: &[std::cell::Cell<u32>], k: u32) -> bool {
    renames.get(k as usize).is_some_and(|c| c.get() != NONE)
}

/// The variables written out so far by a run of `zonk_in`: none kept (`()`), or each bound one
/// by its number.
trait Written {
    fn get(&self, k: u32) -> Option<Ty>;
    fn put(&mut self, k: u32, t: &Ty);
}

impl Written for () {
    fn get(&self, _: u32) -> Option<Ty> {
        None
    }

    fn put(&mut self, _: u32, _: &Ty) {}
}

impl Written for crate::hash::FastMap<u32, Ty> {
    fn get(&self, k: u32) -> Option<Ty> {
        self.get(&k).cloned()
    }

    fn put(&mut self, k: u32, t: &Ty) {
        self.insert(k, t.clone());
    }
}

/// `t` with every variable `vars` binds written out.
fn zonk_in(vars: &[Option<Ty>], renames: &[std::cell::Cell<u32>], t: &Ty, memo: &mut impl Written) -> Ty {
    if !t.has_vars() {
        return t.clone();
    }
    if crate::interp::eval::stack_low() {
        return crate::interp::eval::on_new_stack(|| zonk_in(vars, renames, t, memo));
    }
    let mut zonk = |t: &Ty| zonk_in(vars, renames, t, memo);
    match t {
        Ty::Var(k) => match &vars[*k as usize] {
            Some(u) => match memo.get(*k) {
                Some(w) => w,
                None => {
                    let u = match u {
                        Ty::Var(w) if jumps(renames, *w) => vars[far(vars, renames, *w) as usize].as_ref().expect("a variable bound to another"),
                        u => u,
                    };
                    let w = zonk_in(vars, renames, u, memo);
                    memo.put(*k, &w);
                    w
                }
            },
            None => t.clone(),
        },
        Ty::Returned(t) => Ty::Returned(std::sync::Arc::new(zonk(t))),
        Ty::Fn(a, b) => Ty::func(zonk(a), zonk(b)),
        Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(zonk).collect()),
        Ty::Foreign(_, ts) if ts.is_empty() => t.clone(),
        Ty::Foreign(e, ts) => Ty::Foreign(*e, ts.iter().map(zonk).collect()),
        Ty::Sum(s) => Ty::Sum(std::sync::Arc::new(s.map(&mut |t, _| zonk(t)))),
        Ty::Rec(s) => Ty::Rec(std::sync::Arc::new(s.map(&mut |t, _| zonk(t)))),
        t => t.clone(),
    }
}

/// The types a check recorded on nodes, each with the body it is in, in the variables of the
/// check as it ended, written out only where one is read (`ast::Cell::ty`); and for the bodies
/// of definitions, the variables of each body's signature (`Infer::generalize`). It keeps those
/// whose types stay on cells of its nodes (`_deps`).
pub(crate) struct Solved {
    id: u32,
    vars: Vec<Option<Ty>>,
    /// The type each variable is bound to, written out once where first read, so types bound
    /// through chains of variables share their parts.
    out: Vec<OnceLock<Ty>>,
    orders: Vec<Vec<u32>>,
    nodes: Vec<(Cell, Ty, usize)>,
    _deps: Vec<Arc<Solved>>,
}

/// The types a check recorded on the nodes something holds, kept while it holds them;
/// comparisons do not look at them.
#[derive(Clone, Default)]
pub(crate) struct Recorded {
    _solved: Option<Arc<Solved>>,
}

impl Recorded {
    #[cfg(test)]
    pub(crate) fn watch(&self) -> Option<std::sync::Weak<Solved>> {
        self._solved.as_ref().map(Arc::downgrade)
    }
}

impl PartialEq for Recorded {
    fn eq(&self, _: &Recorded) -> bool {
        true
    }
}

impl std::fmt::Debug for Recorded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Recorded")
    }
}

/// The `Solved` alive, by number in increasing order, and the last number given.
struct Live {
    last: u32,
    all: Vec<(u32, std::sync::Weak<Solved>)>,
}

impl Live {
    fn get(&self, id: u32) -> Option<Arc<Solved>> {
        let i = self.all.binary_search_by_key(&id, |e| e.0).ok()?;
        self.all[i].1.upgrade()
    }
}

static LIVE: std::sync::Mutex<Live> = std::sync::Mutex::new(Live { last: 0, all: Vec::new() });

fn live() -> std::sync::MutexGuard<'static, Live> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drop for Solved {
    fn drop(&mut self) {
        crate::interp::live::freed(crate::interp::live::Kind::Solved);
        let mut live = live();
        if let Ok(i) = live.all.binary_search_by_key(&self.id, |e| e.0) {
            live.all.remove(i);
        }
    }
}

impl Solved {
    /// The types of `nodes`, recorded on each cell that no `Solved` alive records a type on,
    /// and kept with those that do.
    fn keep(vars: Vec<Option<Ty>>, orders: Vec<Vec<u32>>, nodes: Vec<(Cell, Ty, usize)>) -> Arc<Solved> {
        // Held throughout so claims do not race; an `Arc` taken here goes into `deps`, since
        // dropping the last one would lock again.
        let mut live = live();
        live.last += 1;
        let id = live.last;
        crate::interp::live::made(crate::interp::live::Kind::Solved);
        let mut deps: Vec<Arc<Solved>> = Vec::new();
        for (i, (c, ..)) in nodes.iter().enumerate() {
            let mut was = 0;
            while let Err(now) = c.set_ty(was, Solved::at(id, i)) {
                let k = (now >> 32) as u32;
                if k == id || deps.iter().any(|d| d.id == k) {
                    break;
                }
                match live.get(k) {
                    Some(s) => {
                        deps.push(s);
                        break;
                    }
                    None => was = now,
                }
            }
        }
        let out = (0..vars.len()).map(|_| OnceLock::new()).collect();
        let s = Arc::new(Solved { id, vars, out, orders, nodes, _deps: deps });
        live.all.push((id, Arc::downgrade(&s)));
        s
    }

    /// Where the type `i` of the `Solved` numbered `id` is, as a cell records it.
    fn at(id: u32, i: usize) -> u64 {
        (u64::from(id) << 32) | i as u64
    }

    /// The type a cell records at `at`, written out; `None` for 0, no type, and for a
    /// `Solved` no longer alive.
    pub(crate) fn written_at(at: u64) -> Option<Ty> {
        if at == 0 {
            return None;
        }
        let s = live().get((at >> 32) as u32)?;
        let (_, t, body) = &s.nodes[at as u32 as usize];
        Some(s.written(t, *body))
    }

    /// `t`, of the body at `body`, written out (`named_as_signature`).
    fn written(&self, t: &Ty, body: usize) -> Ty {
        named_as_signature(self.write(t), self.orders.get(body))
    }

    /// `t` with every variable bound written out.
    fn write(&self, t: &Ty) -> Ty {
        if !t.has_vars() {
            return t.clone();
        }
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.write(t));
        }
        match t {
            Ty::Var(k) => match &self.vars[*k as usize] {
                Some(u) => self.out[*k as usize].get_or_init(|| self.write(u)).clone(),
                None => t.clone(),
            },
            Ty::Returned(x) => Ty::Returned(Arc::new(self.write(x))),
            Ty::Fn(a, b) => Ty::func(self.write(a), self.write(b)),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.write(t)).collect()),
            Ty::Foreign(e, ts) => Ty::Foreign(*e, ts.iter().map(|t| self.write(t)).collect()),
            Ty::Sum(s) => Ty::Sum(Arc::new(s.map(&mut |t, _| self.write(t)))),
            Ty::Rec(s) => Ty::Rec(Arc::new(s.map(&mut |t, _| self.write(t)))),
            t => t.clone(),
        }
    }
}

/// `t`, written out, with the variables of the signature whose variables are `order` as the
/// signature names them, the others after them by first appearance; as it is without `order`.
fn named_as_signature(t: Ty, order: Option<&Vec<u32>>) -> Ty {
    let Some(order) = order else { return t };
    let mut more: Vec<u32> = Vec::new();
    t.map_vars(&mut |v| {
        let i = order.iter().position(|o| *o == v).unwrap_or_else(|| {
            order.len() + more.iter().position(|o| *o == v).unwrap_or_else(|| {
                more.push(v);
                more.len() - 1
            })
        });
        Ty::Var(i as u32)
    })
}

/// A signature at a call: its type variables made fresh variables of the check.
pub(crate) struct Inst<'s> {
    pub(crate) sig: &'s Sig,
    base: Option<u32>,
}

impl<'s> Inst<'s> {
    /// The signature `s` taken as it is, its variables those of the check.
    pub(crate) fn plain(s: &'s Sig) -> Inst<'s> {
        Inst { sig: s, base: None }
    }

    /// The variables of the check that stand for those of the signature.
    pub(crate) fn vars(&self) -> std::ops::Range<u32> {
        self.base.map_or(0..0, |b| b..b + self.sig.vars())
    }

    /// The type `t` of the signature at the call.
    pub(crate) fn ty<'t>(&self, t: &'t Ty) -> Cow<'t, Ty> {
        match self.base {
            None => Cow::Borrowed(t),
            Some(b) => Cow::Owned(t.map_vars(&mut |k| Ty::Var(b + k))),
        }
    }

    pub(crate) fn result(&self) -> Cow<'_, Ty> {
        self.ty(&self.sig.result)
    }

    pub(crate) fn last(&self) -> Option<Cow<'_, Ty>> {
        self.sig.last.as_ref().map(|i| self.ty(&i.ty))
    }
}

/// The error `e` of a check inside the bodies of the `@inline` calls `inside` (outermost
/// first), told where they are put in place, those of `active` aside, whose check says it; a
/// call written with an operator (written as empty) is not told.
pub(crate) fn within(inside: &[Expanding], active: &[Expanding], e: String) -> String {
    let (inside, active) = (shown_calls(inside), shown_calls(active));
    let k = inside.iter().zip(&active).take_while(|(a, b)| a == b).count();
    inside[k..].iter().rev().filter(|n| !n.is_empty()).fold(e, |e, n| format!("in @inline {n}: {e}"))
}

/// An `@inline` call whose body put in place is checked; none for one written with an operator,
/// which errors name by its operands.
pub(crate) type Expanding<'a> = Option<&'a super::ast::Pipe>;

/// The calls `calls` as written, empty for none.
fn shown_calls(calls: &[Expanding]) -> Vec<String> {
    calls.iter().map(|c| c.map_or_else(String::new, super::ast::show)).collect()
}

/// What a site is named in errors, made where one needs it.
type What<'a> = std::rc::Rc<dyn Fn() -> String + 'a>;

/// The site a junction is decided at, as `Infer::junction` met it.
#[derive(Clone)]
struct Site<'a> {
    kind: Kind,
    g: Ty,
    p: Ty,
    r: Ty,
    generic: std::ops::Range<u32>,
    what: What<'a>,
    whole: Option<Ty>,
    equal: bool,
}

/// The error that the `@convert`s `ns` are equally specific from `g` to `p`.
fn converts_alike(ns: &[crate::sym::Sym], g: &Ty, p: &Ty) -> String {
    format!("@convert {} all make {g} {p}: keep one", ns.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", "))
}
