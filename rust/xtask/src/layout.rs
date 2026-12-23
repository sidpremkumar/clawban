//! Workspace layout checker (replaces inline Python in `rust/scripts/check-layout.sh`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::sys;

const MAX_LINES: usize = 800;
const MAX_TEST_LINES: usize = 1000;
const MAX_FILES: usize = 40;

#[derive(Clone, Copy)]
enum AllowedEdges {
    Any,
    Only(&'static [&'static str]),
}

const EDGES: &[(&str, AllowedEdges)] = &[
    ("clawban-domain", AllowedEdges::Only(&[])),
    ("clawban-rex-protocol", AllowedEdges::Only(&[])),
    ("clawban-store", AllowedEdges::Only(&["clawban-domain"])),
    (
        "clawban-integrations",
        AllowedEdges::Only(&["clawban-domain", "clawban-rex-protocol"]),
    ),
    (
        "clawban-engine",
        AllowedEdges::Only(&["clawban-domain", "clawban-store", "clawban-integrations"]),
    ),
    (
        "clawban-mcp",
        AllowedEdges::Only(&["clawban-domain", "clawban-engine"]),
    ),
    ("clawban-kit", AllowedEdges::Only(&[])),
    ("clawban-mac", AllowedEdges::Any),
    ("clawban-ios", AllowedEdges::Any),
    ("clawban-workbench", AllowedEdges::Any),
    ("clawban-mcp-bridge", AllowedEdges::Only(&[])),
    (
        "clawban-rex-hook",
        AllowedEdges::Only(&["clawban-rex-protocol"]),
    ),
    ("clawban-xtask", AllowedEdges::Only(&[])),
];

const MAY_USE_RUNE: &[&str] = &[
    "clawban-kit",
    "clawban-mac",
    "clawban-ios",
    "clawban-workbench",
];

const ONLY_THIRD_PARTY: &[(&str, &[&str])] = &[("clawban-rex-protocol", &["serde", "serde_json"])];

const UNSAFE_MODULES: &[&str] = &[
    "crates/clawban-kit/src/webview.rs",
    "crates/clawban-kit/src/webview/",
    "crates/clawban-kit/src/effects/native/layers.rs",
    "apps/ios/src/ffi.rs",
    "apps/ios/src/ffi/",
    "apps/mac/src/platform.rs",
    "apps/mac/src/platform/",
];

const BANNED_CALL_SITES: &[&str] = &[
    "crates/clawban-domain/src/time.rs",
    "crates/clawban-store/src/paths.rs",
    "crates/clawban-integrations/src/process.rs",
    "crates/clawban-integrations/src/process/",
    "crates/clawban-kit/src/webview/tests.rs",
    "bins/clawban-rex-hook/src/main.rs",
    "bins/clawban-mcp-bridge/src/main.rs",
    "bins/clawban-mcp-bridge/src/launch.rs",
    "apps/mac/src/main.rs",
    "apps/ios/src/lib.rs",
    "apps/workbench/src/main.rs",
    "xtask/src/sys.rs",
    "xtask/tests/",
];

const GROUPS: &[&str] = &["warnings", "clippy::all", "clippy::style"];

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: String,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    path: Option<String>,
    source: Option<String>,
}

fn within(path: &str, sites: &[&str]) -> bool {
    sites.iter().any(|site| {
        if site.ends_with('/') {
            path.starts_with(site)
        } else {
            path == *site
        }
    })
}

fn has_workspace_lints(manifest: &str) -> bool {
    let mut lines = manifest.lines();
    while let Some(line) = lines.next() {
        if line.trim_end() == "[lints]"
            && let Some(next) = lines.next()
            && let Some((k, v)) = next.split_once('=')
            && k.trim() == "workspace"
            && v.trim() == "true"
        {
            return true;
        }
    }
    false
}

