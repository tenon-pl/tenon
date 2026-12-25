"""A random Rust library, its declaration in .tn and a program that uses it, all made from a seed.

A function of the Rust library reads a number of what it is given and gives a value made of that
number (src/library.rs), so it may have any signature that docs/tenonc.md sections 3.1 and 3.2 allow.
Where the docs say that an item does not run in process, the library has a twin that does: the same
Rust type declared `@clone obj`, or the item written in Tenon.
"""
import random
import re
from typing import NamedTuple

CRATE = "randlibs"
CX, ERROR = "&tenon_lang::Cx", "tenon_lang::Error"
ARC, PATH, PATHBUF, COW = "std::sync::Arc<str>", "std::path::Path", "std::path::PathBuf", "std::borrow::Cow<str>"
FIGURE = f"Box<dyn {CRATE}::util::Figure>"
INTS = {"num": "i64", "u8": "u8", "u16": "u16", "u32": "u32", "u64": "u64", "i8": "i8", "i16": "i16", "i32": "i32"}
FLOATS = {"f64": "f64", "f32": "f32"}
NUMBERS = INTS | FLOATS
PLAIN = {"obj": ["std::time::Duration", "String", "Vec<i64>", "i64", FIGURE], "word": ["i64", "u16", "i8"], "float": ["f64", "f32"], "str": [ARC, "String"]}
# What a fallible function fails for, and the number a float type makes a NaN of.
BAD, NAN = 13, 11
SYMBOLS = ["<+>", "<~>", "<*>", "<.>", "<|>", "<&>", "</>", "<!>", "~~", "^^", "<=+>", "+++", "<->"]


class Choices(random.Random):
    """The choices of one library. `gaps`: also those that the docs allow and `tenonc` is known to refuse
    (`gap`)."""

    gaps = False

    def chance(self, p):
        return self.random() < p

    def gap(self, p=0.3):
        return self.gaps and self.random() < p


class Ty(NamedTuple):
    """`kind` a number type, text, list, opt, res (a result), tup, dict, own (an `Own`), sum (a `Sum`) or gen (a `Generic`
    and its arguments)."""

    kind: str
    of: tuple = ()


NUM, TEXT = Ty("num"), Ty("text")


class Own:
    """A library type. `path` is what stands for its Rust type until the files are written; `held`
    whether compiled code holds it in an Rc."""

    def __init__(self, name, carrier, clone):
        self.name, self.carrier, self.clone = name, carrier, clone
        self.path = f"\u00ab{name}\u00bb"
        self.held = carrier == "obj" and not clone
        self.eq = self.show = self.ord = self.plus = self.zero = self.display = False


class Sum:
    """A sum type of the library: `tags` from names to the type carried or None."""

    def __init__(self, name, tags):
        self.name, self.tags = name, tags
        self.eq = self.show = self.ord = False


class Generic:
    """A library type of two type parameters."""

    def __init__(self, name):
        self.name, self.eq, self.show = name, False, False


class Item:
    """An item of the .tn and the Rust it names, and the twin's where it has others; `module` what
    follows the library's name in its module's."""

    def __init__(self, text, rust="", names=(), twin=None, twin_rust=None, module=""):
        self.texts = text, text if twin is None else twin
        self.rusts = rust, rust if twin_rust is None else twin_rust
        self.names, self.module = tuple(names), module


class Param(NamedTuple):
    """`written` in the .tn; `takes` whether it takes a value out of its Rc; `fn` the types a function
    parameter takes and the one it gives."""

    name: str
    ty: object
    written: str = ""
    rust: str = ""
    dig: str = ""
    takes: bool = False
    fn: tuple = ()


class Function(NamedTuple):
    """`bad` is the name of the parameter it fails for where it is BAD, `soft` of the one it gives an err for."""

    name: str
    params: tuple
    result: object
    op: str = ""
    bad: object = None
    soft: object = None


def tn(t):
    """`t` as .tn writes it."""
    match t.kind:
        case "list":
            return f"[{tn(t.of[0])}]"
        case "opt":
            return f"{tn(t.of[0])}?"
        case "res":
            return f"(result {tn(t.of[0])} {tn(t.of[1])})"
        case "tup":
            return f"({', '.join(map(tn, t.of))})"
        case "dict":
            return f"(dict.dict {tn(t.of[0])} {tn(t.of[1])})"
        case "own" | "sum":
            return t.of[0].name
        case "gen":
            return f"({t.of[0].name} {' '.join(map(tn, t.of[1:]))})"
    return t.kind


def holds(t, what):
    """Whether `what` holds of `t` or of a type inside it."""
    if what(t):
        return True
    if t.kind == "sum":
        return any(c is not None and t not in c.of and holds(c, what) for c in t.of[0].tags.values())
    return any(isinstance(x, Ty) and holds(x, what) for x in t.of)


def held(t):
    return holds(t, lambda t: t.kind == "own" and t.of[0].held)


def has(t, trait):
    """Whether `t` has an impl of `trait`: eq, show or ord."""
    match t.kind:
        case "own" | "sum":
            return getattr(t.of[0], trait)
        case "gen":
            return trait != "ord" and getattr(t.of[0], trait) and all(has(x, trait) for x in t.of[1:])
        case "list" | "opt" | "dict":
            return trait != "ord" and all(has(x, trait) for x in t.of)
        case "tup":
            return all(has(x, trait) for x in t.of)
        case "res":
            return False
    return True


def inner(r, t):
    """A Rust type that a value of `t` inside a list or an option is passed as."""
    match t.kind:
        case "text":
            return r.choice(["&str", "String", "Box<str>", COW, f"&{PATH}", PATHBUF, ARC])
        case "own":
            return "&" * t.of[0].held + t.of[0].path
        case "list":
            return f"Vec<{inner(r, t.of[0])}>"
        case "opt":
            return f"Option<{inner(r, t.of[0])}>"
        case "res":
            return f"Result<{inner(r, t.of[0])}, {inner(r, t.of[1])}>"
        case "tup":
            return f"({', '.join(inner(r, x) for x in t.of)})"
    return NUMBERS[t.kind]


def dynamic(r, t):
    """`&dyn Display` or `&dyn Debug` where a value of `t` is passed as one."""
    flat = lambda t: t.kind in NUMBERS or t == TEXT or t.kind == "own" and t.of[0].clone
    forms = ["&dyn std::fmt::Display"] if flat(t) else []
    if flat(t) or t.kind in ("list", "opt", "res") and all(map(flat, t.of)):
        forms.append("&dyn std::fmt::Debug")
    return r.choice(forms) if forms else None


def passed(r, t):
    """A Rust type that a value of `t` is passed as (docs/tenonc.md 3.1)."""
    match t.kind:
        case "text":
            return r.choice(["&str", "&str", "String", "&String", "Box<str>", COW, f"&{PATH}", PATHBUF, "&[u8]", "Vec<u8>", ARC, f"&{ARC}"])
        case "own":
            return r.choice(["&", "&", ""]) + t.of[0].path
        case "dict":
            return r.choice(["&", ""]) + compiled(t)
        case "res":
            # One held in an Rc is taken by value too where the result is the parameter.
            half = lambda x: r.choice(["&", ""]) + x.of[0].path if x.kind == "own" and x.of[0].held else inner(r, x)
            return f"{r.choice(['', '', '&'])}Result<{half(t.of[0])}, {half(t.of[1])}>"
        case "tup":
            return f"({', '.join(inner(r, x) if held(x) else passed(r, x) for x in t.of)})"
        case "list" | "opt":
            x, opt = t.of[0], t.kind == "opt"
            if x.kind in NUMBERS:
                return r.choice(["Option<{}>", "Option<&{}>"] if opt else ["Vec<{}>", "&[{}]", "&Vec<{}>"]).format(NUMBERS[x.kind])
            if x == TEXT and opt:
                return f"Option<{r.choice(['&str', 'String', f'&{PATH}', PATHBUF, ARC, f'&{ARC}'])}>"
            if x == TEXT:
                return r.choice(["Vec<&str>", "Vec<String>", f"Vec<{PATHBUF}>", "&[&str]", "&[String]", f"Vec<{ARC}>", f"&[{ARC}]"])
            if x.kind == "own":
                lists = ["Vec<{}>", "&[{}]"] + ["Vec<&{}>"] * x.of[0].held
                return r.choice(["Option<&{}>", "Option<{}>"] if opt else lists).format(x.of[0].path)
            return r.choice(["Option<{}>"] if opt else ["Vec<{}>", "&[{}]"]).format(inner(r, x))
    return r.choice(["", "", "&"]) + NUMBERS[t.kind]


