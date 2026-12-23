//! A pretend Linear, and a board beside it.

use std::cell::{Cell, RefCell};

use clawban_domain::board::Board;
use clawban_domain::card::{Card, Priority};
use clawban_domain::ids::{ColumnId, LinearIssueId, LinearMilestoneId};
use clawban_domain::mission::model::Mission;
use clawban_domain::time::{Span, Timestamp};

use super::{Applied, Executed, Local, Plan, Snapshot, World, apply, execute, plan};
use crate::linear::LinearError;
use crate::linear::api::{IssueDraft, IssuePatch, IssueWriter, SavedIssue};
use crate::linear::dates::UTC;
use crate::linear::fixtures::{at, ids, linear_board, now};
use crate::linear::model::{Issue, IssueMilestone, Listing};

pub(super) fn issue(number: u32, title: &str, state: &str) -> Issue {
    Issue {
        id: LinearIssueId::new(number.to_string()),
        identifier: format!("ENG-{number}"),
        title: title.to_owned(),
        description: String::new(),
        priority: Priority::None,
        url: format!("https://linear.app/acme/issue/ENG-{number}/x"),
        updated_at: Some(at("2026-12-01T10:00:00Z")),
        due: "2026-12-25".parse().ok(),
        sort_order: Some(1.0),
        archived: false,
        state: state.into(),
        project: None,
        labels: vec!["bug".to_owned()],
        parent: None,
        assignee: None,
        milestone: IssueMilestone::Reported(None),
    }
}

/// Linear in memory. Each write moves its clock on.
#[derive(Default)]
pub(super) struct FakeLinear {
    pub issues: RefCell<Vec<Issue>>,
    pub writes: RefCell<Vec<IssuePatch>>,
    /// Answers every write with this.
    pub error: Option<LinearError>,
    pub clock: Cell<i64>,
    pub created: Cell<u32>,
}

impl FakeLinear {
    pub fn with(issues: Vec<Issue>) -> Self {
        Self {
            issues: RefCell::new(issues),
            ..Self::default()
        }
    }

    fn tick(&self) -> Timestamp {
        self.clock.set(self.clock.get() + 1);
        at("2026-12-02T10:00:00Z") + Span::minutes(self.clock.get())
    }

    /// Someone changes an issue in Linear.
    pub fn edit(&self, number: u32, change: impl FnOnce(&mut Issue)) {
        let updated_at = self.tick();
        let mut issues = self.issues.borrow_mut();
        let id = LinearIssueId::new(number.to_string());
        let issue = issues.iter_mut().find(|i| i.id == id).unwrap();
        change(issue);
        issue.updated_at = Some(updated_at);
    }

    pub fn get(&self, number: u32) -> Issue {
        let id = LinearIssueId::new(number.to_string());
        let issues = self.issues.borrow();
        issues.iter().find(|i| i.id == id).unwrap().clone()
    }

    pub fn listing(&self) -> Listing<Issue> {
        Listing {
            items: self.issues.borrow().clone(),
            is_complete: true,
        }
    }
}

fn saved(issue: &Issue) -> SavedIssue {
    SavedIssue {
        id: issue.id.clone(),
        identifier: issue.identifier.clone(),
        url: issue.url.clone(),
        updated_at: issue.updated_at,
        kept: Some((issue.title.clone(), issue.description.clone())),
    }
}

impl IssueWriter for FakeLinear {
    fn create_issue(&self, draft: &IssueDraft) -> Result<SavedIssue, LinearError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let number = 100 + self.created.get();
        self.created.set(self.created.get() + 1);
        let state = draft.state.as_ref().map_or("s-todo", |s| s.as_str());
        let issue = Issue {
            description: draft.description.clone(),
            priority: draft.priority,
            due: draft.due,
            labels: Vec::new(),
            updated_at: Some(self.tick()),
            milestone: IssueMilestone::Reported(draft.milestone.clone()),
            ..issue(number, &draft.title, state)
        };
        self.issues.borrow_mut().push(issue.clone());
        Ok(saved(&issue))
    }

    fn update_issue(
        &self,
        id: &LinearIssueId,
        patch: &IssuePatch,
    ) -> Result<SavedIssue, LinearError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        self.writes.borrow_mut().push(patch.clone());
        let updated_at = self.tick();
        let mut issues = self.issues.borrow_mut();
        let Some(issue) = issues.iter_mut().find(|i| i.id == *id) else {
            return Err(LinearError::NoIssue(id.to_string()));
        };
        let patch = patch.clone();
        issue.updated_at = Some(updated_at);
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

    fn archive_issue(&self, id: &LinearIssueId) -> Result<(), LinearError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        self.issues.borrow_mut().retain(|i| i.id != *id);
        Ok(())
    }
}

/// This side.
pub(super) struct Side {
    pub board: Board,
    pub cards: Vec<Card>,
    pub missions: Vec<Mission>,
    pub confirmed: Vec<LinearMilestoneId>,
    pub base: Snapshot,
    edits: i64,
    next_id: Box<dyn FnMut() -> [u8; 16]>,
}

impl Side {
    pub fn new() -> Self {
        let mut next_id = ids();
        // Past the board's columns.
        for _ in 0..50 {
            next_id();
        }
        Self {
            board: linear_board(None),
            cards: Vec::new(),
            missions: Vec::new(),
            confirmed: Vec::new(),
            base: Snapshot::new(),
            edits: 0,
            next_id: Box::new(next_id),
        }
    }

    /// Synced once with `linear`.
    pub fn synced(linear: &FakeLinear) -> Self {
        let mut side = Self::new();
        side.pass(linear);
        side
    }

    pub fn plan(&self, remote: &Listing<Issue>) -> Plan {
        let local = Local {
            board: &self.board,
            cards: &self.cards,
            missions: &self.missions,
            confirmed: &self.confirmed,
            zone: &UTC,
        };
        plan(&local, remote, &self.base)
    }

    pub fn apply(&mut self, plan: &Plan, executed: &Executed) -> Applied {
        let world = World {
            board: &self.board,
            boards: &[self.board.id],
            now: now(),
            zone: &UTC,
            new_id: &mut self.next_id,
        };
        apply(plan, executed, &mut self.cards, &mut self.base, world)
    }

    /// Plan, execute, apply.
    pub fn pass(&mut self, linear: &FakeLinear) -> (Plan, Applied) {
        let plan = self.plan(&linear.listing());
        let executed = execute(&plan, linear);
        let applied = self.apply(&plan, &executed);
        (plan, applied)
    }

    /// The user changes a card, as the store records it.
    pub fn edit(&mut self, index: usize, change: impl FnOnce(&mut Card)) {
        self.edits += 1;
        let card = &mut self.cards[index];
        change(card);
        // The store never marks one that syncs with nothing.
        card.dirty = !card.local_only;
        card.updated_at = now() + Span::minutes(self.edits);
    }

    pub fn add(&mut self, title: &str) -> usize {
        let id = clawban_domain::ids::CardId::random_from((self.next_id)());
        let card = Card::new(id, self.board.id, self.column("s-todo"), title, now());
        self.cards.push(card);
        self.cards.len() - 1
    }

    pub fn column(&self, state: &str) -> ColumnId {
        let state = Some(state.into());
        let mut columns = self.board.columns.iter();
        columns.find(|c| c.linear_state_id == state).unwrap().id
    }
}

pub(super) fn labels(plan: &Plan) -> Vec<String> {
    plan.ops.iter().map(super::Op::label).collect()
}
