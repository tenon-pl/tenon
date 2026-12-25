# 宿主怎样登记

另见：《[标准库](std_cn.md#declarations)》 第 1 节讲 `extern` 一侧的写法（声明、类型、`@pure`、运算符）；《[用 Rust 库：tenonc](tenonc_cn.md)》；《[Python 绑定](python_cn.md)》。

- 语言（crate `tenon-lang`，仓库的根目录）不依赖任何宿主：它的内置函数、外部类型和每个程序都打开的模块都由**宿主**登记。
- 它自己的库（`std`，crate `tenon-std`）也由宿主同自己的库一起装上。
- 宿主把自己的源和 Rust 代码做成一个 `Library`，进程开头 `install` 一次。之后 `Program`、`run`、`execute` 读、查、跑的程序都看得见它们。
- `tenon-lang` 的测试有两个宿主：
  - 玩具宿主 `toy`（`tests/toy/`：`mod.rs` 和源 `sym.tn`、`toy.tn`、`ops.tn`、`results.tn`），由语言文件的测试和 `tests/host.rs` 登记；
  - `table`（`src/tests/table.rs`），由要用内部的单元测试登记。
- 本文的例子取自玩具宿主。

## 1. 公开的名字

宿主只用 `src/lib.rs` 用 `pub use` 公开的名字，写成 `tenon_lang::NAME`（`tenon_lang::Library`、`tenon_lang::Value`）。

- crate 的边界由编译器保证。要用内部的测试放在 `src/tests/`。

**公开的名字按用途分**

| 用途 | 名字 |
|---|---|
| 登记 | `Library`（`Library::declared` 见第 2.3 节）、`Named`（`typed!` 给出）、`install`、`check`、`installed`、`Registry`、`Start`、`Global`、`Crate`、`Git`、`GitRef` |
| 有类型的宿主函数 | `Cx`、`Step`、`Cond`、`RunStep`、`RunCond`、`TailParam`、`Tail`、`HostArg`、`HostRet`、`Native`、`Data`、`Shape`；字典 `RunDict`、`DictArgs`、`Apply`、`RunApply`、`EachArg` |
| 原生代码 | `NativeFn`、`Last`、`Typed`、`Fun`、`Builtin`、`Value`、`Error`、`Position` |
| 值和 Rust 类型 | `Foreign`、`Obj`、`Inner`、`Fields`、`Carrier`、`Rep`、`RepRef`、`Arg`、`Ret` |
| 运行 | `Program`、`Text`、`Compiled`、`run`、`execute`、`execute_then`、`Options`、`Outcome`、`Ran`；交互式会话 `Session`、`Reply`；文件导入的库的源 `library_files`、`LibraryFile` |
| 视图 | `Expr`、`Module` |
| 签名 | `Sig`、`Param`、`OfLiteral`、`Ty`、`Operator` |
| 名字 | `Sym`、`Full` |
| 文本 | `quoted` |
| 命令行和测试 | `shell::{main, args}`、`shell::{Typed, Asks}`；`testing::{lang_files, LangFiles, golden, Golden}`（feature `testing`） |

**宏**：`rust_path!`、`typed!`、`run_dict!` 由 `#[macro_export]` 放在 crate 的根上（宿主写 `tenon_lang::typed!`）。

<details>
<summary>细节</summary>

- `tenon-lang` 的子模块除了 `shell`、`rt`（编译成 Rust 的代码用的运行时，第 10 节）、`ir`（检查后的程序的中间形式）和 `testing`（feature `testing`）都是 `pub(crate)`。

**std**

- std 是 crate `tenon-std`（目录 `tenon-std/`）：它的登记 `tenon_std::library()` 和它的源声明的 Rust 函数（《[标准库](std_cn.md#rt)》 第 1.2 节）。
- 它同宿主一样只用公开的名字，由 crate 的边界保证。
- 它依赖 `tenon-lang`，所以 `src/tests/` 里要用 std 的单元测试把它的源作为 `tenon-lang` 的一个模块编译（`#[path]`，加 `extern crate self as tenon_lang`）。
- 命令 `tenon`（`tenon-std/src/bin/tenon.rs`，装 std 和 `sys` 的 `shell::main`，第 6 节）和它的测试（`tenon-std/tests/`：快照 `golden.rs`、命令行 `command.rs` 和 `interrupt.rs`）也在这个 crate 里。

**名字**（`Sym`、`Full`）

- 语言里的名字都驻留：每个进程一张名字表，每个不同的名字一个号，`Sym`（`Copy`，按号比较、哈希）。
- 登记的源里的名字（`&'static str`）不复制，别的文本每个不同的名字复制一次。
- `Sym` 当 `&str` 用（`Deref<Target = str>`、`as_str()`、`AsRef<str>`），能和 `&str`、`str` 比较（`b.module == "toy"`）。`Display` 写出文本，按文本排序（`Ord`）。
- `Sym::of(s)`、`Sym::of_static(s)` 驻留，`Sym::find(s)` 只查（都加锁）。`Sym::EMPTY`（`Default`）是空名。
- 名字表建立时先放进一组常用的名字，它们的号是常量，取用不加锁。
- `Full` 是全名，模块和名字两个 `Sym`（`module()`、`name()`）。`Display` 写成 `M.n`（前缀运算符的是 `@prefix M.SYM`），`Full::of_text`、`Full::find` 从这样的文本得到。
- 公开的声明里的名字都是 `Sym` 或 `Full`：
  - `Sig` 的 `name`、`module`（`Sig::full_name()` 是 `Full`），`Param` 的 `name`，`Builtin` 的 `name`、`module`，`Ty::foreign_name()`；
  - `Sig::wheres` 里 trait 的 `name`、`module`（`full_name()`），和它的 Rust trait 的路径、方法名；
  - 外部类型的 `name`、`module`、`params`，`RustType` 的 `name`、`module`。
- `tenon_lang::ir` 里的名字也是：全局变量、函数、局部变量、trait、方法和内置函数的名字是 `Sym` 或 `Full`，Rust 路径是 `Sym`。

**签名**

- `Sig::doc`（声明前的注释行）是 `Arc<str>`，复制签名时共享。
- 运算符的函数的 `Sig::op` 是 `Some(Operator::Infix)` 或 `Some(Operator::Prefix)`，由它的模块的声明定（《[词法和语法](syntax_cn.md#fixity)》 第 7 节），别的函数是 `None`；`Sig::is_op()` 说它是不是。运算符的 `Sig::last` 是 `None`：操作数都在 `Sig::params` 里。
- `Ty` 可以哈希，同 `==` 一样不看提示（和类型只按标签）。

</details>

## 2. `Library`

一个 `Library` 装着宿主的源、打开的模块、外部类型和代码。

- `Library::new(name)` 是一个名为 `name` 的空库。下面的方法都返回 `&mut Library`，可以连着写。
- std 的模块也是这样一个库，`tenon_std::library()`，宿主要用时同自己的库一起交给 `install`（第 5 节）。
- 模块 `std.sys`（文件、标准输入、参数）是单独的一个库 `tenon_std::sys::library()`（《[标准库](std_cn.md#sys)》 第 10 节）。它的库名是 `std.sys`，唯一的源也叫这个名字，所以模块就是 `std.sys`。让程序用它的宿主把它装在 std 之后；没有装时 std 没有函数读写文件。参数是这次运行的（`Options::args`，第 6 节）。

玩具宿主的（`tests/toy/mod.rs`，有删节）：

```rust
pub fn library() -> Library {
    let mut l = Library::new("toy");
    l.source("sym", include_str!("sym.tn"), "the toy host's element type");
    l.source("toy", include_str!("toy.tn"), "the toy host's library");
    l.opens("sym");
    register(&mut l);   // 由 tenon_rust::host_registration 生成（第 10.2 节）
    l.typed("toy.best", typed!(best::<Syms>));
    l.typed("toy.scope", typed!(scope::<Syms>));
    l.typed("toy.memo", typed!(memo::<Syms>));
    l.typed("toy.skip", typed!(skip::<Value>));
    l.typed("toy.alt", typed!(alt::<Value>));
    l.on_start(start);
    l
}
```

### 2.1 源、打开的模块、外部类型

**源**

- `source(name, text, about)`：名为 `name` 的源的文本 `text`（一般是 `include_str!`），按登记的顺序读，被别的源导入的最晚在那个 import 处读。
- **库名在它的每个模块名的最前面。**库 `toy` 的源 `sym` 是模块 `toy.sym`；和库同名的源就是库名本身，所以 `toy` 的源 `toy` 是模块 `toy`。库的代码在每个方法里都不写库名：`l.opens("sym")`、`l.typed("sym.size", ...)`。导入模块的源和程序写模块的整个名字（`(import toy.sym)`），写它的函数时带多少随意（`sym.size`，《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- `opens(name)`：每个程序都打开源 `name` 的模块，它必须是本库的一个源（`toy` 打开 `sym`）。登记的源不打开它没有导入的模块，本库自己的源也一样：每个源为用到的模块写 `(import M)`，std 的源也是（`(import std.num)`）（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- 源里的 `@junction` 或 `@convert` 带 `@export` 时，才在打开它的模块的程序和文件里、在导入它的登记的源里起作用（《[名字和模块](modules_cn.md#import)》 第 3 节）。只给自己的源用的就不写 `@export`，任何程序都不受影响。
- 别的模块由程序 `(import MODULE)` 读入（`(import toy)`）。每个程序都打开的模块不用导入；`(import @qualified MODULE)` 在一个文件里关掉它（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- `optional(name, about)`：说明模块 `库名.name` 属于另一个宿主可以不装的库，并用几个词说它是什么。装上的库都没有这个模块时，导入它的错误就这样说：`import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`，std 这样说明 `sys`。
- 库名和源的名字都可以含 `.`（`std.sys`；`toy` 的源 `a.geo` 是 `toy.a.geo`），每一段都是名字，同 import 里写的一样。程序导入时，有同一个模块名的文件是错误；只和模块名的末尾同名的文件是另一个模块（`text.tn` 是 `text`，和 `std.text` 并存）。
- 源声明的外部类型属于它的模块，在看得见这个模块别的名字的地方看得见（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节）：要让每个程序不导入就能写的类型，宿主把它声明在自己打开的模块里（玩具宿主的 `sym`）。

**外部类型**

- `foreign::<T>(path)` 是 `carried::<T>(T::NAME, path, Carrier::Obj)`：外部类型 `T::NAME` 的值由 Rust 类型 `T` 存，载体 `obj`。名字是本库某个源的外部类型的名字；本库两个源都声明了它时带上源，写 `SOURCE.NAME`（`library t: Table (table) names the foreign types t.t1.table and t.t2.table: register it with its source, t1.table or t2.table`）。
- `path` 是 `T` 的 Rust 路径，明确写出：`rust_path!(Sym)`，在测试 `lang_files` 的模块 `toy` 里得 `lang_files::toy::Sym`。不用 `std::any::type_name`，它的写法不保证稳定。
- 登记的源里同时要有 `(foreign NAME obj)` 项。它的 Rust 路径（`@rust PATH` 或 `(rust MODULE)` 的 `MODULE::NAME`，《[标准库](std_cn.md#rust-paths)》 第 1 节）要和 `path` 相同；玩具宿主写 `(foreign @clone @rust crate::toy::Sym sym obj)`。

<details>
<summary>细节</summary>

**源**

- `source`：
  - `about` 是几个字的说明，列出模块时（`Module::about`，第 9 节）写在模块名旁边。
  - 源里只读 `(import ...)`、`foreign`、`trait`、`type`、`extern`、`impl`、`(infix ...)`、`(prefix ...)`、`(literal ...)` 项和定义（也包括 `@junction`、`@convert` 的 `def`）（《[标准库](std_cn.md#declarations)》 第 1、1.1 节）。它的 import 只写登记的源。
- `source_file(module, path, text)`：同 `source`，`text` 读自文件 `path`。记下它的规范路径，`about` 是空的。
  - 导入它的模块，路径给出这个文件的也一样，读的是这个登记的源；路径给出这个文件、名字却是别的的 import 报错（《[名字和模块](modules_cn.md#import)》 第 3 节）。
  - 源里 `(crate ...)` 的 `@path` 相对这个文件的目录。
  - `tenon_rust::file_libraries` 这样登记程序导入的库的源。

**字面量的转换函数**

- 库给字面量一个类型时写 `(literal integer SUFFIX MODULE.FN)` 或 `(literal string TYPE MODULE.FN)`（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。
- `FN` 是 `@pure` 的 `extern`，唯一的参数写 `@literal NAME`、不写类型。
- 它的代码收 `&str`（`Shape::Str`，`install` 核对），给出 `TYPE` 的值或 `Result`。
- 玩具宿主的：`(literal integer s toy.sym_of)`、`(extern @pure (sym_of @literal digits) sym)`、`fn sym_of(digits: &str) -> Result<Sym, Error>`。
- 数字串照写的样子给（`"0x1f"`），范围由它查。`rt::int_literal(digits, bits, signed, name)` 照 std 的整数类型那样读它：给出那个数的字，或错误 `number too large; i8 literals are at most 127`。
- **带负号的字面量**：一个类型的字面量要把 `-` 当作自己的一部分时，库在这个类型的前缀运算符的操作数前写 `@signed`：`(extern @prefix @pure (- @signed x:i8) i8)`，实现的方法也可以。转换函数这时收到 `"-128"`，这样的字面量不调用运算符。
- **拒绝字面量 0**：`extern`（包括实现的方法）的值参数前写 `@nonzero`，调用在那里写字面量 0 就是检查错误（《[标准库](std_cn.md#declarations)》 第 1 节）。

**外部类型**

- `carried::<T>(name, path, carrier)`：外部类型 `name` 的值由 Rust 类型 `T` 存，载体是 `carrier`。
  - `float`、`str`、`obj` 都可以。
  - `word` 的由下面的 `word` 登记；`carried` 给 `word` 是 `install` 的错误（第 5 节）。
- `word::<T>(name, path)`：载体 `word` 的外部类型 `name` 的值由整数类型 `T`（`T: rt::Word`）存。
  - 不带后缀的整数字面量（`(literal integer name)`）按 `T` 的位宽和符号：`T` 是 Rust 的有符号整数类型时，十进制的是 `T` 的一个数，连同 `@signed` 的操作数的 `-`，十六进制的是它的各位；`T` 是 Rust 的无符号整数类型时，两种写法都是 `T` 的一个数；否则是读入错误（`T` 是 `u32` 时 `0x100000005` 就是）。`T` 是宿主自己的类型时，是 `u64` 的一个数，经它的 `rt::Word` 转成 `T`。
  - 进程里和编译后一样。
- `TypeId` 只对 `obj` 的类型核对（第 5 节）。
- 核心自己没有值的序列：带参数的类型，列表也是，是 `obj` 的类型，它的库按自己的方式存元素。std 的 `List<T>`（`tenon_std::List`）存列表的元素；进程内运行把 `List<Value>` 存在对象里，宿主函数收自己元素类型的 `List`（`List<Sym>`、`List<i64>`），std 每个列表每次调用转换一次。

std 也经同一条路（`word`、`carried`、`foreign`）登记：

| 外部类型 | Rust 类型 | 载体 |
|---|---|---|
| `num` | `i64` | `word` |
| `f64` | `f64` | `float` |
| `u8 u16 u32 u64 i8 i16 i32` | 同名的 Rust 类型 | `word` |
| `f32` | `f32` | `float` |
| `text` | `std::sync::Arc<str>` | `str` |
| `array` | `tenon_std::List<$a>`（`$a` 代表参数的 Rust 类型；进程里是对象里的 `List<Value>`） | `obj` |
| `dict` | `tenon_std::Dict<$k, $v>`（进程里是对象里的 `Dict<Value, Value>`） | `obj` |

**登记表的查询**

- `Registry::rust_type(e)`：外部类型 `e`（`Elem`，`Ty::Foreign` 里的那个）登记的 `TypeId`、路径和载体。
- `Registry::rust_path(sig)`：一个 `extern` 项声明的 Rust 路径。
- `Registry::crates()`：各源的 `(crate ...)` 项（《[标准库](std_cn.md#crates)》 第 1 节），按源和项的次序。
  - 每项是 `Crate { module, name, version, path, git, features, default_features }`。
  - `path` 是 `@path` 的目录，源读自文件时已接在文件的目录后面。
  - `git` 是 `@git` 的仓库（`Git { url, reference }`；`reference` 是 `@branch`、`@tag` 或 `@rev` 的 `GitRef`，`None` 时取默认分支的最新提交）；`features` 是 `@feature` 的名字，按写的次序；有 `@no_default_features` 时 `default_features` 为 false。

</details>

### 2.2 代码

每个 `extern` 项（`impl` 的 `extern` 方法也是）的代码按带源的名字登记。

- 函数：`"sym.size"`、`"toy.memo"`。
- 方法：`"sym.(show sym).show"`、`"toy.(show tally).show"`（源、`.`、`(TRAIT 类型)`、`.`、方法名）。
- 短名不认。

**方法**

- `typed(name, typed!(f))`：有类型的宿主函数 `f`（第 3 节）。
  - `f` 的路径要是它的项声明的 Rust 路径（第 5 节）。
- `glue(name, Named { f, path })`：同 `typed`，用于像编译后的代码那样调用不为语言写的 Rust 函数的胶水代码（`tenonc tenon`、`tenonc python`，第 10.1 节）；带 `@rust TYPE`、`@mut` 或 `@closure` 参数的项，代码只能是这种（第 5 节）。
- `on_start(f)`：每次程序开始运行、第一步之前调用 `f(&Start)`。

<details>
<summary>细节</summary>

- 写在操作数前的运算符（`@prefix`，《[函数定义](functions_cn.md#def)》 第 1 节）登记为 `"@prefix num.!"`。同一个源可以另有同名的中缀运算符 `"num.!"`。
- 运算符的 `extern` 必须写 `@rust PATH`。它的函数和别的函数一样写、一样登记（第 3 节），操作数依次是它的参数：一个或两个值，所以没有函数参数、`...` 参数和 `@literal` 参数。

**方法**

- `has_code(name)`、`has_type(name)`：这个库是否已登记了项 `name`（`SOURCE.NAME`）的代码、外部类型 `name` 的 Rust 类型。生成的登记代码只登记宿主还没登记的（第 10.2 节）。
- `typed`：
  - `name` 是 `&'static str`（字面量或 `concat!`），驻留时不复制。
  - 登记代码只有这个和 `glue` 两种方法。std 也用 `typed`，运算符的代码也是（`num` 的 `eq`、`ord`、`plus`、`arith` 的实现和 `!`）。
- `on_start`：
  - 进程里运行的（`execute`、`Session` 的每一项，第 6 节），和装了这个库的进程里编译成 Rust 的程序（生成的 `run_with`，第 10 节）都调用。
  - 每个库一个：再调一次就换掉前一个。
  - 玩具宿主在这里找到 `toy.time_limit`、清空它的缓存和计数（第 8 节）。

**时限**不归语言管：要限时的宿主在自己的函数里查。

- 玩具宿主的 `upper`、`best`、`memo`……开头 `if past() { return ...; }`。
- 它们把最后一个参数的值作成结果类型的值给出：原样、它的 `some` 或只有它的列表。

**报错**

- `the code of f is registered, and its sources declare no extern f`：登记 `"f"` 而源声明的是 `t1.f`。

</details>

### 2.3 只有声明的库

`Library::declared(name)` 是一个只登记源和 `opens` 的库，没有代码、没有外部类型的 Rust 类型。

`Library::declared_host(name)` 是这样的库，它的函数是为语言写的宿主函数（第 3 节），宿主在运行程序的进程里用 `typed` 登记它们；`tenon_rust::declared` 给出这种库（第 10.2 节）。

- 装了它的进程能读入、检查、降低（`tenon_lang::ir`）程序，不能运行。
- 用处是构建时的工具（`build.rs`）在没有宿主代码的进程里读宿主的源。
- 它的每个 `extern`（`impl` 的方法也是）的代码是"只有声明"，运行到时报错。
- 给它登记代码或 Rust 类型是错误。

**宏**

- `rust_path!(p)`：写在哪个模块里，就给出那个模块的路径接上 `p`（`concat!(module_path!(), "::", stringify!(p))`）。
  - 从别处引入的名字要写成 `crate::` 开头的完整路径。否则得到的是登记处的路径，和项声明的对不上。
- `typed!(f)`：`Named { f, path: rust_path!(f) }`，函数和它的路径，交给 `typed` 或 `NativeFn::of`。
  - 泛型的函数写出登记时的类型参数（`typed!(skip::<Value>)`）；比较路径时不看它们。

<details>
<summary>细节</summary>

- 第 5 节的表里依赖代码的检查对它不做：
  - 每个 `extern` 都有代码；
  - 每个 `foreign` 项都有 Rust 类型；
  - 代码合声明（`@tail` 和给出 `Tail` 的代码、`Typed` 的参数和结果的形状、Rust 路径）。
- 读入、检查都不跑宿主的代码：字面量的转换函数在程序开始运行时才调用（《[词法和语法](syntax_cn.md#literals)》 第 8 节）。所以只有声明的库的程序照样能降低、编译成 Rust。
- IR 的内置函数调用（`ir::Callee::host`，`ir::callee(builtin)` 给出一个内置函数的）在这里也有 Rust 路径，取自它的项声明的（`@rust PATH` 或 `(rust MODULE)` 的 `MODULE::NAME`）。所以 `build.rs` 不用宿主的代码就知道每个 `extern` 调用哪个函数。
- 参数的形状、借用还是拿走、要不要 `cx` 只有代码才知道，这时 `HostFn::sig` 是 `None`。

**宏**

- `rust_path!`：
  - `p` 以 `crate::` 开头时是这个 crate 的名字接上其余部分：测试 `lang_files` 里的 `rust_path!(crate::toy::Sym)` 得 `lang_files::toy::Sym`。
  - 别的是所在模块的路径接上 `p`：在那里的模块 `toy` 里写 `rust_path!(Sym)` 得同一个。

**报错**

- `NAME is declared without code, which a program read to be lowered does not run`：运行到这样的 `extern`。
- `library t is declared without code, and the code of t.f is registered`；`... and a Rust type is registered for thing`。

</details>

## 3. `NativeFn`

一个内置函数的代码是 `NativeFn`，由一个有类型的 Rust 函数做出，进程里运行和编译成 Rust 的代码共用它。

- 宿主把每个 `extern` 的代码写成有类型的宿主函数（下面），用 `Library::typed(full, typed!(f))` 登记；`NativeFn::of` 由它做出 `NativeFn`。

<details>
<summary>细节</summary>

**crate 里面**

- 它的形状是 `Fn(&Call, Last) -> Result<Value, Error>`，`Send + Sync`。
- `Call` 是这次调用（第 4 节）。
- `Last` 是最后一个实参的值：`Last::Own(Value)` 或 `Last::Ref(&Value)`，`get()` 借用，`value()` 取走。每个声明都一样：运算符的声明没有最后一个参数（`Sig::last`），它的最后一个操作数也在这里给出，前缀运算符唯一的操作数也是。没有参数的声明，和最后一个参数是各个实参各有类型的 `x:a...` 的声明，拿到 `Value::Nothing`。
- 结果是声明的结果类型的值。
- 值怎样交给最后一个参数（经哪个 `@junction`、`@convert` 定义）检查时已经定好（《[求值](evaluation_cn.md#junctions)》 第 3 节）。代码只看到声明的类型的值。
- 代码不再判断类型，`Value` 的变体不对时是 `unreachable!`。

每个 `extern` 的代码（std 的也是）都由有类型的宿主函数做出，别的做法只在 crate 里面：

| 做法 | 写法 | 有 `Typed` |
|---|---|---|
| `NativeFn::of(typed!(f))` | 有类型的宿主函数（下面），`Library::typed` 登记的就是它 | 有 |
| `NativeFn::new(f)`（crate 里面） | `f: Fn(&Call, Last) -> Result<Value, Error>`：读程序时做的标签的构造函数 | 没有 |
| `NativeFn::with_typed(f, typed)`（crate 里面） | `new`，再带上它运行的 Rust 函数的 `Typed`（`NativeFn::of` 由不给出 `Tail` 的函数做的就是它） | 有 |
| `NativeFn::with_tail(choose, typed)`（crate 里面） | 声明带 `@tail` 参数的：`choose` 给出调哪个参数、交什么值（`NativeFn::of` 给出 `Tail` 的函数做的就是它） | 有 |

</details>

#### 有类型的宿主函数

- 宿主的函数写成**有类型的 Rust 函数**。同一份给进程里运行的代码和编译成 Rust 的代码用。
- `NativeFn::of` 在登记时由它做出进程里运行要的代码。
- 参数依次是：
  1. 要用时，运行的上下文 `cx: &Cx`（不占声明的参数）；
  2. 签名的每个约束一个字典（下面的"字典"，也不占声明的参数）；
  3. 声明的参数，最后一个是声明的最后一个参数。
- 结果按 `Ret` 转成值（第 7 节）。声明带 `@tail` 参数的给出 `Tail`（下面）。

声明的参数的种类和 Rust 参数：

| 声明的参数 | Rust 参数 | 派生的代码怎样给 |
|---|---|---|
| 值 `x:num`、`text`、`[X]`、`X?`、`(result X Y)`、元组、外部类型 | `Arg`：`i64`、`&str`、`&Sym`、`List<Sym>`、`Option<A>`、`Result<A, B>`、`(A, B)`…… | 读 `Call::values` 里求好的值 |
| 函数 `p:[sym]->[sym]` | `&S`，`S: Step<List<Sym>, List<Sym>>`（泛型的类型参数，每个函数参数一个） | `&RunStep<List<Sym>, List<Sym>>`：`call(cx, x)` 把 `x` 转成值、经 `cx` 的调用运行这个参数、结果转回 `B` |
| 条件 `c:[sym]->num` | `&C`，`C: Cond<List<Sym>>` | `&RunCond<List<Sym>>`：`holds(cx, &x)` 经条件的代码求，失败时给出 `Err`（不像 `Call::holds` 给 0 再记下） |
| `p:X->Y...` | `&[S]`，`S: Step<X, Y>` | 从它的位置到写出的最后一个实参，各一个 `RunStep` |
| `@tail p:X->Y` | `TailParam<X>` | 参数的位置；`p.on(x)` 给出 `Tail<X>` |
| 运行的上下文 | `cx: &Cx`，只写在第一个 | 调用所在的运行的 `Cx`（第 4 节） |
| 约束 `where a: TRAIT` | `&E`，`E: TRAIT<A>`（泛型的类型参数），紧接在 `cx` 之后，每个约束一个 | 进程里是 `&RunDict`：调用传的这个约束的字典 |
| 每个实参各有类型的 `x:a...`（`print`） | `&[&dyn Apply<R>]`，作最后一个参数 | 每个实参连同它的类型的字典一个 `RunApply`；没写实参时是收到的值 |

**函数参数**

- 函数参数同字典（下面），是泛型的类型参数。两个函数参数各用一个类型参数（`retry<C, P, Q>`），因为编译成 Rust 的代码给每个实参一个自己的闭包类型。
- 函数参数的 Rust 参数是这几种之一：`install` 不许在那里收任何值（`Value`），调用没有它的值。
- 登记时把它们实例化在核心的 `RunStep<A, B>`、`RunCond<A>` 上：`typed!(retry::<RunCond<List<Sym>>, Syms, Syms>)`（`type Syms = RunStep<List<Sym>, List<Sym>>`）。
- `RunStep`、`RunCond` 只记参数的位置，不带调用的生命期。它们经宿主函数收到的 `cx` 找到这次调用（第 4 节），所以调用函数参数的宿主函数取 `cx`。

玩具宿主的几个：

```rust
l.typed("sym.size", typed!(size));     // (extern @pure (size s:sym) num)，fn size(s: &Sym) -> i64
l.typed("toy.tally", typed!(tally));   // (extern (tally n:num from:tally) tally)，fn tally(n: i64, from: &Tally) -> Tally
l.typed("toy.scopes", typed!(scopes)); // (extern (scopes) num)，fn scopes(cx: &Cx) -> i64
l.typed("toy.best", typed!(best::<Syms>)); // (extern (best k:num p:[sym]->[sym]... g:[sym]) [sym])
                                       // fn best<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, k: i64, ps: &[S], g: List<Sym>) -> Result<List<Sym>, Error>
l.typed("toy.retry", typed!(retry::<RunCond<List<Sym>>, Syms, Syms>));
                                       // fn retry<C: Cond<List<Sym>>, P: Step<List<Sym>, List<Sym>>, Q: Step<List<Sym>, List<Sym>>>
                                       //     (cx: &Cx, c: &C, a: &P, b: &Q, g: List<Sym>) -> Result<List<Sym>, Error>
l.typed("toy.alt", typed!(alt::<Value>)); // (extern (alt k:num @tail p:a->b @tail q:a->b x:a) b)
                                       // fn alt<A>(k: i64, p: TailParam<A>, q: TailParam<A>, x: A) -> Tail<A>
```

<details>
<summary>例子</summary>

玩具宿主的 `best`（`tests/toy/mod.rs`，其中的 `count` 把负的次数当 0）：先查自己的时限（`past`，第 8 节），再用收到的 `cx` 调用每个函数参数。

```rust
pub fn best<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, k: i64, ps: &[S], g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let mut out: List<Sym> = List::default();
    for p in ps {
        for v in p.call(cx, g.clone())? {
            if !out.iter().any(|o| o.same(&v)) {
                out.push(v);
            }
        }
    }
    out.sort_by_key(size);
    out.truncate(count(k).max(1));
    Ok(out)
}
```

</details>

<details>
<summary>细节</summary>

- 最后一个参数取值的方式同值参数。拿走值的参数（`Value`、std 的 `List<T>` 及它们的 `Option`、`Result`：`TAKES` 成立的 `Arg` 类型）得到调用方让出的值，不复制：最后一个参数在调用把值移进来时都是如此（`typed!(skip::<Value>)`、std 的 `id`），它之前的参数在进程内运行时如此，进程内运行在最后一次使用处把实参移进来；列表只在别处还持有它时才复制（`Obj::take` 在别处不持有时把对象从它的 `Rc` 里取出）。
- 一个函数至多二十个参数，字典算在内，`cx` 不算；声明的更多时报错（下面）。最后一个参数是 `Apply` 对象的切片的函数，在它之前至多三个，`cx` 算在内。

**函数参数**

- `p...` 的实参是一个类型 `S` 的切片。
- `Step` 的 `A`、`B` 和 `Cond`、`TailParam`、`Tail` 的 `A` 是 `Data` 的类型：有 `Rep` 的类型（std 的 `List<T>` 也是）、`Value`，以及它们的 `Option`、`Result` 和元组；几个参数的函数接受它们的元组（std 的 `fold` 是 `Step<(B, A), B>`）。

**编译后的代码**

- 编译成 Rust 的代码不经 `NativeFn`。它按项声明的 Rust 路径直接调用同一个函数，像 `Arg`、`Ret` 一样按载体转换（第 10.6 节）。
- 它交的函数参数是生成的闭包。rustc 把宿主函数在闭包的类型上单态化，逐个元素的调用是直接调用。
- `Step::id` 给的号和进程里的不同，哪些有号、哪些相等相同。

</details>

#### 字快路径

只在进程里：`NativeFn::of` 给一些有类型的宿主函数另外做出它在字上的代码。

<details>
<summary>细节</summary>

- 用于参数和结果的形状都是字（Rust 的整数，载体 `word`）、不取 `cx` 的函数（std 的 `num` 的运算符的实现）。
- 调用的每个实参都是值时，执行器把实参的字代码和宿主函数合成一个闭包，宿主函数内联在里面。不做 `Value`、`Call` 和 `Cx`。
- 两个字的函数，实参是数字字面量或帧里的数时，由那个闭包自己读，不另做代码。
- 方法的调用要字典已知、实现是不收字典的 `extern`。
- 字典运行这样的方法时也在字上调用它。
- 执行器不认被调的是哪个函数。编译成 Rust 的代码按声明的路径调用同一个函数，由 rustc 内联（第 10.6 节）。

</details>

<a id="dictionaries"></a>
#### 字典

`where` 约束了的 `extern`（`(extern @pure (distinct l:[a]) [a] where a: eq)`）的宿主函数把每个约束要的实现作为**泛型的类型参数**收下，不是运行时的句柄。

**一个 Tenon trait 一个 Rust trait，由声明 trait 的库给出**

- `trait` 项写 `@rust PATH`（Rust trait 的路径）。方法名不是 Rust 的名字（`==`、`+`，以及 `self`、`Self`、`super`、`crate`）的写 `@rust NAME`；名字是别的 Rust 关键字的在 Rust 里是 `r#NAME`（《[trait 和实现](traits_cn.md#trait)》 第 1 节）。
- Rust trait 有一个类型参数 `A`，是 trait 的参数的 Rust 类型。
- 方法照核心的约定写：`fn NAME(&self, cx: &Cx, x0: &A0, ...) -> Result<R, Error>`。
  - 参数是方法的全部参数（最后一个参数在最后），一律借用。
  - `Ai`、`R` 是方法声明的参数、结果的类型的 Rust 类型（trait 的参数是 `A`）。

std 的：

```rust
// (trait @equality @rust tenon_std::num::Eq (eq a) @pure @rust eq (== x:a y:a) num)
pub trait Eq<A> { fn eq(&self, cx: &Cx, x: &A, y: &A) -> Result<i64, Error>; }
// (trait @display @rust tenon_std::io::Show (show a) @pure (show x:a) text)
pub trait Show<A> { fn show(&self, cx: &Cx, x: &A) -> Result<Arc<str>, Error>; }
```

**宿主函数的形状**

- `&Cx`（取它时）之后，签名的每个约束一个 `&E` 参数，`E` 由 Rust 的 trait 约束。
- 次序按签名写约束的次序：变量按签名里第一次出现的先后，同一变量的按 trait 的全名（《[trait 和实现](traits_cn.md#constraints)》 第 3 节）。

```rust
pub fn distinct<A, E: Eq<A>>(cx: &Cx, eq: &E, l: List<A>) -> Result<List<A>, Error> { ... }   // tenon_std::list
pub fn eq_list<A, E: Eq<A>>(cx: &Cx, eq: &E, x: &List<A>, y: &List<A>) -> Result<i64, Error> { ... } // (impl (eq [a]) ... where a: eq)
fn eq_table<K: Eq<Value>, V: Eq<Value>>(cx: &Cx, ks: &K, vs: &V, a: &Table, b: &Table) -> Result<i64, Error> // where k: eq, v: eq
```

- 方法照 Rust 调用：`eq.eq(cx, a, b)?`。

**进程里**

- 登记时把泛型的函数实例化在 `Value` 和 `RunDict` 上：`typed!(distinct::<Value, RunDict>)`。派生的代码给第 `i` 个字典参数的是这次调用的第 `i` 个字典。
- 库用宏 `run_dict!` 为自己的每个 Rust trait 实现 `RunDict`（库的 trait、核心的类型，孤儿规则允许）：

```rust
tenon_lang::run_dict! {
    impl<A> Eq<A> { fn eq(x: &A, y: &A) -> i64; }
    impl<A> Show<A> { fn show(x: &A) -> Arc<str>; }
}
```

<details>
<summary>细节</summary>

**一个 Tenon trait 一个 Rust trait，由声明 trait 的库给出**

- 只有约束了某个 `extern` 的 trait 才非要写 `@rust`：`install` 对每个 `extern`（`impl` 的方法也是）的每个约束查它的 trait 有没有。
- 程序的 trait 不写，程序也写不了 `extern`。
- 还有 `tenon_std::num::Ord<A>`（`lt le`）、`tenon_std::num::Arith<A>`（`add sub mul div`，和只取一个值的 `neg`，结果是 `A`）。

**宿主函数的形状**

- `E` 满不满足那个 trait 由 rustc 查；`install` 只核对字典参数的个数和位置（第 5 节）。

**进程里**

- 核心的 `RunDict` 是调用传的一个字典。
- 每个方法照它在 trait 里的位置调用 `RunDict::call(cx, k, (x, y))`，没有参数的方法（std 的 `zero`）是 `()`：
  - 参数经 `Data` 换成值（`Value` 原样借用）；
  - 在 `cx` 的运行里跑字典的第 `k` 个方法；
  - 结果经 `Data` 换回。`A` 要是 `Data`。
- 字典是结构化的（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）时，`eq` 的方法就是 `Value::same`、`show` 的就是按结构写，不运行方法。所以 `distinct` 在结构化的元素上不经实现。

**每个实参各有类型的 `x:a...`**（`(extern (print x:a...) where a: show)`）

- 一个泛型的类型参数只能是一个类型，所以这个参数是核心的 `Apply<R>` 对象的切片 `&[&dyn Apply<R>]`。
- `apply(cx, k)` 是这个实参的类型的约束的 trait 的第 `k` 个方法（只收这一个值的方法）用在这个实参上。`R` 是收得下那个方法的结果的 Rust 类型（第 7 节）：`show` 的是 `Arc<str>` 或 `String`。
- 它作宿主函数的最后一个参数（`EachArg`，函数没有声明的最后一个参数），这个约束不另给字典：`print` 是 `fn print(cx: &Cx, xs: &[&dyn Apply<Arc<str>>]) -> Result<(), Error>`。
- 进程里每个实参是一个 `RunApply`（值和它的 `RunDict`），没写实参时是收到的值；每个实参一次动态调用。

</details>

#### `@tail` 参数

声明带 `@tail` 参数的内置函数的结果就是调用其中一个参数得到的值（《[标准库](std_cn.md#declarations)》 第 1 节）。

- 它的宿主函数不调用那个参数。它给出 `Tail<A>`（或 `Result<Tail<A>, Error>`）：调用哪一个（`p.on(x)`）、交给它的值。
- std 的 `if` 是 `tenon_std::pipe::if_then`：`fn if_then<A, C: Cond<A>>(cx: &Cx, c: &C, p: TailParam<A>, q: TailParam<A>, x: A) -> Result<Tail<A>, Error>`，登记为 `if_then::<Value, RunCond<Value>>`。

<details>
<summary>细节</summary>

- 由调用内置函数的代码去调用，所以调用在尾位置时，那一个参数的实参也在尾位置。
- 别的代码用 `NativeFn::call` 运行它时，它自己经 `Call::run` 调用。
- 结果的种类由 `HostRet` 分：`Ret` 的类型转成值，`Tail` 交出调用。

</details>

#### `Typed`

`NativeFn::of` 做的代码还留着它的 Rust 函数的描述，`NativeFn::typed()`、`Builtin::typed()` 给出。

- 它给 `install` 核对路径、字典、载体和 Rust 类型（第 5 节）。

<details>
<summary>细节</summary>

| 字段 | 意思 |
|---|---|
| `path` | `typed!` 写的路径 |
| `sig` | 它作为 `fn` 类型的 `std::any::type_name` |
| `params` | 参数的形状，不含 `cx`：先是每个字典一个 `Shape::Dict`，然后是声明的参数的，最后一个参数在最后 |
| `borrowed` | 按 `params` 的位：参数 `i` 借用（`&T`、`&str`、std 的 `&List<T>`、函数参数、字典，及其 `Option`、`Result`、元组）时第 `i` 位是 1，取得时是 0 |
| `takes` | 按 `params` 的位：参数 `i` 整个拿走它的值（`Arg::TAKES`：`Value`、std 的 `List<T>`、它们的 `Option` 和 `Result`）时第 `i` 位是 1，于是让出实参的调用不复制、直接交给它 |
| `result` | 结果的形状 |
| `fallible` | 给出 `Result` |
| `takes_cx` | 第一个参数是 `&Cx` |

- IR 的内置函数调用用它：
  - `ir::HostFn`：它的项声明的路径；
  - `ir::HostSig`：每个参数的形状（字典在前，`HostSig::args()` 是其余的）、借用还是拿走、是否整个拿走（`HostParam::takes`），结果、`fallible`、`takes_cx`。
- 登记了代码的内置函数都有 `Typed`，所以 IR 的 `HostSig` 都由它来。只有声明的库的 `HostSig` 都是 `None`（第 2.3 节）。

**结构化的实现**

- `eq`、`show` 的实现是不是结构化的由源里的 `impl` 项标出（`(impl @structural (eq sym) (extern ...))`，《[trait 和实现](traits_cn.md)》 第 2 节），和怎样登记代码无关。
- 没标的都运行它的代码。
- 玩具宿主的 `(eq sym)`、`(show sym)`、`(show tally)` 的代码就是 `Foreign::same`、`Foreign::show`，所以标了。
- std 标了 `(eq num)`、其他每个数类型 `T` 的 `(eq T)`（`u8`、`u16`、`u32`、`u64`、`i8`、`i16`、`i32`、`f32`、`f64`）、`(eq text)`、`(eq [a])`、`(eq a?)`、`(eq (dict k v))`、`(show num)`、`(show text)`。

**报错**

- `(extern @pure (t.t1.f l:[a]) [a] where a: t1.weighed): trait t.t1.weighed declares no Rust trait: write (trait @rust PATH (weighed a) ...) in its source`：约束了 `extern` 的 trait 没有声明 Rust trait。

</details>

## 4. `Cx`、`Step`、`Fun`

宿主函数经 `Cx` 接触它所在的运行，经 `Step`、`Cond`、`Fun` 调用它的函数参数。

**`Cx`**

- 宿主函数看得见的运行的上下文，显式地作为第一个参数传入，不放在线程的状态里。
- 函数参数在调用时也拿它（`Step::call(cx, x)`）。

它的方法：

- `state::<T>()`、`with_state(v, f)`：状态栈。
  - `state` 给出最里层的 `T`。
  - `f` 期间，`with_state` 把 `Rc<T>` 放在最里层，这次运行和它启动的运行都看得见（玩具宿主的 `scope` 放深一层的 `Depth`，`scopes` 读它）。
- `scoped(f)`：`f` 作为一个作用域：里面的赋值到它结束为止。编译成 Rust 的程序里同时开生成的代码的全局变量的作用域 `rt::scope`。
- `output(text)`：把 `text` 写到这次运行的输出口（第 6 节 `Options::output`）；std 的 `print` 就是这样写出一行的。
- `args()`：这次运行的参数（第 6 节 `Options::args`），模块 `std.sys` 的 `args` 给出的就是它们。

**`Step`、`Cond`**

- 有类型的宿主函数收到的函数参数和条件，都拿宿主函数收到的 `cx`。
- `Step<A, B>`：`call(cx, x) -> Result<B, Error>`、`id(cx)`（同 `Fun::id`）、`name(cx)`。
- `Cond<A>`：`holds(cx, &x) -> Result<bool, Error>`、`id(cx)`、`name(cx)`。

**`Fun`**：一个函数参数，作成可以反复调用的句柄。宿主从 `Compiled::function` 拿到它；crate 里面由调用的 `Call::fun(i)` 做。

- `call(x)`：在 `x` 上运行它，作为一次单独的运行，深一层。`call_with(x, state)` 运行时把 `state` 放在状态栈的最里层。
- `Compiled::function(full)`：程序里全名 `full`、除了最后一个参数没有参数的定义，作成 `Fun`（没有这个定义时 `None`），给程序外面的代码调用。

<details>
<summary>例子</summary>

玩具宿主的 `scope` 和 `scopes`（`tests/toy/mod.rs`）：`scope` 在状态栈上多放一层 `Depth` 再运行它的函数参数，`scopes` 读最里层的那个。

```rust
struct Depth(i64);

pub fn scope<S: Step<List<Sym>, List<Sym>>>(cx: &Cx, p: &S, g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let d = cx.state::<Depth>().map_or(0, |d| d.0);
    cx.with_state(Rc::new(Depth(d + 1)), || p.call(cx, g))
}

pub fn scopes(cx: &Cx) -> i64 {
    cx.state::<Depth>().map_or(0, |d| d.0)
}
```

</details>

<details>
<summary>细节</summary>

**`Call`**（crate 里面）

- 核心每次调用内置函数时在栈上做一个 `Call`：调用写出的参数、值参数求好的值、所在的运行。
- `NativeFn::of` 派生的代码由它读出有类型的宿主函数的参数。
- `Call` 和读它的方法只在 crate 里面（派生的代码和标签的构造函数用），宿主看不到。
- 值参数在代码运行之前由语言按声明、按写出的顺序求好；实参是全局变量时直接读它的值。
- `print` 的 `x:a...` 这样每个实参各有类型的参数也是。
- 代码看不到实参写成什么样。

**`Cx`**

- 进程里派生的代码每次调用宿主函数给它一个。它借着所在运行的状态栈和层数，再记下这次调用；`RunStep`、`RunCond` 经它运行这次调用的函数参数。
- 编译成 Rust 的程序的运行用 `Cx::new()` 做一个（`rt::run` 做，第 10.2 节），宿主函数都收到它；它不数调用。
- `Fun::call` 是自己的运行，从空的状态栈开始（`call_with` 放进一个）。

运行号不在语言里：要按运行分开记录的宿主自己记号。

**`Step`、`Cond`**

- `&S` 也是 `Step`（`&C` 也是 `Cond`），所以 `&dyn Step<A, B>` 可以作一个类型参数。宿主在自己的代码里按需要擦掉类型：收 `&S` 的函数可以把它作 `&dyn Step` 往下交，它调用的代码就不必是泛型的。
- 进程里派生的代码给的是 `RunStep<A, B>`、`RunCond<A>`：调用的第 `i` 个参数，经 `cx` 记下的调用（`Call::run`）在调用所在的运行里运行。
- `id`、`name` 每次用时由这次调用做一个 `Fun`。要反复用的宿主自己留着结果。

**`Fun`**

- `id()`：在缓存键里区分函数。
  - 一个进程里可能给出不同结果的两个函数从不同号，没变的同一项一直同号。
  - 原样交过去的定义在哪里写都是它的号，别的是写出的那一项的号，运行时做的项各有新号。
  - 改写了它开头的库或序言里的函数的程序，共有的项在它里面另有号。
  - 读所在运行的变量的函数是 `None`，结果不该缓存。
  - 但写出的一项读所在运行的变量，而这次运行在代码里它前面还没绑定过局部变量（也没有参数和最后一个参数）时，仍是写出的那一项的号。它前面绑定过的，是 `None`。
  - 会话里一次喂入的各项是一次运行，前面喂入的留下的变量算绑定过。
  - 函数值不复制所在运行的变量时有号，复制的是 `None`。
  - 不算的：它自己先绑定再读的变量（序列里前面的赋值、`case` 的分支绑定的名字），和展开的 `@inline` 函数体里的，包括调用留给上一步的输出的参数（`(index 0) |> (else 0) |> list.one` 有 `id`）。
- `name()`：函数名，或它在源文本里写的那一段（原样，第 6 节的层数的错误同），用于报错。
- `Compiled::function`：
  - 它的调用是自己的运行（层数默认 2000）。
  - 在运行里调用（`execute_then`）时借着 `Compiled`。
  - 宿主的测试由它拿库的源里的定义，像内置函数收到的函数参数那样调用。

</details>

<a id="install"></a>
## 5. `install`、`check` 和一致性检查

`install` 把库装进进程一次，并核对它们的代码合它们的源；`check` 做同样的检查但不安装。

**`install(libs)`**

- 每个进程一次，装的恰好是 `libs`，按给的次序。
- 核心不另加库：标准库 `std` 也由宿主写出（`install(vec![tenon_std::library(), toy::library()])`），一般放在第一个，它的源先读。
- 宿主的入口先调它，失败时 panic。
- 同一组库（按库名的顺序比较）再 `install` 一次什么也不做，给出第一次的结果；另一组是错误。
- 源里的项读错（`extern` 的声明、`foreign` 项、`trait` 项……）或打开的模块的源检查出错，`install` 返回错误。
- release 构建里，装的库都有代码时，不读没有程序用到的源：这种源的错误在程序导入它时给出。宿主用 debug 构建或 `check` 测试它的库，它们读每个源（见下）。

**`check(libs)`**

- 做同样的检查但不安装：像 `install` 把 `libs` 装在已装的库旁边那样判断，报错相同。和已装的库同名的库、和它的模块同名的源，代替已装的那一个。
- `libs` 里程序不自动打开的源，它也像导入它的程序那样读，`def` 和 `impl` 都读，所以这种源里 `install` 留到导入时才报的错误它也给出。
- 名字在已装的库和 `libs` 的全部库里找，规则和任何源一样：`impl` 能写的是自己的源里在它前面的、和它前面导入的模块的 trait 和类型。

<details>
<summary>细节</summary>

**`install(libs)`**

- 它依次做：
  1. 核对名字、import、Rust 类型和它们的路径（下面**报错**的表里以 `library NAME:` 开头的错误）；
  2. 建好登记表（泄漏成 `&'static`）；
  3. 按依赖的顺序读各个源：外部类型、类型定义、写法、类型、trait、`extern` 声明连同代码（核对代码合声明的各条）、序言。一张表在读它的时候又被要用（那会等它自己），改为 `install` 的错误：`the prelude is needed while it is read`。
- 谁装什么：`tenon-lang` 的语言文件的测试和 `tests/host.rs` 装 `[std, toy]`；单元测试装 `[std, table]`；`tests/bare.rs` 只装一个不含 std 的库（第 5.1 节）。
- `installed()` 给出登记表 `Registry`；没装时 panic。
- 登记表在核对代码之前就设好了，核对失败时表留着，`install` 返回错误。

**源什么时候读**

- debug 构建，和有库不带代码登记（`Library::declared`）的任何构建，在 `install` 时读每个源的声明。
- release 构建里，装的库都有代码时，`install` 只读：
  - 每个程序都打开的源；
  - 声明了在每个程序里都成立的东西的源，不管程序导入它没有：写法（`@written`）、类型 `@rust Option` 或 `@rust Result`、trait `@equality`、`@order` 或 `@display`；
  - 这些源需要的源：它导入的，或它在名字前写了模块全名的（`std.num.num`）。
- 其他的源只在文本里找这几个属性。第一个到达它的 import 读它，它需要的源先读：程序的、文件的、会话的 import，或另一个被读的源的 import。每个进程只读一次；几个线程可以同时导入。
- 两种情形下程序的意思、打印的内容和报错都相同。报错里说到程序可以导入什么时，也知道没读的源里的函数和类型：它在那些源的文本里找。
- `Registry::builtins`、`Registry::module_listing` 和 `ir::module_externs` 先读它们要说的源。
- `install` 时没读的源，错误在哪里给出：
  - 一个源里的错误（项读错、导入没有登记的源、`extern` 没有代码或代码不合、外部类型没有 Rust 类型）由每个到达这个源的 import 给出，位置是它在源里的位置；在源里没有位置的，位置是那个 import。导入别的源不给出它；
  - 关于两个源的错误（导入成环、一个 Rust 类型登记的名字两个源都声明）由读第二个源的 import 给出。两个写法冲突、两个 `@rust Option` 类型（`@rust Result` 也一样）、两个 trait 有同一个角色，总是 `install` 的错误；
  - 为 `SOURCE.NAME` 登记的代码，那个源没有声明，是读 `SOURCE` 的 import 的错误；和库的哪个源都对不上的 Rust 类型或代码，是读这个库最后一个源的 import 的错误；
  - 模块的名字和 `opens` 写的名字总是由 `install` 核对。

**`impl` 的方法什么时候读**

- `impl` 的方法和 trait 对不上，是库的源的错误，程序用没用到这个 `impl` 都一样：参数、结果、`@pure`、属性、`where`、代码和 Rust 路径一起核对。
- 每个程序都打开的源，`install` 读它的 `impl`（错误是 `lib/w.tn:5:16: ...`）。别的源在程序导入它时读。
- release 构建里，装的库都有代码时，启动更快：每个程序都打开的源里方法全是 `extern` 的 `impl`，`install` 只读它的头、方法的名字和个数，以及每个 `extern` 的名字、`@rust` 的路径和 `where`。其余的在第一次用到它的某个方法时才读，用读 `impl` 那一刻的名字读。
- 这时对不上的方法在程序调用它时失败，报的是 debug 构建里 `install` 报的错误。`ir::lower`、`ir::compile` 和 `check` 先读全部方法，给出这个错误。
- 按名字或模块列出方法声明的（`ir::extern_methods`、`ir::module_externs`、`tenon repl` 的 `:browse`）先全读，次序照 `impl` 读入的次序。

**`check(libs)`**

- 它不改变进程里的程序看到的任何东西。它读的内容（连 std 约 1 MB）留到进程结束。
- 单元测试 `src/tests/builtins.rs` 的 `install_reports_*` 用它查每种报错。不是元素的外部类型 `tally` 的一条在 `tests/host.rs`。

**形状和类型的对法**

| 形状 | 配 |
|---|---|
| `Value`（任何值） | 任何类型 |
| `&RunStep<A, B>` | 函数类型 `X->Y`（`A` 对 `X`、`B` 对 `Y`）；几个参数时 `A` 是它们的元组 |
| `&RunCond<A>` | 结果的载体是 `word` 的函数类型 `X->Y` |
| `&[RunStep<A, B>]` | 写 `...` 的函数参数 |
| `TailParam<A>` | `@tail` 的函数参数 `X->Y`（`A` 对 `X`） |
| `&[&dyn Apply<R>]` | 每个实参各有类型的 `x:a...` |
| 结果 `()` | 没有结果的声明 |
| `i64`、`i32`、`u8` 这样的 | 载体是 `word`、和这个 Rust 类型一起登记的类型 |
| `f64`、`f32` | 载体是 `float`、和这个 Rust 类型一起登记的类型 |
| `&str`、`String` | 载体是 `str` 的类型 |
| `&T`，以及作结果或在别的形状里的 `T`（`T: Foreign`） | Rust 类型的 `TypeId` 是 `T` 的外部类型 |
| `Shape::Obj` 写出类型实参的形状的类型（std 的 `List<T>`、`&List<Value>`） | 那个 `TypeId` 的外部类型，每个类型实参再对它的形状 |
| `Option<A>` | `X?` |
| `Result<A, B>` | `(result X Y)`，`A` 对 `X`，`B` 对 `Y` |
| `(A, B)` | 元组 |

- `&RunCond<A>` 只看载体，不按名字认 `num`。给出 `word` 的函数两种都能取，看宿主要那个值还是只要真假。
- `str` 只看载体，不看 `TypeId`，下面说的类型除外。
- 宿主函数的整数和浮点数，不管在哪里（参数、结果、option、元组、列表的部分，函数参数收和给的值），都是为声明的类型登记的那一个 Rust 类型：`num` 是 `i64`，`u8` 是 `u8`，`f32` 是 `f32`。别的 Rust 类型是错误，报错写出两者（`u32 for num: num is i64`）；不做任何转换。别的类型上的 Rust 函数，由一个按自己的意思转换的宿主函数调用：`(extern (low32 n:num) num)`、`fn low32(n: i64) -> i64 { n as u32 as i64 }`。
- 宿主自己的、载体是 `str` 的 Rust 类型（它的 `Shape` 写的类型在 `tenon-lang` 里没有实现 `Rep`）只装和它一起登记的外部类型。载体是 `str`、Rust 类型不是 `Arc<str>` 的外部类型，只按那个类型收和给。
- 形状写在报错里：`a word`、`a float`、`a text`、`a tally`（外部类型的名字）、`an array of ...`（外部类型和它的类型实参的形状；名字以 a、e、i、o 开头时冠词是 `an`，否则是 `a`）、`none or ...`、`a Result of ... or ...`、`any value`、`a function from ... to ...`、`a condition on ...`、`several of ...`、`the context`、`a @tail parameter on ...`、`a @tail parameter's call on ...`、`a dictionary`、`a value with its dictionary giving ...`、`no value`。

**报错**

- `the libraries std toy are installed; std cannot be installed too`：另一组库再 `install`（前面是已装的，后面是这次的）。
- `no libraries are installed: call tenon_lang::install first`：`installed()` 的 panic。
- `toy/sym.tn:8:1: ...`：源里的项读错或检查出错，带位置（《[检查与警告](errors_cn.md#positions)》第 0 节），`install` 和 `check` 都这样报。代码和声明对不上的错误在 `extern` 项上。

一致性检查和报错（`NAME` 是库名，`t` 是测试的库名、`t1` 是它的源）：

| 检查 | 报错 |
|---|---|
| 各库的源的模块互不相同 | `library t: module t.t1 has two sources` |
| 源能读成项（括号配对，字符串收尾） | `t/t1.tn:4:1: unclosed form: ...`、`t/t1.tn:4:29: unexpected ): it closes no (`（《[检查与警告](errors_cn.md#reading)》第 1.10 节） |
| `foreign` 项的载体认得 | `t/t1.tn:2:16: thing: unknown carrier words` |
| `opens` 的是本库的源 | `library t opens module t.list, which is none of its sources` |
| 源导入的是登记的源 | `t/a.tn:2:9: import nosuch: no source is registered as nosuch; a registered source imports only registered sources` |
| 源的 import 不成环 | `library t: import cycle: t.one -> t.two -> t.one` |
| 一个全名只声明一次 | `t/t1.tn:4:1: t.t1.f is declared twice` |
| 名字不是 Rust 的名字、或是没有原始写法的 Rust 关键字的 `extern` 写出 `@rust PATH` | `t/t1.tn:3:1: extern @prefix ~: ~ is no Rust name: write @rust PATH`、`... extern self: self is a Rust keyword with no raw form r#self: write @rust PATH` |
| 一个 `extern` 至多二十个参数，约束算在内 | `t/t1.tn:2:10: f: an extern takes at most 20 parameters, its constraints counted; found 21` |
| `impl` 的每个 `extern` 方法和 trait 的对得上：参数、结果、`@pure`，方法不缺也不多 | `lib/w.tn:5:16: (extern @pure (show x:num) text): the method show of (show w) is declared (show x:w) text`、`... (impl (eq w)): == is @pure in eq, and its extern is not`、`... (impl (ord w)) has no <=: write (def (<= x y) ...)`、`... same is no method of eq; its methods: ==` |
| 一个全名的代码只登记一次 | `library t: the code of t.t1.f is registered twice` |
| 每份代码都有本库的 `extern` | `library t: the code of t.t1.g is registered, and its sources declare no extern t.t1.g` |
| 每个 `extern`（`impl` 的方法也是）都有代码 | `library t: extern t.t1.f has no code: register it`、`library t: extern t.t1.(show num).show has no code: register it` |
| Rust 类型只登记一次 | `library t: the Rust type of table is registered twice` |
| 本库两个源都声明的名字按全名登记 | `library t: Table (table) names the foreign types t.t1.table and t.t2.table: register it with its source, t1.table or t2.table` |
| 载体 `word` 的类型由 `word` 登记 | `library c: u64 (cw) is carried as word: register it with Library::word` |
| 登记的 Rust 类型有本库的 `foreign` 项 | `library t: Table (table) is registered for the foreign type table, which its sources do not declare` |
| 载体一致 | `library t: the foreign type table is carried as word; its Rust type Table is carried as obj` |
| 每个 `foreign` 项都有 Rust 类型 | `library t: the foreign type t.t1.thing has no Rust type: register it (Library::foreign)` |
| 所有源的写法（`@written`）合乎规则，每个类型至多一种，两个类型不共用一种写法也不读得一样，每种打印出的样子读得回来（全部报错见《[词法和语法](syntax_cn.md#types)》 第 4 节） | `twin.tn:4:7: @written "[_]" is declared on array and on boxed: one type has it` |
| 所有源里至多一个类型定义带 `@rust Option`，它有一个参数、两个标签，一个带这个参数（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节） | `lib/m.tn:3:7: @rust Option is declared on opt and on maybe: one type has it` |
| 至多一个带 `@rust Result`，它有两个参数、两个标签，一个带第一个参数，一个带第二个 | `lib/m.tn:3:7: @rust Result is declared on result and on tried: one type has it` |
| 声明带 `@tail` 参数的代码是给出 `Tail` 的有类型的宿主函数，给出 `Tail` 的代码的声明带 `@tail` 参数；`TailParam` 正对着 `@tail` 参数，`Tail<A>` 的 `A` 合每个 `@tail` 参数的参数类型 | `(extern (t.t1.plain @tail p:a->a x:a) a): a parameter is @tail, so its code is a typed host function that gives a Tail`、`(extern (t.t1.tail_first p:a->a x:a) a): its code gives a Tail, so a function parameter is @tail`、`... takes a @tail parameter on any value as parameter 2` |
| 声明带 `@rust TYPE`、`@mut` 或 `@closure` 参数的代码由 `glue` 登记 | `(extern (t.t1.plain @rust u64 x:a) a): @rust x: its code is a host function written for the language, which takes the language's values; @rust is for a library declared by its source alone`、`... @mut x: ...`、`... @closure f: ...` |
| 约束了 `extern`（`impl` 的方法也是）的 trait 都声明 Rust trait（只有声明的库也查） | `(extern ...): trait M.T declares no Rust trait: write (trait @rust PATH (T a) ...) in its source` |
| 有 `Typed` 的代码紧接着 `cx` 收字典，每个约束一个（每个实参各有类型的 `x:a...` 的约束除外） | `(extern @pure (t.t1.f l:[a]) [a] where a: eq): tenon_lang::tests::builtins::no_dictionary (...) takes 0 dictionaries right after the context; it takes one for each constraint of the declaration, 1` |
| 有 `Typed` 的代码，参数个数（不算字典） | `(extern ...): PATH (SIG) takes 2 parameters` |
| 有 `Typed` 的代码，每个参数的形状 | `(extern @pure (t.t1.f x:num) num): tenon_lang::tests::builtins::text_of (fn(&str) -> i64) takes a text as parameter 1`、`... takes a tally as parameter 1` |
| 有 `Typed` 的代码，结果的形状 | `(extern @pure (t.t1.f x:num) num): ... gives a text` |
| 有 `Typed` 的代码，每个数、浮点数是为声明的类型登记的 Rust 类型，宿主自己的文本类型只装它那个类型（见上） | `(extern (t.t1.f x:num) num): PATH (SIG) takes as parameter 1 u32 for num: num is i64`、`(extern (t.t1.f i:num) u8): ... gives u64 for u8: u8 is u8`、`... gives parameter 1 u64 for u8: u8 is u8` （它交给函数参数的）、`... takes as parameter 1 host::Millis for num: num is i64`、`... takes as parameter 1 str for label: label is held as host::Label, not as Arc<str>` |
| `&[&dyn Apply<R>]` 的 `R`：约束的 trait 里每个只有一个参数的方法给出的 | `... takes as parameter 1 a word for text, which show gives` |
| 有 `Typed` 的代码只在第一个参数拿 `&Cx` | `(extern (t.t1.context_second n:num t:sym) num): host::context_second (...) takes the context as parameter 2: a host function takes it first` |
| 有 `Typed` 的代码的项声明 Rust 路径，和 `typed!` 给的相同（`crate::` 是登记它的 crate；泛型函数的类型参数不比） | `... is registered, and its item declares no Rust path: write (rust MODULE) in its source or @rust PATH on it`、`... is registered, and its item declares the Rust path crate::other::f` |
| 每个登记了 Rust 类型的 `foreign` 项声明 Rust 路径，和登记的相同 | `library t: the foreign type thing declares no Rust path: write (foreign @rust host::Thing ...)`、`library t: the foreign type thing is declared @rust crate::Other, and its Rust type is host::Thing` |
| 源至多一项 `(rust MODULE)`，一项至多一个 `@rust`，路径用 `::` | `t/t1.tn:2:1: a source has one (rust MODULE)`、`... @rust is written once`、`... a Rust path is written with ::, not .: host.f` |

</details>

<a id="missing-hooks"></a>
### 5.1 缺的钩子

核心认的写法和角色都由装好的库的源给出（《[标准库](std_cn.md)》）：

- `X?`、`[X]` 和其他写法都是源用 `@written` 声明的（《[词法和语法](syntax_cn.md#types)》 第 4 节）。
- 当作 Rust 的 `Option` 或 `Result` 持有的值是带 `@rust Option` 或 `@rust Result` 的类型定义的值（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）。
- 字面量的类型由看得见的 `(literal ...)` 项定。
- 写出值用 `@display` 的 trait。
- `==` 是 `@equality` 的 trait 的方法。
- `@equality`、`@order` 的 trait 只经它们的方法用到：`==`、`<`、`<=` 是库用 `(infix ...)` 项声明的运算符。

没有库给出其中一个时照样装得上，用到它才报错（下面）。

<details>
<summary>细节</summary>

- 测试 `tests/bare.rs` 装一个不含 std 的库：一个字载体的类型 `w`、`+`、几个 `extern`，和不打开的模块 `lits`，它写 `(literal integer w)`。
- 它跑一个程序，并查下表的每一条。`install` 每个进程一次，所以它是一个单独的测试程序。

**报错**

| 用到 | 报错 |
|---|---|
| 程序写 `X?` 或 `[X]`（检查错误；登记的源写的是 `install`、`check` 的错误） | `unknown type w? of parameter x; known: w, (A, B) and A->B`、`... unknown type [w] ...` |
| 有类型的宿主函数收或给 `Option` 或 `Result`（`install`、`check` 的错误） | `(extern @pure (m.maybe x:w) w): PATH (SIG) takes or gives an Option, and no installed source declares a type @rust Option`、`... takes or gives a Result, and ... @rust Result` |
| 字面量没有看得见的绑定（检查错误） | `no (literal integer ...) is visible: 3 has no type`、`no (literal string ...) is visible: "a" has no type` |
| 给出要写出的值（检查错误；会话写出一项的值时同样） | `the program writes its value one: no installed source declares a trait @display`、`the session writes its value: ...` |
| 程序的类型写 `@written` | `NAME: @written is declared by a registered source` |

- `== is no infix operator here: ...`：没有库声明 `==`、`<`、`<=` 时写它们。
- `unknown trait`：`where` 写的 trait 没有。

</details>

<a id="running"></a>
## 6. 运行

宿主经 `Program`、`run`、`execute`、`Session` 读、查、跑程序；错误都是 `Error`。

**`Program`**：读程序的状态。

- `Program::new()` 在模块 `program` 里，每个程序都是（《[名字和模块](modules_cn.md#import)》 第 3 节）；它导入的文件从当前目录数起。
- `Program::in_dir(dir)` 同上，导入的文件从 `dir`（程序文件所在的目录）数起。
- `read(text)` 读一段源文本。其中的位置用这段文本的名字写（`Text::named`），没有名字时是 `<source>`（《[检查与警告](errors_cn.md#positions)》 第 0 节）。
- `finish()` 检查并给出 `(Compiled, 警告)`。

**运行程序**

- `run(source, &options)`：读、查、跑，给出 `Outcome { value, warnings }`。`source` 同 `Program::read` 的，`impl Into<Text>`。
- `execute(&compiled, &options)`：跑读好的程序，给出 `Ran { value, written }`。
  - `value` 是最后一个顶层语句的值（最后是定义或赋值时没有）。
  - `written` 是它照类型的 `show` 写出的文本。
- `execute_then(&compiled, &options, f)`：同 `execute`，然后在程序最外层的作用域里调用 `f`（全局变量还是程序给的值），给出 `(Ran, f 的结果)`。测试用它在默认程序的变量下调用库的代码。

**`Options { max_depth, output, args }`**

- `max_depth` 是在进程里运行时嵌套调用的最多层数，默认（`Options::default()`）2000（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）；编译成 Rust 的程序不数调用，也不读它。
- `output`（`Option<Rc<dyn Fn(&str)>>`）是这次运行的输出口。宿主函数每次 `Cx::output(text)` 调用它一次，给出 `text`（std 的 `print` 每次给出写的一行连同换行，`"a 1\n"`）。
- `args`（`Option<Rc<[String]>>`）是程序的参数。`None`（默认）是启动这次运行的运行的参数，最外层没有。

**`Error`**

- 读、查、跑的错误都是 `Error`。`run`、`execute`、`install`、`check` 和原生代码都返回 `Result<_, tenon_lang::Error>`。
- 消息是私有的：`Error::new(msg)` 做一个，`message()` 读，`Display` 只写出消息。在进程里运行的库函数给出它自己的错误时，`function()` 是那个函数的全名（`M.NAME`）。
- `position()` 给出错误在源里的位置，一个 `Position`（`path()`、`line()`、`column()`，列数字符，`Display` 写成 `PATH:LINE:COL`），没有位置的错误没有（《[检查与警告](errors_cn.md#positions)》 第 0 节）。`Error::new` 做的没有位置，`at(position)` 放上一个；读、查、跑给出的错误带着各自的位置，宿主函数给出的错误取它那次调用的位置。
- `report()` 是命令为它写的那一行：`PATH:LINE:COL: M.NAME: MESSAGE`，没有位置或函数时不写那一部分；`tenon`、`tenon repl`、`tenonc`、编译后程序的 `main`、Python 模块和网站都写这一行。
- 宿主函数的 panic 穿过这次运行，到启动它的地方。接住它的宿主看到的全局变量、输出去向和状态都和这次运行之前一样，`Session` 和送入这段文本之前一样；下一次运行不受影响。在进程里和编译后相同。

**`Session`**：交互式会话（《[交互式会话](repl_cn.md)》），一个逐项增长的程序。

- `Session::new(libs)` 装好 `libs`（同 `install`）并开始模块 `program` 里的一个程序。
- `feed(text)`（`text` 同 `Program::read` 的，`impl Into<Text>`）把 `text` 的项作为程序的下一项读入、只检查新的、执行它们，给出 `Reply { value, shown, ty, warnings }`：
  - `value`：它的语句给出的值，定义、导入、赋值没有；
  - `shown`：照类型的 `show` 写出的文本，文本加引号，函数值、类型含函数值又没有 `show` 的值是它的类型；
  - `ty`：值的类型（`Ty`）；
  - `warnings`：不含交互时没有意义的两种。

**`shell::main(libs, args)`**：命令行 `tenon` 的主体。

- 它装好 `libs`，按 `args`（不含程序名）运行 `FILE`、`-e SOURCE` 或 `-`（从 stdin 读），后面都可以接程序的参数，或 `repl` 开始交互式会话。`shell::args()` 给出进程的参数，不含程序名。
- bin `tenon` 装 std 和库 `std.sys`。宿主装自己的库的 bin 照此叫 `tenon-库名`，用法相同，同在一个 target 目录里不会互相覆盖。

<details>
<summary>例子</summary>

先装上库，再用一个收集 `print` 所写内容的输出口读入、检查、运行程序，取自 `tenon-rust/toy-build/tests/compiled.rs`（有删节：`text` 是程序的源文本，`outcome` 把打印的各行和结果合成一段文本）：

```rust
fn run(f: impl FnOnce(&Options) -> Result<Option<String>, Error>) -> String {
    let printed = Rc::new(RefCell::new(Vec::new()));
    let sink = printed.clone();
    let options = Options { output: Some(Rc::new(move |s: &str| sink.borrow_mut().push(s.to_string()))), ..Options::default() };
    let r = f(&options);
    outcome(&printed.borrow(), r)
}

tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
let closure = run(|o| {
    let mut p = Program::new();
    p.read(text.clone())?;
    let (c, _) = p.finish()?;
    execute(&c, o).map(|r| r.written)
});
```

</details>

<details>
<summary>细节</summary>

**`Program`**

- `read(text)`：
  - 可以分几次读。
  - 导入的文件按当前目录找。
  - 位置的行和列从这一段的开头数起，这一段的名字是位置的路径：`Text::from(s).named("prog.tn")`。
- `text` 是 `impl Into<Text>`：`String` 移进来，`&'static str` 借用。都不复制，程序的字面量和项都借用这一份文本。
  - `Text` 是一份共享的源文本：`From<String>`、`From<&'static str>`、`From<Cow<'static, str>>`，`Deref<Target = str>`；`named(name)` 给它写位置用的名字，`name()` 读出。
  - 只有借来的 `&str` 的调用方自己写 `.to_string()`，复制在调用处看得见。
- 字段 `passes` 是读到这里的 `Compiled`。

**`Options { max_depth, output, args }`**

- 层数按这次运行数：原生代码里再 `execute` 的运行从 0 数起，`Fun::call` 和它所在的运行合起来数。
- `None`（默认）是启动这次运行的运行的输出口。原生代码在运行里再 `execute` 的运行写到外面的运行的输出口，最外层是进程的 stderr，那里写不进去的丢掉。
- 输出口是线程的状态，运行结束时恢复。
- 核心自己不往输出口写：`assert` 的失败是错误，警告是返回的。

**给全局变量设值**

- 宿主要给全局变量设值时把 `NAME = VALUE` 写进程序的源（《[程序](program_cn.md#run-api)》 第 3 节）。`tenon-rust/toy-build/programs/limit.tn` 这样设 `toy.time_limit = 0`。
- 编译成 Rust 的程序用生成的 `Settings`（第 10.2 节）。

**编译成 Rust 的程序**

- 读入、检查在构建时做完，运行时进程不用 `install`。
- 生成的模块给出 `run`、`run_with(cx, &settings)`，在 `rt::run(&options, ..)` 里跑，全局变量的值由 `Settings` 给（第 10.2 节）。

**`Error`**

- 错误只作为结果 `Err(e)` 离开宿主函数；在进程里和编译后一样，运行在那里以 `e` 结束，这次调用之后的都不运行。
- 函数参数可能在一个 Rust 库的回调里运行，而回调不能返回 `Result`（只给出 `bool` 或 `Option`）。这时宿主函数把错误留在回调外面的局部变量里，库返回后再把它返回；有了错误以后回调不再调用函数参数。玩具宿主的 `kept`，用 `Vec::retain`：

```rust
pub fn kept<C: Cond<Sym>>(cx: &Cx, c: &C, mut g: List<Sym>) -> Result<List<Sym>, Error> {
    if past() {
        return Ok(g);
    }
    let mut error = None;
    g.retain(|s| {
        error.is_some()
            || c.holds(cx, s).unwrap_or_else(|e| {
                error = Some(e);
                true
            })
    });
    error.map_or(Ok(g), Err)
}
```

**`Compiled` 和内存**

- 跑的程序只经 `Compiled`：宿主不碰语法树。
- 宿主要给程序配上自己的东西时（比如运行前要设好的外部状态），包一个 `Compiled`，`Deref` 到它，运行时调 `tenon_lang::execute`。
- 读、检查、运行一个程序做出的东西都归持有它们的 `Compiled`、`Session` 或运行：语法树、检查写下的类型、接点和字典、读程序时做的标签构造函数、`case` 和方法、各处第一次运行时编出的代码。
- 最后一个持有者丢掉时一起释放。所以反复编译、运行、丢掉程序或往会话里喂项，进程不会按程序增长。
- 每个进程留下的只有登记表、序言和至多 8 个程序开头导入的库（按最近用过的留）。
- 全局变量和标签的名字按名字留，新名字才增加。

**`Session`**

- 它自己不读不写，读行、写出由调用方做。
- 出错时 `feed` 给出 `Error`，会话回到这一项之前。
- `load(module)` 是 `feed` 一个 `(import MODULE)`，读过的文件再读一遍。
- `set_options(options)` 设之后读入的项怎样运行，同 `execute` 的 `Options`：调用嵌套的最大深度和输出口。
- `Session` 里有 `Value`，不跨线程。全局变量的值是它自己的，不影响同一线程上别的运行。

不改变会话的查询：

| 查询 | 给出 |
|---|---|
| `type_of(expr)` | 类型的文本（不执行） |
| `info(name)` | 名字是什么，同 `:i` 写的（《[交互会话](repl_cn.md#commands)》 第 2 节），多行文本 |
| `browse(m)` | 模块 `m` 的列表，`None` 是程序自己的模块 |
| `show()` | 到现在的程序，一项一行，供阅读 |
| `history()` | 读入成功的项，照 `tenon repl` 读的写法，`:save` 写出的 |
| `complete(prefix)` | 以 `prefix` 开头、程序看得见的名字，也有字段（`.FIELD`），排好序 |

**`shell::main`**

- `repl` 在 `Session` 上读行、写出（《[交互式会话](repl_cn.md)》）；feature `repl` 打开时终端上有行编辑。
- 程序在模块 `program` 里。`FILE` 的 import 按它所在的目录找，别的按当前目录找。
- 警告和错误写到 stderr（出错时退出码 1，用法不对时 2），程序的值照它的 `show` 写到 stdout。流关闭了或写不进去时照《[程序](program_cn.md#command)》第 4 节；`shell::end` 对一次运行的结果这样做，生成的 `main.rs` 也调用它。
- `shell::Typed` 像 `repl` 那样一行一行地接会话的行（`line`、`prompt`）：会话能回答的命令它回答，项它喂给会话，要由循环做的（`:q`、`:load`、`:reload`、`:save`、`:replay`、`:set time`）作为 `Asks` 交回。网站的 REPL 页（`tenon-web`）用它，并拒绝这些命令。

**Python**：宿主的 Python 模块从 crate `tenon-py` 导出这些入口，`tenon_py::init(libs)` 定下它的库（《[Python 绑定](python_cn.md#host-module)》 第 5 节）。

**`testing`**（feature `testing`）：两个 crate 共用的测试运行器。它只给测试用，接口在任何版本都可能变：用它测试的宿主要锁定版本。

- `lang_files(&LangFiles { dir, libs, naive })` 是不用 libtest 的测试的 `main`。`dir` 下每个 `.tn` 的每段程序在一个子进程里读、查、跑，结果和 `# expect` 行比较（`UPDATE_GOLDEN=1` 重写）。
  - `# ---` 一行分开两段程序，在三引号的字符串里也一样，所以字符串里不能有这样的行。
  - `naive` 为真时，每段程序再跑一次，代码用 `testing::naively` 做成：每个值都存起来、读时复制、留到帧结束。结果应当相同；不同处写成 `# expect naively: ...` 行。所以被测的程序在一个进程里每次运行都要给出相同的结果。
- `golden(&Golden { dir, root, name, command, cut })` 在 `root` 里跑 `dir/cases.txt` 的每个命令行，和 `dir/out/` 的快照比较。`[repl]` 一组的每行是一个文件，它的行从 stdin 喂给 `repl`。

</details>

## 7. 值和 Rust 类型

进程里的值是 `Value`；宿主的外部类型、参数和结果的 Rust 类型都和它互转。

- `Value` 是进程里运行的值。编译成 Rust 的代码不用它：值是各自的 Rust 类型（第 10.3 节），宿主读它的全局变量时才换成 `Value`（第 8 节）。

**一个宿主的外部类型 `T`** 要：

1. 实现 **`Foreign`**：`const NAME`（登记的名字，`"sym"`）、`same(&self, o)`（相等，`distinct`、`first`、`same` 用）、`show(&self)`（写法）。
2. 实现 `Clone`。值是共享的，克隆应当便宜：`Sym`、`Tally` 里是 `Rc`。
   - 于是 `T` 有 **`Rep`**（载体 `obj`：`from_value`、`into_value`），能按值作结果，作函数参数收和给的值，作其中的 `List`、`Option` 或元组的元素。参数自己写 `&T`。
   - **`RepRef`**（`&T` 借用读出）对每个 `Foreign` 都有。
3. 在源里写 `(foreign @clone NAME obj)`，在 `Library` 里 `foreign::<T>(path)`。
   - `@clone`：编译成 Rust 的代码也直接存 `T`、按 `Clone` 复制，宿主函数可以收 std 的 `List<T>`。不写时存 `Rc<T>`（《[标准库](std_cn.md#foreign-declarations)》 第 1.1 节）。
4. 要比较、写出时在源里写 `(impl @structural (eq NAME) (extern @pure (== x:NAME y:NAME) num))`、`(impl @structural (show NAME) (extern @pure (show t:NAME) text))`，代码调用 `Foreign::same`、`Foreign::show`。

<details>
<summary>例子</summary>

玩具宿主的 `sym`（`tests/toy/mod.rs`，以及 `tests/toy/sym.tn` 里它的项）：

```rust
/// A symbol: text that is a value of its own type.
#[derive(Clone)]
pub struct Sym(Rc<str>);

impl Foreign for Sym {
    const NAME: &'static str = "sym";

    fn same(&self, o: &Sym) -> bool {
        self.0 == o.0
    }

    fn show(&self) -> String {
        self.0.to_string()
    }
}

pub fn eq(x: &Sym, y: &Sym) -> i64 {
    x.same(y) as i64
}

pub fn show_sym(s: &Sym) -> String {
    s.show()
}
```

```text
(foreign @clone @rust crate::toy::Sym sym obj)
(impl @structural (eq sym) (extern @rust crate::toy::eq @pure (== x:sym y:sym) num))
(impl @structural (show sym) (extern @rust crate::toy::show_sym @pure (show s:sym) text))
```

</details>

**参数和结果的 Rust 类型**（`NativeFn::of`）

`Arg`（值参数）：

| Rust 类型 | 取 |
|---|---|
| `i64`、`u64`、`u32`、`u8`、`u16`、`i8`、`i16`、`i32` | `word`：和这个 Rust 类型一起登记的类型的值（std 的 `num` 是 `i64`，别的整数类型是自己名字的 Rust 类型） |
| `f64`、`f32` | `float`：和这个 Rust 类型一起登记的类型的值（std 的 `f64`、`f32`） |
| `Arc<str>`、`String` | `str` |
| std 的 `List<T: Data>` | std 的列表（`obj`），每个元素按 `T` 读 |
| std 的 `Dict<K: Data, V: Data>` | std 的映射（`obj`），每个键按 `K` 读，每个值按 `V` 读 |
| `Value` | 任何值，泛型的函数在它上面实例化 |
| `&T`（`T: RepRef`） | 借用，不复制：`&Sym`、`&str`、std 的 `&List<Value>` 和 `&Dict<Value, Value>`、`&Value` |
| `Option<A>` | `X?` |
| `Result<A, B>` | `(result X Y)` |
| `(A, B)`…… | 元组，至多 12 个位置（更长的 Rust 没有实现它的 trait）；在 `Value` 上的泛型函数收更长的 |

`Ret`（结果）：

- 任何 `Rep` 的类型（std 的 `List<T>`、`Dict<K, V>` 也是）、`Value`。
- `Option<T>`：`None` 是 none，`Some(x)` 是 `x` 的 `some`。
- `(A, B)`……（至多 12 个位置）。
- `()`：没有结果的声明（`print`、`assert`）。
- `Result<T, E>`，`E` 不是 `tenon_lang::Error`：`Ok(x)` 是 `x` 的 `ok`，`Err(e)` 是 `e` 的 `err`，是整个结果或结果的一部分。`E` 同 `T` 一样是这里列出的类型：`fn half(n: i64) -> Result<i64, String>` 声明成 `(extern (half n:num) (result num text))`。
- `Result<T, Error>`：代码自己的失败，它结束运行，所以声明的结果是 `T`；是整个结果，不是结果的一部分。会失败、又给出 `result` 的是 `Result<Result<T, E>, Error>`。

**std 的映射**（`tenon_std::Dict`）

- `Dict::of_value(&v)` 给出一个是映射的值（比如全局变量的值，第 8 节）的 `Dict<Value, Value>`；`iter()` 按顺序给出它的各项，`len()` 给出项数。
- 宿主用 `tenon_std::dict` 的函数做映射、改映射，它们收键的顺序，一个 `tenon_std::num::Ord<K>`：宿主函数收到的 `where k: ord` 的字典，或宿主自己的。只有声明的库收、给编译后代码的 Rust 类型的 `Dict<K, V>`。

**值不跨线程**

- `Value` 里有 `Rc`（`Obj`、元组、和类型），不是 `Send`。
- 登记表是整个进程的，所以 `NativeFn`、有类型的宿主函数、`on_start` 要 `Send + Sync`。
- 每个线程各自跑自己的程序；要并行时用多个进程。

<details>
<summary>细节</summary>

**`Value`**

- 它的变体，按载体分：

| 变体 | 载体 | 装的 |
|---|---|---|
| `Word(u64)` | `word` | std 的整数类型，存 Rust 的 `x as u64`：无符号零扩展、有符号符号扩展，所以 `num` 的 -1 是 `Word(u64::MAX)`；条件，不是 0 为真 |
| `Float(f64)` | `float` | `f64`；`f32` 无损扩展 |
| `Str(Rc<Arc<str>>)` | `str` | `text` |
| `Obj(Obj)` | `obj` | 库的外部值，std 的列表也是 |
| `Fn(...)` | | 函数值 |
| `Tuple(Rc<Inner<Fields>>)` | | 元组 |
| `Sum(Sym, Option<Rc<Inner<Value>>>)` | | 和类型的值，`X?` 也是；标签是标签名的 `Sym`，按编号比较 |
| `Tag(Sym, Rc<Inner<Fields>>)` | | 定义里写的是元组类型的标签（`cons: (a, (lst a))`）的值：各个位置，放在这些位置组成的元组的那种内存里；类型变量代表元组的标签（`some (1, 2)`）是 `Sum` |
| `Nothing` | | 没有值的位置 |

- `Inner<T>` 解引用成 `T`，用 `into()` 做、用 `take()` 取出；栈快用完时在新的栈段上丢弃。
- `Fields` 解引用成各个位置 `[Value]`；三个以内就放在里面，所以一个元组，以及用它做的 `Tag` 的值，只分配一次；用 `into()` 从 `Vec` 或数组做出。
- 和类型的值：`Value::none()`、`Value::some(v)`、`Value::opt(o)`、`as_some()`、`into_some()`；`Value::ok(v)`、`Value::err(v)`、`as_result()`、`into_result()`；`tag_name()` 给出标签的 `Sym`。
- `Value` 是 16 字节（`Result<Value, Error>` 经寄存器返回），对象和元组由克隆共享。
- `same(o)` 是元素的相等：外部值按 `Foreign::same`，`Float` 按 IEEE 754 的 `==`（`NaN` 不等于任何值，`0.0` 等于 `-0.0`）。

**宿主的外部类型**

- `type_name(&self)` 默认是 `NAME`。只有一个 Rust 类型装几种类型的值时另给（`rt::Held`，第 10.1 节）。
- `@structural` 说代码就是它们，运行时于是直接调 `Value::same`、`Foreign::show`，不经代码（`distinct` 的快路，《[trait 和实现](traits_cn.md)》 第 2、7 节）。
- 比较、写出有别的规则的不标。
- 只由源声明的库不给自己没有 `@clone` 的 `obj` 类型标，那些类型不一定实现 `Foreign`；`tenonc` 拒绝那里的标注（《[用 Rust 库：tenonc](tenonc_cn.md#traits)》 第 5 节）。

`Obj` 是共享的外部值：`Obj::new(v)`、`get::<T>()`、`only()`（别处没有持有它）、`same(o)`（总是按 `Foreign::same`，同编译后的代码的比较）、`show()`、`type_name()`。

**参数和结果的 Rust 类型**（`NativeFn::of`）

- 每个数类型和浮点数类型有一个 Rust 类型，就是和它一起登记的那个（`word`、`carried`）：`num` 是 `i64`，`u64` 是 `u64`，`f32` 是 `f32`，宿主自己的类型是它自己的。数类型的参数或结果只是那个 Rust 类型，在 option、元组、列表和函数参数的函数里也是；别的 Rust 类型是 `install` 的错误（第 5 节），不做任何转换。Rust 的 `usize`、`isize`、`bool` 不是哪个类型的：要用它们的宿主函数收或给出 `i64`，在自己的代码里转换（`usize::try_from(n)`、`n != 0`）。
- `HostArg` 是有类型的宿主函数的参数：每个 `Arg`，加上 `&RunStep`、`&RunCond`、`&[RunStep]`、`TailParam`、`&Cx` 和字典 `&RunDict`（第 3 节）。
- `EachArg` 是最后一个参数 `&[&dyn Apply<R>]`。
- `word`、`float`、`str`、`obj` 的参数不分配。

- `HostRet` 是有类型的宿主函数的结果：每个 `Ret`、`Tail<A>`（第 3 节），和这些的 `Result<_, Error>`。

`Rep` 有实现的类型：

- `i64`、`u64`、`u32`、`u8`、`u16`、`i8`、`i16`、`i32`（`word`，字是 `x as u64`）；
- `f64`、`f32`（`float`）；`Arc<str>`、`String`（`str`）；`Foreign + Clone`（`obj`）；库为自己的类型实现它（std 的 `List<T>`、`Dict<K, V>`，`obj`）；带类型参数、编译后的代码按另一种参数的 Rust 类型存的（`[text]` 的 `List<String>`），再实现 `rt::Each`，它逐个重造各部分（第 10.6 节）。
- `from_value` 不会失败：检查已经保证实参是参数的类型。

**值不跨线程**

- 全局变量的值、状态栈和缓存都是每个线程各自的。
- 代码要用线程的状态时放在 `thread_local!` 里（玩具宿主的 `TIME_LIMIT`、`MODE`、`BUDGET`、`MEMO`、`MEMO_HITS`、`COPIES`）。

</details>

<a id="globals"></a>
## 8. 全局变量：`Global`

原生代码经 `Global` 读语言的全局变量：按全名找一次，之后不再按名字读。

- `on_start` 里用 `Start::global(full)` 找一次，之后读得到的 `Global`。
- `full` 是 `Full`，宿主在进程里驻留一次，如放进 `LazyLock`。
- 程序没定义这个变量时 `Start::global` 给出 `None`。

读 `Global`：

- `word()`：当前作用域里绑定的字，`Option<u64>`；`as i64` 得到 `num`。变量还没有值时（不在运行里、定义之前）是 `None`。全局变量没有默认值。
- `value()`：当前绑定的值；还没有值时是 `Value::Nothing`。
- `with(v, f)`：`f` 期间变量是 `v`，同一个只有赋值的序列，之后恢复（测试用）。宿主函数不对程序把值交给它的变量调用它：编译后的代码就地借出那个值（第 10.5 节），这样的调用会 panic。
- 交出去的 `Global`（`Start::global`、`Compiled::global`、生成的 `global` 和 `GLOBALS.get`）把它的变量记为宿主会读：此后运行在本该把值取走的地方改为复制（第 10.5 节），因为宿主函数在任何调用里都可能读它，`@pure` 的也一样。

玩具宿主读时限和别的变量：

```rust
fn start(s: &Start) {
    static NAMES: LazyLock<[Full; 3]> = LazyLock::new(|| ["toy.time_limit", "toy.mode", "toy.budget"].map(Full::of_text));   // 每个进程驻留一次
    let [time_limit, mode, budget] = *NAMES;
    TIME_LIMIT.with(|t| t.set(s.global(time_limit)));
    MODE.with(|m| m.set(s.global(mode)));   // 一个文本变量，读 value()
    BUDGET.with(|b| b.set(s.global(budget)));
    MEMO.with(|m| m.borrow_mut().clear());        // 每个程序从空的缓存开始
    // ...
}
fn past() -> bool {
    let Some(g) = TIME_LIMIT.with(Cell::get) else { return false };
    let Some(at) = g.word().map(|at| at as i64).filter(|at| *at != UNLIMITED) else { return false };   // toy.tn 的 unlimited，i64::MAX
    clock_ns() as i64 >= at.saturating_mul(1_000_000)
}
```

<details>
<summary>细节</summary>

- `Compiled::global(full)` 也给出 `Global`（命令行、测试；`full` 是文本 `M.n`）。

**编译成 Rust 的程序里**

- 编译成 Rust 的程序开始时（生成的 `run_with`，第 10.2 节）同样调用已装的库的 `on_start`。
- `Start::global` 给出它的每个类型里没有函数值的全局变量：
  - 类型的载体是 `word` 的读生成代码里的格子；
  - 别的经 `rt::Conv` 和值互转（生成的 `value_gI`、`bind_gI`）；
  - 生成的和类型的 `Conv` 按标签的 `Sym` 转：每个和类型一个 `rt::Tags`，进程里第一次用时驻留它的标签名，之后按编号比较；
  - `value()` 给出值，`with` 在 `rt::scope` 里绑定。
- 类型里有函数值的全局变量不给（它的值作不成 `Value`）。类型里有存在 `Rc` 里的外部值的，或者有载体是 `word`、`float`、`str` 而由库自己的 Rust 类型装的值的，也不给；变量自己是 `word` 类型的给。
- 进程没有 `install` 时不调用 `on_start`，宿主在运行前自己做它做的事：
  - 生成的模块的 `global(full)`（`full` 是 `Full`）给出同样的 `Global`；
  - `GLOBALS` 是全部，一个 `rt::Globals`：按模块和名字写出，有库带 `on_start` 时第一次开始驻留成 `Full`，之后按编号找，没驻留时按文本比；
  - `tenon-rust/toy-build` 的测试 `uninstalled` 这样找到 `toy.time_limit`。
- 两条路上 `Global` 的读法相同。

**时钟和时限**

- 语言没有时钟：要时钟的库自己有。玩具宿主的 `clock_ns()` 是进程第一次读时钟以来的纳秒数，它的 `extern` `clock`（`toy.clock`）给出的是它的毫秒。
- 时间限制是库自己的事：核心没有截止时间。库从它的全局变量读限制、用自己的时钟比。
- “不限”也是库自己定的值（玩具宿主的 `unlimited`，最大的数）。

</details>

## 9. 视图

宿主看函数体、列出模块时只读视图，不碰语法树。

- **`Expr`**：`Compiled::def_body(full)` 给出的函数体：`text()`（一行）。
- `Compiled` 的查询：
  - `full_names(n)`：不带模块的名字在程序里指哪些全名；
  - `global(full)`；
  - `variables(m)`：程序定义的模块 `m` 的变量名，按首次定义的顺序，如 `toy` 的 `keep`、`limit`、`use_upper`……；
  - `did_you_mean(said, n, known)`：未知名字的报错加上建议；
  - `signature(name)`、`def_signatures(keep)`、`value_type()`；
  - `shown_type(t)`：照程序的写法写类型 `t`。在程序之外用 `Display` 打印的 `Ty` 照序言看到的写：打开的模块的类型定义写短名，别的写全名（`program.color`）（《[名字和模块](modules_cn.md#printing-names)》 第 6 节）。
- **`Registry::modules()`**：登记的模块，`Module { name, about, opened }`，每个程序都打开的在前。
- **`Registry::module_listing(m, &compiled)`**：模块 `m` 的声明，各带说明：外部类型在前，然后是 `compiled` 在这个模块里的 `def` 的签名。
- 宿主列出它的库时由这两个写出。

<details>
<summary>细节</summary>

- 名字照程序看得见的写法写出（《[名字和模块](modules_cn.md#printing-names)》 第 6 节）。
- 会话的 `show()`（第 6 节）一项一行写出到此为止的程序。
- `Registry::builtins()` 是全部内置函数，按 `Builtin::id` 排，它是函数在源读入的次序里的位置，在进程里不变；还没读的源先读，有错误的源不在内（`Builtin` 的 `name`、`module`（`Sym`）、`sig`、`id`、`typed()`）。

</details>

<a id="rust"></a>
## 10. 编译成 Rust

读完、检查完的固定程序可以编译成 Rust 源码，和宿主的 Rust 一起编译。

- 做这件事的是 crate `tenon-rust`（目录 `tenon-rust/`，库 `tenon_rust` 和命令 `tenonc`）。它依赖 `tenon-lang`，`tenon-lang` 不依赖它。
- 生成的代码里没有 `Value`：值是各自的 Rust 类型，内置函数按项声明的 Rust 路径直接调用。
- 运行时才给出的程序（重定义、`tenon -e`、`repl`、`Session`、Python 的 `run`）只在进程里运行（第 10.7 节）。

<details>
<summary>细节</summary>

- 它读的 IR（`tenon_lang::ir`）和进程里运行的是同一份：降低（`ir::lower`）把检查完的程序变成带类型的多态 A-normal form。
- 接点、转换、`@inline` 的展开、捕获、算层的调用、自尾调用、`Fun::id` 的规则都只在降低里定下，两条路一样。

两条路从降低出来的 IR 起分开：

| | 进程里（闭包编译） | 编译成 Rust |
|---|---|---|
| 读的 IR | 多态的 IR，不单态化 | `ir::compile`：降低并单态化（与解释器同一个按需的实例引擎），再做所有权（`ir::ownership`），每遍后 `ir::lint` |
| 什么时候降低 | 一个函数第一次被调用时降低它（所以启动不贵） | 一次降低顶层和从它够得着的全部函数 |
| 类型变量和 `where` 的字典 | 运行时传字典；字典已知的方法调用直接调方法的代码 | 每个（函数，类型）一个实例，字典在实例里换成具体的 |
| 值 | `Value`（按载体 `word`、`float`、`str`、`obj`），数在帧里按字存（`float` 的值按一般的 `Value` 存） | 各自的 Rust 类型（第 10.3 节） |
| 借用和转移 | 每个值原样传；在所有权那一遍的同一个遍历（`own::last_reads`）找出的最后一次使用处移走 | 照所有权那一遍的标记做：传 `&T` 或 `T`，最后一次使用时移走，原地借用 |
| 产出 | 闭包，存在程序的代码表里 | Rust 源码，交给 rustc |

所以一条语言规则改在降低里，两条路一起变；单态化和所有权只影响生成的 Rust 怎样写，不改语义。

</details>

<a id="tenonc"></a>
### 10.1 `tenonc` 和 `tenon_rust` 的函数

**`tenonc FILE.tn [-o OUT.rs] [--ir] [--main]`**

- 装 std 和 `FILE` 导入的库的源（同下面的 `tenonc build`）。
- 读、查 `FILE`（在模块 `program` 里；`import` 按它所在的目录找），把它的 Rust 模块写到 stdout 或 `OUT.rs`。

<a id="tenonc-build"></a>
**`tenonc build FILE.tn [-o DIR] [--debug]`**

- 把程序编成一个 crate 并构建它。用法、生成的 `Cargo.toml` 和 `main.rs`、输出见《[用 Rust 库：tenonc](tenonc_cn.md#tenonc-build)》 第 6.1 节。

<a id="tenonc-tenon"></a>
**`tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- 构建一个装了 std 和这些库的 `tenon`，用法见《[用 Rust 库：tenonc](tenonc_cn.md#tenonc-tenon)》 第 6.2 节。

<a id="tenonc-python"></a>
**`tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- 同样的库放进 Python 模块 `NAME`，用法见《[用 Rust 库：tenonc](tenonc_cn.md#tenonc-python)》 第 6.3 节。

**`tenon_rust::registration(&[Source { module, file, text }])`**：已经装上的这些库的登记代码。

<details>
<summary>细节</summary>

**`tenonc FILE.tn [-o OUT.rs] [--ir] [--main]`**

- `--ir` 写出它的 IR（`ir::dump`）。
- `--main` 写出一个 crate 的 `main.rs`：运行程序，值照它的 `show` 写到 stdout，错误（`Error::report`）写到 stderr、退出码 1，和 `tenon` 用同一个 `shell::end`。
- `tenonc` 自己出错时照 `tenon` 的写法写出错误（源里的写成 `PATH:LINE:COL: ...`，否则只写消息），退出码 1；用法不对时 2。

**`tenonc build FILE.tn [-o DIR] [--debug]`**

- 库的源由 `tenon_lang::library_files` 找出。每个作 `Library::declared`（库名、模块名都是它的路径名，从程序的目录数起，`Library::source_file`）和 std 一起装上。
- `Cargo.toml` 的依赖是 `Registry::crates`，`main.rs` 是 `main_source`。
- 库的函数按项声明的路径直接调用。参数和结果的转换见第 10.6 节，接得上的 Rust 类型见《[用 Rust 库：tenonc](tenonc_cn.md#types)》 第 3 节。
- 例子：`tenon-rust/tests/plain/`，测试 `tenon-rust/tests/build.rs`。

**`tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- 库同样先作 `Library::declared` 装上。
- crate 的 `src/main.rs` 是 `tenon_rust::registration` 给出的登记代码加上 `main`：`tenon_lang::shell::main(vec![tenon_std::library(), tenon_std::sys::library(), library_0(), ...], &tenon_lang::shell::args())`。

**`tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]`**

- crate 的 `src/lib.rs` 是同样的登记代码加上声明式的 `#[pymodule]`：导出 `tenon_py` 的名字，调用 `tenon_py::init(libraries)`，`libraries` 给出 `vec![tenon_std::library(), library_0(), ...]`（《[Python 绑定](python_cn.md#host-module)》 第 5 节）。

**`tenon_rust::registration`**

- 它先读一段 `(import @qualified M)` 的程序，让 `impl` 的 `extern` 方法的声明读进来。
- 每个库写一个 `pub fn library_K() -> tenon_lang::Library`，`K` 是它从 0 数起的位置（模块名可以含 `.`，不是 Rust 的名字）（`Library::new`、`source_file` 写进源的文本、每个外部类型、每个 `extern` 的代码），前面是它们用到的 `use`。
- 每个 `extern` 项（`ir::module_externs`，`impl` 的方法也是）一个包装函数，按项声明的 Rust 路径登记（`Library::glue(full, Named { f, path })`，所以路径的核对照旧，项也可以带 `@rust TYPE` 参数）：
  - 参数是调用给的值（`rt::Taken`，签名上算拿走；方法是 `&Value`，字典比较、打印时借给它），经 `rt::Conv` 换成编译后的类型；
  - 再照编译后的代码调用只有声明的库那样调用（`rt::Pass`、`rt::Deep`、`rt::Given`、`rt::Out`），只是用 `rt::wrap(..).named("M.NAME")?`，所以在进程里库自己的错误是 `M.NAME: E`（第 10.6 节）；
  - 结果经 `rt::Conv::value` 换回 `Value`。
- 外部类型（`ir::module_types`）：
  - `obj` 且没有 `@clone`、没有类型参数的登记成 `rt::Held<PATH>`（`carried`，路径是声明的）；
  - 再由 `rt::held::<PATH>(rt::HeldType { name, show, eq })` 登记它的类型名，以及源里写了 `impl (show T)`、`impl (eq T)` 的 `extern` 时它们的包装函数，各交给 `Cx::new()`（按角色 `ir::role_trait` 找）；
  - `Held` 的 `type_name`、`show`、`same` 用它们（Python 的 `Foreign` 的 `type_name`、`str`、`==` 也是，《[Python 绑定](python_cn.md#values)》 第 3 节）；没写 `show` 时写类型名，没写 `eq` 时只有同一个 `Rc` 相等；
  - `@clone` 的登记成 `PATH` 本身（`carried`），它的 `Foreign` 由库实现；带类型参数的登记成 `Value`，因为包装函数收、给的都是 `Value`，没有函数写出它的哪一个 Rust 类型。
- 每个外部类型一个检查，构建的报错靠它写出是哪个类型（《[用 Rust 库：tenonc](tenonc_cn.md#unfit)》 第 3.3 节）：常量 `const _: () = { type T = PATH; ... };`，里面调用 `rt::declared_word`、`declared_float`、`declared_str`、`declared_clone` 或 `declared_obj`（类型参数带着载体要的约束）。没有 `@clone` 的 `obj` 类型还为 `T` 实现生成的代码里的一个 trait，两个类型是同一个 Rust 类型时就冲突；`@clone` 的由 `rt::declared_name` 比较 `T::NAME`。带类型参数的按包装函数用到的每个 Rust 类型检查。
- `generate` 为程序用到的、只有声明的库的每个外部类型写同样的检查，没有上面这两项。
- 每个包装函数先收这次运行的上下文，同编译后的代码一样经 `rt::host` 调用 Rust 函数，所以函数按自己的签名收或不收 `&Cx`；有 `@closure` 参数的直接调用，不收上下文（第 10.6 节）。不在任何运行里时（上面 `Held` 的 `show` 和 `==`）上下文是新的，状态栈是空的。
- 函数参数收 `&RunStep<Value, Value>`（`...` 的收它们的切片）：包装函数交一个经 `rt::Conv` 转换的 `rt::StepFn`（`...`：`&dyn Step` 的切片），`@closure` 的照编译后的代码那样交 Rust 闭包（下面）。
- `@tail` 参数收 `TailParam<Value>`，交给库函数 `rt::tail_as::<_, T>(p)`，作它自己的 `TailParam<T>`，位置相同，`T` 是声明里调用它的值的编译类型；包装函数给出 `Tail<Value>`，即函数的 `Tail`，值换过（`rt::tail_value`）。
- `@literal` 参数收字面量的文本 `&str`，原样交出。
- `X?` 以外的和类型是编译后的代码按它的形状写的 `enum`（第 10.3 节），在包装函数前写一次，带 `rt::Conv`；包装函数读上面那段 `(import @qualified M)` 的程序编译成的 IR，所以写出的 Rust 类型和编译后的代码相同。
- 载体不是 `obj` 的外部类型、带类型参数又没有 `@clone` 的 `obj` 类型、类型变量、有约束、带函数或存在 `Rc` 里的外部值的和类型（它的 `enum` 没有 `rt::Conv`）是错误（下面）。

**别的函数**

- `tenon_rust::file_libraries(path)`：程序文件 `path` 导入的库的源，每个作一个只有声明的库，按装的次序（被导入的在前）；`path` 自己是库的源时报错。
- `tenon_lang::library_files(paths)`：文件 `paths` 本身是的或导入的库的源（`LibraryFile`：模块、规范路径、文本），按 `import` 找文件的规则递归找。没有文件的导入（登记的源）不管。`paths` 里是程序的文件，它导入的路径从它自己的目录数起，同 `tenon FILE` 运行它时；是库的源的文件，模块是它从当前目录起的路径给出的名字，它的导入也从那里数起（路径不是模块名或出了当前目录时报错）。同一个文件用两个名字报错（《[名字和模块](modules_cn.md#import)》 第 3 节的报错）。
- `tenon_rust::read(source)`：在模块 `program` 里读、查一段源。
  - 导入的文件从当前目录数起。
- `tenon_rust::read_file_program(path, source)`：同上，读文件 `path` 的源，它的导入从这个文件的目录数起（`Program::in_dir`）；`build` 和 `tenonc` 这样读程序。
  - `source` 同 `Program::read` 的，`impl Into<Text>`；`build` 把读到的程序文件的 `String` 移进来，不泄漏也不复制。
- `compile(&compiled)`：检查好的程序的 Rust 模块（`ir::compile`，再 `generate`）。
- `generate(&program)`：所有权那一遍之后的 IR 的 Rust 模块。
- `compile_with`、`generate_with`：同上，程序代码的每个 Rust 函数都在一个 `Budget` 之内（第 10.4 节：`depth`、`width`，以及 `levels`，即一条调用链上按自己的 Rust 类型传的闭包最多几个，0 表示全部抹掉）；`compile` 和 `generate` 用 `Budget::DEFAULT`，或环境变量 `TENON_RUST_BUDGET`（`DEPTH,WIDTH,LEVELS`、`DEPTH,WIDTH`，或一个数给深度和宽度）。
- `main_source(module)`：放着 `module` 的 `main.rs`（`--main` 写的）。
- `ALLOW`：生成的代码不守的 lint，放在装它的模块或 crate 上。
- 模块 `tenon_rust::cargo`（`Cargo.toml` 的行）和 `tenon_rust::diagnose`（构建的报错，《[用 Rust 库：tenonc](tenonc_cn.md#unfit)》 第 3.3 节）是命令 `tenonc` 用的。

**报错**

- `... does not run in process`：`registration` 遇到它登记不了的外部类型或 `extern`（见上）：`M.f: a function with constraints does not run in process`、`M.f: a value of type T does not run in process`（类型变量，错误以它的位置开头，并说明没有这个名字的类型；函数类型，或带函数或存在 `Rc` 里的外部值的和类型）。
- `the foreign type M.T runs in process only as an obj type without parameters`：别的载体的外部类型，或带类型参数又没有 `@clone` 的 `obj` 类型。
- `the foreign type M.T declares no Rust path`、`M.f declares no Rust path`：源里没有 `(rust MODULE)`，项也没写 `@rust`。
- `FILE is a library source (it has (crate ...) or (rust ...)), which a program imports, not a program`：对库的源调用 `file_libraries`，所以 `tenonc FILE`、`tenonc build FILE` 也是。

</details>

<a id="build-rs"></a>
### 10.2 `build.rs` 的写法和生成的模块

宿主在 `build.rs` 里调 `tenon_rust::build(Build { libraries, programs, out, registration })`：

```rust
let toy = tenon_rust::declared("toy", &[("sym", "../../tests/toy/sym.tn"), ("toy", "../../tests/toy/toy.tn")], &["sym"]);
toy.and_then(|toy| {
    tenon_rust::build(tenon_rust::Build {
        libraries: vec![tenon_std::library(), toy],
        programs: &[("memo", "programs/memo.tn"), ("steps", "programs/steps.tn")],
        out: "programs.rs",
        registration: None,
    })
})
.unwrap_or_else(|e| panic!("{e}"));
```

- `tenon_rust::declared(name, sources, opens)` 是宿主的库，只登记源：`Library::declared_host(name)` 登记 `sources`（源的名字和文件的路径，相对包的根）和 `opens`（第 2.3 节）。
  - 构建脚本只看得到声明，所以这些程序的宿主函数收和给的是《[用 Rust 库：tenonc](tenonc_cn.md#types)》 第 3 节的 Rust 类型，由 rustc 找出，不是第 7 节的每一种：数是它的类型的 Rust 类型（`num` 是 `i64`），在列表和 option 里也一样；函数参数收和给的是第 10.3 节的 Rust 类型（`Step<i64, i64>`、`Step<Arc<str>, B>`）。第 7 节的别的类型（`[text]` 的 `List<String>`、`Step<String, String>`）在宿主的 crate 里是 rustc 的错误，而同一个函数登记了（`install`）时会转换：把宿主函数写成上面的类型。
  - 在类型上泛型、而声明在类型变量的地方写了类型的函数（`l:[num]` 的 `fn turned<A>(l: List<A>)`），类型实参由 rustc 推断；推不出时（`type annotations needed`）写在路径上（`@rust PATH::<i64>`），或者在声明里写类型变量。
  - 只有收任何类型的函数收多于 12 个位置的元组，所以里面有这种元组的值按编译后的代码的存法交出和收回（第 10.3 节）。
  - `build.rs` 里不运行宿主的代码，宿主的 crate 也不是 build-dependency。

`build`：

- 按次序装上 `libraries`（`install`，第 5 节）。程序用 std 时 `tenon_std::library()` 放在第一个，它的代码在 crate `tenon-std` 里；
- 读、查 `programs` 的每个文件（Rust 模块的名字和文件的路径），出错时给出 `PATH: 消息`（读不了的文件是 `cannot read PATH: ...`），`build.rs` 就此失败；
- 把每个程序写成 `#[allow(ALLOW)] pub mod NAME { ... }`，一起写到 `OUT_DIR/out`；不在构建脚本里时报错 `OUT_DIR is not set: build runs in a build script`；
- 读过的每个文件（`declared` 的源和程序）发出 `cargo:rerun-if-changed`。

**宿主的 crate**

- 它依赖 `tenon-lang` 和 `tenon-std`，build-dependency 是 `tenon-rust`、`tenon-lang` 和 `tenon-std`（`tenon_std::library()`）。
- 在要放模块的地方写 `include!(concat!(env!("OUT_DIR"), "/OUT"))`。
- 它不需要任何 crate 属性：不管闭包和调用嵌套多深、元组多长，生成的代码都在 rustc 默认的 `recursion_limit` 之内编得过（第 10.3、10.4 节）。
- `tenon-rust/toy-build`（包 `tenon-rust-toy`）是玩具宿主的例子：`build.rs` 编 `programs/*.tn`，`src/lib.rs` 是玩具宿主的代码（`#[path] pub mod toy`）和 `include!`。

**生成的模块**给宿主的是这些（各个 `def` 的函数不公开）：

- `run(cx: &Cx) -> Result<Option<String>, Error>`：`run_with(cx, &Settings::default())`。
- `run_with(cx, &settings)`：用 `settings` 的值的 `run`。
- `Settings`：每个类型的载体是 `word`、`float` 或 `str` 的全局变量一个可以不给的值。
- `GLOBALS`、`global(full)`：宿主读得到的全局变量。
- 它为程序做的 Rust 类型（和类型 `S0`、...，类型名 `T0`、...，字典 `D0`、`P0`、...）也公开，但不是给宿主用的。

**运行它**：`tenon_lang::rt::run(&options, |cx| m::run_with(cx, &settings))`。

<details>
<summary>例子</summary>

给编译后的程序的全局变量设值，取自 `tenon-rust/toy-build/tests/compiled.rs`；`words` 是 `build.rs` 从 `programs/words.tn` 生成的模块，这个程序定义 `half = 7u32`、`byte = 7u8`、`small = 7i16`、`whole = 7`、`wide = 7u64` 并打印它们：

```rust
let mut s = words::Settings::default();
assert!(s.set_word("program.half", 5u32));
assert!(s.set_word("program.byte", 255u8));
assert!(s.set_word("program.small", -1i16));
assert!(s.set_word("program.whole", -5i64));
assert!(s.set_word("program.wide", u64::MAX));
assert!(!s.set_word("program.half", 5u64) && !s.set_word("program.whole", 5u64) && !s.set_word("program.wide", 5i64), "another Rust type");
let got = run(|o| tenon_lang::rt::run(o, |cx| words::run_with(cx, &s)));
assert_eq!(got, "print: 5 255 -1 -5 18446744073709551615\nmemo hits: 0\n");
```

</details>

<details>
<summary>细节</summary>

**登记代码**（`registration: Some((library, file))`）

- `build` 再把宿主名为 `library` 的、已装上的库的登记代码写到 `OUT_DIR/file`（`tenon_rust::host_registration(library)`）。
- 它是一个 `pub(crate) fn register(l: &mut Library)`。对每个外部类型和每个 `extern` 项（`impl` 的方法也是），宿主还没登记的（`Library::has_type`、`has_code`）按它声明的 Rust 路径登记：
  - `obj` 的 `l.foreign::<PATH>(PATH)`、`word` 的 `l.word::<PATH>(NAME, PATH)`、别的载体 `l.carried`；
  - 项 `l.typed(SOURCE.NAME, Named { f: PATH, path: PATH })`。
- 项的函数要是按语言的类型写的宿主函数（第 3 节）。
- 收函数的、类型里有类型变量或多于 12 个位置的元组的、有约束的项在 Rust 里是泛型，实例化的类型只有宿主知道（`best::<RunStep<..>>`、`skip::<Value>`）。
  - 生成的代码不登记它们，宿主自己登记，在调 `register` 之前之后都可以。
  - 带类型参数的外部类型也是，带 `@mut` 或 `@rust TYPE` 参数的项也是：它们调用不认识语言的 Rust 函数。
- 只在类型上泛型的函数可以在声明的路径上写出实例化（`@rust PATH::<crate::toy::Sym>`），编译后的代码也照这个路径调用。
- 宿主在登记库的模块里 `include!(concat!(env!("OUT_DIR"), "/FILE"))`。`library()` 里先登记源、`opens`，再 `register(&mut l)`，然后登记泛型的项和 `on_start`（玩具宿主的 `library()`，第 2 节）。代替 `register` 会登记的代码要在 `register` 之前登记，`register` 就跳过这一项；放在之后，这一项的代码就登记了两次，`install` 报错。
- 玩具宿主没有 `build.rs`：它编进 `tenon-lang` 自己的测试，`tenon-lang` 不能依赖 `tenon-rust`。所以生成的 `tests/toy/registered.rs` 放在仓库里，`tenon-rust` 的测试 `registered` 核对它是生成的那份（`UPDATE_GOLDEN=1` 重写）。

**宿主的 crate**

- `tenon-rust/toy-build` 就是这样的 crate：它的 `build.rs` 把 `programs/` 的程序编成模块 `memo`、`limit`、`globals`……，各有自己的 `run`。

**生成的模块**

- `run_with(cx, &settings)`：
  1. 把每个全局变量放回没有绑定的状态；
  2. 转换程序的带后缀的数字面量和字符串字面量：每个调它的 `(literal ...)` 项的函数一次，存进线程局部的格子，读时克隆；一个失败就以它的错误结束；
     函数收 `&str`，它的结果同别的调用的一样换过来（第 10.6 节）；
  3. 开最外层的作用域；
  4. 调用已装的库的 `on_start`（`rt::start(&GLOBALS)`，`Start::global` 给出 `GLOBALS` 的；进程没有 `install` 时不调用）；
  5. 从上到下执行程序；
  6. 给出程序的值照它的类型的 `show` 写出的文本（没有值时 `None`）。
- `Settings`：
  - `Settings::default()` 什么都不给。
  - `set_word(full, v)`（`v: T`，`T: rt::Word`）：`T` 是变量的 Rust 类型（`num` 是 `i64`，`u32` 是 `u32`）。
  - `set_float(full, v)`（`v: T`，`T: rt::Float`）：同样（`f64` 是 `f64`，`f32` 是 `f32`）。
  - `set_str(full, v)`（`v: &str`）。
  - 它们给全名 `full` 的变量一个值，程序没有这个名字、载体的变量，或 `v` 不是变量的 Rust 类型时给出 `false`；不做任何转换。
  - 给了值的变量的定义执行时绑定这个值，右边不求值（《[程序](program_cn.md#run-api)》 第 3 节）。
- `GLOBALS`、`global(full)`：宿主读得到的全局变量（类型里没有函数值的），按全名（`Full`），作 `Global`（第 8 节）。进程没有装这个库时 `on_start` 不运行，宿主在运行前从这里取它要的变量。

**运行它**

- 输出口是 `options.output`（同 `Options`，第 6 节）。
- 它用 `Cx::new()` 做这次运行的上下文；不读 `options.max_depth`。
- 没有装库的进程也这样跑编译好的程序；它的宿主先自己找到要用的变量，做 `on_start` 会做的事（第 8 节）。

</details>

### 10.3 类型

| Tenon | Rust |
|---|---|
| 外部类型 | 它的 `foreign` 项声明的 Rust 路径（`@rust`），类型参数换成实参的 Rust 类型；宿主的同样（`crate::` 是登记它的 crate） |
| 载体是 `obj`、没有 `@clone` 的外部类型 | `Rc<PATH>`（`ir::in_rc`） |
| 不带后缀的整数字面量 | `3i64`、`(-3i64)`；存成 `u64` 的类型是 `3u64`；别的 `word` 类型经 `rt::Word::from_word` |
| 不带后缀的浮点字面量 | 它的值的最短的 Rust 字面量（`1.5f64`、`1e20f64`）；别的 `float` 类型经 `rt::Float::from_float` |
| 带后缀的字面量（`200u8`、`1.5_f32`）、字符串字面量 | 由转换函数在程序开始时算出，存在线程局部的格子里 |
| `X?` | `Option<X>` |
| `(result X Y)` | `Result<X, Y>` |
| 元组 | Rust 的元组；多于 12 个位置时是按 12 个一组（最后一组 1 到 12 个）建的 `rt::Long<H, T>`：`H` 放前一半的组（向上取整），`T` 放其余的，各自只有一组时是这组的 Rust 元组，否则又是 `rt::Long`（13 个位置：`rt::Long<(A, .., L), (M,)>`；25 个：`rt::Long<rt::Long<(..), (..)>, (Y,)>`） |
| 别的和类型 | 每个类型一个生成的 `enum`：变体按标签名的顺序，带的值放在 `rt::Carried` 里（一个 `Rc`，栈快用完时在新的栈段上丢弃），`#[derive(Clone)]`，生成的 `rt::Out` 和 `rt::Part`（值本身，从它和它的引用做成，所以泛型的 Rust 库函数可以收、给它），程序按结构比较这个类型（单独或在别的类型里）时还有生成的 `rt::Same`；同一个类型的各种写法（递归的和类型展开或不展开、互相递归的几个）是同一个 `enum` |
| 函数类型 | `rt::FnVal<A, B>`（`Rc<dyn Fn(&Cx, A) -> Result<B, Error>>`，加上名字和号；几个参数时 `A` 是它们的元组的类型） |

- 所以 `rt::Long` 嵌套的深度是组数的对数，不管多长，rustc 检查它的类型都在默认的 `recursion_limit` 之内（每层 12 个位置的链在约 1500 个位置时会到上限）。
- std 的外部类型：`num` 是 `i64`，别的数类型是同名的 Rust 类型，`text` 是 `std::sync::Arc<str>`，`[X]` 是 `tenon_std::List<X>`，`(dict K V)` 是 `tenon_std::Dict<K, V>`。

<details>
<summary>细节</summary>

**方法**

- 方法调用的字典已知、实现是不收字典的 `extern` 时，生成的代码按那个 `extern` 的路径调用它，同别的内置函数（第 10.6 节；`num` 的 `+` 是 `tenon_std::num::add(..)`）。
- 别的 `show`、`==`、`<` 和 `<=` 由生成的代码按类型写成字典函数，每个方法一个（`eq_K`、`lt_K`、`le_K`、`show_K`），存成同一个 Rust 类型的几个类型各有各的：
  - `num`、`text` 和别的外部类型调用实现的 `extern` 方法（`tenon_std::io::show_num` 这样）；
  - 列表、`X?` 调用它们的 `extern`（`tenon_std::num::eq_list` 这样，内层的字典是生成的字典类型，第 10.6 节）；
  - 元组按位置（`a.2`；`rt::Long` 的是经过它的树的路径，25 个位置中第 24 个是 `a.1.0`，第 15 个是 `a.0.1.3`）；
  - `@derive` 的和类型照《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节；
  - `def` 写的方法调用它的实例。
- 实现是结构化的 `==`（IR 的 `Same`）是 `rt::Same`（`f64`、`f32` 的按 IEEE 754 的 `==`）。它比较到元组的各个位置、和类型带的值、外部类型的 `eq` 的 `where` 提到的类型参数，它们的 `==` 也都是结构化的。其中有载体是 `word`、`float`、`str` 而由库自己的 Rust 类型装的（看它的项声明的路径，不是 Rust 的数类型和 `std::sync::Arc<str>` 的），就改用字典函数 `eq_K` 比较，它运行那个类型的 `extern`。

</details>

### 10.4 函数、函数值和号

**函数**

- 每个不带 `@inline` 的 `def` 按用到的类型各编一个 Rust 函数（类型变量和 `where` 的字典在单态化里换掉），给出 `Result<_, Error>`。
  - 一个 `def` 的调用经过 trait 的实现又回到它自己，而且每次类型都更大时，这样的函数没有尽头，是错误：`program.next is called with ever larger types (num, then (pair num num), then (pair (pair num num) num), ...): ...`。只有类型从一次调用到下一次在变大才算：超过 24 次，或者这个函数的实例多于 256 个时超过 4 次。程序自己写出的类型多深、用到的类型有多少个，都不算。
- 值参数，以及调用喂给函数体的值（它的输入，即它开始时的最后一个参数），按所有权那一遍的标记借用（`&T`）或拿走（`T`）；载体是 `word` 的类型它标成拿走，因为它们是复制的。
- 下面这些也由所有权那一遍标出，代码只照着做：每条语句移走的局部变量（在这里最后一次读、且只读一次）、结果被移出的块、有分支拿走它绑定的值时 case 移走它的值、只读它绑定的值的分支（绑定成指向 case 的值内部的引用）、原地借用的副本和全局读（见下）。只有在某一部分还可能被读时整个值不会被赋值或移走，这一部分才绑定成引用。没有谁拿走、不在闭包里读、源变量也没有别处移走的副本 `let x = y`，在哪里读都读 `y`。拆开元组只在某个不按 word 复制的位置被拿走时才拿走元组；没有谁拿走的位置绑定成指向元组内部的引用，元组没有移走时其余位置逐个复制。
- IR 的 `case`（`Rhs::Case`）只测一个标签。模式要测不止一个标签的 `case` 降低成几个，一个写在另一个的分支里：每个测的是那里还可能的第一个分支所要的第一个部分，测过的不再测。剩下的分支相同、还要做的测试也相同的地方，是同一个测试，不管有几条路通到那里。只有一条路通到的分支或测试就写在那里。几条路都通到的，多写的几份不超过 32 项时每处各写一份；否则只写一份，放在这些路都经过的最后一个测试之后：这个测试和它后面的测试给出为它们造的一个和类型的值，它的标签 `#0`、`#1`……就是接下来去的地方，带着从那里起要读、而之前还不知道的那些部分，再由对它的一个 `case` 接着做。所以代码的大小随不同测试的个数增长，不随路的条数增长。`case` 的值是写出来的元组时（`(case ... (a, b))`、`(a, b) |> (case ...)`），测试直接从它的各个位置开始，只有读整个元组的分支才造出这个元组。
- 读字段 `.FIELD`（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）是 IR 的一个操作 `Rhs::Field`：字段在每个标签所带的值里的位置，只读这一个位置。
- 换字段（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）是 IR 的一个操作 `Rhs::Change`：一个值，和要放到它的标签所带的值的某些位置上的值，位置按每个标签写出。它拿走这个值，所以换自己参数的字段的函数拿走那个参数。这条语句移走这个值而且没有别处持有它时，改的就是它本身（`rt::Carried::changed`；进程里的值是对它的 `Rc` 做同样的事），否则改一个副本。各个值读到的旧值的字段在它们之前由 `Rhs::Field` 各读一次，只读那些位置；没有谁拿走的，所有权那一遍绑定成引用；这次换字段会重新填上、中间又没有谁读这个值、之后也没有谁读外面的 `case` 或拆开的元组从它借出的部分的，标成 `takes`：可以移出来，所以给字段里的列表加元素是原地做的。
- `case` 拆开的一个和类型的值，别处都不读、每次 case 运行时只绑定一次的，在某个分支造一个带值的标签的值（`@rust Option` 和 `@rust Result` 别名以外的和类型）时，把自己的内存给这个值，同一个块里造的值中先给同一类型、同一标签的：降低时让这个分支用 `Rhs::Field` 读它用到的位置（标签的定义写出的元组的位置；类型变量代表的元组算一个值），用 `Rhs::Change` 造这个值。同一类型、同一标签时，换掉放进去的、不在原处的那些位置，所以没有别处持有它时改的是它本身，否则改一个副本，原样放回原处的位置不动。别的标签或类型时，这次换字段写出拆开的标签（`Change::from`），放进所造标签的每个位置，拆开的值的任何位置都可以在它之前移出来；没有别处持有这个值时，新值造在它的内存里：进程里在两个标签都带一个值、或者都带定义里写的元组时这样（`Value::Sum` 或 `Value::Tag`），编译的代码里在两个标签所带的值的 Rust 大小和对齐都相同时这样（`rt::Carried::put_as`），否则新造。值在这个分支里造，或者在它最后的、只运行其中一个的那些块里造（case 的各个分支、作用域、调用的分支）。这个分支在那些块外面读的位置在那里用 `Rhs::Field` 读；不按 word 复制的位置，块里读到它时自己再读一次，所在语句自己读的除外（比如拆开它的 case），这样块里可以把它移出来。不造这个值的分支自己拆开它，别的标签的分支也一样，这样 case 只读标签；什么都不读的分支不管它。只在部分标签里有位置的 `Rhs::Field` 或 `Rhs::Change` 只出现在对同一个值的 case 的、其中某个标签的分支里，带 `from` 的 `Rhs::Change` 只出现在那个标签的分支里，并且把它语句的类型的一个标签的每个位置各给一次（`ir::lint`）。
- 分支是交给 `@tail` 参数、别处都不读的一步（IR 把它的闭包标成 `branch`）：它最多运行一次，在内置调用返回的地方、在写它的那个帧里运行。所有权那一遍把它的主体当作那次调用处 case 的一个分支，所以 `(if (n < 1) xs (loop (n - 1) (list.map (id + n) xs)) 0)` 把 `xs` 移进 `list.map`；生成的代码把它原地写成 `match` 的一个分支。
- 函数参数是泛型参数 `&F`（`F: rt::Func<A, B> + ?Sized`）。rustc 按传入的闭包类型各做一份、内联它，同有类型的宿主函数的函数参数。
- 写出的每个 Rust 函数（`def` 的、顶层的、冻结闭包的，或一段）最多有 32 层块和 64 条语句，写在它里面的块和闭包的语句都算（`tenon_rust::Budget`）。超出的代码放进自己的函数 `#[inline(never)] fn c{n}`，即段。一个块快要超过深度时，块的其余部分，即它的语句和它的值，成为一段，这个块以调用它结束。快要超过宽度时，它其余的语句成为一个接一个运行的段，每段是块里的一条语句，调用这一段并给它交回的东西赋值；段多到宽度放不下时，它们成为段的段，每段最多放宽度那么多段，所以长函数写出的文本随长度乘长度的对数增长。所以不管程序的函数多深多长，rustc 的栈和每个函数用的时间都有界。函数都在预算之内的程序，写出来和没有预算时一样。

**闭包和函数值**

- 每个闭包取它的类型的全部参数，函数值的每次调用给全部参数；实例不会改变参数的个数（《[函数定义](functions_cn.md#function-values)》第 8 节）。几个参数的函数用在取一个参数的函数的地方，或调用少写了参数时，读好的程序里写出一个调用它的闭包；代替一个函数值的闭包，号（`Fun::id`）和那个函数值相同。
- 写在函数参数位置的一步（分支除外）是借用这次运行的局部变量的 Rust 闭包；它会赋值的、或者在它还会被调用时于它之外赋值的局部变量，在 Rust 类型是 `Copy` 时（数、`f64`、它们的元组和 `X?`）放在 `Cell` 里，否则放在 `rt::Shared` 里（一个 `RefCell<Option<T>>`，只在一次读把值取走之后为空，第 10.5 节；IR 把它们标成 `shared`）。`rt::Shared` 局部变量的副本只被下一个内置函数或 `def` 调用读一次、到那个调用为止（包括它运行的闭包）都不会给它赋值时，在格子里借用（`&*lN.borrow()`）；它在函数自己的语句里的最后一次读、之后再没有读或赋值它时，把它拿出来（`into_inner`），循环的函数除外。两者都由所有权那一遍标出（`in place`、`moves`）。其他局部变量，包括在分支里赋值的，是普通变量。
- 只有一个参数、函数体只读这个参数的闭包，所有权那一遍标成借用它（`&A`），它原地应用的、借用自己参数的闭包也算只读；这样的一步作为内置函数的 `Cond` 传成 `rt::CondFn`，按引用拿到元素，对借用参数的闭包的应用也传引用。
- 函数值（`rt::FnVal`）在造出时复制它读的变量，每次调用都从这些副本开始（《[函数定义](functions_cn.md#function-values)》 第 8 节）；在这里最后一次读的变量按所有权那一遍的标记移进去，不复制。函数值的副本只被同一个块里后面的一次应用读一次时标成原地的，那次应用直接调用函数值本身。它的代码在写出的地方做成 `Rc<dyn Fn(&Cx, A) -> Result<B, Error>>`：`rt::FnVal::new(NAME, ID, Rc::new(..))`。
- 宿主函数收到的函数参数是生成的闭包 `&rt::StepFn(..)`，宿主函数在它的类型上单态化；`@tail` 的参数是 `rt::tail_param::<A>(k)`。

<a id="erased"></a>
**抹掉类型的闭包**

- rustc 收集实例时，对每个泛型函数数它在所走的调用链上有几个实例，到它的 `recursion_limit`（128）就停。按自己的 Rust 类型交给泛型代码的每个 step（经 `rt::Frozen` 交给 `def` 的函数参数；经 `rt::StepFn` 或 `rt::CondFn` 交给宿主函数）是这样一条链上的一层：它经过的每个泛型函数在链上多一个实例。
- 代码的高度取这几项里最大的：写在里面的每个 step（branch 除外），它的体的高度加一；每个 `def` 调用，那个 `def` 的高度加上交给它的 step 里最大的高度；里面每个块的高度。互相调用的函数（调用图的一个分量，转换和调用传的字典的方法都算调用）的高度是它们高度之和。
- 体的高度到 `Budget::levels`（32）或更多、或者它读的所在 `def` 的函数参数有这么多层的 step 被抹掉。参数的层数取交给它的 step 里最多的：一个 step 比它的体的高度和它读的参数的层数中较大的那个多一；被抹掉的、或在同一个环上的函数之间传成 `dyn` 的（见细节）只算一，因为 `dyn` 截断了 rustc 走的链。被抹掉的 step 的 Rust 闭包放在 `rt::Frozen`、`rt::StepFn` 或 `rt::CondFn` 里的 `&dyn Fn` 后面，这个包装于是每种函数类型只有一个实例。包一层函数参数再交给下一个 `def` 的闭包因此每 32 个 `def` 抹掉一个。
- 所以没有一条链多于 32 层，装生成代码的 crate 在 rustc 默认的 `recursion_limit` 之内编得过。函数值和应用不算层：函数值在写出的地方做成 `dyn`，应用调用它的函数时中间没有泛型函数（第 10.5 节）。

<details>
<summary>细节</summary>

**函数**

- 把参数原样传下去的调用用同一个类型。
- 会经调用回到自己的函数（调用图里同一个环上、都收函数参数）之间，类型由调用者的类型参数做成的实参（新写的闭包、自尾调用给了新实参的参数）传成 `&dyn rt::Func<A, B>`。所以 rustc 做的实例有限。
- 抹掉的冻结 step 是 `rt::Frozen(NAME, ID, &lNc as &dyn Fn(&Cx, A) -> Result<B, Error>, &lNm as &dyn Fn() -> rt::FnVal<A, B>)`，两个闭包绑在 `lN` 旁边自己的局部变量上。`dyn` 在包装的下面：`&rt::Frozen<C, G> as &dyn rt::Func` 不行，因为 rustc 经这个 `dyn` 走到包装的泛型 `call`，又是每个闭包一个实例。
- 高度数的是从这段代码开始的任何链上的层，抹掉的 step 也算，所以没抹掉的 step 下面都少于 `levels` 层。测试把 `levels` 设成 0，抹掉每个 step（`TENON_RUST_BUDGET=DEPTH,WIDTH,0`）。
- 自尾调用给函数参数新实参时，参数在循环里是 `rt::FnArg<'_, F, A, B>`（调用者的 `&F`，或新造的 `rt::FnVal`）。
- 函数体要用上下文时才有第一个参数 `cx: &Cx`。

**段**

- 一段取它的文本里写到的外面代码的东西：上下文（这时它以 `def` 的函数的栈检查开始，第 10.5 节）、顶层里的 `settings`、块在切开之前打开的作用域的守卫，以及每个局部变量：
  - 按值：`Copy` 类型的，以及这一段会移走、外面又没有闭包或引用借用它的普通变量；
  - 这一段会绑定的普通变量也按值，这一段在读它之前就绑定它时改为在段里声明；段后面的代码读它时，这一段把它和自己的值一起作为元组交回，块再给它赋值；
  - 其他普通变量按 `&T`，格子按 `&Cell<T>` 或 `&rt::Shared<T>`（从不从里面拿出来），函数值按 `&rt::FnVal<A, B>`，函数参数、按引用运行的闭包或冻结的闭包按 `&dyn rt::Func<A, B>` 或 `&dyn Fn(&Cx, A) -> Result<B, Error>`（每个闭包类型一个类型参数会让 rustc 收集实例变慢）；
  - 在原地借用全局变量的语句的闭包（`with_gN`）里，这一段移走的、语句外面的变量按引用读。
- 调用自己在尾部的函数里，含有这种调用的段先交出它打开的作用域，再给出新实参的 `rt::Next::Again`（函数参数给它的新函数值的 `Some`，保留原来的给 `None`）；外面的每一段交出自己的作用域后接着给出去，函数把实参放好、交出自己的作用域、继续它的循环；否则这样一段给出它所给的东西的 `rt::Next::Done`。
- 一段调用、却看不到的冻结闭包的函数 `b{l}`（自尾调用把这个闭包作为实参给出，第 10.5 节）在这一段里再写一次。
- 段不读外面代码拿出了字段（`takes`，见上）、还没有换字段填回的值；切开的地方移过这些位置。按 `&T` 取一个值、又从它拿出字段的段，从它的副本里拿。
- 一个接一个运行的段把它绑定的、后面代码会读的每个变量（如上的外面代码的变量，或新的变量，块再声明它）作为元组交回，也交回它打开而没有关闭的作用域的守卫；它在之前打开、由它关闭的作用域的守卫，它按值拿进来。它只在后面的代码不读它绑定而交不回的东西的地方结束：指向一个值里面的引用、按引用运行的闭包或冻结的闭包、原地写的闭包、原地读的副本或全局变量，或拿出了字段的值。两种段都不从原地写的闭包或原地读的副本和读它的语句之间开始。
- 在没有传进捆的地方切出的一段，在它里面的段取外面代码的变量时，成为一个捆的根：`struct E{n}` 放这些段按引用或作为副本读的（`Copy` 值、引用、格子、`&dyn` 函数）、它们都不绑定的那些变量。根造出它并传 `env: &E{n}`；里面的段读一个字段、或含有这样的段时，接着取 `env`，并在开头对它读的每个字段写 `let lK = env.lK;`。所以在层层嵌套的段深处读的变量，只在读它的每一段里写一次，不在途经的每一段里写。原地写成 Rust 闭包的闭包读外面那一段的捆；冻结闭包的函数或函数值的主体开始时没有捆。里面没有取捆的段时，根把这些变量作为参数取。

**号**（`Step::id`）

- 照第 4 节 `Fun::id` 的规则（IR 的 `IdRule`）。
- 哪些有号、哪些相等，两条路相同，号本身不同：编译后的号是 IR 的键，进程里的是进程里的编号。所以按号缓存的东西不在两条路之间共用。
- 部分应用没有号。

</details>

### 10.5 层数、自尾调用、全局变量、错误

**层数**

- 调用不计层数，没有层数的上限，也没有这个错误（《[检查与警告](errors_cn.md#runtime)》 第 2 节）：`def` 的调用和经函数的转换是 `fN(..)?`；函数值的应用是 `{ if rt::run_low() { let mut a = Some(ARG); rt::again_dyn(&mut || f.call(cx, a.take().unwrap())) } else { f.call(cx, ARG) } }`；在造出的地方应用的函数值，它的体写在原处，用外面代码的栈，`def` 和段的检查限制它。
- 函数体可能再调用到它自己的 `def`（调用自尾调用以外的 `def`、函数值、没有约束的 `extern` 以外的方法、转换，或交给内置函数函数或字典），它的函数开头是 `if rt::run_low() { return rt::again(|| fN(..)); }`，应用则在栈快用完时在调用前换栈。不做这些调用的函数不在任何递归里。所以从一个 `def` 的调用到下一个的路上没有泛型函数，rustc 对同一个函数嵌套实例的上限不限制调用链。
- 剩余栈不够时换栈段和进程里的相同（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）：多深的递归都能运行，没有尽头的递归一直占内存，直到系统停下进程。

**全局变量**

- 每个变量一个线程局部的格子。

<details>
<summary>细节</summary>

**层数**

- `rt::FnVal::new`、`rt::Frozen` 的名字（`Step::name`）是闭包写在源文本里的那一段。
  - 每个用到的源文本（程序、导入的文件、登记的源）在模块里写一次，`static S{k}: &str`，名字是它的切片 `&S{k}[a..b]`。所以输出的长度随嵌套的深度线性增长。
  - 两条路给出同样的名字。

**自尾调用**

- 函数体是 `'top: loop`，自尾调用把新的实参放好后 `continue 'top`，不算层。
- 每个自尾调用都原样传回的值参数（或输入），即传它本身，或传它的一个只在那里读的副本而函数体从不重新绑定这个参数，保持借用（`&T`），不重新放；有自尾调用给它别的值的参数是拿走的，因为循环要重新绑定它。
- 这一轮的作用域把保存的全局变量的旧值交给外面的作用域，每个变量只留最老的（同进程里，《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。

**全局变量**

- 类型的载体是 `word` 的是 `rt::WordCell`：
  - 程序读写的数；变量的 Rust 类型不是 `u64` 时经 `rt::Word` 存取，存的是 `x as u64`，同进程里的 `Value::Word`；
  - 只有 `Global::word` 读的“有没有值”标记，没有值时 `Global::word` 给出 `None`。
- 别的在 `T` 是 `Copy` 时是 `Cell<Option<T>>`，否则是 `RefCell<Option<T>>`；`None` 是还没有值，读到它是内部错误。程序开始时转换的字面量也这样存放。
- 赋值把被盖住的值记在最里层的作用域（`rt::scope`）里，作用域结束时放回；动态作用域照《[变量与作用域](variables_cn.md)》。
- 只在里面可能绑定全局变量的地方开作用域：里面没有对全局变量赋值、不调用可能绑定的 `def`、（只要有函数绑定全局变量）也不运行它叫不出名字的代码时（函数值、函数实参、trait 方法，`@pure` 的方法和没有约束的实现的 `extern` 方法除外；同一个函数里写的闭包传给调用时算作它的一部分来读），所有权那一遍去掉调用的作用域（函数体的，或自尾调用循环各轮的）和序列的作用域；去掉的序列作用域的语句在外面的块里运行。没有记下值的作用域结束或交给自尾调用时不碰记下的值。
- 读第二种变量时复制一份，所有权那一遍把这次读标成原地的除外：同一个块里读它一次的那条语句只借用它，而且从读全局变量到那里都不会绑定全局变量。那条语句是内置函数、借用这个参数又不会绑定全局变量的 `def`，或者 case；会不会绑定照上面作用域的规则。只要程序里有代码绑定全局变量，内置函数的函数实参必须是本函数里不会绑定全局变量的闭包，它的约束的 trait 只能有 `@pure` 的方法，case 也不原地借用；含有尾自调用的语句从不借用全局变量。那里在包住这条语句的闭包里就地借用（`with_gN`），除非这条语句写在闭包里的代码（它的块，以及它应用的、原地写出的闭包）绑定了语句外面的代码也绑定的局部变量：闭包不能给外面可能已经移走或还没赋值的变量赋值，这时全局变量按副本读。副本 `let x = y` 被同一个块里这样一条语句或一次拆开读一次、那条语句本身不读 `y`、中间也没有绑定或移走 `y` 时也这样标，那条语句读 `y`。
- 读第二种变量、同一个块里后面有语句再给它赋值、中间没有语句可能读全局变量时，降低时把这次读标成取走（`Stmt::take`），进程内运行也一样。一条语句可能读全局变量，指它读全局变量、调用可能读的 `def`（它的函数体或它调用的函数读，按降低时的定义）、应用函数值、传入的函数不是本函数里不会读的闭包、做尾自调用，或者调用方法不全是 `@pure` 的 trait 的方法。最内层作用域已经保存了变量外层的值时，这次读把值从变量里取走（`take_gN`；进程内变量在赋值前存着 `Value::Nothing`），否则复制，因为作用域里第一次赋值要保存它遮住的值；这时在它之前读这个变量的地方不越过它就地借用。宿主拿到过这个变量的 `Global` 时（第 8 节）也复制；进程内，在一个会话的程序里，有可能读全局变量的定义顶替了之前做好的代码调用的定义之后，也复制。读和赋值之间出错时，作用域结束，放回外层的值，或者运行结束；会话把变量放回这一项之前的样子。
- 读局部变量 `y` 的 `let x = y`，`y` 是引用运行的闭包（写在函数参数位置的一步，分支也算）读或赋值的、不是数也不是函数的变量，在同一个块里后面有语句再给 `y` 赋值、中间没有语句可能碰到它时，降低时同样把这次读标成取走，进程内运行也一样。一条语句可能碰到 `y`，指它读 `y`（也在它的块里，包括它做的函数值复制 `y`）、做尾调用，或者读一个可能碰到的函数：本函数里引用运行的闭包，它的函数体或它运行的闭包读或赋值 `y`（应用、传入或做成函数值），或者一个既不是本函数的闭包也不是它的参数的函数。`def`、trait 方法和字典只能经由这样的函数碰到 `y`，函数值存的是副本，不是 `y`。这次读把值从变量里取走（进程内从它的位置，编译后对它的 `rt::Shared` 做 `take()`）；编译后放在 `Cell` 里或者是普通局部变量的，照旧读。这时在它之前读 `y` 的地方不越过它就地借用。读和赋值之间出错时运行结束：宿主函数把函数参数的错误传出去，不再运行它（第 6 节 `Error`），由这个闭包做成的、可能之后再运行的函数值存的是它做成时读到的值的副本。

**错误**

- `assert` 和宿主函数自己的失败（`Error`，或库自己的错误类型，第 10.6 节）是 `Error`，`?` 一路传出，由 `run_with` 给出。
- 只有源里写的、声明为 `@at` 的内置函数（《[标准库（std）](std_cn.md#declarations)》 第 1 节）的调用有位置，就是调用在源里的位置，和在进程里一样：`rt::at(CALL, "PATH", LINE, COL)?`。`rt::at` 原样传过成功的结果，在冷的路径上给还没有位置的错误放上这个位置，所以成功的调用只花 `?` 本来就做的那次判断。别的调用都不带位置，它们的错误没有位置（《[检查与警告](errors_cn.md#runtime)》 第 2 节）。
- `print` 经 `Cx::output` 写到 `rt::run` 给的输出口。

</details>

<a id="host-calls"></a>
### 10.6 宿主函数的调用和 Rust 路径

每个内置函数（std 的和每个宿主的）都这样调用：`rt::wrap(rt::host(cx, PATH, (args,))).ok("M.NAME")?`，它声明为 `@at`、调用写在源里时套在 `rt::at(.., "PATH", LINE, COL)` 里（第 10.5 节）。

- `PATH` 是项声明的 Rust 路径。有声明就能生成调用，所以只有声明的库（`build.rs`）也生成得出。
- 在函数体里的调用处和字面量的转换里，进程里有它的 `Typed`、知道它不取 `&Cx` 时直接调用 `rt::wrap(PATH(args)).ok("M.NAME")?`，调用它的函数就不为它要 `cx`（std 的运算符的实现都是这样）。
- 生成的字典（`D0`、...）的方法要运行一个项的代码时，总是经 `rt::host` 调用它。

**上下文和结果**

- `rt::host` 按函数的 Rust 签名决定传不传 `&Cx`。函数给出的值可以借用这个上下文。
- 某个实参只有经过强制转换才成为参数的类型时（`@mut @rust Vec<T>` 的实参作为 `&mut [T]`，`p...` 的那一个函数，作为 `&dyn Step` 的函数），或者实参按函数收的类型造出时（`rt::fit`），调用写出实参的个数，`rt::host::<_, (_, _), _>(cx, PATH, (a, b))`：有了个数，rustc 在检查实参之前就知道函数的参数类型，第一个参数是 `&Cx` 时也一样。
- `rt::wrap(..).ok("M.NAME")` 收结果（`M.NAME` 只在构建的错误里指出这一项，《[用 Rust 库：tenonc](tenonc_cn.md#unfit)》 第 3.3 节；编译后的程序不留这段文字）：
  - `Result<T, tenon_lang::Error>` 原样；
  - 别的 `Result<T, E>`（`E: Display`，库自己的错误，如 `ParseIntError`）：错误成为运行时错误（下面）；
  - 别的结果是值。

**Rust 路径和生成的代码所在的 crate**

项声明的路径（`@rust PATH`、`(rust MODULE)` 的 `MODULE::NAME`，Rust 关键字写成 `r#NAME`，《[标准库](std_cn.md#rust-paths)》 第 1 节）原样写进生成的代码，所以它要在**编进生成的代码的那个 crate** 里指得到那个函数或类型。

- `crate::` 开头的路径指登记它的 crate：用这个库的程序只能编进那个 crate（由它自己的 `build.rs` 编）。
- 以 crate 名开头的路径（`aware_lib::Coin`）在看得见那个名字的地方都指得到：依赖它的 crate 里（项要是 `pub` 的），和登记它的 crate 自己里，那时它的根要写 `extern crate self as NAME;`。
- `install` 核对路径时（第 5 节），`typed!`、`rust_path!` 给的路径里 `crate::` 已换成 crate 的名字（`CARGO_CRATE_NAME`）。声明的 `crate::` 配任何 crate 名，别的要完全相同。

<details>
<summary>细节</summary>

**值参数**

- 进程里有函数的 `Typed` 时，每个实参换成它的形状写的 Rust 类型，同在进程里一样按载体换（`Arg`）：
  - 数和浮点数原样交，是它的类型的那一个 Rust 类型（第 7 节）；文本成为 `&str`、`String` 或 `Arc<str>`；option 和元组逐部分换；任何类型的值原样交，或交它的引用；
  - 库的带类型参数的类型（`[text]` 的 `List<String>`）经 `rt::Each<K, B>`，由库为它的类型和它的引用实现：`each(f)` 把第 `K` 个类型参数的每个部分造成一个 `B`；
  - `rt::Pass`（下面）造得出那个类型时，写成 `rt::Pass::pass(..)`。
- 只知道声明时，经 `rt::Pass::pass(&x, &mut Default::default())` 换成函数要的 Rust 类型。
- `Pass` 对编译后的每种类型实现函数可能收的形状：`T` 的引用、复制的 `T`；文本从 `Arc<str>`；列表、`X?` 和它们的；元组按位置；类型实现了 `Display`、`Debug` 时编译后的值的 `&dyn Display`、`&dyn Debug`（std：列表的 `&dyn Debug` 是它的 `Vec`）。全表见《[用 Rust 库：tenonc](tenonc_cn.md#params)》 第 3.1 节。
- 第二个实参是调用的语句里的临时值（`Pass::Store`，多半是 `()`），要借一份复制出来的值的（`&String`、`&[String]`、`&[&str]`、数的切片）放在那里。
- 类型变量的值原样交（拿走），元组里的位置也是（`t:(a, num)`）；参数写了类型而登记的宿主函数在那里收任何值（`Value`）时也是。
- 多于 12 个位置的元组，类型是类型变量或在函数的类型里时，作为 `rt::Long` 交（`Step<rt::Long<..>, B>`）。只有声明的库在参数或结果的声明里写出它时（也包括在别的元组里），Rust 函数收和给出位置一样多的 Rust 元组：每个位置各自转换。在列表、option、库的类型、`@mut` 参数里，或 `@closure` 函数收的和给的值里，用源单独声明的库是 `tenonc` 的错误，宿主自己的库（`Library::declared_host`）按 `rt::Long` 交（《[用 Rust 库：tenonc](tenonc_cn.md#params)》 第 3.1 节）。
- 只有声明的库里，result 的值，以及里面又有 option、result、元组或带类型实参的库的类型的 option 或这种库的类型的值（`[(text, num)]`、`[text]?`、`[[num]]`），经 `rt::Deep::deep(&x, &mut Default::default())` 交。`Deep` 经 `rt::Part` 整个造出值（rt 为数、文本、外来的值和它们的引用、option、result 和元组实现它）；库为自己的类型实现 `Part` 和 `Deep`（std：部分组成的 `Vec` 或 `List`，放在临时值里的部分的切片，或者列表的引用）。生成的代码只按形状认出这些值，不按类型的名字。
- 库自己的、载体是 `word`、`float` 或 `str` 的 Rust 类型没有实现 `Part`、`Deep`、`Owned` 和 `Out`，生成的代码也不能替它实现（Rust 的孤儿规则）。要换的值里有这种类型时，换法写在调用里，是一个形式（`rt::Form`）：这种类型写成 `rt::Carrying<T>`，那些 trait 会换的类型写成 `rt::AsIs<T>`，还有由形式组成的 `Option`、`Result`、元组和 `tenon_std::List`。`rt::FormDeep`、`rt::FormPart`、`rt::FormOwned`、`rt::FormOut` 就做那四个 trait 做的事。库为整个编译后的类型实现了 `Out` 时，结果走 `Out`（`rt::formed(..).held()`）。函数给出的值里有错误声明成文本的 `result` 时也这样换：`rt::Shown` 是这段文本的形式，`rt::FormOut` 从任何 `E: Display` 或路径造出它。带代码的库为自己的带类型参数的类型实现 `Form` 和这几个 trait（std 的 `List` 和 `Dict`）。
- 声明的类型是和类型，或者在别的类型里有类型变量、和类型或函数时，由函数自己的参数定下转换：对函数的类型参数，几种转换都造得出值，rustc 就一个也推不出。
  - 写成 `match (&x, &mut Default::default()) { (x, s) => 'fit: { let f = rt::fit::<_, X, FORM, HOW>(); if false { let p = f.taken(); unreachable!(); break 'fit p } (&&&&f).made(x, s) } }`。`break` 从不运行：它让 rustc 在找 `made` 之前先知道参数的类型 `P`。
  - 方法查找再取第一个给得出 `P` 的：`x` 本身，复制出来（`X`）；`rt::Whole<X>`，它的引用，和库为它实现的（std：列表的 `&[T]`、`&Vec<T>`、`Vec<T>`），切片不复制元素；`rt::MakesDeep<P>`，由形式实现，其中 `rt::ByValue<T>` 是类型变量、和类型、函数或数的那一部分，原样交；option 的 `Option<&T>` 和 result 的 `Result<&T, &E>`；最后是 `HOW`，别的值都用的转换（`Pass`、`Deep` 或一个形式）。
  - `@mut` 的实参由 `owned` 这样造（`rt::MakesOwned`），`@closure` 函数的结果由 `made`，里面有 `Rc` 里的值时由 `given`。
  - 带代码的库为自己每个带类型参数的类型的形式实现 `rt::Makes` 和 `rt::MakesOwned`，并为它能借成的类型实现 `rt::Whole`。
- 别的地方由 rustc 按实参推出函数的 Rust 类型，所以类型参数代表别的类型的泛型库函数要在路径上写出类型实参，方法照 Rust 的完整路径写（《[用 Rust 库：tenonc](tenonc_cn.md#sources)》 第 2 节）。
- 写了 `@rust TYPE` 的参数，实参照上面转换，再作为 `rt::arg_as::<TYPE>(..)` 交出；这是恒等函数，rustc 就把 `TYPE` 当作转换的目标和函数参数的类型（`impl Trait`、类型参数），不用推断；`@mut` 的参数声明 `let mut mut_argJ: TYPE;`。为语言写的宿主函数不收这种参数：代码不是由 `Library::glue` 登记的，`install` 就拒绝（第 5 节）。

**函数参数**

- 按声明的类型交：`@tail` 的是 `TailParam<A>`，`@closure` 的是 Rust 闭包，别的是 `&rt::StepFn(..)`。`Step<A, B>`、`Cond<A>`、`TailParam<A>` 的 `A` 和 `B` 是编译后的代码存这些值的类型（第 10.3 节）：不做转换。
- `@closure` 的实参是写在 Rust 函数调用里的闭包字面量，rustc 从函数的 `Fn` 约束读出它的参数类型：它经 `rt::Out` 把参数换成编译后的值，用这次运行的上下文运行函数值，结果经 `rt::Pass`（`Rc` 里的值经 `rt::Given`）交出。函数值失败时它调 `rt::fail`，把错误放进线程局部的格子并展开（`resume_unwind`）；调用写成 `rt::caught(|| rt::wrap(PATH(..)).ok("M.NAME"))?`，接住这次展开、给出那个错误，别的 panic 照常继续。这种调用直接调，不经 `rt::host`，所以 Rust 函数不收上下文。
- `&rt::StepFn(..)` 是 `Step<A, B>`，给出的 Rust 类型是 `rt::Word` 时也是 `Cond<A>`（不是 0 为真）。
- 宿主函数的参数类型定用哪个（`S: Step<A, B>` 或 `C: Cond<A>`），所以生成的代码不必知道，只有声明的库也一样。
- 每个实参一个自己的闭包类型，rustc 由它推出类型参数。
- `p...` 的实参各是一个闭包，没有共同的类型，所以交 `&[e1 as &dyn Step<A, B>, ...] as &[&dyn Step<A, B>]`（`S` 是 `&dyn Step<A, B>`）。
  - 没写实参时是这个类型的空切片。
  - 每个实参一次动态调用（`union`、`first`、`best` 每张列表调一次，不逐个元素）。
  - 只写一个实参时交 `std::slice::from_ref(e1)`，`S` 是它的闭包类型；只知道声明时交 `&[e1]`，rustc 把它变成函数收的 `&[&dyn Step<A, B>]` 或 `&[S]`。
- 给出 `Tail` 的，生成的代码再按 `rt::tail_parts` 调用选中的那个参数的实参（在尾位置时仍是尾调用）。

**字典**

- 签名的每个约束（每个实参各有类型的 `x:a...` 的除外）在 `cx` 之后交一个 `&D3`。
- `D3` 是生成的零大小的类型，每个用到的（trait，类型）一个，实现那个 trait 的 Rust trait（`trait` 项的 `@rust`，第 3 节）。
- 每个方法调用这个类型的字典函数，结果换成方法的结果类型：`eq`、`ord` 的真假换成它的 1 或 0，`show` 的文本经 `rt::Back::back`。
  - 没有角色的 trait，如 `number`，直接调用这个类型的实现的 `extern` 方法，结果经 `rt::Out::out` 换；那样的方法要不收字典。
- rustc 由 `&D3` 推出 `E`，单态化、内联：

```rust
pub struct D3;
impl tenon_std::num::Eq<i64> for D3 {
    #[inline]
    fn eq(&self, cx: &Cx, x0: &i64, x1: &i64) -> Result<i64, Error> {
        Ok((eq_2(cx, x0, x1)? as i64))
    }
}
let l7: tenon_std::List<i64> = rt::wrap(rt::host(cx, tenon_std::list::distinct, (&D3, l6))).ok("list.distinct")?;
```

- 嵌套的约束（`eq [a]` 要 `a: eq`）在字典函数里交内层的类型：`tenon_std::num::eq_list(cx, &D4, a, b)`。
- 生成器只要 `trait` 项的 `@rust` 路径、方法的 Rust 名字和签名的约定（`ir::rust_trait`），不按名字认 std 的函数。

**每个实参各有类型的 `x:a...`**（`print`）

- 每个实参一个 `&P1(&x) as &dyn tenon_lang::Apply<R>`。`P1` 是生成的类型（每个（trait，Rust 类型）一个），包着实参的引用，`apply(cx, k)` 调用 `D3` 的第 `k` 个方法。
- 没写实参时是收到的值。

**存在 `Rc` 里的外部值**

- 存在 `Rc` 里的外部类型（`obj`、没有 `@clone`）、它的 `@rust Option` 和 `@rust Result` 类型定义、类型参数里有它的外部类型（它的列表）的实参交 `rt::Given::given(x, &mut Default::default(), "M.NAME")?`（`ir::holds_rc`）。
  - 函数借的（`&T`、`Option<&T>`，列表的 `Vec<&T>`）把 `Rc` 放在调用的语句的临时值里借；`Rc<Box<T>>` 也可以借成 `&T`，所以声明成 `Box<dyn Trait>` 的库的类型交成 `&dyn Trait`。
  - 它的 result 走形式：`<Result<rt::InRc<T>, rt::Beside<F>> as rt::Gives<_>>::give(..)`，其中 `InRc<T>` 借出或取出，旁边的那个类型（形式是 `F`）从引用造出（`rt::Makes`）。
  - 取的（`T`、`Option<T>`，列表的 `Vec<T>`、`&[T]`，std 为 `List<Rc<T>>` 实现了 `rt::Given`）每个元素 `Rc::try_unwrap`，共享着时报错（规则见《[用 Rust 库：tenonc](tenonc_cn.md#library-types)》 第 4 节）。
- 所有权那一遍把签名未知（只有声明的库）的内置函数的这种参数当作拿走，所以变量最后一次用到时移进去，不共享。
- 元组里的这种位置交它的复制（`Rc::clone`），只能借。

**`@mut` 参数**

- 实参被拿走（所有权那一遍把只有声明的库的 `@mut` 参数当作拿走，不论类型），在实参本身里做成 Rust 值：第 `J` 个 `@mut` 参数（从 0 数）是 `{ mut_argJ = rt::Owned::owned(x, "M.NAME")?; &mut mut_argJ }`，所以 rustc 从函数的参数读出 `mut_argJ` 的类型，构建的错误也指得出是哪个参数。
- `rt::Owned` 把数做成 `Pass` 做的某种 Rust 数类型，文本做成 `Arc<str>`、`String` 或 `PathBuf`，存在 `Rc` 里的外部值经 `Rc::try_unwrap` 做成它的 `T`（共享着时是第 4 节的错误），直接存的照原样，以及它们的 option 和元组；std 把列表做成这种元素的 `Vec`。
- 调用是一个声明各个 `mut_argJ` 的块（`let mut mut_arg0; let mut mut_arg1;`）；调用之后 `rt::Out` 把每个做成编译后的值：声明的结果只有这些值时块给出它们（`let _: () = CALL;`；只有一个时就是那个值），否则给出函数的结果和它们的元组。

**结果**

- 有类型的宿主函数的结果像实参一样按形状换回：`rt::Back::back` 造得出编译后的类型时经它，否则逐部分换（库的带类型参数的类型经 `rt::Each`）；元组按位置。交给函数参数的值和它给出的值、`@tail` 参数收的值，在交出的闭包里转换。
- 只有声明的库的结果经 `rt::Out::out` 换，包在 `rt::back_of("M.NAME", ..)` 里，让构建的错误指出是哪一项（全表见《[用 Rust 库：tenonc](tenonc_cn.md#results)》 第 3.2 节）。`Out<A>` 由编译后的类型实现，从 Rust 值 `A` 造出，所以库可以为自己的类型从任何 Rust 类型（包括泛型的）实现它：rt 为数、文本、外来的值、option、result 和元组实现它，可以任意层嵌套，从值本身和它们的引用（`Rc` 里的值的引用除外）造出；std 为列表实现它，从 Rust 能迭代的值（`IntoIterator`）造出，各项由 `Out` 换。结果在调用语句里面换，所以它借自实参临时值的部分仍然活着。`Out` 不像 `Back` 那样对每个类型都有 impl，所以任意深的 option、result 和元组都接得上。
- 结果的类型带类型变量或不读时不换；`result` 带类型变量时，它的两个类型里不带的那个照样换。
- `rt::wrap(CALL).ok(NAME)` 把函数给出的 `Result<T, E>` 的 `Err` 作为运行的错误。声明的结果是 `result` 时，写的是 `rt::wrap_in::<N, _>(CALL)`，`N` 是类型里一个套在另一个的 `ok` 里的 `result` 有几层（一层是 `((),)`）：Rust 类型多一层 `Result` 时，才由最外层结束运行。为语言写的函数是 `rt::wrap_own(CALL)`，只有 `Result<T, tenon_lang::Error>` 结束运行。

**没有结果的内置函数**（`print`、`assert`）

- 它们没有声明的最后一个参数（运算符也没有，它的最后一个操作数是 IR 的 `last`）。
- 少写参数时 IR 的 `last` 是上一步的输出，填下一个参数（`x |> print` 的 `x`）。
- 写全时最后一个参数是写一次的，`last` 是它的实参（`(assert c m)` 的 `m`）；是 `x:a...` 的没有 `last`。
- 生成的代码把 `last` 和写出的实参一样交给它的参数。
- std 的函数是 crate `tenon_std` 的泛型函数（《[标准库](std_cn.md#rt)》 第 1.2 节）。

**Rust 路径和生成的代码所在的 crate**

- 玩具宿主写 `(rust crate::toy)`，编进每个把它的代码放在模块 `toy` 里的 crate（测试 `lang_files`、`host`、对比测试的 crate `toy_host`、`toy-build`）。
- 程序也编进别的 crate 的库写自己 crate 的名字；它自己的 crate 也编译程序时，它的 `lib.rs` 有 `extern crate self as NAME;`。
- std 写 `tenon_std::…`，任何依赖 `tenon-std` 的 crate 里都指得到。

**报错**

- `E`：运行时错误，函数给出 `tenon_lang::Error` 以外的 `Result<T, E>` 的 `Err(E)` 时，按 `Display` 写。在进程里（`rt::wrap(..).named`，第 10.1 节）是 `M.NAME: E`，`M.NAME` 是内置函数的全名。

</details>

### 10.7 只在进程里的

- 运行时才给出的程序和定义：`run`、`execute`、`Session`、`Compiled::function`、命令 `tenon`，Python 的模块（《[Python 绑定](python_cn.md)》）。
- 宿主自己决定什么时候跑编译好的程序（命令行可以默认跑编译好的，给了程序时在进程里运行它）。

<details>
<summary>细节</summary>

- `tenonc tenon` 登记的库（第 10.1 节）：存在 `Rc` 里的值（`rt::Held<T>`：`Obj` 里放编译后同一个 `Rc<T>`）由 `Conv::of_taken` 交出。
  - 调用给的值除了调用没有别人持有时，移出 `Rc`。这时 `Obj`、包着它的列表、`X?`、元组的 `Rc` 都只有一个持有者，最后一个参数是调用拥有的。
  - 否则复制 `Rc`。
  - 所以收 `T` 的函数和编译后一样只在最后一次用到时取得到。
- `Rhs::Field` 读出的字段，不是数，所读的值只绑定一次、不在 cell 里，读字段的地方不在改这个值的块里，并且不管把这个字段的每次读当不当成读这个值，进程移走这个值的地方都相同时，不存在任何地方：每次读它都从值里重新读这个字段，和编译后的代码读引用一样，所以把这个字段从值里移出来的分支看到它只在值里有一份。
- `unpack` 拆开的元组，进程在那里移走它时，把内存给在它之后、同一个块里位置数相同的第一个元组；块里没有时，给块末尾那些只跑其中一个的块（case 的分支、scope、在它之后造的调用分支）里的，取其中有块造这样的元组的最后一条语句；每个元组最多拿一个 `unpack` 的内存。被拆开的元组没有别处持有时，它的位置被移出，新元组就造在它的内存里，否则另行分配。定义写元组的 tag 所带的元组就是这个 tag 的内存，所以 `case` 拆开的带位置的 tag 也这样给出内存；用元组造带位置的 tag 时沿用元组的内存。编译后的元组不单独占内存，编译代码没有这条规则。

**对比测试**

- `tenon-rust/tests/differential.rs` 把 `tests/lang` 和 `tests/bench` 里检查通过的每段程序（std 和玩具宿主）编进一个 crate（`target/tenon-rust-diff`）运行。
- 它和进程里运行的比较写出的行、值和玩具宿主的缓存命中数。进程里的运行失败时，编译后的程序也要失败，消息相同；失败的调用是 `@at` 函数的时位置也相同，别的都没有位置（《[检查与警告](errors_cn.md#runtime)》 第 2 节）。进程里的运行因层数停下的程序不比较，因为编译后的代码不数调用；随机程序的测试（`scripts/random-tests`）也这样。
- `toy-build` 的测试 `tests/compiled.rs` 用同样的比较检查 `build.rs` 的写法。

</details>
