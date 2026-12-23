use super::nudge::{self, Reason, ReminderState};
use super::obligations::{self, DeadLetter, ObligationKind, TRIAGE_STALL};
use super::report::*;
use super::updates::{self, CURRENT_VERSION, Role};
use super::*;
use crate::agent_runtime::RuntimeKind;
use crate::board::Board;
use crate::board::fixtures::*;
use crate::board::mission_facts::{MissionFacts, MissionStanding};
use crate::card::Card;
use crate::card::agent::{AgentStatus, CardAgent};
use crate::ids::{BatchId, CardId};
use crate::inbox::InboxKind;
use crate::pr::{PrChecks, PrDetails, PrReview, PrState};
use crate::time::Span;

// MateUpdatesTests

fn told(since: u32, role: Role) -> String {
    updates::message(Some(since), role).unwrap_or_default()
}

fn versions(since: u32, role: Role) -> Vec<u32> {
    updates::pending(Some(since), role)
        .iter()
        .map(|e| e.version)
        .collect()
}

fn mission_mate() -> Role {
    Role::MissionMate(mission_id())
}

/// Each count is one below Swift's: the version 8 entries were about the name retired by decision D3.
#[test]
fn roles_and_pending_entries() {
    let mut board = personal_board("B");
    board.captain = captain("m");
    let role = |board: &Board, thread: &str| updates::role(&thread.into(), board.with(&[]));
    assert_eq!(role(&board, "m"), Some(Role::Captain));
    assert_eq!(role(&board, "x"), None);
    assert_eq!(updates::pending(None, Role::Captain).len(), 27);
    board.minion = minion("n");
    assert_eq!(role(&board, "m"), Some(Role::CaptainWithMinion));
    assert_eq!(role(&board, "n"), Some(Role::Minion));
    assert_eq!(updates::pending(None, Role::CaptainWithMinion).len(), 28);
    assert_eq!(updates::pending(None, Role::Minion).len(), 18);
    assert!(updates::pending(Some(CURRENT_VERSION), Role::Captain).is_empty());
    assert_eq!(updates::message(Some(CURRENT_VERSION), Role::Captain), None);
}

#[test]
fn version_11_teaches_mates_to_ask_with_options_and_keeps_the_minion_on_the_inbox() {
    let solo = told(10, Role::Captain);
    for part in [
        "Ask with options to pick from",
        "`AskUserQuestion`",
        "now the notification just says what you're asking",
    ] {
        assert!(solo.contains(part), "{part}");
    }
    assert!(!solo.contains("No question tool"));
    assert!(told(10, Role::CaptainWithMinion).contains("`AskUserQuestion`"));
    let minion = told(10, Role::Minion);
    assert!(minion.contains("No question tool"));
    assert!(
        !minion.contains("Ask with options to pick from"),
        "nobody reads the minion's thread"
    );
}

#[test]
fn version_22_teaches_mates_to_brief_before_decision_questions() {
    let brief = include_str!("updates/texts/decision_brief.md").trim_end();
    let solo = told(21, Role::Captain);
    for part in [
        brief,
        "switching in cold",
        "clawban_read_agent",
        "clawban_inbox",
    ] {
        assert!(solo.contains(part), "{part}");
    }
    let with_minion = told(21, Role::CaptainWithMinion);
    assert!(with_minion.contains(brief));
    assert!(with_minion.contains("Inbox item from the minion"));
    for role in [Role::Minion, mission_mate()] {
        assert!(versions(21, role).iter().all(|v| *v > 23), "{role:?}");
    }
}

#[test]
fn version_26_teaches_mission_stage_dag_and_waves() {
    for role in [Role::Captain, Role::CaptainWithMinion, mission_mate()] {
        let text = told(25, role);
        assert!(
            text.contains("write_scopes") && text.contains("Waves"),
            "{role:?}: {text}"
        );
    }
    assert!(!versions(25, Role::Minion).contains(&26));
}

#[test]
fn version_27_teaches_mission_scoping_acceptance_and_amendments() {
    for role in [Role::Captain, Role::CaptainWithMinion, mission_mate()] {
        let text = told(26, role);
        for part in [
            "scoping",
            "originalPlanDigest",
            "pending_amendment",
            "passing_ac",
        ] {
            assert!(text.contains(part), "{role:?} {part}");
        }
    }
    assert!(!versions(26, Role::Minion).contains(&27));
}

