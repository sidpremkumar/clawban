//! What the yard's left column lists of a board, in its order: what to do next, the open missions, and the agents.

use std::sync::Arc;

use clawban_domain::board::Board;
use clawban_domain::board::mission_facts::MissionStanding;
use clawban_domain::bridge::focus;
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::MissionPhase;
use clawban_domain::mission::model::{Progress, progress};
use clawban_domain::yard::{AgentGroup, Step, next_steps, ordered_missions};
use clawban_engine::query::{Seen, View};

use super::Yard;
use crate::shell::kept::{AsOf, Kept, Made};
use crate::shell::state::AppState;

/// How many missions "Recently done" lists.
const DONE_SHOWN: usize = 5;

#[derive(Default)]
pub struct Lists {
    /// For the toolbar's button, which other screens show too.
    steps: Kept<(AsOf, BoardId), Vec<Step>>,
    rows: Kept<(AsOf, BoardId), Listing>,
}

impl Lists {
    /// How often each was made: what to do next, and the rows.
    #[cfg(test)]
    pub fn counts(&self) -> [u64; 2] {
        [self.steps.count(), self.rows.count()]
    }
}

pub struct Listing {
    pub missions: Vec<Open>,
    /// The agents that can chat, by what they are up to.
    pub agents: Vec<Group>,
    /// The missions that ended last.
    pub done: Vec<MissionId>,
}

/// A mission under way.
pub struct Open {
    pub id: MissionId,
    pub is_ready: bool,
    /// How many of its cards wait on the user.
    pub waiting: usize,
    pub progress: Progress,
}

pub struct Group {
    pub group: AgentGroup,
    pub agents: Vec<Agent>,
}

pub struct Agent {
    pub card: CardId,
    /// The second line of its row.
    pub detail: Option<String>,
}

impl Listing {
    fn of(view: &View, board: &Board, seen: Seen<'_>) -> Self {
        let facts = view.facts(board, seen);
        let (on, now) = (board.with(&facts), seen.now);
        let cards = view.workspace().cards.on(board.id);
        let missions = view.missions_on(board.id);
        let open = ordered_missions(on, cards, now)
            .into_iter()
            .map(|facts| Open {
                id: facts.id,
                is_ready: facts.standing == MissionStanding::AwaitingApproval,
                waiting: focus::waiting_count(facts, cards, on, now),
                progress: progress(facts.id, cards, board),
            });
        let groups = view.agent_groups_on(board.id, seen).into_iter();
        let agents = groups.map(|each| {
            let is_turn = each.group == AgentGroup::YourTurn;
            let can_chat = |card: &&Card| card.agent.as_ref().is_some_and(|a| a.can_chat());
            let chats = each.cards.into_iter().filter(can_chat);
            let chats: Vec<_> = if is_turn {
                focus::order(chats, on)
            } else {
                chats.collect()
            };
            let agents = chats.into_iter().map(|card| Agent {
                card: card.id,
                detail: if is_turn {
                    Some(focus::detail(card, on, now))
                } else {
                    card.linear_issue().map(|issue| issue.identifier.clone())
                },
            });
            Group {
                group: each.group,
                agents: agents.collect(),
            }
        });
        let ended = missions.iter().filter(|m| m.phase == MissionPhase::Done);
        let mut done: Vec<_> = ended.collect();
        done.sort_by_key(|mission| std::cmp::Reverse(mission.updated_at));
        done.truncate(DONE_SHOWN);
        Self {
            missions: open.collect(),
            agents: agents.filter(|group| !group.agents.is_empty()).collect(),
            done: done.into_iter().map(|mission| mission.id).collect(),
        }
    }
}

/// Both are made again when a board or card changed, and once a minute.
impl AppState {
    /// What waits on the user in a board's yard.
    pub(super) fn yard_steps(&self, view: &Arc<View>, board: &Board) -> Option<Made<Vec<Step>>> {
        let (yard, seen) = (self.screens.get::<Yard>()?, self.seen());
        let from = (AsOf::of(view, seen.now), board.id);
        Some(yard.lists.steps.get(from, |_| {
            let facts = view.facts(board, seen);
            let cards = view.workspace().cards.on(board.id);
            next_steps(board.with(&facts), cards, seen.now)
        }))
    }

    pub(super) fn yard_listing(&self, view: &Arc<View>, board: &Board) -> Option<Made<Listing>> {
        let (yard, seen) = (self.screens.get::<Yard>()?, self.seen());
        let from = (AsOf::of(view, seen.now), board.id);
        let rows = &yard.lists.rows;
        Some(rows.get(from, |_| Listing::of(view, board, seen)))
    }
}
