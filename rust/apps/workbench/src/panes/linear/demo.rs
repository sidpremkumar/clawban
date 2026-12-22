//! An invented board and an invented Linear with the same issues. Either side can be edited; [`Demo::apply`] runs the
//! real sync between them.

use std::cell::{Cell, RefCell};

use clawban_domain::board::column::{LinearState, LinearStateKind};
use clawban_domain::board::{Board, LinearLink};
use clawban_domain::card::{Card, Priority};
use clawban_domain::ids::{BoardId, CardId, LinearIssueId, LinearStateId};
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::api::{IssueDraft, IssuePatch, IssueWriter, SavedIssue};
use clawban_integrations::linear::dates::UTC;
use clawban_integrations::linear::model::{Issue, IssueMilestone, Listing, WorkflowState};
use clawban_integrations::linear::sync::columns::reconcile;
use clawban_integrations::linear::sync::{Local, Plan, Snapshot, World, apply, execute, plan};

const STATES: [(&str, LinearStateKind); 4] = [
    ("Todo", LinearStateKind::Unstarted),
    ("In Progress", LinearStateKind::Started),
    ("In Review", LinearStateKind::Started),
    ("Done", LinearStateKind::Completed),
];

/// Title and state of the issues both sides start with.
const ISSUES: [(&str, usize); 3] = [
    ("Trail map loads twice", 1),
    ("Add elevation chart", 0),
    ("Export as GPX", 2),
];

/// Linear, in memory.
struct Remote {
    issues: RefCell<Vec<Issue>>,
    now: Cell<Timestamp>,
}

impl Remote {
    fn tick(&self) -> Timestamp {
        self.now.set(self.now.get() + Span::minutes(1));
        self.now.get()
    }

    fn add(&self, title: &str, state: LinearStateId) -> Issue {
        let mut issues = self.issues.borrow_mut();
        let identifier = format!("TRL-{}", issues.len() + 1);
        let issue = Issue {
            id: LinearIssueId::new(identifier.clone()),
            url: format!("https://linear.app/trail-app/issue/{identifier}"),
            identifier,
            title: title.to_owned(),
            description: String::new(),
            priority: Priority::None,
            updated_at: Some(self.tick()),
            due: None,
            sort_order: None,
            archived: false,
            state,
            project: None,
            labels: Vec::new(),
            parent: None,
            assignee: None,
            milestone: IssueMilestone::Reported(None),
        };
        issues.push(issue.clone());
        issue
    }

    fn edit(&self, id: &LinearIssueId, change: impl FnOnce(&mut Issue)) -> Option<Issue> {
        let updated_at = self.tick();
        let mut issues = self.issues.borrow_mut();
        let issue = issues.iter_mut().find(|i| i.id == *id)?;
        change(issue);
        issue.updated_at = Some(updated_at);
        Some(issue.clone())
    }
}

fn saved(issue: Issue) -> SavedIssue {
    SavedIssue {
        id: issue.id,
        identifier: issue.identifier,
        url: issue.url,
        updated_at: issue.updated_at,
        kept: Some((issue.title, issue.description)),
    }
}

impl IssueWriter for Remote {
    fn create_issue(&self, draft: &IssueDraft) -> Result<SavedIssue, LinearError> {
        let state = draft.state.clone().unwrap_or_else(|| state_id(0));
        Ok(saved(self.add(&draft.title, state)))
    }

    /// The sample only changes titles and states.
    fn update_issue(
        &self,
        id: &LinearIssueId,
        patch: &IssuePatch,
    ) -> Result<SavedIssue, LinearError> {
        let issue = self.edit(id, |issue| {
            if let Some(title) = &patch.title {
                issue.title.clone_from(title);
            }
            if let Some(state) = &patch.state {
                issue.state = state.clone();
            }
        });
        issue
            .map(saved)
            .ok_or_else(|| LinearError::NoIssue(id.to_string()))
    }

    fn archive_issue(&self, id: &LinearIssueId) -> Result<(), LinearError> {
        self.edit(id, |issue| issue.archived = true);
        Ok(())
    }
}

/// An edit on one side, to the card or issue at this place in its list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    RenameCard(usize),
    MoveCard(usize),
    AddCard,
    RenameIssue(usize),
    MoveIssue(usize),
    AddIssue,
}

/// Both sides, and what they agreed on last.
pub struct Demo {
    pub board: Board,
    pub cards: Vec<Card>,
    base: Snapshot,
    remote: Remote,
    /// Makes new cards' ids, the same on every run.
    seed: u128,
    edits: usize,
}

