//! From `SyncTests`, and the sync parts of `LocalOnlyCardTests`, `AssigneeTests`, `StatusColorTests`, `SubtaskTests` and
//! `MissionLinearTests`.

use clawban_domain::board::column::{Column, ColumnRole, LinearState, LinearStateKind, reordered};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::{Assignee, Priority, Rehome};
use clawban_domain::color::HexColor;
use clawban_domain::ids::{BoardId, ColumnId, MissionId};
use clawban_domain::mission::linear::MissionLinear;
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::phase::MissionPhase;

use super::columns::{follow_move, reconcile};
use super::fixtures::{FakeLinear, Side, issue, labels};
use super::*;
use crate::http::HttpError;
use crate::linear::LinearError;
use crate::linear::api::IssuePatch;
use crate::linear::fixtures::{at, ids, linear_board, now, state, states};
use crate::linear::model::{Issue, IssueMilestone, Listing, Parent, WorkflowState};

fn refusal() -> LinearError {
    LinearError::Refused("needs a duplicate".to_owned())
}

fn one(title: &str, state: &str) -> (FakeLinear, Side) {
    let linear = FakeLinear::with(vec![issue(1, title, state)]);
    let side = Side::synced(&linear);
    (linear, side)
}

// Columns

fn names(columns: &[Column]) -> Vec<&str> {
    columns.iter().map(|c| &c.name[..]).collect()
}

#[test]
fn columns_mirror_states() {
    let mut board = linear_board(None);
    assert_eq!(
        names(&board.columns),
        ["Todo", "In Progress", "In Review", "Done", "Canceled"]
    );
    let roles: Vec<_> = board.columns.iter().map(|c| c.role).collect();
    use ColumnRole::{Canceled, Done, InProgress, Review, Todo};
    assert_eq!(roles, [Todo, InProgress, Review, Done, Canceled]);
    assert!(board.columns[4].hidden);
    // Renaming a state keeps the column.
    let before = board.columns[0].id;
    let mut renamed = states();
    renamed[0].state.name = "To do".to_owned();
    reconcile(&mut board, &mut [], &renamed, now(), ids());
    assert_eq!(
        (board.columns[0].id, &board.columns[0].name[..]),
        (before, "To do")
    );
    let same = board.clone();
    reconcile(&mut board, &mut [], &[], now(), ids());
    assert_eq!(board, same);
}

#[test]
fn reordered_columns_survive_reconcile() {
    let mut board = linear_board(None);
    board.columns.swap(2, 3);
    let order: Vec<_> = board.columns.iter().map(|c| c.id).collect();
    let mut colored = states();
    colored[2].color = HexColor::parse("#123456");
    reconcile(&mut board, &mut [], &colored, now(), ids());
    let after: Vec<_> = board.columns.iter().map(|c| c.id).collect();
    assert_eq!(after, order);
    assert_eq!(board.columns[3].color_hex, HexColor::parse("#123456"));
}

/// `ColumnOrder.moveOffsets`, which the domain crate has as [`reordered`].
#[test]
fn column_order_maps_the_shown_index_to_the_full_list() {
    let id = |n| ColumnId::from_bytes([n; 16]);
    let (a, b, h, c, d) = (id(1), id(2), id(3), id(4), id(5));
    let shown = [a, b, c, d];
    let all = [a, b, h, c, d];
    let to = |moving, index| reordered(&all, &shown, moving, index);
    // Right: just after the shown column it passes, before the hidden one.
    assert_eq!(to(a, 1), Some(vec![b, a, h, c, d]));
    assert_eq!(to(a, 2), Some(vec![b, h, c, a, d]));
    assert_eq!(to(a, 3), Some(vec![b, h, c, d, a]));
    // Left: just before it.
    assert_eq!(to(d, 2), Some(vec![a, b, h, d, c]));
    assert_eq!(to(c, 1), Some(vec![a, c, b, h, d]));
    assert_eq!(to(d, 0), Some(vec![d, a, b, h, c]));
    assert_eq!(to(b, 99), Some(vec![a, h, c, d, b]));
    assert_eq!(to(b, 1), None);
    assert_eq!(to(h, 0), None);
    assert_eq!(reordered(&all, &[a], a, 1), None);
}

