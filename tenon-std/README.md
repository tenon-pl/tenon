# tenon-std

The standard library of [Tenon](https://github.com/tenon-pl/tenon), a general-purpose functional language, and the command `tenon`, which runs programs with it.

```bash
cargo install tenon-std
```

```bash
tenon -e '[1, 2] + [7 % 4]'   # [1, 2, 3]
tenon prog.tn                 # run a program
tenon repl                    # an interactive session
```

A Rust program that runs Tenon installs `tenon_std::library()` beside its own libraries, with the crate [`tenon-lang`](https://crates.io/crates/tenon-lang): [How a host registers](https://tenon-pl.github.io/tenon/en/host.html).

- [The documents](https://tenon-pl.github.io/tenon/), in English and Chinese, with examples that run in the page.
- [The modules of the standard library](https://tenon-pl.github.io/tenon/en/std.html).

License: MIT OR Apache-2.0.
