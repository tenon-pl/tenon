"""`tenonc python`: the library plain-lib, declared by tenon-rust's tests/plain/plain.tn, in a
Python module of its own built in debug under target/tenon-rust-build, imported beside `tenon`."""

import importlib.util
import os
import subprocess
import sys
from pathlib import Path

import pytest
import tenon
from test_tenon import NAMES, assert_bound, public, raised_in_a_thread, undocumented

RUST = Path(__file__).resolve().parents[2] / "tenon-rust"
ROOT = RUST.parent
BUILD = ROOT / "target" / "tenon-rust-build"
PLAIN = RUST / "tests" / "plain"

# What tests/plain/prog.tn writes before it fails, as tenon-rust's tests/build.rs has it.
PROG = (
    "5 42\n1 0\n3 3\nhello, tenon QUIET\n[1, 2, 3, 4] 55\n4 none\n-7 2.5\n[2, 4, 6]\n"
    "128 13330 8 -128 -7000\n-3 -3 none [-3, -1, 1]\n6.75 -7 2 none\n"
    "5 8\n<2 5> <1 5> none 1 0\n[<0 0>, <1 1>, <2 2>] [<0 0>, <1 1>, <2 2>]\nDot Line(4)\n7 <6 2> 6 [0, 1, 2]\n6 4 0\n"
    "4 gz none txt none 3 of them\nin 131 plain [x, yy, z]\nx+yy+z yy none [A, B]\n"
    "two none (ABC, 3) 12\n6 5\n[(ab, 2), (c, 1)] 5 [a, b] none 3 0\n"
    "[[1], [1, 2], [1, 2, 3]] [1, 3, 6] [4, none] [p<1 2>]\n"
    "x none [2, 3, 4] [a, b] two (bbb, 3) a/b\n[0, 1, 2] [a, bb, c] [(0, x), (1, y)] [1, 2, 3]\n5 1 10 ONCE 6\n<7> <x> [\"a\", \"b\"] Some(1.5) None Rect(2, 3) Square(2) 6 9\n2 [amber, amber] [none, none] (green 4) none\n[1, 2, 9] [1, 2] [1, 2, 3, 4] (50, 5) ABC (6, 6) full [0, 0] [1, 2] abc\n([1, 2], [3, 4]) (500, 5, hi!) ([1], [1, 2, 2]) [1, 2] ([1, 2], [1, 2, 3, 4, 3, 4])\n5 10 42 7 [7] 3 [1, 1, 2, 3]\n123\n"
)

# What tests/plain/aware_prog.tn writes.
AWARE = (
    "3 12 6 10\n[4, 6] 12 15 2 0 5\n[4] [] [4, 4, 6] 3 0 6 inc 3 inc dbl 3 3\n[8, 9]\n7 (5, 0) 5 <5c> [Coin(5), Coin(7)]\n5 8\n"
    "inc = inc inc / dbl (inc |> dbl) / inc inc ? (id + k)\n517 1378\n3 {a: 1, b: 2} 10\n"
)


def tenonc_python(source, name, dir):
    """`tenonc python SOURCE --name NAME` in tests/plain, so that the library is the module its file's
    name names, built in debug in target/tenon-rust-build/DIR."""
    subprocess.run(["cargo", "build", "-q", "-p", "tenon-rust", "--bin", "tenonc"], cwd=ROOT, check=True)
    tenonc = ROOT / "target" / "debug" / ("tenonc.exe" if os.name == "nt" else "tenonc")
    # A build-dir of the user's cargo config may be one for each workspace: every crate here would build tenon-lang again.
    env = dict(os.environ, CARGO_TARGET_DIR=str(BUILD / "target"), CARGO_BUILD_BUILD_DIR=str(BUILD / "target"))
    return subprocess.run(
        [str(tenonc), "python", source, "--name", name, "--debug", "-o", str(BUILD / dir)],
        cwd=PLAIN, env=env, capture_output=True, text=True, timeout=1200,
    )


def module_of(source, name, dir):
    """The Python module `tenonc_python` builds, imported."""
    out = tenonc_python(source, name, dir)
    assert out.returncode == 0, out.stderr
    path = Path(out.stdout.strip())
    assert path.parent == (BUILD / dir).resolve()
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@pytest.fixture(scope="module")
def plain():
    return module_of("plain.tn", "plain_py", "py-plain")


def test_maturin_writes_the_stub_of_the_module(plain, tmp_path):
    env = dict(os.environ, CARGO_TARGET_DIR=str(BUILD / "target"), CARGO_BUILD_BUILD_DIR=str(BUILD / "target"))
    cmd = [sys.executable, "-m", "maturin", "generate-stubs", "-q", "-m", str(BUILD / "py-plain" / "Cargo.toml"), "--no-default-features", "-F", "stubs", "-o", str(tmp_path)]
    subprocess.run(cmd, env=env, check=True, timeout=1200)
    stub = (tmp_path / "plain_py" / "__init__.pyi").read_text(encoding="utf-8")
    assert '__all__ = ["Error", "Foreign", "Function", "Program", "Session", "Tagged", "check", "run", "use_sys"]' in stub
    assert "class Error(Exception):" in stub and "Incomplete" not in stub


