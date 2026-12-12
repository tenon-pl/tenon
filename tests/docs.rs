//! The documents of `docs/` and the README: their links, their index and their Chinese versions.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

const CHINESE: &str = "_cn.md";

/// The text of every document, by its path from the root.
fn documents() -> BTreeMap<String, String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: String| {
        let text = std::fs::read_to_string(root.join(&path)).unwrap();
        (path, text)
    };
    let docs = std::fs::read_dir(root.join("docs")).unwrap().map(|e| format!("docs/{}", e.unwrap().file_name().into_string().unwrap()));
    docs.chain(["README.md".to_string()]).map(read).collect()
}

fn anchors(text: &str) -> Vec<&str> {
    text.lines().filter_map(|l| l.strip_prefix("<a id=\"")?.split('"').next()).collect()
}

/// The targets of the links of `text` that are no web addresses.
fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split("](").skip(1).filter_map(|l| l.split(')').next()).filter(|l| !l.starts_with("http"))
}

#[test]
fn every_link_leads_to_a_file_and_an_anchor() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let docs = documents();
    let mut wrong = Vec::new();
    for (path, text) in &docs {
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        for link in links(text) {
            let (file, anchor) = link.split_once('#').unwrap_or((link, ""));
            let target = match (file, dir) {
                ("", _) => path.clone(),
                (f, "") => f.to_string(),
                (f, d) => format!("{d}/{f}"),
            };
            let language = path.starts_with("docs/README") || target.ends_with(CHINESE) == path.ends_with(CHINESE);
            let there = match docs.get(&target) {
                Some(t) => anchor.is_empty() || anchors(t).contains(&anchor),
                None => anchor.is_empty() && root.join(&target).exists(),
            };
            if !there || !language {
                wrong.push(format!("{path}: {link}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_document_is_in_the_index_and_has_a_chinese_version_of_the_same_sections() {
    let docs = documents();
    for (path, text) in docs.iter().filter(|(p, _)| p.starts_with("docs/") && !p.ends_with(CHINESE)) {
        let chinese = path.replace(".md", CHINESE);
        let other = docs.get(&chinese).unwrap_or_else(|| panic!("no {chinese}"));
        assert_eq!(anchors(text), anchors(other), "{path}");
        for (index, name) in [("docs/README.md", path), ("docs/README_cn.md", &chinese)] {
            let name = name.trim_start_matches("docs/");
            assert!(name.starts_with("README") || docs[index].lines().any(|l| l.starts_with("| [") && l.contains(&format!("]({name}) |"))), "{index} does not list {name}");
        }
    }
}

#[test]
fn the_rows_of_a_table_have_its_columns() {
    let mut wrong = Vec::new();
    for (path, text) in &documents() {
        let mut columns = None;
        for (i, line) in text.lines().enumerate() {
            let bars = line.starts_with('|').then(|| line.matches('|').count() - line.matches("\\|").count());
            if bars.is_some() && columns.is_some() && bars != columns {
                wrong.push(format!("{path}:{}", i + 1));
            }
            columns = if bars.is_some() { columns.or(bars) } else { None };
        }
    }
    assert!(wrong.is_empty(), "a | inside a cell is written \\|: {}", wrong.join(" "));
}