#[test]
fn version_28_teaches_structured_five_lens_plan_review() {
    const { assert!(CURRENT_VERSION >= 28) };
    for role in [
        Role::Captain,
        Role::CaptainWithMinion,
        Role::Minion,
        mission_mate(),
    ] {
        let text = told(27, role);
        for part in ["plan_revision", "disagreements", "effectiveVerdict"] {
            assert!(text.contains(part), "{role:?} {part}");
        }
    }
}

#[test]
fn older_link_json_decodes_without_a_version() {
    let json = r#"{"threadID":"m-1","link":"t3://x","startedAt":"2023-03-08T20:26:40Z"}"#;
    let old: Captain = serde_json::from_str(json).unwrap();
    assert_eq!(old.thread.thread_id, "m-1".into());
    assert_eq!(old.thread.instructions_version, None);
    let mut current = Captain::new("a", T0);
    current.thread.instructions_version = Some(1);
    let again: Captain = serde_json::from_str(&serde_json::to_string(&current).unwrap()).unwrap();
    assert_eq!(again.thread.instructions_version, Some(1));
}

/// The message half of Swift's monitor tests for these updates.
#[test]
fn an_update_message_fits_the_threads_role() {
    let solo = updates::message(None, Role::Captain).unwrap();
    assert!(
        solo.starts_with("[Clawban] Your instructions as this board's captain have been updated.")
    );
    assert!(solo.contains("html_render") && solo.contains("clawban_canvas_publish"));
    assert!(
        !solo.contains("clawban_tell_minion"),
        "no minion on this board"
    );
    assert!(solo.ends_with("Reply in one line to confirm."));
    let minion = updates::message(None, Role::Minion).unwrap();
    assert!(minion.contains("this board's minion") && !minion.contains("html_render"));
    assert!(!minion.contains("You and your minion"));
    let captain = updates::message(None, Role::CaptainWithMinion).unwrap();
    assert!(captain.contains("You and your minion") && captain.contains("clawban_tell_minion"));
}

// Rules whose Swift tests aren't in this stage's list

#[test]
fn events_go_to_the_mission_mate_then_the_minion_then_the_captain() {
    let mut board = project_board("B");
    let mut mission = MissionFacts::new(mission_id(), "M", "g", MissionStanding::Underway);
    mission.mate = Some(MissionMate::new("mate", T0));
    let mut card = card_with(&board, "agent", AgentStatus::Completed);
    let missions = [mission];
    let hears = |board: &Board, card: &Card| events_thread(card, board.with(&missions)).cloned();
    assert_eq!(hears(&board, &card), None);
    board.captain = captain("captain");
    assert_eq!(hears(&board, &card), Some("captain".into()));
    board.minion = minion("minion");
    assert_eq!(hears(&board, &card), Some("minion".into()));
    for own in ["captain", "minion"] {
        let mut itself = card_with(&board, own, AgentStatus::Running);
        edit(&mut itself, |a| a.thread_id = own.into());
        assert_eq!(hears(&board, &itself), None, "{own} is no card's agent");
    }
    assert_eq!(
        talker_thread(&card, board.with(&missions)),
        Some(&"captain".into())
    );
    card.mission_id = Some(missions[0].id);
    assert_eq!(hears(&board, &card), Some("mate".into()));
    card.hands_off = true;
    assert_eq!(hears(&board, &card), None);
}

#[test]
fn an_agents_changes_are_reported_once() {
    let id = card_id();
    let state = |status, change: fn(&mut CardAgent)| {
        let mut a = agent("t", status);
        change(&mut a);
        a
    };
    let mut watch = AgentWatch::default();
    let running = state(AgentStatus::Running, |_| {});
    assert!(
        watch.observe(id, &running).is_empty(),
        "the first look is a baseline"
    );
    let opened = state(AgentStatus::Completed, |a| {
        a.last_message = Some("Done.".into());
        a.pull_requests = vec![pr(1, Some(PrState::Open))];
    });
    let events = watch.observe(id, &opened);
    assert!(
        events.contains(&CardEvent::PrOpened(pr(1, Some(PrState::Open)))),
        "{events:?}"
    );
    assert!(
        events.contains(&CardEvent::Completed {
            last_message: Some("Done.".into())
        }),
        "{events:?}"
    );
    assert!(watch.observe(id, &opened).is_empty(), "nothing changed");
    let merged = state(AgentStatus::Completed, |a| {
        a.pull_requests = vec![pr(1, Some(PrState::Merged))]
    });
    assert_eq!(
        watch.observe(id, &merged),
        [CardEvent::PrMerged(pr(1, Some(PrState::Merged)))]
    );
}

