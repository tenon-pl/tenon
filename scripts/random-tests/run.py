"""Tests the language with random programs.

python scripts/random-tests/run.py [--seed N] [--programs N] [--workers N] [--run SHARE]
python scripts/random-tests/run.py --reduce FILE
python scripts/random-tests/run.py --libraries N [--seed N] [--workers N] [--mistakes SHARE] [--first N]
python scripts/random-tests/run.py --library NUMBER [--seed N] [--reduce-library]

Each program is checked, run by the interpreter with the checks of the IR on, and compiled to Rust; a
function is written as a def and as an @inline def, which are to give the same, and a program that
passes is run again with the types found for its parameters written, which is to change nothing: not
how it is read either, which the check, built with debug assertions here, compares itself. rustc
checks the programs that hold an item of Rust it has not accepted before
(target/random-tests/seen.txt), and a share of the programs is built, run and compared with the
interpreter: --run of those checked, a fifth of it of the others. The first program of each kind of
failure is reduced and printed as a program of a language file. --reduce reduces the failing program
in FILE.

--libraries makes random Rust libraries instead, each with its declaration in .tn and a program that uses
it, and gives them to `tenonc build` and `tenonc tenon`: both programs are to write the same, or to fail
with the same message. A library with items that do not run in process is to be refused by `tenonc tenon`,
and its program is compared with one on a twin of the library that does. A share of the libraries (--mistakes)
has one mistake in the declaration, which both commands are to report as an ordinary error that names the
item, at its place, or to take where it does no harm. The first library of each kind of finding is reduced
and printed. --library runs the one of that number and prints it, also where nothing is found.
--without WORD,... leaves out what names one of these words, for a version of the language without them.
--gaps makes also what the docs allow and tenonc is known to refuse, left out else (`Gap` in library.py).
The output of a batch is removed when it is done; the files take at most 5 GB, and no batch starts with
less than 4 GB free.
"""
import argparse
import collections
import random
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import generate
import programs as running
import reduce
import rust
import library_runs

BATCH = 20000
LIBRARIES = 50
REDUCED = 10


class Report:
    def __init__(self):
        self.counts, self.seconds, self.failures = collections.Counter(), collections.Counter(), []

    def timed(self, name, f, *args):
        start = time.perf_counter()
        r = f(*args)
        self.seconds[name] += time.perf_counter() - start
        return r


def batch(report, groups, choice, share, tool, seen, workers):
    """Tests the programs of `groups`."""
    ps = [running.Program(s) for g in groups for s in g]
    report.timed("interpret", running.examine, tool, ps, workers)
    report.counts.update(p.status for p in ps)
    report.failures += filter(None, map(reduce.of_run, ps))
    at, pairs = 0, []
    for g in groups:
        if len(g) == 2:
            pairs.append((ps[at], ps[at + 1]))
        at += len(g)
    report.failures += reduce.twins(pairs, tool, workers).values()
    changed, n = report.timed("write types", reduce.with_types, ps, tool, workers)
    report.failures += changed.values()
    checked, refused = report.timed("check", rust.check_new, ps, seen, workers)
    # Compiled code does not count calls: a program the interpreter stops at its depth is not run.
    good = {k for k, p in enumerate(ps) if p.items and "recursion deeper than" not in p.outcome} - refused.keys()
    sample = [k for k in sorted(good) if choice.random() < (share if k in checked else share / 5)]
    differ, not_built = report.timed("build and run", rust.run_compiled, ps, sample, workers)
    report.failures += [reduce.of_rust(ps[k], e) for k, e in (refused | not_built).items()]
    report.failures += [reduce.of_compiled(ps[k], o) for k, o in differ.items()]
    report.counts.update({"run with types written": n, "checked by rustc": len(checked), "built and run": len(sample)})


def show(failure, alike):
    print(f"\n== {failure.stage}: {failure.kind} ({alike} programs)\n{failure.text.strip()[:3000]}\n\n# ---\n{failure.program.source.strip()}", flush=True)


