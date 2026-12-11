//! The code registering a library declared by its source alone, so programs on it run in process
//! (`tenon`, sessions): each `extern` item a function on the values the call is given
//! (`rt::Taken`), which makes its arguments the compiled types (`rt::Conv`) and calls the item's Rust path as compiled code does (`rt::Pass`,
//! `rt::Given`, `rt::Back`); each foreign type held in an `Rc` an `rt::Held`, its name and the
//! wrappers of its `show` and `==` registered by `rt::held`.

use std::fmt::Write;
use tenon_lang::{Carrier, Full, Sym};
use tenon_lang::ir::*;
use super::{Gen, Pin, R};
use super::calls::{given, mutable_arg, mutable_call, out_expr, pass_expr};
use super::types::has_vars;

/// A source of a library: its module, the canonical path of its file and its text.
pub struct Source<'a> {
    pub module: &'a str,
    pub file: &'a std::path::Path,
    pub text: &'a str,
}

/// The Rust items registering each library of `sources`, installed with them (each source read,
/// so the `extern` methods of its implementations are known): per library a
/// `pub fn library_MODULE() -> tenon_lang::Library` and its functions, after the `use` items they
/// need, for a module or crate root of their own; the parameters `pins` given their fixed Rust
/// types.
pub fn registration(sources: &[Source], pins: &[Pin]) -> R<String> {
    let modules: Vec<&str> = sources.iter().map(|s| s.module).collect();
    let c = read_impls(&modules)?;
    let p = tenon_lang::ir::compile(&c).map_err(|e| e.to_string())?;
    p.with_names(|| libraries(&mut Gen::new(&p, pins), sources))
}

/// `registration`, the Rust types of the values `g` gives, each sum's `enum` written once before
/// the functions.
fn libraries(g: &mut Gen, sources: &[Source]) -> R<String> {
    let mut out = String::new();
    let mut n = 0;
    for s in sources {
        let module = Sym::of(s.module);
        let mut lib = format!(
            "pub fn library_{m}() -> tenon_lang::Library {{\n    let mut lib = tenon_lang::Library::new({m:?});\n    lib.source_file({m:?}, std::path::Path::new({f:?}), {t:?});\n",
            m = s.module,
            f = s.file.to_string_lossy(),
            t = s.text
        );
        let mut held = Vec::new();
        for (name, carrier, cloned, generic, path) in module_types(module) {
            let path = path.ok_or_else(|| format!("the foreign type {module}.{name} declares no Rust path"))?;
            match (carrier, cloned) {
                (Carrier::Obj, false) if !generic => {
                    writeln!(lib, "    lib.carried::<tenon_lang::rt::Held<{path}>>({:?}, {path:?}, tenon_lang::Carrier::Obj);", name.as_str()).unwrap();
                    held.push((name, path));
                }
                (Carrier::Obj, true) => writeln!(lib, "    lib.foreign::<{path}>({path:?});").unwrap(),
                _ => return Err(format!("the foreign type {module}.{name} runs in process only as an obj type without parameters")),
            }
        }
        let mut wrappers = Vec::new();
        for (full, sig, path) in module_externs(module) {
            let path = path.ok_or_else(|| format!("{full} declares no Rust path"))?;
            n += 1;
            writeln!(out, "{}", wrapper(g, n, full, sig, path)?).unwrap();
            writeln!(lib, "    lib.typed({:?}, tenon_lang::Named {{ f: w{n}, path: {:?} }});", full.to_string(), path.as_str()).unwrap();
            wrappers.push((full, n));
        }
        let method = |role: Role, name: Sym| -> String {
            let found = role_trait(role).into_iter().flat_map(|t| extern_methods(t, 0)).find(|(_, t)| t.foreign_name() == Some(name));
            match found.and_then(|(full, _)| wrappers.iter().find(|(f, _)| *f == full)) {
                Some((_, n)) => format!("Some(w{n})"),
                None => "None".into(),
            }
        };
        for (name, path) in held {
            let (show, eq) = (method(Role::Show, name), method(Role::Eq, name));
            writeln!(lib, "    rt::held::<{path}>(rt::HeldType {{ name: {:?}, show: {show}, eq: {eq} }});", name.as_str()).unwrap();
        }
        lib += "    lib\n}\n\n";
        out += &lib;
    }
    Ok(format!("use tenon_lang::rt::{{self, Fallible, Plain}};\n#[allow(unused_imports)]\nuse std::rc::Rc;\n\n{}{out}", g.enums.concat()))
}

