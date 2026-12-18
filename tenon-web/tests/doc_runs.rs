//! The examples of `docs/` run as the site runs them, and write what their comments say.
//!
//! **Blocks.** The info string of a fenced block says what it is:
//! - ```` ```tenon ````: examples run as a session of `tenon repl` (`tenon_web::session`): a new
//!   session reads the page's setup, then the block a line at a time, as typed; a parenthesis
//!   still open or a line ending in `|>` continues the item. An item that fails is rolled back and
//!   the next items still run.
//! - ```` ```tenon setup ````: definitions the examples after it use. Each block runs after all
//!   the setup blocks before it on its page, in order; a setup block is itself checked as a block
//!   run after the setup blocks before it.
//! - ```` ```tenon program ````: a whole program followed by a ```` ```text ```` block of what
//!   `tenon` writes for it (`docs/examples.md`); a program block whose first line is
//!   `# NAME.tn` is a file the programs after it in its section import. Not checked here:
//!   `tenon-std/tests/examples_doc.rs` and `tests/web.rs` check them.
//! - Any other info string (`text` for grammar, shell commands, other languages, fragments):
//!   shown only. A page that has a ```` ```tenon ```` or ```` ```tenon setup ```` block has no
//!   block without an info string.
//!
//! Blocks do not see each other, only the setup.
//!
//! **Comments.** An item is checked by the comment that ends its last line, if any (comments on
//! other lines explain). The words below are those of `NAME.md`; `NAME_cn.md` uses the Chinese
//! ones in brackets. "Boundary" means: the comment ends there, or goes on with `:`, `,` or `;`
//! (or `：`, `，`, `；`) and an explanation.
//! - `error: PATTERN` [`错误：`]: the item fails, and its error message (after its position,
//!   lines joined by a space) is PATTERN, where each `...` stands for any text. Nothing follows
//!   the pattern.
//! - `warning: PATTERN` [`警告：`]: the item writes a warning that PATTERN matches, as above.
//!   Nothing else of the item is checked.
//! - Any other comment, where the item writes something: the comment starts with what it writes,
//!   then a boundary (so a comment that only explains such an item is a mismatch):
//!   - a value only (or a command's output): the value, e.g. `# (4, 6)` or `# [2]: 0 has none`;
//!   - output of `print` and a value: `writes OUT, gives VALUE` [`写出 OUT，给出 VALUE`];
//!   - output of `print` only: `writes OUT` [`写出 OUT`].
//!
//!   Lines `print` writes are joined by `, then ` [`，再写出 `], lines of a value by `; `.
//!   A text value is written quoted, as the session writes it: `# "ab"`.
//! - Any other comment, where the item writes nothing: on a `def` of NAME, a comment that starts
//!   with `(NAME ` or `(NAME)` is NAME's signature as `:show` writes it after the block (without
//!   `@junction` and the like, and without the module `program.`), then a boundary, e.g.
//!   `# (twin n:num) (num, num)`; any other is an explanation, not checked.
//!
//! Warnings are not checked except by a `warning:` comment. An item without a comment must not
//! fail. `NAME_cn.md` has the same blocks of these two kinds as `NAME.md`, with the same code
//! (comments left out), and a comment on the same lines; its comments are checked the same way.
//!
//! A mismatch where the implementation looks wrong (not the document) goes into `KNOWN` with
//! its reason; the test fails when a known mismatch is gone. `DOC_RUNS=NAME` checks only the
//! pages whose file name contains NAME: `DOC_RUNS=tuples cargo test -p tenon-web --test doc_runs`.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use tenon_web::{Item, Repl, Reply};

/// Mismatches of the documents kept because the implementation looks wrong: the page (English
/// name), the code of the item's first line (comment left out, trimmed), and why.
const KNOWN: &[(&str, &str, &str)] = &[
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Session,
    Setup,
}

struct Block {
    kind: Kind,
    /// The line of the opening fence, counted from 1.
    at: usize,
    lines: Vec<String>,
}

struct Page {
    path: String,
    blocks: Vec<Block>,
}

struct Words {
    error: &'static str,
    warning: &'static str,
    writes: &'static str,
    gives: &'static str,
    then: &'static str,
}

const EN: Words = Words { error: "error:", warning: "warning:", writes: "writes ", gives: ", gives ", then: ", then " };
const CN: Words = Words { error: "错误：", warning: "警告：", writes: "写出 ", gives: "，给出 ", then: "，再写出 " };

