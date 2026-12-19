# Expressions

See also: [Evaluation](evaluation.md#reading-expressions) sections 3.4 and 5 for what value a call in an expression that does not write the last parameter reads; [Traits and impls](traits.md#builtin-traits) section 7 for the traits `eq`, `ord`, `plus` and `arith`; [The standard library (std)](std.md) for std's functions.

The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2 and the lines after it:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
l = [1, 2]                                      # [1, 2]
keep = 2
(def (big n:num) n > keep)
```

<a id="operators"></a>
## 1. Operator expressions

An operator expression is a call written infix or prefix.

- `a OP b` is a call of the visible infix function named `OP`; `OP a` is a call of the `@prefix` function named `OP`. Both are looked up by the general name lookup ([Names and modules](modules.md#lookup) section 4).
- Associativity and precedence come from the visible `(infix ...)` and `(prefix ...)` declarations ([Lexical structure and syntax](syntax.md#precedence) sections 5 and 7), not from types. The core knows the meaning of no operator.
- Operands are read by the parameter types ([Function definitions](functions.md#params) section 2): the argument of a value parameter is evaluated once at the call site; the operand after `&&` or `||` is a function parameter, which reads the value of the step it is in ([Evaluation](evaluation.md#operator-reading) section 5).
- An operator expression gives the result of its function, and is a value wherever it is written.
- A **condition** is a function that gives a value with the carrier `word`; non-zero is true.

**std's operators** are all functions written by module `std.num`, with these declarations:

```text
(infix left 1 ||)
(infix left 2 &&)
(prefix 3 !)
(infix none 4 == != < <= > >=)
(infix left 5 + - | ^)
(infix left 6 * / % & << >>)
(prefix 7 - ~)
```

| Operator | What it is |
|---|---|
| `==`, `<` and `<=`, `+`, `- * / %`, prefix `-` | methods of the traits `eq`, `ord`, `plus` and `arith` ([Traits and impls](traits.md#builtin-traits) section 7) |
| `& \| ^ << >>`, prefix `~` | methods of the trait `bitwise`, which the integer types have |
| `!= > >=` | `@inline` definitions on `==`, `<` and `<=` |
| `!` | an ordinary `extern` on `num`, written before its operand |
| `&&`, `\|\|` | `@inline` definitions on `if` |

<details>
<summary>Examples</summary>

```tenon
l |> (map (1 && (id > 1)))              # [0, 1]: id > 1 reads each element, not the 1
l |> (filter (id == 1 || id > 1))       # [1, 2]
```

</details>

<details>
<summary>Details</summary>

**Reading**

- Whether it is infix or prefix depends on position and whitespace.
- Registered sources and programs can both define functions with operator names and write such declarations; each such function needs its module's declaration, written before it ([Lexical structure and syntax](syntax.md#fixity) section 7).

**std's operators**

- Trait methods: the two operands are values of the same type, the check gives the type, and the call needs an impl for that type.
- `!= > >=` are `(def @inline (!= x y) !(x == y))`, `(def @inline (> x y) y < x)` and `(def @inline (>= x y) y <= x)`: `a != b` is `!(a == b)`, `a > b` is `b < a`, and `a >= b` is `b <= a`.
  - The operands are still evaluated in the order written and printed as written.
  - Errors name the call and operands as written.
- `!` is `(extern @prefix @rust ... @pure (! a:num) num)`: the condition is a number.
- `&&` and `||` are `(def @inline (&& a b) (if (a == 0) 0 (if b 1 0 a) a))` and `(def @inline (|| a b) (if (a == 0) (if b 1 0 a) 1 a))`, where `a` is a number and `b` is a function parameter.
  - Short-circuiting comes from `if` running only the chosen branch; the core has no rule for short-circuiting.
  - `a && b && c` is two calls, `(a && b) && c`; the same for `||`.
- The code of these methods and `extern`s is typed host functions registered by std (such as `tenon_std::num::add` and `not`, [The standard library (std)](std.md#rt) section 1.2). They are called like any other builtin function, by the Rust path the item declares; the core knows no operation.

**Operands**

- The operand after `&&` or `||` reads the value of the step it is in, whatever the function body gives it.
- So a parameter with no type written, alone in an expression, is a value parameter whose type the check gives:
  - used only in comparisons and arithmetic, its signature carries a constraint: `(def (lt m n) m < n)` is `(lt m:a n:a) num where a: ord`, and `(def (add m n) m + n)` is `(add m:a n:a) a where a: plus`;
  - a literal fixes the type: `(def (f n) n + 1)` is `(f n:num) num`;
  - reading does not fix the type.
- What a call in an operand that does not write the last parameter reads (the previous step's output, each element, the value a function parameter is given): [Evaluation](evaluation.md#operator-reading) section 5.

**Where it is written**

- An operator expression is a value wherever it is written:
  - a step (giving its value);
  - the argument of a value parameter;
  - a position of function type (a step that reads the value that function is given, [Evaluation](evaluation.md#operator-reading) section 5);
  - the right side of an assignment.
- How it is read depends only on whether the type of the position is a function type, not on whether a number is wanted ([Function definitions](functions.md#params) section 2).
- Value parameters (the index of `list.index`, the default of `else`) are evaluated at the call, before the function runs ([Function definitions](functions.md#value-params) section 2.1).

**Conditions**

- Conditions are the parameters of `filter`, `any` and `all`, the condition of `if`, and the function operands of `&&` and `||`.
- The core looks only at the carrier and does not recognize `num` by name: functions that give a host type with carrier `word` can be conditions too ([How a host registers](host.md) section 7).

**Errors**

- `"x" < 3 has operands of two types: text and num`: operands of different types

</details>

<a id="arithmetic"></a>
## 2. Operations: arithmetic, comparison and logic

What each operation gives on `num`; the rules for std's other number types follow the table.

| Operation | Rule |
|---|---|
| `a + b`, `a - b`, `a * b` | `3 - 5` is -2; wrap modulo 2^64 past either end of the type: `9223372036854775807 + 1` is `-9223372036854775808` |
| `-a` | 0 minus `a`, wrapping: the least number is its own negation. `-1` and `-9223372036854775808` are literals ([Lexical structure and syntax](syntax.md#literals) section 8) |
| `a / b` | truncates toward 0: `-7 / 2` is -3; 0 where `b` is 0; `-9223372036854775808 / -1` is `-9223372036854775808` |
| `a % b` | what `a / b` leaves, with the sign of `a`: `a` always equals `(a / b) * b + a % b`, so `-7 % 3` is -1, and it is `a` where `b` is 0 |
| `a < b`, `a > b`, `a <= b`, `a >= b` | by the impl of `ord` for the type (below) |
| `a == b`, `a != b` | by the impl of `eq` for the type (below) |
| `!a` | 1 when `a` is 0, otherwise 0 |
| `a & b`, `a \| b`, `a ^ b`, `~a` | on the bits of the type's width, two's complement: the bits 1 in both, in either, in one alone; each bit of `a` the other way. `12 & 10` is 8, `~0` is -1 |
| `a << b`, `a >> b` | the bits of `a` moved up or down by `b`; `>>` keeps the sign of a signed type (`-16 >> 2` is -4) and fills with 0 for an unsigned one. A `b` of the width or more shifts every bit out: 0, or -1 for `>>` of a negative number; a negative `b` counts as 0 |
| `a && b`, `a \|\| b` | gives 1 or 0; left to right, and later operands are not evaluated once the result is known |

- **`&` is not `&&`**: a condition is a `num`, so `a & b` written for `a && b` is no type error, and it can differ: `2 && 1` is 1, both being true, while `2 & 1` is 0. `a | b` also evaluates both sides, and gives their bits, not 1 or 0. Conditions are joined with `&&` and `||`.
- The comparisons bind looser than the bit operators: `x & 1 == 0` is `(x & 1) == 0`.
- **Dividing by 0** is no error of a run. A divisor written as the literal 0 is an error of the check, for `/` and `%` on every integer type (`x / 0`, `x % 0`, `x / 0u8`, `x / 0x0`); a variable, a call or another expression that gives 0 is not, nor are floats. `(div a b)` gives a `num?`, none where `b` is 0 ([The standard library (std)](std.md#num) section 5).
- **Comparison** and **equality**: both sides are values of the same type, compared by the impl of `ord` or `eq` for that type ([Traits and impls](traits.md#builtin-traits) section 7); a type without it is an error.
- Numbers compare from the most negative to the largest (`-1 < 0` is 1); text byte by byte, with a prefix first. Numbers and text are equal by value; lists and tuples element by element.
- `X?` on one side and `X` on the other are different types: write out the `X`.
- **Text and lists**: `+` joins them, the left one first: `"ab" + "c"` is `"abc"`, and `(list.one 1) + (list.one 2)` is `[1, 2]`. They have no `- * / %` and no bit operators.
- **Operands are values**: they are value parameters and do not go through junctions. `[num]` has no `ord` or `arith`, so giving one to `<` or `-` is an error ([Evaluation](evaluation.md#convert) section 3.3).
- **Other number types**: std's other integer types `u8 u16 u32 u64 i8 i16 i32` do the same in their width, `/` and `%` included, and wrap modulo 2^n; `f64` and `f32` follow IEEE 754 and have no bit operators ([The standard library (std)](std.md#num) section 5).

<details>
<summary>Details</summary>

**Comparison**

- `<` and `<=` are the methods of `ord`; `a > b` reads as `b < a`, and `a >= b` reads as `b <= a`.
- Tuples compare in lexicographic order by position; sum types by `@derive ord` or a written impl.

**Equality**

- `==` is the method of the trait `eq`; `a != b` reads as `!(a == b)`.
- Sum types compare by `@derive eq` or a written impl; foreign values by the impl the library that registers them writes.
- When both sides are `X?`, two nones are equal, and none is not equal to any value (`!=` is the opposite).
- Sides of different types are an error, as with the methods of other traits; for `X?` and `X` the error hints to write out the `X`.
- Function values have no `eq`.

**Other number types**

- The rules for `+` in the table are the impl of `plus` for `num`, those for `- * / %` and prefix `-` the impl of `arith`, and those for `& | ^ << >>` and `~` the impl of `bitwise`.
- The other integer types:
  - the minimum value of a signed type divided by -1 gives the minimum value, and the minimum value `% -1` is 0;
  - prefix `-` of an unsigned value wraps: `-1u8` is 255;
  - signed types compare as signed.
- `f64` and `f32`:
  - dividing by 0 gives `inf`, `-inf` or `nan`, not an error;
  - `%` is the remainder of the division rounded toward 0, as IEEE 754's `fmod`: it has the sign of `a`, and `a % 0.0` is `nan`;
  - prefix `-` only flips the sign, and `-0.0` is negative zero;
  - comparing with `nan` gives 0 for `== < <= > >=` and 1 for `!=`;
  - `f32` rounds to single precision at each operation.
- `! && ||` take only `num`.
- These functions are declared and defined in module `std.num` (`tenon-std/src/num.tn`).

**Errors**

- `"x" == 3 compares text and num`
- `o == 3 compares num? and num: write (else D o)`: `X?` on one side and `X` on the other
- `(a 1) == (a 1): t has no eq: ...`
- `l < l` reports `l < l: [num] has no ord, though num has`
- `1 + "x" has operands of two types: num and text`
- `x / 0: / takes no literal 0 as its divisor`
- `1.0 && 1` reports `&& needs a num; 1.0 gives f64`, as `!1.0` does: the other side of the `==` in the body of `&&` is not an operand ([Function definitions](functions.md#inline) section 4)

</details>

<a id="numeric-functions"></a>
## 3. Numeric functions, else, same, any and all

A numeric function (a function that gives a number) computes on each call and stores nothing.

- The value given to a numeric function goes through a junction ([Evaluation](evaluation.md#junctions) section 3): one whose last parameter is `num` goes through `map` on a list and gives `[num]`.
- Those junction definitions write no junction for `X?`, so a `num?` (as `list.index` gives) is not given to a function that wants `num`. For the value it carries, write `else` or `case`.
- `(list.index I R)` is element `I` (from 0) of `R` and gives `a?`; when `I` is out of range, it is none.
- `(else D X)` is the value of `X` when it has one, and `D` when it is none.
- `(same r x)` (module `std.pipe`, `(same r:a? x:a?) num where a: eq`) is 1 when `r` and `x` both have values and the two values are equal ([Values, types and pipelines](pipeline.md#equality-printing) section 5), and 0 when either is none.
- `(any C)`: some element on its own satisfies `C`. `(all C)`: the list is not empty and every element on its own satisfies it. `C` is `a->num`; both give 0 on an empty list.
- **Variables as operands**: a variable used as an operand reads its currently bound value: `l |> (filter (id <= keep))` is `[1]` when `keep = 1`.

```tenon
l |> inc                                      # [2, 3]
l |> big                                      # [0, 0]
(list.index 1 l) |> (case some inc none 0)    # 3
(print (any (id > 1) l) (all (id > 1) l) (any 1 l))   # writes 1 0 1
```

<details>
<summary>Examples</summary>

```tenon
(else 7 (list.index 5 l))                         # 7
l |> (index 0) |> (else 7)                        # 1
(same (list.index 0 l) (list.index 0 l))          # 1
(same (list.index 5 l) (list.index 5 l))          # 0: both are none
```

</details>

For the functions of std's modules, see [The standard library (std)](std.md); for the functions of libraries a host registers, see each library's documentation.

<details>
<summary>Details</summary>

**Junctions**

- So giving a list where `num` is wanted is an error; write out the element. Such places are a condition, an operand of an operator, a `num` parameter, and the right side of a global variable that holds `num`.
- Giving `num?` where `num` is wanted is a check error ([Evaluation](evaluation.md#convert) section 3.3). Such places are an operand of an operator (`==` and `!=` too), a condition, a `num` parameter, and a global variable that holds `num`. For a number, use `(else D X)` to write out the number to use for none.

**Empty lists**

- A numeric function whose last parameter is a list (`any`, `all`) evaluates as usual on an empty list and gives 0.
- Where an empty list needs handling, write it out: `((else 9223372036854775807 (index 0)) < (else 9223372036854775807 (index 0 old)))` (false when the list is empty), `(if (any 1) ...)`.
- The start of the program's top level has no previous step's output, which is not an empty list ([Evaluation](evaluation.md#top-level) section 6).
- To evaluate on an empty list, start from an empty list: after `e = (l |> (filter 0))`, `(print (any 1 e))` writes 0. (The type of a global variable must be fixed by its definition, and the `[a]` that `empty` gives cannot fix it.)

**Functions with parameters**

- `(list.index I R)`: when `R` is not written, it reads the previous step's output: `(index 0)` is the first element of the previous step's output.
- `(else D X)`:
  - It is the `@inline` definition `(def @inline (else d x) (case (some v) v none d x))` of module `std.opt`, expanded at the call site and used as `(else d:a x:a?) a`.
  - `D` is a value parameter and, like all value parameters, is evaluated at each call ([Function definitions](functions.md#value-params) section 2.1).
  - `X` is the last parameter: `(index 0) |> (else 7)` is the same as `(else 7 (index 0))`.
- `(same r x)`:
  - It is written `(same (index 0 R) (index 0))`, and in `filter` `(same (index 0 R))`, where the element goes through `@convert some` as a `some`: `l |> (filter (same (index 0 l)))` is `[1]`.
  - So `(same (index 0 R) (index 0))` on the first elements of two empty lists is 0.
- `(any 1)` is just "the list is not empty".

</details>

<a id="parenthesized"></a>
## 4. Pipelines in parentheses

**A pipeline in parentheses** is an ordinary sequence: it gives the value its last step gives, whatever the type ([Evaluation](evaluation.md#passing) section 2).

- Parentheses that hold a `|>` not inside deeper parentheses make such a pipeline.
- The last step can give a number, text (`(t |> show)`), a list or another value. A number is a number on one element and `[num]` through `map` on a list: `l |> (inc |> inc)` is `[3, 4]`.
- It can be written wherever the type it gives connects, as the check decides: the right side of an assignment `x = (inc |> inc)`, a value parameter `(list.index (inc |> inc) l)`, an operand of an operator `((inc |> inc) < inc)`, the condition of `filter`, `any` or `all`.
- It runs starting from the previous step's output; `(t |> inc |> inc)`, which starts with a value, starts from that value. In `filter`, `any` and `all`, it runs on each element separately.
- Its steps are steps of the run they are in: they read and write the local variables and parameters of that run (after `((t = inc |> inc) > 0)`, `t` can be read).

```tenon
3 |> ((t = inc |> inc) > 0) |> (print t)            # writes 4, gives 1
(print (3 |> big) "B" (3 |> (keep = 5 |> big)))     # writes 1 B 0
3 |> n = (keep = 5 |> big) |> (print "B" n)         # writes B 0, gives 3
```

<details>
<summary>Details</summary>

**The last step**

- A last step that gives a number may be a numeric function, or a function that returns a number, possibly with operations: `l |> (else 0 (index 0)) > 3`.

**Where it can be written**

- Also a value parameter of a `def`; and in a condition: `l |> (filter ((inc |> inc) > 3))` is `[2]`.

**How it runs**

- The final number is computed on the values at that time.
- As in any sequence, assignments in earlier steps also take effect for the last step that gives the number.
- Bindings of global variables inside it last until the whole pipeline ends; bindings of local variables inside it stay in the run it is in ([Variables and scope](variables.md#global-scope) sections 1 and 5). So the `t` above can be read afterwards.

**Printing**

- When a program is printed, it is written as written: `(f ((g x) |> h))` and `((g x) |> h |> f)` each as written.
- Calls of functions whose names are operator names are written infix or prefix and parenthesized by the declarations visible where they are printed ([Lexical structure and syntax](syntax.md#fixity) section 7), not by types.

</details>
