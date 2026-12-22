//! Making a plan's changes in Linear.

use clawban_domain::ids::{CardId, LinearIssueId};

use super::FieldValue;
use super::plan::{Op, Plan};
use crate::linear::LinearError;
use crate::linear::api::{IssuePatch, IssueWriter, SavedIssue};

/// What came of an operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to do in Linear.
    Local,
    Saved(SavedIssue),
    Archived,
    /// Linear won't have it.
    Refused(LinearError),
    /// The pass stopped before it, or at it; the next one tries again.
    NotRun,
}

/// What came of a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executed {
    /// One for each of the plan's operations.
    pub(super) outcomes: Vec<Outcome>,
    /// Why it stopped early: Linear couldn't be reached, or wants to be left alone for now.
    pub stopped: Option<LinearError>,
}

impl Executed {
    /// The outcome of each operation, in the plan's order.
    pub fn outcomes(&self) -> &[Outcome] {
        &self.outcomes
    }
}

/// The issue an operation updates, and what it changes there.
fn update(op: &Op) -> Option<(CardId, &LinearIssueId, IssuePatch)> {
    let mut patch = IssuePatch::default();
    let (card, issue) = match op {
        Op::Update { card, issue, to } => {
            match to.clone() {
                FieldValue::Title(title) => patch.title = Some(title),
                FieldValue::Description(description) => patch.description = Some(description),
                FieldValue::Priority(priority) => patch.priority = Some(priority),
                FieldValue::Due(due) => patch.due = Some(due),
                FieldValue::State(state) => patch.state = Some(state),
            }
            (card, issue)
        }
        Op::Rehome {
            card,
            issue,
            team,
            project,
        } => {
            patch.team = Some(team.clone());
            patch.project.clone_from(project);
            (card, issue)
        }
        Op::SetMilestone { card, issue, to } => {
            patch.milestone = Some(to.clone());
            (card, issue)
        }
        _ => return None,
    };
    Some((card.id, issue, patch))
}

fn combine(a: IssuePatch, b: IssuePatch) -> IssuePatch {
    IssuePatch {
        title: b.title.or(a.title),
        description: b.description.or(a.description),
        priority: b.priority.or(a.priority),
        due: b.due.or(a.due),
        state: b.state.or(a.state),
        team: b.team.or(a.team),
        project: b.project.or(a.project),
        milestone: b.milestone.or(a.milestone),
    }
}

/// Makes the plan's changes through `linear`, one request per card. A change Linear refuses doesn't hold up the rest;
/// any other error stops the pass.
pub fn execute(plan: &Plan, linear: &dyn IssueWriter) -> Executed {
    let outcome = |op: &Op| {
        if op.is_push() {
            Outcome::NotRun
        } else {
            Outcome::Local
        }
    };
    let mut outcomes: Vec<_> = plan.ops.iter().map(outcome).collect();
    let mut stopped = None;
    for (index, op) in plan.ops.iter().enumerate() {
        if outcomes[index] != Outcome::NotRun {
            continue;
        }
        let mut together = vec![index];
        let result = match op {
            Op::ArchiveIssue { issue, .. } => {
                linear.archive_issue(issue).map(|()| Outcome::Archived)
            }
            Op::CreateIssue { draft, .. } => linear.create_issue(draft).map(Outcome::Saved),
            _ => {
                let Some((card, issue, mut patch)) = update(op) else {
                    continue;
                };
                for (later, op) in plan.ops.iter().enumerate().skip(index + 1) {
                    if let Some((_, _, more)) = update(op).filter(|(c, ..)| *c == card) {
                        patch = combine(patch, more);
                        together.push(later);
                    }
                }
                linear.update_issue(issue, &patch).map(Outcome::Saved)
            }
        };
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) if error.is_refusal() => Outcome::Refused(error),
            Err(error) => {
                stopped = Some(error);
                break;
            }
        };
        for index in together {
            outcomes[index] = outcome.clone();
        }
    }
    Executed { outcomes, stopped }
}
