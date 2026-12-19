//! Sources of a library installed that no program opens, read by the first import that reaches them in a
//! release build (docs/host.md section 5): from a session and from several threads at once. A debug build
//! gives the same.

#![forbid(unsafe_code)]

use tenon_lang::{Error, Library, Options, Program, Session, execute, typed};

mod lib {
    pub fn add(n: i64, m: i64) -> i64 {
        n + m
    }
}

/// How many sources there are, each with the function `add_K` and a type `t_K`; `m_K` imports `m_(K-1)`.
const SOURCES: usize = 24;

fn install() {
    let mut l = Library::new("late");
    for k in 0..SOURCES {
        let before = k.checked_sub(1).map_or_else(String::new, |j| format!("(import late.m_{j})\n"));
        let text = format!(
            "(import std.num)\n{before}(rust crate::lib)\n# K.\n(type @derive eq t_{k} <a_{k} | b_{k}: num>)\n# n + m.\n(extern @pure @rust crate::lib::add (add_{k} n:num m:num) num)\n# n + {k}.\n(def (plus_{k} n:num) (add_{k} {k} n))\n"
        );
        l.source(format!("m_{k}").leak(), text.leak(), "a test");
        l.typed(format!("m_{k}.add_{k}").leak(), typed!(lib::add));
    }
    tenon_lang::install(vec![tenon_std::library(), l]).unwrap_or_else(|e| panic!("{e}"));
}

fn value(source: String) -> Result<String, Error> {
    let mut p = Program::new();
    p.read(source)?;
    let (c, _) = p.finish()?;
    execute(&c, &Options::default()).map(|r| r.written.unwrap_or_default())
}

/// Threads import sources that need each other at the same time, some the same and some others; meanwhile others
/// run programs that import none.
#[test]
fn threads_import_sources_at_once() {
    install();
    let gate = std::sync::Barrier::new(16);
    std::thread::scope(|s| {
        for t in 0..16 {
            let gate = &gate;
            s.spawn(move || {
                gate.wait();
                for i in 0..SOURCES {
                    let k = (t * 5 + i * 7) % SOURCES;
                    match t % 4 {
                        0 => assert_eq!(value("(length (reverse [1, 2]))".into()).unwrap(), "2"),
                        _ => assert_eq!(value(format!("(import late.m_{k})\n((plus_{k} {t}), (add_{k} 1 2), (b_{k} 1) == (b_{k} 1))")).unwrap(), format!("({}, 3, 1)", k + t)),
                    }
                }
            });
        }
    });
    let all = tenon_lang::installed().builtins();
    assert!(all.iter().enumerate().all(|(i, b)| b.id == i));
    for k in 0..SOURCES {
        assert_eq!(all.iter().filter(|b| b.name == *format!("add_{k}")).count(), 1, "each source is read once");
    }
}

#[test]
fn a_session_imports_a_source() {
    install();
    let mut s = Session::new(vec![tenon_std::library(), Library::new("late")]).unwrap();
    let e = s.feed("(plus_3 1)").err().unwrap().to_string();
    assert_eq!(e, "unknown name plus_3; plus_3 is m_3.plus_3, which this program does not import: (import late.m_3)");
    assert!(s.browse(Some("m_3")).is_err_and(|e| e.to_string() == "no module m_3; this program does not import late.m_3: (import late.m_3)"));
    s.feed("(import late.m_3)").unwrap();
    assert_eq!(s.feed("(plus_3 1)").unwrap().shown.as_deref(), Some("4"));
    assert_eq!(s.browse(Some("m_3")).unwrap().lines().nth(1), Some("(extern @pure (m_3.add_3 n:num m:num) num)"));
    s.load("late.m_2").unwrap();
    assert_eq!(s.feed("(add_2 2 2)").unwrap().shown.as_deref(), Some("4"));
}
