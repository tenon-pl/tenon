//! Typed host functions of every Rust type of docs/host.md section 7, at every declared type that
//! holds its values (`typed/mod.rs`): each program on them, compiled to Rust in the workspace
//! `target/tenon-rust-typed`, builds and writes what the run in process writes. A process installs
//! one set of libraries, so this is a binary of its own.

#![forbid(unsafe_code)]

#[path = "typed/mod.rs"]
mod typed;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tenon_lang::{Error, Options, Program, execute};

/// The programs of one generated crate.
const PART: usize = 60;

const RUN: &str = r#"
pub fn outcome(run: impl FnOnce(&tenon_lang::Options) -> Result<Option<String>, tenon_lang::Error>) -> String {
    let printed = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let sink = printed.clone();
    let options = tenon_lang::Options { output: Some(std::rc::Rc::new(move |s: &str| sink.borrow_mut().push_str(s))), ..tenon_lang::Options::default() };
    let r = run(&options);
    let mut out = printed.borrow().clone();
    match r {
        Ok(v) => out += &format!("value: {v:?}\n"),
        Err(e) => out += &format!("error: {e}\n"),
    }
    out
}
"#;

fn outcome(run: impl FnOnce(&Options) -> Result<Option<String>, Error>) -> String {
    let printed = Rc::new(RefCell::new(String::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| sink.borrow_mut().push_str(s))), ..Options::default() };
    let r = run(&options);
    let mut out = printed.borrow().clone();
    match r {
        Ok(v) => writeln!(out, "value: {v:?}").unwrap(),
        Err(e) => writeln!(out, "error: {e}").unwrap(),
    }
    out
}

fn put(path: &Path, text: &str) {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return;
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What the run in process of a program writes, and its Rust module.
fn compiled(c: &typed::Case) -> Result<(String, String), String> {
    let mut p = Program::new();
    p.read(c.source.clone()).map_err(|e| e.to_string())?;
    let (checked, _) = p.finish().map_err(|e| e.to_string())?;
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| outcome(|o| execute(&checked, o).map(|r| r.written))));
    let ran = ran.map_err(|_| "the run in process panics".to_string())?;
    Ok((ran, tenon_rust::compile(&checked).map_err(|e| e.to_string())?))
}

