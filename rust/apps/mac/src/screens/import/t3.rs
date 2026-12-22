//! A thread the user started in T3 Code, as a hands-off card that follows it. The thread isn't renamed or messaged.

use clawban_domain::board::Board;
use clawban_domain::board::workspace::T3Workspace;
use clawban_domain::card::threads::{Row, claims, rows};
use clawban_domain::ids::{ColumnId, ThreadId};
use clawban_engine::command::{SessionCommand, SessionOptions};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, Chip, EmptyState, Field, LoadingState, SheetChrome, icons};
use rune::{El, TextEdit, Tx, col, el, row};

use super::{change, footnote, list, state};
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Threads};
use crate::shell::route::ImportSource;
use crate::shell::state::AppState;

#[derive(Default)]
pub enum Listing {
    #[default]
    Loading,
    /// T3's command line tool isn't on this Mac.
    NoCli,
    Listed(Threads),
}

#[derive(Default)]
pub struct Sessions {
    pub query: TextEdit,
    pub listing: Listing,
    pub highlighted: Option<ThreadId>,
    pub error: Option<String>,
    /// "Create Linear ticket" as changed here; `None` shows the board's.
    pub ticket: Option<bool>,
}

fn sessions(app: &mut AppState) -> &mut Sessions {
    &mut state(app).t3
}

pub fn load(app: &mut AppState, tx: &mut Tx) {
    let outside = Outside::of(app);
    let asked = state(app).ask();
    sessions(app).listing = Listing::Loading;
    app.in_background(
        move || outside.threads(),
        move |app, threads, _| {
            if state(app).is_current(asked) {
                sessions(app).take(threads);
            }
        },
        tx,
    );
}

impl Sessions {
    /// Shows what T3 answered, and says what it couldn't list.
    pub fn take(&mut self, threads: Option<Threads>) {
        let Some(threads) = threads else {
            self.listing = Listing::NoCli;
            return;
        };
        self.error = if !threads.errors.is_empty() {
            let errors = threads.errors.join("; ");
            Some(format!("Couldn't list some projects' sessions: {errors}"))
        } else if threads.projects.is_empty() {
            Some("No T3 Code projects found. Add the repo in T3 Code first.".to_owned())
        } else {
            None
        };
        self.listing = Listing::Listed(threads);
    }

    /// The rows the search leaves.
    fn rows(&self, app: &AppState) -> Vec<Row> {
        let (Listing::Listed(found), Some(view)) = (&self.listing, app.view()) else {
            return Vec::new();
        };
        let claims = claims(view.boards(), &view.workspace().cards);
        let mut rows = rows(&found.threads, &found.projects, &claims);
        rows.retain(|row| row.matches(&self.query.text));
        rows
    }

    /// Which row Return imports: the highlighted one while it is shown, else the first.
    fn current(&self, rows: &[Row]) -> Option<usize> {
        let highlighted = self.highlighted.as_ref();
        let at = rows.iter().position(|r| Some(&r.thread.id) == highlighted);
        at.or((!rows.is_empty()).then_some(0))
    }
}

fn shown(app: &AppState) -> (Vec<Row>, Option<usize>) {
    let Some(state) = app.screens.get::<super::ImportState>() else {
        return (Vec::new(), None);
    };
    let rows = state.t3.rows(app);
    let current = state.t3.current(&rows);
    (rows, current)
}

fn step(app: &mut AppState, step: isize, tx: &mut Tx) {
    let (rows, current) = shown(app);
    let Some(to) = list::moved(rows.len(), current, step) else {
        return;
    };
    let id = rows[to].thread.id.clone();
    tx.scroll_into_view(row_key(&id));
    sessions(app).highlighted = Some(id);
}

fn pick_current(app: &mut AppState, tx: &mut Tx) {
    let (mut rows, current) = shown(app);
    if let Some(current) = current {
        pick(app, rows.swap_remove(current), tx);
    }
}

