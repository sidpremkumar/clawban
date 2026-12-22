//! The Bridge: everything that waits on the user, across boards.
//!
//! Nothing is stored: it's worked out from the boards each time, so it can't drift from what they show. FYIs and what
//! coordinators are owed stay on their boards.

pub mod focus;

use std::collections::HashSet;

use crate::agent_runtime::{RexAgentRef, RuntimeKind};
use crate::board::BoardContext;
use crate::board::mission_facts::{ContinueAsk, MissionAsk, MissionFacts};
use crate::card::Card;
use crate::card::agent::RequestKind;
use crate::card::needs_you::NeedsYou;
use crate::ids::{BoardId, CardId, InboxItemId, MissionId, QuestionId, ThreadId};
use crate::inbox::InboxItem;
use crate::time::Timestamp;

/// How pressing an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// An agent or a mission can't go on without the user.
    Blocking,
    /// Work handed back: an agent finished, failed, or was paused by the loop guard.
    Review,
}

impl Tier {
    /// The heading over it.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Blocking => "Blocking work",
            Self::Review => "Waiting for your review",
        }
    }
}

/// A card whose agent stopped on a request the user can answer in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingAgent {
    pub card_id: CardId,
    pub card_label: String,
    pub thread_id: ThreadId,
    pub link: Option<String>,
    pub kind: Option<RequestKind>,
    pub title: String,
    pub since: Option<Timestamp>,
    pub runtime: RuntimeKind,
    pub rex: Option<RexAgentRef>,
}

impl WaitingAgent {
    /// `card`'s agent, when it waits on such a request.
    pub fn of(card: &Card) -> Option<Self> {
        let agent = card
            .agent
            .as_ref()
            .filter(|a| a.needs_input() && !a.settled)?;
        let runtime = agent.effective_runtime();
        let title = match (&agent.waiting_request, runtime) {
            (Some(title), _) => title.clone(),
            (None, RuntimeKind::Rex) => "Waiting for your input in Rex".to_owned(),
            (None, RuntimeKind::T3) => return None,
        };
        Some(Self {
            card_id: card.id,
            card_label: card.label(),
            thread_id: agent.thread_id.clone(),
            link: agent.link.clone(),
            kind: agent.waiting_kind,
            title,
            since: agent.updated_at,
            runtime,
            rex: agent.rex.clone().filter(|_| runtime == RuntimeKind::Rex),
        })
    }

    /// The waiting agents among `cards`, longest wait first.
    pub fn among<'c>(cards: impl IntoIterator<Item = &'c Card>) -> Vec<Self> {
        let mut out: Vec<_> = cards.into_iter().filter_map(Self::of).collect();
        out.sort_by_key(|w| w.since);
        out
    }
}

/// What an item asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// An agent stopped on a request that can be answered in place.
    AgentRequest(WaitingAgent),
    /// A mission's next waiting decision.
    MissionQuestion {
        mission_id: MissionId,
        mission_title: String,
        ask: MissionAsk,
        /// How many of the mission's decisions wait, this one included.
        waiting: usize,
    },
    /// A paused mission's next wave waits on Continue.
    MissionContinue {
        mission_id: MissionId,
        mission_title: String,
        ask: ContinueAsk,
    },
    /// A decision or action the minion raised.
    Inbox(InboxItem),
    /// A card to go and look at.
    Card {
        card_id: CardId,
        title: String,
        need: NeedsYou,
        detail: String,
    },
}

/// What an item is about, unique within its board.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ItemKey {
    Agent(CardId),
    Question(QuestionId),
    Continue(MissionId, usize),
    Inbox(InboxItemId),
    Card(CardId),
}

/// An item's identity, which it keeps while it waits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemId {
    pub board_id: BoardId,
    pub key: ItemKey,
}

/// One thing that waits on the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub board_id: BoardId,
    pub board_name: String,
    pub tier: Tier,
    pub kind: ItemKind,
    /// When it began waiting, if anything says.
    pub since: Option<Timestamp>,
}

