//! Where a board's or card's agents work: a T3 project or a Rex workspace, and the models they use.

use serde::{Deserialize, Serialize};

use crate::agent_runtime::RexCli;
use crate::ids::ProjectId;

fn main_branch() -> String {
    "main".to_owned()
}

const fn yes() -> bool {
    true
}

/// A T3 project.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct T3Workspace {
    #[serde(rename = "projectID")]
    pub project_id: ProjectId,
    pub project_title: String,
    pub workspace_root: String,
    /// The branch new worktrees are cut from.
    #[serde(default = "main_branch")]
    pub base_branch: String,
    /// Move cards between columns as their agents progress.
    #[serde(default = "yes")]
    pub auto_move_cards: bool,
    /// Move a card to In Review when its agent finishes without a pull request.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub move_to_review_on_finish: bool,
    /// Agents work in the project folder itself instead of a worktree each.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub project_folder: bool,
}

/// A T3 project as T3 lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct T3Project {
    pub id: ProjectId,
    pub title: String,
    pub workspace_root: String,
}

impl T3Workspace {
    /// A workspace for `project`. The board's own project keeps the board's settings; any other starts from
    /// `default_branch` (the repo's, else "main").
    pub fn for_project(
        project: &T3Project,
        board: Option<&Self>,
        default_branch: Option<&str>,
    ) -> Self {
        let settings = board.filter(|b| b.project_id == project.id).cloned();
        Self {
            project_title: project.title.clone(),
            workspace_root: project.workspace_root.clone(),
            ..settings.unwrap_or_else(|| Self {
                project_id: project.id.clone(),
                project_title: String::new(),
                workspace_root: String::new(),
                base_branch: default_branch.unwrap_or("main").to_owned(),
                auto_move_cards: true,
                move_to_review_on_finish: false,
                project_folder: false,
            })
        }
    }
}

/// A CLI and optional model for a Rex agent.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RexCliChoice {
    pub cli: RexCli,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// What each kind of thread on a board uses; `None` follows Settings.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ByRole<T> {
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub captain: Option<T>,
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub minion: Option<T>,
    #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
    pub agent: Option<T>,
}

impl<T> Default for ByRole<T> {
    fn default() -> Self {
        Self {
            captain: None,
            minion: None,
            agent: None,
        }
    }
}

/// A T3 provider and one of its models.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ThreadModel {
    pub provider: String,
    pub model: String,
}

/// The value of a model option.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(untagged)]
pub enum OptionValue {
    Choice(String),
    Switch(bool),
}

impl OptionValue {
    /// As `t3 thread start --option id=value` takes it.
    pub fn cli_value(&self) -> &str {
        match self {
            Self::Choice(id) => id,
            Self::Switch(true) => "true",
            Self::Switch(false) => "false",
        }
    }

    pub fn choice(&self) -> Option<&str> {
        match self {
            Self::Choice(id) => Some(id),
            Self::Switch(_) => None,
        }
    }
}

/// An option set on a thread's model.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct OptionSelection {
    pub id: String,
    pub value: OptionValue,
}

/// A repo and how Rex agents work in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RexWorkspace {
    pub repo_path: String,
    pub repo_title: String,
    #[serde(default = "main_branch")]
    pub base_branch: String,
    #[serde(default = "yes")]
    pub auto_move_cards: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub move_to_review_on_finish: bool,
    /// Agents work in the project folder itself instead of a worktree each.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub project_folder: bool,
    #[serde(default = "yes")]
    pub use_clove: bool,
    /// Run Clove's setup steps without asking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approve_clove_steps: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_remove_clean_worktree: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<ByRole<RexCliChoice>>,
}

impl RexWorkspace {
    /// The repo at `path`, set up as a new one is.
    pub fn new(path: impl Into<String>) -> Self {
        let repo_path = path.into();
        let mut folders = repo_path.split('/').filter(|part| !part.is_empty());
        Self {
            repo_title: folders.next_back().unwrap_or("/").to_owned(),
            repo_path,
            base_branch: main_branch(),
            auto_move_cards: true,
            move_to_review_on_finish: false,
            project_folder: false,
            use_clove: true,
            approve_clove_steps: false,
            auto_remove_clean_worktree: false,
            session_name: None,
            models: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_for_project_keeps_board_settings_for_same_project() {
        let project = |id: &str| T3Project {
            id: id.into(),
            title: id.to_owned(),
            workspace_root: format!("/nonexistent/{id}"),
        };
        let board = T3Workspace {
            auto_move_cards: false,
            ..T3Workspace::for_project(&project("repo"), None, Some("develop"))
        };
        let same = T3Workspace::for_project(&project("repo"), Some(&board), None);
        assert_eq!(same, board);
        let other = T3Workspace::for_project(&project("other"), Some(&board), None);
        assert_eq!(other.project_id, "other".into());
        assert_eq!(
            (other.base_branch.as_str(), other.auto_move_cards),
            ("main", true)
        );
        let found = T3Workspace::for_project(&project("other"), None, Some("trunk"));
        assert_eq!(found.base_branch, "trunk");
    }
}
