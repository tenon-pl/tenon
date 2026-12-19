//! A library installed without std (`install` takes exactly the libraries given): programs on it
//! run, and what std would give is an error only where a program or a declaration uses it. A
//! process installs one set of libraries, so these tests are a binary of their own.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;
use tenon_lang::{Library, Options, Program, execute, typed};

const BARE: &str = "\
# The module bare: words and their sum, without std.

(rust crate::lib)

# Machine words.
(foreign @rust u64 w word)

(infix left 5 +)

# x plus y, wrapping.
(extern @rust crate::lib::add @pure (+ x:w y:w) w)

# The word 1.
(extern @pure (one) w)

# x written to the output in decimal, on a line of its own.
(extern (note x:w))
";

const LITS: &str = "\
# The module lits: the integer literals are words.

(import bare)

(literal integer w)
";

const HALFS: &str = "\
# The module halfs: 32-bit words, the integer literals among them.

(rust crate::lib)

# Words of 32 bits.
(foreign @rust u32 h word)

(literal integer h)

# x written to the output in decimal, on a line of its own.
(extern (note_h x:h))
";

const SHORTS: &str = "\
# The module shorts: 16-bit numbers with a sign, the integer literals among them, and the prefix
# operators neg and ~, of which only neg's sign is read with the digits.

(rust crate::lib)

# Numbers of 16 bits with a sign.
(foreign @rust i16 s word)

(literal integer s)
(prefix 7 - ~)

# 0 less x.
(extern @prefix @rust crate::lib::neg @pure (- @signed x:s) s)

# 0 less x.
(extern @prefix @rust crate::lib::neg @pure (~ x:s) s)

# x written to the output in decimal, on a line of its own.
(extern (note_s x:s))
# a over b.
(extern @pure (over a:s @nonzero b:s) s)
";

/// A library of its source alone, whose literals the Rust path of their type tells.
const DECLARED: &str = "\
# The module declared: numbers of 8 bits with a sign.

# Numbers of 8 bits with a sign.
(foreign @rust i8 d word)

(literal integer d)

# x.
(extern (note_d x:d))
";

mod lib {
    use tenon_lang::Cx;

    pub fn add(x: u64, y: u64) -> u64 {
        x.wrapping_add(y)
    }

    pub fn one() -> u64 {
        1
    }

    pub fn note(cx: &Cx, x: u64) {
        cx.output(&format!("{x}\n"));
    }

    pub fn note_h(cx: &Cx, x: u32) {
        cx.output(&format!("{x}\n"));
    }

    pub fn neg(x: i16) -> i16 {
        x.wrapping_neg()
    }

    pub fn note_s(cx: &Cx, x: i16) {
        cx.output(&format!("{x}\n"));
    }

    pub fn over(a: i16, b: i16) -> i16 {
        a / b
    }

    pub fn maybe(x: u64) -> Option<u64> {
        (x != 0).then_some(x)
    }

    pub fn tried(x: u64) -> Result<u64, u64> {
        maybe(x).ok_or(x)
    }
}

fn library() -> Library {
    let mut l = Library::new("bare");
    l.source("bare", BARE, "words").source("lits", LITS, "integer literals").source("halfs", HALFS, "32-bit words").source("shorts", SHORTS, "16-bit numbers").opens("bare");
    l.word::<u64>("w", "u64");
    l.word::<u32>("h", "u32");
    l.word::<i16>("s", "i16");
    l.typed("bare.+", typed!(lib::add));
    l.typed("bare.one", typed!(lib::one));
    l.typed("bare.note", typed!(lib::note));
    l.typed("halfs.note_h", typed!(lib::note_h));
    l.typed("@prefix shorts.-", typed!(lib::neg));
    l.typed("@prefix shorts.~", typed!(lib::neg));
    l.typed("shorts.note_s", typed!(lib::note_s));
    l.typed("shorts.over", typed!(lib::over));
    l
}

fn libraries() -> Vec<Library> {
    let mut declared = Library::declared("declared");
    declared.source("declared", DECLARED, "8-bit numbers");
    vec![library(), declared]
}

fn install() {
    tenon_lang::install(libraries()).unwrap_or_else(|e| panic!("{e}"));
}

/// What the program `source` writes to the output and the value it gives, as its `show` writes it.
fn run(source: &str) -> Result<(String, Option<String>), String> {
    install();
    let mut prog = Program::new();
    prog.read(source.to_string()).map_err(|e| e.to_string())?;
    let (c, _) = prog.finish().map_err(|e| e.to_string())?;
    let out = Rc::new(RefCell::new(String::new()));
    let o = out.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| o.borrow_mut().push_str(s))), ..Options::default() };
    let value = execute(&c, &options).map_err(|e| e.to_string())?.written;
    let written = out.borrow().clone();
    Ok((written, value))
}

fn error(source: &str) -> String {
    run(source).err().unwrap_or_else(|| panic!("{source}: no error"))
}

#[test]
fn a_program_runs_on_a_library_without_std() {
    let source = "(import bare.lits)\n(def (twice x) x + x)\n(note (one) + 2)\n(note (twice 0x15))";
    assert_eq!(run(source), Ok(("3\n42\n".into(), None)));
}

#[test]
fn a_literal_of_a_narrower_word_type_is_a_number_of_its_width() {
    let source = "(import bare.halfs)\n(note_h 4294967295)\n(note_h 0xffffffff)\n(note_h 0)";
    assert_eq!(run(source), Ok(("4294967295\n4294967295\n0\n".into(), None)));
    for (literal, e) in [
        ("4294967296", "4294967296: number too large; h literals are at most 4294967295"),
        ("0x100000005", "0x100000005: number too large; h literals are at most 4294967295"),
        ("0xffffffffffffffff", "0xffffffffffffffff: number too large; h literals are at most 4294967295"),
    ] {
        assert_eq!(error(&format!("(import bare.halfs)\n(note_h {literal})")), e);
    }
}

