//! Many constraints: the work grows with their number, and deep types take no deep stack.

use super::*;

/// The number of constraints: `SOLVE_SIZE`, for a measure.
fn size() -> usize {
    std::env::var("SOLVE_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(10_000)
}

/// Solves what `add` adds for `n` steps and looks at no constraint more than `looks` times on
/// average.
fn linear(name: &str, looks: usize, add: impl Fn(&mut Solver, usize)) -> Solver {
    crate::tests::install();
    let n = size();
    let mut s = Solver::new(FLOW.roles());
    let t = std::time::Instant::now();
    add(&mut s, n);
    let added = t.elapsed();
    s.solve(&mut |s: &mut Solver, id: Id, _: Reading| assert!(matches!(s.asks(id), Kind::Field(_)), "no reading")).unwrap_or_else(|e| panic!("{:?}", fault(&s, &e[0])));
    eprintln!("{name}: {n} steps added in {added:?}, solved in {:?}, {} looks at {} constraints", t.elapsed() - added, s.looks, s.all.len());
    assert!(s.looks <= looks * s.all.len(), "{name}: {} looks at {} constraints", s.looks, s.all.len());
    s
}

fn of(s: &mut Solver, t: &str) -> T {
    let t = ty(t, &mut Vec::new());
    s.types.of(&t, &mut |types, _| types.unknown())
}

/// A pipeline of `n` steps from a value of type `from`, its places in the text given by `at`; the
/// types of each step are those `step` makes.
fn pipeline(s: &mut Solver, n: usize, from: T, at: impl Fn(usize) -> usize, step: impl Fn(&mut Solver, usize) -> (Reader, T)) -> T {
    let mut v = from;
    for i in 0..n {
        let ((reader, gives), out) = (step(s, i), s.types.unknown());
        let fills = s.types.unknown();
        s.join(at(i) as u64, v, &[reader], gives, fills, out);
        v = out;
    }
    v
}

fn inc(s: &mut Solver, _: usize) -> (Reader, T) {
    (Reader { takes: of(s, "num"), equal: false }, of(s, "num"))
}

fn same(s: &mut Solver, _: usize) -> (Reader, T) {
    let t = s.types.unknown();
    (Reader { takes: t, equal: true }, t)
}

#[test]
fn pipeline_of_known_type() {
    linear("known", 3, |s, n| {
        let from = of(s, "[num]");
        pipeline(s, n, from, |i| i, inc);
    });
}

#[test]
fn pipeline_from_its_end() {
    linear("from its end", 3, |s, n| {
        let from = of(s, "num");
        pipeline(s, n, from, |i| n - i, inc);
    });
}

#[test]
fn pipeline_of_unknown_type() {
    let s = linear("unknown", 3, |s, n| {
        let from = s.types.unknown();
        pipeline(s, n, from, |i| i, inc);
    });
    assert_eq!(s.written(0).ty(T(0)).to_string(), "num");
}

/// Steps that give the type they take, told by the last one.
#[test]
fn pipeline_told_by_its_end() {
    let s = linear("told by its end", 3, |s, n| {
        let from = s.types.unknown();
        let end = pipeline(s, n, from, |i| i, same);
        let to = of(s, "num");
        s.put(n as u64, end, to);
    });
    assert_eq!(s.written(0).ty(T(0)).to_string(), "num");
}

/// Each step a parameter without a type, called on the value before.
#[test]
fn pipeline_of_parameters() {
    linear("parameters", 4, |s, n| {
        let from = of(s, "num");
        pipeline(s, n, from, |i| i, |s, _| (Reader { takes: s.types.unknown(), equal: false }, s.types.unknown()));
    });
}

#[test]
fn many_groups() {
    linear("groups", 3, |s, n| {
        for i in 0..n / 4 {
            let from = s.types.unknown();
            pipeline(s, 4, from, |k| 4 * i + k, inc);
        }
    });
}

/// One unknown type wanted at every place.
#[test]
fn one_type_at_many_places() {
    linear("one type", 3, |s, n| {
        let (x, num) = (s.types.unknown(), of(s, "num"));
        for i in 0..n {
            if i % 2 == 0 { s.put(i as u64, x, num) } else { s.put(i as u64, num, x) };
        }
    });
}

/// A value of type `of` has a field that the types at `types` in `FIELDS` have, of the type given.
fn field(s: &mut Solver, at: usize, of: T, types: usize) -> T {
    let (owners, holds) = (owners(types), s.types.unknown());
    let one = s.types.one_of(&owners.iter().map(|o| o.ty.clone()).collect());
    s.put(at as u64, of, one);
    s.field(at as u64, one, &owners, &[holds]);
    holds
}

/// A field read of one value again and again, its type told after all of them, or before.
#[test]
fn one_value_with_many_fields() {
    for at in [10_000_000, 0] {
        let s = linear("fields of one value", 5, |s, n| {
            let (x, text) = (s.types.unknown(), of(s, "text"));
            for i in 1..=n {
                field(s, i, x, 0);
            }
            s.put(at, x, text);
        });
        assert_eq!(s.written(0).ty(T(0)).to_string(), "text");
    }
}

/// The uses of the fields tell the types of as many values.
#[test]
fn fields_told_by_their_uses() {
    let s = linear("fields told by uses", 5, |s, n| {
        let x = s.types.unknown();
        for i in 0..n {
            let x = if i == 0 { x } else { s.types.unknown() };
            let (holds, to) = (field(s, 2 * i, x, 5), of(s, "text"));
            s.put((2 * i + 1) as u64, holds, to);
        }
    });
    assert_eq!(s.written(0).ty(T(0)).to_string(), "num");
}

/// `x |> (.f = V) |> (.f = V) ...`, told by what its end goes to.
#[test]
fn pipeline_of_changes() {
    let s = linear("changes", 8, |s, n| {
        let from = s.types.unknown();
        let end = pipeline(s, n, from, |i| 2 * i, |s, i| {
            let owners = owners(0);
            let (one, holds) = (s.types.one_of(&owners.iter().map(|o| o.ty.clone()).collect()), s.types.unknown());
            s.field((2 * i + 1) as u64, one, &owners, &[holds]);
            (Reader { takes: one, equal: false }, one)
        });
        let to = of(s, "num");
        s.put(2 * n as u64, end, to);
    });
    assert_eq!(s.written(0).ty(T(0)).to_string(), "num");
}

/// `x |> list.one |> list.one ...`, then the type of its end against one as deep.
#[test]
fn deep_types() {
    let n = size().min(100_000);
    let s = linear("deep", 4, |s, _| {
        let (num, list) = (of(s, "num"), of(s, "[num]"));
        let head = s.types.head(list).cloned().expect("a list");
        let list = |s: &mut Solver, i: usize| {
            let mut t = s.types.unknown();
            s.equal(i as u64, t, num);
            for _ in 0..n {
                t = s.types.made(head.clone(), &[t]);
            }
            t
        };
        let (a, b) = (list(s, 1), list(s, 2));
        s.equal(0, a, b);
        s.put(3, a, b);
    });
    let last = T(s.types.len() as u32 - 1);
    let t = s.written(0).ty(last);
    assert!(!t.has_vars());
}

/// Types that hold one type twice, again and again, are as large as 2^n written out.
#[test]
fn shared_types() {
    linear("shared", 4, |s, _| {
        let pairs = |s: &mut Solver| {
            let mut t = s.types.unknown();
            for _ in 0..60 {
                t = s.types.tuple(&[t, t]);
            }
            t
        };
        let (a, b) = (pairs(s), pairs(s));
        s.equal(0, a, b);
        s.put(1, b, a);
    });
}

/// Types as deep that differ only in what is innermost, which a trial tells without a walk of each
/// level; one that holds an error fits both.
#[test]
fn deep_types_that_differ_inside() {
    let mut s = Solver::new(FLOW.roles());
    let mut levels = vec![[of(&mut s, "num"), of(&mut s, "num"), of(&mut s, "text")]];
    for i in 0..size().min(4000) {
        levels.push(levels[i].map(|t| s.types.tuple(&[t, t])));
    }
    let fits = |s: &mut Solver, a, b| s.types.trial(|types| types.unify(a, b).is_ok());
    for [a, b, c] in levels.into_iter().rev() {
        assert!(fits(&mut s, a, b) && !fits(&mut s, a, c));
    }
    let mut ends = [s.types.made(super::super::Head::Wrong, &[]), of(&mut s, "num"), of(&mut s, "text")];
    for _ in 0..200 {
        ends = ends.map(|t| s.types.tuple(&[t]));
    }
    assert!(fits(&mut s, ends[0], ends[1]) && fits(&mut s, ends[2], ends[0]) && !fits(&mut s, ends[1], ends[2]));
}

/// The functions `(x:num) num` and `(x:text) text` of one name.
fn two_functions() -> Vec<super::super::Choice> {
    ["(num, num)", "(text, text)"].iter().map(|t| super::super::Choice { types: ty(t, &mut Vec::new()), needs: Vec::new(), left: 0, many: None, plain: vec![false], nothing: false }).collect()
}

/// A use of a name of two functions on each step of a chain, each taking what the one before gives,
/// the type of its start or of its end known: each is looked at a few times, and the choice made from
/// either end.
#[test]
fn chain_of_names_chosen_by_types() {
    for from_end in [false, true] {
        crate::tests::install();
        let n = size();
        let mut s = Solver::new(FLOW.roles());
        let ends = [of(&mut s, "num"), s.types.unknown()];
        let (start, end) = if from_end { (ends[1], ends[0]) } else { (ends[0], ends[1]) };
        let mut uses = Vec::with_capacity(n);
        let mut v = start;
        for i in 0..n {
            let (place, used) = (s.types.unknown(), if i + 1 == n { end } else { s.types.unknown() });
            s.put(i as u64, v, place);
            let id = s.pick(i as u64, two_functions(), vec![Some(v)], vec![None], None, used, vec![place], None);
            uses.push((id, place, used));
            v = used;
        }
        let mut chosen = 0;
        s.solve(&mut |s: &mut Solver, id: Id, _: Reading| {
            let Outcome::Picked(k) = *s.outcome(id) else { panic!("no reading") };
            let (_, place, used) = uses[id.0 as usize / 2];
            let t = of(s, ["num", "text"][k]);
            s.equal(0, place, t);
            s.equal(0, used, t);
            chosen += 1;
        }).unwrap_or_else(|e| panic!("{:?}", fault(&s, &e[0])));
        assert_eq!(chosen, n);
        assert!(s.looks <= 4 * s.all.len(), "{} looks at {} constraints", s.looks, s.all.len());
    }
}
