//! Each row of the tables of the design, and its examples, as constraints.

use super::*;

/// Constraints written with types as text, a name of one letter an unknown.
struct Problem {
    vars: Vec<Sym>,
    cs: Vec<C>,
}

impl Problem {
    fn new() -> Problem {
        crate::tests::install();
        Problem { vars: Vec::new(), cs: Vec::new() }
    }

    fn t(&mut self, s: &str) -> Ty {
        ty(s, &mut self.vars)
    }

    fn equal(&mut self, a: &str, b: &str) -> &mut Self {
        let c = C::Equal(self.t(a), self.t(b));
        self.add(c)
    }

    fn put(&mut self, a: &str, b: &str) -> &mut Self {
        let c = C::Put(self.t(a), self.t(b));
        self.add(c)
    }

    fn give(&mut self, a: &str, b: &str) -> &mut Self {
        let c = C::Give(self.t(a), self.t(b), false, true);
        self.add(c)
    }

    /// `give` of anything but a name alone, to a function type whose result is declared a type variable.
    fn give_call(&mut self, a: &str, b: &str) -> &mut Self {
        let c = C::Give(self.t(a), self.t(b), true, false);
        self.add(c)
    }

    /// `give` to a function type whose result is declared a type variable.
    fn give_any(&mut self, a: &str, b: &str) -> &mut Self {
        let c = C::Give(self.t(a), self.t(b), true, true);
        self.add(c)
    }

    fn join(&mut self, from: &str, step: &str, out: &str) -> &mut Self {
        self.join_to(from, step, false, out)
    }

    /// `join` to a step whose parameter is declared a type variable.
    fn join_any(&mut self, from: &str, step: &str, out: &str) -> &mut Self {
        self.join_to(from, step, true, out)
    }

    fn join_to(&mut self, from: &str, step: &str, equal: bool, out: &str) -> &mut Self {
        let step = self.t(step);
        let (p, r) = step.one_param().expect("a step");
        let c = C::Join { from: self.t(from), readers: vec![(p.clone(), equal)], gives: r.clone(), out: self.t(out) };
        self.add(c)
    }

    fn add(&mut self, c: C) -> &mut Self {
        self.cs.push(c);
        self
    }

    /// The types of the unknowns named in `names`, then what each constraint was decided as; or
    /// the faults.
    fn solved(&self, names: &str) -> String {
        self.solved_with(&FLOW, names)
    }

    fn solved_with(&self, defs: &Defs, names: &str) -> String {
        self.solved_by(defs, names, &mut (1..))
    }

    /// `solved_with`, the constraints added in the order of `keys`, also their places in the text.
    fn solved_by(&self, defs: &Defs, names: &str, keys: &mut dyn Iterator<Item = u32>) -> String {
        let mut s = Solver::new(defs.roles());
        let mut key = || keys.next().expect("a key");
        let mut run = Run { defs, vars: BTreeMap::new(), added: BTreeMap::new(), key: &mut key, places: None };
        if let Err(es) = run.solve(&mut s, &self.cs) {
            return es.iter().map(|e| format!("error: {}", fault(&s, e))).collect::<Vec<_>>().join("; ");
        }
        let found = run.found(&s, self.vars.len() as u32);
        let by: Vec<&str> = found.by.values().map(String::as_str).collect();
        let mut w = s.written(0);
        let types: Vec<String> = names.split_whitespace().map(|n| {
            let k = self.vars.iter().position(|v| v.as_str() == n).expect("a name of the problem") as u32;
            format!("{n}:{}", w.ty(run.vars[&k]))
        }).collect();
        format!("{} | {}", types.join(" "), by.join(", "))
    }
}

macro_rules! row {
    ($name:ident, $p:ident, $make:expr, $names:expr, $want:expr) => {
        #[test]
        fn $name() {
            let mut $p = Problem::new();
            $make;
            assert_eq!($p.solved($names), $want);
        }
    };
}

