//! What the MCP server's tools reply, read leniently: their shape isn't documented, and it varies.

use clawban_domain::board::column::{LinearState, LinearStateKind};
use clawban_domain::card::{Assignee, Priority};
use clawban_domain::color::HexColor;
use clawban_domain::ids::{
    LinearIssueId, LinearMilestoneId, LinearProjectId, LinearStateId, LinearTeamId, MissionId,
};
use clawban_domain::mission::linear::RemoteMilestone;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::model::{
    Comment, Issue, IssueDetail, IssueHit, IssueMilestone, MyProject, NewProject, Parent, Project,
    Team, WorkflowState,
};

/// A field of an unexpected type counts as absent.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(deserializer)?).ok())
}

fn is_uuid(text: &str) -> bool {
    // Every UUID id of the domain reads the same text.
    text.parse::<MissionId>().is_ok()
}

/// The UUID in `uuid`, or in `id` when that has one: the tools put an identifier there.
fn uuid(uuid: Option<&String>, id: Option<&String>) -> Option<String> {
    uuid.or(id.filter(|id| is_uuid(id))).cloned()
}

/// A name, or an object with one.
#[derive(Deserialize)]
#[serde(untagged)]
enum Name {
    Text(String),
    Object { name: String },
}

impl From<Name> for String {
    fn from(name: Name) -> Self {
        match name {
            Name::Text(name) | Name::Object { name } => name,
        }
    }
}

#[derive(Default, Deserialize)]
struct Kind {
    #[serde(default, rename = "type", deserialize_with = "lenient")]
    kind: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Who {
    pub user: User,
}

#[derive(Deserialize)]
pub(super) struct User {
    pub name: String,
}

#[derive(Deserialize)]
pub(super) struct ProjectRow {
    #[serde(default, deserialize_with = "lenient")]
    uuid: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    id: Option<String>,
    pub name: String,
    #[serde(default, deserialize_with = "lenient")]
    pub url: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    status: Option<Kind>,
    #[serde(default, deserialize_with = "lenient")]
    teams: Option<Vec<TeamRef>>,
}

/// A team by id, key or name, bare or in an object.
#[derive(Deserialize)]
#[serde(untagged)]
enum TeamRef {
    Text(String),
    Object {
        id: Option<String>,
        key: Option<String>,
        name: Option<String>,
    },
}

impl TeamRef {
    fn find<'t>(&self, teams: &'t [Team]) -> Option<&'t Team> {
        let refs: Vec<&String> = match self {
            Self::Text(text) => vec![text],
            Self::Object { id, key, name } => [id, key, name].into_iter().flatten().collect(),
        };
        let by = |field: fn(&Team) -> &str| {
            teams
                .iter()
                .find(|t| refs.iter().any(|r| r.as_str() == field(t)))
        };
        by(|t| t.id.as_str())
            .or_else(|| by(|t| &t.key))
            .or_else(|| by(|t| &t.name))
    }
}

impl ProjectRow {
    pub fn id(&self) -> Option<LinearProjectId> {
        uuid(self.uuid.as_ref(), self.id.as_ref()).map(LinearProjectId::new)
    }

    fn state(&self) -> Option<&str> {
        self.status.as_ref()?.kind.as_deref()
    }

    pub fn project(self) -> Option<Project> {
        Some(Project {
            id: self.id()?,
            state: self.state().map(str::to_owned),
            name: self.name,
        })
    }

    /// `None` for a closed project, and for one with no team the user can see: a board needs one.
    pub fn my_project(self, teams: &[Team]) -> Option<MyProject> {
        if matches!(self.state(), Some("completed" | "canceled")) {
            return None;
        }
        let refs = self.teams.as_deref().unwrap_or_default();
        let mine: Vec<_> = refs.iter().filter_map(|r| r.find(teams)).cloned().collect();
        let id = self.id().filter(|_| !mine.is_empty())?;
        Some(MyProject {
            id,
            name: self.name,
            url: self.url,
            teams: mine,
        })
    }

