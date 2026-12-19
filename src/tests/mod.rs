//! Unit tests of the language that read its internals, with the library `table` of the tests.

mod builtins;
mod eval;
mod fields;
mod live;
mod long;
mod modules;
mod run;
mod session;
mod shell;
mod syntax;
pub(crate) mod table;
mod unread;

/// Installs the language's library and `table`; again does nothing.
pub(crate) fn install() {
    crate::install(vec![crate::tenon_std::library(), table::library()]).unwrap_or_else(|e| panic!("{e}"));
}
