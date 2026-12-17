"""Builds the documents of docs/ into a static site with mdBook: OUT/site/en and OUT/site/cn.

python -I scripts/docs-site.py [OUT] [--wasm WASM]      OUT defaults to target/docs-site; mdbook must be on PATH.
The chapters and their order come from the file table of docs/README.md and docs/README_cn.md.
With --wasm, the WebAssembly of tenon-web
(cargo build --profile web --target wasm32-unknown-unknown -p tenon-web, which writes
target/wasm32-unknown-unknown/web/tenon_web.wasm), the ```tenon blocks but setup blocks get Run buttons and each
book a REPL chapter (try.md), from the scripts in tenon-web/page/; they run Tenon with the npm package's
index.js and worker.js (tenon-web/npm/), which go with the WebAssembly into SITE/tenon/.
"""

import argparse
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
PAGE = ROOT / "tenon-web" / "page"
NPM = ROOT / "tenon-web" / "npm"
REPO = "https://github.com/tenon-pl/tenon"

LANGS = {
    "en": {"index": "README.md", "title": "Tenon", "language": "en", "other": "cn", "switch": "中文", "try": "try.md",
           "try_title": "Try Tenon",
           "try_text": "Each line is read as in `tenon repl` ([Interactive sessions](repl.md)): enter a definition, then use it. "
                       "`:help` lists the commands; those that use files, time items or end the session need `tenon repl` on a computer."},
    "cn": {"index": "README_cn.md", "title": "Tenon", "language": "zh-CN", "other": "en", "switch": "English", "try": "try_cn.md",
           "try_title": "试用 Tenon",
           "try_text": "每行和在 `tenon repl` 里一样读入（《[交互式会话](repl_cn.md)》）：先输入定义，再用它。"
                       "`:help` 列出命令；用文件、给项计时和结束会话的命令要用电脑上的 `tenon repl`。"},
}

# Adds a link to the same page in the other language to the menu bar, and one to the REPL chapter
# where the site has one.
SWITCH_JS = """
(function () {
  var path = window.location.pathname;
  var m = path.match(/^(.*\\/)(en|cn)\\/([^\\/]*)$/);
  if (!m) return;
  var base = m[1], lang = m[2], page = m[3] || "index.html";
  var name = page.replace(/\\.html$/, "");
  var other;
  if (lang === "en") {
    other = "cn/" + (name === "index" || name === "README" ? "index" : name + "_cn") + ".html";
  } else {
    other = "en/" + (name === "index" || name === "README_cn" ? "index" : name.replace(/_cn$/, "")) + ".html";
  }
  var a = document.createElement("a");
  a.href = base + other + window.location.hash;
  a.textContent = "%s";
  a.className = "lang-switch";
  a.style.marginInlineEnd = "1em";
  a.style.color = "var(--icons)";
  var bar = document.querySelector(".right-buttons");
  if (!bar) return;
  bar.prepend(a);
  if (%s) {
    var r = document.createElement("a");
    r.href = base + lang + (lang === "en" ? "/try.html" : "/try_cn.html");
    r.textContent = "REPL";
    r.className = "lang-switch";
    r.style.marginInlineEnd = "1em";
    r.style.color = "var(--icons)";
    bar.prepend(r);
  }
})();
"""

ROOT_INDEX = """<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>Tenon</title>
<script>
var cn = (navigator.languages || [navigator.language]).some(function (l) { return /^zh/i.test(l); });
window.location.replace(cn ? "cn/" : "en/");
</script>
<noscript><meta http-equiv="refresh" content="0; url=en/"></noscript>
</head><body><a href="en/">English</a> · <a href="cn/">中文</a></body></html>
"""


def chapters(index: str) -> list[tuple[str, str]]:
    """The (title, file) rows of the file table of section 1 of an index document."""
    text = (DOCS / index).read_text(encoding="utf-8")
    rows = re.findall(r"^\| \[([^\]]+)\]\(([a-z_]+\.md)\) \|", text, re.M)
    if not rows:
        sys.exit(f"{index}: no file table")
    return rows


