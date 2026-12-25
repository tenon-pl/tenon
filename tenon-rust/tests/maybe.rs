//! A library without std putting `@rust Option` on `(maybe a) <nothing | just: a>` in a source
//! that declares `(rust crate::lib)`: a program on it, compiled to Rust (each a crate under
//! `target/tenon-rust-maybe`) and run, writes what the closure compilation writes, and only its
//! `extern` items have Rust paths; its foreign type `w` and m2's, also named `w`, are each their
//! own Rust type. A process installs one set of libraries, so this is a binary of its own.

#![forbid(unsafe_code)]

#[path = "maybe/lib.rs"]
mod lib;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use tenon_lang::{Full, Options, Program, Sym, execute};

const PROGRAM: &str = "\
(def @junction (apply step x) (step x))
(def @junction (when step o) (case (just v) (just (step v)) nothing nothing o))
(def @convert (just x) (just x))
(def (or0 o:(maybe w)) (case (just v) v nothing 0 o))
(note (5 |> or0))
(note_maybe (4 |> just |> inc))
(note_maybe (3 |> inc |> just))
(note_maybe nothing)
(note (twice 4))
(import @qualified m.m2)
(m2.note (m2.seven))
(def (keep x:m2.w) x)
(m2.note (keep (m2.seven)))
";

const WRITES: &str = "5\n5\n4\nnothing\n8\n7\n7\n";

/// The implementation of `eq` binds the global variable the host function comparing it is given.
const BINDS: &str = "\
(type bag <full: w | empty>)
p = (full 1)
(def (held) (case (full n) n empty 0 p))
(impl (eq bag) (def (== x:bag y:bag) p = empty |> (held) + (case (full n) n empty 0 x)))
(note (alike p))
(note (held))
(def (f x:bag) (alike x))
(note (f p))
";

/// `has`, lent the global variable, compares with a host function.
const COMPARES: &str = "\
(type bag <full: w | empty>)
p = (full 1)
(def (set n:w) p = (full n) |> n)
(def (has b:bag n:w) (case (full m) (n == m) empty 0 b))
(note (set 2))
(note (has p 1))
";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn only_extern_items_have_rust_paths() {
    tenon_lang::install(vec![lib::library()]).unwrap_or_else(|e| panic!("{e}"));
    let path = |name: &str| tenon_lang::ir::extern_path(Full::new(Sym::of("m"), Sym::of(name))).map(|p| p.to_string());
    assert_eq!(path("note").as_deref(), Some("crate::lib::note"));
    assert_eq!(path("+").as_deref(), Some("crate::lib::add"));
    assert_eq!(path("(twice w).twice").as_deref(), Some("crate::lib::twice"));
    for name in ["just", "nothing", "maybe", "twice", "inc", "w"] {
        assert_eq!(path(name), None, "{name}");
    }
}

#[test]
fn compiled_code_holds_the_declared_option_tags_as_rust_option() {
    both_paths("option", PROGRAM, WRITES);
}

#[test]
fn a_comparison_binds_the_global_variable_a_host_function_compares() {
    both_paths("binds", BINDS, "1\n1\n1\n");
}

#[test]
fn a_comparison_of_a_host_function_binds_no_global_variable() {
    both_paths("compares", COMPARES, "2\n1\n");
}

/// `program` writes `writes` in process, and compiled to Rust in the crate `name` and run.
fn both_paths(name: &str, program: &str, writes: &str) {
    tenon_lang::install(vec![lib::library()]).unwrap_or_else(|e| panic!("{e}"));
    let mut prog = Program::new();
    prog.read(program.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let (c, _) = prog.finish().unwrap_or_else(|e| panic!("{e}"));
    let out = Rc::new(RefCell::new(String::new()));
    let o = out.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| o.borrow_mut().push_str(s))), ..Options::default() };
    execute(&c, &options).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(*out.borrow(), writes);

    let module = tenon_rust::compile(&c).unwrap_or_else(|e| panic!("{}", e.message()));
    let root = root();
    let dir = root.join("target/tenon-rust-maybe").join(name);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let manifest = format!(
        "[package]\nname = \"tenon-rust-maybe-{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ntenon-lang = {{ path = {:?}, default-features = false }}\n\n[workspace]\n",
        root.display().to_string().replace('\\', "/")
    );
    std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    let lib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/maybe/lib.rs");
    let main = format!(
        "#[path = {:?}]\nmod lib;\n\n#[allow({})]\nmod prog {{\n{module}\n}}\n\nfn main() {{\n    tenon_lang::install(vec![lib::library()]).unwrap_or_else(|e| panic!(\"{{e}}\"));\n    let options = tenon_lang::Options {{ output: Some(std::rc::Rc::new(|s: &str| print!(\"{{s}}\"))), ..tenon_lang::Options::default() }};\n    tenon_lang::rt::run(&options, prog::run).unwrap_or_else(|e| panic!(\"{{e}}\"));\n}}\n",
        lib.display().to_string().replace('\\', "/"),
        tenon_rust::ALLOW
    );
    std::fs::write(dir.join("src/main.rs"), main).unwrap();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let target = root.join("target/tenon-rust-maybe/target");
    // A build-dir of the user's cargo config may be one for each workspace: every crate here would build tenon-lang again.
    let shared = [("CARGO_TARGET_DIR", &target), ("CARGO_BUILD_BUILD_DIR", &target)];
    let built = std::process::Command::new(&cargo).args(["build", "--quiet"]).current_dir(&dir).envs(shared).output().unwrap();
    assert!(built.status.success(), "the generated crate does not build:\n{}", String::from_utf8_lossy(&built.stderr));
    let exe = target.join("debug").join(format!("tenon-rust-maybe-{name}{}", std::env::consts::EXE_SUFFIX));
    let ran = std::process::Command::new(&exe).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n"), writes);
}
