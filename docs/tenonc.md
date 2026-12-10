# Using Rust libraries: tenonc

Tenon source alone can call a Rust library that does not know Tenon: a **library source** (a `.tn` file) declares the library's package, types and functions, and the program `import`s it; `tenonc build` compiles the program to Rust, generates a crate (`Cargo.toml`, `main.rs`) and builds it, and the generated code calls the library's functions directly at the declared paths; `tenonc tenon` builds a `tenon` with these libraries installed, which runs the same program in process. Not one line of the library's code changes: `tenonc` generates all the Rust glue (dependencies, conversion of arguments and results, errors, registration).

This document is the user's side: how to declare a library, which Rust types the Tenon types fit, and the two commands. For how declarations are written see [The language's modules (std)](std.md#declarations) section 1; for the generated code and a host's `build.rs` see [How a host registers](host.md#rust) section 10. The full example is the test `tenon-rust/tests/`: `plain-lib/` (a package that does not depend on Tenon), `plain/plain.tn` (its declarations), `plain/prog.tn` (a program that calls it), `build.rs` (the tests of the two commands); `plain/unfit.tn` holds declarations that do not fit (section 3.3).

<a id="example"></a>
## 1. Example

```
# regex.tn: a library source, module regex
(crate "regex" "1")
(rust regex)

# A compiled regular expression; not compared, not printed.
(foreign @rust regex::Regex regex obj)
# Compile p; a mistake in it is a runtime error.
(extern @rust regex::Regex::new (compile p:text) regex)
# 1 where r matches somewhere in s, else 0.
(extern @rust regex::Regex::is_match (matches r:regex s:text) num)
# The number of groups of r, the whole match counted.
(extern @rust regex::Regex::captures_len (groups r:regex) num)
```

```
# prog.tn
(import "regex.tn")

r = (compile "a+b")
(print (matches r "xaab") (matches r "xb") (groups r))
(print (groups (compile "a(")))
```

`tenonc build prog.tn` writes the crate `prog` (depending on `regex = "1"`, `tenon-lang` and `tenon-std`), builds it, and writes the path of the executable to stdout; running it writes `1 0 1`, then ends with `error: regex.compile: regex parse error: ...` (the `Display` of `regex::Error`, several lines), exit code 1. `tenonc tenon regex.tn` builds `tenon`, and `tenon prog.tn` writes the same thing in process.

<a id="sources"></a>
## 2. Library sources

- A file with a `(crate ...)` or `(rust ...)` item is a library source, and its module name is the file name without `.tn`; only it may write `extern`, `foreign`, `(rust ...)`, `(crate ...)` ([Names and modules](modules.md#import) section 3). Programs and other sources `(import "regex.tn")` as usual (looked up in the directory of the file that imports it), and every library source on the import chain counts.
- `(crate "NAME" ["VERSION"] ATTRIBUTE ...)`: the library's Rust package, on crates.io, in a directory (`@path`) or in a git repository (`@git`, with `@branch`, `@tag` or `@rev`), with its features (`@feature`, `@no_default_features`), written into the `Cargo.toml` of the generated crate ([The language's modules (std)](std.md#crates) section 1).
- `(rust MODULE)` gives the default Rust path `MODULE::NAME` of `extern` and `foreign`; `@rust PATH` gives one item its own path ([The language's modules (std)](std.md#rust-paths) section 1). Methods and associated functions are written with their full Rust path, with `self` as the first parameter: `@rust regex::Regex::is_match` (`&self`), `plain_lib::Point::moved` (`self`, taken), `plain_lib::Point::new`. A generic function has its type arguments written on the path: `@rust plain_lib::shapes::chars_of::<&str>` (no whitespace or parentheses inside `::<...>`).
- `(foreign @rust PATH NAME obj)`: a library type (section 4). A library may also use std's types directly: `num`, `u8`...`i64`, `f64`, `f32`, `text`, `[X]`, `X?`, tuples.
- A library source may contain `def`, as an ordinary module does.

<a id="types"></a>
## 3. Types and Rust shapes

`extern` declares its parameters and result with Tenon types, and rustc picks the conversion from the library function's signature (the generated code passes arguments through `rt::Pass` and `rt::Given` and takes the result through `rt::Back`, [How a host registers](host.md#host-calls) section 10.6); when the signature does not fit, building the generated crate fails, and `tenonc` maps rustc's errors back to the `extern` items, one line per item per reason (section [3.3](#unfit)).

<a id="params"></a>
### 3.1 Parameters

| Declared type | Rust types the library function may take |
|---|---|
| `num` | `u64`, `&u64`; `usize`, `isize`, `u32`, `bool` (cut by `as`; `bool` is true when not 0; a negative `isize` is its bit pattern) |
| `u8`...`i64`, `f64`, `f32` | the Rust type of the same name, a reference to it |
| `text` | `&str`, `String`, `&String`, `Box<str>`, `Cow<str>`, `&Path`, `PathBuf`, `&[u8]`, `Vec<u8>`, `Arc<str>`, `&Arc<str>` |
| `text?` | `Option<&str>`, `Option<String>`, `Option<&Path>`, `Option<PathBuf>`, `Option<Arc<str>>`, `Option<&Arc<str>>` |
| `[text]` | `Vec<&str>`, `Vec<String>`, `Vec<PathBuf>`, `&[&str]`, `&[String]`, `Vec<Arc<str>>`, `&[Arc<str>]` |
| `[num]` | `Vec<u64>`, `&[u64]`, and the `Vec` and slice of `usize`, `isize`, `u32`, `bool` |
| `num?` | `Option<u64>`, `Option<&u64>`, and the `Option` of `usize`, `isize`, `u32`, `bool` |
| other `[X]`, `X?` | `Vec<X>`, `&[X]`, `&Vec<X>`; `Option<X>`, `Option<&X>` (`X` is the Rust type of a type other than those in section 4) |
| library type `T` (section 4) | `&T`, `T`; `[T]`: `Vec<&T>`, `Vec<T>`, `&[T]`; `T?`: `Option<&T>`, `Option<T>` |
| tuple | a tuple, each position as in this table |

<a id="results"></a>
### 3.2 Results

| Declared type | Rust types the library function may give |
|---|---|
| `num` | `u64`, `usize`, `isize`, `u32`, `bool`, and their `Option` (`num?`) and `Vec` (`[num]`) |
| `u8`...`i64`, `f64`, `f32` | the Rust type of the same name |
| `text` | `String`, `&'static str`, `Box<str>`, `Cow<'static, str>`, `PathBuf` (parts that are not UTF-8 are replaced as by `to_string_lossy`), `Arc<str>` |
| `text?`, `[text]` | the `Option` and `Vec` of `String`, `&'static str`, `PathBuf`; those of `Arc<str>` |
| library type `T` | `T`, `Option<T>` (`T?`), `Vec<T>` (`[T]`) |
| tuple | a tuple, each position as in this table |
| no declared result | `()` |

<a id="errors"></a>
- When the library function gives `Result<T, E>` (`E: Display`, the library's own error type), the `extern` declares its result as `T` (`Result<(), E>` declares no result); `Err(e)` is a runtime error, and its message is the full name of the `extern` plus the `Display` of `e`: `plain.parse: invalid digit found in string` ([The language's modules (std)](std.md#crates) section 1).
- The declaration does not name the Rust types, so one Tenon type can fit several: the library function of `(extern (vowels s:text) num)` may be `fn vowels(s: &str) -> usize` or `fn vowels(s: String) -> u64`.

<a id="unfit"></a>
### 3.3 Signatures that do not fit

For errors rustc reports in the generated code that calls library functions, `tenonc` writes `error: M.NAME: the Rust function PATH does not fit the declaration (NAME PARAM:TYPE ...) RESULT: REASON`, once per item per reason, and rustc's own message is not written again; the reasons are:

| Reason | Library function |
|---|---|
| `` there is no such Rust function (...) `` | no such function at the path |
| `` its parameter for x:num is `&mut u64`; `&mut` parameters are not supported `` | takes `&mut` |
| `` its parameter for x:text is `&dyn Display`; trait objects are not supported `` | takes or gives a trait object |
| `` its parameter for f:num->num is a Rust closure (`impl Fn`); callbacks are not supported `` | takes a closure |
| `` it gives `impl Iterator<..>`; iterators are not supported `` | gives an iterator |
| `` it is generic: write its type arguments on the path ...; `impl Trait` parameters are not supported `` | generic, with no type arguments written on the path; `impl Trait` in parameter position |
| `` its result borrows a parameter, which is not supported (...) `` | gives a value borrowed from a parameter |
| `` the number of its parameters is not the declaration's N (...) `` | a different number of parameters |
| `` its parameter for s:num is `&str`, which the value is not passed as `` | a parameter outside the table of section 3.1 |
| `` it gives `Vec<(String, usize)>`, which is not taken as [(text, num)] `` | a result outside the table of section 3.2 |
| rustc's message | anything else |

Errors elsewhere (the library's own crate does not compile, and so on) are written as rustc gives them. The last line is `cargo build of DIR failed: N errors`, where `N` is the number of errors written. The registration code of `tenonc tenon` and `tenonc python` works the same way.

<a id="library-types"></a>
## 4. Library types

- `(foreign @rust PATH NAME obj)` declares a Rust type of the library; it need not implement `Clone` and need not know Tenon. Compiled code stores its values in an `Rc`, and in process the same `Rc` is stored (`rt::Held`).
- A library function that takes `&T` borrows; one that takes `T` takes the value out, which works only at the program's **last** use of that value: when the program still reads it afterward (a global variable, a variable used later, an element still held in a list) it is the runtime error `M.NAME takes its argument, which the program still holds: a value of a type held in an Rc is taken only at its last use`. Passing `[T]` as `Vec<T>` or `&[T]` also takes out each element (`&[T]` needs contiguous `T`s); `Vec<&T>` only borrows. Such values inside a tuple can only be borrowed.
  ```
  (def (bumped n) (t = (tally n) |> (count (bump (bump t)))))
  (print (bumped 3))            # 5: the local variable t moves into bump at its last use, and bump's result goes straight to the next bump
  t = (tally 1)
  (print (count (bump t)))      # the global variable t keeps holding it: plain.bump takes its argument, which the program still holds: ...
  ```
  (`tally`, `count(&Tally)`, `bump(Tally) -> Tally` of `plain.tn`.)
- Such a value stored in a global variable cannot be read by the host (`Global::value`, [How a host registers](host.md) section 8).
- Comparing and writing go only through implementations of `eq` and `show` (section 5); without them the value cannot be compared or printed (a check error).
- `@clone` (`(foreign @clone @rust PATH NAME obj)`) is for hosts that know Tenon: their type implements `Foreign + Clone`, and compiled code stores it directly and copies it by `Clone` ([The language's modules (std)](std.md#foreign-declarations) section 1.1). A library that does not know Tenon does not write it.

<a id="traits"></a>
## 5. Comparing and printing

For a type that implements `PartialEq`, `Display` or `Debug`, the `extern` of the `impl` points at a generic function of rt, and the library writes no code:

```
(impl (eq point) (extern @rust tenon_lang::rt::eq @pure (== p:point q:point) num))
(impl (show point) (extern @rust tenon_lang::rt::display @pure (show p:point) text))
(impl (show shape) (extern @rust tenon_lang::rt::debug @pure (show s:shape) text))
```

Trait methods are `@pure`, so the `extern` of the implementation must be `@pure` too. With `eq`, the list's `distinct` and `==` both work for the type ([Traits and impls](traits.md#builtin-traits) section 7).

<a id="commands"></a>
## 6. Commands

<a id="tenonc-build"></a>
### 6.1 `tenonc build`

`tenonc build FILE.tn [-o DIR] [--debug]` compiles the program into a crate and builds it:

- It finds the library sources that `FILE` imports (including those imported through the files it imports), installs each as a library with declarations only, together with std, then reads and checks the program; the program file itself may not be a library source.
- It writes `DIR/Cargo.toml`: the package name is the program's module name, `edition = "2024"`; the dependencies are `tenon-lang` and `tenon-std` (path dependencies on the source tree this `tenonc` was built from) and each library's `(crate ...)` (`@path` written as an absolute path; `@git`, `@branch`, `@tag` and `@rev` as `git`, `branch`, `tag` and `rev`; `@feature`s as `features`, and `@no_default_features` as `default-features = false`; when several libraries write the same package name differently it reports `crate "NAME" is declared differently by A and B`); it has its own `[workspace]`; `[profile.release] lto = "thin"`. It writes `DIR/src/main.rs`: it runs the program, writes values to stdout by their `show`, and writes errors as `error: ...` to stderr with exit code 1, as `tenon` does.
- It runs `cargo build --release` in `DIR` (`--debug` drops `--release`; cargo is taken from the environment variable `CARGO`, else `cargo`; its output goes to stderr), and on success writes the path of the executable to stdout (under `release` or `debug` in `CARGO_TARGET_DIR` or `DIR/target`, named after the package). Without `-o`, `DIR` is the package name in the current directory. When cargo fails it reports `cargo build of DIR failed` (with `: N errors` added when rustc reported errors, section [3.3](#unfit)).
- `tenonc FILE.tn [-o OUT.rs] [--ir] [--main]` installs the libraries the same way and writes only the program's Rust module (`--main`: `main.rs`; `--ir`: the IR), without making a crate ([How a host registers](host.md#rust) section 10.1).

<a id="tenonc-tenon"></a>
### 6.2 `tenonc tenon`

`tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]` builds a `tenon` with std and these libraries installed, which runs programs that call them in process:

- The libraries are each `FILE` itself (when it is a library source) and the library sources it imports, each file once; when there are none it reports `FILE ... declare and import no library source (a file with (crate ...) or (rust ...))`.
- The crate and the executable are named `NAME`, `tenon` when left out (ASCII letters, digits, `-` and `_` only); without `-o`, `DIR` is `NAME` in the current directory; `Cargo.toml`, the build and the output are as for `tenonc build`.
- It is used like `tenon`: `NAME FILE`, `-e SOURCE`, `-`, `repl` (`shell::main`, [How a host registers](host.md) section 6). A program imports these libraries by file (`(import "regex.tn")`, recognized by canonical path) or by module name (`(import "regex")`), and reads the installed copy of the source; a changed library source needs a rebuild.
- In process, each library function is called by a generated wrapper function: values are converted to the compiled types and the call is made as in compiled code, so results, library errors and the "still holds" of section 4 are the same as when compiled ([How a host registers](host.md#tenonc-tenon) section 10.1). A signature not supported in process is reported at build time as `... does not run in process` (section 7).
- When a `tenon` without the library, or the Python module, imports a library source it reports `import "regex.tn": it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it`.

<a id="tenonc-python"></a>
### 6.3 `tenonc python`

`tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]` builds a Python module with std and these libraries installed, used like the module `tenon` ([Python bindings](python.md#api) section 2):

- The libraries, the registration code and the in-process calls are as for `tenonc tenon` (section 6.2).
- The module and the crate are named `NAME`, `tenon` when left out. `NAME` has only ASCII letters, digits and `_`, and does not start with a digit. When the module `tenon` is already installed in the same virtualenv, write `--name`.
- In `DIR` it writes `Cargo.toml`, `src/lib.rs`, `build.rs`, `pyproject.toml`:
  - `Cargo.toml` is the same as for `tenonc build`, except that it is a `cdylib` and also depends on `tenon-py` (a path dependency, `default-features = false`, with `extension-module` on) and `pyo3` (`abi3-py38`).
  - `src/lib.rs` is the registration code plus a `#[pymodule]`: `tenon_py::module(m, || vec![tenon_std::library(), library_M(), ...])`.
  - `build.rs` adds the arguments macOS needs to link an extension module (`pyo3_build_config::add_extension_module_link_args`).
- It builds with `cargo build --release` (without `--release` under `--debug`), and needs no maturin. The built library is copied to `DIR/NAME.pyd` (Windows) or `DIR/NAME.abi3.so`, and its path is written to stdout. Put `DIR` in `sys.path` to `import NAME`; for a wheel, run `maturin build --release` in `DIR` (`pyproject.toml` is already written).
- Tests: `tenon-py/tests/test_tenonc.py` (`python -I scripts/py-tests.py`).

<a id="unsupported"></a>
## 7. Not supported

- Callbacks (`impl Fn` parameters), `&mut` parameters, returning iterators, returning values borrowed from parameters, trait objects: there is no declaration for them, and the build reports which item it is (section [3.3](#unfit)). Returning a `&str` borrowed from a `&str` parameter (`fn f(s: &str) -> &str`) works: the result is copied right after the call.
- `impl Trait` in parameter position (`fn f(s: impl AsRef<str>)`): its type arguments cannot be written, and the build reports `it is generic: ...`. One written as a generic parameter (`fn f<S: AsRef<str>>(s: S)`) has its arguments written on the path.
- Deeper nesting: shapes outside the tables of section 3 (`Vec<(String, usize)>`, `Option<Vec<String>>`).
- A parameter of a library type that takes `T` does not copy by `Clone` when the value is shared; it is always an error (section 4).
- Only in `tenonc tenon`: library types whose carrier is not `obj` or that have type parameters, functions with constraints, function parameters, `@tail`, `...` parameters, sum types other than `X?`.
