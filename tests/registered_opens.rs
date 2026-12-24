//! A registered source opens only the modules it imports: not those every program opens, and so
//! not their junctions either. A process installs one set of libraries, so these tests are a
//! binary of their own.

#![forbid(unsafe_code)]

use tenon_lang::{Library, Options, Program, execute, typed};

const J: &str = "\
# The module j: a junction and a function, opened by every program.

(import std.num)
(import std.io)
(import std.list)

(def @export @junction (map step l) (list.map step l))

# The text of n, where one is taken.
(def @convert (worded n:num) (show n))

# The text t as it is.
(def (said t:text) t)

# The text of 3.
(def (three) (said 3))

# n plus one.
(def (inc n:num) n + 1)
";

const NAMED: &str = "\
# The module named: j's inc by its full name, without importing j.

(import std.num)

(def (go n:num) (opens.j.inc n))
";

const PIPED: &str = "\
# The module piped: a step that needs a junction, without importing j.

(import std.num)

(def (go n:num) n |> opens.j.inc)
";

const OPENED: &str = "\
# The module opened: the same step, importing j and std.flow.

(import std.num)
(import std.flow)
(import opens.j)

(def (go n:num) n |> inc)
";

const SHORT: &str = "\
# The module short: j's inc by its short name, without importing j.

(import std.num)

(def (go n:num) (inc n))
";

const SHAPES: &str = "\
# The module opens.geo.shapes: a source's name with a '.'.

(import std.num)

(rust crate::lib)

# n twice.
(extern @pure (twice n:num) num)

# The area of a square of side n.
(def (area n:num) n * n)
";

const HALF_NUM: &str = "\
# The module ka: half of a number, beside kb's half of a list.

(import std.num)

# n halved.
(def (half n:num) n / 2)

# n as it is, its type not written.
(def (loose n) n)
";

const HALF_LIST: &str = "\
# The module kb: half of a list.

(import std.num)
(import std.list)

# The number of elements of l.
(def (half l:[num]) (list.length l))

# n as it is.
(def (loose n:num) n)
";

const OPS: &str = "\
# The module ops: operators of names num has too, declared here, since it does not import num.

(rust crate::lib)

(infix right 5 ^ >>)
(prefix 7 ~)

# n twice.
(extern @prefix @pure @rust crate::lib::twice (~ n:std.num.num) std.num.num)

# a - b.
(def (^ a:std.num.num b:std.num.num) a std.num.- b)

# a - b, then twice.
(def (>> a:std.num.num b:std.num.num) ~(a ^ b))
";

const OPS_NUM: &str = "\
# The module ops_num: an operator of a name num declares, importing num.

(import std.num)

(infix left 5 ^)
";

const DIRECT: &str = "\
# The module direct: operators that are externs, over values that are no numbers of one kind.

(import std.num)
(import std.io)

(rust crate::lib)

(infix left 5 <+> <+.> <%> <%.>)
(prefix 7 <+> <+.>)

# a, then b.
(extern @rust crate::lib::join (<+> a:text b:text) text)
# a, then a.
(extern @prefix @rust crate::lib::doubled (<+> a:text) text)
# a, then b, registered as glue.
(extern @rust crate::lib::join (<+.> a:text b:text) text)
# a, then a, registered as glue.
(extern @prefix @rust crate::lib::doubled (<+.> a:text) text)
# a * b.
(extern @rust crate::lib::product (<%> a:f64 b:f64) f64)
# a * b of numbers, registered as glue that may fail.
(extern @rust crate::lib::positive_product (<%.> a:num b:num) num)
";

mod lib {
    use tenon_lang::Error;

    pub fn twice(n: i64) -> i64 {
        n * 2
    }

    pub fn join(a: &str, b: &str) -> String {
        format!("{a}{b}")
    }

    pub fn doubled(a: &str) -> String {
        join(a, a)
    }

    pub fn product(a: f64, b: f64) -> f64 {
        a * b
    }

    pub fn positive_product(a: i64, b: i64) -> Result<i64, Error> {
        match a * b {
            n if n > 0 => Ok(n),
            n => Err(Error::new(format!("{n} is not positive"))),
        }
    }
}

fn install() {
    let mut l = Library::new("opens");
    for (m, text) in [("j", J), ("named", NAMED), ("piped", PIPED), ("opened", OPENED), ("short", SHORT), ("ops_num", OPS_NUM), ("geo.shapes", SHAPES), ("ka", HALF_NUM), ("kb", HALF_LIST), ("ops", OPS), ("direct", DIRECT)] {
        l.source(m, text, "a test");
    }
    l.opens("j");
    l.typed("geo.shapes.twice", typed!(lib::twice));
    l.typed("@prefix ops.~", typed!(lib::twice));
    l.typed("direct.<+>", typed!(lib::join));
    l.typed("@prefix direct.<+>", typed!(lib::doubled));
    l.glue("direct.<+.>", typed!(lib::join));
    l.glue("@prefix direct.<+.>", typed!(lib::doubled));
    l.typed("direct.<%>", typed!(lib::product));
    l.glue("direct.<%.>", typed!(lib::positive_product));
    tenon_lang::install(vec![tenon_std::library(), l]).unwrap_or_else(|e| panic!("{e}"));
}

