//! A library written for Tenon, declared by `tests/plain/aware.tn`: its functions take the run's
//! context and the function arguments as `Step`s.

use tenon_lang::{Cx, Error, Step};

pub mod carried;
pub mod context;
pub mod generic;
pub mod results;

pub fn twice<S: Step<i64, i64>>(cx: &Cx, f: &S, x: i64) -> Result<i64, Error> {
    let y = f.call(cx, x)?;
    f.call(cx, y)
}

pub fn each(cx: &Cx, fs: &[&dyn Step<i64, i64>], x: i64) -> Result<Vec<i64>, Error> {
    fs.iter().map(|f| f.call(cx, x)).collect()
}

/// How many `fs` are, times `x`, which takes no context.
pub fn times(fs: &[&dyn Step<i64, i64>], x: i64) -> i64 {
    fs.len() as i64 * x
}

/// The names of `fs`, of a type of its own where one is written.
pub fn names<S: Step<i64, i64>>(cx: &Cx, fs: &[S], x: i64) -> String {
    fs.iter().map(|f| f.name(cx)).chain([x.to_string()]).collect::<Vec<_>>().join(" ")
}

/// The names of `f` and `g`, with `=` between them where both have the same number (`Step::id`),
/// `/` where they do not, `?` where one has none.
pub fn told<S: Step<i64, i64>, T: Step<i64, i64>>(cx: &Cx, f: &S, g: &T, _: i64) -> String {
    let same = match (f.id(cx), g.id(cx)) {
        (Some(a), Some(b)) if a == b => "=",
        (Some(_), Some(_)) => "/",
        _ => "?",
    };
    format!("{} {same} {}", f.name(cx), g.name(cx))
}

pub fn either(k: i64, p: tenon_lang::TailParam<i64>, q: tenon_lang::TailParam<i64>, x: i64) -> tenon_lang::Tail<i64> {
    match k {
        0 => q.on(x),
        _ => p.on(x),
    }
}

/// A tuple of 13 positions as compiled code holds it.
type Thirteen = tenon_lang::rt::Long<(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64), (i64,)>;

/// `g` of `f` of `x`.
pub fn chained<F: Step<i64, Thirteen>, G: Step<Thirteen, i64>>(cx: &Cx, f: &F, g: &G, x: i64) -> Result<i64, Error> {
    g.call(cx, f.call(cx, x)?)
}

/// `f` of `x` and 2 to 13.
pub fn thirteen<F: Step<Thirteen, i64>>(cx: &Cx, f: &F, x: i64) -> Result<i64, Error> {
    f.call(cx, tenon_lang::rt::Long((x, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12), (13,)))
}

/// A coin worth a number of cents, a library type the program copies by `Clone`.
#[derive(Clone, Debug)]
pub struct Coin(pub i64);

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

pub fn coin(n: i64) -> Coin {
    Coin(n)
}

pub fn same(a: &Coin, b: &Coin) -> i64 {
    tenon_lang::Foreign::same(a, b) as i64
}

pub fn written(c: &Coin) -> String {
    tenon_lang::Foreign::show(c)
}

pub fn cents(c: &Coin) -> i64 {
    c.0
}

pub fn worth(cs: Vec<Coin>) -> i64 {
    cs.iter().map(|c| c.0).sum()
}

pub fn paid(ps: &[(Coin, i64)]) -> i64 {
    ps.iter().map(|(c, n)| c.0 * n).sum()
}

pub fn bag(cs: Option<Vec<Coin>>) -> i64 {
    cs.map_or(0, |cs| cs.len() as i64)
}

pub fn first_worth(cs: Vec<Option<Coin>>) -> i64 {
    cs.into_iter().flatten().map(|c| c.0).next().unwrap_or(0)
}

pub fn richest(cs: &[Coin]) -> &Coin {
    cs.iter().max_by_key(|c| c.0).unwrap_or(&Coin(0))
}