fn pick(app: &mut AppState, row: Row, tx: &mut Tx) {
    if let Some((card, _)) = row.on_card {
        super::show_card(app, card, tx);
        return;
    }
    let Some(board) = app.selected else { return };
    let ticket = sessions(app).ticket;
    let project = match &sessions(app).listing {
        Listing::Listed(found) => {
            let id = row.thread.project_id.as_ref();
            found.projects.iter().find(|p| Some(&p.id) == id).cloned()
        }
        _ => None,
    };
    let Some(project) = project else {
        let gone = "That session's T3 project isn't available.";
        sessions(app).error = Some(gone.to_owned());
        return;
    };
    let options = SessionOptions {
        column: super::column(app),
        create_ticket: ticket,
    };
    let outside = Outside::of(app);
    let root = project.workspace_root.clone();
    let asked = state(app).ask();
    app.in_background(
        move || outside.default_branch(&root),
        move |app, branch, tx| {
            if !state(app).is_current(asked) {
                return;
            }
            let view = app.view();
            let board_of = view.as_ref().and_then(|view| view.board(board));
            let link = board_of.and_then(|board| board.t3.as_ref());
            let works_in = T3Workspace::for_project(&project, link, branch.as_deref());
            let import = SessionCommand::ImportThread {
                thread: Box::new(row.thread),
                works_in: Some(works_in),
                board,
                options,
                hands_off: true,
            };
            let done = change(app, import.into(), tx).and_then(|_| {
                match super::remember_ticket(board, ticket) {
                    Some(remember) => change(app, remember, tx).map(|_| ()),
                    None => Ok(()),
                }
            });
            match done {
                Ok(()) => app.sheet = None,
                Err(why) => sessions(app).error = Some(why),
            }
        },
        tx,
    );
}

fn destination(sessions: &Sessions, board: Option<&Board>, column: Option<ColumnId>) -> String {
    let Some(board) = board else {
        return String::new();
    };
    let column = column.and_then(|id| board.columns.iter().find(|c| c.id == id));
    let place = match column {
        Some(column) => format!(" · {}", column.name),
        None => ", in a column that fits the session's state".to_owned(),
    };
    let creates = sessions.ticket.unwrap_or(board.create_ticket_for_sessions);
    let linear = match (&board.linear, creates) {
        (None, _) => "",
        (Some(_), true) => " Becomes a Linear issue on next sync.",
        (Some(_), false) => " Stays local (no Linear issue).",
    };
    format!("Adds a hands-off card to {}{place}.{linear}", board.name)
}

fn row_key(id: &ThreadId) -> String {
    format!("thread-{id}")
}

pub fn view(app: &AppState, theme: &Theme, sessions: &Sessions, board: Option<&Board>) -> El {
    let rows = sessions.rows(app);
    let current = sessions.current(&rows);
    let is_on_card = current.is_some_and(|at| rows[at].on_card.is_some());
    let label = if is_on_card { "Show Card" } else { "Import" };
    let primary = Button::primary(label)
        .key("import")
        .disabled(current.is_none())
        .on_press(pick_current);
    let body = match &sessions.listing {
        Listing::NoCli => EmptyState::new(
            &icons::TERMINAL,
            "T3 Code's CLI isn't installed (~/.t3/bin/t3).",
        )
        .body("Open T3 Code once to install it.")
        .action(Button::secondary("Try Again").key("retry").on_press(load))
        .build(theme),
        _ => list_body(app, theme, sessions, (&rows, current, board)),
    };
    let chrome = SheetChrome::new("Import T3 Session", primary)
        .icon(&icons::BOLT)
        .subtitle(
            "Add a thread you started in T3 Code to this board as a card. Clawban tracks it and notifies you, but \
             the captain leaves it alone.",
        )
        .footer(footnote(theme, destination(sessions, board, super::column(app))))
        .cancel(super::cancel());
    let chrome = match super::sources(app, theme, ImportSource::T3) {
        Some(sources) => chrome.accessory(sources),
        None => chrome,
    };
    chrome.build(theme, body)
}

