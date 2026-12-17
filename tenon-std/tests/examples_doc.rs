//! The programs of `docs/examples.md` run with `tenon` and write what the block after each says;
//! `docs/examples_cn.md` has the same programs and outputs. `UPDATE_GOLDEN=1` rewrites the outputs.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

const FENCE: &str = "```";

/// A program block of a document: the files it imports, its text, and the output block after it.
struct Example {
    title: String,
    files: Vec<(String, String)>,
    program: String,
    /// The line range of the output block's contents.
    output: std::ops::Range<usize>,
}

/// The name of a file block, whose first line is `# NAME.tn`.
fn file_name(code: &str) -> Option<&str> {
    let name = code.lines().next()?.strip_prefix("# ")?;
    let stem = name.strip_suffix(".tn")?;
    (!stem.is_empty() && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(name)
}

fn examples(path: &str, lines: &[&str]) -> Vec<Example> {
    let block = |from: usize| -> (String, usize) {
        let end = (from..lines.len()).find(|&i| lines[i] == FENCE).unwrap_or_else(|| panic!("{path}:{from}: a block with no end"));
        (lines[from..end].iter().map(|l| format!("{l}\n")).collect(), end)
    };
    let mut found = Vec::new();
    let (mut title, mut files) = (String::new(), Vec::new());
    let mut i = 0;
    while i < lines.len() {
        if let Some(t) = lines[i].strip_prefix("## ") {
            title = t.to_string();
            files.clear();
        }
        if lines[i] != "```tenon program" {
            i += 1;
            continue;
        }
        let (code, end) = block(i + 1);
        let next = (end + 1..lines.len()).find(|&j| !lines[j].trim().is_empty());
        let has_output = next.is_some_and(|j| lines[j] == "```text");
        match file_name(&code) {
            Some(name) => {
                assert!(!has_output, "{path}: {title}: the file {name} has an output block");
                files.push((name.to_string(), code));
                i = end + 1;
            }
            None => {
                assert!(has_output, "{path}: {title}: a program with no ```text block after it");
                let start = next.unwrap() + 1;
                let (_, close) = block(start);
                found.push(Example { title: title.clone(), files: std::mem::take(&mut files), program: code, output: start..close });
                i = close + 1;
            }
        }
    }
    found
}

/// What `tenon` writes for the program in a directory of its own: stderr, then stdout.
fn run(dir: &Path, n: usize, e: &Example) -> Result<String, String> {
    let dir = dir.join(n.to_string());
    std::fs::create_dir_all(&dir).unwrap();
    for (name, code) in &e.files {
        std::fs::write(dir.join(name), code).unwrap();
    }
    std::fs::write(dir.join("main.tn"), &e.program).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_tenon")).arg("main.tn").current_dir(&dir).output().unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap().replace("\r\n", "\n");
    let written = text(out.stderr) + &text(out.stdout);
    match out.status.success() && !written.lines().any(|l| l.starts_with("warning: ")) {
        true => Ok(written),
        false => Err(written),
    }
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap().replace("\r\n", "\n")
}

fn output_of(lines: &[&str], e: &Example) -> String {
    lines[e.output.clone()].iter().map(|l| format!("{l}\n")).collect()
}

/// `text` with the output block of each example replaced by the one given.
fn rewrite(text: &str, found: &[Example], outputs: &[String]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::new();
    let mut at = 0;
    for (e, o) in found.iter().zip(outputs) {
        lines[at..e.output.start].iter().for_each(|l| out.push_str(&format!("{l}\n")));
        out.push_str(o);
        at = e.output.end;
    }
    lines[at..].iter().for_each(|l| out.push_str(&format!("{l}\n")));
    out
}

#[test]
fn every_example_writes_what_the_document_says() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let (en_path, cn_path) = ("docs/examples.md", "docs/examples_cn.md");
    let (en, cn) = (read(&root, en_path), read(&root, cn_path));
    let (en_lines, cn_lines): (Vec<&str>, Vec<&str>) = (en.lines().collect(), cn.lines().collect());
    let (en_found, cn_found) = (examples(en_path, &en_lines), examples(cn_path, &cn_lines));
    assert!(!en_found.is_empty(), "{en_path} has no examples");

    let dir = std::env::temp_dir().join(format!("tenon-examples-doc-{}", std::process::id()));
    let mut wrong = Vec::new();
    let mut outputs = Vec::new();
    for (n, e) in en_found.iter().enumerate() {
        let written = run(&dir, n, e).unwrap_or_else(|w| {
            wrong.push(format!("{}: does not run cleanly; tenon writes:\n{w}", e.title));
            w
        });
        if written != output_of(&en_lines, e) {
            wrong.push(format!("{}: tenon writes\n{written}where the document says\n{}", e.title, output_of(&en_lines, e)));
        }
        outputs.push(written);
    }
    let _ = std::fs::remove_dir_all(&dir);

    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    if update {
        std::fs::write(root.join(en_path), rewrite(&en, &en_found, &outputs)).unwrap();
        wrong.retain(|w| w.contains("does not run cleanly"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    let differ = en_found.iter().zip(&cn_found).find(|(a, b)| a.files != b.files || a.program != b.program);
    assert!(differ.is_none() && en_found.len() == cn_found.len(), "{cn_path} does not have the programs of {en_path}: {}", match differ {
        Some((a, b)) => format!("{} and {} differ", a.title, b.title),
        None => format!("{} programs and {}", en_found.len(), cn_found.len()),
    });
    if update {
        std::fs::write(root.join(cn_path), rewrite(&cn, &cn_found, &outputs)).unwrap();
        return;
    }
    for (a, b) in en_found.iter().zip(&cn_found) {
        assert_eq!(output_of(&en_lines, a), output_of(&cn_lines, b), "{cn_path}: {}: the output is not that of {en_path}", b.title);
    }
}