#[test]
fn a_pr_turning_green_is_ready_and_a_first_look_is_not() {
    let details = |checks| {
        let mut d = PrDetails::open(1, "https://github.com/demo/x/pull/1", "t");
        d.checks = checks;
        d.review = PrReview::ReviewRequired;
        d
    };
    let (green, red) = (details(PrChecks::Passing), details(PrChecks::Failing));
    let between = PrTransition::between;
    assert_eq!(between(None, &green, true), None);
    assert_eq!(between(None, &green, false), Some(PrTransition::Ready));
    assert_eq!(between(Some(&red), &green, true), Some(PrTransition::Ready));
    assert_eq!(
        between(Some(&green), &red, true),
        Some(PrTransition::ChecksFailing)
    );
    assert_eq!(between(Some(&red), &red, true), None);
    let mut watching = agent("t", AgentStatus::Completed);
    watching.background_work = Some("Watching PR #12".into());
    assert!(is_watched(12, &watching) && !is_watched(1, &watching));
}

#[test]
fn a_line_names_the_card_and_links_it() {
    let mut card = card_with(&project_board("B"), "Fix export", AgentStatus::Completed);
    card.linear = Some(issue("PLA-1"));
    let text = line(&card, "agent finished");
    assert_eq!(
        text,
        format!(
            "[Clawban] PLA-1 \"Fix export\": agent finished. Card: clawban://card/{}.",
            card.id
        )
    );
}

#[test]
fn nudges_start_after_ten_minutes_and_stop_at_three() {
    let board = project_board("B");
    let mut card = finished(&board, "t", 0);
    assert_eq!(nudge::due(&card, &board, T0 + Span::minutes(9)), None);
    let (reason, first) = nudge::due(&card, &board, T0 + Span::minutes(10)).unwrap();
    assert_eq!((reason, first.count), (Reason::YourTurn, 1));
    edit(&mut card, |a| {
        a.nudge = Some(ReminderState {
            count: nudge::MAX_NUDGES,
            ..first
        })
    });
    assert_eq!(nudge::due(&card, &board, T0 + Span::hours(9)), None);
    let text = nudge::line(&card, reason, first, true, T0 + Span::minutes(10));
    assert!(text.contains("clawban_tell_mate"), "{text}");
}

#[test]
fn obligations_are_dead_letters_then_stalled_items() {
    let mut board = project_board("B");
    board.captain = captain("captain");
    board.minion = minion("minion");
    board.inbox = vec![item(InboxKind::Decision, "Pick a DB", T0)];
    let letter = |thread: &str| DeadLetter {
        id: BatchId::from_bytes(unique()),
        thread_id: thread.into(),
        events: 2,
        attempts: 5,
        last_error: Some("offline".into()),
        first_failed_at: Some(T0),
    };
    let letters = [letter("minion"), letter("another board's")];
    let owed = |at| obligations::open(board.with(&[]), &letters, None, at);
    assert_eq!(owed(T0).len(), 1);
    let late = owed(T0 + TRIAGE_STALL);
    assert!(matches!(
        late[0].kind,
        ObligationKind::DeadLetter { events: 2, .. }
    ));
    assert!(matches!(
        late[1].kind,
        ObligationKind::UntriagedInbox {
            run_failed: false,
            ..
        }
    ));
    assert_eq!(obligations::summary(&late), "1 undelivered · 1 untriaged");
}

#[test]
fn captain_mission_mate_and_minion_keep_their_own_threads() {
    let id = "t".into();
    assert!(Captain::new("t", T0).thread.thread_id == id);
    assert!(Minion::new("t", T0).thread.thread_id == id);
    assert!(MissionMate::new("t", T0).answers_to(&id));
}

