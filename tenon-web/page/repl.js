// The REPL page: a `tenon repl` session in a worker, fed the lines typed. Stop, or a failed
// WebAssembly, ends the session, and a new one starts.
(function () {
  var cn = /\/cn\.html$/.test(window.location.pathname);
  var words = cn
    ? {
        docs: "文档", other: "English", stop: "停止",
        about: "每行和 tenon repl 里一样读入。:help 列出命令；:load、:reload、:save、:replay、:set time 和 :q 要用电脑上的 tenon repl。",
        stopped: "已停止；会话重新开始，之前的定义都没有了。", failed: "运行失败：", restarted: "会话重新开始，之前的定义都没有了。"
      }
    : {
        docs: "Documents", other: "中文", stop: "Stop",
        about: "Each line is read as in tenon repl. :help lists the commands; :load, :reload, :save, :replay, :set time and :q need tenon repl on a computer.",
        stopped: "Stopped; the session starts again, with nothing defined before.", failed: "The run failed: ", restarted: "The session starts again, with nothing defined before."
      };
  var $ = function (id) { return document.getElementById(id); };
  document.documentElement.lang = cn ? "zh-CN" : "en";
  $("docs").textContent = words.docs;
  $("docs").href = cn ? "../cn/index.html" : "../en/index.html";
  $("other").textContent = words.other;
  $("other").href = cn ? "en.html" : "cn.html";
  $("about").textContent = words.about;
  $("stop").textContent = words.stop;
  if (/^(coal|navy|ayu)$/.test(localStorage.getItem("mdbook-theme") || "")) document.body.classList.add("dark");

  var log = $("log"), line = $("line"), prompt = $("prompt"), stop = $("stop");
  var runner = new TenonRunner("../tenon-worker.js");
  var queue = [], busy = false, typed = [], back = 0;

  function write(text, kind) {
    var span = document.createElement("span");
    if (kind) span.className = kind;
    span.textContent = text;
    log.appendChild(span);
    log.scrollTop = log.scrollHeight;
  }

  function working(on) {
    busy = on;
    stop.hidden = !on;
  }

  function start() {
    working(true);
    runner.ask("start").then(function (r) {
      working(false);
      if (r.stopped || r.trap !== undefined) {
        write(words.failed + (r.trap || "") + "\n", "note");
        line.disabled = true;
        return;
      }
      write(r.text);
      prompt.textContent = r.prompt;
      next();
    });
  }

  function next() {
    if (busy || !queue.length) return;
    var text = queue.shift();
    write(prompt.textContent + text + "\n", "typed");
    working(true);
    runner.ask("line", text).then(function (r) {
      working(false);
      if (r.stopped || r.trap !== undefined) {
        write((r.stopped ? words.stopped : words.failed + r.trap + "\n" + words.restarted) + "\n", "note");
        queue = [];
        prompt.textContent = "> ";
        return start();
      }
      write(r.text);
      prompt.textContent = r.prompt;
      next();
    });
  }

  line.addEventListener("keydown", function (e) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      var text = line.value;
      line.value = "";
      if (text.trim()) typed.push(text);
      back = typed.length;
      queue = queue.concat(text.split(/\r?\n/));
      next();
    } else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !line.value.includes("\n")) {
      back = Math.max(0, Math.min(typed.length, back + (e.key === "ArrowUp" ? -1 : 1)));
      line.value = typed[back] || "";
      e.preventDefault();
    }
  });
  stop.onclick = function () { runner.stop(); };
  start();
})();
