# The standard library (std)

See also: [Evaluation](evaluation.md) for how functions connect into a pipeline; [How a host registers](host.md) for how a host registers; each host library's own docs for its functions.

- The modules are `std.opt`, `std.list`, `std.pipe`, `std.flow`, `std.num`, `std.io`, `std.result`, `std.f64`, `std.text` and `std.dict`, together called **std**. A program imports them by these names and writes their functions without the `std.`: `list.map`, `text.trim` ([Names and modules](modules.md#lookup) section 4).
- Their declarations are in `tenon-std/src/{opt,list,pipe,flow,num,io,result,f64,text,dict}.tn`; the Rust code is in `tenon-std/src/lib.rs` and its submodules (the library `std` of the crate `tenon-std`, `tenon_std::library()`).
- The host passes std to `install` together with its own libraries, usually first; the core does not add it on its own ([How a host registers](host.md#install) section 5).
- Each of their sources imports the modules it uses (`(import std.num)`), as every registered source does, and they import each other in no cycle: `std.num` and `std.flow` import nothing, the others import `std.num`, `std.result` also `std.io`, and `std.text` and `std.dict` also `std.io` and `std.list` ([Names and modules](modules.md#import) section 3).
- Every program that has it installed opens the first seven ([Names and modules](modules.md#modules) section 2), so a program writes `filter` and `index` without a module. `std.f64`, `std.text` and `std.dict` are not opened: a program writes `(import std.f64)` or `(import @qualified std.f64)` (sections 7 to 9).
- The crate `tenon-std` also has the module `std.sys` (files, standard input, arguments), a library of its own that a host adds or leaves out (section 10).
- Signatures are written as `:browse` of `tenon repl` writes them ([Interactive sessions](repl.md)): full names, without the line of description it writes before each foreign type and function.
- How functions connect into a pipeline (missing parameters, junctions, function names written alone) follows the language's general rules ([Evaluation](evaluation.md)); this document only says what each function does.

The examples run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2 and the lines below:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
(def (dup n:num) [n, n])
l = [1, 2]                                      # [1, 2]
```

<a id="declarations"></a>
## 1. Declaring and implementing builtin functions

A builtin function's signature is declared with `extern` in a registered source, and its body is implemented in Rust.

- The sources are std's nine and those a host registers ([How a host registers](host.md)); all of them are read when `install` runs at the start of the process.
- A host lists with `Library::opens` the modules every program opens; functions of other modules are visible only after the program `import`s that module.
- `extern` may only be written in the sources the language and the host register; writing it in an imported file or a pipeline is an error.

```text
(extern [@ATTR ...] (NAME [@tail | @closure | @mut] [@rust RTYPE] PARAM:TYPE ... LAST:TYPE) [RESULT] [where a: TRAIT + ..., b: TRAIT])
```

<details>
<summary>Details</summary>

- The full signatures are those in these sources; `:browse M` of `tenon repl` lists those of module `M`, with full names.
- The comment line just before a declaration is its description.
- The types of a declaration may name the type definitions the registered sources declare: one of its own module or of a module its source imports by its name, any by its full name (`lights.light`). The type definitions are read before the `extern` declarations, so a declaration may name one written after it.
  - Two modules its source imports with a type definition of the written name, its own module having none: `light is ambiguous: M.light and N.light are both visible; write one of them` (write the full name). One of its own module is the one the name names.
  - Type definitions whose bodies name each other: `ring: its body names a type whose body names ring`.
- Assignment is not a function and has no declaration.

</details>

<a id="rust-paths"></a>
#### Rust paths

Each `extern` (also the `extern` methods of an `impl`) and `foreign` item points to the Rust function that implements it or the Rust type that stores its values.

- The path is written in the source, so reading the `.tn` alone tells you. The backend that compiles to Rust calls it directly by this path, writing it as is.
- A source writes at most one `(rust MODULE)` item. Its `extern`s are by default at path `MODULE::NAME`, when the name is a Rust identifier (operators and `impl` method names usually cannot be written this way); a Rust keyword is written `r#NAME` ([Names and modules](modules.md#registered-only) section 7). A foreign type without `@rust` likewise takes `MODULE::NAME`. Its other items (type definitions and their tags, traits and their methods, `def`s) have no Rust path.
- The attribute `@rust PATH`, written among the other attributes of an `extern` or `foreign`, gives that item its own path:

```text
(extern @rust tenon_std::pipe::if_then (if ...) b)
(impl (eq num) (extern @rust tenon_std::int::i64::eq @pure (== x:num y:num) num))
(foreign @clone @rust crate::toy::Sym sym obj)
```

- `PATH` is `NAME::NAME...`, starting with a crate name; a path starting with `crate::` names the crate that registers it.
- Each std source that declares an `extern` or a `foreign` writes `(rust tenon_std::MODULE)` (`f64` writes `(rust tenon_std::float)`), and the functions are in the crate `tenon_std` (section 1.2).

<details>
<summary>Details</summary>

**The path**

- For how it relates to the crate the generated code is in, see [How a host registers](host.md#host-calls) section 10.6.
- The form of `PATH`:
  - the toy host is compiled into several test crates and writes `(rust crate::toy)`;
  - it may carry type parameters: `tenon_std::List<$a>`, where `$NAME` stands for the Rust type of the parameter `NAME`. Only marked words are replaced: an unmarked word is Rust text, so a lifetime `'a` or a Rust name `str` stays as written even where a parameter has that name (`m::Ref<'a, $a>`). A `$NAME` that names no type parameter of the item is an error when the library is installed (`cell: $b in its Rust path names no type parameter of cell`; an `extern`'s path, and the `@rust TYPE` of its parameters, have none);
  - an `extern`'s path may carry Rust generic arguments: `plain_lib::f::<&str>` (no parentheses inside `::<...>`, and no whitespace but one after `dyn`);
  - a type argument may be a trait object `dyn PATH`: `Box<dyn plain_lib::dyns::Figure>`, `tenon_lang::rt::debug::<dyn plain_lib::dyns::Figure>`;
  - a path is one word: `NAME::NAME...` (together with `::<...>`) is read as one token, and the type parameters are read separately.

**Who reads paths**

- Paths are read only by the registry (`Registry::rust_path`, the IR's `HostFn::path`), and `install` checks them ([How a host registers](host.md) section 5).
  - When a program reads the registered sources it skips the `extern`, `foreign` and `(rust ...)` items; only the registry reads these.
  - It reads the `extern` methods of an `impl` without their `@rust`, and `:browse` writes no `@rust` of an `extern` or `foreign`.

**Errors**

- `a Rust path is written with ::, not .: host.f`: a path written `MODULE.NAME`
- `a source has one (rust MODULE)`: a source with two such items
- `@rust is written once`: an item with two `@rust`
- `Rust paths are only declared by the sources the language and the host register`: `(rust ...)` in a program

</details>

<a id="crates"></a>
#### Rust packages

The item `(crate "NAME" ["VERSION"] ATTRIBUTE ...)` in a source names the package its Rust code is in; `tenonc build` writes it into the generated crate's `Cargo.toml` ([How a host registers](host.md#tenonc-build) section 10.1).

- `NAME` is the Cargo package name: a string, `-` written as is, only letters, digits, `-` and `_`.
- `VERSION` is a Cargo version requirement, written in as is.
- The version and the attributes come in any order. A source may write several such items.

| Where the package is | Written |
|---|---|
| on crates.io | by its version alone: `(crate "regex" "1")` |
| in a directory | `@path "DIR"`, relative to the directory of the file the source is in (`Library::source_file`); written as is for other registered sources |
| in a git repository | `@git "URL"`, at the commit one of `@branch "NAME"`, `@tag "NAME"` and `@rev "COMMIT"` chooses, else at the head of its default branch: `(crate "regex" @git "https://github.com/rust-lang/regex" @tag "1.10.0")` |

- Features: each `@feature "F"` turns one on, and `@no_default_features` turns the default features off: `(crate "serde" "1" @feature "derive" @no_default_features)`.
- A library function may give `Result<T, E>` (`E: Display`, the library's own error type). The `extern` declares its result as `T`, and `Err(e)` is a runtime error, or as a `result`, and `Err(e)` gives `err`; `Result<(), E>` declares no result ([Using Rust libraries: tenonc](tenonc.md#errors) section 3.2).

<details>
<summary>Details</summary>

**The item**

- `@path` and `@git` may also carry a version, which Cargo checks against the package's.
- The registry reads these items (`Registry::crates`), and a program skips them when it reads the registered sources.
- A file with `(crate ...)` or `(rust ...)` is a **library source** ([Names and modules](modules.md#import) section 3).

**Library errors at run time**

- The message of `Err(e)` is the `extern`'s full name plus `e`'s `Display`: `plain.parse: invalid digit found in string`.
- The error of a host function giving `Result<T, tenon_lang::Error>` is kept as is ([How a host registers](host.md#host-calls) section 10.6).

**Errors**

- `crate "regex" is written twice`: the same package name twice
- `(crate "regex" ...) needs a version, @path or @git`
- `@path and @git are two places for the package; write one`
- `@branch, @tag and @rev choose a commit of @git, which is not written`
- `a git repository takes one of @branch, @tag and @rev`: two of them
- `@git is written twice` (for a feature: `feature "derive" is written twice`): an attribute written twice
- `(crate "regex" ...) has one version`: two versions
- `Rust packages are only declared by the sources the language and the host register`: `(crate ...)` in a program

</details>

#### Signatures

A signature writes the parameters with their types, the return type last, and the constraints in `where`.

- **Types** (how they are written: [Lexical structure and syntax](syntax.md#types) section 4):

| Type | Note |
|---|---|
| foreign types | std's `num` and `text`, and those a host registers (section 1.1); one with type parameters is written `(table a b)` |
| lists `[X]` | the foreign type `(array X)` of module `std.list`, declared with `@written "[_]"` |
| `X?` | `X` or none: the result of `list.index`, the `r` of `same`. It is the type definition `(opt X)` of module `std.opt` with `@written "_?"`; the notations of registered sources are read before the `extern` declarations, so a declaration may write `[X]` and `X?` |
| tuples | `(A, B, ...)` |
| function types | `A->B` |

- **Type variables** (any name without a module that names no visible type, of any spelling: `a`, `elem`; each declaration with its own set, [Lexical structure and syntax](syntax.md#types) section 4) write polymorphic signatures: `(extern (filter c:a->num l:[a]) [a])`, `(extern (union p:[a]->[b]... l:[a]) [b])`. Each call site gives them new inference variables, settled by the parameters.
- **Constraints (`where`)** name the trait impls the type variables need ([Traits and impls](traits.md#impl) sections 2, 3 and 7): `(extern @pure (distinct l:[a]) [a] where a: eq)`.
- **Parameters** are of two kinds ([Function definitions](functions.md#params) section 2):

| Kind | Types | Evaluated |
|---|---|---|
| **value parameters** | any type that is not a function type: `num`, `text`, foreign types, lists, `X?`, tuples, type variables | once at the call, before the function runs (the index of `index`, the `msg` of `assert`); the argument is any one item that gives a value of this type |
| **function parameters** | `p:[a]->[b]`, `c:a->num`, `f:a->b` | not evaluated: passed in as written and run inside the function |

- `TYPE...` is written only on function parameters (any function type, whatever the result) and on the last parameter of a function with no result; it takes any number of arguments.
- When a call leaves out its last parameter, the previous step's output fills it in; it may also be written ([Function definitions](functions.md#calls-closures) section 3).
- A declaration without a return type (`(extern (print x:a...) where a: show)`, `(extern (assert c:num msg:text))`) has no return value; as a step it passes on the value it got unchanged. A declaration with no parameters (`(extern (empty) [a])`) is a value; each evaluation calls its code.

<details>
<summary>Examples</summary>

```tenon
l |> print                                     # writes [1, 2], gives [1, 2]: l fills x:a...
l |> (first)                                   # []: no branches
l |> (first (filter (id > 5)))                 # [1, 2]: no branch gives a different list
```

</details>

<details>
<summary>Details</summary>

**Constraints**

- An `impl` `extern` method may carry them too: `(extern @pure (== x:[a] y:[a]) num where a: eq)`.
- Traits are declared by registered sources (std's `eq`, `ord`, `plus`, `arith`, `show`); these sources' traits are read before the `extern` declarations.
- Write a trait name of this module or of a module the source imports, or a full name.
- A call passes impls according to the constraints. The Rust implementation takes the dictionaries of these impls as generic type parameters: one `&E` for each, in the order the signature writes the constraints; a trait's `@rust` gives the Rust trait `E` must implement ([How a host registers](host.md#dictionaries) section 3).

**`TYPE...`**

- A type variable used only by a last `TYPE...` parameter, and by no other parameter or the result (the `a` in `(print x:a...) where a: show`), is at each argument that argument's type. Its constraint is required once for each argument: `(print 1 "a")` requires `show num` and `show text`.
  - Only a function with no result can be written this way. Its implementation reads its arguments by how they are written (`print`), and they are all evaluated in written order before any of them is used.
- When the last parameter is `TYPE...`, writing no argument at all counts as not writing the last parameter, and the previous step's output fills in one value ([Evaluation](evaluation.md#partial) section 8).
- Another `TYPE...` may have no arguments at all and gives the natural empty case: with a previous step's output, `xs |> (union)` and `xs |> (first)` have no branches and give an empty list. At the start of the program `(union)` and `(first)` are function values; the element type of `xs |> (union)` must be fixed by another use ([Evaluation](evaluation.md#partial) section 8).
- No other parameter may be left out.

**Parameters**

- For a function type with one parameter and a non-function result, the step written there is a function value; a call in it that does not write its last parameter reads the value this function is given ([Evaluation](evaluation.md#model) sections 0 and 5).
- Ones that give a number (the `c:a->num` of `filter`, `any`, `all` and `if`) are read as a step just like ones that give a list; an operator expression is also a step.
- A parameter at any position may be of any type (the `r:a?` of `same` is not the last).
- Every builtin function works the same way:
  - the language evaluates value parameters at the call, before the implementation runs, in written order; an argument that is a global variable is read directly as its value;
  - the implementation gets these values (by parameter position) and the arguments of function parameters (closures: what was written and the run it is in), and does not look at how value parameters were written.
- The `x:a...` of `print` is read by `print` by how it is written: it first evaluates all arguments in written order, then writes them out one by one, and takes no function values ([Function definitions](functions.md#function-values) section 8).

**The last parameter and the result**

- How a value is handed to the last parameter is chosen by the junction definitions of the program or a library, by the declared type ([Evaluation](evaluation.md#choosing) section 3.2). So an implementation only sees values of the type it declares. Under that set of junctions:
  - `(extern @pure (index i:num l:[a]) a?)` takes the whole list in `l |> (index 0)` and gives 1;
  - `(extern @pure (one x:a) [a])` takes 3 in `3 |> one` and gives `[3]`.
- A declaration without a return type:
  - It is like a `def` with no body ([Function definitions](functions.md#def) section 1): nothing follows the head, where an `extern` writes the result type and a `def` writes the body.
  - Its last parameter is like other functions': when not written, the previous step's output fills it in. `1 |> print` writes `1`, and `"no" |> (assert 0)` ends the run with the error `no`. `1 |> (assert 1)` is a check error: `assert takes msg:text; here it gets a num: (assert c:num msg:text)`.
- The host's code of a declaration with no parameters is not run at check time.

**Errors**

- `NAME: unknown trait eqq`: an unknown trait in `where`
- `NAME: a in where is no type variable of its signature`: `where` names a name the signature does not write as a type variable
- `only function parameters take ...`: `TYPE...` elsewhere

</details>

#### Attributes

The attributes of an `extern` are `@pure`, `@at`, `@prefix` (Operators, below) and `@rust PATH` (above); a parameter may carry `@tail`, `@closure`, `@mut`, `@rust RTYPE`, `@nonzero`, `@signed` or `@literal` ([Lexical structure and syntax](syntax.md#literals) section 8).

- **`@pure`**: the same arguments and variable values give the same value, and the function does nothing else (no printing, no reading the clock, no changing state). A host's library writes `@pure` on its own functions with the same meaning.
- **`@at`**: an error the function gives is at the call, in a program compiled to Rust too: the place of each call is written into the compiled program, which gives other failures of library functions with no place ([Checks and warnings](errors.md#runtime) section 2). A run in process gives every failure its call's place, so there `@at` changes nothing. `(extern @at (assert c:num msg:text))`. The `extern` of an impl's method does not take it.
- **`@tail`** on a parameter: the builtin function's result is the value from calling this function parameter: `(extern (if c:a->num @tail p:a->b @tail q:a->b x:a) b)`. When the call is in tail position, the argument of the chosen parameter is also in tail position, and a call there to its own `def` does not add a level ([Function definitions](functions.md#redefinition-recursion) section 6).
- **`@closure`** on a function parameter: the Rust function takes a Rust closure (`impl Fn`), which compiled code and `tenonc tenon` pass it in place of a `Step` ([Using Rust libraries: tenonc](tenonc.md#params) section 3.1).
- **`@mut`** on value parameters, any number of them: the Rust function takes `&mut` of a Rust value made of each argument, and the call gives those values after the call, in parameter order: as the whole result `(T1, ..., Tn)` where the declared result is that (the Rust function gives `()`; `T` alone for one parameter), else after the Rust function's own result `R` in `(R, T1, ..., Tn)`. The argument itself does not change ([Using Rust libraries: tenonc](tenonc.md#params) section 3.1).
- **`@rust RTYPE`** on a value parameter: the Rust type the argument is converted to, for a Rust function whose parameter type rustc cannot infer (`impl Trait`, a type parameter): `(extern @rust lib::chars (chars @rust &str s:text) num)`. `RTYPE` is a Rust path with its type arguments, `&RTYPE`, `[RTYPE]` or `dyn PATH`; with `@mut` it is the type inside `&mut` ([Using Rust libraries: tenonc](tenonc.md#params) section 3.1).
- **`@nonzero`** on a value parameter: a call that writes the literal 0 as that argument is an error of the check, of any number type and however the 0 is written (`0`, `0x0`, `0.0`, `(0)`): `(extern (every @nonzero n:num g:[sym]) [sym])` refuses `(every 0 g)`. A 0 that is no literal there (a variable, a call, the value before the call) is passed as any other number.
- **`@signed`** on the operand of a prefix operator: a decimal integer literal of the parameter's type right after the operator is one literal with a `-` before its digits, and the operator is not called ([Lexical structure and syntax](syntax.md#literals) section 8).

<details>
<summary>Details</summary>

**`@pure`**

- In std these have it: `num`'s `inf nan !`, the number conversion functions, the literal conversion functions and the methods of `eq`, `ord`, `plus`, `arith`, `bitwise` and `number`; the `show` methods in `io`; `list`'s `filter any all empty length index distinct map flat_map filter_map one concat push`; `pipe`'s `id union same`; all of `f64`, `text` and `dict`.
- `first`, `if`, `print` and `assert` do not.

**`@at`**

- In std only `assert` has it.
- The check infers from it whether an expression is pure ([Evaluation](evaluation.md#model) section 0):
  - literals, variable reads, tuples, operators, and calls of `@pure` builtin functions and of `def`s whose body is pure are pure, when their arguments are all pure too;
  - assignments and applications of function values do not count;
  - except the names bound by the branches of `case` and by each expansion of an `@inline` function body: each has its own names, read only within this expression (`(else 0 (index 0 l))` is pure).

**Errors**

- `unknown attribute @kept; known: @at @pure @prefix @rust`
- `show: the extern of a method takes the attributes @prefix, @pure and @rust; found @at`: an attribute of an impl's `extern` other than those

**`@tail`**

- The implementation only says which parameter to call and what value to give it (a typed host function giving `Tail`, [How a host registers](host.md) section 3); the code that calls the builtin function calls it.
- It may only be written on a function parameter whose result type is the builtin function's result type.
- The parameters of trait methods take no attributes.
- In std, only the `p` and `q` of `if` have it.

**Errors**

- `f: @tail n: only a function parameter is @tail, and n is a value`
- `f: @tail p: a @tail parameter gives what the function gives, and p gives another type`
- `f: unknown attribute @tails of a parameter; known: @tail @closure @mut @rust @literal @signed @nonzero`

**`@closure`**

- It may only be written on a function parameter that is not `@tail` and not written `...`.
- The parameters of trait methods take no attributes.

**Errors**

- `f: @closure n: only a function parameter is @closure, and n is a value`
- `f: @closure p: a parameter is @tail or @closure, not both`
- `f: @closure p: a parameter written ... is not @closure, since its closures have no one Rust type`

**`@mut`**

- A value parameter not written `...`, of a function without `@tail` parameters; several parameters of a function may be `@mut`.
- The declared result decides what the Rust function gives, so each declaration has one reading: the tuple of the parameters' types `(T1, ..., Tn)` (the type `T` for one) means `()`; a tuple `(R, T1, ..., Tn)` means `R`. Any other result is an error.
- The parameters of trait methods take no attributes.

**Errors**

- `f: @mut p: only a value parameter is @mut, and p is a function`
- `f: @mut n: a parameter written ... is not @mut`
- `f: @mut n: a function with a @tail parameter gives what that parameter's call gives, so it has no @mut one`
- `f: @mut n: the function gives n after the call, num, or its own result with it, (R, num)`
- `f: @mut n, m: the function gives n and m after the call, (num, text), or its own result with them, (R, num, text)`

**`@rust RTYPE`**

- Only on a value parameter not written `...` and not `@literal`, of a function without `@tail` parameters, in a library declared by its source alone: a host function written for the language takes the language's values, so `install` rejects `@rust` on a parameter of an item whose code is not registered by `Library::glue` ([How a host registers](host.md) section 2.2).
- Written once per parameter; `&mut` is not written in `RTYPE` (`@mut` is).
- The parameters of trait methods take no attributes, and those of an impl's `extern`s only `@nonzero` and `@signed`.

**`@nonzero`, `@signed`**

- On the method of an impl they hold for calls of the method with that impl: std writes `(/ x:num @nonzero divisor:num)` in `(impl (arith num) ...)` and not in `(impl (arith f64) ...)`, so `x / 0` is an error and `x / 0.0` is not. The trait must write its type variable as the parameter's type (`y:a`): the type of the literal written there tells the impl.
- A parameter has one of `@literal`, `@nonzero` and `@signed`.

**Errors**

- `f: @rust p: only a value parameter is @rust, and p is a function`
- `f: @rust n: a parameter written ... is not @rust`
- `f: @rust x: a function with a @tail parameter is a host function written for the language, so it has no @rust parameter`
- `f: @rust s: a @literal parameter is not @rust`
- `f: @rust is written once on a parameter`
- `(every 0 g): every takes no literal 0 as its n`
- `f: @nonzero p: only a value parameter is @nonzero, and p is a function`
- `f: @signed a: only the operand of a prefix operator, of a foreign type, is @signed`
- `f: @nonzero @signed x: a parameter has one of them`
- `show: @tail: the parameters of a method take no attributes but @signed and @nonzero`
- `cut: @nonzero n: trait cut writes num for this parameter, and a literal tells the implementation only where it writes a`
- `&mut is not written in a Rust type: write @mut before the parameter, and @rust the type it borrows`
- `(extern (M.plain @rust u64 x:a) a): @rust x: its code is a host function written for the language, which takes the language's values; @rust is for a library declared by its source alone` (at `install`)

</details>

#### Operators

A function whose name is an operator name is written only infix or prefix, as in [Expressions](expressions.md#operators) section 1.

- `!` and prefix `-` are written in front (`@prefix`).
- It cannot be called by name: `(+ 1 2)` is an error. It is looked up by name like other functions.
- The ones in std are all in module `std.num` (section 5), and their precedence and associativity are given by `num`'s declaration items.
- An `extern` or trait method with an operator name is an operator by its source's `(infix ...)` declaration of it, or `(prefix ...)` with `@prefix`, written before it; without one it is an error, reported by `install` ([Lexical structure and syntax](syntax.md#fixity) section 7).
- It has no last parameter, since a call writes all operands: exactly two for infix, exactly one for prefix.
- Each operand of an `extern` operator is a value parameter written once, and the `extern` writes `@rust PATH`.

<details>
<summary>Details</summary>

**`@inline` operators**

- An operator defined `@inline` may have function parameters, which read the value of the step it is in ([Evaluation](evaluation.md#operator-reading) section 5).
  - `&&` and `||` are definitions on top of `if`; the later operand is a function parameter, evaluated only in the branch `if` chooses.
  - So from left to right, once the result is settled (`&&` meets 0, `||` meets non-0) the rest is not evaluated. This short-circuit comes from `if`; the core has no short-circuit rule.

**At run time**

- An operator call is an ordinary builtin function call:
  - `!` calls its `extern`;
  - `&&` and `||` expand into calls of `if`;
  - `== < <= + - * / % & | ^ << >>` and the prefixes `-` and `~` call the impl the check settled for the method; when the dictionary is known and the impl is an `extern` that takes no dictionary, it is called directly, not through the dictionary.
- Their code is typed host functions (section 1.2); for how the process runs them on words, see [How a host registers](host.md) section 3.

**Errors**

- `+: an operator declared extern takes values, each written once`
- `+: no (infix ...) of module m declares + before it; a function with an operator name needs one`

</details>

#### Matching implementations to declarations

- Implementations are matched to declarations by full name, through the same registry; `install` checks that every declaration has an implementation and every implementation has a declaration.
- Impls of `eq` and `show` are not structural by default; the source marks the structural ones with `@structural` on the `impl` item ([Traits and impls](traits.md) sections 2 and 7).

<details>
<summary>Details</summary>

- std's are registered by the library `std` of the crate `tenon-std` (`list.index`, `num.if`, `num.(ord num).<`, ...), which also gives whether a condition is 0, and the names of `num` and `text`. A host's are registered by the host's library ([How a host registers](host.md)).
- The core reads code only through the registry and does not use the names `num` and `text`.
- std marks `(eq num)`, `(eq f64)`, the other `eq`s of the ten number types, `(eq text)`, `(eq [a])`, `(eq a?)`, `(eq (dict k v))`, `(show num)` and `(show text)` `@structural`.
- A literal is written out by the `show` impl of its type; the core finds this impl through the trait, not by name.
- The positions of a tuple are read by destructuring binding, not through builtin functions ([Tuples](tuples.md#reading) section 2).

</details>

#### Parsing and running a call

**Parsing** reads parameters by the signature.

- A value parameter is one item, read like the right side of an assignment: a number, string, name, tuple, or a call or pipeline in parentheses. An operator expression is also one item: `l |> (filter inc > 2)` is `l |> (filter (inc > 2))`, giving `[2]`.
- A function parameter `p:A->B...` is zero or more steps.
- Each other function parameter is one item; a pipeline containing `|>` is written in parentheses ([Lexical structure and syntax](syntax.md#precedence) section 5).
- Checks of position, parameter count and types all follow the signature ([Checks and warnings](errors.md)), and an error comes with the signature.

<details>
<summary>Details</summary>

**After parsing**, each builtin function call (including functions with function parameters such as `if`, numeric functions and operators) is one application of "function + arguments"; a `def` call is the same kind of application, applying that `def`.

- The junction settled at check time (`ast::Joint`: the chosen `@junction` and the call of `@convert`, `ast::RoleCall`) is lowered together with the call into IR (`tenon_lang::ir`). At run time, values are handed to missing parameters by it.
- The executor in the process calls the implementation through a dispatch table in Rust (`builtins::BUILTINS` of `tenon-lang`, one entry per declaration).
- Code compiled to Rust calls the Rust function that implements it directly by the declared Rust path ([How a host registers](host.md#rust) section 10).
- Both paths read the same IR, and one step gives one value, numbers and text alike.

**The shape of an implementation** is `NativeFn` ([How a host registers](host.md)).

- It gets the call (`Call`: the arguments of function parameters and the evaluated values of value parameters) and a value of the declared last parameter's type (`Value::Nothing` when there is no last parameter).
- It gives a value of the declared result type.
- A builtin function with no function parameters is written as an ordinary Rust function, and `NativeFn::of` puts it into this shape. Operator implementations are such functions too; compiled code calls the functions of `tenon_std::num` by the declared path.

**The parse result** (`ast::Pipe` of `tenon-lang`) has only these kinds of nodes:

- application (a builtin function or `def`): a written last parameter follows the other parameters, `(index 0 l)`; when the parameters are not all filled it is a function value;
- literals (numbers, names, strings);
- variable reads: global variables by index, local variables by name with a note of whether it is a value variable or a function variable, parameters by position;
- pipeline literals: a sequence, giving the value the last step gives, whatever its type, `l |> ((filter (id > 1)) |> distinct)`; the earlier steps run to the end as a scope in the current run, then the last step is evaluated on their result;
- one kind of binding `x = e`: global variables and local value variables and function variables all use it; the type of a value variable is settled by the check ([Variables and scope](variables.md#locals) sections 5 and 6);
- functions written alone as values (`Pipe::FnValue`, [Function definitions](functions.md#function-values) section 8).

</details>

<a id="foreign-declarations"></a>
### 1.1 Declaring foreign types

Foreign types are declared by `(foreign ...)` items in registered sources; the comment line just before the item is its description.

```text
(foreign [@ATTR] [@rust PATH] NAME CARRIER)       # without parameters: (foreign @rust i64 num word)
(foreign [@rust PATH] (NAME PARAM ...) CARRIER)   # with type parameters: (foreign @written "[_]" @clone @rust tenon_std::List<$a> (array a) obj)
```

- The parameters are distinct names without a module, of any spelling; their count is the number of parameters to give when writing the type ([Values, types and pipelines](pipeline.md#foreign) section 4).
- The type belongs to the module of its source. Another source's declarations see it by its name only where that source imports the module ([Names and modules](modules.md#import) section 3), else by its full name (`toy.tally`); a name they do not see is a type variable there.
- **Carriers**: `CARRIER` says how the core stores and passes this type's values, without knowing what the values mean.

| Carrier | Holds | In the process |
|---|---|---|
| `word` | one machine word | `Value::Word` |
| `float` | one IEEE 754 double-precision float (Rust's `f64` when compiled) | `Value::Float` |
| `str` | text | `Value::Str` |
| `obj` | an opaque object of a library | `Value::Obj` |

- The core keeps no sequences of values: a type that holds values of its parameters is an `obj` type, and its library holds them in its own Rust type (std's lists in `tenon_std::List`).
- `@written "PATTERN"` gives the type a notation ([Lexical structure and syntax](syntax.md#types) section 4): std's `@written "[_]"` makes `[X]` the type given the parameter `X`.
- `@clone` is only for types with carrier `obj`. It says that code compiled to Rust stores its Rust type directly and copies it by `Clone` (types for which the host itself implements `Foreign + Clone`: the toy host's `sym`).
- Foreign values are compared and written out only through traits ([Traits and impls](traits.md#builtin-traits) section 7): the source that registers the type writes `extern` impls of `eq` and `show` for it.

<details>
<summary>Details</summary>

**Name and parameters**

- The name may not repeat that of another foreign type of its module. Types of one name in two modules are two types, written by their full names where both are visible.
- Declarations may use the parameters to write the types of other declarations: `(extern @pure (get k:a t:(table a b)) b? where a: eq)`.

**Attributes**

- `@written "PATTERN"`:
  - Its holes are the type's parameters, one each; the carrier is any (std's is `obj`). No other type has the same notation.
  - The types of literals are not marked by attributes of foreign types but given by `(literal ...)` items ([Lexical structure and syntax](syntax.md#literals) section 8).
- `@clone`:
  - Without it, compiled code stores the value in an `Rc`, and the Rust type need not implement `Clone` or `Foreign` (library types, `regex::Regex`). A function taking `&T` borrows, and one taking `T` can only get it at the program's last use of the value ([Using Rust libraries: tenonc](tenonc.md#library-types) section 4).
  - In the process, an `obj` value is always `Value::Obj`.

**Equality and printing**

- Values of a foreign type without impls cannot be compared or written out.
- When the Rust type implements `PartialEq`, `Display` or `Debug`, the impls may point at the rt generic functions `tenon_lang::rt::eq`, `display` and `debug`, and the library writes no code ([Using Rust libraries: tenonc](tenonc.md#traits) section 5).
- For how a host's Rust types are registered, see [How a host registers](host.md) sections 2.1 and 7.
- For a type with type parameters, the values its library stores in process are language values (`Value`), and the core does not distinguish them by parameter; type parameters exist only in the check. A host function may still take its own element types: std converts a list to the `List<T>` a function takes (`Rep`, [How a host registers](host.md) section 7).

**std's foreign types**

- `num`'s `(foreign @rust i64 num word)`, `(foreign @rust f64 f64 float)`, `(foreign @rust u8 u8 word)` and the other six integer types, and `(foreign @rust f32 f32 float)`.
- `io`'s `(foreign @rust std::sync::Arc<str> text str)`.
- `list`'s `(foreign @written "[_]" @clone @rust tenon_std::List<$a> (array a) obj)`.
- `dict`'s `(foreign @clone @rust tenon_std::Dict<$k, $v> (dict k v) obj)`, a map, an `obj` as a list is (section 9).
- The values of numbers, floats and text are exactly the values of their three carriers; a list is an `obj` holding std's `List<Value>`, which std reads and makes alone (`List::of_value`), and std's `Foreign::same` compares element by element.
- std writes no junction for lists: that of `std.flow` ([below](#flow)) hands a list over whole. How its elements are handed to the next step is given by the `@junction` and `@convert` definitions of the program or a library ([Evaluation](evaluation.md#choosing) section 3.2).
- `:browse` writes a module's `(foreign ...)` items first, without the Rust-side `@rust` and `@clone`.

**Errors** (all reported when reading the registered sources)

- `type num is declared twice`
- `w: unknown carrier words; carriers: word float str obj`
- `@written "[_]" is declared on array and on vec: one type has it`
- `w: @written "[_]": it has 1 holes _ for 2 type parameters, one hole each` (the other notation errors: [Lexical structure and syntax](syntax.md#types) section 4)
- `f: unknown attribute @floats; known: @written @clone @rust`
- `int: @clone is for a type carried as obj; found word`

</details>

<a id="rt"></a>
### 1.2 std's Rust functions

The Rust functions and Rust traits declared by std's sources are in the crate `tenon_std`, one module per std module.

- The modules are `tenon_std::num`, `io`, `list`, `opt`, `pipe`, `text` and `dict`; `f64`'s is `tenon_std::float`, where the operators and `show` impls of `f64` and `f32` are too. Those of the integer types are in `tenon_std::int`, `num`'s in `int::i64`.
- The crate root also holds the Rust types of lists and maps, `tenon_std::List` and `tenon_std::Dict`, and std's registration `tenon_std::library()`.
- Like a host, std's Rust uses only `tenon-lang`'s public names, and of `tenon_lang::rt` (the runtime of code compiled to Rust) only the `pub` items (the start of [How a host registers](host.md)).
- They are all typed host functions ([How a host registers](host.md) section 3); when a declaration is polymorphic they are generic, and function parameters and constraint dictionaries are generic type parameters too.

<details>
<summary>Details</summary>

**Typed host functions**

- Generic parameters:
  - function parameters: `&S` (`S: Step<A, B>`), `&C` (`C: Cond<A>`), `&[S]`; for example `tenon_std::list::map<A, B, S: Step<A, B>>(cx: &Cx, f: &S, l: List<A>)`;
  - dictionaries: `tenon_std::list::distinct<A, E: Eq<A>>(cx: &Cx, eq: &E, l: List<A>)`, and for `(impl (eq [a]) ...)`, `tenon_std::num::eq_list<A, E: Eq<A>>(cx, eq, x: &List<A>, y: &List<A>)`.
- `print` takes `&[&dyn Apply<Arc<str>>]`; `assert` is `assert(c: i64, msg: &str)` (`msg` is text; when not written, the previous step's output fills it in).
- Code compiled to Rust calls them with its own types and the generated dictionary types, like host functions.
- In the process they are instantiated on `Value`, `RunDict`, `RunStep` and `RunCond` and registered by `Library::typed`: `tenon_std::pipe::id::<Value>`, `tenon_std::list::distinct::<Value, RunDict>`, `tenon_std::list::map::<Value, Value, RunStep<Value, Value>>`.

**Traits**

- The Rust traits of the traits are `tenon_std::num::Eq`, `Ord`, `Plus`, `Arith`, `Bitwise`, `Zero`, `Power`, `Number` and `tenon_std::io::Show`; std implements them for `RunDict` with `run_dict!`.
- A function given a function of several parameters takes a `Step` or `Cond` on the tuple of them: `tenon_std::list::fold<A, B, S: Step<(B, A), B>>`.
- Structural impls are marked `@structural` in the source (`num.tn`, `io.tn`); std's Rust does not mark them again.

**Operators**

- The impls of `num`'s `== < <= + - * / %` and prefix `-` are `eq`, `lt`, `le`, `add`, `sub`, `mul`, `div`, `rem` and `neg` of `tenon_std::int::i64`: ordinary functions on `i64`, with wrapping arithmetic.
- Those of `& | ^ << >>` and prefix `~` are `and`, `or`, `xor`, `shl`, `shr` and `not` there.
- `+` of texts is `tenon_std::num::concat_text`, and `+` of lists is `tenon_std::list::concat`, the same function as `list.concat`.
- `!` is `tenon_std::num::not`.
- `&&` and `||` are `@inline` definitions on `if` (`tenon_std::pipe::if_then`) and have no Rust function of their own.

</details>

<a id="opt"></a>
## 2. Module std.opt

Values that may be absent: `X?` is how `(opt X)` is written, and it is printed that way too ([Values, types and pipelines](pipeline.md#opt) section 3).

```text
(type @written "_?" @rust Option @default else (opt a) <none | some: a>)
@inline (opt.else d:a x:a?) a
(extern @pure (opt.then f:a->b? x:a?) b?)
(extern @pure (opt.is_some x:a?) num)
```

- `(opt a)`: a value of `a` (`some v`) or none; `case` takes it apart.
- `(else d x)`: when `x` has a value it gives it, and when none it gives `d`; see [Expressions](expressions.md#numeric-functions) section 3.
- `(then f x)`: what `f` gives on the value of `x`, itself an `X?`; none where `x` is none, without calling `f`. So steps that may each give none follow one another: `(then f (then g x))`.
- `(is_some x)`: 1 when `x` has a value, else 0.
- `opt` has no `map`; `then` with an `f` that gives `(opt.some ...)` maps a value (details below).

```tenon
(else 0 (list.index 5 l))      # 0
l |> (index 1) |> (else 0)       # 2
(is_some (list.index 5 l))     # 0
(then (list.index 0) (list.index 1 [l, l]))   # 1
```

<details>
<summary>Details</summary>

- The tags `none` and `some` are the constructors of `(opt a)` ([Sum types, case and type definitions](sums.md#tags) section 3).
- `@written "_?"` lets `X?` write it; `@rust Option` makes its values Rust's `Option` in compiled code and host functions ([Sum types, case and type definitions](sums.md#type-definitions) section 2).
- `@default else` makes giving an `X?` where an `X` is needed report an error that suggests writing `else` ([Sum types, case and type definitions](sums.md#default) section 7).
- `else` is the `@inline` definition `(def @inline (else d x) (case (some v) v none d x))`, used as `(else d:a x:a?) a`.
- `then` and `is_some` are `tenon_std::opt::then` and `is_some`; the source imports `num` for the type `num`.
- `opt` has no `map`: `list.map` is opened too, so every `map` whose list type nothing in its `def` tells would ask for a type ([Evaluation](evaluation.md#by-types) section 3.7). `(then f x)` with an `f` that gives `(opt.some ...)` maps.

</details>

<a id="list"></a>
## 3. Module std.list

Lists: an ordered sequence of values of one type, first one first, no dedup ([Values, types and pipelines](pipeline.md#lists) section 2). `[a]` is how `(array a)` is written, and it is printed that way too.

```text
(foreign @written "[_]" (array a) obj)
(literal "[_]" list.empty list.push)
(extern @pure (list.filter c:a->num l:[a]) [a])
(extern @pure (list.any c:a->num l:[a]) num)
(extern @pure (list.all c:a->num l:[a]) num)
(extern @pure (list.empty) [a])
(extern @pure (list.length l:[a]) num)
(extern @pure (list.index i:num l:[a]) a?)
(extern @pure (list.distinct l:[a]) [a] where a: eq)
(extern @pure (list.map f:a->b l:[a]) [b])
(extern @pure (list.flat_map f:a->[b] l:[a]) [b])
(extern @pure (list.filter_map f:a->b? l:[a]) [b])
(extern @pure (list.one x:a) [a])
(extern @pure (list.concat x:[a] y:[a]) [a])
(extern @pure (list.push x:a l:[a]) [a])
(impl (plus [a]) (extern @pure (+ x:[a] y:[a]) [a]))
(impl (zero [a]) (extern @pure (zero) [a]))
(extern @pure (list.fold f:(b, a)->b init:b l:[a]) b)
(extern @pure (list.reverse l:[a]) [a])
(extern @pure (list.take n:num l:[a]) [a])
(extern @pure (list.drop n:num l:[a]) [a])
(extern @pure (list.slice from:num to:num l:[a]) [a])
(extern @pure (list.enumerate l:[a]) [(num, a)])
(extern @pure (list.range from:num to:num) [num])
(extern @pure (list.zip x:[a] y:[b]) [(a, b)])
(extern @pure (list.find c:a->num l:[a]) a?)
(extern @pure (list.last l:[a]) a?)
(extern @pure (list.contains x:a l:[a]) num where a: eq)
(extern @pure (list.starts_with part:[a] l:[a]) num where a: eq)
(extern @pure (list.ends_with part:[a] l:[a]) num where a: eq)
(extern @pure (list.count c:a->num l:[a]) num)
(extern @pure (list.sum l:[a]) a where a: plus + zero)
(extern @pure (list.min l:[a]) a? where a: ord)
(extern @pure (list.max l:[a]) a? where a: ord)
(extern @pure (list.sort l:[a]) [a] where a: ord)
(extern @pure (list.sort_by key:a->b l:[a]) [a] where b: ord)
(extern @pure (list.group_by key:a->b l:[a]) [(b, [a])] where b: ord)
```

| Function | Meaning | Empty list, order |
|---|---|---|
| `(filter C)` | Evaluates `C` on each element alone and keeps only those where it holds | Keeps the original order; an empty list gives an empty list |
| `(any C)`, `(all C)` | Some element alone satisfies `C`; the list is not empty and every element alone satisfies it ([Expressions](expressions.md#numeric-functions) section 3) | Both give 0 on an empty list; `(any 1)` means "the list is not empty" |
| `empty` | The empty list, a value, also written `[]`; its type `[a]` is settled by where it is used | — |
| `length` | The number of elements | 0 for an empty list |
| `(index I R)` | The `I`th (from 0) element of `R`, giving `a?` ([Expressions](expressions.md#numeric-functions) section 3) | none when `I` is out of range, as a negative one is |
| `distinct` | Removes repeated elements, keeping the first occurrence of each (equality by the `eq` of the element type, [Values, types and pipelines](pipeline.md#equality-printing) section 5). No other function in the language dedups | Keeps the order of first occurrence |
| `(map f)` | Calls `f` on each element, results in the original order; when `f` gives a list, that list is one element of the result, not joined. An ordinary function: `map` itself calls `f` on each element, not through a junction | An empty list gives an empty list |
| `(flat_map f)` | Calls `f` on each element and joins the lists it gives in the original order | An empty list gives an empty list |
| `(filter_map f)` | Calls `f` on each element and keeps the values carried by the results that have one, in the original order, dropping none | An empty list gives an empty list |
| `one` | The list holding only `x`; when `x` is a list it gives the list holding only that list | — |
| `(concat X)` | The elements of `x`, followed by the elements of `y` (`g \|> (concat X)` puts `X` first). `x + y` is the same: the impl of `plus` for lists | When one side is empty, the other side |
| `(push X)` | The elements of `l`, then `x` (`xs \|> (push 4)` puts 4 last); `[a, b, c]` is `(push c (push b (push a empty)))` | An empty list gives the list of `x` alone |
| `(fold f INIT)` | `f` on what it gave so far and each element, from the first: `(fold f i [x, y])` is `(f ((f (i, x)), y))` | `INIT` for an empty list |
| `reverse` | The elements, the last first | An empty list gives an empty list |
| `(take N)`, `(drop N)` | The first `N` elements, and those after them; a negative `N` counts as 0, one past the length as the length | `take` gives all, `drop` none, where the list is shorter |
| `(slice FROM TO)` | The elements from position `FROM` up to `TO`, that one left out, by the positions of `text.slice` (section 8): a negative one counts from the end (`-1` is the last element), one past either end stops at that end | Empty where `TO` is not after `FROM` |
| `enumerate` | The pairs of each element's position, from 0, and the element: `(enumerate ["a", "b"])` is `[(0, a), (1, b)]` | An empty list gives an empty list |
| `(range FROM TO)` | The numbers from `FROM` up to `TO`, `TO` left out: `(range 0 3)` is `[0, 1, 2]` | Empty where `TO` is not after `FROM` |
| `(zip X)` | The pairs of the elements of `x` and `y` at each position, as many as the shorter list has | Empty where either is |
| `(find C)` | The first element `C` holds for, each taken alone, giving `a?`; those after it are not asked | none where `C` holds for none |
| `last` | The last element, giving `a?` | none for an empty list |
| `(contains X)` | 1 when some element equals `x` by `==` (`eq`); so `(contains nan [nan])` is 0 | 0 for an empty list |
| `(starts_with PART)`, `(ends_with PART)` | 1 when the first, or the last, elements of the list are those of `part`, each equal by `==` in order | An empty `PART` stands at both ends of every list; one longer than the list at neither |
| `(count C)` | The number of elements `C` holds for, each taken alone | 0 for an empty list |
| `sum` | The elements added in order to the zero of their type (`zero`, section 5): `zero + x + y + ...`; numbers wrap, texts and lists are joined | The zero: `0`, `0.0`, `""`, `[]` |
| `min`, `max` | The first of the least elements, and of the greatest, by `<`, giving `a?`: an element takes the place of the one kept only where it comes before it, or after it for `max` | none for an empty list |
| `sort` | The elements ordered by `<`, stably: those of which neither comes before the other keep their order | An empty list gives an empty list |
| `(sort_by KEY)` | The elements ordered by `<` of the key that `key` gives for each, stably: elements of which neither key comes before the other keep their order | An empty list gives an empty list |
| `(group_by KEY)` | The keys that `key` gives, in order by `<`, each once, with the list of the elements of that key: two keys are the same when neither comes before the other, and an unordered key (below) is never the same as another | The elements of a key keep their order, and the key is that of the first; an empty list gives an empty list |

- `[a, b, c]` writes a list and `[]` the empty list: the item `(literal "[_]" list.empty list.push)` ([Lexical structure and syntax](syntax.md#literals) section 8).
- `C` is a condition (`a->num`, non-0 is true).
- `f` is a function parameter; the step written there reads each element ([Evaluation](evaluation.md#operator-reading) section 5).
- `map`, `flat_map` and `filter_map` are ordinary functions; the `map`, `each` and `keep_some` in the example set of junctions are written with them.
- `concat` takes `x` and appends `y` to it, copying `x` only where something else still holds it; so a list grown by `concat` at the last use of the list before it, as in a loop, costs the length of what is appended, not of the whole list.
- `sort_by` and `group_by` call `key` once for each element, in the order of the list, before they order anything. For the greatest first, sort and then `reverse`: `l |> (sort_by KEY) |> reverse`, which also reverses the elements of equal keys.
- `sort`, `sort_by` and `group_by` are a merge sort: an element of the later half goes before one of the earlier half only where `<` holds for the two in that order. So whatever the type's `<` says, even what no order says (`a < b` and `b < a` both), the result has the elements of the list, each once, and the run goes on. Each takes time in `n log n`.
- **Unordered values, such as NaN, go last.** In `sort` a value, and in `sort_by` and `group_by` a key, that is not `<=` itself is unordered: NaN of `f64` and `f32`, a tuple with NaN in it, and any value of which the type's own `<=` says so. The elements with ordered keys are sorted as if the others were not there, and the others come after all of them, in the order of the list: `(sort [3.0, nan, 1.0])` is `[1.0, 3.0, nan]`. In `group_by` each unordered key makes a group of its own: `(group_by id [nan, 2.0, nan, 1.0])` is `[(1.0, [1.0]), (2.0, [2.0]), (nan, [nan]), (nan, [nan])]`.
- `min` and `max` of two values (`num`), and `reverse`, `take`, `drop`, `slice`, `find`, `contains`, `starts_with` and `ends_with` of texts (`text`), are other functions of the same names: the types choose ([Evaluation](evaluation.md#by-types) section 3.7, below).
- A `range` longer than memory holds runs out of memory, which ends the process ([Evaluation](evaluation.md#model)), as any value too large for memory does; nothing else in these functions fails.

```tenon
l |> (filter (id > 1))                         # [2]
(print (any (id > 1) l) (all (id > 1) l))     # writes 1 0
l |> (concat [1]) |> distinct                 # [1, 2]
(print (l |> (flat_map dup)) (l |> (map dup)))  # writes [1, 1, 2, 2] [[1, 1], [2, 2]]
(list.filter_map (index 1) [l])               # [2]
(print (range 0 4) (sum [1, 2, 3]) (last l) (contains 2 l))   # writes [0, 1, 2, 3] 6 2 1
[3, 1, 2] |> sort |> reverse |> (take 2)       # [3, 2]
(print (find (id > 1) l) (slice 1 (-1) [1, 2, 3]) (enumerate l))   # writes 2 [2] [(0, 1), (1, 2)]
(print ([3, 1, 2] |> (sort_by (-id))) (sort_by (id % 2) [3, 2, 1]) (group_by (id % 2) [3, 2, 1]))   # writes [3, 2, 1] [2, 3, 1] [(0, [2]), (1, [3, 1])]
(print (min [3, 1, 2]) (min 3 1) (zip l ["a", "b"]))   # writes 1 1 [(1, a), (2, b)]
```

<details>
<summary>Details</summary>

- The Rust code is in `tenon_std::list`; `fold` takes `Step<(B, A), B>`, the tuple of the two parameters of its function (section 1.2).
- `list.min` and `list.max` take one parameter and `num.min` and `num.max` two, so `(min 3 1)` is num's. `(min [3, 1])` is the list's wherever it is written, since `num.min` would need `ord` for a list, and so is `xs |> min`, where the list fills the missing parameters. In a `def` whose parameter has no written type, `(min l)` is an error that asks for the type or the full name.

**Errors**

- `sum: (num, num) has no plus: a tuple has no impls`; `sum: box has no zero: write (impl (zero box) ...)`: a type with `+` and no `zero`
- `sort: num->num has no ord: function values have no impls`
- `sort_by: num->num has no ord: function values have no impls`: a comparison of two numbers given for `key`, which takes one element; `group_by: [num] has no ord: ...`: a key that is a list
- `min is list.min (l:[a]) a? where a: ord or num.min (x:a y:a) a where a: ord here, and the types do not tell which: write one of them, or l:TYPE`: `(def (least l) (min l))`

</details>

<a id="pipe"></a>
## 4. Module std.pipe

Pipeline combinators.

```text
(extern @pure (pipe.id x:a) a)
(extern @pure (pipe.union p:[a]->[b]... l:[a]) [b])
(extern (pipe.first p:[a]->[a]... l:[a]) [a] where a: eq)
(extern @pure (pipe.same r:a? x:a?) num where a: eq)
```

| Function | Meaning | Empty list, order |
|---|---|---|
| `id` | Gives the value it got unchanged | — |
| `(union a b ...)` | Each runs on the same value it got; the outputs are joined in branch order, no dedup | A branch giving an empty list just adds nothing; `(union)` with no branches, given a previous step's output, gives an empty list (section 1) |
| `(first a b ...)` | Runs them in turn and returns the first result that is not empty and differs from the value it got; if there is none, returns the value it got. "Differs" is by the elements' `eq` | `(first)` with no branches, given a previous step's output, gives an empty list (section 1) |
| `(same r)` | A numeric function: 1 when `r` and `x` both have values and are equal, 0 when either is none (an element is taken as `some` through `@convert some`, [Expressions](expressions.md#numeric-functions) section 3) | Comparing the first elements of two empty lists gives 0 |

- `a |> b` is not a function: it runs in order, hands the previous step's value to the next step, and is a scope.
- `... |> t` starts from the value of the variable `t` and drops the previous step's value ([Evaluation](evaluation.md#passing) section 2).
- Loops are `def`s written recursively; the language has no loop syntax. A `def` calling itself in tail position does not add a level, so the number of iterations is not limited ([Function definitions](functions.md#redefinition-recursion) section 6).

```tenon
l |> (union id (filter (id > 1)))                # [1, 2, 2]
l |> (first (filter (id > 5)) (map inc))         # [2, 3]
```

<a id="flow"></a>
### Module std.flow

`std.flow` has one definition, a junction that hands the next step the value as it is, and every program opens it:

```text
(def @export @junction (apply step x) (step x))   # (apply step:a->b x:a) b
```

- So `3 |> inc` is `(inc 3)` in a program that writes no junction. It converts nothing and does not go through the elements of a list: `[1, 2] |> inc` is an error, and `[1, 2] |> (list.map inc)` is `[2, 3]`.
- A junction that a program writes or imports goes before it where neither is more specific ([Evaluation](evaluation.md#choosing) section 3.2): with `(def @junction (map step l) (list.map step l))`, `[1, 2] |> id` goes by `map`, and `[1, 2] |> list.length` by `apply`, since only that fits.
- A file that wants no value handed over unless it says how writes `(import @qualified std.flow)` ([Names and modules](modules.md#import) section 3).
- Two modules every program opens are as near, so a host library that opens a module with an exported junction of the same types makes an error in every program that does not close one of them: it leaves its own out.

<a id="num"></a>
## 5. Module std.num

Number types, comparison and arithmetic, conditions, and conversions between numbers.

```text
(foreign num word)
(literal integer num)
(foreign f64 float)
(literal float f64)
(foreign u8 word)
(foreign u16 word)
(foreign u32 word)
(foreign u64 word)
(foreign i8 word)
(foreign i16 word)
(foreign i32 word)
(foreign f32 float)
(literal integer u8 num.u8_literal)
...
(literal integer i32 num.i32_literal)
(literal float f32 num.f32_literal)
(extern @pure (num.u8_literal @literal digits) u8)
...
(extern @pure (num.f32_literal @literal digits) f32)
(infix left 1 ||)
(infix left 2 &&)
(prefix 3 !)
(infix none 4 == != < <= > >=)
(infix left 5 + - | ^)
(infix left 6 * / % & << >>)
(prefix 7 - ~)
(extern @pure (num.inf) f64)
(extern @pure (num.nan) f64)
(extern @prefix @pure (num.! a:num) num)
(trait @equality (eq a) @pure (== x:a y:a) num)
(trait @order (ord a) @pure (< x:a y:a) num @pure (<= x:a y:a) num)
(trait (plus a) @pure (+ x:a y:a) a)
(trait (arith a) @pure (- x:a y:a) a @pure (* x:a y:a) a @pure (/ x:a y:a) a @pure (% x:a y:a) a @prefix @pure (- x:a) a)
(trait (bitwise a) @pure (& x:a y:a) a @pure (| x:a y:a) a @pure (^ x:a y:a) a @pure (<< x:a n:a) a @pure (>> x:a n:a) a @prefix @pure (~ x:a) a)
(trait (number a) @pure (bits x:a) num @pure (float_value x:a) f64 @pure (kind x:a) num)
(trait (zero a) @pure (zero) a)
(trait (power a) @pure (abs x:a) a @pure (pow x:a n:a) a)
(impl @structural (eq num) (extern @pure (== x:num y:num) num))
(impl @structural (eq f64) (extern @pure (== x:f64 y:f64) num))
(impl @structural (eq [a]) (extern @pure (== x:[a] y:[a]) num where a: eq))
(impl @structural (eq a?) (extern @pure (== x:a? y:a?) num where a: eq))
(impl (ord num) (extern @pure (< x:num y:num) num) (extern @pure (<= x:num y:num) num))
(impl (ord f64) (extern @pure (< x:f64 y:f64) num) (extern @pure (<= x:f64 y:f64) num))
(impl (plus num) (extern @pure (+ x:num y:num) num))
(impl (plus f64) (extern @pure (+ x:f64 y:f64) f64))
(impl (arith num)
  (extern @pure (- x:num y:num) num)
  (extern @pure (* x:num y:num) num)
  (extern @pure (/ x:num @nonzero divisor:num) num)
  (extern @pure (% x:num @nonzero divisor:num) num)
  (extern @prefix @pure (- @signed x:num) num))
(impl (arith f64)
  (extern @pure (- x:f64 y:f64) f64)
  (extern @pure (* x:f64 y:f64) f64)
  (extern @pure (/ x:f64 y:f64) f64)
  (extern @pure (% x:f64 y:f64) f64)
  (extern @prefix @pure (- x:f64) f64))
(impl @structural (eq T) ...)  (impl (ord T) ...)  (impl (plus T) ...)  (impl (arith T) ...)   # T is u8 u16 u32 u64 i8 i16 i32 f32
(impl (bitwise T)   # T is num u8 u16 u32 u64 i8 i16 i32
  (extern @pure (& x:T y:T) T) (extern @pure (| x:T y:T) T) (extern @pure (^ x:T y:T) T)
  (extern @pure (<< x:T n:T) T) (extern @pure (>> x:T n:T) T) (extern @prefix @pure (~ x:T) T))
(impl (number T) (extern @pure (bits x:T) num) (extern @pure (float_value x:T) f64) (extern @pure (kind x:T) num))   # T is each of the ten number types
(impl (zero T) (extern @pure (zero) T))   # T is each of the ten number types
(impl (power T) (extern @pure (abs x:T) T) (extern @pure (pow x:T n:T) T))   # T is each of the ten number types
(extern @pure (num.min x:a y:a) a where a: ord)
(extern @pure (num.max x:a y:a) a where a: ord)
(extern @pure (num.div a:num b:num) num?)
(extern @pure (num.num x:a) num where a: number)
(extern @pure (num.T x:a) T where a: number)   # T is u8 u16 u32 u64 i8 i16 i32 f64 f32
(extern (num.if c:a->num @tail p:a->b @tail q:a->b x:a) b)
@inline (num.!= x:a y:a) num where a: eq
@inline (num.&& a:num b:num->num) num
@inline (num.|| a:num b:num->num) num
@inline (num.> x:a y:a) num where a: ord
@inline (num.>= x:a y:a) num where a: ord
```

**The number types**

| Type | Values | Carrier | Literals |
|---|---|---|---|
| `num` | signed (two's complement) 64-bit integers, from -2^63 to 2^63 - 1 | `word` | integers without a suffix |
| `u8 u16 u32 u64` | unsigned 8, 16, 32 and 64-bit integers | `word` | suffix: `200u8` |
| `i8 i16 i32` | signed (two's complement) 8, 16 and 32-bit integers | `word` | suffix: `5i32`, `0xff_i8` |
| `f64` | IEEE 754 double-precision floats | `float` | floats without a suffix: `1.5`, `2.0e-3` |
| `f32` | IEEE 754 single-precision floats | `float` | suffix: `1.5_f32` |

- `num` is Rust's `i64`; there is no type `i64`.
- Different number types do not mix in arithmetic or comparison; they convert to each other only explicitly, through the conversion functions (below).
- Integers wrap around modulo 2^n, n the type's width (64 for `num`); `/` truncates toward 0, `%` has the sign of its left side, and for a 0 divisor `a / 0` is 0 and `a % 0` is `a`. A divisor written as the literal 0 is an error of the check ([Expressions](expressions.md#arithmetic) section 2).
- `f64` and `f32` follow IEEE 754: dividing by 0 gives `inf`, `-inf` or `nan`, not an error; `f32` rounds to single precision at each operation.

**The trait `number`** describes numbers; the conversion functions read it.

| Method | Gives |
|---|---|
| `bits` | an integer's 64-bit two's complement (sign-extended for signed); for floats, the bits of the `f64` it equals |
| `float_value` | the nearest `f64` (`f32` widens losslessly) |
| `kind` | 0 unsigned, 1 signed, 2 float |

**Conversion**: each number type `T` has a function of the same name, `(T x:a) T where a: number`, which takes any number type and gives, bit for bit, Rust's `x as T`.

- Between integers it keeps the bits, truncates to the width, and sign-extends from signed types.
- `num` and `u64` convert by their bits: `(num x)` of a `u64` from 2^63 on is negative.
- Float to integer rounds toward 0 and saturates at the ends of the type; NaN gives 0.
- To float gives the nearest one.

```tenon
(u8 300)          # 44
(u8 (-1i32))      # 255
(num (-1i8))      # -1
(u64 (-1))        # 18446744073709551615
(u8 (-1.5))       # 0
(i32 inf)         # 2147483647
(f32 16777217)    # 16777216.0
(f32 1.0e300)     # inf
```

**Division that tells**: `(div a b)` is `a / b` as a `num?`, none where `b` is 0: `(else 0 (div 7 n))`.

**Zero, abs and powers**

- The trait `zero` has one method without parameters, `zero`: the zero of the type, which the place it goes to tells (`x:u64 = zero`, `(else zero o)`). The number types have it (`0`, `0.0`), and so do texts (`""`, `io`) and lists (`[]`, `list`): every type with `+`. `list.sum` starts from it (section 3).
- The trait `power` has `(abs x)`, `x` without its sign, and `(pow x n)`, `x` to the power `n`, `n` of the same type. All ten number types have it.
  - Integers wrap as their other operations do: `(pow 2 64)` is 0, and the least value of a type with a sign is its own `abs` (`(abs (-128i8))` is `-128`). A negative `n` gives `1 / x^-n` rounded toward 0: 1 for `x` 1, 1 or -1 for `x` -1 by whether `n` is even, else 0 (for `x` 0 too, as `x / 0` is 0). `(pow 0 0)` is 1.
  - For floats `abs` clears the sign bit (`(abs (-0.0))` is `0.0`, NaN stays NaN) and `pow` is libm's `pow` (`powf` for `f32`), so a run in process and code compiled to Rust give the same bits on every machine.
- `(min x y)` is `y` where `y < x`, else `x`; `(max x y)` is `y` where `x < y`, else `x`: of two equal ones, the first, and with NaN, which is before nothing, `x`. They take any type with `ord`. `list.min` and `list.max` of one list are other functions of the same names (section 3).

**Bits**

- The trait `bitwise` has `x & y`, `x | y`, `x ^ y`, the shifts `x << n` and `x >> n`, and the prefix `~x`, on the bits of the type's width, two's complement. The eight integer types have it; a float, a text or a list is an error. Both sides have one type, the count `n` of a shift too.
- `>>` keeps the sign for a type with one, and fills with 0 for one without. A count of the width or more shifts every bit out: 0, or -1 for `>>` of a negative number (`(1u8 << 8u8)` is 0, `(-5 >> 64)` is -1). A negative count counts as 0.
- **A condition is a number, so `a & b` written for `a && b` is no type error**: `2 && 1` is 1, both being true, while `2 & 1` is 0. Conditions are joined with `&&` and `||`, which also leave the second unevaluated where the first decides.

```tenon
(print (6 & 3) (6 | 3) (6 ^ 3) ~6 (1 << 4) (-16 >> 2) ~0xf0u8)   # writes 2 7 5 -7 16 -4 15
(print (6 & 1 == 0) (1 | 2 << 2) (2 && 1) (2 & 1))                # writes 1 9 1 0
```

**Operators**

- Precedence: `||` 1, `&&` 2, `!` 3 (prefix), comparisons 4 (non-associative: `a < b < c` is an error), `+ - | ^` 5, `* / % & << >>` 6, all left-associative, `-` and `~` 7 (prefix). As in Go, `& << >>` bind as `*` does and `| ^` as `+` does, so `x & 1 == 0` is `(x & 1) == 0`. `!a < b` is `!(a < b)`, `!a && b` is `(!a) && b`, and `-a * b` is `(-a) * b` ([Lexical structure and syntax](syntax.md#fixity) section 7).
- `inf` and `nan` are `extern`s with no parameters: `inf` is the +∞ of `f64`, greater than every other `f64`; `-inf` is −∞; `nan` is NaN, equal to nothing, not even itself.
- A condition is true where the number is not 0, a negative one too. `! && ||` are conditions, giving 1 or 0; `&&` and `||` short-circuit from left to right (section 1).
- `(if C a b)` evaluates `C` on `x`; when true runs `a`, otherwise runs `b` (write `id` to do nothing), and gives the value it gives; the two branches give the same type, and the condition reads the whole `x`, so for a list, the whole list. `a` and `b` carry `@tail`: when `if` is in tail position, the branch that runs is also in tail position. It is num's, as the conditions `&&` and `||` written by it are.
- For what each operation gives (wrapping, dividing by 0) see [Expressions](expressions.md#arithmetic) section 2; for how operator expressions are read, see section 1 of the same file.

```tenon
(print (5 - 7) (div 7 2) (div 7 0) (-1) (1 < 2 && 2 < 3))   # writes -2 3 none -1 1
l |> (if (any (id > 1)) (map inc) id)            # [2, 3]
l |> (id != 1)                                   # [0, 1]
```

<details>
<summary>Examples</summary>

```tenon
(print 0xff_i8 (-(-128i8)) (-7 / 2) (-7 % 2) (7u8 / (u8 0)) (-1u64))   # writes -1 -128 -3 -1 0 18446744073709551615
(print (1.0 / 0.0) (0.0 == -0.0) 0.1_f32 (f64 0.1_f32))             # writes inf 1 0.1 0.10000000149011612
```

</details>

<details>
<summary>Details</summary>

**The number types**

- All ten are in `num`, because literal bindings are visible only in opened modules ([Lexical structure and syntax](syntax.md#literals) section 8).

**`num`**

- There is no infinity (a library defines what "no limit" means, [Variables and scope](variables.md#global-values) section 2).
- `(literal integer num)` makes it the type of integer literals without a suffix ([Lexical structure and syntax](syntax.md#literals) section 8); the value is the number the core reads from the digits, by the width and sign of the Rust type `i64`.

**`f64`**

- `(literal float f64)` makes it the type of float literals without a suffix; the value is the `f64` the core reads, used directly.
- Operations follow IEEE 754:
  - `+ - * /` round by IEEE; dividing by 0 gives `inf` or `-inf`, and `0.0 / 0.0` gives `nan`, none of them errors;
  - `%` is the remainder of the division rounded toward 0, as IEEE 754's `fmod`, with the sign of `x`; `x % 0.0` is `nan`;
  - prefix `-` flips the sign (`-0.0` is negative zero);
  - `==` compares by IEEE: `nan` equals nothing (not even itself), and `0.0 == -0.0` is 1;
  - `<` and `<=` give 0 when there is a `nan`, so comparing with `nan` gives 0 for `== < <= > >=` and 1 for `!=`, as in IEEE.
- `(eq f64)` is marked `@structural`, so `distinct`, `same`, `first` and memo comparisons use this same equality; there is no bitwise equality. `distinct` keeps every `nan` and treats `0.0` and `-0.0` as one.
- The code is typed host functions in `tenon_std::float`.

**`u8 u16 u32 u64 i8 i16 i32`**

- The machine word stores Rust's `x as u64`: zero-extended for unsigned and sign-extended for signed, to 64 bits. Compiled, they are the Rust types of the same name.
- Literals take the type name as a suffix; a suffix starting with a–f needs `_` (`0xff_i8`, [Lexical structure and syntax](syntax.md#literals) section 8).
  - A decimal literal is a number of the type, for a signed type with the `-` right before its digits too: `-128i8` is the least `i8`, and `128i8` is an error.
  - A hexadecimal literal is the bits of the type's width: `0xff_i8` is -1.
  - One that is neither is a read error, reported on the literal. The same holds for `num`.
- All operations wrap around (modulo 2^n):
  - `+ - *` are like Rust's `wrapping_*`;
  - dividing by 0 gives 0, and the minimum divided by -1 wraps to the minimum;
  - prefix `-` is wrapping negation: `-(-128i8)` is -128;
  - signed types compare as signed.
- `show` writes decimal, without a suffix, with `-` for negatives.
- `eq` is marked `@structural`.

**`f32`**

- In the process the value is widened losslessly to `f64`; compiled, it is Rust's `f32`.
- Literals take the suffix `f32` (`1.5_f32`). Float suffixes are bound separately from integer ones, so `5_f32` is an unknown suffix.
  - The value is the `f32` nearest to the number; ones too small round to `0.0`.
  - One beyond the largest finite `f32` is a read error.
- Operations are as for `f64`, except each operation rounds to single precision (that is, Rust's `f32` operations).
- `show` writes as for `f64`, with the shortest digits that read back as the same `f32`: `0.1_f32` writes `0.1`, while `f64` writes `0.10000000149011612`.
- `eq` is marked `@structural`.

**Literal conversion functions** (`num.u8_literal` and so on)

- They are `@pure` `extern`s with one `@literal` parameter, and a program cannot call them.
- The check calls one once when it reads a literal (when its code is installed); a number it does not accept is a read error at that time. The functions of the signed types are given the `-` with the digits.
- It converts again when the program starts.

**The trait `number`**

- All ten number types implement it (in Rust, `tenon_std::num::Number`).

**Conversion**

- The code takes one `as` from `u64`, `i64` or `f64` by `kind`. Integers do not go through `f64`, so there is no double rounding: `(f32 x)` for a `num` `x` is Rust's `x as f32`.
- Types and functions are separate namespaces, so the function `num` and the type `num`, and the function `f64`, the type `f64` and the module `std.f64`, exist side by side: `(f64 3)` is the function, `f64.round` is the `round` of module `std.f64`.
- The signature of `(def (twice x) (f64 x) * 2.0)` is `(twice x:a) f64 where a: number`.

**Operators**

- A program sees these precedence declarations from its start, a registered source that imports `num` from the import on; another visible declaration for the same symbol (both infix or both prefix) is an error.
- `inf` and `nan` are `tenon_std::float::inf` and `nan`; `0.0 / 0.0` is also `nan`.
- The code of `!`, `div` and of the `text` impls of `eq`, `ord` and `plus` is typed host functions in `tenon_std::num` (section 1.2), called like other builtin functions. `f64`'s are in `tenon_std::float`, `f32`'s in `tenon_std::float::f32`, and those of the integer types in `tenon_std::int::u8` ... `int::i32`, `num`'s in `int::i64`.
- `&&` and `||` are `@inline` definitions on `if`: `(def @inline (&& a b) (if (a == 0) 0 (if b 1 0 a) a))`, `(def @inline (|| a b) (if (a == 0) (if b 1 0 a) 1 a))`. `b` reads the value of the step it is in, not the `a` that `if` gives it ([Evaluation](evaluation.md#operator-reading) section 5).
- `!= > >=` are `@inline` definitions: `(def @inline (!= x y) !(x == y))`, `(def @inline (> x y) y < x)`, `(def @inline (>= x y) y <= x)`.
- The traits `eq`, `ord`, `plus` and `arith` and their impls are written here; the `eq` and `ord` of tuples are a rule of the core: [Traits and impls](traits.md#builtin-traits) section 7.
- `@equality` and `@order` mark the two traits the core uses: `==`, `distinct`, `same` and `first` use `eq`; `<` and `<=` use `ord`.

**`zero` and `power`**

- Their Rust traits are `tenon_std::num::Zero` (`zero`, which takes only the context) and `tenon_std::num::Power` (`abs`, `pow`); `list.sum` takes the dictionaries of `plus` and `zero`.
- A program's type has them by an `impl`: `(impl (zero box) (def (zero) (bx 0)))`.
- `(print zero)` is an error, as is every method call whose type nothing tells: `zero needs zero for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE`.

**`bitwise`**

- Its Rust trait is `tenon_std::num::Bitwise`: `and`, `or`, `xor`, `shl`, `shr` and `not`. A program's type has it by an `impl`.
- A run of symbols is one token, so `~-1` starts with the operator name `~-`; write `~(-1)`.
- In types `|`, `<` and `>` write sums ([Lexical structure and syntax](syntax.md#types) section 4); the two uses do not meet.
- Every program sees these declarations, so one that declares `~` prefix, or one of `& | ^ << >>` infix, itself is an error, as for `+`; a library whose source does not import `num` may, and its operators are written with its module ([Names and modules](modules.md#registered-only) section 7).

**Errors**

- `1.5 & 1.0: f64 has no bitwise`
- `1u8 << 1 has operands of two types: u8 and num; write 1u8`
- `^ is declared infix twice here: num (infix left 5) and program (infix left 5)`: a program with its own `(infix left 5 ^)`
- `1 + 1.5 has operands of two types: num and f64` (a check error)
- `1.5 == 1 compares f64 and num`
- `1i32 + 1 has operands of two types: i32 and num; write 1i32`
- `x / 0: / takes no literal 0 as its divisor`
- `256u8: number too large; u8 literals are at most 255`, `255i8: number too large; i8 literals are at most 127`, `-129i8: number too small; i8 literals are at least -128`, `0x100_i8: number too large; i8 literals are at most 0xff in hexadecimal`
- `9223372036854775808: number too large; num literals are at most 9223372036854775807`
- `1.0e39_f32: number too large; f32 literals are at most 3.4028235e38`
- `u8_literal converts literals; a program does not call it`
- `abs: text has no power`
- `pow takes n:num here, for n:a; 0.5 gives f64, not a num: write a value of type num`: `(pow 2 0.5)`

</details>

<a id="io"></a>
## 6. Module std.io

Text, and what a program writes out and checks.

```text
(foreign text str)
(literal string text io.of_literal)
(extern @pure (io.of_literal @literal s) text)
(extern (io.print x:a...) where a: show)
(extern (io.assert c:num msg:text))
(trait @display (show a) @pure (show x:a) text)
(impl @structural (show num) (extern @pure (show x:num) text))
(impl (show f64) (extern @pure (show x:f64) text))
(impl (show T) (extern @pure (show x:T) text))   # T is u8 u16 u32 u64 i8 i16 i32 f32
(impl @structural (eq text) (extern @pure (== x:text y:text) num))
(impl (plus text) (extern @pure (+ x:text y:text) text))
(impl (ord text) (extern @pure (< x:text y:text) num) (extern @pure (<= x:text y:text) num))
(impl @structural (show text) (extern @pure (show x:text) text))
(impl (show [a]) (extern @pure (show x:[a]) text where a: show))
(impl (show a?) (extern @pure (show x:a?) text where a: show))
```

| Function | Meaning |
|---|---|
| `text` | Text; `(literal string text io.of_literal)` makes it the type of string literals. `x + y` joins two texts, `x` first (the impl of `plus`) |
| `of_literal` | The conversion of string literals: when the program starts, it turns the content of each string literal, with escapes removed, into text (`tenon_std::io::of_literal`, taking `&str`); its parameter is marked `@literal`, and a program cannot call it ([Lexical structure and syntax](syntax.md#literals) section 8) |
| `(print X ...)` | No return value: writes each value by the `show` of its type, separated by spaces and ending with a newline, and passes on the value it got unchanged (below) |
| `(assert C "MSG")` | No return value: evaluates `C` once; when not 0 it passes on the value it got unchanged; when 0 this run ends with the error `MSG` (a runtime error, returned like other errors, not a panic, [Checks and warnings](errors.md#runtime)) |
| `show` | The method of the trait `show`: how a value is written, used by `print` and by the program's value ([Traits and impls](traits.md#builtin-traits) section 7) |

```tenon
l |> (print "l" l (show 3)) |> (assert (any 1) "empty")    # writes l [1, 2] 3, gives [1, 2]
(print "x") |> (assert 0 "stop")                          # error: stop
```

- The second item writes `x`, then its run ends with the error `stop`.
- `print` first evaluates the values in written order, then writes each by the `show` of its type ([Traits and impls](traits.md#builtin-traits) section 7): text as is, a list as `[a, b, ...]`, none as `none`.
- It writes to the run's output sink (`Cx::output`, [How a host registers](host.md) sections 4 and 6); stderr when the host gives none.
- `show` of the integer types writes decimal, with `-` for negatives; `f64` and `f32` write the shortest text that reads back as the same value, always with a decimal point.

<details>
<summary>Details</summary>

**`print`**

- Each value:
  - an expression is evaluated and written by the `show` of its type: `(print 1 + 2 1.5 * 2.0 3u8)` writes `3 3.0 3`;
  - text is written as is;
  - variables and steps (calls, pipelines in parentheses) are written by their value ([Values, types and pipelines](pipeline.md#equality-printing) section 5): a list as `[a, b, ...]`, a single element as just that element, none as `none`, and a type definition's value by its `show`;
  - other names are read as expressions; a name that is not a variable or function is an unknown name.
- A function name written alone follows the rule of [Evaluation](evaluation.md#bare-names) section 4:
  - when only the last parameter is missing and there is a previous step's output, it is evaluated and the result written; on a list, `l |> (print inc)` maps by the junction rules and writes `[2, 3]`;
  - otherwise it is a function value (at the start of the program's top level there is no previous step's output). Function types have no `show`, and the check reports an error; the same for function variables and for forms that give a function value or a value containing one.

**`show`**

- The `num` impl writes decimal, `-` before a negative number (the largest number writes `9223372036854775807`).
- Those of the other integer types write decimal without a suffix.
- A tuple's is given by the language's rules and written `(a, b, ...)`.
- `f64` reads back as a float literal:
  - it takes Rust's `{:?}`: the shortest decimal digits that read back, with an exponent when the absolute value is less than `1.0e-4` or not less than `1.0e16`;
  - when that has no decimal point before the exponent (`1e20`, `1e-7`), it adds `.0`;
  - `-0.0` writes `-0.0`;
  - infinities and NaN write `inf`, `-inf` and `nan`, and negatives have `-`. These also read back as the same value: `-1.5` is prefix `-` applied to `1.5`, `-inf` is it applied to `inf`, and `nan` is `num`'s `nan` (section 5);
  - it is not marked `@structural`.
- `f32` is the same, with the digits of Rust's `{:?}` for `f32` (the shortest digits that read back as the same `f32`).

| `f64` value | Written |
|---|---|
| 1 | `1.0` |
| 0.1 | `0.1` |
| 10^15 | `1000000000000000.0` |
| 10^16 | `1.0e16` |
| 10^20 | `1.0e20` |
| 10^-5 | `1.0e-5` |
| 1.5 * 10^300 | `1.5e300` |
| the smallest positive | `5.0e-324` |

**Errors**

- `print writes inc: num->num has no show: function values have no impls`
- `unknown name zzz`

</details>

<a id="f64"></a>
## 7. Module std.f64

Rounding floats to integer values, roots, `exp` and logarithms.

- The type `f64`, its literals, operators, `inf`, `nan` and the conversions between numbers are in `std.num` and `std.io` (sections 5 and 6), visible to every program.
- This module is opened by no library. A program writes `(import std.f64)` and then uses the short names, or `(import @qualified std.f64)` and then writes the full name `f64.round`.

```text
(extern @pure (f64.round x:f64) f64)
(extern @pure (f64.floor x:f64) f64)
(extern @pure (f64.ceil x:f64) f64)
(extern @pure (f64.sqrt x:f64) f64)
(extern @pure (f64.exp x:f64) f64)
(extern @pure (f64.ln x:f64) f64)
```

| Function | Meaning |
|---|---|
| `(round X)` | The nearest integer value, with halves going away from 0 (`2.5` gives `3.0`, `-2.5` gives `-3.0`), still an `f64`; infinities and NaN unchanged |
| `(floor X)`, `(ceil X)` | The largest integer value not greater than `X`, and the smallest not less than `X`, still an `f64` (`floor (-1.5)` is `-2.0`); infinities and NaN unchanged |
| `(sqrt X)` | The square root, rounded as IEEE 754 rounds; `-0.0` for `-0.0`, NaN below it |
| `(exp X)` | e to the power `X`; `inf` past about 709.78, `0.0` for `-inf` |
| `(ln X)` | The natural logarithm; `-inf` for `0.0` and `-0.0`, NaN below 0 |

- They only take `f64`; an `f32` is first converted to `f64` (losslessly). To get an `f32` after rounding, convert it back: `(f32 (round (f64 x)))`.
- To get an integer type, use the conversion functions, which saturate (section 5): `(num (round x))`, `(i32 (floor x))`.
- `sqrt`, `exp` and `ln` are those of the Rust package `libm`, not of the machine's own library, so a run in process and code compiled to Rust give the same bits, on every machine. They are not all correctly rounded: `(exp 1.0)` is `2.7182818284590455`, one unit in the last place above the `f64` nearest to e.
- `abs` and `pow` of `f64` are those of the trait `power` of `num` (section 5), visible to every program.

```tenon
(import std.f64)
(print (round 2.5) (num (round 2.5)) (floor (-1.5)) (num (ceil (-1.5))) (num 2.7) (num nan))   # writes 3.0 3 -2.0 -1 2 0
(print (sqrt 2.0) (ln 1.0) (exp 0.0) (sqrt (-1.0)) (pow 2.0 0.5) (abs (-1.5)))   # writes 1.4142135623730951 0.0 1.0 nan 1.4142135623730951 1.5
```

<details>
<summary>Details</summary>

- The module is not opened because its short names such as `round` would clash with a program's own definitions ([Names and modules](modules.md#lookup) section 4).
- The module `std.f64` and `num`'s function `f64` exist side by side.
- The Rust code is in `tenon_std::float`; the source writes `(rust tenon_std::float)`, since a Rust module named `f64` would shadow the primitive type `f64`.
- `sqrt`, `exp`, `ln` and the `abs` and `pow` of `f64` and `f32` call `libm` built without its machine-specific code.

**Errors**

- `unknown name round; round is f64.round, which this program does not import: (import std.f64)`: `round` written with neither import
- `unknown name round; round is not opened: write f64.round`: `round` written after `(import @qualified std.f64)`
- `round takes x:num; 2.5 gives f64, not a num`: `(round 2.5)` in a program that opens `f64` and defines its own `(def (round x:num) x)`, which `round` without a module names

</details>

<a id="text"></a>
## 8. Module std.text

Taking texts apart, joining them, and writing numbers in hexadecimal, in binary and with a fixed number of decimals.

- The type `text`, its literals, `+`, `==`, `<` and `show` are in `io` (section 6), visible to every program.
- This module is opened by no library, as `f64` (section 7): a program writes `(import std.text)`, or `(import @qualified std.text)` and then full names. With `(import std.text)`, `list.length` is visible too, and the types choose which `length` alone is ([Evaluation](evaluation.md#by-types) section 3.7): `(length "abc")` is `text.length`, `(length [1])` is `list.length`.
- A position counts characters (Unicode scalar values) from 0, not bytes.

```text
(extern @pure (text.length s:text) num)
(extern @pure (text.split sep:text s:text) [text])
(extern @pure (text.join sep:text l:[text]) text)
(extern @pure (text.find part:text s:text) num?)
(extern @pure (text.slice from:num to:num s:text) text)
(extern @pure (text.reverse s:text) text)
(extern @pure (text.take n:num s:text) text)
(extern @pure (text.drop n:num s:text) text)
(extern @pure (text.upper s:text) text)
(extern @pure (text.lower s:text) text)
(extern @pure (text.trim s:text) text)
(extern @pure (text.starts_with part:text s:text) num)
(extern @pure (text.ends_with part:text s:text) num)
(extern @pure (text.contains part:text s:text) num)
(extern @pure (text.replace from:text to:text s:text) text)
(extern @pure (text.lines s:text) [text])
(extern @pure (text.repeat n:num s:text) text)
(extern @pure (text.parse s:text) num?)
(extern @pure (text.parse_f64 s:text) f64?)
(extern @pure (text.hex x:a) text where a: bitwise + number)
(extern @pure (text.bin x:a) text where a: bitwise + number)
(extern @pure (text.fixed digits:num x:f64) text)
```

| Function | Meaning |
|---|---|
| `(length S)` | The number of characters |
| `(split SEP)` | The parts between the places where `SEP` stands, empty ones too: `"a,,b"` split by `","` is `[a, , b]`, and a text without `SEP` is its only part. `(split "")` gives the characters |
| `(join SEP)` | The texts of a list in order, `SEP` between each two; `""` for an empty list. `(join SEP (split SEP S))` is `S` |
| `(find PART)` | The position where `PART` first stands, giving `num?`: none where it does not; 0 for `""` |
| `(slice FROM TO)` | The characters from position `FROM` up to `TO`, that one left out. A negative position counts from the end, as in Python: `-1` is the last character, so `(slice (-2) (text.length s))` is the last two. Positions past either end stop at that end, and where `TO` is not after `FROM` the result is `""` |
| `reverse` | The characters, the last first |
| `(take N)`, `(drop N)` | The first `N` characters, and those after them; a negative `N` counts as 0, one past the length as the length |
| `upper`, `lower` | Each letter upper or lower case, as Unicode maps it; one may become several (`"straße"` gives `"STRASSE"`) |
| `trim` | Without the white space at its start and its end, as Unicode tells white space (spaces, tabs, line ends, `"　"`); that inside stays |
| `(starts_with PART)`, `(ends_with PART)` | 1 when the text starts, or ends, with `PART`; `""` stands at both ends of every text |
| `(contains PART)` | 1 when `PART` stands somewhere in the text; 1 for `""` |
| `(replace FROM TO)` | `TO` in each place where `FROM` stands, from the start, places that do not overlap (`"aaa"` with `"aa"` by `"b"` is `"ba"`); an empty `FROM` stands before each character and at the end (`"ab"` gives `"-a-b-"` for `"-"`) |
| `lines` | The lines: the parts between line ends (`"\n"`), a `"\r"` right before one left out, and no empty line after the last line end; `[]` for `""` |
| `(repeat N)` | The text `N` times one after another; `""` for `N` below 1 |
| `parse` | The `num` the text writes in decimal, with `+` or `-` before the digits or not, giving `num?`: none for any other text (spaces, a point, `0x`, `_`) and for a number past `num`'s range |
| `parse_f64` | The `f64` nearest to the number the text writes in decimal, with a sign, a point and an exponent or without (`"2"`, `"-1.5e3"`, `".5"`), or `inf`, `infinity` or `nan` in any case, giving `f64?`: none for any other text (spaces, `_`, a suffix). A number past the largest `f64` gives an infinity. Every text `show` writes of an `f64` reads back as the same value |
| `hex`, `bin` | An integer of any type in hexadecimal (lower case) or binary, without a prefix and without zeros before it: `(hex 255)` is `"ff"`, `(bin 6)` is `"110"`, both give `"0"` for 0. A negative number has `-` before it: `(hex (-16))` is `"-10"` |
| `(fixed DIGITS)` | An `f64` in decimal with `DIGITS` digits after the point, never with an exponent: `(fixed 2 1.5)` is `"1.50"`. `DIGITS` below 1 gives no point: `(fixed 0 2.5)` is `"3"`. Infinities and NaN are written as by `show` |

```tenon
(import @qualified std.text)
"a,b,,c" |> (text.split ",") |> print |> (text.join "-")   # writes [a, b, , c], gives "a-b--c"
(text.split "" "abc")                                       # [a, b, c]
s = "name: 中文"
(print (text.length s) (text.find ": " s) (text.find "x" s))   # writes 8 4 none
(else 0 (text.find ": " s)) |> (text.slice (id + 2) (text.length s) s)   # "中文"
(print (text.upper "ab") (text.trim "  a  ") (text.replace "," ";" "a,b") (text.repeat 3 "-"))   # writes AB a a;b ---
(print (text.parse "42") (text.parse "4.2") (text.starts_with "a" "ab") (text.contains "x" "ab"))   # writes 42 none 1 0
(print (text.parse_f64 "4.2") (text.parse_f64 "1e3") (text.parse_f64 "4,2"))   # writes 4.2 1000.0 none
(print (text.hex 255) (text.bin 6) (text.hex (-16)) (text.hex (u8 (-16))) ("0x" + (text.hex 48879)))   # writes ff 110 -10 f0 0xbeef
(print (text.fixed 2 3.14159) (text.fixed 2 1.5) (text.fixed 0 2.5) (text.fixed 1 (-0.25)) (text.fixed 2 (f64 3)))   # writes 3.14 1.50 3 -0.3 3.00
```

- `length`, `find` and `slice` go through the text from its start, so each takes time in its length.
- `reverse`, `take`, `drop`, `slice`, `find`, `contains`, `starts_with` and `ends_with` of texts stand beside those of `list`; the types choose ([Evaluation](evaluation.md#by-types) section 3.7): `(contains "b" "abc")` is `text.contains`, `(contains "b" ["a", "b"])` `list.contains`, `(take 2 "abc")` `text.take`. Without `(import std.text)` only `list`'s are there. A `def` whose parameter of no written type only such a function takes asks for its type: `(def (first2 s) (take 2 s))` is an error after `(import std.text)`.
- `hex` and `bin` take the types with `bitwise` and `number` (section 5), the integers: `(hex 1.5)` is an error. Only a type with a sign gives a `-`, so a conversion to one without shows the bits of a negative number, two's complement, in the width of that type: `(hex (u8 (-16)))` is `"f0"`, `(hex (u64 (-16)))` is `"fffffffffffffff0"`.
- `fixed` rounds the exact value of the `f64`, halves away from 0 as `f64.round`: `(fixed 1 0.25)` is `"0.3"`, but `(fixed 2 1.005)` is `"1.00"`, since the `f64` nearest to 1.005 is below it. A negative number that rounds to 0 keeps its `-`: `(fixed 1 (-0.01))` is `"-0.0"`. Another number type is converted first: `(fixed 2 (f64 x))`.
- A `repeat` longer than memory holds runs out of memory, which ends the process, as for `list.range` (section 3).

<details>
<summary>Details</summary>

- The Rust code is in `tenon_std::text`.

**Errors**

- `unknown name split; split is text.split, which this program does not import: (import std.text)`: `split` written with neither import
- `length is list.length (l:[a]) num or text.length (s:text) num here, and the types do not tell which: write one of them, or x:TYPE`: `(def (f x) (length x))` after `(import std.text)`
- `contains fits none of its functions here: list.contains (x:a l:[a]) num where a: eq takes l:[a], and it gets text; text.contains (part:text s:text) num takes part:text, and it gets num`: `(contains 1 "a")`
- `repeat takes n:num; "a" gives text, not a num`: `(repeat "a" 3)`
- A file `text.tn` of the program is the module `text`, beside `std.text`: where a program reads both, `text.trim` is the file's where it has a `trim`, and `std.text.trim` is std's.

</details>

<a id="dict"></a>
## 9. Module std.dict

Maps from keys to values, each key once, whose entries are in ascending key order.

- The type is `(dict k v)`, a foreign type with two parameters: `(dict text num)` maps texts to numbers. It has no notation of its own and no literal: `(of [("a", 1)])` makes one, and `(of [])` is the empty one.
- This module is opened by no library, as `text` (section 8): a program writes `(import std.dict)`, or `(import @qualified std.dict)` and then full names (`dict.get`, the type `(dict.dict text num)`). With `(import std.dict)` the types choose between `list.length` and `dict.length` ([Evaluation](evaluation.md#by-types) section 3.7).
- A map does not change: `put` and `remove` give another one, and the one they were given stays as it was.

```text
(foreign (dict k v) obj)
(extern @pure (dict.of l:[(k, v)]) (dict k v) where k: ord)
(extern @pure (dict.get key:k d:(dict k v)) v? where k: ord)
(extern @pure (dict.put key:k value:v d:(dict k v)) (dict k v) where k: ord)
(extern @pure (dict.remove key:k d:(dict k v)) (dict k v) where k: ord)
(extern @pure (dict.length d:(dict k v)) num)
(extern @pure (dict.entries d:(dict k v)) [(k, v)])
(extern @pure (dict.keys d:(dict k v)) [k])
(extern @pure (dict.values d:(dict k v)) [v])
(impl @structural (eq (dict k v)) (extern @pure (== x:(dict k v) y:(dict k v)) num where k: eq, v: eq))
(impl (show (dict k v)) (extern @pure (show d:(dict k v)) text where k: show, v: show))
```

| Function | Meaning |
|---|---|
| `(of L)` | The map of the pairs of key and value of `L`, as `put` of one after another gives it: of equal keys the last value counts |
| `(get KEY)` | The value of `KEY`, giving `v?`: none where the map does not have the key |
| `(put KEY VALUE)` | The map with `VALUE` for `KEY`: an entry more, or the entry of that key with the new value |
| `(remove KEY)` | The map without the entry of `KEY`; the same map where it does not have the key |
| `length` | The number of entries |
| `entries` | The pairs of key and value, in ascending key order; `(of (entries d))` is `d` |
| `keys`, `values` | The keys, and the values, in the order of `entries` |

- **Keys** need `ord` and nothing else: numbers, texts, tuples of those, and a type of the program with `@derive ord` or an `ord` of its own. Two keys are the same when neither comes before the other by `<`.
- **The first key stays.** Where `put` gives an entry a new value, and where `of` gets equal keys, the key is the one that was there first, as in `group_by` (section 3). It shows only where keys that are the same are written differently: `(put (-0.0) "b" (of [(0.0, "a")]))` is `{0.0: b}`.
- **An unordered key, such as NaN,** is one that is not `<=` itself, as in `sort_by` (section 3). It is the same as no key, itself included: `get` gives none, `remove` changes nothing, and each `put` adds an entry. These entries come after all others, in the order they were added: `(of [(nan, 1), (2.0, 2), (nan, 3)])` is `{2.0: 2, nan: 1, nan: 3}`.
- `==` needs `eq` of the keys and of the values: two maps are equal when they have the same number of entries and the entries at each position are equal. How a map was made does not matter. `ord`, `plus` and `zero` have no impl for maps.
- `show` needs `show` of the keys and of the values: `{a: 1, b: 2}`, each written as in a list, and `{}` for the empty one. It is for reading only; the language does not read it back.
- A **set** is a map whose values say nothing: `(of (list.map (id, 1) l))` has each distinct member of `l` as a key, `keys` gives them in order, and `(is_some (get x s))` asks for one.

```tenon
(import std.dict)
(def (tally seen:(dict text num) w:text) (put w ((else 0 (get w seen)) + 1) seen))
(print (fold tally (of []) ["b", "a", "b"]))      # writes {a: 1, b: 2}
d = (of [(2, "b"), (1, "a"), (2, "c")])
(print d (get 2 d) (get 5 d) (length d))          # writes {1: a, 2: c} c none 2
(print (put 5 "e" d) (remove 1 d) d)              # writes {1: a, 2: c, 5: e} {2: c} {1: a, 2: c}
counts = (fold tally (of []) ["b", "c", "a", "b", "c", "b"])
counts |> entries |> (filter ((_, n) = id |> n > 1)) |> reverse   # [(c, 2), (b, 3)]
members = (of (list.map (id, 1) ["b", "a", "b"]))
(print (keys members) (is_some (get "a" members)) (is_some (get "c" members)))   # writes [a, b] 1 0
(of (group_by (id % 3) [5, 4, 3, 2, 1]))          # {0: [3], 1: [4, 1], 2: [5, 2]}
```

- `get`, `put` and `remove` compare about as many keys as the logarithm of the number of entries, `of` as many as sorting the list does; `length` takes the same time for every map, and `entries`, `keys`, `values`, `==` and `show` go through the entries once.
- `put` and `remove` change the map in place where nothing else holds it, as in a `fold`; where the program still holds it, only the nodes on the way to the changed entry are made anew, about as many as the logarithm of the number of entries, and both maps share the others, so keeping old maps is cheap.
- Whatever the `ord` of a program's type says, even what no order says, a run goes on and each operation takes the time above; which entries `get`, `put` and `remove` find is then not told.

<details>
<summary>Details</summary>

- The Rust code is in `tenon_std::dict`. The type `tenon_std::Dict<K, V>` is a balanced search tree whose nodes are shared (`Rc`); its clone takes the same time for every map.
- In process a map is an object holding a `Dict<Value, Value>`, which a host reads with `tenon_std::Dict::of_value` ([How a host registers](host.md) section 7). In Python it is a `Foreign` ([Python bindings](python.md#values) section 3).

**Errors**

- `unknown name of; of is dict.of, which this program does not import: (import std.dict)`: `of` written with neither import
- `of: [num] has no ord`: `(of [([1], 2)])`, a key that is a list
- `of needs ord for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE`: `(print (of []))`; `m:(dict num text) = (of [])` tells it
- `get takes d:(dict text a) here, for d:(dict a b); (of [(1, 2)]) gives (dict num num)`: `(get "a" (of [(1, 2)]))`
- `length is list.length (l:[a]) num or dict.length (d:(dict a b)) num here, and the types do not tell which: write one of them, or x:TYPE`: `(def (f x) (length x))` after `(import std.dict)`

</details>

<a id="sys"></a>
## 10. Module std.sys

Files, standard input and the program's arguments. What can fail gives a `result` (section [11](#result)), whose `err` carries a text, and the program decides what to do about it.

- This module is a library of its own, `tenon_std::sys::library()`, which a host adds or leaves out. The command `tenon`, the programs of `tenonc build` and the commands of `tenonc tenon` have it. A Rust host adds it beside `tenon_std::library()`, a Python program turns it on ([Python bindings](python.md#sys) section 2), and the web has none.
- No program opens it: a program writes `(import std.sys)`, or `(import @qualified std.sys)` and then full names.

```text
(sys.read path:text) (result text text)
(sys.write path:text s:text) (result num text)
(sys.append path:text s:text) (result num text)
(sys.stdin) (result text text)
(sys.args) [text]
```

| Function | Meaning |
|---|---|
| `(read PATH)` | The whole content of the file `PATH`, which is UTF-8 |
| `(write PATH S)` | Makes `S` the whole content of `PATH`, which is made where it is not there; `ok` carries the number of bytes written |
| `(append PATH S)` | Adds `S` at the end of `PATH`, which is made where it is not there; `ok` carries the number of bytes added |
| `stdin` | What is left of standard input, to its end, which is UTF-8; `""` once it is at its end |
| `args` | The arguments the program is given, in order, without its name ([Programs](program.md#command) section 4) |

- **No failure ends the run but through `must` and `check`.** A file that is not there, a directory, a full disk, content that is no UTF-8: each gives `err` and a text that names the operation and the path, such as `cannot read data.txt: not found`.
- Content is read and written as it is: no line end is changed. `text.lines` leaves out a return before a line end, so the lines of a file that holds `a`, return, line end, `b`, return, line end are `[a, b]`.
- A path counts from the current directory.

This program, `prog.tn`, uses each way of taking a `result`:

```text
(import std.sys)
(import std.text)
(def (first_line p:text) (case (ok s) (else "" (list.index 0 (lines s))) (err why) why (read p)))
(check (write "notes.txt" "one\ntwo\n"))
(check (append "notes.txt" "three\n"))
(print (first_line "notes.txt"))
(print (first_line "nosuch.txt"))
(print (must (append "notes.txt" "four\n")))
(must (read "nosuch.txt"))
```

It writes:

```text
one
cannot read nosuch.txt: not found
5
prog.tn:9:1: cannot read nosuch.txt: not found
```

This one sorts the lines of standard input into the file its argument names:

```text
(import std.sys)
(import std.text)
(print args)
p = (else "out.txt" (list.index 0 args))
sorted = (join "\n" (sort (lines (must stdin)))) + "\n"
(print (must (write p sorted)) "bytes to" p)
```

`printf 'b\na\n' | tenon prog.tn notes.txt` writes:

```text
[notes.txt]
4 bytes to notes.txt
```

<details>
<summary>Details</summary>

**Reasons**

- The Rust code is in `tenon_std::sys`.
- The text of an `err` is the operation (`cannot read`, `cannot write`, `cannot append to`), the path as written (`stdin` for standard input), and the reason. These reasons are the same on every platform; any other is the system's own text:

| Reason | When |
|---|---|
| `not found` | no such file, or no such directory on the way to it, also for `write` and `append` |
| `permission denied` | the system does not let the program |
| `is a directory` | the path is one |
| `not UTF-8` | the content read is no UTF-8 text |

- After a `write` or `append` that failed, nothing is promised about what the file holds.

**Standard input**

- Each evaluation of `stdin` reads: the second gives `""`. `tenon -` reads the program from standard input to its end, so there it gives `""` at once. In `tenon repl` fed by a file or a pipe it takes the lines that are left.

**Errors**

- `import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`: the host leaves it out
- `unknown name read; read is sys.read, which this program does not import: (import std.sys)`: `read` written with no import
- `the program writes its value (read "a"): (result text text) has no show: take the value apart with case`: a `result` nothing takes apart

</details>

<a id="result"></a>
## 11. Module std.result

What can fail gives a `result`: the value, or why there is none. Every program opens this module.

```text
(type @rust Result (result a e) <ok: a | err: e>)
(result.must r:(result a e)) a where e: show
(result.check r:(result a e)) where e: show
```

| Function | Meaning |
|---|---|
| `(must R)` | The value of `ok`; for `err` the run ends, its error what `show` writes of what it carries, a text as it is |
| `(check R)` | No value; for `err` the run ends as with `must` |

```tenon
(def (half n:num) (if (n % 2 == 0) (ok n / 2) (err "odd") 0))   # (half n:num) (result num text)
(case (ok n) n (err _) (-1) (half 8))     # 4
(case (ok n) n (err _) (-1) (half 7))     # -1
(case (ok n) (show n) (err why) why (half 7))   # "odd"
(must (half 8))                           # 4
(must (half 7))                           # error: odd
(check (half 8))
(check (half 7))                          # error: odd
(half 8)                                  # error: ... (result num text) has no show: ...
```

- **No `err` ends the run but through `must` and `check`.**
- **A `result` is not passed over in silence.** It has no `show`, so a program whose value it is, and a `print` of it, are check errors; a step that drops it has a warning ([Evaluation](evaluation.md#passing) section 2). Take it apart by `case`, or give it to `must` or `check`.
- What `err` carries may be of any type, so a program's own functions can give a `result` with reasons of their own. `must` and `check` need `show` of it; without one it is a check error that names the type: `must: stop has no show: write (impl (show stop) ...)`.
- The functions of `std.sys` give a `result` (section [10](#sys)). So does the function of a Rust library that gives a `Result`, where its `extern` is declared so ([Using Rust libraries: tenonc](tenonc.md#errors) section 3.2):

```text
(extern (parse s:text) (result num text))   # fn parse(s: &str) -> Result<i64, ParseIntError>
```

<a id="stop-at-err"></a>
#### Stopping a pipeline at the first `err`

Two junctions of the program's own make a pipeline skip the steps after the first `err`. No module of std defines them, since they change what `|>` means.

`lift` is for a step that gives a plain value, `pass` for one that gives a `result`. Here `go` is `(go p:text) (result num text)`:

```text
(import std.sys)
(import std.text)
(def @junction (apply step x) (step x))
(def @junction (lift step r:(result _ _)) (case (ok v) (ok (step v)) (err e) (err e) r))
(def @junction (pass step:_->(result _ _) r:(result _ _)) (case (ok v) (step v) (err e) (err e) r))
(def (num_of s:text) (case (some n) (ok n) none (err "not a number") (parse (trim s))))
(def (half n:num) (if (n % 2 == 0) (ok (n / 2)) (err "odd") 0))
(def (plus1 n:num) n + 1)
(def (go p:text) p |> read |> num_of |> plus1 |> half |> plus1)
(def (said r:(result num text)) (case (ok n) (show n) (err why) why r))
(check (write "41.txt" "41\n"))
(check (write "42.txt" "42\n"))
(print (said (go "41.txt")))
(print (said (go "42.txt")))
(print (said (go "nosuch.txt")))
(print ("42.txt" |> go |> (case (ok n) n (err _) 0)))
(print ("41.txt" |> go |> must))
```

It writes:

```text
22
odd
cannot read nosuch.txt: not found
0
22
```

- The value of such a pipeline is one `result`, whether its last step gives one or a plain value. Take it apart at the end: `|> (case (ok n) n (err _) 0)` for a value in its place, `|> must` to end the run. A step that takes the whole `result`, as these and a `def` of `r:(result _ _)` do, still gets it whole.
- `|> print` gets the whole `result` too, which has no `show`.
- A step whose parameter takes any type, such as `id` or `(def (same x) x)`, is a check error, since `apply` and `lift` both fit: `id gets (result num text) by @junction apply and @junction lift alike: write (id X), X the whole (result num text)`. Write the type of its parameter.
- Only this pipeline is left, not the function around it.
- For `X?` the same two, with `|> (else 0)` at the end; `opt.then` does one such step without a junction (section 2):

```text
(def @junction (lift step o:_?) (case (some v) (opt.some (step v)) none none o))
(def @junction (pass step:_->_? o:_?) (case (some v) (step v) none none o))
```

Several programs can share them: with `@export` they stand in a file that each program imports ([Names and modules](modules.md#import) section 3). Here that file is `stops.tn`, beside the program:

```text
# stops.tn
(def @export @junction (apply step x) (step x))
(def @export @junction (lift step r:(result _ _)) (case (ok v) (ok (step v)) (err e) (err e) r))
(def @export @junction (pass step:_->(result _ _) r:(result _ _)) (case (ok v) (step v) (err e) (err e) r))
```

```text
(import std.sys)
(import stops)
(import std.text)
(def (num_of s:text) (case (some n) (ok n) none (err "not a number") (parse (trim s))))
(def (plus1 n:num) n + 1)
(check (write "41.txt" "41\n"))
(print ("41.txt" |> read |> num_of |> plus1 |> must))
(print ("nosuch.txt" |> read |> num_of |> plus1 |> (case (ok n) n (err _) 0)))
```

It writes:

```text
42
0
```

What `err` carries may be a type of the program's own, and something may have to be done after the steps whether they are done or stopped. Here `run` closes what `work` opened, and `answer` chooses what each reason gives:

```text
(import std.sys)
(import std.text)

# Why a run of the steps stopped, with what each reason needs.
(type stop <missing: text | bad_line: (num, text) | too_big: num>)

(def @junction (apply step x) (step x))
(def @junction (lift step r:(result _ _)) (case (ok v) (ok (step v)) (err e) (err e) r))
(def @junction (pass step:_->(result _ _) r:(result _ _)) (case (ok v) (step v) (err e) (err e) r))
(def (map_err f r:(result _ _)) (case (ok v) (ok v) (err e) (err (f e)) r))

# The steps.
(def (open p:text) (print "open" p) |> (map_err missing (read p)))
(def (add_line r:(result num stop) l:(num, text))
  (at, s) = l |> (case (ok n) (case (some k) (ok (n + k)) none (err (bad_line (at + 1, s))) (parse s)) (err e) (err e) r))
(def (total s:text) (fold add_line (ok 0) (enumerate (lines s))))
(def (times k:num n:num) n * k)
(def (limit n:num) (if (n > 100) (err (too_big n)) (ok n) 0))

# The steps in a row; the first that stops is the last that runs.
(def (work p:text k:num) p |> open |> total |> (times k) |> limit)

# The work, then the release, whether it is done or stopped.
(def (run p:text k:num) r = (work p k) |> (print "close" p) |> r)

# What each way to stop gives.
(def (answer r:(result num stop))
  (case (ok n) n
        (err (missing _)) 0
        (err (bad_line (at, s))) ((print "line" at "is no number:" s) |> -1)
        (err (too_big _)) 100
        r))

(check (write "a.txt" "3\n4\n"))
(check (write "bad.txt" "3\nx7\n"))
(print (answer (run "a.txt" 2)))
(print (answer (run "none.txt" 2)))
(print (answer (run "bad.txt" 2)))
(print (answer (run "a.txt" 50)))
```

It writes:

```text
open a.txt
close a.txt
14
open none.txt
close none.txt
0
open bad.txt
close bad.txt
line 2 is no number: x7
-1
open a.txt
close a.txt
100
```

- A stop is a value, no exception: the steps after it are skipped, and what is written after the pipeline, as `(print "close" p)` in `run`, always runs.
- `answer` names every reason. The check gives an error that names the one it forgets: `case on (result a stop) has no branch for (err too_big): write (err too_big) BODY, or _ BODY`.
- An `assert`, a `must` or a `check` that fails in a step ends the run at once, and nothing after it runs, no release either. Use them only after the release.
- The steps of one pipeline have one type of reason. `read` gives a text and the other steps a `stop`, so `open` makes the text a `stop` by the program's own `map_err`. Without it `pass` does not fit the step after `read`, `lift` does, and a `result` comes to be inside a `result`; the check gives an error at the next use that does not fit: `times takes n:num; here it gets (result (result num stop) text)`. After a last step there is none, and only the type shows it.

<details>
<summary>Details</summary>

- `@rust Result` has compiled code and host functions hold a `result` as Rust's `Result` ([Sum types, case and type definitions](sums.md#type-definitions) section 2).
- A program's own `result`, `ok`, `err`, `must` or `check` hides this module's; the full names, `std.result.ok` or `result.ok`, still mean these ([Names and modules](modules.md#lookup) section 4).

**`must` and `check`**

- In a run in process the error is at the call of `must` or `check`; a compiled program writes the text alone, as for any failure of a library function ([Checks and warnings](errors.md#runtime) section 2).
- `check` has no value, so as a step it passes on the `result` it was given ([Evaluation](evaluation.md#passing) section 2). Where no later statement gives a value, `(write p s) |> check` so leaves the program a `result` as its value, which is a check error. Write `(check (write p s))`.

</details>
