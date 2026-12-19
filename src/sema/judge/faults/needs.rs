//! An implementation that is needed and there is none of.

use super::words::*;
use super::*;

impl<'a> Faults<'_, 'a> {
    /// The first implementation that what is read needs and there is none of.
    pub(in crate::sema::judge) fn unmet(&mut self) -> Option<CheckError> {
        let mut open = None;
        for k in 0..self.j.own.len().max(1) {
            for (mut ob, n) in self.j.obligations(self.s, k).into_iter().zip(self.j.codes[k].asked.iter().copied()) {
                if missing(&ob).is_ok() {
                    continue;
                }
                if let (None, [t @ Ty::Fn(..)], Some(v)) = (self.j.needs[n].0, &ob.args[..], self.text.value()) {
                    return Some(CheckError::about(place_of(&v), self.unshown(&v, t)));
                }
                if let ((None, Need::Trait(_, t, _), _), true) = (&self.j.needs[n], ob.args[0].has_vars())
                    && let Some(v) = self.text.value()
                {
                    return Some(CheckError::about(place_of(&v), self.untold_value(&v, *t)));
                }
                let (i, who, part) = self.who(n);
                ob.who = crate::types::traits::Who::Text(who.into());
                // A message that names an argument is about it.
                let e = missing(&ob).err()?.moved(part.as_ref());
                let e = match i.and_then(|i| self.part_has(i, &ob)) {
                    // In place of what `missing` says to do after `has no TRAIT`.
                    Some(hint) => e.map(|e| {
                        let (what, lacks) = e.rsplit_once(" has no ").unwrap_or((&e, ""));
                        format!("{what} has no {}{hint}", lacks.split(':').next().unwrap_or_default())
                    }),
                    None => e,
                };
                let e = match self.j.own.get(k) {
                    Some(o) => e.map(|e| format!("{}: {e}", o.def.what)),
                    None => e,
                };
                // A type that has no implementation says more than one nothing tells.
                if !ob.args.iter().any(|t| t.has_vars() && !matches!(t, Ty::Fn(..))) {
                    return Some(e);
                }
                open.get_or_insert(e);
            }
        }
        open
    }

    /// The call whose need is at `n` in `Judge::needs`, and how messages name it.
    /// A message that names one argument of the call, or the value of the program, is about it:
    /// where that is written comes last.
    pub(in crate::sema::judge) fn who(&self, n: usize) -> (Option<u32>, String, Option<crate::parse::source::Written>) {
        let (cell, need, _) = &self.j.needs[n];
        let Some(cell) = cell else {
            let v = self.text.value();
            return (None, v.as_ref().map_or_else(String::new, |n| self.value_of(n)), v.as_ref().and_then(place_of).cloned());
        };
        let full = |f: &Full| crate::parse::names::shown(f.module, f.name);
        let named = match need {
            Need::Trait(_, _, f) | Need::Compare(_, f) => full(f),
            Need::Def(c, _) => c.def.shown(),
            Need::Own(k) => full(&self.j.own[*k].full),
            Need::Role(d, _) => d.shown(),
        };
        let its = |p: &Pipe| call(p).is_some_and(|(_, args)| std::ptr::eq(&args.cell, *cell));
        let Some(i) = self.text.search(&mut |p| its(p)) else { return (None, named, None) };
        let p = self.text.node(i).p;
        let (f, args) = call(p).expect("a call");
        // The name of the function where the call is written in parentheses.
        let head = || p.at().and_then(|w| w.group_part(&[0])).filter(|w| w.as_str().rsplit('.').next() == Some(sig(f).name.as_str()));
        let each = match f {
            // An infix expression starts where its first operand is written.
            f if operator(f) => return (Some(i), show_expr(p, 0), args.get(1).and(args.first()).and_then(Pipe::at).cloned()),
            Fun::Builtin(b) if let Some(each) = b.sig.each() => b.sig.wheres.iter().filter(|(k, _)| *k == each).count(),
            _ => return (Some(i), named, head()),
        };
        // Those for the arguments that each have a type of their own come last, in their order.
        let s = sig(f);
        let before = self.j.needs[..n].iter().filter(|(c, ..)| c.is_some_and(|c| std::ptr::eq(c, *cell))).count();
        let Some(k) = before.checked_sub(s.wheres.len() - each) else { return (Some(i), named, head()) };
        let (of, at) = match args.get(k / each + s.params.len() - 1) {
            Some(a) => (stage(a), a.at().cloned()),
            None if matches!(self.text.previous(&self.text.node(i)), Err(false)) => return (Some(i), named, head()),
            None => ("the previous step's output".into(), None),
        };
        (Some(i), format!("{named} writes {of}"), at)
    }

    /// Where the operands of the operator at `i` are of a type that has not what it needs, `ob`, and the
    /// one type in that has.
    pub(super) fn part_has(&mut self, i: u32, ob: &Ob) -> Option<String> {
        let n = self.text.node(i);
        call(n.p).filter(|(f, _)| operator(f) && alike(sig(f)))?;
        let tr = match &ob.want {
            Want::Trait(t) => t.clone(),
            Want::Compare => core(Core::Eq)?,
            Want::Def(w) => w.get().first()?.1.clone(),
        };
        let t = ob.args.first()?;
        let x = match t {
            Ty::Foreign(_, ts) if ts.len() == 1 => &ts[0],
            Ty::Sum(s) | Ty::Rec(s) if s.args.len() == 1 => &s.args[0],
            _ => return None,
        };
        if find(&tr, t).is_some() || find(&tr, x).is_none() {
            return None;
        }
        let hint = self.hint(&self.text.part(&n, 0)?, t, x).unwrap_or_default();
        Some(format!(", though {x} has{hint}"))
    }
}

/// Where the node `n` is written, or the innermost node around it that is.
pub(super) fn place_of<'a>(n: &Node<'a>) -> Option<&'a crate::parse::source::Written> {
    n.p.at().or_else(|| n.up.iter().rev().find_map(|(_, p, _)| p.at()))
}
