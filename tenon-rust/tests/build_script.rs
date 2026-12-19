//! What a host's `build.rs` calls: `tenon_rust::declared` and `tenon_rust::build`. Each case runs
//! in a process of its own (this test binary again, the case named in `CASE`), as a build script
//! does, its `OUT_DIR` a directory of its own.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

const CASE: &str = "TENON_BUILD_CASE";

const HOST: &str = "\
# The module host.

(import std.num)

(rust crate::host)

# A box.
(foreign @clone thing obj)
# A count.
(foreign @rust u32 count word)
# A size.
(foreign @rust f32 size float)
# A cell of a.
(foreign @rust crate::host::Cell (cell a) obj)
# A wrapping number.
(foreign @rust std::num::Wrapping<u64> wrapped word)

# A thing.
(extern (make n:num) thing)
# Things are equal.
(impl (eq thing) (extern @rust crate::host::same @pure (== x:thing y:thing) num))
# f of n.
(extern (run f:num->num n:num) num)
# x as it is.
(extern (skip x:a) a)
# x where it equals itself.
(extern (check x:a) a where a: eq)
# n changed.
(extern (bump @mut n:num) num)
# n as a u8.
(extern (low @rust u8 n:num) num)
";

const JAR: &str = "\
(import std.num)
(import std.io)
(rust crate)
# A jar.
(foreign @rust crate::Jar jar obj)
# A jar of n.
(extern @rust crate::jar (jar n:num) jar)
(impl @structural (eq jar) (extern @rust crate::same @pure (== x:jar y:jar) num))
(impl @structural (show jar) (extern @rust crate::shown @pure (show x:jar) text))
";

#[derive(Clone)]
struct Jar(i64);

impl tenon_lang::Foreign for Jar {
    const NAME: &'static str = "jar";
    fn same(&self, o: &Jar) -> bool {
        self.0 == o.0
    }
    fn show(&self) -> String {
        format!("jar {}", self.0)
    }
}

fn jar(n: i64) -> Jar {
    Jar(n)
}

fn same(a: &Jar, b: &Jar) -> i64 {
    tenon_lang::Foreign::same(a, b) as i64
}

fn shown(a: &Jar) -> String {
    tenon_lang::Foreign::show(a)
}

/// A program compiled on the library `lib` of the source `JAR`.
fn on_jars(mut lib: tenon_lang::Library) -> Result<(), tenon_lang::Error> {
    lib.source("jars", JAR, "");
    tenon_lang::install(vec![tenon_std::library(), lib])?;
    let c = tenon_rust::read("(import jars)\n(print ((jar 1) == (jar 1)) (jar 2))")?;
    assert!(tenon_rust::compile(&c)?.contains("rt::Same::same("));
    Ok(())
}

fn cases(name: &str) -> Result<(), tenon_lang::Error> {
    let build = |programs: &[(&str, &str)], registration| {
        tenon_rust::build(tenon_rust::Build {
            libraries: vec![tenon_std::library(), tenon_rust::declared("host", &[("host", "host.tn")], &["host"])?],
            programs,
            out: "programs.rs",
            registration,
        })
    };
    match name {
        "programs" => build(&[("one", "one.tn"), ("two", "sub/two.tn")], Some(("host", "registered.rs"))),
        "no_source" => tenon_rust::declared("host", &[("host", "gone.tn")], &[]).map(drop),
        "no_path" => {
            let mut lib = tenon_lang::Library::declared("host");
            lib.source("bare", "# A thing.\n(foreign thing obj)\n", "");
            tenon_lang::install(vec![tenon_std::library(), lib])?;
            tenon_rust::host_registration("host").map(drop)
        }
        "no_library" => {
            tenon_lang::install(vec![tenon_std::library()])?;
            tenon_rust::host_registration("host").map(drop)
        }
        "jars_declared_by_a_host" => on_jars(tenon_lang::Library::declared_host("jars")),
        "jars_of_a_host" => {
            let mut lib = tenon_lang::Library::new("jars");
            lib.foreign::<Jar>(tenon_lang::rust_path!(crate::Jar));
            lib.typed("jars.jar", tenon_lang::Named { f: jar, path: tenon_lang::rust_path!(crate::jar) });
            lib.typed("jars.(eq jar).==", tenon_lang::Named { f: same, path: tenon_lang::rust_path!(crate::same) });
            lib.typed("jars.(show jar).show", tenon_lang::Named { f: shown, path: tenon_lang::rust_path!(crate::shown) });
            on_jars(lib)
        }
        "jars_declared" => on_jars(tenon_lang::Library::declared("jars")),
        "no_program" => build(&[("gone", "gone.tn")], None),
        "bad_program" => build(&[("bad", "bad.tn")], None),
        "no_out_dir" => build(&[], None),
        _ => panic!("a case"),
    }
}

