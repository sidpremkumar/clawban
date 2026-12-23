//! What the sidebar lists: the boards in their order, what each one's row says, and the agents over all of them.

#[cfg(test)]
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::yard::AgentGroup;
use clawban_engine::query::{BoardList, Seen, View};

use super::{agents, boards};
use crate::shell::kept::{AsOf, Kept, Made};
use crate::shell::state::AppState;

/// What was listed last.
#[derive(Default)]
pub struct Lists {
    last: Kept<Sources, Listing>,
    /// How many agents' rows were built.
    #[cfg(test)]
    pub built: Cell<usize>,
}

impl Lists {
    /// How often it was listed.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.last.count()
    }
}

#[derive(PartialEq)]
struct Sources {
    boards: AsOf,
    /// The completed boards are unfolded. While they aren't, nothing is worked out for them.
    shows_completed: bool,
}

pub struct Listing {
    pub boards: BoardList,
    /// What the row of each board says.
    pub says: HashMap<BoardId, boards::Says>,
    pub agents: Vec<Group>,
}

/// Agents that are up to the same.
pub struct Group {
    pub group: AgentGroup,
    pub agents: Vec<Agent>,
}

pub struct Agent {
    pub key: Rc<str>,
    pub card: CardId,
    /// The open pull requests to review.
    pub reviews: Vec<String>,
}

impl Listing {
    fn of(view: &View, seen: Seen<'_>, shows_completed: bool) -> Self {
        let boards = view.board_list();
        let sections = boards.sections.iter().flat_map(|(_, boards)| boards);
        let completed = boards.completed.iter().filter(|_| shows_completed);
        let shown = boards.personal.iter().chain(&boards.linked);
        let shown = shown.chain(sections).chain(completed);
        let says =
            shown.filter_map(|id| Some((*id, boards::Says::of(view.board_summary(*id, seen)?))));
        let says = says.collect();
        let agent = |id: CardId| Agent {
            key: agents::row_key(id).into(),
            card: id,
            reviews: agents::to_review(view, id),
        };
        let groups = view.agent_groups(seen).into_iter().map(|each| Group {
            group: each.group,
            agents: each.cards.iter().map(|card| agent(card.id)).collect(),
        });
        Self {
            agents: groups.collect(),
            says,
            boards,
        }
    }
}

impl AppState {
    /// Listed again when a board or card changed, and once a minute.
    pub(super) fn sidebar_listing(&self, view: &Arc<View>) -> Made<Listing> {
        let seen = self.seen();
        let from = Sources {
            boards: AsOf::of(view, seen.now),
            shows_completed: !self.ui().collapsed.completed_boards,
        };
        let lists = &self.sidebar.lists;
        lists
            .last
            .get(from, |from| Listing::of(view, seen, from.shows_completed))
    }
}
