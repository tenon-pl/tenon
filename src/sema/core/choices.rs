//! The `@junction` and the `@convert` taken at each site of checked code, chosen once more on its final
//! types from all the definitions that count there.

use super::draft::{TopDraft, item, layer};
use super::pick::{self, Pick};
use super::uses::parts_of;
use super::*;
use crate::hash::FastMap;
use crate::interp::eval::{on_new_stack, stack_low};
use crate::parse::source::Written;
use crate::sema::defs::Role;
use crate::sema::program::Compiled;
use crate::sema::roles::Counted;
use crate::sym::Full;

/// A site where not the definition taken is the one to take.
pub(crate) struct Other {
    pub(crate) at: Option<Written>,
    pub(crate) role: Role,
    pub(crate) taken: Full,
    /// The one to take, several that fit alike, or none.
    pub(crate) fits: Vec<Full>,
    #[cfg(debug_assertions)]
    pub(crate) site: String,
}

type Found = Result<Option<Other>, String>;

/// The first such site in the body of `d`, whose program defines `defs`, where `roles` count.
pub(crate) fn of_def(defs: &[Arc<Def>], d: &Arc<Def>, roles: &[Counted], inlines: &Inlines) -> Found {
    Ok(of_code(&layer(defs, d, inlines)?, roles))
}

/// The top-level steps of `c` as checked last.
pub(crate) struct Steps<'c> {
    c: &'c Compiled,
    drafts: Vec<Arc<TopDraft>>,
    items: FastMap<usize, (usize, usize)>,
}

impl<'c> Steps<'c> {
    pub(crate) fn new(c: &'c Compiled) -> Steps<'c> {
        let drafts = c.drafts.all();
        let items = drafts.iter().enumerate().flat_map(|(k, d)| d.items.iter().enumerate().map(move |(i, t)| (t.at, (k, i)))).collect();
        Steps { c, drafts, items }
    }

    /// The first such site in the step `p` of the module `module`, where `roles` count.
    pub(crate) fn find(&self, p: &Arc<Pipe>, module: Sym, roles: &[Counted], inlines: &Inlines) -> Found {
        let Some(&(k, i)) = self.items.get(&(Arc::as_ptr(p) as usize)) else { return Ok(None) };
        Ok(of_code(&item(&self.c.defs, &self.drafts[k], i, p, module, inlines)?, roles))
    }
}

fn of_code(c: &Code, roles: &[Counted]) -> Option<Other> {
    of_term(&Sites { c, roles }, &c.body, None)
}

struct Sites<'c> {
    c: &'c Code,
    roles: &'c [Counted],
}

/// `of_code` in `t`, `at` the innermost place around it.
fn of_term(s: &Sites<'_>, t: &Term, at: Option<&Written>) -> Option<Other> {
    if stack_low() {
        return on_new_stack(|| of_term(s, t, at));
    }
    let at = t.from.and_then(|n| s.c.nodes[n as usize].at()).or(at);
    if let Kind::Call(c) = &t.kind {
        let wrong = match &c.callee {
            Callee::Join(r, _) => s.joins(r, c),
            Callee::Convert(r) => match &c.args[..] {
                [x] => s.converts(r, &x.ty, &t.ty),
                _ => None,
            },
            _ => None,
        };
        if let Some((role, taken, fits)) = wrong {
            return Some(Other {
                at: at.cloned(),
                role,
                taken,
                fits,
                #[cfg(debug_assertions)]
                site: t.to_string(),
            });
        }
    }
    let mut found = None;
    parts_of(&t.kind, &mut |t| {
        if found.is_none() {
            found = of_term(s, t, at);
        }
    });
    found
}

type Wrong = Option<(Role, Full, Vec<Full>)>;

impl Sites<'_> {
    fn converts(&self, r: &RoleCall, from: &Ty, to: &Ty) -> Wrong {
        let (from, to) = (known(from, self.c.tys), known(to, self.c.tys));
        if unreached(&from) || unreached(&to) {
            return None;
        }
        let fits = match pick::convert(self.roles, &from, &to) {
            Pick::One(d) if d.full() == r.def.full() => return None,
            Pick::One(d) => vec![d.full()],
            Pick::Zero => Vec::new(),
            Pick::Many(ns) => ns,
        };
        Some((Role::Convert, r.def.full(), fits))
    }

    fn joins(&self, r: &RoleCall, c: &Call) -> Wrong {
        let [step, x] = &c.args[..] else { return None };
        let Kind::Fn(f) = &step.kind else { return None };
        let [v] = &f.params[..] else { return None };
        // The type the step takes is past the `@convert` it starts with.
        let convert = match &f.body.kind {
            Kind::Block(ss, _) => match ss.first() {
                Some(Stmt::Let(_, t)) => match &t.kind {
                    Kind::Call(k) if matches!(&k.args[..], [a] if matches!(a.kind, Kind::Var(w) if w == *v)) => match &k.callee {
                        Callee::Convert(r) => Some((r, &t.ty)),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        let known = |t: &Ty| known(t, self.c.tys);
        let takes = known(convert.map_or(&self.c.vars[*v as usize].ty, |(_, t)| t));
        let (gives, given) = (known(&f.body.ty), known(&x.ty));
        if unreached(&given) || unreached(&takes) || unreached(&gives) || gives == Ty::Nothing {
            return None;
        }
        match pick::junction(self.roles, &given, &takes, &gives) {
            Pick::One(j) => {
                if j.junction.full() != r.def.full() {
                    return Some((Role::Junction, r.def.full(), vec![j.junction.full()]));
                }
                let (now, was) = (j.convert.map(|d| d.full()), convert.map(|(r, _)| r.def.full()));
                (now != was).then(|| (Role::Convert, was.or(now).expect("a conversion"), now.into_iter().collect()))
            }
            Pick::Zero => Some((Role::Junction, r.def.full(), Vec::new())),
            Pick::Many(ns) => match (convert, ns.contains(&r.def.full())) {
                (Some((c, _)), false) => Some((Role::Convert, c.def.full(), ns)),
                _ => Some((Role::Junction, r.def.full(), ns)),
            },
        }
    }
}

fn unreached(t: &Ty) -> bool {
    t.holds_var(1 << 20)
}
