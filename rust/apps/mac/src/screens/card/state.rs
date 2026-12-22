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
/// How long typing rests before it is saved, in seconds.
pub const PAUSE: f64 = 0.3;

#[derive(Default)]
pub struct CardPanel {
    /// The card the rest is about.
    of: Option<CardId>,
    /// The title and notes while they are being edited. Otherwise the card's own are shown.
    pub title: Option<TextEdit>,
    pub notes: Option<TextEdit>,
    /// The title and the notes as they were when their editing began, or when they were last saved. What differs was typed
    /// since; the card itself may have been changed by someone else.
    saved: (String, String),
    /// When what is typed is saved, on the window's clock.
    save_at: Option<f64>,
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

    fn saved_mut(&mut self, which: Draft) -> &mut String {
        match which {
            Draft::Title => &mut self.saved.0,
            Draft::Notes => &mut self.saved.1,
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

    /// The same to change. Another card starts afresh, with what was typed for the last one saved.
    pub fn card_panel_mut(&mut self, card: CardId) -> &mut CardPanel {
        if self.card_panel(card).is_none() {
            if let Some(edit) = self.unsaved_card_text() {
                self.quietly(edit);
            }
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
        let panel = self.card_panel_mut(card);
        if panel.draft(which).is_none() {
            panel.saved_mut(which).clone_from(&own);
        }
        panel
            .draft_mut(which)
            .get_or_insert_with(|| TextEdit::new(own))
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
        let is_changed = |which, saved: &String| {
            let draft = panel.draft(which);
            draft.is_some_and(|edit| edit.text != *saved)
        };
        let view = self.view();
        let card = view.as_ref().and_then(|view| view.card(card));
        let is_to_start = card.is_some_and(|card| card.agent.is_none());
        is_changed(Draft::Title, &panel.saved.0)
            || is_changed(Draft::Notes, &panel.saved.1)
            || (is_to_start && is_typed(&panel.start.extra))
    }

    /// What was typed and isn't on the card yet. A card keeps its title while the field is empty.
    fn unsaved_card_text(&self) -> Option<CardCommand> {
        let panel = self.screens.get::<CardPanel>()?;
        let id = panel.of?;
        self.view()?.card(id)?;
        let typed = |edit: &Option<TextEdit>, saved: &String| {
            let text = edit.as_ref()?.text.to_string();
            (text != *saved).then_some(text)
        };
        let title = typed(&panel.title, &panel.saved.0).filter(|text| !text.trim().is_empty());
        let notes = typed(&panel.notes, &panel.saved.1);
        let fields: Vec<_> = (title.map(CardField::Title).into_iter())
            .chain(notes.map(CardField::Notes))
            .collect();
        (!fields.is_empty()).then_some(CardCommand::Edit(id, fields))
    }

    /// Something was typed: it is saved once the typing rests.
    pub fn save_card_text_soon(&mut self, card: CardId, tx: &mut Tx) {
        if self.card_panel(card).is_some() {
            let at = tx.clock() + PAUSE;
            self.card_panel_mut(card).save_at = Some(at);
            tx.wake_at(at);
        }
    }

    /// Saves what was typed when it is time to.
    pub fn poll_card_text(&mut self, now: f64, tx: &mut Tx) -> bool {
        let panel = self.screens.get::<CardPanel>();
        let is_due = panel.is_some_and(|panel| panel.save_at.is_some_and(|at| now >= at));
        if is_due {
            self.save_card_text(tx);
        }
        is_due
    }

    /// Saves what was typed now, for whatever needs the card as the user sees it.
    pub fn save_card_text(&mut self, tx: &mut Tx) {
        let edit = self.unsaved_card_text();
        let Some(panel) = self.screens.get_mut::<CardPanel>() else {
            return;
        };
        panel.save_at = None;
        if let Some(CardCommand::Edit(card, fields)) = edit {
            for field in &fields {
                match field {
                    CardField::Title(text) => panel.saved.0.clone_from(text),
                    CardField::Notes(text) => panel.saved.1.clone_from(text),
                    _ => {}
                }
            }
            self.apply(CardCommand::Edit(card, fields), tx);
        }
    }

    /// The user is done with a field.
    pub fn end_card_draft(&mut self, card: CardId, which: Draft, tx: &mut Tx) {
        if self.card_panel(card).is_some() {
            self.save_card_text(tx);
            *self.card_panel_mut(card).draft_mut(which) = None;
        }
    }

    /// Ends what was typed for a card that isn't on show any more.
    pub fn end_closed_card(&mut self, tx: &mut Tx) {
        let panel = self.screens.get::<CardPanel>();
        let closed = panel.and_then(|panel| panel.of.filter(|of| self.card != Some(*of)));
        if let Some(card) = closed {
            self.end_card_draft(card, Draft::Title, tx);
            self.end_card_draft(card, Draft::Notes, tx);
        }
    }
}
