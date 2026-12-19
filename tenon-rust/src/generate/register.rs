//! The code registering a library declared by its source alone, so programs on it run in process
//! (`tenon`, sessions): each `extern` item a function on the values the call is given
//! (`rt::Taken`), which makes its arguments the compiled types (`rt::Conv`) and calls the item's Rust path as compiled code does (`rt::Pass`,
//! `rt::Given`, `rt::Back`); each foreign type held in an `Rc` an `rt::Held`, its name and the
//! wrappers of its `show` and `==` registered by `rt::held`; what the crate built checks of each
//! foreign type (`types::Declared`).

use std::fmt::Write;
use tenon_lang::{Carrier, Full, Sym};
use tenon_lang::ir::*;
use super::{Budget, Gen, R};
use super::calls::{check_library, check_structural, closure_gives, given_of, gives, holds_long, mutable_arg, mutable_call, on_host, out_expr, out_whole, pass_expr, reads_types, typed_by_function, wrap_of};
use super::tuples::{joined, tuple_of, tuple_ty};
use super::types::has_vars;

/// A source of a library: its module, the canonical path of its file and its text.
pub struct Source<'a> {
    pub module: &'a str,
    pub file: &'a std::path::Path,
    pub text: &'a str,
}

/// The Rust items registering each library of `sources`, installed with them (each source read,
/// so the `extern` methods of its implementations are known): per library a
/// `pub fn library_K() -> tenon_lang::Library`, `K` its place in `sources` from 0, and its
/// functions, after the `use` items they need, for a module or crate root of their own.
pub fn registration(sources: &[Source]) -> Result<String, tenon_lang::Error> {
    let modules: Vec<&str> = sources.iter().map(|s| s.module).collect();
    let c = read_impls(&modules)?;
    let p = tenon_lang::ir::compile(&c)?;
    check_structural(&p).map_err(tenon_lang::Error::new)?;
    p.with_names(|| libraries(&mut Gen::new(&p, Budget::DEFAULT), sources)).map_err(tenon_lang::Error::new)
}

/// `registration`, the Rust types of the values `g` gives, each sum's `enum` written once before
/// the functions.
fn libraries(g: &mut Gen, sources: &[Source]) -> R<String> {
    let mut out = String::new();
    let mut n = 0;
    for (k, s) in sources.iter().enumerate() {
        let module = Sym::of(s.module);
        let mut lib = format!(
            "/// The library of module {m}.\npub fn library_{k}() -> tenon_lang::Library {{\n    let mut lib = tenon_lang::Library::new({m:?});\n    lib.source_file({m:?}, std::path::Path::new({f:?}), {t:?});\n",
            m = s.module,
            f = s.file.to_string_lossy(),
            t = s.text
        );
        let mut held = Vec::new();
        for DeclaredType { name, carrier, cloned, params, path } in module_types(module) {
            let generic = !params.is_empty();
            let path = path.ok_or_else(|| pathless(module, name))?;
            if !generic {
                g.declared(Full::new(module, name), path);
            }
            match (carrier, cloned) {
                (Carrier::Obj, false) if !generic => {
                    writeln!(lib, "    lib.carried::<tenon_lang::rt::Held<{path}>>({:?}, {path:?}, tenon_lang::Carrier::Obj);", name.as_str()).unwrap();
                    held.push((name, path));
                }
                (Carrier::Obj, true) => {
                    // The glue takes the language's values, so no function asks which Rust type an
                    // instance of a type with parameters is.
                    let held = if generic { "tenon_lang::Value" } else { path };
                    writeln!(lib, "    lib.carried::<{held}>({:?}, {path:?}, tenon_lang::Carrier::Obj);", name.as_str()).unwrap();
                }
                _ => return Err(format!("the foreign type {module}.{name} runs in process only as an obj type without parameters")),
            }
        }
        let mut wrappers = Vec::new();
        for (full, sig, path) in module_externs(module) {
            let path = path.ok_or_else(|| format!("{full} declares no Rust path"))?;
            n += 1;
            writeln!(out, "{}", wrapper(g, n, full, sig, path)?).unwrap();
            writeln!(lib, "    lib.glue({:?}, tenon_lang::Named {{ f: w{n}, path: {:?} }});", full.to_string(), path.as_str()).unwrap();
            wrappers.push((full, n));
        }
        // The language compares and writes such a value outside any run too (Python's `==` and `str`).
        let method = |role: Role, name: Sym, xs: &str| -> String {
            let found = role_trait(role).into_iter().flat_map(|t| extern_methods(t, 0)).find(|(_, t)| t.foreign_name() == Some(Full::new(module, name)));
            match found.and_then(|(full, _)| wrappers.iter().find(|(f, _)| *f == full)) {
                Some((_, n)) => format!("Some(|{xs}| w{n}(&tenon_lang::Cx::new(), {xs}))"),
                None => "None".into(),
            }
        };
        for (name, path) in held {
            let (show, eq) = (method(Role::Show, name, "x"), method(Role::Eq, name, "x, y"));
            writeln!(lib, "    rt::held::<{path}>(rt::HeldType {{ name: {:?}, show: {show}, eq: {eq} }});", name.as_str()).unwrap();
        }
        lib += "    lib\n}\n\n";
        out += &lib;
    }
    let checks: String = g.declared.iter().map(|d| d.check(true)).collect();
    Ok(format!("use tenon_lang::rt::{{self, Fallible, Plain}};\n#[allow(unused_imports)]\nuse std::rc::Rc;\n\ntrait OneType {{}}\n{checks}\n{}{out}", g.enums.concat()))
}

