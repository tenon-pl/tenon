//! The library `typed`: host functions of every Rust type a typed host function takes and gives
//! (docs/host.md section 7), each registered for every declared type of that Rust type, and the
//! programs on them (`library`).

#![allow(clippy::type_complexity)]

use std::fmt::Debug;
use std::sync::Arc;
use tenon_lang::{Apply, Arg, Carrier, Cond, Cx, Error, Foreign, Library, Rep, RunCond, RunDict, RunStep, Shape, Step, Tail, TailParam, Value, rt, typed};
use tenon_std::num::{Eq, Ord};
use tenon_std::{Dict, List};

/// A foreign type stored directly (`@clone`).
#[derive(Clone, Debug)]
pub struct Mark(pub Arc<str>);

/// A foreign type compiled code holds in an `Rc`.
#[derive(Clone, Debug)]
pub struct Thing(pub Arc<str>);

macro_rules! foreign {
    ($($t:ident $name:literal),*) => {$(
        impl Foreign for $t {
            const NAME: &'static str = $name;
            fn same(&self, o: &$t) -> bool {
                self.0 == o.0
            }
            fn show(&self) -> String {
                self.0.to_string()
            }
        }
    )*};
}

foreign!(Mark "mark", Thing "thing");

/// A number type of the host's own, of 16 bits.
#[derive(Clone, Copy, Debug)]
pub struct Millis(pub u16);

impl rt::Word for Millis {
    fn from_word(n: u64) -> Millis {
        Millis(n as u16)
    }
    fn word(self) -> u64 {
        self.0 as u64
    }
}

/// A float type of the host's own.
#[derive(Clone, Copy, Debug)]
pub struct Meters(pub f64);

impl rt::Float for Meters {
    fn from_float(x: f64) -> Meters {
        Meters(x)
    }
    fn float(self) -> f64 {
        self.0
    }
}

/// A text type of the host's own.
#[derive(Clone, Debug)]
pub struct Label(pub String);

impl From<&str> for Label {
    fn from(s: &str) -> Label {
        Label(s.to_string())
    }
}

/// A number, a float and a text of types of the host's own, whose `eq` and `show` are those of their
/// carriers (`tests/plain/carriers.tn`).
#[derive(Clone, Copy)]
pub struct Tick(i32);

impl rt::Word for Tick {
    fn from_word(n: u64) -> Tick {
        Tick(n as i32)
    }
    fn word(self) -> u64 {
        self.0 as u64
    }
}

#[derive(Clone, Copy)]
pub struct Rate(f64);

impl rt::Float for Rate {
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

macro_rules! own {
    ($($t:ident $c:ident as $u:ty, |$x:ident| $of:expr, $into:expr;)*) => {$(
        impl Rep for $t {
            const CARRIER: Carrier = Carrier::$c;
            fn shape() -> Shape {
                Shape::$c(std::any::TypeId::of::<$t>(), std::any::type_name::<$t>())
            }
            fn from_value(v: &Value) -> $t {
                let $x = <$u>::from_value(v);
                $of
            }
            fn into_value(self) -> Value {
                let $x = self;
                $into.into_value()
            }
        }
        impl Arg for $t {
            type Of<'a> = $t;
            fn shape() -> Shape {
                <$t as Rep>::shape()
            }
            fn arg(v: &Value) -> $t {
                Rep::from_value(v)
            }
            fn of_word<'a>(n: u64) -> Self::Of<'a> {
                Rep::from_word(n)
            }
        }
    )*};
}

own! {
    Millis Word as u16, |x| Millis(x), x.0;
    Meters Float as f64, |x| Meters(x), x.0;
    Label Str as String, |x| Label(x), x.0;
    Tick Word as i32, |x| Tick(x), x.0;
    Rate Float as f64, |x| Rate(x), x.0;
    Code Str as String, |x| Code(x), x.0;
}

/// The values of a type that the cases are run on, at most 14.
pub trait Edge: Sized {
    fn edges() -> Vec<Self>;
}

const WORDS: [u64; 14] = [0, 1, 5, 127, 128, 255, 256, 32767, 32768, 65535, 0x1_0000_0005, 1 << 31, 1 << 63, u64::MAX];

macro_rules! int_edges {
    ($($t:ty),*) => {$(
        impl Edge for $t {
            fn edges() -> Vec<$t> {
                WORDS.iter().map(|n| *n as $t).collect()
            }
        }
    )*};
}

int_edges!(u64, u8, u16, u32, i8, i16, i32, i64);

macro_rules! edges {
    ($($t:ty, $e:expr;)*) => {$(
        impl Edge for $t {
            fn edges() -> Vec<$t> {
                $e.into_iter().collect()
            }
        }
    )*};
}

edges! {
    f64, [0.0, -0.0, 1.5, 0.1, -3.0, 1e300, 1e-300, f64::INFINITY, f64::NAN];
    f32, f64::edges().into_iter().map(|x| x as f32);
    Arc<str>, ["", "a", "é漢🙂", "two\nlines \"q\""].map(Arc::from);
    String, Arc::<str>::edges().into_iter().map(|s| s.to_string());
    Mark, Arc::<str>::edges().into_iter().map(Mark);
    Thing, Arc::<str>::edges().into_iter().map(Thing);
    Millis, u16::edges().into_iter().map(Millis);
    Meters, f64::edges().into_iter().map(Meters);
    Label, String::edges().into_iter().map(Label);
}

impl<T: Edge> Edge for Option<T> {
    fn edges() -> Vec<Option<T>> {
        std::iter::once(None).chain(T::edges().into_iter().map(Some)).collect()
    }
}

impl<T: Edge, E: Edge> Edge for Result<T, E> {
    fn edges() -> Vec<Result<T, E>> {
        T::edges().into_iter().map(Ok).chain(E::edges().into_iter().map(Err)).collect()
    }
}

impl<T: Edge> Edge for List<T> {
    fn edges() -> Vec<List<T>> {
        vec![List::default(), T::edges().into()]
    }
}

/// The order of Rust's `PartialOrd`.
struct Natural;

impl<T: PartialOrd> Ord<T> for Natural {
    fn lt(&self, _: &Cx, x: &T, y: &T) -> Result<i64, Error> {
        Ok((x < y) as i64)
    }
    fn le(&self, _: &Cx, x: &T, y: &T) -> Result<i64, Error> {
        Ok((x <= y) as i64)
    }
}

impl<K: Edge + PartialOrd, V: Edge> Edge for Dict<K, V> {
    fn edges() -> Vec<Dict<K, V>> {
        let pairs = (0..14).map(|i| (edge(i), edge(i + 1))).collect();
        vec![Dict::default(), tenon_std::dict::of(&Cx::new(), &Natural, pairs).expect("an order that gives no error")]
    }
}

macro_rules! tuple_edges {
    ($(($($a:ident $k:literal),*)),*) => {$(
        impl<$($a: Edge),*> Edge for ($($a,)*) {
            fn edges() -> Vec<($($a,)*)> {
                (0..14).map(|i| ($(edge::<$a>(i + $k),)*)).collect()
            }
        }
    )*};
}

tuple_edges!((A 0, B 1), (A 0, B 1, C 2), (A 0, B 1, C 2, D 3), (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11));

/// The `i`th value of `edges`, from the first again past the last.
pub fn edge<T: Edge>(i: i64) -> T {
    let mut all = T::edges();
    let k = i.rem_euclid(all.len() as i64) as usize;
    all.swap_remove(k)
}

/// `edge`, an error at 99.
pub fn edge_or<T: Edge>(cx: &Cx, i: i64) -> Result<T, Error> {
    cx.output("edge_or\n");
    unless(i, edge(i))
}

fn shown<T: Debug>(x: T) -> String {
    format!("{x:?}")
}

fn unless<T>(i: i64, x: T) -> Result<T, Error> {
    match i {
        99 => Err(Error::new("at 99")),
        _ => Ok(x),
    }
}

/// A program of the matrix, what it is on.
pub struct Case {
    pub name: String,
    pub source: String,
}

/// The library being made: the declarations, and the programs on them.
struct Host {
    lib: Library,
    decls: String,
    cases: Vec<Case>,
}

impl Host {
    /// Declares `(NAME REST`, its Rust path `path`, and gives its full name.
    fn declare(&mut self, name: &str, path: &str, rest: &str) -> &'static str {
        self.decls += &format!("# Of the matrix.\n(extern @rust crate::typed::{path} ({name} {rest}\n");
        format!("typed.{name}").leak()
    }

