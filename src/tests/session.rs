use crate::interp::session::Session;

fn session() -> Session {
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap_or_else(|e| panic!("{e}"));
    s.feed("(def @junction (apply step x) (step x))\n(def (inc n:num) n + 1)").unwrap();
    s
}

/// What `text` fed to `s` shows; the error's message where it fails.
fn shown(s: &mut Session, text: &str) -> String {
    match s.feed(text.to_string()) {
        Ok(r) => r.shown.unwrap_or_default(),
        Err(e) => format!("error: {e}"),
    }
}

#[test]
fn each_item_continues_from_the_value_before() {
    let mut s = session();
    assert_eq!(shown(&mut s, "20"), "20");
    assert_eq!(shown(&mut s, "inc"), "21");
    assert_eq!(shown(&mut s, "inc |> inc"), "23");
    assert_eq!(shown(&mut s, "k = 5"), "", "an assignment gives no value");
    assert_eq!(shown(&mut s, "inc"), "24", "an assignment passes the value on");
    assert_eq!(shown(&mut s, "\"a\""), "\"a\"", "a text is quoted");
    assert_eq!(shown(&mut s, r#""a\n\t\\\"""#), r#""a\n\t\\\"""#, "with the escapes it is written with");
    assert_eq!(shown(&mut s, "((inc 1), \"b\")"), "(2, b)");
}

#[test]
fn a_value_that_holds_a_function_is_written_by_a_show_it_has_else_as_its_type() {
    let mut s = session();
    s.feed("(type sw <on: num->num | off>)\n(type @derive show (box a) <b: a | empty_box>)\n(type plain <yes | no>)").unwrap();
    assert_eq!(shown(&mut s, "(on inc)"), "sw");
    assert_eq!(shown(&mut s, "off"), "sw");
    assert_eq!(shown(&mut s, "((on inc), 1)"), "(sw, num)");
    assert_eq!(shown(&mut s, "(b (on inc))"), "(box sw)");
    assert_eq!(shown(&mut s, "yes"), "error: the session writes its value: plain has no show: write (impl (show plain) ...)");
    s.feed("(impl (show sw) (def (show s:sw) (case on \"on\" off \"off\" s)))").unwrap();
    assert_eq!(shown(&mut s, "(on inc)"), "on");
    assert_eq!(shown(&mut s, "((on inc), 1)"), "(on, 1)");
    assert_eq!(shown(&mut s, "(b (on inc))"), "(b on)");
    let mut s = session();
    s.feed("(type sw <on: num->num | off>)\n(impl (show sw) (def (show s:sw) \"on\"))").unwrap();
    assert_eq!(shown(&mut s, "((on inc), inc)"), "(sw, num->num)");
    assert_eq!(shown(&mut s, "\"a\""), "\"a\"");
    assert_eq!(shown(&mut s, "inc"), "error: inc takes n:num; here it gets a text: (inc n:num) num", "an item reads the value before it");
}

#[test]
fn a_value_that_a_session_holds_stays_as_it_was_when_it_is_changed() {
    let mut s = session();
    s.feed("(type @derive show r <r: (l: [num], n: num)>)\n(def (small n:num) (assert (n < 3) \"large\") |> n)\nv = (r ((list.one 1), 1))").unwrap();
    let add = "(.l = (list.concat .l .l), .n = (small (.n + 1)))";
    assert_eq!(shown(&mut s, &format!("v |> {add}")), "(r (.l = [1, 1], .n = 2))");
    assert_eq!(shown(&mut s, add), "error: large");
    assert_eq!(shown(&mut s, "(.n = 0)"), "(r (.l = [1, 1], .n = 0))", "the value before is the one before the error");
    assert_eq!(shown(&mut s, "v"), "(r (.l = [1], .n = 1))");
}

#[test]
fn a_type_of_an_input_undone_is_forgotten() {
    let mut s = session();
    let input = |tag: &str, end: &str| format!("(type @derive show w <{tag}: (num, num, num, num)>)\nv = ({tag} (1, 2, 3, 4)) |> id\n(v, v){end}");
    assert_eq!(shown(&mut s, &input("x", "\n(assert 0 \"no\")")), "error: no");
    assert_eq!(shown(&mut s, &input("y", "")), "((y (1, 2, 3, 4)), (y (1, 2, 3, 4)))");
    assert_eq!(shown(&mut s, "(case (y (a, b, c, d)) a v)"), "1");
}

#[test]
fn a_definition_replaces_the_earlier_one_in_place() {
    let mut s = session();
    s.feed("(def (twice n:num) n |> inc |> inc)").unwrap();
    assert_eq!(shown(&mut s, "(twice 1)"), "3");
    s.feed("(def (inc n:num) n + 10)").unwrap();
    assert_eq!(shown(&mut s, "(twice 1)"), "21", "twice calls the definition of inc in place");
    s.feed("k = 1").unwrap();
    s.feed("k = k + 1").unwrap();
    assert_eq!(shown(&mut s, "k"), "2", "a definition of a variable defined before assigns it where it is read");
    assert_eq!(s.show().lines().filter(|l| l.starts_with("k = ")).collect::<Vec<_>>(), ["k = 1", "k = k + 1"]);
}

#[test]
fn a_def_takes_no_name_of_a_variable_of_the_items_before() {
    let mut s = session();
    s.feed("(def (sq n:num) n * n)").unwrap();
    s.feed("f:num->num = sq").unwrap();
    s.feed("1 |> k = 2").unwrap();
    for (item, head) in [("(def (f n:num) 3)", "def (f n)"), ("(def @inline (f n:num) 3)", "def @inline (f n)"), ("(def (k) 3)", "def (k)")] {
        assert_eq!(shown(&mut s, item), format!("error: {head}: the name of a variable"));
    }
    assert_eq!(shown(&mut s, "(f 5) + k"), "27");
}

#[test]
fn a_function_value_made_before_calls_the_definition_in_place() {
    let mut s = session();
    s.feed("f:num->num = inc").unwrap();
    assert_eq!(shown(&mut s, "(f 1)"), "2");
    s.feed("(def (inc n:num) n + 10)").unwrap();
    assert_eq!(shown(&mut s, "(f 1)"), "11");
}

#[test]
fn an_item_that_fails_leaves_the_session_as_it_was() {
    let mut s = session();
    s.feed("k = 5\n7").unwrap();
    assert!(shown(&mut s, "k = \"five\"").starts_with("error: "));
    assert!(shown(&mut s, "(def (inc n:text) n)").starts_with("error: "));
    assert_eq!(shown(&mut s, "k = 6\n(assert 0 \"no\")"), "error: no", "a failure at the run");
    assert_eq!(shown(&mut s, "k"), "5", "the assignment before the failure is undone");
    assert_eq!(shown(&mut s, "inc"), "6", "the value before stays: k gave 5");
    assert!(s.show().lines().all(|l| l != "k = 6"));
    assert_eq!(shown(&mut s, "y = y + 1"), "error: y = y + 1 reads y, the name it defines");
    assert!(s.info("y").is_err(), "the variable the failed item defined is gone");
}

#[test]
fn an_item_that_fails_after_taking_a_value_out_of_a_variable_leaves_it_as_it_was() {
    let mut s = session();
    s.feed("(def (put xs:[num] k:num) (list.concat xs (list.one k)))\n(def (bad k:num) (assert (k < 3) \"too big\") |> k)\nxs = (list.one 1)").unwrap();
    for item in ["xs = (put xs (bad 3))", "1 |> xs = (put xs (bad 2)) |> xs = (put xs (bad 3))"] {
        assert_eq!(shown(&mut s, item), "error: too big", "at the top level");
        assert_eq!(shown(&mut s, "xs"), "[1]");
    }
    s.feed("(def (f x:num) x |> xs = (put xs 2) |> xs = (put xs (bad x)) |> xs)").unwrap();
    assert_eq!(shown(&mut s, "(f 2)"), "[1, 2, 2]");
    assert_eq!(shown(&mut s, "(f 3)"), "error: too big", "in a call");
    assert_eq!(shown(&mut s, "xs"), "[1]");
}

#[test]
fn a_function_defined_again_to_read_a_variable_reads_it_where_code_made_before_calls_it() {
    let mut s = session();
    s.feed("(def (put xs:[num] k:num) (list.concat xs (list.one k)))\n(def (k n:num) (else 0 (list.index 0 (list.one n))) + n)\nxs = (list.one 1)").unwrap();
    s.feed("(def (f x:num) x |> xs = (put xs 2) |> xs = (put xs (k 3)) |> xs)").unwrap();
    assert_eq!(shown(&mut s, "(f 1)"), "[1, 2, 6]");
    s.feed("(def (k n:num) (else 0 (list.index 1 xs)) + n)").unwrap();
    assert_eq!(shown(&mut s, "(f 1)"), "[1, 2, 5]");
    let p = &s.prog.passes;
    let other = std::thread::scope(|t| t.spawn(|| crate::interp::run::execute(p, &Default::default()).map(|r| r.written)).join().unwrap());
    assert_eq!(other, Ok(Some("[1, 2, 5]".to_string())), "the code made before, run on another thread");
}

#[test]
fn a_function_variable_holds_the_type_inferred_for_its_parts() {
    let mut s = session();
    s.feed("f:_->_ = inc").unwrap();
    assert_eq!(s.type_of("f").unwrap(), "num->num");
    assert!(s.info("f").unwrap().ends_with("f:num->num\n"));
    assert_eq!(shown(&mut s, "(f 1)"), "2");
    assert_eq!(shown(&mut s, "f:_->_ = show"), "error: f holds num->num; show is a->text");
    s.feed("f:_->_ = (id + 5)").unwrap();
    assert_eq!(shown(&mut s, "(f 1)"), "6");
    assert!(shown(&mut s, "(f \"a\")").starts_with("error: "));
}

#[test]
fn an_item_decides_the_types_of_the_variables_it_binds() {
    let mut s = session();
    let open = |n: &str, t: &str| format!("error: {n} holds {t}: a variable later items can read holds a value of one type, which the item that binds it decides: write {n}:TYPE");
    assert_eq!(shown(&mut s, "g:_->_ = id"), open("g", "a->a"));
    assert_eq!(shown(&mut s, "1 |> t = empty"), open("t", "[a]"));
    assert_eq!(shown(&mut s, "1 |> t = empty |> t |> (list.concat (list.one 1))"), "[1]");
    assert_eq!(shown(&mut s, "t"), "[]");
}

#[test]
fn an_item_reads_no_value_whose_type_the_one_before_leaves_open() {
    let mut s = session();
    s.feed("(def (first_of l:[num]) (opt.else 0 (list.index 0 l)))\n(def (second t:(num->num, num)) (f:num->num, n) = t |> (f n))").unwrap();
    let mut s = session();
    s.feed("(def (first_of l:[num]) (opt.else 0 (list.index 0 l)))\n(def (second t:(num->num, num)) (f:num->num, n) = t |> (f n))").unwrap();
    assert_eq!(shown(&mut s, "(id, 3)"), "(a->a, num)");
    assert_eq!(shown(&mut s, "second"), "error: second reads the value before it, whose type (a->a, num) the item that gives it does not decide: write its type there, as in x:TYPE = ...");
    assert_eq!(shown(&mut s, "empty |> first_of"), "0");
    assert_eq!(shown(&mut s, "t:[num] = empty |> t"), "[]");
    assert_eq!(shown(&mut s, "first_of"), "0");
    let open = "error: first_of reads the value before it, whose type [a] the item that gives it does not decide: write its type there, as in x:TYPE = ...";
    assert_eq!(shown(&mut s, "empty\nfirst_of"), open);
}

#[test]
fn a_value_of_a_type_nothing_tells_is_not_written() {
    let mut s = session();
    let untold = |p: &str, t: &str| format!("error: the session writes its value, and nothing tells its type{t}: write it, as in x:TYPE = {p}");
    assert_eq!(shown(&mut s, "empty"), untold("empty", " [a] in full"));
    assert_eq!(shown(&mut s, "(1, empty)"), untold("(1, empty)", " (num, [a]) in full"));
    s.feed("(def (g n:num) (g n) |> id)").unwrap();
    assert_eq!(shown(&mut s, "(g 1)"), untold("(g 1)", ""));
    assert_eq!(shown(&mut s, "e:[num] = empty\ne"), "[]");
}

#[test]
fn the_parameters_of_a_def_fed_are_read_as_in_a_file() {
    let mut s = session();
    let e = shown(&mut s, "(def (h p) 5 |> (p inc))");
    assert!(e.contains("nothing tells whether p takes a value or a function, and inc is read in another way for each: write p:TYPE"), "{e}");
    s.feed("(def (h p:num->num) 5 |> (p inc))\n(def (tk g:num->num) (g 1))\n(def (f x) (tk x))").unwrap();
    assert_eq!(shown(&mut s, "(h (id * 2))"), "12");
    assert_eq!(s.type_of("f").unwrap(), "(num->num)->num");
    assert_eq!(shown(&mut s, "g:_->_ = tk"), "");
    assert_eq!(s.type_of("g").unwrap(), "(num->num)->num");
}

#[test]
fn a_variable_bound_in_a_branch_or_an_argument_is_not_left() {
    let mut s = session();
    s.feed("(def (id2 x) x)").unwrap();
    assert_eq!(shown(&mut s, "(case (some f:_->_) (f 1) none 0 (some inc))"), "2");
    assert_eq!(shown(&mut s, "(case (some v) 1 none 0 none)"), "0");
    assert_eq!(shown(&mut s, "(case (some v) v none 0 (some 4))"), "4");
    assert_eq!(shown(&mut s, "1 |> (if 1 (u = 3) id2)"), "1");
    assert_eq!(shown(&mut s, "inc"), "2");
    assert!(shown(&mut s, "u").starts_with("error: "));
    assert_eq!(shown(&mut s, "2 |> (w = 4 |> inc)"), "3");
    assert_eq!(shown(&mut s, "w"), "4");
}

#[test]
fn a_def_written_with_parts_to_infer_reads_back_as_printed() {
    let mut s = session();
    s.feed("(def (add k:num n:num) n + k)\n(def (part f:num->_->_ x:_) h:num->num->num = f |> (h x 2))\n(def (ap f:_->_ x:_) (f x))").unwrap();
    let text = s.show();
    assert!(text.contains("(def (part f:num->_->_ x:_) h:num->num->num = f |> (h x 2))"), "{text}");
    let mut t = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap_or_else(|e| panic!("{e}"));
    t.feed(text.clone()).unwrap();
    assert_eq!(t.show(), text);
    assert_eq!(shown(&mut t, "(part add 1)"), "3");
}

#[test]
fn types_of_expressions_without_a_run() {
    let mut s = session();
    s.feed("(import table)\n(def (pair x y) (x, y))\nn = 3").unwrap();
    assert_eq!(s.type_of("n").unwrap(), "num");
    assert_eq!(s.type_of("inc").unwrap(), "num->num");
    assert_eq!(s.type_of("pair").unwrap(), "a->b->(a, b)");
    assert_eq!(s.type_of("(pair 1)").unwrap(), "a->(num, a)");
    assert_eq!(s.type_of("(pair 1 \"t\")").unwrap(), "(num, text)");
    assert_eq!(s.type_of("(new_table)").unwrap(), "(table a b)");
    assert!(s.type_of("(def (f) 1)").is_err());
    assert!(s.type_of("(print 1)").is_err(), "a step that gives no value");
    s.feed("(print \"no output\" |> x = 1)").ok();
}

#[test]
fn types_of_expressions_keep_the_constraints_of_their_variables() {
    let mut s = session();
    s.feed("(def (lt m n) m < n)\n(def (both x y) ((show x), (y == y)))").unwrap();
    assert!(s.info("lt").unwrap().contains("(lt m:a n:a) num where a: ord"), "{}", s.info("lt").unwrap());
    assert_eq!(s.type_of("show").unwrap(), "a->text where a: show");
    assert_eq!(s.type_of("list.distinct").unwrap(), "[a]->[a] where a: eq");
    assert_eq!(s.type_of("lt").unwrap(), "a->a->num where a: ord");
    assert_eq!(s.type_of("both").unwrap(), "a->b->(text, num) where a: show, b: eq");
    assert_eq!(s.type_of("(both 1)").unwrap(), "a->(text, num) where a: eq");
    assert_eq!(s.type_of("(show 1)").unwrap(), "text");
    assert_eq!(s.type_of("(list.distinct (list.one 1))").unwrap(), "[num]");
    assert_eq!(s.type_of("(lt 1 2)").unwrap(), "num");
    let e = s.type_of("(show (list.empty))").unwrap_err().to_string();
    assert!(e.contains("for a type nothing tells"), "a type the value's does not hold: {e}");
    assert!(s.type_of("(lt 1 \"a\")").is_err(), "a type mismatch");
    assert!(shown(&mut s, "show").contains("show needs show for a type nothing tells"), "a statement runs, so its impls are chosen");
    assert!(shown(&mut s, "lt").contains("needs ord for a type nothing tells"));
}

#[test]
fn warnings_that_make_no_sense_in_a_session_are_off() {
    let mut s = session();
    assert!(s.feed("1").unwrap().warnings.is_empty());
    assert!(s.feed("2").unwrap().warnings.is_empty(), "the value before is dropped");
    assert!(s.feed("(def (unused n:num) n)\nnever = 1").unwrap().warnings.is_empty(), "defined and never used");
    let w = s.feed("(def (g x:num) (y = 1 |> x))").unwrap().warnings;
    assert_eq!(w, ["g: variable y is bound and never read"]);
}

#[test]
fn a_session_warns_of_top_level_locals_but_not_unread_ones() {
    let mut s = session();
    assert!(s.feed("(t = 3) |> (print 1)").unwrap().warnings.is_empty(), "a later item may read it");
    assert!(s.feed("(t = 4) |> (print t)").unwrap().warnings.is_empty(), "bound by an earlier item");
    assert_eq!(s.feed("(u = 1) |> (u = 2) |> (print u)").unwrap().warnings, ["variable u is bound again before its value is read"]);
    s.feed("keep = 1").unwrap();
    assert_eq!(s.feed("(kep = 2) |> (print kep)").unwrap().warnings, ["variable kep is a new local variable; did you mean keep?"]);
    assert!(s.feed("(kep = 3) |> (print kep)").unwrap().warnings.is_empty(), "named by an earlier item");
}

#[test]
fn names_and_listings() {
    let mut s = session();
    s.feed("(import table)").unwrap();
    s.feed("# The answer.\nanswer = 42\n(def (tw n:num) n |> inc |> inc)").unwrap();
    assert_eq!(s.complete("in"), ["inc", "index", "inf"]);
    assert_eq!(s.complete("answ"), ["answer"]);
    s.feed("(type person <per: (name: text, age: num)>)").unwrap();
    s.feed("(type dog <dog: (name: text)>)").unwrap();
    assert_eq!(s.complete("."), [".age", ".dog.name", ".name", ".person.name"]);
    assert_eq!(s.info("answer").unwrap(), "answer is a variable of module program\n# The answer.\nanswer:num = 42\n");
    assert!(s.info("tw").unwrap().ends_with("# (tw n:num) num\n(def (tw n:num) n |> inc |> inc)\n"));
    assert!(s.info("put").unwrap().starts_with("put is a built-in function of module table\n# The table t"));
    assert!(s.info("nosuch").is_err());
    let own = s.browse(None).unwrap();
    assert!(own.contains("(program.tw n:num) num\n") && own.ends_with("# variables:\nprogram.answer:num\n"), "{own}");
    assert!(s.browse(Some("table")).unwrap().contains("(extern @pure (table.entries t:(table a b)) num)"));
    assert!(s.browse(Some("nosuch")).is_err());
}

#[test]
fn a_name_is_all_it_means() {
    let mut s = session();
    let message = |s: &Session, n: &str| s.info(n).unwrap_err().to_string();
    assert_eq!(message(&s, "table"), "unknown name table; table is a module this program does not import: (import table)");
    s.feed("(import @qualified table)").unwrap();
    let module = "table is a module
# The module table, which the unit tests register: a foreign type with parameters and its
# functions.
# read from the registered source table: a table for tests
";
    let foreign = "is a type of module table
# A table from keys of type k to values of type v.
(foreign (table k v) obj)
";
    assert_eq!(s.info("table").unwrap(), format!("{module}(import @qualified table)\n"), "a type of a module not opened has its full name alone");
    assert_eq!(s.info("table.table").unwrap(), format!("table.table {foreign}"));
    s.feed("(import table)").unwrap();
    assert_eq!(s.info("table").unwrap(), format!("table {foreign}{module}(import table)\n"));
    assert_eq!(s.info("program").unwrap(), "program is a module\n# the program's own module\n");

    // A name of each kind at once, read line by line.
    s.feed("# A wide one.").unwrap();
    s.feed("(type wide <flat>)").unwrap();
    s.feed("(wide = 3)").unwrap();
    assert_eq!(s.info("wide").unwrap(), "wide is a variable of the statements so far\nwide:num = 3\nwide is a type of module program\n# A wide one.\n(type wide <flat>)\n");
    s.feed("(trait (tall a) (tall x:a) num)").unwrap();
    assert!(s.info("tall").unwrap().ends_with("tall is a trait of module program\n(trait (tall a) (tall x:a) num)\n"), "no comment above it");
    s.feed("num = 5").unwrap();
    let num = s.info("num").unwrap();
    let kinds: Vec<&str> = num.lines().filter(|l| l.starts_with("num is ")).collect();
    assert_eq!(kinds, ["num is a variable of module program", "num is a built-in function of module std.num", "num is a type of module std.num", "num is the module std.num"]);
    s.feed("(type num <mine>)").unwrap();
    assert_eq!(s.info("num").unwrap().lines().filter(|l| l.starts_with("num is a type ")).count(), 2, "two types that a program tells apart by their full names");
    assert_eq!(s.info("program.num").unwrap().lines().filter(|l| l.starts_with("program.num is ")).count(), 2);
    assert!(message(&s, "num.nosuch").starts_with("num has no nosuch"));
    assert_eq!(message(&s, "no.such"), "no module no");
}

#[test]
fn the_comment_of_a_name_is_the_one_above_its_definition() {
    let mut s = session();
    s.feed("(infix left 5 ~~)\n(prefix 7 ~~)\n# The gap.\n(def (~~ a:num b:num) a - b)\n# One more.\n(def @prefix (~~ a:num) a + 1)").unwrap();
    let mut comment = |fed: &'static str, name: &str| {
        s.feed(fed).unwrap_or_else(|e| panic!("{fed}: {e}"));
        let info = s.info(name).unwrap();
        info.lines().skip(1).take_while(|l| l.starts_with('#') && !l.contains('(')).map(String::from).collect::<Vec<_>>().join("\n")
    };
    assert_eq!(comment("1", "~~"), "# The gap.");
    assert_eq!(comment("1", "@prefix ~~"), "# One more.");
    assert_eq!(comment("# Two\n# lines.\n(def\n  (f x:num) x)", "f"), "# Two\n# lines.");
    assert_eq!(comment("# Five.\nk = 5", "k"), "# Five.");
    assert_eq!(comment("k == 3", "k"), "# Five.", "a statement defines nothing");
    assert_eq!(comment("k = 6", "k"), "# Five.", "an assignment is no definition");
    assert_eq!(comment("# Again.\n(def (f x:num) x + 1)", "f"), "# Again.");
    assert_eq!(comment("(def (f x:num) x + 2)", "f"), "", "the definition now has none");
    assert_eq!(comment("1", ">"), "# 1 when x comes after y.", "in the source of num");
    assert_eq!(comment("# Mine.\n(def @inline (opt.else d x) (case (some v) v none d x))", "else"), "# Mine.", "the program defines it last");
    assert_eq!(comment("t = \"\"\"\n# a\n# b\"\"\"\n(def (g x:num) x)", "g"), "", "a line of a text is no comment");
    assert_eq!(comment("t = \"\"\"\n:q\n(def (g x:num) x)\"\"\"\n# G.\n(def (g x:num) x)", "g"), "# G.");
}

/// What `s` gives for each of `items`, its program, its own module's listing and the names it
/// sees.
fn transcript(s: &mut Session, items: &[&'static str]) -> Vec<String> {
    let mut out: Vec<String> = items
        .iter()
        .map(|i| match s.feed(*i) {
            Ok(r) => format!("{i} => {:?} {:?}", r.shown, r.warnings),
            Err(e) => format!("{i} => error: {e}"),
        })
        .collect();
    out.push(s.show());
    out.push(s.browse(None).unwrap());
    out.push(s.complete("").join(" "));
    out
}

pub(super) const FAILING: &[&str] = &[
    "(type shape <dot | box: (num, num)>",
    "(type (shape a a) <dot | box: a>)",
    "(type num <dot>)\n(def (f x:num) x + 1)",
    "(type @derive eq @derive eq shape <dot | box: (num, num)>)",
    "(type @derive nosuch shape <dot | box: (num, num)>)",
    "(type @derive sized shape <dot | box: (num, num)>)",
    "(type @default nosuch (shape a) <dot | box: a>)",
    "(type @default inc (shape a) <dot | box: a>)",
    "(type @derive eq shape <dot | box: (num, num)>)\n(def (bad) (box 1))",
    "(type @derive eq shape <dot | box: (num, num)>)\ny = (box (1, 2))\n(assert 0 \"no\")",
    "(trait (sized a) (size_of x:a) num (size_of x:a) num)",
    "(trait (sized a) (size_of x:b) num)",
    "(trait (sized a) (size_of x:a) num)\n(impl (sized num) (def (size_of x) \"t\"))",
    "(trait (sized a) (size_of x:a) num)\n(impl (sized num))",
    "(trait (sized a) (size_of x:a) num)\n(impl (sized num) (def (size_of x) x) (def (other x) x))",
    "(trait (sized a) (size_of x:a) num)\n(impl (sized num) (def (size_of x) x))\n(impl (sized num) (def (size_of x) \"a\"))",
    "(trait (sized a) (size_of x:a) num)\n(impl (sized num) (def (size_of x) x))\n(size_of \"a\")",
    "(type @derive eq shape <dot | box: (num, num)>)\n(trait (sized a) (size_of x:a) num)\n(impl (sized shape) (def (size_of s) 1))\n(assert 0 \"no\")",
    "(impl (nosuch num) (def (size_of x) x))",
    "(impl (sized num) (def (size_of x) (show x)))",
    "(impl (eq inc) (def (== x y) 1))",
    "y = y + 1",
    "y = (assert 0 \"no\")",
];

const GOOD: &[&str] = &[
    "(type @derive eq @derive show shape <dot | box: (num, num)>)",
    "(trait (sized a) (size_of x:a) num)",
    "(impl (sized num) (def (size_of x) x + 100))",
    "(impl (sized shape) (def (size_of s) s |> (case dot 0 (box (w, h)) w * h)))",
    "(box (2, 3))",
    "(size_of (box (2, 3)))",
    "(size_of 1)",
    "(box (1, 2)) == dot",
    "dot",
    "(type @derive show other <a | b: shape>)",
    "(b dot)",
    "y = 3",
    "y + (size_of 2)",
    "(size_of \"t\")",
    "(type shape <dot>)",
];

#[test]
fn a_failed_type_trait_or_impl_item_leaves_no_trace() {
    let fresh = transcript(&mut session(), GOOD);
    let alone: Vec<String> = FAILING.iter().map(|f| shown(&mut session(), f)).collect();
    for (f, first) in FAILING.iter().zip(&alone) {
        assert!(first.starts_with("error: "), "{f} fails: {first}");
        let mut s = session();
        let before = transcript(&mut s, &[]);
        assert_eq!(shown(&mut s, f), *first);
        assert_eq!(shown(&mut s, f), *first, "{f} again");
        assert_eq!(transcript(&mut s, &[]), before, "after {f}");
        assert_eq!(transcript(&mut s, GOOD), fresh, "after {f}");
    }
    let mut s = session();
    transcript(&mut s, GOOD);
    for f in FAILING {
        s.feed(*f).ok();
    }
    let mut again = transcript(&mut s, &GOOD[4..]);
    let mut fresh_again = transcript(&mut { let mut t = session(); transcript(&mut t, GOOD); t }, &GOOD[4..]);
    again.truncate(GOOD.len() - 4);
    fresh_again.truncate(GOOD.len() - 4);
    assert_eq!(again, fresh_again, "failed items after good ones");
}

#[test]
fn a_program_shown_writes_its_operator_and_literal_declarations_first() {
    let mut s = session();
    s.feed("(literal integer w num.u8_literal)").unwrap();
    s.feed("(infix left 5 ~~)\n(prefix 7 ~~)\n(trait (gap a) (~~ x:a y:a) a)\n(impl (gap num) (def (~~ x y) x - y))\n(def @prefix (~~ x:num) x + 1)").unwrap();
    assert_eq!(shown(&mut s, "(5 ~~ 3, ~~1, 7w)"), "(2, 2, 7)");
    let text = s.show();
    assert!(text.starts_with("(literal integer w num.u8_literal)\n(infix left 5 ~~)\n(prefix 7 ~~)\n(trait (gap a) "), "{text}");
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(text.clone()).unwrap();
    assert_eq!(again.show(), text, "the program shown reads back to itself");
}

#[test]
fn a_statement_shows_as_one_line() {
    let mut s = session();
    s.feed("(def (dbl n:num) n * 2)\n4 |> dbl\n2\n|> inc |> (id + 1) |> k = 3 |> dbl\nj = 1").unwrap();
    s.feed("(a = 3)").unwrap();
    s.feed("(b = 4) |> b + a").unwrap();
    let shown = s.show();
    let statements: Vec<&str> = shown.lines().filter(|l| !l.starts_with("(def") && !l.starts_with('#')).collect();
    assert_eq!(statements, ["4 |> dbl", "2 |> inc |> id + 1 |> k = 3 |> dbl", "j = 1", "(a = 3)", "(b = 4) |> b + a"], "a local binding first in a statement keeps its parentheses");
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(shown.clone()).unwrap();
    assert_eq!(again.show(), shown, "the program shown reads back to itself");
    assert!(again.info("a").unwrap().contains("variable of the statements so far"), "a stays a local variable");
}

#[test]
fn a_program_shown_writes_fields_by_name() {
    let mut s = session();
    let items = [
        "(type @derive show account <acc: (name: text, balance: num) | gone: (why: text) | none2>)",
        "(def (make n:num) (acc (.balance = n + 1, .name = (n |> inc |> show))))",
        "(def (bal a:account) a |> (case (acc (b:num = .balance)) b (gone (_ = .why)) 0 _ 1))",
    ];
    s.feed(items.join("\n")).unwrap();
    s.feed("(def (why w:text) (gone (.why = w)))\n(acc (.balance = 1, .name = \"a\"))\n5 |> ((k = 2), 1)").unwrap();
    let shown = s.show();
    for l in [items[0], items[1], items[2], "(def (why w:text) (gone (.why = w)))", "(acc (.balance = 1, .name = \"a\"))", "5 |> ((k = 2), 1)"] {
        assert!(shown.lines().any(|x| x == l), "{l} in\n{shown}");
    }
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(shown.clone()).unwrap();
    assert_eq!(again.show(), shown, "the program shown reads back to itself");
}

#[test]
fn a_program_shown_reads_the_same_fields_where_another_type_has_them_too() {
    let mut s = session();
    let first = [
        "(type @derive show person <per: (name: text, age: num)>)",
        "(type @derive show dog <dog: (name: text, years: num)>)",
        "(def (about a) ((.name a), (.age a)))",
        "p = (per (\"ann\", 1))",
        "(print (.name p))",
    ];
    s.feed(first.join("\n")).unwrap();
    s.feed("(type @derive show cat <cat: (name: text, age: num)>)").unwrap();
    let shown = s.show();
    for l in ["(def (about a:person) ((.person.name a), (.person.age a)))", "(print (.person.name p))"] {
        assert!(shown.lines().any(|x| x == l), "{l} in\n{shown}");
    }
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(shown.clone()).unwrap();
    assert_eq!(again.show(), shown, "the program shown reads back to itself");
    for s in [&mut s, &mut again] {
        assert_eq!(s.feed("(about p)").unwrap().shown.as_deref(), Some("(ann, 1)"));
        let e = s.feed("(def (late a) ((.name a), (.age a)))").err().expect("an error");
        assert_eq!(e.to_string(), "def (late a): .name is a field of person, dog and cat, and nothing tells which it is here: write a:TYPE or .TYPE.name");
    }
}

#[test]
fn a_program_shown_writes_the_type_of_a_field_where_it_is_needed() {
    let mut s = session();
    s.feed("(type @derive show person <per: (name: text, age: num)>)\n(type @derive show dog <dog: (name: text, years: num)>)").unwrap();
    // Each as fed, and as shown: with the type where the fields written together do not tell it.
    let items = [
        ["(def (read a:person) (.name a))", "(def (read a:person) (.person.name a))"],
        ["(def (typed a:person) (.person.name a))", "(def (typed a:person) (.person.name a))"],
        ["(def (change a:dog) a |> (.name = \"x\"))", "(def (change a:dog) a |> (.dog.name = \"x\"))"],
        ["(def (change_typed a:dog) a |> (.dog.name = \"x\"))", "(def (change_typed a:dog) a |> (.dog.name = \"x\"))"],
        ["(def (both a:dog) a |> (.name = \"x\", .years = 2))", "(def (both a:dog) a |> (.name = \"x\", .years = 2))"],
        ["(def (both_typed a:dog) a |> (.dog.name = \"y\", .years = 2))", "(def (both_typed a:dog) a |> (.name = \"y\", .years = 2))"],
        ["(def (years a:dog) (.dog.years a))", "(def (years a:dog) (.years a))"],
    ];
    s.feed(items.map(|[i, _]| i).join("\n")).unwrap();
    let shown = s.show();
    for [_, l] in items {
        assert!(shown.lines().any(|x| x == l), "{l} in\n{shown}");
    }
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(shown.clone()).unwrap();
    assert_eq!(again.show(), shown, "the program shown reads back to itself");
}

#[test]
fn a_program_shown_reads_back_where_a_later_type_has_a_field_it_reads() {
    let mut s = session();
    let items = [
        "(type @derive show (box a) <box: (v: [a], n: num)>)",
        "(type @derive show pin <pin: (v: text)>)",
        "(def (head_of b) (list.index 0 (.v b)))",
        "(def (put x b) b |> (.v = (list.one x)))",
        "(def (both x b) b |> (.v = (list.one x), .n = 1))",
    ];
    s.feed(items.join("\n")).unwrap();
    s.feed("(type @derive show (cup a) <cup: (v: [a])>)").unwrap();
    let program = s.show();
    for l in ["(def (head_of b) (index 0 (.box.v b)))", "(def (put x b) b |> (.box.v = (one x)))", "(def (both x b) b |> (.v = (one x), .n = 1))"] {
        assert!(program.lines().any(|x| x == l), "{l} in\n{program}");
    }
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(program.clone()).unwrap_or_else(|e| panic!("{e} in\n{program}"));
    assert_eq!(again.show(), program, "the program shown reads back to itself");
    let b = "(box ((list.one 1), 2))";
    assert_eq!(shown(&mut again, &format!("(head_of ({b} |> (put 5) |> (both 7)))")), "7");
    let e = again.feed("(def (late b) (list.index 0 (.v b)))").err().expect("an error");
    assert_eq!(e.to_string(), "def (late b): .v is a field of box, pin and cup, and nothing tells which it is here: write b:TYPE or .TYPE.v");
}

#[test]
fn a_convert_counts_for_its_whole_input_and_not_for_those_before() {
    let mut s = session();
    s.feed("(def (tl l:[num]) l)\n(def (f) (tl 3))\nm = (tl 4)\n(def @convert (one x) (list.one x))").unwrap();
    s.feed("(def (g) (tl 5))\n(def @convert (two x:num) (list.take 0 (list.one x)))").unwrap();
    assert_eq!(["f", "m", "g", "(tl 3)"].map(|w| shown(&mut s, w)), ["[3]", "[4]", "[]", "[]"]);
}

#[test]
fn a_redefinition_leaves_one_definition() {
    let mut s = session();
    s.feed("(def @inline (tw x) x + x)\n(def (u n:num) (tw n))\n(def @convert (one x) (list.one x))").unwrap();
    s.feed("(def @junction (apply step x) (step x))\n(def @inline (tw x) x + x + 1)\n(def @convert (one x) (list.one x))").unwrap();
    s.feed("(def @inline (th x) x)").unwrap();
    s.feed("(def @inline (th x) x + 3)").unwrap();
    let program = s.show();
    for head in ["(def @junction (apply", "(def @inline (tw", "(def @convert (one", "(def @inline (th"] {
        assert_eq!(program.matches(head).count(), 1, "{head} in\n{program}");
    }
    assert!(program.contains("(def @inline (tw x) x + x + 1)"), "the latest definition: {program}");
    assert!(program.find("(def @inline (tw").unwrap() < program.find("(def (u").unwrap(), "in the place of the first: {program}");
    assert_eq!(["(tw 2)", "(u 2)", "(th 1)"].map(|i| shown(&mut s, i)), ["5", "4", "4"], "a call read before keeps the earlier body");
}

/// The lines of a text, then the end.
struct Replay<'a>(std::str::Lines<'a>);

impl crate::shell::Lines for Replay<'_> {
    fn read(&mut self, _: &str) -> crate::shell::Input {
        self.0.next().map_or(crate::shell::Input::End, |l| crate::shell::Input::Line(l.to_string()))
    }
}

