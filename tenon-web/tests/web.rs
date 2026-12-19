//! The runner and the session of the site's pages write what `tenon` and `tenon repl` write.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use tenon_web::{MAX_DEPTH, Repl, Reply, run};

const FENCE: &str = "```";

/// The programs of a document that import no file, each with the output block after it: the
/// sections with a file block (first line `# NAME.tn`) are left out, as the site runs none.
fn programs(text: &str) -> Vec<(String, String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let block = |from: usize| -> (String, usize) {
        let end = (from..lines.len()).find(|&i| lines[i] == FENCE).expect("a block with an end");
        (lines[from..end].iter().map(|l| format!("{l}\n")).collect(), end)
    };
    let mut found = Vec::new();
    let mut title = String::new();
    let mut with_files = false;
    let mut i = 0;
    while i < lines.len() {
        if let Some(t) = lines[i].strip_prefix("## ") {
            (title, with_files) = (t.to_string(), false);
        }
        if lines[i] != "```tenon program" {
            i += 1;
            continue;
        }
        let (code, end) = block(i + 1);
        i = end + 1;
        if code.starts_with("# ") && code.lines().next().is_some_and(|l| l.ends_with(".tn")) {
            with_files = true;
            continue;
        }
        let Some(next) = (i..lines.len()).find(|&j| !lines[j].trim().is_empty()) else { continue };
        if lines[next] != "```text" {
            continue;
        }
        let (output, close) = block(next + 1);
        i = close + 1;
        if !with_files {
            found.push((title.clone(), code, output));
        }
    }
    found
}

#[test]
fn the_examples_write_what_the_document_says() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let text = std::fs::read_to_string(root.join("docs/examples.md")).unwrap().replace("\r\n", "\n");
    let found = programs(&text);
    assert!(found.len() >= 10, "docs/examples.md has {} programs", found.len());
    for (title, code, output) in found {
        assert_eq!(run(&code), output, "{title}");
    }
}

#[test]
fn a_run_writes_warnings_output_and_the_value_or_error_as_tenon_does() {
    assert_eq!(run("(print \"hi\" 1)\n6 * 7"), "hi 1\n42\n");
    assert_eq!(run("x = 3"), "warning: x is defined and never read\n");
    assert_eq!(run("1 +"), "<source>:1:4: expected an expression, found the end\n");
    assert_eq!(run("(print \"before\")\n(assert 0 \"stop\")"), "before\n<source>:2:1: stop\n");
    assert_eq!(run("(import geometry)"), "<source>:1:9: import geometry: no source is registered as geometry, and there is no file geometry.tn\n");
    assert_eq!(run("(import std.sys)"), "<source>:1:9: import std.sys: this host does not provide the module std.sys (files, standard input and arguments)\n");
}

#[test]
fn a_run_ends_with_an_error_past_the_depth_the_page_allows() {
    let down = "(def (down n:num) (if (n < 1) 0 (1 + (down (n - 1))) n))\n";
    assert_eq!(run(&format!("{down}(down {})", MAX_DEPTH - 10)), format!("{}\n", MAX_DEPTH - 10));
    assert_eq!(run(&format!("{down}(down {})", MAX_DEPTH + 10)), format!("<source>:1:38: recursion deeper than {MAX_DEPTH} calls in down, the run's limit\n"));
    let count = "(def (count n:num k:num) (if (n == 0) k (count (n - 1) (k + 1)) n))\n(count 100000 0)";
    assert_eq!(run(count), "100000\n", "a self tail call adds no level");
}

#[test]
fn a_session_replies_as_tenon_repl_does() {
    let mut r = Repl::new().unwrap();
    let mut replies = Vec::new();
    let lines = [
        "(def @junction (apply step x) (step x))",
        "(def (dbl n:num)",
        "  n * 2)",
        ":t dbl",
        ":t show",
        "21 |> dbl |> (print \"x\")",
        "nosuch",
        ":{",
        "3",
        "|> dbl",
        ":}",
        ":nosuch",
        ":save f.txt",
        ":load f64",
        "(def (down n:num) (if (n < 1) 0 (1 + (down (n - 1))) n))",
        &format!("(down {})", MAX_DEPTH + 10),
        "dbl",
    ];
    for l in lines {
        let prompt = r.prompt();
        replies.push(format!("{prompt}{l}\n{}", r.line(l)));
    }
    let want = [
        "> (def @junction (apply step x) (step x))\n",
        "> (def (dbl n:num)\n",
        "  ..   n * 2)\n",
        "> :t dbl\nnum->num\n",
        "> :t show\na->text where a: show\n",
        "> 21 |> dbl |> (print \"x\")\nx\n42\n",
        "> nosuch\n<repl>:1:1: unknown name nosuch\n",
        "> :{\n",
        "  .. 3\n",
        "  .. |> dbl\n",
        "  .. :}\n6\n",
        "> :nosuch\nunknown command or missing argument: :nosuch; :help lists the commands\n",
        "> :save f.txt\n:save is not available here; tenon repl has it\n",
        "> :load f64\n:load is not available here; tenon repl has it\n",
        "> (def (down n:num) (if (n < 1) 0 (1 + (down (n - 1))) n))\n",
        &format!("> (down {})\n<repl>:1:38: recursion deeper than {MAX_DEPTH} calls in down, the run's limit\n", MAX_DEPTH + 10),
        "> dbl\n12\n",
    ];
    assert_eq!(replies, want);
}

#[test]
fn a_session_feeds_each_item_once_and_goes_on_after_an_error() {
    let text = "(def (dbl n:num)\n  n * 2)\n\n# a note\n3 |> dbl\nnosuch\n4 |> (print \"x\")\n:t dbl\n(dbl";
    let run = tenon_web::session("(def @junction (apply step x) (step x))\n", text).unwrap();
    assert!(run.setup.iter().all(|i| i.reply == Reply::default()));
    let shown: Vec<(std::ops::Range<usize>, String, bool)> = run.items.iter().map(|i| (i.lines.clone(), i.reply.text(), i.finished)).collect();
    assert_eq!(
        shown,
        [
            (0..2, String::new(), true),
            (4..5, "6\n".to_string(), true),
            (5..6, "<repl>:1:1: unknown name nosuch\n".to_string(), true),
            (6..7, "x\n4\n".to_string(), true),
            (7..8, "num->num\n".to_string(), true),
            (8..9, String::new(), false),
        ]
    );
    assert_eq!(run.items[1].reply, Reply { printed: String::new(), notes: String::new(), value: "6\n".to_string() });
    assert_eq!(run.items[3].reply, Reply { printed: "x\n".to_string(), notes: String::new(), value: "4\n".to_string() });
}

