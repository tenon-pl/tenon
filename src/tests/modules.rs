//! Modules and traits as a program file and a printed program show them (modules.md,
//! traits.md).

use crate::interp::session::Session;

fn session() -> Session {
    Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap_or_else(|e| panic!("{e}"))
}

/// The library sources `tenonc` registers are named by the imports that read them; a library
/// given as a file by its file name.
#[test]
fn library_files_are_the_modules_their_imports_name() {
    let dir = std::env::temp_dir().join(format!("tenon-library-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, text: &str| {
        let f = dir.join(name);
        std::fs::write(&f, text).unwrap();
        f
    };
    let lib = file("lib.tn", "(crate \"regex\" \"1\")\n(rust regex)\n# Whether p matches s.\n(extern (matches p:text s:text) num)\n");
    let a = file("a.tn", "(import re \"lib.tn\")\n");
    let b = file("b.tn", "(import rx \"lib.tn\")\n");
    let c = file("c.tn", "(import re \"lib.tn\")\n(import re \"a.tn\")\n");
    let bad = file("my-lib.tn", "(rust regex)\n");
    let files = |paths: &[&std::path::Path]| crate::parse::source::library_files(paths).map(|fs| fs.into_iter().map(|f| f.module).collect::<Vec<_>>()).map_err(|e| e.to_string());
    assert_eq!(files(&[&a]), Ok(vec!["re".to_string()]));
    assert_eq!(files(&[&a, &a, &lib.with_file_name("a.tn")]), Ok(vec!["re".to_string()]));
    assert_eq!(files(&[&lib]), Ok(vec!["lib".to_string()]));
    assert_eq!(files(&[&a, &b]), Err("module rx is read from lib.tn, which is module re".to_string()));
    assert_eq!(files(&[&c]), Err("module re is read from lib.tn and from a.tn".to_string()));
    assert_eq!(files(&[&a, &lib]), Err("module lib is read from lib.tn, which is module re".to_string()));
    let e = files(&[&bad]).unwrap_err();
    assert!(e.ends_with("a library given as a file is the module its name without .tn names, and my-lib is not a name: rename the file"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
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
        s.feed(format!("{before}(import m \"tests/lang/imports/quoted/m.tn\")\n(def (m.step n:num) n * 3)\n2")).unwrap();
        let shown = s.show();
        let lines: Vec<&str> = shown.lines().collect();
        let at = |l: &str| lines.iter().position(|x| *x == l).unwrap_or_else(|| panic!("{l} in\n{shown}"));
        assert!(at("(import m \"tests/lang/imports/quoted/m.tn\")") < at("(def (m.step n:num) n * 3)") && at("(def (m.step n:num) n * 3)") < at("2"), "{shown}");
        let mut again = session();
        again.feed(shown.clone()).unwrap_or_else(|e| panic!("{e} in\n{shown}"));
        assert_eq!(again.show(), shown, "it reads back");
    }
}