def libraries(args):
    """Tests random libraries."""
    numbers = [args.library] if args.library is not None else range(args.first, args.first + args.libraries)
    without = tuple(filter(None, args.without.split(",")))
    runner, kinds, counts, start = library_runs.Runner(args.workers), collections.defaultdict(list), collections.Counter(), time.monotonic()
    for at in range(0, len(numbers), LIBRARIES):
        cases = [library_runs.case_of(library_runs.made(args.seed, n, args.mistakes, without, args.gaps)) for n in numbers[at : at + LIBRARIES]]
        runner.test(cases, sample=1 if args.library is None else 0)
        for c in cases:
            counts.update([library_runs.became(c)])
            if c.finding:
                kinds[c.finding.key()].append(c)
        print(f"{at + len(cases)} libraries, {time.monotonic() - start:.0f} s, {len(kinds)} kinds of findings", flush=True)
    print(", ".join(f"{n} {name}" for name, n in counts.most_common()) + "; " + ", ".join(f"{name} {s:.0f} s" for name, s in runner.seconds.items()), flush=True)
    for (stage, kind), alike in sorted(kinds.items(), key=lambda k: -len(k[1])):
        print(f"\n== {stage}: {kind}\n{len(alike)} libraries: {' '.join(c.id for c in alike)}\n{library_runs.gist(alike[0])}", flush=True)
    if args.library is not None and not kinds:
        print(f"{library_runs.written(cases[0])}\n{cases[0].said}\n{cases[0].ran}")
    for alike in sorted(kinds.values(), key=len, reverse=True)[: args.reduced]:
        c = min(alike, key=lambda c: len(c.lib.items) + len(c.lib.lines))
        if args.library is None or args.reduce_library:
            c = library_runs.reduce(runner, c)
        print(f"\n== {c.finding.stage}: {c.finding.kind} (library {c.id})\n{c.finding.text.strip()[:3000]}\n\n{library_runs.written(c)}", flush=True)
    return 1 if kinds else 0


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("--seed", type=int, default=1)
    args.add_argument("--programs", type=int, default=20000)
    args.add_argument("--workers", type=int, default=8)
    args.add_argument("--run", type=float, default=0.1, metavar="SHARE")
    args.add_argument("--reduce", type=Path, metavar="FILE")
    args.add_argument("--libraries", type=int, default=0, metavar="N")
    args.add_argument("--first", type=int, default=0, metavar="NUMBER", help="the number of the first library")
    args.add_argument("--mistakes", type=float, default=0.33, metavar="SHARE")
    args.add_argument("--library", type=int, metavar="NUMBER")
    args.add_argument("--reduce-library", action="store_true")
    args.add_argument("--reduced", type=int, default=REDUCED, metavar="N", help="how many kinds of findings are reduced")
    args.add_argument("--gaps", action="store_true", help="make also what tenonc is known to refuse though the docs allow it")
    args.add_argument("--without", default="", metavar="WORD,...")
    args = args.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    if args.libraries or args.library is not None:
        return libraries(args)
    tool, seen = running.build(), rust.Seen()
    if args.reduce:
        source = args.reduce.read_text(encoding="utf-8")
        for stage in ("run", "twins", "typed", "rustc", "compiled"):
            found = reduce.failures([source], stage, tool, seen, args.workers)
            if found:
                show(reduce.reduce(found[0], tool, seen, args.workers), 1)
                return 1
        print("the program does not fail")
        return 0
    report, choice, left = Report(), random.Random(args.seed), args.programs
    groups = iter(generate.programs(args.seed, args.programs))
    while left > 0:
        part = []
        while left > 0 and len(part) < BATCH:
            part.append(next(groups))
            left -= len(part[-1])
        batch(report, part, choice, args.run, tool, seen, args.workers)
    counts = ", ".join(f"{n} {name}" for name, n in report.counts.items())
    print(f"{counts}; " + ", ".join(f"{name} {s:.0f} s" for name, s in report.seconds.items()), flush=True)
    kinds = collections.defaultdict(list)
    for f in report.failures:
        kinds[f.stage, f.kind].append(f)
    for alike in sorted(kinds.values(), key=len, reverse=True)[:REDUCED]:
        first = min(alike, key=lambda f: len(f.program.source))
        show(reduce.reduce(first, tool, seen, args.workers), len(alike))
    if len(kinds) > REDUCED:
        print(f"\n{len(kinds) - REDUCED} more kinds of failure are not shown")
    return 1 if kinds else 0


if __name__ == "__main__":
    sys.exit(main())
