use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt::Write;
use tenon_lang::Full;
use tenon_lang::ir::*;
use super::{R, Gen, Pass, pass_of, CX_ARG};
use super::types::{head_matches, matches_ty, own_carrier, sum_of, unfold, word};
use super::calls::{host_path, method_param, method_reads_types, of_host, on_host, wrap_of};
use super::convert::{argument, lent_rc, out_makes, same, take, told, whole};
use super::tuples::named;

impl<'p> Gen<'p> {
    // Dictionaries: eq, ord and show of a type, each a function.

    pub(super) fn dict_fn(&mut self, m: Dm, t: &Ty) -> R<String> {
        let t = t.clone();
        let key = (m, self.type_key(&t)?);
        if let Some(n) = self.dicts.get(&key) {
            return Ok(n.clone());
        }
        let n = format!("{}_{}", match m {
            Dm::Eq => "eq",
            Dm::Lt => "lt",
            Dm::Le => "le",
            Dm::Show => "show",
        }, self.dicts.len());
        self.dicts.insert(key, n.clone());
        self.dict_queue.push((m, t, n.clone()));
        Ok(n)
    }

    /// The function that compares two values of type `t`, whose `==` is structural, given the
    /// context, where one it compares is of a Rust type without `rt::Same` (`own_carrier`); else
    /// none: `rt::Same` does, written here for each `enum` it compares.
    pub(super) fn by_structure(&mut self, t: &Ty) -> R<Option<String>> {
        let key = self.type_key(t)?;
        let same = match self.compared.get(&key) {
            Some(same) => *same,
            None => {
                let parts = self.compared_in(t)?;
                let same = !parts.iter().any(own_carrier);
                if same {
                    for x in parts.iter().filter(|x| sum_of(x).is_some() && x.rust_sum().is_none()) {
                        let name = self.rty(x)?;
                        let i: usize = name.trim_start_matches('S').parse().map_err(|_| format!("the sum {} held as {name}", ty_text(x)))?;
                        if let Some((slot, at, text)) = self.sames[i].take() {
                            self.enums[slot].insert_str(at, &text);
                        }
                    }
                }
                self.compared.insert(key, same);
                same
            }
        };
        Ok(match same {
            true => None,
            false => Some(self.dict_fn(Dm::Eq, t)?),
        })
    }

    /// The types of the values `==` by structure compares in one of type `t`, `t` first: what a
    /// tuple holds, what a sum carries, and the type arguments whose `eq` the `where` of a foreign
    /// type's `eq` asks for.
    fn compared_in(&mut self, t: &Ty) -> R<Vec<Ty>> {
        let eq = trait_of(Role::Eq)?;
        let mut out = vec![t.clone()];
        let mut seen = FxHashSet::default();
        seen.insert(self.type_key(t)?);
        let mut k = 0;
        while k < out.len() {
            let t = out[k].clone();
            let parts = match &t {
                Ty::Tuple(ts) => ts.to_vec(),
                Ty::Foreign(_, ts) if !ts.is_empty() => {
                    let Some((full, head)) = extern_methods(eq, 0).into_iter().find(|(_, h)| head_matches(h, &t)) else {
                        return Err(format!("no implementation of {eq} for {}", ty_text(&t)));
                    };
                    let mut vars = FxHashMap::default();
                    matches_ty(&head, &t, &mut vars);
                    let wheres = extern_decl(full).map_or(&[][..], |d| &d.wheres);
                    wheres.iter().filter(|(_, w)| w.full_name() == eq).filter_map(|(v, _)| vars.get(v).cloned()).collect()
                }
                t => sum_of(t).map_or_else(Vec::new, |s| s.tags.iter().filter_map(|(_, c)| c.as_ref().map(|c| unfold(c, t))).collect()),
            };
            for x in parts {
                if seen.insert(self.type_key(&x)?) {
                    out.push(x);
                }
            }
            k += 1;
        }
        Ok(out)
    }

