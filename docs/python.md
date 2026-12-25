# Python bindings

The crate `tenon-py` makes the language a Python module.

See also: [Interactive sessions](repl.md); [How a host registers](host.md) for the Rust side; [Using Rust libraries: tenonc](tenonc.md).

- It builds the module `tenon`, which installs only std, and the module `std.sys` where the Python program asks for it (section 2).
- It provides the classes and functions of module `tenon` for a host's own `#[pymodule]` to export, and `tenon_py::init(libs)`, which sets the host's libraries (section 5).

<a id="build"></a>
## 1. Building and installing

Each Python module is built with maturin into one extension module that works with Python 3.9 and every later version.

- Each module has one `pyproject.toml`; module `tenon` has `tenon-py/pyproject.toml`, where its package is named `tenon-lang` (the name `tenon` on PyPI is another project's): `pip install tenon-lang`, then `import tenon`.
- PyPI has a wheel for Linux with glibc 2.17 or later (x86-64, arm64), macOS (arm64, x86-64) and Windows (x86-64). Elsewhere pip builds the source distribution, which needs Rust 1.95 or later. The workflow `.github/workflows/wheels.yml` builds and tests all of these for a tag `v*`, and uploads them to PyPI.

| Command | Does |
|---|---|
| `maturin develop --release -m tenon-py/Cargo.toml` | installs the module into the current virtualenv |
| `maturin build --release` | makes a wheel |

- Tests: `python -I scripts/py-tests.py`, at the repository root, runs `tenon-py/tests/` with pytest; `cargo test` does not run them.
- `help(tenon)`, `help(tenon.run)` and so on show each name's documentation, the doc comments of `tenon-py/src/lib.rs`.
- The type stub `tenon-py/tenon.pyi` is in the wheel, with `py.typed` (section 6).

<details>
<summary>Details</summary>

**The crate**

- `tenon-py` is the directory `tenon-py/`, a workspace member; `tenon-lang` itself does not depend on pyo3.
- The default feature `abi3` turns on pyo3's `abi3-py39`: one built module works with Python 3.9 and every later version.
- pyo3's feature `extension-module` is turned on only when building the extension module: the crate's feature `extension-module`, written in `[tool.maturin] features` of `pyproject.toml`. So `cargo build --workspace` and `cargo test --workspace` build and link as usual.

**Two modules in one process**

- The two extension modules each link the language statically and each have their own process-wide registry ([How a host registers](host.md) section 5): `tenon` has only std, and a host's module has std and the host's libraries.
- One Python process can import both at once.
- A value from one module cannot be given to a program of the other (section 3).
- The two cannot be merged into one at run time.

**Tests**

- `python -I scripts/py-tests.py`:
  - creates a virtualenv in `target/py-venv` (`--system-site-packages`; pytest and maturin are installed into it when missing);
  - installs module `tenon` into it with maturin;
  - checks that `tenon-py/tenon.pyi` is the stub of the module (section 6);
  - runs the tests. Extra arguments go to pytest.

</details>

<a id="api"></a>
## 2. Module `tenon`

Module `tenon` gives functions to check and run a source, and classes for programs, sessions, errors and values.

| Name | Purpose |
|---|---|
| `run(source, max_depth=None, output=None)` | Reads, checks and runs `source` (module `program`) and gives the program's value (section 3); `None` when there is no value. Same as `Program(source).run(max_depth, output)` |
| `check(source)` | Reads and checks `source` without running it; gives the list of warnings (`list[str]`) |
| `Program(source)` | Reads and checks once (module `program`); can run many times. `warnings`: the list of warnings; `value_type`: the type of the program's value, as the language writes it (`"(num, num?, [num])"`), `None` when there is no value; `run(max_depth=None, output=None)`: runs once and gives the program's value |
| `Session()` | An interactive session (section 4) |
| `use_sys(args=None)` | Lets programs import the module `std.sys`; `args` are the arguments of every program run after it ([below](#sys)) |
| `Error` | An error from reading, checking or running (`tenon_lang::Error`); its text is the line the command `tenon` writes for it, with its position: `<source>:1:1: no` |
| `Foreign`, `Function`, `Tagged` | Classes for values (section 3) |

- No parameter sets global variables. To set a variable, write `NAME = VALUE` in the source; for another module, write the full name (`toy.time_limit = 0`).
- A source is given as text, so the files it imports are counted from the current directory ([Names and modules](modules.md#import) section 3), and the positions of its errors are written with the name `<source>`, lines counted from the start of the text a call is given ([Checks and warnings](errors.md#positions) section 0).
- `max_depth` is the largest number of nested calls, 2000 by default ([Programs](program.md#run-api) section 3).
- Warnings are not written to stderr: `check` gives them, and `Program.warnings` and `Session.warnings` keep them; `run` drops them.
- When `output=` is a callable, it is the output of this run (`Options::output`): it is called once for each write to the output, with the text written. When it is not given, output goes to `sys.stderr`.

<a id="sys"></a>
**Files, standard input and arguments**

- A program cannot import the module `std.sys` ([The standard library (std)](std.md#sys) section 10) until the Python program calls `use_sys()`: `import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`.
- `use_sys` comes before the first program or session, at which the module installs its libraries for the whole process; where its first call comes later, it raises `Error`. Called again, it changes the arguments of the programs run from then on.
- `args` is a list of `str`, empty when left out. `stdin` reads the process's standard input, not `sys.stdin`: what Python has read ahead is gone.

```python
import tenon
tenon.use_sys(["notes.txt"])
tenon.run('(import std.sys)\n(must (write (else "" (list.index 0 args)) "one"))')   # 3
```

<details>
<summary>Examples</summary>

```python
import tenon
tenon.run("1 + 2")                     # 3
p = tenon.Program('(print "a" 1)\n5')
p.value_type                           # 'num'
out = []
p.run(output=out.append)               # 5
out                                    # ['a 1\n']
tenon.run('(assert 0 "no")')           # raises tenon.Error; str(e) is '<source>:1:1: no'
```

</details>

<details>
<summary>Details</summary>

**Global variables**

- For a variable of another module, by [Variables and scope](variables.md#top-level-definitions) section 7, `M.NAME = VALUE` replaces the definition of the module `M` in its place, and the type must be the same ([Programs](program.md#run-api) section 3).
- To run with different values, read a different source.

**Output**

- std's `print` gives each line it writes together with the newline: `"a 1\n"`.
- When `output=` is not given, `sys.stderr` is taken as it is at the moment of writing (`sys.stderr.write`), so `contextlib.redirect_stderr` and pytest's `capsys` capture it.
- The first exception raised by the callable or by `sys.stderr.write` is raised after this run ends, in place of the run's value or error; the run does not stop for it, and an item a session ran stays.
- Writing takes the GIL again, so a run that released the GIL can also write.

**Errors**

- Runtime failures (`assert`, recursion depth, failures of library functions) are also `Error`.

</details>

<a id="values"></a>
## 3. Values to Python

The program's value and a session's values are converted to Python values by the variant of `Value`.

| Tenon | Python |
|---|---|
| `num` (a value with carrier `word`) | `int`, -2^63 to 2^63 - 1 (`0 - 1` is `-1`) |
| `u8 u16 u32 u64 i8 i16 i32` | `int`, its value: signed types keep the sign (`-1i8` is `-1`, `255u8` is `255`, `-1u64` is `18446744073709551615`) |
| `f64`, `f32` (values with carrier `float`) | `float`, the same value; `inf`, `-inf`, `nan` and `-0.0` are kept as they are too |
| `text` | `str` |
| `[X]` | `list` |
| tuple | `tuple` |
| `X?` | none is `None`; `some v` is the converted value of `v` |
| values of other sum types | `Tagged(tag, value)` |
| foreign values (the host's foreign types, carrier `obj`) | `Foreign`: opaque |
| std's `(dict K V)` | `Foreign`, not a Python `dict`; `(dict.entries d)` gives its pairs as a list, which `dict(...)` takes |
| function value | `Function`: opaque, cannot be called; `repr(x)` is `<tenon function>` |

- The type of the value needs a `show`, as for the command `tenon`: without one, `Error` (`the program writes its value red: color has no show: ...`).

- `Tagged`: `tag` is the tag name; `value` is the converted value it carries, and `None` for a tag with no value. `==` compares the tag and the value; one can also be made in Python for comparison: `Tagged("red")`. It is not hashable.
- `Foreign`: `str(x)` is its `show`; `repr(x)` is `<TYPE SHOW>`; `x == y` is its `eq` (`Foreign::same`); `type_name` is the type name.
- `Program`, `Session` and `Foreign` are used only in the Python thread that made them; another thread gets `Error`, and may drop them.

<details>
<summary>Details</summary>

**Numbers**

- For the signed integer types, `num` among them, the core stores a sign-extended word. The bindings read it as a signed number by the foreign type's Rust type (the `TypeId` of `Registry::rust_type` is one of `i8 i16 i32 i64`), not by name.
- Floats: `inf` is `math.inf`, and `math.isnan(tenon.run("nan"))` holds.

**`Foreign`**

- It is not hashable.
- `str` of a map of std writes its keys and values as they are held, not by the `show` of their types: `{1: (some 2), 2: none}`, where the language writes `{1: 2, 2: none}`. Give `(show d)` for the language's text.
- Types of libraries registered by `tenonc python` (`rt::Held`) follow the source's `impl (show T)` and `impl (eq T)` ([How a host registers](host.md#tenonc-tenon) section 10.1):
  - without `show`, `str(x)` is the type name;
  - without `eq`, only the same value is equal.

**What the conversion sees**

- The conversion follows the value's type. `X?` is recognized by its type: a program's own type definition with tags `none` and `some` is another type, and its values are `Tagged` ([Sum types, case and type definitions](sums.md)).
- The `some none` of `X??` is also `None` and cannot be told apart from none.
- The value of a program in a file cannot be a function value (a check error, [Checks and warnings](errors.md)). In a session it can: `feed` gives a `Function` whose type is in `Session.shown` (`"num->num"`). After an item that gave a value, a function name written alone reads that value; a function that takes one gives it: after `(def (fn_of g:_->_) g)`, `s.feed("(fn_of inc)")`.

**Threads**

- Values contain `Rc` and do not cross threads: a Python object of `Program`, `Session` or `Foreign` holds the place of its value in a table of the thread that made it.
- Every method and attribute of them, `str`, `repr` and `==` included, raises `Error` in another thread, and so does comparing with a `Foreign` another thread made: `a tenon.Session is used only in the thread that made it`.
- Dropping one in another thread is no error. Its value is freed when its own thread next makes or uses such an object; when that thread ends first, its memory is kept until the process ends.
- `Function` and `Tagged` go to any thread; a `Foreign` a `Tagged` carries stays in its own.
- The callable `output=` cannot use the session whose item it writes for: `RuntimeError`, `the session is running an item, whose output cannot use it`.
- Each thread's programs have their own global variable values ([How a host registers](host.md) section 7).

</details>

<a id="session"></a>
## 4. `Session`

`Session` is the Python interface of `tenon_lang::Session` ([Interactive sessions](repl.md) section 1), with the module's libraries installed.

| Method | Gives |
|---|---|
| `feed(text, output=None)` | Reads, checks and runs the items of `text` as the next item and gives the value its statement gives (section 3); definitions, imports and assignments give `None`. On error, `Error`, and the session goes back to before this item; `output` is the same as for `run` (section 2) and applies only to this call |
| `load(module, output=None)` | Same as `:load`: `feed`s an `(import MODULE)`; a file already read is read again |
| `warnings`, `shown` | The warnings of the last `feed` or `load` (without the two kinds that mean nothing in an interactive session) and the text of the value written by its type's `show` (text is quoted, a function value is its type; `None` when there is no value); after an error, none and `None` |
| `type_of(expr)` | Same as `:t`, the text of the type |
| `info(name)` | Same as `:i` |
| `browse(module=None)` | Same as `:browse` |
| `show()` | Same as `:show` |
| `history` | The items read successfully, the same as what `:save` writes |
| `complete(prefix)` | The names visible to the program that start with `prefix`, fields (`.FIELD`) too, sorted |

<a id="host-module"></a>
## 5. A host's module

A host builds its own extension module, which installs the host's libraries and adds the host's own functions.

**The crate**

- A crate with `crate-type = ["cdylib"]` that depends on `tenon-py` (`default-features = false`), `tenon-lang`, `tenon-std`, the host's libraries and `pyo3` 0.30, with `abi3-py39` where one module is to serve every Python from 3.9 (section 6 shows its features).
- Its `#[pymodule]` is a Rust module (pyo3's declarative form, which the type stub needs): it exports the names of section 2 from `tenon_py` with `#[pymodule_export] use` (`use_sys` where its programs may import `std.sys`), calls `tenon_py::init(libs)` in its `#[pymodule_init]`, and defines the host's own functions.
- `libs` gives all the libraries to install, in order (`install`, [How a host registers](host.md#install) section 5). When programs use std, `tenon_std::library()` goes first.
- The host's own functions report errors with `tenon_py::Error::new_err(msg)`, which is the module's `Error` in Python.
- When only Rust libraries are used and the host writes no Rust, `tenonc python` generates the whole crate ([Using Rust libraries: tenonc](tenonc.md#tenonc-python) section 6.3).

```rust
/// The module toy: Tenon with the library toy.
#[pymodule]
#[pyo3(name = "toy")]
mod toy_module {
    use pyo3::prelude::*;

    #[pymodule_export]
    use tenon_py::{Error, Foreign, Function, Program, Session, Tagged, check, run};

    #[pymodule_init]
    fn init() {
        tenon_py::init(|| vec![tenon_std::library(), toy::library()]);
    }

    /// How often the memo was hit.
    #[pyfunction]
    fn memo_hits() -> u64 {
        toy::memo_hits()
    }
}
```

<details>
<summary>Details</summary>

**`tenon_py::init`**

- Module `tenon` gives a `libs` list with only `tenon_std::library()`.
- `init(libs)` sets the libraries; the first program or session installs those `libs()` gives (`tenon_lang::install`), where a failure is an `Error`, and after them `tenon_std::sys::library()` where `use_sys` was called.
- `Session()` starts a session with the libraries `libs()` gives again.
- A module that does not export `use_sys` never adds `sys`. A host that always wants `sys` adds it to `libs`; its programs then have no arguments.
- The `__module__` of the classes and of `Error` is `tenon`.
- The doc comment of the Rust module is the Python module's `__doc__`.

**`default-features = false`**

- A host crate that depends on `tenon-py` writes `default-features = false`.
- The default feature `module` is module `tenon`'s own `#[pymodule]`. When it is on, its `PyInit_tenon` is also exported from the host's extension module (visible in the export table on Windows).
- When the host's module is also named `tenon`, the two symbols clash.

**Limits**

- The first version cannot implement an `extern` with a Python function.

</details>

<a id="stubs"></a>
## 6. Type stubs

A module's type stub `NAME.pyi`, beside its `pyproject.toml`, gives editors and type checkers its names, types and documentation; maturin puts it into the wheel with `py.typed`.

`maturin generate-stubs` writes it from the Rust code, by pyo3's `experimental-inspect`:

| Command | What it does |
|---|---|
| `UPDATE_GOLDEN=1 python -I scripts/py-tests.py` | writes `tenon-py/tenon.pyi`; without `UPDATE_GOLDEN=1`, fails where that file is not the stub of the module |
| `maturin generate-stubs -m MANIFEST --no-default-features -F stubs -o DIR` | writes the stub of a host's module `NAME` to `DIR/NAME/__init__.pyi`; copy it to `NAME.pyi` |

A host's crate has these features for it, as has the crate `tenonc python` writes:

```toml
[dependencies]
pyo3 = "0.30"

[features]
default = ["abi3"]
abi3 = ["pyo3/abi3-py39"]
stubs = ["tenon-py/stubs"]
```

- The feature `stubs` of `tenon-py` writes `Error` as a class pyo3 puts into the stub. That does not build with the `abi3` of a Python before 3.12, so the stub is made without `abi3`; the module built for it is not to be run.
- It needs the declarative `#[pymodule]` of section 5; a module made by a function has no stub. Its `#[pymodule_init]` takes no module: pyo3 marks a module whose `init` takes one incomplete (`def __getattr__(name: str) -> Incomplete`).
- An exception the host itself makes with `create_exception!` is not in the stub.
- maturin's `strip` takes away the symbols pyo3 reads (on Linux), so `generate-stubs` finds no module; strip with Cargo's `strip` in the release profile instead, as this repository does for `tenon-py`.
- `scripts/py-tests.py` installs one version of maturin into its virtualenv, since another may write the stub otherwise.
