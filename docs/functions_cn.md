# 函数定义

另见：调用怎样从上一步拿到值，见《[求值](evaluation_cn.md)》；《[变量与作用域](variables_cn.md)》；《[trait 和实现](traits_cn.md)》；《[元组](tuples_cn.md)》。

`def` 定义带参数的函数，调用起来和内置函数一样。签名由函数体推出，不用写，可以是多态的（第 2 节）。

本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和下面这几行之后运行。签名写在 `#` 后，同打印程序时 `def` 前的注释：

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (sq n:num) n * n)                        # (sq n:num) num
(def (add k:num n:num) n + k)                 # (add k:num n:num) num
(def (grow g:[num]) g |> (union id id))        # (grow g:[num]) [num]：列表接上它自己
(def (head l:[num]) (else 0 (index 0 l)))     # (head l:[num]) num：第一个元素，列表为空时 0
xs = [3, 5]                                   # [3, 5]
```

<a id="def"></a>
## 1. def 的写法、函数体和没有结果的函数

`def` 是给出名字、参数和函数体的顶层项；写法有这些：

```text
(def (NAME PARAM ...) BODY)                    # 调用是一次运行（第 4 节）
(def (NAME PARAM ...))                         # 没有函数体：没有结果的函数
(def (NAME PARAM ... g) g |> BODY)              # 最后一个参数 g：少写时由上一步的输出填入
(def @inline (NAME PARAM ...) BODY)            # 不开运行，在调用处的运行里执行（第 4 节）
(def @junction (NAME step x) BODY)             # 接点定义：下一步 step 和流过来的值 x（第 10 节）
(def @convert (NAME x) BODY)                   # 转换定义：把 x 转成另一种类型（第 10 节）
(def (OP a b) BODY)                            # 运算符的函数，在 (infix ... OP) 之后：写成中缀 a OP b
(def @prefix (OP a) BODY)                      # 在 (prefix ... OP) 之后：写在操作数前，OP a
```

- `def` 是源文本的顶层项（《[程序](program_cn.md#program)》 第 1 节），不是管线里的步骤；之后的项里能用它定义的名字。属性写在 `(NAME ...)` 前，顺序随意。
- 名字是运算符名的 `def` 定义一个运算符，是哪种由它的模块的声明决定：不写 `@prefix` 的要有这个运算符的 `(infix ...)`，写成中缀 `a OP b`，恰好两个参数；写 `@prefix` 的要有 `(prefix ...)`，写在操作数前 `OP a`，恰好一个参数。声明写在它的模块里、这个 `def` 之前（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）；没有声明，这个 `def` 是错误。
- `BODY` 只有一种：一条管线。它最后一步给出的类型就是函数的返回类型（第 5 节），由检查推出，不看写法：列表、一个元素、`X?`、数、文本……
- 参数就是头里写的。函数体开头没有上一步的输出，除非函数体从一个参数开始。从上一步的输出开始的函数把它写成最后一个参数：`(def (twice g) g |> grow |> grow)`。
- 最后一个参数单独写在函数体开头时（没写类型，或写了类型），调用少写它时绑定上一步的输出：`(f x)` 在 `a |> (f x)` 里即 `(f x a)`；写全时就是写出的值（《[求值](evaluation_cn.md#missing-args)》 第 1 节）。
- 运算符没有最后一个参数，不管它的函数体怎么写：这只由它的声明决定，调用写出全部操作数。函数体以它的一个操作数单独开头时（没写类型，或写了值的类型），这个操作数是值，函数体从它开始：在 `(infix left 5 ~~)` 和 `(def (~~ a b) b)` 之后，`1 ~~ 2` 给出 `2`。
- 头后面什么也不写（`(def (f x))`），或者函数体的各步都不给出值时（括号里的、`case` 的各个分支也一样），函数没有结果：`(def (say x:num) (print "v" x))`。调用照没有值的步骤（《[求值](evaluation_cn.md#passing)》 第 2 节）：`1 |> (say 5)` 写 `v 5`，传下 `1`。

<details>
<summary>例子</summary>

```tenon
(def (twice g) g |> grow |> grow)
xs |> twice                  # [3, 5, 3, 5, 3, 5, 3, 5]：g 是上一步的输出
(twice xs)                   # [3, 5, 3, 5, 3, 5, 3, 5]：写出了 g
xs |> head |> (add 10)       # 13：(add 10) 即 (add 10 3)
(def (say x:num) (print "v" x))
1 |> (say 5)                 # 写出 v 5，给出 1
```

</details>

<details>
<summary>细节</summary>

**运算符名的函数**

- 同一个模块可以有同名的一个中缀函数和一个 `@prefix` 函数，它们是两个函数：在 `(infix left 5 ~~)` 和 `(prefix 7 ~~)` 之后，`(def (~~ a b) a - b)` 和 `(def @prefix (~~ a) a + 100)`。
- `@prefix` 只写在运算符名的 `def` 上。可以和 `@inline` 同写，不和 `@junction`、`@convert` 同写。`extern` 和 trait 的方法同样写 `@prefix`。
- `def` 要的声明是它定义的函数所在模块的：`(def (m.+. a b) ...)` 重新定义模块 `m` 的 `+.`，按 `m` 的声明；这里看得见的别的模块的声明只声明那个模块的运算符。每个运算符名的 `def` 都要它，`@inline`、`@junction` 的也一样；`impl` 里的 `def` 则按 trait 的方法定形状（《[trait 和实现](traits_cn.md#impl)》 第 2 节）。
- `@junction`、`@convert` 的 `def` 不按名字调用，所以不是运算符。`@junction` 的 `def` 可以用运算符名，写在它的 `(infix ...)` 之后，流入的值仍是它的最后一个参数。`@convert` 的 `def` 只有一个参数，又不能写 `@prefix`，所以不管有没有声明，它的名字都不能是运算符名。
- 写出来要有看得见的声明（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。签名照写的样子带 `@prefix`：`@prefix (~~ a:num) num`。

**没有结果的函数**

- `(def (check n:num) (assert (n > 0) "n is 0"))` 也没有结果。顶层的 `(say 5)` 写 `v 5`，没有值。
- 同 `(extern (print x:a...) where a: show)`：头后面什么也没有。`extern` 在那里写结果类型，`def` 在那里写函数体。
- 它不因此多一个参数：签名只写头 `(say x:num)`，不加最后一个参数，也没有结果类型。
- 函数体前面的一步给出了值、最后是 `print` 时，函数体给出那个值：`(def (f g) g |> grow |> (print "a"))` 给出 `[num]`。

**函数体**

- `g |> grow |> head` 给出数。`g |> sq` 在 `g` 是列表时经 `map` 对每个元素运行，给出 `[num]`，同顶层（《[求值](evaluation_cn.md#junctions)》 第 3 节）。
- 只有一步的管线也一样，运算符表达式、字面量、调用都是：

  ```tenon
  (def (k3 g) g |> sq)          # (k3 g:num) num
  (def (f g) (index 0 g))       # (f g:[a]) a?
  (def (f1 n) n + 1)            # (f1 n:num) num
  (def (q) "x + 1")             # (q) text
  (def (fv) (list.one 3))       # (fv) [num]
  ```

- 不带 `@inline` 的调用都是自己的一次运行，不管返回什么。
- 调用给出一个值，写在要这种值的地方：`(def (q) "x + 1")` 之后 `(assert 1 q)`、`q |> (assert 1)`、`(print q)`。

**参数就是头里写的**

- 函数体不向调用者和管线露出，不由函数体缺什么推出参数。
- 函数体开头少写最后一个参数的调用是函数值（《[求值](evaluation_cn.md#bare-names)》 第 4 节），接不上所在的位置就是类型错误。`(def (under k) sq <= k)` 就是；写 `(def (under k t) (sq t) <= k)` 或 `(def (under k t) t |> sq <= k)`。
- 这条说的是不带 `@inline` 的 `def`。`@inline` 的 `def` 的函数体放到调用它的地方，是函数体露出来的唯一地方（第 4 节）。

**最后一个参数**

- 最后一个参数单独写在函数体开头时：
  - 没写类型时，它的类型由接收它的那一步按接点的规则推出（《[求值](evaluation_cn.md#junctions)》 第 3 节）；接收它的函数的最后一个参数是类型变量时，它也是类型变量：

    ```tenon
    (def (f p:[num]->[num] g) g |> p |> grow)   # (f p:[num]->[num] g:[num]) [num]
    (def (h g) g |> sq)                         # (h g:num) num
    (def (kk g) g)                              # (kk g:a) a
    ```

  - 只把收到的值往下传的步骤（赋值、`print`、`assert`、没有结果的函数）不算接收它，看再下一步；
  - 推出的类型是函数类型时，它是函数参数，给它写出的实参照第 2.2 节读：`(def (tk g:num->num) (g 1))`、`(def (k g) g |> tk)` 之后，`k` 是 `(k g:num->num) num`，`5 |> (k inc)` 把函数 `inc` 给它，同 `5 |> (tk inc)`。少写它的调用从上一步取一个函数值：`inc |> k`。它是函数体开头的值，在那里就是函数值：实参里的赋值落在它复制的变量上（第 8 节）；
  - 最后一个参数是 `num` 的函数拿到一个列表时，经 `map` 对每个元素运行：`xs |> h` 给出 `[9, 25]`。
- 最后一个参数由用法推出（`(list.index 0 g)`、`(p g)`）、函数体是读它的表达式时，也是这样：`(def (twice p g) (p (p g)))` 是 `(twice p:a->a g:a) a`。
- **函数体不以最后一个参数单独开头时**（以值、表达式或别的调用开头；值也包括数、文本和值参数），不管最后一个参数是什么类型，它照常由调用填入，函数体开头没有上一步的输出。`(def (double n:num) n * 2)` 写全是 `(double 3)`；写在 `|>` 后面时取前一步给出的数：`xs |> head |> double` 给出 6（《[求值](evaluation_cn.md#missing-args)》 第 1、2 节）。

**名字什么时候解析**

- 函数体里的名字在读到定义时解析。
- `@inline` 函数只能用在定义之后，用的是那时的定义；之后重新定义它，不会改变已经读好的、用到它的函数体。
- 不带 `@inline` 的 `def` 在定义之前也能调用，调用在运行时取这个名字最后的定义（第 6 节），所以 `def` 可以互相调用。

**打印**

- 打印程序时 `def` 照写下的样子写出，前一行注释是它的签名：`# (twice p:a->a g:a) a`。
- 参数的类型里没有类型变量时带类型（`n:num`、`s:text`、`p:[num]->[num]`、`r:[num]`），有类型变量的不写，因为程序里写不出类型变量，读回来再推一遍得同一个签名。头里写了 `_` 的类型照原样写。所以读回来不变：检查对这些类型也守住第 2.3 节的规则。
- `@inline` 的 `def` 的签名照别的 `def` 那样推出，注释写在属性后面；函数体读调用处的值时，那个值是最后一个参数 `g`（第 4 节）：`# @inline (lim n:num p:[num]->[num] g:[num]) [num]`。
- 写成运算符表达式或管线的函数实参打印时加括号，内置函数和 `def` 一样：`(def (on p:num->num n:num) n |> p)` 之后，`(filter id > 2)`、`(on id + 1)` 打印成 `(filter (id > 2))`、`(on (id + 1))`；`(on (sq |> sq))` 照写下的样子。

**报错**

- `unknown attribute`：上面这些以外的属性。
- `def (^^ a b): no (infix ...) of module program declares ^^ before it; a function with an operator name needs one`（`@prefix` 的是 `(prefix ...)`）；只声明了另一种、而它正好取写出的这些操作数时，结尾是 `; it is declared prefix: write @prefix` 或 `; it is declared infix: write it without @prefix`
- `def (^^ a): an infix operator takes two operands; one written before its operand is @prefix`；`a prefix operator takes one operand`
- `def @prefix (neg ...): only an operator's name is written before its operand`
- `def @convert (^^ ...): a @convert def is no operator, so its name is letters, digits and _`
- `say gives no value, where id takes x:a`：没有结果的函数写在要值的地方。
- `def (under k): <= needs a value; sq is num->num (the body starts with no previous output)`

</details>

<a id="params"></a>
## 2. 参数：值参数和函数参数

参数按类型分两种，内置函数和 `def` 一样：

