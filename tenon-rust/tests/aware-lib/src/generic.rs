//! Generic functions declared with type variables or sums: each gives the values it finds in its
//! parameter, as compiled code holds them; in `cx` the same taking the run's context.

use super::Twin;
use tenon_lang::{Cx, Error, Step};
use tenon_std::{Dict, List};

type Text = std::sync::Arc<str>;

pub fn shown(t: &super::misread::Tally) -> String {
    format!("{} tallied", t.0)
}

macro_rules! found {
    ($($name:ident($x:ident: $t:ty) $found:expr;)*) => {
        $(pub fn $name<A: Clone>($x: $t) -> List<A> { $found })*
        pub mod cx {
            use super::*;
            $(pub fn $name<A: Clone>(_: &Cx, $x: $t) -> List<A> { $found })*
        }
    };
}

found! {
    slice(xs: &[A]) xs.to_vec().into();
    vec(xs: Vec<A>) xs.into();
    vec_ref(xs: &Vec<A>) xs.clone().into();
    list(xs: List<A>) xs;
    list_ref(xs: &List<A>) xs.iter().cloned().collect();
    option(x: Option<A>) x.into_iter().collect();
    option_ref(x: Option<&A>) x.into_iter().cloned().collect();
    option_of_option(x: Option<Option<A>>) x.flatten().into_iter().collect();
    option_of_vec(x: Option<Vec<A>>) x.unwrap_or_default().into();
    rows(xs: &[Vec<A>]) xs.concat().into();
    vec_of_vecs(xs: Vec<Vec<A>>) xs.concat().into();
    vec_of_lists(xs: Vec<List<A>>) xs.into_iter().flatten().collect();
    cube(xs: Vec<Vec<Vec<A>>>) xs.concat().concat().into();
    options(xs: &[Option<A>]) xs.iter().flatten().cloned().collect();
    vec_of_options(xs: Vec<Option<A>>) xs.into_iter().flatten().collect();
    beside(x: (Vec<A>, i64)) x.0.into();
    slice_beside(x: (&[A], &str)) x.0.to_vec().into();
    option_beside(x: (Option<A>, String)) x.0.into_iter().collect();
    pairs(xs: &[(A, String)]) xs.iter().map(|x| x.0.clone()).collect();
    vec_of_pairs(xs: Vec<(A, i64)>) xs.into_iter().map(|x| x.0).collect();
    option_of_pair(x: Option<(A, &str)>) x.into_iter().map(|x| x.0).collect();
    dict(xs: Dict<Text, A>) xs.iter().map(|x| x.1.clone()).collect();
    dict_ref(xs: &Dict<Text, A>) xs.iter().map(|x| x.1.clone()).collect();
    dict_of_vecs(xs: Dict<Text, Vec<A>>) xs.iter().flat_map(|x| x.1.clone()).collect();
    dicts(xs: &[Dict<Text, A>]) xs.iter().flat_map(|d| d.iter().map(|x| x.1.clone())).collect();
    twin(x: Twin<A>) vec![x.0, x.1].into();
    twin_ref(x: &Twin<A>) vec![x.0.clone(), x.1.clone()].into();
    twins(xs: &[Twin<A>]) xs.iter().flat_map(|x| [x.0.clone(), x.1.clone()]).collect();
    option_of_twin(x: Option<&Twin<A>>) x.into_iter().flat_map(|x| [x.0.clone(), x.1.clone()]).collect();
    twin_of_lists(x: &Twin<List<A>>) x.0.iter().chain(x.1.iter()).cloned().collect();
}

pub fn count<A>(xs: &[A]) -> i64 {
    xs.len() as i64
}

pub fn joined<A: Clone>(xs: &[Vec<A>]) -> List<A> {
    xs.concat().into()
}

/// What `[[a]]` leaves open of the type of its elements is as compiled code holds it.
pub fn turned<A: Clone>(xs: &[A]) -> List<A> {
    xs.iter().rev().cloned().collect()
}

pub fn several<A: Clone, B: Clone>(xs: &[A], n: i64, ys: Vec<Vec<A>>, z: Option<(B, Vec<A>)>, w: A) -> (List<A>, Option<B>) {
    let z = z.map(|(b, zs)| (Some(b), zs)).unwrap_or_default();
    let all = xs.iter().cloned().chain(ys.concat()).chain(z.1).chain([w]);
    (all.take(n as usize).collect(), z.0)
}

pub fn push<A>(x: A, xs: &mut Vec<A>) {
    xs.push(x)
}

pub fn pop<A>(_: &Cx, xs: &mut Vec<A>) -> Option<A> {
    xs.pop()
}

pub fn flip<A: Clone>(xs: &mut Vec<Vec<A>>, x: &mut Option<A>, y: &mut A) {
    xs.reverse();
    *x = Some(std::mem::replace(y, xs[0][0].clone()));
}

pub fn map<A, B>(mut f: impl FnMut(&A) -> B, xs: &[A]) -> List<B> {
    xs.iter().map(|x| f(x)).collect()
}

pub fn spread<A, B>(f: impl Fn(A) -> Vec<B>, xs: Vec<A>) -> List<B> {
    xs.into_iter().flat_map(f).collect()
}

pub fn fold<A, B>(f: impl Fn(B, A) -> B, x: B, xs: Vec<Vec<A>>) -> B {
    xs.into_iter().flatten().fold(x, f)
}

pub fn step<A: Clone, S: Step<A, i64>>(cx: &Cx, f: &S, xs: &[Vec<A>]) -> Result<i64, Error> {
    xs.concat().into_iter().map(|x| f.call(cx, x)).sum()
}

/// Functions of one Rust type each, which a type variable of their declarations stands for.
pub mod exact {
    use super::{Dict, List, Text, Twin};
    use crate::Coin;

    pub fn texts(xs: &[String]) -> i64 {
        xs.len() as i64
    }

    pub fn paths(xs: Vec<(&std::path::Path, i64)>) -> i64 {
        xs.len() as i64
    }

    pub fn word(x: Option<&str>) -> i64 {
        x.map_or(0, |x| x.len() as i64)
    }

    pub fn refs<A>(xs: &[(&A, i64)]) -> i64 {
        xs.iter().map(|x| x.1).sum()
    }

    pub fn coins(xs: &[(&Coin, Coin)]) -> i64 {
        xs.iter().map(|(a, b)| a.0 * b.0).sum()
    }

    pub fn counts(xs: &Dict<Text, List<i64>>) -> i64 {
        xs.iter().map(|x| x.1.len() as i64).sum()
    }

    pub fn lists(xs: &Twin<List<i64>>) -> i64 {
        xs.0.iter().chain(xs.1.iter()).sum()
    }

    pub fn nested<A>(xs: &Vec<Vec<A>>) -> i64 {
        xs.len() as i64
    }
}
