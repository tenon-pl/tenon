# Changelog

## Unreleased

- `Error::message` and `Display` of an error of a library function run in process are its text alone, as in a compiled
  program; `Error::function` gives the function, and `report` writes `PATH:LINE:COL: M.NAME: MESSAGE` as before.
- The error of a type without a trait says to write an `impl` only where that module may: `text has no arith`, and
  `(result num text) has no show: take the value apart with case`.
- A release build starts faster: the declarations of a library's source that no program opens, as std's `std.text`,
  `std.dict`, `std.f64` and `std.sys`, are read by the first import that reaches it, not by `install`. Programs and their
  errors are the same. An error in such a source is given by the import there; a debug build and `check` still read every
  source. `Registry::builtins` gives `&'static [&'static Builtin]` and reads the sources not read yet.
- The name of each module of a library starts with the library's name: std's are `std.list`, `std.num`, `std.text`, and so
  on. An import writes the whole name, `(import std.text)`; the rest of a program may leave `std.` out, as the next item
  says. `(import text)` reads only a file `text.tn`, which a program may now have beside `std.text`. A library registers
  and names its sources without its own name (`Library::source("text", ...)`, `typed("text.trim", ...)`), and the source
  named as the library is the library's name alone. `tenon_rust::host_registration` and `Build::registration` take the
  library's name in place of its modules. Positions in a library's source name its module's path, `toy.tn` for `toy`.
- A name with a module may leave out the front of the module's name: `geo.step` is `lib.a.geo.step`. `M.n` is looked up
  in the modules opened or imported there whose name is `M` or ends in `.M`: the one named exactly `M` first, then the module it is written
  in, then the others, among which the types choose as they do for a name of several opened modules. Full names work as
  before. Messages, signatures and the listings of `:browse` write as little of the module's name as names it there.
- A `@junction` or a `@convert` counts only in its own module, unless it is written with the new attribute `@export`:
  `(def @export @junction (apply step x) (step x))`. An exported one counts also in each module that writes
  `(import M)` itself, and for a module every program opens in all programs and files; `(import @qualified M)` brings
  none, nor does the import of a module that imports `M`. Before, those of every module read in counted, so the private
  junctions of a file could change or break its importer. A file or a host's source that gives its junctions to others
  now writes `@export` on each. Two equal definitions are an error only where both count in one module. Where one that
  would fit does not count, the error says which, why and what to write.
- An error of an `extern` that writes a type of its library names that type; it was
  `the table of declarations is needed while it is read`, with no place.
- A debug build no longer panics where a program defines a `@junction` or a `@convert` of another module anew after a
  module that took it was read.
- The module `std.result`, which every program opens, has the type `(result a e)`, `<ok: a | err: e>`, of what can fail;
  `must` and `check` end the run with what an `err` carries.
- A Rust function that gives `Result<T, E>` may be declared a `result`, `(extern (parse s:text) (result num text))`: its
  `Err` is then an `err` the program handles, with the text `Display` writes or the error as a library type, a number, a
  tuple. Declared `T`, an `Err` ends the run as before. A `result` is given and taken wherever `X?` is: in lists,
  options and tuples, `&Result<T, E>`, `@mut` parameters, what `@closure` functions take and give, generic functions.
- A host's typed function gives and takes `Result<T, E>` for a `(result a e)`; an `E` of `tenon_lang::Error` is its own
  failure, as before. `@rust Result` marks the type so held, as `@rust Option` does that of an `Option`. `Value::ok`,
  `Value::err`, `as_result` and `into_result` make and read its values.
- The `extern` method of an `impl` for a type with type variables, `(impl (counts [a]) (extern (count_of x:[a]) num))`, is
  called on values of every type in a compiled program. On a list of lists, options or tuples it was
  `it is generic, and rustc cannot infer its type arguments`.
- What a `@closure` function gives may be a list, option or tuple of lists, options or tuples, as the argument of any
  function may.
