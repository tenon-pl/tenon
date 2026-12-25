//! Python bindings of Tenon (`docs/python.md`): the module `tenon` with std alone, and the classes
//! and functions a host's own declarative `#[pymodule]` exports, with `init` setting its libraries.

#![forbid(unsafe_code)]

mod bound;

use bound::ThreadBound;
use pyo3::exceptions::{PyException, PyRuntimeError};
use pyo3::prelude::*;
use pyo3::types::{PyFloat, PyList, PyString, PyTuple};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, OnceLock};
use tenon_lang::{Compiled, Library, Obj, Options, Ty, Value};

#[cfg(not(feature = "stubs"))]
pyo3::create_exception!(
    tenon,
    Error,
    PyException,
    "An error of reading, checking or running a program; its text is the line `tenon` writes for it."
);

// pyo3 leaves `create_exception!` out of the stub, and before Python 3.12 abi3 has no class extending an exception.
#[cfg(feature = "stubs")]
#[pyclass(module = "tenon", extends = PyException, subclass)]
/// An error of reading, checking or running a program; its text is the line `tenon` writes for it.
pub struct Error;

#[cfg(feature = "stubs")]
impl Error {
    pub fn new_err(msg: impl Into<String>) -> PyErr {
        PyException::new_err(msg.into())
    }
}

/// What takes the text a program writes.
pub struct Output(Py<PyAny>);

impl<'a, 'py> FromPyObject<'a, 'py> for Output {
    type Error = PyErr;

    #[cfg(feature = "stubs")]
    const INPUT_TYPE: pyo3::inspect::PyStaticExpr = {
        use pyo3::inspect::PyStaticExpr as E;
        E::Subscript {
            value: &pyo3::type_hint_identifier!("collections.abc", "Callable"),
            slice: &E::Tuple { elts: &[E::List { elts: &[pyo3::type_hint_identifier!("builtins", "str")] }, pyo3::type_hint_identifier!("builtins", "object")] },
        }
    };

    fn extract(o: Borrowed<'a, 'py, PyAny>) -> PyResult<Output> {
        Ok(Output(o.to_owned().unbind()))
    }
}

static LIBS: OnceLock<fn() -> Vec<Library>> = OnceLock::new();
static INSTALLED: OnceLock<Result<(), tenon_lang::Error>> = OnceLock::new();
/// The arguments of every program, where `use_sys` adds the library `sys`.
static SYS: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn sys() -> MutexGuard<'static, Option<Vec<String>>> {
    SYS.lock().unwrap_or_else(|e| e.into_inner())
}

fn libs() -> Vec<Library> {
    let mut libs = LIBS.get().map_or_else(Vec::new, |f| f());
    if sys().is_some() {
        libs.push(tenon_std::sys::library());
    }
    libs
}

fn install() -> Result<(), tenon_lang::Error> {
    INSTALLED.get_or_init(|| tenon_lang::install(libs())).clone()
}

fn options(max_depth: Option<u32>, output: Rc<dyn Fn(&str)>) -> Options {
    let d = Options::default();
    Options { max_depth: max_depth.unwrap_or(d.max_depth), output: Some(output), args: sys().clone().map(Rc::from) }
}

fn error(e: tenon_lang::Error) -> PyErr {
    Error::new_err(e.report())
}

/// Sets the libraries `libs` gives, std among them where programs use it, from a host module's
/// `#[pymodule_init]`: the first program or session installs them (`tenon_lang::install`), with
/// `tenon_std::sys::library()` after them where `use_sys` was called; a process holds one set.
pub fn init(libs: fn() -> Vec<Library>) {
    LIBS.get_or_init(|| libs);
}

/// Checks and runs Tenon programs (https://github.com/tenon-pl/tenon), with its standard library std.
///
/// run(source) reads, checks and runs a program and gives its value; check(source) gives its
/// warnings; Program reads and checks once to run many times; Session is an interactive session.
/// Errors are tenon.Error. Programs import the module std.sys after use_sys().
#[cfg(feature = "module")]
#[pymodule]
#[pyo3(name = "tenon")]
mod tenon_module {
    #[pymodule_export]
    use super::{Error, Foreign, Function, Program, Session, Tagged, check, run, use_sys};

