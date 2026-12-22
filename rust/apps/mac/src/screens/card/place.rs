//! Where a card's agent is to work, when its board doesn't say: Rex or T3 Code, a repo or a project.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::workspace::{RexWorkspace, T3Project, T3Workspace};
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::CardId;
use clawban_engine::command::{CardCommand, CardField, SettingsCommand};
use clawban_integrations::process::SystemRunner;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{icons, segmented};
use clawban_store::settings::local_repos::LocalRepo;
use rune::{El, FileDialogOptions, Tx, row};

use super::Shown;
use super::parts::{key, picker};
use crate::screens::board::menus::{Menu, Pick};
use crate::screens::quick_task::abbreviated;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::state::AppState;

const RUNTIMES: [RuntimeKind; 2] = [RuntimeKind::Rex, RuntimeKind::T3];

/// The runtime the agent starts in, and whether the user is asked: when both are here and neither the card nor its
/// board has a place in one.
pub fn runtime(app: &AppState, id: CardId, workspace: &Workspace<'_>) -> (RuntimeKind, bool) {
    let start = app.card_panel(id).map(|panel| &panel.start);
    let has_t3 = start.is_some_and(|start| start.found.as_ref().is_some_and(|found| found.has_t3));
    let is_asked =
        workspace.t3.is_none() && workspace.rex.is_none() && has_t3 && app.settings().rex.enabled;
    let picked = start.and_then(|start| start.runtime).filter(|_| is_asked);
    (picked.unwrap_or(workspace.runtime), is_asked)
}

pub fn runtimes(shown: &Shown<'_>) -> El {
    let id = shown.detail.card.id;
    let at = RUNTIMES.iter().position(|each| *each == shown.runtime);
    segmented(
        shown.theme,
        "Agent runtime",
        &["Rex", "T3 Code"],
        at.unwrap_or_default(),
        move |app: &mut AppState, at, _: &mut Tx| {
            app.card_panel_mut(id).start.runtime = RUNTIMES.get(at).copied();
        },
    )
}

pub fn repo_button(shown: &Shown<'_>) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let lead = icons::glyph(theme, &icons::TERMINAL, TypeRole::Meta, theme.p.text_dim);
    let choose = picker(
        theme,
        key("repo", id),
        "Choose Rex repository for card",
        "Choose a Rex repo…".to_owned(),
        lead,
    );
    row().child(choose.on_press(move |app: &mut AppState, tx: &mut Tx| {
        repos(app).open(Some(id), key("repo", id), tx);
    }))
}

pub fn project_button(shown: &Shown<'_>) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let lead = icons::glyph(theme, &icons::CODE, TypeRole::Meta, theme.p.text_dim);
    let choose = picker(
        theme,
        key("project", id),
        "Choose T3 Code project for card",
        "Choose a project…".to_owned(),
        lead,
    );
    row().child(choose.on_press(move |app: &mut AppState, tx: &mut Tx| app.open_projects(id, tx)))
}

/// The repos the user added in Settings.
pub fn repos(app: &AppState) -> Menu {
    let mut menu = Menu::default();
    let settings = app.settings();
    if settings.rex.local_repos.is_empty() {
        menu.heading("No registered local repositories", false);
    }
    let runner = SystemRunner::new();
    for repo in &settings.rex.local_repos {
        let title = format!(
            "{} — {}",
            repo.title,
            abbreviated(&repo.path, runner.home())
        );
        menu.add(title, Pick::Repo(Box::new(workspace_in(repo))));
    }
    menu.separator();
    menu.add("Choose folder…", Pick::RepoFolder);
    menu
}

fn workspace_in(repo: &LocalRepo) -> RexWorkspace {
    RexWorkspace {
        repo_title: repo.title.clone(),
        base_branch: repo.default_branch.clone(),
        use_clove: repo.uses_clove,
        ..RexWorkspace::new(repo.path.clone())
    }
}

