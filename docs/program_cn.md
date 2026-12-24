# 程序

另见：顶层的语句怎样连成一条序列、程序的值是什么见《[求值](evaluation_cn.md#top-level)》 第 6 节；`import` 和模块见《[名字和模块](modules_cn.md#import)》 第 3 节；顶层定义全局变量见《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节；`tenon repl` 见《[交互式会话](repl_cn.md)》。

<a id="program"></a>
## 1. 程序和顶层项

一个**程序**是一段源文本，由顶层项组成，一行一项（《[词法和语法](syntax_cn.md#lines)》 第 2 节），按顺序执行一次。

| 项 | 含义 |
|---|---|
| `(def ...)` | 函数（《[函数定义](functions_cn.md)》） |
| `(type ...)` | 类型定义和它的标签（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节），它下面的项看得见 |
| `(trait ...)`、`(impl ...)` | trait 和它的方法、实现（《[trait 和实现](traits_cn.md)》），trait 它下面的项看得见 |
| `(def @junction ...)`、`(def @convert ...)` | 一步的值怎样交给下一步，对整个文本有效，带 `@export` 时在打开本模块的模块里也有效；核心不带任何这样的定义（《[函数定义](functions_cn.md#junction-defs)》 第 10 节，《[求值](evaluation_cn.md#junctions)》 第 3 节） |
| `(infix ...)`、`(prefix ...)`、`(literal ...)` | 运算符怎样结合、字面量的类型，从写到处起生效（《[词法和语法](syntax_cn.md#fixity)》 第 7 节、《[词法和语法](syntax_cn.md#literals)》 第 8 节） |
| `NAME = VALUE`、`NAME:TYPE = VALUE` | **定义**全局变量 `NAME`（《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节） |
| `(import MODULE)` | 读入并打开一个模块（《[名字和模块](modules_cn.md#import)》 第 3 节） |
| 语句 | 任何步骤或管线：`(print "hello world")`、`1 + 2`、`(1, 2) \|> (print "a")` |

- `import` 只能写在顶层；模块自己的语句在那里执行，自成一条序列（《[名字和模块](modules_cn.md#module-statements)》 第 3.1 节）。
- **一个源文本里一个名字只定义一次**：同一个文本里的第二个定义是错误，报出第一个的行号（第 1.1 节）。
- 语句的值不管是什么类型，照它的类型的 `show` 写出。
- 顶层的语句连成一条序列，开头没有上一步的输出。每条语句怎样接着前一条给出的值走、程序的**结果**是什么：《[求值](evaluation_cn.md#top-level)》 第 6 节。

<details>
<summary>细节</summary>

**`import`**

- 解析时处理（不是运行时的函数）。
- 对程序的序列它是没有值的一步：原样传下收到的值。

**语句**

- 导入的模块的语句不在程序的序列里。

</details>

<a id="define-once"></a>
### 1.1 一个源文本里只定义一次

同一个源文本里，一个名字只定义一次，两个定义一字不差也不行。之后的源文本可以再定义它。一个文件的文本：

```text
k = 1
k = 10                               # 错误：k is already defined at prog.tn:1:1: a source text defines a name once
```

会话里每一项自己是一个源文本：

```tenon
k = 1
k = 10                               # 替换 k = 1
k                                    # 10
```

- **源文本**是一次读入的一段：程序的文本（一个文件、`-e` 的 `SOURCE`、标准输入），每个模块的文件或登记的源，会话里输入的每一项，`:{` 和 `:}` 之间的各行（《[交互式会话](repl_cn.md)》），宿主交给程序或会话的每段文本。模块的文本和导入它的程序的文本是两个。
- 只定义一次的是：

| 定义 | 什么时候算同一个 |
|---|---|
| 函数（`def`，带不带 `@inline`）、全局变量、顶层的函数变量（`f:num->num = inc`） | 全名相同：程序里的 `k` 和 `program.k`，或对模块 `m` 的变量写两次 `m.k`。函数和变量共用名字；一个符号的中缀函数和 `@prefix` 函数是两个 |
| `@junction` 或 `@convert` 的定义 | 全名相同；另外可以有一个同名的函数 |
| 类型或 trait | 名字相同；类型和 trait 共用名字 |
| 声明 `(infix ...)` 或 `(prefix ...)` | 符号相同，且都是中缀或都是前缀 |
| `(literal ...)` 项 | 同一种字面量：整数、浮点数、字符串、一对括号、带同一个后缀的整数或浮点数 |
| `impl` | 同一个 trait 和同一个类型，不论怎样写 |

- 之后的源文本里的定义做什么：函数和变量替换前一个（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节、《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节）；别的项见《[名字和模块](modules_cn.md#define-in-module)》 第 5 节。
- 管线里的赋值（`1 |> k = 2`、`(k = 2)`）不是定义，写多少次都可以；新的名字的 `NAME = A |> B` 也不是，它绑定局部变量。

<details>
<summary>细节</summary>

**报错**

这些错误先于文本里别的错误报出，只有 `impl` 的除外，它的类型要先读：

- `k is already defined at prog.tn:1:1: a source text defines a name once`
- `~~ is already declared infix at prog.tn:1:1: a source text declares an operator once`
- `integer literals are already bound at prog.tn:1:1: a source text binds a kind of literal once`
- `(impl (show t)) is already defined at prog.tn:2:1: a source text implements a trait for a type once`

</details>

<a id="library"></a>
## 2. 程序的库、序言和宿主

程序在自己的项之前先读它的库和序言，两者都来自宿主装上的库。

- 每个程序先读入装好的库登记成每个程序都打开的模块，并打开它们（《[名字和模块](modules_cn.md#import)》 第 3 节）。这就是**序言**。
- 装了 std 时是 std 的模块 `tenon-std/src/{opt,list,pipe,flow,num,io,result}.tn`。它们声明内置函数，另外定义 `else` 和 `!= > >= && ||`（《[表达式](expressions_cn.md#numeric-functions)》 第 3 节、第 1 节）；只定义一个接点，即 `std.flow` 的 `apply`，不定义转换（《[求值](evaluation_cn.md#junctions)》 第 3 节）。
- 程序开头的导入（在它之前什么也没读）是这个程序的库。
- 宿主是用这门语言的程序。它：
  - 登记自己的**库**：源文本里的模块、`extern` 声明、外部类型，和实现它们的 Rust 代码；
  - 让其中一些模块每个程序都打开，别的由程序 `import`；
  - 给出程序的源文本，运行它，读它的值。
- 标准库 `std` 也是一个库，带着它的内置函数、外部类型和模块。宿主要用它时同自己的库一起装上，一般放在第一个；核心不另加。Rust 一侧见《[宿主怎样登记](host_cn.md)》。

<details>
<summary>细节</summary>

**程序的库**

- 读好的库按文件和文本缓存在进程里。之后的程序以同样的导入开头时从这份拷贝开始，不再读一遍。
- 库里的定义同别的导入的模块的定义一样不做"定义了却没用到"的警告（《[检查与警告](errors_cn.md#library-warnings)》 第 3.1 节）。

**序言**

- 它的模块按库和登记的次序读，各在自己的模块里；被别的模块导入的最晚在那个 import 处读。

**宿主**

- 没有库给出某种写法时，用到它才报错：写 `X?`、`[X]`、没有绑定的字面量，或给出要写出的值而没有 `@display` 的 trait，是检查错误（《[宿主怎样登记](host_cn.md#missing-hooks)》 第 5.1 节）。

</details>

<a id="run-api"></a>
## 3. 运行

程序先读入、检查，检查通过后从上到下执行一次。

- 检查的错误和运行时的失败都结束这次运行（《[检查与警告](errors_cn.md)》），警告不结束。
- 程序的值照它的类型的 `show` 写出，`print` 照常写出。
- 程序在模块 `program` 里读，不管是调用方给的还是从文件读的，也不管文件叫什么（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- 它导入的文件按从它的文件所在目录数起的路径命名（`tenon FILE`、`Program::in_dir`），调用方给的文本从当前目录数起（`tenon -e`、`tenon -`、`Program::new`）。

**运行的设定**由运行入口给（Rust 的 `Options`，《[宿主怎样登记](host_cn.md)》 第 6 节）：

| 设定 | 默认 |
|---|---|
| 运行时嵌套调用的最多层数（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节） | 2000 |
| 输出口，`print` 写到的地方 | 启动它的运行的输出口；最外层是 stderr；命令行 `tenon` 的是 stderr |
| 参数，`sys` 的 `args` 给出的 | 启动它的运行的参数；最外层没有；命令行 `tenon` 的是命令行上的 |

- 全局变量的值不由运行入口给。调用方要设一个变量时，在程序的源里写 `NAME = VALUE`（别的模块的写全名）。

一项一项地读入、执行的程序（`tenon repl`）见《[交互式会话](repl_cn.md)》。

<details>
<summary>细节</summary>

**全局变量**

- 对别的模块的变量，`M.NAME = VALUE` 照《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节在模块 `M` 的定义的位置替换它，类型要相同。
- 编译成 Rust 的程序（《[宿主怎样登记](host_cn.md)》 第 6 节）在编译时就读入、检查完，运行时不再改它的源。生成的 `Settings` 给类型的载体是 `word`、`float` 或 `str` 的全局变量一个值（`set_word`、`set_float`、`set_str`）：
  - 这个值在那个变量的定义处代替右边，右边不求值；
  - 结果和在源里写同样的 `NAME = 字面量` 替换它相同。

</details>

<a id="command"></a>
## 4. 命令 `tenon`

`tenon` 装上 std 和它的模块 `std.sys`，运行一个程序，或开始一个交互式会话。

| 命令行 | 程序 |
|---|---|
| `tenon FILE.tn [ARG...]` | 文件的文本 |
| `tenon -e SOURCE [ARG...]` | `SOURCE` |
| `tenon - [ARG...]` | 从 stdin 读到结尾的文本 |
| `tenon repl` | 逐项增长的程序（《[交互式会话](repl_cn.md)》） |

- 程序之后的都是它的参数，以 `-` 开头的也是；程序用模块 `std.sys` 的 `args` 读它们（《[标准库](std_cn.md#sys)》 第 10 节）。`tenon repl` 不收参数。不是 Unicode 文本的参数以替换字符（`U+FFFD`）收下。
- 程序的值写到 stdout，文本照原样写；没有值的程序在那里什么也不写。
- 警告（`warning: ...`）、错误（`prog.tn:3:6: ...`，没有位置时只有消息，《[检查与警告](errors_cn.md#positions)》 第 0 节）和 `print` 写出的写到 stderr。
- stdout 已经没有谁在读时（`tenon prog.tn | head -1`），值丢掉，不写任何消息，退出状态照旧。
- 写 stdout 的别的失败（比如磁盘满）是 `cannot write to stdout: ` 加系统给的原因，退出状态 1。
- 写不到 stderr 的就丢掉：程序继续运行，它的值和退出状态照旧。
- `tenon repl` 在写 stdout 失败时结束，退出状态照这几条。

| 退出状态 | 什么时候 |
|---|---|
| 0 | 程序执行到结尾，有没有警告都一样；会话结束 |
| 1 | 程序读不到，检查错误，运行时失败，stdout 写不进去 |
| 2 | 别的命令行 |

<details>
<summary>细节</summary>

- 宿主的命令装上自己的库，参数相同（《[宿主怎样登记](host_cn.md)》 第 6 节）。

**报错**

- `cannot read no-such.tn: entity not found`、`cannot read stdin: invalid data`：源读不到，或不是 UTF-8 文本
- `usage: tenon FILE.tn [ARG...] | tenon -e SOURCE [ARG...] | tenon - [ARG...] | tenon repl`：别的命令行

</details>
