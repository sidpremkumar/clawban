//! The card panel: a card's title and facts, its agent and what can be done about it, its pull requests and notes.

mod agent;
mod cta;
mod due;
mod found;
mod from_ticket;
#[cfg(test)]
mod goldens;
#[cfg(test)]
pub mod hands;
mod header;
pub mod labels;
mod menu;
mod meta;
mod model;
mod notes;
mod parts;
mod place;
mod pulls;
mod scenes;
mod sheet;
mod start;
#[cfg(test)]
mod start_tests;
mod state;
#[cfg(test)]
mod tests;
pub mod thread;
pub mod ticket;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_engine::query::CardDetail;
use clawban_kit::theme::Theme;
use rune::{Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el};

use self::cta::{PrimaryCta, primary, shows_request};
use super::Screen;
use super::board::words::Now;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    init: pulls::init,
    has_draft: AppState::has_card_draft,
    scenes: scenes::ALL,
    poll: |app, now, tx| app.poll_card_text(now, tx),
    ..Screen::new(Route::Card, ("card", "Card"), view)
};

/// What every section of the panel is drawn from.
struct Shown<'a> {
    app: &'a AppState,
    theme: &'a Theme,
    detail: &'a CardDetail<'a>,
    now: Now,
    /// Where an agent starts.
    runtime: RuntimeKind,
    cta: PrimaryCta,
    /// The agent finished and the next step is the user's.
    is_turn: bool,
    /// The agent finished and the captain hears of it first.
    is_with_captain: bool,
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let panel = col().key("card-screen").w_full().h_full();
    let (Some(data), Some(id)) = (app.view(), app.card) else {
        return panel;
    };
    let Some(detail) = data.card_detail(id, app.seen_here()) else {
        return panel;
    };
    let (card, now) = (detail.card, Now::of(app));
    let facts = data.facts(detail.board, app.seen_here());
    let on = detail.board.with(&facts);
    let (runtime, _) = place::runtime(app, id, &detail.workspace);
    let shown = Shown {
        app,
        theme: &theme,
        detail: &detail,
        now,
        runtime,
        cta: primary(card, detail.board, runtime),
        is_turn: on.awaits_user(card, now.at),
        is_with_captain: on.is_with_coordinator(card, now.at),
    };
    let mut layer = Vec::new();
    let agent = match &card.agent {
        Some(agent) => agent::view(&shown, agent),
        None => start::view(&shown),
    };
    // What is over a field may come and go while it has the keyboard.
    let agent =
        (!agent.is_empty()).then(|| col().key("card-agent").w_full().gap(10.0).children(agent));
    let sections = col()
        .w_full()
        .shrink_by(0.0)
        .gap(10.0)
        .padding(12.0)
        .child(header::view(app, &theme, &detail, shown.is_turn).key("card-header"))
        .children(agent)
        .child(meta::view(&shown, &mut layer).key("card-facts"))
        .children(pulls::view(&shown).map(|pulls| pulls.key("card-prs")))
        .child(notes::view(&shown).key("card-notes"));
    let resets = resets_loop(&shown);
    panel
        .on_key(move |app: &mut AppState, event: &KeyEvent, tx: &mut Tx| {
            press_key(app, event, resets, tx)
        })
        .child(focuses(&shown))
        .child(
            col()
                .key(format!("card-scroll-{id}"))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(sections),
        )
        .children(layer)
}

/// ⌘⇧⏎ resets a stuck loop while something else has the filled button.
fn resets_loop(shown: &Shown<'_>) -> Option<clawban_domain::ids::CardId> {
    let agent = shown.detail.card.agent.as_ref()?;
    let is_stuck = agent.loop_state.as_ref().is_some_and(|l| l.shows_badge());
    is_stuck.then_some(shown.detail.card.id)
}

fn press_key(
    app: &mut AppState,
    event: &KeyEvent,
    resets: Option<clawban_domain::ids::CardId>,
    tx: &mut Tx,
) -> bool {
    match (&event.key, resets) {
        (Key::Escape, _) => {
            app.run(Command::ClosePanel, tx);
            true
        }
        (Key::Enter, Some(card)) if event.mods.cmd && event.mods.shift => {
            app.reset_loop_from_card(card, tx);
            true
        }
        _ => false,
    }
}

/// Nothing to see. It puts the keyboard on the filled button when a card opens, so Return does what it says. A card
/// without one takes it too, or Escape wouldn't reach the panel.
fn focuses(shown: &Shown<'_>) -> El {
    let id = shown.detail.card.id;
    let has_button = !matches!(shown.cta, PrimaryCta::InlineRequest | PrimaryCta::None);
    el().key(format!("card-focus-{id}")).a11y_hidden().on_mount(
        move |app: &mut AppState, tx: &mut Tx| {
            let first = if has_button {
                primary_key(id)
            } else {
                parts::key("menu", id)
            };
            app.start_at(first, tx);
        },
    )
}

/// The key of the filled button.
fn primary_key(card: clawban_domain::ids::CardId) -> String {
    parts::key("primary", card)
}

impl Shown<'_> {
    /// The key of an action: the filled one has the panel's own.
    fn button_key(&self, name: &str, cta: PrimaryCta) -> String {
        let id = self.detail.card.id;
        if self.is_filled(cta) {
            primary_key(id)
        } else {
            parts::key(name, id)
        }
    }

    /// Whether the action has the panel's one filled button. An open form has its own instead of the loop's.
    fn is_filled(&self, cta: PrimaryCta) -> bool {
        self.cta == cta && !(cta == PrimaryCta::ResetLoop && self.asks())
    }

    /// The form for the agent's request is open.
    fn asks(&self) -> bool {
        let card = self.detail.card;
        let panel = self.app.card_panel(card.id);
        let is_unfolded = panel.is_some_and(|panel| panel.request_open);
        let agent = card.agent.as_ref();
        agent.is_some_and(|agent| shows_request(agent, self.cta, is_unfolded))
    }
}