    #[pymodule_init]
    fn init() {
        super::init(|| vec![tenon_std::library()]);
    }
}

/// `v`, a value of the type `t` where it is known, as a Python value.
fn to_py(py: Python<'_>, v: &Value, t: Option<&Ty>) -> PyResult<Py<PyAny>> {
    if tenon_lang::rt::stack_low() {
        return tenon_lang::rt::on_new_stack(|| to_py(py, v, t));
    }
    Ok(match v {
        Value::Word(n) if signed(t) => (*n as i64).into_pyobject(py)?.into_any().unbind(),
        Value::Word(n) => n.into_pyobject(py)?.into_any().unbind(),
        Value::Float(x) => PyFloat::new(py, *x).into_any().unbind(),
        Value::Str(s) => PyString::new(py, s).into_any().unbind(),
        Value::Tuple(vs) => {
            let ts = t.and_then(Ty::positions);
            PyTuple::new(py, vs.iter().enumerate().map(|(i, x)| to_py(py, x, ts.and_then(|ts| ts.get(i)))).collect::<PyResult<Vec<_>>>()?)?.into_any().unbind()
        }
        Value::Sum(tag, carried) => {
            let tag = *tag;
            match (carried, t.and_then(Ty::opt_of)) {
                (None, Some(_)) => py.None(),
                (Some(x), Some(o)) => to_py(py, x, Some(o))?,
                _ => {
                    let ty = t.and_then(|t| t.carried(tag));
                    let value = carried.as_deref().map(|x| to_py(py, x, ty.as_ref())).transpose()?;
                    Py::new(py, Tagged { tag: tag.to_string(), value })?.into_any()
                }
            }
        }
        Value::Tag(tag, vs) => {
            let ty = t.and_then(|t| t.carried(*tag));
            let value = Some(to_py(py, &Value::Tuple(vs.clone()), ty.as_ref())?);
            Py::new(py, Tagged { tag: tag.to_string(), value })?.into_any()
        }
        Value::Obj(_) if let Some(l) = tenon_std::List::of_value(v) => PyList::new(py, l.iter().map(|x| to_py(py, x, t.and_then(|t| match t {
            Ty::Foreign(_, ts) => ts.first(),
            _ => None,
        }))).collect::<PyResult<Vec<_>>>()?)?.into_any().unbind(),
        Value::Obj(o) => Py::new(py, Foreign(ThreadBound::new(o.clone())))?.into_any(),
        Value::Fn(_) => Py::new(py, Function {})?.into_any(),
        Value::Nothing => py.None(),
    })
}

/// Whether a word of the type `t` is read as a signed number: one of a foreign type whose Rust type
/// is an integer with a sign, whose word holds the value sign-extended, or of a type not known.
fn signed(t: Option<&Ty>) -> bool {
    use std::any::TypeId;
    let Some(Ty::Foreign(e, _)) = t else { return true };
    let ids = [TypeId::of::<i8>(), TypeId::of::<i16>(), TypeId::of::<i32>(), TypeId::of::<i64>()];
    tenon_lang::installed().rust_type(*e).is_some_and(|r| ids.contains(&r.id))
}

fn compile(source: String) -> Result<(Compiled, Vec<String>), tenon_lang::Error> {
    install()?;
    let mut p = tenon_lang::Program::new();
    p.read(source)?;
    p.finish()
}

/// The output channel: the callable `output` or `sys.stderr` as it is at each write. The first error
/// the writing raises is kept in `failed`, since the run cannot stop for it.
fn channel(output: Option<Output>, failed: &Rc<RefCell<Option<PyErr>>>) -> Rc<dyn Fn(&str)> {
    let failed = failed.clone();
    Rc::new(move |text: &str| {
        Python::attach(|py| {
            let r = match &output {
                Some(Output(f)) => f.call1(py, (text,)).map(drop),
                None => py.import("sys").and_then(|s| s.getattr("stderr")).and_then(|e| e.call_method1("write", (text,))).map(drop),
            };
            if let Err(e) = r {
                failed.borrow_mut().get_or_insert(e);
            }
        })
    })
}

