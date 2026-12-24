# 名字和模块

另见：名字的词法见《[词法和语法](syntax_cn.md#lexical)》 第 1 节；《[变量与作用域](variables_cn.md)》；《[函数定义](functions_cn.md)》。

<a id="names"></a>
## 1. 名字的种类：变量和函数

每个名字要么是变量，要么是函数。

- **变量**有绑定，能赋值。
  - 全局变量按作用域查找（《[变量与作用域](variables_cn.md#global-scope)》 第 1 节）。
  - 局部变量按词法查找（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。
- **函数**没有绑定，只有参数；少写的最后一个参数由上一步的输出填入。函数给出它的签名写的结果类型的值。
- **没有返回值的函数**：`print`、`assert`，以及没有函数体或函数体不给出值的 `def`（《[函数定义](functions_cn.md#def)》 第 1 节）。作一步时原样传下收到的值（《[求值](evaluation_cn.md#passing)》 第 2 节）。
- 一个模块里名字不能重复：变量、函数、`def` 名和标签（和类型的构造子，《[和类型、case 和类型定义](sums_cn.md#tags)》 第 3 节）互不同名（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。不同的模块可以有同一个名字（第 2 节）。
- 名字按位置解释；放错位置是类型错误，解析时报出。

| 位置 | 要的是 |
|---|---|
| 步骤 | 任何函数（包括 `def` 定义的）、变量和参数的值，或表达式（《[求值](evaluation_cn.md#passing)》 第 2 节） |
| `=` 左边 | 变量（全局变量，或局部变量） |
| 运算符的操作数 | 运算符的函数的参数类型要的东西（见下） |

<details>
<summary>细节</summary>

**函数**

- 结果类型可以是：
  - 数（**数值函数**：`(any C)`、`(same r x)`，《[表达式](expressions_cn.md#numeric-functions)》 第 3 节）；
  - 列表（`(filter C)`、`distinct`；参数里有管线的**高阶函数**：`(union a b)`、`(list.map f)`；没有参数的 `empty`）；
  - `X?`（`(index i)`）、文本（`show`）、元组（给出元组的 `def`，《[元组](tuples_cn.md#functions)》 第 4 节）。
- 内置函数带什么参数、给出什么，由它的 `extern` 声明的签名决定，声明在各模块登记的源里（第 2 节；《[标准库](std_cn.md#declarations)》 第 1 节）。一个值怎样交给它，由接点的规则决定（《[求值](evaluation_cn.md#junctions)》 第 3 节）。
- `def` 定义的函数的签名由函数体推出（《[函数定义](functions_cn.md)》）。

**操作数**

- 操作数照运算符的函数的参数的类型读（《[函数定义](functions_cn.md#params)》 第 2 节）：
  - 值参数的实参是全局变量、值变量和值参数、调用（包括 `def` 的）、括号里的管线、字面量、函数变量和函数参数（由上一步的输出填入最后一个参数）；
  - `&&`、`||` 后面的操作数是函数参数的实参：一步，读所在这一步的值。
- 类型由检查给：`==`、`<`、`+`、`- * / %` 两边是同一类型的值，要那个类型有 `eq`、`ord`、`plus`、`arith`；`!`、`&&`、`||` 要 `num`。

**作用域和重名**

- 函数不建作用域。例外是调用是一次运行的函数（不带 `@inline` 的 `def`，《[函数定义](functions_cn.md#inline)》 第 4 节），和宿主的代码开了作用域的内置函数（《[变量与作用域](variables_cn.md#global-scope)》 第 1 节）。
- 重名的规则没有例外：一个函数的开关是另一个名字的变量（《[变量与作用域](variables_cn.md#switches)》 第 4 节）。

</details>

<a id="modules"></a>
## 2. 模块和全名

每个函数、每个全局变量属于一个**模块**，全名是 `模块.名字`：`std.list.index`、`std.num.inf`、`program.keep`、`dir.io.read`。

- 模块名是一个名字，或用 `.` 连起来的几个名字（`dir.io`，即文件 `dir/io.tn`，第 3 节）。全名里最后一个 `.` 之前的都是模块，最后一段是名字：`dir.io.read` 是模块 `dir.io` 的 `read`。名字本身从不含 `.`。
- 几段的模块名不构成子模块：`dir.io` 和模块 `dir` 是毫不相干的两个模块。
- 程序可以省去模块名的前面几段：它读入的模块里没有别的模块也叫得成 `list`、`sub` 时，`list.index` 就是 `std.list.index`，`sub.f` 就是 `dir.sub.f`（第 4 节）。这些文档里说写全名的地方，这样省短的写法也行。
- 模块名和函数名、变量名、类型名分开：`num` 既是类型，也是模块 `std.num` 的末尾，`list.filter` 是模块 `std.list` 的函数。
- 类型定义的名字也属于定义它的模块，按同样的规则查找和打印，但和函数、变量的名字分开（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）。
- 类型定义的标签是它的模块的函数。

| 模块 | 成员 | 由谁登记 |
|---|---|---|
| `std.opt` | 类型定义 `(type @written "_?" @rust Option @default else (opt a) <none \| some: a>)`（`X?` 是它的写法，`@default` 见《[和类型、case 和类型定义](sums_cn.md#default)》 第 7 节）和它的标签 `none`、`some`，`@inline` 定义 `else` | std（`tenon-std/src/opt.tn`，std 的源里第一个读） |
| `std.list` | 外部类型 `array`（`[X]` 是它的写法），`filter`、`any`、`all`、`empty`、`length`、`index`、`distinct`、`map`、`flat_map`、`filter_map`、`one`、`concat`、`push`，和 `[a, b]` 的字面量项 | std（`tenon-std/src/list.tn`） |
| `std.pipe` | `id`、`union`、`first`、`same` | std（`tenon-std/src/pipe.tn`） |
| `std.flow` | `@junction` `apply`，把值原样交给下一步 | std（`tenon-std/src/flow.tn`） |
| `std.num` | 外部类型 `num`、`f64`、`u8`、`u16`、`u32`、`u64`、`i8`、`i16`、`i32`、`f32` 和数的字面量项，trait `eq`、`ord`、`plus`、`arith` 和它们的方法 `==`、`<`、`<=`、`+`、`- * / %`、前缀的 `-`，trait `bitwise` 和它的方法 `& \| ^ << >>`、前缀的 `~`，trait `number`，`if`，`@inline` 定义 `!= > >= && \|\|`，`extern` `inf`、`nan`、`!`、`div`、以数类型命名的转换（`num`、`u8`、……、`f32`）和带后缀的字面量的转换（`u8_literal` 等），运算符的声明项（运算符只写成中缀或前缀，不按名字调用；带模块写 `a num.+ b`） | std（`tenon-std/src/num.tn`） |
| `std.io` | 外部类型 `text` 和字符串的字面量项及其转换 `of_literal`，`print`、`assert`，trait `show` 和它的方法 `show` | std（`tenon-std/src/io.tn`） |
| `std.result` | 类型定义 `(type @rust Result (result a e) <ok: a \| err: e>)` 和它的标签 `ok`、`err`，`must`、`check` | std（`tenon-std/src/result.tn`） |
| `std.f64` | `round`、`floor`、`ceil` | std（`tenon-std/src/f64.tn`）；不是每个程序都打开，由 `import` 读入 |
| `std.text` | `length`、`split`、`join`、`find`、`slice` | std（`tenon-std/src/text.tn`）；不是每个程序都打开，由 `import` 读入 |
| `std.dict` | 外部类型 `dict`，`of`、`get`、`put`、`remove`、`length`、`entries`、`keys`、`values` | std（`tenon-std/src/dict.tn`）；不是每个程序都打开，由 `import` 读入 |
| `std.sys` | `read`、`write`、`append`、`stdin`、`args` | 库 `std.sys`（`tenon-std/src/sys.tn`），宿主装了它才有；由 `import` 读入 |
| 宿主的模块 | 宿主登记的源声明、定义的 | 宿主（登记成每个程序都打开的，或由 `import` 读入，《[程序](program_cn.md#library)》 第 2 节） |

<a id="import"></a>
## 3. import、源和模块，打开

`import` 把另一个源作为模块读入：文件是它的路径给出的模块，登记的源是登记给出的模块；打开决定不带模块时看得见谁的名字。

- `(import M)` 读入模块 `M`：宿主登记为 `M` 的源，或路径由 `M` 给出的文件，各段是目录，最后一段是去掉 `.tn` 的文件名（`(import dir.io)` 读 `dir/io.tn`）。`M` 是模块的整个名字：`(import std.text)` 读 std 的 `text`，`(import text)` 只读文件 `text.tn`。登记的源和文件同叫这个名字就报错。import 只能写在顶层，解析时处理，不是运行时的函数。
- 路径从主程序文件所在的目录数起，不管是哪个文件写的 import，所以一个文件在整个程序里只有一个名字。以文本给出的程序（`tenon -e`、`tenon -`、`tenon repl`、`Program::new`）从当前目录数起；读程序文件的宿主用 `Program::in_dir` 给出它的目录。
- 路径的每一段都是名字：不是语言的词，不含 `-` 等字母、数字、`_` 以外的字符，不以数字开头，目录名和文件名里除了 `.tn` 的那个不含 `.`。路径不是模块名的文件，或在程序目录之外的文件（`../x.tn`），不能导入。
- 被导入的源的各项在导入的位置读入：定义照常登记，顶层语句在那里执行一次（第 3.1 节）。同一个程序里一个源只导入一次；再写这个 import 只是在这里也打开它。已经打开了的，再写不改变什么，登记的源里也一样：一个源看得见它的任何一个 import 打开的模块的名字，每个算一次，之前或之后带 `@qualified` 的 import 不影响。
- import 读入并打开它；带 `@qualified`（`(import @qualified M)`）只读入，之后它的名字带模块写。
- 一个源就是一个模块，模块名由定义它的语句决定：文件的模块是它的路径（`dir/io.tn` 是模块 `dir.io`，它自己也用 `dir.io` 称呼自己）；登记的源的模块是它的库的名字加上它自己的名字（`std.text`、`toy.sym`），和库同名的源就是库的名字（`toy`）；运行的程序是模块 `program`。
- 每个程序打开 `std.opt`、`std.list`、`std.pipe`、`std.flow`、`std.num`、`std.io`、`std.result` 和宿主声明每个程序都打开的模块，它们不经 `import`。程序导入的文件也打开这些。
- **对每个程序都打开的模块写 `(import @qualified M)`，就是在这个源里不打开它**，别的源不受影响：在它下面看不见 `M` 的名字、运算符和字面量，它的接点和转换在整个文本里都不起作用。所以写了 `(import @qualified std.flow)` 的文件只有自己写的或导入的接点。在它下面再写 `(import M)` 又打开它，这时它算这个源导入的模块。
- 登记的源不打开它没有导入的模块：它只看得见自己导入的模块。
- 打开只对写 `import` 的那个源有效：导入的文件打开的模块，导入它的程序看不到。
- `@junction` 或 `@convert` 的定义只在它所在的模块里起作用。带 `@export` 时，它在每个打开那个模块的模块里也起作用：自己写 `(import M)` 打开的，或者因为每个程序都打开它。

<details>
<summary>例子</summary>

程序的目录里有 `m.tn`：

```text
# m.tn
keep = 2
(def (step n:num) n * keep)
(def (twice n:num) (step n))
(print "m runs")
```

```text
(import m)
(import m)
(print (twice 3))       # m runs，然后 6：第二个 import 只是再打开 m
```

```text
(import @qualified m)
(print (m.twice 3))     # m runs，然后 6
```

这里写 `(print (twice 3))` 是错误 `unknown name twice; twice is not opened: write m.twice`。

一个文件把自己的接点给导入它的程序用，和一个这样的程序：

```text
# flow.tn
(def @export @junction (apply step x) (step x))
(def @junction (map step l) (list.map step l))
```

```text
(import flow)
(def (inc n:num) n + 1)
(print (1 |> inc))      # 2，用 flow.tn 的 apply
[1, 2] |> inc           # 错误：flow 没有导出它的 map
```

有 `lib/a.tn` 和 `lib/b.tn`，`a.tn` 里写 `(import lib.b)`：路径是程序的，不从 `lib/` 数起。

</details>

<details>
<summary>细节</summary>

**`import`**

- 没有源登记为这个名字、也没有这个文件，报错。有登记的模块以这个名字结尾时，错误写出它的整个名字。
- 路径照文件系统里的拼写，大小写也算，文件系统不分大小写时也一样：`(import Dir.io)` 找不到 `dir/io.tn`。
- 登记的源只导入登记的源，不为它找文件。这一点，和登记的源之间的导入不成环，在读这个源时检查：安装库时，或第一个到达它的 import（《[宿主怎样登记](host_cn.md#install)》 第 5 节）。
- 被导入文件的顶层语句自成一条序列（第 3.1 节）。
- std 的模块和宿主登记成每个程序都打开的模块，程序里不经 `import`：每个程序都打开。登记的源导入它用到的那些。

**库的源**

- 带 `(crate ...)` 或 `(rust ...)` 项的文件是一个库的源（《[标准库](std_cn.md#crates)》 第 1 节），能写 `extern`、`foreign`、`(rust ...)`、`(crate ...)`。
- 怎样写、怎样用见《[用 Rust 库：tenonc](tenonc_cn.md)》。
- 它要先登记才能导入：import 给出的文件是某个登记的源读自的文件时，按那个登记的源读（这些项由登记表读，程序跳过），它的名字必须是 import 写的名字。
- `tenonc build` 和 `tenonc` 先找出程序（经它导入的文件）导入的所有库的源，每个按它的路径名登记成一个只有声明的库，再读程序（《[宿主怎样登记](host_cn.md#tenonc-build)》 第 10.1 节）。
- 进程里要用 `tenonc tenon` 构建的、登记了这些库的 `tenon`（《[宿主怎样登记](host_cn.md#tenonc-tenon)》 第 10.1 节）；Python 模块还不能。

**源和模块**

- 文件里不写模块声明。
- 一个名字对应一个源，一个源对应一个名字：一个文件和一个登记的源、一个文件和程序，都不能用同一个模块名。文件的路径让它在整个程序里只有一个名字。
- 登记的源的模块名是它的库给的；用别的名字导入它读自的文件是错误。
- 运行的程序是模块 `program`，不管文件叫什么：`prog.tn` 和 `list.tn` 定义的都是 `program.f`，`list.tn` 不是模块 `list`。调用方直接给的源文本也是模块 `program`。

**打开**

- std 的 `f64`、`text`、`dict` 不打开，要 `import`（《[标准库](std_cn.md#f64)》 第 7 到 9 节）。
- 所以 `none`、`some` 在每个程序里看得见：程序自己定义的 `none`（`(def (none) 3)`）是第二个，之后不带模块写的 `none` 就是它（第 4 节）；std 的写 `opt.none`。
- 要用导入的文件打开的模块，就自己导入，同一个文件只读一次。
- 登记的源只打开它导入的模块，从不打开每个程序都打开的或别的库打开的：std 自己的源在用到 `num` 的地方导入 `num`。所以宿主打开一个声明了 `a`（外部类型、类型定义或 trait）的模块，std 的 `a` 仍是类型变量。
- 登记的源的声明（`extern`、`foreign`、`type`、`trait`、`impl`）在它的其他项之前读，带着它所有 import 打开的模块；其他项按顺序读，从 import 那里起看得见那个模块。
- 登记的源和文件一样，不能互相导入成环。

**哪些接点和转换在一个模块里起作用**

- 模块 `M` 里的接点处只用这些 `@junction`、`@convert` 定义：
  - `M` 自己的，带不带 `@export` 都算；
  - `M` 打开的模块的带 `@export` 的：它自己的文本用 `(import N)` 导入的模块，和每个程序都打开、`M` 又没有关掉的模块（`M` 是登记的源时除外）。
- 两个在一处同样合适时，`M` 自己的在先，然后是它导入的模块的，最后是每个程序都打开的模块的（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。
- 所以这些在 `M` 里不起作用：
  - 别的模块的不带 `@export` 的。每个模块都可以写自己的 `apply`，导入它的看不见；
  - `M` 只用 `@qualified` 导入的模块的。文本里 `(import @qualified N)` 和 `(import N)` 都有时，不管先后，`N` 是打开的，它导出的起作用；
  - 只由 `M` 导入的模块去导入的模块的：`M` 导入 `A`、`A` 导入 `B` 时，`M` 要用 `B` 的就写 `(import B)`；
  - 导入 `M` 的模块的。所以导入一个模块的程序写什么接点，都不改变那个模块。
- `@export` 只和 `@junction` 或 `@convert` 同写；模块的别的定义不写它也能导入（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。
- 起作用的都接不上、而 `M` 读入的模块（它自己读入的或经别的模块读入的）里有一个接得上却不起作用的定义时，报错指出它，说明它为什么不起作用、该写什么（《[检查和警告](errors_cn.md#types)》 第 1.4 节）。
- 它们在 `M` 的整个文本里有效，不管它们和 import 写在哪里；import 上面的和定义自己的函数体用到的，见《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节。
- `@inline` 函数的函数体和别的函数体一样，用定义它的模块的接点和转换；调用所在的模块不影响。
- 按全名重新定义别的模块的函数时（第 5 节），新的函数体照写它的模块选（《[求值](evaluation_cn.md#junctions)》 第 3 节）。

**报错**

- `/p/b.tn:1:9: import cycle: /p/a.tn -> /p/b.tn -> /p/a.tn`：`/p` 里的程序导入 `a`，`a` 导入 `b`，`b` 又导入 `a`（报在闭合环的那个导入的模块名上，列出环上的文件，路径写全；安装库时是 `library NAME: import cycle: one -> two -> one`）
- `import regexp: it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it`：没有登记就导入一个库的源
- `expected (import MODULE), @qualified after import: (import m "m.tn")`
- `import my-lib: a module's name is names joined by '.', and my-lib has '-'`（还有 `3d starts with a digit`、`case is a word of the language`、`it has an empty part`）
- `import nosuch: no source is registered as nosuch, and there is no file nosuch.tn`
- `import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`：这个宿主没有装的库的模块（《[宿主怎样登记](host_cn.md)》 第 2.1 节）
- `import text: no source is registered as text, and there is no file text.tn; an import writes the whole name of a module: (import std.text)`；每个程序都打开的模块写 `...; every program opens std.list`
- `import x: no source is registered as x; a registered source imports only registered sources`
- `import std.list: every program opens std.list`：这个源没有关掉它，又写了 `(import std.list)`。
- `def (g n) takes @junction flow.apply, and the import at prog.tn:5:1 closes std.flow: write that import before this item`：import 上面有语句调用这个函数，所以函数在 import 之前读。
- `import std.f64: the source registered as std.f64 and the file std/f64.tn are both module std.f64`
- `import lib.plain: the file lib/plain.tn is the source registered as plain`：登记的源的文件用了别的名字
- `module program is read from the program and from program.tn`
- `module link is read from sub/b.tn, which is module sub.b`：同一个文件走两条路径（`link.tn` 是指向 `sub/b.tn` 的符号链接）
- `none is ambiguous: opt.none and back.none are both visible; write one of them`：程序打开了一个有自己的 `none` 的模块 `back`，自己又没有定义 `none`

</details>

<a id="module-statements"></a>
### 3.1 导入的模块里的语句

被导入的模块的顶层语句是**它自己的一条序列**，不接进导入它的程序的序列。

- 在导入的位置、按写下的顺序执行一次；同一个程序里再导入不再执行。
- `print` 照常写出，`assert` 照常检查，全局变量照常定义和赋值，和别的语句一样在这时发生。
- 序列开头没有上一步的输出，同程序的开头（《[求值](evaluation_cn.md#top-level)》 第 6 节）；它的语句给出的值不交给导入它的程序。
- `(import ...)` 像赋值一样是没有值的一步：收到的值原样传下（《[求值](evaluation_cn.md#passing)》 第 2 节）。
  ```text
  7
  (import m)
  inc              # 得到 7，不管 m.tn 的语句给出什么
  ```

<details>
<summary>细节</summary>

**什么时候执行**

- `@qualified` 的导入也执行。
- 嵌套的导入也一样：被导入的模块再导入的模块，在那个 `import` 的位置执行自己的序列。

**模块自己的序列**

- 它在读入这个模块时检查；报错时写出导入的文件和这个模块。
- 它的语句给出的值只在这条序列里往下传：也不作程序的值。
- 它的顶层局部变量（`x = 2 |> (print "a")` 绑定的 `x`）也只在这条序列里，导入它的程序读不到。

**在导入它的程序里**

- 只有 `(import m)` 的程序没有值。

**警告**

关于这条序列的警告是这个模块的，不看导入它的程序写了什么（《[检查与警告](errors_cn.md#pipeline-warnings)》 第 3.2 节）：

- `module m: 2 does not read the previous step's output, which is dropped`：一步丢掉了值。
- `module m: 5 gives a value nobody reads`：序列最后给出、之后没有一步读的值。之后只有不读它的 `print`、`assert`、赋值时也报；这些没有值的步骤自己不报。
- 导入的模块定义了却没人读的全局变量和没用到的 `def` 不警告：它们是给导入它的程序用的（《[检查与警告](errors_cn.md#library-warnings)》 第 3.1 节）。

**报错**

- `m.tn: double takes n:num; add is num->num->num (module m starts with no previous output)`

</details>

<a id="lookup"></a>
## 4. 名字解析：不带模块的名字和全名

不带模块的名字先在局部名字里找，再在本模块里找，最后在打开的模块里找；带模块的名字在模块名以它写的模块结尾的那些模块里找。

- 不带模块的名字依次在三处找，先找到的那处说了算：
  1. 写它的地方的局部名字：参数和局部变量；
  2. 本模块；
  3. 打开的模块。
- 所以本模块的名字盖过打开的模块的同名名字，局部名字盖过本模块和打开的模块的同名名字。每种名字都这样：函数、全局变量、标签、类型定义、trait 和外部类型。被盖过的带上模块写。
- 本模块没有这个名字、几个打开的模块有时报错，要带上模块写。冲突在用到时才报；打开两个有同名成员的模块没有错。
- 唯一的例外：这些定义全是函数（`def` 或 `extern`），而且每个参数都写了类型时，由每处用法的类型在它们中选一个（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）。本模块从不加入其中；`@qualified` 读入的模块没有打开。其中有函数的某个参数没写类型，或者有的不给值、有的给值时，在用到的地方报错并指出它们；别的名字（全局变量、标签、类型、trait、trait 的方法、运算符）仍然有歧义。
- 带模块的名字 `M.n` 在名字是 `M` 或以 `.M` 结尾的模块里找：`geo.step`、`a.geo.step`、`lib.a.geo.step` 都是模块 `lib.a.geo` 的 `step`。找的范围是它自己、打开的模块和它用 `@qualified` 导入的模块；只由别的模块导入的不算，所以一个文件导入什么，不影响导入它的文件里的名字。其中有 `n` 的：
  1. 名字正好是 `M` 的模块，就是它；
  2. 否则是本模块；
  3. 否则是其余的；有 `n` 的不止一个时，规则和几个打开的模块都有一个不带模块的名字时一样：它们全是每个参数都写了类型的函数时，由每处用法的类型选一个，否则报错，要把模块名多写几段。
- 所以没有什么盖得过全名。照上面找不到时，全名还可以指只由别的模块导入的模块。
- 名字可以带模块的地方都这样找：调用、变量和赋值、类型、字段的类型、trait（`impl` 和 `where` 里的也算）、标签（模式里的也算）、运算符（`a geo.<+> b`）、重新定义（第 5 节）和交互会话的命令。
- 参数和 `case` 分支绑定的名字可以和本模块、打开的模块的任何名字同名，也可以和自己的 `def` 同名，在看得见它的地方盖过那个名字。和各项的先后无关：`n = 5` 写在前面或后面，`(def (f n:num) n + program.n)` 里的 `n` 都是参数，`program.n` 都是全局变量。赋值或元组绑定绑定的局部变量只能和打开的模块的名字同名（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。
- 不带模块的赋值，名字照上面找到的是全局变量时就给那个变量赋值，打开的模块的也一样。否则绑定一个局部变量（《[变量与作用域](variables_cn.md#locals)》 第 5 节）：所以函数体里的 `map = 3` 是盖过 `list.map` 的局部变量。
- 写类型的地方只找类型定义和外部类型，写 trait 的地方只找 trait：本模块的 trait 不盖过打开的模块的外部类型（《[trait 和 impl](traits_cn.md#trait-names)》 第 1.1 节）。
- 取字段 `.FIELD` 或换字段 `(.FIELD = VALUE)` 时，在本模块、打开的模块和本模块导入的每个模块（带 `@qualified` 的也算）的类型里查找；其中几个有它时，由检查定出是哪个（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）。它不和别的名字冲突。

<details>
<summary>例子</summary>

用第 3 节的 `m.tn`：

```text
(import m)
(def (twice n:num) n)
(print (twice 3) (m.twice 3))   # m runs，然后 3 6：twice 是 program.twice
(def (f step:num) step + 1)     # 参数 step 在函数体里盖过 m.step
(def (h twice:num) (program.twice twice) + 1)   # twice 盖过程序自己的
(def (g n:num) keep = n |> (step 1))
(print (f 1) (h 1) (g 4) keep)  # 2 2 4 2：keep = n 在 g 的这次运行里给 m.keep 赋值，step 读到它
```

</details>

<details>
<summary>细节</summary>

- 局部名字不能带 `.`。
- 程序在用到之后才读到的 `def`，在用到的地方也是本模块的名字：`(def (index n:num) n + 1)` 之前的 `(print (index 2))` 调用程序的 `index`。
- `case` 的分支或元组绑定绑定的名字和别的局部名字一样：`(case (some map) map none 0 o)` 绑定局部的 `map`。

**报错**

- `shared is ambiguous: a.shared and b.shared are both visible; write one of them`：程序打开了都有 `shared` 的 `a` 和 `b`，自己没有定义，又不带模块写 `shared`；其中有一个不是函数
- `length is list.length and m.length; m.length has a parameter with no written type (n), so the types do not choose between them: write the full name, or the type of n in m`：两个都是函数，`m` 定义的是 `(def (length n) ...)`
- `say is m.say and n.say; m.say gives no value and the others one, so the types do not choose between them: write the full name`：`m` 定义 `(def (say x:num) (print x))`，`n` 定义 `(def (say x:text) x)`
- `index is a function and cannot be assigned: (index n:num) num`：程序定义了自己的 `index`，函数体里又写 `index = 3`
- `a local name has no '.': a.b`
- `geo.origin is ambiguous: a.geo.origin and b.geo.origin are both visible; write one of them`：程序读入了 `lib.a.geo` 和 `lib.b.geo`，两个都有变量 `origin`
- `no module lst; did you mean list?`；`list has no indx; did you mean list.index?`
- `no module f64; this program does not import std.f64: (import std.f64)`：宿主登记的模块
- `unknown name step; step is not opened: write m.step`：读入了、没打开的模块（`@qualified` 导入的，或别的模块导入的）里有这个名字
- `unknown name read; read is sys.read, which this program does not import: (import std.sys)`：宿主登记、程序没有导入的模块里有这个名字

</details>

<a id="define-in-module"></a>
## 5. 定义和重新定义别的模块的名字

不带模块的定义总是本模块的；带模块可以重新定义别的模块的名字。

- 不带模块的 `(def (n) ...)`、`n = VALUE` 总是定义**本模块**的 `n`，即使打开的模块里也有 `n`。那样两个都在，之后不带模块写的 `n` 是本模块的（第 4 节）。
- 先前的源文本已给了本模块 `n` 时是重新定义它；一个源文本里一个名字只定义一次（《[程序](program_cn.md#define-once)》 第 1.1 节）。所以本节的重新定义是程序对它导入的模块的、会话里之后的项的，和再读一个模块时的（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节、《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节）。
- 本模块已有的类型、trait、运算符声明、`(literal ...)` 项不重新定义。之后的源文本照原样再写一次，就是把这一项再读一遍，模块留着已有的那个，连同它的值和函数：类型的参数个数、标签、每个标签带的东西、字段名和属性都一样，标签的先后不论；trait 的方法、方法的先后和签名都一样；声明的结合方式和优先级一样；字面量项绑定的一样。写得不一样就是错误，说出改了什么：`type account is defined again in module mm, and differently: it adds the tag closed`。
- 本模块已有的同一个 trait 对同一个类型的 `impl` 在之后的源文本里再写一次，替换它的方法的函数体，和 `def` 再定义一样（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）：每个调用，在它之前读入的也算，都执行后来的函数体，之前做出的值照常可用。`@structural` 要和以前一样（否则 `(impl (show t)) is defined again in module program, and differently: it is @structural`），trait 的每个方法都要写，和任何 `impl` 一样；方法的函数体对 impl 的类型参数的要求不能比以前多（`def (bulk x) in (impl (sized (box a))): bulk is defined before as (bulk x:(box a)) num; a later definition replaces it only with the same signature, not (bulk x:(box a)) num where a: sized`）。要求少了的，留着以前的要求。
- `:load` 和 `:reload` 就这样再读一个模块（《[交互会话](repl_cn.md#commands)》 第 2 节）。
- 重新定义别的模块的名字时带上模块，模块名写到只指一个有它的模块为止（第 4 节），不由类型选。导入 `m.tn`（定义了 `keep` 和 `(def (step n:num) ...)`）的程序写：
  ```text
  (def (m.step n:num) n * m.keep)
  m.keep = 5
  ```
- 规则和本模块里的重新定义相同。别的模块里没有的名字不能这样新建。

<details>
<summary>例子</summary>

用第 3 节的 `m.tn`：

```text
(import m)
(def (m.step n:num) n * m.keep + 1)
m.keep = 5
(print (twice 3))       # m runs，然后 16：m 里的 twice 调用新的 m.step
```

</details>

<details>
<summary>细节</summary>

- 重新定义的规则：
  - 签名或值的种类不变；
  - 原位替换；
  - 晚绑定：那个模块里的调用也取新的定义；
  - 函数体可以用同一段源文本里之后才定义的全局变量，和任何 `def` 一样（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）：`m.step` 的定义可以读写在它下面的 `k = 5` 的 `k`。`k = 5` 之前的步骤调用它，经由 `m` 的函数调用也算，是错误：`(print (twice 3)) reads k before it is defined`。
- 内置函数不能重新定义，写全名也不能。不带模块时，和内置函数同名的 `def`、全局变量是本模块的名字（第 4 节），盖过内置函数。语言的词（`def`、`case`、`type` 等）不是名字（《[词法和语法](syntax_cn.md#lexical)》 第 1 节）。

**报错**

- `list has no foo: a program defines new names only in its own module`
- `def (list.index i l): list.index is a built-in function`：重新定义内置函数
- `def (case): case is a word of the language`：语言的词作名字

</details>

<a id="printing-names"></a>
## 6. 打印名字

**打印**用读得回同一个东西的最短写法。

- 不带模块的名字照第 4 节找到的就是它时写短名，否则带上模块，模块名写到在那里指得出它的最短的几段：`lib.a.geo` 的写 `geo.step`，`lib.b.geo` 也有 `step` 时写 `a.geo.step`。所以写 `index`；程序定义了自己的 `index` 时，它写 `index`，std 的写 `list.index`。`@junction` 和 `@convert` 定义不按名字查找，所以它们的签名写短名：有 std 的 `list.one` 时也写 `@convert (one x:a) [a]`。类型从同名的几个函数里选出的那个（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）带模块写，因为单独的名字不指其中任何一个：`(text.length x)`。
- 类型定义的名字同样：只有类型定义的模块看得见（本模块或打开的模块）、照第 4 节又没有留下别的模块的同名类型定义时写短名，否则照上面带上模块。程序从没读入的模块的类型（打开的模块的 `extern` 可能给出，`signs.sign`），只由 `@qualified` 或别的模块读入的模块的类型，也是这样。外部类型的名字也照这条规则，类型定义、trait 和外部类型一起算：`tally`，toy 由 `@qualified` 读入时写 `toy.tally`，程序定义了自己的 `num` 时，它写 `num`，std 的写 `num.num`。不在任何程序里时（不读程序的工具的消息），类型名都写短名。
- 取字段或换字段写 `.FIELD`；写在一起的字段照第 4 节查找，留下的类型不止它的类型这一个时，前面带上类型名，类型名的写法如上，不管类型是写出的还是检查找到的：`.person.name`、`.zoo.dog.name`（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）。
- 运算符名同样：`a + b`，`ops` 是用 `@qualified` 读入的时候 `a ops.<+> b`。
- 运算符的调用照打印处看得见的声明加括号（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。
- 定义的头部照定义的规则：不是本模块的带上模块（`(def (m.step n) ...)`）。

<a id="registered-only"></a>
## 7. 只有登记的源能写的项：extern；运算符名和声明

只有登记的源能写 `extern`；运算符名和它们的声明每个源都能写。

- `extern` 只能写在语言和宿主登记的源里（库的源登记之后也是，第 3 节）。
- 接点和转换是普通的 `def`（`@junction`、`@convert`），任何源都能写（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。
- 运算符名（《[词法和语法](syntax_cn.md#lexical)》 第 1 节）是名字：登记的源和程序都能用它作 `extern` 的名字、trait 的方法名、`def` 名（`(def @inline (> x y) y < x)`、`(def (+. a b) ...)`），各自写在它的模块对它的声明之后（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。照一般的规则查找、定义和重新定义（第 4、5 节）。
- 这些函数只写成中缀或前缀（《[词法和语法](syntax_cn.md#precedence)》 第 5 节）。它们没有最后一个参数：调用写出全部操作数。
- `(infix ...)`、`(prefix ...)` 登记的源和程序都能写。作用于写它的模块和打开那个模块的源，写到之后才生效（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。

<details>
<summary>细节</summary>

**`extern`**

- 名字不是 Rust 名字的 `extern`（比如运算符名）必须写 `@rust PATH`：`(rust MODULE)` 给不出默认的路径。
- 名字是 Rust 关键字时，默认路径里写成原始标识符：`(rust crate::toy)` 下的 `(extern (yield s:sym) sym)` 在 `crate::toy::r#yield`；`impl` 的方法、`foreign` 类型、写了 `@rust PATH` 的 trait 的方法也一样。`self`、`Self`、`super`、`crate` 没有原始形式，这样的项要写 `@rust`。

**运算符名**

- 照一般的规则：
  - 带模块写 `num.+`；
  - 重新定义别的模块的运算符写 `(def (m.+. a b) ...)`；
  - 程序不能定义自己的 `>`：那要有程序对 `>` 的声明，而 `num` 的也看得见，就是错误 `> is declared infix twice here: ...`。所以不带模块的运算符名不会有歧义。
- 同一个模块可以有同名的一个中缀函数和一个前缀函数（`@prefix`，《[函数定义](functions_cn.md#def)》 第 1 节）。它们是两个函数；宿主登记前缀的那个的代码时写 `@prefix M.SYM`。

**声明项**

- `tenon repl` 的 `:browse M` 按源的次序列出模块 `M` 的声明项（《[交互式会话](repl_cn.md#commands)》 第 2 节）。

**报错**

- `extern declarations are only read from the sources the language and the host register`
- `extern @prefix !: ! is no Rust name: write @rust PATH`
- `extern self: self is a Rust keyword with no raw form r#self: write @rust PATH`（外部类型是 `foreign Self: ...`）

</details>
