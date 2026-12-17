// A worker that runs Tenon (tenon-worker.js at `url`). ask(kind, text) gives a promise of the
// worker's reply; stop() ends the worker, the replies awaited being {stopped: true}, and starts
// another, as a failed WebAssembly does with the replies {trap}.
function TenonRunner(url) {
  this.url = url;
  this.waiting = {};
  this.next = 0;
  this.start();
}

TenonRunner.prototype.start = function () {
  var runner = this;
  this.worker = new Worker(this.url);
  this.worker.onmessage = function (e) {
    var m = e.data;
    if (m.trap !== undefined) return runner.end(m);
    var reply = runner.waiting[m.id];
    delete runner.waiting[m.id];
    if (reply) reply(m);
  };
  this.worker.onerror = function (e) {
    e.preventDefault();
    runner.end({ trap: e.message || "the worker failed" });
  };
};

TenonRunner.prototype.ask = function (kind, text) {
  var runner = this, id = this.next++;
  return new Promise(function (reply) {
    runner.waiting[id] = reply;
    runner.worker.postMessage({ id: id, kind: kind, text: text });
  });
};

TenonRunner.prototype.end = function (m) {
  this.worker.terminate();
  var waiting = this.waiting;
  this.waiting = {};
  this.start();
  for (var id in waiting) waiting[id](m);
};

TenonRunner.prototype.stop = function () {
  this.end({ stopped: true });
};