- A string literal writes a line end as `\n` and a tab as `\t`.
- The module `std.sys` reads and writes files (`read`, `write`, `append`), standard input (`stdin`) and the program's
  arguments (`args`). What can fail gives a `(result T text)`. It is a library of its own,
  `tenon_std::sys::library()`: the command `tenon` and what `tenonc build` and `tenonc tenon` make have it, a Rust
  host adds it, and a Python program calls `tenon.use_sys()`.
- `tenon FILE.tn ARG...`, `tenon -e SOURCE ARG...`, `tenon - ARG...` and a program of `tenonc build` give the program
  arguments. Before, `tenon` took more than one argument as wrong usage.
- A host gives a program its arguments by `Options::args`, which `Cx::args` reads, and names by `Library::optional` a
  module it may leave out, whose import then says that the host does not provide it.
- The Python module `tenon` and those of `tenonc python` install their libraries at the first program or session, not
  when they are imported (`tenon_py::module_with_sys`; `tenon_py::module` is as before).
- The failure of a library function inside a `def` of a library's source is at the program's call of that `def`; it was
  at a place in the library's source.
- An unknown name that a `def` of a module not imported defines is said to be of that module, as that of an `extern` is.
- A generic Rust function is called on values of every type where its declaration writes a type variable or a sum in
  another type, with nothing written on the path: `(extern (count xs:[a]) num)` for `fn count<A>(xs: &[A]) -> i64` on
  texts, lists, options, tuples, sums, functions and library types of any carrier, also as `Vec<A>`, `Option<A>`,
  `&[Vec<A>]`, `&[(A, String)]`, `&mut Vec<A>`, `Dict<K, Vec<A>>`, and in what a `@closure` function takes and gives.
  Most of these were `it is generic, and rustc cannot infer its type arguments`.
- A library type with `@clone`, a list and a map are passed by reference inside other types too, and a list, a map or a
  library type with type parameters that holds lists, options or tuples by reference (`&Dict<Arc<str>, List<i64>>`).
- A Rust function that takes a `Step` or `Cond` of another type than the function declared is one error that names the
  parameter and both types, compiled and in process: `` its parameter for f:num->point takes `Step<i64, Point>`, and the
  function is passed as `Step<i64, Rc<Point>>` ... ``. It was rustc's own message.
- An unknown name in a program that opens two modules with a function of one name is `unknown name kept`; the error
  was that the other name is ambiguous.
- An error in an item of a library's source is at its place, `PATH:LINE:COL`, at the word it is about, in every command
  and from `install` and `check`, which wrote `the source of M: line N: ...`. It is at the item that has the mistake:
  one in a `(type ...)` was reported at an `extern` that takes the type, one in an `(infix ...)` at the operator's
  `extern`, a trait written twice at an `extern` that names it. A function declared twice, a name that needs
  `@rust PATH`, a trait without one and code that does not fit its declaration had no place. `Error::message` no longer
  holds the source and the line; `Error::position` does.
- `tenonc` leaves out the errors of calls that a library type without a size causes (`@clone @rust std::path::Path`),
  and says of such a type that its size is not known, whatever its carrier.
- A tag or a field written twice, a field without a name among named ones, a sum type written in a type, and the arguments
  of an unknown type are errors at that word, not after it.
- A name in an `extern` that names no type, such as a misspelled one, is named where the Rust function does not fit it,
  at its place and with the type it may be meant for: `` ... takes `&Tally` for tallly, and no type of that name is
  known here, so it is a type variable (tenonc.md 3.1); did you mean tally? ``. `tenonc tenon` and `python` say the same of
  a type variable that does not run in process. Before, the error wrote rustc's types.
- `@tail` left out before a parameter that takes a `TailParam`, or written before one that takes none, is an error that
  says so, each parameter named. A function whose `TailParam` is called on another type than declared is an error of
  `tenonc tenon` and `python` too; it ran on a value of the wrong type.
- A name that names no type in the result of a function that converts literals is an error of `install`; a literal of it
  ended the check with a panic.
