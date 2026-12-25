//! The tokens of Tenon and the helpers that read source text by them: string
//! literals, comments and parentheses.

use crate::error::CheckError;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tok<'s> {
    Open,
    Close,
    /// `[` or `{`, and `]` or `}`: delimiters, which mean something only in a type's notation.
    OpenDelim(u8),
    CloseDelim(u8),
    /// `|>`, which separates the steps of a pipeline.
    Pipe,
    Num(Number<'s>),
    Name(&'s str),
    /// A name right after a `.`, a field, without the `.`.
    Field(&'s str),
    /// `'` and a name, a Rust lifetime, which only a Rust path in a registered source writes.
    Lifetime(&'s str),
    /// Names joined by `::`, a Rust path, which only a registered source writes.
    Path(&'s str),
    /// A string literal as written, its quotes included (`string_text` gives its text).
    Str(&'s str),
    /// A run of symbol characters that is none of the reserved ones: an operator's name, with
    /// its module where written `M.SYM`.
    Sym(&'s str, Spacing),
    Assign,
    At,
    Colon,
    Arrow,
    Comma,
    Dot,
    /// `...` after the type of a parameter written one or more times.
    Ellipsis,
}

/// A number as written: decimal digits, or hex ones after `0x`, an integer, or decimal digits,
/// `.`, decimal digits and maybe an exponent `e`/`E`, a sign and decimal digits, a float; then
/// maybe a suffix, a name that `_` may set apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Number<'s> {
    pub(crate) written: &'s str,
}

/// Whether a number is written as an integer or as a float.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NumForm {
    Integer,
    Float,
}

impl NumForm {
    /// The word a `(literal ...)` item writes for it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            NumForm::Integer => "integer",
            NumForm::Float => "float",
        }
    }
}

impl<'s> Number<'s> {
    /// The digits, `0x` included, as the function that converts a literal with a suffix reads them.
    pub(crate) fn digits(&self) -> &'s str {
        &self.written[..digits_len(self.written)]
    }

    /// The suffix, without the `_` that may set it apart.
    pub(crate) fn suffix(&self) -> Option<&'s str> {
        let rest = &self.written[digits_len(self.written)..];
        (!rest.is_empty()).then(|| rest.strip_prefix('_').unwrap_or(rest))
    }

    pub(crate) fn form(&self) -> NumForm {
        digits_form(self.written).1
    }

    /// Whether it is the number 0: every digit before the exponent is 0.
    pub(crate) fn is_zero(&self) -> bool {
        let digits = self.digits();
        let digits = digits.strip_prefix("0x").unwrap_or_else(|| digits.split(['e', 'E']).next().unwrap_or(digits));
        digits.bytes().all(|c| matches!(c, b'0' | b'.'))
    }

    /// The value of an integer without a suffix; `None` past the largest `u64`.
    pub(crate) fn value(&self) -> Option<u64> {
        match (self.form(), self.suffix()) {
            (NumForm::Integer, None) => match self.written.strip_prefix("0x") {
                Some(h) => u64::from_str_radix(h, 16).ok(),
                None => self.written.parse().ok(),
            },
            _ => None,
        }
    }

    /// The value of a float without a suffix, Rust's correctly rounded reading of its digits.
    pub(crate) fn float(&self) -> Option<f64> {
        match (self.form(), self.suffix()) {
            (NumForm::Float, None) => self.written.parse().ok(),
            _ => None,
        }
    }
}

/// The length of the digits `s` starts with, `0x` included, and whether they are a float's.
fn digits_form(s: &str) -> (usize, NumForm) {
    if let Some(h) = s.strip_prefix("0x") {
        return (2 + h.bytes().take_while(u8::is_ascii_hexdigit).count(), NumForm::Integer);
    }
    let cs = s.as_bytes();
    let run = |at: usize| cs[at..].iter().take_while(|c| c.is_ascii_digit()).count();
    let int = run(0);
    if cs.get(int) != Some(&b'.') || !cs.get(int + 1).is_some_and(u8::is_ascii_digit) {
        return (int, NumForm::Integer);
    }
    let point = int + 1 + run(int + 1);
    let sign = usize::from(matches!(cs.get(point + 1), Some(b'+' | b'-')));
    match matches!(cs.get(point), Some(b'e' | b'E')) && cs.get(point + 1 + sign).is_some_and(u8::is_ascii_digit) {
        true => (point + 1 + sign + run(point + 1 + sign), NumForm::Float),
        false => (point, NumForm::Float),
    }
}