def relink(text: str, lang: str) -> str:
    """Links to a document of the other language lead to the other book."""
    def other(m: re.Match) -> str:
        name, rest = m.group(1), m.group(2)
        if lang == "en" and name.endswith("_cn"):
            target = "../cn/" + ("index" if name == "README_cn" else name) + ".html"
        elif lang == "cn" and not name.endswith("_cn"):
            target = "../en/" + ("index" if name == "README" else name) + ".html"
        else:
            return m.group(0)
        return f"]({target}{rest or ''})"
    return re.sub(r"\]\(([A-Za-z_]+)\.md(#[^)]*)?\)", other, text)


def book(out: pathlib.Path, lang: str, web: bool) -> None:
    spec = LANGS[lang]
    rows = chapters(spec["index"])
    mine = [p.name for p in DOCS.glob("*.md") if p.name.endswith("_cn.md") == (lang == "cn")]
    listed = {f for _, f in rows} | {spec["index"]}
    missing = sorted(set(mine) - listed)
    if missing:
        sys.exit(f"{spec['index']}: the file table leaves out {', '.join(missing)}")
    src = out / lang / "docs"
    src.mkdir(parents=True)
    for name in mine:
        text = (DOCS / name).read_text(encoding="utf-8")
        (src / name).write_text(relink(text, lang), encoding="utf-8")
    summary = ["# Summary", "", f"[{spec['title']}]({spec['index']})", ""]
    if web:
        (src / spec["try"]).write_text(f"# {spec['try_title']}\n\n{spec['try_text']}\n\n<div id=\"tenon-repl\"></div>\n", encoding="utf-8")
        summary.append(f"[{spec['try_title']}]({spec['try']})")
        summary.append("")
    summary += [f"- [{title}]({f})" for title, f in rows]
    (src / "SUMMARY.md").write_text("\n".join(summary) + "\n", encoding="utf-8")
    (out / lang / "switch.js").write_text(SWITCH_JS % (LANGS[spec["other"]]["switch"], "true" if web else "false"), encoding="utf-8")
    scripts = ["switch.js"]
    if web:
        for name in ["runner.js", "blocks.js", "repl.js"]:
            shutil.copy(PAGE / name, out / lang / name)
            scripts.append(name)
    (out / lang / "book.toml").write_text(f"""[book]
title = "{spec['title']}"
language = "{spec['language']}"
src = "docs"

[output.html]
git-repository-url = "{REPO}"
edit-url-template = "{REPO}/edit/master/{{path}}"
additional-js = [{", ".join(f'"{s}"' for s in scripts)}]
""", encoding="utf-8")
    subprocess.run(["mdbook", "build", str(out / lang), "--dest-dir", str(out / "site" / lang)], check=True)


def web(site: pathlib.Path, wasm: pathlib.Path) -> None:
    """The package's scripts and the WebAssembly, which the two books share."""
    (site / "tenon").mkdir()
    shutil.copy(wasm, site / "tenon" / "tenon.wasm")
    for name in ["index.js", "worker.js"]:
        shutil.copy(NPM / name, site / "tenon" / name)


def main() -> None:
    args = argparse.ArgumentParser(description="Builds the documents' site.")
    args.add_argument("out", nargs="?", type=pathlib.Path, default=ROOT / "target" / "docs-site")
    args.add_argument("--wasm", type=pathlib.Path, help="tenon_web.wasm, for the Run buttons and the REPL page")
    a = args.parse_args()
    out = a.out
    if a.wasm and not a.wasm.is_file():
        sys.exit(f"no file {a.wasm}")
    if out.exists():
        shutil.rmtree(out)
    for lang in LANGS:
        book(out, lang, a.wasm is not None)
    (out / "site" / "index.html").write_text(ROOT_INDEX, encoding="utf-8")
    (out / "site" / ".nojekyll").write_text("", encoding="utf-8")
    if a.wasm:
        web(out / "site", a.wasm)
    print(f"site in {out / 'site'}")


if __name__ == "__main__":
    main()