#[test]
fn a_column_moves_to_an_index_among_the_shown() {
    let columns = linear_board(None).columns;
    let id = |i: usize| columns[i].id;
    let all: Vec<_> = columns.iter().map(|c| c.id).collect();
    // "Show Done" is off: Done and Canceled are off screen.
    let moved = reordered(&all, &[id(0), id(1), id(2)], id(0), 2).unwrap();
    assert_eq!(moved, [id(1), id(2), id(0), id(3), id(4)]);
    let shown = [id(1), id(2), id(0)];
    assert_eq!(reordered(&moved, &shown, id(0), 2), None);
    let moved = reordered(&moved, &shown, id(2), 0).unwrap();
    assert_eq!(moved, [id(2), id(1), id(0), id(3), id(4)]);
}

#[test]
fn a_new_state_goes_after_its_linear_predecessor() {
    let mut board = linear_board(None);
    let done = board.columns.remove(3);
    board.columns.insert(1, done);
    let mut more = states();
    more.insert(3, state("s-qa", "QA", LinearStateKind::Started));
    more.insert(0, state("s-tri", "Triage", LinearStateKind::Triage));
    more.insert(5, state("s-merge", "Merging", LinearStateKind::Started));
    reconcile(&mut board, &mut [], &more, now(), ids());
    assert_eq!(
        names(&board.columns),
        [
            "Triage",
            "Todo",
            "Done",
            "In Progress",
            "In Review",
            "QA",
            "Merging",
            "Canceled"
        ]
    );
}

#[test]
fn a_removed_state_is_dropped() {
    let mut side = Side::new();
    let card = side.add("R");
    side.cards[card].column_id = side.column("s-rev");
    let left: Vec<WorkflowState> = states()
        .into_iter()
        .filter(|s| s.state.id.as_str() != "s-rev")
        .collect();
    reconcile(&mut side.board, &mut side.cards, &left, now(), ids());
    assert_eq!(
        names(&side.board.columns),
        ["Todo", "In Progress", "Done", "Canceled"]
    );
    assert_eq!(side.cards[0].column_id, side.board.columns[0].id);
    let moved = side.cards[0].last_move.as_ref().unwrap();
    assert_eq!(moved.by, "Linear sync (its Linear state was removed)");
}

// StatusColorTests, testReconcileColumnsSyncsLinearColorAndPreservesCustomColor
#[test]
fn colors_follow_linear_and_the_users_pick_stays() {
    let mut board = linear_board(None);
    let pick = HexColor::parse("#FF0000");
    board.columns[0].custom_color_hex = pick;
    let mut colored = states();
    colored[0].color = HexColor::parse("#ABCDEF");
    reconcile(&mut board, &mut [], &colored, now(), ids());
    // The sign-in's server leaves colours out: the last one stays.
    reconcile(&mut board, &mut [], &states(), now(), ids());
    let column = &board.columns[0];
    assert_eq!(
        (column.color_hex, column.custom_color_hex),
        (colored[0].color, pick)
    );
}

// Pulling

#[test]
fn pull_inserts_updates_and_removes() {
    let first = Issue {
        priority: Priority::High,
        ..issue(1, "First", "s-todo")
    };
    let linear = FakeLinear::with(vec![first, issue(2, "Second", "s-prog")]);
    let mut side = Side::synced(&linear);
    assert_eq!(side.cards.len(), 2);
    let card = &side.cards[0];
    assert_eq!(
        (card.priority, &card.labels[..]),
        (Priority::High, &["bug".to_owned()][..])
    );
    assert_eq!(card.column_id, side.column("s-todo"));
    assert_eq!(card.due_date, Some(at("2026-12-25T12:00:00Z")));
    assert!(card.last_move.is_none(), "arriving isn't a move");

    linear.edit(1, |i| {
        i.title = "First (renamed)".to_owned();
        i.state = "s-done".into();
    });
    linear.issues.borrow_mut().remove(1);
    let (plan, _) = side.pass(&linear);
    assert_eq!(labels(&plan), ["Pull change", "Remove card"]);
    assert_eq!(side.cards.len(), 1);
    assert_eq!(side.cards[0].title, "First (renamed)");
    assert_eq!(side.cards[0].column_id, side.column("s-done"));
    let moved = side.cards[0].last_move.as_ref().unwrap();
    assert_eq!((&moved.from[..], &moved.to[..]), ("Todo", "Done"));
    assert!(moved.by.starts_with("Linear sync"));
}

