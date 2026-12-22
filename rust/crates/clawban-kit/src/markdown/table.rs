//! GitHub's pipe tables, and a message split around them.

use super::blocks::{Block, parse_blocks};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alignment {
    Leading,
    Center,
    Trailing,
}

/// A table. Every row has as many cells as the header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub header: Vec<String>,
    pub alignments: Vec<Alignment>,
    pub rows: Vec<Vec<String>>,
}

/// Column widths that fit `available`: columns narrower than their fair share keep their own width, and the rest
/// split what is left, never below `floor`.
pub fn column_widths(ideal: &[f32], available: f32, floor: f32) -> Vec<f32> {
    let mut widths = ideal.to_vec();
    if ideal.iter().sum::<f32>() <= available {
        return widths;
    }
    let mut narrowest: Vec<usize> = (0..ideal.len()).collect();
    narrowest.sort_by(|a, b| ideal[*a].total_cmp(&ideal[*b]));
    let mut remaining = available;
    for (done, &column) in narrowest.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "a table has few columns")]
        let share = remaining / (ideal.len() - done) as f32;
        if ideal[column] > share {
            for &wide in &narrowest[done..] {
                widths[wide] = share.max(ideal[wide].min(floor));
            }
            break;
        }
        remaining -= ideal[column];
    }
    widths
}

/// A part of a message: text, or a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Table(Table),
}

/// Takes the tables out of `text`. A table needs its row of dashes, so a header that is still arriving stays text, and
/// fenced code is never read. Text with no table comes back as it was.
pub fn split_tables(text: &str) -> Vec<Part> {
    let whole = || vec![Part::Text(text.to_owned())];
    if !text.contains('|') {
        return whole();
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut parts = Vec::new();
    let mut pending: Vec<&str> = Vec::new();
    let mut in_fence = false;
    let mut i = 0;
    while let Some(&line) = lines.get(i) {
        in_fence ^= is_fence(line);
        let head = if in_fence {
            None
        } else {
            lines.get(i + 1).and_then(|next| head(line, next))
        };
        let Some((header, alignments)) = head else {
            pending.push(line);
            i += 1;
            continue;
        };
        // Unlike GitHub's, a line without a pipe ends the table rather than becoming a row.
        let rows: Vec<Vec<String>> = lines[i + 2..]
            .iter()
            .take_while(|line| !is_fence(line))
            .map_while(|line| cells(line))
            .map(|mut row| {
                row.resize(header.len(), String::new());
                row
            })
            .collect();
        i += 2 + rows.len();
        flush(&mut pending, &mut parts);
        parts.push(Part::Table(Table {
            header,
            alignments,
            rows,
        }));
    }
    if parts.is_empty() {
        return whole();
    }
    flush(&mut pending, &mut parts);
    parts
}

fn flush(pending: &mut Vec<&str>, parts: &mut Vec<Part>) {
    let blank = |line: &&str| line.trim().is_empty();
    let start = pending.iter().position(|line| !blank(line));
    if let Some(start) = start {
        let end = pending
            .iter()
            .rposition(|line| !blank(line))
            .unwrap_or(start);
        parts.push(Part::Text(pending[start..=end].join("\n")));
    }
    pending.clear();
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

fn head(line: &str, next: &str) -> Option<(Vec<String>, Vec<Alignment>)> {
    let (header, alignments) = (cells(line)?, separator(next)?);
    (header.len() == alignments.len()).then_some((header, alignments))
}

/// The cells of a row, if it has a pipe that isn't escaped. The outer pipes may be left out; `\|` is a pipe.
fn cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let mut cells = vec![String::new()];
    let mut chars = line.chars().peekable();
    let mut ends_in_pipe = false;
    while let Some(c) = chars.next() {
        ends_in_pipe = c == '|';
        if ends_in_pipe {
            cells.push(String::new());
            continue;
        }
        let c = if c == '\\' {
            chars.next_if_eq(&'|').unwrap_or(c)
        } else {
            c
        };
        if let Some(cell) = cells.last_mut() {
            cell.push(c);
        }
    }
    if cells.len() < 2 {
        return None;
    }
    if ends_in_pipe {
        cells.pop();
    }
    if line.starts_with('|') && !cells.is_empty() {
        cells.remove(0);
    }
    (!cells.is_empty()).then(|| cells.iter().map(|cell| cell.trim().to_owned()).collect())
}

/// The alignments of a row like `|---|:--:|--:|`.
fn separator(line: &str) -> Option<Vec<Alignment>> {
    cells(line)?
        .iter()
        .map(|cell| {
            let left = cell.starts_with(':');
            let dashes = cell.strip_prefix(':').unwrap_or(cell);
            let right = dashes.ends_with(':');
            let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
            let is_separator = !dashes.is_empty() && dashes.bytes().all(|b| b == b'-');
            is_separator.then_some(match (left, right) {
                (true, true) => Alignment::Center,
                (false, true) => Alignment::Trailing,
                _ => Alignment::Leading,
            })
        })
        .collect()
}

/// A part of a message, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Blocks(Vec<Block>),
    Table(Table),
}

/// A whole message: its blocks, with its tables between them.
pub fn segments(text: &str) -> Vec<Segment> {
    split_tables(text)
        .into_iter()
        .map(|part| match part {
            Part::Text(text) => Segment::Blocks(parse_blocks(&text)),
            Part::Table(table) => Segment::Table(table),
        })
        .collect()
}
