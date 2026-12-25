//! `tenonc build`: programs that only declare and call a Rust library knowing nothing of Tenon
//! (`tests/plain-lib`, declared by `tests/plain/plain.tn`) compiled into crates of their own
//! (`target/tenon-rust-build/NAME`, debug), built and run; `tenonc tenon`: the same programs run
//! in process by the `tenon` it builds with the library registered, named `tenon` or by `--name`.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// What `tests/plain/prog.tn` writes to stderr before its error, `PARSE` compiled and
/// `PROG_ERROR` in process.
const PROG: &str = "5 42\n1 0\n3 3\nhello, tenon QUIET\n[1, 2, 3, 4] 55\n4 none\n-7 2.5\n[2, 4, 6]\n\
    128 13330 8 -128 -7000\n-3 -3 none [-3, -1, 1]\n6.75 -7 2 none\n\
    5 8\n<2 5> <1 5> none 1 0\n[<0 0>, <1 1>, <2 2>] [<0 0>, <1 1>, <2 2>]\nDot Line(4)\n7 <6 2> 6 [0, 1, 2]\n6 4 0\n\
    4 gz none txt none 3 of them\nin 131 plain [x, yy, z]\nx+yy+z yy none [A, B]\n\
    two none (ABC, 3) 12\n6 5\n[(ab, 2), (c, 1)] 5 [a, b] none 3 0\n\
    [[1], [1, 2], [1, 2, 3]] [1, 3, 6] [4, none] [p<1 2>]\n\
    x none [2, 3, 4] [a, b] two (bbb, 3) a/b\n\
    [0, 1, 2] [a, bb, c] [(0, x), (1, y)] [1, 2, 3]\n5 1 10 ONCE 6\n<7> <x> [\"a\", \"b\"] Some(1.5) None Rect(2, 3) Square(2) 6 9\n2 [amber, amber] [none, none] (green 4) none\n[1, 2, 9] [1, 2] [1, 2, 3, 4] (50, 5) ABC (6, 6) full [0, 0] [1, 2] abc\n([1, 2], [3, 4]) (500, 5, hi!) ([1], [1, 2, 2]) [1, 2] ([1, 2], [1, 2, 3, 4, 3, 4])\n5 10 42 7 [7] 3 [1, 1, 2, 3]\n123\n";

/// The error of a library function compiled code writes: the library's own message alone.
const PARSE: &str = "invalid digit found in string\n";

/// The error of `tests/plain/prog.tn` in process: at the call, the function named.
const PROG_ERROR: &str = "prog.tn:49:8: plain.parse: invalid digit found in string\n";

/// What `tests/plain/forms_prog.tn` writes to stderr.
const FORMS: &str = "7 -3 -3 1.5\n\
    \"a\" [97, 98] \"a\" \"a\"\n\
    Some(\"a\") Some(\"a\") Some(\"a\") Some(\"a\") Some(\"a\") None\n\
    [\"a\", \"b\"] [\"a\", \"b\"] [\"a\", \"b\"] [\"a\", \"b\"] [\"a\", \"b\"]\n\
    [0, 4294967303] [1, 4294967295] [0, 255] [18446744073709551615, 1]\n\
    Some(4294967303) Some(4294967303) Some(7) Some(18446744073709551615)\n\
    [-2, 0] [1.5] Some(3) Some(3)\n\
    (4294967303, 2, \"a/b\", None) [(\"a\", \"b\", \"c\", \"d\", \"e\")]\n\
    [None, Some((-3, 7, 2))] Some(Some([0, 4294967303]))\n\
    (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12) [(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)]\n\
    (4294967303, 4294967303) (18446744073709551615, 18446744073709551615) (7, 7) (-7, -7) (\"a/b\", a/b)\n\
    ((1, \"a\", Some(2), [\"a\", \"b\"], 5, 6, 4294967303), (1, a, 2, [a, b], 5, 6, 4294967303))\n\
    1.5 -3 4 0 [amber, (green 4)] arc a\u{fffd} box path\n\
    4294967303 [-2, 0] 2.5 [(0, none), (1, 0), (2, 1)]\n\
    -9223372036854775808 18446744073709551615 18446744073709551615\n\
    -9223372036854775808 18446744073709551615 4294967295 -3 18446744073709551615 [-3, -9223372036854775808] [18446744073709551615]\n\
    -4 -9223372036854775808\n\
    -3 18446744073709551615 -9223372036854775808\n\
    5 13 1 -5\n";

/// What `tests/plain/long_prog.tn` writes to stderr before its error, `PARSE` compiled and
/// `LONG_ERROR` in process.
const LONG: &str = "4294967303 a b 4 5 4294967303 Some(\"c\") [\"d\", \"e\"] 9 10 11 12 (13, 14) 4294967303 a b 4 5 4294967303 Some(\"c\") [\"d\", \"e\"] 9 10 11 12 (13, 14)\n\
    (3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15) 15 1 ((1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13), 19)\n\
    (7 up, up, 4, 1, 1, 2, 3, 4, 5, 6, 7, 8, ([7, up], (7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19)))\n\
    31 1378\n\
    ((5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17), 5) (12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)\n\
    a2 b3 [7, 1] size 1 6 [7]\n";

const LONG_ERROR: &str = "long_prog.tn:24:1: long.pieces: invalid digit found in string\n";

/// What `tests/plain/aware_prog.tn` writes to stderr.
const AWARE: &str = "3 12 6 10\n[4, 6] 12 15 2 0 5\n[4] [] [4, 4, 6] 3 0 6 inc 3 inc dbl 3 3\n[8, 9]\n7 (5, 0) 5 <5c> [Coin(5), Coin(7)]\n5 8\ninc = inc inc / dbl (inc |> dbl) / inc inc ? (id + k)\n517 1378\n3 {a: 1, b: 2} 10\n";

/// What `tests/plain/fails.tn` writes to stderr before its error, `PARSE` compiled and
/// `FAILS_ERROR` in process.
const FAILS: &str = "2\n";

const FAILS_ERROR: &str = "fails.tn:5:21: plain.parse: invalid digit found in string\n";

/// What `tests/plain/shared_mut.tn` writes to stderr compiled; in process its error is at
/// `shared_mut.tn:7:11`.
const SHARED_MUT: &str = "1 (2, 2)\nplain.grow takes its argument, which the program still holds: a value of a type held in an Rc is taken only at its last use\n";

/// What `tests/plain/shared.tn` writes to stderr compiled; in process its error is at
/// `shared.tn:6:8`.
const SHARED: &str = "1 [0, 1, 2] [0, 1, 2]\nplain.sum_x takes its argument, which the program still holds: a value of a type held in an Rc is taken only at its last use\n";

/// `SHARED` or `SHARED_MUT`, whose last line is the error, with the error at `at`.
fn placed(text: &str, at: &str) -> String {
    let (before, error) = text.trim_end().rsplit_once('\n').unwrap();
    format!("{before}\n{at}: {error}\n")
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The output of `c`; a failure where it runs longer than a build takes, so a command that does
/// not return fails the test rather than leaving it waiting.
fn output(c: &mut Command) -> Output {
    use std::io::Read;
    const LIMIT: Duration = Duration::from_secs(1200);
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let read = |mut p: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            p.read_to_end(&mut b).unwrap();
            b
        })
    };
    let (stdout, stderr) = (read(Box::new(child.stdout.take().unwrap())), read(Box::new(child.stderr.take().unwrap())));
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if start.elapsed() > LIMIT {
            let _ = child.kill();
            panic!("{c:?} did not end in {} seconds", LIMIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

/// `tenonc COMMAND FILE ARGS --debug -o target/tenon-rust-build/DIR` in the directory of `FILE`,
/// so that a library given as a file is the module its name names: the directory and the
/// executable it gives, named `NAME`.
fn tenonc(command: &str, file: &str, args: &[&str], dir: &str, name: &str) -> (PathBuf, PathBuf) {
    let file = root().join(file);
    tenonc_in(file.parent().unwrap(), command, &file.file_name().unwrap().to_string_lossy(), args, dir, name)
}

/// `tenonc` in the directory `from`, which `file` is counted from.
fn tenonc_in(from: &std::path::Path, command: &str, file: &str, args: &[&str], dir: &str, name: &str) -> (PathBuf, PathBuf) {
    let root = root();
    let dir = root.join("../target/tenon-rust-build").join(dir);
    let target = root.join("../target/tenon-rust-build/target");
    // A build-dir of the user's cargo config may be one for each workspace: every crate here would build tenon-lang again.
    let shared = [("CARGO_TARGET_DIR", &target), ("CARGO_BUILD_BUILD_DIR", &target)];
    let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).arg(command).arg(file).args(args).args(["--debug", "-o"]).arg(&dir).current_dir(from).envs(shared));
    assert!(out.status.success(), "tenonc {command} failed:\n{}", String::from_utf8_lossy(&out.stderr));
    let exe = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    assert!(exe.ends_with(format!("debug/{name}{}", std::env::consts::EXE_SUFFIX)), "{}", exe.display());
    (dir, exe)
}

/// `tests/plain/NAME.tn` built by `tenonc build`.
fn build(name: &str) -> (PathBuf, PathBuf) {
    tenonc("build", &format!("tests/plain/{name}.tn"), &[], name, name)
}

/// The stderr of `exe ARGS`, which succeeds.
fn ran(exe: &PathBuf, args: &[&str]) -> String {
    let out = output(Command::new(exe).args(args).current_dir(root()));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n")
}

/// The stderr of `exe ARGS`, which fails, a file of `tests/plain` written by its name: a program
/// built writes it as `tenonc` was given it, `tenon` as it is given.
fn failing(exe: &PathBuf, args: &[&str]) -> String {
    let ran = output(Command::new(exe).args(args).current_dir(root()));
    assert!(!ran.status.success(), "the program ends with an error");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "");
    let err = String::from_utf8_lossy(&ran.stderr).replace("\r\n", "\n");
    err.lines().map(|l| format!("{}\n", l.strip_prefix("tests/plain/").unwrap_or(l))).collect()
}