- The errors of `tenonc` name the parameter at fault also where the function takes the run's context: one that takes
  no `&mut`, no `&str` of a literal, another type than its `@rust`, or no function.
- An unclosed parenthesis or string and a `)` too many are errors at their place, `PATH:LINE:COL`, in every command
  and file: in a library source `tenonc` and `install` named no line. The place of an unclosed parenthesis is the
  first one left open, not the start of its item, and only its line is written.
- `tenonc` names a library type whose Rust type does not fit its declaration also in a program with a sum type,
  where it wrote rustc's errors.
- The errors of `tenonc` write a declaration with the type variables its source writes, `(pair x:a y:b z:b)` and
  not `(pair x:a y:a z:a)`.
- A library function declared `fs:A->B...` that takes `&[&dyn Step<A, B>]` is called with one function too, and one
  that takes the run's context and a `&mut [T]` or `&mut str` (`@mut @rust Vec<T>`, `@mut @rust String`) builds.
- A library function that takes the run's context and a function as `&dyn Step<A, B>` builds.
- A library function that takes the run's context may give what borrows it, such as an `impl Iterator`.
- `tenon_lang::rt::eq`, `rt::display` and `rt::debug` of an `impl` are called for a `@clone` type, and one carried by
  `word`, `float` or `str`, as they are written in the docs, without the type argument on the path.
- A library function that takes another number of parameters than declared is one error, also where it takes the
  run's context.
- A Rust type carried by `word`, `float` or `str`, also one of another crate such as `String`, is passed and given in
  every place a signature has, in lists, options and tuples, as a `@mut` copy, by a `@closure` function and by a
  literal. It implements what its carrier asks for and no longer `tenon_lang::rt::Out`.
- A parameter, or a name that a branch of `case` binds, may have the name of a function, global variable, tag,
  type or `def` of its own module, the `def` it is of included, and hides it where it is visible, as it hides
  names of opened modules; the full name, `program.n`, still means the other. Before, it was an error where the
  other was defined before the `def`, and not where it was defined after it. A name printed in a body, a warning
  or an error is written in full where a local name hides it, and a hidden name counts as no read of a global
  variable in `n is defined and never read`.
- A parameter with the name of a tag hides it in patterns too: `(def (f none o) (case (some v) v none none o))` is
  now an error that asks for `opt.none`.
- A name in a pattern is a tag only where an item before gives the tag. Before, a tag defined after a `def` was
  one in its patterns where the `def` used something defined after the tag.
- `(v, k) = ...` in a branch of `case` that binds `v` now gives that `v` a new value; it bound another variable
  that nothing read.
- Among functions of one name of several opened modules, one is ruled out only where an argument, the value
  before or the result surely fits it in no way: `(def (f x) (tw x x))`, where one `tw` takes `x:num y:num` and
  the other `f:num->num x:num`, was taken as the first and is now an error that asks which, as with `x:num`
  written. A `num?` fits no `num??` there.
- A literal argument chooses among functions of one name as a variable of its type does: with `(f l:[num])` and
  `(f o:[text]?)` opened, `(f ["a"])` is the second. One that fit only since its elements went through a
  `@convert` each, as `[1]` for a `[num?]`, is now an error beside a function that takes a list through one.
- A definition of a function, junction or conversion of an imported module sees the global variables defined after
  it in its text, as any `def` does: `(def (m.step n:num) n * k)` before `k = 5` was an error. It and functions of
  the program may call each other, and an item between two definitions of an `@inline` function of another module
  takes the one before it also where it reads a global variable defined later.
