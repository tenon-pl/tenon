//! Tenon (`docs/`): its tree, types, syntax tree and reader,
//! elaboration, definitions, checks, warnings, global variables and compiled code. It knows no
//! library, not even std (the crate `tenon-std`): hosts register their libraries (`install`) and
//! use only the names below.

#![deny(unsafe_code)]

pub(crate) mod error;
pub(crate) mod hash;
pub(crate) mod host;
pub(crate) mod interp;
pub mod ir;
pub(crate) mod parse;
pub mod rt;
pub(crate) mod sema;
pub mod shell;
pub(crate) mod sym;
#[cfg(test)]
mod tests;
// The unit tests read internals and need std, whose crate depends on this one: they build its
// sources here, where `tenon_lang` names this crate.
#[cfg(test)]
extern crate self as tenon_lang;
#[cfg(test)]
#[path = "../tenon-std/src/lib.rs"]
#[allow(dead_code, unused_imports)]
mod tenon_std;
#[cfg(feature = "testing")]
pub mod testing;
pub(crate) mod types;

pub use host::builtins::{Builtin, NativeFn, Typed};
pub use error::{Error, Position};
pub use interp::eval::{Cx, Fields, Inner, Last, Value};
pub use host::fun::Fun;
pub use parse::lexer::quoted;
pub use sema::program::Compiled;
pub use host::registry::{Crate, Git, GitRef, Global, Library, Named, Registry, Start, check, install, installed};
pub use host::rep::{Apply, Arg, Carrier, Data, DictArgs, EachArg, HostArg, HostRet, Native, Rep, RepRef, Ret, RunApply, RunDict, Shape};
pub use host::step::{Cond, RunCond, RunStep, Step, Tail, TailParam};
pub use interp::run::{Options, Outcome, Ran, execute, execute_then, run};
pub use interp::session::{Reply, Session};
pub use parse::source::{LibraryFile, Program, Text, library_files};
pub use sym::{Full, Sym};
pub use types::{OfLiteral, Operator, Param, Sig, Ty};
pub use host::value::{Foreign, Obj};
pub use sema::view::{Expr, Module};
