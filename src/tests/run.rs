use crate::interp::run::*;
use crate::parse::source::Program;
use crate::Compiled;

fn passes(source: &str) -> Compiled {
    let mut p = Program::new();
    p.read(source.to_string()).unwrap();
    p.finish().unwrap().0
}

/// The program read with its files counted from `dir`; an error as `report` writes it.
fn read_in(dir: &std::path::Path, source: &str) -> Result<Compiled, String> {
    let mut p = Program::in_dir(dir);
    p.read(source.to_string()).map_err(|e| e.report())?;
    p.finish().map(|c| c.0).map_err(|e| e.report())
}

#[test]
fn imports() {
    super::install();
    let dir = std::env::temp_dir().join(format!("tenon-imports-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("a.tn"), "(import sub.b)\nimported_a = imported_b + 1\n").unwrap();
    std::fs::write(dir.join("sub/b.tn"), "imported_b = 1\n").unwrap();
    std::fs::write(dir.join("sub/c.tn"), "(import sub.d)\n").unwrap();
    std::fs::write(dir.join("sub/d.tn"), "(import sub.c)\n").unwrap();
    let p = read_in(&dir, "(import a)\n(import a)").unwrap();
    assert_eq!(p.program.len(), 2, "a file imported once per program, its imports counted from the program's directory");
    let other_case = read_in(&dir, "(import Sub.b)").err().unwrap();
    assert_eq!(other_case, "<source>:1:9: import Sub.b: no source is registered as Sub.b, and there is no file Sub/b.tn", "on a file system that ignores case too");
    let e = read_in(&dir, "(import sub.c)").err().unwrap();
    let named = |f: &str| dir.join("sub").join(f).display().to_string().replace('\\', "/");
    let (c, d) = (named("c.tn"), named("d.tn"));
    assert_eq!(e, format!("{d}:1:9: import cycle: {c} -> {d} -> {c}"), "the files on the cycle as positions name them, at the import that closes it");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_error_is_at_the_position_of_what_it_is_about() {
    super::install();
    let mut p = Program::new();
    let text = crate::Text::from("x = 1\n(print \"数字\" nosuch)\n".to_string()).named("p.tn");
    let e = p.read(text).unwrap_err();
    let at = e.position().expect("a position");
    assert_eq!((at.path(), at.line(), at.column()), ("p.tn", 2, 13), "the column counts characters");
    assert_eq!(e.report(), "p.tn:2:13: unknown name nosuch");
    assert_eq!(e.to_string(), "unknown name nosuch", "Display writes the message alone");
    let e = crate::Error::new("no");
    assert_eq!((e.position(), e.report()), (None, "no".to_string()));
    let e = e.at(crate::Position::new("q.tn", 3, 4));
    assert_eq!(e.report(), "q.tn:3:4: no");
    let mut p = Program::new();
    assert_eq!(p.read("nosuch".to_string()).unwrap_err().report(), "<source>:1:1: unknown name nosuch", "a text without a name");
}

/// A file two paths give is one module: the second name is an error.
#[cfg(unix)]
#[test]
fn a_file_is_one_module() {
    super::install();
    let dir = std::env::temp_dir().join(format!("tenon-import-link-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub/b.tn"), "b = 1\n").unwrap();
    std::os::unix::fs::symlink(dir.join("sub/b.tn"), dir.join("link.tn")).unwrap();
    assert!(read_in(&dir, "(import link)").is_ok());
    let e = read_in(&dir, "(import sub.b)\n(import link)").err().unwrap();
    assert_eq!(e, "<source>:2:9: module link is read from sub/b.tn, which is module sub.b");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A registered source and a file of one module name, or the program's, are an error.
#[test]
fn a_file_may_not_take_the_name_of_a_registered_source_or_the_program() {
    super::install();
    let dir = std::env::temp_dir().join(format!("tenon-import-clash-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("std")).unwrap();
    for f in ["std/f64.tn", "std/list.tn", "program.tn"] {
        std::fs::write(dir.join(f), "x = 1\n").unwrap();
    }
    let cases = [
        ("(import std.f64)", "<source>:1:9: import std.f64: the source registered as std.f64 and the file std/f64.tn are both module std.f64"),
        ("(import std.list)", "<source>:1:9: import std.list: the source registered as std.list and the file std/list.tn are both module std.list"),
        ("(import program)", "<source>:1:9: module program is read from the program and from program.tn"),
    ];
    for (source, e) in cases {
        assert_eq!(read_in(&dir, source).err().as_deref(), Some(e), "{source}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file may be named as a registered module ends: `text.tn` is `text`, and std's is `std.text`.
#[test]
fn a_file_may_be_named_as_a_registered_module_ends() {
    super::install();
    let dir = std::env::temp_dir().join(format!("tenon-import-ends-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("text.tn"), "unit = 5\n(def (trim s:text) s + \".\")\n(def (size n:num) n)\n").unwrap();
    std::fs::write(dir.join("uses.tn"), "(import @qualified std.text)\n(def (cut s:text) (text.trim s))\n").unwrap();
    let run = |source: &str| {
        let mut p = crate::Program::in_dir(&dir);
        let (c, _) = p.read(source.to_string()).and_then(|()| p.finish()).map_err(|e| e.message().to_string())?;
        execute(&c, &Options::default()).map(|r| r.written.unwrap_or_default()).map_err(|e| e.message().to_string())
    };
    let both = "(import @qualified text)\n(import @qualified std.text)\n";
    let cases = [
        ("(import @qualified std.text)", "(text.trim \" a \")", Ok("a")),
        ("(import @qualified text)", "(text.trim \" a \")", Ok(" a .")),
        (both, "(text.trim \" a \")", Ok(" a .")),
        (both, "(std.text.trim \" a \")", Ok("a")),
        (both, "(text.upper \"a\")", Ok("A")),
        (both, "text.unit", Ok("5")),
        ("(import text)\n(import std.text)", "(trim \" a \")", Err("trim is text.trim (s:text) text or std.text.trim (s:text) text here, and the types do not tell which: write one of them")),
        ("(import @qualified text)\n(import @qualified uses)", "(uses.cut \" a \")", Ok("a")),
        ("(import @qualified uses)", "(text.unit)", Err("no module text; this program does not import std.text: (import std.text)")),
        ("(import nums)", "1", Err("import nums: no source is registered as nums, and there is no file nums.tn")),
        ("(import f64)", "1", Err("import f64: no source is registered as f64, and there is no file f64.tn; an import writes the whole name of a module: (import std.f64)")),
        ("(import list)", "1", Err("import list: no source is registered as list, and there is no file list.tn; every program opens std.list")),
    ];
    let got: Vec<_> = cases.iter().map(|(imports, e, _)| run(&format!("{imports}\n{e}"))).collect();
    std::fs::remove_dir_all(&dir).unwrap();
    for ((imports, e, want), got) in cases.iter().zip(&got) {
        assert_eq!(got.as_ref().map(String::as_str).map_err(String::as_str), *want, "{imports}\n{e}");
    }
}

#[test]
fn the_run_sets_the_recursion_limit() {
    super::install();
    let p = passes("(def (down n:num) (if n ((down (n - 1)) + 1) 0 n))\n(down 50)");
    let deep = |max_depth| execute(&p, &Options { max_depth, ..Options::default() }).map(|r| r.written);
    assert_eq!(deep(DEFAULT_MAX_DEPTH), Ok(Some("50".into())));
    let deeper = deep(20).err();
    let msg = "recursion deeper than 20 calls in down, the run's limit";
    assert_eq!(deeper.as_ref().map(|e| e.message()), Some(msg));
}

#[test]
fn what_is_written_nests_to_any_depth() {
    super::install();
    let nest = |open: &str, x: &str, close: &str, n: usize| format!("{}{x}{}", open.repeat(n), close.repeat(n));
    let gives = |source: String| execute(&passes(&source), &Options::default()).unwrap().written.unwrap();
    assert_eq!(gives(nest("(", "1", ")", 5000)), "1");
    assert_eq!(gives(format!("(def (f x) x)\n{}", nest("(f ", "1", ")", 5000))), "1");
    let tuple = nest("(", "1", ", 1)", 5000);
    assert_eq!(gives(format!("(def (f x) {})\n(f 1)", nest("(", "x", ", 1)", 5000))), tuple);
    assert_eq!(gives(tuple.clone()), tuple);
    // Each sum holds its argument in its tag too.
    gives(format!("(def (f x) {})\n(f 1)", nest("(opt.some ", "x", ")", 200)));
    assert_eq!(gives(nest("(list.one ", "1", ")", 10000)), nest("[", "1", "]", 10000));
    let taken: String = (1..3000).map(|k| format!("(a{k}, b{k}) = a{}\n", k - 1)).collect();
    assert_eq!(gives(format!("(def (f x) {})\na0 = (f 1) |> id\n{taken}a2999", nest("(", "x", ", 1)", 3000))), "(1, 1)");
    let parts: String = (0..2000).map(|k| format!("(_, a{}) = a{k} |> ", k + 1)).collect();
    assert_eq!(gives(format!("(def (f x) a0 = {} |> {parts}a2000)\n(f 1)", nest("((list.one 1), ", "x", ")", 2000))), "1");
    let maps = format!("(def @junction (apply step x) (step x))\n(def @junction (map step l) (list.map step l))\n(def (inc x:num) x + 1)\n{} |> {}", nest("(list.one ", "1", ")", 4000), nest("(list.map ", "inc", ")", 4000));
    assert_eq!(gives(maps), nest("[", "2", "]", 4000));
    let calls = |n: usize| (1..n).map(|k| format!("(def (g{k}x x) (g{}x x))\n", k - 1)).collect::<String>();
    assert_eq!(gives(format!("(def (g0x x:num) x)\n{}1", calls(5000))), "1");
    let chain = "(type @derive show chain <end | link: (head: num, rest: chain)>)\n(def (grow n:num c:chain) (if n (grow (n - 1) (link (.rest = c, .head = 1))) c c))";
    assert_eq!(gives(format!("{chain}\n(grow 5000 end)")), nest("(link (.head = 1, .rest = ", "end", "))", 5000));
    let list2 = "(type (list2 a) <nil | cons: (a, (list2 a))>)";
    assert_eq!(gives(format!("{list2}\n(def (f x) (case {} 1 _ 0 x))\n(f nil)", nest("(cons (_, ", "nil", "))", 5000))), "0");
    let names = nest("(", "a:num, b)", ", _)", 2000).replacen(", _)", "", 1);
    assert_eq!(gives(format!("(def (f t) {names} = t |> a + b)\n(f {})", nest("(", "1, 2)", ", 3)", 2000).replacen(", 3)", "", 1))), "3");
}

#[test]
#[ignore = "performance"]
fn nesting_is_read_and_checked_in_time_linear_in_its_depth() {
    super::install();
    // Each takes seconds in a debug build; read or checked again at each level, minutes.
    let n = 20000;
    let nest = |open: &str, x: &str, close: &str| format!("{}{x}{}", open.repeat(n), close.repeat(n));
    let names = |x: &str, rest: &str| nest("(", x, rest).replacen(rest, "", 1);
    let sources = [
        format!("x = {}\nx", nest("(", "7", ")")),
        format!("(def (f t) {} = t |> a + b)\n(f {})", names("a, b)", ", _)"), names("1, 2)", ", 3)")),
        format!("(def (f t) {} = t |> a + b)\n(f {})", names("a:num, b)", ", _)"), names("1, 2)", ", 3)")),
        format!("(def (f x) (case {} v _ 0 x))\n1", nest("(some ", "v", ")")),
        format!("x = {}\nx", nest("[", "1", "]")),
        format!("(def (f n:num) n + 1)\nx = {}\nx", nest("[(1, ", "(f 1)", ")]")),
        format!("(def (g l:{}) l)\n(g {})", nest("[", "num", "]"), nest("[", "1", "]")),
    ];
    for source in sources {
        let start = std::time::Instant::now();
        passes(&source);
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "{:?} to read and check {}...", start.elapsed(), &source[..60]);
    }
}

/// Traits `t0`, `t1`, ... with implementations for a number and for `TYPE`, `PATTERN` of which gives an `x` in it;
/// each of the latter needs every one of the traits of the type of `x`.
fn needing_each_other(traits: usize, ty: &str, pattern: &str) -> String {
    let all = (0..traits).map(|k| format!("(m{k} x)")).collect::<Vec<_>>().join(" || ");
    let traits_of = (0..traits).map(|k| format!("(trait (t{k} a) (m{k} x:a) num)\n"));
    let impls = (0..traits).map(|k| format!("(impl (t{k} num) (def (m{k} x) x))\n(impl (t{k} {ty}) (def (m{k} b) (case {pattern} {all} b)))\n"));
    traits_of.chain(impls).collect()
}

#[test]
fn what_a_type_needs_is_found_once_for_each_trait_and_type() {
    super::install();
    let boxed = "(type (box a) <box: a>)\n";
    let core = format!(
        "{boxed}(impl (ord (box a)) (def (< p q) (case ((box x), (box y)) (x < y) * (x == y) (p, q))) (def (<= p q) (case ((box x), (box y)) (x <= y) * (x == y) (p, q))))\n\
         (impl (eq (box a)) (def (== p q) (case ((box x), (box y)) (x < y) * (x == y) (p, q))))\nno = 0\n"
    );
    let nest = |open: &str, of: &str, close: &str, n: usize| format!("{}{of}{}", open.repeat(n), close.repeat(n));
    let a_box = |n| nest("(box ", "1", ")", n);
    type Source<'a> = Box<dyn Fn(usize) -> String + 'a>;
    let with = |traits: usize, code: fn(String) -> String| -> Source<'_> {
        let defined = format!("{boxed}{}", needing_each_other(traits, "(box a)", "(box x)"));
        Box::new(move |n| format!("{defined}{}", code(a_box(n))))
    };
    let pairs = format!("(type (pair a b) <pair: (a, b)>)\n{}", needing_each_other(2, "(pair a b)", "(pair (x, y))").replace("|| (m1 x)", "|| (m1 y)"));
    let tree = format!("(type (tree a) <leaf | node: ((tree a), a)>)\n{}", needing_each_other(2, "(tree a)", "(node (l, x))").replace(" b)))", " leaf 0 b)))"));
    let twice = |n: usize| (1..=n).map(|k| format!("(def (g{k} x) (g{} (pair (x, x))))\n", k - 1)).collect::<String>();
    let sources: Vec<(&str, Source<'_>, Result<&str, &str>)> = vec![
        ("two traits", with(2, |b| format!("(m0 {b})")), Ok("1")),
        ("three traits", with(3, |b| format!("(m0 {b})")), Ok("1")),
        ("four traits", with(4, |b| format!("(m0 {b})")), Ok("1")),
        ("a constraint", with(2, |b| format!("(def (f x) (m0 x) || (m1 x))\n(f {b})")), Ok("1")),
        ("a body", with(2, |b| format!("(def (f x) (m0 {}))\n(f 1)", b.replace('1', "x"))), Ok("1")),
        ("a macro", with(2, |b| format!("(def @inline (f x) (m0 {}))\n(f 1)", b.replace('1', "x"))), Ok("1")),
        ("none", with(2, |b| format!("(m0 {})", b.replace('1', "\"a\""))), Err("m0: text has no t0: write (impl (t0 text) ...)")),
        ("none last", with(2, |b| format!("(trait (u a) (needs_u x:a) num)\n(type (two a b) <two: (a, b)>)\n(impl (u (two a b)) (def (needs_u t) (case (two (x, y)) (m0 x) || (needs_u y) t)))\n(needs_u (two ({b}, 1)))")), Err("needs_u: num has no u: write (impl (u num) ...)")),
        ("one part twice", Box::new(move |n| format!("{pairs}(def (g0 x) (m0 x))\n{}(g{n} 1)", twice(n))), Ok("1")),
        ("a recursive type", Box::new(move |n| format!("{tree}(m0 {})", nest("(node (leaf, ", "1", "))", n))), Ok("1")),
        ("eq and ord", Box::new(|n| format!("{core}(no && ({0} < {0}))", a_box(n))), Ok("0")),
        ("a tuple in each", Box::new(|n| format!("{core}(def (f x) (no && (x < x)))\n(f {})", nest("(box (2, ", "1", "))", n))), Ok("0")),
        ("a function of the host", Box::new(|n| format!("{core}(length (distinct [{0}, {0}]))", a_box(n))), Ok("2")),
        ("derived", Box::new(|n| format!("{core}(type @derive ord @derive eq (w a) <w: {}>)\nx = (w {})\n(no && (x < x))", a_box(n).replace('1', "a"), a_box(n))), Ok("0")),
    ];
    for (name, source, gives) in sources {
        let steps = |n: usize| {
            let before = crate::types::traits::WALKED.get();
            let mut p = Program::new();
            let r = p.read(source(n)).and_then(|_| p.finish()).and_then(|(p, _)| execute(&p, &Options::default()));
            match (r, gives) {
                (Ok(ran), Ok(v)) => assert_eq!(ran.written.as_deref(), Some(v), "{name}"),
                (Err(e), Err(m)) => assert_eq!(e.message(), m, "{name}"),
                (Ok(_), Err(m)) => panic!("{name}: runs, without the error {m}"),
                (Err(e), Ok(_)) => panic!("{name}: {e}"),
            }
            crate::types::traits::WALKED.get() - before
        };
        // What is made once for the process is made by the first.
        let [_, a, b, c] = [4, 6, 10, 14].map(steps);
        assert_eq!(c - b, b - a, "{name}: {a}, {b} and {c} steps for types nested 6, 10 and 14 deep");
    }
}

#[test]
#[ignore = "performance"]
fn nested_cases_run_in_time_linear_in_their_depth() {
    super::install();
    // Each takes seconds in a debug build; with each arm's body looked through again, minutes.
    let n = 30000;
    let in_rest: String = (0..n).map(|k| format!("(case (some (some v)) (v + {k}) _ ")).collect();
    let in_first: String = (0..n).map(|k| format!("(case (some (some v{k})) ")).collect();
    let after_first: String = (0..n).rev().map(|k| format!(" _ {k} x)")).collect();
    let sources = [
        (format!("(def (f x:num??) {in_rest}0{})\n(f none)", " x)".repeat(n)), "0"),
        (format!("(def (f x:num??) {in_first}v{}{after_first})\n(f (some (some 5)))", n - 1), "5"),
    ];
    for (source, gives) in sources {
        let start = std::time::Instant::now();
        assert_eq!(execute(&passes(&source), &Options::default()).unwrap().written.unwrap(), gives);
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "{:?} to run {}...", start.elapsed(), &source[..60]);
    }
}

#[test]
fn positions_count_lines_and_characters() {
    let line = "a数b\u{1F600}c ".repeat(20000);
    let source = format!("x\n\n数 y\n{line}\n");
    let text = crate::Text::from(source.clone());
    let at = |k: usize| text.position(k).map(|p| (p.line(), p.column()));
    for k in (0..=source.len()).filter(|k| *k < 40 || source.len() - k < 40) {
        let before = &source.as_bytes()[..k];
        let start = before.iter().rposition(|b| *b == b'\n').map_or(0, |k| k + 1);
        let line = 1 + before.iter().filter(|b| **b == b'\n').count();
        let column = 1 + String::from_utf8_lossy(&before[start..]).chars().count();
        assert_eq!(at(k), Some((line as u32, column as u32)), "at byte {k}");
    }
    assert_eq!(at(source.len() - 1), Some((4, 120001)));
}

#[test]
#[ignore = "performance"]
fn positions_are_found_in_time_linear_in_the_text() {
    let source = format!("x\n{}\n", "a数b\u{1F600}c ".repeat(20000));
    let text = crate::Text::from(source.clone());
    // Each counted from the start of the text, minutes.
    let start = std::time::Instant::now();
    let all: Vec<_> = (0..source.len()).map(|k| text.position(k)).collect();
    assert!(start.elapsed() < std::time::Duration::from_secs(10), "{:?} for {} positions", start.elapsed(), all.len());
}

#[test]
fn making_code_looks_at_each_part_a_bounded_number_of_times() {
    super::install();
    let looked = |source: String| {
        let p = passes(&source);
        let before = crate::interp::exec::LOOKED_AT.with(std::cell::Cell::get);
        execute(&p, &Options::default()).unwrap();
        crate::interp::exec::LOOKED_AT.with(std::cell::Cell::get) - before
    };
    let ands = |n: usize| format!("x = 1\n{}x{}", "(x && ".repeat(n), ")".repeat(n));
    let swaps = |n: usize| {
        let steps: String = (1..n).map(|k| format!("(a{k}, b{k}) = (sw a{} b{})\n", k - 1, k - 1)).collect();
        format!("(def (sw a b) (b, a))\na0 = 1\nb0 = 2\n{steps}a{}", n - 1)
    };
    for (name, shape) in [("nested steps", &ands as &dyn Fn(usize) -> String), ("tuples taken apart", &swaps)] {
        let (one, two) = (looked(shape(1000)), looked(shape(2000)));
        assert!(one > 0 && two * 10 <= one * 22, "{name}: {one} then {two}");
    }
}

#[test]
fn closures_look_up_each_capture_once() {
    super::install();
    let looked = |source: String| {
        let p = passes(&source);
        let before = crate::ir::CAPTURES_LOOKED.with(std::cell::Cell::get);
        crate::ir::compile(&p).unwrap();
        crate::ir::CAPTURES_LOOKED.with(std::cell::Cell::get) - before
    };
    let each = |n: usize, f: &dyn Fn(usize) -> String, sep: &str| (0..n).map(f).collect::<Vec<_>>().join(sep);
    let head = "(def @junction (apply step x) (step x))\n";
    let params = |n: usize| each(n, &|k| format!("p{k}:num"), " ");
    let call = |n: usize| format!("(f {})", each(n, &|_| "1".into(), " "));
    let wide = |n: usize| format!("{head}(def (f {}) h:num->num = (x:num = id |> x + {}) |> (h 1))\n{}", params(n), each(n, &|k| format!("p{k}"), " + "), call(n));
    let nested = |n: usize| {
        let open = each(n, &|k| format!("h{k}:num->num = (x{k}:num = id |> "), "");
        let close = each(n, &|k| if k + 1 < n { format!(") |> (h{} x{})", n - 1 - k, n - 2 - k) } else { ") |> (h0 1)".into() }, "");
        format!("{head}(def (f {}) {open}x{} + {}{close})\n{}", params(n), n - 1, each(n, &|k| format!("p{k}"), " + "), call(n))
    };
    // Nested function values each copy every parameter: the captures grow with the square.
    for (name, shape, n, most) in [("one function value", &wide as &dyn Fn(usize) -> String, 1000, 22), ("nested function values", &nested, 100, 44)] {
        let (one, two) = (looked(shape(n)), looked(shape(2 * n)));
        assert!(one > 0 && two * 10 <= one * most, "{name}: {one} then {two}");
    }
}

#[test]
fn an_error_in_an_argument_read_as_written_is_said_after_a_bounded_number_of_solves() {
    super::install();
    let looked = |source: String| {
        let before = crate::sema::solve::LOOKED.with(std::cell::Cell::get);
        let mut p = Program::new();
        let e = p.read(source).err().map(|e| e.to_string()).or_else(|| p.finish().err().map(|e| e.to_string()));
        (e.unwrap_or_default(), crate::sema::solve::LOOKED.with(std::cell::Cell::get) - before)
    };
    let head = "(def @junction (apply step x) (step x))\n(def (inc n:num) n + 1)\n(def (tk2 g:(num->num)->(num->num)) (g inc) |> 0)\n";
    let wrong = |n: usize| {
        let (qs, uses): (String, String) = (0..n).map(|k| (format!("q{k} "), format!("(q{k} inc) |> w{k} = (tk2 q{k}) |> "))).unzip();
        format!("{head}(def (h p:(num->num)->num {qs}) (p ({uses}(inc \"a\") |> id)))\n1")
    };
    let late = |n: usize| {
        let (rs, uses): (String, String) = (0..n).map(|k| (format!("r{k} "), format!("(r{k} inc) |> w{k} = (tk2 r{k}) |> "))).unzip();
        format!("{head}(def (h p:(num->num)->num {rs}q) (p ((q inc) |> w = (tk2 q) |> id)) + (p ({uses}id)))\n1")
    };
    for (name, shape, said) in [("an error of its own", &wrong as &dyn Fn(usize) -> String, "\"a\" gives text"), ("a parameter named last", &late, "write q:TYPE")] {
        let ((e1, one), (e2, two)) = (looked(shape(100)), looked(shape(200)));
        assert!(e1.contains(said) && e2.contains(said), "{name}: {e1}");
        assert!(one > 0 && two * 10 <= one * 22, "{name}: {one} then {two}");
    }
}

#[test]
fn a_field_of_one_name_is_changed_through_thousands_of_types() {
    super::install();
    let n = 1500;
    let types: String = (0..n).map(|k| format!("(type t{0} <t{0}: (a: t{k}, n: num)>)\n", k + 1)).collect();
    let change = format!("{}(.n = .n + 1){}", "(.a = (.a |> ".repeat(n), "))".repeat(n));
    let p = passes(&format!("(def @junction (apply step x) (step x))\n(type t0 <t0: (n: num, a: num)>)\n{types}(def (g x:t{n}) x |> {change})\n1"));
    assert_eq!(execute(&p, &Options::default()).unwrap().written.as_deref(), Some("1"));
}

#[test]
fn a_chain_of_thousands_of_defs_is_dropped_on_a_small_stack() {
    let calls: String = (1..=4000).map(|k| format!("(def (f{k}n x) (f{}n x))\n", k - 1)).collect();
    let source = format!("xs = (list.one 1)\n(def (f0n x:[num]) x)\n{calls}(f4000n xs)");
    let small = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
        super::install();
        let p = passes(&source);
        crate::ir::compile(&p).unwrap();
        drop(p);
    });
    small.unwrap().join().expect("dropped without overflowing the stack");
}

#[test]
fn a_value_is_made_again_in_its_memory_in_branches_nested_thousands_deep() {
    super::install();
    let n = 2000;
    let ifs: String = (0..n).map(|k| format!("(if (k > {k}) ")).collect();
    let f = format!("(def (f k:num x:t) (case (a (p, q)) {ifs}(a (p, q + 1)){} b b x))", " b 0)".repeat(n));
    let p = passes(&format!("(type t <a: (num, num) | b>)\n{f}\n(case (a (u, v)) u + v b 0 (f {n} (a (1, 2))))"));
    assert_eq!(execute(&p, &Options::default()).unwrap().written.as_deref(), Some("4"));
    fn changes(b: &crate::ir::Block) -> usize {
        use crate::ir::{Rhs, StmtKind, walk};
        let inside = |r: &Rhs| usize::from(matches!(r, Rhs::Change(_))) + walk::blocks(r).map(changes).sum::<usize>();
        crate::interp::eval::deep(|| b.stmts.iter().map(|s| if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind { inside(r) } else { 0 }).sum())
    }
    assert_eq!(crate::ir::compile(&p).unwrap().fns.iter().map(|f| changes(&f.body)).sum::<usize>(), 1);
}

#[test]
fn cases_on_different_values_nest_thousands_deep() {
    super::install();
    let n = 3000;
    let open: String = (0..n).map(|k| format!("(y{} = (a (p{k} + 1)) |> (case (a p{}) ", k + 1, k + 1)).collect();
    let close: String = (0..n).map(|k| format!(" b b y{}))", n - k)).collect();
    let f = format!("(def (f k:num x:t) (case (a p0) {open}(a (k + 1)){close} b b x))");
    let p = passes(&format!("(type t <a: num | b>)\n{f}\n(case (a u) u b 0 (f 1 (a 2)))"));
    assert_eq!(execute(&p, &Options::default()).unwrap().written.as_deref(), Some("2"));
}

#[test]
fn thousands_of_closures_of_steps_are_kept_as_function_values() {
    super::install();
    let n = 3000;
    let puts: String = (0..n).map(|k| format!(" |> (put id (id + x + {k}))")).collect();
    let go = format!("(def (go k:num x:num fs:[num->num]) (if (k < 1) (list.map step fs) (go (k - 1) x (fs{puts})) 0))");
    let source = format!("(def @junction (apply step x) (step x))\n(def (step f:num->num) (f 1))\n(def (put xs:[num->num] f:num->num) (list.concat xs (list.one f)))\n{go}\n(go 3 1 (list.one id))");
    let round = (0..n).map(|k| (k + 2).to_string()).collect::<Vec<_>>().join(", ");
    let p = passes(&source);
    assert_eq!(execute(&p, &Options::default()).unwrap().written, Some(format!("[1, {round}, {round}, {round}]")));
}

#[test]
fn values_taken_apart_by_cases_nested_hundreds_deep_are_each_made_again_in_their_memory() {
    super::install();
    let n = 800;
    let opens: String = (0..n).map(|k| format!("(y{} = (a (p{k} + 1)) |> (case (a p{}) ", k + 1, k + 1)).collect();
    let closes: String = (0..n).map(|k| format!(" b b y{}))", n - k)).collect();
    let f = format!("(def (f k:num x:t) (case (a p0) {opens}(a (k + 1)){closes} b b x))");
    let p = passes(&format!("(type t <a: num | b>)\n{f}\n(case (a u) u b 0 (f 1 (a 2)))"));
    assert_eq!(execute(&p, &Options::default()).unwrap().written.as_deref(), Some("2"));
    fn changes(b: &crate::ir::Block) -> usize {
        use crate::ir::{Rhs, StmtKind, walk};
        let inside = |r: &Rhs| usize::from(matches!(r, Rhs::Change(_))) + walk::blocks(r).map(changes).sum::<usize>();
        crate::interp::eval::deep(|| b.stmts.iter().map(|s| if let StmtKind::Let(_, r) | StmtKind::Do(r) = &s.kind { inside(r) } else { 0 }).sum())
    }
    assert_eq!(crate::ir::compile(&p).unwrap().fns.iter().map(|f| changes(&f.body)).sum::<usize>(), n + 1);
}

#[test]
fn a_list_assigned_again_round_by_round_is_not_copied() {
    super::install();
    let n = 10000;
    let source = format!("(def (put xs:[num] k:num) (list.concat xs (list.one k)))\n(def (go k:num xs:[num]) (if (k < 1) xs (ys = (put xs k) |> ys = (put ys k) |> (go (k - 1) ys)) 0))\n(list.index {} (go {n} (list.one 0)))", 2 * n);
    let p = passes(&source);
    assert_eq!(execute(&p, &Options::default()).unwrap().written, Some("1".to_string()));
}

#[test]
fn a_list_in_a_global_variable_assigned_again_round_by_round_is_not_copied() {
    super::install();
    let n = 20000;
    let source = format!("(def (put xs:[num] k:num) (list.concat xs (list.one k)))\nxs = (list.one 0)\n(def (go k:num) (if (k < 1) xs (xs = (put xs k) |> (go (k - 1))) 0))\n(list.index {n} (go {n}))");
    let p = passes(&source);
    assert_eq!(execute(&p, &Options::default()).unwrap().written, Some("1".to_string()));
}

#[test]
fn a_list_a_closure_assigns_assigned_again_step_by_step_is_not_copied() {
    super::install();
    let n = 20000;
    let steps: String = (0..n).map(|k| format!(" |> xs = (put xs {k})")).collect();
    let source = format!("(def @junction (apply step x) (step x))\n(def (ap f:num->num x:num) (f x))\n(def (put xs:[num] k:num) (list.concat xs (list.one k)))\n(def (f x:num) xs = (list.one x) |> (ap (xs = (put xs id) |> 1) x){steps} |> xs)\n(list.index {} (f 1))", n + 1);
    let p = passes(&source);
    assert_eq!(execute(&p, &Options::default()).unwrap().written, Some((n - 1).to_string()));
}

#[test]
fn a_variable_assigned_again_is_moved_only_into_a_copy_that_is_taken() {
    super::install();
    let p = passes("(def (put xs:[num] k:num) (list.concat xs (list.one k)))\n(def (f x:num) xs = (list.one x) |> xs = (put xs 1) |> (print xs xs xs) |> x)\n(f 1)");
    let ir = crate::ir::compile(&p).unwrap();
    let f = ir.fns.iter().find(|f| crate::ir::short_name(f.name) == "f").unwrap();
    let copies: Vec<(bool, bool)> = f
        .body
        .stmts
        .iter()
        .filter_map(|s| match &s.kind {
            crate::ir::StmtKind::Let(_, crate::ir::Rhs::Atom(crate::ir::Atom::Local(y))) if f.locals[*y as usize].name == "xs" => Some((s.moves.contains(y), s.in_place)),
            _ => None,
        })
        .collect();
    assert_eq!(copies, [(true, false), (false, true), (false, true), (false, true)]);
}

#[test]
fn closures_of_steps_are_kept_among_thousands_of_function_arguments() {
    super::install();
    let n = 2000;
    let ps: String = (0..n).map(|k| format!(" p{k}:num->num")).collect();
    let sum = (0..n).map(|k| format!("(p{k} 1)")).collect::<Vec<_>>().join(" + ");
    let again: String = (0..n).map(|k| if k % 2 == 1 { " (id + 1)".to_string() } else { format!(" p{k}") }).collect();
    let source = format!("(def @junction (apply step x) (step x))\n(def (f{ps} x:num) (if (x < 1) {sum} (f{again} (x - 1)) 0))\n(def (h x:num) x + 1)\n(f{} 400)", " h".repeat(n));
    let p = passes(&source);
    assert_eq!(execute(&p, &Options::default()).unwrap().written, Some((2 * n).to_string()));
}

#[test]
fn branches_nested_thousands_deep_read_the_parameters_of_the_function() {
    super::install();
    let n = 6000;
    let each = |f: &dyn Fn(usize) -> String, sep: &str| (0..n).map(f).collect::<Vec<_>>().join(sep);
    let ifs = each(&|k| format!("(if (k > p{k}) "), "");
    let source = format!("(def (f k:num {}) {ifs}{}{})\n(f {n} {})", each(&|k| format!("p{k}:num"), " "), each(&|k| format!("p{k}"), " + "), " 0 0)".repeat(n), each(&|_| "1".into(), " "));
    let p = passes(&source);
    assert_eq!(execute(&p, &Options::default()).unwrap().written, Some(n.to_string()));
}

#[test]
fn branches_and_cases_nested_thousands_deep_read_text_parameters_of_the_function() {
    super::install();
    let n = 4000;
    let each = |f: &dyn Fn(usize) -> String, sep: &str| (0..n).map(f).collect::<Vec<_>>().join(sep);
    let read = each(&|k| format!("(p{k} == \"a\")"), " + ");
    let params = each(&|k| format!("p{k}:text"), " ");
    let args = each(&|_| "\"a\"".into(), " ");
    let ifs = format!("{}{read}{}", each(&|k| format!("(if (k > {k}) "), ""), " 0 0)".repeat(n));
    let cases = format!("{}{read}{}", "(case (some _) ".repeat(n), " none 0 x)".repeat(n));
    for body in [ifs, cases] {
        let p = passes(&format!("(def (f k:num x:num? {params}) {body})\n(f {n} (some 1) {args})"));
        assert_eq!(execute(&p, &Options::default()).unwrap().written, Some(n.to_string()));
    }
}

#[test]
fn a_tag_of_thousands_of_fields_is_written() {
    super::install();
    let each = |f: &dyn Fn(usize) -> String| (0..3000).map(f).collect::<Vec<_>>().join(", ");
    let p = passes(&format!("(type @derive show wide <wide: ({})>)\n(wide ({}))", each(&|k| format!("f{k}x: num")), each(&|k| k.to_string())));
    let written = execute(&p, &Options::default()).unwrap().written.unwrap();
    assert_eq!(written, format!("(wide ({}))", each(&|k| format!(".f{k}x = {k}"))));
}

#[test]
fn many_functions_call_each_other() {
    super::install();
    let gives = |source: String| execute(&passes(&source), &Options::default()).unwrap().written.unwrap();
    let n = 4000;
    let ring: String = (0..n).map(|k| format!("(def (f{k}n x:num) (if (x < 1) {k} (f{}n (x - 1)) 0))\n", (k + 1) % n)).collect();
    assert_eq!(gives(format!("{ring}(f{}n 5)", n - 2)), "3");
    // None of them gives a value, which only the last of the chain tells.
    let silent: String = (0..n).map(|k| format!("(def (g{k}n x:num) (g{}n x))\n", k + 1)).collect();
    let last = format!("(def (g{n}n x:num) y = (h x) |> (print y))\n(def (h x:num) (if (x < 1) 7 ((g{}n (x - 1)) |> 8) 0))\n", n - 3);
    let p = passes(&format!("{silent}{last}(h 1)"));
    assert_eq!(p.signature("g0n").as_deref(), Some("(g0n x:num)"));
}

#[test]
fn a_function_takes_many_parameters() {
    super::install();
    let gives = |source: String| execute(&passes(&source), &Options::default()).unwrap().written.unwrap();
    let n = 2000;
    let each = |f: &dyn Fn(usize) -> String, sep: &str| (0..n).map(f).collect::<Vec<_>>().join(sep);
    let (names, sum) = (each(&|k| format!("p{k}"), " "), each(&|k| format!("p{k}"), " + "));
    let ones = each(&|_| "1".into(), " ");
    assert_eq!(gives(format!("(def (f {names}) {sum})\n(f {ones})")), n.to_string());
    assert_eq!(gives(format!("(def @inline (f {names}) {sum})\n(f {ones})")), n.to_string());
    let calls = each(&|k| format!("(p{k} 1)"), " + ");
    let h = "(def (h x:num) x + 1)";
    assert_eq!(gives(format!("(def (f {names}) {calls})\n{h}\n(f {})", each(&|_| "h".into(), " "))), (2 * n).to_string());
    // A self tail call that gives each parameter a new value, and one that moves each to the next.
    let typed = each(&|k| format!("p{k}:num"), " ");
    let less = each(&|k| format!("(p{k} - 1)"), " ");
    assert_eq!(gives(format!("(def (f {typed}) (if (p0 < 1) {sum} (f {less}) 0))\n(f {ones})")), "0");
    let next = each(&|k| format!("p{}", (k + 1) % n), " ");
    let some = each(&|k| u8::from(k < 3).to_string(), " ");
    assert_eq!(gives(format!("(def (f {typed}) (if (p0 < 1) {sum} (f {next}) 0))\n(f {some})")), "3");
    let lists = each(&|k| format!("p{k}:[num]"), " ");
    let made = each(&|_| "(list.one x)".into(), " ");
    let taken = each(&|k| format!("(h p{k})"), " + ");
    assert_eq!(gives(format!("(def (h l:[num]) l == (list.one 5))\n(def (f {lists}) {taken})\n(def (g x:num) (f {made}))\n(g 5)")), n.to_string());
}

#[test]
fn many_parameters_never_used_are_warned_of() {
    super::install();
    let n = 20000;
    let names: String = (0..n).map(|k| format!(" p{k}")).collect();
    let mut p = Program::new();
    p.read(format!("(def (f{names}) p0)\n1")).unwrap();
    let (c, notes) = p.finish().unwrap();
    assert_eq!(notes.len(), n);
    assert_eq!(notes[0], "(def (f p0 p1 p2 p3 ... (20000 parameters)) ...) is never used: it runs only where a later item calls it");
    assert_eq!(notes[n - 1], "def (f p0 p1 p2 p3 ... (20000 parameters)): parameter p19999 is never used in the body");
    // What prints the program writes the whole head.
    let f = c.defs.iter().find(|d| d.name == "f").unwrap();
    assert!(crate::sema::defs::show_def(f).contains(&format!("{names}) p0)")));
    assert!(c.signature("f").unwrap().contains(" p19999:"));
}

#[test]
fn many_parameters_hide_variables() {
    super::install();
    let n = 10000;
    let each = |f: &dyn Fn(usize) -> String, sep: &str| (0..n).map(f).collect::<Vec<_>>().join(sep);
    let (variables, names, sum) = (each(&|k| format!("p{k} = {k}"), "\n"), each(&|k| format!("p{k}"), " "), each(&|k| format!("p{k}"), " + "));
    let mut p = Program::new();
    p.read(format!("{variables}\n(def (f {names}) {sum} + program.p7)\n(f {})", vec!["1"; n].join(" "))).unwrap();
    let (c, _) = p.finish().unwrap();
    assert_eq!(execute(&c, &Options::default()).unwrap().written.as_deref(), Some("10007"));
}

#[test]
fn many_names_are_bound_to_a_tuple() {
    super::install();
    let n = 10000;
    let names = (0..n).map(|k| format!("v{k}")).collect::<Vec<_>>().join(", ");
    let read = |names: String| {
        let mut p = Program::new();
        p.read(format!("(def (f t) ({names}) = t |> v{})\n(f ({}))", n - 1, vec!["7"; n].join(", "))).map(|_| p)
    };
    let (c, _) = read(names.clone()).unwrap().finish().unwrap();
    assert_eq!(execute(&c, &Options::default()).unwrap().written.as_deref(), Some("7"));
    assert!(read(format!("{names}, v3")).is_err_and(|e| e.to_string().contains("v3 is written twice in (v0, v1, ")));
}

#[test]
fn many_inline_functions_call_the_one_before() {
    super::install();
    let gives = |source: String| execute(&passes(&source), &Options::default()).unwrap().written.unwrap();
    let n = 2000;
    let chain = |first: &str, each: &str, last: &str| {
        let calls: String = (1..=n).map(|k| format!("{}\n", each.replace("BEFORE", &format!("f{}n", k - 1)).replace("THIS", &format!("f{k}n")))).collect();
        format!("(def @junction (apply step x) (step x))\n(def (inc n:num) n + 1)\n{first}\n{calls}{}", last.replace("LAST", &format!("f{n}n")))
    };
    let value = "(def @inline (f0n x) x)";
    let call = "(def @inline (THIS x) (BEFORE x))";
    assert_eq!(gives(chain(value, call, "(LAST 1)")), "1");
    assert_eq!(gives(chain(value, call, "1")), "1");
    assert_eq!(gives(chain(value, "(def @inline (THIS x:num) y = x + 1 |> (BEFORE y))", "(LAST 0)")), n.to_string());
    let function = "(def @inline (f0n p:num->num x:num) x |> p)";
    assert_eq!(gives(chain(function, "(def @inline (THIS p:num->num x:num) (BEFORE p x))", "(LAST inc 1)")), "2");
    assert_eq!(gives(chain(function, "(def @inline (THIS p:num->num x:num) x |> (BEFORE (p |> inc)))", "(LAST inc 1)")), (n + 2).to_string());
}

#[test]
fn a_tuple_taken_apart_gives_its_memory_to_one_made_after_it() {
    use crate::interp::eval::{Fields, Value};
    use std::rc::Rc;
    super::install();
    let source = "(def @junction (apply step x) (step x))\n(type t <a: (num, num) | b>)\nsel = (a (5, 6))\n\
        (def (swap p:(num, num)) ((x, y) = p |> (y, x)))\n\
        (def (grow p:(num, num)) ((x, y) = p |> (x, y, 0)))\n\
        (def (wrap p:(num, num)) ((x, y) = p |> (a (y, x))))\n\
        (def (back v:t) (case (a (x, y)) (y, x) b (0, 0) v))\n\
        (def (pick p:(num, num)) ((x, y) = p |> (if (x < y) (y, x) (x, y + 1) 0)))\n\
        (def (arm p:(num, num)) ((x, y) = p |> (case (a (u, w)) (w + x, u + y) b (y, x) sel)))\n\
        (def (twice p:(num, num)) ((x, y) = p |> (q = (y, x) |> (r = (x + 1, y) |> q))))\n\
        (def @inline (mk u:num w:num) (w, u))\n(def (inline p:(num, num)) ((x, y) = p |> (mk x y)))\n1";
    let c = passes(source);
    let pair = |x: u64, y: u64| Value::Tuple(Rc::new(Fields::of(2, |k| Value::Word([x, y][k])).into()));
    let at = |v: &Value| match v {
        Value::Tuple(r) | Value::Tag(_, r) => Rc::as_ptr(r) as usize,
        _ => panic!("a tuple or a tag of positions"),
    };
    let words = |v: &Value| match v {
        Value::Tuple(r) | Value::Tag(_, r) => r.iter().map(|v| if let Value::Word(n) = v { *n } else { u64::MAX }).collect::<Vec<_>>(),
        _ => panic!("a tuple or a tag of positions"),
    };
    execute_then(&c, &Options::default(), || {
        let made = || crate::interp::exec::MADE_IN_PLACE.with(std::cell::Cell::get);
        let call = |f: &str, v: Value| c.function(&format!("program.{f}")).unwrap().call(v).unwrap_or_else(|e| panic!("{e}"));
        for (f, gives) in [("swap", vec![2, 1]), ("wrap", vec![2, 1]), ("pick", vec![2, 1]), ("arm", vec![7, 7]), ("twice", vec![2, 1]), ("inline", vec![2, 1])] {
            let v = pair(1, 2);
            let (was, before) = (at(&v), made());
            let new = call(f, v);
            assert_eq!((at(&new), words(&new), made()), (was, gives, before + 1), "{f} makes its tuple in the memory of the one taken apart");
        }
        let v = pair(1, 2);
        let (was, held, before) = (at(&v), v.clone(), made());
        let new = call("swap", v);
        assert!(at(&new) != was && words(&held) == [1, 2] && words(&new) == [2, 1] && made() == before, "a tuple held elsewhere is not changed");
        let new = call("grow", pair(1, 2));
        assert_eq!((words(&new), made()), (vec![1, 2, 0], before), "a tuple of other positions is made anew");
        let tag = call("wrap", pair(3, 4));
        let (was, before) = (at(&tag), made());
        let new = call("back", tag);
        assert_eq!((at(&new), words(&new), made()), (was, vec![3, 4], before + 1), "a tuple is made in the memory of a tag of positions");
    })
    .unwrap();
}

/// Numbers that look random, the same each run.
fn numbers(mut x: u64) -> impl FnMut(usize) -> usize {
    move |n| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) as usize % n
    }
}

/// Adds to `joined` the cases of `b` on a sum made for where tests go on, and to `between` those that take one tag
/// of it and leave the others.
fn sums(b: &crate::ir::Block, joined: &mut usize, between: &mut usize) {
    use crate::ir::{Rhs, StmtKind, walk};
    for s in &b.stmts {
        let (StmtKind::Let(_, r) | StmtKind::Do(r)) = &s.kind else { continue };
        if let Rhs::Case(c) = r
            && c.arms[0].tag.is_some_and(|t| t.as_str().starts_with('#'))
        {
            *joined += 1;
            *between += usize::from(c.arms.last().unwrap().tag.is_none());
        }
        walk::blocks(r).for_each(|b| sums(b, joined, between));
    }
}

#[test]
fn a_case_runs_the_first_branch_that_takes_the_value() {
    super::install();
    const TAGS: [&str; 3] = ["red", "green", "blue"];
    let mut next = numbers(7);
    let (mut joined, mut between) = (0, 0);
    for round in 0..40 {
        let width = 3 + next(3);
        let all: Vec<Vec<usize>> = (0..3usize.pow(width as u32)).map(|v| (0..width).map(|k| v / 3usize.pow(k as u32) % 3).collect()).collect();
        let mut first: Vec<Option<usize>> = vec![None; all.len()];
        let mut rows: Vec<Vec<Option<usize>>> = Vec::new();
        for _ in 0..3 + next(12) {
            let row: Vec<Option<usize>> = (0..width).map(|_| (next(2) == 0).then_some(next(3))).collect();
            let takes = |v: &[usize]| row.iter().zip(v).all(|(p, x)| p.is_none_or(|p| p == *x));
            let mut runs = false;
            for (f, _) in first.iter_mut().zip(&all).filter(|(f, v)| f.is_none() && takes(v)) {
                *f = Some(rows.len());
                runs = true;
            }
            if runs {
                rows.push(row);
            }
        }
        // Each branch gives its number and what the positions it names hold, in more terms than are written again.
        let body = |k: usize, row: &[Option<usize>]| {
            let named: String = row.iter().enumerate().filter(|(_, p)| p.is_none()).map(|(i, _)| format!(" + {} * (n p{i})", 10usize.pow(i as u32))).collect();
            format!("{k} * 100000{named}{}", " + 0".repeat(if k.is_multiple_of(2) { 20 } else { 0 }))
        };
        let branches: String = rows.iter().enumerate().map(|(k, row)| {
            let ps: Vec<String> = row.iter().enumerate().map(|(i, p)| p.map_or_else(|| format!("p{i}"), |t| TAGS[t].into())).collect();
            format!("({}) {} ", ps.join(", "), body(k, row))
        }).collect();
        let rest = if first.contains(&None) { "_ 99 " } else { "" };
        let names: Vec<String> = (0..width).map(|i| format!("x{i}")).collect();
        let calls: Vec<String> = all.iter().map(|v| {
            let ts: Vec<&str> = v.iter().map(|t| TAGS[*t]).collect();
            format!("(f {}), (g ({}))", ts.join(" "), ts.join(", "))
        }).collect();
        let head = "(type color <red | green | blue>)\n(def (n c) (case red 0 green 1 blue 2 c))\n";
        let p = passes(&format!("{head}(def (f {}) (case {branches}{rest}({})))\n(def (g t) (case {branches}{rest}t))\n[{}]", names.join(" "), names.join(", "), calls.join(", ")));
        let want: Vec<String> = all.iter().zip(&first).map(|(v, f)| {
            let n = f.map_or(99, |k| k * 100000 + rows[k].iter().zip(v).enumerate().filter(|(_, (p, _))| p.is_none()).map(|(i, (_, x))| 10usize.pow(i as u32) * x).sum::<usize>());
            format!("{n}, {n}")
        }).collect();
        let ir = crate::ir::compile(&p).unwrap();
        crate::ir::lint(&ir).unwrap();
        ir.fns.iter().for_each(|f| sums(&f.body, &mut joined, &mut between));
        let got = execute(&p, &Options::default()).unwrap().written;
        assert_eq!(got, Some(format!("[{}]", want.join(", "))), "round {round}: {branches}");
    }
    assert!(joined > 10 && between > 0, "{joined} with a sum made for them, {between} with a test between");
}

#[test]
fn the_tests_of_a_case_grow_with_its_branches() {
    super::install();
    let source = |n: usize| {
        let row = |k: usize| (0..2 * n).map(|i| if i / 2 == k { "red" } else { "_" }).collect::<Vec<_>>().join(", ");
        let rows: String = (0..n).map(|k| format!("({}) {k} ", row(k))).collect();
        format!("(type color <red | green>)\n(def (f t) (case {rows}_ {n} t))\n(f ({}))", vec!["green"; 2 * n].join(", "))
    };
    let cases = |n: usize| {
        let p = passes(&source(n));
        assert_eq!(execute(&p, &Options::default()).unwrap().written, Some(n.to_string()));
        crate::ir::dump(&crate::ir::compile(&p).unwrap()).matches(" = case ").count()
    };
    let (one, two) = (cases(40), cases(80));
    assert!(one > 0 && two * 10 <= one * 21, "{one} then {two}");
}

#[test]
fn the_order_of_items_goes_by_each_use_a_bounded_number_of_times() {
    super::install();
    // Every definition of a variable is needed by the first item and reads the value before it.
    let source = |n: usize| {
        let mut items = vec!["(def @convert (one x) (h0 x))".to_string(), "(def (tl l:[num]) l)".into(), "(def @junction (apply step x) (step x))".into(), "(def (inc x:num) x + 1)".into()];
        for i in 0..n {
            items.extend([format!("(def (u{i} x:num) (tl x))"), format!("{i}"), format!("n{i} = inc"), format!("k{i} = 1")]);
        }
        items.extend((0..n).map(|i| format!("(def (h{i} x) (list.take (n{i} + k{i}) ({} x)))", if i + 1 < n { format!("h{}", i + 1) } else { "list.one".into() })));
        items.push("(print (u0 3))".into());
        items.join("\n")
    };
    let uses = |n: usize| {
        let before = crate::parse::source::ORDERED.get();
        let p = passes(&source(n));
        let uses = crate::parse::source::ORDERED.get() - before;
        execute(&p, &Options::default()).unwrap();
        uses
    };
    let (one, two) = (uses(50), uses(100));
    assert!(two * 10 <= one * 21, "{one} then {two}");
}

/// What reading `source` gives, its warnings and the names it defines, or its error.
fn read_alone(source: &str) -> String {
    let mut p = crate::parse::source::Program::new();
    match p.read(source.to_string()).and_then(|_| p.finish()) {
        Ok((c, warnings)) => format!("{warnings:?} {:?}", c.variables("program")),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_program_is_read_as_if_no_other_was() {
    super::install();
    let dir = std::env::current_dir().unwrap().join(format!("tenon_read_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("signal.tn"), "(type signal <halt | go: num>)\n(def (start) (go 1))\n").unwrap();
    let signal = format!("{}.signal", dir.file_name().unwrap().to_str().unwrap());
    let (apple, berry) = ("berried = 1\napplied = 2", "applied = 2\nberried = 1");
    let after = format!("(def (f o) (case (some halt) (one halt) none 0 o))\n(import {signal})\n(def (one n:num) n)\n(print (f (some 3)))");
    let programs = [
        // The name of a variable, then of a method, a tag and a function.
        ("y_first = 1\n(print y_first)".to_string(), r#"[] ["y_first"]"#),
        ("(trait (u a) (y_first x:a) num)".into(), "[] []"),
        ("(type t <y_first | z_first>)\n(type s <y_first>)".into(), "y_first is defined in module program as a tag of s and as a tag of t"),
        // Two variables, in the order of each.
        (format!("{apple}\n(def (f) applies = 1 |> applies)\n(print f (applied + berried))"), r#"["f: variable applies is a new local variable; did you mean applied?"] ["berried", "applied"]"#),
        (format!("{berry}\n(print (applied + berried))"), r#"[] ["applied", "berried"]"#),
        ("xab = 1\nxac = 1\n2 |> xad = 3\n(print xab xac xad)".into(), r#"["variable xad is a new local variable; did you mean xab?"] ["xab", "xac"]"#),
        ("xac = 1\nxab = 1\n2 |> xad = 3\n(print xab xac xad)".into(), r#"["variable xad is a new local variable; did you mean xac?"] ["xac", "xab"]"#),
        // A module imported at another place of the text.
        (format!("(import {signal})\n(print 1)"), "[] []"),
        (after, "[] []"),
        // An error in the middle of each step.
        ("(def (g x) (nosuch x))".into(), "unknown name nosuch"),
        ("(def @junction (apply step x) (step x))\n(def (g x:num) x)\n(print (\"a\" |> g))".into(), "g takes x:num"),
    ];
    for k in (0..programs.len()).chain((0..programs.len()).rev()) {
        let (source, want) = &programs[k];
        let got = read_alone(source);
        assert!(got == *want || !want.starts_with('[') && got.contains(want), "{source}:\n{got}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Types nested deep hold one part several times: a sum in its tags and its arguments, a tuple in each position.
#[test]
fn types_nested_deep_take_work_in_proportion() {
    super::install();
    let tree = "(type (tree a) <leaf | node: ((tree a), a)>)\n";
    let nest = |t: &str, of: &str, n: usize| (0..n).fold(of.to_string(), |of, _| t.replace('_', &of));
    let trees = |n: usize| nest("(tree _)", "num", n);
    let twice = |n: usize| (0..n).map(|k| format!("(def (g{} x) (g{k} (x, x)))\n", k + 1)).collect::<String>();
    type Source<'a> = Box<dyn Fn(usize) -> String + 'a>;
    let used = |def: &'static str, t: &'static str, none: &'static str| -> Source<'_> {
        Box::new(move |n| {
            let t = nest(t, "num", n);
            format!("{def}\nv:{t} = {none}\n(def (z x:{t}) x)\n(def (w x) (case {none} 1 _ 2 x))\n(print (w (z v)))")
        })
    };
    let sources: Vec<(&str, Source<'_>, &str)> = vec![
        ("a recursive sum", used("(type (tree a) <leaf | node: ((tree a), a)>)", "(tree _)", "leaf"), "1\n"),
        ("the first of two parameters", used("(type (two a b) <no | some2: (a, (two a b), b)>)", "(two _ num)", "no"), "1\n"),
        ("the second", used("(type (two a b) <no | some2: (a, (two a b), b)>)", "(two num _)", "no"), "1\n"),
        ("several tags", used("(type (many a) <no | b: a | c: (a, a) | d: [a] | f: a->a>)", "(many _)", "no"), "1\n"),
        ("a part twice in a recursive sum", used("(type (three a) <no | n3: ((three a), a, a)>)", "(three _)", "no"), "1\n"),
        ("a function in a sum", used("(type (fs a) <no | f: ((fs a)->a) | g: ((a, a)->a)>)", "(fs _)", "no"), "1\n"),
        ("a type of several uses", used("(type (tree a) <leaf | node: ((tree a), a)>)\n(type (uses a) <no | u: ((tree (tree a)), (tree a))>)", "(uses _)", "no"), "1\n"),
        ("in a definition", Box::new(|n| format!("{tree}(type (deep a) <no | d: {}>)\nv:(deep num) = no\n(print (case no 1 _ 2 v))", nest("(tree _)", "a", n))), "1\n"),
        ("round itself", Box::new(|n| format!("(type (pair2 a) <p2: (a, a)>)\n(type deep <no | d: {}>)\n(print (case no 1 _ 2 no))", nest("(pair2 _)", "deep", n))), "1\n"),
        ("a chain of definitions", Box::new(|n| {
            let defs: String = (0..n).map(|k| format!("(type (t{0} a) <no{0} | s{0}: ((t{0} a), (t{k} a), (t{k} a))>)\n", k + 1)).collect();
            format!("(type (t0 a) <no0 | s0: (a, a)>)\n{defs}v:(t{n} num) = no{n}\n(print (case no{n} 1 _ 2 v))")
        }), "1\n"),
        ("told by the values", Box::new(|n| format!("{tree}(def (up x) (node (leaf, x)))\n(print (case leaf 1 _ 2 {}))", nest("(up _)", "1", n))), "2\n"),
        ("both of two parameters", Box::new(|n| format!("(type (two a b) <no | some2: (a, (two a b), b)>)\n(def (up x) (some2 (x, no, x)))\n(print (case no 1 _ 2 {}))", nest("(up _)", "1", n))), "2\n"),
        ("a tuple of one part twice", Box::new(|n| format!("(def (g0 x) x)\n{}(print (case (a, b) 1 (g{n} 1)))", twice(n))), "1\n"),
        ("in a function type", Box::new(|n| format!("(def (g0 x) x)\n{}(def (h f:num->_) (f 1))\n(print (case (a, b) 1 (h g{n})))", twice(n))), "1\n"),
        ("taken by a function", Box::new(|n| {
            let defs: String = (0..n).map(|k| format!("(def (t{} p) (case (a, b) (t{k} a) + (a == b) p))\n", k + 1)).collect();
            format!("(def (t0 x:num) x)\n(def (g0 x) x)\n{defs}{}(def (all) (t{n} (g{n} 1)))\n(print 1)", twice(n))
        }), "1\n"),
        ("derived", Box::new(|n| format!("{}v:{} = leaf\n(print v (v == v))", tree.replace("(type ", "(type @derive eq @derive show "), trees(n))), "leaf 1\n"),
        ("through a trait", Box::new(|n| format!("{tree}(trait (tr a) (mm x:a) num)\n(impl (tr num) (def (mm x) x))\n(impl (tr (tree a)) (def (mm x) (case leaf 0 (node (l, v)) (mm v) x)))\nv:{} = leaf\n(print (mm v))", trees(n))), "0\n"),
    ];
    for (name, source, gives) in sources {
        let steps = |n: usize| {
            let before = crate::types::CAME_TO.get();
            let p = passes(&source(n));
            let out = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
            let to = out.clone();
            execute(&p, &Options { output: Some(std::rc::Rc::new(move |s: &str| to.borrow_mut().push_str(s))), ..Options::default() }).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(*out.borrow(), gives, "{name}");
            crate::types::CAME_TO.get() - before
        };
        // What is made once for the process is made by the first.
        let [_, a, b, c] = [2, 12, 24, 48].map(steps);
        // Each of `n` functions has a type of its own, `n` deep.
        let times = if matches!(name, "a tuple of one part twice" | "in a function type" | "taken by a function") { 4 } else { 2 };
        assert!((c - b) * 10 <= (b - a) * (times * 10 + 1), "{name}: {a}, {b} and {c} steps for types nested 12, 24 and 48 deep");
    }
}

/// A thread compares the types another made by their parts, each pair once.
#[test]
fn types_made_on_two_threads_are_compared_in_proportion() {
    super::install();
    let compared = |n: usize| {
        let twice: String = (0..n).map(|k| format!("(def (g{} x) (g{k} (x, x)))\n", k + 1)).collect();
        let p = passes(&format!("(def (g0 x) x)\n{twice}(case (a, b) 1 (g{n} 1))"));
        std::thread::spawn(move || {
            let written = execute(&p, &Options::default()).unwrap().written;
            assert_eq!(written.as_deref(), Some("1"));
            crate::types::CAME_TO.get()
        }).join().unwrap()
    };
    let (one, two) = (compared(20), compared(40));
    assert!(two <= 4 * one, "{one} then {two}");
}
