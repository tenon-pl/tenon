"""Runs random libraries (library.py) through `tenonc build` and `tenonc tenon` and tells what is wrong.

The Rust of many libraries is the modules of one crate. `tenonc` writes the crate of each program and of
each `tenon`, given a cargo that is not there, and one cargo builds the `main.rs` of them all as the
executables of one package, so each is built alone and an error is of one library. What fails there, and
every library with a mistake, goes through `tenonc` and its own cargo, whose messages are judged.
"""
import copy
import json
import os
import queue
import random
import re
import shutil
import time
from concurrent.futures import ThreadPoolExecutor

import library
import mistakes
from programs import HERE, ROOT, TIMEOUT, WORK, run

PLACE = WORK / "libraries"
TARGETS = WORK / "library-targets"
EXE = ".exe" if os.name == "nt" else ""
NO_CARGO = "no-such-cargo"
READ = f"cannot run {NO_CARGO}: entity not found"
BUILD_LIMIT, TOOL_LIMIT, RUN_LIMIT = 900, 60, 20
# The free space a batch is started with, and what a full disk says, which is no finding.
SPACE = 4 << 30
FULL = re.compile(r"No space left on device|no storage space|not enough space on the disk|os error (28|112)")
# What tenonc tenon says of an item that docs/tenonc.md section 7 lists.
NOT_IN_PROCESS = "does not run in process", "runs in process only as"
# The errors of the docs that have no place in a source.
PLACELESS = re.compile(r"@structural says|holds a tuple of \d+ positions|crate \"|is the source|is read from")
# The place of an error in a source, of one a program imports or of one installed (docs/errors.md section 0).
PLACED = re.compile(r"(?:\S*/)?(\w+)\.tn:(\d+):(\d+): ")
# What a reason of docs/tenonc.md section 3.3 does not name: parts of the code that tenonc writes.
INTERNAL = re.compile(r"Host<|StepFn|Form(ed|Out|Part|Deep|Owned)<|AsIs<|Carrying<|Rc<|: (tenon_lang::)?Foreign`|rt::[A-Z](?!ord|loat)")
# The types a function is passed as, which the Rust function is to name.
HELD_AS = re.compile(r"is passed as `Step<.*?>`, which")
CARGO = re.compile(r"\s*(Compiling|Finished|Blocking|Locking|Adding|Updating|Checking) ")
NAMED = re.compile(r"(?:\S+\.tn:\d+:\d+: )?(?:@prefix )?l\d+[xs]?\.")
# The item that an error of the build is of: its name, or the trait, type and method of an implementation.
OF_ITEM = re.compile(r"(?:\S+\.tn:\d+:\d+: )?(?:@prefix )?(\w+)\.(?:\((\w+) (.*?)\)\.)?(\S+): the Rust ")


class Finding:
    """`stage` is where it shows, `kind` the same for findings alike, `text` what happens."""

    def __init__(self, stage, kind, text):
        self.stage, self.kind, self.text = stage, kind, text

    def key(self):
        return self.stage, self.kind


class Case:
    """A library to run, named `id` in the files: what `tenonc build` and `tenonc tenon` said, the executables
    and what they gave. Each command reads the files in a directory of its own, the twin's another library."""

    def __init__(self, id, lib):
        self.id, self.lib, self.finding = id, lib, None
        self.said, self.ran = {}, {}
        self.mistake = getattr(lib, "mistake", None)

    def directory(self, twin):
        return PLACE / f"{self.id}{'w' * twin}"

    def find(self, stage, kind, text):
        if not self.finding:
            self.finding = Finding(stage, alike(kind), text)


