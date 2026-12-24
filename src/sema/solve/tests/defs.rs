//! The choices of the solver on known types, against those of `core::pick` on the definitions of
//! a program.

use super::*;
use crate::sema::defs::Def;
use crate::sema::roles::Counted;
use crate::sema::core::pick::{self, Pick};

const FLOW_TEXT: &str = include_str!("../../../../tests/lang/imports/flow.tn");

const TYPES: &[&str] = &["num", "text", "[num]", "[[num]]", "num?", "[num?]", "[num]?", "(num, num)", "num->num", "[num]->num"];

#[test]
fn as_pick_chooses() {
    crate::tests::install();
    let mut p = crate::Program::new();
    p.read(FLOW_TEXT.to_string()).expect("the definitions");
    let (program, _) = p.finish().expect("the definitions");
    let near = |d: &Def, own: &[&str]| match () {
        _ if d.module == "std.flow" => Near::Every,
        _ if own.contains(&d.name.as_str()) => Near::Own,
        _ => Near::Imported,
    };
    for own in [&[][..], &["map"], &["apply"], &["map", "one"], &["each", "some"], &["keep_some", "map"]] {
        let defs = program.defs.iter().filter(|d| d.role.is_some());
        as_pick_chooses_of(&defs.map(|d| Counted { def: d.clone(), near: near(d, own) }).collect::<Vec<_>>());
    }
}

fn as_pick_chooses_of(defs: &[Counted]) {
    let (roles, junctions, converts) = Roles::of(defs);
    assert_eq!((junctions.len(), converts.len()), (FLOW.junctions.len() + 1, FLOW.converts.len()));
    let roles = Rc::new(roles);
    let types: Vec<Ty> = TYPES.iter().map(|t| ty(t, &mut Vec::new())).collect();
    let name = |of: &[usize], u: &super::super::Use| defs[of[u.def]].full().to_string();
    for g in &types {
        for p in &types {
            for r in &types {
                let want = match pick::junction(defs, g, p, r) {
                    Pick::One(c) => format!("{} {}", c.junction.full(), c.convert.map_or("=".into(), |c| c.full().to_string())),
                    _ => "none".into(),
                };
                let mut s = Solver::new(roles.clone());
                let [from, takes, gives] = [g, p, r].map(|t| s.types.of(t, &mut |_, _| unreachable!("a known type")));
                let out = s.types.unknown();
                let fills = s.types.unknown();
                let id = s.join(0, from, &[Reader { takes, equal: false }], gives, fills, out);
                let got = match s.solve(&mut |_: &mut Solver, _: Id, _: Reading| {}) {
                    Ok(()) => {
                        let Outcome::Join(by, puts) = s.outcome(id) else { panic!("a junction") };
                        let put = puts[0].map_or("=".into(), |id| match s.outcome(id) {
                            Outcome::Convert(c) => name(&converts, c),
                            _ => "=".into(),
                        });
                        format!("{} {put}", name(&junctions, by))
                    }
                    Err(_) => "none".into(),
                };
                assert_eq!(got, want, "{g} to {p}->{r}");
            }
        }
    }
}