#[test]
fn the_history_replayed_gives_the_same_session() {
    let fed = [
        "(def @inline (tw x) x + x)",
        "(tw 2)",
        "(def (u n:num) (tw n))",
        "(def @inline (tw x) x + x + 1)",
        "(u 2)",
        "(def (w n:num) n |> inc)",
        "k = (w 2)",
        "(def (w n:num) n + 10)",
        "(print \"k is\" k) |> 7",
        "inc",
        "(def (ev n:num) n |> (if (id == 0) 1 (od (id - 1))))\n(def (od n:num) n |> (if (id == 0) 0 (ev (id - 1))))",
        "(a = 3)\n|> a + 1",
        "(nosuch 1)",
        "(def (w n:num) n + 20)",
        "(def @inline (tw x) x)",
        "k = k + 1",
    ];
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    s.feed("(def @junction (apply step x) (step x))\n(def (inc n:num) n + 1)").unwrap();
    let gave: Vec<String> = fed.iter().map(|f| shown(&mut s, f)).collect();
    assert_eq!(gave[12], "error: unknown name nosuch", "{gave:?}");
    let history = s.history().to_string();
    assert!(!history.contains("nosuch"), "a failed item leaves no trace: {history}");
    assert!(history.contains(":{\n(def (ev") && history.contains(":{\n(a = 3)\n|> a + 1\n:}\n"), "{history}");
    let later = ["(tw 1)", "(u 1)", "(w 1)", "k", "a", "(ev 4)", "inc"];
    let want: Vec<String> = later.iter().map(|i| shown(&mut s, i)).collect();
    assert_eq!(want, ["1", "2", "21", "4", "3", "1", "2"]);
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    crate::shell::session_loop(&mut again, &mut Replay(history.lines()), &mut out, &mut err);
    assert_eq!(String::from_utf8(err).unwrap(), "");
    let values: Vec<String> = gave.iter().filter(|g| !g.is_empty() && !g.starts_with("error")).map(|g| format!("{g}\n")).collect();
    assert_eq!(String::from_utf8(out).unwrap(), values.concat(), "the replay writes the values the items gave");
    assert_eq!(later.iter().map(|i| shown(&mut again, i)).collect::<Vec<_>>(), want);
    assert_eq!(again.history(), format!("{history}{}", later.map(|l| format!("{l}\n")).concat()));
}

