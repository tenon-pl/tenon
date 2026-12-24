# Function definitions

See also: [Evaluation](evaluation.md) for how calls get values from the previous step; [Variables and scope](variables.md); [Traits and impls](traits.md); [Tuples](tuples.md).

`def` defines a function with parameters, called just like a builtin function. Its signature is inferred from the body and is not written, and it can be polymorphic (section 2).

The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2 and the lines below. The signature is written after `#`, as in the comment before a `def` when a program is printed:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (sq n:num) n * n)                        # (sq n:num) num
(def (add k:num n:num) n + k)                 # (add k:num n:num) num
(def (grow g:[num]) g |> (union id id))        # (grow g:[num]) [num]: the list joined with itself
(def (head l:[num]) (else 0 (index 0 l)))     # (head l:[num]) num: the first element, 0 when the list is empty
xs = [3, 5]                                   # [3, 5]
```

<a id="def"></a>
## 1. How to write def, the body, and functions with no result

A `def` is a top-level item that gives a name, parameters and a body; these are its forms:

```text
(def (NAME PARAM ...) BODY)                    # a call is a run (section 4)
(def (NAME PARAM ...))                         # no body: a function with no result
(def (NAME PARAM ... g) g |> BODY)              # last parameter g: filled by the previous step's output when left out
(def @inline (NAME PARAM ...) BODY)            # opens no run; executes in the run at the call site (section 4)
(def @junction (NAME step x) BODY)             # junction definition: the next step step and the value x that flows in (section 10)
(def @convert (NAME x) BODY)                   # conversion definition: converts x to another type (section 10)
(def (OP a b) BODY)                            # an operator's function, after (infix ... OP): written infix a OP b
(def @prefix (OP a) BODY)                      # after (prefix ... OP): written before its operand, OP a
```

- `def` is a top-level item of the source text ([Programs](program.md#program) section 1), not a step in a pipeline; later items can use the name it defines. Attributes are written before `(NAME ...)`, in any order.
- A `def` whose name is an operator name defines an operator, and its module's declaration says which: without `@prefix` it needs an `(infix ...)` of the operator, is written infix, `a OP b`, and takes exactly two parameters; with `@prefix` it needs a `(prefix ...)`, is written before its operand, `OP a`, and takes exactly one parameter. The declaration is written before the `def` in its module ([Lexical structure and syntax](syntax.md#fixity) section 7); without it the `def` is an error.
- There is only one kind of `BODY`: a pipeline. The type its last step gives is the function's return type (section 5), inferred by the check, not from how it is written: a list, an element, `X?`, a number, text...
- The parameters are what the head writes. The body starts with no previous step's output, unless it starts with a parameter. A function that starts from the previous step's output writes it as the last parameter: `(def (twice g) g |> grow |> grow)`.
- When the body starts with the last parameter alone (with or without a type), a call that leaves it out binds it to the previous step's output: `(f x)` in `a |> (f x)` is `(f x a)`; a full call gives the written value ([Evaluation](evaluation.md#missing-args) section 1).
- An operator has no last parameter, whatever its body is: its declaration alone decides that, and a call writes every operand. Where its body starts with one of its operands alone, written of no type or of a value type, that operand is a value and the body starts from it: after `(infix left 5 ~~)` and `(def (~~ a b) b)`, `1 ~~ 2` gives `2`.
- A function has no result when nothing is written after the head (`(def (f x))`), or none of the body's steps gives a value, in parentheses and in the branches of a `case` too: `(def (say x:num) (print "v" x))`. A call works like a step with no value ([Evaluation](evaluation.md#passing) section 2): `1 |> (say 5)` writes `v 5` and passes `1` on.

<details>
<summary>Examples</summary>

```tenon
(def (twice g) g |> grow |> grow)
xs |> twice                  # [3, 5, 3, 5, 3, 5, 3, 5]: g is the previous step's output
(twice xs)                   # [3, 5, 3, 5, 3, 5, 3, 5]: g is written
xs |> head |> (add 10)       # 13: (add 10) is (add 10 3)
(def (say x:num) (print "v" x))
1 |> (say 5)                 # writes v 5, gives 1
```

</details>

<details>
<summary>Details</summary>

**Functions with an operator name**

- One module can have an infix function and a `@prefix` function with the same name; they are two functions: after `(infix left 5 ~~)` and `(prefix 7 ~~)`, `(def (~~ a b) a - b)` and `(def @prefix (~~ a) a + 100)`.
- `@prefix` is written only on a `def` with an operator name. It can go with `@inline`, not with `@junction` or `@convert`. `extern` and trait methods also write `@prefix`.
- The declaration a `def` needs is one of the module of the function it defines: `(def (m.+. a b) ...)`, which redefines module `m`'s `+.`, follows `m`'s declaration; a declaration of another module seen here declares that module's operators only. Every `def` with an operator name needs it, `@inline` and `@junction` ones too; the `def`s of an `impl` take their shape from the trait's method instead ([Traits and impls](traits.md#impl) section 2).
- A `@junction` or `@convert` def is called by no name, so it is no operator. A `@junction` def may have an operator name, after its `(infix ...)`, and the value that flows in is still its last parameter. The name of a `@convert` def, which takes one parameter and is never `@prefix`, is no operator name, declared or not.
- Using it needs a visible declaration ([Lexical structure and syntax](syntax.md#fixity) section 7). The signature carries `@prefix` as written: `@prefix (~~ a:num) num`.

**Functions with no result**

- `(def (check n:num) (assert (n > 0) "n is 0"))` has no result too. A top-level `(say 5)` writes `v 5` and has no value.
- This matches `(extern (print x:a...) where a: show)`: nothing follows the head. `extern` writes the result type there; `def` writes the body there.
- It does not gain a parameter: the signature writes only the head, `(say x:num)`, with no added last parameter and no result type.
- When an earlier step of the body gives a value and the last one is `print`, the body gives that value: `(def (f g) g |> grow |> (print "a"))` gives `[num]`.

**The body**

- `g |> grow |> head` gives a number. `g |> sq`, when `g` is a list, runs on each element through `map` and gives `[num]`, as at the top level ([Evaluation](evaluation.md#junctions) section 3).
- A pipeline of one step is the same, whether an operator expression, a literal or a call:

  ```tenon
  (def (k3 g) g |> sq)          # (k3 g:num) num
  (def (f g) (index 0 g))       # (f g:[a]) a?
  (def (f1 n) n + 1)            # (f1 n:num) num
  (def (q) "x + 1")             # (q) text
  (def (fv) (list.one 3))       # (fv) [num]
  ```

- Every call without `@inline` is its own run, whatever it returns.
- A call gives one value and is written where such a value is wanted: after `(def (q) "x + 1")`, `(assert 1 q)`, `q |> (assert 1)`, `(print q)`.

**The parameters are what the head writes**

- The body is not exposed to the caller or the pipeline, and parameters are not inferred from what the body lacks.
- A call at the start of the body that leaves out its last parameter is a function value ([Evaluation](evaluation.md#bare-names) section 4); if it does not fit where it stands, that is a type error. `(def (under k) sq <= k)` is one; write `(def (under k t) (sq t) <= k)` or `(def (under k t) t |> sq <= k)`.
- This rule is about functions (`def` without `@inline`). The body of an `@inline` `def` is put where it is called, and is the only place where a body is exposed (section 4).

**The last parameter**

- When the body starts with the last parameter alone:
  - with no written type, its type is inferred from the step that receives it, by the junction rules ([Evaluation](evaluation.md#junctions) section 3); when the last parameter of the receiving function is a type variable, it is a type variable too:

    ```tenon
    (def (f p:[num]->[num] g) g |> p |> grow)   # (f p:[num]->[num] g:[num]) [num]
    (def (h g) g |> sq)                         # (h g:num) num
    (def (kk g) g)                              # (kk g:a) a
    ```

  - steps that only pass the received value on (assignments, `print`, `assert`, functions with no result) do not count as receiving it; look at the step after;
  - when the type inferred is a function type, it is a function parameter, and an argument written for it is read as section 2.2 says: after `(def (tk g:num->num) (g 1))` and `(def (k g) g |> tk)`, `k` is `(k g:num->num) num` and `5 |> (k inc)` gives it the function `inc`, as `5 |> (tk inc)` does. A call that leaves it out takes a function value from the step before: `inc |> k`. Being the value the body starts from, it is a function value there: an assignment in the argument lands on its copy of the variable (section 8);
  - a function whose last parameter is `num`, given a list, runs on each element through `map`: `xs |> h` gives `[9, 25]`.
- The same holds when the last parameter is inferred from use (`(list.index 0 g)`, `(p g)`) and the body is an expression that reads it: `(def (twice p g) (p (p g)))` is `(twice p:a->a g:a) a`.
- **When the body does not start with the last parameter alone** (it starts with a value, an expression or another call; values include numbers, text and value parameters), the last parameter, whatever its type, is filled by the call as usual, and the body starts with no previous step's output. `(def (double n:num) n * 2)` written in full is `(double 3)`; written after `|>` it takes the number the step before gives: `xs |> head |> double` gives 6 ([Evaluation](evaluation.md#missing-args) sections 1 and 2).

**When names are resolved**

- Names in the body are resolved when the definition is read.
- An `@inline` function can only be used after its definition and uses the definition at that time; redefining it later does not change bodies already read that use it.
- A `def` without `@inline` can be called before it is defined; the call takes the last definition of the name at run time (section 6), so `def`s can call each other.

**Printing**

- When a program is printed, a `def` is written as written, and the comment line before it is its signature: `# (twice p:a->a g:a) a`.
- Parameter types without type variables are written (`n:num`, `s:text`, `p:[num]->[num]`, `r:[num]`); those with type variables are not, since a program cannot write type variables and reading it back infers the same signature again. A type the head writes with `_` is written as it is there. So reading it back changes nothing: the check holds the rule of section 2.3 for these types too.
- An `@inline` `def` has a signature inferred as that of any other `def`, which its comment prints after the attribute, with the value at the call as a last parameter `g` where its body reads it (section 4): `# @inline (lim n:num p:[num]->[num] g:[num]) [num]`.
- A function argument written as an operator expression or a pipeline is printed in parentheses, for builtin functions and `def`s alike: after `(def (on p:num->num n:num) n |> p)`, `(filter id > 2)` and `(on id + 1)` are printed `(filter (id > 2))` and `(on (id + 1))`; `(on (sq |> sq))` stays as written.

**Errors**

- `unknown attribute`: an attribute other than those above.
- `def (^^ a b): no (infix ...) of module program declares ^^ before it; a function with an operator name needs one` (`(prefix ...)` for `@prefix`); where only the other kind is declared and it takes the operands written, it ends `; it is declared prefix: write @prefix` or `; it is declared infix: write it without @prefix`
- `def (^^ a): an infix operator takes two operands; one written before its operand is @prefix`; `a prefix operator takes one operand`
- `def @prefix (neg ...): only an operator's name is written before its operand`
- `def @convert (^^ ...): a @convert def is no operator, so its name is letters, digits and _`
- `say gives no value, where id takes x:a`: a function with no result written where a value is wanted.
- `def (under k): <= needs a value; sq is num->num (the body starts with no previous output)`

</details>

<a id="params"></a>
## 2. Parameters: value parameters and function parameters

Parameters come in two kinds by type, the same for builtin functions and `def`:

| kind | type | argument | at the call |
|---|---|---|---|
| **value parameter** | any type that is not a function type: `num`, `text`, foreign types the host registers, lists `[X]`, `X?`, tuples, type variables | any form that gives a value of this type (2.1) | evaluated once at the call site, passed by value |
| **function parameter** | function types `A->B`, `A->B->C`... | a function value, or a step written there (2.2) | not evaluated; a closure that runs each time it is called (section 3) |

