# Python 绑定

crate `tenon-py` 把语言做成 Python 模块。

另见：《[交互式会话](repl_cn.md)》；Rust 一侧的接口见《[宿主怎样登记](host_cn.md)》；《[用 Rust 库：tenonc](tenonc_cn.md)》。

- 它编出模块 `tenon`，只装 std，Python 程序要求时加上模块 `std.sys`（第 2 节）。
- 它给出模块 `tenon` 的类和函数，由宿主自己的 `#[pymodule]` 导出，以及定下宿主的库的 `tenon_py::init(libs)`（第 5 节）。

<a id="build"></a>
## 1. 编译和安装

每个 Python 模块用 maturin 编成一个扩展模块，用于 Python 3.9 及以后的各版本。

- 每个模块一个 `pyproject.toml`；模块 `tenon` 的是 `tenon-py/pyproject.toml`，包名是 `tenon-lang`（PyPI 上的 `tenon` 是别的项目）：`pip install tenon-lang`，然后 `import tenon`。
- PyPI 上有这些平台的 wheel：glibc 2.17 及以后的 Linux（x86-64、arm64）、macOS（arm64、x86-64）、Windows（x86-64）。别的平台上 pip 从源码包编译，要有 Rust 1.95 及以后的版本。打 tag `v*` 时，工作流 `.github/workflows/wheels.yml` 构建、测试这些文件并上传到 PyPI。

| 命令 | 做什么 |
|---|---|
| `maturin develop --release -m tenon-py/Cargo.toml` | 把模块装进当前的 virtualenv |
| `maturin build --release` | 做 wheel |

- 测试：在仓库的根目录 `python -I scripts/py-tests.py`，用 pytest 跑 `tenon-py/tests/`；`cargo test` 不跑它们。
- `help(tenon)`、`help(tenon.run)` 等写出每个名字的说明，即 `tenon-py/src/lib.rs` 的文档注释。
- 类型存根 `tenon-py/tenon.pyi` 和 `py.typed` 一起在 wheel 里（第 6 节）。

<details>
<summary>细节</summary>

**crate**

- `tenon-py` 在目录 `tenon-py/`，工作区成员；`tenon-lang` 本身不依赖 pyo3。
- 默认的 feature `abi3` 打开 pyo3 的 `abi3-py39`：一个编好的模块用于 Python 3.9 及以后的各版本。
- pyo3 的 feature `extension-module` 只在编扩展模块时打开：crate 的 feature `extension-module`，`pyproject.toml` 的 `[tool.maturin] features` 写它。所以 `cargo build --workspace`、`cargo test --workspace` 照常编、照常链接。

**一个进程里的两个模块**

- 两个扩展模块各自静态链接语言，各有自己的进程级登记表（《[宿主怎样登记](host_cn.md)》 第 5 节）：`tenon` 只有 std，宿主的模块有 std 和宿主的库。
- 同一个 Python 进程可以同时导入两者。
- 一个模块的值不能交给另一个模块的程序（第 3 节）。
- 运行时也不能把两个合成一个。

**测试**

- `python -I scripts/py-tests.py`：
  - 在 `target/py-venv` 建一个 virtualenv（`--system-site-packages`，没有 pytest、maturin 时装进它里面）；
  - 用 maturin 把模块 `tenon` 装进去；
  - 核对 `tenon-py/tenon.pyi` 是模块的存根（第 6 节）；
  - 跑测试。多写的参数交给 pytest。

</details>

<a id="api"></a>
## 2. 模块 `tenon`

模块 `tenon` 给出查、跑源的函数，和程序、会话、错误、值的类。

