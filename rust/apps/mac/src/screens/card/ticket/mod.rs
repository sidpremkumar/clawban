//! "Link Linear Ticket…": attaches a ticket that is already in Linear to a card that has none. The ticket is fetched to
//! confirm it first, and linking sends nothing to Linear. On a board of the user's own the ticket is a reference, or the
//! card moves to the board that syncs it.

mod preview;
mod scenes;
#[cfg(test)]
mod tests;

use std::time::Duration;

use clawban_domain::board::Board;
use clawban_domain::ids::CardId;
use clawban_engine::command::CardCommand;
use clawban_engine::query::View;
use clawban_engine::sync::LinearReader;
use clawban_integrations::http::status::Service;
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::import::{in_scope, parse_reference};
use clawban_integrations::linear::model::{IssueDetail, IssueHit};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, Chip, Field, LoadingState, SheetChrome, icons, mono_badge};
use rune::{Cx, El, TextEdit, Tx, col, el};

use super::from_ticket::Unread;
use super::sheet::{about, cancel, footnote};
use crate::screens::Screen;
use crate::screens::import::list;
use crate::screens::settings::form;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use preview::Plan;

pub const SCREEN: Screen = Screen {
    scenes: scenes::ALL,
    size: (540.0, 420.0),
    ..Screen::new(
        Route::CardTicket,
        ("card/ticket", "Link Linear Ticket"),
        view,
    )
};

/// How long typing rests before Linear is searched.
const PAUSE: Duration = Duration::from_millis(350);
/// The shortest text that is searched for.
const SHORTEST: usize = 2;
/// A search can't be limited to a team, so more are asked for than are shown.
const ASKED: u32 = 25;
const SHOWN: usize = 10;
const LINK: &str = "link-ticket";

/// What the sheet keeps while it is up.
#[derive(Default)]
struct State {
    of: Option<CardId>,
    /// Whether the user connected Linear; `None` until that is known.
    is_connected: Option<bool>,
    query: TextEdit,
    hits: Vec<IssueHit>,
    is_searching: bool,
    /// The text that [`Self::hits`] are for.
    searched: String,
    /// The ticket that is being fetched.
    fetching: Option<String>,
    /// The ticket to confirm.
    found: Option<Box<IssueDetail>>,
    keeps_title: bool,
    /// Keep a reference here, though a board syncs the ticket.
    stays: bool,
    error: Option<String>,
}

impl State {
    fn term(&self) -> &str {
        self.query.text.trim()
    }

    fn reference(&self) -> Option<String> {
        parse_reference(&self.query.text)
    }

    /// Whether what is typed is a title to look for, rather than a ticket's name.
    fn is_search(&self) -> bool {
        self.reference().is_none() && self.term().chars().count() >= SHORTEST
    }
}

fn state(app: &mut AppState) -> &mut State {
    form::kept(app)
}

fn board_of(view: &View, card: CardId) -> Option<&Board> {
    view.board(view.card(card)?.board_id)
}

/// Asks Linear off the UI thread. An answer that comes after the sheet closed is dropped.
fn ask<T: Send + 'static>(
    app: &mut AppState,
    ask: impl FnOnce(&LinearReader) -> Result<T, LinearError> + Send + 'static,
    done: impl FnOnce(&mut AppState, Result<T, Unread>, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    let of = state(app).of;
    let Some(lookups) = app.engine().map(|engine| engine.ports().lookups.clone()) else {
        return;
    };
    let read = move || {
        let linear = lookups.linear().ok_or(Unread::NotConnected)?;
        ask(&linear).map_err(Unread::Linear)
    };
    let done = move |app: &mut AppState, found, tx: &mut Tx| {
        if state(app).of == of {
            done(app, found, tx);
        }
    };
    app.in_background(read, done, tx);
}

fn open(app: &mut AppState, id: CardId, tx: &mut Tx) {
    if state(app).of == Some(id) {
        return;
    }
    *state(app) = State {
        of: Some(id),
        ..State::default()
    };
    let done = |app: &mut AppState, found: Result<(), Unread>, _: &mut Tx| {
        state(app).is_connected = Some(!matches!(found, Err(Unread::NotConnected)));
    };
    ask(app, |_| Ok(()), done, tx);
}

/// Searches once the user stops typing.
fn search(app: &mut AppState, tx: &mut Tx) {
    let state = state(app);
    if state.searched == state.term() {
        return;
    }
    let term = state.term().to_owned();
    state.searched.clone_from(&term);
    if !state.is_search() {
        state.hits.clear();
        state.is_searching = false;
        return;
    }
    state.is_searching = true;
    // Without a window, as in tests, nobody is typing.
    let pause = app.handle.as_ref().map(|_| PAUSE);
    let rest = move || {
        if let Some(pause) = pause {
            std::thread::sleep(pause);
        }
    };
    let then = move |app: &mut AppState, (): (), tx: &mut Tx| {
        if self::state(app).searched == term {
            search_for(app, term, tx);
        }
    };
    app.in_background(rest, then, tx);
}