#[test]
fn a_program_calls_a_plain_rust_library_it_declares() {
    let root = root();
    let (dir, exe) = build("prog");
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    let lib = std::fs::canonicalize(root.join("tests/plain-lib")).unwrap();
    let lib = lib.to_string_lossy();
    let lib = lib.strip_prefix(r"\\?\").unwrap_or(&lib).replace('\\', "\\\\");
    let line = format!("\"plain-lib\" = {{ path = \"{lib}\", features = [\"halves\"], default-features = false }}");
    assert!(manifest.contains(&line), "{manifest}");
    assert_eq!(failing(&exe, &[]), format!("{PROG}{PARSE}"));
}

#[test]
fn values_are_passed_as_and_given_from_each_rust_type() {
    let (_, exe) = build("forms_prog");
    assert_eq!(ran(&exe, &[]), FORMS);
}

/// The programs of `tenon-std/tests/sys`, compiled: what `tenon` writes for them, the error without its place.
#[test]
fn files_stdin_and_arguments_compiled() {
    use std::io::Write;
    let sys = root().join("../tenon-std/tests/sys");
    let work = root().join("../target/tenon-rust-build/sys-files");
    for (name, args) in [("prog", &["x", "-y", "z w"][..]), ("pipe", &[])] {
        let (_, exe) = tenonc_in(&sys, "build", &format!("{name}.tn"), &[], &format!("sys-{name}"), name);
        let exe = std::path::absolute(exe).unwrap();
        let locked = work.join("locked.txt");
        let lock = |on: bool| {
            let mut p = std::fs::metadata(&locked).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(on);
            std::fs::set_permissions(&locked, p).unwrap();
        };
        if locked.exists() {
            lock(false);
            std::fs::remove_dir_all(&work).unwrap();
        }
        std::fs::create_dir_all(work.join("sub")).unwrap();
        for (file, content) in [("locked.txt", &b"kept"[..]), ("bytes.bin", b"\xff"), ("crlf.txt", b"a\r\nb\r\n")] {
            std::fs::write(work.join(file), content).unwrap();
        }
        lock(true);
        let mut child = Command::new(&exe).args(args).current_dir(&work).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(b"first\nsecond\n");
        let out = child.wait_with_output().unwrap();
        lock(false);
        let expected = std::fs::read_to_string(sys.join(format!("{name}.txt"))).unwrap().replace("\r\n", "\n");
        assert_eq!(out.status.code(), Some(1), "{name}");
        assert_eq!(String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"), expected, "{name}");
    }
}

/// The program of `docs/std.md` 11 that releases after its steps, compiled, writes what the document says.
#[test]
fn a_pipeline_stopped_with_its_own_data_compiled() {
    let doc = std::fs::read_to_string(root().join("../docs/std.md")).unwrap().replace("\r\n", "\n");
    let section = doc.split_once("<a id=\"stop-at-err\"></a>").unwrap().1;
    let (program, rest) = section[section.find("```text\n(import std.sys)\n(import std.text)\n\n# Why").unwrap()..].split_once('\n').unwrap().1.split_once("```").unwrap();
    let written = rest.split_once("```text\n").unwrap().1.split("```").next().unwrap();
    let base = root().join("../target/tenon-rust-build/sys-release-file");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("release.tn"), program).unwrap();
    let (_, exe) = tenonc_in(&base, "build", "release.tn", &[], "sys-release", "release");
    let out = output(Command::new(std::path::absolute(exe).unwrap()).current_dir(&base));
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n").as_str()), (Some(0), written));
}

/// Functions of a library written as operators, over operands of each kind, compiled and in process.
#[test]
fn functions_written_as_operators_take_values_of_each_kind() {
    const OPS: &str = "abc AB ABab 5 2\n3.0 2.5\n14 2 a+b (3, ab) 6\nx y one none\n<4 6> <2 4> 3 3 4\n3 12 [1, 2, 3, 4] (3, [1, 2]) [1, 2, 3]\n";
    let (_, exe) = build("ops_prog");
    assert_eq!(failing(&exe, &[]), format!("{OPS}1 over 0\n"));
    let (_, tenon) = tenonc("tenon", "tests/plain/ops_prog.tn", &["--name", "tenon-ops"], "tenon-ops", "tenon-ops");
    assert_eq!(failing(&tenon, &["tests/plain/ops_prog.tn"]), format!("{OPS}ops_prog.tn:15:8: ops.</>: 1 over 0\n"));
}

#[test]
fn a_rust_tuple_of_more_than_twelve_positions_is_taken_and_given() {
    let (_, exe) = build("long_prog");
    assert_eq!(failing(&exe, &[]), format!("{LONG}{PARSE}"));
}

#[test]
fn a_value_held_in_an_rc_is_taken_only_at_its_last_use() {
    let (_, exe) = build("shared");
    assert_eq!(failing(&exe, &[]), SHARED);
    let (_, exe) = build("shared_mut");
    assert_eq!(failing(&exe, &[]), SHARED_MUT);
}

#[test]
fn a_function_value_failing_in_a_rust_closure_ends_the_call() {
    let (_, exe) = build("fails");
    assert_eq!(failing(&exe, &[]), format!("{FAILS}{PARSE}"));
}

#[test]
fn a_library_written_for_tenon_takes_steps_compiled_and_in_process() {
    let (_, exe) = build("aware_prog");
    assert_eq!(ran(&exe, &[]), AWARE);
    let (_, tenon) = tenonc("tenon", "tests/plain/aware_prog.tn", &["--name", "tenon-aware"], "tenon-aware", "tenon-aware");
    assert_eq!(ran(&tenon, &["tests/plain/aware_prog.tn"]), AWARE);
}

/// The literals a library declares, converted by its functions, compiled and in process.
#[test]
fn literals_of_a_library_are_converted_compiled_and_in_process() {
    const LITERALS: &str = "3 30 3 4 6 15 1\n4 4 [1, 2, 1] (7, 1)\n[1, 0, 2] (12, 2) (0x1, 3) 0.5 0.03 <3 4>\n[1, 3] [1] 2\n3 a\"c 5\n";
    let (_, exe) = build("literals_prog");
    assert_eq!(ran(&exe, &[]), LITERALS);
    let (_, tenon) = tenonc("tenon", "tests/plain/literals_prog.tn", &["--name", "tenon-literals"], "tenon-literals", "tenon-literals");
    assert_eq!(ran(&tenon, &["tests/plain/literals_prog.tn"]), LITERALS);
    // A literal its function refuses is an error when the compiled program starts, in process when it is read.
    let (_, exe) = build("literals_refused");
    assert_eq!(failing(&exe, &[]), "its digits are all 0\n");
    assert_eq!(failing(&tenon, &["tests/plain/literals_refused.tn"]), "literals_refused.tn:3:13: 0_ds: its digits are all 0\n");
}

/// Functions that take the run's context and functions that do not, compiled and in process.
#[test]
fn functions_take_the_context_or_not_compiled_and_in_process() {
    const CONTEXT: &str = "0 7 depth 0\nmark 0\ntop 0\nSome(\"s\") [1, 2]\n3 3 2 2 one (2, [1]) 3\n\
        mark 1\nin 1\n1 depth 1 103 4 ab1 11 2m at 1\n6\nmark 2\nin 2\n2 depth 2 203 5 ab2 21 3m at 2\n7\n\
        1 3 10 6 6 4 12\nab0 ab 1 210\n3m at 0 4m at 0 1 [1m at 0, 2m at 0]\n3kg 1 0 [1kg]\n\
        (0, [2, 1]) [1, 2, 0] [0, 1, 2] [(a, 0), (b, 0)]\n(1, [2, 1]) [1, 2, 1] [10, 11, 12] [(a, 1), (b, 1)]\n1 AB ab\n1\n";
    let (_, exe) = build("context_prog");
    assert_eq!(failing(&exe, &[]), format!("{CONTEXT}3 is odd at depth 1\n"));
    let (_, tenon) = tenonc("tenon", "tests/plain/context_prog.tn", &["--name", "tenon-context"], "tenon-context", "tenon-context");
    assert_eq!(failing(&tenon, &["tests/plain/context_prog.tn"]), format!("{CONTEXT}context_prog.tn:25:16: context.even: 3 is odd at depth 1\n"));
}

/// What `tests/plain/results_prog.tn` writes to stderr before its error.
const RESULTS: &str = "4 ok 4 err invalid digit found in string cannot parse integer from empty string\n\
    ok 12 err invalid digit found in string\n\
    [ok 1, err invalid digit found in string] [ok, invalid digit found in string]\n\
    [0ok 5, 1, 2err z]\n\
    ok [1, 2] err invalid digit found in string\n\
    ok 3 ok none err refused: -1 3\n\
    4 -4 3 -3\n\
    ok xxx err (0, low) ok [a, a] err none err low\n\
    ok 8 err a/b ok ab err abc\n\
    [ok 6, ok 6] [err c/d, err invalid digit found in string]\n\
    ok 7 err invalid digit found in string out empty err invalid digit found in string\n\
    Ok(1) Err(\"e\") Ok(1) Err(\"e\") 5 3\n\
    5 2 6 2 7 -8\n\
    4 7\n\
    None Some(Ok(1)) Some(Err(\"e\")) Ok([1, 2]) Err((3, \"t\"))\n\
    Ok(1) Err(\"e\") Ok(2) Err(\"f\")\n\
    9 9\n\
    [ok 0, ok 10, err 2] [ok 1, err invalid digit found in string]\n\
    12 3 [[(\"0\", Some(0)), (\"x\", None)]]\n\
    ok 3 ok 4\n\
    [ok 1, ok 3] [err invalid digit found in string, ok 1] [ok -1, err e]\n\
    4ok 6\n\
    1\n\
    12 0\n";

/// Functions that give and take a `Result`, declared a result or not, compiled and in process.
#[test]
fn a_result_is_declared_or_ends_the_run() {
    let (_, exe) = build("results_prog");
    assert_eq!(failing(&exe, &[]), format!("{RESULTS}refused: 5\n"));
    let (_, tenon) = tenonc("tenon", "tests/plain/results_prog.tn", &["--name", "tenon-results"], "tenon-results", "tenon-results");
    assert_eq!(failing(&tenon, &["tests/plain/results_prog.tn"]), format!("warning: dropped: variable x is bound and never read\n{RESULTS}results_prog.tn:42:14: results.parse_short: refused: 5\n"));
}

/// The same of functions that give `tenon_lang::Error`, take a `Step` of a result or a type copied by `Clone`.
#[test]
fn a_library_written_for_tenon_gives_and_takes_results() {
    const AWARE_RESULTS: &str = "halves\n\
    3 ok 3 err 5 is odd [ok 1, err 3 is odd]\n\
    ok 2 err 3 is odd ok 5c err 5c 5 -5\n\
    ok 2c err broke err none\n\
    ok 3 err 3 is odd err 3 is odd\n\
    ok 40 err 5 ok 4 err 7 is odd\n\
    err 3 is odd ok 4 err invalid digit found in string ok 2 [ok 2, err 5 is odd] [ok 2, err invalid digit found in string]\n\
    err invalid digit found in string err invalid digit found in string\n\
    ok 3\n";
    let (_, exe) = build("aware_results_prog");
    assert_eq!(failing(&exe, &[]), format!("{AWARE_RESULTS}below 0\n"));
    let (_, tenon) = tenonc("tenon", "tests/plain/aware_results_prog.tn", &["--name", "tenon-aware-results"], "tenon-aware-results", "tenon-aware-results");
    assert_eq!(failing(&tenon, &["tests/plain/aware_results_prog.tn"]), format!("{AWARE_RESULTS}aware_results_prog.tn:15:47: below 0\n"));
}

/// Results that hold a type variable or a sum, a type carried by word or str.
#[test]
fn a_result_in_a_generic_function_or_of_a_carried_type() {
    let (_, exe) = build("results_open_prog");
    assert_eq!(failing(&exe, &[]), "ok 3 ok a ok red err refused: 4\n\
    err 1 ok [1, 2] 1 0 7 7\n\
    1 0 0 11 1\n\
    ok 1 err [1, 2] ok 1 ok 1 out refused: 0 err refused: 3\n\
    5 10\n\
    [ok 2, ok 9] [err refused: 3, ok (green 1)]\n\
    7 8\n\
    refused: 0\n");
    let (_, exe) = build("carried_results_prog");
    assert_eq!(ran(&exe, &[]), "ok 4 err invalid digit found in string [ok 1, err invalid digit found in string] ok 5 err z\n\
    6 29 3 7 q\n\
    ok 4 ok 5\n\
    Tick(8) invalid digit found in string!\n\
    2 ok 4 err 7 is odd\n\
    [err 3 is odd, ok 2] [ok 4, err invalid digit found in string] [ok 1, err 5 is odd]\n\
    [ok 1, ok 0] ok 1 [err 1 is odd, ok 1]\n\
    ok 1 [err 1 is odd, ok 0] ok 1\n");
}

#[test]
fn a_result_that_does_not_fit_its_declaration_is_named() {
    let unfit = |name: &str, path: &str, sig: &str, why: &str| format!("unfit_results.{name}: the Rust function plain_lib::unfit_results::{path} does not fit the declaration {sig}: {why}");
    let one = "(result num text)";
    let errors = [
        unfit("checked", "checked", "(checked n:num) (result num text)", "it gives `std::result::Result<(), Refused>`, whose `Ok` holds no value for (result num text): leave the result out (tenonc.md 3.2)"),
        unfit("all_checked", "all_checked", "(all_checked n:num) [(result num text)]", "it gives `()`, which is not taken as [(result num text)] (tenonc.md 3.2)"),
        unfit("plain", "plain", "(plain n:num) (result num text)", "it gives `i64` where (result num text) takes a `Result` (tenonc.md 3.2)"),
        unfit("perhaps", "perhaps", "(perhaps n:num) (result num text)", "it gives `std::option::Option<i64>` where (result num text) takes a `Result` (tenonc.md 3.2)"),
        unfit("two", "coded", "(two n:num) (result (result num u8) text)", "it gives `i64` where (result (result num u8) text) takes a `Result` (tenonc.md 3.2)"),
        unfit("size", "size", "(size n:num) (result num text)", "it gives `usize`, which is not taken as (result num text) (tenonc.md 3.2)"),
        unfit("coded", "coded", "(coded n:num) (result num num)", "it gives `u8`, which is not taken as (result num num) (tenonc.md 3.2)"),
        unfit("silent", "silent", "(silent n:num) (result num text)", "it gives an error `Job`, which is not taken as text: it does not implement `Display` (tenonc.md 3.2)"),
        unfit("inside", "inside", "(inside n:num) [num]", "it gives `std::result::Result<i64, Refused>`, which is not taken as [num] (tenonc.md 3.2)"),
        unfit("takes", "takes", &format!("(takes r:{one}) num"), "its parameter for r:(result num text) is `i64`, which the value is not passed as (tenonc.md 3.1)"),
        unfit("takes_plain", "takes_plain", &format!("(takes_plain r:{one}) num"), "its parameter for r:(result num text) is `i64`, which the value is not passed as (tenonc.md 3.1)"),
        unfit("takes_jobs", "takes_jobs", "(takes_jobs r:(result job text)) num", "its parameter for r:(result job text) is `i64`, which the value is not passed as (tenonc.md 3.1)"),
        unfit("changes", "changes", &format!("(changes @mut r:{one}) {one}"), "its parameter for r:(result num text) is `&mut i64`, which the value is not passed as (tenonc.md 3.1)"),
        unfit("giving", "giving", &format!("(giving @closure f:num->{one} n:num) num"), "its parameter for f:num->(result num text) is a Rust closure giving `i64`, which the function's result is not passed as (tenonc.md 3.1)"),
        unfit(
            "taking",
            "taking",
            &format!("(taking @closure f:{one}->num n:num) num"),
            "its parameter for f:(result num text)->num is a Rust closure taking an error `Job`, which is not taken as text: it does not implement `Display` (tenonc.md 3.2)",
        ),
    ];
    assert_eq!(tenonc_errors("build", "tests/plain/unfit_results_prog.tn", "unfit_results_prog"), errors);
    assert_eq!(tenonc_errors("tenon", "tests/plain/unfit_results.tn", "unfit-results"), errors);
}

#[test]
fn tenon_with_the_library_runs_the_programs_in_process() {
    let (_, exe) = tenonc("tenon", "tests/plain/forms_prog.tn", &[], "tenon", "tenon");
    assert_eq!(failing(&exe, &["tests/plain/prog.tn"]), format!("{PROG}{PROG_ERROR}"));
    assert_eq!(ran(&exe, &["tests/plain/forms_prog.tn"]), FORMS);
    assert_eq!(failing(&exe, &["tests/plain/shared.tn"]), placed(SHARED, "shared.tn:6:8"));
    assert_eq!(failing(&exe, &["tests/plain/shared_mut.tn"]), placed(SHARED_MUT, "shared_mut.tn:7:11"));
    assert_eq!(failing(&exe, &["tests/plain/fails.tn"]), format!("{FAILS}{FAILS_ERROR}"));
    let (_, long) = tenonc("tenon", "tests/plain/long.tn", &["--name", "tenon-long"], "tenon-long", "tenon-long");
    assert_eq!(failing(&long, &["tests/plain/long_prog.tn"]), format!("{LONG}{LONG_ERROR}"));
    let (_, named) = tenonc("tenon", "tests/plain/plain.tn", &["--name", "tenon-plain"], "tenon-plain", "tenon-plain");
    assert_eq!(failing(&named, &["tests/plain/shared.tn"]), placed(SHARED, "shared.tn:6:8"));
    let by_name = output(Command::new(&exe).args(["-e", "(import plain)\n(add 2 3)"]).current_dir(root().join("tests/plain")));
    assert_eq!(String::from_utf8_lossy(&by_name.stdout).trim_end(), "5", "{}", String::from_utf8_lossy(&by_name.stderr));
    let other = "<-e>:1:9: import tests.plain.plain: the file tests/plain/plain.tn is the source registered as plain\n";
    assert_eq!(failing(&exe, &["-e", "(import tests.plain.plain)"]), other);
}

#[test]
fn tenonc_names_a_library_file_by_its_path() {
    let top = root().join("../target/tenon-rust-build");
    let base = top.join("names");
    std::fs::create_dir_all(&base).unwrap();
    let file = |name: &str, text: &str| std::fs::write(base.join(name), text).unwrap();
    file("lib.tn", "(import std.num)\n(rust plain_lib)\n# a + b.\n(extern (add a:num b:num) num)\n");
    file("a.tn", "(import lib)\n");
    file("my-lib.tn", "(rust plain_lib)\n");
    let errors = [
        (vec!["names/a.tn", "names/lib.tn"], "module names.lib is read from lib.tn, which is module lib"),
        (vec!["names/my-lib.tn"], "names/my-lib.tn: a module's name is names joined by '.', and my-lib has '-'"),
    ];
    for (files, error) in errors {
        let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).arg("tenon").args(&files).args(["--name", "names", "-o"]).arg(base.join("out")).current_dir(&top));
        assert!(!out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), error);
    }
}

