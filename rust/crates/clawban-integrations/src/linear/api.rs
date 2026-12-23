//! What Clawban asks of Linear, whichever way it is connected.

use std::collections::BTreeMap;

use clawban_domain::card::Priority;
use clawban_domain::ids::{
    LinearIssueId, LinearMilestoneId, LinearProjectId, LinearStateId, LinearTeamId,
};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::time::Timestamp;

use super::LinearError;
use super::dates::Day;
use super::model::{
    Issue, IssueDetail, IssueHit, Listing, MyProject, NewProject, Project, ProjectMilestones, Team,
    WorkflowState,
};

/// A new issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueDraft {
    pub team: LinearTeamId,
    pub project: Option<LinearProjectId>,
    pub state: Option<LinearStateId>,
    pub title: String,
    pub description: String,
    pub priority: Priority,
    pub due: Option<Day>,
    pub milestone: Option<LinearMilestoneId>,
}

/// What to change on an issue; `None` leaves a field as it is. In the nested ones, `Some(None)` clears it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssuePatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<Priority>,
    pub due: Option<Option<Day>>,
    pub state: Option<LinearStateId>,
    pub team: Option<LinearTeamId>,
    pub project: Option<Option<LinearProjectId>>,
    pub milestone: Option<Option<LinearMilestoneId>>,
}

/// An issue after a write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedIssue {
    pub id: LinearIssueId,
    pub identifier: String,
    pub url: String,
    pub updated_at: Option<Timestamp>,
    /// The title and description as Linear kept them, when it said: it tidies Markdown.
    pub kept: Option<(String, String)>,
}

/// The writes a board's sync makes.
pub trait IssueWriter {
    fn create_issue(&self, draft: &IssueDraft) -> Result<SavedIssue, LinearError>;
    fn update_issue(
        &self,
        issue: &LinearIssueId,
        patch: &IssuePatch,
    ) -> Result<SavedIssue, LinearError>;
    /// Takes the issue off the board, in a way the user can undo in Linear.
    fn archive_issue(&self, issue: &LinearIssueId) -> Result<(), LinearError>;
}

/// Linear.
pub trait LinearApi: IssueWriter + Send + Sync {
    /// The signed-in user's name.
    fn viewer_name(&self) -> Result<String, LinearError>;
    /// By name.
    fn teams(&self) -> Result<Vec<Team>, LinearError>;
    fn projects(&self, team: &LinearTeamId) -> Result<Vec<Project>, LinearError>;
    /// Active projects the user is a member of.
    fn my_projects(&self) -> Result<Vec<MyProject>, LinearError>;
    fn states(&self, team: &LinearTeamId) -> Result<Vec<WorkflowState>, LinearError>;
    /// The states of the team that owns `issue`.
    fn issue_team_states(&self, issue: &LinearIssueId) -> Result<Vec<WorkflowState>, LinearError>;
    /// A team's issues that aren't archived, or those of one of its projects.
    fn issues(
        &self,
        team: &LinearTeamId,
        project: Option<&LinearProjectId>,
    ) -> Result<Listing<Issue>, LinearError>;
    /// The user's open issues due on `day`, or by then with `include_overdue`.
    fn due_issues(&self, day: Day, include_overdue: bool) -> Result<Vec<IssueDetail>, LinearError>;
    /// One issue, by id or by identifier ("ENG-123").
    fn issue(&self, reference: &str, with_comments: bool) -> Result<IssueDetail, LinearError>;
    /// Best matches first.
    fn search_issues(&self, term: &str, most: u32) -> Result<Vec<IssueHit>, LinearError>;
    fn project_milestones(
        &self,
        project: &LinearProjectId,
    ) -> Result<ProjectMilestones, LinearError>;
    fn create_milestone(
        &self,
        project: &LinearProjectId,
        name: &str,
        description: Option<&str>,
    ) -> Result<RemoteMilestone, LinearError>;
    fn update_milestone(
        &self,
        milestone: &LinearMilestoneId,
        name: &str,
        description: Option<&str>,
    ) -> Result<RemoteMilestone, LinearError>;
    fn create_project(
        &self,
        name: &str,
        description: Option<&str>,
        teams: &[LinearTeamId],
    ) -> Result<NewProject, LinearError>;

    /// The states of several teams.
    fn team_states(
        &self,
        teams: &[LinearTeamId],
    ) -> Result<BTreeMap<LinearTeamId, Vec<WorkflowState>>, LinearError> {
        teams
            .iter()
            .map(|team| Ok((team.clone(), self.states(team)?)))
            .collect()
    }
}
