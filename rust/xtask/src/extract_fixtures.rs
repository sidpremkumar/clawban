//! Extracts `swift_strings.txt` and `swift_labels.txt` from the historical Swift commit
//! (replaces `rust/crates/clawban-domain/src/mission/fixtures/extract.py`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::sys;

const SOURCES: &[(&str, Option<&str>, Option<&str>)] = &[
    ("Models/Missions.swift", None, None),
    ("Services/MissionPlanValidator.swift", None, None),
    ("Services/MissionPlanDigest.swift", None, None),
    ("Services/MissionMates.swift", None, None),
    (
        "Services/MCPTools.swift",
        Some("// MARK: Missions"),
        Some("// MARK: Message board"),
    ),
    (
        "Services/MCPTools.swift",
        Some("static let sections = \"Use these"),
        Some("/// `sections` for a mission stage"),
    ),
    (
        "Services/LinearSync.swift",
        Some("m.linearNote = "),
        Some("rejections.append"),
    ),
    (
        "Views/MissionViews.swift",
        Some("let unsearched = "),
        Some("var body: some View"),
    ),
];

fn escape_char(b: u8) -> Result<char, String> {
    match b {
        b'n' => Ok('\n'),
        b't' => Ok('\t'),
        b'r' => Ok('\r'),
        b'0' => Ok('\0'),
        b'"' => Ok('"'),
        b'\\' => Ok('\\'),
        b'\'' => Ok('\''),
        other => Err(format!("unknown Swift escape \\{}", other as char)),
    }
}

fn parse_literal(
    src: &str,
    start: usize,
    out: &mut Vec<(usize, String)>,
) -> Result<(String, usize), String> {
    let bytes = src.as_bytes();
    let multi = src[start..].starts_with("\"\"\"");
    let close = if multi { "\"\"\"" } else { "\"" };
    let mut i = start + close.len();
    let mut text = String::new();

    while !src[i..].starts_with(close) {
        if bytes[i] != b'\\' {
            let ch = src[i..]
                .chars()
                .next()
                .ok_or_else(|| "unterminated Swift string literal".to_owned())?;
            text.push(ch);
            i += ch.len_utf8();
        } else if bytes.get(i + 1) == Some(&b'(') {
            i = parse_code(src, i + 2, out, true)?;
            text.push_str("{}");
        } else if bytes.get(i + 1) == Some(&b'\n') {
            i += 2;
        } else if bytes.get(i + 1) == Some(&b'u') {
            let rel_end = src[i..]
                .find('}')
                .ok_or_else(|| "unterminated \\u{...} escape".to_owned())?;
            let end = i + rel_end;
            let hex = &src[i + 3..end];
            let codepoint = u32::from_str_radix(hex, 16)
                .map_err(|e| format!("bad unicode escape {hex}: {e}"))?;
            let ch =
                char::from_u32(codepoint).ok_or_else(|| format!("invalid scalar {codepoint:x}"))?;
            text.push(ch);
            i = end + 1;
        } else {
            let next = *bytes
                .get(i + 1)
                .ok_or_else(|| "trailing backslash in Swift string".to_owned())?;
            text.push(escape_char(next)?);
            i += 2;
        }
    }

    if multi {
        let prefix = &src[start..i];
        let indent = prefix.rsplit_once('\n').map(|(_, tail)| tail).unwrap_or("");
        let lines: Vec<&str> = text.split('\n').collect();
        if lines.len() >= 2 {
            text = lines[1..lines.len() - 1]
                .iter()
                .map(|l| l.strip_prefix(indent).unwrap_or(l))
                .collect::<Vec<_>>()
                .join("\n");
        }
    }

    Ok((text, i + close.len()))
}

fn is_plus_join(slice: &str) -> bool {
    let trimmed = slice.trim();
    trimmed == "+"
}

fn parse_code(
    src: &str,
    mut i: usize,
    out: &mut Vec<(usize, String)>,
    nested: bool,
) -> Result<usize, String> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut depth = 0i32;
    let mut last: Option<(usize, usize)> = None;

    while i < len {
        if src[i..].starts_with("//") {
            if let Some(nl) = src[i..].find('\n') {
                i += nl;
            } else {
                break;
            }
        } else if bytes[i] == b'"' {
            let line = src[..i].bytes().filter(|&b| b == b'\n').count() + 1;
            let mut inner = Vec::new();
            let (text, end) = parse_literal(src, i, &mut inner)?;
            if let Some((last_end, last_idx)) = last
                && is_plus_join(&src[last_end..i])
            {
                out[last_idx].1.push_str(&text);
                last = Some((end, last_idx));
            } else {
                out.push((line, text));
                last = Some((end, out.len() - 1));
            }
            out.extend(inner);
            i = end;
        } else {
            if bytes[i] == b')' && depth == 0 && nested {
                return Ok(i + 1);
            }
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth -= 1;
            }
            i += 1;
        }
    }
    Ok(i)
}

