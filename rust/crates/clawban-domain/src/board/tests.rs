use std::collections::HashSet;

use super::alive::AliveBoards;
use super::canvas::Canvas;
use super::completion::{CompletionPlan, sidebar_icon};
use super::fixtures::*;
use super::link::{DeepLink, canvas_link, parse_canvas_link};
use super::workspace::{ByRole, ThreadModel};
use super::*;
use crate::agent_runtime::RuntimeKind;
use crate::card::agent::AgentStatus;
use crate::color::HexColor;
use crate::coordinator::report::events_thread;
use crate::ids::CanvasId;
use crate::inbox::InboxKind;
use crate::pr::PrState;

/// A board's JSON without the field `name`.
fn without(json: &str, name: &str) -> String {
    let mut object: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(json).unwrap();
    assert!(object.remove(name).is_some(), "{name} was saved");
    serde_json::to_string(&object).unwrap()
}

// YourTurnTests

fn turn_card(board: &Board, change: impl FnOnce(&mut CardAgent)) -> Card {
    let mut card = card_with(board, "Push the branch", AgentStatus::Completed);
    edit(&mut card, change);
    card
}

fn is_turn(board: &Board, change: impl FnOnce(&mut CardAgent)) -> bool {
    board.with(&[]).awaits_user(&turn_card(board, change), T0)
}

#[test]
fn finished_without_pr_is_your_turn() {
    let board = project_board("Work");
    assert!(is_turn(&board, |_| {}));
    assert!(is_turn(&board, |a| a.status = AgentStatus::Idle));
    let mut in_review = turn_card(&board, |_| {});
    in_review.column_id = board.column_for(ColumnRole::Review).unwrap().id;
    assert!(board.with(&[]).awaits_user(&in_review, T0));
    let card = turn_card(&board, |_| {});
    assert!(board.with(&[]).needs_user(&card, T0));
    assert_eq!(card.agent.unwrap().display_state(true), "Your turn");
}

#[test]
fn open_or_unknown_pr_is_not_your_turn() {
    let board = project_board("Work");
    assert!(!is_turn(&board, |a| a.pull_requests =
        vec![pr(1, Some(PrState::Open))]));
    assert!(
        !is_turn(&board, |a| a.pull_requests = vec![pr(1, None)]),
        "its state isn't known yet"
    );
}

#[test]
fn merged_pr_is_not_your_turn() {
    let board = project_board("Work");
    let (merged, closed) = (pr(1, Some(PrState::Merged)), pr(1, Some(PrState::Closed)));
    assert!(!is_turn(&board, |a| a.pull_requests = vec![merged.clone()]));
    assert!(!is_turn(&board, |a| a.pull_requests = vec![merged, closed]));
}

#[test]
fn only_closed_prs_is_your_turn() {
    assert!(is_turn(&project_board("Work"), |a| a.pull_requests =
        vec![pr(1, Some(PrState::Closed))]));
}

#[test]
fn settled_is_not_your_turn() {
    assert!(!is_turn(&project_board("Work"), |a| a.settled = true));
}

#[test]
fn running_or_background_work_is_not_your_turn() {
    let board = project_board("Work");
    assert!(!is_turn(&board, |a| a.status = AgentStatus::Running));
    assert!(!is_turn(&board, |a| a.status = AgentStatus::Starting));
    assert!(!is_turn(&board, |a| a.background_work =
        Some("Watching PR #1".into())));
}

#[test]
fn failed_or_stopped_keep_their_states() {
    use AgentStatus::{Cancelled, Failed, Interrupted, Missing, RolledBack, Unknown};
    for status in [Failed, Interrupted, Cancelled, RolledBack, Missing, Unknown] {
        assert!(
            !is_turn(&project_board("Work"), |a| a.status = status),
            "{status:?}"
        );
    }
}

