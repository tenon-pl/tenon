# 求值

另见：《[值、类型和管线](pipeline_cn.md)》；《[函数定义](functions_cn.md)》；《[检查与警告](errors_cn.md)》。

**关于例子**

- 一步的值交给下一步只经在它的模块里起作用的 `@junction`、`@convert` 定义（第 3 节）。
- 第 0–8 节的例子都在第 3.2 节的那组接点定义（`tests/lang/imports/flow.tn` 是同样一组）和下面几行之后运行；第 9 节再加它自己的一组定义。
- 例子在 `tests/lang/evaluation.tn`、`eval-partial.tn`、`eval-sequence-examples.tn` 里运行，列表照打印写成 `[1, 2]`。

```tenon setup
(def @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))
(def @junction (each step l) (list.flat_map step l))
(def @junction (keep_some step l) (list.filter_map step l))
(def @convert (some x) (opt.some x))
(def @convert (one x) (list.one x))
(def (inc n:num) n + 1)
(def (add k n:num) n + k)
(def (dup n:num) [n, n])
(def (times n:num p:num->num x:num) (p x) * n)
xs = [1, 2]
```

<a id="model"></a>
## 0. 求值的模型

函数只有参数；管线只管两件事：一步的输出，和它怎样填入下一步缺的参数：经接点，下一步没有结果时同直接写在那里一样。

