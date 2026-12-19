//! The errors of building a crate `tenonc` wrote, read from Cargo's `--message-format=json`: an
//! error inside the call of a library's Rust function (`rt::wrap(..).ok("M.NAME")`, or `.named`) is written as
//! the `extern` item whose Rust function does not fit its declaration and why, once per item and
//! reason, without the errors that follow from one already written, at the place of a name that is a
//! type variable where that is the reason; an error in the check of a
//! foreign type (`generate::CHECK`) as the `foreign` item whose Rust type does not fit and the
//! first reason, without the errors the type may cause elsewhere in the generated code; any other
//! message as the Rust compiler renders it.

use std::path::Path;

use serde_json::Value;
use crate::generate::CHECK;
use tenon_lang::ir::{DeclaredType, ParamRep, Ty, declared_type, extern_decl, extern_path, type_var};
use tenon_lang::{Carrier, Full, OfLiteral, Param, Position, Sig};

mod rust_type;
use rust_type::RustType;

/// What to write to stderr for the messages of `json` (Cargo's output, a JSON value per line) on
/// the target whose source is the file `src` holding `text`, and the number of errors written.
pub fn diagnose(json: &str, src: &Path, text: &str) -> (String, usize) {
    let (calls, checks) = (calls(text), checks(text));
    let src = canonical(src);
    let messages: Vec<Value> = json.lines().filter_map(|l| serde_json::from_str(l).ok()).filter(|v: &Value| v["reason"] == "compiler-message" && matches!(v["message"]["level"].as_str(), Some("error" | "warning"))).collect();
    let ours = |v: &Value| v["message"]["level"] == "error" && v["target"]["src_path"].as_str().is_some_and(|p| canonical(Path::new(p)) == src);
    let mut unfit: Vec<(Full, String)> = Vec::new();
    for v in messages.iter().filter(|v| ours(v)) {
        let Some((full, why)) = place(&v["message"], true).and_then(|at| unfit_type(&checks, at, &v["message"])) else { continue };
        match unfit.iter_mut().find(|(f, _)| *f == full) {
            // A type without a size can implement nothing the others ask for.
            Some((_, w)) if no_size(&v["message"]) => *w = why,
            Some(_) => {}
            None => unfit.push((full, why)),
        }
    }
    let mut out = String::new();
    let mut seen: Vec<String> = Vec::new();
    let mut named: Vec<&str> = Vec::new();
    let call_at = |at: usize| calls.iter().filter(|c| c.span.0 <= at && at <= c.span.1).min_by_key(|c| c.span.1 - c.span.0);
    let label = |m: &Value| primary(m).and_then(|s| s["label"].as_str().map(String::from)).unwrap_or_default();
    let counts = |r: &Reasons<String>| r.whys.iter().any(|w| w.contains(COUNT));
    // With another number of parameters each is taken for the next one's.
    let miscounted = |m: &Value| {
        let (at, c) = place(m, true).and_then(|at| Some((at, call_at(at)?)))?;
        counts(&explained(c, at, m, &label(m))).then_some(&*c.name)
    };
    let miscounted: Vec<&str> = messages.iter().filter(|v| ours(v)).filter_map(|v| miscounted(&v["message"])).collect();
    let mut errors = 0;
    for v in &messages {
        let m = &v["message"];
        let error = m["level"] == "error";
        let at = place(m, true).filter(|_| ours(v));
        let check = at.and_then(|at| checks.iter().find(|c| c.within(at)));
        let call = at.and_then(call_at);
        let texts = match (check, call) {
            (Some(c), _) => match (unfit.iter().find(|(f, _)| *f == c.full), place(m, false).and_then(|at| checks.iter().find(|c| c.within(at)))) {
                (Some((_, why)), _) => vec![format!("{why}\n")],
                (None, Some(first)) => vec![format!("{}\n", one_type(first, c))],
                (None, None) => vec![m["rendered"].as_str().unwrap_or_default().to_string()],
            },
            (None, Some(c)) if unfit.iter().any(|(f, _)| names_type(c.sig, *f)) => continue,
            (None, Some(c)) if at.is_some_and(|at| at > c.end) && named.contains(&&*c.name) => continue,
            (None, Some(c)) if at.is_none_or(|at| at <= c.end) => {
                let r = explained(c, at.unwrap_or(0), m, &label(m));
                let first = !named.contains(&&*c.name);
                if r.follows && !first || miscounted.contains(&&*c.name) && !(first && counts(&r)) || !r.told && !unfit.is_empty() {
                    continue;
                }
                named.push(&c.name);
                r.whys.into_iter().map(|w| w + "\n").collect()
            }
            _ if ours(v) && !unfit.is_empty() => continue,
            _ if error && m["spans"].as_array().is_some_and(|s| s.is_empty()) => continue,
            _ => vec![m["rendered"].as_str().unwrap_or_default().to_string()],
        };
        for text in texts {
            if !seen.contains(&text) {
                errors += error as usize;
                out += &text;
                seen.push(text);
            }
        }
    }
    (out, errors)
}

/// The span of the message `m` the compiler points at.
fn primary(m: &Value) -> Option<&Value> {
    m["spans"].as_array()?.iter().find(|s| s["is_primary"] == true)
}

/// The byte the message `m` points at, or the first it mentions besides.
fn place(m: &Value, primary: bool) -> Option<usize> {
    let span = m["spans"].as_array()?.iter().find(|s| (s["is_primary"] == true) == primary)?;
    Some(span["byte_start"].as_u64()? as usize)
}

/// The check of a foreign type in the generated text (`generate::CHECK`): its bytes, the type's
/// full name and its Rust path, of its arguments where it has parameters.
struct Check<'a> {
    span: (usize, usize),
    full: Full,
    path: &'a str,
}

impl Check<'_> {
    fn within(&self, at: usize) -> bool {
        self.span.0 <= at && at < self.span.1
    }
}