// What can be decided at once.
row!(equal, p, p.equal("(x, num)", "(text, y)"), "x y", "x:text y:num | =");
row!(differ, p, p.equal("(x, num)", "(text, text)"), "", "error: (a, num) is not (text, text)");
row!(infinite, p, p.equal("x", "[x]"), "", "error: a is not [a]");
row!(put_same_constructor, p, p.put("[num]", "[x]"), "x", "x:num | =");
row!(put_no_convert_inside, p, p.put("[num]", "[num?]"), "", "error: [num] is not [num?]");
row!(put_convert, p, p.put("num", "num?").put("num", "[x]"), "x", "x:num | some, one");
row!(put_none, p, p.put("num", "text"), "", "error: num goes to no text");
row!(put_function, p, p.put("num->num", "num->text"), "", "error: num->num is not num->text");
row!(put_constructor_tells, p, p.put("x", "y?").put("x", "[num]").equal("x", "[z]"), "y z", "y:[num] z:num | some, =, =");
row!(join_apply, p, p.join("num", "num->text", "u"), "u", "u:text | apply =");
row!(join_map, p, p.join("[num]", "num->num", "u"), "u", "u:[num] | map =");
row!(join_each, p, p.join("[num]", "num->[num]", "u"), "u", "u:[num] | each =");
row!(join_whole_list, p, p.join("[num]", "[num]->[num]", "u"), "u", "u:[num] | apply =");
row!(join_converts, p, p.join("num", "[num]->num", "u").join("[num]", "num?->num", "v"), "u v", "u:num v:[num] | apply one, map some");
row!(join_none, p, p.join("num?", "num->num", "u"), "", "error: nothing hands num? to num");
row!(join_poly, p, p.join_any("num", "a->a", "u"), "u", "u:num | apply =");
row!(join_poly_list, p, p.join_any("[num]", "a->a", "u"), "", "error: [num] by 2 junctions");
row!(join_filter, p, p.join("[num]", "[a]->[a]", "u"), "u", "u:[num] | apply =");
row!(give_one, p, p.give_any("num->num", "a->b"), "a b", "a:num b:num | =");
row!(give_constant, p, p.give("num", "num->[num]"), "", " | constant one");
row!(give_constant_equal, p, p.give_any("num", "num->b").equal("b", "[c]"), "", "error: num is not [a]");
row!(give_other_function, p, p.give("num->num", "num->(num->num)"), "", "error: num->num is not num->(num->num)");
row!(give_tupled, p, p.give_any("num->num->num", "a->b").equal("a", "(num, num)"), "b", "b:num | tupled, =");
row!(give_curried, p, p.give_any("num->num->num", "a->b").equal("a", "num"), "b", "b:num->num | curried, =");
row!(give_several, p, p.give("num->num->num", "num->num->num").give("num", "num->num->num"), "", "error: num goes to no num->num->num");
// `R` is no function, so the parameters can only come as their tuple.
row!(give_result_tells, p, p.give("num->num->num", "x->num"), "x", "x:(num, num) | tupled");
// The result of the step not told yet: `each` is still possible.
row!(join_waits_for_result, p, p.join("[num]", "num->r", "u").put("num?", "r").equal("r", "[q]?"), "u", "error: num? is not [a]?");
row!(join_result_told_later, p, p.join("[num]", "num->r", "u").equal("r", "[text]"), "u", "u:[text] | each =, =");
row!(only_one_junction_tells, p, p.join("x?", "num?->num", "u"), "x u", "x:num u:num | apply =");
// Of the type of the step but for what nothing tells: it is that type.
row!(known_but_for_parts, p, p.join("[x]", "[num]->num", "u"), "x u", "x:num u:num | apply =");
row!(several_junctions_do_not, p, p.join("[[num]]", "[x]->num", "u"), "", "error: [[num]] by 2 junctions");
// What the junction hands on is a tuple or the first parameter: only `map` leaves an answer.
row!(junction_for_the_place, p, p.give("num->num->num", "a->b").join_any("[(num, num)]", "a->b", "u"), "a b u", "a:(num, num) b:num u:[num] | tupled, map =");
row!(tuple_before_first, p, p.give_any("x->y->num", "(num, num)->b"), "b", "b:num | tupled");
row!(function_known_in_part, p, p.join("x->y", "(num->num)->num", "u"), "x y", "x:num y:num | apply =");