#[test]
fn a_step_given_where_a_function_value_is_wanted_takes_its_parameters_too() {
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap_or_else(|e| panic!("{e}"));
    s.feed("(def @junction (apply step x) (step x))\n(def (ap p g) g |> p)\n(def (add2 m n) m + n)\n(def (mk m:num) (add2 m))").unwrap();
    assert_eq!(shown(&mut s, "(ap (mk id) 2)"), "num->num");
    s.feed("f:num->num = (ap (mk id) 2)").unwrap();
    assert_eq!(shown(&mut s, "(f 7)"), "9");
}

#[test]
fn a_program_shown_writes_signatures_types_and_aliases_first() {
    let mut s = session();
    s.feed("(def (grow g:[num]) g |> (union id id))\n(def (twice p g) (p (p g)))\n(def (f n s:text p:[num]->[num] g) g |> p |> (print s n))\ncap = 0").unwrap();
    s.feed("(def @inline (lim n p:[num]->[num]) cap = n |> p)\n(type (list a) <nil | cons: (a, (list a))>)\n(def (h o) o |> (case (some v) (inc v) none 0))").unwrap();
    s.feed("(def (u g:[num]) g |> (filter id > 2))").unwrap();
    s.feed("(def (on p:num->num n:num) n |> p)\n(def (pv n:num) n |> (on id + 1))\n(def (pu n:num) n |> (on (inc |> inc)))").unwrap();
    let shown = s.show();
    let lines: Vec<&str> = shown.lines().collect();
    let at = |l: &str| lines.iter().position(|x| *x == l).unwrap_or_else(|| panic!("{l} in\n{shown}"));
    assert!(at("(type (list a) <nil | cons: (a, (list a))>)") < at("(def (grow g:[num]) g |> (union id id))"), "aliases before the defs");
    assert_eq!(lines[at("(def (twice p g) (p (p g)))") - 1], "# (twice p:a->a g:a) a");
    assert_eq!(lines[at("(def (f n s:text p:[num]->[num] g:[num]) g |> p |> (print s n))") - 1], "# (f n:a s:text p:[num]->[num] g:[num]) [num] where a: show", "types without type variables are written");
    assert_eq!(lines[at("(def @inline (lim n p:[num]->[num]) cap = n |> p)") - 1], "# @inline (lim n:num p:[num]->[num] g:[num]) [num]");
    at("(def (h o:num?) o |> (case (some v) (inc v) none 0))");
    at("(def (u g:[num]) g |> (filter (id > 2)))");
    at("(def (pv n:num) n |> (on (id + 1)))");
    at("(def (pu n:num) n |> (on (inc |> inc)))");
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(shown.clone()).unwrap();
    let defs = |t: &str| t.lines().filter(|l| l.starts_with('#') || l.starts_with("(def")).map(String::from).collect::<Vec<_>>();
    assert_eq!(defs(&again.show()), defs(&shown), "the definitions shown read back to themselves");
}