#[test]
fn a_list_that_isnt_complete_removes_nothing() {
    let (_, mut side) = one("A", "s-todo");
    let cut = Listing {
        items: Vec::new(),
        is_complete: false,
    };
    assert!(side.plan(&cut).ops.is_empty());
    side.cards[0].agent = Some(CardAgent::new("t", AgentStatus::Running, now()));
    let none = FakeLinear::default().listing();
    assert!(side.plan(&none).ops.is_empty(), "an agent is at work on it");
    side.cards[0].agent = None;
    assert_eq!(labels(&side.plan(&none)), ["Remove card"]);
}

#[test]
fn edited_cards_are_not_overwritten() {
    let (linear, mut side) = one("Remote", "s-todo");
    side.edit(0, |c| c.title = "Local edit".to_owned());
    linear.edit(1, |i| i.title = "Remote 2".to_owned());
    let (plan, applied) = side.pass(&linear);
    assert_eq!(labels(&plan), ["Conflict on title", "Update title"]);
    let Op::Conflict { local, remote, .. } = &plan.ops[0] else {
        panic!()
    };
    assert_eq!(*local, FieldValue::Title("Local edit".to_owned()));
    assert_eq!(*remote, FieldValue::Title("Remote 2".to_owned()));
    assert_eq!(side.cards[0].title, "Local edit");
    assert_eq!(linear.get(1).title, "Local edit");
    assert!(!side.cards[0].dirty && applied.refused.is_empty());
}

#[test]
fn both_sides_edits_to_different_fields_are_kept() {
    let (linear, mut side) = one("A", "s-todo");
    side.edit(0, |c| c.title = "B".to_owned());
    linear.edit(1, |i| i.state = "s-prog".into());
    let (plan, _) = side.pass(&linear);
    assert_eq!(labels(&plan), ["Update title", "Pull change"]);
    let only_title = IssuePatch {
        title: Some("B".to_owned()),
        ..IssuePatch::default()
    };
    assert_eq!(*linear.writes.borrow(), [only_title]);
    assert_eq!(side.cards[0].column_id, side.column("s-prog"));
    assert_eq!(linear.get(1).title, "B");
    assert!(side.plan(&linear.listing()).ops.is_empty());
}

#[test]
fn without_a_snapshot_the_card_wins() {
    let (linear, mut side) = one("A", "s-todo");
    side.base.clear();
    side.edit(0, |c| c.title = "B".to_owned());
    assert_eq!(labels(&side.plan(&linear.listing())), ["Update title"]);
    linear.edit(1, |i| i.priority = Priority::Low);
    let plan = side.plan(&linear.listing());
    assert_eq!(
        labels(&plan),
        [
            "Conflict on title",
            "Update title",
            "Conflict on priority",
            "Update priority"
        ]
    );
}

#[test]
fn a_moved_and_a_deleted_card_are_pushed() {
    let (linear, mut side) = one("A", "s-todo");
    let progress = side.column("s-prog");
    side.edit(0, |c| c.column_id = progress);
    let (plan, _) = side.pass(&linear);
    assert_eq!(labels(&plan), ["Move state"]);
    assert_eq!(linear.get(1).state.as_str(), "s-prog");
    side.edit(0, |c| c.pending_archive = true);
    let (plan, _) = side.pass(&linear);
    assert_eq!(labels(&plan), ["Archive issue"]);
    assert!(side.cards.is_empty() && linear.issues.borrow().is_empty() && side.base.is_empty());
}