/// `r`, or the error writing to the output channel raised.
fn after<T>(r: PyResult<T>, failed: &Rc<RefCell<Option<PyErr>>>) -> PyResult<T> {
    match failed.borrow_mut().take() {
        Some(e) => Err(e),
        None => r,
    }
}

/// Program(source): `source` read and checked once (as the module `program`), run as often as
/// wanted; raises Error where reading or checking fails. Used only in the thread that made it.
#[pyclass(module = "tenon", frozen)]
pub struct Program(ThreadBound<Checked>);

struct Checked {
    compiled: Compiled,
    warnings: Vec<String>,
}

impl Checked {
    fn new(source: String) -> PyResult<Checked> {
        let (compiled, warnings) = compile(source).map_err(error)?;
        Ok(Checked { compiled, warnings })
    }

    fn run(&self, py: Python<'_>, max_depth: Option<u32>, output: Option<Output>) -> PyResult<Py<PyAny>> {
        let failed = Rc::default();
        let ran = after(tenon_lang::execute(&self.compiled, &options(max_depth, channel(output, &failed))).map_err(error), &failed)?;
        let ty = self.compiled.value_type();
        ran.value.map_or_else(|| Ok(py.None()), |v| to_py(py, &v, ty.as_ref()))
    }
}

impl Program {
    fn get(&self) -> PyResult<Rc<Checked>> {
        self.0.get("Program")
    }
}

#[pymethods]
impl Program {
    #[new]
    fn new(source: String) -> PyResult<Program> {
        Checked::new(source).map(|c| Program(ThreadBound::new(c)))
    }

    /// The warnings of reading and checking the source.
    #[getter]
    fn warnings(&self) -> PyResult<Vec<String>> {
        Ok(self.get()?.warnings.clone())
    }

    /// Runs the program once and gives its value, `None` where it gives none.
    ///
    /// max_depth: the largest number of nested calls, 2000 when None.
    /// output: called with each text the program writes (each line `print` writes, with its
    /// newline); when None, the text goes to `sys.stderr`.
    /// Raises Error where the run fails (`assert`, recursion depth, a library function).
    #[pyo3(signature = (max_depth = None, output = None))]
    fn run(&self, py: Python<'_>, max_depth: Option<u32>, output: Option<Output>) -> PyResult<Py<PyAny>> {
        self.get()?.run(py, max_depth, output)
    }

    /// The type of the program's value, as the language writes it (`"(num, [num])"`); None where it
    /// gives no value.
    #[getter]
    fn value_type(&self) -> PyResult<Option<String>> {
        let p = self.get()?;
        Ok(p.compiled.value_type().map(|t| p.compiled.shown_type(&t)))
    }
}

/// Lets programs import the module std.sys (files, standard input, arguments); `args` (a list of
/// str, empty when None) are the arguments of every program run after it.
///
/// The first call comes before the first program or session, else it raises Error; a later call
/// changes the arguments.
#[pyfunction]
#[pyo3(signature = (args = None))]
pub fn use_sys(args: Option<Vec<String>>) -> PyResult<()> {
    let mut sys = sys();
    if sys.is_none() && INSTALLED.get().is_some() {
        return Err(Error::new_err("use_sys comes before the first program or session: the libraries are installed"));
    }
    *sys = Some(args.unwrap_or_default());
    Ok(())
}

