//! The IR (`tenon_lang::ir`): every program of the language files that passes the check is
//! lowered, made monomorphic and given ownership, `lint` passing after each pass, and its
//! instances made one at a time are those made whole; and the IR of
//! the benchmark programs and of `tests/ir/methods.tn`, `fields.tn`, `reuse.tn` and `patterns.tn`, kept as snapshots in `tests/ir/`
//! (`UPDATE_GOLDEN=1` writes them).

#![forbid(unsafe_code)]

mod toy;

use std::path::{Path, PathBuf};
use tenon_lang::{Program, ir};

const SEPARATOR: &str = "# ---";

fn install() {
    tenon_lang::install(vec![tenon_std::library(), toy::library()]).unwrap_or_else(|e| panic!("{e}"));
}

/// The programs of a language file, without their `# expect` lines.
fn programs(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for l in text.lines() {
        match l.trim_end() == SEPARATOR {
            true => out.push(String::new()),
            false if l.starts_with("# expect ") => {}
            false => {
                let last = out.last_mut().unwrap();
                last.push_str(l);
                last.push('\n');
            }
        }
    }
    out
}

fn dir(d: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(d)
}

/// `check` on each program of the `.tn` files of `dir` the check passes, given how many failed
/// so far: how many there are, and the name of each that failed with what `check` gave.
fn each_checked(dir: &Path, check: impl Fn(&tenon_lang::Compiled, &str, usize) -> Option<String>) -> (usize, Vec<(String, String)>) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "tn")).collect();
    paths.sort();
    let (mut count, mut failed) = (0, Vec::new());
    for p in &paths {
        let text = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
        for (i, src) in programs(&text).iter().enumerate() {
            let mut prog = Program::new();
            let Ok((c, _)) = tenon_lang::testing::read_texts(&mut prog, src).and_then(|_| prog.finish()) else { continue };
            count += 1;
            if let Some(e) = check(&c, src, failed.len()) {
                failed.push((format!("{} [{}]", p.file_name().unwrap().to_string_lossy(), i + 1), e));
            }
        }
    }
    (count, failed)
}

/// Each program of the `.tn` files of `dir` the check passes: its name and what lowering it gave.
fn lowered(dir: &Path) -> (usize, Vec<(String, String)>) {
    each_checked(dir, |c, src, failed| {
        let e = ir::lower(c).and_then(|p| ir::lint(&p)).and_then(|()| ir::compile(c).map(drop)).err()?;
        let dump = match (failed < 8, ir::lower(c)) {
            (true, Ok(l)) => format!("\n{src}\n{}", ir::dump(&l)),
            _ => String::new(),
        };
        Some(format!("{e}{dump}"))
    })
}

#[test]
fn every_checked_program_lowers() {
    install();
    let lang = dir("tests/lang");
    std::env::set_current_dir(&lang).unwrap();
    let (n, mut failed) = lowered(&lang);
    let (m, more) = lowered(&dir("tests/bench"));
    failed.extend(more);
    let report: Vec<String> = failed.iter().map(|(p, e)| format!("{p}: {e}")).collect();
    assert!(failed.is_empty(), "{} of {} programs not lowered:\n{}", failed.len(), n + m, report.join("\n"));
}

#[test]
fn snapshots_of_the_benchmark_programs() {
    install();
    let update = std::env::var("UPDATE_GOLDEN").is_ok_and(|v| !v.is_empty() && v != "0");
    let mut differ = Vec::new();
    for (name, d) in [("fib", "tests/bench"), ("junc", "tests/bench"), ("tree", "tests/bench"), ("tuples", "tests/bench"), ("traits", "tests/bench"), ("methods", "tests/ir"), ("fields", "tests/ir"), ("reuse", "tests/ir"), ("patterns", "tests/ir")] {
        let src = std::fs::read_to_string(dir(d).join(format!("{name}.tn"))).unwrap().replace("\r\n", "\n");
        let mut prog = Program::new();
        prog.read(src).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (c, _) = prog.finish().unwrap_or_else(|e| panic!("{name}: {e}"));
        let poly = ir::lower(&c).unwrap_or_else(|e| panic!("{name}: {e}"));
        let owned = ir::compile(&c).unwrap_or_else(|e| panic!("{name}: {e}"));
        let got = format!("{}\n{}", ir::dump(&poly), ir::dump(&owned));
        let path = dir("tests/ir").join(format!("{name}.txt"));
        match update {
            true => {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &got).unwrap();
            }
            false if std::fs::read_to_string(&path).map(|w| w.replace("\r\n", "\n")).ok().as_deref() != Some(&got) => differ.push(name),
            false => {}
        }
    }
    assert!(differ.is_empty(), "IR snapshots differ (UPDATE_GOLDEN=1 rewrites them): {differ:?}");
}

