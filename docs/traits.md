# Traits and impls

See also: [Evaluation](evaluation.md#choosing) section 3.2 for how a call takes its value; [Sum types, case and type definitions](sums.md); [How a host registers](host.md#dictionaries) section 3 for the Rust side.

- A **trait** declares a set of functions (**methods**), writing their signatures over one type parameter.
- An **impl** (`impl`) writes these methods for one type.
- When a method is called, the check picks the impl from the types of the arguments; at run time no type is looked up from a value.
- A `def` that uses methods need not know the concrete type: its signature carries a **constraint** (`where a: pretty`), inferred, not written by the program. The place that calls it picks the impl from the types there.
- The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2, one function, and the trait `pretty` with its impls and `show_it` below:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
```

```tenon setup
(trait (pretty a)
  (pretty x:a) text)

(impl (pretty num)
  (def (pretty x) "a number"))

(impl (pretty a?)                         # a? is (opt a)
  (def (pretty x) x |> (case (some v) (pretty v) none "none")))

(def (show_it x) (pretty x))              # (show_it x:a) text where a: pretty
```

```tenon
(def (twice x) (pretty x) |> (pretty))     # error: def (twice x): pretty: text has no pretty: ...
(show_it (some 3))                        # "a number"
(some 3) |> pretty                         # "a number": same as above
```

- std's traits `eq` (`==` is its method), `ord` (`<`, `<=`), `plus` (`+`), `arith` (`- * / %` and prefix `-`) and `show` (`print` writes values by it): section 7. `@derive`: section 8.
- The examples run in `tests/lang/traits-doc.tn`, `parse-trait.tn`, `infer-trait.tn`, `eval-eq.tn`, `eval-ord-arith.tn` and `eval-trait.tn`.

<a id="trait"></a>
## 1. How to write a trait

A trait is a top-level item, which any source can write, naming one type parameter and one or more method signatures over it.

```text
(trait [@ROLE] [@rust PATH] (NAME a)
  METHOD
  ...)
METHOD := [@prefix] [@pure] [@rust RNAME] (MNAME PARAM:TYPE ...) RESULT
```

- `(NAME a)` writes the trait's name and its **parameter**: a name without a module, of any spelling (`a`, `elem`). Within the trait it is the parameter, also where its name names a visible type elsewhere; it has nothing to do with names written elsewhere in the program.
- At least one method. Each writes its signature as `extern` does ([The standard library (std)](std.md#declarations) section 1): each parameter with a type, the result after it. Every method gives a value, so the result must be written.
- Method names are names (`pretty`, `size_of`) or operator names, and do not repeat. A method with an operator name is an operator by a declaration of the trait's module written before the trait, as for a `def` ([Function definitions](functions.md#def) section 1): `(infix ...)`, and two parameters; with `@prefix`, `(prefix ...)`, and one.
- The method attributes are `@pure` (section 5) and `@prefix`, for an operator written before its one operand (section 7), written before the signature.
- `@ROLE` and `@rust` are written only in registered sources (section 7 and below).

<details>
<summary>Details</summary>

**Head**

- Outside this item there are no type variables ([Lexical structure and syntax](syntax.md#types) section 4).

**Methods**

- The types can use the trait's parameter and any type a program can write, by whatever name (`(m x:a y:t)` after `(type t ...)`); other names are unknown types. `TYPE...` cannot be written.
- Parameters and results can be function types, with the same rules as `extern`.

**`@rust`** (registered sources only)

- `@rust PATH` gives the path of this trait's Rust trait. Host functions of `extern`s constrained by the trait receive dictionaries of its impls through it ([How a host registers](host.md#dictionaries) section 3).
- When a method's name is not a Rust name (an operator's symbol), `@rust RNAME` before the method gives its name in the Rust trait; other methods use their own names, a Rust keyword as `r#NAME` (`self`, `Self`, `super` and `crate` write `@rust`): `(trait @equality @rust tenon_std::num::Eq (eq a) @pure @rust eq (== x:a y:a) num)`.
- A trait that constrains some `extern` must write `@rust PATH` (`install` checks).
- With `@rust PATH` written, every method needs a Rust name; without it, no method may write `@rust`.
- A program's traits do not write it. The trait items `:browse` of `tenon repl` lists do not show `@rust` ([Interactive sessions](repl.md#commands) section 2).

**Errors**

- `eg: a trait has one parameter, a name without a module, as in (eg a); found (eg a b)`
- `m: a method gives a value: write its type after (m ...)`
- `unknown type b in (trait (eg a) ...)`
- `a method takes the attributes @prefix and @pure; found @inline`
- `trait eg has no methods: write (trait (eg a) (METHOD PARAM:TYPE ...) RESULT)`
- `eg has two methods named m`
- `@prefix ~~: no (prefix ...) of module program declares ~~ before it; a function with an operator name needs one` (for `@prefix (~~ x:a)` with no declaration); `@prefix ~~: a prefix operator takes one operand`
- `trait eq: == is no Rust name: write @rust NAME before the method`; `trait eq: == has a Rust name, and the trait no @rust PATH`; `trait eg: super is a Rust keyword with no raw form r#super: write @rust NAME before the method`
- `trait eg: @rust is written only in the sources the language and the host register`

</details>

<a id="trait-names"></a>
### 1.1 Trait names and method names

A trait name is a type name, and each method is a function of the trait's module.

- A trait name is a type name, like a type definition ([Sum types, case and type definitions](sums.md#type-definitions) section 2): it belongs to the module that defines it, apart from functions, variables and module names, and is looked up like a type definition where a trait is written (`impl`, `where`). Where a type is written only types are looked up: after a program defines the trait `num`, `x:num` is std's `num`.
- A method is a function of its module: `(trait (pretty a) (pretty x:a) text)` written in module `m` defines the function `m.pretty` with signature `(pretty x:a) text where a: pretty`.
- A trait is written before the items that use it (method calls, `impl`): the names of the trait and its methods are seen only below it, as with type definitions.

<details>
<summary>Details</summary>

**Trait names**

- `pretty` without a module is looked up as any name ([Names and modules](modules.md#lookup) section 4): this module's where it has one, else the opened module's; when several opened modules have it, it is ambiguous: write `m.pretty`.
- In one module a trait and a type definition do not share a name, and a trait defined again in its module, by a later source text, is written alike ([Names and modules](modules.md#define-in-module) section 5).
- A trait cannot have the name of a foreign type of its own module: in one module a foreign type, a type definition and a trait do not share a name ([Values, types and pipelines](pipeline.md#foreign) section 4). A trait of another module may have it, as a program's `num`.

**Method names**

- Lookup, full names, opening, ambiguity and printing are as for other functions ([Names and modules](modules.md#lookup) section 4).
- In one module, methods, functions, variables, `def`s and tags do not share names; a `def` cannot take a method's name.
- Methods cannot be redefined.
- A trait name and a method name can be the same, since type names and function names are apart.

**Errors**

- `pretty is defined in module program as a type and as a trait`
- `trait pretty is defined again in module program, and differently: it adds the method pretty2`
- `trait t has the name of a type of module w` (a registered source `w` that declares `(foreign t obj)` and then `(trait (t a) ...)`)
- `m is defined in module program as a method of other and as a method of eg` (`(trait (other a) (m x:a) text)` after `(trait (eg a) (m x:a) text)`); `m is defined in module program as a tag of maybe and as a method of eg` (`(type maybe <m | n>)` after it), and with the type first, `m is defined in module program as a method of eg and as a tag`
- `def (m x): m is a method of eg; impls give it, not a definition` (a `def` with a method's name)
- `pretty is a method of pretty; impls give it, not a definition` (redefining a method)

</details>

<a id="impl"></a>
## 2. Impls (impl)

An impl is a top-level item, which any source can write, giving each method of one trait for one type.

```text
(impl (TRAIT TYPE)
  (def (MNAME PARAM ...) BODY)
  ...)
```

- `(TRAIT TYPE)` writes the trait and the type that implements it. `TYPE` is a type constructor with distinct parameters: `num`, `text`, the foreign type `(table k v)` (registered by the tests), the type definitions `result`, `(list a)`, `(opt a)` (written `a?`; the two forms are the same head), the list `[a]`. It cannot be `(opt num)`, `(table a a)`, a parameter alone, a function type or a tuple. A name in it that names a visible type is that type: after `(type t ...)`, `(impl (eq t) ...)` is an impl for `t`, and `t` is no parameter in `(opt t)`; any other name without a module is a parameter, of any spelling (`(impl (eq [elem]) ...)`).
- Exactly one implementation of each method of the trait, written as a `def`: the name is the method name, the parameter count is that of the method's signature, and there are no attributes. Only prefix methods write `@prefix` (`(def @prefix (- x) ...)`).
- An impl holds nothing but its methods after `(TRAIT TYPE)`: any other word or form there is an error where it stands.
- The parameter types are the method's signature with `TYPE` put in: in `(impl (pretty (opt a)) ...)`, the `x` of `(pretty x)` is `(opt a)`. A type written for one is that type, with `_` for any part of it (`(def (pretty x:_?) ...)`, [Lexical structure and syntax](syntax.md#inferred-parts) section 4); how the name is read depends on what is written, so `f:_` is a value also where the method takes a function. The body must give the method's result type.
- An impl can need impls of other traits for its parameters: the body of `(impl (pretty (opt a)))` calls `(pretty v)`, where `v` has type `a`, so it needs `a: pretty`. This context is inferred, not written.
- An `impl` is written in the module of the trait or the module of the type, and a trait has only one impl for a type.

<details>
<summary>Details</summary>

**Head**

- The parameters have meaning only in this item.

**Methods**

- The body is checked against this signature, as with a redefined `def` ([Function definitions](functions.md#redefinition-recursion) section 6).
- The body cannot fix the parameters of `TYPE` to concrete types.
- These `def`s are not names of the module; only method calls reach them.
- Names in the body are looked up in the enclosing source. The body can call other `def`s and methods, including this trait's methods on other types or the same type (impls of recursive types call themselves this way).

**`extern` methods** (registered sources only)

- A method can be written as `(extern @pure (MNAME PARAM:TYPE ...) RESULT [where ...])`; the body is in Rust.
- The type variables in the types are the parameters of `TYPE`; the signature must be the method's signature with `TYPE` put in; parameter names may differ.
- `where` writes the impls it needs for these parameters (section 3).
- The Rust implementation is found by the full name `MODULE.(TRAIT TYPE).MNAME` (`table.(weighted (table k v)).weight`, registered by the tests).

**Structural impls** (`@structural`, registered sources only)

- Written after `impl` and before the head: `(impl @structural (eq num) (extern ...))`.
- It declares that the impl is the same as comparing or writing the value by its structure: numbers by value (floats by IEEE 754 `==`: `NaN` equals no value, `0.0` equals `-0.0`), text as is, lists element by element, `X?` and other sum types by tag and the value held, a host's foreign values by the host's own comparison and writing.
- With parameters, it holds when the impls for those parameters are structural too (`(impl @structural (eq [a]) ...)`).
- The core relies on the mark (section 7) and does not check it; the library that registers it guarantees it.
- An impl for a sum type is marked only where each type the sum carries has a structural impl of the same trait, a type parameter by the `where` of the impl. `tenonc` refuses another ([Using Rust libraries: tenonc](tenonc.md#traits) section 5).
- An `obj` type without `@clone` of a library declared by its source alone is not marked: its Rust type need not implement `Foreign`, so the mark would say nothing. `tenonc` refuses it ([Using Rust libraries: tenonc](tenonc.md#traits) section 5).
- It marks only impls of traits with `@equality` or `@display`, whose method is an `extern`. Programs cannot write `extern`, so only registered sources mark impls; impls without the mark are not structural.

**The context of an impl**

- The context is inferred from the methods' bodies (for `extern` methods, given by their `where`).
- Where the impl is used, the types put in for the parameters must have those impls too.

**Coherence**

- The module of a type:

  | Type | Its module |
  |---|---|
  | a type definition | the module of the type definition |
  | a host's foreign type | the module of the source that registers it |
  | `num`, `text` | `num`, `io` (which declare them) |
  | `[X]` (the foreign type `array`) | `list` |
  | `X?` (a type definition of `opt`) | `opt` |

- std's `(impl (eq [a]) ...)`, `(impl (show [a]) ...)`, `(impl (eq a?) ...)` and `(impl (show a?) ...)` are written in the traits' modules `std.num` and `std.io`.
- The one-impl rule is checked over the impls of **all modules** the program reads. An `impl` is an error when an existing impl of the same trait has a type that can be the same type as its own, unless it is that impl of its module defined again in a later source text, which replaces the bodies of its methods ([Names and modules](modules.md#define-in-module) section 5).
- Each type definition is a type of its own: one with the tags of `X?` (`(type (back a) <some: a | none>)`) has none of the impls of `a?`, and its own impls do not clash with them.
- An impl takes effect everywhere in the program that reads it, whether or not its module is opened: impls are not names, and only one is ever found.

**Order and printing**

- In one source the order of `impl` and `def` does not matter: constraints are fixed after the whole source is read (section 4). So it is with the order of `impl`s and statements or definitions of global variables: `x = (list.max [(a 3)])` may stand before `(impl (ord t) ...)`. An `impl` must be written after its trait.
- A printed program writes its traits and `impl`s as written, after the type definitions and before the `def`s.

**Errors**

- `the type of an impl is a type with distinct names as its parameters, as in (opt a); found (opt num)`
- `(impl (pretty (opt a))) has no pretty: write (def (pretty x) ...)`; for a missing prefix method, `(impl (arith money)) has no -: write (def @prefix (- x) ...)`; for a method the trait does not have, `+ is no method of arith; its methods: - * / % @prefix -`
- `k is no method of pretty; its methods: pretty`
- `(impl (pretty (opt a))) writes pretty twice`
- `expected (def (METHOD PARAM ...) BODY) in (impl (eq t)), found junk` (`(impl (eq t) junk (def (== x y) 1))`, at `junk`); `unexpected 5 after the pipeline` (`(impl ...) 5`)
- `def (m x y) in (impl (eg num)): m takes 1 argument: (m x:num) num`
- `def (m x) in (impl (eg num)): parameter x:text is num in (impl (eg num))`
- `def (m x) in (impl (eg num)): the def of a method has no attributes`
- `the body of pretty takes num?, where pretty in (impl (pretty (opt a))) takes a?`
- `extern declarations are only read from the sources the language and the host register` (an `extern` method outside registered sources)
- `(impl (ord num)): @structural marks an implementation of a trait @equality or @display, ...`; `@structural marks an implementation whose method is an extern`; `unknown attribute @fast; known: @structural`
- `(impl (sized text)) is written in module program; an impl is written in the module of sized (sized) or of text (io)`
- `tr t is implemented in imports.tr_of_program and in program: one impl for a type`: the program defines `(type t <a>)` and then imports `imports.tr_of_program`, which defines the trait `tr` and writes `(impl (tr program.t) ...)`, naming the program's type in full; the program then writes `(impl (tr t) ...)`

</details>

<a id="constraints"></a>
## 3. Constraints (where) and signatures

A method call needs an impl for its type; a `def` that calls methods on its own type variables passes that need on to its callers as a constraint in its signature.

- Calling a method needs its trait's impl for that type: `(pretty 3)` needs `pretty num`. The type is fixed at check time, so the impl is too; a missing impl is a check error (section 6).
- When a `def` calls a method on a type variable of its own signature (directly, or through another function with constraints), the inferred signature carries the constraint, written after the result:

  ```tenon
  (def (show_it x) (pretty x))                 # (show_it x:a) text where a: pretty
  (def (pair_it x y) ((pretty x), (pretty y))) # (pair_it x:a y:b) (text, text) where a: pretty, b: pretty
  ```

- When one variable needs several traits they are joined with `+`: `where a: pretty + sized`.
- The place that calls `show_it` picks the impl from its own types, so the constraint is part of the signature.
- Programs do not write constraints.

<details>
<summary>Examples</summary>

With the trait `pretty`, its two impls and `show_it` from the top of this file:

```tenon
(show_it 3)                              # "a number"
(show_it (some (some 3)))                # "a number": the impl for a? calls pretty on what it holds, twice
(show_it (list.index 5 [3]))             # "none"
(show_it "a")                            # error: show_it: text has no pretty: write (impl (pretty text) ...)
```

</details>

<details>
<summary>Details</summary>

**Method calls**

- A method parameter whose type is the trait's parameter is a type variable ([Evaluation](evaluation.md#choosing) section 3.2): `[num] |> pretty` is like `[num] |> id`. With `apply` and `map` both are equally specific, so the type must be written out (`(pretty l)`).
- Other parameters and the forms of call (writing the last parameter, filling it with the previous step's output, a name written alone, partial application, a function-type position) are as for other functions.

**Constraints**

- Variables are in order of first appearance in the signature, traits by name.
- Listed declarations, the comment on a `def` in a printed program, and signatures attached to errors all write the constraint.
- Constraints are fixed after the source is read. When an item has an error, the later items that do not use it are still read to the end (their errors are not reported), constraints are fixed from what was read, and then the error is written. So the attached signature carries constraints too, including those given by later `impl`s.
- Function values cannot be printed ([Function definitions](functions.md#function-values) section 8); to see a signature, use the tools. Tests write `# expect signature show_it: (show_it x:a) text where a: pretty`.
- The head of a `def` does not write types containing type variables, so it does not write constraints either; reading it back infers the same signature again.
- Constraints are only on type variables. A needed impl on a concrete type (the impl for `a?` in `(pretty (some x))`) is replaced by that impl's context with the types put in (`a: pretty`).
- `def`s that call each other (one group) infer their constraints together: a caller in the group carries the callee's constraints on the variables they share.
- An `@inline` `def` has the constraints its body needs, as any `def`: `(num.> x:a y:a) num where a: ord`.

**Constraints in registered sources**

- `extern` declarations (methods of an `impl` and other builtin functions) can write constraints after the result: `(extern @pure (weight t:(table k v)) num where k: weighted)`, `(extern @pure (distinct l:[a]) [a] where a: eq)`.
- The traits of registered sources are read before their `extern` declarations, so `where` can name any trait of a registered source (of this module, of a module the source imports, or by full name).
- The host function receives the dictionaries of these impls as generic type parameters, one `&E` per constraint in the order the signature writes them, where `E` is the Rust trait the trait's `@rust` gives ([How a host registers](host.md#dictionaries) section 3). It calls their methods as Rust does (`eq.eq(cx, a, b)`).

**Redefinition**

- When **redefining** a `def` with constraints ([Function definitions](functions.md#redefinition-recursion) section 6), the new body may need only constraints in the original signature (fewer is fine): calls read earlier pass impls by the original constraints.

**Errors**

- `a program writes no constraints: the check gives them`
- `f is defined before as (f x:a) text where a: pretty; a later definition replaces it only with the same signature, not (f x:a) text where a: pretty + sized`

</details>

<a id="when"></a>
## 4. When they are fixed, ambiguity

Types are inferred item by item, but constraints are fixed once a whole source is read, and an impl needed on a type that nothing fixes is an error.

- Types are inferred as usual when each item (or each group of `def`s that call each other) is read.
- Constraints are fixed together **after a source is read**: the constraints of every `def` in this source and the context of every `impl`. So in one source an `impl`'s body can call a `def` defined later, and that `def` can in turn use this `impl` on another type.
- **Ambiguity**: a needed impl on a type that nothing fixes is a check error, with no default and no exceptions. In a `def` it is a type variable not in the signature; at the top level it is a type not fixed.

  ```tenon
  (pretty none)                     # error: pretty needs pretty for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE
  (def (f g) g |> (if ((pretty none) == "") id id))    # error: def (f g): pretty needs pretty for a type nothing tells: ...
  ```

<details>
<summary>Details</summary>

- A program's top-level statements are not generalized: the types of each item are fixed by the item itself ([Evaluation](evaluation.md#top-level) section 6), and the constraints when the whole program is checked.
- `:t EXPR` of `tenon repl` runs nothing: an impl needed for a type variable of the type it writes is written as a constraint of that type, `:t show` writes `a->text where a: show` ([Interactive sessions](repl.md#commands) section 2).

**Errors**

- `pretty needs pretty for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE`

</details>

<a id="pure"></a>
## 5. `@pure` methods

Every impl of a `@pure` method must be pure, so a method call is judged pure or not by the method's declaration, whatever impl is used.

- Pure is as in [Evaluation](evaluation.md#model) section 0.
- A `def` body must be pure: only reading global variables, tuples, operators, and calls of `@pure` functions and pure `def`s.
- An `extern` must have `@pure`.

<details>
<summary>Details</summary>

**Errors**

- `(impl (pretty num)): pretty is @pure in pretty, and its body is not pure`

</details>

<a id="errors"></a>
## 6. Errors at check time

All errors about traits and impls are reported at check time; evaluation does not fail.

| case | error |
|---|---|
| trait head | `eg: a trait has one parameter, a name without a module, as in (eg a); found (eg a b)` |
| types in a method signature, missing result | `unknown type b in (trait (eg a) (m x:b) num)`, `m: a method gives a value: write its type after (m ...)` |
| method attributes, repeats, no methods | `a method takes the attributes @prefix and @pure; found @inline`, `eg has two methods named m`, `trait eg has no methods: ...` |
| trait name clash, repeat | `maybe is defined in module program as a type and as a trait`, `trait eg is defined again in module program, and differently: it adds the method n`, `trait t has the name of a type of module w` |
| method name clash, redefinition | `m is defined in module program as a method of other and as a method of eg`, `def (m x): m is a method of eg; impls give it, not a definition` |
| unknown trait | `unknown trait egg; did you mean eg?` |
| type of an `impl` | `the type of an impl is a type with distinct names as its parameters, as in (opt a); found (opt num)` |
| module an `impl` is written in | `(impl (sized text)) is written in module program; an impl is written in the module of sized (sized) or of text (io)` |
| two impls for one type | `tr t is implemented in imports.tr_of_program and in program: one impl for a type`, `show t is made by @derive and written again: one impl for a type`, `(impl (show t)) is defined again in module program, and differently: it is @structural` |
| methods missing, extra, repeated | `(impl (eg num)) has no n: write (def (n x) ...)`, `k is no method of eg; its methods: m`, `(impl (eg num)) writes m twice` |
| anything else in an `impl` | `expected (def (METHOD PARAM ...) BODY) in (impl (eq t)), found junk` |
| a method's `def` | `def (m x y) in (impl (eg num)): m takes 1 argument: (m x:num) num`, `... parameter x:text is num in (impl (eg num))`, `... the def of a method has no attributes`, `def (pretty x) in (impl (pretty (opt a))): the body of pretty takes num?, where pretty in (impl (pretty (opt a))) takes a?` |
| impure `@pure` method | `(impl (sized num)): size_of is @pure in sized, and its body is not pure` |
| no impl | `def (f x): pretty: text has no pretty: write (impl (pretty text) ...)`, `pretty: num? has no pretty: write (impl (pretty a?) ...)`, `pretty: [num] has no pretty: write (impl (pretty [a]) ...)` |
| function types, tuples | `pretty: num->num has no pretty: function values have no impls`, `pretty: (num, num) has no pretty: a tuple has no impls` (for tuples with `eq`, `ord`, `show` see section 7) |
| no impl for written values, compared values, operator operands | `print writes (a 1): t has no show: write (impl (show t) ...)`, `the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show`, `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`, `distinct: t has no eq: write (impl (eq t) ...)` |
| `@derive` | `@derive takes eq, ord or show; found pretty: write (impl (pretty (maybe a)) ...)`, `(maybe a) derives eq twice`, `cannot derive eq for budget: plain has no eq: write (impl (eq plain) ...)`, `unknown attribute @derived of a type; known: @derive @written @default @rust` |
| ambiguity | `pretty needs pretty for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE` (`(pretty none)`) |
| redefinition with extra constraints | `def (f x): f is defined before as (f x:a) text; a later definition replaces it only with the same signature, not (f x:a) text where a: pretty` |
| program writes constraints | `a program writes no constraints: the check gives them` |

<a id="builtin-traits"></a>
## 7. std's traits: `eq`, `ord`, `plus`, `arith` and `show`

std's sources declare nine traits, for equality, order, adding up, arithmetic, the bits of integers, writing out, what the conversions of numbers read, the zero of a type and the size and powers of numbers, visible to every program (modules `std.num` and `std.io` are both open). This section is about `eq`, `ord`, `plus`, `arith` and `show`; `bitwise`, `number`, `zero` and `power` are in [The standard library (std)](std.md#num) section 5.

```text
(trait @equality (eq a) @pure (== x:a y:a) num)   # module std.num: 1 when x equals y
(trait @order (ord a)                       # module std.num: 1 when x is before y, when x is before or equal to y
  @pure (< x:a y:a) num @pure (<= x:a y:a) num)
(trait (plus a) @pure (+ x:a y:a) a)        # module std.num: x plus y; texts and lists joined, x first
(trait (arith a)                            # module std.num: x minus, times, divided by y, what x / y leaves; 0 minus x
  @pure (- x:a y:a) a @pure (* x:a y:a) a @pure (/ x:a y:a) a @pure (% x:a y:a) a @prefix @pure (- x:a) a)
(trait (bitwise a)                          # module std.num: the bits of x and y, x shifted by n, each bit of x the other way
  @pure (& x:a y:a) a @pure (| x:a y:a) a @pure (^ x:a y:a) a @pure (<< x:a n:a) a @pure (>> x:a n:a) a @prefix @pure (~ x:a) a)
(trait @display (show a) @pure (show x:a) text)   # module std.io: the text x is written as
(trait (number a) @pure (bits x:a) num @pure (float_value x:a) f64 @pure (kind x:a) num)   # module std.num: the bits of x, the nearest f64, its kind
(trait (zero a) @pure (zero) a)             # module std.num: the zero of a, which sum starts from
(trait (power a) @pure (abs x:a) a @pure (pow x:a n:a) a)   # module std.num: x without its sign, x to the power n
```

- `==`, `<`, `<=`, `+ - * / %`, `& | ^ << >>` and the prefixes `-` and `~` are methods of these traits, written only infix or prefix (`a == b`, `a <= b`, `-a`, with a module `a num.< b`), never as calls by name. `!= > >=` are not methods but `@inline` definitions of module `std.num` ([Expressions](expressions.md#operators) section 1): a type that has `ord` has `> >=`, and one that has `eq` has `!=`.
- Both sides of `eq` must be the same type, with no exception: `X?` on one side and `X` on the other are different types.
- Numbers and text have `eq`, `ord`, `plus`, `zero` and `show`, and the number types also `arith` and `power`, the integer types `bitwise`; lists have `plus` and `zero`; lists, `X?` and tuples have `eq` and `show` when what they hold does, and tuples also `ord`; a type definition has them by `@derive` or a written `impl` (section 8); function types have none (table below).
- The method `show` is an ordinary function: `(show x)`, `x |> show`. For the text of a whole list write `(show l)`; `[num] |> show` is an error.
- `print` writes each argument by its type's `show`, separated by spaces, and **the program's value** is written the same way, so their types must have `show`: function values cannot be written out.
- When the type cannot be fixed, it is the ambiguity of section 4, also for `print`'s arguments, the program's value and comparison: `(print none)`, `empty == empty`.

<details>
<summary>Examples</summary>

```tenon
l = [1, 2]
(def (txt n:num) (show n))
(show l)                   # "[1, 2]": one text
l |> txt                   # [1, 2]: a list of two texts
l |> show                  # error: show gets [num] by @junction apply and @junction map alike: write (show X), X the whole [num]
(print 1 "a" (1, "x"))     # writes 1 a (1, x)
(1, 2) < (1, 3)            # 1: tuples are compared position by position
```

</details>

<details>
<summary>Details</summary>

**Rust traits**

The sources also write `@rust` for each (section 1):

| Trait | Rust trait | Rust method names |
|---|---|---|
| `eq` | `tenon_std::num::Eq` | `eq` |
| `ord` | `tenon_std::num::Ord` | `lt le` |
| `plus` | `tenon_std::num::Plus` | `add` |
| `arith` | `tenon_std::num::Arith` | `sub mul div rem neg` |
| `bitwise` | `tenon_std::num::Bitwise` | `and or xor shl shr not` |
| `zero` | `tenon_std::num::Zero` | `zero` |
| `power` | `tenon_std::num::Power` | `abs pow` |
| `show` | `tenon_std::io::Show` | `show` |

**Role attributes**

- `@equality`, `@order` and `@display` tell the core the role a trait plays. The core finds these traits by attribute, not by name.

  | Attribute | Role | Its methods must be |
  |---|---|---|
  | `@equality` | comparison: `distinct`, the tuple rule of `==`, structural comparison | one operator taking two values of the parameter type, giving a type carried as `word` (std's is `num`) |
  | `@order` | order | exactly two such operators: first "before", then "before or equal" |
  | `@display` | writing out, for `print` and the program's value | one method taking one value of the parameter type, giving a type carried as `str` (std's is `text`) |

- The tuple rules and `@derive` apply only to these three; their result is the type the trait declares. The core looks only at the carrier, not at the result type's name.
- The attribute is written after `trait` and before the head. A trait has at most one, and each attribute is on at most one trait.
- These are errors when reading registered sources; a program's traits cannot write role attributes.

**Operators are methods**

- A program's traits can also use operator names as method names, after the program's declarations of them; using them needs a visible declaration ([Lexical structure and syntax](syntax.md#fixity) section 7). Methods written before their operand are marked `@prefix`.
- An `impl` of a trait with operator methods needs no declaration of its own: its `def`s take the shape of the trait's methods (`(impl (eq t) (def (== x y) ...))` in a program).
- `ord` has no superclass: having `ord` does not need `eq`.

**`eq`**

- This is as with other traits' methods: `(some (some 1))` and `(some 1)` are different types too.

**`show`**

- Its parameter is a type variable, so when a list is handed to it, `apply` and `map` are equally specific ([Evaluation](evaluation.md#choosing) section 3.2).
- `(show l)` gives `[1, 2]`; for the text of each element write a function with a parameter of the element type (`(def (txt n:num) (show n))`, `l |> txt`).
- `(list.index 0) |> show` gives `text` (none is written as `none`).

**Impls**

| type | `eq` | `ord` | `plus` | `arith` | `show` | written in |
|---|---|---|---|---|---|---|
| `num` | the same number | from the most negative to the largest | adds, wrapping | the wrapping arithmetic of [Expressions](expressions.md#arithmetic) section 2 | decimal | `tenon-std/src/num.tn`, `tenon-std/src/io.tn` |
| `f64` | IEEE 754 `==` (`nan` equals no value, `0.0` equals `-0.0`) | from `-inf` to `inf`; `nan` has no order with anything (`<` and `<=` are both 0) | IEEE 754 | IEEE 754 | the shortest text that reads back as the same value ([The standard library (std)](std.md#io) section 6) | same as above |
| `u8 u16 u32 u64 i8 i16 i32` | the same number | from the smallest value (for signed types, from the most negative) | wrapping modulo 2^n | as `num`, wrapping modulo 2^n | decimal, negative numbers with `-` | same as above |
| `f32` | as `f64` | as `f64` | IEEE 754, rounded to single precision | IEEE 754, rounded to single precision | the shortest text that reads back as the same `f32` | same as above |
| `text` | the same text | byte-by-byte lexicographic order, prefixes first | joins, `x` first | none | as is | same as above |
| `[a]` | same length and equal at each position by `a`'s equality; needs `a: eq` | none | joins, `x` first, as `list.concat` | none | `[x, y, ...]`; needs `a: show` | same as above |
| `a?` (the type definition of `opt`) | equal when both are none, not equal when one is none, otherwise by `a`'s; needs `a: eq` | none | none | none | values written as `a`'s, none written `none`; needs `a: show` | same as above |
| `(dict k v)` (module `std.dict`) | as many entries, and the keys and values at each position equal by `k`'s and `v`'s; needs `k: eq`, `v: eq` | none | none | none | `{a: 1, b: 2}`, `{}`; needs `k: show`, `v: show` | `tenon-std/src/dict.tn` |
| tuples | the language's rule: present when every position's type has `eq`; compared position by position | the language's rule: present when every position's type has `ord`; looked at position by position: a position where `<` holds gives 1, one where `<=` does not hold (after, or no order, as with `nan`) gives 0, otherwise go to the next; at the end `<` gives 0 and `<=` gives 1 (`(nan, 1) < (nan, 2)` is 0, as with Rust tuples) | none | none | the same, written `(a, b, ...)` | none |
| host foreign types | the impls the source registering it writes (there may be none) | as left | as left | as left | as left | the source registering it |
| type definitions | `@derive eq` or a written `impl` | `@derive ord` or a written `impl` | a written `impl` | a written `impl` | `@derive show` or a written `impl` | the module of the type definition |
| function types | none, and none can be written | none | none | none | none | — |

- Tuples have any number of positions, so no finite set of `impl` items covers them: the tuple impls are a rule of the language. It applies only to `eq`, `ord` and `show`; a program's traits still have no tuple impls (`a tuple has no impls`). `tenon-std/src/num.tn` and `tenon-std/src/io.tn` each have a comment on it.
- The language gives lists and `X?` no `ord`.
- `plus` has impls for the ten number types, `text` and lists; `arith` for the ten number types. A program can write them for its own types (`(impl (plus money) (def (+ x y) ...))`, `(impl (arith money) (def (- x y) ...) ...)`), writing all the methods: one of `plus`, five of `arith`.
- `+` alone needs only `plus`: `(def (twice x) x + x)` is `(twice x:a) a where a: plus`, and takes texts and lists too.
- An `ord` impl writes `<` and `<=`.

**No impl**

- Comparing or computing on a type without the impl is a check error: after `(type t <a: num>)`, `(a 1) < (a 1)`, and likewise `>`, `<=`, `>=`; `"a" - "b"`.
- When one operand is `X?` or a list, and the other is `X` or the needed impl exists on `X`, the hint says to write `X`: `(o < 3)`, or a call that maps over a list to give `[num]` (`((l |> inc) < 3)`).

**Constraints**

- Parameters with no written type, used only in comparison and arithmetic, get their types from the check, and the signature carries constraints; a literal fixes the type:

  ```tenon
  (def (lt m n) m < n)     # (lt m:a n:a) num where a: ord
  (def (add m n) m + n)    # (add m:a n:a) a where a: plus
  (def (sub m n) m - n)    # (sub m:a n:a) a where a: arith
  (def (inc n) n + 1)      # (inc n:num) num
  ```

**Builtin functions that use them** carry constraints:

```text
(extern @pure (distinct l:[a]) [a] where a: eq)
(extern (first p:[a]->[a]... l:[a]) [a] where a: eq)   # "different from the received value" is compared element by element by eq
(extern @pure (same r:a? x:a?) num where a: eq)
(extern (print x:a...) where a: show)
```

- They receive impls by their constraints, so a written impl (an `eq` that does not compare by structure) gives the same answer for `==`, `distinct`, `same`, `first`, lists, `X?`, tuples and derived sums.

**`print` and the program's value**

- Each argument of `print` has its own type: in the declaration, only the type variable used by the last `TYPE...` parameter (`print`'s `a`) is, at each argument, that argument's type ([The standard library (std)](std.md#declarations) section 1). So `(print 1 "a" (1, "x"))` needs a `show` for each of `num`, `text`, `(num, text)`.
- With no argument written, `print` takes the previous step's output and needs `show` for that value's type.
- The program's value is written to stdout when the program runs, so when the whole program is checked its type must have `show`.

**Function values cannot be written out**

- `print` and the program's value write by the `show` of the value's type (`(extern (print x:a...) where a: show)`), and function types have no `show` (as Haskell's `print` needs `Show`, which functions do not have).
- Function variables, function names written alone and partial applications are all function values ([Evaluation](evaluation.md#bare-names) sections 4 and 6). Lists, tuples, `X?` and sum type values that hold function values have no `show` either.
- Those passed through type variables are also reported at check time: `(def (f x) (print x))` infers `(f x:a) where a: show`, so a later `(f inc)` is an error.

**Ambiguity**

- Other cases: `(print (empty |> distinct))`; in `(print none)`, `none` is a tag of `a?`.
- To fix the type, write a `def` that writes the parameter's type (`(def (unset x:(opt num)) x)`, `(print (unset none))`), or let another step fix it (`l |> (filter 0)` is `[num]` when `l` is `[num]`).

**Structural impls**

- An impl of `eq` or `show` is **structural** when it is marked `@structural` (section 2), derived, or the tuple rule, and the impls it carries are structural too. The derived `show` of a type with a tag that has field names is not: a value does not hold their names.
- A derived sum type that carries itself (`(type @derive eq nums <nil | cons: (num, nums)>)`, `<leaf | node: [tree]>`) counts itself as structural, so only the other impls it carries are looked at.
- With a structural impl, comparing and writing look only at the value and run no method: `==`, `distinct`, `same` and `first` compare by structure, and `print` and the program's value write by structure. All other impls run their methods.
- The default is not structural. Registered sources mark it; the core does not go by name. std marks `eq` of the ten number types, `(eq text)`, `(eq [a])`, `(eq a?)`, `(eq (dict k v))`, `(show num)` and `(show text)`. `show` of the number types other than `num`, `(show [a])`, `(show a?)` (values written without tags) and `(show (dict k v))` are not marked and run their methods.
- How a call runs an impl's code: [How a host registers](host.md) section 3.

**Errors**

- `trait eq has one role; found @equality and @order`
- `@equality is declared on eq and on eq2: one trait has it`
- `trait NAME: @order is on a trait whose methods are (== x:a y:a), or (< x:a y:a) and (<= x:a y:a), giving a type carried as word, or (show x:a) giving one carried as str` (the same text for all three roles)
- `unknown attribute @hash; known: @equality @order @display @rust`
- `trait same2: @equality is written only in the sources the language and the host register` (a role on a program's trait)
- `"x" == 3 compares text and num`; `o == 3 compares num? and num: write (else D o)`; `(some (some 1)) == (some 1)` reports that the two sides have different types
- `show gets [num] by @junction apply and @junction map alike: write (show X), X the whole [num]` (`[num] |> show`)
- `(impl (ord money)) has no <=: write (def (<= x y) ...)`
- `(a 1) < (a 1): t has no ord: write (impl (ord t) ...)` (likewise `>`, `<=`, `>=`); `"a" - "b": text has no arith: write (impl (arith text) ...)`
- `o < 3 has operands of two types: num? and num: write (else D o)` (`(o < 3)`); `(l |> inc) < 3 has operands of two types: [num] and num: write (inc X), X one num of [num]` (`((l |> inc) < 3)`)
- `print writes inc: num->num has no show: function values have no impls` (`(print inc)`); `print writes (inc, 1): num->num has no show: function values have no impls` (`(print (inc, 1))`)
- `the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show` (a program whose last step gives `inc`)
- `f: num->num has no show: function values have no impls` (`(f inc)` above)
- `distinct needs eq for a type nothing tells: ...` (`(print (empty |> distinct))`); `empty == empty needs eq for a type nothing tells: ...`; `print writes none needs show for a type nothing tells: ...` (`(print none)`)

</details>

<a id="derive"></a>
## 8. `@derive`

`@derive TRAIT` on a type definition generates an ordinary impl of that trait for it.

```tenon
(type @derive eq @derive show (maybe a) <nothing | just: a>)
(type @derive eq @derive show (list a) <nil | cons: (a, (list a))>)
```

- Written on the type definition item, after `(type` and before the head; each `@derive` is followed by one trait name, and each trait is written once.
- Only traits with a role (`@equality`, `@order`, `@display`) can be derived: in std, `eq`, `ord` and `show`.
- It generates an ordinary `impl`, in the module of the type definition:

  | Trait | The derived impl |
  |---|---|
  | `eq` | 1 when the two values have the same tag and the values held are equal by their type's `eq` (by the tuple rule when the value held is a tuple) |
  | `ord` | first by tag name (the tags of a sum type have no order, so only by name); with the same tag, by the `<` and `<=` of the values held; for the same tag with no value, `<` is 0 and `<=` is 1 |
  | `show` | a tag with no value writes its name; one with a value writes `(TAG VALUE)`, the value by its type's `show`; one with field names writes `(TAG (.FIELD = VALUE, ...))`, the fields in the order of the definition, each by its type's `show` ([Sum types, case and type definitions](sums.md#fields) section 8); the tag writes only its name, not its module |

  ```tenon
  (type @derive ord (shape a) <dot | box: a | circle: (a, a)>)
  (box 9) < (circle (1, 1))           # 1
  (circle (1, 2)) < (circle (1, 3))   # 1
  ```

- The context is inferred from the types of the values held, as with a written `impl` (section 2): `eq` of `(maybe a)` needs `a: eq`.
- A type definition without `@derive` has no `eq`, `ord` or `show`: comparing or printing its values is an error.

<details>
<summary>Details</summary>

**Writing it**

- The error lists the visible traits that can be derived.
- Other attributes of a type definition are errors (for `@written` and `@rust Option` see [Sum types, case and type definitions](sums.md#type-definitions) section 2).

**What it generates**

- The method's result is the type the trait declares.
- When the impls of the types of the values held are all structural, the derived `eq` and `show` are too (section 7), except the `show` of a type with a tag that has field names.
- `show` writes `(just 3)`, `(cons (1, nil))`, `(acc (.name = ann, .balance = 0))`.
- A recursive type definition (`list`) uses this impl for itself in the values it holds.
- An impl that `@derive` makes is not written again: after `(type @derive show t <a>)`, `(impl (show t) ...)` is an error.

**Context**

- A held type without the impl is an error.

**Type definitions of the same tags**

- Type definitions of the same tags, in one module or two, are types of their own ([Sum types, case and type definitions](sums.md#sum-types) section 1), each with its own impls: one with the tags of `X?` derives `eq`, `ord` and `show` for itself, and `X?` gets none of them.

**Printing**

- A printed program writes the type definition item as written (with `@derive`); the generated impls are not written separately, nor when declarations are listed.

**Errors**

- `@derive takes eq, ord or show; found pretty: write (impl (pretty (maybe a)) ...)`
- `(maybe a) derives eq twice`
- `unknown attribute @derived of a type; known: @derive @written @default @rust`
- `cannot derive eq for budget: plain has no eq: write (impl (eq plain) ...)` (after `(type plain <p>)`, `(type @derive eq budget <b: plain>)`)
- `show t is made by @derive and written again: one impl for a type`
- `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`; `print writes (a 1): t has no show: write (impl (show t) ...)`

</details>
