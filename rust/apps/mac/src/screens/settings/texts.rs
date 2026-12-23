//! The settings that are typed. They are saved a moment after the last key, and when the window or its page closes.

use clawban_store::settings::{CaptainSettings, DueToday, GrafanaSettings, Links, Settings};
use rune::{El, TextEdit, Tx};

use super::group::change;
use super::{form, state};
use crate::shell::state::AppState;

/// How long after the last key, in seconds.
const PAUSE: f64 = 0.4;

/// What is typed and what is saved of it.
#[derive(Debug, Default)]
pub(super) struct Text {
    pub edit: TextEdit,
    saved: String,
}

impl Text {
    fn new(saved: &str) -> Self {
        Self {
            edit: TextEdit::new(saved),
            saved: saved.to_owned(),
        }
    }

    /// The text, once for each change of it.
    fn changed(&mut self) -> Option<String> {
        if self.edit.text == self.saved {
            return None;
        }
        self.saved.clone_from(&self.edit.text);
        Some(self.saved.clone())
    }
}

#[derive(Debug, Default)]
pub(super) struct Texts {
    pub captain: Text,
    pub due_today: Text,
    pub template: Text,
    pub grafana: Text,
    /// When what was typed is saved, on the window's clock.
    save_at: Option<f64>,
}

impl Texts {
    pub fn of(settings: &Settings) -> Self {
        Self {
            captain: Text::new(&settings.captain.instructions),
            due_today: Text::new(&settings.due_today.instructions),
            template: Text::new(&settings.links.pull_request_template),
            grafana: Text::new(&settings.grafana.url),
            save_at: None,
        }
    }
}

/// Goes beside a field: hears that `edit` changed and has it saved.
pub(super) fn watch(key: &str, edit: &TextEdit) -> El {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let mut hash = DefaultHasher::new();
    edit.text.hash(&mut hash);
    let what = format!("{key}-{:x}", hash.finish());
    form::on_new(&what, |app: &mut AppState, tx| save_soon(app, tx))
}

pub(super) fn save_soon(app: &mut AppState, tx: &mut Tx) {
    let at = tx.clock() + PAUSE;
    state(app).texts.save_at = Some(at);
    tx.wake_at(at);
}

/// Saves when it is time to.
pub(super) fn poll(app: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let due = state(app).texts.save_at.is_some_and(|at| now >= at);
    if due {
        save(app, tx);
    }
    due
}

/// Saves everything typed.
pub(super) fn save(app: &mut AppState, tx: &mut Tx) {
    let texts = &mut state(app).texts;
    texts.save_at = None;
    let captain = texts.captain.changed();
    let due_today = texts.due_today.changed();
    let template = texts.template.changed();
    let grafana = texts.grafana.changed();
    if let Some(text) = captain {
        change(app, tx, |g: &mut CaptainSettings| g.instructions = text);
    }
    if let Some(text) = due_today {
        change(app, tx, |g: &mut DueToday| g.instructions = text);
    }
    if let Some(text) = template {
        change(app, tx, |g: &mut Links| g.pull_request_template = text);
    }
    if let Some(text) = grafana {
        change(app, tx, |g: &mut GrafanaSettings| g.url = text);
    }
    super::reviews::save(app, tx);
}
