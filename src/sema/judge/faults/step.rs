//! A step that the value before it does not go to.

use super::words::*;
use super::*;

impl<'a> Faults<'_, 'a> {
    /// What the step `n` takes and its signature; in the type variables of its value where that has any,
    /// `open`.
    pub(super) fn step_takes(&mut self, n: &Node<'a>, readers: &[Reader], open: bool) -> (String, String) {
        let name = self.step_name(n);
        let ts: Vec<Ty> = readers.iter().map(|r| self.ty(r.takes)).collect();
        if let ([r], Some(f)) = (readers, call(n.p).and_then(|(f, _)| open_field(f)))
            && matches!(self.ty(r.takes), Ty::Var(_))
        {
            return (f.said(), String::new());
        }
        if let ([t], Some((f, args))) = (&ts[..], call(n.p).filter(|(f, _)| !operator(f))) {
            let s = self.sig(f);
            let left = self.lacked(&s, f, args);
            let shown = |p: &Param, t: &Ty| if open && p.ty.has_vars() || open_field(f).is_some() { Param { ty: t.clone(), ..p.clone() } } else { param_at(p, t) }.to_string();
            let takes = match (&left[..], t) {
                ([p], t) => shown(p, t),
                (ps, Ty::Tuple(ts)) if ps.len() == ts.len() => format!("({})", ps.iter().zip(ts.iter()).map(|(p, t)| shown(p, t)).collect::<Vec<_>>().join(", ")),
                _ => t.to_string(),
            };
            let sig = if changes(f).is_some() || open_field(f).is_some() { String::new() } else { format!(": {s}") };
            return (format!("{name} takes {takes}"), sig);
        }
        if ts.iter().all(|t| *t == ts[0]) {
            return (format!("{name} takes {}", ts[0]), String::new());
        }
        let whose = self.text.readers(n);
        let each = whose.iter().zip(&ts).map(|(q, t)| format!("{} takes {t}", self.step_name(q))).collect();
        (format!("in {name}: {}", listed(each, ", ")), String::new())
    }

    /// The step `n` is given a value of type `from` that does not go to it: no junction hands it over, or, where
    /// the step has no result, it is of another type.
    pub(super) fn step(&mut self, n: &Node<'a>, from: T, readers: &[Reader]) -> String {
        // An unknown value is of the type its step takes.
        let from = match (readers, self.ty(from)) {
            ([r], Ty::Var(_)) if self.holds_itself(n.i, from, r.takes).is_none() => r.takes,
            _ => from,
        };
        let g = self.ty(from);
        if let Some(text) = call(n.p).and_then(|(f, _)| sums::not_in_every_tag(f, &g)) {
            return text;
        }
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
        if let ([r], Some((f, args))) = (readers, call(n.p)) {
            let w = self.ty(r.takes);
            if let Some(text) = self.branches(f, args, &g, &w) {
                return text;
            }
        }
        let (mut as_is, mut write) = (true, String::new());
        for r in readers {
            let t = self.ty(r.takes);
            if r.equal && !unifiable(&g, &t) && fits(&g, &t) {
                write = format!("; write a value of type {t}");
            }
            as_is &= !self.s.types.barred(from, r.takes) && if r.equal { unifiable(&g, &t) } else { fits(&g, &t) };
        }
        let untyped = self.untyped(n.i, n.p).filter(|x| self.text.read(x));
        let as_written = self.no_result(n);
        if as_is && !as_written && !g.no_result() {
            let role = self.text.own(n.i).is_some_and(|o| o.def.what.starts_with("def @junction") || o.def.what.starts_with("def @convert"));
            return match (untyped, role) {
                (Some(x), _) => {
                    let x = slot(x);
                    format!("{x} alone as a step is a function where no type is written for it, and no @junction hands it the value before it: write {x}:TYPE")
                }
                (None, true) => format!("{takes}, but a step in the body of a @junction or a @convert is not handed the value before it: write it as an argument"),
                (None, false) => {
                    let g = if self.s.types.among(from).is_some() { " fits".into() } else { format!(", {}, fits", what(&g)) };
                    format!("{takes}; the value before it{g}, but no @junction here hands it on: define or import one, as in (def @junction (apply step x) (step x))")
                }
            };
        }
        let none = match (readers, !as_written && !g.no_result() && self.roles.junctions.is_empty()) {
            (_, true) => " (no @junction here hands a step the value before it)",
            ([_], false) => "",
            _ => ", which no @junction makes a value that goes to all of them",
        };
        let step = untyped.map_or_else(String::new, |x| self.as_step(x));
        format!("{takes}; here it gets {}{sig}{none}{write}{step}", what(&g))
    }

    /// `f` is a `case` on a `g`, and a branch that gives what its tag carries gives another type there
    /// than the others, which make it one on a `w`.
    pub(super) fn branches(&self, f: &Fun, args: &Args, g: &Ty, w: &Ty) -> Option<String> {
        let (cases, s) = (cases(f)?, sig(f));
        let (Ty::Sum(of), Ty::Sum(gs), Ty::Sum(ws)) = (&s.last.as_ref().or(s.params.last())?.ty, g, w) else { return None };
        if of.def != gs.def || of.def != ws.def {
            return None;
        }
        let carried = args.iter().zip(&cases.branches).zip(&s.params).find_map(|((p, b), q)| {
            let Pipe::Seq(ps) = p else { return None };
            let [Pipe::Bind(x, v, ..), Pipe::Var(y, _)] = &ps[..] else { return None };
            (b.binds && x == y && is_given(v)).then(|| q.ty.one_param().map(|(a, _)| a.clone()))?
        })?;
        let Ty::Var(_) = carried else { return None };
        let k = of.args.iter().position(|t| *t == carried)?;
        let (g, w) = (&gs.args[k], &ws.args[k]);
        (!unifiable(g, w)).then(|| format!("the branches of case give {g} and {w}"))
    }
}
