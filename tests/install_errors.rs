//! What `install` reports on registered sources whose types, notations or `@rust Option` alias
//! do not fit. A process installs one set of libraries, so each case runs in a process of its
//! own: this test binary again, the case named in `CASE`.

#![forbid(unsafe_code)]

use tenon_lang::Library;

const CASE: &str = "TENON_INSTALL_CASE";

/// A case: its name, the sources of the library `lib` (module and text), the modules it opens,
/// whether it is installed before std, a program whose signature of `f` is written where install
/// succeeds, and the error install gives or that signature.
struct Case {
    name: &'static str,
    sources: &'static [(&'static str, &'static str)],
    opens: &'static [&'static str],
    first: bool,
    program: &'static str,
    error: &'static str,
}

const fn case(name: &'static str, sources: &'static [(&'static str, &'static str)], error: &'static str) -> Case {
    Case { name, sources, opens: &[], first: false, program: "", error }
}

/// A case whose library is installed before std, so its `@rust Option` alias is read before
/// std's.
const fn first(name: &'static str, sources: &'static [(&'static str, &'static str)], error: &'static str) -> Case {
    Case { name, sources, opens: &[], first: true, program: "", error }
}

/// A closed notation of 14 holes, whose type with a function in each prints 28 type variables,
/// the last two past z.
const WIDE: &str = "# A type of many parameters.
(foreign @written \"{_ _ _ _ _ _ _ _ _ _ _ _ _ _}\" (wide a b c d e f g h i j k l m n) obj)
";

/// A source with a sum type, a foreign type and a trait.
const LIGHTS: &str = "(rust host)\n# A light.\n(type light <red | green>)\n# A lamp.\n(foreign lamp obj)\n# Weighed.\n(trait @rust host::Weighed (weighed a) @pure (w x:a) num)\n";

const CASES: &[Case] = &[
    case("type_of_a_tag", &[("w", "# T.\n(type t <b | c: [nope]>)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:18: unknown type nope in (type t <b | c: [nope]>); known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 t, X?, [X], (A, B) and A->B"),
    case("type_of_a_tag_unused", &[("w", "# T.\n(type t <b | c: [nope]>)\n")], "lib/w.tn:2:18: unknown type nope in (type t <b | c: [nope]>); known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 t, X?, [X], (A, B) and A->B"),
    case("type_of_a_tag_used_elsewhere", &[("v", "(import lib.w)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n"), ("w", "# T.\n(type t <b | c: [nope]>)\n")], "lib/w.tn:2:18: unknown type nope in (type t <b | c: [nope]>); known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 t, X?, [X], (A, B) and A->B"),
    case("type_of_a_tag_of_a_type_in_a_type", &[("w", "# S.\n(type s <d: t>)\n# T.\n(type t <b | c: [nope]>)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:4:18: unknown type nope in (type t <b | c: [nope]>); known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 s t, X?, [X], (A, B) and A->B"),
    case("type_of_a_tag_used_by_a_trait", &[("w", "# E.\n(trait (e a) (m x:a) t)\n# T.\n(type t <b | c: nope>)\n")], "lib/w.tn:4:17: unknown type nope in (type t <b | c: nope>); known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 t, X?, [X], (A, B) and A->B"),
    case("tag_twice", &[("w", "# T.\n(type t <b | c | b>)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:18: tag b appears twice in <b | c | b>"),
    case("field_twice", &[("w", "# T.\n(type t <b: (x:num,\n    x:num)>)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:3:5: b has the field x twice"),
    case("type_parameters_of_a_tag", &[("w", "# T.\n(type t <b: (num num)>)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:13: num has no type parameters; found (num num)"),
    case("no_sum", &[("w", "# T.\n(type t num)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:9: (type t ...) defines a sum <...>; found num"),
    case("itself_outside_a_sum", &[("w", "# T.\n(type t [t])\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:9: t refers to itself outside a sum: (type t [t])"),
    case("type_attribute", &[("w", "# T.\n(type @nope t <b>)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:7: unknown attribute @nope of a type; known: @derive @written @default @rust"),
    case("word_after_a_type", &[("w", "# T.\n(type t <b> junk)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:13: expected ) after the type t names, found junk"),
    case("type_of_a_method", &[("w", "# E.\n(trait (e a)\n  (m x:a y:(num, nope)) num)\n")], "lib/w.tn:3:18: unknown type nope in (trait (e a) (m x:a y:(num, nope)) num); known: num f64 u8 u16 u32 u64 i8 i16 i32 f32, X?, [X], (A, B) and A->B"),
    case("trait_twice", &[("w", "# E.\n(trait @rust a::E (e a) (m x:a) num)\n# E.\n(trait @rust a::E (e a) (m x:a) num)\n# f.\n(extern @rust a::f (f x:a) num where a: e)\n")], "lib/w.tn:4:1: e is already defined at lib/w.tn:2:1: a source text defines a name once"),
    case("type_twice", &[("w", "# T.\n(type t <b>)\n# T.\n(type t <b>)\n# f.\n(extern @rust a::f (f x:t) num)\n")], "lib/w.tn:4:1: t is already defined at lib/w.tn:2:1: a source text defines a name once"),
    case("foreign_twice", &[("w", "# T.\n(foreign t obj)\n# T.\n(foreign t obj)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:4:1: type t is declared twice"),
    case("foreign_carrier", &[("w", "# T.\n(foreign t words)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:12: t: unknown carrier words"),
    case("foreign_attribute", &[("w", "# T.\n(foreign @nope t obj)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:10: t: unknown attribute @nope; known: @written @clone @rust"),
    case("foreign_undescribed", &[("w", "\n(foreign t obj)\n# f.\n(extern (f x:t) num)\n# g.\n(extern (g x:[t]) num)\n")], "lib/w.tn:2:1: t has no description: write one comment line right before it"),
    case("infix_level", &[("w", "(infix left 99 ~)\n# f.\n(extern @rust a::f (~ x:num y:num) num)\n")], "lib/w.tn:1:13: expected (infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9, found 99"),
    case("infix_level_unused", &[("w", "(infix left 99 ~)\n")], "lib/w.tn:1:13: expected (infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9, found 99"),
    case("extern_symbol", &[("w", "(infix left 5 ~)\n# f.\n(extern (~ x:num y:num) num)\n")], "lib/w.tn:3:1: extern ~: ~ is no Rust name: write @rust PATH"),
    case("extern_twice", &[("w", "# f.\n(extern (f x:num) num)\n# f.\n(extern (f x:num) num)\n")], "lib/w.tn:4:1: lib.w.f is declared twice"),
    case("method_twice", &[("w", "(import std.num)\n# T.\n(foreign t obj)\n(impl (eq t)\n  (extern @rust a::f @pure (== x:t y:t) num))\n(impl (eq t)\n  (extern @rust a::f @pure (== x:t y:t) num))\n")], "lib/w.tn:7:3: lib.w.(eq t).== is declared twice"),
    case("extern_parameter_type", &[("w", "# f.\n(extern (f x:num\n  y:(num num)) num)\n")], "lib/w.tn:3:5: f: num has no type parameters; found (num num), in y:(num num)"),
    case("trait_attribute", &[("w", "# Eg.\n(trait @hash (eg a) (m x:a) num)\n")], "lib/w.tn:2:8: unknown attribute @hash; known: @equality @order @display @rust"),
    case("trait_rust_name", &[("w", "(rust host)\n(infix none 4 ==)\n# Equality.\n(trait @rust host::Eq (eq a) @pure (== x:a y:a) num)\n")], "lib/w.tn:4:37: trait eq: == is no Rust name: write @rust NAME before the method"),
    case("trait_rust_keyword", &[("w", "(rust host)\n# Eg.\n(trait @rust host::Eg (eg a) @pure (super x:a) num)\n")], "lib/w.tn:3:37: trait eg: super is a Rust keyword with no raw form r#super: write @rust NAME before the method"),
    case("trait_no_rust", &[("t1", "(rust host)\n# Weighed.\n(trait (weighed a) (w x:a) num)\n# f.\n(extern @pure (f l:[a]) [a] where a: weighed)\n")], "lib/t1.tn:5:1: (extern @pure (lib.t1.f l:[a]) [a] where a: t1.weighed): trait lib.t1.weighed declares no Rust trait: write (trait @rust PATH (weighed a) ...) in its source"),
    case("trait_two_roles", &[("w", "(rust host)\n(infix none 4 ==)\n# Eg.\n(trait @equality @order @rust host::Eg (eg a) @pure @rust eq (== x:a y:a) num)\n")], "lib/w.tn:4:18: trait eg has one role; found @equality and @order"),
    case("trait_role_twice", &[("w", "(rust host)\n(infix none 4 ===)\n# Eg.\n(trait @equality @rust host::Eg (eq2 a) @pure @rust eq (=== x:a y:a) num)\n")], "lib/w.tn:4:8: @equality is declared on eq and on eq2: one trait has it"),
    case("trait_role_methods", &[("w", "(rust host)\n# Eg.\n(trait @order @rust host::Eg (eg a) @pure (lt x:a y:a) num)\n")], "lib/w.tn:3:8: trait eg: @order is on a trait whose methods are (== x:a y:a), or (< x:a y:a) and (<= x:a y:a), giving a type carried as word, or (show x:a) giving one carried as str"),
    case("trait_operator_undeclared", &[("w", "(rust host)\n# Eg.\n(trait @rust host::Eg (eg a) @pure @rust m (~ x:a y:a) a)\n")], "lib/w.tn:3:45: ~: no (infix ...) of module lib.w declares ~ before it; a function with an operator name needs one"),
    case("trait_operator_declared_after", &[("w", "(rust host)\n# Eg.\n(trait @rust host::Eg (eg a) @pure @rust m (~ x:a y:a) a)\n(infix left 5 ~)\n")], "lib/w.tn:3:45: ~: no (infix ...) of module lib.w declares ~ before it; a function with an operator name needs one"),
    case("trait_operator_other_kind", &[("w", "(rust host)\n(infix left 5 ~)\n# Eg.\n(trait @rust host::Eg (eg a) @prefix @pure @rust m (~ x:a y:a) a)\n")], "lib/w.tn:4:53: @prefix ~: no (prefix ...) of module lib.w declares ~ before it; a function with an operator name needs one; it is declared infix: write it without @prefix"),
    case("trait_operator_operands", &[("w", "(rust host)\n(prefix 7 ~)\n# Eg.\n(trait @rust host::Eg (eg a) @prefix @pure @rust m (~ x:a y:a) a)\n")], "lib/w.tn:4:53: @prefix ~: a prefix operator takes one operand"),
    case("trait_rust_name_alone", &[("w", "# Eg.\n(trait (eg a) @pure @rust m (m x:a) num)\n")], "lib/w.tn:2:30: trait eg: m has a Rust name, and the trait no @rust PATH"),
    case("blank_in_an_extern_parameter", &[("w", "# f.\n(extern @pure (f x:[_]) num)\n")], "lib/w.tn:2:21: f: _ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type, in x:[_]"),
    case("blank_in_an_extern_result", &[("w", "# f.\n(extern @pure (f x:num) _)\n")], "lib/w.tn:2:25: f: _ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type"),
    Case { name: "blank_in_a_type", sources: &[("w", "# T.\n(type (t a) <x: a->_>)\n")], opens: &[], first: false, program: "(import lib.w)\n(def (f x) x)", error: "lib/w.tn:2:20: _ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type" },
    Case { name: "blank_in_a_type_of_a_dotted_module", sources: &[("w.v", "# T.\n(type (t a) <x: a->_>)\n")], opens: &[], first: false, program: "(import lib.w.v)\n(def (f x) x)", error: "lib/w/v.tn:2:20: _ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type" },
    case("blank_in_a_trait", &[("w", "(rust host)\n# Eg.\n(trait @rust host::Eg (eg a) @pure (m x:_) num)\n")], "lib/w.tn:3:41: _ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type"),
    Case { name: "blank_in_an_impl_method", sources: &[("w", "(import std.io)\n(rust host)\n# A w.\n(foreign w obj)\n(impl (show w) (extern @pure (show x:_) text))\n")], opens: &["w"], first: false, program: "", error: "lib/w.tn:5:38: _ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type" },
    Case { name: "tail_in_an_impl_method", sources: &[("w", "(import std.io)\n(rust host)\n# A w.\n(foreign w obj)\n(impl (show w) (extern @pure (show @tail x:w) text))\n")], opens: &["w"], first: false, program: "", error: "lib/w.tn:5:36: show: @tail: the parameters of a method take no attributes but @signed and @nonzero" },
    Case { name: "at_on_an_impl_method", sources: &[("w", "(import std.io)\n(rust host)\n# A w.\n(foreign w obj)\n(impl (show w) (extern @at @pure (show x:w) text))\n")], opens: &["w"], first: false, program: "", error: "lib/w.tn:5:24: show: the extern of a method takes the attributes @prefix, @pure and @rust; found @at" },
    Case { name: "literal_in_an_impl_method", sources: &[("w", "(import std.io)\n(rust host)\n# A w.\n(foreign w obj)\n(impl (show w) (extern @pure (show @literal x) text))\n")], opens: &["w"], first: false, program: "", error: "lib/w.tn:5:36: show: @literal: the parameters of a method take no attributes but @signed and @nonzero" },
    Case { name: "signed_in_an_impl_method", sources: &[("w", "(import std.io)\n(rust host)\n# A w.\n(foreign w obj)\n(impl (show w) (extern @pure (show @signed x:w) text))\n")], opens: &["w"], first: false, program: "", error: "lib/w.tn:5:44: show: @signed x: only the operand of a prefix operator, of a foreign type, is @signed" },
    Case { name: "nonzero_of_a_type_the_trait_writes", sources: &[("w", "(import std.num)\n(rust host)\n# A w.\n(foreign w obj)\n# Cuts.\n(trait @rust host::Cut (cut a) @pure (cut x:a n:num) a)\n(impl (cut w) (extern @pure (cut x:w @nonzero n:num) w))\n")], opens: &["w"], first: false, program: "", error: "lib/w.tn:7:47: cut: @nonzero n: trait cut writes num for this parameter, and a literal tells the implementation only where it writes a" },
    case("blank_parameter_of_a_foreign_type", &[("w", "# W.\n(foreign (w _) obj)\n")], "lib/w.tn:2:13: expected a type parameter or ) in (foreign (w ...), found _, a word of the language, which is no name"),
    Case {
        name: "where_names_another_source",
        sources: &[("t1", "(rust host)\n# Weighed.\n(trait @rust host::Weighed (weighed a) @pure (w x:a) num)\n"), ("t2", "# f.\n(extern @pure (f l:[a]) [a] where a: lib.t1.weighed)\n")],
        opens: &[],
        first: false,
        program: "(import lib.t2)\n(def (f x) (t2.f x))",
        error: "(f x:[a]) [a] where a: t1.weighed",
    },
    Case {
        name: "one_letter_type_in_extern",
        sources: &[("w", "(import std.num)\n# A type of one letter.\n(type t <tq: num>)\n# g.\n(extern @pure (g x:t y:a) a)\n")],
        opens: &[],
        first: false,
        program: "(import lib.w)\n(def (f x) (w.g x 1))",
        error: "(f x:t) num",
    },
    Case {
        name: "a_type_named_a",
        sources: &[("w", "# A type named a, which only the sources that see w name.\n(foreign a obj)\n")],
        opens: &[],
        first: false,
        program: "(def (f x) x)",
        error: "(f x:a) a",
    },
    Case {
        name: "a_type_named_a_opened",
        sources: &[("w", "# A type named a, which every program sees.\n(foreign a obj)\n")],
        opens: &["w"],
        first: false,
        program: "(def (f x) x)",
        error: "(f x:b) b",
    },
    Case {
        name: "an_alias_named_a_opened",
        sources: &[("w", "# A type named a, which every program sees.\n(type a <z>)\n")],
        opens: &["w"],
        first: false,
        program: "(def (f x) x)",
        error: "(f x:b) b",
    },
    Case {
        name: "a_trait_named_a_opened",
        sources: &[("w", "# A trait named a, which every program sees.\n(trait (a t) (m y:t) num)\n")],
        opens: &["w"],
        first: false,
        program: "(def (f x) x)",
        error: "(f x:b) b",
    },
    Case {
        name: "two_types_named_alike",
        sources: &[("w1", "# A tally.\n(foreign tally obj)\n"), ("w2", "# Another tally.\n(foreign tally obj)\n")],
        opens: &[],
        first: false,
        program: "(import @qualified lib.w1)\n(import @qualified lib.w2)\n(def (f x:w1.tally y:w2.tally) x)",
        error: "(f x:w1.tally y:w2.tally) w1.tally",
    },
    Case {
        name: "two_types_named_alike_opened",
        sources: &[("w1", "# A tally.\n(foreign tally obj)\n"), ("w2", "# Another tally.\n(foreign tally obj)\n")],
        opens: &["w1", "w2"],
        first: false,
        program: "(def (f x:tally) x)",
        error: "<source>:1:11: type tally of parameter x: tally is ambiguous: w1.tally and w2.tally are both visible; write one of them",
    },
    Case {
        name: "two_types_named_alike_in_full",
        sources: &[("w1", "# A tally.\n(foreign tally obj)\n"), ("w2", "# Another tally.\n(foreign tally obj)\n")],
        opens: &["w1", "w2"],
        first: false,
        program: "(def (f x:w1.tally) x)",
        error: "(f x:w1.tally) w1.tally",
    },
    case("a_foreign_type_and_an_alias_of_one_name", &[("w", "# A t.\n(foreign t obj)\n# Another t.\n(type t <z>)\n")], "lib/w.tn:4:7: type t is a foreign type of module lib.w"),
    case("trait_named_after_a_foreign_type", &[("w", "# A t.\n(foreign t obj)\n# An eg.\n(trait (t a) (m x:a) num)\n")], "lib/w.tn:4:9: trait t has the name of a type of module lib.w"),
    Case {
        name: "a_type_named_a_in_full",
        sources: &[("w", "# A type named a.\n(foreign a obj)\n")],
        opens: &[],
        first: false,
        program: "(import @qualified lib.w)\n(def (f x:w.a) x)",
        error: "(f x:w.a) w.a",
    },
    Case {
        name: "a_type_named_a_not_read_in",
        sources: &[("w", "# A type named a.\n(foreign a obj)\n")],
        opens: &[],
        first: false,
        program: "(def (f x:w.a) x)",
        error: "<source>:1:11: type w.a of parameter x: no module w; this program does not import lib.w: (import lib.w)",
    },
    case("foreign_params_twice", &[("w", "# A type.\n(foreign (w key key) obj)\n")], "lib/w.tn:2:17: w: the parameters of a type are distinct; found key twice"),
    case("declared_alias_params_twice", &[("w", "# A box.\n(type (box item item) <box: item>)\n")], "lib/w.tn:2:17: box: the parameters of a type are distinct; found item twice"),
    case("written_paren", &[("w", "# A type.\n(foreign @written \"[(_)]\" (w a) obj)\n")], "lib/w.tn:2:10: w: @written \"[(_)]\": ( is no part of a notation; it writes holes _, symbols and the delimiters [ ] { }"),
    case("opens_first", &[("w", "# A type.\n(foreign @written \"_[\" (w a) obj)\n")], "lib/w.tn:2:10: w: @written \"_[\": [ opens a notation, written first"),
    case("closes_last", &[("w", "# A type.\n(foreign @written \"[_]?\" (w a) obj)\n")], "lib/w.tn:2:10: w: @written \"[_]?\": ] closes a notation, written last"),
    case("no_part", &[("w", "# A type.\n(foreign @written \"(_)\" (w a) obj)\n")], "lib/w.tn:2:10: w: @written \"(_)\": ( is no part of a notation; it writes holes _, symbols and the delimiters [ ] { }"),
    case("side_by_side", &[("w", "# A type.\n(foreign @written \"[_ * - _]\" (w a b) obj)\n")], "lib/w.tn:2:10: w: @written \"[_ * - _]\": two runs of symbols stand side by side; write them as one"),
    case("alias_holes", &[("w", "# A pair.\n(type @written \"[_ ^ _]\" (pair a) <pair: a>)\n")], "lib/w.tn:2:7: pair: @written \"[_ ^ _]\": it has 2 holes _ for 1 type parameters, one hole each"),
    case("alias_shape", &[("w", "# A box.\n(type @written \"!_\" (box a) <box: a>)\n")], "lib/w.tn:2:7: box: @written \"!_\": a notation is closed, between [ ] or { } as in \"[_]\", or postfix, a hole and symbols as in \"_?\""),
    case("alias_twice", &[("w", "# A box.\n(type @written \"_%\" (box a) <box: a>)\n# A crate.\n(type @written \"_%\" (crate a) <crate: a>)\n")], "lib/w.tn:4:7: @written \"_%\" is declared on box and on crate: one type has it"),
    case("postfix_alike", &[("w", "# Maybe a value.\n(type @written \"_??\" (maybe a) <nothing | just: a>)\n")], "lib/w.tn:2:7: the notations \"_?\" of opt and \"_??\" of maybe start alike: ? is read where ?? is written"),
    case("closed_alike", &[("w", "# A type.\n(foreign @written \"{_ ?! _}\" (w a b) obj)\n")], "lib/w.tn:2:10: the notations \"_?\" of opt and \"{_ ?! _}\" of w start alike: ? is read where ?! is written"),
    Case {
        name: "many_type_variables",
        sources: &[("w", WIDE), ("s", "# The number of w.\n(extern (spread w:{a->b c->d e->f g->h i->j k->l m->n o->p q->r s->t u->v w->x y->z a1->b1}) num)\n")],
        opens: &[],
        first: false,
        program: "(import lib.s)\n(def (f w) (spread w))",
        error: "(f w:{a->b c->d e->f g->h i->j k->l m->n o->p q->r s->t u->v w->x y->z a1->b1}) num",
    },
    case("body_writes_its_notation", &[("w", "# A list of its own.\n(type @written \"_%\" (chain a) <end | link: (a, a%)>)\n")], "lib/w.tn:2:49: chain: the body of a type with a notation does not write it by \"_%\""),
    case(
        "alias_cycle",
        &[("w", "# One.\n(type one <a | b: two>)\n# Two.\n(type two <c | d: one>)\n\n# The first.\n(extern (first t:one) num)\n")],
        "lib/w.tn:4:19: one: its body names a type whose body names one",
    ),
    Case {
        name: "alias_ambiguous",
        sources: &[
            ("w1", "# A light.\n(type light <red | green>)\n"),
            ("w2", "# A light too.\n(type light <amber | blue>)\n"),
            ("w3", "# The first.\n(extern (first t:light) num)\n(import lib.w1)\n(import lib.w2)\n"),
        ],
        opens: &["w1", "w2"],
        first: false,
        program: "",
        error: "lib/w3.tn:2:18: first: light is ambiguous: w1.light and w2.light are both visible; write one of them, in t:light",
    },
    case(
        "trait_ambiguous",
        &[
            ("w1", "# An eg.\n(trait (eg a) (m x:a) num)\n"),
            ("w2", "# Another eg.\n(trait (eg a) (m x:a) num)\n"),
            ("w3", "# The first.\n(extern (first l:[a]) a where a: eg)\n(import lib.w1)\n(import lib.w2)\n"),
        ],
        "lib/w3.tn:2:34: first: eg is ambiguous: w1.eg and w2.eg are both visible; write one of them",
    ),
    Case {
        name: "alias_of_its_own_module_first",
        sources: &[
            ("w1", "# A light.\n(type light <red | green>)\n"),
            ("w3", "# A light of its own.\n(type light <amber | blue>)\n# The first.\n(extern (pick t:light) num)\n(import lib.w1)\n"),
        ],
        opens: &[],
        first: false,
        program: "(import lib.w3)\n(def (f x) (pick x))",
        error: "(f x:light) num",
    },
    Case {
        name: "alias_of_its_own_module_before_a_foreign_type",
        sources: &[
            ("w1", "# A tally.\n(foreign tally obj)\n"),
            ("w3", "# A tally of its own.\n(type tally <z>)\n# The first.\n(extern (pick t:tally) num)\n(import lib.w1)\n"),
        ],
        opens: &[],
        first: false,
        program: "(import lib.w3)\n(def (f x) (pick x))",
        error: "(f x:tally) num",
    },
    Case {
        name: "trait_of_its_own_module_first",
        sources: &[
            ("w1", "# An eg.\n(trait (eg a) (m x:a) num)\n"),
            ("w3", "(rust host)\n# An eg of its own.\n(trait @rust host::Eg (eg a) (n x:a) num)\n# The first.\n(extern (pick l:[a]) a where a: eg)\n(import lib.w1)\n"),
        ],
        opens: &[],
        first: false,
        program: "(import lib.w3)\n(def (f l) (pick l))",
        error: "(f l:[a]) a where a: eg",
    },
    case("rust_path_mark", &[("w", "# A cell.\n(foreign @rust m::Cell<$b> (cell a) obj)\n")], "lib/w.tn:2:10: cell: $b in its Rust path names no type parameter of cell"),
    case("option_path", &[("w", "# Maybe a value.\n(type @rust Vec (maybe a) <nothing | just: a>)\n")], "lib/w.tn:2:7: maybe: @rust on a type names Option or Result, which holds the values of a sum of two tags; found Vec"),
    case("option_twice", &[("w", "# Maybe a value.\n(type @rust Option (maybe a) <nothing | just: a>)\n")], "lib/w.tn:2:7: @rust Option is declared on opt and on maybe: one type has it"),
    case("result_twice", &[("w", "# A result.\n(type @rust Result (tried a e) <done: a | failed: e>)\n")], "lib/w.tn:2:7: @rust Result is declared on result and on tried: one type has it"),
    first("result_params", &[("w", "(import std.io)\n# A result.\n(type @rust Result (tried a) <done: a | failed: text>)\n")], "lib/w.tn:3:7: tried: @rust Result is on a type of two parameters naming two tags, one carrying the first and one the second, as in (tried a e) <ok: a | err: e>"),
    first("result_tags", &[("w", "# A result.\n(type @rust Result (tried a e) <done: a | failed: e | late>)\n")], "lib/w.tn:2:7: tried: @rust Result is on a type of two parameters naming two tags, one carrying the first and one the second, as in (tried a e) <ok: a | err: e>"),
    first("result_empty", &[("w", "# A result.\n(type @rust Result (tried a e) <done: a | failed>)\n")], "lib/w.tn:2:7: tried: @rust Result is on a type of two parameters naming two tags, one carrying the first and one the second, as in (tried a e) <ok: a | err: e>"),
    first("result_same", &[("w", "# A result.\n(type @rust Result (tried a e) <done: a | failed: a>)\n")], "lib/w.tn:2:7: tried: @rust Result is on a type of two parameters naming two tags, one carrying the first and one the second, as in (tried a e) <ok: a | err: e>"),
    first("result_carried", &[("w", "# A result.\n(type @rust Result (tried a e) <done: a | failed: (e, e)>)\n")], "lib/w.tn:2:7: tried: @rust Result is on a type of two parameters naming two tags, one carrying the first and one the second, as in (tried a e) <ok: a | err: e>"),
    first("option_params", &[("w", "# Two values.\n(type @rust Option (maybe a b) <nothing | just: (a, b)>)\n")], "lib/w.tn:2:7: maybe: @rust Option is on a type of one parameter naming two tags, one carrying the parameter and one nothing, as in (maybe a) <none | some: a>"),
    first("option_tags", &[("w", "# Three tags.\n(type @rust Option (maybe a) <nothing | just: a | both: (a, a)>)\n")], "lib/w.tn:2:7: maybe: @rust Option is on a type of one parameter naming two tags, one carrying the parameter and one nothing, as in (maybe a) <none | some: a>"),
    first("option_carried", &[("w", "# A pair or nothing.\n(type @rust Option (maybe a) <nothing | just: (a, a)>)\n")], "lib/w.tn:2:7: maybe: @rust Option is on a type of one parameter naming two tags, one carrying the parameter and one nothing, as in (maybe a) <none | some: a>"),
    first("option_recursive", &[("w", "# A chain.\n(type @rust Option (chain a) <end | link: (chain a)>)\n")], "lib/w.tn:2:7: chain: @rust Option is on a type of one parameter naming two tags, one carrying the parameter and one nothing, as in (chain a) <none | some: a>"),
    Case {
        name: "impl_method",
        sources: &[("w", "(import std.io)\n(rust host)\n# A w.\n(foreign w obj)\n(impl (show w) (extern @pure (show x:num) text))\n")],
        opens: &["w"],
        first: false,
        program: "",
        error: "lib/w.tn:5:16: (extern @pure (show x:num) text): the method show of (show w) is declared (show x:w) text",
    },
    Case {
        name: "impl_method_names",
        sources: &[("w", "(import std.io)\n(rust host)\n# A w.\n(foreign w obj)\n(impl (show w) (extern @pure (shown x:w) text))\n")],
        opens: &["w"],
        first: false,
        program: "",
        error: "lib/w.tn:5:31: shown is no method of show; its methods: show",
    },
    Case {
        name: "import_twice",
        sources: &[("w", LIGHTS), ("t", "(import lib.w)\n(import lib.w)\n# f.\n(extern @pure (f x:light y:lamp z:a) num where a: weighed)\n")],
        opens: &[],
        first: false,
        program: "(import lib.t)\n(def (f x y z) (t.f x y z))",
        error: "(f x:lib.w.light y:lib.w.lamp z:a) num where a: lib.w.weighed",
    },
    Case {
        name: "import_qualified_then_open",
        sources: &[("w", LIGHTS), ("t", "(import @qualified lib.w)\n(import lib.w)\n# f.\n(extern @pure (f x:light y:lamp z:a) num where a: weighed)\n")],
        opens: &[],
        first: false,
        program: "(import lib.t)\n(def (f x y z) (t.f x y z))",
        error: "(f x:lib.w.light y:lib.w.lamp z:a) num where a: lib.w.weighed",
    },
    Case {
        name: "import_open_then_qualified",
        sources: &[("w", LIGHTS), ("t", "(import lib.w)\n(import @qualified lib.w)\n(import lib.w)\n# f.\n(extern @pure (f x:light y:lamp z:a) num where a: weighed)\n")],
        opens: &[],
        first: false,
        program: "(import lib.t)\n(def (f x y z) (t.f x y z))",
        error: "(f x:lib.w.light y:lib.w.lamp z:a) num where a: lib.w.weighed",
    },
    Case {
        name: "import_twice_in_a_program_too",
        sources: &[("w", LIGHTS), ("t", "(import lib.w)\n(import lib.w)\n# f.\n(extern @pure (f x:light y:lamp z:a) num where a: weighed)\n")],
        opens: &[],
        first: false,
        program: "(import lib.t)\n(import lib.w)\n(import lib.w)\n(def (f x y z) (t.f x y z))",
        error: "(f x:light y:lamp z:a) num where a: weighed",
    },
    Case {
        name: "import_qualified_twice",
        sources: &[("w", LIGHTS), ("t", "(import @qualified lib.w)\n(import @qualified lib.w)\n# f.\n(extern @pure (f x:light y:lamp z:a) num where a: weighed)\n")],
        opens: &[],
        first: false,
        program: "",
        error: "lib/t.tn:4:51: f: unknown trait weighed",
    },
    Case {
        name: "opened_twice_by_the_host",
        sources: &[("w", LIGHTS)],
        opens: &["w", "w"],
        first: false,
        program: "(def (f x:light) x)",
        error: "(f x:light) light",
    },
    Case {
        name: "import_twice_in_a_message",
        sources: &[("t", "(import std.io)\n(import std.io)\n(rust host)\n# Plain.\n(trait (plain a) (m x:a) num)\n# f.\n(extern (f x:text y:a) text where a: plain)\n")],
        opens: &[],
        first: false,
        program: "",
        error: "lib/t.tn:7:1: (extern (lib.t.f x:text y:a) text where a: t.plain): trait lib.t.plain declares no Rust trait: write (trait @rust PATH (plain a) ...) in its source",
    },
    case("unclosed", &[("w", "# A w.\n(foreign w obj\n# A v.\n(foreign v obj)\n")], "lib/w.tn:2:1: unclosed form: (foreign w obj"),
    case("closed_twice", &[("v", "# A v.\n(foreign v obj)\n"), ("a.w", "# A w.\n(foreign w obj))\n")], "lib/a/w.tn:2:16: unexpected ): it closes no ("),
    Case {
        name: "closed_without_holes",
        sources: &[("w", "# A star.\n(foreign @written \"{*}\" star obj)\n# A plain one.\n(type @written \"{%}\" plain <plain>)\n")],
        opens: &[],
        first: false,
        program: "(def (f x:{*} y:{%}) 1)",
        error: "(f x:{*} y:{%}) num",
    },
];

/// Implementations of registered sources that do not fit their traits: a name, the items after
/// `METHODS`, the place and the error.
const METHOD_CASES: &[(&str, &str, &str, &str)] = &[
    ("parameter_type", "(impl (eq w) (extern @rust a::b @pure (== x:w y:num) num))", "6:14", "(extern @rust a::b @pure (== x:w y:num) num): the method == of (eq w) is declared (== x:w y:w) num"),
    ("parameter_count", "(impl (eq w) (extern @rust a::b @pure (== x:w) num))", "6:14", "(extern @rust a::b @pure (== x:w) num): the method == of (eq w) is declared (== x:w y:w) num"),
    ("parameter_type_unread", "(impl (eq w) (extern @rust a::b @pure (== x:w y:(num num)) num))", "6:49", "num has no type parameters; found (num num)"),
    ("result_type", "(impl (eq w) (extern @rust a::b @pure (== x:w y:w) text))", "6:14", "(extern @rust a::b @pure (== x:w y:w) text): the method == of (eq w) is declared (== x:w y:w) num"),
    ("no_result", "(impl (eq w) (extern @rust a::b @pure (== x:w y:w)))", "6:14", "(extern @rust a::b @pure (== x:w y:w)): the method == of (eq w) is declared (== x:w y:w) num"),
    ("several_arguments", "(impl (show w) (extern @pure (show x:w...) text))", "6:16", "(extern @pure (show x:w...) text): the method show of (show w) is declared (show x:w) text"),
    ("not_pure", "(impl (eq w) (extern @rust a::b (== x:w y:w) num))", "6:14", "(impl (eq w)): == is @pure in eq, and its extern is not"),
    ("second_of_two", "(impl (ord w)\n  # Before.\n  (extern @rust a::b @pure (< x:w y:w) num)\n  (extern @rust a::b @pure (<= x:w) num))", "9:3", "(extern @rust a::b @pure (<= x:w) num): the method <= of (ord w) is declared (<= x:w y:w) num"),
    ("missing", "(impl (ord w) (extern @rust a::b @pure (< x:w y:w) num))", "6:1", "(impl (ord w)) has no <=: write (def (<= x y) ...)"),
    ("extra", "(impl (eq w) (extern @rust a::b @pure (== x:w y:w) num) (extern @pure (same x:w) num))", "6:72", "same is no method of eq; its methods: =="),
    ("word_before", "(impl (eq w) junk 5 (extern @rust a::b @pure (== x:w y:w) num))", "6:14", "expected (def (METHOD PARAM ...) BODY) in (impl (eq w)), found junk"),
    ("word_between", "(impl (ord w)\n  (extern @rust a::b @pure (< x:w y:w) num)\n  @pure\n  (extern @rust a::b @pure (<= x:w y:w) num))", "8:3", "expected (def (METHOD PARAM ...) BODY) in (impl (ord w)), found @"),
    ("word_after", "(impl (eq w) (extern @rust a::b @pure (== x:w y:w) num) \"a (b\")", "6:57", "expected (def (METHOD PARAM ...) BODY) in (impl (eq w)), found \"a (b\""),
    ("word_among_defs", "(impl (eq w) (def (== x y) 1) [])", "6:31", "expected (def (METHOD PARAM ...) BODY) in (impl (eq w)), found ["),
    ("group_before", "(impl (eq w) (foo) (extern @rust a::b @pure (== x:w y:w) num))", "6:14", "expected (def (METHOD PARAM ...) BODY) in (impl (eq w)), found (foo)"),
    ("after_the_item", "(impl (eq w) (extern @rust a::b @pure (== x:w y:w) num)) 5", "6:58", "unexpected 5 after the pipeline"),
    ("extern_after_the_item", "(impl (eq w) (extern @rust a::b @pure (== x:w y:w) num)) (extern @rust a::b @pure (same x:w y:w) num)", "6:58", "unexpected ( after the pipeline"),
    ("attribute", "(impl (eq w) (extern @rust a::b @at @pure (== x:w y:w) num))", "6:33", "==: the extern of a method takes the attributes @prefix, @pure and @rust; found @at"),
    ("where_letter", "(impl (eq w) (extern @rust a::b @pure (== x:w y:w) num where b: eq))", "6:62", "b in where is no type variable of (extern @rust a::b @pure (== x:w y:w) num where b: eq)"),
    ("where_trait", "(impl (eq (v a)) (extern @rust a::b @pure (== x:(v a) y:(v a)) num where a: nosuch))\n# A v.\n(foreign (v a) obj)", "6:77", "unknown trait nosuch"),
    ("where_trait_declared_after", "(impl (eq (v a)) (extern @rust a::b @pure (== x:(v a) y:(v a)) num where a: weighed))\n# A v.\n(foreign (v a) obj)\n# Weighed.\n(trait (weighed a) (weigh x:a) num)", "6:77", "unknown trait weighed"),
    ("where_trait_without_rust", "# Weighed.\n(trait (weighed a) (weigh x:a) num)\n# A v.\n(foreign (v a) obj)\n(impl (eq (v a)) (extern @rust a::b @pure (== x:(v a) y:(v a)) num where a: weighed))", "10:18", "(extern @pure (lib.w.(eq (v a)).== x:(v a) y:(v a)) num where a: weighed): trait lib.w.weighed declares no Rust trait: write (trait @rust PATH (weighed a) ...) in its source"),
];

/// The items before those of a case of `METHOD_CASES`.
const METHODS: &str = "(import std.io)\n(import std.num)\n(rust host)\n# A w.\n(foreign w obj)\n";

#[test]
fn what_is_installed_is_asked_for_after_install() {
    let p = std::panic::catch_unwind(|| tenon_lang::installed().builtins().len()).unwrap_err();
    assert_eq!(p.downcast_ref::<&str>(), Some(&"no libraries are installed: call tenon_lang::install first"));
}

/// The error `e` with its position before it, where it has one.
fn shown(e: &tenon_lang::Error) -> String {
    match e.position() {
        Some(p) => format!("{p}: {}", e.message()),
        None => e.message().to_string(),
    }
}

/// The library of `c`, each source importing num after its items, which keeps the lines of its
/// errors.
fn library(c: &Case) -> Library {
    let mut l = Library::declared("lib");
    for (m, text) in c.sources {
        l.source(m, format!("{text}\n(import std.num)\n").leak(), "a test");
    }
    for m in c.opens {
        l.opens(m);
    }
    l
}

/// Installs std and the library of `c`; writes the error (`shown`), or the signature of `f` in its program,
/// after `INSTALL: `.
fn install(c: &Case) {
    let l = library(c);
    let libs = match c.first {
        true => vec![l, tenon_std::library()],
        false => vec![tenon_std::library(), l],
    };
    match tenon_lang::install(libs) {
        Ok(()) => {
            let mut p = tenon_lang::Program::new();
            let sig = p.read(c.program.to_string()).and_then(|_| p.finish()).map(|(c, _)| c.signature("f").unwrap_or_default());
            println!("INSTALL: {}", sig.unwrap_or_else(|e| shown(&e)));
        }
        Err(e) => println!("INSTALL: {}", shown(&e)),
    }
}

#[test]
fn install_reports_sources_that_do_not_fit() {
    if let Ok(name) = std::env::var(CASE) {
        install(CASES.iter().find(|c| c.name == name).expect("a case"));
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let mut wrong = Vec::new();
    for c in CASES {
        let out = std::process::Command::new(&exe).args(["install_reports_sources_that_do_not_fit", "--exact", "--nocapture", "--test-threads=1"]).env(CASE, c.name).output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let got = stdout.lines().find_map(|l| l.split_once("INSTALL: ").map(|(_, e)| e)).unwrap_or_default();
        if got != c.error {
            wrong.push(format!("{}:\n  want: {}\n  got:  {got}", c.name, c.error));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Runs this test binary again for the test `test` with `CASE` set to `name`: what it writes after
/// `INSTALL: `.
fn written_by(test: &str, name: &str) -> String {
    let out = std::process::Command::new(std::env::current_exe().unwrap()).args([test, "--exact", "--nocapture", "--test-threads=1"]).env(CASE, name).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout.lines().find_map(|l| l.split_once("INSTALL: ").map(|(_, e)| e.to_string())).unwrap_or_else(|| format!("{stdout}{}", String::from_utf8_lossy(&out.stderr)))
}

/// `install` reports them where every program opens the source, else the program that imports it,
/// used or not.
#[test]
fn methods_that_do_not_fit_their_trait_are_reported() {
    const TEST: &str = "methods_that_do_not_fit_their_trait_are_reported";
    if let Ok(name) = std::env::var(CASE) {
        let (name, opened) = name.split_once(' ').unwrap();
        let (_, items, ..) = METHOD_CASES.iter().find(|c| c.0 == name).expect("a case");
        let mut l = Library::declared("lib");
        l.source("w", format!("{METHODS}{items}\n").leak(), "a test");
        if opened == "opened" {
            l.opens("w");
        }
        if opened == "checked" {
            let r = tenon_lang::install(vec![tenon_std::library()]).and_then(|_| tenon_lang::check(&[l]));
            println!("INSTALL: {}", r.err().map_or_else(|| "fits".into(), |e| shown(&e)));
            return;
        }
        let r = tenon_lang::install(vec![tenon_std::library(), l]).and_then(|_| tenon_lang::Program::new().read("(import lib.w)\n1".to_string()).map(|_| ()));
        println!("INSTALL: {}", r.err().map_or_else(|| "fits".into(), |e| shown(&e)));
        return;
    }
    for (name, _, at, e) in METHOD_CASES {
        for how in ["opened", "checked", "imported"] {
            assert_eq!(written_by(TEST, &format!("{name} {how}")), format!("lib/w.tn:{at}: {e}"), "{name} {how}");
        }
    }
}

fn shown_w(_: i64) -> String {
    "w".into()
}

/// Of a library with code whose source every program opens, a release build reports it where a
/// program calls the method.
#[test]
fn a_method_with_code_that_does_not_fit_is_reported() {
    const TEST: &str = "a_method_with_code_that_does_not_fit_is_reported";
    const SOURCE: &str = "(import std.io)\n(import std.num)\n(rust install_errors)\n# A w.\n(type w <wa | wb>)\n(impl (show w) (extern @pure @rust install_errors::shown_w SIG))\n";
    let cases = [
        ("signature", "(show x:num) text", "(extern @pure @rust install_errors::shown_w (show x:num) text): the method show of (show w) is declared (show x:w) text"),
        ("code", "(show x:w) text", "(extern @pure (lib.w.(show w).show x:w) text): install_errors::shown_w (fn(i64) -> alloc::string::String) takes a word as parameter 1"),
    ];
    if let Ok(name) = std::env::var(CASE) {
        let (_, sig, _) = cases.iter().find(|c| c.0 == name).expect("a case");
        let mut l = Library::new("lib");
        l.source("w", SOURCE.replace("SIG", sig).leak(), "a test").opens("w");
        l.typed("w.(show w).show", tenon_lang::typed!(shown_w));
        let r = tenon_lang::install(vec![tenon_std::library(), l]).and_then(|_| tenon_lang::run("(print wa)", &tenon_lang::Options::default()).map(|_| ()));
        println!("INSTALL: {}", r.err().map_or_else(|| "fits".into(), |e| shown(&e)));
        return;
    }
    for (name, _, e) in cases {
        assert_eq!(written_by(TEST, name), format!("lib/w.tn:6:16: {e}"), "{name}");
    }
}

/// Of a library with code whose source no program opens, a debug build reports it at `install`, a release build
/// where a program imports the source, at its place; `check` reports it in both. One that says something for
/// every program is read at the start in both.
#[test]
fn a_source_no_program_opens_that_does_not_fit_is_reported() {
    const TEST: &str = "a_source_no_program_opens_that_does_not_fit_is_reported";
    let cases = [
        ("type", "# f.\n(extern @pure (shown_w n:nosuch.t) text)\n", "lib/w.tn:5:26: shown_w: unknown type nosuch.t; known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 text, X?, [X], (A, B) and A->B, in n:nosuch.t"),
        ("code", "# f.\n(extern @pure (shown_w n:text) text)\n", "lib/w.tn:5:1: (extern @pure (lib.w.shown_w n:text) text): install_errors::shown_w (fn(i64) -> alloc::string::String) takes a word as parameter 1"),
        ("none", "", "library lib: the code of lib.w.shown_w is registered, and its sources declare no extern lib.w.shown_w"),
        ("import", "(import lib.nosuch)\n# f.\n(extern @pure (shown_w n:num) text)\n", "lib/w.tn:4:9: import lib.nosuch: no source is registered as lib.nosuch; a registered source imports only registered sources"),
        ("notation", "# R.\n(foreign @written \"[_]\" (row a) obj)\n# f.\n(extern @pure (shown_w n:num) text)\n", "library lib: the foreign type lib.w.row has no Rust type: register it (Library::foreign)"),
        ("fits", "# f.\n(extern @pure (shown_w n:num) text)\n", "fits"),
    ];
    if let Ok(name) = std::env::var(CASE) {
        let (name, how) = name.split_once(' ').unwrap();
        let (_, items, _) = cases.iter().find(|c| c.0 == name).expect("a case");
        let mut l = Library::new("lib");
        l.source("w", format!("(import std.num)\n(import std.io)\n(rust install_errors)\n{items}").leak(), "a test");
        l.typed("w.shown_w", tenon_lang::typed!(shown_w));
        let run = |p: &str| tenon_lang::run(p.to_string(), &tenon_lang::Options::default()).map(|_| ());
        let r = match how {
            "checked" => tenon_lang::install(vec![tenon_std::library()]).and_then(|_| tenon_lang::check(&[l])),
            _ => {
                let installed = tenon_lang::install(vec![tenon_std::library(), l]);
                let at_start = cfg!(debug_assertions) || name == "notation";
                assert_eq!(installed.is_err(), at_start && name != "fits", "{installed:?}");
                installed.and_then(|_| run("1")).and_then(|_| run("(import lib.w)\n1"))
            }
        };
        println!("INSTALL: {}", r.err().map_or_else(|| "fits".into(), |e| shown(&e)));
        return;
    }
    for (name, _, e) in cases {
        assert_eq!(written_by(TEST, &format!("{name} checked")), e, "{name} checked");
        // An error with no place of its own is at the import.
        let place = if cfg!(debug_assertions) || name != "none" { "" } else { "<source>:1:9: " };
        assert_eq!(written_by(TEST, &format!("{name} installed")), format!("{place}{e}"), "{name} installed");
    }
}

/// `check` reports the libraries `install` reports, by the same errors.
#[test]
fn check_reports_what_install_does() {
    const TEST: &str = "check_reports_what_install_does";
    if let Ok(name) = std::env::var(CASE) {
        let c = CASES.iter().find(|c| c.name == name).expect("a case");
        let r = tenon_lang::install(vec![tenon_std::library()]).and_then(|_| tenon_lang::check(&[library(c)]));
        println!("INSTALL: {}", r.err().map_or_else(|| "fits".into(), |e| shown(&e)));
        return;
    }
    for c in CASES.iter().filter(|c| !c.first) {
        let e = if c.program.is_empty() || c.error.starts_with("lib/") { c.error } else { "fits" };
        assert_eq!(written_by(TEST, c.name), e, "{}", c.name);
    }
}
