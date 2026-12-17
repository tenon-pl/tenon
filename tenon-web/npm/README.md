# tenon-lang

[Tenon](https://github.com/tenon-pl/tenon), a functional language, with its std, run in a browser or in Node through WebAssembly. No dependencies, no build step.

```text
npm install tenon-lang
```

```js
import { load, loadWorker } from "tenon-lang";

const tenon = await load();          // tenon.wasm beside index.js, or load(url | path | bytes | WebAssembly.Module)
tenon.run('(print "hi")\n6 * 7');   // "hi\n42\n": what `tenon FILE` writes

const s = tenon.repl();              // a `tenon repl` session; several may be open at once
s.line("(def (dbl n:num)");          // ""
s.prompt;                            // "  .. ": the item goes on
s.line("  n * 2)");                  // ""
s.line("(dbl 21)");                  // "42\n"
s.close();

const w = await loadWorker();        // the same in a Web Worker or a Node worker thread, with promises
await w.run("1 + 2");                // "3\n"
const r = await w.repl();
await r.line("x = 5");
w.stop();                            // ends the calls not answered yet (TenonStopped); a new worker answers later calls
w.terminate();                       // ends the worker for good
```

- A program's errors and warnings are text in what `run` and `line` give, as the command `tenon` writes them.
- `TenonError`: the WebAssembly failed (a panic, with its message, or a stack overflow); the next call starts a new instance, and sessions open before it are gone.
- What differs from the command `tenon`: only std, no files; a session refuses `:load`, `:reload`, `:save`, `:replay`, `:set time` and `:q`; calls nest at most 500 deep.

The full description: [Tenon in JavaScript](https://github.com/tenon-pl/tenon/blob/master/docs/web.md). License: MIT OR Apache-2.0.
