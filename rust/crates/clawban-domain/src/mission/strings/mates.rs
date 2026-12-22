//! Words about who a mission is with, and the board's message board.

/// Shown on a mission while it is being handed to its own mate.
pub const HANDING_OFF: &str = "handing off…";
/// Shown on a mission the captain keeps, since its own mate couldn't start.
pub const WITH_CAPTAIN: &str = "with board captain";
/// The captain, among those the user can write to.
pub const CAPTAIN: &str = "Board captain";

/// The Inbox note when a mission's mate couldn't start: its summary, and its detail with the `reason`.
pub fn couldnt_start(title: &str, reason: &str) -> (String, String) {
    (
        format!("Couldn't start a mate for mission \"{title}\""),
        format!(
            "{reason}\n\nThe board's captain keeps the mission for now. Opening the mission's tab tries again in a few \
             minutes."
        ),
    )
}

/// What a coordinator receives when the user writes to it on the message board.
pub fn from_the_user(body: &str, to_captain: bool) -> String {
    let how = if to_captain {
        "Answer in your chat; reach a mission's mate with clawban_tell_mission_mate."
    } else {
        "Answer in your chat; tell the board's captain with clawban_post_to_board if it concerns it."
    };
    format!(
        "[Message board] From the user: {body}\n(They wrote this on the board's message board. {how})"
    )
}

/// What the user sees when that couldn't be sent. `mission` is the title of the mission whose mate it was for.
pub fn couldnt_reach(mission: Option<&str>, reason: &str) -> String {
    let whom = mission.map_or_else(
        || "the board's captain".to_owned(),
        |title| format!("\"{title}\"'s mate"),
    );
    format!("Saved on the board, but couldn't reach {whom}: {reason}")
}
