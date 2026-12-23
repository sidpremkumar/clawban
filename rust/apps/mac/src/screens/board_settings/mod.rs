//! A board's settings, and the sheet that makes a new one: how it looks, where its agents work, its columns. Nothing
//! changes until Save.

mod agents;
pub mod columns;
mod draft;
mod general;
mod labels;
pub mod models;
mod save;
mod scenes;
#[cfg(test)]
mod tests;
mod worktrees;

use clawban_domain::board::{Board, LinearLink};
use clawban_domain::ids::BoardId;
use clawban_engine::sync::suggest::Prefill;
use clawban_integrations::linear::model::{Project, Team};
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Button, SheetChrome, icons};
use rune::{Cx, El, Image, ImageCache, Tx, col};

use self::draft::{Draft, Kind};
use super::Screen;
use super::settings::form;
use super::settings::outside::{Outside, Refused};
use super::settings::repos::{RepoFacts, Workspaces};
use crate::shell::command::Command;
use crate::shell::dialogs::Dialog;
use crate::shell::route::{About, Route};
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    scenes: scenes::ALL,
    size: (580.0, 640.0),
    // Nothing in the form is saved before its button is pressed, and it is all lost with the sheet.
    has_draft: |_| true,
    ..Screen::new(
        Route::BoardSettings,
        ("board_settings", "Board settings"),
        view,
    )
};

/// What the sheet keeps while it is up.
struct Settings {
    /// What it was opened for; `None` while it isn't up.
    of: Option<About>,
    /// Counts what was asked for, and where the count was when the sheet opened, so an answer that comes too late is
    /// dropped.
    asked: u64,
    opened_at: u64,
    draft: Draft,
    /// The control that has the focus, and is in view, when the sheet opens.
    starts_at: &'static str,
    saving: bool,
    /// Why it wasn't saved.
    error: Option<Refused>,
    /// `None` until T3 was looked at.
    workspaces: Option<Workspaces>,
    /// The folder the facts are about, and the facts once they are there.
    repo: Option<(String, Option<RepoFacts>)>,
    /// Why the folder the user picked can't be used.
    repo_error: Option<String>,
    /// Another runtime, until the user says yes to it.
    switch: Option<clawban_domain::agent_runtime::RuntimeKind>,
    linear: Linear,
    pictures: Pictures,
    color: columns::OpenColor,
    labels: labels::Labels,
    trees: worktrees::Trees,
}

/// The teams and projects a new board can mirror.
#[derive(Default)]
struct Linear {
    /// `None` until the saved keys were looked at.
    connected: Option<Result<bool, Refused>>,
    loading: bool,
    error: Option<Refused>,
    teams: Vec<Team>,
    projects: Vec<Project>,
}

/// The picture on show, decoded.
#[derive(Default)]
struct Pictures {
    cache: Option<ImageCache>,
    shown: Option<Image>,
    loading: bool,
    error: Option<Refused>,
}

impl Linear {
    const fn is_connected(&self) -> bool {
        matches!(self.connected, Some(Ok(true)))
    }

    fn link(&self, draft: &Draft) -> Option<LinearLink> {
        let team = self
            .teams
            .iter()
            .find(|t| Some(&t.id) == draft.team.as_ref())?;
        let is_it = |p: &&Project| Some(&p.id) == draft.project.as_ref();
        let project = self.projects.iter().find(is_it);
        Some(LinearLink {
            team_id: team.id.clone(),
            team_key: team.key.clone(),
            team_name: team.name.clone(),
            project_id: project.map(|p| p.id.clone()),
            project_name: project.map(|p| p.name.clone()),
            last_synced_at: None,
            last_sync_error: None,
        })
    }
}

impl Pictures {
    /// Shows this picture, decoded on another thread.
    fn show(&mut self, bytes: Vec<u8>, app: Option<rune::AppHandle<AppState>>) {
        let cache = self.cache.get_or_insert_with(|| {
            ImageCache::new(std::sync::Arc::new(move || {
                if let Some(app) = &app {
                    app.update(|_, _| {});
                }
            }))
        });
        self.shown = Some(cache.load(bytes));
    }
}

