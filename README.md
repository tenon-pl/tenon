# Tenon

Tenon is a small pipeline language for embedding in Rust programs. A program is source text run
once from top to bottom; each step takes a value and gives one, and `|>` hands it to the next
step. Types are inferred and fixed before the program runs, and a program either runs in the
process or is compiled to Rust.

The core knows no concrete type: the standard library (`std`) and every host register their
types, built-in functions and modules through one `Library` API.

## Crates

| Crate | What it is |
|---|---|
| [`tenon-lang`](.) | The language: reader, checker, interpreter, the `Library` registration API, `std`, and the `tenon` command (`repl`) |
| [`tenon-rust`](tenon-rust) | Compiles checked programs to Rust, for a host's `build.rs`; the `tenonc` command calls plain Rust crates from `.tn` sources |
| [`tenon-py`](tenon-py) | Python bindings (pyo3): the module `tenon`, and `tenon_py::module` for a host's own module |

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
