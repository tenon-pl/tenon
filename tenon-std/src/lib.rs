//! The language's own modules (`std/*.tn`) as a library (`library`): their sources, the
//! Rust code of the built-in functions they declare and of the implementations of their traits,
//! by full name, typed host functions generic in their dictionaries (`RunDict` in process, which
//! the Rust traits of `eq`, `ord`, `show`, `plus`, `arith`, `bitwise`, `zero`, `power` and `number` are
//! implemented for), and the Rust types of their foreign types. The `tenon` command
//! (`src/bin/tenon.rs`) runs programs with it alone.

/// The function `$f` of std's Rust with its path, for `Library::typed`.
macro_rules! named {
    ($($f:tt)*) => {
        tenon_lang::Named { f: $($f)*, path: concat!("tenon_std::", stringify!($($f)*)) }
    };
}

pub mod dict;
pub mod float;
pub mod int;
pub mod io;
pub mod list;
pub mod num;
pub mod opt;
pub mod pipe;
pub mod result;
pub mod sys;
pub mod text;

use tenon_lang::Value;
use tenon_lang::Library;
use tenon_lang::Carrier;
use tenon_lang::RunDict;
use tenon_lang::{RunCond, RunStep};
use std::sync::Arc;

pub use dict::Dict;
pub use list::List;

/// The sources of the language's modules, which every program opens, in the order they are
/// read: `opt` first, since `X?` is written in the others; a source settles the constraints of
/// its `def`s once read, so `num` and `io`, whose traits have the implementations the others use,
/// come next; `f64`, `text` and `dict`, which no library opens, last.
pub(crate) const SOURCES: [(&str, &str); 10] = [
    ("opt", include_str!("opt.tn")),
    ("num", include_str!("num.tn")),
    ("io", include_str!("io.tn")),
    ("result", include_str!("result.tn")),
    ("list", include_str!("list.tn")),
    ("pipe", include_str!("pipe.tn")),
    ("flow", include_str!("flow.tn")),
    ("f64", include_str!("f64.tn")),
    ("text", include_str!("text.tn")),
    ("dict", include_str!("dict.tn")),
];

/// The module of the library `sys::library`, and what it is.
pub(crate) const SYS: (&str, &str) = ("sys", "files, standard input and arguments");

/// The language's modules every program opens.
const OPENED: [&str; 7] = ["opt", "list", "pipe", "flow", "num", "io", "result"];

tenon_lang::run_dict! {
    impl<A> num::Eq<A> {
        fn eq(x: &A, y: &A) -> i64;
    }
    impl<A> num::Ord<A> {
        fn lt(x: &A, y: &A) -> i64;
        fn le(x: &A, y: &A) -> i64;
    }
    impl<A> num::Plus<A> {
        fn add(x: &A, y: &A) -> A;
    }
    impl<A> num::Arith<A> {
        fn sub(x: &A, y: &A) -> A;
        fn mul(x: &A, y: &A) -> A;
        fn div(x: &A, y: &A) -> A;
        fn rem(x: &A, y: &A) -> A;
        fn neg(x: &A) -> A;
    }
    impl<A> num::Bitwise<A> {
        fn and(x: &A, y: &A) -> A;
        fn or(x: &A, y: &A) -> A;
        fn xor(x: &A, y: &A) -> A;
        fn shl(x: &A, n: &A) -> A;
        fn shr(x: &A, n: &A) -> A;
        fn not(x: &A) -> A;
    }
    impl<A> io::Show<A> {
        fn show(x: &A) -> Arc<str>;
    }
    impl<A> num::Zero<A> {
        fn zero() -> A;
    }
    impl<A> num::Power<A> {
        fn abs(x: &A) -> A;
        fn pow(x: &A, n: &A) -> A;
    }
    impl<A> num::Number<A> {
        fn bits(x: &A) -> i64;
        fn value(x: &A) -> f64;
        fn kind(x: &A) -> i64;
    }
}

