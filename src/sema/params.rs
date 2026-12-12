//! The parameters of the function whose body is read, and what its uses say of them.

use super::elab::Elab;
use crate::types::Ty;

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
