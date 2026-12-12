//! A compiled program run in a process that installs no library: no `on_start` runs, and the host
//! reads the program's global variables from the generated module.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;
use tenon_lang::{Full, Options, Value, rt};
use tenon_rust_toy::{globals, limit};

#[test]
fn a_compiled_program_runs_without_the_libraries_installed() {
    let printed = Rc::new(RefCell::new(String::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| sink.borrow_mut().push_str(s))), ..Options::default() };
    rt::run(&options, limit::run).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(*printed.borrow(), "ABC ABc\nABC ABc [a, b, c]\n", "the toy, not started, has no time limit to read");

    let time_limit = limit::global(Full::of_text("toy.time_limit")).unwrap();
    assert!(limit::global(Full::of_text("toy.none")).is_none());
    assert_eq!(time_limit.word(), None, "it holds no value outside a run");
    assert_eq!(time_limit.with(Value::Word(5), || time_limit.word()), Some(5));
    assert_eq!(time_limit.word(), None);
    let mode = globals::global(Full::of_text("toy.mode")).unwrap();
    assert!(mode.with(Value::Str(Rc::new("set".into())), || matches!(mode.value(), Value::Str(s) if &**s == "set")));
    assert_eq!(globals::GLOBALS.all().iter().filter(|(f, _)| f.name() == "mode").map(|(f, _)| f.to_string()).collect::<Vec<_>>(), ["toy.mode"]);
}
