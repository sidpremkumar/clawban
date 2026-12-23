//! From `MissionLinearTests`: which missions mirror to a milestone, and what that does to names and cards. The
//! requests themselves are Linear sync's.

use super::super::linear::{
    MilestoneChange as Change, MissionLinear, RemoteMilestone, eligible, merge, milestone_change,
    mission_after_pull, synced_milestone,
};
use super::super::strings::MILESTONE_DELETED;
use super::super::{Mission, MissionPhase};
use super::world::{mission, mission_in};
use crate::board::{Board, LinearLink, column::ColumnRole, fixtures};
use crate::card::Card;
use crate::ids::{LinearMilestoneId, LinearProjectId, LinearTeamId, MissionId};

/// A Linear board, in project "p" if `project`.
fn board(project: bool) -> Board {
    let mut board = fixtures::project_board("Eng");
    board.linear = Some(LinearLink {
        team_id: LinearTeamId::from("t"),
        team_key: "ENG".to_owned(),
        team_name: "Eng".to_owned(),
        project_id: project.then(|| LinearProjectId::from("p")),
        project_name: None,
        last_synced_at: None,
        last_sync_error: None,
    });
    board
}

/// A mission in Build that syncs, to `milestone` when one was made.
fn synced(title: &str, milestone: Option<&str>) -> Mission {
    let mut m = mission(title, "Trails work offline");
    m.phase = MissionPhase::Build;
    m.sync_to_linear = true;
    m.linear = milestone.map(|id| MissionLinear {
        milestone_id: LinearMilestoneId::from(id),
        project_id: LinearProjectId::from("p"),
        url: None,
        pushed_name: title.to_owned(),
        pushed_goal: "Trails work offline".to_owned(),
        remote_updated_at: None,
    });
    m
}

fn remote(name: &str, goal: &str) -> RemoteMilestone {
    RemoteMilestone {
        id: LinearMilestoneId::from("ms-1"),
        name: name.to_owned(),
        description: Some(goal.to_owned()),
        updated_at: None,
    }
}

/// A card with an issue, in this mission and last seen in this milestone.
fn card(board: &Board, mission: Option<MissionId>, milestone: Option<&str>) -> Card {
    let mut card = fixtures::card_in(board, ColumnRole::Todo, "Card");
    let mut issue = fixtures::issue("ENG-1");
    issue.milestone_id = milestone.map(LinearMilestoneId::from);
    card.linear = Some(issue);
    card.mission_id = mission;
    card
}

/// Where a card ends up when its issue is read back in `milestone`.
fn pulled(card: &Card, milestone: Option<&str>, all: &[Mission], on: &Board) -> Option<MissionId> {
    let milestone = milestone.map(LinearMilestoneId::from);
    mission_after_pull(card, milestone.as_ref(), all, on)
}

#[test]
fn off_by_default() {
    let m = mission_in(MissionPhase::Build, "Offline");
    assert!(!m.sync_to_linear);
    let board = board(true);
    let all = [m];
    assert!(eligible(&all, &board).is_empty());
    let card = card(&board, Some(all[0].id), None);
    assert_eq!(milestone_change(&card, &all, &board, &[]), Change::Keep);
}

#[test]
fn no_project_or_no_linear_syncs_nothing() {
    let all = [synced("Offline mode", None)];
    assert!(eligible(&all, &board(false)).is_empty());
    assert!(eligible(&all, &fixtures::personal_board("P")).is_empty());
}

#[test]
fn only_missions_from_build_on_sync() {
    let mut all = vec![synced("Offline mode", None)];
    for phase in [
        MissionPhase::Proposed,
        MissionPhase::Planning,
        MissionPhase::Approve,
        MissionPhase::Cancelled,
    ] {
        let mut early = synced("Later", None);
        early.phase = phase;
        all.push(early);
    }
    let board = board(true);
    let ids: Vec<_> = eligible(&all, &board).iter().map(|m| m.id).collect();
    assert_eq!(ids, [all[0].id]);
}

#[test]
fn a_local_rename_is_pushed() {
    let mut m = synced("Offline mode", Some("ms-1"));
    let known = m.linear.clone().unwrap();
    let there = remote("Offline mode", "Trails work offline");
    assert!(
        !merge(&m, &known, &there).push,
        "nothing changed, so nothing is written"
    );
    m.title = "Offline maps".to_owned();
    let merged = merge(&m, &known, &there);
    assert!(merged.push);
    assert_eq!(merged.name, "Offline maps");
}

#[test]
fn a_remote_rename_is_pulled() {
    let m = synced("Offline mode", Some("ms-1"));
    let there = remote("Offline (Linear)", "Trails work offline");
    let merged = merge(&m, m.linear.as_ref().unwrap(), &there);
    assert_eq!(merged.name, "Offline (Linear)");
    assert!(!merged.push, "nothing to push back");
}