// LinkLinearIssueTests, testPullAfterLinkDoesNotAddASecondCard
#[test]
fn a_kept_title_is_neither_pushed_nor_overwritten() {
    let linear = FakeLinear::with(vec![issue(1, "Ticket title", "s-todo")]);
    let mut side = Side::synced(&linear);
    side.base.clear();
    side.cards[0].title = "My session".to_owned();
    for _ in 0..2 {
        let (plan, _) = side.pass(&linear);
        assert!(plan.ops.is_empty(), "{plan:?}");
    }
    assert_eq!(
        (side.cards.len(), &side.cards[0].title[..]),
        (1, "My session")
    );
}

// SubtaskTests and AssigneeTests, testPullStoresAssigneeAndFollowsReassignment
#[test]
fn parent_labels_and_assignee_follow_linear_even_with_edits() {
    let (linear, mut side) = one("A", "s-todo");
    side.edit(0, |c| c.title = "B".to_owned());
    let someone = |name: &str| {
        Some(Assignee {
            name: name.to_owned(),
            is_you: false,
            avatar_url: None,
        })
    };
    linear.edit(1, |i| {
        i.assignee = someone("Bo");
        i.labels = vec!["later".to_owned()];
        i.parent = Some(Parent {
            identifier: "ENG-9".to_owned(),
        });
    });
    let (plan, _) = side.pass(&linear);
    assert_eq!(
        labels(&plan),
        ["Update title", "Set assignee", "Pull change"]
    );
    let card = &side.cards[0];
    assert_eq!(card.linear.as_ref().unwrap().assignee, someone("Bo"));
    assert_eq!(
        (&card.labels[0][..], card.parent_identifier.as_deref()),
        ("later", Some("ENG-9"))
    );
}

// Pinned cards

fn pinned_at_done() -> (FakeLinear, Side) {
    let (linear, mut side) = one("A", "s-prog");
    side.cards[0].moves_with_agent = false;
    linear.edit(1, |i| i.state = "s-done".into());
    side.pass(&linear);
    (linear, side)
}

fn pin(side: &Side) -> Option<&str> {
    let link = side.cards[0].linear.as_ref().unwrap();
    link.pinned_state_id.as_ref().map(|s| s.as_str())
}

#[test]
fn a_pinned_card_ignores_linears_status() {
    let (linear, mut side) = pinned_at_done();
    assert_eq!(side.cards[0].column_id, side.column("s-prog"));
    assert_eq!(pin(&side), Some("s-done"));
    assert!(!side.cards[0].dirty);
    assert!(side.plan(&linear.listing()).ops.is_empty());
    // An edit of something else doesn't send the pinned column along.
    side.edit(0, |c| c.title = "B".to_owned());
    assert_eq!(labels(&side.pass(&linear).0), ["Update title"]);
    assert_eq!(pin(&side), Some("s-done"));
    // Linear agrees again: the hint goes.
    linear.edit(1, |i| i.state = "s-prog".into());
    side.pass(&linear);
    assert_eq!(pin(&side), None);
}

#[test]
fn turning_auto_move_back_on_follows_linear() {
    let (linear, mut side) = pinned_at_done();
    side.cards[0].moves_with_agent = true;
    side.pass(&linear);
    assert_eq!(side.cards[0].column_id, side.column("s-done"));
    assert_eq!(pin(&side), None);
}

#[test]
fn the_users_own_move_of_a_pinned_card_goes_to_linear() {
    let (linear, mut side) = pinned_at_done();
    let review = side.column("s-rev");
    side.edit(0, |c| {
        c.column_id = review;
        c.linear.as_mut().unwrap().pinned_state_id = None;
    });
    side.pass(&linear);
    assert_eq!(linear.get(1).state.as_str(), "s-rev");
    assert_eq!(pin(&side), None);
}

// Creating. LocalOnlyCardTests, testSyncSkipsLocalOnlyForCreateUpdateAndArchive and the two after it.

