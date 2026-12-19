//! Tenon with std in a web page: what `tenon FILE` writes for a program (`run`) and the
//! replies of a `tenon repl` session (`Repl`), in plain Rust; the WebAssembly build exports them
//! to the page's script (`wasm`).

use std::cell::RefCell;
use std::rc::Rc;
use tenon_lang::shell::{Asks, Typed};
use tenon_lang::{Library, Options, Program, Session, execute, install};

/// The deepest nesting of calls a run allows. A browser or Node gives WebAssembly a stack of about
/// a megabyte, which a nesting of about 1000 calls fills; past it the call traps with no error of
/// the language.
pub const MAX_DEPTH: u32 = 500;

fn libraries() -> Vec<Library> {
    vec![tenon_std::library()]
}

/// The text a run writes, in the order written.
#[derive(Clone, Default)]
struct Written(Rc<RefCell<String>>);

impl Written {
    fn put(&self, text: &str) {
        self.0.borrow_mut().push_str(text);
    }

    fn take(&self) -> String {
        std::mem::take(&mut self.0.borrow_mut())
    }

    fn options(&self) -> Options {
        let to = self.0.clone();
        Options { max_depth: MAX_DEPTH, output: Some(Rc::new(move |t: &str| to.borrow_mut().push_str(t))), ..Options::default() }
    }
}

impl std::io::Write for Written {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.put(&String::from_utf8_lossy(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What `tenon FILE` writes for the program `text`, stderr and stdout together in the order
/// written: its warnings, what it prints, then its value or its error. It imports no files.
pub fn run(text: &str) -> String {
    let w = Written::default();
    if let Err(e) = install(libraries()) {
        return format!("{}\n", e.report());
    }
    let mut prog = Program::new();
    match prog.read(text.to_string()).and_then(|_| prog.finish()) {
        Err(e) => w.put(&format!("{}\n", e.report())),
        Ok((compiled, warnings)) => {
            for warning in warnings {
                w.put(&format!("warning: {warning}\n"));
            }
            match execute(&compiled, &w.options()) {
                Ok(ran) => ran.written.iter().for_each(|v| w.put(&format!("{v}\n"))),
                Err(e) => w.put(&format!("{}\n", e.report())),
            }
        }
    }
    w.take()
}

/// A session of `tenon repl` with std, fed a line at a time. The commands that read or write
/// files, time items or end the session are refused.
pub struct Repl {
    session: Session,
    typed: Typed,
    printed: Written,
}

/// What a session writes after a line, in the order written: the output of `print`, then the
/// warnings and errors, then the value or the output of a command.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub printed: String,
    pub notes: String,
    pub value: String,
}

impl Reply {
    /// The reply as `tenon repl` writes it, stdout and stderr together.
    pub fn text(&self) -> String {
        format!("{}{}{}", self.printed, self.notes, self.value)
    }

    fn add(&mut self, r: Reply) {
        self.printed += &r.printed;
        self.notes += &r.notes;
        self.value += &r.value;
    }
}

/// An item of a text fed to a session (`Repl::items`): the lines it takes, counted from 0, and
/// what the session wrote for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub lines: std::ops::Range<usize>,
    pub reply: Reply,
    /// False for an item the text ends before: a parenthesis still open, or a last line that
    /// ends in `|>`; the session was not fed it.
    pub finished: bool,
}

impl Repl {
    /// A new session, or the error that started none, as `tenon repl` writes it.
    pub fn new() -> Result<Repl, String> {
        let mut session = Session::new(libraries()).map_err(|e| format!("{}\n", e.report()))?;
        let printed = Written::default();
        session.set_options(printed.options());
        Ok(Repl { session, typed: Typed::default(), printed })
    }

    /// The prompt of the next line.
    pub fn prompt(&self) -> &'static str {
        self.typed.prompt()
    }

    /// What `tenon repl` writes after the line `line`, stdout and stderr together in the order
    /// written.
    pub fn line(&mut self, line: &str) -> String {
        self.answer(line).text()
    }

    /// What the session writes after the line `line`.
    pub fn answer(&mut self, line: &str) -> Reply {
        let (mut out, mut err) = (Written::default(), Written::default());
        let refused = match self.typed.line(&mut self.session, line, false, &mut out, &mut err) {
            Asks::Nothing | Asks::Fed => None,
            Asks::Quit => Some(":q"),
            Asks::Load(_) => Some(":load"),
            Asks::Reload => Some(":reload"),
            Asks::Save(_) => Some(":save"),
            Asks::Replay(_) => Some(":replay"),
            Asks::Time(_) => Some(":set time"),
        };
        if let Some(c) = refused {
            err.put(&format!("{c} is not available here; tenon repl has it\n"));
        }
        Reply { printed: self.printed.take(), notes: err.take(), value: out.take() }
    }

