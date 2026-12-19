//! Tests of the public interface with the toy host installed: what programs read and print back
//! through the views, their signatures, global variables seen from Rust, and the checks of
//! `install`.

#![forbid(unsafe_code)]

mod toy;

use tenon_lang::{Compiled, Library, Options, Program, Value, execute, execute_then, typed};

fn install() {
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
}

/// The program `source`, read and checked.
fn read_raw(source: &str) -> Result<Compiled, String> {
    install();
    let mut prog = Program::new();
    prog.read(source.to_string()).map_err(|e| e.to_string())?;
    prog.finish().map(|(c, _)| c).map_err(|e| e.to_string())
}

/// The program `source` after `(import toy)`, read and checked.
fn read(source: &str) -> Result<Compiled, String> {
    read_raw(&format!("(import toy)\n{source}"))
}

/// The value of the program `source` after `(import toy)`, as its `show` writes it.
fn value(source: &str) -> Result<Option<String>, String> {
    execute(&read(source)?, &Options::default()).map(|r| r.written).map_err(|e| e.to_string())
}

/// The program of `(def (probe probe_in:IN) probe_in |> s)` after `(import toy)`.
fn probe_on(input: &str, s: &str) -> Result<Compiled, String> {
    read(&format!("(def (probe probe_in:{input}) probe_in |>\n{s}\n)"))
}

/// The pipeline `s` on `input` written back; the text read again gives the same program.
fn written_on(input: &str, s: &str) -> Result<String, String> {
    let p = probe_on(input, s)?;
    let text = p.def_body("program.probe").expect("the def probe").text();
    let again = probe_on(input, &text).unwrap_or_else(|e| panic!("{s} written {text}: {e}"));
    assert_eq!(again.def_body("program.probe").unwrap().text(), text, "{s}");
    assert!(again == p || text != s, "{s}: written as read, it reads back to the same program");
    Ok(text)
}

fn written(s: &str) -> Result<String, String> {
    written_on("sym", s)
}

fn written_list(s: &str) -> Result<String, String> {
    written_on("[sym]", s)
}

/// Asserts that `a` and `b`, pipelines on a symbol, are written back the same.
fn same(a: &str, b: &str) {
    assert_eq!(written(a).unwrap_or_else(|e| panic!("{a}: {e}")), written(b).unwrap_or_else(|e| panic!("{b}: {e}")), "{a}");
}

/// The signature and the text of the def `name` of `p`.
fn def(p: &Compiled, name: &str) -> String {
    format!("{} {}", p.signature(name).unwrap(), p.def_body(&format!("program.{name}")).unwrap().text())
}

#[test]
fn number_pipelines_and_explicit_values() {
    assert_eq!(written("(if ((upper |> size) > 3) id id)").unwrap(), "(if ((upper |> size) > 3) id id)");
    same("(if (vowels (upper)) id id)", "(if (vowels upper) id id)");
    for s in ["(if (((clip cap) |> size) > 3) id id)", "(if (rewrite |> (any vowels)) id id)", "(if (on_main 0 size) id id)", "(on_chars id)"] {
        assert_eq!(written(s).unwrap(), s, "{s}");
    }
    for s in ["g = all_of |> (if (on_main 0 vowels g) id id)", "g = all_of |> (if ((on_main 0 vowels g) + (any vowels g)) id id)", "g = all_of |> (if (same (main g) main) id id)", "g = all_of |> (if (same main (main g)) id id)", "(filter (same main))"] {
        assert_eq!(written(s).unwrap(), s, "{s}");
    }
}

