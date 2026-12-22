//! What Linear has: teams, projects, workflow states and issues, as both ways of reaching it report them.

use clawban_domain::board::column::LinearState;
use clawban_domain::card::{Assignee, Priority};
use clawban_domain::color::HexColor;
use clawban_domain::ids::{LinearIssueId, LinearMilestoneId, LinearProjectId, LinearTeamId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::time::Timestamp;
use serde::Deserialize;

use super::dates::Day;

/// A team.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Team {
    pub id: LinearTeamId,
    /// "ENG".
    pub key: String,
    pub name: String,
}

/// A project of a team.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Project {
    pub id: LinearProjectId,
    pub name: String,
    /// "started", "completed" and so on.
    pub state: Option<String>,
}

/// An active project the user is in, with its teams.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyProject {
    pub id: LinearProjectId,
    pub name: String,
    pub url: Option<String>,
    pub teams: Vec<Team>,
}

/// A project Clawban just made.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NewProject {
    pub id: LinearProjectId,
    pub name: String,
    pub url: Option<String>,
}

/// A workflow state with its place on Linear's board. Lists of them are in that order.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkflowState {
    pub state: LinearState,
    pub position: f64,
    /// The sign-in's server may leave it out.
    pub color: Option<HexColor>,
}

/// The issue another one is a sub-issue of.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Parent {
    pub identifier: String,
}

/// What is known about an issue's project milestone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueMilestone {
    Reported(Option<LinearMilestoneId>),
    /// The sign-in's server didn't say, which is not the same as none.
    Unreported,
}

/// An issue, as a board's sync reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub id: LinearIssueId,
    /// "ENG-123".
    pub identifier: String,
    pub title: String,
    pub description: String,
    pub priority: Priority,
    pub url: String,
    pub updated_at: Option<Timestamp>,
    pub due: Option<Day>,
    pub sort_order: Option<f64>,
    pub archived: bool,
    /// Empty when the sign-in's server named a state the team doesn't have.
    pub state: clawban_domain::ids::LinearStateId,
    pub project: Option<LinearProjectId>,
    pub labels: Vec<String>,
    pub parent: Option<Parent>,
    pub assignee: Option<Assignee>,
    pub milestone: IssueMilestone,
}

/// A comment on an issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub body: String,
    pub created_at: Option<Timestamp>,
    pub author: Option<String>,
}

/// One issue in full, to import it as a card or to brief an agent with.
#[derive(Clone, Debug, PartialEq)]
pub struct IssueDetail {
    pub id: LinearIssueId,
    pub identifier: String,
    pub title: String,
    pub description: String,
    pub priority: Priority,
    pub url: String,
    pub updated_at: Option<Timestamp>,
    pub due: Option<Day>,
    pub state: LinearState,
    pub team: Team,
    pub project: Option<LinearProjectId>,
    pub labels: Vec<String>,
    pub parent: Option<Parent>,
    pub assignee: Option<Assignee>,
    /// Only fetched when asked for.
    pub comments: Vec<Comment>,
}

/// A search result: enough to pick an issue from a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueHit {
    pub id: LinearIssueId,
    pub identifier: String,
    pub title: String,
    pub state: Option<String>,
    pub team: Option<LinearTeamId>,
    pub project: Option<LinearProjectId>,
}

/// A project's milestones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectMilestones {
    /// The project's page.
    pub url: Option<String>,
    pub milestones: Vec<RemoteMilestone>,
    /// Whether a milestone that isn't listed is gone. An empty list from the sign-in's server may be an answer that
    /// couldn't be read.
    pub is_complete: bool,
}

/// Everything a list had, and whether that is everything there is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing<T> {
    pub items: Vec<T>,
    /// `false` when it was cut at a page limit or a row couldn't be read: what is missing may still exist.
    pub is_complete: bool,
}
