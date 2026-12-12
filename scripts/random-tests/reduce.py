"""Failures, told apart by their kinds, and the smallest program of a kind."""
import re
import time

import generate
import programs as running
import rust

LIMIT = 300


class Failure:
    """`stage` is where it shows (`run`, `twins`, `rustc`, `compiled`), `kind` the same for failures alike."""

    def __init__(self, program, stage, kind, text):
        self.program, self.stage, self.kind, self.text = program, stage, kind, text


def of_run(p):
    """The failure of a program that the check or the interpreter does not come through, if any."""
    if p.status in ("ok", "refused"):
        return None
    message, _, place = p.outcome.partition(" @ ")
    message = re.sub(r"\d+|program\.\S+", "#", message.split(" (at ")[0])
    return Failure(p, "run", f"{p.status}: {message[:200]} {place}", p.outcome)


def of_twins(a, b):
    """The failure of two programs that differ in @inline alone and give different outcomes. A
    program that takes the @inline one for a function value is refused, as it is meant to be."""
    if a.status not in ("ok", "refused") or b.status not in ("ok", "refused"):
        return None
    if a.status == b.status and (a.status == "refused" or a.outcome == b.outcome) or "is @inline, a macro" in b.outcome:
        return None
    kind = "the twins differ"
    if a.status != b.status:
        only, refused = ("def", b) if a.status == "ok" else ("@inline def", a)
        message = re.sub(r"\d+|program\.\S+", "#", refused.outcome)
        kind = f"only the {only} is accepted: {message[:60]}"
    return Failure(a, "twins", kind, f"def:\n{a.outcome}@inline:\n{b.outcome}")


def twins(pairs, tool, workers):
    """The failures of the pairs of programs that differ in @inline alone, by number; none for one
    whose body reads the value at the call, which only the @inline one has: its definition is then
    as that of a def with one more last parameter the body starts with."""
    found = {i: f for i, (a, b) in enumerate(pairs) if (f := of_twins(a, b))}
    alone = {i: running.Program("\n".join(pairs[i][1].source.rstrip().split("\n")[:-1])) for i in found}
    given = {i: running.Program(re.sub(r"^\(def @inline \(z([^)]*(?:\([^)]*\))*[^)]*)\) ", r"(def (z\1 gv) gv |> ", p.source, flags=re.M)) for i, p in alone.items()}
    running.examine(tool, [*alone.values(), *given.values()], workers)
    for i, p in alone.items():
        head = re.search(r"^\(def @inline \(z([^)]*)\)", p.source, re.M)
        of = next((s for s in p.signatures if s.startswith("@inline (program.z")), None)
        if head and of and len(names(of)) > len(names(head[0] + ")")) or p.status == given[i].status == "refused":
            del found[i]
    return found


def names(head):
    """The parameters of the first function written in `head` with its types."""
    depth, at, out = 0, head.index("(z" if "(z" in head else "(program.z"), []
    for word in head[at:].split():
        if depth == 1:
            out.append(word)
        depth += word.count("(") - word.count(")")
        if depth <= 0:
            break
    return out


def of_rust(p, error):
    return Failure(p, "rustc", error.kind, error.text)


def of_compiled(p, outcome):
    return Failure(p, "compiled", "the compiled program differs", f"interpreted:\n{p.outcome}compiled:\n{outcome}")


def inlined(source):
    return re.sub(r"^\(def \(z ", "(def @inline (z ", source, flags=re.M)


def failures(sources, stage, tool, seen, workers):
    """The failures of `sources` at `stage`, by number."""
    ps = [running.Program(s) for s in sources]
    running.examine(tool, ps, workers)
    if stage == "run":
        found = {i: of_run(p) for i, p in enumerate(ps)}
    elif stage == "twins":
        inline = [running.Program(inlined(s)) for s in sources]
        running.examine(tool, inline, workers)
        found = twins(list(zip(ps, inline)), tool, workers)
    elif stage == "rustc":
        found = {i: of_rust(ps[i], e) for i, e in rust.check_all(ps, seen, workers).items()}
    else:
        differ, _ = rust.run_compiled(ps, [i for i, p in enumerate(ps) if p.items], workers)
        found = {i: of_compiled(ps[i], o) for i, o in differ.items()}
    return {i: f for i, f in found.items() if f}


def spans(s):
    opened, out = [], []
    for i, c in enumerate(s):
        if c == "(":
            opened.append(i)
        elif c == ")" and opened:
            out.append((opened.pop(), i + 1))
    return out


def smaller(s):
    """Programs shorter than `s`: a group replaced by an atom, by what it holds or by a group in it, a
    step of a pipeline or a line left out."""
    out, groups = set(), spans(s)
    for a, b in groups:
        inner = s[a + 1 : b - 1]
        for r in ["1", "inc", "id", "x", "q", "", inner, *(inner[x:y] for x, y in spans(inner))]:
            out.add(s[:a] + r + s[b:])
    for m in re.finditer(r" \|> ", s):
        before = re.search(r"[^ ()]+$", s[: m.start()])
        starts = [before.start()] if before else []
        out.update(s[:a] + s[m.end() :] for a in starts + [a for a, b in groups if b == m.start()])
        out.update(s[: m.start()] + s[b:] for a, b in groups if a == m.end())
    lines = s.split("\n")
    out.update("\n".join(lines[:i] + lines[i + 1 :]) for i in range(len(lines)))
    return sorted((x for x in out if x.strip() and len(x) < len(s)), key=lambda x: (len(x), x))


def reduce(failure, tool, seen, workers):
    """The failure of the same kind of the smallest program found in LIMIT seconds."""
    end, size = time.monotonic() + LIMIT, 64 if failure.stage in ("rustc", "compiled") else 10000
    source = generate.own(failure.program.source)
    options = smaller(source)
    while options and time.monotonic() < end:
        tried, options = options[:size], options[size:]
        found = failures([generate.whole(s) for s in tried], failure.stage, tool, seen, workers)
        same = [i for i, f in found.items() if f.kind == failure.kind]
        if same:
            source, failure = tried[min(same)], found[min(same)]
            options = smaller(source)
    return failure