/// The length of the digits `s` starts with, `0x` included.
fn digits_len(s: &str) -> usize {
    digits_form(s).0
}

/// The number at the start of `s` and the bytes it takes.
fn number_at(s: &str) -> Result<(Number<'_>, usize), String> {
    let (digits, form) = digits_form(s);
    let len = digits + s[digits..].bytes().take_while(|c| name_char(*c as char)).count();
    let n = Number { written: &s[..len] };
    let written = n.written;
    if digits == 2 && s.starts_with("0x") {
        return Err(format!("{written}: 0x is followed by hex digits"));
    }
    let rest = &s[digits..len];
    if rest.is_empty() && form == NumForm::Float {
        return match n.float().is_some_and(f64::is_finite) {
            true => Ok((n, len)),
            false => Err(format!("number too large: {written}; a float without a suffix is at most 1.7976931348623157e308")),
        };
    }
    if rest.is_empty() {
        return Ok((n, len));
    }
    let suffix = rest.strip_prefix('_').unwrap_or(rest);
    if !rest.starts_with('_') && rest.starts_with(|c: char| c.is_ascii_hexdigit()) {
        return Err(format!("write {}_{rest}: a suffix that starts with a-f is separated by _", &s[..digits]));
    }
    if !super::names::is_part(suffix) {
        return Err(format!("{written}: a suffix is a name after the digits, and _ does not group digits"));
    }
    Ok((n, len))
}

/// Whether white space (or the start or end of the text) stands right before and right after a
/// symbol run, which decides whether it is written infix or prefix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spacing {
    pub(crate) before: bool,
    pub(crate) after: bool,
}

const NAME: u8 = 1;
const NAME_START: u8 = 2;
const SYMBOL: u8 = 4;

/// The classes of the ASCII characters by byte: a lookup is a few instructions, where the
/// comparisons of `char::is_ascii_alphanumeric` are a dozen per character of a name.
static CLASS: [u8; 128] = {
    let mut t = [0u8; 128];
    let mut c = 0;
    while c < 128 {
        let b = c as u8;
        if b.is_ascii_alphanumeric() || b == b'_' {
            t[c] |= NAME;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            t[c] |= NAME_START;
        }
        if matches!(b, b'!' | b'$' | b'%' | b'&' | b'*' | b'+' | b',' | b'-' | b'.' | b'/' | b':' | b'<' | b'=' | b'>' | b'?' | b'@' | b'^' | b'|' | b'~') {
            t[c] |= SYMBOL;
        }
        c += 1;
    }
    t
};

#[inline]
fn class(c: char) -> u8 {
    CLASS.get(c as usize).copied().unwrap_or(0)
}

/// The characters a symbol run is made of.
#[inline]
pub(crate) fn symbol_char(c: char) -> bool {
    class(c) & SYMBOL != 0
}

/// The closing delimiter of the opening one `open`.
pub(crate) fn closing(open: u8) -> u8 {
    if open == b'[' { b']' } else { b'}' }
}

/// The opening delimiter of the closing one `close`.
pub(crate) fn opening(close: u8) -> u8 {
    if close == b']' { b'[' } else { b'{' }
}

/// The token of the symbol run `s`: a reserved one, else an operator's name.
pub(crate) fn sym_tok(s: &str, spacing: Spacing) -> Tok<'_> {
    match s {
        "|>" => Tok::Pipe,
        "=" => Tok::Assign,
        ":" => Tok::Colon,
        "," => Tok::Comma,
        "." => Tok::Dot,
        "@" => Tok::At,
        "->" => Tok::Arrow,
        "..." => Tok::Ellipsis,
        _ => Tok::Sym(s, spacing),
    }
}

/// The words a Rust path marks `$NAME`, the parameters of a foreign type it stands for.
pub(crate) fn marked(path: &str) -> impl Iterator<Item = &str> {
    path.split('$').skip(1).map(|r| &r[..r.find(|c: char| !name_char(c)).unwrap_or(r.len())])
}

