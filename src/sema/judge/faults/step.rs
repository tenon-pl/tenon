//! A step that the value before it does not go to.

use super::words::*;
use super::*;

impl<'a> Faults<'_, 'a> {
    /// What the step `n` takes and its signature; in the type variables of its value where that has any,
    /// `open`.
    pub(super) fn step_takes(&mut self, n: &Node<'a>, readers: &[Reader], open: bool) -> (String, String) {
        let name = self.step_name(n);
        let ts: Vec<Ty> = readers.iter().map(|r| self.ty(r.takes)).collect();
        if let ([t], Some((f, args))) = (&ts[..], call(n.p).filter(|(f, _)| !operator(f))) {
            let s = self.sig(f);
            let left: Vec<&Param> = s.params.iter().chain(&s.last).skip(written(args).len()).collect();
            let shown = |p: &Param, t: &Ty| if open && p.ty.has_vars() { Param { ty: t.clone(), ..p.clone() } } else { param_at(p, t) }.to_string();
            let takes = match (&left[..], t) {
                ([p], t) => shown(p, t),
                (ps, Ty::Tuple(ts)) if ps.len() == ts.len() => format!("({})", ps.iter().zip(ts.iter()).map(|(p, t)| shown(p, t)).collect::<Vec<_>>().join(", ")),
                _ => t.to_string(),
            };
            return (format!("{name} takes {takes}"), format!(": {s}"));
        }
        if ts.iter().all(|t| *t == ts[0]) {
            return (format!("{name} takes {}", ts[0]), String::new());
        }
        let whose = self.text.readers(n);
        let each = whose.iter().zip(&ts).map(|(q, t)| format!("{} takes {t}", self.step_name(q))).collect();
        (format!("in {name}: {}", listed(each, ", ")), String::new())
    }

    /// The step `n` is given a value of type `from` that no junction hands it.
    pub(super) fn step(&mut self, n: &Node<'a>, from: T, readers: &[Reader]) -> String {
        // An unknown value is of the type its step takes.
        let from = match (readers, self.ty(from)) {
            ([r], Ty::Var(_)) if self.holds_itself(n.i, from, r.takes).is_none() => r.takes,
            _ => from,
        };
        let g = self.ty(from);
        let (takes, sig) = self.step_takes(n, readers, g.has_vars());
        let itself = readers.iter().find_map(|r| self.holds_itself(n.i, from, r.takes));
        if matches!(g, Ty::Fn(..))
            && let Ok(q) = self.text.previous(n)
        {
            return format!("{takes}; {}{}{}", self.gives(&q, &g), self.text.unfilled(&q), itself.unwrap_or_default());
        }
        if let Some(itself) = itself {
            return format!("{takes}; here it gets {}{itself}", what(&g));
        }
        let (mut as_is, mut write) = (true, String::new());
        for r in readers {
            let t = self.ty(r.takes);
            if r.equal && !unifiable(&g, &t) && fits(&g, &t) {
                write = format!("; write a value of type {t}");
            }
            as_is &= if r.equal { unifiable(&g, &t) } else { fits(&g, &t) };
        }
        let none = match !g.no_result() && (self.roles.junctions.is_empty() || as_is) {
            true => " (no @junction here hands it the value it reads)",
            false => "",
        };
        let step = self.untyped(n.i, n.p).filter(|x| self.text.read(x)).map_or_else(String::new, |x| self.as_step(x));
        format!("{takes}; here it gets {}{sig}{none}{write}{step}", what(&g))
    }
}
