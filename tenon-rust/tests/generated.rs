//! What the Rust of a compiled program looks like (`docs/host.md` 10.3 to 10.6): each program with
//! parts its module holds. That it runs as the closure compilation does is `differential`'s.

#![forbid(unsafe_code)]

#[path = "../../tests/toy/mod.rs"]
mod toy;

/// The module of the program `source` after `(import toy)`.
fn module(source: &str) -> String {
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
    let c = tenon_rust::read(format!("(import toy)\n(import std.f64)\n{source}")).unwrap_or_else(|e| panic!("{source}: {e}"));
    tenon_rust::compile(&c).unwrap_or_else(|e| panic!("{source}: {e}"))
}

fn holds(source: &str, parts: &[&str]) {
    let m = module(source);
    let missing: Vec<&&str> = parts.iter().filter(|p| !m.contains(**p)).collect();
    assert!(missing.is_empty(), "{source}: no {missing:?} in\n{m}");
}

#[test]
fn types_are_written_as_rust_types() {
    holds(
        "(type @derive show light <red | green: num>)\n(print (green 2) (some 1.5) (sym \"a\") (list.one (1, \"a\")))\n(print 100000000000000000000.0 (i32 5) 200u8 1.5_f32)\nf:num->num = (id + 2)\n(print (f 1))\nred",
        &[
            "#[derive(Clone)]\npub enum S0 {\n    V0(rt::Carried<i64>),\n    V1,\n}",
            "impl rt::Out<S0> for S0",
            "impl<'a> rt::Part<'a, S0> for &'a S0",
            "rt::Tags::new([\"green\", \"red\"])",
            "Some(1.5f64)",
            "tenon_std::List<(i64, std::sync::Arc<str>, )>",
            "crate::toy::Sym",
            "1e20f64",
            "tenon_std::int::u8::literal(\"200\")",
            "tenon_std::io::of_literal(\"a\")",
            "rt::FnVal::new(",
        ],
    );
}

#[test]
fn the_same_of_an_enum_is_written_where_a_structural_comparison_reaches_it() {
    let types = "(type @derive eq (box a) <box: a | empty>)\n(type @derive eq tree <node: [tree] | leaf: num>)\n(type @derive eq light <green: num | red>)\n(def (of x) (box x))\n";
    let of = |code: &str| module(&format!("{types}{code}")).matches("impl rt::Same for S").count();
    let values = "(b, t, l) = ((of 1), (leaf 1), (some red))\n";
    assert_eq!(of(&format!("{values}(print 1)")), 0, "nothing is compared");
    assert_eq!(of(&format!("{values}(print (b == b))")), 1);
    assert_eq!(of(&format!("{values}(print (t == t))")), 1);
    assert_eq!(of(&format!("{values}(print (((list.one (of l)), 1) == ((list.one (of l)), 1)))")), 2, "the box and the light in it");
    assert_eq!(of(&format!("{values}(print (length (distinct (list.one l))) (1 == 1))")), 0, "a dictionary compares by the functions of eq");
}

#[test]
fn functions_take_their_parameters_as_ownership_marks_them() {
    holds(
        "(def (each f:num->num xs:[num]) xs |> (list.map f))\n(def (count n:num m:num) m |> (if (n < 1) id (count (n - 1) (id + 1))))\n(def (deep n:num) n |> (if (id < 1) 0 ((deep (n - 1)) + 1)))\n(print (each (id + 1) (list.one 1)) (count 3 0) (deep 2))",
        &[
            "<F0: rt::Func<i64, i64> + ?Sized>(cx: &Cx, l0: &F0, l1: tenon_std::List<i64>, ) -> Result<tenon_std::List<i64>, Error>",
            "&rt::StepFn(|cx: &Cx, x: i64| -> Result<i64, Error> { l0.call(cx, x) }, l0.id(), |_: &Cx| l0.name())",
            "'top: loop {",
            "continue 'top",
            "rt::tail_param::<i64>(1), rt::tail_param::<i64>(2)",
            "rt::tail_parts(",
            "if rt::run_low() {\nreturn rt::again(|| f",
        ],
    );
    let m = module("(def (up n:num) n + 1)\n(def (firsts xs:[num]) (index 0 xs))\n(print (up 1) (firsts (list.one 1)))");
    assert!(m.contains("fn f0(l0: i64, ) -> Result<i64, Error>"), "no context where none is needed: {m}");
    assert!(m.contains("fn f1(l0: &tenon_std::List<i64>, )"), "a parameter only read is borrowed: {m}");
}

