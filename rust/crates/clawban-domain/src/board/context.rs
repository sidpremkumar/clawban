//! A board together with its missions, which most rules about whose turn it is need.

use std::collections::BTreeMap;

use super::Board;
use super::canvas::Canvas;
use super::mission_facts::MissionFacts;
use crate::card::Card;
use crate::coordinator::{CoordinatorThread, MissionMate, nudge};
use crate::ids::{MissionId, ThreadId};
use crate::time::Timestamp;

/// A board and its missions, in board order.
#[derive(Clone, Copy, Debug)]
pub struct BoardContext<'a> {
    pub board: &'a Board,
    pub missions: &'a [MissionFacts],
}

impl Board {
    /// The board with its missions.
    pub const fn with<'a>(&'a self, missions: &'a [MissionFacts]) -> BoardContext<'a> {
        BoardContext {
            board: self,
            missions,
        }
    }
}

impl<'a> BoardContext<'a> {
    /// The mission with this id.
    pub fn mission(self, id: MissionId) -> Option<&'a MissionFacts> {
        self.missions.iter().find(|m| m.id == id)
    }

    /// The open mission whose own mate is `id` (a thread, or a Rex agent or block).
    pub fn mission_with_mate(self, id: &ThreadId) -> Option<&'a MissionFacts> {
        self.missions
            .iter()
            .find(|m| m.is_open() && m.mate.as_ref().is_some_and(|mate| mate.answers_to(id)))
    }

    /// `id` is the board's captain or minion, or the mate of one of its open missions.
    pub fn is_coordinator(self, id: &ThreadId) -> bool {
        self.coordinator_threads().any(|t| t == id)
    }

    /// The captain's and minion's threads, then the open missions' mates'.
    pub fn coordinator_threads(self) -> impl Iterator<Item = &'a ThreadId> {
        let captain = self.board.captain.as_ref().map(|c| &c.thread.thread_id);
        let minion = self.board.minion.as_ref().map(|m| &m.thread.thread_id);
        let open = self.missions.iter().filter(|m| m.is_open());
        captain
            .into_iter()
            .chain(minion)
            .chain(open.filter_map(|m| m.mate.as_ref().map(|t| &t.thread.thread_id)))
    }

    /// Every coordinator thread and what to call it. Finished missions' mates count, as events for one may still be stuck.
    pub fn coordinator_roles(self) -> BTreeMap<&'a ThreadId, String> {
        let mates = self.missions.iter().filter_map(|m| {
            m.mate
                .as_ref()
                .map(|mate| (&mate.thread.thread_id, format!("mate of \"{}\"", m.title)))
        });
        let minion = self
            .board
            .minion
            .as_ref()
            .map(|m| (&m.thread.thread_id, "minion".to_owned()));
        let captain = self
            .board
            .captain
            .as_ref()
            .map(|c| (&c.thread.thread_id, "captain".to_owned()));
        mates.chain(minion).chain(captain).collect()
    }

    /// The thread to tell about a mission: its own mate, else the board's captain.
    pub fn thread_for_mission(self, id: Option<MissionId>) -> Option<&'a CoordinatorThread> {
        let own = id
            .and_then(|id| self.mission(id))
            .and_then(MissionFacts::live_mate);
        own.map(|m| &m.thread)
            .or(self.board.captain.as_ref().map(|c| &c.thread))
    }

    /// The mate of the open mission `card` belongs to.
    pub fn mission_mate_for(self, card: &Card) -> Option<&'a MissionMate> {
        self.mission(card.mission_id?)
            .filter(|m| m.is_open())?
            .live_mate()
    }

    /// The branch `card`'s worktree starts from when its mission names one.
    pub fn mission_base_branch(self, card: &Card) -> Option<&'a str> {
        let branch = self
            .mission(card.mission_id?)?
            .base_branch
            .as_deref()?
            .trim();
        (!branch.is_empty()).then_some(branch)
    }

    /// The canvas the captain keeps for the whole board.
    pub fn main_canvas(self) -> Option<&'a Canvas> {
        let of_missions: Vec<_> = self
            .missions
            .iter()
            .filter_map(|m| m.canvas_id.as_ref())
            .collect();
        Canvas::main(&self.board.canvases, &of_missions)
    }

    /// "Your turn": the agent handed the work back and no coordinator has it, so the user is asked to act.
    pub fn awaits_user(self, card: &Card, now: Timestamp) -> bool {
        self.board.agent_handed_back(card) && !nudge::coordinator_has_it(card, self, now)
    }

    /// The agent handed the work back and a coordinator has it, not the user.
    pub fn is_with_coordinator(self, card: &Card, now: Timestamp) -> bool {
        self.board.agent_handed_back(card) && nudge::coordinator_has_it(card, self, now)
    }

    /// The card waits on the user: its agent failed, is loop-paused or needs input, or it's their turn.
    pub fn needs_user(self, card: &Card, now: Timestamp) -> bool {
        self.waiting_rank(card, now).is_some()
    }

    /// Failed first, then needs input, then "your turn".
    fn waiting_rank(self, card: &Card, now: Timestamp) -> Option<u8> {
        if self.board.has_failed_agent(card) || self.board.has_loop_paused_agent(card) {
            Some(0)
        } else if card.agent.as_ref()?.needs_input() {
            Some(1)
        } else {
            self.awaits_user(card, now).then_some(2)
        }
    }

    /// The cards that wait on the user, failed or paused first, then those that need input, then "your turn".
    pub fn cards_needing_user(self, cards: &[Card], now: Timestamp) -> Vec<&Card> {
        let mut out: Vec<_> = cards
            .iter()
            .filter_map(|c| Some((self.waiting_rank(c, now)?, c)))
            .collect();
        out.sort_by_key(|(rank, _)| *rank);
        out.into_iter().map(|(_, card)| card).collect()
    }

    /// The board's badge: the inbox items and mission decisions that wait on the user.
    pub fn inbox_needs_user_count(self) -> usize {
        let items = self
            .board
            .inbox
            .iter()
            .filter(|i| self.board.inbox_item_needs_user(i))
            .count();
        items
            + self
                .missions
                .iter()
                .filter(|m| m.is_started())
                .map(|m| m.questions.len())
                .sum::<usize>()
    }
}
