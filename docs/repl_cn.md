# 交互式会话

另见：《[程序](program_cn.md)》；Rust 一侧的 `Session` 见《[宿主怎样登记](host_cn.md)》 第 6 节。

`tenon repl` 每输入一项就显示它给出的值。宿主的命令同样（`NAME repl`，`shell::main`）；命令行只管读行和写出。

<a id="session"></a>
## 1. 会话是一个逐项增长的程序

会话是模块 `program` 里的一个程序；输入的每一项是它的下一项，在这时读入、检查、执行一次（《[程序](program_cn.md#program)》 第 1 节）。

- 之前的项不再检查、不再执行。它们定义的函数、全局变量和顶层的局部变量都留着。
- 语句接着上一条语句给出或传下的值走，同文件里顶层的一条序列（《[求值](evaluation_cn.md#top-level)》 第 6 节）：输入 `20`，再输入 `inc`，得到 21（有把值交给 `inc` 的接点时）。在 `inc` 不收的值（如 `"a"`）之后它是错误；`:t inc` 不管前面是什么都写出它的类型（第 2 节）。
- 每一项自己是一个源文本，所以可以再定义先前的项定义过的名字。`:{` 和 `:}` 之间的各行是一个源文本，其中一个名字只定义一次（《[程序](program_cn.md#define-once)》 第 1.1 节）。
- `def` 的重新定义照《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节原位替换（签名要相同）；之前定义的函数此后调用新的定义。
- 新的名字的 `NAME = VALUE` 或 `NAME:TYPE = VALUE` 定义全局变量（《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节）。
- **出错的项不留下任何东西**：读、检查出错或运行时失败（`assert`、递归层数、库函数的失败）的项之后，程序、全局变量和顶层局部变量的值、上一条语句的值都回到这一项之前。
- 错误和文件里一样带着位置写出，路径是 `<repl>`，行从这一项的第一行数起：`<repl>:1:2: unknown name nosuch`；`:t EXPR` 的表达式的列从这一行的开头数起，`:t` 也算在内。`:replay` 读的项也是 `<repl>`，`:load` 读的文件用它的路径命名（《[检查与警告](errors_cn.md#positions)》 第 0 节）。

**值的写法**

| 值 | 写法 |
|---|---|
| 一般的值 | 照它的类型的 `show`，同程序的值（《[值、类型和管线](pipeline_cn.md#equality-printing)》 第 5 节） |
| 文本 | 加引号：`"a"`（列表、元组、`X?` 里的文本不加） |
| 函数值，和类型含函数值又没有 `show` 的值 | 写出它的类型：`num->num`、`(num->num, num)`（不是错误，和文件里程序的值不同） |
| 没有值的项（定义、导入、赋值、只有没有值的步骤的语句） | 什么也不写 |

<details>
<summary>例子</summary>

```tenon
(def @junction (apply step x) (step x))
(def (inc n:num) n + 1)
20                                    # 20
inc                                   # 21
x = 5
(assert 0 "no") |> x = 9              # 错误：no
x                                     # 5
(def (twice n:num) (inc (inc n)))
(twice 1)                             # 3
(def (inc n:num) n + 10)
(twice 1)                             # 21
"a"                                   # "a"
```

- `inc` 接着 20 走；失败的项让 `x` 留在 5；之前定义的 `twice` 调用新的 `inc`。

</details>

<details>
<summary>细节</summary>

- 只检查新的项：新读的 `def`（和同一段里一起读的组）、新的语句和它们用到的东西。类型照之前的语句检查出的类型接着推。
- 一项绑定的变量的类型由这一项定下，因为它在读后面的项之前就运行：`1 |> t = empty` 和 `g:_->_ = id` 报 `t holds [a]: a variable later items can read holds a value of one type, which the item that binds it decides: write t:TYPE`；`1 |> t:[num] = empty` 就写了它。
- 只在分支或实参里绑定的变量不留给后面的项。
  - `case` 分支里绑定的名字，不管怎样写的，在那里仍是变量的名字（《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）：`(y 1)` 是值变量不接受参数的错误，读 `y` 是它可能没绑定的错误。
- 每一项是一次运行：执行前调用各个库的 `on_start`，嵌套调用的层数照默认的 2000（《[程序](program_cn.md#run-api)》 第 3 节）。

**重新定义**

- `@inline`、`@junction`、`@convert` 的定义没有晚绑定：新的定义只影响之后读入的项，之前读入的项照旧用原来的（展开的函数体、选定的接点）。给模块的一个定义写上 `@export` 再读一遍也是这样：`:reload` 之后的项能用它。
- 已经定义过的变量（程序自己的，或写全名的别的模块的，`toy.limit = 5`）的 `NAME = VALUE` 是此时执行的一次赋值，类型要和定义的相同。（定义它的那一项已经执行过，照原样留着。）

**出错的项**

- 值的类型没有 `show` 时这一项出错：`the session writes its value: color has no show: write (impl (show color) ...)`。
- 它已经写到输出口的（`print` 写出的）不收回。

**警告**照《[检查与警告](errors_cn.md#warnings)》 第 3 节，只是交互时没有意义的两种不报：

- 定义了没用（`(def (f) ...) is never used`、`x is defined and never read`）；
- 程序自己的序列里丢掉前一步的值（`does not read the previous step's output, which is dropped`）。

`def` 体里的和导入的模块的语句的照报。

**记下的文本**

- 会话记下读入成功的每一项的文本（`:save` 写出的）；记下的随这样的项数增长，只是文本。

</details>

<a id="commands"></a>
## 2. 命令

以 `:` 开头的行是命令，除非有一项还没写完；一个命令写一行，输出是纯文本。

| 命令 | 作用 |
|---|---|
| `:t EXPR` | `EXPR` 单独的类型，不执行 |
| `:i NAME` | `NAME` 是什么 |
| `:browse [M]` | 模块 `M`（不写时是程序自己的模块）的内容 |
| `:load M` | 读入模块 `M`，同 `(import M)`，读过的再读一遍 |
| `:reload` | 把 `:load` 过的模块按先后再读一遍 |
| `:show` | 到现在的程序，供阅读 |
| `:save FILE` | 把到现在读入成功的项写到 `FILE` |
| `:replay FILE` | 把 `FILE` 的各行当作输入读进会话 |
| `:set time on`、`:set time off` | 每项之后写不写它用的时间（`time: 0.0012s`） |
| `:{` … `:}` | 之间的行作为一段源文本读入：可以有几项、注释和以 `\|>` 开头的续行 |
| `:q`、`:quit` | 结束会话（输入结束、Ctrl-D 也结束） |
| `:help` | 列出命令 |

<details>
<summary>细节</summary>

- 别的命令、缺参数的命令报错：`unknown command or missing argument: :nosuch; :help lists the commands`。

**`:t EXPR`**

- 开头没有上一步的输出，单独写的函数名是它的函数值：`:t inc` 写 `num->num`。
- 写的是检查记在节点上的类型；类型变量照签名的写法（`a` 到 `z`，再 `a1`……）：`:t pair` 写 `a->b->(a, b)`。
- 这个类型的类型变量要的实现，照签名写约束的写法写在它后面（《[trait 和实现](traits_cn.md#constraints)》 第 3 节）：`:t show` 写 `a->text where a: show`，`:t list.distinct` 写 `[a]->[a] where a: eq`。`EXPR` 定下的照样定下：`:t (show 1)` 写 `text`，`:t (list.distinct (list.one 1))` 写 `[num]`。要的实现落在写出的类型里没有的类型上，仍是错误，检查的别的错误也一样（`:t (show (list.empty))`）。
- 同一个 `EXPR` 在前面没有值时作为语句输入是错误（`show needs show for a type nothing tells: ...`）：语句要执行，执行用的每个实现都在执行前选定（《[trait 和实现](traits_cn.md#when)》 第 4 节）；`:t` 什么都不执行。
- `EXPR` 是一条语句，不是定义、导入、`NAME = VALUE` 或 `NAME:TYPE = VALUE`（`x = 3 is an item, not an expression`）；没有值时报错（`(print 1) gives no value`）。

**`:i NAME`**

| `NAME` 是 | 写出 |
|---|---|
| `def` 定义的函数 | 所在模块、源里紧挨在它上面的注释行、签名（一行注释）和定义 |
| 内置函数 | 模块、说明和声明 |
| 标签、trait 的方法 | 模块、它所属的类型或 trait、签名（一行注释） |
| 取字段，`.FIELD` 或 `.TYPE.FIELD`，几个类型都有时要写类型 | 它的类型所在的模块、签名（一行注释） |
| 全局变量 | 模块、紧挨在它的定义上面的注释行和 `NAME:TYPE = VALUE` |
| 顶层的局部变量 | 类型和值 |
| 顶层的函数变量 | 类型 |
| 类型（类型定义或外部类型）、trait | 模块、源里紧挨在它上面的注释行和声明它的那一项；trait 的这一项里有它的方法 |
| `@junction` 或 `@convert` 定义，调用不按名字用它 | 模块、源里紧挨在它上面的注释行、签名（一行注释）和定义 |
| 读入的模块 | 它的源开头的注释（后面空一行的）、从哪里读来、程序怎样读它 |

- 一个名字有几个意思时逐个写出，次序是：程序的变量或函数，类型和 trait，`@junction` 和 `@convert` 定义，模块。几个可见的模块都有这个名字时也逐个写出，而程序里要写全名（《[名字和模块](modules_cn.md#lookup)》 第 4 节），或者由类型在这些函数里选（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）。
- 程序怎样读一个模块，写成它的导入（`(import std.f64)`、`(import @qualified lib.util)`）、`# every program opens it`，或者只由别的模块导入时的 `# imported by a, b`。
- `NAME` 照程序的写法：`map` 或 `list.map`；写在操作数前的运算符写 `@prefix -`。
- 名字照程序里的规则找：没打开的模块的名字带模块写（`util.color`、`lib.util.color`），模块写它的名字或名字的末尾几段（`util`、`lib.util`），`:browse` 后也这样。只写末尾时说出整个名字：`util is the module lib.util`。
- 在这里没有意思的名字报错：`unknown name nosuch`；`unknown name stats; stats is a module this program does not import: (import stats)`。

```text
> # What a lamp shows.
> (type num <dark | lit>)
> :i num
num is a built-in function of module std.num
# The number x as a num.
(extern @pure (num.num x:a) num where a: number)
num is a type of module program
# What a lamp shows.
(type num <dark | lit>)
num is a type of module std.num
# Integers from -2^63 to 2^63 - 1, two's complement.
(foreign num word)
num is a module
# The module std.num: ...
# read from the registered source num: the language
# every program opens it
```

**`:browse [M]`** 写出 `M` 的外部类型、运算符和字面量的声明（按源的次序）、内置函数、类型、trait 和实现，它声明的 trait 对元组的规则（各一行注释），`def` 的签名（`# defined by def:`），后面是它的变量（`# variables:`，每行 `M.NAME:TYPE`）。没读入的模块报错：`no module nosuch`。

**`:load M`**

- `M` 是模块名，同 import 写的名字（《[名字和模块](modules_cn.md#import)》 第 3 节）：会话从当前目录数文件的路径，所以 `:load lib.util` 读 `lib/util.tn`。没有 `M` 时报错。
- 读过的文件再读一遍：`def` 和 `impl` 的方法原位替换，语句再执行一次。照原样写的类型、trait 和声明就是会话已有的那些，它们的值照常可用；写得不一样的，或者方法比以前要求多的 `impl`，是错误，会话保持原样（《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）。登记的源不再读：对它 `:load` 就是 `(import M)`，每个程序都打开的模块报错（`import list: every program opens list`）。

**`:show`**

- 变量的类型照输入的样子写，没写的就不写。
- 程序开头的库的导入在最前，然后是运算符和字面量的声明，再是类型、trait 和实现，其余的项按读入的先后，一项一行；`def` 前一行是它的签名注释。
- 每个函数只列一次，写最后的定义，在第一次定义的位置。
- 在程序的所有类型里，和字段写在一起的字段自己说不出类型时，字段带上类型写（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节），所以在它之后定义、也有这个字段的类型不改变它读回来的样子。
- 一条语句写一行，它的各步依次连成一条管线。开头绑定顶层局部变量的一步加括号：`(a = 3)`，因为 `a = 3` 是定义全局变量。
- 不保证读回去的程序和会话走得一样；要重现会话用 `:save`。

**`:save FILE`**

- 按输入的先后、照输入的写法写出各项：
  - 一段文本的各行按行读回仍是一项的照写；
  - 否则（`:{` … `:}` 读入的几项、以 `|>` 开头的续行）写在 `:{` 和 `:}` 之间；
  - `:load M` 写成 `:load M`，读回时再读一遍那个模块（它的文件照读回时的当前目录找）。
- 出错的项、不改变会话的命令（`:t`、`:show` 等）不写。
- 写不了的文件报错：`cannot write no/such/dir/x: entity not found`。
- 用 `:replay FILE` 读回接着输入，或 `tenon repl < FILE` 读回到输入结束。逐项执行，得到同样的会话（`:load` 的文件没变时）。

**`:replay FILE`**

- `FILE` 按当前目录找；它的各行当作输入，同从 stdin 读：每行写在它的提示符后面。
- 命令照常执行；其中的 `:load` 从当前目录找它的文件。
- 出错的项不留下什么，接着读下一行。
- 文件读完或读到 `:q`（不结束会话）时结束读回；没读完的项丢掉，然后接着输入。
- 读进的项照常记进会话：`:save` 写出它们，不写 `:replay` 这一行。
- 文件里的 `:replay` 照读；正在读回的文件再 `:replay` 是错误（`again.txt is being replayed already`），读不到的文件也是（`cannot read no-such: entity not found`）。

</details>

<a id="input"></a>
## 3. 输入和输出

提示符是 `> `；一项没写完时接着读行，值和消息写到两个输出流。

- **续行**：括号没合上（跳过字符串和 `#` 注释）、三引号的字符串没收尾，或最后一行以 `|>` 结尾时，接着读下一行，提示符是 `  .. `。以 `|>` 开头的续行事先不知道，写在 `:{ :}` 里。
- **终端上**有行编辑（`tenon-lang` 的 feature `repl`，`tenon-std` 为 bin `tenon` 默认打开）。
- **stdin 不是终端时**（或没有 feature `repl`）按行读 stdin，每行先写出提示符和这一行，输出读起来就是这次会话（`tenon repl < session.txt`，测试这样喂入）。输入结束时没写完的项丢掉。输入不是 UTF-8 文本时以错误 `cannot read stdin: invalid data` 结束会话。

| 输出 | 写到 |
|---|---|
| 值和命令的输出 | stdout |
| 警告（`warning: `）、错误（`<repl>:LINE:COL: MESSAGE`，没有位置时只有消息） | stderr |
| 程序的输出口（`print` 写出的） | stderr |

<details>
<summary>细节</summary>

**行编辑**

- 历史存在 `~/.tenon_history`。
- Tab 补全命令和程序看得见的名字（照程序的写法），字段连同 `.`。

**Ctrl-C**

| 时候 | 有行编辑 | 没有行编辑（按行读 stdin） |
|---|---|---|
| 在提示符下 | 丢掉正在输入的项（`:{` 块也丢掉），会话接着读 | 结束进程 |
| 在执行一项时 | 结束进程，会话也就结束 | 结束进程 |

- 核心没有中断执行的办法。要限时就由库读一个执行之前设好的全局变量（玩具宿主的 `toy.time_limit`）。

</details>
