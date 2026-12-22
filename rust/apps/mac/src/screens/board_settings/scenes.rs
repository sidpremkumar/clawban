//! The board settings in each of their states, over the demo's boards.

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::workspace::T3Workspace;
use clawban_engine::sync::suggest::Prefill;
use clawban_integrations::clove::Layout;
use rune::TextEdit;

use super::draft::{IconKind, Kind};
use super::{Settings, fresh};
use crate::screens::Scene;
use crate::screens::settings::fixtures;
use crate::screens::settings::outside::{Outside, Refused};
use crate::screens::settings::repos::{NoLabels, RepoFacts, Workspaces};
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("board_settings/new", |app| fill(app, None, |_| {})),
    ("board_settings/new-linear", |app| {
        fill(app, None, |state| {
            state.draft.kind = Kind::Linear;
            state.linear.teams = fixtures::teams();
            state.linear.projects = fixtures::projects();
            state.draft.team = Some("team-trl".into());
        });
    }),
    ("board_settings/new-suggested", |app| {
        let project = fixtures::my_projects().remove(1);
        let t3 = fixtures::t3_projects().remove(0);
        let prefill = Prefill {
            name: project.name,
            team: project.teams[0].id.clone(),
            project: project.id,
            t3: Some(T3Workspace::for_project(&t3, None, None)),
            rex: None,
        };
        fill_for(app, About::NewBoardFor(Box::new(prefill)), |state| {
            state.linear.teams = fixtures::teams();
            state.starts_at = "start-captain";
        });
    }),
    ("board_settings/new-linear-not-connected", |app| {
        fill(app, None, |state| {
            state.draft.kind = Kind::Linear;
            state.linear.connected = Some(Ok(false));
        });
    }),
    ("board_settings/new-due-day", |app| {
        fill(app, None, |state| {
            state.draft.kind = Kind::DueDay;
            // The calendar would be drawn in the system's own emoji font.
            state.draft.icon = IconKind::Image;
            state.draft.name = TextEdit::new("Due 2026-12-10");
        });
    }),
    ("board_settings/plain", |app| {
        fill(app, Some("Chores"), |_| {})
    }),
    ("board_settings/agents", |app| {
        fill(app, Some("Trailhead"), |_| {})
    }),
    ("board_settings/labels", |app| {
        fill(app, Some("Trailhead"), |state| {
            state.starts_at = "add-label";
            state.draft.labels = TextEdit::new("bug, long gone");
        });
    }),
    ("board_settings/labels-signed-out", |app| {
        fill(app, Some("Trailhead"), |state| {
            state.starts_at = "pr-labels";
            let folder = "~/code/trailhead".into();
            state.labels.list = Some((folder, Some(Err(NoLabels::SignedOut))));
        });
    }),
    ("board_settings/worktrees", |app| {
        fill(app, Some("Trailhead"), |s| s.starts_at = "sweep-worktrees");
    }),
    ("board_settings/columns", |app| {
        fill(app, Some("Trailhead"), |s| s.starts_at = "add-column");
    }),
    ("board_settings/icon-refused", |app| {
        fill(app, Some("Trailhead"), |state| {
            state.draft.icon = IconKind::Image;
            state.draft.picture_url = TextEdit::new("https://192.168.0.1/icon.png");
            let why = "That address isn't on the public internet.";
            state.pictures.error = Some(Refused::because(why));
        });
    }),
    ("board_settings/icon-dry-run", |app| {
        fill(app, Some("Trailhead"), |state| {
            state.draft.icon = IconKind::Image;
            state.draft.picture_url = TextEdit::new("https://example.com/icon.png");
            let notice = Refused::dry_run("download https://example.com/icon.png");
            state.pictures.error = Some(notice);
        });
    }),
    ("board_settings/not-a-repo", |app| {
        fill(app, Some("Trailhead"), |state| {
            let facts = RepoFacts {
                is_repo: false,
                default_branch: None,
                branches: Vec::new(),
                layout: Layout::None,
                has_clove: false,
            };
            state.repo = Some(("~/code/trailhead".to_owned(), Some(facts)));
        });
    }),
    ("board_settings/no-t3", |app| {
        fill(app, Some("Chores"), |state| {
            state.draft.agents.on = true;
            state.workspaces = Some(Workspaces::default());
        });
    }),
    ("board_settings/rex", |app| {
        fill(app, Some("Trailhead"), |state| {
            let agents = &mut state.draft.agents;
            agents.runtime = RuntimeKind::Rex;
            agents.repo = Some("/demo/trailhead".to_owned());
            agents.card.cli = Some(RexCli::Claude);
            agents.card.model = TextEdit::new("--no");
            state.starts_at = "rex-model-Card";
        });
        rex(app);
    }),
    ("board_settings/rex-not-a-repo", |app| {
        fill(app, Some("Chores"), |state| {
            state.draft.agents.on = true;
            state.draft.agents.runtime = RuntimeKind::Rex;
            let why = "Selected folder is not a git repository.";
            state.repo_error = Some(why.to_owned());
        });
        rex(app);
    }),
    ("board_settings/switch-runtime", |app| {
        fill(app, Some("Trailhead"), |state| {
            state.starts_at = "switch-runtime";
            state.switch = Some(RuntimeKind::Rex);
        });
        rex(app);
    }),
];

/// Turns Rex on, as Settings does.
fn rex(app: &AppState) {
    let mut rex = app.settings().rex.clone();
    rex.enabled = true;
    let command = clawban_engine::command::SettingsCommand::Rex(Box::new(rex));
    app.engine()
        .expect("the demo has boards")
        .apply(command)
        .expect("a switch is never refused");
}

/// The sheet for the demo's board of this name, or a new one, with everything it looks up already there.
fn fill(app: &mut AppState, board: Option<&str>, more: impl FnOnce(&mut Settings)) {
    let id = board.and_then(|name| {
        let view = app.view()?;
        let board = view.boards().into_iter().find(|b| b.name == name)?;
        Some(board.id)
    });
    fill_for(app, id.map_or(About::NewBoard, About::Board), more);
}

fn fill_for(app: &mut AppState, about: About, more: impl FnOnce(&mut Settings)) {
    let route = Route::BoardSettings;
    app.sheet = Some(Sheet {
        route,
        about: about.clone(),
    });
    let mut state = fresh(app, Some(about), 1);
    state.workspaces = Some(Outside::Demo.workspaces());
    state.linear.connected = Some(Ok(true));
    if let Some(folder) = state.draft.agents.folder().map(str::to_owned) {
        state.labels.list = Some((folder.clone().into(), Some(Ok(fixtures::labels()))));
        state.repo = Some((folder, Some(fixtures::repo_facts())));
        state.trees.take(fixtures::trees());
    }
    more(&mut state);
    app.screens.insert(state);
}
