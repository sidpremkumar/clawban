//! "PR labels…": the GitHub labels a card's pull requests get instead of its board's. What is on GitHub already stays.

mod scenes;
#[cfg(test)]
mod tests;

use std::convert::Infallible;
use std::path::Path;

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::CardId;
use clawban_domain::pr::labels::{Label, normalize, override_for, prs_to_label, toggled};
use clawban_engine::command::{CardCommand, CardField};
use clawban_engine::outbound::{Act, Answer};
use clawban_engine::services::Desk;
use clawban_integrations::github::GhError;
use clawban_integrations::github::labels::{LabelError, LabelSource};
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Button, Field, SheetChrome, icons};
use rune::{Cx, El, TextEdit, Tx, col, el, row};

use super::sheet::{about, cancel, footnote};
use crate::screens::Screen;
use crate::screens::bridge::act::Sent;
use crate::screens::settings::form;
use crate::screens::settings::label_picker::{Adding, Hooks, LabelPicker};
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    scenes: scenes::ALL,
    size: (500.0, 270.0),
    ..Screen::new(Route::CardLabels, ("card/labels", "PR Labels"), view)
};

/// What the sheet keeps while it is up.
#[derive(Default)]
struct State {
    of: Option<CardId>,
    /// The labels picked, with commas between them.
    text: TextEdit,
    /// The same as the sheet opened with them.
    first: Vec<String>,
    /// What the repo has; `None` while it is asked.
    found: Option<Result<Vec<Label>, LabelError>>,
    adding: Adding,
}

impl State {
    fn picked(&self) -> Vec<String> {
        normalize([&self.text.text])
    }

    fn set(&mut self, names: &[String]) {
        self.text = TextEdit::new(names.join(", "));
    }
}

fn state(app: &mut AppState) -> &mut State {
    form::kept(app)
}

/// Starts with the labels the card's pull requests get now.
fn open(app: &mut AppState, id: CardId, tx: &mut Tx) {
    if state(app).of == Some(id) {
        return;
    }
    let view = app.view();
    let card = view.as_ref().and_then(|view| view.card(id));
    let board = card.and_then(|card| view.as_ref()?.board(card.board_id));
    let now = card
        .zip(board)
        .map(|(card, board)| card.agent_pr_labels(board));
    let now = now.unwrap_or_default();
    let mut new = State {
        of: Some(id),
        first: now.clone(),
        ..State::default()
    };
    new.set(&now);
    *state(app) = new;
    load(app, id, false, tx);
}

fn load(app: &mut AppState, id: CardId, again: bool, tx: &mut Tx) {
    state(app).found = None;
    let view = app.view();
    let card = view.as_ref().and_then(|view| view.card(id));
    let root = card.and_then(|card| root(card, view.as_ref()?.board(card.board_id)?));
    let lookups = app.engine().map(|engine| engine.ports().lookups.clone());
    let (Some(root), Some(lookups)) = (root, lookups) else {
        return;
    };
    let source = LabelSource::Folder(root.into());
    let done = move |app: &mut AppState, found, _: &mut Tx| {
        if state(app).of == Some(id) {
            state(app).found = Some(found);
        }
    };
    app.in_background(move || lookups.labels(&source, again), done, tx);
}

/// The folder of the repo its agent works in.
fn root(card: &Card, board: &Board) -> Option<String> {
    Workspace::of(card, Some(board)).root().map(str::to_owned)
}

fn save(app: &mut AppState, id: CardId, tx: &mut Tx) {
    let view = app.view();
    let card = view.as_ref().and_then(|view| view.card(id));
    let board = card.and_then(|card| view.as_ref()?.board(card.board_id));
    let Some(board) = board else { return };
    let own = override_for(&state(app).picked(), &board.pr_labels);
    let edit = CardCommand::Edit(id, vec![CardField::PrLabels(own)]);
    if app.apply(edit, tx).is_none() {
        return;
    }
    app.sheet = None;
    label_open_pulls(app, id, tx);
}

