//! Bringing the cards up to date after a pass.

use std::collections::{BTreeMap, BTreeSet};

use clawban_domain::board::Board;
use clawban_domain::card::{Card, LinearIssueLink};
use clawban_domain::ids::{BoardId, CardId, ColumnId, LinearIssueId};
use clawban_domain::time::Timestamp;

use super::columns::enter_column;
use super::execute::{Executed, Outcome};
use super::plan::{CardRef, Change, Op, Plan};
use super::{Field, FieldValue, IssueFields, Snapshot};
use crate::linear::api::{IssueDraft, SavedIssue};
use crate::linear::dates::LocalTime;
use crate::linear::model::{Issue, IssueMilestone};

/// What [`apply`] works with besides the plan.
pub struct World<'a> {
    pub board: &'a Board,
    /// Every board there is: a card Linear won't move goes back only to one that still exists.
    pub boards: &'a [BoardId],
    pub now: Timestamp,
    pub zone: &'a dyn LocalTime,
    /// Random bytes for a new card's id.
    pub new_id: &'a mut dyn FnMut() -> [u8; 16],
}

/// What the user should hear about a pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// Changes Linear refused, and what became of them.
    pub refused: Vec<String>,
}

/// Brings `cards` (every board's, as they are now) and `snapshot` up to date with what was done. A card the user edited
/// since the plan was made keeps that edit, and stays marked for the next pass.
pub fn apply<'a>(
    plan: &'a Plan,
    executed: &Executed,
    cards: &'a mut Vec<Card>,
    snapshot: &'a mut Snapshot,
    world: World<'a>,
) -> Applied {
    let edited = cards
        .iter()
        .filter(|c| plan.as_of.get(&c.id) != Some(&c.updated_at))
        .map(|c| c.id)
        .collect();
    let mut applier = Applier {
        plan,
        cards,
        snapshot,
        world,
        edited,
        pushed: BTreeMap::new(),
        unsettled: BTreeSet::new(),
        told: BTreeSet::new(),
        applied: Applied::default(),
    };
    for (op, outcome) in plan.ops.iter().zip(&executed.outcomes) {
        applier.one(op, outcome);
    }
    applier.agree();
    applier.applied
}

struct Applier<'a> {
    plan: &'a Plan,
    cards: &'a mut Vec<Card>,
    snapshot: &'a mut Snapshot,
    world: World<'a>,
    /// Cards edited while Linear was being asked.
    edited: BTreeSet<CardId>,
    /// What each issue took over, and when.
    pushed: BTreeMap<LinearIssueId, (Vec<FieldValue>, Option<Timestamp>)>,
    /// Issues with a push that wasn't made.
    unsettled: BTreeSet<LinearIssueId>,
    /// Cards whose refusal was reported: one request carries several operations.
    told: BTreeSet<CardId>,
    applied: Applied,
}

fn link(saved: &SavedIssue, old: Option<&LinearIssueLink>) -> LinearIssueLink {
    let new = LinearIssueLink::new(saved.id.clone(), &saved.identifier, &saved.url);
    LinearIssueLink {
        remote_updated_at: saved.updated_at,
        pinned_state_id: old.and_then(|l| l.pinned_state_id.clone()),
        assignee: old.and_then(|l| l.assignee.clone()),
        milestone_id: old.and_then(|l| l.milestone_id.clone()),
        ..new
    }
}

fn fields_of(draft: &IssueDraft) -> IssueFields {
    IssueFields {
        title: draft.title.clone(),
        description: draft.description.clone(),
        priority: draft.priority,
        due: draft.due,
        state: draft.state.clone(),
    }
}

/// The value as Linear kept it: it tidies text.
fn kept(value: &FieldValue, saved: &SavedIssue) -> FieldValue {
    match (value, &saved.kept) {
        (FieldValue::Title(_), Some((title, _))) => FieldValue::Title(title.clone()),
        (FieldValue::Description(_), Some((_, text))) => FieldValue::Description(text.clone()),
        _ => value.clone(),
    }
}

