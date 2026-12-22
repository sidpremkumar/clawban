//! What a pass has to do, worked out without any I/O.

use std::collections::{BTreeMap, BTreeSet};

use clawban_domain::board::Board;
use clawban_domain::card::{Assignee, Card, LinearIssueLink};
use clawban_domain::ids::{
    CardId, LinearIssueId, LinearMilestoneId, LinearProjectId, LinearStateId, LinearTeamId,
    MissionId,
};
use clawban_domain::mission::linear::{
    MilestoneChange, milestone_change, mission_after_pull, synced_milestone,
};
use clawban_domain::mission::model::Mission;
use clawban_domain::time::Timestamp;

use super::{Field, FieldValue, IssueFields, Snapshot};
use crate::linear::api::IssueDraft;
use crate::linear::dates::{Day, LocalTime};
use crate::linear::model::{Issue, IssueMilestone, Listing};

/// This side: the board, with its columns already reconciled.
#[derive(Clone, Copy)]
pub struct Local<'a> {
    pub board: &'a Board,
    /// Every board's cards: an issue may have its card on another one.
    pub cards: &'a [Card],
    /// The board's missions.
    pub missions: &'a [Mission],
    /// The milestones seen in Linear this pass.
    pub confirmed: &'a [LinearMilestoneId],
    pub zone: &'a dyn LocalTime,
}

/// The card an operation is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRef {
    pub id: CardId,
    /// "ENG-123", or the title of a card without an issue.
    pub name: String,
}

/// Something a card takes over from its issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Field(FieldValue),
    /// The card stays where the user pinned it; this is where Linear has it, when that is elsewhere.
    Pin(Option<LinearStateId>),
    Labels(Vec<String>),
    Parent(Option<String>),
    /// The issue's milestone, and the mission that puts the card in.
    Milestone(Option<LinearMilestoneId>, Option<MissionId>),
    /// Its identifier and address, which change with its team.
    Address(String, String),
}

/// One thing to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// The issue behind a deleted card goes too.
    ArchiveIssue { card: CardRef, issue: LinearIssueId },
    /// A card without an issue gets one.
    CreateIssue { card: CardRef, draft: IssueDraft },
    /// The issue takes over a field of its card.
    Update {
        card: CardRef,
        issue: LinearIssueId,
        to: FieldValue,
    },
    /// The issue follows its card to this board. The project is `None` when it can stay as it is.
    Rehome {
        card: CardRef,
        issue: LinearIssueId,
        team: LinearTeamId,
        project: Option<Option<LinearProjectId>>,
    },
    /// The issue goes into its card's mission's milestone, or out of one.
    SetMilestone {
        card: CardRef,
        issue: LinearIssueId,
        to: Option<LinearMilestoneId>,
    },
    /// Both sides changed a field. The card's value wins, and an `Update` sends it.
    Conflict {
        card: CardRef,
        local: FieldValue,
        remote: FieldValue,
    },
    /// The card shows who has the issue now.
    SetAssignee { card: CardRef, to: Option<Assignee> },
    /// The card takes over what changed in Linear.
    PullChange { card: CardRef, changes: Vec<Change> },
    /// A new issue gets a card.
    PullNew {
        issue: Box<Issue>,
        mission: Option<MissionId>,
    },
    /// The issue left the board in Linear, or the card was deleted before it had one.
    RemoveCard { card: CardRef },
}

impl Op {
    /// "Update title", "Pull change".
    pub fn label(&self) -> String {
        match self {
            Self::ArchiveIssue { .. } => "Archive issue".to_owned(),
            Self::CreateIssue { .. } => "Create issue".to_owned(),
            Self::Update { to, .. } if to.field() == Field::State => "Move state".to_owned(),
            Self::Update { to, .. } => format!("Update {}", to.field().label()),
            Self::Rehome { .. } => "Move to this team".to_owned(),
            Self::SetMilestone { .. } => "Set milestone".to_owned(),
            Self::Conflict { local, .. } => format!("Conflict on {}", local.field().label()),
            Self::SetAssignee { .. } => "Set assignee".to_owned(),
            Self::PullChange { .. } => "Pull change".to_owned(),
            Self::PullNew { .. } => "Pull new issue".to_owned(),
            Self::RemoveCard { .. } => "Remove card".to_owned(),
        }
    }

