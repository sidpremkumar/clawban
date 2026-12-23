//! What there is in Linear and T3 Code to link a board to.

use clawban_domain::board::workspace::T3Project;
use clawban_engine::for_mcp::{Project, Team};
use clawban_engine::sync::LinearReader;
use serde::{Deserialize, Serialize};

use super::lookup::{given, is_same};
use super::refusal::Refusal;
use super::{Answer, Ask, Tool, ToolError};

impl Ask<'_> {
    pub(super) fn linear(&self) -> Result<LinearReader, Refusal> {
        let linear = self.engine.ports().lookups.linear();
        linear.ok_or(Refusal::NoLinear)
    }

    /// The projects T3 Code has. None at all is a refusal, which says why.
    pub(super) fn t3_projects(&self) -> Result<Vec<T3Project>, Refusal> {
        let lookups = &self.engine.ports().lookups;
        if !lookups.t3_installed() {
            return Err(Refusal::NoT3);
        }
        let projects = lookups.t3_projects()?;
        if projects.is_empty() {
            return Err(Refusal::NoT3Projects);
        }
        Ok(projects)
    }

    /// The T3 project `text` means: its id, folder or title.
    pub(super) fn t3_project(&self, text: &str) -> Result<T3Project, Refusal> {
        let projects = self.t3_projects()?;
        let folder = self.in_home(text);
        let is_it = |p: &&T3Project| {
            p.id.as_str() == text
                || self.in_home(&p.workspace_root) == folder
                || is_same(&p.title, text)
        };
        if let Some(found) = projects.iter().find(is_it) {
            return Ok(found.clone());
        }
        let all = projects.iter().map(|p| format!("{} ({})", p.title, p.id));
        let all = all.collect::<Vec<_>>().join(", ");
        Err(Refusal::UnknownT3Project(text.to_owned(), all))
    }
}

/// The team `text` means: its id, key or name.
pub(super) fn team(linear: &LinearReader, text: Option<&str>) -> Result<Team, Refusal> {
    let text = given(text).ok_or(Refusal::NoTeam)?;
    let teams = linear.teams()?;
    let is_it =
        |t: &&Team| t.id.as_str() == text || is_same(&t.key, text) || is_same(&t.name, text);
    if let Some(found) = teams.iter().find(is_it) {
        return Ok(found.clone());
    }
    let all = teams.iter().map(|t| format!("{} ({})", t.key, t.name));
    let all = all.collect::<Vec<_>>().join(", ");
    Err(Refusal::UnknownTeam(text.to_owned(), all))
}

/// The project of `team` that `text` means: its id or name.
pub(super) fn project(linear: &LinearReader, team: &Team, text: &str) -> Result<Project, Refusal> {
    let mut projects = linear.projects(&team.id)?.into_iter();
    let found = projects.find(|p| p.id.as_str() == text || is_same(&p.name, text));
    found.ok_or_else(|| Refusal::UnknownProject(text.to_owned(), team.name.clone()))
}

#[derive(Deserialize)]
pub(super) struct Nothing {}

pub(super) struct ListLinearTeams;

#[derive(Serialize)]
pub(super) struct Teams {
    teams: Vec<TeamInfo>,
}

#[derive(Serialize)]
struct TeamInfo {
    id: String,
    key: String,
    name: String,
}

impl Tool for ListLinearTeams {
    type Args = Nothing;
    type Output = Teams;

    fn run(_: Nothing, ask: &Ask<'_>) -> Result<Answer<Teams>, ToolError> {
        let teams = ask.linear()?.teams().map_err(Refusal::from)?;
        let teams: Vec<_> = teams
            .into_iter()
            .map(|t| TeamInfo {
                id: t.id.to_string(),
                key: t.key,
                name: t.name,
            })
            .collect();
        let said = format!("{} team(s).", teams.len());
        Ok(Answer::Fenced(said, Teams { teams }))
    }
}

pub(super) struct ListLinearProjects;

#[derive(Deserialize)]
pub(super) struct TeamArgs {
    team: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Projects {
    team: String,
    projects: Vec<ProjectInfo>,
}

#[derive(Serialize)]
struct ProjectInfo {
    id: String,
    name: String,
    state: String,
}

impl Tool for ListLinearProjects {
    type Args = TeamArgs;
    type Output = Projects;

    fn run(args: TeamArgs, ask: &Ask<'_>) -> Result<Answer<Projects>, ToolError> {
        let linear = ask.linear()?;
        let team = team(&linear, args.team.as_deref())?;
        let projects = linear.projects(&team.id).map_err(Refusal::from)?;
        let projects: Vec<_> = projects
            .into_iter()
            .map(|p| ProjectInfo {
                id: p.id.to_string(),
                name: p.name,
                state: p.state.unwrap_or_default(),
            })
            .collect();
        let said = format!("{} project(s) in {}.", projects.len(), team.name);
        let team = team.name;
        Ok(Answer::Fenced(said, Projects { team, projects }))
    }
}

pub(super) struct ListT3Projects;

#[derive(Serialize)]
pub(super) struct T3Projects {
    projects: Vec<T3ProjectInfo>,
}

#[derive(Serialize)]
struct T3ProjectInfo {
    id: String,
    title: String,
    path: String,
}

impl Tool for ListT3Projects {
    type Args = Nothing;
    type Output = T3Projects;

    fn run(_: Nothing, ask: &Ask<'_>) -> Result<Answer<T3Projects>, ToolError> {
        let projects = match ask.t3_projects() {
            // Nothing is wrong: the user has to add one.
            Err(why @ Refusal::NoT3Projects) => return Ok(Answer::Said(why.to_string())),
            projects => projects?,
        };
        let projects: Vec<_> = projects
            .into_iter()
            .map(|p| T3ProjectInfo {
                id: p.id.to_string(),
                title: p.title,
                path: p.workspace_root,
            })
            .collect();
        let said = format!("{} T3 project(s).", projects.len());
        Ok(Answer::Fenced(said, T3Projects { projects }))
    }
}
