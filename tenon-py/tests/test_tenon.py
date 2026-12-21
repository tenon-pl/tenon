import contextlib
import gc
import io
import math
import subprocess
import sys
import threading
import types
import weakref

import pytest
import tenon


def test_values():
    assert tenon.run("1 + 2") == 3
    assert tenon.run('"a"') == "a"
    assert tenon.run(r'"a\n\t\\\""') == 'a\n\t\\"'
    assert tenon.run("(concat (one 1) (one 2))") == [1, 2]
    assert tenon.run("(1, \"x\")") == (1, "x")
    assert tenon.run("(index 5 (one 1))") is None
    assert tenon.run("(index 0 (one 1))") == 1
    big = 2**63 - 1
    assert tenon.run("9223372036854775807") == big
    assert tenon.run("(0x7fffffffffffffff, (one 0x7fffffffffffffff), (some 0x7fffffffffffffff), 0 - 1, 5 / (num 0), -big, 0xffffffffffffffff)".replace("big", str(big))) == (big, [big], big, -1, 0, -big, -1)
    assert tenon.run("0x1f") == 31
    for n in (12, 13, 25, 30):
        t = tuple(range(n))
        assert tenon.run(f"{t}") == t
        assert tenon.run(f"(({t}, 1), (one {t}))") == ((t, 1), [t])
    assert tenon.run("x = 3") is None


def test_floats():
    v = tenon.run("1.5 + 2.25")
    assert type(v) is float and v == 3.75
    assert tenon.run("3.0") == 3.0 and type(tenon.run("3.0")) is float
    assert tenon.run("(1.0 / 0.0, 0.0 - 1.0 / 0.0, inf, -inf, -1.5)") == (math.inf, -math.inf, math.inf, -math.inf, -1.5)
    assert math.isnan(tenon.run("nan"))
    assert math.isnan(tenon.run("0.0 / 0.0"))
    assert math.copysign(1.0, tenon.run("0.0 * (0.0 - 1.0)")) == -1.0
    assert tenon.run("(concat (one 0.5) (one 2.0e-3))") == [0.5, 0.002]
    assert tenon.run("(index 0 (one 1.5))") == 1.5
    p = tenon.Program('(import std.f64)\n((round 2.5), (f64 0xffffffffffffffff_u64), (f64 3), (num inf))')
    assert p.value_type == "(f64, f64, f64, num)"
    assert p.run() == (3.0, 2.0**64, 3.0, 2**63 - 1)
    s = tenon.Session()
    assert s.feed("1.0e20") == 1e20 and s.shown == "1.0e20"
    assert s.feed("0.1 + 0.2") == 0.1 + 0.2 and s.shown == "0.30000000000000004"


def test_a_map_is_a_foreign_value():
    d = tenon.run('(import std.dict)\n(of [("b", 2), ("a", 1)])')
    assert (type(d), d.type_name, str(d), repr(d)) == (tenon.Foreign, "dict", "{a: 1, b: 2}", "<dict {a: 1, b: 2}>")
    assert d == tenon.run('(import std.dict)\n(put "b" 2 (of [("a", 1)]))') and d != tenon.run('(import std.dict)\n(of [("a", 1)])')
    assert dict(tenon.run('(import std.dict)\n(entries (of [("b", 2), ("a", 1)]))')) == {"a": 1, "b": 2}
    assert str(tenon.run('(import std.dict)\n(of [(1, (some 2)), (2, none)])')) == "{1: (some 2), 2: none}"