- A global variable that only a definition of another module's function reads is no longer reported as never read.
- A `@junction` or a `@convert` counts for the whole source text it stands in, also for the items above it, for `def`s
  and `impl`s as for statements, and so do those of an imported module. Before, a `def` and the definition of a
  variable took those read before them only, so that one expression could mean two things: with
  `(def (f) (tl 3))` between two `@convert`s that fit, `f` took the first and a statement `(tl 3)` the more specific
  one. What its body uses takes it nowhere, and what several use takes those above the first that uses it; where the
  rest of the text would take another there, it is an error. A definition of a variable above an `import` that would
  take one of the import or below it is an error that says to write the import first. A step above the definition of a
  variable that such a body reads is the error of one that reads it before it is defined.
- The name of a type, tag, trait or method is seen only below its item, and those an import brings only below the
  import, as the docs say: `(def (f) (g (a 1)))` above `(type t <a: num>)` ran where `g` was defined below the type.
- A program means the same whatever other programs its process read before. A method of a `trait` with the name of
  a global variable of one of them was an error; where another program had imported the same module first at another
  place of its text, a pattern above the import took a tag of it for the tag; and which of several names a warning
  suggests, and the order of `Compiled::variables`, followed the programs before.
- Types nested deep take time in proportion to the different types in them: with
  `(type (tree a) <leaf | node: ((tree a), a)>)`, every level of `(tree (tree ... num))` doubled the time to read,
  check and compile a program, and so did a tuple of one part twice that functions give on to each other.
- What a type needs of the implementations is looked up once for each trait and type: where the `impl`s for `(box a)`
  of two traits each need both of `a`, every level of a nested type doubled the time to check, run and compile.
- An `impl` written after the definition of a global variable that needs it counts for it, as for a statement.
- A top-level step that uses an `impl`, a `@junction` or a `@convert` before the definition of a global variable
  that its body reads or assigns is an error of the check, which was an internal error when the program ran.
- A name that the pattern of a `case` branch binds, or a parameter of a method of an `impl`, is no use of a
  global variable of that name defined later in the text, which was reported as items that use each other.
- Among functions of one name of several opened modules, a written argument that reads no value, a variable or a
  call with all its arguments, is tried by what it gives, also where one of them takes a function there: inside a
  `def` as at the top level, `(filter (wrap n))` is `list.filter` where `wrap` gives a `num`.
- `num` gains the bit operators `&`, `|`, `^`, `<<`, `>>` and the prefix `~`, methods of the new trait `bitwise`,
  which the eight integer types have. `& << >>` bind as `*` does and `| ^` as `+` does, so `x & 1 == 0` is
  `(x & 1) == 0`. `>>` keeps the sign of a signed type; a count of the width or more shifts every bit out, and a
  negative one counts as 0. A condition is a `num`, so `a & b` written for `a && b` is no type error, and
  `2 & 1` is 0. A program that declares one of `& | ^ << >>` infix or `~` prefix itself is now an error, as for
  `+`: name its operator otherwise.
- std gains: in `list`, `fold`, `reverse`, `take`, `drop`, `slice` (by the positions of `text.slice`),
  `enumerate`, `range` (end left out), `zip`, `find` (giving `a?`), `last`, `contains`, `count`, `sum`, `min`,
  `max`, `sort`, `sort_by` (stable, by the key its function gives for each element) and `group_by` (each key
  once, in order, with its elements), all three with the values or keys that are not `<=` themselves, such as
  NaN, last; in `num`, the traits `zero` (one method without parameters, which `sum`
  starts from; every type with `+` has it) and `power` (`abs`, `pow x n`, integers wrapping; all ten number
  types) and `min` and `max` of two values; in `f64`, `sqrt`, `exp` and `ln`, by the package `libm` so that
  both ways of running give the same bits; in `text`, `upper`, `lower`, `trim`, `starts_with`, `ends_with`,
  `contains`, `replace`, `lines`, `repeat`, `parse` (giving `num?`), `parse_f64` (giving `f64?`), `reverse`,
  `take` and `drop`; in `list` also `starts_with` and `ends_with`; in `opt`, `then` and `is_some` (no `map`,
  which `list.map` would make ambiguous). Names shared between modules (`min`, `max`, `reverse`, `take`,
  `drop`, `slice`, `find`, `contains`, `starts_with`, `ends_with`) are chosen by the types; a program or
  library that defines one of the new names keeps its own, and where an opened library has one too, the types
  choose or the full name is written. A `range` or `repeat` longer than memory holds runs out of memory, which
  ends the process.
