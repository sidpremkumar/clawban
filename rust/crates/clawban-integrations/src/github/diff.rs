//! A changed file's patch, as rows with line numbers.

use serde::{Deserialize, Serialize};

/// The side of a diff a line is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    /// Before the change: removed lines.
    Left,
    /// After it: added and unchanged lines.
    #[default]
    Right,
}

/// What a row is, with its line numbers before and after the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowKind {
    /// `@@ -1,4 +1,5 @@`
    Hunk,
    Context {
        old: u32,
        new: u32,
    },
    Added {
        new: u32,
    },
    Removed {
        old: u32,
    },
    /// `\ No newline at end of file`
    Note,
}

/// One row of a diff.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Row {
    pub kind: RowKind,
    /// Without its `+`, `-` or space.
    pub text: String,
}

impl Row {
    /// Where a comment on this row goes. `None` for a hunk's header and notes, which take none.
    pub const fn anchor(&self) -> Option<(Side, u32)> {
        match self.kind {
            RowKind::Removed { old } => Some((Side::Left, old)),
            RowKind::Added { new } | RowKind::Context { new, .. } => Some((Side::Right, new)),
            RowKind::Hunk | RowKind::Note => None,
        }
    }
}

/// Reads the patch GitHub gives for a file.
pub fn parse(patch: &str) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let (mut old, mut new) = (0, 0);
    // Not `lines`, which would drop a carriage return the file really has.
    for line in patch.strip_suffix('\n').unwrap_or(patch).split('\n') {
        let (kind, text) = if line.starts_with("@@") {
            if let Some(starts) = hunk_starts(line) {
                (old, new) = starts;
            }
            (RowKind::Hunk, line)
        } else if let Some(text) = line.strip_prefix('+') {
            new += 1;
            (RowKind::Added { new: new - 1 }, text)
        } else if let Some(text) = line.strip_prefix('-') {
            old += 1;
            (RowKind::Removed { old: old - 1 }, text)
        } else if line.starts_with('\\') {
            (RowKind::Note, line)
        } else if line.is_empty() && rows.is_empty() {
            continue;
        } else {
            (old, new) = (old + 1, new + 1);
            let kind = RowKind::Context {
                old: old - 1,
                new: new - 1,
            };
            (kind, line.strip_prefix(' ').unwrap_or(line))
        };
        rows.push(Row {
            kind,
            text: text.to_owned(),
        });
    }
    rows
}

/// The first old and new line of `@@ -12,4 +14,6 @@`.
fn hunk_starts(header: &str) -> Option<(u32, u32)> {
    let mut parts = header.split(' ').skip(1);
    let mut start = |sign| {
        let range = parts.next()?.strip_prefix(sign)?;
        range.split(',').next()?.parse().ok()
    };
    Some((start('-')?, start('+')?))
}

/// The rows from line `from` to line `to` of a side, as a quote.
pub fn excerpt(rows: &[Row], side: Side, from: u32, to: u32) -> String {
    rows.iter()
        .filter(|row| {
            row.anchor()
                .is_some_and(|(s, line)| s == side && (from..=to).contains(&line))
        })
        .map(|row| {
            let sign = match row.kind {
                RowKind::Added { .. } => '+',
                RowKind::Removed { .. } => '-',
                _ => ' ',
            };
            format!("{sign}{}", row.text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