/// What a prefix operator's function is keyed by beside the infix one of the same symbol.
pub(crate) const PREFIX_MARK: char = '\'';

/// The name of the function the symbol `s` (`M.SYM` too) names written before its operand,
/// interned.
pub(crate) fn prefix_sym(s: crate::sym::Sym) -> crate::sym::Sym {
    thread_local! {
        static KEYS: std::cell::RefCell<crate::hash::FastMap<crate::sym::Sym, crate::sym::Sym>> = Default::default();
    }
    if let Some(k) = KEYS.with_borrow(|t| t.get(&s).copied()) {
        return k;
    }
    let k = crate::sym::Sym::of_fmt(format_args!("{s}{PREFIX_MARK}"));
    KEYS.with_borrow_mut(|t| t.insert(s, k));
    k
}

/// Whether `name` is an operator's name: a run of symbol characters, or the key of a prefix
/// one; `M.SYM` too.
pub(crate) fn is_operator_name(name: &str) -> bool {
    let n = super::names::split(name).1;
    n.starts_with(|c: char| symbol_char(c))
}

/// Whether `name` is of a function that reads a field (`.TYPE.FIELD`).
pub(crate) fn is_field(name: &str) -> bool {
    name.strip_prefix('.').is_some_and(|n| n.starts_with(name_start))
}

/// Whether `name` is the key of a function written before its operand (`prefix_sym`).
pub(crate) fn is_prefix(name: &str) -> bool {
    name.ends_with(PREFIX_MARK)
}

/// The name as written: a prefix operator's symbol without its key's mark.
pub(crate) fn written_name(name: &str) -> &str {
    name.strip_suffix(PREFIX_MARK).unwrap_or(name)
}

/// The attribute that marks an operator written before its operand, as messages write it.
pub(crate) const PREFIX: &str = "@prefix ";

/// The name `f` as messages and hosts write it, which `Sym` and `Full` print: `@prefix SYM` or
/// `@prefix M.SYM` for a prefix operator's key.
pub(crate) fn shown_name(f: &str) -> std::borrow::Cow<'_, str> {
    match is_prefix(f) {
        true => format!("{PREFIX}{}", written_name(f)).into(),
        false => f.into(),
    }
}

/// The name `shown_name` writes as `s`.
pub(crate) fn name_of_shown(s: &str) -> crate::sym::Sym {
    let name = crate::sym::Sym::of(s.strip_prefix(PREFIX).unwrap_or(s));
    if s.starts_with(PREFIX) { prefix_sym(name) } else { name }
}

/// The head of a definition of the name `f` with the parameters `params` as messages write it:
/// `(f a b)`, or `@prefix (SYM a)` for a prefix operator's key; of more than `HEAD_WHOLE`
/// parameters the first `HEAD_FIRST` and how many there are.
pub(crate) fn shown_head(f: &str, params: impl IntoIterator<Item = impl AsRef<str>, IntoIter: Clone>) -> String {
    const HEAD_WHOLE: usize = 12;
    const HEAD_FIRST: usize = 4;
    let params = params.into_iter();
    let n = params.clone().count();
    let written = if n > HEAD_WHOLE { HEAD_FIRST } else { n };
    let mut s = String::from(if is_prefix(f) { PREFIX } else { "" });
    s.push('(');
    s.push_str(written_name(f));
    for p in params.take(written) {
        s.push(' ');
        s.push_str(p.as_ref());
    }
    if written < n {
        s.push_str(&format!(" ... ({n} parameters)"));
    }
    s.push(')');
    s
}

#[inline]
pub(crate) fn name_start(c: char) -> bool {
    class(c) & NAME_START != 0
}

#[inline]
pub(crate) fn name_char(c: char) -> bool {
    class(c) & NAME != 0
}

/// A token and the bytes `start..end` of the text it is lexed from that it is written with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Token<'s> {
    pub(crate) tok: Tok<'s>,
    pub(crate) start: u32,
    pub(crate) end: u32,
}

/// The token of the text `s`, a name alone.
pub(crate) fn name_token(s: &str) -> Token<'_> {
    Token { tok: Tok::Name(s), start: 0, end: s.len() as u32 }
}

pub(crate) fn lex(s: &str) -> Result<Vec<Token<'_>>, CheckError> {
    let mut out = Vec::with_capacity(s.len() / 4 + 4);
    lex_into(s, &mut out)?;
    Ok(out)
}

