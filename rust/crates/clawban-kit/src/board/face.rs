//! What a card shows, as plain values. The app works these out from its own data; nothing here looks anything up.

use std::rc::Rc;

use rune::Icon;

use super::pr::CardPr;
use crate::theme::{Theme, ThemeColor};
use crate::ui::icons;

/// Everything on one card's face. [`card_height`](super::card_height) is its height, and
/// [`CardView`](super::CardView) draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardFace {
    pub title: Rc<str>,
    /// In a Done or Canceled column: the title is dimmed, and no due date is late.
    pub done: bool,
    pub meta: CardMeta,
    pub parent: Option<ParentLink>,
    pub subtasks: Option<Subtasks>,
    /// Its agent keeps failing the same way.
    pub stuck: Option<StuckLoop>,
    pub status: Option<CardStatus>,
    /// The last line: what can be done with the card.
    pub action: CardAction,
}

/// The small line over the title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardMeta {
    pub issue: Option<Issue>,
    pub priority: Priority,
    pub due: Option<Due>,
    pub labels: Vec<Rc<str>>,
    /// The agent's thread is put away.
    pub settled: bool,
    /// Someone handles this card without agents.
    pub hands_off: bool,
    /// The board moves cards with their agents, but not this one. Says why.
    pub stays_put: Option<Rc<str>>,
    /// Linear has it in this column, and Clawban kept it here.
    pub linear_column: Option<Rc<str>>,
    pub sync: Sync,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub id: Rc<str>,
    pub assignee: Option<Assignee>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignee {
    pub name: Rc<str>,
    pub is_you: bool,
}

impl Assignee {
    /// "TS" for "Tanner Scadden".
    pub(crate) fn initials(&self) -> String {
        let firsts = self.name.split_whitespace().take(2);
        firsts
            .filter_map(|word| word.chars().next())
            .flat_map(char::to_uppercase)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    #[default]
    None,
    Urgent,
    High,
    Medium,
    Low,
}

impl Priority {
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "No priority",
            Self::Urgent => "Urgent",
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
        }
    }

    /// `None` has none.
    pub const fn icon(self) -> Option<&'static Icon> {
        match self {
            Self::None => None,
            Self::Urgent => Some(&icons::PRIORITY_URGENT),
            Self::High => Some(&icons::PRIORITY_HIGH),
            Self::Medium => Some(&icons::PRIORITY_MEDIUM),
            Self::Low => Some(&icons::PRIORITY_LOW),
        }
    }

    pub fn ink(self, theme: &Theme) -> ThemeColor {
        match self {
            Self::Urgent => theme.p.red_text,
            Self::High => theme.p.amber_text,
            _ => theme.p.text_faint,
        }
    }
}

/// A due date, already in words: "Today", "Mar 4".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub text: Rc<str>,
    pub late: bool,
}

/// How far the card is behind Linear, on a board that syncs with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sync {
    #[default]
    InStep,
    /// It has changes Linear doesn't have yet.
    Waiting,
    /// It stays out of Linear.
    LocalOnly,
}

/// The card this one is a subtask of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParentLink {
    pub id: Option<Rc<str>>,
    pub title: Option<Rc<str>>,
    /// On this board, so a press can select it.
    pub on_board: bool,
}

/// How a parent's subtasks are getting on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Subtasks {
    /// Those that aren't canceled.
    pub total: usize,
    pub done: usize,
    pub started: usize,
    pub canceled: usize,
}

impl Subtasks {
    pub const fn is_complete(self) -> bool {
        self.total > 0 && self.done == self.total
    }

    /// "3 subtasks · 1 done".
    pub fn summary(self) -> String {
        if self.total == 0 {
            return match self.canceled {
                0 => "no subtasks".into(),
                canceled => format!("{canceled} canceled"),
            };
        }
        let noun = plural(self.total, "subtask");
        if self.is_complete() {
            format!("{noun} · all done")
        } else {
            format!("{noun} · {} done", self.done)
        }
    }