/// The function `w{n}` running the `extern` item `full` declared `sig` at the Rust path `path`,
/// given the run's context, which it hands on as compiled code does (`on_host`): an item's
/// arguments given (`rt::Taken`), a method's borrowed; a function argument run in process
/// (`RunStep`), passed as an `rt::StepFn` or, `@closure`, as a Rust closure, those of a parameter
/// written `...` as a slice of `Step`s; a `@literal` parameter the literal's text; a `@tail` parameter as the library function's own
/// `TailParam`, its `Tail` made the language's.
fn wrapper(g: &mut Gen, n: usize, full: Full, sig: &tenon_lang::Sig, path: Sym) -> R<String> {
    let unsupported = |what: &str| Err(format!("{full}: {what} does not run in process"));
    if !sig.wheres.is_empty() {
        return unsupported("a function with constraints");
    }
    check_library(full, sig)?;
    let params: Vec<&tenon_lang::Param> = sig.params.iter().chain(&sig.last).collect();
    // A dictionary gives a method the values it compares or writes, which it holds.
    let method = full.name().starts_with('(');
    let tails = params.iter().any(|p| p.tail);
    let rust_type = |g: &mut Gen, t: &Ty| rust_type(g, full, sig, t);
    let taken = |g: &mut Gen, ps: &[Ty]| -> R<String> {
        let ts: Vec<String> = ps.iter().map(|t| rust_type(g, t)).collect::<R<_>>()?;
        Ok(match ts.len() {
            1 => ts[0].clone(),
            _ => tuple_ty(&ts),
        })
    };
    let mut head = vec!["cx: &tenon_lang::Cx".to_string()];
    let mut body = String::new();
    let mut args = Vec::new();
    let mut closures = false;
    for (k, p) in params.iter().enumerate() {
        if p.tail {
            head.push(format!("x{k}: tenon_lang::TailParam<tenon_lang::Value>"));
            args.push(format!("rt::tail_as::<_, {}>(x{k})", taken(g, p.ty.params_of().0)?));
            continue;
        }
        if let Ty::Fn(..) = &p.ty {
            let run = "&tenon_lang::RunStep<tenon_lang::Value, tenon_lang::Value>";
            let (ps, r) = p.ty.params_of();
            let pa = taken(g, ps)?;
            let pr = rust_type(g, r)?;
            let step = |f: &str| format!("rt::StepFn(move |cx: &tenon_lang::Cx, x: {pa}| -> Result<{pr}, tenon_lang::Error> {{ tenon_lang::Step::call({f}, cx, rt::Conv::value(&x)).map(|v| rt::Conv::of(&v)) }}, tenon_lang::Step::id({f}, cx), move |cx: &tenon_lang::Cx| tenon_lang::Step::name({f}, cx))");
            match (p.rep, p.closure) {
                (ParamRep::Many, _) => {
                    head.push(format!("x{k}: &[tenon_lang::RunStep<tenon_lang::Value, tenon_lang::Value>]"));
                    writeln!(body, "    let s{k}: Vec<_> = x{k}.iter().map(|f| {}).collect();", step("f")).unwrap();
                    writeln!(body, "    let d{k}: Vec<&dyn tenon_lang::Step<{pa}, {pr}>> = s{k}.iter().map(|s| s as &dyn tenon_lang::Step<{pa}, {pr}>).collect();").unwrap();
                    args.push(format!("&d{k}[..]"));
                }
                (_, false) => {
                    head.push(format!("x{k}: {run}"));
                    args.push(format!("&{}", step(&format!("x{k}"))));
                }
                (_, true) => {
                    closures = true;
                    head.push(format!("x{k}: {run}"));
                    let ys: Vec<String> = (0..ps.len()).map(|j| format!("y{j}")).collect();
                    let outs = ys.iter().zip(ps).map(|(y, t)| out_whole(g, t, y)).collect::<R<Vec<_>>>()?;
                    let x = match outs.len() {
                        1 => outs[0].clone(),
                        _ => tuple_of(&outs, joined),
                    };
                    let back = closure_gives(g, r, r, full)?;
                    args.push(format!("|{}| {{ let x: {pa} = {x}; match tenon_lang::Step::call(x{k}, cx, rt::Conv::value(&x)) {{ Ok(v) => {{ let v: {pr} = rt::Conv::of_taken(&v, true); {back} }} Err(e) => rt::fail(e) }} }}", ys.join(", ")));
                }
            }
            continue;
        }
        if p.literal == Some(tenon_lang::OfLiteral::Text) {
            head.push(format!("x{k}: &str"));
            args.push(format!("x{k}"));
            continue;
        }
        let t = rust_type(g, &p.ty)?;
        match method {
            true => {
                head.push(format!("x{k}: &tenon_lang::Value"));
                writeln!(body, "    let a{k}: {t} = rt::Conv::of(x{k});").unwrap();
            }
            false => {
                head.push(format!("x{k}: rt::Taken<'_>"));
                writeln!(body, "    let a{k}: {t} = x{k}.of();").unwrap();
            }
        }
        let e = match (p.mutable, holds_rc(&p.ty)) {
            (true, _) => mutable_arg(g, sig, p, &p.ty, &format!("a{k}"), full)?,
            (false, true) => given_of(g, &p.ty, &p.ty, &format!("a{k}"), full)?,
            (false, false) => pass_expr(g, &p.ty, &p.ty, &format!("&a{k}"), full, false, typed_by_function(p))?,
        };
        args.push(match (p.mutable, p.rust) {
            (false, Some(t)) => format!("rt::arg_as::<{t}>({e})"),
            _ => e,
        });
    }
    let wrap = wrap_of(&gives(sig, &sig.result), false);
    let call = match closures {
        true => format!("rt::caught(|| {wrap}({path}({})).named({:?}))?", args.join(", "), full.to_string()),
        false => format!("{wrap}({}).named({:?})?", on_host("cx", &path, &args, reads_types(sig)), full.to_string()),
    };
    let (result, end) = match &sig.result {
        _ if tails => ("tenon_lang::Tail<tenon_lang::Value>".to_string(), format!("    Ok(rt::tail_value({call}))")),
        Ty::Nothing => ("()".to_string(), format!("    {call};\n    Ok(())")),
        t => {
            let rt = rust_type(g, t)?;
            let r = match params.iter().any(|p| p.mutable) {
                true => mutable_call(g, sig, t, &call, full)?,
                false => out_expr(g, t, &call, full)?,
            };
            (String::from("tenon_lang::Value"), format!("    let r: {rt} = {r};\n    Ok(rt::Conv::value(&r))"))
        }
    };
    Ok(format!("fn w{n}({}) -> Result<{result}, tenon_lang::Error> {{\n{body}{end}\n}}\n", head.join(", ")))
}

