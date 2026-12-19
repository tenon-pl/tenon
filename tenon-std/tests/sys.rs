//! The module `sys` in the command `tenon` and in a host that installs its library: files, standard input,
//! arguments, and the examples of `docs/std.md`.

#![forbid(unsafe_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// A new directory, removed at the end, with what `tests/sys/prog.tn` says there is in it.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("tenon-sys-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for (file, content) in [("locked.txt", &b"kept"[..]), ("bytes.bin", b"\xff"), ("crlf.txt", b"a\r\nb\r\n")] {
            std::fs::write(dir.join(file), content).unwrap();
        }
        let d = Dir(dir);
        d.lock(true);
        d
    }

    fn lock(&self, on: bool) {
        let file = self.0.join("locked.txt");
        let mut p = std::fs::metadata(&file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(on);
        std::fs::set_permissions(&file, p).unwrap();
    }

    /// The exit status, stdout and stderr of `tenon ARGS` run in it.
    fn tenon(&self, args: &[&str], input: &[u8]) -> (Option<i32>, String, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tenon"));
        let mut child = c.args(args).current_dir(&self.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(input);
        let out = child.wait_with_output().unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap().replace("\r\n", "\n");
        (out.status.code(), text(out.stdout), text(out.stderr))
    }

    /// `tenon -e` of the items after `(import std.sys)`.
    fn ran(&self, items: &str) -> (Option<i32>, String, String) {
        self.tenon(&["-e", &format!("(import std.sys)\n{items}")], b"")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        self.lock(false);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn gives(code: i32, out: &str, err: &str) -> (Option<i32>, String, String) {
    (Some(code), out.into(), err.into())
}

#[test]
fn files_stdin_and_arguments() {
    let d = Dir::new("prog");
    let file = repository().join("tenon-std/tests/sys/prog.tn");
    std::fs::copy(&file, d.0.join("prog.tn")).unwrap();
    let (lines, error) = text(&file.with_extension("txt")).trim_end().rsplit_once('\n').map(|(l, e)| (l.to_string(), e.to_string())).unwrap();
    assert_eq!(d.tenon(&["prog.tn", "x", "-y", "z w"], b"first\nsecond\n"), gives(1, "", &format!("{lines}\nprog.tn:29:20: {error}\n")));
    assert_eq!(std::fs::read(d.0.join("c.txt")).unwrap(), b"saved", "content is written as it is");
}

#[test]
fn a_pipeline_stops_at_the_first_err() {
    let d = Dir::new("pipe");
    let file = repository().join("tenon-std/tests/sys/pipe.tn");
    std::fs::copy(&file, d.0.join("pipe.tn")).unwrap();
    let (lines, error) = text(&file.with_extension("txt")).trim_end().rsplit_once('\n').map(|(l, e)| (l.to_string(), e.to_string())).unwrap();
    assert_eq!(d.tenon(&["pipe.tn"], b""), gives(1, "", &format!("{lines}\npipe.tn:32:1: {error}\n")));
}

#[test]
fn the_arguments_follow_the_program() {
    let d = Dir::new("args");
    assert_eq!(d.tenon(&["-e", "(import std.sys)\n(print args)", "-e", "-", "repl"], b""), gives(0, "", "[-e, -, repl]\n"));
    assert_eq!(d.tenon(&["-", "é", ""], "(import std.sys)\n(print args (must stdin))".as_bytes()), gives(0, "", "[é, ] \n"), "stdin is at its end");
    let usage = "usage: tenon FILE.tn [ARG...] | tenon -e SOURCE [ARG...] | tenon - [ARG...] | tenon repl\n";
    for args in [&["repl", "a"][..], &["-x"], &["-e"], &[]] {
        assert_eq!(d.tenon(args, b""), gives(2, "", usage), "{args:?}");
    }
}

#[test]
fn a_session_shares_stdin_with_its_items() {
    let d = Dir::new("repl");
    let (code, out, err) = d.tenon(&["repl"], b"(import std.sys)\n(must stdin)\na\nb\n");
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out, "> (import std.sys)\n> (must stdin)\n\"a\\nb\\n\"\n");
}

#[test]
fn stdin_that_is_no_utf8_is_an_err() {
    let d = Dir::new("stdin");
    let program = "(import std.sys)\n(print (case (ok s) s (err e) e stdin))";
    assert_eq!(d.tenon(&["-e", program], b"\xff"), gives(0, "", "cannot read stdin: not UTF-8\n"));
}

#[test]
fn an_unhandled_result_is_an_error_or_a_warning() {
    let d = Dir::new("unhandled");
    let no_show = |at: &str, call: &str, of: &str| format!("<-e>:{at}: the program writes its value {call}: (result {of} text) has no show: write (impl (show (result a b)) ...)\n");
    assert_eq!(d.ran("(write \"a\" \"b\")"), gives(1, "", &no_show("2:1", "(write \"a\" \"b\")", "num")));
    assert_eq!(d.ran("(write \"a\" \"b\")\n(print \"x\")"), gives(1, "", &no_show("2:1", "(write \"a\" \"b\")", "num")));
    assert!(!d.0.join("a").exists(), "the check comes before the run");
    assert_eq!(d.ran("(write \"a\" \"b\")\n(write \"c\" \"d\")\n1"), gives(0, "1\n", "warning: (write \"c\" \"d\") does not read the previous step's output, which is dropped\nwarning: 1 does not read the previous step's output, which is dropped\n"));
    assert_eq!(d.ran("(print (read \"a\"))").0, Some(1));
    assert_eq!(d.ran("(check (write \"a\" \"b\"))\n(check (write \"c\" \"d\"))"), gives(0, "", ""));
}

/// `check` gives no value, so a step `|> check` passes the result on, as `|> print` does.
#[test]
fn a_piped_check_passes_the_result_on() {
    let d = Dir::new("piped");
    let junction = "(def @junction (apply step x) (step x))\n";
    let (code, _, err) = d.ran(&format!("{junction}(write \"a\" \"b\") |> check"));
    assert_eq!((code, err.contains("(result num text) has no show")), (Some(1), true), "{err}");
    assert_eq!(d.ran(&format!("{junction}(write \"a\" \"b\") |> check\n(write \"c\" \"d\") |> check\n(must (read \"c\"))")), gives(0, "d\n", ""));
}

#[test]
fn an_err_ends_the_run_at_the_call() {
    let d = Dir::new("places");
    let none = "cannot read no: not found\n";
    assert_eq!(d.ran("(def (load p:text) (must (read p)))\n(load \"no\")"), gives(1, "", &format!("<-e>:2:20: {none}")));
    assert_eq!(d.ran("(def @junction (apply step x) (step x))\n\"no\" |> read |> must |> print"), gives(1, "", &format!("<-e>:3:17: {none}")));
    assert_eq!(d.ran("(check (read \"no\"))"), gives(1, "", &format!("<-e>:2:1: {none}")));
}

/// What an `err` of the program's own carries is written by its `show`, which `must` and `check` need.
#[test]
fn an_err_may_carry_any_type_that_has_show() {
    let d = Dir::new("reasons");
    let program = |derive: &str, last: &str| format!("(type {derive}why <code: num>)\n(def (f n:num) (if (n > 0) (ok n) (err (code n)) 0))\n(print (must (f 1)))\n{last}");
    assert_eq!(d.ran(&program("@derive show ", "(must (f 0))")), gives(1, "", "1\n<-e>:5:1: (code 0)\n"));
    assert_eq!(d.ran(&program("@derive show ", "(check (f 0))")), gives(1, "", "1\n<-e>:5:1: (code 0)\n"));
    assert_eq!(d.ran(&program("", "")), gives(1, "", "<-e>:4:9: must: why has no show: write (impl (show why) ...)\n"));
    assert_eq!(d.ran("(type why <code: num>)\n(check (if 1 (ok 1) (err (code 1)) 0))"), gives(1, "", "<-e>:3:2: check: why has no show: write (impl (show why) ...)\n"));
}

#[test]
fn names_of_sys_are_free_without_the_import() {
    let d = Dir::new("names");
    let own = "(type r <ok: num | err>)\n(def (read n:num) (ok n))\n(print (case (ok n) n err 0 (read 3)))";
    assert_eq!(d.tenon(&["-e", own], b""), gives(0, "", "3\n"));
    assert_eq!(d.tenon(&["-e", "(read \"a\")"], b""), gives(1, "", "<-e>:1:2: unknown name read; read is sys.read, which this program does not import: (import std.sys)\n"));
}

#[test]
fn a_host_gives_the_arguments() {
    use tenon_lang::{Options, install, run};
    install(vec![tenon_std::library(), tenon_std::sys::library()]).unwrap();
    let said = |options: &Options| {
        let out = run("(import std.sys)\n(show args)", options).unwrap_or_else(|e| panic!("{e}"));
        match out.value {
            Some(tenon_lang::Value::Str(s)) => s.to_string(),
            _ => panic!("no text"),
        }
    };
    assert_eq!(said(&Options::default()), "[]");
    assert_eq!(said(&Options { args: Some(["a".to_string(), "b c".to_string()].into()), ..Options::default() }), "[a, b c]");
    assert_eq!(said(&Options::default()), "[]", "the arguments are those of one run");
}

/// Files by name.
type Files = Vec<(String, String)>;

/// Of the sections on `sys` and `result` of `docs/NAME`: the files, blocks that start with `# NAME.tn`; and the programs
/// without their comments, each with what it writes: a block that starts with `(import std.sys)`, and the block after it.
fn examples(name: &str) -> (Files, Vec<(String, String)>) {
    let doc = text(&repository().join("docs").join(name));
    let section = doc.split_once("<a id=\"sys\"></a>").expect("the section on sys").1;
    let blocks: Vec<(&str, &str)> = section.split("```").skip(1).step_by(2).filter_map(|b| b.split_once('\n')).collect();
    let code = |b: &str| b.lines().filter(|l| !l.starts_with('#')).map(|l| format!("{l}\n")).collect::<String>();
    let file = |b: &str| Some((b.lines().next()?.strip_prefix("# ").filter(|n| n.ends_with(".tn"))?.to_string(), b.to_string()));
    let programs = blocks.windows(2).filter(|w| w[0].1.starts_with("(import std.sys)")).map(|w| (code(w[0].1), w[1].1.to_string())).collect();
    (blocks.iter().filter_map(|b| file(b.1)).collect(), programs)
}

#[test]
fn the_examples_of_the_document_write_what_it_says() {
    let found = examples("std.md");
    assert_eq!((found.0.len(), found.1.len()), (1, 5), "{found:?}");
    assert_eq!(found, examples("std_cn.md"), "both languages have the same examples");
    let (files, programs) = found;
    for (program, output) in programs {
        let d = Dir::new("doc");
        files.iter().for_each(|(name, text)| std::fs::write(d.0.join(name), text).unwrap());
        std::fs::write(d.0.join("prog.tn"), &program).unwrap();
        let (_, out, err) = d.tenon(&["prog.tn", "notes.txt"], b"b\na\n");
        assert_eq!(format!("{err}{out}"), output, "{program}");
    }
}
