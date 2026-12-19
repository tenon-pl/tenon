use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt::Write;
use tenon_lang::{Carrier, Full, Sym};
use tenon_lang::ir::*;
use super::{R, Gen};
use super::tuples::{FLAT, tuple_ty};

/// The Rust types of a program: the shape of each type without a recursive sum, one node per
/// shape however often or however the type is written, each written once.
#[derive(Default)]
pub(super) struct Types {
    nodes: Vec<Node>,
    ids: FxHashMap<Key, usize>,
    /// The node of each type whose parts are shared, by the place of those parts and the type
    /// it is kept with; none for a type holding a recursive sum.
    of: FxHashMap<Place, (Ty, Option<usize>)>,
    /// The Rust type of each node and the depth of the type arguments it writes.
    text: Vec<Option<Text>>,
    valueless_memo: Vec<Option<bool>>,
    /// The name of each type written by a `type` item, by the text it names.
    aliases: FxHashMap<String, String>,
    /// The shape of each type that holds a recursive sum.
    shapes: FxHashMap<Ty, std::rc::Rc<(Shapes, usize)>>,
    /// The tags, by their sum's definition, whose value holds the positions of a tuple (`Sum::positions`).
    positions: FxHashSet<(Full, Sym)>,
}

/// The place of the shared parts of a type, and its kind.
type Place = (usize, u8, Option<Elem>);

/// The text of a node and the depth of the type arguments it writes.
type Text = (String, u8);

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Nothing,
    Foreign(Elem, Vec<usize>),
    Tuple(Vec<usize>),
    Fn(Vec<usize>, usize),
    Sum(Full, Vec<(Sym, Option<usize>)>),
}

impl Types {
    /// The node of `t`; none where `t` holds a recursive sum.
    fn node(&mut self, t: &Ty) -> R<Option<usize>> {
        let place = match t {
            Ty::Foreign(e, ts) if !ts.is_empty() => Some((ts.place(), 0, Some(*e))),
            Ty::Tuple(ts) => Some((ts.place(), 1, None)),
            Ty::Sum(s) => Some((std::sync::Arc::as_ptr(s) as usize, 2, None)),
            Ty::Rec(s) => Some((std::sync::Arc::as_ptr(s) as usize, 3, None)),
            _ => None,
        };
        if let Some(n) = place.and_then(|p| self.of.get(&p)) {
            return Ok(n.1);
        }
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.node(t));
        }
        let all = |ts: &mut dyn Iterator<Item = &Ty>, me: &mut Types| -> R<Option<Vec<usize>>> {
            let mut ks = Vec::new();
            for x in ts {
                match me.node(x)? {
                    Some(k) => ks.push(k),
                    None => return Ok(None),
                }
            }
            Ok(Some(ks))
        };
        let n = match t {
            Ty::Nothing => Some(self.add(Key::Nothing, Node::Nothing)),
            Ty::Foreign(e, args) => all(&mut args.iter(), self)?.map(|ks| self.add(Key::Foreign(*e, ks.clone()), Node::Foreign(t.clone(), ks))),
            Ty::Tuple(ts) => all(&mut ts.iter(), self)?.map(|ks| self.add(Key::Tuple(ks.clone()), Node::Tuple(ks))),
            Ty::Fn(..) => {
                let (ps, r) = t.params_of();
                match (all(&mut ps.iter(), self)?, self.node(r)?) {
                    (Some(ks), Some(r)) => Some(self.add(Key::Fn(ks.clone(), r), Node::Fn(ks, r))),
                    _ => None,
                }
            }
            // A recursive sum whose tags do not refer to it is the sum of its tags.
            Ty::Sum(s) | Ty::Rec(s) => {
                self.positions.extend(s.tags.iter().filter(|(n, _)| s.positions(*n)).map(|(n, _)| (s.def, *n)));
                let mut tags = Vec::new();
                let mut whole = true;
                for (n, c) in s.tags.iter() {
                    let c = match c {
                        Some(c) => match self.node(c)? {
                            Some(k) => Some(k),
                            None => {
                                whole = false;
                                break;
                            }
                        },
                        None => None,
                    };
                    tags.push((*n, c));
                }
                whole.then(|| self.add(Key::Sum(s.def, tags.clone()), Node::Sum(s.def, tags)))
            }
            Ty::RecVar(_) => None,
            Ty::Var(_) => return Err("a type variable after mono".into()),
        };
        if let Some(p) = place {
            self.of.insert(p, (t.clone(), n));
        }
        Ok(n)
    }

    /// The shape of `t`, which holds a recursive sum, its nodes merged, and the node `t` is there.
    fn shape(&mut self, t: &Ty) -> R<std::rc::Rc<(Shapes, usize)>> {
        if let Some(s) = self.shapes.get(t) {
            return Ok(s.clone());
        }
        let mut g = Shapes::default();
        let root = g.build(self, t, &mut Vec::new(), &mut FxHashMap::default())?;
        g.minimize();
        let s = std::rc::Rc::new((g, root));
        self.shapes.insert(t.clone(), s.clone());
        Ok(s)
    }

    fn add(&mut self, k: Key, n: Node) -> usize {
        if let Some(i) = self.ids.get(&k) {
            return *i;
        }
        let i = self.nodes.len();
        self.nodes.push(n);
        self.text.push(None);
        self.valueless_memo.push(None);
        self.ids.insert(k, i);
        i
    }

    fn kids(&self, n: usize) -> Vec<usize> {
        match &self.nodes[n] {
            Node::Foreign(_, ks) => ks.clone(),
            Node::Tuple(ts) => ts.clone(),
            Node::Fn(ps, r) => ps.iter().copied().chain([*r]).collect(),
            Node::Sum(_, tags) => tags.iter().filter_map(|(_, c)| *c).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether a value of node `n` can hold one that has no `Value` (`rt::Conv`): a function
    /// value, a foreign value held in an `Rc` or one of an `own_carrier`.
    fn valueless(&mut self, n: usize) -> bool {
        if let Some(b) = self.valueless_memo[n] {
            return b;
        }
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.valueless(n));
        }
        let b = matches!(&self.nodes[n], Node::Fn(..)) || matches!(&self.nodes[n], Node::Foreign(t, _) if in_rc(t) || own_carrier(t)) || self.kids(n).into_iter().any(|k| self.valueless(k));
        self.valueless_memo[n] = Some(b);
        b
    }
}