/// The tokens of `s` added to `out`.
pub(crate) fn lex_into<'s>(s: &'s str, out: &mut Vec<Token<'s>>) -> Result<(), CheckError> {
    let cs = s.as_bytes();
    let mut i = 0;
    let space_at = |k: usize| k >= cs.len() || cs[k].is_ascii_whitespace() || cs[k] == b'#' || cs[k] >= 0x80 && s[k..].chars().next().is_some_and(char::is_whitespace);
    let fault = |k: usize, e: String| CheckError::about(Some(&crate::parse::source::written(&s[k..])), e);
    let space_before = |k: usize| k == 0 || cs[k - 1].is_ascii_whitespace() || cs[k - 1] >= 0x80 && s[..k].chars().next_back().is_some_and(char::is_whitespace);
    while i < cs.len() {
        let c = cs[i];
        let (tok, len) = match c {
            b'#' => {
                i = line_end(cs, i);
                continue;
            }
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            c if c >= 0x80 && s[i..].chars().next().is_some_and(char::is_whitespace) => {
                i += s[i..].chars().next().unwrap().len_utf8();
                continue;
            }
            b'"' => {
                let len = string_len(&s[i..]).map_err(|(at, e)| fault(i + at, e))?;
                (Tok::Str(&s[i..i + len]), len)
            }
            b'\'' if cs.get(i + 1).is_some_and(|c| name_start(*c as char)) => {
                let len = 1 + cs[i + 1..].iter().take_while(|c| name_char(**c as char)).count();
                (Tok::Lifetime(&s[i..i + len]), len)
            }
            b'(' => (Tok::Open, 1),
            b')' => (Tok::Close, 1),
            b'[' | b'{' => (Tok::OpenDelim(c), 1),
            b']' | b'}' => (Tok::CloseDelim(c), 1),
            c if symbol_char(c as char) => {
                let len = symbol_len(&s[i..]);
                if c == b'.' && len == 1 && cs.get(i + 1).is_some_and(|c| name_start(*c as char)) {
                    let end = i + 1 + name_len(&s[i + 1..]).map_err(|e| fault(i, e))?;
                    out.push(Token { tok: Tok::Field(&s[i + 1..end]), start: i as u32, end: end as u32 });
                    i = end;
                    continue;
                }
                let spacing = Spacing { before: space_before(i), after: space_at(i + len) };
                (sym_tok(&s[i..i + len], spacing), len)
            }
            c if c.is_ascii_digit() => {
                let (n, len) = number_at(&s[i..]).map_err(|e| fault(i, e))?;
                (Tok::Num(n), len)
            }
            c if name_start(c as char) => {
                let mut e = i + 1;
                while e < cs.len() && CLASS.get(cs[e] as usize).is_some_and(|k| k & NAME != 0) {
                    e += 1;
                }
                if cs.get(e) != Some(&b'.') && !cs[e..].starts_with(b"::") {
                    out.push(Token { tok: Tok::Name(&s[i..e]), start: i as u32, end: e as u32 });
                    i = e;
                    continue;
                }
                let len = name_len(&s[i..]).map_err(|e| fault(i, e))?;
                match &s[i + len..] {
                    r if r.starts_with('.') && r[1..].starts_with(|c: char| symbol_char(c) && c != '.') => {
                        let sym = 1 + symbol_len(&r[1..]);
                        let spacing = Spacing { before: space_before(i), after: space_at(i + len + sym) };
                        (Tok::Sym(&s[i..i + len + sym], spacing), len + sym)
                    }
                    r if r.starts_with("::") => match path_len(&s[i..], len) {
                        p if p > len => (Tok::Path(&s[i..i + p]), p),
                        _ => (Tok::Name(&s[i..i + len]), len),
                    },
                    _ => (Tok::Name(&s[i..i + len]), len),
                }
            }
            _ if s.split('\n').any(|l| code_part(l).contains("(extern")) => return Err(fault(i, NO_EXTERN.into())),
            _ => return Err(fault(i, format!("unexpected character {:?} in pipeline", s[i..].chars().next().unwrap()))),
        };
        out.push(Token { tok, start: i as u32, end: (i + len) as u32 });
        i += len;
    }
    Ok(())
}