/// T3's projects, or why there are none to choose from.
pub fn projects(found: Result<Vec<T3Project>, String>) -> Menu {
    let mut menu = Menu::default();
    match found {
        Ok(projects) if projects.is_empty() => {
            menu.heading("No T3 Code projects. Add the repo in T3 Code first.", false);
        }
        Ok(projects) => {
            let runner = SystemRunner::new();
            for project in projects {
                let folder = abbreviated(&project.workspace_root, runner.home());
                let title = format!("{} — {folder}", project.title);
                menu.add(title, Pick::Project(Box::new(project)));
            }
        }
        Err(why) => menu.heading(format!("Couldn't list T3's projects: {why}"), false),
    }
    menu
}

impl AppState {
    /// Asks T3 each time, so a project just added there is in the menu.
    fn open_projects(&mut self, id: CardId, tx: &mut Tx) {
        let Some(lookups) = self.engine().map(|engine| engine.ports().lookups.clone()) else {
            return;
        };
        let read = move || lookups.t3_projects().map_err(|why| why.to_string());
        let done = move |app: &mut Self, found, tx: &mut Tx| {
            if app.card == Some(id) {
                projects(found).open(Some(id), key("project", id), tx);
            }
        };
        self.in_background(read, done, tx);
    }

    /// Has the card's agent work in a project of T3.
    pub fn pick_card_project(&mut self, id: CardId, project: T3Project, tx: &mut Tx) {
        let Some(lookups) = self.engine().map(|engine| engine.ports().lookups.clone()) else {
            return;
        };
        let folder = project.workspace_root.clone();
        let done = move |app: &mut Self, branch: Option<String>, tx: &mut Tx| {
            let view = app.view();
            let card = view.as_ref().and_then(|view| view.card(id));
            let board = card.and_then(|card| view.as_ref()?.board(card.board_id));
            let own = board.and_then(|board| board.t3.as_ref());
            let workspace = T3Workspace::for_project(&project, own, branch.as_deref());
            app.apply(
                CardCommand::Edit(id, vec![CardField::T3(Some(workspace))]),
                tx,
            );
        };
        self.in_background(move || lookups.default_branch(&folder), done, tx);
    }

    /// "Choose folder…": any git repo on this Mac. It is remembered for the other cards too.
    pub fn pick_card_folder(&mut self, id: CardId, tx: &mut Tx) {
        self.card_panel_mut(id).start.repo_error = None;
        let options = FileDialogOptions {
            title: "Choose Repository".to_owned(),
            ..FileDialogOptions::default()
        };
        tx.open_folder(options, move |app: &mut Self, answer, tx| match answer {
            Ok(Some(folder)) => {
                let outside = Outside::of(app);
                let read = move || outside.local_repo(&folder);
                app.in_background(
                    read,
                    move |app, repo, tx| app.got_card_repo(id, repo, tx),
                    tx,
                );
            }
            Ok(None) => {}
            Err(why) => app.card_panel_mut(id).start.repo_error = Some(why.to_string()),
        });
    }

    pub fn got_card_repo(&mut self, id: CardId, repo: Result<LocalRepo, Refused>, tx: &mut Tx) {
        let repo = match repo {
            Ok(repo) => repo,
            Err(Refused::Because(why)) => {
                if self.card == Some(id) {
                    self.card_panel_mut(id).start.repo_error = Some(why);
                }
                return;
            }
            // Nothing leaves this Mac to look at a folder.
            Err(Refused::DryRun(_)) => return,
        };
        let workspace = workspace_in(&repo);
        let mut rex = self.settings().rex.clone();
        rex.local_repos.retain(|known| known.path != repo.path);
        rex.local_repos.push(repo);
        rex.local_repos
            .sort_by_key(|repo| repo.title.to_lowercase());
        self.apply(SettingsCommand::Rex(Box::new(rex)), tx);
        self.apply(
            CardCommand::Edit(id, vec![CardField::Rex(Some(workspace))]),
            tx,
        );
    }
}