/// A type argument written in place: as it is where it writes type arguments one deep at most,
/// else by the name of a `type` item, so no text of a type nests deeper than two and each
/// is written once however deep the type is.
fn arg(g: &mut Gen, (s, depth): Text) -> Text {
    if depth < 2 {
        return (s, depth);
    }
    if let Some(n) = g.types.aliases.get(&s) {
        return (n.clone(), 0);
    }
    let n = format!("T{}", g.types.aliases.len());
    g.enums.push(format!("pub type {n} = {s};\n\n"));
    g.types.aliases.insert(s, n.clone());
    (n, 0)
}

/// `name<args>`-like text of type arguments: the deepest argument one deeper.
fn deeper(args: &[Text]) -> u8 {
    1 + args.iter().map(|a| a.1).max().unwrap_or(0)
}

/// The Rust type of a foreign type whose library is declared without code, so that only the crate
/// built shows whether it fits the declaration.
pub(super) struct Declared {
    pub(super) full: Full,
    pub(super) path: String,
}

impl Declared {
    /// The item checking that the type fits its declaration, whose errors `diagnose` reads; `in_process` for code registering it, where one Rust type holds the
    /// values of one foreign type held in an `Rc`, and a `@clone` one is named as it says itself.
    pub(super) fn check(&self, in_process: bool) -> String {
        let Declared { full, path } = self;
        let Some(f) = declared_type(*full) else { return String::new() };
        let (held, named) = match (in_process, f.cloned) {
            (true, false) => (" impl OneType for T {}", String::new()),
            (true, true) => ("", format!(" rt::declared_name::<T>({:?}, {:?});", full.module().as_str(), full.name().as_str())),
            (false, _) => ("", String::new()),
        };
        let fits = match (f.carrier, f.cloned) {
            (Carrier::Word, _) => "declared_word",
            (Carrier::Float, _) => "declared_float",
            (Carrier::Str, _) => "declared_str",
            (Carrier::Obj, true) => "declared_clone",
            (Carrier::Obj, false) => "declared_obj",
        };
        format!("{CHECK}{path};{held}{named} rt::{fits}::<T>({:?}) }};\n", full.to_string())
    }
}

/// How a `Declared::check` starts.
pub(crate) const CHECK: &str = "const _: () = { type T = ";

impl<'p> Gen<'p> {
    /// Notes that the code names the foreign type of full name `full` by the Rust type `path`.
    pub(super) fn declared(&mut self, full: Full, path: &str) {
        if self.declared.iter().all(|d| d.full != full || d.path != path) {
            self.declared.push(Declared { full, path: path.to_string() });
        }
    }

    // Types.

    /// The value of type `t`, carried by `word`, of the Rust condition `b`: 1 or 0.
    pub(super) fn truth(&mut self, t: &Ty, b: &str) -> R<String> {
        Ok(match self.rty(t)?.as_str() {
            r @ ("i64" | "u64") => format!("({b} as {r})"),
            r => format!("<{r} as rt::Word>::from_word({b} as u64)"),
        })
    }

    /// The Rust type of `t`: a sum is the `enum` of its shape, the same for every way the type
    /// is written (a recursive sum unfolded or not).
    pub(super) fn rty(&mut self, t: &Ty) -> R<String> {
        if let Some(r) = self.rtys.get(t) {
            return Ok(r.clone());
        }
        let r = match self.types.node(t)? {
            Some(n) => self.node_text(n)?.0,
            None => {
                let s = self.types.shape(t)?;
                self.render(&s.0, s.1)?.0
            }
        };
        self.rtys.insert(t.clone(), r.clone());
        Ok(r)
    }