#[test]
fn global_variables_are_cells_bound_in_scopes() {
    holds(
        "k = 1\nt = \"ab\"\nx = 0.5\n(def (inner n:num) k = n |> k)\n(print (inner 3) k t x)",
        &[
            "static G0: rt::WordCell",
            ": RefCell<Option<std::sync::Arc<str>>>",
            ": Cell<Option<f64>>",
            "fn with_g",
            "(\"program\", \"k\", rt::global(",
            "rt::global_value(",
            "let _scope = rt::scope::Scope::open();\n    rt::start(&GLOBALS);",
            "pub fn set_word<T: rt::Word + 'static>(&mut self, name: &str, v: T) -> bool",
            "\"program.k\" => match (&v as &dyn std::any::Any).downcast_ref::<i64>() { Some(v) => self.g",
            "pub fn set_float<T: rt::Float + 'static>(&mut self, name: &str, v: T) -> bool",
            "pub fn set_str(&mut self, name: &str, v: &str) -> bool",
        ],
    );
    let m = module("(def (up n:num) n + 1)\nk = 2\nfs = (1, up)\n(print k)");
    assert!(m.contains("<Option<(i64, rt::FnVal<i64, i64>, )>>") && m.contains("(\"program\", \"k\""), "{m}");
    assert!(!m.contains("(\"program\", \"fs\""), "a variable holding a function value is not given to hosts: {m}");
}

#[test]
fn host_functions_are_called_by_their_paths() {
    holds(
        "s = (sym \"ab\")\n(print (list.distinct (list.one 1)) (s |> upper) (1 + 2) ((1, s) == (1, s)))\n(print (list.one s |> (best 1)) (list.one s |> (best 1 id)) (list.one s |> (best 1 id rewrite)) (list.filter (id > 0) (list.one 1)))".replace("(list.one s |>", "((list.one s) |>").as_str(),
        &[
            "rt::wrap(rt::host(cx, tenon_std::list::distinct, (&D",
            ".ok(\"std.list.distinct\")?",
            "rt::wrap(crate::toy::upper(",
            "rt::wrap(tenon_std::int::i64::add(rt::Pass::pass(&1i64, &mut Default::default()), rt::Pass::pass(&2i64, &mut Default::default()))).ok(\"std.num.(plus num).+\")?",
            "impl tenon_std::num::Eq<i64> for D",
            "Ok((eq_",
            "rt::Same::same(",
            " as &dyn tenon_lang::Apply<std::sync::Arc<str>>",
            "std::slice::from_ref(&rt::StepFn(",
            "&[] as &[&dyn tenon_lang::Step<",
            " as &dyn tenon_lang::Step<tenon_std::List<crate::toy::Sym>, tenon_std::List<crate::toy::Sym>>",
        ],
    );
}

#[test]
fn only_a_call_of_an_at_function_has_a_position() {
    let m = module("(def (f n:num) (toy.stop \"stopped\") |> (toy.abort \"aborted\") |> (assert n \"zero\") |> n)\n(def (g n:num) (f n) + 1)\n(g 1)");
    for at in ["rt::at(rt::wrap(crate::toy::stop(", ").ok(\"toy.stop\"), \"<source>\", 3, 16)?", ").ok(\"std.io.assert\"), \"<source>\", 3, "] {
        assert!(m.contains(at), "no {at:?} in\n{m}");
    }
    assert_eq!(m.matches("rt::at(").count(), 2, "only toy.stop and assert are @at: {m}");
    assert!(!m.contains("rt::enter"), "calls are not counted: {m}");
    assert!(m.contains("rt::wrap(crate::toy::abort(") && m.contains("= f1(l0)?;"), "f takes no context: {m}");
}

#[test]
fn what_is_written_nests_to_any_depth() {
    let nest = |open: &str, x: &str, close: &str, n: usize| format!("{}{x}{}", open.repeat(n), close.repeat(n));
    module(&format!("(def (f x:num) {})\n(f 1)", nest("(if x ", "1", " 2 0)", 5000)));
    module(&format!("(def (f x:num?) {})\n(f none)", nest("(case (some v) v none ", "1", " x)", 5000)));
    module(&format!("x = 1\nx{}", " && x".repeat(5000)));
    for (open, close) in [("(", ", 1)"), ("(some ", ")"), ("(list.one ", ")")] {
        module(&format!("(def (f x) {})\n(f 1)", nest(open, "x", close, 4000)));
    }
}