/// A library and a plain file in directories are the modules their paths name, compiled and in
/// process.
#[test]
fn a_library_and_a_file_in_a_directory_are_modules_of_several_parts() {
    let base = root().join("../target/tenon-rust-build/dotted");
    std::fs::create_dir_all(base.join("deep/er")).unwrap();
    let plain = std::fs::canonicalize(root().join("tests/plain-lib")).unwrap();
    let plain = tenon_rust::cargo::plain_path(&plain).to_string_lossy().replace('\\', "/");
    std::fs::write(
        base.join("deep/lib.tn"),
        format!("(import std.num)\n(crate \"plain-lib\" @path \"{plain}\")\n(rust plain_lib)\n\n# a + b.\n(extern (add a:num b:num) num)\n\n# A pair.\n(type @derive eq pair <pair: (num, num)>)\n"),
    )
    .unwrap();
    std::fs::write(base.join("deep/er/use.tn"), "(import @qualified deep.lib)\n(def (both n:num) (deep.lib.pair ((deep.lib.add n 1), n)))\n").unwrap();
    std::fs::write(base.join("prog.tn"), "(import deep.lib)\n(import deep.er.use)\n(def (sum p:pair) (case (pair t) ((a, b) = t |> (add a b)) p))\n((sum (both 2)), (deep.lib.add 3 3), (deep.er.use.both 3) == (pair (4, 3)))\n").unwrap();
    let ran = |out: Output| {
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim_end().to_string()
    };
    let (_, exe) = tenonc_in(&base, "build", "prog.tn", &[], "dotted/prog", "prog");
    assert_eq!(ran(output(&mut Command::new(&exe))), "(5, 6, 1)");
    let (dir, tenon) = tenonc_in(&base, "tenon", "deep/lib.tn", &["--name", "tenon-dotted"], "dotted/tenon-dotted", "tenon-dotted");
    assert_eq!(ran(output(Command::new(&tenon).arg(base.join("prog.tn")))), "(5, 6, 1)");
    let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    assert!(main.contains("/// The library of module deep.lib.\npub fn library_0() -> tenon_lang::Library {"), "{main}");
}

/// The lines of errors `tenonc COMMAND FILE` writes in the directory of `FILE`, which fails (those
/// that start with a lowercase letter or `@` but cargo's warnings), but the last, which counts
/// them; the crate is named `dir`, where the command takes a name.
fn tenonc_errors(command: &str, file: &str, dir: &str) -> Vec<String> {
    let root = root();
    let path = root.join(file);
    let out = output(
        Command::new(env!("CARGO_BIN_EXE_tenonc"))
            .arg(command)
            .arg(path.file_name().unwrap())
            .args(["--debug", "-o"])
            .arg(root.join("../target/tenon-rust-build").join(dir))
            // A crate of a name of its own: two crates of one name in one target directory can take
            // each other's build as fresh.
            .args(if command == "build" { vec![] } else { vec!["--name", dir] })
            .current_dir(path.parent().unwrap())
            .env("CARGO_TARGET_DIR", root.join("../target/tenon-rust-build/target"))
            .env("CARGO_BUILD_BUILD_DIR", root.join("../target/tenon-rust-build/target")),
    );
    assert!(!out.status.success(), "tenonc {command} {file} fails");
    let err = String::from_utf8_lossy(&out.stderr);
    let mut errors: Vec<String> = err.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase() || c == '@') && !l.starts_with("warning")).map(String::from).collect();
    let last = errors.pop().unwrap_or_default();
    assert!(last.starts_with("cargo build of ") && last.ends_with(&format!("{dir} failed: {} error{}", errors.len(), if errors.len() == 1 { "" } else { "s" })), "{last}");
    errors
}

#[test]
fn a_rust_function_that_does_not_fit_its_declaration_is_named() {
    let unfit = "the Rust function plain_lib::unfit";
    let nums = "(num, num, num, num, num, num, num, num, num, num, num, num, num)";
    let (texts, text_last) = (nums.replacen("num", "text", 1), "(num, num, num, num, num, num, num, num, num, num, num, num, text)");
    assert_eq!(
        tenonc_errors("build", "tests/plain/unfit_prog.tn", "unfit_prog"),
        [
            format!("unfit.missing: {unfit}::missing does not fit the declaration (missing a:num) num: there is no such Rust function (cannot find value `missing` in module `plain_lib::unfit`)"),
            format!("unfit.one_odd: {unfit}::one does not fit the declaration (one_odd @rust plain_lib::Odd2 a:num) num: its parameter for a:num is written @rust plain_lib::Odd2, and there is no such Rust type (cannot find type `Odd2` in crate `plain_lib`)"),
            "unfit.(show tally).show: the Rust function tenon_lang::rt::display does not fit the declaration (show t:tally) text: `Tally` doesn't implement `std::fmt::Display`: the trait `std::fmt::Display` is not implemented for `Tally`".to_string(),
            format!("unfit.bump: {unfit}::bump does not fit the declaration (bump x:num) num: its parameter for x:num is `&mut i64`: write @mut before it (tenonc.md 3.1)"),
            format!("unfit.len: {unfit}::len does not fit the declaration (len s:num) num: its parameter for s:num is `&str`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.pairs: {unfit}::pairs does not fit the declaration (pairs) [(text, text)]: it gives `i64`, which is not taken as [(text, text)] (tenonc.md 3.2)"),
            format!("unfit.weigh: {unfit}::weigh does not fit the declaration (weigh ps:[(num, num)]) num: its parameter for ps:[(num, num)] is `&[(String, i64)]`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.as_list: {unfit}::one does not fit the declaration (as_list a:num) [num]: it gives `i64`, which is not taken as [num] (tenonc.md 3.2)"),
            format!("unfit.as_opt: {unfit}::one does not fit the declaration (as_opt a:num) num?: it gives `i64`, which is not taken as num? (tenonc.md 3.2)"),
            format!("unfit.single: {unfit}::one does not fit the declaration (single a:num b:num) num: the number of its parameters is not the declaration's 2 (expected a tuple with 1 element, found one with 2 elements)"),
            format!("unfit.apply: {unfit}::apply does not fit the declaration (apply f:num->num x:num) num: its parameter for f:num->num is a Rust closure (`impl Fn`): write @closure before it"),
            format!("unfit.no_closure: {unfit}::plus does not fit the declaration (no_closure @closure f:num->num x:num) num: its parameter for f:num->num is @closure, and the Rust function takes `i64`, not a Rust closure"),
            format!("unfit.one_mut: {unfit}::one does not fit the declaration (one_mut @mut a:num) (num, num): its parameter for a:num is @mut, and the Rust function takes `i64`, not `&mut`"),
            format!("unfit.bump_unit: {unfit}::bump does not fit the declaration (bump_unit @mut x:num) num: it gives `i64`, and the declaration's result is the type of @mut x, its value after the call, so the Rust function gives `()`; declare (R, num) for its result and that value (tenonc.md 3.1)"),
            format!("unfit.bump_text: {unfit}::bump does not fit the declaration (bump_text @mut x:text) (num, text): its parameter for x:text is `&mut i64`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.bump_text: {unfit}::bump does not fit the declaration (bump_text @mut x:text) (num, text): it gives `i64`, which is not taken as (num, text) (tenonc.md 3.2)"),
            format!("unfit.one_text: {unfit}::one does not fit the declaration (one_text @rust i64 s:text) num: its parameter for s:text is written @rust i64, which text is not passed as (tenonc.md 3.1)"),
            format!("unfit.len_string: {unfit}::len does not fit the declaration (len_string @rust String s:text) num: its parameter for s:text is `&str`, and it is written @rust String (tenonc.md 3.1)"),
            format!("unfit.both_unit: {unfit}::both does not fit the declaration (both_unit @mut a:num @mut b:num) (num, num): it gives `i64`, and the declaration's result is the values of @mut a, b after the call, so the Rust function gives `()`; declare (R, num, num) for its result and those values (tenonc.md 3.1)"),
            "unfit.zero: the Rust function plain_lib::muts::zero does not fit the declaration (zero @mut xs:[num]) [num]: its parameter for xs:[num] is `&mut [i64]`, which the value is not passed as: write @rust Vec<i64> before it (tenonc.md 3.1)".to_string(),
            "unfit.lower: the Rust function plain_lib::muts::lower does not fit the declaration (lower @mut s:text) text: its parameter for s:text is `&mut str`, which the value is not passed as: write @rust String before it (tenonc.md 3.1)".to_string(),
            "unfit.figure_text: the Rust function plain_lib::dyns::figure does not fit the declaration (figure_text w:num h:num) text: it gives `Box<dyn Figure>`, which is not taken as text; a trait object is given in a `Box<dyn ...>` declared as a library type (tenonc.md 4)".to_string(),
            format!("unfit.risky: {unfit}::risky does not fit the declaration (risky x:num) num: the trait bound `unsafe fn(i64) -> i64 {{risky}}: Host<'_, '_, _, _>` is not satisfied: the trait `Host<'_, '_, _, _>` is not implemented for fn item `unsafe fn(i64) -> i64 {{risky}}`"),
            format!("unfit.first_spot: {unfit}::first does not fit the declaration (first_spot ps:[spot]) spot: it gives `&Point`, which is not taken as spot (tenonc.md 3.2)"),
            format!("unfit.shown: {unfit}::shown does not fit the declaration (shown p:spot) text: its parameter for p:spot is `&dyn std::fmt::Display`, which the value is not passed as (tenonc.md 3.1)"),
            "unfit.spot_area: the Rust function plain_lib::dyns::area_of does not fit the declaration (spot_area p:spot) num: its parameter for p:spot is `&dyn Figure`, a trait object of a library's trait, which only a value of a library type declared `Box<dyn ...>` is passed as (tenonc.md 3.1)".to_string(),
            format!("@prefix unfit.~~: {unfit}::len does not fit the declaration @prefix (~~ a:num) num: its parameter for a:num is `&str`, which the value is not passed as (tenonc.md 3.1)"),
            "unfit.norm_num: the Rust function plain_lib::callbacks::norm_with does not fit the declaration (norm_num @closure f:u8->num x:num) num: its parameter for f:u8->num is a Rust closure taking `i64`, which is not taken as the function's parameter (tenonc.md 3.2)".to_string(),
            "unfit.norm_num: the Rust function plain_lib::callbacks::norm_with does not fit the declaration (norm_num @closure f:u8->num x:num) num: its parameter for f:u8->num is a Rust closure giving `Point`, which the function's result is not passed as (tenonc.md 3.1)".to_string(),
            "unfit.count_nums: the Rust function plain_lib::callbacks::count_if does not fit the declaration (count_nums @closure f:num->num xs:[text]) num: its parameter for f:num->num is a Rust closure taking `&str`, which is not taken as the function's parameter (tenonc.md 3.2)".to_string(),
            format!("unfit.sized: {unfit}::sized does not fit the declaration (sized n:num) num: its parameter for n:num is `usize`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.sized: {unfit}::sized does not fit the declaration (sized n:num) num: it gives `usize`, which is not taken as num (tenonc.md 3.2)"),
            format!("unfit.flag: {unfit}::flag does not fit the declaration (flag n:num) num: its parameter for n:num is `u32`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.flag: {unfit}::flag does not fit the declaration (flag n:num) num: it gives `bool`, which is not taken as num (tenonc.md 3.2)"),
            format!("unfit.widths: {unfit}::widths does not fit the declaration (widths xs:[num]) [num]: its parameter for xs:[num] is `&[u32]`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.widths: {unfit}::widths does not fit the declaration (widths xs:[num]) [num]: it gives `u32`, which is not taken as [num] (tenonc.md 3.2)"),
            format!("unfit.count_true: {unfit}::count_true does not fit the declaration (count_true @closure f:text->num xs:[text]) num: its parameter for f:text->num is a Rust closure giving `bool`, which the function's result is not passed as (tenonc.md 3.1)"),
            format!("unfit.halved: {unfit}::halved does not fit the declaration (halved @mut x:num) num: its parameter for x:num is `&mut u32`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.halved: {unfit}::halved does not fit the declaration (halved @mut x:num) num: it gives `u32`, which is not taken as num (tenonc.md 3.2)"),
            format!("unfit.wide_in: {unfit}::wide does not fit the declaration (wide_in t:{texts}) {nums}: its parameter for t:{texts} is `i64`, which the value is not passed as (tenonc.md 3.1)"),
            format!("unfit.wide_out: {unfit}::wide does not fit the declaration (wide_out t:{nums}) {text_last}: it gives `i64`, which is not taken as {text_last} (tenonc.md 3.2)"),
            format!("unfit.second: {unfit}::one does not fit the declaration (second x:key y:v ys:[v] d:(dict.dict key v)) v: the number of its parameters is not the declaration's 4 (it takes 1)"),
        ]
    );
    assert_eq!(
        tenonc_errors("build", "tests/plain/unfit_static_prog.tn", "unfit_static_prog"),
        [
            format!("unfit_static.keep: {unfit}::keep does not fit the declaration (keep @closure f:num->num x:num) num: its parameter for f:num->num is a Rust closure the function may keep after the call ('static), which is not supported"),
            format!("unfit_static.pick: {unfit}::pick does not fit the declaration (pick @closure f:num->num xs:[text]) text: its result borrows a parameter, which is not supported (cannot return value referencing temporary value)"),
        ]
    );
    assert_eq!(
        tenonc_errors("tenon", "tests/plain/unfit_generic.tn", "unfit_generic"),
        [
            format!("unfit_generic.bump: {unfit}::bump does not fit the declaration (bump x:num) num: its parameter for x:num is `&mut i64`: write @mut before it (tenonc.md 3.1)"),
            "unfit_generic.chars: the Rust function plain_lib::impls::chars does not fit the declaration (chars s:text) num: it is generic, and rustc cannot infer its type arguments: write them on the path (`@rust PATH::<T>`), or @rust TYPE before the parameter whose type is one of them (tenonc.md 3.1)".to_string(),
            format!("unfit_generic.width: {unfit}::width does not fit the declaration (width) num: it is generic: write its type arguments on the path (`@rust PATH::<T>`)"),
        ]
    );
}

