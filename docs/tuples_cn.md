# 元组

另见：《[值、类型和管线](pipeline_cn.md#values)》；元组在步骤之间怎样传见《[求值](evaluation_cn.md#tuples)》 第 7 节；《[和类型、case 和类型定义](sums_cn.md)》。

**元组**是固定个数（至少两个，没有上限）的值放在一起，每个位置有自己的类型，同 Haskell 的元组。

- 列表是一种类型的元素的有序序列，可以重复。
- 元组按位置存值，各位置可以是任何类型：数、文本、列表、外部值、`X?`、函数值或别的元组。

本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和两个函数之后运行：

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
## 1. 元组的写法和类型

元组写成圆括号里用逗号隔开的值，每个位置读作一个值。

- `(a, b, c)`。靠逗号和调用 `(f x)`、加括号区分：`(a)` 仍是加括号。
- 类型写成 `(num, [text])`，凡是能写类型的地方都能写：参数 `lims:(num, num, num)`、`u:(num, text)`、函数类型里、`extern` 的参数和结果。位置可以是任何类型。
- 每个位置的读法同赋值的右边（《[变量与作用域](variables_cn.md#assignment-rhs)》 第 6 节）。位置的类型是检查给那个值的类型，不看写在那里的函数返回什么。
- **单独写在位置上的函数**由上一步的值填入，各位置用同一个值（《[求值](evaluation_cn.md#tuples)》 第 7 节）：`3 |> (inc, dbl)` 给出 `(4, 6)`。
- **含 `|>` 的管线**要加括号：`(a |> b, 1)` 报错。
- 写出的列表 `[a, b]` 的元素也按这些规则读，都属于同一个类型（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。
- **在要元组类型的地方写出的元组，每个位置各是一个地方**，同实参一样：照要的类型在那个位置上的类型读，它的值原样或经一个 `@convert` 给过去（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。`(def (f t:(num?, num)) t)` 之后，`(f (2, 1))` 给出 `(num?, num)` 类型的 `(2, 1)`。

<details>
<summary>例子</summary>

```tenon
3 |> (inc, dbl)                                          # (4, 6)
[1, 2] |> (inc, dbl)                                     # ([2, 3], [2, 4])：各自对每个元素运行
(def (twin n) (n, n + 1))
(twin 4)                                                 # (4, 5)
(def (score fs:(num->num, num) n) (h:num->num, k) = fs |> (h n) + k)
(score ((inc * 2), 3) 5)                                 # 15：位置 0 是 inc * 2 这个函数
```

</details>

<details>
<summary>细节</summary>

**各位置的读法**

| 位置上写的 | 读作 |
|---|---|
| 字面量 | 它声明的类型（数是 `num`，字符串是 `text`） |
| 元组、元组类型的参数 | 它们的类型 |
| 单独一个函数变量或函数参数 | 函数值 |
| 单独一个值变量或值参数 | 它的值 |
| 运算符表达式 | 运算符声明的结果类型（`num`） |
| 单独一个没写类型的参数 | 参数的类型，由它的用法推出 |
| 单独写的函数（内置函数、`def`，最多只缺最后一个参数） | 照《[求值](evaluation_cn.md#bare-names)》 第 4 节（见下） |
| 别的 | 一步，从上一步的输出开始运行，给出它的值：`((inc \|> dbl), 3)` |

- **单独写的函数**给出数、文本、列表、元组都一样这样填入。
  - 程序顶层开头的 `(inc, 1)` 是 `(num->num, num)`；`(print (inc, 1))` 是检查错误，因为函数类型没有 `show`。
  - 上一步给出列表时经接点（`map`）对每个元素运行，同单独一步：`[1, 2]` 上的 `(inc, dbl)` 给出 `([2, 3], [2, 4])`。
  - 没有要求的类型时（单独一步、赋值的右边），读法同 `print` 的参数。
- **函数的调用**也一样：是一步，给出的类型由检查定，内置函数、之前定义的 `def` 和同一组的 `def` 都一样。`(def (k n:num) (w n))` 和 `w` 同组时，`(3 |> (k, 1))` 的位置 0 是 `k` 推出的结果类型。
- 嵌套的元组也这样读。
- **还不是任何名字的名字**在这一项里有赋值绑定它时是局部变量，否则是未知的名字（《[函数定义](functions_cn.md#calls-closures)》 第 3 节）。
- **没写类型的参数**给位置的类型由参数的用法推出（《[函数定义](functions_cn.md)》）：
  - `(def (twin n) (n, n + 1))` 的 `n` 是 `num`；
  - `(def (sw2 u) (u, (swap u)))` 的 `u` 是 `swap` 要的 `(num, num)`；
  - `(swap (u, 3))` 让 `u` 取 `swap` 的参数在那个位置上的类型；
  - 别处都推不出时是类型变量：`(def (wrap u) (u, 1))` 是 `(wrap u:a) (a, num)`（《[函数定义](functions_cn.md#params)》 第 2 节）。

**交给参数的元组**

- 函数类型的位置：那里写的（除了单独的函数变量、函数参数、文本和元组）照函数参数的实参读（《[函数定义](functions_cn.md#function-params)》 第 2.2 节）：
  - 只有一个参数、这个参数不是函数时，是读那个函数被给的值的一步。`(score ((inc * 2), 3) 5)` 里 `fs:(num->num, num)` 的位置 0 是 `inc * 2` 这个函数；
  - 别的函数类型是函数值。
- 类型是类型变量或不是函数类型的位置：照上面读成一个值。
- 被调函数的签名在读的时候已知时，立刻照这条读。
- 被调的 `def` 和写调用的函数体在同一组里、那个参数在头里没写类型时，各位置照推出的类型读，同《[函数定义](functions_cn.md#function-params)》 第 2.2 节末的实参。例：`(def (score fs n g) g |> (h:num->num, k) = fs |> ...)` 和 `(def (again n g) g |> (score (inc, 2) n))` 同组，`fs` 推出 `(num->num, num)`，`inc` 是函数，和 `fs` 写了类型时一样。
- 收元组的是参数、写了类型或前面绑定过的变量、结果已知的函数体，以及要的函数给出的结果。`(a:num?, y) = (2, 3)` 左边的名字也这样收右边写出的位置。
- 写成括号里管线最后一步的元组也这样收：`(f (3 |> (id, 1)))` 给出 `(3, 1)`，位置 0 是 `num?`。
- 别的元组是一个值：`t = (2, 1)` 之后 `(f t)` 是错误。要的是类型变量而不是元组类型时，写出的元组也是一个值（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。
- 函数类型的位置上写的照函数参数的实参读：一步或常量给出的值需要时经一个 `@convert`，单独写的函数原样给。`fs:(num->[num], num)` 的位置 0 写 `(id + 0)` 或 `list.one`，不写 `id`。

**报错**

- `position 0 of the tuple takes num; "a" gives text, not a num`：`f` 取 `t:(num, num)` 时的 `(f ("a", 1))`。
- `a holds num, so it cannot be bound to text: "a" gives text`：`(a:num, b) = ("a", 1)`。
- `position 0 of the tuple takes num->num; show is a->text`：函数类型的位置上那一步接不上。
- `position 0 of the tuple takes num->[num]; id is a->a`：`fs:(num->[num], num)` 的位置 0 写 `id`。

</details>

<a id="reading"></a>
## 2. 读取位置

元组的位置用拆开绑定或 `case` 的分支读出，没有下标。

- 写 `(a, b) = t`（第 3 节）或 `case` 的分支，如 `(cons (h, t))`（《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）。
- 没有按下标取位置的写法，`tuple.index` 不是一个名字。标签给它带的元组的位置写了名字时，标签的值可以按字段取，`.FIELD`，按字段换，`(.FIELD = VALUE)`（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）；元组自己没有字段。
- `t` 是任何给出值的写法：变量、参数、元组、调用、括号里的管线。
- 每个名字的类型是元组那个位置的类型：`t` 的类型由写出的类型、调用的签名或别处的用法知道了就取，和先后无关。

<details>
<summary>细节</summary>

- 同一组的函数（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）的结果也一样，整组一起检查。下面两个不管谁先写（会话里写在 `:{` 和 `:}` 之间，一起读入，见《[交互式会话](repl_cn.md)》）：

  ```tenon
  :{
  (def (f2 n:num) (if (n > 0) (n, (g2 (n - 1))) (n, 0) n))   # (f2 n:num) (num, num)
  (def (g2 n:num) (a, _) = (f2 n) |> a)                      # g2 给出数
  :}
  (f2 3)                                                     # (3, 2)
  ```

- 所以多态函数给出的元组也能读：`(def (wrap u) (u, 1))` 之后 `(a, b) = (wrap 3)` 的 `a` 是数。
- 函数体里拆参数时，名字的类型就是参数那个位置的类型：`(def (sw t:(num, text)) (a, b) = t |> b)` 是 `(sw t:(num, text)) text`。
- 列表的元素则用内置函数 `(index i l)`（模块 `std.list`），下标是任何表达式，给出 `a?`。

</details>

<a id="binding"></a>
## 3. 绑定和拆开绑定

元组可以绑定到一个名字，也可以拆开，每个位置一个名字。

- `t = (1, u)` 绑定一个值变量，同别的值变量（《[变量与作用域](variables_cn.md#locals)》 第 5 节）：它存元组，类型由检查定，和右边的写法无关。`t = (wrap 3)`、`t = ((wrap 3) |> id)` 都是元组 `(num, num)` 的变量。
- 一个变量一种类型，赋给有类型的变量的元组同给参数一样：在那里写出的，各位置可以转换；别的元组不转换（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。
- **拆开绑定** `(r, n) = t` 一次给每个位置起一个名字，每个名字是那个位置的类型的值变量。
- 每个名字都可以写类型，和它的位置核对：`(a:num, b) = t`（《[变量与作用域](variables_cn.md#typed-names)》 第 8 节）。`t` 是写出的元组时，那个位置也按它读：`(h:num->num, k) = ((id * 2), 3)`。
- 位置是函数时要写出它的函数类型，绑定成函数变量：`(h:num->num, k) = fs`。其中的部分可以留给检查：`(h:_->_, k) = fs`（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）。
- 一个位置本身是元组时，可以就地拆开：`((a, b), c) = t`，几层都行。
- 左边只写名字（可以带类型）、`_` 和由它们组成的元组，这个类型的每个值都合得上。带标签的模式写在 `case` 里（《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）。
- 在名字的位置写 `_` 表示这个位置不绑定，也就不用写类型：`(a, _) = t`、`(n, _) = (1, inc)`（《[词法和语法](syntax_cn.md#call-or-group)》 第 6 节）。

<details>
<summary>细节</summary>

**拆开绑定**

- 它说 `t` 是位置个数同名字个数的元组。`t` 的类型还没定下时（没写类型的参数），检查把它定成这么多个位置的元组。
- 各位置的类型同别的类型一样由写出的类型和名字的用法推出，推不出的是类型变量：

  ```tenon
  (def (f fs) (h:num->num, k) = fs |> k)     # (f fs:(num->num, a)) a
  (def (run fs) (h:_->_, k) = fs |> (h k))   # (run fs:(a->b, a)) b
  (def (sw fs) (a, b) = fs |> (b, a))        # (sw fs:(a, b)) (b, a)
  ```

**报错**

- `t holds (num, num), so it cannot be bound to num: 3 gives num`：`t = (1, 2) |> t = 3`。
- `position 0 of fs gives num->num, a function value: a variable holds one where a function type is written for it, as in (h:num->num, k) = fs`：函数的位置没写函数类型。类型里是类型变量的部分写成 `_`：`(h:num->_, k)`。
- `(a, b) = (1, 2, 3) binds 2 names, but (1, 2, 3) is (num, num, num), which has 3 positions`：名字个数和位置个数不同。
- `g holds text, so it cannot be bound to num: 1 gives num`：名字已经存别的类型。
- `a holds num; position 0 of t gives text`：`t = ("a", 1) |> (a:num, b) = t`。
- 元组里的元组，位置从里往外写：`position 1 of position 0 of t gives num->num, ...`；`(a, b) = ... takes a tuple, ...; position 0 of t is num`（`t:(num, num)` 时写 `((a, b), c) = t`）。
- `a is written twice in ((a, b), a) = ...`
- `_:num in (a, _:num) = ...: _ binds nothing, so no type is written for it`

</details>

<a id="functions"></a>
## 4. 元组作参数、结果和在管线里

元组和别的值一样：参数、结果、步骤之间传的值都可以是元组。

- **参数**：写类型 `t:(num, num)`，或由用法推出。
- **结果**：函数体是元组（或以元组结束）时，函数返回元组：`(def (mk n) (n + 1, n))` 是 `(mk n:num) (num, num)`。
- **在步骤之间传递**（元组怎样传、接它的步骤是哪些，见《[求值](evaluation_cn.md#passing)》 第 2、7 节）：接它的调用把它直接作为最后一个参数，同函数值（《[求值](evaluation_cn.md#partial)》 第 8 节）：`p |> (pair 3) |> fst`（`(def (fst t:([num], num)) (g, n) = t |> g)`）、`(mk 2) |> swap |> sum`、`(def (f a) (mk a) |> (print a) |> swap)`。
- 管线以给出元组的一步结束（或之后只有原样传下它的步骤）时，整条管线给出这个元组：顶层语句、函数体、`t = (... |> (mk 3))`。
- 要列表的地方，元组经 `@convert one` 成为只含它的列表（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。

<details>
<summary>例子</summary>

```tenon
(def (mk n) (n + 1, n))
(def (swap t:(num, num)) (a, b) = t |> (b, a))
(def (sum t:(num, num)) (a, b) = t |> a + b)
(mk 2) |> swap                          # (2, 3)
(mk 2) |> swap |> sum                   # 5
(mk 8) |> (print "x")                   # 写出 x，给出 (9, 8)

(def (pair n:num g:[num]) (g, n))
(def (fst t:([num], num)) (g, n) = t |> g)
[7] |> (pair 3)                         # ([7], 3)：列表填 pair 的最后一个参数
[7] |> (pair 3) |> fst                  # [7]

(def (all_of l:[(num, num)]) l)
(mk 1) |> all_of                        # [(2, 1)]：元组经 @convert one 成为列表
```

</details>

<details>
<summary>细节</summary>

**参数**

- 由用法推出：
  - 传给要元组的参数时，类型就是那个参数的类型：`(def (swap2 u) (swap u))` 推出 `u:(num, num)`；
  - 拆开绑定它时，是那么多个位置的元组（第 3 节）。
- 推断照常（《[函数定义](functions_cn.md#params)》 第 2 节）：元组类型按位置合一，没定下的位置是类型变量。
- 元组参数和别的值参数一样（《[函数定义](functions_cn.md#value-params)》 第 2.1 节），`@inline` 函数也可以有。

**结果**

- 不带 `@inline` 时调用是一次运行，带 `@inline` 时在调用处的运行里给出元组。
- 最后一个参数照常由调用填入：`(def (pair n:num g:[num]) (g, n))` 是 `(pair n:num g:[num]) ([num], num)`（不写 `n:num` 时 `n` 是类型变量），`p |> (pair 3)` 即 `(pair 3 p)`。

**在步骤之间传递**

- 还少写了别的参数时，元组要一起填满它们（《[求值](evaluation_cn.md#partial)》 第 8 节）：`(def (mix a:num b:num t:(num, num)) a)` 之后，`(3, (1, 2)) |> (mix 5)` 给出 5，`(1, 2) |> (mix 5)` 是错误 `mix takes (b:num, t:(num, num)); here it gets (num, num): (mix a:num b:num t:(num, num)) num`。
- 原样传下元组的步骤（`print`、`assert`、赋值）的参数和右边里，没写最后一个参数的调用拿到这个元组，照接点的规则接。接不上时是错误：`p |> (pair 3) |> (print inc)` 报 `inc takes n:num; here it gets ([num], num): (inc n:num) num`。
- 括号不特殊：括号里给出元组的管线也是元组，写在哪里都一样：`(a, b) = ((mk 8) |> (print "x"))`、`t = ((mk 1) |> k = 7)`、`((1, 2) |> (print "a"))`。
- 打印程序时这样的管线照写下的样子：`(mk a) |> (print a) |> swap`。

</details>

<a id="printing"></a>
## 5. 打印

`print` 把元组写成 `(v1, v2, ...)`，每个值照 `print` 的写法。

```tenon
(print (1, [2], "a"))              # 写出 (1, [2], a)
```

- 里面的列表写成 `[a, b, ...]`。
- 带函数值的元组不能写出（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）。
- 程序的结果可以是元组。
