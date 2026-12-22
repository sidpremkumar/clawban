//! Which GitHub labels a card's pull requests get.

use std::collections::HashSet;

/// Splits on commas, trims, and drops empty entries and duplicates (ignoring case, as GitHub does), keeping the first
/// spelling.
pub fn normalize<S: AsRef<str>>(labels: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in labels {
        for label in entry.as_ref().split(',').map(str::trim) {
            if !label.is_empty() && seen.insert(label.to_lowercase()) {
                out.push(label.to_owned());
            }
        }
    }
    out
}

/// The override to store for labels picked for one card: `None` when they're the board's (ignoring case and order), so
/// the card follows later board changes; else exactly what was picked, where empty means none.
pub fn override_for(picked: &[String], board: &[String]) -> Option<Vec<String>> {
    let picked = normalize(picked);
    let set = |labels: &[String]| {
        labels
            .iter()
            .map(|l| l.to_lowercase())
            .collect::<HashSet<_>>()
    };
    (set(&picked) != set(&normalize(board))).then_some(picked)
}
