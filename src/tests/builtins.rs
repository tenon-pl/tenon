use crate::Library;
use crate::host::builtins::*;
use crate::typed;
use crate::types::Ty;

/// The imports the sources of these tests start with.
const OPENS: &str = "(import std.num)\n(import std.io)\n";

/// The declarations of `text` after `OPENS` (`builtins::parse`).
fn parse(text: &str, module: &'static str) -> Result<Vec<crate::Sig>, String> {
    crate::host::builtins::parse(format!("{OPENS}{text}").leak(), module)
}

fn get(name: &str) -> Option<SigOf> {
    crate::host::builtins::get(crate::sym::Full::of_text(name))
}

#[test]
fn declarations() {
    super::install();
    let s = get("if").unwrap();
    assert_eq!(s.to_string(), "(if c:a->num p:a->b q:a->b x:a) b");
    assert_eq!(s.decl(), "(extern (if c:a->num @tail p:a->b @tail q:a->b x:a) b)");
    assert_eq!(get("same").unwrap().decl(), "(extern @pure (same r:a? x:a?) num where a: eq)");
    assert_eq!(get("first").unwrap().decl(), "(extern (first p:[a]->[a]... l:[a]) [a] where a: eq)");
    assert_eq!(get("union").unwrap().decl(), "(extern @pure (union p:[a]->[b]... l:[a]) [b])");
    assert_eq!(s.arity(), "4 arguments; |> gives the last");
    assert_eq!(get("id").unwrap().arity(), "1 argument; |> gives the last");
    assert_eq!(get("print").unwrap().to_string(), "(print x:a...) where a: show");
    assert_eq!(get("print").unwrap().each(), Some(0));
    assert_eq!(get("union").unwrap().each(), None);
    assert!(get("assert").unwrap().gives_nothing());
    assert!(get("load").is_none() && get("main").is_none());
    assert!(get(&crate::parse::lexer::prefix_sym(crate::sym::Sym::of("!"))).unwrap().is_op() && get("!").is_none() && get("&&").is_none());
    assert_eq!(all().iter().filter(|s| s.is_op()).map(|s| s.to_string()).collect::<Vec<_>>(), ["@prefix (! a:num) num"]);
    assert_eq!(get("std.num.==").unwrap().to_string(), "(== x:a y:a) num where a: eq");
    assert!(all().iter().all(|s| !s.doc.is_empty()));
    let ok = "# The input.\n(extern (x g:[text]) [text])\n\n# Two lines\n# The second describes it.\n(extern (y n:text\n  t:text) text?)";
    let sigs = parse(ok, "").unwrap();
    assert_eq!(&*sigs[1].doc, "The second describes it.");
    assert_eq!(sigs[1].decl(), "(extern (y n:text t:text) text?)");
    let pure = parse("# Pure.\n(extern @pure (z l:[a]) [a] where a: eq)", "").unwrap();
    assert_eq!(pure[0].decl(), "(extern @pure (z l:[a]) [a] where a: eq)");
    let at = parse("# At the call.\n(extern @at @pure (z n:num) num)", "").unwrap();
    assert!(at[0].at && at[0].pure && !pure[0].at, "@at is read with @pure");
    assert_eq!(at[0].decl(), "(extern @at @pure (z n:num) num)");
    let named = parse("# Any names.\n(extern @pure (z n:key m:(table.table key elem) l:[elem]) [key] where elem: eq)", "").unwrap();
    assert_eq!(named[0].decl(), "(extern @pure (z n:a m:(table a b) l:[b]) [a] where b: eq)", "a name that names no type is a type variable; outside a program every type name is short");
    let e = parse("# Not seen.\n(extern (z m:(table key elem)) num)", "").unwrap_err();
    assert!(e.contains("unknown type (table key elem)"), "a foreign type of a module the source does not open is no type: {e}");
    let tuples = parse("# A tuple.\n(extern (z lims:(num, (num, [text]->[text])) g:[text]) ([text], num))", "").unwrap();
    assert_eq!(tuples[0].decl(), "(extern (z lims:(num, (num, [text]->[text])) g:[text]) ([text], num))");
    let infix = parse("(infix left 5 +)\n# a\n(extern (+ a:num b:num) num)", "m").unwrap();
    assert!(infix[0].is_op() && infix[0].last.is_none());
    for (bad, msg) in [
        ("(extern (x g:[text]) [text])", "no description"),
        ("# a\n(extern (x g:[text]) [text])\n# b\n(extern (x g:[text]) [text])", "declared twice"),
        ("# a\n(extern (x p:[text]->[text]) [text])", "the last parameter p:[text]->[text] is a value"),
        ("# a\n(extern (x n:num... g:[text]) [text])", "only function parameters take ..."),
        ("# a\n(extern (x g:[text]) [text] where a: eq)", "x: a in where is no type variable of its signature"),
        ("# a\n(extern (x n:num.int g:[text]) [text])", "unknown type num.int"),
        ("# a\n(extern @kept (x g:[text]) [text])", "unknown attribute @kept; known: @at @pure @prefix @rust"),
        ("# a\n(extern @uncounted (x g:[text]) [text])", "unknown attribute @uncounted"),
        ("# a\n(extern @switch (x g:[text]) [text])", "unknown attribute @switch"),
        ("# a\n(extern (x g:[text]) [text]", "unclosed"),
        ("(infix left 5 +)\n# a\n(extern @timed (+ a:num b:num) num)", "unknown attribute @timed; known: @at @pure @prefix @rust"),
        ("# a\n(extern @pipe (x g:[text]) [text])", "unknown attribute"),
        ("# a\n(extern (x f:text->num))", "a function without a result takes values and a last x:a..."),
        ("(infix left 5 +)\n# a\n(extern (+ a:num b:num...) num)", "+: an operator declared extern takes values, each written once"),
        ("(infix left 2 &&)\n# a\n(extern (&& a:num b:a->num) num)", "an operator declared extern takes values"),
        ("# a\n(extern (+ a:num b:num) num)", "+: no (infix ...) of module m declares + before it; a function with an operator name needs one"),
        ("# a\n(extern (+ a:num b:num) num)\n(infix left 5 +)", "+: no (infix ...) of module m declares + before it"),
        ("(prefix 7 -)\n# a\n(extern (- a:num) num)", "-: no (infix ...) of module m declares - before it; a function with an operator name needs one; it is declared prefix: write @prefix"),
        ("(infix left 5 -)\n# a\n(extern @prefix (- a:num b:num) num)", "@prefix -: no (prefix ...) of module m declares - before it; a function with an operator name needs one; it is declared infix: write it without @prefix"),
        ("(infix left 5 -)\n# a\n(extern (- a:num) num)", "-: an infix operator takes two operands; one written before its operand is @prefix"),
        ("(prefix 7 -)\n# a\n(extern @prefix (- a:num b:num) num)", "@prefix -: a prefix operator takes one operand"),
        ("(prefix 7 -)\n# a\n(extern @prefix @pure (- @signed a:b) num)", "@signed a: only the operand of a prefix operator, of a foreign type, is @signed"),
        ("# a\n(extern @pure (f @signed a:num) num)", "f: @signed a: only the operand of a prefix operator, of a foreign type, is @signed"),
        ("(infix left 5 -)\n# a\n(extern @pure (- a:num @signed b:num) num)", "-: @signed b: only the operand of a prefix operator, of a foreign type, is @signed"),
        ("# a\n(extern (f @nonzero p:num->num x:num) num)", "f: @nonzero p: only a value parameter is @nonzero, and p is a function"),
        ("# a\n(extern (f @nonzero @signed x:num) num)", "f: @nonzero @signed x: a parameter has one of them"),
        ("# a\n(extern @pure (f @literal s) txt)", "f: unknown type txt: the type of a literal has no type variables; did you mean text?"),
        ("# a\n(extern @pure (f @literal s) [a])", "f: unknown type a: the type of a literal has no type variables"),
        ("(prefix 7 -)\n# a\n(extern @prefix @pure (- @literal a) num)", "a function with a @literal parameter is @pure, takes that one parameter and gives a value"),
    ] {
        let e = parse(bad, "m").unwrap_err();
        assert!(e.contains(msg), "{bad}: {e}");
    }
}

