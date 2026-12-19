//! The Rust of the module `std.sys`, a library of its own (`library`), which a host adds where its
//! programs may use files, standard input and arguments.

use super::{List, sys};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::Arc;
use tenon_lang::{Cx, Error, Library, RunStep, Step, Value};

/// The library's name and its one module's.
const NAME: &str = "std.sys";

/// The module `std.sys` as a library, which a host installs after `tenon_std::library`.
pub fn library() -> Library {
    let mut l = Library::new(NAME);
    l.source(NAME, include_str!("sys.tn"), super::SYS.1);
    l.typed("std.sys.read_with", named!(sys::read_with::<Value, RunStep<Arc<str>, Value>, RunStep<Arc<str>, Value>>));
    l.typed("std.sys.write_with", named!(sys::write_with::<Value, RunStep<i64, Value>, RunStep<Arc<str>, Value>>));
    l.typed("std.sys.append_with", named!(sys::append_with::<Value, RunStep<i64, Value>, RunStep<Arc<str>, Value>>));
    l.typed("std.sys.stdin_with", named!(sys::stdin_with::<Value, RunStep<Arc<str>, Value>, RunStep<Arc<str>, Value>>));
    l.typed("std.sys.args", named!(sys::args));
    l.typed("std.sys.fail_with", named!(sys::fail_with::<Value>));
    l
}

pub fn read_with<R, S: Step<Arc<str>, R>, F: Step<Arc<str>, R>>(cx: &Cx, ok: &S, err: &F, path: &str) -> Result<R, Error> {
    given(cx, ok, err, content(std::fs::read(path)).map_err(|e| at_path("read", path, &e)))
}

pub fn write_with<R, S: Step<i64, R>, F: Step<Arc<str>, R>>(cx: &Cx, ok: &S, err: &F, path: &str, s: &str) -> Result<R, Error> {
    let written = std::fs::write(path, s).map(|()| s.len() as i64);
    given(cx, ok, err, written.map_err(|e| at_path("write", path, &e)))
}

pub fn append_with<R, S: Step<i64, R>, F: Step<Arc<str>, R>>(cx: &Cx, ok: &S, err: &F, path: &str, s: &str) -> Result<R, Error> {
    let file = std::fs::OpenOptions::new().append(true).create(true).open(path);
    let added = file.and_then(|mut f| f.write_all(s.as_bytes())).map(|()| s.len() as i64);
    given(cx, ok, err, added.map_err(|e| at_path("append to", path, &e)))
}

pub fn stdin_with<R, S: Step<Arc<str>, R>, F: Step<Arc<str>, R>>(cx: &Cx, ok: &S, err: &F, name: &str) -> Result<R, Error> {
    let mut bytes = Vec::new();
    let read = std::io::stdin().read_to_end(&mut bytes).map(|_| bytes);
    given(cx, ok, err, content(read).map_err(|e| format!("cannot read {name}: {}", reason(&e)).into()))
}

pub fn args(cx: &Cx) -> List<Arc<str>> {
    cx.args().iter().map(|a| Arc::from(&**a)).collect()
}

pub fn fail_with<R>(msg: &str) -> Result<R, Error> {
    Err(Error::new(msg))
}

fn given<T, R>(cx: &Cx, ok: &impl Step<T, R>, err: &impl Step<Arc<str>, R>, r: Result<T, Arc<str>>) -> Result<R, Error> {
    match r {
        Ok(v) => ok.call(cx, v),
        Err(e) => err.call(cx, e),
    }
}

/// The text of the bytes read, an error of the kind `InvalidData` where they are no UTF-8.
fn content(read: std::io::Result<Vec<u8>>) -> std::io::Result<Arc<str>> {
    String::from_utf8(read?).map(Arc::from).map_err(|_| ErrorKind::InvalidData.into())
}

/// Windows gives a directory opened as a file the error of a permission.
fn at_path(what: &str, path: &str, e: &std::io::Error) -> Arc<str> {
    let reason = match Path::new(path).is_dir() {
        true => "is a directory".into(),
        false => reason(e),
    };
    format!("cannot {what} {path}: {reason}").into()
}

/// The common reasons in words that are the same on every platform, any other as the system says it.
fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => "not found".into(),
        ErrorKind::PermissionDenied => "permission denied".into(),
        ErrorKind::IsADirectory => "is a directory".into(),
        ErrorKind::InvalidData => "not UTF-8".into(),
        _ => e.to_string(),
    }
}