    fn case(&mut self, name: String, source: String) {
        self.cases.push(Case { name, source: format!("(import typed)\n(import @qualified std.dict)\n{}", source.trim_start_matches("(import carriers)\n")) });
    }
}

/// The expression of a value of the declared type `t` by the number `i`, and the definitions it
/// reads added to `defs`.
fn value(t: &str, i: &str, defs: &mut String) -> String {
    if let Some(x) = t.strip_suffix('?') {
        return format!("(pick {i} {})", value(x, i, defs));
    }
    if let Some(x) = t.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        let e = value(x, "i", defs);
        let name = format!("part_{}", defs.lines().count());
        *defs += &format!("(def ({name} i:num) {e})\n");
        return format!("(list.map {name} (places {i}))");
    }
    if let Some((k, v)) = t.strip_prefix("(dict.dict ").and_then(|t| t.strip_suffix(')')?.split_once(' ')) {
        return format!("(dict.of {})", value(&format!("[({k}, {v})]"), i, defs));
    }
    if let Some(x) = t.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        let (mut parts, mut depth) = (vec![String::new()], 0);
        for c in x.chars() {
            depth += match c {
                '(' | '[' => 1,
                ')' | ']' => -1,
                _ => 0,
            };
            match c {
                ',' if depth == 0 => parts.push(String::new()),
                c => parts.last_mut().unwrap().push(c),
            }
        }
        let parts: Vec<String> = parts.iter().map(|p| value(p.trim(), i, defs)).collect();
        return format!("({})", parts.join(", "));
    }
    match t {
        "light" => format!("(lit {i})"),
        t => format!("(edge_{t} {i})"),
    }
}

/// The functions of a Rust type a parameter is.
macro_rules! takes {
    ($($m:ident: $t:ty, $ds:expr;)*) => {
        $(pub mod $m {
            use super::*;
            pub fn last(x: $t) -> String {
                shown(x)
            }
            pub fn first(cx: &Cx, x: $t, i: i64) -> Result<String, Error> {
                cx.output("first\n");
                unless(i, shown(x))
            }
        })*

        fn register_takes(h: &mut Host) {
            $(for (k, d) in $ds.iter().enumerate() {
                let m = stringify!($m);
                let (f, g) = (format!("last_{m}_{k}"), format!("first_{m}_{k}"));
                let full = h.declare(&f, &format!("{m}::last"), &format!("x:{d}) text)"));
                h.lib.typed(full, typed!($m::last));
                let full = h.declare(&g, &format!("{m}::first"), &format!("x:{d} i:num) text)"));
                h.lib.typed(full, typed!($m::first));
                let mut defs = String::new();
                let (v, w) = (value(d, "i", &mut defs), value(d, "99", &mut defs));
                h.case(format!("{} for {d}", stringify!($t)), format!("{defs}(def (on x:{d} i:num) (({f} x), ({g} x i), ({f} x)))\n(def (run i:num) (on {v} i))\n(print (list.map run (places 16)))\n(print (i = 3 |> {v} |> {f}))\n({g} {w} 99)\n"));
            })*
        }
    };
}

/// The functions of a Rust type a result is.
macro_rules! gives {
    ($($g:ident: $t:ty, $ds:expr;)*) => {
        $(pub type $g = $t;)*

        fn register_gives(h: &mut Host) {
            $(for d in $ds.iter() {
                let (t, at) = (stringify!($t), stringify!($g));
                let (f, g) = (format!("gives_{}", h.cases.len()), format!("gives_or_{}", h.cases.len()));
                let full = h.declare(&f, &format!("edge::<crate::typed::{at}>"), &format!("i:num) {d})"));
                h.lib.typed(full, typed!(edge::<$g>));
                let full = h.declare(&g, &format!("edge_or::<crate::typed::{at}>"), &format!("i:num) {d})"));
                h.lib.typed(full, typed!(edge_or::<$g>));
                h.case(format!("gives {t} for {d}"), format!("(def (run i:num) (({f} i), ({g} i)))\n(print (list.map run (places 16)))\n({g} 99)\n"));
            })*
        }
    };
}