    /// The variant a value of the tag `k` of the sum `t` is held as.
    pub(super) fn variant(&mut self, t: &Ty, k: usize) -> R<String> {
        match sum_of(t).and_then(Sum::held_as) {
            Some(h) => Ok(h.tags[k].1.into()),
            None => Ok(format!("{}::V{k}", self.rty(t)?)),
        }
    }

    /// The value of the sum `t` of the tag `tag`, which carries the value of the Rust expression `v`.
    pub(super) fn tagged(&mut self, t: &Ty, tag: Sym, v: Option<String>) -> R<String> {
        let s = sum_of(t).ok_or("a tag of no sum")?;
        let k = s.tags.iter().position(|(n, _)| *n == tag).ok_or("a tag the sum lacks")?;
        let (held, variant) = (s.held_as(), self.variant(t, k)?);
        Ok(match (held.map(|h| h.rust), v) {
            (_, None) => variant,
            // The value tells nothing of the other type of a `Result`.
            (Some(RustSum::Result), Some(v)) => format!("<{}>::{variant}({v})", self.rty(t)?),
            (Some(RustSum::Option), Some(v)) => format!("{variant}({v})"),
            (None, Some(v)) => format!("{variant}(rt::Carried::new({v}))"),
        })
    }

    /// The `rt::Form` by which the conversions of values of `t` go `way`, where those of
    /// `tenon_lang::rt` are not implemented for it (`by_form`).
    pub(super) fn form(&mut self, t: &Ty, way: Way) -> R<Option<String>> {
        match by_form(t, way) {
            true => self.form_text(t, way).map(Some),
            false => Ok(None),
        }
    }

    pub(super) fn form_text(&mut self, t: &Ty, way: Way) -> R<String> {
        if !by_form(t, way) {
            return Ok(format!("rt::AsIs<{}>", self.rty(t)?));
        }
        if own_carrier(t) {
            return Ok(format!("rt::Carrying<{}>", self.rty(t)?));
        }
        if let Some((r, ts)) = t.rust_sum() {
            let parts = ts.iter().enumerate().map(|(k, t)| match shown(r, k, t, way) {
                true => Ok("rt::Shown".into()),
                false => self.form_text(t, way),
            });
            return Ok(format!("{}<{}>", r.name(), parts.collect::<R<Vec<_>>>()?.join(", ")));
        }
        let (Ty::Tuple(ts) | Ty::Foreign(_, ts)) = t else { unreachable!("a type that holds another") };
        let parts = ts.iter().map(|t| self.form_text(t, way)).collect::<R<Vec<_>>>()?;
        match t {
            Ty::Tuple(_) => Ok(tuple_ty(&parts)),
            _ => foreign_path(t, &parts).ok_or_else(|| format!("the foreign type {} without a Rust path", ty_text(t))),
        }
    }

