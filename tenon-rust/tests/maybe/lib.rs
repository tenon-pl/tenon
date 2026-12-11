//! The library `m` of the test `maybe`, without std: words, `@rust Option` on
//! `(maybe a) <nothing | just: a>`, a trait and a definition, in a source that declares
//! `(rust crate::lib)`. The test and the crate it generates both include it as `crate::lib`.

use tenon_lang::{Cx, Library, typed};

pub const SOURCE: &str = "\
# The module m: words and values that may be missing, without std.

(rust crate::lib)

# Machine words.
(foreign @rust u64 w word)

(literal integer w)
(infix left 5 +)

# A value of a, just v, or nothing.
(type @rust Option (maybe a) <nothing | just: a>)

# Values that double.
(trait (twice a)
  # x twice.
  @pure (twice x:a) a)

# A word twice.
(impl (twice w) (extern @pure (twice x:w) w))

# n plus one.
(def (inc n:w) n + 1)

# x plus y, wrapping.
(extern @rust crate::lib::add @pure (+ x:w y:w) w)

# x written to the output in decimal, on a line of its own.
(extern (note x:w))

# o written to the output: its value in decimal, or nothing, on a line of its own.
(extern (note_maybe o:(maybe w)))
";

pub fn add(x: u64, y: u64) -> u64 {
    x.wrapping_add(y)
}

pub fn twice(x: u64) -> u64 {
    x.wrapping_mul(2)
}

pub fn note(cx: &Cx, x: u64) {
    cx.output(&format!("{x}\n"));
}

pub fn note_maybe(cx: &Cx, o: Option<u64>) {
    match o {
        Some(x) => cx.output(&format!("{x}\n")),
        None => cx.output("nothing\n"),
    }
}

pub fn library() -> Library {
    let mut l = Library::new("m");
    l.source("m", SOURCE, "a test").opens("m");
    l.word::<u64>("w", "u64");
    l.typed("m.+", typed!(add));
    l.typed("m.(twice w).twice", typed!(twice));
    l.typed("m.note", typed!(note));
    l.typed("m.note_maybe", typed!(note_maybe));
    l
}