    /// The card it is about; a new issue has none yet.
    pub const fn card(&self) -> Option<&CardRef> {
        match self {
            Self::ArchiveIssue { card, .. }
            | Self::CreateIssue { card, .. }
            | Self::Update { card, .. }
            | Self::Rehome { card, .. }
            | Self::SetMilestone { card, .. }
            | Self::Conflict { card, .. }
            | Self::SetAssignee { card, .. }
            | Self::PullChange { card, .. }
            | Self::RemoveCard { card } => Some(card),
            Self::PullNew { .. } => None,
        }
    }

    /// It changes something in Linear.
    pub const fn is_push(&self) -> bool {
        matches!(
            self,
            Self::ArchiveIssue { .. }
                | Self::CreateIssue { .. }
                | Self::Update { .. }
                | Self::Rehome { .. }
                | Self::SetMilestone { .. }
        )
    }
}

/// An issue as Linear listed it, for the bookkeeping afterwards.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Seen {
    pub fields: IssueFields,
    pub updated_at: Option<Timestamp>,
}

/// What a pass has to do, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub ops: Vec<Op>,
    pub(super) seen: BTreeMap<LinearIssueId, Seen>,
    /// When each of the board's cards was last edited. A card with another time when the plan is applied has been
    /// edited meanwhile.
    pub(super) as_of: BTreeMap<CardId, Timestamp>,
    /// An issue that isn't in `seen` is no longer on the board.
    pub(super) saw_everything: bool,
}

/// Compares both sides with what they agreed on last and lists what makes them agree again.
///
/// - A card without unpushed edits follows Linear.
/// - A card with some sends the fields it changed and takes over the ones only Linear changed. When both changed one, the
///   card wins, and a [`Op::Conflict`] says so.
/// - Local-only cards are left alone.
pub fn plan(local: &Local<'_>, remote: &Listing<Issue>, base: &Snapshot) -> Plan {
    let issues: BTreeMap<_, _> = remote
        .items
        .iter()
        .filter(|i| !i.archived)
        .map(|i| (&i.id, i))
        .collect();
    let mut planner = Planner {
        local,
        base,
        saw_everything: remote.is_complete,
        ops: Vec::new(),
    };
    let here = || {
        let cards = local.cards.iter();
        cards.filter(|c| c.board_id == local.board.id && !c.local_only)
    };
    // Issues to archive go first: a card the user made anew in place of a deleted one shouldn't meet the old issue.
    for card in here().filter(|c| c.pending_archive) {
        planner.archive(card);
    }
    for card in here().filter(|c| !c.pending_archive) {
        match &card.linear {
            None if card.dirty => planner.create(card),
            None => {}
            Some(link) => match issues.get(&link.issue_id) {
                _ if card.rehome.is_some() => planner.rehome(card, link),
                Some(issue) => planner.merge(card, link, issue),
                None => planner.unlisted(card, link),
            },
        }
    }
    let taken: BTreeSet<_> = local
        .cards
        .iter()
        .filter_map(|c| Some(&c.linear.as_ref()?.issue_id))
        .collect();
    for issue in remote.items.iter().filter(|i| !i.archived) {
        if !taken.contains(&issue.id) {
            planner.ops.push(Op::PullNew {
                mission: planner.mission_with(issue),
                issue: Box::new(issue.clone()),
            });
        }
    }
    let seen = issues.into_iter().map(|(id, issue)| {
        let seen = Seen {
            fields: planner.remote_fields(issue),
            updated_at: issue.updated_at,
        };
        (id.clone(), seen)
    });
    let on_board = local.cards.iter().filter(|c| c.board_id == local.board.id);
    Plan {
        seen: seen.collect(),
        as_of: on_board.map(|c| (c.id, c.updated_at)).collect(),
        ops: planner.ops,
        saw_everything: remote.is_complete,
    }
}

struct Planner<'a> {
    local: &'a Local<'a>,
    base: &'a Snapshot,
    saw_everything: bool,
    ops: Vec<Op>,
}

fn reference(card: &Card) -> CardRef {
    CardRef {
        id: card.id,
        name: card
            .linear
            .as_ref()
            .map_or_else(|| format!("“{}”", card.title), |l| l.identifier.clone()),
    }
}

