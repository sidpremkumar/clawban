//! What syncing with Linear changes here. None of it is pushed back.

use std::collections::BTreeSet;

use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, LinearIssueId, MissionId};
use clawban_domain::mission::linear::MissionLinear;
use clawban_domain::time::Timestamp;
use clawban_integrations::linear::model::WorkflowState;
use clawban_integrations::linear::sync::columns::reconcile;
use clawban_integrations::linear::sync::{Executed, IssueFields, Op, Plan, Snapshot, World, apply};
use clawban_store::workspace::linear::{AgreedIssue, AgreedIssues};

use super::{CommandError, Made};
use crate::engine::Draft;

/// What was planned for a board's issues, and how it went.
#[derive(Clone, Debug)]
pub struct SyncPass {
    pub plan: Plan,
    pub executed: Executed,
}

/// What became of a mission's milestone in Linear.
#[derive(Clone, Debug, PartialEq)]
pub enum MilestoneResult {
    /// It has one now.
    Created(MissionLinear),
    /// Both sides have this name and goal. An edit made here since `title` and `goal` were read stays, and is pushed
    /// next time.
    Merged {
        title: String,
        goal: String,
        name_now: String,
        goal_now: String,
        url: Option<String>,
        updated_at: Option<Timestamp>,
    },
    /// Someone deleted it in Linear: the mission stops syncing and says why.
    Deleted,
}

#[derive(Clone, Debug)]
pub enum LinearCommand {
    /// The columns follow the team's workflow.
    Columns {
        board: BoardId,
        states: Vec<WorkflowState>,
    },
    Milestone {
        board: BoardId,
        mission: MissionId,
        result: Box<MilestoneResult>,
    },
    /// Brings the cards up to date with a pass. [`Made::Refused`] has what Linear refused.
    Issues { board: BoardId, pass: Box<SyncPass> },
    /// A pass ended, well or with an error for the board to show.
    Finished {
        board: BoardId,
        error: Option<String>,
    },
}

impl LinearCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        draft.is_sync = true;
        let now = draft.now;
        match self {
            Self::Columns { board, states } => {
                let on = draft.work.boards.get_mut(board);
                let on = on.ok_or(CommandError::BoardGone)?;
                let seed = &mut *draft.seed;
                draft.work.cards.edit_some(
                    |c| c.board_id == board,
                    |cards| reconcile(on, cards, &states, now, || seed.bytes()),
                );
            }
            Self::Milestone {
                board,
                mission,
                result,
            } => milestone(draft, board, mission, *result)?,
            Self::Issues { board, pass } => return issues(draft, board, &pass),
            Self::Finished { board, error } => {
                if let Some(link) = &mut draft.board_mut(board)?.linear {
                    if error.is_none() {
                        link.last_synced_at = Some(now);
                    }
                    link.last_sync_error = error;
                }
            }
        }
        Ok(Made::Nothing)
    }
}

fn milestone(
    draft: &mut Draft<'_>,
    board: BoardId,
    mission: MissionId,
    result: MilestoneResult,
) -> Result<(), CommandError> {
    let mission = draft.mission_mut(board, mission)?;
    match result {
        MilestoneResult::Deleted => mission.milestone_was_deleted(),
        MilestoneResult::Created(link) => {
            mission.linear = Some(link);
            mission.linear_note = None;
        }
        MilestoneResult::Merged {
            title,
            goal,
            name_now,
            goal_now,
            url,
            updated_at,
        } => {
            if mission.title == title {
                mission.title.clone_from(&name_now);
            }
            if mission.goal == goal {
                mission.goal.clone_from(&goal_now);
            }
            if let Some(link) = &mut mission.linear {
                link.pushed_name = name_now;
                link.pushed_goal = goal_now;
                link.url = url.or(link.url.take());
                link.remote_updated_at = updated_at.or(link.remote_updated_at);
            }
        }
    }
    Ok(())
}

fn issues(draft: &mut Draft<'_>, id: BoardId, pass: &SyncPass) -> Result<Made, CommandError> {
    let board = draft.board(id)?.clone();
    let boards: Vec<_> = draft.work.boards.iter().map(|b| b.id).collect();
    let mut snapshot = agreed(draft.work.linear_sync.get(&id).map(|s| &**s));
    let (now, zone, seed) = (draft.now, draft.zone, &mut *draft.seed);
    // Besides the board's own cards, the ones the plan is about that went to another board meanwhile.
    let (named, new) = about(&pass.plan);
    let takes = |c: &Card| {
        let is_synced_there = || c.linear.as_ref().is_some_and(|l| new.contains(&l.issue_id));
        c.board_id == id || named.contains(&c.id) || is_synced_there()
    };
    let applied = draft.work.cards.edit_some(takes, |cards| {
        let world = World {
            board: &board,
            boards: &boards,
            now,
            zone,
            new_id: &mut || seed.bytes(),
        };
        apply(&pass.plan, &pass.executed, cards, &mut snapshot, world)
    });
    let kept: AgreedIssues = snapshot.into_iter().map(keep).collect();
    draft.work.linear_sync.insert(id, kept.into());
    Ok(Made::Refused(applied.refused))
}

/// The cards a plan is about, and the issues it makes a card of unless one has them.
fn about(plan: &Plan) -> (BTreeSet<CardId>, BTreeSet<LinearIssueId>) {
    let (mut cards, mut issues) = (BTreeSet::new(), BTreeSet::new());
    for op in &plan.ops {
        match op {
            Op::PullNew { issue, .. } => {
                issues.insert(issue.id.clone());
            }
            Op::Conflict { card, .. }
            | Op::RemoveCard { card }
            | Op::ArchiveIssue { card, .. }
            | Op::CreateIssue { card, .. }
            | Op::Update { card, .. }
            | Op::Rehome { card, .. }
            | Op::SetMilestone { card, .. }
            | Op::SetAssignee { card, .. }
            | Op::PullChange { card, .. } => {
                cards.insert(card.id);
            }
        }
    }
    (cards, issues)
}

/// The fields both sides agreed on last time, as [`clawban_integrations::linear::sync::plan()`] wants them.
pub fn agreed(kept: Option<&AgreedIssues>) -> Snapshot {
    let issues = kept.into_iter().flatten();
    let read = issues.map(|(id, issue)| {
        let fields = IssueFields {
            title: issue.title.clone(),
            description: issue.description.clone(),
            priority: issue.priority,
            // One that isn't a day counts as none: the merge then goes by what the two sides say.
            due: issue.due.as_deref().and_then(|day| day.parse().ok()),
            state: issue.state.clone(),
        };
        (id.clone(), fields)
    });
    read.collect()
}

fn keep((id, fields): (LinearIssueId, IssueFields)) -> (LinearIssueId, AgreedIssue) {
    let issue = AgreedIssue {
        title: fields.title,
        description: fields.description,
        priority: fields.priority,
        due: fields.due.map(|day| day.to_string()),
        state: fields.state,
    };
    (id, issue)
}