/// Strip comments and string/char contents so attribute scanning sees only Rust code.
fn strip_source(source: &str) -> String {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    while i < len {
        // Line comment
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            out.push(' ');
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment (Rust supports nested /* ... */)
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            out.push(' ');
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Raw string: r"...", r#"..."#, br"...", br#"..."#, cr"...", cr#"..."#
        let raw_start = if bytes[i] == b'r' {
            Some(i + 1)
        } else if (bytes[i] == b'b' || bytes[i] == b'c') && i + 1 < len && bytes[i + 1] == b'r' {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = raw_start {
            let mut hashes = 0usize;
            while j < len && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < len && bytes[j] == b'"' {
                j += 1;
                while j < len {
                    if bytes[j] == b'"' {
                        let mut k = 0;
                        while k < hashes && j + 1 + k < len && bytes[j + 1 + k] == b'#' {
                            k += 1;
                        }
                        if k == hashes {
                            j += 1 + hashes;
                            break;
                        }
                    }
                    j += 1;
                }
                out.push_str("\"\"");
                i = j;
                continue;
            }
        }
        // Regular string: "...", b"...", c"..."
        let str_quote = if bytes[i] == b'"' {
            Some(i)
        } else if (bytes[i] == b'b' || bytes[i] == b'c') && i + 1 < len && bytes[i + 1] == b'"' {
            Some(i + 1)
        } else {
            None
        };
        if let Some(q) = str_quote {
            let mut j = q + 1;
            while j < len {
                if bytes[j] == b'\\' {
                    j = (j + 2).min(len);
                } else if bytes[j] == b'"' {
                    j += 1;
                    break;
                } else {
                    j += 1;
                }
            }
            out.push_str("\"\"");
            i = j;
            continue;
        }
        // Character literal: 'x' or '\...' (not a lifetime like 'a or 'static)
        if bytes[i] == b'\'' {
            if i + 1 < len && bytes[i + 1] == b'\\' {
                let mut j = i + 2;
                while j < len && bytes[j] != b'\'' && bytes[j] != b'\n' {
                    if bytes[j] == b'\\' {
                        j = (j + 2).min(len);
                    } else {
                        j += 1;
                    }
                }
                if j < len && bytes[j] == b'\'' {
                    out.push(' ');
                    i = j + 1;
                    continue;
                }
            } else if let Some(rest) = source.get(i + 1..) {
                let mut chars = rest.chars();
                if let Some(ch) = chars.next()
                    && ch != '\''
                    && ch != '\n'
                    && chars.next() == Some('\'')
                {
                    out.push(' ');
                    i += 1 + ch.len_utf8() + 1;
                    continue;
                }
            }
        }
        // Copy UTF-8 char
        if let Some(ch) = source[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn check_lint_attributes(path: &str, source: &str, problems: &mut Vec<String>) {
    let stripped = strip_source(source);
    let bytes = stripped.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'#' {
            let (inner, bracket_start) =
                if i + 2 < len && bytes[i + 1] == b'!' && bytes[i + 2] == b'[' {
                    (true, i + 2)
                } else if i + 1 < len && bytes[i + 1] == b'[' {
                    (false, i + 1)
                } else {
                    i += 1;
                    continue;
                };
            let mut j = bracket_start + 1;
            while j < len && bytes[j] != b']' && bytes[j] != b'[' {
                j += 1;
            }
            if j < len && bytes[j] == b']' {
                let attr = &stripped[bracket_start + 1..j];
                scan_attr_body(path, inner, attr, problems);
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
}

fn scan_attr_body(path: &str, inner: bool, attr: &str, problems: &mut Vec<String>) {
    let bytes = attr.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if !is_ident_byte(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < len && is_ident_byte(bytes[i]) {
            i += 1;
        }
        let word = &attr[start..i];
        if !matches!(word, "allow" | "expect" | "warn") {
            continue;
        }
        let mut j = i;
        while j < len && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= len || bytes[j] != b'(' {
            continue;
        }
        let open = j;
        j += 1;
        while j < len && bytes[j] != b')' && bytes[j] != b'(' {
            j += 1;
        }
        if j >= len || bytes[j] != b')' {
            continue;
        }
        let inside = &attr[open + 1..j];
        let mut lints: BTreeSet<&str> = inside.split(',').map(str::trim).collect();
        if word == "warn" {
            for g in GROUPS {
                lints.remove(g);
            }
        }
        let matched_groups: Vec<&str> = GROUPS
            .iter()
            .copied()
            .filter(|g| lints.contains(g))
            .collect();
        if let Some(first_group) = matched_groups.first() {
            problems.push(format!(
                "{path}: {word}({first_group}) hides the banned-call and unsafe rules"
            ));
        }
        if lints.contains("unsafe_code") && !within(path, UNSAFE_MODULES) {
            problems.push(format!(
                "{path}: {word}(unsafe_code) outside the four modules AGENTS.md lists"
            ));
        }
        if lints.contains("clippy::disallowed_methods") {
            if !within(path, BANNED_CALL_SITES) {
                problems.push(format!(
                    "{path}: {word}(clippy::disallowed_methods) outside the sites AGENTS.md lists"
                ));
            } else if word != "expect" || inner {
                problems.push(format!(
                    "{path}: use #[expect(clippy::disallowed_methods, reason = ...)] on the smallest item"
                ));
            }
        }
        i = j + 1;
    }
}

fn walk_rust_dir(root: &Path, dir: &Path, problems: &mut Vec<String>) -> Result<(), String> {
    let mut subdirs = Vec::new();
    let mut sources = Vec::new();

    for entry in fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("read_dir entry: {e}"))?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| format!("file_type {}: {e}", path.display()))?;
        if file_type.is_dir() {
            if name_str != "target" && !name_str.starts_with('.') {
                subdirs.push(path);
            }
        } else if file_type.is_file() && name_str.ends_with(".rs") {
            sources.push((name_str.into_owned(), path));
        }
    }

    subdirs.sort();
    sources.sort_by(|a, b| a.0.cmp(&b.0));

    let rel_dir = dir
        .strip_prefix(root)
        .unwrap_or(dir)
        .to_string_lossy()
        .replace('\\', "/");
    if sources.len() > MAX_FILES {
        problems.push(format!(
            "{rel_dir}: {} source files, over the limit of {MAX_FILES}",
            sources.len()
        ));
    }

    for (file_name, file_path) in sources {
        let rel = file_path
            .strip_prefix(root)
            .unwrap_or(&file_path)
            .to_string_lossy()
            .replace('\\', "/");
        let source = fs::read_to_string(&file_path)
            .map_err(|e| format!("read {}: {e}", file_path.display()))?;
        let is_test =
            rel.contains("/tests/") || file_name == "tests.rs" || file_name.ends_with("_tests.rs");
        let lines = source.bytes().filter(|&b| b == b'\n').count();
        let limit = if is_test { MAX_TEST_LINES } else { MAX_LINES };
        if lines > limit {
            problems.push(format!("{rel}: {lines} lines, over the limit of {limit}"));
        }
        check_lint_attributes(&rel, &source, problems);
    }

    for sub in subdirs {
        walk_rust_dir(root, &sub, problems)?;
    }
    Ok(())
}

pub fn run(rust_dir: &Path) -> Result<i32, String> {
    let output = sys::run_capture(
        "cargo",
        &["metadata", "--no-deps", "--format-version", "1"],
        Some(rust_dir),
        None,
    )?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let metadata: Metadata =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("parse cargo metadata: {e}"))?;

    let edges: BTreeMap<&str, AllowedEdges> = EDGES.iter().copied().collect();
    let only: BTreeMap<&str, &[&str]> = ONLY_THIRD_PARTY.iter().copied().collect();
    let crates: BTreeMap<String, Package> = metadata
        .packages
        .into_iter()
        .map(|p| (p.name.clone(), p))
        .collect();

    let mut rune_sources = BTreeSet::new();
    let mut problems = Vec::new();

    for (name, package) in &crates {
        let Some(allowed) = edges.get(name.as_str()).copied() else {
            problems.push(format!(
                "{name}: not in the layer list; add it to AGENTS.md and check-layout.sh"
            ));
            continue;
        };
        for dep in &package.dependencies {
            let target = dep.name.as_str();
            if dep.path.is_some() || edges.contains_key(target) {
                if let AllowedEdges::Only(list) = allowed
                    && !list.contains(&target)
                {
                    problems.push(format!(
                        "{name} -> {target}: this dependency edge is not allowed"
                    ));
                }
            } else if target == "rune" || target.starts_with("rune-") {
                if let Some(src) = &dep.source {
                    rune_sources.insert(src.clone());
                }
                if !MAY_USE_RUNE.contains(&name.as_str()) {
                    problems.push(format!(
                        "{name} -> {target}: only the kit and the apps may use Rune"
                    ));
                }
            } else if let Some(allowed_third_party) = only.get(name.as_str())
                && !allowed_third_party.contains(&target)
            {
                let mut sorted: Vec<&str> = allowed_third_party.to_vec();
                sorted.sort_unstable();
                problems.push(format!(
                    "{name} -> {target}: this crate depends on {sorted:?} only"
                ));
            }
        }
        let manifest = fs::read_to_string(&package.manifest_path)
            .map_err(|e| format!("read {}: {e}", package.manifest_path))?;
        if !has_workspace_lints(&manifest) {
            problems.push(format!(
                "{name}: Cargo.toml must have `[lints] workspace = true`"
            ));
        }
    }

    if rune_sources.len() > 1 {
        let sorted: Vec<String> = rune_sources.into_iter().collect();
        problems.push(format!("Rune is pinned more than once: {sorted:?}"));
    }

    walk_rust_dir(rust_dir, rust_dir, &mut problems)?;

    for problem in &problems {
        eprintln!("check-layout: {problem}");
    }
    if !problems.is_empty() {
        return Ok(1);
    }
    println!(
        "check-layout: {} crates follow the layout rules",
        crates.len()
    );
    Ok(0)
}