#[test]
fn a_number_is_dumped_with_the_sign_of_its_type() {
    install();
    let mut prog = Program::new();
    let (c, _) = prog.read("(def (f x:num) x + -9223372036854775808)\n(print (f (-2)))".to_string()).and_then(|_| prog.finish()).unwrap();
    let dump = ir::dump(&ir::compile(&c).unwrap());
    let code: String = dump.lines().map(|l| l.split("  # ").next().unwrap().to_string() + "\n").collect();
    assert!(code.contains("-9223372036854775808") && code.contains("-2"), "{code}");
}

/// The one statement of `b`, a block without blocks, that `is` holds for.
fn the(b: &mut ir::Block, is: impl Fn(&ir::Rhs) -> bool) -> &mut ir::Stmt {
    b.stmts.iter_mut().find(|s| matches!(&s.kind, ir::StmtKind::Let(_, r) if is(r))).unwrap()
}

/// What `lint` says of `f` of the program `src` once `change` has changed its body.
fn changed(src: &str, change: impl FnOnce(&mut ir::Block)) -> String {
    let mut prog = Program::new();
    let (c, _) = prog.read(src.to_string()).and_then(|_| prog.finish()).unwrap();
    let mut p = ir::compile(&c).unwrap();
    ir::lint(&p).unwrap();
    change(&mut p.fns.iter_mut().find(|f| &*f.name == "program.f").unwrap().body);
    ir::lint(&p).unwrap_err().to_string()
}

#[test]
fn a_field_is_taken_out_only_until_a_change_fills_it() {
    install();
    let src = "(def @junction (apply step x) (step x))\n(type r <r: (a: [num], b: [num], n: num)>)\n(def (f v:r w:r) (x = v |> w |> (.n = (.n x) + (list.any (id > 1) .b), .a = (list.concat .a (list.one 1)))))\n(.n (f (r (empty, empty, 1)) (r (empty, empty, 2))))";
    let field = |r: &ir::Rhs, at: usize| matches!(r, ir::Rhs::Field(x) if x.at[0].at == at);
    let takes = |b: &mut ir::Block, at: usize| match &mut the(b, |r| field(r, at)).kind {
        ir::StmtKind::Let(_, ir::Rhs::Field(x)) => std::mem::replace(&mut x.takes, true),
        _ => unreachable!("a field"),
    };
    let change = |r: &ir::Rhs| matches!(r, ir::Rhs::Change(_));
    let read = "which is read before a change fills it";
    let not_changed = changed(src, |b| {
        assert!(takes(b, 0), "the field changed is taken out");
        assert!(!takes(b, 1), "the field that stays is not");
    });
    assert!(not_changed.contains(read), "{not_changed}");
    let lent = changed(src, |b| {
        let s = the(b, |r| field(r, 1));
        let ir::StmtKind::Let(l, _) = s.kind else { unreachable!("a field") };
        s.lends.push(l);
    });
    assert!(lent.contains("a field taken out of"), "{lent}");
    let kept = changed(src, |b| the(b, change).moves.clear());
    assert!(kept.contains(read), "{kept}");
    let twice = changed(src, |b| {
        let ir::StmtKind::Let(_, ir::Rhs::Change(c)) = &mut the(b, change).kind else { unreachable!("a change") };
        c.with[1] = c.with[0].clone();
    });
    assert!(twice.contains("a change of r.2 twice"), "{twice}");
    let wrong = changed(src, |b| {
        let ir::StmtKind::Let(_, ir::Rhs::Change(c)) = &mut the(b, change).kind else { unreachable!("a change") };
        c.with[0].0 = c.with[1].0.clone();
    });
    assert!(wrong.contains("a change: "), "{wrong}");
    let after = changed(src, |b| {
        let s = the(b, |r| field(r, 1)).clone();
        b.stmts.push(s);
    });
    assert!(after.contains("moved and read after"), "{after}");
}