pub fn spend(c: &mut Coin) -> i64 {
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

pub fn twin(n: i64) -> Twin<i64> {
    Twin(n, n + 1)
}

pub fn twin_of<A: Clone>(x: A) -> Twin<A> {
    Twin(x.clone(), x)
}

pub fn same_twin<A: Clone + 'static>(a: &Twin<A>, b: &Twin<A>) -> i64 {
    tenon_lang::Foreign::same(a, b) as i64
}

pub fn second(t: &Twin<i64>) -> i64 {
    t.1
}

type Counts = tenon_std::Dict<std::sync::Arc<str>, i64>;

pub fn total(d: &Counts) -> i64 {
    d.iter().map(|(_, n)| n).sum()
}

pub fn counts(d: Counts) -> Counts {
    d
}

pub fn totals(ds: Vec<Counts>) -> i64 {
    ds.iter().map(total).sum()
}

/// Types carried by `word`, `float` and `str`: `tests/plain/carriers.tn`.
pub mod carriers {
    #[derive(Clone, Copy, Debug)]
    pub struct Tick(pub i32);

    impl tenon_lang::rt::Word for Tick {
        fn from_word(n: u64) -> Tick {
            Tick(n as i32)
        }
        fn word(self) -> u64 {
            self.0 as u64
        }
    }

    #[derive(Clone, Copy)]
    pub struct Rate(pub f64);

    impl tenon_lang::rt::Float for Rate {
        fn from_float(x: f64) -> Rate {
            Rate(x)
        }
        fn float(self) -> f64 {
            self.0
        }
    }

    #[derive(Clone)]
    pub struct Code(pub String);

    impl From<&str> for Code {
        fn from(s: &str) -> Code {
            Code(s.to_string())
        }
    }

    pub fn tick_of(n: i64) -> Tick {
        Tick(n as i32)
    }

    pub fn same_tick(x: Tick, y: Tick) -> i64 {
        (x.0 == y.0) as i64
    }

    pub fn show_tick(x: Tick) -> String {
        x.0.to_string()
    }

    pub fn rate_of(x: f64) -> Rate {
        Rate(x)
    }

    pub fn same_rate(x: Rate, y: Rate) -> i64 {
        (x.0 == y.0) as i64
    }

    pub fn show_rate(x: Rate) -> String {
        format!("{:?}", x.0)
    }

    pub fn code_of(s: &str) -> Code {
        Code::from(s)
    }

    pub fn same_code(x: &Code, y: &Code) -> i64 {
        (x.0 == y.0) as i64
    }

    pub fn show_code(x: &Code) -> String {
        x.0.clone()
    }
}

/// Types copied by `Clone` whose comparison and text are those of Rust's traits:
/// `tests/plain/eqs.tn`.
pub mod copied {
    use tenon_lang::Foreign;

    #[derive(Clone, Debug, PartialEq)]
    pub struct Mark(i64);

    impl std::fmt::Display for Mark {
        fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "#{}", self.0)
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct Note(String);

    #[derive(Clone, Debug, PartialEq)]
    pub struct Both<A>(A, A);

    impl Foreign for Mark {
        const NAME: &'static str = "mark";
        fn same(&self, o: &Mark) -> bool {
            self == o
        }
        fn show(&self) -> String {
            self.to_string()
        }
    }

    impl Foreign for Note {
        const NAME: &'static str = "note";
        fn same(&self, o: &Note) -> bool {
            self == o
        }
        fn show(&self) -> String {
            format!("{self:?}")
        }
    }

    impl<A: Clone + PartialEq + std::fmt::Debug + 'static> Foreign for Both<A> {
        const NAME: &'static str = "both";
        fn same(&self, o: &Both<A>) -> bool {
            self == o
        }
        fn show(&self) -> String {
            format!("{self:?}")
        }
    }

    pub fn mark(n: i64) -> Mark {
        Mark(n)
    }

    pub fn note(s: String) -> Note {
        Note(s)
    }

    pub fn both(x: i64, y: i64) -> Both<i64> {
        Both(x, y)
    }
}

