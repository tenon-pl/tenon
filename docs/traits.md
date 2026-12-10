# Traits and impls

A **trait** declares a set of functions (**methods**), writing their signatures over one type parameter; an **impl** (`impl`) writes these methods for one type. When a method is called, the check decides which impl to use from the types of the arguments; at run time no types are looked up from values. A `def` that uses methods need not know the concrete type: its signature carries a **constraint** (`where a: pretty`), inferred, not written by the program; the place that calls it then decides the impl from the types there.

```
(trait (pretty a)
  (pretty x:a) text)

(impl (pretty num)
  (def (pretty x) "a number"))

(impl (pretty a?)                         # a? is (opt a)
  (def (pretty x) x |> (case (some v) (pretty v) none "none")))

(def (twice x) (pretty x) |> (pretty))     # error: text has no impl of pretty (section 6)
(def (show_it x) (pretty x))              # (show_it x:a) text where a: pretty

(show_it (some 3))                        # "a number"
(some 3) |> pretty                         # same as above
```

For the language's own traits `eq` (`==` is its method), `ord` (`<`, `<=`), `arith` (`+ - * /` and prefix `-`) and `show` (`print` writes values by it) see section 7; for `@derive` see section 8. The examples of this section run in `tests/lang/parse-trait.tn`, `infer-trait.tn`, `eval-eq.tn`, `eval-ord-arith.tn` and `tests/lang/eval-trait.tn`. Every example in this file first writes the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2, and `(def (inc n:num) n + 1)`.

<a id="trait"></a>
## 1. How to write a trait

```
(trait [@ROLE] [@rust PATH] (NAME a)
  METHOD
  ...)
METHOD := [@pure] [@rust RNAME] (MNAME PARAM:TYPE ...) RESULT
```