impl Settings {
    /// Marks a new question; its answer counts only while [`Self::is_current`] with the number.
    fn ask(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    /// Whether the sheet is still the one that asked.
    fn is_current(&self, asked: u64) -> bool {
        self.of.is_some() && asked > self.opened_at
    }

    fn prefill(&self) -> Option<&Prefill> {
        prefill_of(self.of.as_ref()?)
    }

    fn can_save(&self) -> bool {
        self.draft.can_save(self.linear.is_connected())
    }

    fn facts(&self) -> Option<&RepoFacts> {
        self.repo.as_ref()?.1.as_ref()
    }
}

/// The sheet's own; it is there while the sheet is.
fn state(app: &mut AppState) -> &mut Settings {
    if app.screens.get::<Settings>().is_none() {
        let made = fresh(app, None, 0);
        app.screens.insert(made);
    }
    app.screens.get_mut().expect("it was just put there")
}

/// The board the sheet is about; `None` for a new one.
fn board_of(app: &AppState, about: &About) -> Option<BoardId> {
    match about {
        About::Board(board) => Some(*board),
        About::NewBoard | About::NewBoardFor(_) => None,
        _ => app.selected,
    }
}

/// What a new board starts with, when it was suggested.
const fn prefill_of(about: &About) -> Option<&Prefill> {
    match about {
        About::NewBoardFor(prefill) => Some(prefill),
        _ => None,
    }
}

/// Filled in from the board or for a suggested project, with nothing looked up yet.
fn fresh(app: &AppState, of: Option<About>, asked: u64) -> Settings {
    let settings = app.settings();
    let today = Outside::of(app).today();
    let view = app.view();
    let board = of.as_ref().and_then(|about| board_of(app, about));
    let board = view.as_ref().and_then(|view| view.board(board?));
    let prefill = of.as_ref().and_then(prefill_of);
    let draft = match (board, prefill) {
        (Some(board), _) => Draft::of(board, &settings, today),
        (None, Some(prefill)) => Draft::filled(prefill, &settings, today),
        (None, None) => Draft::new(&settings, today),
    };
    Settings {
        of,
        asked,
        opened_at: asked,
        draft,
        // The first thing that takes the focus may be a menu, but a new board needs a name first.
        starts_at: "board-name",
        saving: false,
        error: None,
        workspaces: None,
        repo: None,
        repo_error: None,
        switch: None,
        linear: Linear::default(),
        pictures: Pictures::default(),
        color: columns::OpenColor::default(),
        labels: labels::Labels::default(),
        trees: worktrees::Trees::default(),
    }
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let Some(sheet) = &app.sheet else {
        return col();
    };
    let state = app.screens.get::<Settings>();
    let state = state.filter(|state| state.of.as_ref() == Some(&sheet.about));
    let theme = app.theme();
    let mut layer = Vec::new();
    let shown = state.map(|state| filled(app, &theme, state, &mut layer));
    let (opened, closed) = (sheet.about.clone(), sheet.about.clone());
    col()
        .key(format!("board-settings-{:?}", sheet.about))
        .w_full()
        .h_full()
        .children(shown)
        .children(layer)
        .on_mount(move |app: &mut AppState, tx| {
            open(app, &opened, tx);
            let first = self::state(app).starts_at;
            tx.focus(first, false);
            tx.instant();
            tx.scroll_center(first);
        })
        .on_unmount(move |app: &mut AppState, _| {
            if state_is_of(app, &closed) {
                self::state(app).of = None;
            }
        })
}

fn state_is_of(app: &AppState, about: &About) -> bool {
    let state = app.screens.get::<Settings>();
    state.is_some_and(|state| state.of.as_ref() == Some(about))
}

/// Fills the sheet in from the board and looks around. One that is filled in for this already, as scenes do, stays.
fn open(app: &mut AppState, about: &About, tx: &mut Tx) {
    if state_is_of(app, about) {
        return;
    }
    let asked = app.screens.get::<Settings>().map_or(0, |s| s.asked);
    let state = fresh(app, Some(about.clone()), asked);
    app.screens.insert(state);
    look_around(app, tx);
}

/// Asks T3, git and Linear's saved keys, each when it matters.
fn look_around(app: &mut AppState, tx: &mut Tx) {
    let outside = Outside::of(app);
    let asked = state(app).ask();
    let work = move || (outside.workspaces(), outside.has_linear());
    let done = move |app: &mut AppState, found, tx: &mut Tx| looked_around(app, asked, found, tx);
    app.in_background(work, done, tx);
    general::load_picture(app, tx);
    agents::look_at_repo(app, false, tx);
    worktrees::scan(app, tx);
}

/// Takes over what was found, which may be long after the sheet came on show.
fn looked_around(
    app: &mut AppState,
    asked: u64,
    (workspaces, connected): (Workspaces, Result<bool, Refused>),
    tx: &mut Tx,
) {
    let state = state(app);
    if !state.is_current(asked) {
        return;
    }
    if state.prefill().is_some() {
        state.draft.agents.keep_to(&workspaces.projects);
    }
    state.workspaces = Some(workspaces);
    state.linear.connected = Some(connected);
    // The Linear part asked for its teams when it came on show, but nobody knew then whether there is a key.
    if state.draft.is_new() && state.draft.kind == Kind::Linear {
        general::load_teams(app, tx);
    }
    labels::load(app, false, tx);
}

/// The board as it is saved now; `None` for a new one.
fn saved<'v>(view: Option<&'v clawban_engine::query::View>, state: &Settings) -> Option<&'v Board> {
    view?.board(state.draft.board?)
}

