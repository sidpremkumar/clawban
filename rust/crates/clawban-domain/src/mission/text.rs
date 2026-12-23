//! Small text rules shared by the mission modules. Limits count characters.

/// `text` trimmed and cut to `limit` characters.
pub(super) fn trimmed(text: &str, limit: usize) -> String {
    first(text.trim(), limit)
}

/// The first `limit` characters of `text`.
pub(super) fn first(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// `text` trimmed, unless nothing is left.
pub(super) fn filled(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// The entries with something in them, trimmed: at most `count` of them, each cut to `limit` characters.
pub(super) fn entries(all: &[String], count: usize, limit: usize) -> Vec<String> {
    all.iter()
        .map(|e| e.trim())
        .filter(|e| !e.is_empty())
        .take(count)
        .map(|e| first(e, limit))
        .collect()
}

/// `text` with every line ending written as `\n`.
pub(super) fn unix_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `text` with one kind of line ending and no space around it, as hashes and comparisons see it.
pub(super) fn normalized(text: &str) -> String {
    unix_lines(text).trim().to_owned()
}

/// Whether the two are the same but for letter case.
pub(super) fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The names joined as a list.
pub(super) fn list<T: AsRef<str>>(names: impl IntoIterator<Item = T>) -> String {
    let names: Vec<T> = names.into_iter().collect();
    names
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<&str>>()
        .join(", ")
}