#[test]
fn condition_signatures() {
    super::install();
    let ty = |f: &str| get(f).unwrap().params[0].ty.clone();
    for f in ["filter", "any", "all", "if"] {
        assert_eq!(ty(f), Ty::func(Ty::Var(0), Ty::parse("num").unwrap()), "{f}");
    }
    assert_eq!(get("filter").unwrap().arity(), "2 arguments; |> gives the last");
    let sigs = parse("# a\n(extern (x c:text->num p:[text]->[text]... g:[text]) [text])", "").unwrap();
    assert_eq!(sigs[0].to_string(), "(x c:text->num p:[text]->[text]... g:[text]) [text]");
    assert_eq!(parse("# a\n(extern (x c:text->num... g:[text]) [text])", "").unwrap()[0].to_string(), "(x c:text->num... g:[text]) [text]");
    assert_eq!(parse("# a\n(extern (x f:text->text g:[text]) [text])", "").unwrap()[0].to_string(), "(x f:text->text g:[text]) [text]");
    let fits = |a: &str, b: &str| crate::sema::solve::fits(&Ty::parse(a).unwrap(), &Ty::parse(b).unwrap());
    assert!(!fits("text->text", "[text]->[text]") && !fits("text->num", "[text]->num") && !fits("[text]->[text]", "text->text"));
    for (bad, msg) in [
        ("# a\n(extern (x g:[text]) num.any)", "unknown type num.any"),
        ("# a\n(extern @eq (x g:[a]) [a])", "unknown attribute @eq; known: @at @pure @prefix @rust"),
        ("# a\n(extern (x g:[a]) [a] where a: eqq)", "x: unknown trait eqq"),
        ("# a\n(extern (x y:a... n:num))", "a function without a result takes values and a last x:a... of a type of its own"),
    ] {
        let e = parse(bad, "").unwrap_err();
        assert!(e.contains(msg), "{bad}: {e}");
    }
}