/// The functions of a Rust type a function parameter takes and gives.
macro_rules! steps {
    ($($m:ident: $t:ty, $ds:expr;)*) => {
        $(pub mod $m {
            use super::*;
            pub fn step<S: Step<$t, $t>>(cx: &Cx, f: &S, i: i64) -> Result<String, Error> {
                f.call(cx, edge(i)).map(shown)
            }
            pub fn many<S: Step<$t, $t>>(cx: &Cx, fs: &[S], i: i64) -> Result<List<String>, Error> {
                fs.iter().map(|f| f.call(cx, edge(i)).map(shown)).collect()
            }
            pub fn cond<C: Cond<$t>>(cx: &Cx, c: &C, i: i64) -> Result<i64, Error> {
                c.holds(cx, &edge(i)).map(i64::from)
            }
            pub fn tail(p: TailParam<$t>, q: TailParam<$t>, i: i64) -> Tail<$t> {
                match i % 3 {
                    0 => p.on(edge(i)),
                    _ => q.on(edge(i)),
                }
            }
            pub fn tail_or(_: &Cx, p: TailParam<$t>, i: i64) -> Result<Tail<$t>, Error> {
                unless(i, p.on(edge(i)))
            }
        })*

        fn register_steps(h: &mut Host) {
            $(for (k, d) in $ds.iter().enumerate() {
                let m = stringify!($m);
                let name = |f: &str| format!("{f}_{m}_{k}");
                let (step, many, cond, tail, tail_or) = (name("step"), name("many"), name("cond"), name("tail"), name("tail_or"));
                let full = h.declare(&step, &format!("{m}::step"), &format!("f:{d}->{d} i:num) text)"));
                h.lib.typed(full, typed!($m::step::<RunStep<$t, $t>>));
                let full = h.declare(&many, &format!("{m}::many"), &format!("f:{d}->{d}... i:num) [text])"));
                h.lib.typed(full, typed!($m::many::<RunStep<$t, $t>>));
                let full = h.declare(&cond, &format!("{m}::cond"), &format!("c:{d}->num i:num) num)"));
                h.lib.typed(full, typed!($m::cond::<RunCond<$t>>));
                let full = h.declare(&tail, &format!("{m}::tail"), &format!("@tail p:{d}->r @tail q:{d}->r i:num) r)"));
                h.lib.typed(full, typed!($m::tail));
                let full = h.declare(&tail_or, &format!("{m}::tail_or"), &format!("@tail p:{d}->r i:num) r)"));
                h.lib.typed(full, typed!($m::tail_or));
                let mut defs = String::new();
                let v = value(d, "1", &mut defs);
                h.case(
                    format!("a function on {} for {d}", stringify!($t)),
                    format!(
                        "{defs}(def (as_is x:{d}) x)\n(def (equal x:{d} y:{d}) x == y)\n(def (run seed:{d} i:num)\n  (({step} as_is i), (i |> ({many} as_is id (other seed))), (i |> ({many} as_is)), ({cond} (equal seed) i), ({tail} as_is id i), ({tail} (equal seed) (equal seed) i), ({tail_or} (equal seed) i)))\n(def (other y:{d} x:{d}) y)\n(print (list.map (run {v}) (places 16)))\n({tail_or} as_is 99)\n"
                    ),
                );
            })*
        }
    };
}

/// The integer types std declares, and the host's.
pub const INTS: [&str; 10] = ["num", "u8", "u16", "u32", "u64", "i8", "i16", "i32", "hour", "millis"];

/// The declared types `form` writes of each of `ds`, `_` standing for it.
fn of(form: &str, ds: &[&str]) -> Vec<String> {
    ds.iter().map(|d| form.replace('_', d)).collect()
}

/// The Rust type registered for the integer or float type `d`, as `install` writes it.
pub fn rust_of(d: &str) -> &str {
    match d {
        "num" => "i64",
        "hour" => "u64",
        "millis" => std::any::type_name::<Millis>(),
        "meters" => std::any::type_name::<Meters>(),
        d => d,
    }
}

/// The declared integer types of the Rust type `r`.
fn held(r: &str) -> Vec<&'static str> {
    INTS.into_iter().filter(|d| rust_of(d) == r).collect()
}

fn one(d: &str) -> Vec<String> {
    vec![d.to_string()]
}

