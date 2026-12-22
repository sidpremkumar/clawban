//! What the panel keeps for itself: what is unfolded, and what is typed.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::ids::CardId;
use clawban_domain::pr::list::PrFilter;
use clawban_engine::command::{CardCommand, CardField};
use clawban_integrations::t3::models::ModelSelection;
use rune::{TextEdit, Tx};
use rune_kit::DatePickerState;

use super::found::Found;
use crate::shell::drafts::is_typed;
use crate::shell::state::AppState;

/// How many more pull requests each "Show more" adds.
pub const WINDOW: usize = 40;

#[derive(Default)]
pub struct CardPanel {
    /// The card the rest is about.
    of: Option<CardId>,
    /// The title and notes while they are being edited. Otherwise the card's own are shown.
    pub title: Option<TextEdit>,
    pub notes: Option<TextEdit>,
    pub notes_open: bool,
    pub reply_open: bool,
    /// The request under a stuck loop.
    pub request_open: bool,
    pub is_due_open: bool,
    /// The month and day the calendar is on. The picker writes here once more after a day is picked.
    pub due: Option<DatePickerState>,
    pub pulls: Pulls,
    pub start: Start,
}

/// How the list of pull requests is looked at.
pub struct Pulls {
    pub wide: bool,
    pub filter: PrFilter,
    pub query: TextEdit,
    /// How many rows are built.
    pub limit: usize,
}

impl Default for Pulls {
    fn default() -> Self {
        Self {
            wide: false,
            filter: PrFilter::All,
            query: TextEdit::default(),
            limit: WINDOW,
        }
    }
}

/// How the agent is to start.
#[derive(Default)]
pub struct Start {
    pub options_open: bool,
    pub extra: TextEdit,
    /// `None` leaves it to the board.
    pub worktree: Option<bool>,
    /// The runtime picked for a card that has none by its board.
    pub runtime: Option<RuntimeKind>,
    /// `None` is the default.
    pub model: Option<ModelSelection>,
    /// The card's own words are the prompt, not its Linear ticket.
    pub skips_ticket: bool,
    /// The ticket is being fetched.
    pub is_fetching: bool,
    pub ticket_error: Option<String>,
    /// Why the folder picked isn't one to work in.
    pub repo_error: Option<String>,
    /// `None` until it is read.
    pub found: Option<Found>,
}

/// A text of the card that can be edited in the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draft {
    Title,
    Notes,
}

impl CardPanel {
    pub fn draft(&self, which: Draft) -> Option<&TextEdit> {
        match which {
            Draft::Title => self.title.as_ref(),
            Draft::Notes => self.notes.as_ref(),
        }
    }

    pub fn draft_mut(&mut self, which: Draft) -> &mut Option<TextEdit> {
        match which {
            Draft::Title => &mut self.title,
            Draft::Notes => &mut self.notes,
        }
    }
}

impl AppState {
    /// What the panel keeps about a card, if it was touched.
    pub fn card_panel(&self, card: CardId) -> Option<&CardPanel> {
        let panel = self.screens.get::<CardPanel>()?;
        (panel.of == Some(card)).then_some(panel)
    }

    /// The same to change. Another card starts afresh.
    pub fn card_panel_mut(&mut self, card: CardId) -> &mut CardPanel {
        if self.card_panel(card).is_none() {
            self.screens.insert(CardPanel {
                of: Some(card),
                ..CardPanel::default()
            });
        }
        match self.screens.get_mut::<CardPanel>() {
            Some(panel) => panel,
            None => unreachable!("it was just put there"),
        }
    }

    /// The text being edited, which starts as the card's own.
    pub fn card_draft(&mut self, card: CardId, which: Draft) -> &mut TextEdit {
        let own = self.card_text(card, which);
        let draft = self.card_panel_mut(card).draft_mut(which);
        draft.get_or_insert_with(|| TextEdit::new(own))
    }

    pub fn card_text(&self, card: CardId, which: Draft) -> String {
        let view = self.view();
        let card = view.as_ref().and_then(|view| view.card(card));
        card.map_or_else(String::new, |card| match which {
            Draft::Title => card.title.clone(),
            Draft::Notes => card.notes.clone(),
        })
    }

    /// Whether the card on show has words in it that aren't saved, or that wait for its agent to start.
    pub(super) fn has_card_draft(&self) -> bool {
        let Some((card, panel)) = self
            .card
            .and_then(|card| Some((card, self.card_panel(card)?)))
        else {
            return false;
        };
        let is_changed = |which| {
            let draft = panel.draft(which);
            draft.is_some_and(|edit| *edit.text != *self.card_text(card, which))
        };
        let view = self.view();
        let card = view.as_ref().and_then(|view| view.card(card));
        let is_to_start = card.is_some_and(|card| card.agent.is_none());
        is_changed(Draft::Title)
            || is_changed(Draft::Notes)
            || (is_to_start && is_typed(&panel.start.extra))
    }

    /// Saves what is typed so far. A card keeps its title while the field is empty.
    pub fn save_card_draft(&mut self, card: CardId, which: Draft, tx: &mut Tx) {
        let panel = self.card_panel(card);
        let Some(typed) = panel.and_then(|p| p.draft(which)) else {
            return;
        };
        let typed = typed.text.to_string();
        let is_blank_title = which == Draft::Title && typed.trim().is_empty();
        if is_blank_title || typed == self.card_text(card, which) {
            return;
        }
        let field = match which {
            Draft::Title => CardField::Title(typed),
            Draft::Notes => CardField::Notes(typed),
        };
        self.apply(CardCommand::Edit(card, vec![field]), tx);
    }

    /// The user is done with a field.
    pub fn end_card_draft(&mut self, card: CardId, which: Draft, tx: &mut Tx) {
        self.save_card_draft(card, which, tx);
        if self.card_panel(card).is_some() {
            *self.card_panel_mut(card).draft_mut(which) = None;
        }
    }
}
