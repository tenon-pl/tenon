//! Tenon with std in a web page: what `tenon FILE` writes for a program (`run`) and the
//! replies of a `tenon repl` session (`Repl`), in plain Rust; the WebAssembly build exports them
//! to the page's script (`wasm`).

use std::cell::RefCell;
use std::rc::Rc;
use tenon_lang::shell::{Asks, Typed};
use tenon_lang::{Library, Options, Program, Session, execute, install};

/// The deepest nesting of calls a run allows. A browser gives WebAssembly a stack of about a
/// megabyte, which a nesting of about 1000 calls fills; past it the page's script stops with no
/// error of the language.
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
        Options { max_depth: MAX_DEPTH, output: Some(Rc::new(move |t: &str| to.borrow_mut().push_str(t))) }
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
        return format!("error: {e}\n");
    }
    let mut prog = Program::new();
    match prog.read(text.to_string()).and_then(|_| prog.finish()) {
        Err(e) => w.put(&format!("error: {e}\n")),
        Ok((compiled, warnings)) => {
            for warning in warnings {
                w.put(&format!("warning: {warning}\n"));
            }
            match execute(&compiled, &w.options()) {
                Ok(ran) => ran.written.iter().for_each(|v| w.put(&format!("{v}\n"))),
                Err(e) => w.put(&format!("error: {e}\n")),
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
    written: Written,
}

impl Repl {
    /// A new session, or the error that started none, as `tenon repl` writes it.
    pub fn new() -> Result<Repl, String> {
        let mut session = Session::new(libraries()).map_err(|e| format!("error: {e}\n"))?;
        let written = Written::default();
        session.set_options(written.options());
        Ok(Repl { session, typed: Typed::default(), written })
    }

    /// The prompt of the next line.
    pub fn prompt(&self) -> &'static str {
        self.typed.prompt()
    }

    /// What `tenon repl` writes after the line `line`, stdout and stderr together in the order
    /// written.
    pub fn line(&mut self, line: &str) -> String {
        let (mut out, mut err) = (self.written.clone(), self.written.clone());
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
            self.written.put(&format!("error: {c} is not available in the browser; tenon repl has it\n"));
        }
        self.written.take()
    }
}

/// The exports of the WebAssembly build. The page writes an input of `len` bytes at the address
/// `input(len)` gives, calls `run`, `repl_start`, `repl_line` or `repl_prompt`, and reads the
/// text they leave at `output_ptr()`, `output_len()` bytes of UTF-8. Where a call traps, the
/// instance is done with; `panic_message` leaves the message of the panic that trapped, if any.
#[cfg(target_arch = "wasm32")]
pub mod wasm {
    use std::cell::RefCell;

    thread_local! {
        static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
        static REPL: RefCell<Option<super::Repl>> = const { RefCell::new(None) };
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

    /// Starts a new session; the output is the error that started none, else empty.
    #[unsafe(no_mangle)]
    pub extern "C" fn repl_start() {
        keep_panics();
        let (repl, out) = match super::Repl::new() {
            Ok(r) => (Some(r), String::new()),
            Err(e) => (None, e),
        };
        REPL.set(repl);
        OUTPUT.set(out);
    }

    /// `Repl::line` of the input, a line without its line end.
    #[unsafe(no_mangle)]
    pub extern "C" fn repl_line() {
        keep_panics();
        let line = input_text();
        let out = REPL.with_borrow_mut(|r| r.as_mut().map_or_else(|| "error: no session\n".to_string(), |r| r.line(&line)));
        OUTPUT.set(out);
    }

    /// The prompt of the session's next line.
    #[unsafe(no_mangle)]
    pub extern "C" fn repl_prompt() {
        let prompt = REPL.with_borrow(|r| r.as_ref().map_or("> ", |r| r.prompt()));
        OUTPUT.set(prompt.to_string());
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn panic_message() {
        OUTPUT.set(PANIC.take());
    }
}