#[test]
fn a_field_of_one_tag_is_read_where_a_case_tells_the_tag() {
    install();
    let src = "(type @derive show s <a: (num, [num]) | b: num>)\n(def (f v:s) (case (a (n, xs)) (a (n + 1, xs)) (b k) (b k) v))\n(f (a (1, empty)))";
    let case = |r: &ir::Rhs| matches!(r, ir::Rhs::Case(_));
    let out = changed(src, |b| {
        let ir::StmtKind::Let(_, ir::Rhs::Case(c)) = &mut the(b, case).kind else { unreachable!("a case") };
        let arm = c.arms.iter_mut().find(|a| a.tag.is_some_and(|t| &*t == "a")).unwrap();
        let k = arm.body.stmts.iter().position(|s| matches!(&s.kind, ir::StmtKind::Let(_, ir::Rhs::Field(_)))).unwrap();
        let read = arm.body.stmts.remove(k);
        b.stmts.insert(0, read);
    });
    assert!(out.contains("where no case tells its tag"), "{out}");
    let other = changed(src, |b| {
        let ir::StmtKind::Let(_, ir::Rhs::Case(c)) = &mut the(b, case).kind else { unreachable!("a case") };
        c.arms.iter_mut().for_each(|a| a.tag = a.tag.map(|t| if &*t == "a" { tenon_lang::Sym::of("b") } else { tenon_lang::Sym::of("a") }));
    });
    assert!(other.contains("where no case tells its tag"), "{other}");
}

#[test]
fn a_global_read_is_taken_only_where_its_block_assigns_it_again_with_no_read_between() {
    install();
    let src = "(def @junction (apply step x) (step x))\n(def (put xs:[num] k:num) (list.concat xs (list.one k)))\nxs = (list.one 1)\n(def (peek k:num) (print xs) |> k)\n(def (f x:num) x |> xs = (put xs 2) |> xs = (put xs (peek 3)) |> (print xs) |> x)\n(f 1)";
    let mut prog = Program::new();
    let (c, _) = prog.read(src.to_string()).and_then(|_| prog.finish()).unwrap();
    let p = ir::compile(&c).unwrap();
    let f = p.fns.iter().find(|f| &*f.name == "program.f").unwrap();
    let reads: Vec<bool> = f.body.stmts.iter().filter_map(|s| match &s.kind {
        ir::StmtKind::Let(_, ir::Rhs::Global(_)) => Some(s.take),
        _ => None,
    }).collect();
    assert_eq!(reads, [true, false, false], "peek reads xs before the second assignment, print after the last");
    let read = changed(src, |b| {
        let k = b.stmts.iter().position(|s| s.take).unwrap();
        let ir::StmtKind::Let(_, ir::Rhs::Global(g)) = b.stmts[k].kind else { unreachable!("a read") };
        let mut s = b.stmts[k].clone();
        (s.kind, s.take) = (ir::StmtKind::Do(ir::Rhs::Global(g)), false);
        b.stmts.insert(k + 1, s);
    });
    assert!(read.contains("taken, then one that may read it before it is assigned"), "{read}");
    let unset = changed(src, |b| {
        let k = b.stmts.iter().position(|s| s.take).unwrap();
        b.stmts.truncate(k + 2);
    });
    assert!(unset.contains("taken, not assigned again in its block"), "{unset}");
}

#[test]
fn a_shared_local_read_is_taken_only_where_its_block_binds_it_again_with_nothing_between_reaching_it() {
    install();
    let src = "(def @junction (apply step x) (step x))\n(def (ap f:num->num x:num) (f x))\n(def (put xs:[num] k:num) (list.concat xs (list.one k)))\n(def (f x:num) xs = (list.one x) |> (ap (xs = (put xs id) |> 1) x) |> xs = (put xs 2) |> xs = (put xs (ap (xs = (put xs 9) |> id) 3)) |> (print xs) |> x)\n(f 1)";
    let mut prog = Program::new();
    let (c, _) = prog.read(src.to_string()).and_then(|_| prog.finish()).unwrap();
    let p = ir::compile(&c).unwrap();
    let f = p.fns.iter().find(|f| &*f.name == "program.f").unwrap();
    let xs = |a: &ir::Atom| matches!(a, ir::Atom::Local(l) if &*f.local(*l).name == "xs");
    let reads = |b: &ir::Block| b.stmts.iter().filter_map(|s| match &s.kind {
        ir::StmtKind::Let(_, ir::Rhs::Atom(a)) if xs(a) => Some(s.take),
        _ => None,
    }).collect::<Vec<bool>>();
    assert_eq!(reads(&f.body), [true, false, false], "the closure that assigns xs runs before the second assignment, print after the last");
    let closure = f.body.stmts.iter().find_map(|s| match &s.kind {
        ir::StmtKind::Let(_, ir::Rhs::Closure(c)) if c.body.stmts.iter().any(|s| matches!(&s.kind, ir::StmtKind::Let(_, ir::Rhs::Atom(a)) if xs(a))) => Some(c),
        _ => None,
    });
    assert_eq!(reads(&closure.unwrap().body), [true], "the closure's own assignment");
    let taken = |b: &ir::Block| b.stmts.iter().position(|s| s.take).unwrap();
    let read = changed(src, |b| {
        let k = taken(b);
        let ir::StmtKind::Let(_, r) = &b.stmts[k].kind else { unreachable!("a read") };
        let mut s = b.stmts[k].clone();
        (s.kind, s.take) = (ir::StmtKind::Do(r.clone()), false);
        b.stmts.insert(k + 1, s);
    });
    assert!(read.contains("taken, then one that may read it before it is assigned again"), "{read}");
    let unset = changed(src, |b| {
        let k = taken(b);
        b.stmts.truncate(k + 2);
    });
    assert!(unset.contains("taken, not assigned again in its block"), "{unset}");
}