#[test]
fn typed_host_functions_compile_to_what_they_do_in_process() {
    let (lib, cases) = typed::library();
    tenon_lang::install(vec![tenon_std::library(), lib]).unwrap_or_else(|e| panic!("{e}"));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let dir = root.join("target/tenon-rust-typed");
    let mut failed: BTreeMap<usize, String> = BTreeMap::new();
    let mut expected = vec![String::new(); cases.len()];
    let path = |p: PathBuf| format!("{:?}", p.display().to_string().replace('\\', "/"));
    let uses = format!("tenon-lang = {{ path = {}, default-features = false }}\ntenon-std = {{ path = {}, default-features = false }}\n", path(root.clone()), path(root.join("tenon-std")));
    let package = |name: &str, more: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{uses}{more}");
    put(&dir.join("typed_host/Cargo.toml"), &package("typed_host", ""));
    put(&dir.join("typed_host/src/lib.rs"), &format!("#[path = {}]\npub mod typed;\n{RUN}", path(root.join("tenon-rust/tests/typed/mod.rs"))));
    let (mut uses_parts, mut runs) = (String::from("typed_host = { path = \"typed_host\" }\n"), String::new());
    // The first line of each program's module in its crate.
    let mut lines: Vec<Vec<(usize, usize)>> = Vec::new();
    for (n, part) in cases.chunks(PART).enumerate() {
        let mut s = String::from("#[allow(unused_imports)]\nuse typed_host::typed;\n\npub fn run(k: usize) -> Option<String> {\n    match k {\n");
        let mut mods = String::new();
        let mut at = Vec::new();
        for (j, c) in part.iter().enumerate() {
            let k = n * PART + j;
            match compiled(c) {
                Ok((ran, module)) => {
                    expected[k] = ran;
                    writeln!(s, "        {k} => Some(typed_host::outcome(|o| tenon_lang::rt::run(o, m{k}::run))),").unwrap();
                    at.push((mods.lines().count(), k));
                    write!(mods, "\n#[allow({})]\nmod m{k} {{\n{module}\n}}\n", tenon_rust::ALLOW).unwrap();
                }
                Err(e) => _ = failed.insert(k, e),
            }
        }
        s += "        _ => None,\n    }\n}\n";
        let head = s.lines().count();
        lines.push(at.into_iter().map(|(l, k)| (l + head, k)).collect());
        put(&dir.join(format!("part_{n}/Cargo.toml")), &package(&format!("part_{n}"), "typed_host = { path = \"../typed_host\" }\n"));
        put(&dir.join(format!("part_{n}/src/lib.rs")), &(s + &mods));
        writeln!(uses_parts, "part_{n} = {{ path = \"part_{n}\" }}").unwrap();
        write!(runs, ".or_else(|| part_{n}::run(k))").unwrap();
    }
    put(&dir.join("Cargo.toml"), &(package("tenon-rust-typed", &uses_parts) + "\n[workspace]\n\n[profile.dev]\ndebug = false\nincremental = false\n"));
    put(&dir.join("src/main.rs"), &format!("fn main() {{\n    for k in 0..{} {{\n        if let Some(s) = None{runs} {{\n            println!(\"=== {{k}}\\n{{s}}\");\n        }}\n    }}\n}}\n", cases.len()));
    std::fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock")).unwrap();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = std::process::Command::new(&cargo).args(["build", "--quiet", "--keep-going"]).current_dir(&dir).env("CARGO_TARGET_DIR", dir.join("target")).output().unwrap();
    let errors = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        let exe = dir.join("target/debug").join(format!("tenon-rust-typed{}", std::env::consts::EXE_SUFFIX));
        let ran = std::process::Command::new(&exe).output().unwrap();
        let text = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
        let got: BTreeMap<usize, &str> = text.split("=== ").skip(1).filter_map(|s| s.split_once('\n')).map(|(k, s)| (k.parse().unwrap(), s)).collect();
        for (k, e) in expected.iter().enumerate() {
            let got = got.get(&k).map_or("", |s| s.strip_suffix('\n').unwrap_or(s));
            if !failed.contains_key(&k) && got != e {
                failed.insert(k, format!("differs\n  in process:\n{e}  compiled:\n{got}"));
            }
        }
    }
    let mut message = "";
    for l in errors.lines() {
        if l.starts_with("error") {
            message = l;
        }
        let Some((n, line)) = l.trim().strip_prefix("--> part_").and_then(|l| l.split_once("/src/lib.rs:")).and_then(|(n, l)| Some((n.parse::<usize>().ok()?, l.split(':').next()?.parse::<usize>().ok()?))) else { continue };
        if let Some((_, k)) = lines[n].iter().rev().find(|(l, _)| *l < line) {
            failed.entry(*k).or_insert_with(|| format!("does not build: {message}"));
        }
    }
    eprintln!("{} programs on typed host functions, {} failed", cases.len(), failed.len());
    let list: String = failed.iter().map(|(k, e)| format!("[{k}] {}: {e}\n", cases[*k].name)).collect();
    assert!(failed.is_empty() && out.status.success(), "{} of {} programs fail:\n{list}{}", failed.len(), cases.len(), if failed.is_empty() { &errors } else { "" });
}

