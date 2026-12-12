# 名字和模块

名字的种类、模块和全名、`import` 和打开、名字解析、在别的模块里定义名字，以及名字怎样打印。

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
- 内置函数带什么参数、给出什么，由它的 `extern` 声明的签名决定，声明在各模块登记的源里（第 2 节；《[语言的模块](std_cn.md#declarations)》 第 1 节）。一个值怎样交给它，由接点的规则决定（《[求值](evaluation_cn.md#junctions)》 第 3 节）。
- `def` 定义的函数的签名由函数体推出（《[函数定义](functions_cn.md)》）。

**操作数**

- 操作数照运算符的函数的参数的类型读（《[函数定义](functions_cn.md#params)》 第 2 节）：
  - 值参数的实参是全局变量、值变量和值参数、调用（包括 `def` 的）、括号里的管线、字面量、函数变量和函数参数（由上一步的输出填入最后一个参数）；
  - `&&`、`||` 后面的操作数是函数参数的实参：一步，读所在这一步的值。
- 类型由检查给：`==`、`<`、`+ - * /` 两边是同一类型的值，要那个类型有 `eq`、`ord`、`arith`；`!`、`&&`、`||` 要 `num`。

**作用域和重名**

- 函数不建作用域。例外是调用是一次运行的函数（不带 `@inline` 的 `def`，《[函数定义](functions_cn.md#inline)》 第 4 节），和宿主的代码开了作用域的内置函数（《[变量与作用域](variables_cn.md#global-scope)》 第 1 节）。
- 重名的规则没有例外：一个函数的开关是另一个名字的变量（《[变量与作用域](variables_cn.md#switches)》 第 4 节）。

</details>

<a id="modules"></a>
## 2. 模块和全名

每个函数、每个全局变量属于一个**模块**，全名是 `模块.名字`：`list.index`、`opt.some`、`num.inf`、`io.print`。

- 只有一层，没有子模块。
- 模块名和函数名、变量名、类型名分开：`num` 既是类型也是模块，`list.filter` 是模块 `list` 的函数。
- 类型定义的名字也属于定义它的模块，按同样的规则查找和打印，但和函数、变量的名字分开（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）。
- 类型定义的标签是它的模块的函数。

| 模块 | 成员 | 由谁登记 |
|---|---|---|
| `opt` | 类型定义 `(type @written "_?" @rust Option @default else (opt a) <none \| some: a>)`（`X?` 是它的写法，`@default` 见《[和类型、case 和类型定义](sums_cn.md#default)》 第 7 节）和它的标签 `none`、`some`，`@inline` 定义 `else` | 语言（`tenon-std/src/opt.tn`，语言的源里第一个读） |
| `list` | 外部类型 `array`（`[X]` 是它的写法），`filter`、`any`、`all`、`empty`、`index`、`distinct`、`map`、`flat_map`、`filter_map`、`one`、`concat` | 语言（`tenon-std/src/list.tn`） |
| `pipe` | `id`、`union`、`first`、`if`、`same` | 语言（`tenon-std/src/pipe.tn`） |
| `num` | 外部类型 `num`、`f64`、`u8`、`u16`、`u32`、`i8`、`i16`、`i32`、`i64`、`f32` 和数的字面量项，trait `eq`、`ord`、`arith` 和它们的方法 `==`、`<`、`<=`、`+ - * /`、前缀的 `-`，trait `number`，`@inline` 定义 `!= > >= && \|\|`，`extern` `inf`、`nan`、`!`、以数类型命名的转换（`num`、`u8`、……、`f32`）和带后缀的字面量的转换（`u8_literal` 等），运算符的声明项（运算符只写成中缀或前缀，不按名字调用；带模块写 `a num.+ b`） | 语言（`tenon-std/src/num.tn`） |
| `io` | 外部类型 `text` 和字符串的字面量项及其转换 `of_literal`，`print`、`assert`，trait `show` 和它的方法 `show` | 语言（`tenon-std/src/io.tn`） |
| `time` | `clock` | 语言（`tenon-std/src/time.tn`） |
| `f64` | `round`、`floor`、`ceil` | 语言（`tenon-std/src/f64.tn`）；不是每个程序都打开，由 `import` 读入 |
| 宿主的模块 | 宿主登记的源声明、定义的 | 宿主（登记成每个程序都打开的，或由 `import` 读入，《[程序](program_cn.md#library)》 第 2 节） |

<a id="import"></a>
## 3. import、源和模块，打开

`import` 把另一个源作为模块读入，模块名由 import 给出；打开决定不带模块时看得见谁的名字。

- `(import NAME "PATH")` 把文件 `PATH` 读入成模块 `NAME`；`(import NAME)` 读入宿主登记为 `NAME` 的源。import 只能写在顶层，解析时处理，不是运行时的函数。`PATH` 按导入它的文件所在的目录找（调用方给的文本按当前目录）。
- 被导入的源的各项在导入的位置读入：定义照常登记，顶层语句在那里执行一次（第 3.1 节）。同一个程序里一个源只导入一次；再写这个 import 只是在这里也打开它。
- import 读入并打开它；带 `@qualified`（`(import @qualified NAME "PATH")`、`(import @qualified NAME)`）只读入，之后它的名字写全名。
- 一个源就是一个模块，模块名由定义它的语句决定，从不由文件名决定：文件的模块名由 import 给出（`(import foo "lib/bar.tn")` 是模块 `foo`）；登记的源的名字是登记给的；运行的程序是模块 `program`。
- 每个程序打开 `opt`、`list`、`pipe`、`num`、`io`、`time` 和宿主声明每个程序都打开的模块，它们不经 `import`。
- 打开只对写 `import` 的那个源有效：导入的文件打开的模块，导入它的程序看不到。
- 一个模块的接点从它自己的、每个程序都打开的模块的、它读入的模块的定义里选，不用读入它的程序的。

<details>
<summary>例子</summary>

同一个目录里有 `m.tn`：

```
# m.tn
keep = 2
(def (step n:num) n * keep)
(def (twice n:num) (step n))
(print "m runs")
```

```
(import m "m.tn")
(import m "m.tn")
(print (twice 3))       # m runs，然后 6：第二个 import 只是再打开 m
```

```
(import @qualified m "m.tn")
(print (m.twice 3))     # m runs，然后 6
```

这里写 `(print (twice 3))` 是错误 `unknown name twice; twice is not opened: write m.twice`。

</details>

<details>
<summary>细节</summary>

**`import`**

- 目录里没有这个文件，或者没有源登记为这个名字，都报错。
- 被导入文件的顶层语句自成一条序列（第 3.1 节）。
- 语言的模块和宿主登记成每个程序都打开的模块不经 `import`：每个程序都打开。

**库的源**

- 带 `(crate ...)` 或 `(rust ...)` 项的文件是一个库的源（《[语言的模块](std_cn.md#crates)》 第 1 节），能写 `extern`、`foreign`、`(rust ...)`、`(crate ...)`。
- 怎样写、怎样用见《[用 Rust 库：tenonc](tenonc_cn.md)》。
- 它要先登记才能导入：`import` 读到的文件是某个登记的源读自的文件时，按那个登记的源读（这些项由登记表读，程序跳过）。
- `tenonc build` 和 `tenonc` 先找出程序（经它导入的文件）导入的所有库的源，每个按导入它的 import 给的名字登记成一个只有声明的库，再读程序（《[宿主怎样登记](host_cn.md#tenonc-build)》 第 10.1 节）。
- 进程里要用 `tenonc tenon` 构建的、登记了这些库的 `tenon`（《[宿主怎样登记](host_cn.md#tenonc-tenon)》 第 10.1 节）；Python 模块还不能。

**源和模块**

- 文件里不写模块声明。
- import 给的名字是名字的一段，不带 `.`；文件自己的名字不必是名字（`(import lib "my-lib.tn")`）。
- 登记的源的模块名是登记名；导入某个登记的源读自的文件，给的名字就是这个登记名。
- 一个名字对应一个源，一个源对应一个名字：两个文件、一个文件和一个登记的源、一个文件和程序，都不能用同一个模块名，同一个文件也不按两个名字导入。这对整个程序都成立：别的模块导入的文件，要按那个模块给的名字导入。
- 运行的程序是模块 `program`，不管文件叫什么：`prog.tn` 和 `list.tn` 定义的都是 `program.f`，`list.tn` 不是第二个模块 `list`。调用方直接给的源文本也是模块 `program`。

**打开**

- std 的 `f64` 不打开，要 `import`（《[语言的模块](std_cn.md#f64)》 第 8 节）。
- 所以 `none`、`some` 在每个程序里看得见：程序自己定义的 `none`（`(def (none) 3)`）是第二个，之后不带模块写 `none` 有歧义。
- 要用导入的文件打开的模块，就自己导入，同一个文件只读一次。
- 登记的源只打开它自己的库和在它之前装的库打开的模块，从不打开在它之后装的库（宿主）的或程序打开的。所以宿主打开一个声明了 `a`（外部类型、类型定义或 trait）的模块，std 的 `a` 仍是类型变量。程序按文件导入的源打开每个程序都打开的模块。

**接点和转换看读入，不看打开**

- 模块 `M` 里的接点处只用这些 `@junction`、`@convert` 定义：
  - `M` 自己的；
  - 每个程序都打开的模块的；
  - `M` 读入的模块的（`import` 的，`@qualified` 的也算，连同它们再读入的）。
- 不用读入 `M` 的模块的。所以一个模块的接点在读入它时就选定，读入它的程序再写什么接点都不变。
- 程序的接点定义只在程序自己的语句和函数体里起作用。
- `@inline` 的函数体展开在调用处，接点照调用所在的模块选。
- 按全名重新定义别的模块的函数时（第 5 节），新的函数体照写它的模块选（《[求值](evaluation_cn.md#junctions)》 第 3 节）。

**报错**

- `import cycle: a.tn -> b.tn -> a.tn`（列出环上的文件）
- `import regexp "regexp.tn": it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it`：没有登记就导入一个库的源
- `import "m.tn": an import names the module it reads: (import NAME "m.tn")`
- `import a.b: a.b is not a module name`
- `import m "nowhere.tn": no file nowhere.tn`
- `import nosuch: no source is registered as nosuch; a file is imported as (import nosuch "PATH")`
- `import list: every program opens list`
- `module foo is read from a/foo.tn and from b/foo.tn`：两个不同的源用同一个模块名（登记的源写它的名字：`module f64 is read from f64 and from sub/f64.tn`；程序：`module program is read from the program and from m.tn`）
- `module n is read from m.tn, which is module m`：同一个文件用两个名字
- `import p "plain.tn": the file is the source registered as plain`：登记的源的文件用了别的名字
- `none is ambiguous: program.none and opt.none are both visible; write one of them`

</details>

<a id="module-statements"></a>
### 3.1 导入的模块里的语句

被导入的模块的顶层语句是**它自己的一条序列**，不接进导入它的程序的序列。

- 在导入的位置、按写下的顺序执行一次；同一个程序里再导入不再执行。
- `print` 照常写出，`assert` 照常检查，全局变量照常定义和赋值，和别的语句一样在这时发生。
- 序列开头没有上一步的输出，同程序的开头（《[求值](evaluation_cn.md#top-level)》 第 6 节）；它的语句给出的值不交给导入它的程序。
- `(import ...)` 像赋值一样是没有值的一步：收到的值原样传下（《[求值](evaluation_cn.md#passing)》 第 2 节）。
  ```
  7
  (import m "m.tn")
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

- 只有 `(import m "m.tn")` 的程序没有值。

**警告**

关于这条序列的警告是这个模块的，不看导入它的程序写了什么（《[检查与警告](errors_cn.md#pipeline-warnings)》 第 3.2 节）：

- `module m: 2 does not read the previous step's output, which is dropped`：一步丢掉了值。
- `module m: 5 gives a value nobody reads`：序列最后给出、之后没有一步读的值。之后只有不读它的 `print`、`assert`、赋值时也报；这些没有值的步骤自己不报。
- 导入的模块定义了却没人读的全局变量和没用到的 `def` 不警告：它们是给导入它的程序用的（《[检查与警告](errors_cn.md#library-warnings)》 第 3.1 节）。

**报错**

- `m.tn: add gives num->num->num here, where double takes n:num (module m starts with no previous output)`

</details>

<a id="lookup"></a>
## 4. 名字解析：不带模块的名字和全名

不带模块的名字在所有看得见的模块里找；全名只在它自己的模块里找。

- 不带模块的名字在本模块和打开的模块里找；本模块不优先。
- 只有一个模块有它就是它。有几个就报错，要写全名。冲突在用到时才报；打开两个有同名成员的模块没有错。
- 全名 `M.n` 只在 `M` 里找。`M` 要已读入，不用打开。
- 参数、局部变量这些局部名字不能和看得见的全局名字同名，所以也不会和它们冲突。

<details>
<summary>例子</summary>

用第 3 节的 `m.tn`：

```
(import m "m.tn")
(def (twice n:num) n + n)
(print (twice 3))       # error: twice is ambiguous: program.twice and m.twice are both visible; write one of them
```

（改写成 `(print (program.twice 3) (m.twice 3))` 时写出 `m runs`，然后 `6 6`。）

</details>

<details>
<summary>细节</summary>

- 局部名字不能带 `.`。

**报错**

- `index is ambiguous: program.index and list.index are both visible; write one of them`：程序定义了自己的 `index`，又不带模块写 `index`
- `a local name has no '.': a.b`
- `no module lst; did you mean list?`；`list has no indx; did you mean list.index?`
- `unknown name step; step is not opened: write m.step`：读入了、没打开的模块（`@qualified` 导入的，或别的模块导入的）里有这个名字
- `unknown name NAME; NAME is M.NAME, which this program does not import: (import M)`：宿主登记、程序没有导入的模块里有这个名字

</details>

<a id="define-in-module"></a>
## 5. 定义和重新定义别的模块的名字

不带模块的定义总是本模块的；写全名可以重新定义别的模块的名字。

- 不带模块的 `(def (n) ...)`、`n = VALUE` 总是定义**本模块**的 `n`，即使打开的模块里也有 `n`。那样两个都在，之后不带模块写 `n` 有歧义。
- 本模块已有 `n` 时是重新定义它（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节、《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节）。
- 重新定义别的模块的名字要写全名。导入 `m.tn`（定义了 `keep` 和 `(def (step n:num) ...)`）的程序写：
  ```
  (def (m.step n:num) n * m.keep)
  m.keep = 5
  ```
- 规则和本模块里的重新定义相同。别的模块里没有的名字不能这样新建。

<details>
<summary>例子</summary>

用第 3 节的 `m.tn`：

```
(import m "m.tn")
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
  - 晚绑定：那个模块里的调用也取新的定义。
- 内置函数不能重新定义，写全名也不能。不带模块时，和内置函数同名的 `def`、全局变量是本模块的名字（第 4 节）；参数和局部变量不能用这个名字。语言的词（`def`、`case`、`type` 等）不是名字（《[词法和语法](syntax_cn.md#lexical)》 第 1 节）。

**报错**

- `list has no foo: a program defines new names only in its own module`
- `def (list.index i l): list.index is a built-in function`：重新定义内置函数
- `def (case): case is a word of the language`：语言的词作名字

</details>

<a id="printing-names"></a>
## 6. 打印名字

**打印**用读得回同一个东西的最短写法。

- 名字的模块看得见、别的看得见的模块又没有这个名字时写短名，否则写全名。所以写 `index`，程序定义了自己的 `index` 时写 `list.index`、`program.index`。
- 类型定义的名字同样：只有类型定义的模块看得见（本模块或打开的模块）、别的看得见的模块又没有同名的类型定义时写短名，否则写全名。程序从没读入的模块的类型（打开的模块的 `extern` 可能给出，`signs.sign`），只由 `@qualified` 或别的模块读入的模块的类型，也是这样。外部类型的名字也照这条规则，类型定义、trait 和外部类型一起算：`tally`，toy 由 `@qualified` 读入时写 `toy.tally`，程序定义了自己的 `num` 时写 `program.num`、`num.num`。不在任何程序里时（不读程序的工具的消息），类型名都写短名。
- 运算符名同样：`a + b`，`ops` 是用 `@qualified` 读入的时候 `a ops.<+> b`。
- 运算符的调用照打印处看得见的声明加括号（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。
- 定义的头部照定义的规则：不是本模块的写全名（`(def (m.step n) ...)`）。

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