    /// The `rt::Form` of a value of type `t` declared `p`, which holds a type variable, a sum or a
    /// function (`open`): each of those and each number as compiled code holds it, the rest as `form`
    /// converts it.
    pub(super) fn open_form(&mut self, p: &Ty, t: &Ty, way: Way) -> R<String> {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.open_form(p, t, way));
        }
        if matches!(t.carrier(), Some(Carrier::Word | Carrier::Float)) && !own_carrier(t) {
            return Ok(format!("rt::ByValue<{}>", self.rty(t)?));
        }
        if !open(p) {
            return self.form_text(t, way);
        }
        if let (Some((r, ps)), Some((_, ts))) = (p.rust_sum(), t.rust_sum()) {
            let parts = ps.iter().zip(ts).enumerate().map(|(k, (p, t))| match shown(r, k, t, way) && !matches!(p, Ty::Var(_)) {
                true => Ok("rt::Shown".into()),
                false => self.open_form(p, t, way),
            });
            return Ok(format!("{}<{}>", r.name(), parts.collect::<R<Vec<_>>>()?.join(", ")));
        }
        let coded = |t: &Ty| matches!(t, Ty::Foreign(e, _) if tenon_lang::installed().rust_type(*e).is_some());
        match (p, t) {
            (Ty::Tuple(ps), Ty::Tuple(ts)) => {
                let parts = ps.iter().zip(ts.iter()).map(|(p, t)| self.open_form(p, t, way)).collect::<R<Vec<_>>>()?;
                Ok(tuple_ty(&parts))
            }
            (Ty::Foreign(_, ps), Ty::Foreign(_, ts)) if coded(t) => {
                let parts = ps.iter().zip(ts.iter()).map(|(p, t)| self.open_form(p, t, way)).collect::<R<Vec<_>>>()?;
                foreign_path(t, &parts).ok_or_else(|| format!("the foreign type {} without a Rust path", ty_text(t)))
            }
            _ => Ok(format!("rt::ByValue<{}>", self.rty(t)?)),
        }
    }

    /// A text that names the type `t`, the same for every way it is written: types held as one
    /// Rust type have their own implementations, so dictionaries go by it.
    pub(super) fn type_key(&mut self, t: &Ty) -> R<String> {
        if let Some(n) = self.types.node(t)? {
            return Ok(format!("g{n}"));
        }
        let s = self.types.shape(t)?;
        Ok(s.0.key(s.1))
    }

    /// Whether a value of `t` can hold one that has no `Value`: a function value or a foreign
    /// value held in an `Rc`.
    pub(super) fn valueless(&mut self, t: &Ty) -> R<bool> {
        if let Some(n) = self.types.node(t)? {
            return Ok(self.types.valueless(n));
        }
        let s = self.types.shape(t)?;
        Ok(s.0.valueless_at(&mut self.types, s.1))
    }

    /// The parameter and result types of a function type: one parameter as it is, several as a tuple.
    pub(super) fn fn_parts(&mut self, t: &Ty) -> R<(String, String)> {
        if let Some(r) = self.fn_rtys.get(t) {
            return Ok(r.clone());
        }
        let r = match self.types.node(t)? {
            Some(n) => match self.types.nodes[n].clone() {
                Node::Fn(ps, r) => {
                    let mut args = Vec::new();
                    for p in &ps {
                        args.push(self.node_text(*p)?);
                    }
                    (params(args), self.node_text(r)?.0)
                }
                _ => return Err(format!("{} is no function type", ty_text(t))),
            },
            None => {
                let s = self.types.shape(t)?;
                let g = &s.0;
                match g.nodes[s.1].clone() {
                    Node::Fn(ps, r) => {
                        let mut args = Vec::new();
                        for p in &ps {
                            args.push(self.render(g, *p)?);
                        }
                        (params(args), self.render(g, r)?.0)
                    }
                    _ => return Err(format!("{} is no function type", ty_text(t))),
                }
            }
        };
        self.fn_rtys.insert(t.clone(), r.clone());
        Ok(r)
    }

    /// The Rust type of the node `n` of `types` and the depth of the type arguments it writes.
    fn node_text(&mut self, n: usize) -> R<Text> {
        if let Some(r) = &self.types.text[n] {
            return Ok(r.clone());
        }
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.node_text(n));
        }
        let mut kids = Vec::new();
        let node = self.types.nodes[n].clone();
        let r = match &node {
            Node::Sum(def, tags) if held_as(*def).is_none() => {
                let key = format!("g{n}");
                let valueless = self.types.valueless(n);
                self.sum_enum(key, *def, tags, valueless, &mut |g, c| g.node_text(c))?
            }
            _ => {
                for k in self.types.kids(n) {
                    let t = self.node_text(k)?;
                    kids.push(arg(self, t));
                }
                self.shaped(&node, kids)?
            }
        };
        self.types.text[n] = Some(r.clone());
        Ok(r)
    }

    /// The Rust type of node `n` of the graph `g` of a type holding a recursive sum.
    fn render(&mut self, g: &Shapes, n: usize) -> R<Text> {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.render(g, n));
        }
        match &g.nodes[n] {
            Node::Global(k) => {
                let t = self.node_text(*k)?;
                Ok(t)
            }
            Node::Sum(def, tags) if held_as(*def).is_none() => {
                let key = g.key(n);
                let valueless = g.valueless_at(&mut self.types, n);
                self.sum_enum(key, *def, tags, valueless, &mut |me, c| me.render(g, c))
            }
            node => {
                let mut kids = Vec::new();
                for k in g.kids(n) {
                    let t = self.render(g, k)?;
                    kids.push(arg(self, t));
                }
                self.shaped(node, kids)
            }
        }
    }

    /// The `enum` of a sum of the tags `tags` by the text `key` that names its shape.
    fn sum_enum(&mut self, key: String, full: Full, tags: &[(Sym, Option<usize>)], valueless: bool, text: &mut dyn FnMut(&mut Gen<'p>, usize) -> R<Text>) -> R<Text> {
        if let Some(i) = self.enum_keys.get(&key) {
            return Ok((format!("S{i}"), 0));
        }
        let (slot, i) = (self.enums.len(), self.enum_keys.len());
        let name = format!("S{i}");
        self.enums.push(String::new());
        self.sames.push(None);
        self.enum_keys.insert(key, i);
        let mut def = format!("#[derive(Clone)]\npub enum {name} {{\n");
        let mut same = String::new();
        for (k, (_, c)) in tags.iter().enumerate() {
            match c {
                None => {
                    writeln!(def, "    V{k},").unwrap();
                    writeln!(same, "            ({name}::V{k}, {name}::V{k}) => true,").unwrap();
                }
                Some(c) => {
                    let t = text(self, *c)?;
                    let ct = arg(self, t).0;
                    writeln!(def, "    V{k}(rt::Carried<{ct}>),").unwrap();
                    writeln!(same, "            ({name}::V{k}(a), {name}::V{k}(b)) => rt::Same::same(a, b),").unwrap();
                }
            }
        }
        def += "}\n\n";
        let at = def.len();
        let same = format!("impl rt::Same for {name} {{\n    fn same(&self, o: &{name}) -> bool {{\n        match (self, o) {{\n{same}            _ => false,\n        }}\n    }}\n}}\n\n");
        write!(
            def,
            "impl rt::Out<{name}> for {name} {{\n    fn out(a: {name}) -> {name} {{\n        a\n    }}\n}}\n\n\
             impl<'a> rt::Out<&'a {name}> for {name} {{\n    fn out(a: &'a {name}) -> {name} {{\n        a.clone()\n    }}\n}}\n\n\
             impl<'a> rt::Part<'a, {name}> for {name} {{\n    fn part(x: &'a {name}) -> {name} {{\n        x.clone()\n    }}\n}}\n\n\
             impl<'a> rt::Part<'a, {name}> for &'a {name} {{\n    fn part(x: &'a {name}) -> &'a {name} {{\n        x\n    }}\n}}\n\n"
        )
        .unwrap();
        if !valueless {
            let (mut value, mut of) = (String::new(), String::new());
            for (k, (_, c)) in tags.iter().enumerate() {
                match c {
                    None => {
                        writeln!(value, "            {name}::V{k} => rt::sum_value({name}_TAGS.get({k}), None, false),").unwrap();
                        writeln!(of, "            (Some({k}), None) => {name}::V{k},").unwrap();
                    }
                    Some(_) => {
                        let positions = self.types.positions.contains(&(full, tags[k].0));
                        writeln!(value, "            {name}::V{k}(x) => rt::sum_value({name}_TAGS.get({k}), Some(rt::Conv::value(x)), {positions}),").unwrap();
                        writeln!(of, "            (Some({k}), Some(x)) => {name}::V{k}(rt::Conv::of(&x)),").unwrap();
                    }
                }
            }
            let names: Vec<String> = tags.iter().map(|(t, _)| format!("{:?}", t.as_str())).collect();
            write!(
                def,
                "static {name}_TAGS: rt::Tags<{}> = rt::Tags::new([{}]);

    impl rt::Conv for {name} {{
        fn value(&self) -> tenon_lang::Value {{
        match self {{
    {value}        }}
        }}
        fn of(v: &tenon_lang::Value) -> {name} {{
        let (t, c) = rt::sum_parts(v);
        match ({name}_TAGS.at(t), c) {{
    {of}            _ => unreachable!(\"a value of the sum, which the check gives\"),
        }}
        }}
    }}

    ",
                tags.len(),
                names.join(", ")
            )
            .unwrap();
        }
        self.enums[slot] = def;
        self.sames[i] = Some((slot, at, same));
        Ok((name, 0))
    }

    /// The Rust type of a node other than an `enum`, its kids' types `kids`.
    fn shaped(&mut self, node: &Node, kids: Vec<Text>) -> R<Text> {
        let depth = deeper(&kids);
        Ok(match node {
            Node::Nothing => ("()".into(), 0),
            Node::Foreign(t, _) => {
                let depth = if kids.is_empty() { 0 } else { depth };
                let args: Vec<String> = kids.into_iter().map(|k| k.0).collect();
                let path = foreign_path(t, &args).ok_or_else(|| format!("the foreign type {} without a Rust path", ty_text(t)))?;
                if let Ty::Foreign(e, _) = t && tenon_lang::installed().rust_type(*e).is_none() {
                    self.declared(e.full(), &path);
                }
                match in_rc(t) {
                    true => (format!("Rc<{path}>"), depth),
                    false => (path, depth),
                }
            }
            Node::Tuple(_) => {
                let long = (kids.len() > FLAT) as u8;
                let kids: Vec<String> = kids.into_iter().map(|k| k.0).collect();
                (tuple_ty(&kids), depth + long)
            }
            Node::Fn(ps, _) => {
                let mut kids = kids;
                let r = kids.pop().expect("a result").0;
                debug_assert_eq!(kids.len(), ps.len());
                (format!("rt::FnVal<{}, {r}>", params(kids)), depth)
            }
            Node::Sum(def, _) => {
                let h = held_as(*def).expect("a sum held as an enum of its own is written by `sum_enum`");
                let mut kids: Vec<String> = kids.into_iter().map(|k| k.0).collect();
                if h.tags[0].1 == "Err" {
                    kids.reverse();
                }
                (format!("{}<{}>", h.rust.name(), kids.join(", ")), depth)
            }
            Node::Pending | Node::Global(_) => return Err("a type node without its shape".into()),
        })
    }
}

/// Several parameters as a tuple.
fn params(args: Vec<Text>) -> String {
    match args.len() {
        1 => args.into_iter().next().unwrap().0,
        _ => tuple_ty(&args.into_iter().map(|a| a.0).collect::<Vec<_>>()),
    }
}

/// Whether `t` names a type variable.
pub(super) fn has_vars(t: &Ty) -> bool {
    t.holds(false, &mut |t| matches!(t, Ty::Var(_)).then_some(true))
}

/// Whether a declared type is or holds a type variable, a sum or a function, whose Rust type a
/// library function can only have as a type parameter.
pub(super) fn open(p: &Ty) -> bool {
    match p {
        Ty::Var(_) | Ty::Fn(..) => true,
        Ty::Tuple(ts) | Ty::Foreign(_, ts) => ts.iter().any(open),
        Ty::Sum(_) | Ty::Rec(_) => p.rust_sum().is_none_or(|(_, ps)| ps.iter().any(open)),
        _ => false,
    }
}

/// Whether values of `t` are carried by `word`.
pub(super) fn word(t: &Ty) -> bool {
    t.carrier() == Some(Carrier::Word)
}

/// Whether `t` is carried by `word`, `float` or `str` and held as a Rust type of its library's own,
/// by the path its item declares: one `tenon_lang::rt` has no `Same` and no `Conv` for.
pub(super) fn own_carrier(t: &Ty) -> bool {
    if !t.carrier().is_some_and(|c| c != Carrier::Obj) {
        return false;
    }
    let path = foreign_path(t, &[]).unwrap_or_default();
    let number = path.strip_prefix("std::primitive::").or(path.strip_prefix("core::primitive::")).unwrap_or(&path);
    !matches!(number, "u8" | "u16" | "u32" | "u64" | "i8" | "i16" | "i32" | "i64" | "f32" | "f64") && !matches!(path.as_str(), "std::sync::Arc<str>" | "alloc::sync::Arc<str>")
}

/// Which way a value goes: to a Rust library function, or from it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Way {
    To,
    From,
}