def test_number_types():
    assert tenon.run("(-1i8, -128i8, 255u8, -9223372036854775808, 9223372036854775807, 4294967295u32, -2i16 * 3i16)") == (-1, -128, 255, -2**63, 2**63 - 1, 2**32 - 1, -6)
    assert tenon.run("(18446744073709551615u64, 0u64, -1u64, 0xffffffffffffffff)") == (2**64 - 1, 0, 2**64 - 1, -1)
    assert tenon.run("(some (-1))") == -1 and tenon.run("[(-1, 18446744073709551615u64)]") == [(-1, 2**64 - 1)]
    assert tenon.run("(concat (one (-1i32)) (one 7i32))") == [-1, 7]
    assert tenon.run("(index 0 (one (-5)))") == -5
    assert tenon.run("((num (-1i8)), (num 18446744073709551615u64), (u64 (-1)), (u16 (-1i32)))") == (-1, -1, 2**64 - 1, 65535)
    v = tenon.run("0.1_f32")
    assert type(v) is float and v == 0.10000000149011612
    p = tenon.Program("(type @derive eq @derive show r <neg: i32 | pos: u8>)\n((neg (-3i32)), (pos 200u8))")
    assert p.value_type == "(r, r)"
    assert p.run() == (tenon.Tagged("neg", -3), tenon.Tagged("pos", 200))
    s = tenon.Session()
    assert s.feed("-7i32") == -7 and s.shown == "-7"
    assert s.feed("1.5_f32 / 3.0_f32") == 0.5 and s.shown == "0.5"


def test_sums():
    p = tenon.Program("(type @derive eq @derive show color <red | green: num>)\nc = red\n(c, (green 3))")
    assert p.value_type == "(color, color)"
    assert p.run() == (tenon.Tagged("red"), tenon.Tagged("green", 3))
    s = tenon.Session()
    s.feed("(type @derive show account <acc: (name: text, balance: num)>)")
    assert s.feed('(acc ("ann", 5))') == tenon.Tagged("acc", ("ann", 5)) and s.shown == "(acc (.name = ann, .balance = 5))"
    out = []
    s.feed('(print (one (acc ("ann", 5))))', output=out.append)
    assert out == ["[(acc (.name = ann, .balance = 5))]\n"]
    assert repr(tenon.Tagged("green", 5)) == "Tagged(\"green\", 5)"
    p = tenon.Program("(type @derive show (maybe a) <none | some: a>)\n((program.some 3), (opt.some 4), (index 1 (one 2)))")
    assert p.value_type == "((maybe num), num?, num?)"
    assert p.run() == (tenon.Tagged("some", 3), 4, None)
    p = tenon.Program("(type @derive show (list a) <nil | cons: (a, (list a))>)\n(cons ((opt.some 1), (cons (opt.none, nil))))")
    assert p.run() == tenon.Tagged("cons", (1, tenon.Tagged("cons", (None, tenon.Tagged("nil")))))
    p = tenon.Program("(type @derive show (bx a) <bx: a>)\n((bx (1, 2)), (opt.some (3, 4)))")
    assert p.run() == (tenon.Tagged("bx", (1, 2)), (3, 4))


def test_assignments_in_source():
    p = tenon.Program("x = 5\ny = (some 4)\n(x, y)")
    assert p.value_type == "(num, num?)"
    assert p.run() == (5, 4)
    for read in (tenon.Program, tenon.run, tenon.check, tenon.Session().feed):
        with pytest.raises(tenon.Error, match="x is already defined at <source>:1:1: a source text defines a name once"):
            read("x = 3\nx\nx = 5")
    s = tenon.Session()
    s.feed("x = 3")
    s.feed("x = 5")
    assert s.feed("x") == 5
    with pytest.raises(tenon.Error, match="x holds num, so it cannot be bound to text"):
        s.feed('x = "s"')


def test_names_with_types():
    p = tenon.Program('x:num = 3\nxs:[num] = empty\no:num? = none\n(def (f t) (a:num, b) = t |> b)\n(x, xs, o, (f (1, "b")))')
    assert p.value_type == "(num, [num], num?, text)"
    assert p.run() == (3, [], None, "b")
    with pytest.raises(tenon.Error, match="x holds num, so it cannot be bound to text"):
        tenon.run('x:num = "a"')
    with pytest.raises(tenon.Error, match="unknown type foo"):
        tenon.check("x:foo = 3")
    s = tenon.Session()
    assert s.feed("x:[num] = empty") is None and s.feed("x") == []
    assert "x:[num] = empty" in s.show() and s.history == "x:[num] = empty\nx\n"
    again = tenon.Session()
    again.feed(s.show())
    assert again.show() == s.show() and again.feed("x") == []


