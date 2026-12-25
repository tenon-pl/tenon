//! The command line `tenon`, for any set of libraries: `tenon FILE`, `tenon -e SOURCE`, `tenon -`
//! (the program from stdin), each with the program's arguments after it, or `tenon repl`
//! (`docs/repl.md`).

use crate::{Library, Options, Program, Session, execute, install};
use std::io::Write;
use std::process::ExitCode;

/// Installs `libs` and runs the program `args` name (the command line without the program's
/// name), module `program`: a file's imports are relative to its directory, the others' to the
/// current directory; the arguments after it are the program's. Warnings and errors go to stderr,
/// the program's value to stdout.
pub fn main(libs: Vec<Library>, args: &[String]) -> ExitCode {
    if let [r] = args
        && r == "repl"
    {
        return repl(libs);
    }
    if let Err(e) = install(libs) {
        note(format_args!("{}\n", e.report()));
        return ExitCode::from(1);
    }
    let mut prog = Program::new();
    let (text, given) = match args {
        [r, ..] if r == "repl" => return usage(),
        [flag, source, given @ ..] if flag == "-e" => (crate::Text::from(source.clone()).named("<-e>"), given),
        [dash, given @ ..] if dash == "-" => {
            let mut t = String::new();
            if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut t) {
                note(format_args!("cannot read stdin: {}\n", e.kind()));
                return ExitCode::from(1);
            }
            (crate::Text::from(t).named("<stdin>"), given)
        }
        [file, given @ ..] if !file.starts_with('-') => {
            let path = std::path::Path::new(file);
            let t = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => {
                    note(format_args!("cannot read {}: {}\n", path.display(), e.kind()));
                    return ExitCode::from(1);
                }
            };
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                prog = Program::in_dir(dir);
            }
            (crate::Text::from(t).named(file.as_str()), given)
        }
        _ => return usage(),
    };
    let (compiled, warnings) = match prog.read(text).and_then(|_| prog.finish()) {
        Ok(r) => r,
        Err(e) => {
            note(format_args!("{}\n", e.report()));
            return ExitCode::from(1);
        }
    };
    for w in warnings {
        note(format_args!("warning: {w}\n"));
    }
    let options = Options { args: Some(given.into()), ..Options::default() };
    end(execute(&compiled, &options).map(|ran| ran.written))
}

fn usage() -> ExitCode {
    note(format_args!("usage: tenon FILE.tn [ARG...] | tenon -e SOURCE [ARG...] | tenon - [ARG...] | tenon repl\n"));
    ExitCode::from(2)
}

/// The arguments of the process without its name, characters that are no Unicode replaced.
pub fn args() -> Vec<String> {
    std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect()
}

/// What a command does with `ran`, what a program's run gave: its value, on a line, goes to
/// stdout (`put`), its error to stderr with exit code 1.
pub fn end(ran: Result<Option<String>, crate::Error>) -> ExitCode {
    match ran {
        Ok(Some(v)) => put(&format!("{v}\n")),
        Ok(None) => ExitCode::SUCCESS,
        Err(e) => {
            note(format_args!("{}\n", e.report()));
            ExitCode::from(1)
        }
    }
}

/// Writes `text` to stdout; gives the exit code (`wrote`).
pub fn put(text: &str) -> ExitCode {
    let mut out = std::io::stdout().lock();
    wrote(out.write_all(text.as_bytes()).and_then(|()| out.flush()))
}

/// The exit code after writing to stdout gave `r`: success too where nothing reads stdout any
/// more, an error on stderr and 1 where writing failed otherwise.
fn wrote(r: std::io::Result<()>) -> ExitCode {
    match r {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            note(format_args!("cannot write to stdout: {e}\n"));
            ExitCode::from(1)
        }
        _ => ExitCode::SUCCESS,
    }
}

/// Writes `text` to stderr, dropped where it cannot be written.
pub fn note(text: std::fmt::Arguments) {
    let _ = std::io::stderr().write_fmt(text);
}

/// Stdout, whose first failed write each later `flush` gives again.
#[derive(Default)]
struct Stdout(Option<std::io::Error>);

impl Stdout {
    fn keep<T>(&mut self, r: std::io::Result<T>) -> std::io::Result<T> {
        r.map_err(|e| {
            let again = copied(&e);
            self.0.get_or_insert(e);
            again
        })
    }
}

fn copied(e: &std::io::Error) -> std::io::Error {
    e.raw_os_error().map_or_else(|| e.kind().into(), std::io::Error::from_raw_os_error)
}

impl Write for Stdout {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        let r = std::io::stdout().write(text);
        self.keep(r)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(e) = &self.0 {
            return Err(copied(e));
        }
        let r = std::io::stdout().flush();
        self.keep(r)
    }
}