| 种类 | 类型 | 实参 | 调用时 |
|---|---|---|---|
| **值参数** | 不是函数类型的任何类型：`num`、`text`、宿主登记的外部类型、列表 `[X]`、`X?`、元组、类型变量 | 任何给出这个类型的值的写法（2.1） | 在调用处求一次值，按值传 |
| **函数参数** | 函数类型 `A->B`、`A->B->C`…… | 函数值，或写在那里的一步（2.2） | 不求值；是闭包，每次被调用时才运行（第 3 节） |

- 种类只由类型定：一个参数是不是函数类型。
- 值参数之间没有区别：数、文本、列表、外部值、元组的写法、求值的时刻、在函数体里的读法、能不能写在 `@inline` 函数里，都一样。
- 函数参数之间也没有区别，不按结果是不是数或文本分。

<a id="value-params"></a>
### 2.1 值参数

值参数拿到一个值，在调用处求一次。

- 实参是一项，读法同赋值的右边（《[变量与作用域](variables_cn.md#assignment-rhs)》 第 6 节）：数、字符串、名字（变量、值参数、全局变量、没有参数的函数如 `inf`、`empty`）、元组 `(a, b)`、括号里的调用、管线或表达式。
- 在调用处、函数体运行之前求一次，按写出的顺序从左到右。里面没写最后一个参数的调用由这一步的上一步的输出填入（《[求值](evaluation_cn.md#missing-args)》 第 1 节）。
- 写出的实参不经接点，值原样交给参数。类型合不上时至多经一个 `@convert`（《[求值](evaluation_cn.md#convert)》 第 3.3 节；`one` 把一个值作成只含它的列表）。不逐个元素调用：给列表要元素的地方报错。
- 函数体里值参数是一个只读的值，读法同值变量（《[变量与作用域](variables_cn.md#locals)》 第 5 节）：`(sq t)`、`n + 1`、单独写 `r` 给出它的值；交给函数时同写出的实参。它不能被赋值。

<details>
<summary>细节</summary>

**写法**

- 运算符表达式是一项：`(f sq / 2)` 即 `(f (sq / 2))`。
- 单独写的函数名照《[求值](evaluation_cn.md#bare-names)》 第 4 节：只差最后一个参数时由上一步的输出填入、求值。`(hold grow)` 的 `r` 是上一步的输出经过 `grow` 的结果。
- 不是变量、函数或定义的名字照第 3 节：这一项里有赋值绑定它时是局部变量，否则是未知的名字。
- 赋值不是一个值。

**求值**

- 调用经 `map` 之类的接点对每个元素调用时，每个元素是一次调用，参数各求一次，读的是那个元素。
- 实参是一个作用域，同赋值的右边：全局变量在里面的绑定到实参结束为止。局部变量照常属于所在的运行（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。

**函数体里**

- 被调用的函数看不到它。
- 文本不能拼成变量名：要哪个变量就把它的值作参数传。
- 函数体里后面的步骤改了什么，值参数也不变：`(def (f n g:[num]) g |> sq |> (any (id == n)))` 调用成 `xs |> (f head)` 时 `n` 是调用时上一步输出的第一个元素 3，给出 0（`sq` 之后的第一个元素是 9）。

**报错**

- `an assignment is a step; compare with ==`：`(index n = 3 xs)`。
- `f takes r:[text]; 3 gives num`：`(def (f r:[text]) r)` 之后的 `(f 3)`；报错写出两边。

</details>

<a id="function-params"></a>
### 2.2 函数参数

函数参数拿到一个函数值，每次被调用时运行。

- 实参是一项。单独的函数名（内置函数、`def`）、函数变量、函数参数给出那个函数值。

<a id="three-cases"></a>

- 别的写法（调用、括号里的管线、`case`、表达式、常量）看它缺什么、给出什么来读。参数的类型是 `A->R`，只有一个参数、这个参数不是函数时（`R` 是什么都行）：
  1. **里面有调用缺最后一个参数**：它是一个函数的函数体，这些调用读这个函数被给的 `A` 的值，不管 `A` 是什么类型：`(filter (sq <= 20))`、`(ap (add 1))`。函数每次被调用时它运行一次。其中不收所读的值的一步是错误，同别处一样（《[求值](evaluation_cn.md#passing)》 第 2 节）。
  2. **什么都不缺，给出函数值**：和任何实参一样在写它的地方求值一次，传的是它给出的函数：`(def (mk n:num) (add n))` 之后的 `(ap (mk 2))`。这个函数的类型要是 `A->R`，或者是[照下面](#several-lacking)能用在那里的几个参数的函数；别的类型是错误，`R` 正好是那个函数的类型时也是：给的是函数，就不会是常量。要一个不管给什么都给出 `(mk 2)` 的函数，写一个 `def`：`(def (mk2 x) (mk 2))`。
  3. **什么都不缺，给出不是函数的值**：它是这个值的常量函数，和函数体一样在函数每次被调用时求值：`(ap 4)`。
- 别的函数类型（几个参数，或参数是函数）的前两条相同：少写了参数的调用给出剩下参数的函数值（《[求值](evaluation_cn.md#partial)》 第 8 节），什么都不缺的求值一次、传它给出的函数。这些类型没有常量函数：别的值都是错误。

<a id="several-lacking"></a>

- **缺几个参数的函数写给 `A->R`**：单独的函数，或写了一部分实参的调用（`add`、`(add3 1)`），函数可以是写出的名字，也可以由函数变量或函数参数带着（`g`、`(g 1)`）；什么都不缺的写法给出的几个参数的函数也一样，如 `(def (two a:num) (add3 a))` 之后的 `(two 1)`。怎么读由类型 `A` 决定：
  1. `A` 的值能作为元组填满它缺的全部参数：就这样填。有 `(def (add k:num n:num) n + k)` 和 `(def (ap f x) (f x))` 时，`(ap add (1, 2))` 是 3。写了实参的调用和别的步骤一样经接点收这个值：`(ap (add3 1) (list.one (2, 3)))` 对每个元素运行。
  2. 否则，`A` 是它缺的第一个参数的类型、`R` 又可以是函数时，它就是这个函数本身，先取第一个参数，给出其余参数的函数，这就是 `R`：`(ap add 1)` 是加 1 的 `num->num`，`(ap add3 1)` 是 `num->num->num`。写出的实参不读值，和任何函数值一样：`(ap (add3 (inc 4)) 2)` 是 `(add3 5 2)` 的 `num->num`。写出的实参里有缺最后一个参数的调用时，整个是[上面三种情形的第一种](#three-cases)的函数体，不是这个函数：`(ap (add3 inc) 2)` 里 `inc` 读 2，`add3` 的 `b` 和 `c` 也得到它，是错误：`add3 takes (b:num, c:num); here it gets a num: (add3 a:num b:num c:num) num`。
  3. 否则是错误：对 `[num]` 的 `(filter under)`（`R` 是 `num`），以及 `(ap add "a")`。
  - 它等别的用处定出 `A`，所以和实参的顺序、先检查哪个都无关：有 `(def (pa x f) (f x))` 时，`(pa 1 add)` 是同一个函数。别处收这个值的也说出它：`(def (f x) (tk (ap add x)) + (inc x))` 里 `x` 是 `num`。这个 `def` 里没有东西说出 `A` 时是错误，要求写出它，因为两种读法不同：写 `(def (f x:(num, num)) (ap add x))` 或 `(def (f x:num) (ap add x))`。
  - 有 `g:num->num->num = add` 时，`(ap g (1, 2))` 是 3，`(ap g 1)` 是加 1 的函数；`(def (by f:num->num->num x) (ap f x))` 是错误，要求写出 `x` 的类型，和写 `add` 一样。
  - 变量或参数缺几个参数由它的类型定。没写类型的参数被调用时，写了几个参数就是几个（[第 2.3 节](#untyped-params)），所以 `(f 1)` 什么都不缺。单独写的等别的用处定出来，不管它们写在哪里：有 `(def (t2 g:num->num->num) (g 1 2))` 时，`(def (a f) (t2 f) + (ap f (1, 2)))` 和 `(def (a f) (ap f (1, 2)) + (t2 f))` 的 `f` 都取两个参数，两处 `ap` 都把元组交给它。
  - 没有东西说出时，单独写的函数有一个参数：`(def (f1 f x) (ap f x))` 是 `(f1 f:a->b x:a) b`。这一条先定，之后才轮到没有东西说出类型的值报错。
- 所以 `(ap ("a" |> inc))` 传的不是函数 `inc`：`inc` 拿到文本，是错误。要在一个值之后给出函数，写在取函数的地方：`5 |> (ap inc)`。`(def (fn_of g:_->_) g)` 原样给出任何函数，如给出标签所带函数的分支：`(case (some f:num->num) (fn_of f) none inc o)`，那里单独写 `f` 会读标签带的值。
- 凡是取函数的地方都是这些规则：每个被调函数的参数、函数变量（`f:num->num = (mk 2)`）、元组的位置、标签带的值、操作数。
- 调用写 `(f x)` 或 `x |> f`，写在表达式里、步骤里都一样。写出的参数原样或经一个 `@convert` 交给 `f` 的参数类型：`(def (ap f:num->num t:num) (f t) + 0)`。是闭包：见第 3 节。

<details>
<summary>例子</summary>

```tenon
xs |> (filter (sq <= 20))    # [3]：sq 读 filter 检验的每个元素
(def (ap f:num->num t:num) (f t) + 0)
(ap (add 1) 4)               # 5：(add 1) 是函数值
(ap 4 1)                     # 4：常量函数
(def (mk n:num) (print "mk") |> (add n))
(ap (mk 2) 4)                # 写出 mk，给出 6：(mk 2) 求值一次，传的是它给出的函数
```

</details>

<details>
<summary>细节</summary>

**往下传**

- 往下传的函数参数就是它的实参本身，号相同；传下去不另算层（递归里一层层原样往下传也一样）。

**值还是函数：一个位置怎样读**

一个位置是值还是函数，由被调函数在那里的参数类型定，在运行前定下，对每个被调函数（内置函数、之前定义的 `def`、同一组的 `def`）规则都一样：

| 参数类型 | 实参读作 |
|---|---|
| 不是函数类型（类型变量不是函数类型） | 值（2.1） |
| 只有一个参数、这个参数不是函数的函数类型 | 读给它的值的函数体、它给出的函数、或常量（上面三条），不管结果是什么类型 |
| 别的函数类型 | 函数值（2.2） |

- 读那个值的一步不管结果是数、文本、列表还是别的类型，都同样按一步读；运算符表达式也是一步。
- 函数值接不接得上那个函数类型由检查看（报错见下）。
- 是三条里的哪一条在运行前定下。调用缺不缺参数看它怎么写；什么都不缺的写法给出的是不是要的函数，由类型定：
  - 还不知道的类型等别的用处来定，同接点一样（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。
  - 没写类型的参数单独写时，没有别的东西说出它的类型，它就是要的那个函数；别的写法类型没人说时是常函数。`(def (kk g) g)`、`(def (tk g:num->num) (g 1))` 之后，`(def (f x) (tk x))` 是 `(f x:num->num) num`，`(def (g x) (tk (kk x)))` 是 `(g x:num) num`。所以单独写在 `if` 分支里的参数是函数；要分支给出它这个值，把参数写成 `x:_`，或者在分支里写 `(id x)`。
  - 写成 `x:_` 的参数在这里也是值，不管推成什么类型：`(def (f x:_) (tk x))` 是 `(f x:num) num`。所以 `(def (again x:_ f n) (if (n == 0) x (again (f x) f (n - 1)) 0))` 是 `(again x:a f:a->a n:num) a`，`(again 1 (id * 2) 5)` 是 32。推成函数类型时，它给出它存的函数，和别的值一样。
  - 它给出的函数定下 `A->R` 里的类型变量或 `_`：`(list.map (mk 2) xs)` 在每个元素上调用 `(mk 2)`，`(if c (mk 2) (mk 3) x)` 在 `x` 上调用选中的那个。`num->(num->num)` 也是 `A->R`，`R` 是 `num->num`：有 `(def (deep a:num) mk)` 时，`(ap (deep 1) 9)` 是加 9 的 `num->num`。
  - 是哪一条不随别的用处变：`(if c mk (mk 2) x)` 里 `mk` 把 `R` 定成 `num->num`，`(mk 2)` 在那里是错误，因为要的是 `num->num->num`，给的是 `num->num`。
  - 函数类型之间没有转换。不是函数的值原样或经一个 `@convert` 交给 `R`。
- 给出所传函数的实参和值实参一起照写的顺序求值，它的 `print`、赋值也和值实参的一样发生。`@tail` 参数（`if` 的分支）的实参只在那个分支运行时求值，求一次。
- 被调的 `def` 和写调用的函数体在同一组里（第 6 节）时，或者被调的是没写类型的参数时，规则一样：那个参数的类型和函数体一起定下，实参照它读。什么都定不下时，两种读法不同的实参是错误，别的是值（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。
- 写出的元组交给元组类型的参数时，它的各位置照参数的类型在那个位置上的类型同样读（《[元组](tuples_cn.md#syntax)》 第 1 节）。
- 类型是类型变量的参数是值参数（第 2.3 节）。一组里，任何一个函数体说出的都算：

  ```tenon
  :{
  (def (a n g) g |> (if (n > 0) (b grow (n - 1)) id))
  (def (b p n g) g |> p |> (a n))
  :}
  xs |> (a 2)                                    # [3, 5, 3, 5, 3, 5, 3, 5]：8 个元素
  ```

  - 不管谁先写，`b` 的函数体说出 `p` 是 `[num]->[num]`，所以 `grow` 是函数值。
  - 没有函数体说出 `p` 是什么时，给出值的一步之后的 `grow` 是错误：`nothing tells whether b takes a value or a function, and grow is read in another way for each: write p:TYPE in def (b p n g)`。

**报错**

- `use4 takes f:num->[num]->([num]->[num])->[num]; h is num->[num]->(([num]->[num])->[num]->[num])`：`(def (use4 f:num->[num]->([num]->[num])->[num] g:[num]) (f 1 g grow))` 之后的 `(use4 h xs)`。

</details>

<a id="untyped-params"></a>
### 2.3 没写类型的参数：种类和类型的推断

没写类型的参数，种类由类型定，类型由检查从用法推出。

- **种类由类型定，类型由用法定。**写在步骤位置读上一步的输出（`g |> p`）、带参数调用（`(p x)`）、交给别的函数的函数参数时是函数参数；它给出的值去到要函数的地方时也是：`(def (kk g) g)`、`tk` 要 `g:num->num` 时，`(kk h) |> tk` 里的 `h`。否则是值参数。单独写在要一个参数的函数的地方、又去要的不是函数的类型的地方时，它是那个类型的值，在要函数的地方是总给出它的函数（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。
- **调用定下它的参数个数。** `(f a b)` 有写出的两个，`x |> f` 有一个，不管别的用处是什么，写了 `_` 时也一样。别的用处要的个数不同就是错误：`(def (u f) (f 1) + (t2 f))`（`t2` 见第 2.2 节）报 `f is called with 1 argument and goes where num->num->num is taken: write f:TYPE`。写了 `f:num->num->num` 时，`(f 1)` 是另一个参数的函数。所以把检查给出的类型写上，不会改变这样的调用的读法。
- 交给值参数，或写在别的放值的地方时，它给出它存的东西。它所有的用法，作值的和作函数的，必须定出同一个类型。单独写成一步、没有上一步的输出可读时也是值：`(def (f x) (inc (x |> inc)))` 的 `x` 是 `num`。
- **把检查为所有参数找到的类型一起写出来，不改变程序怎么读**：一组互相调用的 `def` 里每个函数的参数都算，其中的类型变量留给检查。会改变时，不写类型的程序是错误，要写出类型。没写类型的名字单独写是值，写了函数类型的会读前面的值，所以参数推成函数时会碰到它（例子见下）：
  - 在给出值的一步之后当值读，写了类型就会对那个值调用；在 `@inline` 的函数体里，调用处的值也算这样的值（第 4 节）；
  - 写在一个实参里，写了类型后这个实参就是函数的函数体，不是值；
  - 不限于函数：类型由结合处说出，而类型先知道时那里会有几个选择（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。
- 这条规则说的是全部一起写出。只写出一部分时，别的参数可能找出别的类型：别的都说不出的类型，取值去的地方的类型或给那里的值的类型（同一节），而写出的类型更早说出它。有把一个值作成它的 some 的 `@convert` 时（《[求值](evaluation_cn.md#convert)》 第 3.3 节）：

  ```tenon
  (def (g x y) (g (opt.some 1) 2) + (g y 3))           # (g x:num? y:num) a where a: plus
  (def (g x:num? y:num) (g (opt.some 1) 2) + (g y 3))   # 同上
  (def (g2 x:num? y) (g2 (opt.some 1) 2) + (g2 y 3))    # (g2 x:num? y:num?) a where a: plus
  ```

- 检查对打印的程序写出的类型也守住这条规则（第 1 节）：不是 `@inline`、`@junction`、`@convert` 的函数里，没写类型的参数找到的、不含类型变量的类型。只写出这些就会改变程序怎么读时，同上是错误。
- **类型由检查定**，只从函数体推出：不看调用处，没有默认类型。函数体里所有用法一起解：交给 `sq` 是 `num`；`(def (f n) n + 1)` 是 `(f n:num) num`。
- 函数体查完后还没定下的类型成为签名的类型变量，按出现的先后写成 `a b c ...`，跳过看得见的类型的名字（《[词法和语法](syntax_cn.md#types)》 第 4 节）。函数是多态的，每个调用处各自实例化。程序里不写类型变量。
- 写的类型里可以用 `_` 把一部分留给检查（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）：不管推成什么类型，`p:_->_` 是一个参数的函数，`x:_` 是值，单独写在取函数的地方（第 2.2 节）和给出值的一步之后也一样。`(def (ap p:_->_ x:_) (p x))` 是 `(ap p:a->b x:a) b`。
- 可以写类型：`n:num`、`s:text`、`r:[num]`、`p:[num]->[num]`（全部写法见下；类型的写法见《[词法和语法](syntax_cn.md#types)》 第 4 节）。写了的类型就是参数的类型，用法照样要和它接得上。
- 参数只在函数体里看得见（词法绑定），不参与全局变量的查找，不能赋值。

<details>
<summary>例子</summary>

```tenon
(def (f n) n + 1)            # (f n:num) num
(def (ap p g) g |> p)        # (ap p:a->b g:a) b：p 在步骤的位置上，所以是函数
(def (both x y) (x, y))      # (both x:a y:b) (a, b)：没有什么定下类型
(def (add2 m n) m + n)       # (add2 m:a n:a) a where a: plus
(def (sub2 m n) m - n)       # (sub2 m:a n:a) a where a: arith
(ap sq 4)                    # 16
(both 1 "a")                 # (1, a)
(add2 "a" "b")               # "ab"：文本有 plus
(sub2 "a" "b")               # 错误：sub2: text has no arith
```

</details>

<details>
<summary>细节</summary>

**种类**

- 交给别的函数的函数参数、那个函数和它在同一组、那个参数没写类型时，随那个参数推出的类型（第 2.2 节末）。
- 值参数的用法：运算符的操作数、交给值参数、单独作一个值、单独写在赋值的右边、全局变量赋值的右边、作元组的位置。`(def (f g) x = g |> x)` 是 `(f g:a) a`。类型由检查给，读的时候不定类型。

**类型**

- 值参数同值变量，类型由接点定：
  - 交给 `assert` 的 `msg` 是 `text`；
  - 交给运算符 `+`、`<` 这些方法时同另一个操作数的类型；
  - 没有什么定下时签名带约束：`(def (add m n) m + n)` 是 `(add m:a n:a) a where a: plus`，`(def (sub m n) m - n)` 是 `(sub m:a n:a) a where a: arith`。
- 作为参数传给另一个函数的函数参数时，就是那个参数的类型：`(list.map f l)` 的 `f` 是 `a->b`，`(filter c)` 的 `c` 是 `a->num`，`(use4 h xs)` 的 `h` 是 `num->[num]->([num]->[num])->[num]`。
- 写在步骤位置时是一个函数：它的最后一个参数是前一步给出的值的类型，它的结果是下一步要的类型。
- 取它或换它的字段，`(.name a)`、`a |> (.age = 1)`，说出它是有这个字段的类型。几个类型都有时，由它别的用法定出是哪个（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）。
- 最后一个参数的类型是接收它的那一步按接点的规则要的类型（第 1 节）。
- 接点的选法取决于还没定的参数类型时，等别的用法定下它。最后由定义唯一定下，否则报错要写类型（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。

**推广**

- 带参数调用的参数的结果、它的参数也一样推广（第 8 节）：

  ```tenon
  (def (f3 p r g) g |> p |> r)          # (f3 p:a->b r:b->c g:a) c
  (def (kk g) g)                        # (kk g:a) a
  cap = 0
  (def (f2 n p g) g |> cap = n |> p)    # (f2 n:num p:a->b g:a) b
  (def (ap f) (f 1))                    # (ap f:num->a) a
  ```

- 在签名的类型变量上调用 trait 的方法（直接或经过别的带约束的函数）时，签名带上约束：`(def (show_it x) (pretty x))` 是 `(show_it x:a) text where a: pretty`（《[trait 和实现](traits_cn.md#constraints)》 第 3 节）。
- 比较、算术、写出值也一样（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）：

  | 操作 | 要 |
  |---|---|
  | `==`、`same`、`distinct`、`first` | `eq` |
  | `<`、`>`、`<=`、`>=` | `ord` |
  | `+` | `plus` |
  | `-`、`*`、`/`、`%` | `arith` |
  | `&`、`\|`、`^`、`<<`、`>>`、`~` | `bitwise` |
  | `print` | `show` |

  ```tenon
  (def (lt m n) m < n)                  # (lt m:a n:a) num where a: ord
  (def (has x l) l |> (any (id == x)))  # (has x:a l:[a]) num where a: eq
  (def (say x) (print "say" x))         # (say x:a) where a: show
  ```

- 函数体里调用自己用推广前的类型。
- 注解里不写类型变量：其中不是看得见的类型的名字，`a` 也好 `elem` 也好，报 `unknown type`；是看得见的类型的名字就是那个类型（`(type t ...)` 之后的 `x:t`）。

**写出的类型**

- 全部写法：`p:[num]->[num]`、`r:[num]`、`ns:[text]`、`n:num`、`s:text`、`x:text?`、`k:num?`、`u:(num, text)`、和类型 `x:(list num)`、`x:(opt num)`（即 `x:num?`）、`r:result`（《[和类型、case 和类型定义](sums_cn.md)》），以及别的函数类型：`pred:text->num`、`c:[num]->num`、`f:num->num?`、`f:num->num`、结果是函数的 `f:num->(([num]->[num])->[num])`（第 8 节）。

**每个参数都守的规则**

- 参数可以和自己模块或打开的模块的变量、函数、`def`、标签、类型同名，也可以和函数自己同名，在函数体里盖过它，不论它定义在哪里；全名仍是被盖过的那个，所以 `(def (f f:num) ...)` 的函数体里调用这个函数写 `program.f`（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。每种 `def` 的参数都这样：带 `@inline`、`@junction`、`@convert` 的，和 `impl` 里的方法的。参数不能是语言的词（`def`、`extern`），也不能重复。
- 参数个数的检查和内置函数一样：多写了参数时按个数报错，附上签名。
- 参数本身出错时只报那个参数的错误，内置函数和 `def` 的调用一样。
- 少写了参数的调用、单独写出的有参数的函数是剩下参数的函数值（《[求值](evaluation_cn.md#partial)》 第 8 节）。

**警告**

- `parameter q is never used in the body`：每个函数都一样，没有函数体的也是。

**报错**

- `p is a->b by its other uses, and with that type written it would be called here on the value before it: write p:_->_ for that, or give p where a function is taken, for the one it holds`：`(def (f p g) g |> p |> (print p))`，在给出值的一步之后把是函数的参数当值读。哪里都没调用它时，结尾是 `or p:_ for the function it holds`；那个值是 `@inline` 函数调用处的值时，写的是 `the value at the call`。
- `with n:num->_ written, the type found for it, p takes a function, and nothing tells whether (kk n) is that function or what it gives: write p:TYPE and n:num->_`：`(def (kk g) g)` 之后的 `(def (z p n) (p (kk n)) + (n 1))`。不写类型时 `(kk n)` 是值，只求一次；写了 `p:(num->num)->num n:num->num`，它是函数的函数体，每次调用都运行。
- `h goes where tk takes g:num->num and where add takes k:num`：`(def (f h) ((kk h) |> tk) |> (add h))`。
- `f is called with 2 arguments and with 1: write f:TYPE`：`(def (f3 f) (f 1 2) + (f 3))`，两处调用给同一个参数的参数个数不同。
- `n is num, and here it is called as a->b`：`(def (f n:num g) (n g))`。
- `filter takes c:num->num here, for c:a->num; c is num->text`：写了注解的 `(def (f c:num->text g:[num]) g |> (filter c))`。
- `g goes where sq takes n:num and where grow takes g:[num]: write g:TYPE`：一个值交给两个要不同类型的接点，`(def (a3 g) (sq g) + (head (grow g)))`。只在写出类型能解决时才要求写类型（《[求值](evaluation_cn.md#junctions)》 第 3 节）。
- `unknown type`：注解里的名字不是看得见的类型，比如类型变量。
- `parameter a cannot be assigned`：`a = id`、`n = 3`。
- `add takes 2 arguments; |> gives the last: (add k:num n:num) num`：`(add 1 2 3)`。
- `f takes n:num; grow gives [num], not a num`：`(def (f n:num g:[num]) g)` 之后 `xs |> (f grow)` 的 `n:num` 处。
- `empty takes 0 arguments: (empty) [a]`：没有参数的函数写了参数。

</details>

<a id="calls-closures"></a>
## 3. 值、调用和闭包

单独写的名字给出值或函数，调用填入参数，函数参数是带着写下它的运行的闭包。

值有这几种：数、文本、列表、外部值、none、元组、函数值（《[值、类型和管线](pipeline_cn.md#values)》 第 1 节）。

- 值变量（在文字里前面已经绑定过，`t = ...`）、值参数、函数的最后一个参数，单独写成一个名字时是一个值：给出它存的值，不读上一步的输出。名字不满足这些条件时读成函数名，所以写错的名字报 `unknown name foo`。
- 以值开头的管线 `g |> a |> b` 是这个值依次经过各步的结果，即 `(b (a g))`。不以值开头的管线 `a |> b` 是一个函数值。值怎样在步骤之间传见《[求值](evaluation_cn.md#passing)》 第 2 节。
- 函数的名字带不带括号都是调用（`f` 即 `(f)`）。参数没填完时调用的值就是剩下参数的函数值；一个也没填时是这个函数本身（《[求值](evaluation_cn.md#model)》 第 0 节）。少写最后一个参数和写全的调用见《[求值](evaluation_cn.md#missing-args)》 第 1 节。
- 函数参数是函数值（如 `[num]->[num]`）：`(p g)` 或 `g |> p` 调用它，`(p (p g))` 调用两次。
- 函数参数是闭包：传进去的函数带着它写下时所在的运行，即调用处的局部变量和参数。它在被调用的函数里每用一次就运行一次，读写的是调用处的局部变量，里面的参数指写下它的那个函数的参数。
- 全局变量沿调用链动态查找，读的是它运行时的绑定（《[变量与作用域](variables_cn.md#global-scope)》 第 1 节）。

<details>
<summary>例子</summary>

```tenon
(def (k p:[num]->[num] g:[num]) g |> p)
(def (f n g) g |> (k (if (head <= n) grow id)))
xs |> (f 3)                  # [3, 5, 3, 5]：条件在 k 里运行，读的是 f 的 n
xs |> (f 2)                  # [3, 5]
```

</details>

<details>
<summary>细节</summary>

**名字和管线**

- `empty` 是空列表。

**调用**

- 写出的最后一个参数和别的值参数一样是一项（2.1）：变量名、参数、常量、数、字符串、元组，或括号里的一步。例：`a |> (twice grow t) |> sq`、`u = (twice grow t)`。
- 括号里的一步 `(f x (sq |> grow))`，以值开头时是那个值经过各步，否则是上一步的输出经过各步。
  - `x` 读的仍是上一步的输出，所以它和 `sq |> grow |> (f x)` 只在 `x` 不读它时相同：`(def (f x:num g:[num]) g |> (add x))` 之后 `xs |> (f head (sq |> grow))` 给出 `[12, 28, 12, 28]`。
- 内置函数也可以写出最后一个参数，任何类型都一样：`(index 0 xs)`、`(distinct xs)`、`(filter (id > 3) xs)`、`(assert 1 "a")`、`(id 1)`。
  - 写出的最后一个参数不经接点。
  - 只在写满了参数、后面又是一项时才这样读：`(if c a u)` 的 `u` 是参数 `b`。
  - `(index 0 xs)` 给出 `X?`，那组接点不给 `X?` 写接点：要它带的值写 `(else D X)` 或 `case`。
- 一步的参数里少写了最后一个参数的调用由上一步的输出填入（《[求值](evaluation_cn.md#missing-args)》 第 1、5 节）；`def` 的函数体开头没有上一步的输出（第 1 节）。

**未知的名字和局部变量**

- 一个名字在它写的地方不是变量、参数、函数或定义时，只在这一项（`def` 的函数体，或顶层的一项）里有赋值绑定它时是局部变量，写在它前面或后面、分支里都算。由读写检查判断。
- 否则是未知的名字，写在哪个位置都一样（步骤、调用的参数、赋值的右边）：`(size bogus)`、`(f x bogus)` 报 `unknown name bogus`。
  - 这个位置看得到的某个名字 `G` 像是它的笔误时加上 `; did you mean G?`：函数（内置函数和 `def`）、标签、全局变量、参数和局部变量。3 或 4 个字符的名字是差一处编辑（加、删或改一个字符）的名字的笔误，更长的是差一处或两处编辑的名字的笔误；1 或 2 个字符的名字不给提示。有几个时写最近的，一样近的写按字母顺序的第一个：`(def (sqr n:num) n * n)` 之后，`3 |> sqrr` 和 `(f 1 sqrr)` 报 `unknown name sqrr; did you mean sqr?`。
  - 运算符的操作数里写 `unknown name bogus`。
- 没有参数的函数后面多写的名字按个数报错。

**函数参数是闭包**

- 条件里的 `input` 是调用处的那个变量。
- 再往下传时，里面的参数层层回到写下它的地方。`(def (k p:[num]->[num] g:[num]) g |> p)`、`(def (f n g) g |> (k (if (head <= n) grow id)))` 里的条件在 `k` 里面运行，读的仍是 `f` 的 `n`：`xs |> (f 3)` 给出 `[3, 5, 3, 5]`。

**全局变量和读写检查**

- 局部变量的读写检查对函数参数在调用处做：它可能在调用里的任何时候运行，也可能运行多次或不运行（同递归的 `def` 反复调用的函数参数）。
- 所以要让被调函数每做完一件事就更新调用处的变量，把更新它的一步作为函数参数传进去。

**报错**

- `assert takes msg:text; xs is [num], not a text`：列表写给 `msg:text` 的 `(assert 1 xs)`。
- `reads variable u where it may be unbound: ...`：`(f x u) |> u = 3`。
- `unknown name bogus`（和已知的名字相近时带 `; did you mean ...?`）。
- `empty takes 0 arguments: (empty) [a]`：`(empty x)`。

</details>

<a id="inline"></a>
## 4. 一次运行和 `@inline`

不带 `@inline` 的调用自己是一次运行；`@inline` 的 `def` 是有签名的函数，它的调用总是展开：函数体在调用处的那次运行里执行。

- **不带 `@inline` 的调用是一次运行**，不管函数体给出什么类型。它是作用域：函数体里的赋值在返回时撤销；函数体读得到调用处的绑定（动态作用域）。它有自己的局部变量：调用处的局部变量看不到（值参数除外），函数体里绑定的在返回后也看不到。
- **`@inline` 的 `def` 的调用是展开的**：不开新的运行，共享调用处的作用域，局部变量各是各的。它的签名、调用怎么读和转换实参、前一步怎么填它，都和不带 `@inline` 的同一个 `def` 一样。
- 函数体的各步接在调用处的序列里。里面给全局变量的赋值作用到那条序列的末尾：有全局变量 `cap = 0` 时，`(def @inline (lim n p:[num]->[num]) cap = n |> p)` 之后 `xs |> (lim 2 grow) |> (print cap)` 写 2。
- 参数照第 2 节传。值参数（也包括最后一个参数）在调用时求一次值，按值传；每次调用各存各的，所以嵌套的调用互不覆盖。函数参数是闭包。
- `@inline` 函数不是函数值：单独写出的名字不能传给函数类型的参数（`@inline` 函数的也不行），不能存进函数变量，也不能打印。它不能直接或经由另一个 `@inline` 调用自己。

**用哪种**：要让全局变量的赋值影响调用处后面的步骤，用 `@inline`；要隔离，用不带属性的 `def`。局部变量两种都不和调用处共用。

<details>
<summary>例子</summary>

```tenon
cap = 0
(def (lim2 n p:[num]->[num] g) g |> cap = n |> p)
(def @inline (lim n p:[num]->[num]) cap = n |> p)
xs |> (lim2 2 grow) |> (print cap)   # 写出 0，给出 [3, 5, 3, 5]：lim2 的运行在返回时撤销它的赋值
xs |> (lim 2 grow) |> (print cap)    # 写出 2，给出 [3, 5, 3, 5]：`lim` 的赋值持续到序列结束
```

</details>

<details>
<summary>细节</summary>

**展开**

- 调用写成 `NAME` 或 `(NAME ARG ...)`、函数体写成 `a |> b` 还是 `(a |> b)` 都一样。
- 函数体绑定的局部变量（值变量、函数变量、拆开绑定 `(a, b) = t` 的名字，《[元组](tuples_cn.md#binding)》 第 3 节）同 `case` 分支绑定的名字（《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）：
  - 每个调用处各自改名；
  - 只在这次展开的函数体里读得到，调用之后读不到；
  - 不和调用处同名的变量冲突；
  - 同一条序列里的几次调用可以绑定不同类型的值：`(def @inline (f t) t |> x = id |> x)` 之后 `(f 1)` 和 `(f "x")` 可以写在一起。
- **`@inline` 函数恰好在函数体读调用处的值（上一步的输出）时，用多出的一个最后一个参数接收它。** 这个参数不写在头里，报错里写作 `g`：`(def @inline (say k) (print sq k))` 之后，`3 |> say` 报告 `say takes (k:a, g:num); here it gets a num: (say k:a g:num) where a: show`。有结果和没有结果的函数体规则相同。
- 函数体里少写最后一个参数的调用由调用处的值填上时，函数体就读了它，和这个调用写在 `@inline` 调用处时相同：在函数体开头、运算数、实参、元组的位置、给 `if` 或 `case` 的值、赋值的右边、括号里，或者在另一个读它的 `@inline` 调用里，不论它调用内置函数、`def` 还是函数参数。赋值或别的没有值的步骤之后的一步读的仍是调用处的值；给出值的步骤之后的一步读的是那个值。
  - `(def @inline (lb) sq |> (add 1))` 在 `a |> lb` 里就是 `a |> sq |> (add 1)`，`3 |> lb` 给出 10。
  - `(def @inline (under k) sq <= k)` 在 `3 |> (under 20)` 里就是 `3 |> (sq <= 20)`，给出 1，`xs |> (under 20)` 经 `map` 给出 `[1, 0]`；`(def @inline (plus k) (add sq k))` 之后，`3 |> (plus 1)` 给出 10；`(def @inline (from k) (add k))` 之后，`3 |> (from 1)` 给出 4。
  - `(def @inline (say k) (print sq k))` 之后，`3 |> (say 1)` 写出 `9 1` 并把 3 传下去，同 `3 |> (print sq 1)`。
  - 没有上一步输出时（比如在不带 `@inline` 的 `def` 函数体开头），调用是函数值：`(under 20)` 是 `sq <= 20` 在那里给出的函数值，`(say 1)` 也是函数值。
- **别的函数体只有头里写的参数。** 缺的由上一步填，全写出时调用不需要上一步：`(def @inline (cube n:num) n * n * n)`。没有结果时，用法同任何没有结果的函数（《[求值](evaluation_cn.md#passing)》 第 2 节）：值同直接写在那里一样填入，不经接点，至多经一个 `@convert`，几个参数由一个元组填，这一步传下它收到的值。

  ```tenon
  (def @inline (isay x) (print x))
  (def @inline (check c:num m:text) (print c m))
  isay                   # 错误：isay is @inline, a macro put in place where it is written, which is no function value: it is written alone with no previous step's output; ...
  3 |> isay              # 写出 3，给出 3：传下 3
  7 |> (isay 5)          # 写出 5，给出 7：传下 7
  (isay 5)               # 写出 5：没有值
  (1, "a") |> check      # 写出 1 a，给出 (1, a)：传下 (1, a)
  (1, "a", 9) |> check   # 错误：check takes (c:num, m:text); here it gets (num, text, num): (check c:num m:text)
  ```

- 没写类型的参数单独写成函数体的第一步时是它的值，和不带 `@inline` 的 `def` 一样，不算读了调用处的值：`(def @inline (k x y) x |> (print y))`。写了函数类型的 `x:num->num` 在那里对调用处的值调用。`x:_` 也是值。
- 所以第 2.3 节的规则，把找到的类型全部一起写出不改变读法，对调用处的值也一样，凡是读它的地方都算：函数体开头，不给值的一步（赋值、`print`）之后，实参、操作数、元组位置里的调用、交给 `case` 的值，加不加括号都算。`(def (tk g:num->num) (g 1))`、`(def (inc n:num) n + 1)` 之后：
  - `(def @inline (z x) x |> tk)` 是那条规则的错误；
  - `(def @inline (z x:_) x |> tk)` 把 `x` 存的函数给 `tk`，`(z inc)` 是 2；
  - `(def @inline (z x:num->num) x |> inc)` 对调用处的值调用 `x`，`5 |> (z inc)` 是 7；
  - `(def @inline (z x) (tk x))` 不是错误：取函数的地方，写不写类型 `x` 都是那个函数；单独写在元组位置上的 `x` 也一样。
- 没写类型的参数的实参里，调用是读前面的值，还是作函数给出，看那个参数的类型；`(def (kk g) g)` 之后，`(def @inline (app f k) (print (f (kk inc)) k))` 是错误，要写出 `f` 的类型（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。
- 这是函数体露出来的唯一地方。它的参数仍只是头里写的，定义前的注释照头写。

**检查**

- 函数体在定义处检查一次；读调用处的值时，那个值就是最后一个参数。写错的函数体在那里报错，没有调用也报。
- 函数体里的接点、转换和读法在那里按它的模块看得见的定义选好，调用处不再选：`(def @inline (m x) x |> inc)` 之后 `(m (list.one 1))` 是错误，和不带 `@inline` 时一样；`(list.one 1) |> m` 给出 `[2]`。
- 互相调用的一组函数（第 6 节）里的 `@inline` 函数和这一组一起检查。
- 签名会泛化，每个调用各有类型：`(def @inline (pair_of x) (x, x))` 在 `(pair_of 1)` 里给出 `(num, num)`，在 `(pair_of "a")` 里给出 `(text, text)`。展开不改变类型，也不报错。
- 值实参按写的顺序各求一次值；函数实参放到函数体读它的地方，读几次时先存起来。
- 调用的错误和别的调用一样：`(def @inline (inc n) n + 1)` 之后 `(inc "a")` 报 `inc takes n:num; "a" gives text, not a num`。
- 名字是运算符的 `@inline` 定义（模块 `std.num` 的 `!= > >= && ||`）的调用写成中缀，报错和内建的一样说写下的调用和操作数：`x` 是文本时 `x > 3 has operands of two types: text and num`；`o` 是 `num?` 时 `o > 3 has operands of two types: num? and num: write (else D o)`。
  - 操作数的类型和签名写的类型不合时只说这个操作数：`1.0 && 1` 报 `&& needs a num; 1.0 gives f64`，和 `!1.0` 一样。
  - 值参数的操作数是值。函数参数的操作数是读所在这一步的值的一步，不管函数体给它什么（《[求值](evaluation_cn.md#operator-reading)》 第 5 节）；实参的读法只有这一处例外。

**不是函数值**

- 这里单独写的名字指要参数或要上一步输出的 `@inline` 函数；不写参数的 `(h)` 同 `h`（《[求值](evaluation_cn.md#model)》 第 0 节）。
- 写在函数类型位置里的调用 `(h ...)`、含它的管线 `(h |> grow)` 是在那里展开，可以写：`xs |> (union id (lim 2 grow))`、`xs |> (union id ((lim 2 grow) |> grow))`。
- 不带参数、只给出一个值的 `@inline` 函数（`(def @inline (two) 2)`）就是那个值。
- 读到时就展开：之后重新定义它，已经读好的地方不变（没有晚绑定，第 6 节）。

**参数**

- 任何类型的参数都可以。
- 参数的种类和调用处怎么读实参由签名定，和别的 `def` 一样（2.1 到 2.3）。给函数参数写的、给出函数值的东西在调用时求一次值，和值实参一样；函数体则放到读它的地方。
- 函数体以最后一个参数单独开头时（没写类型或写的不是函数类型，同第 2 节），调用少写它时它是调用处上一步的输出，写出时是写出的值。
- 值参数存实参给出的东西，也可以是函数值：`(def @inline (k g:_) g |> tk)` 之后，`(def (u h) (k h))` 是 `(u h:num->num) num`，`5 |> (k inc)` 给 `k` 的是函数 `inc`，和不带 `@inline` 时一样。
- 以值、表达式或别的调用开头时，最后一个参数和别的参数一样，不管类型。
- 开头的赋值的右边是值时（`x = t`、`(a, b) = (t, t)`），看它后面的第一步：`(def @inline (f t) x = t |> x)` 以值开头，`(f 1)` 写在没有上一步的输出的地方给出 1，同写在那里的 `x = 1 |> x`。没有值、什么都不读的一步也跳过：`(def @inline (log x:num) (print x) |> x)`。
- 表达式、元组或调用里没有东西读上一步的输出时就是值，有没有括号都一样：`(def @inline (up x:num) (x + 1))` 和 `(def @inline (up x:num) x + 1)` 相同，`(up 7)` 在程序开头也是 8。
- 所以 `(def @inline (first_of l) l |> (index 0))` 之后：
  - `(first_of r)` 是 `r` 的第一个元素；
  - 单独写在要元素的地方是上一步输出的第一个元素：`xs |> first_of` 是 3；
  - 照写下的样子打印（`(first_of r)`、`first_of`）；展开后的那一步给出函数体给出的类型。
- 给出数、文本、元组或函数值的函数也可以带 `@inline`：函数体在调用处的运行里求值，给出那个值：`(def @inline (cube n:num) n * n * n)`、`(def @inline (mk n) (n + 1, n))`。

**报错**

- `unknown name x`：`(f 1) |> x`，调用之后读函数体绑定的变量。
- `def @inline (never x): x + "a" + 1 has operands of two types: text and num`：函数体里的错误，在定义处报。
- `h is @inline, a macro put in place where it is written, which is no function value: ...`：`(list.map h xs)`。

</details>

<a id="result-type"></a>
## 5. 返回类型

返回类型就是函数体的类型，推出的签名的最后写着它：`(try_without p:[a]->[b] g:[a]) [b]`（第 9 节）、`(def (big k g:[num]) (head g) > k)` 的 `(big k:num g:[num]) num`。

- 函数的调用写在哪里都一样读：没有参数时写名字，有参数时写 `(NAME ARG ...)`；写在步骤位置、表达式里、要文本的地方、赋值右边、`print` 的参数里都是同一个调用。
- 它给出的类型接不接得上所在的位置由检查看，不看它返回什么来读。
- 返回数的函数写在要 `num` 的地方：`(if (big 3) p id)`、`(filter (big 3))`、`n = (big 3)`、运算符的操作数。也可以作管线的一步（《[求值](evaluation_cn.md#passing)》 第 2 节）。最后一个参数没写时由上一步的输出填入，写了时是那个值：`(big 3 t)`、`(big 3 (grow |> grow))`。
- `X?` 给要数的地方是检查错误（《[求值](evaluation_cn.md#convert)》 第 3.3 节），所以返回数的函数要写出空列表时用的数：`(def (small k g:[num]) (else 9223372036854775807 (index 0 g)) < k)`。

<details>
<summary>细节</summary>

**函数的调用写在哪里都一样读**

- 内置函数、之前定义的 `def` 和同一组的 `def` 都一样：
  - `(def (z1 x:num) x + 1)` 之后 `(if 1 (z1 2) id 0)` 给出 3：`if` 的 `p:a->b` 那一步给出数；
  - `(def (l1 t:num) (list.one t))` 之后 `((l1 3) + 1)` 报错。

**返回数的函数**

- 没有参数的函数写在括号里时，`(f)`、`(f t)`、`(f (a |> b))` 是调用，`(f < 3)` 是括号里的管线（一步运算符表达式）。
- 这种函数的调用和别的一样是一次运行，带 `@inline` 时在调用处的运行里求值。
- 相邻步骤的类型按《[求值](evaluation_cn.md#passing)》 第 2、3 节相接。

**报错**

- `(l1 3) + 1 has operands of two types: [num] and num`：返回列表的函数写在表达式里。

</details>

<a id="redefinition-recursion"></a>
## 6. 名字、重新定义、先调用后定义和递归

函数名属于模块；一个源文本里一个名字只定义一次，之后的源文本里同一个名字的 `def` 处处替换前面的。`def` 可以在定义之前调用，也可以调用自己。

- 函数名和同一个模块里的变量（全局的，和顶层语句绑定的局部的，包括函数变量）、函数（内置的和已定义的 `def`）不能重复。不同模块可以有同名的函数。不带模块的 `(def (f) ...)` 定义本模块的 `f`；`(def (m.f g) ...)` 重新定义模块 `m` 的 `f`（《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）。
- 程序先整个读完、检查，再执行。不带 `@inline` 的 `def` 的调用在运行时取这个全名**最后的**定义：之后的源文本里同一个名字的 `def` 替换它的所有调用，也包括在它之前读好的调用。同一个源文本里的第二个是错误（《[程序](program_cn.md#define-once)》 第 1.1 节）。新的定义要守住原来的签名。
- 定义的先后不影响类型，不用为此写类型：同一个源文本里，前面的项和函数体可以调用后面才定义的 `def`，`def` 可以互相调用。
- 任何不带 `@inline` 的 `def` 都可以调用自己：直接、经过别的函数或经过函数参数（交给内置函数的函数参数也是）。循环就是递归写的 `def`。在进程里运行时，嵌套的调用多于这次运行设定的层数（默认 2000），运行以错误结束；编译成 Rust 的程序没有这个限制（见下）。
- 不带 `@inline` 的 `def` 在函数体的尾位置调用它自己时，这次调用不另算一层，栈也不随次数增长，所以递归写的循环没有次数的限制：

  ```tenon
  (def (count n:num acc:num) (if (n == 0) id (count (n - 1) (acc + 1)) acc))
  (count 1000000 0)  # 1000000
  ```

<details>
<summary>细节</summary>

**名字**

- 之后的源文本里的 `def @inline` 可以重新定义已有的 `@inline` 函数，签名也可以不同：写在它后面的项用新的定义，写在它前面的用原来的，互相调用时也一样。
- 带不带 `@inline` 的定义不能互相替换。

**函数体用到的全局变量**

- 一项在它的函数体用到的、同一个文本里的全局变量之后读：读它或给它赋值都算用到。参数，和 `case` 的模式在它的分支里绑定的名字，是局部的名字，不算用到后面才定义的全局变量：`(def (total p) (case (a, n) a + n p))` 之后写 `(print (total (1, 2)))`，再写 `n = 5`，不是环。
- `impl` 的方法用到的，`@junction` 和 `@convert` 的函数体用到的，用到这个 `impl`、这个交接或转换的地方都用到：那里调用的方法或运算符、`print`、内置函数、别的函数、`@derive` 造出的 `impl`。文本里没有名字说出这种用法，由类型检查找出，错误是那一步的：`(impl (eq box) (def (== a b) n == n))` 之后写 `(print ((box 1) == (box 1)))`，再写 `n = 0`，报 `(print ((box 1) == (box 1))) reads n before it is defined`。程序的值在它的各步都运行完以后才写出。
- **`@junction` 或 `@convert` 对整个文本有效**，它所在位置的上面和下面都算，每种项都算：语句、全局变量的定义、带和不带 `@inline` 的 `def`、`impl` 的方法。所以 `(def (tl l:[num]) l)` 之后，`(def (f) (tl 3))` 和 `(print f)` 可以写在 `(def @convert (one x) (list.one x))` 上面。各步仍按文本的顺序运行：`one` 的函数体读 `n` 时，`n = 1` 上面用到 `one` 的一步是上一条的错误，`m = (tl 3) reads n before it is defined`。
  - **它的函数体用到的**，直接用到或经过函数、全局变量的定义用到，在它之前读，不用它：否则两者互相用到。有 `(def @convert (one x) (h x))` 时，`(def (h x) (list.take (list.length (tl 3)) (list.one x)))` 报 `def (h x): tl takes l:[num]; 3 gives num`。函数体用到什么只看名字：它里面写的这个文本的函数和变量。
  - **有几个时**，函数体不用这个文本的函数和变量、上面除了文本开头的没有别的 import 的，处处有效。别的按文本的顺序读，每个在它的函数体用到的之后；一个函数体用到的项，对这些只用第一个用到它的那个上面的。`(def @convert (some x:num) (h x))` 写在 `(def @convert (one x:num) (g x))` 上面，又有 `(def (h x:num) (list.index 0 (tl x)))` 时，报 `def (h x) takes @convert one, which is read after @convert some, which uses this item: define it above @convert some`。
  - **同一个表达式不会在文本的一处用这一个、在另一处用另一个。** 函数体用到的项找到了一个合适的，而文本别处会用的是在这里无效的另一个时，是错误：`(def @convert (one x) (list.one x))` 之后 `(def (h) (list.length (tl 3)))` 是对的；文本里还有 `(def @convert (two x:num) (list.take h (list.one x)))` 时，报 `def (h) takes @convert one where @convert two fits too, which uses this item: write the call of a function there instead`，这里写 `(tl (list.one 3))`。
  - **`(import M)` 带来的，即 `M` 导出的，也对整个文本有效。** 但 `import` 在它上面的语句和全局变量的定义之后读，所以也在这些用到的函数之后。这样的定义和这样的函数不用这个 import 带来的、写在它下面的、函数体用到它下面的东西的：要用这样一个时是错误，并说出该移动什么，如 `m = (tl 3) takes @convert one, which is defined below the import at prog.tn:4:1: write that import before this item`。import 上面的语句全都可以用，import 上面的语句和定义都没有用到的函数也是。
  - 类型、标签、trait 和方法的名字，import 带来的名字，只在它们那一项的下面看得见，不管各项按什么顺序读：`(def (f) (g (a 1)))` 写在 `(type t <a: num>)` 上面报 `unknown name a`。
  - 之前的源文本保持它选定的：会话里之前输入的不用之后输入的（《[交互会话](repl_cn.md)》 第 1 节）。

**不带 `@inline` 的 `def` 按全名是全局的，调用时才取定义**

- 后面的同名 `def` 在另一个源文本里：程序重新定义它导入的模块的函数，或会话里之后的项。它替换的调用包括别的函数的函数体里的、导入的模块里的、传给内置函数的函数参数里的。
- 新的定义按原来的签名检查：参数和结果先定成原来的类型，再推函数体。
  - 新的函数体可以更一般：`(def (f g) g)` 替换 `(f g:[num]) [num]` 时签名仍是原来的。
  - 参数的个数和种类对不上时报错写出两个签名（参数名可以不同）。
  - 新的函数体照常读；给出的类型不是原来的结果类型时由检查报错。
- 宿主的库给程序留的管线就这样被程序替换。

**先调用后定义**

- **分组**：检查前先把源文本的所有项读成语法树，不带 `@inline` 的 `def` 按函数体里调用的 `def` 分组。互相调用（直接或经过别的 `def`）的在同一组。
- 被调用的组先推出签名并泛化。同一组的 `def` 一起推断，组内的调用用同一个还没泛化的类型，整组推完再泛化（同 Haskell 顶层定义的依赖分析）。
- **读的时候**组里的函数体只读一次，组里的函数只知道头：
  - 参数的个数、写了的类型；
  - 最后一个参数是不是函数体开始的值、调用少写时由上一步的输出填入：函数体以它单独开头，它没写类型或写的不是函数类型。这条只看头和函数体的写法，每个不带 `@inline` 的 `def` 都按它定，所以组里组外一样。
- **取决于它们的类型的读法**不在读的时候定，由整组的检查定（同 Haskell 先推断类型、再按类型展开）：
  - 头里没写类型的参数那里的实参，见第 2.2 节末；
  - 组里的函数给出什么（列表或别的值、数、文本、没有值）是它的结果类型，由检查推出。它的调用和任何函数的调用一样，写在步骤、表达式、要文本的地方都读成一个调用，由检查看接不接得上（第 5 节）；
  - 它给不给值由函数体说出，在类型之前定：函数体里有一步给值就给；只调用组里的函数的，除非其中有一个不给值，也给。`(def (f n:num) (g n) |> sq)` 里 `g` 没有结果时 `sq` 是函数值（第 4 节）。
- **什么都说不出的**照组外读：`(def (kk g) g)` 的 `g` 是任意类型的值参数。
- **每个函数体给出它自己的结果。**组里的调用要什么不改变它：函数体给出 `num`，这个函数就给 `num`，别的函数体经 `@convert` 把它当 `[num]` 取时也一样。
- 函数体给出数或文本的（检查推出的）是返回数或文本的函数（第 5 节）：`(def (f n:num) (g n))` 和 `(def (g n:num) (n == 0) || (f (n - 1)))` 都给出数。
- 只给出互相给出的结果时，结果是类型变量：`(def (f n:num) (g n))` 和 `(def (g n:num) (f n))` 是 `(f n:num) a`、`(g n:num) a`。
- 推不出唯一的类型时是类型错误，提示写出参数的类型，不按默认猜。
- **全局变量**：函数体（`@inline` 的也是）也可以读同一个源文本里后面才赋值的全局变量，类型取自定义它的赋值。全局变量的定义调用了读它的函数时是环，报错。

**递归**

- 解析时不检查会不会停。
- 嵌套的调用是 `def` 的调用、函数值的调用、内置函数运行它的函数参数。
  - 层数是运行入口的设定 `max_depth`，核心的默认值 2000（《[宿主怎样登记](host_cn.md)》 第 6 节）。
  - 到默认的 2000 层也不会栈溢出。
  - 编译成 Rust 的程序不数层：没有上限，也没有这个错误，递归多深就换到多少个新的栈段（《[检查与警告](errors_cn.md#runtime)》 第 2 节）。
- 报错 `recursion deeper than 2000 calls in f, the run's limit` 里的 `f` 是超出的那一层调用的函数：

  | 调用的是 | `f` 写成 |
  |---|---|
  | `def` | 它的名字：`(def (loop n:num) (loop n) + 1)` 之后 `(loop 1)` 报 `recursion deeper than 2000 calls in loop, the run's limit` |
  | 函数值、闭包 | 它在源文本里写的那一段，原样照抄，括号、空白、注释和换行都在内：`(id + 1)`。`@inline` 定义的函数体里写的取定义所在的源文本，比如 std 的 `num.tn` |
  | 单写的名字、语言做出的源文本里没有的项 | 它的项 |

- 一个调用的值参数在进入这个调用、算它这一层之前求值（不管最后一个参数写没写出），所以实参里的调用和这个调用在同一层：

  ```text
  (def (pred n:num) n - 1)
  (def (deep n:num x:num) x |> (if (n == 0) id (deep (pred n))) |> (id + 1))
  (deep 1999 0)      # 2000：每个 pred 和它的结果交给的 deep 一样深；最深的调用正好是第 2000 层，不超
  ```

**自尾调用**

- 只在运行时这个全名的最后的定义就是正在运行的这一个时才是自尾调用；它在原地接着运行函数体。
- 尾位置是：
  - 函数体的序列的最后一步；
  - 尾位置上的 `case` 的分支；
  - 尾位置上的内置函数调用里 `@tail` 参数的实参（`if` 的两个分支，《[标准库](std_cn.md#declarations)》 第 1 节）；
  - 尾位置上的 `@inline` 调用展开后它的函数体里的尾位置，包括写在那里的函数参数的实参（第 4 节）。
- 一步要原样交给它所在的位置才是尾位置。经接点交给它的（一个列表经 `map` 的每个元素）、它的结果还要经 `@convert` 的不算。
- 别处的调用照常算层：运算符的操作数、值参数的实参（调用时就求值）、赋值的右边、后面还有一步的调用（`((down (n - 1)) |> id)`）。
- 互相在尾位置调用的 `def`（`even` 调 `odd`、`odd` 调 `even`）每次仍算一层，函数值的调用、不带 `@inline` 的 `def` 运行它的函数参数也是。
- 自尾调用照它代替的递归看全局变量：每次调用是一个作用域（第 4 节）；一轮里的赋值在下一轮看得见，都到最初那次调用返回时撤销。

**报错**

- `f is already defined at prog.tn:1:1: a source text defines a name once`：一个源文本里有 `f` 的两个 `def`，或有 `f` 的 `def` 和变量 `f`。
- `list.empty is a built-in function`、`the name of a variable`：函数名和同一个模块里内置函数或变量的名字重复（`(def (list.empty) 1)`，先前的源文本里有 `x = 1` 或 `x:num->num = inc` 时的 `(def @inline (x) 1)`）。
- `def (case x): case is a word of the language`：名字是语言的词（《[词法和语法](syntax_cn.md#call-or-group)》 第 6 节）；`def (_ x)` 也这样，参数写 `_` 是 `def (f _): parameter _ is a word of the language`。
- `f is already defined as a function that runs on its own; a later definition replaces it only with the same attributes`，反过来是 `... as a function @inline; ...`。
- `f is defined before as (f g:[num]) [num]; a later definition replaces it only with the same signature, not (f n:num g:[num]) [num]`
- `the body gives text, where its definition before gives [num]`：原来给出列表，新的 `(def (f g) (show g))` 给出文本。
- `this item uses the item at prog.tn:1:1, which uses it: only functions (def without @inline) may use each other`：经过全局变量的环。
- `recursion deeper than 2000 calls in f, the run's limit`：运行时，只在进程里运行时。

</details>

<a id="errors"></a>
## 7. 错误和警告

错误在程序运行前报出；警告不挡住运行。《[检查与警告](errors_cn.md)》有全部的检查。

**报错**（解析时）

- 参数名冲突、重复、用法矛盾、被赋值；
- 未知的类型、属性；
- 一个值交给两个要不同类型的接点（`g goes where ... and where ...: write g:TYPE`）；
- 调用处参数的个数不对（按个数报，附上签名）；
- 函数写在 `=` 左边（`f is a function and cannot be assigned`）；
- 函数给出的类型接不上所在的位置（返回列表的函数写在表达式里：`(l1 3) + 1 has operands of two types: [num] and num`）；
- 要数的地方给了列表（《[求值](evaluation_cn.md#junctions)》 第 3 节）；
- 一个源文本里一个名字定义两次；
- 重新定义 `def` 时签名或属性不同；
- 读没绑定的局部变量（每个 `def` 的函数体单独检查，参数算已绑定）。

**只给警告**

- 函数体里没用到的参数；
- 定义了却没用到的函数（`(def (f p n) ...) is never used: it runs only where a later item calls it`）；
- 丢掉前一步的值的、不读上一步输出的一步（《[求值](evaluation_cn.md#passing)》 第 2 节）；
- 《[检查与警告](errors_cn.md)》对每条管线做的那些检查，对每个 `def` 的函数体也单独做。

<a id="function-values"></a>
## 8. 函数类型和函数值

函数值的类型是函数类型 `A->B`；本节讲这种类型怎样写、函数值从哪里来、怎样调用。

- `A->B` 的参数可以有多个：`A->B->C` 取 `A` 和 `B`，给出 `C`。参数的个数是类型的一部分。结果是函数时写在括号里：`A->(B->C)` 只取 `A`，给出 `B->C` 的函数值，和 `A->B->C` 是不同的类型。
- 函数值从这些地方来：
  - **少写了最后一个参数的调用**写在函数类型的位置：`sq`、`(add 1)` 是 `num->num`，`grow`、`(union id grow)` 是 `[num]->[num]`；
  - **写在函数类型位置的表达式或管线**：`(keep_if (sq <= 20))`；
  - **部分应用**、**函数参数**（第 2 节）和**函数变量**（写了函数类型的变量）：`f:num->num = sq`，或者 `f:_->_ = sq`，其中的部分由检查推断（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）。
- 函数值照函数调用：`(pred t)` 或 `t |> pred`，和 `(p g)` 一样；作运算符的操作数时写在括号里：`((pred t) > 5)`、`(t |> pred)`。
- 函数变量的值是闭包：绑定时抓下它读到的局部变量当时的值和调用的参数。在哪里用都一样，之后再给那些变量赋值也不影响它。
- 函数类型之间没有转换：函数值只交给同一个函数类型的位置（类型变量照常合一）；在取一个参数的函数的地方，也可以给几个参数的函数，只要给它的值是第一个参数的类型，或是全部参数的元组（[第 2.2 节](#several-lacking)）。取几个参数的函数的地方只能给参数个数相同的函数：`f:num->num->num = (if c add add)` 是错误，因为 `if` 缺的是一个参数、给出 `num->num`；要写 `f:num->(num->num)`。要逐个元素用一个函数时写成一步，由接点逐个调用：`xs |> (union id (add 1))` 给出 `[3, 5, 4, 6]`。
- 函数类型没有 `show`，所以 `print` 和程序的值不收函数值和含函数值的值（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）。

<details>
<summary>例子</summary>

```tenon
(def (f g:[num]) g |> k = 10 |> h:num->num = (add k) |> k = 20 |> h)
xs |> f                      # [13, 15]：h 留着绑定时捕获的 k
```

</details>

<details>
<summary>细节</summary>

**函数类型**

- 参数和结果可以是任何类型：`num->([num]->[num])->[num]`、`text->num`、`(num, num)->num`、`num->num?`、`(text->[num])->[num]`。
- 参数本身是函数类型时也写在括号里：`([num]->[num])->[num]` 取一个管线。
- 只有一个参数、这个参数不是函数的函数类型（`text->num`、`[num]->[num]`、`a->b`、`num->(num->num)`、`(num, num)->num`）的参数照第 2.2 节读：写在那里的一步是函数值，没写最后一个参数的调用读的是那个函数被给的值，不管参数是什么类型。
- 别的函数类型（`num->([num]->[num])->[num]`、`([num]->[num])->[num]`）写的就是函数值本身：部分应用，或给出这种值的写法，求值一次（[第 2.2 节](#three-cases)）。
- 类型变量或 `_` 代表什么，都不改变参数的个数：`b = num->num` 时 `a->b` 是 `A->(num->num)`，只有一个参数，给出一个函数。所以 `(def (ap f x) (f x))` 的 `f` 在每次调用里都是一个参数，`(f x)` 是写全的调用。
- 函数值总是在全部参数上调用。少写了参数的调用是其余参数的函数值，就在那里做出：`g:num->num->num` 的 `(g 1)` 是 `num->num`，写了的实参求值一次。`p:a->b` 的 `(p x)` 运行 `p`，它给出的是函数时也一样：有了 `(def (loud x) y = x |> (print "ran") |> y)` 之后，`f:num->num->num = (num.if c loud loud add2)` 在绑定 `f` 的地方打印 `ran`，而不是在调用 `f` 时。

**函数值从哪里来**

- **少写了最后一个参数的调用**是类型为"最后一个参数 -> 返回"的函数值：`(big 20)` 是 `[num]->num`。顶层开头没有上一步的输出时，只差最后一个参数的调用写在哪里都是这样的函数值（《[求值](evaluation_cn.md#bare-names)》 第 4 节）。
- **部分应用**：前面没有步骤给值时，缺参数的调用给出缺的参数的函数值（《[求值](evaluation_cn.md#partial)》 第 8 节）。
  - 程序开头的 `(if (head > 1))` 是剩下 `p`、`q`、`x` 的函数值 `([num]->a)->([num]->a)->[num]->a`。`xs |> (if (head > 1))` 是错误：缺的参数要一起填，列表接不上。
  - 《[求值](evaluation_cn.md#partial)》 第 8 节的 `f1` 写在取它整个类型的参数位置时是它整个的函数值。
- **写在函数类型位置的表达式或管线**：里面没写最后一个参数的调用读这个函数被给的值（《[求值](evaluation_cn.md#operator-reading)》 第 5 节）。
- **函数变量**：函数变量是存函数值的局部变量（《[变量与作用域](variables_cn.md#locals)》 第 5 节）：`small:num->num = (sq <= 20)`、`f:num->num = (under 20)`、`g:[num]->[num] = (union id grow)`。
  - 右边照那个类型的参数的实参读（[第 2.2 节](#three-cases)）：函数体、它给出的函数（在绑定变量的地方求值一次）、或常量。
  - 写的类型可以把一部分留给检查：`p` 是 `a->b` 的 `def` 里的 `h:_->_ = p`。右边照它读，和任何一个参数的类型一样：`(def (mk n:num) (add n))` 之后，`h:_->_ = (mk 2)` 是 `(mk 2)` 给出的函数，类型 `num->num`，别的用处不会把 `h` 定成别的类型：后面的 `j:text->num->num = h` 是错误 `j holds text->num->num; h is num->num`。
  - 不写函数类型时是值变量（《[变量与作用域](variables_cn.md#typed-names)》 第 8 节），没写类型时类型是右边给出的值的类型：上一步给出 `[num]` 时，`f = (index 0)` 是 `num?`，`t = grow` 是 `[num]`；右边给出函数值时报错。
    - 这条规则看检查在写变量的地方给右边的类型。多态的 `def` 里这个类型可以是类型变量，不是函数类型，所以变量不用写类型；`def` 的实例把那个类型变量定成函数类型、变量存的是函数值时也是这样：`(def (hold r) t = r |> t)` 是 `(hold r:a) a`，`g:num->num->num = (hold add)` 可以运行。写了 `r:num->num->num` 时，`t` 要写成 `t:num->num->num`。
  - 同一个名字只能存一种。
- **单独写的函数名**（内置函数和 `def` 一样）：什么时候是函数值、什么时候求值，见《[求值](evaluation_cn.md#bare-names)》 第 4 节。
- **给出函数值的 `def`**：函数体给出函数值（`(def (h x) (f1 x))`）时，这个函数值就是结果。签名是 `(h x:num) ([num]->[num])->[num]->[num]`，`h` 的类型是 `num->(([num]->[num])->[num]->[num])`（《[求值](evaluation_cn.md#partial)》 第 8 节）。
- **返回数、最后一个参数没写的调用**：`(def (under k t) (sq t) <= k)` 是 `(under k:num t:num) num`。
  - 写在要数的地方时由上一步的输出填入（一个元素），得一个数：`xs |> head |> (if (under 9) sq id)` 给出 9。
  - 写在只有一个参数的函数类型的位置时，那个函数被给的值填入 `t`：`(filter (under 20))`、`(keep_if (under 20))`（《[求值](evaluation_cn.md#bare-names)》 第 4 节）。
  - `(def (f) x + 1)`（`x` 是存数的全局变量）没有参数，返回数。

**调用**

- 写出的参数原样或经一个 `@convert` 交给 `pred` 的参数：`(def (ap f:num->num t:num) (f t) + 0)`。
- 单独写在要数的地方时由上一步的输出（或函数类型位置上那个函数被给的值）填入：`(filter (f < 5))`。
- 没写注解的参数被这样调用时，参数类型由检查定：`(def (ap f t:text) (f t) > 1)` 是 `(ap f:text->num t:text) num`。
- 参数不止一个的函数值照调用函数的规则调用：`(h 3 grow)` 从左填参数。少写时上一步的输出经接点填缺的；接不上时给出新的函数值。
- 没写注解的参数带着参数调用时，写出的就是它的全部参数（[第 2.3 节](#untyped-params)）：`(def (k h) (h 3 grow))` 的 `h` 是 `num->([num]->[num])->a`。
- 函数变量的调用和别的调用一样读：`f:num->num` 单独写在步骤位置拿到列表时经 `map` 对每个元素调用，给出 `[num]`（同 `sq`，不看结果是不是数）。

**函数值是闭包**

- `(def (f n g) g |> small:num->num = (sq <= n) |> (keep_if small))` 里的 `small` 在 `keep_if` 里面求值时读的仍是 `f` 的 `n`。
- 所以函数变量的值里不能给它绑定所在的运行的局部变量赋值，赋值只会落在副本上（报错见下）。
  - 要更新调用处的变量就把管线作为函数参数传（第 3 节）。
  - 只在函数值里面绑定的局部变量照常。
- 函数值在造出时复制它读到的变量，函数参数做成的函数值也一样：`h:num->num = q` 复制 `q` 的实参这时读到的调用处的变量。
- 它的函数体给这些副本赋值时，这个赋值只在这一次调用里看得见：每次调用都从造出时复制的值开始，函数值没有可变的状态。

  ```tenon
  (def (twice q:num->num) h:num->num = q |> (h 0) + (h 0))
  (def (t n:num) c = n |> (print (twice (c = c + 1 |> c))) |> c)
  (t 10)     # 写出 22，给出 10：h 的两次调用都从 c 为 10 开始
  ```

- 函数参数本身被调用时（`(q 0)`、`0 |> q`，写在哪里都一样，`if` 的分支里也是）照第 3 节在调用处的运行里运行，给调用处的变量赋值：把 `(h 0) + (h 0)` 换成 `(q 0) + (q 0)` 时，和是 23，`c` 成为 12。
- 实参里先赋值、后读的变量（`(newest = id |> low + newest)` 的 `newest`）函数值不复制：在函数值里它是每次调用自己的变量，赋值不落到写下实参的运行里。
- 函数参数传进去的是参数和写下它的运行（第 3 节）。

**函数类型之间没有转换**

- `num->num` 不当 `[num]->[num]` 用，`[num]->num` 不当 `num->num` 用。
- 单独写的函数名、函数变量、函数参数在这里都一样（《[求值](evaluation_cn.md#bare-names)》 第 4 节）。
- `(filter (big 4))` 里 `big` 的最后一个参数是 `g:[num]`，元素经 `@convert one` 成为只含它的列表。
- 要数的位置给 `a->num` 的函数时由上一步的输出填入（第 5 节）。

**函数值不能写出**

- 要看函数的签名和类型用宿主的工具：打印程序时写出各 `def` 的签名，内置函数的声明可以列出。语言的测试用 `# expect signature NAME: SIGNATURE` 查推出的签名。

**多态和循环**

- 核心函数和推出的 `def` 是多态的（第 2 节），用户不写类型变量；类型里可能是类型变量的部分写 `_`。
- 语言里没有遍历列表元素的循环：对每个元素做的事由库或程序的接点（《[求值](evaluation_cn.md#choosing)》 第 3.2 节那组的 `map`、`each`）或 `list.map` 这类函数做（《[求值](evaluation_cn.md#junctions)》 第 3 节）。

**例子**（各段都能读进来，`#` 后是签名或程序的值）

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
(def (pick pred t) t |> (if ((pred t) > 5) grow id))   # pred 推成 [num]->num
xs |> (pick (head * 2))                                # [3, 5, 3, 5]：对 t 求值，t 的第一个元素的两倍是 6
```

```tenon
cap = 0
(def (with_cap n p:[num]->[num] g) g |> cap = n |> p |> (print cap))
(def (app p:[num]->[num] g:[num]) g |> p)
xs |> (app (with_cap 8 grow))                          # 写出 8，给出 [3, 5, 3, 5]：def 少写最后一个参数
```

```tenon
(def (keep_if pred g:[num]) g |> (filter pred))
(def (small_only n g) g |> small:num->num = (sq <= n) |> (union id grow) |> (keep_if small))
xs |> (small_only 20)                                  # [3, 3, 3]：small 在 keep_if 里读 small_only 的 n
```

**报错**

- `t2 takes g:num->num->num; mk is num->(num->num)`：`(def (mk n:num) (add n))`、`(def (t2 g:num->num->num) (g 5 6))` 之后的 `(t2 mk)`；一个参数、给出函数的函数不是两个参数的函数。
- `f holds num->num->num; (if 1 add add) gives a->b: write f:num->(num->num)`：`f:num->num->num = (if 1 add add)`。
- `tk takes g:num->num; on the num it is given, (mk inc) gives num->num, not a num`：`(def (mk n:num) (add n))`、`(def (tk g:num->num) (g 1))` 之后的 `(tk (mk inc))`。`inc` 缺参数，所以 `(mk inc)` 是 `g` 的函数体，要给出 `num`；`h:num->num = (mk inc)` 报 `h holds num->num; on the num ...`。
- `f is a function variable, so it cannot hold the value 3 gives`；`t is a value variable, so it cannot hold a function value`：同一个名字只存一种。
- `f binds k to a function value that assigns c, a variable of the run where k is bound: ...`：`(def (f g:[num]) g |> c = g |> k:[num]->[num] = (c = (grow c) |> grow) |> k |> c)`。
- `union takes p:[num]->[a]... here, for p:[a]->[b]...; f is num->num`：`f:num->num = sq` 之后的 `xs |> (union f)`；报错写出两边的类型。
- `f holds num->num; (union grow) gives [num], not a num`：`xs |> f:num->num = (union grow)`。右边是 `num->num` 的函数体，读这个函数被给的 `num`（[第 2.2 节](#three-cases)），给出的是列表。
- `... has no show: function values have no impls`：打印函数值。

</details>

<a id="examples"></a>
## 9. 例子

每段是一个独立的例子：

```tenon
(def (twice g) g |> grow |> grow)
(def @inline (lb) sq |> (add 1))
xs |> lb |> twice                       # [10, 26, 10, 26, 10, 26, 10, 26]：即 xs |> sq |> (add 1) |> twice
```

```tenon
cap = 1
(def (scaled g:[num]) g |> (add cap))
(def (try_without p g) g |> (union p (cap = 0 |> p)))
xs |> (try_without scaled)             # [4, 6, 3, 5]：即 (union scaled (cap = 0 |> scaled))，在 try_without 的运行里
```

```tenon
(def (hold r:[num] p g) g |> p |> (union id r))   # (hold r:[num] p:a->[num] g:a) [num]
xs |> t = (union id) |> (hold t grow)             # [3, 5, 3, 5, 3, 5]
```

```tenon
(def (f p:[num]->[num] g) g |> t = (union id) |> p |> t)
xs |> t = (union id) |> (f (t |> grow))   # [3, 5]：参数里的 t 读调用处的 t，f 最后的 t 读 f 自己的 t（警告：f: t does not read the previous step's output, which is dropped）
```

```tenon
(def (if_small k p g) g |> (if (head <= k) p id))
(def (f n g) g |> (if_small (n * 2) (grow |> (filter (id <= n)))))
xs |> (f head)                          # [3, 3]：n 是调用时上一步输出的第一个元素 3；filter 在 if_small 里运行，读 f 的 n
```

```tenon
cap = 0
(def @inline (lim n p:[num]->[num]) cap = n |> p)
xs |> (lim (head - 1) grow) |> (print cap)    # 写出 2，给出 [3, 5, 3, 5]：cap 的赋值作用到序列末尾，print 也读到
```

```tenon
(def (tagged n p:[num]->[num] g) g |> (assert 1 n) |> p)   # (tagged n:text p:[num]->[num] g:[num]) [num]
xs |> (tagged "first" grow)
```

```tenon
(def (f p:[num]->[num] g:[num]) g |> p)          # 最后一个参数 g：(f grow) 在管线里即 (f grow <上一步的列表>)
(def (twice p g) (p (p g)))                     # (twice p:a->a g:a) a
(def (big k g:[num]) (head g) > k)              # (big k:num g:[num]) num
xs |> (f grow) |> t = (union id) |> u = (twice grow t) |> (if (big 2) u id)   # [3, 5, 3, 5, 3, 5, 3, 5, 3, 5, 3, 5, 3, 5, 3, 5]：u，16 个元素
```

```tenon
(def (first_after g:[num]) g |> grow |> (else 0 (index 0)))       # (first_after g:[num]) num：最后一步给出数
(def (h g:[num]) g |> sq |> head > 3)
(def @inline (k p:[num]->[num] g:[num]) g |> p |> (union id g))
xs |> t = grow |> (if ((head t) < first_after) (k grow t) id) |> (filter (h (sq |> grow)))   # [3, 5]
```

<a id="junction-defs"></a>
## 10. `@junction` 和 `@convert` 的定义

`@junction` 定义一个**接点**，即管线里一步的值怎样交给下一步；`@convert` 定义一个**转换**，即把一个值转成另一种类型。

- 一步的值怎样交给下一步只由这两种定义给出；核心不带接点，std 只有 `std.flow` 的 `apply`，它把值原样交过去（《[求值](evaluation_cn.md#junctions)》 第 3 节）。
- 两者都是 `@inline` 的 `def`（第 4 节），多带一个角色；不再写 `@inline`。`@junction` 恰好两个参数，**第一个是下一步**（函数），**第二个是流过来的值**；`@convert` 恰好一个参数，是要转换的值。都要有函数体。
- 接点不按名字调用；核心在每个接点处用下一步做成的闭包和上一步的值调用它。`5 |> inc` 选中 `apply` 时就是 `(apply inc 5)`：`step` 是 `inc`，`x` 是 5，函数体 `(step x)` 即 `(inc 5)`。
- 由函数体推出的签名定它用在哪里：流过来的值和下一步的类型套得上它时才用；几个都套得上取最具体的（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。
- 函数体里不选接点：`|>` 后面有结果而读前一步的值的一步是错误，同没有接点定义时一样。函数体用写出参数的调用，如 `(step x)`。它不能递归；要循环就调用普通的递归 `def`（下面的 `fold_from`）。
- 一个定义对它所在的整个源文本有效，在它上面和下面都算，只除了它自己的函数体用到的（第 6 节）。
- 它只在自己的模块里起作用。和 `@junction` 或 `@convert` 同写（顺序随意）的 **`@export`** 让它在打开那个模块的模块里也起作用：自己写 `(import M)` 打开的，或者因为每个程序都打开它（《[名字和模块](modules_cn.md#import)》 第 3 节）：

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
<summary>细节</summary>

**例子做什么**

| 定义 | 函数体做什么 | 什么时候用上它 |
|---|---|---|
| `apply` | 把值原样交给下一步，调用一次 | 下一步收得下这个值 |
| `each` | 对列表的每个元素调用下一步，给出的列表接起来 | 流过来的是列表，下一步收一个元素、给出列表 |
| `when` | 有值才调用下一步，结果包成 `X?`；none 时给 none | 流过来的是 `X?`，下一步收 `X` |
| `machine` | 流过来的是状态和一串事件，逐个事件调用下一步得新状态（循环在普通的递归 `def` `fold_from` 里） | 流过来的是 `(状态, [事件])`，下一步收 `(状态, 事件)`、给出状态 |
| `some`（`@convert`） | 把值包成 `X?` | 要 `X?` 的地方给的是 `X` |

- 在接点处怎样选（流过来的值和下一步的类型套进签名，取最具体的，填进去的值合不上时至多一个 `@convert`）：《[求值](evaluation_cn.md#choosing)》 第 3.2、3.3 节。
- Result、状态机、解析器的例子在 `tests/lang/eval-junction-bodies.tn`。

**名字是自己取的**

- 接点和转换的名字（上面的 `apply`、`each`、`when`、`machine`、`some`）和参数名（`step`、`x`、`l`、`o`、`t`）都是写定义的人取的，不是语言的标识。换成别的名字行为不变：`(def @junction (apply next v) (next v))` 和上面的 `apply` 一样。
- 核心只认三样：
  1. 属性 `@junction` 或 `@convert`；
  2. 参数的位置；
  3. 由函数体推出的签名。

**接点怎样被调用**

- 第一个参数是那一处的下一步做成的闭包，即缺参数的调用：`5 |> (add 2)` 里是还缺最后一个参数的 `(add 2)`。第二个是上一步的值，原样交进来。
- 下一步要的类型和交给它的值合不上、接点是带一个 `@convert` 选中的时，转换发生在值填进 `step` 的参数时。下一步 `twice` 要 `[num]` 时，`3 |> twice` 里 `step` 收到 3，经 `@convert one` 成 `[3]` 再调用 `twice`。接点的函数体照样原样交出它的值。

**写法**

- `@junction` 和 `@convert` 不同时写。
- `@export` 只和它们之一同写：模块的别的 `def` 不写它也能导入。
- 一个源文本里一个名字只定义一次；之后的源文本里同一个名字的定义要带同样的属性（第 6 节），替换前面的。可以加上 `@export`，不能去掉它：导入前面那个的模块可能在用它。

**名字不在普通的名字空间里**

- 只在选接点和打印时用，不能按名字调用，函数体里调用自己也不行。
- 不和别的 `def`、标签撞名：`@convert some` 和标签 `some` 并存，`(def (apply n) ...)` 和 `@junction apply` 并存。
- 它们仍属于所在的模块：
  - 别的模块的接点按全名重新定义（模块 `m` 的：`(def @junction (m.apply step x) (step x))`），在原来的定义起作用的地方代替它：它带 `@export` 时是打开 `m` 的模块，这里也要写 `@export`；
  - `m` 自己的接点读入 `m` 时已经选定，不变（《[名字和模块](modules_cn.md#import)》 第 3 节）；
  - 不带模块的同名定义是本模块的新定义，和原来的一起参加重叠的检查。

**签名**

- 头里不写类型变量（程序写不出）。签名由函数体推出并泛化，同不带 `@inline` 的 `def`（第 2、5 节）：函数体照"一次运行的函数体"检查一次，推出的签名是定义的签名。
- 所以这两种 `@inline` 定义也和别的 `@inline` 定义一样有签名。
- 函数体里的调用要实现时，签名带上约束：`(def @convert (self_eq x) x == x)` 是 `@convert (self_eq x:a) num where a: eq`。
- `@junction` 的第一个参数必须推出函数类型。
- 接点处的下一步总是一个参数（缺几个参数就是它们的元组，《[求值](evaluation_cn.md#junction-site)》 第 3.1 节）。所以要填几个值时函数体交给 `step` 一个元组 `(step (st, e))`；`step` 推出两个参数的定义在接点处套不上。
- 打印程序时在注释里写出属性和推出的签名（`# @junction (apply step:a->b x:a) b`，`# @export @junction ...`），定义照写的样子写出。

**函数体里没有数据流动**

- 除了写出参数的调用（`(step x)`、`(list.map step l)`），函数体用 `(a, b) = t`、右边写出的赋值、写出被拆值的 `case`。
- `(step x)` 是写出参数的调用，不是接点。
- `x |> step` 是错误：`step` 读 `x`，而没有接点交给它。
- 写在取一个参数的函数的地方的 `(add 1)` 也是，它读给那个函数的值：给这个函数起名字，`(def (add1 n:num) n + 1)`。

**不能递归**：同 `@inline`，它的名字也不能调用。

**运行**：每个接点处调用函数体，`step` 是那一处的闭包（《[求值](evaluation_cn.md#junction-run)》 第 3.6 节）。

**重叠**

- 读完整个程序后，对程序的每个模块，在它里面起作用的同一种角色的定义两两比较，按它们匹配的类型：
  - `@junction` 是（流过来的值，下一步）的类型；
  - `@convert` 是（转换前，转换后）的类型。
- 一个定义**比另一个具体**，是它的类型是另一个的特例（单向匹配：另一个的类型变量换掉就得到它的）。
- 远近不同的两个不比较：本模块自己的先于它用 `(import M)` 打开的模块的，后者又先于每个程序都打开的模块的（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。所以程序可以写自己的 `@junction apply`，同时导入的模块和 `std.flow` 也有一个。
- 同样近的两个定义的类型能合一时，合一的结果（两者的交）要被盖住：其中一个比另一个具体（`each` 的下一步给列表，比 `map` 的 `step:a->b` 具体），或者有第三个定义的类型正好是这个交。否则报错。
- 类型一样（只差类型变量的名字）、又同样近的两个定义报错：程序自己写的两个，或导入的两个模块导出的同样的两个。别的模块里不带 `@export` 的不比较。
- 后面的定义替换同名的前一个，只比较最后的那个。
- 这个检查只看定义之间。步的签名是多态的、在接点处才分不出的（`apply` 和 `map` 不重叠，`id` 却两个都匹配），在接点处报（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。

**报错**

- `def @junction: a @junction def is @inline already; write @junction alone, without @inline`
- `a def is @junction or @convert, not both`
- `def @export: only a @junction or a @convert def is exported; an importer calls any other def by its name, so leave out @export`
- `a @junction def takes two parameters, the step, a function, and then the value that flows to it: (NAME step x)`；`a @convert def takes one parameter, the value it converts: (NAME x)`
- `def @convert (f l): a value goes to a place of its own outermost type only as it is, so no @convert makes [num] [text]: write a def and call it`（《[求值](evaluation_cn.md#convert)》 第 3.3 节）
- `a @junction def has a body, the value it gives`
- `j is already defined as a function @junction; a later definition replaces it only with the same attributes`
- `def @junction (m.j step x): m.j is already defined with @export, and modules that import it may use it; a later definition replaces it only with @export too`
- `unknown name apply`：按名字调用接点 `(apply inc 4)`，或在函数体里调用自己。
- `its first parameter n is the step, a function; here a`
- `id * 2 takes num, but a step in the body of a @junction or a @convert is not handed the value before it: write it as an argument`：`(step x) |> id * 2`。
- `@junction left and right both take a step (num, text)->a on (num, text), and neither is more specific: define a @junction for that`（`@convert` 写 `both convert num to (num, num)`）：交没被盖住。
- `@junction apply and call both take a step a->b on a; keep one`，导入的两个模块 `m` 和 `n` 的是 `@junction m.apply and n.apply both take a step a->b on a; keep one, or write (import @qualified m) or (import @qualified n) in program`：类型一样。

</details>
