//! What sessions and windows are called in Rex.

use clawban_domain::ids::BoardId;

use crate::rex::client::printable;

const LONGEST_WINDOW: usize = 48;
const LONGEST_SESSION: usize = 64;
const LONGEST_SLUG: usize = 40;

/// The session of a board: the name the user gave it, else `clawban-` and the board's name.
pub(super) fn session(board_name: &str, board: BoardId, chosen: Option<&str>) -> String {
    if let Some(chosen) = chosen.and_then(|chosen| clean(chosen, LONGEST_SESSION)) {
        return chosen;
    }
    let name = board_name.to_lowercase();
    let words = name.split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let slug: String = words.join("-").chars().take(LONGEST_SLUG).collect();
    match slug.is_empty() {
        true => format!("clawban-{}", board.to_string()[..8].to_lowercase()),
        false => format!("clawban-{slug}"),
    }
}

/// The window of an agent: its card's title, else `otherwise`.
pub(super) fn window(title: Option<&str>, otherwise: &str) -> String {
    title
        .and_then(|title| clean(title, LONGEST_WINDOW))
        .unwrap_or_else(|| otherwise.to_owned())
}

/// `text` on one line, without what a terminal acts on, and not looking like an option.
fn clean(text: &str, longest: usize) -> Option<String> {
    let text = printable(&text.replace('\r', " "));
    let words: Vec<&str> = text.split_whitespace().collect();
    let text = words.join(" ");
    let text = text.trim_start_matches(['-', ' ']);
    (!text.is_empty()).then(|| text.chars().take(longest).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_one_plain_line() {
        assert_eq!(window(Some("--shell=/bin/sh"), "card"), "shell=/bin/sh");
        assert_eq!(window(Some(" - - a\n\tb\u{1B}[31m "), "card"), "a b[31m");
        assert_eq!(window(Some("--"), "card"), "card");
        assert_eq!(window(None, "card"), "card");
        assert_eq!(window(Some(&"é".repeat(60)), "card").chars().count(), 48);
    }

    #[test]
    fn a_session_is_named_after_its_board() {
        let board: BoardId = "ABCDEF12-0000-4000-8000-000000000000".parse().unwrap();
        assert_eq!(session("Web App: v2!", board, None), "clawban-web-app-v2");
        assert_eq!(session("🦞", board, Some(" ")), "clawban-abcdef12");
        assert_eq!(session("Web", board, Some("-my session")), "my session");
    }
}