    pub(super) fn drain_dicts(&mut self) -> R<()> {
        while let Some((m, t, n)) = self.dict_queue.pop() {
            let rt = self.rty(&t)?;
            let mut body = self.dict_body(m, &t)?;
            if sum_of(&t).is_some() {
                let call = match m {
                    Dm::Show => format!("{n}(cx, x)"),
                    _ => format!("{n}(cx, a, b)"),
                };
                body = format!("    if rt::stack_low() {{
        return rt::on_new_stack(|| {call});
    }}
{body}");
            }
            let text = match m {
                Dm::Eq | Dm::Lt | Dm::Le => format!("fn {n}(cx: &Cx, a: &{rt}, b: &{rt}) -> Result<bool, Error> {{\n{body}\n}}\n\n"),
                Dm::Show => format!("fn {n}(cx: &Cx, x: &{rt}) -> Result<String, Error> {{\n{body}\n}}\n\n"),
            };
            self.dict_out.push_str(&text);
        }
        Ok(())
    }

    /// The zero-sized type that implements the Rust trait of the trait `tr` for the Rust type of
    /// `t`, each method calling the dictionary function of that method (`dict_fn`), or for a trait
    /// without a role the `extern` method of the implementation for `t`.
    pub(super) fn dict_type(&mut self, tr: Full, t: &Ty) -> R<String> {
        let rt = self.rty(t)?;
        let key = (tr, self.type_key(t)?);
        if let Some(n) = self.dict_types.get(&key) {
            return Ok(n.clone());
        }
        let n = format!("D{}", self.dict_types.len());
        self.dict_types.insert(key, n.clone());
        let rust = rust_trait(tr).ok_or_else(|| format!("trait {tr} declares no Rust trait"))?;
        let role = role_of(tr);
        let mut methods = String::new();
        for (k, rm) in rust.methods.iter().enumerate() {
            let mut ps = String::new();
            let mut xs = Vec::new();
            for (j, p) in rm.params.iter().enumerate() {
                write!(ps, ", x{j}: &{}", self.rty(&at_type(p, t))?).unwrap();
                xs.push(format!("x{j}"));
            }
            let call = match role {
                Some(m) => {
                    let e = format!("{}(cx, {})?", self.dict_fn(Dm::of(m, k), t)?, xs.join(", "));
                    match m {
                        Role::Eq | Role::Ord => self.truth(&at_type(&rm.result, t), &e)?,
                        Role::Show => format!("rt::Back::back({e})"),
                    }
                }
                None if let Some(fs) = self.def_method(tr, k, t) => self.instance_call(&fs, &rm.params, &rm.result, t, &xs)?,
                None => {
                    let full = extern_methods(tr, k).into_iter().find(|(_, h)| head_matches(h, t)).map(|(f, _)| f);
                    let full = full.ok_or_else(|| format!("no dictionary of {tr} for {} for the Rust backend", ty_text(t)))?;
                    if extern_decl(full).is_none_or(|d| !d.wheres.is_empty()) {
                        return Err(format!("the method {full} of a trait without a role takes dictionaries"));
                    }
                    let sig = extern_sig(full);
                    let mut args = Vec::new();
                    for (j, (x, p)) in xs.iter().zip(&rm.params).enumerate() {
                        args.push(self.method_arg(sig.as_ref(), j, &at_type(p, t), x, full)?);
                    }
                    let r = at_type(&rm.result, t);
                    let wrap = wrap_of(&r, of_host(full) || sig.is_some());
                    let call = format!("{wrap}({}).ok({:?})?", on_host("cx", &host_path(full)?, &args, sig.is_none() && method_reads_types(full)), full.to_string());
                    match xs.is_empty() && sig.as_ref().is_some_and(|s| same(&s.result, &r)) {
                        // Without arguments only the result tells a generic Rust function its type arguments.
                        true => call,
                        false => self.method_result(sig.as_ref(), &r, &call)?,
                    }
                }
            };
            let r = self.rty(&at_type(&rm.result, t))?;
            writeln!(methods, "    #[inline]\n    fn {}(&self, cx: &Cx{ps}) -> Result<{r}, Error> {{\n        Ok({call})\n    }}", rm.name).unwrap();
        }
        write!(self.dict_out, "pub struct {n};\n\nimpl {}<{rt}> for {n} {{\n{methods}}}\n\n", rust.path).unwrap();
        Ok(n)
    }

    /// The instances of the `def` that is method `k` of the implementation of `tr` for `t`.
    fn def_method(&self, tr: Full, k: usize, t: &Ty) -> Option<Vec<FnId>> {
        let i = self.p.impls.iter().find(|i| i.tr == tr && head_matches(&i.head, t))?;
        match i.methods.get(k)? {
            MethodImpl::Instances(fs) => Some(fs.clone()),
            _ => None,
        }
    }

    /// The call of the instance among `fs` whose parameters and result are `params` and
    /// `result` at the type `t`, on the references `xs`.
    fn instance_call(&mut self, fs: &[FnId], params: &[Ty], result: &Ty, t: &Ty, xs: &[String]) -> R<String> {
        let mut want = Vec::new();
        for p in params.iter().chain([result]) {
            want.push(self.type_key(&at_type(p, t))?);
        }
        let mut found = None;
        for f in fs.iter().copied() {
            let g = self.p.function(f);
            let tys: Vec<Ty> = g.params.iter().map(|q| g.local(q.local).ty.clone()).chain(g.input.map(|l| g.local(l).ty.clone())).chain([g.result.clone()]).collect();
            let mut keys = Vec::new();
            for x in &tys {
                keys.push(self.type_key(x)?);
            }
            if keys == want {
                found = Some(f);
                break;
            }
        }
        let f = found.ok_or_else(|| format!("no instance of a method for {}", ty_text(t)))?;
        let g = self.p.function(f);
        let mut given = Vec::new();
        let passes = g.params.iter().map(|q| (pass_of(q), q.local)).chain(g.input.map(|l| (super::input_pass(g), l)));
        for ((pass, l), x) in passes.zip(xs) {
            given.push(match pass {
                Pass::Ref if !word(&g.local(l).ty) => x.clone(),
                _ => format!("{x}.clone()"),
            });
        }
        Ok(format!("f{f}({CX_ARG}{f}{CX_ARG}{})?", given.join(", ")))
    }

    /// The type of a reference to a value of type `t` with its dictionary of `tr`
    /// (`tenon_lang::Apply`), whose `apply` runs the methods of one parameter, and the Rust type it
    /// gives their result as: that of the shape `given`, where the host function's is known.
    pub(super) fn apply_type(&mut self, tr: Full, t: &Ty, given: Option<&Shape>) -> R<(String, String)> {
        let rt = self.rty(t)?;
        let key = (tr, format!("{} {}", self.type_key(t)?, given.map_or(String::new(), |s| format!("{s:?}"))));
        if let Some(n) = self.apply_types.get(&key) {
            return Ok(n.clone());
        }
        let d = self.dict_type(tr, t)?;
        let rust = rust_trait(tr).ok_or_else(|| format!("trait {tr} declares no Rust trait"))?;
        let ones: Vec<(usize, &RustMethod)> = rust.methods.iter().enumerate().filter(|(_, m)| m.params.len() == 1).collect();
        let Some((_, first)) = ones.first() else { return Err(format!("trait {tr} has no method of one parameter")) };
        let r = match given {
            Some(s) => self.shape_ty(s, &at_type(&first.result, t))?,
            None => self.rty(&at_type(&first.result, t))?,
        };
        let n = format!("P{}", self.apply_types.len());
        let mut arms = String::new();
        for (k, m) in &ones {
            let to = at_type(&m.result, t);
            let made = match given {
                Some(s) if !same(s, &to) => format!(".map(|v| {})", take(s, &to, "&v")),
                _ => String::new(),
            };
            writeln!(arms, "            {k} => <{d} as {}<{rt}>>::{}(&{d}, cx, self.0){made},", rust.path, m.name).unwrap();
        }
        write!(self.dict_out, "pub struct {n}<'a>(pub &'a {rt});\n\nimpl tenon_lang::Apply<{r}> for {n}<'_> {{\n    fn apply(&self, cx: &Cx, k: usize) -> Result<{r}, Error> {{\n        match k {{\n{arms}            _ => unreachable!(\"a method of one parameter\"),\n        }}\n    }}\n}}\n\n").unwrap();
        self.apply_types.insert(key, (n.clone(), r.clone()));
        Ok((n, r))
    }

    /// The value of type `t` of the result `e` of an `extern` method of the signature `sig`.
    fn method_result(&mut self, sig: Option<&HostSig>, t: &Ty, e: &str) -> R<String> {
        match sig {
            Some(s) if !out_makes(&s.result, t) => self.give(&s.result, t, e),
            _ => super::calls::out_whole(self, t, e),
        }
    }

    /// Argument `k` of the `extern` method `full` of the signature `sig`, the value of type `t` the
    /// reference `x` is.
    fn method_arg(&mut self, sig: Option<&HostSig>, k: usize, t: &Ty, x: &str, full: Full) -> R<String> {
        Ok(match sig.and_then(|s| s.args().get(k)).map(|h| &h.shape) {
            Some(s) if lent_rc(s, t) => super::calls::given(&format!("Rc::clone({x})"), full),
            Some(s) if whole(s, t) => format!("Clone::clone({x})"),
            Some(s) => argument(s, t, x, full),
            None => match method_param(full, k, t) {
                (p, _) if in_rc(&p) => super::calls::given(&format!("Rc::clone({x})"), full),
                (p, _) if holds_rc(&p) => super::calls::given_of(self, &p, t, &format!("Clone::clone({x})"), full)?,
                (p, fit) => super::calls::pass_expr(self, &p, t, x, full, of_host(full), fit)?,
            },
        })
    }

    fn dict_body(&mut self, m: Dm, t: &Ty) -> R<String> {
        if let Ty::Tuple(ts) = t {
            let mut ds = Vec::new();
            for x in ts.iter() {
                ds.push(self.dict_fn(m, x)?);
            }
            let mut s = String::new();
            let mut parts = |x: &str| {
                let (bind, parts) = positions(ts.len(), x);
                if let Some(b) = bind {
                    writeln!(s, "    {b}").unwrap();
                }
                parts
            };
            match m {
                Dm::Eq => {
                    let (a, b) = (parts("a"), parts("b"));
                    for ((d, a), b) in ds.iter().zip(a).zip(b) {
                        writeln!(s, "    if !{d}(cx, {a}, {b})? {{ return Ok(false); }}").unwrap();
                    }
                    s += "    Ok(true)";
                }
                Dm::Lt | Dm::Le => {
                    let (a, b) = (parts("a"), parts("b"));
                    for ((x, a), b) in ts.iter().zip(a).zip(b) {
                        let (lt, le) = (self.dict_fn(Dm::Lt, x)?, self.dict_fn(Dm::Le, x)?);
                        writeln!(s, "    if {lt}(cx, {a}, {b})? {{ return Ok(true); }}\n    if !{le}(cx, {a}, {b})? {{ return Ok(false); }}").unwrap();
                    }
                    write!(s, "    Ok({})", m == Dm::Le).unwrap();
                }
                Dm::Show => {
                    let parts: Vec<String> = ds.iter().zip(parts("x")).map(|(d, x)| format!("{d}(cx, {x})?")).collect();
                    write!(s, "    Ok(format!(\"({})\", {}))", vec!["{}"; parts.len()].join(", "), parts.join(", ")).unwrap();
                }
            }
            return Ok(s);
        }
        let tr = trait_of(m.role())?;
        let lowered = self.p.impls.iter().find(|i| i.tr == tr && head_matches(&i.head, t)).map(|i| (i.head.clone(), i.methods.get(m.index()).cloned()));
        let read = || extern_methods(tr, m.index()).into_iter().find(|(_, h)| head_matches(h, t)).map(|(f, h)| (h, Some(MethodImpl::Extern(f))));
        // A comparison by structure names no implementation, so the IR has none of a derived `eq` only it uses.
        let derived = || sum_of(t).filter(|_| m == Dm::Eq).map(|s| (t.clone(), Some(MethodImpl::Derived(vec![Vec::new().into(); s.tags.len()]))));
        let (head, first) = lowered.or_else(read).or_else(derived).ok_or_else(|| format!("no implementation of {tr} for {}", ty_text(t)))?;
        if let Some(MethodImpl::Extern(full)) = first {
            let path = host_path(full)?;
            let decl = extern_decl(full).ok_or_else(|| format!("the method {full} without a declaration"))?;
            let mut vars = FxHashMap::default();
            matches_ty(&head, t, &mut vars);
            let mut args = Vec::new();
            for (v, w) in &decl.wheres {
                let at = vars.get(v).ok_or_else(|| format!("{full} without the type of its constraint"))?;
                args.push(format!("&{}", self.dict_type(w.full_name(), at)?));
            }
            let xs: &[&str] = match m {
                Dm::Show => &["x"],
                _ => &["a", "b"],
            };
            let sig = extern_sig(full);
            for (k, x) in xs.iter().enumerate() {
                args.push(match decl.params.iter().chain(&decl.last).nth(k) {
                    Some(p) if sig.is_some() && told(&p.ty, &decl.wheres) => super::calls::pass(x),
                    _ => self.method_arg(sig.as_ref(), k, t, x, full)?,
                });
            }
            let call = format!("rt::wrap({}).ok({:?})?", on_host("cx", &path, &args, sig.is_none() && method_reads_types(full)), full.to_string());
            return Ok(match m {
                Dm::Show => format!("    let r: Arc<str> = {};\n    Ok(r.to_string())", self.method_result(sig.as_ref(), &decl.result, &call)?),
                _ => format!("    let r: {} = {};\n    Ok(rt::Word::word(r) != 0)", self.rty(&decl.result)?, self.method_result(sig.as_ref(), &decl.result, &call)?),
            });
        }
        match first {
            Some(MethodImpl::Derived(fields)) => {
                let Some(s) = sum_of(t) else { return Err(format!("{} of {}", method_name(m.role()), ty_text(t))) };
                let name = self.rty(t)?;
                let variants = (0..s.tags.len()).map(|k| self.variant(t, k)).collect::<R<Vec<_>>>()?;
                let pat = |k: usize, bind: Option<&str>| match bind {
                    Some(x) => format!("{}({x})", variants[k]),
                    None => variants[k].clone(),
                };
                let mut arms = String::new();
                for (k, (tag, c)) in s.tags.iter().enumerate() {
                    let ct = c.as_ref().map(|c| unfold(c, t));
                    match (m, ct) {
                        (Dm::Eq | Dm::Lt | Dm::Le, Some(ct)) => {
                            let d = self.dict_fn(m, &ct)?;
                            writeln!(arms, "        ({}, {}) => {d}(cx, x, y),", pat(k, Some("x")), pat(k, Some("y"))).unwrap();
                        }
                        (Dm::Eq | Dm::Le, None) => writeln!(arms, "        ({}, {}) => Ok(true),", pat(k, None), pat(k, None)).unwrap(),
                        (Dm::Lt, None) => {}
                        (Dm::Show, Some(ct)) if !fields[k].is_empty() => {
                            let (bind, held) = match &ct {
                                Ty::Tuple(ts) if fields[k].len() > 1 => {
                                    let (bind, parts) = positions(ts.len(), "v");
                                    (bind, ts.iter().zip(parts).collect())
                                }
                                ct => (None, vec![(ct, "v".to_string())]),
                            };
                            let shown = held.into_iter().map(|(t, x)| Ok(format!("{}(cx, {x})?", self.dict_fn(m, t)?))).collect::<R<Vec<_>>>()?;
                            let names: Vec<String> = fields[k].iter().map(|f| format!("{:?}", f.as_str())).collect();
                            let call = format!("Ok(rt::by_field({:?}, &[{}], &[{}]))", tag.as_str(), names.join(", "), shown.join(", "));
                            writeln!(arms, "        {} => {{ {} {call} }}", pat(k, Some("v")), bind.unwrap_or_default()).unwrap();
                        }
                        (Dm::Show, Some(ct)) => {
                            let d = self.dict_fn(m, &ct)?;
                            writeln!(arms, "        {} => Ok(format!(\"({} {{}})\", {d}(cx, v)?)),", pat(k, Some("v")), tag).unwrap();
                        }
                        (Dm::Show, None) => writeln!(arms, "        {} => Ok({:?}.to_string()),", pat(k, None), tag.to_string()).unwrap(),
                    }
                }
                Ok(match m {
                    Dm::Eq => format!("    match (a, b) {{\n{arms}        _ => Ok(false),\n    }}"),
                    Dm::Lt | Dm::Le => {
                        let names: Vec<String> = s.tags.iter().enumerate().map(|(k, (tag, c))| match c {
                            Some(_) => format!("            {} => {:?},", pat(k, Some("_")), tag.to_string()),
                            None => format!("            {} => {:?},", pat(k, None), tag.to_string()),
                        }).collect();
                        format!("    let tag = |v: &{name}| match v {{\n{}\n        }};\n    match (a, b) {{\n{arms}        _ => Ok(tag(a) < tag(b)),\n    }}", names.join("\n"))
                    }
                    Dm::Show => format!("    match x {{\n{arms}    }}"),
                })
            }
            Some(MethodImpl::Instances(fs)) => {
                let fs = fs.clone();
                let key = self.type_key(t)?;
                let mut f = None;
                for k in fs.iter().copied() {
                    let g = self.p.function(k);
                    let first = g.params.iter().map(|q| &g.local(q.local).ty).chain(g.input.map(|l| &g.local(l).ty)).next().cloned();
                    if let Some(x) = first
                        && self.type_key(&x)? == key
                    {
                        f = Some(k);
                        break;
                    }
                }
                let f = f.ok_or_else(|| format!("no instance of {tr} for {}", ty_text(t)))?;
                let g = self.p.function(f);
                let args: Vec<&str> = match m {
                    Dm::Show => vec!["x"],
                    _ => vec!["a", "b"],
                };
                let mut given = Vec::new();
                let mut k = 0;
                for q in &g.params {
                    let pass = pass_of(q);
                    given.push(match pass {
                        Pass::Ref if !word(&g.local(q.local).ty) => args[k].to_string(),
                        _ => format!("{}.clone()", args[k]),
                    });
                    k += 1;
                }
                if let Some(l) = g.input {
                    given.push(match super::input_pass(g) {
                        Pass::Ref if !word(&g.local(l).ty) => args[k].to_string(),
                        _ => format!("{}.clone()", args[k]),
                    });
                }
                let call = format!("f{f}({CX_ARG}{f}{CX_ARG}{})?", given.join(", "));
                Ok(match m {
                    Dm::Show => format!("    Ok({call}.to_string())"),
                    _ => format!("    Ok({call} != 0)"),
                })
            }
            _ => Err(format!("the implementation of {tr} for {}", ty_text(t))),
        }
    }
}