takes! {
    t_u64: u64, of("_", &held("u64"));
    t_u8: u8, of("_", &held("u8"));
    t_u16: u16, of("_", &held("u16"));
    t_u32: u32, of("_", &held("u32"));
    t_i8: i8, of("_", &held("i8"));
    t_i16: i16, of("_", &held("i16"));
    t_i32: i32, of("_", &held("i32"));
    t_i64: i64, of("_", &held("i64"));
    t_f64: f64, one("f64");
    t_f32: f32, one("f32");
    t_millis: Millis, one("millis");
    t_meters: Meters, one("meters");
    t_label: Label, one("label");
    t_str: &str, one("text");
    t_string: String, one("text");
    t_arc: Arc<str>, one("text");
    t_mark: &Mark, one("mark");
    t_thing: &Thing, one("thing");
    o_u64: Option<u64>, of("_?", &held("u64"));
    o_u8: Option<u8>, of("_?", &held("u8"));
    o_u16: Option<u16>, of("_?", &held("u16"));
    o_u32: Option<u32>, of("_?", &held("u32"));
    o_i8: Option<i8>, of("_?", &held("i8"));
    o_i16: Option<i16>, of("_?", &held("i16"));
    o_i32: Option<i32>, of("_?", &held("i32"));
    o_i64: Option<i64>, of("_?", &held("i64"));
    o_f64: Option<f64>, one("f64?");
    o_f32: Option<f32>, one("f32?");
    o_millis: Option<Millis>, one("millis?");
    o_label: Option<Label>, one("label?");
    o_str: Option<&str>, one("text?");
    o_string: Option<String>, one("text?");
    o_arc: Option<Arc<str>>, one("text?");
    o_mark: Option<&Mark>, one("mark?");
    o_thing: Option<&Thing>, one("thing?");
    l_u64: List<u64>, of("[_]", &held("u64"));
    l_u8: List<u8>, of("[_]", &held("u8"));
    l_u16: List<u16>, of("[_]", &held("u16"));
    l_u32: List<u32>, of("[_]", &held("u32"));
    l_i8: List<i8>, of("[_]", &held("i8"));
    l_i16: List<i16>, of("[_]", &held("i16"));
    l_i32: List<i32>, of("[_]", &held("i32"));
    l_i64: List<i64>, of("[_]", &held("i64"));
    l_f64: List<f64>, one("[f64]");
    l_f32: List<f32>, one("[f32]");
    l_millis: List<Millis>, one("[millis]");
    l_string: List<String>, one("[text]");
    l_arc: List<Arc<str>>, one("[text]");
    l_mark: List<Mark>, one("[mark]");
    l_thing: List<Thing>, one("[thing]");
    lo_u64: List<Option<u64>>, of("[_?]", &held("u64"));
    lo_u8: List<Option<u8>>, one("[u8?]");
    lo_string: List<Option<String>>, one("[text?]");
    lo_thing: List<Option<Thing>>, one("[thing?]");
    ll_i32: List<List<i32>>, one("[[i32]]");
    ll_string: List<List<String>>, one("[[text]]");
    ll_mark: List<List<Mark>>, one("[[mark]]");
    ol_u32: Option<List<u32>>, one("[u32]?");
    ol_arc: Option<List<Arc<str>>>, one("[text]?");
    ol_thing: Option<List<Thing>>, one("[thing]?");
    oo_u8: Option<Option<u8>>, one("u8??");
    oo_str: Option<Option<&str>>, one("text??");
    oo_thing: Option<Option<&Thing>>, one("thing??");
    p_u64: (u64, &str), of("(_, text)", &held("u64"));
    p_u8: (u8, &str), one("(u8, text)");
    p_i16: (i16, String), one("(i16, text)");
    p_f32: (f32, u8), one("(f32, u8)");
    p_mark: (&Mark, Option<i8>), one("(mark, i8?)");
    p_thing: (&Thing, List<u16>), one("(thing, [u16])");
    p_things: (Option<&Thing>, List<Thing>), one("(thing?, [thing])");
    p_millis: (Millis, u8), one("(millis, u8)");
    op_str: Option<(&str, u32)>, one("(text, u32)?");
    op_i64: Option<(i64, f64)>, one("(num, f64)?");
    op_mark: Option<(&Mark, Arc<str>)>, one("(mark, text)?");
    op_thing: Option<(&Thing, Millis)>, one("(thing, millis)?");
    pp: ((u8, i8), Option<(String, Option<u16>)>), one("((u8, i8), (text, u16?)?)");
    p3: (i64, Option<i64>, List<i64>), one("(num, num?, [num])");
    p4: (u8, f64, Arc<str>, i64), one("(u8, f64, text, num)");
    p12: (u8, u16, u32, u64, i8, i16, i32, i64, f32, &str, Option<&Mark>, List<u8>), one("(u8, u16, u32, u64, i8, i16, i32, num, f32, text, mark?, [u8])");
    d_arc: Dict<Arc<str>, i64>, one("(dict.dict text num)");
    d_string: Dict<String, u8>, one("(dict.dict text u8)");
    d_f64: Dict<f64, List<String>>, one("(dict.dict f64 [text])");
    d_mark: Dict<i64, Mark>, one("(dict.dict num mark)");
    d_thing: Dict<String, Thing>, one("(dict.dict text thing)");
    dd: Dict<i64, Dict<String, i64>>, one("(dict.dict num (dict.dict text num))");
    ld: List<Dict<String, i64>>, one("[(dict.dict text num)]");
    od: Option<Dict<u8, i64>>, one("(dict.dict u8 num)?");
    pd: (Dict<String, i64>, u8), one("((dict.dict text num), u8)");
    p12_same: (i64, i64, i64, i64, i64, i64, i64, i64, f64, Arc<str>, Option<&Mark>, List<i64>), one("(num, num, num, num, num, num, num, num, f64, text, mark?, [num])");
}

steps! {
    s_u64: u64, of("_", &held("u64"));
    s_u8: u8, of("_", &held("u8"));
    s_u16: u16, of("_", &held("u16"));
    s_u32: u32, of("_", &held("u32"));
    s_i8: i8, of("_", &held("i8"));
    s_i16: i16, of("_", &held("i16"));
    s_i32: i32, of("_", &held("i32"));
    s_i64: i64, of("_", &held("i64"));
    s_f64: f64, one("f64");
    s_f32: f32, one("f32");
    s_millis: Millis, one("millis");
    s_meters: Meters, one("meters");
    s_label: Label, one("label");
    s_arc: Arc<str>, one("text");
    s_string: String, one("text");
    s_mark: Mark, one("mark");
    s_thing: Thing, one("thing");
    s_o_u8: Option<u8>, one("u8?");
    s_o_i64: Option<i64>, one("num?");
    s_o_string: Option<String>, one("text?");
    s_o_thing: Option<Thing>, one("thing?");
    s_l_i32: List<i32>, one("[i32]");
    s_l_mark: List<Mark>, one("[mark]");
    s_l_thing: List<Thing>, one("[thing]");
    s_lo_u8: List<Option<u8>>, one("[u8?]");
    s_ol_f32: Option<List<f32>>, one("[f32]?");
    s_d_arc: Dict<Arc<str>, i64>, one("(dict.dict text num)");
    s_d_string: Dict<String, Option<String>>, one("(dict.dict text text?)");
    s_d_thing: Dict<i16, Thing>, one("(dict.dict i16 thing)");
}