impl Item {
    /// Its identity.
    pub fn id(&self) -> ItemId {
        let key = match &self.kind {
            ItemKind::AgentRequest(w) => ItemKey::Agent(w.card_id),
            ItemKind::MissionQuestion { ask, .. } => ItemKey::Question(ask.id),
            ItemKind::MissionContinue {
                mission_id, ask, ..
            } => ItemKey::Continue(*mission_id, ask.wave),
            ItemKind::Inbox(item) => ItemKey::Inbox(item.id.clone()),
            ItemKind::Card { card_id, .. } => ItemKey::Card(*card_id),
        };
        ItemId {
            board_id: self.board_id,
            key,
        }
    }

    /// Within a tier, what unblocks the most comes first: a stopped agent, a mission, then the minion's items; in review,
    /// failures before finished work.
    fn rank(&self) -> u8 {
        match &self.kind {
            ItemKind::AgentRequest(_) => 0,
            ItemKind::MissionQuestion { .. } | ItemKind::MissionContinue { .. } => 1,
            ItemKind::Inbox(_) => 2,
            ItemKind::Card { need, .. } => u8::from(self.tier == Tier::Review && !need.failed),
        }
    }

    /// The card it's about.
    pub fn card_id(&self) -> Option<CardId> {
        match &self.kind {
            ItemKind::AgentRequest(w) => Some(w.card_id),
            ItemKind::Inbox(item) => item.linked_card_id(),
            ItemKind::Card { card_id, .. } => Some(*card_id),
            ItemKind::MissionQuestion { .. } | ItemKind::MissionContinue { .. } => None,
        }
    }

    /// The mission it belongs to.
    pub const fn mission_id(&self) -> Option<MissionId> {
        match &self.kind {
            ItemKind::MissionQuestion { mission_id, .. }
            | ItemKind::MissionContinue { mission_id, .. } => Some(*mission_id),
            _ => None,
        }
    }
}

fn mission_items(mission: &MissionFacts) -> impl Iterator<Item = (ItemKind, Option<Timestamp>)> {
    let question = mission.questions.first().map(|ask| {
        let kind = ItemKind::MissionQuestion {
            mission_id: mission.id,
            mission_title: mission.title.clone(),
            ask: ask.clone(),
            waiting: mission.questions.len(),
        };
        (kind, Some(ask.asked_at))
    });
    let go_on = mission.continue_ask.as_ref().map(|ask| {
        let (mission_id, mission_title) = (mission.id, mission.title.clone());
        (
            ItemKind::MissionContinue {
                mission_id,
                mission_title,
                ask: ask.clone(),
            },
            None,
        )
    });
    question.into_iter().chain(go_on)
}

/// One board's items, unordered. `cards` may hold more than the ones that wait, and other boards'.
pub fn items(on: BoardContext<'_>, cards: &[Card], now: Timestamp) -> Vec<Item> {
    let board = on.board;
    if board.is_completed() {
        return Vec::new();
    }
    let item = |tier, kind, since| Item {
        board_id: board.id,
        board_name: board.name.clone(),
        tier,
        kind,
        since,
    };
    let own = || cards.iter().filter(|c| c.board_id == board.id);
    let waiting = WaitingAgent::among(own());
    let answerable: HashSet<CardId> = waiting.iter().map(|w| w.card_id).collect();
    let mut out: Vec<Item> = waiting
        .into_iter()
        .map(|w| {
            let since = w.since;
            item(Tier::Blocking, ItemKind::AgentRequest(w), since)
        })
        .collect();
    let started = on.missions.iter().filter(|m| m.is_started());
    out.extend(
        started
            .flat_map(mission_items)
            .map(|(kind, since)| item(Tier::Blocking, kind, since)),
    );
    let asks: Vec<_> = board
        .inbox
        .iter()
        .filter(|i| board.inbox_item_needs_user(i))
        .collect();
    let asked_about: HashSet<CardId> = asks.iter().filter_map(|i| i.linked_card_id()).collect();
    out.extend(asks.into_iter().map(|i| {
        item(
            Tier::Blocking,
            ItemKind::Inbox(i.clone()),
            Some(i.created_at),
        )
    }));
    for card in own().filter(|c| !answerable.contains(&c.id)) {
        let Some(need) = NeedsYou::of(card, on, now) else {
            continue;
        };
        let is_blocking = !need.failed && card.agent.as_ref().is_some_and(|a| a.needs_input());
        // An ask about the card is already listed, can be answered there, and leads to the agent: one row, not two.
        if !is_blocking && asked_about.contains(&card.id) {
            continue;
        }
        let kind = ItemKind::Card {
            card_id: card.id,
            title: card.label(),
            need,
            detail: focus::detail(card, on, now),
        };
        let tier = if is_blocking {
            Tier::Blocking
        } else {
            Tier::Review
        };
        out.push(item(tier, kind, focus::waiting_since(card, board)));
    }
    out
}