#[test]
fn the_installed_libraries_pass_the_checks_and_install_once() {
    super::install();
    crate::check(&[super::table::library()]).unwrap();
    crate::install(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    let e = crate::install(vec![crate::tenon_std::library()]).unwrap_err().to_string();
    assert_eq!(e, "the libraries std table are installed; std cannot be installed too");
}

/// The library `t` of the source of module `t1`, `text` after imports of num and io, given to
/// `f`.
fn lib(text: &'static str, f: impl FnOnce(&mut Library)) -> Library {
    let text: &'static str = format!("{OPENS}{text}").leak();
    let mut l = Library::new("t");
    l.source("t1", text, "a test");
    f(&mut l);
    l
}

/// What `check` reports on `libs`.
fn error(libs: &[Library]) -> String {
    super::install();
    crate::check(libs).unwrap_err().report()
}

const F: &str = "# f.\n(extern @pure (f x:num) num)";

fn word(x: i64) -> i64 {
    x
}

fn two_words(x: i64, y: i64) -> i64 {
    x + y
}

fn text_of(x: &str) -> i64 {
    x.len() as i64
}

fn word_text(x: i64) -> String {
    x.to_string()
}

fn unsigned(x: u64) -> i64 {
    x as i64
}

fn low(x: i64) -> u32 {
    x as u32
}

fn halves(x: Option<f32>) -> f64 {
    x.map_or(0.0, |x| x as f64 / 2.0)
}

#[test]
fn check_reports_a_source_not_split_into_items_at_its_place() {
    super::install();
    for (text, report) in [
        ("# f.\n(extern @pure (f x:num) num", "t/t1.tn:4:1: unclosed form: (extern @pure (f x:num) num"),
        ("# f.\n(extern @pure (f x:num) num))", "t/t1.tn:4:29: unexpected ): it closes no ("),
        ("(def (g x:num) x))", "t/t1.tn:3:18: unexpected ): it closes no ("),
        ("(import std.opt))", "t/t1.tn:3:17: unexpected ): it closes no ("),
        ("# f.\n(extern @rust \"a (f x:num) num)", "t/t1.tn:4:15: unclosed string: \"a (f x:num) num)"),
    ] {
        assert_eq!(crate::check(&[lib(text, |_| {})]).unwrap_err().report(), report);
    }
}

#[test]
fn install_reports_an_extern_without_code() {
    assert_eq!(error(&[lib(F, |_| {})]), "library t: extern t.t1.f has no code: register it");
    let method = "# a method\n(impl (show num) (extern @pure (show x:num) text))";
    let e = error(&[lib(method, |_| {})]);
    assert_eq!(e, "library t: extern t.t1.(show num).show has no code: register it");
}

#[test]
fn install_reports_code_without_an_extern() {
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(word)).typed("t1.g", typed!(word));
    })]);
    let no = "its sources declare no extern t.t1.g";
    assert_eq!(e, format!("library t: the code of t.t1.g is registered, and {no}"));
    let e = error(&[lib(F, |l| {
        l.typed("f", typed!(word));
    })]);
    assert_eq!(e, "library t: the code of f is registered, and its sources declare no extern f");
}