// What is stuck (`Rank`).
row!(stuck_put, p, p.put("x", "num"), "x", "x:num | =");
row!(stuck_join, p, p.join("x", "num->num", "u").join("u", "num->text", "v"), "x u v", "x:num u:num v:text | apply =, apply =");
// What a step gives is not asked for by the next one before it is known.
row!(stuck_in_turn, p, p.join("x", "num->num", "u").join("u", "[num]->text", "v"), "x u v", "x:num u:num v:text | apply =, apply one");
// (def (h p:num->_ l:[num]) l |> p |> ...): `map` while `r` may be anything, `each` for a list.
row!(result_told_later, p, p.join("[num]", "num->r", "u").put("u", "[text]"), "r", "r:text | map =, =");
row!(result_told_too_late, p, p.join("[num]", "num->r", "u").put("u", "[[num]]"), "", "error: [num] told too late");
row!(stuck_give, p, p.give("x", "num->num"), "x", "x:num->num | =");
row!(stuck_place, p, p.put("num", "x"), "x", "x:num | =");
row!(stuck_both, p, p.put("x", "y"), "x y", "x:a y:a | =");
row!(stuck_join_both, p, p.join("x", "y->r", "u"), "x y r u", "x:a y:a r:a u:a | apply =");
row!(stuck_step, p, p.join("num", "x->r", "u"), "x u", "x:num u:a | apply =");
row!(stuck_step_list, p, p.join("[num]", "x->r", "u"), "", "error: [num] by 2 junctions");
row!(stuck_result, p, p.join("[num]", "num->r", "u"), "u", "u:[a] | map =");
row!(wanted_before_given, p, p.put("num", "x").put("x", "num?"), "x", "x:num? | some, =");
row!(uses_differ, p, p.put("x", "num").put("x", "num?"), "", "error: used as num and num?");
row!(uses_agree_in_part, p, p.put("x", "[y]").put("x", "[num]"), "x", "x:[num] | =, =");
row!(given_differ, p, p.put("num", "x").put("text", "x"), "", "error: used as num and text");

// Section 4.
// (def (ap f x) (f x))  (ap add 1)
row!(s4_1, p, p.give_any("num->num->num", "a->b").equal("num", "a"), "b", "b:num->num | curried, =");
// (def (ap f x) (f x)): x goes to the parameter of f
row!(s4_2, p, p.equal("f", "p->r").give("x", "p"), "f x", "f:a->b x:a | =, =");
// (s2 1 (some 1)) and (s2 (some 1) 1)
row!(s4_3, p, p.equal("num", "a").equal("num?", "a"), "", "error: num? is not num");
// (def (f x) (ap add x))
row!(s4_4, p, p.give_any("num->num->num", "a->b").equal("x", "a"), "", "error: write the type of the value given");
// (def (f x) (ap add x) + (inc x))
row!(s4_4_told, p, p.give_any("num->num->num", "a->b").equal("x", "a").put("x", "num"), "b", "b:num->num | curried, =, =");
// (tk (ap g (if 1 (mk 2) (mk 3) 1)))
row!(
    s4_4_if,
    p,
    p.give_any("num->num", "a->b").give_any("num->num", "a->b").equal("num", "a").give_any("num->num->num", "c->d").equal("b", "c").give("d", "num->num"),
    "b d",
    "b:num d:num->num | =, =, =, curried, =, ="
);
// (if c mk (mk 2) x)
row!(s4_10, p, p.give_any("num->(num->num)", "a->b").give_any("num->num", "a->b"), "", "error: num->num is not num->(num->num)");
// (def (f x) (tk (kk x)))
row!(s4_11, p, p.equal("x", "g").give("g", "num->num"), "x", "x:num->num | =, =");
// (def (keep p x) (if (p x) 1 0 x))
row!(s4_11_call, p, p.equal("p", "q->r").give("x", "q").give_call("r", "a->num").equal("x", "a"), "p x", "p:a->num x:a | =, =, constant =, =");
// (def (f x) (tk (kk x)) + (x 1))
row!(s4_11_told, p, p.equal("x", "g").give_call("g", "num->num").equal("x", "num->r"), "x", "x:num->num | =, =, =");
// (def (f p x) (ap (p x) 1) |> tk)
row!(s4_11_function, p, p.give_call("r", "num->b").join("b", "(num->num)->num", "u"), "", "error: num->num told too late");
// (def (f p) (list.one 1) |> p)
row!(s4_13, p, p.equal("p", "q->r").join("[num]", "q->r", "u"), "", "error: [num] by 2 junctions");
// (def (f g) g |> inc)
row!(s4_13_other, p, p.join("g", "num->num", "u"), "g", "g:num | apply =");
// (def (f l) l |> (index 0) |> (else 0))
row!(first_of, p, p.join("l", "[a]->a?", "u").equal("num", "d").join("u", "d?->d", "v"), "l v", "l:[num] v:num | apply =, =, apply =");
// (def (f r) t = r |> t = 3 |> (takes_opt t))
row!(s4_9_first, p, p.equal("r", "t").put("num", "t").put("t", "num?"), "t", "t:num? | =, some, =");
// (def (f r) t = 3 |> t = r |> (takes_opt t))
row!(s4_9_second, p, p.equal("num", "t").put("r", "t").put("t", "num?"), "t r", "t:num r:num | =, =, some");
// 3 |> f |> ...: the value goes as it is where the parameter is a type variable
row!(declared_takes_as_is, p, p.join_any("num", "a->a", "u").join("u", "[num]->num", "v"), "u", "u:num | apply =, apply one");

