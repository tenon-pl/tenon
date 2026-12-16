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

/// The source tree of Tenon holding the package whose directory is `package` (as `tenonc`'s
/// `CARGO_MANIFEST_DIR`), where it is built in one: the directory above, holding `tenon-lang` and
/// `tenon-std`. None for a package unpacked from a registry.
pub fn source_tree(package: &Path) -> Option<PathBuf> {
    let root = std::fs::canonicalize(package.join("..")).ok().map(|p| plain_path(&p))?;
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    (manifest.contains("name = \"tenon-lang\"") && root.join("tenon-std").join("Cargo.toml").is_file()).then_some(root)
}

/// The `[dependencies]` lines of `tenon-lang`, `tenon-std` and, where `python`, `tenon-py`: by
/// path in the source tree `tree`, else exactly `version` from crates.io, since generated code
/// calls the API of the version that wrote it.
pub fn tenon_dependencies(tree: Option<&Path>, version: &str, python: bool) -> String {
    let crates: &[(&str, Option<&str>, &str)] = &[("tenon-lang", None, ""), ("tenon-std", Some("tenon-std"), ""), ("tenon-py", Some("tenon-py"), ", features = [\"extension-module\"]")];
    let mut out = String::new();
    for &(name, dir, extra) in &crates[..if python { 3 } else { 2 }] {
        let from = match tree {
            Some(t) => format!("path = {}", toml_string(&dir.map_or_else(|| t.to_path_buf(), |d| t.join(d)).to_string_lossy())),
            None => format!("version = {}", toml_string(&format!("={version}"))),
        };
        out += &format!("{name} = {{ {from}, default-features = false{extra} }}\n");
    }
    out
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
