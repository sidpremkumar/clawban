//! The one gate every automated action on a card passes, checked when the action runs.

use super::Card;

/// Something Clawban does to a card on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AutomationAction {
    AutoMove,
    ReturnToReview,
    Reopen,
    AutoSettle,
    Nudge,
    PrWatch,
    CoordinatorEvent,
}

impl AutomationAction {
    /// Its name in the moves log.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AutoMove => "auto-move",
            Self::ReturnToReview => "return-to-review",
            Self::Reopen => "reopen",
            Self::AutoSettle => "auto-settle",
            Self::Nudge => "nudge",
            Self::PrWatch => "pr-watch",
            Self::CoordinatorEvent => "coordinator-event",
        }
    }

    /// Whether this may happen to `card` (`None`: it isn't about a card). A hands-off card blocks everything.
    pub fn is_allowed_on(self, card: Option<&Card>) -> bool {
        card.is_none_or(|c| !c.hands_off)
    }

    /// The moves log line for an action a hands-off card blocked.
    pub fn suppressed_line(self, card: &Card, board_name: &str, detail: Option<&str>) -> String {
        let extra = detail.map_or_else(String::new, |d| format!(" ({d})"));
        format!(
            "{board_name}: {} suppressed {}{extra} — hands-off",
            log_label(card),
            self.as_str()
        )
    }
}

/// The moves log line for the user turning hands-off on or off, and what that dropped.
pub fn hands_off_line(
    card: &Card,
    board_name: &str,
    on: bool,
    watches: usize,
    queued: usize,
) -> String {
    let mut details = Vec::new();
    if watches > 0 {
        details.push(format!("cleared {watches} PR watch(es)"));
    }
    if queued > 0 {
        details.push(format!("suppressed {queued} queued message(s)"));
    }
    let suffix = if details.is_empty() {
        String::new()
    } else {
        format!(" ({})", details.join(", "))
    };
    format!(
        "{board_name}: {} hands-off {}{suffix}",
        log_label(card),
        if on { "ON" } else { "OFF" }
    )
}

fn log_label(card: &Card) -> String {
    match card.linear_issue() {
        Some(issue) => issue.identifier.clone(),
        None => format!("“{}”", card.title.chars().take(60).collect::<String>()),
    }
}
