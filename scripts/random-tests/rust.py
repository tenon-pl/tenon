"""The Rust of programs given to rustc: which programs, checked with `cargo check`, or built and run."""
import hashlib
import json
import os
import re
import shutil
from concurrent.futures import ThreadPoolExecutor

from programs import HERE, IMPORTS, ROOT, WORK, ended_early, run

CRATES = WORK / "crates"
# The parts of the language the generated code calls nothing of: only the text of the items they make
# tells what rustc sees of them.
UNCALLED = ("src/parse/", "src/sema/", "src/ir/", "src/tests/", "src/shell.rs", "src/testing.rs")

MAIN = """
fn main() {
    tenon_lang::install(vec![tenon_std::library()]).unwrap_or_else(|e| panic!("{e}"));
    std::panic::set_hook(Box::new(|_| {}));
    outcome::watch(std::time::Duration::from_secs(20));
    let from: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let runs: &[(usize, fn(&tenon_lang::Cx) -> Result<Option<String>, tenon_lang::Error>)] = &[RUNS];
    for (k, run) in runs.iter().filter(|(k, _)| *k >= from) {
        outcome::next();
        let r = std::panic::catch_unwind(|| outcome::outcome(None, |o| tenon_lang::rt::run(o, *run)));
        println!("{}=== {k}", r.unwrap_or("panic\\n".into()));
    }
}
"""


class Seen:
    """The keys of the items rustc has accepted, kept between runs while rustc, the code that writes
    Rust and that the Rust calls, and this tool stay the same."""

    def __init__(self):
        files = [p for d in ("src", "tenon-std/src", "tenon-rust/src") for p in (ROOT / d).rglob("*.rs")]
        files = [p for p in files if not p.relative_to(ROOT).as_posix().startswith(UNCALLED)]
        files += [ROOT / "Cargo.toml", ROOT / "Cargo.lock", ROOT / "tenon-std" / "Cargo.toml", ROOT / "tenon-rust" / "Cargo.toml", HERE / "src" / "items.rs", HERE / "rust.py"]
        digest = hashlib.sha256(run(["rustc", "-vV"], 60)[1].encode())
        for p in sorted(files):
            digest.update(p.relative_to(ROOT).as_posix().encode() + b"\0" + p.read_bytes() + b"\0")
        self.file, stamp = WORK / "seen.txt", digest.hexdigest()
        lines = self.file.read_text().splitlines() if self.file.exists() else []
        self.keys = set(lines[1:]) if lines[:1] == [stamp] else set()
        if not self.keys:
            WORK.mkdir(parents=True, exist_ok=True)
            self.file.write_text(stamp + "\n")

    def add(self, keys):
        new = sorted(set(keys) - self.keys)
        self.keys.update(new)
        with self.file.open("a") as f:
            f.writelines(k + "\n" for k in new)


class Error:
    """An error of rustc in a program: `kind` the same for errors alike, `key` the item it is in."""

    def __init__(self, text, kind="rustc fails on it", key=None):
        self.text, self.kind, self.key = text, kind, key


def line_of(module, span):
    """The line of the file `module` the span, or a macro use it comes from, is in."""
    while span:
        if span["file_name"].replace("\\", "/").endswith(f"src/{module}.rs"):
            return span["line_start"]
        span = (span.get("expansion") or {}).get("span")


def errors_of(crate, texts, messages):
    """The first error of each program of `crate` that has one."""
    found = {}
    for m in messages:
        for span in sorted(m["spans"], key=lambda s: not s["is_primary"]):
            for k in crate:
                line = line_of(f"p{k}", span)
                if line and k not in found:
                    kind = re.sub(r"`[^`]*`|\d+", "", f"{(m['code'] or {}).get('code', '')} {m['message']}")
                    key = None
                    for item, text in texts[k]:
                        if line <= 0:
                            break
                        line, key = line - text.count("\n") - 1, item
                    found[k] = Error(m["rendered"], kind, key)
    return found