def alike(message):
    """`message` without the names and numbers of one library; of a function that does not fit, the reason."""
    if unfit := re.match(r"(.*?: )?(?:@prefix )?l\d+[xs]?\..*? does not fit the declaration .*?: (there is no such .*|its (?:parameter|result) .*|it (?:gives|is) .*|the number of .*|the trait bound .*)", message):
        message = (unfit.group(1) or "") + re.sub(r" for .*? is (?=`|written|@|a Rust)", " is ", unfit.group(2))
    message = re.sub(r"`[^`]*`", lambda m: "the context" if "Cx<" in m.group(0) and "Host<" not in m.group(0) else "`_`", message)
    return re.sub(r"\b[a-z]{0,6}\d+\w*|\d+", "#", message)[:160]


def shared(target):
    """The environment with which cargo keeps all it builds in `target`, whatever build-dir the user's config names."""
    return {"CARGO_TARGET_DIR": str(target), "CARGO_BUILD_BUILD_DIR": str(target)}


def build_tenonc():
    """Builds `tenonc` and gives its path."""
    target = WORK / "tool"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_PROFILE_DEV_OPT_LEVEL="1", CARGO_INCREMENTAL="0")
    code, _, err = run(["cargo", "build", "--quiet", "-p", "tenon-rust", "--bin", "tenonc"], BUILD_LIMIT, cwd=ROOT, env=env)
    if code:
        raise SystemExit(f"tenonc does not build:\n{err}")
    return target / "debug" / f"tenonc{EXE}"


def made(seed, number, share, without, gaps):
    """The library `number`, one in `share` of them with a mistake."""
    lib = library.Library(seed, number, gaps)
    if without:
        left = re.compile(rf"\b({'|'.join(without)})\b")
        lib = cut(lib, *({i for i, x in enumerate(texts) if left.search(x)} for texts in ([i.texts[0] for i in lib.items], lib.lines)))
    lib.without = without
    r = random.Random(f"{seed}.{number}.mistake")
    return mistakes.make(lib, r) if r.random() < share else lib


