// Makes each ```tenon block of a page editable, with mdBook's code-block buttons to run it, stop
// it and undo the changes; what `tenon FILE` writes goes below the code, as mdBook writes a
// playground's result. A section that has a file block (first line `# NAME.tn`) gets none: its
// program imports files, which the page does not have.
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
  groups.forEach(function (g) {
    if (!g.some(function (c) { return file.test(c.textContent.split("\n")[0]); })) blocks = blocks.concat(g);
  });
  if (!blocks.length) return;

  var style = document.createElement("style");
  style.textContent =
    "pre.tenon-running > .buttons { visibility: visible; opacity: 1; }" +
    "code.language-tenon[contenteditable] { outline: none; }" +
    "pre > code.result { white-space: pre-wrap; }";
  document.head.appendChild(style);

  blocks.forEach(function (code) {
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

    function show(text, quiet) {
      if (!result) {
        result = document.createElement("code");
        result.className = "result hljs";
        pre.append(result);
      }
      result.textContent = text;
      result.classList.toggle("result-no-output", !!quiet);
    }

    code.addEventListener("input", function () { reset.hidden = code.textContent === original; });
    run.onclick = function () {
      runner = runner || new TenonRunner(m[1] + "tenon-worker.js");
      run.hidden = true;
      stop.hidden = false;
      pre.classList.add("tenon-running");
      show(words.running, true);
      runner.ask("run", code.innerText).then(function (r) {
        run.hidden = false;
        stop.hidden = true;
        pre.classList.remove("tenon-running");
        if (r.stopped) show(words.stopped, true);
        else if (r.trap !== undefined) show(words.failed + r.trap, false);
        else if (r.text) show(r.text.replace(/\n$/, ""), false);
        else show(words.none, true);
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
