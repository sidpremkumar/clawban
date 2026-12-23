//! The marks Clawban puts on thread titles so they stand out in the runtime's own app.
//!
//! A card agent's thread is `[🦞 <board>] …`, a captain's `[⚓ captain]: <name>`. Card titles never carry a mark:
//! compare and copy thread titles through [`stripped`].

const CARD_MARK: &str = "[🦞";
const CAPTAIN_MARK: &str = "[⚓ captain]";
/// The mark on a mission mate's thread.
pub const MISSION_MATE_MARK: &str = "[⚓ mate]";

/// The board name as it goes in the mark: no square brackets, whitespace runs as one space, so [`stripped`] always
/// finds the end of the mark.
fn safe_board_name(name: &str) -> String {
    let cleaned = name
        .replace('[', "(")
        .replace(']', ")")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        "Clawban".to_owned()
    } else {
        cleaned
    }
}

/// What the user typed as a name: pasted line breaks become spaces. `None` when nothing is left.
pub fn typed(name: &str) -> Option<String> {
    let lines: Vec<_> = name.lines().filter(|l| !l.is_empty()).collect();
    let name = lines.join(" ").trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// `title` with the board's mark, replacing any mark it already has.
pub fn prefixed(title: &str, board: &str) -> String {
    format!(
        "{CARD_MARK} {}] {}",
        safe_board_name(board),
        stripped(title)
    )
}

/// `title` without leading `[🦞 …]` marks or Markdown heading `#`s (a CLI names its thread after the prompt's first
/// line), trimmed.
pub fn stripped(title: &str) -> &str {
    let mut rest = title.trim();
    while rest.starts_with(CARD_MARK) {
        let Some((_, after)) = rest.split_once(']') else {
            break;
        };
        rest = after.trim();
    }
    let unhashed = rest.trim_start_matches('#');
    if unhashed.len() < rest.len() && unhashed.starts_with(char::is_whitespace) {
        unhashed.trim()
    } else {
        rest
    }
}

/// Whether `title` carries a board's mark.
pub fn is_prefixed(title: &str) -> bool {
    title.trim().starts_with(CARD_MARK)
}

/// The title Clawban gives a captain it starts.
pub fn captain_title(board: &str) -> String {
    format!("{CAPTAIN_MARK}: {board}")
}

/// Whether `title` carries the captain's mark.
pub fn is_captain_title(title: &str) -> bool {
    title.trim().starts_with(CAPTAIN_MARK)
}

/// A captain thread's title with the mark: `current` kept, minus any card mark, the mark captains had when they were
/// called mates and a leading 👑, when it has a real name; else the board's name. `None` when it's already marked.
pub fn captain_title_for(current: Option<&str>, board: &str) -> Option<String> {
    let raw = current.unwrap_or_default();
    if is_captain_title(raw) {
        return None;
    }
    let name = stripped(raw);
    let name = name.strip_prefix(MISSION_MATE_MARK).unwrap_or(name).trim();
    let name = name.strip_prefix(':').unwrap_or(name);
    let name = name.trim_start_matches(|c: char| c == '👑' || c.is_whitespace());
    Some(captain_title(if name.is_empty() { board } else { name }))
}

/// The card's new title when it follows its thread and the thread was renamed, else `None`. A card the user renamed
/// (its title no longer matches the thread's last one) stops following.
pub fn followed_title(
    card: &str,
    last_thread: Option<&str>,
    thread: Option<&str>,
) -> Option<String> {
    // Compare unmarked titles: adding the mark is no rename.
    let last = last_thread.map(stripped);
    let new = stripped(thread?);
    let renamed = !new.is_empty() && Some(new) != last && new != card;
    (renamed && last.is_none_or(|l| l == card)).then(|| new.to_owned())
}
