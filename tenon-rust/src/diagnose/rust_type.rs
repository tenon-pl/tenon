//! Rust types as the messages of rustc write them, beside the types of a declaration.

use tenon_lang::ir::{Ty, declared_type};
use tenon_lang::Carrier;

/// A Rust type of a message: its text without lifetimes, its head (`&`, `&mut`, `()`, `[]`, `{}`, `dyn`, `fn`, or the last name of
/// its path) and its arguments; `_` is a part rustc does not know or leaves out.
#[derive(Clone, Debug, PartialEq)]
pub struct RustType {
    pub text: String,
    pub head: String,
    pub args: Vec<RustType>,
}

impl RustType {
    pub fn parse(text: &str) -> Option<RustType> {
        let mut r = Reader { text, at: 0 };
        let t = r.ty()?;
        r.space();
        (r.at == text.len()).then_some(t)
    }

    /// The type `text` starts with.
    pub fn start(text: &str) -> Option<RustType> {
        Reader { text, at: 0 }.ty()
    }

    /// It with the type `named` says each name written without a path stands for, as a `type` item of the generated
    /// code gives it; the text is as before.
    pub fn unnamed(self, named: &dyn Fn(&str) -> Option<RustType>) -> RustType {
        match named(&self.head).filter(|_| self.text == self.head) {
            Some(t) => t.unnamed(named),
            None => RustType { args: self.args.into_iter().map(|t| t.unnamed(named)).collect(), ..self },
        }
    }

    /// Its text with the last name of each path, `_` for what `own` says is a name of the generated code's own.
    pub fn short(&self, own: &dyn Fn(&str) -> bool) -> String {
        let args: Vec<String> = self.args.iter().map(|t| t.short(own)).collect();
        match (&*self.head, &args[..]) {
            ("&", [t]) => format!("&{t}"),
            ("&mut", [t]) => format!("&mut {t}"),
            ("()", [t]) => format!("({t},)"),
            ("()", ts) => format!("({})", ts.join(", ")),
            ("[]" | "{}" | "dyn" | "fn", _) => self.text.clone(),
            (h, []) if self.text == h && own(h) => "_".into(),
            (h, []) => h.into(),
            (h, ts) => format!("{h}<{}>", ts.join(", ")),
        }
    }

    /// The parameters of the function type `text` starts with, up to its `)`.
    pub fn params(text: &str) -> Option<Vec<RustType>> {
        let mut r = Reader { text, at: text.find("fn(")? + "fn(".len() };
        r.list(b')')
    }

    /// Whether a part of it is `_`.
    pub fn open(&self) -> bool {
        self.head == "_" || self.args.iter().any(RustType::open)
    }

    /// Whether it may be the type `o`, each `_` any type.
    pub fn may_be(&self, o: &RustType) -> bool {
        let any = |t: &RustType| matches!(&*t.head, "_" | "dyn" | "fn");
        any(self) || any(o) || self.head == o.head && self.args.len() == o.args.len() && self.args.iter().zip(&o.args).all(|(a, b)| a.may_be(b))
    }

    fn unborrowed(&self) -> &RustType {
        match (&*self.head, &self.args[..]) {
            ("&" | "&mut", [t]) => t.unborrowed(),
            _ => self,
        }
    }