#[test]
fn many_blocks_and_function_bodies_nest() {
    let nest = |open: &str, x: &str, close: &str, n: usize| format!("{}{x}{}", open.repeat(n), close.repeat(n));
    let ap = "(def (ap f:num->num x:num) (f x))";
    module(&format!("x = 1\n{}", nest("(x && ", "x", ")", 2000)));
    module(&format!("{ap}\n(def (g x:num) x |> {})\n(g 1)", nest("(ap ", "(id + 1)", " id)", 1500)));
    module(&format!("(def (f x:[num]? y:[num]) {})\n(f (some (list.one 5)) (list.one 1))", nest("(case (some v) (list.concat v ", "y", ") none y x)", 1500)));
    module(&format!("(def (inc x:num) x + 1)\n{} |> {}", nest("(list.one ", "1", ")", 2000), nest("(list.map ", "inc", ")", 2000)));
    // Each body binds a variable of the function; each binds one of its own, which a body inside it reads.
    module(&format!("{ap}\n(def (g x:num) y = x |> {})\n(g 1)", nest("(if (x > 1) (y = y + 1 |> ", "y", ") 0 0)", 700)));
    module(&format!("{ap}\n(def (g x:num) x |> {})\n(g 1)", nest("(ap (y = id |> z = (ap (id + y) 1) |> y = z + 1 |> y |> ", "id", ") id)", 400)));
}

#[test]
fn nested_branches_read_many_variables_of_the_function() {
    let n = 2500;
    let each = |f: &dyn Fn(usize) -> String, sep: &str| (0..n).map(f).collect::<Vec<_>>().join(sep);
    for (ty, value, read) in [("num", "0", "+"), ("text", "\"a\"", " ")] {
        let read = match read {
            "+" => each(&|k| format!("p{k}"), " + "),
            _ => format!("((print {}) |> 1)", each(&|k| format!("p{k}"), " ")),
        };
        let ifs = format!("{}{read}{}", each(&|k| format!("(if (k > {k}) "), ""), " 0 0)".repeat(n));
        let cases = format!("{}{read}{}", "(case (some _) ".repeat(n), " none 0 x)".repeat(n));
        for body in [ifs, cases] {
            module(&format!("(def (f k:num x:num? {}) {body})\n(f 1 (some 1) {})", each(&|k| format!("p{k}:{ty}"), " "), each(&|_| value.into(), " ")));
        }
    }
}

#[test]
fn lists_are_read_and_bound_many_times() {
    let each = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    let defs = "(def (ap f:num->num x:num) (f x))\n(def (put xs:[num] k:num) (list.concat xs (list.one k)))";
    let shared = |body: String| _ = module(&format!("{defs}\n(def (f x:num) xs = (list.one x) |> (ap (xs = (put xs id) |> 1) x){body} |> xs)\n(f 1)"));
    let global = |body: String| _ = module(&format!("{defs}\nxs = (list.one 1)\n(def (f x:num) x{body} |> xs)\n(f 1)"));
    shared(each(1500, &|k| format!(" |> xs = (put xs {k})")));
    shared(each(800, &|k| format!(" |> (ap (xs = (put xs id) |> {k}) x)")));
    shared(format!(" |> {}x{}", "(ap (xs = (put xs id) |> 1) ".repeat(800), ")".repeat(800)));
    shared(format!(" |> (print{})", " xs".repeat(3000)));
    global(each(1500, &|k| format!(" |> xs = (put xs {k})")));
    global(format!(" |> (print{}) |> x", " xs".repeat(3000)));
}

#[test]
fn many_functions_call_the_one_before() {
    let chain = |first: &str, last: &str| module(&format!("xs = (list.one 1)\n{first}\n{}\n(f2000n {last})", (1..=2000).map(|k| format!("(def (f{k}n x) (f{}n x))\n", k - 1)).collect::<String>()));
    assert!(chain("(def (f0n x:[num]) x)", "xs").contains("fn f2000("));
    chain("(def (f0n x:num) xs = (list.one x) |> x)", "1");
    let ifs = (0..1000).map(|k| format!("(def (g{k}n x:num) x + {k})\n")).collect::<String>();
    module(&format!("{ifs}(def (f x:num) {}x{})\n(f 1)", (0..1000).map(|k| format!("(if (x > {k}) (g{k}n ")).collect::<String>(), ") 0 x)".repeat(1000)));
}

#[test]
fn many_inline_functions_wrap_a_function_argument() {
    let n = 3000;
    let calls: String = (1..=n).map(|k| format!("(def @inline (f{k}n p:num->num x:num) x |> (f{}n (p |> inc)))\n", k - 1)).collect();
    module(&format!("(def (inc n:num) n + 1)\n(def @inline (f0n p:num->num x:num) x |> p)\n{calls}(f{n}n inc 1)"));
}

