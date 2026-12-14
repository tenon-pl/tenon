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


def types(signatures):
    """The types of the parameters of each function by its name, each type variable a `_`."""
    found = {}
    for s in filter(lambda s: "(" in s, signatures):
        name, params, _ = head(s)
        params = dict(p.split(":", 1) for p in params if ":" in p)
        found[re.split(r"[(.]", name)[-1]] = {p: re.sub(r"(?<![\w.])[a-z](?!\w)", "_", t) for p, t in params.items()}
    return found


def written(program):
    """The source of `program` with the types found for the parameters of its own functions written where
    none is; not a type variable, which says nothing of how the parameter is read."""
    found, lines = types(program.signatures), program.source.split("\n")
    for i, line in enumerate(lines):
        if line.startswith("(def ") and line not in generate.PRELUDE:
            start, params, rest = head(line)
            of = found.get(start.split("(")[-1], {})
            params = [p if ":" in p or of.get(p, "_") == "_" else f"{p}:{of[p]}" for p in params]
            lines[i] = " ".join([start, *params]) + rest
    return "\n".join(lines)