const PROMPT: &str = "> ";
/// The name of what a session is fed, line numbers counted from the start of each input.
const REPL: &str = "<repl>";
const MORE: &str = "  .. ";

const HELP: &str = "\
Each item entered is the next item of one program, its statements on the value the one before gave.
An item continues on the next line while a parenthesis or a \"\"\" is open or the line ends in |>.
  :t EXPR        the type of EXPR on its own, not run
  :i NAME        what NAME is: a function, a field (.f), a variable, a type, a trait or a module, or several
  :browse [M]    the functions, types and variables of module M (the program's own by default)
  :load M        read module M as (import M) does, again where read before; :reload reads them again
  :show          the program so far, each name once with its latest definition
  :save FILE     write the items read so far to FILE
  :replay FILE   read the lines of FILE as if typed, then go on
  :set time on   the time of each item (off: no times)
  :{ ... :}      the lines between as one block of items
  :q, :quit      end; :help this text
";

/// A line read, or why none was.
pub(crate) enum Input {
    Line(String),
    /// Ctrl-C at the prompt: the input under way is dropped.
    #[cfg(any(feature = "repl", test))]
    Cancel,
    End,
}

/// Where the lines come from: an editor on a terminal, else stdin read plainly or a file
/// replayed, each line written after its prompt so that the output reads as the session typed.
pub(crate) trait Lines {
    fn read(&mut self, prompt: &str) -> Input;
    /// The names `Tab` completes, after the session read an item: `names` gives them, called only
    /// where the lines complete names.
    fn names(&mut self, _names: &dyn Fn() -> Vec<String>) {}
    /// Whether each line read is written after its prompt.
    fn echo(&self) -> bool {
        false
    }
}

/// The lines of a file `:replay` reads.
struct Replayed(std::vec::IntoIter<String>);

impl Lines for Replayed {
    fn read(&mut self, _: &str) -> Input {
        self.0.next().map_or(Input::End, Input::Line)
    }

    fn echo(&self) -> bool {
        true
    }
}

/// Each line takes the lock anew: an item of the session may read stdin itself.
struct Plain;

impl Lines for Plain {
    fn read(&mut self, _: &str) -> Input {
        let mut line = String::new();
        match std::io::stdin().read_line(&mut line) {
            Ok(0) => Input::End,
            Err(e) => {
                note(format_args!("cannot read stdin: {}\n", e.kind()));
                Input::End
            }
            Ok(_) => Input::Line(line.trim_end_matches(['\n', '\r']).to_string()),
        }
    }

    fn echo(&self) -> bool {
        true
    }
}

#[cfg(feature = "repl")]
pub(crate) mod editor {
    use super::{Input, Lines};
    use rustyline::completion::Completer;
    use rustyline::error::ReadlineError;
    use rustyline::history::DefaultHistory;

    /// Completes the word before the cursor from the names the session sees and the commands.
    pub(crate) struct Names(Vec<String>);

    impl Names {
        pub(crate) fn new(mut names: Vec<String>) -> Names {
            names.extend(COMMANDS.iter().map(|c| c.to_string()));
            Names(names)
        }
    }

    impl Completer for Names {
        type Candidate = String;

        fn complete(&self, line: &str, pos: usize, _: &rustyline::Context<'_>) -> rustyline::Result<(usize, Vec<String>)> {
            let start = line[..pos].rfind(|c: char| !(c.is_alphanumeric() || "_.:".contains(c))).map_or(0, |i| i + 1);
            let word = &line[start..pos];
            Ok((start, self.0.iter().filter(|n| n.starts_with(word)).cloned().collect()))
        }
    }

    impl rustyline::hint::Hinter for Names {
        type Hint = String;
    }
    impl rustyline::highlight::Highlighter for Names {}
    impl rustyline::validate::Validator for Names {}
    impl rustyline::Helper for Names {}

    pub(super) struct Editor {
        ed: rustyline::Editor<Names, DefaultHistory>,
        history: Option<std::path::PathBuf>,
    }

    const COMMANDS: [&str; 14] = [":t", ":i", ":browse", ":load", ":reload", ":show", ":save", ":replay", ":set", ":{", ":}", ":q", ":quit", ":help"];

    impl Editor {
        pub(super) fn new() -> Option<Editor> {
            let mut ed = rustyline::Editor::<Names, DefaultHistory>::new().ok()?;
            ed.set_helper(Some(Names::new(Vec::new())));
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            let history = home.map(|h| std::path::PathBuf::from(h).join(".tenon_history"));
            if let Some(h) = &history {
                let _ = ed.load_history(h);
            }
            Some(Editor { ed, history })
        }
    }

    impl Lines for Editor {
        fn read(&mut self, prompt: &str) -> Input {
            let r = self.ed.readline(prompt);
            if let Ok(line) = &r
                && !line.trim().is_empty()
            {
                let _ = self.ed.add_history_entry(line.as_str());
                if let Some(h) = &self.history {
                    let _ = self.ed.save_history(h);
                }
            }
            input_of(r)
        }

        fn names(&mut self, names: &dyn Fn() -> Vec<String>) {
            if let Some(h) = self.ed.helper_mut() {
                *h = Names::new(names());
            }
        }
    }

    /// What the editor read: Ctrl-C at the prompt cancels, any other error ends.
    pub(crate) fn input_of(r: Result<String, ReadlineError>) -> Input {
        match r {
            Ok(line) => Input::Line(line),
            Err(ReadlineError::Interrupted) => Input::Cancel,
            Err(_) => Input::End,
        }
    }
}

fn lines() -> Box<dyn Lines> {
    #[cfg(feature = "repl")]
    if std::io::IsTerminal::is_terminal(&std::io::stdin())
        && let Some(e) = editor::Editor::new()
    {
        return Box::new(e);
    }
    Box::new(Plain)
}

/// Whether `text` ends inside a string literal, which the next line continues.
fn inside(text: &str) -> bool {
    crate::parse::lexer::line_codes(text).last().is_some_and(|l| l.inside)
}

/// Whether the items `text` continue on the next line: a parenthesis or a string literal open, or a
/// last line that ends in `|>`.
pub(crate) fn open(text: &str) -> bool {
    let lines = crate::parse::lexer::line_codes(text);
    let depth: i32 = lines.iter().map(|l| l.depth).sum();
    let last = lines.iter().map(|l| l.code.trim()).rfind(|l| !l.is_empty());
    depth > 0 || inside(text) || last.is_some_and(|l| l.ends_with("|>"))
}

/// `tenon repl`: a session (`Session`) fed the items read, values and the output of commands
/// written to stdout, warnings and errors to stderr.
fn repl(libs: Vec<Library>) -> ExitCode {
    let mut session = match Session::new(libs) {
        Ok(s) => s,
        Err(e) => {
            note(format_args!("{}\n", e.report()));
            return ExitCode::from(1);
        }
    };
    let mut input = lines();
    let mut out = Stdout::default();
    session_loop(&mut session, &mut *input, &mut out, &mut std::io::stderr());
    wrote(out.flush())
}

/// The items and commands `input` reads until it ends, `:q` or a failed write to `out`, fed to `session`: values and the
/// output of commands written to `out`, warnings and errors to `err`.
pub(crate) fn session_loop(session: &mut Session, input: &mut dyn Lines, out: &mut dyn Write, err: &mut dyn Write) {
    input.names(&|| session.complete(""));
    run_lines(session, input, out, err, &mut State::default());
}

/// What the loop keeps across the files `:replay` reads: the modules `:load` read, whether times
/// are written, and the files being replayed.
#[derive(Default)]
struct State {
    loaded: Vec<String>,
    time: bool,
    replaying: Vec<std::path::PathBuf>,
}

fn run_lines(session: &mut Session, input: &mut dyn Lines, out: &mut dyn Write, err: &mut dyn Write, st: &mut State) {
    let mut typed = Typed::default();
    while out.flush().is_ok() {
        let prompt = typed.prompt();
        let line = match input.read(prompt) {
            Input::Line(l) => l,
            #[cfg(any(feature = "repl", test))]
            Input::Cancel => {
                typed.cancel();
                continue;
            }
            Input::End => break,
        };
        if input.echo() {
            let _ = writeln!(out, "{prompt}{line}");
        }
        match typed.line(session, &line, st.time, out, err) {
            Asks::Nothing => continue,
            Asks::Fed => {}
            Asks::Quit => break,
            Asks::Save(f) => {
                if let Err(e) = std::fs::write(f, session.history()) {
                    let _ = writeln!(err, "cannot write {f}: {}", e.kind());
                }
                continue;
            }
            Asks::Time(on) => {
                st.time = on;
                continue;
            }
            Asks::Load(m) => {
                if timed(st.time, out, err, || session.load(m)) && !st.loaded.iter().any(|l| l == m) {
                    st.loaded.push(m.to_string());
                }
            }
            Asks::Reload => {
                for m in &st.loaded {
                    timed(st.time, out, err, || session.load(m));
                }
            }
            Asks::Replay(f) => replay(session, f, out, err, st),
        }
        input.names(&|| session.complete(""));
    }
}

/// The lines typed into a session that end no item yet: an item under way, or a `:{` block.
#[derive(Default)]
pub struct Typed {
    text: String,
    block: bool,
}

/// What a line typed asks of the loop that reads the lines, beyond what `Typed::line` does.
pub enum Asks<'a> {
    /// Nothing more.
    Nothing,
    /// The session was fed an item, so the names it sees may have changed.
    Fed,
    /// `:q` or `:quit`.
    Quit,
    /// `:load MODULE`.
    Load(&'a str),
    /// `:reload`.
    Reload,
    /// `:save FILE`.
    Save(&'a str),
    /// `:replay FILE`.
    Replay(&'a str),
    /// `:set time on` or `:set time off`.
    Time(bool),
}

impl Typed {
    /// The prompt of the next line: `> `, or `  .. ` within an item or a block.
    pub fn prompt(&self) -> &'static str {
        if self.block || !self.text.is_empty() { MORE } else { PROMPT }
    }

    /// Drops the lines of the item under way.
    pub fn cancel(&mut self) {
        *self = Typed::default();
    }

    /// Takes the next line as `tenon repl` does: answers the commands the session answers and feeds
    /// `session` the item the line ends, with its time where `time`; values and the output of
    /// commands go to `out`, warnings and errors to `err`.
    pub fn line<'a>(&mut self, session: &mut Session, line: &'a str, time: bool, out: &mut dyn Write, err: &mut dyn Write) -> Asks<'a> {
        let command = line.trim();
        if self.block {
            if command != ":}" || inside(&self.text) {
                self.text += line;
                self.text.push('\n');
                return Asks::Nothing;
            }
            self.block = false;
        } else if self.text.is_empty() && command.starts_with(':') {
            let (name, arg) = command.split_once(char::is_whitespace).map_or((command, ""), |(n, a)| (n, a.trim()));
            let r = match (name, arg) {
                (":q" | ":quit", _) => return Asks::Quit,
                (":help", _) => Ok(HELP.to_string()),
                (":{", "") => {
                    self.block = true;
                    return Asks::Nothing;
                }
                (":t", e) if !e.is_empty() => session.type_of(crate::Text::from(line.replacen(":t", "  ", 1)).named(REPL)).map(|t| format!("{t}\n")),
                (":i", n) if !n.is_empty() => session.info(n),
                (":browse", m) => session.browse(Some(m).filter(|m| !m.is_empty())),
                (":show", "") => Ok(session.show()),
                (":save", f) if !f.is_empty() => return Asks::Save(f),
                (":set", "time on" | "time off") => return Asks::Time(arg.ends_with("on")),
                (":load", m) if !m.is_empty() => return Asks::Load(m),
                (":reload", "") => return Asks::Reload,
                (":replay", f) if !f.is_empty() => return Asks::Replay(f),
                _ => Err(crate::Error::new(format!("unknown command or missing argument: {command}; :help lists the commands"))),
            };
            let _ = match r {
                Ok(o) => write!(out, "{o}"),
                Err(e) => writeln!(err, "{}", e.report()),
            };
            let _ = out.flush();
            return Asks::Nothing;
        } else {
            self.text += line;
            self.text.push('\n');
            if open(&self.text) {
                return Asks::Nothing;
            }
        }
        let items = std::mem::take(&mut self.text);
        if items.trim().is_empty() {
            return Asks::Nothing;
        }
        timed(time, out, err, || session.feed(crate::Text::from(items).named(REPL)));
        Asks::Fed
    }
}