#[test]
fn done_or_canceled_column_is_not_your_turn() {
    let mut board = project_board("Work");
    board.columns.push(column("Canceled", ColumnRole::Canceled));
    for role in [ColumnRole::Done, ColumnRole::Canceled] {
        let mut card = turn_card(&board, |_| {});
        card.column_id = board.column_for(role).unwrap().id;
        assert!(!board.with(&[]).awaits_user(&card, T0), "{role:?}");
    }
}

#[test]
fn needs_input_takes_precedence() {
    let board = project_board("Work");
    let card = turn_card(&board, |a| a.pending_request_count = 1);
    assert!(!board.with(&[]).awaits_user(&card, T0));
    assert!(board.with(&[]).needs_user(&card, T0));
    assert_eq!(card.agent.unwrap().display_state(true), "Needs input");
    assert!(!is_turn(&board, |a| a.waiting_request =
        Some("Sign in to GitHub".into())));
    assert!(!is_turn(&board, |a| a.status = AgentStatus::Waiting));
}

#[test]
fn needs_you_count_lists_input_first() {
    let board = project_board("Work");
    let mut done = turn_card(&board, |_| {});
    done.column_id = board.column_for(ColumnRole::Done).unwrap().id;
    let cards = [
        turn_card(&board, |_| {}),
        turn_card(&board, |a| a.status = AgentStatus::Running),
        turn_card(&board, |a| a.pending_request_count = 1),
        done,
        turn_card(&board, |a| {
            a.pull_requests = vec![pr(1, Some(PrState::Open))]
        }),
    ];
    let waiting: Vec<_> = board
        .with(&[])
        .cards_needing_user(&cards, T0)
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(
        waiting,
        [cards[2].id, cards[0].id],
        "input first, then your turn"
    );
}

// CompleteBoardTests

#[test]
fn plan_settles_finished_agents_and_skips_live_ones() {
    let mut board = project_board("Eng");
    board.captain = captain("m-1");
    board.minion = minion("n-1");
    let merged = Some(PrState::Merged);
    let card = |thread: &str, status, change: fn(&mut CardAgent)| {
        let mut card = card_with(&board, thread, status);
        edit(&mut card, change);
        card
    };
    let mut with_merged = card("t-merged", AgentStatus::Completed, |_| {});
    edit(&mut with_merged, |a| {
        a.pull_requests = vec![pr(1, merged), pr(2, Some(PrState::Closed))]
    });
    let mut with_open = card("t-open", AgentStatus::Completed, |_| {});
    edit(&mut with_open, |a| {
        a.pull_requests = vec![pr(3, merged), pr(4, Some(PrState::Open))]
    });
    let cards = [
        card("t-done", AgentStatus::Completed, |_| {}),
        card("t-idle", AgentStatus::Idle, |_| {}),
        with_merged,
        card("t-run", AgentStatus::Running, |_| {}),
        with_open,
        card("t-wait", AgentStatus::Waiting, |_| {}),
        card("t-watch", AgentStatus::Completed, |a| {
            a.background_work = Some("Watching PR #5".into())
        }),
        card("t-settled", AgentStatus::Completed, |a| a.settled = true),
    ];
    let plan = CompletionPlan::new(board.with(&[]), &cards);
    assert_eq!(plan.coordinator_threads, ["m-1".into(), "n-1".into()]);
    assert_eq!(plan.cards, [cards[0].id, cards[1].id, cards[2].id]);
    assert_eq!(
        plan.skipped, 4,
        "running, open PR, waiting, background work; the settled one isn't counted"
    );
    let text = plan.message(RuntimeKind::T3);
    assert!(
        text.contains("Settles 5 T3 threads (the captain and minion and 3 finished agents)"),
        "{text}"
    );
    assert!(text.contains("Skips 4 agents"), "{text}");
}

#[test]
fn old_board_json_without_flag_decodes() {
    let mut board = personal_board("Old");
    board.completed_at = Some(T0);
    let json = without(&serde_json::to_string(&board).unwrap(), "completedAt");
    let old: Board = serde_json::from_str(&json).unwrap();
    assert!(!old.is_completed());
    assert_eq!(old.name, "Old");
}

