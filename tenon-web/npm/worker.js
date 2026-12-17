// The worker of `loadWorker` in index.js. It says {up} once it listens, loads tenon.wasm on
// {load: source} and says {loaded}, then answers {id, op, args} with {id, value} or {id, error}.
import { load } from "./index.js";

const sessions = new Map();
let tenon = null;
let next = 1;
let say;

const ops = {
  run: (text) => tenon.run(text),
  session: (setup, text) => tenon.session(setup, text),
  repl: () => {
    const s = tenon.repl();
    const id = next++;
    sessions.set(id, s);
    return { id, prompt: s.prompt };
  },
  line: (id, text) => {
    const s = sessions.get(id);
    if (!s) throw new Error("the session is closed");
    return { text: s.line(text), prompt: s.prompt };
  },
  close: (id) => {
    sessions.get(id)?.close();
    sessions.delete(id);
  },
};

async function hear(m) {
  if ("load" in m) {
    try {
      tenon = await load(m.load);
      say({ loaded: true });
    } catch (e) {
      say({ loaded: false, error: `cannot load tenon.wasm: ${e?.message ?? e}` });
    }
    return;
  }
  try {
    say({ id: m.id, value: ops[m.op](...m.args) });
  } catch (e) {
    say({ id: m.id, error: { name: e?.name ?? "Error", message: String(e?.message ?? e) } });
  }
}

// A browser's module worker may drop messages that come before it listens, hence {up}.
if (typeof WorkerGlobalScope !== "undefined") {
  say = (m) => self.postMessage(m);
  self.onmessage = (e) => hear(e.data);
} else {
  const { parentPort } = await import(/* webpackIgnore: true */ /* @vite-ignore */ "node:worker_threads");
  say = (m) => parentPort.postMessage(m);
  parentPort.on("message", hear);
}
say({ up: true });