#[test]
fn local_only_cards_are_left_alone_until_they_are_not() {
    let linear = FakeLinear::default();
    let mut side = Side::new();
    let card = side.add("Mine");
    side.edit(card, |c| c.local_only = true);
    let (plan, _) = side.pass(&linear);
    assert!(plan.ops.is_empty() && side.cards.len() == 1);
    side.edit(card, |c| c.local_only = false);
    let (plan, _) = side.pass(&linear);
    assert_eq!(labels(&plan), ["Create issue"]);
    assert_eq!(linear.get(100).title, "Mine");
    let card = &side.cards[0];
    assert!(!card.dirty);
    assert_eq!(card.linear.as_ref().unwrap().identifier, "ENG-100");
    assert!(side.plan(&linear.listing()).ops.is_empty());
}

// When Linear doesn't take a change

#[test]
fn a_refused_change_is_undone_and_reported() {
    let (mut linear, mut side) = one("A", "s-todo");
    linear.error = Some(refusal());
    let canceled = side.column("s-cxl");
    side.edit(0, |c| c.column_id = canceled);
    let (_, applied) = side.pass(&linear);
    assert_eq!(
        applied.refused,
        ["ENG-1: Linear refused the change (needs a duplicate), so it was undone."]
    );
    assert_eq!(side.cards[0].column_id, side.column("s-todo"));
    assert!(!side.cards[0].dirty);
    assert!(side.plan(&linear.listing()).ops.is_empty());

    side.edit(0, |c| c.pending_archive = true);
    let (_, applied) = side.pass(&linear);
    assert_eq!(applied.refused.len(), 1);
    assert!(!side.cards[0].pending_archive);
}

#[test]
fn a_change_that_couldnt_be_sent_is_kept_for_the_next_pass() {
    let linear = FakeLinear::with(vec![issue(1, "A", "s-todo"), issue(2, "B", "s-todo")]);
    let mut side = Side::synced(&linear);
    side.edit(0, |c| c.title = "A2".to_owned());
    side.edit(1, |c| c.title = "B2".to_owned());
    linear.edit(1, |i| i.priority = Priority::Low);
    for error in [
        LinearError::Http(HttpError::TimedOut),
        LinearError::RateLimited { until: None },
        LinearError::KeyRefused,
    ] {
        let offline = FakeLinear {
            error: Some(error.clone()),
            ..FakeLinear::with(linear.issues.borrow().clone())
        };
        let plan = side.plan(&offline.listing());
        let executed = execute(&plan, &offline);
        assert_eq!(executed.stopped, Some(error));
        let applied = side.apply(&plan, &executed);
        assert!(applied.refused.is_empty());
        assert!(side.cards.iter().all(|c| c.dirty));
        assert_eq!(
            side.cards[0].priority,
            Priority::Low,
            "what came in still counts"
        );
    }
    let (plan, _) = side.pass(&linear);
    assert_eq!(
        labels(&plan),
        ["Update title", "Update title"],
        "and no conflict"
    );
    assert_eq!(
        (&linear.get(1).title[..], &linear.get(2).title[..]),
        ("A2", "B2")
    );
}

#[test]
fn an_edit_made_during_the_pass_is_kept_for_the_next() {
    // One with something to push, one with something to pull, one with nothing planned.
    let titles = ["A", "B", "C"];
    let issues = (1..).zip(titles).map(|(n, t)| issue(n, t, "s-todo"));
    let linear = FakeLinear::with(issues.collect());
    let mut side = Side::synced(&linear);
    side.edit(0, |c| c.title = "A2".to_owned());
    linear.edit(2, |i| i.title = "B from Linear".to_owned());
    let plan = side.plan(&linear.listing());
    let executed = execute(&plan, &linear);
    for index in 0..3 {
        side.edit(index, |c| c.notes = "typed meanwhile".to_owned());
    }
    side.apply(&plan, &executed);
    assert!(
        side.cards
            .iter()
            .all(|c| c.dirty && c.notes == "typed meanwhile")
    );
    let (plan, _) = side.pass(&linear);
    assert_eq!(
        labels(&plan),
        [
            "Update description",
            "Update description",
            "Pull change",
            "Update description"
        ]
    );
    for number in 1..=3 {
        assert_eq!(linear.get(number).description, "typed meanwhile");
    }
    assert_eq!(side.cards[0].title, "A2");
    assert_eq!(side.cards[1].title, "B from Linear");
    assert!(side.plan(&linear.listing()).ops.is_empty());
}

