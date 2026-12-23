//! "Switch Thread…": has a card follow another of its threads in T3, such as one still at work after the card was given a
//! newer one. Nothing is renamed, settled or sent in T3, and the card remembers the thread it leaves.

mod scenes;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use clawban_domain::card::threads::{ThreadSummary, candidates, claims, key};
use clawban_domain::card::title;
use clawban_domain::ids::{CardId, ThreadId};
use clawban_engine::outbound::Answer;
use clawban_engine::query::View;
use clawban_engine::services::Desk;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, REGULAR, TypeRole};
use clawban_kit::ui::{Button, LoadingState, SheetChrome, icons};
use rune::{Cx, El, KeyEvent, Tx, col, el, row};

use super::sheet::{about, cancel, footnote};
use crate::screens::Screen;
use crate::screens::bridge::act::Sent;
use crate::screens::import::list;
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Threads};
use crate::shell::kept::{Kept, Made, Same};
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    scenes: scenes::ALL,
    size: (560.0, 390.0),
    ..Screen::new(Route::CardThread, ("card/thread", "Switch Thread"), view)
};

/// What the sheet keeps while it is up.
#[derive(Default)]
struct State {
    of: Option<CardId>,
    /// `None` while T3 is asked.
    threads: Option<Arc<Vec<ThreadSummary>>>,
    /// The row that is lit, once the user moved from the first.
    picked: Option<ThreadId>,
    error: Option<String>,
    is_switching: bool,
    /// Those the card can switch to.
    rows: Kept<Sources, Vec<ThreadSummary>>,
}

#[derive(PartialEq)]
struct Sources {
    /// The boards and cards as they were.
    view: Same<View>,
    card: CardId,
    threads: Same<Vec<ThreadSummary>>,
}

fn state(app: &mut AppState) -> &mut State {
    form::kept(app)
}

impl State {
    fn take(&mut self, found: Option<Threads>) {
        let Some(found) = found else {
            self.error = Some("T3 Code's CLI isn't installed (~/.t3/bin/t3).".to_owned());
            self.threads = Some(Arc::default());
            return;
        };
        self.error = (!found.errors.is_empty()).then(|| {
            let errors = found.errors.join("; ");
            format!("Couldn't list some projects' sessions: {errors}")
        });
        self.threads = Some(Arc::new(found.threads));
    }
}

fn open(app: &mut AppState, id: CardId, tx: &mut Tx) {
    // Return switches, and the arrow keys move, from the start.
    tx.focus_when_shown(LIST, false);
    if state(app).of == Some(id) {
        return;
    }
    *state(app) = State {
        of: Some(id),
        ..State::default()
    };
    let outside = Outside::of(app);
    let done = move |app: &mut AppState, found, _: &mut Tx| {
        if state(app).of == Some(id) {
            state(app).take(found);
        }
    };
    app.in_background(move || outside.threads(), done, tx);
}

const LIST: &str = "threads";

/// The threads the card can switch to, and which of them is lit.
fn shown(app: &AppState) -> Option<(Made<Vec<ThreadSummary>>, Option<usize>)> {
    let (view, state) = app.view().zip(app.screens.get::<State>())?;
    let card = view.card(state.of?)?;
    let threads = state.threads.as_ref()?;
    let from = Sources {
        view: Same::of(&view),
        card: card.id,
        threads: Same::of(threads),
    };
    // The time isn't among them: it only stands in for when a thread began, which has no say in the order.
    let rows = state.rows.get(from, |_| {
        let claims = claims(view.boards(), &view.workspace().cards);
        let found = candidates(card, threads, &claims, app.now());
        found.into_iter().cloned().collect()
    });
    let at = rows
        .iter()
        .position(|row| Some(&row.id) == state.picked.as_ref());
    let at = at.or((!rows.is_empty()).then_some(0));
    Some((rows, at))
}

fn press_key(app: &mut AppState, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(by) = list::step(event) else {
        return false;
    };
    let Some((rows, at)) = shown(app) else {
        return true;
    };
    if let Some(to) = list::moved(rows.len(), at, by) {
        let id = rows[to].id.clone();
        tx.scroll_into_view(row_key(&id));
        state(app).picked = Some(id);
    }
    true
}

fn switch_to_lit(app: &mut AppState, tx: &mut Tx) {
    if let Some((rows, Some(at))) = shown(app) {
        switch(app, rows[at].clone(), tx);
    }
}

