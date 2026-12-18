//! A program run by `tenon` and as the executable of `tenonc --main` (`docs/tenonc.md`) gives the
//! same: what it writes to stdout and stderr, in that order, and its exit code, also where
//! nothing reads one of them or stdout cannot be written; the programs fail only by `assert`. A
//! recursion deeper than `tenon` allows runs compiled.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The files the programs import, whose statements run where they are imported.
const FILES: [(&str, &str); 2] = [
    ("first.tn", "(print \"first\")\nk = 4\n(print \"first\" k)\n"),
    ("second.tn", "(import first)\n(print \"second\" k)\nm = 5\n(def (up n:num) n + m)\n"),
];

/// The programs, and whether each fails.
const PROGRAMS: [(&str, bool); 17] = [
    ("1 + 2", false),
    ("x = 1", false),
    ("(print 1)\nx = 2", false),
    ("(print \"a\")\n(print \"b\" 2)\n(\"c\", 3)", false),
    ("\"two lines ü\"", false),
    ("\"\"", false),
    ("(print \"before\")\n(assert 0 \"stopped\")\n(print \"after\")", true),
    ("(assert 0 \"two lines\")\n1", true),
    ("(def @junction (apply step x) (step x))\n(def (f n:num) (print \"f\" n) |> (assert (n < 3) \"n\") |> (if (n == 9) 0 (f (n + 1)) 0))\n(f 0)", true),
    ("(def (check n:num) (assert (n < 3) \"too big\") |> n)\n(list.map check (list.concat (list.one 1) (list.one 5)))", true),
    ("(import second)\n(print \"own\" m)\n(up 1)", false),
    ("(print \"own\")\n(import first)\n(import second)\nj = 9\n(print j k m)\n(up 1)", false),
    ("(import first)\n(assert 0 \"after the import\")\n(import second)", true),
    ("(case (some v:num) v none 7 (list.index 5 (list.one 1)))", false),
    ("k = ((print \"right\") |> 3)\n(print k)\nj = k + 1\n(print j)\nj", false),
    ("(list.concat (list.one 1) (list.one 2))", false),
    ("(def (f x:num) (print \"f\") |> 1)\n(print (f 2))\n3", false),
];

/// A recursion 20 times deeper than `tenon` allows by default (`Options::max_depth`), and the
/// value it gives compiled.
const DEEP: (&str, &str) = ("(def @junction (apply step x) (step x))\n(def (down n:num) (f (n - 1)) + 1)\n(def (f n:num) (if (n == 0) 0 (down n) 0))\n(print \"deep\")\n(f 20000)", "20000\n");

/// What the stdout or stderr of a command is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sink {
    /// Read to its end.
    Read,
    /// A pipe nothing reads.
    Closed,
    /// `/dev/full`.
    Full,
}

impl Sink {
    fn stdio(self) -> Stdio {
        match self {
            Sink::Read => Stdio::piped(),
            Sink::Closed => Stdio::from(std::io::pipe().unwrap().1),
            Sink::Full => Stdio::from(std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap()),
        }
    }
}

