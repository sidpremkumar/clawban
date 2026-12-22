//! A Linear in memory, for tests of what is synced with it.

use std::sync::{Arc, Mutex, MutexGuard};

use clawban_domain::card::Priority;
use clawban_domain::ids::{LinearIssueId, LinearMilestoneId, LinearProjectId, LinearTeamId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::linear::api::{IssueDraft, IssuePatch, IssueWriter, SavedIssue};
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::model::{
    Issue, IssueDetail, IssueHit, IssueMilestone, Listing, MyProject, NewProject, Project,
    ProjectMilestones, Team, WorkflowState,
};
use clawban_integrations::linear::{LinearApi, LinearError};

use super::{AskLinear, LinearReader};
use crate::ports::fakes::Bug;
use crate::testing::{T0, states};

type Answer<T> = Result<T, LinearError>;

pub(crate) struct Remote {
    pub issues: Vec<Issue>,
    pub states: Vec<WorkflowState>,
    pub milestones: Vec<RemoteMilestone>,
    pub due: Vec<IssueDetail>,
    pub my_projects: Vec<MyProject>,
    /// Answers everything with this.
    pub error: Option<LinearError>,
    /// Turns every write down with this.
    pub refusal: Option<String>,
    /// What was read and written, by name.
    calls: Vec<String>,
    ticks: i64,
}

/// Each write moves its clock on by a minute.
pub(crate) struct FakeLinear {
    remote: Mutex<Remote>,
    /// Strikes at a call, by its name in `calls`.
    pub bug: Bug,
}

/// An issue in the first state's column unless it says another.
pub(crate) fn issue(number: u32, title: &str, state: &str) -> Issue {
    Issue {
        id: format!("i{number}").as_str().into(),
        identifier: format!("ENG-{number}"),
        title: title.to_owned(),
        description: String::new(),
        priority: Priority::None,
        url: format!("https://linear.app/acme/issue/ENG-{number}/x"),
        updated_at: Some(T0),
        due: None,
        sort_order: Some(1.0),
        archived: false,
        state: state.into(),
        project: None,
        labels: vec![],
        parent: None,
        assignee: None,
        milestone: IssueMilestone::Reported(None),
    }
}

impl FakeLinear {
    pub(crate) fn with(issues: Vec<Issue>) -> Arc<Self> {
        let remote = Remote {
            issues,
            states: states(),
            milestones: Vec::new(),
            due: Vec::new(),
            my_projects: Vec::new(),
            error: None,
            refusal: None,
            calls: Vec::new(),
            ticks: 0,
        };
        Arc::new(Self {
            remote: Mutex::new(remote),
            bug: Bug::default(),
        })
    }

    pub(crate) fn remote(&self) -> MutexGuard<'_, Remote> {
        self.remote.lock().unwrap()
    }

    /// For what reads it.
    pub(crate) fn asked(self: &Arc<Self>) -> AskLinear {
        let linear = self.clone();
        Arc::new(move || Some(LinearReader::new(linear.clone())))
    }

    /// The calls since the last look.
    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.remote().calls)
    }

    fn read(&self, what: &str) -> Answer<MutexGuard<'_, Remote>> {
        self.bug.strike(what);
        let mut remote = self.remote();
        remote.calls.push(what.to_owned());
        match remote.error.clone() {
            Some(error) => Err(error),
            None => Ok(remote),
        }
    }

    fn write(&self, what: &str) -> Answer<(MutexGuard<'_, Remote>, Timestamp)> {
        let mut remote = self.read(what)?;
        if let Some(why) = remote.refusal.clone() {
            return Err(LinearError::Refused(why));
        }
        remote.ticks += 1;
        let at = T0 + Span::minutes(remote.ticks);
        Ok((remote, at))
    }
}

fn saved(issue: &Issue) -> SavedIssue {
    SavedIssue {
        id: issue.id.clone(),
        identifier: issue.identifier.clone(),
        url: issue.url.clone(),
        updated_at: issue.updated_at,
        kept: None,
    }
}

impl IssueWriter for FakeLinear {
    fn create_issue(&self, draft: &IssueDraft) -> Answer<SavedIssue> {
        let (mut remote, at) = self.write(&format!("create {}", draft.title))?;
        let number = 100 + u32::try_from(remote.issues.len()).unwrap();
        let state = draft.state.as_ref().map_or("s-todo", |s| s.as_str());
        let made = Issue {
            description: draft.description.clone(),
            priority: draft.priority,
            due: draft.due,
            updated_at: Some(at),
            milestone: IssueMilestone::Reported(draft.milestone.clone()),
            ..issue(number, &draft.title, state)
        };
        remote.issues.push(made.clone());
        Ok(saved(&made))
    }

