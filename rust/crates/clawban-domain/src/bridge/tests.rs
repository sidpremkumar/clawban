use super::focus::*;
use super::*;
use crate::board::Board;
use crate::board::fixtures::*;
use crate::board::mission_facts::MissionStanding;
use crate::card::agent::AgentStatus;
use crate::coordinator::nudge::{
    MAX_AGE as NUDGE_MAX_AGE, MAX_NUDGES, ReminderState, coordinator_has_it,
};
use crate::inbox::InboxKind;
use crate::time::Span;

/// A board whose captain doesn't hear its events, so a finished card is the user's.
fn board(name: &str) -> Board {
    let mut board = project_board(name);
    board.captain = captain(&format!("captain-{name}"));
    board.notify_captain = false;
    board
}

fn asking(on: &Board, title: &str, seconds: i64) -> Card {
    let mut card = card_with(on, title, AgentStatus::Waiting);
    edit(&mut card, |a| {
        a.waiting_request = Some("Run `rm -rf build`?".into());
        a.waiting_kind = Some(RequestKind::Approval);
        a.updated_at = Some(after(seconds));
    });
    card
}

fn kinds(items: &[Item]) -> Vec<String> {
    let kind = |item: &Item| match &item.kind {
        ItemKind::AgentRequest(w) => format!("agent:{}", w.card_label),
        ItemKind::MissionQuestion { ask, .. } => format!("question:{}", ask.question),
        ItemKind::MissionContinue { mission_title, .. } => format!("continue:{mission_title}"),
        ItemKind::Inbox(i) => format!("inbox:{}", i.summary),
        ItemKind::Card { title, .. } => format!("card:{title}"),
    };
    items.iter().map(kind).collect()
}

fn planning(title: &str) -> MissionFacts {
    MissionFacts::new(mission_id(), title, "g", MissionStanding::Planning)
}

#[test]
fn an_agent_watching_its_pr_is_not_on_the_bridge() {
    let b = board("B");
    let mut card = card_with(&b, "Watching", AgentStatus::Waiting);
    let found = |card: &Card| kinds(&items(b.with(&[]), std::slice::from_ref(card), T0));
    assert!(found(&card).is_empty());
    edit(&mut card, |a| a.waiting_request = Some("Which?".into()));
    assert_eq!(found(&card), ["agent:Watching"]);
    edit(&mut card, |a| {
        a.waiting_request = None;
        a.runtime = Some(RuntimeKind::Rex);
    });
    assert_eq!(found(&card), ["agent:Watching"]);
}

// BridgeTests

#[test]
fn blocking_comes_before_review_and_a_stopped_agent_before_a_mission_before_the_minion() {
    let mut b = board("B");
    let cards = [
        finished(&b, "Done", -900),
        card_with(&b, "Failed", AgentStatus::Failed),
        asking(&b, "Asking", 50),
    ];
    let mut mission = planning("M");
    mission.questions = vec![MissionAsk {
        id: question_id(),
        question: "Which token lifetime?".into(),
        asked_at: after(10),
    }];
    b.inbox = vec![
        item(InboxKind::Decision, "Pick a region", T0),
        item(InboxKind::Fyi, "Deployed", T0),
    ];
    let found = ordered(items(b.with(&[mission]), &cards, after(3600)));
    assert_eq!(
        kinds(&found),
        [
            "agent:Asking",
            "question:Which token lifetime?",
            "inbox:Pick a region",
            "card:Failed",
            "card:Done"
        ],
        "FYIs stay on the board"
    );
    let tiers: Vec<_> = found.iter().map(|i| i.tier).collect();
    assert_eq!(
        tiers,
        [
            Tier::Blocking,
            Tier::Blocking,
            Tier::Blocking,
            Tier::Review,
            Tier::Review
        ]
    );
    assert_eq!(
        counts_text(&found).as_deref(),
        Some("3 blocking work · 2 to review")
    );
    assert_eq!(counts_text(&[]), None);
}

#[test]
fn the_longest_wait_comes_first_across_boards() {
    let (one, two) = (board("One"), board("Two"));
    let mut all = items(
        one.with(&[]),
        &[finished(&one, "Recent", 0), finished(&one, "Middle", -100)],
        T0,
    );
    all.extend(items(two.with(&[]), &[finished(&two, "Old", -5000)], T0));
    let found = ordered(all);
    assert_eq!(kinds(&found), ["card:Old", "card:Middle", "card:Recent"]);
    let groups = by_board(found);
    let names: Vec<_> = groups.iter().map(|g| g.board_name.as_str()).collect();
    assert_eq!(names, ["Two", "One"]);
    assert_eq!(kinds(&groups[0].items), ["card:Old"]);
    assert_eq!(kinds(&groups[1].items), ["card:Middle", "card:Recent"]);
}

