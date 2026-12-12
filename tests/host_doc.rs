//! `docs/host.md` and its translation name every name the crate makes public.

#![forbid(unsafe_code)]

#[test]
fn the_document_names_every_public_name() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
    let lib = read("src/lib.rs");
    let uses = lib.lines().filter_map(|l| l.strip_prefix("pub use ")).map(|l| l.trim_end_matches(';').rsplit_once("::").map(|(path, last)| (path, last)).unwrap());
    let names: Vec<String> = uses.flat_map(|(path, last)| match path.split_once('{') {
        Some((_, first)) => format!("{first}::{last}").trim_end_matches('}').split(", ").map(String::from).collect::<Vec<_>>(),
        None => last.trim_start_matches('{').trim_end_matches('}').split(", ").map(String::from).collect(),
    }).collect();
    assert!(names.len() > 60, "{names:?}");
    for doc in ["docs/host.md", "docs/host_cn.md"] {
        let text = read(doc);
        let table: Vec<&str> = text.lines().skip_while(|l| !l.starts_with("| Use |") && !l.starts_with("| 用途 |")).take_while(|l| l.starts_with('|')).collect();
        let words: Vec<&str> = table.iter().flat_map(|l| l.split('`').skip(1).step_by(2)).collect();
        let missing: Vec<&String> = names.iter().filter(|n| !words.contains(&n.as_str())).collect();
        assert!(missing.is_empty(), "{doc}: {missing:?}");
    }
}
