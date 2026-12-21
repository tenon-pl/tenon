# Variables and scope

See also: [Values, types and pipelines](pipeline.md#pipeline) section 6 for what an assignment means in a pipeline; [Function definitions](functions.md) for parameters and function values; [Evaluation](evaluation.md).

- Variables are global variables or local variables.
- A global variable is defined by a top-level `NAME = VALUE` (section 7) and is looked up dynamically along the call chain.
- A local variable is looked up lexically, with one set per run; it is either a value variable or a function variable.
- The type of any variable may be written after its name: `n:num = 3` (section 8).
- The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2 and the lines after it:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
(def (add k:num n:num) n + k)
l = [1, 2]                                      # [1, 2]
keep = 2
s = "y"
```

<a id="global-scope"></a>
## 1. Scope of global variables: one rule

Global variables follow one scope rule:

> `NAME = VALUE` binds the variable `NAME` in the **current scope**; another assignment in the same scope overwrites this binding. Reading `NAME` first looks in the current scope; if it is not there, it looks up along the **call chain**, up to the top level of the program. When a scope ends, its bindings go away with it.

- The rule is about **global variables**: variables defined by a `NAME = VALUE` at the top level of a source file (section 7). Assigning to any other name makes a **local variable** (section 5), which takes no part in this lookup.
- There are two kinds of **scope**: a sequence (`a |> b |> ...`, including a group `( ... )`), and one run of each pipeline (a call to a `def` without `@inline`, [Function definitions](functions.md#inline) section 4).
- "Up" follows the call chain (dynamic scope): after `(def (get) keep)`, `get` in `(keep = 5 |> get)` reads 5, unless it assigns again in an inner scope itself.
- An assignment is a step with no value and passes on the value it receives unchanged ([Evaluation](evaluation.md#passing) section 2), so it can be written anywhere in a sequence.
- **The innermost binding wins**, and an inner binding does not change the outer value.

<details>
<summary>Examples</summary>

```tenon
(def (get) keep)
(print (keep = 5 |> get) get)                    # writes 5 2: the binding ends with the grouped sequence
(def (set_and_get) keep = 9 |> get)
(print set_and_get get)                          # writes 9 2: get reads its caller's binding, which ends when the call returns
(print (keep = 5 |> (keep = 6 |> get) |> get))   # writes 5: the inner binding does not change the outer one
(print (3 |> (if 1 (keep = 1) id) |> get))       # writes 1: if is not a scope
(print (3 |> (if 1 (keep = 1 |> id) id) |> get)) # writes 2: the grouped sequence is
(print (opt.some 1 |> (case (some v) (keep = v) none (keep = 0)) |> get)) # writes 1: nor is a branch of case
```

</details>

<details>
<summary>Details</summary>

**Which variables**

- Global variables include those a library defines. The host's Rust code can also read some of them.
- A global variable holds a value of any type except a function value (a tuple, list or sum it holds may hold function values); its type is the type of the right side that defines it.
- A local variable can hold a value of any type or a function value, is looked up lexically, and has one set per run.
- A top-level `NAME = VALUE` is the **definition** of a variable: a binding in the outermost scope of the program. A later source text that defines the same name replaces the earlier one (section 7). It is undone when the program ends.

**Scopes**

- A library's builtin functions can also open a scope.
- Other forms (`if`, `union`, ...) are not scopes: the binding in `(if C (keep = 1) id)` lands in the sequence that holds the `if`, and the binding in `(if C (keep = 1 |> p) id)` is only in that grouped sequence.
- The body of an `@inline` function joins the sequence at the call site and is not a scope; the local variables it binds are renamed at each call site ([Function definitions](functions.md#inline) section 4).

**Assignments**

- The right side is evaluated when this step runs; calls in it that do not write the last parameter take the previous step's output at that time.
- A budget that inner and outer code draw down together is not such a variable; a library builds it with a value of its own foreign type.

</details>

<a id="global-values"></a>
## 2. Values of global variables: numbers, truth values and limits

A global variable holds a value of the type of the right side that defines it; numbers also serve as truth values and limits.

- The value is of the type of the defining right side: a number (`num`, an integer from -2^63 to 2^63 - 1, or another number type such as `f64`), text, a list, `X?`, a tuple, a sum type, or a library's foreign type.
- A variable must be defined before it is read: reading a name not yet defined is an unknown name. Assigning to it in a pipeline makes a new local variable (section 5).
- Global variables have no default value: before the definition and outside a run they hold no value (a host reads none, [How a host registers](host.md#globals) section 8).
- Truth values are numbers: a switch is written 1 (on) or 0 (off), and any non-zero value counts as on.
- `num` has no infinity; its arithmetic wraps modulo 2^64 ([Expressions](expressions.md#arithmetic) section 2; `inf` belongs to `f64`).

<details>
<summary>Details</summary>

**Values**

- No variable can be read without a definition: a library's switches and time limits are also ordinary variables it defines.

**Limits**

- For a limit, a count or a time limit to mean no limit, the library defines its own name for the largest number `9223372036854775807` (`unlimited` in the simplification library and the toy host), and the code that reads it treats this value as no limit.
- The language sets no limit on variables, and an assignment itself checks nothing. A library that wants a limit writes its own check (a series of `(assert (NAME <= CAP) "NAME is at most CAP")`) that runs when it starts; when the program gives a larger value, this run ends with the `assert` message.

**Errors**

- `unknown name keep` (`(print keep)` in a program that does not define `keep`)

</details>

<a id="time"></a>
## 3. Time

The language has no clock and no time limit: the core does not check the time between steps and does not skip steps.

- A clock is a function of a host's library: the toy host's `clock` (module `toy`) gives the milliseconds since the process first read the clock.
- Its value is compared and computed like any other number, so a deadline can be kept in an ordinary global variable (`deadline = clock + 2000`, or the toy's `time_limit`) and checked by the library's own functions ([How a host registers](host.md#globals) section 8).

<a id="switches"></a>
## 4. Switches

A switch is an ordinary global variable that holds a number; turning a step off means assigning 0 to its switch.

- It is defined, assigned and read like any other variable.
- It is apart from function names: one name is never both a function and a variable.
- It is read by a pipeline (`(if use_double double id)`) or passed to a function as an argument.
- By section 1, an assignment lasts until the end of the scope it is in:

```tenon
use_double = 1
(def (double n:num) n * 2)
(def (gate n:num) n |> use_double = use_double && n > 1 |> (if use_double double id))
(print (l |> (if use_double double id)) (l |> (use_double = 0 |> (if use_double double id))))   # writes [2, 4] [1, 2]: the second is off only in the grouped sequence
l |> gate                                    # [1, 4]: turned off by the value received; one already off stays off
```

<a id="locals"></a>
## 5. Local variables: value variables and function variables

Assigning to a name that is not a global variable makes a new **local variable** in this run, of one of two kinds, decided by whether the left side writes a function type (section 8), not by the name or the right side.

- A **value variable** holds the value the right side gives; its type is the one written for it (section 8) or else the type of the right side at check time, by the same rule for every type. After the list `l`:

  | Assignment | Type |
  |---|---|
  | `n = (index 0)` | `num?` |
  | `n = ((else 0 (index 0)) * 2)` | `num` |
  | `ns = (l \|> inc)` | `[num]` |
  | `s2 = ((index 0) \|> show)` | `text` |
  | `u = (f 3)` (`f` gives a tuple) | a tuple |

- A **function variable** holds a function value and must write its type, a function type: `f:num->num = inc`, `(h:num->num, k) = fs`, the `case` branch `(some f:num->num)`; a part of the type can be left to the check with `_`, as in `f:_->_` ([Lexical structure and syntax](syntax.md#inferred-parts) section 4) ([Function definitions](functions.md#function-values) section 8, [Tuples](tuples.md#binding) section 3, [Sum types, case and type definitions](sums.md#case) section 4).
- **A variable has only one type**, fixed before the run. A value assigned to a variable that has a type already goes to that type as a written argument goes to its parameter: as it is, or through one `@convert` ([Evaluation](evaluation.md#convert) section 3.3). This is one rule for global and local variables, their type written or not.
- A value variable written alone as a name is its value, wherever it is written; it does not read the previous step's output. The right side is evaluated once when its step runs.
- Local variables are looked up **lexically**: each run (the top-level program, a call to a `def`, ...) has its own set. A called `def` cannot see the local variables at the call site.
- A local variable **must** be bound before it is read, checked before the run. A binding written in an argument of a call (such as a branch of `if`) counts only in the later steps of that argument.

```tenon
l |> n = (else 0 (index 0)) |> inc |> (filter (id > n))   # [2, 3]: kept only when the result of inc is larger than the original first element
l |> t = (union id) |> inc |> t = (union t id) |> t       # [1, 2, 2, 3]: t is the elements before and after inc
l |> ns = (l |> inc) |> (print ns) |> ns |> (index 0)       # writes [2, 3], gives 2; ns is [num]
```

<details>
<summary>Examples</summary>

```tenon
l |> (if (any (id > 1)) (n = (filter (id > 1))) id) |> n               # error: the program reads variable n where it may be unbound: ...
l |> n = empty |> (if (any (id > 1)) (n = (filter (id > 1))) id) |> n  # [2]: n is bound before the if
```

</details>

<details>
<summary>Details</summary>

**Two kinds**

- A function value on the right side with no function type on the left is an error; so is a right side whose type the check finds to be a function.
  - The rule looks at the type the check gives the right side where the variable is written. In a polymorphic `def` that type may be a type variable, which is no function type, so the variable needs no written type, also where an instance of the `def` makes that variable a function type and the variable holds a function value: `(def (hold r) t = r |> t)` is `(hold r:a) a`, and `g:num->num->num = (hold add)` runs. With `r:num->num->num` written, `t` must be written `t:num->num->num`.

**One type per variable**

- `t = empty |> ... |> t = (union id)` is fine: `[a]` and `[num]` are the same type.
- With `(def @convert (some x) (opt.some x))`, `y = (some 1) |> y = 2` converts 2, as `y:num? = none |> y = 2` does; `y = 2 |> y = (some 1)` is an error, since the first binding makes `y` a `num`.
- The type of a variable is that of its **first binding** in the text, a binding inside the right side of another being before it. A later value goes to the variable as an argument goes to a parameter of that type: as it is, or through one `@convert`.
- Where the first binding does not tell the type (a parameter with no type written, `empty`), the uses do, also ones after a later binding: `(def (f r) t = r |> t = 3 |> (takes_opt t))` is `(f r:num?)` for a `takes_opt` of one `num?`, and 3 is converted. Where no use does either, the values bound later are to be of one type, which it is: `(def (f r) t = r |> t = 3 |> t)` is `(f r:num) num`, and with `t = (some 4)` added after `t = 3` it is an error.
  - So it is where what the right side of the first binding gives waits on a choice of the check, such as which junction hands a value on ([Evaluation](evaluation.md#pending-types) section 3.5). A use where the variable goes as it is, at a place declared a type variable (an operand of `+` or `>`), tells the type before the choice is made, and the right side is to give that type; where it gives another, the error is at the binding. With `l:[num]`, `ns = (l |> inc) |> ns + 1` in a `def` is an error: `ns` holds `num`, and `(l |> inc)` gives `[num]`. A use that may convert, such as the argument of `(inc ns)`, waits as the choice does, so there the right side tells the type and the error is at the use.
  - A global variable has the type of its right side in its own item (section 1); the uses in later items do not take part.
- A value whose own type only its uses tell (a parameter with no type written) takes the variable's type; where its uses need two types, its type is to be written, as for two arguments.
- A tuple written out where the variable takes one has each position converted on its own, as for a parameter: where `y` holds `num?`, `(y, k) = (2, 1)` converts 2, and so does `t = (2, 1)` where `t` holds `(num?, num)`. Any other tuple is one value, whose positions are not converted ([Tuples](tuples.md#syntax) section 1).
- The conversions in an `@inline` body are chosen once, at the definition.
- Value variables and function variables cannot be swapped.
- A function variable bound again has the type it had: after `h:num->num = inc`, `h:_->_ = (id + 1)` is the same type and `h:text->num = ...` an error.
- **Names**: an assignment or a tuple binding binds no local variable with the name of a function, a `def` or a tag of its own module, or of a parameter. It may have the name of a function or tag of an opened module, which it hides where it is visible ([Names and modules](modules.md#lookup) section 4). An assignment to the name of a global variable, also one of an opened module, assigns that variable; a tuple binding of such a name is an error (`limit is a global variable; (limit, n) = ... binds local variables`).
- A parameter, or a name a branch of `case` binds, may have any of these names and hides it, in its own module as in an opened one. Where it is visible, an assignment or a tuple binding of the name is to it, not to the global variable: an error for a parameter (`parameter n cannot be assigned`), and a new value for the name of a branch. The global variable is assigned by its full name. After `n = 5`, or before it:
  ```text
  (def (f n:num) n + program.n)                        # (f 1) is 6
  (def (g o) (case (some n) (n = n + 1 |> n) none n o))   # (g (some 1)) is 2, (g none) is 5; the global n stays 5
  (def (h n:num) (program.n = n) |> program.n)         # assigns the global n in its run
  ```
- No variable is named by a word of the language: `_ = 3` is an error, and `(a, _) = t` binds only `a` ([Lexical structure and syntax](syntax.md#call-or-group) section 6).

**Reading a value variable**

- In a step position it gives its value: the pipeline starts from it, and `... |> ns` drops the previous step's value ([Evaluation](evaluation.md#passing) section 2).
- In an expression and in the position of any value parameter (`(index I R)`, `(inc N)`) it is also this value; a type that does not fit there is a type error.
- A value variable cannot be called with arguments (a name bound by a `case` branch with no function type is also a value variable); the same goes for global variables.
- `n = (else 0 (index 0)) |> inc |> (filter (id > n))` compares with the first element before `inc`.

**Runs and lookup**

- The steps on the right side are steps of this run and read and write this run's local variables.
- The right side is always a scope, even when it is one step: the assignment in `t = (keep = 0)` lasts only to the end of the right side and does not affect later steps (so it does nothing and gives a warning).
- The set of local variables of a run is not limited by the scopes of sequences.
  - A local variable is that name's variable from where its binding is written to the end of the run, wherever the binding is written: a step, a sequence, an argument of a call, a branch of `if` or `case`. Only the names of a `case` pattern belong to their branch ([Sum types, case and type definitions](sums.md#case) section 4). Whether it can be read at a place is decided by the check below (**Bound before read**).
  - A function parameter reads and writes those of the run that wrote it.
  - An `@inline` call is in the run at the call site, and the local variables its body binds belong to each expansion; they cannot be read after the call ([Function definitions](functions.md#calls-closures) sections 3 and 4).
- Global variables are looked up dynamically along the call chain (section 1); local variables take no part in this lookup.
- A function variable's value holds copies of the local variables it reads, so inside it there can be no assignment to the local variables of the run it is in. An assignment to a copy in a function value's body is seen only in that one call, and each call starts from the values copied when the value was made ([Function definitions](functions.md#function-values) section 8).

**Bound before read**

- The check is done by structure, like Java's definite assignment.
- A binding in one step of a sequence counts for the steps after it, including when that step is a grouped sequence or the right side of an assignment.
- The rule for arguments is the same for every argument of every call, looking only at the signature, not at which function it is: a function parameter may not run, or may run several times; the argument of a value parameter is evaluated once at the call, but the call itself may not happen (when the previous step gives `none`).
- The body of an `@inline` function is counted at its definition; what it assigns to a global variable counts as read at the calls.
- A value that exists only in some branch must first get a value: `n = empty |> ... (if c (... |> n = id) ...) ... |> n` (the type of `n` is the type both bindings share).
- So `l |> (if (any 1) (t = (union id)) id) |> t`, `l |> (union (d = (union id)) d)`, and reading a binding from the previous round in a loop body are all errors.
- `R = p` computes the right side first, so `t = (filter (same (index 0 t)))` and `t = t` are errors; `t = u` reads `u`.
- A name that is bound nowhere in this item and is no other name is unknown wherever it is written ([Function definitions](functions.md#calls-closures) section 3).
- The body of each `def` is checked on its own (it has its own local variables, and parameters count as bound). An `@inline` one too. A function parameter reads and writes the local variables at the call site and is checked there.
- In a program that passes the check, every local variable read at run time is bound.

**Errors**

- `inc is num->num, a function value: a variable holds one where a function type is written for it, as in f:num->num = ...` (`f = inc |> 1`, a function value with no function type on the left)
- `n holds num?, so it cannot be bound to [num]: (union id) gives [num]` (`l |> n = (index 0) |> inc |> n = (union id) |> n`)
- `y holds num, so it cannot be bound to num?: (some 1) gives num?: write (else D (some 1))` (`y = 2 |> y = (some 1)`)
- `t is bound to num and to num?: write t:TYPE where it is bound first` (`(def (f r) t = r |> t = 3 |> t = (some 4) |> t)`)
- `f is a function variable, so it cannot hold the value 3 gives`
- `h holds num->num, so it cannot be bound to text->num` (`h:num->num = inc |> h:text->num = 3`)
- `ns holds num, so it cannot be bound to [num]: (l |> inc) gives [num]: write (inc X), X one num of [num]` (`(def (f l:[num]) ns = (l |> inc) |> ns + 1)`); `inc takes n:num; ns is [num], not a num` (`(def (f l:[num]) ns = (l |> inc) |> (inc ns))`)
- `ns + 1 has operands of two types: [num] and num` (`ns = (l |> inc)` and then `n = (ns + 1)` at the top level, `ns` a global variable)
- `w is a value variable, which takes no arguments: write w alone; a variable holds a function where a function type is written for it (w:A->B)` (`3 |> w = id |> (w 3)`)
- `keep is a global variable, which holds a value and takes no arguments: write keep alone` (`(keep 3)`)
- `R where it may be unbound: bind it (R = ...) before the read, not in an argument of a call` ([Checks and warnings](errors.md)); for example `reads variable t where it may be unbound: bind it (t = ...) before the read, not in an argument of a call`, with `the program` in front at the top level
- `unknown name foo`

</details>

<a id="assignment-rhs"></a>
## 6. The right side of an assignment

The right side of an assignment is read once, in a way decided by whether the left side is a global or a local variable, not by the type the variable holds.

- **The left side is a global variable**: the right side is one item, the argument of a value parameter of that variable's type ([Function definitions](functions.md#value-params) section 2.1), read up to `|>`, `)` or the end of the item: `keep = (else 0 (index 0)) * 2 |> inc` is `(keep = ...) |> inc`. The value given must be of the variable's type.
- **The left side is a local variable**: the right side is **one step**, the same as a step written after `... |>`, read up to `|>` or `)`: `t = inc |> (union id)` is `(t = inc) |> (union id)`.
- A pipeline with `|>` needs parentheses: `ns = (l |> inc)`.
- A local variable bound for the first time with no type written has the type of the value this step gives; else the value goes to the type it has (section 5). A function written alone takes a list element by element through a junction ([Evaluation](evaluation.md#junctions) section 3): `ns = inc` on a list is `[num]`.

<details>
<summary>Details</summary>

**The left side is a global variable**

- This is the same for all global variables (they hold no function values, section 1).
- It can be an operator expression, a pipeline in parentheses (`keep = (inc |> (else 0 (index 0)))`), a call, a variable or a literal.
- A parameter with no type written alone there is a value parameter whose type is this variable's type: `(def (put u) s = u)` is `(put u:text)` when `s` holds `text`.
- When the value does not fit, it passes through at most one `@convert` ([Evaluation](evaluation.md#convert) section 3.3); otherwise it is an error that names both sides.

**The left side is a local variable**

- Operator expressions, literals, tuples and a single name are all such a step: `n = (index 0)`, `m = inc + 1`, `s2 = ((index 0) |> show)`, `t = u` (binds the value of `u` to `t`).
- A single name on the right side that is not a variable, function or definition is a local variable (the read/write check decides whether it has been bound).

**A parameter alone on the right side**

- A single parameter without annotation on the right side is a value parameter, not a step as after `... |>`; its type comes from the left side: `r` in `keep = r` has `keep`'s type `num`, and in `t = r` the type of `t`, the one written or from its uses: `(def (hold r) t = r |> t)` is `(hold r:a) a` ([Function definitions](functions.md#params) section 2).

**Mistakes**

- When the right side looks like an expression but cannot be read, the right side's error is reported (`t = u + 1`, where `u` is no name).
- A misspelled global variable in a pipeline of a `def` body or of a top-level statement (`1 |> kep = 3`) becomes a new local variable, pointed out by warnings. A top-level `kep = 3` is a newly defined variable.

**Errors**

- `keep holds num, so it cannot be bound to [num]: (l |> inc) gives [num]` (`keep = (l |> inc)`)
- `keep holds num, so it cannot be bound to num?: o is num?: write (else D o)` (`keep = o`, where `o` is `num?`)
- `s holds text, so it cannot be bound to num: 8 gives num` (`s = 8`)
- `unknown name u` (`t = u + 1`)
- warnings: `variable kep is bound and never read`, `variable kep is a new local variable; did you mean keep?` (in a `def` body, there prefixed with its name, and in a top-level pipeline); `kep is defined and never read; did you mean keep?` (a top-level `kep = 3`)

</details>

<a id="top-level-definitions"></a>
## 7. Top-level definitions of global variables

A top-level `NAME = VALUE` always **defines** the global variable `NAME`, of the type written (`NAME:TYPE = VALUE`, section 8) or else of the right side. One source text defines a name once; a definition of the same name in a later source text replaces it in its place.

- With no type written it is the type the check gives the right side, and the definition must fix it: `n = 3` is `num`, `s = "y"` is `text`; `e = empty` is an error, `e:[num] = empty` is not.
- A function value on the right side is an error. To hold a function value, write its function type: `f:num->num = inc` is a top-level function variable.
- A second definition of the name in the same source text is an error ([Programs](program.md#define-once) section 1.1).
- When a later source text defines the name again (the program, a variable of a module it imports), the later definition replaces the earlier one **in the earlier one's place** (as a later `def` replaces an earlier one), so every place that reads the name, before or after, reads the last definition. It must give a value of the same type.
- The right side is evaluated where it runs, so a definition cannot read the name it defines, nor a variable whose definition runs after it.
- The variable is a global variable (section 1): a `def` can read it, and a pipeline can assign to it.

A program that imports `m.tn`, which has `n = 2` and then `(print n)`, replaces `n`; `m` writes 3:

```text
(import m)
m.n = 3        # runs in the place of n = 2, before m's print
```

In a session each item is a source text of its own and has run when the next is read; the lines between `:{` and `:}` are one text ([Interactive sessions](repl.md)):

```tenon
n = 2
(print n)      # writes 2
n = 3
(print n)      # writes 3
```

<details>
<summary>Details</summary>

**Defining and replacing**

- Without a module, `NAME` is the name in this module, even when an open module has a variable of the same name. To replace a variable of another module, write the full name (`m.keep = 3`, [Names and modules](modules.md#define-in-module) section 5).
- A replacing definition runs where the earlier definition was.
- A top-level function variable (`f:num->num = inc`) must be replaced by a function value of the same type.

**Type**

- More types the check gives:

  | Definition | Type |
  |---|---|
  | `n = 3` | `num` |
  | `n = (index 0 l)` | `num?` (for the first element write `n = (else 0 (index 0 l))`) |
  | `t = (1 \|> (union id))` | `[num]` |
  | `ns = (l \|> inc)` | `[num]` (the last step is a function that takes `num`, called on each element by the junction rules) |
  | `s = "y"` | `text` |

- The right side is read like the argument of a value parameter, of the type written, else of the type it has itself.
- When the name is not yet defined, `NAME = A |> B` is a statement: `(NAME = A) |> B`, where `NAME` is a top-level local variable. When a definition already exists, in this source text or an earlier one, it is an error.

**Order**

- A top-level step (a definition or a statement) cannot read a variable whose definition runs after it: where a module `m` has `a = 1` and then `b = 2`, `m.a = b * 2` runs in the place of `a = 1`, before `b` is defined.
- This is checked at check time, over the variables the step reads directly and those read by the bodies of the functions it calls (by their last definitions), minus those the step binds itself.
- A definition of a new name is placed at the end and can read all earlier definitions.
- A misspelled name (`kep = 3`) defines a new variable of this module, pointed out by a warning ([Checks and warnings](errors.md)).
- A `NAME = VALUE` in a pipeline binds `NAME` only in the rest of the sequence it is in (section 1).

**Errors**

- `k is already defined at prog.tn:1:1: a source text defines a name once`
- `NAME holds A, so it cannot be bound to B: ...` (a replacing definition of another type); for example, after an earlier source text with `s = "y"`, `s = 3: s holds text, so it cannot be bound to num: 3 gives num`
- `NAME is defined before as A; a later definition replaces it only with the same kind of value, not B` (replacing a top-level function variable)
- `e = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write e:TYPE = ...`
- `f = inc: inc gives num->num, a function value: a variable holds one where a function type is written for it, as in f:num->num = ...`
- `unexpected |> after the pipeline` (`NAME = A |> B` when an earlier source text defines `NAME`)
- `n = n * 2 reads n, the name it defines` (`m.n = n * 2`, where the module `m` has `n = 2`)
- `a = b * 2 reads b before it is defined`
- warning: `kep is defined and never read; did you mean keep?`

</details>

<a id="typed-names"></a>
## 8. Writing the type of a name

Wherever a program binds a name, its type may be written after it, as after a parameter: `NAME:TYPE`. A type written is checked against the value; one not written is inferred.

- The places are the left side of every assignment, to a global or a local variable (`n:num = 3`), the names of `(a:num, b) = t` ([Tuples](tuples.md#binding) section 3) and those a branch of `case` binds (`(some v:num)`, [Sum types, case and type definitions](sums.md#case) section 4), in a file, a module and a session alike.
- The type is any type a parameter of a `def` takes ([Lexical structure and syntax](syntax.md#types) section 4): a function type makes a function variable (section 5), any other a variable that holds a value. `_` stands for a part the check infers; `x:_ = 3` is `x = 3`.
- **The value goes to the type written as an argument goes to a parameter of that type** ([Function definitions](functions.md#params) section 2): as it is, or through one `@convert`. A tuple written out is read by it position by position, so a function may be written at a position of function type.
- So a type written settles what the value leaves open: `xs:[num] = empty`, `o:num? = none`. It gives no literal another type: a literal has the type its own spelling gives, so `3` is a `num` wherever it is written, also as an argument, and `x:u8` takes `3u8`; the error says the suffix to write.
- A variable has one type: a type written where it is bound again, or where a global variable is assigned, must be the type it has.

```tenon
xs:[num] = empty                              # [num]; xs = empty is an error
o:num? = none                                 # num?
(def (first_two r) (a:num, b:[_]) = r |> b)   # (first_two r:(num, [a])) [a]
(def (or0 m) (case (some v:num) v none 0 m))  # (or0 m:num?) num
h:_->_ = inc                                  # num->num, a function variable
n:num = 1 |> (print n)                        # writes 1: a statement, as n = 1 |> ... with a new name is
```

<details>
<summary>Details</summary>

- At the top level `NAME:TYPE = VALUE` defines a global variable as `NAME = VALUE` does (section 7): once in a source text, in the place of an earlier text's definition, with the full name for a variable of another module (`m.keep:num = 3`), and as a statement where the name is new and the item goes on with `|>`. With a function type it is a statement that binds a top-level function variable.
- **How a name is read depends only on what is written** ([Lexical structure and syntax](syntax.md#inferred-parts) section 4). A variable written `x:_` holds a value: where its type comes out as a function type it is the error of a variable with no type (section 5), and in a polymorphic `def` an instance may make it one.
- A name taken from a tuple, by `(a, b) = t` or a branch of `case`, has the type of its position: nothing is converted there, also where the name is bound before (section 5). The value a branch `(TAG NAME:TYPE)` binds is converted as an argument is.
- The right side is read as without a type (section 6), except that the type written reads the positions of a tuple written out and gives a parameter alone on the right side its type.
- A printed program and `:show` write the type as it was written; `:t`, `:i`, signatures and errors write the type inferred.

**Errors**

- `x:foo = 3: unknown type foo; known: ...`, `a:foo in (a:foo, b) = ...: unknown type foo; known: ...`, `v:foo in (some v:foo): unknown type foo; known: ...`
- `x holds num, so it cannot be bound to text: "a" gives text` (`x:num = "a"`); `x holds u8, so it cannot be bound to num: 3 gives num; write 3u8` (`x:u8 = 3`)
- `x holds num, so it cannot be bound to text` (`x:num = 3 |> x:text = "a"`, also where `x` is a global variable)
- `a holds num, so it cannot be bound to text: "a" gives text` (`(a:num, b) = ("a", 1)`)
- `v holds num; the value it is bound to is text` (`(some v:num)` on a `text?`)
- `x holds num, so it cannot be bound to num->num: inc is num->num` (`x:num = inc`); `inc gives num->num, a function value: a variable holds one where a function type is written for it, as in x:num->num = ...` (`x:_ = inc`)
- `xs:[_] = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write xs:TYPE = ...`
- `expected = after x:num, found the end` (`x:num` alone: a type is written where a name is bound)
- `_:num in (a, _:num) = ...: _ binds nothing, so no type is written for it`

</details>
