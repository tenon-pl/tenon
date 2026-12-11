//! A library whose notation std's already writes: install reports it. A process installs one set
//! of libraries, so this test is a binary of its own.

#![forbid(unsafe_code)]

use tenon_lang::Library;

const SOURCE: &str = "\
# The module twin: a second type written [X].

# Boxes of one value.
(type @written \"[_]\" (boxed a) <boxed: a>)
";

#[test]
fn install_reports_a_notation_two_types_declare() {
    let mut l = Library::new("twin");
    l.source("twin", SOURCE, "a test");
    let e = tenon_lang::install(vec![tenon_std::library(), l]).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(e.ends_with("the source of twin: line 4: @written \"[_]\" is declared on array and on boxed: one type has it"), "{e}");
}