fn switch(app: &mut AppState, thread: ThreadSummary, tx: &mut Tx) {
    let Some(card) = state(app).of else { return };
    if state(app).is_switching {
        return;
    }
    let is_live = app.is_live();
    let state = state(app);
    (state.is_switching, state.error) = (true, None);
    let would_have = format!("switch the card to the thread \"{}\"", thread.title);
    let act = move |desk: &Desk| {
        if !is_live {
            return Ok(Answer::DryRun);
        }
        let switched = desk.monitor.switch_thread(card, &thread);
        switched.map(|_| Answer::Done(()))
    };
    let done = move |app: &mut AppState, sent: Sent<()>, tx: &mut Tx| {
        // The sheet may be for another card by now.
        if self::state(app).of == Some(card) {
            match sent {
                Sent::Done(()) | Sent::DryRun => app.sheet = None,
                Sent::Failed(why) => {
                    let state = self::state(app);
                    (state.is_switching, state.error) = (false, Some(why));
                }
            }
        }
        app.board_changed(tx);
    };
    app.act_outside(would_have, act, done, tx);
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let Some(id) = about(app) else { return col() };
    let theme = app.theme();
    let view = app.view();
    let card = view.as_ref().and_then(|view| view.card(id));
    let state = app
        .screens
        .get::<State>()
        .filter(|state| state.of == Some(id));
    let is_loading = state.is_none_or(|state| state.threads.is_none());
    let is_switching = state.is_some_and(|state| state.is_switching);
    let (rows, at) = shown(app).unzip();
    let rows = rows.as_deref().map_or(&[][..], Vec::as_slice);
    let at = at.flatten();
    let subtitle = card.map_or_else(
        || "Pick which T3 thread this card follows.".to_owned(),
        |card| {
            let title = &card.title;
            format!("Pick which T3 thread “{title}” follows. Use this when the work moved to a new thread.")
        },
    );
    let primary = Button::primary("Switch")
        .key("switch-thread")
        .busy(is_switching)
        .disabled(at.is_none())
        .on_press(switch_to_lit);
    let shown = if is_loading {
        LoadingState::Spinner("Loading T3 sessions…".to_owned()).build(&theme)
    } else if rows.is_empty() {
        list::list([list::words(&theme, "No other T3 threads for this card.")])
    } else {
        let row = |(place, thread)| thread_row(app, &theme, thread, at == Some(place));
        let on = at.map(|at| title::stripped(&rows[at].title).to_owned());
        list::choices(rows.iter().enumerate().map(row))
            .label("Threads")
            .description(on.unwrap_or_default())
    };
    // The keyboard is on the list itself, so there is something to press Return on before a row is reached.
    let holder = crate::shell::views::ring(&theme, col())
        .key(LIST)
        .role("group")
        .label("Threads of this card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .on_key(
            |app: &mut AppState, event: &KeyEvent, tx: &mut Tx| match event.key {
                rune::Key::Enter => {
                    switch_to_lit(app, tx);
                    true
                }
                _ => press_key(app, event, tx),
            },
        )
        .child(shown);
    let error = state.and_then(|state| state.error.as_ref());
    let body = col()
        .w_full()
        .h_full()
        .gap(10.0)
        .padding(16.0)
        .child(holder)
        .children(error.map(|why| form::trouble(&theme, why)));
    let footer = "Its current thread stays in T3 and can be switched back to.";
    let chrome = SheetChrome::new("Switch Thread", primary)
        .icon(&icons::ARROW_CYCLE)
        .subtitle(subtitle)
        .footer(footnote(&theme, footer))
        .cancel(cancel());
    col()
        .key("card-thread")
        .w_full()
        .h_full()
        .child(chrome.build(&theme, body))
        .on_mount(move |app: &mut AppState, tx: &mut Tx| open(app, id, tx))
        .on_unmount(|app: &mut AppState, _: &mut Tx| *self::state(app) = State::default())
}

fn row_key(id: &ThreadId) -> String {
    format!("switch-to-{id}")
}

fn thread_row(app: &AppState, theme: &Theme, thread: &ThreadSummary, is_lit: bool) -> El {
    let p = &theme.p;
    let agent = thread.agent(app.now());
    let name = title::stripped(&thread.title).to_owned();
    let weight = if is_lit { MEDIUM } else { REGULAR };
    let short: String = key(&thread.id).chars().take(8).collect();
    let ago = |at| app.now().since(at).ago();
    let mut facts = Vec::new();
    if let Some(started) = thread.created_at.map(ago) {
        facts.push(format!("started {started}"));
    }
    if let Some(updated) = thread.updated_at.map(ago) {
        facts.push(format!("updated {updated}"));
    }
    let pulls = thread
        .pull_requests
        .iter()
        .map(|pr| format!("#{}", pr.number));
    let pulls: Vec<_> = pulls.collect();
    if !pulls.is_empty() {
        facts.push(pulls.join(" "));
    }
    let facts = facts.join(" · ");
    let words = col()
        .gap(2.0)
        .min_w(0.0)
        .shrink()
        .child(
            theme
                .styled(&name, theme.t.font_weight(TypeRole::Body, weight), p.text)
                .truncate(),
        )
        .child(
            row()
                .center_y()
                .gap(6.0)
                .child(theme.text(&short, TypeRole::Mono, p.text_faint))
                .child(theme.text(&facts, TypeRole::Meta, p.text_faint).truncate()),
        );
    let state_name = agent.display_state(false);
    let chips = row()
        .gap(4.0)
        .shrink_by(0.0)
        .children(list::status(theme, &agent));
    let says = [name, facts, state_name].join(", ");
    let own = thread.clone();
    let parts = [words, el().grow(1.0).min_w(4.0), chips];
    list::choice_of(theme, row_key(&thread.id), is_lit, parts)
        .label(says)
        .help("Double-click or press Return to switch the card to this thread")
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            // From the keyboard there is no double-click.
            if tx.press_point().is_none() || tx.press_clicks() >= 2 {
                switch(app, own.clone(), tx);
            } else {
                state(app).picked = Some(own.id.clone());
            }
        })
}
