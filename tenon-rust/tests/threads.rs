//! Programs of one process that define the both names differently, read one after another or on
//! several threads at once: each gives what it gives alone.

#![forbid(unsafe_code)]

#[path = "../../tests/toy/mod.rs"]
#[allow(dead_code)]
mod toy;

use std::cell::RefCell;
use std::fmt::Write;
use std::path::Path;
use std::rc::Rc;
use tenon_lang::{Options, Program, execute};

fn install() {
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
}

/// What the program `source`, its files in `dir`, prints and gives or its error, and its Rust.
fn outcome_in(dir: &Path, source: &str) -> (String, String) {
    let mut p = Program::in_dir(dir);
    let c = match p.read(source.to_string()).and_then(|_| p.finish()) {
        Ok((c, _)) => c,
        Err(e) => return (format!("error: {e}"), String::new()),
    };
    let out = Rc::new(RefCell::new(String::new()));
    let to = out.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| to.borrow_mut().push_str(s))), ..Options::default() };
    let r = execute(&c, &options).map(|r| r.written);
    let mut s = out.borrow().clone();
    match r {
        Ok(v) => v.iter().for_each(|v| writeln!(s, "value {v}").unwrap()),
        Err(e) => writeln!(s, "error: {e}").unwrap(),
    }
    (s, tenon_rust::compile(&c).unwrap_or_else(|e| panic!("{source}: {}", e.message())))
}

fn outcome(source: &str) -> (String, String) {
    outcome_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/lang"), source)
}

/// Programs that declare the both names, each declaration depending on `k`, and what they print.
fn programs(k: usize) -> Vec<(String, String)> {
    let import = ["(import imports.flow)", "(import @qualified std.f64)\n(import imports.flow)", "(import std.f64)\n(import imports.flow)"][k % 3];
    let side = ["left", "right"][k % 2];
    let (ty, one) = [("num", "1"), ("text", "\"u\""), ("[num]", "(list.one 1)")][k % 3];
    let shown = ["1", "u", "[1]"][k % 3];
    let mut out = vec![
        (
            format!("(type @derive show @derive eq t <a{k}: {ty} | both: {ty} | z>)\n{import}\n(def (f x) (case (both v) v _ {one} x))\n(print (a{k} {one}) (both {one}) (f z) ((both {one}) == (both {one})))"),
            format!("(a{k} {shown}) (both {shown}) {shown} 1\n"),
        ),
        (format!("(infix {side} 5 ~~)\n{import}\n(def (~~ x y) x - y - {k})\n(print (90 ~~ 4 ~~ 3))"), format!("{}\n", [83 - 2 * k, 89][k % 2])),
        (
            format!("(trait (tr a) (nm x:a) num)\n(impl (tr num) (def (nm x) x + {k}))\n(impl (tr text) (def (nm x) {k}))\n{import}\n(def (twice x) (nm x) + (nm x))\n(print (twice 1) (twice \"a\"))"),
            format!("{} {}\n", 2 + 2 * k, 2 * k),
        ),
        (
            format!("{import}\nkeep = {one}\n(def (get) keep)\n(def (f n:num) (if (n == 0) {k} (f (n - 1)) 1))\n(print (get) (f 3) (keep = {one} |> get))"),
            format!("{shown} {k} {shown}\n"),
        ),
        (
            format!("(def @junction (apply step x) (step x))\n(def @junction (over step l) (list.map step {}))\n(def (inc n:num) n + {k})\n(print ((list.one 1) |> inc))", ["l", "(list.concat l l)"][k % 2]),
            format!("{}\n", [format!("[{}]", 1 + k), format!("[{0}, {0}]", 1 + k)][k % 2]),
        ),
        (
            format!("{import}\n(def @inline (pick c a b) (if c a b 1))\n(def (g x) (pick {} x {one}))\ng1 = (g {one})\n(print g1 (else {one} none) (pick 1 {k} 7) (pick 0 \"p\" \"q\"))", k % 2),
            format!("{shown} {shown} {k} q\n"),
        ),
    ];
    // Without a def: what is declared before the import is then all the program has read.
    let first = ["(import std.f64)", "(import imports.flow)", "(import @qualified std.f64)"][k % 3];
    out.push((format!("(type @derive show t <a{k}: {ty} | z>)\n{first}\n(print (a{k} {one}) (case (a{k} v) v z {one} (a{k} {one})))"), format!("(a{k} {shown}) {shown}\n")));
    out.push((format!("(trait (tr a) (nm x:a) num)\n{first}\n(print {k})"), format!("{k}\n")));
    out.push((format!("(infix {side} {} ~~)\n{first}\n(print {k})", 3 + k), format!("{k}\n")));
    out.push((format!("{first}\n(infix {side} {} ~~)\n(trait (tr a) (nm x:a) num)\n(print {k})", 4 + k), format!("{k}\n")));
    out.push((format!("{first}\n(print (a{k} 1))"), format!("error: unknown name a{k}")));
    out
}

fn check(found: &(String, String), gives: &str, source: &str) {
    match gives.starts_with("error: ") {
        true => assert!(found.0.starts_with(gives), "{source}\ngives {}", found.0),
        false => assert_eq!(found.0, gives, "{source}"),
    }
}

#[test]
fn a_program_read_after_others_gives_what_it_gives_alone() {
    install();
    for k in (0..6).chain((0..6).rev()) {
        for (p, gives) in programs(k) {
            check(&outcome(&p), &gives, &p);
        }
    }
}

#[test]
fn programs_on_several_threads_give_what_each_gives_alone() {
    install();
    let all: Vec<(String, String)> = (0..6).flat_map(programs).collect();
    let alone: Vec<String> = all.iter().map(|(p, _)| outcome(p).1).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(4, 16));
    let together = std::sync::Barrier::new(threads);
    std::thread::scope(|s| {
        for t in 0..threads {
            let (all, alone, together) = (&all, &alone, &together);
            s.spawn(move || {
                together.wait();
                for i in 0..all.len() {
                    let i = (i * 5 + t * 7) % all.len();
                    let (p, gives) = &all[i];
                    let found = outcome(p);
                    check(&found, gives, p);
                    assert_eq!(found.1, alone[i], "{p}");
                }
            });
        }
    });
}

#[test]
fn a_file_an_imported_file_imports_is_read_as_it_is_now() {
    install();
    let dir = std::env::temp_dir().join(format!("tenon-nested-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("outer.tn"), "(import inner)\n(def (from_outer) (from_inner))\n").unwrap();
    for k in [1, 2, 1] {
        std::fs::write(dir.join("inner.tn"), format!("(def (from_inner) {k})\n")).unwrap();
        for _ in 0..2 {
            assert_eq!(outcome_in(&dir, "(import outer)\n(print (from_outer))").0, format!("{k}\n"));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
