# Interactive sessions

See also: [Programs](program.md); [How a host registers](host.md) section 6 for the Rust side, `Session`.

`tenon repl` shows the value of each item you enter. A host's command works the same (`NAME repl`, `shell::main`); the command line only reads lines and writes output.

<a id="session"></a>
## 1. A session is a program that grows item by item

A session is one program in module `program`; each item you enter is its next item, read, checked and run once at that time ([Programs](program.md#program) section 1).

- Earlier items are not checked or run again. The functions, global variables and top-level local variables they defined all stay.
- A statement continues from the value the previous statement gave or passed on, like one top-level sequence in a file ([Evaluation](evaluation.md#top-level) section 6): enter `20`, then `inc`, and you get 21 (when a junction hands the value to `inc`). After a value `inc` does not take, such as `"a"`, it is an error; `:t inc` writes its type whatever came before (section 2).
- Each item is a source text of its own, so it may define a name an earlier item defined. The lines between `:{` and `:}` are one source text, in which a name is defined once ([Programs](program.md#define-once) section 1.1).
- Redefining a `def` replaces it in place, as in [Function definitions](functions.md#redefinition-recursion) section 6 (the signature must be the same); functions defined earlier call the new definition from then on.
- `NAME = VALUE` or `NAME:TYPE = VALUE` with a new name defines a global variable ([Variables and scope](variables.md#top-level-definitions) section 7).
- **Errors leave nothing behind**: after an item with a read or check error or a runtime failure (`assert`, recursion depth, a library function's failure), the program, the values of global variables and top-level local variables, and the previous statement's value all go back to what they were before the item.
- An error is written with its position as in a file, the path `<repl>` and the lines counted from the item's first line: `<repl>:1:2: unknown name nosuch`; the expression of `:t EXPR` counts its columns from the start of the line, `:t` included. An item `:replay` reads is `<repl>` too, and a file `:load` reads is named by its path ([Checks and warnings](errors.md#positions) section 0).

**How values are written**

| Value | Written |
|---|---|
| most values | by the `show` of their type, like the program's value ([Values, types and pipelines](pipeline.md#equality-printing) section 5) |
| text | with quotes: `"a"` (text inside lists, tuples and `X?` gets none) |
| function values, and values whose type holds one and has no `show` | as their type: `num->num`, `(num->num, num)` (not an error, unlike a file's program value) |
| items with no value (definitions, imports, assignments, statements whose steps give no value) | nothing |

<details>
<summary>Examples</summary>

```tenon
(def @junction (apply step x) (step x))
(def (inc n:num) n + 1)
20                                    # 20
inc                                   # 21
x = 5
(assert 0 "no") |> x = 9              # error: no
x                                     # 5
(def (twice n:num) (inc (inc n)))
(twice 1)                             # 3
(def (inc n:num) n + 10)
(twice 1)                             # 21
"a"                                   # "a"
```

- `inc` continues from 20; the failed item leaves `x` at 5; `twice`, defined earlier, calls the new `inc`.

</details>

<details>
<summary>Details</summary>

- Only new items are checked: the new `def`s (with the group read together in the same block), the new statements and what they use. Types are inferred further from the types earlier statements were checked to have.
- An item decides the types of the variables it binds, since it runs before the later ones are read: `1 |> t = empty` and `g:_->_ = id` report `t holds [a]: a variable later items can read holds a value of one type, which the item that binds it decides: write t:TYPE`; `1 |> t:[num] = empty` writes it.
- A variable bound only in a branch or an argument is not left for the later items.
  - The name bound in a branch of `case`, in whatever form, is still a variable's name there ([Sum types, case and type definitions](sums.md#case) section 4): `(y 1)` is the error that a value variable takes no arguments, and reading `y` the error that it may be unbound.
- Each item is one run: each library's `on_start` is called before it, and nested calls use the default depth of 2000 ([Programs](program.md#run-api) section 3).

**Redefinition**

- `@inline`, `@junction` and `@convert` definitions have no late binding: a new definition affects only items read afterwards; earlier items keep the original (the expanded body, the chosen junction). So it is with a module loaded again after `@export` was written on one of its definitions: the items after `:reload` may use it.
- `NAME = VALUE` for a variable already defined (the program's own, or another module's by full name, `toy.limit = 5`) is an assignment run at this point; its type must be the definition's. (The item that defined it has already run and stays as it was.)

**Errors**

- A value whose type has no `show` is an error of the item: `the session writes its value: color has no show: write (impl (show color) ...)`.
- What the item already wrote to the output (by `print`) is not taken back.

**Warnings** follow [Checks and warnings](errors.md#warnings) section 3, except two kinds that mean nothing here:

- defined but never used (`(def (f) ...) is never used`, `x is defined and never read`);
- dropping the previous step's value in the program's own sequence (`does not read the previous step's output, which is dropped`).

Those in `def` bodies and in statements of imported modules are reported as usual.

**Recorded text**

- The session records the text of each item read successfully (what `:save` writes out); this grows with the number of such items and is only text.

</details>

<a id="commands"></a>
## 2. Commands

A line starting with `:` is a command, unless an item is unfinished; a command is one line, and its output is plain text.

| Command | What it does |
|---|---|
| `:t EXPR` | The type of `EXPR` alone, without running it |
| `:i NAME` | What `NAME` is |
| `:browse [M]` | The contents of module `M` (the program's own module when not given) |
| `:load M` | Reads module `M`, like `(import M)`, again where it was read before |
| `:reload` | Reads the modules loaded by `:load` again, in order |
| `:show` | The program so far, for reading |
| `:save FILE` | Writes the items read successfully so far to `FILE` |
| `:replay FILE` | Reads the lines of `FILE` into the session as input |
| `:set time on`, `:set time off` | Whether to write the time used after each item (`time: 0.0012s`) |
| `:{` … `:}` | The lines in between are one block of source text: it may hold several items, comments and continuation lines starting with `\|>` |
| `:q`, `:quit` | Ends the session (end of input and Ctrl-D also end it) |
| `:help` | Lists the commands |

<details>
<summary>Details</summary>

- Any other command, or one without its argument, is an error: `unknown command or missing argument: :nosuch; :help lists the commands`.

**`:t EXPR`**

- There is no previous step's output at its start, and a function name written alone is its function value: `:t inc` writes `num->num`.
- It writes the type the check recorded on the node; type variables are written as signatures print them (`a` to `z`, then `a1`, ...): `:t pair` writes `a->b->(a, b)`.
- An impl needed for a type variable of that type is written after it as a signature writes its constraints ([Traits](traits.md#constraints) section 3): `:t show` writes `a->text where a: show`, `:t list.distinct` writes `[a]->[a] where a: eq`. What `EXPR` decides is decided: `:t (show 1)` writes `text`, `:t (list.distinct (list.one 1))` writes `[num]`. An impl needed for a type that is not in the type written is still an error, as are all other errors of the check (`:t (show (list.empty))`).
- Entered as a statement with no value before it, the same `EXPR` is an error (`show needs show for a type nothing tells: ...`): a statement runs, and every impl of a run is chosen before it ([Traits](traits.md#when) section 4); `:t` runs nothing.
- `EXPR` is a statement, not a definition, import, `NAME = VALUE` or `NAME:TYPE = VALUE` (`x = 3 is an item, not an expression`); one with no value is an error (`(print 1) gives no value`).

**`:i NAME`**

| `NAME` is | Written |
|---|---|
| a function defined by `def` | its module, the comment lines just above it in the source, its signature (a comment line) and its definition |
| a builtin function | its module, description and declaration |
| a tag, a method of a trait | its module, the type or trait it belongs to and its signature (a comment line) |
| a field read, `.FIELD` or `.TYPE.FIELD`, with its type where several types have it | the module of its type and its signature (a comment line) |
| a global variable | its module, the comment lines just above its definition and `NAME:TYPE = VALUE` |
| a top-level local variable | its type and value |
| a top-level function variable | its type |
| a type (a type definition or a foreign type), a trait | its module, the comment lines just above it in the source and the item that declares it; a trait's item has its methods |
| a `@junction` or `@convert` definition, which no call names | its module, the comment lines just above it in the source, its signature (a comment line) and its definition |
| a module read in | the comment its source starts with (with a blank line after it), where it was read from and how the program reads it |

- A name that means several things writes each of them, in this order: the program's variable or function, then types and traits, then `@junction` and `@convert` definitions, then the module. A name in several visible modules writes each, where a program must write the full name ([Names and modules](modules.md#lookup) section 4) or the types choose among its functions ([Evaluation](evaluation.md#by-types) section 3.7).
- How the program reads a module is its import (`(import std.f64)`, `(import @qualified lib.util)`), `# every program opens it`, or `# imported by a, b` for one only other modules import.
- `NAME` is written as the program writes it: `map` or `list.map`, and `@prefix -` for an operator written before its operand.
- Names are found as in the program: a name of a module not opened is written with its module (`util.color`, `lib.util.color`), and a module by its name or the end of it (`util`, `lib.util`), also after `:browse`. One written by the end of its name is told whole: `util is the module lib.util`.
- A name that means nothing here is an error: `unknown name nosuch`; `unknown name stats; stats is a module this program does not import: (import stats)`.

```text
> # What a lamp shows.
> (type num <dark | lit>)
> :i num
num is a built-in function of module std.num
# The number x as a num.
(extern @pure (num.num x:a) num where a: number)
num is a type of module program
# What a lamp shows.
(type num <dark | lit>)
num is a type of module std.num
# Integers from -2^63 to 2^63 - 1, two's complement.
(foreign num word)
num is a module
# The module std.num: ...
# read from the registered source num: the language
# every program opens it
```

**`:browse [M]`** writes the foreign types, the operator and literal declarations (in source order), builtin functions, types, traits and impls of `M`, the rules of tuples for the traits it declares (a comment line each), the signatures of its `def`s (`# defined by def:`), then its variables (`# variables:`, one `M.NAME:TYPE` per line). A module not read in is an error: `no module nosuch`.

**`:load M`**

- `M` is a module's name, as an import writes it ([Names and modules](modules.md#import) section 3): a session counts the paths of files from the current directory, so `:load lib.util` reads `lib/util.tn`. Without `M` it is an error.
- A file already read is read again: `def`s and the methods of `impl`s are replaced in place and statements run again. Its types, traits and declarations written alike are the ones the session has, and values of them go on; one written otherwise, or an `impl` whose methods need more than before, is an error, and the session stays as it was ([Names and modules](modules.md#define-in-module) section 5). A registered source is not read again: `:load` of one is `(import M)`, an error for a module every program opens (`import list: every program opens list`).

**`:show`**

- The types of variables are written as they were entered, or left out where they were.
- The library imports at the start of the program come first, then operator and literal declarations, then types, traits and impls, then the other items in the order read, one per line; a `def` has its signature comment on the line before it.
- Each function is listed once, with its last definition, at the position of its first definition.
- A field is written with its type where the fields written with it do not tell the type alone among all the types of the program ([Sum types, case and type definitions](sums.md#fields) section 8), so a type defined after it with the field too does not change how it reads back.
- A statement is written on one line, its steps joined in order into one pipeline. A first step that binds a top-level local variable is put in parentheses: `(a = 3)`, since `a = 3` would define a global variable.
- Reading the result back need not run like the session; to reproduce a session, use `:save`.

**`:save FILE`**

- Items are written in the order entered, as they were entered:
  - text whose lines, read back line by line, are still one item is written as is;
  - otherwise (several items read by `:{` … `:}`, continuation lines starting with `|>`) it is written between `:{` and `:}`;
  - `:load M` is written as `:load M`, and reading back reads that module again (its file found from the current directory at read-back time).
- Items with errors and commands that do not change the session (`:t`, `:show` and so on) are not written.
- A file that cannot be written is an error: `cannot write no/such/dir/x: entity not found`.
- Read it back with `:replay FILE` and go on entering, or with `tenon repl < FILE` up to the end of input. Items run one by one and give the same session, when the files loaded by `:load` have not changed.

**`:replay FILE`**

- `FILE` is found relative to the current directory; its lines are input, as if read from stdin: each line is written after its prompt.
- Commands run as usual; a `:load` in it finds its file from the current directory.
- An item with an error leaves nothing, and reading goes on with the next line.
- Read-back ends at the end of the file or at `:q` (which does not end the session); an unfinished item is dropped, then input continues.
- Items read in are recorded as usual: `:save` writes them, not the `:replay` line.
- A `:replay` inside the file is followed; `:replay` of a file that is being read back is an error (`again.txt is being replayed already`), and so is a file that cannot be read (`cannot read no-such: entity not found`).

</details>

<a id="input"></a>
## 3. Input and output

The prompt is `> `; the session reads more lines while an item is unfinished, and writes values and messages to two streams.

- **Continuation lines**: the next line is read too, with the prompt `  .. `, when a parenthesis is not closed (strings and `#` comments are skipped), a string in three quotes is not closed, or the last line ends with `|>`. A continuation line starting with `|>` cannot be known in advance; write it inside `:{ :}`.
- **On a terminal** there is line editing (the feature `repl` of `tenon-lang`, which `tenon-std` turns on by default for the bin `tenon`).
- **When stdin is not a terminal** (or without the feature `repl`), stdin is read line by line, and each line is first written out after its prompt, so the output reads as the session (`tenon repl < session.txt`; tests feed input this way). An item unfinished at the end of the input is dropped. Input that is no UTF-8 text ends the session with the error `cannot read stdin: invalid data`.

| Output | Stream |
|---|---|
| values and command output | stdout |
| warnings (`warning: `) and errors (`<repl>:LINE:COL: MESSAGE`, or the message alone with no position) | stderr |
| the program's output (what `print` writes) | stderr |

<details>
<summary>Details</summary>

**Line editing**

- History is kept in `~/.tenon_history`.
- Tab completes commands and the names the program sees, as the program writes them, fields with their `.`.

**Ctrl-C**

| When | With line editing | Without (stdin read line by line) |
|---|---|---|
| at the prompt | drops the item being entered (a `:{` block too); the session goes on | ends the process |
| while an item runs | ends the process, and so the session | ends the process |

- The core has no way to interrupt a run. For a time limit, a library reads a global variable set before running (the toy host's `toy.time_limit`).

</details>