#[test]
fn a_literal_of_a_word_type_with_a_sign_is_a_number_of_it_or_its_bits() {
    let source = "(import bare.shorts)\n(note_s 32767)\n(note_s -32768)\n(note_s 0xffff)\n(note_s -(5))\n(note_s ~5)\n(note_s (over -6 2))";
    assert_eq!(run(source), Ok(("32767\n-32768\n-1\n-5\n-5\n-3\n".into(), None)));
    for (literal, e) in [
        ("32768", "32768: number too large; s literals are at most 32767"),
        ("-32769", "-32769: number too small; s literals are at least -32768"),
        ("~32768", "32768: number too large; s literals are at most 32767"),
        ("0x10000", "0x10000: number too large; s literals are at most 0xffff in hexadecimal"),
        ("99999999999999999999", "99999999999999999999: number too large; s literals are at most 32767"),
        ("(over 1 0)", "(over 1 0): over takes no literal 0 as its b"),
        ("(over 1 -0)", "(over 1 -0): over takes no literal 0 as its b"),
    ] {
        assert_eq!(error(&format!("(import bare.shorts)\n(note_s {literal})")), e);
    }
    assert_eq!(error("(import bare.lits)\n(note 18446744073709551616)"), "18446744073709551616: number too large; w literals are at most 18446744073709551615");
}

#[test]
fn a_library_without_code_has_the_width_of_the_rust_path_of_its_type() {
    for (literal, e) in [("128", "128: number too large; d literals are at most 127"), ("0x100", "0x100: number too large; d literals are at most 0xff in hexadecimal")] {
        assert_eq!(error(&format!("(import declared)\n(note_d {literal})")), e);
    }
    let e = error("(import declared)\n(note_d 0xff)");
    assert_eq!(e, "note_d is declared without code, which a program read to be lowered does not run");
}

#[test]
fn a_type_carried_by_word_is_registered_by_word() {
    install();
    let mut l = Library::new("c");
    l.source("c", "# The module c.\n\n# Words.\n(foreign @rust u64 cw word)\n", "a test");
    l.carried::<u64>("cw", "u64", tenon_lang::Carrier::Word);
    let e = tenon_lang::check(&[l]).err().map(|e| e.to_string());
    assert_eq!(e.as_deref(), Some("library c: u64 (cw) is carried as word: register it with Library::word"));
}

#[test]
fn a_literal_without_a_visible_binding_has_no_type() {
    assert_eq!(error("(note 3)"), "no (literal integer ...) is visible: 3 has no type");
    assert_eq!(error("(note (one))\n\"a\""), "no (literal string ...) is visible: \"a\" has no type");
    assert_eq!(error("(note (one))\n\"abc\""), "no (literal string ...) is visible: \"abc\" has no type");
    assert_eq!(error("(note (one))\n1.5"), "no (literal float ...) is visible: 1.5 has no type");
}

#[test]
fn notations_are_those_the_library_declares() {
    let e = error("(def (f x:w?) x)");
    assert!(e.ends_with("unknown type w? of parameter x; known: w, (A, B) and A->B"), "{e}");
    let e = error("(def (f x:[w]) x)");
    assert!(e.ends_with("unknown type [w] of parameter x; known: w, (A, B) and A->B"), "{e}");
}

#[test]
fn the_program_value_needs_a_trait_display() {
    assert_eq!(error("(one)"), "the program writes its value one: no installed source declares a trait @display");
    let mut s = tenon_lang::Session::new(libraries()).unwrap_or_else(|e| panic!("{e}"));
    let e = s.feed("(one)").err().map(|e| e.to_string()).unwrap_or_default();
    assert!(e.starts_with("the session writes its value: "), "{e}");
}

#[test]
fn operators_are_those_the_library_declares() {
    let e = error("(import bare.lits)\n(note (1 == 2))");
    assert!(e.starts_with("== is no infix operator here: "), "{e}");
}

/// A library of the module `m` whose source declares `decl` after `(rust crate::lib)`, the code
/// of `m.maybe` the typed function `lib::maybe`, or that of `m.tried` `lib::tried`.
fn maybe(decl: &'static str) -> String {
    install();
    let text: &'static str = Box::leak(format!("# The module m.\n\n(import bare)\n\n(rust crate::lib)\n\n# x where it is not 0.\n{decl}\n").into_boxed_str());
    let mut l = Library::new("m");
    l.source("m", text, "a test");
    if decl.contains("tried") {
        l.typed("m.tried", typed!(lib::tried));
    } else {
        l.typed("m.maybe", typed!(lib::maybe));
    }
    tenon_lang::check(&[l]).err().map_or_else(|| "fits".into(), |e| e.to_string())
}

#[test]
fn an_option_in_a_host_function_needs_a_type_rust_option() {
    let e = maybe("(extern @pure (maybe x:w) w)");
    assert!(e.starts_with("(extern @pure (m.maybe x:w) w): ") && e.ends_with(") takes or gives an Option, and no installed source declares a type @rust Option"), "{e}");
    let e = maybe("(extern @pure (tried x:w) w)");
    assert!(e.starts_with("(extern @pure (m.tried x:w) w): ") && e.ends_with(") takes or gives a Result, and no installed source declares a type @rust Result"), "{e}");
    let e = maybe("(extern @pure (maybe x:w) w?)");
    assert!(e.ends_with("maybe: unknown type w?; known: w, (A, B) and A->B"), "{e}");
}