def test_errors_and_warnings():
    with pytest.raises(tenon.Error, match="has operands of two types"):
        tenon.run('1 + "x"')
    with pytest.raises(tenon.Error, match="assertion"):
        tenon.run('(assert 0 "assertion")')
    assert tenon.check("2") == []
    assert any("never used" in w for w in tenon.check("(def (f x) 1)\n2"))
    p = tenon.Program("(def (f x) 1)\n2")
    assert p.warnings and p.run() == 2


def test_max_depth():
    p = tenon.Program("(def (f n:num) (f (n + 1)) + 1)\n(f 0)")
    with pytest.raises(tenon.Error, match="deeper than 2000 calls"):
        p.run()
    with pytest.raises(tenon.Error, match="deeper than 10 calls"):
        p.run(max_depth=10)


def test_session():
    s = tenon.Session()
    assert s.feed("20") == 20
    assert s.feed("0 - 1") == -1 and s.shown == "-1"
    assert s.feed("0u64 - 1u64") == 2**64 - 1 and s.shown == "18446744073709551615"
    with pytest.raises(tenon.Error, match=": 7 / 0: / takes no literal 0 as its divisor$"):
        s.feed("7 / 0")
    assert s.feed("inf") == math.inf and s.shown == "inf"
    assert s.feed("-0.0") == 0.0 and s.shown == "-0.0"
    assert s.feed("(def (inc x) x + 1)\n(def (fn_of g:_->_) g)") is None
    assert s.feed("(inc 1)") == 2 and s.shown == "2"
    with pytest.raises(tenon.Error, match="inc takes x:num; the value before it, a num, fits, but no @junction here hands it on"):
        s.feed("inc")
    f = s.feed("(fn_of inc)")
    assert isinstance(f, tenon.Function) and s.shown == "num->num"
    assert s.type_of("inc") == "num->num"
    assert s.feed('"t"') == "t" and s.shown == '"t"'
    assert "(def (inc x) x + 1)" in s.history
    assert "inc" in s.complete("in")
    assert "inc" in s.show()
    assert "inc" in s.info("inc")
    assert "filter" in s.browse("list")
    with pytest.raises(tenon.Error):
        s.feed("(inc")
    assert s.feed("n = 3") is None
    assert s.feed("n = 4") is None and s.feed("n") == 4
    s.feed("(def (g x) x)")
    assert s.warnings == []


def test_session_load(tmp_path, monkeypatch):
    (tmp_path / "lib").mkdir()
    f = tmp_path / "lib" / "m.tn"
    f.write_text("(def (twice x) x * 2)\n")
    monkeypatch.chdir(tmp_path)
    s = tenon.Session()
    assert s.load("lib.m") is None
    assert s.feed("(lib.m.twice 4)") == 8
    f.write_text("(def (twice x) x * 3)\n")
    assert s.load("lib.m") is None
    assert s.feed("(lib.m.twice 4)") == 12


def test_print_to_sys_stderr(capsys):
    assert tenon.run('(print "a" 1)\n2') == 2
    assert capsys.readouterr().err == "a 1\n"
    out = io.StringIO()
    with contextlib.redirect_stderr(out):
        tenon.Program('(print "b")').run()
    assert out.getvalue() == "b\n"


def test_output_callback():
    lines = []
    assert tenon.run('(print "a")\n(print "b" 2)\n3', output=lines.append) == 3
    assert lines == ["a\n", "b 2\n"]
    s = tenon.Session()
    s.feed("(def (f x:num) (print \"f\" x) |> x)")
    assert s.feed("(f 4)", output=lines.append) == 4
    assert lines[-1] == "f 4\n"


def test_output_callback_error():
    def fail(text):
        raise KeyError(text)
    with pytest.raises(KeyError):
        tenon.run('(print "a")\n1', output=fail)


NAMES = ["Error", "Foreign", "Function", "Program", "Session", "Tagged", "check", "run", "use_sys"]


def public(x):
    return sorted(n for n, v in vars(x).items() if not n.startswith("_") and not isinstance(v, types.ModuleType))


def undocumented(module):
    """The public names of `module`, and of the members of its classes, without documentation."""
    found = []
    for n in public(module):
        x = getattr(module, n)
        if not (x.__doc__ or "").strip():
            found.append(n)
        if isinstance(x, type):
            found += [f"{n}.{m}" for m in public(x) if not (getattr(x, m).__doc__ or "").strip()]
    return found