gives! {
    G1: u64, of("_", &held("u64"));
    G5: u8, of("_", &held("u8"));
    G6: u16, of("_", &held("u16"));
    G7: u32, of("_", &held("u32"));
    G8: i8, of("_", &held("i8"));
    G9: i16, of("_", &held("i16"));
    G10: i32, of("_", &held("i32"));
    G11: i64, of("_", &held("i64"));
    G12: f64, one("f64");
    G13: f32, one("f32");
    G14: Millis, one("millis");
    G15: Meters, one("meters");
    G16: Label, one("label");
    G17: Arc<str>, one("text");
    G18: String, one("text");
    G19: Mark, one("mark");
    G20: Thing, one("thing");
    G21: Option<u64>, of("_?", &held("u64"));
    G25: Option<u8>, of("_?", &held("u8"));
    G26: Option<u16>, of("_?", &held("u16"));
    G27: Option<u32>, of("_?", &held("u32"));
    G28: Option<i8>, of("_?", &held("i8"));
    G29: Option<i16>, of("_?", &held("i16"));
    G30: Option<i32>, of("_?", &held("i32"));
    G31: Option<i64>, of("_?", &held("i64"));
    G32: Option<f64>, one("f64?");
    G33: Option<f32>, one("f32?");
    G34: Option<Millis>, one("millis?");
    G35: Option<Arc<str>>, one("text?");
    G36: Option<String>, one("text?");
    G37: Option<Mark>, one("mark?");
    G38: Option<Thing>, one("thing?");
    G39: List<u64>, of("[_]", &held("u64"));
    G43: List<u8>, of("[_]", &held("u8"));
    G44: List<u16>, of("[_]", &held("u16"));
    G45: List<u32>, of("[_]", &held("u32"));
    G46: List<i8>, of("[_]", &held("i8"));
    G47: List<i16>, of("[_]", &held("i16"));
    G48: List<i32>, of("[_]", &held("i32"));
    G49: List<i64>, of("[_]", &held("i64"));
    G50: List<f64>, one("[f64]");
    G51: List<f32>, one("[f32]");
    G52: List<Arc<str>>, one("[text]");
    G53: List<String>, one("[text]");
    G54: List<Mark>, one("[mark]");
    G55: List<Thing>, one("[thing]");
    G56: List<Option<u8>>, one("[u8?]");
    G57: List<Option<Thing>>, one("[thing?]");
    G58: List<List<String>>, one("[[text]]");
    G59: List<List<i8>>, one("[[i8]]");
    G60: Option<List<u32>>, one("[u32]?");
    G61: Option<List<Thing>>, one("[thing]?");
    G62: Option<Option<u16>>, one("u16??");
    G63: Option<Option<Thing>>, one("thing??");
    G64: (i64, String), one("(num, text)");
    G65: (u8, String), one("(u8, text)");
    G66: (Mark, Option<i8>), one("(mark, i8?)");
    G67: (Thing, List<u16>), one("(thing, [u16])");
    G68: (Millis, u8), one("(millis, u8)");
    G69: Option<(String, u8)>, one("(text, u8)?");
    G70: Option<(Thing, i64)>, one("(thing, num)?");
    G71: Option<(Mark, Millis)>, one("(mark, millis)?");
    G72: ((u8, i8), Option<(String, Option<u16>)>), one("((u8, i8), (text, u16?)?)");
    G73: (i64, Option<i64>, List<i64>), one("(num, num?, [num])");
    G74: (u8, f64, Arc<str>, i64), one("(u8, f64, text, num)");
    G75: (u8, u16, u32, u64, i8, i16, i32, i64, f32, String, Option<Mark>, List<u8>), one("(u8, u16, u32, u64, i8, i16, i32, num, f32, text, mark?, [u8])");
    G76: (u8, u16, u32, u64, i8, i16, i32, i64, f32, Arc<str>, Option<Mark>, List<u8>), one("(u8, u16, u32, u64, i8, i16, i32, num, f32, text, mark?, [u8])");
    G77: Dict<Arc<str>, i64>, one("(dict.dict text num)");
    G78: Dict<String, List<String>>, one("(dict.dict text [text])");
    G79: Dict<f64, Thing>, one("(dict.dict f64 thing)");
    G80: Option<Dict<String, Dict<i8, String>>>, one("(dict.dict text (dict.dict i8 text))?");
}

// Functions generic over types, registered at `Value`.

pub fn keep<A>(x: A) -> A {
    x
}

pub fn swap<A, B>(x: A, y: B) -> (B, A) {
    (y, x)
}

pub fn take_ref<A>(_: &A) -> i64 {
    7
}

pub fn copy_of<A: Clone>(x: &A) -> A {
    x.clone()
}

pub fn len<A>(l: List<A>) -> i64 {
    l.len() as i64
}

pub fn len_ref<A>(l: &List<A>) -> i64 {
    l.len() as i64
}

pub fn turned<A>(mut l: List<A>) -> List<A> {
    l.reverse();
    l
}

pub fn lens<A>(l: List<List<A>>) -> List<i64> {
    l.iter().map(|l| l.len() as i64).collect()
}

pub fn has<A>(x: Option<A>) -> i64 {
    x.is_some() as i64
}

pub fn has_ref<A>(x: Option<&A>) -> i64 {
    x.is_some() as i64
}

pub fn opt_len_ref<A>(x: Option<&List<A>>) -> Option<i64> {
    x.map(|l| l.len() as i64)
}

pub fn or<A>(x: Option<A>, y: A) -> A {
    x.unwrap_or(y)
}

pub fn no<A>(i: i64) -> Option<A> {
    assert!(i != 99);
    None
}

pub fn no_list<A>(_: i64) -> Option<List<A>> {
    Some(List::default())
}

pub fn with_num<A>(x: (A, i64)) -> (i64, A) {
    (x.1, x.0)
}

pub fn ref_with_str<A>(x: (&A, &str)) -> String {
    x.1.to_string()
}

pub fn opt_with_num<A>(x: Option<(A, i64)>) -> Option<(String, A)> {
    x.map(|(x, n)| (n.to_string(), x))
}

pub fn opt_ref_with_num<A>(x: Option<(&A, i64)>) -> i64 {
    x.map_or(0, |x| x.1)
}

pub fn opt_list<A>(x: Option<List<A>>) -> List<Option<A>> {
    x.unwrap_or_default().into_iter().map(Some).collect()
}

pub fn pair_lists<A>(x: (List<A>, List<i64>)) -> Option<(List<A>, i64)> {
    x.1.first().copied().map(|n| (x.0, n))
}

