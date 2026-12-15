//! What writes a `Code`: its variables, and the definitions its calls go to.

use super::uses::uses;
use super::*;
use crate::sema::defs::Call as DefCall;

type R<T> = Result<T, String>;

pub(super) struct Writer<'c> {
    pub(super) defs: &'c [Arc<Def>],
    pub(super) inlines: &'c Inlines,
    tys: u32,
    pub(super) vars: Vec<Var>,
    /// Those of the function, which come first in `vars`.
    pub(super) params: Vec<VarId>,
    nodes: Vec<Pipe>,
    /// How many assignments to global variables, and calls of function values, which may hold
    /// one, no scope written so far ends.
    pub(super) binds: usize,
}

/// What the top-level statements of one sequence leave: their local variables, and the type of the
/// value the last to give one gave.
#[derive(Clone, Debug, Default)]
pub(crate) struct Left {
    pub(crate) vars: Vec<(Name, Ty)>,
    pub(crate) value: Option<Ty>,
}

/// Top-level statements. The parameters of `code` are, sequence by sequence, the value and the
/// variables the statements before left; its body a `Block` of them, the value of the program's own.
pub(crate) struct Tops {
    pub(crate) code: Code,
    /// From which place in the body on its statements are of which module.
    pub(crate) modules: Vec<(usize, Sym)>,
    pub(crate) left: Vec<Ends>,
}

/// What a sequence leaves: its value, and its variables by name, those bound nowhere but in a
/// function value too.
pub(crate) struct Ends {
    pub(crate) value: Option<VarId>,
    pub(crate) vars: Vec<(Name, VarId)>,
}

/// The function value of `d`, whose one parameter is its last, as an argument naming it is.
pub(crate) fn value_of(defs: &[Arc<Def>], d: &Arc<Def>, inlines: &Inlines) -> R<Code> {
    let mut tr = Writer::new(defs, 0, inlines);
    let last = d.sig.last.as_ref().ok_or_else(|| format!("{} without a last parameter", d.full()))?;
    let x = tr.var(last.name.into(), known(&last.ty, 0));
    let types = vec![UNREACHED; d.sig.vars() as usize];
    let call = Call { callee: Callee::Def(tr.latest(d)), types, dicts: Arc::from([]), args: vec![tr.read(x)] };
    let name = DefCall::bare(d);
    let name = tr.node(&name);
    let body = Term::new(Kind::Call(Box::new(call)), known(&d.sig.result, 0)).from(name);
    let f = tr.function_of(Holds::Copies, vec![x], body).from(name);
    Ok(tr.finish(d.text, Vec::new(), Vec::new(), f.ty.clone(), f))
}

impl<'c> Writer<'c> {
    pub(super) fn new(defs: &'c [Arc<Def>], tys: u32, inlines: &'c Inlines) -> Writer<'c> {
        Writer { defs, inlines, tys, vars: Vec::new(), params: Vec::new(), nodes: Vec::new(), binds: 0 }
    }

    pub(super) fn finish(self, module: Sym, wheres: Wheres, params: Vec<VarId>, result: Ty, mut body: Term) -> Code {
        let (outer, again) = uses(&mut body, self.vars.len(), &params);
        Code { module, tys: self.tys, wheres, vars: self.vars, params, result, body, nodes: self.nodes, binds: self.binds > 0, outer, again }
    }

    pub(super) fn var(&mut self, name: Name, ty: Ty) -> VarId {
        self.vars.push(Var { name, ty });
        self.vars.len() as VarId - 1
    }

    pub(super) fn made(&mut self, ty: Ty) -> VarId {
        self.var(Sym::EMPTY.into(), ty)
    }

    /// The place of `p` in `Code::nodes`.
    pub(super) fn node(&mut self, p: &Pipe) -> u32 {
        self.nodes.push(p.clone());
        self.nodes.len() as u32 - 1
    }

    pub(super) fn read(&self, v: VarId) -> Term {
        Term::new(Kind::Var(v), self.vars[v as usize].ty.clone())
    }

    pub(super) fn hold(&mut self, t: Term, out: &mut Vec<Stmt>) -> VarId {
        let v = self.made(t.ty.clone());
        out.push(Stmt::Let(v, t));
        v
    }

    pub(super) fn function_of(&self, holds: Holds, params: Vec<VarId>, body: Term) -> Term {
        let ps: Vec<Ty> = params.iter().map(|p| self.vars[*p as usize].ty.clone()).collect();
        let ty = Ty::function(&ps, body.ty.clone());
        Term::new(Kind::Fn(Box::new(Fn { holds, uses: Uses::default(), params, body, node: None, of: None })), ty)
    }

    pub(super) fn latest(&self, d: &Arc<Def>) -> Arc<Def> {
        match d.slot.filter(|_| d.late()).and_then(|i| self.defs.get(i)) {
            Some(l) if l.name == d.name && l.module == d.module => l.clone(),
            _ => d.clone(),
        }
    }
}

pub(super) fn global_ty(i: usize) -> Ty {
    crate::interp::vars::type_of(i).unwrap_or(Ty::Nothing)
}
