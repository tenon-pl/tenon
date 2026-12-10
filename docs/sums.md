# Sum types, case and type aliases

A value of a **sum type** is one of several options: each option has a **tag** and may carry a value. `case` takes a value apart by tag. A **type alias** `(type NAME STRUCT)` names a sum type: it gives the tags' constructors, printing uses its name, and recursive types can only be written through it.

Each example in this file first writes the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2, and `(def (inc n:num) n + 1)`.

```
(type (list a) <nil | cons: (a, (list a))>)
(type result <ok: num | err: text>)

(def (unwrap d x) x |> (case (some v) v none d))            # (unwrap d:a x:a?) a
(def (sum l) l |> (case nil 0 (cons (h, t)) h + (sum t)))   # (sum l:(list num)) num

(sum (cons (1, (cons (2, nil)))))                          # 3
(some 3) |> (unwrap 0)                                      # 3
3 |> some |> (case some inc none 0)                          # 4
```

`X?` is how the alias `(type @postfix @default else (opt a) <none | some: a>)` of module `opt` is written (the `@postfix` of section 2), and every program opens `opt`, so the `some` and `none` above are its tags: `(opt num)` and `num?` are the same type, `case` takes apart the value `(list.index 0 l)` gives, and `(some 3)` can be given where a `num?` is needed. Another alias with the same structure (`(type (maybe a) <none | some: a>)`) is also this type: the impls of `eq` and `show` (`3`, `none`) hold for it by structure; only printing writes it by its name, `(maybe num)`. The examples of this section run in `tests/lang/eval-sum.tn`, `infer-sum.tn`, `parse-sum.tn` and `eval-opt.tn`.

<a id="sum-types"></a>
## 1. Writing and comparing sum types