    pub(crate) fn help(self) -> String {
        let canceled = match self.canceled {
            0 => String::new(),
            canceled => format!(", {canceled} canceled"),
        };
        format!(
            "{} on this board: {} done, {} in progress{canceled}",
            plural(self.total + self.canceled, "subtask"),
            self.done,
            self.started,
        )
    }
}

pub(crate) fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// An agent that keeps failing: a badge, and what went wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StuckLoop {
    pub label: Rc<str>,
    /// Clawban stopped sending it back.
    pub paused: bool,
    pub summary: Option<Rc<str>>,
    pub help: Rc<str>,
}

/// What the agent is doing, or wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardStatus {
    /// "Starting agent in T3…"
    Starting(Rc<str>),
    /// A run is going: "Agent working", and for how long.
    Working {
        text: Rc<str>,
        elapsed: Rc<str>,
        help: Rc<str>,
    },
    /// The run is over, but something in the background isn't: "Watching PR #12".
    Holding { text: Rc<str>, help: Rc<str> },
    /// It's waiting for someone: "Needs a secret from you", and for what.
    NeedsYou {
        headline: Rc<str>,
        detail: Option<Rc<str>>,
        failed: bool,
        help: Rc<str>,
    },
    /// Anything else worth a line: "Agent finished 2 hours ago".
    Quiet(Rc<str>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentApp {
    T3,
    Rex,
}

impl AgentApp {
    pub const fn open_label(self) -> &'static str {
        match self {
            Self::T3 => "Open in T3",
            Self::Rex => "Open in Rex",
        }
    }

    pub(crate) const fn icon(self) -> &'static Icon {
        match self {
            Self::T3 => &icons::OPEN_OUT,
            Self::Rex => &icons::TERMINAL,
        }
    }
}

/// The card's last line.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CardAction {
    #[default]
    None,
    /// No agent yet, and one can start. The due date moves here from the top line.
    Start {
        app: AgentApp,
    },
    Agent(AgentActions),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentActions {
    pub app: AgentApp,
    /// Shows Answer. Holds its tooltip.
    pub answer: Option<Rc<str>>,
    pub prs: Vec<CardPr>,
    /// Its chat opens in Clawban too.
    pub chat: bool,
}

/// Something pressed on a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardPress {
    /// The card itself.
    Open,
    Status,
    EditTitle,
    Issue,
    Parent,
    PullRequests,
    Answer,
    Start,
    Chat,
    AgentApp,
}

impl CardFace {
    /// Just a title.
    pub fn new(title: impl Into<Rc<str>>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// The due date shows by the Start button when there is one.
    pub(crate) fn due_in_meta(&self) -> Option<&Due> {
        let starts = matches!(self.action, CardAction::Start { .. });
        self.meta.due.as_ref().filter(|_| !starts)
    }

    /// Whether anything is on the line over the title.
    pub fn has_meta(&self) -> bool {
        let m = &self.meta;
        m.issue.is_some()
            || m.priority != Priority::None
            || self.due_in_meta().is_some()
            || !m.secondary_text().is_empty()
            || m.hands_off
            || m.stays_put.is_some()
            || m.linear_column.is_some()
            || m.sync != Sync::InStep
    }

    /// The status under the badge. A stuck loop's own headline isn't said twice.
    pub(crate) fn shown_status(&self) -> Option<&CardStatus> {
        let badge = self.stuck.as_ref().map(|stuck| &stuck.label);
        self.status.as_ref().filter(
            |status| !matches!(status, CardStatus::NeedsYou { headline, .. } if Some(headline) == badge),
        )
    }

    pub(crate) fn is_working(&self) -> bool {
        matches!(
            self.status,
            Some(CardStatus::Starting(_) | CardStatus::Working { .. })
        )
    }

    /// Amber or red round a card that waits for someone.
    pub(crate) fn alert(&self, theme: &Theme) -> Option<ThemeColor> {
        match self.status {
            Some(CardStatus::NeedsYou { failed, .. }) => {
                Some(if failed { theme.p.red } else { theme.p.amber })
            }
            _ => None,
        }
    }

    /// The agent's line gets a band of its own while there is something to act on; otherwise it is part of the card.
    pub(crate) fn banded(&self) -> Option<&AgentActions> {
        let CardAction::Agent(agent) = &self.action else {
            return None;
        };
        let live = matches!(
            self.status,
            Some(CardStatus::Working { .. } | CardStatus::NeedsYou { .. })
        );
        (live || agent.prs.iter().any(|pr| pr.state.is_reviewable())).then_some(agent)
    }

    /// What a screen reader adds to the title.
    pub(crate) fn spoken(&self) -> String {
        match &self.status {
            Some(CardStatus::Starting(text) | CardStatus::Quiet(text)) => text.to_string(),
            Some(CardStatus::Working { text, .. } | CardStatus::Holding { text, .. }) => {
                text.to_string()
            }
            Some(CardStatus::NeedsYou {
                headline, detail, ..
            }) => match detail {
                Some(detail) => format!("{headline}: {detail}"),
                None => headline.to_string(),
            },
            None => String::new(),
        }
    }
}

impl CardMeta {
    /// Up to two labels, and "settled".
    pub fn secondary_text(&self) -> String {
        let labels = self.labels.iter().take(2).map(|label| &**label);
        let parts: Vec<&str> = labels.chain(self.settled.then_some("settled")).collect();
        parts.join(" · ")
    }
}

/// `CardLayoutTests.swift`: the top line.
#[cfg(test)]
mod tests {
    use super::*;