fn page(root: &Path, path: &str, wrong: &mut Vec<String>) -> Page {
    let text = std::fs::read_to_string(root.join(path)).unwrap().replace("\r\n", "\n");
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut untagged = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let open = lines[i].trim_start();
        let Some(info) = open.strip_prefix("```") else {
            i += 1;
            continue;
        };
        let indent = lines[i].len() - open.len();
        let end = (i + 1..lines.len()).find(|&j| lines[j].trim_start() == "```").unwrap_or_else(|| panic!("{path}:{}: a block with no end", i + 1));
        let body = lines[i + 1..end].iter().map(|l| l.get(indent..).unwrap_or(l.trim_start()).to_string()).collect();
        match info.trim() {
            "tenon" => blocks.push(Block { kind: Kind::Session, at: i + 1, lines: body }),
            "tenon setup" => blocks.push(Block { kind: Kind::Setup, at: i + 1, lines: body }),
            "" => untagged.push(i + 1),
            _ => {}
        }
        i = end + 1;
    }
    if !blocks.is_empty() {
        wrong.extend(untagged.iter().map(|at| format!("{path}:{at}: a block without an info string (tenon, tenon setup, text, ...)")));
    }
    Page { path: path.to_string(), blocks }
}

/// The code of a line and its comment, if any.
fn split(line: &str) -> (&str, Option<&str>) {
    let (mut in_str, mut esc) = (false, false);
    for (i, c) in line.char_indices() {
        match c {
            _ if esc => esc = false,
            '\\' if in_str => esc = true,
            '"' => in_str = !in_str,
            '#' if !in_str => return (line[..i].trim_end(), Some(line[i + 1..].trim())),
            _ => {}
        }
    }
    (line.trim_end(), None)
}

/// Whether `text` is `pattern`, each `...` of which stands for any text.
fn matches(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split("...").collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if parts.len() == 1 {
        return text == first;
    }
    if !text.starts_with(first) || !text[first.len()..].ends_with(last) || text.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for p in &parts[1..parts.len() - 1] {
        match rest.find(p) {
            Some(at) => rest = &rest[at + p.len()..],
            None => return false,
        }
    }
    true
}

/// Whether `comment` starts with `expected`, then a boundary.
fn starts(comment: &str, expected: &str) -> bool {
    comment.strip_prefix(expected).is_some_and(|rest| rest.is_empty() || rest.starts_with([':', ',', ';', '：', '，', '；']))
}

/// The message of the error line `l` written `PATH:LINE:COL: MESSAGE`.
fn after_position(l: &str) -> Option<&str> {
    let mut parts = l.splitn(2, ": ");
    let (at, e) = (parts.next()?, parts.next()?);
    let mut parts = at.rsplitn(3, ':');
    let numbers = parts.next()?.parse::<u32>().is_ok() && parts.next()?.parse::<u32>().is_ok();
    numbers.then_some(e)
}

/// The warnings and errors of a reply, each without its `warning: ` or its position, its lines
/// joined by a space: a warning is one line, and the first line after the warnings starts the
/// error, which a line with a position starts too.
fn notes(r: &Reply) -> (Vec<String>, Vec<String>) {
    let (mut warnings, mut errors): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for l in r.notes.lines() {
        if let Some(w) = l.strip_prefix("warning: ") {
            warnings.push(w.to_string());
        } else if let Some(e) = after_position(l) {
            errors.push(e.to_string());
        } else {
            match errors.last_mut() {
                Some(t) => *t = format!("{t} {}", l.trim()),
                None => errors.push(l.to_string()),
            }
        }
    }
    (warnings, errors)
}

/// What the item writes, as a comment of `w` starts with it; empty where it writes nothing.
fn written(r: &Reply, w: &Words) -> String {
    let printed: Vec<&str> = r.printed.lines().collect();
    let value: Vec<&str> = r.value.lines().collect();
    match (printed.is_empty(), value.is_empty()) {
        (true, _) => value.join("; "),
        (false, true) => format!("{}{}", w.writes, printed.join(w.then)),
        (false, false) => format!("{}{}{}{}", w.writes, printed.join(w.then), w.gives, value.join("; ")),
    }
}

/// The name a `def` item defines.
fn defined(code: &str) -> Option<&str> {
    let rest = code.trim_start().strip_prefix("(def")?.trim_start();
    let rest = rest.split_whitespace().skip_while(|w| w.starts_with('@')).collect::<Vec<_>>().join(" ");
    let head = rest.strip_prefix('(')?;
    let end = head.find([' ', ')'])?;
    let start = code.find(&head[..end])?;
    Some(&code[start..start + end])
}

/// The signature of the function NAME of the program as `:show` writes it in the comment above
/// its definition, without its `@` words and the module `program.`: `(NAME ...) RESULT`.
fn signature(show: &str, name: &str) -> Option<String> {
    let own = |l: &str| l.replacen("(program.", "(", 1);
    let mut sigs = show.lines().filter_map(|l| l.strip_prefix("# ")).map(|l| own(l.trim_start_matches(|c: char| c != '(')));
    sigs.rfind(|l| l.starts_with(&format!("({name} ")) || l.starts_with(&format!("({name})")))
}