/// A function declared with another number of parameters than it takes, the run's context not
/// counted, is one error, whatever its other parameters are taken for.
#[test]
fn another_number_of_parameters_is_one_error() {
    let line = |name: &str, path: &str, sig: &str, n: usize, takes: usize| format!("unfit_count.{name}: the Rust function {path} does not fit the declaration ({name} {sig}: the number of its parameters is not the declaration's {n} (it takes {takes})");
    let errors = [
        line("each", "aware_lib::each", "fs:num->num... x:num y:num) [num]", 3, 2),
        line("times", "aware_lib::times", "fs:num->num... x:num y:num) num", 3, 2),
        line("added", "aware_lib::context::added", "a:num) num", 1, 2),
        line("turned", "aware_lib::context::turned", "@mut @rust Vec<i64> l:[num] n:num) (num, [num])", 2, 1),
        line("alike", "tenon_lang::rt::eq", "a:num) num", 1, 2),
        line("depth", "aware_lib::context::depth", "a:num) num", 1, 0),
        line("mark", "aware_lib::context::mark", "a:num)", 1, 0),
        line("more", "aware_lib::misread::added", "s:text a:num b:num) num", 3, 2),
    ];
    for command in ["build", "tenon"] {
        let found = tenonc_errors(command, "tests/plain/unfit_count_prog.tn", &format!("unfit-count-{command}"));
        assert_eq!(found.len(), errors.len(), "{found:#?}");
        for (f, e) in found.iter().zip(&errors) {
            assert_eq!(f.replace("(expected a tuple with 2 elements, found one with 3 elements)", "(it takes 2)"), *e);
        }
    }
}

/// A name in a declaration that names no type its source sees is a type variable, which the error of a function
/// it does not fit says, at its place, with the type it may be meant for; a type variable that fits is named by
/// no error.
#[test]
fn a_misspelled_type_in_a_declaration_is_named() {
    const BY_VALUE: &str = ", whose values go by value";
    let unfit = |name: &str, path: &str, sig: &str, why: &str| format!("unfit_vars.{name}: the Rust function aware_lib::{path} does not fit the declaration {sig}: {why}");
    let misread = |at: &str, name: &str, path: &str, sig: &str, takes: &str, value: &str, near: &str| {
        let near = if near.is_empty() { String::new() } else { format!("; did you mean {near}?") };
        format!("unfit_vars.tn:{at}: {}", unfit(name, path, sig, &format!("{takes}, and no type of that name is known here, so it is a type variable{value} (tenonc.md 3.1){near}")))
    };
    assert_eq!(
        tenonc_errors("build", "tests/plain/unfit_vars_prog.tn", "unfit_vars_prog"),
        [
            unfit(
                "map_nums",
                "generic::map",
                "(map_nums @closure f:num->num xs:[num]) [num]",
                "it is generic, and rustc cannot infer its type arguments: write them on the path (`@rust PATH::<T>`), or type variables in the declaration (tenonc.md 3.1)",
            ),
            misread("19:18", "count", "misread::count", "(count t:tallly) num", "its parameter for t:tallly takes `&Tally` for tallly", BY_VALUE, "tally"),
            misread("21:21", "count_cx", "misread::count_cx", "(count_cx t:nope) num", "its parameter for t:nope takes `&Tally` for nope", BY_VALUE, ""),
            misread("23:18", "taken", "misread::taken", "(taken t:nope) num", "its parameter for t:nope takes `Tally` for nope", "", ""),
            misread("25:18", "cents", "misread::cents", "(cents c:coim) num", "its parameter for c:coim takes `&Coin` for coim", BY_VALUE, "coin"),
            misread("27:19", "length", "misread::length", "(length s:txt) num", "its parameter for s:txt takes `&str` for txt", BY_VALUE, "text"),
            misread("29:22", "length_cx", "misread::length_cx", "(length_cx s:txt) num", "its parameter for s:txt takes `&str` for txt", BY_VALUE, "text"),
            misread("31:18", "sum", "misread::sum", "(sum ts:[nope]) num", "its parameter for ts:[nope] takes `Tally` for nope", "", ""),
            misread("33:21", "sum_cx", "misread::sum_cx", "(sum_cx ts:[nope]) num", "its parameter for ts:[nope] takes `&Tally` for nope", BY_VALUE, ""),
            misread("35:20", "perhaps", "misread::perhaps", "(perhaps t:nope?) num", "its parameter for t:nope? takes `&Tally` for nope", BY_VALUE, ""),
            misread("37:23", "perhaps_cx", "misread::perhaps_cx", "(perhaps_cx t:nope?) num", "its parameter for t:nope? takes `&Tally` for nope", BY_VALUE, ""),
            misread("39:25", "paired", "misread::paired", "(paired t:(num, nope)) num", "its parameter for t:(num, nope) takes `&Tally` for nope", BY_VALUE, ""),
            misread("41:28", "paired_cx", "misread::paired_cx", "(paired_cx t:(num, nope)) num", "its parameter for t:(num, nope) takes `&Tally` for nope", BY_VALUE, ""),
            misread("47:86", "count_as", "misread::count", "(count_as @rust &aware_lib::misread::Tally t:nope) num", "its parameter for t:nope takes `&Tally` for nope", BY_VALUE, ""),
            misread("49:26", "tallies", "misread::tallies", "(tallies n:num) [nope]", "it gives `Tally` for nope", "", ""),
            misread("51:52", "one", "misread::some", "(one n:num) nope?", "it gives `Tally` for nope", "", ""),
            misread("53:28", "both", "misread::both", "(both n:num) (num, nope)", "it gives `Tally` for nope", "", ""),
            misread("55:54", "make", "misread::tally", "(make n:num) nope", "it gives `Tally` for nope", "", ""),
            misread("57:26", "tally_cx", "misread::tally_cx", "(tally_cx n:num) nope", "it gives `Tally` for nope", "", ""),
            misread("59:27", "calls", "misread::calls", "(calls @closure f:nope->num n:num) num", "its parameter for f:nope->num is a Rust closure taking `&Tally` for nope", "", ""),
            misread("71:27", "joined", "misread::joined", "(joined t:(nope, (gone, num))) num", "its parameter for t:(nope, (gone, num)) takes `Tally` for gone", "", ""),
            misread("73:36", "joined_cx", "misread::joined_cx", "(joined_cx k:num t:(nope, (gone, num)) u:num) num", "its parameter for t:(nope, (gone, num)) takes `Tally` for gone", "", ""),
            misread("75:61", "nope", "misread::named", "(nope gone:num nope:nope) num", "its parameter for nope:nope takes `&Tally` for nope", BY_VALUE, ""),
            misread("77:23", "halve", "misread::halve", "(halve @mut n:nope) nope", "its parameter for n:nope takes `i64` for nope", "", ""),
            misread("79:31", "word", "misread::word", "(word @closure f:num->nope n:num) num", "its parameter for f:num->nope is a Rust closure giving `String` for nope", "", ""),
            misread("83:41", "total", "total", "(total d:dict) num", "its parameter for d:dict takes `&Dict<Arc<str>, i64>` for dict", BY_VALUE, "dict.dict"),
            misread("81:29", "richest", "misread::richest", "(richest cs:[coin]) coim", "it gives `&Coin` for coim", BY_VALUE, "coin"),
            misread("89:88", "(eq (twin nope)).==", "misread::same_counts", "(== x:(twin nope) y:(twin nope)) num", "its parameter for x:(twin nope) takes `i64` for nope", "", ""),
            misread("89:88", "(eq (twin nope)).==", "misread::same_counts", "(== x:(twin nope) y:(twin nope)) num", "its parameter for y:(twin nope) takes `i64` for nope", "", ""),
            unfit("twice", "misread::twice", "(twice x:a) (a, a)", "its parameter for x:a takes `&_` for a, a type variable, whose values go by value (tenonc.md 3.1)"),
            unfit("twice_cx", "misread::twice_cx", "(twice_cx x:a) num", "its parameter for x:a takes `&_` for a, a type variable, whose values go by value (tenonc.md 3.1)"),
            unfit("pair", "misread::pair", "(pair x:a) [a]", "it gives `Vec<i64>`, and a result with a type variable is taken only as compiled code holds it, `List<i64>` (tenonc.md 3.2)"),
            unfit("counted", "misread::counted", "(counted x:a n:num) (a, num)", "its parameter for n:num is `usize`, which the value is not passed as (tenonc.md 3.1)"),
            misread("99:53", "steps_of", "misread::steps", "(steps_of f:nope->num n:num) num", "its parameter for f:nope->num is called on `Coin` for nope", "", ""),
            misread("101:58", "gives_to", "misread::gives", "(gives_to f:num->nope n:num) num", "its parameter for f:num->nope is to give `Coin` for nope", "", ""),
            unfit("nested", "generic::exact::nested", "(nested xs:[[a]]) num", "its parameter for xs:[[a]] is `&Vec<Vec<_>>`, which the value is not passed as (tenonc.md 3.1)"),
            unfit("listed", "results::listed", "(listed x:a) (std.result.result [a] text)", "it gives `Vec<i64>`, and a result with a type variable is taken only as compiled code holds it, `List<i64>` (tenonc.md 3.2)"),
        ]
    );
}

/// `@tail` left out where the Rust function takes a `TailParam` and written where it takes none, each
/// parameter named, compiled and in process.
#[test]
fn a_tail_parameter_that_does_not_fit_is_named() {
    const MARK: &str = "is a tail function (`TailParam`): write @tail before it";
    const LEAVE: &str = "is @tail, and the Rust function takes no tail function (`TailParam`) but one it calls itself: leave out @tail";
    let errors = [
        ("only", "misread::only", "(only p:num->num x:num) num", "p:num->num", MARK),
        ("pick", "misread::pick", "(pick k:num p:num->num q:num->num x:num) num", "p:num->num", MARK),
        ("pick", "misread::pick", "(pick k:num p:num->num q:num->num x:num) num", "q:num->num", MARK),
        ("pick_first", "misread::pick", "(pick_first k:num @tail p:num->num q:num->num x:num) num", "q:num->num", MARK),
        ("either_last", "either", "(either_last k:num p:num->num @tail q:num->num x:num) num", "p:num->num", MARK),
        ("neither", "either", "(neither k:num p:num->num q:num->num x:num) num", "p:num->num", MARK),
        ("neither", "either", "(neither k:num p:num->num q:num->num x:num) num", "q:num->num", MARK),
        ("mixed", "misread::mixed", "(mixed f:num->num p:num->num x:num) num", "p:num->num", MARK),
        ("mixed_both", "misread::mixed", "(mixed_both @tail f:num->num @tail p:num->num x:num) num", "f:num->num", LEAVE),
        ("only_closure", "misread::only", "(only_closure @closure p:num->num x:num) num", "p:num->num", "is a tail function (`TailParam`): write @tail in place of @closure"),
        ("plain", "misread::plain", "(plain @tail f:num->num x:num) num", "f:num->num", LEAVE),
        ("called_tail", "context::called", "(called_tail @tail f:num->num g:num->num x:num) num", "f:num->num", LEAVE),
        ("plain_two", "misread::plain_two", "(plain_two @tail f:num->num @tail g:num->num x:num) num", "f:num->num", LEAVE),
        ("plain_two", "misread::plain_two", "(plain_two @tail f:num->num @tail g:num->num x:num) num", "g:num->num", LEAVE),
        ("plain_second", "misread::plain_two", "(plain_second f:num->num @tail g:num->num x:num) num", "g:num->num", LEAVE),
        ("closed", "misread::closed", "(closed @tail f:num->num x:num) num", "f:num->num", "is @tail, and the Rust function takes a Rust closure (`impl Fn`): write @closure in place of @tail"),
        ("added", "misread::added", "(added @tail f:num->num x:num) num", "f:num->num", "is @tail, and the Rust function takes `i64`, not a function"),
        ("timed", "times", "(timed @tail f:num->num x:num) num", "f:num->num", "is @tail, and the Rust function takes `&[&dyn Step<i64, i64>]`, functions it calls itself: leave out @tail and write ... after the type"),
        ("pick_text", "misread::pick", "(pick_text k:text p:num->num q:num->num x:num) num", "k:text", "is `i64`, which the value is not passed as (tenonc.md 3.1)"),
        ("pick_text", "misread::pick", "(pick_text k:text p:num->num q:num->num x:num) num", "p:num->num", MARK),
        ("pick_text", "misread::pick", "(pick_text k:text p:num->num q:num->num x:num) num", "q:num->num", MARK),
        ("only_text", "misread::only", "(only_text @tail p:text->text x:text) text", "p:text->text", "is `TailParam<i64>`, and the value it is called on is held as `Arc<str>`"),
        ("only_text", "misread::only", "(only_text @tail p:text->text x:text) text", "x:text", "is `i64`, which the value is not passed as (tenonc.md 3.1)"),
        ("added_cx", "context::added", "(added_cx f:num->num x:num) num", "f:num->num", "is a function, and the Rust function takes `i64`"),
        ("one_mut", "misread::one", "(one_mut @mut n:num) (num, num)", "n:num", "is @mut, and the Rust function takes `i64`, not `&mut`"),
        ("read", "misread::read", "(read @rust &str s:text) num", "s:text", "is `String`, and it is written @rust &str (tenonc.md 3.1)"),
        ("debugged", "misread::debugged", "(debugged n:num p:(text, num)) num", "p:(text, num)", "is `&dyn Debug`, which the value is not passed as (tenonc.md 3.1)"),
        ("read_literal", "misread::read", "(read_literal @literal s) num", "@literal s", "is `String`, and the text of a literal is `&str` (tenonc.md 3.1)"),
    ];
    let errors = errors.map(|(name, path, sig, param, why)| format!("unfit_tail.{name}: the Rust function aware_lib::{path} does not fit the declaration {sig}: its parameter for {param} {why}"));
    for command in ["build", "tenon"] {
        assert_eq!(tenonc_errors(command, "tests/plain/unfit_tail_prog.tn", &format!("unfit-tail-{command}")), errors);
    }
}

