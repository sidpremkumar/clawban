//! Pull requests as a card shows them: one icon and one short line, for one of them or five hundred.

use rune::Icon;

use super::face::plural;
use crate::theme::{Theme, ThemeColor};
use crate::ui::icons;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrState {
    #[default]
    Unknown,
    Open,
    Draft,
    Merged,
    Closed,
}

impl PrState {
    /// Someone could look at it now. One whose state isn't known yet counts.
    pub const fn is_reviewable(self) -> bool {
        matches!(self, Self::Open | Self::Unknown | Self::Draft)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Open => "Open",
            Self::Draft => "Draft",
            Self::Merged => "Merged",
            Self::Closed => "Closed",
        }
    }

    pub const fn icon(self) -> &'static Icon {
        match self {
            Self::Open | Self::Unknown => &icons::PULL_REQUEST,
            Self::Draft => &icons::CIRCLE_DASHED,
            Self::Merged => &icons::MERGE,
            Self::Closed => &icons::XMARK_CIRCLE,
        }
    }

    pub fn ink(self, theme: &Theme) -> ThemeColor {
        match self {
            Self::Open | Self::Unknown => theme.p.green,
            Self::Draft => theme.p.text_dim,
            Self::Merged => theme.p.purple,
            Self::Closed => theme.p.red.with_alpha(0.8),
        }
    }
}

/// The one thing about an open pull request worth saying after its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrSignal {
    ChangesRequested,
    /// In the merge queue, at this place when it is known.
    Queued(Option<u32>),
    Approved,
    AutoMerge,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardPr {
    pub number: u32,
    pub state: PrState,
    /// Its checks fail.
    pub failing: bool,
    pub signal: Option<PrSignal>,
}

impl CardPr {
    fn signal_text(self) -> Option<String> {
        if self.failing {
            return Some("failing".into());
        }
        Some(match self.signal? {
            PrSignal::ChangesRequested => "changes".into(),
            PrSignal::Queued(Some(place)) => format!("queue #{place}"),
            PrSignal::Queued(None) => "queued".into(),
            PrSignal::Approved => "approved".into(),
            PrSignal::AutoMerge => "auto-merge".into(),
        })
    }
}

/// The words on a card's pull request control. `compact`, beside Answer, is a number or a count.
pub fn pr_label(prs: &[CardPr], compact: bool) -> String {
    let (first, rest) = match prs {
        [] => return String::new(),
        [first, rest @ ..] => (first, rest),
    };
    if compact {
        return match rest {
            [] => format!("#{}", first.number),
            _ => plural(prs.len(), "PR"),
        };
    }
    if rest.is_empty() {
        let number = first.number;
        return match first.state {
            PrState::Merged => format!("Merged · #{number}"),
            PrState::Closed => format!("Closed · #{number}"),
            PrState::Draft => format!("Draft #{number}"),
            PrState::Open | PrState::Unknown => match first.signal_text() {
                Some(signal) => format!("Review #{number} · {signal}"),
                None => format!("Review #{number}"),
            },
        };
    }
    let count = |test: fn(&CardPr) -> bool| prs.iter().filter(|pr| test(pr)).count();
    let merged = count(|pr| pr.state == PrState::Merged);
    let mut open = prs.iter().filter(|pr| pr.state.is_reviewable());
    let base = match (open.next(), open.count()) {
        (None, _) if merged == 1 => return format!("Merged · PR #{}", merged_number(prs)),
        (None, _) if merged > 1 => return format!("{} merged", plural(merged, "PR")),
        (None, _) => return format!("{} closed", plural(prs.len(), "PR")),
        (Some(only), 0) => format!("Review #{}", only.number),
        (Some(_), more) => format!("Review {}", plural(more + 1, "PR")),
    };
    match (count(|pr| pr.failing), merged) {
        (0, 0) => base,
        (0, merged) => format!("{base} · {merged} merged"),
        (failing, _) => format!("{base} · {failing} failing"),
    }
}

