//! Agents across the boards: the sidebar's groups, what waits on the user, and searching them.

use clawban_domain::board::BoardContext;
use clawban_domain::bridge::{self, Item};
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::search::agents::{PastedReference, default_order, results};
use clawban_domain::search::sessions::{Suggestion, SuggestionKind, suggestions};
use clawban_domain::time::Timestamp;
use clawban_domain::yard::AgentGroup;
use clawban_store::workspace::Place;

use super::{Seen, View, scans};

/// The cards of one group of the Agents list, in the order they are stored.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentCards<'v> {
    pub group: AgentGroup,
    pub cards: Vec<&'v Card>,
}

/// What waits on the user everywhere: the menu bar's number and the app's badge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaitingCount {
    pub cards: usize,
    pub inbox: usize,
}

impl WaitingCount {
    pub const fn total(self) -> usize {
        self.cards + self.inbox
    }
}

impl View {
    /// The cards that have an agent, in the order they are stored.
    pub fn cards_with_agents(&self) -> impl Iterator<Item = &Card> {
        self.at(Some(&self.indexes.with_agent))
    }

    /// Agents at work, waiting or just finished, by group. Groups without one are left out.
    pub fn agent_groups(&self, seen: Seen<'_>) -> Vec<AgentCards<'_>> {
        scans::workspace();
        self.grouped(seen, |_| true)
    }

    /// The same for one board.
    pub fn agent_groups_on(&self, board: BoardId, seen: Seen<'_>) -> Vec<AgentCards<'_>> {
        self.grouped(seen, |id| id == board)
    }

    fn grouped(&self, seen: Seen<'_>, takes: impl Fn(BoardId) -> bool) -> Vec<AgentCards<'_>> {
        let mut found: Vec<(Place, AgentGroup)> = Vec::new();
        for board in self.work.boards.iter().filter(|b| takes(b.id)) {
            let places = self.indexes.by_board.get(&board.id);
            let places = places.into_iter().flatten().copied();
            let with_agent: Vec<_> = places
                .filter(|i| self.work.cards[*i].agent.is_some())
                .collect();
            if with_agent.is_empty() {
                continue;
            }
            let facts = self.facts(board, seen);
            let on = board.with(&facts);
            found.extend(with_agent.into_iter().filter_map(|i| {
                let group = AgentGroup::of(&self.work.cards[i], on, seen.now)?;
                Some((i, group))
            }));
        }
        found.sort_by_key(|(i, _)| *i);
        let groups = AgentGroup::ALL.into_iter().map(|group| AgentCards {
            group,
            cards: found
                .iter()
                .filter(|(_, g)| *g == group)
                .map(|(i, _)| &self.work.cards[*i])
                .collect(),
        });
        groups.filter(|g| !g.cards.is_empty()).collect()
    }

    pub(super) fn needing_user_on(&self, on: BoardContext<'_>, now: Timestamp) -> Vec<CardId> {
        let cards = on.cards_needing_user(self.work.cards.on(on.board.id), now);
        cards.into_iter().map(|c| c.id).collect()
    }

    /// Every card that waits on the user, on any board: failed first, then a question, then "your turn".
    pub fn cards_needing_user(&self, seen: Seen<'_>) -> Vec<&Card> {
        let groups = self.agent_groups(seen);
        let wanted = |g: &&AgentCards<'_>| {
            matches!(
                g.group,
                AgentGroup::Failed | AgentGroup::NeedsInput | AgentGroup::YourTurn
            )
        };
        let cards = groups.iter().filter(wanted).flat_map(|g| g.cards.clone());
        cards.collect()
    }

    /// The cards whose agent asked something.
    pub fn cards_needing_input(&self) -> impl Iterator<Item = &Card> {
        let asks = |c: &&Card| c.agent.as_ref().is_some_and(CardAgent::needs_input);
        self.cards_with_agents().filter(asks)
    }

    pub fn waiting_count(&self, seen: Seen<'_>) -> WaitingCount {
        WaitingCount {
            cards: self.cards_needing_user(seen).len(),
            inbox: self.inbox().iter().filter(|row| row.needs_user).count(),
        }
    }

    /// The Bridge: everything that waits on the user, from every open board, in the order to take it in.
    pub fn bridge(&self, seen: Seen<'_>) -> Vec<Item> {
        let mut items = Vec::new();
        for board in self.boards().into_iter().filter(|b| !b.is_completed()) {
            let facts = self.facts(board, seen);
            items.extend(bridge::items(
                board.with(&facts),
                self.work.cards.on(board.id),
                seen.now,
            ));
        }
        bridge::ordered(items)
    }

    /// The cards with an agent in the order a search shows them: those in flight, then the rest by recency.
    fn search_order(&self, seen: Seen<'_>) -> Vec<&Card> {
        let in_flight = self.agent_groups(seen).into_iter().flat_map(|g| g.cards);
        default_order(in_flight.collect(), &self.work.cards)
    }

    /// ⌘K: cards with an agent that match.
    pub fn search_agents(&self, query: &str, seen: Seen<'_>) -> Vec<&Card> {
        let name = |id| self.board(id).map(|b| b.name.as_str());
        results(query, self.search_order(seen), name)
    }

    /// Sessions a new session's prompt seems to be about.
    pub fn existing_sessions(&self, prompt: &str, seen: Seen<'_>) -> Vec<Suggestion> {
        suggestions(prompt, &self.search_order(seen))
    }

    /// The card whose agent opened the pull request the prompt is a link to.
    pub fn session_for_pasted_pr(&self, prompt: &str, seen: Seen<'_>) -> Option<&Card> {
        match PastedReference::parse(prompt)? {
            PastedReference::PullRequest(_) => {}
            PastedReference::Linear(_) => return None,
        }
        let mut found = self.existing_sessions(prompt, seen).into_iter();
        let session = found.find(|s| s.kind == SuggestionKind::PullRequest)?;
        self.card(session.card_id)
    }
}
