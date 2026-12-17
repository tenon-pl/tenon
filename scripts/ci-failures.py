"""Writes what failed in the log of a CI step as error annotations, which the page of the run shows.

python -I scripts/ci-failures.py LOG
"""
import re
import sys

# GitHub keeps 10 annotations of a step.
MOST, LINES, SIZE = 9, 40, 6000
STARTS = re.compile(r"^(error(\[\w+\])?:|---- .* ----$|failures \(|not ok |✖ |E  |thread .* panicked|.*SIG[A-Z]{3,}|.*No space left)")

sys.stdout.reconfigure(encoding="utf-8")
with open(sys.argv[1], encoding="utf-8", errors="replace") as f:
    lines = f.read().splitlines()


def write(chunk):
    text = "\n".join(chunk)[:SIZE]
    print("::error::" + text.replace("%", "%25").replace("\r", "").replace("\n", "%0A"))


at, written = 0, 0
while at < len(lines) and written < MOST:
    if STARTS.match(lines[at]):
        write(lines[at : at + LINES])
        written += 1
        at += LINES
    else:
        at += 1
write(["The end of the log:", *lines[-LINES:]])
