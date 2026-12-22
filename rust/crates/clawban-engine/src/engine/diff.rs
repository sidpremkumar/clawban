//! Which parts of the state a command changed. Comparing the state before and after means no command can forget to
//! tell.

use std::collections::{BTreeSet, HashMap};

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::ids::BoardId;
use clawban_store::settings::Settings;
use clawban_store::settings::ui_state::{BoardStates, CaptainPanel, UiState};
use clawban_store::workspace::Workspace;

use crate::events::Change;

#[derive(Clone, Copy)]
pub(super) struct State<'a> {
    work: &'a Workspace,
    settings: &'a Settings,
    ui: &'a UiState,
}

impl<'a> State<'a> {
    pub(super) const fn of(work: &'a Workspace, settings: &'a Settings, ui: &'a UiState) -> Self {
        Self { work, settings, ui }
    }
}

/// What to read again, each part once. Only what the two don't share is compared.
pub(super) fn changes(old: State<'_>, new: State<'_>) -> Vec<Change> {
    let mut out = BTreeSet::new();
    boards(old.work, new.work, &mut out);
    cards(&new.work.cards.changed_since(&old.work.cards), &mut out);
    missions(old.work, new.work, &mut out);
    if old.settings != new.settings {
        out.insert(Change::SettingsChanged);
    }
    view_state(old.ui, new.ui, &mut out);
    out.into_iter().collect()
}

fn boards(old: &Workspace, new: &Workspace, out: &mut BTreeSet<Change>) {
    /// What the list of boards goes by.
    fn listed(b: &Board) -> impl PartialEq {
        let linked = b.linear.as_ref().map(|l| l.project_id.clone());
        (b.id, b.section_id, b.completed_at, b.sort_order, linked)
    }
    let is_same_list = old.sections == new.sections
        && old
            .boards
            .iter()
            .map(listed)
            .eq(new.boards.iter().map(listed));
    if !is_same_list {
        out.insert(Change::BoardsChanged);
    }
    for (was, board) in new.boards.changed_since(&old.boards) {
        let Some(was) = was else {
            out.extend([
                Change::BoardChanged(board.id),
                Change::InboxChanged(board.id),
            ]);
            continue;
        };
        if was == board {
            continue;
        }
        if was.inbox != board.inbox {
            out.insert(Change::InboxChanged(board.id));
        }
        let rest = |b: &Board| Board {
            inbox: Vec::new(),
            ..b.clone()
        };
        if rest(was) != rest(board) {
            out.insert(Change::BoardChanged(board.id));
        }
    }
    let gone = old.boards.iter().filter(|b| new.boards.get(b.id).is_none());
    out.extend(gone.flat_map(|b| [Change::BoardChanged(b.id), Change::InboxChanged(b.id)]));
}

/// `boards` are those whose cards may have changed, with the cards they had and have.
fn cards(boards: &[(&[Card], &[Card])], out: &mut BTreeSet<Change>) {
    let old = boards.iter().flat_map(|(old, _)| old.iter());
    let mut left: HashMap<_, _> = old.map(|c| (c.id, c)).collect();
    for card in boards.iter().flat_map(|(_, new)| new.iter()) {
        let Some(was) = left.remove(&card.id) else {
            out.extend([
                Change::CardChanged(card.id),
                Change::CardsChanged(card.board_id),
            ]);
            continue;
        };
        if was == card {
            continue;
        }
        let place = |c: &Card| (c.board_id, c.column_id, c.pending_archive, c.mission_id);
        let is_moved =
            place(was) != place(card) || was.sort_order.total_cmp(&card.sort_order).is_ne();
        if is_moved {
            out.extend([was, card].map(|c| Change::CardsChanged(c.board_id)));
        }
        let content = |c: &Card| Card {
            sort_order: 0.0,
            ..c.clone()
        };
        if content(was) != content(card) {
            out.insert(Change::CardChanged(card.id));
        }
    }
    for gone in left.values() {
        out.extend([
            Change::CardChanged(gone.id),
            Change::CardsChanged(gone.board_id),
        ]);
    }
}

fn missions(old: &Workspace, new: &Workspace, out: &mut BTreeSet<Change>) {
    let boards: BTreeSet<&BoardId> = old.missions.keys().chain(new.missions.keys()).collect();
    let changed =
        boards
            .into_iter()
            .filter(|id| match (old.missions.get(id), new.missions.get(id)) {
                // Sees at once that nobody touched them.
                (Some(old), Some(new)) => old != new,
                _ => old.missions_on(**id) != new.missions_on(**id),
            });
    out.extend(changed.map(|id| Change::MissionsChanged(*id)));
}

fn view_state(old: &UiState, new: &UiState, out: &mut BTreeSet<Change>) {
    let (was, now) = (&old.boards.captain_panels, &new.boards.captain_panels);
    let boards: BTreeSet<&BoardId> = was.keys().chain(now.keys()).collect();
    for id in boards {
        let panel = |all: &BoardStates| all.captain_panels.get(id).cloned().unwrap_or_default();
        let (was, now) = (panel(&old.boards), panel(&new.boards));
        if was.width != now.width {
            out.insert(Change::PanelResized(*id));
        }
        let rest = |p: CaptainPanel| CaptainPanel { width: None, ..p };
        if rest(was) != rest(now) {
            out.insert(Change::PanelChanged(*id));
        }
    }
    let rest = |ui: &UiState| {
        let mut ui = ui.clone();
        ui.boards.captain_panels.clear();
        ui
    };
    if rest(old) != rest(new) {
        out.insert(Change::ViewStateChanged);
    }
}