/// Functions whose declarations misspell a type or leave out `@tail` or write it where none is:
/// `tests/plain/unfit_vars.tn`, `unfit_tail.tn`.
pub mod misread {
    use super::Coin;
    use tenon_lang::{Cx, Error, Step, Tail, TailParam};

    /// A count, held in an `Rc`.
    pub struct Tally(pub i64);

    pub fn tally(n: i64) -> Tally {
        Tally(n)
    }

    pub fn count(t: &Tally) -> i64 {
        t.0
    }

    pub fn count_cx(_: &Cx, t: &Tally) -> i64 {
        t.0
    }

    pub fn taken(t: Tally) -> i64 {
        t.0
    }

    pub fn cents(c: &Coin) -> i64 {
        c.0
    }

    pub fn length(s: &str) -> i64 {
        s.len() as i64
    }

    pub fn length_cx(_: &Cx, s: &str) -> i64 {
        s.len() as i64
    }

    pub fn sum(ts: &[Tally]) -> i64 {
        ts.iter().map(|t| t.0).sum()
    }

    pub fn sum_cx(_: &Cx, ts: Vec<&Tally>) -> i64 {
        ts.iter().map(|t| t.0).sum()
    }

    pub fn perhaps(t: Option<&Tally>) -> i64 {
        t.map_or(0, |t| t.0)
    }

    pub fn perhaps_cx(_: &Cx, t: Option<&Tally>) -> i64 {
        t.map_or(0, |t| t.0)
    }

    pub fn paired(t: (i64, &Tally)) -> i64 {
        t.0 + t.1.0
    }

    pub fn paired_cx(_: &Cx, t: (i64, &Tally)) -> i64 {
        t.0 + t.1.0
    }

    pub fn grow(t: &mut Tally) {
        t.0 += 1;
    }

    pub fn grow_cx(_: &Cx, t: &mut Tally) -> i64 {
        t.0 += 1;
        t.0
    }

    pub fn tallies(n: i64) -> Vec<Tally> {
        (0..n).map(Tally).collect()
    }

    pub fn some(_: &Cx, n: i64) -> Option<Tally> {
        Some(Tally(n))
    }

    pub fn both(n: i64) -> (i64, Tally) {
        (n, Tally(n))
    }

    pub fn tally_cx(_: &Cx, n: i64) -> Tally {
        Tally(n)
    }

    pub fn calls(f: impl Fn(&Tally) -> i64, n: i64) -> i64 {
        f(&Tally(n))
    }

    pub fn makes(f: impl Fn(i64) -> Tally, n: i64) -> i64 {
        f(n).0
    }

    pub fn steps<S: Step<Coin, i64>>(cx: &Cx, f: &S, n: i64) -> Result<i64, Error> {
        f.call(cx, Coin(n))
    }

    pub fn gives<S: Step<i64, Coin>>(cx: &Cx, f: &S, n: i64) -> Result<i64, Error> {
        f.call(cx, n).map(|c| c.0)
    }

    pub fn many(fs: &[&dyn Step<Coin, i64>], n: i64) -> i64 {
        fs.len() as i64 * n
    }

    pub fn either(p: TailParam<Coin>, q: TailParam<Coin>, c: Coin) -> Tail<Coin> {
        if c.0 > 0 { p.on(c) } else { q.on(c) }
    }

    pub fn pick(_: &Cx, k: i64, p: TailParam<i64>, q: TailParam<i64>, x: i64) -> Tail<i64> {
        if k > 0 { p.on(x) } else { q.on(x) }
    }

    pub fn only(p: TailParam<i64>, x: i64) -> Tail<i64> {
        p.on(x)
    }

    pub fn mixed<S: Step<i64, i64>>(cx: &Cx, f: &S, p: TailParam<i64>, x: i64) -> Result<Tail<i64>, Error> {
        Ok(p.on(f.call(cx, x)?))
    }

    pub fn plain<S: Step<i64, i64>>(cx: &Cx, f: &S, x: i64) -> Result<i64, Error> {
        f.call(cx, x)
    }

