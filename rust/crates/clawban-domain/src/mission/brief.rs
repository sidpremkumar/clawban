//! What a stage's brief must hold. A card's notes are the whole prompt its agent gets.

use super::text;

const THIN_BELOW: usize = 280;
const PROOF_AT_LEAST: usize = 20;
const SECTIONS_AFTER_PROOF: [&str; 6] = [
    "goal",
    "context",
    "steps",
    "done when",
    "verify",
    "out of scope",
];

/// Too short to hand to an agent, or without acceptance criteria.
pub fn is_thin(brief: &str) -> bool {
    let brief = brief.trim();
    let lower = brief.to_lowercase();
    let has_criteria = ["done when", "acceptance", "- [ ]"]
        .iter()
        .any(|mark| lower.contains(mark));
    brief.chars().count() < THIN_BELOW || !has_criteria
}

/// It has a Proof section with something in it: a line that starts with the word (bold, a heading or `Proof:`),
/// then real content before the next section.
pub fn has_proof(brief: &str) -> bool {
    let lines: Vec<String> = text::unix_lines(brief)
        .split('\n')
        .map(str::to_owned)
        .collect();
    let Some((at, after)) = lines
        .iter()
        .enumerate()
        .find_map(|(i, line)| Some((i, after_name(line, "proof")?)))
    else {
        return false;
    };
    let section: Vec<&str> = std::iter::once(after.trim_start_matches(['*', '_', ':']))
        .chain(lines[at + 1..].iter().map(String::as_str))
        .take_while(|line| !starts_section(line))
        .collect();
    section
        .join("\n")
        .trim_matches(|c: char| c.is_whitespace() || "*_:#-".contains(c))
        .chars()
        .count()
        >= PROOF_AT_LEAST
}

fn starts_section(line: &str) -> bool {
    SECTIONS_AFTER_PROOF
        .iter()
        .any(|name| after_name(line, name).is_some())
}

/// What follows `name` when it is the first word of `line`, whatever Markdown is around it.
fn after_name<'l>(line: &'l str, name: &str) -> Option<&'l str> {
    let line = line.trim_start_matches([' ', '\t', '>', '#', '*', '_', '-']);
    let (word, rest) = line.split_at_checked(name.len())?;
    let ends = !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_');
    (word.eq_ignore_ascii_case(name) && ends).then_some(rest)
}
