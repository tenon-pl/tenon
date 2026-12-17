//! `rt::Long`, the Rust type of tuples of more than 12 positions.

use crate::interp::eval::Value;
use crate::rt::{Conv, Long, Out, Owned, Part, Same};
use std::sync::Arc;

type Numbers = (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64);
type Texts = (Arc<str>, f64);
type Held = Long<Long<Numbers, Numbers>, Texts>;

const FIRST: Numbers = (1, -2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12);

fn long(last: f64) -> Held {
    Long(Long(FIRST, FIRST), ("a".into(), last))
}

#[test]
fn it_is_one_tuple_to_debug_the_orders_and_values_in_process() {
    let n = "1, -2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12";
    assert_eq!(format!("{:?}", long(0.5)), format!("({n}, {n}, \"a\", 0.5)"));
    assert!(long(0.5) < long(1.5) && long(0.5) == long(0.5));
    assert!(long(0.5).same(&long(0.5)) && !long(0.5).same(&long(1.5)) && !long(f64::NAN).same(&long(f64::NAN)));
    let v = long(0.5).value();
    assert!(matches!(&v, Value::Tuple(vs) if vs.len() == 26 && matches!(&vs[12], Value::Word(1)) && matches!(&vs[25], Value::Float(0.5))));
    assert_eq!(Held::of(&v), long(0.5));
    assert_eq!(Held::of_taken(&v, true), long(0.5));
}

#[test]
fn its_positions_are_made_those_of_a_rust_library() {
    type Wanted<T> = Long<Long<(usize, isize, u32, u64, i64, i64, i64, i64, i64, i64, i64, i64), Numbers>, (T, f64)>;
    let x = long(0.5);
    let part: Wanted<&str> = Part::part(&x);
    assert_eq!((part.0.0.0, part.0.0.1, part.1.0), (1, -2, "a"));
    let owned: Wanted<String> = Owned::owned(x.clone(), "f").unwrap();
    assert_eq!(owned.1.0, "a");
    assert_eq!(<Held as Out<&Wanted<String>>>::out(&owned), x.clone());
    assert_eq!(<Held as Out<Wanted<String>>>::out(owned), x);
}
