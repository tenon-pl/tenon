//! The command line of `tenonc`: its usage, the files it writes, how it runs Cargo and its errors.
//! Cargo is a stand-in (`FAKE`, compiled by rustc), so no crate is built here; `build.rs` builds
//! some.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const USAGE: &str = "\
usage: tenonc FILE.tn [-o OUT.rs] [--ir] [--main]
       tenonc build FILE.tn [-o DIR] [--debug]
       tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]
       tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]
";

/// Writes its arguments to `args` in the directory it runs in, makes the files a build makes, and
/// writes `FAKE_JSON` to stdout; it fails where `FAKE_FAIL` is set.
const FAKE: &str = r#"
use std::path::PathBuf;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::fs::write("args", args.join(" ")).unwrap();
    let manifest = std::fs::read_to_string("Cargo.toml").unwrap();
    let name = manifest.split("name = \"").nth(1).unwrap().split('"').next().unwrap();
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or("target".into(), PathBuf::from);
    let dir = target.join(if args.contains(&"--release".to_string()) { "release" } else { "debug" });
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)), "an executable").unwrap();
    std::fs::write(dir.join(format!("{}{name}{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX)), "a library").unwrap();
    println!("{}", std::env::var("FAKE_JSON").unwrap_or_default());
    eprintln!("   Compiling {name}\nerror: could not compile `{name}` (bin) due to 7 previous errors");
    std::process::exit(if std::env::var_os("FAKE_FAIL").is_some() { 101 } else { 0 });
}
"#;

const LIB: &str = "(import std.num)\n(crate \"one-lib\" \"1.2\" @feature \"f\")\n(rust one_lib)\n# a + b.\n(extern (add a:num b:num) num)\n";

const LIB2: &str = "(import std.num)\n(import lib)\n(crate \"one-lib\" \"1.2\" @feature \"f\")\n(crate \"two-lib\" @git \"https://example.com/two\" @branch \"main\")\n(rust two_lib)\n# a - b.\n(extern (sub a:num b:num) num)\n";

fn root() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/tenonc-cli");
    std::fs::create_dir_all(&dir).unwrap();
    tenon_rust::cargo::plain_path(&std::fs::canonicalize(dir).unwrap())
}

/// The stand-in for Cargo, compiled once.
fn fake() -> &'static Path {
    static MADE: OnceLock<PathBuf> = OnceLock::new();
    MADE.get_or_init(|| {
        let exe = root().join(format!("cargo{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(root().join("fake.rs"), FAKE).unwrap();
        let out = Command::new("rustc").args(["--edition", "2024", "-o"]).arg(&exe).arg("fake.rs").current_dir(root()).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        exe
    })
}

/// An empty directory `name` with the files `files`.
fn dir(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = root().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (f, text) in files {
        std::fs::write(dir.join(f), text).unwrap();
    }
    dir
}

fn tenonc(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tenonc")).args(args).current_dir(dir).env("CARGO", fake()).env_remove("CARGO_TARGET_DIR").envs(envs.iter().copied()).output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// What `tenonc ARGS` writes to stdout, the crate's path of `dir` written `DIR`.
fn made(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> String {
    let out = tenonc(dir, args, envs);
    assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
    text(&out.stdout).replace(&*dir.to_string_lossy(), "DIR").replace('\\', "/")
}

/// The error of `tenonc ARGS`, which exits with code 1 and writes nothing to stdout.
fn error(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> String {
    let out = tenonc(dir, args, envs);
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(1), String::new()), "{args:?}");
    text(&out.stderr)
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A path of this repository as a generated `Cargo.toml` writes it.
fn repo(path: &str) -> String {
    let p = tenon_rust::cargo::plain_path(&std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap());
    let p = if path.is_empty() { p } else { p.join(path) };
    tenon_rust::cargo::toml_string(&p.to_string_lossy())
}

#[test]
fn wrong_usage_is_told() {
    let d = dir("usage", &[("prog.tn", "1")]);
    let wrong: &[&[&str]] = &[
        &[],
        &["build"],
        &["prog.tn", "-o"],
        &["prog.tn", "other.tn"],
        &["prog.tn", "--debug"],
        &["prog.tn", "--name", "x"],
        &["build", "prog.tn", "other.tn"],
        &["build", "prog.tn", "--ir"],
        &["build", "prog.tn", "--main"],
        &["build", "prog.tn", "--name", "x"],
        &["tenon", "prog.tn", "--name"],
        &["python", "prog.tn", "--release"],
    ];
    for args in wrong {
        let out = tenonc(&d, args, &[]);
        assert_eq!((out.status.code(), text(&out.stdout), text(&out.stderr)), (Some(2), String::new(), USAGE.to_string()), "{args:?}");
    }
}

#[test]
fn a_text_not_split_into_items_is_an_error_at_its_place() {
    const HEAD: &str = "(import std.num)\n(crate \"one-lib\" \"1.2\")\n(rust one_lib)\n# a + b.\n";
    let sources = [
        ("open", "(extern (add a:num b:num) num\n# a.\n(extern (one a:num) num)\n", "5:1: unclosed form: (extern (add a:num b:num) num"),
        ("over", "(extern (add a:num b:num) num))\n", "5:31: unexpected ): it closes no ("),
        ("twice", "(def (f x:num) x))\n", "5:18: unexpected ): it closes no ("),
        ("string", "(extern @rust \"one_lib::add (add a:num b:num) num)\n", "5:15: unclosed string: \"one_lib::add (add a:num b:num) num)"),
    ];
    let mut files = Vec::new();
    for (name, text, _) in sources {
        files.push((format!("{name}.tn"), format!("{HEAD}{text}")));
        files.push((format!("by_{name}.tn"), format!("(import {name})\n(add 1 2)\n")));
        files.push((format!("far_{name}.tn"), format!("(import by_{name})\n(add 1 2)\n")));
    }
    files.push(("prog.tn".into(), "x = 1\ny = (show (x)\n".into()));
    let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (&**f, &**t)).collect();
    let d = dir("split", &files);
    for (name, _, at) in sources {
        let (lib, by, far) = (format!("{name}.tn"), format!("by_{name}.tn"), format!("far_{name}.tn"));
        let want = format!("{lib}:{at}\n");
        for args in [&["tenon", &*lib][..], &["python", &lib], &["tenon", &by], &["build", &by], &[&by], &["build", &far], &["tenon", &far]] {
            assert_eq!(error(&d, args, &[]), want, "{args:?}");
        }
    }
    for args in [&["prog.tn"][..], &["build", "prog.tn"], &["tenon", "prog.tn"]] {
        assert_eq!(error(&d, args, &[]), "prog.tn:2:5: unclosed form: (show (x)\n", "{args:?}");
    }
}

#[test]
fn a_program_is_written_as_a_module_a_main_or_its_ir() {
    let d = dir("module", &[("prog.tn", "(import lib)\n(add 1 2)\n"), ("lib.tn", LIB), ("bad.tn", "(nope 1)\n")]);
    let module = made(&d, &["prog.tn"], &[]);
    for part in ["pub fn run(cx: &Cx) -> Result<Option<String>, Error> {", "pub fn run_with(cx: &Cx, settings: &Settings) -> Result<Option<String>, Error> {", "rt::wrap(rt::host(cx, one_lib::add, "] {
        assert!(module.contains(part), "{part}: {module}");
    }
    assert_eq!(made(&d, &["prog.tn", "-o", "out.rs"], &[]), "");
    assert_eq!(read(d.join("out.rs")), module);
    assert_eq!(made(&d, &["prog.tn", "--main"], &[]), tenon_rust::main_source(&module));
    let ir = made(&d, &["prog.tn", "--ir"], &[]);
    assert!(ir.starts_with("program owned\n") && ir.contains("builtin lib.add declared"), "{ir}");
    assert!(!d.join("prog").exists() && !d.join("args").exists(), "no crate is made");
    assert_eq!(error(&d, &["gone.tn"], &[]), "cannot read gone.tn: entity not found\n");
    assert!(error(&d, &["bad.tn"], &[]).starts_with("bad.tn:1:2: unknown name nope"));
    assert_eq!(error(&d, &["prog.tn", "-o", "no/out.rs"], &[]), "cannot write no/out.rs: entity not found\n");
}

#[test]
fn build_writes_a_crate_and_gives_its_executable() {
    let d = dir("build", &[("my_prog.tn", "(import lib2)\n(import lib)\n(add (sub 2 1) 2)\n"), ("lib.tn", LIB), ("lib2.tn", LIB2)]);
    let exe = std::env::consts::EXE_SUFFIX;
    assert_eq!(made(&d, &["build", "my_prog.tn"], &[]), format!("DIR/my_prog/target/release/my_prog{exe}\n"), "the directory is named as the file");
    assert_eq!(read(d.join("my_prog/args")), "rustc --message-format=json --release -- --diagnostic-width=4000");
    assert_eq!(
        read(d.join("my_prog/Cargo.toml")),
        format!(
            "[package]\nname = \"my_prog\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ntenon-lang = {{ path = {}, default-features = false }}\ntenon-std = {{ path = {}, default-features = false }}\n\"one-lib\" = {{ version = \"1.2\", features = [\"f\"] }}\n\"two-lib\" = {{ git = \"https://example.com/two\", branch = \"main\" }}\n\n[profile.release]\nlto = \"thin\"\n\n[workspace]\n",
            repo(""),
            repo("tenon-std")
        )
    );
    assert_eq!(read(d.join("my_prog/src/main.rs")), made(&d, &["my_prog.tn", "--main"], &[]));
    assert_eq!(made(&d, &["build", "my_prog.tn", "-o", "out", "--debug"], &[]), format!("DIR/out/target/debug/my_prog{exe}\n"));
    assert_eq!(read(d.join("out/args")), "rustc --message-format=json -- --diagnostic-width=4000");
    let target = d.join("elsewhere");
    assert_eq!(made(&d, &["build", "my_prog.tn"], &[("CARGO_TARGET_DIR", &target.to_string_lossy())]), format!("DIR/elsewhere/release/my_prog{exe}\n"));
}

#[test]
fn the_tenon_crates_come_from_the_source_tree_or_else_from_crates_io() {
    use tenon_rust::cargo::{source_tree, tenon_dependencies};
    let tree = source_tree(Path::new(env!("CARGO_MANIFEST_DIR")));
    let root = tenon_rust::cargo::plain_path(&std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap());
    assert_eq!(tree, Some(root));
    let registry = dir("registry", &[]);
    for (package, parent) in [("tenon-rust-0.1.0", ""), ("tenon-rust", "[package]\nname = \"other\"\n")] {
        std::fs::write(registry.join("Cargo.toml"), parent).unwrap();
        std::fs::create_dir_all(registry.join(package)).unwrap();
        assert_eq!(source_tree(&registry.join(package)), None, "{package} under {parent:?}");
    }
    assert_eq!(
        tenon_dependencies(None, "0.1.0", true),
        "tenon-lang = { version = \"=0.1.0\", default-features = false }\ntenon-std = { version = \"=0.1.0\", default-features = false }\ntenon-py = { version = \"=0.1.0\", default-features = false, features = [\"extension-module\"] }\n"
    );
    assert_eq!(
        tenon_dependencies(tree.as_deref(), "0.1.0", false),
        format!("tenon-lang = {{ path = {}, default-features = false }}\ntenon-std = {{ path = {}, default-features = false }}\n", repo(""), repo("tenon-std"))
    );
}

#[test]
fn tenon_writes_a_crate_registering_the_libraries() {
    let d = dir("tenon", &[("prog.tn", "(import lib2)\n"), ("lib.tn", LIB), ("lib2.tn", LIB2)]);
    let exe = std::env::consts::EXE_SUFFIX;
    assert_eq!(made(&d, &["tenon", "prog.tn", "lib.tn"], &[]), format!("DIR/tenon/target/release/tenon{exe}\n"));
    let main = read(d.join("tenon/src/main.rs"));
    let order: Vec<&str> = main.lines().filter(|l| l.starts_with("/// The library of module ")).collect();
    assert_eq!(order, ["/// The library of module lib.", "/// The library of module lib2."], "a library after those it imports, once");
    assert!(main.ends_with("    tenon_lang::shell::main(vec![tenon_std::library(), tenon_std::sys::library(), library_0(), library_1()], &tenon_lang::shell::args())\n}\n"), "{main}");
    assert!(main.contains("    lib.glue(\"lib.add\", tenon_lang::Named { f: w1, path: \"one_lib::add\" });\n"), "{main}");
    assert_eq!(made(&d, &["tenon", "lib.tn", "--name", "tenon-lib", "--debug"], &[]), format!("DIR/tenon-lib/target/debug/tenon-lib{exe}\n"));
}

#[test]
fn python_writes_an_extension_module() {
    let d = dir("python", &[("lib.tn", LIB)]);
    let file = |n: &str| if cfg!(windows) { format!("{n}.pyd") } else { format!("{n}.abi3.so") };
    assert_eq!(made(&d, &["python", "lib.tn"], &[]), format!("DIR/tenon/{}\n", file("tenon")));
    assert_eq!(made(&d, &["python", "lib.tn", "--name", "libs"], &[]), format!("DIR/libs/{}\n", file("libs")));
    assert_eq!(read(d.join("libs").join(file("libs"))), "a library", "the library built, copied");
    assert_eq!(read(d.join("libs/args")), "rustc --message-format=json --release -- --diagnostic-width=4000");
    assert_eq!(
        read(d.join("libs/Cargo.toml")),
        format!(
            "[package]\nname = \"libs\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\nname = \"libs\"\ncrate-type = [\"cdylib\"]\n\n[build-dependencies]\npyo3-build-config = \"0.29\"\n\n[dependencies]\ntenon-lang = {{ path = {}, default-features = false }}\ntenon-std = {{ path = {}, default-features = false }}\ntenon-py = {{ path = {}, default-features = false, features = [\"extension-module\"] }}\n\"one-lib\" = {{ version = \"1.2\", features = [\"f\"] }}\npyo3 = {{ version = \"0.29\", features = [\"abi3-py38\"] }}\n\n[profile.release]\nlto = \"thin\"\n\n[workspace]\n",
            repo(""),
            repo("tenon-std"),
            repo("tenon-py")
        )
    );
    assert!(read(d.join("libs/src/lib.rs")).ends_with("fn libraries() -> Vec<tenon_lang::Library> {\n    vec![tenon_std::library(), library_0()]\n}\n\n/// Checks and runs Tenon programs (https://github.com/tenon-pl/tenon), with std and the libraries of lib.tn.\n///\n/// run(source) reads, checks and runs a program and gives its value; check(source) gives its\n/// warnings; Program reads and checks once to run many times; Session is an interactive session.\n/// Errors are libs.Error. Programs import the module std.sys after use_sys().\n#[pyo3::pymodule]\n#[pyo3(name = \"libs\")]\nmod py_module {\n    #[pymodule_export]\n    use tenon_py::{Error, Foreign, Function, Program, Session, Tagged, check, run, use_sys};\n\n    #[pymodule_init]\n    fn init(_m: &pyo3::Bound<'_, pyo3::types::PyModule>) -> pyo3::PyResult<()> {\n        tenon_py::init(super::libraries);\n        Ok(())\n    }\n}\n"));
    assert_eq!(read(d.join("libs/build.rs")), "fn main() {\n    pyo3_build_config::add_extension_module_link_args();\n}\n");
    assert!(read(d.join("libs/pyproject.toml")).contains("requires = [\"maturin>=1.8,<2\"]\n"));
}

#[test]
fn what_cannot_be_built_is_told() {
    let other = LIB.replace("1.2", "1.3").replace("add", "add2");
    let d = dir(
        "errors",
        &[
            ("prog.tn", "(import lib)\n(add 1 2)\n"),
            ("two.tn", "(import lib)\n(import other)\n(add 1 (add2 1 2))\n"),
            ("plain.tn", "1 + 1\n"),
            ("my prog.tn", "1 + 1\n"),
            ("1st.tn", "1 + 1\n"),
            ("lib.tn", LIB),
            ("other.tn", &other),
            ("wrong.tn", &format!("{LIB}(def (f x) (nope x))\n")),
            ("gone.tn", "(import std.num)\n(crate \"gone\" @path \"no-such-dir\")\n(rust gone)\n# a.\n(extern (a n:num) num)\n"),
            ("uses_gone.tn", "(import gone)\n(a 1)\n"),
        ],
    );
    let package = "a package's name is ASCII letters, digits, - and _, starting with a letter or _";
    let python = "a Python module's name is ASCII letters, digits and _, not starting with a digit";
    let cases: &[(&[&str], String)] = &[
        (&["build", "two.tn"], "crate \"one-lib\" is declared differently by lib and other".into()),
        (&["build", "lib.tn"], "lib.tn is a library source (it has (crate ...) or (rust ...)), which a program imports, not a program".into()),
        (&["lib.tn"], "lib.tn is a library source (it has (crate ...) or (rust ...)), which a program imports, not a program".into()),
        (&["build", "my prog.tn"], format!("my prog.tn: {package}")),
        (&["build", "1st.tn"], format!("1st.tn: {package}")),
        (&["tenon", "lib.tn", "--name", "a.b"], format!("--name a.b: {package}")),
        (&["tenon", "lib.tn", "--name", "1a"], format!("--name 1a: {package}")),
        (&["python", "lib.tn", "--name", "a-b"], format!("--name a-b: {python}")),
        (&["python", "lib.tn", "--name", "1a"], format!("--name 1a: {python}")),
        (&["tenon", "plain.tn", "1st.tn"], "plain.tn 1st.tn declare and import no library source (a file with (crate ...) or (rust ...))".into()),
    ];
    for (args, e) in cases {
        assert_eq!(error(&d, args, &[]), format!("{e}\n"), "{args:?}");
    }
    let wrong = error(&d, &["tenon", "wrong.tn"], &[]);
    assert_eq!(wrong, "wrong.tn:6:13: unknown name nope; did you mean none?\n", "a library source read from a file is named by its module, not by the file's path");
    let gone = error(&d, &["build", "uses_gone.tn"], &[]);
    assert!(gone.starts_with("crate \"gone\" of gone: @path ") && gone.ends_with("no-such-dir: entity not found\n"), "{gone}");
    assert_eq!(error(&d, &["build", "prog.tn"], &[("CARGO", "no-such-cargo")]), "cannot run no-such-cargo: entity not found\n");
}

/// Errors elsewhere than in the calls of library functions are written as rustc gives them, once
/// each, and counted; Cargo's own count is left out.
#[test]
fn errors_elsewhere_are_written_as_rustc_gives_them() {
    let d = dir("elsewhere", &[("prog.tn", "(import lib)\n(add 1 2)\n"), ("lib.tn", LIB)]);
    let failed = |json: &str| error(&d, &["build", "prog.tn", "-o", "out"], &[("FAKE_FAIL", "1"), ("FAKE_JSON", json)]);
    assert_eq!(failed(""), "   Compiling prog\ncargo build of out failed\n");
    let message = |text: &str| format!(r#"{{"reason":"compiler-message","target":{{"src_path":"/lib.rs"}},"message":{{"level":"error","message":"m","rendered":"{text}\n","spans":[{{"is_primary":true,"byte_start":0}}]}}}}"#);
    let aborting = r#"{"reason":"compiler-message","target":{"src_path":"/lib.rs"},"message":{"level":"error","message":"aborting","rendered":"aborting\n","spans":[]}}"#;
    assert_eq!(failed(&format!("{}\n{aborting}", message("error: one"))), "   Compiling prog\nerror: one\ncargo build of out failed: 1 error\n");
    assert_eq!(failed(&[message("error: one"), message("error: two"), message("error: one")].join("\n")), "   Compiling prog\nerror: one\nerror: two\ncargo build of out failed: 2 errors\n");
}

/// The fenced blocks of `docs/NAME.md`, each its lines, without the line ends' comments.
fn blocks(name: &str) -> Vec<Vec<String>> {
    let text = read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs").join(name)).replace("\r\n", "\n");
    let fenced = text.split("\n").fold((Vec::new(), false), |(mut out, inside): (Vec<Vec<String>>, bool), l| match (l.trim().starts_with("```"), inside) {
        (true, true) => (out, false),
        (true, false) => {
            out.push(Vec::new());
            (out, true)
        }
        (false, true) => {
            out.last_mut().unwrap().push(l.split(" #").next().unwrap().trim().to_string());
            (out, true)
        }
        (false, false) => (out, false),
    });
    fenced.0
}

/// The example of `docs/tenonc.md` section 1 compiles, and the declarations the document quotes
/// are those of `tests/plain`.
#[test]
fn the_examples_of_the_document_are_those_tested() {
    for name in ["tenonc.md", "tenonc_cn.md"] {
        let found = blocks(name);
        let file = |i: usize| found[i].join("\n").replace("# regex.tn", "#").replace("# prog.tn", "#");
        let d = dir(&format!("example-{name}"), &[("regex.tn", &file(0)), ("prog.tn", &file(1))]);
        let module = made(&d, &["prog.tn"], &[]);
        assert!(module.contains("rt::wrap(rt::host(cx, regex::Regex::new, (rt::Pass::pass(&lit0(), &mut Default::default()),))).ok(\"regex.compile\")?"), "{module}");
        let plain = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plain");
        let tested: Vec<String> = std::fs::read_dir(plain).unwrap().flat_map(|f| read(f.unwrap().path()).lines().map(|l| l.trim().to_string()).collect::<Vec<_>>()).collect();
        let quoted: Vec<&String> = found[2..].iter().flatten().filter(|l| ["(extern", "(foreign", "(impl", "(crate", "(def"].iter().any(|w| l.starts_with(w))).collect();
        assert!(quoted.len() > 30, "{name}: {}", quoted.len());
        let missing: Vec<&&String> = quoted.iter().filter(|l| !tested.contains(l)).collect();
        assert!(missing.is_empty(), "{name}: {missing:?}");
    }
}
