//! Where a notification says it comes from.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::time::Span;

use super::Crew;
use crate::notify::Badge;
use crate::notify::origin::{Origin, Pointer, Speaker};
use crate::ports::Target;
use crate::testing::{Rig, T0, agent};

fn subtitle(rig: &Rig, target: Target) -> String {
    Origin::of(target, &rig.view()).unwrap().subtitle()
}

/// A board with a mission named after its goal.
fn mission(rig: &Rig, board: BoardId, goal: &str) -> Target {
    Target::Mission(rig.propose(board, goal))
}

// NotificationOriginTests

#[test]
fn a_subtitle_names_the_board_then_who_asks() {
    let rig = Rig::new();
    let board = rig.project("OVH Migration");
    assert_eq!(
        subtitle(&rig, Target::Board(board)),
        "OVH Migration › ⛵ Captain"
    );
    assert_eq!(
        subtitle(&rig, Target::Inbox(board)),
        "OVH Migration › 📥 Inbox"
    );
    let mission = mission(&rig, board, "Claim check");
    assert_eq!(
        subtitle(&rig, mission),
        "OVH Migration › 🎯 Mission: Claim check"
    );
}

#[test]
fn an_agent_is_named_after_its_mission_and_linear_issue() {
    let rig = Rig::new();
    let board = rig.linear("OVH Migration", "t", None);
    let id = rig.propose(board, "Claim check");
    let card = rig.add_synced(board, 1999);
    rig.set_agent(card, agent("t-1", AgentStatus::Completed));
    rig.put(|work| {
        work.cards.edit(card, |card| card.mission_id = Some(id));
    });
    let origin = Origin::of(Target::Card(card), &rig.view()).unwrap();
    assert!(matches!(origin.speaker, Speaker::Agent { .. }));
    assert_eq!(origin.card, Some(card));
    assert_eq!(
        origin.subtitle(),
        "OVH Migration › 🎯 Mission: Claim check › 🤖 Agent · ENG-1999"
    );
    let plain = rig.add_local(board, ColumnRole::InProgress, "Nightly migration");
    assert_eq!(
        subtitle(&rig, Target::Card(plain)),
        "OVH Migration › Nightly migration"
    );
}

#[test]
fn a_long_name_is_cut_to_one_short_line() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let name = |title: &str| {
        let card = rig.add(board, ColumnRole::Todo, title);
        Origin::of(Target::Card(card), &rig.view())
            .unwrap()
            .speaker_label()
    };
    assert_eq!(name("Line one\nline two"), "Line one");
    let long = name(&"a".repeat(60));
    assert_eq!(long.chars().count(), 40);
    assert!(long.ends_with('…'));
}

#[test]
fn nothing_is_said_of_what_is_gone() {
    let rig = Rig::new();
    let gone = CardId::from_bytes([1; 16]);
    assert_eq!(Origin::of(Target::Card(gone), &rig.view()), None);
}

#[test]
fn the_bar_after_a_click_names_the_notification_and_who_asked() {
    let crew = Crew::new(AgentStatus::Completed);
    let origin = Origin::of(Target::Card(crew.card), &crew.view()).unwrap();
    assert_eq!(
        origin.landing("Agent finished, your turn"),
        "Agent finished, your turn — 🤖 Agent · Fix the export"
    );
}

#[test]
fn the_newer_of_a_landing_and_a_spotlight_is_pointed_at() {
    let at = |card: u8, seconds: i64| Pointer {
        board: BoardId::from_bytes([9; 16]),
        card: CardId::from_bytes([card; 16]),
        at: T0 + Span::seconds(seconds),
    };
    let (landing, spotlight) = (at(1, 100), at(2, 200));
    assert_eq!(Pointer::newest(None, None), None);
    assert_eq!(Pointer::newest(Some(landing), None), Some(landing));
    assert_eq!(Pointer::newest(None, Some(spotlight)), Some(spotlight));
    assert_eq!(
        Pointer::newest(Some(landing), Some(spotlight)),
        Some(spotlight)
    );
    let later = at(1, 300);
    assert_eq!(Pointer::newest(Some(later), Some(spotlight)), Some(later));
}

#[test]
fn the_badge_counts_what_waits_on_the_user() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let badge = Badge::default();
    badge.update(&rig.engine);
    assert_eq!(rig.fakes.notifier.badge(), 0);
    let mut done = agent("t-1", AgentStatus::Completed);
    done.last_finished_at = Some(T0);
    rig.add_agent(board, ColumnRole::InProgress, done);
    badge.update(&rig.engine);
    assert_eq!(rig.fakes.notifier.badge(), 1);
}
