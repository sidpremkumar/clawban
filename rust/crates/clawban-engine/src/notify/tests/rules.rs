//! The rules behind what is told, one at a time.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent, RequestKind};
use clawban_domain::coordinator::nudge::{self, Reason, ReminderState};
use clawban_domain::coordinator::obligations::{self, DeadLetter, Obligation, ObligationKind};
use clawban_domain::coordinator::report::{
    AgentWatch, CardEvent, PrTransition, describe, input_title, user_notices,
};
use clawban_domain::ids::{BatchId, QuestionId};
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::mission::decisions::MissionQuestion;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::pr::{PrChecks, PrDetails, PrReview, PrState};
use clawban_domain::time::{Span, Timestamp};

use super::{Crew, details, item, merged, mins, waits_for_review};
use crate::command::{PanelEdit, UiCommand};
use crate::query::captain_chat_shows;
use crate::testing::{T0, agent, pr};

// AgentNotificationTests

#[test]
fn what_a_look_at_github_makes_of_a_pull_request() {
    use PrTransition::{ChecksFailing, Ready};
    let between = PrTransition::between;
    let [pending, green, red] =
        [PrChecks::Pending, PrChecks::Passing, PrChecks::Failing].map(waits_for_review);
    assert_eq!(between(Some(&pending), &green, false), Some(Ready));
    assert_eq!(between(None, &green, false), Some(Ready));
    assert_eq!(between(None, &green, true), None, "green before the launch");
    assert_eq!(between(Some(&green), &red, false), Some(ChecksFailing));
    assert_eq!(between(Some(&red), &red, false), None);
    assert_eq!(between(Some(&red), &green, false), Some(Ready));
    assert_eq!(between(None, &red, true), None);
    let approved = details(PrChecks::Passing, PrReview::Approved);
    let sent_back = details(PrChecks::Passing, PrReview::ChangesRequested);
    let draft = PrDetails {
        is_draft: true,
        ..green.clone()
    };
    assert_eq!(between(Some(&green), &approved, false), None);
    for new in [draft, sent_back, approved] {
        assert_eq!(between(Some(&pending), &new, false), None, "{new:?}");
    }
    assert_eq!(between(Some(&green), &merged(), false), None);
}

/// The crew's board and card, whose agent stopped at `at`.
fn stopped(status: AgentStatus, at: Timestamp) -> (Board, Card) {
    let mut agent = agent("t-1", status);
    match status {
        AgentStatus::Failed => agent.failed_at = Some(at),
        _ => agent.last_finished_at = Some(at),
    }
    let crew = Crew::with(agent, false);
    (crew.watch.board(crew.board), crew.watch.card(crew.card))
}

#[test]
fn a_new_finish_is_a_new_wait_and_old_waits_are_left() {
    let (mut board, mut card) = stopped(AgentStatus::Completed, T0);
    let due = |card: &Card, board: &Board, hours: i64| {
        let due = nudge::due(card, board, T0 + Span::hours(hours));
        due.map(|(_, state)| state.count)
    };
    let edit = |card: &mut Card, change: fn(&mut CardAgent)| change(card.agent.as_mut().unwrap());
    edit(&mut card, |agent| {
        agent.nudge = Some(ReminderState {
            since: T0,
            count: nudge::MAX_NUDGES,
            last_at: T0 + Span::hours(1),
        });
    });
    assert_eq!(due(&card, &board, 24), None, "three are enough");
    edit(&mut card, |agent| {
        agent.last_finished_at = Some(T0 + Span::hours(20));
    });
    assert_eq!(due(&card, &board, 24), Some(1));
    assert_eq!(due(&card, &board, 20 + 4 * 24), None);
    edit(&mut card, |agent| agent.status = AgentStatus::Running);
    assert_eq!(due(&card, &board, 24), None);
    edit(&mut card, |agent| agent.status = AgentStatus::Completed);
    card.hands_off = true;
    assert_eq!(due(&card, &board, 24), None);
    card.hands_off = false;
    board.completed_at = Some(T0);
    assert_eq!(due(&card, &board, 24), None);
}

#[test]
fn a_failed_agent_is_raised_too() {
    let (board, card) = stopped(AgentStatus::Failed, T0);
    let now = T0 + mins(15);
    let (why, state) = nudge::due(&card, &board, now).unwrap();
    assert_eq!(why, Reason::Failed);
    let line = nudge::line(&card, why, state, false, now);
    for part in ["agent failed 15m ago", "`clawban_notify_user`"] {
        assert!(line.contains(part), "{part}: {line}");
    }
}

