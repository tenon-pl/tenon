//! `tenonc FILE.tn [-o OUT.rs] [--ir] [--main]`: the Rust module of a program (`tenon_rust::compile`),
//! to stdout or `OUT.rs`; `--ir` writes its IR instead, `--main` a crate's `main.rs` that runs it.
//! `tenonc build FILE.tn [-o DIR] [--debug]`: the crate of the program in `DIR` (default `./NAME`,
//! `NAME` the file's name without `.tn`), built by `cargo rustc --release` (`--debug` without
//! `--release`); the path of its executable to stdout. The program uses std and the sources of
//! libraries it imports (files with `(crate ...)` or `(rust ...)`), each declared by its source.
//! `tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]`: the crate `NAME` (default
//! `tenon`) in `DIR` (default `./NAME`), built the same way: `tenon` with std and the libraries
//! the files are or import installed, their code registered by `tenon_rust::registration`.
//! `tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]`: the same libraries in the Python
//! module `NAME` (default `tenon`; `tenon_py::init`), a crate in `DIR` built by `cargo rustc`;
//! the module file, copied into `DIR` under the name Python imports, to stdout.
//! A build's compiler errors in a call of a library's Rust function are written as the `extern`
//! item it does not fit and why (`tenon_rust::diagnose`).

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tenon_lang::Error;
use tenon_lang::shell::{note, put};
use tenon_rust::cargo::plain_path;

const USAGE: &str = "usage: tenonc FILE.tn [-o OUT.rs] [--ir] [--main]\n       tenonc build FILE.tn [-o DIR] [--debug]\n       tenonc tenon FILE.tn ... [--name NAME] [-o DIR] [--debug]\n       tenonc python FILE.tn ... [--name NAME] [-o DIR] [--debug]";

#[derive(PartialEq)]
enum Command {
    Module,
    Build,
    Tenon,
    Python,
}

fn main() -> ExitCode {
    let mut args = tenon_lang::shell::args();
    let command = match args.first().map(String::as_str) {
        Some("build") => Command::Build,
        Some("tenon") => Command::Tenon,
        Some("python") => Command::Python,
        _ => Command::Module,
    };
    if command != Command::Module {
        args.remove(0);
    }
    let (mut files, mut out, mut ir, mut main, mut debug) = (Vec::new(), None, false, false, false);
    let mut name = String::from("tenon");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" if let Some(o) = it.next() => out = Some(o.clone()),
            "--name" if matches!(command, Command::Tenon | Command::Python)
                && let Some(n) = it.next() => name = n.clone(),
            "--ir" if command == Command::Module => ir = true,
            "--main" if command == Command::Module => main = true,
            "--debug" if command != Command::Module => debug = true,
            f if !f.starts_with('-') && (files.is_empty() || matches!(command, Command::Tenon | Command::Python)) => files.push(f.to_string()),
            _ => {
                note(format_args!("{USAGE}\n"));
                return ExitCode::from(2);
            }
        }
    }
    let Some(file) = files.first().cloned() else {
        note(format_args!("{USAGE}\n"));
        return ExitCode::from(2);
    };
    let built = match command {
        Command::Build => Some(build_crate(Path::new(&file), out.as_deref(), !debug)),
        Command::Tenon => Some(tenon_crate(&files, &name, out.as_deref(), !debug)),
        Command::Python => Some(python_crate(&files, &name, out.as_deref(), !debug)),
        Command::Module => None,
    };
    if let Some(built) = built {
        return match built {
            Ok(exe) => put(&format!("{}\n", exe.display())),
            Err(e) => {
                note(format_args!("{}\n", e.report()));
                ExitCode::from(1)
            }
        };
    }
    match run(&file, ir, main) {
        Ok(text) => match out {
            Some(o) => match std::fs::write(&o, text) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    note(format_args!("cannot write {o}: {}\n", e.kind()));
                    ExitCode::from(1)
                }
            },
            None => put(&text),
        },
        Err(e) => {
            note(format_args!("{}\n", e.report()));
            ExitCode::from(1)
        }
    }
}

