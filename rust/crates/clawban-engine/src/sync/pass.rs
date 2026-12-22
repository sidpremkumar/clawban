//! One pass over one board.

use clawban_domain::board::LinearLink;
use clawban_domain::ids::{BoardId, LinearIssueId, LinearMilestoneId, LinearProjectId};
use clawban_domain::mission::linear::{MissionLinear, RemoteMilestone, eligible, merge};
use clawban_domain::mission::model::Mission;
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::api::{IssueDraft, IssuePatch, IssueWriter, SavedIssue};
use clawban_integrations::linear::model::ProjectMilestones;
use clawban_integrations::linear::sync::{Executed, Local, Op, Plan, execute, plan};

use super::{LinearReader, Syncer, lock};
use crate::command::{CommandError, LinearCommand, Made, MilestoneResult, SyncPass, agreed};
use crate::outbound::{Answer, MilestonePlace, MilestoneWrite, OutboundError};
use crate::ports::PortError;

/// Why a board isn't in sync, for the board to show.
#[derive(Debug, thiserror::Error)]
pub(super) enum PassError {
    #[error(transparent)]
    Linear(#[from] LinearError),
    #[error(transparent)]
    Outbound(#[from] OutboundError<PortError>),
    /// The board or its link went away meanwhile.
    #[error(transparent)]
    Gone(#[from] CommandError),
    /// The rest was synced.
    #[error("{0}")]
    Refused(String),
}

pub(super) enum Passed {
    Synced,
    /// This is a dry run, and Linear lacks something.
    Withheld,
}

/// What became of the missions.
#[derive(Default)]
struct Missions {
    /// The milestones Linear has.
    confirmed: Vec<LinearMilestoneId>,
    refused: Vec<String>,
    is_withheld: bool,
}

/// Takes no writes: what a dry run hands [`execute`], which then tells the changes on this side from the rest.
struct Nobody;

impl IssueWriter for Nobody {
    fn create_issue(&self, _: &IssueDraft) -> Result<SavedIssue, LinearError> {
        Err(LinearError::NotConnected)
    }

    fn update_issue(&self, _: &LinearIssueId, _: &IssuePatch) -> Result<SavedIssue, LinearError> {
        Err(LinearError::NotConnected)
    }

    fn archive_issue(&self, _: &LinearIssueId) -> Result<(), LinearError> {
        Err(LinearError::NotConnected)
    }
}

impl Syncer {
    /// Columns first, then missions, then the cards. Things Linear refuses don't hold up the rest.
    pub(super) fn pass(&self, linear: &LinearReader, board: BoardId) -> Result<Passed, PassError> {
        let link = self.link(board)?;
        let states = linear.states(&link.team_id)?;
        self.engine
            .apply(LinearCommand::Columns { board, states })?;
        let missions = self.missions(linear, board, &link);
        let remote = linear.issues(&link.team_id, link.project_id.as_ref())?;

        // Read only now, so edits made while Linear was asked are in it.
        let view = self.engine.view();
        let work = view.workspace();
        let local = Local {
            board: view.board(board).ok_or(CommandError::BoardGone)?,
            cards: work.cards.on(board),
            missions: view.missions_on(board),
            confirmed: &missions.confirmed,
            zone: &*self.engine.ports().zone,
        };
        let base = agreed(work.linear_sync.get(&board).map(|s| &**s));
        let plan = plan(&local, &remote, &base);
        let sent = self.send(board, &plan)?;
        let is_withheld = sent.is_none() || missions.is_withheld;
        let executed = sent.unwrap_or_else(|| execute(&plan, &Nobody));
        let stopped = executed.stopped.clone().filter(|_| !is_withheld);
        let pass = Box::new(SyncPass { plan, executed });
        let done = self.engine.apply(LinearCommand::Issues { board, pass })?;
        if let Some(why) = stopped {
            return Err(why.into());
        }
        let mut refused = missions.refused;
        if let Made::Refused(cards) = done.made {
            refused.extend(cards);
        }
        if !refused.is_empty() {
            return Err(PassError::Refused(refused.join(" ")));
        }
        Ok(if is_withheld {
            Passed::Withheld
        } else {
            Passed::Synced
        })
    }

    fn link(&self, board: BoardId) -> Result<LinearLink, CommandError> {
        let view = self.engine.view();
        let link = view.board(board).and_then(|b| b.linear.clone());
        link.ok_or(CommandError::BoardGone)
    }

    /// Makes the plan's changes in Linear. `None` when this is a dry run and there are some.
    fn send(&self, board: BoardId, plan: &Plan) -> Result<Option<Executed>, PassError> {
        let pushes = plan.ops.iter().filter(|op| op.is_push());
        let pushes: Vec<Op> = pushes.cloned().collect();
        if pushes.is_empty() {
            lock(&self.withheld).boards.remove(&board);
            return Ok(Some(execute(plan, &Nobody)));
        }
        if lock(&self.withheld).boards.get(&board) == Some(&pushes) {
            return Ok(None);
        }
        match self.out.write_linear(plan)? {
            Answer::Done(executed) => Ok(Some(executed)),
            Answer::DryRun => {
                lock(&self.withheld).boards.insert(board, pushes);
                Ok(None)
            }
        }
    }

    /// Mirrors the missions that sync to milestones. Without any, Linear isn't asked. No failure here fails the pass.
    fn missions(&self, linear: &LinearReader, board: BoardId, link: &LinearLink) -> Missions {
        let mut done = Missions::default();
        let view = self.engine.view();
        let (Some(project), Some(on)) = (&link.project_id, view.board(board)) else {
            return done;
        };
        let missions = eligible(view.missions_on(board), on);
        if missions.is_empty() {
            return done;
        }
        let listed = match linear.project_milestones(project) {
            Ok(listed) => listed,
            Err(why) => {
                let why =
                    format!("Missions: couldn't read the project's Linear milestones ({why}).");
                done.refused.push(why);
                return done;
            }
        };
        done.confirmed = listed.milestones.iter().map(|m| m.id.clone()).collect();
        for mission in missions {
            if let Err(why) = self.mission(&mut done, (board, project), &listed, mission) {
                done.refused.push(format!(
                    "Mission “{}”: couldn't sync its Linear milestone ({why}).",
                    mission.title
                ));
            }
        }
        done
    }

    fn mission(
        &self,
        done: &mut Missions,
        (board, project): (BoardId, &LinearProjectId),
        listed: &ProjectMilestones,
        mission: &Mission,
    ) -> Result<(), OutboundError<LinearError>> {
        let tell = |result| {
            // One that went away meanwhile needn't know.
            let _ = self.engine.apply(LinearCommand::Milestone {
                board,
                mission: mission.id,
                result: Box::new(result),
            });
        };
        let linked = mission.linear.as_ref();
        let Some(ours) = linked.filter(|l| l.project_id == *project) else {
            let write = MilestoneWrite {
                to: MilestonePlace::NewIn(project.clone()),
                name: mission.title.clone(),
                goal: mission.goal.clone(),
            };
            let Some(made) = self.save(done, mission, write)? else {
                return Ok(());
            };
            done.confirmed.push(made.id.clone());
            // What Linear kept: a goal it dropped is sent again next time, and not read back as a change.
            let name = Some(made.name).filter(|name| !name.is_empty());
            tell(MilestoneResult::Created(MissionLinear {
                milestone_id: made.id,
                project_id: project.clone(),
                url: listed.url.clone(),
                pushed_name: name.unwrap_or_else(|| mission.title.clone()),
                pushed_goal: made.description.unwrap_or_default(),
                remote_updated_at: made.updated_at,
            }));
            return Ok(());
        };
        let Some(remote) = listed.milestones.iter().find(|m| m.id == ours.milestone_id) else {
            if listed.is_complete {
                tell(MilestoneResult::Deleted);
                done.refused.push(format!(
                    "Mission “{}”: its Linear milestone was deleted, so sync was turned off.",
                    mission.title
                ));
            }
            return Ok(());
        };
        let merged = merge(mission, ours, remote);
        let mut updated_at = remote.updated_at;
        if merged.push {
            let write = MilestoneWrite {
                to: MilestonePlace::There(ours.milestone_id.clone()),
                name: merged.name.clone(),
                goal: merged.goal.clone(),
            };
            let Some(saved) = self.save(done, mission, write)? else {
                return Ok(());
            };
            updated_at = saved.updated_at;
        }
        tell(MilestoneResult::Merged {
            title: mission.title.clone(),
            goal: mission.goal.clone(),
            name_now: merged.name,
            goal_now: merged.goal,
            url: listed.url.clone(),
            updated_at,
        });
        Ok(())
    }

    /// `None` when this is a dry run.
    fn save(
        &self,
        done: &mut Missions,
        mission: &Mission,
        write: MilestoneWrite,
    ) -> Result<Option<RemoteMilestone>, OutboundError<LinearError>> {
        let is_known = lock(&self.withheld).missions.get(&mission.id) == Some(&write);
        if !is_known && let Answer::Done(saved) = self.out.save_milestone(&write)? {
            return Ok(Some(saved));
        }
        done.is_withheld = true;
        lock(&self.withheld).missions.insert(mission.id, write);
        Ok(None)
    }
}
