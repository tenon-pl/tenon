# Python bindings

The crate `tenon-py` (directory `tenon-py/`, a workspace member; `tenon-lang` itself does not depend on pyo3) uses pyo3 to make the language a Python module: read, check and run programs from Python, and feed an interactive session item by item ([Interactive sessions](repl.md)). It builds the module `tenon`, which installs only std, and provides the Rust function `tenon_py::module(m, libs)`: a host calls it in its own `#[pymodule]` to make a module with its own libraries installed (eggy1's `eggy1`, section 5). For the Rust side, see [How a host registers](host.md).

<a id="build"></a>
## 1. Building and installing

- pyo3 uses `abi3-py38`: one built module works with Python 3.8 and every later version. pyo3's feature `extension-module` is turned on only when building the extension module (the crate's feature `extension-module`, written in `[tool.maturin] features` of `pyproject.toml`), so `cargo build --workspace` and `cargo test --workspace` build and link as usual.
- Each module has one `pyproject.toml` (module `tenon` in `tenon-py/pyproject.toml`) and is built with maturin: `maturin develop --release -m tenon-py/Cargo.toml` installs it into the current virtualenv, and `maturin build --release` makes a wheel.
- The two extension modules each link the language statically and each have their own process-wide registry ([How a host registers](host.md) section 5): `tenon` has only std, and `eggy1` has std and mba. One Python process can import both at once, but a value from one module cannot be given to a program of the other (section 3), and the two cannot be merged into one at run time.
- Python tests: `python -I scripts/py-tests.py` (at the repository root) creates a virtualenv in `target/py-venv` (`--system-site-packages`; pytest and maturin are installed into it when missing), installs module `tenon` into it with maturin, then runs `tenon-py/tests/` with pytest; extra arguments go to pytest. `cargo test` does not run them.

<a id="api"></a>
## 2. Module `tenon`

| Name | Purpose |
|---|---|
| `run(source, max_depth=None, output=None)` | Reads, checks and runs `source` (module `program`) and gives the program's value (section 3); `None` when there is no value. Same as `Program(source).run(max_depth, output)` |
| `check(source, module="program")` | Reads and checks `source` without running it; gives the list of warnings (`list[str]`) |
| `Program(source, module="program")` | Reads and checks once; can run many times. `warnings`: the list of warnings; `value_type`: the type of the program's value, as the language writes it (`"(num, num?, [num])"`), `None` when there is no value; `run(max_depth=None, output=None)`: runs once and gives the program's value |
| `Session()` | An interactive session (section 4) |
| `Error` | An error from reading, checking or running (`tenon_lang::Error`); the message is the same as what the command `tenon` writes after `error: ` |
| `Foreign`, `Function`, `Tagged` | Classes for values (section 3) |

