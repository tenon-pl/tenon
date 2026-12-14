//! The library `m` of the test `maybe`, without std: words, `@rust Option` on
//! `(maybe a) <nothing | just: a>`, a trait, one whose methods are not `@pure`, and a definition, in a source that declares
//! `(rust crate::lib)`; and the module `m2`, whose 32-bit words are also named `w`. The test and
//! the crate it generates both include it as `crate::lib`.

use tenon_lang::{Cx, Error, Library, RunDict, Value, typed};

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

(infix none 4 ==)

# Values compared; a comparison may bind global variables.
(trait @equality @rust crate::lib::Eq (eq a) @rust eq (== x:a y:a) w)

(impl (eq w) (extern @rust crate::lib::same (== x:w y:w) w))

# 1 where x equals itself.
(extern (alike x:a) w where a: eq)

# n plus one.
(def (inc n:w) n + 1)

# x plus y, wrapping.
(extern @rust crate::lib::add @pure (+ x:w y:w) w)

# x written to the output in decimal, on a line of its own.
(extern (note x:w))

# o written to the output: its value in decimal, or nothing, on a line of its own.
(extern (note_maybe o:(maybe w)))
";

pub const SOURCE2: &str = "\
# The module m2: 32-bit words, a type named w as m's is.

(rust crate::lib)

# Words of 32 bits.
(foreign @rust u32 w word)

# The word 7.
(extern (seven) m2.w)

# x written to the output in decimal, on a line of its own.
(extern @rust crate::lib::note32 (note x:m2.w))
";

/// The Rust trait of `eq`.
pub trait Eq<A> {
    fn eq(&self, cx: &Cx, x: &A, y: &A) -> Result<u64, Error>;
}

tenon_lang::run_dict! {
    impl<A> Eq<A> { fn eq(x: &A, y: &A) -> u64; }
}

pub fn alike<A, E: Eq<A>>(cx: &Cx, eq: &E, x: A) -> Result<u64, Error> {
    eq.eq(cx, &x, &x)
}

pub fn same(x: u64, y: u64) -> u64 {
    u64::from(x == y)
}

pub fn seven() -> u32 {
    7
}

pub fn note32(cx: &Cx, x: u32) {
    cx.output(&format!("{x}\n"));
}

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
    l.source("m", SOURCE, "a test").source("m2", SOURCE2, "a test").opens("m");
    l.word::<u64>("m.w", "u64");
    l.word::<u32>("m2.w", "u32");
    l.typed("m2.seven", typed!(seven));
    l.typed("m2.note", typed!(note32));
    l.typed("m.+", typed!(add));
    l.typed("m.(twice w).twice", typed!(twice));
    l.typed("m.alike", typed!(alike::<Value, RunDict>));
    l.typed("m.(eq w).==", typed!(same));
    l.typed("m.note", typed!(note));
    l.typed("m.note_maybe", typed!(note_maybe));
    l
}
