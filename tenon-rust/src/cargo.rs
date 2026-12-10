//! The pieces of the `Cargo.toml` that `tenonc` writes for a generated crate.

use std::path::{Path, PathBuf};
use tenon_lang::{Crate, GitRef};

/// The `[dependencies]` line of the package a `(crate ...)` item names, its `@path` made absolute.
pub fn dependency(c: &Crate) -> Result<String, String> {
    let mut fields = Vec::new();
    if let Some(p) = &c.path {
        let p = std::fs::canonicalize(p).map(|p| plain_path(&p)).map_err(|e| format!("crate \"{}\" of {}: @path {}: {}", c.name, c.module, p.display(), e.kind()))?;
        fields.push(format!("path = {}", toml_string(&p.to_string_lossy())));
    }
    if let Some(g) = &c.git {
        fields.push(format!("git = {}", toml_string(&g.url)));
        match &g.reference {
            Some(GitRef::Branch(b)) => fields.push(format!("branch = {}", toml_string(b))),
            Some(GitRef::Tag(t)) => fields.push(format!("tag = {}", toml_string(t))),
            Some(GitRef::Rev(r)) => fields.push(format!("rev = {}", toml_string(r))),
            None => {}
        }
    }
    if let Some(v) = &c.version {
        fields.push(format!("version = {}", toml_string(v)));
    }
    if !c.features.is_empty() {
        let features: Vec<String> = c.features.iter().map(|f| toml_string(f)).collect();
        fields.push(format!("features = [{}]", features.join(", ")));
    }
    if !c.default_features {
        fields.push("default-features = false".into());
    }
    Ok(format!("{} = {{ {} }}", toml_string(&c.name), fields.join(", ")))
}

/// A TOML basic string of `s`.
pub fn toml_string(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            c if c.is_control() => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `p` without Windows' `\\?\` prefix, which `canonicalize` gives and Cargo does not read.
pub fn plain_path(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}