/// The type `$n` of `num`, held by the Rust integer `$t`, and its implementations and functions,
/// whose Rust is `int::$t`.
macro_rules! int_types {
    ($l:ident, $($n:ident $t:ident,)*) => {$(
        $l.word::<$t>(stringify!($n), stringify!($t));
        $l.typed(concat!("num.(eq ", stringify!($n), ").=="), named!(int::$t::eq));
        $l.typed(concat!("num.(ord ", stringify!($n), ").<"), named!(int::$t::lt));
        $l.typed(concat!("num.(ord ", stringify!($n), ").<="), named!(int::$t::le));
        $l.typed(concat!("num.(plus ", stringify!($n), ").+"), named!(int::$t::add));
        $l.typed(concat!("num.(arith ", stringify!($n), ").-"), named!(int::$t::sub));
        $l.typed(concat!("num.(arith ", stringify!($n), ").*"), named!(int::$t::mul));
        $l.typed(concat!("num.(arith ", stringify!($n), ")./"), named!(int::$t::div));
        $l.typed(concat!("num.(arith ", stringify!($n), ").%"), named!(int::$t::rem));
        $l.typed(concat!("@prefix num.(arith ", stringify!($n), ").-"), named!(int::$t::neg));
        $l.typed(concat!("num.(bitwise ", stringify!($n), ").&"), named!(int::$t::and));
        $l.typed(concat!("num.(bitwise ", stringify!($n), ").|"), named!(int::$t::or));
        $l.typed(concat!("num.(bitwise ", stringify!($n), ").^"), named!(int::$t::xor));
        $l.typed(concat!("num.(bitwise ", stringify!($n), ").<<"), named!(int::$t::shl));
        $l.typed(concat!("num.(bitwise ", stringify!($n), ").>>"), named!(int::$t::shr));
        $l.typed(concat!("@prefix num.(bitwise ", stringify!($n), ").~"), named!(int::$t::not));
        $l.typed(concat!("io.(show ", stringify!($n), ").show"), named!(int::$t::show));
        $l.typed(concat!("num.(number ", stringify!($n), ").bits"), named!(int::$t::bits));
        $l.typed(concat!("num.(number ", stringify!($n), ").float_value"), named!(int::$t::value));
        $l.typed(concat!("num.(number ", stringify!($n), ").kind"), named!(int::$t::kind));
        $l.typed(concat!("num.", stringify!($n)), named!(int::$t::to::<Value, RunDict>));
        $l.typed(concat!("num.(zero ", stringify!($n), ").zero"), named!(int::$t::zero));
        $l.typed(concat!("num.(power ", stringify!($n), ").abs"), named!(int::$t::abs));
        $l.typed(concat!("num.(power ", stringify!($n), ").pow"), named!(int::$t::pow));
    )*};
}

/// The functions of the literals with the suffix of each type.
macro_rules! int_literals {
    ($l:ident, $($t:ident)*) => {$(
        $l.typed(concat!("num.", stringify!($t), "_literal"), named!(int::$t::literal));
    )*};
}

