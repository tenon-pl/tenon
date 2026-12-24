//! What a host reads and runs through the public names of `tenon_lang` (`docs/host.md`): a
//! definition called from Rust, the state of a run, the queries of `Compiled` and `Registry`,
//! values and names; with the library `api` installed after std.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::rc::Rc;
use tenon_lang::{Carrier, Cx, Error, Foreign, Full, Library, Obj, Options, Program, RunStep, Shape, Step, Sym, Ty, Value, execute, execute_then, installed, rust_path, typed};

const API: &str = "\
# The module api, which every program opens.

(import std.num)
(import std.io)

(crate \"here\" @path \"lib\")
(crate \"there\" \"1.2\" @feature \"f\" @no_default_features)
(rust crate::lib)

# A numbered box.
(foreign @clone @rust crate::lib::Box box obj)
# A word of 32 bits.
(foreign @rust u32 small word)

# A box of n.
(extern @pure (box_of n:num) box)
# The innermost level, 0 outside any.
(extern (level) num)
# p one level deeper.
(extern (deeper p:num->num n:num) num)
# Whether p and q tell themselves apart by the same number.
(extern (same_fn p:num->a q:num->a n:num) num)
# Panics for 0, else n.
(extern (burst n:num) num)
# The sum of the twenty numbers.
(extern @pure (sum_of a:num b:num c:num d:num e:num f:num g:num h:num i:num j:num k:num l:num m:num n:num o:num p:num q:num r:num s:num t:num) num)
";

const MORE: &str = "\
# The module more, which a program imports.

(import std.num)

# The most of it.
most = 7
least = 1
(def @inline (twice n:num) n * 2)
# n plus most.
(def (up n:num) n + most)
";

mod lib {
    use super::*;

    #[derive(Clone)]
    pub struct Box(pub i64);

    impl Foreign for Box {
        const NAME: &'static str = "box";
        fn same(&self, o: &Box) -> bool {
            self.0 == o.0
        }
        fn show(&self) -> String {
            format!("box {}", self.0)
        }
    }

    pub struct Level(pub i64);

    pub fn box_of(n: i64) -> Box {
        Box(n)
    }

    pub fn level(cx: &Cx) -> i64 {
        cx.state::<Level>().map_or(0, |l| l.0)
    }

    pub fn deeper<S: Step<i64, i64>>(cx: &Cx, p: &S, n: i64) -> Result<i64, Error> {
        cx.with_state(Rc::new(Level(level(cx) + 1)), || p.call(cx, n))
    }

    pub fn same_fn<S: Step<i64, Value>>(cx: &Cx, p: &S, q: &S, _: i64) -> i64 {
        (p.id(cx).is_some() && p.id(cx) == q.id(cx)) as i64
    }

    pub fn burst(n: i64) -> i64 {
        if n == 0 {
            std::panic::resume_unwind(std::boxed::Box::new("burst"));
        }
        n
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sum_of(_: &Cx, a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64, i: i64, j: i64, k: i64, l: i64, m: i64, n: i64, o: i64, p: i64, q: i64, r: i64, s: i64, t: i64) -> i64 {
        [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t].iter().sum()
    }
}

thread_local! {
    static STARTS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

fn library() -> Library {
    type F = RunStep<i64, i64>;
    let mut l = Library::new("api");
    l.source_file("api", &file("api.tn"), API).source("more", MORE, "more for tests").opens("api");
    l.foreign::<lib::Box>(rust_path!(crate::lib::Box)).word::<u32>("small", "u32");
    l.typed("api.box_of", typed!(lib::box_of));
    l.typed("api.level", typed!(lib::level));
    l.typed("api.deeper", typed!(lib::deeper::<F>));
    l.typed("api.same_fn", typed!(lib::same_fn::<RunStep<i64, Value>>));
    l.typed("api.burst", typed!(lib::burst));
    l.typed("api.sum_of", typed!(lib::sum_of));
    l.on_start(|_| STARTS.set((STARTS.get().0 + 1, STARTS.get().1)));
    l.on_start(|_| STARTS.set((STARTS.get().0, STARTS.get().1 + 1)));
    l
}

fn file(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/host-api").join(name)
}

fn install() {
    tenon_lang::install(vec![tenon_std::library(), library()]).unwrap_or_else(|e| panic!("{e}"));
}

fn read(source: &str) -> tenon_lang::Compiled {
    install();
    let mut p = Program::new();
    p.read(source.to_string()).unwrap_or_else(|e| panic!("{e}"));
    p.finish().unwrap_or_else(|e| panic!("{e}")).0
}

fn run(source: &str) -> Result<Option<String>, String> {
    execute(&read(source), &Options::default()).map(|r| r.written).map_err(|e| e.to_string())
}

fn word(v: Result<Value, Error>) -> Result<u64, String> {
    match v {
        Ok(Value::Word(n)) => Ok(n),
        Ok(_) => Err("no word".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[test]
fn a_definition_is_called_from_rust() {
    let c = read("(def @junction (apply step x) (step x))\nk = 3\n(def (up n:num) n + k)\n(def (two a:num n:num) a + n)\n(def (seen n:num) (deeper (id * 0 + level) n) * 10 + level)\n(def (down n:num) n |> (if (id == 0) 0 (1 + (down (id - 1)))))\n(up 1)");
    assert!(c.function("program.two").is_none() && c.function("program.none").is_none(), "only one without parameters but the last");
    execute_then(&c, &Options::default(), || {
        let up = c.function("program.up").unwrap();
        assert_eq!(word(up.call(Value::Word(4))), Ok(7));
        assert_eq!(up.name(), "up");
        assert!(up.id().is_some() && up.id() == c.function("program.up").unwrap().id());
        let seen = c.function("program.seen").unwrap();
        assert_ne!(up.id(), seen.id());
        assert_eq!(word(seen.call(Value::Word(0))), Ok(10), "a run of its own, with no state");
        assert_eq!(word(seen.call_with(Value::Word(0), Rc::new(lib::Level(5)))), Ok(65), "the state given is innermost");
        let down = c.function("program.down").unwrap();
        assert_eq!(word(down.call(Value::Word(1000))), Ok(1000));
        assert_eq!(word(down.call(Value::Word(5000))), Err("recursion deeper than 2000 calls in down, the run's limit".into()));
        assert_eq!(word(up.call(Value::Word(4))), Ok(7), "the error of a call is its result alone");
    })
    .unwrap();
}

#[test]
fn a_tag_whose_definition_writes_a_tuple_holds_its_positions() {
    let c = read("(type (lst a) <nil | cons: (a, (lst a))>)\n(type (bx a) <bx: a>)\n(def (one n:num) (cons (n, nil)))\n(def (pair n:num) (bx (n, n)))\n1");
    execute_then(&c, &Options::default(), || {
        let one = c.function("program.one").unwrap().call(Value::Word(4)).unwrap_or_else(|_| panic!("a list"));
        assert!(matches!(&one, Value::Tag(t, vs) if *t == Sym::of("cons") && matches!(vs[..], [Value::Word(4), Value::Sum(..)])));
        assert_eq!(one.tag_name(), Some(Sym::of("cons")));
        let pair = c.function("program.pair").unwrap().call(Value::Word(5)).unwrap_or_else(|_| panic!("a box"));
        assert!(matches!(&pair, Value::Sum(_, Some(t)) if matches!(&***t, Value::Tuple(vs) if vs.len() == 2)), "a type variable that stands for a tuple holds it as one value");
    })
    .unwrap();
}

fn caught<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

#[test]
fn a_panic_of_a_host_function_ends_the_scopes_it_leaves() {
    let defs = "(def @junction (apply step x) (step x))\nk = 3\ng = \"out\"\n(def (get n:num) (n + k, g))\n";
    let c = read(&format!("{defs}(def (f n:num) k = k + 1 |> g = \"in\" |> (if (n == 0) (burst n) (f (n - 1)) 0))\n(def (deep n:num) k = 9 |> (if (n == 0) (f 3) 1 + (deep (n - 1)) 0))\n(get 0)"));
    let wrong = read(&format!("{}(def (f n:num) k = 60 |> (burst n))\n(f 0)", defs.replace("k = 3", "k = 50")));
    execute_then(&c, &Options::default(), || {
        let (k, g) = (c.global("program.k").unwrap(), c.global("program.g").unwrap());
        let now = || (k.word(), matches!(g.value(), Value::Str(s) if &**s == "out"));
        for f in ["program.f", "program.deep"] {
            assert!(caught(|| c.function(f).unwrap().call(Value::Word(1000))).is_none(), "{f}");
            assert_eq!(now(), (Some(3), true), "{f}");
        }
        assert!(caught(|| execute(&wrong, &Options::default())).is_none());
        assert_eq!(now(), (Some(3), true), "a run in a run");
        let get = c.function("program.get").unwrap();
        assert!(matches!(get.call(Value::Word(1)), Ok(Value::Tuple(t)) if matches!(t[0], Value::Word(4))));
    })
    .unwrap();
    assert_eq!(c.global("program.k").unwrap().word(), None, "no run is under way");
}

#[test]
fn a_panic_of_a_host_function_leaves_a_session_as_it_was() {
    let mut s = tenon_lang::Session::new(vec![tenon_std::library(), library()]).unwrap();
    s.feed("k = 3\nx:num = 4").unwrap();
    assert!(caught(|| s.feed("k = 5\nx = 6\ny = (burst 0)")).is_none());
    assert_eq!(s.feed("(k, x)").unwrap().shown.as_deref(), Some("(3, 4)"));
    assert!(s.feed("y").is_err(), "nothing of the text is read");
    assert_eq!(s.history(), "k = 3\nx:num = 4\n(k, x)\n".replace("k = 3\nx:num = 4\n", ":{\nk = 3\nx:num = 4\n:}\n"));
}

#[test]
fn the_state_of_a_run_is_the_innermost_one() {
    assert_eq!(run("(def @junction (apply step x) (step x))\n(def (at n:num) n * 0 + level)\n(level, (deeper at 0), (deeper (deeper at) 0), level)").unwrap().as_deref(), Some("(0, 1, 2, 0)"));
}

#[test]
fn a_host_function_takes_twenty_parameters_after_the_context() {
    assert_eq!(run("(sum_of 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20)").unwrap().as_deref(), Some("210"));
}

#[test]
fn a_library_has_one_on_start() {
    install();
    let before = STARTS.get();
    run("1").unwrap();
    assert_eq!(STARTS.get(), (before.0, before.1 + 1), "the last one given, called once as a program starts");
}

#[test]
fn a_compiled_program_tells_what_it_defines() {
    let c = read("(import api.more)\na = 1\n(def (f x:num) (x, (twice x)))\nb = 2\n(def (more.up n:num) n - 1)\n(f 3)");
    assert_eq!(c.full_names("f"), ["program.f"]);
    assert_eq!(c.full_names("up"), ["api.more.up"]);
    assert_eq!(c.full_names("nothing"), Vec::<String>::new());
    assert_eq!((c.variables("program"), c.variables("api.more")), (vec!["a", "b"], vec!["most", "least"]));
    assert_eq!(c.signature("up").as_deref(), Some("(up n:num) num"));
    assert_eq!(c.signature("more.up").as_deref(), Some("(up n:num) num"));
    assert_eq!(c.signature("a").as_deref(), Some("num"));
    assert_eq!(c.signature("g"), None);
    assert_eq!(c.def_signatures(|m| m == "program"), ["(program.f x:num) (num, num)"]);
    assert_eq!(c.def_signatures(|m| m == "api.more"), ["@inline (more.twice n:num) num", "(more.up n:num) num"]);
    assert_eq!(c.value_type().map(|t| c.shown_type(&t)).as_deref(), Some("(num, num)"));
    assert_eq!(c.def_body("program.f").unwrap().text(), "(x, (twice x))");
    assert!(c.def_body("program.g").is_none() && c.global("program.c").is_none());
    assert_eq!(c.did_you_mean("no pass dwn".into(), "dwn", ["up", "down"]), "no pass dwn; did you mean down?");
    assert_eq!(c.did_you_mean("no pass xyzzy".into(), "xyzzy", ["up", "down"]), "no pass xyzzy");
    let most = c.global("api.more.most").unwrap();
    let ((), seen) = execute_then(&c, &Options::default(), || (most.word(), matches!(most.value(), Value::Word(7)), most.with(Value::Word(9), || most.word()), most.word())).map(|(_, s)| ((), s)).unwrap();
    assert_eq!(seen, (Some(7), true, Some(9), Some(7)));
    assert!(most.word().is_none() && matches!(most.value(), Value::Nothing), "outside a run it holds no value");
}

#[test]
fn the_registry_tells_what_is_installed() {
    install();
    let r = installed();
    let modules: Vec<(&str, &str, bool)> = r.modules().into_iter().map(|m| (m.name, m.about, m.opened)).collect();
    assert_eq!(modules.iter().map(|m| m.0).collect::<Vec<_>>(), ["std.opt", "std.list", "std.pipe", "std.flow", "std.num", "std.io", "std.result", "api", "std.f64", "std.text", "std.dict", "api.more"], "those every program opens, in the order of opens, then the others");
    assert_eq!(modules[7..], [("api", "", true), ("std.f64", modules[8].1, false), ("std.text", modules[9].1, false), ("std.dict", modules[10].1, false), ("api.more", "more for tests", false)]);
    assert!(r.builtins().iter().enumerate().all(|(i, b)| b.id == i));
    let find = |n: &str| r.builtins().iter().find(|b| b.sig.full_name() == Full::of_text(n)).unwrap();
    let box_of = find("api.box_of");
    assert_eq!((box_of.name, box_of.module, &*box_of.sig.doc, box_of.sig.op), (Sym::of("box_of"), Sym::of("api"), "A box of n.", None));
    assert_eq!(r.rust_path(&box_of.sig).as_deref(), Some("crate::lib::box_of"));
    let Ty::Foreign(e, _) = &box_of.sig.result else { panic!("a foreign type") };
    let t = r.rust_type(*e).unwrap();
    assert_eq!((t.name, t.module, t.path, t.carrier), (Sym::of("box"), Sym::of("api"), "host_api::lib::Box", Carrier::Obj));
    assert_eq!(t.id, std::any::TypeId::of::<lib::Box>());
    let Ty::Foreign(e, _) = &find("api.level").sig.result else { panic!("a foreign type") };
    assert_eq!((r.rust_type(*e).unwrap().path, r.rust_type(*e).unwrap().carrier), ("i64", Carrier::Word));
    let here: Vec<tenon_lang::Crate> = r.crates().into_iter().filter(|c| c.module == "api").collect();
    let plain = |name: &str| tenon_lang::Crate { module: "api", name: name.into(), version: None, path: None, git: None, features: vec![], default_features: true };
    assert_eq!(here, [tenon_lang::Crate { path: Some(file("lib")), ..plain("here") }, tenon_lang::Crate { version: Some("1.2".into()), features: vec!["f".into()], default_features: false, ..plain("there") }], "@path is joined to the directory of the source's file");
    let c = read("(import api.more)\n1");
    let listing = r.module_listing("api", &c);
    assert!(listing.starts_with("# A numbered box.\n(foreign box obj)\n# A word of 32 bits.\n(foreign small word)\n"), "{listing}");
    assert!(listing.contains("# A box of n.\n(extern @pure (api.box_of n:num) box)\n"), "{listing}");
    assert!(r.module_listing("api.more", &c).contains("(more.up n:num) num\n"));
}

#[test]
fn values_are_made_and_read() {
    install();
    let w = Value::Word;
    let some = Value::some(w(3));
    assert!(matches!(some.as_some(), Some(Value::Word(3))) && Value::none().as_some().is_none() && Value::opt(None).same(&Value::none()) && Value::opt(Some(w(3))).same(&some));
    assert_eq!((some.tag_name(), Value::none().tag_name(), w(1).tag_name()), (Some(Sym::of("some")), Some(Sym::of("none")), None));
    assert!(matches!(some.into_some(), Some(Value::Word(3))));
    let (ok, err) = (Value::ok(w(3)), Value::err(w(4)));
    assert!(matches!((ok.as_result(), err.as_result()), (Ok(Value::Word(3)), Err(Value::Word(4)))) && !ok.same(&err) && !ok.same(&Value::err(w(3))));
    assert_eq!((ok.tag_name(), err.tag_name()), (Some(Sym::of("ok")), Some(Sym::of("err"))));
    assert!(matches!((ok.into_result(), err.into_result()), (Ok(Value::Word(3)), Err(Value::Word(4)))));
    assert!(!Value::Float(f64::NAN).same(&Value::Float(f64::NAN)) && Value::Float(0.0).same(&Value::Float(-0.0)) && !w(0).same(&Value::Float(0.0)));
    assert_eq!(size_of::<Value>(), 16);
    let o = Obj::new(lib::Box(4));
    assert!(o.only());
    let p = o.clone();
    assert!(!o.only() && o.same(&p) && o.same(&Obj::new(lib::Box(4))) && !o.same(&Obj::new(lib::Box(5))));
    assert_eq!((o.show(), o.type_name(), o.get::<lib::Box>().map(|b| b.0)), ("box 4".into(), "box", Some(4)));
    let mut t: tenon_lang::Inner<Vec<u64>> = vec![1].into();
    t.push(2);
    assert_eq!((t.len(), t.take()), (2, vec![1, 2]));
}

#[test]
fn names_are_numbers_of_texts() {
    let (a, b) = (Sym::of("host_api_b"), Sym::of_static("host_api_a"));
    assert!(a == Sym::of("host_api_b") && a == "host_api_b" && a == *"host_api_b" && a != b && a > b, "ordered by text");
    assert_eq!((a.len(), a.as_str(), a.as_ref() as &str, a.to_string()), (10, "host_api_b", "host_api_b", "host_api_b".into()));
    assert!(Sym::find("host_api_a") == Some(b) && Sym::find("host_api_never").is_none() && Sym::default() == Sym::EMPTY && Sym::EMPTY.is_empty());
    let f = Full::of_text("geo.shapes.area");
    assert_eq!((f.module(), f.name(), f.to_string()), (Sym::of("geo.shapes"), Sym::of("area"), "geo.shapes.area".into()));
    assert!(Full::new(Sym::of("geo.shapes"), Sym::of("area")) == f && Full::find("geo.shapes.area") == Some(f) && Full::find("geo.shapes.never_area").is_none());
    assert_eq!((Full::of_text("area").module(), Full::of_text("area").to_string()), (Sym::EMPTY, "area".into()));
}

/// A prefix operator's full name prints with its `@prefix`, and is read back so.
#[test]
fn a_prefix_operator_is_named_as_it_prints() {
    install();
    let not = installed().builtins().iter().find(|b| b.sig.op == Some(tenon_lang::Operator::Prefix)).unwrap().sig.full_name();
    assert_eq!(not.to_string(), "@prefix std.num.!");
    assert!(Full::of_text("@prefix std.num.!") == not && Full::find("@prefix std.num.!") == Some(not) && Full::of_text("num.!") != not);
}

#[test]
fn shapes_are_written_in_words() {
    use tenon_lang::{Rep, RepRef};
    let (any, word) = (|| Box::new(Shape::Any), || Box::new(u32::shape()));
    let obj = |n: &'static str, args: Vec<Shape>| Shape::Obj(std::any::TypeId::of::<()>(), n, args);
    for (s, text) in [
        (u64::shape(), "a word"),
        (f32::shape(), "a float"),
        (String::shape(), "a text"),
        (Shape::Ref(Box::new(str::shape())), "a text"),
        (obj("tally", vec![]), "a tally"),
        (obj("array", vec![u8::shape()]), "an array of a word"),
        (Shape::Opt(word()), "none or a word"),
        (Shape::Any, "any value"),
        (Shape::Tuple(vec![i8::shape(), str::shape()]), "(a word, a text)"),
        (Shape::Step(any(), word()), "a function from any value to a word"),
        (Shape::Cond(word()), "a condition on a word"),
        (Shape::Many(Box::new(Shape::Cond(word()))), "several of a condition on a word"),
        (Shape::Cx, "the context"),
        (Shape::TailParam(any()), "a @tail parameter on any value"),
        (Shape::Tail(any()), "a @tail parameter's call on any value"),
        (Shape::Dict, "a dictionary"),
        (Shape::Apply(Box::new(str::shape())), "a value with its dictionary giving a text"),
        (Shape::Nothing, "no value"),
    ] {
        assert_eq!(s.to_string(), text);
    }
}

#[test]
fn a_program_is_run_from_its_text() {
    install();
    let o = tenon_lang::run("x = 1\n(def (f n) n)\nx + 1", &Options::default()).unwrap();
    assert!(matches!(o.value, Some(Value::Word(2))));
    assert_eq!(o.warnings, ["(def (f n) ...) is never used: it runs only where a later item calls it"]);
    let text: tenon_lang::Text = std::borrow::Cow::Borrowed("x = 1").into();
    assert_eq!(&*text, "x = 1");
    assert!(tenon_lang::run(text, &Options::default()).unwrap().value.is_none(), "the last statement is an assignment");
    assert_eq!(Options::default().max_depth, 2000);
}

#[test]
fn a_function_of_two_parameters_taken_by_its_first_keeps_its_number() {
    let defs = "(def (add k:num n:num) n + k)\n(def (mul k:num n:num) n * k)\n(def (mk n:num) (add n))\ng:num->num->num = add\nh:num->num->num = mul\n(def (by f:num->num->num) (same_fn f f 1))\n";
    for (call, same) in [("g g", "1"), ("g add", "1"), ("add add", "1"), ("g h", "0"), ("g mul", "0"), ("mk mk", "1"), ("g mk", "0")] {
        assert_eq!(run(&format!("{defs}(same_fn {call} 1)")).unwrap().as_deref(), Some(same), "{call}");
    }
    assert_eq!(run(&format!("{defs}(by add) + (by g)")).unwrap().as_deref(), Some("2"));
}

#[test]
fn a_reply_tells_the_type_of_its_value() {
    let mut s = tenon_lang::Session::new(vec![tenon_std::library(), library()]).unwrap();
    let r = s.feed("(\"a\", 1)").unwrap();
    assert_eq!((r.shown.as_deref(), r.ty.map(|t| t.to_string()).as_deref(), r.warnings.len()), (Some("(a, 1)"), Some("(text, num)"), 0));
    let r = s.feed("y = 1").unwrap();
    assert!(r.value.is_none() && r.shown.is_none() && r.ty.is_none());
    assert_eq!(s.feed("\"a\"").unwrap().shown.as_deref(), Some("\"a\""), "a text in quotes");
    assert!(s.load("api.more").unwrap().value.is_none());
    assert_eq!(s.feed("(up 1)").unwrap().shown.as_deref(), Some("8"));
    assert_eq!(s.history(), "(\"a\", 1)\ny = 1\n\"a\"\n:load api.more\n(up 1)\n");
}