pub fn values_of<A>(d: Dict<String, A>) -> Dict<String, A> {
    d
}

pub fn on_values<A, B, S: Step<A, B>>(cx: &Cx, f: &S, x: A) -> Result<B, Error> {
    f.call(cx, x)
}

pub fn on_opt<A, S: Step<Option<A>, List<i64>>>(cx: &Cx, f: &S, x: A) -> Result<List<i64>, Error> {
    f.call(cx, Some(x))
}

pub fn if_held<A, C: Cond<List<A>>>(cx: &Cx, c: &C, x: List<A>) -> Result<i64, Error> {
    Ok(c.holds(cx, &x)? as i64)
}

pub fn some_tail<A>(p: TailParam<Option<A>>, x: A) -> Tail<Option<A>> {
    p.on(Some(x))
}

type V = Value;

macro_rules! generics {
    ($($f:ident::<$($a:ty),*>, $rest:expr, $call:expr;)*) => {
        fn register_generics(h: &mut Host) {
            let long = format!("({})", vec!["num"; 13].join(", "));
            for t in ["num", "i16", "f64", "millis", "text", "label", "mark", "thing", "num?", "thing?", "[text]", "[thing]", "(thing, num)", "light", &long] {
                $({
                    let f = stringify!($f);
                    let (name, any) = (format!("{f}_{}", h.cases.len()), format!("{f}_any_{}", h.cases.len()));
                    let full = h.declare(&name, f, &$rest.replace('_', t));
                    h.lib.typed(full, typed!($f::<$($a),*>));
                    let full = h.declare(&any, f, &$rest.replace('_', "a"));
                    h.lib.typed(full, typed!($f::<$($a),*>));
                    let call = |f: &str| $call.replace('_', "v").replace('@', f);
                    // Only a declared type tells that of a result no argument has.
                    let used = match $call.contains('_') {
                        true => format!("({}), ({}), ({})", call(&name), call(&any), call(&name)),
                        false => format!("({}), v", call(&name)),
                    };
                    let mut defs = String::new();
                    let v = value(t, "i", &mut defs);
                    h.case(format!("{f} of {t}"), format!("{defs}(def (on v:{t}) ({used}))\n(def (run i:num) (on {v}))\n(print (list.map run (places 3)))\n"));
                })*
            }
        }
    };
}

generics! {
    keep::<V>, "x:_) _)", "@ _";
    swap::<V, V>, "x:_ y:[_]) ([_], _))", "@ _ (one _)";
    take_ref::<V>, "x:_) num)", "@ _";
    copy_of::<V>, "x:_) _)", "@ _";
    len::<V>, "x:[_]) num)", "@ (one _)";
    len_ref::<V>, "x:[_]) num)", "@ (one _)";
    turned::<V>, "x:[_]) [_])", "@ (one _)";
    lens::<V>, "x:[[_]]) [num])", "@ (one (one _))";
    has::<V>, "x:_?) num)", "@ (some _)";
    has_ref::<V>, "x:_?) num)", "@ (some _)";
    opt_len_ref::<V>, "x:[_]?) num?)", "@ (some (one _))";
    or::<V>, "x:_? y:_) _)", "@ none _";
    no::<V>, "i:num) _?)", "@ 3";
    no_list::<V>, "i:num) [_]?)", "@ 3";
    with_num::<V>, "x:(_, num)) (num, _))", "@ (_, 259)";
    ref_with_str::<V>, "x:(_, text)) text)", "@ (_, \"é\")";
    opt_with_num::<V>, "x:(_, num)?) (text, _)?)", "@ (some (_, 259))";
    opt_ref_with_num::<V>, "x:(_, num)?) num)", "@ (some (_, 255))";
    opt_list::<V>, "x:[_]?) [_?])", "@ (some (one _))";
    pair_lists::<V>, "x:([_], [num])) ([_], num)?)", "@ ((one _), (one 65537))";
    values_of::<V>, "x:(dict.dict text _)) (dict.dict text _))", "@ (dict.of (one (\"é\", _)))";
    on_values::<V, V, RunStep<V, V>>, "f:_->_ x:_) _)", "@ id _";
    on_opt::<V, RunStep<Option<V>, List<i64>>>, "f:_?->[num] x:_) [num])", "@ (case some 259 none 0 |> one) _";
    if_held::<V, RunCond<List<V>>>, "c:[_]->num x:[_]) num)", "@ (any 1) (one _)";
    some_tail::<V>, "@tail p:_?->num x:_) num)", "@ (case some 1 none 0) _";
}

/// Programs on what calls a host function without an argument written for it, or gives it
/// dictionaries.
const OTHERS: [(&str, &str); 6] = [
    ("a literal of a String", "(print 7q 255q)\nx = 12q\n(x + 1)\n"),
    ("a conversion by @convert", "(print (last_t_mark_0 (places 3 |> (list.index 2) |> (case some id none 0))) (last_t_mark_0 (edge_num 11)))\n(def (f n:num) (last_t_mark_0 n))\n(f 300)\n"),
    ("the dictionary of each argument", "(shown_all 1 \"é\" (edge_thing 2) (some (edge_millis 3)) (one 1))\n(def (f x:thing) (shown_all x x))\n(f (edge_thing 1))\n"),
    ("a constraint on a part", "(def (f x:thing y:thing) ((within (some (x, 259)) y), (both_same (some x) (some y)), (both_same none (some y)), (within none y)))\n(print (f (edge_thing 1) (edge_thing 1)) (f (edge_thing 1) (edge_thing 2)) (within (some ((some 1), 2)) (some 1)))\n"),
    ("structural eq and show by carrier", include_str!("../plain/carriers_prog.tn")),
    ("a text held as a String", include_str!("names.tn")),
];

const TYPES: &str = "\
(import std.num)
(import std.io)
(import std.opt)
(import std.list)
(import std.pipe)
(import @qualified std.dict)

(def @export @junction (apply step x) (step x))