/// The error the program `source` gives, as `tenon` writes it.
fn positioned(source: &str) -> String {
    install();
    let mut p = Program::new();
    p.read(source.to_string()).and_then(|_| p.finish()).err().map(|e| e.report()).unwrap_or_default()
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
    assert_eq!(run("[3] |> inc"), Ok("[4]".into()));
}

#[test]
fn a_module_every_program_opens_gives_what_it_exports() {
    assert_eq!(run("(three)"), Ok("3".into()));
    let e = run("(said 3)").unwrap_err();
    assert_eq!(e, "said takes t:text; 3 gives num, not a text; @convert j.worded would fit, but opens.j does not export it: write @export on it");
    assert_eq!(run("(def @convert (word n:num) \"own\")\n(said 3)"), Ok("own".into()));
}

#[test]
fn a_registered_source_sees_what_it_imports() {
    assert_eq!(run("(import opens.opened)\n(go 3)"), Ok("4".into()));
    assert_eq!(run("(import opens.named)\n(go 3)"), Ok("4".into()));
}

#[test]
fn a_registered_source_opens_nothing_it_does_not_import() {
    let e = run("(import opens.short)\n(go 3)").unwrap_err();
    assert!(e.contains("unknown name inc"), "{e}");
    let e = positioned("(import opens.short)\n(go 3)");
    assert!(e.starts_with("opens/short.tn:"), "the position of the error in the source of short, named by its library: {e}");
    let e = run("(import opens.piped)\n(go 3)").unwrap_err();
    assert!(e.contains("j.inc takes n:num; the value before it, a num, fits, but no @junction here hands it on"), "the junction of std.flow, which every program opens, hands j.inc no value in go: {e}");
}

/// What `check` reports on a library `t` of the sources `sources`, with no code.
fn declared(sources: &[(&'static str, &'static str)]) -> String {
    install();
    let mut l = Library::declared("t");
    for (m, text) in sources {
        l.source(m, text, "a test");
    }
    tenon_lang::check(&[l]).err().map_or_else(|| "fits".into(), |e| e.report())
}

#[test]
fn a_registered_source_imports_registered_sources_only() {
    assert_eq!(declared(&[("a", "(import t.b)\n(import opens.j)\n"), ("b", "(import std.num)\n"), ("c", "(import t.a)\n(import t.b)\n")]), "fits");
    let none = "no source is registered as nosuch; a registered source imports only registered sources";
    assert_eq!(declared(&[("a", "\n(import nosuch)\n")]), format!("t/a.tn:2:9: import nosuch: {none}"));
    assert_eq!(declared(&[("a", "(import @qualified nosuch)\n")]), format!("t/a.tn:1:20: import nosuch: {none}"));
    let whole = "an import writes the whole name of a module";
    assert_eq!(declared(&[("a", "(import num)\n")]), format!("t/a.tn:1:9: import num: no source is registered as num; {whole}: (import std.num)"));
    assert_eq!(declared(&[("a", "(import @qualified b)\n"), ("b", "")]), format!("t/a.tn:1:20: import b: no source is registered as b; {whole}: (import t.b)"));
    assert_eq!(declared(&[("a", "(import j)\n"), ("x.j", "")]), format!("t/a.tn:1:9: import j: no source is registered as j; {whole}: (import opens.j) or (import t.x.j)"));
    assert_eq!(declared(&[("a", "(import sys)\n")]), format!("t/a.tn:1:9: import sys: no source is registered as sys; {whole}: (import std.sys)"));
    assert_eq!(declared(&[("a", "(import \"b.tn\")\n")]), "t/a.tn:1:9: expected (import MODULE), @qualified after import: (import \"b.tn\")");
}

/// The module of a source is named by its library, which may have a name of several parts, and then the source;
/// the source of the library's own name is named by it alone.
#[test]
fn a_library_names_the_modules_of_its_sources() {
    install();
    let library = |name: &'static str, sources: &[(&'static str, &'static str)]| {
        let mut l = Library::declared(name);
        for (m, text) in sources {
            l.source(m, text, "a test");
        }
        l
    };
    let check = |libs: &[Library]| tenon_lang::check(libs).err().map_or_else(|| "fits".into(), |e| e.report());
    let used = "(import u.v)\n(import u.v.w)\n(import t)\n(import t.x)\n";
    let of_u = || library("u.v", &[("u.v", ""), ("w", "")]);
    assert_eq!(check(&[of_u(), library("t", &[("t", ""), ("x", ""), ("uses", used)])]), "fits");
    assert_eq!(check(&[library("u.v", &[("u.v", "(import x)\n")])]), "u/v.tn:1:9: import x: no source is registered as x; a registered source imports only registered sources");
    assert_eq!(check(&[library("u.v", &[("w", "(import x)\n")])]), "u/v/w.tn:1:9: import x: no source is registered as x; a registered source imports only registered sources");
    assert_eq!(check(&[of_u(), library("u", &[("v.w", "")])]), "library u: module u.v.w has two sources");
    assert_eq!(check(&[library("my-lib", &[("a", "")])]), "library my-lib: module my-lib.a: a module's name is names joined by '.', and my-lib has '-'");
}