#[test]
fn a_finish_says_the_agent_is_idle_and_to_read_it() {
    let said = "I'm checking one detail before writing the plan.";
    let event = CardEvent::Completed {
        last_message: Some(said.to_owned()),
    };
    let text = describe(&event, RuntimeKind::T3, None);
    assert!(text.starts_with(&format!("agent finished — \"{said}\"")));
    for part in [
        "doing nothing until someone messages it",
        "`clawban_read_agent`",
        "questions for the user",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn of_all_events_only_an_open_request_is_for_the_user() {
    let titles = |events: &[CardEvent], agent: &CardAgent| -> Vec<String> {
        let notices = user_notices(events, agent).into_iter();
        notices.map(|notice| notice.title).collect()
    };
    let done = agent("t", AgentStatus::Completed);
    let finished = CardEvent::Completed { last_message: None };
    let failed = CardEvent::Failed {
        message: "boom".to_owned(),
        fix: "x".to_owned(),
    };
    let asks = CardEvent::NeedsInput {
        last_message: Some("Which table?".to_owned()),
    };
    let merged = CardEvent::PrMerged(pr(7, PrState::Merged));
    for events in [
        vec![],
        vec![merged, finished.clone()],
        vec![finished],
        vec![failed],
        vec![CardEvent::Stopped(AgentStatus::Interrupted)],
        vec![CardEvent::Stopped(AgentStatus::Missing)],
        vec![asks.clone()],
    ] {
        assert!(titles(&events, &done).is_empty(), "{events:?}");
    }
    let mut asking = done;
    asking.waiting_request = Some("Which table?".to_owned());
    assert_eq!(titles(&[asks], &asking), ["Agent needs your input"]);
}

#[test]
fn an_agent_saved_before_failures_were_kept_still_loads() {
    let old = r#"{"threadID":"t","status":"failed","pendingRequestCount":0,"pullRequests":[],
                  "startedAt":"2026-01-01T00:00:00Z"}"#;
    let agent: CardAgent = serde_json::from_str(old).unwrap();
    assert_eq!(agent.status, AgentStatus::Failed);
    assert_eq!((agent.failure, agent.failed_at), (None, None));
}

// PendingRequestTests

#[test]
fn a_notification_says_what_the_agent_waits_for() {
    assert_eq!(input_title(None), "Agent needs your input");
    assert_eq!(
        input_title(Some(RequestKind::Question)),
        "Agent has a question"
    );
    let mut asking = agent("t", AgentStatus::Running);
    asking.waiting_request = Some("GRAFANA_TOKEN (read-only)".to_owned());
    asking.waiting_kind = Some(RequestKind::Secret);
    let asks = CardEvent::NeedsInput { last_message: None };
    let notices = user_notices(&[asks], &asking);
    assert_eq!(notices[0].title, "Agent needs a secret");
    assert_eq!(
        notices[0].body.as_deref(),
        Some("GRAFANA_TOKEN (read-only)")
    );
}

// BackgroundWorkTests

#[test]
fn a_finish_is_told_at_the_end_of_the_run_and_its_pull_request_after_the_watch() {
    let card = clawban_domain::ids::CardId::from_bytes([1; 16]);
    let mut watch = AgentWatch::default();
    let mut agent = agent("t", AgentStatus::Running);
    watch.observe(card, &agent);
    let opened = pr(42, PrState::Open);
    agent.status = AgentStatus::Completed;
    agent.last_message = Some("PR is up.".to_owned());
    agent.pull_requests = vec![opened.clone()];
    agent.background_work = Some("Watching PR #42".to_owned());
    let finished = CardEvent::Completed {
        last_message: agent.last_message.clone(),
    };
    assert_eq!(watch.observe(card, &agent), [finished]);
    assert_eq!(watch.observe(card, &agent), []);
    agent.background_work = None;
    assert_eq!(watch.observe(card, &agent), [CardEvent::PrOpened(opened)]);
    for work in [None, Some("Watching PR #42".to_owned()), None] {
        agent.background_work = work;
        assert_eq!(watch.observe(card, &agent), []);
    }
}

// CoordinatorOutboxTests

fn letter(thread: &str, events: usize) -> DeadLetter {
    DeadLetter {
        id: BatchId::from_bytes([1; 16]),
        thread_id: thread.into(),
        events,
        attempts: 5,
        last_error: Some("connection refused".to_owned()),
        first_failed_at: Some(T0),
    }
}

/// What the crew's board owes with these items in its Inbox.
fn owed(
    crew: &Crew,
    inbox: Vec<InboxItem>,
    letters: &[DeadLetter],
    run: Option<LatestRun>,
    now: Timestamp,
) -> Vec<Obligation> {
    let view = crew.view();
    let mut board = crew.watch.board(crew.board);
    board.inbox = inbox;
    let facts = view.facts(&board, crew.seen());
    obligations::open(board.with(&facts), letters, run, now)
}

fn digested(id: &str) -> InboxItem {
    InboxItem {
        digested_at: Some(T0 + Span::seconds(20)),
        ..item(id, InboxKind::Decision, "Which DB?")
    }
}

const STALLED: Span = Span::seconds(20 + 600);

#[test]
fn a_board_owes_what_never_reached_its_own_coordinators() {
    let crew = Crew::new(AgentStatus::Completed);
    let letters = [letter("minion", 2), letter("captain", 1), letter("else", 1)];
    let owed = owed(&crew, vec![], &letters, None, T0);
    let titles: Vec<_> = owed.iter().map(|owed| owed.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "2 events never reached the minion",
            "1 event never reached the captain"
        ]
    );
    assert_eq!(obligations::summary(&owed), "2 undelivered");
}