/// Whether `t` holds a value that the conversions of `tenon_lang::rt` reach and need a form for (`rt::Form`): one
/// of an `own_carrier`, or the error of a result declared a text (`shown`); itself, or in
/// options, results, tuples and the types with parameters of libraries with code (std's lists and maps); a library's
/// own type with parameters is converted as a whole.
fn by_form(t: &Ty, way: Way) -> bool {
    match t {
        Ty::Tuple(ts) => ts.iter().any(|t| by_form(t, way)),
        Ty::Foreign(e, ts) if !ts.is_empty() => tenon_lang::installed().rust_type(*e).is_some() && ts.iter().any(|t| by_form(t, way)),
        _ => own_carrier(t) || t.rust_sum().is_some_and(|(r, ts)| ts.iter().enumerate().any(|(k, t)| shown(r, k, t, way) || by_form(t, way))),
    }
}

/// Whether the type `t` of the parameter `k` of the sum held as `r` is the text that a library function's error is
/// made (`rt::Shown`).
fn shown(r: RustSum, k: usize, t: &Ty, way: Way) -> bool {
    way == Way::From && r == RustSum::Result && k == 1 && is_text(t)
}

/// Whether compiled code holds values of `t` as `Arc<str>`.
pub(super) fn is_text(t: &Ty) -> bool {
    t.carrier() == Some(Carrier::Str) && !own_carrier(t)
}

