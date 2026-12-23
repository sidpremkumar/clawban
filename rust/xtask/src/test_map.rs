//! Test-map validator (replaces inline Python in `rust/scripts/gen-test-map.sh`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const EXPECTED_FILES: usize = 179;
const EXPECTED_TESTS: usize = 1789;

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("read_dir entry: {e}"))?;
        let name = entry.file_name();
        let path = entry.path();
        let ft = entry
            .file_type()
            .map_err(|e| format!("file_type {}: {e}", path.display()))?;
        if ft.is_dir() {
            if name != "target" {
                collect_rs_files(&path, out)?;
            }
        } else if ft.is_file() && path.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Extract `fn <name>` following `#[test]` (allowing intervening attributes or `//` comments).
fn extract_attr_tests(text: &str, out: &mut BTreeSet<String>) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let needle = b"#[test]";
    let mut pos = 0;

    while let Some(rel) = text[pos..].find("#[test]") {
        let mut i = pos + rel + needle.len();
        pos = i;
        loop {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i + 1 < len && bytes[i] == b'#' && bytes[i + 1] == b'[' {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            break;
        }
        if text[i..].starts_with("fn ") {
            let mut j = i + 3;
            let start = j;
            while j < len && is_ident(bytes[j]) {
                j += 1;
            }
            if j > start {
                out.insert(text[start..j].to_owned());
            }
        }
    }
}

fn extract_webkit_tests(text: &str, out: &mut BTreeSet<String>) {
    for block in text.split("\nwebkit_tests! {").skip(1) {
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("    fn ")
                && let Some((name, _)) = rest.split_once("()")
                && !name.is_empty()
                && name.bytes().all(is_ident)
            {
                out.insert(name.to_owned());
            }
        }
    }
}

fn extract_golden_tests(text: &str, out: &mut BTreeSet<String>) {
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.len() == line.len() {
            continue;
        }
        let bytes = trimmed.as_bytes();
        let mut i = 0;
        while i < bytes.len() && is_ident(bytes[i]) {
            i += 1;
        }
        if i > 0 {
            let rest = &trimmed[i..];
            if rest.starts_with(" => ") || rest.starts_with(": ") {
                out.insert(trimmed[..i].to_owned());
            }
        }
    }
}

