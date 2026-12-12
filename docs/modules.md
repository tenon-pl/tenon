# Names and modules

The kinds of names, modules and full names, `import` and opening, name lookup, defining names in other modules, and how names print.

See also: [Lexical structure and syntax](syntax.md#lexical) section 1 for how names are spelled; [Variables and scope](variables.md); [Function definitions](functions.md).

<a id="names"></a>
## 1. Kinds of names: variables and functions

Every name is either a variable or a function.

- **Variables** have bindings and can be assigned.
  - Global variables are looked up by scope ([Variables and scope](variables.md#global-scope) section 1).
  - Local variables are looked up lexically ([Variables and scope](variables.md#locals) section 5).
- **Functions** have no bindings, only parameters; a missing last parameter is filled in with the previous step's output. A function gives a value of the result type its signature writes.
- **Functions with no return value**: `print`, `assert`, and a `def` with no body or whose body gives no value ([Function definitions](functions.md#def) section 1). As a step they pass on the value they receive ([Evaluation](evaluation.md#passing) section 2).
- Names cannot repeat within one module: variables, functions, `def` names and tags (constructors of sum types, [Sum types, case and type definitions](sums.md#tags) section 3) all have different names ([Function definitions](functions.md#redefinition-recursion) section 6). Different modules can have the same name (section 2).
- A name is read by its position; a name in the wrong position is a type error, reported during parsing.

| Position | What it needs |
|---|---|
| step | any function (including those defined by `def`), the value of a variable or parameter, or an expression ([Evaluation](evaluation.md#passing) section 2) |
| left of `=` | a variable (a global variable or a local variable) |
| operand of an operator | what the parameter types of the operator's function ask for (below) |

<details>
<summary>Details</summary>

**Functions**

- The result type may be:
  - a number (**numeric functions**: `(any C)`, `(same r x)`, [Expressions](expressions.md#numeric-functions) section 3);
  - a list (`(filter C)`, `distinct`; **higher-order functions** with pipelines in their parameters: `(union a b)`, `(list.map f)`; `empty`, with no parameters);
  - `X?` (`(index i)`), text (`show`), or a tuple (a `def` that gives one, [Tuples](tuples.md#functions) section 4).
- A builtin function's parameters and result come from the signature of its `extern` declaration, in the source its module registers (section 2; [The language's modules (std)](std.md#declarations) section 1). How a value is given to it comes from the junction rules ([Evaluation](evaluation.md#junctions) section 3).
- The signature of a function defined by `def` is inferred from its body ([Function definitions](functions.md)).

**Operands**

- Operands are read by the parameter types of the operator's function ([Function definitions](functions.md#params) section 2):
  - the argument of a value parameter is a global variable, a value variable or value parameter, a call (including a `def`'s), a pipeline in parentheses, a literal, or a function variable or function parameter (its last parameter filled in with the previous step's output);
  - the operand after `&&` or `||` is the argument of a function parameter: one step, which reads the value of the step it is in.
- The check gives the types: both sides of `==`, `<`, `+ - * /` are values of one type, which must have `eq`, `ord`, `arith`; `!`, `&&`, `||` need `num`.

**Scopes and repeated names**

- Functions do not create scopes. The exceptions are a call that is one run of a function (a `def` without `@inline`, [Function definitions](functions.md#inline) section 4) and a builtin function whose host code opens one ([Variables and scope](variables.md#global-scope) section 1).
- There are no exceptions to the rule on repeated names: the switch of a function is a variable with another name ([Variables and scope](variables.md#switches) section 4).

</details>

<a id="modules"></a>
## 2. Modules and full names

Each function and each global variable belongs to a **module**, and its full name is `module.name`: `list.index`, `opt.some`, `num.inf`, `io.print`.

- There is only one level, with no submodules.
- Module names are separate from function, variable and type names: `num` is both a type and a module, and `list.filter` is a function of module `list`.
- The name of a type definition also belongs to the module that defines it, and is looked up and printed by the same rules, but is separate from the names of functions and variables ([Sum types, case and type definitions](sums.md#type-definitions) section 2).
- The tags of a type definition are functions of its module.

| Module | Members | Registered by |
|---|---|---|
| `opt` | the type definition `(type @written "_?" @rust Option @default else (opt a) <none \| some: a>)` (`X?` is how it is written; for `@default` see [Sum types, case and type definitions](sums.md#default) section 7) and its tags `none` and `some`; the `@inline` definition `else` | the language (`tenon-std/src/opt.tn`, read first among the language's sources) |
| `list` | the foreign type `array` (`[X]` is how it is written), `filter`, `any`, `all`, `empty`, `index`, `distinct`, `map`, `flat_map`, `filter_map`, `one`, `concat` | the language (`tenon-std/src/list.tn`) |
| `pipe` | `id`, `union`, `first`, `if`, `same` | the language (`tenon-std/src/pipe.tn`) |
| `num` | the foreign types `num`, `f64`, `u8`, `u16`, `u32`, `i8`, `i16`, `i32`, `i64` and `f32`, and the literal items of numbers; the traits `eq`, `ord`, `arith` and their methods `==`, `<`, `<=`, `+ - * /` and prefix `-`, and the trait `number`; the `@inline` definitions `!= > >= && \|\|`; the `extern`s `inf`, `nan`, `!`, the conversions named by the number types (`num`, `u8`, ..., `f32`) and those of suffixed literals (`u8_literal`, ...); the operator declaration items (operators are only written infix or prefix and are not called by name; with the module, write `a num.+ b`) | the language (`tenon-std/src/num.tn`) |
| `io` | the foreign type `text` and the literal item of strings with its conversion `of_literal`; `print`, `assert`, the trait `show` and its method `show` | the language (`tenon-std/src/io.tn`) |
| `time` | `clock` | the language (`tenon-std/src/time.tn`) |
| `f64` | `round`, `floor`, `ceil` | the language (`tenon-std/src/f64.tn`); not opened in every program: read in by `import` |
| host modules | what the sources the host registers declare and define | the host (registered as open in every program, or read in by `import`, [Programs](program.md#library) section 2) |

<a id="import"></a>
## 3. import, sources and modules, opening

`import` reads another source in as a module, under the name the import gives; opening decides whose names are visible without a module.

- `(import NAME "PATH")` reads the file `PATH` in as module `NAME`; `(import NAME)` reads the source the host registers as `NAME`. An import is written only at the top level and is handled during parsing; it is not a runtime function. `PATH` is looked up in the directory of the importing file (text given by the caller: the current directory).
- The items of the imported source are read in at the place of the import: definitions are registered as usual, and top-level statements run there once (section 3.1). Within one program a source is imported only once; writing the import again only opens it here as well.
- An import reads the source in and opens it; with `@qualified` (`(import @qualified NAME "PATH")`, `(import @qualified NAME)`) it only reads it in, and its names are then written in full.
- One source is one module, and the statement that defines a module's name decides it, never a file's name: the import names a file's module (`(import foo "lib/bar.tn")` is module `foo`); a registered source's name is the one its registration gives; the program being run is module `program`.
- Every program opens `opt`, `list`, `pipe`, `num`, `io`, `time` and the modules the host declares open in every program; they need no `import`.
- Opening applies only to the source that writes the `import`: the modules an imported file opens are not visible to the program that imports it.
- A module's junctions are chosen from its own definitions, those of the modules every program opens and those it reads in, never from the program that reads it in.

<details>
<summary>Examples</summary>

With `m.tn` in the same directory:

```
# m.tn
keep = 2
(def (step n:num) n * keep)
(def (twice n:num) (step n))
(print "m runs")
```

```
(import m "m.tn")
(import m "m.tn")
(print (twice 3))       # m runs, then 6: the second import only opens m again
```

```
(import @qualified m "m.tn")
(print (m.twice 3))     # m runs, then 6
```

There `(print (twice 3))` is the error `unknown name twice; twice is not opened: write m.twice`.

</details>

<details>
<summary>Details</summary>

**`import`**

- A file the directory does not have, or a name no source is registered as, is an error.
- The top-level statements of the imported file run as a sequence of their own (section 3.1).
- The language's modules, and the modules the host registers as open in every program, need no `import`: every program opens them.

**Library sources**

- A file with a `(crate ...)` or `(rust ...)` item is the source of a library ([The language's modules (std)](std.md#crates) section 1). It can write `extern`, `foreign`, `(rust ...)` and `(crate ...)`.
- How to write and use one: [Using Rust libraries: tenonc](tenonc.md).
- It must be registered before it can be imported: when `import` reads the file a registered source was read from, it reads it as that registered source (the registry reads these items, and the program skips them).
- `tenonc build` and `tenonc` first find all library sources the program imports (also through the files it imports), register each as a library with only declarations, under the name its imports give it, and then read the program ([How a host registers](host.md#tenonc-build) section 10.1).
- In a process you need a `tenon` built by `tenonc tenon` that registers these libraries ([How a host registers](host.md#tenonc-tenon) section 10.1); the Python module cannot do this yet.

**Sources and modules**

- Files do not write module declarations.
- The name an import gives is one part of a name, without `.`; the file's own name need not be one (`(import lib "my-lib.tn")`).
- The module name of a registered source is its registered name; an import of the file a registered source was read from gives that name.
- A name is one source, and a source one name: two files, a file and a registered source, or a file and the program cannot have one module name, and one file is not imported under two names. This holds across the whole program: a file another module imports is imported under the name that module gives it.
- The program being run is module `program`, whatever its file is named: `prog.tn` and `list.tn` both define `program.f`, and `list.tn` is no second module `list`. Source text given directly by the caller is module `program` too.

**Opening**

- std's `f64` is not opened and needs an `import` ([The language's modules (std)](std.md#f64) section 8).
- So `none` and `some` are visible in every program: a `none` the program defines itself (`(def (none) 3)`) is a second one, and `none` without a module is then ambiguous.
- To use the modules an imported file opens, import them yourself; the same file is read only once.
- A registered source opens only the modules its own library and the libraries installed before it open, never those of a library installed after it (a host's) or those a program opens. So a host that opens a module declaring `a`, as a foreign type, a type definition or a trait, leaves std's `a` a type variable. A source a program imports by file opens what every program opens.

**Junctions and conversions follow what is read in, not what is open**

- At a junction in module `M`, only these `@junction` and `@convert` definitions are used:
  - those of `M` itself;
  - those of the modules every program opens;
  - those of the modules `M` reads in (by `import`, `@qualified` included, together with what they read in in turn).
- The definitions of the modules that read in `M` are not used. So a module's junctions are chosen when it is read in, and nothing the program that reads it in writes about junctions changes them.
- The program's junction definitions act only in the program's own statements and function bodies.
- The body of an `@inline` function is expanded at the call site, and its junctions are chosen by the module of the call.
- When a function of another module is redefined by its full name (section 5), the new body chooses by the module that wrote it ([Evaluation](evaluation.md#junctions) section 3).

**Errors**

- `import cycle: a.tn -> b.tn -> a.tn` (it lists the files on the cycle)
- `import regexp "regexp.tn": it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it`: a library source imported without being registered
- `import "m.tn": an import names the module it reads: (import NAME "m.tn")`
- `import a.b: a.b is not a module name`
- `import m "nowhere.tn": no file nowhere.tn`
- `import nosuch: no source is registered as nosuch; a file is imported as (import nosuch "PATH")`
- `import list: every program opens list`
- `module foo is read from a/foo.tn and from b/foo.tn`: two different sources under one module name (with a registered source, its name: `module f64 is read from f64 and from sub/f64.tn`; with the program: `module program is read from the program and from m.tn`)
- `module n is read from m.tn, which is module m`: one file under two names
- `import p "plain.tn": the file is the source registered as plain`: a registered source's file under another name
- `none is ambiguous: program.none and opt.none are both visible; write one of them`

</details>

<a id="module-statements"></a>
### 3.1 Statements in an imported module

The top-level statements of an imported module are **a sequence of their own** and do not join the sequence of the program that imports it.

- They run once, at the place of the import, in the order written; importing again in the same program does not run them again.
- `print` writes, `assert` checks, and global variables are defined and assigned as usual, at that time, like any other statement.
- The sequence starts with no previous step's output, like the start of a program ([Evaluation](evaluation.md#top-level) section 6), and the values its statements give are not given to the program that imports it.
- `(import ...)` is, like an assignment, a step with no value: the value it receives is passed on unchanged ([Evaluation](evaluation.md#passing) section 2).
  ```
  7
  (import m "m.tn")
  inc              # gets 7, whatever the statements of m.tn give
  ```

<details>
<summary>Details</summary>

**When they run**

- A `@qualified` import runs them too.
- Nested imports are the same: a module imported by an imported module runs its own sequence at the place of that `import`.

**The module's own sequence**

- It is checked when the module is read in; an error names the imported file and the module.
- The values its statements give pass on only within this sequence: they are not the program's value either.
- Its top-level local variables (the `x` bound by `x = 2 |> (print "a")`) are also only in this sequence; the program that imports it cannot read them.

**In the program that imports it**

- A program with only `(import m "m.tn")` has no value.

**Warnings**

Warnings about this sequence belong to the module, whatever the program that imports it writes ([Checks and warnings](errors.md#pipeline-warnings) section 3.2):

- `module m: 2 does not read the previous step's output, which is dropped`: a step drops a value.
- `module m: 5 gives a value nobody reads`: the sequence gives a value at the end and no later step reads it. Also when only `print`, `assert` or assignments that do not read it follow; these steps with no value report nothing themselves.
- Global variables the module defines but nobody reads, and `def`s that are not used, give no warning: they are for the program that imports it ([Checks and warnings](errors.md#library-warnings) section 3.1).

**Errors**

- `m.tn: add gives num->num->num here, where double takes n:num (module m starts with no previous output)`

</details>

<a id="lookup"></a>
## 4. Name lookup: names without a module and full names

A name without a module is looked up in every visible module; a full name only in its own module.

- A name without a module is looked up in this module and the open modules; this module has no priority.
- When only one module has the name, it is that one. When several do, it is an error, and the full name must be written. The conflict is reported only when the name is used; opening two modules with members of the same name is not an error.
- A full name `M.n` is looked up only in `M`. `M` must have been read in, but need not be open.
- Local names, such as parameters and local variables, cannot have the same name as a visible global name, so they never conflict with one.

<details>
<summary>Examples</summary>

With the `m.tn` of section 3:

```
(import m "m.tn")
(def (twice n:num) n + n)
(print (twice 3))       # error: twice is ambiguous: program.twice and m.twice are both visible; write one of them
```

(`(print (program.twice 3) (m.twice 3))` instead writes `m runs`, then `6 6`.)

</details>

<details>
<summary>Details</summary>

- A local name cannot contain `.`.

**Errors**

- `index is ambiguous: program.index and list.index are both visible; write one of them`: the program defines its own `index` and writes `index` without a module
- `a local name has no '.': a.b`
- `no module lst; did you mean list?`; `list has no indx; did you mean list.index?`
- `unknown name step; step is not opened: write m.step`: a module that is read in but not open has the name (imported with `@qualified`, or imported by another module)
- `unknown name NAME; NAME is M.NAME, which this program does not import: (import M)`: a module the host registers, which the program does not import, has the name

</details>

<a id="define-in-module"></a>
## 5. Defining and redefining names of other modules

A definition without a module always belongs to this module; a full name redefines a name of another module.

- `(def (n) ...)` and `n = VALUE` without a module always define `n` of **this module**, even when an open module also has `n`. Then both exist, and writing `n` without a module afterwards is ambiguous.
- When this module already has `n`, it is a redefinition ([Function definitions](functions.md#redefinition-recursion) section 6, [Variables and scope](variables.md#top-level-definitions) section 7).
- To redefine a name of another module, write the full name. A program that imports `m.tn`, which defines `keep` and `(def (step n:num) ...)`, writes:
  ```
  (def (m.step n:num) n * m.keep)
  m.keep = 5
  ```
- The rules are the same as for a redefinition in this module. A name the other module does not have cannot be created this way.

<details>
<summary>Examples</summary>

With the `m.tn` of section 3:

```
(import m "m.tn")
(def (m.step n:num) n * m.keep + 1)
m.keep = 5
(print (twice 3))       # m runs, then 16: twice, in m, calls the new m.step
```

</details>

<details>
<summary>Details</summary>

- The rules of a redefinition:
  - the signature or the kind of value does not change;
  - it is replaced in place;
  - binding is late: calls inside that module also take the new definition.
- Builtin functions cannot be redefined, by their full names either. Without a module, a `def` or global variable with a builtin function's name is a name of this module (section 4); parameters and local variables cannot take it. The words of the language (`def`, `case`, `type`, ...) are no names ([Lexical structure and syntax](syntax.md#lexical) section 1).

**Errors**

- `list has no foo: a program defines new names only in its own module`
- `def (list.index i l): list.index is a built-in function`: redefining a builtin function
- `def (case): case is a word of the language`: a word of the language as a name

</details>

<a id="printing-names"></a>
## 6. Printing names

**Printing** uses the shortest form of a name that reads back as the same thing.

- The short name when the name's module is visible and no other visible module has this name; otherwise the full name. So `index`, but `list.index` and `program.index` when the program defines its own `index`.
- Type definition names are the same: the short name only where the type definition's module is visible (this module or an opened one) and no other visible module has a type definition of that name; otherwise the full name. This holds also for a type from a module the program never reads in, as an `extern` of an opened module may give one (`signs.sign`), and for one read in only by `@qualified` or by another module. Foreign type names follow the same rule, counting type definitions, traits and foreign types alike: `tally`, but `toy.tally` where toy is read in by `@qualified`, and `program.num`, `num.num` where the program defines its own `num`. Outside any program (a message of a tool that reads none), every type name is short.
- Operator names are the same: `a + b`, and `a ops.<+> b` where `ops` is read in by `@qualified`.
- Calls of operators are parenthesized by the declarations visible where they are printed ([Lexical structure and syntax](syntax.md#fixity) section 7).
- The head of a definition follows the definition rules: a name not of this module is written in full (`(def (m.step n) ...)`).

<a id="registered-only"></a>
## 7. Items only registered sources can write: extern; operator names and declarations

Only registered sources write `extern`; operator names and their declarations are open to every source.

- `extern` can only be written in the sources the language and the host register (also library sources, once registered, section 3).
- Junctions and conversions are ordinary `def`s (`@junction`, `@convert`), and any source can write them ([Function definitions](functions.md#junction-defs) section 10).
- Operator names ([Lexical structure and syntax](syntax.md#lexical) section 1) are names: registered sources and programs can both use them as the names of `extern`s, trait methods and `def`s (`(def @inline (> x y) y < x)`, `(def (+. a b) ...)`), each after its module's declaration of it ([Lexical structure and syntax](syntax.md#fixity) section 7). They are looked up, defined and redefined by the general rules (sections 4 and 5).
- These functions are only written infix or prefix ([Lexical structure and syntax](syntax.md#precedence) section 5). They have no last parameter: a call writes all operands.
- `(infix ...)` and `(prefix ...)` can be written by both registered sources and programs. They apply to the module that writes them and to the sources that open that module, and take effect only after they are written ([Lexical structure and syntax](syntax.md#fixity) section 7).

<details>
<summary>Details</summary>

**`extern`**

- An `extern` whose name is no Rust name, such as an operator name, must write `@rust PATH`: `(rust MODULE)` cannot give a default path.
- A name that is a Rust keyword is written in the default path as a raw identifier: `(extern (yield s:sym) sym)` under `(rust crate::toy)` is at `crate::toy::r#yield`; the same holds for `impl` methods, `foreign` types and the methods of a trait with `@rust PATH`. `self`, `Self`, `super` and `crate` have no raw form, so such an item writes `@rust`.

**Operator names**

- By the general rules:
  - with the module, write `num.+`;
  - to redefine an operator of another module, write `(def (m.+. a b) ...)`;
  - a program cannot define its own `>`: that needs the program's declaration of `>`, and with `num`'s also visible that is the error `> is declared infix twice here: ...`. So an operator name without a module is never ambiguous.
- One module can have an infix function and a prefix function of the same name (`@prefix`, [Function definitions](functions.md#def) section 1). They are two functions; when the host registers the code of the prefix one, it writes `@prefix M.SYM`.

**Declaration items**

- `:browse M` of `tenon repl` lists the declaration items of module `M` in source order ([Interactive sessions](repl.md#commands) section 2).

**Errors**

- `extern declarations are only read from the sources the language and the host register`
- `extern @prefix !: ! is no Rust name: write @rust PATH`
- `extern self: self is a Rust keyword with no raw form r#self: write @rust PATH` (`foreign Self: ...` for a foreign type)

</details>