/// `5 |> (f inc)` in the body of a function whose parameter `f` has no type.
fn f_inc(p: &mut Problem, untold: Untold) {
    let (q, value) = (p.t("q"), vec![C::Join { from: p.t("num"), readers: vec![(p.t("num"), false)], gives: p.t("num"), out: p.t("v") }, C::Put(p.t("v"), p.t("q"))]);
    let function = vec![C::Give(p.t("num->num"), p.t("q"), false, true)];
    p.add(C::Read { on: q, untold, value, function });
}

#[test]
fn s4_5() {
    let p = &mut Problem::new();
    f_inc(p, Untold::Error);
    assert_eq!(p.solved(""), "error: write the type of the place");
    p.put("q->r", "(num->num)->num");
    assert_eq!(p.solved("q"), "q:num->num | read(told), =, =");
}

#[test]
fn s4_5_value() {
    let p = &mut Problem::new();
    p.put("q->r", "num?->num");
    f_inc(p, Untold::Error);
    assert_eq!(p.solved("q v"), "q:num? v:num | =, read(told), apply =, some");
}

/// `(ap (add3 1) ...)` with a tuple, a list of tuples, a number and nothing told.
#[test]
fn lacks_several() {
    for (given, want) in [
        ("(num, num)", "read(step), ="),
        ("[(num, num)]", "read(step), ="),
        ("num", "read(function), ="),
        ("text", "read(step), ="),
        ("x", "error: write the type of the value given"),
    ] {
        let p = &mut Problem::new();
        let c = C::Lacks { lacks: vec![p.t("num"), p.t("num")], gives: p.t("num"), to: p.t("a->b"), step: Vec::new(), function: Vec::new() };
        p.add(c).equal("a", given);
        let got = p.solved("");
        assert_eq!(got.strip_prefix(" | ").unwrap_or(&got), want, "{given}");
    }
}

/// `l |> (hd + inc)`: one junction for both readers, each with a `@convert` of its own.
#[test]
fn several_readers() {
    for (from, readers, want) in [
        ("[num]", ["[num]", "num"], "[num] | map one ="),
        ("num", ["[num]", "num"], "num | apply one ="),
        ("[num]", ["num?", "num"], "[num] | map some ="),
        ("[num]", ["[num]", "[num]"], "num | apply = ="),
        ("num?", ["[num]", "num"], "error: nothing hands num? to [num] and num"),
        ("x", ["[num]", "num"], "error: used as [num] and num"),
    ] {
        let p = &mut Problem::new();
        let c = C::Join { from: p.t(from), readers: readers.iter().map(|r| (p.t(r), false)).collect(), gives: p.t("num"), out: p.t("u") };
        p.add(c);
        let got = p.solved("u");
        assert_eq!(got.strip_prefix("u:").unwrap_or(&got), want, "{from} {readers:?}");
    }
}

