//! Fitting text on one line. Limits count characters (Unicode scalar values).

/// One line with whitespace collapsed, cut after `limit` characters with "…".
pub fn one_line(text: &str, limit: usize) -> String {
    let flat = flatten(text);
    if flat.chars().count() <= limit {
        return flat;
    }
    let mut out: String = flat.chars().take(limit).collect();
    out.truncate(out.trim_end().len());
    if limit > 0 {
        out.push('…');
    }
    out
}

/// One line with whitespace collapsed.
pub fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` cut to `limit` characters, "…" included.
pub fn cap(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", kept.trim())
}

/// `text` with line breaks shown as "⏎", cut after `limit` characters.
pub fn clip(text: &str, limit: usize) -> String {
    let flat = text.replace('\n', " ⏎ ");
    let flat = flat.trim_matches([' ', '\t']);
    if flat.chars().count() <= limit {
        return flat.to_owned();
    }
    flat.chars().take(limit).chain(['…']).collect()
}