def test_programs_run_on_the_library(plain, monkeypatch):
    monkeypatch.chdir(PLAIN)
    out = []
    with pytest.raises(plain.Error, match=": plain.parse: invalid digit found in string$"):
        plain.run((PLAIN / "prog.tn").read_text(), output=out.append)
    assert "".join(out) == PROG
    out = []
    with pytest.raises(plain.Error, match=": plain.sum_x takes its argument, which the program still holds"):
        plain.run((PLAIN / "shared.tn").read_text(), output=out.append)
    assert "".join(out) == "1 [0, 1, 2] [0, 1, 2]\n"


def test_values_of_the_library(plain, monkeypatch):
    monkeypatch.chdir(PLAIN)
    v = plain.run('(import plain)\n((diff 3 10), (half 5.0), (upto 3), (first_over 9 (upto 3)), (diagonal 2))')
    assert v[:4] == (-7, 2.5, [1, 2, 3], None)
    assert [type(p) for p in v[4]] == [plain.Foreign, plain.Foreign]
    p, q, r, shape = plain.run('(import plain)\n((point 1 2), (point 1 2), (at_xy 2 1), (shape 4))')
    assert (p.type_name, str(p), repr(p)) == ("point", "<1 2>", "<point <1 2>>")
    assert p == q and p != r and p == p
    assert (shape.type_name, str(shape)) == ("shape", "Line(4)")
    assert shape == shape and shape != plain.run('(import plain)\n(shape 4)')
    s = plain.Session()
    s.feed('(import plain)')
    assert s.feed('(shout "hi")') == "HI"
    with pytest.raises(TypeError, match="unhashable"):
        hash(p)
    s.feed("(def (inc n:num) n + 1)\n(def (fn_of g:_->_) g)")
    _, t = s.feed("((fn_of inc), (tally 1))")
    assert (t.type_name, str(t), repr(t)) == ("tally", "tally", "<tally tally>"), "tally has no show"


def test_tuples_of_more_than_twelve_positions(monkeypatch):
    long = module_of("long.tn", "long_py", "py-long")
    monkeypatch.chdir(PLAIN)
    three = tuple(range(3, 16))
    assert long.run("(import long)\n((from 3), (both (5, (from 3))))") == (three, (three, 23))
    assert long.run('(import long)\n(pieces "3 up")') == ("3 up", "up", 4, 1, 1, 2, 3, 4, 5, 6, 7, 8, (["3", "up"], three))
    with pytest.raises(long.Error, match=": long.pieces: invalid digit found in string$"):
        long.run('(import long)\n(pieces "up")')


def test_a_foreign_value_stays_in_its_thread(plain, monkeypatch):
    monkeypatch.chdir(PLAIN)
    point = "(import plain)\n(point 1 2)"
    p, made = plain.run(point), []
    assert_bound(p, {
        "type_name": lambda p: p.type_name, "__str__": str, "__repr__": repr, "__eq__": lambda p: p == p,
    }, plain.Error)
    assert raised_in_a_thread(lambda: made.append(plain.run(point))) == []
    for use in (lambda q: p == q, lambda q: q == p, lambda q: p != q, lambda q: q != p, lambda q: repr(plain.Tagged("t", q))):
        with pytest.raises(plain.Error, match="^a tenon.Foreign is used only in the thread that made it$"):
            use(made[0])
    made.clear()
    many = plain.run("(import plain)\n(list.map (point 1 2) (upto 1000))")
    assert raised_in_a_thread(many.clear) == []
    assert p == plain.run(point)


def test_the_module_stands_beside_tenon(plain):
    assert plain.run("1 + 2") == tenon.run("1 + 2") == 3
    assert plain.Error is not tenon.Error


def test_the_module_has_the_names_and_documentation_of_tenon(plain):
    assert public(plain) == NAMES
    assert plain.__doc__.startswith("Checks and runs Tenon programs (https://github.com/tenon-pl/tenon), with std and the libraries of plain.tn.\n")
    assert "Errors are plain_py.Error." in plain.__doc__
    assert undocumented(plain) == []


def test_a_library_written_for_tenon_takes_steps(monkeypatch):
    aware = module_of("aware_prog.tn", "aware_py", "py-aware")
    monkeypatch.chdir(PLAIN)
    out = []
    aware.run((PLAIN / "aware_prog.tn").read_text(), output=out.append)
    assert "".join(out) == AWARE
    s = aware.Session()
    s.feed("(import aware)")
    s.feed("(import @qualified aware_coin)")
    s.feed("(def (inc n:num) n + 1)")
    _, c, d, t = s.feed("(inc, (coin 5), (aware_coin.coin 5), (twin 1))")
    assert [(x.type_name, str(x)) for x in (c, d, t)] == [("coin", "5c"), ("coin", "5c"), ("twin", "twin")]