#[test]
fn a_module_read_again_keeps_what_it_defines_alike_and_refuses_a_change() {
    let dir = std::path::Path::new("target/reloadkinds");
    std::fs::create_dir_all(dir).unwrap();
    let file = dir.join("kinds.tn");
    let module = "target.reloadkinds.kinds";
    let items = |kinds: [&str; 5], times: u32| {
        let [ty, tr, imp, infix, literal] = kinds;
        format!("{ty}\n{tr}\n{imp}\n{infix}\n(def (~~ a:num b:num) a + b * {times})\n{literal}\n(def (open n:text) (acc (.name = n, .balance = 1)))\n(def (heavy x:account) (size x) * 10)\n")
    };
    let kinds = [
        "(type @derive show account <acc: (name: text, balance: num)>)",
        "(trait (sized a) (size x:a) num (weight x:a) num)",
        "(impl (sized account) (def (size x) (.balance x)) (def (weight x) 0))",
        "(infix left 5 ~~)",
        "(literal integer w num.u8_literal)",
    ];
    let mut s = session();
    std::fs::write(&file, items(kinds, 1)).unwrap();
    s.load(module).unwrap();
    s.feed("a = (open \"x\")").unwrap();
    s.feed("(def (both x:account) (size x) + (heavy x))").unwrap();
    assert_eq!([shown(&mut s, "(size a)"), shown(&mut s, "(both a)"), shown(&mut s, "2 ~~ 3"), shown(&mut s, "a")], ["1", "11", "5", "(acc (.name = x, .balance = 1))"]);
    let mut again = kinds;
    again[2] = "(impl (sized account) (def (weight x) 0) (def (size y) (.balance y) + 1))";
    std::fs::write(&file, items(again, 2)).unwrap();
    s.load(module).unwrap();
    let now = |s: &mut Session| [shown(s, "(size a)"), shown(s, "(heavy a)"), shown(s, "(both a)"), shown(s, "2 ~~ 3")];
    assert_eq!(now(&mut s), ["2", "20", "22", "8"]);
    assert_eq!([shown(&mut s, "a"), shown(&mut s, "(size (open \"y\"))"), shown(&mut s, "7w")], ["(acc (.name = x, .balance = 1))", "2", "7"]);
    let changed = [
        (0, "(type @derive show account <acc: (name: text, balance: num) | closed>)", "type account is defined again in module target.reloadkinds.kinds, and differently: it adds the tag closed"),
        (0, "(type @derive show account <acc: (name: text, balance: text)>)", "type account is defined again in module target.reloadkinds.kinds, and differently: the tag acc carries (text, text), not (text, num)"),
        (0, "(type account <acc: (name: text, balance: num)>)", "type account is defined again in module target.reloadkinds.kinds, and differently: it derives nothing, not show"),
        (1, "(trait (sized a) (size x:a) text (weight x:a) num)", "trait sized is defined again in module target.reloadkinds.kinds, and differently: the method size is (size x:a) text where a: sized, not (size x:a) num where a: sized"),
        (2, "(impl (sized account) (def (size x) (.balance x)))", "(impl (sized account)) has no weight: write (def (weight x) ...)"),
        (2, "(impl (sized account) (def (size x) (.balance x)) (def (weight x) 0) (def (bulk x) 0))", "bulk is no method of sized; its methods: size weight"),
        (2, "(impl (sized account) (def (size x) (.name x)) (def (weight x) 0))", "def (size x) in (impl (sized account)): the body gives text, where its definition before gives num"),
        (3, "(infix left 6 ~~)", "~~ is declared infix twice here: target.reloadkinds.kinds (infix left 5) and target.reloadkinds.kinds (infix left 6)"),
        (4, "(literal integer w num.u16_literal)", "(literal integer w num.u16_literal): the literal suffix w is bound again in module target.reloadkinds.kinds, and differently: before as (literal integer w num.u8_literal)"),
    ];
    let mut said = Vec::new();
    for (k, item, _) in changed {
        let mut with = again;
        with[k] = item;
        std::fs::write(&file, items(with, 3)).unwrap();
        let program = s.show();
        let e = s.load(module).err().map(|e| e.to_string()).unwrap_or_default();
        said.push(e.split_once(": line ").and_then(|(_, e)| e.split_once(": ")).map_or(e.clone(), |(_, e)| e.to_string()));
        assert_eq!(s.show(), program, "the session is as it was after {item}");
        assert_eq!(now(&mut s), ["2", "20", "22", "8"]);
    }
    assert_eq!(said, changed.map(|(.., e)| e));
}

