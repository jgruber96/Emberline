//! This crate writes its lints out instead of inheriting the workspace's,
//! because it needs one of them weaker: `unsafe_code` is "deny" here, so that
//! the counting allocator can be allowed by name, and "forbid" everywhere
//! else. Written out, the two copies could drift apart unnoticed. This test
//! is what notices.

use std::collections::BTreeMap;
use std::path::Path;

/// The `key = value` lines of the tables whose headers are `[<prefix>rust]`
/// and `[<prefix>clippy]`, as `table.key` to value.
fn lints(manifest: &str, prefix: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut table: Option<String> = None;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            table = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|name| name.strip_prefix(prefix))
                .filter(|name| ["rust", "clippy"].contains(name))
                .map(str::to_owned);
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let (Some(table), Some((key, value))) = (&table, line.split_once('=')) {
            found.insert(format!("{table}.{}", key.trim()), value.trim().to_owned());
        }
    }
    found
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_lints_are_the_workspaces_but_for_the_one_about_unsafe_code() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = lints(&read(&here.join("../../Cargo.toml")), "workspace.lints.");
    let own = lints(&read(&here.join("Cargo.toml")), "lints.");

    assert!(
        workspace.len() >= 7,
        "the workspace's lints were not found: {workspace:?}"
    );
    assert_eq!(
        workspace.get("rust.unsafe_code").map(String::as_str),
        Some("\"forbid\""),
        "everything that ships forbids unsafe code"
    );
    assert_eq!(
        own.get("rust.unsafe_code").map(String::as_str),
        Some("\"deny\""),
        "this crate denies unsafe code, so that one use can be allowed by name"
    );

    let without_unsafe = |mut lints: BTreeMap<String, String>| {
        lints.remove("rust.unsafe_code");
        lints
    };
    assert_eq!(
        without_unsafe(own),
        without_unsafe(workspace),
        "crates/ember-fixtures/Cargo.toml and the workspace's lints have drifted apart"
    );
}

/// The allowance is for one implementation and no more.
#[test]
fn unsafe_code_is_allowed_in_one_place_only() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut allowances = Vec::new();
    for entry in std::fs::read_dir(&source).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            let count = read(&path).matches("allow(unsafe_code)").count();
            if count > 0 {
                allowances.push((
                    path.file_name().unwrap().to_string_lossy().into_owned(),
                    count,
                ));
            }
        }
    }
    assert_eq!(allowances, [("alloc.rs".to_owned(), 1)]);
}