def test_literals_of_a_library_are_converted(monkeypatch):
    literals = module_of("literals_prog.tn", "literals_py", "py-literals")
    monkeypatch.chdir(PLAIN)
    assert literals.run("(import literals)\n(12_ds, 102pl, 50.0pc, (most 1))") == (3, [1, 0, 2], 0.5, 15)
    with pytest.raises(literals.Error, match="0_ds: its digits are all 0"):
        literals.run("(import literals)\n0_ds")


def test_functions_take_the_context_or_not(monkeypatch):
    context = module_of("context_prog.tn", "context_py", "py-context")
    monkeypatch.chdir(PLAIN)
    out = []
    with pytest.raises(context.Error, match="context.even: 3 is odd at depth 1"):
        context.run((PLAIN / "context_prog.tn").read_text(), output=out.append)
    assert "".join(out).startswith("0 7 depth 0\nmark 0\ntop 0\n")
    assert "".join(out).endswith(
        "(0, [2, 1]) [1, 2, 0] [0, 1, 2] [(a, 0), (b, 0)]\n(1, [2, 1]) [1, 2, 1] [10, 11, 12] [(a, 1), (b, 1)]\n1 AB ab\n1\n"
    )
    s = context.Session()
    s.feed("(import context)")
    a, b, c, w = s.feed("((long 3), (long 3), (long 4), (heavy 2))")
    assert (str(a), str(w)) == ("3m at 0", "2kg")
    assert a == b and a != c


def test_a_type_copied_by_clone_is_compared_and_written_by_rust_s_traits(monkeypatch):
    eqs = module_of("eqs_prog.tn", "eqs_py", "py-eqs")
    monkeypatch.chdir(PLAIN)
    out = []
    eqs.run((PLAIN / "eqs_prog.tn").read_text(), output=out.append)
    assert "".join(out) == '1 0 1 0 1 1 2\n1 0 1\n#1 [#1] (#1, Note("a")) Note("a") (box #1) [(box Note("a"))] #1\n1 a 4\n'
    a, b, n = eqs.run('(import eqs)\n((mark 1), (mark 1), (note "a"))')
    assert (a == b, str(a), str(n)) == (True, "#1", 'Note("a")')


def test_a_result_is_declared_or_ends_the_run():
    results = module_of("results.tn", "results_py", "py-results")
    number = '(def (number_of s:text) (case (ok n) (show n) (err why) why (parse s)))\n[(number_of "12"), (number_of "x")]'
    assert results.run("(import results)\n" + number) == ["12", "invalid digit found in string"]
    assert results.run('(import results)\n(def (value r) (case (ok n) (some n) (err _) none r))\n(map value (each ["1", "b"]))') == [1, None]
    with pytest.raises(results.Error, match="results.parsed: invalid digit found in string$"):
        results.run('(import results)\n(parsed "x")')


def test_a_rust_function_that_does_not_fit_is_named():
    out = tenonc_python("unfit_generic.tn", "unfit_generic_py", "py-unfit-generic")
    assert out.returncode != 0
    errors = [line for line in out.stderr.splitlines() if line[:1].islower() and line[:1].isascii() and not line.startswith("warning")]
    unfit = "the Rust function plain_lib::unfit"
    assert errors[:-1] == [
        f"unfit_generic.bump: {unfit}::bump does not fit the declaration (bump x:num) num: its parameter for x:num is `&mut i64`: write @mut before it (tenonc.md 3.1)",
        "unfit_generic.chars: the Rust function plain_lib::impls::chars does not fit the declaration (chars s:text) num: it is generic, and rustc cannot infer its type arguments: write them on the path (`@rust PATH::<T>`), or @rust TYPE before the parameter whose type is one of them (tenonc.md 3.1)",
        f"unfit_generic.width: {unfit}::width does not fit the declaration (width) num: it is generic: write its type arguments on the path (`@rust PATH::<T>`)",
    ]
    assert errors[-1].startswith("cargo build of ") and errors[-1].endswith("py-unfit-generic failed: 3 errors")


def test_a_structural_impl_for_a_type_without_clone_is_refused():
    out = tenonc_python("unfit_structural.tn", "unfit_structural_py", "py-unfit-structural")
    assert out.returncode != 0
    assert out.stderr.strip() == (
        "unfit_structural.(eq length): @structural says the impl compares as tenon_lang::Foreign does, which a library type "
        "without @clone need not implement: write the impl without @structural (tenonc.md 5)"
    )
