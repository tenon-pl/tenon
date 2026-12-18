//! `tenon-random-tests FILE`: reads, checks and runs each program of FILE (separated by `# ---` lines)
//! and compiles it to Rust. Writes a line of JSON for each, as soon as it is done: its `status` (`ok`,
//! `refused` by the check, `panic`, also where code made `naively` gives something else, `uncompiled` where it has no Rust form), its `outcome` or message,
//! and the `items` of its Rust.

#![forbid(unsafe_code)]

mod items;
mod outcome;

use serde_json::{Value, json};
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;
use tenon_lang::execute;
use tenon_lang::testing::naively;

const LIMIT: Duration = Duration::from_secs(20);

thread_local!(static PANIC: RefCell<String> = const { RefCell::new(String::new()) });

/// `f`, or the message and place of its first panic.
fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    PANIC.take();
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| PANIC.take())
}

fn examine(source: &str) -> Value {
    let bad = |status: &str, message: String| json!({ "status": status, "outcome": message });
    let ran = guard(|| {
        let c = tenon_rust::read(source.to_string())?;
        let placed = outcome::placed_calls(&c);
        let run = |c: &tenon_lang::Compiled| outcome::outcome(Some(&placed), |o| execute(c, o).map(|r| r.written));
        let out = run(&c);
        let naive = naively(|| run(&c.clone()));
        assert!(out == naive, "differs from naive code: {out:?} and {naive:?}");
        Ok::<_, tenon_lang::Error>((c, out))
    });
    let (c, out) = match ran {
        Err(panic) => return bad("panic", panic),
        Ok(Err(e)) => return bad("refused", e.to_string()),
        Ok(Ok(r)) => r,
    };
    match guard(|| tenon_rust::compile(&c)) {
        Err(panic) => bad("panic", panic),
        Ok(Err(e)) => bad("uncompiled", e.message().to_string()),
        Ok(Ok(module)) => {
            let items: Vec<Value> = items::items(&module).into_iter().map(|i| json!([i.key, i.text, i.bare])).collect();
            json!({ "status": "ok", "outcome": out, "items": items, "signatures": c.def_signatures(|m| m == "program") })
        }
    }
}

fn main() {
    let file = std::env::args().nth(1).expect("the file of programs");
    let text = std::fs::read_to_string(file).expect("a file of programs");
    tenon_lang::install(vec![tenon_std::library()]).unwrap_or_else(|e| panic!("{e}"));
    std::panic::set_hook(Box::new(|i| {
        let message = i.payload_as_str().unwrap_or_default();
        let place = i.location().map(|l| l.to_string().replace('\\', "/")).unwrap_or_default();
        PANIC.with_borrow_mut(|p| if p.is_empty() { *p = format!("{message} @ {place}") });
    }));
    outcome::watch(LIMIT);
    for source in text.split("# ---\n") {
        outcome::next();
        println!("{}", examine(source));
    }
}
