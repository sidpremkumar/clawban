//! A made-up user's Linear, to read. It takes no changes, but for new projects when a test lets it.

use clawban_domain::board::column::{LinearState, LinearStateKind};
use clawban_domain::card::Priority;
use clawban_domain::ids::{LinearIssueId, LinearMilestoneId, LinearProjectId, LinearTeamId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_integrations::linear::api::{IssueDraft, IssuePatch, IssueWriter, SavedIssue};
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::model::{
    Issue, IssueDetail, IssueHit, IssueMilestone, Listing, MyProject, NewProject, Project,
    ProjectMilestones, Team, WorkflowState,
};
use clawban_integrations::linear::{LinearApi, LinearError};

type Answer<T> = Result<T, LinearError>;

/// Answers from what is in it. [`Default`] is connected and has nothing in it.
#[derive(Clone, Debug, Default)]
pub struct SampleLinear {
    pub teams: Vec<Team>,
    /// With the team each belongs to.
    pub projects: Vec<(LinearTeamId, Project)>,
    /// Every team has the same.
    pub states: Vec<WorkflowState>,
    pub issues: Vec<IssueDetail>,
    /// What every question is answered with instead.
    pub error: Option<LinearError>,
    /// Projects can be made. They aren't kept.
    pub makes_projects: bool,
}

impl SampleLinear {
    /// Fits the demo's boards.
    pub fn sample() -> Self {
        let team = Team {
            id: "team-trail".into(),
            key: "TRL".to_owned(),
            name: "Trailhead".to_owned(),
        };
        let state = |id: &str, name: &str, kind| LinearState {
            id: id.into(),
            name: name.to_owned(),
            kind,
        };
        let states = [
            state("state-backlog", "Backlog", LinearStateKind::Backlog),
            state("state-todo", "Todo", LinearStateKind::Unstarted),
            state("state-in-progress", "In Progress", LinearStateKind::Started),
            state("state-done", "Done", LinearStateKind::Completed),
        ];
        let issue = |number: u32, title: &str, state: &LinearState| IssueDetail {
            id: format!("issue-{number}").as_str().into(),
            identifier: format!("TRL-{number}"),
            title: title.to_owned(),
            description: format!("{title}, as hikers asked for it."),
            priority: Priority::Medium,
            url: format!("https://linear.app/example/issue/TRL-{number}"),
            updated_at: None,
            due: None,
            state: state.clone(),
            team: team.clone(),
            project: Some("project-maps".into()),
            labels: vec!["maps".to_owned()],
            parent: None,
            assignee: None,
            comments: vec![],
        };
        let maps = Project {
            id: "project-maps".into(),
            name: "Offline maps".to_owned(),
            state: Some("started".to_owned()),
        };
        Self {
            makes_projects: false,
            issues: vec![
                issue(41, "Download maps for a region", &states[1]),
                issue(42, "Show the map's age", &states[2]),
            ],
            projects: vec![(team.id.clone(), maps)],
            states: (0..)
                .zip(states)
                .map(|(at, state)| WorkflowState {
                    state,
                    position: f64::from(at),
                    color: None,
                })
                .collect(),
            teams: vec![team],
            error: None,
        }
    }

    fn say<T>(&self, answer: T) -> Answer<T> {
        self.error.clone().map_or(Ok(answer), Err)
    }

    fn refuse<T>(&self) -> Answer<T> {
        let why = "This is a sample of Linear, which takes no changes.";
        self.say(())?;
        Err(LinearError::Refused(why.to_owned()))
    }
}

/// As a list has it.
fn row(issue: &IssueDetail) -> Issue {
    let issue = issue.clone();
    Issue {
        id: issue.id,
        identifier: issue.identifier,
        title: issue.title,
        description: issue.description,
        priority: issue.priority,
        url: issue.url,
        updated_at: issue.updated_at,
        due: issue.due,
        sort_order: None,
        archived: false,
        state: issue.state.id,
        project: issue.project,
        labels: issue.labels,
        parent: issue.parent,
        assignee: issue.assignee,
        milestone: IssueMilestone::Reported(None),
    }
}

impl IssueWriter for SampleLinear {
    fn create_issue(&self, _: &IssueDraft) -> Answer<SavedIssue> {
        self.refuse()
    }

    fn update_issue(&self, _: &LinearIssueId, _: &IssuePatch) -> Answer<SavedIssue> {
        self.refuse()
    }

    fn archive_issue(&self, _: &LinearIssueId) -> Answer<()> {
        self.refuse()
    }
}

impl LinearApi for SampleLinear {
    fn viewer_name(&self) -> Answer<String> {
        self.say("Sam".to_owned())
    }

    fn teams(&self) -> Answer<Vec<Team>> {
        self.say(self.teams.clone())
    }

    fn projects(&self, team: &LinearTeamId) -> Answer<Vec<Project>> {
        let own = self.projects.iter().filter(|(of, _)| of == team);
        self.say(own.map(|(_, project)| project.clone()).collect())
    }

    fn my_projects(&self) -> Answer<Vec<MyProject>> {
        let mine = self.projects.iter().map(|(team, project)| MyProject {
            id: project.id.clone(),
            name: project.name.clone(),
            url: None,
            teams: self
                .teams
                .iter()
                .filter(|t| t.id == *team)
                .cloned()
                .collect(),
        });
        self.say(mine.collect())
    }

    fn states(&self, _: &LinearTeamId) -> Answer<Vec<WorkflowState>> {
        self.say(self.states.clone())
    }

    fn issue_team_states(&self, _: &LinearIssueId) -> Answer<Vec<WorkflowState>> {
        self.say(self.states.clone())
    }

    fn issues(
        &self,
        team: &LinearTeamId,
        project: Option<&LinearProjectId>,
    ) -> Answer<Listing<Issue>> {
        let is_in = |i: &&IssueDetail| {
            i.team.id == *team && project.is_none_or(|p| i.project.as_ref() == Some(p))
        };
        self.say(Listing {
            items: self.issues.iter().filter(is_in).map(row).collect(),
            is_complete: true,
        })
    }

    fn due_issues(&self, day: Day, include_overdue: bool) -> Answer<Vec<IssueDetail>> {
        let is_due = |i: &&IssueDetail| {
            i.due
                .is_some_and(|due| due == day || include_overdue && due < day)
        };
        self.say(self.issues.iter().filter(is_due).cloned().collect())
    }

    fn issue(&self, reference: &str, _: bool) -> Answer<IssueDetail> {
        let is_it = |i: &&IssueDetail| {
            i.id.as_str() == reference || i.identifier.eq_ignore_ascii_case(reference)
        };
        let found = self.issues.iter().find(is_it).cloned();
        self.say(found)?
            .ok_or_else(|| LinearError::NoIssue(reference.to_owned()))
    }

    fn search_issues(&self, term: &str, most: u32) -> Answer<Vec<IssueHit>> {
        let term = term.to_lowercase();
        let has = |i: &&IssueDetail| {
            let texts = [&i.identifier, &i.title];
            texts.iter().any(|t| t.to_lowercase().contains(&term))
        };
        let hits = self.issues.iter().filter(has).map(|i| IssueHit {
            id: i.id.clone(),
            identifier: i.identifier.clone(),
            title: i.title.clone(),
            state: Some(i.state.name.clone()),
            team: Some(i.team.id.clone()),
            project: i.project.clone(),
        });
        self.say(hits.take(most as usize).collect())
    }

    fn project_milestones(&self, _: &LinearProjectId) -> Answer<ProjectMilestones> {
        self.say(ProjectMilestones {
            url: None,
            milestones: vec![],
            is_complete: true,
        })
    }

    fn create_milestone(
        &self,
        _: &LinearProjectId,
        _: &str,
        _: Option<&str>,
    ) -> Answer<RemoteMilestone> {
        self.refuse()
    }

    fn update_milestone(
        &self,
        _: &LinearMilestoneId,
        _: &str,
        _: Option<&str>,
    ) -> Answer<RemoteMilestone> {
        self.refuse()
    }

    fn create_project(
        &self,
        name: &str,
        _: Option<&str>,
        _: &[LinearTeamId],
    ) -> Answer<NewProject> {
        if !self.makes_projects {
            return self.refuse();
        }
        self.say(NewProject {
            id: "project-new".into(),
            name: name.to_owned(),
            url: Some("https://linear.app/example/project/new".to_owned()),
        })
    }
}
