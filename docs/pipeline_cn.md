# 值、类型和管线

另见：值怎样在步骤之间传，见《[求值](evaluation_cn.md)》；《[元组](tuples_cn.md)》；《[和类型、case 和类型定义](sums_cn.md)》。

本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和一个函数之后运行：

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (add k:num n:num) n + k)
```

<a id="values"></a>
## 1. 值和类型

每个值有一个类型，运行前就定下。

| 种类 | 类型的写法 | 值 | 由谁给出 |
|---|---|---|---|
| 外部类型 | `num`、`text`、`f64`……（第 4 节） | `3`、`"hi"`、`1.5` | std、宿主 |
| 列表 | `[X]`（第 2 节） | `[1, 2]` | std |
| 一个值或 none | `X?`（第 3 节） | `3`、`none` | std |
| 元组 | `(A, B, ...)`（《[元组](tuples_cn.md)》） | `(1, "a")` | 核心 |
| 和类型 | 它的类型定义 `(type NAME <TAG: A \| ...>)` 的名字，如 `(list num)`（《[和类型](sums_cn.md)》） | `(circle 2)` | 核心 |
| 函数 | `A->B` | `inc`、`(add 1)` | 核心 |

- 类型可以套：`[[num]]`、`[(num, text)]`、`([text], num)`。
- 每一步拿到一个值，给出一个值（《[求值](evaluation_cn.md#passing)》 第 2 节）。

<a id="lists"></a>
## 2. 列表 `[X]`

列表是同一种类型的值的有序序列。

- 元素可以重复（不去重），第一个元素在最前。
- 空列表是值 `empty`，类型 `[a]`，照常往下传。
- 列表按元素写出：`[1, 2, 3]`，`[]` 是空列表，`[[1], []]` 是列表的列表（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。元素按元组的位置读，都属于同一个类型（《[元组](tuples_cn.md#syntax)》 第 1 节）：`3 |> [inc, dbl]` 给出 `[4, 6]`，定义了 `@convert` 时 `x:[num?] = [1, none]` 让每个元素经它转换。
- `[X]` 是模块 `std.list` 的外部类型 `(array X)` 的写法：两种写法是同一个类型，列表类型打印成 `[X]`。
- 各函数遇到空列表怎么办：《[表达式](expressions_cn.md#numeric-functions)》 第 3 节，《[标准库（std）](std_cn.md#list)》 第 3、4 节。

<a id="opt"></a>
## 3. `X?`：一个值或 none

`X?` 要么存一个 `X` 的值，要么什么也没有。

- 它的值是 `some v`（有值）和 `none`（没有）；`some`、`none` 每个程序都看得见。
- 它是模块 `std.opt` 的类型定义 `(opt X)` 的写法。两种写法是同一个类型，打印成 `X?`（《[和类型](sums_cn.md#type-definitions)》 第 2 节）。
- 从列表里取的元素（`(list.index i l)`）是 `X?`。
- 要取出值，用 `case`（《[和类型](sums_cn.md#case)》 第 4 节）或 `else`。

<details>
<summary>例子</summary>

```tenon
l = [3, 5]
(print (list.index 0 l))                                    # 写出 3
(print (list.index 9 l))                                    # 写出 none
(print (else 0 (list.index 9 l)))                           # 写出 0
(print ((list.index 1 l) |> (case (some v) v * 10 none 0)))  # 写出 50
```

</details>

<details>
<summary>细节</summary>

- 这个类型定义声明为 `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`。类型打印成 `text?`、`a?`、`(num->num)?`。
- `X??` 是 `(opt (opt X))`，是另一个类型：它的值 `some none` 不是 `none`。
- 标签相同的别的类型定义（`(type (maybe a) <none | some: a>)`）是另一个类型，不是 `num?`：它的值不能给要 `num?` 的地方，`X?` 的实现和接点它都没有。
- 核心自己不把 `X?` 交给下一步：只在 `some` 上调用下一步、把 `X` 作成 `X?` 这类接点由库或程序写（《[求值](evaluation_cn.md#junctions)》 第 3 节）。

</details>

<a id="foreign"></a>
## 4. 外部类型

外部类型由 std 和宿主登记的源声明；核心存、传它们的值，不知道值的意思。

- std 声明 `num`、`f64`（模块 `std.num`），`text`（模块 `std.io`），`array`（模块 `std.list`，写成 `[X]`），`dict`（模块 `std.dict`）。宿主声明自己的（《[标准库（std）](std_cn.md#foreign-declarations)》 第 1.1 节）。
- 它们的相等和打印由声明它的源给的实现定（第 5 节）。
- 外部类型属于声明它的源所在的模块，和这个模块别的名字一样看得见（《[名字和模块](modules_cn.md#lookup)》 第 4 节）：模块是本模块或打开的模块时写名字（`num`、`text`，以及每个程序都打开的模块里的玩具宿主的 `sym`），否则模块读入了时写全名（`(import @qualified toy)` 之后的 `toy.tally`）。没读入的模块不给出类型：没有 `(import toy)` 时 `tally` 是 `unknown type`。
- 两个模块可以各自声明同名的类型，程序也可以定义和别的模块的外部类型同名的类型。这时只写名字指写名字的模块自己的那个，它有的话（《[名字和模块](modules_cn.md#lookup)》 第 4 节）；它没有、两个打开的模块有时，只写名字有歧义（`tally is ambiguous: w1.tally and w2.tally are both visible; write one of them`），写全名区分；只写名字指不到它的地方，类型打印成全名。同一个模块里外部类型、类型定义、trait 不能同名（`type t is a foreign type of module w`）。
- 外部类型可以带参数：`(foreign (table k v) obj)` 写成 `(table num text)`、`[(table num text)]`、`(table num text)?`。不带参数的照旧写名字：`num`。

<details>
<summary>细节</summary>

- 只有登记的源能写 `(foreign ...)`。

**类型参数**

- 参数是函数类型时加括号：`(table (num->num) num)`。
- `(num)` 只是分组。
- 名字相同、各个参数都相同，才是同一个类型；参数不变（没有协变、逆变）。
- 推断经参数进行，同元组一样：有 `(extern (put k:a v:b t:(table a b)) (table a b))` 时，`(def (twice k v t) t |> (put k v) |> (put k v))` 得到 `(twice k:a v:b t:(table a b)) (table a b)`。
- 类型照写法打印，打印出来的读回去是同一个类型。

**字面量、`[X]` 和 `X?`**

- 不带后缀的字面量的类型由 `(literal ...)` 项给（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。std 写 `(literal integer num)`、`(literal float f64)` 和 `(literal string text io.of_literal)`。
- `[X]` 和 `X?` 是 std 在类型的项上用 `@written` 声明的写法：`(foreign @written "[_]" (array a) obj)` 和 `(type @written "_?" (opt a) ...)`（《[词法和语法](syntax_cn.md#types)》 第 4 节）。别的库可以声明自己的写法，如 `{X ^ Y}`、`X!`，每种写法只属于一个类型。

**在接点上**，外部类型的值同 `num` 一样，由程序的接点定义交给下一步（《[求值](evaluation_cn.md#junctions)》 第 3 节）。

**报错**

- `no (literal integer ...) is visible: 3 has no type`（浮点数、字符串同样）
- `table has 2 type parameters, as in (table k v); found (table num)`（也有 `found table`）；`num has no type parameters; found (num text)`；在注解里是 `type (table num) of parameter t: table has 2 type parameters, ...`
- 参数不同时：`f takes t:(table num text); here it gets (table num num): (f t:(table num text)) num`
- `@written "[_]" is declared on array and on vec: one type has it`；`w: @written "[_]": it has 1 holes _ for 2 type parameters, one hole each`；`unknown attribute @integers; known: @written @clone @rust`（写法的全部报错见《[词法和语法](syntax_cn.md#types)》 第 4 节）
- `foreign types are only declared by the sources the language and the host register`

</details>

<a id="equality-printing"></a>
## 5. 相等和打印

`==` 和打印照各类型的 `eq`、`show` 的实现（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）。

**相等**

- `num`、`text` 按值比较；列表、元组、`X?` 逐个位置比较（`none` 只等于 `none`）。
- 和类型的值照 `@derive eq`（标签和带的值）或写出的实现比较。
- 外部值照它的库给的实现比较；宿主的类型可以没有。
- 函数值没有相等。
- `distinct`、`first`、`same` 要用到它（`where a: eq`）；用在没有 `eq` 的类型上是检查错误。

**打印**（`print` 和程序的值）

| 值 | 打印成 |
|---|---|
| 列表 | `[1, 2]`、`[]` |
| `X?` | 那个值，或 `none` |
| 元组 | `(1, a)` |
| 带 `@derive show` 的类型定义 | 构造的写法：`nothing`、`(just 3)`、`(acc (.name = ann, .balance = 0))` |
| 外部值 | 照它的库的写法 |

- 函数值和含函数值的值不能打印，也不能作程序的值（检查错误）。

<a id="pipeline"></a>
## 6. 管线和赋值

管线按次序执行各步；赋值给一个值起名字，供后面的步骤用。

```text
f |> rest       ≡  先 f，再 rest                  （复合）
x = e |> rest   ≡  在 x = e 之下运行 rest          （绑定）
```

- 管线是 `a |> b |> c`，每一段可以是任何表达式。最后一个参数怎样填入、值怎样传：《[求值](evaluation_cn.md)》 第 1 至 3 节。
- `x = e` 求 `e`（`e` 里没写最后一个参数的调用由上一步的输出填入），在管线后面的部分绑定 `x`，同 `let x = e in rest`，也同 Haskell `do` 块里的 `let`。
- 赋值自己没有值：把收到的值原样传下去（《[求值](evaluation_cn.md#passing)》 第 2 节）。

<details>
<summary>例子</summary>

```tenon
(print (3 |> x = (add 1) |> x * 10))   # 写出 40：(add 1) 取上一步的输出 3
(print (3 |> x = 7 |> (add x)))        # 写出 10：赋值把 3 传下去
```

</details>

<details>
<summary>细节</summary>

- 全局变量的 `e` 要给出这个变量的类型，类型由它的定义定；局部变量也只有一个类型，再绑定要同类型的值（《[变量与作用域](variables_cn.md#locals)》 第 5、6 节）。开关也这样赋值（`use_cache = 0`，《[变量与作用域](variables_cn.md#switches)》 第 4 节）。
- 所以序列是作用域（《[变量与作用域](variables_cn.md#global-scope)》 第 1 节）；赋值作最后一步时，绑定的名字没人读（警告"绑定了却从不读"，《[检查与警告](errors_cn.md)》），`@inline` 函数体的最后一步除外，它在调用处一直有效（《[函数定义](functions_cn.md#inline)》 第 4 节）。

**检查时的类型**

- 每一步有一个类型：调用给出它的签名经接点的结果（《[求值](evaluation_cn.md#junctions)》 第 3 节）；原样传下收到的值的步骤（`print`、`assert`、赋值、没有结果的函数）是那个值的类型。
- 带类型变量的签名（`(id x:a) a`）在每个调用处各自实例化，所以一个元素流过 `id` 类型不变。
- `def` 没写类型的参数和结果，由函数体推出（《[函数定义](functions_cn.md#params)》 第 2 节）。
- 运行前，每个值的类型和每个接点用的定义都已定下。

</details>