#[test]
fn an_edit_to_an_issue_that_left_the_board_is_not_lost() {
    let gone = Listing {
        items: Vec::new(),
        is_complete: true,
    };
    // Linear still takes the edit: the card can go.
    let (linear, mut side) = one("A", "s-todo");
    side.edit(0, |c| c.title = "A2".to_owned());
    let plan = side.plan(&gone);
    assert_eq!(labels(&plan), ["Update title", "Remove card"]);
    let executed = execute(&plan, &linear);
    side.apply(&plan, &executed);
    assert!(side.cards.is_empty());
    assert_eq!(linear.get(1).title, "A2");
    // It doesn't: the card stays, on its own.
    let (_, mut side) = one("A", "s-todo");
    side.edit(0, |c| c.title = "A2".to_owned());
    let (_, applied) = side.pass(&FakeLinear::default());
    let card = &side.cards[0];
    assert!(card.local_only && card.linear.is_none() && card.title == "A2");
    assert!(applied.refused[0].ends_with("so the card stays here without a ticket."));
}

// Moving to another board

fn moved_here(from: BoardId) -> Side {
    let (_, mut side) = one("A", "s-todo");
    side.base.clear();
    side.edit(0, |c| {
        c.rehome = Some(Rehome {
            from_board_id: from,
            from_column_id: ColumnId::from_bytes([9; 16]),
            clear_project: true,
        });
    });
    side
}

#[test]
fn a_card_moved_here_brings_its_issue() {
    let mut side = moved_here(BoardId::from_bytes([9; 16]));
    // Its issue is still with the other team, so this board's list doesn't have it.
    let elsewhere = FakeLinear::with(vec![issue(1, "A", "s-other")]);
    let plan = side.plan(&FakeLinear::default().listing());
    assert_eq!(plan.ops[0].label(), "Move to this team");
    let executed = execute(&plan, &elsewhere);
    side.apply(&plan, &executed);
    let sent = elsewhere.writes.borrow()[0].clone();
    assert_eq!(sent.team, Some("t".into()));
    assert_eq!(
        (sent.project, sent.state),
        (Some(None), Some("s-todo".into()))
    );
    assert_eq!(sent.title.as_deref(), Some("A"));
    assert!(side.cards[0].rehome.is_none() && !side.cards[0].dirty);
    assert!(side.plan(&elsewhere.listing()).ops.is_empty());
}

#[test]
fn a_card_linear_wont_move_goes_back() {
    let linear = FakeLinear {
        error: Some(refusal()),
        ..FakeLinear::default()
    };
    let mut side = moved_here(BoardId::from_bytes([9; 16]));
    // Its old board was deleted since: it stays, without a ticket.
    side.pass(&linear);
    assert!(side.cards[0].local_only && side.cards[0].board_id == side.board.id);
    // The old board is still there.
    let mut side = moved_here(linear_board(None).id);
    let (_, applied) = side.pass(&linear);
    assert_eq!(side.cards[0].column_id, ColumnId::from_bytes([9; 16]));
    assert!(applied.refused[0].ends_with("so the card went back to its board."));
}

// Missions. MissionLinearTests.

fn with_mission(linear: &FakeLinear) -> (Side, MissionId) {
    let mut side = Side::new();
    side.board = linear_board(Some("p"));
    side.pass(linear);
    let id = MissionId::from_bytes([5; 16]);
    let mut mission = Mission::new(id, "Offline", "", now());
    mission.phase = MissionPhase::Build;
    mission.sync_to_linear = true;
    mission.linear = Some(MissionLinear {
        milestone_id: "ms-1".into(),
        project_id: "p".into(),
        url: None,
        pushed_name: "Offline".to_owned(),
        pushed_goal: String::new(),
        remote_updated_at: None,
    });
    side.missions.push(mission);
    side.confirmed.push("ms-1".into());
    (side, id)
}