impl Applier<'_> {
    fn one(&mut self, op: &Op, outcome: &Outcome) {
        match (op, outcome) {
            (Op::Conflict { .. }, _) => {}
            (Op::PullNew { issue, mission }, _) => {
                let is_taken = |c: &Card| {
                    let link = c.linear.as_ref();
                    link.is_some_and(|l| l.issue_id == issue.id)
                };
                if !self.cards.iter().any(is_taken) {
                    let mut card = self.new_card(issue);
                    card.mission_id = *mission;
                    self.cards.push(card);
                }
            }
            (Op::RemoveCard { card }, _) => {
                // Not if something about it is still open: an edit, or a push that wasn't made.
                let is_open = |c: &Card| {
                    let link = c.linear.as_ref();
                    self.edited.contains(&c.id)
                        || c.local_only
                        || link.is_some_and(|l| self.unsettled.contains(&l.issue_id))
                };
                self.cards
                    .retain(|c| c.id != card.id || !c.pending_archive && is_open(c));
            }
            (Op::ArchiveIssue { card, issue }, outcome) => self.archived(card, issue, outcome),
            (Op::CreateIssue { card, draft }, outcome) => self.created(card, draft, outcome),
            (Op::Update { card, issue, .. }, outcome)
            | (Op::Rehome { card, issue, .. }, outcome)
            | (Op::SetMilestone { card, issue, .. }, outcome) => match outcome {
                Outcome::Saved(saved) => self.saved(op, card, saved),
                Outcome::Refused(why) => self.refused(card, issue, &why.to_string()),
                _ => {
                    self.unsettled.insert(issue.clone());
                }
            },
            (Op::SetAssignee { card, to }, _) => {
                if let Some(link) = self.card(card.id).and_then(|c| c.linear.as_mut()) {
                    link.assignee.clone_from(to);
                }
            }
            (Op::PullChange { card, changes }, _) => {
                if !self.edited.contains(&card.id) {
                    for change in changes {
                        self.pull(card.id, change);
                    }
                }
            }
        }
    }

    fn card(&mut self, id: CardId) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.id == id)
    }

    fn column_with(&self, state: &clawban_domain::ids::LinearStateId) -> Option<ColumnId> {
        let mut columns = self.world.board.columns.iter();
        let column = columns.find(|c| c.linear_state_id.as_ref() == Some(state));
        column.map(|c| c.id)
    }

    fn top(&self, column: ColumnId) -> f64 {
        let board = self.world.board.id;
        let cards = self.cards.iter();
        let inside = cards.filter(|c| c.board_id == board && c.column_id == column);
        let first = inside.map(|c| c.sort_order).reduce(f64::min);
        first.unwrap_or(1.0) - 1.0
    }

    fn new_card(&mut self, issue: &Issue) -> Card {
        let board = self.world.board;
        let shown = board.columns.iter().find(|c| !c.hidden);
        let fallback = shown.or(board.columns.first()).map(|c| c.id);
        let column = self.column_with(&issue.state).or(fallback);
        // A board without states was never reconciled; the next pass gives the card a column.
        let column = column.unwrap_or(ColumnId::from_bytes([0; 16]));
        let id = CardId::random_from((self.world.new_id)());
        let mut card = Card::new(id, board.id, column, &issue.title, self.world.now);
        card.sort_order = issue.sort_order.unwrap_or_else(|| self.top(column));
        card.notes.clone_from(&issue.description);
        card.priority = issue.priority;
        card.due_date = issue.due.map(|d| d.noon(self.world.zone));
        card.labels.clone_from(&issue.labels);
        card.updated_at = issue.updated_at.unwrap_or(self.world.now);
        card.parent_identifier = issue.parent.as_ref().map(|p| p.identifier.clone());
        card.linear = Some(LinearIssueLink {
            remote_updated_at: issue.updated_at,
            assignee: issue.assignee.clone(),
            milestone_id: match &issue.milestone {
                IssueMilestone::Reported(milestone) => milestone.clone(),
                IssueMilestone::Unreported => None,
            },
            ..LinearIssueLink::new(issue.id.clone(), &issue.identifier, &issue.url)
        });
        card
    }

    fn archived(&mut self, card: &CardRef, issue: &LinearIssueId, outcome: &Outcome) {
        let is_gone = self.plan.saw_everything && !self.plan.seen.contains_key(issue);
        match outcome {
            Outcome::Archived => self.cards.retain(|c| c.id != card.id),
            Outcome::Refused(_) if is_gone => self.cards.retain(|c| c.id != card.id),
            Outcome::Refused(why) => {
                if let Some(back) = self.card(card.id) {
                    back.pending_archive = false;
                }
                self.applied.refused.push(format!(
                    "{}: Linear wouldn't archive it ({why}), so the card is back.",
                    card.name
                ));
            }
            _ => {}
        }
    }

    fn created(&mut self, card: &CardRef, draft: &IssueDraft, outcome: &Outcome) {
        let is_edited = self.edited.contains(&card.id);
        match outcome {
            Outcome::Saved(saved) => {
                let mut base = fields_of(draft);
                for field in [Field::Title, Field::Description] {
                    if let Some(value) = base.get(field) {
                        base.set(kept(&value, saved));
                    }
                }
                self.snapshot.insert(saved.id.clone(), base);
                if let Some(card) = self.card(card.id) {
                    let mut link = link(saved, card.linear.as_ref());
                    link.milestone_id.clone_from(&draft.milestone);
                    card.linear = Some(link);
                    card.dirty &= is_edited;
                }
            }
            Outcome::Refused(why) => {
                if let Some(card) = self.card(card.id) {
                    card.dirty &= is_edited;
                }
                self.applied.refused.push(format!(
                    "{}: Linear wouldn't make a ticket for it ({why}). Edit the card to try again.",
                    card.name
                ));
            }
            _ => {}
        }
    }

    fn saved(&mut self, op: &Op, card: &CardRef, saved: &SavedIssue) {
        let is_edited = self.edited.contains(&card.id);
        let pushed = self.pushed.entry(saved.id.clone()).or_default();
        pushed.1 = saved.updated_at;
        if let Op::Update { to, .. } = op {
            pushed.0.push(kept(to, saved));
        }
        let Some(card) = self.card(card.id) else {
            return;
        };
        let mut link = link(saved, card.linear.as_ref());
        match op {
            Op::Update { to, .. } if to.field() == Field::State => link.pinned_state_id = None,
            Op::Rehome { .. } => card.rehome = None,
            Op::SetMilestone { to, .. } => link.milestone_id.clone_from(to),
            _ => {}
        }
        card.linear = Some(link);
        card.dirty &= is_edited;
    }

    /// Linear won't have the card's change: the card goes back to what Linear has, and the user is told.
    fn refused(&mut self, card: &CardRef, issue: &LinearIssueId, why: &str) {
        if !self.told.insert(card.id) {
            return;
        }
        let ops = || {
            let ops = self.plan.ops.iter();
            ops.filter(|op| op.is_push() && op.card().is_some_and(|c| c.id == card.id))
        };
        if ops().all(|op| matches!(op, Op::SetMilestone { .. })) {
            self.applied.refused.push(format!(
                "{}: couldn't move it to its mission's Linear milestone ({why}).",
                card.name
            ));
            return;
        }
        if self.edited.contains(&card.id) {
            // The newer edit is sent next time; there is nothing to undo yet.
            self.unsettled.insert(issue.clone());
            return;
        }
        let theirs = self.plan.seen.get(issue).map(|seen| seen.fields.clone());
        let undo: Vec<_> = ops()
            .filter_map(|op| match op {
                Op::Update { to, .. } => theirs.as_ref()?.get(to.field()),
                _ => None,
            })
            .collect();
        let is_gone = self.plan.saw_everything && theirs.is_none();
        let id = card.id;
        let boards = self.world.boards;
        let Some(ours) = self.card(id) else {
            return;
        };
        ours.dirty = false;
        let from = ours.rehome.take();
        let what = if let Some(from) = from.filter(|f| boards.contains(&f.from_board_id)) {
            ours.board_id = from.from_board_id;
            ours.column_id = from.from_column_id;
            if let Some(link) = &mut ours.linear {
                // Its board takes everything from Linear again.
                link.remote_updated_at = None;
            }
            "so the card went back to its board"
        } else if is_gone {
            // Nothing to go back to, and removing the card would lose the edit.
            ours.linear = None;
            ours.local_only = true;
            "so the card stays here without a ticket"
        } else {
            "so it was undone"
        };
        self.applied.refused.push(format!(
            "{}: Linear refused the change ({why}), {what}.",
            card.name
        ));
        for value in undo {
            self.pull(id, &Change::Field(value));
        }
    }

    fn pull(&mut self, id: CardId, change: &Change) {
        let (now, zone, board) = (self.world.now, self.world.zone, self.world.board);
        let column = match change {
            Change::Field(FieldValue::State(state)) => self.column_with(state),
            _ => None,
        };
        let column = column.map(|column| (column, self.top(column)));
        let plan = self.plan;
        let Some(card) = self.card(id) else {
            return;
        };
        match change {
            Change::Field(FieldValue::Title(title)) => card.title.clone_from(title),
            Change::Field(FieldValue::Description(text)) => {
                card.notes.clone_from(text);
                // The user didn't type this, so a leading slash in it is no command of theirs.
                card.allow_slash_passthrough = false;
            }
            Change::Field(FieldValue::Priority(priority)) => card.priority = *priority,
            Change::Field(FieldValue::Due(due)) => card.due_date = due.map(|d| d.noon(zone)),
            Change::Field(FieldValue::State(_)) => {
                if let Some((column, top)) = column.filter(|(c, _)| *c != card.column_id) {
                    let by = "Linear sync (the ticket's status changed in Linear)";
                    enter_column(card, board, column, top, by, now);
                }
            }
            Change::Labels(labels) => card.labels.clone_from(labels),
            Change::Parent(parent) => {
                card.parent_identifier.clone_from(parent);
                card.parent_card_id = None;
            }
            Change::Pin(state) => {
                if let Some(link) = &mut card.linear {
                    link.pinned_state_id.clone_from(state);
                }
            }
            Change::Milestone(milestone, mission) => {
                card.mission_id = *mission;
                if let Some(link) = &mut card.linear {
                    link.milestone_id.clone_from(milestone);
                }
            }
            Change::Address(identifier, url) => {
                if let Some(link) = &mut card.linear {
                    link.identifier.clone_from(identifier);
                    link.url.clone_from(url);
                }
            }
        }
        if matches!(change, Change::Field(_)) {
            let issue = card
                .linear
                .as_ref()
                .and_then(|l| plan.seen.get(&l.issue_id));
            card.updated_at = issue.and_then(|i| i.updated_at).unwrap_or(now);
        }
    }

    /// Records what both sides agree on now.
    fn agree(&mut self) {
        let here = self.world.board.id;
        for card in self.cards.iter_mut().filter(|c| c.board_id == here) {
            let Some(link) = &mut card.linear else {
                continue;
            };
            let seen = self.plan.seen.get(&link.issue_id);
            let pushed = self.pushed.get(&link.issue_id);
            // An edited card took over nothing from Linear, and a push that wasn't made leaves both sides apart: there
            // the old agreement stands, but for what was sent.
            let is_open = self.edited.contains(&card.id) || self.unsettled.contains(&link.issue_id);
            card.dirty &= is_open;
            let old = self.snapshot.get(&link.issue_id);
            let base = if is_open {
                old.cloned()
            } else {
                if let Some(seen) = seen.filter(|_| pushed.is_none()) {
                    link.remote_updated_at = seen.updated_at;
                }
                seen.map(|s| s.fields.clone()).or(old.cloned())
            };
            let Some(mut base) = base else { continue };
            for value in pushed.iter().flat_map(|p| &p.0) {
                base.set(value.clone());
            }
            self.snapshot.insert(link.issue_id.clone(), base);
        }
        let linked = self.cards.iter().filter(|c| c.board_id == here);
        let linked: BTreeSet<_> = linked
            .filter_map(|c| Some(c.linear.as_ref()?.issue_id.clone()))
            .collect();
        self.snapshot.retain(|issue, _| linked.contains(issue));
    }
}
