//! Every program of `tests/lang` and `tests/bench` that passes the check,
//! compiled to Rust in the workspace `target/tenon-rust-diff` (a module per program, a library
//! crate or more per file, the toy host's code linked as `crate::toy`) and run there by one
//! executable: what each prints, its value as its `show` writes it and the toy's memo hits are
//! those the closure compilation gives; where that fails, the compiled program fails with the
//! same message, at the same position where it fails in a call of an `@at` function and at none
//! elsewhere. A program the closure compilation stops at its depth of calls is left out, since
//! compiled code does not count calls. All again with every function cut into
//! parts as small as they go (`tenon_rust::Budget`), in `target/tenon-rust-diff-cut`, and into parts of
//! 2 levels and 4 statements, in `target/tenon-rust-diff-cut24`; all again with every
//! closure passed with its Rust type erased, in `target/tenon-rust-diff-erased`. No crate raises rustc's
//! `recursion_limit`.

#![forbid(unsafe_code)]

#[path = "../../tests/toy/mod.rs"]
mod toy;

use std::cell::RefCell;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use tenon_lang::{Options, Program, execute};

const SEPARATOR: &str = "# ---";

/// The bytes of generated code after which the next program of a file starts another crate.
const CRATE_SIZE: usize = 300_000;

/// The programs of a language file, without their `# expect` lines.
fn programs(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for l in text.lines() {
        match l.trim_end() == SEPARATOR {
            true => out.push(String::new()),
            false if l.starts_with("# expect ") => {}
            false => {
                let last = out.last_mut().unwrap();
                last.push_str(l);
                last.push('\n');
            }
        }
    }
    out
}

/// What a run gave: the lines printed, then the value or the error, then the memo hits; the
/// error with its position where it is at one of `placed`, else without (the compiled main's
/// `ERROR` writes it the same way).
fn outcome(printed: &[String], r: Result<Option<String>, tenon_lang::Error>, hits: i64, placed: &[String]) -> String {
    let mut s = String::new();
    for p in printed {
        writeln!(s, "print: {}", p.trim_end_matches('\n')).unwrap();
    }
    match r {
        Ok(Some(v)) => writeln!(s, "value: {v}").unwrap(),
        Ok(None) => {}
        Err(e) if e.position().is_some_and(|p| placed.contains(&p.to_string())) => writeln!(s, "error: {}", e.report()).unwrap(),
        Err(e) => writeln!(s, "error: {}", e.message()).unwrap(),
    }
    writeln!(s, "memo hits: {hits}").unwrap();
    s
}

/// The positions of the calls of `@at` functions in the IR of `c`.
fn placed_calls(c: &tenon_lang::Compiled) -> Vec<String> {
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

struct Case {
    name: String,
    module: String,
    expected: String,
}

#[derive(Default)]
struct Found {
    cases: Vec<Case>,
    unsupported: Vec<String>,
    checked: usize,
}

/// The programs of `cases[from..to]` as the library crate `name`.
struct Part {
    name: String,
    from: usize,
    to: usize,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The `.tn` files of `dir`.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "tn")).collect();
    paths.sort();
    paths
}

/// The program `src`, named `name`; none where it does not pass the check or its run goes past
/// the depth of calls, the error where it has no Rust.
fn case(name: String, src: &str, budget: tenon_rust::Budget) -> Option<Result<Case, String>> {
    let mut prog = Program::new();
    let (c, _) = tenon_lang::testing::read_texts(&mut prog, src).and_then(|_| prog.finish()).ok()?;
    let printed = Rc::new(RefCell::new(Vec::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| sink.borrow_mut().push(s.to_string()))), ..Options::default() };
    let r = execute(&c, &options).map(|ran| ran.written);
    if r.as_ref().is_err_and(|e| e.message().starts_with("recursion deeper than")) {
        return None;
    }
    let expected = outcome(&printed.borrow(), r, toy::memo_hits(), &placed_calls(&c));
    Some(match tenon_rust::compile_with(&c, budget) {
        Ok(module) => Ok(Case { name, module, expected }),
        Err(e) => Err(format!("{name}: {}", e.message())),
    })
}