/// What binds the positions of the tuple `x` of `n`, where they need names, and how each is written.
fn positions(n: usize, x: &str) -> (Option<String>, Vec<String>) {
    match named(n, |k| format!("{x}{k}")) {
        Some((pattern, names)) => (Some(format!("let {pattern} = {x};")), names),
        None => (None, (0..n).map(|k| format!("&{x}.{k}")).collect()),
    }
}

/// One method of the dictionary of a role, each a function (`dict_fn`): `==`, `<`, `<=`, `show`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Dm {
    Eq,
    Lt,
    Le,
    Show,
}

impl Dm {
    /// The method at place `k` of the trait of the role `r`.
    pub(super) fn of(r: Role, k: usize) -> Dm {
        match (r, k) {
            (Role::Eq, _) => Dm::Eq,
            (Role::Ord, 0) => Dm::Lt,
            (Role::Ord, _) => Dm::Le,
            (Role::Show, _) => Dm::Show,
        }
    }

    fn role(self) -> Role {
        match self {
            Dm::Eq => Role::Eq,
            Dm::Lt | Dm::Le => Role::Ord,
            Dm::Show => Role::Show,
        }
    }

    /// Its place among the methods of its trait.
    fn index(self) -> usize {
        match self {
            Dm::Le => 1,
            _ => 0,
        }
    }
}

/// The trait of the role `m`, whose dictionaries `dict_fn` makes.
fn trait_of(m: Role) -> R<Full> {
    role_trait(m).ok_or_else(|| format!("no trait has the role of {}", method_name(m)))
}

/// `p`, a type in a trait's variable 0, at the type `t`.
fn at_type(p: &Ty, t: &Ty) -> Ty {
    p.map_vars(&mut |k| if k == 0 { t.clone() } else { Ty::Var(k) })
}

fn method_name(m: Role) -> &'static str {
    match m {
        Role::Eq => "eq",
        Role::Ord => "ord",
        Role::Show => "show",
    }
}
