//! The Rust of the module `std.sys`, a library of its own (`library`), which a host adds where its
//! programs may use files, standard input and arguments.

use super::{List, sys};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::Arc;
use tenon_lang::{Cx, Library};

/// The library's name and its one module's.
const NAME: &str = "std.sys";

/// The module `std.sys` as a library, which a host installs after `tenon_std::library`.
pub fn library() -> Library {
    let mut l = Library::new(NAME);
    l.source(NAME, include_str!("sys.tn"), super::SYS.1);
    l.typed("std.sys.read", named!(sys::read));
    l.typed("std.sys.write", named!(sys::write));
    l.typed("std.sys.append", named!(sys::append));
    l.typed("std.sys.stdin", named!(sys::stdin));
    l.typed("std.sys.args", named!(sys::args));
    l
}

pub fn read(path: &str) -> Result<Arc<str>, Arc<str>> {
    content(std::fs::read(path)).map_err(|e| at_path("read", path, &e))
}

pub fn write(path: &str, s: &str) -> Result<i64, Arc<str>> {
    std::fs::write(path, s).map(|()| s.len() as i64).map_err(|e| at_path("write", path, &e))
}

pub fn append(path: &str, s: &str) -> Result<i64, Arc<str>> {
    let file = std::fs::OpenOptions::new().append(true).create(true).open(path);
    let added = file.and_then(|mut f| f.write_all(s.as_bytes())).map(|()| s.len() as i64);
    added.map_err(|e| at_path("append to", path, &e))
}

pub fn stdin() -> Result<Arc<str>, Arc<str>> {
    let mut bytes = Vec::new();
    let read = std::io::stdin().read_to_end(&mut bytes).map(|_| bytes);
    content(read).map_err(|e| format!("cannot read stdin: {}", reason(&e)).into())
}

pub fn args(cx: &Cx) -> List<Arc<str>> {
    cx.args().iter().map(|a| Arc::from(&**a)).collect()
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
