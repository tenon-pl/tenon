//! What a native function is given besides its last parameter: the call's arguments, the values
//! of its value arguments and the run it is in.

use crate::error::Error;
use crate::interp::eval::{Last, Run, Value};
use crate::types::traits::Dict;

/// A call of a native function, made on the stack for each call.
pub struct Call<'c> {
    args: &'c dyn IrArgs,
    values: Values<'c>,
    env: &'c Run<'c>,
}

/// The values of the value arguments of a call: lent, given up to the function called, which
/// takes each once, or given one by one (`ArgVal`), those lent being in `IrArgs::plain`.
#[derive(Clone, Copy)]
enum Values<'c> {
    Lent(&'c [Value]),
    Given(&'c [std::cell::Cell<Value>]),
    Each(&'c [ArgVal]),
}

/// A value argument of a call: given up to the function called, which takes it once, or lent
/// from its place in the frame.
pub(crate) enum ArgVal {
    Own(std::cell::Cell<Value>),
    Lent(u32),
}

/// The function arguments of a call, by their place among the arguments.
pub(crate) trait IrArgs {
    fn len(&self) -> usize;
    /// The function argument `i` applied to `v`.
    fn run(&self, i: usize, v: Value) -> Result<Value, Error>;
    /// Whether the condition argument `i` is not 0 for `v`.
    #[inline]
    fn test(&self, i: usize, v: &Value) -> Result<bool, Error> {
        nonzero(self.run(i, v.clone())?)
    }
    /// The function argument `i` as a handle.
    fn fun(&self, i: usize) -> super::fun::Fun<'_>;
    /// The dictionaries of the constraints of the function called, in the order of its `where`.
    fn dicts(&self) -> &[Dict] {
        &[]
    }
    /// The frame the values lent to the call are in (`ArgVal::Lent`).
    fn plain(&self) -> &[Value] {
        &[]
    }
}

/// Whether the value a condition gave is a number other than 0.
#[inline]
pub(crate) fn nonzero(v: Value) -> Result<bool, Error> {
    match v {
        Value::Word(n) => {
            std::mem::forget(v);
            Ok(n != 0)
        }
        w => Err(crate::interp::eval::no_word_of("step", &w)),
    }
}

impl<'c> Call<'c> {
    /// The call whose function arguments `args` gives, the values of the others `values`.
    #[inline]
    pub(crate) fn of_ir(args: &'c dyn IrArgs, values: &'c [Value], env: &'c Run<'c>) -> Call<'c> {
        Call { args, values: Values::Lent(values), env }
    }

    /// `of_ir` of values the caller gives up: a parameter that takes one gets it without a copy.
    #[inline]
    pub(crate) fn given(args: &'c dyn IrArgs, values: &'c [std::cell::Cell<Value>], env: &'c Run<'c>) -> Call<'c> {
        Call { args, values: Values::Given(values), env }
    }

    /// `given` of values given one by one, those lent being in `args.plain()`.
    #[inline]
    pub(crate) fn each(args: &'c dyn IrArgs, values: &'c [ArgVal], env: &'c Run<'c>) -> Call<'c> {
        Call { args, values: Values::Each(values), env }
    }

    /// The function argument `i` as a handle.
    #[inline]
    pub(crate) fn fun(&self, i: usize) -> super::fun::Fun<'c> {
        self.args.fun(i)
    }

    /// How many values the call has, `Value::Nothing` in the places of function arguments.
    #[inline]
    pub(crate) fn value_count(&self) -> usize {
        match self.values {
            Values::Lent(vs) => vs.len(),
            Values::Given(vs) => vs.len(),
            Values::Each(vs) => vs.len(),
        }
    }

    /// The value of the value argument `i`, taken where the caller gave it up; read once.
    #[inline]
    pub(crate) fn value(&self, i: usize) -> Last<'c> {
        match self.values {
            Values::Lent(vs) => Last::Ref(&vs[i]),
            Values::Given(vs) => Last::Own(vs[i].take()),
            Values::Each(vs) => match &vs[i] {
                ArgVal::Own(v) => Last::Own(v.take()),
                ArgVal::Lent(s) => Last::Ref(&self.args.plain()[*s as usize]),
            },
        }
    }

    /// How many arguments the call writes.
    #[inline]
    pub(crate) fn arg_count(&self) -> usize {
        self.args.len()
    }

    /// The context of the run the call is in.
    #[inline]
    pub(crate) fn cx(&self) -> &'c crate::interp::eval::Cx<'c> {
        &self.env.cx
    }

    /// The function argument `i` applied to `v`, its result made the value its parameter takes.
    #[inline(always)]
    pub(crate) fn run(&self, i: usize, v: Value) -> Result<Value, Error> {
        if let Some(e) = crate::interp::eval::failed() {
            return Err(e);
        }
        self.args.run(i, v)
    }

    /// Whether the condition argument `i` is not 0 for `v`.
    #[inline(always)]
    pub(crate) fn test(&self, i: usize, v: &Value) -> Result<bool, Error> {
        self.args.test(i, v)
    }

    /// The dictionaries of the constraints of the function called, in the order of its
    /// declaration's `where`.
    pub(crate) fn dicts(&self) -> &'c [Dict] {
        self.args.dicts()
    }
}
