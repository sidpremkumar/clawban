//! From `MissionMentionTests`: links to missions, and picking one in the chat. A mission's [`facts`] are what the
//! picker searches.
//!
//! [`facts`]: super::super::Mission::facts

use super::super::{Mission, MissionPhase};
use super::world::World;
use crate::board::link::DeepLink;
use crate::board::mission_facts::MissionFacts;
use crate::board::{Board, fixtures};
use crate::coordinator::updates::{self, Role};
use crate::ids::MissionId;
use crate::search::mentions;

fn facts(title: &str, goal: &str, phase: MissionPhase) -> MissionFacts {
    let mut w = World::planning(false);
    w.m = Mission::new(fixtures::mission_id(), title, goal, fixtures::T0);
    w.m.phase = phase;
    w.m.facts(&w.site())
}

fn planning(title: &str, goal: &str) -> MissionFacts {
    facts(title, goal, MissionPhase::Planning)
}

fn found(all: &[MissionFacts], query: &str) -> Vec<MissionId> {
    let hits = mentions::missions(all, query, 8);
    hits.iter().map(|m| m.id).collect()
}

#[test]
fn a_mission_link_round_trips() {
    let id = fixtures::mission_id();
    let link = DeepLink::Mission(id);
    assert_eq!(link.to_string(), format!("clawban://mission/{id}"));
    assert_eq!(DeepLink::parse(&link.to_string()), Some(link));
}

#[test]
fn search_lists_open_missions_only() {
    let all = [
        planning("Offline mode", ""),
        facts("Old thing", "", MissionPhase::Done),
        planning("Search", ""),
        facts("Dropped", "", MissionPhase::Cancelled),
    ];
    assert_eq!(found(&all, ""), [all[0].id, all[2].id]);
}

#[test]
fn search_ranks_title_prefix_then_words_then_goal() {
    let all = [
        planning("Alpha", "make sync work offline"),
        planning("Work on offline sync", ""),
        planning("Offline mode", ""),
    ];
    assert_eq!(found(&all, "offline"), [all[2].id, all[1].id, all[0].id]);
    assert!(found(&all, "zzz").is_empty());
}

#[test]
fn typing_mission_lists_them_all() {
    let all = [planning("Offline mode", ""), planning("Search", "")];
    assert_eq!(found(&all, "miss").len(), 2);
}

#[test]
fn search_honours_the_limit() {
    let all: Vec<_> = (0..6).map(|i| planning(&format!("M{i}"), "")).collect();
    assert_eq!(mentions::missions(&all, "", 3).len(), 3);
}

#[test]
fn a_reference_is_a_markdown_link_to_the_mission() {
    let m = planning("Offline [beta] mode", "");
    let expected = format!("[Mission: Offline (beta) mode](clawban://mission/{})", m.id);
    assert_eq!(mentions::mission_reference(&m), expected);
}

#[test]
fn inserting_at_the_cursor_spaces_the_reference() {
    let reference = mentions::mission_reference(&planning("Offline mode", ""));
    let (text, cursor) = mentions::insert("see and more", Some(3), &reference);
    assert_eq!(text, format!("see {reference} and more"));
    assert_eq!(cursor, format!("see {reference}").len());
}

#[test]
fn inserting_replaces_the_at_token() {
    let reference = mentions::mission_reference(&planning("Offline mode", ""));
    let text = "check @off";
    let token = mentions::token(text, text.len()).unwrap();
    let (text, _) = mentions::replace(text, token.range, &reference);
    assert_eq!(text, format!("check {reference} "));
}

#[test]
fn mates_are_told_about_mission_links() {
    let board: Board = fixtures::personal_board("B");
    assert!(board.minion.is_none());
    let first = updates::pending(Some(17), Role::Captain)[0];
    assert_eq!(first.version, 18);
    assert!(first.text().contains("clawban://mission/"));
    let minion = updates::pending(Some(17), Role::Minion);
    let versions: Vec<_> = minion.iter().map(|e| e.version).collect();
    assert_eq!(
        versions,
        [19, 21, 24, 25, 28],
        "only the later ones that reach a minion"
    );
}