/// Puts a copy of the call that reads the copy in place number `n` of `b`, which moves nothing, before the
/// last `left` statements of `b`.
fn read_again(b: &mut ir::Block, n: usize, left: usize) {
    let copies: Vec<ir::LocalId> = b.stmts.iter().filter(|s| s.in_place).map(|s| ir::walk::defines(s).next().unwrap()).collect();
    let reads = |s: &&ir::Stmt| matches!(&s.kind, ir::StmtKind::Let(_, ir::Rhs::Call(c)) if c.args.contains(&ir::Atom::Local(copies[n])));
    let mut s = b.stmts.iter().find(reads).unwrap().clone();
    s.moves.clear();
    b.stmts.insert(b.stmts.len() - left, s);
}

#[test]
fn what_is_read_in_place_is_not_assigned_before_the_read() {
    install();
    let defs = "(def @junction (apply step x) (step x))\n(def (ap f:num->num x:num) (f x))\n(def (count xs:[num] k:num) (if (list.any (id > k) xs) 1 0 k))\n";
    let shared = format!("{defs}(def (f x:num) xs = (list.one x) |> (count xs 1) |> (ap (xs = (list.one id) |> 1)) |> (count xs 2) |> xs = (list.one (count xs 4)) |> (count xs 3))\n(f 1)");
    let held = "xs%2 assigned while";
    for n in [0, 1] {
        let again = changed(&shared, |b| read_again(b, n, 2));
        assert!(again.contains(held), "{n}: {again}");
    }
    let inner = format!("{defs}(def (f x:num) xs = (list.one x) |> (ap (k = id |> (count xs k) |> (ap (xs = (list.one id) |> (ap (xs = (list.one id) |> 2))))) x) |> xs)\n(f 1)");
    let again = changed(&inner, |b| {
        let closure = the(b, |r| matches!(r, ir::Rhs::Closure(_)));
        let ir::StmtKind::Let(_, ir::Rhs::Closure(c)) = &mut closure.kind else { unreachable!("a closure") };
        read_again(&mut c.body, 0, 0);
    });
    assert!(again.contains(held), "in a closure: {again}");
    let global = format!("{defs}xs = (list.one 1)\n(def (set k:num) xs = (list.one k) |> k)\n(def (f x:num) (count xs x) |> set |> (count xs id))\n(f 1)");
    let again = changed(&global, |b| read_again(b, 0, 0));
    assert!(again.contains("a global variable may be bound, or its borrow left, while"), "{again}");
}

#[test]
fn a_function_called_with_ever_larger_types_is_an_error() {
    install();
    let program = |grown: &str| {
        let src = format!(
            "(type (pair a b) <pr: (a, b)>)\n(trait (grow a) (grow n:num x:a) num)\n\
             (def (next n x) (if (n == 0) 0 (grow (n - 1) x) n))\n(impl (grow num) (def (grow n x) (next n {grown})))\n\
             (impl (grow (pair a b)) (def (grow n x) (next n {grown})) where a: grow, b: grow)\n(next 3 1)"
        );
        let mut prog = Program::new();
        let (c, _) = prog.read(src).and_then(|_| prog.finish()).unwrap_or_else(|e| panic!("{e}"));
        ir::compile(&c).map(|_| ()).map_err(|e| e.report())
    };
    let two = "(program.pair num num)";
    for (grown, three) in [("(pr (x, 1))", format!("(program.pair {two} num)")), ("(pr (x, x))", format!("(program.pair {two} {two})"))] {
        let e = program(grown).unwrap_err();
        assert!(e.contains(&format!("is called with ever larger types ({two}, then {three}, then")), "{e}");
        assert!(e.starts_with("<source>:3:1: error: "), "at the definition of next: {e}");
    }
}
