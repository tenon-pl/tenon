# Tenon

Tenon 这门语言的参考：程序、名字和模块、数据模型、语法、求值、变量与作用域、函数定义、元组、和类型、trait、表达式、静态检查、标准库（std）的函数。

另见：宿主一侧（Rust 的登记和运行接口）见《[宿主怎样登记](host_cn.md)》；只写 Tenon 调用 Rust 库见《[用 Rust 库：tenonc](tenonc_cn.md)》；Python 一侧见《[Python 绑定](python_cn.md)》；npm 包见《[在 JavaScript 里用 Tenon](web_cn.md)》。

**语言一览**

- 程序是一段源文本，从上到下执行一次。
- 一步拿到一个值，给出一个值；`|>` 把它交给下一步。
- 函数只有参数；少写的最后一个参数由上一步的输出填入。
- 一步原样收下前一步的值；别的交法由程序或库写的接点定义给出。
- 列表、`X?`、数、浮点数、文本、映射、比较和算术、打印由标准库 **std** 给出，它的模块是 `std.opt`、`std.list`、`std.pipe`、`std.flow`、`std.num`、`std.io`、`std.result`、`std.f64`、`std.text`、`std.dict`。核心不认识其中任何一样：std 是一个库，宿主同自己的库一起装上（[哪些是核心，哪些是 std](#core-and-std)）。
- 用这门语言的宿主登记自己的库（内置函数、外部类型、模块）。

**这些文档怎样组织**

- 按主题分文件（第 1 节）。
- 每条规则只写在一处：主题索引（第 3 节）给出每个主题所在的文件和节，别处用到它时写一行并链过去。
- 每份文档有英文版 `NAME.md`（如 [README.md](README.md)）。
- 例子是一块块的项，每项的结果写在注释里：`# 值`、`# 写出 输出，给出 值`、`# 错误：消息`（`...` 代表任意文字），需要说明时后面接 `：` 和说明。每块在页面的准备块（标为 setup，在页首附近）之后作为一个新的 `tenon repl` 会话运行（《[交互式会话](repl_cn.md)》），所以一项出错不妨碍后面的项；《[例子](examples_cn.md)》里的完整程序和 `tenon FILE.tn` 一样运行。不是要运行的 Tenon 的块（语法、命令、片段）标为 `text`。测试 `tenon-web/tests/doc_runs.rs` 运行每个例子，检查它的注释。
- 在文档的网站上，每个 Tenon 代码块都可以在浏览器里修改、运行，每项写出的和 `tenon repl` 写的一样，完整的程序和 `tenon` 写的一样，导入自己的文件的程序除外；网站的 REPL 页是一个 `tenon repl` 会话，没有用文件、给项计时和结束会话的命令（《[交互式会话](repl_cn.md)》）。运行它们的是 crate `tenon-web`，即 npm 包 `tenon-lang`（《[在 JavaScript 里用 Tenon](web_cn.md)》）。

<a id="files"></a>
## 1. 文件

每个文件讲一个主题。

| 文件 | 内容 |
|---|---|
| [例子](examples_cn.md) | 按任务排的完整程序：列表、`X?`、和类型、记录、元组、模式、递归、函数值、trait、设定、模块；程序自己的接点、在第一个错误处停下、对象、运算符、泛型的树、表达式求值、状态机；在 Rust 和 Python 里运行 |
| [程序](program_cn.md) | 程序和顶层项；一个源文本里一个名字只定义一次；程序的库、序言和宿主；运行和运行的设定；命令 `tenon`、它的参数和退出状态 |
| [词法和语法](syntax_cn.md) | 词法（名字、符号串、数、字符串、注释、记号）；一行一项；文法；类型的写法；三层和运算符表达式；调用还是分组、保留字、参数个数；运算符的声明 |
| [名字和模块](modules_cn.md) | 名字的种类（变量和函数）；模块和全名；`import`、`@qualified` 和打开；导入的模块里的语句；名字解析和歧义；重新定义别的模块的名字；名字的打印；只有登记的源能写的项，运算符名和声明 |
| [值、类型和管线](pipeline_cn.md) | 值和类型；列表 `[X]`；`X?`；外部类型（`@written`、类型参数）；字面量的类型；相等和打印；管线和赋值的语义 |
| [求值](evaluation_cn.md) | 求值的模型；缺的参数；步骤之间传值；接点的规则（`@junction`、`@convert` 的选法）；单独写的函数名；运算符表达式读什么；顶层；元组的传递；部分应用；完整例子 |
| [变量与作用域](variables_cn.md) | 全局变量的作用域（动态）、值、时间、开关；局部变量（值变量、函数变量、明确赋值）；赋值的右边；顶层定义全局变量；写名字的类型 |
| [函数定义](functions_cn.md) | `def`；值参数和函数参数、推断和推广；调用和闭包；一次运行和 `@inline`；返回类型；重新定义、先调用后定义、递归、自尾调用；函数类型和函数值；`@junction`、`@convert` 的定义 |
| [元组](tuples_cn.md) | 元组的写法和类型、读取、拆开绑定、作参数和结果、打印 |
| [和类型、case 和类型定义](sums_cn.md) | 和类型；类型定义（`@derive`、`@written`、`@rust`、递归类型）；标签和构造子；`case`；类型检查；值；`@default` |
| [trait 和实现](traits_cn.md) | `trait`、`impl`、约束 `where`、歧义、`@pure` 方法、检查时的错误、std 的 `eq`、`ord`、`plus`、`arith`、`show`、`@derive` |
| [表达式](expressions_cn.md) | 运算符表达式；算术、比较和逻辑；数值函数（`else`、`same`、`any`、`all`）；括号里的管线 |
| [检查与警告](errors_cn.md) | 全部检查错误的目录、运行时失败、警告 |
| [标准库](std_cn.md) | 内置函数的声明和实现、外部类型的声明；std 的模块 `std.opt`、`std.list`、`std.pipe`、`std.flow`、`std.num`、`std.io`、`std.result`、`std.f64`、`std.text`、`std.dict` 的函数、trait 和实现 |
| [交互式会话](repl_cn.md) | `tenon repl`：逐项增长的程序、只检查新的项、重新定义、出错回退、警告、值的写法；命令；续行、行编辑、Ctrl-C |
| [用 Rust 库：tenonc](tenonc_cn.md) | 只写 `.tn` 调用不认识 Tenon 的 Rust 库：库的源、`(crate ...)`、`@rust`、方法和泛型函数的路径；Tenon 类型和 Rust 参数、结果的形状；库的类型（存在 `Rc` 里，最后一次用到时取出）；标 `@closure`、`@mut` 或 `@rust TYPE` 的参数；嵌套的值和 trait 对象（`&dyn Display`、`&dyn Debug`、`Box<dyn Trait>`）；接不上的声明；借 `PartialEq`、`Display`、`Debug`；`tenonc build`、`tenonc tenon`、`tenonc python`；不支持的签名 |
| [宿主怎样登记](host_cn.md) | Rust 一侧：`Library` 的登记、`install`、有类型的宿主函数（`typed!`、`Cx`、`Step`、`Fun`）、外部值、运行入口、命令 `tenon` 的 `shell::main`；编译成 Rust（`tenon-rust`、`tenonc`、`build.rs` 的写法、生成的代码） |
| [Python 绑定](python_cn.md) | crate `tenon-py`：模块 `tenon`、宿主的模块；`run`、`check`、`Program`、`Session`；值和 Python 的值的转换；警告、输出口 |
| [在 JavaScript 里用 Tenon](web_cn.md) | npm 包 `tenon-lang`（crate `tenon-web`）：安装和构建；`load`、`run`、`repl`、`session`；`loadWorker`、`stop`、`terminate`；`TenonError`、`TenonStopped`；和命令 `tenon` 的不同 |

<a id="overview"></a>
## 2. 名字、值和函数

语言里的名字只有变量和函数两类，值也只有几种。

<a id="core-and-std"></a>
### 哪些是核心，哪些是 std

**核心**是语言本身：它的语法，以及求值、类型和检查的规则。它不认识任何具体的类型、函数或运算符。这些由**标准库** std 给出，用的登记方式和任何宿主一样；宿主也可以不装 std，换成别的库。

| | 核心 | std |
|---|---|---|
| 类型 | 元组、和类型、函数类型 | 数的各类型、`text`、列表 `[X]`、`X?` |
| 流程 | `\|>` 和填入最后一个参数、`case`、赋值、调用和递归 | `if`、`else`、`&&`、`\|\|`：都是普通的函数 |
| 定义 | `def`、`type`、`trait`、`impl`、`@derive`、`import`、字段 | — |
| 值怎样交下去 | 怎样选出 `@junction`、`@convert` | `std.flow` 的 `apply`，把值原样交下去；别的由程序或库自己写 |
| 运算符 | 怎样声明、分组和调用 | 每一个运算符：`+`、`==`、`<`、`!`…… |
| 字面量 | 数、字符串、`[...]`、`{...}` 怎样读 | 它们是什么类型；`{...}` 没有 |
| trait | 元组的和 `@derive` 给的 `eq`、`ord`、`show`，经由库为此标出的 trait | `eq`、`ord`、`plus`、`arith`、`show` 和它们的实现 |
| 函数 | 没有 | `print`、`assert`、`map`、`filter`、`index`…… |

- std 的东西有名字可查：`tenon repl` 里 `:i if` 写出 `if is a built-in function of module std.num`。`case`、`def` 则是语法里的词（《[词法和语法](syntax_cn.md#grammar)》 第 3 节）。
- std 声明的东西见《[标准库（std）](std_cn.md)》；各篇文档的例子都用到它。

### 名字和值

**名字**

- **变量**：《[变量与作用域](variables_cn.md)》。
- **函数**：std 的模块的内置函数见《[名字和模块](modules_cn.md#modules)》 第 2 节、《[表达式](expressions_cn.md#numeric-functions)》 第 3 节，用户定义的见《[函数定义](functions_cn.md)》。

**值**（《[值、类型和管线](pipeline_cn.md#values)》 第 1 节）

值是数、文本、函数值，或下面几种之一：

| 值 | 是什么 |
|---|---|
| **列表** `[X]` | 一种类型的值的有序序列，不去重，第一个元素在前；写作 `[1, 2]`，空列表是 `[]` 或值 `empty`；模块 `std.list` 的外部类型 `(array X)` 的写法 |
| **外部值** | std 或宿主登记的外部类型的值 |
| `X?` | `X` 的一个值或 none；模块 `std.opt` 的类型定义 `(opt X)` |
| **元组** | 固定个数的值，各位置类型可以不同（《[元组](tuples_cn.md)》） |
| **和类型**的值 | 几个标签之一，可以带一个值；由类型定义的构造子造出、`case` 拆开（《[和类型、case 和类型定义](sums_cn.md)》） |

**函数**

- 函数只有参数；调用少写最后一个参数时由上一步的输出填入（《[求值](evaluation_cn.md#model)》 第 0、1 节）。
- 函数返回它的签名写的类型的一个值，也可以没有返回值（`print`、`assert`）。
- 核心函数的签名带类型变量：`(list.filter c:a->num l:[a]) [a]`。
- `def` 的签名由函数体推出，可以是多态的（《[函数定义](functions_cn.md#params)》 第 2 节）。

<a id="topics"></a>
## 3. 主题索引

每个主题写在哪个文件、哪一节。

| 主题 | 在哪里 |
|---|---|
| 完整的程序，一个任务一个 | [examples_cn.md](examples_cn.md) |
| 程序、顶层项、语句 | [program_cn.md #program](program_cn.md#program) |
| 程序的库、序言、宿主 | [program_cn.md #library](program_cn.md#library) |
| 运行、运行的设定、递归层数 | [program_cn.md #run-api](program_cn.md#run-api) |
| 命令 `tenon`：参数、输出、退出状态 | [program_cn.md #command](program_cn.md#command) |
| 交互式会话 `tenon repl`、逐项增长、出错回退 | [repl_cn.md #session](repl_cn.md#session) |
| 会话的命令 `:t :i :browse :load :reload :show :save :replay :set :{ :} :q :quit :help` | [repl_cn.md #commands](repl_cn.md#commands) |
| 会话的输入、续行、行编辑、Ctrl-C | [repl_cn.md #input](repl_cn.md#input) |
| Python 绑定：模块 `tenon`、`run`、`check`、`Program`、`Error` | [python_cn.md #api](python_cn.md#api) |
| 值和 Python 的值的转换、`Tagged`、`Foreign`、`Function` | [python_cn.md #values](python_cn.md#values) |
| Python 里的 `Session` | [python_cn.md #session](python_cn.md#session) |
| 宿主自己的 Python 模块 | [python_cn.md #host-module](python_cn.md#host-module) |
| Python 模块的类型存根、`maturin generate-stubs` | [python_cn.md #stubs](python_cn.md#stubs) |
| npm 包 `tenon-lang`：安装、用 `scripts/npm-package.py` 构建 | [web_cn.md #install](web_cn.md#install) |
| JavaScript：`load`、`run`、`repl`、`session`、`Repl` | [web_cn.md #api](web_cn.md#api) |
| 在 worker 里的 JavaScript：`loadWorker`、`stop`、`terminate` | [web_cn.md #worker](web_cn.md#worker) |
| JavaScript 的错误：`TenonError`、`TenonStopped`、trap 之后的新实例 | [web_cn.md #errors](web_cn.md#errors) |
| 包和网站与命令 `tenon` 的不同：没有文件、拒绝的命令、500 层 | [web_cn.md #differences](web_cn.md#differences) |
| 程序的值、顶层的序列、开头没有上一步的输出 | [evaluation_cn.md #top-level](evaluation_cn.md#top-level) |
| 词法：名字、全名的写法、符号串和运算符名、数、字符串（`"..."`、`"""..."""`）、注释、记号 | [syntax_cn.md #lexical](syntax_cn.md#lexical) |
| 一行一项、跨行、`;` | [syntax_cn.md #lines](syntax_cn.md#lines) |
| 文法 | [syntax_cn.md #grammar](syntax_cn.md#grammar) |
| 类型的写法、类型变量、`unknown type` | [syntax_cn.md #types](syntax_cn.md#types) |
| 写法 `@written`（`[X]`、`X?`）、模式、读和打印、安装时的报错 | [syntax_cn.md #types](syntax_cn.md#types) |
| 三层、中缀和前缀、优先级、结合 | [syntax_cn.md #precedence](syntax_cn.md#precedence) |
| 调用还是分组、保留字、参数个数的报错 | [syntax_cn.md #call-or-group](syntax_cn.md#call-or-group) |
| 名字的种类（变量、函数）、名字不重复 | [modules_cn.md #names](modules_cn.md#names) |
| 模块、全名、各模块的成员 | [modules_cn.md #modules](modules_cn.md#modules) |
| `import`、`@qualified`、打开、模块名和文件路径 | [modules_cn.md #import](modules_cn.md#import) |
| 导入的模块里的语句 | [modules_cn.md #module-statements](modules_cn.md#module-statements) |
| 名字解析、歧义（`is ambiguous`） | [modules_cn.md #lookup](modules_cn.md#lookup) |
| 几个打开的模块里的同名函数，由类型选（`fits none`、`do not tell which`） | [evaluation_cn.md #by-types](evaluation_cn.md#by-types) |
| 一个源文本里一个名字只定义一次 | [program_cn.md #define-once](program_cn.md#define-once) |
| 重新定义别的模块的名字（`M.NAME`） | [modules_cn.md #define-in-module](modules_cn.md#define-in-module) |
| 名字的打印（最短写法） | [modules_cn.md #printing-names](modules_cn.md#printing-names) |
| `extern`、`foreign` 只在登记的源；运算符名作名字 | [modules_cn.md #registered-only](modules_cn.md#registered-only) |
| 运算符的声明 `(infix ...)`、`(prefix ...)`，写到之后才生效 | [syntax_cn.md #fixity](syntax_cn.md#fixity) |
| 哪些是核心，哪些是 std | [第 2 节](#core-and-std) |
| 值和类型 | [pipeline_cn.md #values](pipeline_cn.md#values) |
| 列表 `[X]`、`[a, b]`、`empty` | [pipeline_cn.md #lists](pipeline_cn.md#lists) |
| `X?`、`none`、`some`、`X??` | [pipeline_cn.md #opt](pipeline_cn.md#opt) |
| 外部类型、载体、`@written`、类型参数 | [pipeline_cn.md #foreign](pipeline_cn.md#foreign) |
| 数、字符串和括号字面量、后缀、字面量的负号、`(literal ...)` 的绑定、`@literal` 参数 | [syntax_cn.md #literals](syntax_cn.md#literals) |
| 相等、打印 | [pipeline_cn.md #equality-printing](pipeline_cn.md#equality-printing) |
| 管线、赋值的语义（`let`） | [pipeline_cn.md #pipeline](pipeline_cn.md#pipeline) |
| 求值的模型、函数名就是调用、纯的表达式 | [evaluation_cn.md #model](evaluation_cn.md#model) |
| 缺的参数、上一步的输出、写出的最后一个参数 | [evaluation_cn.md #missing-args](evaluation_cn.md#missing-args) |
| 步骤之间传值、没有值的步骤、丢掉前一步的值 | [evaluation_cn.md #passing](evaluation_cn.md#passing) |
| 接点、`@junction`、接点的三条原则 | [evaluation_cn.md #junctions](evaluation_cn.md#junctions) |
| 接点处、缺几个参数要一个元组 | [evaluation_cn.md #junction-site](evaluation_cn.md#junction-site) |
| 选接点、最具体、例子用的接点 | [evaluation_cn.md #choosing](evaluation_cn.md#choosing) |
| `@convert`、`X?` 给要 `X` 的地方 | [evaluation_cn.md #convert](evaluation_cn.md#convert) |
| 读值的表达式 | [evaluation_cn.md #reading-expressions](evaluation_cn.md#reading-expressions) |
| 等还没定的类型 | [evaluation_cn.md #pending-types](evaluation_cn.md#pending-types) |
| 单独写的函数名：函数值还是调用、`print` 的参数 | [evaluation_cn.md #bare-names](evaluation_cn.md#bare-names) |
| 函数类型参数里的一步、`&&`、`\|\|` 短路 | [evaluation_cn.md #operator-reading](evaluation_cn.md#operator-reading) |
| 元组在步骤之间 | [evaluation_cn.md #tuples](evaluation_cn.md#tuples) |
| 部分应用、`TYPE...` | [evaluation_cn.md #partial](evaluation_cn.md#partial) |
| 全局变量、作用域、动态作用域 | [variables_cn.md #global-scope](variables_cn.md#global-scope) |
| 数、真假、上限 | [variables_cn.md #global-values](variables_cn.md#global-values) |
| 时间、时钟、截止时刻 | [variables_cn.md #time](variables_cn.md#time) |
| 开关 | [variables_cn.md #switches](variables_cn.md#switches) |
| 局部变量、值变量、函数变量、明确赋值 | [variables_cn.md #locals](variables_cn.md#locals) |
| 赋值的右边 | [variables_cn.md #assignment-rhs](variables_cn.md#assignment-rhs) |
| 顶层定义全局变量、由之后的源文本替换、定义次序 | [variables_cn.md #top-level-definitions](variables_cn.md#top-level-definitions) |
| 程序绑定的名字的类型，`NAME:TYPE` | [variables_cn.md #typed-names](variables_cn.md#typed-names) |
| `def`、函数体、没有结果的函数、最后一个参数 | [functions_cn.md #def](functions_cn.md#def) |
| 值参数 | [functions_cn.md #value-params](functions_cn.md#value-params) |
| 函数参数 | [functions_cn.md #function-params](functions_cn.md#function-params) |
| 没写类型的参数、推断、推广、多态 | [functions_cn.md #untyped-params](functions_cn.md#untyped-params) |
| 调用、闭包 | [functions_cn.md #calls-closures](functions_cn.md#calls-closures) |
| `@inline` | [functions_cn.md #inline](functions_cn.md#inline) |
| 返回类型 | [functions_cn.md #result-type](functions_cn.md#result-type) |
| 重新定义 `def`、先调用后定义、递归、递归层数、自尾调用 | [functions_cn.md #redefinition-recursion](functions_cn.md#redefinition-recursion) |
| 函数类型、函数值、函数变量 | [functions_cn.md #function-values](functions_cn.md#function-values) |
| `@junction`、`@convert` 的定义和重叠 | [functions_cn.md #junction-defs](functions_cn.md#junction-defs) |
| 把接点给别的模块用、`@export` | [modules_cn.md #import](modules_cn.md#import) |
| 元组的写法和类型 | [tuples_cn.md #syntax](tuples_cn.md#syntax) |
| 拆开绑定 `(a, b) = t` | [tuples_cn.md #binding](tuples_cn.md#binding) |
| 和类型 `(type NAME <a \| b: T>)`、它们的比较 | [sums_cn.md #sum-types](sums_cn.md#sum-types) |
| 类型定义 `type`、`@derive`、`@written`、`@rust Option`、`@rust Result`、递归类型 | [sums_cn.md #type-definitions](sums_cn.md#type-definitions) |
| 标签、构造子 | [sums_cn.md #tags](sums_cn.md#tags) |
| `case`、模式里的模式、拆元组 | [sums_cn.md #case](sums_cn.md#case) |
| `@default`、`else` | [sums_cn.md #default](sums_cn.md#default) |
| 字段：给标签带的值写名字，取字段 `.FIELD`，换字段 `(.FIELD = VALUE)` | [sums_cn.md #fields](sums_cn.md#fields) |
| `trait` | [traits_cn.md #trait](traits_cn.md#trait) |
| `impl`、实现的一致性 | [traits_cn.md #impl](traits_cn.md#impl) |
| 约束 `where` | [traits_cn.md #constraints](traits_cn.md#constraints) |
| 实现的歧义 | [traits_cn.md #when](traits_cn.md#when) |
| `@pure` 的方法 | [traits_cn.md #pure](traits_cn.md#pure) |
| `eq`、`ord`、`plus`、`arith`、`show`、函数值不能写出 | [traits_cn.md #builtin-traits](traits_cn.md#builtin-traits) |
| `@derive` | [traits_cn.md #derive](traits_cn.md#derive) |
| 运算符、运算符表达式 | [expressions_cn.md #operators](expressions_cn.md#operators) |
| 算术（回绕）、除以 0、比较、逻辑 | [expressions_cn.md #arithmetic](expressions_cn.md#arithmetic) |
| 数值函数、`else`、`same`、`any`、`all`、空列表 | [expressions_cn.md #numeric-functions](expressions_cn.md#numeric-functions) |
| 括号里的管线 | [expressions_cn.md #parenthesized](expressions_cn.md#parenthesized) |
| 检查错误 | [errors_cn.md #check-errors](errors_cn.md#check-errors) |
| 运行时失败 | [errors_cn.md #runtime](errors_cn.md#runtime) |
| 警告 | [errors_cn.md #warnings](errors_cn.md#warnings) |
| `extern` 的写法、`@pure`、`@at`、运算符的声明、实现的分派 | [std_cn.md #declarations](std_cn.md#declarations) |
| Rust 路径 `@rust PATH`、`(rust ...)` | [std_cn.md #rust-paths](std_cn.md#rust-paths) |
| Rust 包 `(crate ...)` | [std_cn.md #crates](std_cn.md#crates) |
| 参数的属性 `@tail`、`@closure`、`@mut`、`@rust RTYPE` | [std_cn.md #declarations](std_cn.md#declarations) |
| `foreign` 的写法、载体、`@written` | [std_cn.md #foreign-declarations](std_cn.md#foreign-declarations) |
| std 的 Rust 函数 `tenon_std` | [std_cn.md #rt](std_cn.md#rt) |
| `opt`：`(opt a)`、`else` | [std_cn.md #opt](std_cn.md#opt) |
| `list`：`filter`、`any`、`all`、`empty`、`length`、`index`、`distinct`、`map`、`flat_map`、`filter_map`、`one`、`concat`、`push` | [std_cn.md #list](std_cn.md#list) |
| `pipe`：`id`、`union`、`first`、`same` | [std_cn.md #pipe](std_cn.md#pipe) |
| `flow`：接点 `apply`，每个程序都打开 | [std_cn.md #flow](std_cn.md#flow) |
| `num`：数类型和它们的字面量、`inf`、`nan`、`if`、`! && \|\|`、`eq`、`ord`、`plus`、`arith`、`number` 和实现、数之间的转换 | [std_cn.md #num](std_cn.md#num) |
| `io`：`text`、`print`、`assert`、`show` | [std_cn.md #io](std_cn.md#io) |
| `f64`：`round`、`floor`、`ceil` | [std_cn.md #f64](std_cn.md#f64) |
| `text`：`length`、`split`、`join`、`find`、`slice`、`hex`、`bin`、`fixed` | [std_cn.md #text](std_cn.md#text) |
| `dict`：`of`、`get`、`put`、`remove`、`length`、`entries`、`keys`、`values` | [std_cn.md #dict](std_cn.md#dict) |
| `sys`：文件、标准输入、参数 | [std_cn.md #sys](std_cn.md#sys) |
| `result`：会失败的、`ok`、`err`、`must`、`check` | [std_cn.md #result](std_cn.md#result) |
| 管线在第一个 `err` 处停下 | [std_cn.md #stop-at-err](std_cn.md#stop-at-err) |
| 调用 Rust 库：库的源、例子 | [tenonc_cn.md #sources](tenonc_cn.md#sources) |
| Tenon 类型接得上的 Rust 参数、结果 | [tenonc_cn.md #types](tenonc_cn.md#types) |
| Rust 参数：嵌套的值、`&dyn Display`、`&dyn Debug`、`@closure` 回调、`@mut`、`@rust TYPE` | [tenonc_cn.md #params](tenonc_cn.md#params) |
| Rust 结果：收齐可迭代的值、复制借来的值、`Box<dyn Trait>` | [tenonc_cn.md #results](tenonc_cn.md#results) |
| Rust 函数的 `Err`：结束运行的错误，或程序自己处理的 `err` | [tenonc_cn.md #errors](tenonc_cn.md#errors) |
| 接不上的声明：`tenonc` 写出的报错 | [tenonc_cn.md #unfit](tenonc_cn.md#unfit) |
| 库的类型、`Rc`、最后一次用到时取出 | [tenonc_cn.md #library-types](tenonc_cn.md#library-types) |
| `tenonc build`、`tenonc tenon`、`tenonc python` | [tenonc_cn.md #commands](tenonc_cn.md#commands) |
| 不支持的 Rust 签名 | [tenonc_cn.md #unsupported](tenonc_cn.md#unsupported) |