#[test]
fn a_module_read_again_may_export_more_junctions_and_not_fewer() {
    let dir = std::path::Path::new("target/exports");
    std::fs::create_dir_all(dir).unwrap();
    let file = dir.join("flow.tn");
    let module = "target.exports.flow";
    let write = |attrs: &str| std::fs::write(&file, format!("# Each element.\n(def {attrs} (map step l) (list.map step l))\n(def (inc n:num) n + 1)\n")).unwrap();
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    write("@junction");
    s.load(module).unwrap();
    let hidden = "@junction flow.map would fit, but target.exports.flow does not export it: write @export on it";
    assert!(shown(&mut s, "[1] |> inc").ends_with(hidden), "{}", shown(&mut s, "[1] |> inc"));
    assert!(s.type_of("[1] |> inc").unwrap_err().to_string().ends_with(hidden));
    write("@junction @export");
    s.load(module).unwrap();
    assert_eq!(shown(&mut s, "[1] |> inc"), "[2]");
    let info = s.info("target.exports.flow.map").unwrap();
    assert_eq!(info, "target.exports.flow.map is a @junction definition of module target.exports.flow\n# Each element.\n# @export @junction (map step:a->b l:[a]) [b]\n(def @junction @export (map step l) (list.map step l))\n");
    write("@junction");
    let e = s.load(module).err().expect("an error").to_string();
    assert_eq!(e, "def @junction (map step l): map is already defined with @export, and modules that import it may use it; a later definition replaces it only with @export too");
    assert_eq!(shown(&mut s, "[1] |> inc"), "[2]");
}

