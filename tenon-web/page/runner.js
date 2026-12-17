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

// Icons of Font Awesome Free 6 (CC BY 4.0), as mdBook draws its own buttons.
var TenonIcons = {
  paths: {
    play: ["0 0 384 512", "M73 39c-14.8-9.1-33.4-9.4-48.5-.9S0 62.6 0 80V432c0 17.4 9.4 33.4 24.5 41.9s33.7 8.1 48.5-.9L361 297c14.3-8.7 23-24.2 23-41s-8.7-32.2-23-41L73 39z"],
    stop: ["0 0 384 512", "M0 128C0 92.7 28.7 64 64 64H320c35.3 0 64 28.7 64 64V384c0 35.3-28.7 64-64 64H64c-35.3 0-64-28.7-64-64V128z"],
    undo: ["0 0 512 512", "M125.7 160H176c17.7 0 32 14.3 32 32s-14.3 32-32 32H48c-17.7 0-32-14.3-32-32V64c0-17.7 14.3-32 32-32s32 14.3 32 32v51.2L97.6 97.6c87.5-87.5 229.3-87.5 316.8 0s87.5 229.3 0 316.8s-229.3 87.5-316.8 0c-12.5-12.5-12.5-32.8 0-45.3s32.8-12.5 45.3 0c62.5 62.5 163.8 62.5 226.3 0s62.5-163.8 0-226.3s-163.8-62.5-226.3 0L125.7 160z"]
  },
  svg: function (name) {
    var p = this.paths[name];
    return '<span class="fa-svg"><svg xmlns="http://www.w3.org/2000/svg" viewBox="' + p[0] + '"><path d="' + p[1] + '"/></svg></span>';
  },
  button: function (className, name, title) {
    var b = document.createElement("button");
    b.type = "button";
    b.className = className;
    b.title = title;
    b.setAttribute("aria-label", title);
    b.innerHTML = this.svg(name);
    return b;
  }
};
