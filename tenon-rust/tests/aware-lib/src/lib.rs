//! A library written for Tenon, declared by `tests/plain/aware.tn`: its functions take the run's
//! context and the function arguments as `Step`s.

use tenon_lang::{Cx, Error, Step};

pub mod context;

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
    #[derive(Clone, Copy)]
    pub struct Tick(i32);

    impl tenon_lang::rt::Word for Tick {
        fn from_word(n: u64) -> Tick {
            Tick(n as i32)
        }
        fn word(self) -> u64 {
            self.0 as u64
        }
    }

    #[derive(Clone, Copy)]
    pub struct Rate(f64);

    impl tenon_lang::rt::Float for Rate {
        fn from_float(x: f64) -> Rate {
            Rate(x)
        }
        fn float(self) -> f64 {
            self.0
        }
    }

    #[derive(Clone)]
    pub struct Code(String);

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

    macro_rules! given_as_it_is {
        ($($t:ty),*) => {$(
            impl tenon_lang::rt::Out<$t> for $t {
                fn out(x: $t) -> $t {
                    x
                }
            }
        )*};
    }

    given_as_it_is!(Tick, Rate, Code);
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
