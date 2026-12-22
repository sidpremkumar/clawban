//! One Linear issue as a card: paste its ID or link and press Return, or search and pick it.

use std::time::Duration;

use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::ids::ColumnId;
use clawban_engine::command::{CardCommand, Made};
use clawban_integrations::linear::import::parse_reference;
use clawban_integrations::linear::model::IssueHit;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{
    Button, Chip, EmptyState, ErrorState, Field, SheetChrome, icons, mono_badge,
};
use rune::{El, TextEdit, Tx, col, el, row};

use super::{change, footnote, list, state};
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::command::Command;
use crate::shell::state::AppState;

/// How long typing rests before Linear is searched.
pub const PAUSE: Duration = Duration::from_millis(350);
/// The shortest text that is searched for.
pub const SHORTEST: usize = 2;

#[derive(Default)]
pub struct Issues {
    pub query: TextEdit,
    /// Whether the user connected Linear; `None` until that is known.
    pub connected: Option<Result<bool, Refused>>,
    pub hits: Vec<IssueHit>,
    pub searching: bool,
    /// The text that [`Self::hits`] are for.
    pub searched: String,
    /// The issue that is being fetched.
    pub importing: Option<String>,
    pub error: Option<Refused>,
}

impl Issues {
    fn term(&self) -> &str {
        self.query.text.trim()
    }

    /// Whether what is typed is a title to look for, rather than an issue's name.
    fn is_search(&self) -> bool {
        parse_reference(&self.query.text).is_none() && self.term().chars().count() >= SHORTEST
    }
}

fn issues(app: &mut AppState) -> &mut Issues {
    &mut state(app).linear
}

pub fn load(app: &mut AppState, tx: &mut Tx) {
    let outside = Outside::of(app);
    let asked = state(app).ask();
    app.in_background(
        move || outside.has_linear(),
        move |app, connected, _| {
            if state(app).is_current(asked) {
                issues(app).connected = Some(connected);
            }
        },
        tx,
    );
}

/// Searches once the user stops typing.
fn search(app: &mut AppState, tx: &mut Tx) {
    let asked = state(app).ask();
    let issues = issues(app);
    if issues.searched == issues.term() {
        return;
    }
    issues.searched = issues.term().to_owned();
    if !issues.is_search() {
        issues.hits.clear();
        issues.searching = false;
        return;
    }
    issues.searching = true;
    let term = issues.term().to_owned();
    // Without a window, as in tests, nobody is typing.
    let pause = app.handle.as_ref().map(|_| PAUSE);
    let rest = move || {
        if let Some(pause) = pause {
            std::thread::sleep(pause);
        }
    };
    let ask = move |app: &mut AppState, (): (), tx: &mut Tx| {
        if !state(app).is_current(asked) {
            return;
        }
        let outside = Outside::of(app);
        let found = move |app: &mut AppState, found: Result<Vec<IssueHit>, Refused>, _: &mut Tx| {
            if !state(app).is_current(asked) {
                return;
            }
            let issues = self::issues(app);
            issues.searching = false;
            issues.error = found.as_ref().err().cloned();
            issues.hits = found.unwrap_or_default();
        };
        app.in_background(move || outside.search_issues(&term), found, tx);
    };
    app.in_background(rest, ask, tx);
}

fn submit(app: &mut AppState, tx: &mut Tx) {
    if let Some(reference) = parse_reference(&issues(app).query.text) {
        import(app, reference, tx);
    }
}

fn import(app: &mut AppState, reference: String, tx: &mut Tx) {
    let Some(board) = app.selected else { return };
    if issues(app).importing.is_some() {
        return;
    }
    let column = super::column(app);
    let outside = Outside::of(app);
    let asked = state(app).ask();
    let issues = issues(app);
    issues.importing = Some(reference.clone());
    issues.error = None;
    app.in_background(
        move || outside.issue(&reference),
        move |app, issue, tx| {
            // Closing the sheet calls it off.
            if !state(app).is_current(asked) {
                return;
            }
            self::issues(app).importing = None;
            let made = issue.and_then(|issue| {
                let issue = Box::new(issue);
                let command = CardCommand::ImportIssue {
                    board,
                    issue,
                    column,
                };
                change(app, command.into(), tx).map_err(Refused::Because)
            });
            match made {
                Ok(Made::AlreadyThere(card)) => super::show_card(app, card, tx),
                Ok(_) => app.sheet = None,
                Err(why) => self::issues(app).error = Some(why),
            }
        },
        tx,
    );
}

fn destination(board: Option<&Board>, column: Option<ColumnId>) -> String {
    let Some(board) = board else {
        return String::new();
    };
    let name = &board.name;
    if board.linear.is_some() {
        return format!("Adds a synced card to {name}, in the issue's own status column.");
    }
    let picked = column.and_then(|id| board.columns.iter().find(|c| c.id == id));
    let column = picked.or_else(|| board.column_for(ColumnRole::Todo));
    let place = column.map_or(String::new(), |c| format!(" · {}", c.name));
    format!("Adds a card to {name}{place}. Edits stay local and never sync.")
}