#[test]
fn when_both_changed_the_mission_wins_field_by_field() {
    let mut m = synced("Offline mode", Some("ms-1"));
    m.title = "Local name".to_owned();
    let there = remote("Linear name", "Linear goal");
    let merged = merge(&m, m.linear.as_ref().unwrap(), &there);
    assert_eq!(merged.name, "Local name", "both changed the name");
    assert_eq!(merged.goal, "Linear goal", "only Linear changed the goal");
    assert!(merged.push);
}

#[test]
fn a_milestone_deleted_in_linear_turns_sync_off() {
    let mut m = synced("Offline mode", Some("ms-1"));
    m.milestone_was_deleted();
    assert_eq!(m.linear, None);
    assert!(!m.sync_to_linear);
    assert_eq!(m.linear_note.as_deref(), Some(MILESTONE_DELETED));
    m.set_linear_sync(true);
    assert_eq!(m.linear_note, None);

    let mut off = synced("Offline mode", Some("ms-1"));
    off.set_linear_sync(false);
    assert!(off.linear.is_some(), "kept, in case it's turned on again");
    assert!(eligible(&[off], &board(true)).is_empty());
}

#[test]
fn a_card_joining_or_leaving_a_mission_moves_its_issue() {
    let board = board(true);
    let all = [synced("Offline mode", Some("ms-1"))];
    let seen = [LinearMilestoneId::from("ms-1")];
    let change = |mission, milestone, seen: &[LinearMilestoneId]| {
        milestone_change(&card(&board, mission, milestone), &all, &board, seen)
    };
    let own = Some(all[0].id);
    assert_eq!(change(own, None, &seen), Change::Set(seen[0].clone()));
    assert_eq!(
        change(own, None, &[]),
        Change::Keep,
        "its milestone wasn't seen this time"
    );
    assert_eq!(change(None, None, &seen), Change::Keep);
    assert_eq!(
        change(None, Some("ms-2"), &seen),
        Change::Keep,
        "no mission mirrors it"
    );
}

#[test]
fn an_edited_card_that_left_a_synced_mission_clears_the_milestone() {
    let board = board(true);
    let all = [synced("Offline mode", Some("ms-1"))];
    let left = card(&board, None, Some("ms-1"));
    assert_eq!(milestone_change(&left, &all, &board, &[]), Change::Clear);
}

#[test]
fn a_card_follows_its_issue_between_milestones() {
    let board = board(true);
    let all = [synced("A", Some("ms-1")), synced("B", Some("ms-2"))];
    let (a, b) = (Some(all[0].id), Some(all[1].id));
    assert_eq!(
        pulled(&card(&board, a, Some("ms-1")), Some("ms-2"), &all, &board),
        b
    );
    let out = pulled(&card(&board, b, Some("ms-2")), None, &all, &board);
    assert_eq!(out, None, "taken out of the milestone: out of the mission");
    let new = card(&board, None, None);
    assert_eq!(pulled(&new, Some("ms-1"), &all, &board), a);
    assert_eq!(
        pulled(&new, Some("ms-9"), &all, &board),
        None,
        "no mission mirrors it"
    );
}

#[test]
fn a_move_to_an_unmirrored_milestone_wins_even_when_none_was_known() {
    let board = board(true);
    let all = [synced("A", Some("ms-1"))];
    let joined = card(&board, Some(all[0].id), None);
    assert_eq!(pulled(&joined, Some("ms-9"), &all, &board), None);
}

#[test]
fn a_mission_that_doesnt_sync_ignores_milestones() {
    let board = board(true);
    let mut local = synced("Local", Some("ms-2"));
    local.sync_to_linear = false;
    let own = Some(local.id);
    let inside = card(&board, own, Some("ms-2"));
    assert_eq!(pulled(&inside, None, &[local], &board), own);
}

#[test]
fn a_milestone_in_another_project_is_not_the_missions() {
    let board = board(true);
    let mut m = synced("Offline mode", Some("elsewhere"));
    let project = LinearProjectId::from("p");
    assert!(synced_milestone(&m, Some(&project)).is_some());
    m.linear.as_mut().unwrap().project_id = LinearProjectId::from("other");
    assert_eq!(
        synced_milestone(&m, Some(&project)),
        None,
        "so a new one is made"
    );
    assert_eq!(eligible(&[m], &board).len(), 1);
}

#[test]
fn old_missions_decode_with_sync_off() {
    let mut m = mission("Old", "g");
    let json = serde_json::to_string(&m).unwrap();
    let bare = json.replace(r#""syncToLinear":false,"#, "");
    assert_ne!(json, bare);
    let old: Mission = serde_json::from_str(&bare).unwrap();
    assert!(!old.sync_to_linear);
    assert_eq!((&old.linear, &old.linear_note), (&None, &None));
    m = synced("Old", Some("ms"));
    m.linear_note = Some("note".to_owned());
    let json = serde_json::to_string(&m).unwrap();
    assert!(json.contains(r#""milestoneID":"ms""#));
    assert_eq!(serde_json::from_str::<Mission>(&json).unwrap(), m);
}