/// The program in the file `file` read and checked, with std and the libraries whose sources it
/// imports installed, and the file's name without `.tn`.
fn read(file: &str) -> Result<(tenon_lang::Compiled, String), Error> {
    let path = Path::new(file);
    let mut libs = vec![tenon_std::library(), tenon_std::sys::library()];
    libs.extend(tenon_rust::file_libraries(path)?);
    tenon_lang::install(libs)?;
    let text = std::fs::read_to_string(path).map_err(|e| Error::new(format!("cannot read {file}: {}", e.kind())))?;
    let (c, _) = tenon_rust::read_file_program(path, tenon_lang::Text::from(text).named(file))?;
    let name = path.file_name().map(|n| {
        let n = n.to_string_lossy();
        n.strip_suffix(".tn").unwrap_or(&n).to_string()
    }).unwrap_or_default();
    Ok((c, name))
}

fn run(file: &str, ir: bool, main: bool) -> Result<String, Error> {
    let (c, _) = read(file)?;
    if ir {
        let p = tenon_lang::ir::compile(&c)?;
        return Ok(tenon_lang::ir::dump(&p));
    }
    let module = tenon_rust::compile(&c)?;
    Ok(match main {
        true => tenon_rust::main_source(&module),
        false => module,
    })
}

/// Writes the crate of the program in `file` to `out` (default `./NAME`) and builds it; gives the
/// path of its executable.
fn build_crate(file: &Path, out: Option<&str>, release: bool) -> Result<PathBuf, Error> {
    let (c, name) = read(&file.to_string_lossy())?;
    check_package(&name, &file.to_string_lossy())?;
    let module = tenon_rust::compile(&c)?;
    cargo_build(&name, out, &Kind::Bin(tenon_rust::main_source(&module)), release)
}

/// Checks that Cargo takes `name`, which `said` gives, as a package's name.
fn check_package(name: &str, said: &str) -> Result<(), Error> {
    let starts = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    match starts && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        true => Ok(()),
        false => Err(Error::new(format!("{said}: a package's name is ASCII letters, digits, - and _, starting with a letter or _"))),
    }
}

/// Writes the crate `name`, `tenon` with the libraries the files `files` are or import, to `out`
/// (default `./NAME`) and builds it; gives the path of its executable.
fn tenon_crate(files: &[String], name: &str, out: Option<&str>, release: bool) -> Result<PathBuf, Error> {
    check_package(name, &format!("--name {name}"))?;
    let (items, libs) = registered(files, true)?;
    let main = format!(
        "#![allow({})]\n\n{items}fn main() -> std::process::ExitCode {{\n    tenon_lang::shell::main(vec![{libs}], &tenon_lang::shell::args())\n}}\n",
        tenon_rust::ALLOW
    );
    cargo_build(name, out, &Kind::Bin(main), release)
}

/// Writes the crate `name`, the Python module `name` with the libraries the files `files` are or
/// import, to `out` (default `./NAME`) and builds it; gives the path of the module file, copied
/// into `out`.
fn python_crate(files: &[String], name: &str, out: Option<&str>, release: bool) -> Result<PathBuf, Error> {
    let ident = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ident {
        return Err(Error::new(format!("--name {name}: a Python module's name is ASCII letters, digits and _, not starting with a digit")));
    }
    let (items, libs) = registered(files, false)?;
    let sources: Vec<_> = files.iter().map(|f| Path::new(f).file_name().map_or_else(|| f.clone(), |n| n.to_string_lossy().into_owned())).collect();
    let lib = format!(
        "#![allow({})]\n\n{items}fn libraries() -> Vec<tenon_lang::Library> {{\n    vec![{libs}]\n}}\n\n/// Checks and runs Tenon programs (https://github.com/tenon-pl/tenon), with std and the libraries of {}.\n///\n/// run(source) reads, checks and runs a program and gives its value; check(source) gives its\n/// warnings; Program reads and checks once to run many times; Session is an interactive session.\n/// Errors are {name}.Error. Programs import the module std.sys after use_sys().\n#[pyo3::pymodule]\n#[pyo3(name = \"{name}\")]\nmod py_module {{\n    #[pymodule_export]\n    use tenon_py::{{Error, Foreign, Function, Program, Session, Tagged, check, run, use_sys}};\n\n    #[pymodule_init]\n    fn init(_m: &pyo3::Bound<'_, pyo3::types::PyModule>) -> pyo3::PyResult<()> {{\n        tenon_py::init(super::libraries);\n        Ok(())\n    }}\n}}\n",
        tenon_rust::ALLOW,
        sources.join(", ")
    );
    cargo_build(name, out, &Kind::Python(lib), release)
}

