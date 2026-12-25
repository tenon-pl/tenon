# 用 Rust 库：tenonc

只写 Tenon 源码就能调用不认识 Tenon 的 Rust 库，胶水代码由 `tenonc` 生成。

另见：声明的写法见《[标准库](std_cn.md#declarations)》 第 1 节；生成的代码和宿主的 `build.rs` 见《[宿主怎样登记](host_cn.md#rust)》 第 10 节。

- 一个**库的源**（`.tn` 文件）声明库的包、类型和函数，程序 `import` 它。
- `tenonc build` 把程序编译成 Rust，生成一个 crate（`Cargo.toml`、`main.rs`）并构建它；生成的代码按声明的路径直接调用库的函数。
- `tenonc tenon` 构建一个装了这些库的 `tenon`，在进程里运行同样的程序。
- 库的代码一行不改：衔接的 Rust（依赖、参数和结果的转换、错误、登记）全由 `tenonc` 生成。

<a id="example"></a>
## 1. 例子

`regex` crate 的一个库的源，和用它的程序。

```text
# regex.tn：一个库的源，导入成模块 regex
(import std.num)
(import std.io)
(crate "regex" "1")
(rust regex)

# 编译好的正则表达式，不比较、不打印。
(foreign @rust regex::Regex regex obj)
# 编译 p；写错时是运行时错误。
(extern @rust regex::Regex::new (compile p:text) regex)
# r 在 s 里某处匹配时 1，否则 0。
(extern @rust regex::Regex::is_match (matches r:regex s:text) num)
# r 的组数，整个匹配也算一组。
(extern @rust regex::Regex::captures_len (groups r:regex) num)
```

```text
# prog.tn
(import regex)

r = (compile "a+b")
(print (matches r "xaab") (matches r "xb") (groups r))
(print (groups (compile "a(")))
```

- `tenonc build prog.tn` 写出 crate `prog`（依赖 `regex = "1"`、`tenon-lang` 和 `tenon-std`），构建它，把可执行文件的路径写到 stdout。
- 运行它写出 `1 0 1`，然后以 `regex parse error: ...`（`regex::Error` 的 `Display`，几行，没有位置：《[检查与警告](errors_cn.md#runtime)》 第 2 节）结束，退出码 1。
- `tenonc tenon regex.tn` 构建 `tenon`，`tenon prog.tn` 在进程里写出同样的东西，错误在失败的那个调用上，写出函数名：`prog.tn:6:16: regex.compile: regex parse error: ...`。

<details>
<summary>细节</summary>

**完整的例子**是测试 `tenon-rust/tests/`：

| 路径 | 是什么 |
|---|---|
| `plain-lib/` | 不依赖 Tenon 的包 |
| `plain/plain.tn` | 它的声明 |
| `plain/prog.tn` | 调用它的程序 |
| `plain/unfit.tn` | 接不上的声明（第 3.3 节） |
| `plain/forms.tn` | 第 3.1、3.2 节的每种 Rust 类型一个函数 |
| `build.rs` | 两个命令的测试 |
| `tenonc.rs` | 命令行的测试 |

</details>

<a id="sources"></a>
## 2. 库的源

库的源声明一个 Rust 包，以及 Tenon 要调用的它的类型和函数。

- 带 `(crate ...)` 或 `(rust ...)` 项的文件是库的源。程序和别的源照常按它的路径导入它：`(import regex)` 读程序目录里的 `regex.tn`，`(import lib.regex)` 读 `lib/regex.tn`（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- 登记后它是登记的源，只打开它导入的模块：它为写到的 std 的类型和函数（`num`、`text` 等）写 `(import std.num)`、`(import std.io)` 等；`[X]`、`X?` 和元组不用导入。
- `(crate "NAME" ["VERSION"] ATTRIBUTE ...)` 是库的 Rust 包，写进生成的 crate 的 `Cargo.toml`（《[标准库](std_cn.md#crates)》 第 1 节）。它来自 crates.io、一个目录（`@path`）或一个 git 仓库（`@git`，可带 `@branch`、`@tag` 或 `@rev`）。
- `(rust MODULE)` 给出 `extern` 和 `foreign` 默认的 Rust 路径 `MODULE::NAME`；`@rust PATH` 给一项另写路径（《[标准库](std_cn.md#rust-paths)》 第 1 节）。
- 方法和关联函数照 Rust 的完整路径写，`self` 是第一个参数。
- `(foreign @rust PATH NAME obj)` 声明库的类型（第 4 节）。库也可以直接用 std 的类型：`num`、别的整数类型、`f64`、`f32`、`text`、`[X]`、`X?`、元组，和 `(dict K V)`，它是 `tenon_std::Dict`（《[宿主怎样登记](host_cn.md)》 第 7 节）。

<details>
<summary>例子</summary>

`tenon-rust/tests/plain/plain.tn` 里的几行；注释是这一项调用的 `tenon-rust/tests/plain-lib` 的 Rust 函数。

```text
(import std.num)
(crate "plain-lib" @path "../plain-lib" @feature "halves" @no_default_features)
(rust plain_lib)

(extern (add a:num b:num) num)                                            # plain_lib::add(a: i64, b: i64) -> i64
(extern @rust plain_lib::nums::mid (mid a:u8 b:u8) u8)                    # plain_lib::nums::mid(a: u8, b: u8) -> u8
(foreign @rust plain_lib::Point point obj)                                # 结构体 plain_lib::Point
(extern @rust plain_lib::Point::norm (norm p:point) num)                  # Point::norm(&self) -> i64
(extern @rust plain_lib::Point::moved (moved p:point dx:num) point)       # Point::moved(self, dx: i64) -> Point
(extern @rust plain_lib::shapes::chars_of::<&str> (chars_of s:text) num)  # shapes::chars_of<S: AsRef<str>>(s: S) -> i64
(extern @rust plain_lib::impls::chars (chars @rust &str s:text) num)      # impls::chars(s: impl AsRef<str>) -> i64
```

</details>

<details>
<summary>细节</summary>

**文件**

- 只有库的源能写 `extern`、`foreign`、`(rust ...)`、`(crate ...)`（《[名字和模块](modules_cn.md#import)》 第 3 节）。
- 导入链上的库的源都算进来。
- 库的源里可以写 `def`，同普通的模块。

**`(crate ...)`**

- 它的 features：`@feature`、`@no_default_features`。

**运行的上下文**

- 为 Tenon 写的库可以收这次运行的上下文 `&tenon_lang::Cx`，作为声明里不写的第一个参数（《[宿主怎样登记](host_cn.md#host-calls)》 第 10.6 节）：具名函数和运算符都行，有什么参数或没有参数都行，只有带 `@closure` 参数的函数不行。`tenonc build`、`tenonc tenon`、`tenonc python` 从函数的 Rust 签名读出它收不收。

**Rust 路径**

- 方法和关联函数的写法：
  - `@rust regex::Regex::is_match`（`&self`）；
  - `plain_lib::Point::moved`（`self`，拿走）；
  - `plain_lib::Point::new`。
- 泛型函数在路径上写出类型实参：`@rust plain_lib::shapes::chars_of::<&str>`。`::<...>` 里不能有括号，除了 `dyn` 后面的一个以外不能有空白（`tenon_lang::rt::debug::<dyn plain_lib::dyns::Figure>`）。类型参数是某个参数的类型时，也可以改在那个参数上写 `@rust TYPE` 定下它（第 3.1 节）。路径照写的是 Rust 文本：只有外部类型的路径用 `$NAME` 标出它的参数，`extern` 的路径里写 `$` 报错（《[标准库（std）](std_cn.md#rust-paths)》 第 1 节）。

</details>

<a id="types"></a>
## 3. 类型和 Rust 的形状

`extern` 照 Tenon 的类型声明参数和结果，rustc 按库函数的 Rust 签名选出转换，或按参数的 `@rust TYPE` 给出的 Rust 类型。

- 生成的代码经 `rt::Pass`、`rt::Given` 交参数，经 `rt::Back` 收结果（《[宿主怎样登记](host_cn.md#host-calls)》 第 10.6 节）。
- 签名接不上时，构建生成的 crate 失败，`tenonc` 把 rustc 的错误对回 `extern` 项，每项每个原因写一行（第 [3.3](#unfit) 节）。

<a id="params"></a>
### 3.1 参数

| 声明的类型 | 库函数可以收的 Rust 类型 |
|---|---|
| `num` | `i64`、`&i64` |
| `u8 u16 u32 u64 i8 i16 i32`、`f64`、`f32` | 同名的 Rust 类型、它的引用 |
| `text` | `&str`、`String`、`&String`、`Box<str>`、`Cow<str>`、`&Path`、`PathBuf`、`&[u8]`、`Vec<u8>`、`Arc<str>`、`&Arc<str>` |
| `text?` | `Option<&str>`、`Option<String>`、`Option<&Path>`、`Option<PathBuf>`、`Option<Arc<str>>`、`Option<&Arc<str>>` |
| `[text]` | `Vec<&str>`、`Vec<String>`、`Vec<PathBuf>`、`&[&str]`、`&[String]`、`Vec<Arc<str>>`、`&[Arc<str>]` |
| 别的 `[X]`、`X?` | `Vec<X>`、`&[X]`、`&Vec<X>`；`Option<X>`、`Option<&X>`（`X` 是第 4 节以外的类型的 Rust 类型） |
| 库的类型 `T`（第 4 节） | `&T`、`T`；`[T]`：`Vec<T>`、`&[T]`，放在 `Rc` 里的 `T` 还有 `Vec<&T>`，别的 `T` 还有 `&Vec<T>`；`T?`：`Option<&T>`、`Option<T>`；声明成 `Box<dyn Trait>` 的 `T` 也可以是 `&dyn Trait` |
| `(result X Y)` | `Result<X', Y'>`、`&Result<X', Y'>`，`X'` 和 `Y'` 各照下面嵌套类型那一行；放在 `Rc` 里的库的类型也可以按值收，是 `T` |
| 数、`text`、带 `@clone` 的库的类型 | 也可以是 `&dyn Display`（std 的 `std::fmt::Display`），值的 Rust 类型实现它时 |
| 这些、`X?`、`(result X Y)` 和 `[X]` | 也可以是 `&dyn Debug`，值的 Rust 类型实现它时：文本写在引号里（`"a"`），`X?` 写成 `Some(..)`、`None`，`result` 写成 `Ok(..)`、`Err(..)`，`[X]` 写成 `[..]` |
| 元组 | 元组，每个位置照上表 |
| 里面是列表、option、result 或元组的列表、option 或 result（`[(text, num)]`、`[text]?`、`[[num]]`、`[(result num text)]`） | 同样形状的 `Vec`、`Option`、`Result` 或元组，最外层的列表也可以是这种元素的切片 `&[..]`；里面的数是它的类型的 Rust 类型（见上），文本是 `&str`、`String`、`Box<str>`、`Cow<str>`、`&Path`、`PathBuf`、`Arc<str>`，库的类型 `T` 是 `&T`，带 `@clone` 的（第 4 节）和载体是 `word`、`float` 或 `str` 的是 `T` 或 `&T` |
| 函数 `@closure f:A->B` | Rust 闭包：`impl Fn(A') -> B'`、`impl FnMut`、`impl FnOnce`，或类型参数 `F: Fn(..)`；各个 `A'` 照第 3.2 节收结果那样，`B'` 照本表交值那样 |
| 不带 `@closure` 的函数 `f:A->B` | 为 Tenon 写的库的 `&S`（`S: Step<A', B'>` 或 `S: Cond<A'>`），或 `&dyn Step<A', B'>`、`&dyn Cond<A'>`（《[宿主怎样登记](host_cn.md#host-calls)》 第 10.6 节）；`A'` 和 `B'` 是编译后的代码存这些值的类型 |
| 写成 `f:A->B...` 的函数参数 | `&[&dyn Step<A', B'>]`，或 `S: Step<A', B'>` 的 `&[S]`，函数个数不限，可以一个也没有 |
| `@mut x:T` | `&mut T'`，`T'` 是由值做成的 Rust 类型：数是它的类型的 Rust 类型（见上），文本是 `String`、`PathBuf` 或 `Arc<str>`，`[X]` 是 `Vec<X'>`，`X?` 是 `Option<X'>`，`(result X Y)` 是 `Result<X', Y'>`，元组按位置，库的类型 `T` 是 `T`（第 4 节） |
| `@rust TYPE x:T` | `TYPE`（本表里 `T` 的一种 Rust 类型），或 `TYPE` 满足的类型参数、`impl Trait`；`@mut @rust TYPE x:T`：`&mut TYPE` 或 `&mut impl Trait` |
| `@literal s`，字面量的文本（《[词法和语法](syntax_cn.md#literals)》 第 8 节） | `&str`；结果同别的函数的一样收（第 3.2 节） |
| 函数 `@tail p:A->B` | 为 Tenon 写的库的 `TailParam<A'>`，函数给出 `Tail<A'>`（《[宿主怎样登记](host_cn.md)》 第 3 节） |
| `X?` 和 `result` 以外的和类型（`light`，由 `(type light <red \| green: num>)` 定义） | 泛型 Rust 函数的类型参数 `A`，按值收（参数本身是和类型时也可以是 `&A`）；在别的类型里（`[light]`、`light?`、`[(light, num)]`）同下一行的 `a`；生成的代码把和类型存成自己的 `enum`，库写不出它的名字 |
| 类型变量 `a`：源里看不见同名类型的名字，怎么拼都算（《[词法和语法](syntax_cn.md#types)》 第 4 节） | 类型参数 `A`，按值收，就是编译后的代码存这个值的类型（列表是 std 的 `List<T>`，存在 `Rc` 里的库类型是 `Rc`）；在别的类型里（`[a]`、`a?`、`[(a, text)]`、`@mut` 参数、`@closure` 函数收和给的值），是本表的各种形状，`a` 的地方是 `A`：`&[A]`、`Vec<A>`、`Option<A>`、`Option<&A>`、`&[Vec<A>]`、`Vec<(A, String)>`、`&mut Vec<A>`；在 `result` 里是 `Result<A, E>`，或者各个类型变量都按引用收，是 `Result<&A, &E>`；旁边是放在 `Rc` 里的库的类型时只按值收，是 `Result<&T, A>` |

<details>
<summary>细节</summary>

- 每个数类型只是一个 Rust 类型，在参数、结果和它们的每个部分里都是：`num` 是 `i64`，别的数类型是自己名字的 Rust 类型。收或给出别的 Rust 类型的函数（`usize`、`isize`、`bool`，`num` 的 `u32`，`f64` 的 `f32`）接不上，`tenonc` 写出那个参数或结果（第 [3.3](#unfit) 节）；不做任何转换。这样的函数经一个写在声明的类型上的函数调用，由它按自己的意思转换：`fn at(i: i64, xs: &[u8]) -> Option<u8> { usize::try_from(i).ok().and_then(|i| xs.get(i)).copied() }`。
- 元组就是参数、或是别的元组的一个位置时，多长都行：Rust 函数收位置一样多的 Rust 元组。Rust 只为至多 12 个位置的元组实现它的 trait，所以在列表、option、库的类型、`@mut` 参数里，或 `@closure` 函数收的和给的值里，声明的元组至多 12 个位置；更多时 `tenonc` 指出是哪个参数或结果：

  ```text
  M.NAME: its parameter xs:[(num, ...)] holds a tuple of 13 positions inside a list, an option, a result or a library type, where a Rust library function has one of at most 12 (tenonc.md 3.1)
  ```

  类型变量和不带 `@closure` 的函数收任意长的，存成 `tenon_lang::rt::Long`（《[宿主怎样登记](host_cn.md)》 第 10.3 节）。
- `@closure` 写在参数前：`fn count_if(f: impl Fn(&str) -> i64, xs: &[String]) -> i64` 声明成 `(extern (count_if @closure f:text->num xs:[text]) num)`。几个参数的函数 `f:num->num->num` 是同样多参数的闭包：`FnMut(i64, i64) -> i64`。
- 闭包被调用的次数和顺序由 Rust 函数决定；调用之后不能留着它（`'static`）。
- 函数值失败时（`assert`、在进程里的层数上限、库的错误），闭包展开穿过 Rust 函数，调用以那个错误结束；Rust 函数自己的状态是展开留下的样子。
- 写成 `...` 的参数和 `@tail` 的参数不能是 `@closure`。
- `@rust TYPE` 写在值参数前，给出实参转换成的 Rust 类型，rustc 就不用推断：用于 `impl Trait` 参数和路径上没写类型实参的泛型参数。

  ```text
  (extern @rust plain_lib::impls::chars (chars @rust &str s:text) num)                     # fn chars(s: impl AsRef<str>) -> i64
  (extern @rust plain_lib::impls::sum_all (sum_all @rust &[i64] xs:[num]) num)             # fn sum_all(xs: impl AsRef<[i64]>) -> i64
  (extern @rust plain_lib::impls::framed (framed @rust &dyn std::fmt::Display x:num) text) # fn framed(x: impl Display) -> String
  (extern @rust plain_lib::shapes::chars_of (chars_in @rust &str s:text) num)              # fn chars_of<S: AsRef<str>>(s: S) -> i64
  (extern @rust plain_lib::impls::extend_to (extend_to @mut @rust Vec<i64> xs:[num] n:num) [num])  # fn extend_to(xs: &mut impl Extend<i64>, n: i64)
  ```
- `TYPE` 是带类型实参的 Rust 路径（`Vec<i64>`、`std::fmt::Display`）、`&TYPE`、`[TYPE]` 或 `dyn PATH`，除了 `dyn` 后面的一个以外不写空白；不写 `&mut`（写 `@mut`）。
- 它写在只由源码声明的库（不认识 Tenon 的库）的 `extern` 的值参数上，不写在函数参数、写成 `...` 的参数上，也不写在有 `@tail` 参数的函数里。为 Tenon 写的宿主函数收语言的值：项的代码是这种函数时，参数带 `@rust` 会被 `install` 拒绝；`tenonc tenon` 和 `tenonc python` 生成的代码作为胶水登记，可以带（《[宿主怎样登记](host_cn.md)》 第 2.2 节）。
- 和 `@mut` 一起时，`TYPE` 是 `&mut` 里面的类型：值做成 `TYPE`（上表的 `@mut` 一行），由函数去改。
- `@mut` 写在值参数前，几个都可以：Rust 函数改每个实参的一份复制，调用按参数的顺序给出调用之后的这些复制。声明的结果说 Rust 函数给出什么，声明只有一种读法（《[标准库](std_cn.md#declarations)》 第 1 节）：

  | 声明的结果 | Rust 函数给出 | 调用给出 |
  |---|---|---|
  | `(T1, ..., Tn)`，`@mut` 参数的类型；只有一个时是 `T` | `()`（或 `Result<(), E>`） | 调用之后的复制；只有一个时就是那个复制 |
  | `(R, T1, ..., Tn)` | `R` 可以给出的类型（第 3.2 节） | 它的结果和这些复制 |

  ```text
  (extern @rust plain_lib::muts::push (push x:num @mut xs:[num]) [num])        # fn push(x: i64, xs: &mut Vec<i64>)
  (extern @rust plain_lib::muts::bump (bump_n @mut n:num) (num, num))          # fn bump(n: &mut i64) -> i64
  (extern @rust plain_lib::muts::grow (grow @mut t:tally) (num, tally))        # fn grow(t: &mut Tally) -> i64
  (extern @rust plain_lib::muts::halve (halve @mut a:[num] @mut b:[num]) ([num], [num]))  # fn halve(a: &mut Vec<i64>, b: &mut Vec<i64>)
  (extern @rust plain_lib::muts::tick (tick @mut n:num @mut s:text) (num, num, text))     # fn tick(n: &mut i64, s: &mut String) -> i64
  ```
  `xs = (upto 2)`，`(plain.push 9 xs)` 给出 `[1, 2, 9]`，`xs` 仍是 `[1, 2]`。
- 实参被拿走：变量最后一次用到时移进去，之前的复制一份。存在 `Rc` 里的库的类型只在最后一次用到时取得到，否则调用是第 4 节的运行时错误；带 `@clone` 的按 `Clone` 复制。
- 同一个变量可以交给几个 `@mut` 参数：每个各得一份自己的复制（`(halve xs xs)`）。
- `@mut` 参数不写成 `...`，不是函数。参数同时写了 `@rust Vec<T>` 或 `@rust String` 时才收 `&mut [T]` 和 `&mut str`：副本是那个类型，Rust 把它借成切片或 `str`（`fn zero(xs: &mut [i64])` 声明成 `(extern @rust plain_lib::muts::zero (zero @mut @rust Vec<i64> xs:[num]) [num])`）。
- `&dyn Display`、`&dyn Debug` 借的是编译后的代码存的值：`num` 是 `i64`，文本是 `Arc<str>`，所以 `Debug` 照 Rust 对这些类型的写法写。
- 声明的类型里有类型变量的值，生成的代码按 Rust 函数那个参数的类型交，取下面第一个合适的：编译后的代码存的值本身；它的引用，或列表的 `&[A]`、`&Vec<A>`、`Vec<A>`；照函数收的形状由它造出的值，变量代表的那部分是编译后的代码存的；没有变量的同一类型会交成的。所以一次调用给 `A` 的无论是什么类型，文本、列表、和类型、函数也在内，rustc 都推得出它，路径上什么也不用写：

  ```text
  (extern (count xs:[a]) num)              # fn count<A>(xs: &[A]) -> i64                   [[red], []]：A 是 List<light>
  (extern (joined xs:[[a]]) [a])           # fn joined<A: Clone>(xs: &[Vec<A>]) -> List<A>  [["a"], ["b"]]：A 是 Arc<str>
  (extern (push x:a @mut xs:[a]) [a])      # fn push<A>(x: A, xs: &mut Vec<A>)
  ```
- 类型参数代表的声明类型里没有类型变量也没有和类型时（`fn count<A>(xs: &[A])` 声明成 `xs:[text]`），它可能有几种 Rust 类型，所以要写出来：声明里写类型变量，路径上写类型，或写 `@rust TYPE`。
- 不带 `@closure` 的函数收的和给出的都是编译后的代码存的值：文本是 `Arc<str>`，列表是 std 的 `List<X>`，不带 `@clone` 的库的类型是 `Rc<T>`，几个参数是元组。`(extern (best f:[num]->point xs:[num]) num)` 接得上 `S: Step<List<i64>, Rc<Point>>`，接不上 `Step<Vec<i64>, ..>` 和 `Step<.., Point>`。
- 存在 `Rc` 里的库的类型（第 4 节）不能交给 `&dyn Display`、`&dyn Debug`，也不能交给库的 trait 的 `&dyn Trait`，除非声明成 `Box<dyn Trait>`：rt 取出这种值（`T`）的实现已经覆盖了这些 Rust 类型，Rust 的一致性规则不允许第二个；生成的 crate 也不能为库的 trait 实现 rt 的 trait（孤儿规则）。

</details>

<a id="results"></a>
### 3.2 结果

| 声明的类型 | 库函数可以给出的 Rust 类型 |
|---|---|
| `num` | `i64` |
| `u8 u16 u32 u64 i8 i16 i32`、`f64`、`f32` | 同名的 Rust 类型 |
| `text` | `String`、`&str`、`Box<str>`、`Cow<str>`、`PathBuf`（不是 UTF-8 的部分按 `to_string_lossy` 换）、`Arc<str>` |
| 库的类型 `T` | `T`；声明成 `Box<dyn Trait>` 的 `T`：`Box<dyn Trait>` |
| `[X]` | Rust 能迭代的值（`IntoIterator`），各项是 `X` 可以给出的类型：`Vec`、切片、`impl Iterator<Item = ..>`、`BTreeSet`…… |
| `X?` | `X` 可以给出的类型的 `Option` |
| `(result X Y)` | `Result<T, E>`：`T` 是 `X` 可以给出的类型，`E` 是 `Y` 可以给出的类型；`Y` 是 `text` 时 `E` 可以是任何 `E: Display`，文本是 `Display` 写出的（[见下](#errors)） |
| `X?` 和 `result` 以外的和类型 | 参数定下的泛型 Rust 函数的类型参数（`fn last<A: Clone>(xs: &[A]) -> Option<A>`） |
| 带类型变量的类型 | 编译后的代码存的类型：`a` 是 `A`，`a?` 是 `Option<A>`，`[a]` 是 `tenon_std::List<A>`；不做转换。`result` 的两个类型各自收：`(result a text)` 是 `Result<A, ParseIntError>` |
| 元组 | 元组，每个位置照上表 |
| 不声明结果 | `()` |

- 列表在调用后马上照各项来的顺序收齐：迭代器不结束时调用也不返回，`HashMap`、`HashSet` 照它们自己的顺序给出各项。
- 多于 12 个位置的元组按值给出，在第 3.1 节收它的那些地方。
- 函数给出的值可以借用它收下的运行上下文（`fn depths(cx: &Cx, n: i64) -> impl Iterator<Item = i64>`）：列表在调用还拿着上下文时收齐。
- 各行可以任意层嵌套：`[(text, num)]` 可以是 `Vec<(String, i64)>`，`[text]?` 可以是 `Option<Vec<String>>`。
- 借自参数的值在调用后马上复制：数、文本（`&str`、`&String`、`&Box<str>`、`&Path`、`&PathBuf`）、元组、带 `@clone` 或载体是 `word`、`float`、`str` 的库的类型（第 4 节）的引用；`&[X]`、`&Vec<X>` 作列表，`Option<&X>` 作 option。不带 `@clone` 的库的类型的引用接不上（`fn first(ps: &[Point]) -> &Point`）。

<a id="errors"></a>
**库的错误和几种接法**

- 库函数给出 `Result<T, E>` 时，由声明决定 `Err` 做什么：

| `extern` 声明的 | `Ok(v)` | `Err(e)` |
|---|---|---|
| `T` 的类型；`Result<(), E>` 不声明结果 | 给出 `v` | 结束运行（`E: Display`） |
| `(result T 的类型, E 的类型)` | 给出 `v` 的 `ok` | 给出 `e` 的 `err` |

```text
(extern @rust plain_lib::results::parse (parsed s:text) num)                        # fn parse(s: &str) -> Result<i64, ParseIntError>
(extern (parse s:text) (result num text))                                           # 同一个函数
(foreign @rust std::num::ParseIntError parse_error obj)
(extern @rust plain_lib::results::parse (parse_e s:text) (result num parse_error))  # 同一个函数
```

  `(parsed "x")` 结束运行；`(parse "x")` 给出 `(err "invalid digit found in string")`，由程序决定怎么办：

```text
(def (number_of s:text) (case (ok n) n (err _) 0 (parse s)))
(print (number_of "12") (number_of "x"))      # 写出 12 0
```

- 运行的错误写出 `extern` 的全名和 `e` 的 `Display`：`plain.parse: invalid digit found in string`（《[标准库](std_cn.md#crates)》 第 1 节）。
- `result` 的 `E`：声明成 `text` 时是 `Display` 写出的文本，所以文本类型就是那段文本（`PathBuf` 也是，同表里一样）；声明成别的类型时照表收：库的类型、数、元组、`X?`。
- 别的类型里的 `Result` 也是 `result`：`Vec<Result<T, E>>` 是 `[(result t e)]`，`Option<Result<T, E>>` 是 `(result t e)?`。整个结果是 `Result<Result<T, E1>, E2>` 时，声明成 `(result t e1)` 由外层的 `Err` 结束运行，声明成 `(result (result t e1) e2)` 两层都给出。
- `tenon_lang::Error` 同别的 `E` 一样：声明成 `text` 时是它的消息，函数值失败时给出的错误也是。
- `Result<(), E>` 不是 `result`，因为 `ok` 没有值可带：不要声明结果。
- 声明不说 Rust 的类型，同一个 Tenon 类型可以接几种。

<details>
<summary>例子</summary>

`tenon-rust/tests/plain/plain.tn` 里的几行；注释是 `tenon-rust/tests/plain-lib` 里的 Rust 签名。

```text
(extern (vowels s:text) num)                                     # fn vowels(s: &str) -> i64
(extern (shout s:text) text)                                     # fn shout(s: String) -> String
(extern @rust plain_lib::shapes::ext (ext p:text) text?)         # fn ext(p: &Path) -> Option<String>
(extern (first_over k:num xs:[num]) num?)                        # fn first_over(k: i64, xs: &[i64]) -> Option<i64>
(extern (ys ps:[point]) [num])                                   # fn ys(ps: Vec<&Point>) -> Vec<i64>
(extern (parse s:text) num)                                      # fn parse(s: &str) -> Result<i64, ParseIntError>
(extern (check_even n:num))                                      # fn check_even(n: i64) -> Result<(), Odd>
```

</details>

<details>
<summary>细节</summary>

- `(extern (vowels s:text) num)` 的库函数可以是这两个里的任一个：
  ```text
  fn vowels(s: &str) -> i64
  fn vowels(s: String) -> i64
  ```

</details>

<a id="unfit"></a>
### 3.3 接不上的声明

rustc 在生成的调用库函数的代码里报的错误，`tenonc` 写成一行，指出 `extern` 和原因：

```text
M.NAME: the Rust function PATH does not fit the declaration (NAME PARAM:TYPE ...) RESULT: 原因
```

- 同一项同一原因只写一次，rustc 自己的消息不再写出。由这一项别的错误引起的错误（rustc 从 `&mut [T]` 或 `&mut str` 参数把 `@mut` 副本推成 `[T]` 或 `str`，没有变量放得下、没有函数给得出）不写出。
- Rust 类型接不上的外部类型也这样报，写成一行，给出第一个原因，大小未知的先于别的：

  ```text
  M.NAME: the Rust type PATH does not fit the declaration (foreign [@clone] NAME CARRIER): 原因
  ```

  它在别处引起的错误不写出：生成的代码里的，和声明里写到这个类型或写到类型变量的每个 `extern` 的（调用可能用这个类型代入类型变量，如 `list.sort_by`）；后者在类型接上以后再报。别的 `extern` 的错误，凡是它的 Rust 函数自己的类型说明不了的，也在那以后再报：函数的结果装着大小未知的类型时，rustc 对其中任何一个调用都说大小未知。
- 不是类型名的名字是类型变量，所以拼错的类型名本身不是错误：Rust 函数接不上这个变量，或库要在进程里运行时（第 [7](#unsupported) 节）才报错。错误给出它的位置，和可能想写的类型。
- 别处的错误（库自己的 crate 编不过等）照 rustc 写出。

<details>
<summary>细节</summary>

- `tenonc tenon`、`tenonc python` 的登记代码也一样报。
- `tenonc build` 检查程序用到的类型和函数，`tenonc tenon`、`tenonc python` 检查库声明的全部；带参数的类型按用到的每个 Rust 类型检查（`Pair<u64,u8>`）。
- rustc 先查路径，再查类型，最后查借用：这次报出一种错误，改好后下次构建可能报出另一种。
- 写在操作数前的运算符写成 `@prefix M.SYM`，实现的方法写成 `M.(TRAIT TYPE).NAME`，同它们的全名。

**报错**

| 原因 | 库函数 |
|---|---|
| `` there is no such Rust function (...) `` | 路径上没有这个函数 |
| `` its parameter for a:num is written @rust plain_lib::Odd2, and there is no such Rust type (...) `` | `@rust TYPE` 给出的 Rust 类型不存在 |
| `` its parameter for x:num is `&mut i64`: write @mut before it (tenonc.md 3.1) `` | 收 `&mut`，参数没写 `@mut` |
| `` its parameter for a:num is @mut, and the Rust function takes `i64`, not `&mut` `` | 参数是 `@mut`，函数在那里不收 `&mut` |
| `` it gives `i64`, and the declaration's result is the type of @mut x, its value after the call, so the Rust function gives `()`; ... `` | 给出值，声明的结果是 `@mut` 参数的类型 |
| `` it gives `i64`, and the declaration's result is the values of @mut a, b after the call, so the Rust function gives `()`; ... `` | 给出值，声明的结果是 `@mut` 参数的类型的元组 |
| `` its parameter for x:text is `&mut i64`, which the value is not passed as (tenonc.md 3.1) `` | 收值做不成的类型的 `&mut`（第 3.1 节的 `@mut` 一行） |
| `` its parameter for xs:[num] is `&mut [i64]`, which the value is not passed as: write @rust Vec<i64> before it (tenonc.md 3.1) `` | 收 `&mut [T]` 或 `&mut str`，`@mut` 参数没写 `@rust Vec<T>` 或 `@rust String` |
| `` its parameter for p:point is `&dyn Figure`, a trait object of a library's trait, which only a value of a library type declared `Box<dyn ...>` is passed as (tenonc.md 3.1) `` | 对没声明成 `Box<dyn Trait>` 的类型收库的 trait 的 `&dyn Trait` |
| `` it gives `Box<dyn Figure>`, which is not taken as text; a trait object is given in a `Box<dyn ...>` declared as a library type (tenonc.md 4) `` | 给出 trait 对象，结果没声明成这种库的类型 |
| `` its parameter for f:num->num is a Rust closure (`impl Fn`): write @closure before it `` | 收闭包，参数没写 `@closure` |
| `` its parameter for f:num->num is @closure, and the Rust function takes `i64`, not a Rust closure `` | 参数是 `@closure`，函数在那里不收闭包 |
| `` its parameter for p:num->num is a tail function (`TailParam`): write @tail before it `` | 收 `TailParam`，参数没写 `@tail`；写了 `@closure` 的是 `` write @tail in place of @closure `` |
| `` its parameter for f:num->num is @tail, and the Rust function takes no tail function (`TailParam`) but one it calls itself: leave out @tail `` | 参数是 `@tail`，函数在那里收 `Step` 或 `Cond`；收 Rust 闭包的是 `` write @closure in place of @tail ``，收 `Step` 的切片的是 `` write ... after the type `` |
| `` its parameter for f:num->num is @tail, and the Rust function takes `i64`, not a function `` | 参数是 `@tail`，函数在那里不收函数 |
| `` its parameter for p:text->text is `TailParam<i64>`, and the value it is called on is held as `Arc<str>` `` | 函数调用 `@tail` 参数时给的是别的类型 |
| `` its parameter for f:num->num is a function, and the Rust function takes `i64` `` | 参数是函数，函数在那里不收函数 |
| `` its parameter for f:num->point takes `Step<i64, Point>`, and the function is passed as `Step<i64, Rc<Point>>`, which takes and gives values as compiled code holds them (tenonc.md 3.1) `` | 收的 `Step` 或 `Cond` 的类型不是编译后的代码存这个函数的值的类型；`_` 是和类型。错在类型变量时是 `` its parameter for f:nope->num is called on `Coin` for nope, and no type of that name is known here, so it is a type variable (tenonc.md 3.1) ``，或 ``is to give `Coin` for nope`` |
| `` its parameter for f:num->num is a Rust closure the function may keep after the call ('static), which is not supported `` | 收可能留着的闭包（`impl Fn(..) + 'static`） |
| `` its parameter for f:num->num is a Rust closure taking `&str`, which is not taken as the function's parameter (tenonc.md 3.2) `` | 闭包的参数类型按第 3.2 节取不成声明的那个 |
| `` its parameter for f:num->num is a Rust closure giving `Point`, which the function's result is not passed as (tenonc.md 3.1) `` | 闭包给出的类型是声明的结果交不成的（第 3.1 节） |
| `` it is generic, and rustc cannot infer the Rust type of its parameter for s:text: write @rust TYPE before the parameter, or its type arguments on the path ... `` | 有 `@closure` 参数的函数：泛型或参数位置的 `impl Trait`，参数上没写 `@rust TYPE`，路径上也没写类型实参，rustc 从实参推不出这个参数的 Rust 类型；声明里写类型变量也能定下它（第 3.1 节） |
| `` it is generic, and rustc cannot infer its type arguments: write them on the path (...), or @rust TYPE before the parameter whose type is one of them (tenonc.md 3.1) `` | 别的、有没写 `@rust TYPE` 的值参数的函数，同上 |
| `` it is generic, and rustc cannot infer its type arguments: write them on the path (...), or type variables in the declaration (tenonc.md 3.1) `` | 收的闭包给出类型参数（`impl Fn(i64) -> B`），声明里写的不是类型变量 |
| `` its parameter for s:text is written @rust i64, which text is not passed as (tenonc.md 3.1) `` | `@rust TYPE` 给出的类型不是这个值能交成的（第 3.1 节） |
| `` its parameter for s:text is `&str`, and it is written @rust String (tenonc.md 3.1) `` | 收的类型不是参数的 `@rust TYPE` |
| `` its parameter for @literal s is `String`, and the text of a literal is `&str` (tenonc.md 3.1) `` | 转换字面量的函数，收的不是 `&str` |
| `` it is generic: write its type arguments on the path ... `` | 泛型，路径上没写类型实参，也没有可以写 `@rust TYPE` 的参数（`fn width<T>() -> i64`） |
| `` its result borrows a parameter, which is not supported (...) `` | 给出的借用值活不到调用语句结束 |
| `` the number of its parameters is not the declaration's N (...) `` | 参数个数不同，运行的上下文不计；这个函数只报这一个错误 |
| `` its parameter for s:num is `&str`, which the value is not passed as (tenonc.md 3.1) `` | 第 3.1 节的表以外的参数 |
| `` its parameter for n:num is `usize`, which the value is not passed as (tenonc.md 3.1) ``, `` it gives `bool`, which is not taken as num (tenonc.md 3.2) `` | 数不是它的类型的那个 Rust 类型，在列表、option、元组、`@mut` 的副本或闭包里也是（第 3.1 节） |
| `` unfit.tn:12:16: ... its parameter for t:tallly takes `&Tally` for tallly, and no type of that name is known here, so it is a type variable, whose values go by value (tenonc.md 3.1); did you mean tally? `` | 声明写了源里看不见的类型名，也可以在列表、可选值、元组或函数类型里，而函数在那里收或给的类型不是这个变量代表的；这一行以这个名字的位置开头 |
| `` its parameter for x:a takes `&_` for a, a type variable, whose values go by value (tenonc.md 3.1) `` | 泛型函数，收类型变量的值的引用 |
| `` it gives `Vec<i64>`, and a result with a type variable is taken only as compiled code holds it, `List<i64>` (tenonc.md 3.2) `` | 给出的带类型变量的类型不是编译后的代码存的类型 |
| `` it gives `std::result::Result<(), Refused>`, whose `Ok` holds no value for (result num text): leave the result out (tenonc.md 3.2) `` | 给出 `Result<(), E>`，而声明的结果是 `result` |
| `` it gives `i64` where (result num text) takes a `Result` (tenonc.md 3.2) `` | 声明写了 `result` 的地方给出的不是 `Result`，或者一个套一个时比声明的少一层 |
| `` it gives an error `Job`, which is not taken as text: it does not implement `Display` (tenonc.md 3.2) `` | 给出的 `Result<T, E>` 声明成 `(result t text)`，而没有什么写得出 `E`；闭包收的值里是 `` its parameter for f:(result num text)->num is a Rust closure taking an error `Job`, ... `` |
| `` it gives `i64`, which is not taken as [(text, text)] (tenonc.md 3.2) `` | 第 3.2 节的表以外的结果；写出的 Rust 类型是接不上的那一部分 |
| rustc 的消息 | 别的 |

| 原因 | Rust 类型 |
|---|---|
| `` there is no such Rust type (cannot find type `Nope` in module `plain_lib::kinds`) `` | 路径上没有这个类型，或没有这个模块 |
| `` it is private (struct `Hidden` is private) `` | 库没有导出的类型 |
| `` its type arguments or lifetimes are not those it takes (missing generics for struct `Pair`) `` | 类型实参的个数不同；没写生命周期，或写的不是 `'static`（`Borrowed<'static>`） |
| `` it is no type (cannot find type `tally` in crate `plain_lib`) `` | 函数、模块等 |
| `` it is a trait, whose objects are declared as a `Box<dyn ...>` (...) `` | trait（第 4 节） |
| `` its size is not known when it is compiled, so it is declared as a `Box<...>` of it (...) `` | `str`、`std::path::Path` 等 |
| `` the carrier word needs a type that implements `tenon_lang::rt::Word` and `Copy` `` | 没有都实现；`float`（`tenon_lang::rt::Float` 和 `Copy`）、`str`（`Clone` 和 `From<&str>`）同样 |
| `` @clone needs a type that implements `tenon_lang::Foreign` and `Clone` `` | 没有都实现：`@clone` 是给认识 Tenon 的类型的（第 4 节） |
| `` its values are named `coin` (`Foreign::NAME`) `` | 在进程里，`@clone` 的类型声明的名字不是它的 `NAME` |
| rustc 的消息 | 别的 |

- 最后一行是 `cargo build of DIR failed: N errors`，`N` 是写出的错误数。

</details>

<a id="library-types"></a>
## 4. 库的类型

`(foreign @rust PATH NAME obj)` 声明库的一个 Rust 类型，它不必实现 `Clone`，也不必认识 Tenon。

- 库函数收 `&T` 时借。
- 收 `T` 时取出值。只在程序**最后一次**用到这个值时取得到；程序之后还读它（全局变量、之后还用的变量、列表里还被持有的元素）时是运行时错误。
- 比较、写出只经 `eq`、`show` 的实现（第 5 节）；不写就不能比较、打印（检查错误）。

```text
(def (bumped n) (t = (tally n) |> (count (bump (bump t)))))
(print (bumped 3))            # 5：局部变量 t 最后一次用到时移进 bump，bump 的结果直接交给下一个 bump
t = (tally 1)
(print (count (bump t)))      # 全局变量 t 一直持有它：plain.bump takes its argument, which the program still holds: ...
```

（`plain.tn` 的 `tally`、`count(&Tally)`、`bump(Tally) -> Tally`。）

<details>
<summary>细节</summary>

**存放**

- 编译后的代码把它的值存在 `Rc` 里，进程里存同一个 `Rc`（`rt::Held`）。
- 存在全局变量里的这种值，宿主读不到（`Global::value`，《[宿主怎样登记](host_cn.md)》 第 8 节）。

**一个 Rust 类型，一个库的类型**

- 在进程里（`tenonc tenon`、`tenonc python`），值的类型名、`show`、`==` 按它的 Rust 类型找，所以没有 `@clone` 的两个库的类型不能是同一个 Rust 类型，写在一个源里还是两个源里都一样。哪些 Rust 类型相同由 rustc 判定：重新导出的名字和类型别名就是它们所指的类型，`Pair<u8,u8>` 和 `Pair<u8,u64>` 是两个类型。
- 构建时报出后一个：`b.place: its Rust type plain_lib::Point is that of a.point, plain_lib::Point, and in process a Rust type holds the values of one library type (tenonc.md 4): declare it once, and import that source where it is used`。
- 带 `@clone` 的类型不受这条限制：它的值自己给出类型名、`show`、`==`（`Foreign`）。`tenonc build` 编译的程序也不受限制，那里按库的类型找。

**列表和元组**

- `[T]` 交给 `Vec<T>`、`&[T]` 也要取出每个元素（`&[T]` 要连续的 `T`）；`Vec<&T>` 只借。
- 元组里的这种值只能借。

**trait 对象**

- 给出 trait 对象 `Box<dyn Trait>` 的 Rust 函数，结果声明成路径是这个 box 的库的类型。收 `&dyn Trait` 的函数借这种值，收 `Box<dyn Trait>` 的取出它。
  ```text
  (foreign @rust Box<dyn plain_lib::dyns::Figure> figure obj)
  (impl (show figure) (extern @rust tenon_lang::rt::debug::<dyn plain_lib::dyns::Figure> @pure (show f:figure) text))
  (extern @rust plain_lib::dyns::figure (figure w:num h:num) figure)     # fn figure(w: i64, h: i64) -> Box<dyn Figure>
  (extern @rust plain_lib::dyns::area_of (area_of f:figure) num)         # fn area_of(f: &dyn Figure) -> i64
  ```
- 对这种值的泛型 Rust 函数，类型实参写 `dyn Trait`（上面的 `rt::debug::<dyn ...>`）：rustc 分不出借的是 box 还是里面的值。同样的原因，按路径调用的 trait 方法（`plain_lib::dyns::Figure::area`）接不上；收 `&dyn Trait` 的函数接得上。

**`@clone`**

- `(foreign @clone @rust PATH NAME obj)` 是给认识 Tenon 的宿主的：它的类型实现了 `Foreign + Clone`，编译后的代码直接存、按 `Clone` 复制（《[标准库](std_cn.md#foreign-declarations)》 第 1.1 节）。
- 不认识 Tenon 的库不写它。
- 在进程里它的名字是它的 `Foreign::NAME`：声明写这个名字（第 [3.3](#unfit) 节）。

**载体 `word`、`float` 和 `str`**

- `(foreign @rust PATH NAME word)` 声明一个 Rust 类型，库自己的或任何别的 crate 的，编译后的代码原样存它。载体是 `word` 时它实现 `tenon_lang::rt::Word` 和 `Copy`，`float` 时是 `tenon_lang::rt::Float` 和 `Copy`，`str` 时是 `Clone` 和 `From<&str>`（`String` 就实现了），别的都不用实现：第 3.1 和 3.2 节的每一种转换都由生成的代码做，单独的、在任意层列表、option 和元组里的、`@mut` 的副本、`@closure` 函数收的和给出的、字面量的。
- 它不交成 `&dyn Display` 或 `&dyn Debug`，那是给数、文本和带 `@clone` 的类型的；它的列表也不交成 `Vec<&T>`：那样 rustc 就定不下收 `Vec<T>` 的泛型函数的类型实参了。`&[T]` 和 `&Vec<T>` 借用列表。
- 库给出的是别的 Rust 类型时，由库为它的类型实现 `tenon_lang::rt::Out<A>`（《[宿主怎样登记](host_cn.md#host-calls)》 第 10.6 节）。
- 这种类型不在进程里运行（第 [7](#unsupported) 节）。

**报错**

- `M.NAME takes its argument, which the program still holds: a value of a type held in an Rc is taken only at its last use`（运行时；编译后的程序写出时没有位置）

</details>

<a id="traits"></a>
## 5. 比较和打印

类型实现了 `PartialEq`、`Display`、`Debug` 的，`impl` 的 `extern` 指向 rt 的泛型函数，库不写代码。

```text
(impl (eq point) (extern @rust tenon_lang::rt::eq @pure (== p:point q:point) num))
(impl (show point) (extern @rust tenon_lang::rt::display @pure (show p:point) text))
(impl (show shape) (extern @rust tenon_lang::rt::debug @pure (show s:shape) text))
```

- 同样的写法适合每一种类型：放在 `Rc` 里的、带 `@clone` 的、载体是 `word`、`float` 或 `str` 的。它们把编译后的代码手里的值原样交给函数，所以路径上不用写类型实参，只有 `Box<dyn Trait>` 要写（第 4 节）。
- trait 的方法是 `@pure` 的，实现的 `extern` 也要写 `@pure`。
- `extern` 的参数和结果是 trait 的方法对这个类型的参数和结果。写成别的，是 `tenonc` 每个命令的错误，程序用没用到这个实现都一样：`point.tn:9:18: (extern @rust tenon_lang::rt::eq @pure (== p:point q:num) num): the method == of (eq point) is declared (== x:point y:point) num`。
- 有了 `eq`，列表的 `distinct`、`==` 都能用于这个类型（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）。
- `impl` 不写 `@structural`（《[trait 和实现](traits_cn.md)》 第 2 节）：比较、写出这样的值时都运行它的函数，值在列表、选项、元组和 derive 的和类型里时也是。
- 给没有 `@clone` 的 `obj` 类型的 `eq`、`show` 实现标 `@structural`，是 `tenonc` 的错误，程序用没用到这个实现都一样：

  ```text
  M.(eq length): @structural says the impl compares as tenon_lang::Foreign does, which a library type without @clone need not implement: write the impl without @structural (tenonc.md 5)
  ```

<details>
<summary>细节</summary>

- 标在和类型的实现上，标注说值按标签和带的值比较、写出。和类型带的某个类型没有同一个 trait 的结构化的实现时，`tenonc` 拒绝这个标注，在列表、选项、元组、别的和类型或它自己里面的也算；哪个库的都一样，用没用到也都一样。带的是类型参数时，实现的 `where` 要求了它才算有：

  ```text
  M.(eq (s a)): @structural says the impl compares by the tag and the value it carries, and one_of carries a, which has no structural eq: write where a: eq, or the impl without @structural (tenonc.md 5)
  ```

- 对外部类型，这个标注说实现给出的和它的 Rust 类型的 `Foreign::same`、`Foreign::show` 给出的一样，所以不运行实现。`tenonc` 不问 Rust 类型有没有实现 `Foreign`：实现了而声明时没有写 `@clone` 的也拒绝。
- 对 `show`，错误里的 `compares` 换成 `writes`。带参数的类型一样拒绝（`M.(eq (pair a))`）。
- `@clone` 的类型实现了 `Foreign`，可以标；载体是 `word`、`float`、`str` 的类型也可以，标注说值按它是的数或文本比较、写出。
  - 它的 Rust 类型是库自己的时，编译后的代码运行实现的函数，给出的就是这个；类型只要实现它的载体要的那些（第 [3.3](#unfit) 节）。
  - 这样的类型不在进程里运行（第 6.2 节）；存着它的全局变量，只有变量自己是 `word` 类型的，宿主才读得到（《[宿主怎样登记](host_cn.md#globals)》 第 8 节）。
- 宿主自己的库不在此列（《[宿主怎样登记](host_cn.md)》 第 7 节）：它们登记的类型实现了 `Foreign`。

</details>

<a id="commands"></a>
## 6. 命令

三个命令分别构建装了这些库的程序、`tenon` 和 Python 模块。

| 命令 | 构建出 |
|---|---|
| `tenonc build FILE.tn` | 运行程序的可执行文件（第 6.1 节） |
| `tenonc FILE.tn` | 只有程序的 Rust 模块，不建 crate（第 6.1 节） |
| `tenonc tenon FILE.tn ...` | 在进程里运行调用这些库的程序的 `tenon`（第 6.2 节） |
| `tenonc python FILE.tn ...` | Python 模块，用法同模块 `tenon`（第 6.3 节） |

- 用法不对时把各命令的用法写到 stderr，退出码 2；别的错误照 `tenon` 的写法写，在源里有位置的写成 `PATH:LINE:COL: MESSAGE`，否则只写消息，退出码 1。

<a id="tenonc-build"></a>
### 6.1 `tenonc build`

```text
tenonc build FILE.tn [-o DIR] [--debug]
```

把程序编成一个 crate 并构建它。

- 找出 `FILE` 导入的库的源（经它导入的文件导入的也算），每个按它的路径名装成一个只有声明的库（同所有 import 一样从 `FILE` 的目录数起），和 std 一起装上，再读、查程序。
- 写出 `DIR/Cargo.toml` 和 `DIR/src/main.rs`，在 `DIR` 里跑 `cargo rustc --release`（`--debug` 不加 `--release`），成功时把可执行文件的路径写到 stdout。
- `-o` 省略时 `DIR` 是当前目录下的包名（程序文件名去掉 `.tn`）。
- 可执行文件运行程序，值照它的 `show` 写到 stdout，错误写到 stderr、退出码 1，成功时和 `assert` 失败时同 `tenon`（`prog.tn:6:16: MESSAGE`，那个 `assert` 在给 `tenonc` 的文件里的位置）；库自己的失败只写它的消息（《[检查与警告](errors_cn.md#runtime)》 第 2 节）。流关闭了或写不进去时也这样（《[程序](program_cn.md#command)》第 4 节）。
- 可执行文件的参数就是程序的参数（`prog ARG...`），它有模块 `std.sys`（《[标准库](std_cn.md#sys)》 第 10 节）。
- `tenonc FILE.tn [-o OUT.rs] [--ir] [--main]` 同样装上库，只写出程序的 Rust 模块（`--main`：`main.rs`；`--ir`：IR），不建 crate（《[宿主怎样登记](host_cn.md#tenonc)》 第 10.1 节）。

<details>
<summary>细节</summary>

**读程序**

- 程序文件自己不能是库的源：`regex.tn is a library source (it has (crate ...) or (rust ...)), which a program imports, not a program`。

**`DIR/Cargo.toml`**

- 包名是程序文件名去掉 `.tn`，只有 ASCII 字母、数字、`-`、`_`，以字母或 `_` 开头；`edition = "2024"`。
- 依赖 `tenon-lang`、`tenon-std` 和各库的 `(crate ...)`。前两个是 path 依赖，指向构建这个 `tenonc` 的源码树；从 crates.io 安装的 `tenonc` 不在这样的源码树里构建，就从 crates.io 取和自己完全相同的版本（`version = "=0.3.0"`），因为生成的代码调用的是写出它的那个版本的接口。`(crate ...)` 写成：

  | `(crate ...)` 里 | `Cargo.toml` 里 |
  |---|---|
  | `@path` | `path`，写成绝对路径 |
  | `@git`、`@branch`、`@tag`、`@rev` | `git`、`branch`、`tag`、`rev` |
  | `@feature` | `features` |
  | `@no_default_features` | `default-features = false` |

- 自带 `[workspace]`；`[profile.release] lto = "thin"`。

**构建**

- cargo 取环境变量 `CARGO`，没有时 `cargo`；它的输出写到 stderr。
- 可执行文件在 `CARGO_TARGET_DIR` 或 `DIR/target` 下的 `release`、`debug` 里，名字是包名。

**报错**

- `crate "NAME" is declared differently by A and B`：同一个包名几个库写得不同
- `1st.tn: a package's name is ASCII letters, digits, - and _, starting with a letter or _`：文件名不能作包名
- `cannot run CARGO: entity not found`：要跑的 cargo 不存在
- `cargo build of DIR failed`：cargo 失败；rustc 报了错误时加 `: N errors`（第 [3.3](#unfit) 节）

</details>

<a id="tenonc-tenon"></a>
### 6.2 `tenonc tenon`

```text
tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]
```

构建一个装了 std 和这些库的 `tenon`，在进程里运行调用它们的程序。

- 库是每个 `FILE` 自己（它是库的源时）和它导入的库的源，同一个文件一次。库的模块名是它的路径给出的名字：程序导入的，从这个程序的目录数起，同程序运行时；本身是库的源的 `FILE`，从当前目录数起（`tenonc tenon lib/regex.tn` 登记模块 `lib.regex`），路径出了当前目录或不是模块名时报错。同一个文件用两个名字报错，几个 `FILE` 之间也是。
- crate 和可执行文件叫 `NAME`，省略时 `tenon`。
- 它的用法同 `tenon`：`NAME FILE ARG...`、`-e SOURCE ARG...`、`- ARG...`、`repl`，有模块 `std.sys`（`shell::main`，《[宿主怎样登记](host_cn.md)》 第 6 节）。
- 程序按模块名（`(import regex)`）导入这些库；路径给出的文件是某个库读自的文件时（按规范路径认出），这个名字必须是那个库的，否则报错。
- 读到的是装上的那份源；改了库的源要重新构建。

<details>
<summary>细节</summary>

**库和输出**

- `NAME` 只有 ASCII 字母、数字、`-`、`_`，以字母或 `_` 开头（否则 `--name NAME: a package's name is ASCII letters, digits, - and _, starting with a letter or _`）。
- `-o` 省略时 `DIR` 是当前目录下的 `NAME`。
- `Cargo.toml`、构建、输出同 `tenonc build`。

**进程里的调用**

- 每个库函数在进程里由生成的包装函数调用：值换成编译后的类型，再照编译后的代码调用。
- 所以结果、库的错误、第 4 节的"仍被持有"和编译后的一样（《[宿主怎样登记](host_cn.md#tenonc-tenon)》 第 10.1 节）。
- 进程里不支持的签名在构建时报（第 7 节）。

**报错**

- `FILE ... declare and import no library source (a file with (crate ...) or (rust ...))`：一个库都没有
- `... does not run in process`；类型变量的是 `point.tn:9:18: point.norm: a value of type pont does not run in process: no type named pont is known here, so it is a type variable; did you mean point?`
- `import regex: it declares a Rust library ((crate ...) or (rust ...)); only a program compiled by tenonc build, or run by the tenon tenonc tenon builds with it, imports it`：没有装库的 `tenon`、Python 的模块导入库的源
- `module lib.regex is read from regex.tn, which is module regex`：`tenonc tenon lib/prog.tn lib/regex.tn`，一个库作为 `FILE` 给出，又被它所在目录里的程序导入
- `lib/my-regex.tn: a module's name is names joined by '.', and my-regex has '-'`；`../regex.tn: a file outside the current directory has no module name`：`FILE` 的路径不是模块名
- `import lib.regex: the file lib/regex.tn is the source registered as regex`：这个 `tenon` 运行的程序用别的名字导入库的文件

</details>

<a id="tenonc-python"></a>
### 6.3 `tenonc python`

```text
tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]
```

构建一个装了 std 和这些库的 Python 模块，用法同模块 `tenon`（《[Python 绑定](python_cn.md#api)》 第 2 节）。

- 库、登记的代码、进程里的调用同 `tenonc tenon`（第 6.2 节）。
- 模块和 crate 叫 `NAME`，省略时 `tenon`。同一个 virtualenv 里已经装了模块 `tenon` 时，要写 `--name`。
- 模块 `std.sys` 要由 Python 程序打开（`NAME.use_sys()`，《[Python 绑定](python_cn.md#sys)》 第 2 节），所以这里给的库的源不导入它。
- 用 `cargo rustc --release` 构建（`--debug` 时不加 `--release`），不需要 maturin。
- 构建好的库复制成 `DIR/NAME.pyd`（Windows）或 `DIR/NAME.abi3.so`，路径写到 stdout。把 `DIR` 放进 `sys.path` 就能 `import NAME`。

<details>
<summary>细节</summary>

**名字**

- `NAME` 只能有 ASCII 字母、数字、`_`，不以数字开头（否则 `--name NAME: a Python module's name is ASCII letters, digits and _, not starting with a digit`）。

**`DIR` 里的文件**

- `Cargo.toml`：和 `tenonc build` 的一样，另外是 `cdylib`，并依赖 `tenon-py`（来处和 `tenon-lang` 相同，`default-features = false`，开 `extension-module`）和 `pyo3`（`abi3-py39`，由它默认的 feature `abi3` 打开）；它的 feature `stubs` 用来生成类型存根（《[Python 绑定](python_cn.md#stubs)》 第 6 节）。
- `src/lib.rs`：登记的代码，给出 `vec![tenon_std::library(), library_0(), ...]` 的 `fn libraries()`，以及声明式的 `#[pymodule]`：文档注释写出源文件的名字，导出 `tenon_py` 的名字（`use_sys` 在内），调用 `tenon_py::init(libraries)`。
- `build.rs`：加上 macOS 链接扩展模块要的参数（`pyo3_build_config::add_extension_module_link_args`）。
- `pyproject.toml`。

**构建**

- 要 wheel 时在 `DIR` 里跑 `maturin build --release`（`pyproject.toml` 已经写好）。
- 测试：`tenon-py/tests/test_tenonc.py`（`python -I scripts/py-tests.py`）。

</details>

<a id="unsupported"></a>
## 7. 不支持的

这些 Rust 签名和声明用不了。

- 函数可能留着的闭包（`'static`）、第 3.1 节以外的 `&mut` 参数、返回不带 `@clone` 的库的类型的引用、第 3 节以外的 trait 对象（`&dyn Display`、`&dyn Debug`、作库的类型的 `Box<dyn Trait>` 和它的 `&dyn Trait`）：没有对应的声明，构建时报出是哪一项（第 [3.3](#unfit) 节）。
- 多于二十个参数的 Rust 函数（《[宿主怎样登记](host_cn.md#install)》 第 5 节）。

<details>
<summary>细节</summary>

- 库的类型收 `T` 的参数在值共享时不按 `Clone` 复制，一律报错（第 4 节）。
- 只在 `tenonc tenon` 里：
  - 载体不是 `obj` 的库的类型，以及带类型参数又没有 `@clone` 的 `obj` 库的类型（带 `@clone` 的可以在进程里运行）；
  - 同一个 Rust 类型的两个没有 `@clone` 的库的类型（第 4 节）；
  - 带约束的函数，带类型变量的类型；
  - 在可选值、列表、元组或和类型里带函数的值（`[(num->num)?]`），以及带存在 `Rc` 里的库的类型的和类型：它们的 Rust 类型换不成进程里运行的值。

</details>
