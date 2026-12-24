# Evaluation

See also: [Values, types and pipelines](pipeline.md); [Function definitions](functions.md); [Checks and warnings](errors.md).

**About the examples**

- The value of one step goes to the next step only through the `@junction` and `@convert` definitions that count in its module (section 3).
- The examples in sections 0–8 run after the set of junction definitions from section 3.2 (`tests/lang/imports/flow.tn` is the same set) and the lines below. Section 9 adds its own set of definitions.
- The examples run in `tests/lang/evaluation.tn`, `eval-partial.tn` and `eval-sequence-examples.tn`; lists are written as printed, `[1, 2]`.

```tenon setup
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))
(def @junction (each step l) (list.flat_map step l))
(def @junction (keep_some step l) (list.filter_map step l))
(def @convert (some x) (opt.some x))
(def @convert (one x) (list.one x))
(def (inc n:num) n + 1)
(def (add k n:num) n + k)
(def (dup n:num) [n, n])
(def (times n:num p:num->num x:num) (p x) * n)
xs = [1, 2]
```

<a id="model"></a>
## 0. The evaluation model

Functions have only parameters; a pipeline handles only two things: the output of a step, and how it fills the missing parameters of the next step: through a junction, or as if written there where that step has no result.

1. Running a step means evaluating it.
2. Something that is already a value evaluates to itself and does nothing: constants, bound variables and function values.
3. A parameter of function type gets a function value: the body of a function or a constant, evaluated only each time it is called, or the function that what is written gives, evaluated once like any argument ([Function definitions](functions.md#three-cases) section 2.2).
4. A call is evaluated when all its parameters have values: the written arguments, and the missing parameters filled from the previous step's output (section 3). Side effects (`print`) happen only then.
5. The name of a function (`def`, builtin function, function variable, function parameter) is a call, with or without parentheses.
   - Parentheses only serve to write arguments: `f` and `(f)` are the same call, and `(f x)` is a call with `x` written.
   - The value of a call: the previous step's output fills the missing parameters through a junction (section 3), and one no junction can hand over is an error (section 2); a call without a result takes it as if it was written there (section 2); where no value comes from a step before, the call is a function value of the missing parameters (section 8).

<details>
<summary>Examples</summary>

```tenon
5 |> inc          # 6
5 |> (inc)        # 6: the same call as inc
3 |> (add 1)      # 4: k is written, n is filled by 3
"x" |> (add 1)    # error: add takes n:num; here it gets a text: (add k:num n:num) num
```

</details>

<details>
<summary>Details</summary>

**What is already a value** (item 2)

- constants: number and string literals (with a suffix, the value converted at program start); functions with no parameters such as `inf` and `empty`, which have no parameters to fill;
- bound variables: reading one gives the value it holds; the right side is not evaluated again;
- function values: closures and partial applications are values; evaluating one passes it on and does not call it.

**A name is a call** (item 5)

- When none is filled it is the function itself; when all parameters have values it is its result.
- So a function value is not another way of writing; it is the value of a call whose parameters are not all filled.
- The items of the top level are read by this rule, the same as the steps of a pipeline.

**Purity**

- A pure expression reads only global variables and variables it binds itself, and uses only pure functions (`@pure`, [The standard library (std)](std.md#declarations) section 1).
- It gives the same value on the same variable values and does nothing else.
- The core always evaluates as written; it does not skip evaluation because something is pure.
- The check uses purity to verify the implementations of methods marked `@pure` ([Traits and impls](traits.md)).

**Evaluation does not fail**

- When a value is handed to a place, there is a result as long as the types fit.
- Types and every junction are decided before the run. These are check errors:
  - a needed type that does not fit the given type, including `X?` given where `X` is needed (section 3.3);
  - a junction that cannot be told apart (section 3.2);
  - a step that lacks parameters and does not take the value the step before gives (section 2).
- Position, way of writing and number of arguments have no special cases: a bare function name (section 4) and a `TYPE...` with no arguments written (section 8) are both read by the fill rules and the types.
- At runtime, only failures outside the language end a run ([Checks and warnings](errors.md)):
  - an `assert` that does not hold;
  - recursion deeper than the run settings allow (2000 by default), in a run in process; a program compiled to Rust does not count calls;
  - a library function failing on its own, such as a host function that cannot read the text given to it;
  - running out of memory, which ends the process: a value larger than memory holds, as a `(list.range 0 n)` or `(text.repeat n s)` of a large `n`, or a recursion without end in compiled code.

</details>

<a id="missing-args"></a>
## 1. Missing parameters: filled from the previous step's output

When a call leaves out its last few arguments, the previous step's output fills them through a junction (section 3).

- With `apply` (`(def @junction (apply step x) (step x))`), `a |> (f x)` is `(f x a)` and `a |> f` is `(f a)`.
- A call missing `k` parameters takes **one** value. When `k ≥ 2` it is a tuple of those parameters, whose positions fill them in order (section 3.1): `(3, 4) |> add` is `(add 3 4)`.
- When no junction can hand the previous step's output over, it is an error at this call (section 2). Where there is no previous step's output (the start of a program or of a body), the call is a function value of the missing parameters (section 8).
- A call with its last argument written does not take the previous step's output. A written argument is handed to its parameter as it is, not through a junction: `(inc xs)` is an error, not a call on each element.
- Every call in a step without its last argument, however deeply nested, is filled from the previous step's output on its own; calls in the other arguments read the same value the step receives.

```tenon
(print (add 1 2))      # writes 3
2 |> (add 1)            # 3
(3, 4) |> add           # 7
3 |> add                # error: add takes (k:num, n:num); here it gets a num: ...
```

<details>
<summary>Examples</summary>

```tenon
5 |> (add inc)      # 11: add is missing n, filled by 5; inc in the k position reads 5 too, so k is 6
xs |> (add inc)     # [3, 5]: map hands each element to the whole step: (add (inc 1) 1), (add (inc 2) 2)
5 |> (add 1 inc)    # 7: n is written, so add takes nothing; inc is missing its argument and reads 5
5 |> (add 1 2)      # 3: everything is written; 5 is dropped with a warning (section 2)
```

</details>

<details>
<summary>Details</summary>

```tenon
t = 3
(inc t) |> show    # "4", same as t |> inc |> show
```

**A written last argument**

- It is one item like any other value argument; any form that gives its type will do ([Function definitions](functions.md#value-params) section 2.1): a variable, parameter, number, string, tuple, expression, or a step in parentheses (`(list.one 3)`, `(double 3)`, `(id 1)`).
- It does not go through a junction: the value is handed to the parameter as it is. When the types do not fit, it goes through at most one `@convert` (section 3.3).
- So a list `xs` written for `n:num` is not called element by element: `(inc xs)` is an error (below).

**Each call without its last argument is a junction site**

- However many calls a step has and however deeply they are nested, every call without its last argument (except those in function-type positions, section 0) is a junction site. Each is filled from the previous step's output through a junction on its own.
- A written last argument is never a value read by another parameter. In `a |> (f (g y) z)` the last argument of `f` is `z`, not filled by `a`; that of `g` is not written and is filled by `a`.
- `(f x g)` and `g |> (f x)` can differ: in the latter, `x` reads `g`.
- This is the same for all types, builtin functions and `def`:

```tenon
r = [1, 2, 3]
5 |> (list.index (id - 4) r)    # 2: id reads 5
```

**What reading calls read**

- Reading calls all read the value that the junction hands to this step (the value `step` receives).
  - When the last argument is filled and the junction calls element by element (`map`), the calls in other arguments read each element: after `(def (g3 n:num m:num) m * 10 + n)`, `r |> (g3 inc)` gives `[12, 23, 34]`.
  - When the filled parameter goes through `@convert`, they read the value before conversion.
  - When the types do not fit, each goes through at most one `@convert` of its own (section 3.3).
- A call missing several parameters reads their tuple, and so does a call of a function value (`3 |> (k hd)` after `k:num->[num]->num`). For expressions see section 3.4.
- A call without its last argument in a function-type position is a function value (section 0, item 3), and it reads the value given to that function: in `(filter (id > 1) r)`, `id` reads each element, giving `[2, 3]`.
- When a step has no call without its last argument, it gives its own value (`1 |> 2` gives 2, section 2).

**Filled together, never in part**

- The previous step's output fills the missing parameters or none of them; when it does not fit all of them together, it is an error:

```tenon
"a" |> (times 3)     # error: times takes (p:num->num, x:num); here it gets a text: ...
```

**Errors**

- `inc takes n:num; xs is [num], not a num`: `(inc xs)`, a list written for `n:num`.

</details>

<a id="passing"></a>
## 2. Steps and passing values

Each step of a pipeline `a |> b |> c` is evaluated in turn, and what passes between steps is one **value** of any type.

- The value may be a number, text, list, foreign value, none, tuple or function value (section 8). A pipeline gives the value its last step gives, in function bodies too.
- **A step that gives a value** passes its value to the next step, whether or not it read the previous step's output:

  ```tenon
  "x" |> 1 |> (add 1) |> (add 1)       # 3
  ```

- **Steps with no value** (`print`, `assert`, assignment, calls of functions with no result, top-level `(import ...)`) run as usual, and the core passes the value they receive on to the next step as it is, not through a junction:

  ```tenon
  2 |> (print "a") |> k = 5 |> (assert (k > 0) "positive") |> (add k)   # writes a, gives 7
  ```

- **What a call with no result lacks is filled as if the value was written there**: for a function `p` with no result, `v |> (p a)` is `(p a v)`. The value goes in as it is, or through at most one `@convert` where the types do not match (section 3.3), never through a `@junction`; so this works in a program without junctions, and a list goes in whole. To run it on each element write `xs |> (list.map (id |> p))`. The value passed on is the one received, not the converted one.

- **Reading the previous step's output**: a step reads it when somewhere in it there is a call without its last argument, such as `inc` in `(print "n" inc)`. A step that does not read it, written after `|>`, passes its own value on and the value of the step before is dropped: `1 |> 2` gives 2. The check warns when the dropped value was never read.
- **Parentheses are not special**: a pipeline in parentheses is one step, giving the value its last step gives or passes on, wherever it is written.
- **When no junction can hand the value over**, it is an error at the next step, whatever comes after it: `"x" |> (add 1)`, `"x" |> (add 1) |> 2`.

<details>
<summary>Examples</summary>

```tenon
5 |> (print "got" id) |> inc    # writes got 5, gives 6: print passes 5 on
5 |> x = inc |> (add x)         # 11: x = inc reads 5 and binds 6; the assignment passes 5 on
5 |> 7 |> inc                   # 8, with a warning: 7 does not read the previous step's output, which is dropped
```

</details>

<details>
<summary>Details</summary>

**When it is decided**

- Whether a step gives a value and whether it reads the previous step's output are decided before the run, by the signature of the called function and the junctions.
  - For a function of the same group (functions that call each other, whose signatures are inferred together with their bodies), the check of the whole group decides ([Function definitions](functions.md#redefinition-recursion) section 6).
- A call is read the same way wherever it is, regardless of what the called function returns. Whether it gives a number, text, list or tuple, the check sees whether that fits the next step or its place ([Function definitions](functions.md#result-type) section 5).
- In a function body: `(def (incs g:[num]) g |> inc)` runs `inc` on each element through `map` and gives `[num]`.

**A step that gives a value**

```tenon
3 |> show |> (id == "3")            # 1: show gives the text 3
```

**Steps with no value**

- Assignment includes `(a, b) = ...` ([Values, types and pipelines](pipeline.md#pipeline) section 6); functions with no result are those of [Function definitions](functions.md#def) section 1; the statements of a module read in by `(import ...)` form a sequence of their own (section 6).
- Their own missing parameters are filled from the received value as if it was written there: after `(def (say n:num) (print n))`, `3 |> say` writes 3 and passes on 3. After `(def @convert (one x) (list.one x))` and `(def (all l:[num]) (print l))`, `3 |> all` is `(all 3)`: it writes `[3]` and passes on 3. Several are filled by a tuple, as for any function (section 3.1), which is the value passed on: `(1 == 1, "a") |> assert` is `(assert (1 == 1) "a")` and gives `(1, a)`.
- This is only a pipeline rule; the function does not get an extra parameter from it.

**Parentheses**

- A parenthesized pipeline that starts with a value does not read the previous step's output from outside:

  ```tenon
  1 |> (2 |> (print "a")) |> show          # writes a, gives "2"
  ```

  ```tenon
  (def (sum t:(num, num)) (a, b) = t |> a + b)
  "x" |> ((1, 2) |> (print "a")) |> sum    # writes a, gives 3
  ```

**A pipeline can start from any value**: a variable, number, string, tuple, or a fully written call; a pipeline in parentheses too.

```tenon
"ab" |> (id < "b")    # 1
```

```tenon
x = (1 |> (add 1))
(print x ((1) |> (add 1)) (1 |> (add 1)))   # writes 2 2 2
(1 |> (add 1)) |> (add 1)                   # 3
```

```tenon
(def (sum t:(num, num)) (a, b) = t |> a + b)
(print ((1, 2) |> sum))           # writes 3
t = 7
t |> show                         # "7"
```

**Reading the previous step's output**

- The call without its last argument may be at the outermost level, or nested in an argument or in a step in parentheses; those in function-type positions do not count (section 0).
- Steps that do not read it: a variable `t`, a fully written call such as `(inc 4)`, a number, text, tuple, an expression that does not read it, a parenthesized pipeline that starts with a value.
- Dropping is the same for all values: `1 |> 2` gives 2, `"a" |> (inc 4)` gives 5, `(1, 2) |> 3` gives 3.
- When the value of the step before is dropped this way without anyone having read it, the check warns (below):

  ```tenon
  (def (f g) g |> inc |> (inc 4))   # warning: f: (inc 4) does not read the previous step's output, which is dropped
  3 |> f      # 5
  ```

- There is no warning at the start of a pipeline, or after an assignment that read the value (`R = id`) or a `print` (`g |> (print inc) |> (inc 4)`).
- The top-level statements of a program are one sequence (section 6) and are checked the same way: `(inc 2)` on the line after `(inc 1)` warns.

**When no junction can hand the value over**

- The error names the call and the value it gets: `"x" |> (add 1)` (below; [Checks and warnings](errors.md#types) section 1.4). It is the same for every kind of step (a call, a function variable or parameter, an expression, `case` without its last part) and wherever the step is written: at the top level, in a body, in an argument, in what is written where a function is taken.
- To give a function after a step that gives a value, write it where a function is taken: after `(def (tk g:num->num) (g 1))`, `5 |> (tk inc)` gives 2 ([Function definitions](functions.md#three-cases) section 2.2).
- When a written argument does not fit, a type error is reported, naming both sides (section 1).

**Warnings and errors**

- Warning `... does not read the previous step's output, which is dropped`, as in `(inc 2) does not read the previous step's output, which is dropped`.
- `add takes n:num; here it gets a text: (add k:num n:num) num`: `"x" |> (add 1)`.
- `inc takes n:num; the value before it, a num, fits, but no @junction here hands it on: define or import one, as in (def @junction (apply step x) (step x)); @junction flow.apply would fit, but std.flow is imported only with @qualified: write (import std.flow)`: `5 |> inc` after `(import @qualified std.flow)`, with no junction definitions.

</details>

<a id="junctions"></a>
## 3. Junction rules: how @junction and @convert are chosen

The core has no built-in way of handing a step's value to a next step that gives a result; only `@junction` and `@convert` definitions give one ([Function definitions](functions.md#junction-defs) section 10).

Three principles:

1. **The core has no junctions**: each is a definition of a module. std has one, `apply` of `std.flow`, which every program opens: it hands a step the value as it is, so that `5 |> inc` is `(inc 5)` in any program. A program or library that wants more, such as one for the elements of a list, or a conversion, writes them. The examples in this doc use the set from section 3.2.
2. **Every junction is decided uniquely at check time**: which definition is used and whether a conversion is used are both decided before the run. When they cannot be told apart (several are equally specific, or it depends on a type not yet decided) it is a check error; nothing is chosen at runtime.
3. **With no junction definitions, no value is handed to a step that gives a result**. So it is in a file with `(import @qualified std.flow)`, which does not open `std.flow` ([Names and modules](modules.md#import) section 3), and none of its own:
   - each step is evaluated on its own, and the pipeline's value is the value of the last step;
   - a step that reads no value (`5 |> (inc 1)`) drops the one before it, with a warning (section 2);
   - a step with a result that lacks a parameter after a step that gives a value is an error, as where no junction fits: `5 |> inc` reports `... but no @junction here hands it on: ...`;
   - a step with no result needs no junction, with or without such definitions: `5 |> print`, `5 |> (print "a") |> print` (section 2).

A definition counts in its own module, and with `@export` in the modules that open it ([Names and modules](modules.md#import) section 3). So a set of junctions can stand in one file that the others import.

A program's own junctions can also make a pipeline skip the steps after the first failure: [The standard library (std)](std.md#stop-at-err) section 11.

<a id="junction-site"></a>
### 3.1 Junction sites

A **junction site** is a place where the previous step's output is handed to a call that gives a result:

- each call in a step without its last argument (at the outermost level, or nested in an argument or in a step in parentheses; except those in function-type positions) is a junction site of its own;
- when a step is a reading expression, the whole expression (section 3.4).
- At a junction site the missing parameters are combined into **one** parameter: the parameter itself when one is missing, the tuple of them when several are. So a step always receives only one value: `(3, 4) |> add` fills `k` and `n`.

<details>
<summary>Details</summary>

- A `case` with the value to take apart not written is a junction site too, where its branches give a value.

**Not junctions**

- Assignment, `print`, `assert` and calls with no result take the received value and pass it on without a junction (section 2); the core does this as part of the sequence. A call with a result in an argument of theirs is a junction site of its own: `inc` in `xs |> (print inc)`.
- An `@inline` call is fed as a call of any `def` is; the junctions in its body are chosen once, at the definition ([Function definitions](functions.md#inline) section 4).
- A bare function name in a function-type position is a function value, not a junction site (section 4).

**One value per step**

- At a junction site, let `G` be the type of the incoming value, let the call be missing its last `k` parameters `P1 … Pk`, and let its result be `R`.
- The missing parameters are combined into **one** parameter `P`: `P1` when `k = 1`, the tuple `(P1, …, Pk)` when `k ≥ 2`.
- The step is then a function `step` of type `P->R` (the call with its written arguments).
- So "how many parameters to fill" is just "whether the types fit": when the flow is `(s, e)` and the next step is missing the two parameters `s` and `e`, `apply` fits.
- Missing one tuple parameter and missing two parameters need the same tuple type; the same tuple fits both and gives the same value.

</details>

<a id="choosing"></a>
### 3.2 Which junction: the most specific definition, then the nearest

A junction site uses the most specific `@junction` definition that matches it, trying definitions without a conversion first.

- A `@junction` definition `(j step x)` has the inferred signature `(j step:S->T x:F) U` ([Function definitions](functions.md#junction-defs) section 10). It **matches** at a junction site when the incoming value fits `x:F` and the step `P->R` fits `step:S->T`.
- Choosing:
  1. **No conversion first**: first look only at the definitions where the type `step` receives fits `P` directly.
  2. When there are none, look at the definitions that fit only when the value `step` receives is converted to `P` through one `@convert` (section 3.3).
  3. In each level take the **most specific** one: leave out each whose `(F, S->T)` another's is a special case of. Of those left take the **nearest**: one of the module itself goes before one of a module it opens with `(import M)`, and that before one of a module every program opens. When several as near are left, it is an error that lists them (below).
  4. None in either level: nothing hands the value over, which is an error at this step (section 2).
- A junction site uses only one definition; two are never chained automatically.

**The set used in this doc** (`tests/lang/imports/flow.tn` is the same set):

- a value is handed to the step as it is;
- a list is handed to the step element by element, with the results collected into a list, concatenated, or with nones removed;
- where `X?` is needed the value is made into `some`, and where `[X]` is needed it is made into a list holding only it.

```tenon
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
```

From this (`inc` takes `num`, `dup` takes `num` and gives `[num]`, `takes_list` takes `[num]`, `takes_opt` takes `num?`):

| value | next step | junction | result |
|---|---|---|---|
| `5` | `inc` | `apply` | `6` |
| `[1, 2]` | `inc` | `map` (the `a` of `apply` is `[num]`, which does not fit `num`) | `[2, 3]` |
| `[1, 2]` | `dup` | `each` (more specific than `map`) | `[1, 1, 2, 2]` |
| `[1, 2]` | `takes_list` | `apply` | the whole list |
| `[1, 2]` | `id`, `(if c p q)` | `apply` and `map` equally specific | check error: write the type |
| `3` | `takes_list` | `apply`, through `one` | `takes_list [3]` |
| `3`, `[1, 2]` | `takes_opt` | `apply`, `map`, through `some` | one value, one list |
| `[1, 2]` | `big` (gives `num?`) | `keep_some` (more specific than `map`) | `[2]`: nones removed |
| `o` (the `num?` given by `(list.index 0 xs)`) | `inc` | none (this set writes no junction for `X?`) | error: `inc takes n:num; here it gets num?: ...` |

(`big` is `(def (big n:num) (list.index 0 (filter (id > 1) (list.one n))))`: `some n` when greater than 1.)

<details>
<summary>Details</summary>

**Definitions in view**

- A junction site looks only at the definitions that count in its own module: those of the module itself, and those with `@export` of the modules it opens, by an `(import M)` of its own or because every program opens them (a registered source opens only what it imports).
- Not those without `@export` of another module, those of a module imported only with `@qualified` or only by other modules, nor those of the modules that import this one ([Names and modules](modules.md#import) section 3).
- Those of the module itself count in its whole text, also above the place they stand at, but for what their own bodies use ([Function definitions](functions.md#redefinition-recursion) section 6).

**Matching**

- Matching means `G` fits into `F` and `P->R` fits into `S->T`.
- Fitting is **one-way**: the types at the junction site are taken as fixed, and only the definition's type variables are given values. So a definition whose declared result is `b` can take `R = [num]`, while one whose result is `[b]` cannot take `R = c`.
- Type variables in `P` that do not appear in `G` (a polymorphic step, such as the `a` of `id`) are decided by the match; the others are fixed.

**Conversion in level 2**

- `3` given to a step that needs `num?`: the `3` filled in by `apply` becomes `some 3` through `some`.
- `[1, 2]` given to a step that needs `num?`: each element filled in by `map` goes through `some`.
- The conversion comes after the junction and acts on each value filled in; it does not convert the incoming value.
- Function bodies such as that of `each` can call other functions explicitly.

**`X?` in this set**

- `X?` has no junction in this set. To get the value it holds, write a `case` (`o |> (case some inc none 0)`) or `(else D X)` (section 3.3).
- A program that wants junctions for `X?` can write `(def @junction (when step o) (case (some v) (opt.some (step v)) none none o))` and `(def @junction (bind step o) (case (some v) (step v) none none o))` (`tests/lang/eval-junction-bodies.tn`).

```tenon
(def (big n:num) (list.index 0 (filter (id > 1) [n])))
1 |> (union id [1] [2]) |> inc                                # [2, 2, 3]
1 |> (union id [1] [2]) |> inc |> distinct                     # [2, 3]
0 |> (union id [2]) |> big                                    # [2]: 0 has no result (none)
1 |> (union id [2]) |> dup                                    # [1, 1, 2, 2]: dup gives lists, concatenated
3 |> inc                                                     # 4
3 |> (union id [1]) |> inc                                    # [4, 2]
```

- There is no implicit "take the first element": to get the first element write `(list.index 0 r)`, which gives `X?`.

**Errors**

- `id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`: no unique most specific definition.

</details>

<a id="convert"></a>
### 3.3 `@convert`: at most one conversion, none for `X?`

When a value is put into a place whose type is known and the types do not fit, it can go through **at most one** `@convert`.

- The places:
  - values filled in by a junction;
  - written arguments, the last one too;
  - operands of operators;
  - an assignment to a variable that has a type: a global one, a local one whose type is written there or that is bound before ([Variables and scope](variables.md#locals) section 5);
  - each position of a tuple written out where a tuple type is taken ([Tuples](tuples.md#syntax) section 1);
  - values given by a step in a function-type position, tuple positions too (a bare function name is given as it is and does not count, section 4);
  - the result of the function body of a `def` that redefines another, which keeps the signature of the definition before it ([Function definitions](functions.md#redefinition-recursion) section 6). Any other `def` gives what its body gives, also where `def`s that call each other take its result: it is converted where it is taken.
- A conversion is looked for only when the types do not fit; this is the condition for converting, not an order.
- **A place declared a type variable takes the value as it is**, whatever type the call makes the variable: the `x` and the `y` of `(def (s2 x y) (x == y))`, `x:a` and `y:a`, get values of one type, and so does what the functions given to a parameter `p:a->b` give. So it does not count which argument is checked first: `(s2 1 (some 1))` and `(s2 (some 1) 1)` are both errors.
- **No conversion is between types of one outermost constructor**, whatever is inside: `num?` is not made `num??`, nor `[num]` a `[num?]`, nor one tuple another of as many positions. Write it: `(opt.some o)`, `(list.map opt.some l)`. A `@convert` defined between two such types is an error.
- Conversions are not chained: `num` to `[num?]` does not go through two.
- `X?` given where `X` is needed has no conversion and is a check error. When a `num` is needed, `(else D X)` (module `std.opt`, used as `(else d:a x:a?) a`, [Expressions](expressions.md#numeric-functions) section 3) gives it: `((else 0 o) < 3)`.

<details>
<summary>Examples</summary>

```tenon
(def (takes_list l:[num]) l)
3 |> takes_list     # [3]: apply hands 3 over, and one makes it [3]
(takes_list 3)      # [3]: a written argument converts the same way
```

</details>

<details>
<summary>Details</summary>

- A conversion from `G` to `P` is found by the same one-way matching (section 3.2), taking the most specific one.
- The incoming value itself is not converted: when the start of a pipeline needs another type, write the conversion (`(start 0 empty) |> ...`).

**`X?` given where `X` is needed**

- When the type definition carries `@default F` ([Sum types, case and type definitions](sums.md#type-definitions) section 2), the error suggests writing `F`. This holds for an argument (the written last argument too), an operand, or the right side of a variable that has a type.
- The type definition for `X?` is written `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`, so the hint is `else`.

**Errors**

- `@convert A and B each turn G into P: keep one`: several equally specific conversions.
- `s2 takes y:num? here, for y:a; 1 gives num: write a value of type num?`: `(s2 (some 1) 1)`, a place declared a type variable, which the rest of the call makes `num?`.
- `inc takes n:num; o is num?, not a num: write (else D o)`; of an operand `o + 1 has operands of two types: num? and num: write (else D o)`: `X?` given where `X` is needed.
- `def (f n): the body gives [num], where its definition before gives num`: the result of a redefinition fits the result type of the definition before neither as it is nor through one `@convert`.

</details>

<a id="reading-expressions"></a>
### 3.4 Reading expressions

When a step in a pipeline is an expression (`id * 2`, `inc <= k`) rather than a call with missing parameters, the whole expression is one `step` with one parameter.

- The calls in the expression without their last argument and not in a function-type position (`id`, `inc`) read the step's parameter; none of them is a junction site of its own.
- The step's parameter is the value the junction hands it; each reading call is filled on its own by section 3.3, converting only when the types do not fit.
- When there is no reading call (`n + 1`), the step does not read the previous step's output and is evaluated on its own.

```tenon
(def (hd l:[num]) (else 0 (list.index 0 l)))
l = [5, 7]                                     # [5, 7]
3 |> (hd + 1)         # 4: apply hands it 3, and hd reads [3] through one
l |> (hd + 1)         # 6: apply hands it the whole list
(def (double n:num) n * 2)
3 |> (double + 1)          # 7: the expression is a num->num step, apply fills 3
l |> (double + 1)          # [11, 15]: map
```

<details>
<summary>Details</summary>

- Operator expressions in parentheses belong to it too: the `hd` in `(hd + 1) * 2` reads the same value.
- The junction is chosen as for a call (section 3.2), with one difference: `step` receives one value, and every reading call takes it. A definition needs no conversion where the value goes to every reading call as it is, and needs one where it goes to each as it is or through one `@convert` of its own.
- A call missing several parameters needs the tuple of those parameters (section 3.1), so reading calls can be missing different numbers of parameters, each converting on its own.

- When no junction can hand over a value that goes to all reading calls, it is an error at the step (below).
- When the type of the incoming value is not yet decided, it waits for it (section 3.5).

**Errors**

- `id + 1 takes num; here it gets a text`: `"a" |> id + 1`, the calls all need one type.
- `in pair + inc: pair takes (num, num), inc takes num; here it gets (num, num), which no @junction makes a value that goes to all of them`: `(3, 4) |> (pair) + (inc)`, for a `pair` that lacks two numbers.
- `g goes where inc takes num and where takes_opt takes num?: write g:TYPE`: `(def (w g) g |> (inc + takes_opt))`, where nothing tells the type of the value.

</details>

<a id="pending-types"></a>
### 3.5 Waiting for undecided types

When a choice depends on a type not yet decided (which junction, which conversion, whether an argument is read as a function, which of several types a field is of, which of several functions a name is), it waits until other uses in the same item, or in the same group of `def`s that call each other, decide the type.

- Every choice is decided before the run, regardless of the order of writing; the runtime does not look up types by value.
- What nothing decides is an error that asks for a type to be written. So is a choice that does not stay the only one once all types are known.

<details>
<summary>Details</summary>

**How it is decided**

- A choice is made as soon as only one is left, whatever the types still unknown turn out to be.
- When only choices that wait are left, a value whose type nothing tells gets the type of the place it goes to, as it is: `(def (f n) (inc n))` is `(f n:num) num`, and `(def (f g) (list.one g) |> inc)` is `(f g:num) [num]`. Then a place whose type nothing tells gets the type of the value.
- A value of unknown type is one of any type the place takes, so the empty list goes where any list is taken: with `(def (len l:[num]) 1)`, both `(len empty)` and `empty |> len` are 1, and `(def (first_of l) l |> (index 0) |> (else 0))` is `(first_of l:[num]) num`.
- A value that goes to two such places takes one type for both, or it is an error (below).
- **A name alone where a function is taken** (a parameter or variable with no type written, where a function of one parameter is taken) is that function or a value, then the function that always gives it (section 5). It takes the type of that place only after the values above have taken those of theirs. So where it also goes where a type that is no function is taken, one whose outermost form is a type definition, a number, text, a list, a tuple or a foreign type, it is of that type, and where the function is taken the function that always gives it, as with `x:_` written ([Function definitions](functions.md#untyped-params) section 2.3). Here `case` takes `t` apart and the inner `if` gives it on:

  ```tenon
  (type (tree a) <leaf | node: ((tree a), a, (tree a))>)
  (def (insert x t)
    (case leaf (node (leaf, x, leaf))
          (node (l, v, r)) (if (x < v) (node ((insert x l), v, r)) (if (v < x) (node (l, v, (insert x r))) t) t) t))   # (insert x:a t:(tree a)) (tree a) where a: ord
  ```

  - Where that place is of a type variable, a function goes there too, and the name is of the type of the function: in `(def (pair_up f n) fs = (list.one f) |> (if (n > 0) f (id * 2) n))`, `f` goes to the `x:a` of `list.one`, and it is `num->num`.
  - Where that type variable needs a trait, no function goes there, since function types have no impls ([Traits and impls](traits.md#builtin-traits) section 7): the name is a value of that type, and where a function is taken the function that always gives it. A type variable needs a trait there where an operator or an `extern` function needs one by its `where`, or a function defined before needs one in the same way, by its own calls; a trait needed only through an impl for a type made of the variable, or by a function of the same group, does not count. Here `x` and `y` go to the `a: ord` of `<`:

    ```tenon
    (def (big x y) (if (x < y) y x 0))   # (big x:a y:a) a where a: ord
    (big 3 5)                            # 5
    ```

  - Where it goes only where functions are taken, it is a function: `(def (pick c n m) (if c n m 0))` is `(pick c:num->num n:num->a m:num->a) a`.
- A field that several types have waits for the type of the value it is read or changed of. The uses of what it holds tell that type only where nothing else does, after all of the above ([Sum types, case and type definitions](sums.md#fields) section 8).

**The choice holds for the final types**

- The `@junction` and the `@convert` chosen are the only ones the rules of sections 3.2 and 3.3 give for the final types. When the final types would give another, or several alike, it is an error: `(def (f p:[num]->[num] g) g |> id |> p)` finds `g` a `[num]`, and for a `[num]` before `id` both `apply` and `map` match. It is the rule that writing all the types found together changes nothing ([Function definitions](functions.md#untyped-params) section 2.3).

**Whether a value or a function is taken**

- An argument of a parameter with no written type, or with `_` where its type is, can be read in two ways where it has a call that lacks its last argument: as a value, the call reading the value before it, or as the body of a function, reading what that function is given. The uses of the parameter decide which. When nothing does, it is an error: `(def (h p) 5 |> (p inc))`, where `inc` gives 6 or is the function `p` takes.
- What the uses tell is as if it were written, in whatever order they stand: with a `tk2` that takes `g:(num->num)->(num->num)`, the `p` of `(def (h p) (tk2 p) |> (p (p inc)))` has that type, so the inner `(p inc)` is the function the outer call takes.
- An argument that waits is read once the types it waits for are told, so a use inside it tells nothing before that.
- Where the first error is inside such an argument that nothing outside told, the check writes the types found for all the parameters its reading may hang on together and checks again. When that leaves no error, or the first one elsewhere, the error asks for the type of one of them: among those of the function the argument is in, or where it has none those of the other functions of the group, the first in the order written whose type the reading waits on itself, as that of a parameter the argument calls, else the first; otherwise the error found is said as it is.
- With no value before it, `(p inc)` is read in one way: `inc` is the function value `num->num`, so `p` takes a function.
- In `(def (h p) (p (p inc)))` what `p` gives is not told, and it is an error too. With `p:(num->num)->num`, the inner `(p inc)` is a `num`, and the outer call is given the function that always gives it; with `p:(num->num)->(num->num)`, the inner `(p inc)` is itself the function the outer call takes. Write the one that is meant.

**Errors**

- `union gets [[num]] by @junction apply and @junction each alike: write (union id id X), X the whole [[num]]`: after `ll = (list.one (list.one 1))`, `ll |> (union id id)`.
- `g goes where inc takes n:num and where twice takes g:[num]: write g:TYPE`: after `(def (twice g:[num]) g |> (list.concat g))`, `(def (a3 g) (inc g) + (else 0 (list.index 0 (twice g))))`.
- Where the type to write has type variables, which a program does not write, the hint writes them `_`: `t goes where sz takes t:(tree a) and where concat takes x:[(tree a)] here, for x:[a] and ...: write t:TYPE, as in t:(tree _), with _ for a part the check infers`, for `(def (sz t:(tree _)) ...)` and `(def (both t) (sz t) + (else leaf (list.index 0 (list.concat t t)) |> sz))`.
- `def (f p g): with g:[num] written, the type found for it, id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`: the `f` above.
- `def (f p l): p gives [num], which only what follows tells: write p:TYPE`: `(def (f p:num->_ l:[num]) l |> p |> rows)`, for a `rows` that takes `[[num]]`.
- `def (h p): nothing tells whether p takes a value or a function, and inc is read in another way for each: write p:TYPE`: `(def (h p) 5 |> (p inc))`.
- `def (h p): p takes a function, and nothing tells whether (p inc) is that function or what it gives: write p:TYPE`: `(def (h p) (p (p inc)))`.

</details>

<a id="junction-run"></a>
### 3.6 Running junctions

A junction or conversion body is checked once and, at runtime, called at each junction site with that site's `step`.

- At runtime the function body is called, `step` being the closure at that site (the call with its written arguments), and each value filled in first goes through the chosen `@convert`.
- No junction is chosen inside the function body, so this is the same as expanding the function body at each site.
- The core knows the name of no junction, conversion or std function.

<details>
<summary>Details</summary>

- The function body of each junction and conversion definition is checked only once (the inferred and generalized signature, [Function definitions](functions.md#junction-defs) section 10).
- Each junction site is checked with the instantiated signature and the implementations of the constraints at that site.

**Like monadic bind**

- A pipeline is a chain of such compositions, and the definition at each junction site can differ; it is decided by the types before the run, not written out by the program.
- So `a |> (b |> c)` and `(a |> b) |> c` are not guaranteed to be the same; how each step reads is given by section 2.

</details>

<a id="by-types"></a>
### 3.7 Choosing among functions of one name

Where a name is a function of several modules, the types of each use of it choose one of them.

- This is where neither the local names nor this module have the name and more than one opened module does ([Names and modules](modules.md#lookup) section 4), or where a name is written with a module `M` and several of the modules it may mean have it, none of them named exactly `M` or this one; and every one of those definitions is a function, a `def` or an `extern`, with the types of all its parameters written: a type variable (`a` of an `extern`) or a type with `_` in it (`l:[_]`) counts, `x:_` does not; the result type need not be written. Either all of them give no value or all give one: where they differ, it is an error at the use that names those giving none, since whether a step gives a value is known before the types. A global variable, a tag, a type, a trait, a method of a trait, an operator, a `@junction` or a `@convert` definition never takes part.
- At a use with `n` arguments written:
  1. A function with fewer than `n` parameters is not one; a `TYPE...` parameter takes any number. Where only one is left, the use is that one, as if its full name were written.
  2. Each one left is tried with the types known so far, as if it alone were written: its parameters take the written arguments; where it lacks parameters and a value comes before the step, that value fills them as a written last argument would, as it is or the tuple of them; its result goes where the use goes. Where no value comes before, one that lacks parameters gives the function of them (section 8).
  3. First count those that fit with no `@convert` and no `@junction`. Where none does, count those that fit with at most one `@convert` for each argument and the value before handed on by a `@junction` (sections 3.2 and 3.3).
  4. The use is the one left among the first of these that has any. It is decided as soon as only one is left; one that does not fit stays out. One that fits as it is, where others fit only with a `@convert` or a `@junction`, is it as soon as no type still unknown can change that, or once nothing tells those types: where `m` has `(f l:[num])` and `n` has `(f o:[text]?)`, `(f ["a"])` is `n.f`, as `(f l)` is with `l = ["a"]`, and `(f [])` is `m.f`.
- A written argument that reads no value, a variable or a call with all its arguments written (`t`, `(wrap n)`), is tried by what it gives: a parameter that takes a value takes that value, and one that takes a function takes the function that gives it, whatever that function is given (section 8). So with `(def (wrap n:num) n > 0)`, `(filter (wrap n))` fits `list.filter`, whose `c:a->num` the `num` fits, and not a `filter` of a `text`, in a `def` as at the top level. An argument that reads the value it is given, as `(index 0)` or `(id > 1)`, or the name of a function alone, is tried once the place it goes to is known. A literal is tried by its type too, that of its elements told by them: `[1]` is a `[num]` and does not fit a `[num?]`, as a variable that holds it does not.
- One is out only where it surely does not fit, told by elimination. Each argument, the value before and the result are looked at alone, with the types known so far. One of them that can go to its place in no way rules the function out; one that can in a single way goes that way, and what that tells counts for the others; one that still can in several ways tells nothing and rules nothing out. No combination of their ways is tried, so a function that no combination lets fit may stay: where no more types are told, it is then among those the error names, which asks for a type. So `(def (f x) (tw x x))` is an error where `m` has `(tw x:num y:num)` and `n` has `(tw f:num->num x:num)`, as with `x:num` written: the `num` `x` is also the function that always gives it.
- A function with a `where` ([Traits and impls](traits.md#constraints) section 3) does not fit where the types known so far, those of step 3 each time, tell that an impl it needs cannot be there:
  - A type made by a known constructor has no impl of the trait: a function type, a list for `ord`, a type definition without one. So `(min [3, 1, 2])` is `list.min`: `num.min (x:a y:a) a where a: ord` would take a list for `x`. This holds whatever the parts still unknown are: no `[a]` has `ord`.
  - Or it has one, which needs an impl of its parts that cannot be there in the same way: `[t]` has `eq` only where `t` does.
  - A type not known yet, or a type variable of a signature, which can have the constraint, rules nothing out.
  - Every `impl` that the source text writes counts, before the use or after it. What an `impl` of the same text needs of the parameters of its type is told only once the text is read ([Traits and impls](traits.md#when) section 4), so that rules nothing out; what a `@derive` needs is told by the type.
  - Nothing else about the impls counts: where several functions are left, each with its impls there, it is an error as below.
- Several still left once all the types are known is an error that names them: nothing is chosen by the order of the modules, by the module or by which is more specific.
- It is decided within the item, or the group of `def`s that call each other (section 3.5), by the types of all of it. A `def` that uses such a name is never itself one of several: what nothing in its group tells is an error that asks for a type or a full name.
- While it waits, a value of unknown type does not take the type of a parameter of one of these functions (section 3.5): only the types decide.
- A name alone where a function is taken, a call that lacks arguments, a step of a pipeline and a reading call of an expression (section 3.4) all choose so. A name with a module that means one module (`list.length`, `program.x`) names its function and never chooses.
- Each use is decided on its own, by eliminating those that do not fit: no combination of the choices at several uses is tried. Where the choice at one use waits for that at another and no type tells either, it is an error.

<details>
<summary>Examples</summary>

`text` is opened by no library; with `(import std.text)`, `length` is `list.length (l:[a]) num` or `text.length (s:text) num`:

```tenon
(import std.text)
names = ["ab", "c"]
(print (length names) (length "xyz"))   # writes 2 3
names |> length |> print                # writes 2, gives 2: list.length takes names as it is, so text.length through map does not count
(def (f x) (length x) + (list.length x))   # (f x:[a]) num: list.length tells the type of x
```

With two opened modules, one with `(min l:[a]) a?` and one with `(min x:a y:a) a`:

```text
(min 3 5)              # the second: the first takes 1 argument
xs |> min              # the first: a list is no tuple (a, a)
(print (min xs))       # the first: with no value before, the second is a function, and print takes none
```

std's `list.min (l:[a]) a? where a: ord` and `num.min (x:a y:a) a where a: ord` are two such functions, which every program opens:

```tenon
x = (min [3, 1, 2])              # num.min needs ord for a list, so list.min: some 1
(def (least l:[_]) (min l))      # (least l:[a]) a? where a: ord
(def (both f) (min f))           # error: def (both f): min is ... here, and the types do not tell which: write one of them, or f:TYPE
```

**Errors**

- `length is list.length (l:[a]) num or text.length (s:text) num here, and the types do not tell which: write one of them, or x:TYPE`: `(def (f x) (length x))` after `(import std.text)`; the uses of `f` do not count.
- `wide fits none of its functions here: m.wide (x:num) [num] takes x:num, and it gets [num]; n.wide (x:text) [text] takes x:text, and it gets [num]`: `(wide [1])`; one reason for each, four at most, then how many others.
- `min fits none of its functions here: list.min (l:[a]) a? where a: ord needs ord, and t has no ord; num.min (x:a y:a) a where a: ord needs ord, and [t] has no ord`: `x = (min l)`, `l` a list of a `(type t <a: num>)` without `ord`. The type named is the one without the impl, which may be a part of what the function takes. Where a function is chosen before the type is known, as it is the only one left, the error is that of its full name: `list.min: t has no ord: write (impl (ord t) ...)`.
- `pair fits none of its functions here: m.pair (x:num y:num) num takes 2 arguments, and it gets 3; n.pair (x:text) text takes 1 argument, and it gets 3`
- `wide fits none of its functions here: m.wide (x:num) [num] lacks x:num, and the value before is sym; ...`: `(sym "a") |> wide`
- `length is list.length and m.length; m.length has a parameter with no written type (n), so the types do not choose between them: write the full name, or the type of n in m` ([Names and modules](modules.md#lookup) section 4).
- `say is m.say and n.say; m.say gives no value and the others one, so the types do not choose between them: write the full name`: `(say 1)` where `m.say` prints its argument (no value) and `n.say` gives it as its value.

</details>

<a id="bare-names"></a>
## 4. Bare function names: function value or call

A function name written with no arguments is read by the fill rules: in a function-type position it is a function value, elsewhere a call whose missing parameters are filled when a junction fits.

- It is the same with or without parentheses (`f` is `(f)`, section 0). Builtin functions are read the same as `def`, including `print` and `assert`, which have no result.

1. When the position needs a function type with only one parameter (the `c:a->num` of `filter`, the `p:[a]->[b]` of `union`, `f:num->num = ...`), the bare name (including `(f)` with no arguments written) is its function value, given to that position as it is. It does not go through a junction, and there are no conversions between function types.
2. Other positions: when there is a previous step's output, it fills the missing parameters through a junction (section 3) and the call is evaluated; when no junction can hand it over, it is an error (section 2). With no previous step's output it is a function value of the missing parameters (section 8).

- The result or function value obtained is handed to its position as usual; when the types do not fit, the check reports a type error, the same as for other values.

```tenon
(def (small n) n <= 1)
xs |> (filter small)    # [1]: rule 1
```

```tenon
(def (h n) n * 2)
3 |> (print inc h (inc + 1) dup)         # writes 4 6 5 [3, 3], gives 3: rule 2
1 |> (print "a" id) |> (print (1 + id))   # writes a 1, then 2, gives 1: rule 2, id is filled by 1
```

<details>
<summary>Examples</summary>

```tenon
(def (small n:num) n <= 1)
(print small)         # error: print writes small: num->num has no show: function values have no impls
(filter small xs)     # [1]: c of filter needs a function, and small is given as it is
5 |> (print small)    # writes 0, gives 5: print takes a value, so small is filled by 5
```

</details>

<details>
<summary>Details</summary>

- It is decided before the run. When the type of its position is inferred by the check of the same group, the check decides it ([Function definitions](functions.md#params) section 2).

**Rule 1 in detail**

- When the types fit it is this function (`(filter small)`, `(filter inc)`); otherwise a type error is reported, naming the missing parameters (below). One that lacks several parameters takes a tuple of them, or is the function itself where the value given is of the type of its first one ([Function definitions](functions.md#several-lacking) section 2.2).
- Its result does not go through `@convert` either, and neither do function-type positions in a tuple (below).
- A call with arguments written and other forms that lack a parameter (`(filter (under 3))`, `(union (list.map inc))`, `(filter (id > 1))`, `(inc + 0)`) are a step that reads the value given to that function, through a junction (section 5). The value it gives can go through one `@convert` by section 3.3: after `(def (ap f:num->num?) (f 1))`, `(ap (inc + 0))` goes through `some` and gives 2. What lacks no parameter is the function it gives or a constant ([Function definitions](functions.md#three-cases) section 2.2).
- A function with no parameters written bare lacks none, so it is the function it gives, or the constant function of its value, which can be converted the same way: after `(def (two) 2)`, `two` in a position that needs `num->[num]` gives `[2]` through `one`.
- When the position needs another function type (several parameters, or a parameter that is a function), the bare name is its function value, also for a tuple passed to a parameter `fs:(num->num, num)`, and at the program's top level too.

**More examples**

```tenon
(def (sq n:num) n * n)    # (sq n:num) num: only the last parameter n is missing
xs |> (filter (sq < 3))    # [1]: rule 2, applied to each element in the condition
```

```tenon
(def (under k:num n:num) n <= k)
# rule 2, no previous step's output: inc is a function value
(print inc)               # error: print writes inc: num->num has no show: function values have no impls
# rule 2, under lacks k and n
3 |> (print under)         # error: under takes (k:num, n:num); here it gets a num: ...
```

```tenon
inc + 1          # error: + needs a num; inc is num->num (the program starts with no previous output)
# as a file's program value: error: the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show
inc              # num->num: a session writes a function value as its type
```

```tenon
1 |> print         # writes 1, gives 1: same as 1 |> (print), passes on 1
# assert is missing c and msg, takes (num, text), and 1 is none
1 |> assert        # error: assert takes (c:num, msg:text); here it gets a num: ...
# print is filled by 1 and evaluated, no result
1 |> (id print)    # error: print gives no value, where id takes x:a
```

- Arguments written are read by section 3 as usual: in `xs |> (print inc)`, `inc` gets a list, goes through `map`, and writes `[2, 3]`.

**When a bare function cannot be evaluated**

- With no previous step's output (at the start of the top level), a bare function in a step position is its function value (section 8).
  - `inc`, `show` and `dup` written bare at the start of the top level are function values.
  - After a step that gives a value it is never one: `"a" |> times` is an error (missing three parameters, needs `(num, num->num, num)`, text does not fit).
- The same holds for calls with all arguments written except the last: `(add 1)` and `(times 2 inc)` at the start of the top level are function values of `num->num`.
- A function value cannot be stored in a variable with no function type written: `t = inc` at the start of the top level is an error (below).
- Functions with no result are the same: a program with a single `print` line ends with its function value, which is a check error (sections 6 and 8).

**The arguments of `print`**

- `print` takes `x:a...`, each argument of its own type. Its arguments take values that have `show`, not function values ([Function definitions](functions.md#function-values) section 8, [Traits and impls](traits.md#builtin-traits) section 7).
- A bare function is decided by rule 2:
  - when there is a previous step's output it is evaluated and its result is written (`id` writes the previous step's output);
  - when it cannot be evaluated it is a function value; function types have no `show`, and the check reports an error.
- Forms in parentheses are read by what they give: calls (including calls with the last argument written) and pipelines in parentheses give their values, and expressions give numbers.
- When an argument gives a function value, or a value that holds one (a tuple position, a list element, `X?`, a sum type value), the same error is reported. A function variable, or a parameter with a function type written, is called where there is a previous step's output, as any function is.
- Only after all arguments are evaluated in the written order is each value written, with the `show` implementation the check decided for its type.

```tenon
t = [1, 2]
(print (t |> inc) (else 0 (list.index 0 t)) (7 |> (print "inner")))   # writes inner, then [2, 3] 1 7
```

**"There is a previous step's output" is static** (section 6)

- Inside a parameter of function type there always is one: the value given to that function.
- At the start of the function body of a `def` without `@inline` there is none, unless the function body starts from a parameter (`(def (f g) g |> ...)`, [Function definitions](functions.md#def) section 1).
- The start of the function body of a `def` with `@inline` reads the previous step's output at the call site ([Function definitions](functions.md#inline) section 4).
- `(add 1)` and `(h)` written with parentheses are calls. Like bare names, their missing parameters are filled from the previous step's output through a junction, and when there is none they are function values.

**Errors**

- `union takes p:[num]->[a]... here, for p:[a]->[b]...; dup is num->[num]`: `1 |> (union dup)`.
- `filter takes l:[(num, num)] here, for l:[a]; xs is [num]`: `(filter under xs)` after `(def (under k:num n:num) n <= k)`.
- `union takes p:[num]->[a]... here, for p:[a]->[b]...; times is num->(num->num)->num->num`: `1 |> (union times)`.
- `ap takes f:num->num?; inc is num->num`: `(ap inc)` after `(def (ap f:num->num?) (f 1))`; in a tuple, `position 0 of the tuple takes num->num?; inc is num->num`.
- `inc gives num->num, a function value: a variable holds one where a function type is written for it, as in t:num->num = ...`: `t = inc` at the start of the top level.
- `print writes inc: num->num has no show: function values have no impls`; `print writes (inc, 1): num->num has no show: function values have no impls`.

</details>

<a id="operator-reading"></a>
## 5. What operator expressions and parameters of function type read

Operands of an operator are values evaluated at the call site, while a step written in a parameter of function type is a function value whose calls read what that function gives it.

- An operator expression is a call written infix ([Expressions](expressions.md#operators) section 1). Like any other step, it is evaluated at the moment it is reached.
- The operands are value parameters; calls in them without their last argument read the value of this step (section 3.4). Value parameters of any type are evaluated once at the call site, before entering the call: the `k` of `5 |> (add (id * 2))` is twice the previous step's output, giving 15.
- A step written in a parameter of function type (an operator expression, a call, a pipeline in parentheses) with a call that lacks its last argument is a function value (section 0), whatever type it gives: the body of a function. Those calls read the value that the function receiving it gives it; one that lacks nothing is the function it gives or a constant ([Function definitions](functions.md#three-cases) section 2.2). These read so:
  - the condition `c:a->num` of `filter`, `any` and `all`: given each element, evaluated for each;
  - the condition `c:a->num` of `if`: given the value of the last parameter `x` of `if`; for a list, the whole list.

```tenon
(print (xs |> (filter (id <= 1))))                          # writes [1]
(print (xs |> (if (any (id <= 1)) (filter (id > 1)) id)))   # writes [2]
```

<details>
<summary>Details</summary>

- Value parameters are the `k` of `add`, the `n` of `times`, and value parameters of any type ([Function definitions](functions.md#value-params) section 2.1).
- Recursion depth is counted from entering the call ([Function definitions](functions.md#redefinition-recursion) section 6).

**Operands of function type**

- An operator defined by a plain `def` is a function like any other, and a parameter of function type takes a function: an operand is read by the three cases of [Function definitions](functions.md#three-cases) section 2.2. With `(def (h n:num) n + 1)` and `(def (tk g:num->num) (g 1))`, after `(infix left 5 ~~)` and `(def (~~ g:num->num n:num) (tk g) + n)`, `h ~~ 3` is 5: `g` is `h` itself, which `tk` gives 1. Also `7 |> h ~~ 3` is 5.
- An operator defined with `@inline` (such as `&&` and `||`) is put in place, and its operands read **the value of the step they are in**, that is, the value this step received from the previous step's output, regardless of what the function body gives them. With `(def @inline (~~ g:num->num n:num) (tk g) + n)`, `7 |> h ~~ 3` is 11: `g` gives `(h 7)` whatever `tk` gives it. At the start of a program `h ~~ 3` is an error, since there is no value to read.
  - Where a call in the operand lacks its last argument, the operand is a step on the value of this step (with no previous step's output it reads no value, and reading one is an error, as elsewhere). Where it lacks nothing, the other two cases hold: `(mk 2) ~~ 3`, with `(def (mk n:num) (add n))`, passes the function `(mk 2)` gives and is 6.
  - So a call without its last argument in it reads the previous step's output of this step (section 2), and in an `@inline` body that of the call site. A function parameter or a function variable written alone is such a call, as a function name is: after `(def (w p:num->num) 4 |> (3 && p))`, `(w (id - 4))` is 0.
  - A parameter with no written type, written alone as such an operand, is a value, and the operand its constant: `(def (both x y) x && y)` is `(both x:num y:num) num`.
  - At runtime such a step is a closure evaluated on the value of this step; it does not read the value the function body gives when calling it. An operator whose body gives it on as an operand of another gives that closure on.
  - The operands of `extern` operators are all values ([The standard library (std)](std.md#declarations) section 1).
  - `(def @inline (&& a b) (if (a == 0) 0 (if b 1 0 a) a))` hands `b` to the condition of `if` and calls it on `a`. In `x |> (if (1 && id > 2) ...)`, `b` still reads the value received by the condition of the outer `if`.
  - `&&` and `||` go left to right, and `b` is evaluated only in the branch `if` chooses. So once the result is decided the later operands are not evaluated: `(0 && ((print "b") |> 1))` does not write `b`. An operand that gives the function itself is evaluated first, as a value operand is.

**Errors**

```tenon
xs |> (if (inc > 1) empty id)    # error: if takes c:[num]->num here, for c:a->num; inc > 1 gives [num], not a num
# at program start
1 && inc                         # error: && needs a value; inc is num->num (the program starts with no previous output)
```

- The start of a `def` function body has no previous step's output; `(def (under k) inc <= k)` is a type error, see [Function definitions](functions.md#def) section 1.

</details>

<a id="top-level"></a>
## 6. The top level: one sequence and the program's value

The top-level statements of a program are joined into **one sequence**, and they are its steps in order.

- **At the start there is no previous step's output** (not an empty list). Calls without their last argument and bare function names are function values here (section 4); where another type is needed, the check reports a type error noting that the program starts with no previous output.
- **Each statement continues from the value the one before gave**: once some earlier step has given a value, later statements have a previous step's output. Assignment passes on the value it receives, so after statements that are only assignments there is still none.
- **Each item is checked alone**, in a file as in a session: its types are told by what it writes itself, never by a later item. A variable or a value that an item leaves to the next ones has one type, known in full where the item ends (below).
- **The program's value** is the value the last step gives or passes on. It is written with the `show` of its type (to stdout when the program runs), the same as `print`, so it cannot be a function value, nor hold one.
- The top-level statements of an imported module are that module's own sequence, run once at the position of the `import`; for the importing program, `(import ...)` is a step with no value.

```tenon
3
(print inc)         # writes 4, gives 3
show                # "3": the program's value
```

```tenon
7 |> (print "a")     # writes a, gives 7: the program's value is 7
```

<details>
<summary>Details</summary>

**Imported modules**

- The top-level statements of an imported module are not joined in; they are that module's own sequence, under the same rules below ([Names and modules](modules.md#module-statements) section 3.1):
  - run once at the position of the `import`;
  - with no previous step's output at the start;
  - the values they give do not leave that sequence.
- For the importing program, `(import ...)` counts as a step with no value in the sequence, and the value it receives is passed on as it is (section 2).
- It is itself not a function but an item handled when the program is read in ([Names and modules](modules.md#import) section 3).

```text
7
(import m)     # the statements of m.tn run here; the values they give are not passed on
inc                   # gets 7, gives 8
```

**At the start**

- This is not an error in itself.
- Function values are fine where something takes them (a step that takes a function, function-type positions); `print` does not take them (section 4).
- In the statements of an imported module the note names that module.

  ```tenon
  (print "hello")                  # writes hello, the program has no value
  ```

  ```tenon
  # all arguments written except the last: a function value of num->num, an error as the program's value
  (add 1)                          # num->num: a session writes a function value as its type
  ```

- Bare function names and function variables are function values here (section 8): when `inc` or `dup` alone is the last statement, the program's value is a function value and the check reports an error (below).
- `(print inc)` and, after `(def (double n:num) n * 2)`, `inc |> double` are errors too (below).

  ```tenon
  m = (inc (add 1)) * 3     # error: m = (inc (add 1)) * 3: inc takes n:num; (add 1) gives num->num (the program starts with no previous output)
  ```

**Each statement continues**

- Statements that start with a value (`(inc 3)`, a variable) start from that value.
- In `u = 3 |> (print inc)`, `inc` is a function value and the check reports an error.
- Items that define global variables (`keep = 3`, [Variables and scope](variables.md#top-level-definitions) section 7) are not statements and are not in this sequence.

**Each item alone**

- A variable whose type its item does not tell is an error there; write the type:

  ```tenon
  t = empty              # error: t = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write t:TYPE = ...
  t:[num] = empty        # an empty list of numbers
  ```

- So is a local variable of the top level whose type its item leaves open, such as the `t` of `1 |> t = empty`, whether a later item reads it or not: later items can read it, and each item is checked alone. Within one item the uses do tell: `empty |> t = (filter 1) |> (else 0 (index 0 t))`.
- A value of such a type is passed on, but an item that reads it is an error, and so is one that is the program's value (below). An item that does not read it drops it.

**The program's value**

- When the last step is a step with no value (`print`, `assert`, assignment, a function with no result, `import`), it is the value that step passes on.
- When no step ever gave a value, the program has no value. A program with only `(import m)` has no value either, whatever the statements of `m.tn` give.
- Signatures and types of functions are shown by the host's tools that print programs and list declarations.

  ```tenon
  7 |> k = 5           # 7: the program's value
  ```

**Errors**

- `inc takes n:num; (add 1) gives num->num (the program starts with no previous output)`: `(print (inc (add 1)))`. In an imported module's statements the note is `(module m starts with no previous output)`.
- `double takes n:num; inc is num->num (the program starts with no previous output)`: `inc |> double` at the start.
- `print writes inc: num->num has no show: function values have no impls`: `(print inc)` at the start.
- `the program writes its value, and dup is num->[num] (the program starts with no previous output): function values have no show`
- `the program writes its value (inc, 1): num->num has no show: function values have no impls`

</details>

<a id="tuples"></a>
## 7. Tuples between steps

Tuples pass between steps like other values, and each position of a tuple is read on its own.

- The positions of a tuple are read by section 4, regardless of what the functions written there return. When there is a previous step's output, it fills each position through a junction, and the positions all use the same value; when it is a list, each element is run through `map`.
- Tuples pass between steps like numbers and text: a step with no value passes them on as they are; a step after `|>` that does not read the previous step's output drops the value of the step before, as in section 2.
- After a step that gives a tuple, a function whose last parameter takes the same kind of tuple is filled by the tuple, and so is a call missing several parameters that together form the same kind of tuple (section 3.1: `(3, 4) |> add`).
- For how tuples are written, their types, `index`, destructuring binds and functions that take tuples, see [Tuples](tuples.md).
- A list written out, `[a, b]`, reads its elements as a tuple reads its positions, all of one type ([Lexical structure and syntax](syntax.md#literals) section 8): `3 |> [inc, dbl]` gives `[4, 6]`, and on `[1, 2]` it gives `[[2, 3], [2, 4]]`.

```tenon
(def (mk n) (n + 1, n))
(def (swap t:(num, num)) (a, b) = t |> (b, a))
(def (sum t:(num, num)) (a, b) = t |> a + b)
(def (pair n:num g:[num]) (g, n))
(def (fst t:([num], num)) (g, n) = t |> g)
(print (3 |> (inc, dup)))                              # writes (4, [3, 3])
(print ((mk 2) |> (print "a") |> swap) ((3, 4) |> sum))  # writes a, then (2, 3) 7
[5] |> (pair 4) |> fst                                  # [5]
```

<details>
<summary>Details</summary>

- The check decides the type of each position.
- When a position needs a function type (a tuple handed to a parameter of tuple type), it is read by that type, the same as for parameters ([Function definitions](functions.md#function-params) section 2.2, [Tuples](tuples.md#syntax) section 1).
- When there is no previous step's output, the position is a function value.
- A function whose last parameter takes the tuple reads its positions with the destructuring binding `(a, b) = t` ([Tuples](tuples.md#reading) section 2).
- Other steps take the tuple by the junction rules, and when no junction fits it is an error.

```tenon
(def (pair n:num g:[num]) (g, n))
# no junction fits
[5] |> (pair 3) |> inc                        # error: inc takes n:num; here it gets ([num], num): (inc n:num) num
(list.one 5) |> (pair 3) |> (list.index 0)    # ([5], 3): index takes l:[a], the tuple becomes a list holding only it through @convert one (section 3.3)
```

- `(inc, 1)` at the start of the top level is a tuple `(num->num, num)` that holds a function value: it can be stored in a variable and handed to a parameter of tuple type, but not written (section 6).

</details>

<a id="partial"></a>
## 8. Partial application

A call with parameters missing, where no value comes from a step before, is a function value of those parameters.

- Every step is evaluated. Written arguments fill parameters from left to right; the missing parameters are filled together from the previous step's output through a junction (section 3.1).
- When there is no previous step's output, the value of the step is a **function value** made of the missing parameters, with the parameters kept in their original order. When there is one that no junction can hand over, it is an error (section 2).
- This value passes on as usual, to a step or a position that takes a function, and an error is reported when it is used wrongly. The program's value cannot be one (section 6).
- A function value can only be stored in a local variable with a function type written (`f:num->num->num = (add3 1)` in the examples below).
- A function value is used like a function: called with arguments (filled from the left, the rest from the previous step's output), passed to a parameter of function type, or written bare in a step position.

<details>
<summary>Examples</summary>

```tenon
(def (add3 a:num b:num c:num) a * 100 + b * 10 + c)
f:num->num->num = (add3 1)    # a is written; b and c are left
(f 2 3)                       # 123
3 |> (f 2)                    # 123: b is written, c is filled by 3
(2, 3) |> f                   # 123: the tuple fills b and c
"x" |> (add3 1)               # error: add3 takes (b:num, c:num); here it gets a text: ...
```

</details>

<details>
<summary>Details</summary>

**Examples with `f1`**

- `(def (f1 x:num p:[num]->[num] g:[num]) g |> p |> (print x))`:
  - `(f1 3)` is missing `p` and `g` and needs `([num]->[num], [num])`;
  - at the start of the top level it is `([num]->[num])->[num]->[num]` (two parameters, `[num]->[num]` and `[num]`, giving `[num]`); in `a |> (f1 3)` the list `a` does not fit, an error;
  - `f1` alone there is `num->([num]->[num])->[num]->[num]`.
- Builtin functions are the same: `(times 2)` leaves `p` and `x`; `(if (id > 1))` lacks `p`, `q` and the last parameter `x`, giving a function value of these three parameters.

**`TYPE...` parameters**

- When the last parameter is `TYPE...` and no argument is written, the last parameter counts as not written, and the previous step's output fills it with one value: `1 |> (print)` and `1 |> print` write `1` and pass on `1`. With no previous step's output it is a function value.
- As a function value, `TYPE...` is its last parameter, filled with one value when called.
- A `TYPE...` that is not the last parameter can have no arguments written, giving its natural empty case: with a previous step's output, `xs |> (union)` and `xs |> (first)` have no branches and so no results, giving an empty list. With none, at the start of the program, the last parameter is left missing as above: `(union)` and `(first)` are function values.
- No branch gives the element type of the list `xs |> (union)` gives, so another use must fix it: `(list.concat xs (xs |> (union)))`. As the program's value it reports `the program writes its value union, and nothing tells its type [a] in full: write it, as in x:TYPE = union`.

**Functions with no result**

- A function value of a function with no result has no position to go to:
  - handing it to a parameter is a type error;
  - `print` does not take it;
  - as the program's value it is an error too (section 6);
  - since a program cannot write the type of each argument on its own, it cannot be stored in a function variable either.
- A function with no result, with its parameters all filled and written where a value is needed, including as an argument of `print`, is an error (below).

**Where a function value can go**

- A pipeline can end with a function value (top-level statements, pipelines in parentheses, `def` function bodies), but the program's value cannot (section 6).
- With `f1`: `k:([num]->[num])->[num]->[num] = (f1 2)`.
- For how **function types** are written and their number of parameters (`A->B->C` and `A->(B->C)` differ; a function of several parameters goes where one of one is taken, not the other way), see [Function definitions](functions.md#function-values) section 8.

**A `def` that gives a function value**

- When the function body gives a function value, that value is the function's result, and the result in the signature is written as that function type.
- `(def (h x) (f1 x))`: the start of the function body has no previous step's output, so `(f1 x)` is a function value; the signature is `(h x:num) ([num]->[num])->[num]->[num]`, and the type is `num->(([num]->[num])->[num]->[num])`.
- When the function body starts from a parameter, the parameter is inferred from the missing parameters: the `g` of `(def (h x g) g |> (f1 x))` is `([num]->[num], [num])` (section 3.1), and `h` does not give a function value.
- The function value obtained is used again by the same rules: `(h 5)` gives `([num]->[num])->[num]->[num]`, which is stored in a variable with a written type (`k:([num]->[num])->[num]->[num] = (h 5)`) or handed to a parameter of function type and then called.
- When such a `def` carries `@inline`, it gives that function value in the run at the call site.
- Add parentheses as usual when writing the type: `k:num->(([num]->[num])->[num]->[num]) = h`. The types written in signatures and error messages carry the parentheses too, and read back as the same type.

**How to use a function value** follows the same rules as calling a function:

- Call a parameter or variable that holds a function value with arguments: `(k twice)` (`(def (twice g:[num]) g |> (list.concat g))`).
  - Arguments fill from the left; when some are left out, the previous step's output fills the missing ones through a junction; what still remains is a new function value.
  - After `k:([num]->[num])->[num]->[num] = (f1 2)`, `(list.one 5) |> (k twice)` fills `p`, the previous step's output fills `g`, and only then is `f1` called.
- Pass it to a parameter of function type: `(call2 f1)`, `(call2 (f1))`, where `call2` takes `h:num->([num]->[num])->[num]->[num]`.
  - What is written in such a parameter position (more than one parameter, or a parameter that is a function) is that function value, evaluated once where it lacks nothing.
  - For a function type with only one parameter, which is not a function (`[num]->[num]`, `num->text`, `a->b`, `num->(num->num)`), whatever its result, what is written is the body of a function (section 5), the function it gives or a constant: the three cases of [Function definitions](functions.md#three-cases) section 2.2.
- Written bare in a step position, the previous step's output fills the missing parameters through a junction: `x |> h`.

**When it does not fit**

- A function value handed to a step that takes no function is an error at that step, as any value is.
- When a written argument does not fit, the error names the types:

```tenon
(def (f1 x:num p:[num]->[num] g:[num]) g |> p |> (print x))
(def (h x) (f1 x))
(def (f2 g:[num]) g)
[1] |> (f1 3) |> f2              # error: f1 takes (p:[num]->[num], g:[num]); here it gets [num]: ...
w:num->([num]->[num])->[num]->[num] = h   # error: w holds num->([num]->[num])->[num]->[num]; h is num->(([num]->[num])->[num]->[num]): write w:num->(([num]->[num])->[num]->[num])
```

```tenon
(def (mix n:num h:num->num t:(num, num)) (a, b) = t |> (print n (h a) b))
# the last parameter of mix is a tuple
inc |> (mix 1 (2, 3))    # error: mix takes t:(num, num); inc is num->num (the program starts with no previous output)
(3, 4) |> (mix 1 inc)    # writes 1 4 4, gives (3, 4)
```

**Inference**: when a parameter with no written type is called with arguments (`(def (k h) (h 3 twice))`), the written arguments are all its parameters.

- Their types follow from how they are written:
  - a literal has the declared literal type, an operator expression the declared result type;
  - the types of tuples, variables and other expressions are decided by the check;
  - a step is a function with only one parameter, and the types of its parameter and result are also decided by the check.
- The result is decided by the position of the step. When the position does not decide it either, it is a type variable, with no default type:
  - `h` is `num->([num]->[num])->a`;
  - `(def (ap f) (f 1))` is `(ap f:num->a) a`;
  - `(def (f p n g) (p n g))` is `(f p:a->b->c n:a g:b) c`.
- When passed to a parameter of function type, it takes that parameter's type (`(def (k2 h) (call3 h))`).

**At runtime**

- An application with all parameters filled hands the values directly to that function, not through any variable; a tuple or function value that is the last argument of the next step's call is passed directly the same way.
- One not fully filled gives a function value: the original function value plus the parameters already filled.
- When it is called, it fills the value given to it into the missing parameters (the positions of that tuple when several are missing), then calls the original function value.

The examples in this section run in `tests/lang/eval-partial.tn`.

**Errors**

- `print is a function without a result, which is no value, where id takes x:a`: `(id print)` at program start.
- `print is a function without a result, which is no value, where print takes x:a...`: `(print print)`.
- `print gives no value, where id takes x:a`: `1 |> (id print)`.
- `say gives no value, ...`: `(print (say 1))`, with the `say` from [Function definitions](functions.md#def) section 1.

</details>

<a id="examples"></a>
## 9. Complete examples

This section takes one set of definitions through each rule of sections 0–8.

- The examples run in `tests/lang/eval-sequence-examples.tn`: first comes this set of definitions, then a line (or a few lines) of the program to look at, with its value or error after `#`.

```tenon setup
(type @derive show (res a) <err: text | ok: a>)
(def @junction (apply step x) (step x))                                       # hand to the step as it is
(def @junction (map step l) (list.map step l))                                # list: call once for each element
(def @junction (each step l) (list.flat_map step l))                          # each element gives a list: concatenate
(def @junction (then step r) (case (ok v) (step v) (err m) (err m) r))        # Result: a step that gives a Result
(def @junction (lift step r) (case (ok v) (ok (step v)) (err m) (err m) r))   # Result: other steps
(def @convert (one x) (list.one x))                                           # a -> [a]
(def @convert (second t) (a, b) = t |> b)                                      # (a, b) -> b
(def (inc n:num) n + 1)
(def (add k:num n:num) n + k)
(def (pair a:num b:num) a * 10 + b)
(def (dup n:num) [n, n])
(def (twice l:[num]) (list.concat l l))
(def (head l:[num]) (else 0 (list.index 0 l)))
(def (okp n:num) (ok n))
(def (bad n:num) (err "not positive"))
(def (pos n:num) (if (id > 0) okp bad n))
(def (ap f:num->[num]) (f 2))
(def (two) 2)
(def (inc2 n) n + 1)
l = [1, 2]
```

**No junction definitions** (principle 3, after `(import @qualified std.flow)` and with only the two definitions `inc` and `add`): the pipeline just evaluates step by step, and a step with a result that reads the value before it is an error. This block is shown, not run: the examples of this page run with the junctions above.

```text
5 |> (inc 1) |> (inc 2)    # 3, two warnings: (inc 1) and (inc 2) do not read the previous step's output
(inc (inc 5))            # 7
5 |> inc                  # error: inc takes n:num; the value before it, a num, fits, but no @junction here hands it on: ...
```

**A name is a call** (section 0): `f` and `(f)` are the same call.

```tenon
5 |> inc |> inc            # 7: apply twice
5 |> (inc)                # 6
5 |> (add 2)              # 7: missing 1 parameter
```

**Choosing a junction** (section 3.2): the most specific one; an error when they cannot be told apart.

```tenon
l |> inc                  # [2, 3]: apply needs inc to receive [num], which does not fit; only map
l |> dup                  # [1, 1, 2, 2]: both map and each fit, each is more specific
l |> id                   # error: id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]
```

**No conversion first, convert only when the types do not fit** (sections 3.2 and 3.3):

```tenon
l |> twice                # [1, 2, 1, 2]: apply fits as it is, map plus one is not considered
3 |> twice                # [3, 3]: does not fit as it is, the 3 handed over by apply becomes [3] through one
```

**Missing several parameters needs one tuple** (section 3.1):

```tenon
(3, 4) |> add             # 7: missing 2 parameters, the tuple fills them in order
(3, 4) |> pair            # 34
3 |> pair                 # error: pair takes (a:num, b:num); here it gets a num: ...
```

**Steps that do not read the value pass it on** (section 2): assignment and `print` run as usual, and the next step still gets the value they received.

```tenon
5 |> x = inc |> (print x) |> inc     # writes 6, gives 6: x = inc reads 5, and after print the value passed on is still 5
```

**Reading calls read the value the junction hands over, each converting on its own** (sections 1 and 3.4):

```tenon
3 |> (add (inc))          # 7: add receives 3, and the inc in its argument reads the same 3
3 |> (add (head))         # 6: head needs [num], and turns 3 into [3] through one on its own
l |> (add (inc))          # [3, 5]: map hands over each element x, computing (add (inc x) x)
```

**An expression is one step** (section 3.4): every reading call receives the value the junction hands over, as it is or through one `@convert`.

```tenon
3 |> inc * 2              # 8
3 |> (inc) + (head)       # 7: inc receives 3, head receives [3] through one
(3, 4) |> (pair) + (inc)  # 39: pair receives (3, 4), inc receives 4 through second; without second it is an error
```

**A call with all arguments written is not a junction site** (section 1): the calls with missing parameters in its arguments are each a junction site.

```tenon
3 |> (add inc 10)         # 14: inc receives 3 through apply
l |> (add inc 10)         # error: add takes k:num; inc gives [num], not a num: write (inc X), X one num of [num]
```

**Each position of a tuple is evaluated on its own** (section 7): each call with missing parameters is a junction site and chooses its junction on its own; value positions do not read the previous step's output.

```tenon
5 |> (1, inc, (add 10), inc * 2)    # (1, 6, 15, 12)
l |> (1, inc)                       # (1, [2, 3]): the inc position chooses map on its own
```

**Junction function bodies are written by libraries** (section 3.6): a Result error is passed on, and later steps are not called.

```tenon
5 |> pos |> inc            # (ok 6): pos gives a Result and goes through then (more specific), inc goes through lift
5 |> pos |> pos            # (ok 5)
0 |> pos |> inc            # (err not positive)
5 |> pos |> (id * 3)       # (ok 15): the expression as a whole goes through lift
```

**Function-type positions** (section 4): a bare name is given as it is, a written step can have its result converted, and a constant is a step that gives its value.

```tenon
(ap inc)                 # error: ap takes f:num->[num]; inc is num->num
(ap (inc |> id))          # [3]: the result goes through one
(ap two)                 # [2]
```

**Parameters with no written type wait for other constraints** (section 3.5): the `n` of `inc2` is decided as `num` by `+`, and then the junction is chosen.

```tenon
l |> inc2                 # [2, 3]
```

**`X?` given where `X` is needed** (section 3.3): the hint follows the `@default` on the type definition.

```tenon
(inc (list.index 0 l))   # error: inc takes n:num; (index 0 l) gives num?, not a num: write (else D (index 0 l))
```

**The top level** (section 6): the items are the same as the steps of a pipeline.

```tenon
5
inc
x = (add 10)
x                        # 16: inc reads 5 and gets 6, (add 10) reads 6
```
