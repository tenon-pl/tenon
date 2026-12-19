"""One mistake made in the declaration of a right library (library.py)."""
import re

import library


class Mistake:
    """`name` the kind; `said` the names of which an error of it gives one; `refused` whether the docs say it
    is an error, so that no command takes it; `why` what a reason of the build (docs/tenonc.md 3.3) says of it;
    `word` what is written at the place of an error of it, where one word is wrong."""

    def __init__(self, name, said, refused=False, why="", word=""):
        self.name, self.said, self.refused, self.why, self.word = name, said, refused, why, word


def closed(text, at):
    """The place after the parenthesis that closes the one at `at`."""
    depth, quoted = 0, False
    for i in range(at, len(text)):
        quoted ^= text[i] == '"' and text[i - 1] != "\\"
        if not quoted:
            depth += (text[i] == "(") - (text[i] == ")")
            if depth == 0:
                return i + 1
    raise ValueError(text)


def terms(text):
    """The words and groups of `text`, split at the spaces outside brackets."""
    out, depth, word = [], 0, ""
    for c in text:
        depth += (c in "([") - (c in ")]")
        if c == " " and depth == 0:
            out.append(word)
            word = ""
        else:
            word += c
    return [w for w in out + [word] if w]


class Extern:
    """An `(extern ...)` in the text of an item, taken apart: its attributes, its name, its parameters (a
    list of words each, the last NAME:TYPE) and its result with what follows."""

    def __init__(self, text, at):
        self.text, self.at, self.end = text, at, closed(text, at)
        words = terms(text[at + 1 : self.end - 1])[1:]
        k = next(i for i, w in enumerate(words) if w[0] == "(" and words[i - 1] != "@rust")
        self.attributes, head, self.result = words[:k], terms(words[k][1:-1]), words[k + 1 :]
        self.name, self.params, param = head[0], [], []
        for w in head[1:]:
            param.append(w)
            if ":" in w.replace("::", "") and param[-2:-1] != ["@rust"] or param[-2:-1] == ["@literal"]:
                self.params.append(param)
                param = []

    def write(self):
        head = " ".join([self.name, *(w for p in self.params for w in p)])
        return self.text[: self.at] + " ".join(["(extern", *self.attributes, f"({head})", *self.result]) + ")" + self.text[self.end :]


TYPES = ["num", "text", "u8", "f64", "[num]", "[text]", "num?", "(num, text)"]


def another(r, t):
    return r.choice([x for x in TYPES if x != t])


# A type name in a type, not a module's name.
TYPE_NAME = re.compile(r"(?<![\w.])[a-z]\w*(?![\w.])|(?<=\.)[a-z]\w*")