#[test]
fn exports_show_in_a_printed_program_that_reads_back() {
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    s.feed("(def @export @junction (apply step x) (step x))\n(def @export @convert (one x) (list.one x))\n(def (len l:[num]) (list.length l))").unwrap();
    let program = s.show();
    assert!(program.contains("# @export @junction (apply step:a->b x:a) b\n(def @export @junction (apply step x) (step x))"), "{program}");
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    again.feed(program.clone()).unwrap();
    assert_eq!((again.show(), shown(&mut again, "3 |> len")), (program, "1".into()));
}

#[test]
fn a_name_bound_in_a_branch_of_a_case_is_seen_by_the_later_items() {
    let mut s = session();
    s.feed("(type t <a: num | b>)").unwrap();
    assert_eq!(shown(&mut s, "(case (a p) (y = p) b (y = 2) (a 1))"), "");
    assert!(shown(&mut s, "(y 1)").starts_with("error: y is a value variable, which takes no arguments"));
    assert_eq!(shown(&mut s, "(case (a p) ((u, w) = (p, 1)) b ((u, w) = (1, 2)) (a 1))"), "");
    assert!(shown(&mut s, "(w 1)").starts_with("error: w is a value variable, which takes no arguments"));
    assert_eq!(shown(&mut s, "(case (a p) p b 2 (a 1))"), "1");
    assert_eq!(shown(&mut s, "(p 1)"), "error: unknown name p");
}