# A foreign type stored directly.
(foreign @clone @rust crate::typed::Mark mark obj)
(impl (eq mark) (extern @rust crate::typed::same::<crate::typed::Mark> @pure (== x:mark y:mark) num))
(impl (show mark) (extern @rust crate::typed::show::<crate::typed::Mark> @pure (show x:mark) text))
# A foreign type held in an Rc.
(foreign @rust crate::typed::Thing thing obj)
(impl (eq thing) (extern @rust crate::typed::same::<crate::typed::Thing> @pure (== x:thing y:thing) num))
(impl (show thing) (extern @rust crate::typed::show::<crate::typed::Thing> @pure (show x:thing) text))
# A number held as a u64 is.
(foreign @rust u64 hour word)
(impl (eq hour) (extern @rust crate::typed::same_hour @pure (== x:hour y:hour) num))
(impl (show hour) (extern @rust crate::typed::show_hour @pure (show x:hour) text))
# A number of a type of the host's own.
(foreign @rust crate::typed::Millis millis word)
(impl (eq millis) (extern @rust crate::typed::same_millis @pure (== x:millis y:millis) num))
(impl (show millis) (extern @rust crate::typed::show_millis @pure (show x:millis) text))
# A float of a type of the host's own.
(foreign @rust crate::typed::Meters meters float)
(impl (eq meters) (extern @rust crate::typed::same_meters @pure (== x:meters y:meters) num))
(impl (show meters) (extern @rust crate::typed::show_meters @pure (show x:meters) text))
# A text of a type of the host's own.
(foreign @rust crate::typed::Label label str)
(impl (eq label) (extern @rust crate::typed::same_label @pure (== x:label y:label) num))
(impl (show label) (extern @rust crate::typed::show_label @pure (show x:label) text))
# Ticks, a number.
(foreign @rust crate::typed::Tick tick word)
# The ticks n.
(extern @rust crate::typed::tick_of (tick_of n:num) tick)
(impl @structural (eq tick) (extern @rust crate::typed::same_tick @pure (== x:tick y:tick) num))
(impl @structural (show tick) (extern @rust crate::typed::show_tick @pure (show x:tick) text))
# A rate, a float.
(foreign @rust crate::typed::Rate rate float)
# The rate x.
(extern @rust crate::typed::rate_of (rate_of x:f64) rate)
(impl @structural (eq rate) (extern @rust crate::typed::same_rate @pure (== x:rate y:rate) num))
(impl @structural (show rate) (extern @rust crate::typed::show_rate @pure (show x:rate) text))
# A code, a text.
(foreign @rust crate::typed::Code code str)
# The code s.
(extern @rust crate::typed::code_of (code_of s:text) code)
(impl @structural (eq code) (extern @rust crate::typed::same_code @pure (== x:code y:code) num))
(impl @structural (show code) (extern @rust crate::typed::show_code @pure (show x:code) text))
# A name, a text held as a type of Rust's std.
(foreign @rust std::string::String name str)
# The name s.
(extern @rust crate::typed::name_of (name_of s:text) name)
(impl @structural (eq name) (extern @rust crate::typed::same_name @pure (== x:name y:name) num))
(impl @structural (show name) (extern @rust crate::typed::show_name @pure (show x:name) text))
# No light, or so much green.
(type @derive show light <green: num | red>)

# The numbers below n.
(extern @rust crate::typed::places (places n:num) [num])
# x, none for every fourth i.
(extern @rust crate::typed::pick (pick i:num x:a) a?)
# The digits of a literal with the suffix q, at most 255.
(extern @pure @rust crate::typed::q_of (q_of @literal digits) num)
(literal integer q typed.q_of)
# The mark of n.
(extern @rust crate::typed::mark_of (mark_of n:num) mark)
(def @export @convert (marked n) (mark_of n))
# Writes what show writes of each.
(extern @rust crate::typed::shown_all (shown_all xs:a...) where a: show)
# Whether y is in x, with a number below 256.
(extern @rust crate::typed::within (within x:(a, num)? y:a) num where a: eq)
# Whether x and y hold equal values, or none.
(extern @rust crate::typed::both_same (both_same x:a? y:a?) num where a: eq)
# A light, red for every fourth i.
(def (lit i:num) (pick (i + 3) i) |> (case some green none red))
";

pub fn places(n: i64) -> List<i64> {
    (0..n.min(16)).collect()
}

pub fn pick<A>(i: i64, x: A) -> Option<A> {
    (i % 4 != 0).then_some(x)
}

pub fn q_of(digits: String) -> Result<i64, Error> {
    digits.parse::<u8>().map(i64::from).map_err(|e| Error::new(format!("{digits}: {e}")))
}

pub fn mark_of(n: i64) -> Mark {
    Mark(n.to_string().into())
}

pub fn shown_all(cx: &Cx, xs: &[&dyn Apply<String>]) -> Result<(), Error> {
    let all: Result<Vec<String>, Error> = xs.iter().map(|x| x.apply(cx, 0)).collect();
    cx.output(&(all?.join("|") + "\n"));
    Ok(())
}

pub fn within<A, E: Eq<A>>(cx: &Cx, eq: &E, x: Option<(A, i64)>, y: A) -> Result<i64, Error> {
    match x {
        Some((x, n)) if eq.eq(cx, &x, &y)? != 0 => Ok(n),
        _ => Ok(0),
    }
}

pub fn both_same<A, E: Eq<A>>(cx: &Cx, eq: &E, x: Option<&A>, y: Option<A>) -> Result<i64, Error> {
    match (x, y) {
        (Some(x), Some(y)) => Ok((eq.eq(cx, x, &y)? != 0) as i64),
        (x, y) => Ok((x.is_none() && y.is_none()) as i64),
    }
}

pub fn same<T: Foreign>(x: &T, y: &T) -> i64 {
    x.same(y) as i64
}

pub fn show<T: Foreign>(x: &T) -> String {
    x.show()
}

pub fn same_hour(x: u64, y: u64) -> i64 {
    (x == y) as i64
}

pub fn show_hour(x: u64) -> String {
    format!("{x}h")
}

pub fn same_millis(x: Millis, y: Millis) -> i64 {
    (x.0 == y.0) as i64
}

pub fn show_millis(x: Millis) -> String {
    format!("{}ms", x.0)
}

pub fn same_meters(x: Meters, y: Meters) -> i64 {
    (x.0 == y.0) as i64
}

pub fn show_meters(x: Meters) -> String {
    format!("{:?}m", x.0)
}