- std gains the module `dict`, not opened by default: `(dict k v)` maps keys to values, in ascending key order.
  It has `of` (a map of a list of pairs), `get` (giving `v?`), `put`, `remove`, `length`, `entries`, `keys` and
  `values`, and `==` and `show` (`{a: 1, b: 2}`). Keys need `ord`; NaN keys are the same as none and come last.
  Maps are immutable and share what they have in common, and `get`, `put` and `remove` take time in the logarithm
  of the number of entries. A host takes and gives them as `tenon_std::Dict`. A host library with a module
  named `dict` must rename it.
- A typed host function may take a function of several parameters as a `Step` or `Cond` on the tuple of them
  (`Data` is implemented for tuples), and a Rust trait of a trait may have a method without parameters, which
  `RunDict::call` calls with `()`. Code compiled to Rust makes dictionaries of a trait without a role from a
  program's `def` methods as well as from `extern` ones.

- Where a name written without a module is a function of several opened modules, each a `def` or an `extern`
  with the types of all its parameters written, the types of each use choose one (`docs/evaluation.md` section
  3.7): by the count of the arguments, then by those that fit with no `@convert` and no `@junction`, then by
  those that fit through them; the arguments, the value before a step and where the use goes count. A function
  does not fit where its `where` needs an impl that the types known cannot have: `x = (min [3, 1, 2])` is
  `list.min` and not `num.min`, as no list has `ord`. With
  `(import text)`, `(length "abc")` is `text.length` and `names |> length` is `list.length`. Nothing is chosen by
  order or specificity: where the types of the item or group do not tell, it is an error that lists the
  functions (`the types do not tell which`), and where none fits, one that gives each one's reason
  (`fits none of its functions here`). A function with a parameter of no written type among them is an error
  that names it; other names of several modules stay ambiguous.
- A name written without a module is looked up among the local names, then in its own module, then in the
  opened modules, and the first that has it decides: a program's own `index`, `none`, `opt` or `num` hides
  std's, which are written in full (`list.index`), and prints short. Where its own module does not have it and
  several opened modules do, it is still ambiguous. A parameter or local variable may have the name of a
  function, tag or other name of an opened module, which it hides. An assignment to
  the name of a global variable of an opened module assigns it, as before. `:i NAME` also lists the names hidden.
- Every error with a place in a source is written as one line `PATH:LINE:COL: MESSAGE`, and one without a place
  as `MESSAGE` alone, with no `error: ` before it: read and check errors, errors in an imported file or a
  library's registered source (`std/list.tn`: the library's name and the module's path, never a path of
  the machine), and runtime failures in process, which give the call that failed.
  Columns count characters. A text with no file is `<-e>`, `<stdin>`, `<repl>` (lines counted per item) or
  `<source>`. Messages that named a line of an earlier definition name its full position. `Error` gains
  `position()`, `at()` and `report()`, `Text` gains `named()`, and the Python module and the site write the same
  line.
- A program compiled to Rust gives a place only to the failure of a function declared `@at`, a new attribute of
  `extern` that std's `assert` has: the place is written into the program. A library function's own failure is
  its message alone, without the function's name. Compiled code no longer counts calls: recursion of any depth
  runs, and the error `recursion deeper than ...` is only that of a run in process (`Cx::new()` takes no depth).
  The compiled path and the closure path give the same where a program succeeds; where it fails, both fail, with
  the same `assert` line.
- Patterns of `case` go into what a tag carries, to any depth: `(some (some v))`, `(cons (a, (cons (b, _))))`,
  `(acc ((some v) = .owner))`; and `case` takes a tuple apart: `(case ((some x), (some y)) x + y _ 0 (a, b))`.
  The branches are tried in the order written, and the check tells the values left out and the branches no value
  comes to.