    /// Whether the parts of it that the declared type `ty` writes without a type variable are of
    /// the kinds `ty` has there; the part each type variable stands for is added to `vars`.
    pub fn fits<'a>(&'a self, ty: &Ty, vars: &mut Vec<(u32, &'a RustType)>) -> bool {
        if let Ty::Var(k) = ty {
            vars.push((*k, self));
            return true;
        }
        let r = self.unborrowed();
        let mut each = |ts: &[Ty]| ts.len() == r.args.len() && ts.iter().zip(&r.args).all(|(t, a)| a.fits(t, vars));
        if let Some(x) = ty.opt_of() {
            return r.head == "Option" && each(std::slice::from_ref(x));
        }
        match ty {
            Ty::Tuple(ts) => r.head == "()" && each(ts),
            Ty::Foreign(_, ts) if !ts.is_empty() => each(ts),
            Ty::Foreign(e, _) => declared_type(e.full()).is_none_or(|t| {
                let text = t.carrier == Carrier::Str && matches!(&*r.head, "str" | "String" | "Path" | "PathBuf" | "[]" | "Vec" | "Cow" | "Arc" | "Box");
                text || t.path.and_then(RustType::parse).is_none_or(|p| p.may_be(r) || r.head == "Rc" && r.args.iter().any(|r| p.may_be(r)))
            }),
            _ => false,
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while self.peek() == Some(b' ') {
            self.at += 1;
        }
    }

    fn eat(&mut self, s: &str) -> bool {
        let found = self.text[self.at..].starts_with(s);
        self.at += if found { s.len() } else { 0 };
        found
    }

    fn word(&mut self) -> &'a str {
        let from = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'\'') || c >= 0x80) {
            self.at += 1;
        }
        &self.text[from..self.at]
    }

    /// The types up to `end`, which it reads, without the lifetimes.
    fn list(&mut self, end: u8) -> Option<Vec<RustType>> {
        let mut out = Vec::new();
        loop {
            self.space();
            match self.peek()? {
                c if c == end => {
                    self.at += 1;
                    return Some(out);
                }
                b',' => self.at += 1,
                b'\'' => {
                    self.word();
                }
                _ => out.push(self.ty()?),
            }
        }
    }

    /// The text up to what closes or separates the type being read.
    fn raw(&mut self) {
        let (b, mut depth) = (self.text.as_bytes(), 0);
        while let Some(c) = self.peek() {
            match c {
                b'(' | b'[' | b'{' | b'<' => depth += 1,
                b'>' if b[self.at - 1] == b'-' => {}
                b')' | b']' | b'}' | b'>' if depth == 0 => return,
                b')' | b']' | b'}' | b'>' => depth -= 1,
                b',' if depth == 0 => return,
                _ => {}
            }
            self.at += 1;
        }
    }

    fn ty(&mut self) -> Option<RustType> {
        self.space();
        let from = self.at;
        let raw = |s: &str| ["dyn ", "impl "].iter().any(|k| s.starts_with(k));
        let function = |s: &str| ["fn(", "for<", "unsafe ", "extern "].iter().any(|k| s.starts_with(k));
        let texts = |ts: &[RustType]| ts.iter().map(|t| &*t.text).collect::<Vec<_>>().join(", ");
        let (text, head, args) = match self.peek()? {
            b'&' => {
                self.at += 1;
                if self.peek() == Some(b'\'') {
                    self.word();
                    self.space();
                }
                let mutable = self.eat("mut ");
                let t = self.ty()?;
                let (sign, head) = if mutable { ("&mut ", "&mut") } else { ("&", "&") };
                (format!("{sign}{}", t.text), head, vec![t])
            }
            b'(' => {
                self.at += 1;
                let mut ts = self.list(b')')?;
                let one = ts.len() == 1;
                if one && !self.text[..self.at].ends_with(",)") {
                    return ts.pop();
                }
                (format!("({}{})", texts(&ts), if one { "," } else { "" }), "()", ts)
            }
            b'[' => {
                self.at += 1;
                let t = self.ty()?;
                let size = self.at;
                self.raw();
                let size = &self.text[size..self.at];
                self.eat("]").then_some(())?;
                (format!("[{}{size}]", t.text), "[]", vec![t])
            }
            b'{' => {
                self.at += 1;
                self.raw();
                self.eat("}").then_some(())?;
                (self.text[from..self.at].to_string(), "{}", Vec::new())
            }
            _ if raw(&self.text[from..]) => {
                self.raw();
                let text = &self.text[from..self.at];
                (text.rsplit_once(" + '").map_or(text, |(t, _)| t).to_string(), "dyn", Vec::new())
            }
            _ if function(&self.text[from..]) => {
                self.raw();
                (self.text[from..self.at].to_string(), "fn", Vec::new())
            }
            _ => {
                let path = self.word();
                (!path.is_empty()).then_some(())?;
                let args = if self.eat("<") { self.list(b'>')? } else { Vec::new() };
                let args_text = if args.is_empty() { String::new() } else { format!("<{}>", texts(&args)) };
                (format!("{path}{args_text}"), path.rsplit("::").next().unwrap_or_default(), args)
            }
        };
        Some(RustType { text, head: head.to_string(), args })
    }
}