fn extract_labels(src: &str) -> Vec<(String, String, String, String)> {
    let mut results = Vec::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut idx = 0;

    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim_start_matches(' ');
        let indent_len = line.len() - trimmed.len();
        let indent = &line[..indent_len];
        if let Some(after_enum) = trimmed.strip_prefix("enum ")
            && let Some((enum_name, rest)) = after_enum.split_once(": String")
            && !enum_name.is_empty()
            && enum_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            let _ = rest;
            let close_line = format!("{indent}}}");
            let mut end_idx = idx + 1;
            while end_idx < lines.len() && lines[end_idx] != close_line {
                end_idx += 1;
            }
            let body = lines[idx..=end_idx.min(lines.len() - 1)].join("\n");
            let mut raw_order: Vec<String> = Vec::new();
            let mut raw: BTreeMap<String, String> = BTreeMap::new();

            for bline in body.lines() {
                let btrimmed = bline.trim_start_matches(' ');
                if let Some(after_case) = btrimmed.strip_prefix("case ")
                    && after_case
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_lowercase)
                    && !after_case.contains(':')
                {
                    let code_part = after_case.split("//").next().unwrap_or(after_case);
                    for one in code_part.split(',') {
                        let (name_raw, value_raw) = match one.split_once('=') {
                            Some((n, v)) => (n.trim(), v.trim().trim_matches('"')),
                            None => (one.trim(), ""),
                        };
                        if !name_raw.is_empty() {
                            let val = if value_raw.is_empty() {
                                name_raw
                            } else {
                                value_raw
                            };
                            if !raw.contains_key(name_raw) {
                                raw_order.push(name_raw.to_owned());
                            }
                            raw.insert(name_raw.to_owned(), val.to_owned());
                        }
                    }
                }
            }

            // Scan var label / var shortLabel bodies
            let body_lines: Vec<&str> = body.lines().collect();
            let mut bidx = 0;
            while bidx < body_lines.len() {
                let bline = body_lines[bidx];
                let var_name = if bline.contains("var label: String {") {
                    Some("label")
                } else if bline.contains("var shortLabel: String {") {
                    Some("shortLabel")
                } else {
                    None
                };
                if let Some(var_name) = var_name {
                    let var_body = if let Some(after) = bline.split_once('{').map(|(_, r)| r)
                        && let Some((inline, _)) = after.split_once('}')
                    {
                        inline.to_owned()
                    } else {
                        let mut vend = bidx + 1;
                        while vend < body_lines.len() && body_lines[vend] != "    }" {
                            vend += 1;
                        }
                        let joined = body_lines[bidx + 1..vend.min(body_lines.len())].join("\n");
                        bidx = vend;
                        joined
                    };

                    // Ternary: self == .<case> ? "<t>" : "<f>"
                    if let Some(pos) = var_body.find("self == .") {
                        let rest = &var_body[pos + "self == .".len()..];
                        let cname_len = rest
                            .bytes()
                            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                            .count();
                        let cname = &rest[..cname_len];
                        let after_name = &rest[cname_len..];
                        if let Some(q1) = after_name.find(" ? \"") {
                            let r1 = &after_name[q1 + 4..];
                            if let Some(q2) = r1.find("\" : \"") {
                                let t_str = &r1[..q2];
                                let r2 = &r1[q2 + 5..];
                                if let Some(q3) = r2.find('"') {
                                    let f_str = &r2[..q3];
                                    if let Some(first_raw) = raw.get(cname)
                                        && let Some(other_name) =
                                            raw_order.iter().find(|n| n.as_str() != cname)
                                        && let Some(other_raw) = raw.get(other_name)
                                    {
                                        results.push((
                                            enum_name.to_owned(),
                                            var_name.to_owned(),
                                            first_raw.clone(),
                                            t_str.to_owned(),
                                        ));
                                        results.push((
                                            enum_name.to_owned(),
                                            var_name.to_owned(),
                                            other_raw.clone(),
                                            f_str.to_owned(),
                                        ));
                                    }
                                }
                            }
                        }
                    }

                    // Switch cases: case .<name>: [return ]"<text>"
                    let mut scan = var_body.as_str();
                    while let Some(pos) = scan.find("case .") {
                        let after = &scan[pos + "case .".len()..];
                        let name_len = after
                            .bytes()
                            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                            .count();
                        let cname = &after[..name_len];
                        let rest = &after[name_len..];
                        if let Some(after_colon) = rest.strip_prefix(": ") {
                            let after_ret =
                                after_colon.strip_prefix("return ").unwrap_or(after_colon);
                            if let Some(after_quote) = after_ret.strip_prefix('"')
                                && let Some(end_quote) = after_quote.find('"')
                            {
                                let text = &after_quote[..end_quote];
                                if !text.contains('\\')
                                    && let Some(raw_val) = raw.get(cname)
                                {
                                    results.push((
                                        enum_name.to_owned(),
                                        var_name.to_owned(),
                                        raw_val.clone(),
                                        text.to_owned(),
                                    ));
                                }
                            }
                        }
                        scan = &scan[pos + 6..];
                    }
                }
                bidx += 1;
            }
            idx = end_idx;
        }
        idx += 1;
    }
    results
}

