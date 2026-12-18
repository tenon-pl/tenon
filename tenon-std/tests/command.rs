//! The command `tenon` on programs read from stdin and from files (`docs/program.md` 4), which the
//! snapshots cannot feed.

#![forbid(unsafe_code)]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const IMPORTS_LIB: &str = "(import lib)\n(lib.twice 4)\n";

/// The exit status, stdout and stderr of `tenon ARGS` run in `dir`, with `input` on stdin.
fn tenon(args: &[&str], dir: &Path, input: &[u8]) -> (Option<i32>, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_tenon"));
    let mut child = c.args(args).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // The process may end without reading its input.
    let _ = child.stdin.take().unwrap().write_all(input);
    let out = child.wait_with_output().unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap().replace("\r\n", "\n");
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn gives(code: i32, out: &str, err: &str) -> (Option<i32>, String, String) {
    (Some(code), out.into(), err.into())
}

/// An empty directory of this process holding `sub/lib.tn` and `sub/main.tn`, which imports it.
fn files(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tenon-command-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub/lib.tn"), "(def (twice n:num) n * 2)\n").unwrap();
    std::fs::write(dir.join("sub/main.tn"), IMPORTS_LIB).unwrap();
    dir
}

#[test]
fn a_program_is_read_from_stdin() {
    let dir = files("stdin");
    assert_eq!(tenon(&["-"], &dir, b"(print \"a\" 1)\n2 + 3\n"), gives(0, "5\n", "a 1\n"));
    assert_eq!(tenon(&["-"], &dir, b"(nosuch 1)"), gives(1, "", "<stdin>:1:2: error: unknown name nosuch\n"));
    assert_eq!(tenon(&["-"], &dir, b"\xff"), gives(1, "", "error: cannot read stdin: invalid data\n"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn imports_are_counted_from_the_file_or_the_current_directory() {
    let dir = files("imports");
    assert_eq!(tenon(&["sub/main.tn"], &dir, b""), gives(0, "8\n", ""));
    let none = "1:1: error: import lib: no source is registered as lib, and there is no file lib.tn\n";
    for (args, input, name) in [(["-e", IMPORTS_LIB].as_slice(), "", "<-e>"), (["-"].as_slice(), IMPORTS_LIB, "<stdin>")] {
        assert_eq!(tenon(args, &dir, input.as_bytes()), gives(1, "", &format!("{name}:{none}")));
        assert_eq!(tenon(args, &dir.join("sub"), input.as_bytes()), gives(0, "8\n", ""));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_is_no_text_is_an_error() {
    let dir = files("text");
    std::fs::write(dir.join("bad.tn"), b"\xff").unwrap();
    assert_eq!(tenon(&["bad.tn"], &dir, b""), gives(1, "", "error: cannot read bad.tn: invalid data\n"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_session_ends_where_stdin_is_no_text() {
    let here = Path::new(".");
    assert_eq!(tenon(&["repl"], here, b"1\n\xff\n2\n"), gives(0, "> 1\n1\n", "error: cannot read stdin: invalid data\n"));
    assert_eq!(tenon(&["repl"], here, b"(inc"), gives(0, "> (inc\n", ""), "an unfinished item is dropped");
}

fn repository() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repository().join(path)).unwrap().replace("\r\n", "\n")
}

/// The lines of `text` without their comments and the blanks at their ends, none empty.
fn code(text: &str) -> Vec<&str> {
    text.lines().map(|l| l.split('#').next().unwrap().trim_end()).filter(|l| !l.is_empty()).collect()
}

#[test]
fn the_program_of_the_readme_gives_what_it_says() {
    let readme = read("README.md");
    let (program, rest) = readme.split_once("tenon -e '").unwrap().1.split_once('\'').unwrap();
    let value = rest.lines().next().unwrap().trim().strip_prefix("# ").unwrap();
    assert_eq!(tenon(&["-e", program], Path::new("."), b""), gives(0, &format!("{value}\n"), ""));
}

#[test]
fn the_examples_of_the_readme_are_those_of_the_files() {
    let readme = read("README.md");
    let (mut file, mut block, mut found) = (String::new(), None::<&str>, 0);
    for line in readme.lines() {
        match (line.strip_prefix("```"), block) {
            (Some(_), Some(kind)) => {
                found += usize::from(kind.is_empty());
                block = None;
            }
            (Some(kind), None) => block = Some(kind),
            (None, Some("")) => {
                let source = read(&file);
                code(line).iter().for_each(|l| assert!(code(&source).contains(l), "{file} has no line {l}"));
            }
            (None, Some(_)) => {}
            (None, None) => {
                if let Some((_, rest)) = line.rsplit_once("](examples/") {
                    let name = rest.split(')').next().unwrap();
                    file = format!("examples/{}", if name == "regex" { "regex/regex.tn" } else { name });
                }
            }
        }
    }
    assert_eq!(found, 4);
}

#[test]
fn the_signature_the_readme_writes_is_the_one_inferred() {
    let readme = read("README.md").split_whitespace().collect::<Vec<_>>().join(" ");
    let signature = readme.split_once("its signature `").unwrap().1.split_once('`').unwrap().0.to_string();
    let input = format!(":{{\n{}:}}\n:i total\n", read("examples/shapes.tn"));
    let (_, out, _) = tenon(&["repl"], Path::new("."), input.as_bytes());
    assert!(out.contains(&format!("\n# {signature}\n")), "{signature} in {out}");
}