#[test]
fn install_reports_a_name_given_twice() {
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(word)).typed("t1.f", typed!(word));
    })]);
    assert_eq!(e, "library t: the code of t.t1.f is registered twice");
    let e = error(&[lib("# f.\n(extern (f x:num) num)\n# f.\n(extern (f y:num) num)", |l| {
        l.typed("t1.f", typed!(word));
    })]);
    assert_eq!(e, "t/t1.tn:6:1: t.t1.f is declared twice");
    let two = [lib(F, |l| {
        l.typed("t1.f", typed!(word));
    }), lib(F, |l| {
        l.typed("t1.f", typed!(word));
    })];
    assert_eq!(error(&two), "library t: module t.t1 has two sources");
}

#[test]
fn install_checks_the_code_of_an_operator_as_any_other() {
    const NOT: &str = "(rust crate::tests::builtins)\n(prefix 3 ~~)\n# not.\n(extern @prefix @pure @rust crate::tests::builtins::word (~~ a:num) num)";
    super::install();
    crate::check(&[lib(NOT, |l| {
        l.typed("@prefix t1.~~", typed!(word));
    })])
    .unwrap();
    let e = error(&[lib(NOT, |l| {
        l.typed("@prefix t1.~~", typed!(text_of));
    })]);
    assert!(e.ends_with("text_of (fn(&str) -> i64) takes a text as parameter 1"), "{e}");
    let e = error(&[lib(NOT, |l| {
        l.typed("t1.~~", typed!(word));
    })]);
    assert_eq!(e, "library t: the code of t.t1.~~ is registered, and its sources declare no extern t.t1.~~");
    let e = error(&[lib("(rust crate::tests::builtins)\n(prefix 3 ~)\n# not.\n(extern @prefix @pure (~ a:num) num)", |l| {
        l.typed("@prefix t1.~", typed!(word));
    })]);
    assert!(e.ends_with("extern @prefix ~: ~ is no Rust name: write @rust PATH"), "{e}");
    let e = error(&[lib("(rust crate::tests::builtins)\n(infix left 5 ~)\n# not.\n(extern @pure @rust crate::tests::builtins::word (~ a:num) num)", |l| {
        l.typed("t1.~", typed!(word));
    })]);
    assert!(e.ends_with("~: an infix operator takes two operands; one written before its operand is @prefix"), "{e}");
    let e = error(&[lib("(rust crate::tests::builtins)\n# not.\n(extern @pure @rust crate::tests::builtins::word (~ a:num b:num) num)", |l| {
        l.typed("t1.~", typed!(two_words));
    })]);
    assert!(e.ends_with("~: no (infix ...) of module t.t1 declares ~ before it; a function with an operator name needs one"), "{e}");
}

fn r#match(x: i64) -> i64 {
    x
}

