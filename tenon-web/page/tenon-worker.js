// Runs Tenon in a Web Worker with tenon.wasm, which lies beside this file. The page posts
// {id, kind, text}, kind one of "run", "session" (a block run in a new session after its setup:
// the setup, a NUL, the block), "start" (a new session) and "line" (a line of the session); it
// gets {id, text} back, with the prompt for "start" and "line", or {id, trap} where the
// WebAssembly failed: the worker is then done with and the page starts another.
"use strict";

var tenon = null;
var ready = fetch(new URL("tenon.wasm", self.location.href))
  .then(function (r) {
    if (!r.ok) throw new Error(r.status + " " + r.statusText);
    return r.arrayBuffer();
  })
  .then(function (bytes) { return WebAssembly.instantiate(bytes, {}); })
  .then(function (r) { tenon = r.instance.exports; });

var encoder = new TextEncoder();
var decoder = new TextDecoder();

function give(text) {
  var bytes = encoder.encode(text);
  var at = tenon.input(bytes.length);
  new Uint8Array(tenon.memory.buffer, at, bytes.length).set(bytes);
}

function taken() {
  return decoder.decode(new Uint8Array(tenon.memory.buffer, tenon.output_ptr(), tenon.output_len()));
}

function answer(m) {
  if (m.kind === "run") {
    give(m.text);
    tenon.run();
    return { id: m.id, text: taken() };
  }
  if (m.kind === "session") {
    give(m.text);
    tenon.session();
    return { id: m.id, text: taken() };
  }
  if (m.kind === "start") tenon.repl_start();
  else {
    give(m.text);
    tenon.repl_line();
  }
  var text = taken();
  tenon.repl_prompt();
  return { id: m.id, text: text, prompt: taken() };
}

self.onmessage = function (e) {
  var m = e.data;
  ready.then(function () {
    var reply;
    try {
      reply = answer(m);
    } catch (err) {
      var why = String(err);
      try {
        tenon.panic_message();
        why = taken() || why;
      } catch (_) {}
      reply = { id: m.id, trap: why };
    }
    self.postMessage(reply);
  }, function (err) {
    self.postMessage({ id: m.id, trap: "cannot load tenon.wasm: " + err });
  });
};