#[test]
fn a_card_and_its_issue_go_into_a_missions_milestone_together() {
    let linear = FakeLinear::with(vec![issue(1, "A", "s-todo")]);
    let (mut side, mission) = with_mission(&linear);
    side.cards[0].mission_id = Some(mission);
    let (plan, _) = side.pass(&linear);
    assert_eq!(labels(&plan), ["Set milestone"]);
    let inside = IssueMilestone::Reported(Some("ms-1".into()));
    assert_eq!(linear.get(1).milestone, inside);
    assert!(side.plan(&linear.listing()).ops.is_empty());
    // Out of it in Linear: the card leaves the mission.
    linear.edit(1, |i| i.milestone = IssueMilestone::Reported(None));
    side.pass(&linear);
    assert_eq!(side.cards[0].mission_id, None);
    linear.edit(1, |i| i.milestone = inside.clone());
    side.pass(&linear);
    assert_eq!(side.cards[0].mission_id, Some(mission));
    // Out of the mission here, along with an edit: one request.
    side.edit(0, |c| {
        c.mission_id = None;
        c.title = "B".to_owned();
    });
    linear.writes.borrow_mut().clear();
    side.pass(&linear);
    let sent = linear.writes.borrow().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].title.as_deref(), &sent[0].milestone),
        (Some("B"), &Some(None))
    );
    // A new issue in the milestone joins the mission.
    let new = Issue {
        milestone: inside,
        ..issue(2, "New", "s-todo")
    };
    linear.issues.borrow_mut().push(new);
    side.pass(&linear);
    assert_eq!(side.cards[1].mission_id, Some(mission));
}

#[test]
fn an_unreported_milestone_does_not_clear_the_mission() {
    let linear = FakeLinear::with(vec![issue(1, "A", "s-todo")]);
    let (mut side, mission) = with_mission(&linear);
    side.cards[0].mission_id = Some(mission);
    side.pass(&linear);
    linear.edit(1, |i| {
        i.milestone = IssueMilestone::Unreported;
        i.title = "B".to_owned();
    });
    side.pass(&linear);
    assert_eq!(
        (side.cards[0].mission_id, &side.cards[0].title[..]),
        (Some(mission), "B")
    );
}

#[test]
fn a_milestone_linear_refuses_is_reported_without_undoing_the_card() {
    let mut linear = FakeLinear::with(vec![issue(1, "A", "s-todo")]);
    let (mut side, mission) = with_mission(&linear);
    side.cards[0].mission_id = Some(mission);
    linear.error = Some(refusal());
    let (_, applied) = side.pass(&linear);
    assert!(applied.refused[0].starts_with("ENG-1: couldn't move it to its mission's"));
    assert_eq!(side.cards[0].mission_id, Some(mission));
}

// DueTodayTests, LinearStateMappingTests
#[test]
fn roles_map_to_the_matching_linear_state() {
    let mut all: Vec<LinearState> = states().into_iter().map(|s| s.state).collect();
    all.pop();
    all.insert(
        0,
        state("s-back", "Backlog", LinearStateKind::Backlog).state,
    );
    let find = |name: &str, role| follow_move(&all, name, role).map(|s| s.id.as_str());
    assert_eq!(find("", ColumnRole::Backlog), Some("s-back"));
    assert_eq!(find("", ColumnRole::Todo), Some("s-todo"));
    assert_eq!(find("Doing", ColumnRole::InProgress), Some("s-prog"));
    assert_eq!(find("", ColumnRole::Review), Some("s-rev"));
    assert_eq!(find("", ColumnRole::Done), Some("s-done"));
    assert_eq!(find("", ColumnRole::Canceled), None);
    assert_eq!(
        find("in review", ColumnRole::InProgress),
        Some("s-rev"),
        "the name wins"
    );
    let without_review = &all[..3];
    let found = follow_move(without_review, "", ColumnRole::Review);
    assert_eq!(found.unwrap().id.as_str(), "s-prog");
}