#[test]
fn the_text_of_a_tuple_grows_with_its_length() {
    let each = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(", ");
    let program = |n: usize| {
        let (names, words) = (each(n, &|k| format!("v{k}")), each(n, &|k| format!("x + {k}")));
        let texts = format!("(def (t x:text) ({}))\n(def (u x:text) ({names}) = (t x) |> ({names}))", each(n, &|_| "x".into()));
        module(&format!("(def (f x:num) ({words}))\n{texts}\n(print (f 1) ((f 1) < (f 2)) (u \"a\"))")).len()
    };
    let (one, two) = (program(1500), program(3000));
    assert!(two < one * 9 / 4, "{one} {two}");
}

#[test]
fn implementations_that_need_each_other_s_traits_are_written_once_for_each_type() {
    let traits = "(type (box a) <box: a>)\n(trait (t a) (m x:a) num)\n(trait (u a) (n x:a) num)\n(impl (t num) (def (m x) x))\n(impl (u num) (def (n x) x))\n(impl (t (box a)) (def (m b) (case (box x) (m x) || (n x) b)))\n(impl (u (box a)) (def (n b) (case (box x) (n x) || (m x) b)))\n";
    let core = "(type (box a) <box: a>)\n(impl (ord (box a)) (def (< p q) (case ((box x), (box y)) (x < y) * (x == y) (p, q))) (def (<= p q) (case ((box x), (box y)) (x <= y) * (x == y) (p, q))))\n(impl (eq (box a)) (def (== p q) (case ((box x), (box y)) (x < y) * (x == y) (p, q))))\n";
    let nest = |n: usize| format!("{}1{}", "(box ".repeat(n), ")".repeat(n));
    let called = |n: usize| module(&format!("{traits}(print (m {}))", nest(n))).lines().count();
    let given = |n: usize| module(&format!("{core}(print (length (distinct [{0}, {0}])))", nest(n))).lines().count();
    for lines in [&called as &dyn Fn(usize) -> usize, &given] {
        let [a, b, c] = [4, 8, 12].map(lines);
        assert_eq!(c - b, b - a, "{a}, {b} and {c} lines for types nested 4, 8 and 12 deep");
    }
}

#[test]
fn the_text_of_a_show_grows_with_the_fields() {
    let each = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(", ");
    let program = |n: usize| module(&format!("(type @derive show wide <wide: ({})>)\n(wide ({}))", each(n, &|k| format!("f{k}x: num")), each(n, &|k| k.to_string()))).len();
    let (one, two) = (program(1500), program(3000));
    assert!(two < one * 9 / 4, "{one} {two}");
}

#[test]
fn a_closure_with_32_levels_below_it_is_erased() {
    let erased = |n: usize| {
        let steps = format!("{}(list.flat_map (list.one id)){}", "(list.flat_map ((list.one id) |> ".repeat(n - 1), "))".repeat(n - 1));
        module(&format!("(def (g xs:[num]) xs |> {steps})\n(g (list.one 1))")).matches(") as &dyn Fn(&Cx) -> &'static str").count()
    };
    assert_eq!((erased(32), erased(33), erased(40)), (0, 1, 8));
}

#[test]
fn closures_wrapping_a_function_parameter_are_erased_every_32_defs() {
    let erased = |n: usize| {
        let mut src = String::from("(def (a0 f:num->num x:num) (f x))\n");
        for k in 1..=n {
            src += &format!("(def (a{k} f:num->num x:num) (a{} (id + (f 1)) x))\n", k - 1);
        }
        src += &format!("(a{n} (id + 1) 1)");
        module(&src).matches("as &dyn Fn() -> rt::FnVal<i64, i64>)").count()
    };
    assert_eq!((erased(2), erased(31), erased(32), erased(64)), (0, 0, 1, 2));
}

#[test]
fn a_closure_wrapping_a_function_parameter_on_a_cycle_is_passed_as_dyn_and_not_erased() {
    let m = module("(def (nest f:num->num n:num) (if (n == 0) (f 0) ((nest (f |> (id + n)) (n - 1)) + 1) 0))\n(nest (id * 2) 5)");
    assert!(m.contains("as &dyn rt::Func<i64, i64>") && !m.contains("as &dyn Fn() -> rt::FnVal<i64, i64>)"), "{m}");
}

#[test]
fn a_type_nested_deep_is_written_in_proportion() {
    let size = |n: usize| {
        let t = (0..n).fold("num".to_string(), |t, _| format!("(three {t})"));
        module(&format!("(type @derive eq (three a) <no | n3: ((three a), a, a)>)\nv:{t} = no\n(def (f x) (case no 1 (n3 (_, a, b)) (a == b) x))\n(print (f v) (v == v))")).len()
    };
    let [a, b, c] = [10, 20, 40].map(size);
    assert!((c - b) * 10 <= (b - a) * 23, "{a}, {b} and {c} bytes for a type nested 10, 20 and 40 deep");
}
