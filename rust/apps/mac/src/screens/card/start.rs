//! Starting an agent for a card that has none.
//!
//! Which model it uses, its project in T3 and a Linear ticket as its prompt need what the engine's lookups read, which
//! aren't there yet.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::workspace::RexWorkspace;
use clawban_domain::ids::CardId;
use clawban_engine::monitor::start::StartOptions;
use clawban_kit::effects::spinner;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use clawban_kit::ui::{Button, Field};
use rune::{El, Tx, row};
use rune_kit::Checkbox;

use super::Shown;
use super::cta::PrimaryCta;
use super::parts::{key, picker};
use crate::screens::board::menus::{Menu, Pick};
use crate::shell::state::AppState;

pub fn view(shown: &Shown<'_>) -> Vec<El> {
    let (app, theme, id) = (shown.app, shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let workspace = &shown.detail.workspace;
    let is_rex = workspace.runtime == RuntimeKind::Rex;
    let has_place = if is_rex {
        workspace.rex.is_some()
    } else {
        workspace.t3.is_some()
    };
    let mut blocks = Vec::new();
    if is_rex && !has_place {
        let lead = icons::glyph(theme, &icons::TERMINAL, TypeRole::Meta, p.text_dim);
        let choose = picker(
            theme,
            key("repo", id),
            "Choose Rex repository for card",
            "Choose a Rex repo…".to_owned(),
            lead,
        );
        blocks.push(row().child(
            choose.on_press(move |app: &mut AppState, tx: &mut Tx| open_repos(app, id, tx)),
        ));
    }
    let is_starting = app.agents().is_some_and(|a| a.starting.contains(&id));
    if is_starting {
        let says = if is_rex {
            "Starting Rex pane…"
        } else {
            "Starting thread…"
        };
        blocks.push(
            row()
                .role("status")
                .center_y()
                .gap(6.0)
                .child(spinner(p.indigo.color(), theme.t.scaled(11.0), 1.5))
                .child(theme.text(says, TypeRole::Meta, p.text_dim)),
        );
    } else {
        blocks.push(buttons(shown, is_rex, has_place));
    }
    let start = app.card_panel(id).map(|panel| &panel.start);
    if let Some(start) = start.filter(|start| start.options_open) {
        let (base, own_folder) = match (is_rex, workspace.rex, workspace.t3) {
            (true, Some(rex), _) => (rex.base_branch.as_str(), rex.project_folder),
            (false, _, Some(t3)) => (t3.base_branch.as_str(), t3.project_folder),
            _ => ("main", false),
        };
        let is_on = start.worktree.unwrap_or(!own_folder);
        blocks.push(
            Field::new("Extra instructions", &start.extra)
                .key(key("extra", id))
                .placeholder("Extra instructions (optional)")
                .lines(1, 4)
                .on_edit(move |app: &mut AppState| &mut app.card_panel_mut(id).start.extra)
                .on_submit(move |app: &mut AppState, tx: &mut Tx| {
                    if has_place && !is_starting {
                        app.start_from_panel(id, tx);
                    }
                })
                .build(theme),
        );
        blocks.push(
            Checkbox::new(is_on)
                .label(format!("New worktree off {base}"))
                .on_toggle(move |app: &mut AppState| {
                    app.card_panel_mut(id).start.worktree = Some(!is_on);
                })
                .build(&theme.kit)
                .key(key("worktree", id)),
        );
    }
    blocks
}

fn buttons(shown: &Shown<'_>, is_rex: bool, has_place: bool) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let (label, runtime) = if is_rex {
        ("Start in Rex", RuntimeKind::Rex)
    } else {
        ("Start agent", RuntimeKind::T3)
    };
    let help = match (is_rex, has_place) {
        (true, false) => "Pick a local git repository first.",
        (false, false) => "Pick a T3 Code project first.",
        (true, true) => "Starts a Rex pane with the card as the prompt.",
        (false, true) => "Starts a thread with the card as the prompt.",
    };
    let start = Button::primary(label)
        .leading(&icons::PLAY)
        .key(shown.button_key("start", PrimaryCta::Start(runtime)))
        .help(help)
        .disabled(!has_place)
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.start_from_panel(id, tx));
    let start = start.build(theme).grow(1.0);
    let is_open = shown
        .app
        .card_panel(id)
        .is_some_and(|panel| panel.start.options_open);
    let options = Button::icon(&icons::SLIDERS, "Start options")
        .key(key("start-options", id))
        .help("Start options")
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            let start = &mut app.card_panel_mut(id).start;
            start.options_open = !start.options_open;
        });
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(if is_rex {
            start.label("Start agent in Rex")
        } else {
            start
        })
        .child(options.build(theme).expanded(is_open))
}

/// The repos the user added in Settings.
pub fn repos(app: &AppState) -> Menu {
    let mut menu = Menu::default();
    let settings = app.settings();
    if settings.rex.local_repos.is_empty() {
        menu.add_with("No registered local repositories", Pick::Refresh, |item| {
            item.enabled(false)
        });
    }
    for repo in &settings.rex.local_repos {
        let workspace = RexWorkspace {
            repo_title: repo.title.clone(),
            base_branch: repo.default_branch.clone(),
            use_clove: repo.uses_clove,
            ..RexWorkspace::new(repo.path.clone())
        };
        let title = format!("{} — {}", repo.title, repo.path);
        menu.add(title, Pick::Repo(Box::new(workspace)));
    }
    menu
}

fn open_repos(app: &AppState, id: CardId, tx: &mut Tx) {
    repos(app).open(Some(id), key("repo", id), tx);
}

impl AppState {
    fn start_from_panel(&mut self, id: CardId, tx: &mut Tx) {
        let start = self.card_panel(id).map(|panel| &panel.start);
        let options = start.map_or_else(StartOptions::default, |start| StartOptions {
            extra: start.extra.text.to_string(),
            worktree: start.worktree,
            ..StartOptions::default()
        });
        self.start_agent(id, options, tx);
    }
}
