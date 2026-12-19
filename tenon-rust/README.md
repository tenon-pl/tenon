# tenon-rust

Compiles programs of [Tenon](https://github.com/tenon-pl/tenon), a general-purpose functional language, to Rust: the command `tenonc`, and a library for build scripts.

```bash
cargo install tenon-rust
```

A `.tn` source declares a Rust crate and the functions it uses, and `tenonc build` builds a program that calls them, with no glue code:

```text
(import std.num)
(import std.io)
(crate "regex" "1")
(rust regex)
(foreign @rust regex::Regex regex obj)
(extern @rust regex::Regex::new (compile p:text) regex)
(extern @rust regex::Regex::is_match (matches r:regex s:text) num)
```

- [Using Rust libraries: tenonc](https://tenon-pl.github.io/tenon/en/tenonc.html).
- [Compiling to Rust from a build script](https://tenon-pl.github.io/tenon/en/host.html#rust).

License: MIT OR Apache-2.0.