pub fn view(app: &AppState, theme: &Theme, issues: &Issues, board: Option<&Board>) -> El {
    let reference = parse_reference(&issues.query.text);
    let is_connected = issues.connected == Some(Ok(true));
    let is_busy = issues.importing.is_some();
    let label = match &reference {
        Some(reference) => format!("Import {reference}"),
        None => "Import".to_owned(),
    };
    let primary = Button::primary(label)
        .key("import")
        .busy(is_busy)
        .disabled(reference.is_none() || is_busy || !is_connected)
        .on_press(submit);
    let body = match &issues.connected {
        // The field is there from the start, so what the user types right away isn't lost.
        None | Some(Ok(true)) => search_body(app, theme, issues, reference.as_deref()),
        Some(Ok(false)) => {
            EmptyState::new(&icons::LINK, "Connect Linear in Settings to import issues.")
                .action(settings_button())
                .build(theme)
        }
        Some(Err(why)) => unreadable(theme, why),
    };
    SheetChrome::new("Import from Linear", primary)
        .icon(icons::named("square.and.arrow.down"))
        .subtitle(
            "Add a Linear issue to this board as a card. Search by title, or paste its ID or link.",
        )
        .footer(footnote(theme, destination(board, super::column(app))))
        .cancel(super::cancel())
        .build(theme, body)
}

pub fn settings_button() -> Button {
    let linear = clawban_integrations::http::status::Service::Linear;
    Button::secondary("Open Settings…")
        .key("open-settings")
        .on_press(move |app: &mut AppState, tx| app.run(Command::Settings(Some(linear)), tx))
}

/// The file of keys can't be read, so nobody knows whether Linear is connected.
fn unreadable(theme: &Theme, why: &Refused) -> El {
    let reason = match why {
        Refused::Because(words) => words.clone(),
        Refused::DryRun(notice) => notice.would_have.clone(),
    };
    let retry = Button::secondary("Try Again").key("retry").on_press(load);
    ErrorState::new("Clawban can't read its saved keys")
        .reason(reason)
        .retry(retry)
        .build(theme)
}

fn search_body(app: &AppState, theme: &Theme, issues: &Issues, reference: Option<&str>) -> El {
    let field = Field::new("Issue to import", &issues.query)
        .placeholder("ENG-123, a Linear issue URL, or search text")
        .key("import-query")
        .autofocus()
        .disabled(issues.importing.is_some())
        .on_edit(|app: &mut AppState| &mut state(app).linear.query)
        .on_submit(submit)
        .build(theme);
    let results = match reference {
        Some(reference) => Some(form::note(
            theme,
            format!("Press Return to import {reference}."),
        )),
        None => issues.is_search().then(|| results(app, theme, issues)),
    };
    col()
        .w_full()
        .h_full()
        .gap(10.0)
        .padding(16.0)
        .child(field)
        .child(form::on_new(issues.term(), search).absolute(0.0, 0.0))
        .children(results)
        .children(issues.error.as_ref().map(|why| form::refusal(theme, why)))
}

fn results(app: &AppState, theme: &Theme, issues: &Issues) -> El {
    if !issues.hits.is_empty() {
        return list::list(
            issues
                .hits
                .iter()
                .map(|hit| hit_row(app, theme, issues, hit)),
        );
    }
    let line = if issues.searching {
        Some("Searching…")
    } else {
        issues.error.is_none().then_some("No matching issues.")
    };
    list::list(line.map(|line| list::words(theme, line)))
}

fn hit_row(app: &AppState, theme: &Theme, issues: &Issues, hit: &IssueHit) -> El {
    let view = app.view();
    let is_on_board = view.is_some_and(|view| {
        let board = app.selected;
        let mut cards = board.into_iter().flat_map(|board| view.cards_on(board));
        cards.any(|card| card.linear_issue().is_some_and(|l| l.issue_id == hit.id))
    });
    let is_busy = issues.importing.as_ref() == Some(&hit.identifier);
    let mut chips = Vec::new();
    if is_on_board {
        chips.push(Chip::new("On board").tint(theme.p.green).build(theme));
    }
    chips.extend(hit.state.as_ref().map(|s| Chip::new(s).build(theme)));
    chips.extend(is_busy.then(|| form::note(theme, "Importing…").w(60.0)));
    let title = theme
        .text(&hit.title, TypeRole::Body, theme.p.text)
        .truncate()
        .shrink()
        .min_w(0.0);
    let help = if is_on_board {
        "Already on this board: selects its card".to_owned()
    } else {
        format!("Import {}", hit.identifier)
    };
    let state_name = hit.state.as_deref().unwrap_or_default();
    let on_board = if is_on_board { ", on this board" } else { "" };
    let label = format!("{} {}, {state_name}{on_board}", hit.identifier, hit.title);
    let parts = [
        mono_badge(theme, &hit.identifier, None),
        title,
        el().grow(1.0).min_w(4.0),
        row().gap(4.0).children(chips).shrink_by(0.0),
    ];
    let reference = hit.identifier.clone();
    list::row_of(theme, format!("hit-{}", hit.identifier), false, parts)
        .role("button")
        .label(label)
        .help(help)
        .focusable(true)
        .press_on_return()
        .disabled(issues.importing.is_some())
        .on_press(move |app: &mut AppState, tx: &mut Tx| import(app, reference.clone(), tx))
}