/// The function `w{n}` running the `extern` item `full` declared `sig` at the Rust path `path`:
/// an item's arguments given (`rt::Taken`), a method's borrowed; a function argument run in
/// process (`RunStep`), passed as an `rt::StepFn` or, `@closure`, as a Rust closure, those of a
/// parameter written `...` as a slice of `Step`s; a `@tail` parameter as the library function's own
/// `TailParam`, its `Tail` made the language's.
fn wrapper(g: &mut Gen, n: usize, full: Full, sig: &tenon_lang::Sig, path: Sym) -> R<String> {
    let unsupported = |what: &str| Err(format!("{full}: {what} does not run in process"));
    if !sig.wheres.is_empty() {
        return unsupported("a function with constraints");
    }
    let params: Vec<&tenon_lang::Param> = sig.params.iter().chain(&sig.last).collect();
    // A dictionary gives a method the values it compares or writes, which it holds.
    let method = full.name().starts_with('(');
    let fns = params.iter().any(|p| (matches!(p.ty, Ty::Fn(..)) && !p.tail) || p.rep == ParamRep::Many);
    let tails = params.iter().any(|p| p.tail);
    let pinned: Vec<bool> = params.iter().map(|p| g.pinned(full, sig, p)).collect();
    let mut rust_type = |t: &Ty| rust_type(g, t).map_err(|e| format!("{full}: {e}"));
    let mut head = Vec::new();
    if fns {
        head.push("cx: &tenon_lang::Cx".to_string());
    }
    let mut body = String::new();
    let mut args = Vec::new();
    let mut closures = false;
    for (k, p) in params.iter().enumerate() {
        if p.tail {
            head.push(format!("x{k}: tenon_lang::TailParam<tenon_lang::Value>"));
            args.push(format!("rt::tail_as(x{k})"));
            continue;
        }
        if let Ty::Fn(..) = &p.ty {
            let run = "&tenon_lang::RunStep<tenon_lang::Value, tenon_lang::Value>";
            let (ps, r) = super::types::params_of(&p.ty);
            let ts: Vec<String> = ps.iter().map(|t| rust_type(t)).collect::<R<_>>()?;
            let pa = match ts.len() {
                1 => ts[0].clone(),
                _ => format!("({},)", ts.join(", ")),
            };
            let pr = rust_type(r)?;
            let step = format!("rt::StepFn(move |cx: &tenon_lang::Cx, x: {pa}| -> Result<{pr}, tenon_lang::Error> {{ tenon_lang::Step::call(f, cx, rt::Conv::value(&x)).map(|v| rt::Conv::of(&v)) }}, None)");
            match (p.rep, p.closure) {
                (ParamRep::Many, true) => return unsupported("a @closure parameter written ..."),
                (ParamRep::Many, false) => {
                    head.push(format!("x{k}: &[tenon_lang::RunStep<tenon_lang::Value, tenon_lang::Value>]"));
                    writeln!(body, "    let s{k}: Vec<_> = x{k}.iter().map(|f| {step}).collect();").unwrap();
                    writeln!(body, "    let d{k}: Vec<&dyn tenon_lang::Step<{pa}, {pr}>> = s{k}.iter().map(|s| s as &dyn tenon_lang::Step<{pa}, {pr}>).collect();").unwrap();
                    args.push(format!("&d{k}[..]"));
                }
                (_, false) => {
                    head.push(format!("x{k}: {run}"));
                    writeln!(body, "    let f = x{k};\n    let s{k} = {step};").unwrap();
                    args.push(format!("&s{k}"));
                }
                (_, true) => {
                    closures = true;
                    head.push(format!("x{k}: {run}"));
                    let ys: Vec<String> = (0..ts.len()).map(|j| format!("y{j}")).collect();
                    let outs: Vec<String> = ys.iter().map(|y| format!("rt::Out::out({y})")).collect();
                    let x = match outs.len() {
                        1 => outs[0].clone(),
                        _ => format!("({},)", outs.join(", ")),
                    };
                    let back = match holds_rc(r) {
                        true => format!("match rt::Given::given(v, &mut Default::default(), {:?}) {{ Ok(v) => v, Err(e) => rt::fail(e) }}", full.to_string()),
                        false => "rt::Pass::pass(&v, &mut Default::default())".to_string(),
                    };
                    args.push(format!("|{}| {{ let x: {pa} = {x}; match tenon_lang::Step::call(x{k}, cx, rt::Conv::value(&x)) {{ Ok(v) => {{ let v: {pr} = rt::Conv::of(&v); {back} }} Err(e) => rt::fail(e) }} }}", ys.join(", ")));
                }
            }
            continue;
        }
        let t = rust_type(&p.ty)?;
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
        args.push(match (p.mutable, holds_rc(&p.ty)) {
            (true, _) => mutable_arg(&format!("a{k}"), full),
            _ if pinned[k] => format!("rt::Canon::canon(&a{k})"),
            (false, true) => given(&format!("a{k}"), full),
            (false, false) => pass_expr(&p.ty, &format!("&a{k}"), full, true),
        });
    }
    let call = match (closures, fns) {
        (true, _) => format!("rt::caught(|| rt::wrap({path}({})).ok({:?}))?", args.join(", "), full.to_string()),
        (false, true) => format!("rt::wrap(rt::host(cx, {path}, ({},))).ok({:?})?", args.join(", "), full.to_string()),
        (false, false) => format!("rt::wrap({path}({})).ok({:?})?", args.join(", "), full.to_string()),
    };
    let (result, end) = match &sig.result {
        _ if tails => ("tenon_lang::Tail<tenon_lang::Value>".to_string(), format!("    Ok(rt::tail_value({call}))")),
        Ty::Nothing => ("()".to_string(), format!("    {call};\n    Ok(())")),
        t => {
            let rt = rust_type(t)?;
            let r = match params.iter().any(|p| p.mutable) {
                true => mutable_call(sig, t, &call, full),
                false => out_expr(&call, full),
            };
            (String::from("tenon_lang::Value"), format!("    let r: {rt} = {r};\n    Ok(rt::Conv::value(&r))"))
        }
    };
    Ok(format!("fn w{n}({}) -> Result<{result}, tenon_lang::Error> {{\n{body}{end}\n}}\n", head.join(", ")))
}

