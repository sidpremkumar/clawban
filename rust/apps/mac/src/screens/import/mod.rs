//! Bringing in what is already somewhere else: a Linear issue, a T3 thread, a Rex pane, or the tickets due on a board's
//! day. One sheet each; what the sheet was opened for says which.

mod due;
pub mod linear;
pub mod list;
mod rex;
mod scenes;
mod t3;
#[cfg(test)]
mod tests;

use clawban_domain::board::Board;
use clawban_domain::ids::{BoardId, CardId, ColumnId};
use clawban_engine::command::{BoardCommand, BoardField, Command as EngineCommand, Made};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, segmented};
use rune::{Cx, El, Tx, col};

use super::Screen;
use super::settings::form;
use crate::shell::command::Command;
use crate::shell::route::{About, ImportSource, Route};
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(ImportState::default()),
    scenes: scenes::ALL,
    size: (600.0, 520.0),
    has_draft,
    ..Screen::new(Route::Import, ("import", "Import a session"), view)
};

/// What the sheet keeps while it is up.
#[derive(Default)]
struct ImportState {
    /// What it was opened for; `None` while it isn't up.
    of: Option<About>,
    /// Counts what was asked for, so an answer that comes too late is dropped.
    asked: u64,
    linear: linear::Issues,
    t3: t3::Sessions,
    rex: rex::Panes,
    due: due::Tickets,
}

impl ImportState {
    /// Marks a new question; its answer counts only while [`Self::is_current`] with the number.
    fn ask(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    const fn is_current(&self, asked: u64) -> bool {
        self.asked == asked && self.of.is_some()
    }
}

fn state(app: &mut AppState) -> &mut ImportState {
    form::kept(app)
}

fn source(about: &About) -> ImportSource {
    match about {
        About::Import { source, .. } => *source,
        _ => ImportSource::T3,
    }
}

fn column(app: &AppState) -> Option<ColumnId> {
    match app.sheet.as_ref()?.about {
        About::Import { column, .. } => column,
        _ => None,
    }
}

/// The board the sheet was opened on. A link may have put another one on show since.
fn board(app: &AppState) -> Option<BoardId> {
    match app.sheet.as_ref()?.about {
        About::Import { board, .. } => board,
        _ => None,
    }
}

/// Something is typed to look for.
fn has_draft(app: &AppState) -> bool {
    app.screens.get::<ImportState>().is_some_and(|state| {
        let typed = [&state.linear.query, &state.t3.query, &state.rex.query];
        typed.iter().any(|query| !query.text.trim().is_empty())
    })
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let (Some(sheet), Some(state)) = (&app.sheet, app.screens.get::<ImportState>()) else {
        return col();
    };
    let theme = app.theme();
    let view = app.view();
    let board = view.as_ref().and_then(|view| view.board(board(app)?));
    let source = source(&sheet.about);
    let shown = match source {
        ImportSource::Linear => linear::view(app, &theme, &state.linear, board),
        ImportSource::T3 => t3::view(app, &theme, &state.t3, board),
        ImportSource::Rex => rex::view(app, &theme, &state.rex, board),
        ImportSource::DueToday => due::view(&theme, &state.due),
    };
    let (opened, closed) = (sheet.about.clone(), sheet.about.clone());
    col()
        .key(format!("import-{source:?}"))
        .w_full()
        .h_full()
        .child(shown)
        .on_mount(move |app: &mut AppState, tx| {
            // A switch in the header comes first, but typing belongs in the field.
            tx.focus("import-query", false);
            open(app, &opened, tx);
        })
        .on_unmount(move |app: &mut AppState, _| {
            // Another source's sheet may have opened in its place already.
            if state_is_of(app, &closed) {
                start_over(app, None);
            }
        })
}

fn state_is_of(app: &mut AppState, about: &About) -> bool {
    state(app).of.as_ref() == Some(about)
}

fn start_over(app: &mut AppState, of: Option<About>) {
    let state = state(app);
    *state = ImportState {
        of,
        asked: state.asked,
        ..ImportState::default()
    };
}

/// Starts the sheet over and has it look around. One that is filled in for this already, as scenes do, stays as it is.
fn open(app: &mut AppState, about: &About, tx: &mut Tx) {
    if state_is_of(app, about) {
        return;
    }
    start_over(app, Some(about.clone()));
    match source(about) {
        ImportSource::Linear => linear::load(app, tx),
        ImportSource::T3 => t3::load(app, tx),
        ImportSource::Rex => rex::load(app, tx),
        ImportSource::DueToday => due::load(app, tx),
    }
}

fn cancel() -> Button {
    Button::secondary("Cancel")
        .key("close-sheet")
        .on_press(|app: &mut AppState, _| app.sheet = None)
}

/// Closes the sheet to show the card that was there already.
fn show_card(app: &mut AppState, card: CardId, tx: &mut Tx) {
    app.sheet = None;
    app.run(Command::OpenCard(card), tx);
}

/// The line at the left of the bottom bar.
fn footnote(theme: &Theme, words: impl Into<String>) -> El {
    theme
        .text(words, TypeRole::Meta, theme.p.text_faint)
        .max_lines(2)
        .shrink()
        .min_w(0.0)
}

/// T3 or Rex, for who uses both.
fn sources(app: &AppState, theme: &Theme, shown: ImportSource) -> Option<El> {
    let pick = |app: &mut AppState, index, _: &mut Tx| {
        let source = [ImportSource::T3, ImportSource::Rex][index];
        let (board, column) = (board(app), column(app));
        if let Some(sheet) = &mut app.sheet {
            sheet.about = About::Import {
                source,
                board,
                column,
            };
        }
    };
    let selected = usize::from(shown == ImportSource::Rex);
    let is_used = app.settings().rex.enabled;
    is_used.then(|| segmented(theme, "Import from", &["T3 Code", "Rex"], selected, pick))
}

/// The board's choice whether a session becomes a Linear issue, as changed in this sheet. Nothing on a board without
/// Linear.
fn ticket_toggle(
    theme: &Theme,
    board: Option<&Board>,
    choice: Option<bool>,
    set: fn(&mut ImportState, bool),
) -> Option<El> {
    let board = board.filter(|board| board.linear.is_some())?;
    let on = choice.unwrap_or(board.create_ticket_for_sessions);
    let help = if on {
        "The card becomes a Linear issue on the next sync"
    } else {
        "The card stays on this board and never syncs to Linear (you can create the ticket later)"
    };
    let flip = move |app: &mut AppState, _: &mut Tx| set(state(app), !on);
    Some(form::toggle(theme, "create-ticket", "Create Linear ticket", on, flip).help(help))
}

/// Remembers the ticket choice on the board, as the next import starts from it.
fn remember_ticket(board: BoardId, choice: Option<bool>) -> Option<EngineCommand> {
    let field = BoardField::CreateTicketForSessions(choice?);
    Some(BoardCommand::Edit(board, field).into())
}

/// Changes the boards; a refusal is for the sheet to show.
fn change(app: &mut AppState, command: EngineCommand, tx: &mut Tx) -> Result<Made, String> {
    let Some(engine) = app.engine() else {
        return Err("There are no boards yet.".to_owned());
    };
    let made = engine.apply(command).map(|outcome| outcome.made);
    app.settle(tx);
    made.map_err(|why| why.to_string())
}