fn search_for(app: &mut AppState, term: String, tx: &mut Tx) {
    let asked = term.clone();
    let done = move |app: &mut AppState, found: Result<Vec<IssueHit>, Unread>, _: &mut Tx| {
        let view = app.view();
        let state = state(app);
        if state.searched != term {
            return;
        }
        let board = state.of.and_then(|card| board_of(view.as_ref()?, card));
        let scope = board.and_then(|board| board.linear.as_ref());
        state.is_searching = false;
        state.error = found.as_ref().err().map(ToString::to_string);
        let hits = found.unwrap_or_default().into_iter();
        let hits = hits.filter(|hit| scope.is_none_or(|scope| in_scope(hit, scope)));
        state.hits = hits.take(SHOWN).collect();
    };
    ask(
        app,
        move |linear| linear.search_issues(&asked, ASKED),
        done,
        tx,
    );
}

fn look_up(app: &mut AppState, tx: &mut Tx) {
    if let Some(reference) = state(app).reference() {
        fetch(app, reference, tx);
    }
}

fn fetch(app: &mut AppState, reference: String, tx: &mut Tx) {
    let state = state(app);
    if state.fetching.is_some() {
        return;
    }
    (state.fetching, state.error) = (Some(reference.clone()), None);
    let done = |app: &mut AppState, issue: Result<IssueDetail, Unread>, tx: &mut Tx| {
        let state = self::state(app);
        state.fetching = None;
        match issue {
            Ok(issue) => {
                state.found = Some(Box::new(issue));
                // Return links it.
                tx.focus_when_shown(LINK, false);
            }
            Err(why) => state.error = Some(why.to_string()),
        }
    };
    ask(app, move |linear| linear.issue(&reference, false), done, tx);
}

fn link(app: &mut AppState, tx: &mut Tx) {
    let view = app.view();
    let state = state(app);
    let (Some(card), Some(issue), Some(view)) = (state.of, state.found.clone(), view) else {
        return;
    };
    let board = Plan::of(&view, card, &issue, state.stays).and_then(|plan| plan.moves_to());
    state.error = None;
    let command = CardCommand::LinkIssue {
        card,
        issue,
        use_ticket_title: !state.keeps_title,
        board,
    };
    let Some(engine) = app.engine() else { return };
    if let Err(why) = engine.apply(command) {
        self::state(app).error = Some(why.to_string());
        return;
    }
    app.sheet = None;
    app.settle(tx);
    if let Some(board) = board {
        // Follow the card to its new board.
        app.run(Command::OpenBoard(board), tx);
        app.run(Command::OpenCard(card), tx);
    }
}

/// A card whose own ticket is being created could get a second one, so linking waits for the sync.
fn waits_for_sync(app: &AppState, view: &View, card: CardId) -> bool {
    let is_linear = board_of(view, card).is_some_and(|board| board.linear.is_some());
    let syncs = view.card(card).is_some_and(|card| !card.local_only);
    let desk = app.engine().and_then(|engine| engine.services());
    is_linear && syncs && desk.is_some_and(|desk| desk.syncer.is_syncing())
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let (Some(id), Some(view)) = (about(app), app.view()) else {
        return col();
    };
    let theme = app.theme();
    let nothing = State::default();
    let state = app
        .screens
        .get::<State>()
        .filter(|state| state.of == Some(id));
    let state = state.unwrap_or(&nothing);
    let found = state.found.as_deref();
    let plan = found.and_then(|issue| Plan::of(&view, id, issue, state.stays));
    let is_personal = board_of(&view, id).is_some_and(|board| board.linear.is_none());
    let is_reference = plan.as_ref().map_or(is_personal, Plan::is_reference);
    let is_waiting = waits_for_sync(app, &view, id);
    let subtitle = view.card(id).map_or_else(
        || "Attach a Linear ticket to this card.".to_owned(),
        |card| {
            let title = &card.title;
            format!("Attach a Linear ticket to “{title}”. Search by title, or paste the ticket's ID or link.")
        },
    );
    let body = if state.is_connected == Some(false) {
        not_connected(&theme)
    } else if let Some((issue, plan)) = found.zip(plan.as_ref()) {
        preview::preview(&theme, issue, plan, state.keeps_title, is_waiting)
    } else {
        search_body(&theme, state, board_of(&view, id))
    };
    let footer = if is_reference {
        "Nothing is sent to Linear or synced: the card keeps its details and shows the ticket for reference."
    } else {
        "Nothing is sent to Linear: the card takes the ticket's details and syncs from then on."
    };
    let error = state.error.as_ref().map(|why| form::trouble(&theme, why));
    let chrome = SheetChrome::new(
        "Link Linear Ticket",
        primary(state, plan.as_ref(), is_waiting),
    )
    .icon(&icons::LINK)
    .subtitle(subtitle)
    .footer(footnote(&theme, footer))
    .cancel(cancel());
    col()
        .key("card-ticket")
        .w_full()
        .h_full()
        .child(chrome.build(
            &theme,
            form::page("ticket", [body].into_iter().chain(error)),
        ))
        .on_mount(move |app: &mut AppState, tx: &mut Tx| open(app, id, tx))
        .on_unmount(|app: &mut AppState, _: &mut Tx| *self::state(app) = State::default())
}