    pub fn made(self) -> Option<NewProject> {
        Some(NewProject {
            id: self.id()?,
            name: self.name,
            url: self.url,
        })
    }
}

/// A project, bare or in `project`.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum OneProject {
    Wrapped { project: ProjectRow },
    Bare(ProjectRow),
}

impl From<OneProject> for ProjectRow {
    fn from(one: OneProject) -> Self {
        match one {
            OneProject::Wrapped { project } | OneProject::Bare(project) => project,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct StateRow {
    #[serde(flatten)]
    state: LinearState,
    #[serde(default, deserialize_with = "lenient")]
    color: Option<String>,
}

/// The team's states, bare or in `statuses`.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum StateRows {
    Bare(Vec<StateRow>),
    Wrapped { statuses: Vec<StateRow> },
}

impl StateRows {
    /// They come without a position: ordered by type as Linear orders its boards, then as the server did.
    pub fn in_order(self) -> Vec<WorkflowState> {
        let (Self::Bare(mut rows) | Self::Wrapped { statuses: mut rows }) = self;
        rows.sort_by_key(|row| match row.state.kind {
            LinearStateKind::Triage => 0,
            LinearStateKind::Backlog => 1,
            LinearStateKind::Unstarted => 2,
            LinearStateKind::Started => 3,
            LinearStateKind::Completed => 4,
            LinearStateKind::Canceled => 5,
            LinearStateKind::Other => 6,
        });
        let positions = (0_u32..).map(f64::from);
        rows.into_iter()
            .zip(positions)
            .map(|(row, position)| WorkflowState {
                state: row.state,
                position,
                color: row.color.as_deref().and_then(HexColor::parse),
            })
            .collect()
    }
}

/// Linear's number, bare or in `value`.
#[derive(Deserialize)]
#[serde(untagged)]
enum Level {
    Number(f64),
    Object { value: f64 },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Person {
    name: String,
    #[serde(default, deserialize_with = "lenient")]
    is_me: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    avatar_url: Option<String>,
}

/// Just a name, or more.
#[derive(Deserialize)]
#[serde(untagged)]
enum AssigneeRow {
    Name(String),
    Person(Person),
}

impl AssigneeRow {
    /// `viewer` is the signed-in user's name, which tells whether it's them when the reply doesn't say.
    fn read(self, viewer: Option<&str>) -> Option<Assignee> {
        let person = match self {
            Self::Name(name) => Person {
                name,
                is_me: None,
                avatar_url: None,
            },
            Self::Person(person) => person,
        };
        (!person.name.is_empty()).then(|| Assignee {
            is_you: person.is_me.unwrap_or(viewer == Some(&person.name)),
            name: person.name,
            avatar_url: person.avatar_url,
        })
    }
}

/// A reference to a milestone: its id or name, or an object.
#[derive(Deserialize)]
#[serde(untagged)]
enum MilestoneRef {
    Text(String),
    Object {
        id: Option<String>,
        uuid: Option<String>,
    },
}

impl MilestoneRef {
    /// Only a UUID: a name alone can't be matched to a mission.
    fn id(&self) -> Option<LinearMilestoneId> {
        let id = match self {
            Self::Text(text) => Some(text),
            Self::Object { id, uuid } => id.as_ref().or(uuid.as_ref()),
        };
        id.filter(|id| is_uuid(id)).map(LinearMilestoneId::new)
    }
}

/// The fields to ask for, so [`IssueRow`] has them.
pub(super) const ISSUE_FIELDS: [&str; 16] = [
    "uuid",
    "title",
    "description",
    "priority",
    "url",
    "updatedAt",
    "dueDate",
    "archivedAt",
    "status",
    "statusType",
    "labels",
    "projectId",
    "parentId",
    "assignee",
    "team",
    "teamId",
];

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct IssueRow {
    #[serde(deserialize_with = "lenient")]
    uuid: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub identifier: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub title: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub description: Option<String>,
    #[serde(deserialize_with = "lenient")]
    priority: Option<Level>,
    #[serde(deserialize_with = "lenient")]
    pub url: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub updated_at: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub due_date: Option<String>,
    #[serde(deserialize_with = "lenient")]
    archived_at: Option<String>,
    #[serde(deserialize_with = "lenient")]
    status: Option<String>,
    #[serde(deserialize_with = "lenient")]
    status_type: Option<LinearStateKind>,
    #[serde(deserialize_with = "lenient")]
    labels: Option<Vec<Name>>,
    #[serde(deserialize_with = "lenient")]
    project_id: Option<LinearProjectId>,
    #[serde(deserialize_with = "lenient")]
    parent_id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    assignee: Option<AssigneeRow>,
    #[serde(deserialize_with = "lenient")]
    team: Option<Name>,
    #[serde(deserialize_with = "lenient")]
    pub team_id: Option<LinearTeamId>,
    #[serde(deserialize_with = "lenient")]
    project_milestone: Option<MilestoneRef>,
    #[serde(deserialize_with = "lenient")]
    milestone: Option<MilestoneRef>,
    #[serde(deserialize_with = "lenient")]
    project_milestone_id: Option<MilestoneRef>,
    #[serde(deserialize_with = "lenient")]
    milestone_id: Option<MilestoneRef>,
}

impl IssueRow {
    pub fn uuid(&self) -> Option<LinearIssueId> {
        uuid(self.uuid.as_ref(), self.id.as_ref()).map(LinearIssueId::new)
    }

    /// The team's state with the issue's status name.
    fn state<'s>(&self, states: &'s [WorkflowState]) -> Option<&'s LinearState> {
        let name = self.status.as_deref()?;
        let same_but_case = || {
            let name = name.to_lowercase();
            states.iter().find(|s| s.state.name.to_lowercase() == name)
        };
        let found = states.iter().find(|s| s.state.name == name);
        found.or_else(same_but_case).map(|s| &s.state)
    }

    fn milestone(&self) -> IssueMilestone {
        let refs = [
            &self.project_milestone,
            &self.milestone,
            &self.project_milestone_id,
            &self.milestone_id,
        ];
        let mut ids = refs.into_iter().flatten().filter_map(MilestoneRef::id);
        ids.next().map_or(IssueMilestone::Unreported, |id| {
            IssueMilestone::Reported(Some(id))
        })
    }

    /// `None` when it lacks what every issue has.
    pub fn issue(self, states: &[WorkflowState], viewer: Option<&str>) -> Option<Issue> {
        let priority = self.priority.as_ref().map(|level| match level {
            Level::Number(value) | Level::Object { value } => *value,
        });
        let known_state = self.state(states).map(|s| s.id.clone());
        Some(Issue {
            id: self.uuid()?,
            state: known_state.unwrap_or_else(|| LinearStateId::new("")),
            milestone: self.milestone(),
            identifier: self.id?,
            title: self.title?,
            description: self.description.unwrap_or_default(),
            priority: priority.map(Priority::from_number).unwrap_or_default(),
            url: self.url.unwrap_or_default(),
            updated_at: self.updated_at.and_then(|at| at.parse().ok()),
            due: self.due_date.and_then(|day| day.parse().ok()),
            sort_order: None,
            archived: self.archived_at.is_some(),
            project: self.project_id,
            labels: self
                .labels
                .unwrap_or_default()
                .into_iter()
                .map(String::from)
                .collect(),
            parent: self.parent_id.map(|identifier| Parent { identifier }),
            assignee: self.assignee.and_then(|a| a.read(viewer)),
        })
    }

    pub fn detail(
        mut self,
        states: &[WorkflowState],
        viewer: Option<&str>,
        comments: Vec<Comment>,
    ) -> Option<IssueDetail> {
        let team_id = self.team_id.clone()?;
        let team_name = self.team.take().map(String::from);
        let state = self.state(states).cloned().unwrap_or_else(|| LinearState {
            id: LinearStateId::new(""),
            name: self.status.clone().unwrap_or_default(),
            kind: self.status_type.unwrap_or(LinearStateKind::Other),
        });
        let issue = self.issue(states, viewer)?;
        let key = issue.identifier.rsplit_once('-');
        let key = key.map_or(String::new(), |(key, _)| key.to_owned());
        Some(IssueDetail {
            id: issue.id,
            identifier: issue.identifier,
            title: issue.title,
            description: issue.description,
            priority: issue.priority,
            url: issue.url,
            updated_at: issue.updated_at,
            due: issue.due,
            state,
            team: Team {
                id: team_id,
                name: team_name.unwrap_or_else(|| key.clone()),
                key,
            },
            project: issue.project,
            labels: issue.labels,
            parent: issue.parent,
            assignee: issue.assignee,
            comments,
        })
    }

    pub fn hit(self) -> Option<IssueHit> {
        Some(IssueHit {
            id: self.uuid()?,
            identifier: self.id?,
            title: self.title?,
            state: self.status,
            team: self.team_id,
            project: self.project_id,
        })
    }
}

/// Linear's number for a priority; an unknown one is none.
pub(super) trait FromNumber {
    fn from_number(number: f64) -> Self;
}

impl FromNumber for Priority {
    fn from_number(number: f64) -> Self {
        let mut all = Self::ALL.into_iter();
        all.find(|p| f64::from(u8::from(*p)) == number)
            .unwrap_or_default()
    }
}

/// An issue, bare or in `issue`.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum OneIssue {
    Wrapped { issue: Box<IssueRow> },
    Bare(Box<IssueRow>),
}