def compile_crates(command, texts, workers, size):
    """Gives `texts`, for each program a list of (item key, Rust), to `cargo COMMAND`, `size` programs
    to a crate: the crates that pass, as (name, programs), and the Error of each program refused."""
    numbers = list(texts)
    todo = [numbers[i : i + size] for i in range(0, len(numbers), size)]
    passed, refused, made = [], {}, 0
    shutil.rmtree(CRATES, ignore_errors=True)
    while todo:
        crates = {f"c{made + i}": crate for i, crate in enumerate(todo)}
        made += len(todo)
        path = lambda p: json.dumps(p.as_posix())
        for name, crate in crates.items():
            src = CRATES / name / "src"
            src.mkdir(parents=True)
            (src.parent / "Cargo.toml").write_text(
                f'[package]\nname = "{name}"\nedition = "2024"\n[dependencies]\n'
                f"tenon-lang = {{ path = {path(ROOT)}, default-features = false }}\ntenon-std = {{ path = {path(ROOT / 'tenon-std')}, default-features = false }}\n"
            )
            for k in crate:
                (src / f"p{k}.rs").write_text("\n".join(t for _, t in texts[k]), encoding="utf-8", newline="\n")
            runs = ", ".join(f"({k}, p{k}::run)" for k in crate)
            root = "#![allow(warnings)]\n" + "".join(f"mod p{k};\n" for k in crate)
            root += f"#[path = {path(HERE / 'src' / 'outcome.rs')}]\nmod outcome;\n" + MAIN.replace("RUNS", runs)
            (src / "main.rs").write_text(root, encoding="utf-8", newline="\n")
        members = ", ".join(f'"{name}"' for name in crates)
        (CRATES / "Cargo.toml").write_text(f'[workspace]\nresolver = "3"\nmembers = [{members}]\n[profile.dev]\ndebug = 0\nincremental = false\n')
        shutil.copy(ROOT / "Cargo.lock", CRATES / "Cargo.lock")
        env = dict(os.environ, CARGO_TARGET_DIR=str(WORK / "target"))
        code, out, err = run(["cargo", command, "--workspace", "--keep-going", "--quiet", "--message-format=json", f"-j{workers}"], 900, cwd=CRATES, env=env)
        finished, messages = set(), {name: [] for name in crates}
        for line in out.splitlines():
            m = json.loads(line)
            name = m.get("target", {}).get("name")
            if name not in crates:
                continue
            if m["reason"] == "compiler-artifact":
                finished.add(name)
            elif m["reason"] == "compiler-message" and m["message"]["level"].startswith("error"):
                messages[name].append(m["message"])
        if code and len(finished) == len(crates) or not (finished or any(messages.values())):
            raise SystemExit(f"cargo {command} of the programs fails:\n{err[-4000:]}")
        todo = []
        for name, crate in crates.items():
            if name in finished:
                passed.append((name, crate))
                continue
            found = errors_of(crate, texts, messages[name])
            if not found and len(crate) == 1:
                found = {crate[0]: Error("".join(m["rendered"] for m in messages[name]) or err[-4000:])}
            refused.update(found)
            rest = [k for k in crate if k not in found]
            halves = [rest] if found else [rest[: len(rest) // 2], rest[len(rest) // 2 :]]
            todo += [h for h in halves if h]
    return passed, refused


def check_new(programs, seen, workers):
    """Checks the programs that hold an item not seen before, until every item is either accepted or
    refused: the numbers of the programs checked, and the Error of each refused one. An item is
    given in full once; where it is met again only its signature is."""
    checked, refused, bad = set(), {}, set()
    while True:
        texts, claimed, fresh = {}, {}, set()
        for k, p in enumerate(programs):
            new = p.keys() - seen.keys - fresh
            if k in refused or not new or p.keys() & bad:
                continue
            fresh |= new
            claimed[k] = new
            texts[k] = [(key, text if key in new else bare) for key, text, bare in p.items]
        if not texts:
            return checked, refused
        checked |= set(texts)
        passed, errors = compile_crates("check", texts, workers, max(1, min(400, -(-len(texts) // workers))))
        for _, crate in passed:
            seen.add(key for k in crate for key in claimed[k])
        for k, e in errors.items():
            bad |= {e.key} if e.key in claimed[k] else claimed[k]
        refused |= errors


def check_all(programs, seen, workers):
    """The Error of each of `programs` that rustc refuses."""
    texts = {k: [(key, bare if key in seen.keys else text) for key, text, bare in p.items] for k, p in enumerate(programs) if p.items}
    return compile_crates("check", texts, workers, max(1, -(-len(texts) // workers)))[1]


def run_compiled(programs, numbers, workers):
    """Builds and runs the programs of the given numbers: what each that gives another outcome than the
    interpreter gives, and the Error of each refused one."""
    texts = {k: [(key, text) for key, text, _ in programs[k].items] for k in numbers}
    passed, refused = compile_crates("build", texts, workers, max(1, -(-len(texts) // workers)))

    def outcomes(part):
        name, crate = part
        exe, at, got = WORK / "target" / "debug" / (name + (".exe" if os.name == "nt" else "")), 0, {}
        while at < len(crate):
            code, out, _ = run([exe, crate[at]], 600, cwd=IMPORTS)
            for outcome in re.findall(r"(.*?)^=== \d+\n", out, re.S | re.M):
                got[crate[at]] = outcome
                at += 1
            if at < len(crate):
                got[crate[at]] = ended_early(code)
                at += 1
        return got

    with ThreadPoolExecutor(workers) as pool:
        got = {k: o for part in pool.map(outcomes, passed) for k, o in part.items()}
    return {k: o for k, o in got.items() if o != programs[k].outcome}, refused
