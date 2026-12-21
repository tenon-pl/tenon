# Sum types, case and type definitions

See also: [Values, types and pipelines](pipeline.md#opt) section 3 for `X?`; [Traits and impls](traits.md#derive) section 8 for `@derive`; [Evaluation](evaluation.md#junctions) section 3 for junctions.

- A value of a **sum type** is one of several options: each option has a **tag** and may carry a value.
- `case` takes a value apart by patterns: its tag, what that carries, and the positions of tuples.
- A **type definition** `(type NAME <...>)` defines a sum type: its tags, their constructors, and the name the type is written and printed by. Each type definition is a type of its own; recursive types are written through it.
- The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2 and two functions:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
(def (add k:num n:num) n + k)
```

```tenon
(type (list a) <nil | cons: (a, (list a))>)
(type result <ok: num | err: text>)

(def (unwrap d x) x |> (case (some v) v none d))            # (unwrap d:a x:a?) a
(def (sum l) l |> (case nil 0 (cons (h, t)) h + (sum t)))   # (sum l:(list num)) num

(sum (cons (1, (cons (2, nil)))))                          # 3
(some 3) |> (unwrap 0)                                      # 3
3 |> some |> (case some inc none 0)                          # 4
```

**`X?` is a sum type**

- `X?` is how the type definition `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)` of module `std.opt` is written (its notation `@written "_?"`, [Lexical structure and syntax](syntax.md#types) section 4). Every program opens `opt`, so the `some` and `none` above are its tags.
- `(opt num)` and `num?` are the same type: `case` takes apart the value `(list.index 0 l)` gives, and `(some 3)` can be given where a `num?` is needed.
- Another type definition with the same tags (`(type (maybe a) <none | some: a>)`) is another type: its values do not go where an `X?` is needed nor the other way round, and it has none of the impls, junctions and the `else` of `X?`. Its tags `some` and `none` are the program's own, so after it `some` and `none` without a module are the program's: write `opt.some`, `opt.none` for std's (section 3).
- The examples of this doc run in `tests/lang/eval-sum.tn`, `infer-sum.tn`, `parse-sum.tn`, `nested-patterns.tn` and `eval-opt.tn`.

<a id="sum-types"></a>
## 1. Defining and comparing sum types

A sum type is written `<TAG | TAG: TYPE | ...>` only as the right side of a type definition, and two sum types are the same type when they come from the same type definition with the same arguments.

- `(type color <red | green>)` defines the type `color` and its tags `red` and `green`; everywhere else the type is written by its name: the types of parameters and variables, the parameters and results of `extern`, the tags of other type definitions.
- `TAG` is a name (without `.`, not `_`). `: TYPE` is the type of the value this option carries, any type, a function type or a type that holds one too; an option that carries no value writes only the tag.
- To carry several values, write a tuple: `cons: (a, (list a))`. Its positions may have names, **fields**: `acc: (name: text, balance: num)` (section 8).
- A sum has at least one tag, and no tag repeats within it. The order of tags does not matter.
- A tag belongs to the type definition that declares it. Two type definitions are two types, also when their tags are written alike, in one module or in two: a value of one does not go where the other is needed, and `case` on one takes no tag of the other.
- `(list num)` and `(list text)` are two types; a type definition's arguments are compared like a foreign type's, also a parameter that no tag carries.

<details>
<summary>Details</summary>

**Writing**

- The type after `:` is read up to the next `|` or `>`. `->` binds tighter than `|`, so the `f` of `<f: num->num | off>` carries a function.
- A tag carries a sum of another type definition by its name: `(type yz <y | z>)`, `(type nest <x: yz | w>)`; and `X?` of one: `<a: yz?>`.
- `<...>` written anywhere else, inside a type definition's sum too (`<x: <y | z>>`), or with a notation after it (`(type t <a | b>?)`), is an error.
- In a type position a run of symbols is split as the type needs it ([Lexical structure and syntax](syntax.md#lexical) section 1): `<a: num?>` reads the `?` of `num?` and then the `>` that ends the sum.

**Printing**

- A sum type is written by its type definition: `(list num)`, `(list text?)`, `result`. A type definition with a notation is written by it: `num?`, `(num->num)?`.
- The name is written in the shortest form that reads back: with its module where its module is not visible or another visible module has a type definition of that name (`signal.signal`) ([Names and modules](modules.md#printing-names) section 6). So two types of one name in two modules print apart: `(maybe num)` and `(opt2.maybe num)`.

**Errors**

- `type <ok: num | err: text> of parameter x: a sum type is defined by (type NAME <ok: num | err: text>) and written by its name` (`(def (f x:<ok: num | err: text>) ...)`); inside a type definition, `a sum type is defined by (type NAME <y | z>) and written by its name`
- `a sum has one or more tags: <>`
- `tag a appears twice in <a | a>`
- `f takes x:color; here it gets signal: (f x:color) num`; `get takes x:(maybe num); here it gets (opt2.maybe num): ...`

</details>

<a id="type-definitions"></a>
## 2. Type definitions: @derive, @written, @rust, recursive types

A type definition defines a sum type; attributes on it derive impls, give its notation, mark it as Rust's `Option` or `Result` or give a hint function, and its right side may refer to itself.

```text
(type NAME <...>)                 # without parameters
(type (NAME a b ...) <...>)       # with parameters: distinct names without a module, of any spelling
(type @derive eq @derive show (NAME a ...) <...>)   # with generated eq and show impls
(type @written "_?" (NAME a) <...>)                # its notation, in a registered source (std's opt)
(type @rust Option (NAME a) <TAG | TAG: a>)        # its values are Rust's Option, in a registered source
(type @rust Result (NAME a e) <TAG: a | TAG: e>)   # its values are Rust's Result, in a registered source
(type @default F (NAME a) <...>)                   # where the carried value is needed and it is given, suggest writing (F D X), section 7
```

- The right side is a sum `<...>`, written in place: not another type, nor the name of another type definition (`(type res2 result)` is an error). The parameters are the type variables of the right side; this is the only place a program can write type variables.
- A type definition is used like a foreign type: one with parameters in parentheses, `(opt num)` (that is, `num?`), `[(list text)]`, `(list (num, text))`; one without parameters as just the name, `result`.
- `@derive TRAIT` generates an impl of `eq`, `ord` or `show` for the type ([Traits and impls](traits.md#derive) section 8); without it, values of the type cannot be compared or written out.
- A type definition belongs to the module it is in. Its name is a **type name**, apart from function, variable and module names.
- The right side of a type definition, and any later item, can only use type definitions of earlier items.
- The right side of a type definition may refer to the type itself; it is then a **recursive type**. The reference is written with its own parameters (`(list a)`), inside a sum, and at least one tag must have a value without going through the type itself.

<details>
<summary>Details</summary>

**Writing a type definition**

- Written like the foreign type `(foreign (table k v) obj)`.
- On the right side a parameter is that parameter, also where its name names a visible type elsewhere; another name is the visible type it names, or else an unknown type ([Lexical structure and syntax](syntax.md#types) section 4).
- A type definition is a top-level item, and any source may write one (including the sources the language and the host register).

**Attributes**

| Attribute | Meaning |
|---|---|
| `@derive TRAIT` | generates an impl of `eq`, `ord` or `show` for the type ([Traits and impls](traits.md#derive) section 8); without it, values of the type cannot be compared or written out |
| `@written "PATTERN"` | its notation, as `X?` is `opt`'s ([Lexical structure and syntax](syntax.md#types) section 4); only in a registered source |
| `@rust Option`, `@rust Result` | marks the type definition whose values compiled code and host functions hold as Rust's `Option`, or `Result` (below); only in a registered source |
| `@default F` | names a function for error hints (section 7) |

**`@written`**

- `@written "_?"` makes `X?` read as this type given the parameter `X`, and its type print as `X?` (signatures and errors write `num?`, `a?`). The rules of patterns, and the errors, are in [Lexical structure and syntax](syntax.md#types) section 4.
- std's module `std.opt` writes `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`; the notations of registered sources are read before any signature.
- It only concerns how the type is written. How an `X?` value is handed to the next step is given by the `@junction` and `@convert` definitions of the program and libraries ([Evaluation](evaluation.md#junctions) section 3); the core does not know it by name.

**`@rust Option` and `@rust Result`**

- Values of such a type are Rust's `Option` or `Result` in code compiled to Rust and in typed host functions ([How a host registers](host.md) section 3). Of `@rust Option` the tag that carries nothing is `None`, the other `Some`; of `@rust Result` the tag that carries the first parameter is `Ok`, the one that carries the second `Err`. It is apart from the notation: std's `opt` has `@written` too, its `result` has none.
- At most one type definition among all modules read has each. The one with `@rust Option` has one parameter and names a sum of two tags: one carrying this parameter, one carrying no value. The one with `@rust Result` has two parameters and names a sum of two tags: one carrying the first, one the second.

**Names**

- `(type cons ...)` does not clash with the tag `cons`.
- It is looked up like a function name ([Names and modules](modules.md#lookup) section 4): `list` without a module is this module's where it has one, else that of the opened module that has it; when several opened modules have it, it is ambiguous: write `m.list`.
- A program may define its own `opt`, or its own `num`, named like std's foreign type; after that, the name without a module is the program's, and std's is written `opt.opt`, `num.num`. The notation `X?` stays std's.
- A type definition may not have the name of a foreign type of its own module (only registered sources declare foreign types), and is not redefined: defined again in its module, by a later source text, it is written alike ([Names and modules](modules.md#define-in-module) section 5).

**Use after definition**

- Type definitions cannot be mutually recursive.
- Other items (`def`s, statements, variable definitions) also need the type definitions and tags they use defined before them: their names are seen only below it ([Programs](program.md#program) section 1).

**Recursion**

- A recursive type is iso-recursive.
- The reference must write its own parameters as written: `(list a)`, not `(tree (a, a))`.
- Functions, `num`, `text`, foreign types, lists and `X?` all count as having values; a tuple needs every position to have a value, and a sum needs one tag to have a value. So a function may take or give the type itself: `(type s <a: num->s>)`, `(type t <k: t->num>)`.
- A recursive type and its one-level unfolding are not the same type, but a program cannot write the unfolding and does not see folding and unfolding: a constructor's parameter is the unfolded type and its result the recursive type, and `case` also gives a branch the unfolded type.
- Another type definition may carry it: `(type (rose a) <rose: (a, (list (rose a)))>)`.

**Printing**

- A printed program writes its type definitions as written, before the `def`s.

**Errors**

- `(type pair ...) defines a sum <...>; found (num, num)` (`(type pair (num, num))`); `(type res2 ...) defines a sum <...>; found result` (`(type res2 result)`); `(type t ...) defines a sum <...>; found <a | b>?`
- `unknown type b in (type (t a) <x: b>)`
- `maybe: @written is declared by a registered source`; `a type has @written once`
- `Rust paths are only declared by the sources the language and the host register` (`@rust Option` or `@rust Result` in a program)
- In a registered source: `@rust Option is declared on opt and on maybe: one type has it`; `maybe: @rust Option is on a type of one parameter naming two tags, one carrying the parameter and one nothing, as in (maybe a) <none | some: a>`; `tried: @rust Result is on a type of two parameters naming two tags, one carrying the first and one the second, as in (tried a e) <ok: a | err: e>`; `maybe: @rust on a type names Option or Result, which holds the values of a sum of two tags; found Vec`
- `unknown attribute @derived of a type; known: @derive @written @default @rust`
- `opt has 1 type parameter, as in (opt a); found (opt num text)` (`found opt` when only `opt` is written); `result has no type parameters; found (result num)`
- `maybe is ambiguous: opt2.maybe and optderived.maybe are both visible; write one of them`: two opened modules with a type `maybe`, the program defining none
- In a registered source `w` that declares `(foreign t obj)`: `type t is a foreign type of module w` (`(type t <z>)`); `type maybe is defined again in module program, and differently: it has 0 parameters, not 1 parameter`
- `unknown type u in (type t <x: u>)` (`(type t <x: u>)` before `(type u ...)`)
- `tree refers to itself as (tree (a, a)); a recursive type refers to itself with its parameters as written: (tree a)`
- `t refers to itself outside a sum: (type t t)`
- `s has no finite value: some tag must carry no s` (`(type s <a: s>)`)

</details>

<a id="tags"></a>
## 3. Tags and constructors

Each tag of a type definition is a constructor: a function of the type definition's module that makes values of its type.

- A constructor's full name is `module.tag`: `(type (maybe a) <nothing | just: a>)` written in module `m` defines `m.nothing` and `m.just`. Lookup, full names, opening and ambiguity are as for other functions ([Names and modules](modules.md#lookup) section 4).
- A tag that carries a value takes one parameter `v`; a tag that carries no value has no parameters, like `empty`:

  ```text
  (some v:a) a?
  (none) a?
  (cons v:(a, (list a))) (list a)
  (ok v:num) result
  ```

- So construction follows the rules of calls ([Evaluation](evaluation.md#missing-args) sections 1, 4 and 8):
  - `(some 3)` is written in full;
  - in `x |> some` and `x |> (some)` the previous step's output fills it in;
  - `some` alone, with no previous step's output, is the function value `a->a?`, which can be stored in a function variable (`f:num->(opt num) = some`, the type written as `num->num?`) or passed to a parameter of function type;
  - `none` is a value, the same wherever it is written;
  - one whose tag has fields may be written by them, `(acc (.name = "ann", .balance = 0))` (section 8);
  - one carrying a tuple is written `(cons (1, nil))` or `(1, (cons (2, nil))) |> cons`. `(1, nil) |> cons` is an error: the type variable of `nil` is fixed in the value handed over, and junctions match one way ([Evaluation](evaluation.md#choosing) section 3.2).
- A tag may carry a function, alone or inside a tuple, an `X?`, a list or another sum:

  - `v` of `(on v:num->num) sw` is a parameter of function type, and its argument is read like any such parameter ([Function definitions](functions.md#function-params) section 2.2): `(on inc)`, `(on (add 1))`, `(on (id + 1))`. `inc |> on` hands it the function value `inc`.
  - The value holds the function value, which copies the variables it reads when it is made ([Function definitions](functions.md#function-values) section 8).
  - `case` takes it out by a name with its type written, `(on f:num->num)`, or `(on f:_->_)` (section 4).

<details>
<summary>Examples</summary>

Rules that each carry their function, and a stream whose rest is computed only where it is read:

```tenon
(type rule <rule: (text, num->num)>)
rules = [(rule ("double", (id * 2))), (rule ("add one", (id + 1)))]
(def (apply_rule n:num r:rule) r |> (case (rule (name, f:num->num)) (name, (f n))))
rules |> (apply_rule 5)               # [(double, 10), (add one, 6)]

