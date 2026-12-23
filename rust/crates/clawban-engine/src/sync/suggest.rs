//! The user's Linear projects that have no board yet, which the sidebar offers to give a captain.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use clawban_domain::board::workspace::{RexWorkspace, T3Workspace};
use clawban_domain::board::{Board, LinearLink};
use clawban_domain::ids::{LinearProjectId, LinearTeamId};
use clawban_integrations::linear::model::MyProject;

use super::{AskLinear, LinearReader};
use crate::command::{CommandError, UiCommand};
use crate::engine::Engine;
use crate::events::Change;

/// From one look at Linear to the next.
const EVERY: Duration = Duration::from_secs(900);

/// The connection the projects came from.
#[derive(Clone)]
enum State {
    NotConnected,
    Waiting {
        linear: LinearReader,
        until: Instant,
    },
}

#[derive(Default)]
struct Known {
    projects: Vec<MyProject>,
    error: Option<String>,
}

/// What a new board for a suggested project starts with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefill {
    pub name: String,
    pub team: LinearTeamId,
    pub project: LinearProjectId,
    /// Where its agents could work. The user picks when both are `None`.
    pub t3: Option<T3Workspace>,
    pub rex: Option<RexWorkspace>,
}

pub struct Suggestions {
    engine: Engine,
    linear: AskLinear,
    state: Mutex<State>,
    known: Mutex<Known>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Suggestions {
    pub fn new(engine: Engine, linear: AskLinear) -> Self {
        Self {
            engine,
            linear,
            state: Mutex::new(State::NotConnected),
            known: Mutex::default(),
        }
    }

    /// Suggests these, and asks nobody: for a demo.
    pub fn sample(engine: Engine, projects: Vec<MyProject>) -> Self {
        let known = Known {
            projects,
            error: None,
        };
        Self {
            known: Mutex::new(known),
            ..Self::new(engine, Arc::new(|| None))
        }
    }

    /// The projects without a board that the user hasn't waved away.
    pub fn shown(&self) -> Vec<MyProject> {
        let view = self.engine.view();
        let ui = self.engine.ui_state();
        let boards = view.workspace().boards.iter();
        let links = boards.filter_map(|board| board.linear.as_ref());
        let linked: Vec<_> = links.filter_map(|link| link.project_id.as_ref()).collect();
        let dismissed = &ui.dismissed.suggested_captains;
        let known = lock(&self.known);
        let shown = known.projects.iter().filter(|project| {
            !project.teams.is_empty()
                && !linked.contains(&&project.id)
                && !dismissed.contains(&project.id)
        });
        shown.cloned().collect()
    }

    /// Why the last look failed.
    pub fn error(&self) -> Option<String> {
        lock(&self.known).error.clone()
    }

    /// Asks Linear when it is time, or when the user connected it another way. Blocks. A look that fails keeps the
    /// projects of the last one.
    pub fn tick(&self) {
        let now = self.engine.ports().clock.instant();
        let Some(linear) = (self.linear)() else {
            *lock(&self.state) = State::NotConnected;
            self.know(Known::default());
            return;
        };
        let state = lock(&self.state).clone();
        let mut projects = Vec::new();
        if let State::Waiting {
            linear: last,
            until,
        } = &state
            && last.is_same(&linear)
        {
            if now < *until {
                return;
            }
            projects.clone_from(&lock(&self.known).projects);
        }
        let known = match linear.my_projects() {
            Ok(projects) => Known {
                projects,
                error: None,
            },
            Err(why) => Known {
                projects,
                error: Some(why.to_string()),
            },
        };
        let until = now + EVERY;
        *lock(&self.state) = State::Waiting { linear, until };
        self.know(known);
    }

    fn know(&self, next: Known) {
        let mut known = lock(&self.known);
        let is_news = known.projects != next.projects || known.error != next.error;
        *known = next;
        drop(known);
        if is_news {
            self.engine.announce(Change::SuggestionsChanged);
        }
    }

    /// Doesn't suggest a project again.
    pub fn dismiss(&self, project: LinearProjectId) -> Result<(), CommandError> {
        let mut dismissed = self.engine.ui_state().dismissed.clone();
        if !dismissed.suggested_captains.contains(&project) {
            dismissed.suggested_captains.push(project);
            self.engine.apply(UiCommand::Dismissed(dismissed))?;
        }
        Ok(())
    }

    /// Suggests the ones the user waved away again.
    pub fn restore(&self) -> Result<(), CommandError> {
        let mut dismissed = self.engine.ui_state().dismissed.clone();
        dismissed.suggested_captains.clear();
        self.engine.apply(UiCommand::Dismissed(dismissed))?;
        Ok(())
    }

    /// What a new board for `project` starts with: the team and the workspace of the newest board on one of the
    /// project's teams, so its captain can start at once. `None` for a project without a team.
    pub fn prefill(&self, project: &MyProject) -> Option<Prefill> {
        let view = self.engine.view();
        let is_rex_on = self.engine.settings().rex.enabled;
        let team = |board: &Board| {
            let LinearLink { team_id, .. } = board.linear.as_ref()?;
            project.teams.iter().find(|team| team.id == *team_id)
        };
        let boards = view.workspace().boards.iter();
        let usable = boards.filter(|board| {
            (board.t3.is_some() || (is_rex_on && board.rex.is_some())) && team(board).is_some()
        });
        let newest = usable.max_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
        Some(Prefill {
            name: project.name.clone(),
            team: newest.and_then(team).or(project.teams.first())?.id.clone(),
            project: project.id.clone(),
            t3: newest.and_then(|board| board.t3.clone()),
            rex: newest.and_then(|board| board.rex.clone().filter(|_| is_rex_on)),
        })
    }
}

#[cfg(test)]
mod tests {
    //! SuggestedMatesTests.swift