    pub fn plain_two<S: Step<i64, i64>, T: Step<i64, i64>>(_: &S, _: &T, x: i64) -> i64 {
        x
    }

    pub fn closed(f: impl Fn(i64) -> i64, x: i64) -> i64 {
        f(x)
    }

    pub fn added(a: i64, b: i64) -> i64 {
        a + b
    }

    pub fn joined(t: (Coin, (Tally, i64))) -> i64 {
        t.0.0 + t.1.0.0 + t.1.1
    }

    pub fn joined_cx(_: &Cx, k: i64, t: (Coin, (Tally, i64)), u: i64) -> i64 {
        k + t.0.0 + t.1.0.0 + t.1.1 + u
    }

    pub fn named(n: i64, t: &Tally) -> i64 {
        n + t.0
    }

    pub fn richest(ts: &[Coin]) -> &Coin {
        &ts[0]
    }

    pub fn halve(n: &mut i64) {
        *n /= 2;
    }

    pub fn word(f: impl Fn(i64) -> String, n: i64) -> i64 {
        f(n).len() as i64
    }

    pub fn same_counts(a: &super::Twin<i64>, b: &super::Twin<i64>) -> i64 {
        (a.0 == b.0) as i64
    }

    pub fn twice<T: Clone>(x: &T) -> (T, T) {
        (x.clone(), x.clone())
    }

    pub fn twice_cx<T: Clone>(_: &Cx, x: &T) -> i64 {
        let _ = x.clone();
        2
    }

    pub fn pair<T: Clone>(x: T) -> Vec<T> {
        vec![x.clone(), x]
    }

    pub fn counted<T>(x: T, n: usize) -> (T, i64) {
        (x, n as i64)
    }

    pub fn read(_: &Cx, s: String) -> i64 {
        s.len() as i64
    }

    pub fn debugged(_: &Cx, n: i64, p: &dyn std::fmt::Debug) -> i64 {
        n + format!("{p:?}").len() as i64
    }

    pub fn one(_: &Cx, n: i64) -> i64 {
        n
    }
}

/// Functions that take a function of one type, in each way one is taken: `tests/build.rs` declares them
/// with functions of other types.
pub mod steps {
    use super::misread::Tally;
    use tenon_lang::{Cond, Cx, Error, Step};
    use tenon_std::List;

    macro_rules! steps {
        ($($name:ident: $a:ty => $b:ty;)*) => {$(
            pub mod $name {
                use super::*;
                pub fn plain<S: Step<$a, $b>>(_: &S, x: i64) -> i64 {
                    x
                }
                pub fn plain_cx<S: Step<$a, $b>>(_: &Cx, _: &S, x: i64) -> Result<i64, Error> {
                    Ok(x)
                }
                pub fn erased(_: &dyn Step<$a, $b>, x: i64) -> i64 {
                    x
                }
                pub fn erased_cx(_: &Cx, _: &dyn Step<$a, $b>, x: i64) -> i64 {
                    x
                }
                pub fn many(_: &[&dyn Step<$a, $b>], x: i64) -> i64 {
                    x
                }
                pub fn many_cx<S: Step<$a, $b>>(_: &Cx, _: &[S], x: i64) -> i64 {
                    x
                }
                pub fn second<S: Step<i64, i64>, T: Step<$a, $b>>(_: &Cx, _: &S, _: &T, x: i64) -> i64 {
                    x
                }
            }
        )*};
    }

    steps! {
        nums: i64 => i64;
        of_tally: Tally => i64;
        to_tally: i64 => Tally;
        tallies: Tally => Tally;
        of_vec: Vec<i64> => i64;
        listed: List<i64> => Tally;
        to_text: i64 => String;
        to_byte: i64 => u8;
        of_two: (i64, i64) => i64;
        to_two: i64 => (i64, String);
    }

    pub fn holds<C: Cond<i64>>(_: &C, x: i64) -> i64 {
        x
    }

    pub fn holds_tally<C: Cond<Tally>>(_: &Cx, _: &C, x: i64) -> i64 {
        x
    }
}