fn filled(app: &AppState, theme: &Theme, state: &Settings, layer: &mut Vec<El>) -> El {
    let view = app.view();
    let board = saved(view.as_deref(), state);
    let settings = app.settings();
    let draft = &state.draft;
    let shows_rex = draft::shows_rex(&settings, board);
    let sheet = Sheet {
        app,
        theme,
        state,
        board,
        shows_rex,
    };
    let is_new = draft.is_new();
    let mut cards = vec![general::card(&sheet)];
    match draft.kind {
        Kind::Linear => cards.push(general::linear(&sheet, layer)),
        Kind::DueDay if is_new => cards.push(general::due_day(&sheet)),
        _ => {}
    }
    cards.push(general::review(&sheet));
    cards.push(agents::card(&sheet, layer));
    if is_new && draft.kind == Kind::Linear {
        cards.push(general::new_captain(&sheet));
    }
    cards.extend(models::cards(&sheet, layer));
    cards.extend(labels::card(&sheet, layer));
    cards.extend(worktrees::card(&sheet));
    if !is_new {
        cards.push(general::captain(&sheet));
    }
    cards.extend(columns::card(&sheet, layer));
    if !is_new {
        cards.push(general::elsewhere(&sheet));
        cards.extend(draft.board.map(|board| delete(theme, board)));
    }
    let primary = Button::primary(if is_new { "Create Board" } else { "Save" })
        .key("save-board")
        .disabled(!state.can_save())
        .busy(state.saving)
        .on_press(save::save);
    let subtitle = match board {
        None => "A board is a set of columns with cards in them. Hand any card to a coding agent and the board \
                 tracks its progress."
            .to_owned(),
        Some(board) => format!(
            "Change how “{}” looks and how agents work on its cards.",
            board.name
        ),
    };
    let (title, icon) = if is_new {
        ("New Board", "plus")
    } else {
        ("Board Settings", "slider.horizontal.3")
    };
    let error = state.error.as_ref().map(|why| form::refusal(theme, why));
    let body = col()
        .w_full()
        .h_full()
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(form::page("board-settings-page", cards)),
        )
        .children(error.map(|error| col().w_full().px(16.0).py(8.0).child(error)));
    SheetChrome::new(title, primary)
        .icon(icons::named(icon))
        .subtitle(subtitle)
        .cancel(
            Button::secondary("Cancel")
                .key("close-sheet")
                .on_press(|app: &mut AppState, _| app.sheet = None),
        )
        .build(theme, body)
}

fn delete(theme: &Theme, board: BoardId) -> El {
    Button::secondary("Delete Board…")
        .key("delete-board")
        .leading(icons::named("trash"))
        .tint(theme.p.red_text)
        .on_press(move |app: &mut AppState, _| {
            // The question is the window's own, and it stands under a sheet.
            app.sheet = None;
            app.dialog = Some(Dialog::DeleteBoard(board));
        })
        .build(theme)
}

/// What every card of the sheet is drawn from.
struct Sheet<'a> {
    app: &'a AppState,
    theme: &'a Theme,
    state: &'a Settings,
    board: Option<&'a Board>,
    shows_rex: bool,
}

/// A button to the part of the settings that has something for every board.
fn open_settings(key: &str) -> Button {
    Button::secondary("Open Settings…")
        .key(key)
        .on_press(|app: &mut AppState, tx| app.run(Command::Settings(None), tx))
}

/// Ends a group within a card.
fn divider(theme: &Theme) -> El {
    clawban_kit::ui::rule(theme)
}
