# How a host registers

See also: [The standard library (std)](std.md#declarations) section 1 for the `extern` side (declarations, types, `@pure`, operators); [Using Rust libraries: tenonc](tenonc.md); [Python bindings](python.md).

- The language (crate `tenon-lang`, the repository root) depends on no host: its builtin functions, foreign types and the modules every program opens are all registered by a **host**.
- Its own library (`std`, the crate `tenon-std`) is also installed by the host, together with the host's libraries.
- A host makes its sources and Rust code into a `Library` and calls `install` once at the start of the process. After that, the programs that `Program`, `run` and `execute` read, check and run all see them.
- The tests of `tenon-lang` have two hosts:
  - the toy host `toy` (`tests/toy/`: `mod.rs` and the sources `sym.tn`, `toy.tn`, `ops.tn`, `results.tn`), registered by the language-file tests and `tests/host.rs`;
  - `table` (`src/tests/table.rs`), registered by the unit tests that need the internals.
- The examples in this document come from the toy host.

## 1. Public names

A host uses only the names that `src/lib.rs` makes public with `pub use`, written `tenon_lang::NAME` (`tenon_lang::Library`, `tenon_lang::Value`).

- The compiler enforces the crate boundary. Tests that need the internals go in `src/tests/`.

**The public names by use**

| Use | Names |
|---|---|
| Registration | `Library` (`Library::declared` see section 2.3), `Named` (given by `typed!`), `install`, `check`, `installed`, `Registry`, `Start`, `Global`, `Crate`, `Git`, `GitRef` |
| Typed host functions | `Cx`, `Step`, `Cond`, `RunStep`, `RunCond`, `TailParam`, `Tail`, `HostArg`, `HostRet`, `Native`, `Data`, `Shape`; dictionaries `RunDict`, `DictArgs`, `Apply`, `RunApply`, `EachArg` |
| Native code | `NativeFn`, `Last`, `Typed`, `Fun`, `Builtin`, `Value`, `Error`, `Position` |
| Values and Rust types | `Foreign`, `Obj`, `Inner`, `Fields`, `Carrier`, `Rep`, `RepRef`, `Arg`, `Ret` |
| Running | `Program`, `Text`, `Compiled`, `run`, `execute`, `execute_then`, `Options`, `Outcome`, `Ran`; interactive sessions `Session`, `Reply`; the library sources files import `library_files`, `LibraryFile` |
| Views | `Expr`, `Module` |
| Signatures | `Sig`, `Param`, `OfLiteral`, `Ty`, `Operator` |
| Names | `Sym`, `Full` |
| Text | `quoted` |
| Command line and tests | `shell::{main, args}`, `shell::{Typed, Asks}`; `testing::{lang_files, LangFiles, golden, Golden}` (feature `testing`) |

**Macros**: `rust_path!`, `typed!` and `run_dict!` are placed at the crate root by `#[macro_export]` (a host writes `tenon_lang::typed!`).

<details>
<summary>Details</summary>

- The submodules of `tenon-lang` are all `pub(crate)` except `shell`, `rt` (the runtime for code compiled to Rust, section 10), `ir` (the intermediate form of a checked program) and `testing` (feature `testing`).

**std**

- std is the crate `tenon-std` (directory `tenon-std/`): its registration `tenon_std::library()` and the Rust functions its sources declare ([The standard library (std)](std.md#rt) section 1.2).
- Like a host, it uses only the public names, which the crate boundary enforces.
- It depends on `tenon-lang`, so the unit tests in `src/tests/`, which need std, build its sources as a module of `tenon-lang` (`#[path]`, with `extern crate self as tenon_lang`).
- It also holds the command `tenon` (`tenon-std/src/bin/tenon.rs`, `shell::main` with std and `sys`, section 6) and its tests (`tenon-std/tests/`: the snapshots `golden.rs`, the command line `command.rs` and `interrupt.rs`).

**Names** (`Sym`, `Full`)

- All names in the language are interned: one name table per process, one number per distinct name, `Sym` (`Copy`, compared and hashed by number).
- Names in registered sources (`&'static str`) are not copied; other text is copied once per distinct name.
- `Sym` is used as `&str` (`Deref<Target = str>`, `as_str()`, `AsRef<str>`) and can be compared with `&str` and `str` (`b.module == "toy"`). `Display` writes the text, and it is ordered by text (`Ord`).
- `Sym::of(s)` and `Sym::of_static(s)` intern; `Sym::find(s)` only looks up (each takes a lock). `Sym::EMPTY` (`Default`) is the empty name.
- When the name table is built, a set of common names goes in first; their numbers are constants, and using them takes no lock.
- `Full` is a full name, two `Sym`s for module and name (`module()`, `name()`). `Display` writes it as `M.n` (`@prefix M.SYM` for a prefix operator's), and `Full::of_text` and `Full::find` get one from such text.
- All names in public declarations are `Sym` or `Full`:
  - `name` and `module` of `Sig` (`Sig::full_name()` is a `Full`), `name` of `Param`, `name` and `module` of `Builtin`, `Ty::foreign_name()`;
  - the trait `name` and `module` in `Sig::wheres` (`full_name()`), and the path and method names of its Rust trait;
  - `name`, `module` and `params` of foreign types, `name` and `module` of `RustType`.
- So are the names in `tenon_lang::ir`: names of global variables, functions, local variables, traits, methods and builtin functions are `Sym` or `Full`, and Rust paths are `Sym`.

**Signatures**

- `Sig::doc` (the comment lines before the declaration) is `Arc<str>`, shared when a signature is copied.
- `Sig::op` is `Some(Operator::Infix)` or `Some(Operator::Prefix)` for an operator's function, as its module's declaration makes it one ([Lexical structure and syntax](syntax.md#fixity) section 7), `None` for any other; `Sig::is_op()` tells whether it is one. `Sig::last` of an operator is `None`: all its operands are in `Sig::params`.
- `Ty` can be hashed and, like `==`, ignores hints (sum types only by tags).

</details>

## 2. `Library`

A `Library` holds a host's sources, opened modules, foreign types and code.

- `Library::new(name)` is an empty library named `name`. The methods below all return `&mut Library` and can be chained.
- std's modules are also such a library, `tenon_std::library()`; a host that wants it passes it to `install` together with its own libraries (section 5).
- The module `std.sys` (files, standard input, arguments) is a library of its own, `tenon_std::sys::library()` ([The standard library (std)](std.md#sys) section 10). Its library is named `std.sys`, so that its one source, of that name too, is the module. A host whose programs may use it installs it after std; without it, no function of std reads or writes a file. The arguments are those of the run (`Options::args`, section 6).

The toy host's (`tests/toy/mod.rs`, abridged):

```rust
pub fn library() -> Library {
    let mut l = Library::new("toy");
    l.source("sym", include_str!("sym.tn"), "the toy host's element type");
    l.source("toy", include_str!("toy.tn"), "the toy host's library");
    l.opens("sym");
    register(&mut l);   // generated by tenon_rust::host_registration (section 10.2)
    l.typed("toy.best", typed!(best::<Syms>));
    l.typed("toy.scope", typed!(scope::<Syms>));
    l.typed("toy.memo", typed!(memo::<Syms>));
    l.typed("toy.skip", typed!(skip::<Value>));
    l.typed("toy.alt", typed!(alt::<Value>));
    l.on_start(start);
    l
}
```

### 2.1 Sources, opened modules, foreign types

**Sources**

- `source(name, text, about)`: the source text `text` named `name` (usually `include_str!`), read in the order of registration, a source another one imports at that import at the latest.
- **The library's name comes first in the name of each of its modules.** The source `sym` of the library `toy` is the module `toy.sym`; the source named as the library itself is the library's name alone, so the source `toy` of `toy` is the module `toy`. A library's code writes the names without it, in every method: `l.opens("sym")`, `l.typed("sym.size", ...)`. The sources and programs that import a module write its whole name (`(import toy.sym)`), and its functions with as much of it as they like (`sym.size`, [Names and modules](modules.md#lookup) section 4).
- `opens(name)`: every program opens the module of the source `name`, one of this library's (`toy` opens `sym`). A registered source opens nothing it does not import, this library's own sources included: each writes `(import M)` for the modules it uses, std's too (`(import std.num)`) ([Names and modules](modules.md#import) section 3).
- A `@junction` or a `@convert` of a source counts in the programs and files that open its module, and in the registered sources that import it, only with `@export` ([Names and modules](modules.md#import) section 3). What the sources of a library use among themselves is left without it, and no program is affected.
- Other modules are read in by the program with `(import MODULE)` (`(import toy)`). A program does not import a module every program opens; `(import @qualified MODULE)` closes it in one file ([Names and modules](modules.md#import) section 3).
- `optional(name, about)`: says that the module `LIBRARY.name` is of another library, which a host may leave out, and in a few words what it is. Where no installed library has the module, an import of it is an error that says so: `import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`, as std says of `sys`.
- The name of a library and of a source may hold `.` (`std.sys`; the source `a.geo` of `toy` is `toy.a.geo`), and each part is a name, as in an import. A file with the same module name is an error where a program imports it; one named as the module ends is another module (`text.tn` is `text`, beside `std.text`).
- The foreign types a source declares belong to its module and are seen where its other names are ([Values, types and pipelines](pipeline.md#foreign) section 4): a host whose types every program should name without importing declares them in a module it opens (the toy's `sym`).

**Foreign types**

- `foreign::<T>(path)` is `carried::<T>(T::NAME, path, Carrier::Obj)`: values of foreign type `T::NAME` are held by Rust type `T`, carrier `obj`. The name is that of a foreign type of one of this library's sources; where two of them declare it, it is written with its source, `SOURCE.NAME` (`library t: Table (table) names the foreign types t.t1.table and t.t2.table: register it with its source, t1.table or t2.table`).
- `path` is the Rust path of `T`, written out: `rust_path!(Sym)`, which gives `lang_files::toy::Sym` in module `toy` of the test `lang_files`. It is not `std::any::type_name`, whose output is not guaranteed stable.
- The registered source must also have a `(foreign NAME obj)` item. Its Rust path (`@rust PATH` or `MODULE::NAME` of `(rust MODULE)`, [The standard library (std)](std.md#rust-paths) section 1) must equal `path`; the toy host writes `(foreign @clone @rust crate::toy::Sym sym obj)`.

<details>
<summary>Details</summary>

**Sources**

- `source`:
  - `about` is a few words of description, written next to the module name when modules are listed (`Module::about`, section 9).
  - From a source only `(import ...)`, `foreign`, `trait`, `type`, `extern`, `impl`, `(infix ...)`, `(prefix ...)`, `(literal ...)` items and definitions (including `def`s with `@junction` and `@convert`) are read ([The standard library (std)](std.md#declarations) sections 1 and 1.1). Its imports name registered sources only.
- `source_file(name, path, text)`: like `source`, with `text` read from the file `path`. Its canonical path is recorded, and `about` is empty.
  - An import of its module, also one whose path names this file, reads this registered source; an import whose path names the file under another name is an error ([Names and modules](modules.md#import) section 3).
  - The `@path` of `(crate ...)` in the source is relative to this file's directory.
  - `tenon_rust::file_libraries` registers the sources of the libraries a program imports this way.

**Literal conversion functions**

- A library that gives a literal a type writes `(literal integer SUFFIX MODULE.FN)` or `(literal string TYPE MODULE.FN)` ([Lexical structure and syntax](syntax.md#literals) section 8).
- `FN` is a `@pure` `extern` whose only parameter is written `@literal NAME` without a type.
- Its code takes `&str` (`Shape::Str`, checked by `install`) and gives a value of `TYPE` or a `Result`.
- The toy host's: `(literal integer s toy.sym_of)`, `(extern @pure (sym_of @literal digits) sym)`, `fn sym_of(digits: &str) -> Result<Sym, Error>`.
- The digit string is given as written (`"0x1f"`), and the function checks the range. `rt::int_literal(digits, bits, signed, name)` reads it as std's integer types do: it gives the word of the number, or the error `number too large; i8 literals are at most 127`.
- **Signed literals**: a library whose type takes the `-` as a part of its literals writes `@signed` on the operand of its prefix operator for the type: `(extern @prefix @pure (- @signed x:i8) i8)`, also as the method of an impl. The conversion function is then given `"-128"`, and the operator is not called for such a literal.
- **A literal 0 refused**: `@nonzero` on a value parameter of an `extern`, also of an impl's method, makes a call that writes the literal 0 there an error of the check ([The standard library (std)](std.md#declarations) section 1).

**Foreign types**

- `carried::<T>(name, path, carrier)`: values of foreign type `name` are held by Rust type `T`, with carrier `carrier`.
  - `float`, `str` and `obj` are all allowed.
  - `word` types are registered with `word` below; `carried` with `word` is an `install` error (section 5).
- `word::<T>(name, path)`: values of foreign type `name` with carrier `word` are held by the integer type `T` (`T: rt::Word`).
  - An integer literal without a suffix (`(literal integer name)`) has the width and sign of `T`: where `T` is a signed integer type of Rust, a decimal one is a number of `T`, with the `-` of a `@signed` operand, and a hexadecimal one its bits; where `T` is an unsigned integer type of Rust, either one is a number of `T`; else a read error (when `T` is `u32`, `0x100000005` is one). Where `T` is a type of the host's own, it is a number of `u64`, converted to `T` by its `rt::Word`.
  - This is the same in process and compiled.
- `TypeId` is checked only for `obj` types (section 5).
- The core holds no sequence of values of its own: a type with parameters, lists too, is an `obj` type whose library holds its elements as it chooses. std's `List<T>` (`tenon_std::List`) holds a list's elements; a run in process holds a `List<Value>` in an object, and a host function takes the `List` of its own element type (`List<Sym>`, `List<i64>`), which std converts once per list and call.

std registers through the same route (`word`, `carried`, `foreign`):

| Foreign type | Rust type | Carrier |
|---|---|---|
| `num` | `i64` | `word` |
| `f64` | `f64` | `float` |
| `u8 u16 u32 u64 i8 i16 i32` | the Rust types of the same name | `word` |
| `f32` | `f32` | `float` |
| `text` | `std::sync::Arc<str>` | `str` |
| `array` | `tenon_std::List<$a>` (`$a` stands for the parameter's Rust type; in process `List<Value>` in an object) | `obj` |
| `dict` | `tenon_std::Dict<$k, $v>` (in process `Dict<Value, Value>` in an object) | `obj` |

**Registry queries**

- `Registry::rust_type(e)`: the `TypeId`, path and carrier registered for the foreign type `e` (an `Elem`, as `Ty::Foreign` holds it).
- `Registry::rust_path(sig)`: the Rust path an `extern` item declares.
- `Registry::crates()`: the `(crate ...)` items of the sources ([The standard library (std)](std.md#crates) section 1), in order of source and item.
  - Each is `Crate { module, name, version, path, git, features, default_features }`.
  - `path` is the directory of `@path`, already joined to the file's directory when the source was read from a file.
  - `git` is the repository of `@git` (`Git { url, reference }`; `reference` is a `GitRef` of `@branch`, `@tag` or `@rev`, `None` for the default branch's head); `features` are the `@feature` names in written order; `default_features` is false with `@no_default_features`.

</details>

### 2.2 Code

The code of each `extern` item (an `extern` method of an `impl` too) is registered by its name with its source.

- Functions: `"sym.size"`, `"toy.memo"`.
- Methods: `"sym.(show sym).show"`, `"toy.(show tally).show"` (source, `.`, `(TRAIT type)`, `.`, method name).
- Short names are not accepted.

**Methods**

- `typed(name, typed!(f))`: the typed host function `f` (section 3).
  - The path of `f` must be the Rust path its item declares (section 5).
- `glue(name, Named { f, path })`: as `typed`, for glue code that calls a Rust function not written for the language the way compiled code calls it (`tenonc tenon`, `tenonc python`, section 10.1); only such code may be the code of an item with a `@rust TYPE`, `@mut` or `@closure` parameter (section 5).
- `on_start(f)`: calls `f(&Start)` each time a program starts running, before the first step.

<details>
<summary>Details</summary>

- An operator written before its operand (`@prefix`, [Function definitions](functions.md#def) section 1) is registered as `"@prefix num.!"`. The same source may also have an infix operator of the same name, `"num.!"`.
- The `extern` of an operator must write `@rust PATH`. Its function is written and registered as any other (section 3), its operands the parameters in order: one or two values, so no function, no `...` and no `@literal` parameter.

**Methods**

- `has_code(name)`, `has_type(name)`: whether this library has already registered the code of the item `name` (`SOURCE.NAME`), or the Rust type of foreign type `name`. Generated registration code registers only what the host has not registered yet (section 10.2).
- `typed`:
  - `name` is a `&'static str` (a literal or `concat!`) and is not copied when interned.
  - This and `glue` are the only ways to register code. std uses `typed` too, and so does operator code (the implementations of `eq`, `ord`, `plus`, `arith` for `num`, and `!`).
- `on_start`:
  - It runs for programs run in process (`execute`, each item of a `Session`, section 6), and for programs compiled to Rust in a process where this library is installed (the generated `run_with`, section 10).
  - One per library: a second call replaces the first.
  - The toy host finds `toy.time_limit` here and clears its cache and counters (section 8).

**Time limits** are not the language's concern: a host that wants one checks it in its own functions.

- The toy host's `upper`, `best`, `memo`, ... start with `if past() { return ...; }`.
- They give the value of the last parameter made into a value of the result type: as is, its `some`, or a list holding only it.

**Errors**

- `the code of f is registered, and its sources declare no extern f`: registering `"f"` when the source declares `t1.f`.

</details>

### 2.3 Declaration-only libraries

`Library::declared(name)` is a library that registers only sources and `opens`, with no code and no Rust types for its foreign types.

`Library::declared_host(name)` is one whose functions are host functions written for the language (section 3), as the host registers them with `typed` where it runs programs; `tenon_rust::declared` makes one (section 10.2).

- A process that installs it can read in, check and lower (`tenon_lang::ir`) programs, but not run them.
- It is for build-time tools (`build.rs`) that read a host's sources in a process without the host's code.
- The code of each of its `extern`s (methods of an `impl` too) is "declaration only"; running into it is an error.
- Registering code or a Rust type for it is an error.

**Macros**

- `rust_path!(p)`: the path of the module it is written in, followed by `p` (`concat!(module_path!(), "::", stringify!(p))`).
  - Names brought in from elsewhere must be written as full paths starting with `crate::`. Otherwise the result is the path of the place of registration, which does not match what the item declares.
- `typed!(f)`: `Named { f, path: rust_path!(f) }`, a function and its path, passed to `typed` or `NativeFn::of`.
  - Generic functions write out the type arguments used at registration (`typed!(skip::<Value>)`); path comparison ignores them.

<details>
<summary>Details</summary>

- The checks in section 5's table that depend on code are not done for it:
  - that each `extern` has code;
  - that each `foreign` item has a Rust type;
  - that code matches its declaration (`@tail` and code that gives a `Tail`, the shapes of parameters and result in `Typed`, Rust paths).
- Reading in and checking run no host code: literal conversion functions are called only when the program starts running ([Lexical structure and syntax](syntax.md#literals) section 8). So programs of a declaration-only library can still be lowered and compiled to Rust.
- Builtin function calls in the IR (`ir::Callee::host`; `ir::callee(builtin)` gives a builtin function's) still have a Rust path, taken from the one its item declares (`@rust PATH` or `MODULE::NAME` of `(rust MODULE)`). So `build.rs` knows which function each `extern` calls without the host's code.
- The shapes of the parameters, whether they are borrowed or taken, and whether `cx` is needed are known only from the code; here `HostFn::sig` is `None`.

**Macros**

- `rust_path!`:
  - When `p` starts with `crate::`, it is this crate's name followed by the rest: in the test `lang_files`, `rust_path!(crate::toy::Sym)` gives `lang_files::toy::Sym`.
  - Otherwise it is the module's path followed by `p`: `rust_path!(Sym)` written in module `toy` there gives the same.

**Errors**

- `NAME is declared without code, which a program read to be lowered does not run`: a run reaches such an `extern`.
- `library t is declared without code, and the code of t.f is registered`; `... and a Rust type is registered for thing`.

</details>

## 3. `NativeFn`

A builtin function's code is a `NativeFn`, made from a typed Rust function that serves both in-process runs and code compiled to Rust.

- A host writes the code of each `extern` as a typed host function (below) and registers it with `Library::typed(full, typed!(f))`; `NativeFn::of` makes the `NativeFn` from it.

<details>
<summary>Details</summary>

**Inside the crate**

- Its shape is `Fn(&Call, Last) -> Result<Value, Error>`, `Send + Sync`.
- `Call` is this call (section 4).
- `Last` is the value of the last argument: `Last::Own(Value)` or `Last::Ref(&Value)`; `get()` borrows, `value()` takes. It is the same for every declaration: an operator's declaration has no last parameter (`Sig::last`), but its last operand is given here too, for a prefix operator its only one. A declaration without parameters, and one whose last is `x:a...` where each argument has its own type, gets `Value::Nothing`.
- The result is a value of the declared result type.
- How a value is passed to the last parameter (through which `@junction` or `@convert` definition) is already decided at check time ([Evaluation](evaluation.md#junctions) section 3). The code sees only values of the declared types.
- The code does not test types again; a wrong `Value` variant is `unreachable!`.

The code of every `extern` (std's too) is made from a typed host function; the other ways exist only inside the crate:

| Way | Form | Has `Typed` |
|---|---|---|
| `NativeFn::of(typed!(f))` | a typed host function (below); this is what `Library::typed` registers | yes |
| `NativeFn::new(f)` (inside the crate) | `f: Fn(&Call, Last) -> Result<Value, Error>`: tag constructor functions made when a program is read | no |
| `NativeFn::with_typed(f, typed)` (inside the crate) | `new`, plus the `Typed` of the Rust function it runs (what `NativeFn::of` makes from a function that does not give a `Tail`) | yes |
| `NativeFn::with_tail(choose, typed)` (inside the crate) | for declarations with a `@tail` parameter: `choose` gives which parameter to call and what value to pass (what `NativeFn::of` makes from a function that gives a `Tail`) | yes |

</details>

#### Typed host functions

- A host's functions are written as **typed Rust functions**. One copy is used both by code run in process and by code compiled to Rust.
- `NativeFn::of` makes the code for running in process from it at registration.
- The parameters, in order:
  1. when needed, the run context `cx: &Cx` (it takes no declared parameter);
  2. one dictionary per constraint of the signature ("Dictionaries" below; also takes no declared parameter);
  3. the declared parameters, with the declared last parameter last.
- The result is converted to a value by `Ret` (section 7). Declarations with a `@tail` parameter give a `Tail` (below).

The kinds of declared parameters and their Rust parameters:

| Declared parameter | Rust parameter | What the derived code gives |
|---|---|---|
| value `x:num`, `text`, `[X]`, `X?`, `(result X Y)`, tuple, foreign type | `Arg`: `i64`, `&str`, `&Sym`, `List<Sym>`, `Option<A>`, `Result<A, B>`, `(A, B)`, ... | reads the evaluated value in `Call::values` |
| function `p:[sym]->[sym]` | `&S`, `S: Step<List<Sym>, List<Sym>>` (a generic type parameter, one per function parameter) | `&RunStep<List<Sym>, List<Sym>>`: `call(cx, x)` converts `x` to a value, runs this parameter through `cx`'s call, and converts the result back to `B` |
| condition `c:[sym]->num` | `&C`, `C: Cond<List<Sym>>` | `&RunCond<List<Sym>>`: `holds(cx, &x)` evaluates through the condition's code and gives `Err` on failure (unlike `Call::holds`, which gives 0 and records the failure) |
| `p:X->Y...` | `&[S]`, `S: Step<X, Y>` | one `RunStep` for each written argument from its position to the last |
| `@tail p:X->Y` | `TailParam<X>` | the parameter's position; `p.on(x)` gives a `Tail<X>` |
| run context | `cx: &Cx`, only as the first | the `Cx` of the run the call is in (section 4) |
| constraint `where a: TRAIT` | `&E`, `E: TRAIT<A>` (a generic type parameter), right after `cx`, one per constraint | in process `&RunDict`: the dictionary the call passes for this constraint |
| `x:a...` where each argument has its own type (`print`) | `&[&dyn Apply<R>]`, as the last parameter | one `RunApply` per argument together with the dictionary of its type; the received value when no argument is written |

**Function parameters**

- Function parameters, like dictionaries (below), are generic type parameters. Two function parameters each use their own type parameter (`retry<C, P, Q>`), because code compiled to Rust gives each argument its own closure type.
- A function parameter's Rust parameter is one of these: `install` rejects a parameter of any value (`Value`) for it, which a call has no value for.
- At registration they are instantiated on the core's `RunStep<A, B>` and `RunCond<A>`: `typed!(retry::<RunCond<List<Sym>>, Syms, Syms>)` (`type Syms = RunStep<List<Sym>, List<Sym>>`).
- `RunStep` and `RunCond` record only the parameter's position, without the call's lifetime. They find this call through the `cx` the host function receives (section 4), so host functions that call function parameters take `cx`.

Some of the toy host's:

```rust
l.typed("sym.size", typed!(size));     // (extern @pure (size s:sym) num), fn size(s: &Sym) -> i64
l.typed("toy.tally", typed!(tally));   // (extern (tally n:num from:tally) tally), fn tally(n: i64, from: &Tally) -> Tally
l.typed("toy.scopes", typed!(scopes)); // (extern (scopes) num), fn scopes(cx: &Cx) -> i64
l.typed("toy.best", typed!(best::<Syms>)); // (extern (best k:num p:[sym]->[sym]... g:[sym]) [sym])
                                       // fn best<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, k: i64, ps: &[S], g: List<Sym>) -> Result<List<Sym>, Error>
l.typed("toy.retry", typed!(retry::<RunCond<List<Sym>>, Syms, Syms>));
                                       // fn retry<C: Cond<List<Sym>>, P: Step<List<Sym>, List<Sym>>, Q: Step<List<Sym>, List<Sym>>>
                                       //     (cx: &Cx, c: &C, a: &P, b: &Q, g: List<Sym>) -> Result<List<Sym>, Error>
l.typed("toy.alt", typed!(alt::<Value>)); // (extern (alt k:num @tail p:a->b @tail q:a->b x:a) b)
                                       // fn alt<A>(k: i64, p: TailParam<A>, q: TailParam<A>, x: A) -> Tail<A>
```

<details>
<summary>Examples</summary>

The toy host's `best` (`tests/toy/mod.rs`, whose `count` makes a negative count 0): it calls each function parameter with the `cx` it receives, after checking its own time limit (`past`, section 8).

```rust
pub fn best<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, k: i64, ps: &[S], g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let mut out: List<Sym> = List::default();
    for p in ps {
        for v in p.call(cx, g.clone())? {
            if !out.iter().any(|o| o.same(&v)) {
                out.push(v);
            }
        }
    }
    out.sort_by_key(size);
    out.truncate(count(k).max(1));
    Ok(out)
}
```

</details>

<details>
<summary>Details</summary>

- The last parameter takes its value the same way as value parameters. A parameter that takes its value (`Value`, std's `List<T>`, `Option` and `Result` of those: the `Arg` types whose `TAKES` holds) gets the value the caller gave up without copying it: the last parameter's always where the call moves it in (`typed!(skip::<Value>)`, std's `id`), one before it in a run in process, which moves an argument in at its last use; a list is copied only where something else still holds it (`Obj::take` takes the object out of its `Rc` where nothing else holds it).
- A function has at most twenty parameters, its dictionaries counted and `cx` not; a declaration with more is an error (below). One whose last parameter is a slice of `Apply` objects has at most three before it, `cx` counted.

**Function parameters**

- The arguments of `p...` are a slice of one type `S`.
- The `A` and `B` of `Step` and the `A` of `Cond`, `TailParam` and `Tail` are `Data` types: types with `Rep` (std's `List<T>` among them), `Value`, and `Option`s, `Result`s and tuples of them; a function of several parameters takes the tuple of them (`Step<(B, A), B>` for std's `fold`).

**Compiled code**

- Code compiled to Rust does not go through `NativeFn`. It calls the same function directly by the Rust path its item declares, and converts by carrier as `Arg` and `Ret` do (section 10.6).
- The function parameters it passes are generated closures. rustc monomorphizes the host function on the closure types, and per-element calls are direct calls.
- The numbers `Step::id` gives differ from those in process, but which have numbers and which are equal is the same.

</details>

#### Word fast path

In process only, `NativeFn::of` also makes code on words for some typed host functions.

<details>
<summary>Details</summary>

- It applies to functions whose parameter and result shapes are all words (Rust integers, carrier `word`) and that do not take `cx` (the implementations of std's `num` operators).
- When every argument of a call is a value, the executor combines the arguments' word code and the host function into one closure, with the host function inlined in it. It makes no `Value`, `Call` or `Cx`.
- For a function of two words, an operand that is a number literal or a number in the frame is read by that closure itself, not by code of its own.
- For method calls, the dictionary must be known and the implementation must be an `extern` that takes no dictionary.
- Dictionaries running such a method also call it on words.
- The executor does not know which function is called. Code compiled to Rust calls the same function by the declared path, and rustc inlines it (section 10.6).

</details>

<a id="dictionaries"></a>
#### Dictionaries

The host function of an `extern` constrained by `where` (`(extern @pure (distinct l:[a]) [a] where a: eq)`) receives the implementation each constraint needs as a **generic type parameter**, not as a runtime handle.

**One Rust trait per Tenon trait, given by the library that declares the trait**

- The `trait` item writes `@rust PATH` (the path of the Rust trait). A method whose name is not a Rust name (`==`, `+`, and `self`, `Self`, `super`, `crate`) writes `@rust NAME`; one named by another Rust keyword is `r#NAME` in Rust ([Traits and impls](traits.md#trait) section 1).
- The Rust trait has one type parameter `A`, the Rust type of the trait's parameter.
- Methods follow the core's convention: `fn NAME(&self, cx: &Cx, x0: &A0, ...) -> Result<R, Error>`.
  - The parameters are all of the method's parameters (the last parameter last), all borrowed.
  - `Ai` and `R` are the Rust types of the parameter and result types the method declares (the trait's parameter is `A`).

std's:

```rust
// (trait @equality @rust tenon_std::num::Eq (eq a) @pure @rust eq (== x:a y:a) num)
pub trait Eq<A> { fn eq(&self, cx: &Cx, x: &A, y: &A) -> Result<i64, Error>; }
// (trait @display @rust tenon_std::io::Show (show a) @pure (show x:a) text)
pub trait Show<A> { fn show(&self, cx: &Cx, x: &A) -> Result<Arc<str>, Error>; }
```

**Shape of the host function**

- After `&Cx` (when taken) comes one `&E` parameter per constraint of the signature, with `E` bounded by the Rust trait.
- They are in the order the signature writes the constraints: variables by first appearance in the signature, the same variable's by the trait's full name ([Traits and impls](traits.md#constraints) section 3).

```rust
pub fn distinct<A, E: Eq<A>>(cx: &Cx, eq: &E, l: List<A>) -> Result<List<A>, Error> { ... }   // tenon_std::list
pub fn eq_list<A, E: Eq<A>>(cx: &Cx, eq: &E, x: &List<A>, y: &List<A>) -> Result<i64, Error> { ... } // (impl (eq [a]) ... where a: eq)
fn eq_table<K: Eq<Value>, V: Eq<Value>>(cx: &Cx, ks: &K, vs: &V, a: &Table, b: &Table) -> Result<i64, Error> // where k: eq, v: eq
```

- Methods are called as in Rust: `eq.eq(cx, a, b)?`.

**In process**

- At registration the generic function is instantiated on `Value` and `RunDict`: `typed!(distinct::<Value, RunDict>)`. The derived code gives the `i`th dictionary parameter the call's `i`th dictionary.
- A library uses the macro `run_dict!` to implement each of its Rust traits for `RunDict` (the library's trait, the core's type, which the orphan rule allows):

```rust
tenon_lang::run_dict! {
    impl<A> Eq<A> { fn eq(x: &A, y: &A) -> i64; }
    impl<A> Show<A> { fn show(x: &A) -> Arc<str>; }
}
```

<details>
<summary>Details</summary>

**One Rust trait per Tenon trait, given by the library that declares the trait**

- Only traits that constrain some `extern` must write `@rust`: for each constraint of each `extern` (methods of an `impl` too), `install` checks that its trait has one.
- A program's traits do not write it, and a program cannot write `extern` either.
- There are also `tenon_std::num::Ord<A>` (`lt le`) and `tenon_std::num::Arith<A>` (`add sub mul div`, and `neg`, which takes one value; the result is `A`).

**Shape of the host function**

- rustc checks whether `E` satisfies the trait; `install` only checks the count and positions of the dictionary parameters (section 5).

**In process**

- The core's `RunDict` is one dictionary the call passes.
- Each method calls `RunDict::call(cx, k, (x, y))` by its position in the trait, `()` for a method without parameters (std's `zero`):
  - the arguments are turned into values through `Data` (`Value` is borrowed as is);
  - the dictionary's `k`th method runs in `cx`'s run;
  - the result is turned back through `Data`. `A` must be `Data`.
- When the dictionary is structural ([Traits and impls](traits.md#builtin-traits) section 7), the `eq` method is just `Value::same` and the `show` one writes by structure, with no method run. So `distinct` on structural elements does not go through the impl.

**`x:a...` where each argument has its own type** (`(extern (print x:a...) where a: show)`)

- A generic type parameter can be only one type, so this parameter is a slice of the core's `Apply<R>` objects, `&[&dyn Apply<R>]`.
- `apply(cx, k)` applies the `k`th method (a method taking only this one value) of the constraint's trait for this argument's type to this argument. `R` is a Rust type that takes that method's result (section 7): `Arc<str>` or `String` of `show`.
- It is the last parameter of the host function (`EachArg`; the function has no declared last parameter), and this constraint gets no separate dictionary: `print` is `fn print(cx: &Cx, xs: &[&dyn Apply<Arc<str>>]) -> Result<(), Error>`.
- In process each argument is a `RunApply` (the value and its `RunDict`), and the received value when no argument is written; one dynamic call per argument.

</details>

#### `@tail` parameters

The result of a builtin function whose declaration has `@tail` parameters is the value from calling one of those parameters ([The standard library (std)](std.md#declarations) section 1).

- Its host function does not call that parameter. It gives a `Tail<A>` (or `Result<Tail<A>, Error>`): which one to call (`p.on(x)`) and the value to pass it.
- std's `if` is `tenon_std::pipe::if_then`: `fn if_then<A, C: Cond<A>>(cx: &Cx, c: &C, p: TailParam<A>, q: TailParam<A>, x: A) -> Result<Tail<A>, Error>`, registered as `if_then::<Value, RunCond<Value>>`.

<details>
<summary>Details</summary>

- The code that calls the builtin function makes the call, so when the call is in tail position, that parameter's argument is in tail position too.
- When other code runs it with `NativeFn::call`, it makes the call itself through `Call::run`.
- `HostRet` tells the kinds of result apart: `Ret` types are converted to values, and `Tail` hands over the call.

</details>

#### `Typed`

Code made by `NativeFn::of` keeps a description of its Rust function, given by `NativeFn::typed()` and `Builtin::typed()`.

- `install` uses it to check paths, dictionaries, carriers and Rust types (section 5).

<details>
<summary>Details</summary>

| Field | Meaning |
|---|---|
| `path` | the path `typed!` wrote |
| `sig` | its `std::any::type_name` as a `fn` type |
| `params` | the shapes of the parameters, without `cx`: first one `Shape::Dict` per dictionary, then the declared parameters', with the last parameter last |
| `borrowed` | bits by `params`: bit `i` is 1 when parameter `i` is borrowed (`&T`, `&str`, std's `&List<T>`, function parameters, dictionaries, and their `Option`s, `Result`s and tuples) and 0 when taken |
| `takes` | bits by `params`: bit `i` is 1 when parameter `i` takes its value whole (`Arg::TAKES`: `Value`, std's `List<T>`, their `Option`s and `Result`s), so a call that gives the argument up hands it over without copying |
| `result` | the shape of the result |
| `fallible` | gives a `Result` |
| `takes_cx` | the first parameter is `&Cx` |

- Builtin function calls in the IR use it:
  - `ir::HostFn`: the path its item declares;
  - `ir::HostSig`: each parameter's shape (dictionaries first; `HostSig::args()` is the rest), borrowed or taken, taken whole or not (`HostParam::takes`), the result, `fallible`, `takes_cx`.
- Every builtin function with registered code has a `Typed`, so every `HostSig` in the IR comes from it. For declaration-only libraries the `HostSig`s are all `None` (section 2.3).

**Structural impls**

- Whether an implementation of `eq` or `show` is structural is marked by the `impl` item in the source (`(impl @structural (eq sym) (extern ...))`, [Traits and impls](traits.md) section 2), independent of how the code is registered.
- Unmarked ones always run their code.
- The code of the toy host's `(eq sym)`, `(show sym)` and `(show tally)` is just `Foreign::same` and `Foreign::show`, so they are marked.
- std marks `(eq num)`, `(eq T)` for each other number type `T` (`u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `f32`, `f64`), `(eq text)`, `(eq [a])`, `(eq a?)`, `(eq (dict k v))`, `(show num)` and `(show text)`.

**Errors**

- `(extern @pure (t.t1.f l:[a]) [a] where a: t1.weighed): trait t.t1.weighed declares no Rust trait: write (trait @rust PATH (weighed a) ...) in its source`: a trait that constrains an `extern` declares no Rust trait.

</details>

## 4. `Cx`, `Step`, `Fun`

A host function reaches the run it is in through `Cx`, and calls its function parameters through `Step`, `Cond` and `Fun`.

**`Cx`**

- The run context a host function sees, passed explicitly as the first parameter, not kept in thread state.
- Function parameters also take it when called (`Step::call(cx, x)`).

Its methods:

- `state::<T>()`, `with_state(v, f)`: the state stack.
  - `state` gives the innermost `T`.
  - During `f`, `with_state` puts an `Rc<T>` innermost, visible to this run and the runs it starts (the toy host's `scope` puts a `Depth` one level deeper, and `scopes` reads it).
- `scoped(f)`: runs `f` as a scope: assignments inside last until it ends. In a program compiled to Rust this also opens a scope for the generated code's global variables, `rt::scope`.
- `output(text)`: writes `text` to this run's output sink (section 6, `Options::output`); std's `print` writes a line this way.
- `args()`: the arguments of this run (section 6, `Options::args`), which `args` of the module `std.sys` gives.

**`Step`, `Cond`**

- The function parameters and conditions a typed host function receives; all take the `cx` the host function receives.
- `Step<A, B>`: `call(cx, x) -> Result<B, Error>`, `id(cx)` (as `Fun::id`), `name(cx)`.
- `Cond<A>`: `holds(cx, &x) -> Result<bool, Error>`, `id(cx)`, `name(cx)`.

**`Fun`**: a function parameter made into a handle that can be called repeatedly. A host gets one from `Compiled::function`; inside the crate, the call's `Call::fun(i)` makes it.

- `call(x)`: runs it on `x`, as a separate run, one level deeper. `call_with(x, state)` puts `state` innermost on the state stack while it runs.
- `Compiled::function(full)`: the definition in the program with full name `full` that has no parameters except the last parameter, made into a `Fun` (`None` when there is no such definition), for code outside the program to call.

<details>
<summary>Examples</summary>

The toy host's `scope` and `scopes` (`tests/toy/mod.rs`): `scope` runs its function parameter with one more `Depth` on the state stack, and `scopes` reads the innermost one.

```rust
struct Depth(i64);

pub fn scope<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, p: &S, g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let d = cx.state::<Depth>().map_or(0, |d| d.0);
    cx.with_state(Rc::new(Depth(d + 1)), || p.call(cx, g))
}

pub fn scopes(cx: &Cx) -> i64 {
    cx.state::<Depth>().map_or(0, |d| d.0)
}
```

</details>

<details>
<summary>Details</summary>

**`Call`** (inside the crate)

- Each time the core calls a builtin function it makes a `Call` on the stack: the parameters the call writes, the evaluated values of value parameters, and the run it is in.
- The code `NativeFn::of` derives reads the typed host function's parameters from it.
- `Call` and the methods that read it exist only inside the crate (used by derived code and tag constructor functions); hosts do not see them.
- Value parameters are evaluated by the language before the code runs, by the declaration and in the order written; an argument that is a global variable is read directly.
- So are parameters like `print`'s `x:a...` where each argument has its own type.
- The code does not see how the arguments were written.

**`Cx`**

- In process, the derived code gives one to each host function call. It borrows the state stack and depth of the run it is in and records this call; `RunStep` and `RunCond` run this call's function parameters through it.
- A run of a program compiled to Rust makes one with `Cx::new()` (done by `rt::run`, section 10.2), and host functions all receive it; it counts no calls.
- `Fun::call` is its own run and starts from an empty state stack (`call_with` puts one in).

Run numbers are not part of the language: a host that needs to keep records per run numbers them itself.

**`Step`, `Cond`**

- `&S` is also a `Step` (and `&C` a `Cond`), so `&dyn Step<A, B>` can be a type argument. A host erases types in its own code as it needs: a function taking `&S` may hand it on as `&dyn Step`, so the code it calls need not be generic.
- In process the derived code gives `RunStep<A, B>` and `RunCond<A>`: the call's `i`th parameter, run in the call's run through the call `cx` recorded (`Call::run`).
- `id` and `name` make a `Fun` from this call each time they are used. A host that uses them repeatedly keeps the result itself.

**`Fun`**

- `id()`: tells functions apart in cache keys.
  - Two functions that may give different results in one process never share a number, and the same unchanged item always has the same number.
  - A definition passed as is has its own number wherever it is written; anything else has the number of the written item; items made at run time each get a new number.
  - In a program that redefines a library or prelude function it starts with, the shared items get other numbers in it.
  - A function that reads variables of the run it is in is `None`, and its results should not be cached.
  - But a written item that reads variables of the run it is in still has the written item's number when this run has bound no local variable before it in the code (and has no parameters and no last parameter). When one was bound before it, it is `None`.
  - The items fed at once in a session are one run, and variables left by items fed earlier count as bound.
  - A function value that does not copy variables of the run it is in has a number; one that copies them is `None`.
  - Not counted: variables it binds itself before reading them (earlier assignments in a sequence, names bound by `case` branches), and those in the body of an expanded `@inline` function, including parameters a call leaves for the previous step's output (`(index 0) |> (else 0) |> list.one` has an `id`).
- `name()`: the function name, or the span it was written as in the source text (as is; the same as in section 6's depth errors), used in error reports.
- `Compiled::function`:
  - Its call is its own run (depth limit 2000 by default).
  - Calling it inside a run (`execute_then`) borrows the `Compiled`.
  - A host's tests get definitions in the library's sources this way and call them like a function parameter a builtin function receives.

</details>

<a id="install"></a>
## 5. `install`, `check` and consistency checks

`install` puts the libraries into the process once and checks that their code matches their sources; `check` does the same checks without installing.

**`install(libs)`**

- Called once per process; installs exactly `libs`, in the given order.
- The core adds no library: the standard library `std` is also written out by the host (`install(vec![tenon_std::library(), toy::library()])`), usually first, so its source is read first.
- A host's entry point calls it first and panics on failure.
- Calling `install` again with the same set of libraries (compared by library names in order) does nothing and gives the first call's result; another set is an error.
- When an item in a source is misread (`extern` declarations, `foreign` items, `trait` items, ...) or the source of an opened module has a check error, `install` returns an error.
- A release build whose libraries all have code does not read the sources no program needs: an error of such a source is given where a program imports it. A host tests its libraries in a debug build or with `check`, which read every source (below).

**`check(libs)`**

- Does the same checks without installing: it judges `libs` as `install` would beside the libraries installed, with the same errors. A library of the name of an installed one, or a source of the module of one, takes its place.
- It also reads each source of `libs` no program opens as a program that imports it does, its `def`s and `impl`s too, so it gives the errors of such a source that `install` leaves to the import.
- Names are found in the installed libraries and in all of `libs`, by the rules of any source: an `impl` names the traits and types of its own source before it and of the modules it imports before it.

<details>
<summary>Details</summary>

**`install(libs)`**

- What it does, in order:
  1. checks names, imports, the Rust types and their paths (the errors that start with `library NAME:` in the table under **Errors** below);
  2. builds the registry (leaked as `&'static`);
  3. reads the sources in dependency order: foreign types, type definitions, notations, types, traits, `extern` declarations together with their code (checking each way the code must match the declaration), the prelude. A table asked for while it is read, which would wait for itself, is an `install` error instead: `the prelude is needed while it is read`.
- Who installs what: the language-file tests of `tenon-lang` and `tests/host.rs` install `[std, toy]`; the unit tests install `[std, table]`; `tests/bare.rs` installs only one library without std (section 5.1).
- `installed()` gives the registry `Registry`; when nothing is installed it panics.
- The registry is set before code is checked; when the check fails, the registry stays and `install` returns an error.

**When a source is read**

- A debug build, and any build where a library is registered without code (`Library::declared`), reads the declarations of every source at `install`.
- A release build whose libraries all have code reads at `install` only:
  - the sources every program opens;
  - those that declare something that holds in every program, whether it imports them or not: a notation (`@written`), a type `@rust Option` or `@rust Result`, a trait `@equality`, `@order` or `@display`;
  - those that one of these needs: it imports them, or writes the whole name of their module before a name (`std.num.num`).
- Every other source is only searched for these attributes. The first import that reaches it reads it, after the sources it needs: the import of a program, of a file, of a session or of another source that is read. It is read once for the process; several threads may import at the same time.
- Programs mean the same, print the same and give the same errors either way. An error that names what a program could import also knows the functions and types of the sources not read: it looks in their texts.
- `Registry::builtins`, `Registry::module_listing` and `ir::module_externs` first read the sources they tell about.
- Where the errors of a source not read at `install` are given:
  - an error in one source (an item misread, an import of no registered source, an `extern` without code or with code that does not fit, a foreign type without its Rust type) is given by each import that reaches the source, at its place in the source; one without a place there is at the import. An import of other sources does not give it;
  - an error about two sources (an import cycle, a Rust type registered for a name both declare) is given by the import that reads the second. Two notations that clash, two types `@rust Option` (or `@rust Result`) and two traits of one role are always errors of `install`;
  - code registered for `SOURCE.NAME` that the source does not declare is an error of the import that reads `SOURCE`; a Rust type or code that fits no source of the library is one of the import that reads the last source of the library;
  - the names of modules and what `opens` names are always checked by `install`.

**When the methods of an `impl` are read**

- A method of an `impl` that does not fit its trait is an error of the library's source, whether or not a program uses the `impl`: its parameters, result, `@pure`, attributes, `where`, code and Rust path are checked with it.
- `install` reads the `impl`s of the sources every program opens (an error is `lib/w.tn:5:16: ...`). Those of any other source are read where a program imports it.
- A release build whose libraries all have code starts faster: of an `impl` whose methods are all `extern`, in a source every program opens, `install` reads the head, the names and number of the methods, and each `extern`'s name, `@rust` path and `where`. The rest is read when a method of it is first used, with the names as they were when the `impl` was read.
- There, a method that does not fit fails when a program calls it, with the error `install` gives in a debug build. `ir::lower`, `ir::compile` and `check` read every method first, and give the error.
- Things that list method declarations by name or module (`ir::extern_methods`, `ir::module_externs`, `:browse` of `tenon repl`) read them all first, in the order the `impl`s were read.

**`check(libs)`**

- It changes nothing a program of the process sees. What it reads (about 1 MB with std) is kept for the rest of the process.
- The unit tests `install_reports_*` in `src/tests/builtins.rs` use it to check each kind of error report. The one about the foreign type `tally`, which is not an element, is in `tests/host.rs`.

**How shapes match types**

| Shape | Matches |
|---|---|
| `Value` (any value) | any type |
| `&RunStep<A, B>` | a function type `X->Y` (`A` against `X`, `B` against `Y`); for one of several parameters `A` is a tuple of them |
| `&RunCond<A>` | a function type `X->Y` whose result's carrier is `word` |
| `&[RunStep<A, B>]` | a function parameter written with `...` |
| `TailParam<A>` | a `@tail` function parameter `X->Y` (`A` against `X`) |
| `&[&dyn Apply<R>]` | `x:a...` where each argument has its own type |
| the result `()` | a declaration with no result |
| `i64`, `i32`, `u8` and the like | types with carrier `word` registered with this Rust type |
| `f64`, `f32` | types with carrier `float` registered with this Rust type |
| `&str`, `String` | types with carrier `str` |
| `&T`, and `T` as a result or inside another shape (`T: Foreign`) | a foreign type whose Rust type's `TypeId` is `T` |
| a type whose `Shape::Obj` names the shapes of its type arguments (std's `List<T>`, `&List<Value>`) | the foreign type of that `TypeId`, each type argument matched against its shape |
| `Option<A>` | `X?` |
| `Result<A, B>` | `(result X Y)`, `A` against `X` and `B` against `Y` |
| `(A, B)` | tuples |

- For `&RunCond<A>` only the carrier counts; `num` is not recognized by name. A function giving a `word` can take either, depending on whether the host wants the value or only true or false.
- For `str` only the carrier counts, not the `TypeId`, but for the types below.
- A host function's integers and floats, wherever they are (parameters, results, parts of options, tuples and lists, what a function parameter takes and gives), are of the one Rust type registered for the declared type: `num` is `i64`, `u8` is `u8`, `f32` is `f32`. Another Rust type is an error that names both (`u32 for num: num is i64`); nothing is converted. A Rust function on another type is called from a host function that converts as it chooses: `(extern (low32 n:num) num)`, `fn low32(n: i64) -> i64 { n as u32 as i64 }`.
- A Rust type of the host's own with carrier `str` (its `Shape` names a type `Rep` is not implemented for in `tenon-lang`) holds only the foreign type registered with it. A foreign type with carrier `str` held as another Rust type than `Arc<str>` is taken and given only as that type.
- Shapes are written in error reports as: `a word`, `a float`, `a text`, `a tally` (the foreign type's name), `an array of ...` (a foreign type and the shapes of its type arguments; `an` before a name that starts with a, e, i or o, `a` before any other), `none or ...`, `a Result of ... or ...`, `any value`, `a function from ... to ...`, `a condition on ...`, `several of ...`, `the context`, `a @tail parameter on ...`, `a @tail parameter's call on ...`, `a dictionary`, `a value with its dictionary giving ...`, `no value`.

**Errors**

- `the libraries std toy are installed; std cannot be installed too`: `install` with another set (first the installed ones, then this call's).
- `no libraries are installed: call tenon_lang::install first`: the panic of `installed()`.
- `toy/sym.tn:8:1: ...`: a misread item or a check error in a source, at its place ([Checks and warnings](errors.md#positions) section 0), from `install` and `check`. Code that does not fit its declaration is an error at the `extern` item.

The consistency checks and their error reports (`NAME` is the library name, `t` is the test's library name and `t1` its source):

| Check | Error report |
|---|---|
| The modules of the sources of all libraries are distinct | `library t: module t.t1 has two sources` |
| Sources can be read as items (balanced parentheses, closed strings) | `t/t1.tn:4:1: unclosed form: ...`, `t/t1.tn:4:29: unexpected ): it closes no (` ([Checks and warnings](errors.md#reading) section 1.10) |
| The carrier of a `foreign` item is known | `t/t1.tn:2:16: thing: unknown carrier words` |
| What `opens` names is one of this library's sources | `library t opens module t.list, which is none of its sources` |
| What a source imports is a registered source | `t/a.tn:2:9: import nosuch: no source is registered as nosuch; a registered source imports only registered sources` |
| The imports of sources are in no cycle | `library t: import cycle: t.one -> t.two -> t.one` |
| A full name is declared once | `t/t1.tn:4:1: t.t1.f is declared twice` |
| An `extern` whose name is no Rust name, or a Rust keyword without a raw form, writes `@rust PATH` | `t/t1.tn:3:1: extern @prefix ~: ~ is no Rust name: write @rust PATH`, `... extern self: self is a Rust keyword with no raw form r#self: write @rust PATH` |
| An `extern` has at most twenty parameters, its constraints counted | `t/t1.tn:2:10: f: an extern takes at most 20 parameters, its constraints counted; found 21` |
| Each `extern` method of an `impl` fits the trait's: parameters, result, `@pure`, and no method missing or extra | `lib/w.tn:5:16: (extern @pure (show x:num) text): the method show of (show w) is declared (show x:w) text`, `... (impl (eq w)): == is @pure in eq, and its extern is not`, `... (impl (ord w)) has no <=: write (def (<= x y) ...)`, `... same is no method of eq; its methods: ==` |
| The code of a full name is registered once | `library t: the code of t.t1.f is registered twice` |
| Each piece of code has an `extern` in this library | `library t: the code of t.t1.g is registered, and its sources declare no extern t.t1.g` |
| Each `extern` (methods of an `impl` too) has code | `library t: extern t.t1.f has no code: register it`, `library t: extern t.t1.(show num).show has no code: register it` |
| A Rust type is registered once | `library t: the Rust type of table is registered twice` |
| A name that two sources of the library declare is registered with its source | `library t: Table (table) names the foreign types t.t1.table and t.t2.table: register it with its source, t1.table or t2.table` |
| Types with carrier `word` are registered with `word` | `library c: u64 (cw) is carried as word: register it with Library::word` |
| A registered Rust type has a `foreign` item in this library | `library t: Table (table) is registered for the foreign type table, which its sources do not declare` |
| Carriers agree | `library t: the foreign type table is carried as word; its Rust type Table is carried as obj` |
| Each `foreign` item has a Rust type | `library t: the foreign type t.t1.thing has no Rust type: register it (Library::foreign)` |
| The notations of all sources (`@written`) are well formed, each type has one at most, no two types share one or read alike, and each printed form reads back (all rows: [Lexical structure and syntax](syntax.md#types) section 4) | `twin.tn:4:7: @written "[_]" is declared on array and on boxed: one type has it` |
| At most one type definition of all sources has `@rust Option`, of one parameter and two tags, one carrying it ([Sum types, case and type definitions](sums.md#type-definitions) section 2) | `lib/m.tn:3:7: @rust Option is declared on opt and on maybe: one type has it` |
| At most one has `@rust Result`, of two parameters and two tags, one carrying the first and one the second | `lib/m.tn:3:7: @rust Result is declared on result and on tried: one type has it` |
| The code of a declaration with a `@tail` parameter is a typed host function that gives a `Tail`, and the declaration of code that gives a `Tail` has a `@tail` parameter; `TailParam` lines up with the `@tail` parameters, and the `A` of `Tail<A>` matches the parameter type of each `@tail` parameter | `(extern (t.t1.plain @tail p:a->a x:a) a): a parameter is @tail, so its code is a typed host function that gives a Tail`, `(extern (t.t1.tail_first p:a->a x:a) a): its code gives a Tail, so a function parameter is @tail`, `... takes a @tail parameter on any value as parameter 2` |
| The code of a declaration with a `@rust TYPE`, `@mut` or `@closure` parameter is registered by `glue` | `(extern (t.t1.plain @rust u64 x:a) a): @rust x: its code is a host function written for the language, which takes the language's values; @rust is for a library declared by its source alone`, `... @mut x: ...`, `... @closure f: ...` |
| Traits that constrain an `extern` (methods of an `impl` too) all declare a Rust trait (checked for declaration-only libraries too) | `(extern ...): trait M.T declares no Rust trait: write (trait @rust PATH (T a) ...) in its source` |
| Code with `Typed` takes dictionaries right after `cx`, one per constraint (except the constraint of `x:a...` where each argument has its own type) | `(extern @pure (t.t1.f l:[a]) [a] where a: eq): tenon_lang::tests::builtins::no_dictionary (...) takes 0 dictionaries right after the context; it takes one for each constraint of the declaration, 1` |
| Code with `Typed`: the number of parameters (not counting dictionaries) | `(extern ...): PATH (SIG) takes 2 parameters` |
| Code with `Typed`: the shape of each parameter | `(extern @pure (t.t1.f x:num) num): tenon_lang::tests::builtins::text_of (fn(&str) -> i64) takes a text as parameter 1`, `... takes a tally as parameter 1` |
| Code with `Typed`: the shape of the result | `(extern @pure (t.t1.f x:num) num): ... gives a text` |
| Code with `Typed`: each number and float is of the Rust type registered for its declared type, and each text of a type of the host's own of that type alone (above) | `(extern (t.t1.f x:num) num): PATH (SIG) takes as parameter 1 u32 for num: num is i64`, `(extern (t.t1.f i:num) u8): ... gives u64 for u8: u8 is u8`, `... gives parameter 1 u64 for u8: u8 is u8` (what it gives a function parameter), `... takes as parameter 1 host::Millis for num: num is i64`, `... takes as parameter 1 str for label: label is held as host::Label, not as Arc<str>` |
| The `R` of `&[&dyn Apply<R>]`: what each method of one parameter of the constraint's trait gives | `... takes as parameter 1 a word for text, which show gives` |
| Code with `Typed` takes `&Cx` only as the first parameter | `(extern (t.t1.context_second n:num t:sym) num): host::context_second (...) takes the context as parameter 2: a host function takes it first` |
| The item of code with `Typed` declares a Rust path, equal to the one `typed!` gives (`crate::` is the crate that registers it; type arguments of generic functions are not compared) | `... is registered, and its item declares no Rust path: write (rust MODULE) in its source or @rust PATH on it`, `... is registered, and its item declares the Rust path crate::other::f` |
| Each `foreign` item with a registered Rust type declares a Rust path, equal to the registered one | `library t: the foreign type thing declares no Rust path: write (foreign @rust host::Thing ...)`, `library t: the foreign type thing is declared @rust crate::Other, and its Rust type is host::Thing` |
| A source has at most one `(rust MODULE)` item, an item at most one `@rust`, and paths use `::` | `t/t1.tn:2:1: a source has one (rust MODULE)`, `... @rust is written once`, `... a Rust path is written with ::, not .: host.f` |

</details>

<a id="missing-hooks"></a>
### 5.1 Missing hooks

The forms and roles the core recognizes are all given by the sources of the installed libraries ([The standard library (std)](std.md)):

- `X?`, `[X]` and every other notation are the ones the sources declare with `@written` ([Lexical structure and syntax](syntax.md#types) section 4).
- The values held as Rust's `Option` or `Result` are those of the type definition with `@rust Option` or `@rust Result` ([Sum types, case and type definitions](sums.md#type-definitions) section 2).
- The types of literals are set by the visible `(literal ...)` items.
- Values are written with the `@display` trait.
- `==` is a method of the `@equality` trait.
- The `@equality` and `@order` traits are used only through their methods: `==`, `<` and `<=` are operators that libraries declare with `(infix ...)` items.

When no library gives one of them, installing still works, and only using it is an error (below).

<details>
<summary>Details</summary>

- The test `tests/bare.rs` installs one library without std: a type `w` with word carrier, `+`, a few `extern`s, and a module `lits`, not opened, which writes `(literal integer w)`.
- It runs a program and checks each row of the table below. `install` is once per process, so it is a separate test program.

**Errors**

| Use | Error report |
|---|---|
| A program writes `X?` or `[X]` (a check error; in a registered source an `install` or `check` error) | `unknown type w? of parameter x; known: w, (A, B) and A->B`, `... unknown type [w] ...` |
| A typed host function takes or gives an `Option` or a `Result` (an `install` or `check` error) | `(extern @pure (m.maybe x:w) w): PATH (SIG) takes or gives an Option, and no installed source declares a type @rust Option`, `... takes or gives a Result, and ... @rust Result` |
| A literal has no visible binding (a check error) | `no (literal integer ...) is visible: 3 has no type`, `no (literal string ...) is visible: "a" has no type` |
| Giving a value to be written (a check error; the same when a session writes the value of an item) | `the program writes its value one: no installed source declares a trait @display`, `the session writes its value: ...` |
| A program's type writes `@written` | `NAME: @written is declared by a registered source` |

- `== is no infix operator here: ...`: writing `==`, `<` or `<=` when no library declares them.
- `unknown trait`: a trait written in `where` that does not exist.

</details>

<a id="running"></a>
## 6. Running

A host reads, checks and runs programs through `Program`, `run`, `execute` and `Session`; every error is an `Error`.

**`Program`**: the state of reading a program.

- `Program::new()` is in module `program`, as every program is ([Names and modules](modules.md#import) section 3); the files it imports are counted from the current directory.
- `Program::in_dir(dir)` is the same with imported files counted from `dir`, the directory of the program's file.
- `read(text)` reads a piece of source text. Positions in it are written with the text's name (`Text::named`), `<source>` where it has none ([Checks and warnings](errors.md#positions) section 0).
- `finish()` checks and gives `(Compiled, warnings)`.

**Running a program**

- `run(source, &options)`: reads, checks and runs, giving `Outcome { value, warnings }`. `source` is as for `Program::read`, `impl Into<Text>`.
- `execute(&compiled, &options)`: runs a program already read, giving `Ran { value, written }`.
  - `value` is the value of the last top-level statement (none when the last is a definition or assignment).
  - `written` is the text written by its type's `show`.
- `execute_then(&compiled, &options, f)`: as `execute`, then calls `f` in the program's outermost scope (global variables still have the values the program gave), giving `(Ran, the result of f)`. Tests use it to call library code under the default program's variables.

**`Options { max_depth, output, args }`**

- `max_depth` is the most levels of nested calls, 2000 by default (`Options::default()`) ([Function definitions](functions.md#redefinition-recursion) section 6), of a run in process; a program compiled to Rust does not count calls and does not read it.
- `output` (`Option<Rc<dyn Fn(&str)>>`) is this run's output sink. Each `Cx::output(text)` in a host function calls it once, giving `text` (std's `print` gives each written line with its newline, `"a 1\n"`).
- `args` (`Option<Rc<[String]>>`) is the program's arguments. `None` (the default) is those of the run that started this run, none at the outermost level.

**`Error`**

- Errors from reading, checking and running are all `Error`. `run`, `execute`, `install`, `check` and native code all return `Result<_, tenon_lang::Error>`.
- The message is private: `Error::new(msg)` makes one, `message()` reads it, and `Display` writes it, the message alone. Where a library function run in process gave an error of its own, `function()` is its full name (`M.NAME`).
- `position()` gives where in source the error is, a `Position` (`path()`, `line()`, `column()`, the column in characters, `Display` `PATH:LINE:COL`), none where it has no place ([Checks and warnings](errors.md#positions) section 0). `Error::new` makes one at no position and `at(position)` puts one; reading, checking and running put theirs, and an error a host function gives takes the position of its call.
- `report()` is the line a command writes for it, `PATH:LINE:COL: M.NAME: MESSAGE`, without the position or the function where it has none; `tenon`, `tenon repl`, `tenonc`, a compiled program's `main`, the Python module and the site all write that line.
- A panic of a host function goes through the run to whoever started it. A host that catches it finds the global variables, the output sink and the states as they were before the run, and a `Session` as it was before the text fed; the next run is not affected. This is the same in process and compiled.

**`Session`**: an interactive session ([Interactive sessions](repl.md)), a program that grows item by item.

- `Session::new(libs)` installs `libs` (as `install`) and starts a program in module `program`.
- `feed(text)` (`text` as for `Program::read`, `impl Into<Text>`) reads the items of `text` as the next items of the program, checks only the new ones, runs them, and gives `Reply { value, shown, ty, warnings }`:
  - `value`: the value its statement gives; none for definitions, imports and assignments;
  - `shown`: the text written by the type's `show`, with text in quotes; function values, and values whose type holds one and has no `show`, are written as their type;
  - `ty`: the type of the value (a `Ty`);
  - `warnings`: leaves out two kinds that mean nothing in interactive use.

**`shell::main(libs, args)`**: the body of the command `tenon`.

- It installs `libs` and, by `args` (without the program name), runs `FILE`, `-e SOURCE` or `-` (read from stdin), each with the program's arguments after it, or `repl` to start an interactive session. `shell::args()` gives the process's arguments without its name.
- The bin `tenon` installs std and the library `std.sys`. A host's bin that installs its own libraries is named `tenon-LIBRARY` by the same pattern, with the same usage, so they do not overwrite each other in one target directory.

<details>
<summary>Examples</summary>

Installing, then reading, checking and running a program with an output sink that collects what `print` writes, from `tenon-rust/toy-build/tests/compiled.rs` (abridged: `text` is the program's source, and `outcome` puts the printed lines and the result into one text):

```rust
fn run(f: impl FnOnce(&Options) -> Result<Option<String>, Error>) -> String {
    let printed = Rc::new(RefCell::new(Vec::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| sink.borrow_mut().push(s.to_string()))), ..Options::default() };
    let r = f(&options);
    outcome(&printed.borrow(), r)
}

tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
let closure = run(|o| {
    let mut p = Program::new();
    p.read(text.clone())?;
    let (c, _) = p.finish()?;
    execute(&c, o).map(|r| r.written)
});
```

</details>

<details>
<summary>Details</summary>

**`Program`**

- `read(text)`:
  - It can be read in several pieces.
  - Imported files are found from the current directory.
  - Lines and columns of positions count from the start of this piece, and its name is their path: `Text::from(s).named("prog.tn")`.
- `text` is `impl Into<Text>`: a `String` is moved in and a `&'static str` borrowed. Neither is copied, and the program's literals and items all borrow this text.
  - `Text` is a shared source text: `From<String>`, `From<&'static str>`, `From<Cow<'static, str>>`, `Deref<Target = str>`; `named(name)` gives it the name its positions are written with, `name()` reads it.
  - Only callers with a borrowed `&str` write `.to_string()` themselves, so the copy is visible at the call site.
- The field `passes` is the `Compiled` read so far.

**`Options { max_depth, output, args }`**

- Depth is counted per run: a run started by `execute` again inside native code counts from 0, and `Fun::call` is counted together with the run it is in.
- `None` (the default) is the output sink of the run that started this run. A run started by `execute` again inside a run from native code writes to the outer run's output sink, and the outermost is the process's stderr, where what cannot be written is dropped.
- The output sink is thread state, restored when the run ends.
- The core itself writes nothing to the output sink: a failed `assert` is an error, and warnings are returned.

**Setting global variables**

- A host that wants to set global variables writes `NAME = VALUE` into the program's source ([Programs](program.md#run-api) section 3). `tenon-rust/toy-build/programs/limit.tn` sets `toy.time_limit = 0` this way.
- Programs compiled to Rust use the generated `Settings` (section 10.2).

**Programs compiled to Rust**

- Reading and checking are done at build time, and the process does not need `install` at run time.
- The generated module gives `run` and `run_with(cx, &settings)`, run inside `rt::run(&options, ..)`, with the values of global variables given by `Settings` (section 10.2).

**`Error`**

- An error leaves a host function only as its result `Err(e)`; in process and compiled, the run ends there with `e`, and nothing after the call runs.
- A function argument may run inside a callback of a Rust library that cannot return a `Result` (one giving a `bool` or an `Option`). The host function then keeps the error in a local variable outside the callback and returns it once the library returns; the callback asks no more after it. The toy host's `kept`, by `Vec::retain`:

```rust
pub fn kept<C: Cond<Sym>>(cx: &Cx, c: &C, mut g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let mut error = None;
    g.retain(|s| {
        error.is_some()
            || c.holds(cx, s).unwrap_or_else(|e| {
                error = Some(e);
                true
            })
    });
    error.map_or(Ok(g), Err)
}
```

**`Compiled` and memory**

- Programs run only through `Compiled`: a host does not touch syntax trees.
- A host that wants to attach its own things to a program (such as external state to set up before running) wraps a `Compiled`, `Deref`s to it, and calls `tenon_lang::execute` to run it.
- What reading, checking and running a program makes belongs to the `Compiled`, `Session` or run that holds it: the syntax tree, the types the check records, junctions and dictionaries, the tag constructor functions made when the program is read, `case`s and methods, and the code built at each place on first run.
- It is freed together when the last holder drops it. So a process that repeatedly compiles, runs and drops programs, or feeds items into a session, does not grow per program.
- What each process keeps is only the registry, the prelude, and at most 8 libraries imported at the start of programs (the most recently used are kept).
- Names of global variables and tags are kept by name and grow only with new names.

**`Session`**

- It reads and writes nothing itself; the caller reads lines and writes output.
- On error, `feed` gives an `Error`, and the session goes back to before this item.
- `load(module)` is `feed` of an `(import MODULE)`; a file already read is read again.
- `set_options(options)` sets how the items read after it run, as `Options` does for `execute`: the deepest nesting of calls and the output sink.
- A `Session` holds `Value`s and does not cross threads. Its global variables' values are its own and do not affect other runs on the same thread.

Queries that do not change the session:

| Query | Gives |
|---|---|
| `type_of(expr)` | the text of the type (not run) |
| `info(name)` | what the name is, as `:i` writes it ([Interactive sessions](repl.md#commands) section 2), multi-line text |
| `browse(m)` | the listing of module `m`; `None` is the program's own module |
| `show()` | the program so far, one item per line, for reading |
| `history()` | the items read successfully, in the form `tenon repl` reads, which `:save` writes |
| `complete(prefix)` | names visible to the program that start with `prefix`, fields (`.FIELD`) too, sorted |

**`shell::main`**

- `repl` reads lines and writes output on a `Session` ([Interactive sessions](repl.md)); with feature `repl` on there is line editing in the terminal.
- The program is in module `program`. The imports of `FILE` are searched from its directory, the others from the current directory.
- Warnings and errors go to stderr (exit code 1 on error, 2 on wrong usage); the program's value is written to stdout by its `show`. Closed streams and failed writes follow [Programs](program.md#command) section 4; `shell::end`, which the generated `main.rs` calls too, does this with what a run gave.
- `shell::Typed` takes the lines of a session one at a time as `repl` does (`line`, `prompt`): it answers the commands the session answers and feeds the items, and gives back as `Asks` what needs the loop (`:q`, `:load`, `:reload`, `:save`, `:replay`, `:set time`). The site's REPL page (`tenon-web`) uses it and refuses those.

**Python**: the host's Python module exports these entry points from crate `tenon-py`, and `tenon_py::init(libs)` sets its libraries ([Python bindings](python.md#host-module) section 5).

**`testing`** (feature `testing`): test runners shared by the two crates. It is for tests only, and its API may change in any version: a host that tests with it pins that version.

- `lang_files(&LangFiles { dir, libs, naive })` is the `main` of a test that does not use libtest. Each program of each `.tn` under `dir` is read, checked and run in a child process, and the results are compared with the `# expect` lines (`UPDATE_GOLDEN=1` rewrites them).
  - A line `# ---` divides two programs, inside a string in three quotes too, so no string has such a line.
  - Where `naive` is true, each program is run a second time with its code made `testing::naively`: every value stored, read by copying and kept until its frame ends. What it gives is to be the same; a difference is written as `# expect naively: ...` lines. So a program tested gives the same each time it runs in one process.
- `golden(&Golden { dir, root, name, command, cut })` runs each command line of `dir/cases.txt` in `root` and compares with the snapshots in `dir/out/`. In the `[repl]` group each line is a file whose lines are fed to `repl` from stdin.

</details>

## 7. Values and Rust types

In process, values are `Value`s; a host's foreign types and the Rust types of parameters and results convert to and from them.

- `Value` is a value in an in-process run. Code compiled to Rust does not use it: values have their own Rust types (section 10.3), and are turned into `Value` only when a host reads its global variables (section 8).

**A host's foreign type `T`** must:

1. Implement **`Foreign`**: `const NAME` (the registered name, `"sym"`), `same(&self, o)` (equality, used by `distinct`, `first`, `same`), `show(&self)` (how it is written).
2. Implement `Clone`. Values are shared, so cloning should be cheap: `Sym` and `Tally` hold an `Rc`.
   - Then `T` has **`Rep`** (carrier `obj`: `from_value`, `into_value`) and can be a result by value, what a function parameter takes and gives, and an element of a `List`, an `Option` or a tuple of those. A parameter itself is `&T`.
   - **`RepRef`** (reading out a borrowed `&T`) exists for every `Foreign`.
3. Write `(foreign @clone NAME obj)` in the source, and `foreign::<T>(path)` in the `Library`.
   - `@clone`: code compiled to Rust also stores `T` directly and copies it with `Clone`, and host functions can take std's `List<T>`. Without it `Rc<T>` is stored ([The standard library (std)](std.md#foreign-declarations) section 1.1).
4. To compare and write values, write `(impl @structural (eq NAME) (extern @pure (== x:NAME y:NAME) num))` and `(impl @structural (show NAME) (extern @pure (show t:NAME) text))` in the source, with code that calls `Foreign::same` and `Foreign::show`.

<details>
<summary>Examples</summary>

The toy host's `sym` (`tests/toy/mod.rs`, and its items in `tests/toy/sym.tn`):

```rust
/// A symbol: text that is a value of its own type.
#[derive(Clone)]
pub struct Sym(Rc<str>);

impl Foreign for Sym {
    const NAME: &'static str = "sym";

    fn same(&self, o: &Sym) -> bool {
        self.0 == o.0
    }

    fn show(&self) -> String {
        self.0.to_string()
    }
}

pub fn eq(x: &Sym, y: &Sym) -> i64 {
    x.same(y) as i64
}

pub fn show_sym(s: &Sym) -> String {
    s.show()
}
```

```text
(foreign @clone @rust crate::toy::Sym sym obj)
(impl @structural (eq sym) (extern @rust crate::toy::eq @pure (== x:sym y:sym) num))
(impl @structural (show sym) (extern @rust crate::toy::show_sym @pure (show s:sym) text))
```

</details>

**Rust types of parameters and results** (`NativeFn::of`)

`Arg` (value parameters):

| Rust type | Takes |
|---|---|
| `i64`, `u64`, `u32`, `u8`, `u16`, `i8`, `i16`, `i32` | `word`: the values of the types registered with this Rust type (std's `num` is `i64`, each other integer type the Rust type of its name) |
| `f64`, `f32` | `float`: the values of the types registered with this Rust type (std's `f64` and `f32`) |
| `Arc<str>`, `String` | `str` |
| std's `List<T: Data>` | std's lists (`obj`), each element read as `T` |
| std's `Dict<K: Data, V: Data>` | std's maps (`obj`), each key read as `K` and each value as `V` |
| `Value` | any value; generic functions are instantiated on it |
| `&T` (`T: RepRef`) | borrowed, not copied: `&Sym`, `&str`, std's `&List<Value>` and `&Dict<Value, Value>`, `&Value` |
| `Option<A>` | `X?` |
| `Result<A, B>` | `(result X Y)` |
| `(A, B)`, ... | tuples, at most 12 positions (Rust implements its traits for no longer ones); a generic function at `Value` takes longer ones |

`Ret` (results):

- Any `Rep` type (std's `List<T>` and `Dict<K, V>` among them), `Value`.
- `Option<T>`: `None` is none, `Some(x)` is the `some` of `x`.
- `(A, B)`, ... (at most 12 positions).
- `()`: declarations with no result (`print`, `assert`).
- `Result<T, E>`, whatever `E` but `tenon_lang::Error`: `Ok(x)` is the `ok` of `x`, `Err(e)` the `err` of `e`, in the whole result or a part of one. `E` is a type of this list, as `T` is: `fn half(n: i64) -> Result<i64, String>` is declared `(extern (half n:num) (result num text))`.
- `Result<T, Error>`: the code's own failures, which end the run, so the declared result is `T`; the whole result, not a part of one. One that may fail and gives a `result` too is `Result<Result<T, E>, Error>`.

**std's maps** (`tenon_std::Dict`)

- `Dict::of_value(&v)` gives the `Dict<Value, Value>` of a value that is a map, as that of a global variable (section 8); `iter()` gives its entries in order, `len()` their number.
- A host makes and changes one with the functions of `tenon_std::dict`, which take the order of the keys, a `tenon_std::num::Ord<K>`: the dictionary of `where k: ord` the host function is given, or one of the host's own. A declaration-only library takes and gives a `Dict<K, V>` of the Rust types of compiled code.

**Values do not cross threads**

- `Value` holds `Rc`s (`Obj`, tuples, sum types) and is not `Send`.
- The registry belongs to the whole process, so `NativeFn`, typed host functions and `on_start` must be `Send + Sync`.
- Each thread runs its own programs; use several processes for parallel work.

<details>
<summary>Details</summary>

**`Value`**

- Its variants, by carrier:

| Variant | Carrier | Holds |
|---|---|---|
| `Word(u64)` | `word` | std's integer types, as Rust's `x as u64`: zero-extended for unsigned, sign-extended for signed, so the `num` -1 is `Word(u64::MAX)`; a condition, true where it is not 0 |
| `Float(f64)` | `float` | `f64`; `f32` widened without loss |
| `Str(Rc<Arc<str>>)` | `str` | `text` |
| `Obj(Obj)` | `obj` | a library's foreign values, std's lists too |
| `Fn(...)` | | function values |
| `Tuple(Rc<Inner<Fields>>)` | | tuples |
| `Sum(Sym, Option<Rc<Inner<Value>>>)` | | values of sum types, `X?` and `result` too; the tag is the `Sym` of the tag name, compared by number |
| `Tag(Sym, Rc<Inner<Fields>>)` | | values of a tag whose definition writes a tuple type (`cons: (a, (lst a))`): the positions, in the memory a tuple of them has; a tag whose type variable stands for a tuple (`some (1, 2)`) is a `Sum` |
| `Nothing` | | a place with no value |

- `Inner<T>` is the `T` it derefs to, made with `into()` and taken out with `take()`; dropping it goes on on a new stack segment where the stack runs low.
- `Fields` derefs to the positions `[Value]`; up to three are held in place, so a tuple, and a value of a `Tag` with it, is one allocation; made from a `Vec` or an array with `into()`.
- Sum values: `Value::none()`, `Value::some(v)`, `Value::opt(o)`, `as_some()`, `into_some()`; `Value::ok(v)`, `Value::err(v)`, `as_result()`, `into_result()`; `tag_name()` gives the tag's `Sym`.
- `Value` is 16 bytes (`Result<Value, Error>` is returned in registers), and objects and tuples are shared by cloning.
- `same(o)` is element equality: foreign values by `Foreign::same`, `Float` by IEEE 754 `==` (`NaN` equals no value, and `0.0` equals `-0.0`).

**A host's foreign type**

- `type_name(&self)` is `NAME` by default. It is given otherwise only when one Rust type holds values of several types (`rt::Held`, section 10.1).
- `@structural` says the code is just those, so at run time `Value::same` and `Foreign::show` are called directly, not through the code (the fast path of `distinct`, [Traits and impls](traits.md) sections 2 and 7).
- Types whose comparison or writing has other rules are not marked.
- A library declared by its source alone does not mark its `obj` types without `@clone`, which need not implement `Foreign`; `tenonc` refuses the mark there ([Using Rust libraries: tenonc](tenonc.md#traits) section 5).

`Obj` is a shared foreign value: `Obj::new(v)`, `get::<T>()`, `only()` (nothing else holds it), `same(o)` (always by `Foreign::same`, as compiled code compares), `show()`, `type_name()`.

**Rust types of parameters and results** (`NativeFn::of`)

- Each number and float type has one Rust type, the one it is registered with (`word`, `carried`): `num` is `i64`, `u64` is `u64`, `f32` is `f32`, a host's own type its own. A parameter or result of a number type is of that Rust type alone, also inside options, tuples, lists and the functions a function parameter is; another Rust type is an error of `install` (section 5), and nothing is converted. Rust's `usize`, `isize` and `bool` are no type's: a host function that wants one takes or gives an `i64` and converts it in its own code (`usize::try_from(n)`, `n != 0`).
- `HostArg` is a parameter of a typed host function: each `Arg`, plus `&RunStep`, `&RunCond`, `&[RunStep]`, `TailParam`, `&Cx` and the dictionary `&RunDict` (section 3).
- `EachArg` is the last parameter `&[&dyn Apply<R>]`.
- Parameters of `word`, `float`, `str` and `obj` do not allocate.

- `HostRet` is the result of a typed host function: each `Ret`, `Tail<A>` (section 3), and a `Result<_, Error>` of those.

Types that implement `Rep`:

- `i64`, `u64`, `u32`, `u8`, `u16`, `i8`, `i16`, `i32` (`word`; the word is `x as u64`);
- `f64`, `f32` (`float`); `Arc<str>`, `String` (`str`); `Foreign + Clone` (`obj`); a library implements it for its own types (std's `List<T>` and `Dict<K, V>`, `obj`), and, for one with type parameters that compiled code holds at another Rust type of them (`List<String>` for `[text]`), `rt::Each`, which makes each part anew (section 10.6).
- `from_value` does not fail: the check already ensures the argument has the parameter's type.

**Values do not cross threads**

- Global variable values, state stacks and caches are all per thread.
- Code that needs thread state puts it in `thread_local!` (the toy host's `TIME_LIMIT`, `MODE`, `BUDGET`, `MEMO`, `MEMO_HITS`, `COPIES`).

</details>

<a id="globals"></a>
## 8. Global variables: `Global`

Native code reads the language's global variables through a `Global`, looked up once by full name, not by name on each read.

- In `on_start`, native code looks a variable up once with `Start::global(full)` and reads the `Global` after that.
- `full` is a `Full`, which the host interns once per process, for example in a `LazyLock`.
- `Start::global` gives `None` when the program does not define the variable.

Reading a `Global`:

- `word()`: the word bound in the current scope, `Option<u64>`; `as i64` gives a `num`. `None` when the variable has no value yet (not in a run, before its definition). Global variables have no default value.
- `value()`: the currently bound value; `Value::Nothing` when it has no value yet.
- `with(v, f)`: the variable is `v` during `f`, like a sequence with only an assignment, and is restored after (for tests). A host function does not call it on a variable whose value the program gives it: compiled code lends the value in place (section 10.5), and the call panics.
- A `Global` handed out (`Start::global`, `Compiled::global`, the generated `global` and `GLOBALS.get`) marks its variable as read by a host: runs then copy it where they would take its value out (section 10.5), since a host function may read it during any call, `@pure` or not.

The toy host reads its time limit and other variables:

```rust
fn start(s: &Start) {
    static NAMES: LazyLock<[Full; 3]> = LazyLock::new(|| ["toy.time_limit", "toy.mode", "toy.budget"].map(Full::of_text));   // interned once per process
    let [time_limit, mode, budget] = *NAMES;
    TIME_LIMIT.with(|t| t.set(s.global(time_limit)));
    MODE.with(|m| m.set(s.global(mode)));   // a text variable, read with value()
    BUDGET.with(|b| b.set(s.global(budget)));
    MEMO.with(|m| m.borrow_mut().clear());        // each program starts with an empty cache
    // ...
}
fn past() -> bool {
    let Some(g) = TIME_LIMIT.with(Cell::get) else { return false };
    let Some(at) = g.word().map(|at| at as i64).filter(|at| *at != UNLIMITED) else { return false };   // unlimited in toy.tn, i64::MAX
    clock_ns() as i64 >= at.saturating_mul(1_000_000)
}
```

<details>
<summary>Details</summary>

- `Compiled::global(full)` also gives a `Global` (command line, tests; `full` is the text `M.n`).

**In programs compiled to Rust**

- When a program compiled to Rust starts (the generated `run_with`, section 10.2), the installed libraries' `on_start` is called the same way.
- `Start::global` gives each of its global variables whose type holds no function value:
  - those whose type has carrier `word` read a cell in the generated code;
  - others convert to and from values through `rt::Conv` (the generated `value_gI`, `bind_gI`);
  - the generated `Conv` of a sum type converts by the tag's `Sym`: one `rt::Tags` per sum type, which interns its tag names on first use in the process and compares by number after that;
  - `value()` gives the value, and `with` binds inside `rt::scope`.
- Global variables whose type holds a function value are not given (their value cannot be made a `Value`). Nor are those whose type holds a foreign value held in an `Rc`, or one carried by `word`, `float` or `str` and held as a Rust type of its library's own; a variable that is itself of a `word` type is given.
- When the process has not called `install`, `on_start` is not called, and the host does before running what `on_start` would do:
  - the generated module's `global(full)` (`full` is a `Full`) gives the same `Global`;
  - `GLOBALS` is all of them, an `rt::Globals`: written by module and name, interned as `Full` on the first start when some library has `on_start`, looked up by number after that, and compared by text when not interned;
  - the test `uninstalled` of `tenon-rust/toy-build` finds `toy.time_limit` this way.
- `Global` is read the same way on both paths.

**Clock and time limits**

- The language has no clock: a library that needs one has its own. The toy host's `clock_ns()` is the number of nanoseconds since the process first read the clock, and its `extern` `clock` (`toy.clock`) gives it in milliseconds.
- Time limits are the library's own business: the core has no deadline. A library reads the limit from its global variables and compares it with its clock.
- "Unlimited" is also a value the library chooses (the toy host's `unlimited`, the largest number).

</details>

## 9. Views

A host looks at function bodies and lists modules only through views; it does not touch syntax trees.

- **`Expr`**: a function body given by `Compiled::def_body(full)`: `text()` (one line).
- Queries on `Compiled`:
  - `full_names(n)`: which full names a name without module refers to in the program;
  - `global(full)`;
  - `variables(m)`: the names of the variables the program defines in module `m`, in order of first definition, such as `toy`'s `keep`, `limit`, `use_upper`, ...;
  - `did_you_mean(said, n, known)`: an error report for an unknown name plus suggestions;
  - `signature(name)`, `def_signatures(keep)`, `value_type()`;
  - `shown_type(t)`: the type `t` as the program writes it. A `Ty` printed by `Display` outside it is written as the prelude sees it: the type definitions of the opened modules short, the others full (`program.color`) ([Names and modules](modules.md#printing-names) section 6).
- **`Registry::modules()`**: the registered modules, `Module { name, about, opened }`, with the ones every program opens first.
- **`Registry::module_listing(m, &compiled)`**: the declarations of module `m`, each with its description: foreign types first, then the signatures of the `def`s of `compiled` in this module.
- A host lists its libraries with these two.

<details>
<summary>Details</summary>

- Names are written the way the program sees them ([Names and modules](modules.md#printing-names) section 6).
- A session's `show()` (section 6) writes the program so far, one item per line.
- `Registry::builtins()` is all builtin functions, sorted by `Builtin::id`, their place in the order the sources were read, which stays the same for the process; a source not read yet is read first, and one with an error is left out (`Builtin`'s `name`, `module` (`Sym`), `sig`, `id`, `typed()`).

</details>

<a id="rust"></a>
## 10. Compiling to Rust

A fixed program that has been read and checked can be compiled to Rust source and compiled together with the host's Rust.

- The crate `tenon-rust` does this (directory `tenon-rust/`, library `tenon_rust` and command `tenonc`). It depends on `tenon-lang`, and `tenon-lang` does not depend on it.
- The generated code has no `Value`: values have their own Rust types, and builtin functions are called directly by the Rust path their item declares.
- Programs given only at run time (redefinitions, `tenon -e`, `repl`, `Session`, Python's `run`) run only in process (section 10.7).

<details>
<summary>Details</summary>

- The IR it reads (`tenon_lang::ir`) is the same one the in-process run uses: lowering (`ir::lower`) turns the checked program into typed polymorphic A-normal form.
- The rules for junctions, conversions, `@inline` expansion, captures, calls that count depth, self tail calls and `Fun::id` are decided only in lowering, the same for both paths.

The two paths split after the IR that lowering produces:

| | In process (closure compilation) | Compiled to Rust |
|---|---|---|
| IR read | polymorphic IR, not monomorphized | `ir::compile`: lowering and monomorphization (with the same on-demand instance engine as the interpreter), then ownership (`ir::ownership`), with `ir::lint` after each pass |
| When lowering happens | a function is lowered the first time it is called (so startup is cheap) | the top level and all functions reachable from it are lowered at once |
| Type variables and `where` dictionaries | dictionaries are passed at run time; method calls with a known dictionary call the method's code directly | one instance per (function, types), with dictionaries replaced by concrete ones in the instance |
| Values | `Value` (by carrier `word`, `float`, `str`, `obj`), numbers stored as words in frames (`float` values stored as ordinary `Value`s) | their own Rust types (section 10.3) |
| Borrowing and moving | passes every value as is; moves at the last uses the ownership pass's own walk finds (`own::last_reads`) | does what the ownership pass marks: passes `&T` or `T`, moves at the last use, borrows in place |
| Output | closures, kept in the program's code table | Rust source, given to rustc |

So a language rule changed in lowering changes on both paths together; monomorphization and ownership affect only how the generated Rust is written, not the meaning.

</details>

<a id="tenonc"></a>
### 10.1 `tenonc` and the functions of `tenon_rust`

**`tenonc FILE.tn [-o OUT.rs] [--ir] [--main]`**

- Installs std and the sources of the libraries `FILE` imports (as `tenonc build` below).
- Reads and checks `FILE` (in module `program`; `import` searches from its directory), and writes its Rust module to stdout or `OUT.rs`.

<a id="tenonc-build"></a>
**`tenonc build FILE.tn [-o DIR] [--debug]`**

- Makes the program into a crate and builds it. Usage, the generated `Cargo.toml` and `main.rs`, and output are in [Using Rust libraries: tenonc](tenonc.md#tenonc-build) section 6.1.

<a id="tenonc-tenon"></a>
**`tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- Builds a `tenon` with std and these libraries installed; usage in [Using Rust libraries: tenonc](tenonc.md#tenonc-tenon) section 6.2.

<a id="tenonc-python"></a>
**`tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- Puts the same libraries into the Python module `NAME`; usage in [Using Rust libraries: tenonc](tenonc.md#tenonc-python) section 6.3.

**`tenon_rust::registration(&[Source { module, file, text }])`**: the registration code of these already installed libraries.

<details>
<summary>Details</summary>

**`tenonc FILE.tn [-o OUT.rs] [--ir] [--main]`**

- `--ir` writes its IR (`ir::dump`).
- `--main` writes a crate's `main.rs`: it runs the program, writes the value to stdout by its `show`, and writes its error (`Error::report`) to stderr with exit code 1, by the same `shell::end` as `tenon`.
- When `tenonc` itself fails it writes the error as `tenon` does (`PATH:LINE:COL: ...` for one in a source, else the message alone) with exit code 1; on wrong usage, 2.

**`tenonc build FILE.tn [-o DIR] [--debug]`**

- The library sources are found by `tenon_lang::library_files`. Each is installed as a `Library::declared` (library name and module name are both its path name, counted from the program's directory, `Library::source_file`) together with std.
- The dependencies in `Cargo.toml` are `Registry::crates`, and `main.rs` is `main_source`.
- Library functions are called directly by the path their item declares. The conversion of parameters and results is in section 10.6, and the Rust types that fit are in [Using Rust libraries: tenonc](tenonc.md#types) section 3.
- Example: `tenon-rust/tests/plain/`, test `tenon-rust/tests/build.rs`.

**`tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- The libraries are likewise first installed as `Library::declared`.
- The crate's `src/main.rs` is the registration code given by `tenon_rust::registration` plus a `main`: `tenon_lang::shell::main(vec![tenon_std::library(), tenon_std::sys::library(), library_0(), ...], &tenon_lang::shell::args())`.

**`tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- The crate's `src/lib.rs` is the same registration code plus a declarative `#[pymodule]` that exports the names of `tenon_py` and calls `tenon_py::init(libraries)`, `libraries` giving `vec![tenon_std::library(), library_0(), ...]` ([Python bindings](python.md#host-module) section 5).

**`tenon_rust::registration`**

- It first reads a program of `(import @qualified M)` so that the declarations of the `extern` methods of `impl`s are read in.
- It writes one `pub fn library_K() -> tenon_lang::Library` per library, `K` its place from 0 (a module's name, which may hold `.`, is no Rust name) (`Library::new`, `source_file` with the source text written in, each foreign type, the code of each `extern`), preceded by the `use`s they need.
- One wrapper function per `extern` item (`ir::module_externs`, methods of an `impl` too), registered by the Rust path its item declares (`Library::glue(full, Named { f, path })`, so the path check works as before and the items may have `@rust TYPE` parameters):
  - its parameters are the values the call gives (`rt::Taken`, counted as taken in the signature; methods take `&Value`, lent to them for dictionary comparison and printing), converted to the compiled types through `rt::Conv`;
  - it then calls the way compiled code calls a declaration-only library (`rt::Pass`, `rt::Deep`, `rt::Given`, `rt::Out`), but with `rt::wrap(..).named("M.NAME")?`, so that a library's own error is `M.NAME: E` in process (section 10.6);
  - the result is converted back to `Value` through `rt::Conv::value`.
- Foreign types (`ir::module_types`):
  - `obj` types without `@clone` and without type parameters are registered as `rt::Held<PATH>` (`carried`, with the declared path);
  - then `rt::held::<PATH>(rt::HeldType { name, show, eq })` registers their type name and, when the source writes `extern`s for `impl (show T)` and `impl (eq T)`, their wrapper functions, each given `Cx::new()` (found by role, `ir::role_trait`);
  - `type_name`, `show` and `same` of `Held` use them (so do `type_name`, `str` and `==` of Python's `Foreign`, [Python bindings](python.md#values) section 3); without `show` the type name is written, and without `eq` only the same `Rc` is equal;
  - `@clone` types are registered as `PATH` itself (`carried`), whose `Foreign` the library implements; one with type parameters as `Value`, since the wrappers take and give `Value`s and no function names one Rust type of it.
- A check per foreign type, which the errors of a build name it by ([Using Rust libraries: tenonc](tenonc.md#unfit) section 3.3): a constant `const _: () = { type T = PATH; ... };` that calls `rt::declared_word`, `declared_float`, `declared_str`, `declared_clone` or `declared_obj` (a type parameter with the bounds the carrier needs). For `obj` types without `@clone` it also implements a trait of the generated code for `T`, so that two of one Rust type are a conflict; for `@clone` ones `rt::declared_name` compares `T::NAME`. A type with parameters is checked at each Rust type the wrappers use it as.
- `generate` writes the same check, without those two, for each foreign type of a declaration-only library the program uses.
- Each wrapper takes the run's context first and calls the Rust function through `rt::host`, as compiled code does, so the function takes `&Cx` or not by its own signature; one with a `@closure` parameter is called directly and takes none (section 10.6). Outside any run (`show` and `==` of `Held`, above) the context is a new one, with an empty state stack.
- A function parameter takes a `&RunStep<Value, Value>` (one of `...` a slice of them): the wrapper passes an `rt::StepFn` converting through `rt::Conv` (`...`: a slice of `&dyn Step`), or, `@closure`, a Rust closure as compiled code does (below).
- A `@tail` parameter takes a `TailParam<Value>` and passes the library function `rt::tail_as::<_, T>(p)`, the same position as its own `TailParam<T>`, `T` the compiled type of what the declaration calls it on; the wrapper gives `Tail<Value>`, the function's `Tail` with its value converted (`rt::tail_value`).
- A `@literal` parameter takes the literal's text, `&str`, and passes it as it is.
- A sum other than `X?` is the `enum` compiled code writes for its shape (section 10.3), written once before the wrappers, with its `rt::Conv`; the wrappers read the program of `(import @qualified M)` above compiled to the IR, so they write the same Rust types as compiled code.
- Foreign types of carriers other than `obj`, `obj` types with type parameters and without `@clone`, type variables, constraints, and sums holding a function or a foreign value held in an `Rc` (their `enum` has no `rt::Conv`) are an error (below).

**Other functions**

- `tenon_rust::file_libraries(path)`: the sources of the libraries the program file `path` imports, each as a declaration-only library, in install order (imported ones first); an error where `path` is a library source itself.
- `tenon_lang::library_files(paths)`: the library sources the files `paths` are or import (`LibraryFile`: module, canonical path, text), found recursively by the rules `import` uses to find files. Imports without a file (registered sources) are skipped. A file of `paths` that is a program counts the paths of what it imports from its own directory, as `tenon FILE` runs it; one that is a library source is the module its path from the current directory names, and counts its imports from there (an error when the path is no module's name or leaves the current directory). One file under two names is an error (the errors of [Names and modules](modules.md#import) section 3).
- `tenon_rust::read(source)`: reads and checks a piece of source in module `program`.
  - Imported files are counted from the current directory.
- `tenon_rust::read_file_program(path, source)`: the same for the source of the file `path`, its imports counted from the file's directory (`Program::in_dir`); `build` and `tenonc` read programs so.
  - `source` is as for `Program::read`, `impl Into<Text>`; `build` moves in the `String` of the program file it read, neither leaking nor copying it.
- `compile(&compiled)`: the Rust module of a checked program (`ir::compile`, then `generate`).
- `generate(&program)`: the Rust module of IR after the ownership pass.
- `compile_with`, `generate_with`: the same, each Rust function of the program's code within a `Budget` (section 10.4: `depth`, `width`, and `levels`, the most closures passed by their own Rust type on one chain of calls, 0 erasing every one); `compile` and `generate` take `Budget::DEFAULT`, or the environment variable `TENON_RUST_BUDGET` (`DEPTH,WIDTH,LEVELS`, `DEPTH,WIDTH`, or one number for depth and width).
- `main_source(module)`: the `main.rs` that holds `module` (what `--main` writes).
- `ALLOW`: the lints the generated code does not follow, put on the module or crate that holds it.
- The modules `tenon_rust::cargo` (the lines of a `Cargo.toml`) and `tenon_rust::diagnose` (the errors of a build, [Using Rust libraries: tenonc](tenonc.md#unfit) section 3.3) are what the command `tenonc` is made of.

**Errors**

- `... does not run in process`: `registration` meets a foreign type or `extern` it cannot register (see above): `M.f: a function with constraints does not run in process`, `M.f: a value of type T does not run in process` (a type variable, whose error starts with its place and says that no type of that name is known; a function type, or a sum holding a function or a foreign value held in an `Rc`).
- `the foreign type M.T runs in process only as an obj type without parameters`: a foreign type of another carrier, or an `obj` type with type parameters and without `@clone`.
- `the foreign type M.T declares no Rust path`, `M.f declares no Rust path`: an item without `@rust`, in a source without `(rust MODULE)`.
- `FILE is a library source (it has (crate ...) or (rust ...)), which a program imports, not a program`: `file_libraries` of a library source, and so `tenonc FILE` and `tenonc build FILE`.

</details>

<a id="build-rs"></a>
### 10.2 How to write `build.rs` and the generated module

A host calls `tenon_rust::build(Build { libraries, programs, out, registration })` in `build.rs`:

```rust
let toy = tenon_rust::declared("toy", &[("sym", "../../tests/toy/sym.tn"), ("toy", "../../tests/toy/toy.tn")], &["sym"]);
toy.and_then(|toy| {
    tenon_rust::build(tenon_rust::Build {
        libraries: vec![tenon_std::library(), toy],
        programs: &[("memo", "programs/memo.tn"), ("steps", "programs/steps.tn")],
        out: "programs.rs",
        registration: None,
    })
})
.unwrap_or_else(|e| panic!("{e}"));
```

- `tenon_rust::declared(name, sources, opens)` is the host's library with only sources registered: `Library::declared_host(name)` registers `sources` (the names of the sources and their file paths, relative to the package root) and `opens` (section 2.3).
  - The build script sees only the declarations, so the program's host functions take and give the Rust types of [Using Rust libraries: tenonc](tenonc.md#types) section 3, as rustc finds them, not each type of section 7: a number is the Rust type of its type (`i64` for `num`), also in lists and options, and a function parameter takes and gives the Rust types of section 10.3 (`Step<i64, i64>`, `Step<Arc<str>, B>`). Another type of section 7 (`List<String>` for `[text]`, `Step<String, String>`) is an error of rustc in the host's crate, where the same function registered (`install`) is converted: write the host function at one of those.
  - A function generic over types whose declaration writes a type where the type variable is (`fn turned<A>(l: List<A>)` for `l:[num]`) has its type arguments inferred by rustc; where it finds none (`type annotations needed`) write them on the path (`@rust PATH::<i64>`) or a type variable in the declaration.
  - Only a function of any type takes a tuple of more than 12 positions, so a value that holds one is given and taken as compiled code holds it (section 10.3).
  - No host code runs in `build.rs`, and the host's crate is not a build-dependency.

`build`:

- installs `libraries` in order (`install`, section 5). When programs use std, `tenon_std::library()` goes first; its code is in the crate `tenon-std`;
- reads and checks each file of `programs` (the Rust module name and the file path), giving `PATH: message` on error (`cannot read PATH: ...` for a file it cannot read), at which point `build.rs` fails;
- writes each program as `#[allow(ALLOW)] pub mod NAME { ... }`, all to `OUT_DIR/out`; outside a build script it is the error `OUT_DIR is not set: build runs in a build script`;
- emits `cargo:rerun-if-changed` for each file read (the `declared` sources and the programs).

**The host's crate**

- It depends on `tenon-lang` and `tenon-std`; its build-dependencies are `tenon-rust`, `tenon-lang` and `tenon-std` (`tenon_std::library()`).
- It writes `include!(concat!(env!("OUT_DIR"), "/OUT"))` where the modules go.
- It needs no crate attribute: the generated code builds within rustc's default `recursion_limit` however deep its closures and calls nest and however long its tuples are (sections 10.3 and 10.4).
- `tenon-rust/toy-build` (package `tenon-rust-toy`) is the toy host's example: `build.rs` compiles `programs/*.tn`, and `src/lib.rs` is the toy host's code (`#[path] pub mod toy`) and the `include!`.

**The generated module** gives the host these (the functions of the individual `def`s are not public):

- `run(cx: &Cx) -> Result<Option<String>, Error>`: `run_with(cx, &Settings::default())`.
- `run_with(cx, &settings)`: `run` with the values of `settings`.
- `Settings`: an optional value for each global variable whose type's carrier is `word`, `float` or `str`.
- `GLOBALS`, `global(full)`: the global variables a host can read.
- The Rust types it makes for the program (sums `S0`, ..., type names `T0`, ..., dictionaries `D0`, `P0`, ...) are public too, but are not meant for the host.

**Running it**: `tenon_lang::rt::run(&options, |cx| m::run_with(cx, &settings))`.

<details>
<summary>Examples</summary>

Setting global variables of a compiled program, from `tenon-rust/toy-build/tests/compiled.rs`; `words` is the module `build.rs` generates from `programs/words.tn`, which defines `half = 7u32`, `byte = 7u8`, `small = 7i16`, `whole = 7` and `wide = 7u64` and prints them:

```rust
let mut s = words::Settings::default();
assert!(s.set_word("program.half", 5u32));
assert!(s.set_word("program.byte", 255u8));
assert!(s.set_word("program.small", -1i16));
assert!(s.set_word("program.whole", -5i64));
assert!(s.set_word("program.wide", u64::MAX));
assert!(!s.set_word("program.half", 5u64) && !s.set_word("program.whole", 5u64) && !s.set_word("program.wide", 5i64), "another Rust type");
let got = run(|o| tenon_lang::rt::run(o, |cx| words::run_with(cx, &s)));
assert_eq!(got, "print: 5 255 -1 -5 18446744073709551615\nmemo hits: 0\n");
```

</details>

<details>
<summary>Details</summary>

**Registration code** (`registration: Some((library, file))`)

- `build` also writes the registration code of the host's library named `library`, already installed, to `OUT_DIR/file` (`tenon_rust::host_registration(library)`).
- It is a `pub(crate) fn register(l: &mut Library)`. For each foreign type and each `extern` item (methods of an `impl` too) that the host has not registered yet (`Library::has_type`, `has_code`), it registers it by its declared Rust path:
  - `l.foreign::<PATH>(PATH)` for `obj`, `l.word::<PATH>(NAME, PATH)` for `word`, `l.carried` for other carriers;
  - `l.typed(SOURCE.NAME, Named { f: PATH, path: PATH })` for items.
- The item's function must be a host function written by the language's types (section 3).
- Items that take functions, have type variables in their types or a tuple of more than 12 positions, or have constraints are generic in Rust, and only the host knows the types to instantiate them on (`best::<RunStep<..>>`, `skip::<Value>`).
  - The generated code does not register them; the host registers them itself, before or after calling `register`.
  - The same holds for foreign types with type parameters, and for items with a `@mut` or `@rust TYPE` parameter, which call a Rust function that does not know the language.
- A function generic only over types can write its instantiation on the declared path (`@rust PATH::<crate::toy::Sym>`), and compiled code calls it by this path too.
- The host writes `include!(concat!(env!("OUT_DIR"), "/FILE"))` in the module that registers the library. In `library()` it registers the sources and `opens`, calls `register(&mut l)`, then registers the generic items and `on_start` (the toy host's `library()`, section 2). Code it registers in place of what `register` would register goes before `register`, which then skips that item; after it, the item's code is registered twice, an error of `install`. 
- The toy host has no `build.rs`: it is compiled into `tenon-lang`'s own tests, and `tenon-lang` cannot depend on `tenon-rust`. So the generated `tests/toy/registered.rs` is kept in the repository, and the `tenon-rust` test `registered` checks that it is the generated one (`UPDATE_GOLDEN=1` rewrites it).

**The host's crate**

- `tenon-rust/toy-build` is one: its `build.rs` compiles the programs of `programs/` into the modules `memo`, `limit`, `globals`, ..., each with its `run`.

**The generated module**

- `run_with(cx, &settings)`:
  1. puts every global variable back in the unbound state;
  2. converts the program's number literals with a suffix and string literals: once per function of a `(literal ...)` item that calls it, stored in thread-local cells and cloned when read; if one fails, the run ends with its error;
     the function is given `&str`, and its result is converted as that of any call (section 10.6);
  3. opens the outermost scope;
  4. calls the installed libraries' `on_start` (`rt::start(&GLOBALS)`; `Start::global` gives those of `GLOBALS`; not called when the process has not called `install`);
  5. runs the program top to bottom;
  6. gives the text the program's value is written as by its type's `show` (`None` when there is no value).
- `Settings`:
  - `Settings::default()` gives none.
  - `set_word(full, v)` (`v: T`, `T: rt::Word`): `T` is the variable's Rust type (`i64` for `num`, `u32` for `u32`).
  - `set_float(full, v)` (`v: T`, `T: rt::Float`): likewise (`f64` for `f64`, `f32` for `f32`).
  - `set_str(full, v)` (`v: &str`).
  - Each gives the variable with full name `full` a value, and gives `false` when the program has no variable with this name and carrier, or `v` is of another Rust type than the variable's; nothing is converted.
  - When the definition of a variable that was given a value runs, it binds this value without evaluating the right side ([Programs](program.md#run-api) section 3).
- `GLOBALS`, `global(full)`: the global variables a host can read (those whose type holds no function value), by full name (`Full`), as `Global` (section 8). When the process has not installed this library, `on_start` does not run, and the host takes the variables it needs from here before running.

**Running it**

- The output sink is `options.output` (as in `Options`, section 6).
- It makes this run's context with `Cx::new()`; `options.max_depth` is not read.
- A process that has not installed the libraries runs a compiled program the same way; its host first finds the variables it needs, as `on_start` would (section 8).

</details>

### 10.3 Types

| Tenon | Rust |
|---|---|
| foreign type | the Rust path its `foreign` item declares (`@rust`), with type parameters replaced by the Rust types of the arguments; a host's likewise (`crate::` is the crate that registers it) |
| foreign type with carrier `obj` and without `@clone` | `Rc<PATH>` (`ir::in_rc`) |
| integer literal without a suffix | `3i64`, `(-3i64)`; `3u64` for a type held as `u64`; other `word` types through `rt::Word::from_word` |
| float literal without a suffix | the shortest Rust literal of its value (`1.5f64`, `1e20f64`); other `float` types through `rt::Float::from_float` |
| literal with a suffix (`200u8`, `1.5_f32`), string literal | computed by the conversion function when the program starts and stored in thread-local cells |
| `X?` | `Option<X>` |
| `(result X Y)` | `Result<X, Y>` |
| tuple | a Rust tuple; of more than 12 positions `rt::Long<H, T>` over its groups of 12 (the last of 1 to 12): `H` holds the first half of the groups (rounded up) and `T` the rest, each the Rust tuple of its group where it holds one, else an `rt::Long` again (13 positions: `rt::Long<(A, .., L), (M,)>`; 25: `rt::Long<rt::Long<(..), (..)>, (Y,)>`) |
| other sum types | one generated `enum` per type: variants in the order of the tag names, carried values in an `rt::Carried` (an `Rc`, dropped on a new stack segment where the stack runs low), `#[derive(Clone)]`, a generated `rt::Out` and `rt::Part` (the value itself, from it and from a reference to it, so a generic Rust library function can take and give it), and a generated `rt::Same` where the program compares the type by structure, alone or inside another; the different ways of writing one type (a recursive sum type expanded or not, several mutually recursive ones) are the same `enum` |
| function type | `rt::FnVal<A, B>` (`Rc<dyn Fn(&Cx, A) -> Result<B, Error>>`, plus a name and number; with several parameters `A` is the type of a tuple of them) |

- So an `rt::Long` nests as deep as the logarithm of its number of groups, and rustc's checks of its types stay within the default `recursion_limit` at any length (a chain of 12 positions per level reached it at about 1500 positions).
- std's foreign types: `num` is `i64`, the other number types are the Rust types of the same names, `text` is `std::sync::Arc<str>`, `[X]` is `tenon_std::List<X>`, `(dict K V)` is `tenon_std::Dict<K, V>`.

<details>
<summary>Details</summary>

**Methods**

- When a method call's dictionary is known and the implementation is an `extern` that takes no dictionary, the generated code calls it by that `extern`'s path, like other builtin functions (section 10.6; `num`'s `+` is `tenon_std::num::add(..)`).
- Other `show`, `==`, `<` and `<=` are written by the generated code as dictionary functions by type, one per method (`eq_K`, `lt_K`, `le_K`, `show_K`), types held as one Rust type each their own:
  - `num`, `text` and other foreign types call the `extern` methods of their implementations (like `tenon_std::io::show_num`);
  - lists and `X?` call their `extern`s (like `tenon_std::num::eq_list`, with the inner dictionary being a generated dictionary type, section 10.6);
  - tuples by position (`a.2`; of an `rt::Long` the path through its tree, `a.1.0` for position 24 of 25 and `a.0.1.3` for position 15);
  - `@derive` sum types as in [Traits and impls](traits.md#builtin-traits) section 7;
  - methods written with `def` call their instance.
- A structural `==` implementation (the IR's `Same`) is `rt::Same` (`f64` and `f32` by IEEE 754 `==`). It reaches what a tuple holds, what a sum carries, and the type arguments that the `where` of a foreign type's `eq` names, whose `==` is structural too. Where one of them is carried by `word`, `float` or `str` and held as a Rust type of the library's own, by the path its item declares (one other than the number types of Rust and `std::sync::Arc<str>`), the comparison is the dictionary function `eq_K` instead, which runs that type's `extern`.

</details>

### 10.4 Functions, function values and numbers

**Functions**

- Each `def` without `@inline` is compiled into one Rust function per set of types it is used at (type variables and `where` dictionaries are replaced in monomorphization), giving `Result<_, Error>`.
  - A `def` whose calls, through the implementations of a trait, come back to it with larger types each time has no end of such functions and is an error: `program.next is called with ever larger types (num, then (pair num num), then (pair (pair num num) num), ...): ...`. It is one only where the types grow from one call to the next, more than 24 times, or more than 4 where the function has over 256 instances: types as deep as the program writes them, and any number of types, are none.
- Value parameters, and the value a call feeds the body (its input, the last parameter it starts from), are borrowed (`&T`) or taken (`T`) as the ownership pass marks them; it marks those of types with carrier `word` taken, since they are copied.
- The ownership pass also marks, and the code only follows: the locals each statement moves (read there for the last time, and once), each block whose result is moved out, a case moving its value where an arm takes what it binds, each arm that only reads what it binds (bound to a reference into the case's value), and the copies and global reads borrowed in place (below). A part is bound to a reference only where nothing assigns the whole value, or moves it, while the part may still be read. A copy `let x = y` that nothing takes, outside closures, of a local nothing else moves, is read as `y` wherever it is read. Taking apart a tuple takes it only where a position not copied as a word is taken; the positions nothing takes are bound to references into the tuple, and where the tuple is not moved the others are cloned one by one.
- A `case` of the IR, `Rhs::Case`, tests one tag. A `case` whose patterns test more is lowered to several, one in an arm of another: each tests the first part that the first branch still possible there asks for, and a test made is not made again. Where the same branches are left with the same tests still to make, it is the same test, however many ways lead there. A branch or a test that one way leads to is written there. One that several ways lead to is written at each where the copies add 32 terms or fewer; else it is written once, after the last test that all those ways pass: that test and those after it give a value of a sum made for them, whose tags `#0`, `#1`, ... are where a way goes on and carry the parts of the value read from there on that were not known before, and a `case` on it goes on. So the code grows with the number of different tests, not with that of the ways through them. The tests start from the positions of a tuple written as the value of the `case` (`(case ... (a, b))`, `(a, b) |> (case ...)`), and that tuple is made only in the branches that read it whole.
- A field read, `.FIELD` ([Sum types, case and type definitions](sums.md#fields) section 8), is one operation of the IR, `Rhs::Field`: the position where the field stands in what each tag carries, read alone.
- A change of fields ([Sum types, case and type definitions](sums.md#fields) section 8) is one operation of the IR, `Rhs::Change`: a value and the values to put at some positions of what its tag carries, these named for each tag. It takes the value, so a function that changes its parameter takes it. The value itself is changed where the statement moves it and nothing else holds it (`rt::Carried::changed`, or the same on the `Rc` of a value in the process), else a copy. The fields its values read of the old one are read before them, each once, by `Rhs::Field`, at those positions alone; the ownership pass binds one nothing takes to a reference, and marks one `takes` that the change fills again, when nothing reads the value between, nor, after it, a part of the value that a `case` or a tuple taken apart around lends: it may be moved out, so that a list in a field is added to in place.
- A value of a sum that a `case` takes apart, which nothing else reads and which is bound once for each time the case runs, gives its memory to a value an arm makes of a tag that carries one, of a sum other than the `@rust Option` and `@rust Result` aliases, one of its own type and tag before the others made in the same block: the lowering has the arm read the positions it uses by `Rhs::Field` (those of a tuple the tag's definition writes; a tuple a type variable stands for is one value) and make the value by `Rhs::Change`. Of the same type and tag, the change puts the positions put in it other than where they were, so the value itself is changed where nothing else holds it, else a copy, and a position put back where it was is not touched. Of another tag or type, the change, which names the tag taken apart (`Change::from`), puts every position of the tag made, and any position of the value taken apart may be moved out before it; where nothing else holds the value, the new one is made in its memory: in the process where both tags carry one value or both a tuple their definitions write (`Value::Sum` or `Value::Tag`), and in compiled code where what the two tags carry has the same Rust size and alignment (`rt::Carried::put_as`); else it is made anew. The value is made in the arm itself, or in the blocks of which one runs at its end (the arms of a case, a scope, the branches of a call). A position the arm reads around those blocks is read there by `Rhs::Field`; a block that reads one not copied as a word, other than one the statement it is in reads itself (as a case taking it apart), reads it again, so that it may move it out. A branch that does not make it takes the value apart itself, as do the arms of the other tags, so that the case reads only the tag; one that reads nothing of it leaves it. A `Rhs::Field` or `Rhs::Change` at places in some of the tags is only in an arm of a case on the same value for one of them, and a `Rhs::Change` with `from` only in one for that tag, giving each position of a tag of its statement's type once (`ir::lint`).
- A branch is a step given to a `@tail` parameter and read nowhere else (the IR marks its closure `branch`): it runs at most once, where the builtin call returns, in the frame it is written in. The ownership pass treats its body as an arm of a case at that call, so `(if (n < 1) xs (loop (n - 1) (list.map (id + n) xs)) 0)` moves `xs` into `list.map`; the generated code writes it in place as an arm of a `match`.
- Function parameters are generic parameters `&F` (`F: rt::Func<A, B> + ?Sized`). rustc makes one copy per closure type passed in and inlines it, as with the function parameters of typed host functions.
- Each Rust function written (a `def`'s, the top level's, a frozen closure's, or a part) holds at most 32 levels of blocks and 64 statements, those of the blocks and closures written in it counted (`tenon_rust::Budget`). Past these, code goes into functions of its own, `#[inline(never)] fn c{n}`, parts. Where a block is about to pass the depth, the rest of the block, its statements and its value, is a part, and the block ends by calling it. Where it is about to pass the width, the rest of its statements are parts run one after another, each a statement of the block that calls the part and assigns what it gives back; where there are more of them than the width holds, they are parts of parts, each holding at most as many parts as the width, so a long function is written in text that grows with its length times the logarithm of it. rustc's stack and its time per function so stay bounded however deep or long a function of the program is. A program whose functions stay within the budget is written as it would be without it.

**Closures and function values**

- Each closure takes all the parameters of its type, and each application of a function value gives all of them; no instance changes their number ([Function definitions](functions.md#function-values) section 8). Where a function of several parameters goes where one of one is taken, or a call leaves some out, the program read holds a closure written out that calls it, with the number (`Fun::id`) of the function value it calls where it takes the place of one.
- A step written in a function parameter position, other than a branch, is a Rust closure that borrows this run's local variables; local variables it assigns, or that are assigned outside it while it is still to be called, are kept in a `Cell` where their Rust type is `Copy` (numbers, `f64`, tuples, `X?` and `result`s of those), else in an `rt::Shared` (a `RefCell<Option<T>>`, empty only while a read has taken its value out, section 10.5; the IR marks them `shared`). A copy of an `rt::Shared` local read once by the next builtin or `def` call is borrowed in the cell (`&*lN.borrow()`) where nothing up to and in that call can assign it, a closure it runs included; its last read in the function's own statements, after which nothing reads or assigns it, takes it out (`into_inner`), except in a function that loops. The ownership pass marks both (`in place`, `moves`). Any other local variable, also one assigned in branches, is a plain one.
- The ownership pass marks a closure of one parameter borrowing it (`&A`) where its body only reads the parameter, counting a closure it applies in place that borrows its own; a step of one given as a host function's `Cond` is passed as `rt::CondFn`, which hands it the element by reference, and an application of a closure borrowing its parameter gives a reference.
- A function value (`rt::FnVal`) copies the variables it reads when it is made, and each call starts from these copies ([Function definitions](functions.md#function-values) section 8); a variable read there for the last time is moved in instead of copied, as the ownership pass marks it. A copy of a function value read once, by an application later in the same block, is marked in place, and the application calls the function value itself. Its code is made an `Rc<dyn Fn(&Cx, A) -> Result<B, Error>>` where it is written: `rt::FnVal::new(NAME, ID, Rc::new(..))`.
- Function parameters that a host function receives are generated closures `&rt::StepFn(..)`, and the host function is monomorphized on their type; `@tail` parameters are `rt::tail_param::<A>(k)`.

<a id="erased"></a>
**Erased closures**

- rustc counts, for each generic function, its instances on the chain of calls it walks while collecting them, and stops at its `recursion_limit` (128). Each step passed by its own Rust type to generic code (a `def`'s function parameter, through `rt::Frozen`; a host function's, through `rt::StepFn` or `rt::CondFn`) is one level of such a chain: each generic function it goes through has one more instance on it.
- The height of code is the largest of: for each step written in it, other than a branch, the height of its body plus one; for each `def` call, the height of the `def` plus the largest height of the steps it is given; the height of each block in it. Functions that call one another (a component of the call graph, conversions and the methods of dictionaries a call passes counted as calls) have the sum of their heights.
- A step is erased where its body has a height of `Budget::levels` (32) or more, or a function parameter of its `def` that it reads has that many levels. A parameter has the most levels of the steps it is given: a step one more than the larger of its body's height and the levels of the parameters it reads, and one where it is erased or passed as `dyn` between functions on a cycle (details), since the `dyn` ends the chain rustc walks. An erased step's Rust closure goes behind `&dyn Fn` inside the `rt::Frozen`, `rt::StepFn` or `rt::CondFn`, which then has one instance per function type. Closures that wrap a function parameter and give it to the next `def` are so erased once every 32 `def`s.
- So no chain holds more than 32 levels, and a crate holding generated code builds within rustc's default `recursion_limit`. Function values and applications are no level: a function value is made a `dyn` where it is written, and an application calls its function with no generic function between (section 10.5).

<details>
<summary>Details</summary>

**Functions**

- Calls that pass a parameter on as is use the same type.
- Between functions that can come back to themselves through calls (on the same cycle in the call graph, all taking function parameters), arguments made from the caller's type parameters (newly written closures, parameters given new arguments by a self tail call) are passed as `&dyn rt::Func<A, B>`. So rustc makes finitely many instances.
- An erased frozen step is `rt::Frozen(NAME, ID, &lNc as &dyn Fn(&Cx, A) -> Result<B, Error>, &lNm as &dyn Fn() -> rt::FnVal<A, B>)`, the two closures bound to locals of their own next to `lN`. The `dyn` is below the wrapper: `&rt::Frozen<C, G> as &dyn rt::Func` would not do, since rustc reaches the wrapper's generic `call` through the `dyn`, one instance per closure again.
- A height counts the levels on any chain that starts in the code, erased steps included, so every step that is not erased has fewer than `levels` below it. Tests set `levels` to 0 to erase every step (`TENON_RUST_BUDGET=DEPTH,WIDTH,0`).
- When a self tail call gives a function parameter a new argument, the parameter is `rt::FnArg<'_, F, A, B>` in the loop (the caller's `&F`, or a newly made `rt::FnVal`).
- A function body has the first parameter `cx: &Cx` only when it needs the context.

**Parts**

- A part takes what its text names of the code around it: the context (it then starts with the stack check of a `def`'s function, section 10.5), `settings` in the top level, the guards of scopes the block opened before the cut, and each local variable:
  - by value: one of a `Copy` type, and a plain one the part moves where no closure or reference around borrows it;
  - a plain one the part binds by value too, declared in the part instead where the part binds it before it reads it; where the code after the part reads it, the part gives it back with its value, as a tuple, and the block assigns it;
  - any other plain one as `&T`, a cell as `&Cell<T>` or `&rt::Shared<T>` (never taken out of it), a function value as `&rt::FnVal<A, B>`, a function parameter, a closure run by reference or a frozen one as `&dyn rt::Func<A, B>` or `&dyn Fn(&Cx, A) -> Result<B, Error>` (a type parameter per closure type would make rustc's collection of instances slow);
  - inside the closure of a statement that borrows global variables in place (`with_gN`), one from outside the statement that the part moves is read by reference.
- In a function that calls itself in tail position, a part holding such a call gives `rt::Next::Again` of the new arguments (a function parameter's `Some` of its new function value, or `None` where it keeps its own) after handing over the scopes it opened; each part around hands over its own and gives it on, and the function puts the arguments in place, hands over its scopes and continues its loop; otherwise such a part gives `rt::Next::Done` of what it gives.
- A frozen closure's function `b{l}` that a part calls but does not see (a self tail call giving the closure as an argument, section 10.5) is written again in the part.
- No part reads a value that a field is taken out of (`takes`, above) by the code around it before the change that fills it; the cut moves past such places. A part that takes a value as `&T` and takes a field out of it takes it out of a copy.
- A part run in turn gives back, as a tuple, each variable it binds that the code after it reads (one of the code around, as above, or a new one, which the block then declares), and the guards of the scopes it opens and does not close; it takes by value the guards of the scopes opened before it that it closes. It ends only where the code after it reads nothing it binds that it cannot give back: a reference into a value, a closure run by reference or a frozen one, a closure written in place, a copy or global variable read in place, or a value a field is taken out of. Neither kind of part starts between a closure written in place or a copy read in place and the statement reading it.
- A part cut where no bundle is passed is the root of one where parts inside it take variables of the code around it: `struct E{n}` holds those that these parts read by reference or as copies (`Copy` values, references, cells, `&dyn` functions) and none of them binds. The root makes it and passes `env: &E{n}`; a part inside takes `env` where it reads a field or holds a part that does, and starts with `let lK = env.lK;` for each field it reads. So a variable read deep inside nested parts is written in each part that reads it, not in each part on the way. A Rust closure written in place reads the bundle of the part around it; the body of a frozen closure's function or of a function value starts with none. Without parts inside that take the bundle, the root takes these variables as parameters.

**Numbers** (`Step::id`)

- They follow the rules of `Fun::id` in section 4 (the IR's `IdRule`).
- Which have numbers and which are equal is the same on both paths, but the numbers themselves differ: compiled numbers are IR keys, in-process ones are in-process counters. So things cached by number are not shared between the two paths.
- Partial applications have no number.

</details>

### 10.5 Depth, self tail calls, global variables, errors

**Depth**

- Calls are not counted, and there is no limit of depth and no error for it ([Checks and warnings](errors.md#runtime) section 2): a call of a `def` and a conversion through a function are `fN(..)?`; applying a function value is `{ if rt::run_low() { let mut a = Some(ARG); rt::again_dyn(&mut || f.call(cx, a.take().unwrap())) } else { f.call(cx, ARG) } }`; a function value applied where it is made has its body written in place, on the stack of the code around it, which the checks of `def`s and parts bound.
- The function of each `def` whose body may call it again (a call of a `def` other than a self tail call, a function value, a method other than an `extern` one without constraints, a conversion, or a builtin given functions or dictionaries) starts with `if rt::run_low() { return rt::again(|| fN(..)); }`, and an application switches stacks before the call where the stack runs low. A function that makes no such call is no part of a recursion. So no generic function lies on the path from a call of a `def` to the next, and rustc's limit on nested instances of one function does not bound a chain of calls.
- Switching stack segments when the remaining stack is too small is the same as in process ([Function definitions](functions.md#redefinition-recursion) section 6): a recursion of any depth runs, and one without end takes memory until the system stops the process.

**Global variables**

- One thread-local cell per variable.

<details>
<summary>Details</summary>

**Depth**

- The names of `rt::FnVal::new` and `rt::Frozen` (`Step::name`) are the span the closure is written as in the source text.
  - Each source text used (program, imported files, registered sources) is written once in the module, `static S{k}: &str`, and a name is a slice of it, `&S{k}[a..b]`. So the output's length grows linearly with nesting depth.
  - Both paths give the same names.

**Self tail calls**

- The function body is `'top: loop`; a self tail call puts the new arguments in place and does `continue 'top`, which does not count a level.
- A value parameter (or the input) that every self tail call passes on as it is, itself or a copy of it read only there while the body never binds the parameter, stays borrowed (`&T`) and is not put again; one that a self tail call gives another value is taken, since the loop binds it anew.
- The scope of this round hands the saved old values of global variables to the outer scope, keeping only the oldest for each variable (as in process, [Function definitions](functions.md#redefinition-recursion) section 6).

**Global variables**

- For types with carrier `word` it is an `rt::WordCell`:
  - the number the program reads and writes; when the variable's Rust type is not `u64`, it is stored and read through `rt::Word`, storing `x as u64`, like `Value::Word` in process;
  - a "has a value" flag that only `Global::word` reads, so `Global::word` gives `None` when there is no value.
- Others are `Cell<Option<T>>` where `T` is `Copy`, else `RefCell<Option<T>>`; `None` means no value yet, and reading it is an internal error. Literals the program converts when it starts are held the same way.
- An assignment records the value it hides in the innermost scope (`rt::scope`), which puts it back when the scope ends; dynamic scope follows [Variables and scope](variables.md).
- A scope is opened only where something inside may bind a global variable: the ownership pass drops a call's scope (that of its body, or of the rounds of a self tail call loop) and a sequence's scope where nothing inside assigns one, calls a `def` that may, or (where any function binds one) runs code it cannot name: a function value, a function argument, or a trait method, other than a `@pure` one or an `extern` of an implementation without constraints (a closure written in the same function, passed to a call, is read as part of it); the statements of a dropped sequence scope run in the block around it. A scope with nothing kept ends, or hands over to a self tail call, without touching what is kept.
- Reading a variable of the second kind clones it, except where the ownership pass marks the read in place: the statement of the same block that reads it once only borrows it, and nothing from the read up to there can bind a global variable. That statement is a builtin, a `def` that borrows that parameter and cannot bind one, or a case; what can bind follows the rule for scopes above. Where any code of the program binds a global variable, a builtin's function arguments must be closures of the function that cannot bind one, the traits of its constraints must have `@pure` methods only, and a case is not borrowed in place; a statement that makes a self tail call never borrows one. There it is borrowed where it is, in a closure around the statement (`with_gN`), unless the code of the statement written in that closure (its blocks, and the closures written in place that it applies) binds a local that code outside it binds too: the closure cannot assign a variable that is moved or not yet assigned around it, so there the global variable is read as a copy. A copy `let x = y` read once by such a statement of the same block, or by an unpack, which does not read `y` itself, is marked the same way where nothing in between binds or moves `y`, and that statement reads `y`.
- A read of a variable of the second kind that a later statement of the same block assigns again, no statement between possibly reading a global variable, is marked taken (`Stmt::take`) when it is lowered, for the run in process too. A statement may read one where it reads one, calls a `def` that may (its body, or one it calls, does, as the definitions are when it is lowered), applies a function value, passes a function that is not a closure of the function that cannot, makes a self tail call, or calls a method of a trait whose methods are not all `@pure`. The read takes the value out of the variable (`take_gN`; in process the variable holds `Value::Nothing` until the assignment) where the innermost scope already keeps the variable's outer value, and copies it otherwise, as the first assignment in a scope keeps the value it hides; an earlier read of the variable is then not borrowed in place past it. It copies too where a host was handed a `Global` of the variable (section 8), and in process, in a program of a session in which a definition that may read a global variable took the place of one that code made before calls. An error between the read and the assignment ends the scope, which puts the outer value back, or the run; a session puts the variables back as they were before the item.
- A read `let x = y` of a local variable `y` that a closure run by reference (a step written in a function parameter position, a branch too) reads or assigns, not a number and not a function, is marked taken the same way when it is lowered, for the run in process too, where a later statement of the same block assigns `y` again and no statement between may reach it. A statement may where it reads `y` (inside its blocks too, a function value it makes copying `y` included), makes a tail call, or reads a function that may: a closure of the function run by reference whose body, or a closure it runs, reads or assigns `y` (applied, passed or made a function value), or a function that is neither a closure of the function nor its parameter. A `def`, a trait method or a dictionary cannot reach `y` other than through such a function, and a function value holds copies, not `y`. The read takes the value out of the variable (in process out of its place, compiled `take()` of its `rt::Shared`); compiled, a variable held in a `Cell` or as a plain local is read as before. An earlier read of `y` is then not borrowed in place past it. An error between the read and the assignment ends the run: a host function passes on the error of a function argument and runs it no more (section 6, `Error`), and a function value made of the closure, which may run later, holds copies of what it read when it was made.

**Errors**

- `assert` and host functions' own failures (`Error`, or the library's own error type, section 10.6) are `Error`, passed out all the way by `?` and given by `run_with`.
- Only a call of a builtin declared `@at` ([The standard library (std)](std.md#declarations) section 1), written in the source, has a position, the place of the call in the source as in process: `rt::at(CALL, "PATH", LINE, COL)?`. `rt::at` passes a success on as it is and gives the error that position where it has none, on a cold path, so a call that succeeds pays only for the test `?` makes anyway. Every other call is written without one, and its error has no position ([Checks and warnings](errors.md#runtime) section 2).
- `print` writes through `Cx::output` to the output sink `rt::run` gives.

</details>

<a id="host-calls"></a>
### 10.6 Host function calls and Rust paths

Every builtin function (std's and each host's) is called as `rt::wrap(rt::host(cx, PATH, (args,))).ok("M.NAME")?`, inside `rt::at(.., "PATH", LINE, COL)` where it is declared `@at` and the call is written in a source (section 10.5).

- `PATH` is the Rust path the item declares. A declaration is enough to generate the call, so a declaration-only library (`build.rs`) can generate it too.
- At a call in a function's body and in the conversion of a literal, when the process has its `Typed` and knows it does not take `&Cx`, it is called directly as `rt::wrap(PATH(args)).ok("M.NAME")?`, and the function that calls it does not need `cx` for it (std's operator implementations are like this).
- A method of a generated dictionary (`D0`, ...) that runs an item's code always calls it through `rt::host`.

**Context and result**

- `rt::host` decides whether to pass `&Cx` by the function's Rust signature. What the function gives may borrow the context.
- Where an argument becomes the parameter's type only by a coercion (a `@mut @rust Vec<T>` one passed as `&mut [T]`, the one function of a `p...`, a function passed as `&dyn Step`), or is made by what the function takes (`rt::fit`), the call says how many arguments there are, `rt::host::<_, (_, _), _>(cx, PATH, (a, b))`: with them rustc knows the function's parameters before it checks the arguments, also where the first is `&Cx`.
- `rt::wrap(..).ok("M.NAME")` takes the result (`M.NAME` names the item in the errors of a build only, [Using Rust libraries: tenonc](tenonc.md#unfit) section 3.3; the compiled program keeps no such text):
  - `Result<T, tenon_lang::Error>` as is;
  - other `Result<T, E>` (`E: Display`, the library's own error, such as `ParseIntError`): the error becomes a runtime error (below);
  - any other result is the value.

**Rust paths and the crate the generated code is in**

The path an item declares (`@rust PATH`, `MODULE::NAME` of `(rust MODULE)` with a Rust keyword written `r#NAME`, [The standard library (std)](std.md#rust-paths) section 1) is written into the generated code as is, so it must refer to that function or type **in the crate the generated code is compiled into**.

- A path starting with `crate::` refers to the crate that registers it: programs using this library can only be compiled into that crate (by its own `build.rs`).
- A path starting with a crate name (`aware_lib::Coin`) works wherever that name is visible: in crates that depend on it (the item must be `pub`), and in the registering crate itself, whose root must then write `extern crate self as NAME;`.
- When `install` checks paths (section 5), `crate::` in the paths `typed!` and `rust_path!` give has already been replaced by the crate's name (`CARGO_CRATE_NAME`). A declared `crate::` matches any crate name, and everything else must be identical.

<details>
<summary>Details</summary>

**Value parameters**

- Where the process has the function's `Typed`, each argument is made the Rust type its shape names, by carrier as in process (`Arg`):
  - numbers and floats as they are, of the one Rust type of their type (section 7); texts to `&str`, `String` or `Arc<str>`; options and tuples part by part; a value of any type as it is, or a reference to it;
  - a library's type with type parameters (`List<String>` for `[text]`) through `rt::Each<K, B>`, which the library implements for its type and for a reference to it: `each(f)` makes a `B` of each part of the `K`th type parameter;
  - where `rt::Pass` (next) makes that type, it is written `rt::Pass::pass(..)`.
- Where only the declaration is known, they are converted to the Rust types the function wants through `rt::Pass::pass(&x, &mut Default::default())`.
- `Pass` implements, for each compiled type, the shapes a function might take: a reference to `T`, a copied `T`; text from `Arc<str>`; lists, `X?` and theirs; tuples by position; `&dyn Display` and `&dyn Debug` of the compiled value where its type implements them (std: `&dyn Debug` of a list is its `Vec`). The full table is in [Using Rust libraries: tenonc](tenonc.md#params) section 3.1.
- The second argument is a temporary in the call's statement (`Pass::Store`, mostly `()`), where values that need a copied value to borrow (`&String`, `&[String]`, `&[&str]`, slices of numbers) are put.
- Values of type variables are passed as is (taken), also at a position of a tuple (`t:(a, num)`) and where the host function registered takes any value (`Value`) for a parameter of a written type.
- A tuple of more than 12 positions is passed as `rt::Long` where its type is a type variable or a function's (`Step<rt::Long<..>, B>`). Where the declaration of a declaration-only library writes it for a parameter or the result, also inside another tuple, the Rust function takes and gives the Rust tuple of as many positions: each is converted on its own. Inside a list, an option, a library type, a `@mut` parameter, or what a `@closure` function takes or gives, of a library declared by its source alone, it is an error of `tenonc`, and of a host's own (`Library::declared_host`) the value is given as `rt::Long` ([Using Rust libraries: tenonc](tenonc.md#params) section 3.1).
- For a declaration-only library, a value of a result, and one of an option, or of a library type with type arguments, that holds options, results, tuples or such library types (`[(text, num)]`, `[text]?`, `[[num]]`) is passed through `rt::Deep::deep(&x, &mut Default::default())`. `Deep` builds the value whole through `rt::Part` (rt implements it for numbers, text, foreign values and references to them, options, results and tuples); a library implements `Part` and `Deep` for its own types (std: a `Vec` or `List` of parts, a slice of parts held in the temporary, or a reference to the list). The generated code finds these values by their shape alone, not by the name of the type.
- `Part`, `Deep`, `Owned` and `Out` are not implemented for a library's own Rust type carried by `word`, `float` or `str`, and generated code may not implement them (Rust's orphan rule). Where a converted value holds one, the conversion goes by a form (`rt::Form`) written in the call: `rt::Carrying<T>` for such a type, `rt::AsIs<T>` for a type those traits convert, `Option`, `Result`, tuples and `tenon_std::List` of forms. `rt::FormDeep`, `rt::FormPart`, `rt::FormOwned` and `rt::FormOut` then do what the four do. A result goes by `Out` where the library implements it for the whole compiled type (`rt::formed(..).held()`). So goes a value the function gives that holds a `result` whose error is declared a text: `rt::Shown` is the form of that text, which `rt::FormOut` makes of any `E: Display`, or of a path. A library with code implements `Form` and the traits of forms for its own types with type parameters (std's `List` and `Dict`).
- For a value whose declared type holds a type variable, a sum or a function inside another type, or is a sum, the function's own parameter tells the conversion: of a type parameter of the function several conversions make a value, and rustc infers none.
  - It is written `match (&x, &mut Default::default()) { (x, s) => 'fit: { let f = rt::fit::<_, X, FORM, HOW>(); if false { let p = f.taken(); unreachable!(); break 'fit p } (&&&&f).made(x, s) } }`. The `break` is never run: it gives rustc the parameter's type `P` before it looks for `made`.
  - Method lookup then takes the first that gives a `P`: `x` as it is, copied (`X`); `rt::Whole<X>`, a reference to it, and what a library implements it for (std: `&[T]`, `&Vec<T>`, `Vec<T>` of a list), which copies no element of a slice; `rt::MakesDeep<P>`, implemented by the form, in which `rt::ByValue<T>` is a part of a type variable, a sum, a function or a number, given as it is; `Option<&T>` of an option and `Result<&T, &E>` of a result; and `HOW`, the conversion of any other value (`Pass`, `Deep` or a form).
  - A `@mut` argument is made so by `owned` (`rt::MakesOwned`), and the result of a `@closure` function by `made`, or by `given` where it holds a value in an `Rc`.
  - A library with code implements `rt::Makes` and `rt::MakesOwned` for the form of each of its own types with type parameters, and `rt::Whole` for what it is borrowed as.
- Elsewhere rustc infers the function's Rust types from the arguments, so generic library functions whose type parameters stand for other types must write out their type arguments on the path, and methods are written with Rust's full path ([Using Rust libraries: tenonc](tenonc.md#sources) section 2).
- A parameter written `@rust TYPE` has its argument converted as above and given as `rt::arg_as::<TYPE>(..)`, an identity function, so rustc takes `TYPE` for the conversion and the function's parameter (`impl Trait`, a type parameter) without inferring it; a `@mut` one declares `let mut mut_argJ: TYPE;`. A host function written for the language takes no such parameter: `install` rejects it unless its code is registered by `Library::glue` (section 5).

**Function parameters**

- They are passed by their declared types: `@tail` ones as `TailParam<A>`, `@closure` ones as a Rust closure, others as `&rt::StepFn(..)`. `A` and `B` of a `Step<A, B>`, `Cond<A>` or `TailParam<A>` are the types compiled code holds the values as (section 10.3): nothing is converted.
- A `@closure` argument is a closure literal written in the call of the Rust function, so rustc reads its parameter types from the function's `Fn` bound: it makes its arguments compiled values through `rt::Out`, runs the function value with the context of the run, and gives the result through `rt::Pass` (`rt::Given` for a value held in an `Rc`). Where the function value fails it calls `rt::fail`, which keeps the error in a thread-local cell and unwinds (`resume_unwind`); the call is `rt::caught(|| rt::wrap(PATH(..)).ok("M.NAME"))?`, which catches that unwinding and gives the error, and lets any other panic go on. Such a call is made directly, not through `rt::host`, so the Rust function takes no context.
- `&rt::StepFn(..)` is a `Step<A, B>`, and also a `Cond<A>` when the Rust type it gives is `rt::Word` (true when not 0).
- The host function's parameter type decides which is used (`S: Step<A, B>` or `C: Cond<A>`), so the generated code does not need to know; the same holds for declaration-only libraries.
- Each argument has its own closure type, from which rustc infers the type parameter.
- The arguments of `p...` are each a closure with no common type, so `&[e1 as &dyn Step<A, B>, ...] as &[&dyn Step<A, B>]` is passed (`S` is `&dyn Step<A, B>`).
  - An empty slice of this type when no argument is written.
  - One dynamic call per argument (`union`, `first` and `best` call once per list, not per element).
  - When only one argument is written, `std::slice::from_ref(e1)` is passed, and `S` is its closure type; where only the declaration is known, `&[e1]`, which rustc makes the `&[&dyn Step<A, B>]` or the `&[S]` the function takes.
- For functions that give a `Tail`, the generated code then calls the argument of the chosen parameter by `rt::tail_parts` (still a tail call when in tail position).

**Dictionaries**

- For each constraint of the signature (except that of `x:a...` where each argument has its own type), a `&D3` is passed after `cx`.
- `D3` is a generated zero-size type, one per (trait, type) used, implementing that trait's Rust trait (the `@rust` of the `trait` item, section 3).
- Each method calls this type's dictionary function, and the result is converted to the method's result type: the truth of `eq` and `ord` to 1 or 0 of it, the text of `show` through `rt::Back::back`.
  - For a trait without a role, such as `number`, it calls the `extern` method of this type's implementation directly and converts its result through `rt::Out::out`; such methods must take no dictionary.
- rustc infers `E` from `&D3`, monomorphizes and inlines:

```rust
pub struct D3;
impl tenon_std::num::Eq<i64> for D3 {
    #[inline]
    fn eq(&self, cx: &Cx, x0: &i64, x1: &i64) -> Result<i64, Error> {
        Ok((eq_2(cx, x0, x1)? as i64))
    }
}
let l7: tenon_std::List<i64> = rt::wrap(rt::host(cx, tenon_std::list::distinct, (&D3, l6))).ok("list.distinct")?;
```

- Nested constraints (`eq [a]` needs `a: eq`) pass the inner type in the dictionary function: `tenon_std::num::eq_list(cx, &D4, a, b)`.
- The generator needs only the `@rust` path of the `trait` item, the methods' Rust names and the signature convention (`ir::rust_trait`); it does not recognize std's functions by name.

**`x:a...` where each argument has its own type** (`print`)

- One `&P1(&x) as &dyn tenon_lang::Apply<R>` per argument. `P1` is a generated type (one per (trait, Rust type)) wrapping a reference to the argument, and `apply(cx, k)` calls `D3`'s `k`th method.
- The received value when no argument is written.

**Foreign values held in `Rc`**

- Arguments of foreign types stored in `Rc` (`obj` without `@clone`), of the `@rust Option` and `@rust Result` type definitions of one, and of a foreign type with one among its type arguments (a list of one), are passed as `rt::Given::given(x, &mut Default::default(), "M.NAME")?` (`ir::holds_rc`).
  - What the function borrows (`&T`, `Option<&T>`, and of a list `Vec<&T>`) is borrowed, with the `Rc` put in a temporary of the call's statement; of `Rc<Box<T>>` also `&T`, so a library type declared `Box<dyn Trait>` is passed as `&dyn Trait`.
  - A result of one goes by the form: `<Result<rt::InRc<T>, rt::Beside<F>> as rt::Gives<_>>::give(..)`, where `InRc<T>` is borrowed or taken and the type beside it, of the form `F`, is made of a reference (`rt::Makes`).
  - What it takes (`T`, `Option<T>`, and of a list `Vec<T>`, `&[T]`, as std implements `rt::Given` for `List<Rc<T>>`) does `Rc::try_unwrap` on each element and reports an error when it is shared (rules in [Using Rust libraries: tenonc](tenonc.md#library-types) section 4).
- The ownership pass treats such parameters of builtin functions with unknown signatures (declaration-only libraries) as taken, so a variable is moved in at its last use and not shared.
- Such positions inside tuples are passed a copy (`Rc::clone`) and can only be borrowed.

**`@mut` parameters**

- The argument is taken (the ownership pass treats a `@mut` parameter of a declaration-only library as taken, whatever its type), and made a Rust value inside the argument itself: `{ mut_argJ = rt::Owned::owned(x, "M.NAME")?; &mut mut_argJ }` for the `J`th `@mut` parameter (from 0), so rustc reads the type of `mut_argJ` from the function's parameter and the build's errors name the parameter.
- `rt::Owned` makes a number one of the Rust number types `Pass` makes, a text an `Arc<str>`, `String` or `PathBuf`, a foreign value held in an `Rc` its `T` by `Rc::try_unwrap` (the error of section 4 where shared), one stored directly as it is, and the options, results and tuples of those; std makes a list a `Vec` of such elements.
- The call is a block declaring each `mut_argJ` (`let mut mut_arg0; let mut mut_arg1;`); after the call `rt::Out` makes the compiled value of each: the block gives them where the declared result is only those values (`let _: () = CALL;`; the one value itself where there is one), else the tuple of the function's result and them.

**Results**

- A typed host function's result is converted back by its shape, as its arguments are: through `rt::Back::back` where that makes the compiled type, else part by part (`rt::Each` for a library's type with type parameters); tuples by position. What a function parameter is given and gives, and what a `@tail` one is called on, is converted in the closure passed.
- A declaration-only library's result is converted through `rt::Out::out`, wrapped in `rt::back_of("M.NAME", ..)` so the build's errors name the item (full table in [Using Rust libraries: tenonc](tenonc.md#results) section 3.2). `Out<A>` is implemented by the compiled type, made of the Rust value `A`, so a library implements it for its own type from any Rust type, generic ones included: rt implements it for numbers, text, foreign values, options, results and tuples, nested to any depth, from the values and from references to them (not to a value held in an `Rc`); std implements it for a list from anything Rust iterates over (`IntoIterator`) whose items `Out` converts. The result is converted inside the call's statement, so what it borrows from the temporaries of the arguments is still alive. Unlike `Back`, `Out` has no impl for every type, so options, results and tuples of any depth fit.
- Not converted when the result type has type variables or is not read; of a `result` that has some, each of its two types without one is converted.
- `rt::wrap(CALL).ok(NAME)` makes a `Result<T, E>` the function gives the error of the run. Where the declared result is a `result`, it is `rt::wrap_in::<N, _>(CALL)`, `N` how many `result`s its type has one in the `ok` of the other (`((),)` for one): only a Rust type with one `Result` more ends the run by the outermost. Of a function written for the language it is `rt::wrap_own(CALL)`, where only a `Result<T, tenon_lang::Error>` ends the run.

**Builtin functions with no result** (`print`, `assert`)

- They have no declared last parameter (nor has an operator, whose last operand is the IR's `last`).
- When parameters are left out, the IR's `last` is the previous step's output and fills the next parameter (the `x` of `x |> print`).
- When all are written, the last parameter is written once, and `last` is its argument (the `m` of `(assert c m)`); `x:a...` has no `last`.
- The generated code passes `last` to its parameter just like the written arguments.
- std's functions are generic functions in the crate `tenon_std` ([The standard library (std)](std.md#rt) section 1.2).

**Rust paths and the crate the generated code is in**

- The toy host writes `(rust crate::toy)`, compiled into each crate that puts its code in module `toy` (the tests `lang_files` and `host`, the differential test's crate `toy_host`, `toy-build`).
- A library whose programs are compiled into other crates too writes its crate's name; where its own crate also compiles some, its `lib.rs` has `extern crate self as NAME;`.
- std writes `tenon_std::...`, which works in any crate that depends on `tenon-std`.

**Errors**

- `E`: a runtime error, when a function's result is `Err(E)` of a `Result<T, E>` other than `tenon_lang::Error`, written by `Display`, and its declaration says no `result`. In process (`rt::wrap(..).named`, section 10.1) it is `M.NAME: E`, `M.NAME` the builtin function's full name.

</details>

### 10.7 In process only

- Programs and definitions given only at run time: `run`, `execute`, `Session`, `Compiled::function`, the command `tenon`, and the Python module ([Python bindings](python.md)).
- A host decides itself when to run the compiled program (a command line may run a compiled one by default, and in process one it is given).

<details>
<summary>Details</summary>

- Libraries registered by `tenonc tenon` (section 10.1): values stored in `Rc` (`rt::Held<T>`: the `Obj` holds the same `Rc<T>` as compiled code) are handed out by `Conv::of_taken`.
  - When no one but the call holds the value the call gives, it is moved out of the `Rc`. This is when the `Rc`s of the `Obj`, of lists wrapping it, of `X?` and of tuples each have only one holder, and the last parameter is owned by the call.
  - Otherwise the `Rc` is copied.
  - So functions that take `T` get it only at the last use, as in compiled code.
- A field read by `Rhs::Field`, not a number, of a value bound once and not in a cell, outside a block that changes the value, is held nowhere where the process moves the value at the same places whether each read of the field counts as a read of the value or not: each read of it reads the field of the value again, as compiled code reads a reference, so a branch that moves the field out of the value finds it held only there.
- A tuple an `unpack` takes apart, where the process moves it there, gives its memory to the first tuple of as many positions made after it in the same block, else in the blocks at the block's end of which one runs (the arms of a case, a scope, the branches of a call made after it) of the last statement where one of them makes one, each tuple taking the memory of one `unpack` at most. Where nothing else holds the tuple taken apart, its positions are moved out and the new tuple is made in its memory, else it is made anew. A tuple a tag whose definition writes a tuple carries is that tag's memory, so a tag of positions taken apart by a `case` gives its memory the same way, and a tag of positions made of a tuple keeps the tuple's. Compiled tuples are not held in memory of their own, so compiled code has no such rule.

**Differential test**

- `tenon-rust/tests/differential.rs` compiles every program in `tests/lang` and `tests/bench` that passes the check (std and the toy host) into one crate (`target/tenon-rust-diff`) and runs it.
- It compares the written lines, values and the toy host's cache hit counts with the in-process run. Where that fails, the compiled program must fail with the same message, at the same position where the call that failed is of an `@at` function and at none elsewhere ([Checks and warnings](errors.md#runtime) section 2). A program the in-process run stops at its depth is left out, since compiled code does not count calls; so does the random program test (`scripts/random-tests`).
- The test `tests/compiled.rs` of `toy-build` uses the same comparison to check the `build.rs` setup.

</details>
