# 标准库（std）

另见：函数怎样接到管线里见《[求值](evaluation_cn.md)》；宿主怎样登记见《[宿主怎样登记](host_cn.md)》；宿主登记的库的函数见各库的文档。

- 这些模块是 `std.opt`、`std.list`、`std.pipe`、`std.flow`、`std.num`、`std.io`、`std.result`、`std.f64`、`std.text`、`std.dict`，合称 **std**。程序用这些名字导入它们，写它们的函数时省去 `std.`：`list.map`、`text.trim`（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- 它们的声明写在 `tenon-std/src/{opt,list,pipe,flow,num,io,result,f64,text,dict}.tn` 里；Rust 代码在 `tenon-std/src/lib.rs` 和它的子模块里（crate `tenon-std` 的库 `std`，`tenon_std::library()`）。
- 宿主把 std 同自己的库一起交给 `install`，一般放在第一个；核心不另加它（《[宿主怎样登记](host_cn.md#install)》 第 5 节）。
- 它们的每个源都导入自己用到的模块（`(import std.num)`），同所有登记的源一样，互相导入不成环：`std.num` 和 `std.flow` 什么都不导入，别的导入 `std.num`，`std.result` 还导入 `std.io`，`std.text`、`std.dict` 还导入 `std.io` 和 `std.list`（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- 装了它的程序都打开前七个（《[名字和模块](modules_cn.md#modules)》 第 2 节），所以程序写 `filter`、`index` 不用写模块。`std.f64`、`std.text`、`std.dict` 不打开：程序要写 `(import std.f64)` 或 `(import @qualified std.f64)`（第 7 到 9 节）。
- crate `tenon-std` 里还有模块 `std.sys`（文件、标准输入、参数），它是单独的一个库，宿主可以装上，也可以不装（第 10 节）。
- 签名照 `tenon repl` 的 `:browse` 的写法写（《[交互式会话](repl_cn.md)》）：全名，略去它在每个外部类型和函数前写的一行说明。
- 函数怎样接到管线里（缺的参数、接点、单独写的函数名）是语言的一般规则（《[求值](evaluation_cn.md)》）；本文只写各函数做什么。

例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和下面几行之后运行：

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
(def (dup n:num) [n, n])
l = [1, 2]                                      # [1, 2]
```

<a id="declarations"></a>
## 1. 内置函数的声明和实现

内置函数的签名用 `extern` 声明在登记的源里，函数体在 Rust 里实现。

- 这些源是 std 的九个源，和宿主登记的源（《[宿主怎样登记](host_cn.md)》）；进程开头 `install` 时全部读入。
- 宿主用 `Library::opens` 列出每个程序都打开的模块，别的模块的函数要在程序 `import` 它之后才看得见。
- `extern` 只能写在语言和宿主登记的源里，写在导入的文件或管线里报错。

```text
(extern [@ATTR ...] (NAME [@tail | @closure | @mut] [@rust RTYPE] PARAM:TYPE ... LAST:TYPE) [RESULT] [where a: TRAIT + ..., b: TRAIT])
```

<details>
<summary>细节</summary>

- 完整的签名以这些源为准；`tenon repl` 的 `:browse M` 列出模块 `M` 的签名，写全名。
- 声明前紧挨着的一行注释是它的说明。
- 声明的类型可以用登记的源声明的类型定义：本模块的和它的源导入的模块的写名字，任何一个都可以写全名（`lights.light`）。类型定义在读 `extern` 声明之前读好，所以声明可以用写在它后面的类型定义。
  - 它的源导入的两个模块都有写出的名字的类型定义，本模块又没有：`light is ambiguous: M.light and N.light are both visible; write one of them`（写全名）。本模块有的话，名字就是本模块的。
  - 类型定义的体互相引用：`ring: its body names a type whose body names ring`。
- 赋值不是函数，没有声明。

</details>

<a id="rust-paths"></a>
#### Rust 路径

每个 `extern`（`impl` 的 `extern` 方法也是）和 `foreign` 项指向实现它的 Rust 函数或存它的值的 Rust 类型。

- 路径写在源里，只读 `.tn` 就知道。编译成 Rust 的后端按它直接调用，原样写这个路径。
- 一个源至多写一项 `(rust MODULE)`。它的 `extern` 默认的路径是 `MODULE::NAME`，在名字是 Rust 的标识符时（运算符和 `impl` 的方法名一般写不成）；Rust 关键字写成 `r#NAME`（《[名字和模块](modules_cn.md#registered-only)》 第 7 节）。外部类型没有 `@rust` 时同样取 `MODULE::NAME`。它别的项（类型定义和它的标签、trait 和它的方法、`def`）没有 Rust 路径。
- 属性 `@rust PATH` 写在 `extern`、`foreign` 的其他属性中间，给这一项另写路径：

```text
(extern @rust tenon_std::pipe::if_then (if ...) b)
(impl (eq num) (extern @rust tenon_std::int::i64::eq @pure (== x:num y:num) num))
(foreign @clone @rust crate::toy::Sym sym obj)
```

- `PATH` 是 `NAME::NAME...`，以 crate 名开头；`crate::` 开头的是登记它的那个 crate。
- std 里声明了 `extern` 或 `foreign` 的源各写 `(rust tenon_std::MODULE)`（`f64` 写 `(rust tenon_std::float)`），函数在 crate `tenon_std` 里（第 1.2 节）。

<details>
<summary>细节</summary>

**路径**

- 它和生成的代码所在的 crate 的关系见《[宿主怎样登记](host_cn.md#host-calls)》 第 10.6 节。
- `PATH` 的写法：
  - 玩具宿主编进几个测试 crate，写 `(rust crate::toy)`；
  - 可以带类型参数：`tenon_std::List<$a>`，`$NAME` 代表参数 `NAME` 的 Rust 类型。只替换标了 `$` 的词：没标的词是 Rust 文本，所以生命周期 `'a`、Rust 的名字 `str` 照写，参数叫这个名字也一样（`m::Ref<'a, $a>`）。`$NAME` 不是这一项的类型参数时，装库时报错（`cell: $b in its Rust path names no type parameter of cell`；`extern` 的路径和它的参数的 `@rust TYPE` 没有类型参数）；
  - `extern` 的路径可以带 Rust 的泛型实参：`plain_lib::f::<&str>`（`::<...>` 里不能有括号，除了 `dyn` 后面的一个以外不能有空白）；
  - 类型实参可以是 trait 对象 `dyn PATH`：`Box<dyn plain_lib::dyns::Figure>`、`tenon_lang::rt::debug::<dyn plain_lib::dyns::Figure>`；
  - 路径是一个词：`NAME::NAME...`（连同 `::<...>`）读成一个记号，类型参数另读。

**谁读路径**

- 路径只由登记表读（`Registry::rust_path`，IR 的 `HostFn::path`），`install` 核对它们（《[宿主怎样登记](host_cn.md)》 第 5 节）。
  - 程序读登记的源时跳过 `extern`、`foreign` 和 `(rust ...)` 项；这些只由登记表读。
  - `impl` 的 `extern` 方法照读，不读它的 `@rust`；`:browse` 不写 `extern`、`foreign` 的 `@rust`。

**报错**

- `a Rust path is written with ::, not .: host.f`：路径写成 `MODULE.NAME`
- `a source has one (rust MODULE)`：一个源写两项
- `@rust is written once`：一项写两个 `@rust`
- `Rust paths are only declared by the sources the language and the host register`：程序里写 `(rust ...)`

</details>

<a id="crates"></a>
#### Rust 包

源里的 `(crate "NAME" ["VERSION"] ATTRIBUTE ...)` 写它的 Rust 代码所在的包；`tenonc build` 把它写进生成的 crate 的 `Cargo.toml`（《[宿主怎样登记](host_cn.md#tenonc-build)》 第 10.1 节）。

- `NAME` 是 Cargo 的包名：字符串，`-` 照写，只有字母、数字、`-`、`_`。
- `VERSION` 是 Cargo 的版本要求，原样写进去。
- 版本和各标注的次序随意。一个源可以写几项。

| 包在哪里 | 写法 |
|---|---|
| crates.io | 只写版本：`(crate "regex" "1")` |
| 一个目录 | `@path "DIR"`，相对源所在的文件的目录（`Library::source_file`）；别的登记的源照写的 |
| 一个 git 仓库 | `@git "URL"`，取 `@branch "NAME"`、`@tag "NAME"`、`@rev "COMMIT"` 中的一个选定的提交，都不写时取默认分支的最新提交：`(crate "regex" @git "https://github.com/rust-lang/regex" @tag "1.10.0")` |

- 包的 features：每个 `@feature "F"` 打开一个，`@no_default_features` 关掉默认的 features：`(crate "serde" "1" @feature "derive" @no_default_features)`。
- 库的函数可以给出 `Result<T, E>`（`E: Display`，库自己的错误类型）。`extern` 照 `T` 声明结果时，`Err(e)` 是运行时错误；声明成 `result` 时，`Err(e)` 给出 `err`；`Result<(), E>` 不声明结果（《[用 Rust 库：tenonc](tenonc_cn.md#errors)》 第 3.2 节）。

<details>
<summary>细节</summary>

**这一项**

- `@path`、`@git` 都可以再带版本，Cargo 拿它核对包的版本。
- 登记表读这些项（`Registry::crates`），程序读登记的源时跳过它们。
- 带 `(crate ...)` 或 `(rust ...)` 的文件是**库的源**（《[名字和模块](modules_cn.md#import)》 第 3 节）。

**库在运行时的错误**

- `Err(e)` 的消息是 `extern` 的全名加 `e` 的 `Display`：`plain.parse: invalid digit found in string`。
- 给出 `Result<T, tenon_lang::Error>` 的宿主函数的错误原样（《[宿主怎样登记](host_cn.md#host-calls)》 第 10.6 节）。

**报错**

- `crate "regex" is written twice`：同一个包名写两次
- `(crate "regex" ...) needs a version, @path or @git`
- `@path and @git are two places for the package; write one`
- `@branch, @tag and @rev choose a commit of @git, which is not written`
- `a git repository takes one of @branch, @tag and @rev`：写了其中两个
- `@git is written twice`（feature 报 `feature "derive" is written twice`）：同一个标注写两次
- `(crate "regex" ...) has one version`：写两个版本
- `Rust packages are only declared by the sources the language and the host register`：程序里写 `(crate ...)`

</details>

#### 签名

签名写出参数和它们的类型，返回类型写在最后，约束写在 `where` 里。

- **类型**（写法见《[词法和语法](syntax_cn.md#types)》 第 4 节）：

| 类型 | 说明 |
|---|---|
| 外部类型 | std 的 `num`、`text`，宿主登记的（第 1.1 节）；带类型参数的写成 `(table a b)` |
| 列表 `[X]` | 模块 `std.list` 的外部类型 `(array X)`，声明带 `@written "[_]"` |
| `X?` | `X` 或 none：`list.index` 的结果，`same` 的 `r`。它是模块 `std.opt` 带 `@written "_?"` 的类型定义 `(opt X)`；登记的源的写法在读 `extern` 声明之前读好，所以声明里可以写 `[X]` 和 `X?` |
| 元组 | `(A, B, ...)` |
| 函数类型 | `A->B` |

- **类型变量**（不是看得见的类型、不带模块的名字，怎么拼都行：`a`、`elem`；每个声明各自的一套，《[词法和语法](syntax_cn.md#types)》 第 4 节）写多态的签名：`(extern (filter c:a->num l:[a]) [a])`、`(extern (union p:[a]->[b]... l:[a]) [b])`。每个调用处给它们新的推断变量，按参数定下。
- **约束（`where`）**写类型变量要的 trait 的实现（《[trait 和实现](traits_cn.md#impl)》 第 2、3、7 节）：`(extern @pure (distinct l:[a]) [a] where a: eq)`。
- **参数**只分两种（《[函数定义](functions_cn.md#params)》 第 2 节）：

| 种类 | 类型 | 求值 |
|---|---|---|
| **值参数** | 不是函数类型的任何类型：`num`、`text`、外部类型、列表、`X?`、元组、类型变量 | 在调用时、函数运行之前求一次值（`index` 的下标、`assert` 的 `msg`）；实参是任何给出这个类型的值的一项 |
| **函数参数** | `p:[a]->[b]`、`c:a->num`、`f:a->b` | 不求值：原样传进去，在函数里运行 |

- `TYPE...` 只写在函数参数上（任何函数类型，不看结果是什么）和没有结果的函数的最后一个参数上；它收任意个实参。
- 调用少写最后一个参数时由上一步的输出填入；也可以写出（《[函数定义](functions_cn.md#calls-closures)》 第 3 节）。
- 不写返回类型的声明（`(extern (print x:a...) where a: show)`、`(extern (assert c:num msg:text))`）没有返回值，作一步时原样传下收到的值。没有参数的声明（`(extern (empty) [a])`）是一个值；每次求值时调用它的代码。

<details>
<summary>例子</summary>

```tenon
l |> print                                     # 写出 [1, 2]，给出 [1, 2]：l 填进 x:a...
l |> (first)                                   # []：没有分支
l |> (first (filter (id > 5)))                 # [1, 2]：没有分支给出不同的列表
```

</details>

<details>
<summary>细节</summary>

**约束**

- `impl` 的 `extern` 方法也可以带：`(extern @pure (== x:[a] y:[a]) num where a: eq)`。
- trait 是登记的源声明的（std 的 `eq`、`ord`、`plus`、`arith`、`show`）；这些源的 trait 在读 `extern` 声明之前读好。
- 写本模块的、源导入的模块的 trait 名，或全名。
- 调用照约束传实现。Rust 的实现把这些实现的字典作为泛型的类型参数收下：按签名写约束的次序，每个一个 `&E`；trait 的 `@rust` 给出 `E` 要实现的 Rust trait（《[宿主怎样登记](host_cn.md#dictionaries)》 第 3 节）。

**`TYPE...`**

- 只有最后一个 `TYPE...` 参数用到、别的参数和结果都不用的类型变量（`(print x:a...) where a: show` 的 `a`），在每个实参处各是那个实参的类型。它的约束对每个实参各要一次：`(print 1 "a")` 要 `show num` 和 `show text`。
  - 只有没有结果的函数能这样写。它的实参由实现按写法读出（`print`），同样在用到任何一个之前按写出的顺序全部求值。
- 最后一个参数是 `TYPE...` 时，一个实参都没写算作最后一个参数没写，由上一步的输出填入一个值（《[求值](evaluation_cn.md#partial)》 第 8 节）。
- 别的 `TYPE...` 可以一个实参都不写，得到自然的空的情形：有上一步的输出时，`xs |> (union)`、`xs |> (first)` 没有分支，给出空列表。在程序开头 `(union)`、`(first)` 是函数值；`xs |> (union)` 的元素类型要由别的用法定下（《[求值](evaluation_cn.md#partial)》 第 8 节）。
- 没有别的可以省略的参数。

**参数**

- 只有一个参数、结果不是函数的函数类型，写在那里的一步是函数值；里面没写最后一个参数的调用读这个函数被给的值（《[求值](evaluation_cn.md#model)》 第 0、5 节）。
- 给出数的（`filter`、`any`、`all`、`if` 的 `c:a->num`）和给出列表的一样按一步读；运算符表达式也是一步。
- 任何位置的参数都可以是任何类型（`same` 的 `r:a?` 不是最后一个）。
- 每个内置函数都一样：
  - 值参数由语言在调用时、实现运行之前按写出的顺序求好；实参是全局变量时直接读它的值；
  - 实现拿到的是这些值（按参数的位置）和函数参数的实参（闭包：写下的样子和所在的运行），不看值参数写成什么样。
- `print` 的 `x:a...` 由它按写法读出：先按写出的顺序求出全部实参，再逐个写出，不收函数值（《[函数定义](functions_cn.md#function-values)》 第 8 节）。

**最后一个参数和结果**

- 一个值怎样交给最后一个参数由程序或库的接点定义按声明的类型选（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。所以实现只看到它声明的类型的值。那组接点下：
  - `(extern @pure (index i:num l:[a]) a?)` 在 `l |> (index 0)` 里收整个列表，给出 1；
  - `(extern @pure (one x:a) [a])` 在 `3 |> one` 里收 3，给出 `[3]`。
- 不写返回类型的声明：
  - 同没有函数体的 `def`（《[函数定义](functions_cn.md#def)》 第 1 节）：头后面什么也没有，`extern` 在那里写结果类型，`def` 写函数体。
  - 它们的最后一个参数同别的函数，没写时由上一步的输出填入。`1 |> print` 写 `1`，`"no" |> (assert 0)` 以错误 `no` 结束运行。`1 |> (assert 1)` 是检查错误：`assert takes msg:text; here it gets a num: (assert c:num msg:text)`。
- 检查时不跑没有参数的声明的宿主代码。

**报错**

- `NAME: unknown trait eqq`：`where` 里未知的 trait
- `NAME: a in where is no type variable of its signature`：`where` 写的名字不是签名里写的类型变量
- `only function parameters take ...`：`TYPE...` 写在别处

</details>

#### 属性

`extern` 的属性有 `@pure`、`@at`、`@prefix`（见下面的"运算符"）和 `@rust PATH`（上面）；参数可以带 `@tail`、`@closure`、`@mut`、`@rust RTYPE`、`@nonzero`、`@signed` 或 `@literal`（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。

- **`@pure`**：同样的参数和变量的值给出同样的值，此外什么也不做（不打印、不读时钟、不改状态）。宿主的库给自己的函数照同样的意思写 `@pure`。
- **`@at`**：函数给出的错误在调用处，编译成 Rust 的程序里也是：每个调用的位置写进编译后的程序，而编译后的程序给出库函数别的失败时不带位置（《[检查与警告](errors_cn.md#runtime)》 第 2 节）。在进程里运行时每个失败都带调用的位置，所以那里 `@at` 不改变什么。`(extern @at (assert c:num msg:text))`。实现的方法的 `extern` 不带它。
- **参数前的 `@tail`**：内置函数的结果就是调用这个函数参数得到的值：`(extern (if c:a->num @tail p:a->b @tail q:a->b x:a) b)`。调用在尾位置时，选中的参数的实参也在尾位置，在那里调用自己的 `def` 不算层（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。
- **函数参数前的 `@closure`**：Rust 函数收 Rust 闭包（`impl Fn`），编译后的代码和 `tenonc tenon` 交闭包而不交 `Step`（《[用 Rust 库：tenonc](tenonc_cn.md#params)》 第 3.1 节）。
- **值参数前的 `@mut`**，几个都可以：Rust 函数收由每个实参做成的 Rust 值的 `&mut`，调用按参数的顺序给出调用之后的这些值：声明的结果就是 `(T1, ..., Tn)` 时（Rust 函数给出 `()`；只有一个参数时是 `T` 本身）作整个结果，否则排在 Rust 函数自己的结果 `R` 后面，作 `(R, T1, ..., Tn)`。实参本身不变（《[用 Rust 库：tenonc](tenonc_cn.md#params)》 第 3.1 节）。
- **值参数前的 `@rust RTYPE`**：实参转换成的 Rust 类型，用于 rustc 推不出参数类型的 Rust 函数（`impl Trait`、类型参数）：`(extern @rust lib::chars (chars @rust &str s:text) num)`。`RTYPE` 是带类型实参的 Rust 路径、`&RTYPE`、`[RTYPE]` 或 `dyn PATH`；和 `@mut` 一起时是 `&mut` 里面的类型（《[用 Rust 库：tenonc](tenonc_cn.md#params)》 第 3.1 节）。
- **值参数前的 `@nonzero`**：调用把这个实参写成字面量 0 是检查错误，不论是哪个数类型、0 怎样写（`0`、`0x0`、`0.0`、`(0)`）：`(extern (every @nonzero n:num g:[sym]) [sym])` 拒绝 `(every 0 g)`。在那里不是字面量的 0（变量、调用、调用前的值）同别的数一样传。
- **前缀运算符的操作数前的 `@signed`**：紧跟在运算符后面的、参数类型的十进制整数字面量，和它数字前的 `-` 是一个字面量，不调用运算符（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。

<details>
<summary>细节</summary>

**`@pure`**

- std 里带它的有：`num` 的 `inf nan !`、数的转换函数、字面量的转换函数和 `eq`、`ord`、`plus`、`arith`、`bitwise`、`number` 的方法；`io` 的 `show` 的方法；`list` 的 `filter any all empty length index distinct map flat_map filter_map one concat push`；`pipe` 的 `id union same`；`f64`、`text`、`dict` 的全部。
- `first`、`if`、`print`、`assert` 不带。

**`@at`**

- std 里只有 `assert` 带它。
- 检查由它推出一个表达式是不是纯的（《[求值](evaluation_cn.md#model)》 第 0 节）：
  - 字面量、变量的读、元组、运算符、`@pure` 内置函数和函数体是纯的 `def` 的调用，参数也都是纯的时是纯的；
  - 赋值、函数值的应用不算；
  - `case` 的分支和每次展开的 `@inline` 函数体绑定的名字除外：它们各有自己的名字，只在这个表达式里读（`(else 0 (index 0 l))` 是纯的）。

**报错**

- `unknown attribute @kept; known: @at @pure @prefix @rust`
- `show: the extern of a method takes the attributes @prefix, @pure and @rust; found @at`：实现的 `extern` 带了这几个以外的属性

**`@tail`**

- 实现只给出调用哪一个参数、交给它什么值（给出 `Tail` 的有类型的宿主函数，《[宿主怎样登记](host_cn.md)》 第 3 节），由调用内置函数的代码去调用它。
- 只能写在结果类型就是内置函数的结果类型的函数参数上。
- trait 的方法的参数不带属性。
- std 里带它的只有 `if` 的 `p`、`q`。

**报错**

- `f: @tail n: only a function parameter is @tail, and n is a value`
- `f: @tail p: a @tail parameter gives what the function gives, and p gives another type`
- `f: unknown attribute @tails of a parameter; known: @tail @closure @mut @rust @literal @signed @nonzero`

**`@closure`**

- 只能写在不是 `@tail`、不写成 `...` 的函数参数上。
- trait 的方法的参数不带属性。

**报错**

- `f: @closure n: only a function parameter is @closure, and n is a value`
- `f: @closure p: a parameter is @tail or @closure, not both`
- `f: @closure p: a parameter written ... is not @closure, since its closures have no one Rust type`

**`@mut`**

- 是不写成 `...` 的值参数，函数没有 `@tail` 参数；一个函数可以有几个 `@mut` 参数。
- 声明的结果决定 Rust 函数给出什么，所以每个声明只有一种读法：参数类型的元组 `(T1, ..., Tn)`（只有一个时是类型 `T`）表示 `()`；元组 `(R, T1, ..., Tn)` 表示 `R`。别的结果是错误。
- trait 的方法的参数不带属性。

**报错**

- `f: @mut p: only a value parameter is @mut, and p is a function`
- `f: @mut n: a parameter written ... is not @mut`
- `f: @mut n: a function with a @tail parameter gives what that parameter's call gives, so it has no @mut one`
- `f: @mut n: the function gives n after the call, num, or its own result with it, (R, num)`
- `f: @mut n, m: the function gives n and m after the call, (num, text), or its own result with them, (R, num, text)`

**`@rust RTYPE`**

- 只能写在不写成 `...`、不是 `@literal` 的值参数上，函数没有 `@tail` 参数，库只由源码声明：为语言写的宿主函数收语言的值，所以代码不是由 `Library::glue` 登记的项，参数带 `@rust` 时 `install` 拒绝（《[宿主怎样登记](host_cn.md)》 第 2.2 节）。
- 一个参数写一次；`RTYPE` 里不写 `&mut`（写 `@mut`）。
- trait 的方法的参数不带属性，实现里的 `extern` 的参数只带 `@nonzero`、`@signed`。

**`@nonzero`、`@signed`**

- 写在实现的方法上时，只对用这个实现的调用起作用：std 在 `(impl (arith num) ...)` 里写 `(/ x:num @nonzero divisor:num)`，在 `(impl (arith f64) ...)` 里不写，所以 `x / 0` 是错误，`x / 0.0` 不是。trait 要把自己的类型变量写作这个参数的类型（`y:a`）：写在那里的字面量的类型决定用哪个实现。
- 一个参数只有 `@literal`、`@nonzero`、`@signed` 中的一个。

**报错**

- `f: @rust p: only a value parameter is @rust, and p is a function`
- `f: @rust n: a parameter written ... is not @rust`
- `f: @rust x: a function with a @tail parameter is a host function written for the language, so it has no @rust parameter`
- `f: @rust s: a @literal parameter is not @rust`
- `f: @rust is written once on a parameter`
- `(every 0 g): every takes no literal 0 as its n`
- `f: @nonzero p: only a value parameter is @nonzero, and p is a function`
- `f: @signed a: only the operand of a prefix operator, of a foreign type, is @signed`
- `f: @nonzero @signed x: a parameter has one of them`
- `show: @tail: the parameters of a method take no attributes but @signed and @nonzero`
- `cut: @nonzero n: trait cut writes num for this parameter, and a literal tells the implementation only where it writes a`
- `&mut is not written in a Rust type: write @mut before the parameter, and @rust the type it borrows`
- `(extern (M.plain @rust u64 x:a) a): @rust x: its code is a host function written for the language, which takes the language's values; @rust is for a library declared by its source alone`（`install` 时）

</details>

#### 运算符

名字是运算符名的函数只照《[表达式](expressions_cn.md#operators)》 第 1 节写成中缀或前缀。

- `!` 和前缀的 `-` 写在前面（`@prefix`）。
- 不能按名字调用：`(+ 1 2)` 报错。它们和别的函数一样按名字查找。
- std 的都是模块 `std.num` 的（第 5 节），级别和结合由 `num` 的声明项给出。
- 运算符名的 `extern` 或 trait 方法靠它的源里写在它之前的 `(infix ...)` 声明成为运算符，写 `@prefix` 的靠 `(prefix ...)`；没有就是错误，由 `install` 报告（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。
- 它没有最后一个参数，调用写出全部操作数：中缀的恰好两个，前缀的恰好一个。
- `extern` 的运算符的每个操作数是值参数、写一次，并且这个 `extern` 写 `@rust PATH`。

<details>
<summary>细节</summary>

**`@inline` 的运算符**

- `@inline` 定义的运算符可以有函数参数，它读所在这一步的值（《[求值](evaluation_cn.md#operator-reading)》 第 5 节）。
  - `&&`、`||` 是 `if` 上的定义，后面的操作数是函数参数，只在 `if` 选中的分支里求值。
  - 所以从左到右，结果一旦确定（`&&` 遇到 0、`||` 遇到非 0）就不再求后面的。这个短路来自 `if`，核心没有短路的规则。

**运行时**

- 运算符的调用是普通的内置函数调用：
  - `!` 调用它的 `extern`；
  - `&&`、`||` 展开成 `if` 的调用；
  - `== < <= + - * / % & | ^ << >>` 和前缀的 `-`、`~` 调用检查给方法定下的实现；字典已知、实现是不收字典的 `extern` 时直接调用它，不经字典。
- 它们的代码是有类型的宿主函数（第 1.2 节）；进程里怎样在字上算见《[宿主怎样登记](host_cn.md)》 第 3 节。

**报错**

- `+: an operator declared extern takes values, each written once`
- `+: no (infix ...) of module m declares + before it; a function with an operator name needs one`

</details>

#### 实现对上声明

- 实现按全名对上声明，经同一个登记表；`install` 检查每个声明都有实现，每个实现都有声明。
- `eq`、`show` 的实现默认不是结构化的，是的由源在 `impl` 项上标 `@structural`（《[trait 和实现](traits_cn.md)》 第 2、7 节）。

<details>
<summary>细节</summary>

- std 的由 crate `tenon-std` 的库 `std` 登记（`list.index`、`num.if`、`num.(ord num).<`……），也给出条件是不是 0、`num`、`text` 的名字。宿主的由宿主的库登记（《[宿主怎样登记](host_cn.md)》）。
- 核心只经登记表读代码，不叫 `num`、`text` 的名字。
- std 给 `(eq num)`、`(eq f64)`、十个数类型其余的 `eq`、`(eq text)`、`(eq [a])`、`(eq a?)`、`(eq (dict k v))`、`(show num)`、`(show text)` 标了 `@structural`。
- 字面量照它的类型的 `show` 的实现写出；核心经 trait 找这个实现，不按名字。
- 元组的位置用拆开绑定读出，不经内置函数（《[元组](tuples_cn.md#reading)》 第 2 节）。

</details>

#### 调用怎样解析、运行

**解析**照签名读参数。

- 值参数是一项，读法同赋值的右边：数、字符串、名字、元组、括号里的调用或管线。运算符表达式也是一项：`l |> (filter inc > 2)` 是 `l |> (filter (inc > 2))`，给出 `[2]`。
- 函数参数 `p:A->B...` 是零个或多个步骤。
- 其他函数参数各是一项；含 `|>` 的管线写在括号里（《[词法和语法](syntax_cn.md#precedence)》 第 5 节）。
- 位置、参数个数和类型的检查都照签名做（《[检查与警告](errors_cn.md)》），报错时附上签名。

<details>
<summary>细节</summary>

**解析后**，每个内置函数的调用（包括 `if` 这些带函数参数的函数、数值函数和运算符）都是“函数 + 参数”的一次应用；`def` 的调用也是同一种应用，应用的是那个 `def`。

- 检查时定下的接点（`ast::Joint`：选中的 `@junction` 和 `@convert` 的调用，`ast::RoleCall`）和调用一起降低成 IR（`tenon_lang::ir`）。运行时照它把值交给缺的参数。
- 进程里的执行器经 Rust 里的一张分派表（`tenon-lang` 的 `builtins::BUILTINS`，每个声明一项）调用它的实现。
- 编译成 Rust 的代码按声明的 Rust 路径直接调用实现它的 Rust 函数（《[宿主怎样登记](host_cn.md#rust)》 第 10 节）。
- 两条路读同一份 IR，一步给出一个值，数和文本也一样。

**实现的形状**是 `NativeFn`（《[宿主怎样登记](host_cn.md)》）。

- 它拿到调用（`Call`：函数参数的实参、值参数求好的值）和声明的最后一个参数的类型的一个值（没有最后一个参数时是 `Value::Nothing`）。
- 它给出声明的结果类型的值。
- 没有函数参数的内置函数写成普通的 Rust 函数，由 `NativeFn::of` 做成这种形状。运算符的实现也是这样的函数；编译后按声明的路径调用 `tenon_std::num` 的函数。

**解析结果**（`tenon-lang` 的 `ast::Pipe`）只有这几种节点：

- 应用（内置函数或 `def`）：写出的最后一个参数跟在别的参数后面，`(index 0 l)`；参数填不满时是函数值；
- 字面量（数、名字、字符串）；
- 变量的读：全局变量按下标，局部变量按名字并记下它是值变量还是函数变量，参数按位置；
- 管线字面量：序列，给出最后一步给出的值，不管是什么类型，`l |> ((filter (id > 1)) |> distinct)`；前面的步骤作为一个作用域在当前运行里跑完，再在它们的结果上求最后一步；
- 一种绑定 `x = e`：全局变量和局部的值变量、函数变量都是它；值变量的类型由检查定（《[变量与作用域](variables_cn.md#locals)》 第 5、6 节）；
- 单独写成值的函数（`Pipe::FnValue`，《[函数定义](functions_cn.md#function-values)》 第 8 节）。

</details>

<a id="foreign-declarations"></a>
### 1.1 外部类型的声明

外部类型由登记的源里的 `(foreign ...)` 项声明；项前紧挨着的一行注释是它的说明。

```text
(foreign [@ATTR] [@rust PATH] NAME CARRIER)       # 不带参数：(foreign @rust i64 num word)
(foreign [@rust PATH] (NAME PARAM ...) CARRIER)   # 带类型参数：(foreign @written "[_]" @clone @rust tenon_std::List<$a> (array a) obj)
```

- 参数是各不相同、不带模块的名字，怎么拼都行，个数就是写类型时要给的参数的个数（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节）。
- 类型属于它的源所在的模块。别的源的声明只有在那个源导入这个模块时（《[名字和模块](modules_cn.md#import)》 第 3 节）才能写它的名字，否则写全名（`toy.tally`）；看不见的名字在那里是类型变量。
- **载体**：`CARRIER` 说核心怎样存、传这个类型的值，核心不知道值的意思。

| 载体 | 存的是 | 进程里 |
|---|---|---|
| `word` | 一个机器字 | `Value::Word` |
| `float` | 一个 IEEE 754 的双精度浮点数（编译后是 Rust 的 `f64`） | `Value::Float` |
| `str` | 文本 | `Value::Str` |
| `obj` | 库的不透明对象 | `Value::Obj` |

- 核心不存值的序列：存它的参数的值的类型是 `obj` 的类型，它的库把值存在自己的 Rust 类型里（std 的列表在 `tenon_std::List` 里）。
- `@written "PATTERN"` 给类型一种写法（《[词法和语法](syntax_cn.md#types)》 第 4 节）：std 的 `@written "[_]"` 让 `[X]` 是这个类型给参数 `X`。
- `@clone` 只给载体 `obj` 的类型。它说编译成 Rust 的代码直接存它的 Rust 类型、按 `Clone` 复制（宿主自己实现了 `Foreign + Clone` 的类型：玩具宿主的 `sym`）。
- 外部值只经 trait 比较、写出（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）：登记它的源给它写 `eq`、`show` 的 `extern` 实现。

<details>
<summary>细节</summary>

**名字和参数**

- 名字不能和本模块别的外部类型重名。两个模块里同名的类型是两个类型，都看得见时写全名。
- 声明里可以用参数写别的声明的类型：`(extern @pure (get k:a t:(table a b)) b? where a: eq)`。

**属性**

- `@written "PATTERN"`：
  - 它的洞是类型的参数，一个参数一个洞；载体不限（std 的是 `obj`）。别的类型不能有同一种写法。
  - 字面量的类型不由外部类型的属性标出，由 `(literal ...)` 项给（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。
- `@clone`：
  - 不写时编译后的代码把值存在 `Rc` 里，Rust 类型不必实现 `Clone`、`Foreign`（库的类型，`regex::Regex`）。函数收 `&T` 时借，收 `T` 时只在程序最后一次用到这个值时取得到（《[用 Rust 库：tenonc](tenonc_cn.md#library-types)》 第 4 节）。
  - 进程里 `obj` 的值总是 `Value::Obj`。

**比较和写出**

- 没有实现的外部类型的值不能比较、不能写出。
- Rust 类型实现了 `PartialEq`、`Display`、`Debug` 的，实现可以指向 rt 的泛型函数 `tenon_lang::rt::eq`、`display`、`debug`，库不写代码（《[用 Rust 库：tenonc](tenonc_cn.md#traits)》 第 5 节）。
- 宿主的 Rust 类型怎样登记见《[宿主怎样登记](host_cn.md)》 第 2.1、7 节。
- 带类型参数的类型，它的库在进程里存的是语言的值（`Value`），核心不按参数区分；类型参数只在检查里。宿主函数仍可以收自己的元素类型：std 把列表转成函数收的 `List<T>`（`Rep`，《[宿主怎样登记](host_cn.md)》 第 7 节）。

**std 的外部类型**

- `num` 的 `(foreign @rust i64 num word)`、`(foreign @rust f64 f64 float)`、`(foreign @rust u8 u8 word)` 等七个整数类型和 `(foreign @rust f32 f32 float)`。
- `io` 的 `(foreign @rust std::sync::Arc<str> text str)`。
- `list` 的 `(foreign @written "[_]" @clone @rust tenon_std::List<$a> (array a) obj)`。
- `dict` 的 `(foreign @clone @rust tenon_std::Dict<$k, $v> (dict k v) obj)`，是映射，同列表一样是 `obj`（第 9 节）。
- 数、浮点数和文本的值就是它们三个载体的值；列表是存着 std 的 `List<Value>` 的 `obj`，只有 std 读它、做它（`List::of_value`），std 的 `Foreign::same` 逐个元素比较。
- std 不为列表写接点：`std.flow`（[见下](#flow)）的接点把列表整个交过去。列表的元素怎样交给下一步，由程序或库的 `@junction`、`@convert` 定义给出（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。
- `:browse` 先写模块的 `(foreign ...)` 项，不写 Rust 一侧的 `@rust`、`@clone`。

**报错**（都是读登记的源时的错误）

- `type num is declared twice`
- `w: unknown carrier words; carriers: word float str obj`
- `@written "[_]" is declared on array and on vec: one type has it`
- `w: @written "[_]": it has 1 holes _ for 2 type parameters, one hole each`（写法的其他报错见《[词法和语法](syntax_cn.md#types)》 第 4 节）
- `f: unknown attribute @floats; known: @written @clone @rust`
- `int: @clone is for a type carried as obj; found word`

</details>

<a id="rt"></a>
### 1.2 std 的 Rust 函数

std 的源声明的 Rust 函数和 Rust trait 在 crate `tenon_std` 里，每个 std 模块一个模块。

- 这些模块是 `tenon_std::num`、`io`、`list`、`opt`、`pipe`、`text`、`dict`；`f64` 的是 `tenon_std::float`，`f64`、`f32` 的运算符和 `show` 的实现也在那里。整数类型的在 `tenon_std::int`，`num` 的在 `int::i64`。
- crate 的根里还有列表和映射的 Rust 类型 `tenon_std::List`、`tenon_std::Dict` 和 std 的登记 `tenon_std::library()`。
- std 的 Rust 同宿主一样只用 `tenon-lang` 公开的名字，用 `tenon_lang::rt`（编译成 Rust 的代码的运行时）也只用它的 `pub` 项（《[宿主怎样登记](host_cn.md)》 开头）。
- 它们都是有类型的宿主函数（《[宿主怎样登记](host_cn.md)》 第 3 节）；声明是多态的就是泛型的，函数参数和约束的字典也是泛型的类型参数。

<details>
<summary>细节</summary>

**有类型的宿主函数**

- 泛型参数：
  - 函数参数：`&S`（`S: Step<A, B>`）、`&C`（`C: Cond<A>`）、`&[S]`；比如 `tenon_std::list::map<A, B, S: Step<A, B>>(cx: &Cx, f: &S, l: List<A>)`；
  - 字典：`tenon_std::list::distinct<A, E: Eq<A>>(cx: &Cx, eq: &E, l: List<A>)`，`(impl (eq [a]) ...)` 的 `tenon_std::num::eq_list<A, E: Eq<A>>(cx, eq, x: &List<A>, y: &List<A>)`。
- `print` 收 `&[&dyn Apply<Arc<str>>]`；`assert` 是 `assert(c: i64, msg: &str)`（`msg` 是文本，没写时由上一步的输出填入）。
- 编译成 Rust 的代码按自己的类型和生成的字典类型调用它们，同宿主的函数。
- 进程里它们在 `Value`、`RunDict`、`RunStep`、`RunCond` 上实例化后由 `Library::typed` 登记：`tenon_std::pipe::id::<Value>`、`tenon_std::list::distinct::<Value, RunDict>`、`tenon_std::list::map::<Value, Value, RunStep<Value, Value>>`。

**trait**

- trait 的 Rust trait 是 `tenon_std::num::Eq`、`Ord`、`Plus`、`Arith`、`Bitwise`、`Zero`、`Power`、`Number`，`tenon_std::io::Show`；std 用 `run_dict!` 为 `RunDict` 实现它们。
- 收到几个参数的函数的函数，收的是它们的元组上的 `Step` 或 `Cond`：`tenon_std::list::fold<A, B, S: Step<(B, A), B>>`。
- 结构化的实现在源里标 `@structural`（`num.tn`、`io.tn`），std 的 Rust 不另标。

**运算符**

- `num` 的 `== < <= + - * / %` 和前缀 `-` 的实现是 `tenon_std::int::i64` 的 `eq`、`lt`、`le`、`add`、`sub`、`mul`、`div`、`rem`、`neg`：`i64` 上的普通函数，算术回绕。
- `& | ^ << >>` 和前缀 `~` 的实现是那里的 `and`、`or`、`xor`、`shl`、`shr`、`not`。
- 文本的 `+` 是 `tenon_std::num::concat_text`，列表的 `+` 是 `tenon_std::list::concat`，和 `list.concat` 是同一个函数。
- `!` 是 `tenon_std::num::not`。
- `&&`、`||` 是 `if`（`tenon_std::pipe::if_then`）上的 `@inline` 定义，没有自己的 Rust 函数。

</details>

<a id="opt"></a>
## 2. 模块 std.opt

可能没有的值：`X?` 是 `(opt X)` 的写法，也照它打印（《[值、类型和管线](pipeline_cn.md#opt)》 第 3 节）。

```text
(type @written "_?" @rust Option @default else (opt a) <none | some: a>)
@inline (opt.else d:a x:a?) a
(extern @pure (opt.then f:a->b? x:a?) b?)
(extern @pure (opt.is_some x:a?) num)
```

- `(opt a)`：`a` 的一个值（`some v`）或 none；`case` 拆开它。
- `(else d x)`：`x` 有值时给出它，none 时给出 `d`；见《[表达式](expressions_cn.md#numeric-functions)》 第 3 节。
- `(then f x)`：`f` 在 `x` 的值上给出的，本身是 `X?`；`x` 是 none 时是 none，不调用 `f`。所以每步都可能给出 none 的几步能一步接一步：`(then f (then g x))`。
- `(is_some x)`：`x` 有值时为 1，否则为 0。
- `opt` 没有 `map`；用给出 `(opt.some ...)` 的 `f` 写 `then` 就映射一个值（细节见下）。

```tenon
(else 0 (list.index 5 l))      # 0
l |> (index 1) |> (else 0)       # 2
(is_some (list.index 5 l))     # 0
(then (list.index 0) (list.index 1 [l, l]))   # 1
```

<details>
<summary>细节</summary>

- 标签 `none`、`some` 是 `(opt a)` 的构造子（《[和类型、case 和类型定义](sums_cn.md#tags)》 第 3 节）。
- `@written "_?"` 让 `X?` 写它；`@rust Option` 让它的值在编译后的代码和宿主函数里是 Rust 的 `Option`（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）。
- `@default else` 让 `X?` 给要 `X` 的地方时报错提示写 `else`（《[和类型、case 和类型定义](sums_cn.md#default)》 第 7 节）。
- `else` 是 `@inline` 定义 `(def @inline (else d x) (case (some v) v none d x))`，照 `(else d:a x:a?) a` 用。
- `then`、`is_some` 是 `tenon_std::opt::then`、`is_some`；源为了类型 `num` 导入 `num`。
- `opt` 没有 `map`：`list.map` 也是打开的，`def` 里没有东西说出列表类型的每个 `map` 就都要写类型了（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）。`f` 给出 `(opt.some ...)` 的 `(then f x)` 就是映射。

</details>

<a id="list"></a>
## 3. 模块 std.list

列表：一种类型的值的有序序列，第一个在前，不去重（《[值、类型和管线](pipeline_cn.md#lists)》 第 2 节）。`[a]` 是 `(array a)` 的写法，也照它打印。

```text
(foreign @written "[_]" (array a) obj)
(literal "[_]" list.empty list.push)
(extern @pure (list.filter c:a->num l:[a]) [a])
(extern @pure (list.any c:a->num l:[a]) num)
(extern @pure (list.all c:a->num l:[a]) num)
(extern @pure (list.empty) [a])
(extern @pure (list.length l:[a]) num)
(extern @pure (list.index i:num l:[a]) a?)
(extern @pure (list.distinct l:[a]) [a] where a: eq)
(extern @pure (list.map f:a->b l:[a]) [b])
(extern @pure (list.flat_map f:a->[b] l:[a]) [b])
(extern @pure (list.filter_map f:a->b? l:[a]) [b])
(extern @pure (list.one x:a) [a])
(extern @pure (list.concat x:[a] y:[a]) [a])
(extern @pure (list.push x:a l:[a]) [a])
(impl (plus [a]) (extern @pure (+ x:[a] y:[a]) [a]))
(impl (zero [a]) (extern @pure (zero) [a]))
(extern @pure (list.fold f:(b, a)->b init:b l:[a]) b)
(extern @pure (list.reverse l:[a]) [a])
(extern @pure (list.take n:num l:[a]) [a])
(extern @pure (list.drop n:num l:[a]) [a])
(extern @pure (list.slice from:num to:num l:[a]) [a])
(extern @pure (list.enumerate l:[a]) [(num, a)])
(extern @pure (list.range from:num to:num) [num])
(extern @pure (list.zip x:[a] y:[b]) [(a, b)])
(extern @pure (list.find c:a->num l:[a]) a?)
(extern @pure (list.last l:[a]) a?)
(extern @pure (list.contains x:a l:[a]) num where a: eq)
(extern @pure (list.starts_with part:[a] l:[a]) num where a: eq)
(extern @pure (list.ends_with part:[a] l:[a]) num where a: eq)
(extern @pure (list.count c:a->num l:[a]) num)
(extern @pure (list.sum l:[a]) a where a: plus + zero)
(extern @pure (list.min l:[a]) a? where a: ord)
(extern @pure (list.max l:[a]) a? where a: ord)
(extern @pure (list.sort l:[a]) [a] where a: ord)
(extern @pure (list.sort_by key:a->b l:[a]) [a] where b: ord)
(extern @pure (list.group_by key:a->b l:[a]) [(b, [a])] where b: ord)
```

| 函数 | 含义 | 空列表、顺序 |
|---|---|---|
| `(filter C)` | 对每个元素单独求 `C`，只保留成立的 | 保持原来的顺序；空列表给出空列表 |
| `(any C)`、`(all C)` | 有一个元素单独满足 `C`；列表不空，且每个元素都单独满足（《[表达式](expressions_cn.md#numeric-functions)》 第 3 节） | 空列表上都得 0；`(any 1)` 就是“列表不空” |
| `empty` | 空列表，一个值，也写作 `[]`；类型 `[a]` 由用它的地方定 | — |
| `length` | 元素的个数 | 空列表是 0 |
| `(index I R)` | `R` 的第 `I` 个（从 0 起）元素，给出 `a?`（《[表达式](expressions_cn.md#numeric-functions)》 第 3 节） | `I` 超出时是 none，负数也是 |
| `distinct` | 去掉重复的元素，每个留第一次出现的（相等照元素的类型的 `eq`，《[值、类型和管线](pipeline_cn.md#equality-printing)》 第 5 节）。语言的其他函数都不去重 | 保持第一次出现的先后 |
| `(map f)` | 对每个元素调用 `f`，结果按原来的顺序；`f` 给出列表时它是结果的一个元素，不接起来。普通函数：`f` 由 `map` 自己对每个元素调用，不经接点 | 空列表给出空列表 |
| `(flat_map f)` | 对每个元素调用 `f`，给出的列表按原来的顺序接起来 | 空列表给出空列表 |
| `(filter_map f)` | 对每个元素调用 `f`，留下有值的结果带的值，按原来的顺序，去掉 none | 空列表给出空列表 |
| `one` | 只含 `x` 的列表；`x` 是列表时给出只含这个列表的列表 | — |
| `(concat X)` | `x` 的元素，再接上 `y` 的元素（`g \|> (concat X)` 是 `X` 在前）。`x + y` 也一样：列表的 `plus` 的实现 | 一边为空时是另一边 |
| `(push X)` | `l` 的元素，然后 `x`（`xs \|> (push 4)` 把 4 放在最后）；`[a, b, c]` 是 `(push c (push b (push a empty)))` | 空列表给出只有 `x` 的列表 |
| `(fold f INIT)` | 从第一个元素起，对目前给出的和每个元素调用 `f`：`(fold f i [x, y])` 是 `(f ((f (i, x)), y))` | 空列表是 `INIT` |
| `reverse` | 各个元素，最后一个在前 | 空列表给出空列表 |
| `(take N)`、`(drop N)` | 前 `N` 个元素，和它们之后的；负的 `N` 算 0，超过长度的算长度 | 列表更短时 `take` 给出全部，`drop` 一个也不给 |
| `(slice FROM TO)` | 从位置 `FROM` 到 `TO` 的元素，不含 `TO`，位置的规则同 `text.slice`（第 8 节）：负的从末尾倒数（`-1` 是最后一个元素），超出两端的算到那一端为止 | `TO` 不在 `FROM` 之后时为空 |
| `enumerate` | 每个元素的位置（从 0 起）和这个元素配成的对：`(enumerate ["a", "b"])` 是 `[(0, a), (1, b)]` | 空列表给出空列表 |
| `(range FROM TO)` | 从 `FROM` 到 `TO` 的数，不含 `TO`：`(range 0 3)` 是 `[0, 1, 2]` | `TO` 不在 `FROM` 之后时为空 |
| `(zip X)` | `x`、`y` 在每个位置上的元素配成的对，个数同较短的列表 | 任一个为空时为空 |
| `(find C)` | 单独看每个元素时 `C` 成立的第一个元素，给出 `a?`；它之后的不再问 | 没有成立的时是 none |
| `last` | 最后一个元素，给出 `a?` | 空列表是 none |
| `(contains X)` | 有元素照 `==`（`eq`）等于 `x` 时为 1；所以 `(contains nan [nan])` 是 0 | 空列表是 0 |
| `(starts_with PART)`、`(ends_with PART)` | 列表开头、末尾的元素就是 `part` 的元素，按顺序每个照 `==` 相等时为 1 | 空的 `PART` 在每个列表的两端；比列表长的哪一端都不在 |
| `(count C)` | 单独看每个元素时 `C` 成立的元素个数 | 空列表是 0 |
| `sum` | 各个元素按顺序加到它们的类型的零（`zero`，第 5 节）上：`zero + x + y + ...`；数回绕，文本和列表接起来 | 零：`0`、`0.0`、`""`、`[]` |
| `min`、`max` | 照 `<` 最小的、最大的元素里的第一个，给出 `a?`：一个元素只在它在留下的那个之前（`max` 是之后）时才取代它 | 空列表是 none |
| `sort` | 各个元素照 `<` 排好，稳定：谁也不在谁之前的元素保持原来的顺序 | 空列表给出空列表 |
| `(sort_by KEY)` | 各个元素照 `key` 给它的键的 `<` 排好，稳定：键谁也不在谁之前的元素保持原来的顺序 | 空列表给出空列表 |
| `(group_by KEY)` | `key` 给出的各个键，照 `<` 的顺序，每个一次，带上这个键的元素的列表：两个键谁也不在谁之前时是同一个键，没有顺序的键（见下）和别的键都不相同 | 同一个键的元素保持原来的顺序，键是第一个元素的；空列表给出空列表 |

- `[a, b, c]` 写出一个列表，`[]` 写出空列表：项 `(literal "[_]" list.empty list.push)`（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。
- `C` 是条件（`a->num`，非 0 为真）。
- `f` 是函数参数；写在那里的一步读每个元素（《[求值](evaluation_cn.md#operator-reading)》 第 5 节）。
- `map`、`flat_map`、`filter_map` 是普通的函数；例子那组接点里的 `map`、`each`、`keep_some` 就是用它们写的。
- `concat` 拿走 `x`，把 `y` 接在它后面，只在别处还持有 `x` 时才复制它；所以在前一个列表的最后一次使用处用 `concat` 加长列表（比如在循环里）时，花费是接上的那部分的长度，而不是整个列表的长度。
- `sort_by`、`group_by` 对每个元素调用一次 `key`，按列表的顺序，在排任何东西之前。要从大到小时，排好后再 `reverse`：`l |> (sort_by KEY) |> reverse`，键相等的元素也跟着反过来。
- `sort`、`sort_by`、`group_by` 是归并排序：后一半的元素只在 `<` 照这个顺序对两者成立时才放到前一半的元素前面。所以不管类型的 `<` 说什么，哪怕是任何顺序都不会说的（`a < b`、`b < a` 都成立），结果里都有列表的各个元素、每个一次，运行照常往下走。花费随 `n log n` 增长。
- **没有顺序的值（比如 NaN）排在最后。** `sort` 的值，`sort_by`、`group_by` 的键，不 `<=` 它自己的就没有顺序：`f64` 和 `f32` 的 NaN、含有 NaN 的元组，以及类型自己的 `<=` 这样说的任何值。键有顺序的元素照没有别的元素时那样排好，别的元素都在它们后面，保持列表里的顺序：`(sort [3.0, nan, 1.0])` 是 `[1.0, 3.0, nan]`。在 `group_by` 里，每个没有顺序的键自成一组：`(group_by id [nan, 2.0, nan, 1.0])` 是 `[(1.0, [1.0]), (2.0, [2.0]), (nan, [nan]), (nan, [nan])]`。
- 两个值的 `min`、`max`（`num`）和文本的 `reverse`、`take`、`drop`、`slice`、`find`、`contains`、`starts_with`、`ends_with`（`text`）是同名的别的函数：由类型选（《[求值](evaluation_cn.md#by-types)》 第 3.7 节，见下）。
- 比内存能装的还长的 `range` 会用尽内存，这结束进程（《[求值](evaluation_cn.md#model)》），和任何太大的值一样；这些函数没有别的失败。

```tenon
l |> (filter (id > 1))                         # [2]
(print (any (id > 1) l) (all (id > 1) l))     # 写出 1 0
l |> (concat [1]) |> distinct                 # [1, 2]
(print (l |> (flat_map dup)) (l |> (map dup)))  # 写出 [1, 1, 2, 2] [[1, 1], [2, 2]]
(list.filter_map (index 1) [l])               # [2]
(print (range 0 4) (sum [1, 2, 3]) (last l) (contains 2 l))   # 写出 [0, 1, 2, 3] 6 2 1
[3, 1, 2] |> sort |> reverse |> (take 2)       # [3, 2]
(print (find (id > 1) l) (slice 1 (-1) [1, 2, 3]) (enumerate l))   # 写出 2 [2] [(0, 1), (1, 2)]
(print ([3, 1, 2] |> (sort_by (-id))) (sort_by (id % 2) [3, 2, 1]) (group_by (id % 2) [3, 2, 1]))   # 写出 [3, 2, 1] [2, 3, 1] [(0, [2]), (1, [3, 1])]
(print (min [3, 1, 2]) (min 3 1) (zip l ["a", "b"]))   # 写出 1 1 [(1, a), (2, b)]
```

<details>
<summary>细节</summary>

- Rust 代码在 `tenon_std::list`；`fold` 收 `Step<(B, A), B>`，是它的函数的两个参数的元组（第 1.2 节）。
- `list.min`、`list.max` 有一个参数，`num.min`、`num.max` 有两个，所以 `(min 3 1)` 是 num 的。`(min [3, 1])` 不管写在哪里都是列表的，因为 `num.min` 会要列表有 `ord`；列表填缺的参数的 `xs |> min` 也是列表的。参数没写类型的 `def` 里，`(min l)` 报错，要写类型或全名。

**报错**

- `sum: (num, num) has no plus: a tuple has no impls`；`sum: box has no zero: write (impl (zero box) ...)`：有 `+` 没有 `zero` 的类型
- `sort: num->num has no ord: function values have no impls`
- `sort_by: num->num has no ord: function values have no impls`：给 `key` 的是比较两个数的函数，而它收一个元素；`group_by: [num] has no ord: ...`：键是列表
- `min is list.min (l:[a]) a? where a: ord or num.min (x:a y:a) a where a: ord here, and the types do not tell which: write one of them, or l:TYPE`：`(def (least l) (min l))`

</details>

<a id="pipe"></a>
## 4. 模块 std.pipe

管线的组合子。

```text
(extern @pure (pipe.id x:a) a)
(extern @pure (pipe.union p:[a]->[b]... l:[a]) [b])
(extern (pipe.first p:[a]->[a]... l:[a]) [a] where a: eq)
(extern @pure (pipe.same r:a? x:a?) num where a: eq)
```

| 函数 | 含义 | 空列表、顺序 |
|---|---|---|
| `id` | 收到的值原样给出 | — |
| `(union a b ...)` | 每个都在收到的同一个值上运行，输出按分支顺序接起来，不去重 | 某支给出空列表时只是不贡献；一支都不写的 `(union)` 在有上一步的输出时给出空列表（第 1 节） |
| `(first a b ...)` | 依次运行，返回第一个非空、且与收到的值不同的结果；都没有就返回收到的值。“不同”按元素的 `eq` | 一支都不写的 `(first)` 在有上一步的输出时给出空列表（第 1 节） |
| `(same r)` | 数值函数：`r`、`x` 都有值且相等时为 1，有一个是 none 时为 0（元素经 `@convert some` 当 `some`，《[表达式](expressions_cn.md#numeric-functions)》 第 3 节） | 两个空列表的第一个元素比较得 0 |

- `a |> b` 不是函数：依次执行，前一步的值交给后一步，是作用域。
- `... |> t` 从变量 `t` 的值开始，丢掉前一步的值（《[求值](evaluation_cn.md#passing)》 第 2 节）。
- 循环是递归写的 `def`，语言没有循环的语法。在尾位置调用自己的 `def` 不算层，循环的次数不受限制（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。

```tenon
l |> (union id (filter (id > 1)))                # [1, 2, 2]
l |> (first (filter (id > 5)) (map inc))         # [2, 3]
```

<a id="flow"></a>
### 模块 std.flow

`std.flow` 只有一个定义，是把值原样交给下一步的接点，每个程序都打开它：

```text
(def @export @junction (apply step x) (step x))   # (apply step:a->b x:a) b
```

- 所以不写接点的程序里 `3 |> inc` 就是 `(inc 3)`。它什么也不转换，也不逐个取列表的元素：`[1, 2] |> inc` 是错误，`[1, 2] |> (list.map inc)` 是 `[2, 3]`。
- 程序自己写的或导入的接点，在两者谁也不比谁具体的地方先于它（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）：有 `(def @junction (map step l) (list.map step l))` 时，`[1, 2] |> id` 走 `map`，`[1, 2] |> list.length` 走 `apply`，因为只有它合适。
- 不想让值默认交过去的文件写 `(import @qualified std.flow)`（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- 每个程序都打开的两个模块同样近，所以宿主的库若让每个程序打开一个模块、它又导出同样类型的接点，没有关掉其中一个的程序就都报错：库不要再写自己的这一个。

<a id="num"></a>
## 5. 模块 std.num

数的类型、比较和算术、条件、数之间的转换。

```text
(foreign num word)
(literal integer num)
(foreign f64 float)
(literal float f64)
(foreign u8 word)
(foreign u16 word)
(foreign u32 word)
(foreign u64 word)
(foreign i8 word)
(foreign i16 word)
(foreign i32 word)
(foreign f32 float)
(literal integer u8 num.u8_literal)
...
(literal integer i32 num.i32_literal)
(literal float f32 num.f32_literal)
(extern @pure (num.u8_literal @literal digits) u8)
...
(extern @pure (num.f32_literal @literal digits) f32)
(infix left 1 ||)
(infix left 2 &&)
(prefix 3 !)
(infix none 4 == != < <= > >=)
(infix left 5 + - | ^)
(infix left 6 * / % & << >>)
(prefix 7 - ~)
(extern @pure (num.inf) f64)
(extern @pure (num.nan) f64)
(extern @prefix @pure (num.! a:num) num)
(trait @equality (eq a) @pure (== x:a y:a) num)
(trait @order (ord a) @pure (< x:a y:a) num @pure (<= x:a y:a) num)
(trait (plus a) @pure (+ x:a y:a) a)
(trait (arith a) @pure (- x:a y:a) a @pure (* x:a y:a) a @pure (/ x:a y:a) a @pure (% x:a y:a) a @prefix @pure (- x:a) a)
(trait (bitwise a) @pure (& x:a y:a) a @pure (| x:a y:a) a @pure (^ x:a y:a) a @pure (<< x:a n:a) a @pure (>> x:a n:a) a @prefix @pure (~ x:a) a)
(trait (number a) @pure (bits x:a) num @pure (float_value x:a) f64 @pure (kind x:a) num)
(trait (zero a) @pure (zero) a)
(trait (power a) @pure (abs x:a) a @pure (pow x:a n:a) a)
(impl @structural (eq num) (extern @pure (== x:num y:num) num))
(impl @structural (eq f64) (extern @pure (== x:f64 y:f64) num))
(impl @structural (eq [a]) (extern @pure (== x:[a] y:[a]) num where a: eq))
(impl @structural (eq a?) (extern @pure (== x:a? y:a?) num where a: eq))
(impl (ord num) (extern @pure (< x:num y:num) num) (extern @pure (<= x:num y:num) num))
(impl (ord f64) (extern @pure (< x:f64 y:f64) num) (extern @pure (<= x:f64 y:f64) num))
(impl (plus num) (extern @pure (+ x:num y:num) num))
(impl (plus f64) (extern @pure (+ x:f64 y:f64) f64))
(impl (arith num)
  (extern @pure (- x:num y:num) num)
  (extern @pure (* x:num y:num) num)
  (extern @pure (/ x:num @nonzero divisor:num) num)
  (extern @pure (% x:num @nonzero divisor:num) num)
  (extern @prefix @pure (- @signed x:num) num))
(impl (arith f64)
  (extern @pure (- x:f64 y:f64) f64)
  (extern @pure (* x:f64 y:f64) f64)
  (extern @pure (/ x:f64 y:f64) f64)
  (extern @pure (% x:f64 y:f64) f64)
  (extern @prefix @pure (- x:f64) f64))
(impl @structural (eq T) ...)  (impl (ord T) ...)  (impl (plus T) ...)  (impl (arith T) ...)   # T 是 u8 u16 u32 u64 i8 i16 i32 f32
(impl (bitwise T)   # T 是 num u8 u16 u32 u64 i8 i16 i32
  (extern @pure (& x:T y:T) T) (extern @pure (| x:T y:T) T) (extern @pure (^ x:T y:T) T)
  (extern @pure (<< x:T n:T) T) (extern @pure (>> x:T n:T) T) (extern @prefix @pure (~ x:T) T))
(impl (number T) (extern @pure (bits x:T) num) (extern @pure (float_value x:T) f64) (extern @pure (kind x:T) num))   # T 是十个数类型
(impl (zero T) (extern @pure (zero) T))   # T 是十个数类型
(impl (power T) (extern @pure (abs x:T) T) (extern @pure (pow x:T n:T) T))   # T 是十个数类型
(extern @pure (num.min x:a y:a) a where a: ord)
(extern @pure (num.max x:a y:a) a where a: ord)
(extern @pure (num.div a:num b:num) num?)
(extern @pure (num.num x:a) num where a: number)
(extern @pure (num.T x:a) T where a: number)   # T 是 u8 u16 u32 u64 i8 i16 i32 f64 f32
(extern (num.if c:a->num @tail p:a->b @tail q:a->b x:a) b)
@inline (num.!= x:a y:a) num where a: eq
@inline (num.&& a:num b:num->num) num
@inline (num.|| a:num b:num->num) num
@inline (num.> x:a y:a) num where a: ord
@inline (num.>= x:a y:a) num where a: ord
```

**数的类型**

| 类型 | 值 | 载体 | 字面量 |
|---|---|---|---|
| `num` | 64 位有符号（补码）整数，-2^63 到 2^63 - 1 | `word` | 不带后缀的整数 |
| `u8 u16 u32 u64` | 8、16、32、64 位无符号整数 | `word` | 后缀：`200u8` |
| `i8 i16 i32` | 8、16、32 位有符号（补码）整数 | `word` | 后缀：`5i32`、`0xff_i8` |
| `f64` | IEEE 754 的双精度浮点数 | `float` | 不带后缀的浮点数：`1.5`、`2.0e-3` |
| `f32` | IEEE 754 的单精度浮点数 | `float` | 后缀：`1.5_f32` |

- `num` 就是 Rust 的 `i64`，没有类型 `i64`。
- 不同的数类型不混算、不混比；数的类型之间只经转换函数显式转换（下面）。
- 整数模 2^n 回绕，n 是类型的位宽（`num` 是 64）；`/` 向 0 截断，`%` 的符号同左边，除数为 0 时 `a / 0` 是 0，`a % 0` 是 `a`。除数写成字面量 0 是检查错误（《[表达式](expressions_cn.md#arithmetic)》 第 2 节）。
- `f64`、`f32` 照 IEEE 754：除以 0 得 `inf`、`-inf` 或 `nan`，不是错误；`f32` 每次运算按单精度舍入。

**trait `number`** 描述数，转换函数读它。

| 方法 | 给出 |
|---|---|
| `bits` | 整数的 64 位补码（有符号的符号扩展）；浮点数给出它等于的 `f64` 的位 |
| `float_value` | 离它最近的 `f64`（`f32` 无损扩展） |
| `kind` | 0 无符号、1 有符号、2 浮点 |

**转换**：每个数类型 `T` 有同名的函数 `(T x:a) T where a: number`，收任何数类型，结果逐位同 Rust 的 `x as T`。

- 整数之间保留位，截到宽度，从有符号的类型符号扩展。
- `num` 和 `u64` 照位转换：2^63 起的 `u64` 的 `(num x)` 是负数。
- 浮点到整数向 0 取整，在类型的两端饱和；NaN 是 0。
- 到浮点是最近的那个。

```tenon
(u8 300)          # 44
(u8 (-1i32))      # 255
(num (-1i8))      # -1
(u64 (-1))        # 18446744073709551615
(u8 (-1.5))       # 0
(i32 inf)         # 2147483647
(f32 16777217)    # 16777216.0
(f32 1.0e300)     # inf
```

**说出有没有的除法**：`(div a b)` 是作 `num?` 的 `a / b`，`b` 为 0 时是 none：`(else 0 (div 7 n))`。

**零、绝对值和幂**

- trait `zero` 有一个没有参数的方法 `zero`：类型的零，由它去的地方说出类型（`x:u64 = zero`、`(else zero o)`）。数类型有它（`0`、`0.0`），文本（`""`，`io`）和列表（`[]`，`list`）也有：有 `+` 的类型都有。`list.sum` 从它起（第 3 节）。
- trait `power` 有 `(abs x)`，去掉符号的 `x`，和 `(pow x n)`，`x` 的 `n` 次幂，`n` 和 `x` 同类型。十个数类型都有它。
  - 整数和它们别的运算一样回绕：`(pow 2 64)` 是 0，有符号类型的最小值的 `abs` 是它自己（`(abs (-128i8))` 是 `-128`）。负的 `n` 给出向 0 取整的 `1 / x^-n`：`x` 为 1 时是 1，`x` 为 -1 时照 `n` 的奇偶是 1 或 -1，其他都是 0（`x` 为 0 时也是，同 `x / 0` 是 0）。`(pow 0 0)` 是 1。
  - 浮点数的 `abs` 清掉符号位（`(abs (-0.0))` 是 `0.0`，NaN 仍是 NaN），`pow` 是 libm 的 `pow`（`f32` 是 `powf`），所以进程里的运行和编译成 Rust 的代码在每台机器上给出相同的位。
- `(min x y)` 在 `y < x` 时是 `y`，否则是 `x`；`(max x y)` 在 `x < y` 时是 `y`，否则是 `x`：两个相等时是第一个，有 NaN 时（它不在谁之前）是 `x`。它们收有 `ord` 的任何类型。一个列表的 `list.min`、`list.max` 是同名的别的函数（第 3 节）。

**位**

- trait `bitwise` 有 `x & y`、`x | y`、`x ^ y`，移位 `x << n`、`x >> n`，和前缀的 `~x`，对类型位宽里的各位（补码）。八个整数类型有它；浮点数、文本、列表报错。两边是同一类型，移位的位数 `n` 也是。
- `>>` 对有符号的类型保留符号，对无符号的补 0。位数达到或超过位宽时所有的位都移出去：得 0，负数的 `>>` 得 -1（`(1u8 << 8u8)` 是 0，`(-5 >> 64)` 是 -1）。负的位数算 0。
- **条件是数，所以把 `a && b` 写成 `a & b` 不是类型错误**：`2 && 1` 是 1，因为两个都为真，而 `2 & 1` 是 0。条件用 `&&`、`||` 连起来，它们在第一个已经定下结果时也不求第二个。

```tenon
(print (6 & 3) (6 | 3) (6 ^ 3) ~6 (1 << 4) (-16 >> 2) ~0xf0u8)   # 写出 2 7 5 -7 16 -4 15
(print (6 & 1 == 0) (1 | 2 << 2) (2 && 1) (2 & 1))                # 写出 1 9 1 0
```

**运算符**

- 级别：`||` 1、`&&` 2、`!` 3（前缀）、比较 4（不结合，`a < b < c` 是错误）、`+ - | ^` 5、`* / % & << >>` 6，都左结合，`-`、`~` 7（前缀）。同 Go 一样，`& << >>` 和 `*` 同级，`| ^` 和 `+` 同级，所以 `x & 1 == 0` 是 `(x & 1) == 0`。`!a < b` 是 `!(a < b)`，`!a && b` 是 `(!a) && b`，`-a * b` 是 `(-a) * b`（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。
- `inf`、`nan` 是没有参数的 `extern`：`inf` 是 `f64` 的 +∞，比别的 `f64` 都大；`-inf` 是 −∞；`nan` 是 NaN，和谁都不相等，连它自己。
- 数不是 0 时条件为真，负数也是。`! && ||` 是条件，得 1 或 0；`&&`、`||` 从左到右短路（第 1 节）。
- `(if C a b)` 对 `x` 求 `C`，真时运行 `a`，否则运行 `b`（什么都不做就写 `id`），给出它给出的值；两个分支给同一个类型，条件读整个 `x`，一个列表就是整个列表。`a`、`b` 带 `@tail`：`if` 在尾位置时，运行的分支也在尾位置。它属于 num，同用它写的条件 `&&`、`||` 一样。
- 各运算给出什么（回绕、除以 0）见《[表达式](expressions_cn.md#arithmetic)》 第 2 节；运算符表达式怎样读见同一文件第 1 节。

```tenon
(print (5 - 7) (div 7 2) (div 7 0) (-1) (1 < 2 && 2 < 3))   # 写出 -2 3 none -1 1
l |> (if (any (id > 1)) (map inc) id)            # [2, 3]
l |> (id != 1)                                   # [0, 1]
```

<details>
<summary>例子</summary>

```tenon
(print 0xff_i8 (-(-128i8)) (-7 / 2) (-7 % 2) (7u8 / (u8 0)) (-1u64))   # 写出 -1 -128 -3 -1 0 18446744073709551615
(print (1.0 / 0.0) (0.0 == -0.0) 0.1_f32 (f64 0.1_f32))             # 写出 inf 1 0.1 0.10000000149011612
```

</details>

<details>
<summary>细节</summary>

**数的类型**

- 十个都放在 `num` 里，因为字面量的绑定只在打开的模块里看得见（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。

**`num`**

- 没有无穷（不限由库定义，《[变量与作用域](variables_cn.md#global-values)》 第 2 节）。
- `(literal integer num)` 让它是不带后缀的整数字面量的类型（《[词法和语法](syntax_cn.md#literals)》 第 8 节）；值是核心照 Rust 类型 `i64` 的位宽和符号从数字读出的数。

**`f64`**

- `(literal float f64)` 让它是不带后缀的浮点字面量的类型；值是核心读出的 `f64`，直接用。
- 运算照 IEEE 754：
  - `+ - * /` 按 IEEE 舍入；除以 0 给出 `inf`、`-inf`，`0.0 / 0.0` 给出 `nan`，都不是错误；
  - `%` 是向 0 取整的除法剩下的，同 IEEE 754 的 `fmod`，符号同 `x`；`x % 0.0` 是 `nan`；
  - 前缀的 `-` 翻转符号（`-0.0` 是负零）；
  - `==` 照 IEEE 比较：`nan` 和谁（连它自己）都不相等，`0.0 == -0.0` 是 1；
  - `<`、`<=` 在有 `nan` 时给出 0，所以和 `nan` 比较时 `== < <= > >=` 都给出 0，`!=` 给出 1，同 IEEE。
- `(eq f64)` 标 `@structural`，所以 `distinct`、`same`、`first` 和备忘的比较用的是同一个相等；没有按位的相等。`distinct` 留下每个 `nan`，把 `0.0`、`-0.0` 当作一个。
- 代码是 `tenon_std::float` 的有类型宿主函数。

**`u8 u16 u32 u64 i8 i16 i32`**

- 机器字存的是 Rust 的 `x as u64`：无符号的零扩展、有符号的符号扩展到 64 位。编译后是 Rust 的同名类型。
- 字面量带类型名作后缀；以 a–f 开头的后缀要 `_`（`0xff_i8`，《[词法和语法](syntax_cn.md#literals)》 第 8 节）。
  - 十进制字面量是类型里的一个数，有符号的类型连同紧挨在数字前的 `-`：`-128i8` 是最小的 `i8`，`128i8` 是错误。
  - 十六进制字面量是类型位宽里的各位：`0xff_i8` 是 -1。
  - 都不是的是读入错误，报在字面量上。`num` 也是这样。
- 运算都回绕（模 2^n）：
  - `+ - *` 同 Rust 的 `wrapping_*`；
  - 除以 0 得 0，最小值除以 -1 回绕成最小值；
  - 前缀 `-` 是回绕的取负：`-(-128i8)` 是 -128；
  - 有符号的按有符号比较。
- `show` 写十进制，不带后缀，负数带 `-`。
- `eq` 标 `@structural`。

**`f32`**

- 进程里是值无损扩展成的 `f64`；编译后是 Rust 的 `f32`。
- 字面量带后缀 `f32`（`1.5_f32`）。浮点的后缀和整数的分开绑定，所以 `5_f32` 是未知的后缀。
  - 值是离数字最近的 `f32`；太小的舍入成 `0.0`。
  - 超过最大的有限 `f32` 是读入错误。
- 运算同 `f64`，只是每次运算按单精度舍入（就是 Rust 的 `f32` 运算）。
- `show` 同 `f64` 的写法，数字是读回来是同一个 `f32` 的最短的那些：`0.1_f32` 写 `0.1`，`f64` 写 `0.10000000149011612`。
- `eq` 标 `@structural`。

**字面量的转换函数**（`num.u8_literal` 等）

- 它们是带一个 `@literal` 参数的 `@pure` `extern`，程序不能调用。
- 检查读到字面量时就调用它一次（装了它的代码时）；它不收的数字是那时的读入错误。有符号类型的函数连同数字收到 `-`。
- 程序开始时再转换一次。

**trait `number`**

- 十个数类型都实现它（Rust 是 `tenon_std::num::Number`）。

**转换**

- 代码按 `kind` 从 `u64`、`i64` 或 `f64` 走一条 `as`。整数不经 `f64` 中转，没有两次舍入：`(f32 x)` 对 `num` 的 `x` 就是 Rust 的 `x as f32`。
- 类型和函数是不同的名字空间，函数 `num` 和类型 `num`、函数 `f64` 和类型 `f64`、模块 `std.f64` 并存：`(f64 3)` 是函数，`f64.round` 是模块 `std.f64` 的 `round`。
- `(def (twice x) (f64 x) * 2.0)` 的签名是 `(twice x:a) f64 where a: number`。

**运算符**

- 程序从开头起看得见这些级别的声明，导入 `num` 的登记的源从 import 起；另一个看得见的声明给同一个符号（同为中缀或同为前缀）是错误。
- `inf`、`nan` 是 `tenon_std::float::inf`、`nan`；`0.0 / 0.0` 也是 `nan`。
- `!`、`div` 和 `eq`、`ord`、`plus` 的 `text` 实现的代码是 `tenon_std::num` 的有类型宿主函数（第 1.2 节），同别的内置函数一样调用。`f64` 的在 `tenon_std::float`，`f32` 的在 `tenon_std::float::f32`，整数类型的在 `tenon_std::int::u8`……`int::i32`，`num` 的在 `int::i64`。
- `&&`、`||` 是 `if` 上的 `@inline` 定义：`(def @inline (&& a b) (if (a == 0) 0 (if b 1 0 a) a))`、`(def @inline (|| a b) (if (a == 0) (if b 1 0 a) 1 a))`。`b` 读所在这一步的值，不读 `if` 交给它的 `a`（《[求值](evaluation_cn.md#operator-reading)》 第 5 节）。
- `!= > >=` 是 `@inline` 定义：`(def @inline (!= x y) !(x == y))`、`(def @inline (> x y) y < x)`、`(def @inline (>= x y) y <= x)`。
- trait `eq`、`ord`、`plus`、`arith` 和它们的实现写在这里；元组的 `eq`、`ord` 是核心的规则：《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节。
- `@equality`、`@order` 标出核心用的那两个 trait：`==`、`distinct`、`same`、`first` 用 `eq`，`<`、`<=` 用 `ord`。

**`zero` 和 `power`**

- 它们的 Rust trait 是 `tenon_std::num::Zero`（`zero`，只收上下文）和 `tenon_std::num::Power`（`abs`、`pow`）；`list.sum` 收 `plus` 和 `zero` 的字典。
- 程序的类型经 `impl` 有它们：`(impl (zero box) (def (zero) (bx 0)))`。
- `(print zero)` 报错，类型没有东西说出的每个方法调用都是：`zero needs zero for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE`。

**`bitwise`**

- 它的 Rust trait 是 `tenon_std::num::Bitwise`：`and`、`or`、`xor`、`shl`、`shr`、`not`。程序的类型经 `impl` 有它。
- 一串符号是一个记号，所以 `~-1` 以运算符名 `~-` 开头；写 `~(-1)`。
- 在类型里 `|`、`<`、`>` 写和类型（《[词法和语法](syntax_cn.md#types)》 第 4 节）；两种用法碰不到一起。
- 每个程序都看得见这些声明，所以自己声明前缀的 `~` 或中缀的 `& | ^ << >>` 之一报错，同 `+`；源不导入 `num` 的库可以声明，写它的运算符时带上模块（《[名字和模块](modules_cn.md#registered-only)》 第 7 节）。

**报错**

- `1.5 & 1.0: f64 has no bitwise`
- `1u8 << 1 has operands of two types: u8 and num; write 1u8`
- `^ is declared infix twice here: num (infix left 5) and program (infix left 5)`：程序里自己写 `(infix left 5 ^)`
- `1 + 1.5 has operands of two types: num and f64`（检查错误）
- `1.5 == 1 compares f64 and num`
- `1i32 + 1 has operands of two types: i32 and num; write 1i32`
- `x / 0: / takes no literal 0 as its divisor`
- `256u8: number too large; u8 literals are at most 255`, `255i8: number too large; i8 literals are at most 127`, `-129i8: number too small; i8 literals are at least -128`, `0x100_i8: number too large; i8 literals are at most 0xff in hexadecimal`
- `9223372036854775808: number too large; num literals are at most 9223372036854775807`
- `1.0e39_f32: number too large; f32 literals are at most 3.4028235e38`
- `u8_literal converts literals; a program does not call it`
- `abs: text has no power`
- `pow takes n:num here, for n:a; 0.5 gives f64, not a num: write a value of type num`：`(pow 2 0.5)`

</details>

<a id="io"></a>
## 6. 模块 std.io

文本，程序写出和检查的。

```text
(foreign text str)
(literal string text io.of_literal)
(extern @pure (io.of_literal @literal s) text)
(extern (io.print x:a...) where a: show)
(extern (io.assert c:num msg:text))
(trait @display (show a) @pure (show x:a) text)
(impl @structural (show num) (extern @pure (show x:num) text))
(impl (show f64) (extern @pure (show x:f64) text))
(impl (show T) (extern @pure (show x:T) text))   # T 是 u8 u16 u32 u64 i8 i16 i32 f32
(impl @structural (eq text) (extern @pure (== x:text y:text) num))
(impl (plus text) (extern @pure (+ x:text y:text) text))
(impl (ord text) (extern @pure (< x:text y:text) num) (extern @pure (<= x:text y:text) num))
(impl @structural (show text) (extern @pure (show x:text) text))
(impl (show [a]) (extern @pure (show x:[a]) text where a: show))
(impl (show a?) (extern @pure (show x:a?) text where a: show))
```

| 函数 | 含义 |
|---|---|
| `text` | 文本；`(literal string text io.of_literal)` 让它是字符串字面量的类型。`x + y` 把两段文本接起来，`x` 在前（`plus` 的实现） |
| `of_literal` | 字符串字面量的转换：程序开始时把每个字符串字面量写的内容变成 `text`（`tenon_std::io::of_literal`，收 `&str`）；参数标 `@literal`，程序不能调用（《[词法和语法](syntax_cn.md#literals)》 第 8 节） |
| `(print X ...)` | 没有返回值：逐个照值的类型的 `show` 写出，用空格隔开、换行结尾，收到的值原样传下（下面） |
| `(assert C "MSG")` | 没有返回值：求一次 `C`，不是 0 时收到的值原样传下；是 0 时这次运行以错误 `MSG` 结束（运行时错误，和其他错误一样返回，不 panic，《[检查与警告](errors_cn.md#runtime)》） |
| `show` | trait `show` 的方法：值的写法，`print` 和程序的值用它（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节） |

```tenon
l |> (print "l" l (show 3)) |> (assert (any 1) "empty")    # 写出 l [1, 2] 3，给出 [1, 2]
(print "x") |> (assert 0 "stop")                          # 错误：stop
```

- 第二项写出 `x`，然后它的运行以错误 `stop` 结束。
- `print` 先按写出的顺序求出各个值，再逐个照它的类型的 `show` 写出（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）：文本原样，列表写成 `[a, b, ...]`，none 写 `none`。
- 写到运行的输出口（`Cx::output`，《[宿主怎样登记](host_cn.md)》 第 4、6 节）；宿主没给时是 stderr。
- 整数类型的 `show` 写十进制，负数带 `-`；`f64`、`f32` 写出读回来是同一个值的最短的文本，总带小数点。

<details>
<summary>细节</summary>

**`print`**

- 每个值：
  - 表达式求值后照它的类型的 `show` 写：`(print 1 + 2 1.5 * 2.0 3u8)` 写 `3 3.0 3`；
  - 文本原样；
  - 变量和步骤（调用、括号里的管线）按它的值写（《[值、类型和管线](pipeline_cn.md#equality-printing)》 第 5 节）：列表写成 `[a, b, ...]`，一个元素只写那个元素，none 写 `none`，类型定义的值照它的 `show`；
  - 别的名字照表达式读；不是变量、函数的名字是未知的名字。
- 单独写的函数名照《[求值](evaluation_cn.md#bare-names)》 第 4 节的规则：
  - 只少最后一个参数、又有上一步的输出时求值，写出结果；在列表上 `l |> (print inc)` 照接点的规则 map，写 `[2, 3]`；
  - 否则是函数值（程序顶层开头没有上一步的输出）。函数类型没有 `show`，检查报错；函数变量、给出函数值或含函数值的值的写法也一样。

**`show`**

- `num` 的实现写十进制，负数带 `-`（最大的数写 `9223372036854775807`）。
- 别的整数类型的写十进制，不带后缀。
- 元组的由语言的规则给出，写成 `(a, b, ...)`。
- `f64` 读回来还是浮点字面量：
  - 取 Rust 的 `{:?}`：最短的能读回的十进制数字，绝对值小于 `1.0e-4` 或不小于 `1.0e16` 时写指数；
  - 它在指数前没有小数点时（`1e20`、`1e-7`）补上 `.0`；
  - `-0.0` 写 `-0.0`；
  - 无穷和 NaN 写 `inf`、`-inf`、`nan`，负数带 `-`。这几种读回来也是同一个值：`-1.5` 是前缀的 `-` 作用在 `1.5` 上，`-inf` 作用在 `inf` 上，`nan` 是 `num` 的 `nan`（第 5 节）；
  - 不标 `@structural`。
- `f32` 的同样，数字是 Rust 对 `f32` 的 `{:?}`（读回来是同一个 `f32` 的最短的数字）。

| `f64` 的值 | 写成 |
|---|---|
| 1 | `1.0` |
| 0.1 | `0.1` |
| 10^15 | `1000000000000000.0` |
| 10^16 | `1.0e16` |
| 10^20 | `1.0e20` |
| 10^-5 | `1.0e-5` |
| 1.5 * 10^300 | `1.5e300` |
| 最小的正数 | `5.0e-324` |

**报错**

- `print writes inc: num->num has no show: function values have no impls`
- `unknown name zzz`

</details>

<a id="f64"></a>
## 7. 模块 std.f64

浮点数取整到整数值，开方、`exp` 和对数。

- 类型 `f64`、它的字面量、运算符、`inf`、`nan` 和数之间的转换在 `num`、`io` 里（第 5、6 节），每个程序都看得见。
- 这个模块没有库打开。程序写 `(import std.f64)` 后用短名，或 `(import @qualified std.f64)` 后写全名 `f64.round`。

```text
(extern @pure (f64.round x:f64) f64)
(extern @pure (f64.floor x:f64) f64)
(extern @pure (f64.ceil x:f64) f64)
(extern @pure (f64.sqrt x:f64) f64)
(extern @pure (f64.exp x:f64) f64)
(extern @pure (f64.ln x:f64) f64)
```

| 函数 | 含义 |
|---|---|
| `(round X)` | 最近的整数值，正好一半时离 0 远的那个（`2.5` 给 `3.0`，`-2.5` 给 `-3.0`），仍是 `f64`；无穷和 NaN 原样 |
| `(floor X)`、`(ceil X)` | 不大于、不小于 `X` 的最大、最小的整数值，仍是 `f64`（`floor (-1.5)` 是 `-2.0`）；无穷和 NaN 原样 |
| `(sqrt X)` | 平方根，照 IEEE 754 舍入；`-0.0` 给 `-0.0`，比它小的给 NaN |
| `(exp X)` | e 的 `X` 次幂；大约超过 709.78 时是 `inf`，`-inf` 给 `0.0` |
| `(ln X)` | 自然对数；`0.0` 和 `-0.0` 给 `-inf`，小于 0 给 NaN |

- 它们只收 `f64`；`f32` 先转成 `f64`（无损）。取整后要 `f32` 再转回去：`(f32 (round (f64 x)))`。
- 要整数类型时用转换函数，它们饱和（第 5 节）：`(num (round x))`、`(i32 (floor x))`。
- `sqrt`、`exp`、`ln` 是 Rust 包 `libm` 的，不是机器自己的库的，所以进程里的运行和编译成 Rust 的代码给出相同的位，在每台机器上都是。它们不都是正确舍入的：`(exp 1.0)` 是 `2.7182818284590455`，比离 e 最近的 `f64` 大末位的一个单位。
- `f64` 的 `abs`、`pow` 是 `num` 的 trait `power` 的（第 5 节），每个程序都看得见。

```tenon
(import std.f64)
(print (round 2.5) (num (round 2.5)) (floor (-1.5)) (num (ceil (-1.5))) (num 2.7) (num nan))   # 写出 3.0 3 -2.0 -1 2 0
(print (sqrt 2.0) (ln 1.0) (exp 0.0) (sqrt (-1.0)) (pow 2.0 0.5) (abs (-1.5)))   # 写出 1.4142135623730951 0.0 1.0 nan 1.4142135623730951 1.5
```

<details>
<summary>细节</summary>

- 这个模块不打开，因为它的 `round` 等短名会和程序自己的定义冲突（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- 模块 `std.f64` 和 `num` 的函数 `f64` 并存。
- Rust 代码在 `tenon_std::float`；源写 `(rust tenon_std::float)`，因为 Rust 的模块名 `f64` 会遮住原生类型 `f64`。
- `sqrt`、`exp`、`ln` 和 `f64`、`f32` 的 `abs`、`pow` 调用不带机器专用代码构建的 `libm`。

**报错**

- `unknown name round; round is f64.round, which this program does not import: (import std.f64)`：两种导入都不写时写 `round`
- `unknown name round; round is not opened: write f64.round`：写了 `(import @qualified std.f64)` 后写 `round`
- `round takes x:num; 2.5 gives f64, not a num`：打开了 `f64` 又自己定义 `(def (round x:num) x)` 的程序里写 `(round 2.5)`，不带模块的 `round` 是程序自己的

</details>

<a id="text"></a>
## 8. 模块 std.text

拆开文本、把文本接起来，把数写成十六进制、二进制和固定的小数位数。

- 类型 `text`、它的字面量、`+`、`==`、`<` 和 `show` 在 `io` 里（第 6 节），每个程序都看得见。
- 这个模块和 `f64` 一样没有库打开（第 7 节）：程序写 `(import std.text)`，或写 `(import @qualified std.text)` 后用全名。写 `(import std.text)` 时也看得见 `list.length`，单独的 `length` 是哪个由类型选（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）：`(length "abc")` 是 `text.length`，`(length [1])` 是 `list.length`。
- 位置从 0 起数字符（Unicode 标量值），不数字节。

```text
(extern @pure (text.length s:text) num)
(extern @pure (text.split sep:text s:text) [text])
(extern @pure (text.join sep:text l:[text]) text)
(extern @pure (text.find part:text s:text) num?)
(extern @pure (text.slice from:num to:num s:text) text)
(extern @pure (text.reverse s:text) text)
(extern @pure (text.take n:num s:text) text)
(extern @pure (text.drop n:num s:text) text)
(extern @pure (text.upper s:text) text)
(extern @pure (text.lower s:text) text)
(extern @pure (text.trim s:text) text)
(extern @pure (text.starts_with part:text s:text) num)
(extern @pure (text.ends_with part:text s:text) num)
(extern @pure (text.contains part:text s:text) num)
(extern @pure (text.replace from:text to:text s:text) text)
(extern @pure (text.lines s:text) [text])
(extern @pure (text.repeat n:num s:text) text)
(extern @pure (text.parse s:text) num?)
(extern @pure (text.parse_f64 s:text) f64?)
(extern @pure (text.hex x:a) text where a: bitwise + number)
(extern @pure (text.bin x:a) text where a: bitwise + number)
(extern @pure (text.fixed digits:num x:f64) text)
```

| 函数 | 含义 |
|---|---|
| `(length S)` | 字符的个数 |
| `(split SEP)` | 出现 `SEP` 的各处之间的部分，空的也算：`"a,,b"` 用 `","` 拆开是 `[a, , b]`；没有 `SEP` 的文本只有它自己一部分。`(split "")` 给出各个字符 |
| `(join SEP)` | 列表里的文本按顺序接起来，每两个之间放 `SEP`；空列表给出 `""`。`(join SEP (split SEP S))` 就是 `S` |
| `(find PART)` | `PART` 第一次出现的位置，给出 `num?`：没有时是 none；`""` 是 0 |
| `(slice FROM TO)` | 从位置 `FROM` 到 `TO` 的字符，不含 `TO`。负的位置从末尾倒数，同 Python：`-1` 是最后一个字符，所以 `(slice (-2) (text.length s))` 是最后两个。超出两端的位置算到那一端为止；`TO` 不在 `FROM` 之后时结果是 `""` |
| `reverse` | 各个字符，最后一个在前 |
| `(take N)`、`(drop N)` | 前 `N` 个字符，和它们之后的；负的 `N` 算 0，超过长度的算长度 |
| `upper`、`lower` | 每个字母照 Unicode 的对应变成大写、小写；一个可能变成几个（`"straße"` 给出 `"STRASSE"`） |
| `trim` | 去掉开头和末尾的空白，照 Unicode 说的空白（空格、制表符、换行、`"　"`）；中间的留着 |
| `(starts_with PART)`、`(ends_with PART)` | 文本以 `PART` 开头、结尾时为 1；`""` 在每个文本的两端 |
| `(contains PART)` | `PART` 出现在文本里某处时为 1；`""` 是 1 |
| `(replace FROM TO)` | 出现 `FROM` 的各处换成 `TO`，从头起，各处不重叠（`"aaa"` 里的 `"aa"` 换成 `"b"` 是 `"ba"`）；空的 `FROM` 在每个字符前和末尾（`"ab"` 用 `"-"` 给出 `"-a-b-"`） |
| `lines` | 各行：换行（`"\n"`）之间的部分，紧挨在换行前的一个 `"\r"` 去掉，最后一个换行之后不算一个空行；`""` 给出 `[]` |
| `(repeat N)` | 文本一个接一个写 `N` 遍；`N` 小于 1 时是 `""` |
| `parse` | 文本用十进制写出的 `num`，数字前有没有 `+` 或 `-` 都行，给出 `num?`：别的文本（空格、小数点、`0x`、`_`）和超出 `num` 范围的数是 none |
| `parse_f64` | 最接近文本用十进制写出的数的 `f64`，有没有符号、小数点、指数都行（`"2"`、`"-1.5e3"`、`".5"`），或者不分大小写的 `inf`、`infinity`、`nan`，给出 `f64?`：别的文本（空格、`_`、后缀）是 none。超出最大的 `f64` 的数给出无穷。`show` 给 `f64` 写出的每个文本都读回同一个值 |
| `hex`、`bin` | 任何整数类型的数的十六进制（小写）、二进制写法，不带前缀，前面不补零：`(hex 255)` 是 `"ff"`，`(bin 6)` 是 `"110"`，0 都写成 `"0"`。负数前面带 `-`：`(hex (-16))` 是 `"-10"` |
| `(fixed DIGITS)` | `f64` 的十进制写法，小数点后恰好 `DIGITS` 位，从不写指数：`(fixed 2 1.5)` 是 `"1.50"`。`DIGITS` 小于 1 时不写小数点：`(fixed 0 2.5)` 是 `"3"`。无穷和 NaN 同 `show` 的写法 |

```tenon
(import @qualified std.text)
"a,b,,c" |> (text.split ",") |> print |> (text.join "-")   # 写出 [a, b, , c]，给出 "a-b--c"
(text.split "" "abc")                                       # [a, b, c]
s = "name: 中文"
(print (text.length s) (text.find ": " s) (text.find "x" s))   # 写出 8 4 none
(else 0 (text.find ": " s)) |> (text.slice (id + 2) (text.length s) s)   # "中文"
(print (text.upper "ab") (text.trim "  a  ") (text.replace "," ";" "a,b") (text.repeat 3 "-"))   # 写出 AB a a;b ---
(print (text.parse "42") (text.parse "4.2") (text.starts_with "a" "ab") (text.contains "x" "ab"))   # 写出 42 none 1 0
(print (text.parse_f64 "4.2") (text.parse_f64 "1e3") (text.parse_f64 "4,2"))   # 写出 4.2 1000.0 none
(print (text.hex 255) (text.bin 6) (text.hex (-16)) (text.hex (u8 (-16))) ("0x" + (text.hex 48879)))   # 写出 ff 110 -10 f0 0xbeef
(print (text.fixed 2 3.14159) (text.fixed 2 1.5) (text.fixed 0 2.5) (text.fixed 1 (-0.25)) (text.fixed 2 (f64 3)))   # 写出 3.14 1.50 3 -0.3 3.00
```

- `length`、`find`、`slice` 都从头走过文本，花费随文本的长度增长。
- 文本的 `reverse`、`take`、`drop`、`slice`、`find`、`contains`、`starts_with`、`ends_with` 和 `list` 的并存；由类型选（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）：`(contains "b" "abc")` 是 `text.contains`，`(contains "b" ["a", "b"])` 是 `list.contains`，`(take 2 "abc")` 是 `text.take`。没写 `(import std.text)` 时只有 `list` 的。没写类型的参数只由这样的函数收时，`def` 要写出它的类型：写了 `(import std.text)` 后 `(def (first2 s) (take 2 s))` 报错。
- `hex`、`bin` 收有 `bitwise` 和 `number` 的类型（第 5 节），也就是整数：`(hex 1.5)` 报错。只有有符号的类型会写出 `-`，所以先转换成无符号的类型，写出的就是负数的各位（补码），位宽是那个类型的：`(hex (u8 (-16)))` 是 `"f0"`，`(hex (u64 (-16)))` 是 `"fffffffffffffff0"`。
- `fixed` 对 `f64` 的精确值舍入，正好一半时远离 0，同 `f64.round`：`(fixed 1 0.25)` 是 `"0.3"`；而 `(fixed 2 1.005)` 是 `"1.00"`，因为最接近 1.005 的 `f64` 比它小。舍入成 0 的负数留着 `-`：`(fixed 1 (-0.01))` 是 `"-0.0"`。别的数类型先转换：`(fixed 2 (f64 x))`。
- 比内存能装的还长的 `repeat` 会用尽内存，这结束进程，同 `list.range`（第 3 节）。

<details>
<summary>细节</summary>

- Rust 代码在 `tenon_std::text`。

**报错**

- `unknown name split; split is text.split, which this program does not import: (import std.text)`：两种导入都不写时写 `split`
- `length is list.length (l:[a]) num or text.length (s:text) num here, and the types do not tell which: write one of them, or x:TYPE`：写了 `(import std.text)` 后写 `(def (f x) (length x))`
- `contains fits none of its functions here: list.contains (x:a l:[a]) num where a: eq takes l:[a], and it gets text; text.contains (part:text s:text) num takes part:text, and it gets num`：`(contains 1 "a")`
- `repeat takes n:num; "a" gives text, not a num`：`(repeat "a" 3)`
- 程序自己的文件 `text.tn` 是模块 `text`，和 `std.text` 并存：程序两个都读入时，文件里有 `trim` 的话 `text.trim` 就是它的，`std.text.trim` 是 std 的。

</details>

<a id="dict"></a>
## 9. 模块 std.dict

从键到值的映射，每个键一次，各项按键从小到大。

- 类型是 `(dict k v)`，有两个参数的外部类型：`(dict text num)` 从文本到数。它没有自己的写法，也没有字面量：`(of [("a", 1)])` 做一个，`(of [])` 是空的。
- 这个模块和 `text` 一样没有库打开（第 8 节）：程序写 `(import std.dict)`，或写 `(import @qualified std.dict)` 后用全名（`dict.get`，类型 `(dict.dict text num)`）。写 `(import std.dict)` 时，`list.length` 和 `dict.length` 由类型选（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）。
- 映射不会变：`put`、`remove` 给出另一个，给它们的那个保持原样。

```text
(foreign (dict k v) obj)
(extern @pure (dict.of l:[(k, v)]) (dict k v) where k: ord)
(extern @pure (dict.get key:k d:(dict k v)) v? where k: ord)
(extern @pure (dict.put key:k value:v d:(dict k v)) (dict k v) where k: ord)
(extern @pure (dict.remove key:k d:(dict k v)) (dict k v) where k: ord)
(extern @pure (dict.length d:(dict k v)) num)
(extern @pure (dict.entries d:(dict k v)) [(k, v)])
(extern @pure (dict.keys d:(dict k v)) [k])
(extern @pure (dict.values d:(dict k v)) [v])
(impl @structural (eq (dict k v)) (extern @pure (== x:(dict k v) y:(dict k v)) num where k: eq, v: eq))
(impl (show (dict k v)) (extern @pure (show d:(dict k v)) text where k: show, v: show))
```

| 函数 | 含义 |
|---|---|
| `(of L)` | `L` 的各个键值对组成的映射，同一个接一个 `put` 的结果一样：相同的键里最后一个值算数 |
| `(get KEY)` | `KEY` 的值，给出 `v?`：映射没有这个键时是 none |
| `(put KEY VALUE)` | `KEY` 的值是 `VALUE` 的映射：多一项，或这个键的那一项换上新的值 |
| `(remove KEY)` | 去掉 `KEY` 那一项的映射；没有这个键时是同一个映射 |
| `length` | 项的个数 |
| `entries` | 各个键值对，按键从小到大；`(of (entries d))` 就是 `d` |
| `keys`、`values` | 各个键、各个值，按 `entries` 的顺序 |

- **键**只需要 `ord`：数、文本、它们的元组，以及写了 `@derive ord` 或自己的 `ord` 的程序类型。两个键照 `<` 谁也不在谁之前时是同一个键。
- **留下第一个键。** `put` 给一项换上新的值时，以及 `of` 收到相同的键时，键是先在那里的那个，同 `group_by`（第 3 节）。只有相同的键写出来不一样时才看得出：`(put (-0.0) "b" (of [(0.0, "a")]))` 是 `{0.0: b}`。
- **没有顺序的键（比如 NaN）**是不 `<=` 它自己的键，同 `sort_by`（第 3 节）。它和任何键都不相同，和它自己也不相同：`get` 给出 none，`remove` 什么都不改，每次 `put` 都加一项。这些项在所有别的项之后，按加进来的顺序：`(of [(nan, 1), (2.0, 2), (nan, 3)])` 是 `{2.0: 2, nan: 1, nan: 3}`。
- `==` 需要键和值的 `eq`：两个映射项数相同、每个位置的项相等时相等，和映射是怎样做出来的无关。映射没有 `ord`、`plus`、`zero` 的实现。
- `show` 需要键和值的 `show`：`{a: 1, b: 2}`，键和值都照在列表里那样写，空的写成 `{}`。它只给人看，语言不把它读回来。
- **集合**是值不说明什么的映射：`(of (list.map (id, 1) l))` 以 `l` 的各个不同的成员为键，`keys` 按顺序给出它们，`(is_some (get x s))` 问有没有一个成员。

```tenon
(import std.dict)
(def (tally seen:(dict text num) w:text) (put w ((else 0 (get w seen)) + 1) seen))
(print (fold tally (of []) ["b", "a", "b"]))      # 写出 {a: 1, b: 2}
d = (of [(2, "b"), (1, "a"), (2, "c")])
(print d (get 2 d) (get 5 d) (length d))          # 写出 {1: a, 2: c} c none 2
(print (put 5 "e" d) (remove 1 d) d)              # 写出 {1: a, 2: c, 5: e} {2: c} {1: a, 2: c}
counts = (fold tally (of []) ["b", "c", "a", "b", "c", "b"])
counts |> entries |> (filter ((_, n) = id |> n > 1)) |> reverse   # [(c, 2), (b, 3)]
members = (of (list.map (id, 1) ["b", "a", "b"]))
(print (keys members) (is_some (get "a" members)) (is_some (get "c" members)))   # 写出 [a, b] 1 0
(of (group_by (id % 3) [5, 4, 3, 2, 1]))          # {0: [3], 1: [4, 1], 2: [5, 2]}
```

- `get`、`put`、`remove` 比较的键数大约是项数的对数，`of` 的同给列表排序一样；`length` 对每个映射花一样的时间，`entries`、`keys`、`values`、`==`、`show` 把各项走一遍。
- 没有别处持有映射时，`put`、`remove` 就地改它，比如在 `fold` 里；程序还持有它时，只重做通到改动那一项的路上的结点，个数大约是项数的对数，别的结点两个映射共用，所以留着旧的映射花费很少。
- 不管程序类型的 `ord` 说什么，哪怕是任何顺序都不会说的，运行照常往下走，每个操作的花费也如上；这时 `get`、`put`、`remove` 找到哪些项没有规定。

<details>
<summary>细节</summary>

- Rust 代码在 `tenon_std::dict`。类型 `tenon_std::Dict<K, V>` 是结点共用（`Rc`）的平衡搜索树，复制它对每个映射花一样的时间。
- 进程里映射是存着 `Dict<Value, Value>` 的对象，宿主用 `tenon_std::Dict::of_value` 读它（《[宿主怎样登记](host_cn.md)》 第 7 节）。在 Python 里它是 `Foreign`（《[Python 绑定](python_cn.md#values)》 第 3 节）。

**报错**

- `unknown name of; of is dict.of, which this program does not import: (import std.dict)`：两种导入都不写时写 `of`
- `of: [num] has no ord`：`(of [([1], 2)])`，键是列表
- `of needs ord for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE`：`(print (of []))`；`m:(dict num text) = (of [])` 说出了它
- `get takes d:(dict text a) here, for d:(dict a b); (of [(1, 2)]) gives (dict num num)`：`(get "a" (of [(1, 2)]))`
- `length is list.length (l:[a]) num or dict.length (d:(dict a b)) num here, and the types do not tell which: write one of them, or x:TYPE`：写了 `(import std.dict)` 后写 `(def (f x) (length x))`

</details>

<a id="sys"></a>
## 10. 模块 std.sys

文件、标准输入和程序的参数。会失败的都给出 `result`（第 [11](#result) 节），它的 `err` 带着一段文本，由程序决定怎么办。

- 这个模块是单独的一个库 `tenon_std::sys::library()`，宿主可以装上，也可以不装。命令 `tenon`、`tenonc build` 做出的程序、`tenonc tenon` 做出的命令都有它。Rust 宿主把它同 `tenon_std::library()` 一起装上，Python 程序自己打开它（《[Python 绑定](python_cn.md#sys)》 第 2 节），网页里没有。
- 没有程序默认打开它：程序写 `(import std.sys)`，或写 `(import @qualified std.sys)` 再用全名。

```text
(sys.read path:text) (result text text)
(sys.write path:text s:text) (result num text)
(sys.append path:text s:text) (result num text)
(sys.stdin) (result text text)
(sys.args) [text]
```

| 函数 | 意义 |
|---|---|
| `(read PATH)` | 文件 `PATH` 的全部内容，它是 UTF-8 |
| `(write PATH S)` | 让 `S` 成为 `PATH` 的全部内容，文件不在就新建；`ok` 带着写入的字节数 |
| `(append PATH S)` | 把 `S` 加在 `PATH` 的末尾，文件不在就新建；`ok` 带着加上的字节数 |
| `stdin` | 标准输入剩下的内容，读到结尾，它是 UTF-8；已经到结尾时是 `""` |
| `args` | 给程序的参数，按次序，不含程序名（《[程序](program_cn.md#command)》 第 4 节） |

- **失败只经过 `must` 和 `check` 才结束运行。** 文件不在、是目录、磁盘满、内容不是 UTF-8，都给出 `err` 和一段文本，写着操作和路径，如 `cannot read data.txt: not found`。
- 内容照原样读写，不改换行。`text.lines` 去掉换行前的回车，所以内容是 `a`、回车、换行、`b`、回车、换行的文件，各行是 `[a, b]`。
- 路径从当前目录数起。

下面的程序 `prog.tn` 用到处理 `result` 的每种写法：

```text
(import std.sys)
(import std.text)
(def (first_line p:text) (case (ok s) (else "" (list.index 0 (lines s))) (err why) why (read p)))
(check (write "notes.txt" "one\ntwo\n"))
(check (append "notes.txt" "three\n"))
(print (first_line "notes.txt"))
(print (first_line "nosuch.txt"))
(print (must (append "notes.txt" "four\n")))
(must (read "nosuch.txt"))
```

它写出：

```text
one
cannot read nosuch.txt: not found
5
prog.tn:9:1: cannot read nosuch.txt: not found
```

下面的程序把标准输入的各行排好序，写进参数指定的文件：

```text
(import std.sys)
(import std.text)
(print args)
p = (else "out.txt" (list.index 0 args))
sorted = (join "\n" (sort (lines (must stdin)))) + "\n"
(print (must (write p sorted)) "bytes to" p)
```

`printf 'b\na\n' | tenon prog.tn notes.txt` 写出：

```text
[notes.txt]
4 bytes to notes.txt
```

<details>
<summary>细节</summary>

**原因**

- Rust 代码在 `tenon_std::sys` 里。
- `err` 的文本是操作（`cannot read`、`cannot write`、`cannot append to`）、照写的路径（标准输入是 `stdin`）和原因。下面这些原因在各平台上相同，别的照系统自己的文字：

| 原因 | 什么时候 |
|---|---|
| `not found` | 没有这个文件，或路径上没有这个目录，`write`、`append` 也一样 |
| `permission denied` | 系统不让程序这样做 |
| `is a directory` | 路径是目录 |
| `not UTF-8` | 读到的内容不是 UTF-8 文本 |

- `write`、`append` 失败之后，文件里有什么没有保证。

**标准输入**

- `stdin` 每次求值都读：第二次给出 `""`。`tenon -` 已经从标准输入把程序读到结尾，所以在那里一开始就是 `""`。`tenon repl` 的输入来自文件或管道时，它拿走剩下的各行。

**报错**

- `import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`：宿主没有装它
- `unknown name read; read is sys.read, which this program does not import: (import std.sys)`：没有导入就写 `read`
- `the program writes its value (read "a"): (result text text) has no show: take the value apart with case`：没有谁拆开的 `result`

</details>

<a id="result"></a>
## 11. 模块 std.result

会失败的给出 `result`：得到的值，或者为什么没有值。每个程序都打开这个模块。

```text
(type @rust Result (result a e) <ok: a | err: e>)
(result.must r:(result a e)) a where e: show
(result.check r:(result a e)) where e: show
```

| 函数 | 意义 |
|---|---|
| `(must R)` | `ok` 的值；是 `err` 时运行结束，错误是 `show` 写出的它带的值，文本照原样 |
| `(check R)` | 没有值；是 `err` 时同 `must` 一样结束运行 |

```tenon
(def (half n:num) (if (n % 2 == 0) (ok n / 2) (err "odd") 0))   # (half n:num) (result num text)
(case (ok n) n (err _) (-1) (half 8))     # 4
(case (ok n) n (err _) (-1) (half 7))     # -1
(case (ok n) (show n) (err why) why (half 7))   # "odd"
(must (half 8))                           # 4
(must (half 7))                           # 错误：odd
(check (half 8))
(check (half 7))                          # 错误：odd
(half 8)                                  # 错误：... (result num text) has no show: ...
```

- **`err` 只经过 `must` 和 `check` 才结束运行。**
- **`result` 不会悄悄漏掉。** 它没有 `show`，所以程序的值是它，或者 `print` 它，都是检查错误；丢掉它的步骤有警告（《[求值](evaluation_cn.md#passing)》 第 2 节）。用 `case` 拆开它，或交给 `must`、`check`。
- `err` 带的值可以是任何类型，所以程序自己的函数也能给出 `result`，带自己的原因。`must`、`check` 要求它有 `show`；没有时是检查错误，说出那个类型：`must: stop has no show: write (impl (show stop) ...)`。
- `std.sys` 的函数给出 `result`（第 [10](#sys) 节）。Rust 库里给出 `Result` 的函数，`extern` 声明成 `result` 时也给出它（《[用 Rust 库：tenonc](tenonc_cn.md#errors)》 第 3.2 节）：

```text
(extern (parse s:text) (result num text))   # fn parse(s: &str) -> Result<i64, ParseIntError>
```

<a id="stop-at-err"></a>
#### 管线在第一个 `err` 处停下

程序自己写两个接点，管线就会跳过第一个 `err` 之后的步骤。std 的模块都不定义它们，因为它们改变 `|>` 的意思。

`lift` 用于给出普通值的步骤，`pass` 用于给出 `result` 的步骤。这里的 `go` 是 `(go p:text) (result num text)`：

```text
(import std.sys)
(import std.text)
(def @junction (apply step x) (step x))
(def @junction (lift step r:(result _ _)) (case (ok v) (ok (step v)) (err e) (err e) r))
(def @junction (pass step:_->(result _ _) r:(result _ _)) (case (ok v) (step v) (err e) (err e) r))
(def (num_of s:text) (case (some n) (ok n) none (err "not a number") (parse (trim s))))
(def (half n:num) (if (n % 2 == 0) (ok (n / 2)) (err "odd") 0))
(def (plus1 n:num) n + 1)
(def (go p:text) p |> read |> num_of |> plus1 |> half |> plus1)
(def (said r:(result num text)) (case (ok n) (show n) (err why) why r))
(check (write "41.txt" "41\n"))
(check (write "42.txt" "42\n"))
(print (said (go "41.txt")))
(print (said (go "42.txt")))
(print (said (go "nosuch.txt")))
(print ("42.txt" |> go |> (case (ok n) n (err _) 0)))
(print ("41.txt" |> go |> must))
```

它写出：

```text
22
odd
cannot read nosuch.txt: not found
0
22
```

- 这样的管线的值是一个 `result`，不管最后一步给出的是 `result` 还是普通值。在末尾拆开它：`|> (case (ok n) n (err _) 0)` 换成一个值，`|> must` 结束运行。收整个 `result` 的步骤，如这两种和参数写成 `r:(result _ _)` 的 `def`，收到的还是整个。
- `|> print` 收到的也是整个 `result`，它没有 `show`。
- 参数收任何类型的步骤，如 `id` 或 `(def (same x) x)`，是检查错误，因为 `apply` 和 `lift` 都合适：`id gets (result num text) by @junction apply and @junction lift alike: write (id X), X the whole (result num text)`。把它的参数的类型写出来。
- 离开的只是这条管线，不是它所在的函数。
- `X?` 用同样的两个接点，末尾写 `|> (else 0)`；`opt.then` 不用接点就能做这样的一步（第 2 节）：

```text
(def @junction (lift step o:_?) (case (some v) (opt.some (step v)) none none o))
(def @junction (pass step:_->_? o:_?) (case (some v) (step v) none none o))
```

几个程序可以共用它们：写上 `@export`，放在一个文件里，由每个程序导入（《[名字和模块](modules_cn.md#import)》 第 3 节）。这里这个文件是程序旁边的 `stops.tn`：

```text
# stops.tn
(def @export @junction (apply step x) (step x))
(def @export @junction (lift step r:(result _ _)) (case (ok v) (ok (step v)) (err e) (err e) r))
(def @export @junction (pass step:_->(result _ _) r:(result _ _)) (case (ok v) (step v) (err e) (err e) r))
```

```text
(import std.sys)
(import stops)
(import std.text)
(def (num_of s:text) (case (some n) (ok n) none (err "not a number") (parse (trim s))))
(def (plus1 n:num) n + 1)
(check (write "41.txt" "41\n"))
(print ("41.txt" |> read |> num_of |> plus1 |> must))
(print ("nosuch.txt" |> read |> num_of |> plus1 |> (case (ok n) n (err _) 0)))
```

它写出：

```text
42
0
```

`err` 带的也可以是程序自己的类型，步骤之后的收尾做完了和停下了都要执行。下面的 `run` 关闭 `work` 打开的东西，`answer` 决定每种原因给出什么：

```text
(import std.sys)
(import std.text)

# 停下的原因，各带着它需要的数据。
(type stop <missing: text | bad_line: (num, text) | too_big: num>)

(def @junction (apply step x) (step x))
(def @junction (lift step r:(result _ _)) (case (ok v) (ok (step v)) (err e) (err e) r))
(def @junction (pass step:_->(result _ _) r:(result _ _)) (case (ok v) (step v) (err e) (err e) r))
(def (map_err f r:(result _ _)) (case (ok v) (ok v) (err e) (err (f e)) r))

# 各个步骤。
(def (open p:text) (print "open" p) |> (map_err missing (read p)))
(def (add_line r:(result num stop) l:(num, text))
  (at, s) = l |> (case (ok n) (case (some k) (ok (n + k)) none (err (bad_line (at + 1, s))) (parse s)) (err e) (err e) r))
(def (total s:text) (fold add_line (ok 0) (enumerate (lines s))))
(def (times k:num n:num) n * k)
(def (limit n:num) (if (n > 100) (err (too_big n)) (ok n) 0))

# 步骤接成一串；第一个停下的就是最后执行的。
(def (work p:text k:num) p |> open |> total |> (times k) |> limit)

# 先做事，再收尾，做完了和停下了都一样。
(def (run p:text k:num) r = (work p k) |> (print "close" p) |> r)

# 每种停下的原因给出什么。
(def (answer r:(result num stop))
  (case (ok n) n
        (err (missing _)) 0
        (err (bad_line (at, s))) ((print "line" at "is no number:" s) |> -1)
        (err (too_big _)) 100
        r))

(check (write "a.txt" "3\n4\n"))
(check (write "bad.txt" "3\nx7\n"))
(print (answer (run "a.txt" 2)))
(print (answer (run "none.txt" 2)))
(print (answer (run "bad.txt" 2)))
(print (answer (run "a.txt" 50)))
```

它写出：

```text
open a.txt
close a.txt
14
open none.txt
close none.txt
0
open bad.txt
close bad.txt
line 2 is no number: x7
-1
open a.txt
close a.txt
100
```

- 停下是一个值，不是异常：它之后的步骤跳过，而写在管线之后的，如 `run` 里的 `(print "close" p)`，总会执行。
- `answer` 写出每种原因。漏掉一种时，检查的错误说出是哪种：`case on (result a stop) has no branch for (err too_big): write (err too_big) BODY, or _ BODY`。
- 步骤里的 `assert`、`must`、`check` 失败时立刻结束运行，它后面的都不执行，收尾也不执行。所以只在收尾之后用它们。
- 一条管线的各步用同一个原因的类型。`read` 给出文本，别的步骤给出 `stop`，所以 `open` 用程序自己的 `map_err` 把文本变成 `stop`。没有它时，`read` 之后的那一步 `pass` 不合适，`lift` 合适，`result` 里就又有了 `result`；检查在下一个不合适的地方报错：`times takes n:num; here it gets (result (result num stop) text)`；是最后一步时没有不合适的地方，只在类型里看得出。

<details>
<summary>细节</summary>

- `@rust Result` 让编译后的代码和宿主函数把 `result` 存成 Rust 的 `Result`（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）。
- 程序自己的 `result`、`ok`、`err`、`must`、`check` 盖住这个模块的；全名 `std.result.ok` 或 `result.ok` 仍然是这里的（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。

**`must` 和 `check`**

- 在进程里运行时，错误在 `must` 或 `check` 的那个调用处；编译后的程序只写文本，同别的库函数的失败一样（《[检查与警告](errors_cn.md#runtime)》 第 2 节）。
- `check` 没有值，所以作为一步时把收到的 `result` 接着传下去（《[求值](evaluation_cn.md#passing)》 第 2 节）。后面没有语句再给出值时，`(write p s) |> check` 就让这个 `result` 成为程序的值，这是检查错误。写成 `(check (write p s))`。

</details>