#[test]
fn install_writes_a_rust_keyword_as_a_raw_identifier() {
    const MATCH: &str = "(rust crate::tests::builtins)\n# match.\n(extern @pure (match x:num) num)";
    super::install();
    crate::check(&[lib(MATCH, |l| {
        l.typed("t1.match", typed!(r#match));
    })])
    .unwrap();
    let e = error(&[lib(MATCH, |l| {
        l.typed("t1.match", typed!(word));
    })]);
    assert!(e.ends_with("declares the Rust path crate::tests::builtins::r#match"), "{e}");
    let e = error(&[lib("(rust crate::tests::builtins)\n# self.\n(extern @pure (self x:num) num)", |l| {
        l.typed("t1.self", typed!(word));
    })]);
    assert!(e.ends_with("extern self: self is a Rust keyword with no raw form r#self: write @rust PATH"), "{e}");
    let e = error(&[lib("(rust crate::tests::builtins)\n# A type.\n(foreign Self obj)", |_| {})]);
    assert!(e.ends_with("foreign Self: Self is a Rust keyword with no raw form r#Self: write @rust PATH"), "{e}");
    crate::check(&[lib("(rust crate::tests::builtins)\n# self.\n(extern @pure @rust crate::tests::builtins::word (self x:num) num)", |l| {
        l.typed("t1.self", typed!(word));
    })])
    .unwrap();
}

#[test]
fn install_reports_carriers_and_rust_types_that_do_not_fit() {
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(text_of));
    })]);
    assert_eq!(e, "t/t1.tn:4:1: (extern @pure (t.t1.f x:num) num): tenon_lang::tests::builtins::text_of (fn(&str) -> i64) takes a text as parameter 1");
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(two_words));
    })]);
    assert_eq!(e, "t/t1.tn:4:1: (extern @pure (t.t1.f x:num) num): tenon_lang::tests::builtins::two_words (fn(i64, i64) -> i64) takes 2 parameters");
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(word_text));
    })]);
    assert!(e.ends_with("gives a text"), "{e}");
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(unsigned));
    })]);
    assert_eq!(e, "t/t1.tn:4:1: (extern @pure (t.t1.f x:num) num): tenon_lang::tests::builtins::unsigned (fn(u64) -> i64) takes as parameter 1 u64 for num: num is i64");
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(low));
    })]);
    assert_eq!(e, "t/t1.tn:4:1: (extern @pure (t.t1.f x:num) num): tenon_lang::tests::builtins::low (fn(i64) -> u32) gives u32 for num: num is i64");
    let e = error(&[lib("(import std.f64)\n# f.\n(extern @pure (f x:f64?) f64)", |l| {
        l.typed("t1.f", typed!(halves));
    })]);
    assert!(e.ends_with("halves (fn(core::option::Option<f32>) -> f64) takes as parameter 1 f32 for f64: f64 is f64"), "{e}");
}

fn no_dictionary(l: crate::tenon_std::List<crate::Value>) -> crate::tenon_std::List<crate::Value> {
    l
}

#[test]
fn install_reports_dictionaries_that_do_not_fit() {
    let e = error(&[lib("(rust crate::tests::builtins)
# f.
(extern @pure (f l:[a]) [a] where a: eq)", |l| {
        l.typed("t1.f", typed!(no_dictionary));
    })]);
    assert!(e.starts_with("t/t1.tn:5:1: (extern @pure (t.t1.f l:[a]) [a] where a: eq): tenon_lang::tests::builtins::no_dictionary (") && e.ends_with(") takes 0 dictionaries right after the context; it takes one for each constraint of the declaration, 1"), "{e}");
}

#[test]
fn install_reports_foreign_types_without_their_rust_types() {
    let thing = "# A thing.\n(foreign thing obj)";
    let e = error(&[lib(thing, |_| {})]);
    assert_eq!(e, "library t: the foreign type t.t1.thing has no Rust type: register it (Library::foreign)");
    let e = error(&[lib("# A table.\n(foreign table word)", |l| {
        l.foreign::<super::table::Table>("Table");
    })]);
    let rust = "its Rust type Table is carried as obj";
    assert_eq!(e, format!("library t: the foreign type table is carried as word; {rust}"));
    let e = error(&[lib(thing, |l| {
        l.foreign::<super::table::Table>("Table");
    })]);
    let what = "the foreign type table, which its sources do not declare";
    assert_eq!(e, format!("library t: Table (table) is registered for {what}"));
    let two = |names: &[&'static str]| {
        let mut l = lib("# A table.\n(foreign @rust Table table obj)", |_| {});
        l.source("t2", "# A table too.\n(foreign @rust Table table obj)", "a test");
        names.iter().for_each(|n| _ = l.carried::<super::table::Table>(n, "Table", crate::Carrier::Obj));
        l
    };
    assert_eq!(error(&[two(&["table"])]), "library t: Table (table) names the foreign types t.t1.table and t.t2.table: register it with its source, t1.table or t2.table");
    assert_eq!(error(&[two(&["t1.table", "t1.table"])]), "library t: the Rust type of t1.table is registered twice");
    assert_eq!(error(&[two(&["t1.table"])]), "library t: the foreign type t.t2.table has no Rust type: register it (Library::foreign)");
}