def given(r, t, top=True):
    """A Rust type that a value of `t` is given as (docs/tenonc.md 3.2)."""
    match t.kind:
        case "text":
            return r.choice(["String", "&'static str", "Box<str>", "std::borrow::Cow<'static, str>", PATHBUF, ARC])
        case "own":
            return t.of[0].path
        case "opt":
            return f"Option<{given(r, t.of[0], False)}>"
        case "res":
            error = f"{CRATE}::util::Refused" if t.of[1] == TEXT and r.chance(0.5) else given(r, t.of[1], False)
            return f"Result<{given(r, t.of[0], False)}, {error}>"
        case "tup":
            return f"({', '.join(given(r, x, False) for x in t.of)})"
        case "list":
            x = t.of[0]
            if x.kind == "tup" and len(x.of) == 2 and all(y.kind in INTS for y in x.of):
                return f"std::collections::BTreeMap<{NUMBERS[x.of[0].kind]}, {NUMBERS[x.of[1].kind]}>"
            forms = ["Vec<{}>"] * 3 + ["std::collections::VecDeque<{}>", "[{}; 2]"]
            forms += ["std::collections::BTreeSet<{}>"] * (x.kind in INTS) + ["impl Iterator<Item = {}>"] * top
            return r.choice(forms).format(given(r, x, False))
    return NUMBERS[t.kind]


def owned(r, t):
    """A Rust type that the copy of a `@mut` argument of type `t` is."""
    match t.kind:
        case "text":
            return r.choice(["String", "String", PATHBUF])
        case "own":
            return t.of[0].path
        case "list":
            return f"Vec<{owned(r, t.of[0])}>"
        case "opt":
            return f"Option<{owned(r, t.of[0])}>"
        case "res":
            return f"Result<{owned(r, t.of[0])}, {owned(r, t.of[1])}>"
        case "tup":
            return f"({', '.join(owned(r, x) for x in t.of)})"
    return NUMBERS[t.kind]


def returned(r, t):
    """A Rust type that what a `@closure` function gives is passed as."""
    # Gap: a text in a tuple is passed as an Arc<str> alone.
    if t.kind == "res" or t.kind == "tup" and r.gap():
        return owned(r, t)
    if t.kind in ("list", "opt") and t.of[0] == TEXT:
        return f"{'Vec' if t.kind == 'list' else 'Option'}<{r.choice(['String', PATHBUF, ARC])}>"
    return r.choice(["String", "Box<str>", PATHBUF, ARC]) if t == TEXT else compiled(t).replace("tenon_std::List", "Vec")


def compiled(t):
    """The Rust type compiled code holds a value of `t` as."""
    match t.kind:
        case "text":
            return ARC
        case "own":
            return t.of[0].path
        case "opt":
            return f"Option<{compiled(t.of[0])}>"
        case "res":
            return f"Result<{compiled(t.of[0])}, {compiled(t.of[1])}>"
        case "tup":
            return f"({', '.join(map(compiled, t.of))})"
        case "list":
            return f"tenon_std::List<{compiled(t.of[0])}>"
        case "dict":
            return f"tenon_std::Dict<{compiled(t.of[0])}, {compiled(t.of[1])}>"
    return NUMBERS[t.kind]


def takes(t, rust):
    """Whether the Rust type `rust` takes values of `t` out of their Rc."""
    return held(t) and re.search(r"(?<!&)\u00ab", rust) is not None


def made(rust):
    """Rust that makes a result of the type `rust` of the number `h`."""
    if rust.startswith("impl Iterator<Item = "):
        return f"Vec::<{rust[len('impl Iterator<Item = '):-1]}>::make(h).into_iter()"
    return "Make::make(h)"


A = Ty("a")


def within(t, x):
    """`t` with `x` for the type variable a."""
    return x if t == A else Ty(t.kind, tuple(within(y, x) if isinstance(y, Ty) else y for y in t.of))


def lists(t):
    return Ty("list", (t,))


def opt(t):
    return Ty("opt", (t,))


def res(t, e):
    return Ty("res", (t, e))


# Functions of src/library.rs that are generic in Rust: their parameters, each what is written before its name, the
# name, and its type or that of the function it is; the result; and what the twin's definition of them is, SAME a
# function that gives what it is given, ONE one that gives 1 for an ok and 0 for an err.
GENERIC = {
    "count": ([("", "xs", lists(A))], NUM, "(length xs)"),
    "counted": ([("", "xs", lists(A))], NUM, "(length xs)"),
    "twice": ([("", "x", A)], lists(A), "[x, x]"),
    "last": ([("", "xs", lists(A))], opt(A), "(list.index ((length xs) - 1) xs)"),
    "turned": ([("", "xs", lists(A))], lists(A), "(list.reverse xs)"),
    "flat": ([("", "xs", lists(lists(A)))], lists(A), "(list.flat_map SAME xs)"),
    "first": ([("", "xs", lists(lists(A)))], opt(A), "(list.index 0 (list.flat_map SAME xs))"),
    "either": ([("", "x", opt(A)), ("", "y", A)], A, "(case (some z) z none y x)"),
    "given": ([("", "x", opt(A))], NUM, "(case (some _) 1 none 0 x)"),
    "present": ([("", "xs", lists(opt(A)))], lists(A), "(list.filter_map SAME xs)"),
    "named": ([("", "xs", lists(Ty("tup", (A, TEXT))))], NUM, "(length xs)"),
    "why": ([("", "x", opt(A))], res(A, TEXT), '(case (some z) (ok z) none (err "refused: 3") x)'),
    "is_ok": ([("", "x", res(A, TEXT))], NUM, "(case (ok _) 1 (err _) 0 x)"),
    "oks": ([("", "xs", lists(res(A, TEXT)))], NUM, "(list.sum (list.map ONE xs))"),
    "other": ([("", "x", res(A, NUM))], res(NUM, A), "(case (ok z) (err z) (err e) (ok e) x)"),
    "put": ([("", "x", A), ("@mut ", "y", res(A, NUM))], res(A, NUM), "(case (ok _) (ok x) (err e) (err e) y)"),
    "beside": ([("", "x", Ty("tup", (lists(A), NUM)))], Ty("tup", (lists(A), NUM)), "x"),
    "stored": ([("", "xs", Ty("dict", (NUM, A)))], lists(A), "(dict.values xs)"),
    "kept": ([("", "xs", Ty("dict", (TEXT, lists(A))))], NUM, "(dict.length xs)"),
    "added": ([("", "x", A), ("@mut ", "xs", lists(A))], lists(A), "(list.push x xs)"),
    "swapped": ([("@mut ", "x", opt(A)), ("@mut ", "y", opt(A))], Ty("tup", (opt(A), opt(A))), "(y, x)"),
    "mapped": ([("@closure ", "f", (A, NUM)), ("", "xs", lists(A))], lists(NUM), "(list.map f xs)"),
    "summed": ([("", "f", (A, NUM)), ("", "xs", lists(lists(A)))], NUM, "(list.sum (list.map f (list.flat_map SAME xs)))"),
}
# Those that give a Vec, which a result with a type variable does not take.
OWN_LISTS = ("twice", "turned")
# The same for functions that take the impl of a trait, with their Rust.
WITH_IMPL = {
    "eq": ("x:{0} y:{0}", "num", "x == y", f"<A, E: tenon_std::num::Eq<A>>(cx: {CX}, e: &E, x: A, y: A) -> Result<i64, {ERROR}> {{ e.eq(cx, &x, &y) }}"),
    "ord": ("x:{0} y:{0}", "num", "x < y", f"<A, E: tenon_std::num::Ord<A>>(cx: {CX}, e: &E, x: A, y: A) -> Result<i64, {ERROR}> {{ e.lt(cx, &x, &y) }}"),
    "show": ("x:{0}", "text", '"<" + (show x) + ">"', f'<A, E: tenon_std::io::Show<A>>(cx: {CX}, e: &E, x: A) -> Result<String, {ERROR}> {{ Ok(format!("<{{}}>", e.show(cx, &x)?)) }}'),
}
HELPERS = {
    "idd": "(def (idd x) x)",
    "gboth": "(def (gboth x y) [x, y])",
    "gnest": "(def (gnest x) (some (x, [x])))",
    "gsame": "(def (gsame x y) x == y)",
    "gkeep": "(def (gkeep n:num x) (if (n == 0) [] ([x] + (gkeep (n - 1) x)) 0))",
    "gapply": "(def (gapply f x) (f x))",
    "gfull": "(type @derive eq @derive show (gbox a) <gfull: a | gnone>)",
    "gwrap": "(def @inline (gwrap x) (some x))",
}