#[test]
fn an_item_waits_for_the_captains_review_as_on_the_board() {
    let mut b = board("B");
    b.minion = minion("minion-1");
    b.inbox = vec![item(InboxKind::Decision, "Pick", T0)];
    let found = |b: &Board| kinds(&items(b.with(&[]), &[], T0));
    assert!(found(&b).is_empty(), "the captain hasn't reviewed it");
    b.inbox[0].reviewed_at = Some(after(60));
    assert_eq!(found(&b), ["inbox:Pick"]);
    assert_eq!(found(&b).len(), b.with(&[]).inbox_needs_user_count());
    b.inbox[0].discussed_at = Some(after(90));
    assert!(found(&b).is_empty(), "held by the captain");
}

#[test]
fn the_captains_ask_stands_in_for_its_finished_card() {
    let mut b = board("B");
    let done = finished(&b, "Done", 0);
    let mut ask = item(InboxKind::Action, "Run terraform apply", after(5));
    ask.card_id = Some(done.id);
    b.inbox = vec![ask];
    let found = items(b.with(&[]), std::slice::from_ref(&done), after(60));
    assert_eq!(
        kinds(&found),
        ["inbox:Run terraform apply"],
        "one row: the ask, which can be answered in place"
    );
    assert_eq!(found[0].card_id(), Some(done.id));

    let mut failed = done;
    failed.agent = Some(agent("f", AgentStatus::Failed));
    let failed = [failed];
    assert_eq!(
        kinds(&items(b.with(&[]), &failed, after(60))),
        ["inbox:Run terraform apply"]
    );
    b.inbox.clear();
    assert_eq!(
        kinds(&items(b.with(&[]), &failed, after(60))),
        ["card:Done"],
        "with no ask it has its own row"
    );
}

#[test]
fn a_completed_board_has_nothing_on_the_bridge() {
    let mut b = board("B");
    let done = [finished(&b, "Done", 0)];
    b.inbox = vec![item(InboxKind::Decision, "Pick", T0)];
    assert_eq!(items(b.with(&[]), &done, T0).len(), 2);
    b.completed_at = Some(T0);
    assert!(items(b.with(&[]), &done, T0).is_empty());
}

fn three_items() -> Vec<Item> {
    let b = board("B");
    let cards = [
        finished(&b, "A", -30),
        finished(&b, "B", -20),
        finished(&b, "C", -10),
    ];
    ordered(items(b.with(&[]), &cards, T0))
}

#[test]
fn stepping_through_the_list_stops_at_the_ends() {
    let items = three_items();
    let ids: Vec<_> = items.iter().map(Item::id).collect();
    assert_eq!(
        ids.iter().collect::<HashSet<_>>().len(),
        3,
        "each row has its own id"
    );
    let go = |from: Option<&ItemId>, way| step(from, &items, way);
    assert_eq!(go(None, Step::Forward).as_ref(), Some(&ids[0]));
    assert_eq!(go(None, Step::Back).as_ref(), Some(&ids[2]));
    assert_eq!(go(Some(&ids[0]), Step::Forward).as_ref(), Some(&ids[1]));
    assert_eq!(go(Some(&ids[2]), Step::Forward).as_ref(), Some(&ids[2]));
    assert_eq!(go(Some(&ids[0]), Step::Back).as_ref(), Some(&ids[0]));
    let gone = ItemId {
        board_id: board_id(),
        key: ItemKey::Card(card_id()),
    };
    assert_eq!(
        go(Some(&gone), Step::Forward).as_ref(),
        Some(&ids[0]),
        "a row that went away starts over"
    );
    assert_eq!(step(None, &[], Step::Forward), None);
}

#[test]
fn selection_initializes_to_first_and_auto_advances_on_resolution() {
    let items = three_items();
    let ids: Vec<_> = items.iter().map(Item::id).collect();
    let keep = |at: [usize; 2]| at.map(|i| items[i].clone());
    assert_eq!(resolved_selection(None, &[], &[]), None);
    assert_eq!(resolved_selection(Some(&ids[0]), &ids, &[]), None);
    assert_eq!(
        resolved_selection(None, &[], &items).as_ref(),
        Some(&ids[0])
    );
    assert_eq!(
        resolved_selection(Some(&ids[1]), &ids, &items).as_ref(),
        Some(&ids[1])
    );
    assert_eq!(
        resolved_selection(Some(&ids[1]), &ids, &keep([0, 2])).as_ref(),
        Some(&ids[2])
    );
    assert_eq!(
        resolved_selection(Some(&ids[0]), &ids, &keep([1, 2])).as_ref(),
        Some(&ids[1])
    );
    assert_eq!(
        resolved_selection(Some(&ids[2]), &ids, &keep([0, 1])).as_ref(),
        Some(&ids[1])
    );
}

