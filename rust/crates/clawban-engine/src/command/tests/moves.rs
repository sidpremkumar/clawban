//! Moving cards between columns and boards.

use clawban_domain::board::column::ColumnRole::{self, Done, InProgress, Review, Todo};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{CardId, ColumnId, LinearStateId};
use clawban_domain::pr::PrState;

use crate::command::{By, CardCommand, CardField, CommandError, MoveTo};
use crate::events::Errand;
use crate::testing::{Rig, agent, issue, pr};

fn to_top(rig: &Rig, card: CardId, role: ColumnRole) -> MoveTo {
    MoveTo::Column(rig.column(rig.card(card).board_id, role))
}

fn drop_at(rig: &Rig, card: CardId, role: ColumnRole, before: Option<CardId>) -> MoveTo {
    let column = rig.column(rig.card(card).board_id, role);
    MoveTo::Place { column, before }
}

#[test]
fn a_move_goes_to_the_top_and_a_drop_where_it_was_dropped() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add(board, Todo, "CI speed");
    let [a, b] = ["A", "B"].map(|t| rig.add(board, Review, t));
    let go = |to| rig.go(card, to, By::User);
    let order = || rig.titles(board, Review);
    let top = to_top(&rig, card, Review);
    let back = to_top(&rig, card, Todo);
    go(top);
    assert_eq!(order(), ["CI speed", "A", "B"]);
    go(back);
    go(drop_at(&rig, card, Review, Some(b)));
    assert_eq!(order(), ["A", "CI speed", "B"]);
    go(back);
    go(drop_at(&rig, card, Review, None));
    assert_eq!(order(), ["A", "B", "CI speed"]);
    go(back);
    go(top);
    assert_eq!(order(), ["CI speed", "A", "B"]);
    // Within the column, the order is the user's.
    go(top);
    assert_eq!(order(), ["A", "B", "CI speed"]);
    rig.go(b, drop_at(&rig, b, Review, Some(a)), By::User);
    assert_eq!(order(), ["B", "A", "CI speed"]);
    rig.go(a, MoveTo::Role(Done), By::User);
    rig.go(b, MoveTo::Role(Done), By::User);
    assert_eq!(rig.titles(board, Done), ["B", "A"]);
}

#[test]
fn a_move_says_who_and_leaves_a_line_for_the_log() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add(board, Todo, "CI speed");
    let moved = rig.go(card, MoveTo::Role(Review), By::User);
    let last = rig.card(card).last_move.unwrap();
    let words = [last.from.as_str(), last.to.as_str(), last.by.as_str()];
    assert_eq!(words, ["To Do", "In Review", "you"]);
    assert!(matches!(&moved.errands[..], [Errand::LogMove(line)] if line.contains("CI speed")));
    // Where it is already: nothing.
    let stays = rig.go(card, MoveTo::Role(Review), By::Clawban);
    assert_eq!((stays.changes, stays.errands), (vec![], vec![]));
    let to = MoveTo::Column(ColumnId::from_bytes([1; 16]));
    let refused = rig.refuse(CardCommand::Move {
        card,
        to,
        by: By::User,
    });
    assert!(matches!(refused, CommandError::ColumnGone));
}

#[test]
fn taking_a_card_out_of_done_by_hand_stops_auto_move() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let mut done = agent("t-1", AgentStatus::Completed);
    done.pull_requests = vec![pr(7, PrState::Merged)];
    let card = rig.add_agent(board, Done, done.clone());
    rig.go(card, MoveTo::Role(InProgress), By::User);
    let moved = rig.card(card);
    assert!(!moved.moves_with_agent && moved.auto_move_off_by_move);
    rig.run(CardCommand::SetAutoMove(card, true));
    let on = rig.card(card);
    assert!(on.moves_with_agent && !on.auto_move_off_by_move);
    // Anyone else's move leaves it on.
    let other = rig.add_agent(board, Done, agent("t-2", AgentStatus::Completed));
    rig.go(other, MoveTo::Role(InProgress), By::Clawban);
    assert!(rig.card(other).moves_with_agent);
}