/// A function given where the Rust function takes one of another type is one error, which writes both types,
/// however the Rust function takes it, compiled and in process.
#[test]
fn a_function_of_another_type_than_the_rust_function_takes_is_named() {
    // The declared function and a definition of one, the module of `aware_lib::steps`, and what is taken and given.
    let cases = [
        ("text->num", "1", "nums", "Step<i64, i64>", "Step<Arc<str>, i64>"),
        ("num->text", "\"a\"", "nums", "Step<i64, i64>", "Step<i64, Arc<str>>"),
        ("text->text", "\"a\"", "nums", "Step<i64, i64>", "Step<Arc<str>, Arc<str>>"),
        ("light->num", "1", "nums", "Step<i64, i64>", "Step<_, i64>"),
        ("num->num->num", "1", "nums", "Step<i64, i64>", "Step<(i64, i64), i64>"),
        ("tally->num", "1", "of_tally", "Step<Tally, i64>", "Step<Rc<Tally>, i64>"),
        ("num->tally", "(tally 1)", "to_tally", "Step<i64, Tally>", "Step<i64, Rc<Tally>>"),
        ("tally->tally", "(tally 1)", "tallies", "Step<Tally, Tally>", "Step<Rc<Tally>, Rc<Tally>>"),
        ("[num]->num", "1", "of_vec", "Step<Vec<i64>, i64>", "Step<List<i64>, i64>"),
        ("[num]->tally", "(tally 1)", "listed", "Step<List<i64>, Tally>", "Step<List<i64>, Rc<Tally>>"),
        ("num->text", "\"a\"", "to_text", "Step<i64, String>", "Step<i64, Arc<str>>"),
        ("num->num", "1", "to_byte", "Step<i64, u8>", "Step<i64, i64>"),
        ("num->num", "1", "of_two", "Step<(i64, i64), i64>", "Step<i64, i64>"),
        ("[[[[num]]]]->num", "1", "nums", "Step<i64, i64>", "Step<List<List<List<List<i64>>>>, i64>"),
        ("num->(num, text)", "(1, \"a\")", "to_two", "Step<i64, (i64, String)>", "Step<i64, (i64, Arc<str>)>"),
    ];
    let (mut decls, mut prog, mut errors) = (String::new(), String::new(), Vec::new());
    let mut add = |name: String, path: String, f: &str, gives: &str, way: &str, takes: &str, passed: &str| {
        let (dots, first) = (if way.starts_with("many") { "..." } else { "" }, if way == "second" { "g:num->num " } else { "" });
        decls += &format!("# A function taken.\n(extern @rust aware_lib::steps::{path} ({name} {first}f:{f}{dots} x:num) num)\n");
        let types: Vec<&str> = f.rsplit_once("->").unwrap().0.split("->").collect();
        let params: Vec<String> = types.iter().enumerate().map(|(k, t)| format!("x{k}:{t}")).collect();
        prog += &format!("(def (d_{name} {}) {gives})\n(print (1 |> ({name} {}d_{name})))\n", params.join(" "), if first.is_empty() { "" } else { "inc " });
        errors.push(format!(
            "generic.{name}: the Rust function aware_lib::steps::{path} does not fit the declaration ({name} {first}f:{f}{dots} x:num) num: its parameter for f:{f} takes `{takes}`, \
             and the function is passed as `{passed}`, which takes and gives values as compiled code holds them (tenonc.md 3.1)"
        ));
    };
    for (k, (f, gives, module, takes, passed)) in cases.into_iter().enumerate() {
        for way in ["plain", "plain_cx", "erased", "erased_cx", "many", "many_cx", "second"] {
            add(format!("s{k}_{way}"), format!("{module}::{way}"), f, gives, way, takes, passed);
        }
    }
    add("cond_of".into(), "holds".into(), "text->num", "1", "plain", "Cond<i64>", "Step<Arc<str>, i64>");
    add("cond_to".into(), "holds".into(), "num->text", "\"a\"", "plain", "Cond<i64>", "Step<i64, Arc<str>>");
    add("cond_tally".into(), "holds_tally".into(), "tally->num", "1", "plain", "Cond<Tally>", "Step<Rc<Tally>, i64>");
    let base = root().join("../target/tenon-rust-build/unfit-steps-tn");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("generic.tn"), generic_source(&decls, false)).unwrap();
    std::fs::write(base.join("steps_prog.tn"), format!("(import generic)\n(def @junction (apply step x) (step x))\n(def (inc n:num) n + 1)\n{prog}")).unwrap();
    errors.sort();
    for command in ["build", "tenon"] {
        let mut found = tenonc_errors(command, &base.join("steps_prog.tn").to_string_lossy(), &format!("unfit-steps-{command}"));
        found.sort();
        assert_eq!(found, errors);
    }
}

/// The function of a literal takes the text as `&str`, compiled and in process.
#[test]
fn a_function_of_literals_that_does_not_fit_is_named() {
    for command in ["build", "tenon"] {
        assert_eq!(
            tenonc_errors(command, "tests/plain/unfit_literals_prog.tn", &format!("unfit-literals-{command}")),
            [
                "unfit_literals.shout: the Rust function plain_lib::shout does not fit the declaration (shout @literal s) text: its parameter for @literal s is `String`, and the text of a literal is `&str` (tenonc.md 3.1)",
                "unfit_literals.pair: the Rust function plain_lib::shapes::pair does not fit the declaration (pair @literal s) num: it gives `(String, i64)`, which is not taken as num (tenonc.md 3.2)",
            ]
        );
    }
}

#[test]
fn a_rust_type_that_does_not_fit_its_declaration_is_named() {
    let unfit = |name: &str, path: &str, written: &str, why: &str| format!("{name}: the Rust type {path} does not fit the declaration (foreign {written}): {why}");
    let none = "its type arguments or lifetimes are not those it takes";
    assert_eq!(
        tenonc_errors("tenon", "tests/plain/unfit_path.tn", "unfit_path"),
        [
            unfit("unfit_path.nowhere", "plain_lib::none::Nope", "nowhere obj", "there is no such Rust type (cannot find `none` in `plain_lib`)"),
            unfit("unfit_path.borrowed", "plain_lib::kinds::Borrowed", "borrowed obj", &format!("{none} (missing lifetime specifier)")),
            unfit("unfit_path.lent", "plain_lib::kinds::Borrowed<'a>", "lent obj", &format!("{none} (use of undeclared lifetime name `'a`)")),
            unfit("unfit_path.nope", "plain_lib::kinds::Nope", "nope obj", "there is no such Rust type (cannot find type `Nope` in module `plain_lib::kinds`)"),
            unfit("unfit_path.tallied", "plain_lib::tally", "tallied obj", "it is no type (cannot find type `tally` in crate `plain_lib`)"),
            "unfit_path.missing: the Rust function plain_lib::kinds::missing does not fit the declaration (missing n:num) num: there is no such Rust function (cannot find value `missing` in module `plain_lib::kinds`)".to_string(),
            unfit("unfit_path.hidden", "plain_lib::kinds::Hidden", "hidden obj", "it is private (struct `Hidden` is private)"),
        ]
    );
    let needs = |by: &str, a: &str, b: &str| format!("{by} needs a type that implements `{a}` and `{b}`");
    assert_eq!(
        tenonc_errors("build", "tests/plain/unfit_type_prog.tn", "unfit_type_prog"),
        [
            unfit("unfit_type.pair", "plain_lib::kinds::Pair", "pair obj", &format!("{none} (missing generics for struct `Pair`)")),
            unfit("unfit_type.triple", "plain_lib::kinds::Pair<u8,u8,u8>", "triple obj", &format!("{none} (struct takes 2 generic arguments but 3 generic arguments were supplied)")),
            unfit("unfit_type.figure", "plain_lib::dyns::Figure", "figure obj", "it is a trait, whose objects are declared as a `Box<dyn ...>` (expected a type, found a trait)"),
            unfit("unfit_type.point_clone", "plain_lib::Point", "@clone point_clone obj", &needs("@clone", "tenon_lang::Foreign", "Clone")),
            unfit("unfit_type.path", "std::path::Path", "path obj", "its size is not known when it is compiled, so it is declared as a `Box<...>` of it (the size for values of type `[u8]` cannot be known at compilation time)"),
            unfit("unfit_type.point_word", "plain_lib::Point", "point_word word", &needs("the carrier word", "tenon_lang::rt::Word", "Copy")),
            unfit("unfit_type.count_word", "plain_lib::kinds::Count", "count_word word", &needs("the carrier word", "tenon_lang::rt::Word", "Copy")),
            unfit("unfit_type.count_float", "plain_lib::kinds::Count", "count_float float", &needs("the carrier float", "tenon_lang::rt::Float", "Copy")),
            unfit("unfit_type.count_text", "plain_lib::kinds::Count", "count_text str", &needs("the carrier str", "Clone", "From<&str>")),
            unfit("unfit_type.pair_of", "plain_lib::kinds::Pair<i64,u8>", "@clone (pair_of a) obj", &needs("@clone", "tenon_lang::Foreign", "Clone")),
        ]
    );
}

/// The compiler says of every call of a function whose result holds the type that its size is not known.
#[test]
fn a_rust_type_without_a_size_is_the_one_error_of_it() {
    let unfit = |name: &str, written: &str| format!("unfit_size.{name}: the Rust type std::path::Path does not fit the declaration (foreign {written}): its size is not known when it is compiled, so it is declared as a `Box<...>` of it (the size for values of type `[u8]` cannot be known at compilation time)");
    let types = [unfit("path", "@clone path obj"), unfit("path_word", "path_word word"), unfit("path_float", "path_float float"), unfit("path_text", "path_text str")];
    let bump = "unfit_size.bump: the Rust function plain_lib::muts::bump does not fit the declaration (bump n:num) num: its parameter for n:num is `&mut i64`: write @mut before it (tenonc.md 3.1)".to_string();
    let mut errors = tenonc_errors("build", "tests/plain/unfit_size_prog.tn", "unfit_size_prog");
    errors.sort();
    let mut all: Vec<String> = types.into_iter().chain([bump]).collect();
    all.sort();
    assert_eq!(errors, all);
}

#[test]
fn library_types_of_one_rust_type_do_not_run_in_process() {
    let same = |name: &str, path: &str, first: &str, first_path: &str| format!("same.{name}: its Rust type {path} is that of {first}, {first_path}, and in process a Rust type holds the values of one library type (tenonc.md 4): declare it once, and import that source where it is used");
    assert_eq!(
        tenonc_errors("tenon", "tests/plain/same.tn", "same"),
        [
            same("spot", "plain_lib::kinds::Spot", "same_first.point", "plain_lib::Point"),
            same("place", "plain_lib::kinds::Place", "same_first.point", "plain_lib::Point"),
            same("figure", "plain_lib::kinds::Figure", "same_first.figure", "Box<dyn plain_lib::dyns::Figure>"),
            "same.penny: the Rust type aware_lib::Coin does not fit the declaration (foreign @clone penny obj): its values are named `coin` (`Foreign::NAME`)".to_string(),
        ]
    );
}

#[test]
fn a_sum_holding_a_value_held_in_an_rc_does_not_run_in_process() {
    let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).args(["tenon", "unfit_sum.tn", "--name", "unfit_sum", "-o"]).arg(root().join("../target/tenon-rust-build/unfit_sum")).current_dir(root().join("tests/plain")));
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), "unfit_sum.count: a value of type [counted] does not run in process");
}

#[test]
fn what_tenonc_tenon_and_python_cannot_register_is_named() {
    let base = root().join("../target/tenon-rust-build/in-process");
    std::fs::create_dir_all(&base).unwrap();
    let cases = [
        ("word", "(rust plain_lib)\n# A count.\n(foreign tally word)\n", "the foreign type word.tally runs in process only as an obj type without parameters"),
        ("boxed", "(rust plain_lib)\n# A box.\n(foreign @rust plain_lib::Tally (boxed a) obj)\n", "the foreign type boxed.boxed runs in process only as an obj type without parameters"),
        ("no_type_path", "(crate \"plain-lib\" \"0.1\")\n# A count.\n(foreign tally obj)\n", "the foreign type no_type_path.tally declares no Rust path"),
        ("no_path", "(crate \"plain-lib\" \"0.1\")\n# a + b.\n(extern (add a:num b:num) num)\n", "no_path.add declares no Rust path"),
        ("wheres", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[a]) num where a: show)\n", "wheres.count: a function with constraints does not run in process"),
        ("var", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[a]) num)\n", "var.tn:3:20: var.count: a value of type [a] does not run in process: no type named a is known here, so it is a type variable"),
        ("vars", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count x:key xs:[(v, key)]) num)\n", "vars.tn:3:18: vars.count: a value of type key does not run in process: no type named key is known here, so it is a type variable"),
        ("vars_list", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count x:num xs:[(v, key)]) num)\n", "vars_list.tn:3:27: vars_list.count: a value of type [(v, key)] does not run in process: no type named v is known here, so it is a type variable"),
        ("near", "(import std.num)\n(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[num]) nun)\n", "near.tn:4:26: near.count: a value of type nun does not run in process: no type named nun is known here, so it is a type variable; did you mean num?"),
        ("fn_opt", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[(num->num)?]) num)\n", "fn_opt.count: a value of type [(num->num)?] does not run in process"),
        ("fn_list", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[[num->num]]) num)\n", "fn_list.count: a value of type [[num->num]] does not run in process"),
        ("fn_tuple", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[(num, num->num)]) num)\n", "fn_tuple.count: a value of type [(num, num->num)] does not run in process"),
        ("fn_sum", "(rust plain_lib::generic)\n# One value or none.\n(type (one a) <the: a | none>)\n# The number of xs.\n(extern (count xs:[(one (num->num))]) num)\n", "fn_sum.count: a value of type [(one (num->num))] does not run in process"),
        ("fn_tag", "(import std.num)\n(rust plain_lib::generic)\n# A switch.\n(type sw <on: num->num | off>)\n# The number of xs.\n(extern (count xs:[sw]) num)\n", "fn_tag.count: a value of type [sw] does not run in process"),
        ("fn_tag_deep", "(import std.num)\n(rust plain_lib::generic)\n# A switch.\n(type sw <on: (num, [(num->num)?]) | off>)\n# Its last.\n(extern (last xs:[num]) sw?)\n", "fn_tag_deep.last: a value of type sw? does not run in process"),
        ("fn_stream", "(import std.num)\n(rust plain_lib::generic)\n# A stream.\n(type stream <done | more: (num, num->stream)>)\n# x twice.\n(extern (twice x:stream) [num])\n", "fn_stream.twice: a value of type stream does not run in process"),
        ("fn_result", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[num]) (num->num)?)\n", "fn_result.count: a value of type (num->num)? does not run in process"),
        ("inline_sum", "(rust plain_lib::generic)\n# The number of xs.\n(extern (count xs:[<a | z>]) num)\n", "inline_sum.tn:3:20: count: a sum type is defined by (type NAME <a | z>) and written by its name, in xs:[<a | z>]"),
    ];
    for (name, source, error) in cases {
        let file = format!("{name}.tn");
        std::fs::write(base.join(&file), format!("{source}(import std.num)\n(import std.io)\n")).unwrap();
        for command in ["tenon", "python"] {
            let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).arg(command).arg(&file).args(["--name", name, "-o"]).arg(base.join(command).join(name)).current_dir(&base));
            assert!(!out.status.success(), "{command} {name}");
            assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), error, "{command} {name}");
        }
    }
}