    /// The lines of `text` fed a line at a time, as typed, grouped by the items and commands they
    /// make; lines that are blank or only comments make none.
    pub fn items(&mut self, text: &str) -> Vec<Item> {
        let mut items = Vec::new();
        let (mut start, mut reply) = (0, Reply::default());
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if self.typed.prompt() == PROMPT && is_blank(line) {
                start = i + 1;
                continue;
            }
            reply.add(self.answer(line));
            if self.typed.prompt() == PROMPT {
                items.push(Item { lines: start..i + 1, reply: std::mem::take(&mut reply), finished: true });
                start = i + 1;
            }
        }
        if self.typed.prompt() != PROMPT {
            self.typed.cancel();
            items.push(Item { lines: start..lines.len(), reply, finished: false });
        }
        items
    }
}

const PROMPT: &str = "> ";

fn is_blank(line: &str) -> bool {
    let l = line.trim_start();
    l.is_empty() || l.starts_with('#')
}

/// A run of a block of a page in a new session: the page's setup, then the block, each fed an
/// item at a time (`Repl::items`).
pub struct Run {
    pub setup: Vec<Item>,
    pub items: Vec<Item>,
}

/// `Run` of the setup `setup` and the block `text`, or the error that started no session.
pub fn session(setup: &str, text: &str) -> Result<Run, String> {
    let mut r = Repl::new()?;
    let setup = r.items(setup);
    Ok(Run { setup, items: r.items(text) })
}

/// The exports of the WebAssembly build, which the npm package `tenon-lang` wraps
/// (`tenon-web/npm/index.js`). The caller writes an input of `len` bytes at the address
/// `input(len)` gives, calls `run`, `session`, `repl_new`, `repl_line`, `repl_prompt` or
/// `repl_free`, and reads the text they leave at `output_ptr()`, `output_len()` bytes of UTF-8.
/// Where a call traps, the instance is done with; `panic_message` leaves the message of the panic
/// that trapped, if any.
#[cfg(target_arch = "wasm32")]
pub mod wasm {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    thread_local! {
        static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
        static SESSIONS: RefCell<(u32, BTreeMap<u32, super::Repl>)> = const { RefCell::new((0, BTreeMap::new())) };
        static PANIC: RefCell<String> = const { RefCell::new(String::new()) };
    }

    fn keep_panics() {
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            std::panic::set_hook(Box::new(|info| {
                PANIC.with(|p| {
                    if let Ok(mut p) = p.try_borrow_mut() {
                        *p = info.to_string();
                    }
                })
            }))
        });
    }

    fn input_text() -> String {
        String::from_utf8_lossy(&INPUT.take()).into_owned()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn input(len: usize) -> *mut u8 {
        INPUT.with_borrow_mut(|b| {
            *b = vec![0; len];
            b.as_mut_ptr()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn output_ptr() -> *const u8 {
        OUTPUT.with_borrow(|o| o.as_ptr())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn output_len() -> usize {
        OUTPUT.with_borrow(|o| o.len())
    }

    /// `super::run` of the input.
    #[unsafe(no_mangle)]
    pub extern "C" fn run() {
        keep_panics();
        OUTPUT.set(super::run(&input_text()));
    }

    /// `super::session` of the input, the setup and the block separated by a NUL. The output is
    /// records separated by NULs: what the setup wrote, then for each item of the block
    /// `FIRST END\n` (its lines, counted from 0, the end not included) and what it wrote. Where no
    /// session started, it is that error alone.
    #[unsafe(no_mangle)]
    pub extern "C" fn session() {
        keep_panics();
        let input = input_text();
        let (setup, text) = input.split_once('\0').unwrap_or(("", &input));
        let out = match super::session(setup, text) {
            Err(e) => e,
            Ok(run) => {
                let mut records = vec![run.setup.iter().map(|i| i.reply.text()).collect::<String>()];
                records.extend(run.items.iter().map(|i| format!("{} {}\n{}", i.lines.start, i.lines.end, i.reply.text())));
                records.join("\0")
            }
        };
        OUTPUT.set(out);
    }

    /// Starts a new session and gives its number, from 1; 0 where none started, the output then
    /// being that error.
    #[unsafe(no_mangle)]
    pub extern "C" fn repl_new() -> u32 {
        keep_panics();
        match super::Repl::new() {
            Ok(r) => SESSIONS.with_borrow_mut(|(last, all)| {
                *last += 1;
                all.insert(*last, r);
                *last
            }),
            Err(e) => {
                OUTPUT.set(e);
                0
            }
        }
    }

    /// `Repl::line` of the input, a line without its line end, in the session `id`.
    #[unsafe(no_mangle)]
    pub extern "C" fn repl_line(id: u32) {
        keep_panics();
        let line = input_text();
        let out = SESSIONS.with_borrow_mut(|(_, all)| all.get_mut(&id).map_or_else(|| "no session\n".to_string(), |r| r.line(&line)));
        OUTPUT.set(out);
    }

    /// The prompt of the next line of the session `id`.
    #[unsafe(no_mangle)]
    pub extern "C" fn repl_prompt(id: u32) {
        let prompt = SESSIONS.with_borrow(|(_, all)| all.get(&id).map_or(super::PROMPT, |r| r.prompt()));
        OUTPUT.set(prompt.to_string());
    }

    /// Ends the session `id`.
    #[unsafe(no_mangle)]
    pub extern "C" fn repl_free(id: u32) {
        SESSIONS.with_borrow_mut(|(_, all)| all.remove(&id));
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn panic_message() {
        OUTPUT.set(PANIC.take());
    }
}