/// What `call` shows after `defs`, then from its first run after `again` puts a definition in
/// the place of one it calls.
fn redefined(defs: &str, call: &str, again: &str) -> (String, String) {
    let mut s = session();
    s.feed(defs.to_string()).unwrap();
    let was = shown(&mut s, call);
    s.feed(again.to_string()).unwrap();
    (was, shown(&mut s, call))
}

#[test]
fn a_call_made_before_runs_a_definition_put_in_place_whatever_its_body_starts_from() {
    let f = "(def (f x:num) x |> (k 3))";
    let (starts, reads) = ("(def (k n:num) n |> inc)", "(def (k n:num) 0 + n + 2)");
    assert_eq!(redefined(&format!("(def (k n:num) n)\n{f}"), "(f 1)", reads), ("3".into(), "5".into()));
    assert_eq!(redefined(&format!("{reads}\n{f}"), "(f 1)", starts), ("5".into(), "4".into()));
    assert_eq!(redefined(&format!("{reads}\n{f}"), "(f 1)", "(def (k n:num) n |> 7)"), ("5".into(), "7".into()));
    let g = "(def (g x:num) x |> (k (list.one 3)))";
    assert_eq!(redefined(&format!("(def (k xs:[num]) xs)\n{g}"), "(g 1)", "(def (k xs:[num]) (list.concat xs xs))"), ("[3]".into(), "[3, 3]".into()));
    assert_eq!(redefined("(def (k n:num) n)\nh:num->num = k", "(h 3)", reads), ("3".into(), "5".into()), "a function value");
    let sw = "(type sw <on | off>)\n(def (k n:num) n)\n(impl (show sw) (def (show s:sw) (show (k 3))))";
    assert_eq!(redefined(sw, "on", reads), ("3".into(), "5".into()), "a method");
    let on = "(def (on n:num q:num->num) (q n))\n(def (f x:num) x |> (k 3 inc))";
    let (starts, reads) = ("(def (k n:num p) p |> (on n))", "(def (k n:num p:num->num) (p n) + 1)");
    assert_eq!(redefined(&format!("{starts}\n{on}"), "(f 1)", reads), ("4".into(), "5".into()), "a function the last parameter");
    assert_eq!(redefined(&format!("{reads}\n{on}"), "(f 1)", starts), ("5".into(), "4".into()), "a function the last parameter");
}