#[test]
fn an_item_is_owed_ten_minutes_after_the_captain_got_it() {
    let crew = Crew::new(AgentStatus::Completed);
    let owed = |item: InboxItem, at| owed(&crew, vec![item], &[], None, at);
    let early = T0 + STALLED - Span::seconds(1);
    assert!(owed(digested("ib-1"), early).is_empty());
    let late = owed(digested("ib-1"), T0 + STALLED);
    assert_eq!(late.len(), 1);
    assert_eq!(obligations::summary(&late), "1 untriaged");
    let never = item("ib-1", InboxKind::Decision, "Which DB?");
    let never = owed(never, T0 + mins(10));
    assert_eq!(
        never[0].detail,
        "Not sent to the captain yet, filed 10m ago"
    );
}

#[test]
fn an_item_is_owed_at_once_when_the_captains_run_with_it_failed() {
    let crew = Crew::new(AgentStatus::Completed);
    let with = |run| {
        let inbox = vec![digested("ib-1")];
        owed(&crew, inbox, &[], Some(run), T0 + mins(1))
    };
    let failed = |seconds| LatestRun::Ended {
        at: Some(T0 + Span::seconds(seconds)),
        cleanly: false,
    };
    let owed = with(failed(40));
    assert!(matches!(
        owed[0].kind,
        ObligationKind::UntriagedInbox {
            run_failed: true,
            ..
        }
    ));
    assert_eq!(owed[0].detail, "The captain's run failed after it got this");
    assert!(
        with(failed(10)).is_empty(),
        "it failed before the item came"
    );
    assert!(with(LatestRun::Active).is_empty());
}

#[test]
fn nothing_is_owed_for_settled_items_or_by_boards_that_triage_nothing() {
    let late = T0 + Span::hours(1);
    let at = Some(T0 + Span::seconds(30));
    let reviewed = InboxItem {
        reviewed_at: at,
        ..digested("ib-1")
    };
    let held = InboxItem {
        discussed_at: at,
        ..digested("ib-2")
    };
    let resolved = InboxItem {
        resolved_at: at,
        ..digested("ib-3")
    };
    let crew = Crew::new(AgentStatus::Completed);
    let settled = vec![reviewed, held, resolved];
    assert!(owed(&crew, settled, &[], None, late).is_empty());
    let solo = Crew::solo(AgentStatus::Completed);
    assert!(owed(&solo, vec![digested("ib-1")], &[], None, late).is_empty());
    let board = crew.board;
    crew.run(crate::command::BoardCommand::SetCompleted(board, true));
    let letters = [letter("minion", 1)];
    assert!(owed(&crew, vec![digested("ib-1")], &letters, None, late).is_empty());
}

#[test]
fn a_missions_open_question_is_the_users_and_not_owed() {
    let crew = Crew::new(AgentStatus::Completed);
    let mission = crew.propose(crew.board, "Offline mode");
    let late = T0 + Span::hours(24);
    crew.put(|work| {
        let missions = work.missions.get_mut(&crew.board).unwrap().edit();
        let mission = missions.iter_mut().find(|m| m.id == mission).unwrap();
        mission.phase = MissionPhase::Planning;
        let question =
            MissionQuestion::new(QuestionId::from_bytes([1; 16]), "Sync on cellular?", T0);
        mission.questions.push(question);
    });
    let (view, board) = (crew.view(), crew.watch.board(crew.board));
    let facts = view.facts(&board, crew.seen());
    assert_eq!(board.with(&facts).inbox_needs_user_count(), 1);
    assert!(owed(&crew, vec![], &[], None, late).is_empty());
}

// InboxTests

#[test]
fn the_captains_chat_shows_only_when_the_boards_own_chat_does() {
    let crew = Crew::new(AgentStatus::Completed);
    let board = crew.board;
    let shows = |edit: PanelEdit| {
        crew.run(UiCommand::Panel { board, edit });
        captain_chat_shows(&crew.panel(board))
    };
    assert!(!captain_chat_shows(&crew.panel(board)));
    assert!(shows(PanelEdit::Open(true)));
    crew.run(UiCommand::OpenAgentChat(crew.card));
    assert!(!captain_chat_shows(&crew.panel(board)));
    assert!(shows(PanelEdit::ShowCaptain));
    let mission = crew.propose(board, "Offline mode");
    assert!(!shows(PanelEdit::Select(Some(mission))));
    assert!(shows(PanelEdit::Select(None)));
    assert!(!shows(PanelEdit::Open(false)));
    assert!(shows(PanelEdit::ShippingYard(true)));
}
