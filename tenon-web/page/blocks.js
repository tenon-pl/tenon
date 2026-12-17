// Makes the Tenon blocks of a page editable, with mdBook's code-block buttons to run them, stop
// them and undo the changes; what they write goes below the code, as mdBook writes a playground's
// result. A ```tenon block runs as a session of `tenon repl` after the page's ```tenon setup
// blocks before it, and each item that writes something is listed with what it wrote. A
// ```tenon program block runs as `tenon FILE` does; a section that has a file block (first line
// `# NAME.tn`) gets no buttons, as its program imports files the page does not have.
(function () {
  var m = window.location.pathname.match(/^(.*\/)(en|cn)\/[^\/]*$/);
  if (!m || typeof Worker === "undefined" || typeof WebAssembly === "undefined") return;
  var words = m[2] === "cn"
    ? { run: "运行", stop: "停止", reset: "撤销修改", running: "运行中……", stopped: "已停止。", failed: "运行失败：", none: "没有输出。" }
    : { run: "Run this code", stop: "Stop", reset: "Undo changes", running: "Running...", stopped: "Stopped.", failed: "The run failed: ", none: "No output." };
  var runner = null;

  var groups = [[]];
  document.querySelectorAll("main h1, main h2, main pre > code.language-tenon").forEach(function (el) {
    if (el.tagName === "CODE") groups[groups.length - 1].push(el);
    else groups.push([]);
  });
  var file = /^# [A-Za-z0-9_]+\.tn\s*$/;
  var blocks = [];
  var setup = "";
  groups.forEach(function (g) {
    var files = g.some(function (c) { return c.classList.contains("program") && file.test(c.textContent.split("\n")[0]); });
    g.forEach(function (c) {
      if (c.classList.contains("setup")) setup += c.textContent.replace(/\n?$/, "\n");
      else if (!c.classList.contains("program")) blocks.push({ code: c, setup: setup });
      else if (!files) blocks.push({ code: c, setup: null });
    });
  });
  if (!blocks.length) return;

  var style = document.createElement("style");
  style.textContent =
    "pre.tenon-running > .buttons { visibility: visible; opacity: 1; }" +
    "code.language-tenon[contenteditable] { outline: none; }" +
    "pre > code.result { white-space: pre-wrap; }" +
    "pre > code.result .tenon-item { opacity: 0.6; }";
  document.head.appendChild(style);

  blocks.forEach(function (b) {
    var code = b.code;
    var pre = code.parentElement;
    var original = code.textContent;
    try {
      code.contentEditable = "plaintext-only";
    } catch (_) {
      code.contentEditable = "true";
    }
    code.spellcheck = false;

    var buttons = pre.querySelector(":scope > .buttons");
    if (!buttons) {
      buttons = document.createElement("div");
      buttons.className = "buttons";
      pre.insertBefore(buttons, pre.firstChild);
    }
    var run = TenonIcons.button("play-button", "play", words.run);
    var stop = TenonIcons.button("stop-button", "stop", words.stop);
    var reset = TenonIcons.button("reset-button", "undo", words.reset);
    stop.hidden = true;
    reset.hidden = true;
    buttons.insertBefore(reset, buttons.firstChild);
    buttons.insertBefore(stop, buttons.firstChild);
    buttons.insertBefore(run, buttons.firstChild);
    var result = null;

    function show(parts, quiet) {
      if (!result) {
        result = document.createElement("code");
        result.className = "result hljs";
        pre.append(result);
      }
      result.textContent = "";
      parts.forEach(function (p) {
        var s = document.createElement("span");
        if (p.echo) s.className = "tenon-item";
        s.textContent = p.text;
        result.append(s);
      });
      result.classList.toggle("result-no-output", !!quiet);
    }

    code.addEventListener("input", function () { reset.hidden = code.textContent === original; });
    run.onclick = function () {
      runner = runner || new TenonRunner(m[1] + "tenon-worker.js");
      run.hidden = true;
      stop.hidden = false;
      pre.classList.add("tenon-running");
      show([{ text: words.running }], true);
      var text = code.innerText;
      var asked = b.setup === null ? runner.ask("run", text) : runner.ask("session", b.setup + "\0" + text);
      asked.then(function (r) {
        run.hidden = false;
        stop.hidden = true;
        pre.classList.remove("tenon-running");
        if (r.stopped) return show([{ text: words.stopped }], true);
        if (r.trap !== undefined) return show([{ text: words.failed + r.trap }], false);
        var parts = b.setup === null ? [{ text: r.text }] : TenonSession.parts(text, r.text);
        parts = parts.filter(function (p) { return p.text; });
        if (!parts.length) return show([{ text: words.none }], true);
        var last = parts[parts.length - 1];
        last.text = last.text.replace(/\n$/, "");
        show(parts, false);
      });
    };
    stop.onclick = function () { runner.stop(); };
    reset.onclick = function () {
      code.textContent = original;
      reset.hidden = true;
      if (result) {
        result.remove();
        result = null;
      }
    };
  });
})();