/// The length of the run of symbol characters `s` starts with.
fn symbol_len(s: &str) -> usize {
    s.bytes().take_while(|c| symbol_char(*c as char)).count()
}

/// The length of the Rust path at the start of `s`, a name of length `name` followed by
/// `::NAME` and `::<ARGS>` parts; `name` where none follows.
fn path_len(s: &str, name: usize) -> usize {
    let cs = s.as_bytes();
    let mut at = name;
    if cs[..name].contains(&b'.') {
        return name;
    }
    while cs[at..].starts_with(b"::") {
        match cs.get(at + 2) {
            Some(c) if name_start(*c as char) => at += 2 + cs[at + 2..].iter().take_while(|c| name_char(**c as char)).count(),
            Some(b'<') => match generic_len(&cs[at + 2..]) {
                Some(n) => at += 2 + n,
                None => break,
            },
            _ => break,
        }
    }
    at
}

/// The length of the generic arguments `<...>` at the start of `cs`, a path's turbofish: its
/// angle brackets balanced, no parenthesis inside and no white space but one after `dyn`;
/// `None` where they are not.
fn generic_len(cs: &[u8]) -> Option<usize> {
    let mut depth = 0usize;
    for (k, c) in cs.iter().enumerate() {
        match c {
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(k + 1);
                }
            }
            b'(' | b')' | b'"' => return None,
            b' ' if (cs[..k].ends_with(b"<dyn") || cs[..k].ends_with(b",dyn")) && cs.get(k + 1).is_some_and(|c| name_start(*c as char)) => {}
            c if c.is_ascii_whitespace() => return None,
            _ => {}
        }
    }
    None
}

/// The length of the name at the start of `s`: parts joined by `.`, `MODULE.NAME` where the
/// module's name has parts of its own.
fn name_len(s: &str) -> Result<usize, String> {
    let cs = s.as_bytes();
    let part = |at: usize| cs[at..].iter().take_while(|c| name_char(**c as char)).count();
    let mut len = part(0);
    while cs.get(len) == Some(&b'.') && cs.get(len + 1).is_some_and(|c| name_char(*c as char)) {
        let next = len + 1 + part(len + 1);
        if !name_start(cs[len + 1] as char) {
            return Err(format!("a name part starts with a letter or _: {}", &s[..next]));
        }
        len = next;
    }
    Ok(len)
}

/// The number of quotes a text that may span lines starts and ends with, as written at the start of `b`;
/// 0 where `b` starts with a string of one line.
fn raw_quotes(b: &[u8]) -> usize {
    let n = b.iter().take_while(|c| **c == b'"').count();
    if n >= 3 { n } else { 0 }
}

/// The bytes the string literal at the start of `b`, a `"`, takes; where it is unclosed, the bytes up to
/// the end of its line, or of `b` for one that may span lines.
pub(crate) fn literal_len(b: &[u8]) -> Result<usize, usize> {
    let n = raw_quotes(b);
    if n == 0 {
        let mut i = 1;
        while i < b.len() && b[i] != b'\n' {
            match b[i] {
                b'"' => return Ok(i + 1),
                b'\\' if b.get(i + 1).is_some_and(|c| *c != b'\n') => i += 2,
                _ => i += 1,
            }
        }
        return Err(i.min(b.len()));
    }
    let mut i = n;
    while i < b.len() {
        match b[i..].iter().take_while(|c| **c == b'"').count() {
            0 => i += 1,
            // Quotes past the closing ones are the last of the text.
            m if m >= n => return Ok(i + m),
            m => i += m,
        }
    }
    Err(b.len())
}

/// The bytes the string literal at the start of `s` takes; an error with its place in `s`.
fn string_len(s: &str) -> Result<usize, (usize, String)> {
    let len = literal_len(s.as_bytes()).map_err(|_| (0, format!("unclosed string: {}", s.lines().next().unwrap_or(s).trim_end())))?;
    if raw_quotes(s.as_bytes()) > 0 {
        return raw_text(&s[..len]).map(|_| len);
    }
    let mut cs = s[..len].chars();
    while let Some(c) = cs.next() {
        if c == '\\'
            && let Some(c) = cs.next()
            && escaped(c).is_none()
        {
            return Err((0, format!("unknown escape \\{c} in a string: only \\\", \\\\, \\n and \\t are read")));
        }
    }
    Ok(len)
}