/// `==` and `show` of a type that does not implement `Foreign` run its impls, also inside lists,
/// options and tuples; those of a `@clone` type may be `@structural`.
#[test]
fn a_library_type_is_compared_and_written_by_its_impls() {
    const LENGTHS: &str = "1 0 0 1\n1 0 1 0 1 0\n1 2\n1m [1m] (1m, 1) 1m\n1 0 1 5c [5c]\n";
    let (_, exe) = build("lengths_prog");
    assert_eq!(failing(&exe, &[]), format!("{LENGTHS}no length\n"));
    let (_, tenon) = tenonc("tenon", "tests/plain/lengths_prog.tn", &["--name", "tenon-lengths"], "tenon-lengths", "tenon-lengths");
    assert_eq!(failing(&tenon, &["tests/plain/lengths_prog.tn"]), format!("{LENGTHS}lengths_prog.tn:12:1: lengths.(show length).show: no length\n"));
}

/// Types carried by `word`, `float` and `str` that implement only what their carriers ask for, in
/// every place of a signature, and one that a library converts itself.
#[test]
fn types_of_each_carrier_are_passed_and_given_in_every_place() {
    const CARRIED: &str = "Tick(4) 4 4 Tick(4) 1 Tick(7) 1.5 (6.0, Tick(5)) ab abc one two 7 [one, two]\n\
        [Tick(0), Tick(1), Tick(2)] [Tick(0), Tick(1)] [Tick(1), Tick(2)] Tick(4) none 8 0 4 1.5 none\n\
        [(Tick(0), 0), (Tick(1), 1), (Tick(2), 4)] 9 4a1b [[Tick(0)], [Tick(0), Tick(1)]] 4 9\nnone none Tick(5) 0 1 4\n\
        ([ab, ab], (0.5, ab), 3) abab 0.5 3 (Tick(4), 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, [Tick(4)]) 19 [(, 0), (n, 1), (nn, 2)]\n{a: Tick(4)} 5\n\
        Tick(5) Tick(4) (3, 4.5) (AB, one two!) (Tick(0), [Tick(0), Tick(1), Tick(4)]) [Tick(2), Tick(1), Tick(0)] ([(Tick(4), one two)], none) 2\n\
        [Tick(1), Tick(2)] Tick(12) 2 2.0 [Tick(5)] [Tick(5), Tick(4)] [] Tick(5) Tick(1)\n\
        Tick(12) [Tick(3), Tick(4), Tick(5)] [Tick(1), Tick(2)] (box Tick(4)) (box [Tick(4)]) 1 1 Tick(2)\n8 8 4 6\n[6, 7]\n[80, none] 4464 (b, a) [c]\n";
    let (_, exe) = build("carried_prog");
    assert_eq!(failing(&exe, &[]), format!("{CARRIED}-1 is below 0\n"));
    let carried = "the Rust function aware_lib::carried";
    let written = |name: &str, path: &str, sig: &str, why: &str| format!("unfit_carried.{name}: {carried}::{path} does not fit the declaration ({name} {sig}: {why}");
    let parameter = "which the value is not passed as (tenonc.md 3.1)";
    assert_eq!(
        tenonc_errors("build", "tests/plain/unfit_carried_prog.tn", "unfit_carried_prog"),
        [
            written("as_code", "tick", "n:num) code", "it gives `Tick`, which is not taken as code (tenonc.md 3.2)"),
            written("pairs", "pairs", "n:num) [(code, num)]", "it gives `Tick`, which is not taken as [(code, num)] (tenonc.md 3.2)"),
            written("weigh", "weigh", "ps:[(code, num)]) num", &format!("its parameter for ps:[(code, num)] is `&[(Tick, i64)]`, {parameter}")),
            written("rows_sum", "rows_sum", "rs:[[code]]) num", &format!("its parameter for rs:[[code]] is `&[Vec<Tick>]`, {parameter}")),
            written("bump", "bump", "@mut t:code) code", &format!("its parameter for t:code is `&mut Tick`, {parameter}")),
            written("bump", "bump", "@mut t:code) code", "it gives `Tick`, which is not taken as code (tenonc.md 3.2)"),
            written("reverse", "reverse", "@mut ts:[tick]) [tick]", "its parameter for ts:[tick] is `&mut [Tick]`, which the value is not passed as: write @rust Vec<Tick> before it (tenonc.md 3.1)"),
            written("map", "map", "@closure f:code->tick ts:[tick]) [tick]", "its parameter for f:code->tick is a Rust closure taking `Tick`, which is not taken as the function's parameter (tenonc.md 3.2)"),
            written("refs", "refs", "ts:[tick]) num", &format!("its parameter for ts:[tick] is `Vec<&Tick>`, {parameter}")),
            written("written", "written", "t:tick) text", &format!("its parameter for t:tick is `&dyn Debug`, {parameter}")),
        ]
    );
}

/// Types with `@clone` whose `==` and `show` are the functions of rt by the path the docs write.
#[test]
fn a_type_copied_by_clone_is_compared_and_written_by_rust_s_traits() {
    const EQS: &str = "1 0 1 0 1 1 2\n1 0 1\n#1 [#1] (#1, Note(\"a\")) Note(\"a\") (box #1) [(box Note(\"a\"))] #1\n1 a 4\n";
    let (_, exe) = build("eqs_prog");
    assert_eq!(ran(&exe, &[]), EQS);
    let (_, tenon) = tenonc("tenon", "tests/plain/eqs_prog.tn", &["--name", "tenon-eqs"], "tenon-eqs", "tenon-eqs");
    assert_eq!(ran(&tenon, &["tests/plain/eqs_prog.tn"]), EQS);
}

/// Sums that hold a type without `Foreign`, derived or without impls, beside sums compared by
/// structure, compiled and in process.
#[test]
fn sums_hold_library_types_compiled_and_in_process() {
    const SUMS: &str = "1 0 0 1\n1 0 1 0\n1 0\n1 0 0\n1 0\n1 0 1 0\n1 0 1 0 1\n1 2\n3 0 4\n\
        (box 2m) [empty, (box 2m)] (box 1m) ((box 1m), 1) (step ((green 1), end))\n\
        (row [1m]) (slot 1m) (pair (1m, 1)) (outer (box 1m)) (node [(leaf (1m, 1))]) (yes 1m) (yes (box 1m))\n";
    let (_, exe) = build("sums_prog");
    assert_eq!(failing(&exe, &[]), format!("{SUMS}no length\n"));
    let (_, tenon) = tenonc("tenon", "tests/plain/sums_prog.tn", &["--name", "tenon-sums"], "tenon-sums", "tenon-sums");
    assert_eq!(failing(&tenon, &["tests/plain/sums_prog.tn"]), format!("{SUMS}sums_prog.tn:31:1: lengths.(show length).show: no length\n"));
}

/// Types of a library's own carried by `word`, `float` and `str`, whose impls are `@structural`;
/// `typed_hosts` runs the program in process too.
#[test]
fn types_of_each_carrier_are_compared_by_structure() {
    let same = "1 1 0 1 1 1 1 1 1\n1 1 1 1 0\n1 1 1 1\n";
    let nan = "1 0 0 1 0 1 0 1 0\n1 0 0 1 0\n1 2 2 1\n";
    let expected = format!(
        "{same}1 -2 [1, -2] (1, -2) 1 (box -2) (box [1, -2])\n{nan}1.5 NaN [1.5, NaN] (1.5, NaN) 1.5 (box NaN) (box [1.5, NaN])\n\
         {same}a b c [a, b c] (a, b c) a (box b c) (box [a, b c])\n1 1\n1 0 0 (step (1, [1.5], (step (-2, [1.5], end))))\n"
    );
    let (dir, exe) = build("carriers_prog");
    assert_eq!(ran(&exe, &[]), expected);
    let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    let read = |name: &str| main.contains(&format!("(\"program\", {name:?}, rt::global"));
    assert_eq!(["t", "r", "c", "ts", "tb"].map(read), [true, false, false, false, false], "a host reads only the number");
}

/// `@structural` on an impl for a sum type that carries a type whose impl is not structural is an
/// error, used or not.
#[test]
fn a_structural_impl_for_a_sum_carrying_an_unstructural_type_is_refused() {
    let base = root().join("../target/tenon-rust-build/structural-sums");
    std::fs::create_dir_all(&base).unwrap();
    let lib = tenon_rust::cargo::plain_path(&std::fs::canonicalize(root().join("tests/plain-lib")).unwrap()).to_string_lossy().replace('\\', "/");
    let eq = |t: &str, wheres: &str| format!("(impl @structural (eq {t}) (extern @rust plain_lib::none::same @pure (== x:{t} y:{t}) num{wheres}))\n");
    let show = |t: &str, wheres: &str| format!("(impl @structural (show {t}) (extern @rust plain_lib::none::shown @pure (show x:{t}) text{wheres}))\n");
    let plain = "write the impl without @structural";
    let cases = [
        ("direct", "(type s <none_of | one_of: length>)\n".to_string() + &eq("s", ""), "eq s", "one_of carries length", plain),
        ("in_list", "(type s <many: [length] | no>)\n".to_string() + &eq("s", ""), "eq s", "many carries [length]", plain),
        ("in_option", "(type s <maybe: length? | no>)\n".to_string() + &eq("s", ""), "eq s", "maybe carries length?", plain),
        ("in_tuple", "(type s <two: (num, length) | no>)\n".to_string() + &eq("s", ""), "eq s", "two carries (num, length)", plain),
        ("in_sum", "(type @derive eq inner <inner: length | z>)\n(type s <outer: inner | no>)\n".to_string() + &eq("s", ""), "eq s", "outer carries in_sum.inner", plain),
        ("in_itself", "(type s <more: (length, s) | no>)\n".to_string() + &eq("s", ""), "eq s", "more carries (length, in_itself.s)", plain),
        ("no_impl", "(type s <held: bare | no>)\n".to_string() + &eq("s", ""), "eq s", "held carries bare", plain),
        ("of_parameter", "(type (s k v) <key: k | value: (v, [k])>)\n".to_string() + &eq("(s k v)", " where k: eq"), "eq (s k v)", "value carries (v, [k])", "write where v: eq, or the impl without @structural"),
        ("shown", "(type s <one_of: (num, length) | no>)\n".to_string() + &show("s", ""), "show s", "one_of carries (num, length)", plain),
        ("shown_of", "(type (s a) <one_of: a | no>)\n".to_string() + &show("(s a)", " where a: eq"), "show (s a)", "one_of carries a", "write where a: show, or the impl without @structural"),
    ];
    let head = format!("(import std.num)\n(import std.io)\n(import std.list)\n(import std.opt)\n(crate \"plain-lib\" @path {lib:?})\n(rust plain_lib::lengths)\n# A length.\n(foreign @rust plain_lib::lengths::Length length obj)\n(impl (eq length) (extern @rust tenon_lang::rt::eq @pure (== x:length y:length) num))\n# A type without impls.\n(foreign @rust plain_lib::Tally bare obj)\n# A type.\n");
    for (name, rest, imp, carries, write) in cases {
        let (does, tr) = if imp.starts_with("eq") { ("compares", "eq") } else { ("writes", "show") };
        let error = format!("{name}.({imp}): @structural says the impl {does} by the tag and the value it carries, and {carries}, which has no structural {tr}: {write} (tenonc.md 5)");
        std::fs::write(base.join(format!("{name}.tn")), format!("{head}{rest}")).unwrap();
        std::fs::write(base.join(format!("{name}_prog.tn")), format!("(import {name})\n1\n")).unwrap();
        for (command, file) in [("build", format!("{name}_prog.tn")), ("tenon", format!("{name}.tn")), ("python", format!("{name}.tn"))] {
            let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).args([command, &file, "-o"]).arg(base.join(command).join(name)).current_dir(&base));
            assert!(!out.status.success(), "{command} {name}");
            assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), error, "{command} {name}");
        }
    }
    let fits = format!(
        "{head}(type (s a) <one_of: (a, num) | more: [(s a)] | no>)\n{}(crate \"aware-lib\" @path {:?})\n\
         # A twin, its eq structural whatever it holds.\n(foreign @clone @rust aware_lib::Twin<$a> (twin a) obj)\n# x twice.\n(extern @rust aware_lib::twin_of (twin_of x:a) (twin a))\n\
         (impl @structural (eq (twin a)) (extern @rust aware_lib::same_twin @pure (== x:(twin a) y:(twin a)) num))\n\
         # x metres.\n(extern (metres x:f64) length)\n",
        eq("(s a)", " where a: eq"),
        lib.replace("plain-lib", "aware-lib")
    );
    std::fs::write(base.join("fits.tn"), fits).unwrap();
    let prog = "(import fits)\n(type @derive eq box <box: length | empty>)\n\
        (print ((one_of (1, 2)) == (one_of (1, 2))) ((more (list.one (one_of (1, 2)))) == no) ((twin_of (box (metres 1.0))) == (twin_of empty)))\n";
    std::fs::write(base.join("fits_prog.tn"), prog).unwrap();
    let (_, exe) = tenonc_in(&base, "build", "fits_prog.tn", &[], "structural-sums/fits", "fits_prog");
    assert_eq!(ran(&exe, &[]), "1 0 0\n");
}

