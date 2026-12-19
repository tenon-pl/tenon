//! Modules and traits as a program file and a printed program show them (modules.md,
//! traits.md).

use crate::interp::session::Session;

fn session() -> Session {
    Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap_or_else(|e| panic!("{e}"))
}

/// The library sources `tenonc` registers are named by their paths: from the directory of the
/// program that imports them, or of the current one for a library given as a file.
#[test]
fn library_files_are_the_modules_their_paths_name() {
    let name = format!("tenon_library_files_{}", std::process::id());
    let dir = std::env::current_dir().unwrap().join(&name);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let file = |name: &str, text: &str| {
        let f = dir.join(name);
        std::fs::write(&f, text).unwrap();
        f
    };
    let lib = file("sub/lib.tn", "(crate \"regex\" \"1\")\n(rust regex)\n# Whether p matches s.\n(extern (matches p:text s:text) num)\n");
    let a = file("a.tn", "(import sub.lib)\n");
    let bad = file("my-lib.tn", "(rust regex)\n");
    let files = |paths: &[&std::path::Path]| crate::parse::source::library_files(paths).map(|fs| fs.into_iter().map(|f| f.module).collect::<Vec<_>>()).map_err(|e| e.to_string());
    assert_eq!(files(&[&a]), Ok(vec!["sub.lib".to_string()]));
    assert_eq!(files(&[&a, &a]), Ok(vec!["sub.lib".to_string()]));
    let relative = std::path::PathBuf::from(&name).join("sub/lib.tn");
    assert_eq!(files(&[&relative]), Ok(vec![format!("{name}.sub.lib")]));
    assert_eq!(files(&[&lib]), Ok(vec![format!("{name}.sub.lib")]));
    assert_eq!(files(&[&a, &lib]), Err(format!("module {name}.sub.lib is read from sub/lib.tn, which is module sub.lib")));
    let e = files(&[&bad]).unwrap_err();
    assert!(e.ends_with("my-lib.tn: a module's name is names joined by '.', and my-lib has '-'"), "{e}");
    let outside = std::env::temp_dir().join(format!("tenon-outside-{}.tn", std::process::id()));
    std::fs::write(&outside, "(rust regex)\n").unwrap();
    let e = files(&[&outside]).unwrap_err();
    assert!(e.ends_with(": a file outside the current directory has no module name"), "{e}");
    std::fs::remove_file(&outside).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file's module is its path, each part a name.
#[test]
fn a_file_module_is_its_path() {
    let module = |p: &str| crate::parse::source::file_module(std::path::Path::new(p));
    assert_eq!(module("a/b.tn"), Ok("a.b".to_string()));
    assert_eq!(module("./a/b.tn"), Ok("a.b".to_string()));
    let fails = [
        ("../x.tn", "../x.tn: a file outside the directory its name is counted from has no module name"),
        ("a/x.txt", "a/x.txt: a module's file is named NAME.tn"),
        ("a.b/c.tn", "a.b/c.tn: a module's name is names joined by '.', and a.b has '.'"),
        ("a/x.y.tn", "a/x.y.tn: a module's name is names joined by '.', and x.y has '.'"),
        ("3d.tn", "3d.tn: a module's name is names joined by '.', and 3d starts with a digit"),
        ("case/x.tn", "case/x.tn: a module's name is names joined by '.', and case is a word of the language"),
        ("a b.tn", "a b.tn: a module's name is names joined by '.', and a b has ' '"),
    ];
    for (p, e) in fails {
        assert_eq!(module(p), Err(e.to_string()), "{p}");
    }
}

#[test]
fn a_printed_program_writes_traits_impls_and_derived_aliases_as_written() {
    let mut s = session();
    s.feed("(def @junction (apply step x) (step x))").unwrap();
    s.feed("(trait (pretty a) (pretty x:a) text)\n(def (show_it x) (pretty x))\n(type @derive eq @derive show (maybe a) <nothing | just: a>)\n(impl (pretty num) (def (pretty x) \"n\"))").unwrap();
    let shown = s.show();
    let lines: Vec<&str> = shown.lines().collect();
    let at = |l: &str| lines.iter().position(|x| *x == l).unwrap_or_else(|| panic!("{l} in\n{shown}"));
    let alias = at("(type @derive eq @derive show (maybe a) <nothing | just: a>)");
    let (tr, imp) = (at("(trait (pretty a) (pretty x:a) text)"), at("(impl (pretty num) (def (pretty x) \"n\"))"));
    let def = at("(def (show_it x) (pretty x))");
    assert!(alias < tr && tr < imp && imp < def, "aliases, then traits and impls, then defs:\n{shown}");
    assert_eq!(lines[def - 1], "# (show_it x:a) text where a: pretty");
    assert!(!shown.contains("(impl (eq") && !shown.contains("(impl (show"), "no derived impl is written:\n{shown}");
    let own = s.browse(None).unwrap();
    assert!(own.contains("(program.show_it x:a) text where a: program.pretty"), "{own}");
    assert!(!own.contains("(impl (eq") && !own.contains("(impl (show"), "no derived impl is listed:\n{own}");
}

#[test]
fn a_listing_writes_no_rust_paths() {
    let s = session();
    let num = s.browse(Some("num")).unwrap();
    assert!(num.contains("(trait @equality (eq a) @pure (== x:a y:a) num)\n"), "{num}");
    assert!(!num.contains("@rust"), "{num}");
    let at = |l: &str| num.find(l).unwrap_or_else(|| panic!("{l} in\n{num}"));
    assert!(at("(infix left 1 ||)") < at("(infix left 2 &&)") && at("(infix left 2 &&)") < at("(prefix 3 !)"), "declarations in source order");
}

/// A definition of another module's function is written in full, where it is written: after
/// the import, also where that import is the library the program starts with.
#[test]
fn a_definition_of_another_module_shows_in_full_where_it_is_written() {
    for before in ["", "1\n"] {
        let mut s = session();
        s.feed(format!("{before}(import tests.lang.imports.quoted.m)\n(def (tests.lang.imports.quoted.m.step n:num) n * 3)\n2")).unwrap();
        let shown = s.show();
        let lines: Vec<&str> = shown.lines().collect();
        let at = |l: &str| lines.iter().position(|x| *x == l).unwrap_or_else(|| panic!("{l} in\n{shown}"));
        assert!(at("(import tests.lang.imports.quoted.m)") < at("(def (tests.lang.imports.quoted.m.step n:num) n * 3)") && at("(def (tests.lang.imports.quoted.m.step n:num) n * 3)") < at("2"), "{shown}");
        let mut again = session();
        again.feed(shown.clone()).unwrap_or_else(|e| panic!("{e} in\n{shown}"));
        assert_eq!(again.show(), shown, "it reads back");
    }
}

/// Calls of a name the types choose the function of, each the argument of the next: the work of the
/// check grows with their number.
#[test]
fn names_chosen_by_types_nested_take_work_in_proportion() {
    super::install();
    let looks = |k: usize| {
        let mut e = "\"a\"".to_string();
        for _ in 0..k {
            e = format!("(size {e})");
        }
        let src = format!("(import tests.lang.imports.flow)\n(import tests.lang.imports.pick_a)\n(import tests.lang.imports.pick_b)\n{e}\n");
        let before = crate::sema::solve::LOOKED.with(std::cell::Cell::get);
        crate::interp::run::run(src, &Default::default()).unwrap_or_else(|e| panic!("{e}"));
        crate::sema::solve::LOOKED.with(std::cell::Cell::get) - before
    };
    let start = looks(0);
    let (one, two) = (looks(100) - start, looks(200) - start);
    assert!(two <= 2 * one + one / 4, "{one} looks for 100 calls, {two} for 200");
}

/// Many arguments of unknown type at one use of such a name, whose parameters share a type variable that the
/// last two fit in no way together: no way of one is tried with each of another, also where the calls nest.
#[test]
fn many_arguments_of_unknown_type_take_work_in_proportion() {
    super::install();
    let name = format!("tenon_many_{}", std::process::id());
    let dir = std::env::current_dir().unwrap().join(&name);
    std::fs::create_dir_all(&dir).unwrap();
    let each = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(" ");
    let tried = |n: usize, functions: bool, converts: bool, nested: usize| {
        let (ty, of) = if functions { ("num->[_]", "(x{} 1)") } else { ("[_]", "x{}") };
        let x = |i: usize| of.replace("{}", &i.to_string());
        let same = each(n - 1, &|i| format!("({} == {}) |>", x(i), x(i + 1)));
        let module = format!("m{n}_{functions}_{converts}_{nested}");
        for (f, q, e) in [("a", "[[_]]", "[p]"), ("b", "[[[_]]]", "[[p]]")] {
            let params = each(n, &|i| format!("x{i}:{ty}"));
            let text = format!("(def (h {params} p:[_] q:{q}) ({} == p) |> {same} ({e} == q) |> 1)\n", x(0));
            std::fs::write(dir.join(format!("{module}{f}.tn")), text).unwrap();
        }
        let us = each(n, &|i| format!("u{i}"));
        let call = (0..nested).fold("v".to_string(), |e, _| format!("(h {us} v {e})"));
        let defs = if converts { "(def @convert (one x) (list.one x))\n(def @convert (some x) (opt.some x))\n" } else { "" };
        let src = format!("(import {name}.{module}a)\n(import {name}.{module}b)\n{defs}(def (w {us} v) {call})\n1\n");
        let before = crate::sema::solve::TRIED.with(std::cell::Cell::get);
        let e = crate::interp::run::run(src, &Default::default()).map(|_| ()).expect_err("no one function").to_string();
        let expected = if converts { "the types do not tell which" } else { "fits none of its functions" };
        assert!(e.contains(expected), "{e}");
        crate::sema::solve::TRIED.with(std::cell::Cell::get) - before
    };
    let mut found = Vec::new();
    for functions in [false, true] {
        for converts in [false, true] {
            found.push((tried(20, functions, converts, 1), tried(40, functions, converts, 1)));
        }
        found.push((tried(4, functions, true, 10), tried(4, functions, true, 20)));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    for (one, two) in &found {
        assert!(*two <= 2 * one + one / 4, "trials for a number and for twice that: {found:?}");
    }
}