/// Has the card's open pull requests that have no labels yet get them, or says which would.
fn label_open_pulls(app: &mut AppState, id: CardId, tx: &mut Tx) {
    let view = app.view();
    let card = view.as_ref().and_then(|view| view.card(id));
    let board = card.and_then(|card| view.as_ref()?.board(card.board_id));
    let Some((card, board)) = card.zip(board) else {
        return;
    };
    let known = app.agents().map(|agents| agents.pulls.clone());
    let details = |url: &str| known.as_ref()?.iter().find(|pr| pr.url == url).cloned();
    let pulls = prs_to_label(card, board, None, details);
    let pulls: Vec<_> = pulls.iter().map(|pr| pr.url.clone()).collect();
    let is_live = app.is_live();
    // The services may know of pull requests the board hasn't heard of yet.
    if !is_live && pulls.is_empty() {
        return;
    }
    let act = Act::AddLabels {
        pull: pulls.join(", "),
        labels: card.agent_pr_labels(board),
    };
    let label = move |desk: &Desk| {
        if !is_live {
            return Ok::<_, Infallible>(Answer::DryRun);
        }
        desk.monitor.label_unlabelled(id);
        Ok(Answer::Done(()))
    };
    app.act_outside(act.to_string(), label, |_, _: Sent<()>, _| {}, tx);
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let Some(id) = about(app) else { return col() };
    let theme = app.theme();
    let view = app.view();
    let card = view.as_ref().and_then(|view| view.card(id));
    let board = card.and_then(|card| view.as_ref()?.board(card.board_id));
    let state = app
        .screens
        .get::<State>()
        .filter(|state| state.of == Some(id));
    let shown = card.zip(board).zip(state);
    let is_changed = shown.is_some_and(|((_, board), state)| {
        let picked = state.picked();
        picked != state.first && override_for(&picked, &board.pr_labels) != own(card, board)
    });
    let subtitle = card.map_or_else(
        || "GitHub labels to add to this card's pull requests.".to_owned(),
        |card| {
            let title = &card.title;
            format!("GitHub labels to add to pull requests opened for “{title}”.")
        },
    );
    let mut layer = Vec::new();
    let body = shown.map(|((card, board), state)| body(&theme, (card, board), state, &mut layer));
    let primary = Button::primary("Save")
        .key("save-labels")
        .disabled(!is_changed)
        .on_press(move |app: &mut AppState, tx: &mut Tx| save(app, id, tx));
    let footer = "Unlabelled open PRs get these on save; previously labelled PRs keep theirs.";
    let chrome = SheetChrome::new("PR Labels", primary)
        .icon(&icons::TAG)
        .subtitle(subtitle)
        .footer(footnote(&theme, footer))
        .cancel(cancel());
    col()
        .key("card-labels")
        .w_full()
        .h_full()
        .child(chrome.build(&theme, col().w_full().h_full().children(body)))
        .children(layer)
        .on_mount(move |app: &mut AppState, tx: &mut Tx| open(app, id, tx))
        .on_unmount(|app: &mut AppState, _: &mut Tx| *self::state(app) = State::default())
}

/// The card's own labels as they are saved.
fn own(card: Option<&Card>, board: &Board) -> Option<Vec<String>> {
    let card = card?;
    match &card.pr_label_override {
        Some(own) => Some(normalize(own)),
        // Older builds added a card's labels to the board's.
        None => (!card.pr_labels.is_empty()).then(|| card.agent_pr_labels(board)),
    }
}

fn body(theme: &Theme, (card, board): (&Card, &Board), state: &State, layer: &mut Vec<El>) -> El {
    let id = card.id;
    let root = root(card, board);
    let repo = root.as_ref().and_then(|root| Path::new(root).file_name());
    let repo = repo.map_or("the repo".into(), |name| name.to_string_lossy());
    let is_picker = root.is_some() && matches!(state.found, None | Some(Ok(_)));
    let picked = state.picked();
    let labels = if is_picker {
        let found = state.found.as_ref().and_then(|found| found.as_ref().ok());
        let picker = LabelPicker {
            labels: found.map(Vec::as_slice),
            picked: &picked,
            repo: &repo,
            adding: &state.adding,
            hooks: Hooks {
                adding: |app| &mut self::state(app).adding,
                toggle: |app, name| {
                    let state = self::state(app);
                    state.set(&toggled(&state.picked(), name));
                },
            },
        };
        picker.build(theme, layer)
    } else {
        Field::new("Labels", &state.text)
            .placeholder("security-audit, ai-generated")
            .key("card-label-names")
            .autofocus()
            .on_edit(|app: &mut AppState| &mut self::state(app).text)
            .on_submit(move |app: &mut AppState, tx: &mut Tx| save(app, id, tx))
            .build(theme)
    };
    let failed = state.found.as_ref().and_then(|found| found.as_ref().err());
    let failed = failed.filter(|_| root.is_some());
    // Without gh there is nothing to try again: the names are typed.
    let failed = failed.filter(|why| {
        !matches!(
            why,
            LabelError::Gh(GhError::NotInstalled | GhError::NotLoggedIn)
        )
    });
    let failed = failed.map(|why| {
        let retry = Button::secondary("Retry")
            .key("retry-labels")
            .on_press(move |app: &mut AppState, tx| load(app, id, true, tx));
        let why = form::trouble(theme, &format!("Couldn't load labels: {why}"));
        row()
            .key("labels-failed")
            .w_full()
            .center_y()
            .gap(8.0)
            .child(el().grow(1.0).min_w(0.0).child(why))
            .child(retry.build(theme))
    });
    let help = "Added once to each PR this card's agent opens. They must exist in the repo.";
    let own = override_for(&picked, &board.pr_labels);
    let follow = own.is_some().then(|| {
        let names = board.pr_labels.clone();
        Button::secondary("Use board labels")
            .key("use-board-labels")
            .on_press(move |app: &mut AppState, _: &mut Tx| self::state(app).set(&names))
            .build(theme)
    });
    let status = form::note(theme, status(own.as_deref(), &board.pr_labels)).shrink();
    col()
        .w_full()
        .gap(6.0)
        .padding(16.0)
        .child(labels.key("names"))
        .children(failed)
        .child(form::note(theme, help).key("help"))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(status)
                .children(follow),
        )
}

fn status(own: Option<&[String]>, board: &[String]) -> String {
    let words = match (own, board.is_empty()) {
        (None, true) => "The board has no PR labels.",
        (None, false) => "The board's labels.",
        (Some([]), true) => "No labels.",
        (Some([]), false) => "No labels: the board's aren't added.",
        (Some(_), true) => "This card's own labels.",
        (Some(_), false) => return format!("Replaces the board's ({}).", board.join(", ")),
    };
    words.to_owned()
}
