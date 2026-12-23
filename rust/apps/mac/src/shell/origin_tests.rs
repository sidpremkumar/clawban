use clawban_domain::card::LinearIssueLink;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::MissionId;

use super::*;
use crate::testing::{Demo, demo_engine};

const T0: Timestamp = Timestamp::from_unix(100);
const T1: Timestamp = Timestamp::from_unix(200);

fn agent(status: AgentStatus) -> CardAgent {
    CardAgent {
        link: Some("https://app.t3.codes/threads/e/t".to_owned()),
        last_finished_at: Some(T0),
        ..CardAgent::new("t-1", status, T0)
    }
}

fn board() -> Board {
    let demo = demo_engine();
    let view = demo.engine.view();
    let mut board = view.board(demo.board("Trailhead")).unwrap().clone();
    board.name = "OVH Migration".to_owned();
    board
}

fn mission(demo: &Demo) -> (Board, Mission) {
    let view = demo.engine.view();
    let boards = view.boards();
    let mission = boards.iter().find_map(|b| view.missions_on(b.id).first());
    let (board, mission) = view.mission(mission.unwrap().id).unwrap();
    let mut mission = mission.clone();
    mission.title = "Debezium claim-check".to_owned();
    (board.clone(), mission)
}

fn any_card(demo: &Demo) -> Card {
    let view = demo.engine.view();
    let mut card = view
        .cards_on(demo.board("Trailhead"))
        .next()
        .unwrap()
        .clone();
    card.title = "Nightly migration of the claim table".to_owned();
    (card.agent, card.linear, card.mission_id) = (None, None, None);
    card
}

#[test]
fn the_second_line_names_the_board_then_who_is_asking() {
    let board = board();
    let (_, mission) = mission(&demo_engine());
    assert_eq!(
        Origin::captain(&board).subtitle(),
        "OVH Migration › ⛵ Captain"
    );
    assert_eq!(Origin::inbox(&board).subtitle(), "OVH Migration › 📥 Inbox");
    assert_eq!(
        Origin::mission(&mission, &board).subtitle(),
        "OVH Migration › 🎯 Mission: Debezium claim-check"
    );
}

#[test]
fn a_cards_agent_is_named_under_its_mission_by_the_linear_id() {
    let demo = demo_engine();
    let (board, (_, mission)) = (board(), mission(&demo));
    let mut card = any_card(&demo);
    card.linear = Some(LinearIssueLink::new(
        "i",
        "PLA-1999",
        "https://linear.app/x",
    ));
    card.agent = Some(agent(AgentStatus::Completed));
    card.mission_id = Some(mission.id);

    let origin = Origin::card(&card, &board, std::slice::from_ref(&mission));
    assert_eq!(origin.card, Some(card.id));
    assert_eq!(
        origin.subtitle(),
        "OVH Migration › 🎯 Mission: Debezium claim-check › 🤖 Agent · PLA-1999"
    );

    let bare = any_card(&demo);
    assert_eq!(
        Origin::card(&bare, &board, &[]).subtitle(),
        "OVH Migration › Nightly migration of the claim table"
    );
    let stage = Card {
        mission_id: Some(mission.id),
        title: "a".repeat(60),
        ..bare
    };
    assert_eq!(
        Origin::card(&stage, &board, &[mission]).speaker_label(),
        format!("🎯 Mission: Debezium claim-check › {}…", "a".repeat(39))
    );
}

#[test]
fn long_names_are_cut_to_one_short_line() {
    assert_eq!(short("Line one\nline two"), "Line one");
    let cut = short(&"a".repeat(60));
    assert_eq!(cut.chars().count(), 40);
    assert!(cut.ends_with('…'));
}

fn note(target: Option<Target>) -> Notification {
    Notification {
        id: "n".to_owned(),
        title: "Captain has a question".to_owned(),
        body: "Ship it?".to_owned(),
        target,
        card: None,
        sound: true,
    }
}

#[test]
fn a_notification_carries_its_origin_group_and_link() {
    let demo = demo_engine();
    let (view, board) = (demo.engine.view(), demo.board("Trailhead"));
    let content = content(&note(Some(Target::Board(board))), Some(&view));
    assert_eq!(content.body, "Trailhead › ⛵ Captain\nShip it?");
    assert_eq!(content.group, Some(format!("board-{board}")));
    // The link is what comes back with the click.
    let link = content.link.unwrap().to_string();
    assert_eq!(
        crate::platform::links::parse(&link),
        Some(DeepLink::Captain(board))
    );
}

#[test]
fn a_notification_about_nothing_is_only_its_words() {
    let demo = demo_engine();
    let expected = Content {
        body: "Ship it?".to_owned(),
        group: None,
        link: None,
    };
    assert_eq!(content(&note(None), Some(&demo.engine.view())), expected);
    assert_eq!(content(&note(None), None), expected);
}

