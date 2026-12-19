# 表达式

另见：表达式里没写最后一个参数的调用读什么值见《[求值](evaluation_cn.md#reading-expressions)》 第 3.4、5 节；`eq`、`ord`、`plus`、`arith` 这些 trait 见《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节；std 的函数见《[标准库](std_cn.md)》。

本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和其后几行之后运行：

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
## 1. 运算符表达式

运算符表达式是写成中缀或前缀的调用。

- `a OP b` 是看得见的、名字为 `OP` 的中缀函数的调用；`OP a` 是名字为 `OP` 的 `@prefix` 函数的调用。都按一般的名字查找（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- 结合和级别看看得见的 `(infix ...)`、`(prefix ...)` 声明（《[词法和语法](syntax_cn.md#precedence)》 第 5、7 节），和类型无关。核心不知道任何运算符的意思。
- 操作数的读法照参数的类型（《[函数定义](functions_cn.md#params)》 第 2 节）：值参数的实参在调用处求一次值；`&&`、`||` 后面的操作数是函数参数，读所在这一步的值（《[求值](evaluation_cn.md#operator-reading)》 第 5 节）。
- 运算符表达式给出它的函数的结果，写在哪里都是一个值。
- **条件**是给出一个载体为 `word` 的值的函数，非 0 为真。

**std 的运算符**都是模块 `std.num` 写的函数，声明是：

```text
(infix left 1 ||)
(infix left 2 &&)
(prefix 3 !)
(infix none 4 == != < <= > >=)
(infix left 5 + - | ^)
(infix left 6 * / % & << >>)
(prefix 7 - ~)
```

| 运算符 | 是什么 |
|---|---|
| `==`、`<` 和 `<=`、`+`、`- * / %`、前缀的 `-` | trait `eq`、`ord`、`plus`、`arith` 的方法（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节） |
| `& \| ^ << >>`、前缀的 `~` | trait `bitwise` 的方法，整数类型有它 |
| `!= > >=` | `==`、`<`、`<=` 上的 `@inline` 定义 |
| `!` | `num` 上的普通 `extern`，写在操作数前 |
| `&&`、`\|\|` | `if` 上的 `@inline` 定义 |

<details>
<summary>例子</summary>

```tenon
l |> (map (1 && (id > 1)))              # [0, 1]：id > 1 读每个元素，不读那个 1
l |> (filter (id == 1 || id > 1))       # [1, 2]
```

</details>

<details>
<summary>细节</summary>

**读法**

- 中缀还是前缀看位置和空白。
- 登记的源和程序都能定义运算符名的函数、写这样的声明；每个这样的函数都要它的模块写在它之前的声明（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。

**std 的运算符**

- trait 的方法：两个操作数是同一类型的值，类型由检查给，调用要那个类型的实现。
- `!= > >=` 是 `(def @inline (!= x y) !(x == y))`、`(def @inline (> x y) y < x)`、`(def @inline (>= x y) y <= x)`：`a != b` 是 `!(a == b)`，`a > b` 是 `b < a`，`a >= b` 是 `b <= a`。
  - 操作数仍按写下的先后求值，照写下的样子打印。
  - 报错说写下的调用和操作数。
- `!` 是 `(extern @prefix @rust ... @pure (! a:num) num)`：条件是数。
- `&&`、`||` 是 `(def @inline (&& a b) (if (a == 0) 0 (if b 1 0 a) a))`、`(def @inline (|| a b) (if (a == 0) (if b 1 0 a) 1 a))`，`a` 是数，`b` 是函数参数。
  - 短路来自 `if` 只运行选中的分支，核心没有短路的规则。
  - `a && b && c` 是 `(a && b) && c` 两次调用，`||` 同。
- 这些方法和 `extern` 的代码都是 std 登记的有类型宿主函数（`tenon_std::num::add`、`not` 这样，《[标准库](std_cn.md#rt)》 第 1.2 节），调用同别的内置函数一样，按项声明的 Rust 路径；核心不知道任何运算。

**操作数**

- `&&`、`||` 后面的操作数读所在这一步的值，不管函数体给它什么。
- 所以表达式里单独写的没写类型的参数是值参数，类型由检查给：
  - 只用于比较、算术的参数，签名带约束：`(def (lt m n) m < n)` 是 `(lt m:a n:a) num where a: ord`，`(def (add m n) m + n)` 是 `(add m:a n:a) a where a: plus`；
  - 字面量定下类型：`(def (f n) n + 1)` 是 `(f n:num) num`；
  - 读的时候不定类型。
- 操作数里没写最后一个参数的调用读什么（上一步的输出、每个元素、函数参数被给的值）：《[求值](evaluation_cn.md#operator-reading)》 第 5 节。

**写在哪里**

- 运算符表达式写在哪里都是一个值：
  - 一步（给出它的值）；
  - 值参数的实参；
  - 函数类型的位置（读那个函数被给的值的一步，《[求值](evaluation_cn.md#operator-reading)》 第 5 节）；
  - 赋值的右边。
- 读法只看位置的类型是不是函数类型，不看要的是不是数（《[函数定义](functions_cn.md#params)》 第 2 节）。
- 值参数（`list.index` 的下标、`else` 的默认值）在调用时、函数运行之前求值（《[函数定义](functions_cn.md#value-params)》 第 2.1 节）。

**条件**

- 条件有：`filter`、`any`、`all` 的参数，`if` 的条件，`&&`、`||` 的函数操作数。
- 核心只看载体，不按名字认 `num`：给出载体为 `word` 的宿主类型的函数同样能作条件（《[宿主怎样登记](host_cn.md)》 第 7 节）。

**报错**

- `"x" < 3 has operands of two types: text and num`：操作数类型不同

</details>

<a id="arithmetic"></a>
## 2. 运算：算术、比较和逻辑

各运算在 `num` 上给出什么；std 别的数类型的规则在表后面。

| 运算 | 规则 |
|---|---|
| `a + b`、`a - b`、`a * b` | `3 - 5` 是 -2；超出类型的任一端时模 2^64 回绕：`9223372036854775807 + 1` 是 `-9223372036854775808` |
| `-a` | 0 减 `a`，回绕：最小的数取负是它自己。`-1`、`-9223372036854775808` 是字面量（《[词法和语法](syntax_cn.md#literals)》 第 8 节） |
| `a / b` | 向 0 截断：`-7 / 2` 是 -3；`b` 为 0 时得 0；`-9223372036854775808 / -1` 是 `-9223372036854775808` |
| `a % b` | `a / b` 剩下的，符号同 `a`：`a` 总是等于 `(a / b) * b + a % b`，所以 `-7 % 3` 是 -1，`b` 为 0 时得 `a` |
| `a < b`、`a > b`、`a <= b`、`a >= b` | 照类型的 `ord` 的实现（下面） |
| `a == b`、`a != b` | 照类型的 `eq` 的实现（下面） |
| `!a` | `a` 为 0 时得 1，否则得 0 |
| `a & b`、`a \| b`、`a ^ b`、`~a` | 对类型位宽里的各位（补码）：两边都是 1 的位、有一边是 1 的位、恰有一边是 1 的位；`a` 的每一位取反。`12 & 10` 是 8，`~0` 是 -1 |
| `a << b`、`a >> b` | `a` 的各位向高处、向低处移 `b` 位；`>>` 对有符号类型保留符号（`-16 >> 2` 是 -4），对无符号类型补 0。`b` 达到或超过位宽时所有的位都移出去：得 0，负数的 `>>` 得 -1；负的 `b` 算 0 |
| `a && b`、`a \|\| b` | 得 1 或 0；从左到右，结果确定后不再求后面的操作数 |

- **`&` 不是 `&&`**：条件是 `num`，所以把 `a && b` 写成 `a & b` 不是类型错误，结果却可能不同：`2 && 1` 是 1，因为两个都为真，而 `2 & 1` 是 0。`a | b` 也会求两边的值，给出的是它们的位，不是 1 或 0。条件用 `&&`、`||` 连起来。
- 比较比位运算符结合得松：`x & 1 == 0` 是 `(x & 1) == 0`。
- **除以 0** 不是运行时的错误。除数写成字面量 0 是检查错误，所有整数类型的 `/` 和 `%` 都是（`x / 0`、`x % 0`、`x / 0u8`、`x / 0x0`）；给出 0 的变量、调用和别的表达式不是，浮点数也不是。`(div a b)` 给出 `num?`，`b` 为 0 时是 none（《[标准库](std_cn.md#num)》 第 5 节）。
- **比较**和**相等**：两边是同一类型的值，照它的类型的 `ord` 或 `eq` 的实现比较（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）；类型没有它报错。
- 数从最负的到最大的（`-1 < 0` 是 1）；文本逐个字节，前缀在前。数、文本照值相等；列表、元组逐个比。
- 一边是 `X?`、另一边是 `X` 是类型不同：要写出 `X`。
- **文本和列表**：`+` 把它们接起来，左边的在前：`"ab" + "c"` 是 `"abc"`，`(list.one 1) + (list.one 2)` 是 `[1, 2]`。它们没有 `- * / %`，也没有位运算符。
- **操作数是值**：它们是值参数，不经接点。`[num]` 没有 `ord`、`arith`，给 `<` 或 `-` 报错（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。
- **别的数类型**：std 的别的整数类型 `u8 u16 u32 u64 i8 i16 i32` 在各自的位宽里也是这样，包括 `/` 和 `%`，模 2^n 回绕；`f64`、`f32` 照 IEEE 754，没有位运算符（《[标准库](std_cn.md#num)》 第 5 节）。

<details>
<summary>细节</summary>

**比较**

- `<`、`<=` 是 `ord` 的方法；`a > b` 读作 `b < a`，`a >= b` 读作 `b <= a`。
- 元组按位置的字典序；和类型照 `@derive ord` 或写出的实现。

**相等**

- `==` 是 trait `eq` 的方法；`a != b` 读作 `!(a == b)`。
- 和类型照 `@derive eq` 或写出的实现；外部值照登记它的库写的实现。
- 两边是 `X?` 时，都是 none 为相等，none 和任何值不等（`!=` 相反）。
- 两边类型不同报错，同其他 trait 的方法；`X?` 和 `X` 时报错提示写出 `X`。
- 函数值没有 `eq`。

**别的数类型**

- 表里 `+` 的规则是 `num` 的 `plus` 的实现，`- * / %` 和前缀 `-` 的是 `arith` 的实现，`& | ^ << >>` 和 `~` 的是 `bitwise` 的实现。
- 别的整数类型：
  - 有符号类型的最小值除以 -1 得最小值，最小值 `% -1` 是 0；
  - 无符号值的前缀 `-` 回绕：`-1u8` 是 255；
  - 有符号的按有符号比较。
- `f64`、`f32`：
  - 除以 0 得 `inf`、`-inf` 或 `nan`，不是错误；
  - `%` 是向 0 取整的除法剩下的，同 IEEE 754 的 `fmod`：符号同 `a`，`a % 0.0` 是 `nan`；
  - 前缀的 `-` 只翻转符号，`-0.0` 是负零；
  - 和 `nan` 比较时 `== < <= > >=` 得 0，`!=` 得 1；
  - `f32` 每次运算按单精度舍入。
- `! && ||` 只收 `num`。
- 这些函数声明、定义在模块 `std.num`（`tenon-std/src/num.tn`）。

**报错**

- `"x" == 3 compares text and num`
- `o == 3 compares num? and num: write (else D o)`：一边是 `X?`、另一边是 `X`
- `(a 1) == (a 1): t has no eq: ...`
- `l < l` 报 `l < l: [num] has no ord, though num has`
- `1 + "x" has operands of two types: num and text`
- `x / 0: / takes no literal 0 as its divisor`
- `1.0 && 1` 报 `&& needs a num; 1.0 gives f64`，和 `!1.0` 一样：`&&` 函数体里 `==` 的另一边不是操作数（《[函数定义](functions_cn.md#inline)》 第 4 节）

</details>

<a id="numeric-functions"></a>
## 3. 数值函数、else、same、any 和 all

数值函数（给出数的函数）每次调用时现算，什么都不存。

- 交给数值函数的值经接点（《[求值](evaluation_cn.md#junctions)》 第 3 节）：最后一个参数是 `num` 的数值函数在列表上经 `map`，得 `[num]`。
- 那组接点不给 `X?` 写接点，`num?`（`list.index` 给出的）不交给要 `num` 的函数。要它带的值写 `else` 或 `case`。
- `(list.index I R)` 是 `R` 的第 `I` 个（从 0 起）元素，给出 `a?`；`I` 超出时是 none。
- `(else D X)`：`X` 有值时是它，none 时是 `D`。
- `(same r x)`（模块 `std.pipe`，`(same r:a? x:a?) num where a: eq`）：`r`、`x` 都有值、两个值相等时为 1（《[值、类型和管线](pipeline_cn.md#equality-printing)》 第 5 节），有一个是 none 时为 0。
- `(any C)`：有一个元素单独满足 `C`。`(all C)`：列表不空，且每个元素都单独满足。`C` 是 `a->num`；空列表上都得 0。
- **变量作操作数**：读当前绑定的值：`l |> (filter (id <= keep))` 在 `keep = 1` 时是 `[1]`。

```tenon
l |> inc                                      # [2, 3]
l |> big                                      # [0, 0]
(list.index 1 l) |> (case some inc none 0)    # 3
(print (any (id > 1) l) (all (id > 1) l) (any 1 l))   # 写出 1 0 1
```

<details>
<summary>例子</summary>

```tenon
(else 7 (list.index 5 l))                         # 7
l |> (index 0) |> (else 7)                        # 1
(same (list.index 0 l) (list.index 0 l))          # 1
(same (list.index 5 l) (list.index 5 l))          # 0：两个都是 none
```

</details>

std 的模块的函数见《[标准库](std_cn.md)》，宿主登记的库的函数见各库的文档。

<details>
<summary>细节</summary>

**接点**

- 所以在要 `num` 的地方给它列表是错误，要写出元素。这样的地方有：条件、运算符的操作数、`num` 参数、存 `num` 的全局变量的右边。
- `num?` 给要 `num` 的地方是检查错误（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。这样的地方有：运算符的操作数（`==`、`!=` 也是）、条件、`num` 参数、存 `num` 的全局变量。要数就用 `(else D X)` 写出 none 时用的数。

**空列表**

- 最后一个参数是列表的数值函数（`any`、`all`）在空列表上照常求值，得 0。
- 要处理空列表的地方显式写：`((else 9223372036854775807 (index 0)) < (else 9223372036854775807 (index 0 old)))`（列表为空时为假）、`(if (any 1) ...)`。
- 程序顶层开头没有上一步的输出，不是空列表（《[求值](evaluation_cn.md#top-level)》 第 6 节）。
- 要在空列表上求值就从空列表开始：`e = (l |> (filter 0))` 之后 `(print (any 1 e))` 写 0。（全局变量的类型要由定义定下，`empty` 给出的 `[a]` 定不下。）

**带参数的函数**

- `(list.index I R)`：不写 `R` 时读上一步的输出：`(index 0)` 是上一步输出的第一个元素。
- `(else D X)`：
  - 它是模块 `std.opt` 的 `@inline` 定义 `(def @inline (else d x) (case (some v) v none d x))`，在调用处展开，照 `(else d:a x:a?) a` 用。
  - `D` 是值参数，同所有值参数在每次调用时求值（《[函数定义](functions_cn.md#value-params)》 第 2.1 节）。
  - `X` 是最后一个参数：`(index 0) |> (else 7)` 同 `(else 7 (index 0))`。
- `(same r x)`：
  - 写成 `(same (index 0 R) (index 0))`，在 `filter` 里写 `(same (index 0 R))`，元素经 `@convert some` 当 `some`：`l |> (filter (same (index 0 l)))` 是 `[1]`。
  - 所以两个空列表的第一个元素 `(same (index 0 R) (index 0))` 是 0。
- `(any 1)` 就是"列表不空"。

</details>

<a id="parenthesized"></a>
## 4. 括号里的管线

**括号里的管线**是普通的序列：给出最后一步给出的值，不管是什么类型（《[求值](evaluation_cn.md#passing)》 第 2 节）。

- 括号里有一个不在更深括号里的 `|>` 时就是这种管线。
- 最后一步可以给出数、文本（`(t |> show)`）、列表或别的值。数在一个元素上是数，在列表上经 `map` 是 `[num]`：`l |> (inc |> inc)` 是 `[3, 4]`。
- 由检查看它给出的类型接不接得上，接得上的地方都能写：赋值右边 `x = (inc |> inc)`、值参数 `(list.index (inc |> inc) l)`、运算符的操作数 `((inc |> inc) < inc)`、`filter`、`any`、`all` 的条件。
- 从上一步的输出开始运行；以值开头的 `(t |> inc |> inc)` 从那个值开始。在 `filter`、`any`、`all` 里对每个元素单独运行。
- 各步是所在运行的步骤：读写所在运行的局部变量和参数（`((t = inc |> inc) > 0)` 之后 `t` 可读）。

```tenon
3 |> ((t = inc |> inc) > 0) |> (print t)            # 写出 4，给出 1
(print (3 |> big) "B" (3 |> (keep = 5 |> big)))     # 写出 1 B 0
3 |> n = (keep = 5 |> big) |> (print "B" n)         # 写出 B 0，给出 3
```

<details>
<summary>细节</summary>

**最后一步**

- 给出数的最后一步可以是数值函数、返回数的函数，可以带运算：`l |> (else 0 (index 0)) > 3`。

**写在哪里**

- 还有 `def` 的值参数；条件里：`l |> (filter ((inc |> inc) > 3))` 是 `[2]`。

**怎样运行**

- 最后的数在当时的值上算。
- 同任何序列，前面各步的赋值对最后给出数的一步也起作用。
- 全局变量在里面的绑定到整条管线结束为止，局部变量在里面的绑定留在所在的运行里（《[变量与作用域](variables_cn.md#global-scope)》 第 1、5 节）。所以上面的 `t` 之后可读。

**打印**

- 打印程序时照写下的样子写：`(f ((g x) |> h))`、`((g x) |> h |> f)` 各照写下的样子。
- 名字是运算符名的函数的调用写成中缀或前缀，照打印处看得见的声明加括号（《[词法和语法](syntax_cn.md#fixity)》 第 7 节），不看类型。

</details>