#[test]
fn a_paused_mission_offers_its_continue() {
    let mut mission = planning("Offline");
    mission.continue_ask = Some(ContinueAsk {
        wave: 2,
        stages: vec![1, 2],
    });
    let found = items(board("B").with(&[mission]), &[], T0);
    assert_eq!(kinds(&found), ["continue:Offline"]);
}

// YourTurnFocusTests

const HOUR: i64 = 3600;
const AFTER: Span = Span::hours(4);

/// A mission with the finished cards A and B, and a loose card.
struct Focus {
    board: Board,
    missions: [MissionFacts; 1],
    a: Card,
    b: Card,
    loose: Card,
}

impl Focus {
    fn new() -> Self {
        let board = board("B");
        let mut mission = planning("M");
        let (mut a, mut b) = (finished(&board, "A", 100), finished(&board, "B", 0));
        a.mission_id = Some(mission.id);
        b.mission_id = Some(mission.id);
        mission.stage_cards = vec![Some(a.id), Some(b.id)];
        let loose = finished(&board, "Loose", -500);
        Self {
            board,
            missions: [mission],
            a,
            b,
            loose,
        }
    }

    fn on(&self) -> BoardContext<'_> {
        self.board.with(&self.missions)
    }

    fn ask_about_a(&mut self, kind: InboxKind, summary: &str, seconds: i64) {
        let mut ask = item(kind, summary, after(seconds));
        ask.card_id = Some(self.a.id);
        self.board.inbox = vec![ask];
    }

    fn due(&self, card: &Card, now: Timestamp) -> Option<ReminderState> {
        reminder_due(card, self.on(), now, AFTER)
    }
}

#[test]
fn order_puts_mission_cards_first_then_longest_wait() {
    let f = Focus::new();
    let ids: Vec<_> = order([&f.loose, &f.a, &f.b], f.on())
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, [f.b.id, f.a.id, f.loose.id]);
}

#[test]
fn detail_shows_stage_the_mates_ask_and_the_wait() {
    let mut f = Focus::new();
    assert_eq!(
        detail(&f.a, f.on(), after(100 + 3 * HOUR)),
        "S1  ·  waiting for the captain's summary  ·  3h"
    );
    f.ask_about_a(InboxKind::Action, "Run terraform apply in monitoring/", 200);
    assert_eq!(
        detail(&f.a, f.on(), after(200 + 2 * HOUR)),
        "S1  ·  Run terraform apply in monitoring/  ·  2h",
        "the wait counts from the captain's ask"
    );
}

#[test]
fn waiting_count_for_mission() {
    let f = Focus::new();
    let cards = [f.a.clone(), f.b.clone(), f.loose.clone()];
    assert_eq!(waiting_count(&f.missions[0], &cards, f.on(), after(100)), 2);
}

#[test]
fn reminder_waits_then_repeats_daily_three_times() {
    let f = Focus::new();
    let mut card = f.a.clone();
    let hours = |h: i64| after(100 + h * HOUR);
    assert_eq!(f.due(&card, hours(3)), None, "not before the delay");
    let first = f.due(&card, hours(4)).unwrap();
    assert_eq!(first.count, 1);
    edit(&mut card, |a| a.reminder = Some(first));
    assert_eq!(f.due(&card, hours(20)), None, "once a day");
    assert_eq!(f.due(&card, hours(29)).unwrap().count, 2);
    edit(&mut card, |a| {
        a.reminder = Some(ReminderState {
            since: hours(0),
            count: 3,
            last_at: hours(60),
        })
    });
    assert_eq!(f.due(&card, hours(90)), None, "three at most");
    edit(&mut card, |a| a.last_finished_at = Some(hours(80)));
    assert!(
        reminder_due(&card, f.on(), hours(90), Span::hours(1)).is_some(),
        "a new wait starts over"
    );
}