class Runner:
    def __init__(self, workers):
        self.tenonc, self.workers = build_tenonc(), workers
        self.env = dict(os.environ, CARGO_PROFILE_DEV_DEBUG="0", CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_STRIP="symbols", CARGO_TERM_COLOR="never")
        self.targets = queue.Queue()
        self.count = max(1, workers // 4)
        for k in range(self.count):
            self.targets.put(TARGETS / f"t{k}")
        self.seconds = {}

    def timed(self, name, f, *args):
        start = time.perf_counter()
        r = f(*args)
        self.seconds[name] = self.seconds.get(name, 0) + time.perf_counter() - start
        return r

    def each(self, f, xs, workers=None):
        with ThreadPoolExecutor(workers or self.workers) as pool:
            return list(pool.map(f, xs))

    # What the commands are given.

    def write(self, cases):
        """The crate of the cases' libraries and each one's files."""
        if shutil.disk_usage(WORK).free < SPACE:
            raise SystemExit(f"less than {SPACE >> 30} GB are free at {WORK}")
        src = PLACE / "crate" / "src"
        src.mkdir(parents=True)
        path = lambda p: json.dumps(p.as_posix())
        (src.parent / "Cargo.toml").write_text(
            f'[package]\nname = "{library.CRATE}"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\n'
            f"tenon-lang = {{ path = {path(ROOT)}, default-features = false }}\ntenon-std = {{ path = {path(ROOT / 'tenon-std')}, default-features = false }}\n[workspace]\n"
        )
        util = (HERE / "src" / "library.rs").read_text(encoding="utf-8")
        if "dict" in cases[0].lib.without:
            util = re.sub(r"^impl[^\n]* for tenon_std::Dict.*?^}\n", "", util, flags=re.S | re.M)
        (src / "util.rs").write_text(util, encoding="utf-8", newline="\n")
        texts = {}
        for c in cases:
            for twin in (False, True)[: 1 + c.lib.twinned]:
                texts[c.lib.name + "w" * twin] = c.lib.rust_text[twin]
                d = c.directory(twin)
                d.mkdir()
                sources = c.lib.sources(twin)
                if edit := getattr(c.lib, "edit", None):
                    sources[c.lib.name] = edit(sources[c.lib.name])
                for m, text in sources.items():
                    (d / f"{m}.tn").write_text(text, encoding="utf-8", newline="\n")
                (d / f"{self.program(c)}.tn").write_text(c.lib.program(), encoding="utf-8", newline="\n")
        for m, text in texts.items():
            (src / f"{m}.rs").write_text(text, encoding="utf-8", newline="\n")
        (src / "lib.rs").write_text("#![allow(warnings)]\npub mod util;\n" + "".join(f"pub mod {m};\n" for m in texts), newline="\n")

    def program(self, c):
        return f"p{c.id}"

    def command(self, c, which, twin=False):
        if which == "build":
            return ["build", f"{self.program(c)}.tn", "-o", "build", "--debug"]
        return ["tenon", *(f"{m}.tn" for m in c.lib.modules()), "--name", f"t{c.id}{'w' * twin}", "-o", "tenon", "--debug"]

    # What a command says.

    def judge(self, c, which, code, err, accepted):
        """Whether the command succeeded, or got as far as to say `accepted`; a finding of the case where it did not end as the docs say."""
        if FULL.search(err):
            raise SystemExit(f"the disk is full:\n{err[-1000:]}")
        if code == 0 or accepted and err.strip() == accepted:
            return True
        if code == TIMEOUT:
            c.find(which, "hang", err[-2000:])
        elif "panicked at" in err or code != 1:
            c.find(which, "panic: " + next((x for x in err.split("\n") if "panicked" in x), f"exit code {code}"), err[-3000:])
        else:
            self.judge_error(c, which, err)
        return False

    def judge_error(self, c, which, err):
        lines = [x for x in quiet(err).rstrip().split("\n") if not CARGO.match(x)]
        c.said[which] = "\n".join(lines)
        unfit = re.search(r"cargo build of \S+ failed", lines[-1])
        if any(x in err for x in NOT_IN_PROCESS) and which == "tenon":
            return
        if not c.mistake:
            c.find(which, f"refused: {re.sub(r'^.*?:[0-9]+:[0-9]+: ', '', lines[0])}", err[-4000:])
            return
        said = "\n".join(lines[:-1] if unfit else lines)
        if unfit:
            raw = [x for x in lines[:-1] if not NAMED.match(x)]
            if raw or len(lines) == 1:
                c.find(which, f"an error of rustc or cargo: {raw[0] if raw else 'nothing said'}", err[-4000:])
            if c.mistake.why and not raw and not re.search(c.mistake.why, said):
                c.find(which, f"the mistake is not told ({c.mistake.name}): {lines[0]}", err[-4000:])
            if not raw and (x := self.of_another(c, lines[:-1])):
                c.find(which, f"an error of an item without a mistake ({c.mistake.name}): {x}", err[-4000:])
            for x in (x for x in lines[:-1] if INTERNAL.search(HELD_AS.sub("", x))):
                c.find(which, f"the error names what tenonc writes ({c.mistake.name}): {x.split(') ', 1)[-1]}", err[-4000:])
        elif place := PLACED.match(said):
            module, line, column = place.group(1), int(place.group(2)), int(place.group(3))
            if c.mistake.refused and c.mistake.name != "paren" and (item := getattr(c.mistake, "item", None)):
                text = (c.directory(False) / f"{c.lib.name}{item.module}.tn").read_text(encoding="utf-8")
                part = item.texts[0].split("\n")
                first, last = (text[: f(p)].count("\n") + 1 if p in text else 0 for f, p in ((text.index, part[0]), (text.rindex, part[-1])))
                if last and (module != f"{c.lib.name}{item.module}" or not first <= line <= last):
                    c.find(which, f"another place ({c.mistake.name}): {said}", f"{err[-4000:]}\nthe mistake is at lines {first} to {last}")
                elif last and c.mistake.word and not text.split("\n")[line - 1][column - 1 :].startswith(c.mistake.word):
                    c.find(which, f"not at the word that is wrong ({c.mistake.name}): {said}", err[-4000:])
        elif not PLACELESS.search(said):
            c.find(which, f"no place ({c.mistake.name}): {re.sub(r'(unclosed form).*', r'\1', said, flags=re.S)}", err[-4000:])
        if c.mistake.said and not PLACED.match(said) and not any(re.search(rf"(?<!\w){re.escape(w)}(?!\w)", said) for w in c.mistake.said):
            c.find(which, f"the item is not named ({c.mistake.name}): {re.sub(r'^.*?:[0-9]+:[0-9]+: ', '', said)}", err[-4000:])

    def of_another(self, c, lines):
        """The first of the build's errors `lines` that is neither of the item with the mistake nor of one that
        names what it defines."""
        item = getattr(c.mistake, "item", None)
        if not item:
            return None
        names = re.compile("|".join(rf"(?<!\w){re.escape(n)}(?!\w)" for n in item.names) or "(?!)")
        for x in lines:
            if not (of := OF_ITEM.match(x)):
                continue
            module, trait, _, name = of.groups()
            head = rf"\(impl (?:@structural )?\({trait} " if trait else rf"\((?:extern|foreign) .*?(?<![\w.]){re.escape(name)}(?!\w)"
            texts = [i.texts[0] for i in c.lib.items if i is item or re.search(head, i.texts[0])]
            if module.rstrip("xs") != c.lib.name or not any(t == item.texts[0] or names.search(t) for t in texts if re.search(head, t)):
                return x
        return None

    def read_only(self, c):
        """The commands of `c` up to the build: which succeed."""
        env = dict(os.environ, CARGO=NO_CARGO)
        good = []
        for which, twin in [("build", False), ("tenon", False)] + [("tenon", True)] * (c.lib.twinned and not c.mistake):
            code, _, err = run([self.tenonc, *self.command(c, which, twin)], TOOL_LIMIT, cwd=c.directory(twin), env=env)
            if self.judge(c, which, code, err, READ):
                good.append((which, twin))
        refused = any(x in c.said.get("tenon", "") for x in NOT_IN_PROCESS)
        if c.lib.twinned and not c.mistake and not refused:
            c.find("tenon", "taken though it does not run in process", c.said.get("tenon", "no error"))
        if c.mistake:
            self.judge_both(c, {which for which, twin in good if not twin}, refused)
        return good

    def judge_both(self, c, good, not_in_process):
        """What both commands say of a mistake: the same, or that the item does not run in process."""
        both = [w for w in ("build", "tenon") if w not in good]
        if both == ["build"] and c.said.get("build", "").startswith(f"{self.program(c)}.tn:"):
            return
        if len(both) == 1 and not (both == ["tenon"] and not_in_process):
            c.find(both[0], f"only this command refuses it ({c.mistake.name}): {re.sub(r'^.*?:[0-9]+:[0-9]+: ', '', c.said.get(both[0], ''))}", c.said.get(both[0], ""))
        elif len(both) == 2 and not not_in_process and c.said.get("build") != c.said.get("tenon"):
            c.find("tenon", f"the commands differ ({c.mistake.name})", f"build:\n{c.said.get('build')}\ntenon:\n{c.said.get('tenon')}")
        elif "build" in good and c.mistake.refused:
            c.find("build", f"a mistake is taken: {c.mistake.name}", "no error before the build")

    def whole(self, c, which, twin=False):
        """Runs the command with its own cargo: the executable, or none."""
        target = self.targets.get()
        try:
            code, out, err = run([self.tenonc, *self.command(c, which, twin)], BUILD_LIMIT, cwd=c.directory(twin), env=dict(self.env, **shared(target), CARGO_BUILD_JOBS="4"))
            if not self.judge(c, which, code, err, None):
                return None
            exe = c.directory(twin) / f"{which}-alone{EXE}"
            shutil.move(out.strip(), exe)
            return exe
        finally:
            for name in (self.program(c), f"t{c.id}", f"t{c.id}w"):
                self.forget(target, name)
            self.targets.put(target)

    def forget(self, target, name):
        """Removes what cargo, of one layout or another, keeps of the package or executable `name`."""
        for p in [*(target / "debug" / "deps").glob(f"{name}-*"), *(target / "debug").glob(f"{name}*"), *(target / "debug" / ".fingerprint").glob(f"{name}-*"), target / "debug" / "build" / name]:
            shutil.rmtree(p, ignore_errors=True) if p.is_dir() else p.unlink(missing_ok=True)

    # The build of many.

    def build(self, mains):
        """Builds each of `mains`, a `main.rs` by its name, as an executable: the names of those built."""
        bins = PLACE / "bins" / "src" / "bin"
        bins.mkdir(parents=True, exist_ok=True)
        path = lambda p: json.dumps(p.as_posix())
        (PLACE / "bins" / "Cargo.toml").write_text(
            f'[package]\nname = "librarybins"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\n{library.CRATE} = {{ path = "../crate" }}\n'
            f"tenon-lang = {{ path = {path(ROOT)}, default-features = false }}\ntenon-std = {{ path = {path(ROOT / 'tenon-std')}, default-features = false }}\n[workspace]\n"
        )
        for name, file in mains.items():
            shutil.copy(file, bins / f"{name}.rs")
        target = self.targets.get()
        try:
            code, out, err = run(["cargo", "build", "--bins", "--keep-going", "--message-format=json", f"-j{self.workers}"], BUILD_LIMIT, cwd=PLACE / "bins", env=dict(self.env, **shared(target)))
            if FULL.search(out) or FULL.search(err):
                raise SystemExit(f"the disk is full:\n{err[-1000:]}")
            if code == TIMEOUT:
                raise SystemExit("the build of the libraries takes too long")
            built = {}
            for m in map(json.loads, filter(None, out.splitlines())):
                if m["reason"] == "compiler-artifact" and m.get("executable"):
                    name = m["target"]["name"]
                    built[name] = PLACE / f"{name}{EXE}"
                    shutil.move(m["executable"], built[name])
                elif m["reason"] == "compiler-message" and m["message"]["level"] == "error" and m["target"]["name"] == library.CRATE:
                    raise SystemExit(f"the Rust of the libraries does not compile:\n{m['message']['rendered']}")
            if not built and code and "could not compile" not in err:
                raise SystemExit(f"cargo fails:\n{err[-4000:]}")
            return built
        finally:
            self.forget(target, "librarybins")
            for name in mains:
                self.forget(target, name)
            self.targets.put(target)

    # What the executables give.

    def execute(self, c, exe, which, twin=False):
        d = c.directory(twin)
        command = [exe] if which == "build" else [exe, f"{self.program(c)}.tn"]
        code, out, err = run(command, RUN_LIMIT, cwd=d)
        c.ran[which] = code, out, err if which == "build" else quiet(err)
        if code == TIMEOUT:
            c.find(which, "the program hangs", err[-2000:])
        elif code not in (0, 1) or "panicked at" in err:
            c.find(which, "the program panics: " + next((x for x in err.split("\n") if "panicked" in x), f"exit code {code}"), err[-3000:])

    def compare(self, c):
        """The outcomes of the compiled program and of the one run in process are alike: the same output, and
        where it fails the same message, which in process has the place and the function before it."""
        if c.finding or len(c.ran) < 2:
            return
        (a, out, err), (b, out2, err2) = c.ran["build"], c.ran["tenon"]
        if (a, out) == (b, out2) and alike_errors(err, err2, a):
            return
        k = next((i for i, (x, y) in enumerate(zip(err.split("\n"), err2.split("\n"))) if x != y), 0)
        first = (err.split("\n")[k], err2.split("\n")[k])
        kind = "one fails" if a != b else "both fail, not alike" if a else "the outputs differ"
        c.find("run", kind if not a and not b else f"{kind}: {' / '.join(x for x in first if not x.startswith('k'))}", f"compiled ({a}):\n{out}{err}\nin process ({b}):\n{out2}{err2}")

    def test(self, cases, sample=0):
        """Runs `cases` whole; `sample` of the right ones are also built by `tenonc` itself. Nothing it
        writes is left but the dependencies built."""
        shutil.rmtree(PLACE, ignore_errors=True)
        try:
            return self.run_all(cases, sample)
        finally:
            shutil.rmtree(PLACE, ignore_errors=True)

    def run_all(self, cases, sample):
        self.timed("write", self.write, cases)
        good = dict(zip([c.id for c in cases], self.timed("read", self.each, self.read_only, cases)))
        right = [c for c in cases if not c.mistake]
        mains, wanted = {}, []
        for c in right:
            for which, twin in good[c.id]:
                if not c.finding:
                    name = self.program(c) if which == "build" else f"t{c.id}{'w' * twin}"
                    mains[name] = c.directory(twin) / which / "src" / "main.rs"
                    wanted.append((c, which, twin, name))
        built = self.timed("build", self.build, mains) if mains else {}
        again = [w for w in wanted if w[3] not in built]
        chosen = {c.id for c in right[:sample]}
        rest = [(c, which, False) for c in cases if c.mistake and not c.finding for which, twin in good[c.id] if not twin and not any(x in c.said.get("tenon", "") for x in NOT_IN_PROCESS) or which == "build"]

        def alone(w):
            c, which, twin = w[:3]
            exe = self.whole(c, which, twin)
            if exe and not c.mistake and c.id not in chosen:
                c.find(which, "tenonc builds what does not build with others", "")
            elif exe and (c.mistake or c.id in chosen):
                self.execute(c, exe, which, twin)
                if c.id in chosen and w[3] in built:
                    before = c.ran[which]
                    self.execute(c, built[w[3]], which, twin)
                    if before != c.ran[which]:
                        c.find(which, "two builds of it differ", f"{before}\n{c.ran[which]}")

        start = [w for w in wanted if w[0].id in chosen and w[3] in built]
        self.timed("tenonc", self.each, alone, again + rest + start, self.count)
        self.timed("run", self.each, lambda w: self.execute(w[0], built[w[3]], *w[1:3]), [w for w in wanted if w[3] in built and w[0].id not in chosen])
        for c in cases:
            self.compare(c)
            if c.mistake and not c.finding and c.mistake.refused and "build" in c.ran:
                c.find("build", f"a mistake is taken: {c.mistake.name}", str(c.ran["build"]))
            if c.mistake and "build" not in c.ran and "tenon" in c.ran and not c.finding and not c.said.get("build", "").startswith(f"{self.program(c)}.tn:"):
                c.find("build", f"only this command refuses it ({c.mistake.name})", c.said.get("build", ""))
        return cases


def quiet(err):
    """What is written to stderr without the warnings, which `tenonc` gives when it compiles."""
    return "".join(x for x in err.splitlines(True) if not re.match(r"(\S+: )?warning: ", x))


def alike_errors(compiled, in_process, code):
    if code == 0:
        return compiled == in_process
    a, b = compiled.rstrip("\n").split("\n"), in_process.rstrip("\n").split("\n")
    last = re.sub(r"^\S+\.tn:\d+:\d+: ", "", b[-1])
    bare = re.sub(r"^(@prefix )?l\d+[xs]?\.(\(\w+ (\(.*?\)|\[.*?\]|\w+)\)\.)?\S+: ", "", last)
    # A literal that is not converted is named before its message.
    bare = re.sub(r"^[\d.]+q\d+: (l\d+\.j\d+: )?", "", bare)
    ours = re.sub(r"^\S+\.tn:\d+:\d+: ", "", a[-1])
    return a[:-1] == b[:-1] and ours in (last, bare)


def case_of(lib, id=None):
    """`lib` as a case; its Rust is kept whole where its items are cut."""
    if not hasattr(lib, "rust_text"):
        lib.rust_text = lib.rust_module(), lib.rust_module(True) if lib.twinned else ""
    return Case(id or lib.name[1:], lib)


def cut(lib, items, lines):
    """`lib` without the items and program lines of those numbers, and without those that name what is gone."""
    small = copy.copy(lib)
    whole = {n for i in lib.items for n in i.names} | {n for x in lib.lines for n in defined(x)}
    small.items = [x for i, x in enumerate(lib.items) if i not in items]
    small.lines = [x for i, x in enumerate(lib.lines) if i not in lines]
    while True:
        gone = whole - {n for i in small.items for n in i.names} - {n for x in small.lines for n in defined(x)}
        if not gone:
            return small
        names = re.compile("|".join(rf"(?<![\w<>|&*+~^.!/=-]){re.escape(n)}(?![\w<>|&*+~^.!/=-])" for n in gone))
        kept = [i for i in small.items if not names.search(i.texts[0])], [x for x in small.lines if not names.search(x)]
        if kept == (small.items, small.lines):
            return small
        small.items, small.lines = kept


def defined(line):
    """The names a line of the program defines."""
    m = re.match(r"\(def (?:@\w+ )?\((\w+)|(\w+) =", line)
    if m:
        return [m.group(1) or m.group(2)]
    return ["gfull", "gnone"] if line.startswith("(type") else []


def reduce(runner, case, limit=240):
    """The case of the same finding with the fewest items and lines found in `limit` seconds."""
    end, best, key = time.monotonic() + limit, case, case.finding.key()
    size = max(len(case.lib.items), len(case.lib.lines))
    while time.monotonic() < end:
        lib = best.lib
        parts = [("items", k) for k in range(len(lib.items)) if lib.items[k] is not getattr(case.mistake, "item", None)] + [("lines", k) for k in range(len(lib.lines))]
        if not parts:
            break
        chunks = [parts[i : i + size] for i in range(0, len(parts), size)]
        smaller = [cut(lib, {k for p, k in c if p == "items"}, {k for p, k in c if p == "lines"}) for c in chunks]
        cases = [case_of(s, f"{case.id}r{i}") for i, s in enumerate(smaller)]
        runner.test(cases)
        same = [c for c in cases if c.finding and c.finding.key() == key]
        if same:
            best = min(same, key=lambda c: len(c.lib.items) + len(c.lib.lines))
        elif size == 1:
            break
        else:
            size = max(1, size // 2)
    return best


def written(case):
    """The files of a case, its Rust cut to what its items name."""
    lib = case.lib
    out = []
    for m, text in lib.sources().items():
        edit = getattr(lib, "edit", None)
        out.append(f"# {m}.tn\n{edit(text) if edit and m == lib.name else text}")
    out.append(f"# {Runner.program(None, case)}.tn\n{lib.program()}")
    out.append(f"// {lib.name}.rs, with src/library.rs as crate::util\n{lib.rust_module()}")
    return "\n".join(out)


def gist(case):
    """The lines of a finding's text that say most."""
    lines = [x for x in case.finding.text.split("\n") if x and not CARGO.match(x)]
    if case.finding.stage == "run":
        (_, _, a), (_, _, b) = case.ran["build"], case.ran["tenon"]
        pairs = [(x, y) for x, y in zip(a.split("\n"), quiet(b).split("\n")) if x != y]
        lines = [f"{x}\n{y}" for x, y in pairs]
    return "\n".join(lines[:2])[:1200]


def became(case):
    """What became of a case, in a word or two."""
    if case.finding:
        return "with a finding"
    if not case.mistake:
        return "of a right library alike, failing" if case.ran["build"][0] else "of a right library alike"
    if "build" in case.ran:
        return "taken with a mistake, alike"
    return "refused with a mistake" if case.said else "with a mistake taken"
