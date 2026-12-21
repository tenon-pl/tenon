# 变量与作用域

另见：管线里赋值的意思，见《[值、类型和管线](pipeline_cn.md#pipeline)》 第 6 节；参数和函数值见《[函数定义](functions_cn.md)》；《[求值](evaluation_cn.md)》。

- 变量分全局变量和局部变量。
- 全局变量由顶层的 `NAME = VALUE` 定义（第 7 节），沿调用链动态查找。
- 局部变量按词法查找，每次运行一套；分值变量和函数变量。
- 任何变量的名字后面都可以写类型：`n:num = 3`（第 8 节）。
- 本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和其后几行之后运行：

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
(def (add k:num n:num) n + k)
l = [1, 2]                                      # [1, 2]
keep = 2
s = "y"
```

<a id="global-scope"></a>
## 1. 全局变量的作用域：一条规则

全局变量守一条作用域的规则：

> `NAME = VALUE` 在**当前作用域**里绑定变量 `NAME`；同一作用域里再赋值，就是覆盖这个绑定。读 `NAME` 时先在当前作用域找，没有就沿**调用链**往上找，直到程序的顶层。作用域结束时，它的绑定随之消失。

- 这条规则说的是**全局变量**：源文件顶层的 `NAME = VALUE` 定义的变量（第 7 节）。给别的名字赋值是**局部变量**（第 5 节），不参与这种查找。
- **作用域**有两种：序列（`a |> b |> ...`，包括分组 `( ... )`），和每条管线的一次运行（不带 `@inline` 的 `def` 的调用，《[函数定义](functions_cn.md#inline)》 第 4 节）。
- "往上"沿调用链走（动态作用域）：`(def (get) keep)` 之后，`(keep = 5 |> get)` 里 `get` 读到 5，除非它自己在内层再赋值。
- 赋值是没有值的步骤，原样传下收到的值（《[求值](evaluation_cn.md#passing)》 第 2 节），所以可以写在序列的任何位置。
- 变量是**最内层的绑定起作用**，里层的绑定不改外层的值。

<details>
<summary>例子</summary>

```tenon
(def (get) keep)
(print (keep = 5 |> get) get)                    # 写出 5 2：绑定随分组序列结束
(def (set_and_get) keep = 9 |> get)
(print set_and_get get)                          # 写出 9 2：get 读到调用者的绑定，调用返回时它结束
(print (keep = 5 |> (keep = 6 |> get) |> get))   # 写出 5：里层的绑定不改外层的
(print (3 |> (if 1 (keep = 1) id) |> get))       # 写出 1：if 不是作用域
(print (3 |> (if 1 (keep = 1 |> id) id) |> get)) # 写出 2：分组序列是
(print (opt.some 1 |> (case (some v) (keep = v) none (keep = 0)) |> get)) # 写出 1：case 的分支也不是
```

</details>

<details>
<summary>细节</summary>

**哪些变量**

- 全局变量包括库定义的。宿主的 Rust 代码也可以读其中一些。
- 全局变量存任何类型的值（函数值除外，但它存的元组、列表或和里可以有函数值），类型是定义它的右边的类型。
- 局部变量任何类型的值和函数值都可以存，按词法查找，每次运行一套。
- 顶层的 `NAME = VALUE` 是变量的**定义**：程序最外层的作用域里的绑定。之后的源文本定义同一个名字时替换前一个（第 7 节）。程序结束时撤销。

**作用域**

- 库的内置函数也可以开作用域。
- 其他形式（`if`、`union`……）不是作用域：`(if C (keep = 1) id)` 的绑定落在 `if` 所在的序列里，`(if C (keep = 1 |> p) id)` 的绑定只在那条分组序列里。
- `@inline` 函数的函数体接在调用处的序列里，不是作用域；它绑定的局部变量在每个调用处各自改名（《[函数定义](functions_cn.md#inline)》 第 4 节）。

**赋值**

- 右边在执行到这一步时求值，里面没写最后一个参数的调用由当时上一步的输出填入。
- 要里外一起扣的预算不是这样的变量，由库用自己的外部类型的值做。

</details>

<a id="global-values"></a>
## 2. 全局变量的值：数、真假和上限

全局变量存定义它的右边那一类型的值；数也当作真假和上限用。

- 值是定义它的右边那一类型的：数（`num`，-2^63 到 2^63 - 1 的整数，或 `f64` 等别的数的类型）、文本、列表、`X?`、元组、和类型、库的外部类型。
- 变量要先定义才能读：读一个还没有定义的名字是未知的名字。在管线里给它赋值是新建一个局部变量（第 5 节）。
- 全局变量没有默认值：定义之前、运行之外它不存值（宿主读到的是没有值，《[宿主怎样登记](host_cn.md#globals)》 第 8 节）。
- 真假值就是数：开关写 1（开）或 0（关），非 0 都算开。
- `num` 没有无穷，它的算术模 2^64 回绕（《[表达式](expressions_cn.md#arithmetic)》 第 2 节；`inf` 是 `f64` 的）。

<details>
<summary>细节</summary>

**值**

- 没有不定义就能读的变量：库的开关和时限也是它定义的普通变量。

**上限**

- 作上限、次数、时限的变量要不限时，库自己定义一个给出最大的数 `9223372036854775807` 的名字（化简库和玩具宿主的 `unlimited`），读它的代码把这个值当作不限。
- 语言不给变量设上限，赋值本身也不检查。要上限的库自己写检查（一串 `(assert (NAME <= CAP) "NAME is at most CAP")`），在它开始时执行；程序给的值超过时这次运行以 `assert` 的消息结束。

**报错**

- `unknown name keep`（`(print keep)` 在没有定义 `keep` 的程序里）

</details>

<a id="time"></a>
## 3. 时间

语言没有时钟，也没有时限：核心不在步骤之间查时间，也不跳过步骤。

- 时钟是宿主的库的函数：玩具宿主的 `clock`（模块 `toy`）给出进程第一次读时钟以来的毫秒数。
- 它的值同别的数一样比较、计算，所以截止时刻可以存在一个普通的全局变量里（`deadline = clock + 2000`，或玩具宿主的 `time_limit`），由库的函数自己查（《[宿主怎样登记](host_cn.md#globals)》 第 8 节）。

<a id="switches"></a>
## 4. 开关

开关是存数的普通全局变量；关掉一步就是给它的开关赋 0。

- 和别的变量一样定义、赋值、读。
- 和函数名分开：一个名字不会既是函数又是变量。
- 读它的是管线（`(if use_double double id)`），或者作参数传给函数。
- 赋值照第 1 节到所在作用域结束：

```tenon
use_double = 1
(def (double n:num) n * 2)
(def (gate n:num) n |> use_double = use_double && n > 1 |> (if use_double double id))
(print (l |> (if use_double double id)) (l |> (use_double = 0 |> (if use_double double id))))   # 写出 [2, 4] [1, 2]：第二个只在分组序列里关掉
l |> gate                                    # [1, 4]：按收到的值关掉，已经关掉的仍然关着
```

<a id="locals"></a>
## 5. 局部变量：值变量和函数变量

给一个不是全局变量的名字赋值，就在本次运行里新建一个**局部变量**；它有两种，由左边写没写函数类型定（第 8 节），不由名字或右边定。

- **值变量**存右边给出的值，它的类型是写出的类型（第 8 节），没写时是检查时右边的类型，同一条规则对所有的类型。在列表 `l` 后面：

  | 赋值 | 类型 |
  |---|---|
  | `n = (index 0)` | `num?` |
  | `n = ((else 0 (index 0)) * 2)` | `num` |
  | `ns = (l \|> inc)` | `[num]` |
  | `s2 = ((index 0) \|> show)` | `text` |
  | `u = (f 3)`（`f` 给出元组） | 元组 |

- **函数变量**存函数值，要写类型，是函数类型：`f:num->num = inc`、`(h:num->num, k) = fs`、`case` 的分支 `(some f:num->num)`；类型的一部分可以用 `_` 留给检查，如 `f:_->_`（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）（《[函数定义](functions_cn.md#function-values)》 第 8 节，《[元组](tuples_cn.md#binding)》 第 3 节，《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）。
- **一个变量只有一种类型**，运行前就定下。给已有类型的变量赋值时，值到那个类型，同写出的实参到它的参数：原样，或者经一个 `@convert`（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。这是同一条规则，全局变量和局部变量、写没写类型都一样。
- 值变量单独写成一个名字时就是它的值，写在哪里都一样；不读上一步的输出。右边在执行到它那一步时求一次值。
- 局部变量**按词法**查找：每次运行（顶层的程序、`def` 的调用……）有自己的一套。被调用的 `def` 看不到调用处的局部变量。
- 局部变量读之前**一定**要绑定过，在运行前检查。写在某个调用的参数里（比如 `if` 的分支里）的绑定只在那个参数自己后面的各步里算数。

```tenon
l |> n = (else 0 (index 0)) |> inc |> (filter (id > n))   # [2, 3]：inc 的结果比原来的第一个元素大才留下
l |> t = (union id) |> inc |> t = (union t id) |> t       # [1, 2, 2, 3]：t 是 inc 前后的元素
l |> ns = (l |> inc) |> (print ns) |> ns |> (index 0)       # 写出 [2, 3]，给出 2；ns 是 [num]
```

<details>
<summary>例子</summary>

```tenon
l |> (if (any (id > 1)) (n = (filter (id > 1))) id) |> n               # 错误：the program reads variable n where it may be unbound: ...
l |> n = empty |> (if (any (id > 1)) (n = (filter (id > 1))) id) |> n  # [2]：n 在 if 之前绑定过
```

</details>

<details>
<summary>细节</summary>

**两种**

- 右边是函数值而左边没写函数类型时报错；检查给出的类型是函数时也一样。
  - 这条规则看检查在写变量的地方给右边的类型。多态的 `def` 里这个类型可以是类型变量，不是函数类型，所以变量不用写类型；`def` 的实例把那个类型变量定成函数类型、变量存的是函数值时也是这样：`(def (hold r) t = r |> t)` 是 `(hold r:a) a`，`g:num->num->num = (hold add)` 可以运行。写了 `r:num->num->num` 时，`t` 要写成 `t:num->num->num`。

**一个变量一种类型**

- `t = empty |> ... |> t = (union id)` 可以：`[a]` 和 `[num]` 是同一类型。
- 有 `(def @convert (some x) (opt.some x))` 时，`y = (some 1) |> y = 2` 转换 2，和 `y:num? = none |> y = 2` 一样；`y = 2 |> y = (some 1)` 是错误，因为第一次绑定把 `y` 定成 `num`。
- 变量的类型是它在文本里**第一次绑定**的类型；写在另一个绑定右边里面的绑定算在那个之前。后面的值像实参给那个类型的参数一样给它：原样，或经一个 `@convert`。
- 第一次绑定说不出类型时（没写类型的参数、`empty`），由用法说出，在后面的绑定之后的用法也算：`takes_opt` 接一个 `num?` 时，`(def (f r) t = r |> t = 3 |> (takes_opt t))` 是 `(f r:num?)`，3 被转换。用法也没说出时，后面绑定的值要是同一种类型，变量就是那个类型：`(def (f r) t = r |> t = 3 |> t)` 是 `(f r:num) num`，在 `t = 3` 后面再加 `t = (some 4)` 就是错误。
  - 第一次绑定的右边给出的类型等检查做的选择时也是这样，比如由哪个接点传值（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。变量原样去的用法，即声明为类型变量的位置（`+`、`>` 的操作数），在选择做出之前说出类型，右边要给出这个类型；给出别的类型时，错误报在绑定处。`l:[num]` 时，`def` 里的 `ns = (l |> inc) |> ns + 1` 是错误：`ns` 存 `num`，`(l |> inc)` 给出 `[num]`。可以转换的用法，比如 `(inc ns)` 的实参，和选择一样等着，所以这时由右边说出类型，错误报在用法处。
  - 全局变量的类型是它自己那一项里右边的类型（第 1 节）；后面各项里的用法不参与。
- 值自己的类型要由用法说出时（没写类型的参数），它取变量的类型；它的用法要两种类型时，要写出它的类型，同两个实参时一样。
- 在变量收元组的地方写出的元组，各位置分别转换，同给参数一样：`y` 存 `num?` 时 `(y, k) = (2, 1)` 转换 2，`t` 存 `(num?, num)` 时 `t = (2, 1)` 也是。别的元组是一个值，它的位置不转换（《[元组](tuples_cn.md#syntax)》 第 1 节）。
- `@inline` 函数体里的转换在定义处选一次。
- 值变量和函数变量之间不能互换。
- 再绑定的函数变量类型不变：`h:num->num = inc` 之后，`h:_->_ = (id + 1)` 是同一个类型，`h:text->num = ...` 是错误。
- **名字**：赋值和元组绑定不能绑定和自己模块的函数、`def`、标签同名的局部变量，也不能和参数同名。可以和打开的模块的函数、标签同名，在看得见它的地方盖过它（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。给全局变量的名字赋值，打开的模块的也一样，是给那个变量赋值；元组绑定这样的名字报错（`limit is a global variable; (limit, n) = ... binds local variables`）。
- 参数和 `case` 分支绑定的名字可以用上面任何一个名字，并盖过它，自己模块的和打开的模块的都一样。在看得见它的地方，给这个名字赋值或用元组绑定它，是对它、不是对全局变量：参数报错（`parameter n cannot be assigned`），分支的名字得到新的值。给全局变量赋值写全名。`n = 5` 写在前面或后面都一样：
  ```text
  (def (f n:num) n + program.n)                        # (f 1) 是 6
  (def (g o) (case (some n) (n = n + 1 |> n) none n o))   # (g (some 1)) 是 2，(g none) 是 5；全局的 n 仍是 5
  (def (h n:num) (program.n = n) |> program.n)         # 在它的这次运行里给全局的 n 赋值
  ```
- 变量不能用语言的词作名字：`_ = 3` 报错，`(a, _) = t` 只绑定 `a`（《[词法和语法](syntax_cn.md#call-or-group)》 第 6 节）。

**读值变量**

- 写在步骤位置时给出它的值：管线从它开始，`... |> ns` 丢掉前一步的值（《[求值](evaluation_cn.md#passing)》 第 2 节）。
- 写在表达式里、任何值参数的位置（`(index I R)`、`(inc N)`）也是这个值；类型对不上那个位置时报类型错误。
- 值变量不能带参数调用（`case` 分支绑定的没写函数类型的名字也是值变量）；全局变量也一样。
- `n = (else 0 (index 0)) |> inc |> (filter (id > n))` 比的是 `inc` 之前的第一个元素。

**运行和查找**

- 右边的步骤是本次运行的步骤，读写本次运行的局部变量。
- 右边总是一个作用域，只是一步时也是：`t = (keep = 0)` 的赋值到右边结束为止，不影响后面的步骤（所以这样写什么也不做，给警告）。
- 一次运行的局部变量不受序列的作用域限制。
  - 局部变量从它的绑定写下的地方起，到这次运行结束，都是这个名字的变量，不管绑定写在哪里：一步、一个序列、调用的参数、`if` 或 `case` 的分支。只有 `case` 模式里的名字属于自己的分支（《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）。某处能不能读它，由下面的检查定（**读之前绑定**）。
  - 函数参数读写写下它的那次运行的。
  - `@inline` 调用在调用处的那次运行里，函数体绑定的局部变量是每次展开自己的；调用之后读不到（《[函数定义](functions_cn.md#calls-closures)》 第 3、4 节）。
- 全局变量沿调用链动态查找（第 1 节），局部变量不参与这种查找。
- 函数变量的值存的是它读到的局部变量的副本，所以里面不能给它所在的运行的局部变量赋值。函数值的函数体给副本的赋值只在那一次调用里看得见，每次调用都从造出时复制的值开始（《[函数定义](functions_cn.md#function-values)》 第 8 节）。

**读之前绑定**

- 检查按结构做，同 Java 的明确赋值。
- 序列里一步的绑定在它之后的各步算数，包括这一步是一条分组序列或赋值的右边时。
- 参数的规则对每个调用的每个参数都一样，只看签名、不看是哪个函数：函数参数可能不运行，也可能运行几次；值参数的实参在调用时求一次值，但调用本身可能不发生（上一步给出 `none` 时）。
- `@inline` 函数的函数体在定义处算；它给全局变量的赋值算在调用处读。
- 只在某个分支里才有的值要先给它一个值：`n = empty |> ... (if c (... |> n = id) ...) ... |> n`（`n` 的类型是两次绑定共同的类型）。
- 所以 `l |> (if (any 1) (t = (union id)) id) |> t`、`l |> (union (d = (union id)) d)`、循环体里读上一轮的绑定都报错。
- `R = p` 先算右边，所以 `t = (filter (same (index 0 t)))`、`t = t` 报错；`t = u` 是读 `u`。
- 这一项里哪里也不绑定、也不是任何名字的名字，写在任何位置都是未知的名字（《[函数定义](functions_cn.md#calls-closures)》 第 3 节）。
- 每个 `def` 的函数体单独检查（它有自己的局部变量，参数算已绑定）。`@inline` 的也一样。函数参数读写调用处的局部变量，在调用处检查。
- 检查通过的程序运行时读到的局部变量都已绑定。

**报错**

- `inc is num->num, a function value: a variable holds one where a function type is written for it, as in f:num->num = ...`（`f = inc |> 1`，左边没写函数类型的函数值）
- `n holds num?, so it cannot be bound to [num]: (union id) gives [num]`（`l |> n = (index 0) |> inc |> n = (union id) |> n`）
- `y holds num, so it cannot be bound to num?: (some 1) gives num?: write (else D (some 1))`（`y = 2 |> y = (some 1)`）
- `t is bound to num and to num?: write t:TYPE where it is bound first`（`(def (f r) t = r |> t = 3 |> t = (some 4) |> t)`）
- `f is a function variable, so it cannot hold the value 3 gives`
- `h holds num->num, so it cannot be bound to text->num`（`h:num->num = inc |> h:text->num = 3`）
- `ns holds num, so it cannot be bound to [num]: (l |> inc) gives [num]: write (inc X), X one num of [num]`（`(def (f l:[num]) ns = (l |> inc) |> ns + 1)`）；`inc takes n:num; ns is [num], not a num`（`(def (f l:[num]) ns = (l |> inc) |> (inc ns))`）
- `ns + 1 has operands of two types: [num] and num`（顶层先 `ns = (l |> inc)` 再 `n = (ns + 1)`，`ns` 是全局变量）
- `w is a value variable, which takes no arguments: write w alone; a variable holds a function where a function type is written for it (w:A->B)`（`3 |> w = id |> (w 3)`）
- `keep is a global variable, which holds a value and takes no arguments: write keep alone`（`(keep 3)`）
- `R where it may be unbound: bind it (R = ...) before the read, not in an argument of a call`（《[检查与警告](errors_cn.md)》）；如 `reads variable t where it may be unbound: bind it (t = ...) before the read, not in an argument of a call`，顶层前面写 `the program`
- `unknown name foo`

</details>

<a id="assignment-rhs"></a>
## 6. 赋值的右边

赋值右边只读一次，读法由左边是全局变量还是局部变量定，不看变量存什么类型。

- **左边是全局变量**：右边是一项，是那个变量的类型的值参数的实参（《[函数定义](functions_cn.md#value-params)》 第 2.1 节），读到 `|>`、`)` 或项尾为止：`keep = (else 0 (index 0)) * 2 |> inc` 是 `(keep = ...) |> inc`。给出的值要是变量的类型。
- **左边是局部变量**：右边是**一个步骤**，同写在 `... |>` 后面的一步，读到 `|>` 或 `)` 为止：`t = inc |> (union id)` 是 `(t = inc) |> (union id)`。
- 含 `|>` 的管线要加括号：`ns = (l |> inc)`。
- 第一次绑定、没写类型的局部变量，类型就是这一步给出的值的类型；否则值到它已有的类型（第 5 节）。单独写的函数在列表上经接点逐个取（《[求值](evaluation_cn.md#junctions)》 第 3 节）：`ns = inc` 在列表上是 `[num]`。

<details>
<summary>细节</summary>

**左边是全局变量**

- 所有全局变量都一样（全局变量不存函数值，第 1 节）。
- 它可以是运算符表达式、括号里的管线（`keep = (inc |> (else 0 (index 0)))`）、调用、变量、字面量。
- 单独写在那里的没写类型的参数是值参数，类型是这个变量的类型：`(def (put u) s = u)` 在 `s` 存 `text` 时是 `(put u:text)`。
- 值合不上时至多经一个 `@convert`（《[求值](evaluation_cn.md#convert)》 第 3.3 节）；否则报错，写出两边。

**左边是局部变量**

- 运算符表达式、字面量、元组、单独一个名字都是这样的一步：`n = (index 0)`、`m = inc + 1`、`s2 = ((index 0) |> show)`、`t = u`（把 `u` 的值绑定到 `t`）。
- 右边单独一个不是变量、函数或定义的名字是局部变量（读写检查判断它绑定过没有）。

**右边单独一个参数**

- 右边单独一个没注解的参数是值参数，不同于 `... |>` 后面的一步；它的类型由左边定：`r` 在 `keep = r` 里是 `keep` 的类型 `num`，在 `t = r` 里是 `t` 的类型，写出的，或者由 `t` 的用法定：`(def (hold r) t = r |> t)` 是 `(hold r:a) a`（《[函数定义](functions_cn.md#params)》 第 2 节）。

**写错**

- 右边像表达式却读不下去时报右边的错（`t = u + 1`，`u` 不是任何名字）。
- `def` 函数体或顶层语句的管线里全局变量写错了名字（`1 |> kep = 3`）会成为一个新的局部变量，由警告提示。顶层的 `kep = 3` 是一个新定义的变量。

**报错**

- `keep holds num, so it cannot be bound to [num]: (l |> inc) gives [num]`（`keep = (l |> inc)`）
- `keep holds num, so it cannot be bound to num?: o is num?: write (else D o)`（`keep = o`，`o` 是 `num?`）
- `s holds text, so it cannot be bound to num: 8 gives num`（`s = 8`）
- `unknown name u`（`t = u + 1`）
- 警告：`variable kep is bound and never read`、`variable kep is a new local variable; did you mean keep?`（`def` 函数体里，前面带它的名字；顶层的管线里）；`kep is defined and never read; did you mean keep?`（顶层的 `kep = 3`）

</details>

<a id="top-level-definitions"></a>
## 7. 顶层定义全局变量

顶层的 `NAME = VALUE` 总是**定义**全局变量 `NAME`，类型是写出的类型（`NAME:TYPE = VALUE`，第 8 节），没写时是右边的类型。一个源文本里一个名字只定义一次；之后的源文本里同一个名字的定义在它的位置替换它。

- 没写类型时是检查给右边的类型，要由定义定下：`n = 3` 是 `num`，`s = "y"` 是 `text`；`e = empty` 报错，`e:[num] = empty` 可以。
- 右边是函数值时报错。要存函数值就写它的函数类型：`f:num->num = inc` 是顶层的函数变量。
- 同一个源文本里再定义这个名字是错误（《[程序](program_cn.md#define-once)》 第 1.1 节）。
- 之后的源文本再定义这个名字时（如程序定义它导入的模块的变量），后面的定义**在前一个的位置**替换它（同后面的 `def` 替换前面的），所以读这个名字的地方，在前在后，读到的都是最后的定义。它要给出同一类型的值。
- 右边在它执行的位置求值，所以定义不能读它自己定义的名字，也不能读定义在它后面执行的变量。
- 它定义的是全局变量（第 1 节）：`def` 里也读得到，管线里可以给它赋值。

`m.tn` 里有 `n = 2`，接着是 `(print n)`；导入它的程序替换 `n`，`m` 就写出 3：

```text
(import m)
m.n = 3        # 在 n = 2 的位置执行，在 m 的 print 之前
```

会话里每一项自己是一个源文本，读下一项时它已经执行过；`:{` 和 `:}` 之间的各行是一个文本（《[交互式会话](repl_cn.md)》）：

```tenon
n = 2
(print n)      # 写出 2
n = 3
(print n)      # 写出 3
```

<details>
<summary>细节</summary>

**定义和替换**

- 不带模块时是本模块的 `NAME`，即使打开的模块里有同名的变量。要替换别的模块的变量写全名（`m.keep = 3`，《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）。
- 替换的定义在前一个定义所在的地方执行。
- 顶层的函数变量（`f:num->num = inc`）要换成同一类型的函数值。

**类型**

- 检查给出的更多类型：

  | 定义 | 类型 |
  |---|---|
  | `n = 3` | `num` |
  | `n = (index 0 l)` | `num?`（要第一个元素写 `n = (else 0 (index 0 l))`） |
  | `t = (1 \|> (union id))` | `[num]` |
  | `ns = (l \|> inc)` | `[num]`（最后一步是取 `num` 的函数，照接点的规则对列表逐个调用） |
  | `s = "y"` | `text` |

- 右边同值参数的实参读，类型是写出的类型，没写时是它自己的类型。
- 名字还没有定义时，`NAME = A |> B` 是一条语句：`(NAME = A) |> B`，`NAME` 是顶层的局部变量。已有定义时报错。

**先后**

- 一个顶层的步骤（定义或语句）不能读一个定义在它后面执行的变量：模块 `m` 里有 `a = 1`，接着是 `b = 2` 时，`m.a = b * 2` 在 `a = 1` 的位置执行，那时 `b` 还没有定义。
- 这条规则在检查时用，看步骤直接读的变量，也看它调用的函数体（按最后的定义）读的变量，减去这一步自己绑定的。
- 新的名字的定义写在最后，读得到之前的所有定义。
- 写错名字（`kep = 3`）定义本模块的一个新的变量，由警告指出（《[检查与警告](errors_cn.md)》）。
- 管线里的 `NAME = VALUE` 只在所在序列的其余部分绑定 `NAME`（第 1 节）。

**报错**

- `k is already defined at prog.tn:1:1: a source text defines a name once`
- `NAME holds A, so it cannot be bound to B: ...`（替换的定义类型不同）；如先前的源文本里有 `s = "y"` 时，`s = 3: s holds text, so it cannot be bound to num: 3 gives num`
- `NAME is defined before as A; a later definition replaces it only with the same kind of value, not B`（替换顶层的函数变量）
- `e = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write e:TYPE = ...`
- `f = inc: inc gives num->num, a function value: a variable holds one where a function type is written for it, as in f:num->num = ...`
- `unexpected |> after the pipeline`（先前的源文本定义了 `NAME` 时的 `NAME = A |> B`）
- `n = n * 2 reads n, the name it defines`（`m.n = n * 2`，模块 `m` 里有 `n = 2`）
- `a = b * 2 reads b before it is defined`
- 警告：`kep is defined and never read; did you mean keep?`

</details>

<a id="typed-names"></a>
## 8. 写名字的类型

程序绑定名字的任何地方，名字后面都可以写它的类型，和参数一样：`NAME:TYPE`。写了的类型拿来和值核对，没写的由检查推断。

- 这些地方是每个赋值的左边，给全局变量和局部变量都一样（`n:num = 3`）、`(a:num, b) = t` 里的名字（《[元组](tuples_cn.md#binding)》 第 3 节）、`case` 的分支绑定的名字（`(some v:num)`，《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）；文件、模块和会话里都一样。
- 类型是 `def` 的参数能写的任何类型（《[词法和语法](syntax_cn.md#types)》 第 4 节）：函数类型给出函数变量（第 5 节），其余的给出存值的变量。`_` 代表由检查推断的部分；`x:_ = 3` 就是 `x = 3`。
- **值到写出的类型，同实参到那个类型的参数**（《[函数定义](functions_cn.md#params)》 第 2 节）：原样，或者经一个 `@convert`。写出的元组按它逐个位置读，所以函数类型的位置可以写函数。
- 所以写出的类型定下值没有定下的：`xs:[num] = empty`、`o:num? = none`。它不给字面量别的类型：字面量的类型就是它自己的写法给的，所以 `3` 写在哪里都是 `num`，作实参时也是，`x:u8` 要 `3u8`；报错说出要写的后缀。
- 一个变量一种类型：再绑定变量、给全局变量赋值时写的类型，要是它已有的类型。

```tenon
xs:[num] = empty                              # [num]；xs = empty 是错误
o:num? = none                                 # num?
(def (first_two r) (a:num, b:[_]) = r |> b)   # (first_two r:(num, [a])) [a]
(def (or0 m) (case (some v:num) v none 0 m))  # (or0 m:num?) num
h:_->_ = inc                                  # num->num，函数变量
n:num = 1 |> (print n)                        # 写出 1：一条语句，同新名字的 n = 1 |> ...
```

<details>
<summary>细节</summary>

- 顶层的 `NAME:TYPE = VALUE` 同 `NAME = VALUE` 一样定义全局变量（第 7 节）：一个源文本里只一次，在先前的文本的定义的位置替换它，别的模块的变量写全名（`m.keep:num = 3`），名字是新的、后面还有 `|>` 时是一条语句。写函数类型时是一条语句，绑定一个顶层的函数变量。
- **名字怎么读只看写了什么**（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）。写成 `x:_` 的变量存值：它的类型推成函数类型时，是没写类型的变量的那条错误（第 5 节）；多态的 `def` 的实例可以把它定成函数类型。
- 从元组取的名字，不管是 `(a, b) = t` 还是 `case` 的分支，类型就是它的位置的类型：那里不做转换，名字前面绑定过时也是（第 5 节）。分支 `(TAG NAME:TYPE)` 绑定的值同实参一样转换。
- 右边的读法同没写类型时一样（第 6 节），只是写出的类型用来读写出的元组的各个位置，也给右边单独一个参数定下类型。
- 打印的程序和 `:show` 照写的样子写类型；`:t`、`:i`、签名和报错写推断出的类型。

**报错**

- `x:foo = 3: unknown type foo; known: ...`、`a:foo in (a:foo, b) = ...: unknown type foo; known: ...`、`v:foo in (some v:foo): unknown type foo; known: ...`
- `x holds num, so it cannot be bound to text: "a" gives text`（`x:num = "a"`）；`x holds u8, so it cannot be bound to num: 3 gives num; write 3u8`（`x:u8 = 3`）
- `x holds num, so it cannot be bound to text`（`x:num = 3 |> x:text = "a"`，`x` 是全局变量时也一样）
- `a holds num, so it cannot be bound to text: "a" gives text`（`(a:num, b) = ("a", 1)`）
- `v holds num; the value it is bound to is text`（对 `text?` 写 `(some v:num)`）
- `x holds num, so it cannot be bound to num->num: inc is num->num`（`x:num = inc`）；`inc gives num->num, a function value: a variable holds one where a function type is written for it, as in x:num->num = ...`（`x:_ = inc`）
- `xs:[_] = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write xs:TYPE = ...`
- `expected = after x:num, found the end`（单独的 `x:num`：类型写在绑定名字的地方）
- `_:num in (a, _:num) = ...: _ binds nothing, so no type is written for it`

</details>