/// Two functions that call each other, each handing its parameter to the other.
#[test]
fn cycle() {
    let p = &mut Problem::new();
    p.join("x", "y->s", "r").join("y", "x->r", "s");
    assert_eq!(p.solved("x y r s"), "x:a y:a r:a s:a | apply =, apply =");
}

#[test]
fn ambiguous_convert() {
    const TWO: Defs = Defs { junctions: &[], converts: &[("a1", "num", "[text]"), ("one", "a", "[a]")] };
    let p = &mut Problem::new();
    p.put("num", "[x]");
    assert_eq!(p.solved_with(&TWO, ""), "error: num to [a] several ways");
    p.equal("x", "num");
    assert_eq!(p.solved_with(&TWO, ""), " | one, =");
}

#[test]
fn sums_written_out() {
    let p = &mut Problem::new();
    p.equal("x", "(y->num)?").equal("y", "[(z, text)]").equal("z", "num?");
    assert_eq!(p.solved("x"), "x:([(num?, text)]->num)? | =, =, =");
}

impl Problem {
    fn field(&mut self, of: &str, owners: usize, has: &str) -> &mut Self {
        let c = C::Field { of: self.t(of), owners, types: has.split(' ').map(|t| self.t(t)).collect() };
        self.add(c)
    }

    /// `solved_with` is `want`, or starts with it, whatever the order of the constraints, those that a
    /// reading adds after or before the others.
    fn in_every_order(&mut self, defs: &Defs, names: &str, want: &str) {
        let all = self.cs.clone();
        for order in 0..(1..=all.len()).product() {
            let (mut left, mut k) = (all.clone(), order);
            self.cs = (1..=all.len()).rev().map(|n| {
                let c = left.remove(k % n);
                k /= n;
                c
            }).collect();
            for found in [self.solved_with(defs, names), self.solved_by(defs, names, &mut (0..1000).rev())] {
                assert!(found.starts_with(want), "{:?}: {found}", self.cs);
            }
        }
    }
}

/// `l |> (.a = x) |> .b`, the type of what `l` holds told in any order: `text` has only the first of the
/// fields and goes to the second through a `@convert`.
#[test]
fn field_of_what_is_handed_on() {
    const MAP: Defs = Defs { junctions: &[("map", "[a]", "a->b", "[b]")], converts: &[("one", "a", "[a]")] };
    let p = &mut Problem::new();
    p.join("[num]", "num->text", "i").join("i", "j->j", "l").join("l", "m->n", "o").field("j", 5, "k").field("m", 1, "n");
    p.in_every_order(&MAP, "j m o", "j:text m:[text] o:[num] |");
}

/// What a field holds goes on through a step and then where a function is taken: that of one type is a
/// function, that of another is not.
#[test]
fn field_then_a_function_taken() {
    let p = &mut Problem::new();
    p.join("b", "g->h", "i").field("g", 2, "h").join_any("i", "j->j", "k");
    let c = C::Give(p.t("k"), p.t("num->num"), false, false);
    p.add(c).in_every_order(&FLOW, "", "error: write the type that has the field");
}

/// A value of one type that may have the field goes to what has it, where the use of the field tells another.
#[test]
fn value_where_a_field_tells_another_type() {
    let p = &mut Problem::new();
    p.field("e", 3, "f g").put("f", "text");
    let c = C::Read { on: p.t("f"), untold: Untold::Error, value: vec![C::Put(p.t("text"), p.t("e"))], function: Vec::new() };
    p.add(c).in_every_order(&FLOW, "e f g", "e:[text] f:text g:text |");
}

/// Such a value does where nothing tells more: it goes as it is.
#[test]
fn value_where_a_field_is_read() {
    let p = &mut Problem::new();
    p.field("e", 0, "f").put("num", "e");
    p.in_every_order(&FLOW, "e f", "e:num f:num |");
}
