// Tenon with std, run from JavaScript through WebAssembly (tenon.wasm beside this file).

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const node = typeof process === "object" && process !== null && !!process.versions?.node;

/** The WebAssembly failed (a trap): a panic, with its message, or a stack overflow. */
export class TenonError extends Error {
  constructor(message, options) {
    super(message, options);
    this.name = "TenonError";
  }
}

/** A call of a worker ended by `stop` or `terminate`. */
export class TenonStopped extends Error {
  constructor(message = "stopped", options) {
    super(message, options);
    this.name = "TenonStopped";
  }
}

async function compile(source) {
  if (source instanceof WebAssembly.Module) return source;
  if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) return WebAssembly.compile(source);
  let where = source ?? new URL("./tenon.wasm", import.meta.url);
  if (node) {
    const path = typeof where === "string" && !/^[a-z][a-z0-9+.-]+:/i.test(where);
    if (path || new URL(where).protocol === "file:") {
      const fs = await import(/* webpackIgnore: true */ /* @vite-ignore */ "node:fs/promises");
      return WebAssembly.compile(await fs.readFile(path ? where : new URL(where)));
    }
  }
  const r = await fetch(where);
  if (!r.ok) throw new Error(`cannot load ${where}: ${r.status} ${r.statusText}`);
  return WebAssembly.compile(await r.arrayBuffer());
}

function give(x, text) {
  if (typeof text !== "string") throw new TypeError("the text must be a string");
  const bytes = encoder.encode(text);
  const at = x.input(bytes.length);
  new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
}

function taken(x) {
  return decoder.decode(new Uint8Array(x.memory.buffer, x.output_ptr(), x.output_len()));
}

/** Tenon in this thread; `load` makes one. */
class Tenon {
  #module;
  #exports;
  #generation = 1;

  constructor(module, exports) {
    this.#module = module;
    this.#exports = exports;
  }

  // A trapped instance keeps no usable state, so the next call starts a new one.
  #call(f) {
    if (!this.#exports) {
      this.#exports = new WebAssembly.Instance(this.#module, {}).exports;
      this.#generation++;
    }
    const x = this.#exports;
    try {
      return f(x);
    } catch (e) {
      let message = "";
      try {
        x.panic_message();
        message = taken(x);
      } catch {}
      this.#exports = null;
      throw new TenonError(message || String(e?.message ?? e), { cause: e });
    }
  }

  /** What `tenon FILE` writes for the program `text`: warnings, printed lines, then the value or the error. */
  run(text) {
    if (typeof text !== "string") throw new TypeError("the text must be a string");
    return this.#call((x) => {
      give(x, text);
      x.run();
      return taken(x);
    });
  }

  /**
   * The block `text` fed a line at a time to a new session after the lines of `setup`, as the
   * documents' site runs a block: what the setup wrote, and each item of the block with its lines
   * (first, end not included, counted from 0) and what it wrote.
   */
  session(setup, text) {
    if (typeof setup !== "string" || typeof text !== "string") throw new TypeError("the texts must be strings");
    const records = this.#call((x) => {
      give(x, setup + "\0" + text);
      x.session();
      return taken(x);
    }).split("\0");
    return {
      setup: records[0],
      items: records.slice(1).map((r) => {
        const nl = r.indexOf("\n");
        const [first, end] = r.slice(0, nl).split(" ").map(Number);
        return { lines: [first, end], text: r.slice(nl + 1) };
      }),
    };
  }

  /** A new session of `tenon repl`; several may be open at once. */
  repl() {
    const generation = () => this.#generation;
    const [id, made] = this.#call((x) => {
      const id = x.repl_new();
      if (!id) return [0, taken(x)];
      x.repl_prompt(id);
      return [id, generation()];
    });
    if (!id) throw new Error(made.trim());
    let prompt = "> ";
    let open = true;
    const check = () => {
      if (!open) throw new Error("the session is closed");
      if (made !== this.#generation || !this.#exports) {
        open = false;
        throw new Error("the session is gone: the WebAssembly failed since it started");
      }
    };
    const call = this.#call.bind(this);
    return new Repl({
      prompt: () => prompt,
      line(text) {
        if (typeof text !== "string") throw new TypeError("the line must be a string");
        check();
        return call((x) => {
          give(x, text);
          x.repl_line(id);
          const out = taken(x);
          x.repl_prompt(id);
          prompt = taken(x);
          return out;
        });
      },
      close: () => {
        if (!open) return;
        const live = made === this.#generation && this.#exports;
        open = false;
        if (live) call((x) => x.repl_free(id));
      },
    });
  }
}

/** A session of `tenon repl`, fed a line at a time. */
class Repl {
  #of;

  constructor(of) {
    this.#of = of;
  }

  /** The prompt of the next line: "> ", or the continuation prompt inside an unfinished item. */
  get prompt() {
    return this.#of.prompt();
  }

  /** What `tenon repl` writes after the line `text` (without its line end). */
  line(text) {
    return this.#of.line(text);
  }

  /** Ends the session; a line after it is an error. */
  close() {
    this.#of.close();
  }
}

/**
 * Loads Tenon in this thread. `source` is tenon.wasm as a URL, a path (Node), bytes or a
 * WebAssembly.Module; by default the file beside this module.
 */
export async function load(source) {
  const module = await compile(source);
  const instance = await WebAssembly.instantiate(module, {});
  return new Tenon(module, instance.exports);
}

