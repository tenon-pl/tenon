// The npm package as assembled by scripts/npm-package.py (target/npm, or TENON_NPM):
// node --test tenon-web/tests/package.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";

const dir = path.resolve(process.env.TENON_NPM ?? new URL("../../target/npm", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"));
const { load, loadWorker, TenonError, TenonStopped } = await import(pathToFileURL(path.join(dir, "index.js")).href);

const DOWN = "(def (down n:num) (if (n < 1) 0 (1 + (down (n - 1))) n))\n";
const LONG = "(def (count n:num k:num) (if (n == 0) k (count (n - 1) (k + 1)) n))\n(count 1000000000000 0)";
const DEEP = "(".repeat(100000) + "1" + ")".repeat(100000);

test("a run writes warnings, output and the value or error as tenon does", async () => {
  const t = await load();
  assert.equal(t.run('(print "hi" 1)\n6 * 7'), "hi 1\n42\n");
  assert.equal(t.run("x = 3"), "warning: x is defined and never read\n");
  assert.equal(t.run("1 +"), "<source>:1:4: error: expected an expression, found the end\n");
  assert.equal(t.run("(import geometry)"), "<source>:1:1: error: import geometry: no source is registered as geometry, and there is no file geometry.tn\n");
  assert.equal(t.run('(print "é√")\n"日本"'), "é√\n日本\n");
});

test("numbers are written with their sign, in their type's range", async () => {
  const t = await load();
  assert.equal(t.run("(print (3 - 5) (9223372036854775807 + 1) (-9223372036854775808))"), "-2 -9223372036854775808 -9223372036854775808\n");
  assert.equal(t.run("(18446744073709551615u64, -1u64, 0xffffffffffffffff)"), "(18446744073709551615, 18446744073709551615, -1)\n");
  assert.equal(t.run("(index 4294967296 [1])"), "none\n");
  assert.equal(t.run("9223372036854775808"), "<source>:1:1: error: 9223372036854775808: number too large; num literals are at most 9223372036854775807\n");
  assert.equal(t.run("7 / 0"), "<source>:1:1: error: 7 / 0: / takes no literal 0 as its divisor\n");
});

test("load takes a path, a URL, bytes or a module", async () => {
  const file = path.join(dir, "tenon.wasm");
  const bytes = await readFile(file);
  for (const source of [file, pathToFileURL(file), pathToFileURL(file).href, bytes, bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.length), await WebAssembly.compile(bytes)]) {
    assert.equal((await load(source)).run("1 + 2"), "3\n");
  }
  await assert.rejects(load(path.join(dir, "nothing.wasm")));
});

test("deep recursion ends with the language's depth error", async () => {
  const t = await load();
  assert.equal(t.run(`${DOWN}(down 490)`), "490\n");
  assert.equal(t.run(`${DOWN}(down 510)`), "<source>:1:38: error: recursion deeper than 500 calls in down, the run's limit\n");
});

test("a session replies as tenon repl does, with the continuation prompt", async () => {
  const t = await load();
  const s = t.repl();
  assert.equal(s.prompt, "> ");
  assert.equal(s.line("(def (dbl n:num)"), "");
  assert.equal(s.prompt, "  .. ");
  assert.equal(s.line("  n * 2)"), "");
  assert.equal(s.prompt, "> ");
  assert.equal(s.line('(print "x")'), "x\n");
  assert.equal(s.line("(dbl 21)"), "42\n");
  assert.equal(s.line('"日本"'), '"日本"\n');
  assert.equal(s.line(":t dbl"), "num->num\n");
  assert.equal(s.line("nosuch"), "<repl>:1:1: error: unknown name nosuch\n");
  assert.equal(s.line(":save f.txt"), "error: :save is not available here; tenon repl has it\n");
  s.close();
  s.close();
  assert.throws(() => s.line("1"), /closed/);
});

test("sessions open at once are kept apart", async () => {
  const t = await load();
  const a = t.repl();
  const b = t.repl();
  a.line("x = 1");
  b.line("x = 2");
  a.line("(def (f n:num)");
  assert.equal(a.prompt, "  .. ");
  assert.equal(b.prompt, "> ");
  assert.equal(b.line("x"), "2\n");
  a.line("n + x)");
  assert.equal(a.line("(f 10)"), "11\n");
  assert.equal(b.line("(f 10)"), "<repl>:1:2: error: unknown name f\n");
  a.close();
  assert.equal(b.line("x + 1"), "3\n");
  assert.equal(t.run("x"), "<source>:1:1: error: unknown name x\n");
});

test("a trap is a TenonError, and the next call starts a new instance", async () => {
  const t = await load();
  const s = t.repl();
  s.line("x = 1");
  assert.throws(() => t.run(DEEP), (e) => e instanceof TenonError && /call stack/.test(e.message));
  assert.equal(t.run("1 + 2"), "3\n");
  assert.throws(() => s.line("x"), /gone/);
  const r = t.repl();
  r.line("y = 5");
  assert.throws(() => r.line(DEEP), TenonError);
  assert.throws(() => r.line("y"), /gone/);
  r.close();
});

// A module with the exports index.js uses, whose `run` traps after a panic "boom".
function panicking() {
  const leb = (n) => {
    const out = [];
    do {
      let b = n & 0x7f;
      n >>>= 7;
      if (n) b |= 0x80;
      out.push(b);
    } while (n);
    return out;
  };
  const vec = (items) => [...leb(items.length), ...items.flat()];
  const name = (s) => vec([...new TextEncoder().encode(s)].map((b) => [b]));
  const section = (id, body) => [id, ...leb(body.length), ...body];
  const body = (code) => [...leb(code.length + 1), 0, ...code];
  const exports = [["memory", 2, 0], ["input", 0, 0], ["output_ptr", 0, 1], ["output_len", 0, 2], ["run", 0, 3], ["panic_message", 0, 4]];
  return new WebAssembly.Module(new Uint8Array([
    0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
    ...section(1, vec([[0x60, 0, 0], [0x60, 1, 0x7f, 1, 0x7f], [0x60, 0, 1, 0x7f]])),
    ...section(3, vec([[1], [2], [2], [0], [0]])),
    ...section(5, [1, 0, 1]),
    ...section(6, [1, 0x7f, 1, 0x41, 0, 0x0b]),
    ...section(7, vec(exports.map(([n, kind, i]) => [...name(n), kind, i]))),
    ...section(10, vec([body([0x41, 0x80, 0x08, 0x0b]), body([0x41, 0, 0x0b]), body([0x23, 0, 0x0b]), body([0, 0x0b]), body([0x41, 4, 0x24, 0, 0x0b])])),
    ...section(11, [1, 0, 0x41, 0, 0x0b, ...name("boom")]),
  ]));
}

test("a TenonError has the message of the panic that trapped", async () => {
  const t = await load(panicking());
  assert.throws(() => t.run("1"), (e) => e instanceof TenonError && e.message === "boom");
  assert.throws(() => t.run("1"), (e) => e instanceof TenonError && e.message === "boom");
});

test("a worker runs programs and sessions", async () => {
  const w = await loadWorker();
  try {
    assert.equal(await w.run('(print "hi" 1)\n6 * 7'), "hi 1\n42\n");
    assert.equal(await w.run(`${DOWN}(down 510)`), "<source>:1:38: error: recursion deeper than 500 calls in down, the run's limit\n");
    const s = await w.repl();
    assert.equal(await s.line("(def (dbl n:num)"), "");
    assert.equal(s.prompt, "  .. ");
    assert.equal(await s.line("  n * 2)"), "");
    assert.equal(s.prompt, "> ");
    assert.equal(await s.line("(dbl 21)"), "42\n");
    const b = await w.repl();
    assert.equal(await b.line("(dbl 21)"), "<repl>:1:2: error: unknown name dbl\n");
    const run = await w.session("(def (dbl n:num) n * 2)\n", "x = 4\n# nothing\n(dbl x)\n");
    assert.deepEqual(run, { setup: "", items: [{ lines: [0, 1], text: "" }, { lines: [2, 3], text: "8\n" }] });
    await assert.rejects(w.run(DEEP), TenonError);
    await assert.rejects(s.line("1"), /gone/);
    assert.equal(await w.run("1 + 2"), "3\n");
    await b.close();
    await assert.rejects(b.line("1"), /closed/);
  } finally {
    w.terminate();
  }
});

test("stop ends a long run, and the worker starts again", async () => {
  const w = await loadWorker();
  try {
    const s = await w.repl();
    await s.line("x = 1");
    const long = w.run(LONG);
    const queued = w.run("1");
    setTimeout(() => w.stop(), 300);
    await assert.rejects(long, TenonStopped);
    await assert.rejects(queued, TenonStopped);
    await assert.rejects(s.line("x"), /gone/);
    assert.equal(await w.run("1 + 2"), "3\n");
  } finally {
    w.terminate();
  }
  await assert.rejects(w.run("1"), /terminated/);
});

test("calls made while the worker starts again wait for it", async () => {
  const w = await loadWorker();
  try {
    w.stop();
    const first = w.run("1");
    w.stop();
    await assert.rejects(first, TenonStopped);
    const [a, b] = await Promise.all([w.run("1 + 1"), w.run("2 + 2")]);
    assert.equal(a + b, "2\n4\n");
  } finally {
    w.terminate();
  }
});

test("terminate ends pending calls", async () => {
  const w = await loadWorker();
  const long = w.run(LONG);
  setTimeout(() => w.terminate(), 300);
  await assert.rejects(long, TenonStopped);
});