#[test]
fn who_is_asking_is_worked_out_from_the_link() {
    let demo = demo_engine();
    let (view, board) = (demo.engine.view(), demo.board("Trailhead"));
    let card = view.cards_with_agents().next().unwrap();
    let speaker = |link| Origin::of(link, &view).map(|o| o.speaker);
    assert!(matches!(
        speaker(DeepLink::Card(card.id)),
        Some(Speaker::Agent { .. })
    ));
    assert_eq!(speaker(DeepLink::Captain(board)), Some(Speaker::Captain));
    assert_eq!(speaker(DeepLink::Inbox(board)), Some(Speaker::Inbox));
    assert_eq!(speaker(DeepLink::Card(CardId::from_bytes([1; 16]))), None);
    assert_eq!(
        speaker(DeepLink::Mission(MissionId::from_bytes([1; 16]))),
        None
    );
}

#[test]
fn an_agent_chat_link_comes_back_as_it_was() {
    let id = CardId::from_bytes([7; 16]);
    let link = DeepLink::AgentChat(id);
    assert_eq!(link.to_string(), format!("clawban://card/{id}/chat"));
    for link in [link, DeepLink::Card(id)] {
        assert_eq!(crate::platform::links::parse(&link.to_string()), Some(link));
    }
}

/// The demo with an agent of this status on a Trailhead card.
fn with_agent(status: AgentStatus) -> (View, Card) {
    let demo = demo_engine();
    let mut card = any_card(&demo);
    card.title = "Fix it".to_owned();
    card.agent = Some(agent(status));
    let mut work = demo.engine.view().workspace().clone();
    work.cards.put(card.clone());
    (View::new(work.into()), card)
}

fn tap(link: Option<DeepLink>) -> Tap {
    Tap {
        title: "Agent finished, your turn".to_owned(),
        link,
        card: None,
    }
}

#[test]
fn your_turn_opens_the_agents_chat() {
    let (view, card) = with_agent(AgentStatus::Completed);
    let to_card = tap(Some(DeepLink::Card(card.id)));
    assert_eq!(
        destination(&to_card, &view),
        Some(DeepLink::AgentChat(card.id))
    );
    let (busy, card) = with_agent(AgentStatus::Running);
    let to_card = tap(Some(DeepLink::Card(card.id)));
    assert_eq!(destination(&to_card, &busy), Some(DeepLink::Card(card.id)));
    assert_eq!(destination(&tap(None), &view), None);
}

#[test]
fn landing_names_the_board_the_card_and_who_asked() {
    let (view, card) = with_agent(AgentStatus::Completed);
    let tap = tap(Some(DeepLink::Card(card.id)));
    let landing = Landing::of(&tap, DeepLink::AgentChat(card.id), &view, T0).unwrap();
    assert_eq!(landing.origin.board_id, card.board_id);
    assert_eq!(landing.origin.card, Some(card.id));
    assert_eq!(
        landing.text(),
        "Agent finished, your turn — 🤖 Agent · Fix it"
    );
    let gone = DeepLink::Card(CardId::from_bytes([1; 16]));
    assert_eq!(Landing::of(&tap, gone, &view, T0), None);
}

#[test]
fn a_chat_about_a_card_points_at_that_card() {
    let (view, card) = with_agent(AgentStatus::Completed);
    let inbox = DeepLink::Inbox(card.board_id);
    let pointed = |id| {
        let tap = Tap {
            card: id,
            ..tap(Some(inbox))
        };
        Landing::of(&tap, inbox, &view, T0).unwrap().origin.card
    };
    assert_eq!(pointed(Some(card.id)), Some(card.id));
    assert_eq!(pointed(None), None);
    let gone = CardId::from_bytes([1; 16]);
    assert_eq!(pointed(Some(gone)), None);
}

#[test]
fn the_card_to_point_at_is_the_newer_one() {
    let board = board();
    let [a, b] = [1, 2].map(|n| CardId::from_bytes([n; 16]));
    let landing = |card, at| Landing {
        title: "t".to_owned(),
        origin: Origin {
            card,
            ..Origin::captain(&board)
        },
        at,
    };
    let picked = Spotlight {
        card: b,
        board: board.id,
        at: T1,
    };
    let target = |landing: Option<Landing>, picked| {
        Spotlight::target(landing.as_ref(), picked).map(|s| s.card)
    };
    assert_eq!(target(None, None), None);
    assert_eq!(target(Some(landing(Some(a), T0)), None), Some(a));
    assert_eq!(target(None, Some(picked)), Some(b));
    assert_eq!(target(Some(landing(Some(a), T0)), Some(picked)), Some(b));
    let later = Timestamp::from_unix(300);
    assert_eq!(target(Some(landing(Some(a), later)), Some(picked)), Some(a));
    // A landing without a card doesn't take the picked card's place.
    assert_eq!(target(Some(landing(None, later)), Some(picked)), Some(b));
    assert_eq!(target(Some(landing(None, later)), None), None);
}