- There is no parameter that sets global variables: to set a variable, write `NAME = VALUE` in the source (for another module, write the full name, `mba.time_limit = 0`); by [Variables and scope](variables.md#top-level-definitions) section 7 it replaces the original definition in its place, and the type must be the same ([Programs](program.md#run-api) section 3). To run with different values, read a different source.
- `max_depth` is the largest number of nested calls, 2000 by default ([Programs](program.md#run-api) section 3).
- **Warnings** are not written to stderr: `check` gives them, and `Program.warnings` and `Session.warnings` keep them; `run` drops them.
- **Output**: when `output=` is a callable, it is the output of this run (`Options::output`): it is called once for each write to the output, with the text written (std's `print` gives each line it writes together with the newline (`"a 1
"`)); when it is not given, output goes to `sys.stderr` as it is at the moment of writing (`sys.stderr.write`), so `contextlib.redirect_stderr` and pytest's `capsys` capture it. The first exception raised by the callable or by `sys.stderr.write` is raised after this run ends (the run does not stop for it). Writing takes the GIL again, so a run that released the GIL can also write (the programs of eggy1's `simplify` do not `print`).
- Runtime failures (`assert`, recursion depth, failures of library functions) are also `Error`.

<a id="values"></a>
## 3. Values to Python

The program's value and a session's values are converted to Python values by the variant of `Value`:

| Tenon | Python |
|---|---|
| `num` (a value with carrier `word`) | `int`, 0 to 2^64 - 1 (`0 - 1` is `18446744073709551615`) |
| `u8 u16 u32 i8 i16 i32 i64` | `int`, its value: signed types keep the sign (`-1i8` is `-1`, `255u8` is `255`); the core stores a sign-extended word, and the bindings read it as a signed number by the foreign type's Rust type (the `TypeId` of `Registry::rust_type` is one of `i8 i16 i32 i64 isize`), not by name |
| `f64`, `f32` (values with carrier `float`) | `float`, the same value: `inf`, `-inf`, `nan` and `-0.0` are kept as they are too (`inf` is `math.inf`, `math.isnan(tenon.run("nan"))`) |
| `text` | `str` |
| `[X]` | `list` |
| tuple | `tuple` |
| `X?` | none is `None`; `some v` is the converted value of `v` |
| values of other sum types | `Tagged(tag, value)`: `tag` is the tag name, `value` is the converted value it carries, and `None` for a tag with no value; `==` compares the tag and the value, and one can also be made in Python (`Tagged("red")`) for comparison |
| foreign values (the host's foreign types, carrier `obj`) | `Foreign`: opaque; `str(x)` is its `show`, `repr(x)` is `<TYPE SHOW>`, `x == y` is its `eq` (`Foreign::same`), and `type_name` is the type name; not hashable. Types of libraries registered by `tenonc python` (`rt::Held`) follow the source's `impl (show T)` and `impl (eq T)`; without `show`, `str(x)` is the type name, and without `eq` only the same value is equal ([How a host registers](host.md#tenonc-tenon) section 10.1) |
| function value | `Function`: opaque, cannot be called |

- The conversion looks only at the value, not the type: `X?` is recognized by its tags, so the tags of the same names `none` and `some` (a sum type of the same structure is `X?`, [Sum types, case and type aliases](sums.md)) are converted the same way; the `some none` of `X??` is also `None` and cannot be told apart from none.
- The value of a program in a file cannot be a function value (a check error, [Checks and warnings](errors.md)); in a session it can, and `feed` gives a `Function` whose type is in `Session.shown` (`"num->num"`).
- Values contain `Rc` and do not cross threads: `Program`, `Session` and `Foreign` are pyo3 `unsendable` classes and can only be used in the Python thread that made them (pyo3 reports an error when another thread uses them). Each thread's programs have their own global variable values ([How a host registers](host.md) section 7).

<a id="session"></a>
## 4. `Session`

The Python interface of `tenon_lang::Session` ([Interactive sessions](repl.md) section 1), with the module's libraries installed:

| Method | Gives |
|---|---|
| `feed(text, output=None)` | Reads, checks and runs the items of `text` as the next item and gives the value its statement gives (section 3); definitions, imports and assignments give `None`. On error, `Error`, and the session goes back to before this item; `output` is the same as for `run` (section 2) and applies only to this call |
| `load(path, output=None)` | Same as `:load`: `feed`s an `(import "PATH")`; a file already read is read again |
| `warnings`, `shown` | The warnings of the last `feed` or `load` (without the two kinds that mean nothing in an interactive session) and the text of the value written by its type's `show` (text is quoted, a function value is its type; `None` when there is no value) |
| `type_of(expr)` | Same as `:t`, the text of the type |
| `info(name)` | Same as `:i` |
| `browse(module=None)` | Same as `:browse` |
| `show()` | Same as `:show` |
| `history` | The items read successfully, the same as what `:save` writes |
| `complete(prefix)` | The names visible to the program that start with `prefix`, sorted |

<a id="host-module"></a>
## 5. A host's module

A host builds its own extension module: a crate with `crate-type = ["cdylib"]` that depends on `tenon-py` (`default-features = false`), `tenon-lang`, `tenon-std` and the host's libraries. In its `#[pymodule]` it first calls `tenon_py::module(m, libs)`, then adds the host's own functions; `libs` gives all the libraries to install, in order (`install`, [How a host registers](host.md#install) section 5). When programs use std, `tenon_std::library()` goes first; module `tenon` gives a list with only that one:

```rust
#[pymodule]
#[pyo3(name = "eggy1")]
fn eggy1_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    tenon_py::module(m, || vec![tenon_std::library(), eggy1::builtin_passes::library()])?;
    m.add_function(wrap_pyfunction!(simplify, m)?)?;
    Ok(())
}
```

- `module(m, libs)` installs the libraries `libs()` gives (`tenon_lang::install`; `ImportError` on failure) and adds the names of section 2 to `m`; `Session()` starts a session with the libraries `libs()` gives again. The `__module__` of the classes and of `Error` is `tenon`.
- The host's own functions report errors with `tenon_py::Error::new_err(msg)`, which is the module's `Error` in Python.
- A host crate that depends on `tenon-py` writes `default-features = false`: the default feature `module` is module `tenon`'s own `#[pymodule]`; when it is on, its `PyInit_tenon` is also exported from the host's extension module (visible in the export table on Windows), and when the host's module is also named `tenon`, the two symbols clash.
- When only Rust libraries are used and the host writes no Rust, `tenonc python` generates the whole crate ([Using Rust libraries: tenonc](tenonc.md#tenonc-python) section 6.3).
- The first version cannot implement an `extern` with a Python function.