/// Whether the Rust type of `t` is `Copy`, so a `Cell` holds it.
pub(super) fn copy(t: &Ty) -> bool {
    match t {
        Ty::Nothing => true,
        Ty::Tuple(ts) => ts.iter().all(copy),
        _ if t.carrier().is_some_and(|c| matches!(c, Carrier::Word | Carrier::Float)) => true,
        _ => t.rust_sum().is_some_and(|(_, ts)| ts.iter().all(copy)),
    }
}

pub(super) fn sum_of(t: &Ty) -> Option<&Sum> {
    match t {
        Ty::Sum(s) | Ty::Rec(s) => Some(s),
        _ => None,
    }
}

/// The type a tag of `whole` carries, `whole` put for its references to itself.
pub(super) fn unfold(c: &Ty, whole: &Ty) -> Ty {
    match whole {
        Ty::Rec(_) => c.unrolled(whole),
        _ => c.clone(),
    }
}

/// The shapes of types as a graph, a recursive sum a cycle: each type, however written, is
/// one node once `minimize` has merged the nodes no unfolding tells apart.
#[derive(Default)]
pub(super) struct Shapes {
    nodes: Vec<Node>,
    class: Vec<usize>,
}

#[derive(Clone, PartialEq)]
enum Node {
    Nothing,
    /// A node of `Types`, in the graph of a type holding a recursive sum.
    Global(usize),
    /// A foreign type and the nodes of its arguments.
    Foreign(Ty, Vec<usize>),
    Tuple(Vec<usize>),
    Fn(Vec<usize>, usize),
    Sum(Full, Vec<(Sym, Option<usize>)>),
    Pending,
}