| 名字 | 作用 |
|---|---|
| `run(source, max_depth=None, output=None)` | 读、查、跑 `source`（模块 `program`），给出程序的值（第 3 节）；没有值时 `None`。同 `Program(source).run(max_depth, output)` |
| `check(source)` | 读、查 `source`，不跑；给出警告的列表（`list[str]`） |
| `Program(source)` | 读、查一次（模块 `program`），可以跑多次。`warnings`：警告的列表；`value_type`：程序的值的类型，照语言的写法（`"(num, num?, [num])"`），没有值时 `None`；`run(max_depth=None, output=None)`：跑一次，给出程序的值 |
| `Session()` | 交互式会话（第 4 节） |
| `use_sys(args=None)` | 让程序可以导入模块 `std.sys`；`args` 是之后跑的每个程序的参数（[见下](#sys)） |
| `Error` | 读、查、跑的错误（`tenon_lang::Error`），文本是命令行 `tenon` 为它写的那一行，带着位置：`<source>:1:1: no` |
| `Foreign`、`Function`、`Tagged` | 值的类（第 3 节） |

- 没有给全局变量设值的参数。要设一个变量，在源里写 `NAME = VALUE`；别的模块的写全名（`toy.time_limit = 0`）。
- 源以文本给出，所以它导入的文件从当前目录数起（《[名字和模块](modules_cn.md#import)》 第 3 节），它的错误的位置用名字 `<source>` 写，行从一次调用给的文本的开头数起（《[检查与警告](errors_cn.md#positions)》 第 0 节）。
- `max_depth` 是嵌套调用的最多层数，默认 2000（《[程序](program_cn.md#run-api)》 第 3 节）。
- 警告不写到 stderr：`check` 给出，`Program.warnings`、`Session.warnings` 留着；`run` 丢掉它们。
- `output=` 是一个可调用对象时，它是这次运行的输出口（`Options::output`）：每次写到输出口调用它一次，给出写的文本。不给时写到 `sys.stderr`。

<a id="sys"></a>
**文件、标准输入和参数**

- Python 程序调用 `use_sys()` 之前，程序不能导入模块 `std.sys`（《[标准库](std_cn.md#sys)》 第 10 节）：`import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`。
- `use_sys` 写在第一个程序或会话之前，模块在那时为整个进程装上它的库；第一次调用晚于它时抛出 `Error`。再次调用改变之后跑的程序的参数。
- `args` 是 `str` 的列表，不写时是空的。`stdin` 读进程的标准输入，不是 `sys.stdin`：Python 预先读走的就没有了。

```python
import tenon
tenon.use_sys(["notes.txt"])
tenon.run('(import std.sys)\n(must (write (else "" (list.index 0 args)) "one"))')   # 3
```

<details>
<summary>例子</summary>

```python
import tenon
tenon.run("1 + 2")                     # 3
p = tenon.Program('(print "a" 1)\n5')
p.value_type                           # 'num'
out = []
p.run(output=out.append)               # 5
out                                    # ['a 1\n']
tenon.run('(assert 0 "no")')           # 抛出 tenon.Error；str(e) 是 '<source>:1:1: no'
```

</details>

<details>
<summary>细节</summary>

**全局变量**

- 对别的模块的变量，`M.NAME = VALUE` 照《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节在模块 `M` 的定义的位置替换它，类型要相同（《[程序](program_cn.md#run-api)》 第 3 节）。
- 要用不同的值跑，就读不同的源。

**输出口**

- std 的 `print` 每次给出写的一行连同换行：`"a 1\n"`。
- 不给 `output=` 时取写的那一刻的 `sys.stderr`（`sys.stderr.write`），所以 `contextlib.redirect_stderr`、pytest 的 `capsys` 截得住。
- 可调用对象或 `sys.stderr.write` 抛出的第一个异常在这次运行结束后抛出，代替运行的值或错误；运行不因它停下，会话执行过的那一项留着。
- 写的时候重新取得 GIL，所以释放了 GIL 的运行也能写。

**报错**

- 运行时失败（`assert`、递归层数、库函数的失败）也是 `Error`。

</details>

<a id="values"></a>
## 3. 值到 Python

程序的值、会话的值照 `Value` 的变体转成 Python 的值。

| Tenon | Python |
|---|---|
| `num`（载体 `word` 的值） | `int`，-2^63 到 2^63 - 1（`0 - 1` 是 `-1`） |
| `u8 u16 u32 u64 i8 i16 i32` | `int`，它的值：有符号的带符号（`-1i8` 是 `-1`，`255u8` 是 `255`，`-1u64` 是 `18446744073709551615`） |
| `f64`、`f32`（载体 `float` 的值） | `float`，同一个值；`inf`、`-inf`、`nan`、`-0.0` 也照原样 |
| `text` | `str` |
| `[X]` | `list` |
| 元组 | `tuple` |
| `X?` | none 是 `None`，`some v` 是 `v` 转成的值 |
| 别的和类型的值 | `Tagged(tag, value)` |
| 外部值（宿主的外部类型，载体 `obj`） | `Foreign`：不透明 |
| std 的 `(dict K V)` | `Foreign`，不是 Python 的 `dict`；`(dict.entries d)` 以列表给出它的键值对，`dict(...)` 收它 |
| 函数值 | `Function`：不透明，不能调用；`repr(x)` 是 `<tenon function>` |

- 值的类型要有 `show`，同命令 `tenon`：没有时是 `Error`（`the program writes its value red: color has no show: ...`）。

- `Tagged`：`tag` 是标签名；`value` 是带的值转成的值，没有值的标签是 `None`。`==` 比较标签和值；Python 里也能做出来比较：`Tagged("red")`。不能哈希。
- `Foreign`：`str(x)` 是它的 `show`；`repr(x)` 是 `<TYPE SHOW>`；`x == y` 是它的 `eq`（`Foreign::same`）；`type_name` 是类型名。
- `Program`、`Session`、`Foreign` 只在做出它们的 Python 线程里用；别的线程用时得到 `Error`，但可以丢弃它们。

<details>
<summary>细节</summary>

**数**

- 有符号的整数类型（`num` 也是），核心存的是符号扩展的字。绑定按外部类型的 Rust 类型（`Registry::rust_type` 的 `TypeId` 是 `i8 i16 i32 i64` 之一）把它读成有符号的数，不按名字。
- 浮点数：`inf` 是 `math.inf`，`math.isnan(tenon.run("nan"))` 成立。

**`Foreign`**

- 不能哈希。
- std 的映射的 `str` 照键和值存着的样子写它们，不经它们类型的 `show`：`{1: (some 2), 2: none}`，语言写成 `{1: 2, 2: none}`。要语言写的文本时给出 `(show d)`。
- `tenonc python` 登记的库的类型（`rt::Held`）照源里的 `impl (show T)`、`impl (eq T)`（《[宿主怎样登记](host_cn.md#tenonc-tenon)》 第 10.1 节）：
  - 没写 `show` 时 `str(x)` 是类型名；
  - 没写 `eq` 时只有同一个值相等。

**转换看什么**

- 转换照值的类型。`X?` 照类型认出：程序自己的、标签是 `none` 和 `some` 的类型定义是另一个类型，它的值是 `Tagged`（《[和类型、case 和类型定义](sums_cn.md)》）。
- `X??` 的 `some none` 也是 `None`，和 none 分不出来。
- 文件里程序的值不能是函数值（检查错误，《[检查与警告](errors_cn.md)》）。会话里可以：`feed` 给出 `Function`，它的类型在 `Session.shown`（`"num->num"`）。在给出值的一项之后，单独写的函数名读那个值；取函数的函数可以给出它：`(def (fn_of g:_->_) g)` 之后用 `s.feed("(fn_of inc)")`。

**线程**

- 值里有 `Rc`，不跨线程：`Program`、`Session`、`Foreign` 的 Python 对象只记着它的值在做出它的线程的一张表里的位置。
- 它们的每个方法和属性，包括 `str`、`repr` 和 `==`，在别的线程里都报 `Error`，同别的线程做出的 `Foreign` 比较时也是：`a tenon.Session is used only in the thread that made it`。
- 在别的线程里丢弃它不是错误。它的值在它自己的线程下一次做出或使用这样的对象时释放；那个线程先结束时，它的内存留到进程结束。
- `Function` 和 `Tagged` 可以交给任何线程；`Tagged` 带着的 `Foreign` 仍只在它自己的线程里用。
- `output=` 的可调用对象不能用它正为之写输出的那个会话：`RuntimeError`，`the session is running an item, whose output cannot use it`。
- 每个线程的程序有自己的全局变量的值（《[宿主怎样登记](host_cn.md)》 第 7 节）。

</details>

<a id="session"></a>
## 4. `Session`

`Session` 是 `tenon_lang::Session`（《[交互式会话](repl_cn.md)》 第 1 节）的 Python 接口，装着模块的库。

| 方法 | 给出 |
|---|---|
| `feed(text, output=None)` | 把 `text` 的项作为下一项读入、检查、执行，给出它的语句给出的值（第 3 节）；定义、导入、赋值给出 `None`。出错时 `Error`，会话回到这一项之前；`output` 同 `run` 的（第 2 节），只管这一次 |
| `load(module, output=None)` | 同 `:load`：`feed` 一个 `(import MODULE)`，读过的文件再读一遍 |
| `warnings`、`shown` | 上一次 `feed`、`load` 的警告（不含交互时没有意义的两种）和值照类型的 `show` 写出的文本（文本加引号，函数值是它的类型；没有值时 `None`）；出错后是空列表和 `None` |
| `type_of(expr)` | 同 `:t`，类型的文本 |
| `info(name)` | 同 `:i` |
| `browse(module=None)` | 同 `:browse` |
| `show()` | 同 `:show` |
| `history` | 读入成功的项，同 `:save` 写出的 |
| `complete(prefix)` | 以 `prefix` 开头、程序看得见的名字，也有字段（`.FIELD`），排好序 |

<a id="host-module"></a>
## 5. 宿主的模块

宿主编自己的扩展模块，装上宿主的库，再加宿主自己的函数。

**crate**

- 一个 `crate-type = ["cdylib"]` 的 crate，依赖 `tenon-py`（`default-features = false`）、`tenon-lang`、`tenon-std`、宿主的库和 `pyo3` 0.30；要一个模块用于 Python 3.9 以后的各版本，就打开它的 `abi3-py39`（第 6 节写出这些 feature）。
- 它的 `#[pymodule]` 是一个 Rust 模块（pyo3 的声明式写法，类型存根要它）：用 `#[pymodule_export] use` 从 `tenon_py` 导出第 2 节的名字（程序可能导入 `std.sys` 时包括 `use_sys`），在 `#[pymodule_init]` 里调 `tenon_py::init(libs)`，再定义宿主自己的函数。
- `libs` 给出要装的全部库，按次序（`install`，《[宿主怎样登记](host_cn.md#install)》 第 5 节）。程序用 std 时 `tenon_std::library()` 放在第一个。
- 宿主自己的函数报错用 `tenon_py::Error::new_err(msg)`，Python 里是模块的 `Error`。
- 只用 Rust 库、宿主不写 Rust 时，`tenonc python` 生成整个 crate（《[用 Rust 库：tenonc](tenonc_cn.md#tenonc-python)》 第 6.3 节）。

```rust
/// The module toy: Tenon with the library toy.
#[pymodule]
#[pyo3(name = "toy")]
mod toy_module {
    use pyo3::prelude::*;

    #[pymodule_export]
    use tenon_py::{Error, Foreign, Function, Program, Session, Tagged, check, run};

    #[pymodule_init]
    fn init() {
        tenon_py::init(|| vec![tenon_std::library(), toy::library()]);
    }

    /// How often the memo was hit.
    #[pyfunction]
    fn memo_hits() -> u64 {
        toy::memo_hits()
    }
}
```

<details>
<summary>细节</summary>

**`tenon_py::init`**

- 模块 `tenon` 给的 `libs` 只有 `tenon_std::library()` 一个。
- `init(libs)` 定下库；第一个程序或会话装上 `libs()` 给出的库（`tenon_lang::install`），那时失败是 `Error`；调用过 `use_sys` 时在它们之后装上 `tenon_std::sys::library()`。
- `Session()` 用 `libs()` 再给的库开始会话。
- 不导出 `use_sys` 的模块从不加上 `sys`。总要有 `sys` 的宿主把它写进 `libs`，这时它的程序没有参数。
- 类和 `Error` 的 `__module__` 都是 `tenon`。
- Rust 模块的文档注释是 Python 模块的 `__doc__`。

**`default-features = false`**

- 宿主的 crate 依赖 `tenon-py` 时写 `default-features = false`。
- 默认的 feature `module` 是模块 `tenon` 自己的 `#[pymodule]`。开着时它的 `PyInit_tenon` 也从宿主的扩展模块导出（Windows 的导出表里看得见）。
- 宿主的模块也叫 `tenon` 时两个符号冲突。

**限制**

- 第一版不能用 Python 函数实现 `extern`。

</details>

<a id="stubs"></a>
## 6. 类型存根

模块的类型存根 `NAME.pyi` 放在它的 `pyproject.toml` 旁边，给编辑器和类型检查器它的名字、类型和说明；maturin 把它和 `py.typed` 一起放进 wheel。

它由 `maturin generate-stubs` 从 Rust 代码写出，用的是 pyo3 的 `experimental-inspect`：

| 命令 | 做什么 |
|---|---|
| `UPDATE_GOLDEN=1 python -I scripts/py-tests.py` | 写出 `tenon-py/tenon.pyi`；不写 `UPDATE_GOLDEN=1` 时，这个文件不是模块的存根就失败 |
| `maturin generate-stubs -m MANIFEST --no-default-features -F stubs -o DIR` | 把宿主的模块 `NAME` 的存根写到 `DIR/NAME/__init__.pyi`；再复制成 `NAME.pyi` |

宿主的 crate 为此写这些 feature，`tenonc python` 写出的 crate 也有：

```toml
[dependencies]
pyo3 = "0.30"

[features]
default = ["abi3"]
abi3 = ["pyo3/abi3-py39"]
stubs = ["tenon-py/stubs"]
```

- `tenon-py` 的 feature `stubs` 把 `Error` 写成 pyo3 会放进存根的类。Python 3.12 以前的 `abi3` 编不了它，所以生成存根时不开 `abi3`；为此编出的模块不拿来运行。
- 要第 5 节的声明式 `#[pymodule]`；由函数做出的模块没有存根。它的 `#[pymodule_init]` 不带模块参数：带了，pyo3 就把模块标为不完整（`def __getattr__(name: str) -> Incomplete`）。
- 宿主自己用 `create_exception!` 做的异常不在存根里。
- maturin 的 `strip` 去掉 pyo3 要读的符号（Linux 上），`generate-stubs` 就找不到模块；改用 Cargo release profile 的 `strip`，这个仓库对 `tenon-py` 就这样做。
- `scripts/py-tests.py` 在它的 virtualenv 里装固定的一个 maturin 版本，因为别的版本写出的存根可能不同。
