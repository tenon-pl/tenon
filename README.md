# Tenon

Tenon is a general-purpose functional language. A program is source text run once from top to
bottom; each step takes a value and gives one, and `|>` hands it to the next step. Functions are
values, data are lists, tuples and sum types taken apart with `case`, and traits give operations
on many types. Types are inferred and fixed before the program runs. A program runs in the
`tenon` interpreter or is compiled to Rust, and Rust and Python programs can run Tenon programs
with libraries of their own registered.

The core knows no concrete type: the standard library (`std`, the crate `tenon-std`) and every
host register their types, built-in functions and modules through one `Library` API.

## Crates

| Crate | What it is |
|---|---|
| [`tenon-lang`](.) | The language core |
| [`tenon-std`](tenon-std) | The standard library and the `tenon` command |
| [`tenon-rust`](tenon-rust) | Compiling to Rust and the `tenonc` command |
| [`tenon-py`](tenon-py) | Python bindings |

`tenon-lang` holds the reader, checker, interpreter and the `Library` registration API; it knows
no library. `tenon-std` registers `std` through that API like any host, and its `tenon` command
runs programs with `std` and has a `repl`. `tenon-rust` compiles checked programs to
Rust for a host's `build.rs`, and its `tenonc` command calls plain Rust crates from `.tn`
sources. `tenon-py` uses pyo3 to give the Python module `tenon`, and `tenon_py::module` for a
host's own module.

## Try it

```bash
cargo run -- -e '(def (fib n:num) (if (n < 2) id ((fib (n - 1)) + (fib (n - 2))) n))
(fib 20)'                      # 6765
cargo run -- prog.tn
cargo run -- repl
cargo run -p tenon-rust --bin tenonc -- build prog.tn
```

## Documentation

The reference is in [`docs/`](docs/README.md): the language, the standard library, how a host
registers its library ([`docs/host.md`](docs/host.md)), compiling to Rust
([`docs/tenonc.md`](docs/tenonc.md)) and the Python bindings ([`docs/python.md`](docs/python.md)).
Each document has a Chinese version next to it, `NAME_cn.md`.

## Status

Tenon is young and its API changes between 0.x versions without compatibility paths.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as
above, without any additional terms or conditions.
