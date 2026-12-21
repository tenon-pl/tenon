//! The language files of `tests/lang/` and the benchmark programs of `tests/bench/` at their
//! small sizes (`tenon_lang::testing::lang_files`) with the toy host installed, and the former all in one
//! process (`lang_files_together`).

#![forbid(unsafe_code)]

mod toy;

use std::process::ExitCode;

fn main() -> ExitCode {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let child = std::env::args().any(|a| a == "--run-file" || a == "--together");
    let dirs = if child { &["tests/lang"][..] } else { &["tests/lang", "tests/bench"][..] };
    let files = |d: &str| tenon_lang::testing::LangFiles { dir: dir.join(d), libs: || vec![tenon_std::library(), toy::library()], naive: true };
    let mut results: Vec<ExitCode> = dirs.iter().map(|d| tenon_lang::testing::lang_files(&files(d))).collect();
    if !child {
        results.push(tenon_lang::testing::lang_files_together(&files(dirs[0])));
    }
    match results.iter().all(|r| *r == ExitCode::SUCCESS) {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
