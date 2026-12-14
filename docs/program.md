# Programs

How a program is made up, read in and run.

See also: [Evaluation](evaluation.md#top-level) section 6 for how top-level statements join into one sequence and what the program's value is; [Names and modules](modules.md#import) section 3 for `import` and modules; [Variables and scope](variables.md#top-level-definitions) section 7 for top-level definitions of global variables; [Interactive sessions](repl.md) for `tenon repl`.

<a id="program"></a>
## 1. Programs and top-level items

A **program** is a piece of source text made of top-level items, one item per line ([Lexical structure and syntax](syntax.md#lines) section 2), run once in order.

| Item | Meaning |
|---|---|
| `(def ...)` | a function ([Function definitions](functions.md)) |
| `(type ...)` | a type definition and its tags ([Sum types, case and type definitions](sums.md#type-definitions) section 2); later items are read after it |
| `(trait ...)`, `(impl ...)` | a trait and its methods, and impls ([Traits and impls](traits.md)); items after the trait are read after it |
| `(def @junction ...)`, `(def @convert ...)` | how a step's value is given to the next step; the core comes with no such definitions ([Function definitions](functions.md#junction-defs) section 10, [Evaluation](evaluation.md#junctions) section 3) |
| `(infix ...)`, `(prefix ...)`, `(literal ...)` | how an operator groups, the type of literals; in effect from there on ([Lexical structure and syntax](syntax.md#fixity) section 7, [Lexical structure and syntax](syntax.md#literals) section 8) |
| `NAME = VALUE`, `NAME:TYPE = VALUE` | **defines** the global variable `NAME` ([Variables and scope](variables.md#top-level-definitions) section 7) |
| `(import MODULE)` | reads in and opens a module ([Names and modules](modules.md#import) section 3) |
| a statement | any step or pipeline: `(print "hello world")`, `1 + 2`, `(1, 2) \|> (print "a")` |

- `import` can only be written at the top level; the module's own statements run there, as a sequence of their own ([Names and modules](modules.md#module-statements) section 3.1).
- A statement's value, whatever its type, is written by its type's `show`.
- The top-level statements join into one sequence that starts with no previous step's output. How each statement follows on from the value the previous one gives, and what the program's **result** is: [Evaluation](evaluation.md#top-level) section 6.

<details>
<summary>Details</summary>

**`import`**

- It is handled during parsing (it is not a runtime function).
- In the program's sequence it is a step with no value: it passes on the value it receives.

**Statements**

- Statements of imported modules are not in the program's sequence.

</details>

<a id="library"></a>
## 2. The program's libraries, the prelude and the host

Before its own items, a program reads its libraries and the prelude; both come from the libraries the host installs.

- Every program first reads in the modules that installed libraries register as open in every program, and opens them ([Names and modules](modules.md#import) section 3). This is the **prelude**.
- With std installed these are the language's modules `tenon-std/src/{opt,list,pipe,num,io,time}.tn`. They declare the builtin functions and also define `else` and `!= > >= && ||` ([Expressions](expressions.md#numeric-functions) sections 3 and 1); they define no junctions or conversions ([Evaluation](evaluation.md#junctions) section 3).
- The imports at the start of a program, with nothing read before them, are this program's libraries.
- The host is the program that uses this language. It:
  - registers its own **libraries**: modules in source text, `extern` declarations, foreign types, and the Rust code that implements them;
  - makes some of these modules open in every program and leaves the others for programs to `import`;
  - gives the program's source text, runs it, and reads its value.
- The language's own builtin functions, foreign types and modules (`std`) are also a library. A host that wants it installs it together with its own libraries, usually first; the core adds nothing else. For the Rust side, see [How a host registers](host.md).

<details>
<summary>Details</summary>

**The program's libraries**

- Libraries that have been read are cached in the process by file and text. A later program that starts with the same imports starts from this copy instead of reading them again.
- Like the definitions of other imported modules, their definitions get no "defined and never used" warning ([Checks and warnings](errors.md#library-warnings) section 3.1).

**The prelude**

- Its modules are read in the order of libraries and registration, each in its own module; a module another one imports is read at that import at the latest.

**The host**

- When no library provides some form, it is an error only when it is used: writing `X?`, `[X]`, a literal with no binding, or giving a value to be written out with no `@display` trait is a check error ([How a host registers](host.md#missing-hooks) section 5.1).

</details>

<a id="run-api"></a>
## 3. Running

A program is read in and checked; after the check passes it runs once from top to bottom.

- Check errors and runtime failures both end this run ([Checks and warnings](errors.md)); warnings do not.
- The program's value is written by its type's `show`, and `print` writes as usual.
- A program is read in module `program`, whether the caller gives it or it is read from a file, whatever the file's name ([Names and modules](modules.md#import) section 3).
- The files it imports are named by their paths from the directory of its file (`tenon FILE`, `Program::in_dir`), or from the current directory for text the caller gives (`tenon -e`, `tenon -`, `Program::new`).

**Run settings** are given by the run entry point (Rust's `Options`, [How a host registers](host.md) section 6):

| Setting | Default |
|---|---|
| the largest number of nested calls at run time ([Function definitions](functions.md#redefinition-recursion) section 6) | 2000 |
| the output, where `print` writes | the output of the run that started it; stderr at the outermost level; stderr for the command `tenon` |

- Global variables are not given by the run entry point. To set a variable, the caller writes `NAME = VALUE` in the program's source (the full name for another module's variable).

For a program read in and run item by item (`tenon repl`), see [Interactive sessions](repl.md).

<details>
<summary>Details</summary>

**Global variables**

- By [Variables and scope](variables.md#top-level-definitions) section 7 `NAME = VALUE` replaces the original definition in its place, and the type must be the same.
- A program compiled to Rust ([How a host registers](host.md) section 6) is read in and checked at compile time, and its source no longer changes at run time. Instead the generated `Settings` gives a value to global variables whose type's carrier is `word`, `float` or `str` (`set_word`, `set_float`, `set_str`):
  - the value takes the place of the right side at that variable's definition, and the right side is not evaluated;
  - the result is the same as writing `NAME = literal` in the source.

</details>

<a id="command"></a>
## 4. The command `tenon`

`tenon` runs one program with std installed, or starts an interactive session.

| Command line | The program |
|---|---|
| `tenon FILE.tn` | the text of the file |
| `tenon -e SOURCE` | `SOURCE` |
| `tenon -` | the text read from stdin, to its end |
| `tenon repl` | one that grows item by item ([Interactive sessions](repl.md)) |

- The program's value is written to stdout, a text as it is; a program without a value writes nothing there.
- Warnings (`warning: ...`), the error (`error: ...`) and what `print` writes go to stderr.
- Where nothing reads stdout any more (`tenon prog.tn | head -1`), the value is dropped without a message, and the exit status is what it is otherwise.
- Any other failure to write to stdout (a full disk) is `error: cannot write to stdout: ` and the system's reason, with exit status 1.
- What cannot be written to stderr is dropped: the program goes on, and its value and exit status are what they are otherwise.
- `tenon repl` ends at a failed write to stdout, with the exit status these rules give.

| Exit status | When |
|---|---|
| 0 | the program ran to its end, with warnings or not; a session ended |
| 1 | the program could not be read, a check error, a runtime failure, stdout that cannot be written |
| 2 | any other command line |

<details>
<summary>Details</summary>

- A host's command takes the same arguments with its own libraries installed ([How a host registers](host.md) section 6).

**Errors**

- `cannot read no-such.tn: entity not found`, `cannot read stdin: invalid data`: the source cannot be read, or is no UTF-8 text
- `usage: tenon FILE.tn | tenon -e SOURCE | tenon - | tenon repl`: any other command line, written without `error: `

</details>