impl Demo {
    /// In sync.
    pub fn new() -> Self {
        let now = Timestamp::from_unix(1_790_000_000);
        let mut seed = 0;
        let mut board = Board::new(BoardId::from_bytes([9; 16]), "Trail App", Vec::new(), now);
        board.linear = Some(LinearLink {
            team_id: "trail".into(),
            team_key: "TRL".to_owned(),
            team_name: "Trail App".to_owned(),
            project_id: None,
            project_name: None,
            last_synced_at: None,
            last_sync_error: None,
        });
        let states = STATES
            .iter()
            .zip(0..)
            .map(|((name, kind), i)| WorkflowState {
                state: LinearState {
                    id: state_id(i),
                    name: (*name).to_owned(),
                    kind: *kind,
                },
                position: 0.0,
                color: None,
            });
        let states: Vec<_> = states.collect();
        reconcile(&mut board, &mut [], &states, now, || next(&mut seed));
        let remote = Remote {
            issues: RefCell::default(),
            now: Cell::new(now),
        };
        for (title, state) in ISSUES {
            remote.add(title, state_id(state));
        }
        let mut demo = Self {
            board,
            cards: Vec::new(),
            base: Snapshot::new(),
            remote,
            seed,
            edits: 0,
        };
        demo.apply();
        demo
    }

    /// Linear's issues, as a pass reads them.
    pub fn issues(&self) -> Vec<Issue> {
        self.remote.issues.borrow().clone()
    }

    pub fn plan(&self) -> Plan {
        let local = Local {
            board: &self.board,
            cards: &self.cards,
            missions: &[],
            confirmed: &[],
            zone: &UTC,
        };
        let remote = Listing {
            items: self.issues(),
            is_complete: true,
        };
        plan(&local, &remote, &self.base)
    }

    /// Carries the plan out on both sides. Returns how many operations it had.
    pub fn apply(&mut self) -> usize {
        let plan = self.plan();
        let executed = execute(&plan, &self.remote);
        let world = World {
            board: &self.board,
            boards: &[self.board.id],
            now: self.remote.tick(),
            zone: &UTC,
            new_id: &mut || next(&mut self.seed),
        };
        apply(&plan, &executed, &mut self.cards, &mut self.base, world);
        plan.ops.len()
    }

    pub fn act(&mut self, act: Act) {
        self.edits += 1;
        let edits = self.edits;
        match act {
            Act::RenameCard(i) => self.edit_card(i, |card, _| rename(&mut card.title, edits)),
            Act::MoveCard(i) => self.edit_card(i, |card, board| {
                let columns = &board.columns;
                let at = columns.iter().position(|c| c.id == card.column_id);
                let to = at.map_or(0, |at| (at + 1) % columns.len());
                if let Some(to) = columns.get(to) {
                    card.column_id = to.id;
                }
            }),
            Act::AddCard => {
                let id = CardId::random_from(next(&mut self.seed));
                if let Some(column) = self.board.columns.first() {
                    let title = format!("New card {edits}");
                    let now = self.remote.tick();
                    let mut card = Card::new(id, self.board.id, column.id, title, now);
                    card.dirty = true;
                    self.cards.push(card);
                }
            }
            Act::RenameIssue(i) => self.edit_issue(i, |issue| rename(&mut issue.title, edits)),
            Act::MoveIssue(i) => self.edit_issue(i, |issue| {
                let at = (0..STATES.len()).find(|at| state_id(*at) == issue.state);
                issue.state = state_id(at.map_or(0, |at| (at + 1) % STATES.len()));
            }),
            Act::AddIssue => {
                self.remote.add(&format!("New issue {edits}"), state_id(0));
            }
        }
    }

    /// As the store records it: the card is marked for the next pass.
    fn edit_card(&mut self, i: usize, change: impl FnOnce(&mut Card, &Board)) {
        if let Some(card) = self.cards.get_mut(i) {
            change(card, &self.board);
            card.dirty = true;
            card.updated_at = self.remote.tick();
        }
    }

    fn edit_issue(&self, i: usize, change: impl FnOnce(&mut Issue)) {
        let id = self.remote.issues.borrow().get(i).map(|i| i.id.clone());
        if let Some(id) = id {
            self.remote.edit(&id, change);
        }
    }
}

/// The name of a state.
pub fn state_name(id: &LinearStateId) -> &'static str {
    let at = (0..STATES.len()).find(|at| state_id(*at) == *id);
    at.map_or("Unknown", |at| STATES[at].0)
}

fn state_id(at: usize) -> LinearStateId {
    LinearStateId::new(format!("state-{at}"))
}

fn next(seed: &mut u128) -> [u8; 16] {
    *seed += 1;
    seed.to_be_bytes()
}

/// Gives a title another ending than it had.
fn rename(title: &mut String, edits: usize) {
    let kept = title.split(", edit ").next().unwrap_or_default();
    *title = format!("{kept}, edit {edits}");
}