- A tuple written as the value of a `case` is made only in a branch that reads it whole.
- `((a, b), c) = t` takes a tuple in a tuple apart.
- One source text defines a name once: a second `k = VALUE` or `(def (k ...) ...)` in the same file, module, or
  `:{` ... `:}` block of a session is an error that gives the line of the first, as are a second type, trait,
  `impl`, operator declaration and `(literal ...)` item. A later source text (a program that imports the
  module, the next item of a session) may define it again as before.
- A `def` of the name of a function variable or another local variable that the top level of its module bound
  in an earlier source text is an error; it was read, and calls went on using the variable.
- A library's `extern` may refuse a literal 0 (`@nonzero`) and take the `-` right before a decimal literal as part of
  it (`@signed`). Integer literals without a suffix are in the range of the Rust integer type that holds them:
  with `u32`, `0x100000005` is an error.
- `num`, the type of integers without a suffix, is signed: 64-bit two's complement, Rust's `i64`. `3 - 5` is -2 and
  `-1 < 0` holds. `0xffffffffffffffff` is -1.
- The integer type `u64`, with literals `5u64`, takes the place of `i64`, which `num` is.
- A negative position of `text.slice` counts from the end, as in Python: `(text.slice (-2) 5 "hello")` is `"lo"`.
- Dividing an integer by 0 gives 0, and `a % 0` is `a`. A divisor written as the literal 0 (`x / 0`, `x % 0u8`) is an
  error of the check, and `(div a b)` gives a `num?`, none where `b` is 0.
- A decimal literal of a signed type is a number of the type: `128i8` and `255i8` are errors, and `-128i8` is one
  literal. A hexadecimal one is the bits of the type's width: `0xff_i8` is -1.
- A negative index gives none, and a text's positions below 0 are before its start.
- For Rust: each number type is one Rust type wherever a value crosses to Rust: `num` is `i64`, each other number type
  the Rust type of its name (`u64`, `u8`, `f32`, ...), a host's own type the one it is registered with. A typed host
  function, a Rust function `tenonc` calls, a `@closure` or `@mut` parameter that takes or gives another (`usize`,
  `isize`, `bool`, `u32` for a `num`, `f32` for an `f64`) is an error of `install` or of `tenonc` that names both;
  nothing is converted by `as`. std's comparisons, `assert` and the methods of its Rust traits of `eq`, `ord` and
  `number` take and give `i64`, and a compiled program's `Settings::set_word` and `set_float` take a value of the
  variable's Rust type.
- Python gets `num` values from -2^63 to 2^63 - 1.
- An operator declared `extern` that is no method of a trait runs in process on operands of every kind: one whose
  operands and result were not all numbers of the host's own code panicked, or was given none for an `X?`.
- `tenonc tenon` and `tenonc python` take a library function that takes the run's context (`&Cx`) whatever its
  parameters, as `tenonc build` does; before, only one that also had a function parameter. Where rustc cannot infer a generic function's type
  arguments, `tenonc` says so with both ways to write them.
