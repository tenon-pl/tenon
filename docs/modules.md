# Names and modules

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
- A builtin function's parameters and result come from the signature of its `extern` declaration, in the source its module registers (section 2; [The standard library (std)](std.md#declarations) section 1). How a value is given to it comes from the junction rules ([Evaluation](evaluation.md#junctions) section 3).
- The signature of a function defined by `def` is inferred from its body ([Function definitions](functions.md)).

**Operands**

- Operands are read by the parameter types of the operator's function ([Function definitions](functions.md#params) section 2):
  - the argument of a value parameter is a global variable, a value variable or value parameter, a call (including a `def`'s), a pipeline in parentheses, a literal, or a function variable or function parameter (its last parameter filled in with the previous step's output);
  - the operand after `&&` or `||` is the argument of a function parameter: one step, which reads the value of the step it is in.
- The check gives the types: both sides of `==`, `<`, `+`, `- * / %` are values of one type, which must have `eq`, `ord`, `plus`, `arith`; `!`, `&&`, `||` need `num`.

**Scopes and repeated names**

- Functions do not create scopes. The exceptions are a call that is one run of a function (a `def` without `@inline`, [Function definitions](functions.md#inline) section 4) and a builtin function whose host code opens one ([Variables and scope](variables.md#global-scope) section 1).
- There are no exceptions to the rule on repeated names: the switch of a function is a variable with another name ([Variables and scope](variables.md#switches) section 4).

</details>

<a id="modules"></a>
## 2. Modules and full names

Each function and each global variable belongs to a **module**, and its full name is `module.name`: `std.list.index`, `std.num.inf`, `program.keep`, `dir.io.read`.

- A module's name is one name or several joined by `.` (`dir.io`, the file `dir/io.tn`, section 3). In a full name everything before the last `.` is the module and the last part is the name: `dir.io.read` is `read` of module `dir.io`. Names themselves never contain `.`.
- A name of several parts makes no submodule: `dir.io` and a module `dir` are two modules with nothing in common.
- A program may leave out the front of a module's name: `list.index` is `std.list.index`, and `sub.f` is `dir.sub.f`, where no other module it reads is meant by `list` or `sub` (section 4). Where this documentation says that the full name is written, a form so shortened will do.
- Module names are separate from function, variable and type names: `num` is both a type and the end of the module `std.num`, and `list.filter` is a function of module `std.list`.
- The name of a type definition also belongs to the module that defines it, and is looked up and printed by the same rules, but is separate from the names of functions and variables ([Sum types, case and type definitions](sums.md#type-definitions) section 2).
- The tags of a type definition are functions of its module.

| Module | Members | Registered by |
|---|---|---|
| `std.opt` | the type definition `(type @written "_?" @rust Option @default else (opt a) <none \| some: a>)` (`X?` is how it is written; for `@default` see [Sum types, case and type definitions](sums.md#default) section 7) and its tags `none` and `some`; the `@inline` definition `else` | std (`tenon-std/src/opt.tn`, read first among std's sources) |
| `std.list` | the foreign type `array` (`[X]` is how it is written), `filter`, `any`, `all`, `empty`, `length`, `index`, `distinct`, `map`, `flat_map`, `filter_map`, `one`, `concat`, `push`, and the literal item of `[a, b]` | std (`tenon-std/src/list.tn`) |
| `std.pipe` | `id`, `union`, `first`, `same` | std (`tenon-std/src/pipe.tn`) |
| `std.flow` | the `@junction` `apply`, which hands a step the value as it is | std (`tenon-std/src/flow.tn`) |
| `std.num` | the foreign types `num`, `f64`, `u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32` and `f32`, and the literal items of numbers; the traits `eq`, `ord`, `plus`, `arith` and their methods `==`, `<`, `<=`, `+`, `- * / %` and prefix `-`, the trait `bitwise` and its methods `& \| ^ << >>` and prefix `~`, and the trait `number`; `if`; the `@inline` definitions `!= > >= && \|\|`; the `extern`s `inf`, `nan`, `!`, `div`, the conversions named by the number types (`num`, `u8`, ..., `f32`) and those of suffixed literals (`u8_literal`, ...); the operator declaration items (operators are only written infix or prefix and are not called by name; with the module, write `a num.+ b`) | std (`tenon-std/src/num.tn`) |
| `std.io` | the foreign type `text` and the literal item of strings with its conversion `of_literal`; `print`, `assert`, the trait `show` and its method `show` | std (`tenon-std/src/io.tn`) |
| `std.result` | the type definition `(type @rust Result (result a e) <ok: a \| err: e>)` and its tags `ok` and `err`, `must`, `check` | std (`tenon-std/src/result.tn`) |
| `std.f64` | `round`, `floor`, `ceil` | std (`tenon-std/src/f64.tn`); not opened in every program: read in by `import` |
| `std.text` | `length`, `split`, `join`, `find`, `slice` | std (`tenon-std/src/text.tn`); not opened in every program: read in by `import` |
| `std.dict` | the foreign type `dict`, `of`, `get`, `put`, `remove`, `length`, `entries`, `keys`, `values` | std (`tenon-std/src/dict.tn`); not opened in every program: read in by `import` |
| `std.sys` | `read`, `write`, `append`, `stdin`, `args` | the library `std.sys` (`tenon-std/src/sys.tn`), where the host installs it; read in by `import` |
| host modules | what the sources the host registers declare and define | the host (registered as open in every program, or read in by `import`, [Programs](program.md#library) section 2) |

<a id="import"></a>
## 3. import, sources and modules, opening

`import` reads another source in as a module: a file is the module its path names, a registered source the module its registration names; opening decides whose names are visible without a module.

- `(import M)` reads in the module `M`: the source the host registers as `M`, or the file whose path `M` names, its parts the directories and the last part the file's name without `.tn` (`(import dir.io)` reads `dir/io.tn`). `M` is the module's whole name: `(import std.text)` reads std's `text`, and `(import text)` only a file `text.tn`. When a source and a file have the name it is an error. An import is written only at the top level and is handled during parsing; it is not a runtime function.
- Paths are counted from the directory of the main program's file, whichever file writes the import, so one file has one name in the whole program. A program given as text (`tenon -e`, `tenon -`, `tenon repl`, `Program::new`) counts from the current directory; a host that reads a program's file gives its directory with `Program::in_dir`.
- Each part of the path is a name: not a word of the language, no `-` or other character outside letters, digits and `_`, not starting with a digit, and no `.` in a directory's or the file's name but that of `.tn`. A file whose path is no module's name, or that lies outside the program's directory (`../x.tn`), cannot be imported.
- The items of the imported source are read in at the place of the import: definitions are registered as usual, and top-level statements run there once (section 3.1). Within one program a source is imported only once; writing the import again only opens it here as well. Where it is open already, the import changes nothing, in a registered source too: a source sees the names of every module one of its imports opens, each once, with `@qualified` imports of it before or after.
- An import reads the source in and opens it; with `@qualified` (`(import @qualified M)`) it only reads it in, and its names are then written with their module.
- One source is one module, and the statement that defines a module's name decides it: a file's module is its path (`dir/io.tn` is module `dir.io`, and names itself `dir.io` too); a registered source's module is the name of its library and then its own (`std.text`, `toy.sym`), and the library's name alone for the source named as the library (`toy`); the program being run is module `program`.
- Every program opens `std.opt`, `std.list`, `std.pipe`, `std.flow`, `std.num`, `std.io`, `std.result` and the modules the host declares open in every program; they need no `import`. A file a program imports opens the same.
- **`(import @qualified M)` of a module every program opens closes it** in the source that writes it, and in no other: below it the names of `M`, its operators and its literals are not seen, and its junctions and conversions do not count in the whole text. So `(import @qualified std.flow)` leaves a file only the junctions it writes or imports. `(import M)` below opens it again, then as a module the source imports.
- A registered source opens nothing it does not import: it sees only the modules it imports itself.
- Opening applies only to the source that writes the `import`: the modules an imported file opens are not visible to the program that imports it.
- A `@junction` or a `@convert` definition counts only in the module it stands in. With `@export` it counts also in every module that opens that one: by an `(import M)` of its own, or because every program opens it.

<details>
<summary>Examples</summary>

With `m.tn` in the program's directory:

```text
# m.tn
keep = 2
(def (step n:num) n * keep)
(def (twice n:num) (step n))
(print "m runs")
```

```text
(import m)
(import m)
(print (twice 3))       # m runs, then 6: the second import only opens m again
```

```text
(import @qualified m)
(print (m.twice 3))     # m runs, then 6
```

There `(print (twice 3))` is the error `unknown name twice; twice is not opened: write m.twice`.

A file that gives its junctions to those that import it, and a program that does:

```text
# flow.tn
(def @export @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))
```

```text
(import flow)
(def (inc n:num) n + 1)
(print (1 |> inc))      # 2, by the apply of flow.tn
[1, 2] |> inc           # error: flow does not export its map
```

With `lib/a.tn` and `lib/b.tn`, where `a.tn` writes `(import lib.b)`: the paths are the program's, not counted from `lib/`.

</details>

<details>
<summary>Details</summary>

**`import`**

- A name no source is registered as and no file has is an error. Where a registered module's name ends so, the error names it whole.
- A path is spelled as the file system holds it, upper and lower case included, also where the file system ignores case: `(import Dir.io)` does not find `dir/io.tn`.
- A registered source imports registered sources only; files are not looked up for it. This, and that registered sources import each other in no cycle, is checked where the source is read: when the library is installed, or by the first import that reaches the source ([How a host registers](host.md#install) section 5).
- The top-level statements of the imported file run as a sequence of their own (section 3.1).
- std's modules, and the modules the host registers as open in every program, need no `import` in a program: every program opens them. A registered source imports the ones it uses.

**Library sources**

- A file with a `(crate ...)` or `(rust ...)` item is the source of a library ([The standard library (std)](std.md#crates) section 1). It can write `extern`, `foreign`, `(rust ...)` and `(crate ...)`.
- How to write and use one: [Using Rust libraries: tenonc](tenonc.md).
- It must be registered before it can be imported: when the file an import names is the file a registered source was read from, the import reads that registered source (the registry reads these items, and the program skips them), whose name must be the import's.
- `tenonc build` and `tenonc` first find all library sources the program imports (also through the files it imports), register each as a library with only declarations, under its path name, and then read the program ([How a host registers](host.md#tenonc-build) section 10.1).
- In a process you need a `tenon` built by `tenonc tenon` that registers these libraries ([How a host registers](host.md#tenonc-tenon) section 10.1); the Python module cannot do this yet.

**Sources and modules**

- Files do not write module declarations.
- A name is one source, and a source one name: a file and a registered source, or a file and the program, cannot have one module name. A file's path gives it one name in the whole program.
- The module name of a registered source is the one its library gives it; importing the file it was read from by another name is an error.
- The program being run is module `program`, whatever its file is named: `prog.tn` and `list.tn` both define `program.f`, and `list.tn` is no module `list`. Source text given directly by the caller is module `program` too.

**Opening**

- std's `std.f64`, `std.text` and `std.dict` are not opened and need an `import` ([The standard library (std)](std.md#f64) sections 7 to 9).
- So `none` and `some` are visible in every program: a `none` the program defines itself (`(def (none) 3)`) is a second one, which `none` without a module then names (section 4); std's is `opt.none`.
- To use the modules an imported file opens, import them yourself; the same file is read only once.
- A registered source opens only the modules it imports, never those every program opens or another library opens: std's own sources import `num` where they use it. So a host that opens a module declaring `a`, as a foreign type, a type definition or a trait, leaves std's `a` a type variable.
- The declarations of a registered source (`extern`, `foreign`, `type`, `trait`, `impl`) are read before its other items, with every module its imports open; the other items are read in order, and see a module from its import on.
- Registered sources cannot import each other in a cycle, as files cannot.

**Which junctions and conversions count in a module**

- At a junction in module `M`, only these `@junction` and `@convert` definitions are used:
  - those of `M` itself, with `@export` or without;
  - those with `@export` of the modules `M` opens: the ones its own text imports by `(import N)`, and the ones every program opens and `M` does not close, unless `M` is a registered source.
- Of two that fit a place equally well one of `M` itself goes first, then one of a module it imports, then one of a module every program opens ([Evaluation](evaluation.md#choosing) section 3.2).
- So these do not count in `M`:
  - one without `@export` of another module. Every module may write its own `apply`, and no importer sees it;
  - one of a module that `M` imports only with `@qualified`. With `(import @qualified N)` and `(import N)` both in the text, in either order, `N` is opened and its exported ones count;
  - one of a module that only the modules `M` imports import: where `M` imports `A` and `A` imports `B`, `M` writes `(import B)` to use those of `B`;
  - one of a module that imports `M`. So nothing the program that imports a module writes about junctions changes that module.
- `@export` goes with `@junction` or `@convert` only; every other definition of a module can be imported without it ([Function definitions](functions.md#junction-defs) section 10).
- Where none that counts fits, the error names one that would fit but does not count, where a module that `M` reads, itself or through others, has one; it says why that one does not count and what to write ([Checks and warnings](errors.md#types) section 1.4).
- They count in the whole text of `M`, wherever they and the imports stand in it; what stands above an import and what a definition's own body uses: [Function definitions](functions.md#redefinition-recursion) section 6.
- The body of an `@inline` function takes the junctions and conversions of the module that defines it, as any body does; the module of the call changes nothing.
- When a function of another module is redefined by its full name (section 5), the new body chooses by the module that wrote it ([Evaluation](evaluation.md#junctions) section 3).

**Errors**

- `/p/b.tn:1:9: import cycle: /p/a.tn -> /p/b.tn -> /p/a.tn`: a program in `/p` imports `a`, which imports `b`, which imports `a` (it lists the files on the cycle with their full paths, at the module name of the import that closes it; when a library is installed, `library NAME: import cycle: one -> two -> one`)
- `import regexp: it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it`: a library source imported without being registered
- `expected (import MODULE), @qualified after import: (import m "m.tn")`
- `import my-lib: a module's name is names joined by '.', and my-lib has '-'` (also `3d starts with a digit`, `case is a word of the language`, `it has an empty part`)
- `import nosuch: no source is registered as nosuch, and there is no file nosuch.tn`
- `import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`: a module of a library that this host leaves out ([How a host registers](host.md) section 2.1)
- `import text: no source is registered as text, and there is no file text.tn; an import writes the whole name of a module: (import std.text)`; for a module every program opens `...; every program opens std.list`
- `import x: no source is registered as x; a registered source imports only registered sources`
- `import std.list: every program opens std.list`: `(import std.list)` where the source has not closed it.
- `def (g n) takes @junction flow.apply, and the import at prog.tn:5:1 closes std.flow: write that import before this item`: a function read before an import below it, since a statement above that import calls it.
- `import std.f64: the source registered as std.f64 and the file std/f64.tn are both module std.f64`
- `import lib.plain: the file lib/plain.tn is the source registered as plain`: a registered source's file under another name
- `module program is read from the program and from program.tn`
- `module link is read from sub/b.tn, which is module sub.b`: one file by two paths (`link.tn` is a symbolic link to `sub/b.tn`)
- `none is ambiguous: opt.none and back.none are both visible; write one of them`: the program opens a module `back` that has its own `none`, and does not define one itself

</details>

<a id="module-statements"></a>
### 3.1 Statements in an imported module

The top-level statements of an imported module are **a sequence of their own** and do not join the sequence of the program that imports it.

- They run once, at the place of the import, in the order written; importing again in the same program does not run them again.
- `print` writes, `assert` checks, and global variables are defined and assigned as usual, at that time, like any other statement.
- The sequence starts with no previous step's output, like the start of a program ([Evaluation](evaluation.md#top-level) section 6), and the values its statements give are not given to the program that imports it.
- `(import ...)` is, like an assignment, a step with no value: the value it receives is passed on unchanged ([Evaluation](evaluation.md#passing) section 2).
  ```text
  7
  (import m)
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

- A program with only `(import m)` has no value.

**Warnings**

Warnings about this sequence belong to the module, whatever the program that imports it writes ([Checks and warnings](errors.md#pipeline-warnings) section 3.2):

- `module m: 2 does not read the previous step's output, which is dropped`: a step drops a value.
- `module m: 5 gives a value nobody reads`: the sequence gives a value at the end and no later step reads it. Also when only `print`, `assert` or assignments that do not read it follow; these steps with no value report nothing themselves.
- Global variables the module defines but nobody reads, and `def`s that are not used, give no warning: they are for the program that imports it ([Checks and warnings](errors.md#library-warnings) section 3.1).

**Errors**

- `m.tn: double takes n:num; add is num->num->num (module m starts with no previous output)`

</details>

<a id="lookup"></a>
## 4. Name lookup: names without a module and full names

A name without a module is looked up among the local names, then in this module, then in the open modules; a name with a module in the modules whose names end so.

- A name without a module is looked up in three places in turn, and the first that has it decides:
  1. the local names where it is written: parameters and local variables;
  2. this module;
  3. the open modules.
- So a name of this module hides the same name of an open module, and a local name hides the same name of this module and of the open ones. This holds for every kind of name: functions, global variables, tags, type definitions, traits and foreign types. The hidden one is written with its module.
- When this module does not have the name and several open modules do, it is an error, and the name must be written with its module. The conflict is reported only when the name is used; opening two modules with members of the same name is not an error.
- The one exception: where every one of those definitions is a function, a `def` or an `extern`, with the types of all its parameters written, the types at each use choose among them ([Evaluation](evaluation.md#by-types) section 3.7). This module never joins them, and a module read in by `@qualified` is not open. Where one of them is a function with a parameter of no written type, or some of them give no value and others give one, it is an error at the use that names them; any other kind of name (a global variable, a tag, a type, a trait, a method of a trait, an operator) stays ambiguous.
- A name with a module, `M.n`, is looked up in the modules whose name is `M` or ends in `.M`: `geo.step`, `a.geo.step` and `lib.a.geo.step` are all `step` of module `lib.a.geo`. They are looked for among this module itself, the open ones and those it imports with `@qualified`; those that only other modules import do not count, so what a file imports does not affect the names in the files that import it. Of the ones that have `n`:
  1. the module named exactly `M` is it;
  2. else this module;
  3. else the others; where several have `n`, the rule is that of a name without a module in several open modules: the types at each use choose one where they all are functions with the types of all their parameters written, else it is an error, and more of the module's name must be written.
- So nothing hides a full name. Where the lookup above finds none, it also names a module that only other modules import.
- This holds wherever a name can have a module: calls, variables and assignments, types, the type of a field, traits, also in `impl` and `where`, tags, also in patterns, operators (`a geo.<+> b`), redefinitions (section 5) and the commands of an interactive session.
- A parameter, or a name that a branch of `case` binds, may have any name of this module or of an open one, also that of its own `def`, and hides it where it is visible. The order of the items does not matter: after `n = 5`, or before it, `n` is the parameter in `(def (f n:num) n + program.n)` and `program.n` the global variable. A local variable bound by an assignment or a tuple binding may have the name of one of an open module only ([Variables and scope](variables.md#locals) section 5).
- An assignment without a module whose name is a global variable, by the lookup above, assigns that variable, also one of an open module. Otherwise it binds a local variable ([Variables and scope](variables.md#locals) section 5): so `map = 3` in a body is a local variable that hides `list.map`.
- Where a type is written only type definitions and foreign types are looked up, and where a trait is written only traits: a trait of this module does not hide a foreign type of an open module ([Traits and impls](traits.md#trait-names) section 1.1).
- A field read or changed, `.FIELD` or `(.FIELD = VALUE)`, is looked up among the types of this module, of the open modules and of every module this one imports, also with `@qualified`; where several of them have it, the check tells which it is of ([Sum types, case and type definitions](sums.md#fields) section 8). It conflicts with no other name.

<details>
<summary>Examples</summary>

With the `m.tn` of section 3:

```text
(import m)
(def (twice n:num) n)
(print (twice 3) (m.twice 3))   # m runs, then 3 6: twice is program.twice
(def (f step:num) step + 1)     # the parameter step hides m.step in the body
(def (h twice:num) (program.twice twice) + 1)   # and twice hides the program's own
(def (g n:num) keep = n |> (step 1))
(print (f 1) (h 1) (g 4) keep)  # 2 2 4 2: keep = n assigns m.keep in the run of g, which step reads
```

</details>

<details>
<summary>Details</summary>

- A local name cannot contain `.`.
- A `def` that the program reads after its use is still a name of this module at the use: `(print (index 2))` before `(def (index n:num) n + 1)` calls the program's `index`.
- A name a branch of `case` or a tuple binding binds is a local name like any other: `(case (some map) map none 0 o)` binds a local `map`.

**Errors**

- `shared is ambiguous: a.shared and b.shared are both visible; write one of them`: the program opens `a` and `b`, which both have `shared`, does not define its own, and writes `shared` without a module; one of them is not a function
- `length is list.length and m.length; m.length has a parameter with no written type (n), so the types do not choose between them: write the full name, or the type of n in m`: both are functions, and `m` defines `(def (length n) ...)`
- `say is m.say and n.say; m.say gives no value and the others one, so the types do not choose between them: write the full name`: `m` defines `(def (say x:num) (print x))`, `n` defines `(def (say x:text) x)`
- `index is a function and cannot be assigned: (index n:num) num`: `index = 3` in a body, the program defining its own `index`
- `a local name has no '.': a.b`
- `geo.origin is ambiguous: a.geo.origin and b.geo.origin are both visible; write one of them`: the program reads `lib.a.geo` and `lib.b.geo`, which both have a variable `origin`
- `no module lst; did you mean list?`; `list has no indx; did you mean list.index?`
- `no module f64; this program does not import std.f64: (import std.f64)`: a module the host registers
- `unknown name step; step is not opened: write m.step`: a module that is read in but not open has the name (imported with `@qualified`, or imported by another module)
- `unknown name read; read is sys.read, which this program does not import: (import std.sys)`: a module the host registers, which the program does not import, has the name

</details>

<a id="define-in-module"></a>
## 5. Defining and redefining names of other modules

A definition without a module always belongs to this module; a name with a module redefines one of another module.

- `(def (n) ...)` and `n = VALUE` without a module always define `n` of **this module**, even when an open module also has `n`. Then both exist, and `n` without a module names this module's (section 4).
- When this module already has `n` from an earlier source text, it is a redefinition; one source text defines a name once ([Programs](program.md#define-once) section 1.1). So the redefinitions of this section are those of a program for a module it imports, of a later item of a session, and of a module read again ([Function definitions](functions.md#redefinition-recursion) section 6, [Variables and scope](variables.md#top-level-definitions) section 7).
- A type, trait, operator declaration or `(literal ...)` item that this module already has is never redefined. Written again alike in a later source text, it is that item read again, and the module keeps the one it has, with the values and functions of it: a type with the same number of parameters, the same tags, what each carries, the same field names and attributes, in any order of its tags; a trait with the same methods, in the same order, with the same signatures; a declaration with the same grouping and level; a literal item that binds the same. Written otherwise, it is an error that names the change: `type account is defined again in module mm, and differently: it adds the tag closed`.
- An `impl` of the same trait for the same type that this module already has, written again in a later source text, replaces the bodies of its methods, as a `def` defined again does ([Function definitions](functions.md#redefinition-recursion) section 6): every call, also one read before it, runs the later body, and values made before go on. It writes `@structural` as before (else `(impl (show t)) is defined again in module program, and differently: it is @structural`), and each method of the trait, as any `impl` does; a method's body needs no more of the impl's type parameters than before (`def (bulk x) in (impl (sized (box a))): bulk is defined before as (bulk x:(box a)) num; a later definition replaces it only with the same signature, not (bulk x:(box a)) num where a: sized`). One that needs less keeps what it needed.
- This is how `:load` and `:reload` read a module again ([Interactive sessions](repl.md#commands) section 2).
- To redefine a name of another module, write it with its module, as much of the module's name as names one that has it (section 4); types do not choose. A program that imports `m.tn`, which defines `keep` and `(def (step n:num) ...)`, writes:
  ```text
  (def (m.step n:num) n * m.keep)
  m.keep = 5
  ```
- The rules are the same as for a redefinition in this module. A name the other module does not have cannot be created this way.

<details>
<summary>Examples</summary>

With the `m.tn` of section 3:

```text
(import m)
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
  - binding is late: calls inside that module also take the new definition;
  - a body may use a global variable of its own text defined later, as that of any `def` ([Function definitions](functions.md#redefinition-recursion) section 6): the definition of `m.step` may read a `k` whose `k = 5` is below it. A step before `k = 5` that calls it, also through a function of `m`, is an error: `(print (twice 3)) reads k before it is defined`.
- Builtin functions cannot be redefined, by their full names either. Without a module, a `def` or global variable with a builtin function's name is a name of this module (section 4), which hides the builtin function. The words of the language (`def`, `case`, `type`, ...) are no names ([Lexical structure and syntax](syntax.md#lexical) section 1).

**Errors**

- `list has no foo: a program defines new names only in its own module`
- `def (list.index i l): list.index is a built-in function`: redefining a builtin function
- `def (case): case is a word of the language`: a word of the language as a name

</details>

<a id="printing-names"></a>
## 6. Printing names

**Printing** uses the shortest form of a name that reads back as the same thing.

- The short name when the name written without a module names it by section 4; otherwise the name with its module, with as little of the module's name as names it there: `geo.step` for that of `lib.a.geo`, and `a.geo.step` where `lib.b.geo` has a `step` too. So `index`, and when the program defines its own `index`, `index` for it and `list.index` for std's. A `@junction` or `@convert` definition is not looked up by name, so its signature writes its short name: `@convert (one x:a) [a]` beside std's `list.one`. A function the types chose among several of one name ([Evaluation](evaluation.md#by-types) section 3.7) is written with its module, as the name alone names none of them: `(text.length x)`.
- Type definition names are the same: the short name only where the type definition's module is visible (this module or an opened one) and section 4 leaves no other module with a type definition of that name; otherwise with the module, as above. This holds also for a type from a module the program never reads in, as an `extern` of an opened module may give one (`signs.sign`), and for one read in only by `@qualified` or by another module. Foreign type names follow the same rule, counting type definitions, traits and foreign types alike: `tally`, but `toy.tally` where toy is read in by `@qualified`, and `num` for the program's own and `num.num` for std's where the program defines its own `num`. Outside any program (a message of a tool that reads none), every type name is short.
- A field read or changed is written `.FIELD`; where the fields written together there, looked up as in section 4, do not leave its type alone, with the type's name as above, whether the type was written or the check found it: `.person.name`, `.zoo.dog.name` ([Sum types, case and type definitions](sums.md#fields) section 8).
- Operator names are the same: `a + b`, and `a ops.<+> b` where `ops` is read in by `@qualified`.
- Calls of operators are parenthesized by the declarations visible where they are printed ([Lexical structure and syntax](syntax.md#fixity) section 7).
- The head of a definition follows the definition rules: a name not of this module is written with its module (`(def (m.step n) ...)`).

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