#[test]
fn moves_that_do_not_leave_done_keep_auto_move() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add_agent(board, Review, agent("t-1", AgentStatus::Completed));
    for role in [InProgress, Done] {
        rig.go(card, MoveTo::Role(role), By::User);
        assert!(rig.card(card).moves_with_agent);
    }
    // Without an agent there is nothing to stop.
    let plain = rig.add(board, Done, "Plain");
    rig.go(plain, MoveTo::Role(Todo), By::User);
    assert!(rig.card(plain).moves_with_agent);
    rig.run(CardCommand::StopAutoMove(plain));
    let stopped = rig.card(plain);
    assert!(!stopped.moves_with_agent && stopped.auto_move_off_by_move);
}

#[test]
fn auto_move_turned_back_on_follows_linear() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let card = rig.add_synced(board, 1);
    rig.run(CardCommand::SetAutoMove(card, false));
    // What a pass leaves on a pinned card whose issue went to Done.
    let mut work = rig.view().workspace().clone();
    work.cards.edit(card, |c| {
        c.linear.as_mut().unwrap().pinned_state_id = Some(LinearStateId::new("s-done"));
    });
    let rig = Rig::with(work);
    assert_eq!(rig.role(card), InProgress);
    rig.run(CardCommand::SetAutoMove(card, true));
    assert_eq!(rig.role(card), Done);
    assert_eq!(rig.card(card).linear.unwrap().pinned_state_id, None);
}

#[test]
fn a_referenced_issue_follows_its_card_on_a_personal_board() {
    let rig = Rig::new();
    let board = rig.personal("P");
    let made = rig.run(CardCommand::ImportIssue {
        board,
        issue: Box::new(issue(9, "Imported")),
        column: None,
    });
    let card = made.made.card().unwrap();
    let moved = rig.go(card, MoveTo::Role(Done), By::User);
    let follows = Errand::MoveReferencedIssue {
        issue: "i9".into(),
        role: Done,
        column: "Done".to_owned(),
    };
    assert!(moved.errands.contains(&follows), "{:?}", moved.errands);
}

// To another board.

fn move_to(
    rig: &Rig,
    card: CardId,
    board: clawban_domain::ids::BoardId,
) -> crate::command::Outcome {
    rig.run(CardCommand::MoveToBoard { card, board })
}

#[test]
fn a_moved_card_leaves_its_mission_and_forgets_the_old_milestone() {
    let rig = Rig::new();
    let a = rig.linear("A", "t", Some("proj-a"));
    let b = rig.linear("B", "t", Some("proj-b"));
    let card = rig.add_synced(a, 1);
    let mission = rig.propose(a, "Offline mode");
    rig.run(CardCommand::Edit(
        card,
        vec![CardField::Mission(Some(mission))],
    ));
    let mut work = rig.view().workspace().clone();
    work.cards.edit(card, |c| {
        c.linear.as_mut().unwrap().milestone_id = Some("ms-a".into());
    });
    let rig = Rig::with(work);
    move_to(&rig, card, b);
    let moved = rig.card(card);
    assert_eq!(moved.mission_id, None);
    let linear = moved.linear.unwrap();
    assert_eq!(
        (linear.issue_id.as_str(), linear.milestone_id),
        ("i1", None)
    );
    assert!(moved.rehome.is_some());
}

#[test]
fn a_synced_card_keeps_its_issue_and_role_on_another_linear_board() {
    let rig = Rig::new();
    let a = rig.linear("A", "t", None);
    let b = rig.linear("B", "t", Some("proj-b"));
    let card = rig.add_synced(a, 1);
    let from = rig.card(card).column_id;
    let moved = move_to(&rig, card, b);
    assert_eq!(moved.errands, [Errand::PushToLinear(b)]);
    let after = rig.card(card);
    assert_eq!((after.board_id, rig.role(card)), (b, InProgress));
    assert!(after.dirty);
    // So a refusal by Linear can undo it.
    let rehome = after.rehome.unwrap();
    assert_eq!((rehome.from_board_id, rehome.from_column_id), (a, from));
}