def test_names():
    assert public(tenon) == NAMES
    assert {getattr(tenon, n).__module__ for n in NAMES[:6]} == {"tenon"}
    assert issubclass(tenon.Error, Exception)


def test_documentation():
    assert tenon.__doc__.startswith("Checks and runs Tenon programs (https://github.com/tenon-pl/tenon), with its standard library std.\n")
    assert undocumented(tenon) == []
    assert "max_depth: the largest number of nested calls" in tenon.Program.run.__doc__


def test_programs_run_many_times():
    p = tenon.Program('(print "a" 1)\n5')
    out = []
    assert (p.run(output=out.append), p.run(None, out.append)) == (5, 5)
    assert out == ["a 1\n", "a 1\n"]
    assert p.value_type == "num" and p.warnings == []
    assert tenon.Program("((index 0 (one 1)), (one 1), 2)").value_type == "(num?, [num], num)"
    nothing = tenon.Program("x = 3")
    assert (nothing.value_type, nothing.run(), nothing.warnings) == (None, None, ["x is defined and never read"])


def test_check_does_not_run():
    assert tenon.check('(assert 0 "run")') == []
    with pytest.raises(tenon.Error, match=": unknown name nosuch$"):
        tenon.check("(nosuch 1)")


def test_run_drops_warnings():
    script = 'import tenon; tenon.run("x = 3"); tenon.run("(print 1)"); tenon.Session().feed("(def (g x:num) (y = 1 |> x))")'
    out = subprocess.run([sys.executable, "-c", script], capture_output=True, text=True, timeout=60)
    assert (out.returncode, out.stdout, out.stderr) == (0, "", "1\n")


def test_errors_are_those_of_the_command():
    with pytest.raises(tenon.Error) as e:
        tenon.run('(assert 0 "no")')
    assert str(e.value) == "<source>:1:1: no", "the line tenon writes, its position in the source given"
    with pytest.raises(tenon.Error, match=": 256u8: number too large; u8 literals are at most 255$"):
        tenon.run("256u8")
    with pytest.raises(tenon.Error, match=": the program writes its value red: color has no show: "):
        tenon.run("(type color <red | blue>)\nred")
    with pytest.raises(tenon.Error, match=": the program writes its value, and inc is num->num .*: function values have no show$"):
        tenon.run("(def (inc x:num) x + 1)\ninc")


def test_imports_are_counted_from_the_current_directory(tmp_path, monkeypatch):
    (tmp_path / "lib.tn").write_text("limit = 2\n")
    monkeypatch.chdir(tmp_path)
    assert tenon.run("(import lib)\nlib.limit = 3\nlib.limit") == 3


def test_tagged():
    t = tenon.Tagged("red")
    assert (t.tag, t.value) == ("red", None) and t == tenon.Tagged("red", None)
    assert t != tenon.Tagged("blue") and t != tenon.Tagged("red", 1) and t != "red"
    assert tenon.Tagged("red", [1]) == tenon.Tagged("red", [1]) != tenon.Tagged("red", [2])
    assert repr(t) == 'Tagged("red")'
    with pytest.raises(TypeError, match="unhashable"):
        hash(t)


def test_options_in_options():
    p = tenon.Program("((some (index 0 (one 1))), (some (index 5 (one 1))))")
    assert p.value_type == "(num??, num??)" and p.run() == (1, None)


def test_functions():
    s = tenon.Session()
    s.feed("(def (inc n:num) n + 1)")
    f, n = s.feed("(inc, 1)")
    assert isinstance(f, tenon.Function) and repr(f) == "<tenon function>" and n == 1
    assert s.shown == "(num->num, num)"
    with pytest.raises(TypeError, match="not callable"):
        f()


def test_a_result_is_tagged():
    defs = "(def (inc n:num) n + 1)\n(def (as_is r:(result (num->num) text)) r)\n"
    ok, err = (tenon.Session().feed(defs + last) for last in ["(as_is (ok inc))", '(as_is (err "none"))'])
    assert (ok.tag, type(ok.value), err) == ("ok", tenon.Function, tenon.Tagged("err", "none"))


