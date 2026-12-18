//! What evaluation reads of the syntax tree: pure arguments, functions that read their run.

use super::syntax::probe;
use crate::sema::ast::Pipe;

#[test]
fn pure_arguments() {
    let arg = |s: &str| {
        let (c, p) = probe("lim = 3
tb = (new_table |> (put 1 5))", "num", &format!("(put 1 {s} new_table)")).unwrap_or_else(|e| panic!("{s}: {e}"));
        let call = match &p {
            Pipe::Seq(ps) => ps.last().expect("a step"),
            p => p,
        };
        let Pipe::App(_, args) = call else { panic!("{p:?}") };
        (c, args[1].clone())
    };
    for (s, pure) in [("lim", true), ("(entries (put lim (4 + (if (lim > 0) id id 1)) new_table))", false), ("(entries (put lim (lim - 1) new_table))", true)] {
        let (c, a) = arg(s);
        assert_eq!(crate::sema::check::pure(&a, &c.defs), pure, "{s}");
    }
}