/// The text of the literal `written` in three quotes or more: no escapes, each line end `\n`. The rest of
/// the first line is left out where it is blank; so is a last line that is blank before the closing
/// quotes, and then its white space is taken from the start of each line. An error with its place
/// where a line does not start with it.
fn raw_text(written: &str) -> Result<std::borrow::Cow<'_, str>, (usize, String)> {
    let n = raw_quotes(written.as_bytes());
    let inner = &written[n..written.len() - n];
    if !inner.contains('\n') {
        return Ok(inner.into());
    }
    let blank = |l: &str| l.bytes().all(|c| matches!(c, b' ' | b'\t' | b'\r'));
    let mut lines: Vec<&str> = inner.split('\n').collect();
    let indent = lines.pop_if(|l| blank(l)).unwrap_or("");
    let mut text = String::with_capacity(inner.len());
    let from = usize::from(lines.first().is_some_and(|l| blank(l)));
    for (k, l) in lines.iter().enumerate().skip(from) {
        if k > from {
            text.push('\n');
        }
        let line = l.strip_suffix('\r').unwrap_or(l);
        match line.strip_prefix(indent) {
            _ if k == 0 => text.push_str(line),
            Some(l) => text.push_str(l),
            None if blank(line) => {}
            None => {
                let at = l.as_ptr() as usize - written.as_ptr() as usize;
                return Err((at, format!("this line of a text does not start with the white space before its closing {}", &written[..n])));
            }
        }
    }
    Ok(text.into())
}

/// The character `\` and `c` write in a string literal, if any.
fn escaped(c: char) -> Option<char> {
    match c {
        '"' | '\\' => Some(c),
        'n' => Some('\n'),
        't' => Some('\t'),
        _ => None,
    }
}

/// The text of the string literal `written` (`Tok::Str`).
pub(crate) fn string_text(written: &str) -> std::borrow::Cow<'_, str> {
    if raw_quotes(written.as_bytes()) > 0 {
        return raw_text(written).expect("checked by the lexer");
    }
    let inner = &written[1..written.len() - 1];
    match inner.contains('\\') {
        false => std::borrow::Cow::Borrowed(inner),
        true => {
            let mut text = String::with_capacity(inner.len());
            let mut cs = inner.chars();
            while let Some(c) = cs.next() {
                text.push(if c == '\\' { cs.next().and_then(escaped).unwrap_or(c) } else { c });
            }
            std::borrow::Cow::Owned(text)
        }
    }
}

/// The literal `written` as messages write it: one that spans lines in one line.
pub(crate) fn shown_literal(written: &str) -> std::borrow::Cow<'_, str> {
    match written.contains('\n') {
        true => quoted(&string_text(written)).into(),
        false => written.into(),
    }
}

/// `s` written as a string literal that `string_text` reads back.
pub fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\t' => out += "\\t",
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The line `s` up to a `#` that starts a comment, outside string literals.
pub(crate) fn code_part(s: &str) -> &str {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'#' => return &s[..i],
            b'"' => i += literal_len(&b[i..]).unwrap_or_else(|to| to),
            _ => i += 1,
        }
    }
    s
}

/// The position of the first `\n` of `b` from `from` on, or its length: eight bytes at a time,
/// since most of a source's text is comments.
pub(crate) fn line_end(b: &[u8], mut from: usize) -> usize {
    const ONES: u64 = 0x0101_0101_0101_0101;
    while from + 8 <= b.len() {
        let w = u64::from_le_bytes(b[from..from + 8].try_into().expect("eight bytes")) ^ (ONES * b'\n' as u64);
        let zero = w.wrapping_sub(ONES) & !w & (ONES << 7);
        if zero != 0 {
            return from + (zero.trailing_zeros() / 8) as usize;
        }
        from += 8;
    }
    b[from..].iter().position(|&c| c == b'\n').map_or(b.len(), |k| from + k)
}