// MateInstructionsTests

#[test]
fn standing_instructions_combine_every_boards_and_its_own() {
    let own = "Check CI.";
    for nothing in [(None, None), (Some("   "), Some("  \n "))] {
        assert_eq!(standing_instructions(nothing.0, nothing.1), None);
        assert_eq!(standing_instructions_section(nothing.0, nothing.1), "");
    }
    let text = |all, own| standing_instructions(all, own).unwrap();
    assert_eq!(text(Some(" Be terse. "), None), "Be terse.");
    assert_eq!(text(None, Some(own)), own);
    assert_eq!(
        text(Some("Be terse."), Some(own)),
        "For every board:\nBe terse.\n\nFor this board:\nCheck CI."
    );
}

#[test]
fn a_prompt_carries_the_standing_instructions() {
    let section = standing_instructions_section(None, Some("Wait for Rounds."));
    for part in [
        "## The user's standing instructions",
        "Wait for Rounds.",
        "clawban_board_status",
    ] {
        assert!(section.contains(part), "{part}");
    }
}

// CanvasPNGTests

#[test]
fn version_19_tells_every_role_about_canvases_as_pictures() {
    for role in [Role::Captain, Role::CaptainWithMinion, Role::Minion] {
        let told = told(18, role);
        assert!(told.contains("clawban_canvas_png"), "{role:?}");
        assert!(told.contains("clawban-assets"), "{role:?}");
    }
}

// MCPToolsTests, the reports a captain gets

const CARD: CardId = CardId::from_bytes([7; 16]);

fn asks(watch: &mut AgentWatch, agent: &mut CardAgent, question: &str) -> Vec<CardEvent> {
    agent.status = AgentStatus::Waiting;
    agent.pending_request_count = 1;
    agent.last_message = Some(question.to_owned());
    watch.observe(CARD, agent)
}

fn goes_on(watch: &mut AgentWatch, agent: &mut CardAgent) -> Vec<CardEvent> {
    agent.status = AgentStatus::Running;
    agent.pending_request_count = 0;
    watch.observe(CARD, agent)
}

fn question(text: &str) -> [CardEvent; 1] {
    [CardEvent::NeedsInput {
        last_message: Some(text.to_owned()),
    }]
}

#[test]
fn a_question_and_its_answer_are_each_told_once() {
    let mut watch = AgentWatch::default();
    let mut a = agent("t", AgentStatus::Running);
    let answered = [CardEvent::Answered(None)];
    assert!(
        asks(&mut watch, &mut a, "Which DB?").is_empty(),
        "what was there at launch is only the baseline"
    );
    assert_eq!(goes_on(&mut watch, &mut a), answered);
    assert_eq!(asks(&mut watch, &mut a, "Which DB?"), question("Which DB?"));
    assert!(goes_on(&mut watch, &mut a).is_empty(), "already told");
    assert!(
        asks(&mut watch, &mut a, "Which DB?").is_empty(),
        "the same question"
    );
    goes_on(&mut watch, &mut a);
    assert_eq!(
        asks(&mut watch, &mut a, "And which cache?"),
        question("And which cache?")
    );
    assert_eq!(goes_on(&mut watch, &mut a), answered);
}

#[test]
fn a_merge_is_told_once_and_a_failure_is_left_to_whoever_knows_why() {
    let mut watch = AgentWatch::default();
    let mut a = agent("t", AgentStatus::Running);
    watch.observe(CARD, &a);
    let (open, merged) = (pr(3, Some(PrState::Open)), pr(3, Some(PrState::Merged)));
    a.pull_requests = vec![merged.clone()];
    assert_eq!(
        watch.observe(CARD, &a),
        [CardEvent::PrMerged(merged.clone())]
    );
    a.pull_requests = vec![open];
    watch.observe(CARD, &a);
    a.pull_requests = vec![merged];
    assert!(watch.observe(CARD, &a).is_empty());
    a.status = AgentStatus::Failed;
    assert!(watch.observe(CARD, &a).is_empty());
    let mut fresh = agent("t2", AgentStatus::Running);
    assert!(
        asks(&mut watch, &mut fresh, "Which DB?").is_empty(),
        "a new thread starts a new baseline"
    );
}