/// Why the item does not do what `comment` says, if it does not.
fn check(item: &Item, code: &str, comment: Option<&str>, w: &Words, sig: &mut dyn FnMut(&str) -> Option<String>) -> Option<String> {
    let r = &item.reply;
    if !item.finished {
        return Some("the block ends inside this item: a parenthesis is open or the line ends in |>".to_string());
    }
    let (warnings, errors) = notes(r);
    let actual = || match errors.first() {
        Some(e) => format!("error: {e}"),
        None if r.text().is_empty() => "nothing".to_string(),
        None => r.text().trim_end().replace('\n', " / "),
    };
    let Some(comment) = comment else {
        return errors.first().map(|e| format!("fails, with no comment that says so: error: {e}"));
    };
    if let Some(p) = comment.strip_prefix(w.error) {
        return match errors.first() {
            Some(e) if matches(p.trim(), e) => None,
            _ => Some(format!("expected {comment}\n  the session writes: {}", actual())),
        };
    }
    if let Some(e) = errors.first() {
        return Some(format!("fails: error: {e}"));
    }
    if let Some(p) = comment.strip_prefix(w.warning) {
        return match warnings.iter().any(|x| matches(p.trim(), x)) {
            true => None,
            false => Some(format!("expected a warning {}\n  the session writes: {}", p.trim(), actual())),
        };
    }
    let expected = written(r, w);
    if !expected.is_empty() {
        return match starts(comment, &expected) {
            true => None,
            false => Some(format!("the comment does not start with what the item writes, then `:`, `,` or `;`\n  comment: {comment}\n  writes:  {expected}")),
        };
    }
    let name = defined(code)?;
    if !(comment.starts_with(&format!("({name} ")) || comment.starts_with(&format!("({name})"))) {
        return None;
    }
    match sig(name) {
        Some(s) if starts(comment, &s) => None,
        s => Some(format!("the signature is {}\n  comment: {comment}", s.unwrap_or_else(|| "not found".to_string()))),
    }
}

/// The mismatches of the blocks of a page, as `(first line of the item's code, report)`.
fn run_page(p: &Page, w: &Words, wrong: &mut Vec<(String, String)>) {
    let mut setup = String::new();
    for b in &p.blocks {
        let text: String = b.lines.iter().map(|l| format!("{l}\n")).collect();
        let mut repl = Repl::new().unwrap();
        let before = repl.items(&setup);
        let items = repl.items(&text);
        let mut sig = |name: &str| signature(&repl.answer(":show").value, name);
        for item in &before {
            if let Some(e) = notes(&item.reply).1.first() {
                wrong.push((String::new(), format!("{}:{}: the setup before this block fails: error: {e}", p.path, b.at)));
            }
        }
        for item in &items {
            let code: Vec<&str> = b.lines[item.lines.clone()].iter().map(|l| split(l).0).collect();
            let (_, comment) = split(&b.lines[item.lines.end - 1]);
            if let Some(why) = check(item, &code.join("\n"), comment, w, &mut sig) {
                let first = code[0].trim().to_string();
                wrong.push((first.clone(), format!("{}:{}: {first}\n  {why}", p.path, b.at + item.lines.end)));
            }
        }
        if b.kind == Kind::Setup {
            setup += &text;
        }
    }
}

/// Why the two pages do not have the same blocks, if they do not.
fn same_blocks(en: &Page, cn: &Page) -> Option<String> {
    if en.blocks.len() != cn.blocks.len() {
        return Some(format!("{} has {} tenon blocks and {} has {}", en.path, en.blocks.len(), cn.path, cn.blocks.len()));
    }
    for (a, b) in en.blocks.iter().zip(&cn.blocks) {
        let shape = |b: &Block| -> Vec<(String, bool)> { b.lines.iter().map(|l| split(l)).map(|(c, m)| (c.to_string(), m.is_some())).collect() };
        if a.kind != b.kind || shape(a) != shape(b) {
            return Some(format!("{}:{} and {}:{} differ in kind, code or the lines with comments", en.path, a.at, cn.path, b.at));
        }
    }
    None
}