/// The number of `\n` in `b`, eight bytes at a time.
pub(crate) fn newlines(b: &[u8]) -> usize {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const LOW7: u64 = ONES * 0x7f;
    let (words, rest) = b.as_chunks::<8>();
    let mut n = 0;
    for w in words {
        let y = u64::from_le_bytes(*w) ^ (ONES * b'\n' as u64);
        // The high bit of each zero byte of `y`, exactly.
        let zero = !(((y & LOW7) + LOW7) | y) & !LOW7;
        n += ((zero >> 7).wrapping_mul(ONES) >> 56) as usize;
    }
    n + rest.iter().filter(|c| **c == b'\n').count()
}

/// A line of a source text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Line<'s> {
    /// The line without its comment and line end.
    pub(crate) code: &'s str,
    /// The parentheses and brackets it opens less those it closes, outside string literals.
    pub(crate) depth: i32,
    /// The parentheses alone.
    pub(crate) parens: i32,
    /// Whether it ends inside a string literal, which the next line continues.
    pub(crate) inside: bool,
}

/// The lines of `text`, as `str::lines` divides it.
pub(crate) fn line_codes(text: &str) -> Vec<Line<'_>> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 32 + 1);
    let mut i = 0;
    // Where the last string literal ends, past the text where it is unclosed.
    let mut within = 0;
    while i < b.len() {
        let start = i;
        let (mut brackets, mut parens, mut code_end) = (0, 0, None);
        if within > i {
            i = within.min(line_end(b, i));
        }
        while i < b.len() && b[i] != b'\n' {
            match b[i] {
                b'#' => {
                    code_end = Some(i);
                    i = line_end(b, i);
                    break;
                }
                b'(' => parens += 1,
                b')' => parens -= 1,
                b'[' | b'{' => brackets += 1,
                b']' | b'}' => brackets -= 1,
                b'"' => {
                    within = match literal_len(&b[i..]) {
                        Err(_) if raw_quotes(&b[i..]) > 0 => usize::MAX,
                        Ok(n) | Err(n) => i + n,
                    };
                    i = within.min(line_end(b, i));
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        let mut code = &text[start..code_end.unwrap_or(i)];
        if code_end.is_none()
            && i < b.len()
            && let Some(l) = code.strip_suffix('\r')
        {
            code = l;
        }
        out.push(Line { code, depth: brackets + parens, parens, inside: within > i });
        i += 1;
    }
    out
}

/// The code of the lines of `item`, each trimmed, joined by a space; a string literal that spans lines is
/// kept as it is.
pub(crate) fn one_line(item: &str) -> String {
    let mut out = String::with_capacity(item.len());
    let mut inside = false;
    for l in line_codes(item) {
        let code = if inside { l.code } else { l.code.trim_start() };
        let code = if l.inside { code } else { code.trim_end() };
        if !inside && !out.is_empty() && !code.is_empty() {
            out.push(' ');
        }
        out.push_str(code);
        if l.inside {
            out.push('\n');
        }
        inside = l.inside;
    }
    out
}

pub(crate) const NO_EXTERN: &str = "extern declarations are only read from the sources the language and the host register";

pub(crate) const NO_FOREIGN: &str = "foreign types are only declared by the sources the language and the host register";

pub(crate) const NO_RUST: &str = "Rust paths are only declared by the sources the language and the host register";

/// The error of a `(crate ...)` item outside a library's source.
pub(crate) const NO_CRATE: &str = "Rust packages are only declared by the sources the language and the host register";

pub(crate) fn show_tok(t: Option<&Tok>) -> String {
    match t {
        None => "the end".into(),
        Some(t) => match t {
            Tok::Open => "(".into(),
            Tok::Close => ")".into(),
            Tok::OpenDelim(c) | Tok::CloseDelim(c) => char::from(*c).to_string(),
            Tok::Pipe => "|>".into(),
            Tok::Num(n) => n.written.to_string(),
            Tok::Name(n) | Tok::Lifetime(n) | Tok::Path(n) | Tok::Sym(n, _) => n.to_string(),
            Tok::Str(n) => shown_literal(n).into_owned(),
            Tok::Field(n) => format!(".{n}"),
            Tok::Assign => "=".into(),
            Tok::At => "@".into(),
            Tok::Colon => ":".into(),
            Tok::Arrow => "->".into(),
            Tok::Comma => ",".into(),
            Tok::Dot => ".".into(),
            Tok::Ellipsis => "...".into(),
        },
    }
}