fn git_show(repo_root: &Path, spec: &str) -> Result<String, String> {
    let out = sys::run_capture("git", &["show", spec], Some(repo_root), None)?;
    if !out.status.success() {
        return Err(format!(
            "git show {spec} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn run(repo_root: &Path, args: &[String]) -> Result<i32, String> {
    let commit = args.first().map_or("b0cd3ab", String::as_str);
    let mut strings: Vec<String> = Vec::new();
    let mut names: Vec<(String, String, String, String)> = Vec::new();

    for &(path, first, last) in SOURCES {
        let mut src = git_show(repo_root, &format!("{commit}:Sources/Clawban/{path}"))?;
        names.extend(extract_labels(&src));
        if let (Some(first_marker), Some(last_marker)) = (first, last) {
            let start = src
                .find(first_marker)
                .ok_or_else(|| format!("{path}: marker not found: {first_marker}"))?;
            let rel_end = src[start..]
                .find(last_marker)
                .ok_or_else(|| format!("{path}: marker not found: {last_marker}"))?;
            let end = start + rel_end;
            let prefix_newlines = src[..start].bytes().filter(|&b| b == b'\n').count();
            src = format!("{}{}", "\n".repeat(prefix_newlines), &src[start..end]);
        }
        let mut found = Vec::new();
        parse_code(&src, 0, &mut found, false)?;
        let file = path.rsplit('/').next().unwrap_or(path);
        for (line, text) in found {
            let escaped = text.replace('\\', "\\\\").replace('\n', "\\n");
            strings.push(format!("{file}:{line}\t{escaped}"));
        }
    }

    let pulls_src = git_show(
        repo_root,
        &format!("{commit}:Sources/Clawban/Services/PullRequests.swift"),
    )?;
    let pr_pos = pulls_src
        .find("enum PRState: String")
        .ok_or_else(|| "PullRequests.swift: enum PRState not found".to_owned())?;
    let after_pr = &pulls_src[pr_pos..];
    let case_line = after_pr
        .lines()
        .nth(1)
        .and_then(|l| l.strip_prefix("    case "))
        .ok_or_else(|| "PullRequests.swift: PRState cases not found".to_owned())?;
    for state in case_line.split(", ") {
        strings.push(format!("PullRequests.swift:0\t{state}"));
    }

    let fixtures_dir = repo_root.join("rust/crates/clawban-domain/src/mission/fixtures");
    let head = format!("# From the Swift sources at {commit} by clawban-xtask. Don't edit.\n");
    fs::write(
        fixtures_dir.join("swift_strings.txt"),
        format!("{head}{}\n", strings.join("\n")),
    )
    .map_err(|e| format!("write swift_strings.txt: {e}"))?;
    let label_lines: Vec<String> = names
        .into_iter()
        .map(|(a, b, c, d)| format!("{a}\t{b}\t{c}\t{d}"))
        .collect();
    fs::write(
        fixtures_dir.join("swift_labels.txt"),
        format!("{head}{}\n", label_lines.join("\n")),
    )
    .map_err(|e| format!("write swift_labels.txt: {e}"))?;
    Ok(0)
}
