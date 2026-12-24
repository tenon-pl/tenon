# Tenon

[![test](https://github.com/tenon-pl/tenon/actions/workflows/test.yml/badge.svg?branch=master)](https://github.com/tenon-pl/tenon/actions/workflows/test.yml)
[![docs](https://github.com/tenon-pl/tenon/actions/workflows/docs.yml/badge.svg?branch=master)](https://github.com/tenon-pl/tenon/actions/workflows/docs.yml)
[![crates.io](https://img.shields.io/crates/v/tenon-lang.svg)](https://crates.io/crates/tenon-lang)
[![PyPI](https://img.shields.io/pypi/v/tenon-lang.svg)](https://pypi.org/project/tenon-lang/)
[![npm](https://img.shields.io/npm/v/tenon-lang.svg)](https://www.npmjs.com/package/tenon-lang)

Tenon is a general-purpose functional language.

The documents of [docs/](docs/README.md) can be read as a site: <https://tenon-pl.github.io/tenon/> (English and Chinese).

- Programs are pipelines: each step takes a value and gives one, and `|>` hands it to the next
  ([pipelines](docs/pipeline.md#pipeline), [evaluation](docs/evaluation.md#model)).
- A step takes the value before it as it is; the program decides any other way, by the `@junction`
  definitions it writes ([junctions](docs/evaluation.md#junctions)).
- Static types, inferred and fixed before the program runs; generic functions with trait
  constraints ([inference](docs/functions.md#params), [traits](docs/traits.md)).
- Functions are values; data are lists, tuples, `X?` and sum types taken apart with `case`
  ([function values](docs/functions.md#function-values), [tuples](docs/tuples.md),
  [sum types](docs/sums.md), [lists and `X?`](docs/pipeline.md#lists)).
- Runs in the `tenon` interpreter or compiles to Rust, and calls Rust crates from `.tn` sources
  ([compiling to Rust](docs/host.md#rust), [tenonc](docs/tenonc.md)).
- Rust and Python programs host it with libraries of their own, and it runs in a browser and in Node. The core knows no concrete
  type: `std` too registers through the same `Library` API ([hosts](docs/host.md),
  [Python](docs/python.md), [JavaScript](docs/web.md), [std](docs/std.md)).

## Crates

| Crate | What it is | Docs |
|---|---|---|
| [`tenon-lang`](.) | The language core | [README.md](docs/README.md) |
| [`tenon-std`](tenon-std) | The standard library and the `tenon` command | [std.md](docs/std.md), [program.md](docs/program.md#command), [repl.md](docs/repl.md) |
| [`tenon-rust`](tenon-rust) | Compiling to Rust and the `tenonc` command | [tenonc.md](docs/tenonc.md) |
| [`tenon-py`](tenon-py) | Python bindings, on PyPI as `tenon-lang` | [python.md](docs/python.md) |
| [`tenon-web`](tenon-web) | Tenon in JavaScript, on npm as `tenon-lang` | [web.md](docs/web.md) |

## Try it

With nothing installed: the [repl in the browser](https://tenon-pl.github.io/tenon/en/try.html). For
the two commands, install [Rust](https://rustup.rs) 1.95 or later, then:

```bash
cargo install tenon-std     # tenon: runs programs, and a repl
cargo install tenon-rust    # tenonc: compiles programs to Rust
```

In Python, `pip install tenon-lang`; in JavaScript, `npm install tenon-lang`. The programs below are in
a clone of this repository:

```bash
git clone https://github.com/tenon-pl/tenon
cd tenon
tenon -e '(def (fib n:num) (if (n < 2) id ((fib (n - 1)) + (fib (n - 2))) n))
(fib 20)'                          # 6765
tenon examples/shapes.tn           # run a program
tenon repl                         # an interactive session
tenonc build examples/regex/words.tn   # a Rust program calling the regex crate
./words/target/release/words       # 1 0 0
```

## Examples

The programs in [`examples/`](examples) run with `cargo run -- examples/NAME.tn`. More programs, one
per task and each with what it writes, are in [`docs/examples.md`](docs/examples.md).

**The program decides how values flow.** `|>` hands a value to the next step through the
`@junction` definitions the program (or a library) writes: below, a number goes to a step as it
is, and a list goes element by element, its results collected or joined
([`junctions.tn`](examples/junctions.tn)).

```
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))
(def @junction (each step l) (list.flat_map step l))

(def (upto n:num) (if (n < 1) [0] ((upto (n - 1)) + [n]) 0))
(def (square n:num) n * n)
(def (twice n:num) [n, n])

(print (3 |> square))                 # 9
(print ((upto 3) |> square))          # [0, 1, 4, 9]
(print ((upto 2) |> twice))           # [0, 0, 1, 1, 2, 2]
```

**Sum types, `case` and traits.** Types are inferred: `total` below works for any type with an
`area`, and its signature `(total acc:num l:[a] i:num) num where a: area` is worked out from its
body ([`shapes.tn`](examples/shapes.tn)).

```
(type @derive show shape <circle: num | rect: (num, num) | dot>)

(trait (area a) (area x:a) num)
(impl (area shape) (def (area s) (case (circle r) 3 * r * r (rect (w, h)) w * h dot 0 s)))
(impl (area num) (def (area x) x))

(def (total acc l i) (case none acc (some v) (total (acc + (area v)) l (i + 1)) (list.index i l)))
```

**Functions are values.** A call that leaves out its last parameters is a function value;
tuples are taken apart by `(a, b) = ...`; `X?` is a value or none
([`functions.tn`](examples/functions.tn)).

```
(def @junction (apply step x) (step x))

(def (add k n:num) n + k)
(def (twice f:num->num x:num) (f (f x)))
(print (twice (add 10) 1))                      # 21

(def (divmod a:num b:num) (a / b, a % b))
(q, r) = (divmod 17 5)
(print q r)                                     # 3 2

xs = [4, 7]
(print (list.index 1 xs) (list.index 5 xs))    # 7 none
(print (else 0 (list.index 5 xs)))              # 0
```

**Rust libraries without glue code.** A `.tn` source declares a Rust crate and the functions it
uses; `tenonc build` writes and builds a Rust program that calls them directly
([`regex/`](examples/regex)).

```
(import std.num)
(import std.io)
(crate "regex" "1")
(rust regex)
(foreign @rust regex::Regex regex obj)
(extern @rust regex::Regex::new (compile p:text) regex)
(extern @rust regex::Regex::is_match (matches r:regex s:text) num)
```

## Documentation

The reference is in [`docs/`](docs/README.md): the language, the standard library, how a host
registers its library ([`docs/host.md`](docs/host.md)), compiling to Rust
([`docs/tenonc.md`](docs/tenonc.md)), and Tenon in Python ([`docs/python.md`](docs/python.md)) and in
JavaScript ([`docs/web.md`](docs/web.md)).
What each version brings is in [`CHANGELOG.md`](CHANGELOG.md).
Each document has a Chinese version next to it, `NAME_cn.md`.

## Status

Tenon is young and its API changes between 0.x versions without compatibility paths.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as
above, without any additional terms or conditions.