#[test]
fn moving_to_another_team_without_a_project_clears_the_old_project() {
    let rig = Rig::new();
    let a = rig.linear("A", "t1", Some("proj-a"));
    let b = rig.linear("B", "t2", None);
    let c = rig.linear("C", "t2", None);
    let card = rig.add_synced(a, 1);
    move_to(&rig, card, b);
    assert!(rig.card(card).rehome.unwrap().clear_project);
    move_to(&rig, card, c);
    let rehome = rig.card(card).rehome.unwrap();
    assert!(
        !rehome.clear_project,
        "same team: the project is left alone"
    );
    assert_eq!(
        rehome.from_board_id, a,
        "undo goes back to where it started"
    );
}

#[test]
fn a_card_without_an_issue_gets_a_ticket_on_a_linear_board() {
    let rig = Rig::new();
    let personal = rig.personal("P");
    let a = rig.linear("A", "t", None);
    let b = rig.linear("B", "t", Some("proj-b"));
    let idea = rig.add(personal, Todo, "Idea");
    let local = rig.add_local(a, Todo, "Local");
    for card in [idea, local] {
        assert_eq!(move_to(&rig, card, b).errands, [Errand::PushToLinear(b)]);
        let moved = rig.card(card);
        assert!(moved.dirty && !moved.local_only && moved.linear.is_none());
        assert_eq!(moved.board_id, b);
    }
}

#[test]
fn a_referenced_issue_moves_with_its_card_to_a_linear_board() {
    let rig = Rig::new();
    let personal = rig.personal("P");
    let b = rig.linear("B", "t", None);
    let made = rig.run(CardCommand::ImportIssue {
        board: personal,
        issue: Box::new(issue(9, "Imported")),
        column: None,
    });
    let card = made.made.card().unwrap();
    move_to(&rig, card, b);
    let moved = rig.card(card);
    assert_eq!(moved.linear.unwrap().issue_id.as_str(), "i9");
    assert!(moved.imported_from.is_none() && moved.rehome.is_some() && moved.dirty);
}

#[test]
fn a_synced_card_on_a_personal_board_keeps_the_issue_as_a_reference() {
    let rig = Rig::new();
    let a = rig.linear("A", "t", None);
    let personal = rig.personal("P");
    let card = rig.add_synced(a, 1);
    assert_eq!(move_to(&rig, card, personal).errands, []);
    let moved = rig.card(card);
    assert_eq!(moved.imported_from.unwrap().issue_id.as_str(), "i1");
    assert!(moved.linear.is_none() && !moved.dirty && !moved.local_only);
    assert!(moved.rehome.is_none());
}

#[test]
fn the_agent_and_pr_labels_stay_with_the_card() {
    let rig = Rig::new();
    let a = rig.linear("A", "t", None);
    let b = rig.linear("B", "t", None);
    let card = rig.add_synced(a, 1);
    rig.run(CardCommand::SetHandsOff(card, true));
    let labels = CardField::PrLabels(Some(vec!["x".to_owned()]));
    rig.run(CardCommand::Edit(card, vec![labels]));
    rig.set_agent(card, agent("th1", AgentStatus::Running));
    move_to(&rig, card, b);
    let moved = rig.card(card);
    assert_eq!(moved.agent.unwrap().thread_id.as_str(), "th1");
    assert_eq!(moved.pr_label_override.unwrap(), ["x"]);
    assert!(moved.hands_off);
}

#[test]
fn an_issue_that_syncs_elsewhere_and_a_deleted_card_do_not_move() {
    let rig = Rig::new();
    let a = rig.linear("A", "t", None);
    let b = rig.linear("B", "t", None);
    let personal = rig.personal("P");
    rig.add_synced(b, 1);
    let reference = rig.run(CardCommand::ImportIssue {
        board: personal,
        issue: Box::new(issue(1, "Ref")),
        column: None,
    });
    let card = reference.made.card().unwrap();
    let refused = rig.refuse(CardCommand::MoveToBoard { card, board: a });
    assert!(matches!(refused, CommandError::Move(_)), "{refused}");
    let gone = rig.add_synced(a, 2);
    rig.run(CardCommand::Delete(gone));
    let refused = rig.refuse(CardCommand::MoveToBoard {
        card: gone,
        board: b,
    });
    assert!(matches!(refused, CommandError::Move(_)), "{refused}");
}
