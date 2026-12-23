//! What of the inbox is unfolded. What is typed into its forms is kept with the Bridge's, which has the same ones.

use std::sync::Arc;

use clawban_domain::board::Board;
use clawban_domain::bridge::WaitingAgent;
use clawban_domain::ids::BoardId;
use clawban_engine::query::View;

use super::counts::Places;
use crate::shell::kept::{Kept, Made, Same};
use crate::shell::state::AppState;

#[derive(Default)]
pub struct Inbox {
    /// The tray over the captain's chat.
    pub is_open: bool,
    /// The resolved items in the tab.
    pub shows_resolved: bool,
    /// The tab shows the message board instead of what waits on the user.
    pub shows_posts: bool,
    last: Kept<(Same<View>, BoardId), Listed>,
}

/// What waits in a board's inbox.
pub struct Listed {
    pub waiting: Vec<WaitingAgent>,
    pub items: Places,
}

impl Inbox {
    /// Listed again when a board or card changed.
    pub fn listed(&self, view: &Arc<View>, board: &Board) -> Made<Listed> {
        self.last.get((Same::of(view), board.id), |_| Listed {
            waiting: WaitingAgent::among(view.cards_on(board.id)),
            items: Places::of(board),
        })
    }

    /// How often it was listed.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.last.count()
    }
}

impl AppState {
    pub fn inbox(&self) -> Option<&Inbox> {
        self.screens.get()
    }

    pub fn inbox_mut(&mut self) -> &mut Inbox {
        let Some(inbox) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        inbox
    }
}