#[test]
fn completed_board_gets_no_mate_notifications() {
    let mut board = personal_board("Eng");
    board.captain = captain("m-1");
    board.minion = minion("n-1");
    let mut card = card_in(&board, ColumnRole::Todo, "Work");
    card.agent = Some(agent("t-1", AgentStatus::Completed));
    assert_eq!(events_thread(&card, board.with(&[])), Some(&"n-1".into()));
    board.completed_at = Some(T0);
    assert_eq!(events_thread(&card, board.with(&[])), None);
}

#[test]
fn sidebar_icon_shows_check_while_completed() {
    let emoji = |e: &str| Some(BoardIcon::Emoji(e.to_owned()));
    let mut board = personal_board("Eng");
    board.icon = emoji("🚀");
    assert_eq!(sidebar_icon(&board), emoji("🚀"));
    board.completed_at = Some(T0);
    assert_eq!(sidebar_icon(&board), emoji("✅"));
    assert_eq!(board.icon, emoji("🚀"), "the board's own icon is kept");
    board.completed_at = None;
    assert_eq!(sidebar_icon(&board), emoji("🚀"));
    board.icon = None;
    assert_eq!(sidebar_icon(&board), None);
}

// AliveBoardsTests

fn alive(capacity: usize, visits: &[BoardId]) -> AliveBoards {
    let mut alive = AliveBoards::default();
    alive.capacity = capacity;
    visits.iter().for_each(|id| alive.visit(*id));
    alive
}

#[test]
fn visit_keeps_stable_slot_order() {
    let [a, b, c] = [(); 3].map(|()| board_id());
    let kept = alive(AliveBoards::default().capacity, &[a, b, c, a]);
    assert_eq!(kept.ids(), [a, b, c]);
}

#[test]
fn evicts_least_recently_visited_past_capacity() {
    let [a, b, c, d] = [(); 4].map(|()| board_id());
    assert_eq!(
        alive(3, &[a, b, c, a, d]).ids(),
        [a, c, d],
        "b was the oldest"
    );
}

#[test]
fn capacity_one_keeps_only_selected() {
    let [a, b] = [(); 2].map(|()| board_id());
    assert_eq!(alive(1, &[a, b]).ids(), [b]);
}

#[test]
fn prune_drops_deleted_boards() {
    let [a, b, c, d] = [(); 4].map(|()| board_id());
    let mut kept = alive(4, &[a, b, c]);
    kept.prune(&HashSet::from([a, c]));
    assert_eq!(kept.ids(), [a, c]);
    kept.capacity = 2;
    kept.visit(d);
    assert_eq!(
        kept.ids(),
        [c, d],
        "b is gone from the visits too, so the oldest of a and c goes"
    );
}

#[test]
fn rendered_includes_selected_before_it_is_recorded() {
    let [a, b] = [(); 2].map(|()| board_id());
    let mut kept = AliveBoards::default();
    assert_eq!(kept.rendered(Some(a)), [a]);
    kept.visit(a);
    assert_eq!(kept.rendered(Some(a)), [a]);
    assert_eq!(kept.rendered(Some(b)), [a, b]);
    assert_eq!(kept.rendered(None), [a]);
}

// StatusColorTests

#[test]
fn accent_precedence_and_linear_sync_toggle() {
    let [yellow, teal, red] = ["#f2c94c", "#14b8a6", "#eb5757"].map(HexColor::parse);
    let mut linear = column("In Progress", ColumnRole::InProgress);
    linear.linear_state_id = Some("s-prog".into());
    linear.color_hex = yellow;
    assert_eq!(linear.accent(true, None), yellow);
    assert_eq!(
        linear.accent(true, teal),
        yellow,
        "Linear's colour beats the role's"
    );
    assert_eq!(linear.accent(false, teal), teal);
    let uncolored = Column {
        color_hex: None,
        ..linear.clone()
    };
    assert_eq!(uncolored.accent(true, teal), teal);
    linear.custom_color_hex = red;
    assert_eq!(
        linear.accent(true, teal),
        red,
        "the column's own colour beats both"
    );
    assert_eq!(
        uncolored.accent(true, None),
        None,
        "the theme's colour for the role"
    );
}