fn names_a_test(text: &str, rust_names: &BTreeSet<String>) -> bool {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if is_ident(bytes[i]) {
            let start = i;
            while i < len && is_ident(bytes[i]) {
                i += 1;
            }
            let word = &text[start..i];
            let has_underscore = word.contains('_');
            let after_colons = start >= 2 && &bytes[start - 2..start] == b"::";
            let before_colons = i + 1 < len && &bytes[i..i + 2] == b"::";
            if (has_underscore || (after_colons && !before_colons)) && rust_names.contains(word) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Split markdown text like `re.split(r"\n(?= *- |\n|\|)", text)`.
fn split_prose_parts(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut start = 0;
    let mut i = 0;
    while i < len {
        if bytes[i] == b'\n' {
            let next = &text[i + 1..];
            let trimmed_spaces = next.trim_start_matches(' ');
            if next.starts_with('\n') || next.starts_with('|') || trimmed_spaces.starts_with("- ") {
                parts.push(&text[start..i]);
                start = i + 1;
            }
        }
        i += 1;
    }
    parts.push(&text[start..]);
    parts
}

fn find_swift_test_refs(part: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let bytes = part.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if is_ident(bytes[i]) {
            let start = i;
            while i < len && is_ident(bytes[i]) {
                i += 1;
            }
            let word = &part[start..i];
            if let Some(rest) = word.strip_prefix("test")
                && let Some(first) = rest.as_bytes().first()
                && first.is_ascii_uppercase()
            {
                found.insert(word.to_owned());
            }
        } else {
            i += 1;
        }
    }
    found
}

fn is_separator_line(line: &str) -> bool {
    !line.is_empty()
        && line
            .bytes()
            .all(|b| matches!(b, b'|' | b':' | b'-' | b' ' | b'\t'))
}

pub fn run(repo_root: &Path, args: &[String]) -> Result<i32, String> {
    let check_mode = match args {
        [] => false,
        [arg] if arg == "--check" => true,
        _ => {
            eprintln!("usage: gen-test-map.sh [--check]");
            return Ok(2);
        }
    };

    let swift_tests_path = repo_root.join("rust/docs/test-map/swift-tests.txt");
    let swift_text = fs::read_to_string(&swift_tests_path)
        .map_err(|e| format!("read {}: {e}", swift_tests_path.display()))?;

    let mut swift: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut swift_order: Vec<String> = Vec::new();
    let mut current_file: Option<String> = None;

    for line in swift_text.lines() {
        if line.starts_with("  ") {
            if let Some(file) = &current_file
                && let Some(set) = swift.get_mut(file)
            {
                set.insert(line.trim().to_owned());
            }
        } else if !line.starts_with('#') && !line.is_empty() {
            let name = line.to_owned();
            if !swift.contains_key(&name) {
                swift_order.push(name.clone());
                swift.insert(name.clone(), BTreeSet::new());
            }
            current_file = Some(name);
        }
    }

    let total_tests: usize = swift.values().map(BTreeSet::len).sum();
    if (swift.len(), total_tests) != (EXPECTED_FILES, EXPECTED_TESTS) {
        return Err(format!(
            "rust/docs/test-map/swift-tests.txt is frozen at {EXPECTED_FILES} files and {EXPECTED_TESTS} tests, and isn't that any more"
        ));
    }

    let mut rust_names = BTreeSet::new();
    let mut rs_files = Vec::new();
    for folder in ["apps", "bins", "crates", "xtask"] {
        collect_rs_files(&repo_root.join("rust").join(folder), &mut rs_files)?;
    }
    for path in rs_files {
        let text =
            fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        extract_attr_tests(&text, &mut rust_names);
        extract_webkit_tests(&text, &mut rust_names);
        if path.file_name().and_then(|s| s.to_str()) == Some("goldens.rs") {
            extract_golden_tests(&text, &mut rust_names);
        }
    }

    let test_map_dir = repo_root.join("rust/docs/test-map");
    let mut stage_files: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(&test_map_dir)
        .map_err(|e| format!("read_dir {}: {e}", test_map_dir.display()))?
    {
        let entry = entry.map_err(|e| format!("read_dir entry: {e}"))?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('S') && name_str.ends_with(".md") {
            stage_files.push(entry.path());
        }
    }
    stage_files.sort();

    let mut stage_contents: Vec<(String, String, String)> = Vec::new();
    for path in &stage_files {
        let file_name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let rel = format!("rust/docs/test-map/{file_name}");
        let content =
            fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        stage_contents.push((file_name, rel, content));
    }

    let mut prose: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (file_name, _, content) in &stage_contents {
        for part in split_prose_parts(content) {
            if !part.trim_start().starts_with('|') {
                for test in find_swift_test_refs(part) {
                    prose
                        .entry(test)
                        .or_default()
                        .push((file_name.clone(), part.to_owned()));
                }
            }
        }
    }

    let is_covered = |test: &str, deferred_in: &str| -> bool {
        let Some(entries) = prose.get(test) else {
            return false;
        };
        entries.iter().any(|(file, part)| {
            file != deferred_in
                && (names_a_test(part, &rust_names) || part.trim_end().ends_with("part by part:"))
        })
    };

    let mut mapped: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut problems: Vec<String> = Vec::new();

    for (file_name, rel, content) in &stage_contents {
        for (idx, line) in content.lines().enumerate() {
            let number = idx + 1;
            if !line.starts_with('|') || is_separator_line(line) || line.starts_with("| Swift file")
            {
                continue;
            }
            let cells: Vec<&str> = line
                .trim()
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().trim_matches('`'))
                .collect();
            let where_at = format!("{rel}:{number}");
            if cells.len() != 3 || cells.iter().any(|c| c.is_empty()) {
                problems.push(format!(
                    "{where_at}: want three filled cells: Swift file, Swift test, Rust test path or `deferred: reason`"
                ));
                continue;
            }
            let (file, test, rust_target) = (cells[0], cells[1], cells[2]);
            let Some(file_tests) = swift.get(file) else {
                problems.push(format!(
                    "{where_at}: no {file} in rust/docs/test-map/swift-tests.txt"
                ));
                continue;
            };
            if !file_tests.contains(test) {
                problems.push(format!("{where_at}: no {test} in {file}"));
            } else if let Some(why) = rust_target.strip_prefix("deferred:") {
                let why = why.trim();
                if why.starts_with("not needed,")
                    || why.starts_with("open gap,")
                    || is_covered(test, file_name)
                {
                    mapped
                        .entry(file.to_owned())
                        .or_default()
                        .insert(test.to_owned(), where_at);
                } else {
                    problems.push(format!(
                        "{where_at}: name the Rust test that covers {test}, or say `not needed, why` or `open gap, why`"
                    ));
                }
            } else if !names_a_test(rust_target, &rust_names) {
                problems.push(format!(
                    "{where_at}: no Rust test is called what {test} is mapped to"
                ));
            } else if let Some(prev) = mapped.get(file).and_then(|m| m.get(test)) {
                problems.push(format!("{where_at}: {test} is already mapped in {prev}"));
            } else {
                mapped
                    .entry(file.to_owned())
                    .or_default()
                    .insert(test.to_owned(), where_at);
            }
        }
    }

    if check_mode {
        let mut unclaimed = Vec::new();
        let mut partial = Vec::new();
        for file in &swift_order {
            match mapped.get(file) {
                None => unclaimed.push(file.as_str()),
                Some(m) if m.len() < swift[file].len() => {
                    partial.push((file.as_str(), m.len(), swift[file].len()))
                }
                _ => {}
            }
        }
        for file in &unclaimed {
            println!("{file}");
        }
        for (file, have, total) in &partial {
            println!("{file} (partly mapped: {have} of {total})");
        }
        eprintln!(
            "{} of {} Swift test files unclaimed, {} partly mapped",
            unclaimed.len(),
            swift.len(),
            partial.len()
        );
        if !unclaimed.is_empty() || !partial.is_empty() {
            problems
                .push("every Swift test needs a row: see rust/docs/test-map/README.md".to_owned());
        }
    } else {
        println!("| Swift file | Tests | Mapped |\n| --- | ---: | ---: |");
        for file in &swift_order {
            let count = swift[file].len();
            let done = mapped.get(file).map_or(0, BTreeMap::len);
            println!("| {file} | {count} | {done} |");
        }
        let done_total: usize = mapped.values().map(BTreeMap::len).sum();
        println!(
            "\n{} files, {} tests, {} mapped",
            swift.len(),
            total_tests,
            done_total
        );
    }

    for problem in &problems {
        eprintln!("{problem}");
    }
    Ok(i32::from(!problems.is_empty()))
}