/// Every check of a foreign type in `text`, up to the `}` that closes it.
fn checks(text: &str) -> Vec<Check<'_>> {
    let mut out = Vec::new();
    for (start, _) in text.match_indices(CHECK) {
        let span = (start, close_brace(text.as_bytes(), start));
        let rest = &text[start + CHECK.len()..span.1];
        let (Some((path, _)), Some((_, name))) = (rest.split_once(';'), rest.rsplit_once("::<T>(\"")) else { continue };
        let Some(full) = name.split('"').next().and_then(Full::find) else { continue };
        out.push(Check { span, full, path });
    }
    out
}

/// The foreign type whose check the compiler's error `m` at byte `at` is in, and how its Rust
/// type does not fit its declaration; none where it is that the type is another's too
/// (`one_type`).
fn unfit_type(checks: &[Check], at: usize, m: &Value) -> Option<(Full, String)> {
    let c = checks.iter().find(|c| c.within(at))?;
    let code = m["code"]["code"].as_str().unwrap_or_default();
    if code == "E0119" {
        return None;
    }
    let t = declared_type(c.full)?;
    let msg = m["message"].as_str().unwrap_or_default();
    let (needs, by): (&[&str], _) = match (t.carrier, t.cloned) {
        (Carrier::Word, _) => (&["tenon_lang::rt::Word", "Copy"], "the carrier word"),
        (Carrier::Float, _) => (&["tenon_lang::rt::Float", "Copy"], "the carrier float"),
        (Carrier::Str, _) => (&["Clone", "From<&str>"], "the carrier str"),
        (Carrier::Obj, true) => (&["tenon_lang::Foreign", "Clone"], "@clone"),
        (Carrier::Obj, false) => (&[], ""),
    };
    let lacks = msg.strip_prefix("the trait bound `").and_then(|r| r.split_once(": ")).is_some_and(|(_, r)| needs.iter().any(|n| r.trim_start_matches("for<'a> ").replace("&'a ", "&").starts_with(&format!("{n}`"))));
    let why = match code {
        _ if lacks => format!("{by} needs a type that implements `{}` and `{}`", needs[0], needs[1]),
        "E0412" | "E0425" | "E0433" => format!("there is no such Rust type ({msg})"),
        "E0603" => format!("it is private ({msg})"),
        "E0106" | "E0107" | "E0261" => format!("its type arguments or lifetimes are not those it takes ({msg})"),
        "E0573" => format!("it is no type ({msg})"),
        "E0782" => format!("it is a trait, whose objects are declared as a `Box<dyn ...>` ({msg})"),
        _ if no_size(m) => format!("its size is not known when it is compiled, so it is declared as a `Box<...>` of it ({msg})"),
        "E0080" => format!("its values are named `{}` (`Foreign::NAME`)", msg.rsplit_once(": ").map_or(msg, |(_, n)| n)),
        _ => msg.to_string(),
    };
    Some((c.full, format!("{}: the Rust type {} does not fit the declaration {}: {why}", c.full, c.path, written_type(&t))))
}

/// The error that the foreign type `c` checks has the Rust type of `first`.
fn one_type(first: &Check, c: &Check) -> String {
    format!("{}: its Rust type {} is that of {}, {}, and in process a Rust type holds the values of one library type (tenonc.md 4): declare it once, and import that source where it is used", c.full, c.path, first.full, first.path)
}

/// Whether the compiler's error `m` is that a type has no size known when it is compiled.
fn no_size(m: &Value) -> bool {
    m["code"]["code"] == "E0277" && m["message"].as_str().is_some_and(|m| m.starts_with("the size for values of type"))
}

/// `(foreign [@clone] NAME CARRIER)`.
fn written_type(t: &DeclaredType) -> String {
    let at = if t.cloned { "@clone " } else { "" };
    let params: String = t.params.iter().map(|p| format!(" {p}")).collect();
    let name = if params.is_empty() { t.name.to_string() } else { format!("({}{params})", t.name) };
    format!("(foreign {at}{name} {})", t.carrier.name())
}

/// Whether a type of the declaration `sig` is or holds one of the foreign type `full`, or a type
/// variable, which a call may put it for.
fn names_type(sig: &Sig, full: Full) -> bool {
    let holds = |t: &Ty| t.holds(false, &mut |t| (matches!(t, Ty::Var(_)) || matches!(t, Ty::Foreign(e, _) if e.full() == full)).then_some(true));
    sig.params.iter().chain(&sig.last).any(|p| holds(&p.ty)) || holds(&sig.result)
}

fn canonical(p: &Path) -> std::path::PathBuf {
    let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => rest.into(),
        None => p,
    }
}

/// A call of a library's Rust function in the generated text: its bytes (with the block declaring
/// the copies of its `@mut` arguments), its `extern`'s full name, declaration and Rust path, and
/// the bytes of each argument the Rust function is given; of one with `@tail` parameters `span` goes to the end
/// of the `match` that calls the one chosen, where the errors follow from others of the call, which ends at `end`.
struct Call<'a> {
    text: &'a str,
    span: (usize, usize),
    end: usize,
    name: String,
    sig: &'static Sig,
    path: tenon_lang::Sym,
    args: Vec<(usize, usize)>,
}

