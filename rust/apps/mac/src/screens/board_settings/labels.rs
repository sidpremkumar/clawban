//! The labels the board's agents put on their pull requests, picked from the repo's own or typed.

use std::path::PathBuf;

use clawban_domain::card::Card;
use clawban_domain::pr::labels::{
    self, Label, card_repos, is_picked, other_folders, takes_dark_text, toggled,
};
use clawban_engine::command::{BoardCommand, BoardField};
use clawban_engine::engine::Engine;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, Field, PopoverTrigger, icons, popover, status_dot};
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, icon, row};

use super::{Settings, Sheet, saved, state};
use crate::screens::board::columns::drawn;
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Refused};
use crate::screens::settings::repos::NoLabels;
use crate::shell::state::AppState;
use crate::shell::views;

type Listed = Result<Vec<Label>, NoLabels>;

#[derive(Default)]
pub(super) struct Labels {
    /// The folder they were listed for, and the answer once it is there.
    pub list: Option<(PathBuf, Option<Listed>)>,
    /// The repo they are listed from on a board without one, whose cards use several.
    chosen: Option<PathBuf>,
    pub is_open: bool,
    query: TextEdit,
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
    settings.labels.is_open = false;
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
        rows.push(picker(sheet, labels.map(Vec::as_slice), &name, layer));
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

// Picking.

fn toggle(app: &mut AppState, name: &str) {
    let draft = &mut state(app).draft;
    let picked = toggled(&draft.labels(), name);
    draft.set_labels(&picked);
}

fn picker(sheet: &Sheet<'_>, labels: Option<&[Label]>, repo: &str, layer: &mut Vec<El>) -> El {
    let (theme, state) = (sheet.theme, sheet.state);
    let picked = state.draft.labels();
    let chips = picked.iter().map(|name| chip(theme, name, labels, repo));
    let chips = row().w_full().flex_wrap().gap(5.0).children(chips);
    let add = Button::secondary("Add label")
        .key("add-label")
        .leading(icons::named("plus"))
        .disabled(labels.is_none())
        .on_press(|app: &mut AppState, tx| {
            let labels = &mut self::state(app).labels;
            labels.is_open = !labels.is_open;
            labels.query = TextEdit::default();
            tx.focus("label-query", true);
        })
        .build(theme);
    let trigger = PopoverTrigger {
        key: "label-picker",
        label: "Labels",
        open: state.labels.is_open,
        button: add,
    };
    let close = |app: &mut AppState, _: &mut Tx| self::state(app).labels.is_open = false;
    let list = || list(theme, state, labels.unwrap_or_default(), &picked, repo);
    let add = popover(theme, trigger, list, close, layer);
    let loading = labels
        .is_none()
        .then(|| form::note(theme, "Loading labels…"));
    col()
        .w_full()
        .gap(6.0)
        .children((!picked.is_empty()).then_some(chips))
        .children(loading)
        .child(row().child(add))
}

fn chip(theme: &Theme, name: &str, labels: Option<&[Label]>, repo: &str) -> El {
    let p = &theme.p;
    let one = [name.to_owned()];
    let label = labels.and_then(|labels| labels.iter().find(|l| is_picked(&l.name, &one)));
    let is_missing = labels.is_some() && label.is_none();
    let color = label.and_then(|label| label.color);
    let fill = color.map_or(p.ink().with_alpha(0.14), drawn);
    let ink = match color {
        Some(color) if takes_dark_text(color) => ThemeColor::BLACK,
        Some(_) => ThemeColor::WHITE,
        None => p.text,
    };
    let help = match label {
        _ if is_missing => format!("Not in {repo}: create it on GitHub or remove it."),
        Some(label) => label.description.clone(),
        None => String::new(),
    };
    let size = theme.t.icon_size(TypeRole::Micro);
    let warning = is_missing.then(|| {
        icon(&icons::WARNING_FILL, size)
            .color(p.amber_text.color())
            .label("Not in the repo")
    });
    let own = name.to_owned();
    let cross = icon(icons::named("xmark"), size).color(ink.color());
    let remove = views::ring(theme, el().padding(2.0).child(cross))
        .key(format!("remove-label-{name}"))
        .role("button")
        .label(format!("Remove {name}"))
        .help(format!("Remove {name}"))
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| toggle(app, &own));
    let shown = label.map_or(name, |label| &label.name);
    let chip = row()
        .key(format!("label-{name}"))
        .center_y()
        .gap(4.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(fill.color())
        .children(warning)
        .child(theme.text(shown, TypeRole::Micro, ink))
        .child(remove);
    if help.is_empty() {
        chip
    } else {
        chip.help(help)
    }
}

fn list(theme: &Theme, state: &Settings, all: &[Label], picked: &[String], repo: &str) -> El {
    let shown = labels::search(all, &state.labels.query.text);
    let first = shown.first().map(|label| label.name.clone());
    let search = Field::new("Search labels", &state.labels.query)
        .placeholder("Search labels")
        .key("label-query")
        .on_edit(|app: &mut AppState| &mut self::state(app).labels.query)
        .on_submit(move |app: &mut AppState, _| {
            if let Some(name) = &first {
                toggle(app, name);
            }
        })
        .build(theme);
    let words = |words: String| {
        let words = theme.text(words, TypeRole::Meta, theme.p.text_dim);
        col().padding(12.0).child(words.wrap().role("status"))
    };
    let body = if all.is_empty() {
        words(format!("{repo} has no labels. Create them on GitHub."))
    } else if shown.is_empty() {
        words("No labels match.".to_owned())
    } else {
        let rows = shown.into_iter().map(|label| choice(theme, label, picked));
        col()
            .key("labels")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(col().w_full().padding(8.0).gap(1.0).children(rows))
    };
    col()
        .w(theme.t.scaled(320.0))
        .h(theme.t.scaled(320.0))
        .child(col().w_full().padding(8.0).child(search))
        .child(clawban_kit::ui::rule(theme))
        .child(body)
}

fn choice(theme: &Theme, label: &Label, picked: &[String]) -> El {
    let p = &theme.p;
    let is_on = is_picked(&label.name, picked);
    let title = if is_on {
        theme.strong(&label.name, TypeRole::Body, p.text)
    } else {
        theme.text(&label.name, TypeRole::Body, p.text)
    };
    let about = (!label.description.is_empty()).then(|| {
        theme
            .text(&label.description, TypeRole::Meta, p.text_dim)
            .max_lines(2)
    });
    let face = row()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(
            col()
                .pt(5.0)
                .child(status_dot(label.color.map_or(p.text_faint, drawn), 9.0)),
        )
        .child(col().grow(1.0).min_w(0.0).child(title).children(about));
    let name = label.name.clone();
    let key = format!("pick-{name}");
    form::tick(theme, (&key, &label.name), is_on, face, move |app, _| {
        toggle(app, &name);
    })
}