- Written `<TAG | TAG: TYPE | ...>`, anywhere a type can be written (parameter annotations, the types of function variables, the parameters and results of `extern`, the right side of an alias). `TAG` is a name (without `.`, not `_`), and `: TYPE` is the type of the value this option carries; to carry several values, write a tuple (`cons: (a, (list a))`); an option that carries no value writes only the tag. The type after `:` is read up to the next `|` or `>`: `->` binds tighter than `|`, so the `f` of `<f: num->num | off>` carries a function. Sums may nest (`<x: <y | z>>`), and may be followed by `?` (`<a | b>?`, a kind of `X?`).
- At least one tag (`<>` reports `a sum has one or more tags: <>`), and no tag repeats within a sum (`tag a appears twice in <a | a>`).
- When `=` follows `>` directly, the two characters are read as one token `>=`: `y:<a | b>= 3` reports `write a space between > and =`. In expressions `<` and `>` are still comparisons; only type positions read `<` as a sum.
- **By structure**: two sums are the same type if and only if they have the same tags, and each tag carries or does not carry a value, and carries a value of the same type, alike. **The order of tags does not matter**: `<some: a | none>` and `<none | some: a>` are the same type. So aliases with the same structure defined separately in two modules are the same type, and values can be passed between them.
- Printing: a type that comes from an alias is written by the alias (`(list num)`, `(list text?)`, `result`), an alias with `@postfix` is written `X?` (`num?`, `(num->num)?`), and the alias name is written in the shortest form that reads back, as in [Names and modules](modules.md#printing-names) section 6; a sum written directly is written in the order of the tag names: `<err: text | ok: num>`.

<a id="aliases"></a>
## 2. Type aliases: @derive, @postfix, recursive types

```
(type NAME STRUCT)                 # without parameters
(type (NAME a b ...) STRUCT)       # with parameters: distinct single lowercase letters
(type @derive eq @derive show (NAME a ...) STRUCT)   # with generated eq and show impls
(type @postfix (NAME a) <TAG | TAG: a>)             # how X? is written (the language's opt)
(type @default F (NAME a) STRUCT)                   # where the carried value is needed and it is given, suggest writing (F D X), section 7
```

- Written like the foreign type `(foreign (table k v) obj)`. `STRUCT` is a sum type (at this step an alias only names sums: `(type pair (num, num))` reports `a type alias names a sum <...>; (num, num) is no sum`). The parameters are the type variables of this item's right side, and this is the only place a program can write type variables; other single letters on the right side are unknown types (`unknown type b in (type (t a) <x: b>)`).
- **`@derive`** is written after `(type` and generates impls of the named traits for the alias; the ones that can be written are `eq`, `ord` and `show` ([Traits and impls](traits.md#derive) section 8); values of an alias without them cannot be compared or written out.
- **`@postfix`** is written after `(type` and marks the alias that `X?` writes: `X?` is read as this alias given the parameter `X`, and its type prints as `X?` (signatures and errors write `num?`, `a?`). At most one alias among all modules read has it, like the `@brackets` of foreign types ([Values, types and pipelines](pipeline.md#foreign) section 4): the language's module `opt` writes `(type @postfix @default else (opt a) <none | some: a>)`, read before any signature; another one reports `@postfix is declared on opt and on maybe: one type has it`, and writing it twice reports `a type has @postfix once`. It has one parameter, and names a sum of two tags, one carrying this parameter and one carrying no value. It only concerns how the type is written: how an `X?` value is handed to the next step between steps is given by the `@junction` and `@convert` definitions of the program and libraries ([Evaluation](evaluation.md#junctions) section 3), and the core does not recognize it by name. For **`@default F`** see section 7. Other attributes report `unknown attribute @derived of a type; known: @derive @postfix @default`.
- **Using an alias** is written like a foreign type: one with parameters is written in parentheses, `(opt num)` (that is, `num?`), `[(list text)]`, `(list (num, text))`; one without parameters is written as just the name, `result`. A wrong parameter count reports `opt has 1 type parameter, as in (opt a); found (opt num text)` (`found opt` when only `opt` is written), and `result has no type parameters; found (result num)`.
- An alias is a top-level item, and any source may write one (including the sources the language and the host register). It belongs to the module it is in: its name is a **type name**, separate from function, variable and module names (`(type cons ...)` does not clash with the tag `cons`), and it is looked up like a function name: `list` without a module is looked up in this module and in opened modules, and when several modules have it, it is ambiguous; write `m.list`. A program may define its own `opt`, after which writing `opt` without a module reports `opt is ambiguous: program.opt and opt.opt are both visible; write one of them`. An alias may not have the name of a foreign type (`num`, `text`, ...) (`type num is a foreign type`), may not be defined twice in one module (`type maybe is defined twice in module program`), and cannot be redefined.
- **Use after definition**: the right side of an alias can only use aliases defined by earlier items (`(type t <x: u>)` before `(type u ...)` reports `unknown type u in (type t <x: u>)`), so aliases cannot be mutually recursive. The aliases and tags used by other items (`def`s, statements, variable definitions) must also be defined before them: every item after a `(type ...)` is read after it ([Programs](program.md#program) section 1).
- **Recursion**: the right side of an alias may refer to the alias itself, and it is then a **recursive type** (iso-recursive). The reference must be written with its own parameters as written (`(list a)`, not `(tree (a, a))`: `tree refers to itself as (tree (a, a)); a recursive type refers to itself with its parameters as written: (tree a)`), must be inside a sum (`(type t t)` reports `t refers to itself outside a sum: (type t t)`), and at least one tag must have a value without going through the type itself (`(type s <a: s>)` reports `s has no finite value: some tag must carry no s`; functions, `num`, `text`, foreign types, lists and `X?` all count as having values, a tuple needs every position to have a value, and a sum needs one tag to have a value). A recursive type and its one-level unfolding are not the same type, but a program cannot write the unfolding, and does not see folding and unfolding: a constructor's parameter is the one-level unfolded type and its result the recursive type, and what `case` gives a branch is also the one-level unfolded type. Another alias may carry it (`(type (rose a) <rose: (a, (list (rose a)))>)`).
- When the program is printed, the aliases the program defines are written as written, before the `def`s.

<a id="tags"></a>
## 3. Tags and constructors

- Each tag of an alias is a **function** (a constructor) of the module it is in, with full name `module.tag`: `(type (maybe a) <nothing | just: a>)` written in module `m` defines `m.nothing` and `m.just`; the language's `(type @postfix (opt a) <none | some: a>)` defines `opt.none` and `opt.some`, visible to every program. Lookup, full names, opening and ambiguity are as for other functions ([Names and modules](modules.md#lookup) section 4): when two visible modules both have `just`, it reports `just is ambiguous: program.just and opt2.just are both visible; write one of them`; write `opt2.just`. When the program's own alias has a tag `some`, writing `some` without a module is likewise ambiguous (`program.some and opt.some`). Names do not repeat within a module: two aliases cannot have tags of the same name, and a tag cannot have the same name as a function, variable or `def` (`just is defined in module program as a tag of other and as a tag of maybe`, `... as a tag of maybe and as a def`), nor be redefined. Local variables and parameters cannot use a tag's name.
- A constructor's signature is given by the alias: a tag that carries a value takes one parameter `v`, and a tag that carries no value has no parameters, like `empty`:

  ```
  (some v:a) a?
  (none) a?
  (cons v:(a, (list a))) (list a)
  (ok v:num) result
  ```

  So construction follows the rules of calls ([Evaluation](evaluation.md#missing-args) sections 1, 4 and 8): `(some 3)` is written in full; in `x |> some` and `x |> (some)` the previous step's output fills it in; `some` alone, with no previous step's output, is the function value `a->a?`, which can be stored in a function variable (`f:num->(opt num) = some`, the type written as `num->num?`) or passed to a parameter of function type; `none` is a value, the same wherever it is written. One carrying a tuple is written `(cons (1, nil))` or `(1, nil) |> cons`.
- Junctions work as usual ([Evaluation](evaluation.md#junctions) section 3): the parameter of `ok` is `num`, and `[num] |> ok` calls it on each element through `map`, giving `[result]`; the parameter of `some` is a type variable, and `[num] |> some` cannot choose between `apply`, `map` and `keep_some`, reporting `some gets [num] by @junction apply and @junction keep_some and @junction map alike: write the type it takes`; write `(some l)`. When no junction fits (`"a" |> ok`), it is the constructor's function value; when a written parameter has the wrong type, it reports an error like an ordinary call: `ok takes v:num; here it gets a text: (ok v:num) result`.
- Tags must be declared by an alias: a sum written directly (`r:<ok: num | err: text>`) has no constructors of its own, and its values are made by the constructors of an alias with the same structure.
- At this step tags cannot carry functions (`<f: num->num | off>` reports `tag f carries a function, which a tag does not carry yet: ...`).

<a id="case"></a>
## 4. case

```
(case PAT BODY PAT BODY ... [_ BODY] [X])
```

`case` is a form of the language (like `def` and `import`; `case` and `type` are reserved words) and belongs to no module.

- **The value taken apart** is its last parameter: the items after `case` form branches two by two; when the number of items is odd, the last item is `X` (the written value), and when even, the previous step's output fills in `X`. This depends only on the number of items, not on names. `X` is one item like any other parameter ([Function definitions](functions.md#value-params) section 2.1). When `X` is not written and there is no previous step's output (at the start of the program, at the start of a `def` body), `case` is a function value `S->R` (`S` is the type it takes apart, `R` what it gives), like a call that leaves out its last parameter: `f:num?->num = (case (some v) v none 7)`.
- **PAT** is one of three:
  - `TAG`: the branch of this tag, not binding the value it carries;
  - `(TAG NAME)`: binds the carried value to the local variable `NAME`;
  - `(TAG (a, b, ...))`: when the carried value is a tuple, takes it apart and binds one name to each position (rules as for `(a, b) = t`, [Tuples](tuples.md#binding) section 3).

  Like other local variables, the names are of two kinds, decided by whether a type is written ([Variables and scope](variables.md#locals) section 5): a name alone is a value variable; a name followed by a function type (`(some f:num->num)`, `(some (f:num->num, k))`) is a function variable, which stores the carried function value and is read as a function variable in the branch (`(f 3)`, `3 |> f`). A name followed by a type that is not a function type reports `n:num in (some n:num): a name there takes a type where it holds a function value, as in (some f:num->num)`; when the carried value is a function and the name has no type, it reports `f holds num->num, a function value: a branch of case binds one where its type is written, as in (TAG f:num->num)`; when the written type differs from the carried value's type, it reports `f holds num->num; the value it is bound to is num`.

  Patterns have only this one level: `(some (some v))` reports `expected a branch of case: TAG, (TAG NAME) or _; found (some (some v))`. `TAG` is looked up only among tags, written like a function name (`m.some` may be written), and a function of the same name (such as `@convert some`) does not hide the tag; a name that is not a tag reports `inc is no tag: ...`, an unknown one reports `unknown name somee; did you mean some?`, and a binding written on a tag that carries no value reports `none carries no value: write none, not (none v)`. A branch written as a tuple reports `(a, b) is no branch of case: a case reads a sum; read a tuple by (a, b) = X` (tuples are taken apart with `(a, b) = X`, [Tuples](tuples.md#binding) section 3). `_` is the **default branch**, covering the tags not written, and may only be written last (`the branch _ of case comes last`).
- The alias of the first `PAT` with a tag settles the type `case` takes apart: the tags of the other `PAT`s must be tags of this sum (tags of an alias with the same structure also work), otherwise it reports `case takes a?; ok is not one of its tags: none some`; the same tag cannot have two branches (`case has two branches for some`); with only `_` there is no type to settle (`case needs a branch for a tag, which tells the type it takes apart`).
- **Complete**: each tag has exactly one branch, or there is `_`; otherwise it reports `case on a? has no branch for none: write none BODY, or _ BODY`. When `_` covers no tag, it warns `the branch _ of case covers no tag: ...` (in a `def`, the function name is written first).
- **BODY** is one item, like a parameter: a name, call, expression (`v + 1` is one item), string, tuple, or pipeline in parentheses; a pipeline containing `|>` needs parentheses: `(some v) (v |> inc)`.
  - The branch of a tag that carries a value is in a function-type position and reads `x` like the branches of `if`: it reads the value this tag carries, and a call that does not write its last parameter is filled in by the carried value (`x |> (case some show none "none")`); `(TAG NAME)` also binds it as `NAME`.
  - The branch of a tag that carries no value is like a value parameter, with no previous step's output at its start: the `d` of `none d` is the value of the parameter `d`, and `inc` alone is a function value.
  - The branch of `_` reads the whole value taken apart.
- **Only the chosen branch runs**; other branches are not evaluated. A branch is neither a scope nor a run; assignments and bindings in a branch count only in that branch (like bindings written in a call's arguments, [Checks and warnings](errors.md)), so they cannot be read after the `case` (`(case (some v) v none 0) |> v` reports `unknown name v`). The names each branch binds are its own, and several branches may use the same name for values of different types (`(ok v) v (err v) (v == "e")`); a `case` in an `@inline` function body is expanded once at each call site, each binding separately, so `else` may be used several times in one function body, taking apart different types. A name bound but never read is warned about as usual (`variable v is bound and never read`). When printing the program, function bodies and errors, names bound by branches are written as written, without the renaming that tells branches and expansions apart (`(case (some v) (k v 1) none 0)`, `v holds num, not a text`).
- **The value `case` gives**: the branches give the same type `R` (different types report `the branches of case give num and text`), and `case` gives `R`. When no branch gives a value (`print`, `assert`, functions with no result), `case` is a step with no value and passes on the value it got unchanged; when some give one and some do not, it reports `the branch none of case gives no value, where the others give one`.
- **Junctions**: when `X` is not written, the value taken apart is handed to `case` through a junction, as to a function whose last parameter is this sum ([Evaluation](evaluation.md#junctions) section 3): a single value is taken apart, a list has each element taken apart through `map`, and a value of a sum type is taken apart directly through `apply` (`(list.index 0 l) |> (case (some v) v none 0)`); a `case` that takes apart `X?` and gets an `X` takes apart its `some` through `@convert some` (`3 |> (case (some v) v none 0)` gives 3). When no junction fits, `case` is a function value; a written `X` is handed to it as is or through one `@convert`, and when it does not fit it reports `case takes x:result; here it gets a num: (case ok:num->a err:text->a x:result) a` (the signature writes the branches as parameters named by their tags). When no branch gives a value, only a single value is taken apart.
- It is a call, the same wherever it is written: a step, a parameter, an expression (`((some 3) |> (case (some v) v none 0)) + 1`), a function-type position (`(filter (case (some v) (v > 2) none 0))` takes apart each element).

<a id="checking"></a>
## 5. Type checking, equality and writing out

- A constructor's signature has type variables, instantiated at each call as usual; each branch of `case` reads the type of the value its tag carries; a `def`'s signature is inferred and generalized as usual: `(def (head l) l |> (case nil none (cons (h, t)) (some h)))` is `(head l:(list a)) a?`. Types come from aliases, and inference needs no open sums.
- A parameter written with a sum type (written directly or an alias) accepts values of a type with the same structure: `(def (f r:<err: text | ok: num>) ...)` can be given `(ok 3)`.
- Recursive types are compared by structure: two recursive aliases with the same structure are the same type; an inference variable never stands for part of a recursive type, so `(list twice)` cannot be given where a `(list num)` is needed (it reports the types of both sides).
- **Equality and writing out**: an alias is compared and written out by its impls of `eq` and `show`, usually generated by `@derive` (`(type @derive eq @derive show (maybe a) <nothing | just: a>)`, [Traits and impls](traits.md#derive) section 8): `==`, `!=`, `distinct`, `same` and `first` need `eq`, and `print` and the program's value need `show`. Without an impl it reports `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`; when the carried value has no impl there is none either (`(some inc) == (some inc)` reports `num->num has no eq: function values have no impls`). When the two sides' types differ, it reports `compares num?? and num?` as usual. The `eq` and `show` of `X?` are impls written by the language (`(impl (eq a?) ...)` and `(impl (show a?) ...)` in the two modules `num` and `io`, [Traits and impls](traits.md#builtin-traits) section 7), and also hold for aliases with the same structure, so such an alias cannot `@derive eq` again (`eq (maybe a) is implemented in num and by @derive in program: one impl for a type`).

<a id="values"></a>
## 6. Values

- A value of a sum type is a tag and the value it carries (`eval::Value::Sum`). Comparison is by tag name: values of two aliases with the same structure are the same if and only if the tags are the same and the carried values are the same.
- The impl generated by `@derive show` writes in the form of construction: `nothing`, `(just 3)`, `(cons (1, (cons (2, nil))))`, `(rect (2, 5))`; tags are written by name, without the module. The impl generated by `@derive eq` gives 1 when the tags are the same and the carried values are equal.
- At this step no host function takes or gives values of sum types.

<a id="default"></a>
## 7. `@default`

```
(type @postfix @default else (opt a) <none | some: a>)     # module opt
```

`@default F` is written after `(type` and is only for hints: when a value of this alias is used where the type it carries is needed (a parameter, including a written last parameter; an operand of an operator, the right side of a global variable, [Evaluation](evaluation.md#convert) section 3.3), the error writes `write (F D X)`: `o gives num?, where a num is needed: write (else D o)`. The core does not know the name `else`; an alias without `@default` gives no hint.

- `F` must be a function after the whole program is read, with two parameters, first a default value and then a value of this alias, giving the value it carries: `(F d:a x:(T a)) a` is a special case of its signature (`T` is this alias; an `@inline` `def` has no signature, and only the two parameters are checked). One that is not a function reports `maybe: @default nope names no function; @default names a function (nope D X) of a default and a value of maybe, giving what X holds, else D`, and one of the wrong shape reports `maybe: @default pick is (pick d:num x:num) num; ...`.
- It is written only on an alias with one parameter: `(type @default else (two a b) ...)` reports `two: @default else is on a type of one parameter, whose value the function gives with a default, as in (type @default else (two a) ...)`.
- An alias writes it once: `a type has @default once`.
- When `X` is a function type, `else` is used as usual too (`(else inc o)`, `o:(num->num)?`, giving `num->num`): the `d` of `else` is a value parameter of a type variable, and a function name written alone is read by rule 2 of [Evaluation](evaluation.md#bare-names) section 4: with no previous step's output it is its function value; with a previous step's output and a junction that fits, it is filled in by it (in `1 |> (else inc o)`, `inc` is filled in by `1`, reporting `the branches of case give num->num and num`). To give a function there, first store it in a function variable, or take it apart with a function variable of `case`.
- The core has no junctions or conversions for `X?`: approaches such as calling the next step only when the value has `some`, or making `X` into `X?`, are written by the program or a library as `@junction` and `@convert` definitions ([Function definitions](functions.md#junction-defs) section 10).
