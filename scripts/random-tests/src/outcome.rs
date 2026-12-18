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

/// The lines `f` prints, then its value or its error.
pub fn outcome(f: impl FnOnce(&Options) -> Result<Option<String>, Error>) -> String {
    let printed = Rc::new(RefCell::new(String::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| writeln!(sink.borrow_mut(), "print: {}", s.trim_end_matches('\n')).unwrap())), ..Options::default() };
    let r = f(&options);
    let mut out = printed.take();
    match r {
        Ok(Some(v)) => writeln!(out, "value: {v}").unwrap(),
        Ok(None) => {}
        Err(e) => writeln!(out, "{}", e.report()).unwrap(),
    }
    out
}