/// The first merged one's number.
fn merged_number(prs: &[CardPr]) -> u32 {
    let merged = prs.iter().find(|pr| pr.state == PrState::Merged);
    merged.map_or(0, |pr| pr.number)
}

/// The icon for all of a card's pull requests: the most pressing state among them.
pub(crate) fn pr_icon(theme: &Theme, prs: &[CardPr]) -> (&'static Icon, ThemeColor) {
    if let [only] = prs {
        return (only.state.icon(), only.state.ink(theme));
    }
    if prs.iter().any(|pr| pr.failing) {
        return (&icons::ALERT_CIRCLE_FILL, theme.p.red);
    }
    let order = [
        PrState::Open,
        PrState::Unknown,
        PrState::Draft,
        PrState::Merged,
        PrState::Closed,
    ];
    let most = order
        .into_iter()
        .find(|state| prs.iter().any(|pr| pr.state == *state))
        .unwrap_or_default();
    (most.icon(), most.ink(theme))
}

/// `CardLayoutTests.swift`: the footer's words.
#[cfg(test)]
mod tests {
    use super::*;

    fn pr(number: u32, state: PrState) -> CardPr {
        CardPr {
            number,
            state,
            ..CardPr::default()
        }
    }

    fn signal(signal: PrSignal) -> CardPr {
        CardPr {
            signal: Some(signal),
            ..pr(31, PrState::Open)
        }
    }

    #[test]
    fn one_pull_request() {
        let label = |pr| pr_label(&[pr], false);
        let failing = CardPr {
            failing: true,
            ..signal(PrSignal::Approved)
        };
        assert_eq!(pr_label(&[], false), "");
        assert_eq!(label(pr(31, PrState::Open)), "Review #31");
        assert_eq!(label(pr(31, PrState::Draft)), "Draft #31");
        assert_eq!(label(signal(PrSignal::Approved)), "Review #31 · approved");
        assert_eq!(
            label(signal(PrSignal::ChangesRequested)),
            "Review #31 · changes"
        );
        assert_eq!(label(failing), "Review #31 · failing");
        assert_eq!(
            label(signal(PrSignal::Queued(Some(2)))),
            "Review #31 · queue #2"
        );
        assert_eq!(label(signal(PrSignal::Queued(None))), "Review #31 · queued");
        assert_eq!(
            label(signal(PrSignal::AutoMerge)),
            "Review #31 · auto-merge"
        );
        assert_eq!(label(pr(31, PrState::Merged)), "Merged · #31");
        assert_eq!(label(pr(42, PrState::Closed)), "Closed · #42");
    }

    #[test]
    fn several_pull_requests_and_the_compact_form() {
        let failing = CardPr {
            failing: true,
            ..pr(1, PrState::Open)
        };
        let two = [failing, pr(2, PrState::Open)];
        assert_eq!(pr_label(&two, false), "Review 2 PRs · 1 failing");
        assert_eq!(pr_label(&two, true), "2 PRs");
        assert_eq!(pr_label(&[pr(31, PrState::Open)], true), "#31");
        let mixed = [
            pr(189, PrState::Open),
            pr(188, PrState::Merged),
            pr(187, PrState::Merged),
        ];
        assert_eq!(pr_label(&mixed, false), "Review #189 · 2 merged");
        assert_eq!(pr_label(&mixed[1..], false), "2 PRs merged");
        let closed = [pr(1, PrState::Closed), pr(2, PrState::Closed)];
        assert_eq!(pr_label(&closed, false), "2 PRs closed");
    }

    #[test]
    fn the_icon_is_the_most_pressing_state() {
        let theme = Theme::default();
        let icon = |prs: &[CardPr]| pr_icon(&theme, prs).0.name;
        let merged = pr(1, PrState::Merged);
        assert_eq!(icon(&[merged]), "arrow.triangle.merge");
        assert_eq!(icon(&[merged, pr(2, PrState::Open)]), "arrow.triangle.pull");
        let failing = CardPr {
            failing: true,
            ..pr(2, PrState::Open)
        };
        assert_eq!(icon(&[merged, failing]), "exclamationmark.circle.fill");
    }
}