/// The programs of the files `paths`, by file, read on as many threads as the machine runs at once.
fn cases(paths: &[PathBuf], budget: tenon_rust::Budget) -> Vec<Vec<Result<Case, String>>> {
    let mut all = Vec::new();
    for (f, path) in paths.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let file = path.file_name().unwrap().to_string_lossy().to_string();
        all.extend(programs(&text).into_iter().enumerate().map(|(i, src)| (f, format!("{file} [{}]", i + 1), src)));
    }
    let next = AtomicUsize::new(0);
    let done: Vec<Mutex<Option<Result<Case, String>>>> = all.iter().map(|_| Mutex::default()).collect();
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((_, name, src)) = all.get(i) else { break };
                    let found = case(name.clone(), src, budget);
                    *done[i].lock().unwrap() = found;
                }
            });
        }
    });
    let mut out: Vec<Vec<Result<Case, String>>> = paths.iter().map(|_| Vec::new()).collect();
    for ((f, ..), found) in all.iter().zip(done) {
        out[*f].extend(found.into_inner().unwrap());
    }
    out
}

/// The crates of the programs `cases[from..]`, those of the file `path`.
fn parts(path: &Path, cases: &[Case], from: usize, out: &mut Vec<Part>) {
    let dir = path.parent().unwrap().file_name().unwrap().to_string_lossy();
    let stem = format!("{dir}_{}", path.file_stem().unwrap().to_string_lossy()).replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let (mut start, mut size, mut k) = (from, 0, 0);
    for (i, c) in cases.iter().enumerate().skip(from) {
        size += c.module.len();
        if size >= CRATE_SIZE || i + 1 == cases.len() {
            out.push(Part { name: format!("{stem}_{k}"), from: start, to: i + 1 });
            (start, size, k) = (i + 1, 0, k + 1);
        }
    }
}

fn library_source(cases: &[Case]) -> String {
    let mut s = String::from("#[allow(unused_imports)]\nuse toy_host::toy;\n\n");
    for (k, c) in cases.iter().enumerate() {
        writeln!(s, "#[allow({})]\nmod m{k} {{\n{}\n}}\n", tenon_rust::ALLOW, c.module).unwrap();
    }
    s += "pub type Run = fn(&tenon_lang::Cx) -> Result<Option<String>, tenon_lang::Error>;\n\npub const RUNS: &[Run] = &[\n";
    for k in 0..cases.len() {
        writeln!(s, "    m{k}::run,").unwrap();
    }
    s + "];\n"
}

fn main_source(parts: &[Part]) -> String {
    let mut s = String::from("use toy_host::toy;\n\ntype Run = fn(&tenon_lang::Cx) -> Result<Option<String>, tenon_lang::Error>;\n\nconst RUNS: &[&[Run]] = &[\n");
    for p in parts {
        writeln!(s, "    {}::RUNS,", p.name).unwrap();
    }
    s += "];\n\n";
    s += r#"fn main() {
    use std::cell::RefCell;
    use std::rc::Rc;
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
    for (k, run) in RUNS.iter().copied().flatten().enumerate() {
        let printed = Rc::new(RefCell::new(Vec::<String>::new()));
        let sink = printed.clone();
        let options = tenon_lang::Options { output: Some(Rc::new(move |s: &str| sink.borrow_mut().push(s.to_string()))), ..tenon_lang::Options::default() };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tenon_lang::rt::run(&options, *run)));
        println!("=== {k}");
        for p in printed.borrow().iter() {
            println!("print: {}", p.trim_end_matches('\n'));
        }
        match r {
            Ok(Ok(Some(v))) => println!("value: {v}"),
            Ok(Ok(None)) => {}
            Ok(Err(e)) if e.position().is_some() => println!("error: {}", e.report()),
            Ok(Err(e)) => println!("error: {}", e.message()),
            Err(_) => println!("panic"),
        }
        println!("memo hits: {}", toy::memo_hits());
    }
}
"#;
    s
}

