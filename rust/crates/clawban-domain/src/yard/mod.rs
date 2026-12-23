//! The Shipping Yard: the captain takes the window, with every mission and agent that's shipping beside it. These rules
//! say what the user does next there.

use crate::board::BoardContext;
use crate::board::mission_facts::{MissionFacts, MissionStanding};
use crate::bridge::focus::waiting_count;
use crate::card::Card;
use crate::card::agent::CardAgent;
use crate::card::needs_you::NeedsYou;
use crate::ids::{CardId, MissionId};
use crate::time::Timestamp;

/// What the user calls it.
pub const TITLE: &str = "Shipping Yard";
/// Help for the buttons that open it.
pub const HELP: &str =
    "Shipping Yard: the captain takes the window, with every mission and what waits on you (⌥⌘Y)";

/// What an agent is up to, most urgent first: the sidebar's groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AgentGroup {
    Failed,
    NeedsInput,
    YourTurn,
    ToReview,
    WithCaptain,
    Running,
    Background,
    RecentlyFinished,
}

impl AgentGroup {
    /// Every group, in sidebar order.
    pub const ALL: [Self; 8] = [
        Self::Failed,
        Self::NeedsInput,
        Self::YourTurn,
        Self::ToReview,
        Self::WithCaptain,
        Self::Running,
        Self::Background,
        Self::RecentlyFinished,
    ];

    /// Its heading.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Failed => "Failed",
            Self::NeedsInput => "Needs Input",
            Self::YourTurn => "Your Turn",
            Self::ToReview => "To Review",
            Self::WithCaptain => "With the Captain",
            Self::Running => "Running",
            Self::Background => "Waiting in Background",
            Self::RecentlyFinished => "Recently Finished",
        }
    }

    /// The group `card` belongs in; `None` when it isn't in flight.
    pub fn of(card: &Card, on: BoardContext<'_>, now: Timestamp) -> Option<Self> {
        let agent = card.agent.as_ref()?;
        let board = on.board;
        let checks = [
            (
                board.has_failed_agent(card) || board.has_loop_paused_agent(card),
                Self::Failed,
            ),
            (agent.needs_input(), Self::NeedsInput),
            (on.awaits_user(card, now), Self::YourTurn),
            (is_to_review(card, agent, on), Self::ToReview),
            (on.is_with_coordinator(card, now), Self::WithCaptain),
            (agent.status.is_active(), Self::Running),
            (agent.is_background_working(), Self::Background),
            (agent.has_unread_finish(now), Self::RecentlyFinished),
        ];
        checks
            .into_iter()
            .find(|(is, _)| *is)
            .map(|(_, group)| group)
    }
}

/// The agent is done working and has a pull request open, and the card is still open.
pub fn is_to_review(card: &Card, agent: &CardAgent, on: BoardContext<'_>) -> bool {
    agent.open_pr_count() > 0
        && !agent.is_working()
        && !agent.needs_input()
        && !agent.settled
        && !on.board.is_closed_column(card.column_id)
}

/// A section of the yard's sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Agents(AgentGroup),
    /// Missions that ended lately.
    RecentlyDone,
}

impl Section {
    /// Its heading.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Agents(group) => group.title(),
            Self::RecentlyDone => "Recently done",
        }
    }

    /// It starts folded: it holds what's in motion or finished, not what waits on the user.
    pub fn starts_folded(self) -> bool {
        match self {
            Self::Agents(group) => group >= AgentGroup::WithCaptain,
            Self::RecentlyDone => true,
        }
    }

    /// Whether it shows its rows. `toggled`: the user clicked its header. The chat on show is never hidden.
    pub fn is_open(self, toggled: bool, holds_selection: bool) -> bool {
        holds_selection || self.starts_folded() == toggled
    }
}

/// One thing in the yard that waits on the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A mission's mate asked questions.
    Answer {
        mission_id: MissionId,
        title: String,
        count: usize,
    },
    /// A mission's plan is ready to approve.
    Approve {
        mission_id: MissionId,
        title: String,
    },
    /// A card's agent stopped for the user.
    Card {
        card_id: CardId,
        title: String,
        headline: String,
    },
    /// Decisions and actions left for the user in the board's Inbox.
    Inbox { count: usize },
}

impl Step {
    /// What to do, verb first: "Answer 2 questions".
    pub fn action(&self) -> String {
        match self {
            Self::Answer { count: 1, .. } => "Answer 1 question".to_owned(),
            Self::Answer { count, .. } => format!("Answer {count} questions"),
            Self::Approve { .. } => "Approve the plan".to_owned(),
            Self::Card { headline, .. } => headline.clone(),
            Self::Inbox { count: 1 } => "Decide 1 inbox item".to_owned(),
            Self::Inbox { count } => format!("Decide {count} inbox items"),
        }
    }

    /// Which mission or card it's about.
    pub fn subject(&self) -> &str {
        match self {
            Self::Answer { title, .. } | Self::Approve { title, .. } | Self::Card { title, .. } => {
                title
            }
            Self::Inbox { .. } => "Open the Inbox",
        }
    }
}

/// Everything in the yard that waits on the user: mission questions, plans to approve, cards in the board's "needs you"
/// order, then the Inbox.
pub fn next_steps(on: BoardContext<'_>, cards: &[Card], now: Timestamp) -> Vec<Step> {
    let started = || on.missions.iter().filter(|m| m.is_started());
    let answer = started()
        .filter(|m| !m.questions.is_empty())
        .map(|m| Step::Answer {
            mission_id: m.id,
            title: m.title.clone(),
            count: m.questions.len(),
        });
    let approve = started()
        .filter(|m| m.questions.is_empty() && m.standing == MissionStanding::AwaitingApproval)
        .map(|m| Step::Approve {
            mission_id: m.id,
            title: m.title.clone(),
        });
    let mut steps: Vec<Step> = answer.chain(approve).collect();
    let needing = on.cards_needing_user(cards, now).into_iter();
    steps.extend(
        needing
            .filter(|c| c.agent.as_ref().is_some_and(CardAgent::can_chat))
            .filter_map(|c| {
                let headline = NeedsYou::of(c, on, now)?.headline;
                Some(Step::Card {
                    card_id: c.id,
                    title: c.title.clone(),
                    headline,
                })
            }),
    );
    match on
        .board
        .inbox
        .iter()
        .filter(|i| on.board.inbox_item_needs_user(i))
        .count()
    {
        0 => {}
        count => steps.push(Step::Inbox { count }),
    }
    steps
}

/// The missions under way, the ones that wait on the user first; board order within each.
pub fn ordered_missions<'a>(
    on: BoardContext<'a>,
    cards: &[Card],
    now: Timestamp,
) -> Vec<&'a MissionFacts> {
    let mut out: Vec<_> = on.missions.iter().filter(|m| m.is_started()).collect();
    out.sort_by_cached_key(|m| !(m.is_waiting_on_user() || waiting_count(m, cards, on, now) > 0));
    out
}

#[cfg(test)]
mod tests;
