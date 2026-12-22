//! The two logs of the diagnostics, in the data folder's `logs/`: `hangs.log`, and `perf.log` while the user has timings
//! on. Neither has anything from the boards in it: only times, numbers, fixed words and places in the code.

use std::path::{Path, PathBuf};

use clawban_domain::time::Timestamp;
use clawban_integrations::rex::private_files::{self, FileError};
use clawban_store::paths::DataRoot;

/// A log grows no larger than this.
const MOST_BYTES: u64 = 1_000_000;

pub fn hangs_in(root: &DataRoot) -> PathBuf {
    root.path().join("logs/hangs.log")
}

pub fn timings_in(root: &DataRoot) -> PathBuf {
    root.path().join("logs/perf.log")
}

/// A report of the watchdog: one line, and under it where the app was stuck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub at: Timestamp,
    /// Which build wrote it: its stack only means something with the same build's symbols.
    pub build: String,
    pub says: String,
    pub stack: Vec<String>,
}

impl Entry {
    /// As it is in the file.
    pub fn text(&self) -> String {
        let mut text = format!("{} [{}] {}\n", self.at, self.build, self.says);
        for line in &self.stack {
            text.push_str("  ");
            text.push_str(line);
            text.push('\n');
        }
        text
    }

    /// Adds it to the log, which moves to `hangs.log.1` when it is full.
    pub fn add_to(&self, log: &Path) -> Result<(), FileError> {
        private_files::append(log, self.text().as_bytes(), MOST_BYTES)
    }
}

/// The reports in the log, newest first. None without a log.
pub fn hangs(log: &Path) -> Result<Vec<Entry>, FileError> {
    let bytes = private_files::read(log, MOST_BYTES * 2)?.unwrap_or_default();
    let mut found = parse(&String::from_utf8_lossy(&bytes));
    found.reverse();
    Ok(found)
}

fn parse(text: &str) -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    for line in text.lines() {
        if let Some(entry) = first_line(line) {
            found.push(entry);
        } else if let Some(last) = found.last_mut() {
            last.stack.push(line.trim().to_owned());
        }
    }
    found
}

fn first_line(line: &str) -> Option<Entry> {
    let (at, rest) = line.split_once(" [")?;
    let (build, says) = rest.split_once("] ")?;
    Some(Entry {
        at: at.parse().ok()?,
        build: build.to_owned(),
        says: says.to_owned(),
        stack: Vec::new(),
    })
}

/// `2026-12-17T10:11:12.345Z switch cpu_ms=123.4 frame_ms=160.1 cards=42`
pub fn timing(at: Timestamp, event: &str, fields: &[(&str, f64)], cards: Option<usize>) -> String {
    let at = at.to_string();
    // Always with milliseconds, so the columns line up.
    let at = match at.strip_suffix('Z') {
        Some(whole) if !whole.contains('.') => format!("{whole}.000Z"),
        _ => at,
    };
    let fields = fields.iter().map(|(name, v)| format!(" {name}={v:.1}"));
    let cards = cards.map(|cards| format!(" cards={cards}"));
    format!(
        "{at} {event}{}{}",
        fields.collect::<String>(),
        cards.unwrap_or_default()
    )
}

/// Adds a line to the log of timings.
pub fn add_timing(log: &Path, line: &str) -> Result<(), FileError> {
    add_line(log, line, MOST_BYTES)
}

/// Drops the older half of a log that would grow over `most`, from the start of a line.
fn add_line(log: &Path, line: &str, most: u64) -> Result<(), FileError> {
    let line = format!("{line}\n");
    // A log that can't be looked at can't be written either, and `append` says why.
    let size = std::fs::metadata(log).map_or(0, |file| file.len());
    if size + line.len() as u64 > most {
        let old = private_files::read(log, size.max(most) * 2)?.unwrap_or_default();
        let half = old.split_at(old.len() / 2).1;
        let newer = half
            .iter()
            .position(|b| *b == b'\n')
            .map_or(half.len(), |at| at + 1);
        private_files::write(log, half.get(newer..).unwrap_or_default())?;
    }
    private_files::append(log, line.as_bytes(), u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    // `PerfLogFileTests`.

    #[test]
    fn a_line_has_only_labels_and_numbers() {
        let start = Timestamp::from_unix_millis(0);
        let fields = [("cpu_ms", 123.456), ("idle_ms", 150.0), ("frame_ms", -1.0)];
        assert_eq!(
            timing(start, "switch", &fields, Some(42)),
            "1970-01-01T00:00:00.000Z switch cpu_ms=123.5 idle_ms=150.0 frame_ms=-1.0 cards=42"
        );
        assert_eq!(
            timing(start, "panel.drag", &[("fps", 59.94)], None),
            "1970-01-01T00:00:00.000Z panel.drag fps=59.9"
        );
    }

    #[test]
    fn a_log_makes_its_folder_and_stays_under_its_limit() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("logs/perf.log");
        let padding = "x".repeat(20);
        for i in 0..200 {
            add_line(&log, &format!("line {i} {padding}"), 1000).unwrap();
        }
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.len() <= 1000);
        assert!(text.ends_with(&format!("line 199 {padding}\n")));
        for line in text.lines() {
            assert!(line.starts_with("line "), "cut in two: {line}");
        }
    }

    #[test]
    fn what_the_watchdog_wrote_is_read_back_newest_first() {
        let folder = tempfile::tempdir().unwrap();
        let root = DataRoot::new(folder.path().join("data")).unwrap();
        let log = hangs_in(&root);
        assert_eq!(hangs(&log).unwrap(), []);
        let report = |at, says: &str, stack: &[&str]| Entry {
            at: Timestamp::from_unix_millis(at),
            build: "com.example.lab 0.1 (7)".to_owned(),
            says: says.to_owned(),
            stack: stack.iter().map(|&line| line.to_owned()).collect(),
        };
        let blocked = report(
            1500,
            "Main thread blocked for 2.0 s",
            &["0  clawban +0x10", "1  dyld +0x4"],
        );
        let over = report(4000, "Main thread answered again after a 3.1 s hang", &[]);
        blocked.add_to(&log).unwrap();
        over.add_to(&log).unwrap();
        assert_eq!(hangs(&log).unwrap(), [over, blocked]);
    }
}