#[test]
fn waiting_on_ci_is_no_question() {
    let mut watch = AgentWatch::default();
    let mut a = agent("t", AgentStatus::Running);
    watch.observe(CARD, &a);
    a.status = AgentStatus::Waiting;
    a.last_message = Some("Waiting for CI to run again.".into());
    assert!(watch.observe(CARD, &a).is_empty());
    assert!(
        goes_on(&mut watch, &mut a).is_empty(),
        "nor is going on an answer"
    );
    a.status = AgentStatus::Waiting;
    watch.observe(CARD, &a);
    assert_eq!(
        asks(&mut watch, &mut a, "Which scope?"),
        question("Which scope?"),
        "a request made while it waits already"
    );
    a.pending_request_count = 0;
    assert_eq!(watch.observe(CARD, &a), [CardEvent::Answered(None)]);
    a.status = AgentStatus::Completed;
    a.last_message = Some("All green.".into());
    let finished = CardEvent::Completed {
        last_message: Some("All green.".into()),
    };
    assert_eq!(watch.observe(CARD, &a), [finished]);
}

#[test]
fn waiting_in_rex_is_a_question() {
    let mut watch = AgentWatch::default();
    let mut a = agent("t", AgentStatus::Running);
    a.runtime = Some(RuntimeKind::Rex);
    watch.observe(CARD, &a);
    a.status = AgentStatus::Waiting;
    a.last_message = Some("Allow npm install?".into());
    assert_eq!(watch.observe(CARD, &a), question("Allow npm install?"));
}

#[test]
fn a_ready_pull_request_is_news_again_only_after_a_reviewer_asked_for_changes() {
    let mut ready = ReadyAnnouncements::default();
    let mut d = PrDetails::open(9, "https://github.com/demo/x/pull/9", "Fix");
    d.review = PrReview::ReviewRequired;
    d.checks = PrChecks::Passing;
    ready.saw(&d);
    assert!(ready.claim(&d.url));
    for checks in [PrChecks::Pending, PrChecks::Passing, PrChecks::Failing] {
        d.checks = checks;
        ready.saw(&d);
        assert!(!ready.claim(&d.url), "{checks:?}");
    }
    d.review = PrReview::ChangesRequested;
    ready.saw(&d);
    assert!(ready.claim(&d.url));
}

#[test]
fn a_reported_question_is_cut_and_says_whose_it_is_to_answer() {
    let title = "Look into the new export for the planner pipeline this week";
    let mut card = card_with(&project_board("B"), title, AgentStatus::Waiting);
    card.linear = Some(issue("PLA-1"));
    let [asked] = question(&"q".repeat(400));
    let line = event_line(&card, &asked, None);
    assert!(line.starts_with("[Clawban] PLA-1 \"Look into the new export"));
    let cut = format!("agent needs your input — \"{}…\"", "q".repeat(300));
    for part in [
        cut.as_str(),
        "ask them it here with your question tool",
        "never answer it yourself, and don't send them to T3",
    ] {
        assert!(line.contains(part), "missing {part}: {line}");
    }
    assert!(line.ends_with(&format!("Card: clawban://card/{}.", card.id)));
    let hint = "ask the user (clawban_notify_user) only when you're unsure.";
    let one = message(std::slice::from_ref(&line));
    assert!(one.ends_with(hint));
    assert!(one.contains("clawban_answer_agent: never answer it yourself"));
    let answer = CardEvent::Answered(Some("Use Postgres".into()));
    let told = event_line(&card, &answer, None);
    assert!(told.contains("the user answered the agent's question — \"Use Postgres\""));
    assert_eq!(message(&[line.clone(), line]).lines().count(), 3);
}

#[test]
fn version_9_keeps_chat_replies_to_two_sentences() {
    let budget = "Two sentences in chat; the structure goes in a sketch.";
    for (role, is_told) in [
        (Role::Captain, true),
        (Role::CaptainWithMinion, true),
        (Role::Minion, false),
    ] {
        assert_eq!(told(8, role).contains(budget), is_told, "{role:?}");
        assert!(!told(9, role).contains(budget), "{role:?}");
    }
}