def test_sums_that_carry_functions():
    s = tenon.Session()
    s.feed("(type sw <on: num->num | off>)\n(def (inc n:num) n + 1)")
    on = s.feed("(on inc)")
    assert (type(on), on.tag, type(on.value), s.shown) == (tenon.Tagged, "on", tenon.Function, "sw")
    assert repr(on) == 'Tagged("on", <tenon function>)'
    assert s.feed("off") == tenon.Tagged("off") and s.shown == "sw"
    pair = s.feed("((on inc), 1)")
    assert pair[0].tag == "on" and pair[1] == 1 and s.shown == "(sw, num)"
    s.feed("(impl (show sw) (def (show s:sw) (case on \"on\" off \"off\" s)))")
    assert s.feed("(on inc)").tag == "on" and s.shown == "on"
    p = tenon.Program("(type sw <on: num->num | off>)\n(impl (show sw) (def (show s:sw) (case on \"on\" off \"off\" s)))\n(on id)")
    assert p.value_type == "sw" and isinstance(p.run().value, tenon.Function)


def raised_in_a_thread(f):
    raised = []

    def call():
        try:
            f()
        except BaseException as e:
            raised.append(e)
    t = threading.Thread(target=call)
    t.start()
    t.join(60)
    return raised


def assert_bound(x, uses, error=tenon.Error):
    """Every method and attribute of the class of `x` is used by `uses`, and each raises `error` in another thread."""
    cls, own = type(x).__name__, set(vars(type(x))) - {"__new__", "__doc__", "__module__", "__hash__"}
    assert own - set(uses) <= {"__ne__", "__lt__", "__le__", "__gt__", "__ge__"}, "a method or an attribute not tried"
    for name, use in uses.items():
        [e] = raised_in_a_thread(lambda: use(x))
        assert type(e) is error, f"{cls}.{name}: {e!r}"
        assert str(e) == f"a tenon.{cls} is used only in the thread that made it"


def test_threads(capfd):
    assert_bound(tenon.Program("1"), {
        "run": lambda p: p.run(), "warnings": lambda p: p.warnings, "value_type": lambda p: p.value_type,
    })
    s = tenon.Session()
    assert_bound(s, {
        "feed": lambda s: s.feed("1"), "load": lambda s: s.load("f64"), "warnings": lambda s: s.warnings,
        "shown": lambda s: s.shown, "type_of": lambda s: s.type_of("1"), "info": lambda s: s.info("num"),
        "browse": lambda s: s.browse(), "show": lambda s: s.show(), "history": lambda s: s.history,
        "complete": lambda s: s.complete("in"),
    })
    assert s.feed("1") == 1 and s.history == "1\n", "its own thread goes on using it"
    seen = []
    s.feed("(print 1)", output=lambda text: seen.extend(raised_in_a_thread(lambda: s.shown)))
    assert [type(e) for e in seen] == [tenon.Error], "also while it runs"
    assert raised_in_a_thread(lambda: tenon.run("1 + 2")) == []
    assert raised_in_a_thread(lambda: tenon.Session().feed("1")) == []
    assert capfd.readouterr().err == ""


def test_dropped_in_another_thread(capfd):
    class Out:
        def write(self, text):
            pass
    out = Out()
    kept, s = weakref.ref(out), [tenon.Session()]
    s[0].feed("1", output=out.write)
    del out
    assert raised_in_a_thread(s.clear) == []
    assert kept() is not None, "the value is freed in its own thread"
    tenon.Program("1").run()
    assert kept() is None

    made = []
    assert raised_in_a_thread(lambda: made.extend([tenon.Session(), tenon.Program("1")])) == []
    for x in made:
        with pytest.raises(tenon.Error, match="only in the thread that made it"):
            x.warnings
    made.clear()
    del x
    gc.collect()
    assert capfd.readouterr().err == ""


def test_a_session_used_by_its_own_output():
    s = tenon.Session()
    uses = [lambda: s.feed("2"), lambda: s.shown, lambda: s.show()]
    for use in uses:
        with pytest.raises(RuntimeError, match="^the session is running an item, whose output cannot use it$"):
            s.feed("(print 1)", output=lambda text: use())
    assert s.feed("3") == 3