/// The registration of the libraries the files `files` are or import, installed here: its items
/// (`library_K()` per library, `K` from 0) and the expression of every library to install, std first, then `sys` where asked for.
fn registered(files: &[String], sys: bool) -> Result<(String, String), Error> {
    let paths: Vec<&Path> = files.iter().map(Path::new).collect();
    let found = tenon_lang::library_files(&paths)?;
    if found.is_empty() {
        return Err(Error::new(format!("{} declare and import no library source (a file with (crate ...) or (rust ...))", files.join(" "))));
    }
    let texts: Vec<String> = found.iter().map(|f| f.text.replace("\r\n", "\n")).collect();
    let mut libs = vec![tenon_std::library()];
    let mut calls = vec!["tenon_std::library()".to_string()];
    if sys {
        libs.push(tenon_std::sys::library());
        calls.push("tenon_std::sys::library()".into());
    }
    for (f, text) in found.iter().zip(&texts) {
        let module: &'static str = f.module.clone().leak();
        let mut lib = tenon_lang::Library::declared(module);
        lib.source_file(module, &f.path, text.clone().leak());
        libs.push(lib);
    }
    tenon_lang::install(libs)?;
    let sources: Vec<tenon_rust::Source> = found.iter().zip(&texts).map(|(f, text)| tenon_rust::Source { module: &f.module, file: &f.path, text }).collect();
    let items = tenon_rust::registration(&sources)?;
    calls.extend((0..found.len()).map(|k| format!("library_{k}()")));
    Ok((items, calls.join(", ")))
}

/// What a crate builds: an executable from its `main.rs`, or a Python module from its `lib.rs`.
enum Kind {
    Bin(String),
    Python(String),
}

