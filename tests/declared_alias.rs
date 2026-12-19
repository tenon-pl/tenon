//! A library whose sources declare aliases and name them in their `extern` items: install reads
//! them before the declarations. A process installs one set of libraries, so these tests are a
//! binary of their own.

#![forbid(unsafe_code)]

use tenon_lang::{Library, Program};

const LIGHTS: &str = "\
# The module lights: traffic lights, opened by every program.

(import std.num)

# A traffic light, green for some seconds.
(type light <red | green: num>)

# The light after l.
(extern (next l:light) light)
# The sign beside l.
(extern (beside l:light) lights.signs.sign)
";

const SIGNS: &str = "\
# The module signs: signs beside the lights, read where a program imports it.

(import lights)

# A sign: a light, or a stop.
(type sign <stop | lit: lights.light>)
# A value with a sign.
(type (signed a) <signed: (sign, a)>)

# The sign of l.
(extern (sign_of l:light) sign)
# The values of xs whose sign is a stop.
(extern (stopped xs:[(signed a)]) [a])
";

/// Installs std and the library, failing rather than waiting where install does not return.
fn install() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut l = Library::declared("lights");
        l.source("lights", LIGHTS, "a test").source("signs", SIGNS, "a test").opens("lights");
        let _ = tx.send(tenon_lang::install(vec![tenon_std::library(), l]).map_err(|e| e.to_string()));
    });
    match rx.recv_timeout(std::time::Duration::from_secs(60)) {
        Ok(r) => r.unwrap_or_else(|e| panic!("{e}")),
        Err(_) => panic!("install did not return"),
    }
}

/// The signature of the def `name` of the program `source`.
fn signature(source: &str, name: &str) -> Result<String, String> {
    install();
    let mut prog = Program::new();
    prog.read(source.to_string()).map_err(|e| e.to_string())?;
    let (c, _) = prog.finish().map_err(|e| e.to_string())?;
    Ok(c.signature(name).unwrap().to_string())
}

#[test]
fn an_extern_names_an_alias_of_its_source() {
    assert_eq!(signature("(def (after l) (next (next l)))", "after"), Ok("(after l:light) light".into()));
    assert_eq!(signature("(def (wait) (next (green 5)))", "wait"), Ok("(wait) light".into()));
}

#[test]
fn an_extern_names_aliases_of_its_own_module_and_of_another() {
    let source = "(import lights.signs)\n(def (sign_after l) (sign_of (next l)))\n(def (kept xs:[(signed text)]) (stopped xs))";
    assert_eq!(signature(source, "sign_after"), Ok("(sign_after l:light) sign".into()));
    assert_eq!(signature(source, "kept"), Ok("(kept xs:[(signed text)]) [text]".into()));
}

#[test]
fn an_alias_of_a_module_not_opened_is_written_in_full() {
    assert_eq!(signature("(def (at l) (beside l))", "at"), Ok("(at l:light) signs.sign".into()));
    let source = "(import @qualified lights.signs)\n(def (at l) (signs.sign_of l))\n(def (kept xs:[(signs.signed text)]) (signs.stopped xs))";
    assert_eq!(signature(source, "at"), Ok("(at l:light) signs.sign".into()));
    assert_eq!(signature(source, "kept"), Ok("(kept xs:[(signs.signed text)]) [text]".into()));
    let e = signature("(def (at l) (beside l) + 1)", "at").unwrap_err();
    assert!(e.contains("signs.sign"), "{e}");
}

#[test]
fn a_type_is_written_as_the_program_writes_it_or_as_the_prelude_sees_it() {
    install();
    let mut prog = Program::new();
    prog.read("(type @derive show color <paint | bare>)\n(paint, (list.one bare))".to_string()).unwrap();
    let (c, _) = prog.finish().unwrap();
    let t = c.value_type().unwrap();
    assert_eq!(c.shown_type(&t), "(color, [color])");
    assert_eq!(t.to_string(), "(program.color, [program.color])");
}

#[test]
fn a_run_that_reaches_an_extern_without_code_fails() {
    install();
    let e = tenon_lang::run("(case red 1 (green n) n (next red))", &tenon_lang::Options::default()).err().map(|e| e.to_string());
    assert_eq!(e.as_deref(), Some("next is declared without code, which a program read to be lowered does not run"));
}
