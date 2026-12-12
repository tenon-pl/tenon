"""Runs programs through the crate of this directory: checked, interpreted and compiled to Rust."""
import json
import os
import signal
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WORK = ROOT / "target" / "random-tests"
IMPORTS = ROOT / "tests" / "lang"
CHUNK = 250
# The exit code of a process that ends itself where one program runs too long (`outcome::TIMEOUT`).
TIMEOUT = 124


class Program:
    """A program and what became of it: `status` as the crate here gives it, or `hang` or `died`;
    `outcome` what it gives or the message; `items` the items of its Rust as (key, text, text
    without bodies)."""

    def __init__(self, source):
        self.source = source
        self.status, self.outcome, self.items, self.signatures = "", "", [], []

    def keys(self):
        return {key for key, _, _ in self.items}


def run(command, limit, **options):
    """The exit code, stdout and stderr of `command`, ended with all it started after `limit` seconds."""
    posix = os.name == "posix"
    p = subprocess.Popen(list(map(str, command)), stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=posix, **options)
    try:
        out, err = p.communicate(timeout=limit)
        code = p.returncode
    except subprocess.TimeoutExpired:
        if posix:
            os.killpg(p.pid, signal.SIGKILL)
        else:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(p.pid)], capture_output=True)
        out, err = p.communicate()
        code = TIMEOUT
    return code, out.decode("utf-8", "replace").replace("\r\n", "\n"), err.decode("utf-8", "replace").replace("\r\n", "\n")


def build():
    """Builds the crate here with the checks of the IR on, and gives its executable."""
    target = WORK / "tool"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_PROFILE_DEV_OPT_LEVEL="1")
    code, _, err = run(["cargo", "build", "--quiet", "-p", "tenon-random-tests"], 900, cwd=ROOT, env=env)
    if code:
        raise SystemExit(f"the tool does not build:\n{err}")
    return target / "debug" / ("tenon-random-tests" + (".exe" if os.name == "nt" else ""))


def ended_early(code):
    return "hang" if code == TIMEOUT else "died"


def examine(tool, programs, workers):
    """Fills in what becomes of each of `programs`."""
    WORK.mkdir(parents=True, exist_ok=True)

    def chunk(start):
        part, at = programs[start : start + CHUNK], 0
        file = WORK / f"programs{start}.tn"
        while at < len(part):
            file.write_text("# ---\n".join(p.source for p in part[at:]), encoding="utf-8", newline="\n")
            code, out, err = run([tool, file], 600, cwd=IMPORTS)
            for line in out.splitlines():
                if line.endswith("}"):
                    r = json.loads(line)
                    part[at].status, part[at].outcome, part[at].items = r["status"], r["outcome"], r.get("items", [])
                    part[at].signatures = r.get("signatures", [])
                    at += 1
            if at < len(part):
                part[at].status, part[at].outcome = ended_early(code), err[-2000:]
                at += 1
        file.unlink()

    with ThreadPoolExecutor(workers) as pool:
        list(pool.map(chunk, range(0, len(programs), CHUNK)))
