//! What T3 threads from before captains were called captains say, in today's words. Only this module knows the old name.

use std::borrow::Cow;

use clawban_domain::card::title::{captain_title, stripped};

/// The mark on an old captain's thread.
const OLD_MARK: &str = "[👑 master]";
/// Names that opened a captain thread's title before it had a mark; one of [`SEPARATORS`] follows.
const OLD_NAMES: [&str; 2] = ["clawban master", "master"];
const SEPARATORS: [char; 4] = [':', '-', '–', '—'];
/// How old messages began, and how they begin now.
const OLD_OPENINGS: [(&str, &str); 2] = [
    ("[Master]", "[Captain]"),
    ("You are the **master**", "You are the **captain**"),
];

/// `title`, with an old captain's title turned into the one it would get today.
pub(super) fn title(title: &str) -> Cow<'_, str> {
    match old_captain(stripped(title)) {
        Some(name) => Cow::Owned(captain_title(name).trim_end_matches([':', ' ']).to_owned()),
        None => Cow::Borrowed(title),
    }
}

/// What an old captain's title calls it, or `None` for any other title.
fn old_captain(title: &str) -> Option<&str> {
    let is_crown = |c: char| c == '👑' || c.is_whitespace();
    if let Some(rest) = title.strip_prefix(OLD_MARK) {
        let rest = rest.trim_start();
        return Some(
            rest.strip_prefix(':')
                .unwrap_or(rest)
                .trim_matches(is_crown),
        );
    }
    let title = title.trim_start_matches(is_crown);
    OLD_NAMES.iter().find_map(|name| {
        let (start, rest) = title.split_at_checked(name.len())?;
        let rest = rest.trim_start().strip_prefix(SEPARATORS)?;
        start.eq_ignore_ascii_case(name).then(|| rest.trim())
    })
}

/// `text` of a message Clawban or an agent sent, with an old opening turned into today's. Not for what the user typed.
pub(super) fn message(text: &str) -> Cow<'_, str> {
    let body = text.trim_start();
    let opening = OLD_OPENINGS
        .iter()
        .find_map(|(old, new)| Some((new, body.strip_prefix(old)?)));
    match opening {
        Some((new, rest)) => Cow::Owned(format!("{new}{rest}")),
        None => Cow::Borrowed(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clawban_domain::chat::provenance::{NoteKind, Provenance};

    #[test]
    fn old_captain_titles_become_captain_titles() {
        for (old, new) in [
            ("[👑 master]: Trail app", "[⚓ captain]: Trail app"),
            ("[👑 master] Trail app", "[⚓ captain]: Trail app"),
            (
                "[🦞 Trail] [👑 master]: Trail app",
                "[⚓ captain]: Trail app",
            ),
            ("master: Trail app", "[⚓ captain]: Trail app"),
            ("Clawban master: Trail app", "[⚓ captain]: Trail app"),
            ("👑 Clawban Master — Trail app", "[⚓ captain]: Trail app"),
            ("[👑 master]", "[⚓ captain]"),
        ] {
            assert_eq!(title(old), new, "{old}");
        }
    }

    #[test]
    fn other_titles_stay_as_they_are() {
        for same in [
            "[🦞 Trail] Fix the map",
            "[⚓ captain]: Trail app",
            "Merge master into the branch",
            "master branch is red",
            "mastering: notes",
            "",
        ] {
            assert_eq!(title(same), same);
        }
    }

    #[test]
    fn old_openings_become_todays() {
        let note = message("[Master] Rebase first.");
        assert_eq!(note, "[Captain] Rebase first.");
        assert_eq!(
            NoteKind::of(&note, true),
            Some(NoteKind::From(Provenance::Captain))
        );
        let prompt = message("You are the **master** of the board.");
        assert_eq!(prompt, "You are the **captain** of the board.");
        assert_eq!(NoteKind::of(&prompt, true), Some(NoteKind::Instructions));
        assert_eq!(message("See [Master] below"), "See [Master] below");
    }
}
