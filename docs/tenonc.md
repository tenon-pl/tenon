# Using Rust libraries: tenonc

Tenon source alone calls a Rust library that does not know Tenon; `tenonc` generates the glue.

See also: [The standard library (std)](std.md#declarations) section 1 for how declarations are written; [How a host registers](host.md#rust) section 10 for the generated code and a host's `build.rs`.

- A **library source** (a `.tn` file) declares the library's package, types and functions, and the program `import`s it.
- `tenonc build` compiles the program to Rust, generates a crate (`Cargo.toml`, `main.rs`) and builds it; the generated code calls the library's functions directly at the declared paths.
- `tenonc tenon` builds a `tenon` with these libraries installed, which runs the same program in process.
- Not one line of the library's code changes: `tenonc` generates all the Rust glue (dependencies, conversion of arguments and results, errors, registration).

<a id="example"></a>
## 1. Example

A library source for the `regex` crate, and a program that uses it.

```text
# regex.tn: a library source, imported as module regex
(import std.num)
(import std.io)
(crate "regex" "1")
(rust regex)

# A compiled regular expression; not compared, not printed.
(foreign @rust regex::Regex regex obj)
# Compile p; a mistake in it is a runtime error.
(extern @rust regex::Regex::new (compile p:text) regex)
# 1 where r matches somewhere in s, else 0.
(extern @rust regex::Regex::is_match (matches r:regex s:text) num)
# The number of groups of r, the whole match counted.
(extern @rust regex::Regex::captures_len (groups r:regex) num)
```

```text
# prog.tn
(import regex)

r = (compile "a+b")
(print (matches r "xaab") (matches r "xb") (groups r))
(print (groups (compile "a(")))
```

- `tenonc build prog.tn` writes the crate `prog` (depending on `regex = "1"`, `tenon-lang` and `tenon-std`), builds it, and writes the path of the executable to stdout.
- Running it writes `1 0 1`, then ends with `regex parse error: ...` (the `Display` of `regex::Error`, several lines, with no place: [Checks and warnings](errors.md#runtime) section 2), exit code 1.
- `tenonc tenon regex.tn` builds `tenon`, and `tenon prog.tn` writes the same thing in process, its error at the call that failed and naming the function: `prog.tn:6:16: regex.compile: regex parse error: ...`.

<details>
<summary>Details</summary>

**The full example** is the test `tenon-rust/tests/`:

| Path | What it is |
|---|---|
| `plain-lib/` | a package that does not depend on Tenon |
| `plain/plain.tn` | its declarations |
| `plain/prog.tn` | a program that calls it |
| `plain/unfit.tn` | declarations that do not fit (section 3.3) |
| `plain/forms.tn` | a function per Rust type of sections 3.1 and 3.2 |
| `build.rs` | the tests of the two commands |
| `tenonc.rs` | the tests of the command line |

</details>

<a id="sources"></a>
## 2. Library sources

A library source declares a Rust package and the types and functions Tenon calls in it.

- A file with a `(crate ...)` or `(rust ...)` item is a library source. Programs and other sources import it as usual, by its path: `(import regex)` reads `regex.tn` in the program's directory, `(import lib.regex)` reads `lib/regex.tn` ([Names and modules](modules.md#import) section 3).
- Once registered it is a registered source, which opens only what it imports: it writes `(import std.num)`, `(import std.io)` and so on for std's types and functions it names (`num`, `text`, ...); `[X]`, `X?` and tuples need no import.
- `(crate "NAME" ["VERSION"] ATTRIBUTE ...)` is the library's Rust package, written into the `Cargo.toml` of the generated crate ([The standard library (std)](std.md#crates) section 1). It comes from crates.io, a directory (`@path`), or a git repository (`@git`, with `@branch`, `@tag` or `@rev`).
- `(rust MODULE)` gives the default Rust path `MODULE::NAME` of `extern` and `foreign`; `@rust PATH` gives one item its own path ([The standard library (std)](std.md#rust-paths) section 1).
- Methods and associated functions are written with their full Rust path, with `self` as the first parameter.
- `(foreign @rust PATH NAME obj)` declares a library type (section 4). A library may also use std's types directly: `num`, the other integer types, `f64`, `f32`, `text`, `[X]`, `X?`, tuples, and `(dict K V)`, as `tenon_std::Dict` ([How a host registers](host.md) section 7).

<details>
<summary>Examples</summary>

Lines of `tenon-rust/tests/plain/plain.tn`; each comment gives the Rust function of `tenon-rust/tests/plain-lib` that the item calls.

```text
(import std.num)
(crate "plain-lib" @path "../plain-lib" @feature "halves" @no_default_features)
(rust plain_lib)

(extern (add a:num b:num) num)                                            # plain_lib::add(a: i64, b: i64) -> i64
(extern @rust plain_lib::nums::mid (mid a:u8 b:u8) u8)                    # plain_lib::nums::mid(a: u8, b: u8) -> u8
(foreign @rust plain_lib::Point point obj)                                # the struct plain_lib::Point
(extern @rust plain_lib::Point::norm (norm p:point) num)                  # Point::norm(&self) -> i64
(extern @rust plain_lib::Point::moved (moved p:point dx:num) point)       # Point::moved(self, dx: i64) -> Point
(extern @rust plain_lib::shapes::chars_of::<&str> (chars_of s:text) num)  # shapes::chars_of<S: AsRef<str>>(s: S) -> i64
(extern @rust plain_lib::impls::chars (chars @rust &str s:text) num)      # impls::chars(s: impl AsRef<str>) -> i64
```

</details>

<details>
<summary>Details</summary>

**The file**

- Only a library source may write `extern`, `foreign`, `(rust ...)`, `(crate ...)` ([Names and modules](modules.md#import) section 3).
- Every library source on the import chain counts.
- A library source may contain `def`, as an ordinary module does.

**`(crate ...)`**

- Its features: `@feature`, `@no_default_features`.

**The run's context**

- A library written for Tenon may take the context of the run, `&tenon_lang::Cx`, as a first parameter that the declaration does not write ([How a host registers](host.md#host-calls) section 10.6): a named function or an operator, with any parameters or none, except a function with a `@closure` parameter. `tenonc build`, `tenonc tenon` and `tenonc python` read it from the function's Rust signature.

**Rust paths**

- The forms of methods and associated functions:
  - `@rust regex::Regex::is_match` (`&self`);
  - `plain_lib::Point::moved` (`self`, taken);
  - `plain_lib::Point::new`.
- A generic function has its type arguments written on the path: `@rust plain_lib::shapes::chars_of::<&str>`. No parentheses inside `::<...>`, and no whitespace but the one after `dyn` (`tenon_lang::rt::debug::<dyn plain_lib::dyns::Figure>`). Where a type parameter is that of a parameter, `@rust TYPE` on the parameter fixes it instead (section 3.1). The path is Rust text as written: only a foreign type's path marks its parameters `$NAME`, and a `$` in an `extern`'s path is an error ([The standard library (std)](std.md#rust-paths) section 1).

</details>

<a id="types"></a>
## 3. Types and Rust shapes

An `extern` declares its parameters and result with Tenon types, and rustc picks the conversion from the library function's Rust signature, or from the Rust type a parameter's `@rust TYPE` names.

- The generated code passes arguments through `rt::Pass` and `rt::Given` and takes the result through `rt::Back` ([How a host registers](host.md#host-calls) section 10.6).
- When the signature does not fit, building the generated crate fails, and `tenonc` maps rustc's errors back to the `extern` items, one line per item per reason (section [3.3](#unfit)).

<a id="params"></a>
### 3.1 Parameters

| Declared type | Rust types the library function may take |
|---|---|
| `num` | `i64`, `&i64` |
| `u8 u16 u32 u64 i8 i16 i32`, `f64`, `f32` | the Rust type of the same name, a reference to it |
| `text` | `&str`, `String`, `&String`, `Box<str>`, `Cow<str>`, `&Path`, `PathBuf`, `&[u8]`, `Vec<u8>`, `Arc<str>`, `&Arc<str>` |
| `text?` | `Option<&str>`, `Option<String>`, `Option<&Path>`, `Option<PathBuf>`, `Option<Arc<str>>`, `Option<&Arc<str>>` |
| `[text]` | `Vec<&str>`, `Vec<String>`, `Vec<PathBuf>`, `&[&str]`, `&[String]`, `Vec<Arc<str>>`, `&[Arc<str>]` |
| other `[X]`, `X?` | `Vec<X>`, `&[X]`, `&Vec<X>`; `Option<X>`, `Option<&X>` (`X` is the Rust type of a type other than those in section 4) |
| library type `T` (section 4) | `&T`, `T`; `[T]`: `Vec<T>`, `&[T]`, and `Vec<&T>` of a `T` held in an `Rc`, `&Vec<T>` of another; `T?`: `Option<&T>`, `Option<T>`; `T` declared `Box<dyn Trait>` also `&dyn Trait` |
| `(result X Y)` | `Result<X', Y'>`, `&Result<X', Y'>`, `X'` and `Y'` each as the row of nested types below has it; a library type held in an `Rc` also by value, `T` |
| numbers, `text`, a library type with `@clone` | also `&dyn Display` (std's `std::fmt::Display`), where the Rust type of the value implements it |
| those, `X?`, `(result X Y)` and `[X]` | also `&dyn Debug`, where the Rust type of the value implements it: a text is written in quotes (`"a"`), `X?` as `Some(..)` and `None`, a `result` as `Ok(..)` and `Err(..)`, `[X]` as `[..]` |
| tuple | a tuple, each position as in this table |
| a list, option or result of lists, options, results or tuples (`[(text, num)]`, `[text]?`, `[[num]]`, `[(result num text)]`) | a `Vec`, `Option`, `Result` or tuple of the same shape, the outer list also a slice `&[..]` of such elements; inside, a number as the Rust type of its type (above), a text as `&str`, `String`, `Box<str>`, `Cow<str>`, `&Path`, `PathBuf`, `Arc<str>`, a library type `T` as `&T`, one with `@clone` (section 4) or carried by `word`, `float` or `str` as `T` or `&T` |
| function `@closure f:A->B` | a Rust closure: `impl Fn(A') -> B'`, `impl FnMut`, `impl FnOnce`, or a type parameter `F: Fn(..)`; `A'` each as section 3.2 takes a result, `B'` as this table passes a value |
| function `f:A->B` without `@closure` | `&S` where `S: Step<A', B'>` or `S: Cond<A'>`, or `&dyn Step<A', B'>`, `&dyn Cond<A'>`, of a library written for Tenon ([How a host registers](host.md#host-calls) section 10.6); `A'` and `B'` are what compiled code holds the values as |
| function parameter written `f:A->B...` | `&[&dyn Step<A', B'>]`, or `&[S]` where `S: Step<A', B'>`, of any number of functions, none included |
| `@mut x:T` | `&mut T'`, `T'` a Rust type made of the value: a number as the Rust type of its type (above), a text as `String`, `PathBuf` or `Arc<str>`, `[X]` as `Vec<X'>`, `X?` as `Option<X'>`, `(result X Y)` as `Result<X', Y'>`, a tuple by position, a library type `T` as `T` (section 4) |
| `@rust TYPE x:T` | `TYPE` (a Rust type of this table for `T`), or a type parameter or `impl Trait` that `TYPE` satisfies; `@mut @rust TYPE x:T`: `&mut TYPE`, or `&mut impl Trait` |
| `@literal s`, the text of a literal ([Lexical structure and syntax](syntax.md#literals) section 8) | `&str`; the result is taken as any function's (section 3.2) |
| function `@tail p:A->B` | a `TailParam<A'>` of a library written for Tenon, which gives `Tail<A'>` ([How a host registers](host.md) section 3) |
| a sum other than `X?` and `result` (`light`, of `(type light <red \| green: num>)`) | a type parameter `A` of a generic Rust function, by value (`&A` where the parameter itself is the sum); in another type (`[light]`, `light?`, `[(light, num)]`) as `a` in the next row; the generated code holds the sum as an `enum` of its own, which the library cannot name |
| a type variable `a`: a name that names no type the source sees, however it is spelled ([Lexical structure and syntax](syntax.md#types) section 4) | a type parameter `A`, by value, as compiled code holds the value (std's `List<T>` for a list, an `Rc` for a library type held in one); in another type (`[a]`, `a?`, `[(a, text)]`, a `@mut` parameter, what a `@closure` function takes or gives) each shape of this table with `A` for `a`: `&[A]`, `Vec<A>`, `Option<A>`, `Option<&A>`, `&[Vec<A>]`, `Vec<(A, String)>`, `&mut Vec<A>`; in a `result` `Result<A, E>`, or with each type variable by reference `Result<&A, &E>`; beside a library type held in an `Rc` by value alone, `Result<&T, A>` |

<details>
<summary>Details</summary>

- Each number type is one Rust type, in parameters, results and every part of them: `num` is `i64`, and each other number type the Rust type of its name. A function that takes or gives another Rust type for it (`usize`, `isize`, `bool`, `u32` for a `num`, `f32` for an `f64`) does not fit, and `tenonc` names the parameter or result (section [3.3](#unfit)); nothing is converted. Such a function is called through one written on the declared type, which converts as it chooses: `fn at(i: i64, xs: &[u8]) -> Option<u8> { usize::try_from(i).ok().and_then(|i| xs.get(i)).copied() }`.
- A tuple is of any length where it is the parameter, or a position of another tuple: the Rust function takes the Rust tuple of as many positions. Rust implements its traits only for tuples of at most 12 positions, so inside a list, an option, a result, a library type, a `@mut` parameter, or what a `@closure` function takes or gives, a declared tuple has at most 12; `tenonc` names the parameter or the result that has more:

  ```text
  M.NAME: its parameter xs:[(num, ...)] holds a tuple of 13 positions inside a list, an option, a result or a library type, where a Rust library function has one of at most 12 (tenonc.md 3.1)
  ```

  A type variable and a function without `@closure` take one of any length, held as `tenon_lang::rt::Long` ([How a host registers](host.md) section 10.3).
- `@closure` is written before the parameter: `(extern (count_if @closure f:text->num xs:[text]) num)` for `fn count_if(f: impl Fn(&str) -> i64, xs: &[String]) -> i64`. A function of several parameters, `f:num->num->num`, is a closure of as many: `FnMut(i64, i64) -> i64`.
- The closure is called as often and in the order the Rust function calls it; it may not be kept after the call (`'static`).
- When the function value fails (an `assert`, the depth limit in process, a library error), the closure unwinds through the Rust function, and the call ends with that error; the Rust function's own state is left as unwinding leaves it.
- A parameter written `...` and a `@tail` one are not `@closure`.
- `@rust TYPE` is written before a value parameter and names the Rust type its argument is converted to, so rustc needs to infer none: for `impl Trait` parameters and generic ones whose type arguments are not written on the path.

  ```text
  (extern @rust plain_lib::impls::chars (chars @rust &str s:text) num)                     # fn chars(s: impl AsRef<str>) -> i64
  (extern @rust plain_lib::impls::sum_all (sum_all @rust &[i64] xs:[num]) num)             # fn sum_all(xs: impl AsRef<[i64]>) -> i64
  (extern @rust plain_lib::impls::framed (framed @rust &dyn std::fmt::Display x:num) text) # fn framed(x: impl Display) -> String
  (extern @rust plain_lib::shapes::chars_of (chars_in @rust &str s:text) num)              # fn chars_of<S: AsRef<str>>(s: S) -> i64
  (extern @rust plain_lib::impls::extend_to (extend_to @mut @rust Vec<i64> xs:[num] n:num) [num])  # fn extend_to(xs: &mut impl Extend<i64>, n: i64)
  ```
- `TYPE` is a Rust path with its type arguments (`Vec<i64>`, `std::fmt::Display`), `&TYPE`, `[TYPE]` or `dyn PATH`, written without whitespace but the one after `dyn`; `&mut` is not written (`@mut` is).
- It is written on value parameters of `extern`s of a library declared by its source alone (a library that does not know Tenon), not on a function parameter, one written `...`, or in a function with a `@tail` parameter. A host function written for Tenon takes the language's values: `install` rejects `@rust` on a parameter of an item whose code is one; the code `tenonc tenon` and `tenonc python` generate is registered as glue, which takes it ([How a host registers](host.md) section 2.2).
- With `@mut`, `TYPE` is the type inside `&mut`: the value is made a `TYPE` (the row `@mut` above), which the function changes.
- `@mut` is written before value parameters, any number of them: the Rust function changes a copy of each argument, and the call gives the copies after it, in parameter order. The declared result says what the Rust function gives, and the declaration has one reading ([The standard library (std)](std.md#declarations) section 1):

  | Declared result | The Rust function gives | The call gives |
  |---|---|---|
  | `(T1, ..., Tn)`, the types of the `@mut` parameters; `T` where there is one | `()` (or `Result<(), E>`) | the copies after the call; the one copy itself |
  | `(R, T1, ..., Tn)` | what `R` is given as (section 3.2) | its result and the copies |

  ```text
  (extern @rust plain_lib::muts::push (push x:num @mut xs:[num]) [num])        # fn push(x: i64, xs: &mut Vec<i64>)
  (extern @rust plain_lib::muts::bump (bump_n @mut n:num) (num, num))          # fn bump(n: &mut i64) -> i64
  (extern @rust plain_lib::muts::grow (grow @mut t:tally) (num, tally))        # fn grow(t: &mut Tally) -> i64
  (extern @rust plain_lib::muts::halve (halve @mut a:[num] @mut b:[num]) ([num], [num]))  # fn halve(a: &mut Vec<i64>, b: &mut Vec<i64>)
  (extern @rust plain_lib::muts::tick (tick @mut n:num @mut s:text) (num, num, text))     # fn tick(n: &mut i64, s: &mut String) -> i64
  ```
  `xs = (upto 2)`, `(plain.push 9 xs)` gives `[1, 2, 9]`, and `xs` is still `[1, 2]`.
- The argument is taken: a variable moves in at its last use, and is copied before. A library type held in an `Rc` is taken only at its last use, else the call is the runtime error of section 4; one with `@clone` is copied by `Clone`.
- The same variable may be given to several `@mut` parameters: each gets a copy of its own (`(halve xs xs)`).
- A `@mut` parameter is not written `...` and is not a function. `&mut [T]` and `&mut str` are taken only where the parameter is also written `@rust Vec<T>` or `@rust String`: the copy is of that type, and Rust borrows it as the slice or `str` (`(extern @rust plain_lib::muts::zero (zero @mut @rust Vec<i64> xs:[num]) [num])` for `fn zero(xs: &mut [i64])`).
- `&dyn Display` and `&dyn Debug` borrow the value as compiled code holds it: a `num` as `i64`, a text as `Arc<str>`, so `Debug` writes them as Rust does for those types.
- The generated code passes a value whose declared type holds a type variable by the type the Rust function has for the parameter, as the first of these that fits: the value as compiled code holds it; a reference to it, or a list's `&[A]`, `&Vec<A>` or `Vec<A>`; a value made of it in the shape the function takes, with what the variable stands for as compiled code holds it; what a value of that type without a variable is passed as. So rustc infers `A` for every type a call gives it, texts, lists, sums and functions too, and nothing is written on the path:

  ```text
  (extern (count xs:[a]) num)              # fn count<A>(xs: &[A]) -> i64                   [[red], []]: A is List<light>
  (extern (joined xs:[[a]]) [a])           # fn joined<A: Clone>(xs: &[Vec<A>]) -> List<A>  [["a"], ["b"]]: A is Arc<str>
  (extern (push x:a @mut xs:[a]) [a])      # fn push<A>(x: A, xs: &mut Vec<A>)
  ```
- A type parameter that stands for a declared type without a type variable or a sum (`fn count<A>(xs: &[A])` declared `xs:[text]`) may have several Rust types for it, so it is written: a type variable in the declaration, the type on the path, or `@rust TYPE`.
- A function without `@closure` is called on values as compiled code holds them, and gives such: a text is `Arc<str>`, a list std's `List<X>`, a library type without `@clone` an `Rc<T>`, several parameters a tuple. `(extern (best f:[num]->point xs:[num]) num)` fits `S: Step<List<i64>, Rc<Point>>`, and neither `Step<Vec<i64>, ..>` nor `Step<.., Point>`.
- A library type held in an `Rc` (section 4) is not passed as `&dyn Display` or `&dyn Debug`, nor as `&dyn Trait` of a library's trait, unless it is declared `Box<dyn Trait>`: rt's impl taking such a value out (`T`) already covers those Rust types, so Rust's coherence rules allow no second one; and the generated crate may not implement rt's traits for a trait of the library (orphan rule).

</details>

<a id="results"></a>
### 3.2 Results

| Declared type | Rust types the library function may give |
|---|---|
| `num` | `i64` |
| `u8 u16 u32 u64 i8 i16 i32`, `f64`, `f32` | the Rust type of the same name |
| `text` | `String`, `&str`, `Box<str>`, `Cow<str>`, `PathBuf` (parts that are not UTF-8 are replaced as by `to_string_lossy`), `Arc<str>` |
| library type `T` | `T`; `T` declared `Box<dyn Trait>`: `Box<dyn Trait>` |
| `[X]` | anything Rust iterates over (`IntoIterator`) whose items are what `X` is given as: a `Vec`, a slice, an `impl Iterator<Item = ..>`, a `BTreeSet`, ... |
| `X?` | an `Option` of what `X` is given as |
| `(result X Y)` | `Result<T, E>`: `T` what `X` is given as, `E` what `Y` is given as, and for `text` any `E: Display`, whose text is what `Display` writes ([below](#errors)) |
| a sum other than `X?` and `result` | the type parameter of a generic Rust function that the parameters fix (`fn last<A: Clone>(xs: &[A]) -> Option<A>`) |
| a type with a type variable | what compiled code holds: `A` for `a`, `Option<A>` for `a?`, `tenon_std::List<A>` for `[a]`; nothing is converted. Each of the two types of a `result` is taken by itself: `Result<A, ParseIntError>` for `(result a text)` |
| tuple | a tuple, each position as in this table |
| no declared result | `()` |

- A list is collected from all the items right after the call, in the order they come: an iterator that never ends makes the call never return, and a `HashMap` or `HashSet` gives its items in its own order.
- A tuple of more than 12 positions is given by value, where section 3.1 takes one.
- What the function gives may borrow the context of the run that it takes (`fn depths(cx: &Cx, n: i64) -> impl Iterator<Item = i64>`): the list is collected while the call has it.
- The rows nest to any depth: `[(text, num)]` may be `Vec<(String, i64)>`, `[text]?` may be `Option<Vec<String>>`.
- A value borrowed from a parameter is copied right after the call: a reference to a number, a text (`&str`, `&String`, `&Box<str>`, `&Path`, `&PathBuf`), a tuple or a value of a library type with `@clone`, or carried by `word`, `float` or `str` (section 4); a list from `&[X]` or `&Vec<X>`, an option from `Option<&X>`. A reference to a library type without `@clone` is not taken (`fn first(ps: &[Point]) -> &Point`).

<a id="errors"></a>
**Library errors and several fits**

- When the library function gives `Result<T, E>`, the declaration says what an `Err` does:

| The `extern` declares | `Ok(v)` | `Err(e)` |
|---|---|---|
| `T`'s type; for `Result<(), E>` no result | gives `v` | ends the run (`E: Display`) |
| `(result T's type, E's type)` | gives `ok` of `v` | gives `err` of `e` |

```text
(extern @rust plain_lib::results::parse (parsed s:text) num)                        # fn parse(s: &str) -> Result<i64, ParseIntError>
(extern (parse s:text) (result num text))                                           # the same function
(foreign @rust std::num::ParseIntError parse_error obj)
(extern @rust plain_lib::results::parse (parse_e s:text) (result num parse_error))  # the same function
```

  `(parsed "x")` ends the run; `(parse "x")` gives `(err "invalid digit found in string")`, so the program decides:

```text
(def (number_of s:text) (case (ok n) n (err _) 0 (parse s)))
(print (number_of "12") (number_of "x"))      # writes 12 0
```

- The error of the run says the full name of the `extern` and the `Display` of `e`: `plain.parse: invalid digit found in string` ([The standard library (std)](std.md#crates) section 1).
- The `E` of a `result`: declared `text`, what `Display` writes of it, so a text type is that text (a `PathBuf` too, as in the table); declared another type, what the table takes for that type: a library type, a number, a tuple, `X?`.
- A `Result` inside another type is a `result` too: `Vec<Result<T, E>>` is `[(result t e)]`, `Option<Result<T, E>>` is `(result t e)?`. In the place of the whole result, a `Result<Result<T, E1>, E2>` declared `(result t e1)` ends the run on the outer `Err`, and declared `(result (result t e1) e2)` gives both.
- `tenon_lang::Error` is an `E` as any other: declared `text`, its message. The error of a function value that failed is one too.
- `Result<(), E>` is not a `result`, since `ok` has no value to carry: leave the result out.
- The declaration does not name the Rust types, so one Tenon type can fit several.

<details>
<summary>Examples</summary>

Lines of `tenon-rust/tests/plain/plain.tn`; each comment gives the Rust signature in `tenon-rust/tests/plain-lib`.

```text
(extern (vowels s:text) num)                                     # fn vowels(s: &str) -> i64
(extern (shout s:text) text)                                     # fn shout(s: String) -> String
(extern @rust plain_lib::shapes::ext (ext p:text) text?)         # fn ext(p: &Path) -> Option<String>
(extern (first_over k:num xs:[num]) num?)                        # fn first_over(k: i64, xs: &[i64]) -> Option<i64>
(extern (ys ps:[point]) [num])                                   # fn ys(ps: Vec<&Point>) -> Vec<i64>
(extern (parse s:text) num)                                      # fn parse(s: &str) -> Result<i64, ParseIntError>
(extern (check_even n:num))                                      # fn check_even(n: i64) -> Result<(), Odd>
```

</details>

<details>
<summary>Details</summary>

- The library function of `(extern (vowels s:text) num)` may be either of:
  ```text
  fn vowels(s: &str) -> i64
  fn vowels(s: String) -> i64
  ```

</details>

<a id="unfit"></a>
### 3.3 Declarations that do not fit

For an error rustc reports in the generated code that calls a library function, `tenonc` writes one line naming the `extern` and the reason:

```text
M.NAME: the Rust function PATH does not fit the declaration (NAME PARAM:TYPE ...) RESULT: REASON
```

- It is written once per item per reason, and rustc's own message is not written again. Errors that follow from another of the item (a `@mut` copy rustc takes for `[T]` or `str` from a `&mut [T]` or `&mut str` parameter, which no variable holds and no function gives) are not written.
- A foreign type whose Rust type does not fit is written the same way, as one line with the first reason, that its size is not known before any other:

  ```text
  M.NAME: the Rust type PATH does not fit the declaration (foreign [@clone] NAME CARRIER): REASON
  ```

  The errors it causes elsewhere are not written: those of the generated code, and those of every `extern` whose declaration names the type or a type variable (a call may put the type for it, as in `list.sort_by`), which are written once the type fits. So is, of any other `extern`, an error that its Rust function's own types do not explain: rustc says of any call in a function whose result holds a type without a size that the size is not known.
- A name that names no type is a type variable, so a misspelled one is no error by itself: it is one where the Rust function does not fit the variable, or where the library runs in process (section [7](#unsupported)). The error names its place, and the type it may be meant for.
- Errors elsewhere (the library's own crate does not compile, and so on) are written as rustc gives them.

<details>
<summary>Details</summary>

- The registration code of `tenonc tenon` and `tenonc python` is reported the same way.
- `tenonc build` checks the types and functions the program uses, `tenonc tenon` and `tenonc python` all the library declares; a type with parameters is checked as each Rust type it is used as (`Pair<u64,u8>`).
- rustc finds wrong paths before it checks types, and types before borrows: with one kind of error written, another may show at the next build.
- An operator written before its operand is named `@prefix M.SYM`, the method of an implementation `M.(TRAIT TYPE).NAME`, as their full names are.

**Errors**

| Reason | Library function |
|---|---|
| `` there is no such Rust function (...) `` | no such function at the path |
| `` its parameter for a:num is written @rust plain_lib::Odd2, and there is no such Rust type (...) `` | `@rust TYPE` names no Rust type |
| `` its parameter for x:num is `&mut i64`: write @mut before it (tenonc.md 3.1) `` | takes `&mut`, and the parameter is not `@mut` |
| `` its parameter for a:num is @mut, and the Rust function takes `i64`, not `&mut` `` | the parameter is `@mut`, and the function takes no `&mut` there |
| `` it gives `i64`, and the declaration's result is the type of @mut x, its value after the call, so the Rust function gives `()`; ... `` | gives a value, and the declared result is the `@mut` parameter's type |
| `` it gives `i64`, and the declaration's result is the values of @mut a, b after the call, so the Rust function gives `()`; ... `` | gives a value, and the declared result is the tuple of the `@mut` parameters' types |
| `` its parameter for x:text is `&mut i64`, which the value is not passed as (tenonc.md 3.1) `` | takes `&mut` of a type the value is not made into (the row `@mut` of section 3.1) |
| `` its parameter for xs:[num] is `&mut [i64]`, which the value is not passed as: write @rust Vec<i64> before it (tenonc.md 3.1) `` | takes `&mut [T]` or `&mut str`, and the `@mut` parameter is not written `@rust Vec<T>` or `@rust String` |
| `` its parameter for p:point is `&dyn Figure`, a trait object of a library's trait, which only a value of a library type declared `Box<dyn ...>` is passed as (tenonc.md 3.1) `` | takes `&dyn Trait` of a library's trait for a type not declared `Box<dyn Trait>` |
| `` it gives `Box<dyn Figure>`, which is not taken as text; a trait object is given in a `Box<dyn ...>` declared as a library type (tenonc.md 4) `` | gives a trait object, and the result is not declared as such a library type |
| `` its parameter for f:num->num is a Rust closure (`impl Fn`): write @closure before it `` | takes a closure, and the parameter is not `@closure` |
| `` its parameter for f:num->num is @closure, and the Rust function takes `i64`, not a Rust closure `` | the parameter is `@closure`, and the function takes no closure there |
| `` its parameter for p:num->num is a tail function (`TailParam`): write @tail before it `` | takes a `TailParam`, and the parameter is not `@tail`; for one written `@closure`, `` write @tail in place of @closure `` |
| `` its parameter for f:num->num is @tail, and the Rust function takes no tail function (`TailParam`) but one it calls itself: leave out @tail `` | takes a `Step` or `Cond` where the parameter is `@tail`; for a Rust closure, `` write @closure in place of @tail ``; for a slice of `Step`s, `` write ... after the type `` |
| `` its parameter for f:num->num is @tail, and the Rust function takes `i64`, not a function `` | takes no function where the parameter is `@tail` |
| `` its parameter for p:text->text is `TailParam<i64>`, and the value it is called on is held as `Arc<str>` `` | calls the `@tail` parameter on another type |
| `` its parameter for f:num->num is a function, and the Rust function takes `i64` `` | takes no function where the parameter is one |
| `` its parameter for f:num->point takes `Step<i64, Point>`, and the function is passed as `Step<i64, Rc<Point>>`, which takes and gives values as compiled code holds them (tenonc.md 3.1) `` | takes a `Step` or `Cond` of another type than compiled code holds the function's values as; `_` is a sum. Where a type variable is at fault, `` its parameter for f:nope->num is called on `Coin` for nope, and no type of that name is known here, so it is a type variable (tenonc.md 3.1) ``, or ``is to give `Coin` for nope`` |
| `` its parameter for f:num->num is a Rust closure the function may keep after the call ('static), which is not supported `` | takes a closure it may keep (`impl Fn(..) + 'static`) |
| `` its parameter for f:num->num is a Rust closure taking `&str`, which is not taken as the function's parameter (tenonc.md 3.2) `` | takes a closure of another parameter type than section 3.2 takes as the declared one |
| `` its parameter for f:num->num is a Rust closure giving `Point`, which the function's result is not passed as (tenonc.md 3.1) `` | takes a closure giving a type the declared result is not passed as (section 3.1) |
| `` it is generic, and rustc cannot infer the Rust type of its parameter for s:text: write @rust TYPE before the parameter, or its type arguments on the path ... `` | of a function with a `@closure` parameter: generic or `impl Trait` in parameter position, with no `@rust TYPE` on the parameter and no type arguments written on the path, and rustc cannot infer the Rust type of that parameter from the argument; a type variable in the declaration fixes it too (section 3.1) |
| `` it is generic, and rustc cannot infer its type arguments: write them on the path (...), or @rust TYPE before the parameter whose type is one of them (tenonc.md 3.1) `` | the same of any other function with a value parameter not written `@rust TYPE` |
| `` it is generic, and rustc cannot infer its type arguments: write them on the path (...), or type variables in the declaration (tenonc.md 3.1) `` | takes a closure giving a type parameter (`impl Fn(i64) -> B`), declared with another type than a type variable |
| `` its parameter for s:text is written @rust i64, which text is not passed as (tenonc.md 3.1) `` | `@rust TYPE` names a type the value is not passed as (section 3.1) |
| `` its parameter for s:text is `&str`, and it is written @rust String (tenonc.md 3.1) `` | takes another type than the `@rust TYPE` of the parameter |
| `` its parameter for @literal s is `String`, and the text of a literal is `&str` (tenonc.md 3.1) `` | converts a literal and takes another type than `&str` |
| `` it is generic: write its type arguments on the path ... `` | generic, with no type arguments written on the path, and no parameter `@rust TYPE` could be written on (`fn width<T>() -> i64`) |
| `` its result borrows a parameter, which is not supported (...) `` | gives a borrowed value that does not live to the end of the call's statement |
| `` the number of its parameters is not the declaration's N (...) `` | a different number of parameters, the run's context not counted; the function's only error |
| `` its parameter for s:num is `&str`, which the value is not passed as (tenonc.md 3.1) `` | a parameter outside the table of section 3.1 |
| `` its parameter for n:num is `usize`, which the value is not passed as (tenonc.md 3.1) ``, `` it gives `bool`, which is not taken as num (tenonc.md 3.2) `` | a number of another Rust type than its type's, also inside a list, an option, a tuple, a `@mut` copy or a closure (section 3.1) |
| `` unfit.tn:12:16: ... its parameter for t:tallly takes `&Tally` for tallly, and no type of that name is known here, so it is a type variable, whose values go by value (tenonc.md 3.1); did you mean tally? `` | the declaration names a type that its source does not see, also in a list, an option, a tuple or a function, and the function takes or gives a type there that the variable does not stand for; the line starts with the place of the name |
| `` its parameter for x:a takes `&_` for a, a type variable, whose values go by value (tenonc.md 3.1) `` | generic, and takes a reference to the value of a type variable |
| `` it gives `Vec<i64>`, and a result with a type variable is taken only as compiled code holds it, `List<i64>` (tenonc.md 3.2) `` | gives a type with a type variable as another than compiled code holds |
| `` it gives `std::result::Result<(), Refused>`, whose `Ok` holds no value for (result num text): leave the result out (tenonc.md 3.2) `` | gives `Result<(), E>`, and the declared result is a `result` |
| `` it gives `i64` where (result num text) takes a `Result` (tenonc.md 3.2) `` | gives no `Result` where the declaration says `result`, or one fewer than declared inside another |
| `` it gives an error `Job`, which is not taken as text: it does not implement `Display` (tenonc.md 3.2) `` | gives a `Result<T, E>` declared `(result t text)`, and nothing writes the `E`; for what a closure takes, `` its parameter for f:(result num text)->num is a Rust closure taking an error `Job`, ... `` |
| `` it gives `i64`, which is not taken as [(text, text)] (tenonc.md 3.2) `` | a result outside the table of section 3.2; the Rust type named is the part that does not fit |
| rustc's message | anything else |

| Reason | Rust type |
|---|---|
| `` there is no such Rust type (cannot find type `Nope` in module `plain_lib::kinds`) `` | no such type, or no such module, at the path |
| `` it is private (struct `Hidden` is private) `` | a type the library does not export |
| `` its type arguments or lifetimes are not those it takes (missing generics for struct `Pair`) `` | another number of type arguments; a lifetime not written, or not `'static` (`Borrowed<'static>`) |
| `` it is no type (cannot find type `tally` in crate `plain_lib`) `` | a function, a module, ... |
| `` it is a trait, whose objects are declared as a `Box<dyn ...>` (...) `` | a trait (section 4) |
| `` its size is not known when it is compiled, so it is declared as a `Box<...>` of it (...) `` | `str`, `std::path::Path`, ... |
| `` the carrier word needs a type that implements `tenon_lang::rt::Word` and `Copy` `` | not both implemented; likewise `float` (`tenon_lang::rt::Float` and `Copy`) and `str` (`Clone` and `From<&str>`) |
| `` @clone needs a type that implements `tenon_lang::Foreign` and `Clone` `` | not both implemented: `@clone` is for types that know Tenon (section 4) |
| `` its values are named `coin` (`Foreign::NAME`) `` | in process, a `@clone` type declared under another name than its `NAME` |
| rustc's message | anything else |

- The last line is `cargo build of DIR failed: N errors`, where `N` is the number of errors written.

</details>

<a id="library-types"></a>
## 4. Library types

`(foreign @rust PATH NAME obj)` declares a Rust type of the library; it need not implement `Clone` and need not know Tenon.

- A library function that takes `&T` borrows.
- One that takes `T` takes the value out. This works only at the program's **last** use of that value; when the program still reads it afterward (a global variable, a variable used later, an element still held in a list), it is a runtime error.
- Comparing and writing go only through implementations of `eq` and `show` (section 5); without them the value cannot be compared or printed (a check error).

```text
(def (bumped n) (t = (tally n) |> (count (bump (bump t)))))
(print (bumped 3))            # 5: the local variable t moves into bump at its last use, and bump's result goes straight to the next bump
t = (tally 1)
(print (count (bump t)))      # the global variable t keeps holding it: plain.bump takes its argument, which the program still holds: ...
```

(`tally`, `count(&Tally)`, `bump(Tally) -> Tally` of `plain.tn`.)

<details>
<summary>Details</summary>

**Storage**

- Compiled code stores its values in an `Rc`, and in process the same `Rc` is stored (`rt::Held`).
- Such a value stored in a global variable cannot be read by the host (`Global::value`, [How a host registers](host.md) section 8).

**One Rust type, one library type**

- In process (`tenonc tenon`, `tenonc python`) the name of a value's type, its `show` and its `==` are found by its Rust type, so no two library types without `@clone` may have the same Rust type, in one source or in two. Which Rust types are the same is for rustc to say: a re-export and a type alias are the type they name, and `Pair<u8,u8>` and `Pair<u8,u64>` are two types.
- The build reports the later one: `b.place: its Rust type plain_lib::Point is that of a.point, plain_lib::Point, and in process a Rust type holds the values of one library type (tenonc.md 4): declare it once, and import that source where it is used`.
- A type with `@clone` is not concerned: its values say their name, `show` and `==` themselves (`Foreign`). Nor is a program compiled by `tenonc build`, where they are found by the library type.

**Lists and tuples**

- Passing `[T]` as `Vec<T>` or `&[T]` also takes out each element (`&[T]` needs contiguous `T`s); `Vec<&T>` only borrows.
- Such values inside a tuple can only be borrowed.

**Trait objects**

- A Rust function giving a trait object `Box<dyn Trait>` has its result declared as a library type whose path is that box. A function taking `&dyn Trait` borrows such a value; one taking `Box<dyn Trait>` takes it.
  ```text
  (foreign @rust Box<dyn plain_lib::dyns::Figure> figure obj)
  (impl (show figure) (extern @rust tenon_lang::rt::debug::<dyn plain_lib::dyns::Figure> @pure (show f:figure) text))
  (extern @rust plain_lib::dyns::figure (figure w:num h:num) figure)     # fn figure(w: i64, h: i64) -> Box<dyn Figure>
  (extern @rust plain_lib::dyns::area_of (area_of f:figure) num)         # fn area_of(f: &dyn Figure) -> i64
  ```
- A generic Rust function on such a value has `dyn Trait` written as its type argument (`rt::debug::<dyn ...>` above): rustc cannot tell whether it borrows the box or what is in it. For the same reason a method of the trait called by its path (`plain_lib::dyns::Figure::area`) does not fit; a function taking `&dyn Trait` does.

**`@clone`**

- `(foreign @clone @rust PATH NAME obj)` is for hosts that know Tenon: their type implements `Foreign + Clone`, and compiled code stores it directly and copies it by `Clone` ([The standard library (std)](std.md#foreign-declarations) section 1.1).
- A library that does not know Tenon does not write it.
- In process its name is its `Foreign::NAME`: the declaration gives that name (section [3.3](#unfit)).

**The carriers `word`, `float` and `str`**

- `(foreign @rust PATH NAME word)` declares a Rust type, of the library or of any other crate, that compiled code holds as it is. It implements `tenon_lang::rt::Word` and `Copy` for `word`, `tenon_lang::rt::Float` and `Copy` for `float`, `Clone` and `From<&str>` for `str` (`String` does), and nothing else: the generated code makes every conversion of sections 3.1 and 3.2, alone, in lists, options and tuples at any depth, as a `@mut` copy, in what a `@closure` function takes and gives, and of a literal.
- It is not passed as `&dyn Display` or `&dyn Debug`, which are for numbers, texts and types with `@clone`, and a list of it not as `Vec<&T>`: rustc could no longer tell the type argument of a generic function that takes a `Vec<T>`. `&[T]` and `&Vec<T>` borrow the list.
- A library that gives another Rust type for it implements `tenon_lang::rt::Out<A>` for its type ([How a host registers](host.md#host-calls) section 10.6).
- Such a type does not run in process (section [7](#unsupported)).

**Errors**

- `M.NAME takes its argument, which the program still holds: a value of a type held in an Rc is taken only at its last use` (at runtime; a compiled program writes it with no place)

</details>

<a id="traits"></a>
## 5. Comparing and printing

For a type that implements `PartialEq`, `Display` or `Debug`, the `extern` of the `impl` points at a generic function of rt, and the library writes no code.

```text
(impl (eq point) (extern @rust tenon_lang::rt::eq @pure (== p:point q:point) num))
(impl (show point) (extern @rust tenon_lang::rt::display @pure (show p:point) text))
(impl (show shape) (extern @rust tenon_lang::rt::debug @pure (show s:shape) text))
```

- The same items fit a type of any kind: one held in an `Rc`, one with `@clone`, one carried by `word`, `float` or `str`. They pass the function the value as compiled code holds it, so the path needs no type argument but for a `Box<dyn Trait>` (section 4).
- Trait methods are `@pure`, so the `extern` of the implementation must be `@pure` too.
- The `extern` has the parameters and result of the trait's method for the type. Another is an error of every `tenonc` command, whether or not the program uses the impl: `point.tn:9:18: (extern @rust tenon_lang::rt::eq @pure (== p:point q:num) num): the method == of (eq point) is declared (== x:point y:point) num`.
- With `eq`, the list's `distinct` and `==` both work for the type ([Traits and impls](traits.md#builtin-traits) section 7).
- The `impl` is written without `@structural` ([Traits and impls](traits.md) section 2), and its function runs wherever such a value is compared or written, inside lists, options, tuples and derived sum types too.
- `@structural` on an impl of `eq` or `show` for an `obj` type without `@clone` is an error of `tenonc`, whether or not the program uses the impl:

  ```text
  M.(eq length): @structural says the impl compares as tenon_lang::Foreign does, which a library type without @clone need not implement: write the impl without @structural (tenonc.md 5)
  ```

<details>
<summary>Details</summary>

- On an impl for a sum type, the mark says that values are compared or written by the tag and the value carried. `tenonc` refuses it, in any library and used or not, where a type the sum carries has no structural impl of the same trait, also inside a list, an option, a tuple, another sum or the sum itself. A type parameter that is carried has one where the impl's `where` asks for it:

  ```text
  M.(eq (s a)): @structural says the impl compares by the tag and the value it carries, and one_of carries a, which has no structural eq: write where a: eq, or the impl without @structural (tenonc.md 5)
  ```

- For a foreign type the mark says that the impl gives what `Foreign::same` or `Foreign::show` of its Rust type gives, so the impl is not run. `tenonc` does not ask whether the Rust type implements `Foreign`: one that does and is declared without `@clone` is refused too.
- For `show` the error says `writes` in place of `compares`. Types with parameters are refused alike (`M.(eq (pair a))`).
- The mark is taken on a `@clone` type, which implements `Foreign`, and on a type with the carrier `word`, `float` or `str`, where it says that the values are compared and written as the number or the text they are.
  - Where its Rust type is the library's own, compiled code runs the functions of the impls, which give that; the type implements only what its carrier needs (section [3.3](#unfit)).
  - Such a type does not run in process (section 6.2), and a host reads the global variables that hold one only where the variable itself is of a `word` type ([How a host registers](host.md#globals) section 8).
- A host's own libraries are not concerned ([How a host registers](host.md) section 7): the types they register implement `Foreign`.

</details>

<a id="commands"></a>
## 6. Commands

Three commands build a program, a `tenon`, or a Python module with the libraries installed.

| Command | Builds |
|---|---|
| `tenonc build FILE.tn` | an executable that runs the program (section 6.1) |
| `tenonc FILE.tn` | only the program's Rust module, without a crate (section 6.1) |
| `tenonc tenon FILE.tn ...` | a `tenon` that runs programs calling the libraries in process (section 6.2) |
| `tenonc python FILE.tn ...` | a Python module, used like the module `tenon` (section 6.3) |

- Wrong usage writes the usage of the commands to stderr and exits with code 2; every other error is written as `tenon` writes it, `PATH:LINE:COL: MESSAGE` where it has a place in a source, else the message alone, with exit code 1.

<a id="tenonc-build"></a>
### 6.1 `tenonc build`

```text
tenonc build FILE.tn [-o DIR] [--debug]
```

It compiles the program into a crate and builds it.

- It finds the library sources that `FILE` imports (including those imported through the files it imports), installs each as a library with declarations only under its path name, counted from the directory of `FILE` as every import is, together with std, then reads and checks the program.
- It writes `DIR/Cargo.toml` and `DIR/src/main.rs`, runs `cargo rustc --release` in `DIR` (`--debug` drops `--release`), and on success writes the path of the executable to stdout.
- Without `-o`, `DIR` is the package name (the program file's name without `.tn`) in the current directory.
- The executable runs the program, writes values to stdout by their `show`, and writes errors to stderr with exit code 1, as `tenon` does where it succeeds and where an `assert` fails (`prog.tn:6:16: MESSAGE`, the place of the `assert` in the file `tenonc` was given); a library's own failure is its message alone ([Checks and warnings](errors.md#runtime) section 2). So it does also where a stream is closed or cannot be written ([Programs](program.md#command) section 4).
- The executable's arguments are the program's (`prog ARG...`), and it has the module `std.sys` ([The standard library (std)](std.md#sys) section 10).
- `tenonc FILE.tn [-o OUT.rs] [--ir] [--main]` installs the libraries the same way and writes only the program's Rust module (`--main`: `main.rs`; `--ir`: the IR), without making a crate ([How a host registers](host.md#tenonc) section 10.1).

<details>
<summary>Details</summary>

**Reading the program**

- The program file itself may not be a library source: `regex.tn is a library source (it has (crate ...) or (rust ...)), which a program imports, not a program`.

**`DIR/Cargo.toml`**

- The package name is the program file's name without `.tn`, which has only ASCII letters, digits, `-` and `_` and starts with a letter or `_`; `edition = "2024"`.
- The dependencies are `tenon-lang` and `tenon-std` and each library's `(crate ...)`. The two are path dependencies on the source tree this `tenonc` was built from; a `tenonc` installed from crates.io, built in no such tree, takes exactly its own version from crates.io (`version = "=0.3.0"`), since the generated code calls the API of the version that wrote it. The `(crate ...)` items are written as:

  | In `(crate ...)` | In `Cargo.toml` |
  |---|---|
  | `@path` | `path`, written as an absolute path |
  | `@git`, `@branch`, `@tag`, `@rev` | `git`, `branch`, `tag`, `rev` |
  | `@feature` | `features` |
  | `@no_default_features` | `default-features = false` |

- It has its own `[workspace]`, and `[profile.release] lto = "thin"`.

**Building**

- cargo is taken from the environment variable `CARGO`, else `cargo`; its output goes to stderr.
- The executable is under `release` or `debug` in `CARGO_TARGET_DIR` or `DIR/target`, named after the package.

**Errors**

- `crate "NAME" is declared differently by A and B`: several libraries write the same package name differently
- `1st.tn: a package's name is ASCII letters, digits, - and _, starting with a letter or _`: a file whose name is no package's name
- `cannot run CARGO: entity not found`: the cargo to run is not there
- `cargo build of DIR failed`: cargo fails; `: N errors` is added when rustc reported errors (section [3.3](#unfit))

</details>

<a id="tenonc-tenon"></a>
### 6.2 `tenonc tenon`

```text
tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]
```

It builds a `tenon` with std and these libraries installed, which runs programs that call them in process.

- The libraries are each `FILE` itself (when it is a library source) and the library sources it imports, each file once. A library is the module its path names: one a program imports, its path from that program's directory, as when the program runs; a `FILE` that is itself a library source, its path from the current directory (`tenonc tenon lib/regex.tn` registers module `lib.regex`), an error when the path leaves the current directory or is no module's name. One file under two names is an error, also across the `FILE`s.
- The crate and the executable are named `NAME`, `tenon` when left out.
- It is used like `tenon`: `NAME FILE ARG...`, `-e SOURCE ARG...`, `- ARG...`, `repl`, with the module `std.sys` (`shell::main`, [How a host registers](host.md) section 6).
- A program imports these libraries by their module names (`(import regex)`); where its path names the file a library was read from (recognized by canonical path), that name must be the library's, else it is an error.
- It reads the installed copy of the source; a changed library source needs a rebuild.

<details>
<summary>Details</summary>

**Libraries and output**

- `NAME` has only ASCII letters, digits, `-` and `_`, and starts with a letter or `_` (else `--name NAME: a package's name is ASCII letters, digits, - and _, starting with a letter or _`).
- Without `-o`, `DIR` is `NAME` in the current directory.
- `Cargo.toml`, the build and the output are as for `tenonc build`.

**Calls in process**

- Each library function is called by a generated wrapper function: values are converted to the compiled types, and the call is made as in compiled code.
- So results, library errors and the "still holds" error of section 4 are the same as when compiled ([How a host registers](host.md#tenonc-tenon) section 10.1).
- A signature not supported in process is reported at build time (section 7).

**Errors**

- `FILE ... declare and import no library source (a file with (crate ...) or (rust ...))`: there are no libraries
- `... does not run in process`; of a type variable: `point.tn:9:18: point.norm: a value of type pont does not run in process: no type named pont is known here, so it is a type variable; did you mean point?`
- `import regex: it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it`: a `tenon` without the library, or the Python module, imports a library source
- `module lib.regex is read from regex.tn, which is module regex`: `tenonc tenon lib/prog.tn lib/regex.tn`, a library given as a `FILE` and imported by a program in its directory
- `lib/my-regex.tn: a module's name is names joined by '.', and my-regex has '-'`; `../regex.tn: a file outside the current directory has no module name`: a `FILE` whose path is no module's name
- `import lib.regex: the file lib/regex.tn is the source registered as regex`: a program run by this `tenon` imports a library's file under another name

</details>

<a id="tenonc-python"></a>
### 6.3 `tenonc python`

```text
tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]
```

It builds a Python module with std and these libraries installed, used like the module `tenon` ([Python bindings](python.md#api) section 2).

- The libraries, the registration code and the in-process calls are as for `tenonc tenon` (section 6.2).
- The module and the crate are named `NAME`, `tenon` when left out. When the module `tenon` is already installed in the same virtualenv, write `--name`.
- The module `std.sys` is off until the Python program turns it on (`NAME.use_sys()`, [Python bindings](python.md#sys) section 2), so a library source given here does not import it.
- It builds with `cargo rustc --release` (without `--release` under `--debug`), and needs no maturin.
- The built library is copied to `DIR/NAME.pyd` (Windows) or `DIR/NAME.abi3.so`, and its path is written to stdout. Put `DIR` in `sys.path` to `import NAME`.

<details>
<summary>Details</summary>

**Name**

- `NAME` has only ASCII letters, digits and `_`, and does not start with a digit (else `--name NAME: a Python module's name is ASCII letters, digits and _, not starting with a digit`).

**Files in `DIR`**

- `Cargo.toml`: the same as for `tenonc build`, except that it is a `cdylib` and also depends on `tenon-py` (from the same place as `tenon-lang`, `default-features = false`, with `extension-module` on) and `pyo3` (`abi3-py39`, by its default feature `abi3`); its feature `stubs` is for the type stub ([Python bindings](python.md#stubs) section 6).
- `src/lib.rs`: the registration code, `fn libraries()` giving `vec![tenon_std::library(), library_0(), ...]`, and a declarative `#[pymodule]` whose doc comment names the source files, which exports the names of `tenon_py` (`use_sys` among them) and calls `tenon_py::init(libraries)`.
- `build.rs`: adds the arguments macOS needs to link an extension module (`pyo3_build_config::add_extension_module_link_args`).
- `pyproject.toml`.

**Building**

- For a wheel, run `maturin build --release` in `DIR` (`pyproject.toml` is already written).
- Tests: `tenon-py/tests/test_tenonc.py` (`python -I scripts/py-tests.py`).

</details>

<a id="unsupported"></a>
## 7. Not supported

These Rust signatures and declarations cannot be used.

- Closures the function may keep (`'static`), `&mut` parameters other than those of section 3.1, returning a reference to a library type without `@clone`, trait objects other than those of section 3 (`&dyn Display`, `&dyn Debug`, `Box<dyn Trait>` as a library type and `&dyn Trait` of it): there is no declaration for them, and the build reports which item it is (section [3.3](#unfit)).
- A Rust function of more than twenty parameters ([How a host registers](host.md#install) section 5).

<details>
<summary>Details</summary>

- A parameter of a library type that takes `T` does not copy by `Clone` when the value is shared; it is always an error (section 4).
- Only in `tenonc tenon`:
  - library types whose carrier is not `obj`, and `obj` ones with type parameters and without `@clone` (those with `@clone` run in process);
  - two library types without `@clone` of one Rust type (section 4);
  - functions with constraints, and types with type variables;
  - values that hold a function inside an option, a list, a tuple or a sum (`[(num->num)?]`), and sums holding a library type held in an `Rc`: their Rust types do not convert to the values of a run in process.

</details>
