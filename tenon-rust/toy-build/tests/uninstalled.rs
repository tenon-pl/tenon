//! A compiled program run in a process that installs no library: no `on_start` runs, and the host
//! reads the program's global variables from the generated module.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tenon_lang::{Cx, Error, Full, Options, Value, rt};
use tenon_std::Dict;
use tenon_rust_toy::{globals, limit};

/// The texts in the order of their bytes.
struct ByBytes;

impl tenon_std::num::Ord<Arc<str>> for ByBytes {
    fn lt(&self, _: &Cx, x: &Arc<str>, y: &Arc<str>) -> Result<i64, Error> {
        Ok((x < y) as i64)
    }
    fn le(&self, _: &Cx, x: &Arc<str>, y: &Arc<str>) -> Result<i64, Error> {
        Ok((x <= y) as i64)
    }
}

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

    let counts = globals::global(Full::of_text("program.counts")).unwrap();
    let pairs = ["y", "x", "y"].into_iter().zip([1i64, 2, 3]).map(|(k, n)| (Arc::from(k), n)).collect();
    let set: Dict<Arc<str>, i64> = tenon_std::dict::of(&Cx::new(), &ByBytes, pairs).unwrap();
    counts.with(rt::Conv::value(&set), || {
        let read: Dict<Arc<str>, i64> = rt::Conv::of(&counts.value());
        assert_eq!(format!("{read:?}"), r#"{"x": 2, "y": 3}"#);
    });
}