pub fn same_label(x: Label, y: Label) -> i64 {
    (x.0 == y.0) as i64
}

pub fn show_label(x: Label) -> String {
    format!("<{}>", x.0)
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

pub fn same_code(x: Code, y: Code) -> i64 {
    (x.0 == y.0) as i64
}

pub fn show_code(x: Code) -> String {
    x.0
}

pub fn name_of(s: &str) -> String {
    s.to_string()
}

pub fn same_name(x: String, y: String) -> i64 {
    (x == y) as i64
}

pub fn show_name(x: String) -> String {
    x
}

/// A library `refused` of one function `f` declared `rest`, `@pure` before it, its code registered
/// by `code`.
pub fn refused(rest: &str, code: impl FnOnce(&mut Library)) -> Library {
    let mut l = Library::new("refused");
    let (pure, rest) = rest.strip_prefix("@pure ").map_or(("", rest), |r| ("@pure ", r));
    l.source("refused", format!("(import std.num)\n(import std.io)\n(import std.opt)\n(import std.list)\n(import typed)\n(rust crate::typed)\n# f.\n(extern {pure}@rust crate::typed::f (f {rest}\n").leak(), "one function");
    code(&mut l);
    l
}

macro_rules! given_ints {
    ($($t:ident),*) => {
        /// Each integer type of Rust, with what registers its `edge` as `f`.
        pub const GIVEN: &[(&str, fn(&mut Library))] = &[$((stringify!($t), |l| _ = l.typed("refused.f", as_f(edge::<$t>)))),*];
    };
}

given_ints!(u64, u8, u16, u32, i8, i16, i32, i64);

/// `f` registered at the path `refused` declares.
pub fn as_f<F>(f: F) -> tenon_lang::Named<F> {
    tenon_lang::Named { f, path: concat!(module_path!(), "::f") }
}

macro_rules! leaves {
    ($($d:ident $t:ty),*) => {
        /// The Rust types that hold the values of the declared types without parts.
        #[allow(non_camel_case_types)]
        pub mod leaf {
            $(pub type $d = $t;)*
        }

        fn register_edges(h: &mut Host) {
            $(let d = stringify!($d);
            let full = h.declare(&format!("edge_{d}"), &format!("edge::<crate::typed::leaf::{d}>"), &format!("i:num) {d})"));
            h.lib.typed(full, typed!(edge::<leaf::$d>));)*
        }
    };
}

leaves!(num core::primitive::i64, u8 core::primitive::u8, u16 core::primitive::u16, u32 core::primitive::u32, u64 core::primitive::u64, i8 core::primitive::i8, i16 core::primitive::i16, i32 core::primitive::i32, hour core::primitive::u64, millis super::Millis, f64 core::primitive::f64, f32 core::primitive::f32, meters super::Meters, text std::sync::Arc<str>, label super::Label, mark super::Mark, thing super::Thing);

/// The library and the programs on it.
pub fn library() -> (Library, Vec<Case>) {
    let mut h = Host { lib: Library::new("typed"), decls: TYPES.to_string(), cases: Vec::new() };
    h.lib.foreign::<Mark>(tenon_lang::rust_path!(Mark)).foreign::<Thing>(tenon_lang::rust_path!(Thing)).word::<u64>("hour", "u64");
    h.lib.word::<Millis>("millis", tenon_lang::rust_path!(Millis)).carried::<Meters>("meters", tenon_lang::rust_path!(Meters), Carrier::Float);
    h.lib.carried::<Label>("label", tenon_lang::rust_path!(Label), Carrier::Str);
    h.lib.typed("typed.(eq mark).==", typed!(same::<Mark>)).typed("typed.(show mark).show", typed!(show::<Mark>));
    h.lib.typed("typed.(eq thing).==", typed!(same::<Thing>)).typed("typed.(show thing).show", typed!(show::<Thing>));
    h.lib.typed("typed.(eq hour).==", typed!(same_hour)).typed("typed.(show hour).show", typed!(show_hour));
    h.lib.typed("typed.(eq millis).==", typed!(same_millis)).typed("typed.(show millis).show", typed!(show_millis));
    h.lib.typed("typed.(eq meters).==", typed!(same_meters)).typed("typed.(show meters).show", typed!(show_meters));
    h.lib.typed("typed.(eq label).==", typed!(same_label)).typed("typed.(show label).show", typed!(show_label));
    h.lib.word::<Tick>("tick", tenon_lang::rust_path!(Tick)).carried::<Rate>("rate", tenon_lang::rust_path!(Rate), Carrier::Float);
    h.lib.carried::<Code>("code", tenon_lang::rust_path!(Code), Carrier::Str).carried::<String>("name", "std::string::String", Carrier::Str);
    h.lib.typed("typed.tick_of", typed!(tick_of)).typed("typed.(eq tick).==", typed!(same_tick)).typed("typed.(show tick).show", typed!(show_tick));
    h.lib.typed("typed.rate_of", typed!(rate_of)).typed("typed.(eq rate).==", typed!(same_rate)).typed("typed.(show rate).show", typed!(show_rate));
    h.lib.typed("typed.code_of", typed!(code_of)).typed("typed.(eq code).==", typed!(same_code)).typed("typed.(show code).show", typed!(show_code));
    h.lib.typed("typed.name_of", typed!(name_of)).typed("typed.(eq name).==", typed!(same_name)).typed("typed.(show name).show", typed!(show_name));
    h.lib.typed("typed.places", typed!(places)).typed("typed.pick", typed!(pick::<Value>));
    h.lib.typed("typed.q_of", typed!(q_of)).typed("typed.mark_of", typed!(mark_of)).typed("typed.shown_all", typed!(shown_all));
    h.lib.typed("typed.within", typed!(within::<Value, RunDict>)).typed("typed.both_same", typed!(both_same::<Value, RunDict>));
    for (name, source) in OTHERS {
        h.case(name.to_string(), source.to_string());
    }
    register_edges(&mut h);
    register_takes(&mut h);
    register_steps(&mut h);
    register_gives(&mut h);
    register_generics(&mut h);
    let Host { mut lib, decls, cases } = h;
    lib.source("typed", decls.leak(), "every Rust type");
    (lib, cases)
}
