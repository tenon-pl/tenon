// The REPL chapter: a `tenon repl` session in a worker, drawn as one code block whose last line
// takes the input. Stop, or a failed WebAssembly, ends the session, and a new one starts.
(function () {
  var host = document.getElementById("tenon-repl");
  var m = window.location.pathname.match(/^(.*\/)(en|cn)\/[^\/]*$/);
  if (!host || !m || typeof Worker === "undefined" || typeof WebAssembly === "undefined") return;
  var words = m[2] === "cn"
    ? { stop: "停止", clear: "清屏", stopped: "已停止；会话重新开始，之前的定义都没有了。", failed: "运行失败：", restarted: "会话重新开始，之前的定义都没有了。" }
    : { stop: "Stop", clear: "Clear", stopped: "Stopped; the session starts again, with nothing defined before.", failed: "The run failed: ", restarted: "The session starts again, with nothing defined before." };

  var style = document.createElement("style");
  style.textContent =
    "#tenon-repl pre { cursor: text; }" +
    "#tenon-repl pre.tenon-running > .buttons { visibility: visible; opacity: 1; }" +
    "#tenon-repl code.tenon-log { display: block; white-space: pre-wrap; max-height: 60vh; overflow-y: auto; padding-bottom: 0; }" +
    "#tenon-repl .typed { opacity: 0.65; }" +
    "#tenon-repl .note { font-style: italic; }" +
    "#tenon-repl code.tenon-entry { display: flex; align-items: flex-start; padding-top: 0; }" +
    "#tenon-repl code.tenon-log:empty { padding: 0; }" +
    "#tenon-repl .tenon-prompt { white-space: pre; }" +
    "#tenon-repl textarea { flex: 1; font: inherit; color: inherit; background: transparent; border: none; outline: none;" +
    " resize: none; padding: 0; margin: 0; overflow: hidden; line-height: inherit; }";
  document.head.appendChild(style);

  var pre = document.createElement("pre");
  var buttons = document.createElement("div");
  buttons.className = "buttons";
  var stop = TenonIcons.button("stop-button", "stop", words.stop);
  var clear = TenonIcons.button("reset-button", "undo", words.clear);
  stop.hidden = true;
  buttons.append(stop, clear);
  var log = document.createElement("code");
  log.className = "tenon-log hljs";
  var entry = document.createElement("code");
  entry.className = "tenon-entry hljs";
  var prompt = document.createElement("span");
  prompt.className = "tenon-prompt";
  prompt.textContent = "> ";
  var line = document.createElement("textarea");
  line.rows = 1;
  line.spellcheck = false;
  line.setAttribute("aria-label", "tenon repl");
  entry.append(prompt, line);
  pre.append(buttons, log, entry);
  host.append(pre);
  pre.addEventListener("click", function (e) {
    if (!window.getSelection().toString() && !e.target.closest("button")) line.focus();
  });

  var session = null, queue = [], busy = false, typed = [], back = 0;

  function write(text, kind) {
    if (!text) return;
    var span = document.createElement("span");
    if (kind) span.className = kind;
    span.textContent = text;
    log.appendChild(span);
    log.scrollTop = log.scrollHeight;
  }

  function working(on) {
    busy = on;
    stop.hidden = !on;
    pre.classList.toggle("tenon-running", on);
  }

  function fit() {
    line.style.height = "auto";
    line.style.height = line.scrollHeight + "px";
  }

  function start() {
    working(true);
    Tenon.ask(m[1], function (w) { return w.repl(); }).then(function (r) {
      working(false);
      if (r.stopped || r.trap !== undefined) {
        write(words.failed + (r.trap || "") + "\n", "note");
        line.disabled = true;
        return;
      }
      session = r.value;
      prompt.textContent = session.prompt;
      next();
    });
  }

  function next() {
    if (busy || !queue.length) return;
    var text = queue.shift();
    write(prompt.textContent + text + "\n", "typed");
    working(true);
    Tenon.ask(m[1], function () { return session.line(text); }).then(function (r) {
      working(false);
      if (r.stopped || r.trap !== undefined) {
        write((r.stopped ? words.stopped : words.failed + r.trap + "\n" + words.restarted) + "\n", "note");
        queue = [];
        prompt.textContent = "> ";
        return start();
      }
      write(r.value);
      prompt.textContent = session.prompt;
      next();
    });
  }

  line.addEventListener("input", fit);
  line.addEventListener("keydown", function (e) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      var text = line.value;
      line.value = "";
      fit();
      if (text.trim()) typed.push(text);
      back = typed.length;
      queue = queue.concat(text.split(/\r?\n/));
      next();
    } else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !line.value.includes("\n")) {
      back = Math.max(0, Math.min(typed.length, back + (e.key === "ArrowUp" ? -1 : 1)));
      line.value = typed[back] || "";
      fit();
      e.preventDefault();
    }
  });
  stop.onclick = function () { Tenon.stop(); };
  clear.onclick = function () {
    log.textContent = "";
    line.focus();
  };
  start();
})();