impl Shapes {
    fn add(&mut self, n: Node) -> usize {
        self.nodes.push(n);
        self.nodes.len() - 1
    }

    /// The node of `t` in the sums `recs`, the innermost last; `done`, those of the large types read that refer
    /// to none of these.
    fn build(&mut self, types: &mut Types, t: &Ty, recs: &mut Vec<usize>, done: &mut FxHashMap<tenon_lang::ir::KeptAt, usize>) -> R<usize> {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.build(types, t, recs, done));
        }
        if let Some(k) = types.node(t)? {
            return Ok(self.add(Node::Global(k)));
        }
        let at = t.closed_at();
        if let Some(n) = at.and_then(|at| done.get(&at)) {
            return Ok(*n);
        }
        let n = match t {
            Ty::Nothing => self.add(Node::Nothing),
            Ty::Foreign(_, args) => {
                let mut ks = Vec::new();
                for x in args.iter() {
                    ks.push(self.build(types, x, recs, done)?);
                }
                self.add(Node::Foreign(t.clone(), ks))
            }
            Ty::Tuple(ts) => {
                let mut ks = Vec::new();
                for x in ts.iter() {
                    ks.push(self.build(types, x, recs, done)?);
                }
                self.add(Node::Tuple(ks))
            }
            Ty::Fn(..) => {
                let (ps, r) = t.params_of();
                let mut ks = Vec::new();
                for x in ps {
                    ks.push(self.build(types, x, recs, done)?);
                }
                let r = self.build(types, r, recs, done)?;
                self.add(Node::Fn(ks, r))
            }
            Ty::Sum(s) => {
                types.positions.extend(s.tags.iter().filter(|(n, _)| s.positions(*n)).map(|(n, _)| (s.def, *n)));
                let mut tags = Vec::new();
                for (n, c) in s.tags.iter() {
                    tags.push((*n, match c {
                        Some(c) => Some(self.build(types, c, recs, done)?),
                        None => None,
                    }));
                }
                self.add(Node::Sum(s.def, tags))
            }
            Ty::Rec(s) => {
                types.positions.extend(s.tags.iter().filter(|(n, _)| s.positions(*n)).map(|(n, _)| (s.def, *n)));
                let me = self.add(Node::Pending);
                recs.push(me);
                let mut tags = Vec::new();
                for (n, c) in s.tags.iter() {
                    let c = match c {
                        Some(c) => Some(self.build(types, c, recs, done)?),
                        None => None,
                    };
                    tags.push((*n, c));
                }
                recs.pop();
                self.nodes[me] = Node::Sum(s.def, tags);
                me
            }
            Ty::RecVar(k) => *recs.iter().rev().nth(*k as usize).ok_or("a recursive reference outside its sum")?,
            Ty::Var(_) => return Err("a type variable after mono".into()),
        };
        at.map(|at| done.insert(at, n));
        Ok(n)
    }

    fn label(&self, n: usize) -> String {
        match &self.nodes[n] {
            Node::Nothing => "nothing".into(),
            Node::Global(k) => format!("g{k}"),
            Node::Foreign(t, _) => format!("foreign {}", t.foreign_name().map(|f| f.to_string()).unwrap_or_default()),
            Node::Tuple(ts) => format!("tuple{}", ts.len()),
            Node::Fn(ps, _) => format!("fn{}", ps.len()),
            Node::Sum(def, tags) => format!("sum {def}<{}>", tags.iter().map(|(n, c)| format!("{n}{}", if c.is_some() { ":" } else { "" })).collect::<Vec<_>>().join("|")),
            Node::Pending => "pending".into(),
        }
    }

    /// Whether a value of node `n` can hold one that has no `Value` (`rt::Conv`): a function
    /// value, a foreign value held in an `Rc` or one of an `own_carrier`.
    fn valueless_at(&self, types: &mut Types, n: usize) -> bool {
        let mut seen = vec![false; self.nodes.len()];
        let mut todo = vec![n];
        while let Some(n) = todo.pop() {
            if std::mem::replace(&mut seen[n], true) {
                continue;
            }
            match self.nodes[n] {
                Node::Fn(..) => return true,
                Node::Foreign(ref t, _) if in_rc(t) || own_carrier(t) => return true,
                Node::Global(k) if types.valueless(k) => return true,
                _ => todo.extend(self.kids(n)),
            }
        }
        false
    }

    fn kids(&self, n: usize) -> Vec<usize> {
        match &self.nodes[n] {
            Node::Foreign(_, ks) => ks.clone(),
            Node::Tuple(ts) => ts.clone(),
            Node::Fn(ps, r) => ps.iter().copied().chain([*r]).collect(),
            Node::Sum(_, tags) => tags.iter().filter_map(|(_, c)| *c).collect(),
            _ => Vec::new(),
        }
    }

    /// Merges the nodes that no unfolding tells apart: without a cycle, those of the same label
    /// and kids, found after their kids.
    fn minimize(&mut self) {
        if let Some(order) = self.after_kids() {
            let mut ids: FxHashMap<(String, Vec<usize>), usize> = FxHashMap::default();
            let mut class = vec![0; self.nodes.len()];
            for n in order {
                let sig = (self.label(n), self.kids(n).iter().map(|k| class[*k]).collect());
                let k = ids.len();
                class[n] = *ids.entry(sig).or_insert(k);
            }
            self.class = class;
            return;
        }
        let mut ids: FxHashMap<String, usize> = FxHashMap::default();
        self.class = (0..self.nodes.len()).map(|n| {
            let l = self.label(n);
            let k = ids.len();
            *ids.entry(l).or_insert(k)
        }).collect();
        loop {
            let mut ids: FxHashMap<(usize, Vec<usize>), usize> = FxHashMap::default();
            let next: Vec<usize> = (0..self.nodes.len()).map(|n| {
                let sig = (self.class[n], self.kids(n).iter().map(|k| self.class[*k]).collect());
                let k = ids.len();
                *ids.entry(sig).or_insert(k)
            }).collect();
            let done = ids.len() == self.class.iter().collect::<FxHashSet<_>>().len();
            self.class = next;
            if done {
                return;
            }
        }
    }

    /// The nodes, each after its kids; `None` where a node is a kid of itself through others.
    fn after_kids(&self) -> Option<Vec<usize>> {
        let mut state = vec![0u8; self.nodes.len()];
        let mut out = Vec::with_capacity(self.nodes.len());
        for root in 0..self.nodes.len() {
            if state[root] != 0 {
                continue;
            }
            let mut stack = vec![(root, 0usize)];
            state[root] = 1;
            while let Some((n, i)) = stack.pop() {
                let kids = self.kids(n);
                match kids.get(i) {
                    Some(&k) => {
                        stack.push((n, i + 1));
                        match state[k] {
                            0 => {
                                state[k] = 1;
                                stack.push((k, 0));
                            }
                            1 => return None,
                            _ => {}
                        }
                    }
                    None => {
                        state[n] = 2;
                        out.push(n);
                    }
                }
            }
        }
        Some(out)
    }

    /// A text that names the type of node `n`: the same for nodes of the same type.
    fn key(&self, n: usize) -> String {
        let mut seen: FxHashMap<usize, usize> = FxHashMap::default();
        let mut out = String::new();
        self.key_into(n, &mut seen, &mut out);
        out
    }

    fn key_into(&self, n: usize, seen: &mut FxHashMap<usize, usize>, out: &mut String) {
        if tenon_lang::rt::stack_low() {
            return tenon_lang::rt::on_new_stack(|| self.key_into(n, seen, out));
        }
        let c = self.class[n];
        if let Some(k) = seen.get(&c) {
            write!(out, "@{k}").unwrap();
            return;
        }
        let k = seen.len();
        seen.insert(c, k);
        write!(out, "#{k}{}(", self.label(n)).unwrap();
        for x in self.kids(n) {
            self.key_into(x, seen, out);
            out.push(',');
        }
        out.push(')');
    }
}

