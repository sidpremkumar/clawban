//! What the sheet offers: T3's projects, models and skills, read off the UI thread, and the repos known to Clawban.

use std::path::{Path, PathBuf};

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::workspace::{RexWorkspace, T3Project, T3Workspace, ThreadModel};
use clawban_domain::card::session::default_project;
use clawban_integrations::git::Git;
use clawban_integrations::process::SystemRunner;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::models::{
    self, Choice, Model, ModelOption, ModelSelection, OptionKind, OptionSelection, OptionValue,
    Provider, ThreadRole,
};
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::skills::{Skill, SkillFolders, SkillKind, SkillSource, config_dir};
use clawban_store::settings::local_repos::NotARepo;
use rune::{FileDialogOptions, TextEdit, Tx};

use super::state::{NewSession, Picker, Projects};
use crate::shell::state::AppState;
use crate::startup::PortsFor;

/// What T3's files say.
pub struct FromT3 {
    pub projects: Projects,
    pub providers: Vec<Provider>,
}

fn read_t3(home: &Path, clock: std::sync::Arc<dyn clawban_domain::time::Clock>) -> FromT3 {
    let paths = T3Paths::of_user(home);
    if !paths.launcher().exists() {
        return FromT3 {
            projects: Projects::NoT3,
            providers: Vec::new(),
        };
    }
    let projects = match Database::new(paths.database(), clock).projects() {
        Ok(projects) => Projects::Found(projects),
        Err(why) => Projects::Failed(why.to_string()),
    };
    FromT3 {
        projects,
        providers: models::load(&paths),
    }
}

fn level(id: &str, label: &str, is_default: bool) -> Choice {
    Choice {
        id: id.to_owned(),
        label: label.to_owned(),
        description: None,
        is_default,
    }
}

fn demo_model(slug: &str, name: &str, levels: Vec<Choice>) -> Model {
    Model {
        slug: slug.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        hidden: false,
        options: vec![ModelOption {
            id: "effort".to_owned(),
            label: "Reasoning".to_owned(),
            role: None,
            kind: OptionKind::Select(levels),
            current: None,
            prompt_only: Vec::new(),
        }],
    }
}

/// What the demo offers, as T3 isn't read there.
pub fn demo() -> FromT3 {
    let project = |id: &str, title: &str| T3Project {
        id: id.into(),
        title: title.to_owned(),
        workspace_root: format!("/demo/{id}"),
    };
    let opus = vec![
        level("low", "Low", false),
        level("medium", "Medium", true),
        level("high", "High", false),
        level("max", "Max", false),
    ];
    let sonnet = vec![
        level("low", "Low", false),
        level("medium", "Medium", false),
        level("high", "High", true),
    ];
    FromT3 {
        projects: Projects::Found(vec![
            project("trailhead", "trailhead"),
            project("trailhead-api", "trailhead-api"),
        ]),
        providers: vec![Provider {
            id: "claudeAgent".to_owned(),
            name: "Claude".to_owned(),
            models: vec![
                demo_model("claude-opus-5-5", "Claude Opus 5.5", opus),
                demo_model("claude-sonnet-5-5", "Claude Sonnet 5.5", sonnet),
            ],
        }],
    }
}

fn demo_default() -> ModelSelection {
    ModelSelection {
        model: ThreadModel {
            provider: "claudeAgent".to_owned(),
            model: "claude-opus-5-5".to_owned(),
        },
        options: vec![OptionSelection {
            id: "effort".to_owned(),
            value: OptionValue::Choice("high".to_owned()),
        }],
    }
}

fn demo_skills() -> Vec<Skill> {
    let skill = |name: &str, description: &str, kind, source| Skill {
        name: name.to_owned(),
        description: description.to_owned(),
        kind,
        source,
    };
    let (skill_kind, command) = (SkillKind::Skill, SkillKind::Command);
    vec![
        skill(
            "review-pr",
            "Review a pull request and say what to change",
            skill_kind,
            SkillSource::User,
        ),
        skill(
            "release-notes",
            "Write release notes from merged pull requests",
            skill_kind,
            SkillSource::Project,
        ),
        skill(
            "fix-ci",
            "Find out why CI fails and fix it",
            command,
            SkillSource::Project,
        ),
    ]
}