#[test]
fn forms_and_conditions() {
    same("(clip cap) |> rewrite |> (trim limit)", "((clip cap) |> rewrite |> (trim limit))");
    same("(if (on_main 0 vowels) rewrite (union id) all_of)", "(if (on_main 0 vowels) rewrite (union id) all_of)");
    same("(if (!(any vowels) || (on_main 0 vowels)) (rewrite |> (trim limit)) (union id) all_of)", "(if (!(any vowels) || ((on_main 0 vowels))) (rewrite |> (trim limit)) (union id) all_of)");
    same("use_upper = 0 |> keep = 0", "(use_upper = 0) |> (keep = 0)");
    same("(repeat keep (on_chars steps) |> (tag \"round\" id))", "((repeat keep (on_chars steps)) |> (tag \"round\" id))");
    same("# comment\n(best 2 rewrite (scope (list.map upper))) # more", "(best 2 rewrite (scope (list.map upper)))");
    let list = |a: &str, b: &str| assert_eq!(written(a).unwrap(), written(b).unwrap(), "{a}");
    list("(filter (vowels >= 4 && size < 3))", "(filter ((vowels >= 4) && (size < 3)))");
    list("f = all_of |> r = all_of |> (filter (size > (on_main 0 size f) * 3/4 || (same (main r))))", "f = all_of |> r = all_of |> (filter ((size > (((on_main 0 size f) * 3) / 4)) || (same (main r))))");
    for ok in [
        "(if !((any vowels) && (on_main 0 vowels)) id id)",
        "(repeat (keep - 1) (on_chars steps))",
        "(best (keep + 1) id)",
        "(if ((on_main unlimited size) < limit) id id)",
        "(repeat (2 * 4) id)",
        "(if (on_main 0 vowels) id id)",
        "(repeat (on_main 0 vowels) id)",
        "(if (((on_main 0 vowels) >= 4) + 1) id id)",
        "(best ((on_main 0 size) > 3) id)",
        "(if (unlimited > (on_main 0 size)) id id)",
        "(repeat (time_limit / 2 - ((on_main 0 vowels) < 1)) id)",
        "(if !((on_main 0 vowels) < 1 || (on_main 0 size)) id id)",
        "(repeat (2 * (keep + 1)) id)",
    ] {
        written(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
    for ok in ["(filter (any (vowels >= 2)))", "t = all_of |> (filter (all !vowels && size * 2 + 1 <= (on_main 0 size t) - vowels))", "r = all_of |> (filter !(same (main r)))", "(filter (vowels + size))"] {
        written(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
    assert_eq!(written("(if !((on_main 0 vowels) < 1 || (on_main 0 size)) id id)").unwrap(), "(if !((on_main 0 vowels) < 1 || (on_main 0 size)) id id)");
    assert_eq!(written("(repeat (2 * (keep + 1)) id)").unwrap(), "(repeat (2 * (keep + 1)) id)");
}

#[test]
fn numbers_and_hyphens() {
    same("id |> limit = size-vowels", "id |> limit = (size - vowels)");
    same("id |> (if (keep-1 > size-vowels) id id)", "id |> (if (keep - 1 > size - vowels) id id)");
    for ok in ["(if 1 empty rewrite all_of)", "(if (1 && (on_main 0 vowels)) id id)", "(filter !0)", "(if (any 1) empty rewrite all_of)"] {
        written(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
    assert_eq!(written("(if 1 empty distinct all_of)").unwrap(), "(if 1 empty distinct all_of)");
    assert_eq!(written("(if 1 empty rewrite all_of)").unwrap(), "(if 1 empty rewrite all_of)");
}

#[test]
fn assignments() {
    same("limit=4 |> rewrite", "limit = 4 |> rewrite");
    same("(limit=4)", "limit   =   4");
    same("limit = size * 2 + 1 |> (on_chars rewrite)", "limit = ((size * 2) + 1) |> (on_chars rewrite)");
    let e = probe_on("sym", "budget = unlimited").unwrap_err();
    assert!(e.contains("budget holds tally, so it cannot be bound to num: unlimited is num"), "{e}");
    assert_eq!(written("use_upper = unlimited").unwrap(), "use_upper = unlimited");
    assert_eq!(written("limit = unlimited + 1").unwrap(), "limit = unlimited + 1");
    same("limit = -keep * 2", "limit = ((-keep) * 2)");
    assert_eq!(written("limit = -keep * 2").unwrap(), "limit = -keep * 2");
    assert_eq!(written("limit = -(keep * 2)").unwrap(), "limit = -(keep * 2)");
    same("(if vowels limit = 3 id)", "(if vowels (limit = 3) id)");
    same("(union limit = 3 rewrite)", "(union (limit = 3) rewrite)");
    same("keep = limit - 1 |> rewrite", "keep = (limit - 1) |> rewrite");
    for ok in [
        "limit = 4 |> rewrite",
        "limit = size * 2 |> (on_chars rewrite)",
        "budget = (tally 8 budget) |> use_upper = 0 |> keep = 1 |> time_limit = (on_main 0 size t) * 10 |> rewrite",
        "(if vowels keep = 2 (time_limit = unlimited |> (clip cap)))",
        "(best 1 (budget = (tally limit budget) |> rewrite) (time_limit = time_limit / 2 |> rewrite))",
        "keep = 0 |> rewrite",
        "keep = 1 |> limit = limit - 1 |> use_upper = 3 |> time_limit = 8 |> rewrite",
        "(if (use_upper && keep && !limit) id id)",
        "limit = use_upper + keep |> rewrite",
    ] {
        let s = ok.replace("(on_main 0 size t)", "(on_main 0 size u)").replace("budget = (", "u = all_of |> budget = (");
        written(&s).unwrap_or_else(|e| panic!("{s}: {e}"));
    }
    assert_eq!(written("limit=size*2|>rewrite").unwrap(), "limit = size * 2 |> rewrite");
}

#[test]
fn calls_follow_signatures() {
    let list = |a: &str, b: &str| assert_eq!(written(a).unwrap(), written(b).unwrap(), "{a}");
    list("(repeat 3 (clip cap) |> rewrite)", "(repeat 3 (clip cap)) |> rewrite");
    list("(tag \"t\" (clip cap) |> rewrite)", "(tag \"t\" (clip cap)) |> rewrite");
    list("(union (clip cap) |> rewrite)", "(union (clip cap)) |> rewrite");
    list("(filter (any vowels > 1 && size))", "(filter (any (vowels > 1 && size)))");
    same("(if (size) id id)", "(if size id id)");
    same("(use_upper = 0 |> rewrite)", "use_upper = 0 |> rewrite");
    same("(rewrite |> upper)", "rewrite |> upper");
    same("(if (size + 1) id id)", "(if ((size) + 1) id id)");
    assert_eq!(written("(if use_upper id id)").unwrap(), "(if use_upper id id)");
    assert_eq!(written("(memo \"later\" budget (trim 1))").unwrap(), "(memo \"later\" budget (trim 1))");
    let e = probe_on("sym", "(save t)").unwrap_err();
    assert!(e.contains("unknown name save"), "{e}");
}

#[test]
fn a_slash_between_names_divides() {
    same("limit = limit/2 |> rewrite", "limit = limit / 2 |> rewrite");
    same("(if (size/2 > vowels/3) id id)", "(if (size / 2 > vowels / 3) id id)");
}

#[test]
fn list_assignments() {
    assert_eq!(written("(u = all_of) |> t = (u |> upper)").unwrap(), "u = all_of |> t = (u |> upper)");
    for s in ["t = ((clip cap) |> upper) |> (t |> rewrite)", "t = rewrite |> upper", "t = all_of |> (if vowels (t = rewrite) id) |> u = (v = t) |> (filter (same (main u)))", "u = all_of |> t = u |> rewrite"] {
        assert_eq!(written(s).unwrap(), s, "{s}");
    }
    for ok in ["t = (use_upper = 0 |> rewrite)", "t = (best 1 id rewrite)", "keep = keep + 1", "use_upper = (size > 3)", "t = upper"] {
        written(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
    let p = read("(def (f p:[sym]->[sym] g:[sym]) g |> p)").unwrap();
    assert_eq!(p.signature("f").as_deref(), Some("(f p:[sym]->[sym] g:[sym]) [sym]"), "a last list parameter the body starts with is kept as its last");
}

#[test]
#[ignore = "performance"]
fn nested_assignments_parse_once() {
    let (mut list, mut number) = ("rewrite".to_string(), "keep = 1".to_string());
    for i in 0..24 {
        list = format!("t{i} = ({list} |> upper)");
        number = format!("keep = (use_upper = 0 |> ({number}) |> size) + 1");
    }
    let start = std::time::Instant::now();
    for s in [&list, &number] {
        written(s).unwrap_or_else(|e| panic!("{s}: {e}"));
    }
    assert!(start.elapsed() < std::time::Duration::from_secs(4), "{:?}", start.elapsed());
}

#[test]
fn nested_assignments_are_read() {
    for (s, msg) in [("keep = (((clip cap) |> size) + 1)", ""), ("t = (((clip cap) |> upper) |> (trim limit))", ""), ("t = (((clip cap) |> size) |> (trim limit))", "trim takes s:sym; here it gets a num"), ("u = all_of |> t = (u)", "")] {
        match probe_on("sym", s) {
            Ok(_) => assert!(msg.is_empty(), "{s}"),
            Err(e) => assert!(!msg.is_empty() && e.contains(msg), "{s}: {e}"),
        }
    }
}

#[test]
fn operators_are_applications_of_builtins() {
    assert_eq!(written("(filter (size + 1 > 2 && !vowels || size == 3))").unwrap(), "(filter (size + 1 > 2 && !vowels || size == 3))", "printed infix as written");
    let gt = read("(def (gt a:num b:num) a > b)").unwrap();
    assert_eq!(gt.def_body("program.gt").unwrap().text(), "a > b", "> is the @inline def of num, written infix");
    assert!(probe_on("sym", "(+ 1 2)").is_err(), "an operator is written infix only");
}

#[test]
fn every_variable_binds_with_one_node() {
    let s = "keep = 2 |> n = (size * 2) |> t = rewrite |> f:sym->num = (size <= n) |> (filter f) |> (repeat n t)";
    assert_eq!(written(s).unwrap(), "keep = 2 |> n = size * 2 |> t = rewrite |> f:sym->num = size <= n |> (filter f) |> (repeat n t)");
}

#[test]
fn a_def_call_is_an_application() {
    let p = read("(def (f n:num) n + 1)\n(def (g p:[sym]->[sym] x) x |> p |> rewrite)\n(def (toy.steps l) l |> (if (f 2) (g (clip cap)) id))").unwrap();
    assert_eq!(p.def_body("toy.steps").unwrap().text(), "(if (f 2) (g (clip cap)) id)");
}

#[test]
fn inline_calls_print_as_written() {
    let p = read("(def @inline (k n p:[sym]->[sym]) (if (n > 1) p id))\n(def @inline (two r:[sym] p:[sym]->[sym]) p |> (union id r))\n(def (toy.steps g) g |> (r = all_of) |> (filter (size < (on_main 0 size r))) |> (k 2 rewrite) |> (k time_limit rewrite) |> (two r rewrite) |> (two r (r = all_of)))").unwrap();
    assert_eq!(p.def_body("toy.steps").unwrap().text(), "r = all_of |> (filter (size < (on_main 0 size r))) |> (k 2 rewrite) |> (k time_limit rewrite) |> (two r rewrite) |> (two r (r = all_of))", "printed as written");
}

#[test]
fn case_binders_print_as_written() {
    for s in ["(case (some v) (on_main v upper (one v)) none (sym \"a\"))", "(case (some v) (trim 1 v) none (sym \"b\"))"] {
        assert_eq!(probe_on("sym?", s).unwrap().def_body("program.probe").unwrap().text(), s, "{s}");
    }
    let p = read("(def (k n:num m:num) n + m)\n(def @inline (f x:num?) x |> (case (some v) (k v 1) none 0))\n(def (g x:[sym]?) x |> (case (some v) (main v) none none))").unwrap();
    assert_eq!(def(&p, "f"), "@inline (f x:num?) num (case (some v) (k v 1) none 0)");
    assert_eq!(def(&p, "g"), "(g x:[sym]?) sym? (case (some v) (main v) none none)");
}

#[test]
fn a_definition_read_alone_takes_what_its_steps_take() {
    let p = read("(def (f k:num t) t |> (if (size <= k) (clip cap) id))").unwrap();
    assert_eq!(p.signature("f").as_deref(), Some("(f k:num t:sym) sym"), "the condition reads an element, which the last parameter is");
}

#[test]
fn print_and_assert_print_as_written() {
    let p = read("(def (toy.steps g) g |> all_of |> (print \"a \\\"b\\\" c\" 1) |> (assert 1 \"x;y z\"))").unwrap();
    assert_eq!(p.def_body("toy.steps").unwrap().text(), "all_of |> (print \"a \\\"b\\\" c\" 1) |> (assert 1 \"x;y z\")");
    assert_eq!(written_list("n = (on_main 0 size) |> (print n rewrite)").unwrap(), "n = (on_main 0 size) |> (print n rewrite)");
}

#[test]
fn time_limit_ends_with_its_sequence() {
    let v = value("inner = (time_limit = 0 |> x = (time_limit = unlimited |> past) |> (past, x, past))\n(inner, past)");
    assert_eq!(v.unwrap().as_deref(), Some("((1, 0, 1), 0)"), "the innermost binding is in force, and ends with its sequence");
}

#[test]
fn a_host_reads_the_entries_of_a_map() {
    let p = read("(import std.dict)\nd = (of [(2, \"b\"), (1, \"a\")])\n(put 3 \"c\" d)").unwrap();
    let words = |v: &Value| {
        let d = tenon_std::Dict::of_value(v).expect("a map");
        (d.len(), d.iter().map(|(k, v)| (matches!(k, Value::Word(_)), matches!(v, Value::Str(_)))).collect::<Vec<_>>())
    };
    let d = p.global("program.d").unwrap();
    let (ran, held) = execute_then(&p, &Options::default(), || words(&d.value())).unwrap();
    assert_eq!((words(&ran.value.unwrap()), held), ((3, vec![(true, true); 3]), (2, vec![(true, true); 2])));
    assert!(tenon_std::Dict::of_value(&Value::Word(1)).is_none());
}

#[test]
fn switches_reach_the_runs_started_inside() {
    let v = value("inner = (use_upper = 0 |> (use_upper, keep))\n(inner, use_upper)");
    assert_eq!(v.unwrap().as_deref(), Some("((0, 2), 1)"), "an assignment binds for the steps after it, to the end of its sequence");
    let p = read("").unwrap();
    let g = p.global("toy.use_upper").unwrap();
    let after = |f: &dyn Fn() -> bool| execute_then(&p, &Options::default(), f).unwrap().1;
    assert!(after(&|| {
        let inner = g.with(Value::Word(0), || g.word() == Some(0) && after(&|| g.word() == Some(1)) && g.word() == Some(0));
        inner && g.word() == Some(1)
    }), "a program started inside a binding defines its variables as its source does; the binding is back after it");
    assert_eq!(g.word(), None, "outside a run a variable holds no value");
}

#[test]
fn locals_and_function_values_print_as_written() {
    let p = read("(def (toy.steps g) g |> n = (on_main 0 size) * 2 |> f:sym->num = (size <= n) |> (repeat n (filter f)))").unwrap();
    assert_eq!(p.def_body("toy.steps").unwrap().text(), "n = (on_main 0 size) * 2 |> f:sym->num = size <= n |> (repeat n (filter f))");
    read("(def (pick pred t) t |> (if ((pred t) > 5) rewrite id))\n(def (under k t) (size t) <= k)\n(def (each f:sym->sym g:[sym]) g |> f)\n(def (keep_if pred g:[sym]) g |> (filter pred))\n(def (toy.steps x) x |> f:sym->num = (size <= 5) |> g:sym->sym = (on_chars rewrite) |> (each g) |> (keep_if f) |> (filter (under 5)) |> (pick (on_main 0 size)))").unwrap();
}

#[test]
fn a_scoped_binding_is_bound_again_after_it() {
    let scoped = "toy.use_upper = 0\nu = (use_upper = 1 |> keep = 0 |> (use_upper, keep))\n(u, (use_upper, keep))";
    assert_eq!(value(scoped).unwrap().as_deref(), Some("((1, 0), (0, 2))"), "a variable bound in a sequence is bound again after it");
}

#[test]
fn a_run_ends_the_bindings_made_in_it() {
    let ran = value("inner = (limit = 1 |> limit)\n(inner, limit)");
    assert_eq!(ran.unwrap().as_deref(), Some("(1, 16)"), "a run ends the bindings made in it");
}

#[test]
fn a_call_before_its_definition_reads_its_arguments_as_written() {
    assert!(value("(def (f n g) g |> (repeat n (f n)))").is_ok());
}

#[test]
fn a_library_is_read_once() {
    assert_eq!(read("(import toy)").unwrap(), read_raw("(import toy)").unwrap(), "a second import reads nothing");
}

#[test]
fn a_field_is_read_where_its_type_has_it() {
    let first = "(type account <acc: (name: text, balance: num)>)\n(.balance (acc (\"ann\", 5)))";
    let a = read(first).unwrap();
    let b = read("(type account <acc: (balance: num, name: text)>)\n(.balance (acc (6, \"bob\")))").unwrap();
    let run = |c: &Compiled| execute(c, &Options::default()).map(|r| r.written).unwrap();
    assert_eq!((run(&a).as_deref(), run(&b).as_deref()), (Some("5"), Some("6")));
    assert_eq!(read(first).unwrap(), a, "the same text read again is the same program");
}

#[test]
fn tuples_print_back_as_written() {
    let spec = "(def (mk n t:sym) (n + 1, (t |> (clip cap) |> upper), n))\n(def (swap t:(num, num)) (a, b) = t |> (b, a))\n(def (f g) g |> u = (swap (2, 3)) |> (a, b) = u |> (if (a > b) ((c, d, e) = (mk a) |> d) id))\n(def (toy.steps g) g |> f)";
    let p = read(spec).unwrap();
    assert_eq!(
        [def(&p, "mk"), def(&p, "swap"), def(&p, "f")],
        [
            "(mk n:num t:sym) (num, sym, num) (n + 1, (t |> (clip cap) |> upper), n)",
            "(swap t:(num, num)) (num, num) (a, b) = t |> (b, a)",
            "(f g:sym) sym u = (swap (2, 3)) |> (a, b) = u |> (if (a > b) ((c, d, e) = (mk a) |> d) id)",
        ]
    );
}

#[test]
fn steps_that_pass_a_tuple_on_print_back_as_written() {
    let spec = "(def (mk n) (n + 1, n))\n(def (swap t:(num, num)) (a, b) = t |> (b, a))\n(def (f a) (mk a) |> (print \"made\" a) |> k = a * 2 |> swap |> (print k))\n(def (h) (y, z) = ((mk 1) |> (print 1)) |> x = y + z |> (u, w) = ((2, 3) |> (print x)) |> (print u w))\n(def (toy.steps g) g |> all_of |> h)";
    let p = read(spec).unwrap();
    assert_eq!(
        [def(&p, "f"), def(&p, "h")],
        [
            "(f a:num) (num, num) (mk a) |> (print \"made\" a) |> k = a * 2 |> swap |> (print k)",
            "(h) (y, z) = ((mk 1) |> (print 1)) |> x = y + z |> (u, w) = ((2, 3) |> (print x)) |> (print u w)",
        ]
    );
}

fn counted(_: &toy::Tally) -> i64 {
    0
}

#[test]
fn install_reports_carriers_and_rust_types_that_do_not_fit() {
    install();
    let mut l = Library::new("t");
    l.source("t1", format!("# f.\n(extern (f t:sym) num){OPENS}").leak(), "a test");
    l.typed("t1.f", typed!(counted));
    let e = tenon_lang::check(&[l]).unwrap_err().to_string();
    assert!(e.starts_with("(extern (t.t1.f t:sym) num): host::counted ("), "{e}");
    assert!(e.ends_with(") takes a tally as parameter 1"), "{e}");
}

fn sized(t: &toy::Sym) -> i64 {
    toy::size(t)
}

fn mapped<S: tenon_lang::Step<tenon_std::List<toy::Sym>, tenon_std::List<toy::Sym>>>(cx: &tenon_lang::Cx, p: &S, g: tenon_std::List<toy::Sym>) -> Result<tenon_std::List<toy::Sym>, tenon_lang::Error> {
    p.call(cx, g)
}

fn context_second(_: i64, _: &tenon_lang::Cx, t: &toy::Sym) -> i64 {
    toy::size(t)
}

/// The imports of the sources of these tests, after their items so that the lines of their
/// errors are those of `source`: declarations see what every import of their source opens.
const OPENS: &str = "\n(import std.num)\n(import std.io)\n(import toy.sym)\n(import toy)\n";

/// What `check` reports on a library whose source `t1` is `source` and whose code is `code`.
fn checked(source: &'static str, code: impl FnOnce(&mut Library)) -> String {
    install();
    let mut l = Library::new("t");
    l.source("t1", format!("{source}{OPENS}").leak(), "a test");
    code(&mut l);
    tenon_lang::check(&[l]).err().map_or_else(|| "fits".into(), |e| e.report())
}

#[test]
fn install_checks_the_rust_paths_the_sources_declare() {
    let f = "# f.
(extern (f t:sym) num)";
    let e = checked(f, |l| {
        l.typed("t1.f", typed!(sized));
    });
    assert!(e.ends_with("is registered, and its item declares no Rust path: write (rust MODULE) in its source or @rust PATH on it"), "{e}");
    let e = checked("(rust crate::other)
# f.
(extern (f t:sym) num)", |l| {
        l.typed("t1.f", typed!(sized));
    });
    assert!(e.ends_with("is registered, and its item declares the Rust path crate::other::f"), "{e}");
    let at = "(rust host)
# f.
(extern @rust crate::sized (f t:sym) num)";
    assert_eq!(checked(at, |l| { l.typed("t1.f", typed!(sized)); }), "fits", "@rust overrides (rust MODULE); crate:: is the crate registering it");
    assert_eq!(checked("(rust host)
# f.
(extern (sized t:sym) num)", |l| { l.typed("t1.sized", typed!(sized)); }), "fits");
    let twice = "(rust host)
(rust host)
# f.
(extern (f t:sym) num)";
    assert_eq!(checked(twice, |_| {}), "t/t1.tn:2:1: a source has one (rust MODULE)");
    let bad = checked("(rust host.f)
# f.
(extern (f t:sym) num)", |_| {});
    assert_eq!(bad, "t/t1.tn:1:7: a Rust path is written with ::, not .: host.f");
}

/// What `check` reports on the libraries declared by `libs`: each a name and its sources.
fn checked_libs(libs: &[(&'static str, &[(&'static str, &str)])]) -> String {
    install();
    let libs: Vec<Library> = libs
        .iter()
        .map(|(name, sources)| {
            let mut l = Library::declared(name);
            for (module, text) in *sources {
                l.source(module, format!("(import std.num)\n(import std.io)\n{text}\n").leak(), "a test");
            }
            l
        })
        .collect();
    tenon_lang::check(&libs).err().map_or_else(|| "fits".into(), |e| e.report())
}

/// A source with a trait, a foreign type and a sum type, each with an impl.
const OWN: &str = "# Weighed.
(trait @rust a::W (weighed a) @pure (weigh x:a) num)
# A thing.
(foreign @rust a::Thing thing obj)
# A light.
(type light <red | held: thing>)
(impl (weighed num) (extern @rust a::b @pure (weigh x:num) num))
(impl (weighed thing) (extern @rust a::b @pure (weigh x:thing) num))
(impl (eq light) (extern @rust a::b @pure (== x:light y:light) num))";

#[test]
fn check_finds_the_names_of_its_source() {
    let one = |items: &str| checked_libs(&[("t", &[("t1", &format!("{OWN}\n{items}"))])]);
    for items in [
        "",
        "# f.\n(extern @rust a::f (f t:thing l:light xs:[a]) thing where a: weighed)",
        "# f.\n(extern @rust a::f (f t:t1.thing l:t1.light xs:[a]) [t1.thing] where a: t1.weighed)",
        "(impl (t1.weighed t1.light) (extern @rust a::b @pure (weigh x:t1.light) num))",
        "# A box.\n(foreign @rust a::Box<$a> (box a) obj)\n(impl (eq (box a)) (extern @rust a::b @pure (== x:(box a) y:(box a)) num where a: weighed))",
        "# Cuts.\n(trait (cut a) (cut x:a t:thing) light)\n(impl (cut num) (extern @rust a::b (cut x:num t:thing) light))",
    ] {
        assert_eq!(one(items), "fits", "{items}");
    }
    for (items, e) in [
        ("# f.\n(extern @rust a::f (f xs:[a]) num where a: nosuch)", "t/t1.tn:13:44: f: unknown trait nosuch"),
        ("# f.\n(extern @rust a::f (f t:t1.nosuch) num)", "t/t1.tn:13:25: f: unknown type t1.nosuch; known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 text thing light, X?, [X], {X ^ Y}, X!, (A, B) and A->B, in t:t1.nosuch"),
        ("(impl (weighted light) (extern @rust a::b @pure (weigh x:light) num))", "t/t1.tn:12:8: unknown trait weighted; did you mean weighed?"),
        ("(impl (weighed nosuch) (extern @rust a::b @pure (weigh x:nosuch) num))", "t/t1.tn:12:16: the type of an impl is a type with distinct names as its parameters, as in (opt a); found nosuch"),
        ("(impl (weighed light) (extern @rust a::b @pure (weigh x:thing) num))", "t/t1.tn:12:23: (extern @rust a::b @pure (weigh x:thing) num): the method weigh of (weighed light) is declared (weigh x:light) num"),
        ("(impl (eq thing)\n  (extern @rust a::b @pure (== x:thing) num))", "t/t1.tn:13:3: (extern @rust a::b @pure (== x:thing) num): the method == of (eq thing) is declared (== x:thing y:thing) num"),
        ("(impl (eq thing))", "t/t1.tn:12:1: (impl (eq thing)) has no ==: write (def (== x y) ...)"),
        ("(impl (eq num) (extern @rust a::b @pure (== x:num y:num) num))", "t/t1.tn:12:11: (impl (eq num)) is written in module t.t1; an impl is written in the module of eq (std.num) or of num (std.num)"),
        ("# Plain.\n(trait (plain a) (m x:a) num)\n# f.\n(extern @rust a::f (f xs:[a]) num where a: plain)", "t/t1.tn:15:1: (extern (t.t1.f xs:[a]) num where a: t1.plain): trait t.t1.plain declares no Rust trait: write (trait @rust PATH (plain a) ...) in its source"),
    ] {
        assert_eq!(one(items), e, "{items}");
    }
}

#[test]
fn check_finds_the_names_of_the_other_sources_it_is_given() {
    let uses = "# f.\n(extern @rust a::f (f t:thing xs:[a]) light where a: weighed)\n# A u.\n(foreign @rust a::U u obj)\n(impl (weighed u) (extern @rust a::b @pure (weigh x:u) num))";
    let full = "# f.\n(extern @rust a::f (f t:t1.thing xs:[a]) t1.light where a: t1.weighed)\n# A u.\n(foreign @rust a::U u obj)\n(impl (t1.weighed u) (extern @rust a::b @pure (weigh x:u) num))";
    let wrong = "(import t.t1)\n# A u.\n(foreign @rust a::U u obj)\n(impl (weighed u) (extern @rust a::b @pure (weigh x:thing) num))";
    let misfit = "u/t2.tn:6:19: (extern @rust a::b @pure (weigh x:thing) num): the method weigh of (weighed u) is declared (weigh x:u) num";
    for (t2, e) in [
        (format!("(import t.t1)\n{uses}"), "fits"),
        (format!("(import @qualified t.t1)\n{full}"), "fits"),
        (uses.to_string(), "u/t2.tn:4:54: f: unknown trait weighed"),
        (format!("(import @qualified t.t1)\n{uses}"), "u/t2.tn:5:54: f: unknown trait weighed"),
        (full.to_string(), "u/t2.tn:4:25: f: no module t1; this program does not import t.t1: (import t.t1), in t:t1.thing"),
        (wrong.to_string(), misfit),
    ] {
        let one = e.replacen("u/", "t/", 1);
        assert_eq!(checked_libs(&[("t", &[("t1", OWN), ("t2", &t2)])]), one, "one library: {t2}");
        assert_eq!(checked_libs(&[("t", &[("t2", &t2), ("t1", OWN)])]), one, "one library, the other order: {t2}");
        assert_eq!(checked_libs(&[("t", &[("t1", OWN)]), ("u", &[("t2", &t2)])]), e, "two libraries: {t2}");
        assert_eq!(checked_libs(&[("u", &[("t2", &t2)]), ("t", &[("t1", OWN)])]), e, "two libraries, the other order: {t2}");
    }
    assert_eq!(checked_libs(&[("u", &[("t2", &format!("(import t.t1)\n{uses}"))])]), "u/t2.tn:3:9: import t.t1: no source is registered as t.t1; a registered source imports only registered sources");
    let left_out = "import std.sys: this host does not provide the module std.sys (files, standard input and arguments)";
    assert_eq!(checked_libs(&[("u", &[("t2", "(import std.sys)\n")])]), format!("u/t2.tn:3:9: {left_out}"));
}

/// A library installed is checked in place of the one installed, with the other libraries of the
/// call and those installed that use it.
#[test]
fn check_reads_an_installed_library_again() {
    install();
    tenon_lang::check(&[toy::library()]).unwrap();
    tenon_lang::check(&[toy::library(), tenon_std::library()]).unwrap();
    assert_eq!(checked_libs(&[("toy", &[("sym", "# A sym of another kind.\n(foreign @rust a::S (sym a) obj)\n(impl (eq (sym a)) (extern @rust a::b @pure (== x:(sym a) y:(sym a)) num))")])]), "fits");
    assert_eq!(
        checked_libs(&[("toy", &[("sym", "# A sym.\n(foreign @rust a::S sym obj)")]), ("t", &[("t1", "(import toy.sym)\n# f.\n(extern (tally_of s:sym) toy.tally)")])]),
        "t/t1.tn:5:26: tally_of: unknown type toy.tally; known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 text sym, X?, [X], (A, B) and A->B"
    );
    let program = || tenon_lang::run("(def (f x:sym) x)", &tenon_lang::Options::default()).map(|_| ());
    program().unwrap();
}

#[test]
fn check_reads_code_on_the_types_it_is_given() {
    struct Thing;
    impl tenon_lang::Foreign for Thing {
        const NAME: &'static str = "thing";
        fn same(&self, _: &Thing) -> bool {
            true
        }
        fn show(&self) -> String {
            "thing".into()
        }
    }
    fn weigh(_: &Thing) -> i64 {
        1
    }
    const SOURCE: &str = "(import std.num)\n(import std.io)\n(rust host)\n# A thing.\n(foreign @rust crate::Thing thing obj)\n# f.\n(extern @rust host::weigh (f t:thing) num)\n";
    let show = "(impl (show thing) (extern @pure @rust host::shown (show t:thing) text))";
    let of = |code: fn(&mut Library)| {
        install();
        let mut l = Library::new("t");
        l.source("t1", format!("{SOURCE}{show}").leak(), "a test").foreign::<Thing>(tenon_lang::rust_path!(Thing)).typed("t1.f", typed!(weigh));
        code(&mut l);
        tenon_lang::check(&[l]).err().map_or_else(|| "fits".into(), |e| e.report())
    };
    fn shown(_: &Thing) -> String {
        String::new()
    }
    assert_eq!(of(|l| { l.typed("t1.(show thing).show", typed!(shown)); }), "fits");
    let e = of(|l| { l.typed("t1.(show thing).show", typed!(weigh)); });
    assert!(e.starts_with("t/t1.tn:8:20: (extern @pure (t.t1.(show thing).show t:thing) text): host::weigh (") && e.ends_with(") gives a word"), "{e}");
}

#[test]
fn install_checks_the_rust_paths_of_foreign_types() {
    struct Thing;
    impl tenon_lang::Foreign for Thing {
        const NAME: &'static str = "thing";
        fn same(&self, _: &Thing) -> bool {
            true
        }
        fn show(&self) -> String {
            "thing".into()
        }
    }
    let e = checked("# A thing.
(foreign thing obj)", |l| {
        l.foreign::<Thing>(tenon_lang::rust_path!(Thing));
    });
    assert_eq!(e, "library t: the foreign type thing declares no Rust path: write (foreign @rust host::Thing ...)");
    let e = checked("# A thing.
(foreign @rust crate::Other thing obj)", |l| {
        l.foreign::<Thing>(tenon_lang::rust_path!(Thing));
    });
    assert_eq!(e, "library t: the foreign type thing is declared @rust crate::Other, and its Rust type is host::Thing");
    assert_eq!(checked("(rust crate)
# A thing.
(foreign @rust crate::Thing thing obj)", |l| { l.foreign::<Thing>(tenon_lang::rust_path!(Thing)); }), "fits");
}

#[test]
fn install_checks_the_function_parameters_and_context_of_typed_code() {
    let f = "(rust host)
# f.
(extern (mapped p:[sym]->[sym] g:[sym]) [sym])";
    assert_eq!(checked(f, |l| { l.typed("t1.mapped", typed!(mapped::<tenon_lang::RunStep<tenon_std::List<toy::Sym>, tenon_std::List<toy::Sym>>>)); }), "fits");
    let e = checked("(rust host)
# f.
(extern (mapped p:[sym]->num g:[sym]) [sym])", |l| {
        l.typed("t1.mapped", typed!(mapped::<tenon_lang::RunStep<tenon_std::List<toy::Sym>, tenon_std::List<toy::Sym>>>));
    });
    assert!(e.ends_with("takes a function from an array of a sym to an array of a sym as parameter 1"), "{e}");
    let e = checked("(rust host)
# f.
(extern (context_second n:num t:sym) num)", |l| {
        l.typed("t1.context_second", typed!(context_second));
    });
    assert!(e.starts_with("t/t1.tn:3:1: (extern (t.t1.context_second n:num t:sym) num): host::context_second (") && e.ends_with(") takes the context as parameter 2: a host function takes it first"), "{e}");
}

#[test]
fn a_program_declares_no_rust_paths() {
    assert_eq!(read_raw("(rust host)").unwrap_err(), "Rust paths are only declared by the sources the language and the host register");
    assert_eq!(read_raw("(crate \"regex\" \"1\")").unwrap_err(), "Rust packages are only declared by the sources the language and the host register");
}

#[test]
fn install_reads_the_crates_a_source_declares() {
    let ok = "(crate \"plain-lib\" @path \"../plain-lib\")
(crate \"regex\" \"1.10\")
(crate \"local\" @path \"lib\" \"0.2\")
(crate \"serde\" \"1\" @feature \"derive\" @feature \"rc\" @no_default_features)
(crate \"remote\" @git \"https://github.com/o/remote\" @tag \"v1\")
(crate \"pinned\" @git \"https://example.com/p.git\" @rev \"0a1b2c\" \"0.3\")";
    assert_eq!(checked(ok, |_| {}), "fits");
    let bad = |item: &'static str| checked(item, |_| {});
    assert_eq!(bad("(crate \"regex\" \"1\")\n(crate \"regex\" \"2\")"), "t/t1.tn:2:1: crate \"regex\" is written twice");
    assert_eq!(bad("(crate regex \"1\")"), "t/t1.tn:1:8: expected (crate \"NAME\" [\"VERSION\"] ATTRIBUTE ...): the package's name is a string");
    assert_eq!(bad("(crate \"regex\")"), "t/t1.tn:1:1: (crate \"regex\" ...) needs a version, @path or @git");
    assert_eq!(bad("(crate \"regex\" @gitt \"x\")"), "t/t1.tn:1:17: unknown attribute @gitt of crate; known: @path @git @branch @tag @rev @feature @no_default_features");
    assert_eq!(bad("(crate \"re gex\" \"1\")"), "t/t1.tn:1:8: (crate \"re gex\" ...): a package's name has letters, digits, - and _");
    assert_eq!(bad("(crate \"regex\" \"1\" \"2\")"), "t/t1.tn:1:20: expected (crate \"NAME\" [\"VERSION\"] ATTRIBUTE ...): (crate \"regex\" ...) has one version");
    assert_eq!(bad("(crate \"r\" @git \"u\" @git \"v\")"), "t/t1.tn:1:26: (crate \"r\" ...): @git is written twice");
    assert_eq!(bad("(crate \"r\" \"1\" @no_default_features @no_default_features)"), "t/t1.tn:1:38: (crate \"r\" ...): @no_default_features is written twice");
    assert_eq!(bad("(crate \"r\" \"1\" @feature \"derive\" @feature \"derive\")"), "t/t1.tn:1:43: (crate \"r\" ...): feature \"derive\" is written twice");
    assert_eq!(bad("(crate \"r\" \"1\" @feature x)"), "t/t1.tn:1:25: (crate \"r\" ...): @feature takes a string");
    assert_eq!(bad("(crate \"r\" @path \"d\" @git \"u\")"), "t/t1.tn:1:1: (crate \"r\" ...): @path and @git are two places for the package; write one");
    assert_eq!(bad("(crate \"r\" \"1\" @tag \"v1\")"), "t/t1.tn:1:1: (crate \"r\" ...): @branch, @tag and @rev choose a commit of @git, which is not written");
    assert_eq!(bad("(crate \"r\" @git \"u\" @tag \"v1\" @branch \"b\")"), "t/t1.tn:1:39: (crate \"r\" ...): a git repository takes one of @branch, @tag and @rev");
}

fn tail_first(p: tenon_lang::TailParam<Value>, x: Value) -> tenon_lang::Tail<Value> {
    p.on(x)
}

fn tail_both(p: tenon_lang::TailParam<Value>, _: tenon_lang::TailParam<Value>, x: Value) -> tenon_lang::Tail<Value> {
    p.on(x)
}

fn plain(x: Value) -> Value {
    x
}

#[test]
fn install_reports_tail_parameters_that_do_not_fit() {
    let tail = |l: &mut Library| {
        l.typed("t1.f", typed!(tail_first));
    };
    type Case = (&'static str, fn(&mut Library), &'static str);
    let cases: [Case; 31] = [
        ("(rust host)
# f.
(extern (tail_first @tail p:a->a x:a) a)", |l| {
            l.typed("t1.tail_first", typed!(tail_first));
        }, "fits"),
        ("(rust host)
# f.
(extern (f @tail n:num x:num) num)", tail, "t/t1.tn:3:18: f: @tail n: only a function parameter is @tail, and n is a value"),
        ("(rust host)
# f.
(extern (f @tail p:a->num x:a) a)", tail, "t/t1.tn:3:18: f: @tail p: a @tail parameter gives what the function gives, and p gives another type"),
        ("(rust host)
# f.
(extern (f @tails p:a->a x:a) a)", tail, "t/t1.tn:3:29: f: unknown attribute @tails of a parameter; known: @tail @closure @mut @rust @literal @signed @nonzero"),
        ("(rust host)
# f.
(extern (f @closure n:num x:num) num)", tail, "t/t1.tn:3:21: f: @closure n: only a function parameter is @closure, and n is a value"),
        ("(rust host)
# f.
(extern (f @tail @closure p:a->a x:a) a)", tail, "t/t1.tn:3:27: f: @closure p: a parameter is @tail or @closure, not both"),
        ("(rust host)
# f.
(extern (f @closure p:a->a... x:a) a)", tail, "t/t1.tn:3:21: f: @closure p: a parameter written ... is not @closure, since its closures have no one Rust type"),
        ("(rust host)
# f.
(extern (f @mut p:a->a x:a) a)", tail, "t/t1.tn:3:17: f: @mut p: only a value parameter is @mut, and p is a function"),
        ("(rust host)
# f.
(extern (f @mut n:num @mut m:text) (num, num))", tail, "t/t1.tn:3:36: f: @mut n, m: the function gives n and m after the call, (num, text), or its own result with them, (R, num, text)"),
        ("(rust host)
# f.
(extern (f @mut n:num... x:num) num)", tail, "t/t1.tn:3:17: f: @mut n: a parameter written ... is not @mut"),
        ("(rust host)
# f.
(extern (f @mut n:num x:num) text)", tail, "t/t1.tn:3:30: f: @mut n: the function gives n after the call, num, or its own result with it, (R, num)"),
        ("(rust host)
# f.
(extern (f @mut n:num x:num) (num, text))", tail, "t/t1.tn:3:30: f: @mut n: the function gives n after the call, num, or its own result with it, (R, num)"),
        ("(rust host)
(type lamp <on: num | off>)
(type (pair_of a) <both: a | neither>)
# f.
(extern (f @mut l:(pair_of lamp)) num)", tail, "t/t1.tn:5:35: f: @mut l: the function gives l after the call, (pair_of lamp), or its own result with it, (R, (pair_of lamp))"),
        ("(rust host)
# f.
(extern (f @rust u64 p:a->a x:a) a)", tail, "t/t1.tn:3:22: f: @rust p: only a value parameter is @rust, and p is a function"),
        ("(rust host)
# f.
(extern (f @closure @rust u64 p:a->a x:a) a)", tail, "t/t1.tn:3:31: f: @rust p: only a value parameter is @rust, and p is a function"),
        ("(rust host)
# f.
(extern (f @rust u64 n:num... x:num) num)", tail, "t/t1.tn:3:22: f: @rust n: a parameter written ... is not @rust"),
        ("(rust host)
# f.
(extern (f @tail p:a->a @rust u64 x:a) a)", tail, "t/t1.tn:3:35: f: @rust x: a function with a @tail parameter is a host function written for the language, so it has no @rust parameter"),
        ("(rust host)
# f.
(extern @pure (f @literal @rust u64 s) num)", tail, "t/t1.tn:3:37: f: @rust s: a @literal parameter is not @rust"),
        ("(rust host)
# f.
(extern (f @rust u64 @rust u32 x:num) num)", tail, "t/t1.tn:3:23: f: @rust is written once on a parameter"),
        ("(rust host)
# f.
(extern (f @rust &mut u64 x:num) num)", tail, "t/t1.tn:3:19: &mut is not written in a Rust type: write @mut before the parameter, and @rust the type it borrows"),
        ("(rust host)
# f.
(extern (f @tail p:a->a @mut x:a) a)", tail, "t/t1.tn:3:30: f: @mut x: a function with a @tail parameter gives what that parameter's call gives, so it has no @mut one"),
        ("(rust host)
# f.
(extern (f @tail p:a->a @mut n:a) a)", tail, "t/t1.tn:3:30: f: @mut n: a function with a @tail parameter gives what that parameter's call gives, so it has no @mut one"),
        ("(rust host)
# f.
(extern (f @rust [u64 x:num) num)", tail, "t/t1.tn:3:23: expected ] after the element type of a Rust slice, found x"),
        ("(rust host)
# f.
(extern (f @rust Vec<u64 x:num) num)", tail, "t/t1.tn:3:26: expected , or > in the type arguments of a Rust path, found x"),
        ("(rust host)
# f.
(extern (f @rust 1 x:num) num)", tail, "t/t1.tn:3:18: expected a Rust path, found 1"),
        ("(rust host)
# f.
(extern (f @rust std.String x:num) num)", tail, "t/t1.tn:3:18: a Rust path is written with ::, not .: std.String"),
        ("(rust host)
# f.
(extern (plain @rust u64 x:a) a)", |l| {
            l.typed("t1.plain", typed!(plain));
        }, "(extern (t.t1.plain @rust u64 x:a) a): @rust x: its code is a host function written for the language, which takes the language's values; @rust is for a library declared by its source alone"),
        ("(rust host)
# f.
(extern (plain @rust u64 x:a) a)", |l| {
            l.glue("t1.plain", typed!(plain));
        }, "fits"),
        ("(rust host)
# f.
(extern (plain @tail p:a->a x:a) a)", |l| {
            l.typed("t1.plain", typed!(plain));
        }, "(extern (t.t1.plain @tail p:a->a x:a) a): a parameter is @tail, so its code is a typed host function that gives a Tail"),
        ("(rust host)
# f.
(extern (tail_first p:a->a x:a) a)", |l| {
            l.typed("t1.tail_first", typed!(tail_first));
        }, "(extern (t.t1.tail_first p:a->a x:a) a): its code gives a Tail, so a function parameter is @tail"),
        ("(rust host)
# f.
(extern (tail_both @tail p:a->a q:a->a x:a) a)", |l| {
            l.typed("t1.tail_both", typed!(tail_both));
        }, "takes a @tail parameter on any value as parameter 2"),
    ];
    for (decl, code, msg) in cases {
        let e = checked(decl, code);
        assert!(e.ends_with(msg), "{decl}: {e}");
    }
}

#[test]
fn a_shared_node_is_another_memo_key_where_a_program_redefines_what_it_calls() {
    install();
    let dir = std::env::temp_dir().join(format!("tenon-ids-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lib = dir.join("ml.tn");
    std::fs::write(&lib, "(import toy)\n(def (step g:[sym]) g |> upper)\n(def (run g:[sym]) g |> (memo \"ml\" budget (best 1 step)))\n").unwrap();
    let run = |own: &str| {
        let mut p = Program::in_dir(&dir);
        p.read(format!("(import ml)\n(import toy)\n{own}\n(sym \"ab\") |> list.one |> run")).unwrap_or_else(|e| panic!("{e}"));
        let (c, _) = p.finish().unwrap_or_else(|e| panic!("{e}"));
        execute(&c, &Options::default()).unwrap_or_else(|e| panic!("{e}")).written.unwrap()
    };
    assert_eq!(run(""), "[AB]");
    assert_eq!(run("(def (ml.step g:[sym]) g |> (toy.trim 1))"), "[a]");
    assert_eq!(run(""), "[AB]");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn print_writes_to_the_output_of_the_run_and_of_the_runs_it_starts() {
    let (outer, inner) = (read("(print \"outer\" 1)\n2").unwrap(), read("(print \"inner\")\n3").unwrap());
    let lines = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let sink = |l: &std::rc::Rc<std::cell::RefCell<String>>| {
        let l = l.clone();
        Some(std::rc::Rc::new(move |t: &str| l.borrow_mut().push_str(t)) as std::rc::Rc<dyn Fn(&str)>)
    };
    let options = Options { output: sink(&lines), ..Options::default() };
    let nested = execute_then(&outer, &options, || execute(&inner, &Options::default()).map(|r| r.written)).unwrap().1;
    assert_eq!(nested.unwrap().as_deref(), Some("3"));
    assert_eq!(lines.borrow().as_str(), "outer 1\ninner\n", "a run started inside a run prints where that run prints");
    let own = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    execute_then(&outer, &options, || execute(&inner, &Options { output: sink(&own), ..Options::default() })).unwrap().1.unwrap();
    assert_eq!((lines.borrow().as_str(), own.borrow().as_str()), ("outer 1\ninner\nouter 1\n", "inner\n"), "a run with an output channel of its own prints there");
}

#[test]
fn a_session_writes_its_output_where_it_is_told() {
    let mut s = tenon_lang::Session::new(vec![tenon_std::library(), toy::library()]).unwrap();
    let lines = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let l = lines.clone();
    s.set_options(Options { output: Some(std::rc::Rc::new(move |t: &str| l.borrow_mut().push_str(t))), ..Options::default() });
    s.feed("(print 1)").unwrap();
    s.feed("(def (f x:num) (print \"f\" x) |> x)").unwrap();
    s.feed("(f 2)").unwrap();
    assert_eq!(lines.borrow().as_str(), "1\nf 2\n");
}

#[test]
fn a_session_runs_its_items_no_deeper_than_its_options_say() {
    let mut s = tenon_lang::Session::new(vec![tenon_std::library(), toy::library()]).unwrap();
    s.set_options(Options { max_depth: 50, ..Options::default() });
    s.feed("(def (down n:num) (if (n < 1) 0 (1 + (down (n - 1))) n))").unwrap();
    assert_eq!(s.feed("(down 40)").unwrap().shown.as_deref(), Some("40"));
    let e = s.feed("(down 60)").err().unwrap().to_string();
    assert_eq!(e, "recursion deeper than 50 calls in down, the run's limit");
}

#[test]
fn each_item_of_a_session_is_a_run_the_libraries_start() {
    let mut s = tenon_lang::Session::new(vec![tenon_std::library(), toy::library()]).unwrap();
    s.feed("(import toy)\n(def (go s:sym) (list.one s) |> (memo \"k\" budget (best 1 id)))").unwrap();
    let mut hits = |text: &'static str| s.feed(text).unwrap().shown.unwrap();
    assert_eq!(hits("a = (go (sym \"x\"))\nb = (go (sym \"x\"))\nmemo_hits"), "1");
    assert_eq!(hits("memo_hits"), "0", "toy clears its memo at on_start");
}

#[test]
fn a_pipeline_that_passes_a_tuple_on_is_written_as_written() {
    let p = read("(def (mk n) (n + 1, n))\n(def (swap t:(num, num)) (a, b) = t |> (b, a))\n(def (f a) (mk a) |> (print a) |> swap)").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(def(&p, "f"), "(f a:num) (num, num) (mk a) |> (print a) |> swap");
}

#[test]
fn install_reports_another_set_of_libraries() {
    install();
    let e = tenon_lang::install(vec![tenon_std::library()]).unwrap_err().to_string();
    assert_eq!(e, "the libraries std toy are installed; std cannot be installed too");
}

/// Typed host functions, each taking or giving a value of one shape.
mod shaped {
    use super::toy::{Sym, Tally};
    use tenon_lang::{Apply, Cond, Cx, Error, Step, TailParam, Value};
    use tenon_std::List;

    pub fn any(_: Value) {}
    pub fn word(_: i64) {}
    pub fn float(_: f64) {}
    pub fn text(_: &str) {}
    pub fn sym(_: &Sym) {}
    pub fn tally(_: i64) -> Option<Tally> {
        None
    }
    pub fn syms(_: List<Sym>) {}
    pub fn values(_: &List<Value>) {}
    pub fn words(_: List<i64>) {}
    pub fn option(_: Option<i64>) {}
    pub fn result(_: Result<i64, &str>) {}
    pub fn pair(_: (i64, &str)) {}
    pub fn each(_: &Cx, _: &[&dyn Apply<std::sync::Arc<str>>]) {}
    pub fn step<S: Step<Sym, i64>>(_: &S, _: i64) -> i64 {
        0
    }
    pub fn cond<C: Cond<Sym>>(_: &C, _: i64) -> i64 {
        0
    }
    pub fn steps<S: Step<Sym, i64>>(_: &[S], _: i64) -> i64 {
        0
    }
    pub fn tail(_: TailParam<i64>, x: i64) -> i64 {
        x
    }
    pub fn nothing(_: i64) {}
    pub fn gives(_: i64) -> Result<i64, Error> {
        Ok(0)
    }
    pub fn digits(_: &str) -> i64 {
        0
    }
}

#[test]
fn the_shapes_of_a_host_function_match_the_declared_types() {
    use shaped::*;
    use tenon_lang::{RunCond, RunStep};
    let mut wrong = Vec::new();
    macro_rules! fits {
        ($($sig:literal, $f:ident$(::<$t:ty>)?, $end:literal;)*) => {$({
            let e = checked(concat!("(rust host::shaped)\n# f.\n", $sig), |l| {
                l.typed(concat!("t1.", stringify!($f)), tenon_lang::Named { f: $f$(::<$t>)?, path: concat!("host::shaped::", stringify!($f)) });
            });
            if !e.ends_with($end) {
                wrong.push(format!("{}: {e}", $sig));
            }
        })*};
    }
    fits! {
        "(extern (any x:num))", any, "fits";
        "(extern (any x:[sym]))", any, "fits";
        "(extern (any x:(num, text)))", any, "fits";
        "(extern (word x:num))", word, "fits";
        "(extern (word x:u8))", word, " takes as parameter 1 i64 for u8: u8 is u8";
        "(extern (word x:f64))", word, " takes a word as parameter 1";
        "(extern (word x:text))", word, " takes a word as parameter 1";
        "(extern (float x:num))", float, " takes a float as parameter 1";
        "(extern (float x:f64))", float, "fits";
        "(extern (float x:f32))", float, " takes as parameter 1 f64 for f32: f32 is f32";
        "(extern (text x:text))", text, "fits";
        "(extern (text x:sym))", text, " takes a text as parameter 1";
        "(extern (sym x:sym))", sym, "fits";
        "(extern (sym x:tally))", sym, " takes a sym as parameter 1";
        "(extern (tally x:num) tally?)", tally, "fits";
        "(extern (tally x:num) sym?)", tally, " gives none or a tally";
        "(extern (syms x:[sym]))", syms, "fits";
        "(extern (syms x:[tally]))", syms, " takes an array of a sym as parameter 1";
        "(extern (values x:[tally]))", values, "fits";
        "(extern (values x:tally))", values, " takes an array of any value as parameter 1";
        "(extern (words x:[num]))", words, "fits";
        "(extern (words x:[u64]))", words, " takes as parameter 1 i64 for u64: u64 is u64";
        "(extern (option x:num?))", option, "fits";
        "(extern (option x:num))", option, " takes none or a word as parameter 1";
        "(extern (result x:(std.result.result num text)))", result, "fits";
        "(extern (result x:(std.result.result text num)))", result, " takes a Result of a word or a text as parameter 1";
        "(extern (result x:num))", result, " takes a Result of a word or a text as parameter 1";
        "(extern (pair x:(num, text)))", pair, "fits";
        "(extern (pair x:(num, num)))", pair, " takes (a word, a text) as parameter 1";
        "(extern (pair x:(num, text, num)))", pair, " takes (a word, a text) as parameter 1";
        "(extern (each x:a...) where a: show)", each, "fits";
        "(extern (each x:[text]))", each, " takes several of a value with its dictionary giving a text as parameter 1";
        "(extern (step f:sym->num x:num) num)", step::<RunStep<toy::Sym, i64>>, "fits";
        "(extern (step f:sym->u8 x:num) num)", step::<RunStep<toy::Sym, i64>>, " takes as parameter 1 i64 for u8: u8 is u8";
        "(extern (step f:text->num x:num) num)", step::<RunStep<toy::Sym, i64>>, " takes a function from a sym to a word as parameter 1";
        "(extern (step f:num x:num) num)", step::<RunStep<toy::Sym, i64>>, " takes a function from a sym to a word as parameter 1";
        "(extern (cond f:sym->num x:num) num)", cond::<RunCond<toy::Sym>>, "fits";
        "(extern (cond f:sym->u8 x:num) num)", cond::<RunCond<toy::Sym>>, "fits";
        "(extern (cond f:sym->text x:num) num)", cond::<RunCond<toy::Sym>>, " takes a condition on a sym as parameter 1";
        "(extern (steps f:sym->num... x:num) num)", steps::<RunStep<toy::Sym, i64>>, "fits";
        "(extern (steps f:sym->num x:num) num)", steps::<RunStep<toy::Sym, i64>>, " takes several of a function from a sym to a word as parameter 1";
        "(extern (step f:sym->num... x:num) num)", step::<RunStep<toy::Sym, i64>>, " takes a function from a sym to a word as parameter 1";
        "(extern (tail p:num->num x:num) num)", tail, " takes a @tail parameter on a word as parameter 1";
        "(extern (nothing x:num))", nothing, "fits";
        "(extern (nothing x:num) num)", nothing, " gives no value";
        "(extern (gives x:num) num)", gives, "fits";
        "(extern (gives x:num))", gives, " gives a word";
        "(extern @pure (digits @literal s) num)", digits, "fits";
        "(extern @pure (gives @literal s) num)", gives, " takes a word as parameter 1";
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_extern_takes_at_most_twenty_parameters() {
    let decl = |n: usize, wheres: &str| -> &'static str { format!("# f.\n(extern (f {}x:a) num{wheres})", "p:num ".repeat(n - 1)).leak() };
    assert!(checked(decl(20, ""), |_| {}).ends_with("extern t.t1.f has no code: register it"));
    install();
    let declared = |text: &'static str| {
        let mut l = Library::declared("t");
        l.source("t1", format!("{text}{OPENS}").leak(), "a test");
        tenon_lang::check(&[l]).err().map_or_else(|| "fits".into(), |e| e.report())
    };
    assert_eq!(declared(decl(20, "")), "fits");
    assert_eq!(declared(decl(21, "")), "t/t1.tn:2:10: f: an extern takes at most 20 parameters, its constraints counted; found 21");
    assert_eq!(declared(decl(20, " where a: eq")), "t/t1.tn:2:10: f: an extern takes at most 20 parameters, its constraints counted; found 21");
}

#[test]
fn types_of_the_host_nest_hundreds_deep() {
    let n = 500;
    let duos = |x: &str| format!("{}{x}{}", "(duo (".repeat(n), ", 1))".repeat(n));
    let lefts: String = (0..n).map(|k| format!(" |> a{} = (.left a{k})", k + 1)).collect();
    let source = format!(
        "(def (f x) {}x{})\n(def (g x:num{}) 1)\n(def (d x) {})\n(def (h x) a0 = (d x){lefts} |> a{n})\n(def (k x:{}num{}) (.right x))\n(g (f 1)) + (h 1) + (k (d 1))",
        "(done ".repeat(n),
        ")".repeat(n),
        "!".repeat(n),
        duos("x"),
        "{".repeat(n),
        " ^ num}".repeat(n)
    );
    let c = read(&source).unwrap();
    assert_eq!(execute(&c, &Options::default()).unwrap().written.as_deref(), Some("3"));
    tenon_lang::ir::compile(&c).unwrap();
}
