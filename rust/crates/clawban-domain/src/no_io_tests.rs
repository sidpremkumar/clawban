//! Holds the crate to its rule of no I/O. This file is the one that reads any: the crate's own sources.
//!
//! A text search, until `scripts/check-layout.sh` or `clippy.toml` takes the rule over.

use std::path::Path;

/// The parts of `std` that would let a rule reach a file, a process, a socket, the environment or a thread.
const MODULES: [&str; 7] = ["env", "fs", "io", "net", "os", "process", "thread"];

/// The banned names in `source`, on their own or in a grouped import. `print!` also finds `eprint!`.
fn banned_in(source: &str) -> Vec<String> {
    let mut found: Vec<_> = ["print!", "println!"]
        .iter()
        .filter(|name| source.contains(**name))
        .map(|name| (*name).to_owned())
        .collect();
    let groups = source.split("use std::{").skip(1);
    let grouped: Vec<_> = groups
        .filter_map(|rest| rest.split(';').next())
        .flat_map(|group| group.split(['{', ',', '}']))
        .filter_map(|item| item.split("::").next()?.split_whitespace().next())
        .collect();
    for module in MODULES {
        let path = format!("std::{module}");
        let is_named = source.match_indices(&path).any(|(at, _)| {
            !source[at + path.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
        });
        if is_named || grouped.contains(&module) {
            found.push(path);
        }
    }
    found
}

/// Each banned name in the sources under `folder`, with its file.
fn uses_in(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            uses_in(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("no_io_tests.rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            let used = banned_in(&source).into_iter();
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

#[test]
fn grouped_imports_are_fine_unless_they_do_io() {
    let pure = "use std::{\n    collections::{HashMap, HashSet},\n    fmt,\n};";
    assert!(banned_in(pure).is_empty());
    assert_eq!(banned_in("use std::{fmt, fs::File};"), ["std::fs"]);
    assert_eq!(banned_in("std::env::current_dir()"), ["std::env"]);
    assert_eq!(banned_in("eprintln!(\"x\")"), ["println!"]);
}