#[test]
fn registered_sources_import_each_other_in_no_cycle() {
    assert_eq!(declared(&[("a", "(import t.a)\n")]), "library t: import cycle: t.a -> t.a");
    assert_eq!(declared(&[("z", "(import t.one)\n"), ("one", "(import t.two)\n"), ("two", "(import @qualified t.one)\n")]), "library t: import cycle: t.one -> t.two -> t.one");
}

#[test]
fn a_registered_name_may_hold_a_dot() {
    assert_eq!(run("(import opens.geo.shapes)\n((area 3), (twice 4), (geo.shapes.area 2), (geo.shapes.twice 1))"), Ok("(9, 8, 4, 2)".into()));
    let e = run("(import @qualified opens.geo.shapes)\n(area 3)").unwrap_err();
    assert_eq!(e, "unknown name area; area is not opened: write shapes.area");
}

/// Registered sources with functions of one name install; the types choose among them at each use
/// (docs/evaluation.md section 3.7), and one with a parameter of no written type is an error at a use.
#[test]
fn functions_of_one_name_in_registered_sources_are_chosen_at_each_use() {
    assert_eq!(run("(import opens.ka)\n(import opens.kb)\n((half 8), (half [1, 2, 3]))"), Ok("(4, 3)".into()));
    let e = run("(import opens.ka)\n(import opens.kb)\n(loose 1)").unwrap_err();
    assert_eq!(e, "loose is ka.loose and kb.loose; ka.loose has a parameter with no written type (n), so the types do not choose between them: write the full name, or the type of n in opens.ka");
}

/// A source that does not import num declares operators of num's names; they are written with the
/// module, beside num's, and opening the module is an error (docs/modules.md section 7).
#[test]
fn a_registered_source_declares_operators_of_nums_names() {
    let used = "(import @qualified opens.ops)\n((9 ops.^ 5 ops.^ 1), (9 ^ 5 ^ 1), (9 ops.>> 2), (9 >> 2), (ops.~4), ~4)";
    assert_eq!(run(used), Ok("(5, 13, 14, 2, 8, -5)".into()));
    let e = run("(import opens.ops)\n1").unwrap_err();
    assert_eq!(e, "^ is declared infix twice here: std.num (infix left 5) and opens.ops (infix right 5)");
    let e = run("(import @qualified opens.ops_num)\n1").unwrap_err();
    assert_eq!(e, "^ is declared infix twice here: std.num (infix left 5) and opens.ops_num (infix left 5)");
}

/// An operator declared `extern` is given its operands, registered by `typed` or `glue`.
#[test]
fn a_registered_operator_takes_operands_of_any_kind() {
    let run = |e: &str| run(&format!("(import opens.direct)\n{e}"));
    assert_eq!(run("(\"a\" <+> \"b\" <+> \"c\", <+>\"d\")"), Ok("(abc, dd)".into()));
    assert_eq!(run("(\"a\" <+.> \"b\" <+.> \"c\", <+.>\"d\")"), Ok("(abc, dd)".into()));
    assert_eq!(run("(1.5 <%> 2.0, 2 <%.> 3)"), Ok("(3.0, 6)".into()));
    assert_eq!(run("0 <%.> 3"), Err("0 is not positive".into()));
}

/// What `check` reports on a library whose source `m` is `source`, the code of `m.one` the
/// function `lib::twice`.
fn checked(source: &'static str) -> String {
    install();
    let mut l = Library::new("t");
    l.source("m", source, "a test");
    l.typed("m.one", typed!(lib::twice));
    tenon_lang::check(&[l]).err().map_or_else(|| "fits".into(), |e| e.report())
}

#[test]
fn a_declaration_sees_the_types_and_traits_its_source_imports() {
    assert_eq!(checked("(import std.num)\n(rust crate::lib)\n# n twice.\n(extern @pure @rust crate::lib::twice (one n:num) num)\n"), "fits");
    assert_eq!(checked("(rust crate::lib)\n# n twice.\n(extern @pure @rust crate::lib::twice (one n:std.num.num) std.num.num)\n"), "fits");
    let e = checked("(rust crate::lib)\n# n twice.\n(extern @pure @rust crate::lib::twice (one n:num) num)\n");
    assert!(e.starts_with("t/m.tn:3:1: (extern @pure (t.m.one n:a) a): "), "num names no type there, so it is a type variable: {e}");
    let e = checked("(rust crate::lib)\n# n.\n(extern @pure @rust crate::lib::twice (one n:a) a where a: eq)\n");
    assert_eq!(e, "t/m.tn:3:60: one: unknown trait eq");
    let e = checked("(import std.num)\n(rust crate::lib)\n# n.\n(extern @pure @rust crate::lib::twice (one n:a) a where a: eq)\n");
    assert!(e.contains(" takes 0 dictionaries "), "eq is seen: {e}");
}