class Library:
    """The random library `number` of the seed: its `items` and the program's `lines`. `twinned`: it has
    items that do not run in process, and a twin; `qualified`: the program writes its names in full.
    `without`: the modules of std it does not import."""

    def __init__(self, seed, number, gaps=False):
        self.r = r = Choices(f"{seed}.{number}")
        r.gaps = gaps
        self.name, self.rust = f"l{number}", f"{CRATE}::l{number}"
        self.without = ()
        self.items, self.lines, self.globals, self.paths = [], [], [], {}
        self.functions, self.owns, self.sums, self.generics, self.traits = [], [], [], [], []
        self.generic_functions, self.shapes, self.literals, self.words, self.unbound = [], [], [], None, False
        self.counter = 0
        self.twinned = r.random() < 0.4
        self.qualified = r.random() < 0.15
        self.split = r.random() < 0.25
        self.symbols = r.sample(SYMBOLS, len(SYMBOLS))
        for _ in range(r.choice([1, 1, 2, 2, 3])):
            self.add_own()
        if self.twinned and self.chance(0.4):
            self.add_generic()
        for _ in range(r.choice([0, 1, 1, 2])):
            self.add_sum()
        if self.chance(0.4):
            self.add_trait()
        for _ in range(r.randint(4, 8)):
            self.add_function()
        if self.chance(0.5):
            self.add_generic_function()
        for _ in range(r.choice([0, 0, 1, 2])):
            self.add_literal()
        self.braces = self.chance(0.1)
        if self.braces:
            self.add('(literal "{_}" list.empty list.push)')
        if self.chance(0.25):
            self.add_definition()
        if self.chance(0.08):
            self.add_words()
        # The twin is needed where an item does not run in process.
        self.twinned = self.twinned and (any(o.carrier != "obj" for o in self.owns) or bool(self.generics) or self.unbound)
        self.write_program()

    def fresh(self, letter):
        self.counter += 1
        return f"{letter}{self.counter}"

    def chance(self, p):
        return self.r.chance(p)

    def add(self, *args, **options):
        self.items.append(Item(*args, **options))

    def base(self):
        return self.r.choice([NUM, NUM, NUM, TEXT, TEXT, Ty("f64"), Ty(self.r.choice(list(NUMBERS)))])

    def ty(self, depth=2, sums=False):
        """A random type; one that holds a sum or a type with parameters only where `sums`."""
        p = self.r.random()
        if self.owns and p < 0.4:
            return Ty("own", (self.r.choice(self.owns),))
        if sums and self.sums and p < 0.6:
            return Ty("sum", (self.r.choice(self.sums),))
        if sums and self.generics and p < 0.7:
            return Ty("gen", (self.generics[0], self.base(), self.base()))
        if depth == 0 or p < 0.65:
            return self.base()
        if p < 0.77:
            return Ty("list", (self.ty(depth - 1, sums),))
        if p < 0.86:
            return Ty("opt", (self.ty(depth - 1, sums),))
        if p < 0.93:
            return Ty("res", (self.ty(depth - 1, sums), TEXT if self.chance(0.5) else self.ty(depth - 1, sums)))
        return Ty("tup", tuple(self.ty(depth - 1, sums) for _ in range(self.r.choice([2, 2, 3]))))

    def signature_ty(self):
        """The type of a parameter or of a result."""
        if self.chance(0.02):
            return Ty("tup", (NUM,) * 13)
        return self.ty()

    # The types of the library.

    def add_own(self):
        r, name = self.r, self.fresh("t")
        s = name.upper()
        carrier = r.choice(["obj", "obj", "word", "float", "str"]) if self.twinned else "obj"
        o = Own(name, carrier, carrier == "obj" and self.chance(0.4))
        own = f"{self.rust}::{s}"
        path = own
        if not o.clone and self.chance(0.25) and not (self.twinned and carrier == "obj"):
            path = r.choice([p for p in PLAIN[carrier] if p not in (x[0] for x in self.paths.values())] or [own])
        self.paths[o.path] = path, own
        figure = path == FIGURE
        o.display = path == own or path not in PLAIN["obj"] or path in ("String", "i64")
        fields = path if path in PLAIN[carrier] and carrier != "obj" else {"word": r.choice(["i32", "i64", "u8", "u64", "i8"]), "float": r.choice(["f64", "f32"]), "str": "String"}.get(carrier, r.choice(["record", "record", "choice", "f64", "String"]))
        rust = "" if path != own else self.struct(s, fields, o.clone, carrier, carrier)
        twin = self.struct(s, fields, not o.held, "obj", carrier)
        declared = f"(foreign {{}}@rust {o.path} {name} {{}})"
        self.add(declared.format("@clone " * o.clone, carrier), rust, [name], declared.format("@clone " * (not o.held), "obj") if self.twinned else None, twin if self.twinned else None)
        by = o.path if not o.held and self.chance(0.4) else f"&{o.path}"
        self.add(f"(extern @pure (mk{name} n:num) {name})", f"pub fn mk{name}(n: i64) -> {o.path} {{ Make::make(n) }}", [f"mk{name}"])
        self.add(f"(extern @pure (look{name} x:{name}) num)", f"pub fn look{name}(x: {by}) -> i64 {{ x.dig() }}", [f"look{name}"])
        self.owns.append(o)
        code = lambda f: f"{self.rust}::{f}_{name}"
        of_rt = lambda f: f"tenon_lang::rt::{f}" + (f"::<{FIGURE[4:-1]}>" if figure else f"::<{o.path}>" * self.chance(0.2))
        marked = lambda how: " @structural" if not o.held and how and self.chance(0.5) else ""
        if self.chance(0.75) and not figure:
            o.eq = True
            how = r.choice(["rt", "rt", "own", "def"])
            if how == "def":
                self.add(f"(impl (eq {name}) (def (== x y) (look{name} x) == (look{name} y)))")
            else:
                rust = "" if how == "rt" else f"pub fn same_{name}(x: {by}, y: {by}) -> i64 {{ (x == y) as i64 }}"
                self.add(f"(impl{marked(True)} (eq {name}) (extern @rust {code('same') if rust else of_rt('eq')} @pure (== x:{name} y:{name}) num))", rust)
        if self.chance(0.75):
            o.show = True
            how = r.choice(["display"] * o.display + ["debug", "own", "def"])
            if how in ("display", "debug"):
                self.add(f"(impl{marked(how == ('debug' if carrier == 'float' else 'display'))} (show {name}) (extern @rust {of_rt(how)} @pure (show x:{name}) text))")
            elif how == "own":
                body, result = f'format!("<{name} {{}}>", x.dig())', "String"
                if self.chance(0.15):
                    body, result = f'if x.dig() == {BAD} {{ Err("no text of it") }} else {{ Ok({body}) }}', "Result<String, &'static str>"
                context = f"cx: {CX}, " * self.chance(0.2)
                self.add(f"(impl (show {name}) (extern @rust {code('show')} @pure (show x:{name}) text))", f"pub fn show_{name}({context}x: {by}) -> {result} {{ {body} }}")
            else:
                self.add(f'(impl (show {name}) (def (show x) "{name} of " + (show (look{name} x))))')
        if self.chance(0.4):
            o.ord = True
            methods = (("before", "<"), ("upto", "<="))
            if self.chance(0.5):
                both = " ".join(f"(extern @rust {code(f)} @pure ({op} x:{name} y:{name}) num)" for f, op in methods)
                self.add(f"(impl (ord {name}) {both})", "\n".join(f"pub fn {f}_{name}(x: {by}, y: {by}) -> i64 {{ (x.dig() {op} y.dig()) as i64 }}" for f, op in methods))
            else:
                self.add(f"(impl (ord {name}) {' '.join(f'(def ({op} x y) (look{name} x) {op} (look{name} y))' for _, op in methods)})")
        if self.chance(0.35):
            o.plus = True
            if self.chance(0.6):
                self.add(f"(impl (plus {name}) (extern @rust {code('plus')} @pure (+ x:{name} y:{name}) {name}))", f"pub fn plus_{name}(x: {by}, y: {by}) -> {o.path} {{ Make::make(x.dig() + y.dig()) }}")
            else:
                self.add(f"(impl (plus {name}) (def (+ x y) (mk{name} (look{name} x) + (look{name} y))))")
            if self.chance(0.7):
                o.zero = True
                if self.chance(0.6):
                    self.add(f"(impl (zero {name}) (extern @rust {code('zero')} @pure (zero) {name}))", f"pub fn zero_{name}() -> {o.path} {{ Make::make(0) }}")
                else:
                    self.add(f"(impl (zero {name}) (def (zero) (mk{name} 0)))")

    def struct(self, s, fields, clone, carrier, shown_as):
        """The Rust type `s`: a record, a choice, or one value of the type `fields`."""
        derive = "#[derive(Clone, Copy)]\n" if carrier in ("word", "float") else "#[derive(Clone)]\n" if clone or carrier == "str" else ""
        if fields == "record":
            out = f"{derive}pub struct {s} {{ n: i64, s: String }}\n"
            out += f'impl Make for {s} {{ fn make(h: i64) -> {s} {{ {s} {{ n: h.rem_euclid(100), s: "ab"[..h.rem_euclid(3) as usize].to_string() }} }} }}\n'
            out += f"impl Dig for {s} {{ fn dig(&self) -> i64 {{ self.n }} }}\n"
            written, same = 'write!(f, "{}{}", self.n, self.s)', "self.n == o.n && self.s == o.s"
        elif fields == "choice":
            out = f"{derive}pub enum {s} {{ None, One(i64), Two(String, i64) }}\n"
            out += f"impl Make for {s} {{ fn make(h: i64) -> {s} {{ match h.rem_euclid(100) {{ 0 => {s}::None, n if n % 2 == 1 => {s}::One(n), n => {s}::Two(Make::make(n), n) }} }} }}\n"
            out += f"impl Dig for {s} {{ fn dig(&self) -> i64 {{ match self {{ {s}::None => 0, {s}::One(n) | {s}::Two(_, n) => *n }} }} }}\n"
            written, same = 'write!(f, "{}", self.dig())', "self.dig() == o.dig()"
        else:
            out = f"{derive}pub struct {s}({fields});\n"
            out += f"impl Make for {s} {{ fn make(h: i64) -> {s} {{ {s}(Make::make(h)) }} }}\n"
            out += f"impl Dig for {s} {{ fn dig(&self) -> i64 {{ self.0.dig() }} }}\n"
            written, same = None, "self.0 == o.0"
        if carrier == "word":
            out += f"impl tenon_lang::rt::Word for {s} {{ fn from_word(n: u64) -> {s} {{ {s}(n as {fields}) }} fn word(self) -> u64 {{ self.0 as u64 }} }}\n"
        elif carrier == "float":
            out += f"impl tenon_lang::rt::Float for {s} {{ fn from_float(x: f64) -> {s} {{ {s}(x as {fields}) }} fn float(self) -> f64 {{ self.0 as f64 }} }}\n"
        elif carrier == "str":
            out += f"impl From<&str> for {s} {{ fn from(x: &str) -> {s} {{ {s}(x.into()) }} }}\n"
        # A library may convert its type itself.
        if carrier != "obj" and self.chance(0.1):
            out += f"impl tenon_lang::rt::Out<{s}> for {s} {{ fn out(x: {s}) -> {s} {{ x }} }}\n"
        elif clone:
            text = 'format!("{self:?}")' if shown_as == "float" else "self.to_string()"
            out += f'impl tenon_lang::Foreign for {s} {{ const NAME: &\'static str = "{s.lower()}"; fn same(&self, o: &{s}) -> bool {{ self == o }} fn show(&self) -> String {{ {text} }} }}\n'
        out += f"impl PartialEq for {s} {{ fn eq(&self, o: &{s}) -> bool {{ {same} }} }}\n"
        for kind in ("Display", "Debug"):
            out += f"impl std::fmt::{kind} for {s} {{ fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {{ {written or f'std::fmt::{kind}::fmt(&self.0, f)'} }} }}\n"
        return out

    def add_generic(self):
        name = self.fresh("p")
        g, s, t = Generic(name), name.upper(), f"({name} a b)"
        # Gap: what a function of type variables gives is not put in the Rc of a type without @clone.
        clone = not self.r.gap()
        rust = "#[derive(Clone)]\n" * clone + f"pub struct {s}<A, B>(pub A, pub B);\n"
        if clone:
            rust += f"impl<A: Clone + 'static, B: Clone + 'static> tenon_lang::Foreign for {s}<A, B> {{ const NAME: &'static str = \"{name}\"; fn same(&self, _: &Self) -> bool {{ false }} fn show(&self) -> String {{ \"{name}\".into() }} }}\n"
        self.add(f"(foreign {'@clone ' * clone}@rust {self.rust}::{s}<$a,$b> {t} obj)", rust, [name], f"(type {t} <w{name}: (a, b)>)", "")
        self.add(f"(extern @pure (mk{name} x:a y:b) {t})", f"pub fn mk{name}<A, B>(x: A, y: B) -> {s}<A, B> {{ {s}(x, y) }}", [f"mk{name}"], f"(def (mk{name} x y) (w{name} (x, y)))", "")
        self.add(f"(extern @pure (fst{name} x:{t}) a)", f"pub fn fst{name}<A: Clone, B>(x: &{s}<A, B>) -> A {{ x.0.clone() }}", [f"fst{name}"], f"(def (fst{name} x) (case (w{name} (a, _)) a x))", "")
        self.add(f"(extern (turn{name} x:{t}) ({name} b a))", f"pub fn turn{name}<A: Clone, B: Clone>(x: &{s}<A, B>) -> {s}<B, A> {{ {s}(x.1.clone(), x.0.clone()) }}", [f"turn{name}"], f"(def (turn{name} x) (case (w{name} (a, b)) (w{name} (b, a)) x))", "")
        if self.chance(0.5):
            self.add(f"(extern (sum{name} x:({name} num num)) num)", f"pub fn sum{name}(x: &{s}<i64, i64>) -> i64 {{ x.0 + x.1 }}", [f"sum{name}"], f"(def (sum{name} x:({name} num num)) (case (w{name} (a, b)) a + b x))", "")
            self.functions.append(Function(f"sum{name}", (Param("x", Ty("gen", (g, NUM, NUM))),), NUM))
        if self.chance(0.8):
            g.eq = True
            self.add(
                f"(impl (eq {t}) (extern @rust {self.rust}::same_{name} @pure (== x:{t} y:{t}) num where a: eq, b: eq))",
                f"pub fn same_{name}<A, B, E: tenon_std::num::Eq<A>, F: tenon_std::num::Eq<B>>(cx: {CX}, e: &E, f: &F, x: &{s}<A, B>, y: &{s}<A, B>) -> Result<i64, {ERROR}> {{ Ok((e.eq(cx, &x.0, &y.0)? != 0 && f.eq(cx, &x.1, &y.1)? != 0) as i64) }}",
                (), f"(impl (eq {t}) (def (== x y) (case (w{name} (a, b)) (case (w{name} (c, d)) (a == c) * (b == d) y) x)))", "")
        if self.chance(0.8):
            g.show = True
            self.add(
                f"(impl (show {t}) (extern @rust {self.rust}::show_{name} @pure (show x:{t}) text where a: show, b: show))",
                f'pub fn show_{name}<A, B, E: tenon_std::io::Show<A>, F: tenon_std::io::Show<B>>(cx: {CX}, e: &E, f: &F, x: &{s}<A, B>) -> Result<String, {ERROR}> {{ Ok(format!("<{{}}|{{}}>", e.show(cx, &x.0)?, f.show(cx, &x.1)?)) }}',
                (), f'(impl (show {t}) (def (show x) (case (w{name} (a, b)) "<" + (show a) + "|" + (show b) + ">" x)))', "")
        self.generics.append(g)

    def add_sum_of(self):
        """A sum type with a type parameter, and what it is at a type or two."""
        name = self.fresh("s")
        derived = [t for t in ("eq", "show", "ord") if self.chance(0.75)]
        self.add(f"(type {''.join(f'@derive {t} ' for t in derived)}({name} a) <{name}g0: a | {name}e | {name}r: (a, ({name} a))>)", names=[name, f"{name}g0", f"{name}e", f"{name}r"])
        for _ in range(self.r.choice([1, 2])):
            t = self.ty(1)
            s = Sum(f"({name} {tn(t)})", {f"{name}g0": t, f"{name}e": None})
            s.tags[f"{name}r"] = Ty("tup", (t, Ty("sum", (s,))))
            for trait in derived:
                setattr(s, trait, has(t, trait))
            self.sums.append(s)

    def add_sum(self):
        if self.chance(0.25):
            return self.add_sum_of()
        name = self.fresh("s")
        tags = {f"{name}g{k}": self.ty(1) if self.chance(0.75) else None for k in range(self.r.choice([1, 2, 2, 3]))}
        s = Sum(name, tags)
        t = Ty("sum", (s,))
        if all(c is not None for c in tags.values()) or self.chance(0.3):
            tags[f"{name}e"] = None
            if self.chance(0.3):
                tags[f"{name}r"] = Ty("tup", (self.ty(0), t))
        carried = [x for c in tags.values() if c is not None for x in (c.of if c.kind == "tup" else [c]) if x != t]
        derived = ""
        for trait in ("eq", "show", "ord"):
            if self.chance(0.75) and all(has(c, trait) for c in carried):
                setattr(s, trait, True)
                derived += f"@derive {trait} "
        fields = lambda c: f"({', '.join(f'{self.fresh(chr(117))}: {tn(x)}' for x in c.of)})" if c.kind == "tup" and self.chance(0.3) else tn(c)
        self.add(f"(type {derived}{name} <{' | '.join(g if c is None else f'{g}: {fields(c)}' for g, c in tags.items())}>)", names=[name, *tags])
        if not s.show and self.chance(0.5):
            s.show = True
            self.add(f'(impl (show {name}) (def (show x) "{name} " + (show {self.number_of("x", t)})))')
        self.sums.append(s)

    def add_trait(self):
        name = self.fresh("c")
        method, rust = f"of{name}", name.upper()
        self.add(
            f"(trait @rust {self.rust}::{rust} ({name} a) @pure ({method} x:a) num)",
            f"pub trait {rust}<A> {{ fn {method}(&self, cx: {CX}, x: &A) -> Result<i64, {ERROR}>; }}", [name, method])
        ts = [NUM, TEXT, *(Ty("own", (o,)) for o in self.owns), *(Ty("sum", (s,)) for s in self.sums if s.name[0] != "(")]
        ts = [t for t in ts if self.chance(0.6)] or [NUM]
        for t in ts:
            if t.kind != "sum" and self.chance(0.6):
                f = self.fresh("j")
                form = f"&{t.of[0].path}" if held(t) else passed(self.r, t)
                self.add(f"(impl ({name} {tn(t)}) (extern @rust {self.rust}::{f} @pure ({method} x:{tn(t)}) num))", f"pub fn {f}(x: {form}) -> i64 {{ x.dig() + 1 }}")
            else:
                self.add(f"(impl ({name} {tn(t)}) (def ({method} x) {self.number_of('x', t)} + 2))")
        if self.chance(0.5):
            self.add(f"(impl ({name} [a]) (def ({method} l) (list.sum (list.map {method} l))))")
            ts.append(Ty("list", (ts[0],)))
        self.traits.append((name, method, ts))

    # The functions of the library.

    def value_param(self, k, t, written=True):
        """A value parameter; with a `@rust` type only where `written`."""
        name, dyn = f"a{k}", dynamic(self.r, t) if self.chance(0.08) else None
        rust = dyn or passed(self.r, t)
        dig = f'format!("{{{name}{":?" * ("Debug" in dyn)}}}").dig()' if dyn else f"{name}.dig()"
        attribute, takes_out = "", takes(t, rust)
        if written and self.chance(0.12) and "(" not in rust:
            attribute = f"@rust {rust} "
            if not dyn and self.chance(0.7):
                rust = f"impl {CRATE}::util::Dig"
        return Param(name, t, f"{attribute}{name}:{tn(t)}", rust, dig, takes_out)

    def add_function(self):
        kinds = {"plain": 50, "mut": 14, "closure": 12, "step": 10, "tail": 6, "many": 5, "borrow": 6, "dict": 4}
        r, kind = self.r, self.r.choices(list(kinds), list(kinds.values()))[0]
        name, module = self.fresh("m"), "x" * (self.split and self.chance(0.6))
        result = None if self.chance(0.06) else self.signature_ty()
        n = r.choice([0, 1, 1, 2, 2, 3]) if kind == "plain" else r.choice([0, 1, 1, 2])
        if kind == "plain" and self.chance(0.03):
            n = r.randint(12, 19)
        op = ""
        params = [self.value_param(k, self.signature_ty(), written=kind != "tail") for k in range(n)]
        context = kind in ("step", "many") or kind != "closure" and self.chance(0.15)
        library_error = kind in ("step", "many")
        generics, body, after, gives, make, declared = [], "", "", None, None, None
        if kind == "dict":
            t = Ty("dict", (r.choice([NUM, TEXT]), r.choice([NUM, TEXT, Ty("f64")])))
            params.append(self.value_param(n, t))
            if self.chance(0.4):
                params[-1] = Param(f"a{n}", t, f"a{n}:{tn(t)}", compiled(t), f"a{n}.dig()")
                result, gives, make = t, compiled(t), f"a{n}"
        elif kind == "borrow":
            param, result, gives, make = self.borrowed(n)
            params.append(param)
            generics.append("'a")
        elif kind == "mut":
            result = result if self.chance(0.5) else None
            changes = []
            for k in range(n, n + r.choice([1, 1, 2])):
                param, change = self.mutable_param(k)
                params.append(param)
                after += change + " "
                changes.append(param.ty)
            whole = [result] * (result is not None) + changes
            declared, gives = whole[0] if len(whole) == 1 else Ty("tup", tuple(whole)), given(r, result, top=False) if result else "()"
            make = made(gives) if result else ""
        elif kind != "plain":
            rust = kind == "closure"
            a, b = self.function_ty(rust), self.function_ty(rust, gives=True)
            # The last parameter is a value.
            params = params or [self.value_param(0, self.signature_ty(), written=kind != "tail")]
            at = len(params) - 1 if kind == "many" else r.randrange(len(params))
            result = result or NUM
            if kind == "closure":
                ins = [a] + [self.function_ty(True)] * self.chance(0.3)
                args = [r.choice(["&'static str", given(r, t, False)]) if t == TEXT else given(r, t, False) for t in ins]
                bound = r.choice(["Fn", "Fn", "FnMut", "FnOnce"])
                for c in range(1 if bound == "FnOnce" else 2):
                    body += f"let h = mix(&[h, f({', '.join(f'<{g}>::make(h + {c + j})' for j, g in enumerate(args))}).dig()]); "
                closure = f"{bound}({', '.join(g.replace(chr(39) + 'static str', 'str') if g[0] == '&' else g for g in args)}) -> {returned(r, b)}"
                if self.chance(0.3):
                    generics.append(f"F: {closure}")
                params.insert(at, Param("f", None, f"@closure f:{'->'.join(map(tn, ins))}->{tn(b)}", "F" if generics else f"impl {closure}", "0", fn=(tuple(ins), b)))
                after = "" if bound != "FnMut" else "\u00a7"
            elif kind == "step":
                condition = self.chance(0.3)
                b = NUM if condition else b
                generics.append(f"S: tenon_lang::{f'Cond<{compiled(a)}>' if condition else f'Step<{compiled(a)}, {compiled(b)}>'}")
                call = "f.holds(cx, &x)? as i64" if condition else "f.call(cx, x)?.dig()"
                body = f"let x: {compiled(a)} = Make::make(h); let h = mix(&[h, {call}]); "
                params.insert(at, Param("f", None, f"f:{tn(a)}->{tn(b)}", "&S", "0", fn=((a,), b)))
            elif kind == "many":
                step = f"tenon_lang::Step<{compiled(a)}, {compiled(b)}>"
                generics += [f"S: {step}"] * self.chance(0.5)
                body = "let mut h = h; for f in fs { h = mix(&[h, f.call(cx, Make::make(h))?.dig()]); } "
                params.insert(at, Param("fs", None, f"fs:{tn(a)}->{tn(b)}...", "&[S]" if generics else f"&[&dyn {step}]", "fs.len() as i64", fn=((a,), b)))
            else:
                tail = f"tenon_lang::TailParam<{compiled(a)}>"
                params[at:at] = [Param(p, None, f"@tail {p}:{tn(a)}->{tn(b)}", tail, "0", fn=((a,), b)) for p in ("p", "q")]
                result, gives, make = b, f"tenon_lang::Tail<{compiled(a)}>", "if h % 2 == 0 { p.on(Make::make(h)) } else { q.on(Make::make(h)) }"
        if kind in ("plain", "mut", "borrow") and len(params) in (1, 2) and self.symbols and self.chance(0.3):
            op = self.symbols.pop()
        if gives is None:
            # Gap: `impl Iterator` borrows the closure, where the function takes one.
            gives = given(r, result, top=kind != "closure" or r.gap()) if result else "()"
            make = made(gives) if result else ""
        declared = declared or result
        mutable, after = "\u00a7" in after, after.replace("\u00a7", "")
        pure = kind != "tail" and self.chance(0.3)
        numbers = [p for p in params if p.ty == NUM and "dyn" not in p.rust]
        bad = r.choice(numbers) if numbers and self.chance(0.35) else None
        # Declared a result, an Err is a value. An error of a step has the name of its function in process alone.
        soft = bad if bad and not library_error and kind != "tail" and result and len(result.of) < 13 and self.chance(0.5) else None
        if context and not pure:
            after = f'cx.output(&format!("{name} {{h}}\\n")); ' + after
        if library_error or bad:
            fails = {ERROR: f'{ERROR}::new("thirteen")', "String": 'format!("{h} is bad")', "&'static str": '"thirteen"', "std::num::TryFromIntError": "u8::try_from(-1i64).unwrap_err()"}
            error = ERROR if library_error or context and self.chance(0.5) else r.choice(list(fails)[1:])
            gives, make = f"Result<{gives}, {error}>", f"Ok({make or '()'})"
            if soft:
                bad_result = res(result, TEXT)
                declared = Ty("tup", (bad_result, *declared.of[1:])) if kind == "mut" else bad_result
            if bad:
                body = f"if {bad.dig} == {BAD} {{ return Err({fails[error]}); }} " + body
        taken = [f"cx: {CX}"] * context + ["mut " * (mutable and p.name == "f") + f"{p.name}: {p.rust}" for p in params]
        rust = f"pub fn {name}{f'<{chr(44).join(generics)}>' if generics else ''}({', '.join(taken)}) -> {gives} {{ let h = mix(&[{', '.join(p.dig for p in params)}]); {body}{after}{make} }}"
        prefix = op and len(params) == 1
        attributes = ["@pure"] * pure + ["@prefix"] * bool(prefix) + [f"@rust {self.rust}::{name}"] * (bool(op) or self.chance(0.3))
        r.shuffle(attributes)
        text = " ".join(["(extern", *attributes, f"({' '.join([op or name, *(p.written for p in params)])})", *([tn(declared)] if declared else [])]) + ")"
        if op:
            text = (f"(prefix 7 {op})\n" if prefix else f"(infix {r.choice(['left', 'right'])} 5 {op})\n") + text
        self.add(text, rust, [op or name], module=module)
        self.functions.append(Function(op or name, tuple(params), declared, op, None if soft or not bad else bad.name, soft and soft.name))

    def mutable_param(self, k):
        """A `@mut` parameter, and the Rust that changes it."""
        t = self.ty()
        rust = form = owned(self.r, t)
        attribute, change = "", f"*a{k} = Make::make(h + {k});"
        if self.chance(0.2) and "(" not in form:
            attribute = f"@rust {form} "
            if form == "String":
                rust, change = "str", f"a{k}.make_ascii_uppercase();"
            elif form.startswith("Vec<"):
                rust, change = f"[{form[4:-1]}]", f"a{k}.reverse();"
        return Param(f"a{k}", t, f"@mut {attribute}a{k}:{tn(t)}", f"&mut {rust}", f"a{k}.dig()", held(t)), change

    def function_ty(self, rust, gives=False):
        """A type that a function parameter takes or, where `gives`, gives; where not `rust`, as compiled
        code holds it."""
        owns = [Ty("own", (o,)) for o in self.owns if rust or not o.held]
        if rust and not gives:
            return self.ty(1)
        flat = [NUM, NUM, TEXT, Ty("f64"), *owns]
        t = self.r.choice(flat)
        in_tuple = self.r.choice([x for x in flat if not held(x)])
        return self.r.choice([t, t, t, Ty("list", (t,)), Ty("opt", (t,)), Ty("tup", (in_tuple, TEXT)), res(t, self.r.choice([TEXT, NUM]))])

    def borrowed(self, k):
        """A parameter that the result borrows, the result's type and Rust type, and the Rust that gives it."""
        t, rust = self.r.choice([(NUM, "i64"), (TEXT, "String")])
        xs, texts = Ty("list", (t,)), Ty("list", (TEXT,))
        forms = [
            (TEXT, "&'a str", TEXT, "&'a str", "a.get(1..).unwrap_or(a)"),
            (TEXT, f"&'a {PATH}", TEXT, f"&'a {PATH}", "a.parent().unwrap_or(a)"),
            (TEXT, "&'a str", texts, "Vec<&'a str>", "a.split(' ').collect()"),
            (TEXT, "&'a str", texts, "impl Iterator<Item = &'a str>", "a.split(' ')"),
            (TEXT, "&'a str", Ty("opt", (TEXT,)), "Option<&'a str>", "a.split(' ').nth(1)"),
            (TEXT, "&'a str", Ty("tup", (TEXT, NUM)), "(&'a str, i64)", "(a, h)"),
            (xs, f"&'a [{rust}]", xs, f"&'a [{rust}]", "a.get(1..).unwrap_or(a)"),
            (Ty("list", (NUM,)), "&'a Vec<i64>", Ty("list", (NUM,)), "&'a Vec<i64>", "a"),
            (xs, f"&'a [{rust}]", Ty("opt", (t,)), f"Option<&'a {rust}>", "a.last()"),
            (xs, f"&'a [{rust}]", xs, f"impl Iterator<Item = &'a {rust}>", "a.iter().rev()"),
        ]
        for o in self.owns:
            if not o.held:
                t = Ty("own", (o,))
                forms.append((t, f"&'a {o.path}", t, f"&'a {o.path}", "a"))
                forms.append((Ty("list", (t,)), f"&'a [{o.path}]", Ty("opt", (t,)), f"Option<&'a {o.path}>", "a.first()"))
        ty, rust, result, gives, make = self.r.choice(forms)
        return Param(f"a{k}", ty, f"a{k}:{tn(ty)}", rust, f"a{k}.dig()"), result, gives, re.sub(r"(?<!')\ba\b", f"a{k}", make)

    def add_generic_function(self):
        """A function generic in Rust, declared for a sum type or, with a twin, for every type."""
        r, name = self.r, self.fresh("g")
        if self.twinned and self.chance(0.6):
            self.unbound = True
            trait = r.choice([None, *WITH_IMPL, *(t[0] for t in self.traits)])
            if trait is None:
                self.add_shape(name, r.choice([w for w in GENERIC if w not in OWN_LISTS]), A)
            elif trait in WITH_IMPL:
                params, result, body, rust = WITH_IMPL[trait]
                self.add(f"(extern ({name} {params.format('a')}) {result} where a: {trait})", f"pub fn {name}{rust}", [name], f"(def ({name} {' '.join(p.split(':')[0] for p in params.split())}) {body})", "")
                self.generic_functions.append((name, params, result, None, trait))
            else:
                _, method, ts = self.traits[0]
                rust = f"pub fn {name}<A, E: {trait.upper()}<A>>(cx: {CX}, e: &E, x: A) -> Result<i64, {ERROR}> {{ Ok(e.{method}(cx, &x)? * 2) }}"
                self.add(f"(extern ({name} x:a) num where a: {trait})", rust, [name], f"(def ({name} x) ({method} x) * 2)", "")
                self.generic_functions.append((name, "x:{0}", "num", ts, None))
            return
        sums = [s for s in self.sums if self.twinned or not held(Ty("sum", (s,)))]
        if sums:
            self.add_shape(name, r.choice(list(GENERIC)), Ty("sum", (r.choice(sums),)))

    def add_shape(self, name, which, t):
        """The function `which` of `GENERIC` declared on `t`, a sum type or the type variable a."""
        params, result, body = GENERIC[which]
        written = lambda p: tn(within(p, t)) if isinstance(p, Ty) else "->".join(tn(within(x, t)) for x in p)
        head = " ".join(f"{mark}{n}:{written(p)}" for mark, n, p in params)
        refused = t == A or held(t)
        self.unbound |= refused
        twin = f"(def ({name} {' '.join(n if t == A else f'{n}:{written(p)}' for _, n, p in params)}) {body})" if refused else None
        path = "cx::" * (which not in ("mapped", "summed") and self.chance(0.4)) + which
        if twin and "SAME" in twin:
            twin = f"(def (same{name} x) x)\n{twin.replace('SAME', f'same{name}')}"
        if twin and "ONE" in twin:
            twin = f"(def (one{name} x) (case (ok _) 1 (err _) 0 x))\n{twin.replace('ONE', f'one{name}')}"
        self.add(f"(extern @rust {CRATE}::util::{path} ({name} {head}) {tn(within(result, t))})", "", [name], twin)
        self.shapes.append((name, params, result, None if t == A else t))

    def add_literal(self):
        name, suffix, kind = self.fresh("j"), self.fresh("q"), self.r.choice(["integer", "integer", "float"])
        t = self.signature_ty()
        context = self.chance(0.2)
        rust = given(self.r, t)
        make = made(rust)
        if self.chance(0.5):
            rust, make = f"Result<{rust}, String>", f'if h == {BAD} {{ return Err("no number".into()) }} Ok({make})'
        number = "s.parse::<f64>().unwrap_or(0.0) as i64" if kind == "float" else "s.parse::<i64>().unwrap_or(0)"
        self.add(
            f"(literal {kind} {suffix} {self.name}.{name})\n(extern @pure ({name} @literal s) {tn(t)})",
            f"pub fn {name}({f'_: {CX}, ' * context}s: &str) -> {rust} {{ let h = {number}; {make} }}", [suffix, name])
        self.literals.append((kind, suffix, t))

    def add_words(self):
        """A module whose string literals are values of a type of its own."""
        self.words = n = self.fresh("w")
        s = n.upper()
        self.add(
            f"(foreign @rust {self.rust}::{s} {n} obj)\n(literal string {n} {self.name}s.of{n})\n(extern @pure (of{n} @literal s) {n})\n"
            f'(extern (len{n} w:{n}) num)\n(def (abc{n}) "a\\"c")\n(def (more{n} n:num) (len{n} "four") + n)',
            f"pub struct {s}(String);\npub fn of{n}(s: &str) -> Result<{s}, String> {{ if s.contains(' ') {{ Err(\"two words\".into()) }} else {{ Ok({s}(s.into())) }} }}\n"
            f"pub fn len{n}(w: &{s}) -> i64 {{ w.0.len() as i64 }}",
            [n, f"of{n}", f"len{n}", f"abc{n}", f"more{n}"], module="s")

    def add_definition(self):
        """A def of the library that calls its functions."""
        name, t = self.fresh("d"), self.ty()
        self.add(f"(def ({name} x:{tn(t)} n:num) {self.number_of('x', t)} + n)", names=[name])
        self.functions.append(Function(name, (Param("x", t), Param("n", NUM)), NUM))

    # Expressions of the program.

    def number_of(self, e, t):
        """An expression of a number read of `e` of type `t`."""
        match t.kind:
            case "num":
                return e
            case "text":
                return f'({e} == "a")'
            case "list":
                return f"(length {e})"
            case "opt":
                return f"(case (some _) 1 none 0 {e})"
            case "res":
                ys = [self.fresh("y") for _ in t.of]
                return f"(case (ok {ys[0]}) {self.number_of(ys[0], t.of[0])} (err {ys[1]}) (-1) - {self.number_of(ys[1], t.of[1])} {e})"
            case "dict":
                return f"(dict.length {e})"
            case "own":
                return f"(look{t.of[0].name} {e})"
            case "gen":
                return self.number_of(f"(fst{t.of[0].name} {e})", t.of[1])
            case "tup":
                ys = [self.fresh("y") for _ in t.of]
                e = f"(idd {e})" if e[0].isdigit() else e
                return f"(({', '.join(ys)}) = {e} |> {' + '.join(map(self.number_of, ys, t.of))})"
            case "sum":
                arms = []
                for tag, c in t.of[0].tags.items():
                    y = self.fresh("y")
                    if c is None:
                        arms.append(f"{tag} 0")
                    elif t in c.of:
                        arms.append(f"({tag} ({y}, _)) {self.number_of(y, c.of[0])}")
                    else:
                        arms.append(f"({tag} {y}) {self.number_of(y, c)}")
                return f"(case {' '.join(arms)} {e})"
        return f"(num {e})"

    def made_of(self, n, t):
        """An expression of type `t` made of the number the name `n` holds."""
        match t.kind:
            case "num":
                return n
            case "text":
                return f"(show {n})"
            case "list":
                return f"[{self.made_of(n, t.of[0])}]"
            case "opt":
                return f"(some {self.made_of(n, t.of[0])})"
            case "res":
                return f"(if ({n} % 2 == 0) (ok {self.made_of(n, t.of[0])}) (err {self.made_of(n, t.of[1])}) 0)"
            case "tup":
                return f"({', '.join(self.made_of(n, x) for x in t.of)})"
            case "own":
                return f"(mk{t.of[0].name} {n})"
            case "gen":
                return f"(mk{t.of[0].name} {self.made_of(n, t.of[1])} {self.made_of(n, t.of[2])})"
            case "sum":
                tag, c = next((tag, c) for tag, c in t.of[0].tags.items() if c is None or t not in c.of)
                return tag if c is None else f"({tag} {self.made_of(n, c)})"
        return f"({t.kind} {n})"

    def shown(self, e, t):
        """An expression of a type with `show` of `e` of type `t`."""
        return e if has(t, "show") else self.number_of(e, t)

    def typed(self, e, t):
        """`e`, its type written where nothing else may tell it."""
        if not re.search(r"\bnone\b|\((ok|err) ", e) and not any(s.name[0] == "(" for s in self.sums):
            return e
        name = self.fresh("a")
        self.lines.append(f"(def ({name} x:{tn(t)}) x)")
        return f"({name} {e})"

    def number(self, kind):
        if kind in FLOATS:
            return self.r.choice(["1.5", "0.25", "2.0", "40.0"]) + "_f32" * (kind == "f32")
        suffix = "" if kind == "num" else kind
        if kind[0] in "in" and self.chance(0.15):
            return f"(-{self.r.choice([1, 2, 9])}{suffix})"
        return f"{self.r.choice([0, 1, 2, 3, 5, 7, NAN, 40, 99, 127])}{suffix}"

    def expr(self, t, depth=2, fresh=False):
        """A random expression of type `t`; where `fresh`, its values are held nowhere else."""
        r, less = self.r, max(0, depth - 1)
        calls = [f for f in self.functions if f.result == t and len(f.params) < 8]
        if depth > 0 and calls and self.chance(0.25):
            return self.call(r.choice(calls), less)
        known = [v for v, x in self.globals if x == t]
        if known and not (fresh and held(t)) and self.chance(0.4):
            return r.choice(known)
        literals = [q for q in self.literals if q[2] == t]
        if literals and not self.qualified and self.chance(0.3):
            kind, suffix, _ = r.choice(literals)
            return f"{r.choice([1, 2, 5, NAN, 40])}{'.5' * (kind == 'float')}{suffix}"
        if depth > 0 and self.chance(0.06):
            return f"(idd {self.expr(t, less, fresh)})"
        match t.kind:
            case "text":
                return r.choice(['"a"', '""', '"one two"', '"\u00e9"', '"a/b.c"', '"q\\"r"', '"""a\\b"""', '"z"'])
            case "list":
                both = "{}" if self.braces and not self.qualified and self.chance(0.4) else "[]"
                return f"{both[0]}{', '.join(self.expr(t.of[0], less, fresh) for _ in range(r.choice([1, 2, 2, 3]) if depth else 1))}{both[1]}"
            case "opt":
                return "none" if self.chance(0.2) else f"(some {self.expr(t.of[0], less, fresh)})"
            case "res":
                tag, x = r.choice([("ok", t.of[0]), ("ok", t.of[0]), ("err", t.of[1])])
                return f"({tag} {self.expr(x, less, fresh)})"
            case "tup":
                return f"({', '.join(self.expr(x, less if len(t.of) < 9 else 0, fresh) for x in t.of)})"
            case "dict":
                return f"(dict.of [{', '.join(f'({self.expr(t.of[0], 0)}, {self.expr(t.of[1], 0)})' for _ in range(r.choice([1, 2, 3])))}])"
            case "own":
                if t.of[0].plus and depth and self.chance(0.2):
                    return f"({self.expr(t, less)} + {self.expr(t, less)})"
                return f"(mk{t.of[0].name} {self.expr(NUM, 0)})"
            case "gen":
                return f"(mk{t.of[0].name} {self.expr(t.of[1], less)} {self.expr(t.of[2], less)})"
            case "sum":
                tag, c = r.choice([(g, c) for g, c in t.of[0].tags.items() if c is None or depth or t not in c.of])
                return tag if c is None else f"({tag} {self.expr(c, less, fresh)})"
        return self.number(t.kind)

    def function_value(self, takes, gives):
        """What is written for a function that takes the types `takes`."""
        same = [f for f in self.functions if f.result == gives and [p.ty for p in f.params] == list(takes) and not f.op and not any(p.takes for p in f.params)]
        if same and self.chance(0.3):
            return self.r.choice(same).name
        name, y, xs = self.fresh("h"), self.fresh("y"), [f"x{k}" for k in range(len(takes))]
        known = [(v, t) for v, t in self.globals if self.chance(0.1)]
        params = [("c", t) for _, t in known[:1]] + list(zip(xs, takes))
        n = " + ".join([*(self.number_of(x, t) for x, t in params), str(self.r.randint(1, 5))])
        noise = '(print "in") |> ' * self.chance(0.15)
        self.lines.append(f"(def ({name} {' '.join(f'{x}:{tn(t)}' for x, t in params)}) {noise}{y} = {n} |> {self.made_of(y, gives)})")
        return f"({name} {known[0][0]})" if known else name

    def call(self, f, depth, bad=False, stale=None):
        """A call of `f`; where `bad`, one that fails; with the argument `stale[1]` for the parameter `stale[0]`."""
        args = []
        for p in f.params:
            if p.fn:
                args += [self.function_value(*p.fn) for _ in range(self.r.choice([0, 1, 1, 2, 3]) if p.written.endswith("...") else 1)]
            elif bad and p.name == f.bad or p.name == f.soft and self.chance(0.4):
                args.append(str(BAD))
            else:
                args.append(stale[1] if stale and p == stale[0] else self.expr(p.ty, depth, p.takes))
        return self.applied(f, args)

    def applied(self, f, args):
        if f.op:
            return f"({f.op}{args[0]})" if len(args) == 1 else f"({args[0]} {f.op} {args[1]})"
        if any(p.written.endswith("...") for p in f.params):
            return f"({args[-1]} |> ({' '.join([f.name, *args[:-1]])}))"
        return f"({' '.join([f.name, *args])})"

    # The program.

    def say(self, *es):
        self.lines.append(f'(print "{self.fresh("k")}" {" ".join(es)})')

    def write_program(self):
        r = self.r
        types = [Ty("own", (o,)) for o in self.owns] + [Ty("sum", (s,)) for s in self.sums] + [Ty("gen", (g, self.base(), self.base())) for g in self.generics]
        for t in types:
            if self.chance(0.6):
                v = self.fresh("v")
                self.lines.append(f"{v} = {self.typed(self.expr(t, 1, fresh=True), t)}")
                self.globals.append((v, t))
        for f in self.functions:
            self.use(f)
        for name, params, result, ts, trait in self.generic_functions:
            t = r.choice(ts or types + [NUM, TEXT, self.ty(1, sums=True)])
            t = t if trait is None or has(t, trait) else TEXT
            args = [self.typed(self.expr(t, 1), t) for _ in params.split()]
            self.say(self.shown(f"({name} {' '.join(args)})", {"num": NUM, "text": TEXT}[result]))
        for name, params, result, t in self.shapes:
            for t in [t] if t else r.sample(types + [NUM, TEXT, Ty("f64"), self.ty(1, sums=True), self.ty(2, sums=True)], 3):
                args = [self.typed(self.expr(within(p, t), 1), within(p, t)) if isinstance(p, Ty) else self.function_value([t], NUM) for _, _, p in params]
                self.say(self.shown(f"({name} {' '.join(args)})", within(result, t)))
        for _ in range(r.randint(3, 6)):
            self.use_type(r.choice(types + [self.ty(2, sums=True)]))
        for _, method, ts in self.traits:
            self.say(*(f"({method} {self.expr(r.choice(ts), 1)})" for _ in range(2)))
        for kind, suffix, t in self.literals:
            if not self.qualified:
                q = f"{BAD if self.chance(0.06) else r.choice([0, 1, 2, 4, 5, 7])}{'.25' * (kind == 'float')}{suffix}"
                self.say(self.shown(q, t), self.number_of(q, t))
        if self.words:
            self.say(f"(len{self.words} (abc{self.words}))", f"(more{self.words} 2)")
        self.end()
        self.lines = ["(def @junction (apply step x) (step x))", *(d for n, d in HELPERS.items() if any(re.search(rf"\b{n}\b", x) for x in self.lines)), *self.lines]

    def use(self, f):
        """Statements that call `f`."""
        call, way = self.call(f, 1), self.r.random()
        if f.result is None:
            self.lines.append(call)
            return
        types, lists = [p.ty for p in f.params], Ty("list", (f.result,))
        named = not f.op and None not in types and types
        two = lambda p: ", ".join(self.expr(p.ty, 1, p.takes) for _ in range(2))
        if named and len(types) == 1 and way < 0.2:
            self.say(self.shown(f"(list.map {f.name} [{two(f.params[0])}])", lists))
        elif named and way < 0.2 and not any(p.takes for p in f.params):
            first = " ".join(self.expr(t, 1) for t in types[:-1])
            self.say(self.shown(f"(list.map ({f.name} {first}) [{two(f.params[-1])}])", lists))
        elif named and way < 0.35:
            first = [self.expr(p.ty, 1, p.takes) for p in f.params[:-1]]
            step = f"({' '.join([f.name, *first])})" if first else f.name
            self.say(self.shown(f"({self.expr(types[-1], 1, f.params[-1].takes)} |> {step})", f.result))
        elif types == [f.result] and way < 0.7:
            name = self.fresh("r")
            self.lines.append(f"(def ({name} n:num x:{tn(f.result)}) (if (n == 0) x ({name} (n - 1) {self.applied(f, ['x'])}) 0))")
            self.say(self.shown(f"({name} 3 {self.expr(f.result, 1, True)})", f.result))
        elif way > 0.9:
            v = self.fresh("v")
            self.lines.append(f"{v} = {call}")
            self.globals.append((v, f.result))
            self.say(self.shown(v, f.result), self.number_of(v, f.result))
        else:
            self.say(self.shown(call, f.result))

    def use_type(self, t):
        """A statement on values of type `t`."""
        say, shown, lists = self.say, self.shown, Ty("list", (t,))
        x, y, z = (self.typed(self.expr(t, 1), t) for _ in range(3))
        ways = [
            lambda: say(shown(f"(gboth {x} {y})", lists)),
            lambda: say(self.number_of(f"(gnest {x})", Ty("opt", (NUM,)))),
            lambda: say(shown(f"(gkeep 2 {x})", lists)),
            lambda: say(shown(f"(gapply idd {x})", t)),
            lambda: say(shown(f"(gwrap {x})", Ty("opt", (t,)))),
            lambda: say(f"(list.map {self.function_value([t], NUM)} [{x}, {y}])"),
            lambda: say(shown(f"(list.sort_by {self.function_value([t], NUM)} [{x}, {y}, {z}])", lists)),
        ]
        if has(t, "eq"):
            ways += [
                lambda: say(f"({x} == {y})", f"({x} == {x})", f"([{x}] == [{x}])", f"(({x}, 1) == ({y}, 1))", f"((some {x}) == (some {x}))"),
                lambda: say(f"(length (distinct [{x}, {y}, {x}]))", f"(gsame {x} {y})"),
                lambda: say(f"((gfull {x}) == (gfull {y}))", f"((gfull {x}) == gnone)"),
            ]
        if has(t, "show"):
            ways += [lambda: say(x, f"({x}, [{y}])", f"(some {z})"), lambda: say(f"(gfull {x})", f"(show {y})")]
        if has(t, "ord"):
            ways += [
                lambda: say(f"({x} < {y})", f"({x} >= {z})"),
                lambda: say(shown(f"(list.sort [{x}, {y}, {z}])", lists)),
                lambda: say(f"(length (list.group_by {self.function_value([NUM], t)} [1, 2, 1]))"),
                lambda: say(f"(dict.length (dict.of [({x}, 1), ({y}, 2)]))", f"(dict.get {x} (dict.of [({x}, 1)]))"),
            ]
        if t.kind == "own" and t.of[0].plus:
            ways.append(lambda: say(shown(f"({x} + {y})", t)))
            if t.of[0].zero:
                ways.append(lambda: say(shown(f"(list.sum [{x}, {y}])", t)))
        self.r.choice(ways)()

    def end(self):
        """The last step: one that fails, a value, or none."""
        r, p = self.r, self.r.random()
        failing = [f for f in self.functions if f.bad]
        taking = [(f, q, v) for f in self.functions for q in f.params if q.takes for v, t in self.globals if t == q.ty]
        if failing and p < 0.35:
            f = r.choice(failing)
            call = self.call(f, 0, bad=True)
            if f.result and self.chance(0.3):
                name = self.fresh("h")
                self.lines.append(f"(def ({name} n:num) {self.number_of(call, f.result)} + n)")
                self.say(f"(list.map {name} [1, 2])")
            else:
                self.lines.append(f'(print "end" {self.shown(call, f.result)})' if f.result else call)
        elif taking and p < 0.6 and not self.twinned:
            f, q, v = r.choice(taking)
            self.say(self.number_of(v, q.ty))
            call = self.call(f, 0, stale=(q, v))
            self.lines.append(f'(print "end" {self.shown(call, f.result)} {self.number_of(v, q.ty)})' if f.result else call)
        elif p < 0.85:
            t = self.ty(1)
            self.lines.append(self.shown(self.typed(self.expr(t, 1), t), t))

    # The files.

    def modules(self):
        return [self.name] + [self.name + m for m in ("x", "s") if any(i.module == m for i in self.items)]

    def written(self, text, twin):
        for mark, paths in self.paths.items():
            text = text.replace(mark, paths[twin])
        return re.sub(rf"\b{self.rust}\b", f"{self.rust}w", text) if twin else text

    def sources(self, twin=False):
        """The text of each .tn of the library, or of its twin, by its module's name."""
        dict_module = "(import @qualified std.dict)\n" * ("dict" not in self.without)
        crate = f'(crate "{CRATE}" @path "../crate")\n(rust {self.rust})\n'
        heads = {"": f"(import std.num)\n(import std.io)\n(import std.list)\n(import std.opt)\n(import std.result)\n(import std.f64)\n{dict_module}", "s": "(import std.num)\n"}
        heads["x"] = f"{heads['']}(import {self.name})\n"
        out = {m: heads[m[len(self.name):]] + crate for m in self.modules()}
        for i in self.items:
            # A Rust type written in .tn has no spaces but in a tuple.
            text = re.sub(r"@rust (?:[^\s()]|, (?=[^()]*>)|(?<=dyn) )+", lambda m: m.group(0).replace(", ", ","), i.texts[twin])
            # Each function, type and trait is described in a comment line.
            text = re.sub(r"^(?=\((extern|foreign|type) )", "# One of them.\n", text, flags=re.M)
            out[self.name + i.module] += text + "\n"
        return {m: self.written(text, twin) for m, text in out.items()}

    def rust_module(self, twin=False):
        text = "use crate::util::{self, *};\n\n" + "".join(i.rusts[twin] + "\n" for i in self.items if i.rusts[twin])
        return self.written(text, twin).replace(f"{CRATE}::", "crate::")

    def program(self):
        imports = "".join(f"(import {'@qualified ' * (self.qualified or m[-1] == 's')}{m})\n" for m in self.modules())
        imports += "(import @qualified std.dict)\n" * ("dict" not in self.without)
        text = "\n".join(self.lines) + "\n"
        at = {n: self.name + i.module for i in self.items for n in i.names if self.qualified or i.module == "s"}
        if at:
            names = [rf"(?<![\w.]){re.escape(n)}(?!\w)" if n[0].isalpha() else rf"(?<=[ (]){re.escape(n)}(?=[ (\"\[\d\w])" for n in sorted(at, key=len, reverse=True)]
            text = re.sub(rf'"(?:[^"\\]|\\.)*"|{"|".join(names)}', lambda m: m.group(0) if m.group(0)[0] == '"' else f"{at[m.group(0)]}.{m.group(0)}", text)
        return imports + text
