//! Linear's GraphQL API, with a personal API key.

use std::sync::{Arc, LazyLock};

use clawban_domain::card::{Assignee, Priority};
use clawban_domain::color::HexColor;
use clawban_domain::ids::{LinearIssueId, LinearMilestoneId, LinearProjectId, LinearTeamId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::Clock;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;

use super::api::{IssueDraft, IssuePatch, IssueWriter, LinearApi, SavedIssue};
use super::dates::Day;
use super::mcp_rows::FromNumber;
use super::model::{
    Comment, Issue, IssueDetail, IssueHit, IssueMilestone, Listing, MyProject, NewProject, Parent,
    Project, ProjectMilestones, Team, WorkflowState,
};
use super::{LinearError, rate_limited};
use crate::http::{HttpClient, Request, quoted};

#[expect(clippy::unwrap_used, reason = "a constant address")]
static ENDPOINT: LazyLock<Url> =
    LazyLock::new(|| Url::parse("https://api.linear.app/graphql").unwrap());

macro_rules! query {
    ($name:literal) => {
        include_str!(concat!("queries/", $name, ".graphql"))
    };
}

/// Linear with an API key.
pub struct GraphQlClient {
    key: Redacted<String>,
    http: Arc<dyn HttpClient>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for GraphQlClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphQlClient")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Envelope {
    data: Option<Value>,
    #[serde(default)]
    errors: Vec<Refusal>,
}

#[derive(Deserialize)]
struct Refusal {
    message: String,
    #[serde(default)]
    extensions: Extensions,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Extensions {
    code: Option<String>,
    user_presentable_message: Option<String>,
}

impl Refusal {
    fn is(&self, code: &str) -> bool {
        self.extensions.code.as_deref() == Some(code)
    }
}

impl GraphQlClient {
    /// A client with the key in `secrets`.
    pub fn new(
        secrets: &dyn SecretSource,
        http: Arc<dyn HttpClient>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, LinearError> {
        let key = secrets.get(SecretKey::LinearApiKey);
        let key = key.filter(|key| !key.expose().trim().is_empty());
        Ok(Self {
            key: key.ok_or(LinearError::NotConnected)?,
            http,
            clock,
        })
    }

    fn query<T: DeserializeOwned>(&self, query: &str, variables: &Value) -> Result<T, LinearError> {
        let body = json!({ "query": query, "variables": variables });
        let request = Request::post(
            ENDPOINT.clone(),
            "application/json",
            body.to_string().into_bytes(),
        )
        .header("Authorization", self.key.expose().trim());
        let answer = self.http.send(&request)?;
        let envelope: Option<Envelope> = answer.json();
        let errors = envelope.as_ref().map_or(&[][..], |e| &e.errors);
        // Linear reports most of these with status 400.
        if answer.status == 429 || errors.iter().any(|e| e.is("RATELIMITED")) {
            return Err(rate_limited(&answer, self.clock.now().into()));
        }
        if answer.status == 401 || errors.iter().any(|e| e.is("AUTHENTICATION_ERROR")) {
            return Err(LinearError::KeyRefused);
        }
        let broke = errors.iter().any(|e| e.is("INTERNAL_SERVER_ERROR"));
        if answer.status >= 500 || broke {
            return Err(LinearError::Unavailable(answer.status));
        }
        if !errors.is_empty() {
            let why: Vec<_> = errors
                .iter()
                .map(|e| {
                    let for_user = e.extensions.user_presentable_message.as_deref();
                    for_user.unwrap_or(&e.message)
                })
                .collect();
            return Err(LinearError::Refused(quoted(
                &why.join("; "),
                self.key.expose().trim(),
            )));
        }
        let data = match envelope {
            Some(envelope) => envelope.data.ok_or(LinearError::Unreadable)?,
            None if answer.is_success() => return Err(LinearError::Unreadable),
            None => return Err(LinearError::Unavailable(answer.status)),
        };
        serde_json::from_value(data).map_err(|_| LinearError::Unreadable)
    }

    /// Every page of a list, up to `most`.
    fn pages<D: DeserializeOwned, T>(
        &self,
        query: &str,
        filter: &Value,
        most: usize,
        page: impl Fn(D) -> Page<T>,
    ) -> Result<Listing<T>, LinearError> {
        let mut items = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..most {
            let variables = json!({ "filter": filter, "after": after });
            let got = page(self.query(query, &variables)?);
            items.extend(got.nodes);
            if !got.page_info.has_next_page {
                return Ok(Listing {
                    items,
                    is_complete: true,
                });
            }
            after = got.page_info.end_cursor;
            if after.is_none() {
                break;
            }
        }
        Ok(Listing {
            items,
            is_complete: false,
        })
    }
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page<T> {
    nodes: Vec<T>,
    page_info: PageInfo,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
struct Ref<T> {
    id: T,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct StateRow {
    #[serde(flatten)]
    state: clawban_domain::board::column::LinearState,
    position: f64,
    color: Option<String>,
}

#[derive(Deserialize)]
struct States {
    states: Nodes<StateRow>,
}

impl States {
    fn in_order(self) -> Vec<WorkflowState> {
        let rows = self.states.nodes.into_iter().map(|row| WorkflowState {
            state: row.state,
            position: row.position,
            color: row.color.as_deref().and_then(HexColor::parse),
        });
        let mut states: Vec<_> = rows.collect();
        states.sort_by(|a, b| a.position.total_cmp(&b.position));
        states
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssigneeRow {
    name: String,
    is_me: Option<bool>,
    avatar_url: Option<String>,
}

impl AssigneeRow {
    fn read(self) -> Option<Assignee> {
        (!self.name.is_empty()).then_some(Assignee {
            name: self.name,
            is_you: self.is_me == Some(true),
            avatar_url: self.avatar_url,
        })
    }
}

/// The fields every issue query asks for.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueCore {
    id: LinearIssueId,
    identifier: String,
    title: String,
    description: Option<String>,
    priority: f64,
    url: String,
    updated_at: String,
    due_date: Option<String>,
    project: Option<Ref<LinearProjectId>>,
    labels: Option<Nodes<Named>>,
    parent: Option<Parent>,
    assignee: Option<AssigneeRow>,
}

fn names(rows: Option<Nodes<Named>>) -> Vec<String> {
    let rows = rows.map(|r| r.nodes).unwrap_or_default();
    rows.into_iter().map(|r| r.name).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueRow {
    #[serde(flatten)]
    core: IssueCore,
    sort_order: Option<f64>,
    archived_at: Option<String>,
    state: Ref<clawban_domain::ids::LinearStateId>,
    project_milestone: Option<Ref<LinearMilestoneId>>,
}

impl From<IssueRow> for Issue {
    fn from(row: IssueRow) -> Self {
        let core = row.core;
        Self {
            id: core.id,
            identifier: core.identifier,
            title: core.title,
            description: core.description.unwrap_or_default(),
            priority: Priority::from_number(core.priority),
            url: core.url,
            updated_at: core.updated_at.parse().ok(),
            due: core.due_date.and_then(|d| d.parse().ok()),
            sort_order: row.sort_order,
            archived: row.archived_at.is_some(),
            state: row.state.id,
            project: core.project.map(|p| p.id),
            labels: names(core.labels),
            parent: core.parent,
            assignee: core.assignee.and_then(AssigneeRow::read),
            milestone: IssueMilestone::Reported(row.project_milestone.map(|m| m.id)),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommentRow {
    body: String,
    created_at: String,
    user: Option<Named>,
}

#[derive(Deserialize)]
struct DetailRow {
    #[serde(flatten)]
    core: IssueCore,
    state: clawban_domain::board::column::LinearState,
    team: Team,
    comments: Option<Nodes<CommentRow>>,
}

impl From<DetailRow> for IssueDetail {
    fn from(row: DetailRow) -> Self {
        let core = row.core;
        let comments = row.comments.map(|c| c.nodes).unwrap_or_default();
        Self {
            id: core.id,
            identifier: core.identifier,
            title: core.title,
            description: core.description.unwrap_or_default(),
            priority: Priority::from_number(core.priority),
            url: core.url,
            updated_at: core.updated_at.parse().ok(),
            due: core.due_date.and_then(|d| d.parse().ok()),
            state: row.state,
            team: row.team,
            project: core.project.map(|p| p.id),
            labels: names(core.labels),
            parent: core.parent,
            assignee: core.assignee.and_then(AssigneeRow::read),
            comments: comments
                .into_iter()
                .map(|c| Comment {
                    body: c.body,
                    created_at: c.created_at.parse().ok(),
                    author: c.user.map(|u| u.name),
                })
                .collect(),
        }
    }
}

#[derive(Deserialize)]
struct HitRow {
    id: LinearIssueId,
    identifier: String,
    title: String,
    state: Option<Named>,
    team: Option<Ref<LinearTeamId>>,
    project: Option<Ref<LinearProjectId>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MilestoneRow {
    id: LinearMilestoneId,
    name: String,
    description: Option<String>,
    updated_at: Option<String>,
}

impl From<MilestoneRow> for RemoteMilestone {
    fn from(row: MilestoneRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            description: row.description,
            updated_at: row.updated_at.and_then(|at| at.parse().ok()),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedRow {
    id: LinearIssueId,
    identifier: String,
    url: String,
    updated_at: String,
    title: Option<String>,
    description: Option<String>,
}

impl From<SavedRow> for SavedIssue {
    fn from(row: SavedRow) -> Self {
        let description = row.description.unwrap_or_default();
        Self {
            id: row.id,
            identifier: row.identifier,
            url: row.url,
            updated_at: row.updated_at.parse().ok(),
            kept: row.title.map(|title| (title, description)),
        }
    }
}

/// What a mutation answers: whether it worked, and what it made.
#[derive(Deserialize)]
struct Written<T> {
    success: bool,
    #[serde(
        alias = "issue",
        alias = "projectMilestone",
        alias = "project",
        default = "Option::default"
    )]
    made: Option<T>,
}

impl<T> Written<T> {
    fn made(self, what: &str) -> Result<T, LinearError> {
        self.made
            .filter(|_| self.success)
            .ok_or_else(|| LinearError::Refused(format!("Linear did not {what}.")))
    }
}

fn insert(input: &mut Value, name: &str, value: Option<Value>) {
    if let Some(value) = value {
        input[name] = value;
    }
}

impl IssueWriter for GraphQlClient {
    fn create_issue(&self, draft: &IssueDraft) -> Result<SavedIssue, LinearError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            issue_create: Written<SavedRow>,
        }
        let mut input = json!({
            "teamId": draft.team, "title": draft.title, "priority": u8::from(draft.priority),
        });
        let description = Some(&draft.description).filter(|d| !d.is_empty());
        insert(&mut input, "description", description.map(|d| json!(d)));
        insert(
            &mut input,
            "projectId",
            draft.project.as_ref().map(|p| json!(p)),
        );
        insert(
            &mut input,
            "stateId",
            draft.state.as_ref().map(|s| json!(s)),
        );
        insert(&mut input, "dueDate", draft.due.map(|d| json!(d)));
        let milestone = draft.milestone.as_ref();
        insert(
            &mut input,
            "projectMilestoneId",
            milestone.map(|m| json!(m)),
        );
        let data: Data = self.query(query!("issue_create"), &json!({ "input": input }))?;
        Ok(data.issue_create.made("create the issue")?.into())
    }

    fn update_issue(
        &self,
        issue: &LinearIssueId,
        patch: &IssuePatch,
    ) -> Result<SavedIssue, LinearError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            issue_update: Written<SavedRow>,
        }
        let mut input = json!({});
        insert(&mut input, "title", patch.title.as_ref().map(|t| json!(t)));
        let description = patch.description.as_ref();
        insert(&mut input, "description", description.map(|d| json!(d)));
        let priority = patch.priority.map(|p| json!(u8::from(p)));
        insert(&mut input, "priority", priority);
        insert(&mut input, "dueDate", patch.due.map(|d| json!(d)));
        insert(
            &mut input,
            "stateId",
            patch.state.as_ref().map(|s| json!(s)),
        );
        insert(&mut input, "teamId", patch.team.as_ref().map(|t| json!(t)));
        let project = patch.project.as_ref();
        insert(&mut input, "projectId", project.map(|p| json!(p)));
        let milestone = patch.milestone.as_ref();
        insert(
            &mut input,
            "projectMilestoneId",
            milestone.map(|m| json!(m)),
        );
        let variables = json!({ "id": issue, "input": input });
        let data: Data = self.query(query!("issue_update"), &variables)?;
        Ok(data.issue_update.made("update the issue")?.into())
    }

    fn archive_issue(&self, issue: &LinearIssueId) -> Result<(), LinearError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            issue_archive: Written<Value>,
        }
        let data: Data = self.query(query!("issue_archive"), &json!({ "id": issue }))?;
        if data.issue_archive.success {
            Ok(())
        } else {
            let why = "Linear did not archive the issue.".to_owned();
            Err(LinearError::Refused(why))
        }
    }
}

impl LinearApi for GraphQlClient {
    fn viewer_name(&self) -> Result<String, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            viewer: Named,
        }
        let data: Data = self.query(query!("viewer"), &json!({}))?;
        Ok(data.viewer.name)
    }

    fn teams(&self) -> Result<Vec<Team>, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            teams: Nodes<Team>,
        }
        let data: Data = self.query(query!("teams"), &json!({}))?;
        let mut teams = data.teams.nodes;
        teams.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(teams)
    }

    fn projects(&self, team: &LinearTeamId) -> Result<Vec<Project>, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            team: Projects,
        }
        #[derive(Deserialize)]
        struct Projects {
            projects: Nodes<Project>,
        }
        let data: Data = self.query(query!("projects"), &json!({ "id": team }))?;
        Ok(data.team.projects.nodes)
    }

    fn my_projects(&self) -> Result<Vec<MyProject>, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            projects: Page<Row>,
        }
        #[derive(Deserialize)]
        struct Row {
            id: LinearProjectId,
            name: String,
            url: Option<String>,
            teams: Nodes<Team>,
        }
        let me = json!({ "isMe": { "eq": true } });
        let filter = json!({
            "or": [{ "members": { "some": me } }, { "lead": me }],
            "completedAt": { "null": true },
            "canceledAt": { "null": true },
        });
        let rows = self.pages(query!("my_projects"), &filter, 5, |d: Data| d.projects)?;
        let projects = rows.items.into_iter().map(|row| MyProject {
            id: row.id,
            name: row.name,
            url: row.url,
            teams: row.teams.nodes,
        });
        Ok(projects.collect())
    }

    fn states(&self, team: &LinearTeamId) -> Result<Vec<WorkflowState>, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            team: States,
        }
        let data: Data = self.query(query!("states"), &json!({ "id": team }))?;
        Ok(data.team.in_order())
    }

    fn issue_team_states(&self, issue: &LinearIssueId) -> Result<Vec<WorkflowState>, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            issue: OfTeam,
        }
        #[derive(Deserialize)]
        struct OfTeam {
            team: States,
        }
        let data: Data = self.query(query!("issue_states"), &json!({ "id": issue }))?;
        Ok(data.issue.team.in_order())
    }

    fn issues(
        &self,
        team: &LinearTeamId,
        project: Option<&LinearProjectId>,
    ) -> Result<Listing<Issue>, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            issues: Page<IssueRow>,
        }
        let mut filter = json!({ "team": { "id": { "eq": team } } });
        let project = project.map(|p| json!({ "id": { "eq": p } }));
        insert(&mut filter, "project", project);
        let rows = self.pages(query!("issues"), &filter, 20, |d: Data| d.issues)?;
        Ok(Listing {
            items: rows.items.into_iter().map(Issue::from).collect(),
            is_complete: rows.is_complete,
        })
    }

    fn due_issues(&self, day: Day, include_overdue: bool) -> Result<Vec<IssueDetail>, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            issues: Page<DetailRow>,
        }
        let compare = if include_overdue { "lte" } else { "eq" };
        let filter = json!({
            "assignee": { "isMe": { "eq": true } },
            "dueDate": { compare: day },
            "state": { "type": { "nin": ["completed", "canceled"] } },
        });
        let rows = self.pages(query!("due_issues"), &filter, 5, |d: Data| d.issues)?;
        Ok(rows.items.into_iter().map(IssueDetail::from).collect())
    }

    fn issue(&self, reference: &str, with_comments: bool) -> Result<IssueDetail, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            issue: Option<DetailRow>,
        }
        let variables = json!({ "id": reference, "withComments": with_comments });
        let data: Data = self.query(query!("issue"), &variables)?;
        let none = || LinearError::NoIssue(reference.to_owned());
        data.issue.map(IssueDetail::from).ok_or_else(none)
    }

    fn search_issues(&self, term: &str, most: u32) -> Result<Vec<IssueHit>, LinearError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            search_issues: Nodes<HitRow>,
        }
        let variables = json!({ "term": term, "first": most });
        let data: Data = self.query(query!("search_issues"), &variables)?;
        let hits = data.search_issues.nodes.into_iter().map(|row| IssueHit {
            id: row.id,
            identifier: row.identifier,
            title: row.title,
            state: row.state.map(|s| s.name),
            team: row.team.map(|t| t.id),
            project: row.project.map(|p| p.id),
        });
        Ok(hits.collect())
    }

    fn project_milestones(
        &self,
        project: &LinearProjectId,
    ) -> Result<ProjectMilestones, LinearError> {
        #[derive(Deserialize)]
        struct Data {
            project: Row,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            url: Option<String>,
            project_milestones: Nodes<MilestoneRow>,
        }
        let data: Data = self.query(query!("milestones"), &json!({ "id": project }))?;
        let rows = data.project.project_milestones.nodes;
        Ok(ProjectMilestones {
            url: data.project.url,
            milestones: rows.into_iter().map(RemoteMilestone::from).collect(),
            is_complete: true,
        })
    }

    fn create_milestone(
        &self,
        project: &LinearProjectId,
        name: &str,
        description: Option<&str>,
    ) -> Result<RemoteMilestone, LinearError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            project_milestone_create: Written<MilestoneRow>,
        }
        let mut input = json!({ "projectId": project, "name": name });
        insert(&mut input, "description", description.map(|d| json!(d)));
        let data: Data = self.query(query!("milestone_create"), &json!({ "input": input }))?;
        let made = data.project_milestone_create.made("create the milestone")?;
        Ok(made.into())
    }

    fn update_milestone(
        &self,
        milestone: &LinearMilestoneId,
        name: &str,
        description: Option<&str>,
    ) -> Result<RemoteMilestone, LinearError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            project_milestone_update: Written<MilestoneRow>,
        }
        let mut input = json!({ "name": name });
        insert(&mut input, "description", description.map(|d| json!(d)));
        let variables = json!({ "id": milestone, "input": input });
        let data: Data = self.query(query!("milestone_update"), &variables)?;
        let made = data.project_milestone_update.made("update the milestone")?;
        Ok(made.into())
    }

    fn create_project(
        &self,
        name: &str,
        description: Option<&str>,
        teams: &[LinearTeamId],
    ) -> Result<NewProject, LinearError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            project_create: Written<NewProject>,
        }
        let mut input = json!({ "name": name, "teamIds": teams });
        let description = description.filter(|d| !d.is_empty());
        insert(&mut input, "description", description.map(|d| json!(d)));
        let data: Data = self.query(query!("project_create"), &json!({ "input": input }))?;
        data.project_create.made("create the project")
    }
}