def of_extern(r, text, at):
    """The text with a mistake in its `(extern` at `at`, and the mistake."""
    e = Extern(text, at)
    method = text.startswith("(impl")
    plain = [p for p in e.params if p[0] != "@literal"]
    ways = ["path", "word", "attribute", "result", "paren"]
    ways += ["more", "twice"] * bool(plain) + ["type", "type"] * bool(plain) + ["unknown"] * 2 + ["fewer"] * bool(plain)
    ways += ["pure", "pure"] * (method and "@pure" in e.attributes)
    marks = [p for p in plain if p[0] in ("@mut", "@closure", "@tail")]
    functions = [p for p in plain if "->" in p[-1]]
    ways += ["tail"] * 4 * bool(functions) + ["unmarked"] * 3 * bool(marks) + ["mut", "rust"] * (bool(plain) and not method)
    way, refused = r.choice(ways), method
    p = r.choice(plain) if plain else None
    said, why = [e.name], ""
    match way:
        case "path":
            e.attributes = [w for i, w in enumerate(e.attributes) if w != "@rust" and (i == 0 or e.attributes[i - 1] != "@rust")]
            path = r.choice(["randlibs::util::nothing", "randlibs::nothing::f", "randlibs::util::Square", "nowhere::f", "tenon_lang::rt::eq", "randlibs::util::mix", "std::time::Duration"])
            e.attributes += ["@rust", path]
            refused = False
        case "word":
            where = r.choice(["end", "head", "start"])
            # Alone after the head it is the result's type, a type variable.
            refused = where != "end" or bool(e.result)
            if where == "end":
                e.result.append("junk")
            elif where == "head":
                e.params.append(["junk"])
            else:
                e.attributes.insert(0, "junk")
            said.append("junk")
        case "attribute":
            e.attributes.append(r.choice(["@kept", "@at", "@prefix"]))
            said += [e.attributes[-1]]
            refused = e.attributes[-1] == "@kept"
        case "result":
            e.result = [] if e.result and r.random() < 0.3 else [another(r, " ".join(e.result)), *e.result[1:]]
        case "paren":
            text = e.write()
            k = r.choice([i for i, c in enumerate(text) if c in "()"])
            return text[:k] + text[k + 1 :], Mistake("paren", [], True)
        case "more":
            e.params.insert(r.randrange(len(e.params) + 1), ["more:num"])
        case "fewer":
            e.params.remove(p)
        case "twice":
            e.params.append(list(p))
            said.append(p[-1].split(":")[0])
        case "type":
            name, _, t = p[-1].partition(":")
            p[-1] = f"{name}:{another(r, t)}"
            said.append(name)
        case "unknown":
            # One name of a type, at any place: another, or one a letter away.
            result = " ".join(e.result)
            places = [(q, m) for q in plain for m in TYPE_NAME.finditer(q[-1], q[-1].index(":") + 1)]
            places += [(None, m) for m in TYPE_NAME.finditer(result, 0, len(result.partition(" where ")[0]))]
            q, m = r.choice(places) if places else (None, None)
            if m:
                name = m.group() + m.group()[-1] if len(m.group()) > 2 and r.random() < 0.5 else "nope"
                t = m.string[: m.start()] + name + m.string[m.end() :]
                if q:
                    q[-1] = t
                else:
                    e.result = [t]
                said, why = [name], rf"{name}\b.* is a type variable|{name}, a type variable|with a type variable"
        case "pure":
            e.attributes.remove("@pure")
        case "tail":
            # @tail left out, or written where the function calls its parameter itself.
            q = r.choice(functions)
            why = "@tail"
            if "@tail" in q:
                q.remove("@tail")
            else:
                q[:-1] = ["@tail"]
        case "unmarked":
            del r.choice(marks)[0]
        case "mut":
            p.insert(0, "@mut")
            said.append(p[-1].split(":")[0])
        case "rust":
            p[:-1] = [w for w in p[:-1] if w in ("@mut", "@closure", "@tail")] + ["@rust", r.choice(["&str", "i64", "String", "Vec<i64>", "randlibs::Nope", "Vec<", "usize"])]
            said.append(p[-1].split(":")[0])
    return e.write(), Mistake(f"{'method ' * method}{way}", said, refused, why)


def of_impl(r, text):
    """The text of an impl with a mistake in it but not in one method."""
    trait, t = re.match(r"\(impl (?:@structural )?\((\w+) (\(.*?\)|\[a\]|\w+)\)", text).groups()
    first = next(m.start() for m in re.finditer(r"\((extern|def) ", text))
    methods, name = text[first:-1], re.search(r"\((extern|def) .*?\((\S+) ", text)
    said = [trait, t, name.group(2) if name else trait]
    ways = {
        "missing": f"{text[:first].rstrip()})",
        "method twice": f"{text[:-1]} {methods})",
        "extra method": f"{text[:-1]} (extern @rust randlibs::util::mix @pure (other x:num) num))",
        "word in impl": f"{text[:-1]} junk)",
        "trait": text.replace(f"({trait} ", "(nope ", 1),
        "impl twice": f"{text}\n{text}",
        "type of impl": text.replace(f"({trait} {t})", f"({trait} (opt num))", 1),
    }
    way = r.choice(list(ways))
    word = {"extra method": "other", "word in impl": "junk", "trait": "nope", "type of impl": "(opt num)"}.get(way, "")
    return ways[way], Mistake(way, said + re.findall(r"\w+", word)[:1], way != "impl twice" or "(def" not in text, word=word)


