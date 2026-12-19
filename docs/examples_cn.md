# 例子

每个例子都是完整的程序，用 `tenon FILE.tn` 就能单独运行。它后面那块是 `tenon` 写出的内容：先是 `print` 写的行，再是程序的值。每个“规则”行链到它用到的规则。

<a id="hello"></a>
## 1. 打印几行，给出一个值

`print` 把它的值写在一行里，用空格隔开。程序的值是最后一条语句的值，写在 `print` 写的一切之后。

```tenon program
(print "hello," "world")
n = 6
n * 7
```

```text
hello, world
42
```

规则：《[程序](program_cn.md#command)》 第 4 节，《[求值](evaluation_cn.md#top-level)》 第 6 节，《[标准库](std_cn.md#io)》 第 6 节

<a id="lists"></a>
## 2. 过滤、变换、求和一个列表

头两行说一步的值怎样交给下一步。Tenon 没有内置这样的定义，程序自己写要用的：`apply` 把值原样交给一步，`map` 把列表逐个元素交给只要一个元素的步骤。所以 `|> square` 给每个元素求平方，而 `|> (sum 0)` 拿到整个列表，因为 `sum` 要的是列表。没有循环：`upto` 和 `sum` 调用自己。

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

规则：《[求值](evaluation_cn.md#choosing)》 第 3.2 节，《[标准库](std_cn.md#list)》 第 3 节，《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节

<a id="missing"></a>
## 3. 处理可能没有的值

`list.index` 给出 `num?`：一个数，没有这个元素时是 `none`。`num?` 不能给要 `num` 的地方；`else` 给一个默认值，`case` 把它拆开。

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

规则：《[值、类型和管线](pipeline_cn.md#opt)》 第 3 节，《[表达式](expressions_cn.md#numeric-functions)》 第 3 节，《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节

<a id="sum-types"></a>
## 4. 定义有几种值的类型

和类型列出它的标签，每个标签带一个值或什么也不带。`case` 运行第一个模式和值相符的分支，`_` 管剩下的值。`@derive show` 让 `print` 能写这些值。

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

规则：《[和类型、case 和类型定义](sums_cn.md#sum-types)》 第 1、4 节，《[trait 和实现](traits_cn.md#derive)》 第 8 节

<a id="records"></a>
## 5. 存一条记录，改其中一个字段

标签可以给它带的值的各位置起名字。`.balance` 读一个字段，`(.balance = ...)` 给出改了这个字段的副本；用在列表上时，两者都对每个元素做。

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

规则：《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节

<a id="tuples"></a>
## 6. 一次返回两个值

元组把几个任意类型的值放在一起。`(q, r) = ...` 把它拆开；元组交给缺两个参数的调用时填入这两个参数。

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

规则：《[元组](tuples_cn.md#binding)》 第 3、4 节，《[求值](evaluation_cn.md#missing-args)》 第 1 节

<a id="patterns"></a>
## 7. 用模式匹配值

模式里可以再写模式：标签、标签带的值、元组的各个位置、标签的字段，几层都行。`case` 的分支按次序试，所以 `tell` 用一个 `case` 就分出是哪种事件、有没有点中东西、点中的是哪种图形。把元组写成被拆的值，就能同时拆两个值，如 `total`。名字绑定它那个位置的值，`_` 接受任何值。分支漏掉的值，检查都会指出来。总是合得上的元组不用 `case`：`((a, b), c) = ...` 就把它拆开。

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

规则：《[和类型、case 和类型定义](sums_cn.md#case)》 第 4、8 节，《[元组](tuples_cn.md#binding)》 第 3 节

<a id="recursion"></a>
## 8. 用递归写循环

循环是调用自己的函数。`(if C A B x)` 在 `x` 上运行 `C`，再在 `x` 上运行 `A` 或 `B`；是一个值的分支就给出这个值。函数最后做的那个调用不加层数，所以 `count_down` 能跑一百万轮。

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

规则：《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节，《[标准库](std_cn.md#num)》 第 5 节

<a id="functions"></a>
## 9. 传递函数，造出新的函数

少写最后几个参数的调用是函数值：`(add 10)` 加 10，`(between 3 8)` 检查一个数。写在要函数的地方的表达式，如 `(id * 2 < 10)`，是它拿到的值的函数。`adder` 给出一个记住自己的 `k` 的函数。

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

规则：《[求值](evaluation_cn.md#partial)》 第 8 节，《[函数定义](functions_cn.md#function-values)》 第 8 节，《[函数定义](functions_cn.md#calls-closures)》 第 3 节

<a id="traits"></a>
## 10. 给几种类型同一个操作

trait 给一个操作起名字，每个 `impl` 为一种类型写出它。`@derive` 为一种类型写出 `eq`、`ord` 和 `show`。`total` 对任何有 `points` 的东西的列表都能用；它的约束 `where a: points` 是推断出来的，不用写。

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

规则：《[trait 和实现](traits_cn.md#trait)》 第 1–3 节和[第 8 节](traits_cn.md#derive)

<a id="settings"></a>
## 11. 只在一段运行里改一个设定

顶层定义的变量是全局变量，函数读到的是调用它的地方最近给它的值。括号里或函数里的赋值只到它们结束为止。当开关用的数不是 0 时为开。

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

规则：《[变量与作用域](variables_cn.md#global-scope)》 第 1 节和[第 4 节](variables_cn.md#switches)

<a id="modules"></a>
## 12. 把程序分成几个文件

`(import geometry)` 从程序所在目录读进 `geometry.tn`，让它的名字可见。一个文件用它自己定义的接点，和它自己导入的文件里写了 `@export` 的接点，所以两个文件都导入 `flow.tn`。把三块分别存成 `flow.tn`、`geometry.tn` 和旁边的一个程序文件。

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

规则：《[名字和模块](modules_cn.md#import)》 第 3 节

<a id="junctions"></a>
## 13. 决定值怎样在步骤之间流动

程序传值的方式不止 `apply` 和 `map`。有了这四个接点，数原样交给一步；列表逐个元素交过去，结果收集起来（`map`）、在步骤给出列表时连起来（`each`），或者只留下步骤给出值的那些（`keep_some`）。每一步在程序运行前选定合得上的最具体的接点。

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

规则：《[求值](evaluation_cn.md#junctions)》 第 3 节，《[函数定义](functions_cn.md#junction-defs)》 第 10 节

<a id="trace"></a>
## 14. 跟踪管线的每一步

接点是在两步之间运行的普通代码，所以它能做的不止调用下一步。这个 `apply` 在交出每个值之前把它打印出来。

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

规则：《[函数定义](functions_cn.md#junction-defs)》 第 10 节，《[求值](evaluation_cn.md#passing)》 第 2 节

<a id="errors"></a>
## 15. 在第一个错误处停下管线

这里每个检查给出一个 `result`。接点 `then` 把 `ok` 里的值交给下一个检查，`lift` 对给出普通数的步骤做同样的事。`err` 原样传下去，后面的步骤不运行。`tried` 本身只是一条普通的管线。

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

规则：《[求值](evaluation_cn.md#examples)》 第 9 节，《[函数定义](functions_cn.md#junction-defs)》 第 10 节

<a id="objects"></a>
## 16. 把数据和函数绑在一起

字段可以存函数，所以一个值可以带着自己的方法，像对象一样。`square` 和 `rect` 各自往 `scale` 里放一个函数，它记住自己的尺寸，造出同一种的新形状。用形状的代码不知道手上的是哪一种。用 trait 做同样的事见[第 9 节](#traits)。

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

规则：《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节，《[函数定义](functions_cn.md#function-values)》 第 8 节，[递归类型](sums_cn.md#type-definitions)第 2 节

<a id="operators"></a>
## 17. 定义自己的运算符

`plus` 的 `impl` 让新类型也能用 `+`，`arith` 的让它能用 `- * / %`。`(infix ...)` 声明一个新运算符和它的结合方向、层级：`<.>` 比 `+` 结合得紧，`..` 造出一个范围。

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

规则：《[词法和语法](syntax_cn.md#fixity)》 第 7 节，《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节，《[函数定义](functions_cn.md#def)》 第 1 节

<a id="tree"></a>
## 18. 写一个泛型的数据结构

类型可以带类型参数，也可以引用自己。`insert` 里一个类型也没写：检查推断出 `(insert x:a t:(tree a)) (tree a) where a: ord`，所以一棵树存数，另一棵存文本。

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

规则：《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节，《[函数定义](functions_cn.md#untyped-params)》 第 2.3 节，《[trait 和实现](traits_cn.md#constraints)》 第 3 节

<a id="expressions"></a>
## 19. 对表达式求值、求导

表达式是一个递归和类型的树。`eval` 对 `var` 的一个值算出它，`deriv` 给出它的导数，其中 `plus` 和 `times` 去掉为 0 的项和为 1 的因子。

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

规则：《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节，《[trait 和实现](traits_cn.md#derive)》 第 8 节

<a id="state-machine"></a>
## 20. 让状态机跑过一串事件

`next` 拿一个状态和一个事件，它的 `case` 把两者一起拆开；别的事件由 `_` 保持原来的状态。接点 `run` 让整串事件依次经过它，所以 `(opened, press)` 和 `(opened, events)` 交给的是同一个步骤。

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

规则：《[函数定义](functions_cn.md#junction-defs)》 第 10 节，《[求值](evaluation_cn.md#junction-site)》 第 3.1 节，《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节

<a id="rust-host"></a>
## 21. 在 Rust 程序里运行 Tenon

Rust 程序装上 std 和自己的库，再读入、检查、运行程序，收集它们打印的内容。《[宿主怎样登记](host_cn.md)》 第 2 节的例子登记一个库，第 6 节的例子运行一个程序；两者都取自测试。要把 Tenon 程序编译成 Rust，见《[宿主怎样登记](host_cn.md#rust)》 第 10 节。

<a id="python-host"></a>
## 22. 在 Python 里运行 Tenon

Python 模块 `tenon` 运行程序，把它的值作为 Python 的值给出：`tenon.run("1 + 2")` 给出 `3`。怎样构建和安装见《[Python 绑定](python_cn.md#build)》 第 1 节，它的函数和例子见[第 2 节](python_cn.md#api)。

<a id="rust-crates"></a>
## 23. 在 Tenon 里调用 Rust crate

一个 `.tn` 文件可以声明一个 Rust crate 和要用的函数，`tenonc build` 构建一个调用它们的程序，不用写胶水代码。《[用 Rust 库：tenonc](tenonc_cn.md#example)》 第 1 节给出一个用 `regex` crate 的程序，[`examples/regex`](https://github.com/tenon-pl/tenon/tree/master/examples/regex) 里有一个可以构建的。
