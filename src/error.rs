//! The error a run ends with.

/// An error of reading, checking or running: a failed `assert`, a function that could not run,
/// or one the host gave; with the place in source it is about, where it has one.
#[derive(Clone, PartialEq)]
pub struct Error(Box<Message>);

/// The message of an `Error` and its position, boxed so that an `Error` is one pointer and a
/// `Result` holding one comes back in registers.
#[derive(Clone, PartialEq)]
struct Message {
    text: String,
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
        Error(Box::new(Message { text: message, at: None }))
    }

    /// What it says, without its position.
    pub fn message(&self) -> &str {
        &self.0.text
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

    /// The line a command writes for it: `PATH:LINE:COL: error: MESSAGE`, or `error: MESSAGE`
    /// without a position.
    pub fn report(&self) -> String {
        match &self.0.at {
            Some(at) => format!("{at}: error: {}", self.0.text),
            None => format!("error: {}", self.0.text),
        }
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