#[test]
fn install_refuses_rust_types_that_do_not_hold_the_declared_values() {
    use tenon_lang::{Cond, Cx, RunCond, RunStep, Step, Tail, TailParam, Value};
    use tenon_std::List;
    use typed::{GIVEN, INTS, Label, Meters, Millis, as_f, edge, holds, refused};
    let (lib, _) = typed::library();
    tenon_lang::install(vec![tenon_std::library(), lib]).unwrap_or_else(|e| panic!("{e}"));
    let checked = |lib| tenon_lang::check(&[lib]).map_or_else(|e| e.to_string(), |()| "fits".into());
    for (r, code) in GIVEN {
        for d in INTS {
            let e = checked(refused(&format!("i:num) {d})"), code));
            match holds(r, d) {
                true => assert_eq!(e, "fits", "{r} for {d}"),
                false => assert!(e.ends_with(&format!(" gives {r} for {d}: not every {r} is one of {d}")), "{r} for {d}: {e}"),
            }
        }
    }
    fn step<A, S: Step<A, A>>(_: &Cx, _: &S, i: u64) -> u64 {
        i
    }
    fn cond<A, C: Cond<A>>(_: &Cx, _: &C, i: u64) -> u64 {
        i
    }
    fn many(_: &Cx, _: &[RunStep<u32, i32>], i: u64) -> u64 {
        i
    }
    fn tail<A: typed::Edge>(p: TailParam<A>, i: u64) -> Tail<A> {
        p.on(edge(i))
    }
    fn takes<A>(_: A) {}
    fn first<A>(_: A, i: u64) -> u64 {
        i
    }
    fn text(_: &str) {}
    fn parsed(_: Label) -> u64 {
        0
    }
    fn applied(_: &[&dyn tenon_lang::Apply<u64>]) {}
    type Refusal = (&'static str, fn(&mut tenon_lang::Library), &'static str);
    let own = "a Rust type of the host's own holds only the type registered with it";
    let label = "label is held as typed_hosts::typed::Label, not as Arc<str>";
    let written = |attr: &str| format!("its code is a host function written for the language, which takes the language's values; {attr} is for a library declared by its source alone");
    let (mutable, closure) = (format!("@mut x: {}", written("@mut")), format!("@closure g: {}", written("@closure")));
    let cases: &[(Refusal, &str)] = &[
        (("i:num) f32)", |l| _ = l.typed("refused.f", as_f(edge::<f64>)), "gives f64 for f32: not every f64 is one of f32"), ""),
        (("i:num) meters)", |l| _ = l.typed("refused.f", as_f(edge::<f64>)), "gives f64 for meters: not every f64 is one of meters"), ""),
        (("i:num) meters)", |l| _ = l.typed("refused.f", as_f(edge::<f32>)), "gives f32 for meters: not every f32 is one of meters"), ""),
        (("i:num) f64)", |l| _ = l.typed("refused.f", as_f(edge::<Meters>)), "gives typed_hosts::typed::Meters for f64: "), own),
        (("i:num) num)", |l| _ = l.typed("refused.f", as_f(edge::<Millis>)), "gives typed_hosts::typed::Millis for num: "), own),
        (("i:num) label)", |l| _ = l.typed("refused.f", as_f(edge::<String>)), "gives String for label: "), label),
        (("i:num) text)", |l| _ = l.typed("refused.f", as_f(edge::<Label>)), "gives typed_hosts::typed::Label for text: "), own),
        (("i:num) [u8?])", |l| _ = l.typed("refused.f", as_f(edge::<List<Option<u16>>>)), "gives u16 for u8: not every u16 is one of u8"), ""),
        (("i:num) (num, i16)?)", |l| _ = l.typed("refused.f", as_f(edge::<Option<(u8, u32)>>)), "gives u32 for i16: not every u32 is one of i16"), ""),
        (("x:num))", |l| _ = l.typed("refused.f", as_f(takes::<Millis>)), "takes as parameter 1 typed_hosts::typed::Millis for num: "), own),
        (("x:label))", |l| _ = l.typed("refused.f", as_f(text)), "takes as parameter 1 str for label: "), label),
        (("x:[label]))", |l| _ = l.typed("refused.f", as_f(takes::<List<String>>)), "takes as parameter 1 String for label: "), label),
        (("g:u8->u8 x:num) num)", |l| _ = l.typed("refused.f", as_f(step::<u64, RunStep<u64, u64>>)), "gives parameter 1 u64 for u8: not every u64 is one of u8"), ""),
        (("g:num->millis x:num) num)", |l| _ = l.typed("refused.f", as_f(step::<Millis, RunStep<Millis, Millis>>)), "gives parameter 1 typed_hosts::typed::Millis for num: "), own),
        (("g:i32->i32... x:num) num)", |l| _ = l.typed("refused.f", as_f(many)), "gives parameter 1 u32 for i32: not every u32 is one of i32"), ""),
        (("g:i8->num x:num) num)", |l| _ = l.typed("refused.f", as_f(cond::<u8, RunCond<u8>>)), "gives parameter 1 u8 for i8: not every u8 is one of i8"), ""),
        (("@tail p:u8->r x:num) r)", |l| _ = l.typed("refused.f", as_f(tail::<u16>)), "gives parameter 1 u16 for u8: not every u16 is one of u8"), ""),
        (("x:a...) where a: show)", |l| _ = l.typed("refused.f", as_f(applied)), "takes as parameter 1 a word for text, which show gives"), ""),
        (("g:num->num x:num) num)", |l| _ = l.typed("refused.f", as_f(first::<Value>)), "takes any value as parameter 1"), ""),
        (("@pure @literal x) num)", |l| _ = l.typed("refused.f", as_f(parsed)), "takes a text as parameter 1"), ""),
        (("@mut x:num) num)", |l| _ = l.typed("refused.f", as_f(edge::<u64>)), ""), &mutable),
        (("@closure g:num->num x:num) num)", |l| _ = l.typed("refused.f", as_f(step::<u64, RunStep<u64, u64>>)), ""), &closure),
    ];
    for ((rest, code, what), more) in cases {
        let e = checked(refused(rest, code));
        assert!(e.ends_with(&format!(" {what}{more}")), "{rest}: {e}");
    }
}