#[test]
fn structural_marks_that_do_not_fit() {
    super::install();
    for (source, msg) in [
        ("(type thing <p | q>)\n(impl @structural (eq thing) (def (== x y) 1))", "(impl (eq thing)): @structural marks an implementation whose method is an extern"),
        ("(trait (sized a) (size_of x:a) num)\n(impl @structural (sized num) (def (size_of x) x))", "(impl (sized num)): @structural marks an implementation of a trait @equality or @display"),
        ("(type thing <p | q>)\n(impl @fast (eq thing) (def (== x y) 1))", "(impl (eq thing)): unknown attribute @fast; known: @structural"),
    ] {
        let e = crate::interp::run::run(source, &crate::interp::run::Options::default()).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(e.contains(msg), "{source}: {e}");
    }
}

#[test]
fn install_reports_a_module_opened_by_another_library() {
    let e = error(&[lib(F, |l| {
        l.typed("t1.f", typed!(word)).opens("list");
    })]);
    assert_eq!(e, "library t opens module t.list, which is none of its sources");
}

#[test]
fn foreign_declarations_and_literals() {
    super::install();
    use crate::types::{foreign_type, foreign_types};
    let read = |item: &'static str, before: &[crate::types::ForeignType]| {
        let toks = crate::parse::lexer::lex(item).map_err(|e| e.into_message())?;
        foreign_type(&toks, item, crate::sym::Sym::of_static("m"), Some("d"), before).map_err(|e| e.into_message())
    };
    assert_eq!(read("(foreign int word)", &[]).unwrap().decl(), "(foreign int word)");
    assert_eq!(read("(foreign num word)", &[read("(foreign num word)", &[]).unwrap()]).unwrap_err(), "type num is declared twice");
    for (item, msg) in [
        ("(foreign @written \"[_]\" w obj)", "w: @written \"[_]\": it has 1 holes _ for 0 type parameters, one hole each"),
        ("(foreign @written \"[_]\" (w a b) obj)", "w: @written \"[_]\": it has 1 holes _ for 2 type parameters, one hole each"),
        ("(foreign @written \"[_] \" (w a b) obj)", "w: @written \"[_] \": it has 1 holes _ for 2 type parameters, one hole each"),
        ("(foreign @written \"[_ x _]\" (w a b) obj)", "w: @written \"[_ x _]\": a notation writes holes _ and symbols, no names or digits"),
        ("(foreign @written \"[a]\" (w a) obj)", "w: @written \"[a]\": a notation writes holes _ and symbols, no names or digits"),
        ("(foreign @written \"<_>\" (w a) obj)", "w: @written \"<_>\": < is written by types; a notation's symbols are among ! $ % & * + - / ? ^ ~"),
        ("(foreign @written \"[_ : _]\" (w a b) obj)", "w: @written \"[_ : _]\": : is written by types; a notation's symbols are among ! $ % & * + - / ? ^ ~"),
        ("(foreign @written \"_ ->\" (w a) obj)", "w: @written \"_ ->\": > is written by types; a notation's symbols are among ! $ % & * + - / ? ^ ~"),
        ("(foreign @written \"_\" (w a) obj)", "w: @written \"_\": a notation is closed, between [ ] or { } as in \"[_]\", or postfix, a hole and symbols as in \"_?\""),
        ("(foreign @written \"!_\" (w a) obj)", "w: @written \"!_\": a notation is closed, between [ ] or { } as in \"[_]\", or postfix, a hole and symbols as in \"_?\""),
        ("(foreign @written \"[_}\" (w a) obj)", "w: @written \"[_}\": a notation is closed, between [ ] or { } as in \"[_]\", or postfix, a hole and symbols as in \"_?\""),
        ("(foreign @written \"[_ * _ ]\" @written \"_?\" (w a b) obj)", "a type has @written once"),
        ("(foreign @integers int word)", "int: unknown attribute @integers; known: @written @clone @rust"),
        ("(foreign @floats f word)", "f: unknown attribute @floats; known: @written @clone @rust"),
        ("(foreign @clone int word)", "int: @clone is for a type carried as obj; found word"),
        ("(foreign w seq)", "w: unknown carrier seq; carriers: word float str obj"),
        ("(foreign w words)", "w: unknown carrier words; carriers: word float str obj"),
    ] {
        assert_eq!(read(item, &[]).unwrap_err(), msg, "{item}");
    }
    assert_eq!(foreign_types().iter().find(|t| t.name == "array").map(|t| t.decl()).as_deref(), Some("(foreign @written \"[_]\" (array a) obj)"));
    assert_eq!(read("(foreign @written \"{_ * _}\" @clone (vec a b) obj)", &[]).unwrap().decl(), "(foreign (vec a b) obj)");
    assert!(read("(foreign @clone t obj)", &[]).unwrap().cloned);
    assert_eq!((Ty::parse("[num]").unwrap(), Ty::parse("[num]").unwrap().to_string()), (Ty::parse("(array num)").unwrap(), "[num]".to_string()));
    assert_eq!(get("inf").unwrap().decl(), "(extern @pure (inf) f64)");
    assert_eq!(get("std.io.of_literal").unwrap().decl(), "(extern @pure (of_literal @literal s) text)");
    assert!(get("std.io.of_literal").unwrap().converts_literals() && !get("std.io.print").unwrap().converts_literals());
}

