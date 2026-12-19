//! A library whose types are named like type variables: `e`, `e1` and `d` are types wherever
//! they are visible, and printed signatures name their variables by other letters. A process
//! installs one set of libraries, so these tests are a binary of their own.

#![forbid(unsafe_code)]

use tenon_lang::{Library, Program, Session};

const W: &str = "\
# The module w: types named like type variables, opened by every program.

(import std.num)

# A value named by one letter.
(foreign e obj)
# A value named like a type variable past z.
(foreign (e1 x) obj)
# A value named like the first type variable past z, its parameter a name of many letters.
(foreign (a1 item) obj)
# A box named by one letter.
(type (d x) <d: x>)
# A value held, its parameter named like the foreign type a1.
(type (kept a1) <kept: a1>)
# Two values of one type, its parameter named like the foreign type e.
(type (pair e) <pair: (e, e)>)
# A type of many parameters, whose type with a function in each prints variables past z.
(foreign @written \"{_ _ _ _ _ _ _ _ _ _ _ _ _ _ _ _}\" (wide a b c d e f g h i j k l m n o p) obj)

# y, given x.
(extern @pure (pick x:e y:a) a)
# x held.
(extern @pure (held x:a) (e1 a))
# The box of x.
(extern @pure (boxed x:a) (d a))
# x twice.
(extern @pure (paired x:a) (pair a))
# x twice.
(extern @pure (two x:e) (pair e))
# y and x.
(extern @pure (swap x:a y:b) (b, a))
# Its arguments the other way round.
(extern @pure (five v:a w:b x:c y:f z:g) (g, f, c, b, a))
# The value named like a type variable, under any names of the variables.
(extern @pure (opened f:item->Result x:(a1 item)) Result)
# x held.
(extern @pure (hold x:value) (kept value))
# key in a box, its variable named like the type of the module v, which w does not see.
(extern @pure (keyed k:elem) (d elem))
# The number of w.
(extern @pure (spread w:{a->b c->f g->h i->j k->l m->n o->p q->r s->t u->v w->x y->z b1->c1 d1->f1 g1->h1 i1->j1}) num)
";

const V: &str = "\
# The module v: a type whose name is a type variable in w.

(import std.num)

# A value of v.
(type elem <elem: num>)
# Its number.
(extern @pure (number x:elem) num)
";

fn session() -> Session {
    let mut l = Library::declared("w");
    l.source("w", W, "a test").source("v", V, "a test").opens("w");
    Session::new(vec![tenon_std::library(), l]).unwrap_or_else(|e| panic!("{e}"))
}

/// The signature of `f` in the program `source`, or its error.
fn signature(source: &str) -> String {
    session();
    let mut p = Program::new();
    match p.read(source.to_string()).and_then(|_| p.finish()) {
        Ok((c, _)) => c.signature("f").unwrap_or_default(),
        Err(e) => e.to_string(),
    }
}

#[test]
fn any_name_that_names_no_type_is_a_type_variable_where_variables_are_written() {
    for (source, sig) in [
        ("(def (f g x) (opened g x))", "(f g:a->b x:(a1 a)) b"),
        ("(def (f x) (keyed x))", "(f x:a) (d a)"),
        ("(import w.v)\n(def (f x) (v.number x))", "(f x:elem) num"),
    ] {
        assert_eq!(signature(source), sig, "{source}");
    }
    for name in ["elem", "item"] {
        let e = signature(&format!("(def (f x:{name}) x)"));
        assert!(e.starts_with(&format!("unknown type {name} of parameter x; known: ")), "a program writes no type variables: {e}");
    }
}

#[test]
fn types_named_like_variables_are_types() {
    for (source, sig) in [
        ("(def (f x y) (pick x y))", "(f x:e y:a) a"),
        ("(def (f x) (held x))", "(f x:a) (e1 a)"),
        ("(def (f x) (boxed x))", "(f x:a) (d a)"),
        ("(def (f x:e y:(e1 num) z:(d e) p:(pair e)) (x, y, z, p))", "(f x:e y:(e1 num) z:(d e) p:(pair e)) (e, (e1 num), (d e), (pair e))"),
        ("(def (f x:num) (pick x 1))", "def (f x): pick takes x:e; x is num, not an e"),
    ] {
        assert_eq!(signature(source), sig, "{source}");
    }
}

#[test]
fn the_parameters_of_an_item_are_its_own() {
    for (source, sig) in [
        ("(def (f x) (paired x))", "(f x:a) (pair a)"),
        ("(def (f x) (hold x))", "(f x:a) (kept a)"),
        ("(def (f x:(kept num)) x)", "(f x:(kept num)) (kept num)"),
        ("(def (f x) (two x))", "(f x:e) (pair e)"),
        ("(type (duo e) <duo: (e, e)>)\n(def (f x) (duo (x, x)))", "(f x:a) (duo a)"),
        ("(trait (tagged e) (tag x:e) text)\n(def (f x) (tag x))", "(f x:a) text where a: tagged"),
    ] {
        assert_eq!(signature(source), sig, "{source}");
    }
}

#[test]
fn impl_heads_name_the_types() {
    let named = "(trait (named t) (name x:t) text)\n(impl (named e) (def (name x) \"e\"))\n(impl (named (e1 c)) (def (name x) \"e1\"))\n(impl (named (d c)) (def (name x) \"d\"))\n";
    for (source, sig) in [
        ("(def (f x:e y:(e1 num) z:(d text)) ((name x), (name y), (name z)))", "(f x:e y:(e1 num) z:(d text)) (text, text, text)"),
        ("(def (f x y z) ((name x), (name y), (name z)))", "(f x:a y:b z:c) (text, text, text) where a: named, b: named, c: named"),
    ] {
        assert_eq!(signature(&format!("{named}{source}")), sig, "{source}");
    }
}

#[test]
fn printed_variables_skip_the_names_of_types() {
    assert_eq!(signature("(def (f x y z u v) (v, u, z, y, x))"), "(f x:a y:b z:c u:f v:g) (g, f, c, b, a)");
    assert_eq!(signature("(def (f x y z u v) (five x y z u v))"), "(f x:a y:b z:c u:f v:g) (g, f, c, b, a)");
    let wide = "{a->b c->f g->h i->j k->l m->n o->p q->r s->t u->v w->x y->z b1->c1 d1->f1 g1->h1 i1->j1}";
    assert_eq!(signature("(def (f w) (spread w))"), format!("(f w:{wide}) num"));
    let mut s = session();
    s.feed("(def (f x y z u v) (v, u, z, y, x))").unwrap();
    let def = "(f x:a y:b z:c u:f v:g) (g, f, c, b, a)";
    assert!(s.show().contains(&format!("# {def}\n")), "{}", s.show());
    assert!(s.browse(None).unwrap().contains("(program.f x:a y:b z:c u:f v:g) (g, f, c, b, a)\n"));
    assert!(s.info("f").unwrap().contains(&format!("# {def}\n")));
    assert_eq!(s.type_of("f").unwrap(), "a->b->c->f->g->(g, f, c, b, a)");
    let five = "(extern @pure (w.five v:a w:b x:c y:f z:g) (g, f, c, b, a))";
    assert!(s.browse(Some("w")).unwrap().contains(&format!("{five}\n")));
    assert!(s.browse(Some("w")).unwrap().contains(&format!("(extern @pure (w.spread w:{wide}) num)\n")));
    assert!(s.info("five").unwrap().contains(&format!("{five}\n")));
    for t in ["(f 1 2 3 4 5) + 1", "x = f\nx + 1", "(def (g x) (f x x x x))\n(g 1) + 1", "(f 1) + 1"] {
        println!("ERR {:?}", s.feed(t.to_string()).err().map(|e| e.to_string()));
    }
    let sig = &tenon_lang::installed().builtins().iter().find(|b| b.name.as_str() == "five").unwrap().sig;
    assert_eq!(sig.to_string(), "(five v:a w:b x:c y:f z:g) (g, f, c, b, a)", "outside a program, as the prelude sees the types");
}
