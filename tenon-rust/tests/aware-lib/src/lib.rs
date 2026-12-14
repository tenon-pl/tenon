//! A library written for Tenon, declared by `tests/plain/aware.tn`: its functions take the run's
//! context and the function arguments as `Step`s.

use tenon_lang::{Cx, Error, Step};

pub fn twice<S: Step<u64, u64>>(cx: &Cx, f: &S, x: u64) -> Result<u64, Error> {
    let y = f.call(cx, x)?;
    f.call(cx, y)
}

pub fn each(cx: &Cx, fs: &[&dyn Step<u64, u64>], x: u64) -> Result<Vec<u64>, Error> {
    fs.iter().map(|f| f.call(cx, x)).collect()
}

/// The names of `f` and `g`, with `=` between them where both have the same number (`Step::id`),
/// `/` where they do not, `?` where one has none.
pub fn told<S: Step<u64, u64>, T: Step<u64, u64>>(cx: &Cx, f: &S, g: &T, _: u64) -> String {
    let same = match (f.id(cx), g.id(cx)) {
        (Some(a), Some(b)) if a == b => "=",
        (Some(_), Some(_)) => "/",
        _ => "?",
    };
    format!("{} {same} {}", f.name(cx), g.name(cx))
}

pub fn either(k: u64, p: tenon_lang::TailParam<u64>, q: tenon_lang::TailParam<u64>, x: u64) -> tenon_lang::Tail<u64> {
    match k {
        0 => q.on(x),
        _ => p.on(x),
    }
}

/// A tuple of 13 positions as compiled code holds it.
type Thirteen = tenon_lang::rt::Long<(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64), (u64,)>;

/// `g` of `f` of `x`.
pub fn chained<F: Step<u64, Thirteen>, G: Step<Thirteen, u64>>(cx: &Cx, f: &F, g: &G, x: u64) -> Result<u64, Error> {
    g.call(cx, f.call(cx, x)?)
}

/// `f` of `x` and 2 to 13.
pub fn thirteen<F: Step<Thirteen, u64>>(cx: &Cx, f: &F, x: u64) -> Result<u64, Error> {
    f.call(cx, tenon_lang::rt::Long((x, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12), (13,)))
}

/// A coin worth a number of cents, a library type the program copies by `Clone`.
#[derive(Clone, Debug)]
pub struct Coin(pub u64);

impl tenon_lang::Foreign for Coin {
    const NAME: &'static str = "coin";
    fn same(&self, o: &Coin) -> bool {
        self.0 == o.0
    }
    fn show(&self) -> String {
        format!("{}c", self.0)
    }
}

impl std::fmt::Display for Coin {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}c", self.0)
    }
}

pub fn coin(n: u64) -> Coin {
    Coin(n)
}

pub fn cents(c: &Coin) -> u64 {
    c.0
}

pub fn worth(cs: Vec<Coin>) -> u64 {
    cs.iter().map(|c| c.0).sum()
}

pub fn paid(ps: &[(Coin, u64)]) -> u64 {
    ps.iter().map(|(c, n)| c.0 * n).sum()
}

pub fn bag(cs: Option<Vec<Coin>>) -> u64 {
    cs.map_or(0, |cs| cs.len() as u64)
}

pub fn first_worth(cs: Vec<Option<Coin>>) -> u64 {
    cs.into_iter().flatten().map(|c| c.0).next().unwrap_or(0)
}

pub fn richest(cs: &[Coin]) -> &Coin {
    cs.iter().max_by_key(|c| c.0).unwrap_or(&Coin(0))
}

pub fn spend(c: &mut Coin) -> u64 {
    let was = c.0;
    c.0 = 0;
    was
}

pub fn shown(x: &dyn std::fmt::Display) -> String {
    format!("<{x}>")
}

pub fn debugged(x: &dyn std::fmt::Debug) -> String {
    format!("{x:?}")
}

/// A value twice, a library type with a type parameter copied by `Clone`.
#[derive(Clone)]
pub struct Twin<A>(pub A, pub A);

impl<A: Clone + 'static> tenon_lang::Foreign for Twin<A> {
    const NAME: &'static str = "twin";
    fn same(&self, _: &Twin<A>) -> bool {
        false
    }
    fn show(&self) -> String {
        "twin".into()
    }
}

pub fn twin(n: u64) -> Twin<u64> {
    Twin(n, n + 1)
}

pub fn second(t: &Twin<u64>) -> u64 {
    t.1
}
