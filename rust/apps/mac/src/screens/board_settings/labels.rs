//! The labels the board's agents put on their pull requests, picked from the repo's own or typed.

use std::path::PathBuf;

use clawban_domain::card::Card;
use clawban_domain::pr::labels::{self, Label, card_repos, other_folders, toggled};
use clawban_engine::command::{BoardCommand, BoardField};
use clawban_engine::engine::Engine;
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Button, Field, icons};
use rune::{El, Tx, col, el, row};

use super::{Settings, Sheet, saved, state};
use crate::screens::settings::form;
use crate::screens::settings::label_picker::{Adding, Hooks, LabelPicker};
use crate::screens::settings::outside::{Outside, Refused};
use crate::screens::settings::repos::NoLabels;
use crate::shell::state::AppState;

type Listed = Result<Vec<Label>, NoLabels>;

#[derive(Default)]
pub(super) struct Labels {
    /// The folder they were listed for, and the answer once it is there.
    pub list: Option<(PathBuf, Option<Listed>)>,
    /// The repo they are listed from on a board without one, whose cards use several.
    chosen: Option<PathBuf>,
    pub adding: Adding,
    labelling: bool,
    /// What became of "Label existing PRs".
    report: Option<String>,
    refused: Option<Refused>,
}

fn cards(app: &AppState, state: &Settings) -> Vec<Card> {
    let view = app.view();
    let board = view.as_deref().zip(state.draft.board);
    board.map_or(Vec::new(), |(view, board)| {
        view.cards_on(board).cloned().collect()
    })
}

/// The projects the board's cards use, when it has no repo of its own.
fn repos(app: &AppState, state: &Settings) -> Vec<labels::ProjectRepo> {
    let view = app.view();
    let Some(board) = saved(view.as_deref(), state).filter(|_| !state.draft.agents.on) else {
        return Vec::new();
    };
    let last = board.last_task_project_id.as_ref();
    card_repos(&cards(app, state), last.map(|id| id.as_str()))
}

/// The folder labels are listed from.
fn folder(app: &AppState, state: &Settings) -> Option<PathBuf> {
    if state.draft.agents.on {
        return state.draft.agents.folder().map(PathBuf::from);
    }
    let folders: Vec<_> = repos(app, state).into_iter().map(|r| r.folder).collect();
    let chosen = state.labels.chosen.as_ref();
    chosen
        .filter(|chosen| folders.contains(chosen))
        .or(folders.first())
        .cloned()
}

/// Agents can open pull requests for this board, or it has labels already.
fn shows(app: &AppState, state: &Settings) -> bool {
    let has = saved(app.view().as_deref(), state).is_some_and(|b| !b.pr_labels.is_empty());
    let cards = cards(app, state);
    has || labels::shows_settings(state.draft.agents.on, &[], &cards)
}

/// Lists the repo's labels, once for each folder.
pub(super) fn load(app: &mut AppState, again: bool, tx: &mut Tx) {
    let Some(settings) = app.screens.get::<Settings>() else {
        return;
    };
    let folder = folder(app, settings).filter(|_| shows(app, settings));
    let outside = Outside::of(app);
    let settings = state(app);
    let Some(folder) = folder else {
        settings.labels.list = None;
        return;
    };
    let had = settings.labels.list.as_ref().map(|(had, _)| had);
    if had == Some(&folder) && !again {
        return;
    }
    settings.labels.list = Some((folder.clone(), None));
    settings.labels.adding.is_open = false;
    let asked = settings.ask();
    let of = folder.clone();
    app.in_background(
        move || outside.labels(&folder),
        move |app, found, _| {
            let state = state(app);
            let is_shown = state.labels.list.as_ref().is_some_and(|(at, _)| *at == of);
            if state.is_current(asked) && is_shown {
                state.labels.list = Some((of, Some(found)));
            }
        },
        tx,
    );
}