def of_foreign(r, text, names):
    line = next(x for x in text.split("\n") if x.startswith("(foreign"))
    carrier = line.rstrip(")").split()[-1]
    path = re.search(r"@rust (\S+)", line).group(1)
    ways = {
        "carrier": line.replace(f" {carrier})", f" {r.choice([c for c in ('obj', 'word', 'float', 'str') if c != carrier])})"),
        "no carrier": line.replace(f" {carrier})", " wrd)"),
        "type path": line.replace(path, r.choice(["randlibs::util::Nope", "randlibs::util::mix", "randlibs::util::Figure", "nowhere::T", "std::path::Path", "Vec"])),
        "type twice": f"{line}\n{line}",
        "type word": line[:-1] + " junk)",
        "clone": line.replace("@clone ", "") if "@clone" in line else line.replace("(foreign ", "(foreign @clone "),
        "type name": line.replace(f" {names[0]} ", " num ") if r.random() < 0.3 else line.replace(f" {names[0]} ", " other "),
    }
    way = r.choice(list(ways))
    return text.replace(line, ways[way]), Mistake(way, [names[0], "junk", "wrd", "other", "num"], way in ("no carrier", "type twice", "type word"), word={"no carrier": "wrd", "type word": "junk"}.get(way, ""))


def of_type(r, text, names):
    """A mistake in a sum type."""
    ways = {
        "derive": text.replace("(type ", "(type @derive plus ", 1),
        "tag twice": text.replace(">)", f" | {names[1]}>)", 1),
        "tag type": text.replace(">)", " | gnew: nope>)", 1),
        "sum twice": f"{text}\n{text}",
        "sum word": text.replace(">)", "> junk)", 1),
    }
    way = r.choice(list(ways))
    word = {"derive": "plus", "tag twice": f"{names[1]}>", "tag type": "nope", "sum word": "junk"}.get(way, "")
    return ways[way], Mistake(way, [*names, "nope", "junk", "plus"], way != "sum twice", word=word)


def make(lib, r):
    """`lib` with a mistake, and what it is."""
    held = {o.name for o in lib.owns if o.held}
    choices = [i for i, x in enumerate(lib.items) if not x.texts[0].startswith("(def ")]
    weights = [3 if lib.items[i].texts[0].startswith("(impl") else 2 for i in choices]
    if r.random() < 0.06:
        way = r.choice(["no import", "rust twice", "crate twice", "crate path", "no description"])
        lib.edit = {
            "no import": lambda t: t.replace(f"(import {r.choice(['std.num', 'std.io'])})\n", "", 1),
            "rust twice": lambda t: t.replace("(rust ", f"(rust {library.CRATE}::util)\n(rust ", 1),
            "crate twice": lambda t: re.sub(r"(\(crate .*\n)", r"\1\1", t, count=1),
            "no description": lambda t: t.replace("# One of them.\n", "", 1),
            "crate path": lambda t: t.replace("../crate", "../nowhere", 1),
        }[way]
        lib.mistake = Mistake(way, [], way != "no import")
        return lib
    markable = [x for x in lib.items if re.match(rf"\(impl \((eq|show) ({'|'.join(held)})\) \(extern ", x.texts[0])] if held else []
    if markable and r.random() < 0.08:
        item = r.choice(markable)
        item.texts = item.texts[0].replace("(impl ", "(impl @structural ", 1), item.texts[1]
        lib.mistake = Mistake("structural", [item.texts[0].split("(")[2].split()[1].rstrip(")")], True)
        lib.mistake.item = item
        return lib
    item = lib.items[r.choices(choices, weights)[0]]
    text = item.texts[0]
    externs = [m.start() for m in re.finditer(r"\(extern ", text)]
    if text.startswith("(impl") and (not externs or r.random() < 0.5):
        text, mistake = of_impl(r, text)
    elif "(foreign " in text and "(literal" not in text:
        text, mistake = of_foreign(r, text, item.names)
    elif text.startswith("(type"):
        text, mistake = of_type(r, text, item.names)
    elif text.startswith("(literal") and r.random() < 0.5:
        way = r.choice(["literal function", "literal twice", "literal kind"])
        line = text.split("\n")[0]
        to = {"literal function": re.sub(r"\.\w+\)", ".nothing)", line), "literal twice": f"{line}\n{line}", "literal kind": line.replace("(literal ", "(literal whole ")}[way]
        text, mistake = text.replace(line, to), Mistake(way, [*item.names, "nothing", "whole"], way != "literal twice")
    elif externs and r.random() < 0.93:
        text, mistake = of_extern(r, text, r.choice(externs))
    else:
        text, mistake = f"{text}\n{text}", Mistake("item twice", list(item.names), True)
    item.texts = text, item.texts[1]
    mistake.item = item
    lib.mistake = mistake
    return lib