/// The Rust type compiled code holds a value of type `t` of the declaration `sig` of `full` as, which `rt::Conv` converts: not of a
/// type variable, nor holding a function or a sum whose `enum` has no `Conv` (one holding a
/// function or a value held in an `Rc`).
fn rust_type(g: &mut Gen, full: Full, sig: &tenon_lang::Sig, t: &Ty) -> R<String> {
    let error = || format!("{full}: a value of type {} does not run in process", sig.type_text(t));
    let mut var = None;
    t.holds(true, &mut |t| {
        if let Ty::Var(k) = t {
            var = Some(*k);
        }
        var.map(|_| true)
    });
    if let Some(v) = var.and_then(|k| type_var(sig, k)) {
        let at = v.at.map(|at| format!("{at}: ")).unwrap_or_default();
        let near = v.near.map(|n| format!("; did you mean {n}?")).unwrap_or_default();
        return Err(format!("{at}{}: no type named {} is known here, so it is a type variable{near}", error(), v.name));
    }
    if has_vars(t) || !converts(g, t)? {
        return Err(error());
    }
    g.rty(t).map_err(|e| format!("{full}: {e}"))
}

/// Whether `rt::Conv` converts the Rust type of `t`.
fn converts(g: &mut Gen, t: &Ty) -> R<bool> {
    let parts = match t {
        _ if let Some((_, ts)) = t.rust_sum() => ts,
        Ty::Fn(..) => return Ok(false),
        Ty::Sum(_) | Ty::Rec(_) => return Ok(!g.valueless(t)?),
        Ty::Foreign(_, ts) | Ty::Tuple(ts) => &ts[..],
        _ => return Ok(true),
    };
    for t in parts {
        if !converts(g, t)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn pathless(module: Sym, name: Sym) -> String {
    format!("the foreign type {module}.{name} declares no Rust path")
}

/// The Rust function `pub(crate) fn register(l: &mut tenon_lang::Library)` registering the code
/// of the library named `library`, installed, whose functions and types are a host's own, written
/// for the language (`typed!`, `Foreign`) at the paths its sources declare: each foreign type
/// and `extern` item the host has not registered yet (`Library::has_type`, `has_code`) at its
/// declared path. An item taking a function, with a type variable, a constraint or a tuple of more
/// than 12 positions is generic in
/// Rust, at types only the host knows, so it is left to the host, as are an item with a `@mut`
/// or `@rust` parameter and a foreign type with parameters.
pub fn host_registration(library: &str) -> Result<String, tenon_lang::Error> {
    let sources = tenon_lang::installed().library_sources(library);
    if sources.is_empty() {
        return Err(tenon_lang::Error::new(format!("no library {library} with sources is installed")));
    }
    read_impls(&sources.iter().map(|(_, m)| m.as_str()).collect::<Vec<_>>())?;
    host_items(&sources).map_err(tenon_lang::Error::new)
}

fn host_items(sources: &[(&'static str, Sym)]) -> R<String> {
    let mut out = String::from("/// Registers the code of the library's items the host has not registered (`tenon_rust::host_registration`).\npub(crate) fn register(l: &mut tenon_lang::Library) {\n");
    for &(source, module) in sources {
        for DeclaredType { name, carrier, params, path, .. } in module_types(module) {
            if !params.is_empty() {
                continue;
            }
            let path = path.ok_or_else(|| pathless(module, name))?;
            let line = match carrier {
                Carrier::Obj => format!("l.foreign::<{path}>({path:?})"),
                Carrier::Word => format!("l.word::<{path}>({:?}, {path:?})", name.as_str()),
                c => format!("l.carried::<{path}>({:?}, {path:?}, tenon_lang::Carrier::{c:?})", name.as_str()),
            };
            writeln!(out, "    if !l.has_type({:?}) {{\n        {line};\n    }}", name.as_str()).unwrap();
        }
        for (full, sig, path) in module_externs(module) {
            let generic = !sig.wheres.is_empty()
                || has_vars(&sig.result)
                || sig.params.iter().chain(&sig.last).any(|p| p.tail || p.mutable || p.rust.is_some() || matches!(p.ty, Ty::Fn(..)) || has_vars(&p.ty) || holds_long(&p.ty))
                || holds_long(&sig.result);
            if generic {
                continue;
            }
            let path = path.ok_or_else(|| format!("{full} declares no Rust path"))?;
            let name = Full::new(Sym::of(source), full.name()).to_string();
            writeln!(out, "    if !l.has_code({name:?}) {{\n        l.typed({name:?}, tenon_lang::Named {{ f: {path}, path: {:?} }});\n    }}", path.as_str()).unwrap();
        }
    }
    out += "}\n";
    Ok(out)
}

/// Reads a program importing `modules` (those no library opens, which every program reads), so
/// the `extern` methods of their implementations are known (`ir::module_externs`).
fn read_impls(modules: &[&str]) -> Result<tenon_lang::Compiled, tenon_lang::Error> {
    let opened: Vec<&str> = tenon_lang::installed().modules().into_iter().filter(|m| m.opened).map(|m| m.name).collect();
    let imports: String = modules.iter().filter(|m| !opened.contains(m)).map(|m| format!("(import @qualified {m})\n")).collect();
    crate::read(imports)
}