def test_session_errors_leave_nothing():
    s = tenon.Session()
    s.feed("k = 5\n7")
    with pytest.raises(tenon.Error, match="^<source>:2:1: no$"):
        s.feed('k = 6\n(assert 0 "no")')
    assert (s.warnings, s.shown) == ([], None)
    assert s.feed("k") == 5
    assert s.history == ":{\nk = 5\n7\n:}\nk\n"
    assert s.feed("(def (g x:num) (y = 1 |> x))") is None
    assert s.warnings == ["g: variable y is bound and never read"]
    assert s.feed("1") == 1 and s.warnings == []


def test_session_queries(tmp_path, monkeypatch):
    s = tenon.Session()
    s.feed("(def (inc n:num) n + 1)")
    s.feed("k = 5")
    s.feed("# A lamp.\n(type lamp <dark | lit>)")
    assert s.info("lamp") == "lamp is a type of module program\n# A lamp.\n(type lamp <dark | lit>)\n"
    assert s.info("program") == "program is a module\n# the program's own module\n"
    s = tenon.Session()
    s.feed("(def (inc n:num) n + 1)")
    s.feed("k = 5")
    assert s.info("k") == "k is a variable of module program\nk:num = 5\n"
    assert s.browse() == "# defined by def:\n(program.inc n:num) num\n# variables:\nprogram.k:num\n"
    assert s.show() == "# (inc n:num) num\n(def (inc n:num) n + 1)\nk = 5\n"
    assert s.complete("in") == ["inc", "index", "inf"]
    with pytest.raises(tenon.Error, match=r"^import std\.list: every program opens std\.list$"):
        s.load("std.list")
    assert s.load("std.f64") is None and s.history.endswith("k = 5\n:load std.f64\n")
    for f in (lambda: s.info("nosuch"), lambda: s.browse("nosuch"), lambda: s.type_of("k = 5"), lambda: s.load("nosuch")):
        with pytest.raises(tenon.Error):
            f()


def test_an_item_whose_output_raised_stays():
    def fail(text):
        raise KeyError(text)
    s = tenon.Session()
    with pytest.raises(KeyError, match="a 5"):
        s.feed('k = 5\n(print "a" k)\n(print "b")\n7', output=fail)
    assert s.shown == "7" and s.feed("k") == 5


def test_output_error_comes_before_the_error_of_the_run():
    out = []

    def fail(text):
        out.append(text)
        raise KeyError(text)
    with pytest.raises(KeyError, match="a"):
        tenon.run('(print "a")\n(print "b")\n(assert 0 "bad")', output=fail)
    assert out == ["a\n", "b\n"], "the run goes on"


SYS_OFF = r"import std\.sys: this host does not provide the module std\.sys \(files, standard input and arguments\)$"


def in_a_process(code, cwd, text=""):
    """What `code` writes to stdout run by a Python of its own: a process installs its libraries once."""
    out = subprocess.run([sys.executable, "-c", "import tenon\n" + code], cwd=cwd, input=text, capture_output=True, text=True, encoding="utf-8", timeout=60)
    assert out.returncode == 0, out.stderr
    return out.stdout


def test_sys_is_off_unless_turned_on():
    for run in (tenon.run, tenon.Session().feed):
        with pytest.raises(tenon.Error, match=SYS_OFF):
            run("(import std.sys)")
    with pytest.raises(tenon.Error, match="^use_sys comes before the first program or session: the libraries are installed$"):
        tenon.use_sys()


def test_use_sys(tmp_path):
    code = """
tenon.use_sys(["a", "b c"])
print(tenon.run('(import std.sys)\\n(must (write "x.txt" "1"))\\n(show args) + (must (read "x.txt")) + (must stdin)'))
s = tenon.Session()
s.feed("(import std.sys)")
print(s.feed("args"), s.feed("(length args)"))
try:
    tenon.run('(import std.sys)\\n(must (read "no.txt"))')
except tenon.Error as e:
    print(e)
tenon.use_sys()
print(tenon.run("(import std.sys)\\nargs"))
"""
    assert in_a_process(code, tmp_path, "in") == "[a, b c]1in\n['a', 'b c'] 2\n<source>:2:1: cannot read no.txt: not found\n[]\n"
    assert (tmp_path / "x.txt").read_bytes() == b"1"