/// Reads, checks and runs `source` (the module `program`) and gives its value, `None` where it gives
/// none; the same as `Program(source).run(max_depth, output)`.
///
/// max_depth: the largest number of nested calls, 2000 when None.
/// output: called with each text the program writes; when None, the text goes to `sys.stderr`.
/// Raises Error where reading, checking or running fails. Warnings are dropped.
#[pyfunction]
#[pyo3(signature = (source, max_depth = None, output = None))]
pub fn run(py: Python<'_>, source: String, max_depth: Option<u32>, output: Option<Output>) -> PyResult<Py<PyAny>> {
    Checked::new(source)?.run(py, max_depth, output)
}

/// Reads and checks `source` without running it and gives its warnings; raises Error where reading
/// or checking fails.
#[pyfunction]
pub fn check(source: String) -> PyResult<Vec<String>> {
    compile(source).map(|(_, w)| w).map_err(error)
}

/// Session(): an interactive session, a program that grows an item at a time (`tenon repl`). Used
/// only in the thread that made it.
#[pyclass(module = "tenon", frozen)]
pub struct Session(ThreadBound<RefCell<Fed>>);

/// A session, and the warnings and the value as text of what it read last.
struct Fed {
    session: tenon_lang::Session,
    warnings: Vec<String>,
    shown: Option<String>,
}

impl Session {
    fn read<R>(&self, f: impl FnOnce(&Fed) -> R) -> PyResult<R> {
        let fed = self.0.get("Session")?;
        let fed = fed.try_borrow().map_err(|_| PyRuntimeError::new_err(RUNNING))?;
        Ok(f(&fed))
    }

    /// The value of the items `read` reads, their output going to `output`.
    fn feed_with(&self, py: Python<'_>, output: Option<Output>, read: impl FnOnce(&mut tenon_lang::Session) -> Result<tenon_lang::Reply, tenon_lang::Error>) -> PyResult<Py<PyAny>> {
        let fed = self.0.get("Session")?;
        let mut fed = fed.try_borrow_mut().map_err(|_| PyRuntimeError::new_err(RUNNING))?;
        let failed = Rc::default();
        fed.session.set_options(options(None, channel(output, &failed)));
        let r = read(&mut fed.session);
        after(fed.reply(py, r), &failed)
    }
}

const RUNNING: &str = "the session is running an item, whose output cannot use it";

impl Fed {
    fn reply(&mut self, py: Python<'_>, r: Result<tenon_lang::Reply, tenon_lang::Error>) -> PyResult<Py<PyAny>> {
        self.warnings.clear();
        self.shown = None;
        let r = r.map_err(error)?;
        self.warnings = r.warnings;
        self.shown = r.shown;
        r.value.map_or_else(|| Ok(py.None()), |v| to_py(py, &v, r.ty.as_ref()))
    }
}

#[pymethods]
impl Session {
    #[new]
    fn new() -> PyResult<Session> {
        install().map_err(error)?;
        let session = tenon_lang::Session::new(libs()).map_err(error)?;
        Ok(Session(ThreadBound::new(RefCell::new(Fed { session, warnings: Vec::new(), shown: None }))))
    }

    /// The warnings of the last `feed` or `load`; empty after an error.
    #[getter]
    fn warnings(&self) -> PyResult<Vec<String>> {
        self.read(|f| f.warnings.clone())
    }

    /// The value of the last `feed` or `load` as its type's `show` writes it (text quoted, a
    /// function value its type); None where it gave no value or failed.
    #[getter]
    fn shown(&self) -> PyResult<Option<String>> {
        self.read(|f| f.shown.clone())
    }

    /// Reads, checks and runs the items of `text` as the next item and gives the value its statement
    /// gives; definitions, imports and assignments give None.
    ///
    /// output: called with each text the item writes; when None, the text goes to `sys.stderr`.
    /// Raises Error, and the session goes back to before this item, where it fails.
    #[pyo3(signature = (text, output = None))]
    fn feed(&self, py: Python<'_>, text: String, output: Option<Output>) -> PyResult<Py<PyAny>> {
        self.feed_with(py, output, |s| s.feed(text))
    }

