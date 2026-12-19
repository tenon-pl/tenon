# Examples

Each example is a whole program that runs on its own with `tenon FILE.tn`. The block after it is what `tenon` writes: the lines `print` writes, then the program's value. Each Rules line links the rules it uses.

<a id="hello"></a>
## 1. Print lines and give a value

`print` writes its values on one line, separated by spaces. The program's value is the value of its last statement, written after everything `print` writes.

```tenon program
(print "hello," "world")
n = 6
n * 7
```

```text
hello, world
42
```

Rules: [Programs](program.md#command) section 4, [Evaluation](evaluation.md#top-level) section 6, [The standard library (std)](std.md#io) section 6

<a id="lists"></a>
## 2. Filter, transform and sum a list

The first two lines say how a step's value goes to the next step. Tenon has none of these built in, so a program writes the ones it uses: `apply` hands a value to a step as it is, and `map` hands a list to a step that takes one element, element by element. So `|> square` squares each element, and `|> (sum 0)` gets the whole list, since `sum` takes a list. There are no loops: `upto` and `sum` call themselves.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(def (upto n:num) [n] |> (if (n <= 1) id (list.concat (upto (n - 1)))))
(def (odd n:num) n - n / 2 * 2 == 1)
(def (square n:num) n * n)
(def (sum i:num l:[num]) (case (some v) v + (sum (i + 1) l) none 0 (list.index i l)))

xs = (upto 10)
(print xs)
(print (xs |> (list.filter odd)))
(print (xs |> (list.filter odd) |> square))
xs |> (list.filter odd) |> square |> (sum 0)
```

```text
[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
[1, 3, 5, 7, 9]
[1, 9, 25, 49, 81]
165
```

Rules: [Evaluation](evaluation.md#choosing) section 3.2, [The standard library (std)](std.md#list) section 3, [Function definitions](functions.md#redefinition-recursion) section 6

<a id="missing"></a>
## 3. Handle a value that may be missing

`list.index` gives a `num?`: a number, or `none` when there is no such element. A `num?` does not go where a `num` is needed; `else` gives a default, and `case` takes it apart.

```tenon program
(def @junction (apply step x) (step x))

(def (first_over k:num l:[num]) (list.index 0 (list.filter (id > k) l)))
(def (say o:num?) (case (some v) (print "found" v) none (print "nothing found") o))

xs = [3, 8, 12]
(print (first_over 5 xs) (first_over 50 xs))
(print (else 0 (first_over 5 xs)) (else 0 (first_over 50 xs)))
(say (first_over 5 xs))
(say (first_over 50 xs))
```

```text
8 none
8 0
found 8
nothing found
```

Rules: [Values, types and pipelines](pipeline.md#opt) section 3, [Expressions](expressions.md#numeric-functions) section 3, [Sum types, case and type definitions](sums.md#case) section 4

<a id="sum-types"></a>
## 4. Define a type with several kinds of values

A sum type lists its tags, each carrying a value or nothing. `case` runs the first branch whose pattern the value has, and `_` covers the values left. `@derive show` lets `print` write the values.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(type @derive show shape <circle: num | rect: (num, num) | dot>)

(def (area s:shape) (case (circle r) 3 * r * r (rect (w, h)) w * h dot 0 s))
(def (corners s:shape) (case rect 4 _ 0 s))

shapes = [(circle 2), (rect (3, 4)), dot]
(print shapes)
(print (shapes |> area))
(print (shapes |> corners))
```

```text
[(circle 2), (rect (3, 4)), dot]
[12, 12, 0]
[0, 4, 0]
```

Rules: [Sum types, case and type definitions](sums.md#sum-types) sections 1 and 4, [Traits and impls](traits.md#derive) section 8

<a id="records"></a>
## 5. Keep a record and change one field

A tag can name the positions of what it carries. `.balance` reads a field, and `(.balance = ...)` gives a copy with that field changed; on a list, both work on each element.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(type @derive show account <acc: (name: text, balance: num)>)

(def (deposit n:num a:account) a |> (.balance = .balance + n))

ann = (acc (.name = "ann", .balance = 10))
(print ann)
(print (.name ann) (.balance ann))
(print (ann |> (deposit 5)))
(print (ann |> (.name = "bob", .balance = 0)))
both = [ann, (acc ("cy", 70))]
(print (both |> (deposit 1) |> .balance))
(print (both |> (list.filter (.balance > 50)) |> .name))
```

```text
(acc (.name = ann, .balance = 10))
ann 10
(acc (.name = ann, .balance = 15))
(acc (.name = bob, .balance = 0))
[11, 71]
[cy]
```

Rules: [Sum types, case and type definitions](sums.md#fields) section 8

<a id="tuples"></a>
## 6. Return two values at once

A tuple puts a few values of any types together. `(q, r) = ...` takes it apart, and a tuple given to a call that lacks two parameters fills both.

```tenon program
(def @junction (apply step x) (step x))

(def (divmod a:num b:num) (a / b, a - a / b * b))
(def (swap p) (a, b) = p |> (b, a))

(q, r) = (divmod 17 5)
(print q r)
(print ((17, 5) |> divmod))
(print (swap ("ann", 30)))
(print ((divmod 100 7) |> swap))
```

```text
3 2
(3, 2)
(30, ann)
(2, 14)
```

Rules: [Tuples](tuples.md#binding) sections 3 and 4, [Evaluation](evaluation.md#missing-args) section 1

<a id="patterns"></a>
## 7. Match values by patterns

A pattern can hold patterns: a tag, what it carries, the positions of a tuple and the fields of a tag, to any depth. The branches of `case` are tried in order, so `tell` finds the kind of event, whether something was clicked and which shape that is in one `case`. A tuple written as the value takes two values apart at once, as in `total`. A name binds what stands at its place, and `_` takes anything. The check tells every value the branches leave out. A tuple that always fits needs no `case`: `((a, b), c) = ...` takes it apart.

```tenon program
(def @junction (apply step x) (step x))

(type @derive show shape <circle: (r: num) | rect: (w: num, h: num)>)
(type event <click: ((num, num), shape?) | key: text | close>)
(type @derive show stack <end | on: (num, stack)>)

(def (tell e:event)
  (case (click (_, none)) (print "clicked on nothing")
        (click ((x, y), (some (circle (r = .r))))) (print "a circle of radius" r "at" x y)
        (click (_, (some (rect (w = .w, h = .h))))) (print "a rectangle of area" (w * h))
        (key k) (print "key" k)
        _ (print "something else") e))

(def (total a:num? b:num?)
  (case ((some x), (some y)) x + y
        ((some x), none) x
        (none, (some y)) y
        _ 0 (a, b)))

(def (add_top s:stack)
  (case (on (a, (on (b, rest)))) (on (a + b, rest))
        _ s s))

(tell (click ((3, 4), (some (circle (.r = 5))))))
(tell (click ((0, 0), (some (rect (.w = 2, .h = 6))))))
(tell (click ((9, 9), none)))
(tell (key "q"))
(tell close)
(print (total (some 1) (some 2)) (total none (some 2)) (total none none))
(print (add_top (on (1, (on (2, (on (3, end))))))) (add_top (on (1, end))))
((a, b), c) = ((1, 2), 3)
(print a b c)
```

```text
a circle of radius 5 at 3 4
a rectangle of area 12
clicked on nothing
key q
something else
3 2 0
(on (3, (on (3, end)))) (on (1, end))
1 2 3
```

Rules: [Sum types, case and type definitions](sums.md#case) sections 4 and 8, [Tuples](tuples.md#binding) section 3

<a id="recursion"></a>
## 8. Loop with recursion

A loop is a function that calls itself. `(if C A B x)` runs `C` on `x`, then `A` or `B` on `x`; a branch that is a value just gives it. A call that is the last thing a function does adds no level, so `count_down` runs a million rounds.

```tenon program
(def (fact n:num) (if (n <= 1) 1 (n * (fact (n - 1))) n))
(def (fib n:num a:num b:num) (if (n == 0) a (fib (n - 1) b (a + b)) n))
(def (count_down n:num steps:num) (if (n == 0) steps (count_down (n - 1) (steps + 1)) n))

(print (fact 10))
(print (fib 90 0 1))
(print (count_down 1000000 0))
```

```text
3628800
2880067194370816120
1000000
```

Rules: [Function definitions](functions.md#redefinition-recursion) section 6, [The standard library (std)](std.md#num) section 5

<a id="functions"></a>
## 9. Pass functions around and make new ones

A call that leaves out its last parameters is a function value: `(add 10)` adds 10, `(between 3 8)` tests a number. An expression written where a function is taken, such as `(id * 2 < 10)`, is a function of the value it is given. `adder` gives a function that keeps its `k`.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(def (add k:num n:num) n + k)
(def (between lo:num hi:num n:num) n >= lo && n <= hi)
(def (twice f n) (f (f n)))
(def (adder k:num) (add k))

add10:num->num = (add 10)
(print (add10 1) (twice add10 1) (twice (twice (add 1)) 0))
xs = [2, 7, 4]
(print (list.filter (between 3 8) xs))
(print (list.filter (id * 2 < 10) xs))
(print (xs |> (add 100)))
plus3:num->num = (adder 3)
(print (xs |> plus3))
```

```text
11 21 4
[7, 4]
[2, 4]
[102, 107, 104]
[5, 10, 7]
```

Rules: [Evaluation](evaluation.md#partial) section 8, [Function definitions](functions.md#function-values) section 8, [Function definitions](functions.md#calls-closures) section 3

<a id="traits"></a>
## 10. Give several types one operation

A trait names an operation, and each `impl` writes it for one type. `@derive` writes `eq`, `ord` and `show` for a type. `total` works for a list of anything with `points`; its constraint `where a: points` is inferred, not written.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(type @derive eq @derive ord @derive show suit <clubs | hearts | spades>)
(type @derive show card <card: (rank: num, suit: suit)>)

(trait (points a) (points x:a) num)
(impl (points suit) (def (points s) (case hearts 1 _ 0 s)))
(impl (points card) (def (points c) (.rank c) * (points (.suit c))))
(impl (points [a]) (def (points l) (total 0 l 0)))

(def (total acc l i) (case (some v) (total (acc + (points v)) l (i + 1)) none acc (list.index i l)))

hand = [(card (3, hearts)), (card (12, spades)), (card (7, hearts))]
(print hearts (hearts == spades) (clubs < hearts))
(print (hand |> .suit |> list.distinct))
(print (points hand))
```

```text
hearts 0 1
[hearts, spades]
10
```

Rules: [Traits and impls](traits.md#trait) sections 1–3 and [8](traits.md#derive)

<a id="settings"></a>
## 11. Change a setting for part of a run

A variable defined at the top level is global, and a function reads the value its callers last gave it. An assignment inside parentheses or inside a function lasts only to their end. A number used as a switch is on when it is not 0.

```tenon program
(def @junction (apply step x) (step x))

tax = 20
verbose = 0

(def (price n:num) n |> (if verbose (print "net" id "tax" id * tax / 100) id) |> id + id * tax / 100)
(def (cheap n:num) tax = 5 |> (price n))

(print (price 50))
(print (tax = 10 |> (price 50)) (cheap 50))
(print (price 50))
(print (verbose = 1 |> (price 50)))
```

```text
60
55 52
60
net 50 tax 10
60
```

Rules: [Variables and scope](variables.md#global-scope) sections 1 and [4](variables.md#switches)

<a id="modules"></a>
## 12. Split a program into files

`(import geometry)` reads `geometry.tn` from the program's directory and makes its names visible. A file uses the junctions it defines, and those written with `@export` in the files it imports itself, so both files import `flow.tn`. Save the three blocks as `flow.tn`, `geometry.tn` and a program file beside them.

```tenon program
# flow.tn
(def @export @junction (apply step x) (step x))
(def @export @junction (map step l) (list.map step l))
```

```tenon program
# geometry.tn
(import flow)

(type @derive show point <pt: (x: num, y: num)>)
origin = (pt (0, 0))
(def (moved dx:num dy:num p:point) p |> (.x = .x + dx, .y = .y + dy))
(def (dist2 p:point) (.x p) * (.x p) + (.y p) * (.y p))
```

```tenon program
(import flow)
(import geometry)

p = (origin |> (moved 3 4))
(print p (dist2 p))
ps = [p, origin]
(print (ps |> (moved 1 1) |> dist2))
```

```text
(pt (.x = 3, .y = 4)) 25
[41, 2]
```

Rules: [Names and modules](modules.md#import) section 3

<a id="junctions"></a>
## 13. Choose how values flow between steps

A program can hand values on in more ways than `apply` and `map`. With these four junctions a number goes to a step as it is; a list goes element by element, and the results are collected (`map`), joined where the step gives a list (`each`), or kept only where the step gives a value (`keep_some`). For each step the most specific junction that fits is chosen before the program runs.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))
(def @junction (each step l) (list.flat_map step l))
(def @junction (keep_some step l) (list.filter_map step l))

(def (upto n:num) [n] |> (if (n <= 1) id (list.concat (upto (n - 1)))))
(def (square n:num) n * n)
(def (twice n:num) [n, n])
(def (half n:num) (if (n - n / 2 * 2 == 0) (some (n / 2)) none n))

(print (4 |> square))
(print ((upto 4) |> square))
(print ((upto 4) |> twice))
(print ((upto 4) |> half))
(print ((upto 3) |> upto))
```

```text
16
[1, 4, 9, 16]
[1, 1, 2, 2, 3, 3, 4, 4]
[1, 2]
[1, 1, 2, 1, 2, 3]
```

Rules: [Evaluation](evaluation.md#junctions) section 3, [Function definitions](functions.md#junction-defs) section 10

<a id="trace"></a>
## 14. Trace every step of a pipeline

A junction is ordinary code that runs between two steps, so it can do more than call the step. This `apply` prints each value before handing it on.

```tenon program
(def @junction (apply step x) (print "  gets" x) |> (step x))

(def (inc n:num) n + 1)
(def (double n:num) n * 2)

3 |> inc |> double |> inc
```

```text
  gets 3
  gets 4
  gets 8
9
```

Rules: [Function definitions](functions.md#junction-defs) section 10, [Evaluation](evaluation.md#passing) section 2

<a id="errors"></a>
## 15. Stop a pipeline at the first error

Here each check gives a `result`. The junction `then` hands the value inside an `ok` to the next check, and `lift` does the same for steps that give a plain number. An `err` is passed on as it is, and the steps after it are not run. `tried` itself is a plain pipeline.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (then step r) (case (ok v) (step v) (err m) (err m) r))
(def @junction (lift step r) (case (ok v) (ok (step v)) (err m) (err m) r))

(def (positive n:num) (if (n > 0) ok (err "not positive") n))
(def (at_most k:num n:num) (if (n <= k) ok (err "too big") n))
(def (half n:num) (if (n - n / 2 * 2 == 0) (ok (n / 2)) (err "odd") n))
(def (tried n:num) n |> positive |> (at_most 100) |> half |> (id * 10))
(def (said r) (case (ok n) (show n) (err why) why r))

(print (said (tried 42)))
(print (said (tried 0)))
(print (said (tried 500)))
(print (said (tried 7)))
```

```text
210
not positive
too big
odd
```

Rules: [Evaluation](evaluation.md#examples) section 9, [Function definitions](functions.md#junction-defs) section 10

<a id="objects"></a>
## 16. Bind data and functions together

A field can hold a function, so a value can carry its own methods, like an object. `square` and `rect` each fill `scale` with a function that remembers their sizes and builds a new shape of their own kind. The code that uses a shape does not know which kind it has. For the same with a trait, see [section 9](#traits).

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(type shape <shape: (name: text, area: num, scale: num->shape)>)

(def (square s:num) (shape (.name = "square", .area = s * s, .scale = (square (s * id)))))
(def (rect w:num h:num) (shape (.name = "rect", .area = w * h, .scale = (rect (w * id) (h * id)))))
(def (scale k:num o:shape) f:num->shape = (.scale o) |> (f k))

sq = (square 3)
(print (.name sq) (.area sq))
(print (sq |> (scale 2) |> .area))
shapes = [sq, (rect 2 5)]
(print (shapes |> .name) (shapes |> .area))
(print (shapes |> (scale 10) |> .area))
```

```text
square 9
36
[square, rect] [9, 10]
[900, 1000]
```

Rules: [Sum types, case and type definitions](sums.md#fields) section 8, [Function definitions](functions.md#function-values) section 8, [recursive types](sums.md#type-definitions) section 2

<a id="operators"></a>
## 17. Define your own operators

An `impl` of `plus` gives `+` to a new type, and one of `arith` gives `- * / %`. An `(infix ...)` declaration makes a new operator, with its associativity and level: `<.>` binds tighter than `+`, and `..` builds a range.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))

(type @derive eq @derive show vec <v: (x: num, y: num)>)

(impl (plus vec) (def (+ a b) (v ((.x a) + (.x b), (.y a) + (.y b)))))
(impl (arith vec)
  (def (- a b) (v ((.x a) - (.x b), (.y a) - (.y b))))
  (def (* a b) (v ((.x a) * (.x b), (.y a) * (.y b))))
  (def (/ a b) (v ((.x a) / (.x b), (.y a) / (.y b))))
  (def (% a b) (v ((.x a) % (.x b), (.y a) % (.y b))))
  (def @prefix (- a) (v (-(.x a), -(.y a)))))

(infix left 6 <.>)
(def (<.> a:vec b:vec) (.x a) * (.x b) + (.y a) * (.y b))

(infix none 4 ..)
(def (.. a:num b:num) [b] |> (if (b <= a) id (list.concat (a .. b - 1))))
(def (square n:num) n * n)

p = (v (1, 2))
q = (v (3, 4))
(print (p + q) (q - p) (p + q == (v (4, 6))))
(print (p <.> q) (1 + p <.> q))
(print (1 .. 5) ((1 .. 5) |> square))
```

```text
(v (.x = 4, .y = 6)) (v (.x = 2, .y = 2)) 1
11 12
[1, 2, 3, 4, 5] [1, 4, 9, 16, 25]
```

Rules: [Lexical structure and syntax](syntax.md#fixity) section 7, [Traits and impls](traits.md#builtin-traits) section 7, [Function definitions](functions.md#def) section 1

<a id="tree"></a>
## 18. Write a generic data structure

A type can take a type parameter and refer to itself. No types are written in `insert`: the check infers `(insert x:a t:(tree a)) (tree a) where a: ord`, so one tree holds numbers and another text.

```tenon program
(def @junction (apply step x) (step x))

(type @derive show (tree a) <leaf | node: ((tree a), a, (tree a))>)

(def (insert x t)
  (case leaf (node (leaf, x, leaf))
        (node (l, v, r)) (if (x < v) (node ((insert x l), v, r)) (if (v < x) (node (l, v, (insert x r))) id) t) t))

(def (items t)
  (case leaf empty
        (node (l, v, r)) (list.concat (items l) (list.concat [v] (items r))) t))

(def (add_all l i t) (case (some x) (add_all l (i + 1) (insert x t)) none t (list.index i l)))

nums = [5, 2, 8, 2]
(print (items (add_all nums 0 leaf)))
(print (leaf |> (insert "pear") |> (insert "apple") |> (insert "fig") |> items))
(print (leaf |> (insert 3) |> (insert 1)))
```

```text
[2, 5, 8]
[apple, fig, pear]
(node ((node (leaf, 1, leaf)), 3, leaf))
```

Rules: [Sum types, case and type definitions](sums.md#type-definitions) section 2, [Function definitions](functions.md#untyped-params) section 2.3, [Traits and impls](traits.md#constraints) section 3

<a id="expressions"></a>
## 19. Evaluate and differentiate expressions

An expression is a tree of a recursive sum type. `eval` computes it for a value of `var`, and `deriv` gives its derivative, with `plus` and `times` dropping the terms that are 0 and the factors that are 1.

```tenon program
(def @junction (apply step x) (step x))

(type @derive eq @derive show expr <lit: num | var | add: (expr, expr) | mul: (expr, expr)>)

(def (eval x:num e:expr)
  (case (lit n) n
        var x
        (add (a, b)) (eval x a) + (eval x b)
        (mul (a, b)) (eval x a) * (eval x b) e))

(def (deriv e:expr)
  (case (lit _) (lit 0)
        var (lit 1)
        (add (a, b)) (plus (deriv a) (deriv b))
        (mul (a, b)) (plus (times (deriv a) b) (times a (deriv b))) e))

(def (plus a b) (if (a == (lit 0)) b (if (b == (lit 0)) a (add (a, b))) a))
(def (times a b) (if (a == (lit 0) || b == (lit 0)) (lit 0) (if (a == (lit 1)) b (if (b == (lit 1)) a (mul (a, b)))) a))

f = (add ((mul (var, var)), (mul ((lit 3), var))))
(print (eval 2 f))
(print (deriv f))
(print (eval 2 (deriv f)))
```

```text
10
(add ((add (var, var)), (lit 3)))
7
```

Rules: [Sum types, case and type definitions](sums.md#case) section 4, [Traits and impls](traits.md#derive) section 8

<a id="state-machine"></a>
## 20. Run a state machine over a list of events

`next` takes a state and one event, and its `case` takes the two apart at once; `_` keeps the state for every other event. The junction `run` folds a whole list of events through it, so `(opened, press)` and `(opened, events)` go to the same step.

```tenon program
(def @junction (apply step x) (step x))
(def @junction (run step t) (st, es) = t |> (fold step st es 0))
(def (fold f st es i) (case (some e) (fold f (f (st, e)) es (i + 1)) none st (list.index i es)))

(type @derive show door <opened | closed | locked>)
(type @derive show event <press | pull | lock | unlock>)

(def (next d:door e:event)
  (case (opened, press) closed
        (closed, pull) opened
        (closed, lock) locked
        (locked, unlock) closed
        _ d (d, e)))

(print ((opened, press) |> next))
events = [press, lock, pull, unlock]
(print ((opened, events) |> next))
```

```text
closed
closed
```

Rules: [Function definitions](functions.md#junction-defs) section 10, [Evaluation](evaluation.md#junction-site) section 3.1, [Sum types, case and type definitions](sums.md#case) section 4

<a id="rust-host"></a>
## 21. Run Tenon from a Rust program

A Rust program installs std and its own libraries, then reads, checks and runs programs, and collects what they print. The example of [How a host registers](host.md) section 2 registers a library, and that of section 6 runs a program; both are taken from the tests. To compile a Tenon program to Rust instead, see [How a host registers](host.md#rust) section 10.

<a id="python-host"></a>
## 22. Run Tenon from Python

The Python module `tenon` runs a program and gives its value as a Python value: `tenon.run("1 + 2")` gives `3`. How to build and install it is in [Python bindings](python.md#build) section 1, and its functions and their examples in [section 2](python.md#api).

<a id="rust-crates"></a>
## 23. Call a Rust crate from Tenon

A `.tn` file can declare a Rust crate and the functions it uses, and `tenonc build` builds a program that calls them, with no glue code. [Using Rust libraries: tenonc](tenonc.md#example) section 1 shows a program using the `regex` crate, and [`examples/regex`](https://github.com/tenon-pl/tenon/tree/master/examples/regex) holds one to build.
