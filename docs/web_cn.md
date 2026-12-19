# 在 JavaScript 里用 Tenon

npm 包 `tenon-lang` 经 WebAssembly 在浏览器或 Node 里运行带 std 的 Tenon。

另见：《[交互式会话](repl_cn.md)》；命令 `tenon` 见《[程序](program_cn.md#command)》；《[Python 绑定](python_cn.md)》。

- 它是编成 WebAssembly 的 crate `tenon-web`，外面包一个小的 ES 模块；文档网站用它运行代码块和 REPL 页。
- 它像 `tenon FILE` 那样运行程序（`run`），运行 `tenon repl` 的会话（`repl`），在调用它的线程里（`load`）或在 worker 里（`loadWorker`）。

<a id="install"></a>
## 1. 安装和构建

```text
npm install tenon-lang
```

- 包名是 `tenon-lang`（npm 上的 `tenon` 是别的项目）。版本是 workspace 的版本。
- 它没有依赖，不用构建：ES 模块 `index.js`、它的类型 `index.d.ts`、worker `worker.js` 和 WebAssembly `tenon.wasm`。要 Node 18 或更新的版本，或有 WebAssembly 和模块 worker 的浏览器。
- 默认从 `index.js` 旁边载入 `tenon.wasm`（`new URL("./tenon.wasm", import.meta.url)`）；打包工具要把这个文件同模块一起复制，或者由页面给出它在哪里（第 2 节）。

| 命令 | 做什么 |
|---|---|
| `python -I scripts/npm-package.py [OUT] [--wasm WASM]` | 先构建 WebAssembly（`cargo build --profile web --target wasm32-unknown-unknown -p tenon-web`），`--wasm` 给出时不构建；再在 `OUT`（默认 `target/npm`）里组装包 |
| `npm pack target/npm` | 打出 tarball |
| `node --test tenon-web/tests/package.test.mjs` | 测试组装好的包（别的目录用 `TENON_NPM=OUT`） |

<a id="api"></a>
## 2. 接口

```js
import { load, loadWorker, TenonError, TenonStopped } from "tenon-lang";

const tenon = await load();
tenon.run('(print "hi")\n6 * 7');   // "hi\n42\n"

const s = tenon.repl();
s.line("(def (dbl n:num)");          // ""
s.prompt;                            // "  .. "
s.line("  n * 2)");                  // ""
s.line("(dbl 21)");                  // "42\n"
s.close();
```

**`load(source)`**

- 在调用它的线程里编译并实例化 `tenon.wasm`，给出一个 `Tenon`。
- `source` 是 `tenon.wasm` 在哪里：URL 或 URL 字符串（用 fetch 读）、路径（Node）、它的字节（`ArrayBuffer`、类型化数组）或 `WebAssembly.Module`。不给时是 `index.js` 旁边的文件。

**`Tenon`**

| 成员 | 给出 |
|---|---|
| `run(text)` | `tenon FILE` 为程序 `text` 写出的内容，stderr 和 stdout 按写出的先后合在一起：它的警告、它打印的，然后是它的值或错误 |
| `repl()` | 一个新的 `tenon repl` 会话（`Repl`）；可以同时开几个，各有各的定义 |
| `session(setup, text)` | 在一个新会话里先读 `setup` 的行，再一行一行地读块 `text`，和文档网站运行一块的方式一样：给出 `{setup, items}`，准备块写出的内容，以及块的每一项的 `{lines: [first, end], text}`，即它的行（从 0 数，不含 end）和它写出的内容 |

- 程序的错误是 `run` 给出的文字的一部分，和 `tenon` 写的一样，不是 JavaScript 的错误：`<source>:1:4: expected an expression, found the end`。`run` 拿到的文本名为 `<source>`，会话读的每一项名为 `<repl>`，和 `tenon repl` 一样（《[检查与警告](errors_cn.md#positions)》 第 0 节）。

**`Repl`**

| 成员 | 给出 |
|---|---|
| `prompt` | 下一行的提示符：`"> "`，在没写完的项里是 `"  .. "`（《[交互式会话](repl_cn.md#input)》） |
| `line(text)` | `tenon repl` 在行 `text`（不带行尾）之后写出的内容：项打印的、它的警告和错误，然后是它的值或命令的输出 |
| `close()` | 结束并释放这个会话；之后调用 `line` 抛出 `Error` |

<a id="worker"></a>
**`loadWorker(source)`**

- 在 Web Worker（浏览器）或 worker 线程（Node）里做 `load` 做的事，所以长的运行不会卡住页面或事件循环，也可以停下。`source` 和 `load` 的一样；由 worker 去读，相对的 URL 按页面的地址解析。
- 它给出一个 `TenonWorker`：`run`、`repl`、`session` 同上，但都给出 promise；会话的 `line` 和 `close` 也给出 promise，`prompt` 是已回答的最后一行之后的提示符。
- 调用按发出的先后一个一个地回答。

```js
const w = await loadWorker();
await w.run("1 + 2");                // "3\n"
const r = await w.repl();
await r.line("x = 5");
await r.line("x * 2");               // "10\n"
const long = w.run(program);
w.stop();                            // long rejects with TenonStopped
w.terminate();
```

| 成员 | 做什么 |
|---|---|
| `stop()` | 立刻结束 worker：还没回答的调用都以 `TenonStopped` 拒绝，这个 worker 的会话都没有了，之后的调用由新起的 worker 回答 |
| `terminate()` | 永久结束 worker：还没回答的调用以 `TenonStopped` 拒绝，之后的调用以 `Error` 拒绝 |

- 在 Node 里，没有调用在等的 worker 不会让进程继续运行。

<a id="errors"></a>
**错误**

| 错误 | 什么时候 |
|---|---|
| `TenonError` | WebAssembly 失败了（trap）：panic，带 panic 的消息，或栈溢出（第 3 节） |
| `TenonStopped` | worker 的调用被 `stop` 或 `terminate` 结束 |
| `Error` | 会话在 `close` 之后被使用，或在 `TenonError`、`stop` 之后已经没有了；worker 在 `terminate` 之后被使用；找不到 `tenon.wasm`；文字不是字符串时是 `TypeError` |

- trap 过的实例不能再用：一次 `TenonError` 之后，这个 `Tenon`（或 worker）的下一次调用会起一个新实例。之前开的会话都没有了：调用它们的 `line` 会抛出错误。

<a id="differences"></a>
## 3. 和命令 `tenon` 的不同

- 只装了 std；程序读不了文件：`(import NAME)` 只找得到 std 的模块，错误会说没有文件 `NAME.tn`。模块 `std.sys`（文件、标准输入、参数）也没有：`import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`。
- `run` 拿到的程序没有文件：它的错误的位置写成 `<source>:LINE:COL`，不是文件的路径。
- 会话拒绝用文件、给项计时和结束会话的命令（`:load`、`:reload`、`:save`、`:replay`、`:set time`、`:q`）：这一行写出 `:save is not available here; tenon repl has it`。别的命令和在 `tenon repl` 里一样回答（《[交互式会话](repl_cn.md#commands)》）。
- 调用最深嵌套 500 层，不是默认的 2000（《[函数定义](functions_cn.md#redefinition-recursion)》）：超过时，运行以语言的错误 `recursion deeper than 500 calls in NAME, the run's limit` 结束。浏览器和 Node 给 WebAssembly 大约 1 MB 的栈，大约 1000 层嵌套的调用就会用满；自尾调用不加层数。
- 层数限制不计的递归，比如读一个嵌套几千层的表达式，仍可能用满栈：这时调用抛出 `TenonError`（`Maximum call stack size exceeded` 之类）。
- `load` 在调用它的线程里运行：在页面里，长的运行会卡住页面直到结束，而且停不下来。`loadWorker` 在另一个线程里运行，可以停下；值在两个线程之间以文字传递。
- 文字以 JavaScript 字符串进出；WebAssembly 读写 UTF-8。