#[test]
fn legacy_personal_board_color_hex_does_not_override_role_color() {
    let mut personal = column("Doing", ColumnRole::InProgress);
    personal.color_hex = HexColor::parse("#F2C94C");
    assert_eq!(personal.synced_color(), None);
    assert_eq!(personal.accent(true, None), None);
    personal.custom_color_hex = HexColor::parse("#22C55E");
    assert_eq!(personal.accent(true, None), HexColor::parse("#22C55E"));
}

#[test]
fn older_board_column_json_decodes_cleanly() {
    let json = r##"{"id":"11111111-1111-1111-1111-111111111111","name":"In Progress","role":"inProgress",
        "linearStateID":"s1","colorHex":"#f2c94c","hidden":false}"##;
    let column: Column = serde_json::from_str(json).unwrap();
    assert_eq!(column.custom_color_hex, None);
    assert!(!column.color_from_linear);
    assert_eq!(column.synced_color(), HexColor::parse("#F2C94C"));
}

// InboxTests, LocalOnlyCardTests

#[test]
fn sidebar_badge_counts_only_what_needs_the_user() {
    let mut board = personal_board("B");
    let count = |board: &Board| board.with(&[]).inbox_needs_user_count();
    assert_eq!(count(&board), 0);
    board.inbox = vec![item(InboxKind::Fyi, "Shipped", T0)];
    assert_eq!(count(&board), 0, "an FYI asks nothing of the user");
    assert_eq!(board.open_inbox_count(), 1);
    let mut held = item(InboxKind::Decision, "With the captain", T0);
    held.discussed_at = Some(T0);
    board.inbox.extend([
        held,
        item(InboxKind::Decision, "Pick", T0),
        item(InboxKind::Action, "Do", T0),
    ]);
    assert_eq!(
        count(&board),
        2,
        "without a captain and minion, open asks count directly"
    );

    board.captain = captain("m");
    board.minion = minion("n");
    assert_eq!(count(&board), 0, "unreviewed items wait for the captain");
    board.inbox[2].reviewed_at = Some(T0);
    assert_eq!(count(&board), 1);
    board.inbox[3].notified_at = Some(T0);
    assert_eq!(
        count(&board),
        2,
        "items older builds notified about still count"
    );
}

#[test]
fn old_board_json_without_inbox_decodes() {
    let mut board = personal_board("B");
    board.inbox = vec![item(InboxKind::Fyi, "Shipped", T0)];
    let json = without(&serde_json::to_string(&board).unwrap(), "inbox");
    let old: Board = serde_json::from_str(&json).unwrap();
    assert!(old.inbox.is_empty());
    assert_eq!(old.open_inbox_count(), 0);
}

#[test]
fn old_card_and_board_json_decode() {
    let mut board = personal_board("Old");
    let mut card = card_in(&board, ColumnRole::Todo, "Old");
    card.local_only = true;
    let old: Card = serde_json::from_str(&without(
        &serde_json::to_string(&card).unwrap(),
        "localOnly",
    ))
    .unwrap();
    assert!(!old.local_only);
    board.create_ticket_for_sessions = false;
    let json = without(
        &serde_json::to_string(&board).unwrap(),
        "createTicketForSessions",
    );
    let old: Board = serde_json::from_str(&json).unwrap();
    assert!(old.create_ticket_for_sessions);
}