fn primary(state: &State, plan: Option<&Plan<'_>>, is_waiting: bool) -> Button {
    if let Some((issue, plan)) = state.found.as_ref().zip(plan) {
        let name = &issue.identifier;
        let label = if plan.moves_to().is_some() {
            format!("Move and Link {name}")
        } else {
            format!("Link {name}")
        };
        return Button::primary(label)
            .key(LINK)
            .disabled(is_waiting)
            .on_press(link);
    }
    let reference = state.reference();
    let can_find = reference.is_some() && state.is_connected != Some(false);
    let label = reference.map_or("Link Ticket".to_owned(), |name| format!("Find {name}"));
    Button::primary(label)
        .key("find-ticket")
        .disabled(!can_find)
        .busy(state.fetching.is_some())
        .on_press(look_up)
}

fn not_connected(theme: &Theme) -> El {
    let settings = Button::secondary("Open Settings…")
        .key("open-settings")
        .on_press(|app: &mut AppState, tx: &mut Tx| {
            app.run(Command::Settings(Some(Service::Linear)), tx);
        });
    let why = "Connect Linear in Settings to link tickets.";
    col()
        .gap(8.0)
        .items_start()
        .child(theme.text(why, TypeRole::Body, theme.p.amber_text))
        .child(settings.build(theme))
}

fn search_body(theme: &Theme, state: &State, board: Option<&Board>) -> El {
    let field = Field::new("Linear ticket", &state.query)
        .placeholder("PLA-123, a Linear issue URL, or search by title")
        .key("ticket-query")
        .autofocus()
        .disabled(state.fetching.is_some())
        .on_edit(|app: &mut AppState| &mut self::state(app).query)
        .on_submit(look_up)
        .build(theme);
    let results = match state.reference() {
        Some(name) => Some(form::note(
            theme,
            format!("Press Return to look up {name}."),
        )),
        None => state.is_search().then(|| results(theme, state, board)),
    };
    col()
        .w_full()
        .gap(10.0)
        .child(field)
        .child(form::on_new(state.term(), search).absolute(0.0, 0.0))
        .children(results)
}

fn results(theme: &Theme, state: &State, board: Option<&Board>) -> El {
    let rows = col().w_full().gap(2.0);
    if !state.hits.is_empty() {
        let rows = rows.role("list").label("Tickets");
        return rows.children(state.hits.iter().map(|hit| hit_row(theme, state, hit)));
    }
    if state.is_searching {
        return rows.child(LoadingState::Spinner("Searching…".to_owned()).build(theme));
    }
    let scope = board.and_then(|board| board.linear.as_ref());
    let scope = scope.map(|l| l.project_name.as_ref().unwrap_or(&l.team_name));
    let scope = scope.map_or(String::new(), |name| format!(" in {name}"));
    let none = format!("No matching issues{scope}.");
    rows.children(state.error.is_none().then(|| list::words(theme, &none)))
}

fn hit_row(theme: &Theme, state: &State, hit: &IssueHit) -> El {
    let is_busy = state.fetching.as_ref() == Some(&hit.identifier);
    let status = hit.state.as_ref().map(|name| Chip::new(name).build(theme));
    let fetching = is_busy.then(|| form::note(theme, "Fetching…").w(60.0));
    let title = theme
        .text(&hit.title, TypeRole::Body, theme.p.text)
        .truncate()
        .shrink()
        .min_w(0.0);
    let parts = [
        mono_badge(theme, &hit.identifier, None),
        title,
        el().grow(1.0).min_w(4.0),
    ];
    let said = [Some(hit.title.as_str()), hit.state.as_deref()];
    let said: Vec<_> = said.into_iter().flatten().collect();
    let name = hit.identifier.clone();
    let parts = parts.into_iter().chain(status).chain(fetching);
    list::row_of(theme, format!("hit-{name}"), false, parts)
        .role("button")
        .label(format!("{name} {}", said.join(", ")))
        .focusable(true)
        .press_on_return()
        .disabled(state.fetching.is_some())
        .on_press(move |app: &mut AppState, tx: &mut Tx| fetch(app, name.clone(), tx))
}