- A trait is a top-level item, and any source can write one. The head `(NAME a)` writes the trait's name and its **parameter**: one lowercase letter (`eg: the parameter of a trait is one letter, as in (eg a); found (eg a b)`).
- Then come one or more **methods**, each writing its signature as `extern` does ([The language's modules (std)](std.md#declarations) section 1): each parameter with a type, the result after it; every method gives a value, and leaving out the result reports `m: a method gives a value: write its type after (m ...)`. The types can use the trait's parameter and any type a program can write; other letters report `unknown type b in (trait (eg a) ...)`. `TYPE...` cannot be written. Parameters and results can be function types, with the same rules as `extern`.
- The `@ROLE` before the head is written only in registered sources (section 7). The only method attribute is `@pure` (written before the signature, see section 5); others report `a method is @pure or has no attribute; found @inline`.
- **`@rust`**: a registered source writes `@rust PATH` for a trait, the path of this trait's trait in Rust, through which host functions of `extern`s constrained by it receive dictionaries of its impls ([How a host registers](host.md#dictionaries) section 3); when a method's name is not a Rust name (an operator's symbol), `@rust RNAME` before the method gives its name in the Rust trait, and other methods use their own names: `(trait @equality @rust tenon_lang::std::num::Eq (eq a) @pure @rust eq (== x:a y:a) num)`. A trait that constrains some `extern` must write it (`install` checks); with `@rust PATH` written, every method needs a Rust name (`trait eq: == is no Rust name: write @rust NAME before the method`); without it, methods cannot write `@rust` (`trait eq: == has a Rust name, and the trait no @rust PATH`). A program's traits do not write it (`trait eg: @rust is written only in the sources the language and the host register`). `--show-builtins` and the trait items a program reads do not write `@rust`.
- At least one method (`trait eg has no methods: write (trait (eg a) (METHOD PARAM:TYPE ...) RESULT)`). Method names are names (`pretty`, `size_of`) and cannot repeat (`eg has two methods named m`).
- The trait's parameter has nothing to do with letters written elsewhere in the program: outside this item there are no type variables ([Lexical structure and syntax](syntax.md#types) section 4).

<a id="trait-names"></a>
### 1.1 Trait names and method names

- **A trait name is a type name**, like a type alias ([Sum types, case and type aliases](sums.md#aliases) section 2): it belongs to the module that defines it, separate from functions, variables and module names; lookup is as for type aliases: `pretty` without a module is looked up in this module and the opened modules, and when several modules have it, it reports an ambiguity; write `m.pretty`. In one module a trait and a type alias do not share a name (`pretty is defined in module m as a type and as a trait`), a trait is not defined twice (`trait pretty is defined twice in module m`), and it cannot have the name of a foreign type, `num` or `text` (`trait num has the name of a type`).
- **A method is a function of its module**: `(trait (pretty a) (pretty x:a) text)` written in module `m` defines the function `m.pretty` with signature `(pretty x:a) text where a: pretty`. Lookup, full names, opening, ambiguity and printing are as for other functions ([Names and modules](modules.md#lookup) section 4); in one module, methods, functions, variables, `def`s and tags do not share names (`m is defined in module m as a method of other and as a method of eg`, `m is defined in module m as a tag of maybe and as a method of eg`; a `def` with a method's name reports `def (m x): m is a method of eg; impls give it, not a definition`); methods cannot be redefined (`pretty is a method of pretty; impls give it, not a definition`). A trait name and a method name can be the same, since type names and function names are separate.
- A trait is written before the items that use it (method calls, `impl`): every item after `(trait ...)` is read after it, as with type aliases.

<a id="impl"></a>
## 2. Impls (impl)

```
(impl (TRAIT TYPE)
  (def (MNAME PARAM ...) BODY)
  ...)
```

- `impl` is a top-level item, and any source can write one. The head `(TRAIT TYPE)` writes the trait and the type that implements it. `TYPE` is a type constructor with distinct letters: `num`, `text`, the foreign type `(table k v)` (registered by the tests), the type aliases `result`, `(list a)`, `(opt a)` (written `a?`; the two forms are the same head), the list `[a]`. It cannot be `(opt num)`, `(table a a)`, a letter alone, a function type or a tuple: `the type of an impl is a type with distinct letters as its parameters, as in (opt a); found (opt num)`. The letters have meaning only in this item.
- Then come exactly one implementation of each method of the trait, written as a `def`: the name is the method name, the parameter count is that of the method's signature, there are no attributes, and only prefix methods write `@prefix` (`(def @prefix (- x) ...)`). The parameter types are the method's signature with `TYPE` substituted (in `(impl (pretty (opt a)) ...)`, the `x` of `(pretty x)` is `(opt a)`); the body is checked against this signature, as with a redefined `def` ([Function definitions](functions.md#redefinition-recursion) section 6), and must give the method's result type. The body cannot fix the letters of `TYPE` to concrete types (`the body of pretty takes num?, where pretty in (impl (pretty (opt a))) takes a?`). A missing method reports `(impl (pretty (opt a))) has no pretty: write (def (pretty x) ...)` (for a missing prefix method, `(impl (arith money)) has no -: write (def @prefix (- x) ...)`); one that is not a method reports `k is no method of pretty; its methods: pretty`; one written twice reports `(impl (pretty (opt a))) writes pretty twice`; a wrong parameter count reports `def (m x y) in (impl (eg num)): m takes 1 argument: (m x:num) num`; a different written type reports `def (m x) in (impl (eg num)): parameter x:text is num in (impl (eg num))`; attributes report `def (m x) in (impl (eg num)): the def of a method has no attributes`.
- These `def`s are not names of the module and can only be reached through method calls. Names in the body are looked up in the enclosing source; the body can call other `def`s and methods (including this trait's methods, on other types or the same type: impls of recursive types call themselves this way).
- In registered sources a method can also be written as `extern` (the body is in Rust): `(extern @pure (MNAME PARAM:TYPE ...) RESULT [where ...])`; the letters in the types are the letters of `TYPE`, the signature must be the method's signature with `TYPE` substituted, and parameter names may differ; `where` writes the impls it needs for these letters (section 3). The Rust implementation is found by the full name `MODULE.(TRAIT TYPE).MNAME` (`table.(weighted (table k v)).weight` registered by the tests). Elsewhere it reports `extern declarations are only read from the sources the language and the host register`.
- **Structural impls**: a registered source can write `@structural` after `impl` and before the head: `(impl @structural (eq num) (extern ...))`, declaring that this impl is the same as comparing or writing by the value's carrier (`word` is the same number, decimal; `float` is IEEE 754 `==` (`NaN` equals no value, `0.0` equals `-0.0`), Rust's `{:?}`; `str` is the same text, as is; `seq` element by element; foreign values by `Foreign::same`, `Foreign::show`; `X?` and other sum types by tag and the value held), holding when the impls for the letters it carries are also structural (`(impl @structural (eq [a]) ...)`). The core takes a fast path by this mark (section 7) and does not check whether it is true; that is the guarantee of the library that registers it. It can only mark impls of traits with `@equality` or `@display` (`(impl (ord num)): @structural marks an implementation of a trait @equality or @display, ...`), and the method must be an `extern` (`@structural marks an implementation whose method is an extern`); other attributes report `unknown attribute @fast; known: @structural`. Programs cannot write `extern`, so only registered sources can mark it; impls without the mark are not structural.
- **The context of an impl**: an impl can need impls of other traits for its letters; for example the body of `(impl (pretty (opt a)))` calls `(pretty v)`, where `v` has type `a`, so it needs `a: pretty`. The context is inferred from the methods' bodies (for `extern` methods, given by their `where`), not written by the program; when this impl is used, the types substituted for the letters must also have those impls.
- **Coherence**:
  - An `impl` can only be written in the module of the trait or the module of the type (the module of a type alias, or the module of the source that registers a foreign type); `[X]` is the foreign type `array` of module `list`, and its impls are written in the trait's module or `list` (the language's `(impl (eq [a]) ...)`, `(impl (show [a]) ...)` are written in the traits' modules `num`, `io`); `X?` is a type alias of module `opt`, and its impls are written in the trait's module or `opt` (the language's `(impl (eq a?) ...)`, `(impl (show a?) ...)` are written in the traits' modules `num`, `io`); `num` and `text` are foreign types, and their modules are `num` and `io`, which declare them. Elsewhere it reports `(impl (sized text)) is written in module program; an impl is written in the module of sized (sized) or of text (io)`.
  - A trait has only one impl for a type. Sum types are compared by structure, and type aliases with the same structure in two modules are the same type, so this rule is checked over the impls of **all modules** the program reads in: when an `impl` is read in and an existing impl of the same trait has a type that can be the same type as its type, it reports `pretty (maybe a) is implemented in program and in opt2: one impl for a type`. A type alias with the same structure as `X?` is `X?`, so since the language has an impl for `a?`, it cannot be written or derived again: `eq (maybe a) is implemented in num and by @derive in program: one impl for a type`.
  - An impl takes effect everywhere in the program that reads it in, whether or not its module is opened: impls are not names, and only one is ever found.
- In one source the order of `impl` and `def` does not matter: constraints are fixed together after the whole source is read (section 4). An `impl` must be written after its trait.
- When a program is printed, the program's traits and `impl`s are written as written, after the type aliases and before the `def`s.

<a id="constraints"></a>
## 3. Constraints (where) and signatures

- Calling a method needs its trait's impl for that type: `(pretty 3)` needs `pretty num`. The type is fixed at check time, so the impl is fixed at check time too; a missing impl is a check error (section 6).
- When a method's parameter is the trait's parameter, it is a type variable ([Evaluation](evaluation.md#choosing) section 3.2): `[num] |> pretty` is like `[num] |> id`; with `apply` and `map` both are equally specific, and the type must be written out (`(pretty l)`). Other parameters and the various forms of call (writing the last parameter, filling it with the previous step's output, a name written alone, partial application, a function-type position) are as for other functions.
- **Constraints**: when a `def` calls a method on a type variable of its own signature (directly, or through another function with constraints), the inferred signature carries the constraint, written after the result:

  ```
  (def (show_it x) (pretty x))                 # (show_it x:a) text where a: pretty
  (def (pair_it x y) ((pretty x), (pretty y))) # (pair_it x:a y:b) (text, text) where a: pretty, b: pretty
  ```

  When one variable needs several traits they are joined with `+`: `where a: pretty + size_of`. Variables are in order of first appearance in the signature, traits by name. The place that calls `show_it` fixes the impl from the types there, so the constraint is part of the signature: listed declarations, the comment on a `def` when a program is printed, and signatures attached to errors all write it (constraints are fixed after the source is read: when an item has an error while a source is read, the items after it that do not use the failed item are still read to the end, their errors are not reported, constraints are fixed from what was read, and then this error is written, so the attached signature also carries constraints, including those given by later `impl`s). Function values cannot be printed ([Function definitions](functions.md#function-values) section 8); to see a signature, use the tools; tests use `# expect signature show_it: (show_it x:a) text where a: pretty`. The head of a `def` still does not write types containing type variables, so it does not write constraints either; reading it back infers the same signature again.
- Constraints are only on type variables: when the needed impl is on a concrete type (the impl for `a?` in `(pretty (some x))`), it is replaced by that impl's context with the types substituted (`a: pretty`).
- `def`s that call each other (the same group) infer their constraints together: a caller in the group carries the callee's constraints on the variables they share.
- An `@inline` `def` is a macro checked at the call site; the constraints of the methods it uses count at the call site, and the macro has no constraints.
- In **registered sources**, `extern` declarations (methods of an `impl` and other builtin functions) can write constraints after the result (`(extern @pure (weight t:(table k v)) num where k: weighted)`, `(extern @pure (distinct l:[a]) [a] where a: eq)`). The traits of registered sources are read before their `extern` declarations, so `where` can write any trait of a registered source (of this module, of the modules every program opens, or by full name). The host function that implements it receives the dictionaries of these impls as generic type parameters (one `&E` per constraint, where `E` is the Rust trait given by the trait's `@rust`, in the order the signature writes the constraints; in the process it is `RunDict`, [How a host registers](host.md#dictionaries) section 3), and calls their methods as Rust does (`eq.eq(cx, a, b)`). Programs do not write constraints; writing one reports `a program writes no constraints: the check gives them`.
- When **redefining** a `def` with constraints ([Function definitions](functions.md#redefinition-recursion) section 6), the new body can only need constraints that are in the original signature (it can need fewer): calls read earlier pass impls by the original constraints. Needing more reports `f is defined before as (f x:a) text where a: pretty; a later definition replaces it only with the same signature, not (f x:a) text where a: pretty + size_of`.

<a id="when"></a>
## 4. When they are fixed, ambiguity

- Types are inferred as usual when each item (or each group of `def`s that call each other) is read; constraints are fixed together **after a source is read**: the constraints of every `def` in this source and the context of every `impl`. So in one source, an `impl`'s body can call a `def` defined later, and that `def` can in turn use this `impl` on another type.
- A program's top-level statements are not generalized: constraints are fixed when the whole program is checked, and every type must be fixed then.
- **Ambiguity**: a needed impl that falls on a type that nothing fixes is a check error, with no default: in a `def` it is a type variable not in the signature; at the top level it is a type not fixed. There are no exceptions.

  ```
  (pretty none)                     # pretty needs pretty for a type nothing tells: write the type of a parameter, as in x:TYPE
  (def (f g) g |> (if ((pretty empty) == "") id id))   # same as above, in f: the element type of empty cannot be fixed
  ```

<a id="pure"></a>
## 5. `@pure` methods

For a method with `@pure`, every implementation must be pure ([Evaluation](evaluation.md#model) section 0): a `def` body must be pure (only reading global variables, tuples, operators, and calls of `@pure` functions and pure `def`s), and an `extern` must have `@pure`; an impure one reports `(impl (pretty num)): pretty is @pure in pretty, and its body is not pure`. So a method call is judged pure or not by the method's declaration, whatever impl is used.

<a id="errors"></a>
## 6. Errors at check time

| case | error |
|---|---|
| trait head | `eg: the parameter of a trait is one letter, as in (eg a); found (eg a b)` |
| types in a method signature, missing result | `unknown type b in (trait (eg a) (m x:b) num)`, `m: a method gives a value: write its type after (m ...)` |
| method attributes, repeats, no methods | `a method is @pure or has no attribute; found @inline`, `eg has two methods named m`, `trait eg has no methods: ...` |
| trait name clash, repeat | `maybe is defined in module program as a type and as a trait`, `trait eg is defined twice in module program`, `trait num has the name of a type` |
| method name clash, redefinition | `m is defined in module program as a method of other and as a method of eg`, `def (m x): m is a method of eg; impls give it, not a definition` |
| unknown trait | `unknown trait egg; did you mean eg?` |
| type of an `impl` | `the type of an impl is a type with distinct letters as its parameters, as in (opt a); found (opt num)` |
| module an `impl` is written in | `(impl (sized text)) is written in module program; an impl is written in the module of sized (sized) or of text (io)` |
| two impls for one type | `sized (maybe a) is implemented in optsized and in program: one impl for a type` |
| methods missing, extra, repeated | `(impl (eg num)) has no n: write (def (n x) ...)`, `k is no method of eg; its methods: m`, `(impl (eg num)) writes m twice` |
| a method's `def` | `def (m x y) in (impl (eg num)): m takes 1 argument: (m x:num) num`, `... parameter x:text is num in (impl (eg num))`, `... the def of a method has no attributes`, `def (pretty x) in (impl (pretty (opt a))): the body of pretty takes num?, where pretty in (impl (pretty (opt a))) takes a?` |
| impure `@pure` method | `(impl (sized num)): size_of is @pure in sized, and its body is not pure` |
| no impl | `def (f x): pretty: text has no pretty: write (impl (pretty text) ...)`, `pretty: num? has no pretty: write (impl (pretty a?) ...)`, `pretty: [num] has no pretty: write (impl (pretty [a]) ...)` |
| function types, tuples | `pretty: num->num has no pretty: function values have no impls`, `pretty: (num, num) has no pretty: a tuple has no impls` (for tuples with `eq`, `ord`, `show` see section 7) |
| no impl for written values, compared values, operator operands | `print writes (a 1): t has no show: write (impl (show t) ...)`, `the program writes its value inc (the program starts with no previous output): num->num has no show: function values have no impls`, `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`, `distinct: t has no eq: write (impl (eq t) ...)` |
| `@derive` | `@derive takes eq, ord or show; found pretty: write (impl (pretty (maybe a)) ...)`, `(maybe a) derives eq twice`, `cannot derive eq for budget: plain has no eq: write (impl (eq plain) ...)`, `unknown attribute @derived of a type; known: @derive @postfix @default` |
| ambiguity | `pretty needs pretty for a type nothing tells: write the type of a parameter, as in x:TYPE` (`(pretty none)`) |
| redefinition with extra constraints | `def (f x): f is defined before as (f x:a) text; a later definition replaces it only with the same signature, not (f x:a) text where a: pretty` |
| program writes constraints | `a program writes no constraints: the check gives them` |

All are reported at check time; evaluation does not fail.

<a id="builtin-traits"></a>
## 7. The language's traits: `eq`, `ord`, `arith` and `show`

The language's sources declare four traits, visible to every program (modules `num` and `io` are both open):

```
(trait @equality (eq a) @pure (== x:a y:a) num)   # module num: 1 when x equals y
(trait @order (ord a)                       # module num: 1 when x is before y, when x is before or equal to y
  @pure (< x:a y:a) num @pure (<= x:a y:a) num)
(trait (arith a)                            # module num: x plus, minus, times, divided by y; 0 minus x
  @pure (+ x:a y:a) a @pure (- x:a y:a) a @pure (* x:a y:a) a @pure (/ x:a y:a) a @prefix @pure (- x:a) a)
(trait @display (show a) @pure (show x:a) text)   # module io: the text x is written as
```

The sources also write `@rust` for each (section 1): the Rust traits `tenon_lang::std::num::Eq` (method `eq`), `tenon_lang::std::num::Ord` (`lt le`), `tenon_lang::std::num::Arith` (`add sub mul div neg`), `tenon_lang::std::io::Show` (`show`).

- **Role attributes**: `@equality`, `@order` and `@display` tell the core the role this trait plays: the method of `@equality` is comparison (`distinct`, the tuple rule of `==`, structural comparison), that of `@order` is order, and that of `@display` is writing out for `print` and the program's value; the tuple rules and `@derive` apply only to these three. The core finds them by attribute, not by name. The attribute is written after `trait` and before the head, at most one per trait (`trait eq has one role; found @equality and @order`), and each attribute is on at most one trait (`@equality is declared on eq and on eq2: one trait has it`); the methods must fit the role: an `@equality` trait has only one method, an operator taking two values of the parameter type and giving a type whose carrier is `word` (std's is `num`); an `@order` trait has exactly two such methods (first "before", then "before or equal"); a `@display` trait has only one method, taking one value of the parameter type and giving a type whose carrier is `str` (std's is `text`); when they do not fit, it reports `trait NAME: @order is on a trait whose methods are (== x:a y:a), or (< x:a y:a) and (<= x:a y:a), giving a type carried as word, or (show x:a) giving one carried as str` (the same text for all three roles); the core looks only at the carrier and does not recognize the result type by name, and the result of the tuple rules and `@derive` is the type the trait declares; other attributes report `unknown attribute @hash; known: @equality @order @display`. These are errors when reading registered sources; a program's traits cannot write attributes (`trait same2: @equality is written only in the sources the language and the host register`).

- **Operators are methods**: `==`, `<`, `<=`, `+ - * /` and prefix `-` are methods of these traits, written only infix or prefix (`a == b`, `a <= b`, `-a`, with a module `a num.< b`), not written as calls by name; a program's traits can also use operator names as method names, and using them needs a visible declaration ([Lexical structure and syntax](syntax.md#fixity) section 7); methods written before their operand are marked `@prefix`. `!= > >=` are not methods but `@inline` definitions of module `num` ([Expressions](expressions.md#operators) section 1), so a type that has `ord` has `> >=`, and one that has `eq` has `!=`. `ord` has no superclass: having `ord` does not need `eq`.
- **`eq`**: both sides must be the same type (`"x" == 3 compares text and num`), as with other traits' methods, with no exception: one side `X?` and the other `X` are also different types (`o == 3 compares num? and num: write (else D o)`), and sum type values are the same (`(some (some 1)) == (some 1)` reports that the two sides have different types).
- The method `show` of **`show`** is an ordinary function: `(show x)`, `x |> show`. Its parameter is a type variable, so when a list is handed to it `apply` and `map` are equally specific, and `[num] |> show` reports `show gets [num] by @junction apply and @junction map alike: write the type it takes` ([Evaluation](evaluation.md#choosing) section 3.2); for the text of a whole list write `(show l)` (`[1, 2]`); for the text of each element write a function with a parameter of the element type (`(def (txt n:num) (show n))`, `l |> txt`). `(list.index 0) |> show` gives `text` (none is written as `none`).
- **Impls**:

  | type | `eq` | `ord` | `arith` | `show` | written in |
  |---|---|---|---|---|---|
  | `num` | the same number | from small to large | the wrapping arithmetic of [Expressions](expressions.md#arithmetic) section 2 | decimal | `core/num.tn`, `core/io.tn` |
  | `f64` | IEEE 754 `==` (`nan` equals no value, `0.0` equals `-0.0`) | from `-inf` to `inf`; `nan` has no order with anything (`<` and `<=` are both 0) | IEEE 754 | the shortest text that reads back as the same value ([The language's modules (std)](std.md#io) section 6) | same as above |
  | `u8 u16 u32 i8 i16 i32 i64` | the same number | from the smallest value (for signed types, from the most negative) | wrapping modulo 2^n; `/` truncates toward 0, dividing by 0 gives all ones | decimal, negative numbers with `-` | structural `eq` |
  | `f32` | as `f64` | as `f64` | IEEE 754, rounded to single precision | the shortest text that reads back as the same `f32` | same as above |
  | `text` | the same text | byte-by-byte lexicographic order, prefixes first | none | as is | same as above |
  | `[a]` | same length and equal at each position by `a`'s equality; needs `a: eq` | none | none | `[x, y, ...]`; needs `a: show` | same as above |
  | `a?` (the type alias of `opt`, and type aliases with the same structure) | equal when both are none, not equal when one is none, otherwise by `a`'s; needs `a: eq` | none | none | values written as `a`'s, none written `none`; needs `a: show` | same as above |
  | tuples | the language's rule: present when every position's type has `eq`; compared position by position | the language's rule: present when every position's type has `ord`; looked at position by position: a position where `<` holds gives 1, one where `<=` does not hold (after, or no order, as with `nan`) gives 0, otherwise go to the next; at the end `<` gives 0 and `<=` gives 1 (`(nan, 1) < (nan, 2)` is 0, as with Rust tuples) | none | the same, written `(a, b, ...)` | none |
  | host foreign types | the impls the source registering it writes (there may be none) | as left | as left | as left | the source registering it |
  | type aliases | `@derive eq` or a written `impl` | `@derive ord` or a written `impl` | a written `impl` | `@derive show` or a written `impl` | the module of the type alias |
  | function types | none, and none can be written | none | none | none | — |

  Tuples have any number of positions and cannot be covered by a finite number of `impl` items, so this is a rule of the language; it applies only to `eq`, `ord`, `show`, and a program's traits still have no tuple impls (`a tuple has no impls`). `core/num.tn` and `core/io.tn` each have a comment line explaining it. Lists and `X?` have no `ord` for now; `arith` has impls for the ten number types, and programs can write it for their own types (`(impl (arith money) (def (+ x y) ...) ...)`), writing all five methods; an `ord` impl writes `<` and `<=` (missing `<=` reports `(impl (ord money)) has no <=: write (def (<= x y) ...)`).
- **No impl**: after `(type t <a: num>)`, `(a 1) < (a 1)` reports `(a 1) < (a 1): t has no ord: write (impl (ord t) ...)`, and likewise `>`, `<=`, `>=`; `"a" + "b"` reports `"a" + "b": text has no arith: write (impl (arith text) ...)`. When one operand is `X?` or a list, and the other is `X` or the needed impl exists on `X`, the hint says to write `X`: `(o < 3)` reports `o gives num?, where a num is needed: write (else D o)`; a call that maps over a list to give `[num]` reports `inc takes n:num and gives num; here it gets a list: write (inc X), X one element of it` (`((l |> inc) < 3)`).
- **Constraints**: parameters with no written type used only in comparison and arithmetic get their types from the check, and the signature carries constraints: `(def (lt m n) m < n)` is `(lt m:a n:a) num where a: ord`, `(def (add m n) m + n)` is `(add m:a n:a) a where a: arith`; a literal fixes the type: `(def (inc n) n + 1)` is `(inc n:num) num`.
- **Builtin functions that use them** carry constraints: `(extern @pure (distinct l:[a]) [a] where a: eq)`, `(extern (first p:[a]->[a]... l:[a]) [a] where a: eq)` ("different from the received value" is compared element by element by `eq`), `(extern @pure (same r:a? x:a?) num where a: eq)`, `(extern (print x:a...) where a: show)`. They receive impls by their constraints, and a written impl (an `eq` that does not compare by structure) gives the same answer for `==`, `distinct`, `same`, `first`, lists, `X?`, tuples, and derived sums.
- Each argument of **`print`** has its own type: in the declaration, only the type variable used by the last `TYPE...` parameter (`print`'s `a`) is, at each argument, that argument's type ([The language's modules (std)](std.md#declarations) section 1), so `(print 1 "a" (1, "x"))` needs a `show` for each of `num`, `text`, `(num, text)`; with no argument written, taking the previous step's output, it needs `show` for that value's type. Each value is written by its type's `show`, separated by spaces.
- **The program's value** is likewise written by its type's `show` (to stdout when the program runs), so when the whole program is checked its type must have `show`.
- So **function values cannot be written out**: `print` and the program's value are written by the `show` of the value's type (`(extern (print x:a...) where a: show)`), and function types have no `show` (as Haskell's `print` needs `Show`, which functions do not have). Function variables, function names written alone and partial applications are all function values, and lists, tuples, `X?` and sum type values containing function values have no `show` either: `(print inc)` reports `print writes inc: num->num has no show: function values have no impls`, `(print (inc, 1))` reports `print writes (inc, 1): num->num has no show: function values have no impls`, and a program whose last step gives `inc` reports `the program writes its value inc (the program starts with no previous output): num->num has no show: function values have no impls` ([Evaluation](evaluation.md#bare-names) sections 4 and 6). Those passed through type variables are also reported at check time: `(def (f x) (print x))` infers `(f x:a) where a: show`, and a later `(f inc)` reports `f: num->num has no show: function values have no impls`.
- When the type cannot be fixed, it is the ambiguity of section 4, with no exception for `print`'s arguments, the program's value or comparison: `empty |> distinct` reports `distinct needs eq for a type nothing tells: ...`, `empty == empty` reports `empty == empty needs eq for a type nothing tells: ...`, `(print none)` (`none` is a tag of `a?`) reports `print writes none needs show for a type nothing tells: ...`. Ways to write the type: a `def` that writes the parameter's type (`(def (unset x:(opt num)) x)`, `(print (unset none))`), or let another step fix it (`l |> (filter 0)` is `[num]` when `l` is `[num]`).
- **At run time**: when the impls of `eq` and `show` are **structural** (marked `@structural` (section 2), derived, or the tuple rule, and the impls they carry are structural too; when a derived sum type carries itself (`(type @derive eq nums <nil | cons: (num, nums)>)`, `<leaf | node: [tree]>`), it counts itself as structural, so only the other impls it carries are looked at), comparing and writing look only at the value's carrier and do not run the impl's methods: such `==` gets no impl written for it by the check and compares by structure (`Rhs::Same`); `distinct`, `same`, `first` compare by structure, and `print` and the program's value write by structure. All other impls run their methods. The default is not structural; registered sources mark it, and the core does not recognize it by name: std marks `eq` of the ten number types, `(eq text)`, `(eq [a])`, `(eq a?)`, `(show num)`, `(show text)`; `show` of number types other than `num`, `(show [a])` and `(show a?)` (values written without tags) are not marked and are written by their methods. When the dictionary fixed by the check is known and the method's implementation is an `extern` that takes no dictionary, the call runs that `extern`'s code directly, not through the dictionary (the code of `num`'s `<`, `<=`, `+ - * /` and prefix `-` is a typed host function on words, computed directly on words in the process through the word fast path, [How a host registers](host.md) section 3).

<a id="derive"></a>
## 8. `@derive`

```
(type @derive eq @derive show (maybe a) <nothing | just: a>)
(type @derive eq @derive show (list a) <nil | cons: (a, (list a))>)
```

- Written on the type alias item, after `(type` and before the head, each `@derive` followed by one trait name; only traits with a role (`@equality`, `@order`, `@display`) can be derived, in std `eq`, `ord` and `show` (the error lists these visible traits, `@derive takes eq, ord or show; found pretty: write (impl (pretty (maybe a)) ...)`), each trait written once (`(maybe a) derives eq twice`). Other attributes of a type alias report `unknown attribute @derived of a type; known: @derive @postfix @default` (for `@postfix` see [Sum types, case and type aliases](sums.md#aliases) section 2).
- The generated impl is an ordinary `impl`, in the module of the type alias, and the method's result is the type the trait declares; when the impls of the types of the values held are all structural, the derived impls of `eq` and `show` are too (section 7): `eq` is 1 when the two values have the same tag and the values held are equal by their type's `eq` (by the tuple rule when the value held is a tuple); `ord` first orders by tag name (the tags of a sum type have no order, so only by name), and with the same tag by the `<`, `<=` of the values held (for the same tag with no value, `<` is 0 and `<=` is 1): in `(type @derive ord (shape a) <dot | box: a | circle: (a, a)>)`, `(box 9) < (circle (1, 1))`, `(circle (1, 2)) < (circle (1, 3))`; `show` writes the name of a tag with no value, and `(TAG VALUE)` for one with a value (`(just 3)`, `(cons (1, nil))`; the tag writes only its name, not its module), the value held written by its type's `show`. A recursive type alias (`list`) uses this impl for itself in the values it holds.
- The context is inferred from the types of the values held (as with a written `impl`, section 2): `eq` of `(maybe a)` needs `a: eq`; when a held type has no impl it is an error (after `(type plain <p>)`, `(type @derive eq budget <b: plain>)` reports `cannot derive eq for budget: plain has no eq: write (impl (eq plain) ...)`).
- Type aliases with the same structure in two modules are the same type ([Sum types, case and type aliases](sums.md#tags) section 3): when both `@derive` the same trait they are the same impl, and the one read first is kept; when one derives and the other writes an `impl`, it reports `eq (maybe a) is implemented in optderived and in program: one impl for a type`. A type alias with the same structure as `X?` cannot derive `eq` or `show`, since the language has already written them for `a?` (section 2).
- A type alias without `@derive` has no `eq`, `ord`, `show`: comparing its values reports `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`, and printing reports `print writes (a 1): t has no show: write (impl (show t) ...)`.
- When a program is printed, the type alias item is written as written (with `@derive`), and the generated impls are not written separately; they are not written when declarations are listed either.
