//! When the sources of the installed libraries are read (host.md section 5), as a release build
//! does it; `tests/unread_sources.rs` has what needs an installation.

use crate::host::registry::{installed, installed_late};
use crate::{Error, Library, Program};

/// The library `l` of `sources`, declared without code.
fn declared(sources: &[(&'static str, &str)]) -> Library {
    let mut l = Library::declared("l");
    for (name, text) in sources {
        l.source(name, text.to_string().leak(), "a test");
    }
    l
}

/// `f` with std and the library of `sources`.
fn with<R>(sources: &[(&'static str, &str)], f: impl FnOnce() -> Result<R, Error>) -> Result<R, Error> {
    installed_late(&[crate::tenon_std::library(), declared(sources)], f)
}

/// The signature of `f` in the program `source`, or its error with its place.
fn read(source: &str) -> String {
    let mut p = Program::new();
    let sig = p.read(source.to_string()).and_then(|_| p.finish()).map(|(c, _)| c.signature("f").unwrap_or_default());
    sig.unwrap_or_else(|e| e.report())
}

/// The modules of `names` whose declarations are read.
fn those_read<'n>(names: &[&'n str]) -> Vec<&'n str> {
    names.iter().copied().filter(|n| installed().is_read(n)).collect()
}

const A: &str = "(import std.num)\n(rust a)\n# A thing.\n(foreign thing obj)\n# n things.\n(extern @pure (things n:num) thing)\n# Weighed.\n(trait @rust a::W (weighed a) (weigh x:a) num)\n# A light.\n(type light <red | green>)\n# Twice n.\n(def (twice n:num) n * 2)\n";
const ALL: [&str; 4] = ["l.a", "l.b", "l.c", "l.d"];

/// `a` alone, `b` which imports it, `c` which names a type of `a` whole and imports nothing, `d` which no other names.
fn sources() -> [(&'static str, &'static str); 4] {
    [
        ("a", A),
        ("b", "(import l.a)\n(rust b)\n# t.\n(extern (kept t:thing) thing)\n"),
        ("c", "(rust c)\n# t.\n(extern (lit t:l.a.thing) l.a.light)\n"),
        ("d", "(import std.num)\n(rust d)\n# n.\n(extern (alone n:num) num)\n"),
    ]
}

#[test]
fn a_source_is_read_by_the_import_that_reaches_it() {
    let after = |program: &str| with(&sources(), || Ok((read(program), those_read(&ALL)))).unwrap();
    assert_eq!(after("(def (f n:num) n)"), ("(f n:num) num".into(), vec![]));
    assert_eq!(after("(import l.a)\n(def (f n:num) (things n))"), ("(f n:num) thing".into(), vec!["l.a"]));
    assert_eq!(after("(import @qualified l.b)\n(def (f t) (l.b.kept t))").1, ["l.a", "l.b"], "the source the imported one imports");
    let (sig, now) = after("(import l.c)\n(def (f t) (lit t))");
    assert_eq!((sig.as_str(), now), ("(f t:a.thing) a.light", vec!["l.a", "l.c"]), "the source the imported one names whole");
    let std = |program: &str| with(&[], || Ok((read(program), those_read(&["std.num", "std.text", "std.dict", "std.f64"])))).unwrap().1;
    assert_eq!(std("1"), ["std.num"]);
    assert_eq!(std("(import std.dict)\n1"), ["std.num", "std.dict"]);
}

#[test]
fn a_source_is_read_by_the_import_of_a_file() {
    let dir = std::env::temp_dir().join(format!("tenon_unread_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("uses.tn"), "(import l.b)\n(def (again t) (kept (kept t)))\n").unwrap();
    let got = with(&sources(), || {
        let mut p = Program::in_dir(&dir);
        p.read("(import uses)\n(def (f t) (again t))".to_string())?;
        let (c, _) = p.finish()?;
        Ok((c.signature("f").unwrap(), those_read(&ALL)))
    });
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(got.unwrap(), ("(f t:l.a.thing) l.a.thing".to_string(), vec!["l.a", "l.b"]));
}

#[test]
fn a_source_every_program_opens_is_read_with_what_it_needs() {
    let mut l = declared(&sources());
    l.opens("c");
    let got = installed_late(&[crate::tenon_std::library(), l], || Ok((those_read(&ALL), read("(def (f t) (lit t))"))));
    assert_eq!(got.unwrap(), (vec!["l.a", "l.c"], "(f t:a.thing) a.light".to_string()));
}

/// A notation, the type `@rust Option` and the traits of roles hold in a program that does not import their
/// sources.
#[test]
fn what_holds_in_every_program_is_read_at_the_start() {
    let both = [("w", "(rust w)\n# A pair.\n(foreign @written \"{_ ~ _}\" (both a b) obj)\n"), ("d", "# None.\n(rust d)\n")];
    let got = with(&both, || Ok((those_read(&["l.w", "l.d"]), read("(def (f x:{num ~ text}) x)"))));
    assert_eq!(got.unwrap(), (vec!["l.w"], "(f x:{num ~ text}) {num ~ text}".to_string()));
    let clash = |text: &str| with(&[("w", text)], || Ok(())).unwrap_err().report();
    assert_eq!(clash("# A row.\n(foreign @written \"[_]\" (row a) obj)"), "l/w.tn:2:10: @written \"[_]\" is declared on array and on row: one type has it");
    assert_eq!(clash("# M.\n(type @rust Option (maybe a) <no | yes: a>)"), "l/w.tn:2:7: @rust Option is declared on opt and on maybe: one type has it");
    assert_eq!(clash("(import std.num)\n(infix none 4 ==)\n# E.\n(trait @equality (same a) @pure (== x:a y:a) num)").split(": ").last(), Some("one trait has it"));
}

/// The names of sources not read, in the order of the sources, for hints.
#[test]
fn a_hint_knows_the_names_of_sources_not_read() {
    let hint = |program: &str| with(&sources(), || Ok((read(program), those_read(&ALL)))).unwrap();
    let (e, now) = hint("(things 3)");
    assert_eq!((e.as_str(), now), ("<source>:1:2: unknown name things; things is a.things, which this program does not import: (import l.a)", vec![]));
    assert_eq!(hint("(twice 3)").0, "<source>:1:2: unknown name twice; twice is a.twice, which this program does not import: (import l.a)");
    assert_eq!(hint("(alonee 3)").0, "<source>:1:2: unknown name alonee; did you mean alone?");
    assert_eq!(hint("(d.alone 3)").0, "<source>:1:2: no module d; this program does not import l.d: (import l.d)");
    let broken = [("a", "# n.\n(extern (things n:nosuch.t) n)"), ("b", "(extern (things")];
    let hint = with(&broken, || Ok(read("(things 3)"))).unwrap();
    assert_eq!(hint, "<source>:1:2: unknown name things; things is a.things, which this program does not import: (import l.a)");
}

#[test]
fn an_error_of_a_source_is_that_of_the_import_that_reads_it() {
    let sources = [
        ("bad", "(import std.num)\n(rust b)\n# f.\n(extern (bad_one x:nosuch.t) num)\n"),
        ("uses", "(import l.bad)\n(import l.good)\n(rust u)\n# f.\n(extern (used n:std.num.num) std.num.num)\n"),
        ("good", "(import std.num)\n(rust g)\n# f.\n(extern (fine n:num) num)\n"),
        ("open", "(rust o)\n# f.\n(extern (open n"),
        ("one", "(import l.two)\n"),
        ("two", "(import l.one)\n"),
        ("gone", "(import l.nosuch)\n"),
    ];
    with(&sources, || {
        assert_eq!(read("(def (f n:num) n)"), "(f n:num) num");
        let bad = "l/bad.tn:4:20: bad_one: unknown type nosuch.t; known: num f64 u8 u16 u32 u64 i8 i16 i32 f32, X?, [X], (A, B) and A->B, in x:nosuch.t";
        for _ in 0..2 {
            assert_eq!(read("(import l.bad)\n1"), bad);
            assert_eq!(read("(import l.uses)\n1"), bad, "the error of a source that the imported one imports");
        }
        assert_eq!(read("(import l.good)\n(def (f n) (fine n))"), "(f n:num) num");
        assert_eq!(read("(import l.open)\n1"), "l/open.tn:3:1: unclosed form: (extern (open n");
        assert_eq!(read("(import l.two)\n1"), "<source>:1:9: library l: import cycle: l.one -> l.two -> l.one");
        assert_eq!(read("(import l.gone)\n1"), "l/gone.tn:1:9: import l.nosuch: no source is registered as l.nosuch; a registered source imports only registered sources");
        Ok(())
    })
    .unwrap();
}

fn twice(n: i64) -> i64 {
    n * 2
}

/// What is registered is checked against a source as it is read, and what fits no source once all of the
/// library are read.
#[test]
fn code_is_checked_as_its_source_is_read() {
    let path = "(import std.num)\n(rust crate::tests::unread)\n";
    let library = |a: &str, b: &str, code: &[&'static str]| {
        let mut l = Library::new("l");
        l.source("a", format!("{path}{a}").leak(), "").source("b", format!("{path}{b}").leak(), "");
        code.iter().for_each(|n| _ = l.typed(n, crate::typed!(twice)));
        l
    };
    let errors = |l: Library| installed_late(&[crate::tenon_std::library(), l], || Ok([read("(import l.a)\n1"), read("(import l.b)\n1")])).unwrap();
    let f = "# n twice.\n(extern @pure (twice n:num) num)\n";
    assert_eq!(errors(library(f, f, &["a.twice", "b.twice"])), ["", ""]);
    assert_eq!(errors(library(f, f, &["a.twice"])), ["", "<source>:1:9: library l: extern l.b.twice has no code: register it"]);
    assert_eq!(errors(library(f, "", &["a.twice", "b.twice"])), ["", "<source>:1:9: library l: the code of l.b.twice is registered, and its sources declare no extern l.b.twice"]);
    assert_eq!(errors(library(f, "", &["a.twice", "c.twice"])), ["", "<source>:1:9: library l: the code of l.c.twice is registered, and its sources declare no extern l.c.twice"]);
    let text = "# n.\n(extern @pure (twice n:f64) f64)\n";
    assert_eq!(errors(library(f, text, &["a.twice", "b.twice"])), ["", "l/b.tn:4:1: (extern @pure (l.b.twice n:f64) f64): tenon_lang::tests::unread::twice (fn(i64) -> i64) takes a word as parameter 1"]);
    let table = "# A table.\n(foreign @rust Table table obj)\n";
    let types = |a: &str, b: &str, name: &'static str| {
        let mut l = library(a, b, &[]);
        l.carried::<super::table::Table>(name, "Table", crate::Carrier::Obj);
        errors(l)
    };
    assert_eq!(types(table, "", "table"), ["", ""]);
    assert_eq!(types("", "", "table"), ["", "<source>:1:9: library l: Table (table) is registered for the foreign type table, which its sources do not declare"]);
    assert_eq!(types(table, table, "table"), ["", "<source>:1:9: library l: Table (table) names the foreign types l.a.table and l.b.table: register it with its source, a.table or b.table"]);
    assert_eq!(types(table, table, "b.table"), ["<source>:1:9: library l: the foreign type l.a.table has no Rust type: register it (Library::foreign)", ""]);
}

/// An error of a source names things as outside any program, not as the program that imports it first.
#[test]
fn an_error_of_a_source_is_the_same_for_every_program() {
    let sources = [("a", A), ("b", "(import l.a)\n(rust b)\n# t.\n(extern (same x:a) a where a: plain)\n# Plain.\n(trait (plain a) (is x:a) light)\n")];
    let e = |program: &str| with(&sources, || Ok(read(program))).unwrap();
    assert_eq!(e("(import l.b)\n1"), e("(import l.a)\n(import @qualified l.b)\n1"));
    assert!(e("(import l.b)\n1").contains("trait l.b.plain declares no Rust trait"));
}

/// A library's listing reads the source it lists.
#[test]
fn a_listing_reads_its_source() {
    let got = with(&sources(), || {
        let mut p = Program::new();
        p.read("1")?;
        let (c, _) = p.finish()?;
        let n = installed().modules().len();
        Ok((n, those_read(&ALL), installed().module_listing("l.d", &c), those_read(&ALL), crate::ir::module_types(crate::Sym::of("l.a")).len(), those_read(&ALL)))
    });
    assert_eq!(got.unwrap(), (14, vec![], "# n.\n(extern (d.alone n:num) num)\n".into(), vec!["l.d"], 1, vec!["l.a", "l.d"]));
    let ids = with(&[("bad", "# f.\n(extern (f x:nosuch.t) x)"), ("d", sources()[3].1)], || {
        read("(import l.d)\n1");
        Ok(installed().builtins().iter().enumerate().all(|(i, b)| b.id == i && b.sig.module != "l.bad"))
    });
    assert!(ids.unwrap());
}

/// Two modules every program opens are as near: junctions of the same types overlap, until a program closes one.
#[test]
fn a_library_opens_a_junction_std_opens_too() {
    let e = |program: &str| {
        let mut l = declared(&[("a", "(def @export @junction (apply step x) (step x))\n")]);
        l.opens("a");
        installed_late(&[crate::tenon_std::library(), l], || Ok(read(program))).unwrap()
    };
    let or = "keep one, or write (import @qualified std.flow) or (import @qualified l.a) in program";
    assert!(e("1").ends_with(&format!("both take a step a->b on a; {or}")), "{}", e("1"));
    for closed in ["std.flow", "l.a"] {
        assert_eq!(e(&format!("(import @qualified {closed})\n(def (f n:num) n |> id)")), "(f n:num) num");
    }
}