/** Loads Tenon in a Web Worker (browser) or a worker thread (Node); `source` as for `load`. */
export async function loadWorker(source) {
  // A relative URL would be read against worker.js, not the page.
  if (!node && typeof source === "string") source = new URL(source, globalThis.location?.href).href;
  return TenonWorker.start(source instanceof URL ? source.href : source);
}

class TenonWorker {
  #source;
  #worker = null;
  #ready = null;
  #waiting = new Map();
  #next = 1;
  #generation = 0;
  #ended = false;

  constructor(source) {
    this.#source = source;
    this.#start();
  }

  static async start(source) {
    const w = new TenonWorker(source);
    await w.#ready;
    return w;
  }

  #start() {
    const generation = ++this.#generation;
    let loaded, failed;
    this.#ready = new Promise((ok, no) => {
      loaded = ok;
      failed = no;
    });
    this.#ready.catch(() => {});
    let up = false;
    const url = new URL("./worker.js", import.meta.url);
    const made = node
      ? import(/* webpackIgnore: true */ /* @vite-ignore */ "node:worker_threads").then(({ Worker }) => new Worker(url))
      : Promise.resolve(new Worker(url, { type: "module" }));
    this.#worker = made;
    const fail = (why) => {
      if (generation !== this.#generation) return;
      if (!up) {
        failed(new Error(`cannot start the worker: ${why}`));
        return;
      }
      this.#end(new TenonError(why), true);
    };
    const receive = (m) => {
      if (generation !== this.#generation) return;
      if (m.up) {
        made.then((w) => w.postMessage({ load: this.#source }));
      } else if (m.loaded !== undefined) {
        if (m.loaded) {
          up = true;
          loaded();
        } else failed(new Error(m.error));
        this.#hold();
      } else {
        const p = this.#waiting.get(m.id);
        this.#waiting.delete(m.id);
        this.#hold();
        if (!p) return;
        if (m.error) p.no(m.error.name === "TenonError" ? new TenonError(m.error.message) : new Error(m.error.message));
        else p.ok(m.value);
      }
    };
    made.then(
      (w) => {
        if (node) {
          w.on("message", receive);
          w.on("error", (e) => fail(String(e?.message ?? e)));
          w.on("exit", () => fail("the worker exited"));
        } else {
          w.onmessage = (e) => receive(e.data);
          w.onerror = (e) => {
            e.preventDefault();
            fail(e.message || "the worker failed");
          };
        }
      },
      (e) => failed(e),
    );
  }

  // In Node a worker with nothing to do does not keep the process running.
  #hold() {
    if (!node) return;
    const busy = this.#waiting.size > 0;
    this.#worker.then((w) => (busy ? w.ref() : w.unref()), () => {});
  }

  #end(why, restart) {
    this.#generation++;
    this.#worker.then((w) => w.terminate(), () => {});
    const waiting = this.#waiting;
    this.#waiting = new Map();
    for (const p of waiting.values()) p.no(why);
    if (restart) this.#start();
  }

  #ask(op, args, generation) {
    if (this.#ended) return Promise.reject(new Error("the worker is terminated"));
    if (generation !== undefined && generation !== this.#generation) return Promise.reject(new Error("the session is gone: the worker was stopped since it started"));
    const id = this.#next++;
    const asked = this.#generation;
    const reply = new Promise((ok, no) => this.#waiting.set(id, { ok, no }));
    this.#hold();
    this.#ready.then(
      () => {
        if (asked === this.#generation && this.#waiting.has(id)) this.#worker.then((w) => w.postMessage({ id, op, args }));
      },
      (e) => {
        const p = this.#waiting.get(id);
        if (!p || asked !== this.#generation) return;
        this.#waiting.delete(id);
        this.#hold();
        p.no(e);
      },
    );
    return reply;
  }

  /** As `run` of `load`. */
  run(text) {
    return this.#ask("run", [text]);
  }

  /** As `session` of `load`. */
  session(setup, text) {
    return this.#ask("session", [setup, text]);
  }

  /** A new session of `tenon repl` in the worker. */
  async repl() {
    const { id, prompt } = await this.#ask("repl", []);
    const generation = this.#generation;
    let now = prompt;
    let open = true;
    const ask = (op, args) => this.#ask(op, args, generation);
    return new WorkerRepl({
      prompt: () => now,
      line: async (text) => {
        if (!open) throw new Error("the session is closed");
        const r = await ask("line", [id, text]);
        now = r.prompt;
        return r.text;
      },
      close: async () => {
        if (!open) return;
        open = false;
        if (generation === this.#generation && !this.#ended) await ask("close", [id]);
      },
    });
  }

  /** Ends the worker at once: pending calls reject with TenonStopped, its sessions are gone, and a new worker starts for later calls. */
  stop() {
    if (this.#ended) return;
    this.#end(new TenonStopped(), true);
  }

  /** Ends the worker for good: pending calls reject with TenonStopped, later calls are errors. */
  terminate() {
    if (this.#ended) return;
    this.#ended = true;
    this.#end(new TenonStopped(), false);
  }
}

/** A session of `tenon repl` in a worker; as `repl` of `load`, with promises. */
class WorkerRepl {
  #of;

  constructor(of) {
    this.#of = of;
  }

  get prompt() {
    return this.#of.prompt();
  }

  line(text) {
    return this.#of.line(text);
  }

  close() {
    return this.#of.close();
  }
}