/// Whether the head of an implementation, in its letters, matches `t`.
pub(super) fn head_matches(head: &Ty, t: &Ty) -> bool {
    let mut vars: FxHashMap<u32, Ty> = FxHashMap::default();
    matches_ty(head, t, &mut vars)
}

pub(super) fn matches_ty(p: &Ty, t: &Ty, vars: &mut FxHashMap<u32, Ty>) -> bool {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| matches_ty(p, t, vars));
    }
    match (p, t) {
        (Ty::Var(k), _) => match vars.get(k) {
            Some(x) => x == t,
            None => {
                vars.insert(*k, t.clone());
                true
            }
        },
        (Ty::Foreign(e, ps), Ty::Foreign(f, ts)) => e == f && ps.len() == ts.len() && ps.iter().zip(ts.iter()).all(|(p, t)| matches_ty(p, t, vars)),
        (Ty::Tuple(ps), Ty::Tuple(ts)) => ps.len() == ts.len() && ps.iter().zip(ts.iter()).all(|(p, t)| matches_ty(p, t, vars)),
        (Ty::Sum(a) | Ty::Rec(a), Ty::Sum(b) | Ty::Rec(b)) => {
            a.def == b.def
                && a.tags.len() == b.tags.len()
                && a.tags.iter().zip(b.tags.iter()).all(|((n, x), (m, y))| {
                    n == m
                        && match (x, y) {
                            (Some(x), Some(y)) => matches!(x, Ty::RecVar(_)) || matches!(y, Ty::RecVar(_)) || matches_ty(x, y, vars),
                            (None, None) => true,
                            _ => false,
                        }
                })
        }
        (Ty::Fn(ps, r), Ty::Fn(qs, s)) => ps.len() == qs.len() && ps.iter().zip(qs.iter()).all(|(p, q)| matches_ty(p, q, vars)) && matches_ty(r, s, vars),
        (a, b) => a == b,
    }
}