/// `@structural` on an impl for a library type without `@clone` is an error, used or not.
#[test]
fn a_structural_impl_for_a_type_without_clone_is_refused() {
    let base = root().join("../target/tenon-rust-build/structural");
    std::fs::create_dir_all(&base).unwrap();
    let eq = "(impl @structural (eq t) (extern @rust tenon_lang::rt::eq @pure (== x:t y:t) num))\n";
    let show = "(impl @structural (show t) (extern @rust tenon_lang::rt::display @pure (show x:t) text))\n";
    let eq_of = "(impl @structural (eq (p a)) (extern @rust plain_lib::none::same @pure (== x:(p a) y:(p a)) num where a: eq))\n";
    let show_of = "(impl @structural (show (p a)) (extern @rust plain_lib::none::shown @pure (show x:(p a)) text))\n";
    let cases = [
        ("eq_used", eq, "((new) == (new))", "eq t", "compares"),
        ("eq_unused", eq, "1", "eq t", "compares"),
        ("show_used", show, "(new)", "show t", "writes"),
        ("show_unused", show, "1", "show t", "writes"),
        ("eq_of_used", eq_of, "((new_of) == (new_of))", "eq (p a)", "compares"),
        ("eq_of_unused", eq_of, "1", "eq (p a)", "compares"),
        ("show_of_used", show_of, "(new_of)", "show (p a)", "writes"),
        ("show_of_unused", show_of, "1", "show (p a)", "writes"),
    ];
    for (name, marked, prog, head, does) in cases {
        let error = format!("{name}.({head}): @structural says the impl {does} as tenon_lang::Foreign does, which a library type without @clone need not implement: write the impl without @structural (tenonc.md 5)");
        let types = "# A type.\n(foreign @rust plain_lib::none::T t obj)\n# One.\n(extern (new) t)\n# A type with a parameter.\n(foreign @rust plain_lib::none::P<$a> (p a) obj)\n# One.\n(extern (new_of) (p num))\n";
        std::fs::write(base.join(format!("{name}.tn")), format!("(import std.num)\n(import std.io)\n(rust plain_lib::none)\n{types}{marked}")).unwrap();
        std::fs::write(base.join(format!("{name}_prog.tn")), format!("(import {name})\n{prog}\n")).unwrap();
        for (command, file) in [("build", format!("{name}_prog.tn")), ("tenon", format!("{name}.tn")), ("python", format!("{name}.tn"))] {
            let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).args([command, &file, "-o"]).arg(base.join(command).join(name)).current_dir(&base));
            assert!(!out.status.success(), "{command} {name}");
            assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), error, "{command} {name}");
        }
    }
}

/// A mistake in an item of a library source is an error of that item in every command, whether functions name
/// what it declares or not, in its source or in another.
#[test]
fn a_mistake_in_an_item_of_a_library_is_at_the_item() {
    let base = root().join("../target/tenon-rust-build/mistakes");
    std::fs::create_dir_all(&base).unwrap();
    const HEAD: &str = "(import std.num)\n(rust plain_lib::none)\n";
    let uses = "# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:num) [t])\n";
    let found = "expected (infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9, found 99";
    let cases = [
        ("tag_type", "# T.\n(type t <b | c: [nope]>)\n", uses, "4:18", "unknown type nope in (type t <b | c: [nope]>); known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 t, X?, [X], (A, B) and A->B"),
        ("tag_again", "# T.\n(type t <b | c | b>)\n", uses, "4:18", "tag b appears twice in <b | c | b>"),
        ("derived", "# T.\n(type @derive plus t <b | c>)\n", uses, "4:15", "@derive takes eq, ord or show; found plus: write (impl (plus t) ...)"),
        ("endless", "# T.\n(type t <b: t>)\n", uses, "4:7", "t has no finite value: some tag must carry no t"),
        ("carrier", "# T.\n(foreign t words)\n", uses, "4:12", "t: unknown carrier words"),
        ("trait_again", "# T.\n(trait @rust a::T (t a) (m x:a) num)\n# T.\n(trait @rust a::T (t a) (m x:a) num)\n", "# f.\n(extern (f x:a) num where a: t)\n", "6:1", "t is already defined at PATH:4:1: a source text defines a name once"),
        ("level", "(infix left 99 ~)\n", "# f.\n(extern @rust a::f (~ x:num y:num) num)\n", "3:13", found),
    ];
    for (name, item, uses, at, e) in cases {
        std::fs::write(base.join(format!("{name}.tn")), format!("{HEAD}{item}")).unwrap();
        std::fs::write(base.join(format!("{name}_used.tn")), format!("{HEAD}{item}{uses}")).unwrap();
        std::fs::write(base.join(format!("{name}_by.tn")), format!("(import {name})\n{HEAD}{uses}")).unwrap();
        for (source, wrong) in [(name.to_string(), name.to_string()), (format!("{name}_used"), format!("{name}_used")), (format!("{name}_by"), name.to_string())] {
            if name == "level" && source.ends_with("_by") {
                continue;
            }
            std::fs::write(base.join(format!("{source}_prog.tn")), format!("(import {source})\n1\n")).unwrap();
            for command in ["", "build", "tenon", "python"] {
                let file = if matches!(command, "" | "build") { format!("{source}_prog.tn") } else { format!("{source}.tn") };
                let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).args(Some(command).filter(|c| !c.is_empty())).args([&file, "-o"]).arg(base.join(format!("out-{command}-{source}"))).current_dir(&base));
                let path = format!("{wrong}.tn");
                assert!(!out.status.success(), "{command} {source}");
                assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), format!("{path}:{at}: {}", e.replace("PATH", &path)), "{command} {source}");
            }
        }
    }
}

/// A method of an impl that does not fit its trait is an error at its place, used or not.
#[test]
fn a_method_that_does_not_fit_its_trait_is_named() {
    let base = root().join("../target/tenon-rust-build/methods");
    std::fs::create_dir_all(&base).unwrap();
    let declared = |sig: &str| format!("(extern @rust tenon_lang::rt::eq @pure {sig}): the method == of (eq length) is declared (== x:length y:length) num");
    let cases = [
        ("parameter_type", "@pure (== x:length y:num) num", "5:19", declared("(== x:length y:num) num")),
        ("parameter_count", "@pure (== x:length) num", "5:19", declared("(== x:length) num")),
        ("result_type", "@pure (== x:length y:length) text", "5:19", declared("(== x:length y:length) text")),
        ("not_pure", "(== x:length y:length) num", "5:19", "(impl (eq length)): == is @pure in eq, and its extern is not".to_string()),
        ("extra", "@pure (== x:length y:length) num) (extern @rust a::b @pure (same x:length) num", "5:112", "same is no method of eq; its methods: ==".to_string()),
        ("attribute", "@at @pure (== x:length y:length) num", "5:52", "==: the extern of a method takes the attributes @prefix, @pure and @rust; found @at".to_string()),
    ];
    let impls = cases.map(|(name, sig, at, e)| (name, format!("(impl (eq length) (extern @rust tenon_lang::rt::eq {sig}))"), at, e));
    let missing = ("missing", "(impl (eq length))".to_string(), "5:1", "(impl (eq length)) has no ==: write (def (== x y) ...)".to_string());
    for (name, imp, at, e) in impls.into_iter().chain([missing]) {
        std::fs::write(base.join(format!("{name}.tn")), format!("(import std.num)\n(rust plain_lib::lengths)\n# A length.\n(foreign @rust plain_lib::lengths::Length length obj)\n{imp}\n(import std.io)\n")).unwrap();
        std::fs::write(base.join(format!("{name}_prog.tn")), format!("(import {name})\n1\n")).unwrap();
        for (command, file) in [("build", format!("{name}_prog.tn")), ("tenon", format!("{name}.tn")), ("python", format!("{name}.tn"))] {
            let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).args([command, &file, "-o"]).arg(base.join(command).join(name)).current_dir(&base));
            assert!(!out.status.success(), "{command} {name}");
            assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), format!("{name}.tn:{at}: {e}"), "{command} {name}");
        }
    }
}

/// Where a Rust library function has a tuple of more than 12 positions that is not converted,
/// `tenonc` names the parameter or the result.
#[test]
fn a_long_tuple_inside_a_value_of_a_rust_library_is_named() {
    let base = root().join("../target/tenon-rust-build/long-inside");
    std::fs::create_dir_all(&base).unwrap();
    let t = "(num, num, num, num, num, num, num, num, num, num, num, num, num)";
    let cases = [
        ("in_list", format!("(f xs:[{t}]) num"), "(f empty)", format!("its parameter xs:[{t}] holds a tuple of 13 positions inside a list, an option, a result or a library type")),
        ("in_option", format!("(f x:(num, {t}?)) num"), "(f (1, none))", format!("its parameter x:(num, {t}?) holds a tuple of 13 positions inside a list, an option, a result or a library type")),
        ("in_result", format!("(f x:num) [[{t}]]"), "(f 1)", format!("its result [[{t}]] holds a tuple of 13 positions inside a list, an option, a result or a library type")),
        ("changed", format!("(f @mut x:{t}) {t}"), "(f (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12))", format!("its parameter x:{t} holds a tuple of 13 positions in a @mut parameter")),
        ("closure", format!("(f @closure g:num->{t} x:num) num"), "(f (1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1) 1)", format!("its parameter g:num->{t} holds a tuple of 13 positions in what a @closure function takes or gives")),
    ];
    for (name, head, call, error) in cases {
        let error = format!("{name}.f: {error}, where a Rust library function has one of at most 12 (tenonc.md 3.1)");
        std::fs::write(base.join(format!("{name}.tn")), format!("(import std.num)\n(rust plain_lib::none)\n# f.\n(extern {head})\n")).unwrap();
        std::fs::write(base.join(format!("{name}_prog.tn")), format!("(import {name})\n{call}\n")).unwrap();
        for (command, file) in [("build", format!("{name}_prog.tn")), ("tenon", format!("{name}.tn"))] {
            let out = output(Command::new(env!("CARGO_BIN_EXE_tenonc")).args([command, &file, "-o"]).arg(base.join(command).join(name)).current_dir(&base));
            assert!(!out.status.success(), "{command} {name}");
            assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), error, "{command} {name}");
        }
    }
}

/// `tenonc build`: a generic Rust function takes and gives long tuples as compiled code holds them.
#[test]
fn long_tuples_go_to_generic_rust_functions() {
    let base = root().join("../target/tenon-rust-build/long-generic");
    std::fs::create_dir_all(&base).unwrap();
    let lib = std::fs::canonicalize(root().join("tests/plain-lib")).unwrap();
    let lib = lib.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
    std::fs::write(base.join("pairs.tn"), format!("(crate \"plain-lib\" @path {lib:?})\n(rust plain_lib::long)\n# t turned.\n(extern (swap t:(a, b)) (b, a))\n")).unwrap();
    std::fs::write(base.join("long_swap.tn"), "(import pairs)\nt = (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)\n(print (swap (t, \"a\")) (swap ((swap (1, t)), (2, 3))))\n").unwrap();
    let (_, exe) = tenonc_in(&base, "build", "long_swap.tn", &[], "long-swap", "long_swap");
    assert_eq!(ran(&exe, &[]), "(a, (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)) ((2, 3), ((0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12), 1))\n");
}

/// `tenonc build`: a generic Rust function takes and gives sums that carry functions.
#[test]
fn sums_that_carry_functions_go_to_generic_rust_functions() {
    let base = root().join("../target/tenon-rust-build/fn-sums");
    std::fs::create_dir_all(&base).unwrap();
    let lib = tenon_rust::cargo::plain_path(&std::fs::canonicalize(root().join("tests/plain-lib")).unwrap());
    let source = format!(
        "(import std.num)\n(import std.io)\n(crate \"plain-lib\" @path \"{}\")\n(rust plain_lib::generic)\n\n\
         # A switch.\n(type sw <on: num->num | off>)\n# A stream.\n(type stream <done | more: (num, num->stream)>)\n\
         # The number of xs.\n(extern (count xs:[sw]) num)\n# The last of xs.\n(extern (last xs:[sw]) sw?)\n# x twice.\n(extern (twice x:stream) [stream])\n",
        lib.to_string_lossy().replace('\\', "/")
    );
    std::fs::write(base.join("sums.tn"), source).unwrap();
    let prog = "(import sums)\n(def @junction (apply step x) (step x))\n\
        (def (inc n:num) n + 1)\n\
        (def (evens n:num) (more (n, (id + 2 |> evens))))\n\
        (def (second s:stream) (case (more (_, next:num->stream)) ((next 4) |> (case (more (n, _)) n done 0)) done 1 s))\n\
        ss = (list.concat (list.one off) (list.one (on inc)))\n\
        (print (count ss) ((sums.last ss) |> (case (some s) (case (on f:num->num) (f 6) off 0 s) none 9)) (list.map second (twice (evens 0))))\n";
    std::fs::write(base.join("use_sums.tn"), prog).unwrap();
    let (_, exe) = tenonc("build", &base.join("use_sums.tn").to_string_lossy(), &[], "fn-sums/use_sums", "use_sums");
    assert_eq!(ran(&exe, &[]), "2 7 [6, 6]\n");
}

/// The functions of `aware_lib::generic` that give what they find: the name, the type of the parameter in
/// which `a` is what they find, and a value of it made of one, `E`.
const FOUND: &[(&str, &str, &str)] = &[
    ("slice", "[a]", "[E, E]"),
    ("vec", "[a]", "[E]"),
    ("vec_ref", "[a]", "[E]"),
    ("list", "[a]", "[E]"),
    ("list_ref", "[a]", "[E]"),
    ("option", "a?", "(some E)"),
    ("option_ref", "a?", "(some E)"),
    ("option_of_option", "a??", "(some (some E))"),
    ("option_of_vec", "[a]?", "(some [E])"),
    ("rows", "[[a]]", "[[E], [E, E]]"),
    ("vec_of_vecs", "[[a]]", "[[E], [E]]"),
    ("vec_of_lists", "[[a]]", "[[E]]"),
    ("cube", "[[[a]]]", "[[[E]]]"),
    ("options", "[a?]", "[(some E)]"),
    ("vec_of_options", "[a?]", "[(some E)]"),
    ("beside", "([a], num)", "([E], 1)"),
    ("slice_beside", "([a], text)", "([E], \"t\")"),
    ("option_beside", "(a?, text)", "((some E), \"t\")"),
    ("pairs", "[(a, text)]", "[(E, \"t\"), (E, \"u\")]"),
    ("vec_of_pairs", "[(a, num)]", "[(E, 1)]"),
    ("option_of_pair", "(a, text)?", "(some (E, \"t\"))"),
    ("dict", "(dict.dict text a)", "(dict.of [(\"k\", E)])"),
    ("dict_ref", "(dict.dict text a)", "(dict.of [(\"k\", E)])"),
    ("dict_of_vecs", "(dict.dict text [a])", "(dict.of [(\"k\", [E, E])])"),
    ("dicts", "[(dict.dict text a)]", "[(dict.of [(\"k\", E)])]"),
    ("twin", "(twin a)", "(twin_of E)"),
    ("twin_ref", "(twin a)", "(twin_of E)"),
    ("twins", "[(twin a)]", "[(twin_of E)]"),
    ("option_of_twin", "(twin a)?", "(some (twin_of E))"),
    ("twin_of_lists", "(twin [a])", "(twin_of [E])"),
];

