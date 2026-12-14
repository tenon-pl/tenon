//! `rt::Carried`, what a compiled value of a sum carries, changed and taken out of.

use crate::rt::Carried;
use std::rc::Rc;

type Held = (Rc<u8>, u64);

#[test]
fn one_held_alone_is_changed_itself_and_one_shared_copied() {
    let a: Carried<Held> = Carried::new((Rc::new(1), 2));
    let at: *const Held = &*a;
    let a = a.changed(|t| t.1 = 3);
    assert!(std::ptr::eq(&*a, at) && a.1 == 3 && Rc::strong_count(&a.0) == 1);
    let b = a.clone().changed(|t| t.1 = 4);
    assert!(std::ptr::eq(&*a, at) && (a.1, b.1) == (3, 4) && Rc::ptr_eq(&a.0, &b.0));
    let c = a.copied(|t| t.1 = 5);
    assert_eq!((a.1, c.1, Rc::strong_count(&a.0)), (3, 5, 3));
}

#[test]
fn a_field_is_taken_out_of_one_held_alone() {
    let mut outer: Carried<(Carried<Held>, u64)> = Carried::new((Carried::new((Rc::new(1), 2)), 3));
    let other = outer.clone();
    assert!(outer.alone().is_none());
    drop(other);
    let inner = std::mem::replace(&mut outer.alone().unwrap().0, Carried::empty());
    let held = inner.0.clone();
    drop(outer);
    assert_eq!((inner.1, Rc::strong_count(&held)), (2, 2));
    drop(Carried::<Held>::empty());
}

#[test]
fn every_field_of_thousands_is_given_and_changed() {
    super::install();
    let n = 5000;
    let each = |f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(", ");
    let (types, values, changes) = (each(&|k| format!("f{k}: num")), each(&|k| format!(".f{k} = x + {k}")), each(&|k| format!(".f{k} = {k}")));
    let mut p = crate::parse::source::Program::new();
    p.read(format!("(def @junction (apply step x) (step x))\n(type t <t: ({types})>)\n(def (f x:num) (t ({values})) |> ({changes}))\n(.f4999 (f 1))")).unwrap();
    let (c, _) = p.finish().unwrap();
    assert_eq!(crate::interp::run::execute(&c, &Default::default()).unwrap().written.as_deref(), Some("4999"));
}