    fn due() -> Option<Due> {
        Some(Due {
            text: "Today".into(),
            late: false,
        })
    }

    #[test]
    fn what_puts_a_line_over_the_title() {
        let mut card = CardFace::new("Plain card");
        assert!(!card.has_meta());
        assert_eq!(card.meta.secondary_text(), "");

        // A card that can start shows its due date by the button.
        card.meta.due = due();
        card.action = CardAction::Start { app: AgentApp::T3 };
        assert!(!card.has_meta());
        card.action = CardAction::None;
        assert!(card.has_meta());

        card.meta.due = None;
        card.meta.labels = vec!["backend".into(), "auth".into(), "overflow".into()];
        assert_eq!(card.meta.secondary_text(), "backend · auth");
        assert!(card.has_meta());
        card.meta.settled = true;
        assert_eq!(card.meta.secondary_text(), "backend · auth · settled");

        let mut local = CardFace::new("Local");
        assert!(!local.has_meta());
        local.meta.sync = Sync::LocalOnly;
        assert!(local.has_meta());
    }

    #[test]
    fn a_stuck_loop_says_its_headline_once() {
        let mut card = CardFace::new("Stuck");
        card.stuck = Some(StuckLoop {
            label: "CI failed 3 times".into(),
            paused: true,
            summary: None,
            help: "".into(),
        });
        let needs = |headline: &str| CardStatus::NeedsYou {
            headline: headline.into(),
            detail: None,
            failed: true,
            help: "".into(),
        };
        card.status = Some(needs("CI failed 3 times"));
        assert_eq!(card.shown_status(), None);
        card.status = Some(needs("Agent failed"));
        assert!(card.shown_status().is_some());
    }

    #[test]
    fn subtasks_in_words() {
        let tasks = |total, done, canceled| Subtasks {
            total,
            done,
            started: 0,
            canceled,
        };
        assert_eq!(tasks(3, 1, 0).summary(), "3 subtasks · 1 done");
        assert_eq!(tasks(1, 1, 0).summary(), "1 subtask · all done");
        assert_eq!(tasks(0, 0, 2).summary(), "2 canceled");
        assert_eq!(
            tasks(2, 1, 1).help(),
            "3 subtasks on this board: 1 done, 0 in progress, 1 canceled"
        );
    }

    #[test]
    fn initials_are_the_first_two_words() {
        let who = Assignee {
            name: "ada king lovelace".into(),
            is_you: false,
        };
        assert_eq!(who.initials(), "AK");
    }
}