#[test]
fn the_examples_of_the_documents_write_what_their_comments_say() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let only = std::env::var("DOC_RUNS").unwrap_or_default();
    let mut names: Vec<String> = std::fs::read_dir(root.join("docs"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".md") && !n.ends_with("_cn.md") && n.contains(only.as_str()))
        .collect();
    names.sort();
    let mut wrong = Vec::new();
    let mut found = vec![false; KNOWN.len()];
    let mut blocks = 0;
    for name in names {
        let cn_name = name.replace(".md", "_cn.md");
        let en = page(&root, &format!("docs/{name}"), &mut wrong);
        let cn = page(&root, &format!("docs/{cn_name}"), &mut wrong);
        blocks += en.blocks.len();
        wrong.extend(same_blocks(&en, &cn));
        for (p, w) in [(&en, &EN), (&cn, &CN)] {
            let mut mismatches = Vec::new();
            run_page(p, w, &mut mismatches);
            for (code, report) in mismatches {
                match KNOWN.iter().position(|(n, c, _)| *n == name && *c == code) {
                    Some(k) => found[k] = true,
                    None => wrong.push(report),
                }
            }
        }
    }
    for ((n, c, why), f) in KNOWN.iter().zip(&found) {
        if !f && (only.is_empty() || n.contains(only.as_str())) {
            wrong.push(format!("docs/{n}: `{c}` is listed as a known mismatch ({why}) but matches now: take it out of KNOWN"));
        }
    }
    assert!(blocks > 0 || !only.is_empty(), "no ```tenon blocks in docs/");
    assert!(wrong.is_empty(), "{} mismatches:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_comment_is_checked_by_its_result_part() {
    assert!(matches("add takes ...; here it gets a num: ...", "add takes (k:num, n:num); here it gets a num: (add k:num n:num) num"));
    assert!(!matches("add takes ...; here it gets a text", "add takes n:num; here it gets a num"));
    assert!(matches("a...b...c", "abc") && !matches("a...a", "a"));
    assert!(starts("[2, 3]: each element", "[2, 3]") && starts("6", "6") && starts("6，同上", "6"));
    assert!(!starts("61", "6") && !starts("6 elements", "6"));
    let r = |printed: &str, value: &str| Reply { printed: printed.to_string(), notes: String::new(), value: value.to_string() };
    assert_eq!(written(&r("x\n", "(9, 8)\n"), &EN), "writes x, gives (9, 8)");
    assert_eq!(written(&r("a\nb\n", ""), &CN), "写出 a，再写出 b");
    assert_eq!(defined("(def @inline (twin n) (n, n + 1))"), Some("twin"));
    assert_eq!(defined("(def (f) 1)"), Some("f"));
    let show = "# @junction (apply step:a->b x:a) b\n(def @junction (apply step x) (step x))\n# @convert (program.one x:a) [a]\n# (one2 x:a) [a]\n";
    assert_eq!(signature(show, "apply").as_deref(), Some("(apply step:a->b x:a) b"));
    assert_eq!(signature(show, "one").as_deref(), Some("(one x:a) [a]"));
    let item = |notes: &str, value: &str| Item { lines: 0..1, reply: Reply { printed: String::new(), notes: notes.to_string(), value: value.to_string() }, finished: true };
    let mut none = |_: &str| None;
    let failed = item("<repl>:1:2: add takes n:num; here it gets a text: (add k:num n:num) num\n", "");
    assert_eq!(check(&failed, "x", Some("error: add takes n:num; here it gets a text: ..."), &EN, &mut none), None);
    assert_eq!(check(&failed, "x", Some("错误：add takes n:num; ..."), &CN, &mut none), None);
    assert!(check(&failed, "x", Some("error: add takes n:num; here it gets a num: ..."), &EN, &mut none).is_some());
    assert!(check(&failed, "x", None, &EN, &mut none).is_some());
    assert!(check(&failed, "x", Some("3"), &EN, &mut none).is_some());
    let three = item("warning: 5 is dropped\n", "3\n");
    assert_eq!(check(&three, "x", Some("3: everything is written"), &EN, &mut none), None);
    assert_eq!(check(&three, "x", Some("warning: 5 is ..."), &EN, &mut none), None);
    assert!(check(&three, "x", Some("error: ..."), &EN, &mut none).is_some());
    assert!(check(&three, "x", Some("4"), &EN, &mut none).is_some());
    let unplaced = item("warning: 5 is dropped\nunknown name nosuch\n", "");
    assert_eq!(check(&unplaced, "x", Some("error: unknown name nosuch"), &EN, &mut none), None, "an error without a position after a warning");
    let def = item("", "");
    let mut sig = |n: &str| (n == "twin").then(|| "(twin n:num) (num, num)".to_string());
    assert_eq!(check(&def, "(def (twin n) (n, n + 1))", Some("(twin n:num) (num, num)"), &EN, &mut sig), None);
    assert!(check(&def, "(def (twin n) (n, n + 1))", Some("(twin n:a) (a, num)"), &EN, &mut sig).is_some());
    assert_eq!(check(&def, "(def (twin n) (n, n + 1))", Some("a function of one parameter"), &EN, &mut sig), None);
}