impl From<OneIssue> for IssueRow {
    fn from(one: OneIssue) -> Self {
        match one {
            OneIssue::Wrapped { issue } | OneIssue::Bare(issue) => *issue,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CommentRow {
    body: String,
    #[serde(default, deserialize_with = "lenient")]
    created_at: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    author: Option<Name>,
}

impl From<CommentRow> for Comment {
    fn from(row: CommentRow) -> Self {
        Self {
            body: row.body,
            created_at: row.created_at.and_then(|at| at.parse().ok()),
            author: row.author.map(String::from),
        }
    }
}

/// A project's milestones, bare or in a field, with the project's page if it came along.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum MilestoneRows {
    Bare(Vec<Value>),
    Wrapped {
        #[serde(alias = "projectMilestones")]
        milestones: Vec<Value>,
        #[serde(default, deserialize_with = "lenient")]
        url: Option<String>,
    },
}

impl MilestoneRows {
    /// Those that could be read, whether that was all of them, and the page.
    pub fn read(self) -> (Vec<RemoteMilestone>, bool, Option<String>) {
        let (rows, url) = match self {
            Self::Bare(rows) => (rows, None),
            Self::Wrapped { milestones, url } => (milestones, url),
        };
        let sent = rows.len();
        let read = rows
            .into_iter()
            .filter_map(|row| serde_json::from_value::<OneMilestone>(row).ok()?.read());
        let milestones: Vec<_> = read.collect();
        let all = milestones.len() == sent;
        (milestones, all, url)
    }
}

/// A milestone, bare or in a field.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum OneMilestone {
    Wrapped {
        #[serde(alias = "projectMilestone")]
        milestone: MilestoneRow,
    },
    Bare(MilestoneRow),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MilestoneRow {
    #[serde(default, deserialize_with = "lenient")]
    id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    uuid: Option<String>,
    name: String,
    #[serde(default, deserialize_with = "lenient")]
    description: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    updated_at: Option<String>,
}

impl OneMilestone {
    pub fn read(self) -> Option<RemoteMilestone> {
        let (Self::Wrapped { milestone: row } | Self::Bare(row)) = self;
        Some(RemoteMilestone {
            id: LinearMilestoneId::new(row.id.or(row.uuid)?),
            name: row.name,
            description: row.description,
            updated_at: row.updated_at.and_then(|at| at.parse().ok()),
        })
    }
}