1. 执行一步就是对它求值。
2. 已经是值的东西求值得到它自己，不做事：常量、绑定了的变量和函数值。
3. 函数类型的参数拿到的是函数值：一个函数的函数体或常量，每次被调用时才求值；或所写的东西给出的函数，和任何实参一样求值一次（《[函数定义](functions_cn.md#three-cases)》 第 2.2 节）。
4. 一个调用在它的参数都有了值时求值：写出的参数，以及由上一步的输出填入的缺的参数（第 3 节）。副作用（`print`）只在这时发生。
5. 函数的名字（`def`、内置函数、函数变量、函数参数）不论带不带括号都是调用。
   - 括号只为写出参数：`f` 和 `(f)` 是同一个调用，`(f x)` 是写出了 `x` 的调用。
   - 调用的值：缺的参数由上一步的输出经接点填入（第 3 节），没有接点交得过去是错误（第 2 节）；没有结果的调用收它同直接写在那里一样（第 2 节）；前面没有步骤给值时，调用是缺的参数的函数值（第 8 节）。

<details>
<summary>例子</summary>

```tenon
5 |> inc          # 6
5 |> (inc)        # 6：和 inc 是同一个调用
3 |> (add 1)      # 4：k 写出了，n 由 3 填入
"x" |> (add 1)    # 错误：add takes n:num; here it gets a text: (add k:num n:num) num
```

</details>

<details>
<summary>细节</summary>

**已经是值的东西**（第 2 条）

- 常量：数和字符串的字面量（带后缀的取程序开始时转换好的值）；`inf`、`empty` 这样没有参数的函数，没有要填的参数；
- 绑定了的变量：读它得到它存的值，右边不再求值；
- 函数值：闭包、部分应用都是值，求值是把它传下去，不调用它。

**名字就是调用**（第 5 条）

- 一个也没填时就是这个函数本身，参数都有了值时是它的结果。
- 所以函数值不是另一种写法，是参数没填完的调用的值。
- 顶层的各项和管线的各步一样照这条读。

**纯**

- 纯的表达式只读全局变量和它自己绑定的变量、只用纯的函数（`@pure`，《[标准库](std_cn.md#declarations)》 第 1 节）。
- 它在同样的变量的值上给出同样的值，此外不做任何事。
- 核心每次都照写出的求值，不凭纯省去求值。
- 检查用它核对带 `@pure` 的方法的实现（《[trait 和实现](traits_cn.md)》）。

**求值不出错**

- 一个值交给一个地方，只要类型接得上就有结果。
- 类型和每个接点在运行前定下。这些是检查错误：
  - 要的类型和给的类型接不上，也包括 `X?` 给要 `X` 的地方（第 3.3 节）；
  - 接点分不出（第 3.2 节）；
  - 缺参数的一步不收前一步给出的值（第 2 节）。
- 位置、写法和参数个数没有特例：单独写的函数名（第 4 节）、没写实参的 `TYPE...`（第 8 节）都照填入的规则和类型读。
- 运行时结束一次运行的只有语言之外的失败（《[检查与警告](errors_cn.md)》）：
  - `assert` 不成立；
  - 递归超过运行设定的层数（默认 2000），在进程里运行时；编译成 Rust 的程序不数调用的层数；
  - 库函数自己失败，如宿主的函数读不了给它的文本；
  - 内存用尽，这结束进程：比内存能装的还大的值，如 `n` 很大的 `(list.range 0 n)`、`(text.repeat n s)`，或编译后的代码里没有尽头的递归。

</details>

<a id="missing-args"></a>
## 1. 缺的参数：由上一步的输出填入

调用少写最后几个参数时，上一步的输出经接点填入它们（第 3 节）。

- 有 `apply`（`(def @junction (apply step x) (step x))`）时，`a |> (f x)` 即 `(f x a)`，`a |> f` 即 `(f a)`。
- 缺 `k` 个参数的调用要**一个**值。`k ≥ 2` 时是这些参数的元组，各位置依次填入（第 3.1 节）：`(3, 4) |> add` 即 `(add 3 4)`。
- 没有接点交得过去上一步的输出时，是这个调用的错误（第 2 节）。没有上一步的输出时（程序或函数体的开头），调用是缺的参数的函数值（第 8 节）。
- 写出了最后一个参数的调用不取上一步的输出。写出的参数原样交给它的参数，不经接点：`(inc xs)` 报错，不是对每个元素调用。
- 一步里每个没写最后一个参数的调用，不管嵌在哪一层，各自由上一步的输出填入；别的参数里的调用读的是这一步收到的同一个值。

```tenon
(print (add 1 2))      # 写出 3
2 |> (add 1)            # 3
(3, 4) |> add           # 7
3 |> add                # 错误：add takes (k:num, n:num); here it gets a num: ...
```

<details>
<summary>例子</summary>

```tenon
5 |> (add inc)      # 11：add 缺 n，由 5 填入；k 位置上的 inc 也读 5，所以 k 是 6
xs |> (add inc)     # [3, 5]：map 把每个元素交给整个这一步：(add (inc 1) 1)、(add (inc 2) 2)
5 |> (add 1 inc)    # 7：n 写出了，add 不取值；inc 缺参数，读 5
5 |> (add 1 2)      # 3：全写出了；5 被丢掉，有警告（第 2 节）
```

</details>

<details>
<summary>细节</summary>

```tenon
t = 3
(inc t) |> show    # "4"，同 t |> inc |> show
```

**写出的最后一个参数**

- 它和别的值参数一样是一项，任何给出它的类型的写法都可以（《[函数定义](functions_cn.md#value-params)》 第 2.1 节）：一个变量、参数、数、字符串、元组、表达式或括号里的一步（`(list.one 3)`、`(double 3)`、`(id 1)`）。
- 它不经接点：值原样交给参数。类型合不上时至多经一个 `@convert`（第 3.3 节）。
- 所以列表 `xs` 写给 `n:num` 不逐个调用：`(inc xs)` 报错（见下）。

**每个没写最后一个参数的调用都是接点处**

- 一步里不管有几个调用、嵌在哪一层，凡是没写最后一个参数的（函数类型的位置上的除外，第 0 节），每个都是一个接点处，各自经接点由上一步的输出填入。
- 写出的最后一个参数从不是别的参数读的值。`a |> (f (g y) z)` 里 `f` 的最后一个参数是 `z`，不由 `a` 填；`g` 的没写，由 `a` 填。
- `(f x g)` 和 `g |> (f x)` 可以不同：后者里 `x` 读 `g`。
- 对所有类型、内置函数和 `def` 都一样：

```tenon
r = [1, 2, 3]
5 |> (list.index (id - 4) r)    # 2：id 读 5
```

**读值的调用读什么**

- 读值的调用读的都是接点交给这一步的那个值（`step` 收到的值）。
  - 最后一个参数由上一步的输出填入、又经接点逐个调用时（`map`），别的参数里的调用读的是每个元素：`(def (g3 n:num m:num) m * 10 + n)` 之后，`r |> (g3 inc)` 给出 `[12, 23, 34]`。
  - 填进去的参数经 `@convert` 时读转换前的值。
  - 类型合不上时各自再经至多一个 `@convert`（第 3.3 节）。
- 缺几个参数的调用读它们的元组，函数值的调用（`k:num->[num]->num` 之后的 `3 |> (k hd)`）也一样。表达式见第 3.4 节。
- 函数类型的位置上没写最后一个参数的调用是函数值（第 0 节第 3 条），它读的是那个函数被给的值：`(filter (id > 1) r)` 里的 `id` 读每个元素，给出 `[2, 3]`。
- 一步里没有没写最后一个参数的调用时，它给出自己的值（`1 |> 2` 给出 2，第 2 节）。

**一起填，不填一部分**

- 上一步的输出填入全部缺的参数，或者一个也不填；不能一起接上时是错误：

```tenon
"a" |> (times 3)     # 错误：times takes (p:num->num, x:num); here it gets a text: ...
```

**报错**

- `inc takes n:num; xs is [num], not a num`：`(inc xs)`，列表写给 `n:num`。

</details>

<a id="passing"></a>
## 2. 步骤和值的传递

管线 `a |> b |> c` 的每一步依次求值，步骤之间传的是一个**值**，任何类型都可以。

- 这个值可以是数、文本、列表、外部值、none、元组或函数值（第 8 节）。管线给出它最后一步给出的值，函数体里也一样。
- **给出值的一步**把它的值传给下一步，不管它读没读上一步的输出：

  ```tenon
  "x" |> 1 |> (add 1) |> (add 1)       # 3
  ```

- **没有值的步骤**（`print`、`assert`、赋值、调用没有结果的函数、顶层的 `(import ...)`）照常执行，由核心把收到的值原样传给下一步，不经接点：

  ```tenon
  2 |> (print "a") |> k = 5 |> (assert (k > 0) "positive") |> (add k)   # 写出 a，给出 7
  ```

- **没有结果的调用缺的参数，由收到的值填入，同直接写在那里一样**：`p` 没有结果时，`v |> (p a)` 就是 `(p a v)`。值原样填入，类型合不上时至多经一个 `@convert`（第 3.3 节），从不经 `@junction`；所以没有接点的程序也能用，列表整个填入。要对每个元素运行，写 `xs |> (list.map (id |> p))`。传下去的是收到的值，不是转换后的。

- **读上一步的输出**：一步里某处有一个没写最后一个参数的调用时读它，如 `(print "n" inc)` 里的 `inc`。不读它的一步写在 `|>` 后面时，它自己的值往下传，前一步的值被丢掉：`1 |> 2` 给出 2。丢掉的值没人读过时检查警告。
- **括号不特殊**：括号里的管线是一步，给出它最后一步给出或传下的值，写在哪里都一样。
- **没有接点交得过去时**，是下一步的错误，不管它后面是什么：`"x" |> (add 1)`、`"x" |> (add 1) |> 2`。

<details>
<summary>例子</summary>

```tenon
5 |> (print "got" id) |> inc    # 写出 got 5，给出 6：print 把 5 传下
5 |> x = inc |> (add x)         # 11：x = inc 读 5，绑定 6；赋值把 5 传下
5 |> 7 |> inc                   # 8，有警告：7 does not read the previous step's output, which is dropped
```

</details>

<details>
<summary>细节</summary>

**什么时候定**

- 一步给不给出值、读不读上一步的输出，在运行前定下，由被调函数的签名和接点定。
  - 调用的是同一组的函数（互相调用，签名和函数体一起推出）时由整组的检查定（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。
- 一个调用在哪里都一样读，不看被调函数返回什么。它给出数、文本、列表还是元组，由检查看接不接得上下一步或所在的位置（《[函数定义](functions_cn.md#result-type)》 第 5 节）。
- 函数体里：`(def (incs g:[num]) g |> inc)` 经 `map` 对每个元素运行 `inc`，给出 `[num]`。

**给出值的一步**

```tenon
3 |> show |> (id == "3")            # 1：show 给出文本 3
```

**没有值的步骤**

- 赋值也包括 `(a, b) = ...`（《[值、类型和管线](pipeline_cn.md#pipeline)》 第 6 节）；没有结果的函数见《[函数定义](functions_cn.md#def)》 第 1 节；`(import ...)` 读入的模块的语句自成一条序列（第 6 节）。
- 它们自己缺的参数由收到的值填入，同直接写在那里一样：`(def (say n:num) (print n))` 之后 `3 |> say` 写 3，传下 3。`(def @convert (one x) (list.one x))` 和 `(def (all l:[num]) (print l))` 之后，`3 |> all` 就是 `(all 3)`：写 `[3]`，传下 3。几个由一个元组填，同别的函数（第 3.1 节），传下去的就是这个元组：`(1 == 1, "a") |> assert` 即 `(assert (1 == 1) "a")`，给出 `(1, a)`。
- 这只是管线的规则，函数并不因此多一个参数。

**括号**

- 以值开头的括号管线不读外面上一步的输出：

  ```tenon
  1 |> (2 |> (print "a")) |> show          # 写出 a，给出 "2"
  ```

  ```tenon
  (def (sum t:(num, num)) (a, b) = t |> a + b)
  "x" |> ((1, 2) |> (print "a")) |> sum    # 写出 a，给出 3
  ```

**管线可以从任何值开始**：变量、数、字符串、元组、写全了的调用；括号里的管线也是。

```tenon
"ab" |> (id < "b")    # 1
```

```tenon
x = (1 |> (add 1))
(print x ((1) |> (add 1)) (1 |> (add 1)))   # 写出 2 2 2
(1 |> (add 1)) |> (add 1)                   # 3
```

```tenon
(def (sum t:(num, num)) (a, b) = t |> a + b)
(print ((1, 2) |> sum))           # 写出 3
t = 7
t |> show                         # "7"
```

**读上一步的输出**

- 没写最后一个参数的调用可以在最外层，或嵌在参数里、括号里的步骤里；函数类型的位置上的不算（第 0 节）。
- 不读的一步：变量 `t`、写全的调用如 `(inc 4)`、数、文本、元组、不读它的表达式、以值开头的括号管线。
- 丢掉对所有的值都一样：`1 |> 2` 给出 2，`"a" |> (inc 4)` 给出 5，`(1, 2) |> 3` 给出 3。
- 前一步给出的值没人读过就这样被丢掉时，检查警告（见下）：

  ```tenon
  (def (f g) g |> inc |> (inc 4))   # 警告：f: (inc 4) does not read the previous step's output, which is dropped
  3 |> f      # 5
  ```

- 管线开头、读了这个值的赋值（`R = id`）或 `print` 之后（`g |> (print inc) |> (inc 4)`）不警告。
- 程序顶层的语句是一条序列（第 6 节），同样检查：`(inc 1)` 下一行的 `(inc 2)` 警告。

**没有接点交得过去时**

- 报错写出那个调用和它拿到的值：`"x" |> (add 1)`（见下；《[检查与警告](errors_cn.md#types)》 第 1.4 节）。每种步骤（调用、函数变量或函数参数、表达式、没写最后一项的 `case`）都一样，写在哪里也都一样：顶层、函数体、实参、写在取函数的地方的东西里。
- 要在给出值的一步之后给出函数，写在取函数的地方：`(def (tk g:num->num) (g 1))` 之后，`5 |> (tk inc)` 给出 2（《[函数定义](functions_cn.md#three-cases)》 第 2.2 节）。
- 写出的参数接不上时报类型错误，写出两边（第 1 节）。

**警告和报错**

- 警告 `... does not read the previous step's output, which is dropped`，如 `(inc 2) does not read the previous step's output, which is dropped`。
- `add takes n:num; here it gets a text: (add k:num n:num) num`：`"x" |> (add 1)`。
- `inc takes n:num; the value before it, a num, fits, but no @junction here hands it on: define or import one, as in (def @junction (apply step x) (step x)); @junction flow.apply would fit, but std.flow is imported only with @qualified: write (import std.flow)`：写了 `(import @qualified std.flow)`、又没有接点定义时的 `5 |> inc`。

</details>

<a id="junctions"></a>
## 3. 接点的规则：@junction 和 @convert 怎样选

一步的值怎样交给有结果的下一步，核心不带任何做法，只由 `@junction` 和 `@convert` 定义给出（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。

三条原则：

1. **核心不带接点**：每个接点都是某个模块的定义。std 有一个，即每个程序都打开的 `std.flow` 的 `apply`：它把值原样交给下一步，所以在任何程序里 `5 |> inc` 都是 `(inc 5)`。还要别的，如逐个交列表的元素，或要转换，由库或程序自己写。本文的例子用第 3.2 节的那一组。
2. **每个接点在检查时唯一定下**：用哪个定义、经不经转换都在运行前定；分不出（几个一样具体、取决于还没定的类型）就是检查错误，运行时从不选。
3. **没有接点定义时，没有值交给有结果的一步**。写了 `(import @qualified std.flow)`（不打开 `std.flow`，《[名字和模块](modules_cn.md#import)》 第 3 节）、又没有自己的接点的文件就是这样：
   - 每一步单独求值，管线的值是最后一步的值；
   - 不读值的一步（`5 |> (inc 1)`）丢掉前一步的值，有警告（第 2 节）；
   - 给出值的一步之后，有结果而缺参数的一步是错误，同没有接点接得上时一样：`5 |> inc` 报 `... but no @junction here hands it on: ...`；
   - 没有结果的一步不用接点，有没有接点定义都一样：`5 |> print`、`5 |> (print "a") |> print`（第 2 节）。

一个定义在自己的模块里起作用，带 `@export` 时在打开那个模块的模块里也起作用（《[名字和模块](modules_cn.md#import)》 第 3 节）。所以一组接点可以放在一个文件里，由别的文件导入。

程序自己的接点还能让管线跳过第一次失败之后的步骤：《[标准库](std_cn.md#stop-at-err)》 第 11 节。

<a id="junction-site"></a>
### 3.1 接点处

**接点处**是上一步的输出交给一个有结果的调用的地方：

- 一步里没写最后一个参数的调用（最外层的，或嵌在参数里、括号里的步骤里的；函数类型的位置上的除外），每个调用各是一个接点处；
- 一步是读值的表达式时，整个表达式（第 3.4 节）。
- 在接点处缺的参数合成**一个**参数：缺一个时就是它，缺几个时是它们的元组。所以一步总是只收一个值：`(3, 4) |> add` 填入 `k` 和 `n`。

<details>
<summary>细节</summary>

- 没写被拆值的 `case` 也是接点处，它的分支给出值时。

**不是接点**

- 赋值、`print`、`assert` 和没有结果的调用收值、传下值都不经接点（第 2 节），是核心按序列做的。它们的实参里有结果的调用各是一个接点处：`xs |> (print inc)` 里的 `inc`。
- `@inline` 调用收上一步输出的方式和别的 `def` 的调用一样；函数体里的接点在定义处选一次（《[函数定义](functions_cn.md#inline)》 第 4 节）。
- 函数类型的位置上单写的函数名是函数值，不是接点处（第 4 节）。

**一步只收一个值**

- 在一个接点处，设流过来的值的类型是 `G`，调用缺最后 `k` 个参数 `P1 … Pk`，结果是 `R`。
- 缺的参数合成**一个**参数 `P`：`k = 1` 时是 `P1`，`k ≥ 2` 时是元组 `(P1, …, Pk)`。
- 这一步就是 `P->R` 的函数 `step`（调用和它写出的参数）。
- 所以"填几个参数"就是"类型接不接得上"：流是 `(s, e)` 而下一步缺 `s`、`e` 两个参数时 `apply` 就接上。
- 缺一个元组参数和缺两个参数要的是同一个元组类型，同一个元组都接得上，得到的值一样。

</details>

<a id="choosing"></a>
### 3.2 选哪个接点：先取最具体的，再取最近的

接点处用匹配它的最具体的 `@junction` 定义，先试不经转换的定义。

- 一个 `@junction` 定义 `(j step x)` 推出的签名是 `(j step:S->T x:F) U`（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。流过来的值套得进 `x:F`、这一步 `P->R` 套得进 `step:S->T` 时，它在接点处**匹配**。
- 选法：
  1. **先不转换**：先只看 `step` 收的类型和 `P` 直接合得上的定义。
  2. 一个都没有时，再看经一个 `@convert`（第 3.3 节）把 `step` 收的值转成 `P` 才合得上的定义。
  3. 每一层里取**最具体**的：有别的定义的 `(F, S->T)` 是它的特例的，都去掉。剩下的里取**最近**的：本模块自己的先于它用 `(import M)` 打开的模块的，后者又先于每个程序都打开的模块的。同样近的还剩几个就报错，列出它们（见下）。
  4. 两层都没有：没有东西交过去这个值，是这一步的错误（第 2 节）。
- 一个接点处只用一个定义，不自动串两个。

**本文用的这一组**（`tests/lang/imports/flow.tn` 是同样一组）：

- 值原样交给这一步；
- 列表逐个交给这一步，结果收成列表、接起来或去掉 none；
- 要 `X?` 的地方把值作成 `some`，要 `[X]` 的地方作成只含它的列表。

```tenon
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
```

由此（`inc` 取 `num`，`dup` 取 `num` 给出 `[num]`，`takes_list` 取 `[num]`，`takes_opt` 取 `num?`）：

| 值 | 下一步 | 接点 | 结果 |
|---|---|---|---|
| `5` | `inc` | `apply` | `6` |
| `[1, 2]` | `inc` | `map`（`apply` 的 `a` 是 `[num]`，接不上 `num`） | `[2, 3]` |
| `[1, 2]` | `dup` | `each`（比 `map` 具体） | `[1, 1, 2, 2]` |
| `[1, 2]` | `takes_list` | `apply` | 整个列表 |
| `[1, 2]` | `id`、`(if c p q)` | `apply` 和 `map` 一样具体 | 检查错误：写出类型 |
| `3` | `takes_list` | `apply`，经 `one` | `takes_list [3]` |
| `3`、`[1, 2]` | `takes_opt` | `apply`、`map`，经 `some` | 一个值、一个列表 |
| `[1, 2]` | `big`（给出 `num?`） | `keep_some`（比 `map` 具体） | `[2]`：去掉 none |
| `o`（`(list.index 0 xs)` 给出的 `num?`） | `inc` | 没有（这组定义不给 `X?` 写接点） | 错误：`inc takes n:num; here it gets num?: ...` |

（`big` 是 `(def (big n:num) (list.index 0 (filter (id > 1) (list.one n))))`：大于 1 时是 `some n`。）

<details>
<summary>细节</summary>

**看得见的定义**

- 接点处只看它所在的模块里起作用的定义：那个模块自己的，和它打开的模块的带 `@export` 的：它自己写 `(import M)` 打开的，或者每个程序都打开的（登记的源只打开导入的）。
- 不看别的模块的不带 `@export` 的、只用 `@qualified` 或只由别的模块导入的模块的，也不看导入它的模块的（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- 模块自己的在它的整个文本里有效，写在它们上面的也算，只除了它们自己的函数体用到的（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。

**匹配**

- 匹配是 `G` 套得进 `F`、`P->R` 套得进 `S->T`。
- 套是**单向**的：接点处的类型当成固定的，只给定义的类型变量找值。所以声明的结果是 `b` 的定义能接 `R = [num]`，`[b]` 的接不上 `R = c`。
- `P` 里不出现在 `G` 里的类型变量（多态的步，如 `id` 的 `a`）由匹配定下，别的固定。

**第 2 层的转换**

- `3` 给要 `num?` 的步：`apply` 填的 `3` 经 `some` 成为 `some 3`。
- `[1, 2]` 给要 `num?` 的步：`map` 填的每个元素各经 `some`。
- 转换在接点之后，作用在填进去的每个值上，不转换流过来的值。
- `each` 之类的函数体里可以显式调用别的函数。

**这组定义里的 `X?`**

- `X?` 在这组定义里没有接点。要它带的值时写出 `case`（`o |> (case some inc none 0)`）或 `(else D X)`（第 3.3 节）。
- 要 `X?` 的接点的程序可以写 `(def @junction (when step o) (case (some v) (opt.some (step v)) none none o))` 和 `(def @junction (bind step o) (case (some v) (step v) none none o))`（`tests/lang/eval-junction-bodies.tn`）。

```tenon
(def (big n:num) (list.index 0 (filter (id > 1) [n])))
1 |> (union id [1] [2]) |> inc                                # [2, 2, 3]
1 |> (union id [1] [2]) |> inc |> distinct                     # [2, 3]
0 |> (union id [2]) |> big                                    # [2]：0 没有结果（none）
1 |> (union id [2]) |> dup                                    # [1, 1, 2, 2]：dup 给出列表，接起来
3 |> inc                                                     # 4
3 |> (union id [1]) |> inc                                    # [4, 2]
```

- 没有隐式的"取第一个元素"：要第一个元素写 `(list.index 0 r)`，它给出 `X?`。

**报错**

- `id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`：没有唯一最具体的定义。

</details>

<a id="convert"></a>
### 3.3 `@convert`：至多一个转换，`X?` 不转换

值放进类型已知的位置时，类型合不上就可以经**至多一个** `@convert`。

- 这些位置：
  - 接点填进去的值；
  - 写出的参数，最后一个参数也是；
  - 运算符的操作数；
  - 给有类型的变量赋值：全局变量，在那里写了类型的或前面绑定过的局部变量（《[变量与作用域](variables_cn.md#locals)》 第 5 节）；
  - 在要元组类型的地方写出的元组，每个位置（《[元组](tuples_cn.md#syntax)》 第 1 节）；
  - 函数类型的位置上一步给出的值，元组的位置也是（单独写的函数名原样给，不算，第 4 节）；
  - 重新定义一个 `def` 时函数体的结果，它沿用前一个定义的签名（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。别的 `def` 给出的就是函数体给出的，互相调用的 `def` 取它的结果时也一样：在取它的地方转换。
- 只在类型合不上时才找转换，这是"要不要转换"的条件，不是先后。
- **声明处是类型变量的位置照原样收值**，不管这次调用里那个变量是什么类型：`(def (s2 x y) (x == y))` 的 `x` 和 `y` 是 `x:a`、`y:a`，收到的值类型相同；给参数 `p:a->b` 的函数给出的也一样。所以哪个参数先检查不要紧：`(s2 1 (some 1))` 和 `(s2 (some 1) 1)` 都是错。
- **最外层的类型构造相同的两个类型之间没有转换**，不管里面是什么：`num?` 不变成 `num??`，`[num]` 不变成 `[num?]`，一个元组也不变成位置个数相同的另一个。要就写出来：`(opt.some o)`、`(list.map opt.some l)`。在两个这样的类型之间定义 `@convert` 是错。
- 转换不串：`num` 到 `[num?]` 不经两个。
- `X?` 给要 `X` 的地方没有转换，是检查错误。要的是一个 `num` 时由 `(else D X)`（模块 `std.opt`，照 `(else d:a x:a?) a` 用，《[表达式](expressions_cn.md#numeric-functions)》 第 3 节）给出：`((else 0 o) < 3)`。

<details>
<summary>例子</summary>

```tenon
(def (takes_list l:[num]) l)
3 |> takes_list     # [3]：apply 交出 3，one 把它作成 [3]
(takes_list 3)      # [3]：写出的参数一样转换
```

</details>

<details>
<summary>细节</summary>

- 从 `G` 到 `P` 的转换按同样的单向匹配找（第 3.2 节），取最具体的。
- 流过来的值本身不转换：管线开头要别的类型时写出转换（`(start 0 empty) |> ...`）。

**`X?` 给要 `X` 的地方**

- 类型定义带 `@default F`（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）时，报错提示写出 `F`。作参数（写出的最后一个参数也是）、操作数、有类型的变量的右边时都这样。
- `X?` 的类型定义写 `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`，所以提示 `else`。

**报错**

- `@convert A and B each turn G into P: keep one`：几个转换一样具体。
- `s2 takes y:num? here, for y:a; 1 gives num: write a value of type num?`：`(s2 (some 1) 1)`，声明处是类型变量的位置，这次调用的别处让它是 `num?`。
- `inc takes n:num; o is num?, not a num: write (else D o)`，操作数是 `o + 1 has operands of two types: num? and num: write (else D o)`：`X?` 给要 `X` 的地方。
- `def (f n): the body gives [num], where its definition before gives num`：重新定义的函数体的结果原样或经一个 `@convert` 都合不上前一个定义的结果类型。

</details>

<a id="reading-expressions"></a>
### 3.4 读值的表达式

管线里一步是表达式（`id * 2`、`inc <= k`）而不是缺参数的调用时，整个表达式是一个参数的 `step`。

- 表达式里没写最后一个参数、不在函数类型位置上的调用（`id`、`inc`）读这一步的参数，各自不作接点处。
- 这一步的参数就是接点交给它的值；每个读值的调用照第 3.3 节各自填入，合不上才转换。
- 没有读值的调用时（`n + 1`）这一步不读上一步的输出，单独求值。

```tenon
(def (hd l:[num]) (else 0 (list.index 0 l)))
l = [5, 7]                                     # [5, 7]
3 |> (hd + 1)         # 4：apply 交给它 3，hd 经 one 读 [3]
l |> (hd + 1)         # 6：apply 交给它整个列表
(def (double n:num) n * 2)
3 |> (double + 1)          # 7：表达式是 num->num 的 step，apply 填 3
l |> (double + 1)          # [11, 15]：map
```

<details>
<summary>细节</summary>

- 括号里的运算符表达式也属于它：`(hd + 1) * 2` 里的 `hd` 读同一个值。
- 接点的选法同一个调用（第 3.2 节），只有一处不同：`step` 收到一个值，每个读值的调用都取它。这个值原样给得了每个读值的调用时，这个定义不用转换；给每一个都能原样或各经一个 `@convert` 时，它要转换。
- 缺几个参数的调用要的是那几个参数的元组（第 3.1 节），所以几个读值的调用可以缺的个数不同，各自经转换。

- 没有接点交得出一个给得了所有读值的调用的值时，是这一步的错误（见下）。
- 流过来的值的类型还没定时等它（第 3.5 节）。

**报错**

- `id + 1 takes num; here it gets a text`：`"a" |> id + 1`，各个调用要的是同一个类型。
- `in pair + inc: pair takes (num, num), inc takes num; here it gets (num, num), which no @junction makes a value that goes to all of them`：`(3, 4) |> (pair) + (inc)`，`pair` 缺两个数。
- `g goes where inc takes num and where takes_opt takes num?: write g:TYPE`：`(def (w g) g |> (inc + takes_opt))`，没有东西说出值的类型。

</details>

<a id="pending-types"></a>
### 3.5 等还没定的类型

一个选择取决于还没定的类型时（用哪个接点、用哪个转换、实参是不是当函数读、几个类型都有的字段属于哪个、名字是几个函数里的哪个），它等同一项里、或同一组互相调用的 `def` 里的别的用法定下这个类型。

- 每个选择都在运行前定下，和写的先后无关，运行时不按值查类型。
- 什么都定不下的是错误，要写出类型。类型都知道以后不再是唯一的选择，也是错误。

<details>
<summary>细节</summary>

**怎样定**

- 不管还不知道的类型最后是什么，只要只剩一个选择，就定下它。
- 只剩下等着的选择时，没有东西说出类型的值取它去的地方的类型，照原样：`(def (f n) (inc n))` 是 `(f n:num) num`，`(def (f g) (list.one g) |> inc)` 是 `(f g:num) [num]`。然后，没有东西说出类型的地方取给它的值的类型。
- 类型未知的值可以是那个地方要的任何类型，所以空列表能去要任何列表的地方：有 `(def (len l:[num]) 1)` 时，`(len empty)` 和 `empty |> len` 都是 1，`(def (first_of l) l |> (index 0) |> (else 0))` 是 `(first_of l:[num]) num`。
- 一个值去两个这样的地方时，两处要是同一个类型，否则是错误（见下）。
- **单独写在要函数的地方的名字**（没写类型的参数或变量，写在要一个参数的函数的地方）是那个函数，或者是值，这时是总给出它的函数（第 5 节）。它要等上面那些值都取了它们去的地方的类型之后，才取这个地方的类型。所以它还去一个要的不是函数的类型的地方时（最外层是类型定义、数、文本、列表、元组或外部类型），它就是那个类型，在要函数的地方是总给出它的函数，和写了 `x:_` 一样（《[函数定义](functions_cn.md#untyped-params)》 第 2.3 节）。下面 `case` 拆开 `t`，里层的 `if` 把它传下去：

  ```tenon
  (type (tree a) <leaf | node: ((tree a), a, (tree a))>)
  (def (insert x t)
    (case leaf (node (leaf, x, leaf))
          (node (l, v, r)) (if (x < v) (node ((insert x l), v, r)) (if (v < x) (node (l, v, (insert x r))) t) t) t))   # (insert x:a t:(tree a)) (tree a) where a: ord
  ```

  - 那个地方的类型是类型变量时，函数也能去那里，名字取函数的类型：`(def (pair_up f n) fs = (list.one f) |> (if (n > 0) f (id * 2) n))` 里 `f` 去 `list.one` 的 `x:a`，它是 `num->num`。
  - 那个类型变量要 trait 时，函数不去那里，因为函数类型没有 impl（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）：名字是那个类型的值，要函数的地方是总给出它的函数。类型变量在这里要 trait，是指运算符或 `extern` 函数用它的 `where` 要，或者之前定义的函数由它自己的调用同样地要；只经由为含这个变量的类型写的 impl 才要的 trait，或者同一组的函数要的 trait，不算。这里 `x` 和 `y` 去 `<` 的 `a: ord`：

    ```tenon
    (def (big x y) (if (x < y) y x 0))   # (big x:a y:a) a where a: ord
    (big 3 5)                            # 5
    ```

  - 只去要函数的地方时，它是函数：`(def (pick c n m) (if c n m 0))` 是 `(pick c:num->num n:num->a m:num->a) a`。
- 几个类型都有的字段，等取它或换它的那个值的类型。别的都说不出时，上面这些做完以后，才由字段里的值的用法定（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）。

**选择对最后的类型成立**

- 选中的 `@junction` 和 `@convert` 是第 3.2、3.3 节的规则对最后的类型给出的唯一一个。最后的类型会给出另一个，或者几个一样具体时，是错误：`(def (f p:[num]->[num] g) g |> id |> p)` 里找出 `g` 是 `[num]`，而 `id` 前面是 `[num]` 时 `apply` 和 `map` 都配得上。这也是“把找到的类型全部一起写出来不改变读法”的规则（《[函数定义](functions_cn.md#untyped-params)》 第 2.3 节）。

**要的是值还是函数**

- 参数没写类型、或者类型写成 `_` 时，交给它的实参里有没写最后一个参数的调用，就有两种读法：当值读，那个调用读前面的值；当函数体读，它读那个函数收到的值。由这个参数的用法定是哪一种。什么都定不下时是错误：`(def (h p) 5 |> (p inc))`，`inc` 可以给出 6，也可以就是 `p` 要的函数。
- 用法说出的类型和写出来的一样，不管它们先后怎么写：`tk2` 取 `g:(num->num)->(num->num)` 时，`(def (h p) (tk2 p) |> (p (p inc)))` 的 `p` 就是这个类型，所以里层的 `(p inc)` 是外层要的函数。
- 等着的实参在它等的类型说出以后才读，所以写在它里面的用法在这以前什么也不说。
- 第一个错误在这样一个外面什么也没说出的实参里时，检查把它的读法可能要看的参数推出的类型一起写上再查一遍。这样没有错误，或者第一个错误换了地方，就报要写出其中一个参数的类型：在实参所在函数的这些参数里（它没有时在组里别的函数的里面），按写的顺序取读法直接等着它的类型的第一个（比如实参调用的参数），没有就取第一个；否则照原样报找到的错误。
- 前面没有值时 `(p inc)` 只有一种读法：`inc` 是函数值 `num->num`，所以 `p` 要的是函数。
- `(def (h p) (p (p inc)))` 里没有说出的是 `p` 给什么，这也是错误。写 `p:(num->num)->num` 时，里层的 `(p inc)` 是 `num`，交给外层的是总给出它的函数；写 `p:(num->num)->(num->num)` 时，里层的 `(p inc)` 本身就是外层要的函数。写出要的那一种。

**报错**

- `union gets [[num]] by @junction apply and @junction each alike: write (union id id X), X the whole [[num]]`：`ll = (list.one (list.one 1))` 之后 `ll |> (union id id)`。
- `g goes where inc takes n:num and where twice takes g:[num]: write g:TYPE`：`(def (twice g:[num]) g |> (list.concat g))` 之后 `(def (a3 g) (inc g) + (else 0 (list.index 0 (twice g))))`。
- 要写的类型里有类型变量时（程序不写类型变量），提示把它们写成 `_`：`t goes where sz takes t:(tree a) and where concat takes x:[(tree a)] here, for x:[a] and ...: write t:TYPE, as in t:(tree _), with _ for a part the check infers`，对 `(def (sz t:(tree _)) ...)` 和 `(def (both t) (sz t) + (else leaf (list.index 0 (list.concat t t)) |> sz))`。
- `def (f p g): with g:[num] written, the type found for it, id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`：上面的 `f`。
- `def (f p l): p gives [num], which only what follows tells: write p:TYPE`：`(def (f p:num->_ l:[num]) l |> p |> rows)`，`rows` 要 `[[num]]`。
- `def (h p): nothing tells whether p takes a value or a function, and inc is read in another way for each: write p:TYPE`：`(def (h p) 5 |> (p inc))`。
- `def (h p): p takes a function, and nothing tells whether (p inc) is that function or what it gives: write p:TYPE`：`(def (h p) (p (p inc)))`。

</details>

<a id="junction-run"></a>
### 3.6 接点的运行

接点或转换的函数体只检查一次，运行时在每个接点处带着这一处的 `step` 调用。

- 运行时调用函数体，`step` 是这一处的闭包（调用和它写出的参数），每个填进去的值先经选中的 `@convert`。
- 函数体里没有数据流动，所以这和在每一处展开函数体一样。
- 核心不认任何接点、转换或 std 函数的名字。

<details>
<summary>细节</summary>

- 接点和转换的函数体每个定义只检查一次（推出并推广的签名，《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。
- 每个接点处用实例化的签名和这一处的约束的实现检查。

**像 monad 的 bind**

- 管线是一串这样的组合，各个接点处的定义可以不同，由类型在运行前定下，不由程序写出。
- 所以 `a |> (b |> c)` 和 `(a |> b) |> c` 不保证一样，各步怎么读按第 2 节。

</details>

<a id="by-types"></a>
### 3.7 在同名的几个函数里选

一个名字是几个模块的函数时，由每处用法的类型在它们中选一个。

- 条件是：局部名字和本模块都没有这个名字，不止一个打开的模块有（《[名字和模块](modules_cn.md#lookup)》 第 4 节）；或者名字带着模块 `M`，它可以指的几个模块都有这个名字，其中没有名字正好是 `M` 的，也没有本模块；而且这些定义全是函数（`def` 或 `extern`），每个参数都写了类型：类型变量（`extern` 的 `a`）或带 `_` 的类型（`l:[_]`）算写了，`x:_` 不算；结果类型可以不写。它们要么都不给值，要么都给值：不一致时，在用到的地方报错并指出不给值的那些，因为一步给不给值在类型之前就要知道。全局变量、标签、类型、trait、trait 的方法、运算符、`@junction` 和 `@convert` 定义都不参加。
- 在写了 `n` 个实参的用法处：
  1. 参数少于 `n` 个的函数不算；`TYPE...` 参数收任意多个。只剩一个时，这处用法就是它，和写了它的全名一样。
  2. 剩下的每个都用目前知道的类型试一遍，就像只写了它：它的参数收写出的实参；它缺参数、这一步前面有值时，这个值像写出的最后一个实参那样填入缺的参数，原样或作为它们的元组；它的结果去用法所去的地方。前面没有值时，缺参数的函数给出这些参数的函数（第 8 节）。
  3. 先算不经 `@convert`、不经 `@junction` 就合适的那些。一个都没有时，再算每个实参至多经一个 `@convert`、前面的值经 `@junction` 交过去就合适的那些（第 3.2、3.3 节）。
  4. 这处用法是第一个非空的那一层里剩下的那一个。只剩一个时立刻定下；不合适的一直排除在外。一个原样就合适、别的要经 `@convert` 或 `@junction` 才合适时，还不知道的类型都改变不了这一点，或者再没有什么说出这些类型，才定为它：`m` 有 `(f l:[num])`、`n` 有 `(f o:[text]?)` 时，`(f ["a"])` 是 `n.f`，和 `l = ["a"]` 时的 `(f l)` 一样，`(f [])` 是 `m.f`。
- 不读值的写出的实参，变量或写全了实参的调用（`t`、`(wrap n)`），按它给出的试：收值的参数收这个值，收函数的参数收给出这个值的函数，不管那个函数收到什么（第 8 节）。所以有 `(def (wrap n:num) n > 0)` 时，`(filter (wrap n))` 合 `list.filter`，`num` 合它的 `c:a->num`，不合 `text` 的 `filter`，在 `def` 里和顶层都一样。读它收到的值的实参，如 `(index 0)`、`(id > 1)`，或单独一个函数名，到它去的地方的类型知道了才试。字面量也按它的类型试，元素的类型由元素说出：`[1]` 是 `[num]`，不合 `[num?]`，和存着它的变量一样。
- 只有肯定不合适的函数才排除，靠逐个排除得出。每个实参、前面的值和结果各自单独看，用目前知道的类型。其中一个没有任何办法去它的位置时，这个函数排除在外；只有一种办法时，就照这种办法，由此知道的类型对其他的也算；还有几种办法时，它什么都不说明，也不排除什么。不试这些办法的组合，所以没有一种组合合适的函数可能留下：再没有类型说出时，它也列在要求写类型的错误里。所以 `m` 有 `(tw x:num y:num)`、`n` 有 `(tw f:num->num x:num)` 时，`(def (f x) (tw x x))` 是错误，和写了 `x:num` 时一样：`num` 的 `x` 也是总给出它的函数。
- 带 `where` 的函数（《[trait 和实现](traits_cn.md#constraints)》 第 3 节），到此为止知道的类型（第 3 步每一级各自的类型）说明它要的某个 impl 不可能有时，就不合适：
  - 已知的构造子造出的类型没有这个 trait 的 impl：函数类型，`ord` 的列表，没有写 impl 的类型定义。所以 `(min [3, 1, 2])` 是 `list.min`：`num.min (x:a y:a) a where a: ord` 的 `x` 会是一个列表。还不知道的部分是什么都一样：`[a]` 一律没有 `ord`。
  - 或者有 impl，但它要的、组成部分的 impl 同样不可能有：`t` 有 `eq` 时 `[t]` 才有。
  - 还不知道的类型，和签名里的类型变量（它可以带上约束），不排除任何一个。
  - 这个源文本写的每个 `impl` 都算，写在用处之前或之后都一样。同一个文本里的 `impl` 对它的类型的参数要什么，读完整个文本才定（《[trait 和实现](traits_cn.md#when)》 第 4 节），所以不用来排除；`@derive` 要什么由类型说明。
  - impl 的其他方面都不算：剩下几个、各自要的 impl 都有时，是下面的错误。
- 类型都知道以后还剩几个，是错误，报错列出它们：不按模块的先后、不按模块、也不按哪个更具体来选。
- 在一项里、或一组互相调用的 `def` 里（第 3.5 节），按其中全部的类型定下。用到这种名字的 `def` 本身不会成为几个之一：组里什么都说不出的，报错要写类型或全名。
- 等着的时候，类型未知的值不取这些函数的参数的类型（第 3.5 节）：只由类型来定。
- 在要函数的地方单独写的名字、缺参数的调用、管线的一步、表达式里读值的调用（第 3.4 节）都这样选。带模块、只指一个模块的名字（`list.length`、`program.x`）指它的函数，从不选。
- 每处用法各自定下，只排除不合适的：从不试几处选择的组合。一处的选择等另一处的选择、又没有类型说出哪个时，是错误。

<details>
<summary>例子</summary>

`text` 不由任何库打开；写了 `(import std.text)` 时，`length` 是 `list.length (l:[a]) num` 或 `text.length (s:text) num`：

```tenon
(import std.text)
names = ["ab", "c"]
(print (length names) (length "xyz"))   # 写出 2 3
names |> length |> print                # 写出 2，给出 2：list.length 原样收 names，所以经 map 的 text.length 不算
(def (f x) (length x) + (list.length x))   # (f x:[a]) num：list.length 说出 x 的类型
```

打开两个模块，一个有 `(min l:[a]) a?`，一个有 `(min x:a y:a) a` 时：

```text
(min 3 5)              # 第二个：第一个只收 1 个实参
xs |> min              # 第一个：列表不是元组 (a, a)
(print (min xs))       # 第一个：前面没有值，第二个是函数，而 print 不收函数
```

std 的 `list.min (l:[a]) a? where a: ord` 和 `num.min (x:a y:a) a where a: ord` 就是这样两个函数，每个程序都打开它们：

```tenon
x = (min [3, 1, 2])              # num.min 要列表有 ord，所以是 list.min：some 1
(def (least l:[_]) (min l))      # (least l:[a]) a? where a: ord
(def (both f) (min f))           # 错误：def (both f): min is ... here, and the types do not tell which: write one of them, or f:TYPE
```

**报错**

- `length is list.length (l:[a]) num or text.length (s:text) num here, and the types do not tell which: write one of them, or x:TYPE`：`(import std.text)` 后的 `(def (f x) (length x))`；`f` 的用法不算。
- `wide fits none of its functions here: m.wide (x:num) [num] takes x:num, and it gets [num]; n.wide (x:text) [text] takes x:text, and it gets [num]`：`(wide [1])`；每个一条原因，至多四个，再写还有几个。
- `min fits none of its functions here: list.min (l:[a]) a? where a: ord needs ord, and t has no ord; num.min (x:a y:a) a where a: ord needs ord, and [t] has no ord`：`x = (min l)`，`l` 是没有 `ord` 的 `(type t <a: num>)` 的列表。写出的是没有 impl 的那个类型，它可以是函数所收的类型的一部分。类型还不知道时就只剩一个、已经选定的，报的是写它全名时的错误：`list.min: t has no ord: write (impl (ord t) ...)`。
- `pair fits none of its functions here: m.pair (x:num y:num) num takes 2 arguments, and it gets 3; n.pair (x:text) text takes 1 argument, and it gets 3`
- `wide fits none of its functions here: m.wide (x:num) [num] lacks x:num, and the value before is sym; ...`：`(sym "a") |> wide`
- `length is list.length and m.length; m.length has a parameter with no written type (n), so the types do not choose between them: write the full name, or the type of n in m`（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- `say is m.say and n.say; m.say gives no value and the others one, so the types do not choose between them: write the full name`：`(say 1)`，`m.say` 打印它的实参（不给值），`n.say` 把实参作为值给出。

</details>

<a id="bare-names"></a>
## 4. 单独写的函数名：函数值还是调用

不带参数写出的函数名照填入的规则读：在函数类型的位置上是函数值，别处是调用，有接点接得上时填入缺的参数。

- 带不带括号一样（`f` 即 `(f)`，第 0 节）。内置函数和 `def` 一样读，也包括没有结果的 `print`、`assert`。

1. 位置要只有一个参数的函数类型时（`filter` 的 `c:a->num`、`union` 的 `p:[a]->[b]`、`f:num->num = ...`），单独写的名字（也包括不写参数的 `(f)`）是它的函数值，原样给那个位置。不经接点，函数类型之间也没有转换。
2. 别的位置：有上一步的输出时，由它经接点填入缺的参数（第 3 节），求值；没有接点交得过去是错误（第 2 节）。没有上一步的输出时是缺的参数的函数值（第 8 节）。

- 得到的结果或函数值照常交给所在的位置，类型接不上时检查报类型错误，同别的值。

```tenon
(def (small n) n <= 1)
xs |> (filter small)    # [1]：规则 1
```

```tenon
(def (h n) n * 2)
3 |> (print inc h (inc + 1) dup)         # 写出 4 6 5 [3, 3]，给出 3：规则 2
1 |> (print "a" id) |> (print (1 + id))   # 写出 a 1，再写出 2，给出 1：规则 2，id 由 1 填入
```

<details>
<summary>例子</summary>

```tenon
(def (small n:num) n <= 1)
(print small)         # 错误：print writes small: num->num has no show: function values have no impls
(filter small xs)     # [1]：filter 的 c 要函数，small 原样给它
5 |> (print small)    # 写出 0，给出 5：print 要的是值，所以 small 由 5 填入
```

</details>

<details>
<summary>细节</summary>

- 运行前就定。所在位置的类型由同一组的检查推出时，由检查定（《[函数定义](functions_cn.md#params)》 第 2 节）。

**规则 1 的细节**

- 类型合得上就是这个函数（`(filter small)`、`(filter inc)`），否则报类型错误，写出缺的参数（见下）。缺几个参数的函数收它们的元组；给它的值是第一个参数的类型时，它就是这个函数本身（《[函数定义](functions_cn.md#several-lacking)》 第 2.2 节）。
- 它的结果也不经 `@convert`，元组里函数类型的位置也一样（见下）。
- 缺参数的写法（写了参数的调用和别的写法：`(filter (under 3))`、`(union (list.map inc))`、`(filter (id > 1))`、`(inc + 0)`）是一步，读那个函数被给的值，经接点（第 5 节）。它给出的值照第 3.3 节可以经一个 `@convert`：`(def (ap f:num->num?) (f 1))` 之后 `(ap (inc + 0))` 经 `some`，给出 2。什么都不缺的写法是它给出的函数或常量（《[函数定义](functions_cn.md#three-cases)》 第 2.2 节）。
- 没有参数的函数单独写时什么都不缺，所以是它给出的函数，或它的值的常量函数，后者同样可以转换：`(def (two) 2)` 之后，要 `num->[num]` 的位置上的 `two` 经 `one` 给出 `[2]`。
- 位置要别的函数类型（几个参数，或参数是函数）时，单独写的名字是它的函数值，元组传给 `fs:(num->num, num)` 的参数也是，在程序顶层也是。

**更多例子**

```tenon
(def (sq n:num) n * n)    # (sq n:num) num：只差最后一个参数 n
xs |> (filter (sq < 3))    # [1]：规则 2，条件里用在每个元素上
```

```tenon
(def (under k:num n:num) n <= k)
# 规则 2，没有上一步的输出：inc 是函数值
(print inc)               # 错误：print writes inc: num->num has no show: function values have no impls
# 规则 2，under 缺 k、n
3 |> (print under)         # 错误：under takes (k:num, n:num); here it gets a num: ...
```

```tenon
inc + 1          # 错误：+ needs a num; inc is num->num (the program starts with no previous output)
# 作文件里程序的值时出错：the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show
inc              # num->num：会话把函数值写成它的类型
```

```tenon
1 |> print         # 写出 1，给出 1：同 1 |> (print)，传下 1
# assert 缺 c、msg，要 (num, text)，1 不是
1 |> assert        # 错误：assert takes (c:num, msg:text); here it gets a num: ...
# print 由 1 填入、求值，没有结果
1 |> (id print)    # 错误：print gives no value, where id takes x:a
```

- 写出的实参照常按第 3 节读：`xs |> (print inc)` 里 `inc` 拿到一个列表，经 `map`，写 `[2, 3]`。

**单独写的函数没法求值时**

- 没有上一步的输出时（顶层开头），步骤位置上单独写的函数是它的函数值（第 8 节）。
  - 顶层开头单独写 `inc`、`show`、`dup` 是函数值。
  - 在给出值的一步之后从来不是：`"a" |> times` 是错误（缺三个参数，要 `(num, num->num, num)`，文本接不上）。
- 参数都写了、只差最后一个参数的调用也一样：顶层开头的 `(add 1)`、`(times 2 inc)` 是 `num->num` 的函数值。
- 函数值不能存进没写函数类型的变量：`t = inc` 在顶层开头报错（见下）。
- 没有结果的函数也一样：只有一行 `print` 的程序以它的函数值结束，是检查错误（第 6 节、第 8 节）。

**`print` 的参数**

- `print` 取 `x:a...`，每个实参各是自己的类型。它的参数接有 `show` 的值，不接函数值（《[函数定义](functions_cn.md#function-values)》 第 8 节、《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）。
- 单独写的函数由规则 2 定：
  - 有上一步的输出时求值，写出结果（`id` 写出上一步的输出）；
  - 求不了值时是函数值，函数类型没有 `show`，检查报错。
- 括号里的写法按它给出的东西读：调用（也包括写了最后一个参数的调用）、括号里的管线给出它们的值，表达式给出数。
- 实参给出函数值，或者给出的值含函数值（元组的位置、列表的元素、`X?`、和类型的值）时，同样报错。有上一步的输出时，函数变量、写了函数类型的参数和别的函数一样被调用。
- 实参按写出的顺序全部求值之后，每个值才照检查为它的类型定下的 `show` 的实现写出。

```tenon
t = [1, 2]
(print (t |> inc) (else 0 (list.index 0 t)) (7 |> (print "inner")))   # 写出 inner，再写出 [2, 3] 1 7
```

**"有上一步的输出"是静态的**（第 6 节）

- 函数类型的参数里总有：那个函数被给的值。
- 不带 `@inline` 的 `def` 的函数体开头没有，除非函数体从一个参数开始（`(def (f g) g |> ...)`，《[函数定义](functions_cn.md#def)》 第 1 节）。
- `@inline` 的 `def` 在写它的地方展开，函数体开头读调用处的上一步输出（《[函数定义](functions_cn.md#inline)》 第 4 节）。
- 写了括号的 `(add 1)`、`(h)` 是调用。和单独写的一样经接点由上一步的输出填入缺的参数，没有时是函数值。

**报错**

- `union takes p:[num]->[a]... here, for p:[a]->[b]...; dup is num->[num]`：`1 |> (union dup)`。
- `filter takes l:[(num, num)] here, for l:[a]; xs is [num]`：`(def (under k:num n:num) n <= k)` 之后 `(filter under xs)`。
- `union takes p:[num]->[a]... here, for p:[a]->[b]...; times is num->(num->num)->num->num`：`1 |> (union times)`。
- `ap takes f:num->num?; inc is num->num`：`(def (ap f:num->num?) (f 1))` 之后 `(ap inc)`；元组里是 `position 0 of the tuple takes num->num?; inc is num->num`。
- `inc gives num->num, a function value: a variable holds one where a function type is written for it, as in t:num->num = ...`：顶层开头的 `t = inc`。
- `print writes inc: num->num has no show: function values have no impls`；`print writes (inc, 1): num->num has no show: function values have no impls`。

</details>

<a id="operator-reading"></a>
## 5. 运算符表达式和函数类型的参数读什么

运算符的操作数是在调用处求值的值，写在函数类型参数里的一步则是函数值，里面的调用读接它的函数给它的值。

- 运算符表达式是写成中缀的调用（《[表达式](expressions_cn.md#operators)》 第 1 节），和别的一步一样在执行到它的那一刻求值。
- 操作数是值参数，里面没写最后一个参数的调用读这一步的值（第 3.4 节）。任何类型的值参数都在调用处、进入调用之前求一次值：`5 |> (add (id * 2))` 的 `k` 是上一步输出的两倍，给出 15。
- 写在函数类型参数里的一步（运算符表达式、调用、括号里的管线），里面有调用没写最后一个参数时，是一个函数值（第 0 节），不管它给出什么类型：它是一个函数的函数体。这些调用读的是接它的函数给它的值；什么都不缺的是它给出的函数或常量（《[函数定义](functions_cn.md#three-cases)》 第 2.2 节）。这样读的有：
  - `filter`、`any`、`all` 的条件 `c:a->num`：给每个元素，各自求值；
  - `if` 的条件 `c:a->num`：给 `if` 的最后一个参数 `x` 的值，一个列表就是整个列表。

```tenon
(print (xs |> (filter (id <= 1))))                          # 写出 [1]
(print (xs |> (if (any (id <= 1)) (filter (id > 1)) id)))   # 写出 [2]
```

<details>
<summary>细节</summary>

- 值参数是 `add` 的 `k`、`times` 的 `n`，以及任何类型的值参数（《[函数定义](functions_cn.md#value-params)》 第 2.1 节）。
- 递归的层数从进入调用算起（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。

**函数类型的操作数**

- 普通 `def` 定义的运算符和别的函数一样，函数类型的参数取一个函数：操作数照《[函数定义](functions_cn.md#three-cases)》 第 2.2 节的三条读。有 `(def (h n:num) n + 1)`、`(def (tk g:num->num) (g 1))` 时，在 `(infix left 5 ~~)`、`(def (~~ g:num->num n:num) (tk g) + n)` 之后 `h ~~ 3` 是 5：`g` 就是 `h` 本身，`tk` 给它 1。`7 |> h ~~ 3` 也是 5。
- `@inline` 定义的运算符（如 `&&`、`||`）就地展开，它的操作数读**所在这一步的值**，即这一步收到的、由上一步的输出给它的值，不管函数体给它什么。换成 `(def @inline (~~ g:num->num n:num) (tk g) + n)`，`7 |> h ~~ 3` 是 11：不管 `tk` 给 `g` 什么，它都给出 `(h 7)`。在程序开头 `h ~~ 3` 是错误，没有可读的值。
  - 操作数里有调用没写最后一个参数时，操作数是这一步的值上的一步（没有上一步的输出时它不读值，读就报错，同别处）。什么都不缺时照另外两条：有 `(def (mk n:num) (add n))` 时，`(mk 2) ~~ 3` 传的是 `(mk 2)` 给出的函数，结果是 6。
  - 所以里面没写最后一个参数的调用读这一步的上一步的输出（第 2 节），在 `@inline` 的函数体里读调用处的。单独写的函数参数、函数变量和函数名一样是这样的调用：`(def (w p:num->num) 4 |> (3 && p))` 之后，`(w (id - 4))` 是 0。
  - 没写类型的参数单独写成这样的操作数时是值，操作数是它的常函数：`(def (both x y) x && y)` 是 `(both x:num y:num) num`。
  - 运行时这样的一步是在这一步的值上求值的闭包，函数体调用它时给的值它不读。一个运算符的函数体把它交给另一个运算符作操作数时，交的就是这个闭包。
  - `extern` 的运算符的操作数都是值（《[标准库](std_cn.md#declarations)》 第 1 节）。
  - `(def @inline (&& a b) (if (a == 0) 0 (if b 1 0 a) a))` 把 `b` 交给 `if` 的条件、在 `a` 上调用。`b` 在 `x |> (if (1 && id > 2) ...)` 里读的仍是外面的 `if` 的条件收到的值。
  - `&&`、`||` 从左到右，`b` 只在 `if` 选中的分支里求值。所以结果定下后不再求后面的操作数：`(0 && ((print "b") |> 1))` 不写 `b`。给出函数本身的操作数和值操作数一样先求值。

**报错**

```tenon
xs |> (if (inc > 1) empty id)    # 错误：if takes c:[num]->num here, for c:a->num; inc > 1 gives [num], not a num
# 在程序开头
1 && inc                         # 错误：&& needs a value; inc is num->num (the program starts with no previous output)
```

- `def` 的函数体开头没有上一步的输出，`(def (under k) inc <= k)` 是类型错误，见《[函数定义](functions_cn.md#def)》 第 1 节。

</details>

<a id="top-level"></a>
## 6. 顶层：一条序列和程序的值

程序的顶层语句连成**一条序列**，依次是它的步骤。

- **开头没有上一步的输出**（不是空列表）。没写最后一个参数的调用和单独写的函数名在这里是函数值（第 4 节）；写在要别的类型的地方时，检查报类型错误，提示程序开头没有上一步的输出。
- **每条语句接着前一条给出的值走**：前面的某一步给出了值，后面的语句就有上一步的输出。赋值把收到的值原样传下，所以只有赋值的语句之后仍然没有。
- **每一项单独检查**，文件和会话里一样：它的类型由它自己写的东西说出，后面的项不说。一项留给后面的变量或值，在这一项结束时就有一个完全知道的类型（见下）。
- **程序的值**是最后一步给出或传下的值。它照它的类型的 `show` 写出（运行程序时写到 stdout），同 `print`，所以不能是函数值，也不能含函数值。
- 被导入的模块的顶层语句是那个模块自己的一条序列，在 `import` 的位置执行一次；对导入它的程序，`(import ...)` 是没有值的一步。

```tenon
3
(print inc)         # 写出 4，给出 3
show                # "3"：程序的值
```

```tenon
7 |> (print "a")     # 写出 a，给出 7：程序的值是 7
```

<details>
<summary>细节</summary>

**被导入的模块**

- 被导入的模块的顶层语句不接进来，是那个模块自己的一条序列，照下面同样的规则（《[名字和模块](modules_cn.md#module-statements)》 第 3.1 节）：
  - 在 `import` 的位置执行一次；
  - 开头没有上一步的输出；
  - 给出的值不出这条序列。
- 对导入它的程序，`(import ...)` 在序列里当作没有值的一步，收到的值原样传下（第 2 节）。
- 它本身不是函数，是读入程序时处理的项（《[名字和模块](modules_cn.md#import)》 第 3 节）。

```text
7
(import m)     # m.tn 的语句在这里执行，它们给出的值不往下传
inc                   # 得到 7，给出 8
```

**开头**

- 这本身不是错误。
- 函数值写在接它的地方（取函数的步骤、函数类型的位置）照常；`print` 不接它（第 4 节）。
- 导入的模块的语句里提示那个模块。

  ```tenon
  (print "hello")                  # 写出 hello，程序没有值
  ```

  ```tenon
  # 参数都写了、只差最后一个参数：num->num 的函数值，作程序的值是错误
  (add 1)                          # num->num：会话把函数值写成它的类型
  ```

- 单独写的函数名和函数变量在这里是函数值（第 8 节）：`inc`、`dup` 单独作最后一条语句时程序的值是函数值，检查报错（见下）。
- `(print inc)`，以及 `(def (double n:num) n * 2)` 之后的 `inc |> double` 也报错（见下）。

  ```tenon
  m = (inc (add 1)) * 3     # 错误：m = (inc (add 1)) * 3: inc takes n:num; (add 1) gives num->num (the program starts with no previous output)
  ```

**每条语句接着走**

- 以值开头的语句（`(inc 3)`、变量）从那个值开始。
- `u = 3 |> (print inc)` 里 `inc` 是函数值，检查报错。
- 定义全局变量的项（`keep = 3`，《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节）不是语句，不在这条序列里。

**每一项单独检查**

- 一项说不出自己定义的变量的类型时，是那一项的错误，要写出类型：

  ```tenon
  t = empty              # 错误：t = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write t:TYPE = ...
  t:[num] = empty        # 数的空列表
  ```

- 类型没被它那一项定下的顶层局部变量也一样，比如 `1 |> t = empty` 的 `t`，不管后面的项读不读它：后面的项能读它，而每一项单独检查。同一项里面的用法能说出类型：`empty |> t = (filter 1) |> (else 0 (index 0 t))`。
- 这样类型的值照样传下去，但读它的那一项是错误，作程序的值也是错误（见下）。不读它的项丢掉它。

**程序的值**

- 最后一步是没有值的步骤（`print`、`assert`、赋值、没有结果的函数、`import`）时是它传下的值。
- 从没有一步给出过值时，程序没有值。只有 `(import m)` 的程序也没有值，不论 `m.tn` 的语句给出什么。
- 函数的签名和类型由宿主打印程序、列出声明的工具看。

  ```tenon
  7 |> k = 5           # 7：程序的值
  ```

**报错**

- `inc takes n:num; (add 1) gives num->num (the program starts with no previous output)`：`(print (inc (add 1)))`。导入的模块的语句里提示是 `(module m starts with no previous output)`。
- `double takes n:num; inc is num->num (the program starts with no previous output)`：开头的 `inc |> double`。
- `print writes inc: num->num has no show: function values have no impls`：开头的 `(print inc)`。
- `the program writes its value, and dup is num->[num] (the program starts with no previous output): function values have no show`
- `the program writes its value (inc, 1): num->num has no show: function values have no impls`

</details>

<a id="tuples"></a>
## 7. 元组在步骤之间

元组和别的值一样在步骤之间传，它的各位置各自读。

- 元组的各位置按第 4 节读，不看写在那里的函数返回什么。有上一步的输出时经接点由它填入各位置，几个位置用的是同一个值；是列表时经 `map` 对每个元素运行。
- 元组和数、文本一样在步骤之间传：没有值的步骤把它原样传下；`|>` 后面不读上一步输出的一步丢掉前一步的值，同第 2 节。
- 给出元组的一步后面，最后一个参数取同一种元组的函数由元组填入它，缺几个参数、它们合成同一种元组的调用也一样（第 3.1 节：`(3, 4) |> add`）。
- 元组的写法、类型、`index`、拆开绑定和取元组的函数见《[元组](tuples_cn.md)》。
- 写出的列表 `[a, b]` 按元组读位置的方式读元素，都属于同一个类型（《[词法和语法](syntax_cn.md#literals)》 第 8 节）：`3 |> [inc, dbl]` 给出 `[4, 6]`，作用在 `[1, 2]` 上给出 `[[2, 3], [2, 4]]`。

```tenon
(def (mk n) (n + 1, n))
(def (swap t:(num, num)) (a, b) = t |> (b, a))
(def (sum t:(num, num)) (a, b) = t |> a + b)
(def (pair n:num g:[num]) (g, n))
(def (fst t:([num], num)) (g, n) = t |> g)
(print (3 |> (inc, dup)))                              # 写出 (4, [3, 3])
(print ((mk 2) |> (print "a") |> swap) ((3, 4) |> sum))  # 写出 a，再写出 (2, 3) 7
[5] |> (pair 4) |> fst                                  # [5]
```

<details>
<summary>细节</summary>

- 位置的类型由检查定。
- 位置要函数类型时（元组交给元组类型的参数）照那个类型读，同参数（《[函数定义](functions_cn.md#function-params)》 第 2.2 节，《[元组](tuples_cn.md#syntax)》 第 1 节）。
- 没有上一步的输出时，位置是函数值。
- 最后一个参数取元组的函数用拆开绑定 `(a, b) = t` 读出各位置（《[元组](tuples_cn.md#reading)》 第 2 节）。
- 别的步照接点的规则取元组，没有接点接得上时是错误。

```tenon
(def (pair n:num g:[num]) (g, n))
# 没有接点接得上
[5] |> (pair 3) |> inc                        # 错误：inc takes n:num; here it gets ([num], num): (inc n:num) num
(list.one 5) |> (pair 3) |> (list.index 0)    # ([5], 3)：index 取 l:[a]，元组经 @convert one 成为只含它的列表（第 3.3 节）
```

- 顶层开头的 `(inc, 1)` 是含函数值的元组 `(num->num, num)`：能存进变量、交给元组类型的参数，不能写出（第 6 节）。

</details>

<a id="partial"></a>
## 8. 部分应用

前面没有步骤给值时，缺参数的调用是这些参数的函数值。

- 每一步都求值。写出的参数从左往右填参数；缺的参数由上一步的输出经接点一起填（第 3.1 节）。
- 没有上一步的输出时，这一步的值是缺的参数组成的**函数值**，参数保持原来的顺序。有上一步的输出、而没有接点交得过去时是错误（第 2 节）。
- 这个值照常往下传，交给取函数的步骤或位置，用错了才报错。程序的值不能是它（第 6 节）。
- 函数值只能存进写了函数类型的局部变量（下面例子里的 `f:num->num->num = (add3 1)`）。
- 函数值和函数一样用：带参数调用（从左填，剩下的由上一步的输出填）、传给函数类型的参数，或单独写在步骤位置。

<details>
<summary>例子</summary>

```tenon
(def (add3 a:num b:num c:num) a * 100 + b * 10 + c)
f:num->num->num = (add3 1)    # 写了 a，剩下 b、c
(f 2 3)                       # 123
3 |> (f 2)                    # 123：写了 b，c 由 3 填入
(2, 3) |> f                   # 123：元组填入 b、c
"x" |> (add3 1)               # 错误：add3 takes (b:num, c:num); here it gets a text: ...
```

</details>

<details>
<summary>细节</summary>

**`f1` 的例子**

- `(def (f1 x:num p:[num]->[num] g:[num]) g |> p |> (print x))`：
  - `(f1 3)` 缺 `p`、`g`，要 `([num]->[num], [num])`；
  - 顶层开头它是 `([num]->[num])->[num]->[num]`（两个参数 `[num]->[num]` 和 `[num]`，给出 `[num]`）；`a |> (f1 3)` 里列表 `a` 接不上，是错误；
  - 单独写在那里的 `f1` 是 `num->([num]->[num])->[num]->[num]`。
- 内置函数一样：`(times 2)` 剩下 `p`、`x`；`(if (id > 1))` 少了 `p`、`q` 和最后一个参数 `x`，给出这三个参数的函数值。

**`TYPE...` 参数**

- 最后一个参数是 `TYPE...`、一个实参都没写时，算作最后一个参数没写，由上一步的输出填入一个值：`1 |> (print)`、`1 |> print` 写 `1`，传下 `1`。没有上一步的输出时是函数值。
- 作函数值时 `TYPE...` 是它的最后一个参数，调用时填一个值。
- 不是最后一个参数的 `TYPE...` 可以一个实参都不写，得到它自然的空的情形：有上一步的输出时，`xs |> (union)`、`xs |> (first)` 没有分支，也就没有结果，给出空列表。没有时（在程序开头），最后一个参数照上面那样缺着：`(union)`、`(first)` 是函数值。
- `xs |> (union)` 给出的列表的元素类型没有分支给出，要由别的用法定下：`(list.concat xs (xs |> (union)))`。作程序的值时报 `the program writes its value union, and nothing tells its type [a] in full: write it, as in x:TYPE = union`。

**没有结果的函数**

- 没有结果的函数的函数值没有位置接：
  - 交给参数是类型错误；
  - `print` 不接；
  - 作程序的值也报错（第 6 节）；
  - 程序里写不出每个实参各自的类型，所以它也存不进函数变量。
- 没有结果的函数填满了参数、写在要值的地方，也包括 `print` 的参数，报错（见下）。

**函数值能去哪里**

- 管线可以以函数值结束（顶层语句、括号里的管线、`def` 的函数体），程序的值不能（第 6 节）。
- 用 `f1`：`k:([num]->[num])->[num]->[num] = (f1 2)`。
- **函数类型**的写法和参数个数（`A->B->C` 和 `A->(B->C)` 不同；几个参数的函数能用在取一个参数的函数的地方，反过来不行）见《[函数定义](functions_cn.md#function-values)》 第 8 节。

**给出函数值的 `def`**

- 函数体给出函数值时，这个值就是函数的结果，签名的结果写成那个函数类型。
- `(def (h x) (f1 x))`：函数体开头没有上一步的输出，所以 `(f1 x)` 是函数值；签名是 `(h x:num) ([num]->[num])->[num]->[num]`，类型是 `num->(([num]->[num])->[num]->[num])`。
- 函数体从参数开始时，参数照缺的参数推出：`(def (h x g) g |> (f1 x))` 的 `g` 是 `([num]->[num], [num])`（第 3.1 节），`h` 不给出函数值。
- 得到的函数值照同样的规则再用：`(h 5)` 给出 `([num]->[num])->[num]->[num]`，存进写了类型的变量（`k:([num]->[num])->[num]->[num] = (h 5)`）或交给函数类型的参数再调用。
- 这样的 `def` 带 `@inline` 时在调用处的运行里给出那个函数值。
- 写类型时照样加括号：`k:num->(([num]->[num])->[num]->[num]) = h`。签名和报错里写出的类型也带着括号，读回来是同一个类型。

**怎样用函数值**，规则和调用函数一样：

- 带参数调用存函数值的参数或变量：`(k twice)`（`(def (twice g:[num]) g |> (list.concat g))`）。
  - 参数从左填；少写时上一步的输出经接点填缺的；还剩的就是新的函数值。
  - `k:([num]->[num])->[num]->[num] = (f1 2)` 之后 `(list.one 5) |> (k twice)` 填 `p`，上一步的输出填 `g`，这才调用 `f1`。
- 传给函数类型的参数：`(call2 f1)`、`(call2 (f1))`，`call2` 取 `h:num->([num]->[num])->[num]->[num]`。
  - 这种参数位置（参数不止一个，或者参数是函数）写的就是那个函数值，什么都不缺时求值一次。
  - 只有一个参数、这个参数不是函数的函数类型（`[num]->[num]`、`num->text`、`a->b`、`num->(num->num)`），不管结果是什么类型，写的是函数体（第 5 节）、它给出的函数或常量：《[函数定义](functions_cn.md#three-cases)》 第 2.2 节的三条。
- 单独写在步骤位置时，上一步的输出经接点填缺的参数：`x |> h`。

**接不上时**

- 函数值交给不取函数的一步，是那一步的错误，同任何值一样。
- 写出的参数接不上时报错写明类型：

```tenon
(def (f1 x:num p:[num]->[num] g:[num]) g |> p |> (print x))
(def (h x) (f1 x))
(def (f2 g:[num]) g)
[1] |> (f1 3) |> f2              # 错误：f1 takes (p:[num]->[num], g:[num]); here it gets [num]: ...
w:num->([num]->[num])->[num]->[num] = h   # 错误：w holds num->([num]->[num])->[num]->[num]; h is num->(([num]->[num])->[num]->[num]): write w:num->(([num]->[num])->[num]->[num])
```

```tenon
(def (mix n:num h:num->num t:(num, num)) (a, b) = t |> (print n (h a) b))
# mix 的最后一个参数是元组
inc |> (mix 1 (2, 3))    # 错误：mix takes t:(num, num); inc is num->num (the program starts with no previous output)
(3, 4) |> (mix 1 inc)    # 写出 1 4 4，给出 (3, 4)
```

**推断**：没写类型的参数带着参数调用时（`(def (k h) (h 3 twice))`），写出的参数就是它的全部参数。

- 它们的类型按写法定：
  - 字面量是声明的字面量类型，运算符表达式是声明的结果类型；
  - 元组、变量、别的表达式的类型由检查定；
  - 步骤是只有一个参数的函数，参数和结果的类型也由检查定。
- 结果由这一步所在的位置定。位置也不定时是类型变量，没有默认的类型：
  - `h` 是 `num->([num]->[num])->a`；
  - `(def (ap f) (f 1))` 是 `(ap f:num->a) a`；
  - `(def (f p n g) (p n g))` 是 `(f p:a->b->c n:a g:b) c`。
- 传给函数类型的参数时取那个参数的类型（`(def (k2 h) (call3 h))`）。

**运行时**

- 参数都填上的应用直接把值交给那个函数，不经过任何变量；一个元组或函数值作为下一步调用的最后一个参数时也这样直接传。
- 没填满的给出一个函数值：原来的函数值加上已经填了的参数。
- 它被调用时把给它的值填进缺的参数（缺几个时是那个元组的各个位置），再调用原来的函数值。

这一节的例子在 `tests/lang/eval-partial.tn` 里运行。

**报错**

- `print is a function without a result, which is no value, where id takes x:a`：程序开头的 `(id print)`。
- `print is a function without a result, which is no value, where print takes x:a...`：`(print print)`。
- `print gives no value, where id takes x:a`：`1 |> (id print)`。
- `say gives no value, ...`：`(print (say 1))`，`say` 见《[函数定义](functions_cn.md#def)》 第 1 节。

</details>

<a id="examples"></a>
## 9. 完整例子

这一节用一组定义把第 0–8 节的规则各走一遍。

- 例子在 `tests/lang/eval-sequence-examples.tn` 里运行：前面是这组定义，后面一行（或几行）是要看的程序，`#` 后是它的值或错误。

```tenon setup
(type @derive show (res a) <err: text | ok: a>)
(def @junction (apply step x) (step x))                                       # 原样交给这一步
(def @junction (map step l) (list.map step l))                                # 列表：每个元素调用一次
(def @junction (each step l) (list.flat_map step l))                          # 每个元素给出列表：接起来
(def @junction (then step r) (case (ok v) (step v) (err m) (err m) r))        # Result：给出 Result 的步
(def @junction (lift step r) (case (ok v) (ok (step v)) (err m) (err m) r))   # Result：别的步
(def @convert (one x) (list.one x))                                           # a -> [a]
(def @convert (second t) (a, b) = t |> b)                                      # (a, b) -> b
(def (inc n:num) n + 1)
(def (add k:num n:num) n + k)
(def (pair a:num b:num) a * 10 + b)
(def (dup n:num) [n, n])
(def (twice l:[num]) (list.concat l l))
(def (head l:[num]) (else 0 (list.index 0 l)))
(def (okp n:num) (ok n))
(def (bad n:num) (err "not positive"))
(def (pos n:num) (if (id > 0) okp bad n))
(def (ap f:num->[num]) (f 2))
(def (two) 2)
(def (inc2 n) n + 1)
l = [1, 2]
```

**没有接点定义**（原则 3，写了 `(import @qualified std.flow)`，又只有 `inc`、`add` 两个定义）：管线只是分步求值，有结果而读前一步的值的一步是错误。这一块只是展示，不运行：本页的例子都带着上面的接点运行。

```text
5 |> (inc 1) |> (inc 2)    # 3，两条警告：(inc 1)、(inc 2) 不读上一步的输出
(inc (inc 5))            # 7
5 |> inc                  # 错误：inc takes n:num; the value before it, a num, fits, but no @junction here hands it on: ...
```

**名字就是调用**（第 0 节）：`f` 和 `(f)` 是同一个调用。

```tenon
5 |> inc |> inc            # 7：两次 apply
5 |> (inc)                # 6
5 |> (add 2)              # 7：缺 1 个参数
```

**选接点**（第 3.2 节）：最具体的那个；分不出报错。

```tenon
l |> inc                  # [2, 3]：apply 要 inc 收 [num]，接不上，只有 map
l |> dup                  # [1, 1, 2, 2]：map 和 each 都接得上，each 更具体
l |> id                   # 错误：id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]
```

**先不转换，合不上才转换**（第 3.2、3.3 节）：

```tenon
l |> twice                # [1, 2, 1, 2]：apply 原样就接得上，不看 map 加 one
3 |> twice                # [3, 3]：原样接不上，apply 交出的 3 经 one 成 [3]
```

**缺几个参数要一个元组**（第 3.1 节）：

```tenon
(3, 4) |> add             # 7：缺 2 个参数，元组依次填入
(3, 4) |> pair            # 34
3 |> pair                 # 错误：pair takes (a:num, b:num); here it gets a num: ...
```

**不读值的步把值传下去**（第 2 节）：赋值、`print` 照做，下一步拿到的仍是它们收到的值。

```tenon
5 |> x = inc |> (print x) |> inc     # 写出 6，给出 6：x = inc 读 5，print 之后传下去的仍是 5
```

**读值的调用读接点交出的值，各自转换**（第 1、3.4 节）：

```tenon
3 |> (add (inc))          # 7：add 收 3，参数里的 inc 读同一个 3
3 |> (add (head))         # 6：head 要 [num]，自己经 one 把 3 成 [3]
l |> (add (inc))          # [3, 5]：map 交出每个元素 x，算 (add (inc x) x)
```

**表达式是一步**（第 3.4 节）：每个读值的调用收接点交出的那个值，原样或经一个 `@convert`。

```tenon
3 |> inc * 2              # 8
3 |> (inc) + (head)       # 7：inc 收 3，head 经 one 收 [3]
(3, 4) |> (pair) + (inc)  # 39：pair 收 (3, 4)，inc 经 second 收 4；没有 second 时报错
```

**写全了参数的调用不是接点处**（第 1 节）：参数里缺参数的调用各自是接点处。

```tenon
3 |> (add inc 10)         # 14：inc 经 apply 收 3
l |> (add inc 10)         # 错误：add takes k:num; inc gives [num], not a num: write (inc X), X one num of [num]
```

**元组的各位置各自求值**（第 7 节）：每个缺参数的调用各是一个接点处，各自选接点；值的位置不读上一步的输出。

```tenon
5 |> (1, inc, (add 10), inc * 2)    # (1, 6, 15, 12)
l |> (1, inc)                       # (1, [2, 3])：inc 这个位置自己选 map
```

**接点的函数体由库写**（第 3.6 节）：Result 的错误往下传，后面的步不调用。

```tenon
5 |> pos |> inc            # (ok 6)：pos 给 Result 走 then（更具体），inc 走 lift
5 |> pos |> pos            # (ok 5)
0 |> pos |> inc            # (err not positive)
5 |> pos |> (id * 3)       # (ok 15)：表达式整体经 lift
```

**函数类型的位置**（第 4 节）：单独写的名字原样给，写出的步可以转换结果，常量是给出它的值的一步。

```tenon
(ap inc)                 # 错误：ap takes f:num->[num]; inc is num->num
(ap (inc |> id))          # [3]：结果经 one
(ap two)                 # [2]
```

**没写类型的参数等别的约束**（第 3.5 节）：`inc2` 的 `n` 由 `+` 定成 `num`，之后再选接点。

```tenon
l |> inc2                 # [2, 3]
```

**`X?` 给要 `X` 的地方**（第 3.3 节）：按类型定义上的 `@default` 提示。

```tenon
(inc (list.index 0 l))   # 错误：inc takes n:num; (index 0 l) gives num?, not a num: write (else D (index 0 l))
```

**顶层**（第 6 节）：各项和管线的各步一样。

```tenon
5
inc
x = (add 10)
x                        # 16：inc 读 5 得 6，(add 10) 读 6
```
