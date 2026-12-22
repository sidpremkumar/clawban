//! Linear, to read. Everything that changes something there goes through the gate.

use std::sync::Arc;

use clawban_domain::ids::{LinearIssueId, LinearProjectId, LinearTeamId};
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::due_today::{self, Due};
use clawban_integrations::linear::model::{
    Issue, IssueDetail, IssueHit, Listing, MyProject, Project, ProjectMilestones, Team,
    WorkflowState,
};
use clawban_integrations::linear::{LinearApi, LinearError};

/// The user's Linear without its writes. Each call is a [`LinearApi`] call of the same name, and blocks.
#[derive(Clone)]
pub struct LinearReader(Arc<dyn LinearApi>);

type Read<T> = Result<T, LinearError>;

impl LinearReader {
    pub const fn new(linear: Arc<dyn LinearApi>) -> Self {
        Self(linear)
    }

    /// Whether both are the same connection, made with the same sign-in.
    pub(super) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn viewer_name(&self) -> Read<String> {
        self.0.viewer_name()
    }

    pub fn teams(&self) -> Read<Vec<Team>> {
        self.0.teams()
    }

    pub fn projects(&self, team: &LinearTeamId) -> Read<Vec<Project>> {
        self.0.projects(team)
    }

    pub fn my_projects(&self) -> Read<Vec<MyProject>> {
        self.0.my_projects()
    }

    pub fn states(&self, team: &LinearTeamId) -> Read<Vec<WorkflowState>> {
        self.0.states(team)
    }

    pub fn issue_team_states(&self, issue: &LinearIssueId) -> Read<Vec<WorkflowState>> {
        self.0.issue_team_states(issue)
    }

    pub fn issues(
        &self,
        team: &LinearTeamId,
        project: Option<&LinearProjectId>,
    ) -> Read<Listing<Issue>> {
        self.0.issues(team, project)
    }

    pub fn issue(&self, reference: &str, with_comments: bool) -> Read<IssueDetail> {
        self.0.issue(reference, with_comments)
    }

    pub fn search_issues(&self, term: &str, most: u32) -> Read<Vec<IssueHit>> {
        self.0.search_issues(term, most)
    }

    pub fn due_issues(&self, day: Day, include_overdue: bool) -> Read<Vec<IssueDetail>> {
        self.0.due_issues(day, include_overdue)
    }

    pub fn project_milestones(&self, project: &LinearProjectId) -> Read<ProjectMilestones> {
        self.0.project_milestones(project)
    }

    /// What is due, with the teams' states when it is for a new board.
    pub(super) fn due(&self, day: Day, include_overdue: bool, for_new_board: bool) -> Read<Due> {
        due_today::fetch(&*self.0, day, include_overdue, for_new_board)
    }
}