#[test]
fn inbox_deep_link_round_trip() {
    let id = board_id();
    assert_eq!(
        DeepLink::Inbox(id).to_string(),
        format!("clawban://board/{id}/inbox")
    );
    assert_eq!(
        DeepLink::parse(&format!("clawban://board/{id}/INBOX")),
        Some(DeepLink::Inbox(id))
    );
    for name in ["mate", "captain"] {
        let link = format!("clawban://board/{id}/{name}");
        assert_eq!(DeepLink::parse(&link), Some(DeepLink::Captain(id)));
    }
    for link in [
        DeepLink::Inbox(id),
        DeepLink::Captain(id),
        DeepLink::Board(id),
    ] {
        assert_eq!(DeepLink::parse(&link.to_string()), Some(link));
    }
}

// Not in Swift's listed files

#[test]
fn a_full_board_round_trips_through_json() {
    let mut board = project_board("Everything");
    board.captain = captain("m");
    board.minion = minion("n");
    board.icon = Some(BoardIcon::Emoji("🚀".into()));
    board.notify_captain = false;
    board.inbox = vec![item(InboxKind::Decision, "Pick", T0)];
    board.canvases = vec![
        serde_json::from_str::<Canvas>(
            r#"{"id":"c1","title":"Plan","version":2,"updatedAt":"2026-12-01T10:00:00Z"}"#,
        )
        .unwrap(),
    ];
    let json = serde_json::to_string(&board).unwrap();
    assert_eq!(serde_json::from_str::<Board>(&json).unwrap(), board);
}

#[test]
fn canvas_links_escape_and_parse() {
    let id = board_id();
    let link = canvas_link(id, &CanvasId::new("ab-12"));
    assert_eq!(parse_canvas_link(&link), Some((id, CanvasId::new("ab-12"))));
    assert_eq!(
        canvas_link(id, &CanvasId::new("a/b")),
        format!("clawban://canvas/{id}/a%2Fb")
    );
    assert_eq!(DeepLink::parse(&link), Some(DeepLink::Board(id)));
}

/// The parts of a card, a board and a canvas that came later, from the tests of what they're for.
#[test]
fn later_fields_are_saved_and_left_out_when_unset() {
    fn round<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T) -> (String, T) {
        let json = serde_json::to_string(value).unwrap();
        let back = serde_json::from_str(&json).unwrap();
        (json, back)
    }
    let mut board = personal_board("Old");
    let mut card = card_in(&board, ColumnRole::Todo, "Old");
    let (json, old) = round(&card);
    assert_eq!(old, card);
    for later in [
        "t3",
        "prLabels",
        "prLabelOverride",
        "titleFollowsThread",
        "autoMove",
    ] {
        assert!(!json.contains(&format!("\"{later}\"")), "{later}: {json}");
    }
    assert!(old.moves_with_agent && !old.title_follows_thread);
    card.pr_labels = vec!["bug".to_owned(), "help wanted".to_owned()];
    card.pr_label_override = Some(vec![]);
    assert_eq!(round(&card).1, card, "no labels is not the board's labels");

    let (json, old) = round(&board);
    assert_eq!(old, board);
    for later in [
        "lastTaskProjectID",
        "captainInstructions",
        "canvases",
        "models",
        "captain",
        "minion",
    ] {
        assert!(!json.contains(&format!("\"{later}\"")), "{later}: {json}");
    }
    let canvas = r#"{"id":"abc","title":"Status","version":3,"updatedAt":"2026-12-10T12:00:00Z"}"#;
    let mut canvas: Canvas = serde_json::from_str(canvas).unwrap();
    assert!(!canvas.favorite && canvas.summary.is_none() && canvas.mission_id.is_none());
    canvas.summary = Some("Plan and status".to_owned());
    canvas.favorite = true;
    canvas.mission_id = Some(mission_id());
    let (json, back) = round(&canvas);
    assert!(json.contains(r#""description":"Plan and status""#) && json.contains("\"mission\""));
    assert_eq!(back, canvas);
    board.canvases = vec![canvas];
    board.models = Some(ByRole {
        minion: Some(ThreadModel {
            provider: "codex".to_owned(),
            model: "x".to_owned(),
        }),
        ..ByRole::default()
    });
    assert_eq!(round(&board).1, board);
}