#[test]
fn reminder_stops_when_the_person_has_it_or_it_is_not_theirs() {
    let mut f = Focus::new();
    let now = after(100 + 6 * HOUR);
    assert!(f.due(&f.a, now).is_some());
    f.ask_about_a(InboxKind::Action, "Apply", 100);
    assert!(f.due(&f.a, now).is_some());
    f.board.inbox[0].discussed_at = Some(now - Span::seconds(60));
    assert_eq!(
        f.due(&f.a, now),
        None,
        "being talked through with the captain"
    );
    f.board.inbox.clear();
    let mut hands_off = f.a.clone();
    hands_off.hands_off = true;
    assert_eq!(
        f.due(&hands_off, now),
        None,
        "hands-off cards are the user's"
    );
    let mut running = f.a.clone();
    edit(&mut running, |a| a.status = AgentStatus::Running);
    assert_eq!(f.due(&running, now), None, "not waiting any more");
    assert_eq!(
        f.due(&f.a, after(100 + 8 * 24 * HOUR)),
        None,
        "old waits are left"
    );
}

#[test]
fn reminder_text_names_the_ask() {
    let mut f = Focus::new();
    f.ask_about_a(InboxKind::Action, "Run terraform apply", 0);
    let state = ReminderState {
        since: T0,
        count: 2,
        last_at: T0,
    };
    let text = reminder_text(&f.a, &f.board, state, after(5 * HOUR));
    assert_eq!(text.title, "Still waiting on you (5h)");
    assert_eq!(text.body.as_deref(), Some("A — Run terraform apply"));
}

#[test]
fn reminder_waits_while_the_mate_has_it() {
    let mut f = Focus::new();
    f.board.notify_captain = true;
    let now = after(100 + 5 * HOUR);
    assert!(coordinator_has_it(&f.a, f.on(), now));
    assert!(
        !f.on().awaits_user(&f.a, now),
        "not the user's turn while the captain has it"
    );
    assert!(f.on().is_with_coordinator(&f.a, now));
    assert_eq!(f.due(&f.a, now), None);

    f.board.minion = minion("minion-1");
    f.ask_about_a(InboxKind::Decision, "Pick", 160);
    assert!(
        coordinator_has_it(&f.a, f.on(), now),
        "the captain hasn't reviewed the ask yet"
    );
    f.board.inbox[0].reviewed_at = Some(after(220));
    assert!(
        !coordinator_has_it(&f.a, f.on(), now),
        "it left it for the user"
    );
    assert!(f.due(&f.a, now).is_some());
}

#[test]
fn the_mate_lets_go_when_its_nudges_are_spent_or_the_wait_is_old() {
    let mut f = Focus::new();
    f.board.notify_captain = true;
    let (since, now) = (after(100), after(100 + 5 * HOUR));
    let nudged = |since, count| {
        let mut card = f.a.clone();
        edit(&mut card, |a| {
            a.nudge = Some(ReminderState {
                since,
                count,
                last_at: since,
            })
        });
        card
    };
    assert!(
        coordinator_has_it(&nudged(since, MAX_NUDGES - 1), f.on(), now),
        "a nudge is still to come"
    );
    let spent = nudged(since, MAX_NUDGES);
    assert!(!coordinator_has_it(&spent, f.on(), now));
    assert!(f.on().awaits_user(&spent, now));
    let older = nudged(since - Span::seconds(999), MAX_NUDGES);
    assert!(
        coordinator_has_it(&older, f.on(), now),
        "an older wait's nudges don't count"
    );
    let too_late = since + NUDGE_MAX_AGE + Span::seconds(60);
    assert!(!coordinator_has_it(&f.a, f.on(), too_late));
}

#[test]
fn nobody_has_it_without_a_mate_or_when_hands_off_or_busy() {
    let mut f = Focus::new();
    f.board.notify_captain = true;
    let now = after(100 + 5 * HOUR);
    let mut hands_off = f.a.clone();
    hands_off.hands_off = true;
    assert!(!coordinator_has_it(&hands_off, f.on(), now));
    let mut running = f.a.clone();
    edit(&mut running, |a| a.status = AgentStatus::Running);
    assert!(
        !coordinator_has_it(&running, f.on(), now),
        "not waiting any more"
    );
    f.board.captain = None;
    assert!(
        !coordinator_has_it(&f.a, f.on(), now),
        "no captain on the board"
    );
}

// PendingRequestTests
#[test]
fn only_an_agent_with_a_request_on_a_card_still_open_waits() {
    let board = board("Trailhead");
    let waiting = asking(&board, "Fix export", 0);
    let mut settled = asking(&board, "Filed away", 0);
    edit(&mut settled, |a| a.settled = true);
    let idle = card_with(&board, "Idle", AgentStatus::Completed);
    let mut alone = idle.clone();
    alone.agent = None;
    let found = WaitingAgent::among([&waiting, &idle, &settled, &alone]);
    let found: Vec<_> = found.iter().map(|w| (w.card_id, w.kind)).collect();
    assert_eq!(found, [(waiting.id, Some(RequestKind::Approval))]);
}
