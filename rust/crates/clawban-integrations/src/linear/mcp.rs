//! Linear through its MCP server's tools, for a sign-in made through that server: its tokens don't work on the GraphQL
//! API.
//!
//! What the tools can't do, and what happens instead:
//! - Workflow states have no position: see [`StateRows::in_order`].
//! - Issues have no sort order: new cards land at the top of their column.
//! - Issues can't be archived: deleting a card moves its issue to the team's Canceled state.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use clawban_domain::board::column::LinearStateKind;
use clawban_domain::ids::{LinearIssueId, LinearMilestoneId, LinearProjectId, LinearTeamId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::secrets::SecretSource;
use clawban_domain::time::Clock;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;

use super::api::{IssueDraft, IssuePatch, IssueWriter, LinearApi, SavedIssue};
use super::dates::Day;
use super::mcp_rows::{
    CommentRow, ISSUE_FIELDS, IssueRow, MilestoneRows, OneIssue, OneMilestone, OneProject,
    ProjectRow, StateRows, Who,
};
use super::model::{
    Comment, Issue, IssueDetail, IssueHit, Listing, MyProject, NewProject, Project,
    ProjectMilestones, Team, WorkflowState,
};
use super::oauth::{RESOURCE, SaveTokens, Session};
use super::{LinearError, rate_limited};
use crate::http::{HttpClient, Request, Response, quoted};

#[expect(clippy::unwrap_used, reason = "a constant address")]
static ENDPOINT: LazyLock<Url> = LazyLock::new(|| Url::parse(RESOURCE).unwrap());

/// Linear with a sign-in.
pub struct McpClient {
    session: Session,
    http: Arc<dyn HttpClient>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for McpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpClient")
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

/// A JSON-RPC reply.
#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Error { error: RpcError },
    Result { result: ToolResult },
}

#[derive(Deserialize)]
struct RpcError {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToolResult {
    #[serde(default)]
    content: Vec<Content>,
    #[serde(default)]
    is_error: bool,
}

#[derive(Deserialize)]
struct Content {
    text: Option<String>,
}

/// What a tool says when it refuses.
#[derive(Default, Deserialize)]
struct ToolRefusal {
    message: Option<String>,
    status: Option<u16>,
}

/// The JSON-RPC reply, sent as plain JSON or as an event stream.
fn reply(body: &[u8]) -> Option<Reply> {
    if let Ok(reply) = serde_json::from_slice(body) {
        return Some(reply);
    }
    let text = String::from_utf8_lossy(body).replace("\r\n", "\n");
    let events = text.split("\n\n").filter_map(|event| {
        let data = event.lines().filter_map(|l| l.strip_prefix("data:"));
        let data: Vec<_> = data.map(|l| l.strip_prefix(' ').unwrap_or(l)).collect();
        serde_json::from_str(&data.join("\n")).ok()
    });
    events.last()
}

impl McpClient {
    /// A client with the sign-in in `secrets`. `save` keeps the tokens a refresh brings.
    pub fn new(
        secrets: &dyn SecretSource,
        http: Arc<dyn HttpClient>,
        clock: Arc<dyn Clock>,
        save: SaveTokens,
    ) -> Result<Self, LinearError> {
        let session = Session::new(secrets, http.clone(), clock.clone(), save);
        Ok(Self {
            session: session.ok_or(LinearError::NotConnected)?,
            http,
            clock,
        })
    }

    /// The answer, and the token it was asked with.
    fn send(&self, body: &str) -> Result<(Response, String), LinearError> {
        let mut token = self.session.access(None)?;
        let ask = |token: &str| {
            let request = Request::post(
                ENDPOINT.clone(),
                "application/json",
                body.as_bytes().to_vec(),
            )
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-06-18")
            .header("Authorization", format!("Bearer {token}"))
            .timeout(Duration::from_secs(60));
            self.http.send(&request)
        };
        let mut answer = ask(token.expose())?;
        if answer.status == 401 {
            token = self.session.access(Some(&token))?;
            answer = ask(token.expose())?;
        }
        Ok((answer, token.into_exposed()))
    }

    /// Calls a tool and reads the JSON in its text.
    fn call<T: DeserializeOwned>(&self, tool: &str, arguments: &Value) -> Result<T, LinearError> {
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        let (answer, token) = self.send(&body.to_string())?;
        match answer.status {
            401 | 403 => return Err(LinearError::SignInRefused),
            429 => return Err(rate_limited(&answer, self.clock.now().into())),
            500.. => return Err(LinearError::Unavailable(answer.status)),
            _ => {}
        }
        let result = match reply(&answer.body) {
            Some(Reply::Result { result }) => result,
            // The arguments were wrong. Any other code is the server's trouble, not the change's.
            Some(Reply::Error { error }) if error.code == -32602 => {
                return Err(LinearError::Refused(quoted(&error.message, &token)));
            }
            Some(Reply::Error { .. }) => return Err(LinearError::Unreadable),
            None if answer.is_success() => return Err(LinearError::Unreadable),
            None => return Err(LinearError::Unavailable(answer.status)),
        };
        let text: String = result.content.into_iter().filter_map(|c| c.text).collect();
        if !result.is_error {
            return serde_json::from_str(&text).map_err(|_| LinearError::Unreadable);
        }
        let said: ToolRefusal = serde_json::from_str(&text).unwrap_or_default();
        Err(match said.status {
            Some(401) => LinearError::SignInRefused,
            Some(429) => LinearError::RateLimited { until: None },
            Some(status @ 500..) => LinearError::Unavailable(status),
            _ => {
                let why = said.message.unwrap_or(text);
                if why.trim().is_empty() {
                    LinearError::Refused(format!("Linear refused {tool}."))
                } else {
                    LinearError::Refused(quoted(&why, &token))
                }
            }
        })
    }

    /// Every page of a list tool, up to `most`. `key` is the field with the rows.
    fn pages<T: DeserializeOwned>(
        &self,
        tool: &str,
        mut arguments: Value,
        key: &str,
        most: usize,
    ) -> Result<Listing<T>, LinearError> {
        let mut items = Vec::new();
        let mut all_read = true;
        for _ in 0..most {
            let mut page: Value = self.call(tool, &arguments)?;
            // A reply without the field isn't an empty list: taking it for one would empty a board.
            let Some(Value::Array(rows)) = page.get_mut(key).map(Value::take) else {
                return Err(LinearError::Unreadable);
            };
            let sent = rows.len();
            let before = items.len();
            items.extend(
                rows.into_iter()
                    .filter_map(|r| serde_json::from_value(r).ok()),
            );
            all_read &= items.len() - before == sent;
            if page["hasNextPage"] != true {
                let is_complete = all_read;
                return Ok(Listing { items, is_complete });
            }
            match page["cursor"].take() {
                Value::Null => break,
                cursor => arguments["cursor"] = cursor,
            }
        }
        Ok(Listing {
            items,
            is_complete: false,
        })
    }

    fn milestone(&self, arguments: &Value) -> Result<Option<RemoteMilestone>, LinearError> {
        let made: Value = self.call("save_milestone", arguments)?;
        let made: Option<OneMilestone> = serde_json::from_value(made).ok();
        Ok(made.and_then(OneMilestone::read))
    }

    /// The viewer's name, to mark their own issues; without it those just aren't marked.
    fn viewer(&self) -> Option<String> {
        self.viewer_name().ok()
    }

    fn save_issue(
        &self,
        arguments: &Value,
        known: Option<&LinearIssueId>,
    ) -> Result<SavedIssue, LinearError> {
        let said: Value = self.call("save_issue", arguments)?;
        let row: Option<OneIssue> = serde_json::from_value(said).ok();
        let row = row.map(IssueRow::from).unwrap_or_default();
        let reference = row.id.clone().or(row.identifier.clone());
        let reference = reference.or(row.uuid().or(known.cloned()).map(|id| id.to_string()));
        if let Some(saved) = saved(row) {
            return Ok(saved);
        }
        // The reply left something out, so it is read back.
        let not_saved = || LinearError::Unreadable;
        let arguments = json!({
            "id": reference.ok_or_else(not_saved)?, "fields": ["uuid", "url", "updatedAt"],
        });
        saved(self.call("get_issue", &arguments)?).ok_or_else(not_saved)
    }
}

fn saved(row: IssueRow) -> Option<SavedIssue> {
    Some(SavedIssue {
        id: row.uuid()?,
        identifier: row.id.or(row.identifier)?,
        url: row.url?,
        updated_at: Some(row.updated_at?.parse().ok()?),
        kept: row.title.zip(row.description),
    })
}

fn insert(arguments: &mut Value, name: &str, value: Option<Value>) {
    if let Some(value) = value {
        arguments[name] = value;
    }
}

/// `save_issue`'s arguments for a change.
fn patch_arguments(issue: &LinearIssueId, patch: &IssuePatch) -> Value {
    let mut out = json!({ "id": issue });
    insert(&mut out, "title", patch.title.as_ref().map(|t| json!(t)));
    let description = patch.description.as_ref();
    insert(&mut out, "description", description.map(|d| json!(d)));
    insert(&mut out, "priority", patch.priority.map(|p| json!(p)));
    insert(&mut out, "dueDate", patch.due.map(|d| json!(d)));
    insert(&mut out, "state", patch.state.as_ref().map(|s| json!(s)));
    insert(&mut out, "team", patch.team.as_ref().map(|t| json!(t)));
    insert(
        &mut out,
        "project",
        patch.project.as_ref().map(|p| json!(p)),
    );
    // Unverified, like the milestone tools below: a milestone's id, or null to clear it.
    let milestone = patch.milestone.as_ref();
    insert(&mut out, "milestone", milestone.map(|m| json!(m)));
    out
}

impl IssueWriter for McpClient {
    fn create_issue(&self, draft: &IssueDraft) -> Result<SavedIssue, LinearError> {
        let mut out = json!({
            "team": draft.team, "title": draft.title, "priority": draft.priority,
        });
        let description = Some(&draft.description).filter(|d| !d.is_empty());
        insert(&mut out, "description", description.map(|d| json!(d)));
        insert(
            &mut out,
            "project",
            draft.project.as_ref().map(|p| json!(p)),
        );
        insert(&mut out, "state", draft.state.as_ref().map(|s| json!(s)));
        insert(&mut out, "dueDate", draft.due.map(|d| json!(d)));
        let milestone = draft.milestone.as_ref();
        insert(&mut out, "milestone", milestone.map(|m| json!(m)));
        self.save_issue(&out, None)
    }

    fn update_issue(
        &self,
        issue: &LinearIssueId,
        patch: &IssuePatch,
    ) -> Result<SavedIssue, LinearError> {
        self.save_issue(&patch_arguments(issue, patch), Some(issue))
    }

    fn archive_issue(&self, issue: &LinearIssueId) -> Result<(), LinearError> {
        let states = self.issue_team_states(issue)?;
        let canceled = states
            .into_iter()
            .find(|s| s.state.kind == LinearStateKind::Canceled);
        let Some(canceled) = canceled else {
            let why =
                "Linear's MCP server can't archive issues, and the team has no Canceled state.";
            return Err(LinearError::Refused(why.to_owned()));
        };
        let patch = IssuePatch {
            state: Some(canceled.state.id),
            ..IssuePatch::default()
        };
        self.call::<Value>("save_issue", &patch_arguments(issue, &patch))?;
        Ok(())
    }
}

impl LinearApi for McpClient {
    fn viewer_name(&self) -> Result<String, LinearError> {
        let who: Who = self.call("whoami", &json!({}))?;
        Ok(who.user.name)
    }

    fn teams(&self) -> Result<Vec<Team>, LinearError> {
        let teams = self.pages("list_teams", json!({ "limit": 250 }), "teams", 10)?;
        let mut teams: Vec<Team> = teams.items;
        teams.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(teams)
    }

    fn projects(&self, team: &LinearTeamId) -> Result<Vec<Project>, LinearError> {
        let arguments = json!({ "team": team, "limit": 50, "fields": ["uuid", "name", "status"] });
        let rows = self.pages::<ProjectRow>("list_projects", arguments, "projects", 4)?;
        let projects = rows.items.into_iter().filter_map(ProjectRow::project);
        Ok(projects.collect())
    }

    /// The tool filters by member only, so a project the user leads without being a member is left out.
    fn my_projects(&self) -> Result<Vec<MyProject>, LinearError> {
        let teams = self.teams()?;
        let arguments = json!({
            "member": "me", "limit": 50, "fields": ["uuid", "name", "url", "status", "teams"],
        });
        let rows = self.pages::<ProjectRow>("list_projects", arguments, "projects", 4)?;
        let projects = rows.items.into_iter().filter_map(|p| p.my_project(&teams));
        Ok(projects.collect())
    }

    fn states(&self, team: &LinearTeamId) -> Result<Vec<WorkflowState>, LinearError> {
        let rows: StateRows = self.call("list_issue_statuses", &json!({ "team": team }))?;
        Ok(rows.in_order())
    }

    fn issue_team_states(&self, issue: &LinearIssueId) -> Result<Vec<WorkflowState>, LinearError> {
        let row: IssueRow =
            self.call("get_issue", &json!({ "id": issue, "fields": ["teamId"] }))?;
        let none = || LinearError::NoIssue(issue.to_string());
        self.states(&row.team_id.ok_or_else(none)?)
    }

    fn issues(
        &self,
        team: &LinearTeamId,
        project: Option<&LinearProjectId>,
    ) -> Result<Listing<Issue>, LinearError> {
        let states = self.states(team)?;
        // A team's id takes in every sub-team's issues too, which would crowd its own out of the capped list. Its key,
        // with sub-teams off, doesn't.
        let teams = self.teams()?;
        let key = teams.iter().find(|t| t.id == *team).map(|t| &t.key);
        let mut arguments = json!({
            "team": key.map_or(team.as_str(), String::as_str), "includeSubTeams": false,
            "limit": 250, "includeArchived": false, "fields": ISSUE_FIELDS,
        });
        insert(&mut arguments, "project", project.map(|p| json!(p)));
        let viewer = self.viewer();
        let rows = self.pages::<IssueRow>("list_issues", arguments, "issues", 8)?;
        let mut is_complete = rows.is_complete;
        let mut items = Vec::new();
        for row in rows.items {
            if row.team_id.as_ref().is_some_and(|id| id != team) {
                continue;
            }
            let is_ours = row.team_id.is_some();
            match row.issue(&states, viewer.as_deref()).filter(|_| is_ours) {
                Some(issue) => items.push(issue),
                None => is_complete = false,
            }
        }
        Ok(Listing { items, is_complete })
    }

    /// The tool can't filter by due date, so this lists the open ones by state type and filters here.
    fn due_issues(&self, day: Day, include_overdue: bool) -> Result<Vec<IssueDetail>, LinearError> {
        let viewer = self.viewer();
        let mut states = std::collections::BTreeMap::new();
        let mut out: Vec<IssueDetail> = Vec::new();
        for kind in ["triage", "backlog", "unstarted", "started"] {
            let arguments =
                json!({ "assignee": "me", "state": kind, "limit": 250, "fields": ISSUE_FIELDS });
            let rows = self.pages::<IssueRow>("list_issues", arguments, "issues", 4)?;
            for row in rows.items {
                let due: Option<Day> = row.due_date.as_ref().and_then(|d| d.parse().ok());
                let is_due = due.is_some_and(|d| d == day || include_overdue && d < day);
                let Some(team) = row.team_id.clone().filter(|_| is_due) else {
                    continue;
                };
                if !states.contains_key(&team) {
                    states.insert(team.clone(), self.states(&team)?);
                }
                let issue = row.detail(&states[&team], viewer.as_deref(), Vec::new());
                out.extend(issue.filter(|i| out.iter().all(|o| o.id != i.id)));
            }
        }
        Ok(out)
    }

    fn issue(&self, reference: &str, with_comments: bool) -> Result<IssueDetail, LinearError> {
        let none = || LinearError::NoIssue(reference.to_owned());
        let arguments = json!({ "id": reference, "fields": ISSUE_FIELDS });
        let row: IssueRow = self.call("get_issue", &arguments)?;
        let states = self.states(row.team_id.as_ref().ok_or_else(none)?)?;
        let mut comments = Vec::new();
        if with_comments {
            let arguments = json!({ "issueId": reference, "limit": 50 });
            let rows = self.pages::<CommentRow>("list_comments", arguments, "comments", 1)?;
            comments = rows.items.into_iter().map(Comment::from).collect();
        }
        row.detail(&states, self.viewer().as_deref(), comments)
            .ok_or_else(none)
    }

    fn search_issues(&self, term: &str, most: u32) -> Result<Vec<IssueHit>, LinearError> {
        let arguments = json!({
            "query": term, "limit": most,
            "fields": ["uuid", "title", "status", "teamId", "projectId"],
        });
        let rows = self.pages::<IssueRow>("list_issues", arguments, "issues", 1)?;
        Ok(rows.items.into_iter().filter_map(IssueRow::hit).collect())
    }

    // The milestone tools' names and arguments are the Swift app's, which never got to check them against the server.

    fn project_milestones(
        &self,
        project: &LinearProjectId,
    ) -> Result<ProjectMilestones, LinearError> {
        let rows: MilestoneRows = self.call("list_milestones", &json!({ "project": project }))?;
        let (milestones, all_read, mut url) = rows.read();
        if url.is_none() {
            // Nice to have, so a failure only leaves it out.
            let found: Result<ProjectRow, _> =
                self.call("get_project", &json!({ "query": project }));
            url = found.ok().and_then(|p| p.url);
        }
        Ok(ProjectMilestones {
            url,
            is_complete: all_read && !milestones.is_empty(),
            milestones,
        })
    }

    fn create_milestone(
        &self,
        project: &LinearProjectId,
        name: &str,
        description: Option<&str>,
    ) -> Result<RemoteMilestone, LinearError> {
        let mut arguments = json!({ "project": project, "name": name });
        insert(&mut arguments, "description", description.map(|d| json!(d)));
        if let Some(made) = self.milestone(&arguments)? {
            return Ok(made);
        }
        // The reply didn't say which one it made.
        let all = self.project_milestones(project)?.milestones;
        let made = all.into_iter().find(|m| m.name == name);
        made.ok_or(LinearError::Unreadable)
    }

    fn update_milestone(
        &self,
        milestone: &LinearMilestoneId,
        name: &str,
        description: Option<&str>,
    ) -> Result<RemoteMilestone, LinearError> {
        let mut arguments = json!({ "id": milestone, "name": name });
        insert(&mut arguments, "description", description.map(|d| json!(d)));
        let saved = self.milestone(&arguments)?;
        Ok(saved.unwrap_or_else(|| RemoteMilestone {
            id: milestone.clone(),
            name: name.to_owned(),
            description: description.map(str::to_owned),
            updated_at: None,
        }))
    }

    fn create_project(
        &self,
        name: &str,
        description: Option<&str>,
        teams: &[LinearTeamId],
    ) -> Result<NewProject, LinearError> {
        let mut arguments = json!({ "name": name, "setTeams": teams });
        let description = description.filter(|d| !d.is_empty());
        insert(&mut arguments, "description", description.map(|d| json!(d)));
        let made: Value = self.call("save_project", &arguments)?;
        let made: Option<OneProject> = serde_json::from_value(made).ok();
        if let Some(made) = made.and_then(|p| ProjectRow::from(p).made()) {
            return Ok(made);
        }
        // The reply named the project by its identifier only: its id is looked up by name, newest first.
        let arguments = json!({
            "query": name, "limit": 10, "orderBy": "createdAt", "fields": ["uuid", "name", "url"],
        });
        let rows = self.pages::<ProjectRow>("list_projects", arguments, "projects", 1)?;
        let found = rows.items.into_iter().find(|p| p.name == name);
        found
            .and_then(ProjectRow::made)
            .ok_or(LinearError::Unreadable)
    }
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
