//! What a planned change does to a file, line by line.

/// Lines around a change that are shown with it.
const AROUND: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Same(String),
    Added(String),
    Removed(String),
    /// Lines that stay as they are, left out.
    Skipped(usize),
}

/// The changed lines from `before` to `after`, with a few around them.
pub fn lines(before: &str, after: &str) -> Vec<Line> {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    // How many lines the rests from here on have in common.
    let mut common = vec![vec![0_u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i][j] = match old[i] == new[j] {
                true => common[i + 1][j + 1] + 1,
                false => common[i + 1][j].max(common[i][j + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut all = Vec::new();
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            all.push(Line::Same(old[i].to_owned()));
            (i, j) = (i + 1, j + 1);
        } else if i < old.len() && (j == new.len() || common[i + 1][j] >= common[i][j + 1]) {
            all.push(Line::Removed(old[i].to_owned()));
            i += 1;
        } else {
            all.push(Line::Added(new[j].to_owned()));
            j += 1;
        }
    }
    shortened(&all)
}

fn shortened(all: &[Line]) -> Vec<Line> {
    let is_change = |line: &Line| !matches!(line, Line::Same(_));
    let mut lines = Vec::new();
    let mut skipped = 0;
    for (at, line) in all.iter().enumerate() {
        let near = at.saturating_sub(AROUND)..(at + AROUND + 1).min(all.len());
        if all[near].iter().any(is_change) {
            if skipped > 0 {
                lines.push(Line::Skipped(skipped));
            }
            skipped = 0;
            lines.push(line.clone());
        } else {
            skipped += 1;
        }
    }
    if skipped > 0 && !lines.is_empty() {
        lines.push(Line::Skipped(skipped));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_and_what_is_near_them_are_shown() {
        let same = |line: &str| Line::Same(line.to_owned());
        assert_eq!(lines("a\nb\n", "a\nb\n"), []);
        let before = "1\n2\n3\n4\n5\n6\n7\n8";
        let after = "1\n2\n3\n4\nnew\n5\n6\n7\n8";
        let expected = [
            Line::Skipped(2),
            same("3"),
            same("4"),
            Line::Added("new".to_owned()),
            same("5"),
            same("6"),
            Line::Skipped(2),
        ];
        assert_eq!(lines(before, after), expected);
        let changed = [Line::Removed("a".to_owned()), Line::Added("b".to_owned())];
        assert_eq!(lines("a", "b"), changed);
    }
}