/// A library source declaring what `decls` writes of aware-lib, after a type of each kind with its `show`.
fn generic_source(decls: &str, own: bool) -> String {
    let lib = tenon_rust::cargo::plain_path(&std::fs::canonicalize(root().join("tests/aware-lib")).unwrap());
    let mut s = format!(
        "(import std.num)\n(import std.io)\n(import std.f64)\n(import @qualified std.dict)\n(crate \"aware-lib\" @path \"{}\")\n(rust aware_lib::generic)\n\
         # A light.\n(type @derive show light <red | green: num>)\n\
         # A count.\n(foreign @rust aware_lib::misread::Tally tally obj)\n(impl (show tally) (extern @rust aware_lib::generic::shown @pure (show t:tally) text))\n\
         # A count of n.\n(extern @rust aware_lib::misread::tally (tally n:num) tally)\n\
         # A coin.\n(foreign @clone @rust aware_lib::Coin coin obj)\n(impl (show coin) (extern @rust tenon_lang::rt::display @pure (show c:coin) text))\n\
         # A coin of n cents.\n(extern @rust aware_lib::coin (coin n:num) coin)\n",
        lib.to_string_lossy().replace('\\', "/")
    );
    if own {
        for (name, path, carrier, of) in [("tick", "Tick", "word", "num"), ("rate", "Rate", "float", "f64"), ("code", "Code", "str", "text")] {
            s += &format!(
                "# A {name}.\n(foreign @rust aware_lib::carriers::{path} {name} {carrier})\n(impl (show {name}) (extern @rust aware_lib::carriers::show_{name} @pure (show x:{name}) text))\n\
                 # A {name} of x.\n(extern @rust aware_lib::carriers::{name}_of ({name} x:{of}) {name})\n"
            );
        }
        s += "# A value twice.\n(foreign @clone @rust aware_lib::Twin<$a> (twin a) obj)\n# x twice.\n(extern @rust aware_lib::twin_of (twin_of x:a) (twin a))\n";
    }
    s + decls
}

/// What the program `prog` on the library source `lib` writes, which `tenonc COMMAND` builds in `name`.
fn generic_run(name: &str, command: &str, lib: &str, prog: &str) -> String {
    let base = root().join("../target/tenon-rust-build").join(name);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("generic.tn"), lib).unwrap();
    let file = format!("{}.tn", name.replace('-', "_"));
    std::fs::write(base.join(&file), format!("(import generic)\n(import @qualified std.dict)\n{prog}")).unwrap();
    match command {
        "build" => ran(&tenonc_in(&base, "build", &file, &[], &format!("{name}-crate"), &name.replace('-', "_")).1, &[]),
        _ => {
            let exe = format!("tenon-{name}");
            let (_, tenon) = tenonc_in(&base, "tenon", &file, &["--name", &exe], &exe, &exe);
            ran(&tenon, &[&base.join(&file).to_string_lossy()])
        }
    }
}

/// A type variable in a list, an option, a tuple, std's maps and a library's own type, at each kind of type: the
/// type parameter of the Rust function is the Rust type compiled code holds it as, in each shape of the parameter.
#[test]
fn a_type_variable_in_another_type_is_passed_to_each_rust_shape() {
    let values = [
        ("3", "3"),
        ("\"a\"", "a"),
        ("7u8", "7"),
        ("1.5", "1.5"),
        ("red", "red"),
        ("(green 2)", "(green 2)"),
        ("(tally 4)", "4 tallied"),
        ("(coin 5)", "5c"),
        ("(tick 6)", "6"),
        ("(rate 2.5)", "2.5"),
        ("(code \"c\")", "c"),
        ("(1, \"b\")", "(1, b)"),
        ("[\"x\", \"y\"]", "[x, y]"),
        ("[(tick 1)]", "[1]"),
        ("[(tally 2)]", "[2 tallied]"),
        ("(some \"q\")", "q"),
        ("[red, (green 1)]", "[red, (green 1)]"),
        ("((tally 1), (rate 0.5))", "(1 tallied, 0.5)"),
    ];
    let (mut decls, mut prog, mut expected) = (String::new(), String::new(), String::new());
    for (name, ty, value) in FOUND {
        for (cx, path) in [("", ""), ("_cx", "cx::")] {
            decls += &format!("# Found.\n(extern @rust aware_lib::generic::{path}{name} (f_{name}{cx} x:{ty}) [a])\n");
            let calls: Vec<String> = values.iter().map(|(v, _)| format!("(f_{name}{cx} {})", value.replace('E', v))).collect();
            // `twin` holds its value twice.
            let n = value.matches('E').count() * if ty.contains("twin") { 2 } else { 1 };
            let shown: Vec<String> = values.iter().map(|(_, s)| format!("[{}]", vec![*s; n].join(", "))).collect();
            prog += &format!("(print {})\n", calls.join(" "));
            expected += &format!("{}\n", shown.join(" "));
        }
    }
    assert_eq!(generic_run("generic-found", "build", &generic_source(&decls, true), &prog), expected);
}

/// The examples of `docs/tenonc.md` section 3.1.
#[test]
fn a_generic_function_is_called_on_values_of_several_types() {
    assert_eq!(ran(&build("generic_prog").1, &[]), "2 1\n[a, b] [a, b]\n");
}

/// A sum declared in those places, which the Rust function has as a type parameter too, compiled and in process.
#[test]
fn a_sum_in_another_type_is_passed_to_each_rust_shape() {
    let (mut decls, mut prog, mut expected) = (String::new(), String::new(), String::new());
    for (name, ty, value) in FOUND.iter().filter(|(_, ty, _)| !ty.contains("twin")) {
        for (cx, path) in [("", ""), ("_cx", "cx::")] {
            let ty = ty.replace("a)", "light)").replace("a]", "light]").replace("a?", "light?").replace("(a,", "(light,");
            decls += &format!("# Found.\n(extern @rust aware_lib::generic::{path}{name} (f_{name}{cx} x:{ty}) [light])\n");
            prog += &format!("(print (f_{name}{cx} {}) (f_{name}{cx} {}))\n", value.replace('E', "red"), value.replace('E', "(green 2)"));
            let of = |s: &str| format!("[{}]", vec![s; value.matches('E').count()].join(", "));
            expected += &format!("{} {}\n", of("red"), of("(green 2)"));
        }
    }
    let lib = generic_source(&decls, false);
    for command in ["build", "tenon"] {
        assert_eq!(generic_run(&format!("generic-sums-{command}"), command, &lib, &prog), expected);
    }
}

/// Type variables in several parameters, in `@mut` ones, in what functions take and give, of functions as values, and of
/// Rust functions that are not generic there, which a value is converted for as for any other type.
#[test]
fn type_variables_are_passed_in_every_kind_of_parameter() {
    let decls = "# Turned.\n(extern (turned xs:[[a]]) [[a]])\n\
        # The first n.\n(extern (several xs:[a] n:num ys:[[a]] z:(b, [a])? w:a) ([a], b?))\n\
        # xs and x.\n(extern (push x:a @mut xs:[a]) [a])\n\
        # The last and the others.\n(extern (pop @mut xs:[a]) (a?, [a]))\n\
        # Changed.\n(extern (flip @mut xs:[[a]] @mut x:a? @mut y:a) ([[a]], a?, a))\n\
        # f of each.\n(extern (map_by @closure f:a->b xs:[a]) [b] @rust aware_lib::generic::map)\n\
        # All of f of each.\n(extern (spread @closure f:a->[b] xs:[a]) [b])\n\
        # x by f.\n(extern (fold @closure f:b->a->b x:b xs:[[a]]) b)\n\
        # The sum of f.\n(extern (step f:a->num xs:[[a]]) num)\n\
        # The number.\n(extern @rust aware_lib::generic::exact::texts (texts xs:[a]) num)\n\
        # The number.\n(extern @rust aware_lib::generic::exact::paths (paths xs:[(a, num)]) num)\n\
        # The length.\n(extern @rust aware_lib::generic::exact::word (word x:a?) num)\n\
        # The sum.\n(extern @rust aware_lib::generic::exact::refs (refs xs:[(a, num)]) num)\n\
        # The worth.\n(extern @rust aware_lib::generic::exact::coins (coins xs:[(coin, coin)]) num)\n\
        # The number.\n(extern @rust aware_lib::generic::exact::counts (counts xs:(dict.dict text [num])) num)\n\
        # The sum.\n(extern @rust aware_lib::generic::exact::lists (lists xs:(twin [num])) num)\n"
        .replace("(map_by @closure f:a->b xs:[a]) [b] @rust aware_lib::generic::map)", "@rust aware_lib::generic::map (map_by @closure f:a->b xs:[a]) [b])");
    let prog = "(def (two x) [x, x])\n(def (first x y) x)\n(def (one x) 1)\n(def (inc n:num) n + 1)\n(def (made n:num) (tally n))\n(def (tallies n:num) [(tally n)])\n\
        (print (turned [[\"a\"], [\"b\", \"c\"]]) (turned [[(tick 1)], []]))\n\
        (print (several [\"a\"] 9 [[\"b\"], [\"c\"]] (some ((tally 1), [\"d\"])) \"e\") (several [red] 2 [[(green 1)]] (some (1, [red])) red))\n\
        (print (generic.push \"b\" [\"a\"]) (generic.push (tally 2) [(tally 1)]) (generic.push red []) (pop [(1, \"a\"), (2, \"b\")]) (pop [(code \"z\")]))\n\
        (print (flip [[\"a\"], [\"b\"]] none \"c\") (flip [[(tally 1)]] (some (tally 2)) (tally 3)))\n\
        (print (map_by two [\"a\", \"b\"]) (map_by made [1, 2]) (map_by one [(tally 1)]) (map_by two [(some red)]))\n\
        (print (spread two [(tick 1), (tick 2)]) (spread tallies [1, 2]) (generic.fold first \"x\" [[1], [2]]) (generic.fold first (tally 1) [[\"a\"]]))\n\
        (print (step one [[\"a\"], [\"b\"]]) (step one [[inc]]) (length (f_slice [inc, inc])) (length (generic.push inc [inc])))\n\
        (print (texts [\"a\", \"b\"]) (paths [(\"a\", 1)]) (word (some \"abc\")) (refs [(red, 1), (red, 2)]) (refs [((tally 1), 3)]))\n\
        (print (coins [((coin 2), (coin 3))]) (counts (dict.of [(\"a\", [1, 2])])) (lists (twin_of [1, 2])))\n";
    let lib = generic_source(&format!("{decls}# Found.\n(extern @rust aware_lib::generic::slice (f_slice xs:[a]) [a])\n"), true);
    assert_eq!(
        generic_run("generic-kinds", "build", &lib, prog),
        "[[b, c], [a]] [[], [1]]\n([a, b, c, d, e], 1 tallied) ([red, (green 1)], 1)\n[a, b] [1 tallied, 2 tallied] [red] ((2, b), [(1, a)]) (z, [])\n\
         ([[b], [a]], c, b) ([[1 tallied]], 3 tallied, 1 tallied)\n[[a, a], [b, b]] [1 tallied, 2 tallied] [1] [[red, red]]\n\
         [1, 1, 2, 2] [1 tallied, 2 tallied] x 1 tallied\n2 1 2 2\n2 1 3 3 3\n6 2 6\n"
    );
}

#[test]
fn crate_items_give_their_dependency_lines() {
    use tenon_lang::{Crate, Git, GitRef};
    let c = |name: &str| Crate { module: "m", name: name.into(), version: None, path: None, git: None, features: Vec::new(), default_features: true };
    let line = |c: Crate| tenon_rust::cargo::dependency(&c).unwrap();
    assert_eq!(line(Crate { version: Some("1".into()), ..c("regex") }), r#""regex" = { version = "1" }"#);
    let git = |reference| Some(Git { url: "https://example.com/r.git".into(), reference });
    assert_eq!(line(Crate { git: git(None), ..c("r") }), r#""r" = { git = "https://example.com/r.git" }"#);
    assert_eq!(
        line(Crate { git: git(Some(GitRef::Branch("dev".into()))), version: Some("0.2".into()), ..c("r") }),
        r#""r" = { git = "https://example.com/r.git", branch = "dev", version = "0.2" }"#
    );
    assert_eq!(line(Crate { git: git(Some(GitRef::Tag("v1".into()))), ..c("r") }), r#""r" = { git = "https://example.com/r.git", tag = "v1" }"#);
    assert_eq!(line(Crate { git: git(Some(GitRef::Rev("0a1b".into()))), ..c("r") }), r#""r" = { git = "https://example.com/r.git", rev = "0a1b" }"#);
    assert_eq!(
        line(Crate { version: Some("1".into()), features: vec!["derive".into(), "rc".into()], default_features: false, ..c("serde") }),
        r#""serde" = { version = "1", features = ["derive", "rc"], default-features = false }"#
    );
    let missing = Crate { path: Some(root().join("tests/no-such-lib")), ..c("gone") };
    assert!(tenon_rust::cargo::dependency(&missing).unwrap_err().starts_with("crate \"gone\" of m: @path "));
}

/// `git ARGS` in `dir`, which succeeds.
fn git(dir: &std::path::Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=tenon", "-c", "user.email=tenon@localhost", "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?} failed:\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_library_in_a_git_repository_is_fetched_at_its_tag() {
    let base = root().join("../target/tenon-rust-build/git");
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("Cargo.toml"), "[package]\nname = \"git-lib\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n").unwrap();
    std::fs::write(repo.join("src/lib.rs"), "pub fn answer() -> i64 {\n    42\n}\n").unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "v1"]);
    git(&repo, &["tag", "v1"]);
    std::fs::write(repo.join("src/lib.rs"), "pub fn answer() -> i64 {\n    43\n}\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "after v1"]);
    let repo = tenon_rust::cargo::plain_path(&std::fs::canonicalize(&repo).unwrap());
    let url = format!("file:///{}", repo.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
    let lib = format!("(import std.num)\n(crate \"git-lib\" @git \"{url}\" @tag \"v1\")\n(rust git_lib)\n\n# The answer.\n(extern (answer) num)\n");
    std::fs::write(base.join("gitlib.tn"), lib).unwrap();
    std::fs::write(base.join("answer.tn"), "(import gitlib)\n\n(answer)\n").unwrap();
    let file = base.join("answer.tn");
    let (dir, exe) = tenonc("build", &file.to_string_lossy(), &[], "git/answer", "answer");
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(manifest.contains(&format!("\"git-lib\" = {{ git = \"{url}\", tag = \"v1\" }}")), "{manifest}");
    let ran = output(&mut Command::new(&exe));
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim_end(), "42");
}
