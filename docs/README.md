# Tenon

The reference for the Tenon language: programs, names and modules, the data model, syntax, evaluation, variables and scope, function definitions, tuples, sum types, traits, expressions, static checks, and the functions of the standard library (std).

See also: [How a host registers](host.md) for the host side (Rust registration and run interfaces); [Using Rust libraries: tenonc](tenonc.md) for calling Rust libraries from Tenon alone; [Python bindings](python.md) for the Python side; [Tenon in JavaScript](web.md) for the npm package.

**The language in brief**

- A program is a piece of source text, run once from top to bottom.
- A step gets a value and gives a value; `|>` hands it to the next step.
- Functions have only parameters; a last parameter left unwritten is filled in with the previous step's output.
- A step takes the value before it as it is; the junction definitions a program or library writes give any other way.
- Lists, `X?`, numbers, floats, text, maps, comparison and arithmetic, and printing come from the standard library, **std**, with the modules `std.opt`, `std.list`, `std.pipe`, `std.flow`, `std.num`, `std.io`, `std.result`, `std.f64`, `std.text` and `std.dict`. The core knows none of them: std is a library the host installs together with its own ([What is the core and what is std](#core-and-std)).
- A host that uses the language registers its own libraries (builtin functions, foreign types, modules).

**How these documents are organized**

- They are split into files by topic (section 1).
- Each rule is written in one place only: the topic index (section 3) gives the file and section of each topic, and other places that use it write one line and link there.
- Each document has a Chinese version `NAME_cn.md` (e.g. [README_cn.md](README_cn.md)).
- Examples are blocks of items, each with its result in a comment: `# VALUE`, `# writes OUT, gives VALUE`, `# error: MESSAGE` (`...` stands for any text), then `:` and an explanation where one is needed. Each block runs as a new session of `tenon repl` ([Interactive sessions](repl.md)) after the page's setup block (marked as setup, near the top), so an item that fails does not stop the next ones; the whole programs of [Examples](examples.md) run as `tenon FILE.tn`. Blocks that are not Tenon to run (grammar, commands, fragments) are marked `text`. The test `tenon-web/tests/doc_runs.rs` runs every example and checks its comment.
- On the documents' site, each Tenon code block can be edited and run in the browser, which writes what `tenon repl` writes for each item, or `tenon` for a whole program, except the programs that import files of their own; its REPL page is a session of `tenon repl` without the commands that use files, time items or end the session ([Interactive sessions](repl.md)). The crate `tenon-web` holds the runner, the npm package `tenon-lang` ([Tenon in JavaScript](web.md)).

<a id="files"></a>
## 1. Files

Each file covers one topic.

| File | Contents |
|---|---|
| [Examples](examples.md) | complete programs by task: lists, `X?`, sum types, records, tuples, patterns, recursion, function values, traits, settings, modules; junctions of a program's own, stopping at the first error, objects, operators, a generic tree, an expression evaluator, a state machine; hosting from Rust and Python |
| [Programs](program.md) | programs and top-level items; one definition of a name in a source text; the program's libraries, prelude and host; running and run settings; the command `tenon`, its arguments and exit status |
| [Lexical structure and syntax](syntax.md) | lexical structure (names, symbol strings, numbers, strings, comments, tokens); one item per line; grammar; how types are written; the three levels and operator expressions; call or group, reserved words, argument counts; operator declarations |
| [Names and modules](modules.md) | kinds of names (variables and functions); modules and full names; `import`, `@qualified` and opening; statements in imported modules; name lookup and ambiguity; redefining names of other modules; printing names; items only registered sources may write, operator names and declarations |
| [Values, types and pipelines](pipeline.md) | values and types; lists `[X]`; `X?`; foreign types (`@written`, type parameters); types of literals; equality and printing; semantics of pipelines and assignment |
| [Evaluation](evaluation.md) | the evaluation model; missing parameters; passing values between steps; junction rules (how `@junction` and `@convert` are chosen); function names written alone; what operator expressions read; the top level; passing tuples; partial application; full examples |
| [Variables and scope](variables.md) | scope of global variables (dynamic), values, time, switches; local variables (value variables, function variables, definite assignment); the right side of an assignment; defining global variables at the top level; writing the type of a name |
| [Function definitions](functions.md) | `def`; value parameters and function parameters, inference and generalization; calls and closures; one run and `@inline`; result types; redefinition, calling before defining, recursion, self tail calls; function types and function values; defining `@junction` and `@convert` |
| [Tuples](tuples.md) | how tuples are written and typed, reading them, destructuring binding, as parameters and results, printing |
| [Sum types, case and type definitions](sums.md) | sum types; type definitions (`@derive`, `@written`, `@rust`, recursive types); tags and constructors; `case`; type checks; values; `@default` |
| [Traits and impls](traits.md) | `trait`, `impl`, constraints `where`, ambiguity, `@pure` methods, errors at check time, std's `eq`, `ord`, `plus`, `arith`, `show`, `@derive` |
| [Expressions](expressions.md) | operator expressions; arithmetic, comparison and logic; numeric functions (`else`, `same`, `any`, `all`); pipelines in parentheses |
| [Checks and warnings](errors.md) | catalog of all check errors, runtime failures, warnings |
| [The standard library (std)](std.md) | declarations and implementations of builtin functions, declarations of foreign types; functions, traits and impls of std's modules `std.opt`, `std.list`, `std.pipe`, `std.flow`, `std.num`, `std.io`, `std.result`, `std.f64`, `std.text`, `std.dict` |
| [Interactive sessions](repl.md) | `tenon repl`: a program that grows item by item, checking only new items, redefinition, rollback on error, warnings, how values are written; commands; line continuation, line editing, Ctrl-C |
| [Using Rust libraries: tenonc](tenonc.md) | calling Rust libraries that do not know Tenon by writing only `.tn`: library sources, `(crate ...)`, `@rust`, paths of methods and generic functions; Tenon types and the shapes of Rust parameters and results; library types (stored in an `Rc`, taken out at the last use); parameters marked `@closure`, `@mut` or `@rust TYPE`; nested values and trait objects (`&dyn Display`, `&dyn Debug`, `Box<dyn Trait>`); declarations that do not fit; borrowing `PartialEq`, `Display`, `Debug`; `tenonc build`, `tenonc tenon`, `tenonc python`; unsupported signatures |
| [How a host registers](host.md) | the Rust side: `Library` registration, `install`, typed host functions (`typed!`, `Cx`, `Step`, `Fun`), foreign values, run entry points, `shell::main` of the command `tenon`; compiling to Rust (`tenon-rust`, `tenonc`, how to write `build.rs`, the generated code) |
| [Python bindings](python.md) | the crate `tenon-py`: the module `tenon`, host modules; `run`, `check`, `Program`, `Session`; conversion between values and Python values; warnings, output sinks |
| [Tenon in JavaScript](web.md) | the npm package `tenon-lang` (crate `tenon-web`): installing and building; `load`, `run`, `repl`, `session`; `loadWorker`, `stop`, `terminate`; `TenonError`, `TenonStopped`; what differs from the command `tenon` |

<a id="overview"></a>
## 2. Names, values and functions

The language has only two kinds of names, variables and functions, and a few kinds of values.

<a id="core-and-std"></a>
### What is the core and what is std

The **core** is the language itself: its syntax and its rules of evaluation, types and checks. It knows no concrete type, function or operator. The **standard library**, std, gives those through the same registration any host uses, and a host may leave std out and install others in its place.

| | The core | std |
|---|---|---|
| Types | tuples, sum types, function types | the number types, `text`, lists `[X]`, `X?` |
| Flow | `\|>` and filling in the last parameter, `case`, assignment, calls and recursion | `if`, `else`, `&&`, `\|\|`: ordinary functions |
| Definitions | `def`, `type`, `trait`, `impl`, `@derive`, `import`, fields | — |
| Handing on a value | how a `@junction` or a `@convert` is chosen | `apply` of `std.flow`, which hands a value over as it is; a program or a library writes any other |
| Operators | how they are declared, grouped and called | each operator: `+`, `==`, `<`, `!`, ... |
| Literals | how numbers, strings, `[...]` and `{...}` are read | the types they are of; `{...}` has none |
| Traits | `eq`, `ord` and `show` of tuples and by `@derive`, through the traits a library marks for it | `eq`, `ord`, `plus`, `arith`, `show` and their impls |
| Functions | none | `print`, `assert`, `map`, `filter`, `index`, ... |

- The sign of std is that a name can be looked up: `:i if` in `tenon repl` writes `if is a built-in function of module std.num`. `case` and `def` are words of the syntax ([Lexical structure and syntax](syntax.md#grammar) section 3).
- What std declares is in [The standard library (std)](std.md); the examples of every document use it.

### Names and values

**Names**

- **Variables**: [Variables and scope](variables.md).
- **Functions**: for builtin functions of std's modules see [Names and modules](modules.md#modules) section 2 and [Expressions](expressions.md#numeric-functions) section 3; for user-defined ones see [Function definitions](functions.md).

**Values** ([Values, types and pipelines](pipeline.md#values) section 1)

A value is a number, text, a function value, or one of these:

| Value | What it is |
|---|---|
| **list** `[X]` | an ordered sequence of values of one type, no dedup, first element first; written `[1, 2]`, the empty list `[]` or the value `empty`; the way the foreign type `(array X)` of module `std.list` is written |
| **foreign value** | a value of a foreign type registered by std or a host |
| `X?` | a value of `X` or none; the type definition `(opt X)` of module `std.opt` |
| **tuple** | a fixed number of values whose positions may have different types ([Tuples](tuples.md)) |
| value of a **sum type** | one of several tags, which may carry a value; made by a type definition's constructors and taken apart by `case` ([Sum types, case and type definitions](sums.md)) |

**Functions**

- Functions have only parameters; when a call leaves out the last parameter it is filled in with the previous step's output ([Evaluation](evaluation.md#model) sections 0 and 1).
- A function returns a value of the type its signature names, or may return no value (`print`, `assert`).
- Signatures of builtin functions may have type variables: `(list.filter c:a->num l:[a]) [a]`.
- The signature of a `def` is inferred from its body and may be polymorphic ([Function definitions](functions.md#params) section 2).

<a id="topics"></a>
## 3. Topic index

The file and section where each topic is written.

| Topic | Where |
|---|---|
| complete programs, one per task | [examples.md](examples.md) |
| programs, top-level items, statements | [program.md #program](program.md#program) |
| the program's libraries, prelude, host | [program.md #library](program.md#library) |
| running, run settings, recursion depth | [program.md #run-api](program.md#run-api) |
| the command `tenon`: arguments, output, exit status | [program.md #command](program.md#command) |
| interactive session `tenon repl`, growing item by item, rollback on error | [repl.md #session](repl.md#session) |
| session commands `:t :i :browse :load :reload :show :save :replay :set :{ :} :q :quit :help` | [repl.md #commands](repl.md#commands) |
| session input, line continuation, line editing, Ctrl-C | [repl.md #input](repl.md#input) |
| Python bindings: module `tenon`, `run`, `check`, `Program`, `Error` | [python.md #api](python.md#api) |
| conversion between values and Python values, `Tagged`, `Foreign`, `Function` | [python.md #values](python.md#values) |
| `Session` in Python | [python.md #session](python.md#session) |
| a host's own Python module | [python.md #host-module](python.md#host-module) |
| type stubs of a Python module, `maturin generate-stubs` | [python.md #stubs](python.md#stubs) |
| the npm package `tenon-lang`: installing, building with `scripts/npm-package.py` | [web.md #install](web.md#install) |
| JavaScript: `load`, `run`, `repl`, `session`, `Repl` | [web.md #api](web.md#api) |
| JavaScript in a worker: `loadWorker`, `stop`, `terminate` | [web.md #worker](web.md#worker) |
| JavaScript errors: `TenonError`, `TenonStopped`, a new instance after a trap | [web.md #errors](web.md#errors) |
| the package and the site against the command `tenon`: no files, refused commands, depth 500 | [web.md #differences](web.md#differences) |
| the program's value, the top-level sequence, no previous output at the start | [evaluation.md #top-level](evaluation.md#top-level) |
| lexical structure: names, how full names are written, symbol strings and operator names, numbers, strings (`"..."`, `"""..."""`), comments, tokens | [syntax.md #lexical](syntax.md#lexical) |
| one item per line, spanning lines, `;` | [syntax.md #lines](syntax.md#lines) |
| grammar | [syntax.md #grammar](syntax.md#grammar) |
| how types are written, type variables, `unknown type` | [syntax.md #types](syntax.md#types) |
| notations `@written` (`[X]`, `X?`), their patterns, reading and printing, install errors | [syntax.md #types](syntax.md#types) |
| the three levels, infix and prefix, precedence, associativity | [syntax.md #precedence](syntax.md#precedence) |
| call or group, reserved words, errors on argument counts | [syntax.md #call-or-group](syntax.md#call-or-group) |
| kinds of names (variables, functions), names do not repeat | [modules.md #names](modules.md#names) |
| modules, full names, members of each module | [modules.md #modules](modules.md#modules) |
| `import`, `@qualified`, opening, module names and file paths | [modules.md #import](modules.md#import) |
| statements in imported modules | [modules.md #module-statements](modules.md#module-statements) |
| name lookup, ambiguity (`is ambiguous`) | [modules.md #lookup](modules.md#lookup) |
| functions of one name in several opened modules, chosen by the types (`fits none`, `do not tell which`) | [evaluation.md #by-types](evaluation.md#by-types) |
| defining a name once in a source text | [program.md #define-once](program.md#define-once) |
| redefining names of other modules (`M.NAME`) | [modules.md #define-in-module](modules.md#define-in-module) |
| printing names (shortest form) | [modules.md #printing-names](modules.md#printing-names) |
| `extern`, `foreign` only in registered sources; operator names as names | [modules.md #registered-only](modules.md#registered-only) |
| operator declarations `(infix ...)`, `(prefix ...)`, in effect only after they are written | [syntax.md #fixity](syntax.md#fixity) |
| what is the core and what is std | [section 2](#core-and-std) |
| values and types | [pipeline.md #values](pipeline.md#values) |
| lists `[X]`, `[a, b]`, `empty` | [pipeline.md #lists](pipeline.md#lists) |
| `X?`, `none`, `some`, `X??` | [pipeline.md #opt](pipeline.md#opt) |
| foreign types, carriers, `@written`, type parameters | [pipeline.md #foreign](pipeline.md#foreign) |
| number, string and bracket literals, suffixes, the sign of a literal, binding `(literal ...)`, `@literal` parameters | [syntax.md #literals](syntax.md#literals) |
| equality, printing | [pipeline.md #equality-printing](pipeline.md#equality-printing) |
| semantics of pipelines and assignment (`let`) | [pipeline.md #pipeline](pipeline.md#pipeline) |
| the evaluation model, a function name is a call, pure expressions | [evaluation.md #model](evaluation.md#model) |
| missing parameters, the previous step's output, the last parameter written out | [evaluation.md #missing-args](evaluation.md#missing-args) |
| passing values between steps, steps without a value, dropping the previous step's value | [evaluation.md #passing](evaluation.md#passing) |
| junctions, `@junction`, the three principles of junctions | [evaluation.md #junctions](evaluation.md#junctions) |
| at a junction, several missing parameters take a tuple | [evaluation.md #junction-site](evaluation.md#junction-site) |
| choosing a junction, most specific, the junctions used in examples | [evaluation.md #choosing](evaluation.md#choosing) |
| `@convert`, `X?` given where `X` is needed | [evaluation.md #convert](evaluation.md#convert) |
| expressions that read values | [evaluation.md #reading-expressions](evaluation.md#reading-expressions) |
| waiting for types not yet decided | [evaluation.md #pending-types](evaluation.md#pending-types) |
| function names written alone: function value or call, arguments of `print` | [evaluation.md #bare-names](evaluation.md#bare-names) |
| a step in a parameter of function type, `&&` and `\|\|` short-circuit | [evaluation.md #operator-reading](evaluation.md#operator-reading) |
| tuples between steps | [evaluation.md #tuples](evaluation.md#tuples) |
| partial application, `TYPE...` | [evaluation.md #partial](evaluation.md#partial) |
| global variables, scope, dynamic scope | [variables.md #global-scope](variables.md#global-scope) |
| numbers, truth values, limits | [variables.md #global-values](variables.md#global-values) |
| time, clocks, deadlines | [variables.md #time](variables.md#time) |
| switches | [variables.md #switches](variables.md#switches) |
| local variables, value variables, function variables, definite assignment | [variables.md #locals](variables.md#locals) |
| the right side of an assignment | [variables.md #assignment-rhs](variables.md#assignment-rhs) |
| defining global variables at the top level, replacement by a later source text, definition order | [variables.md #top-level-definitions](variables.md#top-level-definitions) |
| the type of a name a program binds, `NAME:TYPE` | [variables.md #typed-names](variables.md#typed-names) |
| `def`, function bodies, functions without a result, the last parameter | [functions.md #def](functions.md#def) |
| value parameters | [functions.md #value-params](functions.md#value-params) |
| function parameters | [functions.md #function-params](functions.md#function-params) |
| parameters without a written type, inference, generalization, polymorphism | [functions.md #untyped-params](functions.md#untyped-params) |
| calls, closures | [functions.md #calls-closures](functions.md#calls-closures) |
| `@inline` | [functions.md #inline](functions.md#inline) |
| result types | [functions.md #result-type](functions.md#result-type) |
| redefining `def`, calling before defining, recursion, recursion depth, self tail calls | [functions.md #redefinition-recursion](functions.md#redefinition-recursion) |
| function types, function values, function variables | [functions.md #function-values](functions.md#function-values) |
| defining `@junction` and `@convert`, and their overlap | [functions.md #junction-defs](functions.md#junction-defs) |
| giving junctions to other modules, `@export` | [modules.md #import](modules.md#import) |
| how tuples are written and typed | [tuples.md #syntax](tuples.md#syntax) |
| destructuring binding `(a, b) = t` | [tuples.md #binding](tuples.md#binding) |
| sum types `(type NAME <a \| b: T>)`, comparing them | [sums.md #sum-types](sums.md#sum-types) |
| type definitions `type`, `@derive`, `@written`, `@rust Option`, `@rust Result`, recursive types | [sums.md #type-definitions](sums.md#type-definitions) |
| tags, constructors | [sums.md #tags](sums.md#tags) |
| `case`, patterns in patterns, taking tuples apart | [sums.md #case](sums.md#case) |
| `@default`, `else` | [sums.md #default](sums.md#default) |
| fields: names for what a tag carries, reading `.FIELD`, changing `(.FIELD = VALUE)` | [sums.md #fields](sums.md#fields) |
| `trait` | [traits.md #trait](traits.md#trait) |
| `impl`, coherence of impls | [traits.md #impl](traits.md#impl) |
| constraints `where` | [traits.md #constraints](traits.md#constraints) |
| ambiguity of impls | [traits.md #when](traits.md#when) |
| `@pure` methods | [traits.md #pure](traits.md#pure) |
| `eq`, `ord`, `plus`, `arith`, `show`, function values cannot be written | [traits.md #builtin-traits](traits.md#builtin-traits) |
| `@derive` | [traits.md #derive](traits.md#derive) |
| operators, operator expressions | [expressions.md #operators](expressions.md#operators) |
| arithmetic (wrapping), division by 0, comparison, logic | [expressions.md #arithmetic](expressions.md#arithmetic) |
| numeric functions, `else`, `same`, `any`, `all`, the empty list | [expressions.md #numeric-functions](expressions.md#numeric-functions) |
| pipelines in parentheses | [expressions.md #parenthesized](expressions.md#parenthesized) |
| check errors | [errors.md #check-errors](errors.md#check-errors) |
| runtime failures | [errors.md #runtime](errors.md#runtime) |
| warnings | [errors.md #warnings](errors.md#warnings) |
| how `extern` is written, `@pure`, `@at`, operator declarations, dispatch of impls | [std.md #declarations](std.md#declarations) |
| Rust paths `@rust PATH`, `(rust ...)` | [std.md #rust-paths](std.md#rust-paths) |
| Rust packages `(crate ...)` | [std.md #crates](std.md#crates) |
| parameter attributes `@tail`, `@closure`, `@mut`, `@rust RTYPE` | [std.md #declarations](std.md#declarations) |
| how `foreign` is written, carriers, `@written` | [std.md #foreign-declarations](std.md#foreign-declarations) |
| std's Rust functions `tenon_std` | [std.md #rt](std.md#rt) |
| `opt`: `(opt a)`, `else` | [std.md #opt](std.md#opt) |
| `list`: `filter`, `any`, `all`, `empty`, `length`, `index`, `distinct`, `map`, `flat_map`, `filter_map`, `one`, `concat`, `push` | [std.md #list](std.md#list) |
| `pipe`: `id`, `union`, `first`, `same` | [std.md #pipe](std.md#pipe) |
| `flow`: the junction `apply`, open in every program | [std.md #flow](std.md#flow) |
| `num`: the number types and their literals, `inf`, `nan`, `if`, `! && \|\|`, `eq`, `ord`, `plus`, `arith`, `number` and impls, conversions between numbers | [std.md #num](std.md#num) |
| `io`: `text`, `print`, `assert`, `show` | [std.md #io](std.md#io) |
| `f64`: `round`, `floor`, `ceil` | [std.md #f64](std.md#f64) |
| `text`: `length`, `split`, `join`, `find`, `slice`, `hex`, `bin`, `fixed` | [std.md #text](std.md#text) |
| `dict`: `of`, `get`, `put`, `remove`, `length`, `entries`, `keys`, `values` | [std.md #dict](std.md#dict) |
| `sys`: files, standard input, arguments | [std.md #sys](std.md#sys) |
| `result`: what can fail, `ok`, `err`, `must`, `check` | [std.md #result](std.md#result) |
| stopping a pipeline at the first `err` | [std.md #stop-at-err](std.md#stop-at-err) |
| calling Rust libraries: library sources, example | [tenonc.md #sources](tenonc.md#sources) |
| Rust parameters and results that Tenon types fit | [tenonc.md #types](tenonc.md#types) |
| Rust parameters: nested values, `&dyn Display`, `&dyn Debug`, `@closure` callbacks, `@mut`, `@rust TYPE` | [tenonc.md #params](tenonc.md#params) |
| Rust results: iterables collected, borrowed values copied, `Box<dyn Trait>` | [tenonc.md #results](tenonc.md#results) |
| a Rust function's `Err`: an error of the run, or an `err` the program handles | [tenonc.md #errors](tenonc.md#errors) |
| declarations that do not fit: the errors `tenonc` writes | [tenonc.md #unfit](tenonc.md#unfit) |
| library types, `Rc`, taken out at the last use | [tenonc.md #library-types](tenonc.md#library-types) |
| `tenonc build`, `tenonc tenon`, `tenonc python` | [tenonc.md #commands](tenonc.md#commands) |
| unsupported Rust signatures | [tenonc.md #unsupported](tenonc.md#unsupported) |