/// The items in the order to work them: blocking before review, then by what unblocks most, then the longest wait.
pub fn ordered(mut items: Vec<Item>) -> Vec<Item> {
    // An unknown wait sorts last.
    items.sort_by_key(|i| (i.tier, i.rank(), i.since.is_none(), i.since));
    items
}

/// One board's part of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardGroup {
    pub board_id: BoardId,
    pub board_name: String,
    pub items: Vec<Item>,
}

/// [`ordered`] items by board. Boards come in the order of their most pressing item.
pub fn by_board(ordered: Vec<Item>) -> Vec<BoardGroup> {
    let mut groups: Vec<BoardGroup> = Vec::new();
    for item in ordered {
        if let Some(group) = groups.iter_mut().find(|g| g.board_id == item.board_id) {
            group.items.push(item);
        } else {
            groups.push(BoardGroup {
                board_id: item.board_id,
                board_name: item.board_name.clone(),
                items: vec![item],
            });
        }
    }
    groups
}

/// Which way to step through the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Forward,
    Back,
}

/// The item after (or before) `from`, stopping at the ends. With nothing selected, or the selection gone, the first (or
/// last) item.
pub fn step(from: Option<&ItemId>, items: &[Item], step: Step) -> Option<ItemId> {
    let at = from.and_then(|id| items.iter().position(|i| i.id() == *id));
    let next = match (at, step) {
        (Some(i), Step::Forward) => items.get(i + 1).or(items.last()),
        (Some(i), Step::Back) => items.get(i.saturating_sub(1)),
        (None, Step::Forward) => items.first(),
        (None, Step::Back) => items.last(),
    };
    next.map(Item::id)
}

/// The selection once the list changed: kept while it's there, else the next item that was after it, else the nearest
/// before it.
pub fn resolved_selection(
    current: Option<&ItemId>,
    previous: &[ItemId],
    items: &[Item],
) -> Option<ItemId> {
    let is_listed = |id: &&ItemId| items.iter().any(|i| i.id() == **id);
    let first = || items.first().map(Item::id);
    let Some(current) = current else {
        return first();
    };
    if is_listed(&current) {
        return Some(current.clone());
    }
    let Some(at) = previous.iter().position(|id| id == current) else {
        return first();
    };
    let (before, after) = previous.split_at(at);
    after
        .iter()
        .find(is_listed)
        .or_else(|| before.iter().rev().find(is_listed))
        .cloned()
        .or_else(first)
}

/// "3 blocking work · 2 to review", or `None` with nothing waiting.
pub fn counts_text(items: &[Item]) -> Option<String> {
    let blocking = items.iter().filter(|i| i.tier == Tier::Blocking).count();
    let parts = [
        (blocking, "blocking work"),
        (items.len() - blocking, "to review"),
    ];
    let shown: Vec<_> = parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
    (!shown.is_empty()).then(|| shown.join(" · "))
}

#[cfg(test)]
mod tests;
