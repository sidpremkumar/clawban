//! Which missions mirror to a Linear project milestone, and what that means for their cards. Only the rules: the
//! requests to Linear are made elsewhere.
//!
//! Only the title and goal sync (as the milestone's name and description), and which issues are in it. The phase,
//! stages and checks never go to Linear.

use serde::{Deserialize, Serialize};

use super::model::Mission;
use super::phase::MissionPhase;
use super::strings;
use crate::board::Board;
use crate::card::Card;
use crate::ids::{LinearMilestoneId, LinearProjectId, MissionId};
use crate::time::Timestamp;

/// The milestone a mission mirrors.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionLinear {
    #[serde(rename = "milestoneID")]
    pub milestone_id: LinearMilestoneId,
    /// The project the milestone lives in. A board moved to another project gets a new milestone there.
    #[serde(rename = "projectID")]
    pub project_id: LinearProjectId,
    /// Where to open it: the project's page, since milestones have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The name and description last written to or read from Linear. A side that differs from them has changed
    /// since.
    pub pushed_name: String,
    pub pushed_goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_updated_at: Option<Timestamp>,
}

/// A milestone as Linear has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteMilestone {
    pub id: LinearMilestoneId,
    pub name: String,
    pub description: Option<String>,
    pub updated_at: Option<Timestamp>,
}

/// What pushing a card does to its issue's milestone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MilestoneChange {
    /// Leave it: it's the user's business.
    Keep,
    Set(LinearMilestoneId),
    Clear,
}

/// The milestone `mission` is mirrored to in `project`: the user asked for it, and one was made there.
pub fn synced_milestone<'m>(
    mission: &'m Mission,
    project: Option<&LinearProjectId>,
) -> Option<&'m LinearMilestoneId> {
    let linear = mission.linear.as_ref().filter(|_| mission.sync_to_linear)?;
    (Some(&linear.project_id) == project).then_some(&linear.milestone_id)
}

/// The missions that sync: the user asked for it, the board has a project, and the plan was approved.
pub fn eligible<'m>(missions: &'m [Mission], on: &Board) -> Vec<&'m Mission> {
    if project(on).is_none() {
        return Vec::new();
    }
    missions
        .iter()
        .filter(|m| {
            m.sync_to_linear
                && matches!(
                    m.phase,
                    MissionPhase::Build | MissionPhase::Checks | MissionPhase::Done
                )
        })
        .collect()
}

fn project(board: &Board) -> Option<&LinearProjectId> {
    board.linear.as_ref()?.project_id.as_ref()
}

/// What pushing `card` does to its issue's milestone: into its synced mission's milestone, but only one just seen in
/// Linear (`confirmed`), so a stale id can't make Linear refuse the edit; out of a synced mission's milestone the
/// card has left.
pub fn milestone_change(
    card: &Card,
    missions: &[Mission],
    on: &Board,
    confirmed: &[LinearMilestoneId],
) -> MilestoneChange {
    let project = project(on);
    let own = card
        .mission_id
        .and_then(|id| missions.iter().find(|m| m.id == id))
        .and_then(|m| synced_milestone(m, project));
    if let Some(milestone) = own {
        return if confirmed.contains(milestone) {
            MilestoneChange::Set(milestone.clone())
        } else {
            MilestoneChange::Keep
        };
    }
    let current = card.linear.as_ref().and_then(|l| l.milestone_id.as_ref());
    let left = current.is_some()
        && missions
            .iter()
            .any(|m| synced_milestone(m, project) == current);
    if left {
        MilestoneChange::Clear
    } else {
        MilestoneChange::Keep
    }
}

/// The mission a card belongs to after its issue was read back with `milestone`, given the card's last known one.
/// A move made in Linear wins: the card follows the issue into that milestone's mission, or leaves a synced one.
pub fn mission_after_pull(
    card: &Card,
    milestone: Option<&LinearMilestoneId>,
    missions: &[Mission],
    on: &Board,
) -> Option<MissionId> {
    let known = card.linear.as_ref().and_then(|l| l.milestone_id.as_ref());
    if known == milestone {
        return card.mission_id;
    }
    let project = project(on);
    let joins = milestone.and_then(|ms| {
        missions
            .iter()
            .find(|m| synced_milestone(m, project) == Some(ms))
    });
    if let Some(mission) = joins {
        return Some(mission.id);
    }
    card.mission_id.filter(|id| {
        !missions
            .iter()
            .any(|m| m.id == *id && synced_milestone(m, project).is_some())
    })
}

/// The name and description both sides should have: Linear's change is taken unless the mission changed that field
/// too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    pub name: String,
    pub goal: String,
    /// Linear has something else, so it has to be written.
    pub push: bool,
}

/// Merges `mission` with its milestone, field by field.
pub fn merge(mission: &Mission, linear: &MissionLinear, remote: &RemoteMilestone) -> Merged {
    let remote_goal = remote.description.as_deref().unwrap_or("");
    let pick = |local: &str, pushed: &str, remote: &str| {
        if remote != pushed && local == pushed {
            remote.to_owned()
        } else {
            local.to_owned()
        }
    };
    let name = pick(&mission.title, &linear.pushed_name, &remote.name);
    let goal = pick(&mission.goal, &linear.pushed_goal, remote_goal);
    Merged {
        push: name != remote.name || goal != remote_goal,
        name,
        goal,
    }
}

impl Mission {
    /// Turns syncing on or off. Turning it off leaves the milestone in Linear as it is.
    pub fn set_linear_sync(&mut self, on: bool) {
        self.sync_to_linear = on;
        if on {
            self.linear_note = None;
        }
    }

    /// Its milestone was deleted in Linear: syncing stops, and the mission says why.
    pub fn milestone_was_deleted(&mut self) {
        self.linear = None;
        self.sync_to_linear = false;
        self.linear_note = Some(strings::MILESTONE_DELETED.to_owned());
    }
}