#[cfg(test)]
mod tests {
    use super::RustType;

    #[test]
    fn a_rust_type_of_a_message_is_taken_apart() {
        let shown = |t: &RustType| {
            fn go(t: &RustType) -> String {
                format!("{}{}", t.head, if t.args.is_empty() { String::new() } else { format!("<{}>", t.args.iter().map(go).collect::<Vec<_>>().join(" ")) })
            }
            go(t)
        };
        for (text, parts) in [
            ("&'a mut Vec<&str>", "&mut<Vec<&<str>>>"),
            ("(i64, &Tally)", "()<i64 &<Tally>>"),
            ("(_,)", "()<_>"),
            ("()", "()"),
            ("&[std::sync::Arc<str>]", "&<[]<Arc<str>>>"),
            ("[i64; 2]", "[]<i64>"),
            ("Cow<'_, str>", "Cow<str>"),
            ("tenon_lang::Cx<'b>", "Cx"),
            ("&StepFn<{closure@src\\main.rs:1:2: 3:4}, _>", "&<StepFn<{} _>>"),
            ("&[&dyn Step<i64, (i64, i64)>]", "&<[]<&<dyn>>>"),
            ("Box<dyn Fn(i64, i64) -> i64>", "Box<dyn>"),
        ] {
            assert_eq!(RustType::parse(text).map(|t| shown(&t)).as_deref(), Some(parts), "{text}");
        }
        assert_eq!(RustType::parse("Vec<"), None);
        let params = RustType::params("for<'a, 'b> fn(&'a Cx<'b>, &'c _, TailParam<i64>) -> Result<i64, Error> {path::<_>}").unwrap();
        assert_eq!(params.iter().map(shown).collect::<Vec<_>>(), ["&<Cx>", "&<_>", "TailParam<i64>"]);
        let text = |t: &str| RustType::parse(t).unwrap().text;
        assert_eq!(text("&'a [&'static str]"), "&[&str]");
        assert_eq!(text("(&'d (dyn Debug + 'd), [i64; 2], a::Cow<'_, str>)"), "(&dyn Debug, [i64; 2], a::Cow<str>)");
        let short = |t: &str| RustType::start(t).unwrap().short(&|n| n == "S0");
        assert_eq!(short("Result<(std::sync::Arc<str>, S0), tenon_lang::Error> { f(x) }"), "Result<(Arc<str>, _), Error>");
        assert_eq!(short("Rc<plain_lib::S0>"), "Rc<S0>");
        let named = |n: &str| (n == "T0").then(|| RustType::parse("Vec<a::B>").unwrap());
        assert_eq!(RustType::parse("(T0, c::T0)").unwrap().unnamed(&named).short(&|_| false), "(Vec<B>, T0)");
        let may = |a: &str, b: &str| RustType::parse(a).unwrap().may_be(&RustType::parse(b).unwrap());
        assert!(may("&_", "&Tally") && may("(i64, _)", "(_, plain_lib::Tally)") && may("Tally", "plain_lib::Tally"));
        assert!(!may("&Tally", "Rc<Tally>") && !may("&_", "Tally") && !may("(_,)", "(_, _)"));
    }
}
