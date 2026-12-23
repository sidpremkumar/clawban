//! The state a command works on: a copy, which becomes the state once the command went through.

use std::collections::{HashMap, HashSet};

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CanvasId, CardId, MissionId};
use clawban_domain::mission::model::{Mission, board_filter};
use clawban_domain::time::Timestamp;
use clawban_integrations::linear::dates::LocalTime;
use clawban_store::files::{FileError, Files};
use clawban_store::seed::Seed;
use clawban_store::settings::Settings;
use clawban_store::settings::ui_state::{CaptainPanel, UiState};
use clawban_store::workspace::Workspace;

use crate::command::CommandError;
use crate::events::Errand;

pub(crate) struct Draft<'a> {
    pub work: Workspace,
    pub settings: Settings,
    pub ui: UiState,
    pub now: Timestamp,
    pub zone: &'a dyn LocalTime,
    pub seed: &'a mut Seed,
    pub errands: Vec<Errand>,
    /// See [`Outcome::told`](crate::command::Outcome::told).
    pub told: Vec<String>,
    pub files: FileChanges,
    /// Whoever had a token on them loses it once the change is made.
    pub deleted_boards: Vec<BoardId>,
    /// The change comes from Linear, so it isn't pushed back.
    pub is_sync: bool,
}

/// Files to write before the change is made, and to remove once it is.
#[derive(Default)]
pub(crate) struct FileChanges {
    pub canvas_pages: Vec<(CanvasId, String)>,
    pub icons: Vec<(String, Vec<u8>)>,
    pub old_canvas_pages: Vec<CanvasId>,
    pub old_icons: Vec<String>,
}

impl FileChanges {
    pub(super) fn write(&self, files: &Files) -> Result<(), FileError> {
        for (id, page) in &self.canvas_pages {
            files.write_canvas(id, page)?;
        }
        for (name, image) in &self.icons {
            files.write_icon(name, image)?;
        }
        Ok(())
    }

    pub(super) fn remove(&self, files: &Files) {
        for id in &self.old_canvas_pages {
            files.remove_canvas(id);
        }
        for name in &self.old_icons {
            files.remove_icon(name);
        }
    }
}

impl Draft<'_> {
    pub fn board(&self, id: BoardId) -> Result<&Board, CommandError> {
        self.work.boards.get(id).ok_or(CommandError::BoardGone)
    }

    pub fn board_mut(&mut self, id: BoardId) -> Result<&mut Board, CommandError> {
        self.work.boards.get_mut(id).ok_or(CommandError::BoardGone)
    }

    pub fn card(&self, id: CardId) -> Result<&Card, CommandError> {
        self.work.cards.get(id).ok_or(CommandError::CardGone)
    }

    /// Changes a card and returns what `change` does.
    pub fn edit_card<T>(
        &mut self,
        id: CardId,
        change: impl FnOnce(&mut Card) -> T,
    ) -> Result<T, CommandError> {
        let changed = self.work.cards.edit(id, change);
        changed.ok_or(CommandError::CardGone)
    }

    /// Puts an edited card back in its place.
    pub fn put(&mut self, card: Card) {
        self.work.cards.put(card);
    }

    pub fn mission(&self, board: BoardId, id: MissionId) -> Result<&Mission, CommandError> {
        let found = self.work.missions_on(board).iter().find(|m| m.id == id);
        found.ok_or(CommandError::MissionGone)
    }

    pub fn mission_mut(
        &mut self,
        board: BoardId,
        id: MissionId,
    ) -> Result<&mut Mission, CommandError> {
        let list = self.work.missions.get_mut(&board);
        let found = list.and_then(|list| list.edit().iter_mut().find(|m| m.id == id));
        found.ok_or(CommandError::MissionGone)
    }

    /// Changes how a board's captain panel is left. One that is as a new board's isn't kept.
    pub fn panel(&mut self, board: BoardId, change: impl FnOnce(&mut CaptainPanel)) {
        let panels = &mut self.ui.boards.captain_panels;
        let mut panel = panels.remove(&board).unwrap_or_default();
        change(&mut panel);
        if !panel.open && !panel.shipping_yard {
            // The Captain button opens the captain again.
            panel.agent_card = None;
        }
        if panel != CaptainPanel::default() {
            panels.insert(board, panel);
        }
    }

    /// What follows from the changes, whichever command made them.
    pub(super) fn finish(&mut self, before: &Workspace) {
        self.drop_ended_filters();
        if !self.is_sync {
            self.push_what_linear_lacks(before);
        }
    }

    /// A mission that is over, or gone, no longer narrows its board.
    fn drop_ended_filters(&mut self) {
        let panels = &self.ui.boards.captain_panels;
        let ended = |(id, panel): (&BoardId, &CaptainPanel)| {
            let missions = self.work.missions_on(*id);
            let is_over = board_filter(panel.filter_mission, missions).is_none();
            (panel.filter_mission.is_some() && is_over).then_some(*id)
        };
        let ended: Vec<_> = panels.iter().filter_map(ended).collect();
        for board in ended {
            self.panel(board, |p| p.filter_mission = None);
        }
    }

    fn push_what_linear_lacks(&mut self, before: &Workspace) {
        let changed = self.work.cards.changed_since(&before.cards);
        let old = changed.iter().flat_map(|(was, _)| was.iter());
        let old: HashMap<_, _> = old.map(|c| (c.id, c)).collect();
        let is_new = |card: &&Card| {
            let was = old.get(&card.id);
            (card.dirty || card.pending_archive)
                && was.is_none_or(|was| was != card && says_something_new(was, card))
        };
        let with_cards: HashSet<_> = changed
            .iter()
            .flat_map(|(_, now)| now.iter())
            .filter(is_new)
            .map(|c| c.board_id)
            .collect();
        let boards = self.work.boards.iter().filter(|b| b.linear.is_some());
        let due =
            boards.filter(|b| with_cards.contains(&b.id) || self.has_new_missions_for(b, before));
        let due: Vec<_> = due.map(|b| Errand::PushToLinear(b.id)).collect();
        self.errands.extend(due);
    }

    fn has_new_missions_for(&self, board: &Board, before: &Workspace) -> bool {
        let link = board.linear.as_ref();
        if link.is_none_or(|l| l.project_id.is_none()) {
            return false;
        }
        let old = before.missions_on(board.id);
        self.work
            .missions_on(board.id)
            .iter()
            .filter(|m| m.sync_to_linear)
            .any(|m| {
                old.iter().find(|o| o.id == m.id).is_none_or(|o| {
                    (&o.title, &o.goal, o.phase, o.sync_to_linear)
                        != (&m.title, &m.goal, m.phase, true)
                })
            })
    }
}

/// The card says something Linear has to hear, and not only how its agent is doing.
fn says_something_new(was: &Card, card: &Card) -> bool {
    let said = |c: &Card| {
        (
            (c.dirty, c.pending_archive, c.board_id, c.column_id),
            (c.title.clone(), c.notes.clone(), c.priority, c.due_date),
        )
    };
    said(was) != said(card)
}