    fn update_issue(&self, id: &LinearIssueId, patch: &IssuePatch) -> Answer<SavedIssue> {
        let (mut remote, at) = self.write(&format!("update {id}"))?;
        let found = remote.issues.iter_mut().find(|i| i.id == *id);
        let issue = found.ok_or_else(|| LinearError::NoIssue(id.to_string()))?;
        let patch = patch.clone();
        issue.updated_at = Some(at);
        issue.title = patch.title.unwrap_or(issue.title.clone());
        issue.description = patch.description.unwrap_or(issue.description.clone());
        issue.priority = patch.priority.unwrap_or(issue.priority);
        issue.due = patch.due.unwrap_or(issue.due);
        issue.state = patch.state.unwrap_or(issue.state.clone());
        if let Some(milestone) = patch.milestone {
            issue.milestone = IssueMilestone::Reported(milestone);
        }
        Ok(saved(issue))
    }

    fn archive_issue(&self, id: &LinearIssueId) -> Answer<()> {
        let (mut remote, _) = self.write(&format!("archive {id}"))?;
        remote.issues.retain(|i| i.id != *id);
        Ok(())
    }
}

impl LinearApi for FakeLinear {
    fn viewer_name(&self) -> Answer<String> {
        self.read("viewer").map(|_| "Sam".to_owned())
    }

    fn teams(&self) -> Answer<Vec<Team>> {
        drop(self.read("teams")?);
        Ok(vec![Team {
            id: "t".into(),
            key: "eng".to_owned(),
            name: "Engineering".to_owned(),
        }])
    }

    fn projects(&self, _: &LinearTeamId) -> Answer<Vec<Project>> {
        self.read("projects").map(|_| Vec::new())
    }

    fn my_projects(&self) -> Answer<Vec<MyProject>> {
        Ok(self.read("my projects")?.my_projects.clone())
    }

    fn states(&self, _: &LinearTeamId) -> Answer<Vec<WorkflowState>> {
        Ok(self.read("states")?.states.clone())
    }

    fn issue_team_states(&self, _: &LinearIssueId) -> Answer<Vec<WorkflowState>> {
        Ok(self.read("issue's states")?.states.clone())
    }

    fn issues(&self, _: &LinearTeamId, _: Option<&LinearProjectId>) -> Answer<Listing<Issue>> {
        Ok(Listing {
            items: self.read("issues")?.issues.clone(),
            is_complete: true,
        })
    }

    fn due_issues(&self, day: Day, include_overdue: bool) -> Answer<Vec<IssueDetail>> {
        let what = format!(
            "due {day}{}",
            if include_overdue { " or before" } else { "" }
        );
        Ok(self.read(&what)?.due.clone())
    }

    fn issue(&self, reference: &str, _: bool) -> Answer<IssueDetail> {
        Err(LinearError::NoIssue(reference.to_owned()))
    }

    fn search_issues(&self, _: &str, _: u32) -> Answer<Vec<IssueHit>> {
        self.read("search").map(|_| Vec::new())
    }

    fn project_milestones(&self, _: &LinearProjectId) -> Answer<ProjectMilestones> {
        Ok(ProjectMilestones {
            url: Some("https://linear.app/acme/project/p".to_owned()),
            milestones: self.read("milestones")?.milestones.clone(),
            is_complete: true,
        })
    }

    fn create_milestone(
        &self,
        _: &LinearProjectId,
        name: &str,
        goal: Option<&str>,
    ) -> Answer<RemoteMilestone> {
        let (mut remote, at) = self.write(&format!("create milestone {name}"))?;
        let made = RemoteMilestone {
            id: format!("ms-{}", remote.milestones.len() + 1)
                .as_str()
                .into(),
            name: name.to_owned(),
            description: goal.map(str::to_owned),
            updated_at: Some(at),
        };
        remote.milestones.push(made.clone());
        Ok(made)
    }

    fn update_milestone(
        &self,
        id: &LinearMilestoneId,
        name: &str,
        goal: Option<&str>,
    ) -> Answer<RemoteMilestone> {
        let (mut remote, at) = self.write(&format!("update milestone {id}"))?;
        let mut milestones = remote.milestones.iter_mut();
        let milestone = milestones.find(|m| m.id == *id).unwrap();
        name.clone_into(&mut milestone.name);
        milestone.description = goal.map(str::to_owned);
        milestone.updated_at = Some(at);
        Ok(milestone.clone())
    }

    fn create_project(
        &self,
        name: &str,
        about: Option<&str>,
        teams: &[LinearTeamId],
    ) -> Answer<NewProject> {
        let teams: Vec<_> = teams.iter().map(LinearTeamId::as_str).collect();
        let (teams, about) = (teams.join(","), about.unwrap_or("-"));
        drop(self.write(&format!("create project {name} in {teams}: {about}"))?);
        Ok(NewProject {
            id: "p-new".into(),
            name: name.to_owned(),
            url: None,
        })
    }
}
