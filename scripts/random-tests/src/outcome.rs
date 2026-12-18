//! What running a program gives, written alike by the interpreter and by compiled code.

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tenon_lang::{Error, Options};

/// The exit code of a process `watch` ends.
pub const TIMEOUT: i32 = 124;

static STARTED: Mutex<Option<Instant>> = Mutex::new(None);

/// Ends the process where one program runs longer than `limit`, counted from the last `next`.
pub fn watch(limit: Duration) {
    next();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(200));
            if STARTED.lock().unwrap().is_some_and(|t| t.elapsed() > limit) {
                std::process::exit(TIMEOUT);
            }
        }
    });
}

pub fn next() {
    *STARTED.lock().unwrap() = Some(Instant::now());
}

/// The lines `f` prints, then its value or its error: with its position where it is at one of
/// `placed` (the interpreter's) or, without `placed` (compiled code), where it has one; else its
/// message alone.
pub fn outcome(placed: Option<&[String]>, f: impl FnOnce(&Options) -> Result<Option<String>, Error>) -> String {
    let printed = Rc::new(RefCell::new(String::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| writeln!(sink.borrow_mut(), "print: {}", s.trim_end_matches('\n')).unwrap())), ..Options::default() };
    let r = f(&options);
    let mut out = printed.take();
    match r {
        Ok(Some(v)) => writeln!(out, "value: {v}").unwrap(),
        Ok(None) => {}
        Err(e) if e.position().is_some_and(|p| placed.is_none_or(|placed| placed.contains(&p.to_string()))) => writeln!(out, "error: {}", e.report()).unwrap(),
        Err(e) => writeln!(out, "error: {}", e.message()).unwrap(),
    }
    out
}

/// The positions of the calls of `@at` functions in the IR of `c`.
pub fn placed_calls(c: &tenon_lang::Compiled) -> Vec<String> {
    use tenon_lang::ir::{Block, Rhs, StmtKind, walk};
    fn each(b: &Block, out: &mut Vec<String>) {
        for s in &b.stmts {
            let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
            if let Rhs::Builtin(call) = r
                && call.callee.id.is_some_and(|i| tenon_lang::installed().builtins()[i].sig.at)
                && let Some(p) = s.span.as_ref().and_then(|s| s.text.position())
            {
                out.push(p.to_string());
            }
            walk::blocks(r).for_each(|b| each(b, out));
        }
    }
    let Ok(p) = tenon_lang::ir::compile(c) else { return Vec::new() };
    let mut out = Vec::new();
    p.with_names(|| p.fns.iter().chain([&p.main]).for_each(|f| each(&f.body, &mut out)));
    out
}