fn list_body(
    app: &AppState,
    theme: &Theme,
    sessions: &Sessions,
    (rows, current, board): (&[Row], Option<usize>, Option<&Board>),
) -> El {
    let field = Field::new("Search sessions", &sessions.query)
        .placeholder("Search sessions by title or project")
        .key("import-query")
        .autofocus()
        .on_edit(|app: &mut AppState| &mut state(app).t3.query)
        .on_submit(pick_current)
        .build(theme)
        .on_key_preview(|app: &mut AppState, event, tx| {
            let by = list::step(event);
            if let Some(by) = by {
                step(app, by, tx);
            }
            by.is_some()
        });
    let shown = if matches!(sessions.listing, Listing::Loading) {
        LoadingState::Spinner("Loading T3 sessions…".to_owned()).build(theme)
    } else if rows.is_empty() {
        let none = if sessions.query.text.is_empty() {
            "No T3 sessions found."
        } else {
            "No matching sessions."
        };
        list::list([list::words(theme, none)])
    } else {
        let row = |(at, row)| thread_row(app, theme, row, current == Some(at));
        list::list(rows.iter().enumerate().map(row))
    };
    col()
        .w_full()
        .h_full()
        .gap(10.0)
        .padding(16.0)
        .child(field)
        .child(shown)
        .children(sessions.error.as_ref().map(|why| form::trouble(theme, why)))
        .children(super::ticket_toggle(
            theme,
            board,
            sessions.ticket,
            |state, on| {
                state.t3.ticket = Some(on);
            },
        ))
}

fn thread_row(app: &AppState, theme: &Theme, row_: &Row, is_highlighted: bool) -> El {
    let p = &theme.p;
    let thread = &row_.thread;
    let agent = thread.agent(app.now());
    let title = thread.card_title();
    let weight = if is_highlighted { 500.0 } else { 400.0 };
    let name = theme
        .styled(&title, theme.t.font_weight(TypeRole::Body, weight), p.text)
        .truncate();
    let ago = thread.updated_at.map(|at| app.now().since(at).ago());
    let about: Vec<String> = row_.project_title.iter().cloned().chain(ago).collect();
    let about = about.join(" · ");
    let words = col()
        .gap(2.0)
        .min_w(0.0)
        .shrink()
        .child(name)
        .child(theme.text(&about, TypeRole::Meta, p.text_faint).truncate());
    let on = row_
        .on_card
        .as_ref()
        .map(|(_, board)| format!("On {board}"));
    let state_name = agent.display_state(false);
    let tint = if agent.needs_input() {
        Some(p.amber_text)
    } else {
        agent.status.is_active().then_some(p.blue)
    };
    let mut state_chip = Chip::new(&state_name);
    if let Some(tint) = tint {
        state_chip = state_chip.tint(tint);
    }
    let mut chips = Vec::new();
    chips.extend(
        on.as_ref()
            .map(|on| Chip::new(on).tint(p.green).build(theme)),
    );
    chips.extend(thread.settled.then(|| Chip::new("Settled").build(theme)));
    chips.push(state_chip.build(theme));
    let help = match &row_.on_card {
        Some((_, board)) => format!("Already on {board}: selects its card"),
        None => "Double-click or press Return to import".to_owned(),
    };
    let label = [Some(title), Some(about), on, Some(state_name)];
    let label: Vec<String> = label.into_iter().flatten().collect();
    let parts = [
        words,
        el().grow(1.0).min_w(4.0),
        row().gap(4.0).shrink_by(0.0).children(chips),
    ];
    let picked = row_.clone();
    let press = move |app: &mut AppState, tx: &mut Tx| {
        // From the keyboard there is no double-click.
        let is_import = tx.press_point().is_none() || tx.press_clicks() >= 2;
        if is_import {
            pick(app, picked.clone(), tx);
        } else {
            sessions(app).highlighted = Some(picked.thread.id.clone());
        }
    };
    list::row_of(theme, row_key(&thread.id), is_highlighted, parts)
        .opacity(if row_.on_card.is_some() { 0.65 } else { 1.0 })
        .label(label.join(", "))
        .help(help)
        .on_press(press)
}