/// A def that calls `s` on its parameters `a0`, `a1`, ..., each of its declared type with `num`
/// for every type variable, one argument for a `TYPE...` parameter, the last parameter of `s` the
/// value the body starts from; infix or prefix where an operator names `s`; after an import of
/// its module where no library opens it.
fn sample(s: &crate::types::Sig) -> String {
    let nums = vec![Ty::parse("num").unwrap(); s.vars() as usize];
    let ty = |p: &crate::types::Param| crate::types::sums::subst(&p.ty, &nums);
    let mut params: Vec<String> = s.params.iter().enumerate().map(|(i, p)| format!("a{i}:{}", ty(p))).collect();
    let args: Vec<String> = (0..params.len()).map(|i| format!("a{i}")).collect();
    let name = crate::parse::names::shown(s.module, s.name);
    let call = match (s.is_op(), &args[..]) {
        (true, [a]) => format!("{name}{a}"),
        (true, [a, b]) => format!("({a} {name} {b})"),
        (_, []) => name,
        _ => format!("({name} {})", args.join(" ")),
    };
    let body = match &s.last {
        Some(l) => {
            params.push(format!("given:{}", ty(l)));
            format!("given |> {call}")
        }
        None => call,
    };
    let import = match crate::host::registry::installed().opened().contains(&s.module) {
        true => String::new(),
        false => format!("(import {})\n", s.module),
    };
    format!("{import}(def (probe {}) {body})", params.join(" "))
}

#[test]
fn every_builtin_parses_to_its_application() {
    super::install();
    for s in all().iter().filter(|s| !s.converts_literals()) {
        let def = sample(s);
        let c = super::syntax::compiled(&def).unwrap_or_else(|e| panic!("{def}: {e}"));
        let d = c.defs.iter().rev().find(|d| d.is_full(crate::sym::Full::of_text("program.probe"))).unwrap();
        match &*d.pipeline {
            crate::sema::ast::Pipe::App(crate::sema::ast::Fun::Builtin(b), _) => assert_eq!(b.sig.full(), s.full(), "{def}"),
            p => panic!("{def}: {p:?}"),
        }
    }
}

#[test]
fn install_reports_a_rust_type_registered_twice_and_an_unknown_carrier() {
    let e = error(&[lib("# A table.\n(foreign @rust Table table obj)", |l| {
        l.foreign::<super::table::Table>("Table");
        l.foreign::<super::table::Table>("Table");
    })]);
    assert_eq!(e, "library t: the Rust type of table is registered twice");
    let e = error(&[lib("# A thing.\n(foreign thing words)", |_| {})]);
    assert_eq!(e, "t/t1.tn:4:16: thing: unknown carrier words");
}