#[test]
fn a_module_imported_again_changes_nothing() {
    for imports in [&["(import std.f64)", "(import std.f64)"][..], &["(import @qualified std.f64)", "(import std.f64)", "(import @qualified std.f64)"], &["(import std.f64)\n(import std.f64)"]] {
        let mut s = session();
        s.feed("(type t <a | b>)").unwrap();
        imports.iter().for_each(|i| s.feed(*i).map(|_| ()).unwrap());
        assert_eq!(shown(&mut s, "(floor 2.5)"), "2.0", "{imports:?}");
        assert_eq!(shown(&mut s, "(f64.floor 2.5)"), "2.0", "{imports:?}");
    }
}

#[test]
fn local_names_hide_names_of_the_session() {
    let mut s = session();
    s.feed("n = 5").unwrap();
    s.feed("(def (g n:num) n + program.n)").unwrap();
    assert_eq!(shown(&mut s, "(g 1)"), "6");
    s.feed("(def (g n:num) n * program.n)").unwrap();
    assert_eq!(shown(&mut s, "(g 2)"), "10", "defined again");
    s.feed("n = 7").unwrap();
    assert_eq!(shown(&mut s, "(g 2)"), "14");
    assert_eq!(s.info("g").unwrap(), "g is a function of module program\n# (g n:num) num\n(def (g n:num) n * program.n)\n");
    s.feed("(def (f f:num) (inc f))\n(def (h f:num) (program.f f) + f)").unwrap();
    assert_eq!(shown(&mut s, "(h 2)"), "5");
    assert_eq!(s.info("h").unwrap(), "h is a function of module program\n# (h f:num) num\n(def (h f:num) (program.f f) + f)\n");
    s.feed("(def (inc inc:num) inc + 10)").unwrap();
    assert_eq!(shown(&mut s, "(h 2)"), "14");
    assert_eq!(shown(&mut s, "(case (some n) n + program.n none 0 (some 1))"), "8");
    assert_eq!(shown(&mut s, "n"), "7");
}

#[test]
fn a_tag_defined_later_changes_no_function_read() {
    let mut s = session();
    s.feed("(def (k o) (case (some red) red none 0 o))\n(def (m red:num) red + 1)").unwrap();
    s.feed("(type color <red | green>)").unwrap();
    assert_eq!(shown(&mut s, "(k (some 4))"), "4");
    assert_eq!(shown(&mut s, "(m 4)"), "5");
    assert_eq!(s.info("k").unwrap(), "k is a function of module program\n# (k o:num?) num\n(def (k o:num?) (case (some red:_) red none 0 o))\n");
    let text = s.show();
    let mut again = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap_or_else(|e| panic!("{e}"));
    again.feed(text.clone()).unwrap();
    assert_eq!(again.show(), text, "the program shown reads back the same");
    assert_eq!(shown(&mut s, "(def (k o) (case (some red) red none 0 o))"), "error: case on color? has no branch for (some green): write (some green) BODY, or _ BODY", "a definition after the tag takes it");
}

/// The commands find a name written with the end of its module's name, and a module written so.
#[test]
fn commands_find_modules_by_the_end_of_their_names() {
    let mut s = session();
    s.feed("(import @qualified tests.lang.imports.tails.a.geo)").unwrap();
    s.feed("# Added twice.\n(def (geo.step n:num) n + geo.keep)").unwrap();
    assert_eq!(s.info("geo.step").unwrap(), "geo.step is a function of module tests.lang.imports.tails.a.geo\n# Added twice.\n# (geo.step n:num) num\n(def (geo.step n:num) n + geo.keep)\n");
    assert_eq!(s.info("a.geo.point").unwrap(), "a.geo.point is a type of module tests.lang.imports.tails.a.geo\n(type @derive show point <pt: (x: num, y: num)>)\n");
    let module = s.info("geo").unwrap();
    assert!(module.starts_with("geo is the module tests.lang.imports.tails.a.geo\n"), "{module}");
    assert!(s.info("geo.apply").unwrap().starts_with("geo.apply is a @junction definition of module tests.lang.imports.tails.a.geo\n"));
    let listed = s.browse(Some("geo")).unwrap();
    assert_eq!(listed, s.browse(Some("tests.lang.imports.tails.a.geo")).unwrap());
    assert!(listed.contains("\n(geo.step n:num) num\n") && listed.ends_with("# variables:\ngeo.keep:num\ngeo.origin:num\n"), "{listed}");
    assert!(s.complete("geo.s").contains(&"geo.step".to_string()));
    s.feed("(import @qualified tests.lang.imports.tails.b.geo)").unwrap();
    assert_eq!(s.info("geo.origin").unwrap().lines().filter(|l| l.contains(" is ")).collect::<Vec<_>>(), ["geo.origin is a variable of module tests.lang.imports.tails.a.geo", "geo.origin is a variable of module tests.lang.imports.tails.b.geo"]);
    assert_eq!(s.info("geo").unwrap_err().to_string(), "geo is ambiguous: the modules tests.lang.imports.tails.a.geo and tests.lang.imports.tails.b.geo are read in; write one of them");
    assert!(s.browse(Some("geo")).is_err());
    let listed = s.browse(Some("a.geo")).unwrap();
    assert!(listed.contains("\n(geo.step n:num) num\n") && listed.ends_with("# variables:\ngeo.keep:num\na.geo.origin:num\n"), "{listed}");
    assert_eq!(s.browse(Some("nosuch")).unwrap_err().to_string(), "no module nosuch");
}