/// The repo a folder is in. Reads git, so call it off the UI thread.
fn repo_in(folder: &Path, runner: &SystemRunner) -> Option<RexWorkspace> {
    let git = Git::new(runner, folder);
    let root = git.root().ok()?;
    let mut repo = RexWorkspace::new(root.to_string_lossy());
    if let Ok(Some(branch)) = git.default_branch() {
        repo.base_branch = branch;
    }
    Some(repo)
}

/// `path` with the user's own folder as `~`.
pub fn abbreviated(path: &str, home: &Path) -> String {
    match Path::new(path).strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.to_owned(),
    }
}

impl AppState {
    pub(super) fn is_demo(&self) -> bool {
        matches!(self.place.ports, PortsFor::Demo(_))
    }

    /// Starts the sheet over for its board.
    pub(super) fn open_new_session(&mut self, tx: &mut Tx) {
        let settings = self.settings();
        let mut new = NewSession {
            board: self.session_board(),
            cli: settings.rex.default_cli.card,
            ..NewSession::default()
        };
        let view = self.view();
        let board = new.board.and_then(|id| view.as_ref()?.board(id));
        if let Some(board) = board {
            new.runtime = board.effective_runtime();
            let last = board.last_task_project_id.as_ref().map(|id| id.as_str());
            let repos = &settings.rex.local_repos;
            let known = repos.iter().find(|repo| Some(repo.path.as_str()) == last);
            let first = known.or_else(|| repos.first());
            new.rex = board.rex.clone().or_else(|| {
                first.map(|repo| RexWorkspace {
                    repo_title: repo.title.clone(),
                    base_branch: repo.default_branch.clone(),
                    use_clove: repo.uses_clove,
                    ..RexWorkspace::new(repo.path.clone())
                })
            });
            let choice = board
                .rex
                .as_ref()
                .and_then(|rex| rex.models.as_ref()?.agent.clone());
            if let Some(choice) = choice {
                new.cli = choice.cli;
                new.rex_model = TextEdit::new(choice.model.as_deref().unwrap_or_default());
            }
            if let Some(rex) = new.rex.as_ref().filter(|_| new.runtime == RuntimeKind::Rex) {
                new.worktree = !rex.project_folder;
            }
        }
        new.scene = self.new_session_mut().scene.take();
        *self.new_session_mut() = new;
        self.read_skills(tx);
        let is_demo = self.is_demo();
        let clock = self.place.clock.clone();
        let read = move || {
            if is_demo {
                demo()
            } else {
                read_t3(SystemRunner::new().home(), clock)
            }
        };
        let board = self.session_board();
        let done = move |app: &mut Self, from: FromT3, tx: &mut Tx| {
            if app.new_session().is_some_and(|new| new.board == board) {
                app.got_t3(from, tx);
            }
        };
        self.in_background(read, done, tx);
    }

    pub(super) fn got_t3(&mut self, from: FromT3, tx: &mut Tx) {
        let view = self.view();
        let id = self.session_board();
        let board = id.and_then(|id| view.as_ref()?.board(id));
        let first = board.and_then(|board| default_project(board, from.projects.all()).cloned());
        let new = self.new_session_mut();
        new.projects = from.projects;
        new.providers = from.providers;
        if new.t3.is_none()
            && let Some(project) = first
        {
            self.pick_project(&project, tx);
        }
        let new = self.new_session_mut();
        if let Some(change) = new.scene.take() {
            change(new);
        }
    }

    pub(super) fn pick_project(&mut self, project: &T3Project, tx: &mut Tx) {
        let view = self.view();
        let id = self.session_board();
        let own = id.and_then(|id| view.as_ref()?.board(id)?.t3.as_ref());
        let t3 = T3Workspace::for_project(project, own, None);
        let new = self.new_session_mut();
        if new.runtime == RuntimeKind::T3 {
            new.worktree = !t3.project_folder;
        }
        new.t3 = Some(t3);
        new.open = None;
        self.find_default_model(tx);
        self.read_skills(tx);
    }

