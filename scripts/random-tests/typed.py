"""Programs with the types the check finds for their parameters written."""
import re

import generate


def head(line):
    """What `line`, a definition or a signature, writes before its parameters, those, and what follows."""
    start = re.match(r"(\(def )?(@\w+ )*\(", line).end()
    depth, at, terms = 0, start, []
    for i in range(start, len(line)):
        if depth == 0 and line[i] in " )":
            terms.append(line[at:i])
            at = i + 1
            if line[i] == ")":
                return line[:start] + terms[0], terms[1:], line[i:]
        depth += (line[i] in "([") - (line[i] in ")]")
    raise ValueError(f"no head: {line}")


def is_function(t):
    """Whether the type `t` is written with an arrow outside all parentheses."""
    while "(" in t or "[" in t:
        t = re.sub(r"\([^()\[\]]*\)|\[[^()\[\]]*\]", "", t)
    return "->" in t


def types(signatures):
    """The types of the parameters of each function by its name, each type variable a `_`."""
    found = {}
    for s in filter(lambda s: "(" in s, signatures):
        name, params, _ = head(s)
        # The value at the call, the last one of an @inline function, may have the name of another.
        params = dict(p.split(":", 1) for p in reversed(params) if ":" in p)
        found[re.split(r"[(.]", name)[-1]] = {p: re.sub(r"(?<![\w.])[a-z](?!\w)", "_", t) for p, t in params.items()}
    return found


def written(program, printed=False):
    """The source of `program` with the types found for the parameters of its own functions written where
    none is or where `_` is; not a type variable, which says nothing of how the parameter is read, nor a
    function where `_` is the whole type, which says that it is read as a value. Where `printed`, only those a
    printed program writes: the types without type variables where none is written, of the functions that
    are no @inline, @junction or @convert."""
    hole = r"(?<!\w)_(?!\w)"

    def full(p, of):
        name, _, had = p.partition(":")
        t = of.get(name, "_")
        keep = t == "_" or had and not re.search(hole, had) or had == "_" and is_function(t)
        keep = keep or printed and (had or re.search(hole, t))
        return p if keep else f"{name}:{t}"

    found, lines = types(program.signatures), program.source.split("\n")
    for i, line in enumerate(lines):
        as_written = printed and re.match(r"\(def (@\w+ )*@(inline|junction|convert)\b", line)
        if line.startswith("(def ") and line not in generate.PRELUDE and not as_written:
            start, params, rest = head(line)
            of = found.get(start.split("(")[-1], {})
            lines[i] = " ".join([start, *(full(p, of) for p in params)]) + rest
    return "\n".join(lines)