/// The language's modules as a library, which a host installs first where its programs use them.
pub fn library() -> Library {
    let mut l = Library::new("std");
    for (module, text) in SOURCES {
        l.source(module, text, "the language");
    }
    for module in OPENED {
        l.opens(module);
    }
    l.optional(SYS.0, SYS.1);
    int_types!(l, num i64, u8 u8, u16 u16, u32 u32, u64 u64, i8 i8, i16 i16, i32 i32,);
    int_literals!(l, u8 u16 u32 u64 i8 i16 i32);
    l.carried::<f64>("f64", "f64", Carrier::Float);
    l.carried::<Arc<str>>("text", "std::sync::Arc<str>", Carrier::Str);
    l.foreign::<list::Values>("tenon_std::List<$a>");
    l.foreign::<dict::Values>("tenon_std::Dict<$k, $v>");
    l.typed("@prefix num.!", named!(num::not));
    l.typed("num.div", named!(num::div));
    l.typed("num.(eq f64).==", named!(float::eq));
    l.typed("num.(ord f64).<", named!(float::less));
    l.typed("num.(ord f64).<=", named!(float::le));
    l.typed("num.(plus f64).+", named!(float::add));
    l.typed("num.(arith f64).-", named!(float::sub));
    l.typed("num.(arith f64).*", named!(float::mul));
    l.typed("num.(arith f64)./", named!(float::div));
    l.typed("num.(arith f64).%", named!(float::rem));
    l.typed("@prefix num.(arith f64).-", named!(float::neg));
    l.typed("io.(show f64).show", named!(float::show));
    l.typed("num.inf", named!(float::inf));
    l.typed("num.nan", named!(float::nan));
    l.typed("num.(number f64).bits", named!(float::bits));
    l.typed("num.(number f64).float_value", named!(float::value));
    l.typed("num.(number f64).kind", named!(float::kind));
    l.typed("num.f64", named!(float::to::<Value, RunDict>));
    l.typed("num.(zero f64).zero", named!(float::zero));
    l.typed("num.(power f64).abs", named!(float::abs));
    l.typed("num.(power f64).pow", named!(float::pow));
    l.carried::<f32>("f32", "f32", Carrier::Float);
    l.typed("num.(eq f32).==", named!(float::f32::eq));
    l.typed("num.(ord f32).<", named!(float::f32::less));
    l.typed("num.(ord f32).<=", named!(float::f32::le));
    l.typed("num.(plus f32).+", named!(float::f32::add));
    l.typed("num.(arith f32).-", named!(float::f32::sub));
    l.typed("num.(arith f32).*", named!(float::f32::mul));
    l.typed("num.(arith f32)./", named!(float::f32::div));
    l.typed("num.(arith f32).%", named!(float::f32::rem));
    l.typed("@prefix num.(arith f32).-", named!(float::f32::neg));
    l.typed("io.(show f32).show", named!(float::f32::show));
    l.typed("num.f32_literal", named!(float::f32::literal));
    l.typed("num.(number f32).bits", named!(float::f32::bits));
    l.typed("num.(number f32).float_value", named!(float::f32::value));
    l.typed("num.(number f32).kind", named!(float::f32::kind));
    l.typed("num.f32", named!(float::f32::to::<Value, RunDict>));
    l.typed("num.(zero f32).zero", named!(float::f32::zero));
    l.typed("num.(power f32).abs", named!(float::f32::abs));
    l.typed("num.(power f32).pow", named!(float::f32::pow));
    l.typed("num.min", named!(num::min::<Value, RunDict>));
    l.typed("num.max", named!(num::max::<Value, RunDict>));
    l.typed("f64.round", named!(float::round));
    l.typed("f64.floor", named!(float::floor));
    l.typed("f64.ceil", named!(float::ceil));
    l.typed("f64.sqrt", named!(float::sqrt));
    l.typed("f64.exp", named!(float::exp));
    l.typed("f64.ln", named!(float::ln));
    l.typed("text.length", named!(text::length));
    l.typed("text.split", named!(text::split));
    l.typed("text.join", named!(text::join));
    l.typed("text.find", named!(text::find));
    l.typed("text.slice", named!(text::slice));
    l.typed("text.reverse", named!(text::reverse));
    l.typed("text.take", named!(text::take));
    l.typed("text.drop", named!(text::drop));
    l.typed("text.upper", named!(text::upper));
    l.typed("text.lower", named!(text::lower));
    l.typed("text.trim", named!(text::trim));
    l.typed("text.starts_with", named!(text::starts_with));
    l.typed("text.ends_with", named!(text::ends_with));
    l.typed("text.contains", named!(text::contains));
    l.typed("text.replace", named!(text::replace));
    l.typed("text.lines", named!(text::lines));
    l.typed("text.repeat", named!(text::repeat));
    l.typed("text.parse", named!(text::parse));
    l.typed("text.parse_f64", named!(text::parse_f64));
    l.typed("text.hex", named!(text::hex::<Value, RunDict, RunDict>));
    l.typed("text.bin", named!(text::bin::<Value, RunDict, RunDict>));
    l.typed("text.fixed", named!(text::fixed));
    l.typed("num.if", named!(pipe::if_then::<Value, RunCond<Value>>));
    l.typed("io.(eq text).==", named!(num::eq_text));
    l.typed("num.(eq [a]).==", named!(num::eq_list::<Value, RunDict>));
    l.typed("num.(eq a?).==", named!(num::eq_opt::<Value, RunDict>));
    l.typed("io.(plus text).+", named!(num::concat_text));
    l.typed("io.(ord text).<", named!(num::less_text));
    l.typed("io.(ord text).<=", named!(num::le_text));
    l.typed("io.(show text).show", named!(io::show_text));
    l.typed("io.(zero text).zero", named!(io::zero_text));
    l.typed("io.(show [a]).show", named!(io::show_list::<Value, RunDict>));
    l.typed("io.(show a?).show", named!(io::show_opt::<Value, RunDict>));
    l.typed("io.of_literal", named!(io::of_literal));
    l.typed("io.print", named!(io::print));
    l.typed("io.assert", named!(io::assert));
    l.typed("result.must", named!(result::must::<Value, Value, RunDict>));
    l.typed("result.check", named!(result::check::<Value, Value, RunDict>));
    l.typed("list.filter", named!(list::filter::<Value, RunCond<Value>>));
    l.typed("list.any", named!(list::any::<Value, RunCond<Value>>));
    l.typed("list.all", named!(list::all::<Value, RunCond<Value>>));
    l.typed("list.empty", named!(list::empty::<Value>));
    l.typed("list.index", named!(list::index::<Value>));
    l.typed("list.distinct", named!(list::distinct::<Value, RunDict>));
    l.typed("list.map", named!(list::map::<Value, Value, RunStep<Value, Value>>));
    l.typed("list.flat_map", named!(list::flat_map::<Value, Value, RunStep<Value, List<Value>>>));
    l.typed("list.filter_map", named!(list::filter_map::<Value, Value, RunStep<Value, Option<Value>>>));
    l.typed("list.one", named!(list::one::<Value>));
    l.typed("list.concat", named!(list::concat::<Value>));
    l.typed("list.push", named!(list::push::<Value>));
    l.typed("list.(plus [a]).+", named!(list::concat::<Value>));
    l.typed("list.length", named!(list::length::<Value>));
    l.typed("list.(zero [a]).zero", named!(list::empty::<Value>));
    l.typed("list.fold", named!(list::fold::<Value, Value, RunStep<(Value, Value), Value>>));
    l.typed("list.reverse", named!(list::reverse::<Value>));
    l.typed("list.take", named!(list::take::<Value>));
    l.typed("list.drop", named!(list::drop::<Value>));
    l.typed("list.slice", named!(list::slice::<Value>));
    l.typed("list.enumerate", named!(list::enumerate::<Value>));
    l.typed("list.range", named!(list::range));
    l.typed("list.zip", named!(list::zip::<Value, Value>));
    l.typed("list.find", named!(list::find::<Value, RunCond<Value>>));
    l.typed("list.last", named!(list::last::<Value>));
    l.typed("list.contains", named!(list::contains::<Value, RunDict>));
    l.typed("list.starts_with", named!(list::starts_with::<Value, RunDict>));
    l.typed("list.ends_with", named!(list::ends_with::<Value, RunDict>));
    l.typed("list.count", named!(list::count::<Value, RunCond<Value>>));
    l.typed("list.sum", named!(list::sum::<Value, RunDict, RunDict>));
    l.typed("list.min", named!(list::min::<Value, RunDict>));
    l.typed("list.max", named!(list::max::<Value, RunDict>));
    l.typed("list.sort", named!(list::sort::<Value, RunDict>));
    l.typed("list.sort_by", named!(list::sort_by::<Value, Value, RunDict, RunStep<Value, Value>>));
    l.typed("list.group_by", named!(list::group_by::<Value, Value, RunDict, RunStep<Value, Value>>));
    l.typed("dict.of", named!(dict::of::<Value, Value, RunDict>));
    l.typed("dict.get", named!(dict::get::<Value, Value, RunDict>));
    l.typed("dict.put", named!(dict::put::<Value, Value, RunDict>));
    l.typed("dict.remove", named!(dict::remove::<Value, Value, RunDict>));
    l.typed("dict.length", named!(dict::length::<Value, Value>));
    l.typed("dict.entries", named!(dict::entries::<Value, Value>));
    l.typed("dict.keys", named!(dict::keys::<Value, Value>));
    l.typed("dict.values", named!(dict::values::<Value, Value>));
    l.typed("dict.(eq (dict k v)).==", named!(dict::eq::<Value, Value, RunDict, RunDict>));
    l.typed("dict.(show (dict k v)).show", named!(dict::show::<Value, Value, RunDict, RunDict>));
    l.typed("opt.then", named!(opt::then::<Value, Value, RunStep<Value, Option<Value>>>));
    l.typed("opt.is_some", named!(opt::is_some::<Value>));
    l.typed("pipe.id", named!(pipe::id::<Value>));
    l.typed("pipe.union", named!(pipe::union::<Value, Value, RunStep<List<Value>, List<Value>>>));
    l.typed("pipe.first", named!(pipe::first::<Value, RunDict, RunStep<List<Value>, List<Value>>>));
    l.typed("pipe.same", named!(pipe::same::<Value, RunDict>));
    l
}