fn dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/tenon-rust-script");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    for (f, text) in [("host.tn", HOST), ("one.tn", "(make 1)\n1\n"), ("sub/two.tn", "(import lib)\n(three)\n"), ("sub/lib.tn", "(def (three) 3)\n"), ("bad.tn", "(nope 1)\n")] {
        std::fs::write(dir.join(f), text).unwrap();
    }
    dir
}

/// What the case `name` writes to stdout, and its error.
fn run(name: &str, out_dir: bool) -> (String, String) {
    let dir = dir();
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["a_build_script_writes_the_programs_and_the_registration", "--exact", "--nocapture", "--test-threads=1"]).env(CASE, name).env_remove("OUT_DIR").current_dir(&dir);
    if out_dir {
        c.env("OUT_DIR", "out");
    }
    let out = c.output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let wrote = stdout.lines().filter_map(|l| l.find("cargo:").map(|i| &l[i..])).collect::<Vec<_>>().join("\n");
    (wrote, stdout.lines().find_map(|l| l.strip_prefix("ERROR: ")).unwrap_or_default().to_string())
}

#[test]
fn a_build_script_writes_the_programs_and_the_registration() {
    if let Ok(name) = std::env::var(CASE) {
        println!();
        if let Err(e) = cases(&name) {
            println!("ERROR: {}", e.report());
        }
        return;
    }
    let (wrote, error) = run("programs", true);
    assert_eq!(error, "");
    assert_eq!(wrote, "cargo:rerun-if-changed=host.tn\ncargo:rerun-if-changed=one.tn\ncargo:rerun-if-changed=sub/two.tn");
    let out = |f: &str| std::fs::read_to_string(dir().join("out").join(f)).unwrap();
    let programs = out("programs.rs");
    let head = |m: &str| format!("#[allow({})]\npub mod {m} {{\n", tenon_rust::ALLOW);
    assert!(programs.starts_with(&head("one")) && programs.contains(&format!("\n}}\n\n{}", head("two"))), "{programs}");
    assert_eq!(
        out("registered.rs"),
        "\
/// Registers the code of the library's items the host has not registered (`tenon_rust::host_registration`).
pub(crate) fn register(l: &mut tenon_lang::Library) {
    if !l.has_type(\"thing\") {
        l.foreign::<crate::host::thing>(\"crate::host::thing\");
    }
    if !l.has_type(\"count\") {
        l.word::<u32>(\"count\", \"u32\");
    }
    if !l.has_type(\"size\") {
        l.carried::<f32>(\"size\", \"f32\", tenon_lang::Carrier::Float);
    }
    if !l.has_type(\"wrapped\") {
        l.word::<std::num::Wrapping<u64>>(\"wrapped\", \"std::num::Wrapping<u64>\");
    }
    if !l.has_code(\"host.make\") {
        l.typed(\"host.make\", tenon_lang::Named { f: crate::host::make, path: \"crate::host::make\" });
    }
    if !l.has_code(\"host.(eq thing).==\") {
        l.typed(\"host.(eq thing).==\", tenon_lang::Named { f: crate::host::same, path: \"crate::host::same\" });
    }
}
",
        "the generic items, and those with @mut or @rust parameters, are the host's to register"
    );
    for (name, out_dir, e) in [
        ("no_source", true, "cannot read gone.tn: entity not found"),
        ("no_program", true, "cannot read gone.tn: entity not found"),
        ("bad_program", true, "bad.tn:1:2: unknown name nope; did you mean none?"),
        ("no_path", true, "the foreign type host.bare.thing declares no Rust path"),
        ("no_library", true, "no library host with sources is installed"),
        ("jars_declared_by_a_host", true, ""),
        ("jars_of_a_host", true, ""),
        ("jars_declared", true, "jars.(eq jar): @structural says the impl compares as tenon_lang::Foreign does, which a library type without @clone need not implement: write the impl without @structural (tenonc.md 5)"),
        ("no_out_dir", false, "OUT_DIR is not set: build runs in a build script"),
    ] {
        assert_eq!(run(name, out_dir).1, e, "{name}");
    }
}