/// Writes the crate `name` of the kind `kind` to `out` (default `./NAME`) and builds it; gives the
/// path of its executable, or of its Python module copied into `out`.
fn cargo_build(name: &str, out: Option<&str>, kind: &Kind, release: bool) -> Result<PathBuf, Error> {
    let dir = PathBuf::from(out.unwrap_or(name));
    std::fs::create_dir_all(dir.join("src")).map_err(|e| Error::new(format!("cannot make {}: {}", dir.join("src").display(), e.kind())))?;
    let manifest = manifest(name, &tenon_lang::installed().crates(), kind)?;
    write(&dir.join("Cargo.toml"), &manifest)?;
    match kind {
        Kind::Bin(main) => write(&dir.join("src").join("main.rs"), main)?,
        Kind::Python(lib) => {
            write(&dir.join("src").join("lib.rs"), lib)?;
            write(&dir.join("build.rs"), "fn main() {\n    pyo3_build_config::add_extension_module_link_args();\n}\n")?;
            let project = format!(
                "[build-system]\nrequires = [\"maturin>=1.8,<2\"]\nbuild-backend = \"maturin\"\n\n[project]\nname = \"{name}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.8\"\n\n[tool.maturin]\nmodule-name = \"{name}\"\n"
            );
            write(&dir.join("pyproject.toml"), &project)?;
        }
    }
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = std::process::Command::new(&cargo);
    cmd.args(["rustc", "--message-format=json"]).current_dir(&dir).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    if release {
        cmd.arg("--release");
    }
    // `diagnose` reads whole types, which rustc cuts to the width of its messages.
    cmd.args(["--", "--diagnostic-width=4000"]);
    let mut child = cmd.spawn().map_err(|e| Error::new(format!("cannot run {cargo}: {}", e.kind())))?;
    // Cargo's count of the compiler's errors is not the count of those written below.
    let progress = child.stderr.take().map(|err| {
        std::thread::spawn(move || {
            for line in std::io::BufRead::lines(std::io::BufReader::new(err)).map_while(Result::ok) {
                if !line.starts_with("error: could not compile") {
                    note(format_args!("{line}\n"));
                }
            }
        })
    });
    let built = child.wait_with_output().map_err(|e| Error::new(format!("cannot run {cargo}: {}", e.kind())))?;
    if let Some(p) = progress {
        let _ = p.join();
    }
    let (src, text) = match kind {
        Kind::Bin(main) => ("main.rs", main),
        Kind::Python(lib) => ("lib.rs", lib),
    };
    let (messages, errors) = tenon_rust::diagnose::diagnose(&String::from_utf8_lossy(&built.stdout), &dir.join("src").join(src), text);
    note(format_args!("{messages}"));
    if !built.status.success() {
        return Err(Error::new(match errors {
            0 => format!("cargo build of {} failed", dir.display()),
            n => format!("cargo build of {} failed: {n} error{}", dir.display(), if n == 1 { "" } else { "s" }),
        }));
    }
    let target = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(t) => dir.join(t),
        None => dir.join("target"),
    };
    let built = target.join(if release { "release" } else { "debug" });
    let made = match kind {
        Kind::Bin(_) => built.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
        Kind::Python(_) => {
            let lib = built.join(format!("{}{name}{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX));
            let module = dir.join(if cfg!(windows) { format!("{name}.pyd") } else { format!("{name}.abi3.so") });
            std::fs::copy(&lib, &module).map_err(|e| Error::new(format!("cannot copy {} to {}: {}", lib.display(), module.display(), e.kind())))?;
            module
        }
    };
    Ok(std::fs::canonicalize(&made).map(|p| plain_path(&p)).unwrap_or(made))
}

fn write(path: &Path, text: &str) -> Result<(), Error> {
    std::fs::write(path, text).map_err(|e| Error::new(format!("cannot write {}: {}", path.display(), e.kind())))
}

/// The `Cargo.toml` of the crate `name` of the kind `kind`: `tenon-lang`, `tenon-std` (and for a Python module
/// `tenon-py`) from the tree this `tenonc` was built from, or of its version from crates.io, and the
/// packages the libraries' `(crate ...)` items name.
fn manifest(name: &str, crates: &[tenon_lang::Crate], kind: &Kind) -> Result<String, Error> {
    let tree = tenon_rust::cargo::source_tree(Path::new(env!("CARGO_MANIFEST_DIR")));
    let python = matches!(kind, Kind::Python(_));
    let mut deps = tenon_rust::cargo::tenon_dependencies(tree.as_deref(), env!("CARGO_PKG_VERSION"), python);
    let mut written: Vec<&tenon_lang::Crate> = Vec::new();
    for c in crates {
        if let Some(w) = written.iter().find(|w| w.name == c.name) {
            if (tenon_lang::Crate { module: w.module, ..c.clone() }) != **w {
                return Err(Error::new(format!("crate \"{}\" is declared differently by {} and {}", c.name, w.module, c.module)));
            }
            continue;
        }
        written.push(c);
        deps += &tenon_rust::cargo::dependency(c).map_err(Error::new)?;
        deps.push('\n');
    }
    let mut lib = String::new();
    if python {
        deps += "pyo3 = { version = \"0.29\", features = [\"abi3-py38\"] }\n";
        lib = format!("[lib]\nname = \"{name}\"\ncrate-type = [\"cdylib\"]\n\n[build-dependencies]\npyo3-build-config = \"0.29\"\n\n");
    }
    Ok(format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n{lib}[dependencies]\n{deps}\n[profile.release]\nlto = \"thin\"\n\n[workspace]\n"))
}