    /// The model a session gets when none is picked: the board's, Settings', the project's, or the one last used there.
    fn find_default_model(&mut self, tx: &mut Tx) {
        let settings = self.settings();
        let view = self.view();
        let id = self.session_board();
        let board = id.and_then(|id| view.as_ref()?.board(id));
        let own = board.and_then(|board| board.models.as_ref());
        let general = settings.t3.provider.clone().zip(settings.t3.model.clone());
        let general = general.map(|(provider, model)| ThreadModel { provider, model });
        let set = models::configured(
            ThreadRole::Agent,
            own,
            &settings.t3.models,
            general.as_ref(),
        );
        if let Some(set) = set {
            self.new_session_mut().default_model = Some(set.clone().into());
            return;
        }
        if self.is_demo() {
            self.new_session_mut().default_model = Some(demo_default());
            return;
        }
        let Some(project) = self
            .new_session()
            .and_then(|new| Some(new.t3.as_ref()?.project_id.clone()))
        else {
            return;
        };
        let clock = self.place.clock.clone();
        let asked = project.clone();
        let read = move || {
            let paths = T3Paths::of_user(SystemRunner::new().home());
            Database::new(paths.database(), clock)
                .project_default_model(&asked)
                .ok()
                .flatten()
        };
        let done = move |app: &mut Self, found: Option<ModelSelection>, _: &mut Tx| {
            let new = app.new_session_mut();
            if new.t3.as_ref().is_some_and(|t3| t3.project_id == project) {
                new.default_model = found;
            }
        };
        self.in_background(read, done, tx);
    }

    fn read_skills(&mut self, tx: &mut Tx) {
        if self.is_demo() {
            self.new_session_mut().skills = demo_skills();
            return;
        }
        let Some(new) = self.new_session() else {
            return;
        };
        let (runtime, folder) = (new.runtime, new.folder().map(PathBuf::from));
        let asked = folder.clone();
        let read = move || {
            let runner = SystemRunner::new();
            let home = runner.home();
            let claude = config_dir(&T3Paths::of_user(home), None, home);
            let folders = SkillFolders {
                claude: &claude,
                home,
                workspace: folder.as_deref(),
            };
            folders.discover(runtime)
        };
        let done = move |app: &mut Self, skills: Vec<Skill>, _: &mut Tx| {
            let new = app.new_session_mut();
            // Another project or runtime was picked in the meantime.
            if new.runtime == runtime && new.folder().map(PathBuf::from) == asked {
                new.skills = skills;
                new.skill_at = 0;
            }
        };
        self.in_background(read, done, tx);
    }

    pub(super) fn pick_runtime(&mut self, runtime: RuntimeKind, tx: &mut Tx) {
        let new = self.new_session_mut();
        new.runtime = runtime;
        new.worktree = match runtime {
            RuntimeKind::T3 => new.t3.as_ref().is_none_or(|t3| !t3.project_folder),
            RuntimeKind::Rex => new.rex.as_ref().is_none_or(|rex| !rex.project_folder),
        };
        self.read_skills(tx);
    }

    pub(super) fn pick_repo(&mut self, repo: RexWorkspace, tx: &mut Tx) {
        let new = self.new_session_mut();
        new.worktree = !repo.project_folder;
        new.rex = Some(repo);
        new.rex_error = None;
        new.open = None;
        self.read_skills(tx);
    }

    /// "Choose folder…": any git repo on this Mac.
    pub(super) fn choose_repo_folder(&mut self, tx: &mut Tx) {
        self.new_session_mut().open = None;
        let options = FileDialogOptions {
            title: "Choose a git repo".to_owned(),
            ..FileDialogOptions::default()
        };
        tx.open_folder(options, |app: &mut Self, picked, tx| match picked {
            Ok(Some(folder)) => {
                let read = move || repo_in(&folder, &SystemRunner::new());
                let done = |app: &mut Self, repo: Option<RexWorkspace>, tx: &mut Tx| match repo {
                    Some(repo) => app.pick_repo(repo, tx),
                    None => app.new_session_mut().rex_error = Some(NotARepo.to_string()),
                };
                app.in_background(read, done, tx);
            }
            Ok(None) => {}
            Err(why) => app.warn(format!("Couldn't open the file dialog: {why}"), tx),
        });
    }

    pub(super) fn toggle_picker(&mut self, picker: Picker) {
        let new = self.new_session_mut();
        new.open = (new.open != Some(picker)).then_some(picker);
    }

    pub(super) fn close_picker(&mut self) {
        self.new_session_mut().open = None;
    }
}