/// The Rust type compiled code holds a value of type `t` as, which `rt::Conv` converts: not of a
/// type variable, nor a sum holding a function or a value held in an `Rc`, whose `enum` has no
/// `Conv`.
fn rust_type(g: &mut Gen, t: &Ty) -> R<String> {
    let out = || Err(format!("a value of type {} does not run in process", ty_text(t)));
    if has_vars(t) || matches!(t, Ty::Fn(..)) {
        return out();
    }
    if sums(t).into_iter().map(|s| g.valueless(&s)).collect::<R<Vec<bool>>>()?.contains(&true) {
        return out();
    }
    g.rty(t)
}

/// The outermost sums other than options `t` holds, `t` itself where it is one.
fn sums(t: &Ty) -> Vec<Ty> {
    match t {
        Ty::Sum(s) if t.opt_of().is_some() => s.tags.iter().filter_map(|(_, c)| c.as_ref()).flat_map(sums).collect(),
        Ty::Sum(_) | Ty::Rec(_) => vec![t.clone()],
        Ty::Foreign(_, ts) | Ty::Tuple(ts) => ts.iter().flat_map(sums).collect(),
        Ty::Returned(x) => sums(x),
        _ => Vec::new(),
    }
}

/// The Rust function `pub(crate) fn register(l: &mut tenon_lang::Library)` registering the code
/// of the library of `modules`, installed, whose functions and types are a host's own, written
/// for the language (`typed!`, `Foreign`) at the paths its sources declare: each foreign type
/// and `extern` item the host has not registered yet (`Library::has_type`, `has_code`) at its
/// declared path. An item taking a function, with a type variable or a constraint is generic in
/// Rust, at types only the host knows, so it is left to the host, as are a `@mut` item and a
/// foreign type with parameters.
pub fn host_registration(modules: &[&str]) -> R<String> {
    read_impls(modules)?;
    let mut out = String::from("/// Registers the code of the library's items the host has not registered (`tenon_rust::host_registration`).\npub(crate) fn register(l: &mut tenon_lang::Library) {\n");
    for m in modules {
        let module = Sym::of(m);
        for (name, carrier, _, _, path) in module_types(module) {
            let Some(path) = path.filter(|p| !p.contains('<')) else { continue };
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
                || sig.params.iter().chain(&sig.last).any(|p| p.tail || p.mutable || matches!(p.ty, Ty::Fn(..)) || has_vars(&p.ty));
            if generic {
                continue;
            }
            let path = path.ok_or_else(|| format!("{full} declares no Rust path"))?;
            let full = full.to_string();
            writeln!(out, "    if !l.has_code({full:?}) {{\n        l.typed({full:?}, tenon_lang::Named {{ f: {path}, path: {:?} }});\n    }}", path.as_str()).unwrap();
        }
    }
    out += "}\n";
    Ok(out)
}

/// Reads a program importing `modules` (those no library opens, which every program reads), so
/// the `extern` methods of their implementations are known (`ir::module_externs`).
fn read_impls(modules: &[&str]) -> R<tenon_lang::Compiled> {
    let opened: Vec<&str> = tenon_lang::installed().modules().into_iter().filter(|m| m.opened).map(|m| m.name).collect();
    let imports: String = modules.iter().filter(|m| !opened.contains(m)).map(|m| format!("(import @qualified {m:?})\n")).collect();
    crate::read(imports).map_err(|e| format!("the methods of the implementations of {}: {e}", modules.join(", ")))
}
