# The language's modules (std)

The language comes with seven modules: `opt`, `list`, `pipe`, `num`, `io`, `time` and `f64`, together called **std**. Their declarations are in `tenon-std/src/{opt,list,pipe,num,io,time,f64}.tn`, and the Rust code is in `tenon-std/src/lib.rs` and its submodules (the library `std` of the crate `tenon-std`, `tenon_std::library()`). The host passes it to `install` together with its own libraries, usually first (the core does not add it on its own, [How a host registers](host.md#install) section 5). Every program that has it installed opens the first six ([Names and modules](modules.md#modules) section 2), so a program writes `filter` and `index` without a module; `f64` is not opened, and a program writes `(import "f64")` or `(import @qualified "f64")` (section 8). This document is the reference for these modules: how builtin functions are declared (section 1), and each module's foreign types, functions, traits and impls (sections 2–8). Signatures are written as `--show-builtins` writes them (full names; it also writes a line of description before each declaration, left out here). How they connect into a pipeline (missing parameters, junctions, function names written alone) follows the language's general rules, see [Evaluation](evaluation.md); this document only says what each function does. For the libraries a host registers, see each library's docs; for how a host registers, see [How a host registers](host.md).

Each example first writes the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2, then the lines below. After `#` is the program's value or what is written to stderr:

```
(def (inc n:num) n + 1)
(def (dup n:num) (list.concat (list.one n) (list.one n)))
l = (list.concat (list.one 1) (list.one 2))     # [1, 2]
```

<a id="declarations"></a>
## 1. Declaring and implementing builtin functions

A builtin function's signature is declared with `extern` in the source registered by the module it belongs to: the language's seven sources, and the sources a host registers ([How a host registers](host.md)); all of them are read when `install` runs at the start of the process. A host lists with `Library::opens` the modules every program opens; functions of other modules are visible only after the program `import`s that module. Function bodies are implemented in Rust; the full signatures are those in these sources (`--show-builtins` lists them by module, with full names):

```
(extern [@ATTR ...] (NAME [@tail] PARAM:TYPE ... LAST:TYPE) [RESULT] [where a: TRAIT + ..., b: TRAIT])
```

<a id="rust-paths"></a>
- **Rust paths**: each `extern` (also the `extern` methods of an `impl`) and `foreign` item points to the Rust function that implements it or the Rust type that stores its values. The path is written in the source, so reading the `.tn` alone tells you (the backend that compiles to Rust calls it directly by this path). A source writes at most one `(rust MODULE)` item; its `extern`s are by default in the Rust module `MODULE`, at path `MODULE::NAME` (when the name is a Rust identifier; operators and `impl` method names usually cannot be written this way). The attribute `@rust PATH`, written among the other attributes of an `extern` or `foreign`, gives that item its own path: `(extern @rust tenon_std::pipe::if_then (if ...) b)`, `(impl (eq num) (extern @rust tenon_std::num::eq_num @pure (== x:num y:num) num))`, `(foreign @rust eggy1::cand::Cand term obj)`; a foreign type without `@rust` likewise takes `MODULE::NAME`. `PATH` is `NAME::NAME...` and may carry type parameters (`std::vec::Vec<a>`, where the letter stands for the parameter's Rust type). An `extern`'s path may carry Rust generic arguments (`plain_lib::f::<&str>`; no whitespace or parentheses inside `::<...>`). It starts with a crate name; a path starting with `crate::` names the crate that registers it (the toy host is compiled into several test crates and writes `(rust crate::toy)`). Code compiled to Rust writes this path as is; for how it relates to the crate the generated code is in, see [How a host registers](host.md#rust) section 10.6. Writing `MODULE.NAME` reports `a Rust path is written with ::, not .: host.f`, a source with two such items reports `a source has one (rust MODULE)`, and an item with two `@rust` reports `@rust is written once`; writing `(rust ...)` in a program reports `Rust paths are only declared by the sources the language and the host register`. A path is one word: `NAME::NAME...` (together with `::<...>`) is read as one token, and the type parameters are read separately. Paths are read only by the registry (`Registry::rust_path`, the IR's `HostFn::path`), and `install` checks them ([How a host registers](host.md) section 5). When a program reads the registered sources it skips the `extern`, `foreign` and `(rust ...)` items (only the registry reads these; the program does not read them again); the `@rust` of an `impl`'s `extern` methods is not used, and `--show-builtins` does not write it either. Each std source writes `(rust tenon_std::MODULE)`, and the functions are in `tenon_lang::std` (section 1.2).
<a id="crates"></a>
- **Rust packages**: the item `(crate "NAME" ["VERSION"] ATTRIBUTE ...)` in a source names the package its Rust code is in, and `tenonc build` writes it into the generated crate's `Cargo.toml` ([How a host registers](host.md#tenonc-build) section 10.1): `NAME` is the Cargo package name (a string, `-` written as is, only letters, digits, `-` and `_`), and `VERSION` is a Cargo version requirement, written in as is; the version and the attributes come in any order. Where the package is: on crates.io by its version alone (`(crate "regex" "1")`); in a directory, `@path "DIR"`, relative to the directory of the file the source is in (`Library::source_file`; written as is for other registered sources); in a git repository, `@git "URL"` (`(crate "regex" @git "https://github.com/rust-lang/regex" @tag "1.10.0")`), at the commit one of `@branch "NAME"`, `@tag "NAME"` and `@rev "COMMIT"` chooses, else at the head of its default branch. `@path` and `@git` may also carry a version, which Cargo checks against the package's. Its features: each `@feature "F"` turns one on, and `@no_default_features` turns the default features off (`(crate "serde" "1" @feature "derive" @no_default_features)`). A source may write several such items; the same package name written twice reports `crate "regex" is written twice`; one with no version, `@path` or `@git` reports `(crate "regex" ...) needs a version, @path or @git`; `@path` with `@git` reports `@path and @git are two places for the package; write one`; `@branch`, `@tag` or `@rev` without `@git` reports `@branch, @tag and @rev choose a commit of @git, which is not written`, and two of them `a git repository takes one of @branch, @tag and @rev`; an attribute written twice reports `@git is written twice` (a feature: `feature "derive" is written twice`), and two versions `(crate "regex" ...) has one version`. The registry reads these items (`Registry::crates`), and a program skips them when it reads the registered sources; writing one in a program reports `Rust packages are only declared by the sources the language and the host register`. A file with `(crate ...)` or `(rust ...)` is a **library source** ([Names and modules](modules.md#import) section 3). A library function may give `Result<T, E>` (`E: Display`, the library's own error type): the `extern` declares its result as `T` (`Result<(), E>` declares no result), and `Err(e)` is a runtime error whose message is the `extern`'s full name plus `e`'s `Display` (`plain.parse: invalid digit found in string`); the error of a host function giving `Result<T, tenon_lang::Error>` is kept as is ([How a host registers](host.md#host-calls) section 10.6).

- `where` names the trait impls the type variables need ([Traits and impls](traits.md#impl) sections 2, 3 and 7): `(extern @pure (distinct l:[a]) [a] where a: eq)`, and the `impl` `extern` method `(extern @pure (== x:[a] y:[a]) num where a: eq)`. Traits are declared by registered sources (the language's `eq`, `ord`, `arith`, `show`), and these sources' traits are read before the `extern` declarations; write a trait name of this module or of a module every program opens, or a full name. An unknown one reports `NAME: unknown trait eqq`, and a letter that is not a declared type variable reports `NAME: unknown type a in where`. A call passes impls according to the constraints, and the Rust implementation takes the dictionaries of these impls as generic type parameters (one `&E` for each, in the order the signature writes the constraints; a trait's `@rust` gives the Rust trait `E` must implement, [How a host registers](host.md#dictionaries) section 3). When a dictionary is structural, comparing is `Value::same` and writing out writes by structure, without running methods.
- Types (for how they are written see [Lexical structure and syntax](syntax.md#types) section 4): foreign types (the language's `num` and `text`, and those a host registers, section 1.1; one with type parameters is written `(table a b)`), lists `[X]` (the foreign type `(array X)` of module `list`, declared with `@brackets`), `X?` (`X` or none: the result of `list.index`, the `r` of `same`; the alias `(opt X)` of module `opt` with `@postfix`; the `type` items of registered sources are read before the `extern` declarations, so a declaration may write `X?`), tuples `(A, B, ...)`, and function types `A->B`. Declarations use **type variables** (one lowercase letter, each declaration with its own set) to write polymorphic signatures: `(extern (filter c:a->num l:[a]) [a])`, `(extern (union p:[a]->[b]... l:[a]) [b])`; each call site gives them new inference variables, settled by the parameters. `TYPE...` is written only on function parameters (any function type, whatever the result) and on the last parameter of a function with no result; elsewhere it reports `only function parameters take ...`. A type variable used only by a last `TYPE...` parameter and by no other parameter or the result (the `a` in `(print x:a...) where a: show`) is, at each argument, that argument's type, and its constraint is required once for each argument (`(print 1 "a")` requires `show num` and `show text`); only a function with no result can be written this way, its implementation reads its arguments by how they are written (`print`), and they are likewise all evaluated in written order before any of them is used. When the last parameter is `TYPE...`, writing no argument at all counts as not writing the last parameter, and the previous step's output fills in one value ([Evaluation](evaluation.md#partial) section 8); another `TYPE...` may have no arguments at all and gives the natural empty case (`(union)` and `(first)` have no branches and give an empty list); no other parameter may be left out.
- As parameters there are only two kinds ([Function definitions](functions.md#params) section 2): **value parameters** (any type that is not a function type: `num`, `text`, foreign types, lists, `X?`, tuples, type variables) are evaluated once at the call, before the function runs (the index of `index`, the `msg` of `assert`), and the argument is any one item that gives a value of this type; **function parameters** (`p:[a]->[b]`, `c:a->num`, `f:a->b`) are not evaluated but passed in as written and run inside the function: for a function type with one parameter and a non-function result, the step written there is a function value, and a call in it that does not write its last parameter reads the value this function is given ([Evaluation](evaluation.md#model) sections 0 and 5). Ones that give a number (the `c:a->num` of `filter`, `any`, `all` and `if`) are read as a step just like ones that give a list, and an operator expression is also a step. A parameter at any position may be of any type (the `r:a?` of `same` is not the last). Every builtin function is the same: the language evaluates value parameters at the call, before the implementation runs, in written order, and an argument that is a global variable is read directly as its value; the implementation gets these values (by parameter position) and the arguments of function parameters (closures: what was written and the run it is in), and does not look at how value parameters were written. The `x:a...` of `print` is read by `print` by how it is written: it first evaluates all arguments in written order, then writes them out one by one, and takes no function values ([Function definitions](functions.md#function-values) section 8).
- When a call leaves out its last parameter, the previous step's output fills it in; it may also be written ([Function definitions](functions.md#calls-closures) section 3). How a value is handed to it is chosen by the junction definitions of the program or a library, by the declared type ([Evaluation](evaluation.md#choosing) section 3.2), so an implementation only sees values of the type it declares: under that set of junctions, `(extern @pure (index i:num l:[a]) a?)` takes the whole list in `l |> (index 0)` and gives 1, and `(extern @pure (one x:a) [a])` takes 3 in `3 |> one` and gives `[3]`. The return type is written last; a declaration without a return type (`(extern (print x:a...) where a: show)`, `(extern (assert c:num msg:text))`) has no return value (like a `def` with no body, [Function definitions](functions.md#def) section 1: nothing follows the head; there an `extern` writes the result type and a `def` writes the body), and as a step it passes on the value it got unchanged. Its last parameter is like other functions': when not written, the previous step's output fills it in (`1 |> print` writes `1`; `1 |> assert` fills `1` into `msg:text`, and the check reports a type error). A declaration with no parameters (`(extern (empty) [a])`, `(extern (clock) num)`) is a value, and each evaluation calls its code; the host's code is not run at check time.
- The comment line just before a declaration is its description.
- The attributes are `@pure` and `@rust PATH` (above). `@pure`: the same arguments and variable values give the same value, and it does nothing else (no printing, no reading the clock, no changing state). In std, these have it: `num`'s `inf nan !`, the number conversion functions, the literal conversion functions and the methods of `eq`, `ord`, `arith` and `number`, the `show` methods in `io`, `list`'s `filter any all empty index distinct map flat_map filter_map one concat`, `pipe`'s `id union same`, and all of `f64`; `first`, `if`, `clock`, `print` and `assert` do not. The check infers from it whether an expression is pure ([Evaluation](evaluation.md#model) section 0): literals, variable reads, tuples, operators, and calls of `@pure` builtin functions and of `def`s whose body is pure are pure, when their arguments are all pure too; assignments and applications of function values do not count, except the names bound by the branches of `case` and by each expansion of an `@inline` function body: each has its own names, read only within this expression (`(else 0 (index 0 l))` is pure). A host's library writes `@pure` on its own functions with the same meaning.
- A parameter may carry the attribute `@tail` in front: the builtin function's result is the value from calling this function parameter, `(extern (if c:a->num @tail p:a->b @tail q:a->b x:a) b)`. The implementation only says which parameter to call and what value to give it (a typed host function giving `Tail`, [How a host registers](host.md) section 3), and the code that calls the builtin function calls it. So when the call is in tail position, the argument of the chosen parameter is also in tail position, and a call there to its own `def` does not add a level ([Function definitions](functions.md#redefinition-recursion) section 6). It may only be written on a function parameter whose result type is the builtin function's result type: on a value parameter it reports `f: @tail n: only a function parameter is @tail, and n is a value`, a function parameter with a different result type reports `f: @tail p: a @tail parameter gives what the function gives, and p gives another type`, other parameter attributes report `f: unknown attribute @tails of a parameter; known: @tail`, and the parameters of trait methods take no attributes. In std, only the `p` and `q` of `if` have it.
- **Operators**: a function whose name is an operator name is written only infix or prefix as in [Expressions](expressions.md#operators) section 1 (`!` and prefix `-` in front, `@prefix`), and cannot be called by name (`(+ 1 2)` is an error); they are looked up by name like other functions. The ones in std are all in module `num` (section 5), and their precedence and associativity are given by `num`'s declaration items. A function whose name is an operator name has no last parameter (a call writes all operands): exactly two for infix, exactly one for prefix; each operand of an `extern` operator is a value parameter written once (`+: an operator declared extern takes values, each written once`), and it writes `@rust PATH`. An operator defined `@inline` may have function parameters, which read the value of the step it is in ([Evaluation](evaluation.md#operator-reading) section 5): `&&` and `||` are definitions on top of `if`, and the later operand is a function parameter, evaluated only in the branch `if` chooses: from left to right, once the result is settled (`&&` meets 0, `||` meets non-0) the rest is not evaluated (short-circuit, which comes from `if`; the core has no short-circuit rule). At run time, an operator call is an ordinary builtin function call: `!` calls its `extern`, `&&` and `||` expand into calls of `if`, and `== < <= + - * /` and prefix `-` call the impl the check settled for the method; when the dictionary is known and the impl is an `extern` that takes no dictionary, it is called directly, not through the dictionary. Their code is typed host functions (section 1.2); in the process, those whose parameters and result are all words go through the word fast path and compute directly on words, without allocating when the operands are literals, variables or nested calls of this kind ([How a host registers](host.md) section 3); the expansions of `!= > >=` put the operands into the function body when they are literals, variables or pure calls, and so also land on such calls.
- `extern` may only be written in the sources the language and the host register; writing it in an imported file or a pipeline is an error. Assignment is not a function and has no declaration.
- Implementations are matched to declarations by full name, through the same registry: std's are registered by the library `std` of the crate `tenon-std` (`list.index`, `pipe.if`, `num.(ord num).<`, ..., which also gives whether a condition is 0, and the names of `num` and `text`), and a host's by the host's library ([How a host registers](host.md)). The core reads code only through the registry and does not use the names `num` and `text`. Impls of `eq` and `show` are not structural by default; the source marks the structural ones with `@structural` on the `impl` item (std marks `(eq num)`, `(eq f64)`, the other `eq`s of the ten number types, `(eq text)`, `(eq [a])`, `(eq a?)`, `(show num)` and `(show text)`, [Traits and impls](traits.md) sections 2 and 7); a literal is written out by the `show` impl of its type, and the core finds this impl through the trait, not by name; the positions of a tuple are read by destructuring binding, not through builtin functions ([Tuples](tuples.md#reading) section 2).

Parsing reads parameters by the signature: a value parameter is one item, read like the right side of an assignment (a number, string, name, tuple, or a call or pipeline in parentheses; an operator expression is also one item, `l |> (filter inc > 2)` is `l |> (filter (inc > 2))`, giving `[2]`), a function parameter `p:A->B...` is zero or more steps, and each other function parameter is one item (a pipeline containing `|>` is written in parentheses, [Lexical structure and syntax](syntax.md#precedence) section 5). Checks of position, parameter count and types all follow the signature ([Checks and warnings](errors.md)), and an error comes with the signature.

After parsing, each builtin function call (including functions with function parameters such as `if`, numeric functions and operators) is one application of "function + arguments", and a `def` call is the same kind of application, applying that `def`. The junction settled at check time (`ast::Joint`: the chosen `@junction` and the call of `@convert`, `ast::RoleCall`) is lowered together with the call into IR (`tenon_lang::ir`), and at run time values are handed to missing parameters by it: the executor in the process calls the implementation through a dispatch table in Rust (`builtins::BUILTINS` of `tenon-lang`, one entry per declaration), and code compiled to Rust calls the Rust function that implements it directly by the declared Rust path ([How a host registers](host.md#rust) section 10). The shape of an implementation is `NativeFn`: it gets the call (`Call`: the arguments of function parameters and the evaluated values of value parameters) and a value of the declared last parameter's type (`Value::Nothing` when there is no last parameter), and gives a value of the declared result type; a builtin function with no function parameters is written as an ordinary Rust function, and `NativeFn::of` puts it into this shape ([How a host registers](host.md)). Operator implementations are such functions too: in the process, for those whose parameters and result are all words, `NativeFn::of` also makes code that computes on words (the host function is inlined into the calling code, with no function pointer and no allocation); compiled code calls the functions of `tenon_std::num` by the declared path. Both paths read the same IR, and one step gives one value, numbers and text alike. `install` checks that every declaration has an implementation and every implementation has a declaration.

The parse result (`ast::Pipe` of `tenon-lang`) has only these kinds of nodes: application (a builtin function or `def`; a written last parameter follows the other parameters, `(index 0 l)`; when the parameters are not all filled it is a function value), literals (numbers, names, strings), variable reads (global variables by index, local variables by name with a note of whether it is a value variable or a function variable, parameters by position), pipeline literals (a sequence, giving the value the last step gives, whatever its type, `l |> ((filter (id > 1)) |> distinct)`: the earlier steps run to the end as a scope in the current run, then the last step is evaluated on their result), one kind of binding `x = e` (global variables and local value variables and function variables all use it; the type of a value variable is settled by the check, [Variables and scope](variables.md#locals) sections 5 and 6), and functions written alone as values (`Pipe::FnValue`, [Function definitions](functions.md#function-values) section 8).

<a id="foreign-declarations"></a>
### 1.1 Declaring foreign types

Foreign types are declared by `(foreign ...)` items in registered sources, and the comment line just before the item is its description:

```
(foreign [@ATTR] [@rust PATH] NAME CARRIER)       # without parameters: (foreign @rust u64 num word)
(foreign [@rust PATH] (NAME PARAM ...) CARRIER)   # with type parameters: (foreign @brackets @rust std::vec::Vec<a> (array a) seq)
```

- The parameters are distinct single lowercase letters, and their count is the number of parameters to give when writing the type ([Values, types and pipelines](pipeline.md#foreign) section 4); the name may not repeat another foreign type's name (`type num is declared twice`). Declarations may use the parameters to write the types of other declarations: `(extern @pure (get k:a t:(table a b)) b? where a: eq)`.
- `CARRIER` is the **carrier**: the core stores and passes this type's values by it, without knowing what the values mean: `word` (one machine word, `Value::Word`), `float` (one IEEE 754 double-precision float, `Value::Float`, Rust's `f64` when compiled), `str` (text, `Value::Str`), `seq` (a sequence of values, `Value::Seq`, whose elements are values of the type's only parameter) and `obj` (an opaque host object, `Value::Obj`). `seq` is only for a type with exactly one parameter; otherwise it reports `w: seq carries the values of the one parameter of a type, as in (array a)`; an unknown one reports `unknown carrier words; carriers: word float str seq obj`.
- The attribute `@brackets` marks the type written `[X]` ([Values, types and pipelines](pipeline.md#foreign) section 4): `[X]` is the type declared `@brackets` given the parameter `X`. At most one type has it (`@brackets is declared on array and on vec: one type has it`), and its carrier must be `seq` (`w: @brackets needs the carrier seq; found obj`); other attributes report `unknown attribute @floats; known: @brackets @clone`. These are all errors when reading the registered sources. The types of literals are not marked by attributes of foreign types but given by `(literal ...)` items ([Lexical structure and syntax](syntax.md#literals) section 8).
- The attribute `@clone` is only for types with carrier `obj` (others report `int: @clone is for a type carried as obj; found word`), and says that code compiled to Rust stores its Rust type directly and copies it by `Clone` (types for which the host itself implements `Foreign + Clone`: mba's `term`, the toy's `sym`); without it, compiled code stores the value in an `Rc`, and the Rust type need not implement `Clone` or `Foreign` (library types, `regex::Regex`): a function taking `&T` borrows, and one taking `T` can only get it at the program's last use of the value ([Using Rust libraries: tenonc](tenonc.md#library-types) section 4). In the process, an `obj` value is always `Value::Obj`.
- Foreign values are compared and written out only through traits ([Traits and impls](traits.md#builtin-traits) section 7): the source that registers the type writes `extern` impls of `eq` and `show` for it, and values of a foreign type without impls cannot be compared or written out. When the Rust type implements `PartialEq`, `Display` or `Debug`, the impls may point at the rt generic functions `tenon_lang::rt::eq`, `display` and `debug`, and the library writes no code ([Using Rust libraries: tenonc](tenonc.md#traits) section 5). For how a host's Rust types are registered, see [How a host registers](host.md) sections 2.1 and 7. For a type with type parameters, the elements it stores are language values (`Value`), and the Rust side does not distinguish them by parameter; type parameters exist only in the check.
- std's foreign types: `num`'s `(foreign @rust u64 num word)`, `(foreign @rust f64 f64 float)`, `(foreign @rust u8 u8 word)` and the other seven integer types, and `(foreign @rust f32 f32 float)`; `io`'s `(foreign @rust std::sync::Arc<str> text str)`; and `list`'s `(foreign @brackets @rust std::vec::Vec<a> (array a) seq)`. The values of numbers, floats, text and lists are exactly the values of these four carriers. std writes no junctions: how a list is handed to the next step at a junction is given by the `@junction` and `@convert` definitions of the program or a library ([Evaluation](evaluation.md#choosing) section 3.2). `--show-builtins` writes each module's `(foreign ...)` items at the start of the module (without the Rust-side `@rust` and `@clone`).

<a id="rt"></a>
### 1.2 std's Rust functions

The Rust functions and Rust traits declared by std's sources are in the crate `tenon_std`, one module per std module (`tenon_std::num`, `io`, `list`, `pipe`, `time`; `f64`'s is `tenon_std::float`, where `f64`'s operators and `show` impls are too), and the crate root also holds std's registration `tenon_std::library()`. Like a host, std's Rust uses only `tenon-lang`'s public names, and of `tenon_lang::rt` (the runtime of code compiled to Rust) only the `pub` items (the start of [How a host registers](host.md)). They are all typed host functions ([How a host registers](host.md) section 3); when a declaration is polymorphic they are generic, and function parameters and constraint dictionaries are generic type parameters too: function parameters `&S` (`S: Step<A, B>`), `&C` (`C: Cond<A>`), `&[S]` (`tenon_std::list::map<A, B, S: Step<A, B>>(cx: &Cx, f: &S, l: Vec<A>)`), dictionaries (`tenon_std::list::distinct<A, E: Eq<A>>(cx: &Cx, eq: &E, l: Vec<A>)`, and for `(impl (eq [a]) ...)`, `tenon_std::num::eq_list<A, E: Eq<A>>(cx, eq, x: &[A], y: &[A])`); `print` takes `&[&dyn Apply<Arc<str>>]`, and `assert` is `assert(c: bool, msg: &str)` (`msg` is text; when not written, the previous step's output fills it in). Code compiled to Rust calls them with its own types and the generated dictionary types, like host functions; in the process they are instantiated on `Value`, `RunDict`, `RunStep` and `RunCond` and registered by `typed!` (`tenon_std::pipe::id::<Value>`, `tenon_std::list::distinct::<Value, RunDict>`, `tenon_std::list::map::<Value, Value, RunStep<Value, Value>>`). The Rust traits of the traits are `tenon_std::num::Eq`, `Ord`, `Arith`, `Number` and `tenon_std::io::Show`, and std implements them for `RunDict` with `run_dict!`. Structural impls are marked `@structural` in the source (`num.tn`, `io.tn`); std's Rust does not mark them again. The operators' code is here too: the impls of `num`'s `== < <= + - * /` and prefix `-` are `tenon_std::num::eq_num`, `less_num`, `le_num`, `add`, `sub`, `mul`, `div` and `neg` (ordinary functions on `u64`, with wrapping arithmetic), and `!` is `tenon_std::num::not`; `&&` and `||` are `@inline` definitions on `if` (`tenon_std::pipe::if_then`) and have no Rust function of their own.

<a id="opt"></a>
## 2. Module opt

Values that may be absent. `X?` is how `(opt X)` is written, and it is printed that way too ([Values, types and pipelines](pipeline.md#opt) section 3).

```
(type @postfix @default else (opt a) <none | some: a>)
@inline (opt.else d x)
```

- `(opt a)`: a value of `a` (`some v`) or none; the tags `none` and `some` are this alias's constructors ([Sum types, case and type aliases](sums.md#tags) section 3), and `case` takes it apart. `@postfix` lets `X?` write it, and `@default else` makes giving an `X?` where an `X` is needed report an error that suggests writing `else` ([Sum types, case and type aliases](sums.md#default) section 7).
- `(else d x)`: the `@inline` definition `(def @inline (else d x) (case (some v) v none d x))`, used as `(else d:a x:a?) a`: when `x` has a value it gives it, and when none it gives `d`; see [Expressions](expressions.md#numeric-functions) section 3.

```
(else 0 (list.index 5 l))      # 0
l |> (index 1) |> (else 0)       # 2
```

<a id="list"></a>
## 3. Module list

Lists: an ordered sequence of values of one type, first one first, no dedup ([Values, types and pipelines](pipeline.md#lists) section 2). `[a]` is how `(array a)` is written, and it is printed that way too.

```
(foreign @brackets (array a) seq)
(extern @pure (list.filter c:a->num l:[a]) [a])
(extern @pure (list.any c:a->num l:[a]) num)
(extern @pure (list.all c:a->num l:[a]) num)
(extern @pure (list.empty) [a])
(extern @pure (list.index i:num l:[a]) a?)
(extern @pure (list.distinct l:[a]) [a] where a: eq)
(extern @pure (list.map f:a->b l:[a]) [b])
(extern @pure (list.flat_map f:a->[b] l:[a]) [b])
(extern @pure (list.filter_map f:a->b? l:[a]) [b])
(extern @pure (list.one x:a) [a])
(extern @pure (list.concat x:[a] y:[a]) [a])
```

| Function | Meaning | Empty list, order |
|---|---|---|
| `(filter C)` | Evaluates `C` on each element alone and keeps only those where it holds | Keeps the original order; an empty list gives an empty list |
| `(any C)`, `(all C)` | Some element alone satisfies `C`; the list is not empty and every element alone satisfies it ([Expressions](expressions.md#numeric-functions) section 3) | Both give 0 on an empty list; `(any 1)` means "the list is not empty" |
| `empty` | The empty list, a value; its type `[a]` is settled by where it is used | — |
| `(index I R)` | The `I`th (from 0) element of `R`, giving `a?` ([Expressions](expressions.md#numeric-functions) section 3) | none when `I` is out of range |
| `distinct` | Removes repeated elements, keeping the first occurrence of each (equality by the `eq` of the element type, [Values, types and pipelines](pipeline.md#equality-printing) section 5). No other function in the language dedups | Keeps the order of first occurrence |
| `(map f)` | Calls `f` on each element, results in the original order; when `f` gives a list, that list is one element of the result, not joined. An ordinary function: `map` itself calls `f` on each element, not through a junction | An empty list gives an empty list |
| `(flat_map f)` | Calls `f` on each element and joins the lists it gives in the original order | An empty list gives an empty list |
| `(filter_map f)` | Calls `f` on each element and keeps the values carried by the results that have one, in the original order, dropping none | An empty list gives an empty list |
| `one` | The list holding only `x`; when `x` is a list it gives the list holding only that list | — |
| `(concat X)` | The elements of `x`, followed by the elements of `y` (`g \|> (concat X)` puts `X` first). std has no operator such as `++` | When one side is empty, the other side |

`C` is a condition (`a->num`, non-0 is true), and `f` is a function parameter; the step written there reads each element ([Evaluation](evaluation.md#operator-reading) section 5). `map`, `flat_map` and `filter_map` are ordinary functions, and the `map`, `each` and `keep_some` in the example set of junctions are written with them.

```
l |> (filter (id > 1))                         # [2]
(print (any (id > 1) l) (all (id > 1) l))     # 1 0
l |> (concat (list.one 1)) |> distinct          # [1, 2]
(print (l |> (flat_map dup)) (l |> (map dup)))  # [1, 1, 2, 2] [[1, 1], [2, 2]]
(list.filter_map (index 1) (list.one l))      # [2]
```

<a id="pipe"></a>
## 4. Module pipe

Pipeline combinators.

```
(extern @pure (pipe.id x:a) a)
(extern @pure (pipe.union p:[a]->[b]... l:[a]) [b])
(extern (pipe.first p:[a]->[a]... l:[a]) [a] where a: eq)
(extern (pipe.if c:a->num @tail p:a->b @tail q:a->b x:a) b)
(extern @pure (pipe.same r:a? x:a?) num where a: eq)
```

| Function | Meaning | Empty list, order |
|---|---|---|
| `id` | Gives the value it got unchanged | — |
| `(union a b ...)` | Each runs on the same value it got; the outputs are joined in branch order, no dedup | A branch giving an empty list just adds nothing; `(union)` with no branches gives an empty list |
| `(first a b ...)` | Runs them in turn and returns the first result that is not empty and differs from the value it got; if there is none, returns the value it got. "Differs" is by the elements' `eq` | `(first)` with no branches gives an empty list |
| `(if C a b)` | Evaluates `C` on `x`; when true runs `a`, otherwise runs `b` (write `id` to do nothing), and gives the value it gives; the two branches give the same type, and the condition reads the whole `x`, so for a list, the whole list. `a` and `b` carry `@tail`: when `if` is in tail position, the branch that runs is also in tail position | — |
| `(same r)` | A numeric function: 1 when `r` and `x` both have values and are equal, 0 when either is none (an element is taken as `some` through `@convert some`, [Expressions](expressions.md#numeric-functions) section 3) | Comparing the first elements of two empty lists gives 0 |

`a |> b` is not a function: it runs in order, hands the previous step's value to the next step, and is a scope; `... |> t` starts from the value of the variable `t` and drops the previous step's value ([Evaluation](evaluation.md#passing) section 2). Loops are `def`s written recursively; the language has no loop syntax. A `def` calling itself in tail position does not add a level, so the number of iterations is not limited ([Function definitions](functions.md#redefinition-recursion) section 6).

```
l |> (union id (filter (id > 1)))                # [1, 2, 2]
l |> (first (filter (id > 5)) (map inc))         # [2, 3]
l |> (if (any (id > 1)) (map inc) id)            # [2, 3]
```

<a id="num"></a>
## 5. Module num

Number types, comparison and arithmetic, conditions, and conversions between numbers.

```
(foreign num word)
(literal integer num)
(foreign f64 float)
(literal float f64)
(foreign u8 word)
(foreign u16 word)
(foreign u32 word)
(foreign i8 word)
(foreign i16 word)
(foreign i32 word)
(foreign i64 word)
(foreign f32 float)
(literal integer u8 num.u8_literal)
...
(literal integer i64 num.i64_literal)
(literal float f32 num.f32_literal)
(extern @pure (num.u8_literal @literal digits) u8)
...
(extern @pure (num.f32_literal @literal digits) f32)
(infix left 1 ||)
(infix left 2 &&)
(prefix 3 !)
(infix none 4 == != < <= > >=)
(infix left 5 + -)
(infix left 6 * /)
(prefix 7 -)
(extern @pure (num.inf) f64)
(extern @pure (num.nan) f64)
(extern @prefix @pure (num.! a:num) num)
(trait @equality (eq a) @pure (== x:a y:a) num)
(trait @order (ord a) @pure (< x:a y:a) num @pure (<= x:a y:a) num)
(trait (arith a) @pure (+ x:a y:a) a @pure (- x:a y:a) a @pure (* x:a y:a) a @pure (/ x:a y:a) a @prefix @pure (- x:a) a)
(trait (number a) @pure (bits x:a) num @pure (float_value x:a) f64 @pure (kind x:a) num)
(impl @structural (eq num) (extern @pure (== x:num y:num) num))
(impl @structural (eq f64) (extern @pure (== x:f64 y:f64) num))
(impl @structural (eq text) (extern @pure (== x:text y:text) num))
(impl @structural (eq [a]) (extern @pure (== x:[a] y:[a]) num where a: eq))
(impl @structural (eq a?) (extern @pure (== x:a? y:a?) num where a: eq))
(impl (ord num) (extern @pure (< x:num y:num) num) (extern @pure (<= x:num y:num) num))
(impl (ord f64) (extern @pure (< x:f64 y:f64) num) (extern @pure (<= x:f64 y:f64) num))
(impl (ord text) (extern @pure (< x:text y:text) num) (extern @pure (<= x:text y:text) num))
(impl (arith num)
  (extern @pure (+ x:num y:num) num)
  (extern @pure (- x:num y:num) num)
  (extern @pure (* x:num y:num) num)
  (extern @pure (/ x:num y:num) num)
  (extern @prefix @pure (- x:num) num))
(impl (arith f64)
  (extern @pure (+ x:f64 y:f64) f64)
  (extern @pure (- x:f64 y:f64) f64)
  (extern @pure (* x:f64 y:f64) f64)
  (extern @pure (/ x:f64 y:f64) f64)
  (extern @prefix @pure (- x:f64) f64))
(impl @structural (eq T) ...)  (impl (ord T) ...)  (impl (arith T) ...)   # T is u8 u16 u32 i8 i16 i32 i64 f32
(impl (number T) (extern @pure (bits x:T) num) (extern @pure (float_value x:T) f64) (extern @pure (kind x:T) num))   # T is each of the ten number types
(extern @pure (num.num x:a) num where a: number)
(extern @pure (num.T x:a) T where a: number)   # T is u8 u16 u32 i8 i16 i32 i64 f64 f32
@inline (num.!= x y)
@inline (num.&& a b)
@inline (num.|| a b)
@inline (num.> x y)
@inline (num.>= x y)
```

- `num`: integers from 0 to 2^64 - 1, arithmetic wraps around modulo 2^64, no infinity (a library defines what "no limit" means, [Variables and scope](variables.md#global-values) section 2); `(literal integer num)` makes it the type of integer literals without a suffix ([Lexical structure and syntax](syntax.md#literals) section 8), and the value is the `u64` the core reads, used directly.
- `f64`: IEEE 754 double-precision floats, carrier `float`; `(literal float f64)` makes it the type of float literals without a suffix (`1.5`, `2.0e-3`), and the value is the `f64` the core reads, used directly. Operations follow IEEE 754: `+ - * /` round by IEEE, dividing by 0 gives `inf` or `-inf`, and `0.0 / 0.0` gives `nan`, none of them errors; prefix `-` flips the sign (`-0.0` is negative zero); `==` compares by IEEE: `nan` equals nothing (not even itself), and `0.0 == -0.0` is 1; `(eq f64)` is marked `@structural`, so `Value::same`, `distinct`, `same`, `first` and memo comparisons use the same equality, and there is no bitwise equality (`distinct` keeps every `nan` and treats `0.0` and `-0.0` as one). `<` and `<=` give 0 when there is a `nan`, so comparing with `nan` gives 0 for `== < <= > >=` and 1 for `!=`, as in IEEE. `num` and `f64` do not mix in arithmetic: `1 + 1.5` is the check error `1 + 1.5 has operands of two types: num and f64`, and `1.5 == 1` reports `1.5 == 1 compares f64 and num`; number types convert to each other only explicitly, through the conversion functions (below). The code is typed host functions in `tenon_std::float`.
- `u8 u16 u32 i8 i16 i32 i64`: 8, 16 and 32-bit unsigned and 8, 16, 32 and 64-bit signed (two's complement) integers, carrier `word`: the machine word stores Rust's `x as u64`, that is, zero-extended for unsigned and sign-extended for signed, to 64 bits; compiled, they are the Rust types of the same name. `u64` is `num`; there is no other type. Literals take the type name as a suffix: `200u8`, `5i32`, `0xff_i8` (a suffix starting with a–f needs `_`, [Lexical structure and syntax](syntax.md#literals) section 8); a number is accepted as long as it is less than 2^n (n is the type's bit width), and the value is its bit pattern in n bits: `255i8` and `0xff_i8` are -1, `128i8` is -128, and `-128i8` is the negation of `128i8`, also -128; one not less than 2^n is a read error, reported on the literal (`256u8: number too large; u8 literals are at most 255`). All operations wrap around (modulo 2^n): `+ - *` are like Rust's `wrapping_*`; `/` truncates toward 0, dividing by 0 gives all ones (the maximum for unsigned, -1 for signed, like `num`, the RISC-V convention), and the minimum divided by -1 wraps to the minimum; prefix `-` is wrapping negation (`-(-128i8)` is -128); signed types compare as signed. `show` writes decimal, without a suffix, with `-` for negatives. `eq` is marked `@structural`.
- `f32`: IEEE 754 single-precision floats, carrier `float` (in the process, the value widened losslessly to `f64`; compiled, Rust's `f32`). Literals take the suffix `f32` (`1.5_f32`; float suffixes are bound separately from integer ones, so `5_f32` is an unknown suffix), and the value is the `f32` nearest to the number; one beyond the largest finite `f32` is a read error (`1.0e39_f32: number too large; f32 literals are at most 3.4028235e38`), and ones too small round to `0.0`. Operations are as for `f64`, except each operation rounds to single precision (that is, Rust's `f32` operations); `show` writes as for `f64`, with the shortest digits that read back as the same `f32` (`0.1_f32` writes `0.1`, while `f64` writes `0.10000000149011612`). `eq` is marked `@structural`.
- The conversion functions of these literals, `num.u8_literal` and so on, are `@pure` `extern`s with one `@literal` parameter, and a program cannot call them (`u8_literal converts literals; a program does not call it`); the check calls one once when it reads a literal (when its code is installed), a number it does not accept is a read error at that time, and it converts again when the program starts.
- The ten number types `num u8 u16 u32 i8 i16 i32 i64 f64 f32` are all in `num`, because literal bindings are visible only in opened modules ([Lexical structure and syntax](syntax.md#literals) section 8). Different number types do not mix in arithmetic: `1i32 + 1` reports `1i32 + 1 has operands of two types: i32 and num`.
- The trait `number`: numbers; the conversion functions read it. Three methods: `bits` is an integer's 64-bit two's complement (sign-extended for signed; for floats, the bits of the `f64` it equals), `float_value` is the nearest `f64` (`f32` widens losslessly), and `kind` is the kind: 0 unsigned, 1 signed, 2 float. All ten number types implement it (in Rust, `tenon_std::num::Number`).
- Conversion: each number type `T` has a function of the same name, `(T x:a) T where a: number`, which takes any number type and gives, bit for bit, Rust's `x as T`: between integers it keeps the bits, truncates to the width, and sign-extends from signed types (`(u8 300)` is 44, `(u8 (-1i32))` is 255, `(num (-1i8))` is 18446744073709551615); float to integer rounds toward 0 and saturates, with NaN giving 0 (`(u8 (-1.5))` is 0, `(i32 inf)` is 2147483647); to float gives the nearest one (`(f32 16777217)` is `16777216.0`, `(f32 1.0e300)` is `inf`). The code takes one `as` from `u64`, `i64` or `f64` by `kind`; integers do not go through `f64`, so there is no double rounding (`(f32 x)` for an `i64` `x` is Rust's `x as f32`). Types and functions are separate namespaces, so the function `num` and the type `num`, and the function `f64`, the type `f64` and the module `f64`, exist side by side (`(f64 3)` is the function, `f64.round` is the `round` of module `f64`). The signature of `(def (twice x) (f64 x) * 2.0)` is `(twice x:a) f64 where a: number`.
- The operator declarations: `||` 1, `&&` 2, `!` 3 (prefix), comparisons 4 (non-associative, `a < b < c` is an error), `+ -` 5, `* /` 6, all left-associative, `-` 7 (prefix); `!a < b` is `!(a < b)`, `!a && b` is `(!a) && b`, and `-a * b` is `(-a) * b` ([Lexical structure and syntax](syntax.md#fixity) section 7). A source that opens `num` (every program) sees them from its start, and another visible declaration for the same symbol (both infix or both prefix) is an error.
- `inf`, `nan`: the +∞ (greater than every other `f64`; `-inf` is −∞) and NaN (equal to nothing, not even itself; also `0.0 / 0.0`) of `f64`, `extern`s with no parameters (`tenon_std::float::inf`, `nan`).
- `! && ||`: conditions, giving 1 or 0; `&&` and `||` short-circuit from left to right (section 1). The code of `!` and of the `num` and `text` impls of `eq`, `ord` and `arith` is typed host functions in `tenon_std::num` (section 1.2; `f64`'s are in `tenon_std::float`, `f32`'s in `tenon_std::float::f32`, and those of `u8` ... `i64` in `tenon_std::int::u8` ... `int::i64`), called like other builtin functions.
- `&&` and `||` are `@inline` definitions on `if`: `(def @inline (&& a b) (if (a == 0) 0 (if b 1 0 a) a))`, `(def @inline (|| a b) (if (a == 0) (if b 1 0 a) 1 a))`; `b` reads the value of the step it is in, not the `a` that `if` gives it ([Evaluation](evaluation.md#operator-reading) section 5).
- The traits `eq`, `ord` and `arith` and their impls, and the `eq` and `ord` of tuples, are given by the language's rules: [Traits and impls](traits.md#builtin-traits) section 7. `@equality` and `@order` mark the two traits the core uses (`==`, `distinct`, `same` and `first` use `eq`; `<` and `<=` use `ord`).
- `!= > >=` are `@inline` definitions: `(def @inline (!= x y) !(x == y))`, `(def @inline (> x y) y < x)`, `(def @inline (>= x y) y <= x)`.
- For what each operation gives (wrapping, dividing by 0) see [Expressions](expressions.md#arithmetic) section 2; for how operator expressions are read, see section 1 of the same file.

```
(print (5 - 7) (7 / 0) (-1) (1 < 2 && 2 < 3))   # 18446744073709551614 18446744073709551615 18446744073709551615 1
l |> (id != 1)                                   # [0, 1]
```

<a id="io"></a>
## 6. Module io

Text, and what a program writes out and checks.

```
(foreign text str)
(literal string text io.of_literal)
(extern @pure (io.of_literal @literal s) text)
(extern (io.print x:a...) where a: show)
(extern (io.assert c:num msg:text))
(trait @display (show a) @pure (show x:a) text)
(impl @structural (show num) (extern @pure (show x:num) text))
(impl (show f64) (extern @pure (show x:f64) text))
(impl (show T) (extern @pure (show x:T) text))   # T is u8 u16 u32 i8 i16 i32 i64 f32
(impl @structural (show text) (extern @pure (show x:text) text))
(impl (show [a]) (extern @pure (show x:[a]) text where a: show))
(impl (show a?) (extern @pure (show x:a?) text where a: show))
```

| Function | Meaning |
|---|---|
| `text` | Text; `(literal string text io.of_literal)` makes it the type of string literals |
| `of_literal` | The conversion of string literals: when the program starts, it turns the content of each string literal, with escapes removed, into text (`tenon_std::io::of_literal`, taking `&str`); its parameter is marked `@literal`, and a program cannot call it ([Lexical structure and syntax](syntax.md#literals) section 8) |
| `(print X ...)` | No return value: first evaluates the values in written order, then writes each by the `show` of its type ([Traits and impls](traits.md#builtin-traits) section 7), separated by spaces and ending with a newline, to the run's output sink (`Cx::output`, [How a host registers](host.md) sections 4 and 6; stderr when the host gives none), and passes on the value it got unchanged. Each value: an expression is evaluated like a `num` parameter and written as a decimal number; text as is; variables and steps (calls, pipelines in parentheses) are written by their value ([Values, types and pipelines](pipeline.md#equality-printing) section 5): a list is written `[a, b, ...]`, a single element is written as just that element, none is written `none`, and an alias's value by its `show`; a function name written alone follows the rule of [Evaluation](evaluation.md#bare-names) section 4: when only the last parameter is missing and there is a previous step's output, it is evaluated and the result written (on a list, `l \|> (print inc)` maps by the junction rules and writes `[2, 3]`); otherwise (at the start of the program's top level there is no previous step's output, or other parameters are also missing) it is a function value, function types have no `show`, and the check reports an error (`print writes inc: num->num has no show: function values have no impls`; the same for function variables and for forms that give a function value or a value containing one); other names are read as expressions, and a name that is not a variable or function is an unknown name (`unknown name zzz`) |
| `(assert C "MSG")` | No return value: evaluates `C` once; when not 0 it passes on the value it got unchanged; when 0 this run ends with the error `MSG` (a runtime error, returned like other errors, not a panic, [Checks and warnings](errors.md#runtime)) |
| `show` | The method of the trait `show`: how a value is written, used by `print` and by the program's value ([Traits and impls](traits.md#builtin-traits) section 7). The `num` impl writes decimal (the largest number writes `18446744073709551615`), and those of `u8` ... `i64` also write decimal, without a suffix, with `-` for negatives; for `f64` and `f32` see below; a tuple's is given by the language's rules and written `(a, b, ...)` |

```
l |> (print "l" l (show 3)) |> (assert (any 1) "empty")    # writes l [1, 2] 3, gives [1, 2]
(print "x") |> (assert 0 "stop")                          # writes x, the run ends with the error stop
```

- The `show` of `f64` writes the shortest text that reads back as the same value, always with a decimal point, so it reads back as a float literal: it takes Rust's `{:?}` (the shortest decimal digits that read back; an exponent when the absolute value is less than `1.0e-4` or not less than `1.0e16`), and when that has no decimal point before the exponent (`1e20`, `1e-7`), adds `.0`: `1.0`, `0.1`, `1000000000000000.0`, `1.0e16`, `1.0e20`, `1.0e-5`, `1.5e300`, `5.0e-324`; `-0.0` writes `-0.0`. Infinities and NaN write `inf`, `-inf` and `nan`, and negatives have `-`; these also read back as the same value: `-1.5` is prefix `-` applied to `1.5`, `-inf` is it applied to `inf`, and `nan` is `num`'s `nan` (section 5). Not marked `@structural`. The `show` of `f32` is the same, with the digits of Rust's `{:?}` for `f32` (the shortest digits that read back as the same `f32`).

<a id="time"></a>
## 7. Module time

```
(extern (time.clock) num)
```

`clock` is the number of milliseconds since the process first read the clock; it has no parameters and does not carry `@pure` (each call reads the clock). A program writes time limits with it and its own variables ([Variables and scope](variables.md#time) section 3). The clock is std's Rust: `tenon_std::time::clock` gives milliseconds and `tenon_std::time::clock_ns` gives nanoseconds of the same clock, which a host's library uses to compare against its own time limits ([How a host registers](host.md) section 8); the core has no clock and no deadline.

<a id="f64"></a>
## 8. Module f64

Rounding floats to integer values. The type `f64`, its literals, operators, `inf`, `nan` and the conversions between numbers are in `num` and `io` (sections 5 and 6), visible to every program; this module is opened by no library (its short names such as `round` would clash with a program's own definitions, [Names and modules](modules.md#lookup) section 4). A program writes `(import "f64")` and then uses the short names, or `(import @qualified "f64")` and then writes the full name `f64.round`; with neither, writing `round` reports `unknown name round; round is f64.round, which this program does not import: (import "f64")`. The module `f64` and `num`'s function `f64` exist side by side. The Rust code is in `tenon_std::float` (the source writes `(rust tenon_std::float)`: a Rust module named `f64` would shadow the primitive type `f64`).

```
(extern @pure (f64.round x:f64) f64)
(extern @pure (f64.floor x:f64) f64)
(extern @pure (f64.ceil x:f64) f64)
```

| Function | Meaning |
|---|---|
| `(round X)` | The nearest integer value, with halves going away from 0 (`2.5` gives `3.0`, `-2.5` gives `-3.0`), still an `f64`; infinities and NaN unchanged |
| `(floor X)`, `(ceil X)` | The largest integer value not greater than `X`, and the smallest not less than `X`, still an `f64` (`floor (-1.5)` is `-2.0`); infinities and NaN unchanged |

They only take `f64`; an `f32` is first converted to `f64` (losslessly), and to get an `f32` after rounding, convert it back (`(f32 (round (f64 x)))`); to get an integer type, use the conversion functions (`(num (round x))`, `(i64 (floor x))`, saturating, section 5).

```
(import "f64")
(print (round 2.5) (num (round 2.5)) (floor (-1.5)) (i64 (ceil (-1.5))) (num 2.7) (num nan))   # 3.0 3 -2.0 -1 2 0
```
