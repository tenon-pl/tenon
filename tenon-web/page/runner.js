// The worker of the npm package tenon-lang (the site's tenon/index.js, from tenon-web/npm), loaded
// once a page needs it. ask(base, f) calls f with the worker and gives a promise of {value},
// {stopped: true} where stop() ended the call, or {trap} where it failed.
var Tenon = {
  worker: null,
  load: function (base) {
    if (!this.worker) this.worker = import(base + "tenon/index.js").then(function (m) { return m.loadWorker(); });
    return this.worker;
  },
  ask: function (base, f) {
    return this.load(base).then(f).then(
      function (value) { return { value: value }; },
      function (e) { return e && e.name === "TenonStopped" ? { stopped: true } : { trap: String((e && e.message) || e) }; });
  },
  stop: function () {
    if (this.worker) this.worker.then(function (w) { w.stop(); }, function () {});
  }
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

// What a block wrote as `session` of the package gives it ({setup, items}).
var TenonSession = {
  // The lines of an item with code, without their comments; those inside a """ text as they are.
  code: function (lines) {
    var close = 0; // the quotes that end the text the line starts in
    return lines.map(function (line) {
      var i = 0, within = close > 0;
      while (i < line.length) {
        var quotes = /^"*/.exec(line.slice(i))[0].length;
        if (close) {
          if (quotes >= close) close = 0;
          i += quotes || 1;
        } else if (quotes >= 3) {
          close = quotes;
          i += quotes;
        } else if (quotes) {
          i += /^"(?:[^"\\]|\\.)*"?/.exec(line.slice(i))[0].length;
        } else if (line[i] === "#") {
          line = line.slice(0, i);
        } else {
          i++;
        }
      }
      return { text: close ? line : line.replace(/\s+$/, ""), within: within };
    }).filter(function (l) { return l.within || l.text; }).map(function (l) { return l.text; });
  },
  // What the session wrote for the block `text`, as parts {text, echo}: what the setup wrote,
  // then each item that wrote something, as typed after the prompt (echo), and what it wrote.
  parts: function (text, run) {
    var lines = text.split("\n");
    var parts = [{ text: run.setup }];
    run.items.forEach(function (i) {
      if (!i.text) return;
      var item = TenonSession.code(lines.slice(i.lines[0], i.lines[1]));
      parts.push({ text: item.map(function (l, n) { return (n ? "  .. " : "> ") + l; }).join("\n") + "\n", echo: true });
      parts.push({ text: i.text });
    });
    return parts;
  }
};
