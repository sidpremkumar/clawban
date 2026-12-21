//! Holds the crate to its rule of no I/O. This file is the one that reads any: the crate's own sources.

use std::path::Path;

/// What would let a rule reach a file, a process, a socket, a thread or the terminal.
const BANNED: [&str; 8] = [
    "std::fs",
    "std::process",
    "std::net",
    "std::io",
    "std::os",
    "std::thread",
    "println!",
    "use std::{",
];

/// Each banned name in the sources under `folder`, with its file.
fn uses_in(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            uses_in(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("no_io_tests.rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            let used = BANNED.iter().filter(|name| source.contains(**name));
            found.extend(used.map(|name| format!("{}: {name}", path.display())));
        }
    }
}

#[test]
fn the_crate_does_no_io() {
    let mut found = Vec::new();
    uses_in(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(
        found.is_empty(),
        "take the value as a parameter instead: {found:#?}"
    );
}
