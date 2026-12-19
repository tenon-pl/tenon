# Tenon in JavaScript

The npm package `tenon-lang` runs Tenon with std in a browser or in Node, through WebAssembly.

See also: [Interactive sessions](repl.md); [Programs](program.md#command) for the command `tenon`; [Python bindings](python.md).

- It is the crate `tenon-web` built for WebAssembly, with a small ES module around it; the documents' site runs its code blocks and its REPL page with it.
- It runs a program as `tenon FILE` does (`run`) and sessions of `tenon repl` (`repl`), in the calling thread (`load`) or in a worker (`loadWorker`).

<a id="install"></a>
## 1. Installing and building

```text
npm install tenon-lang
```

- The package's name is `tenon-lang` (the name `tenon` on npm is another project's). Its version is the version of the workspace.
- It has no dependencies and needs no build step: an ES module `index.js`, its types `index.d.ts`, the worker `worker.js` and the WebAssembly `tenon.wasm`. It needs Node 18 or later, or a browser with WebAssembly and module workers.
- By default it loads `tenon.wasm` from beside `index.js` (`new URL("./tenon.wasm", import.meta.url)`); a bundler has to copy that file with the module, or the page passes where it is (section 2).

| Command | Does |
|---|---|
| `python -I scripts/npm-package.py [OUT] [--wasm WASM]` | builds the WebAssembly (`cargo build --profile web --target wasm32-unknown-unknown -p tenon-web`) unless `--wasm` gives it, and assembles the package in `OUT` (default `target/npm`) |
| `npm pack target/npm` | makes the tarball |
| `node --test tenon-web/tests/package.test.mjs` | tests the assembled package (`TENON_NPM=OUT` for another directory) |

<a id="api"></a>
## 2. The API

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

- Compiles and instantiates `tenon.wasm` in the calling thread and gives a `Tenon`.
- `source` is where `tenon.wasm` is: a URL or a URL string (fetched), a path (Node), its bytes (`ArrayBuffer`, typed array) or a `WebAssembly.Module`. Left out, it is the file beside `index.js`.

**A `Tenon`**

| Member | Gives |
|---|---|
| `run(text)` | what `tenon FILE` writes for the program `text`, stderr and stdout together in the order written: its warnings, what it prints, then its value or its error |
| `repl()` | a new session of `tenon repl` (`Repl`); several may be open at once, each with its own definitions |
| `session(setup, text)` | the block `text` fed a line at a time to a new session after the lines of `setup`, as the documents' site runs a block: `{setup, items}`, what the setup wrote and, for each item of the block, `{lines: [first, end], text}`, its lines (counted from 0, the end not included) and what it wrote |

- A program's error is text in what `run` gives, as `tenon` writes it, not a JavaScript error: `<source>:1:4: expected an expression, found the end`. The text `run` is given is named `<source>`, and each item a session reads `<repl>`, as in `tenon repl` ([Checks and warnings](errors.md#positions) section 0).

**A `Repl`**

| Member | Gives |
|---|---|
| `prompt` | the prompt of the next line: `"> "`, or `"  .. "` inside an item not finished yet ([Interactive sessions](repl.md#input)) |
| `line(text)` | what `tenon repl` writes after the line `text` (without its line end): what the item prints, its warnings and errors, then its value or the output of a command |
| `close()` | ends the session and frees it; `line` after it throws an `Error` |

<a id="worker"></a>
**`loadWorker(source)`**

- Does what `load` does in a Web Worker (browser) or a worker thread (Node), so a long run does not hold up the page or the event loop and can be stopped. `source` is as for `load`; the worker reads it, a relative URL taken against the page.
- It gives a `TenonWorker`: `run`, `repl` and `session` as above, but each gives a promise; the sessions' `line` and `close` give promises too, and `prompt` is the prompt after the last line answered.
- Calls are answered one at a time, in the order made.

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

| Member | Does |
|---|---|
| `stop()` | ends the worker at once: every call not answered yet rejects with `TenonStopped`, the worker's sessions are gone, and a new worker starts for later calls |
| `terminate()` | ends the worker for good: calls not answered yet reject with `TenonStopped`, later calls reject with an `Error` |

- In Node a worker waiting for no call does not keep the process running.

<a id="errors"></a>
**Errors**

| Error | When |
|---|---|
| `TenonError` | the WebAssembly failed (a trap): a panic, with the panic's message, or a stack overflow (section 3) |
| `TenonStopped` | a worker's call was ended by `stop` or `terminate` |
| `Error` | a session used after `close`, or gone after a `TenonError` or `stop`; a worker used after `terminate`; `tenon.wasm` not found; `TypeError` for a text that is not a string |

- A trapped instance cannot be used again: after a `TenonError`, the next call of that `Tenon` (or worker) starts a new instance. Sessions open before it are gone: their `line` throws.

<a id="differences"></a>
## 3. What differs from the command `tenon`

- Only std is installed; a program cannot read files: `(import NAME)` finds only std's modules, and the error says there is no file `NAME.tn`. The module `std.sys` (files, standard input, arguments) is not there either: `import std.sys: this host does not provide the module std.sys (files, standard input and arguments)`.
- The program `run` is given has no file: the positions of its errors are written `<source>:LINE:COL`, not with the file's path.
- A session refuses the commands that use files, time items or end the session (`:load`, `:reload`, `:save`, `:replay`, `:set time`, `:q`): the line writes `:save is not available here; tenon repl has it`. The other commands answer as in `tenon repl` ([Interactive sessions](repl.md#commands)).
- The deepest nesting of calls is 500, not the default 2000 ([Function definitions](functions.md#redefinition-recursion)): past it, the run ends with the language's error `recursion deeper than 500 calls in NAME, the run's limit`. A browser or Node gives WebAssembly a stack of about a megabyte, which about 1000 nested calls fill; a self tail call adds no level.
- Recursion the depth limit does not count, such as reading an expression nested thousands of levels deep, can still fill the stack: the call then throws `TenonError` (`Maximum call stack size exceeded` or the like).
- `load` runs in the calling thread: in a page, a long run holds up the page until it ends, and it cannot be stopped. `loadWorker` runs in another thread and can be stopped; values cross between the threads as text.
- Text goes in and out as JavaScript strings; the WebAssembly reads and writes UTF-8.
