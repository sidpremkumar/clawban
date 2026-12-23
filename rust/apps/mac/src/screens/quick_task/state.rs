//! What the sheet keeps while it is open.

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::workspace::{RexWorkspace, T3Project, T3Workspace};
use clawban_domain::card::session::title_from;
use clawban_domain::ids::{BoardId, CardId, ColumnId};
use clawban_domain::search::agents::PastedReference;
use clawban_engine::monitor::start::StartOptions;
use clawban_integrations::rex::models::is_valid_model;
use clawban_integrations::t3::models::{ModelSelection, Provider};
use clawban_integrations::t3::skills::Skill;
use clawban_kit::composer::{Attachment, Draft};
use rune::TextEdit;

use super::{slash, suggest};
use crate::shell::route::{About, Route};
use crate::shell::state::AppState;

/// A file that goes with the prompt: a copy in Clawban's own folder, so that the agent finds it later too.
#[derive(Clone)]
pub struct Added {
    pub path: PathBuf,
    pub shown: Attachment,
}

/// The list that is open under its button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picker {
    Project,
    Model,
    Reasoning,
    Repo,
}

/// The T3 projects to choose from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Projects {
    #[default]
    Loading,
    /// T3 Code's CLI isn't there.
    NoT3,
    Failed(String),
    Found(Vec<T3Project>),
}

impl Projects {
    pub fn all(&self) -> &[T3Project] {
        match self {
            Self::Found(projects) => projects,
            _ => &[],
        }
    }
}

pub struct NewSession {
    pub board: Option<BoardId>,
    pub draft: Draft,
    pub files: Vec<Added>,
    /// Its card has the files now, so closing the sheet leaves them.
    pub started: bool,
    pub runtime: RuntimeKind,

    pub projects: Projects,
    pub t3: Option<T3Workspace>,
    pub providers: Vec<Provider>,
    /// Chosen here; `None` follows `default_model`.
    pub model: Option<ModelSelection>,
    pub default_model: Option<ModelSelection>,

    pub rex: Option<RexWorkspace>,
    pub cli: RexCli,
    pub rex_model: TextEdit,
    pub rex_error: Option<String>,

    pub worktree: bool,
    pub hands_off: bool,
    /// "Create Linear ticket" as changed here; `None` is what the board remembers.
    pub ticket: Option<bool>,
    /// Whether the user connected Linear, once that is known.
    pub has_linear: bool,
    /// The card is linked to the ticket the prompt names, if it names one.
    pub links_ticket: bool,
    /// The card's PR labels; `None` follows the board.
    pub labels: Option<Vec<String>>,
    pub label_name: TextEdit,
    pub shows_labels: bool,

    pub skills: Rc<[Skill]>,
    pub found: slash::Found,
    pub suggested: suggest::Found,
    /// The row of the skill list the arrows are on.
    pub skill_at: usize,
    /// Where the `/word` starts whose list the user closed.
    pub closed_slash: Option<usize>,
    /// Suggested sessions the user hid.
    pub hidden: HashSet<CardId>,
    pub open: Option<Picker>,
    /// What a scene changes once the sheet has read what it reads.
    pub scene: Option<fn(&mut Self)>,
}

impl Default for NewSession {
    fn default() -> Self {
        Self {
            board: None,
            draft: Draft::default(),
            files: Vec::new(),
            started: false,
            runtime: RuntimeKind::T3,
            projects: Projects::default(),
            t3: None,
            providers: Vec::new(),
            model: None,
            default_model: None,
            rex: None,
            cli: RexCli::Claude,
            rex_model: TextEdit::default(),
            rex_error: None,
            worktree: true,
            hands_off: true,
            ticket: None,
            has_linear: false,
            links_ticket: true,
            labels: None,
            label_name: TextEdit::default(),
            shows_labels: false,
            skills: Rc::default(),
            found: slash::Found::default(),
            suggested: suggest::Found::default(),
            skill_at: 0,
            closed_slash: None,
            hidden: HashSet::new(),
            open: None,
            scene: None,
        }
    }
}

/// Whether there is anything to give an agent.
pub fn has_prompt_or_files(prompt: &str, files: usize) -> bool {
    !title_from(prompt).is_empty() || files > 0
}

impl NewSession {
    pub fn can_start(&self) -> bool {
        let has_place = match self.runtime {
            RuntimeKind::T3 => self.t3.is_some(),
            RuntimeKind::Rex => self.rex.is_some() && self.has_good_rex_model(),
        };
        has_place && self.has_draft()
    }

    /// Whether there is a prompt or a file.
    pub fn has_draft(&self) -> bool {
        has_prompt_or_files(&self.draft.markdown(), self.files.len())
    }

    /// The prompt is only a link to a pull request.
    pub fn reads_as_pr(&self) -> bool {
        let pasted = PastedReference::parse(&self.draft.markdown());
        matches!(pasted, Some(PastedReference::PullRequest(_)))
    }

    /// Empty is fine: the CLI has a default.
    pub fn has_good_rex_model(&self) -> bool {
        let model = self.rex_model.text.trim();
        model.is_empty() || is_valid_model(model)
    }

    pub fn shown_model(&self) -> Option<&ModelSelection> {
        self.model.as_ref().or(self.default_model.as_ref())
    }

    /// The model picked for this session with its options, for the start; T3's own default otherwise.
    pub fn picked_model(&self) -> Option<&ModelSelection> {
        let is_t3 = self.runtime == RuntimeKind::T3;
        self.model.as_ref().filter(|_| is_t3)
    }

    /// How its agent starts.
    pub fn start_options(&self) -> StartOptions {
        let picked = self.picked_model().cloned();
        let (model, options) = picked.map(|m| (m.model, m.options)).unzip();
        StartOptions {
            worktree: Some(self.worktree),
            model,
            options: options.unwrap_or_default(),
            ..StartOptions::default()
        }
    }

    pub fn folder(&self) -> Option<&str> {
        match self.runtime {
            RuntimeKind::T3 => self.t3.as_ref().map(|t| t.workspace_root.as_str()),
            RuntimeKind::Rex => self.rex.as_ref().map(|r| r.repo_path.as_str()),
        }
    }

    pub fn base_branch(&self) -> &str {
        let base = match self.runtime {
            RuntimeKind::T3 => self.t3.as_ref().map(|t| t.base_branch.as_str()),
            RuntimeKind::Rex => self.rex.as_ref().map(|r| r.base_branch.as_str()),
        };
        base.unwrap_or("main")
    }
}

impl AppState {
    pub fn new_session(&self) -> Option<&NewSession> {
        self.screens.get()
    }

    pub(super) fn new_session_mut(&mut self) -> &mut NewSession {
        let Some(new) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        new
    }

    /// The column whose plus opened the sheet, while the session is for that board.
    pub(super) fn session_column(&self, on: BoardId) -> Option<ColumnId> {
        match self.sheet.as_ref()?.about {
            About::NewSession { board, column } if board == on => Some(column),
            _ => None,
        }
    }

    /// The board the sheet was opened for.
    pub(super) fn session_board(&self) -> Option<BoardId> {
        let sheet = self.sheet.as_ref();
        match sheet
            .filter(|s| s.route == Route::QuickTask)
            .map(|s| &s.about)
        {
            Some(About::Board(board) | About::NewSession { board, .. }) => Some(*board),
            _ => self.selected,
        }
    }
}