/// The lines of the file `f` read by the loop as if typed, until they end or `:q`; a file that
/// is being replayed is not read again.
fn replay(session: &mut Session, f: &str, out: &mut dyn Write, err: &mut dyn Write, st: &mut State) {
    let text = match std::fs::read_to_string(f) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(err, "cannot read {f}: {}", e.kind());
            return;
        }
    };
    let key = std::fs::canonicalize(f).unwrap_or_else(|_| f.into());
    if st.replaying.contains(&key) {
        let _ = writeln!(err, "{f} is being replayed already");
        return;
    }
    st.replaying.push(key);
    let lines: Vec<String> = text.lines().map(String::from).collect();
    run_lines(session, &mut Replayed(lines.into_iter()), out, err, st);
    st.replaying.pop();
}

/// Runs `f`, an item fed to the session, and writes what it gave, and its time where `time`;
/// whether it was read.
fn timed(time: bool, out: &mut dyn Write, err: &mut dyn Write, f: impl FnOnce() -> Result<crate::Reply, crate::Error>) -> bool {
    let start = time.then(std::time::Instant::now);
    let r = f();
    let took = start.map(|s| s.elapsed());
    let ok = match r {
        Ok(reply) => {
            for w in &reply.warnings {
                let _ = writeln!(err, "warning: {w}");
            }
            if let Some(s) = reply.shown {
                let _ = writeln!(out, "{s}");
            }
            true
        }
        Err(e) => {
            let _ = writeln!(err, "{}", e.report());
            false
        }
    };
    if let Some(took) = took {
        let _ = writeln!(out, "time: {:.4}s", took.as_secs_f64());
    }
    let _ = out.flush();
    ok
}