(type stream <done | more: (num, num->stream)>)
(def (evens n:num) (more (n, (id + 2 |> evens))))
(def (take k:num s:stream)
  (case
    (more (n, next:num->stream)) (if (k > 0) (list.concat [n] (take (k - 1) (next n))) empty 0)
    done empty
    s))
(take 4 (evens 0))                    # [0, 2, 4, 6]
```

A lazy list of any type. The function its rest is has a type variable in its type, `num->(lz a)`, which a program writes `_` ([Lexical structure and syntax](syntax.md#inferred-parts) section 4):

```tenon
(type (lz a) <nil | cons: (a, num->(lz a))>)
(def (from n:num) (cons (n, (id + n |> (id + 1) |> from))))
(def (take k:num l)
  (if (k == 0)
    empty
    (case nil empty (cons (x, next:num->_)) (list.concat [x] (take (k - 1) (next 0))) l)
    0))                                                                                              # (take k:num l:(lz a)) [a]
(def (each f l) (case nil nil (cons (x, next:_->_)) (cons ((f x), (next |> (each f)))) l))           # (each f:a->b l:(lz a)) (lz b)
(def (keep p l)
  (case
    nil nil
    (cons (x, next:_->_)) (if (p x) (cons (x, (next |> (keep p)))) (keep p (next 0)) 0)
    l))                                                                                              # (keep p:a->num l:(lz a)) (lz a)