/// Writes `text` to `path` where it holds another, so that cargo builds again only the crates
/// that changed.
fn put(path: &Path, text: &str) {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return;
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Writes the workspace of the crates `parts` of `cases` in `dir`.
fn write_workspace(dir: &Path, root: &Path, cases: &[Case], parts: &[Part]) {
    let path = |p: PathBuf| format!("{:?}", p.display().to_string().replace('\\', "/"));
    let uses = format!(
        "tenon-lang = {{ path = {}, default-features = false }}\ntenon-std = {{ path = {}, default-features = false }}\n",
        path(root.to_path_buf()),
        path(root.join("tenon-std"))
    );
    let package = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{uses}");
    put(&dir.join("toy_host/Cargo.toml"), &package("toy_host"));
    put(&dir.join("toy_host/src/lib.rs"), &format!("#[path = {}]\npub mod toy;\n", path(root.join("tests/toy/mod.rs"))));
    let mut manifest = package("tenon-rust-diff") + "toy_host = { path = \"toy_host\" }\n";
    for p in parts {
        put(&dir.join(&p.name).join("Cargo.toml"), &(package(&p.name) + "toy_host = { path = \"../toy_host\" }\n"));
        put(&dir.join(&p.name).join("src/lib.rs"), &library_source(&cases[p.from..p.to]));
        writeln!(manifest, "{0} = {{ path = \"{0}\" }}", p.name).unwrap();
    }
    manifest += "\n[workspace]\n\n[profile.dev]\ndebug = false\nincremental = false\n";
    put(&dir.join("Cargo.toml"), &manifest);
    put(&dir.join("src/main.rs"), &main_source(parts));
    std::fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock")).unwrap();
}

#[test]
fn compiled_programs_give_what_the_closure_compilation_gives() {
    compare(&all_files(), tenon_rust::Budget::from_env(), "target/tenon-rust-diff");
}

fn all_files() -> Vec<PathBuf> {
    let root = root();
    [files(&root.join("tests/lang")), files(&root.join("tests/bench"))].concat()
}

#[test]
fn programs_cut_everywhere_give_the_same() {
    compare(&all_files(), tenon_rust::Budget { depth: 1, width: 1, ..tenon_rust::Budget::DEFAULT }, "target/tenon-rust-diff-cut");
}

#[test]
fn programs_cut_in_small_parts_give_the_same() {
    compare(&all_files(), tenon_rust::Budget { depth: 2, width: 4, ..tenon_rust::Budget::DEFAULT }, "target/tenon-rust-diff-cut24");
}

#[test]
fn programs_with_every_closure_erased_give_the_same() {
    compare(&all_files(), tenon_rust::Budget { levels: 0, ..tenon_rust::Budget::DEFAULT }, "target/tenon-rust-diff-erased");
}

/// Compiles the programs of the files `paths` within `budget` in the workspace `dir` and runs them.
fn compare(paths: &[PathBuf], budget: tenon_rust::Budget, dir: &str) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
    let root = root();
    let lang = root.join("tests/lang");
    std::env::set_current_dir(&lang).unwrap();
    let mut found = Found::default();
    let mut crates = Vec::new();
    let started = std::time::Instant::now();
    for (path, programs) in paths.iter().zip(cases(paths, budget)) {
        let from = found.cases.len();
        found.checked += programs.len();
        for p in programs {
            match p {
                Ok(c) => found.cases.push(c),
                Err(e) => found.unsupported.push(e),
            }
        }
        parts(path, &found.cases, from, &mut crates);
    }
    let generated = started.elapsed();
    let dir = root.join(dir);
    write_workspace(&dir, &root, &found.cases, &crates);
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let built = std::time::Instant::now();
    let out = std::process::Command::new(&cargo).args(["build", "--quiet", "--keep-going"]).current_dir(&dir).env("CARGO_TARGET_DIR", dir.join("target")).output().unwrap();
    assert!(out.status.success(), "the generated crate does not build:\n{}", String::from_utf8_lossy(&out.stderr));
    let build = built.elapsed();
    let exe = dir.join("target/debug").join(if cfg!(windows) { "tenon-rust-diff.exe" } else { "tenon-rust-diff" });
    let ran = std::process::Command::new(&exe).current_dir(&lang).output().unwrap();
    let text = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
    let all = &found.cases;
    let mut got: Vec<String> = vec![String::new(); all.len()];
    let mut at = None;
    for l in text.lines() {
        match l.strip_prefix("=== ") {
            Some(k) => at = k.parse::<usize>().ok(),
            None => {
                if let Some(k) = at {
                    got[k].push_str(l);
                    got[k].push('\n');
                }
            }
        }
    }
    let differ: Vec<String> = all.iter().zip(&got).filter(|(c, g)| c.expected != **g).map(|(c, g)| format!("{}:\n  closure:\n{}  compiled:\n{}", c.name, indent(&c.expected), indent(g))).collect();
    eprintln!(
        "{} programs checked, {} compiled in {} crates and run ({} calling the toy host), {} unsupported; generated in {:.1}s, built in {:.1}s",
        found.checked,
        all.len(),
        crates.len(),
        all.iter().filter(|c| c.module.contains("crate::toy::")).count(),
        found.unsupported.len(),
        generated.as_secs_f64(),
        build.as_secs_f64()
    );
    for u in &found.unsupported {
        eprintln!("unsupported: {u}");
    }
    assert!(differ.is_empty() && found.unsupported.is_empty(), "{} of {} programs differ, {} unsupported:\n{}\n{}", differ.len(), all.len(), found.unsupported.len(), differ.join("\n"), found.unsupported.join("\n"));
}

fn indent(s: &str) -> String {
    s.lines().map(|l| format!("    {l}\n")).collect()
}
