# Values, types and pipelines

See also: [Evaluation](evaluation.md) for how values pass between steps; [Tuples](tuples.md); [Sum types, case and type definitions](sums.md).

The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2 and one function:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (add k:num n:num) n + k)
```

<a id="values"></a>
## 1. Values and types

Every value has one type, fixed before the program runs.

| Kind | Type written | Values | Given by |
|---|---|---|---|
| foreign types | `num`, `text`, `f64`, ... (section 4) | `3`, `"hi"`, `1.5` | std, hosts |
| lists | `[X]` (section 2) | `[1, 2]` | std |
| a value or none | `X?` (section 3) | `3`, `none` | std |
| tuples | `(A, B, ...)` ([Tuples](tuples.md)) | `(1, "a")` | the core |
| sum types | the name of its type definition `(type NAME <TAG: A \| ...>)`, such as `(list num)` ([Sum types](sums.md)) | `(circle 2)` | the core |
| functions | `A->B` | `inc`, `(add 1)` | the core |

- Types nest: `[[num]]`, `[(num, text)]`, `([text], num)`.
- Each step takes one value and gives one value ([Evaluation](evaluation.md#passing) section 2).

<a id="lists"></a>
## 2. Lists `[X]`

A list is an ordered sequence of values of one type.

- Elements may repeat (no dedup); the first element comes first.
- The empty list is the value `empty`, of type `[a]`; it passes on like any other list.
- A list is written by its elements: `[1, 2, 3]`, `[]` the empty list, `[[1], []]` a list of lists ([Lexical structure and syntax](syntax.md#literals) section 8). Its elements are read as the positions of a tuple, all of one type ([Tuples](tuples.md#syntax) section 1): `3 |> [inc, dbl]` gives `[4, 6]`, and `x:[num?] = [1, none]` takes each element through a `@convert` where one is defined.
- `[X]` is how the foreign type `(array X)` of module `std.list` is written: both forms are the same type, and a list type prints as `[X]`.
- What each function does with an empty list: [Expressions](expressions.md#numeric-functions) section 3 and [The standard library (std)](std.md#list) sections 3 and 4.

<a id="opt"></a>
## 3. `X?`: a value or none

`X?` holds either a value of `X` or nothing.

- Its values are `some v` (a value) and `none` (nothing); `some` and `none` are visible in every program.
- It is how the type definition `(opt X)` of module `std.opt` is written. Both forms are the same type, and it prints as `X?` ([Sum types](sums.md#type-definitions) section 2).
- An element taken from a list (`(list.index i l)`) is an `X?`.
- Take the value out with `case` ([Sum types](sums.md#case) section 4) or `else`.

<details>
<summary>Examples</summary>

```tenon
l = [3, 5]
(print (list.index 0 l))                                    # writes 3
(print (list.index 9 l))                                    # writes none
(print (else 0 (list.index 9 l)))                           # writes 0
(print ((list.index 1 l) |> (case (some v) v * 10 none 0)))  # writes 50
```

</details>

<details>
<summary>Details</summary>

- The type definition is declared `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`. Types print as `text?`, `a?`, `(num->num)?`.
- `X??` is `(opt (opt X))`, a different type: its value `some none` is not `none`.
- Another type definition of the same tags (`(type (maybe a) <none | some: a>)`) is another type, not `num?`: its values do not go where a `num?` is needed, and it has none of the impls and junctions of `X?`.
- The core hands no `X?` to a step by itself: junctions that call a step only on `some`, or turn `X` into `X?`, are written by a library or the program ([Evaluation](evaluation.md#junctions) section 3).

</details>

<a id="foreign"></a>
## 4. Foreign types

Foreign types are declared by the sources std and the hosts register; the core stores and passes their values without knowing what they mean.

- std declares `num` and `f64` (module `std.num`), `text` (module `std.io`), `array` (module `std.list`, written `[X]`) and `dict` (module `std.dict`). A host declares its own ([The standard library (std)](std.md#foreign-declarations) section 1.1).
- Their equality and printing come from the impls the declaring source gives (section 5).
- A foreign type belongs to the module whose source declares it, and is seen like the other names of that module ([Names and modules](modules.md#lookup) section 4): by its name where the module is this module or an opened one (`num`, `text`, and the toy's `sym`, whose module every program opens), else by its full name where the module is read in (`toy.tally` after `(import @qualified toy)`). A module that is not read in gives no type: without `(import toy)`, `tally` is an `unknown type`.
- Two modules may each declare a type of one name, and a program may define its own type named like a foreign type of another module. The name alone is then the one of the module whose names are written, where it has one ([Names and modules](modules.md#lookup) section 4); where it has none and two opened modules have one, the name alone is ambiguous (`tally is ambiguous: w1.tally and w2.tally are both visible; write one of them`) and the full names tell them apart; types print in full where the name alone would not name them. Within one module a foreign type, a type definition and a trait do not share a name (`type t is a foreign type of module w`).
- A foreign type may take parameters: `(foreign (table k v) obj)` is written `(table num text)`, `[(table num text)]`, `(table num text)?`. One without parameters is written by its name: `num`.

<details>
<summary>Details</summary>

- Only registered sources can write `(foreign ...)`.

**Type parameters**

- A function type as a parameter needs parentheses: `(table (num->num) num)`.
- `(num)` is only grouping.
- Two types are the same when their names and every parameter are the same; parameters are invariant.
- Inference works through parameters like through tuples: after `(extern (put k:a v:b t:(table a b)) (table a b))`, `(def (twice k v t) t |> (put k v) |> (put k v))` gets `(twice k:a v:b t:(table a b)) (table a b)`.
- Types print as written, and the printed form reads back as the same type.

**Literals, `[X]` and `X?`**

- The type of a literal without a suffix comes from a `(literal ...)` item ([Lexical structure and syntax](syntax.md#literals) section 8). std writes `(literal integer num)`, `(literal float f64)` and `(literal string text io.of_literal)`.
- `[X]` and `X?` are notations std declares with `@written` on the types' items: `(foreign @written "[_]" (array a) obj)` and `(type @written "_?" (opt a) ...)` ([Lexical structure and syntax](syntax.md#types) section 4). Another library may declare notations of its own, `{X ^ Y}` or `X!`, each written by one type only.

**At a junction**, a foreign value is handed on like a `num`, by the program's junction definitions ([Evaluation](evaluation.md#junctions) section 3).

**Errors**

- `no (literal integer ...) is visible: 3 has no type` (the same for floats and strings)
- `table has 2 type parameters, as in (table k v); found (table num)` (also `found table`); `num has no type parameters; found (num text)`; in an annotation, `type (table num) of parameter t: table has 2 type parameters, ...`
- `f takes t:(table num text); here it gets (table num num): (f t:(table num text)) num` when parameters differ
- `@written "[_]" is declared on array and on vec: one type has it`; `w: @written "[_]": it has 1 holes _ for 2 type parameters, one hole each`; `unknown attribute @integers; known: @written @clone @rust` (all notation errors: [Lexical structure and syntax](syntax.md#types) section 4)
- `foreign types are only declared by the sources the language and the host register`

</details>

<a id="equality-printing"></a>
## 5. Equality and printing

`==` and printing follow each type's `eq` and `show` impls ([Traits and impls](traits.md#builtin-traits) section 7).

**Equality**

- `num` and `text` compare by value; lists, tuples and `X?` position by position (`none` equals only `none`).
- Values of a sum type compare by `@derive eq` (tag and carried value) or by a written impl.
- Foreign values compare by the impl their library gives; a host's type may have none.
- Function values have no equality.
- `distinct`, `first` and `same` need it (`where a: eq`); using them on a type without `eq` is a check error.

**Printing** (by `print`, and the program's value)

| Value | Printed |
|---|---|
| list | `[1, 2]`, `[]` |
| `X?` | the value, or `none` |
| tuple | `(1, a)` |
| type definition with `@derive show` | constructor form: `nothing`, `(just 3)`, `(acc (.name = ann, .balance = 0))` |
| foreign value | as its library writes it |

- Function values, and values that hold one, cannot be printed or be the program's value (a check error).

<a id="pipeline"></a>
## 6. Pipelines and assignment

A pipeline runs steps in order; an assignment names a value for the steps after it.

```text
f |> rest       ≡  first f, then rest                  (composition)
x = e |> rest   ≡  run rest under x = e                (binding)
```

- A pipeline is `a |> b |> c`; each part may be any expression. How the last parameter is filled in and how values pass: [Evaluation](evaluation.md) sections 1 to 3.
- `x = e` evaluates `e` (a call in it without its last parameter takes the previous step's output) and binds `x` for the rest of the pipeline, like `let x = e in rest` or `let` in a Haskell `do` block.
- The assignment itself has no value: it passes on the value it received ([Evaluation](evaluation.md#passing) section 2).

<details>
<summary>Examples</summary>

```tenon
(print (3 |> x = (add 1) |> x * 10))   # writes 40: (add 1) takes the previous output 3
(print (3 |> x = 7 |> (add x)))        # writes 10: the assignment passes 3 on
```

</details>

<details>
<summary>Details</summary>

- For a global variable, `e` must give the variable's type, which its definition fixed; a local variable has one type too, so binding it again needs a value of the same type ([Variables and scope](variables.md#locals) sections 5 and 6). Switches are assigned the same way (`use_cache = 0`, [Variables and scope](variables.md#switches) section 4).
- So a sequence is a scope ([Variables and scope](variables.md#global-scope) section 1), and an assignment as the last step binds a name nobody reads (the warning "bound and never read", [Checks and warnings](errors.md)), except as the last step of an `@inline` body, which lasts at the call ([Function definitions](functions.md#inline) section 4).

**Types at check time**

- Each step has a type: a call gives its signature's result through its junction ([Evaluation](evaluation.md#junctions) section 3); a step that passes its value on (`print`, `assert`, an assignment, a function with no result) has the type of that value.
- Signatures with type variables (`(id x:a) a`) are instantiated at each call, so an element that flows through `id` keeps its type.
- A `def`'s parameter and result types not written are inferred from its body ([Function definitions](functions.md#params) section 2).
- Before the run, every value's type and every junction's definition are fixed.

</details>
