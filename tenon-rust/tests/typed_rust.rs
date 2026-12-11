//! `@rust TYPE` on a parameter of an `extern` whose code is a typed host function: compiling a
//! program that calls it is an error, since the host function takes the language's values.

use tenon_lang::{Library, typed};

fn doubled(n: u64) -> u64 {
    n * 2
}

#[test]
fn a_typed_host_function_takes_no_rust_type_written_on_a_parameter() {
    let mut l = Library::new("t");
    l.source("t1", "(rust typed_rust)\n# 2 n.\n(extern (doubled @rust u32 n:num) num)", "a test");
    l.typed("t1.doubled", typed!(doubled));
    tenon_lang::install(vec![tenon_std::library(), l]).unwrap_or_else(|e| panic!("{e}"));
    let c = tenon_rust::read("(import \"t1\")\n(doubled 4)").unwrap_or_else(|e| panic!("{e}"));
    let e = tenon_rust::compile(&c).unwrap_err().to_string();
    assert!(e.ends_with("t1.doubled: @rust n: its code is a host function written for the language, which takes the language's values; @rust is for a library declared by its source alone"), "{e}");
}
