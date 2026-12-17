"""Builds the documents of docs/ into a static site with mdBook: OUT/site/en and OUT/site/cn.

python -I scripts/docs-site.py [OUT]      OUT defaults to target/docs-site; mdbook must be on PATH.
The chapters and their order come from the file table of docs/README.md and docs/README_cn.md.
"""

import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
REPO = "https://github.com/tenon-pl/tenon"

LANGS = {
    "en": {"index": "README.md", "title": "Tenon", "language": "en", "other": "cn", "switch": "中文"},
    "cn": {"index": "README_cn.md", "title": "Tenon", "language": "zh-CN", "other": "en", "switch": "English"},
}

# Adds a link to the same page in the other language to the menu bar.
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
  var bar = document.querySelector(".right-buttons");
  if (bar) bar.prepend(a);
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


def book(out: pathlib.Path, lang: str) -> None:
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
    summary += [f"- [{title}]({f})" for title, f in rows]
    (src / "SUMMARY.md").write_text("\n".join(summary) + "\n", encoding="utf-8")
    (out / lang / "switch.js").write_text(SWITCH_JS % LANGS[spec["other"]]["switch"], encoding="utf-8")
    (out / lang / "book.toml").write_text(f"""[book]
title = "{spec['title']}"
language = "{spec['language']}"
src = "docs"

[output.html]
git-repository-url = "{REPO}"
edit-url-template = "{REPO}/edit/master/{{path}}"
additional-js = ["switch.js"]
""", encoding="utf-8")
    subprocess.run(["mdbook", "build", str(out / lang), "--dest-dir", str(out / "site" / lang)], check=True)


def main() -> None:
    out = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target" / "docs-site"
    if out.exists():
        shutil.rmtree(out)
    for lang in LANGS:
        book(out, lang)
    (out / "site" / "index.html").write_text(ROOT_INDEX, encoding="utf-8")
    (out / "site" / ".nojekyll").write_text("", encoding="utf-8")
    print(f"site in {out / 'site'}")


if __name__ == "__main__":
    main()