- The kind depends only on the type: whether a parameter has a function type.
- Value parameters do not differ from each other: numbers, text, lists, foreign values and tuples are all the same in how they are written, when they are evaluated, how they are read in the body, and whether they can be written in an `@inline` function.
- Function parameters do not differ from each other either; they are not split by whether the result is a number or text.

<a id="value-params"></a>
### 2.1 Value parameters

A value parameter gets one value, evaluated once at the call site.

- The argument is one term, read like the right side of an assignment ([Variables and scope](variables.md#assignment-rhs) section 6): a number, a string, a name (a variable, a value parameter, a global variable, a function with no parameters such as `inf`, `empty`), a tuple `(a, b)`, a call in parentheses, a pipeline or an expression.
- It is evaluated once at the call site, before the body runs, left to right in the written order. Calls inside it that leave out the last parameter are filled by the output of the step before this step ([Evaluation](evaluation.md#missing-args) section 1).
- A written argument does not pass through a junction; the value goes to the parameter as is. When the types do not match, it passes through at most one `@convert` ([Evaluation](evaluation.md#convert) section 3.3; `one` makes a value into a list holding only it). It is not called element by element: a list given where an element is wanted is an error.
- In the body a value parameter is a read-only value, read like a value variable ([Variables and scope](variables.md#locals) section 5): `(sq t)`, `n + 1`; `r` written alone gives its value; passed to a function it is the same as the written argument. It cannot be assigned.

<details>
<summary>Details</summary>

**How to write**

- An operator expression is one term: `(f sq / 2)` is `(f (sq / 2))`.
- A function name written alone follows [Evaluation](evaluation.md#bare-names) section 4: when only the last parameter is missing, it is filled by the previous step's output and evaluated. The `r` of `(hold grow)` is the previous step's output through `grow`.
- A name that is not a variable, function or definition follows section 3: it is a local variable when an assignment in this item binds it, otherwise an unknown name.
- An assignment is not a value.

**Evaluation**

- When a call is made for each element through a junction such as `map`, each element is one call; the arguments are evaluated once each and read that element.
- An argument is a scope, like the right side of an assignment: a global variable bound inside it stays bound until the end of the argument. Local variables belong to the enclosing run as usual ([Variables and scope](variables.md#locals) section 5).

**In the body**

- Called functions do not see it.
- Text cannot be joined into a variable name: pass the value of the variable you want as an argument.
- Whatever later steps in the body change, a value parameter does not change: `(def (f n g:[num]) g |> sq |> (any (id == n)))` called as `xs |> (f head)` has `n` equal to 3, the first element of the previous step's output at the call, and gives 0 (the first element after `sq` is 9).

**Errors**

- `an assignment is a step; compare with ==`: `(index n = 3 xs)`.
- `f takes r:[text]; 3 gives num`: `(f 3)` after `(def (f r:[text]) r)`; the error writes both sides.

</details>

<a id="function-params"></a>
### 2.2 Function parameters

A function parameter gets a function value, which runs each time it is called.

- The argument is one term. A function name alone (a builtin function, a `def`), a function variable, or a function parameter gives that function value.

<a id="three-cases"></a>

- Any other form (a call, a pipeline in parentheses, `case`, an expression, a constant) is read by what it lacks and what it gives. For a parameter of type `A->R`, of one parameter that is no function, whatever `R` is:
  1. **A call in it lacks its last parameter**: it is the body of a function, and those calls read the `A` value this function is given, whatever type `A` is: `(filter (sq <= 20))`, `(ap (add 1))`. It runs each time the function is called. A step that does not take the value it reads is an error, as everywhere ([Evaluation](evaluation.md#passing) section 2).
  2. **It lacks nothing and gives a function value**: it is evaluated once where it is written, like any argument, and the function it gives is passed: `(ap (mk 2))` after `(def (mk n:num) (add n))`. That function is to be of type `A->R`, or one of several parameters that goes there [as below](#several-lacking). One of another type is an error, also where `R` is the type of that function: a function given is never a constant. For a function that gives `(mk 2)` whatever it is given, write a `def`: `(def (mk2 x) (mk 2))`.
  3. **It lacks nothing and gives a value that is no function**: it is the constant function of that value, evaluated each time the function is called, as a body is: `(ap 4)`.
- For any other function type (several parameters, or a parameter that is a function) the first two are the same: a call with parameters left out gives the function value of the remaining parameters ([Evaluation](evaluation.md#partial) section 8), and what lacks nothing is evaluated once and its function passed. There are no constant functions of these types: anything else is an error.
<a id="several-lacking"></a>

- **A function that lacks several parameters, for `A->R`**: a function alone, or a call with some arguments written (`add`, `(add3 1)`), where the function is named, or a function variable or a function parameter holds it (`g`, `(g 1)`); so too the function of several parameters that what lacks nothing gives, such as `(two 1)` after `(def (two a:num) (add3 a))`. How it is read is decided by the type `A`:
  1. The `A` value can fill all the parameters it lacks, as a tuple of them: it does. After `(def (add k:num n:num) n + k)` and `(def (ap f x) (f x))`, `(ap add (1, 2))` is 3. A call with arguments written takes the value through a junction, as any step does: `(ap (add3 1) (list.one (2, 3)))` runs on each element.
  2. Otherwise, where `A` is the type of the first parameter it lacks and `R` can be a function, it is the function itself, by its first parameter: it gives the function of its other parameters, which is `R`. `(ap add 1)` is the `num->num` that adds 1, and `(ap add3 1)` a `num->num->num`. The arguments written read no value, as in any function value: `(ap (add3 (inc 4)) 2)` is the `num->num` of `(add3 5 2)`. Where an argument written has a call that lacks its last parameter, the whole is a body by [the first of the three cases](#three-cases), not this function: in `(ap (add3 inc) 2)`, `inc` reads the 2 and `add3` is given it for `b` and `c`, an error: `add3 takes (b:num, c:num); here it gets a num: (add3 a:num b:num c:num) num`.
  3. Otherwise it is an error: `(filter under)` on a `[num]`, where `R` is `num`, and `(ap add "a")`.
  - It waits until the other uses tell `A`, so neither the order of the arguments nor what is checked first counts: `(def (pa x f) (f x))` and `(pa 1 add)` gives the same function. What takes the value elsewhere tells it too: in `(def (f x) (tk (ap add x)) + (inc x))`, `x` is a `num`. Where nothing in the `def` tells `A`, it is an error that asks for it, since the two readings differ: write `(def (f x:(num, num)) (ap add x))` or `(def (f x:num) (ap add x))`.
  - After `g:num->num->num = add`, `(ap g (1, 2))` is 3 and `(ap g 1)` is the function that adds 1; `(def (by f:num->num->num x) (ap f x))` is an error that asks for the type of `x`, as with `add`.
  - How many parameters a variable or a parameter lacks is told by its type. A parameter without a written type that is called has the parameters written there ([section 2.3](#untyped-params)), so `(f 1)` lacks none. One written alone waits for its other uses, wherever they are: after `(def (t2 g:num->num->num) (g 1 2))`, the `f` of `(def (a f) (t2 f) + (ap f (1, 2)))` and of `(def (a f) (ap f (1, 2)) + (t2 f))` takes two, and both calls of `ap` give it the tuple.
  - Where nothing tells, a function alone has one parameter: `(def (f1 f x) (ap f x))` is `(f1 f:a->b x:a) b`. This is settled before a value whose type nothing tells is an error.
- So `(ap ("a" |> inc))` passes no function `inc`: `inc` gets a text, which is an error. To give a function after a value, write it where a function is taken: `5 |> (ap inc)`. `(def (fn_of g:_->_) g)` gives any function as it is, as in a branch that gives the one its tag carries: `(case (some f:num->num) (fn_of f) none inc o)`, where `f` alone would read what the tag carries.
- These are the rules of every place where a function is taken: parameters of every called function, function variables (`f:num->num = (mk 2)`), positions of tuples, values of tags, operands.
- Calls are `(f x)` or `x |> f`, the same in expressions and steps. The written arguments go to `f`'s parameter types as is or through one `@convert`: `(def (ap f:num->num t:num) (f t) + 0)`. It is a closure: see section 3.

<details>
<summary>Examples</summary>

```tenon
xs |> (filter (sq <= 20))    # [3]: sq reads each element filter tests
(def (ap f:num->num t:num) (f t) + 0)
(ap (add 1) 4)               # 5: (add 1) is a function value
(ap 4 1)                     # 4: a constant function
(def (mk n:num) (print "mk") |> (add n))
(ap (mk 2) 4)                # writes mk, gives 6: (mk 2) is evaluated once, and the function it gives is passed
```

</details>

<details>
<summary>Details</summary>

**Passing on**

- A function parameter passed on is its argument itself, with the same number; passing it on does not add a depth level (also when passed down unchanged level by level in recursion).

**Value or function: how a position is read**

Whether a position is a value or a function is decided by the called function's parameter type there, before the run, with the same rule for every called function (builtin functions, `def`s defined earlier, `def`s in the same group):

| parameter type | the argument is read as |
|---|---|
| not a function type (a type variable is not one) | a value (2.1) |
| a function type with one parameter that is not a function | the body of a function that reads the value given to it, the function it gives, or a constant (the three cases above), whatever the result type |
| any other function type | a function value (2.2) |

- A step that reads that value is read as a step whether its result is a number, text, a list or any other type; an operator expression is a step too.
- Whether a function value fits that function type is up to the check (error below).
- Which of the three cases holds is decided before the run. Whether a call lacks a parameter is read from how it is written. Whether what lacks nothing gives the function taken is told by the types:
  - A type still unknown waits for the other uses to decide it, like a junction ([Evaluation](evaluation.md#pending-types) section 3.5).
  - A parameter with no written type, written alone, is the function taken when nothing else tells its type; any other form whose type nothing tells is a constant. After `(def (kk g) g)` and `(def (tk g:num->num) (g 1))`, `(def (f x) (tk x))` is `(f x:num->num) num`, and `(def (g x) (tk (kk x)))` is `(g x:num) num`. So a parameter alone in a branch of `if` is a function; for a branch that gives it as a value, write `x:_` for the parameter, or `(id x)` in the branch.
  - A parameter written `x:_` is a value here too, whatever its type comes out as: `(def (f x:_) (tk x))` is `(f x:num) num`. So `(def (again x:_ f n) (if (n == 0) x (again (f x) f (n - 1)) 0))` is `(again x:a f:a->a n:num) a`, and `(again 1 (id * 2) 5)` is 32. Where its type comes out as a function type, it gives the function it holds, as any value does.
  - A function it gives decides a type variable or a `_` in `A->R`: `(list.map (mk 2) xs)` calls `(mk 2)` on each element, and `(if c (mk 2) (mk 3) x)` calls the one chosen on `x`. A `num->(num->num)` is an `A->R` too, its `R` a `num->num`: after `(def (deep a:num) mk)`, `(ap (deep 1) 9)` is the `num->num` that adds 9.
  - Other uses do not change which case it is: in `(if c mk (mk 2) x)`, `mk` makes `R` a `num->num`, and `(mk 2)` is an error there, a `num->num` where a `num->num->num` is taken.
  - There is no conversion between function types. A value that is no function goes to `R` as it is or through one `@convert`.
- An argument that gives the function passed is evaluated in the order written with the value arguments, its `print` and its assignments where a value argument's would be. For a `@tail` parameter (the branches of `if`) it is evaluated only where the branch runs, once.
- The rule is the same where the called `def` is in the same group as the body containing the call (section 6), and where the called function is a parameter with no written type: the type of that parameter is decided together with the body, and the argument is read by it. When nothing decides it, an argument that the two readings make differ is an error, and any other is a value ([Evaluation](evaluation.md#pending-types) section 3.5).
- When a written tuple goes to a parameter of tuple type, each of its positions is read the same way by the parameter type at that position ([Tuples](tuples.md#syntax) section 1).
- A parameter whose type is a type variable is a value parameter (section 2.3). In a group, what any of its bodies tells counts:

  ```tenon
  :{
  (def (a n g) g |> (if (n > 0) (b grow (n - 1)) id))
  (def (b p n g) g |> p |> (a n))
  :}
  xs |> (a 2)                                    # [3, 5, 3, 5, 3, 5, 3, 5]: 8 elements
  ```

  - Whichever is written first, the body of `b` tells that `p` is `[num]->[num]`, so `grow` is a function value.
  - When no body tells what `p` is, `grow` after a step that gives a value is an error: `nothing tells whether b takes a value or a function, and grow is read in another way for each: write p:TYPE in def (b p n g)`.

**Errors**

- `use4 takes f:num->[num]->([num]->[num])->[num]; h is num->[num]->(([num]->[num])->[num]->[num])`: `(use4 h xs)` after `(def (use4 f:num->[num]->([num]->[num])->[num] g:[num]) (f 1 g grow))`.

</details>

<a id="untyped-params"></a>
### 2.3 Parameters with no written type: inferring the kind and the type

A parameter with no written type gets its kind from its type, which the check infers from its uses.

- **The kind is decided by the type, the type by the uses.** It is a function parameter when written in step position reading the previous step's output (`g |> p`), called with arguments (`(p x)`), or passed to another function's function parameter, and also when the value it gives goes where a function is taken: `h` in `(kk h) |> tk`, where `(def (kk g) g)` and `tk` takes `g:num->num`. Otherwise it is a value parameter. Where it is written alone where a function of one parameter is taken and also goes where a type that is no function is taken, it is a value of that type, and the function that always gives it where the function is taken ([Evaluation](evaluation.md#pending-types) section 3.5).
- **A call gives it its number of parameters.** `(f a b)` has the two written and `x |> f` one, whatever the other uses are, also where `_`s are written for it. A use that needs another number is an error: in `(def (u f) (f 1) + (t2 f))`, with `t2` of section 2.2, `f is called with 1 argument and goes where num->num->num is taken: write f:TYPE`. With `f:num->num->num` written, `(f 1)` is the function of the other parameter. So writing the type the check gives never changes how such a call is read.
- Passed to a value parameter, or written where any other value is, it gives what it holds. All its uses, as a value and as a function, must agree on one type. Written alone as a step with no previous step's output to read, it is a value too: the `x` of `(def (f x) (inc (x |> inc)))` is a `num`.
- **Writing the types the check finds for all the parameters together changes nothing in how a program is read**: those of every function of a group of `def`s that call each other, with their type variables left to the check. Where they would change it, the program without them is an error that asks for the types. A name without a type written alone is a value, and one with a function type written reads the value before it, so this shows where a parameter turns out to be a function (the examples are below):
  - read as a value after a step that gives one, where it would be called on that value; in an `@inline` body the value at the call is such a value too (section 4);
  - in an argument that would then be the body of a function and not a value;
  - and for any type, where a junction told it and would have had a choice with it known ([Evaluation](evaluation.md#pending-types) section 3.5).
- The rule is for all of them written together. With only some written, the others may be found of other types: a type that nothing else tells is that of the place a value goes to or of the value given there (the same section), and a type written tells it sooner. With the `@convert` that makes a value the some of it ([Evaluation](evaluation.md#convert) section 3.3):

  ```tenon
  (def (g x y) (g (opt.some 1) 2) + (g y 3))           # (g x:num? y:num) a where a: plus
  (def (g x:num? y:num) (g (opt.some 1) 2) + (g y 3))   # the same
  (def (g2 x:num? y) (g2 (opt.some 1) 2) + (g2 y 3))    # (g2 x:num? y:num?) a where a: plus
  ```

- The check also holds the rule for the types a printed program writes (section 1): of the functions that are no `@inline`, `@junction` or `@convert`, the types found without type variables for the parameters with none written. Where writing only those would change how a program is read, it is an error as above.
- **The type is decided by the check**, inferred from the body only: call sites are not looked at, and there is no default type. All uses in the body are solved together: passed to `sq` it is `num`; `(def (f n) n + 1)` is `(f n:num) num`.
- Types still not fixed after the body is checked become type variables of the signature, written `a b c ...` in order of appearance, skipping the names of visible types ([Lexical structure and syntax](syntax.md#types) section 4). The function is polymorphic, and each call site instantiates it on its own. Programs do not write type variables.
- A part of a written type can be left to the check with `_` ([Lexical structure and syntax](syntax.md#inferred-parts) section 4): `p:_->_` is a function of one parameter, `x:_` a value, whatever their types come out as, also alone where a function is taken (section 2.2) and after a step that gives a value. `(def (ap p:_->_ x:_) (p x))` is `(ap p:a->b x:a) b`.
- Types can be written: `n:num`, `s:text`, `r:[num]`, `p:[num]->[num]` (the full list is below; how types are written: [Lexical structure and syntax](syntax.md#types) section 4). A written type is the parameter's type, and uses must still fit it.
- Parameters are visible only in the body (lexical binding), take no part in global variable lookup, and cannot be assigned.

<details>
<summary>Examples</summary>

```tenon
(def (f n) n + 1)            # (f n:num) num
(def (ap p g) g |> p)        # (ap p:a->b g:a) b: p is in step position, so it is a function
(def (both x y) (x, y))      # (both x:a y:b) (a, b): nothing fixes the types
(def (add2 m n) m + n)       # (add2 m:a n:a) a where a: plus
(def (sub2 m n) m - n)       # (sub2 m:a n:a) a where a: arith
(ap sq 4)                    # 16
(both 1 "a")                 # (1, a)
(add2 "a" "b")               # "ab": texts have plus
(sub2 "a" "b")               # error: sub2: text has no arith
```

</details>

<details>
<summary>Details</summary>

**The kind**

- A parameter passed to another function's function parameter, when that function is in the same group and that parameter has no written type, follows that parameter's inferred type (end of section 2.2).
- Value parameter uses: an operator's operand, passed to a value parameter, alone as a value, alone on the right side of an assignment, on the right side of a global variable assignment, as a tuple position. `(def (f g) x = g |> x)` is `(f g:a) a`. Its type is given by the check, not fixed at read time.

**The type**

- A value parameter is like a value variable, its type decided by junctions:
  - passed to `assert`'s `msg` it is `text`;
  - passed to methods such as the operators `+` and `<`, it has the other operand's type;
  - when nothing fixes it, the signature carries a constraint: `(def (add m n) m + n)` is `(add m:a n:a) a where a: plus`, and `(def (sub m n) m - n)` is `(sub m:a n:a) a where a: arith`.
- Passed as an argument to another function's function parameter, it has that parameter's type: `f` in `(list.map f l)` is `a->b`, `c` in `(filter c)` is `a->num`, `h` in `(use4 h xs)` is `num->[num]->([num]->[num])->[num]`.
- Written in step position it is a function: its last parameter is the type of the value the step before gives, and its result is the type the next step wants.
- A field read or changed of it, `(.name a)` or `a |> (.age = 1)`, says that it is of a type that has the field. Where several have it, its other uses tell which ([Sum types, case and type definitions](sums.md#fields) section 8).
- The last parameter's type is the type the step that receives it wants, by the junction rules (section 1).
- When the choice of junction depends on a parameter type not yet fixed, it waits for other uses to fix it. In the end the definition must fix it uniquely; otherwise it is an error asking for a type to be written ([Evaluation](evaluation.md#pending-types) section 3.5).

**Generalizing**

- The results and parameters of parameters called with arguments are generalized the same way (section 8):

  ```tenon
  (def (f3 p r g) g |> p |> r)          # (f3 p:a->b r:b->c g:a) c
  (def (kk g) g)                        # (kk g:a) a
  cap = 0
  (def (f2 n p g) g |> cap = n |> p)    # (f2 n:num p:a->b g:a) b
  (def (ap f) (f 1))                    # (ap f:num->a) a
  ```

- When a trait method is called on a type variable of the signature (directly or through another function with constraints), the signature carries the constraint: `(def (show_it x) (pretty x))` is `(show_it x:a) text where a: pretty` ([Traits and impls](traits.md#constraints) section 3).
- Comparison, arithmetic and writing values work the same way ([Traits and impls](traits.md#builtin-traits) section 7):

  | operation | needs |
  |---|---|
  | `==`, `same`, `distinct`, `first` | `eq` |
  | `<`, `>`, `<=`, `>=` | `ord` |
  | `+` | `plus` |
  | `-`, `*`, `/`, `%` | `arith` |
  | `&`, `\|`, `^`, `<<`, `>>`, `~` | `bitwise` |
  | `print` | `show` |

  ```tenon
  (def (lt m n) m < n)                  # (lt m:a n:a) num where a: ord
  (def (has x l) l |> (any (id == x)))  # (has x:a l:[a]) num where a: eq
  (def (say x) (print "say" x))         # (say x:a) where a: show
  ```

- A call to itself in the body uses the type before generalization.
- An annotation names no type variable: a name in it that names no visible type, `a` or `elem` alike, reports `unknown type`; a name that names a visible type is that type (`x:t` after `(type t ...)`).

**Written types**

- All the forms: `p:[num]->[num]`, `r:[num]`, `ns:[text]`, `n:num`, `s:text`, `x:text?`, `k:num?`, `u:(num, text)`, sum types `x:(list num)`, `x:(opt num)` (that is `x:num?`), `r:result` ([Sum types, case and type definitions](sums.md)), and other function types: `pred:text->num`, `c:[num]->num`, `f:num->num?`, `f:num->num`, and `f:num->(([num]->[num])->[num])`, whose result is a function (section 8).

**Rules for every parameter**

- A parameter may have the name of a variable, a function, a `def`, a tag or a type of its own module or of an opened one, or of the function itself, and hides it in the body, wherever that is defined; the full name still means the other, so the body of `(def (f f:num) ...)` calls the function `program.f` ([Names and modules](modules.md#lookup) section 4). This holds for the parameters of every `def`: with `@inline`, `@junction` or `@convert`, and of a method of an `impl`. A parameter cannot be a word of the language (`def`, `extern`), and names cannot repeat.
- The argument count is checked as for builtin functions: extra arguments report an error by count, with the signature attached.
- When an argument itself is wrong, only that argument's error is reported; the same for calls to builtin functions and `def`.
- A call with parameters left out, or a function with parameters written alone, is the function value of the remaining parameters ([Evaluation](evaluation.md#partial) section 8).

**Warnings**

- `parameter q is never used in the body`: the same for every function, including those with no body.

**Errors**

- `p is a->b by its other uses, and with that type written it would be called here on the value before it: write p:_->_ for that, or give p where a function is taken, for the one it holds`: `(def (f p g) g |> p |> (print p))`, a parameter that is a function read as a value after a step that gives one. For a parameter that is called nowhere the end is `or p:_ for the function it holds`; where the value is that at the call of an `@inline` function, it says `the value at the call`.
- `with n:num->_ written, the type found for it, p takes a function, and nothing tells whether (kk n) is that function or what it gives: write p:TYPE and n:num->_`: `(def (z p n) (p (kk n)) + (n 1))` after `(def (kk g) g)`. Without the types `(kk n)` is a value, made once; with `p:(num->num)->num n:num->num` it is the body of a function, run at each call of it.
- `h goes where tk takes g:num->num and where add takes k:num`: `(def (f h) ((kk h) |> tk) |> (add h))`.
- `f is called with 2 arguments and with 1: write f:TYPE`: `(def (f3 f) (f 1 2) + (f 3))`, calls that give one parameter two numbers of parameters.
- `n is num, and here it is called as a->b`: `(def (f n:num g) (n g))`.
- `filter takes c:num->num here, for c:a->num; c is num->text`: with an annotation, `(def (f c:num->text g:[num]) g |> (filter c))`.
- `g goes where sq takes n:num and where grow takes g:[num]: write g:TYPE`: one value passed to two junctions that want different types, `(def (a3 g) (sq g) + (head (grow g)))`. It asks for a type only when one can solve it ([Evaluation](evaluation.md#junctions) section 3).
- `unknown type`: a name in an annotation that names no visible type, such as a type variable.
- `parameter a cannot be assigned`: `a = id`, `n = 3`.
- `add takes 2 arguments; |> gives the last: (add k:num n:num) num`: `(add 1 2 3)`.
- `f takes n:num; grow gives [num], not a num`: at `n:num` of `xs |> (f grow)` after `(def (f n:num g:[num]) g)`.
- `empty takes 0 arguments: (empty) [a]`: arguments written for a function with no parameters.

</details>

<a id="calls-closures"></a>
## 3. Values, calls and closures

A name written alone gives a value or a function, a call fills in parameters, and a function parameter is a closure over the run where it was written.

Values are of these kinds: numbers, text, lists, foreign values, none, tuples, function values ([Values, types and pipelines](pipeline.md#values) section 1).

- A value variable (bound earlier in the text, `t = ...`), a value parameter, or a function's last parameter, written alone as a name, is a value: it gives the value stored and does not read the previous step's output. A name that meets none of these is read as a function name, so a misspelled name reports `unknown name foo`.
- A pipeline that starts with a value, `g |> a |> b`, is the value passed through each step in turn, that is `(b (a g))`. A pipeline that does not start with a value, `a |> b`, is a function value. How values pass between steps: [Evaluation](evaluation.md#passing) section 2.
- A function's name is a call with or without parentheses (`f` is `(f)`). When the parameters are not all filled, the call's value is the function value of the remaining parameters; when none is filled, it is the function itself ([Evaluation](evaluation.md#model) section 0). For calls that leave out the last parameter and full calls, see [Evaluation](evaluation.md#missing-args) section 1.
- A function parameter is a function value (such as `[num]->[num]`): `(p g)` or `g |> p` calls it, `(p (p g))` calls it twice.
- A function parameter is a closure: the function passed in carries the run where it was written, that is the local variables and parameters at the call site. It runs once each time it is used in the called function, reads and writes the local variables of the call site, and its parameters refer to the function where it was written.
- Global variables are looked up dynamically along the call chain, reading their binding at run time ([Variables and scope](variables.md#global-scope) section 1).

<details>
<summary>Examples</summary>

```tenon
(def (k p:[num]->[num] g:[num]) g |> p)
(def (f n g) g |> (k (if (head <= n) grow id)))
xs |> (f 3)                  # [3, 5, 3, 5]: the condition runs inside k and reads f's n
xs |> (f 2)                  # [3, 5]
```

</details>

<details>
<summary>Details</summary>

**Names and pipelines**

- `empty` is the empty list.

**Calls**

- A written last parameter is one term like other value parameters (2.1): a variable name, a parameter, a constant, a number, a string, a tuple, or a step in parentheses. Examples: `a |> (twice grow t) |> sq`, `u = (twice grow t)`.
- A step in parentheses, `(f x (sq |> grow))`, is that value through each step when it starts with a value, otherwise the previous step's output through each step.
  - `x` still reads the previous step's output, so this equals `sq |> grow |> (f x)` only when `x` does not read it: after `(def (f x:num g:[num]) g |> (add x))`, `xs |> (f head (sq |> grow))` gives `[12, 28, 12, 28]`.
- Builtin functions can also have the last parameter written, of any type: `(index 0 xs)`, `(distinct xs)`, `(filter (id > 3) xs)`, `(assert 1 "a")`, `(id 1)`.
  - A written last parameter does not pass through a junction.
  - It is read this way only when all parameters are written and one more term follows: the `u` of `(if c a u)` is parameter `b`.
  - `(index 0 xs)` gives `X?`, and that set of junctions writes no junction for `X?`: to get the value it holds, write `(else D X)` or `case`.
- A call in a step's arguments that leaves out the last parameter is filled by the previous step's output ([Evaluation](evaluation.md#missing-args) sections 1 and 5); a `def` body starts with no previous step's output (section 1).

**Unknown names and local variables**

- When a name, where it is written, is not a variable, parameter, function or definition, it is a local variable only when an assignment in this item (a `def` body, or a top-level item) binds it, before or after it or in a branch. The read/write check decides.
- Otherwise it is an unknown name, in whatever position (a step, a call's argument, the right side of an assignment): `(size bogus)`, `(f x bogus)` report `unknown name bogus`.
  - `; did you mean G?` is added when a name `G` seen at that position is a likely typo of it: the functions (builtin functions and `def`s), tags, global variables, parameters and local variables. A name of 3 or 4 characters is a typo of a name one edit away (a character added, removed or changed), a longer one of a name one or two edits away; a name of 1 or 2 characters gets no hint. Of several, the nearest is written, and of equally near ones the first in alphabetical order: after `(def (sqr n:num) n * n)`, `3 |> sqrr` and `(f 1 sqrr)` report `unknown name sqrr; did you mean sqr?`.
  - In an operator's operand it writes `unknown name bogus`.
- An extra name after a function with no parameters is reported by count.

**Function parameters are closures**

- The `input` in a condition is the variable at the call site.
- Passed further down, parameters inside it go back level by level to where they were written. In `(def (k p:[num]->[num] g:[num]) g |> p)`, `(def (f n g) g |> (k (if (head <= n) grow id)))`, the condition runs inside `k` but still reads `f`'s `n`: `xs |> (f 3)` gives `[3, 5, 3, 5]`.

**Global variables and the read/write check**

- The read/write check of local variables for function parameters is done at the call site: a function parameter may run at any time during the call, several times or not at all (as with one called again and again by a recursive `def`).
- So to have the called function update a variable at the call site each time it finishes something, pass the step that updates it as a function parameter.

**Errors**

- `assert takes msg:text; xs is [num], not a text`: a list written for `msg:text` in `(assert 1 xs)`.
- `reads variable u where it may be unbound: ...`: `(f x u) |> u = 3`.
- `unknown name bogus` (with `; did you mean ...?` when close to a known name).
- `empty takes 0 arguments: (empty) [a]`: `(empty x)`.

</details>

<a id="inline"></a>
## 4. A run and `@inline`

A call without `@inline` opens a run of its own; an `@inline` `def` is a function with a signature whose calls are always expanded: its body runs in the caller's run.

- **A call without `@inline` is a run**, whatever type the body gives. It is a scope: assignments in the body are undone on return; the body can read the bindings at the call site (dynamic scope). It has its own local variables: the call site's local variables are not visible (except through value parameters), and those bound in the body are not visible after return.
- **A call of an `@inline` `def` is expanded**: it opens no new run, shares the call site's scope, and keeps its local variables separate. Its signature, how a call reads and converts its arguments and how the step before fills it are those of the same `def` without `@inline`.
- The body's steps join the sequence at the call site. Assignments to global variables inside it last to the end of that sequence: with a global variable `cap = 0`, after `(def @inline (lim n p:[num]->[num]) cap = n |> p)`, `xs |> (lim 2 grow) |> (print cap)` writes 2.
- Parameters are passed as in section 2. Value parameters (including the last parameter) are evaluated once at the call and passed by value; each call keeps its own, so nested calls do not overwrite each other. Function parameters are closures.
- An `@inline` function is not a function value: its name written alone cannot be passed to a parameter of function type (one of an `@inline` function too), cannot be stored in a function variable, and cannot be printed. It cannot call itself, directly or through another `@inline`.

**Which to use**: to have assignments to global variables affect later steps at the call site, use `@inline`; to keep them apart, use `def` without attributes. Neither kind shares local variables with the call site.

<details>
<summary>Examples</summary>

```tenon
cap = 0
(def (lim2 n p:[num]->[num] g) g |> cap = n |> p)
(def @inline (lim n p:[num]->[num]) cap = n |> p)
xs |> (lim2 2 grow) |> (print cap)   # writes 0, gives [3, 5, 3, 5]: the run of lim2 undoes its assignment on return
xs |> (lim 2 grow) |> (print cap)    # writes 2, gives [3, 5, 3, 5]: the assignment of `lim` lasts to the end of the sequence
```

</details>

<details>
<summary>Details</summary>

**Expansion**

- The call may be written `NAME` or `(NAME ARG ...)`, and the body `a |> b` or `(a |> b)`; it is the same.
- Local variables the body binds (value variables, function variables, names bound by destructuring `(a, b) = t`, [Tuples](tuples.md#binding) section 3) are like names bound in `case` branches ([Sum types, case and type definitions](sums.md#case) section 4):
  - renamed at each call site;
  - readable only in this expansion of the body, not after the call;
  - not clashing with variables of the same name at the call site;
  - several calls in one sequence can bind values of different types: after `(def @inline (f t) t |> x = id |> x)`, `(f 1)` and `(f "x")` can be written together.
- **An `@inline` function takes the value at the call, the output of the step before it, by one more last parameter exactly where its body reads that value.** This parameter is not written in the head; errors write it `g`: after `(def @inline (say k) (print sq k))`, `3 |> say` reports `say takes (k:a, g:num); here it gets a num: (say k:a g:num) where a: show`. The rule is the same for a body with a result and one without.
- The body reads the value at the call where a call in it that leaves out its last parameter is filled by it, as that call would be where the `@inline` call is written: at the start of the body, in an operand, an argument, a position of a tuple, the value given to `if` or `case`, the right side of an assignment, in parentheses or in another `@inline` call that reads it, whether it calls a builtin, a `def` or a function parameter. A step after an assignment or another step with no value still reads the value at the call; one after a step that gives a value reads that value instead.
  - `(def @inline (lb) sq |> (add 1))` in `a |> lb` is `a |> sq |> (add 1)`, and `3 |> lb` gives 10.
  - `(def @inline (under k) sq <= k)` in `3 |> (under 20)` is `3 |> (sq <= 20)` and gives 1, and `xs |> (under 20)` gives `[1, 0]` through `map`; after `(def @inline (plus k) (add sq k))`, `3 |> (plus 1)` gives 10; after `(def @inline (from k) (add k))`, `3 |> (from 1)` gives 4.
  - After `(def @inline (say k) (print sq k))`, `3 |> (say 1)` writes `9 1` and passes 3 on, as `3 |> (print sq 1)` does.
  - With no previous step's output, as at the start of the body of a `def` without `@inline`, the call is a function value: `(under 20)` is the one `sq <= 20` gives there, and so is `(say 1)`.
- **Any other body has only the parameters its head writes.** The step before fills the missing ones, and with all of them written the call needs no step before it: `(def @inline (cube n:num) n * n * n)`. Without a result it is used like any function without a result ([Evaluation](evaluation.md#passing) section 2): the value goes in as if written there, through no junction and at most one `@convert`, a tuple fills several parameters, and the step passes on the value it was given.

  ```tenon
  (def @inline (isay x) (print x))
  (def @inline (check c:num m:text) (print c m))
  isay                   # error: isay is @inline, a macro put in place where it is written, which is no function value: it is written alone with no previous step's output; ...
  3 |> isay              # writes 3, gives 3: passes 3 on
  7 |> (isay 5)          # writes 5, gives 7: passes 7 on
  (isay 5)               # writes 5: gives no value
  (1, "a") |> check      # writes 1 a, gives (1, a): passes (1, a) on
  (1, "a", 9) |> check   # error: check takes (c:num, m:text); here it gets (num, text, num): (check c:num m:text)
  ```

- A parameter with no written type written alone as the first step of the body is its value, as in a `def` without `@inline`, and does not read the value at the call: `(def @inline (k x y) x |> (print y))`. One written with a function type, `x:num->num`, is called there on the value at the call. `x:_` is the value too.
- So the rule of section 2.3, that writing all the types found together changes nothing, holds for the value at the call too, wherever it is read: at the start of the body, after a step that gives no value (an assignment, `print`), in an argument, an operand, a call in a position of a tuple or the value given to `case`, in parentheses or not. After `(def (tk g:num->num) (g 1))` and `(def (inc n:num) n + 1)`:
  - `(def @inline (z x) x |> tk)` is the error of that rule;
  - `(def @inline (z x:_) x |> tk)` gives `tk` the function `x` holds, and `(z inc)` is 2;
  - `(def @inline (z x:num->num) x |> inc)` calls `x` on the value at the call, and `5 |> (z inc)` is 7;
  - `(def @inline (z x) (tk x))` is no error: where a function is taken, `x` is that function with and without its type, and so is an `x` alone in a position of a tuple.
- A call in an argument of a parameter with no written type reads the value before it or is given as a function, by the type of that parameter; after `(def (kk g) g)`, `(def @inline (app f k) (print (f (kk inc)) k))` is an error that asks for the type of `f` ([Evaluation](evaluation.md#pending-types) section 3.5).
- This is the only place where the body is exposed. Its parameters are still only what the head writes, and the comment before its definition follows the head.

**Checking**

- The body is checked once, at the definition, as that of a `def` whose last parameter is the value at the call where it reads that value. A wrong body is an error there, also where nothing calls the function.
- Junctions, conversions and readings in the body are chosen there, by the definitions its module sees, and not again at a call: after `(def @inline (m x) x |> inc)`, `(m (list.one 1))` is an error, as it is without `@inline`, and `(list.one 1) |> m` gives `[2]`.
- `@inline` functions in a group of functions that call each other (section 6) are checked with the group.
- The signature is generalized, and each call has its own types: `(def @inline (pair_of x) (x, x))` gives `(num, num)` in `(pair_of 1)` and `(text, text)` in `(pair_of "a")`. Expanding a call changes no types and gives no errors.
- Value arguments are evaluated once, in the order written; a function argument is put where the body reads it, or kept where the body reads it more than once.
- Errors of a call are those of any call: after `(def @inline (inc n) n + 1)`, `(inc "a")` reports `inc takes n:num; "a" gives text, not a num`.
- Calls of `@inline` definitions whose names are operators (the `!= > >= && ||` of module `std.num`) are written infix, and their errors name the call and operands as written, as those of a builtin do: with `x` a text, `x > 3 has operands of two types: text and num`; with `o` a `num?`, `o > 3 has operands of two types: num? and num: write (else D o)`.
  - An operand whose type does not fit the type the signature writes is reported alone: `1.0 && 1` reports `&& needs a num; 1.0 gives f64`, as `!1.0` does.
  - Value operands are values. An operand for a function parameter is a step that reads the value of the step it is in, whatever the body gives it ([Evaluation](evaluation.md#operator-reading) section 5); this is the one exception to how arguments are read.

**Not a function value**

- A name written alone here means an `@inline` function that wants parameters or the previous step's output; `(h)` with no parameters is the same as `h` ([Evaluation](evaluation.md#model) section 0).
- A call `(h ...)`, or a pipeline containing it `(h |> grow)`, written in a function-type position is expanded there and can be written: `xs |> (union id (lim 2 grow))`, `xs |> (union id ((lim 2 grow) |> grow))`.
- An `@inline` function with no parameters that only gives a value (`(def @inline (two) 2)`) is that value.
- It is expanded when read: redefining it later does not change places already read (no late binding, section 6).

**Parameters**

- Parameters of any type are allowed.
- The kind of a parameter and how a call reads its arguments follow from the signature, as for any `def` (2.1 to 2.3). What gives a function value for a function parameter is evaluated once at the call, as the value arguments are; a body is put in place.
- When the body starts with the last parameter alone (with no written type, or a written type that is not a function type, as in section 2), a call that leaves it out makes it the previous step's output at the call site, and a call that writes it makes it the written value.
- Its value parameters hold what their arguments give, function values too: after `(def @inline (k g:_) g |> tk)`, `(def (u h) (k h))` is `(u h:num->num) num`, and `5 |> (k inc)` gives `k` the function `inc`, as without `@inline`.
- When the body starts with a value, an expression or another call, the last parameter is like the other parameters, whatever its type.
- When the right side of an assignment at the start is a value (`x = t`, `(a, b) = (t, t)`), look at the first step after it: `(def @inline (f t) x = t |> x)` starts with a value, and `(f 1)` written where there is no previous step's output gives 1, like `x = 1 |> x` written there. A step with no value that reads nothing is passed over too: `(def @inline (log x:num) (print x) |> x)`.
- An expression, a tuple or a call is a value where nothing in it reads the previous step's output, in parentheses or not: `(def @inline (up x:num) (x + 1))` and `(def @inline (up x:num) x + 1)` are the same, and `(up 7)` is 8 at the start of a program too.
- So after `(def @inline (first_of l) l |> (index 0))`:
  - `(first_of r)` is the first element of `r`;
  - written alone where an element is wanted, it is the first element of the previous step's output: `xs |> first_of` is 3;
  - it prints as written (`(first_of r)`, `first_of`); the expanded step gives the type the body gives.
- Functions that give numbers, text, tuples or function values can also be `@inline`: the body is evaluated in the run at the call site and gives that value: `(def @inline (cube n:num) n * n * n)`, `(def @inline (mk n) (n + 1, n))`.

**Errors**

- `unknown name x`: `(f 1) |> x`, reading a variable the body bound after the call.
- `def @inline (never x): x + "a" + 1 has operands of two types: text and num`: an error in the body, at the definition.
- `h is @inline, a macro put in place where it is written, which is no function value: ...`: `(list.map h xs)`.

</details>

<a id="result-type"></a>
## 5. Return type

The return type is the type of the body, written at the end of the inferred signature: `(try_without p:[a]->[b] g:[a]) [b]` (section 9); `(def (big k g:[num]) (head g) > k)` has `(big k:num g:[num]) num`.

- A call is read the same wherever it is written: a name when there are no parameters, `(NAME ARG ...)` when there are; in step position, in an expression, where text is wanted, on the right side of an assignment, or in `print`'s arguments, it is the same call.
- Whether the type it gives fits its position is up to the check; it is not read by what it returns.
- A function that returns a number is written where `num` is wanted: `(if (big 3) p id)`, `(filter (big 3))`, `n = (big 3)`, an operator's operand. It can also be a step of a pipeline ([Evaluation](evaluation.md#passing) section 2). When the last parameter is not written it is filled by the previous step's output; when written it is that value: `(big 3 t)`, `(big 3 (grow |> grow))`.
- Giving `X?` where a number is wanted is a check error ([Evaluation](evaluation.md#convert) section 3.3), so a function that returns a number writes the number to use for an empty list: `(def (small k g:[num]) (else 9223372036854775807 (index 0 g)) < k)`.

<details>
<summary>Details</summary>

**A call is read the same wherever it is written**

- Builtin functions, `def`s defined earlier and `def`s of the same group are all the same:
  - after `(def (z1 x:num) x + 1)`, `(if 1 (z1 2) id 0)` gives 3: the step for `if`'s `p:a->b` gives a number;
  - after `(def (l1 t:num) (list.one t))`, `((l1 3) + 1)` is an error.

**Functions that return a number**

- For a function with no parameters written in parentheses, `(f)`, `(f t)`, `(f (a |> b))` are calls, and `(f < 3)` is a pipeline in parentheses (a one-step operator expression).
- A call of such a function is a run like any other; with `@inline` it is evaluated in the run at the call site.
- The types of adjacent steps join as in [Evaluation](evaluation.md#passing) sections 2 and 3.

**Errors**

- `(l1 3) + 1 has operands of two types: [num] and num`: a function returning a list written in an expression.

</details>

<a id="redefinition-recursion"></a>
## 6. Names, redefinition, calling before definition, and recursion

Function names belong to modules; one source text defines a name once, and a `def` of the name in a later source text replaces the earlier one everywhere. `def`s may be called before they are defined, and they may call themselves.

- A function name cannot repeat the name of a variable (a global one, or a local one the statements of the top level bind, function variables included) or function (builtin, or a defined `def`) in the same module. Different modules can have functions with the same name. `(def (f) ...)` without a module defines this module's `f`; `(def (m.f g) ...)` redefines module `m`'s `f` ([Names and modules](modules.md#define-in-module) section 5).
- The program is first read and checked in full, then executed. A call of a `def` without `@inline` takes the **last** definition of this full name at run time: a `def` of the same name in a later source text replaces all its calls, including calls read before it. A second one in the same source text is an error ([Programs](program.md#define-once) section 1.1). The new definition must keep the original signature.
- The order of definitions does not affect types, and no types need to be written for it: in one source text, earlier items and bodies can call `def`s defined later, and `def`s can call each other.
- Any `def` without `@inline` can call itself: directly, through other functions, or through function parameters (including function parameters passed to builtin functions). Loops are `def`s written recursively. In a run in process, when nested calls go deeper than the depth set for this run (2000 by default), the run ends with an error; a program compiled to Rust has no such limit (below).
- When a `def` without `@inline` calls itself in tail position of its body, the call does not count as a new level and the stack does not grow, so loops written as recursion have no limit on the number of rounds:

  ```tenon
  (def (count n:num acc:num) (if (n == 0) id (count (n - 1) (acc + 1)) acc))
  (count 1000000 0)  # 1000000
  ```

<details>
<summary>Details</summary>

**Names**

- `def @inline` in a later source text can redefine an existing `@inline` function, with another signature too: items after it use the new definition, and those before it the earlier one, also where they call each other.
- Definitions with and without `@inline` cannot replace each other.

**Global variables a body uses**

- An item is read after the global variables of its text that its body uses: reads, or assigns. A parameter, and in its branch a name that the pattern of a `case` binds, is a local name and no use of a global variable defined later: after `(def (total p) (case (a, n) a + n p))`, `(print (total (1, 2)))` and then `n = 5` is no cycle.
- What the methods of an `impl` use, and the bodies of a `@junction` and of a `@convert`, is used wherever the `impl`, the junction or the conversion is: by a method or operator called there, `print`, a built-in function, another function or the `impl` that `@derive` makes. No name in the text tells such a use, so the check of the types finds it, and the step is the error: after `(impl (eq box) (def (== a b) n == n))`, `(print ((box 1) == (box 1)))` and then `n = 0` is `(print ((box 1) == (box 1))) reads n before it is defined`. The program's value is written once all its steps have run.
- **A `@junction` or a `@convert` counts for the whole text**, above and below where it stands, in every kind of item: statements, definitions of global variables, `def`s with and without `@inline`, the methods of an `impl`. So after `(def (tl l:[num]) l)`, `(def (f) (tl 3))` and `(print f)` may stand above `(def @convert (one x) (list.one x))`. The steps still run in the order of the text: where the body of `one` reads `n`, a step above `n = 1` that takes `one` is the error above, `m = (tl 3) reads n before it is defined`.
  - **What its body uses**, itself or through functions and definitions of global variables, is read before it and does not take it: the two would use each other. With `(def @convert (one x) (h x))`, `(def (h x) (list.take (list.length (tl 3)) (list.one x)))` is `def (h x): tl takes l:[num]; 3 gives num`. Names alone tell what a body uses, by the functions and variables of this text written in it.
  - **Of several**, those whose bodies use no function and no variable of this text, and that stand below no import but those at its start, count everywhere. The others are read in the order of the text, each after what its body uses, and what the body of one uses takes of them only those above the first that uses it. With `(def @convert (some x:num) (h x))` above `(def @convert (one x:num) (g x))`, and `(def (h x:num) (list.index 0 (tl x)))`: `def (h x) takes @convert one, which is read after @convert some, which uses this item: define it above @convert some`.
  - **An expression never takes one of them in one place of the text and another elsewhere.** Where what a body uses finds one that fits, but one that does not count there is the one the rest of the text would take, it is an error: after `(def @convert (one x) (list.one x))`, `(def (h) (list.length (tl 3)))` is right, and with `(def @convert (two x:num) (list.take h (list.one x)))` in the text it is `def (h) takes @convert one where @convert two fits too, which uses this item: write the call of a function there instead`, here `(tl (list.one 3))`.
  - **Those that an `(import M)` brings, the exported ones of `M`, count for the whole text too.** But an `import` is read after the statements and the definitions of global variables above it, and so after the functions these use. Such a definition and such a function take none that the import brings, that stands below it or whose body uses something below it: where one would, it is an error that tells what to move, as `m = (tl 3) takes @convert one, which is defined below the import at prog.tn:4:1: write that import before this item`. A statement above the import takes them all, and so does a function that no statement or definition above the import uses.
  - The names of types, tags, traits and methods, and those an import brings, are seen only below their item, whatever order the items are read in: `(def (f) (g (a 1)))` above `(type t <a: num>)` is `unknown name a`.
  - An earlier source text keeps the ones it took: what a session entered before does not take one entered later ([Interactive sessions](repl.md) section 1).

**A `def` without `@inline` is global by full name and takes its definition at call time**

- A later `def` of the same name is in another source text: that of a program, redefining a function of a module it imports, or a later item of a session. The calls it replaces include those in other functions' bodies, in imported modules, and in function parameters passed to builtin functions.
- The new definition is checked against the original signature: parameters and result are first fixed to the original types, then the body is inferred.
  - The new body can be more general: when `(def (f g) g)` replaces `(f g:[num]) [num]`, the signature stays the original one.
  - When the parameter count or kinds do not match, the error writes both signatures (parameter names may differ).
  - The new body is read as usual; if the type it gives is not the original result type, the check reports an error.
- This is how a program replaces pipelines a host library leaves for it.

**Calling before definition**

- **Groups**: before the check, all items of the source text are read into syntax trees, and `def`s without `@inline` are grouped by the `def`s their bodies call. Those that call each other (directly or through other `def`s) are in the same group.
- A called group first has its signatures inferred and generalized. The `def`s of one group are inferred together; calls within the group use the same not-yet-generalized type, and the group is generalized after it is fully inferred (like the dependency analysis of top-level definitions in Haskell).
- **At read time** each body in the group is read once, and the functions in the group are known only by their heads:
  - the parameter count and the written types;
  - whether the last parameter is the value the body starts from, which a call that leaves it out fills with the previous step's output: the body starts with it alone, and it has no written type or a written type that is not a function type. This depends only on the head and the form of the body and is decided this way for every `def` without `@inline`, so it is the same inside and outside the group.
- **Readings that depend on their types** are decided by the check of the whole group, not at read time (like Haskell inferring types first, then elaborating by type):
  - for arguments at parameters with no written type in the head, see the end of section 2.2;
  - what a function in the group gives (a list or another value, a number, text, no value) is its result type, inferred by the check. Its calls, like any function's calls, are read as one call in steps, expressions and places where text is wanted, and the check decides whether they fit (section 5);
  - whether it gives a value at all is told by its body, before the types: a body whose last step with a value gives one does, and one that only calls functions of the group does unless one of them gives none. In `(def (f n:num) (g n) |> sq)`, when `g` has no result, `sq` is a function value (section 4).
- **What nothing tells** is read as outside a group: the `g` of `(def (kk g) g)` is a value parameter of any type.
- **Each body gives its own result.** What the calls in the group take does not change it: a body that gives a `num` makes a function that gives a `num`, also where another body takes its result as a `[num]` through a `@convert`.
- A function whose body gives a number or text, as the check infers, is a function returning a number or text (section 5): both `(def (f n:num) (g n))` and `(def (g n:num) (n == 0) || (f (n - 1)))` give numbers.
- When they only give each other's results, the result is a type variable: `(def (f n:num) (g n))` and `(def (g n:num) (f n))` are `(f n:num) a`, `(g n:num) a`.
- When no unique type can be inferred, it is a type error with a hint to write the parameters' types; nothing is guessed by default.
- **Global variables**: a body (also an `@inline` one) can read a global variable assigned later in the same source text, its type taken from the assignment that defines it. When the definition of a global variable calls a function that reads it, that is a cycle and an error.

**Recursion**

- Parsing does not check whether it stops.
- Nested calls are `def` calls, calls of function values, and builtin functions running their function parameters.
  - The depth is the run entry's setting `max_depth`, with the core default 2000 ([How a host registers](host.md) section 6).
  - The default 2000 levels do not overflow the stack.
  - A program compiled to Rust does not count them: it has no limit and no such error, and goes on to new stack segments as deep as the recursion goes ([Checks and warnings](errors.md#runtime) section 2).
- `f` in the message `recursion deeper than 2000 calls in f, the run's limit` is the function of the call at the level that went over:

  | the call is of | `f` is written as |
  |---|---|
  | a `def` | its name: after `(def (loop n:num) (loop n) + 1)`, `(loop 1)` reports `recursion deeper than 2000 calls in loop, the run's limit` |
  | a function value or closure | the stretch of source text where it is written, copied exactly, parentheses, spaces, comments and newlines included: `(id + 1)`. For one written in the body of an `@inline` definition, the text is taken from the source of the definition, such as std's `num.tn` |
  | a bare name, or an item the language makes that has no source text | its item |

- A call's value parameters are evaluated before entering the call and counting its level (whether or not the last parameter is written), so calls in the arguments are at the same level as the call:

  ```text
  (def (pred n:num) n - 1)
  (def (deep n:num x:num) x |> (if (n == 0) id (deep (pred n))) |> (id + 1))
  (deep 1999 0)      # 2000: each pred is as deep as the deep its result goes to; the deepest call is exactly level 2000, not over
  ```

**Self tail calls**

- A call is a self tail call only when the last definition of this full name at run time is the one running; it continues running the body in place.
- Tail positions are:
  - the last step of the body's sequence;
  - the branches of a `case` in tail position;
  - the arguments of `@tail` parameters in a builtin function call in tail position (the two branches of `if`, [The standard library (std)](std.md#declarations) section 1);
  - tail positions in the body of an `@inline` call in tail position after expansion, including the arguments of function parameters written there (section 4).
- A step is in tail position only when it is handed to its position as is. One handed over through a junction (each element of a list through `map`), or whose result still passes through `@convert`, does not count.
- Calls elsewhere count levels as usual: an operator's operand, a value parameter's argument (evaluated at the call), the right side of an assignment, a call followed by another step (`((down (n - 1)) |> id)`).
- `def`s that call each other in tail position (`even` calls `odd`, `odd` calls `even`) still count one level each time, as do calls of function values and a `def` without `@inline` running its function parameters.
- A self tail call sees global variables as the recursion it replaces would: each call is a scope (section 4); assignments in one round are visible in the next, and all are undone when the first call returns.

**Errors**

- `f is already defined at prog.tn:1:1: a source text defines a name once`: a second `def` of `f`, or a `def` and a variable `f`, in one source text.
- `list.empty is a built-in function`, `the name of a variable`: a function name repeats a built-in function's or a variable's name in the same module (`(def (list.empty) 1)`, `(def @inline (x) 1)` where an earlier source text has `x = 1` or `x:num->num = inc`).
- `def (case x): case is a word of the language`: the name is a word of the language ([Lexical structure and syntax](syntax.md#call-or-group) section 6); so is `def (_ x)`, and a parameter `_` is `def (f _): parameter _ is a word of the language`.
- `f is already defined as a function that runs on its own; a later definition replaces it only with the same attributes`, and the other way round `... as a function @inline; ...`.
- `f is defined before as (f g:[num]) [num]; a later definition replaces it only with the same signature, not (f n:num g:[num]) [num]`
- `the body gives text, where its definition before gives [num]`: the original gives a list, the new one `(def (f g) (show g))` gives text.
- `this item uses the item at prog.tn:1:1, which uses it: only functions (def without @inline) may use each other`: a cycle through a global variable.
- `recursion deeper than 2000 calls in f, the run's limit`: at run time, in a run in process only.

</details>

<a id="errors"></a>
## 7. Errors and warnings

Errors are reported before the program runs; warnings do not stop it. [Checks and warnings](errors.md) has all checks.

**Errors** (reported at parse time)

- parameter names that clash, repeat, have contradictory uses or are assigned;
- unknown types and attributes;
- one value passed to two junctions that want different types (`g goes where ... and where ...: write g:TYPE`);
- a wrong argument count at a call site (reported by count, with the signature attached);
- a function written on the left of `=` (`f is a function and cannot be assigned`);
- the type a function gives does not fit its position (a function returning a list written in an expression: `(l1 3) + 1 has operands of two types: [num] and num`);
- a list given where a number is wanted ([Evaluation](evaluation.md#junctions) section 3);
- a name defined twice in one source text;
- a different signature or attributes when redefining a `def`;
- reading an unbound local variable (each `def` body is checked on its own, with parameters counted as bound).

**Warnings only**

- parameters unused in the body;
- functions defined but never used (`(def (f p n) ...) is never used: it runs only where a later item calls it`);
- steps that drop the value of the step before without reading the previous step's output ([Evaluation](evaluation.md#passing) section 2);
- the checks [Checks and warnings](errors.md) does on every pipeline, also done on each `def` body on its own.

<a id="function-values"></a>
## 8. Function types and function values

A function value has a function type `A->B`; this section covers how such types are written, where function values come from, and how they are called.

- `A->B` can have several parameters: `A->B->C` takes `A` and `B` and gives `C`. The parameter count is part of the type. A result that is a function is written in parentheses: `A->(B->C)` takes only `A` and gives a function value of `B->C`, a different type from `A->B->C`.
- Function values come from:
  - **a call that leaves out the last parameter**, written in a function-type position: `sq`, `(add 1)` are `num->num`; `grow`, `(union id grow)` are `[num]->[num]`;
  - **an expression or pipeline written in a function-type position**: `(keep_if (sq <= 20))`;
  - **partial application**, **function parameters** (section 2), and **function variables**, variables with a function type written: `f:num->num = sq`, or `f:_->_ = sq`, whose parts the check infers ([Lexical structure and syntax](syntax.md#inferred-parts) section 4).
- A function value is called like a function: `(pred t)` or `t |> pred`, like `(p g)`; as an operator's operand, written in parentheses: `((pred t) > 5)`, `(t |> pred)`.
- The value of a function variable is a closure: when bound, it captures the values at that time of the local variables it reads and the call's parameters. It is the same wherever it is used, and assigning those variables later does not affect it.
- There is no conversion between function types: a function value goes only to a position of the same function type (type variables unify as usual), and one of several parameters also where a function of one is taken that its first parameter or a tuple of them fits ([section 2.2](#several-lacking)). Where several parameters are taken only a function of that many goes: `f:num->num->num = (if c add add)` is an error, since what `if` lacks is one parameter and it gives a `num->num`; write `f:num->(num->num)`. To use a function element by element, write it as a step and let the junction call it on each one: `xs |> (union id (add 1))` gives `[3, 5, 4, 6]`.
- Function types have no `show`, so `print` and the program's value do not take function values or values that contain them ([Traits and impls](traits.md#builtin-traits) section 7).

<details>
<summary>Examples</summary>

```tenon
(def (f g:[num]) g |> k = 10 |> h:num->num = (add k) |> k = 20 |> h)
xs |> f                      # [13, 15]: h keeps the k it captured when it was bound
```

</details>

<details>
<summary>Details</summary>

**Function types**

- Parameters and results can be of any type: `num->([num]->[num])->[num]`, `text->num`, `(num, num)->num`, `num->num?`, `(text->[num])->[num]`.
- A parameter that is itself a function type is also written in parentheses: `([num]->[num])->[num]` takes a pipeline.
- Parameters of a function type with only one parameter, which is not a function (`text->num`, `[num]->[num]`, `a->b`, `num->(num->num)`, `(num, num)->num`), are read as in section 2.2: a step written there is a function value, and calls that leave out the last parameter read the value that function is given, whatever the parameter type.
- For other function types (`num->([num]->[num])->[num]`, `([num]->[num])->[num]`), what is written is the function value itself: partial application, or what gives such a value, evaluated once ([section 2.2](#three-cases)).
- What a type variable or a `_` stands for never changes the number of parameters: `a->b` at `b = num->num` is `A->(num->num)`, of one parameter, which gives a function. So `f` of `(def (ap f x) (f x))` has one parameter at every call, and `(f x)` is a whole call.
- A function value is called on all its parameters. A call with fewer of them written is the function value of the others, made there: `(g 1)` of `g:num->num->num` is a `num->num`, its written arguments evaluated once. `(p x)` of a `p:a->b` runs `p`, also where it gives a function: after `(def (loud x) y = x |> (print "ran") |> y)`, `f:num->num->num = (num.if c loud loud add2)` prints `ran` where `f` is bound, not at its calls.

**Where function values come from**

- **A call that leaves out the last parameter** is a function value of type "last parameter -> return": `(big 20)` is `[num]->num`. When the top level starts with no previous step's output, a call missing only its last parameter is such a function value wherever it is written ([Evaluation](evaluation.md#bare-names) section 4).
- **Partial application**: a call with parameters missing, where no value comes from a step before, gives the function value of the missing parameters ([Evaluation](evaluation.md#partial) section 8).
  - `(if (head > 1))` at the start of a program is the function value `([num]->a)->([num]->a)->[num]->a` of the remaining `p`, `q`, `x`. `xs |> (if (head > 1))` is an error: missing parameters must be filled together, and the list does not fit.
  - `f1` of [Evaluation](evaluation.md#partial) section 8, written in a parameter position that takes its whole type, is its whole function value.
- **An expression or pipeline written in a function-type position**: calls inside it that leave out the last parameter read the value this function is given ([Evaluation](evaluation.md#operator-reading) section 5).
- **Function variables**: a function variable is a local variable that stores a function value ([Variables and scope](variables.md#locals) section 5): `small:num->num = (sq <= 20)`, `f:num->num = (under 20)`, `g:[num]->[num] = (union id grow)`.
  - The right side is read as an argument for a parameter of that type is ([section 2.2](#three-cases)): the body of the function, the function it gives, evaluated once where the variable is bound, or a constant.
  - The type written can leave parts to the check: `h:_->_ = p` in a `def` whose `p` is `a->b`. The right side is read by it as by any type with one parameter: after `(def (mk n:num) (add n))`, `h:_->_ = (mk 2)` is the function `(mk 2)` gives, a `num->num`, and other uses do not make `h` another type: `j:text->num->num = h` after it is an error, `j holds text->num->num; h is num->num`.
  - Without a function type written it is a value variable ([Variables and scope](variables.md#typed-names) section 8), of the type of the value the right side gives where none is written: when the step before gives `[num]`, `f = (index 0)` is `num?` and `t = grow` is `[num]`; a right side that gives a function value is an error.
    - The rule looks at the type the check gives the right side where the variable is written. In a polymorphic `def` that type may be a type variable, which is no function type, so the variable needs no written type, also where an instance of the `def` makes that variable a function type and the variable holds a function value: `(def (hold r) t = r |> t)` is `(hold r:a) a`, and `g:num->num->num = (hold add)` runs. With `r:num->num->num` written, `t` must be written `t:num->num->num`.
  - One name can store only one kind.
- **A function name written alone** (builtin functions and `def` alike): when it is a function value and when it is evaluated, see [Evaluation](evaluation.md#bare-names) section 4.
- **A `def` that gives a function value**: when the body gives a function value (`(def (h x) (f1 x))`), that function value is the result. The signature is `(h x:num) ([num]->[num])->[num]->[num]`, and the type of `h` is `num->(([num]->[num])->[num]->[num])` ([Evaluation](evaluation.md#partial) section 8).
- **A call that returns a number with the last parameter not written**: `(def (under k t) (sq t) <= k)` is `(under k:num t:num) num`.
  - Written where a number is wanted, it is filled by the previous step's output (one element) and gives a number: `xs |> head |> (if (under 9) sq id)` gives 9.
  - Written in a position of a function type with only one parameter, the value that function is given fills `t`: `(filter (under 20))`, `(keep_if (under 20))` ([Evaluation](evaluation.md#bare-names) section 4).
  - `(def (f) x + 1)` (with `x` a global variable storing a number) has no parameters and returns a number.

**Calls**

- The written argument goes to `pred`'s parameter as is or through one `@convert`: `(def (ap f:num->num t:num) (f t) + 0)`.
- Written alone where a number is wanted, it is filled by the previous step's output (or, in a function-type position, the value that function is given): `(filter (f < 5))`.
- When a parameter with no annotation is called this way, the check decides its type: `(def (ap f t:text) (f t) > 1)` is `(ap f:text->num t:text) num`.
- A function value with more than one parameter is called by the rules for calling functions: `(h 3 grow)` fills parameters from the left. When some are left out, the previous step's output fills the missing one through a junction; when it does not fit, a new function value is given.
- When a parameter with no annotation is called with arguments, the written ones are all its parameters ([section 2.3](#untyped-params)): `h` of `(def (k h) (h 3 grow))` is `num->([num]->[num])->a`.
- Calls of function variables are read like other calls: `f:num->num` written alone in step position and given a list is called on each element through `map` and gives `[num]` (like `sq`, whether or not the result is a number).

**Function values are closures**

- In `(def (f n g) g |> small:num->num = (sq <= n) |> (keep_if small))`, `small` evaluated inside `keep_if` still reads `f`'s `n`.
- So the value of a function variable cannot assign local variables of the run where it is bound, since the assignment would only land on a copy (error below).
  - To update a variable at the call site, pass the pipeline as a function parameter (section 3).
  - Local variables bound only inside the function value work as usual.
- A function value copies the variables it reads when it is made, also one made from a function parameter: `h:num->num = q` copies the call-site variables that `q`'s argument reads at that time.
- When its body assigns these copies, the assignment is visible only within that one call: each call starts from the values copied when it was made, and function values have no mutable state.

  ```tenon
  (def (twice q:num->num) h:num->num = q |> (h 0) + (h 0))
  (def (t n:num) c = n |> (print (twice (c = c + 1 |> c))) |> c)
  (t 10)     # writes 22, gives 10: both calls of h start from c equal to 10
  ```

- When the function parameter itself is called (`(q 0)`, `0 |> q`, wherever written, also in branches of `if`), it runs in the run at the call site as in section 3 and assigns the call site's variables: with `(q 0) + (q 0)` in place of `(h 0) + (h 0)`, the sum is 23 and `c` becomes 12.
- Variables in an argument that are assigned first and read after (`newest` in `(newest = id |> low + newest)`) are not copied by the function value: in the function value it is each call's own variable, and the assignment does not land in the run where the argument was written.
- What a function parameter passes in is the parameters and the run where it was written (section 3).

**There is no conversion between function types**

- `num->num` is not used as `[num]->[num]`, and `[num]->num` is not used as `num->num`.
- Function names written alone, function variables and function parameters are all the same here ([Evaluation](evaluation.md#bare-names) section 4).
- In `(filter (big 4))`, the last parameter of `big` is `g:[num]`, and the element becomes a list holding only it through `@convert one`.
- A function `a->num` given where a number is wanted is filled by the previous step's output (section 5).

**Function values cannot be written out**

- To see a function's signature and type, use the host's tools: printing a program writes the signature of each `def`, and builtin functions' declarations can be listed. The language's tests check inferred signatures with `# expect signature NAME: SIGNATURE`.

**Polymorphism and loops**

- Core functions and inferred `def`s are polymorphic (section 2), and users do not write type variables; `_` stands for a part of a type that may be one.
- The language has no loop over list elements: work on each element is done by junctions of the library or program (`map`, `each` of the set in [Evaluation](evaluation.md#choosing) section 3.2) or by functions such as `list.map` ([Evaluation](evaluation.md#junctions) section 3).

**Examples** (each part can be read in; after `#` is the signature or the program's value)

```tenon
(def (keep_if pred g:[num]) g |> (filter pred))    # (keep_if pred:num->num g:[num]) [num]
xs |> grow |> (keep_if (sq <= 20))                   # [3, 3]
```

```tenon
(def (under k t) (sq t) <= k)                     # (under k:num t:num) num
xs |> grow |> (filter (under 20)) |> (if (head |> (under 9)) grow id)   # [3, 3, 3, 3]
```

```tenon
(def (each_of f:num->num g:[num]) g |> f)
xs |> (each_of (add 1)) |> f:num->num = (sq <= 20) |> (filter f) |> h:num->num = (add 10) |> (each_of h)   # [14]
```

```tenon
(def (pick pred t) t |> (if ((pred t) > 5) grow id))   # pred is inferred as [num]->num
xs |> (pick (head * 2))                                # [3, 5, 3, 5]: evaluated on t, twice the first element of t is 6
```

```tenon
cap = 0
(def (with_cap n p:[num]->[num] g) g |> cap = n |> p |> (print cap))
(def (app p:[num]->[num] g:[num]) g |> p)
xs |> (app (with_cap 8 grow))                          # writes 8, gives [3, 5, 3, 5]: def with the last parameter left out
```

```tenon
(def (keep_if pred g:[num]) g |> (filter pred))
(def (small_only n g) g |> small:num->num = (sq <= n) |> (union id grow) |> (keep_if small))
xs |> (small_only 20)                                  # [3, 3, 3]: small reads small_only's n inside keep_if
```

**Errors**

- `t2 takes g:num->num->num; mk is num->(num->num)`: `(t2 mk)` after `(def (mk n:num) (add n))` and `(def (t2 g:num->num->num) (g 5 6))`; a function of one parameter that gives a function is none of two.
- `f holds num->num->num; (if 1 add add) gives a->b: write f:num->(num->num)`: `f:num->num->num = (if 1 add add)`.
- `tk takes g:num->num; on the num it is given, (mk inc) gives num->num, not a num`: `(tk (mk inc))` after `(def (mk n:num) (add n))` and `(def (tk g:num->num) (g 1))`. `inc` lacks its parameter, so `(mk inc)` is the body of `g` and must give a `num`; `h:num->num = (mk inc)` reports `h holds num->num; on the num ...`.
- `f is a function variable, so it cannot hold the value 3 gives`; `t is a value variable, so it cannot hold a function value`: one name stores one kind.
- `f binds k to a function value that assigns c, a variable of the run where k is bound: ...`: `(def (f g:[num]) g |> c = g |> k:[num]->[num] = (c = (grow c) |> grow) |> k |> c)`.
- `union takes p:[num]->[a]... here, for p:[a]->[b]...; f is num->num`: `xs |> (union f)` after `f:num->num = sq`; the error writes both types.
- `f holds num->num; (union grow) gives [num], not a num`: `xs |> f:num->num = (union grow)`. The right side is the body of a `num->num`, which reads the `num` it is given ([section 2.2](#three-cases)), and it gives a list.
- `... has no show: function values have no impls`: printing a function value.

</details>

<a id="examples"></a>
## 9. Examples

Each part is an independent example:

```tenon
(def (twice g) g |> grow |> grow)
(def @inline (lb) sq |> (add 1))
xs |> lb |> twice                       # [10, 26, 10, 26, 10, 26, 10, 26]: that is xs |> sq |> (add 1) |> twice
```

```tenon
cap = 1
(def (scaled g:[num]) g |> (add cap))
(def (try_without p g) g |> (union p (cap = 0 |> p)))
xs |> (try_without scaled)             # [4, 6, 3, 5]: that is (union scaled (cap = 0 |> scaled)), in the run of try_without
```

```tenon
(def (hold r:[num] p g) g |> p |> (union id r))   # (hold r:[num] p:a->[num] g:a) [num]
xs |> t = (union id) |> (hold t grow)             # [3, 5, 3, 5, 3, 5]
```

```tenon
(def (f p:[num]->[num] g) g |> t = (union id) |> p |> t)
xs |> t = (union id) |> (f (t |> grow))   # [3, 5]: t in the argument reads the call site's t; the last t of f reads f's own t (warning: f: t does not read the previous step's output, which is dropped)
```

```tenon
(def (if_small k p g) g |> (if (head <= k) p id))
(def (f n g) g |> (if_small (n * 2) (grow |> (filter (id <= n)))))
xs |> (f head)                          # [3, 3]: n is 3, the first element of the previous step's output at the call; filter runs inside if_small and reads f's n
```

```tenon
cap = 0
(def @inline (lim n p:[num]->[num]) cap = n |> p)
xs |> (lim (head - 1) grow) |> (print cap)    # writes 2, gives [3, 5, 3, 5]: the assignment to cap lasts to the end of the sequence, and print reads it too
```

```tenon
(def (tagged n p:[num]->[num] g) g |> (assert 1 n) |> p)   # (tagged n:text p:[num]->[num] g:[num]) [num]
xs |> (tagged "first" grow)
```

```tenon
(def (f p:[num]->[num] g:[num]) g |> p)          # last parameter g: (f grow) in a pipeline is (f grow <the previous step's list>)
(def (twice p g) (p (p g)))                     # (twice p:a->a g:a) a
(def (big k g:[num]) (head g) > k)              # (big k:num g:[num]) num
xs |> (f grow) |> t = (union id) |> u = (twice grow t) |> (if (big 2) u id)   # [3, 5, 3, 5, 3, 5, 3, 5, 3, 5, 3, 5, 3, 5, 3, 5]: u, 16 elements
```

```tenon
(def (first_after g:[num]) g |> grow |> (else 0 (index 0)))       # (first_after g:[num]) num: the last step gives a number
(def (h g:[num]) g |> sq |> head > 3)
(def @inline (k p:[num]->[num] g:[num]) g |> p |> (union id g))
xs |> t = grow |> (if ((head t) < first_after) (k grow t) id) |> (filter (h (sq |> grow)))   # [3, 5]
```

<a id="junction-defs"></a>
## 10. `@junction` and `@convert` definitions

`@junction` defines a **junction**, how the value of one step in a pipeline is handed to the next step; `@convert` defines a **conversion**, turning a value into another type.

- How a step's value is handed to the next step is given only by these two kinds of definitions; the core carries none, and std only `apply` of `std.flow`, which hands the value over as it is ([Evaluation](evaluation.md#junctions) section 3).
- Both are `@inline` `def`s (section 4) with one extra role; `@inline` is not written again. `@junction` takes exactly two parameters, **the first is the next step** (a function), **the second is the value that flows in**; `@convert` takes exactly one parameter, the value to convert. Both need a body.
- A junction is not called by name; the core calls it at each junction site with a closure made from the next step and the value of the step before. When `5 |> inc` picks `apply`, it is `(apply inc 5)`: `step` is `inc`, `x` is 5, and the body `(step x)` is `(inc 5)`.
- The signature inferred from the body decides where it is used: only when the types of the value that flows in and of the next step fit it; when several fit, the most specific is taken ([Evaluation](evaluation.md#choosing) section 3.2).
- No junction is chosen in the body: a step after `|>` with a result that reads the value before it is an error, as with no junction definitions. The body uses calls with written arguments, such as `(step x)`. It cannot recurse; for a loop, call an ordinary recursive `def` (`fold_from` below).
- A definition counts for the whole source text it stands in, above and below it, but for what its own body uses (section 6).
- It counts in its own module only. **`@export`**, written with `@junction` or `@convert` in any order, makes it count also in the modules that open that module, by an `(import M)` of their own or because every program opens it ([Names and modules](modules.md#import) section 3):

  ```tenon
  (def @export @junction (apply step x) (step x))
  ```

```tenon
(def @junction (apply step x) (step x))                  # (apply step:a->b x:a) b
(def @junction (each step l) (list.flat_map step l))     # (each step:a->[b] l:[a]) [b]
(def @junction (when step o) (case (some v) (opt.some (step v)) none none o))   # (when step:a->b o:a?) b?
(def (fold_from f st es i) (case (some e) (fold_from f (f (st, e)) es (i + 1)) none st (index i es)))
(def @junction (machine step t) (st, es) = t |> (fold_from step st es 0))       # (machine step:(a, b)->a t:(a, [b])) a
(def @convert (some x) (opt.some x))                     # (some x:a) a?
```

<details>
<summary>Details</summary>

**What the examples do**

| definition | what the body does | when it is used |
|---|---|---|
| `apply` | hands the value to the next step as is, calling it once | the next step takes this value |
| `each` | calls the next step on each element of the list and joins the lists it gives | a list flows in, and the next step takes one element and gives a list |
| `when` | calls the next step only when there is a value, wrapping the result in `X?`; gives none for none | an `X?` flows in, and the next step takes `X` |
| `machine` | a state and a series of events flow in; calls the next step on each event in turn to get the new state (the loop is in the ordinary recursive `def` `fold_from`) | a `(state, [event])` flows in, and the next step takes `(state, event)` and gives a state |
| `some` (`@convert`) | wraps the value in `X?` | an `X` is given where `X?` is wanted |

- How the choice is made at a junction site (the types of the value that flows in and of the next step fit into the signature, the most specific is taken, and at most one `@convert` when the filled value does not match): [Evaluation](evaluation.md#choosing) sections 3.2 and 3.3.
- Examples of Result, state machines and parsers are in `tests/lang/eval-junction-bodies.tn`.

**The names are chosen freely**

- The names of junctions and conversions (`apply`, `each`, `when`, `machine`, `some` above) and of parameters (`step`, `x`, `l`, `o`, `t`) are chosen by whoever writes the definition; they are not identifiers of the language. Other names behave the same: `(def @junction (apply next v) (next v))` is the same as `apply` above.
- The core recognizes only three things:
  1. the attribute `@junction` or `@convert`;
  2. the parameter positions;
  3. the signature inferred from the body.

**How a junction is called**

- The first parameter is a closure made from the next step at that site, a call with a parameter missing: in `5 |> (add 2)` it is `(add 2)`, still missing its last parameter. The second is the value of the step before, handed in as is.
- When the type the next step wants does not match the value handed to it and the junction was picked together with a `@convert`, the conversion happens when the value is filled into `step`'s parameter. When the next step `twice` wants `[num]`, in `3 |> twice` `step` receives 3, which becomes `[3]` through `@convert one` before `twice` is called. The junction's body still hands its value on as is.

**How to write**

- `@junction` and `@convert` are not written together.
- `@export` is written only with one of them: any other `def` of a module can be imported without it.
- One source text defines a name once; a later source text's definition of the same name must have the same attributes (section 6), and replaces the earlier. It may add `@export`, but not leave it out: modules that import the earlier one may use it.

**The names are not in the ordinary name space**

- They are used only for choosing junctions and printing, and cannot be called by name, not even by the body itself.
- They do not clash with other `def`s or tags: `@convert some` and the tag `some` coexist, and `(def (apply n) ...)` and `@junction apply` coexist.
- They still belong to their module:
  - a junction of another module is redefined by full name (module `m`'s: `(def @junction (m.apply step x) (step x))`), replacing the original definition where that one counts: in the modules that open `m` where it has `@export`, which is then written here too;
  - `m`'s own junctions were already chosen when `m` was read in and do not change ([Names and modules](modules.md#import) section 3);
  - a definition of the same name without a module is a new definition of this module, and takes part in the overlap check together with the original.

**Signature**

- Type variables are not written in the head (programs cannot write them). The signature is inferred from the body and generalized, as with a `def` without `@inline` (sections 2 and 5): the body is checked once as "the body of a run", and the inferred signature is the definition's signature.
- So these two kinds of `@inline` definition have signatures as every `@inline` one has.
- When calls in the body need impls, the signature carries constraints: `(def @convert (self_eq x) x == x)` is `@convert (self_eq x:a) num where a: eq`.
- The first parameter of `@junction` must be inferred as a function type.
- The next step at a junction site always has one parameter (when several parameters are missing, it is their tuple, [Evaluation](evaluation.md#junction-site) section 3.1). So to fill several values the body hands `step` a tuple, `(step (st, e))`; a definition where `step` is inferred with two parameters does not fit at junction sites.
- When a program is printed, the attributes and the inferred signature are written in the comment (`# @junction (apply step:a->b x:a) b`, `# @export @junction ...`), and the definition is written as written.

**No data flows in the body**

- Besides calls with written arguments (`(step x)`, `(list.map step l)`), the body uses `(a, b) = t`, assignments with a written right side, and `case` with the value it takes apart written out.
- `(step x)` is a call with a written argument, not a junction.
- `x |> step` is an error, since `step` reads `x` and no junction hands it over.
- So is an `(add 1)` written where a function of one parameter is taken, which reads the value that function is given: name the function, `(def (add1 n:num) n + 1)`.

**No recursion**: as with `@inline`, its name cannot be called either.

**Running**: the body is called at each junction site, with `step` the closure at that site ([Evaluation](evaluation.md#junction-run) section 3.6).

**Overlap**

- After the whole program is read, the definitions of the same role that count in one module are compared pairwise by the types they match, for each module of the program:
  - for `@junction`, the types of (the value that flows in, the next step);
  - for `@convert`, the types of (before conversion, after conversion).
- One definition is **more specific than** another when its type is a special case of the other's (one-way matching: replacing the other's type variables gives it).
- Two of which one is nearer are not compared: one of the module itself goes before one of a module it opens with `(import M)`, and that before one of a module every program opens ([Evaluation](evaluation.md#choosing) section 3.2). So a program may write its own `@junction apply` beside an imported one and beside that of `std.flow`.
- When the types of two definitions as near unify, the result of unification (the intersection of the two) must be covered: either one is more specific than the other (the next step of `each` gives a list, more specific than `map`'s `step:a->b`), or a third definition's type is exactly this intersection. Otherwise it is an error.
- Two definitions with the same type (differing only in the names of type variables) as near are an error: two of the program, or two that it imports from modules that export the same. Those without `@export` in other modules are not compared.
- A later definition replaces an earlier one with the same name, and only the last is compared.
- This check only looks at the definitions themselves. A step whose signature is polymorphic and cannot be told apart until the junction site (`apply` and `map` do not overlap, but `id` matches both) is reported at the junction site ([Evaluation](evaluation.md#choosing) section 3.2).

**Errors**

- `def @junction: a @junction def is @inline already; write @junction alone, without @inline`
- `a def is @junction or @convert, not both`
- `def @export: only a @junction or a @convert def is exported; an importer calls any other def by its name, so leave out @export`
- `a @junction def takes two parameters, the step, a function, and then the value that flows to it: (NAME step x)`; `a @convert def takes one parameter, the value it converts: (NAME x)`
- `def @convert (f l): a value goes to a place of its own outermost type only as it is, so no @convert makes [num] [text]: write a def and call it` ([Evaluation](evaluation.md#convert) section 3.3)
- `a @junction def has a body, the value it gives`
- `j is already defined as a function @junction; a later definition replaces it only with the same attributes`
- `def @junction (m.j step x): m.j is already defined with @export, and modules that import it may use it; a later definition replaces it only with @export too`
- `unknown name apply`: calling a junction by name, `(apply inc 4)`, or in its own body.
- `its first parameter n is the step, a function; here a`
- `id * 2 takes num, but a step in the body of a @junction or a @convert is not handed the value before it: write it as an argument`: `(step x) |> id * 2`.
- `@junction left and right both take a step (num, text)->a on (num, text), and neither is more specific: define a @junction for that` (`@convert` writes `both convert num to (num, num)`): an intersection not covered.
- `@junction apply and call both take a step a->b on a; keep one`, or, for those of two imported modules `m` and `n`, `@junction m.apply and n.apply both take a step a->b on a; keep one, or write (import @qualified m) or (import @qualified n) in program`: the same type.

</details>