- `tenonc tenon` and `tenonc python` take a library's functions that convert literals (`@literal`), as `tenonc
  build` does, and `tenonc build` takes every result from them it takes from other functions, such as a `Vec`.
- `tenonc` refuses `@structural` on an impl of `eq` or `show` for a library's `obj` type without `@clone`, whose Rust
  type need not implement `Foreign`: write the impl without the mark. Before, `tenonc build` failed on `==` with
  an error of rustc, and in process a value could equal itself where the impl says it does not, and the error of
  a `show` was written as the value.
- `tenonc build` builds a program with a sum type that holds a library type without `@clone`, such as
  `(type box <box: length | empty>)`; before, any such program failed with an error of rustc. A `@structural` impl for
  a sum type that carries a type without a structural impl of the same trait is an error of `tenonc`.
- Programs compiled to Rust take a library's own Rust type carried by `word`, `float` or `str` in a sum type, in a
  global variable and under a `@structural` `eq`, which rustc refused before. A host does not read a global variable
  that holds such a value, but for one of a `word` type itself.
- An `extern` method of a library's `impl` that does not fit its trait (its parameters, result, `@pure`, attributes
  or code) is an error at its place in the source, whether or not the program uses the impl, of every command of
  `tenonc` and of a program that imports the library; before, `tenonc` ended with a Rust panic. `install` gives its
  line. In a release build whose libraries all have code, such a
  method in a source every program opens fails when a program calls it, where it panicked.
- `check` judges libraries as `install` would beside those installed: it finds types and traits in all the libraries
  it is given, where it knew only the installed ones and refused a constraint on a trait of the library itself, and
  reads every source whole, its `impl`s and `def`s too, as a program that imports it.
- A word in an `impl` that is none of its methods, as in `(impl (eq t) junk (def (== x y) 1))`, or anything after
  the `impl` on its line, is an error at its place, in programs and in library sources; before, it was ignored. This
  holds for a `where` written after the methods too: an `impl`'s constraints are inferred.
- A library source that imports a module twice sees its names once; before, its types were ambiguous with
  themselves (`light is ambiguous: w.light and w.light are both visible`).

## 0.1.0

The first release of Tenon, a general-purpose functional language whose programs are pipelines.

```
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(def (square n:num) n * n)
(print (3 |> square))               # 9
(print ([1, 2, 3] |> square))       # [1, 4, 9]
```

`|>` hands a value to the next step, and the program's own `@junction` definitions say how: here a
number goes as it is, and a list element by element.

### Install

| To | Run |
|---|---|
| run programs and the repl (`tenon`) | `cargo install tenon-std` |
| compile programs to Rust (`tenonc`) | `cargo install tenon-rust` |
| use it from Rust | `cargo add tenon-lang tenon-std` |
| use it from Python 3.8 or later | `pip install tenon-lang`, then `import tenon` |
| use it from JavaScript, in a browser or Node 18 or later | `npm install tenon-lang` |

The commands and crates need Rust 1.95 or later. To try it with nothing installed, use the
[repl in the browser](https://tenon-pl.github.io/tenon/en/try.html).

### The language

- Static types, mostly inferred and all fixed before the program runs; generic functions with trait constraints.
- Numbers, text, lists `[1, 2, 3]`, tuples, `X?`, sum types with named fields, and `case`.
- Functions are values, and a call that leaves out its last parameter is one.
- Traits, implementations and `@derive`; operators of your own, with their precedence.
- A program that passes the check fails at run time only by an `assert`, too deep a recursion or a
  failure of a library function.

### Tools and hosts

- `tenon` runs a file, a text or a repl; `tenonc` compiles a program to Rust source or to a binary.
- A `.tn` source can declare a Rust crate and call its functions, with no glue code to write.
- Rust and Python programs can run Tenon, and a host registers types and functions of its own.
- The [documentation](https://tenon-pl.github.io/tenon/) is in English and Chinese, and its examples
  run in the page.

### Known limits

- The language and the Rust API will change between 0.x versions, with no compatibility paths.
- The standard library is small: it has no sorting of lists and no maps or sets, turns no text into
  numbers, and reads no files or input. A host or a Rust crate declared in a `.tn` source can add these.
- Calls nest at most 2000 deep by default, 500 in JavaScript. A call of itself in tail position adds no
  level.
- In Python, a value of a sum type with named fields arrives as a `Tagged` without the names, and a
  Python function cannot be a function of the language.
- In JavaScript there is only the standard library, and a program imports no files.
- Not every Rust signature can be declared: [what `tenonc` does not support](https://tenon-pl.github.io/tenon/en/tenonc.html#unsupported).
- Wheels are built for Linux with glibc 2.17 or later (x86-64, arm64), macOS (arm64, x86-64) and Windows
  (x86-64). Elsewhere pip builds the source distribution, which needs Rust.