    use clawban_domain::time::Span;
    use clawban_integrations::linear::LinearError;
    use clawban_integrations::linear::model::Team;

    use super::*;
    use crate::command::{BoardCommand, BoardField, SettingsCommand};
    use crate::sync::fakes::FakeLinear;
    use crate::testing::{Rig, changes};

    fn project(id: &str, teams: &[&str]) -> MyProject {
        let team = |id: &&str| Team {
            id: (*id).into(),
            key: id.to_uppercase(),
            name: (*id).to_owned(),
        };
        MyProject {
            id: id.into(),
            name: format!("Project {id}"),
            url: None,
            teams: teams.iter().map(team).collect(),
        }
    }

    fn ids(suggestions: &Suggestions) -> Vec<String> {
        let shown = suggestions.shown();
        shown.iter().map(|project| project.id.to_string()).collect()
    }

    #[test]
    fn projects_without_a_board_are_suggested_until_they_are_dismissed() {
        let (rig, linear) = (Rig::new(), FakeLinear::with(vec![]));
        linear.remote().my_projects = vec![
            project("a", &["t"]),
            project("b", &["t"]),
            project("c", &["t"]),
            project("d", &[]),
        ];
        rig.linear("Eng", "t", Some("b"));
        let suggestions = Suggestions::new(rig.engine.clone(), linear.asked());
        suggestions.tick();
        assert_eq!(ids(&suggestions), ["a", "c"]);
        suggestions.dismiss("c".into()).unwrap();
        assert_eq!(ids(&suggestions), ["a"]);

        rig.engine.save_settings().unwrap();
        drop(suggestions);
        let rig = rig.reopened();
        let suggestions = Suggestions::new(rig.engine.clone(), linear.asked());
        suggestions.tick();
        assert_eq!(ids(&suggestions), ["a"], "that is remembered");
        suggestions.restore().unwrap();
        assert_eq!(ids(&suggestions), ["a", "c"]);
    }

    #[test]
    fn a_failure_keeps_the_last_ones_and_no_key_clears_them() {
        let (rig, linear) = (Rig::new(), FakeLinear::with(vec![]));
        linear.remote().my_projects = vec![project("a", &["t"])];
        let connection = Arc::new(Mutex::new(Some(LinearReader::new(linear.clone()))));
        let asked = connection.clone();
        let asked: AskLinear = Arc::new(move || asked.lock().unwrap().clone());
        let suggestions = Suggestions::new(rig.engine.clone(), asked);
        let news = |minutes| {
            rig.fakes.clock.advance(Span::minutes(minutes));
            rig.heard();
            suggestions.tick();
            changes(&rig.heard()) == [Change::SuggestionsChanged]
        };
        assert!(news(0));
        linear.take();
        assert!(!news(14));
        assert_eq!(linear.take(), [""; 0], "it is not time yet");

        linear.remote().error = Some(LinearError::Refused("offline".to_owned()));
        assert!(news(2));
        assert_eq!(ids(&suggestions), ["a"]);
        assert!(suggestions.error().unwrap().contains("offline"));

        *connection.lock().unwrap() = None;
        assert!(news(0));
        assert_eq!(ids(&suggestions), [""; 0]);
        assert_eq!(suggestions.error(), None);

        // Connected again: nobody waits for that.
        linear.remote().error = None;
        *connection.lock().unwrap() = Some(LinearReader::new(linear.clone()));
        assert!(news(0));
        assert_eq!(ids(&suggestions), ["a"]);
    }

    #[test]
    fn a_new_board_takes_the_workspace_of_the_newest_board_on_the_projects_team() {
        let (rig, linear) = (Rig::new(), FakeLinear::with(vec![]));
        for (name, team) in [("old", "t2"), ("newer", "t2"), ("other", "t9")] {
            let board = rig.linear(name, team, None);
            let link = format!(
                r#"{{"projectID":"{name}","projectTitle":"{name}","workspaceRoot":"/nowhere/{name}"}}"#
            );
            let link = serde_json::from_str(&link).unwrap();
            rig.run(BoardCommand::Edit(board, BoardField::T3(Some(link))));
        }
        let suggestions = Suggestions::new(rig.engine.clone(), linear.asked());
        let filled = suggestions.prefill(&project("a", &["t1", "t2"])).unwrap();
        assert_eq!((filled.team.as_str(), filled.project.as_str()), ("t2", "a"));
        assert_eq!(filled.name, "Project a");
        assert_eq!(filled.t3.unwrap().project_id.as_str(), "newer");

        let filled = suggestions.prefill(&project("b", &["t1"])).unwrap();
        assert_eq!((filled.team.as_str(), filled.t3), ("t1", None));
    }

    // BoardCreationAndPRLabelsRexTests

    #[test]
    fn a_repo_for_rex_is_taken_over_only_while_rex_is_turned_on() {
        let (rig, linear) = (Rig::new(), FakeLinear::with(vec![]));
        let board = rig.linear("Core", "t", None);
        rig.use_rex(board);
        let suggestions = Suggestions::new(rig.engine.clone(), linear.asked());
        let filled = |on| {
            let mut rex = rig.engine.settings().rex.clone();
            rex.enabled = on;
            rig.run(SettingsCommand::Rex(Box::new(rex)));
            suggestions.prefill(&project("a", &["t"])).unwrap()
        };
        assert_eq!(filled(true).rex.unwrap().repo_path, "/nowhere/repo");
        assert_eq!(filled(true).t3, None);
        assert_eq!(filled(false).rex, None);
    }
}
