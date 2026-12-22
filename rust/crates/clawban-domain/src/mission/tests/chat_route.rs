//! From `MissionChatRouteTests`: which conversation a mission's tab shows, and writing on the message board.

use super::super::mates::{ChatRoute, MateStart, recipients, short_name};
use super::super::{Mission, MissionPhase};
use super::world::{has, mission_in};
use crate::board::{Board, fixtures};
use crate::coordinator::{CrewMember, MissionMate};
use crate::ids::MessageId;
use crate::time::Span;

fn mate(thread: &str, settled: bool) -> Option<MissionMate> {
    let mut mate = MissionMate::new(thread, fixtures::T0);
    mate.settled = settled;
    Some(mate)
}

fn mission(title: &str, phase: MissionPhase, mate: Option<MissionMate>) -> Mission {
    let mut m = mission_in(phase, title);
    m.mate = mate;
    m
}

fn route(m: &Mission, start: MateStart) -> ChatRoute<'_> {
    ChatRoute::new(Some(m), start, fixtures::T0)
}

fn board_with_missions() -> (Board, Vec<Mission>) {
    let mut board = fixtures::project_board("Trailhead");
    board.captain = fixtures::captain("mate-1");
    let missions = vec![
        mission(
            "Offline mode",
            MissionPhase::Build,
            mate("mm-offline", false),
        ),
        mission("Legacy", MissionPhase::Build, None),
        mission("Settled", MissionPhase::Checks, mate("mm-settled", true)),
        mission("Done", MissionPhase::Done, mate("mm-done", false)),
        mission("Sync", MissionPhase::Planning, mate("mm-sync", false)),
    ];
    (board, missions)
}

#[test]
fn the_boards_tab_shows_the_captain() {
    let route = ChatRoute::new(None, MateStart::NotTried, fixtures::T0);
    assert_eq!(route, ChatRoute::Captain);
    assert_eq!((route.mate(), route.note()), (None, None));
}

#[test]
fn a_mission_with_its_own_mate_shows_that_mate() {
    let m = mission("Offline mode", MissionPhase::Build, mate("mm-1", false));
    let route = route(&m, MateStart::NotTried);
    assert_eq!(route.mate().unwrap().thread.thread_id.as_str(), "mm-1");
    assert_eq!(route.note(), None);
}

#[test]
fn a_mission_from_before_mission_mates_stays_with_the_captain_while_it_is_handed_off() {
    let m = mission("Offline mode", MissionPhase::Build, None);
    let route = route(&m, MateStart::NotTried);
    assert_eq!(route, ChatRoute::HandingOff);
    assert_eq!((route.mate(), route.note()), (None, Some("handing off…")));
}

#[test]
fn a_settled_mate_on_an_open_mission_falls_back_to_the_captain() {
    let m = mission("Offline mode", MissionPhase::Build, mate("mm-old", true));
    assert_eq!(route(&m, MateStart::NotTried), ChatRoute::HandingOff);
}

#[test]
fn after_a_failed_start_the_tab_says_with_board_captain_even_once_a_retry_is_allowed() {
    let m = mission("Offline mode", MissionPhase::Build, None);
    for since in [Span::seconds(10), Span::seconds(301)] {
        let failed = MateStart::FailedAt(fixtures::T0);
        let route = ChatRoute::new(Some(&m), failed, fixtures::T0 + since);
        assert_eq!(route, ChatRoute::WithCaptain);
        assert_eq!(route.note(), Some("with board captain"));
    }
}

#[test]
fn a_start_in_flight_says_handing_off() {
    let mut m = mission("Offline mode", MissionPhase::Build, None);
    assert_eq!(route(&m, MateStart::InFlight), ChatRoute::HandingOff);
    m.mate = mate("mm-new", false);
    let now = route(&m, MateStart::InFlight);
    assert_eq!(now.mate().unwrap().thread.thread_id.as_str(), "mm-new");
}

#[test]
fn recipients_are_the_captain_then_open_missions_with_their_own_mate() {
    let (board, missions) = board_with_missions();
    let all = recipients(&board, &missions);
    let shown: Vec<_> = all
        .iter()
        .map(|r| (r.label.as_str(), r.thread.thread_id.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Board captain", "mate-1"),
            ("Offline mode", "mm-offline"),
            ("Sync", "mm-sync")
        ]
    );
    assert_eq!((all[0].mission, &all[0].to), (None, &CrewMember::Captain));
    assert_eq!(all[1].mission, Some(missions[0].id));
    assert_eq!(
        all[1].to,
        CrewMember::MissionMate("Offline mode".to_owned())
    );
}

#[test]
fn no_captain_no_board_recipient() {
    assert!(recipients(&fixtures::project_board("Empty"), &[]).is_empty());
}

#[test]
fn a_message_is_kept_in_the_users_words_and_delivered_with_a_prefix() {
    let (mut board, missions) = board_with_missions();
    let to = recipients(&board, &missions).remove(1);
    let id = MessageId::random_from([1; 16]);
    let message = to
        .message("  Use the 50 MB cap  ", id, fixtures::T0)
        .unwrap();
    let delivered = to.delivered(&message.text);
    board.post(message);
    let [post] = board.crew_messages.as_slice() else {
        panic!("one post")
    };
    assert_eq!(post.from, CrewMember::User);
    assert_eq!(
        post.to,
        Some(CrewMember::MissionMate("Offline mode".to_owned()))
    );
    assert_eq!(post.mission_id, Some(missions[0].id));
    assert_eq!(post.text, "Use the 50 MB cap");
    assert!(delivered.starts_with("[Message board] From the user: Use the 50 MB cap"));
    has(&delivered, &["clawban_post_to_board"]);
}

#[test]
fn a_message_to_the_captain_says_how_to_reach_a_missions_mate() {
    let (board, missions) = board_with_missions();
    let to = recipients(&board, &missions).remove(0);
    has(
        &to.delivered("How are the missions?"),
        &["clawban_tell_mission_mate"],
    );
    let id = MessageId::random_from([1; 16]);
    let message = to
        .message("How are the missions?", id, fixtures::T0)
        .unwrap();
    assert_eq!(
        (message.to, message.mission_id),
        (Some(CrewMember::Captain), None)
    );
}

#[test]
fn blank_text_is_no_message() {
    let (board, missions) = board_with_missions();
    let to = recipients(&board, &missions).remove(0);
    let id = MessageId::random_from([1; 16]);
    assert_eq!(to.message(" \n ", id, fixtures::T0), None);
}

#[test]
fn a_failed_send_says_the_message_was_kept() {
    let (board, missions) = board_with_missions();
    let all = recipients(&board, &missions);
    assert_eq!(
        all[1].couldnt_reach("T3 is down"),
        "Saved on the board, but couldn't reach \"Offline mode\"'s mate: T3 is down"
    );
    assert_eq!(
        all[0].couldnt_reach("T3 is down"),
        "Saved on the board, but couldn't reach the board's captain: T3 is down"
    );
}

#[test]
fn short_names() {
    let mate = CrewMember::MissionMate("Offline mode".to_owned());
    assert_eq!(short_name(Some(&mate), true), "mission mate");
    assert_eq!(short_name(Some(&mate), false), "mission mate: Offline mode");
    assert_eq!(
        short_name(Some(&CrewMember::Captain), true),
        "board captain"
    );
    assert_eq!(short_name(None, false), "everyone");
}
