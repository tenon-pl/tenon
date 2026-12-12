//! A registered source opens only the modules it imports: not those every program opens, and so
//! not their junctions either. A process installs one set of libraries, so these tests are a
//! binary of their own.

#![forbid(unsafe_code)]

use tenon_lang::{Library, Options, Program, execute, typed};

const J: &str = "\
# The module j: a junction and a function, opened by every program.

(import num)

(def @junction (apply step x) (step x))

# n plus one.
(def (inc n:num) n + 1)
";

const NAMED: &str = "\
# The module named: j's inc by its full name, without importing j.

(import num)

(def (go n:num) (j.inc n))
";

const PIPED: &str = "\
# The module piped: a step that needs a junction, without importing j.

(import num)

(def (go n:num) n |> j.inc)
";

const OPENED: &str = "\
# The module opened: the same step, importing j.

(import num)
(import j)

(def (go n:num) n |> inc)
";

const SHORT: &str = "\
# The module short: j's inc by its short name, without importing j.

(import num)

(def (go n:num) (inc n))
";

const UNREGISTERED: &str = "\
# The module unregistered: an import of no registered source.

(import nosuch)
";

const ONE: &str = "\
# The module one, which imports two.

(import two)
";

const TWO: &str = "\
# The module two, which imports one.

(import one)
";

const SHAPES: &str = "\
# The module geo.shapes: a registered name with a '.'.

(import num)

(rust crate::lib)

# n twice.
(extern @pure (twice n:num) num)

# The area of a square of side n.
(def (area n:num) n * n)
";

mod lib {
    pub fn twice(n: u64) -> u64 {
        n * 2
    }
}

fn install() {
    let mut l = Library::new("opens");
    for (m, text) in [("j", J), ("named", NAMED), ("piped", PIPED), ("opened", OPENED), ("short", SHORT), ("unregistered", UNREGISTERED), ("one", ONE), ("two", TWO), ("geo.shapes", SHAPES)] {
        l.source(m, text, "a test");
    }
    l.opens("j");
    l.typed("geo.shapes.twice", typed!(lib::twice));
    tenon_lang::install(vec![tenon_std::library(), l]).unwrap_or_else(|e| panic!("{e}"));
}

/// The value the program `source` gives, as its `show` writes it, or its error.
fn run(source: &str) -> Result<String, String> {
    install();
    let mut p = Program::new();
    p.read(source.to_string()).map_err(|e| e.to_string())?;
    let (c, _) = p.finish().map_err(|e| e.to_string())?;
    execute(&c, &Options::default()).map(|r| r.written.unwrap_or_default()).map_err(|e| e.to_string())
}

#[test]
fn a_program_opens_what_every_program_opens() {
    assert_eq!(run("3 |> inc"), Ok("4".into()));
}

#[test]
fn a_registered_source_sees_what_it_imports() {
    assert_eq!(run("(import opened)\n(go 3)"), Ok("4".into()));
    assert_eq!(run("(import named)\n(go 3)"), Ok("4".into()));
}

#[test]
fn a_registered_source_opens_nothing_it_does_not_import() {
    let e = run("(import short)\n(go 3)").unwrap_err();
    assert!(e.starts_with("short: ") && e.contains("unknown name inc"), "{e}");
    let e = run("(import piped)\n(go 3)").unwrap_err();
    assert!(e.ends_with("num->num has no show: function values have no impls"), "without j's junction, which every program opens, go gives j.inc as a value: {e}");
}

#[test]
fn a_registered_source_imports_registered_sources_only_and_in_no_cycle() {
    let e = run("(import unregistered)").unwrap_err();
    assert_eq!(e, "unregistered: line 3: import nosuch: no source is registered as nosuch; a registered source imports only registered sources");
    let e = run("(import one)").unwrap_err();
    assert!(e.ends_with("import cycle: one -> two -> one"), "{e}");
}

#[test]
fn a_registered_name_may_hold_a_dot() {
    assert_eq!(run("(import geo.shapes)\n((area 3), (twice 4), (geo.shapes.area 2), (geo.shapes.twice 1))"), Ok("(9, 8, 4, 2)".into()));
    let e = run("(import @qualified geo.shapes)\n(area 3)").unwrap_err();
    assert_eq!(e, "unknown name area; area is not opened: write geo.shapes.area");
}

/// What `check` reports on a library whose source `m` is `source`, the code of `m.one` the
/// function `lib::twice`.
fn checked(source: &'static str) -> String {
    install();
    let mut l = Library::new("t");
    l.source("m", source, "a test");
    l.typed("m.one", typed!(lib::twice));
    tenon_lang::check(&[l]).err().map_or_else(|| "fits".into(), |e| e.to_string())
}

#[test]
fn a_declaration_sees_the_types_and_traits_its_source_imports() {
    assert_eq!(checked("(import num)\n(rust crate::lib)\n# n twice.\n(extern @pure @rust crate::lib::twice (one n:num) num)\n"), "fits");
    assert_eq!(checked("(rust crate::lib)\n# n twice.\n(extern @pure @rust crate::lib::twice (one n:num.num) num.num)\n"), "fits");
    let e = checked("(rust crate::lib)\n# n twice.\n(extern @pure @rust crate::lib::twice (one n:num) num)\n");
    assert!(e.starts_with("(extern @pure (m.one n:a) a): "), "num names no type there, so it is a type variable: {e}");
    let e = checked("(rust crate::lib)\n# n.\n(extern @pure @rust crate::lib::twice (one n:a) a where a: eq)\n");
    assert_eq!(e, "the source of m: line 3: one: unknown trait eq");
    let e = checked("(import num)\n(rust crate::lib)\n# n.\n(extern @pure @rust crate::lib::twice (one n:a) a where a: eq)\n");
    assert!(e.contains(" takes 0 dictionaries "), "eq is seen: {e}");
}
