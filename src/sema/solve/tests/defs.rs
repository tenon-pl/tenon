//! The choices of the solver on known types, against those of `sema::select` on the definitions of
//! a program.

use super::*;
use crate::sema::defs::Def;
use crate::sema::select::{self, Pick};
use std::sync::Arc;

const FLOW_TEXT: &str = include_str!("../../../../tests/lang/imports/flow.tn");

const TYPES: &[&str] = &["num", "text", "[num]", "[[num]]", "num?", "[num?]", "[num]?", "(num, num)", "num->num", "[num]->num"];

#[test]
fn as_select_chooses() {
    crate::tests::install();
    let mut p = crate::Program::new();
    p.read(FLOW_TEXT.to_string()).expect("the definitions");
    let (program, _) = p.finish().expect("the definitions");
    let defs: Vec<Arc<Def>> = program.defs.iter().filter(|d| d.role.is_some()).cloned().collect();
    let (roles, junctions, converts) = Roles::of(&defs);
    assert_eq!((junctions.len(), converts.len()), (FLOW.junctions.len(), FLOW.converts.len()));
    let roles = Rc::new(roles);
    let types: Vec<Ty> = TYPES.iter().map(|t| ty(t, &mut Vec::new())).collect();
    let name = |of: &[usize], u: &super::super::Use| defs[of[u.def]].name.to_string();
    for g in &types {
        for p in &types {
            for r in &types {
                let want = match select::junction(&defs, g, p, r, true) {
                    Pick::One(c) => format!("{} {}", c.junction.name, c.convert.map_or("=".into(), |c| c.name.to_string())),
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