pub(super) fn card(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> Option<El> {
    let (app, theme, state) = (sheet.app, sheet.theme, sheet.state);
    if !shows(app, state) {
        return None;
    }
    let repos = repos(app, state);
    let root = folder(app, state);
    let mut rows = Vec::new();
    if repos.len() > 1 {
        rows.push(repo(sheet, &repos, root.as_ref(), layer));
    }
    let list = state.labels.list.as_ref();
    let list = list.filter(|(at, _)| Some(at) == root.as_ref());
    let found = list.map(|(_, found)| found.as_ref());
    let is_picker = matches!(found, Some(None | Some(Ok(_))));
    let name = root.as_ref().and_then(|root| root.file_name());
    let name = name.map_or("the repo".into(), |name| name.to_string_lossy());
    if is_picker {
        let labels = found.flatten().and_then(|found| found.as_ref().ok());
        let picker = LabelPicker {
            labels: labels.map(Vec::as_slice),
            picked: &state.draft.labels(),
            repo: &name,
            adding: &state.labels.adding,
            hooks: Hooks {
                adding: |app| &mut self::state(app).labels.adding,
                toggle,
            },
        };
        rows.push(picker.build(theme, layer));
    } else {
        let field = Field::new("Labels", &state.draft.labels)
            .placeholder("security-audit, ai-generated")
            .key("pr-labels")
            .on_edit(|app: &mut AppState| &mut self::state(app).draft.labels);
        rows.push(form::titled(theme, "Labels", field.build(theme)));
    }
    rows.push(form::note(
        theme,
        help(is_picker, &name, has_others(app, state, root.as_ref())),
    ));
    rows.extend(status(theme, found.flatten()));
    let error = sheet
        .board
        .and_then(|board| board.pr_label_error.as_deref());
    rows.extend(error.map(|why| form::trouble(theme, why)));
    if !state.draft.is_new() {
        rows.push(existing(sheet));
        let report = state.labels.refused.as_ref();
        rows.extend(report.map(|why| form::refusal(theme, why)));
    }
    Some(form::card(theme, "Labels for agent PRs", None, rows))
}

fn has_others(app: &AppState, state: &Settings, root: Option<&PathBuf>) -> bool {
    let root = root.map(|root| root.to_string_lossy());
    let cards = cards(app, state);
    let folders = cards.iter().filter_map(|card| {
        let rex = card.rex.as_ref().map(|rex| rex.repo_path.as_str());
        rex.or(card.t3.as_ref().map(|t3| t3.workspace_root.as_str()))
    });
    !other_folders(root.as_deref(), folders).is_empty()
}

fn help(is_picker: bool, repo: &str, has_others: bool) -> String {
    let mut words = if is_picker {
        format!("GitHub labels from {repo}, added once to each PR an agent opens for this board.")
    } else {
        "Comma-separated GitHub labels added once to each PR an agent opens for this board. They must already exist in \
         the repo."
            .to_owned()
    };
    if has_others {
        words.push_str(" Some cards use another repo; the labels must exist in each repo.");
    }
    words
}

/// Whether the GitHub CLI can be used, going by what it answered.
fn status(theme: &Theme, found: Option<&Result<Vec<Label>, NoLabels>>) -> Vec<El> {
    let p = &theme.p;
    let line = |mark, words: &str, color| {
        let words = form::marked(theme, icons::named(mark), words, color);
        let words = el().w(theme.t.scaled(260.0)).child(words);
        form::labelled(theme, "GitHub CLI", words)
    };
    let unlabelled = || {
        form::note(
            theme,
            "PRs aren't labelled until gh is installed and signed in.",
        )
    };
    match found {
        None => Vec::new(),
        Some(Ok(_)) => {
            vec![line(
                "checkmark.circle.fill",
                "Installed and signed in",
                p.green,
            )]
        }
        Some(Err(NoLabels::NotInstalled)) => vec![
            line("xmark.circle.fill", "gh isn't installed", p.red_text),
            unlabelled(),
        ],
        Some(Err(NoLabels::SignedOut)) => vec![
            line(
                "exclamationmark.triangle.fill",
                "Not signed in: run gh auth login",
                p.amber_text,
            ),
            unlabelled(),
        ],
        Some(Err(NoLabels::Refused(why))) => {
            let retry = Button::secondary("Retry")
                .key("retry-labels")
                .on_press(|app: &mut AppState, tx| load(app, true, tx));
            let why = match why {
                Refused::Because(why) => {
                    form::trouble(theme, &format!("Couldn't load labels: {why}"))
                }
                notice @ Refused::DryRun(_) => form::refusal(theme, notice),
            };
            let line = row().w_full().center_y().gap(8.0);
            vec![
                line.child(col().grow(1.0).min_w(0.0).child(why))
                    .child(retry.build(theme)),
            ]
        }
    }
}

fn repo(
    sheet: &Sheet<'_>,
    repos: &[labels::ProjectRepo],
    root: Option<&PathBuf>,
    layer: &mut Vec<El>,
) -> El {
    let options = repos.iter();
    let options = options.map(|r| (r.folder.to_string_lossy().into_owned(), r.title.clone()));
    let current = root.map_or_else(Default::default, |root| root.to_string_lossy());
    let menu = form::Menu {
        key: "label-repo",
        label: "Repo",
        options: options.collect(),
        current: &current,
        width: 260.0,
        enabled: true,
    };
    let choose = |app: &mut AppState, folder: &str, tx: &mut Tx| {
        state(app).labels.chosen = Some(folder.into());
        load(app, false, tx);
    };
    let menu = menu.build(sheet.app, sheet.theme, layer, choose);
    form::labelled(sheet.theme, "Repo", menu)
}

fn existing(sheet: &Sheet<'_>) -> El {
    let theme = sheet.theme;
    let labels = &sheet.state.labels;
    let has_labels = !sheet.state.draft.labels().is_empty();
    let button = Button::secondary("Label existing PRs")
        .key("label-existing")
        .disabled(!has_labels)
        .busy(labels.labelling)
        .on_press(label_existing);
    let report = labels.report.as_ref().map(|words| form::note(theme, words));
    let row = row().w_full().center_y().gap(8.0);
    row.child(button.build(theme)).children(report)
}

/// Saves the labels as they are, then puts them on every open pull request of the board.
fn label_existing(app: &mut AppState, tx: &mut Tx) {
    let draft = &state(app).draft;
    let (names, board) = (draft.labels(), draft.board);
    let Some(board) = board.filter(|_| !names.is_empty()) else {
        return;
    };
    let desk = app.engine().and_then(Engine::services);
    let labels = &mut state(app).labels;
    labels.report = None;
    labels.refused = None;
    let Some(desk) = desk.filter(|_| app.is_live()) else {
        let names = names.join(", ");
        let would_have = format!("add {names} to the board's open pull requests");
        state(app).labels.refused = Some(Refused::dry_run(would_have));
        return;
    };
    let save = BoardCommand::Edit(board, BoardField::PrLabels(names));
    if app.apply(save, tx).is_none() {
        return;
    }
    let asked = state(app).ask();
    state(app).labels.labelling = true;
    app.in_background(
        move || {
            let report = desk.monitor.label_board(board);
            let why = report.unavailable.map(|why| why.to_string());
            why.unwrap_or_else(|| reported(report.labelled, report.failed))
        },
        move |app, report, _| {
            let state = state(app);
            if state.is_current(asked) {
                state.labels.labelling = false;
                state.labels.report = Some(report);
            }
        },
        tx,
    );
}

pub(super) fn reported(labelled: usize, failed: usize) -> String {
    if labelled == 0 && failed == 0 {
        return "No open PRs.".to_owned();
    }
    let plural = if labelled == 1 { "" } else { "s" };
    let failed = match failed {
        0 => ".".to_owned(),
        _ => format!(", {failed} failed."),
    };
    format!("Labelled {labelled} PR{plural}{failed}")
}

fn toggle(app: &mut AppState, name: &str) {
    let draft = &mut state(app).draft;
    let picked = toggled(&draft.labels(), name);
    draft.set_labels(&picked);
}
