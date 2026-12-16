//! Whether a call of a function may read a global variable, for the reads lowering takes out of
//! their variable (`ir::take`).

use super::draft::Draft;
use super::*;
use crate::interp::eval::{on_new_stack, stack_low};

/// What the body of a function does itself: whether it reads a global variable or runs code it
/// cannot name, and the functions it calls by name.
#[derive(Default)]
pub(crate) struct Reads {
    any: bool,
    calls: Vec<Arc<Def>>,
}

/// The functions called keep reads of their own.
impl Drop for Reads {
    fn drop(&mut self) {
        crate::interp::eval::drop_deep(&mut self.calls, Vec::new);
    }
}

impl Reads {
    fn of(draft: &Draft) -> Reads {
        let mut r = Reads::default();
        r.term(&mut draft.body.term(&draft.types));
        r
    }

    /// Code it cannot name: a function value applied, one passed that is not written there, or a
    /// method of a trait whose methods are not all `@pure`.
    fn term(&mut self, t: &mut Term) {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        match &t.kind {
            Kind::Global(_) | Kind::Apply(..) => self.any = true,
            Kind::Call(c) => {
                self.any |= c.args.iter().any(|a| matches!(a.ty, Ty::Fn(..)) && !matches!(a.kind, Kind::Fn(_)));
                match &c.callee {
                    Callee::Def(d) => self.calls.push(d.clone()),
                    Callee::Builtin(b) => self.any |= !b.sig.wheres.iter().all(|(_, tr)| crate::ir::pure_trait(tr.full_name())),
                    Callee::Join(r, _) | Callee::Convert(r) => self.calls.push(r.call.def.clone()),
                    Callee::Same(_) => {}
                    Callee::Inline(_) => self.any = true,
                }
            }
            _ => {}
        }
        uses::parts(&mut t.kind, &mut |t| self.term(t));
    }
}

/// Whether a call of `d`, in the program whose functions are `defs`, may read a global variable:
/// its body or that of a function it calls does (`Reads`), each call running the definition now
/// in its place.
pub(crate) fn may_read(defs: &[Arc<Def>], d: &Arc<Def>) -> bool {
    let mut seen = rustc_hash::FxHashSet::default();
    let mut left = vec![d.clone()];
    while let Some(d) = left.pop() {
        let d = match d.open && d.inline {
            true => d.real.get().unwrap_or(&d).clone(),
            false => defs.get(d.slot.filter(|_| d.late()).unwrap_or(usize::MAX)).filter(|l| l.name == d.name && l.module == d.module).unwrap_or(&d).clone(),
        };
        if !seen.insert(Arc::as_ptr(&d) as usize) {
            continue;
        }
        let Some(draft) = d.wheres.1.get() else { return true };
        let r = draft.reads.get_or_init(|| Reads::of(draft));
        if r.any {
            return true;
        }
        left.extend(r.calls.iter().cloned());
    }
    false
}
