//! Python bindings of Tenon (`docs/python.md`): the module `tenon` with std alone, and
//! `module`, which fills a host's own Python module with its libraries installed.

#![forbid(unsafe_code)]

mod bound;

use bound::ThreadBound;
use pyo3::exceptions::{PyException, PyImportError, PyRuntimeError};
use pyo3::prelude::*;
use pyo3::types::{PyFloat, PyList, PyString, PyTuple};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, OnceLock};
use tenon_lang::{Compiled, Library, Obj, Options, Ty, Value};

pyo3::create_exception!(tenon, Error, PyException, "An error of reading, checking or running a program.");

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

/// Adds the classes and functions of the binding to `m`, with the libraries `libs` gives installed
/// (`tenon_lang::install`), std among them where programs use it; a process holds one set of
/// libraries.
pub fn module(m: &Bound<'_, PyModule>, libs: fn() -> Vec<Library>) -> PyResult<()> {
    LIBS.get_or_init(|| libs);
    install().map_err(|e| PyImportError::new_err(e.report()))?;
    names(m)
}

/// `module` with the function `use_sys`, which adds the library `tenon_std::sys::library()`: the first
/// program or session installs the libraries, not the import of the module.
pub fn module_with_sys(m: &Bound<'_, PyModule>, libs: fn() -> Vec<Library>) -> PyResult<()> {
    LIBS.get_or_init(|| libs);
    m.add_function(wrap_pyfunction!(use_sys, m)?)?;
    names(m)
}

fn names(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("Error", m.py().get_type::<Error>())?;
    m.add_class::<Program>()?;
    m.add_class::<Session>()?;
    m.add_class::<Foreign>()?;
    m.add_class::<Function>()?;
    m.add_class::<Tagged>()?;
    m.add_function(wrap_pyfunction!(run, m)?)?;
    m.add_function(wrap_pyfunction!(check, m)?)?;
    Ok(())
}

#[cfg(feature = "module")]
#[pymodule]
#[pyo3(name = "tenon")]
fn tenon_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    module_with_sys(m, || vec![tenon_std::library()])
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
fn channel(output: Option<Py<PyAny>>, failed: &Rc<RefCell<Option<PyErr>>>) -> Rc<dyn Fn(&str)> {
    let failed = failed.clone();
    Rc::new(move |text: &str| {
        Python::attach(|py| {
            let r = match &output {
                Some(f) => f.call1(py, (text,)).map(drop),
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

/// A program read and checked once, run as often as wanted.
#[pyclass(module = "tenon", frozen)]
struct Program(ThreadBound<Checked>);

struct Checked {
    compiled: Compiled,
    warnings: Vec<String>,
}

impl Checked {
    fn new(source: String) -> PyResult<Checked> {
        let (compiled, warnings) = compile(source).map_err(error)?;
        Ok(Checked { compiled, warnings })
    }

    fn run(&self, py: Python<'_>, max_depth: Option<u32>, output: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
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

    #[getter]
    fn warnings(&self) -> PyResult<Vec<String>> {
        Ok(self.get()?.warnings.clone())
    }

    /// Runs the program, its output (each line `print` writes, with its newline) going to the
    /// callable `output`, else to `sys.stderr`; gives its value, `None` where it gives none.
    #[pyo3(signature = (max_depth = None, output = None))]
    fn run(&self, py: Python<'_>, max_depth: Option<u32>, output: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
        self.get()?.run(py, max_depth, output)
    }

    /// The type of the program's value, as the language writes it.
    #[getter]
    fn value_type(&self) -> PyResult<Option<String>> {
        let p = self.get()?;
        Ok(p.compiled.value_type().map(|t| p.compiled.shown_type(&t)))
    }
}

/// Lets programs import `sys` (files, standard input, arguments), from the first program or session
/// on, which it comes before; `args` are the arguments of every program run after it.
#[pyfunction]
#[pyo3(signature = (args = None))]
fn use_sys(args: Option<Vec<String>>) -> PyResult<()> {
    let mut sys = sys();
    if sys.is_none() && INSTALLED.get().is_some() {
        return Err(Error::new_err("use_sys comes before the first program or session: the libraries are installed"));
    }
    *sys = Some(args.unwrap_or_default());
    Ok(())
}

/// Reads, checks and runs `source`; gives its value.
#[pyfunction]
#[pyo3(signature = (source, max_depth = None, output = None))]
fn run(py: Python<'_>, source: String, max_depth: Option<u32>, output: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
    Checked::new(source)?.run(py, max_depth, output)
}

/// Reads and checks `source`; gives its warnings.
#[pyfunction]
fn check(source: String) -> PyResult<Vec<String>> {
    compile(source).map(|(_, w)| w).map_err(error)
}

/// An interactive session: a program that grows an item at a time (`tenon repl`).
#[pyclass(module = "tenon", frozen)]
struct Session(ThreadBound<RefCell<Fed>>);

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
    fn feed_with(&self, py: Python<'_>, output: Option<Py<PyAny>>, read: impl FnOnce(&mut tenon_lang::Session) -> Result<tenon_lang::Reply, tenon_lang::Error>) -> PyResult<Py<PyAny>> {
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

    #[getter]
    fn warnings(&self) -> PyResult<Vec<String>> {
        self.read(|f| f.warnings.clone())
    }

    #[getter]
    fn shown(&self) -> PyResult<Option<String>> {
        self.read(|f| f.shown.clone())
    }

    /// Reads, checks and runs the items of `text`; gives the value its statements gave.
    #[pyo3(signature = (text, output = None))]
    fn feed(&self, py: Python<'_>, text: String, output: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
        self.feed_with(py, output, |s| s.feed(text))
    }

    /// Reads the module `module` as `(import MODULE)`, again where it was read before.
    #[pyo3(signature = (module, output = None))]
    fn load(&self, py: Python<'_>, module: &str, output: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
        self.feed_with(py, output, |s| s.load(module))
    }

    fn type_of(&self, expr: &str) -> PyResult<String> {
        self.read(|f| f.session.type_of(expr.to_string()))?.map_err(error)
    }

    fn info(&self, name: &str) -> PyResult<String> {
        self.read(|f| f.session.info(name))?.map_err(error)
    }

    #[pyo3(signature = (module = None))]
    fn browse(&self, module: Option<&str>) -> PyResult<String> {
        self.read(|f| f.session.browse(module))?.map_err(error)
    }

    fn show(&self) -> PyResult<String> {
        self.read(|f| f.session.show())
    }

    #[getter]
    fn history(&self) -> PyResult<String> {
        self.read(|f| f.session.history().into())
    }

    fn complete(&self, prefix: &str) -> PyResult<Vec<String>> {
        self.read(|f| f.session.complete(prefix))
    }
}

/// A value of a foreign type a library registers, printed by its `show`, compared by its `eq`.
#[pyclass(module = "tenon", frozen)]
struct Foreign(ThreadBound<Obj>);

impl Foreign {
    fn get(&self) -> PyResult<Rc<Obj>> {
        self.0.get("Foreign")
    }
}

#[pymethods]
impl Foreign {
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
struct Function {}

#[pymethods]
impl Function {
    fn __repr__(&self) -> &'static str {
        "<tenon function>"
    }
}

/// A value of a sum other than the `@rust Option` alias: its tag and the value it carries.
#[pyclass(module = "tenon", frozen)]
struct Tagged {
    #[pyo3(get)]
    tag: String,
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
