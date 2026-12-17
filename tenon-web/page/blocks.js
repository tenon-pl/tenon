// Makes each ```tenon block of a page editable, with a Run button that writes below it what
// `tenon FILE` writes. A section that has a file block (first line `# NAME.tn`) gets none: its
// program imports files, which the page does not have.
(function () {
  var m = window.location.pathname.match(/^(.*\/)(en|cn)\/[^\/]*$/);
  if (!m || typeof Worker === "undefined" || typeof WebAssembly === "undefined") return;
  var words = m[2] === "cn"
    ? { run: "运行", stop: "停止", reset: "还原", running: "运行中……", stopped: "已停止。", failed: "运行失败：", none: "（没有输出）" }
    : { run: "Run", stop: "Stop", reset: "Reset", running: "Running...", stopped: "Stopped.", failed: "The run failed: ", none: "(no output)" };
  var runner = null;

  var groups = [[]];
  document.querySelectorAll("main h1, main h2, main pre > code.language-tenon").forEach(function (el) {
    if (el.tagName === "CODE") groups[groups.length - 1].push(el);
    else groups.push([]);
  });
  var file = /^# [A-Za-z0-9_]+\.tn\s*$/;
  var blocks = [];
  groups.forEach(function (g) {
    if (!g.some(function (c) { return file.test(c.textContent.split("\n")[0]); })) blocks = blocks.concat(g);
  });
  if (!blocks.length) return;

  var style = document.createElement("style");
  style.textContent =
    ".tenon-bar { margin: -0.6em 0 1em; display: flex; gap: 0.5em; }" +
    ".tenon-bar button { font: inherit; font-size: 0.9em; padding: 0.15em 0.8em; cursor: pointer;" +
    " color: var(--fg); background: var(--theme-hover); border: 1px solid var(--searchbar-border-color); border-radius: 4px; }" +
    ".tenon-bar button:disabled { opacity: 0.5; cursor: default; }" +
    "pre.tenon-output { border-left: 3px solid var(--links); white-space: pre-wrap; }" +
    "code[contenteditable] { outline: none; }";
  document.head.appendChild(style);

  function button(text) {
    var b = document.createElement("button");
    b.type = "button";
    b.textContent = text;
    return b;
  }

  blocks.forEach(function (code) {
    var pre = code.parentElement;
    var original = code.textContent;
    try {
      code.contentEditable = "plaintext-only";
    } catch (_) {
      code.contentEditable = "true";
    }
    code.spellcheck = false;
    var bar = document.createElement("div");
    bar.className = "tenon-bar";
    var run = button(words.run), stop = button(words.stop), reset = button(words.reset);
    stop.hidden = true;
    bar.append(run, stop, reset);
    var out = document.createElement("pre");
    out.className = "tenon-output";
    out.hidden = true;
    pre.after(bar, out);

    run.onclick = function () {
      runner = runner || new TenonRunner(m[1] + "tenon-worker.js");
      run.disabled = true;
      stop.hidden = false;
      out.hidden = false;
      out.textContent = words.running;
      runner.ask("run", code.innerText).then(function (r) {
        run.disabled = false;
        stop.hidden = true;
        if (r.stopped) out.textContent = words.stopped;
        else if (r.trap !== undefined) out.textContent = words.failed + r.trap;
        else out.textContent = r.text || words.none;
      });
    };
    stop.onclick = function () { runner.stop(); };
    reset.onclick = function () { code.textContent = original; };
  });
})();