    /// Reads the module `module` as `(import MODULE)`, again where it was read before (`:load`);
    /// `output` as for `feed`.
    #[pyo3(signature = (module, output = None))]
    fn load(&self, py: Python<'_>, module: &str, output: Option<Output>) -> PyResult<Py<PyAny>> {
        self.feed_with(py, output, |s| s.load(module))
    }

    /// The type of the expression `expr`, as the language writes it (`:t`).
    fn type_of(&self, expr: &str) -> PyResult<String> {
        self.read(|f| f.session.type_of(expr.to_string()))?.map_err(error)
    }

    /// What the name `name` is, each of its meanings: a function's module, comment, signature and
    /// definition; a variable's type and value; a type, trait or module's comment and source (`:i`).
    fn info(&self, name: &str) -> PyResult<String> {
        self.read(|f| f.session.info(name))?.map_err(error)
    }

    /// The functions, types, traits and variables of the module `module`, the session's own module
    /// where None (`:browse`).
    #[pyo3(signature = (module = None))]
    fn browse(&self, module: Option<&str>) -> PyResult<String> {
        self.read(|f| f.session.browse(module))?.map_err(error)
    }

    /// The program so far, an item a line (`:show`).
    fn show(&self) -> PyResult<String> {
        self.read(|f| f.session.show())
    }

    /// The items read successfully, as `:save` writes them.
    #[getter]
    fn history(&self) -> PyResult<String> {
        self.read(|f| f.session.history().into())
    }

    /// The names visible to the program that start with `prefix`, fields (`.FIELD`) too, sorted.
    fn complete(&self, prefix: &str) -> PyResult<Vec<String>> {
        self.read(|f| f.session.complete(prefix))
    }
}

/// A value of a foreign type a library registers (std's `dict` among them): `str` is its `show`,
/// `==` its `eq`. Not hashable; used only in the thread that made it.
#[pyclass(module = "tenon", frozen)]
pub struct Foreign(ThreadBound<Obj>);

impl Foreign {
    fn get(&self) -> PyResult<Rc<Obj>> {
        self.0.get("Foreign")
    }
}

#[pymethods]
impl Foreign {
    /// The name of its type.
    #[getter]
    fn type_name(&self) -> PyResult<&'static str> {
        Ok(self.get()?.type_name())
    }

    fn __str__(&self) -> PyResult<String> {
        Ok(self.get()?.show())
    }

    fn __repr__(&self) -> PyResult<String> {
        let obj = self.get()?;
        Ok(format!("<{} {}>", obj.type_name(), obj.show()))
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let obj = self.get()?;
        other.cast::<Foreign>().map_or(Ok(false), |o| Ok(obj.same(&*o.get().get()?)))
    }
}

/// A function value, which Python cannot call.
#[pyclass(module = "tenon", frozen)]
pub struct Function {}

#[pymethods]
impl Function {
    fn __repr__(&self) -> &'static str {
        "<tenon function>"
    }
}

/// Tagged(tag, value=None): a value of a sum type other than `X?`, its tag and the value it carries
/// (None for a tag with no value); `==` compares both. Not hashable.
#[pyclass(module = "tenon", frozen)]
pub struct Tagged {
    /// The tag's name.
    #[pyo3(get)]
    tag: String,
    /// The value the tag carries, None where it carries none.
    #[pyo3(get)]
    value: Option<Py<PyAny>>,
}

#[pymethods]
impl Tagged {
    #[new]
    #[pyo3(signature = (tag, value = None))]
    fn new(tag: String, value: Option<Py<PyAny>>) -> Tagged {
        Tagged { tag, value }
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(match &self.value {
            None => format!("Tagged({:?})", self.tag),
            Some(v) => format!("Tagged({:?}, {})", self.tag, v.bind(py).repr()?),
        })
    }

    fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(o) = other.cast::<Tagged>() else { return Ok(false) };
        let o = o.get();
        Ok(self.tag == o.tag
            && match (&self.value, &o.value) {
                (None, None) => true,
                (Some(a), Some(b)) => a.bind(py).eq(b.bind(py))?,
                _ => false,
            })
    }
}