impl Planner<'_> {
    fn column_state(&self, card: &Card) -> Option<&LinearStateId> {
        let mut columns = self.local.board.columns.iter();
        let column = columns.find(|c| c.id == card.column_id)?;
        column.linear_state_id.as_ref()
    }

    fn card_fields(&self, card: &Card) -> IssueFields {
        IssueFields {
            title: card.title.clone(),
            description: card.notes.clone(),
            priority: card.priority,
            due: card.due_date.map(|at| Day::of(at, self.local.zone)),
            state: self.column_state(card).cloned(),
        }
    }

    /// The issue's fields. A state without a column, which only a reply that couldn't be matched has, is unknown.
    fn remote_fields(&self, issue: &Issue) -> IssueFields {
        let mut columns = self.local.board.columns.iter();
        let has_column = columns.any(|c| c.linear_state_id.as_ref() == Some(&issue.state));
        let last = || self.base.get(&issue.id).and_then(|b| b.state.clone());
        IssueFields {
            title: issue.title.clone(),
            description: issue.description.clone(),
            priority: issue.priority,
            due: issue.due,
            state: has_column.then(|| issue.state.clone()).or_else(last),
        }
    }

    /// The board's mission that mirrors the issue's milestone.
    fn mission_with(&self, issue: &Issue) -> Option<MissionId> {
        let IssueMilestone::Reported(Some(milestone)) = &issue.milestone else {
            return None;
        };
        let project = self.local.board.linear.as_ref()?.project_id.as_ref();
        let mut missions = self.local.missions.iter();
        missions
            .find(|m| synced_milestone(m, project) == Some(milestone))
            .map(|m| m.id)
    }

    fn milestone_change(&self, card: &Card) -> MilestoneChange {
        let Local {
            board,
            missions,
            confirmed,
            ..
        } = self.local;
        milestone_change(card, missions, board, confirmed)
    }

    fn is_in_synced_mission(&self, card: &Card) -> bool {
        let link = self.local.board.linear.as_ref();
        let project = link.and_then(|l| l.project_id.as_ref());
        let mut missions = self.local.missions.iter();
        missions.any(|m| Some(m.id) == card.mission_id && synced_milestone(m, project).is_some())
    }

    fn archive(&mut self, card: &Card) {
        let card_ref = reference(card);
        self.ops.push(match &card.linear {
            Some(link) => Op::ArchiveIssue {
                card: card_ref,
                issue: link.issue_id.clone(),
            },
            None => Op::RemoveCard { card: card_ref },
        });
    }

    fn create(&mut self, card: &Card) {
        let Some(link) = &self.local.board.linear else {
            return;
        };
        let fields = self.card_fields(card);
        let milestone = match self.milestone_change(card) {
            MilestoneChange::Set(milestone) => Some(milestone),
            MilestoneChange::Keep | MilestoneChange::Clear => None,
        };
        self.ops.push(Op::CreateIssue {
            card: reference(card),
            draft: IssueDraft {
                team: link.team_id.clone(),
                project: link.project_id.clone(),
                state: fields.state,
                title: fields.title,
                description: fields.description,
                priority: fields.priority,
                due: fields.due,
                milestone,
            },
        });
    }

    fn update(&mut self, card: &Card, link: &LinearIssueLink, to: FieldValue) {
        self.ops.push(Op::Update {
            card: reference(card),
            issue: link.issue_id.clone(),
            to,
        });
    }

    fn set_milestone(
        &mut self,
        card: &Card,
        link: &LinearIssueLink,
        to: Option<LinearMilestoneId>,
    ) {
        self.ops.push(Op::SetMilestone {
            card: reference(card),
            issue: link.issue_id.clone(),
            to,
        });
    }

    /// The card was moved here from another Linear board: its issue comes along, with everything the card says.
    fn rehome(&mut self, card: &Card, link: &LinearIssueLink) {
        let (Some(moved), Some(to)) = (&card.rehome, &self.local.board.linear) else {
            return;
        };
        let project = to.project_id.clone().map(Some);
        self.ops.push(Op::Rehome {
            card: reference(card),
            issue: link.issue_id.clone(),
            team: to.team_id.clone(),
            project: project.or(moved.clear_project.then_some(None)),
        });
        let fields = self.card_fields(card);
        for field in Field::ALL {
            if let Some(value) = fields.get(field) {
                self.update(card, link, value);
            }
        }
        if let MilestoneChange::Set(milestone) = self.milestone_change(card) {
            self.set_milestone(card, link, Some(milestone));
        }
    }

    /// The issue isn't in the board's team or project any more, or the list was cut short.
    fn unlisted(&mut self, card: &Card, link: &LinearIssueLink) {
        if card.dirty {
            // The user's edit still goes to the issue, wherever it is now.
            let fields = self.card_fields(card);
            let base = self.base.get(&link.issue_id);
            for field in Field::ALL {
                if let Some(value) = fields.get(field)
                    && base.and_then(|b| b.get(field)).as_ref() != Some(&value)
                {
                    self.update(card, link, value);
                }
            }
        }
        // A card with an agent at work stays, so its thread isn't lost.
        let is_working = card.agent.as_ref().is_some_and(|a| a.status.is_active());
        if self.saw_everything && !is_working {
            self.ops.push(Op::RemoveCard {
                card: reference(card),
            });
        }
    }

    fn merge(&mut self, card: &Card, link: &LinearIssueLink, issue: &Issue) {
        let mut changes = Vec::new();
        let ours = self.card_fields(card);
        let theirs = self.remote_fields(issue);
        let base = self.base.get(&issue.id);
        let is_newer = match (link.remote_updated_at, issue.updated_at) {
            (Some(known), Some(now)) => now > known,
            _ => true,
        };
        let is_pinned = !card.moves_with_agent;
        let pin = link.pinned_state_id.as_ref();
        let mut wanted_pin = None;
        for field in Field::ALL {
            let (Some(local), Some(remote)) = (ours.get(field), theirs.get(field)) else {
                continue;
            };
            if local == remote {
                continue;
            }
            let last = base.and_then(|b| b.get(field));
            // Without a last agreement, only the time tells whether Linear changed.
            let remote_changed = last.as_ref().map_or(is_newer, |last| *last != remote);
            // A pinned card sitting elsewhere than its issue isn't an edit.
            let is_held = field == Field::State && is_pinned && pin.is_some();
            let is_edit = card.dirty && last.as_ref() != Some(&local) && !is_held;
            if is_edit {
                if remote_changed {
                    self.ops.push(Op::Conflict {
                        card: reference(card),
                        local: local.clone(),
                        remote,
                    });
                }
                self.update(card, link, local);
            } else if field == Field::State && is_pinned {
                if remote_changed || is_held {
                    wanted_pin.clone_from(&theirs.state);
                }
            } else if remote_changed || field == Field::State && pin.is_some() {
                changes.push(Change::Field(remote));
            }
        }
        if wanted_pin.as_ref() != pin {
            changes.push(Change::Pin(wanted_pin));
        }
        if card.labels != issue.labels {
            changes.push(Change::Labels(issue.labels.clone()));
        }
        let parent = issue.parent.as_ref().map(|p| &p.identifier);
        if card.parent_identifier.as_ref() != parent {
            changes.push(Change::Parent(parent.cloned()));
        }
        if link.identifier != issue.identifier || link.url != issue.url {
            changes.push(Change::Address(issue.identifier.clone(), issue.url.clone()));
        }
        changes.extend(self.merge_milestone(card, link, issue));
        if link.assignee != issue.assignee {
            self.ops.push(Op::SetAssignee {
                card: reference(card),
                to: issue.assignee.clone(),
            });
        }
        if !changes.is_empty() {
            self.ops.push(Op::PullChange {
                card: reference(card),
                changes,
            });
        }
    }

    /// Sends the card's milestone, or returns the one it takes over.
    fn merge_milestone(
        &mut self,
        card: &Card,
        link: &LinearIssueLink,
        issue: &Issue,
    ) -> Option<Change> {
        let known = &link.milestone_id;
        let reported = match &issue.milestone {
            IssueMilestone::Reported(milestone) => Some(milestone),
            IssueMilestone::Unreported => None,
        };
        let moved = reported.filter(|r| *r != known);
        let change = self.milestone_change(card);
        let follow = |milestone: &Option<LinearMilestoneId>| {
            let Local {
                board, missions, ..
            } = self.local;
            let mission = mission_after_pull(card, milestone.as_ref(), missions, board);
            Some(Change::Milestone(milestone.clone(), mission))
        };
        match (moved, change) {
            // Moved in Linear: the card follows, unless the user has just put it into a mission.
            (Some(to), MilestoneChange::Set(ours)) if card.dirty && to.as_ref() != Some(&ours) => {
                self.set_milestone(card, link, Some(ours));
                None
            }
            (Some(_), MilestoneChange::Keep) if card.dirty && self.is_in_synced_mission(card) => {
                None
            }
            (Some(to), _) => follow(to),
            (None, MilestoneChange::Set(ours)) if known.as_ref() != Some(&ours) => {
                self.set_milestone(card, link, Some(ours));
                None
            }
            (None, MilestoneChange::Clear) => {
                self.set_milestone(card, link, None);
                None
            }
            (None, _) => None,
        }
    }
}