const FULL: &str = "cannot write to stdout: No space left on device (os error 28)\n";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Writes `text` to `path` where it holds another, so that cargo builds again only what changed.
fn put(path: &Path, text: &str) {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return;
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What a command gives: its exit code, its stdout and its stderr.
fn ran(c: &mut Command, stdout: Sink, stderr: Sink) -> (Option<i32>, String, String) {
    c.stdout(stdout.stdio()).stderr(stderr.stdio());
    let out = c.spawn().unwrap().wait_with_output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    // A panic names its thread with a number of the process.
    let err = text(&out.stderr).split("\nthread '").enumerate().map(|(i, p)| if i == 0 { p.to_string() } else { p.split_once(") ").unwrap_or(("", p)).1.to_string() }).collect();
    (out.status.code(), text(&out.stdout), err)
}

#[test]
fn a_main_program_writes_and_exits_as_tenon_does() {
    tenon_lang::install(vec![tenon_std::library()]).unwrap_or_else(|e| panic!("{e}"));
    let (root, dir) = (root(), root().join("target/tenon-rust-main"));
    let files = dir.join("files");
    FILES.iter().for_each(|(name, text)| put(&files.join(name), text));
    let path = |p: PathBuf| format!("{:?}", p.display().to_string().replace('\\', "/"));
    let mut manifest = format!(
        "[package]\nname = \"tenon-rust-main\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ntenon-lang = {{ path = {}, default-features = false }}\ntenon-std = {{ path = {}, default-features = false }}\n\n[workspace]\n\n[profile.dev]\ndebug = false\nincremental = false\n\n[[bin]]\nname = \"tenon\"\npath = {}\n",
        path(root.clone()),
        path(root.join("tenon-std")),
        path(root.join("tenon-std/src/bin/tenon.rs")),
    );
    let mut warnings = Vec::new();
    for (k, source) in PROGRAMS.iter().map(|p| p.0).chain([DEEP.0]).enumerate() {
        put(&files.join(format!("p{k}.tn")), source);
        let mut p = tenon_lang::Program::in_dir(&files);
        let named = tenon_lang::Text::from(source.to_string()).named(files.join(format!("p{k}.tn")).display().to_string());
        let (c, warned) = p.read(named).and_then(|_| p.finish()).unwrap_or_else(|e| panic!("{source}: {e}"));
        warnings.push(warned);
        put(&dir.join(format!("src/bin/p{k}.rs")), &tenon_rust::main_source(&tenon_rust::compile(&c).unwrap()));
        manifest += &format!("\n[[bin]]\nname = \"p{k}\"\npath = \"src/bin/p{k}.rs\"\n");
    }
    put(&dir.join("Cargo.toml"), &manifest);
    std::fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock")).unwrap();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo).args(["build", "--quiet"]).current_dir(&dir).env("CARGO_TARGET_DIR", dir.join("target")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let exe = |name: &str| dir.join("target/debug").join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let full = cfg!(target_os = "linux");
    for (k, &(source, fails)) in PROGRAMS.iter().enumerate() {
        let tenon = |out, err| ran(Command::new(exe("tenon")).arg(files.join(format!("p{k}.tn"))), out, err);
        let made = |out, err| ran(&mut Command::new(exe(&format!("p{k}"))), out, err);
        let warned: String = warnings[k].iter().map(|w| format!("warning: {w}\n")).collect();
        let (code, value, err) = made(Sink::Read, Sink::Read);
        eprintln!("{source}\n=> {code:?} {value:?} {err:?}\n");
        assert_eq!(code, Some(i32::from(fails)), "{source}");
        // `tenonc` writes the warnings, not the program it makes.
        assert_eq!(tenon(Sink::Read, Sink::Read), (code, value.clone(), format!("{warned}{err}")), "{source}");
        let (gone, no_value) = (String::new(), value.is_empty());
        assert_eq!(made(Sink::Closed, Sink::Read), (code, gone.clone(), err.clone()), "{source}");
        assert_eq!(tenon(Sink::Closed, Sink::Read), (code, gone.clone(), format!("{warned}{err}")), "{source}");
        for run in [&tenon as &dyn Fn(Sink, Sink) -> _, &made] {
            assert_eq!(run(Sink::Read, Sink::Closed), (code, value.clone(), gone.clone()), "{source}");
            assert_eq!(run(Sink::Closed, Sink::Closed), (code, gone.clone(), gone.clone()), "{source}");
        }
        if full {
            let (code, why) = if no_value { (code, "") } else { (Some(1), FULL) };
            assert_eq!(made(Sink::Full, Sink::Read), (code, gone.clone(), format!("{err}{why}")), "{source}");
            assert_eq!(tenon(Sink::Full, Sink::Read), (code, gone.clone(), format!("{warned}{err}{why}")), "{source}");
            assert_eq!(made(Sink::Full, Sink::Full), (code, gone.clone(), gone.clone()), "{source}");
        }
    }
    let k = PROGRAMS.len();
    let deep = ran(&mut Command::new(exe(&format!("p{k}"))), Sink::Read, Sink::Read);
    assert_eq!(deep, (Some(0), DEEP.1.to_string(), "deep\n".to_string()), "{}", DEEP.0);
    let (code, _, err) = ran(Command::new(exe("tenon")).arg(files.join(format!("p{k}.tn"))), Sink::Read, Sink::Read);
    assert_eq!(code, Some(1), "{err}");
    assert!(err.starts_with("deep\n") && err.contains("recursion deeper than 2000 calls in"), "{err}");
    let lines = files.join("lines.txt");
    put(&lines, "1 + 2\n(print 4)\n5\n");
    let repl = |out, err| ran(Command::new(exe("tenon")).arg("repl").stdin(std::fs::File::open(&lines).unwrap()), out, err);
    let (code, text, err) = repl(Sink::Read, Sink::Read);
    assert_eq!((code, err.as_str()), (Some(0), "4\n"), "{text}");
    assert_eq!(repl(Sink::Read, Sink::Closed), (Some(0), text, String::new()));
    assert_eq!(repl(Sink::Closed, Sink::Read), (Some(0), String::new(), String::new()));
    let tenonc = |out, err| ran(Command::new(env!("CARGO_BIN_EXE_tenonc")).arg(files.join("p0.tn")), out, err);
    assert_eq!(tenonc(Sink::Closed, Sink::Read), (Some(0), String::new(), String::new()));
    if full {
        assert_eq!(repl(Sink::Full, Sink::Read), (Some(1), String::new(), FULL.into()));
        assert_eq!(tenonc(Sink::Full, Sink::Read), (Some(1), String::new(), FULL.into()));
    }
}
