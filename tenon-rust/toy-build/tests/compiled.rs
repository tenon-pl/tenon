//! Each program `build.rs` compiled gives what the closure compilation of its source gives: its
//! prints, its value, its error and the toy's memo hits.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;
use tenon_lang::{Cx, Error, Options, Program, execute};
use tenon_rust_toy::{binds, globals, limit, longs, loops, memo, steps, toy, words};

type Run = fn(&Cx) -> Result<Option<String>, Error>;

fn outcome(printed: &[String], r: Result<Option<String>, Error>) -> String {
    let mut s: String = printed.iter().map(|p| format!("print: {p}")).collect();
    match r {
        Ok(Some(v)) => s += &format!("value: {v}\n"),
        Ok(None) => {}
        Err(e) => s += &format!("error: {e}\n"),
    }
    s + &format!("memo hits: {}\n", toy::memo_hits())
}

fn run(f: impl FnOnce(&Options) -> Result<Option<String>, Error>) -> String {
    let printed = Rc::new(RefCell::new(Vec::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| sink.borrow_mut().push(s.to_string()))), ..Options::default() };
    let r = f(&options);
    outcome(&printed.borrow(), r)
}

#[test]
fn compiled_programs_give_what_the_closure_compilation_gives() {
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
    let programs: [(&str, Run); 8] = [("programs/memo.tn", memo::run), ("programs/steps.tn", steps::run), ("programs/limit.tn", limit::run), ("programs/loops.tn", loops::run), ("programs/globals.tn", globals::run), ("programs/binds.tn", binds::run), ("programs/words.tn", words::run), ("programs/longs.tn", longs::run)];
    for (path, compiled) in programs {
        let text = std::fs::read_to_string(path).unwrap();
        let closure = run(|o| {
            let mut p = Program::new();
            p.read(text.clone())?;
            let (c, _) = p.finish()?;
            execute(&c, o).map(|r| r.written)
        });
        let got = run(|o| tenon_lang::rt::run(o, compiled));
        assert_eq!(closure, got, "{path}");
        assert!(!closure.contains("error:"), "{path}: {closure}");
    }
}

#[test]
fn settings_take_a_number_of_the_rust_type_of_its_variable() {
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
    let mut s = words::Settings::default();
    assert!(s.set_word("program.half", 5u32));
    assert!(s.set_word("program.byte", 255u8));
    assert!(s.set_word("program.small", -1i16));
    assert!(s.set_word("program.whole", -5i64));
    assert!(s.set_word("program.wide", u64::MAX));
    assert!(!s.set_word("program.half", 5u64) && !s.set_word("program.whole", 5u64) && !s.set_word("program.wide", 5i64), "another Rust type");
    let got = run(|o| tenon_lang::rt::run(o, |cx| words::run_with(cx, &s)));
    assert_eq!(got, "print: 5 255 -1 -5 18446744073709551615\nmemo hits: 0\n");
}

#[test]
fn settings_bind_texts_and_floats_in_place_of_their_definitions() {
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
    let mut s = globals::Settings::default();
    assert!(s.set_str("toy.mode", "set") && s.set_float("program.rate", 0.1f32) && s.set_float("program.ratio", 0.1) && s.set_word("toy.limit", 3i64));
    assert!(!s.set_float("program.rate", 0.1) && !s.set_float("program.ratio", 0.1f32), "another Rust type");
    assert!(!s.set_str("toy.limit", "3") && !s.set_word("toy.mode", 3i64) && !s.set_float("toy.limit", 3.0) && !s.set_word("limit", 3i64) && !s.set_word("toy.budget", 3i64), "a name in full, of a type with the carrier");
    let got = run(|o| tenon_lang::rt::run(o, |cx| globals::run_with(cx, &s)));
    assert_eq!(got, "print: 0.1 0.1\nprint: set 7\nprint: set 7\nprint: {a: 1, b: 2}\nmemo hits: 0\n");
}