/// Every `rt::wrap(F(ARGS)).ok("M.NAME")`, also `rt::wrap_in::<N, _>(..)`, and `rt::wrap(rt::host(cx, F, (ARGS))).ok("M.NAME")` (also with the
/// number of `ARGS`, `rt::host::<_, (_,), _>`), or `.named`, of `text`, string literals skipped, and every `rt::back_of("M.NAME", ..)`, which makes the
/// result of such a call, without arguments.
fn calls(text: &str) -> Vec<Call<'_>> {
    let b = text.as_bytes();
    let (mut open, mut close) = (Vec::new(), vec![usize::MAX; b.len()]);
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'(' => open.push(i),
            b')' => {
                if let Some(o) = open.pop() {
                    close[o] = i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let mut out = Vec::new();
    for (start, _) in text.match_indices("rt::wrap") {
        let rest = &text[start + "rt::wrap".len()..];
        let o = match rest.strip_prefix("_in::<") {
            Some(r) => r.find(">(").map(|n| "_in::<>".len() + n),
            None => ["(", "_own("].into_iter().find(|p| rest.starts_with(p)).map(|p| p.len() - 1),
        };
        let Some(o) = o else { continue };
        let o = start + "rt::wrap".len() + o;
        let c = close[o];
        let after = text.get(c + 1..).unwrap_or_default();
        let Some(method) = [".ok(\"", ".named(\""].into_iter().find(|m| after.starts_with(m)) else { continue };
        let rest = &after[method.len()..];
        let Some(n) = rest.find('"') else { continue };
        let name = rest[..n].to_string();
        let end = c + 1 + method.len() + n + 2;
        let inner = o + 1;
        let args = match text[inner..].strip_prefix("rt::host") {
            Some(rest) => {
                let host = inner + "rt::host".len() + rest.find("(cx, ").unwrap_or_default();
                let parts = split(text, host + 1, close[host]);
                match parts.get(2) {
                    Some(&(s, e)) if b[s] == b'(' => split(text, s + 1, e - 1),
                    _ => Vec::new(),
                }
            }
            None => match text[inner..c].find('(') {
                Some(p) => split(text, inner + p + 1, close[inner + p]),
                None => Vec::new(),
            },
        };
        let from = text[..start].rfind("{ let mut mut_arg").filter(|&o| close_brace(b, o) > start).unwrap_or(start);
        let Some((sig, path)) = declared(&name) else { continue };
        let tail = text[..start].strip_suffix("rt::tail_parts(").and_then(|t| t.rfind('{'));
        let span = tail.map_or((from, end), |o| (o, close_brace(b, o)));
        out.push(Call { text, span, end, name, sig, path, args });
    }
    for (start, _) in text.match_indices("rt::back_of(\"") {
        let o = start + "rt::back_of".len();
        let rest = &text[o + 2..];
        let Some(n) = rest.find('"') else { continue };
        let Some((sig, path)) = declared(&rest[..n]) else { continue };
        out.push(Call { text, span: (start, close[o]), end: close[o], name: rest[..n].to_string(), sig, path, args: Vec::new() });
    }
    out
}

/// The byte of the `}` that closes the `{` at `from`, string literals skipped.
fn close_brace(b: &[u8], from: usize) -> usize {
    let (mut depth, mut i) = (0, from);
    while i < b.len() {
        match b[i] {
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// The top-level comma-separated parts of `text[from..to]`, as bytes, white space trimmed.
fn split(text: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let (mut parts, mut depth, mut start, mut i) = (Vec::new(), 0i32, from, from);
    let push = |s: usize, e: usize, parts: &mut Vec<(usize, usize)>| {
        let t = &text[s..e];
        let s = s + (t.len() - t.trim_start().len());
        let e = e - (t.len() - t.trim_end().len());
        if s < e {
            parts.push((s, e));
        }
    };
    while i < to {
        if text[i..to].starts_with("::<") {
            i = turbofish_end(b, i + 2, to);
            continue;
        }
        match b[i] {
            b'"' => {
                i += 1;
                while i < to && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                push(start, i, &mut parts);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    push(start, to, &mut parts);
    parts
}

/// The byte after the `>` that closes the `<` at `from`, a turbofish's, whose commas separate no
/// arguments; `to` where none does.
fn turbofish_end(b: &[u8], from: usize, to: usize) -> usize {
    let mut depth = 0;
    for (i, c) in b.iter().enumerate().take(to).skip(from) {
        match c {
            b'<' => depth += 1,
            b'>' if b[i - 1] != b'-' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
    }
    to
}

/// The installed declaration of the `extern` item `name` (`M.NAME`), a method of an
/// implementation too, and the Rust path it declares.
fn declared(name: &str) -> Option<(&'static Sig, tenon_lang::Sym)> {
    let full = tenon_lang::Full::find(name)?;
    let item = tenon_lang::installed().builtins().iter().map(|b| &b.sig).find(|s| s.full_name() == full);
    Some((item.or_else(|| extern_decl(full))?, extern_path(full)?))
}

/// The parameter a Rust argument at position `k` is for: the dictionaries of the constraints
/// first, the parameters of many arguments given as one slice.
fn param_of(sig: &Sig, k: usize) -> Option<&Param> {
    let dicts = sig.wheres.iter().filter(|(v, _)| Some(*v) != sig.each()).count();
    let mut params: Vec<&Param> = Vec::new();
    for p in sig.params.iter().chain(&sig.last) {
        if p.rep == ParamRep::Many && params.last().is_some_and(|q| q.rep == ParamRep::Many) {
            continue;
        }
        params.push(p);
    }
    k.checked_sub(dicts).and_then(|k| params.get(k).copied())
}

/// `(NAME PARAM:TYPE ...) RESULT`.
fn written(sig: &Sig) -> String {
    let params: Vec<String> = sig
        .params
        .iter()
        .chain(&sig.last)
        .map(|p| {
            if p.literal == Some(OfLiteral::Text) {
                return format!("@literal {}", p.name);
            }
            let at = if p.tail { "@tail " } else if p.closure { "@closure " } else if p.mutable { "@mut " } else { "" };
            let rust = p.rust.map(|t| format!("@rust {t} ")).unwrap_or_default();
            format!("{at}{rust}{}:{}{}", p.name, sig.type_text(&p.ty), if p.rep == ParamRep::Many { "..." } else { "" })
        })
        .collect();
    // A prefix operator's name is printed `@prefix SYM`; its attribute stands before the head.
    let name = sig.name.to_string();
    let (at, name) = name.strip_prefix("@prefix ").map_or(("", &*name), |n| ("@prefix ", n));
    let name = name.rsplit_once(").").map_or(name, |(_, m)| m);
    let head = std::iter::once(name.to_string()).chain(params).collect::<Vec<_>>().join(" ");
    match sig.result {
        Ty::Nothing => format!("{at}({head})"),
        ref r => format!("{at}({head}) {}", sig.type_text(r)),
    }
}

const COUNT: &str = "the number of its parameters is not the declaration's";

/// Of the message `msg` that `rt::host` cannot call a Rust function, what the function takes after the run's
/// context and what it is given: `the trait bound `fn(&Cx<'b>, A) -> R {PATH}: Host<'_, '_, _, (B,)>` is not satisfied`.
fn hosted(msg: &str) -> Option<(Vec<RustType>, Vec<RustType>)> {
    let msg = msg.strip_prefix("the trait bound `")?.strip_suffix("` is not satisfied")?;
    let (f, host) = msg.split_once("}: Host<").or_else(|| msg.split_once("}: tenon_lang::rt::Host<"))?;
    let mut takes = RustType::params(f)?;
    if takes.first().is_some_and(context) {
        takes.remove(0);
    }
    let given = RustType::parse(&format!("Host<{host}")).and_then(|mut h| h.args.pop()).filter(|t| t.head == "()");
    Some((takes, given.map(|t| t.args).unwrap_or_default()))
}

/// The first of the types `text` starts with, up to a comma or the `>` that closes them.
fn first_type(text: &str) -> Option<&str> {
    let mut depth = 0;
    let end = text.char_indices().find(|&(i, c)| {
        match c {
            '(' | '[' | '<' => depth += 1,
            '>' if text[..i].ends_with('-') => {}
            ')' | ']' | '>' => depth -= 1,
            ',' if depth == 0 => return true,
            _ => {}
        }
        depth < 0
    });
    end.map(|(i, _)| &text[..i])
}

/// Whether `t` is the run's context.
fn context(t: &RustType) -> bool {
    t.head == "&" && t.args[0].head == "Cx"
}

/// The part of the type `ty` whose argument's part the byte `at` is in, the argument written
/// `text[from..to]`: a tuple is written by position.
fn part_at<'t>(ty: &'t Ty, text: &str, (from, to): (usize, usize), at: usize) -> &'t Ty {
    if let Ty::Tuple(ts) = ty
        && text[from..to].starts_with('(')
    {
        let parts = split(text, from + 1, to - 1);
        if parts.len() == ts.len()
            && let Some(k) = parts.iter().position(|&(s, e)| s <= at && at < e)
        {
            return part_at(&ts[k], text, parts[k], at);
        }
    }
    ty
}

/// Why a declaration does not fit its Rust function, and the place in it that is at fault where that is known.
struct Why(Option<Position>, String);

impl From<String> for Why {
    fn from(s: String) -> Why {
        Why(None, s)
    }
}

/// Whether the declared type `t` holds a type variable.
fn has_variable(t: &Ty) -> bool {
    t.holds(true, &mut |t| matches!(t, Ty::Var(_)).then_some(true))
}

/// Why the type `rust`, which the Rust function of `sig` has for the types `tys` of the declaration, or for a
/// part of one, does not fit the type variable it stands for: none where no variable is at fault. `given` is the
/// type of the value at that place, `does` what the function does with it (`its parameter for x:a takes`, `it gives`).
fn variable_at_fault(sig: &Sig, tys: &[&Ty], rust: &RustType, given: Option<&RustType>, does: &str) -> Option<Why> {
    let (mut vars, mut values) = (Vec::new(), Vec::new());
    for t in tys {
        let mut of_t = Vec::new();
        if rust.fits(t, &mut of_t) && !of_t.is_empty() {
            vars = of_t;
            if let Some(g) = given
                && !g.fits(t, &mut values)
            {
                values.clear();
            }
            break;
        }
    }
    // `rust` may be the type of a part, which no other part of the declaration has.
    if vars.is_empty() {
        let mut all: Vec<u32> = Vec::new();
        let mut other = false;
        for t in tys {
            t.holds(true, &mut |t| {
                match t {
                    Ty::Var(k) if !all.contains(k) => all.push(*k),
                    Ty::Foreign(_, ts) if ts.is_empty() => other |= rust.fits(t, &mut Vec::new()),
                    _ => {}
                }
                None
            });
        }
        match all[..] {
            [k] if !other => vars.push((k, rust)),
            _ => return None,
        }
    }
    let misfit = |i: usize| values.get(i).is_none_or(|(_, g)| !vars[i].1.may_be(g));
    let (k, r) = (0..vars.len()).filter(|i| misfit(*i)).map(|i| vars[i]).min_by_key(|(_, r)| r.open())?;
    let v = type_var(sig, k)?;
    if r.open() {
        return (r.head == "&").then(|| format!("{does} `{}` for {}, a type variable, whose values go by value (tenonc.md 3.1)", r.text, v.name).into());
    }
    let value = if r.head == "&" && !does.contains("closure") { ", whose values go by value" } else { "" };
    let near = v.near.map(|n| format!("; did you mean {n}?")).unwrap_or_default();
    Some(Why(v.at, format!("{does} `{}` for {}, and no type of that name is known here, so it is a type variable{value} (tenonc.md 3.1){near}", r.text, v.name)))
}

/// The largest type that the compiler's error `m` is in, of the notes `required for ..`, which is one for `tys`.
fn made_for(m: &Value, tys: &[&Ty]) -> Option<RustType> {
    let notes = m["children"].as_array()?.iter().filter_map(|n| n["message"].as_str());
    let mut types = notes.filter_map(|n| RustType::parse(n.strip_prefix("required for `")?.split_once("` to implement")?.0));
    types.rfind(|r| tys.iter().any(|t| r.fits(t, &mut Vec::new())))
}

/// Why the parameter `p` of `sig`, written `param`, does not fit the type `takes` the Rust function has for it, or
/// for the part `ty` of its type, `given` the type of the argument.
fn parameter_at_fault(sig: &Sig, p: &Param, ty: &Ty, param: &str, takes: &RustType, given: Option<&RustType>) -> Option<Why> {
    let t = &takes.text;
    if let Ty::Fn(..) = ty {
        let tail = takes.head == "TailParam";
        let steps = takes.head == "&" && takes.args[0].head == "[]";
        let why = match (p.tail, tail) {
            (true, true) if given.is_some_and(|g| !takes.may_be(g)) => Some(format!("{param} is `{t}`, and the value it is called on is held as `{}`", given?.args.first()?.text)),
            (true, true) => None,
            (false, true) if p.closure => Some(format!("{param} is a tail function (`TailParam`): write @tail in place of @closure")),
            (false, true) if p.rep == ParamRep::Many => Some(format!("{param} is one tail function (`TailParam`): write @tail before it, without the ...")),
            (false, true) => Some(format!("{param} is a tail function (`TailParam`): write @tail before it")),
            (true, false) if takes.head == "_" => None,
            (true, false) if steps => Some(format!("{param} is @tail, and the Rust function takes `{t}`, functions it calls itself: leave out @tail and write ... after the type")),
            (true, false) if takes.open() || takes.head == "&" && takes.args[0].head == "dyn" && t.contains("Step<") => Some(format!("{param} is @tail, and the Rust function takes no tail function (`TailParam`) but one it calls itself: leave out @tail")),
            (true, false) => Some(format!("{param} is @tail, and the Rust function takes `{t}`, not a function")),
            (false, false) if p.closure || takes.may_be(given?) => None,
            (false, false) if steps => Some(format!("{param} is one function, and the Rust function takes `{t}`: write ... after the type")),
            (false, false) => Some(format!("{param} is a function, and the Rust function takes `{t}`")),
        };
        return why.map(Why::from);
    }
    if given.is_some_and(|g| takes.may_be(g)) {
        return None;
    }
    if p.literal == Some(OfLiteral::Text) {
        return Some(format!("{param} is `{t}`, and the text of a literal is `&str` (tenonc.md 3.1)").into());
    }
    if p.mutable && takes.head != "&mut" && given.is_some_and(|g| g.head == "&mut") {
        return Some(format!("{param} is @mut, and the Rust function takes `{t}`, not `&mut`").into());
    }
    if let Some(r) = p.rust
        && given.is_some_and(|g| RustType::parse(&r).is_some_and(|r| r.may_be(if p.mutable && g.head == "&mut" { &g.args[0] } else { g })))
    {
        return Some(format!("{param} is `{t}`, and it is written @rust {r} (tenonc.md 3.1)").into());
    }
    let known = || given.map(|_| format!("{param} is `{t}`, which the value is not passed as (tenonc.md 3.1)").into());
    variable_at_fault(sig, &[ty], takes, given, &format!("{param} takes")).or_else(known)
}

/// The `Step<A, B>` or `Cond<A>` the Rust function of `c` takes where the compiler's error `m` is that a function
/// given is none, with what that one takes and gives, and the parameter it is given for; `at_param` is the one at the
/// error's place. The compiler names an `rt::StepFn` by the place of its closure, and a `&dyn Step` by its type.
fn function_given<'a>(c: &'a Call, at_param: Option<&'a Param>, m: &Value, label: &str) -> Option<(RustType, RustType, RustType, &'a Param)> {
    let step = |t: &str| RustType::start(t.trim_start_matches(['&', '[']).trim_start_matches("dyn ")).filter(|t| matches!(&*t.head, "Step" | "Cond"));
    let notes = m["children"].as_array()?.iter().filter_map(|n| n["message"].as_str());
    let of_closure = notes.filter_map(|n| n.strip_prefix("required for `")?.split_once("` to implement `")).find(|(g, _)| g.trim_start_matches('&').starts_with("StepFn<{closure@"));
    if let Some((given, takes)) = of_closure {
        let mut place = given.split_once(": ")?.0.rsplit(':').map(str::parse::<usize>);
        let (column, line) = (place.next()?.ok()?, place.next()?.ok()?);
        let start = c.text.split_inclusive('\n').take(line - 1).map(str::len).sum::<usize>();
        let at = start + c.text[start..].char_indices().nth(column - 1)?.0;
        let p = param_of(c.sig, c.args.iter().position(|&(s, e)| s <= at && at < e)?)?;
        let (x, gives) = c.text[at..].split_once(", x: ")?.1.split_once("| -> ")?;
        let named = |n: &str| c.text.split_once(&format!("pub type {n} = ")).and_then(|(_, t)| RustType::start(t));
        return Some((step(takes)?, RustType::parse(x)?.unnamed(&named), RustType::start(gives)?.args.into_iter().next()?.unnamed(&named), p));
    }
    let bound = m["message"].as_str()?.strip_prefix("the trait bound `").and_then(|b| b.split_once(": "));
    let types = || label.strip_prefix("expected `")?.split_once("`, found `").map(|(t, g)| (g, t));
    let (given, takes) = bound.filter(|(g, _)| g.contains("dyn ")).or_else(types)?;
    let (given, takes) = (step(given)?, step(takes)?);
    let many = || c.sig.params.iter().find(|p| p.rep == ParamRep::Many && matches!(p.ty, Ty::Fn(..)));
    let mut parts = given.args.into_iter();
    Some((takes, parts.next()?, parts.next()?, at_param.or_else(many)?))
}

/// Why a function given for a parameter of `c` is not what the Rust function takes there (`function_given`).
fn function_at_fault(c: &Call, at_param: Option<&Param>, m: &Value, label: &str) -> Option<Why> {
    let (takes, x, gives, p) = function_given(c, at_param, m, label)?;
    let wrong = |k: usize, t: &RustType| takes.args.get(k).is_some_and(|a| !a.may_be(t));
    let (of, to) = (wrong(0, &x), wrong(1, &gives));
    if !of && !to && takes.head == "Step" {
        return None;
    }
    let param = format!("its parameter for {}:{}", p.name, c.sig.type_text(&p.ty));
    let (ps, r) = p.ty.params_of();
    let ps = if let [p] = ps { p.clone() } else { Ty::Tuple(ps.iter().cloned().collect()) };
    let variable = |wrong: bool, k: usize, t: &Ty, given: &RustType, does: &str| match wrong && has_variable(t) {
        true => variable_at_fault(c.sig, &[t], &takes.args[k], Some(given), &format!("{param} {does}")),
        false => None,
    };
    // The compiler writes a type of the library without its path too.
    let numbered = |n: &str, c: char| n.strip_prefix(c).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let sum = p.ty.holds(false, &mut |t| (matches!(t, Ty::Sum(_) | Ty::Rec(_)) && t.rust_sum().is_none() || matches!(t, Ty::Var(_))).then_some(true));
    let own = |n: &str| sum && numbered(n, 'S');
    let why = || format!("{param} takes `{}`, and the function is passed as `Step<{}, {}>`, which takes and gives values as compiled code holds them (tenonc.md 3.1)", takes.short(&own), x.short(&own), gives.short(&own));
    variable(of, 0, &ps, &x, "is called on").or_else(|| variable(to, 1, r, &gives, "is to give")).or_else(|| Some(why().into()))
}

/// The reasons an error of a call gives, and whether it may follow from another error.
struct Reasons<T> {
    whys: Vec<T>,
    /// It follows from another error of the call: a copy of a `@mut` argument inferred as `[T]` or `str` from
    /// a `&mut [T]` or `&mut str` parameter, which no variable holds and no function gives; or the result of a
    /// function whose `@tail` parameters are not those declared.
    follows: bool,
    /// The reasons are told by the types of the Rust function itself. Others, in the compiler's words or of what
    /// it cannot infer, may come from the types around the call, such as a library type that does not fit.
    told: bool,
}

/// The messages of the compiler's error `m` at byte `at` inside the call `c`, `label` what it says there.
fn explained(c: &Call, at: usize, m: &Value, label: &str) -> Reasons<String> {
    let Reasons { whys, follows, told } = reasons(c, at, m, label);
    let head = format!("{}: the Rust function {} does not fit the declaration {}", c.name, c.path, written(c.sig));
    Reasons { whys: whys.into_iter().map(|Why(at, why)| format!("{}{head}: {why}", at.map(|at| format!("{at}: ")).unwrap_or_default())).collect(), follows, told }
}

/// The reasons `explained` writes.
fn reasons(c: &Call, at: usize, m: &Value, label: &str) -> Reasons<Why> {
    let sig = c.sig;
    let msg = m["message"].as_str().unwrap_or_default();
    let code = m["code"]["code"].as_str().unwrap_or_default();
    let arg = c.args.iter().position(|&(s, e)| s <= at && at < e);
    let literal = |p: &Param| p.literal == Some(OfLiteral::Text);
    let shown = |p: &Param| match literal(p) {
        true => format!("its parameter for @literal {}", p.name),
        false => format!("its parameter for {}:{}", p.name, sig.type_text(&p.ty)),
    };
    let at_param = arg.and_then(|k| param_of(sig, k));
    let params = || sig.params.iter().chain(&sig.last);
    let closures: Vec<&Param> = params().filter(|p| p.closure).collect();
    let at_param = match (at_param, &closures[..]) {
        (None, [p]) if matches!(code, "E0373" | "E0521" | "E0597" | "E0716") => Some(*p),
        (p, _) => p,
    };
    let closure = at_param.is_some_and(|p| p.closure);
    let mutable = at_param.is_some_and(|p| p.mutable);
    let mutated: Vec<&Param> = params().filter(|p| p.mutable).collect();
    let param = at_param.map(shown);
    let fns: Vec<&Param> = params().filter(|p| matches!(p.ty, Ty::Fn(..))).collect();
    let callback = match (&param, &fns[..]) {
        (None, [p]) => shown(p),
        (Some(p), _) => p.clone(),
        _ => String::from("a parameter"),
    };
    let param = param.as_deref().unwrap_or("a parameter");
    let bound = |t: &str| {
        let r = msg.strip_prefix("the trait bound `")?;
        r.split_once(&format!(": {t}<")).or_else(|| r.split_once(&format!(": tenon_lang::rt::{t}<"))).map(|(ty, _)| ty)
    };
    // Of `&dyn Display` or `&dyn Debug`, the error is that the value's type lacks `Foreign`.
    let dynamic = || {
        let notes = m["children"].as_array()?.iter().filter_map(|c| c["message"].as_str());
        msg.contains(": tenon_lang::Foreign`").then_some(())?;
        notes.filter_map(|n| n.strip_prefix("required for `")).find_map(|n| n.split_once("` to implement `Pass<")).map(|(ty, _)| ty)
    };
    // Of a conversion by the form, what is made is an argument of the trait.
    let made = || {
        let (_, r) = msg.split_once(": Gives<").or_else(|| msg.split_once(": Makes<"))?;
        first_type(r.trim_start_matches("'_, "))
    };
    let passed = || ["Pass", "Given", "Deep", "Part", "FormDeep", "FormPart", "Converted"].into_iter().find_map(&bound).or_else(dynamic).or_else(made);
    let declared = sig.type_text(&sig.result);
    let not_taken = |ty: &str| format!("it gives `{ty}`, which is not taken as {declared} (tenonc.md 3.2)");
    let valueless = || {
        let notes = m["children"].as_array()?.iter().filter_map(|n| n["message"].as_str());
        let mut made = notes.filter_map(|n| n.split_once("Out<").and_then(|(_, r)| RustType::start(r)));
        made.rfind(|t| t.head == "Result" && t.args.first().is_some_and(|a| a.text == "()"))
    };
    let owned = || ["Owned", "FormOwned", "ConvertedOwned"].into_iter().find_map(&bound);
    let out_bound = msg.strip_prefix("the trait bound `").and_then(|r| r.split_once(": Out<").or_else(|| r.split_once(": FormOut<")));
    let given_out = out_bound.and_then(|(_, r)| first_type(r));
    // The `Result` whose error is declared a text, which rustc does not find to be one.
    let unwritten = msg.strip_prefix('`').and_then(|m| m.strip_suffix("` doesn't implement `std::fmt::Display`")).filter(|_| closure || c.args.is_empty());
    let found_ty = label.split_once(", found `").and_then(|(_, f)| f.strip_suffix('`'));
    let found = found_ty.map(|f| f.strip_prefix("Rc<").and_then(|f| f.strip_suffix('>')).unwrap_or(f));
    let not_iterated = msg.strip_suffix("` is not an iterator").and_then(|m| m.strip_prefix('`'));
    let expected = label.strip_prefix("expected `").and_then(|l| l.split_once("`, found closure")).map(|(t, _)| t);
    let not_unit = label.strip_prefix("expected `()`, found `").and_then(|l| l.strip_suffix('`'));
    let named = at_param.and_then(|p| Some((p.rust?, sig.type_text(&p.ty))));
    let expected_ty = label.strip_prefix("expected `").and_then(|l| l.split_once("`, found `")).map(|(t, _)| t);
    let missing = matches!(code, "E0425" | "E0433" | "E0423" | "E0599" | "E0412");
    let is_context = |t: &str| RustType::parse(t).is_some_and(|t| context(&t));
    let expected_any = label.strip_prefix("expected `").and_then(|l| l.split_once("`, found ")).and_then(|(t, _)| RustType::parse(t));
    let found_any = found_ty.and_then(RustType::parse);
    if let Some((takes, given)) = hosted(msg).filter(|(t, _)| t.len() == c.args.len()) {
        let of = |(k, t): (usize, &RustType)| param_of(sig, k).and_then(|p| parameter_at_fault(sig, p, &p.ty, &shown(p), t, given.get(k)));
        let whys: Vec<Why> = takes.iter().enumerate().filter_map(of).collect();
        if !whys.is_empty() {
            return Reasons { whys, follows: false, told: true };
        }
    }
    if let Some(why) = function_at_fault(c, at_param, m, label) {
        return Reasons { whys: vec![why], follows: false, told: true };
    }
    // What nothing else tells, a closure whose other branch fails leaves as the type of that.
    if passed().or(given_out) == Some("!") {
        let why = "it is generic, and rustc cannot infer its type arguments: write them on the path (`@rust PATH::<T>`), or type variables in the declaration (tenonc.md 3.1)";
        return Reasons { whys: vec![why.to_string().into()], follows: false, told: false };
    }
    let of_context = passed().or(expected_ty).is_some_and(is_context);
    let tail_closure = msg.contains("closure, found `") && found_any.as_ref().is_some_and(|t| t.head == "TailParam");
    let mut of_copy = false;
    let fault = if of_context || missing {
        None
    } else if let ("E0308", Some(k), Some(t)) = (code, arg, &expected_any) {
        at_param.and_then(|p| parameter_at_fault(sig, p, part_at(&p.ty, c.text, c.args[k], at), param, t, found_any.as_ref()))
    } else if let ("E0308", None, Some(e), Some(f), true) = (code, arg, &expected_any, &found_any, has_variable(&sig.result)) {
        let kept = || format!("it gives `{}`, and a result with a type variable is taken only as compiled code holds it, `{}` (tenonc.md 3.2)", f.text, e.text);
        variable_at_fault(sig, &[&sig.result], f, Some(e), "it gives").or_else(|| (!matches!(&*e.head, "Tail" | "()")).then(|| kept().into()))
    } else if let Some(p) = at_param.filter(|p| has_variable(&p.ty)) {
        let part = match &p.ty {
            Ty::Fn(ps, _) if given_out.is_some() => given_out.map(|t| (ps.iter().collect(), t, "is a Rust closure taking")),
            Ty::Fn(_, r) => passed().map(|t| (vec![&**r], t, "is a Rust closure giving")),
            t => passed().or_else(owned).filter(|t| mutable || !t.starts_with("&mut ")).map(|ty| (vec![t], ty, "takes")),
        };
        part.and_then(|(tys, rust, does)| {
            let at = |t: &RustType| variable_at_fault(sig, &tys, t, None, &format!("{param} {does}"));
            at(&RustType::parse(rust)?).or_else(|| made_for(m, &tys).and_then(|t| at(&t)))
        })
    } else if let (None, Some(t), true) = (arg, given_out, has_variable(&sig.result)) {
        of_copy = !mutated.is_empty();
        RustType::parse(t).and_then(|t| variable_at_fault(sig, &[&sig.result], &t, None, "it gives"))
    } else {
        None
    };
    if let Some(why) = fault {
        return Reasons { whys: vec![why], follows: of_copy, told: true };
    }
    let mut told = true;
    let why = if of_context {
        format!("{COUNT} {} (it takes {})", params().count(), params().count() - 1)
    } else if let (Some((t, _)), true) = (&named, missing) {
        format!("{param} is written @rust {t}, and there is no such Rust type ({msg})")
    } else if tail_closure {
        let tails: Vec<String> = params().filter(|p| p.tail).map(shown).collect();
        let param = if let [p] = &tails[..] { p } else { "a parameter" };
        format!("{param} is @tail, and the Rust function takes a Rust closure (`impl Fn`): write @closure in place of @tail")
    } else if let (None, Some("Tail"), Some(ty)) = (arg, expected_any.as_ref().map(|t| &*t.head), found_ty) {
        format!("it gives `{ty}`, and a function with a @tail parameter gives a `Tail` (tenonc.md 3.1)")
    } else if let (Some((t, tenon)), Some(_)) = (&named, passed().or_else(owned)) {
        format!("{param} is written @rust {t}, which {tenon} is not passed as (tenonc.md 3.1)")
    } else if let ([p], Some(ty), None) = (&mutated[..], not_unit, arg) {
        format!("it gives `{ty}`, and the declaration's result is the type of @mut {}, its value after the call, so the Rust function gives `()`; declare (R, {}) for its result and that value (tenonc.md 3.1)", p.name, sig.type_text(&p.ty))
    } else if let ([_, _, ..], Some(ty), None) = (&mutated[..], not_unit, arg) {
        let names: Vec<String> = mutated.iter().map(|p| p.name.to_string()).collect();
        let tys: Vec<String> = mutated.iter().map(|p| sig.type_text(&p.ty)).collect();
        format!("it gives `{ty}`, and the declaration's result is the values of @mut {} after the call, so the Rust function gives `()`; declare (R, {}) for its result and those values (tenonc.md 3.1)", names.join(", "), tys.join(", "))
    } else if let (true, Some(ty)) = (mutable, owned()) {
        let owner = match ty.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            Some(t) => Some(format!("Vec<{t}>")),
            None => (ty == "str").then(|| "String".to_string()),
        };
        match owner {
            Some(o) => format!("{param} is `&mut {ty}`, which the value is not passed as: write @rust {o} before it (tenonc.md 3.1)"),
            None => format!("{param} is `&mut {ty}`, which the value is not passed as (tenonc.md 3.1)"),
        }
    } else if let (true, Some(ty)) = (closure, expected) {
        format!("{param} is @closure, and the Rust function takes `{ty}`, not a Rust closure")
    } else if let Some(ty) = unwritten {
        let what = if closure { format!("{param} is a Rust closure taking an error `{ty}`") } else { format!("it gives an error `{ty}`") };
        format!("{what}, which is not taken as text: it does not implement `Display` (tenonc.md 3.2)")
    } else if let (true, Some(ty)) = (closure, given_out) {
        format!("{param} is a Rust closure taking `{ty}`, which is not taken as the function's parameter (tenonc.md 3.2)")
    } else if let (true, Some(ty)) = (closure, passed()) {
        format!("{param} is a Rust closure giving `{ty}`, which the function's result is not passed as (tenonc.md 3.1)")
    } else if closure && matches!(code, "E0373" | "E0521" | "E0597" | "E0716") {
        format!("{param} is a Rust closure the function may keep after the call ('static), which is not supported")
    } else if let (true, "E0308", Some(ty)) = (c.args.is_empty(), code, found) {
        not_taken(ty)
    } else if let Some(ty) = not_iterated {
        not_taken(ty)
    } else if missing {
        format!("there is no such Rust function ({msg})")
    } else if code == "E0061" || label.starts_with("expected a tuple with") {
        let n = params().count();
        let what = if code == "E0061" { msg } else { label };
        format!("{COUNT} {n} ({what})")
    } else if let Some(n) = hosted(msg).map(|(t, _)| t.len()).filter(|n| *n != c.args.len()) {
        format!("{COUNT} {} (it takes {n})", params().count())
    } else if msg.contains("closure, found `StepFn") || msg.contains("closure, found `&StepFn") {
        format!("{callback} is a Rust closure (`impl Fn`): write @closure before it")
    } else if let Some(ty) = passed() {
        if ty.starts_with("&mut ") {
            format!("{param} is `{ty}`: write @mut before it (tenonc.md 3.1)")
        } else if dynamic().is_none() && ty.contains("dyn ") && !ty.contains("fmt::Display") && !ty.contains("fmt::Debug") {
            format!("{param} is `{ty}`, a trait object of a library's trait, which only a value of a library type declared `Box<dyn ...>` is passed as (tenonc.md 3.1)")
        } else {
            format!("{param} is `{ty}`, which the value is not passed as (tenonc.md 3.1)")
        }
    } else if let Some(ty) = given_out {
        if let Some(r) = valueless().filter(|_| ty == "()") {
            let leave = if sig.result.result_of().is_some() { ": leave the result out" } else { "" };
            format!("it gives `{}`, whose `Ok` holds no value for {declared}{leave} (tenonc.md 3.2)", r.text)
        } else if out_bound.and_then(|(t, _)| RustType::parse(t)).is_some_and(|t| t.head == "Result") {
            format!("it gives `{ty}` where {declared} takes a `Result` (tenonc.md 3.2)")
        } else if ty.contains("dyn ") {
            format!("it gives `{ty}`, which is not taken as {declared}; a trait object is given in a `Box<dyn ...>` declared as a library type (tenonc.md 4)")
        } else {
            not_taken(ty)
        }
    } else if let (true, Some(_)) = (matches!(code, "E0282" | "E0283" | "E0284"), at_param) {
        told = false;
        format!("it is generic, and rustc cannot infer the Rust type of {param}: write @rust TYPE before the parameter, or its type arguments on the path (`@rust PATH::<T>`) (tenonc.md 3.1)")
    } else if matches!(code, "E0282" | "E0283" | "E0284") && params().any(|p| p.rust.is_none() && !matches!(p.ty, Ty::Fn(..))) {
        told = false;
        String::from("it is generic, and rustc cannot infer its type arguments: write them on the path (`@rust PATH::<T>`), or @rust TYPE before the parameter whose type is one of them (tenonc.md 3.1)")
    } else if matches!(code, "E0282" | "E0283" | "E0284") {
        told = false;
        String::from("it is generic: write its type arguments on the path (`@rust PATH::<T>`)")
    } else if matches!(code, "E0515" | "E0597" | "E0716" | "E0505" | "E0499" | "E0502") {
        format!("its result borrows a parameter, which is not supported ({msg})")
    } else {
        told = false;
        format!("{msg}{}", if label.is_empty() { String::new() } else { format!(": {label}") })
    };
    let unsized_ty = |t: &str| t == "str" || t.starts_with('[');
    let given = why.strip_prefix("it gives `").and_then(|w| w.split_once('`')).map(|(t, _)| t);
    let follows = no_size(m) || (code == "E0599" && msg.contains(" exists for struct `Formed<")) || given.is_some_and(|t| unsized_ty(t) || t.starts_with("tenon_lang::Tail<") || t.starts_with("Tail<")) || why.contains("gives a `Tail`");
    Reasons { whys: vec![why.into()], follows, told }
}
