# Tuples

See also: [Values, types and pipelines](pipeline.md#values); [Evaluation](evaluation.md#tuples) section 7 for tuples between steps; [Sum types, case and type definitions](sums.md).

A **tuple** is a fixed number (at least two, with no upper limit) of values put together, each position with its own type, like Haskell's tuples.

- A list is an ordered sequence of elements of one type, which may repeat.
- A tuple stores values by position, and each position may be of any type: number, text, list, foreign value, `X?`, function value or another tuple.

The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2 and two functions:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
(def (dbl n:num) n * 2)
```

<a id="syntax"></a>
## 1. How tuples and their types are written

A tuple is written as values separated by commas inside parentheses, and each position is read as one value.

- `(a, b, c)`. The commas tell it apart from a call `(f x)` and from added parentheses: `(a)` is still added parentheses.
- The type is written `(num, [text])`, anywhere a type can be written: parameters `lims:(num, num, num)`, `u:(num, text)`, inside function types, the parameters and results of `extern`. A position may be of any type.
- Each position is read by the same rules as the right side of an assignment ([Variables and scope](variables.md#assignment-rhs) section 6). Its type is the type the check gives that value, regardless of what the function written there returns.
- **A function written alone** at a position is filled in by the previous step's value, the same value for every position ([Evaluation](evaluation.md#tuples) section 7): `3 |> (inc, dbl)` gives `(4, 6)`.
- **A pipeline** containing `|>` needs parentheses: `(a |> b, 1)` is an error.
- The elements of a list written out, `[a, b]`, are read by these rules too, all of one type ([Lexical structure and syntax](syntax.md#literals) section 8).
- **Where a tuple type is taken, each position of a tuple written there is a place of its own**, as an argument is: it is read by the type taken at that position, and its value goes there as it is or through one `@convert` ([Evaluation](evaluation.md#convert) section 3.3). After `(def (f t:(num?, num)) t)`, `(f (2, 1))` gives `(2, 1)` of type `(num?, num)`.

<details>
<summary>Examples</summary>

```tenon
3 |> (inc, dbl)                                          # (4, 6)
[1, 2] |> (inc, dbl)                                     # ([2, 3], [2, 4]): each runs on each element
(def (twin n) (n, n + 1))
(twin 4)                                                 # (4, 5)
(def (score fs:(num->num, num) n) (h:num->num, k) = fs |> (h n) + k)
(score ((inc * 2), 3) 5)                                 # 15: position 0 is the function inc * 2
```

</details>

<details>
<summary>Details</summary>

**Reading each position**

| Written at a position | Read as |
|---|---|
| a literal | its declared type (a number is `num`, a string is `text`) |
| a tuple, or a parameter of tuple type | that type |
| a function variable or function parameter alone | a function value |
| a value variable or value parameter alone | its value |
| an operator expression | the result type its operator declares (`num`) |
| a parameter with no written type, alone | the parameter's type, inferred from its uses |
| a function alone (builtin or `def`, missing at most its last parameter) | as in [Evaluation](evaluation.md#bare-names) section 4 (below) |
| anything else | a step run from the previous step's output, giving its value: `((inc \|> dbl), 3)` |

- **A function written alone** is filled in the same way whether it gives a number, text, list or tuple.
  - At the start of the program's top level, `(inc, 1)` is `(num->num, num)`; `(print (inc, 1))` is a check error, since function types have no `show`.
  - When the previous step gives a list, it runs on each element through a junction (`map`), as a single step does: `(inc, dbl)` on `[1, 2]` gives `([2, 3], [2, 4])`.
  - Where no type is required (a single step, the right side of an assignment), it is read like the arguments of `print`.
- **Calls** are the same: a call is a step, and the check settles its type, alike for builtin functions, earlier `def`s and `def`s of the same group. When `(def (k n:num) (w n))` is in the same group as `w`, position 0 of `(3 |> (k, 1))` has the result type inferred for `k`.
- Nested tuples are read the same way.
- **A name that names nothing yet** is a local variable when an assignment in this item binds it, otherwise an unknown name ([Function definitions](functions.md#calls-closures) section 3).
- **A parameter with no written type** gives the position its type, inferred from how the parameter is used ([Function definitions](functions.md)):
  - the `n` of `(def (twin n) (n, n + 1))` is `num`;
  - the `u` of `(def (sw2 u) (u, (swap u)))` is the `(num, num)` that `swap` needs;
  - `(swap (u, 3))` gives `u` the type of `swap`'s parameter at that position;
  - when nothing infers it, it is a type variable: `(def (wrap u) (u, 1))` is `(wrap u:a) (a, num)` ([Function definitions](functions.md#params) section 2).

**Tuples given to parameters**

- A position of function type: what is written there (except a function variable, function parameter, text or tuple alone) is read the way a function parameter's argument is read ([Function definitions](functions.md#function-params) section 2.2):
  - one parameter that is not a function: a step that reads the value that function is given. In `(score ((inc * 2), 3) 5)`, position 0 of `fs:(num->num, num)` is the function `inc * 2`;
  - other function types: a function value.
- A position whose type is a type variable or not a function type: one value, as above.
- When the called function's signature is known at read time, this applies at once.
- When the called `def` is in the same group as the body that writes the call, and that parameter has no written type in the head, each position is read by the type inferred for it, as any argument ([Function definitions](functions.md#function-params). Example: `(def (score fs n g) g |> (h:num->num, k) = fs |> ...)` and `(def (again n g) g |> (score (inc, 2) n))` are one group; `fs` is inferred as `(num->num, num)`, and `inc` is a function, the same as when `fs` has a written type.
- A tuple is taken by a parameter, by a variable whose type is written or that is bound before, by a function body whose result is known, and by what a function taken gives. Names on the left side of `(a:num?, y) = (2, 3)` take the positions written on the right the same way.
- A tuple written as the last step of a pipeline in parentheses is taken the same way: `(f (3 |> (id, 1)))` gives `(3, 1)`, its position 0 `num?`.
- Any other tuple is one value: after `t = (2, 1)`, `(f t)` is an error. Where a tuple type is not the type taken but that of a type variable, the tuple is one value too ([Evaluation](evaluation.md#convert) section 3.3).
- What is written at a function-type position is read as a function parameter's argument is: what a step or a constant gives goes through one `@convert` where it needs to, and a function written alone is given as it is. At position 0 of `fs:(num->[num], num)`, write `(id + 0)` or `list.one`, not `id`.

**Errors**

- `position 0 of the tuple takes num; "a" gives text, not a num`: `(f ("a", 1))` where `f` takes `t:(num, num)`.
- `a holds num, so it cannot be bound to text: "a" gives text`: `(a:num, b) = ("a", 1)`.
- `position 0 of the tuple takes num->num; show is a->text`: the step at a function-type position does not fit.
- `position 0 of the tuple takes num->[num]; id is a->a`: `id` at position 0 of `fs:(num->[num], num)`.

</details>

<a id="reading"></a>
## 2. Reading positions

The positions of a tuple are read by a destructuring binding or a `case` branch; there is no indexing.

- Write `(a, b) = t` (section 3) or a branch of `case` such as `(cons (h, t))` ([Sum types, case and type definitions](sums.md#case) section 4).
- There is no way to take a position by index; `tuple.index` is not a name. Where a tag names the positions of the tuple it carries, its value is read by field, `.FIELD`, and changed by field, `(.FIELD = VALUE)` ([Sum types, case and type definitions](sums.md#fields) section 8); a tuple itself has no fields.
- `t` is anything that gives a value: a variable, parameter, tuple, call, or pipeline in parentheses.
- Each name has the type of that position of the tuple, once the type of `t` is known from a written type, a call's signature or a use elsewhere, in any order.

<details>
<summary>Details</summary>

- The results of functions in the same group ([Function definitions](functions.md#redefinition-recursion) section 6) work the same way; the whole group is checked together. Whichever of these is written first (a session reads them together between `:{` and `:}`, [Interactive sessions](repl.md)):

  ```tenon
  :{
  (def (f2 n:num) (if (n > 0) (n, (g2 (n - 1))) (n, 0) n))   # (f2 n:num) (num, num)
  (def (g2 n:num) (a, _) = (f2 n) |> a)                      # g2 gives a number
  :}
  (f2 3)                                                     # (3, 2)
  ```

- So tuples given by polymorphic functions can be read too: after `(def (wrap u) (u, 1))`, the `a` of `(a, b) = (wrap 3)` is a number.
- Taking a parameter apart in a body gives each name the type of that position of the parameter: `(def (sw t:(num, text)) (a, b) = t |> b)` is `(sw t:(num, text)) text`.
- List elements, by contrast, are read with the builtin function `(index i l)` (module `std.list`); the index is any expression, and it gives `a?`.

</details>

<a id="binding"></a>
## 3. Binding and destructuring binding

A tuple can be bound to one name, or taken apart into one name per position.

- `t = (1, u)` binds a value variable like any other ([Variables and scope](variables.md#locals) section 5): it stores the tuple, and the check settles its type, however the right side is written. `t = (wrap 3)` and `t = ((wrap 3) |> id)` are both variables of the tuple `(num, num)`.
- A variable has one type, and a tuple assigned to one that has a type goes there as to a parameter: the positions of one written there are converted, those of another are not ([Variables and scope](variables.md#locals) section 5).
- **Destructuring binding** `(r, n) = t` gives a name to each position at once; each name is a value variable of that position's type.
- The type of any of the names may be written, and is checked against its position: `(a:num, b) = t` ([Variables and scope](variables.md#typed-names) section 8). It also reads the position where `t` is a tuple written out: `(h:num->num, k) = ((id * 2), 3)`.
- A position that is a function needs its function type written and is bound as a function variable: `(h:num->num, k) = fs`. Parts of it can be left to the check: `(h:_->_, k) = fs` ([Lexical structure and syntax](syntax.md#inferred-parts) section 4).
- A position that is a tuple itself can be taken apart in place: `((a, b), c) = t`, to any depth.
- The left side writes only names, with or without types, `_` and tuples of them, which every value of the type fits. A pattern with a tag is for `case` ([Sum types, case and type definitions](sums.md#case) section 4).
- `_` in place of a name binds nothing for that position, which then needs no type: `(a, _) = t`, `(n, _) = (1, inc)` ([Lexical structure and syntax](syntax.md#call-or-group) section 6).

<details>
<summary>Details</summary>

**Destructuring binding**

- It says that `t` is a tuple with as many positions as names. When the type of `t` is not yet settled (a parameter with no written type), the check makes it a tuple of that many positions.
- Each position's type is inferred, like other types, from the types written and how the names are used; one that cannot be inferred is a type variable:

  ```tenon
  (def (f fs) (h:num->num, k) = fs |> k)     # (f fs:(num->num, a)) a
  (def (run fs) (h:_->_, k) = fs |> (h k))   # (run fs:(a->b, a)) b
  (def (sw fs) (a, b) = fs |> (b, a))        # (sw fs:(a, b)) (b, a)
  ```

**Errors**

- `t holds (num, num), so it cannot be bound to num: 3 gives num`: `t = (1, 2) |> t = 3`.
- `position 0 of fs gives num->num, a function value: a variable holds one where a function type is written for it, as in (h:num->num, k) = fs`: a function position bound without a function type. A part of the type that is a type variable is written `_`: `(h:num->_, k)`.
- `(a, b) = (1, 2, 3) binds 2 names, but (1, 2, 3) is (num, num, num), which has 3 positions`: the number of names and positions differ.
- `g holds text, so it cannot be bound to num: 1 gives num`: a name already holds another type.
- `a holds num; position 0 of t gives text`: `t = ("a", 1) |> (a:num, b) = t`.
- In a tuple in a tuple the position is written from the inside: `position 1 of position 0 of t gives num->num, ...`; `(a, b) = ... takes a tuple, ...; position 0 of t is num` (`((a, b), c) = t` for a `t:(num, num)`).
- `a is written twice in ((a, b), a) = ...`
- `_:num in (a, _:num) = ...: _ binds nothing, so no type is written for it`

</details>

<a id="functions"></a>
## 4. Tuples as parameters, results and in pipelines

Tuples are values like any other: parameters, results and the values passed between steps may be tuples.

- **Parameters**: write the type, `t:(num, num)`, or let it be inferred from use.
- **Results**: when a body is a tuple (or ends with one), the function returns a tuple: `(def (mk n) (n + 1, n))` is `(mk n:num) (num, num)`.
- **Passing between steps** ([Evaluation](evaluation.md#passing) sections 2 and 7 say how tuples pass and which steps take them): a call that takes the tuple takes it directly as its last parameter, like a function value ([Evaluation](evaluation.md#partial) section 8): `p |> (pair 3) |> fst` with `(def (fst t:([num], num)) (g, n) = t |> g)`, `(mk 2) |> swap |> sum`, `(def (f a) (mk a) |> (print a) |> swap)`.
- A pipeline gives a tuple when it ends with a step that gives one (or only steps that pass it on unchanged follow): top-level statements, function bodies, `t = (... |> (mk 3))`.
- Where a list is needed, the tuple becomes the list holding only it, through `@convert one` ([Evaluation](evaluation.md#convert) section 3.3).

<details>
<summary>Examples</summary>

```tenon
(def (mk n) (n + 1, n))
(def (swap t:(num, num)) (a, b) = t |> (b, a))
(def (sum t:(num, num)) (a, b) = t |> a + b)
(mk 2) |> swap                          # (2, 3)
(mk 2) |> swap |> sum                   # 5
(mk 8) |> (print "x")                   # writes x, gives (9, 8)

(def (pair n:num g:[num]) (g, n))
(def (fst t:([num], num)) (g, n) = t |> g)
[7] |> (pair 3)                         # ([7], 3): the list fills pair's last parameter
[7] |> (pair 3) |> fst                  # [7]

(def (all_of l:[(num, num)]) l)
(mk 1) |> all_of                        # [(2, 1)]: the tuple becomes a list through @convert one
```

</details>

<details>
<summary>Details</summary>

**Parameters**

- Inferred from use:
  - passed to a parameter that needs a tuple, it has that parameter's type: `(def (swap2 u) (swap u))` infers `u:(num, num)`;
  - taken apart, it is a tuple of that many positions (section 3).
- Inference works as usual ([Function definitions](functions.md#params) section 2): tuple types unify position by position, and unsettled positions are type variables.
- Tuple parameters are like other value parameters ([Function definitions](functions.md#value-params) section 2.1); `@inline` functions may have them too.

**Results**

- Without `@inline` the call is one run; with `@inline` it gives the tuple in the run at the call site.
- The last parameter is filled in by the call as usual: `(def (pair n:num g:[num]) (g, n))` is `(pair n:num g:[num]) ([num], num)` (without `n:num`, `n` is a type variable), and `p |> (pair 3)` is `(pair 3 p)`.

**Passing between steps**

- When other parameters are left out too, the tuple is to fill all of them together ([Evaluation](evaluation.md#partial) section 8): after `(def (mix a:num b:num t:(num, num)) a)`, `(3, (1, 2)) |> (mix 5)` gives 5, and `(1, 2) |> (mix 5)` is an error, `mix takes (b:num, t:(num, num)); here it gets (num, num): (mix a:num b:num t:(num, num)) num`.
- In the arguments and right sides of steps that pass a tuple on unchanged (`print`, `assert`, assignment), a call that does not write its last parameter gets the tuple and takes it by the junction rules. When it does not fit, it is an error: `p |> (pair 3) |> (print inc)` reports `inc takes n:num; here it gets ([num], num): (inc n:num) num`.
- Parentheses are not special: a pipeline in parentheses that gives a tuple is a tuple too, wherever it is written: `(a, b) = ((mk 8) |> (print "x"))`, `t = ((mk 1) |> k = 7)`, `((1, 2) |> (print "a"))`.
- A printed program writes such pipelines as written: `(mk a) |> (print a) |> swap`.

</details>

<a id="printing"></a>
## 5. Printing

`print` writes a tuple as `(v1, v2, ...)`, each value as `print` writes it.

```tenon
(print (1, [2], "a"))              # writes (1, [2], a)
```

- A list inside is written `[a, b, ...]`.
- A tuple that holds a function value cannot be written out ([Traits and impls](traits.md#builtin-traits) section 7).
- A program's result may be a tuple.