(take 3 (from 0))                                     # [0, 1, 2]
(take 3 (each show (keep (id > 4) (from 0))))         # [5, 6, 7]
```

</details>

<details>
<summary>Details</summary>

**Names**

- std's `(type @written "_?" (opt a) <none | some: a>)` defines `opt.none` and `opt.some`, visible to every program.
- When two opened modules both have `just`, write `opt2.just`. When the program's own type definition has a tag `some`, `some` without a module is the program's, and std's is written `opt.some` ([Names and modules](modules.md#lookup) section 4).
- Names do not repeat within a module: two type definitions cannot have tags of the same name, and a tag cannot have the name of a function, variable or `def`, nor be redefined.
- A parameter may have the name of a tag and hides it (section 4). A local variable that an assignment or a tuple binding binds cannot use the name of a tag of its own module; that of a tag of an opened module it may, and hides it.

**Junctions**

- Junctions work as usual ([Evaluation](evaluation.md#junctions) section 3): the parameter of `ok` is `num`, so `[num] |> ok` calls it on each element through `map`, giving `[result]`.
- The parameter of `some` is a type variable, so `[num] |> some` cannot choose between `apply`, `map` and `keep_some`; write `(some l)`.
- When no junction fits (`"a" |> ok`), it is an error: `ok takes v:num; here it gets a text: ...`.
- A written parameter of the wrong type is an error, as for an ordinary call.

**Function values**

- Carried through a type variable, a function value is the same value: after `(type (box a) <b: a | off>)`, `(b inc)` is a `(box (num->num))`. `v` is then a value parameter, where a previous step's output fills a function name written alone (`3 |> (b inc)` carries 4), as for `some`.
- A function type keeps its number of parameters whatever its type variables stand for ([Function definitions](functions.md#function-values) section 8): after `(type (op a) <run: num->a | idle>)`, `run` of `(op (num->num))` carries a `num->(num->num)`. A `num->num->num` goes there too, as the function of its first parameter: `(run add)`.

**Errors**

- `just is ambiguous: opt2.just and optderived.just are both visible; write one of them`: two opened modules with a tag `just`, the program defining none
- `just is defined in module program as a tag of other and as a tag of maybe`; `... as a tag of maybe and as a def`
- `some gets [num] by @junction apply and @junction keep_some alike: write (some X), X the whole [num]`
- `ok takes v:num; here it gets a text: (ok v:num) result`
- `on takes v:num->num; "a" gives text, not a num` (`(on "a")` with `(type sw <on: num->num | off>)`)
- `on takes v:num->num; here it gets a num: (on v:num->num) sw` (`3 |> on`)
- `m is @inline, a macro put in place where it is written, which is no function value: on takes v:num->num: (on v:num->num) sw; ...` (`(on m)`)

</details>

<a id="case"></a>
## 4. case

`case` takes a value of a sum type or a tuple apart and runs the first branch whose pattern it has.

```text
(case PAT BODY PAT BODY ... [_ BODY] [X])
```

- The value taken apart is the last parameter. The items after `case` form branches two by two: when the number of items is odd, the last item is `X` (the written value); when even, the previous step's output fills in `X`.
- **PAT** is one of four, each `P` in it a pattern again or a name:
  - `TAG`: a value of this tag, whatever it carries;
  - `(TAG P)`: a value of this tag whose carried value has the pattern `P`;
  - `(TAG (P = .FIELD, ...))`: where the tag has fields, the patterns of those written (section 8);
  - `(P, P, ...)`: a tuple whose positions have these patterns.
- As `P`, `NAME` takes any value and binds it to the local variable `NAME`, and `_` takes any value and binds nothing: `(TAG _)` is the same as `TAG`, and `(TAG (a, _))` binds only `a` ([Lexical structure and syntax](syntax.md#call-or-group) section 6). A name that is a tag seen here is that tag: `(some none)` takes a `some` that carries `none`. Any other name may be that of a function, a global variable or the `def` around it, and hides it in the branch.
- The patterns are tried in the order written, and the first the value has is taken.
- `_` as a whole pattern is the **default branch**, which takes every value left, and may only be written last. **Complete**: every value has a branch, or there is `_`.
- **BODY** is one item, like a parameter: a name, call, expression (`v + 1` is one item), string, tuple, or pipeline in parentheses (`(some v) (v |> inc)`). The branch of a tag that carries a value reads that value: a call that does not write its last parameter is filled in by it (`x |> (case some show none "none")`).
- **Only the chosen branch runs**. The names of a branch's pattern belong to that branch; a binding in a branch binds a local variable of the run, which counts as bound only in that branch.
- The branches give the same type `R`, and `case` gives `R`.

<details>
<summary>Examples</summary>

```tenon
(type result <ok: num | err: text>)
(ok 3) |> (case (ok v) v (err e) 0)        # 3: an even number of items, the previous step's output is X
(case (ok v) v (err e) 0 (err "x"))        # 0: an odd number of items, the last one is X
(some 3) |> (case some inc none 0)         # 4: the branch of some reads the carried 3
(ok 3) |> (case ok inc _ 0)                # 4: _ covers err
f:num?->num = (case (some v) v none 7)     # no X and no previous step's output: a function value
(f none)                                   # 7
l = [1, 2]
l |> (case (some v) v + 1 none 0)          # [2, 3]: each element through map, made into some through @convert some
```

```tenon
(type @derive show shape <circle: num | rect: (num, num)>)
(def (flat x) (case (some (some v)) v (some none) 1 none 2 x))             # (flat x:num??) num
(flat (some none))                                                         # 1
(def (both a b) (case ((some x), (some y)) x + y _ 0 (a, b)))              # (both a:num? b:num?) num
(both (some 1) (some 2))                                                   # 3
(def (wide s) (case (some (rect (w, h))) w * h (some (circle _)) 1 _ 0 s)) # (wide s:shape?) num
(wide (some (rect (2, 5))))                                                # 10
```

</details>

<details>
<summary>Details</summary>

**The form**

- `case` is a form of the language (like `def` and `import`; `case` and `type` are reserved words) and belongs to no module.

**The value taken apart**

- Only the number of items counts, not names.
- `X` is one item like any other parameter ([Function definitions](functions.md#value-params) section 2.1).
- When `X` is not written and there is no previous step's output (at the start of the program, at the start of a `def` body), `case` is a function value `S->R` (`S` the type it takes apart, `R` what it gives), like a call that leaves out its last parameter: `f:num?->num = (case (some v) v none 7)`.

**Patterns**

- Like other local variables, the names are of two kinds, decided by whether a function type is written ([Variables and scope](variables.md#locals) section 5):
  - a name alone, or with any other type (`(some v:num)`, `(some (a:num, b))`), is a value variable; the type is checked against the carried value ([Variables and scope](variables.md#typed-names) section 8);
  - a name followed by a function type (`(some f:num->num)`, `(some (f:num->num, k))`) is a function variable: it stores the carried function value and is read as a function variable in the branch (`(f 3)`, `3 |> f`).
- The type written can leave parts to the check with `_` ([Lexical structure and syntax](syntax.md#inferred-parts) section 4), as it must in a polymorphic `def` where the carried function's type has a type variable: after `(type (op a) <run: num->a | idle>)`, `(def (run_at n d o) (case (run f:num->_) (f n) idle d o))` is `(run_at n:num d:a o:(op a)) a`.
- A name in an inner pattern, or at a position of a tuple, has the type of its place: nothing is converted there.
- A tag written wrong, `(some nonee)`, is a name: the warning that it is never read shows it.
- A name written twice in a pattern is bound twice, the last place last.
- A tag is looked up only among tags, written like a function name (`m.some` may be written); a function of the same name (such as `@convert some`) does not hide the tag, nor does a local variable that an assignment binds.
- A parameter hides the tag of its name in the body, in patterns too: after `(type t <a | b>)`, the body of `(def (f a) ...)` writes the tag `program.a`, in a pattern as elsewhere.
- A name in a pattern is a tag where an item before gives it: the type definition, or the import that opens its module. A tag defined after the item changes nothing in it: `(some a)` in a `def` written before `(type t <a | b>)` binds `a`, whatever else the `def` uses.
- A name with its type written, `(some a:t)` or `(some a:_)`, is never a tag: it binds `a`, which hides a tag `a` in the branch. A printed program writes a name so where a tag of that name is defined by then.
- A tuple that always has the pattern is as well taken apart by `(a, b) = X` ([Tuples](tuples.md#binding) section 3).

**Which type, and completeness**

- The patterns settle the type `case` takes apart: a tag that of its type definition, a tuple pattern a tuple of as many positions. So `(case (some (some v)) v _ 0 x)` takes an `X??`, and is handed a value as a function that takes an `X??` is.
- At one place, whole value, carried value or position, the first pattern with a tag or a tuple settles the type. The others there must be of it: a tag of another type definition is an error, also one of the same name.
- A value that no branch takes is an error, which writes it as a pattern: `case on a?? has no branch for (some none)`.
- A branch that no value comes to, since the ones before it take all it would, is an error: a second `(some v)`, or `(some none)` after `(some v)`. With only `_` there is no type to settle.
- When `_` takes no value, it is a warning (in a `def`, the function name is written first).

**BODY**

- A pipeline containing `|>` needs parentheses.
- The branch of a tag that carries a value is in a function-type position and reads `x` like the branches of `if`; `(TAG NAME)` also binds the carried value as `NAME`. What it reads is always what the outermost tag carries: in `(some (some v)) BODY` that is the inner `X?`.
- The branch of a tag that carries no value is like a value parameter, with no previous step's output at its start: the `d` of `none d` is the value of the parameter `d`, and `inc` alone is a function value.
- The branch of `_` and that of a tuple pattern read the whole value taken apart.

**Running and names**

- Other branches are not evaluated.
- A branch is not a run, nor a scope of global variables: as in a branch of `if`, an assignment to a global variable written in it lasts after the `case` ([Variables and scope](variables.md#global-scope) section 1); the binding the pattern makes adds no sequence. It reads and writes the local variables of the run it is in. A binding in a branch, wherever it is written (a step, the last step, `(a, b) = ...`, an argument of a call, a function variable), binds that name's local variable from there to the end of the run: in the branches written after it and after the `case`, at every level ([Variables and scope](variables.md#locals) section 5).
- It counts as bound only in its branch (like bindings written in a call's arguments, [Checks and warnings](errors.md#definite-assignment)), so after the `case` reading `z` is the check's error `reads variable z where it may be unbound: ...`, and `(z 1)` the error that a value variable takes no arguments. A variable bound before the `case` and assigned in a branch keeps that value after it.
- A local variable has one kind and one type in the run, so after `(z = p)` in a branch, `z = "s"` or `z:num->num = inc` in another branch or after the `case` is an error.
- The names of the pattern are the branch's own: they are not seen in the other branches or after the `case` (`unknown name p`), a name of the pattern hides a local variable of the same name in the branch, and several branches may use the same name for values of different types (`(ok v) v (err v) (v == "e")`).
- A `case` in an `@inline` function body is expanded once at each call site, each binding apart.
- A name bound but never read is warned about as usual.
- When printing the program, function bodies and errors, names bound by branches are written as written, without the renaming that tells branches and expansions apart (`(case (some v) (k v 1) none 0)`, `k takes t:text; v is num, not a text`).

**The value `case` gives**

- When no branch gives a value (`print`, `assert`, functions with no result), `case` is a step with no value and passes on the value it got unchanged.
- Some branches giving a value and others not is an error.

**Junctions**

- When `X` is not written, the value is handed to `case` through a junction, as to a function whose last parameter is the type taken apart ([Evaluation](evaluation.md#junctions) section 3):
  - a single value is taken apart;
  - a list has each element taken apart through `map`;
  - a value of a sum type is taken apart directly through `apply` (`(list.index 0 l) |> (case (some v) v none 0)`);
  - a `case` that takes apart `X?` and gets an `X` takes apart its `some` through `@convert some` (`3 |> (case (some v) v none 0)` gives 3).
- When no junction fits, it is an error at `case`.
- A written `X` is handed to it as is or through one `@convert`; when it does not fit, it is an error (the signature writes the branches as parameters named by their tags).
- When no branch gives a value, only a single value is taken apart.
- `case` is a call, the same wherever it is written: a step, a parameter, an expression (`((some 3) |> (case (some v) v none 0)) + 1`), a function-type position (`(filter (case (some v) (v > 2) none 0))` takes apart each element).

**Errors**

- `v holds num; the value it is bound to is text` (`(some v:num)` on a `text?`); `case takes x:(num, a)? here, for x:(a, b)?; o is (text, num)?` (`(some (a:num, b))` on a `(text, num)?`)
- `f holds num->num, a function value: a branch of case binds one where a function type is written for it, as in (TAG f:num->num)` (a carried function, no function type written); a type variable in its type is written `_`: `as in (TAG f:num->_)`
- `f holds num->num; the value it is bound to is num` (the written type differs from the carried value's); `g holds num->num->num; the value it is bound to is num->(num->num)` (`(run g:num->num->num)` on an `(op (num->num))`: write `g:num->(num->num)`)
- `expected a branch of case: TAG, (TAG PATTERN), (PATTERN, ...) or _; found (some v w)`; inside one, `expected a pattern: NAME, _, TAG, (TAG PATTERN) or (PATTERN, ...); found 3` (`(some (some 3))`)
- `expected one pattern at each position of (PATTERN, ...), found some` (`(some x, some y)`: write `((some x), (some y))`)
- `a is a parameter here, which hides the tag: write program.a` (`(def (f a) (case a 1 b 2 a))` after `(type t <a | b>)`)
- `inc is no tag: ...`; `unknown name somee; did you mean some?`
- `none carries no value: write none, not (none v)`; also for `(none _)`
- `_:num in (some _:num): _ binds nothing, so no type is written for it`
- `_ is a word of the language, which a pattern writes to bind nothing, and no value` (`(case (some _) _ none 0)`)
- `the branch _ of case comes last`
- `case takes a?; ok is a tag of result`; `case takes color; signal.halt is a tag of signal.signal` (a tag of another type definition, also one of the same name); `case takes a?; (a, b) is the pattern of a tuple`; `case takes (a, b); (a, b, c) has 3 positions`
- `in (ok (some v)), (some v) stands for num; some is a tag of a?`, where `ok` carries a `num`; so with `(a, b) is the pattern of a tuple` and `(a, b) has 2 positions`
- `the branch (some w) of case never runs: the branches before it take all it matches`
- `case needs a branch for a tag or a tuple, which tells the type it takes apart` (only `_`)
- `case on a? has no branch for none: write none BODY, or _ BODY`; `case on a?? has no branch for (some none) and none: write (some none) BODY, or _ BODY` (the first 8 are written, then `and 2 more`)
- warning: `the branch _ of case takes no value: ...`
- `unknown name v` (`(case (some v) v none 0) |> v`)
- warning: `variable v is bound and never read`
- `the branches of case give num and text`
- `the branch none of case gives no value, where the others give one`
- `case takes x:result; here it gets a num: (case ok:num->a err:text->a x:result) a`

</details>

<a id="checking"></a>
## 5. Type checking, equality and writing out

Sum types are checked like other types, by their type definition and its arguments, and are compared and written out through their `eq` and `show` impls.

- A `def`'s signature is inferred and generalized as usual: `(def (head l) l |> (case nil none (cons (h, t)) (some h)))` is `(head l:(list a)) a?`.
- A parameter written with a type definition's name accepts the values its tags make: `(def (f r:result) ...)` can be given `(ok 3)`.
- A sum type is compared and written out by its impls of `eq` and `show`, usually generated by `@derive` (`(type @derive eq @derive show (maybe a) <nothing | just: a>)`, [Traits and impls](traits.md#derive) section 8).
- `==`, `!=`, `distinct`, `same` and `first` need `eq`; `print` and the program's value need `show`.

<details>
<summary>Details</summary>

**Type checking**

- A constructor's signature has type variables, instantiated at each call as usual.
- Each branch of `case` reads the type of the value its tag carries.
- Types come from type definitions, and inference needs no open sums.
- An inference variable never stands for part of a recursive type, so `(list twice)` cannot be given where a `(list num)` is needed (the error names the types of both sides).

**Equality and writing out**

- An impl generated by `@derive` needs one for every carried type: none is generated for a sum that carries a function (`cannot derive show for sw: num->num has no show: function values have no impls`), and one that carries a type variable has its impls where the argument has them. A program may write one: `(impl (show sw) (def (show s:sw) (case on "on" off "off" s)))`.
- When the two sides' types differ, it is the usual error.
- The `eq` and `show` of `X?` are impls the language writes (`(impl (eq a?) ...)` and `(impl (show a?) ...)` in the modules `std.num` and `std.io`, [Traits and impls](traits.md#builtin-traits) section 7). They hold for `X?` only: another type definition of the same tags has its own impls, or none.

**Errors**

- `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`
- `num->num has no eq: function values have no impls` (`(some inc) == (some inc)`)
- `compares num?? and num?`

</details>

<a id="values"></a>
## 6. Values

A value of a sum type is a tag and the value it carries.

- Values of one type compare by tag: they are the same if and only if the tags are the same and the carried values are the same.
- The impl generated by `@derive show` writes in the form of construction: `nothing`, `(just 3)`, `(cons (1, (cons (2, nil))))`, `(rect (2, 5))`; a tag with field names by its fields, `(acc (.name = ann, .balance = 0))` (section 8). Tags are written by name, without the module.
- The impl generated by `@derive eq` gives 1 when the tags are the same and the carried values are equal.
- Host functions take and give values of sum types as `Value`s ([How a host registers](host.md) section 7). In typed host functions and compiled code the values of the type definitions marked `@rust Option` and `@rust Result` are Rust's `Option` and `Result` (section 2), such as the `num?` that `list.index` gives and the `(result text text)` of `sys.read`; compiled code holds another sum as an `enum` it writes, which it can give to a generic Rust function ([Using Rust libraries: tenonc](tenonc.md#params) section 3.1).

<a id="default"></a>
## 7. `@default`

`@default F` on a type definition names a function that error hints suggest when a value of the type is used where the type it carries is needed.

```text
(type @written "_?" @rust Option @default else (opt a) <none | some: a>)     # module std.opt
```

- `@default F` is written after `(type` and is only for hints; a type definition without `@default` gives no hint.
- When a value of this type is used where the type it carries is needed, the error says `write (F D X)`: `inc takes n:num; o is num?, not a num: write (else D o)`.
- `F` must be a function with two parameters, first a default value and then a value of this type, giving the value it carries: `(F d:a x:(T a)) a` is a special case of its signature (`T` is this type definition).

<details>
<summary>Details</summary>

**The hint**

- The places are: a parameter, including a written last parameter; an operand of an operator; the right side of a variable that has a type ([Evaluation](evaluation.md#convert) section 3.3).
- The hint names the `@default` of the type definition of the value's type: a program's `(type (maybe a) <none | some: a>)` without `@default` gives no hint, though `X?` has one.
- The core does not know the name `else`.

**The function `F`**

- `F` must be a function once the whole program is read.
- An `@inline` `def` has a signature as any other, which is checked so.
- `@default` is written only on a type definition with one parameter, and once.

**When `X` is a function type**

- `else` is used as usual (`(else inc o)`, `o:(num->num)?`, giving `num->num`).
- The `d` of `else` is a value parameter of a type variable, and a function name written alone there is read by rule 2 of [Evaluation](evaluation.md#bare-names) section 4: with no previous step's output it is its function value; with a previous step's output and a junction that fits, it is filled in by it (in `1 |> (else inc o)`, `inc` is filled in by `1`, so `a` is `num` and `o` does not fit).
- To give a function there, first store it in a function variable, or take it apart with a function variable of `case`.

**No `X?` junctions in the core**

- Calling the next step only when the value has `some`, or making `X` into `X?`, is written by the program or a library as `@junction` and `@convert` definitions ([Function definitions](functions.md#junction-defs) section 10).

**Errors**

- `maybe: @default nope names no function; @default names a function (nope D X) of a default and a value of maybe, giving what X holds, else D`
- `maybe: @default pick is (pick d:num x:num) num; ...` (wrong shape)
- `two: @default else is on a type of one parameter, whose value the function gives with a default, as in (type @default else (two a) ...)` (`(type @default else (two a b) ...)`)
- `a type has @default once`
- `else takes x:num? here, for x:a?; o is (num->num)?` (`1 |> (else inc o)`)

</details>

<a id="fields"></a>
## 8. Fields

The positions of the tuple a tag carries may have names, its fields; a value is then made, read, changed and taken apart by them as well as by position.

```tenon
(type @derive show account <acc: (name: text, balance: num)>)

ann = (acc (.name = "ann", .balance = 0))                                  # (acc (.name = ann, .balance = 0))
(.balance ann)                                                             # 0
(def (rich a) (.balance a) > 100)                                          # (rich a:account) num
([ann] |> .name)                                                           # [ann]
(def (deposit n:num a) a |> (.balance = .balance + n))                     # (deposit n:num a:account) account
(ann |> (deposit 5))                                                       # (acc (.name = ann, .balance = 5))
(ann |> (.name = "bob", .balance = 7))                                     # (acc (.name = bob, .balance = 7))
(case (acc (who = .name)) who ann)                                         # "ann"
(acc ("bob", 7))                                                           # (acc (.name = bob, .balance = 7)): by position, as without names
```

- **Definition**: `TAG: (NAME: TYPE, ...)` names every position, or none is named; no name is written twice in one tag. One value may have a name too, `circle: (r: num)`: the tag carries that `num`, not a tuple.
- The names belong to the tag, not to the type of what it carries: `acc` is a function of a `(text, num)`, and a tuple type has no names anywhere else.
- **Making**: `(TAG (.NAME = VALUE, ...))` writes each field exactly once, in any order. The values are evaluated in the order written. Each is one item, read as at that position of `(TAG (A, B))` (section 3).
- It is written only as the argument of a tag that has the fields, `TAG` or `MODULE.TAG`; after a tag without field names the same parentheses are an ordinary argument, a change (below). `(acc ("ann", 0))` and `("ann", 0) |> acc` work as for any tag.
- **Reading**: `.FIELD` is a function `T->F`, `T` the type that has the field and `F` the type of the field: `.balance` is `account->num`. It is written wherever a function is, with the same rules: `(.balance a)`, `a |> .balance`, `(list.filter (.balance > 4))`.
- **Which type**: where one type seen has the field, the field tells the type, as a tag tells that of `case`. Where several have it, all that is said of the value tells which: the type written for it, the step before it, its other uses, before or after, and the other fields read or changed of it.
  - Where that leaves several, the uses of what the field holds tell it: with a `v` that is a `num` in one type and a `text` in another, `(.v a) + 1` takes the first.
  - One type must be left. Else it is an error that asks for one: write it for the value, `a:person`, or before the field, `.TYPE.FIELD` or `.MODULE.TYPE.FIELD`, as in `.person.name`.
- A type with several tags has `.FIELD` where every tag has the field, of one type; otherwise write `case`.
- **Changing**: `(.FIELD = VALUE, ...)` is a step `T->T`: it takes a value and gives one equal but for those fields, of the same type and the same tag. The value it takes stays as it is.
  - It is a call that lacks its last parameter, and works as one: `a |> (.balance = 0)`; with no value before it, a function value, `(list.map (.balance = 0) l)`; on a list, each element through `map`, `l |> (.balance = 0)`.
  - Each `VALUE` is one item, read as at the place of that field when the value is made. Where it reads the value before it, it reads the whole old one: `(.balance = .balance + n)`. So does every field of one change, and `(.x = .y, .y = .x)` swaps them.
  - Which type it changes is found as for `.FIELD`, for all the fields written together, also those that the values read of the old one: `(.name = "x", .age = 1)` is of the type that has both. Each field is written once.
  - Right after a tag, the definition of the tag tells what it is: where the tag has field names, `(acc (.name = "ann", .balance = 0))` makes a value; where it has none, as after `(type act <run: account->account>)`, the parentheses are an ordinary argument, and `(run (.balance = 0))` carries the change.
- **Taking apart**: in a branch of `case`, `(TAG (NAME = .FIELD, ...))` binds the new name on the left to the field on the right, in any order; a field not written is not bound. The left side is what a pattern by position writes there (section 4): a type may be written, `b:num = .balance`; a function needs its function type, `f:num->num = .run`; and it may be a pattern, `(some v) = .owner`, `none = .owner`.
- One value or pattern is written by fields or by position, not both.
- A `.` and a name right after it is a field ([Lexical structure and syntax](syntax.md#lexical) section 1).

<details>
<summary>Examples</summary>

```tenon
(type rule <rule: (name: text, run: num->num)>)
(type @derive show shape <circle: (r: num) | rect: (w: num, h: num) | dot>)

double = (rule (.run = (id * 2), .name = "double"))
(def (go n:num r) (case (rule (f:num->num = .run)) (f n) r))               # (go n:num r:rule) num
(go 4 double)                                                              # 8
3 |> (circle (.r = inc))                                                   # (circle (.r = 4))
(def (area s) (case (circle (r = .r)) 3 * r * r (rect (h = .h, w = .w)) w * h dot 0 s))
(area (rect (.h = 2, .w = 5)))                                             # 10
```

```tenon
(type person <per: (name: text, age: num)>)
(type dog <dog: (name: text)>)
(type (box a) <box: (v: a, n: num)>)
(type event <start: (at: num) | stop: (why: text, at: num)>)

p = (per ("ann", 30))
(.age p)                                                                   # 30
(.name p)                                                                  # "ann": p is a person
(p |> (.name, .age))                                                       # (ann, 30)
(def (first_name a) (.person.name a))                                      # (first_name a:person) text: .name alone may be of a dog too
(def (about a) ((.name a), (.age a)))                                      # (about a:person) (text, num): a dog has no age
(def (held b) (.v b))                                                      # (held b:(box a)) a
(.at (stop ("done", 7)))                                                   # 7
age_of:person->num = .age
(list.map age_of [p])                                                      # [30]
```

```tenon
(type @derive show person <per: (name: text, age: num)>)
(type @derive show dog <dog: (name: text, owner: person)>)
(type (box a) <box: (v: a, n: num)>)
(type @derive show event <start: (at: num) | stop: (why: text, at: num)>)

rex = (dog ("rex", (per ("ann", 30))))
(rex |> (.name = "max"))                                                   # (dog (.name = max, .owner = (per (.name = ann, .age = 30))))
(rex |> (.owner = (.owner |> (.age = .age + 1))))                          # (dog (.name = rex, .owner = (per (.name = ann, .age = 31)))): a field of a field
([(per ("ann", 30))] |> (.age = 0))                                        # [(per (.name = ann, .age = 0))]
(def (put x b) b |> (.v = x))                                              # (put x:a b:(box a)) (box a)
((stop ("done", 7)) |> (.at = .at + 1))                                    # (stop (.why = done, .at = 8))
older:person->person = (.age = .age + 1)
(older (per ("bob", 3)))                                                   # (per (.name = bob, .age = 4))

(type act <run: person->person | idle>)
(def (does a p) (case (run f:person->person) (f p) idle p a))              # (does a:act p:person) person
(does (run (.age = 0)) (per ("bob", 3)))                                   # (per (.name = bob, .age = 0))
```

</details>

<details>
<summary>Details</summary>

**Names**

- A field is a name without a module, and not `_`. Fields are apart from all other names: a field may have the name of a function, variable, parameter, module, type or word of the language, and several tags may have fields of one name.
- Where a value is made or taken apart, a field is looked up in the tag it is written with, so it needs no module.

**Definitions**

- The types of two definitions with fields are two types as always (section 1), and the names do not count where the types a tag carries are compared.
- A printed type definition writes its names as written.

**Making**

- A name bound in one field is read in those written after it.
- An impl by `@derive show` writes a value as it is made by fields, however it was made: every field, in the order of the definition, what it holds by the `show` of its type. So do `print`, the program's value and the `repl`. One field alone is written so too, `(circle (.r = 2))`; a tag of the same type without field names is written as before.
- Printed programs and messages write it by fields, in the order written.
- Written by position, a change that a tag with field names carries has parentheses of its own: after `(type act <run: (f: account->account)>)`, `(run ((.balance = 0)))` or `(run (.f = (.balance = 0)))`.

**Reading**

- `.FIELD` is looked up among the types with that field in some tag, of this module, the modules it imports, also with `@qualified`, and the modules every program opens; not of modules that only another module imports. Like a tag, it is read after the type's definition.
- Where several types have it, one that has it only in some tags, or with other types in them, is none of those it may be of. A value known to be of that type is an error that says to use `case`.
- `TYPE` in `.TYPE.FIELD` is looked up as any type's name ([Names and modules](modules.md#lookup) section 4): the type of a module imported with `@qualified` is written with its module, `.zoo.dog.name`.
- For a type with parameters it is a function of every instance, `(.v x:(box a)) a`.
- A field that holds a function gives it as any call gives a function value: after `(type rule <rule: (name: text, run: num->num)>)`, `f:num->num = (.run r)`.
- It is not a name of the module: it is no name to define, import or replace, and needs none of its own for a variable or a parameter: `(def (new name:text) ...)` beside the field `name`.
- `a.balance` is the name `balance` of a module `a` ([Names and modules](modules.md#modules) section 2), never a field of `a`.
- Printed programs write `.FIELD`, and `.TYPE.FIELD` where the fields written together there do not tell the type alone among the types seen where it is printed, whether the type was written or the check found it: after `(type dog <dog: (name: text)>)`, `(def (f a:person) (.name a))` is printed `(def (f a:person) (.person.name a))`. So the program of a session, which writes all types first, reads back the same after a later type has the field too ([Interactive sessions](repl.md#commands) section 2). Messages write it so where the check has told the type, else as written.

**Which type a field is of**

- It is told before the run, and the field is then read or changed as if the type was written before it.
- It does not matter where in the text something is said, nor in which `def` of a group that call each other ([Evaluation](evaluation.md#pending-types) section 3.5).
- `(.name a)` says that `a` is of one of the types, not a list of them: a use of `a` that takes `[person]` is an error. `a |> .name` reads each element of a list.
- A value of another type goes to it through a `@convert` where only one makes it one of the types.
- The uses of what the field holds count last. As for any value whose type nothing tells, it is of the type of its place as it is: where `1` is added, a `num`, and not what a `@convert` makes one.
- Where a function is taken, as in `(list.map (.run r) l)`, a field that holds a function in some of the types and no function in others tells nothing: a value would go there too, as the constant function.
- In a change, what a field is given is read at once where none of the types has a function there, nor a tuple where a tuple is written. Else how it is read waits for the type, and what is written in it tells nothing before that: after `(type rule <rule: (name: text, run: num->num)>)` and `(type job <job: (name: text, run: num, pay: num)>)`, `(def (f a) a |> (.run = .run + .pay))` asks for `a:TYPE`.

**Changing**

- The values run in the order written, before the new value is made. A name bound in one is read in those written after it, and not after the change.
- The type stays: a `(box num)` does not become a `(box text)`. To make a value of another type, make it with its tag.
- A type with several tags keeps the tag of the value it takes; every tag has the field with one type, as for `.FIELD`.
- A field of a field is changed layer by layer; there is no `.owner.age = ...`.
- It is written in parentheses, and the value it changes is never written in them: `x |> (.age = 0)`.
- Changing a field of a value that nothing else uses takes the same time whatever the number of fields; where something still uses the old value, the tuple of its fields is copied. It is no call for the limit of recursion.

**Taking apart**

- `_ = .FIELD` binds nothing, as `_` at a position does, and takes no type.
- Each field is written at most once.

**Errors**

- `acc names some of its positions: name all of them or none` (`<acc: (name: text, num)>`)
- `acc has the field name twice`, in a definition, a value or a pattern
- `acc needs the field balance`; `t3 needs the fields a and c`
- `acc has no field balanc; did you mean .balance?`; `acc has no field size; it has .name and .balance`
- `write a field with its dot: .name = ...` (`(acc (name = "a", balance = 1))`); in a pattern `write a field with its dot: b = .balance` (`(acc (b = balance))`)
- `acc takes every position by its field or none: (acc (.FIELD = VALUE, ...))`; `a pattern takes every position by its field or none: (acc (NAME = .FIELD, ...))`
- `a pattern writes the new name first: (acc (NAME = .balance))` (`(acc (.balance = b))`)
- `two has no fields with names: write what it carries by position` (`(type pair <two: (num, num)>)`: `(case (two (x = .a)) ...)`, and `(two (.a = 1, .b = 2))` where no type has the field `a`)
- `write .name = ... in parentheses: (.name = ...)` (`a |> .name = "x"`)
- `every part of a change writes its field: (.FIELD = VALUE, ...)` (`(.balance = 1, 2)`)
- `.balance is written twice in one change`; `.balance is a field of account and .age of person: one change is of one type`
- `.owner.balance: owner is a field, not a type: write (.owner = (.owner |> (.balance = ...)))`
- `(.balance = ...) takes x:account; here it gets a num` (`3 |> (.balance = 1)`)
- `no type here has a field balanc; did you mean .balance?`
- `.name is a field of person and dog, and nothing tells which it is here: write a:TYPE or .TYPE.name` (`(def (f a) (.name a))`). Of more than four types it names four: `.name is a field of person, dog, cat, cow and 2 others`
- `.name is a field of person and dog, and none of them fits the uses of it here: write a:TYPE or .TYPE.name` (`(def (f a) (.name a) + 1)`)
- `.name is a field of person and dog; 3 gives num` (`(.name 3)`); `.name is a field of person and dog; here it gets a num` (`3 |> .name`); `.name is a field of person and dog; a is [person]: write a:TYPE` (another use of `a` takes `[person]`)
- `.name is a field of person and dog, and @convert lead_of and pet_of each turn team into one: write .TYPE.name`
- `.r is a field of shape and form, and none of them has it in every tag with one type: read it with case`
- `.r: shape has the field r only in its tag circle: read it with case`; `.r: the field r of shape is num in circle and text in ring: read it with case`; `change it with case` for `(.r = ...)`
- `person has no field nam; did you mean .name?` (`.person.nam`); `.persn.name: no type persn is seen here; did you mean person?`; `.dog.name: no type dog is seen here; dog is not opened: write .zoo.dog.name`
- `.balance takes x:account; 3 gives num`
- `a.balance is balance of a module a: a field is read as (.balance a)`: `a` is a parameter or variable
- `(...).balance reads no field: write (.balance (...)) or (...) |> .balance` (`(f x).balance`)
- `what a field is given is one value or step: write a pipeline in parentheses, as in (.balance = (1 |> ...))`
- `the field balance takes num; "a" gives text, not a num`
- `the field run gives num->num, a function value: a branch of case binds one where a function type is written for it, as in (TAG (g:num->num = .run))`
- `expected ) after a tuple type, found :`: names in any other tuple type (`(def (f t:(a: num, b: num)) 1)`)

</details>
