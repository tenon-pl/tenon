//! The core as text, for messages and for reading it: `v3` is the variable 3; the
//! dictionaries are left out.

use super::*;
use std::fmt::{Display, Formatter, Result};

struct List<'t, T>(&'t [T], &'static str);

impl<T: Display> Display for List<'_, T> {
    fn fmt(&self, f: &mut Formatter) -> Result {
        for (i, t) in self.0.iter().enumerate() {
            write!(f, "{}{t}", if i > 0 { self.1 } else { "" })?;
        }
        Ok(())
    }
}

impl Display for Term {
    fn fmt(&self, f: &mut Formatter) -> Result {
        if crate::interp::eval::stack_low() {
            return crate::interp::eval::on_new_stack(|| self.fmt(f));
        }
        let names = |vs: &[VarId]| vs.iter().map(|v| format!("v{v}")).collect::<Vec<_>>().join(" ");
        match &self.kind {
            Kind::Var(v) => write!(f, "v{v}"),
            Kind::Global(i) => f.write_str(&crate::interp::vars::var(*i).shown()),
            Kind::Lit(l) => f.write_str(&crate::parse::lexer::shown_literal(l.written())),
            Kind::Call(c) if c.types.is_empty() => write!(f, "{}({})", c.callee.name(), List(&c.args, ", ")),
            Kind::Call(c) => write!(f, "{}<{}>({})", c.callee.name(), List(&c.types, ", "), List(&c.args, ", ")),
            Kind::Apply(g, args) => write!(f, "({g})({})", List(args, ", ")),
            Kind::Fn(g) => {
                let holds = if g.holds == Holds::Shares { "&" } else { "" };
                write!(f, "fn[{holds}{}]({}){{ {} }}", names(&g.uses.list), names(&g.params), g.body)
            }
            Kind::Tuple(ts) => write!(f, "({})", List(ts, ", ")),
            Kind::Case(c) => {
                write!(f, "case {} {{", c.of)?;
                for a in &c.arms {
                    write!(f, " {}", a.shape)?;
                    if let Some(v) = a.bind {
                        write!(f, " v{v}")?;
                    }
                    write!(f, " -> {};", a.body)?;
                }
                f.write_str(" }")
            }
            Kind::Block(ss, t) => {
                f.write_str("{ ")?;
                for s in ss {
                    match s {
                        Stmt::Let(v, t) => write!(f, "v{v}:{} = {t}; ", t.ty)?,
                        Stmt::Global(i, t) => write!(f, "{} := {t}; ", crate::interp::vars::var(*i).shown())?,
                        Stmt::Unpack(vs, t) => write!(f, "({}) = {t}; ", vs.iter().map(|v| v.map_or("_".into(), |v| format!("v{v}"))).collect::<Vec<_>>().join(", "))?,
                        Stmt::Do(t) => write!(f, "do {t}; ")?,
                    }
                }
                match t {
                    Some(t) => write!(f, "{t} }}"),
                    None => f.write_str("}"),
                }
            }
            Kind::Scope(t) => write!(f, "scope {{ {t} }}"),
            Kind::Later(n) => write!(f, "later {n}"),
        }
    }
}
