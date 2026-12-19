//! The error a run ends with.

/// An error of reading, checking or running: a failed `assert`, a function that could not run,
/// or one the host gave; with the place in source it is about, where it has one.
#[derive(Clone, PartialEq)]
pub struct Error(Box<Message>);

/// The message of an `Error`, the library function it comes from and its position, boxed so that an `Error` is one pointer and a
/// `Result` holding one comes back in registers.
#[derive(Clone, PartialEq)]
struct Message {
    text: String,
    function: Option<Box<str>>,
    at: Option<Position>,
}

/// A place in a source: its path, and the line and column, both counted from 1, the column in
/// characters.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Position {
    path: std::sync::Arc<str>,
    line: u32,
    column: u32,
}

impl Position {
    pub fn new(path: impl Into<std::sync::Arc<str>>, line: u32, column: u32) -> Position {
        Position { path: path.into(), line, column }
    }

    /// The path of the file, or the name of a source that has none (`<-e>`, `list.tn`).
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn column(&self) -> u32 {
        self.column
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}:{}:{}", self.path, self.line, self.column)
    }
}

impl Error {
    /// The error that says `message`, at no position.
    pub fn new(message: impl Into<String>) -> Error {
        Error::of(message.into())
    }

    fn of(message: String) -> Error {
        Error(Box::new(Message { text: message, function: None, at: None }))
    }

    /// What it says, without its function and position.
    pub fn message(&self) -> &str {
        &self.0.text
    }

    /// The library function (`M.NAME`) it comes from, where it ran in process and gave an error of its library's own.
    pub fn function(&self) -> Option<&str> {
        self.0.function.as_deref()
    }

    /// It as that of the library function `name`.
    pub(crate) fn of_function(mut self, name: &str) -> Error {
        self.0.function = Some(name.into());
        self
    }

    /// Where in source it is, if anywhere.
    pub fn position(&self) -> Option<&Position> {
        self.0.at.as_ref()
    }

    /// It at the position `at`.
    pub fn at(mut self, at: Position) -> Error {
        self.0.at = Some(at);
        self
    }

    /// It at the position `at` gives, where it has none yet.
    #[cold]
    #[inline(never)]
    pub(crate) fn placed(mut self, at: impl FnOnce() -> Option<Position>) -> Error {
        if self.0.at.is_none() {
            self.0.at = at();
        }
        self
    }

    /// The line a command writes for it, `PATH:LINE:COL: M.NAME: MESSAGE`: without the position or the
    /// function where it has none.
    pub fn report(&self) -> String {
        let at = self.0.at.as_ref().map_or(String::new(), |at| format!("{at}: "));
        let function = self.0.function.as_ref().map_or(String::new(), |f| format!("{f}: "));
        format!("{at}{function}{}", self.0.text)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0.text)
    }
}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut t = f.debug_tuple("Error");
        t.field(&self.0.text);
        if let Some(at) = &self.0.at {
            t.field(&format_args!("{at}"));
        }
        t.finish()
    }
}

impl std::error::Error for Error {}

/// An error of reading or checking a program, with the part of the source it is about where one
/// is known. It has no `Display`, so that a message is never rewritten without its part: a
/// wrapper writes `map`.
#[derive(Clone)]
pub(crate) struct CheckError(Box<Checked>);

#[derive(Clone)]
struct Checked {
    text: String,
    at: Option<crate::parse::source::Written>,
}

impl CheckError {
    pub(crate) fn new(message: impl Into<String>) -> CheckError {
        CheckError(Box::new(Checked { text: message.into(), at: None }))
    }

    /// The message `message` about the part `at` of a source.
    pub(crate) fn about(at: Option<&crate::parse::source::Written>, message: impl Into<String>) -> CheckError {
        CheckError::new(message).at(at)
    }

    pub(crate) fn message(&self) -> &str {
        &self.0.text
    }

    pub(crate) fn into_message(self) -> String {
        self.0.text
    }

    /// The part of a source it is about, if known.
    pub(crate) fn place(&self) -> Option<&crate::parse::source::Written> {
        self.0.at.as_ref()
    }

    /// It about the part `at` where it is about no part yet: the part an inner reading gave
    /// stays, as it is the finer one. A copy of a source's text is no part.
    pub(crate) fn at(mut self, at: Option<&crate::parse::source::Written>) -> CheckError {
        if self.0.at.is_none()
            && let Some(at) = at.filter(|w| w.in_source())
        {
            self.0.at = Some(at.clone());
        }
        self
    }

    /// It about the part `at` in place of the one it had: for a message rewritten to be about
    /// another part.
    pub(crate) fn moved(mut self, at: Option<&crate::parse::source::Written>) -> CheckError {
        if let Some(at) = at.filter(|w| w.in_source()) {
            self.0.at = Some(at.clone());
        }
        self
    }

    /// Its message rewritten by `f`, about the same part.
    pub(crate) fn map(mut self, f: impl FnOnce(String) -> String) -> CheckError {
        self.0.text = f(std::mem::take(&mut self.0.text));
        self
    }

    /// The error a command reports, at the position of its part.
    pub(crate) fn error(self) -> Error {
        let at = self.0.at.as_ref().and_then(|w| w.position());
        let e = Error::of(self.0.text);
        match at {
            Some(at) => e.at(at),
            None => e,
        }
    }
}

impl From<String> for CheckError {
    fn from(message: String) -> CheckError {
        CheckError::new(message)
    }
}

impl From<&str> for CheckError {
    fn from(message: &str) -> CheckError {
        CheckError::new(message)
    }
}

impl From<CheckError> for Error {
    fn from(e: CheckError) -> Error {
        e.error()
    }
}

impl std::fmt::Debug for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut t = f.debug_tuple("CheckError");
        t.field(&self.0.text);
        if let Some(at) = self.0.at.as_ref().and_then(|w| w.position()) {
            t.field(&format_args!("{at}"));
        }
        t.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::CheckError;
    use crate::parse::source::{Text, Written};

    #[test]
    fn an_error_keeps_the_part_an_inner_reading_gave() {
        let text = Text::from("(f x)\n(g y)\n").named("p.tn");
        let (x, item, g) = (Written::part(&text, 3, 4), Written::part(&text, 0, 5), Written::part(&text, 7, 8));
        let wrapped = CheckError::about(Some(&x), "x is wrong").map(|m| format!("(f x): {m}")).at(Some(&item));
        assert_eq!(wrapped.error().report(), "p.tn:1:4: (f x): x is wrong", "a wrapper keeps the inner part");
        let reworded = CheckError::new("no part").at(Some(&item)).map(|_| "reworded".into());
        assert_eq!(reworded.error().report(), "p.tn:1:1: reworded", "a rewording keeps the part");
        let moved = CheckError::about(Some(&x), "about g").moved(Some(&g));
        assert_eq!(moved.error().report(), "p.tn:2:2: about g", "a message about another part moves to it");
        let copy: Written = "x".into();
        assert_eq!(CheckError::about(Some(&copy), "m").error().report(), "m", "a copy of a source's text is no part");
    }

    #[test]
    #[cfg(windows)]
    fn a_path_is_written_with_slashes_on_windows() {
        let text = Text::from("x\n").named(r"C:\work\lib/util.tn");
        let x = Written::part(&text, 0, 1);
        assert_eq!(CheckError::about(Some(&x), "m").error().report(), "C:/work/lib/util.tn:1:1: m");
    }
}
