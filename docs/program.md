# Programs

How a program is made up, read in and run: top-level items, the program's libraries and the prelude, what the host does, and run settings. For how top-level statements join into one sequence and what the program's value is, see [Evaluation](evaluation.md#top-level) section 6; for `import` and modules, see [Names and modules](modules.md#import) section 3; for top-level definitions of global variables, see [Variables and scope](variables.md#top-level-definitions) section 7.

<a id="program"></a>
## 1. Programs and top-level items

A **program** is a piece of source text made of top-level items, one item per line ([Lexical structure and syntax](syntax.md#lines) section 2), run once in order:

- Definitions: `(def ...)` ([Function definitions](functions.md)); `(type ...)`: a type alias and its tags ([Sum types, case and type aliases](sums.md#aliases) section 2), with later items read after it; `(trait ...)`, `(impl ...)`: a trait and its methods, and impls ([Traits and impls](traits.md)), with items after the trait read after it; `(def @junction ...)`, `(def @convert ...)`: how a step's value is given to the next step; the core comes with no such definitions ([Function definitions](functions.md#junction-defs) section 10, [Evaluation](evaluation.md#junctions) section 3); `NAME = VALUE`: **defines** the global variable `NAME` ([Variables and scope](variables.md#top-level-definitions) section 7).
- `(import "PATH")`: can only be written at the top level and is handled during parsing (it is not a runtime function); it reads in and opens a module, see [Names and modules](modules.md#import) section 3. For the program's sequence it is a step with no value that passes on the value it receives unchanged; the module's own statements run there, as a sequence of their own ([Names and modules](modules.md#module-statements) section 3.1).
- **Statements**: any step or pipeline (`(print "hello world")`, `1 + 2`, `(1, 2) |> (print "a")`); its value, whatever its type, is written by its type's `show`.

The top-level statements join into one sequence that starts with no previous step's output (statements of imported modules are not in this sequence); for how each statement follows on from the value the previous one gives and what the program's **result** is, see [Evaluation](evaluation.md#top-level) section 6.

<a id="library"></a>
## 2. The program's libraries, the prelude and the host

**The program's libraries**: the imports at the start of a program (with nothing read before them) are this program's libraries. Libraries that have been read are cached in the process by file and text, and a later program that starts with the same imports starts from this copy instead of reading them again. Like the definitions of other imported modules, definitions in libraries get no "defined and never used" warning ([Checks and warnings](errors.md#library-warnings) section 3.1).

**The prelude**: every program first reads in the modules that installed libraries register as open in every program (with std installed, the language's modules `tenon-std/src/{opt,list,pipe,num,io,time}.tn`), in the order of libraries and registration, each in its own module, and opens them ([Names and modules](modules.md#import) section 3). The language's modules declare the builtin functions and also define `else` and `!= > >=` ([Expressions](expressions.md#numeric-functions) sections 3 and 1); they define no junctions or conversions ([Evaluation](evaluation.md#junctions) section 3).

**The host** is the program that uses this language: it registers its own **libraries** (modules in source text, `extern` declarations, foreign types, and the Rust code that implements them), can make some of these modules open in every program and leave the others for programs to `import`; it gives the program's source text, runs it, and reads its value. The language's own builtin functions, foreign types and modules (`std`) are also a library, which a host that wants it installs together with its own libraries, usually first; the core adds nothing else. When no library provides some form, it is an error only when it is used: writing `X?`, `[X]`, a literal with no binding, or giving a value to be written out with no `@display` trait is a check error ([How a host registers](host.md#install) section 5.1). For the Rust side, see [How a host registers](host.md).

<a id="run-api"></a>
## 3. Running

Running a program: it is read in and checked, and after the check passes it runs once from top to bottom; check errors and runtime failures both end this run ([Checks and warnings](errors.md)), and warnings do not. The program's value is written by its type's `show`, and `print` writes as usual.

Run settings are given by the run entry point (Rust's `Options`, [How a host registers](host.md) section 6): the largest number of nested calls at run time (2000 by default; [Function definitions](functions.md#redefinition-recursion) section 6), and the output (where `print` writes; by default the output of the run that started it, stderr at the outermost level; for the command `tenon` it is stderr). The values of global variables are not given by the run entry point: when the caller wants to set a variable, it writes `NAME = VALUE` in the program's source (for another module, the full name); by [Variables and scope](variables.md#top-level-definitions) section 7 this replaces the original definition in its place, and the type must be the same. A program compiled to Rust ([How a host registers](host.md) section 6) is read in and checked at compile time, and its source no longer changes at run time: the generated `Settings` gives a value to global variables whose type's carrier is `word` or `str` (`set_word`, `set_str`), which takes the place of the right side at that variable's definition (the right side is not evaluated), with the same result as replacing it by writing the same `NAME = literal` in the source.

A program given by the caller is read in module `program`; a program read from a file is in the module named by the file name without `.tn` ([Names and modules](modules.md#import) section 3).

For a program read in and run item by item (`tenon repl`), see [Interactive sessions](repl.md).
