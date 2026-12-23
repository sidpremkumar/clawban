//! What agents do: who is told, and the reminders.

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, CardAgent, RequestKind};
use clawban_domain::card::needs_you::GENERIC_FAILURE;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::InboxKind;
use clawban_domain::pr::PrState;
use clawban_domain::time::Span;
use clawban_integrations::rex::client::RexError;

use super::{Crew, item, mins};
use crate::command::{BoardCommand, CardCommand};
use crate::events::Errand;
use crate::monitor::fakes::{PANE, Watch};
use crate::notify::Sent;
use crate::notify::nudges::Nudges;
use crate::outbox::{Dispatcher, file};
use crate::ports::{Notification, Target};
use crate::testing::{T0, agent, errands, pr};

const BRANCH_EXISTS: &str = "Workspace preparation failed during provision worktree: Git command failed in \
                             GitVcsDriver.createWorktree.createBranch (/repo): git worktree add failed \
                             (branch_already_exists)";

fn asks(crew: &Crew, kind: Option<RequestKind>, text: &str) {
    crew.eyes.show("t-1", |seen| {
        seen.status = AgentStatus::Waiting;
        seen.pending_request_count = 1;
        seen.waiting_request = Some(text.to_owned());
        seen.waiting_kind = kind;
        seen.last_message = Some(text.to_owned());
    });
    crew.look();
}

fn asks_nothing(crew: &Crew) {
    crew.eyes.show("t-1", |seen| {
        seen.pending_request_count = 0;
        seen.waiting_request = None;
        seen.waiting_kind = None;
    });
}

fn says(crew: &Crew, text: &str) {
    let text = Some(text.to_owned());
    crew.eyes.show("t-1", |seen| seen.last_message = text);
}

// AgentNotificationTests

#[test]
fn only_a_request_for_the_user_notifies_them_and_only_once() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Running);
    says(&crew, "Done — have a look.");
    crew.turns(AgentStatus::Completed);
    crew.turns(AgentStatus::Running);
    crew.turns(AgentStatus::Waiting);
    assert!(crew.titles().is_empty(), "nobody asks the user anything");

    crew.turns(AgentStatus::Running);
    asks(&crew, None, "Which schema?");
    let posted = crew.fakes.notifier.posted();
    assert_eq!(posted[0].target, Some(Target::Card(crew.card)));
    let body = "Fix the export — Which schema?".to_owned();
    assert_eq!(
        crew.notices(),
        [("Agent needs your input".to_owned(), body)]
    );
    crew.look();
    crew.look();
    assert!(crew.titles().is_empty());
}

#[test]
fn a_request_for_approval_is_named_on_the_card_and_in_the_notification() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Running);
    asks(&crew, Some(RequestKind::Approval), "Approve: rm -rf build");
    let agent = crew.agent(crew.card);
    assert_eq!(agent.waiting_kind, Some(RequestKind::Approval));
    assert_eq!(
        agent.waiting_request.as_deref(),
        Some("Approve: rm -rf build")
    );
    let body = "Fix the export — Approve: rm -rf build".to_owned();
    assert_eq!(
        crew.notices(),
        [("Agent needs your approval".to_owned(), body)]
    );
    asks_nothing(&crew);
    crew.turns(AgentStatus::Running);
    assert_eq!(crew.agent(crew.card).waiting_kind, None);
}

#[test]
fn a_hands_off_agent_can_ask_its_user_but_nothing_reaches_a_coordinator() {
    let crew = Crew::new(AgentStatus::Running);
    crew.hands_off(true);
    crew.turns(AgentStatus::Running);
    asks(&crew, None, "Which table?");
    assert_eq!(crew.titles(), ["Agent needs your input"]);
    asks_nothing(&crew);
    crew.eyes.pulls("t-1", &[pr(42, PrState::Open)]);
    crew.turns(AgentStatus::Completed);
    crew.eyes.pulls("t-1", &[pr(42, PrState::Merged)]);
    crew.look();
    assert!(crew.titles().is_empty() && crew.told().is_empty());
}

#[test]
fn a_hands_off_agent_finishes_silently() {
    let crew = Crew::new(AgentStatus::Running);
    crew.hands_off(true);
    crew.turns(AgentStatus::Running);
    crew.eyes.pulls("t-1", &[pr(42, PrState::Open)]);
    crew.look();
    crew.turns(AgentStatus::Completed);
    assert!(crew.titles().is_empty() && crew.told().is_empty());
}

#[test]
fn neither_the_end_of_a_watch_nor_a_merge_notifies() {
    let crew = Crew::new(AgentStatus::Running);
    let watching = Some("Watching PR #42".to_owned());
    crew.eyes.show("t-1", |seen| {
        seen.status = AgentStatus::Running;
        seen.background_work = watching;
    });
    crew.look();
    crew.eyes.pulls("t-1", &[pr(42, PrState::Open)]);
    crew.turns(AgentStatus::Completed);
    crew.look();
    crew.eyes.show("t-1", |seen| seen.background_work = None);
    crew.look();
    crew.look();
    crew.eyes.pulls("t-1", &[pr(42, PrState::Merged)]);
    crew.look();
    assert!(crew.titles().is_empty());
}

#[test]
fn a_watch_that_was_on_at_launch_ends_silently() {
    let crew = Crew::new(AgentStatus::Completed);
    let watching = Some("Watching PR #42".to_owned());
    crew.eyes
        .show("t-1", |seen| seen.background_work = watching);
    crew.look();
    crew.eyes.show("t-1", |seen| seen.background_work = None);
    crew.look();
    assert!(crew.titles().is_empty() && crew.told().is_empty());
}

#[test]
fn what_happened_before_the_launch_is_no_news() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Completed);
    crew.look();
    assert!(crew.titles().is_empty() && crew.told().is_empty());

    let crew = Crew::new(AgentStatus::Running);
    for _ in 0..3 {
        crew.turns(AgentStatus::Running);
    }
    assert!(crew.titles().is_empty() && crew.told().is_empty());
}

#[test]
fn neither_a_stopped_nor_a_failed_run_notifies_the_user() {
    let crew = Crew::new(AgentStatus::Running);
    crew.hands_off(true);
    for status in [
        AgentStatus::Running,
        AgentStatus::Cancelled,
        AgentStatus::Running,
        AgentStatus::Failed,
    ] {
        crew.turns(status);
    }
    assert!(crew.titles().is_empty());
}

#[test]
fn a_failure_is_told_once_with_the_error_and_what_to_do() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Running);
    crew.eyes.fails("t-1", BRANCH_EXISTS, Some(T0 + mins(1)));
    crew.look();
    let failed = crew.agent(crew.card);
    assert_eq!(failed.failure.as_deref(), Some(BRANCH_EXISTS));
    assert_eq!(failed.failed_at, Some(T0 + mins(1)));
    let (to, text) = crew.one();
    assert_eq!(to, "minion");
    for part in [
        "agent failed",
        "(branch_already_exists)",
        "Suggested fix: A git branch with this name already exists",
        "Retry in T3",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    crew.look();
    crew.look();
    assert!(crew.titles().is_empty() && crew.told().is_empty());

    // Retried in T3 between two looks.
    crew.eyes.fails("t-1", BRANCH_EXISTS, Some(T0 + mins(9)));
    crew.look();
    assert_eq!(crew.agent(crew.card).failed_at, Some(T0 + mins(9)));

    crew.turns(AgentStatus::Running);
    let agent = crew.agent(crew.card);
    assert_eq!((agent.failure, agent.failed_at), (None, None));
}

#[test]
fn a_failure_without_details_gets_a_plain_message() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Running);
    crew.turns(AgentStatus::Failed);
    let agent = crew.agent(crew.card);
    assert_eq!(agent.failure.as_deref(), Some(GENERIC_FAILURE));
    assert!(agent.failed_at.is_some());
    assert!(crew.titles().is_empty());
}

#[test]
fn the_failure_of_an_agent_that_had_failed_before_is_noted_silently() {
    let crew = Crew::new(AgentStatus::Failed);
    crew.eyes.fails("t-1", BRANCH_EXISTS, Some(T0));
    crew.look();
    crew.look();
    let failure = crew.agent(crew.card).failure;
    assert_eq!(failure.as_deref(), Some(BRANCH_EXISTS));
    assert!(crew.titles().is_empty() && crew.told().is_empty());
}

#[test]
fn a_hands_off_agents_failure_reaches_no_coordinator() {
    let crew = Crew::new(AgentStatus::Running);
    crew.hands_off(true);
    crew.turns(AgentStatus::Running);
    crew.eyes.fails("t-1", BRANCH_EXISTS, Some(T0));
    crew.look();
    assert!(crew.titles().is_empty() && crew.told().is_empty());
}

#[test]
fn a_card_that_waits_is_raised_again_until_the_inbox_has_it() {
    let done = CardAgent {
        last_finished_at: Some(T0),
        ..agent("t-1", AgentStatus::Completed)
    };
    let crew = Crew::with(done, true);
    let nudges = crew.nudges();
    let after = |by: Span| {
        crew.wait(by);
        nudges.check();
        crew.told()
    };
    assert!(after(mins(5)).is_empty(), "the finish had its chance first");
    let told = after(mins(6));
    let [(to, text)] = &told[..] else {
        panic!("{told:?}")
    };
    assert_eq!(to, "minion");
    for part in ["still waiting on the user", "finished 11m ago"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(text.contains(&format!("clawban://card/{}", crew.card)));
    assert_eq!(crew.agent(crew.card).nudge.map(|n| n.count), Some(1));

    assert!(after(mins(50)).is_empty(), "not again within two hours");
    let told = after(mins(70));
    assert!(told[0].1.contains("reminder 2 of 3"), "{told:?}");

    let mut asked = item("ib-1", InboxKind::Decision, "3 questions");
    asked.card_id = Some(crew.card);
    crew.file_item(asked);
    assert!(after(Span::hours(3)).is_empty());
}

#[test]
fn the_user_is_reminded_of_a_card_that_is_theirs() {
    let mut done = agent("t-1", AgentStatus::Completed);
    done.last_finished_at = Some(T0);
    let watch = Watch::new();
    let board = watch.t3_board();
    let card = watch.add(board, ColumnRole::InProgress, "Fix the export");
    watch.set_agent(card, done);
    let settings = watch.engine.settings();
    assert!(settings.reminders.waiting_threads);
    let hours = i64::from(settings.reminders.after_hours);
    let nudges = Nudges::new(watch.tools.clone());
    watch.wait(mins(hours * 60 - 1));
    nudges.check();
    assert!(watch.fakes.notifier.posted().is_empty());
    watch.wait(mins(1));
    nudges.check();
    let posted = watch.fakes.notifier.posted();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].id, format!("your-turn-reminder-{card}"));
    assert_eq!(posted[0].target, Some(Target::Card(card)));
    assert_eq!(watch.agent(card).reminder.map(|r| r.count), Some(1));
}

// HandsOffLockTests

#[test]
fn a_tools_notification_can_be_silent_and_open_a_chat_about_a_card() {
    let crew = Crew::new(AgentStatus::Running);
    let note = Notification {
        id: "note".to_owned(),
        title: "Which index?".to_owned(),
        body: "Bearer sample-token-0123456789abcdef".to_owned(),
        target: Some(Target::Inbox(crew.board)),
        card: Some(crew.card),
        sound: false,
    };
    crew.tools.post(note.clone());
    let posted = crew.fakes.notifier.posted().remove(0);
    assert!(!posted.body.contains("sample-token"), "{}", posted.body);
    let body = posted.body.clone();
    assert_eq!(posted, Notification { body, ..note });
}

#[test]
fn hands_off_takes_back_that_cards_nudge_and_no_other() {
    let done = |thread: &str| CardAgent {
        last_finished_at: Some(T0),
        ..agent(thread, AgentStatus::Completed)
    };
    let crew = Crew::with(done("t-1"), true);
    let other = crew.add_agent(crew.board, ColumnRole::InProgress, done("t-2"));
    crew.wait(mins(20));
    crew.nudges().check();
    assert!(crew.agent(crew.card).nudge.is_some() && crew.agent(other).nudge.is_some());

    crew.heard();
    crew.hands_off(true);
    let told = errands(&crew.heard());
    let [Errand::HandsOff { card, on, watches }] = &told[..] else {
        panic!("{told:?}")
    };
    crew.post.hands_off(*card, *on, *watches);
    let logged = errands(&crew.heard());
    let [Errand::LogMove(line)] = &logged[..] else {
        panic!("{logged:?}")
    };
    assert!(line.contains("suppressed 1 queued message(s)"), "{line}");
    assert_eq!(crew.agent(crew.card).nudge, None);
    assert!(crew.agent(other).nudge.is_some());

    let (_, text) = crew.one();
    assert!(!text.contains("Fix the export"), "{text}");
    assert!(text.contains("t-2"), "{text}");
}

#[test]
fn a_card_taken_over_while_its_line_waits_to_go_again_is_left_out() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Running);
    crew.turns(AgentStatus::Completed);
    crew.fail(1);
    assert!(crew.told().is_empty());
    crew.hands_off(true);
    crew.wait(mins(5));
    assert!(crew.told().is_empty());
    assert!(crew.outbox().is_empty());
}

// MateAskedRepliesTests

fn runs(crew: &Crew, last: AgentStatus, words: &str) {
    crew.turns(AgentStatus::Running);
    says(crew, words);
    crew.turns(last);
}

fn asked_by(crew: &Crew, who: &str) {
    crew.look();
    crew.monitor.herald().asked(crew.card, &ThreadId::from(who));
}

fn waits_for_answer(crew: &Crew) -> Option<ThreadId> {
    let mail = crew.tools.mail.lock();
    mail.replies.asker(&"t-1".into()).cloned()
}

fn to(told: &[(String, String)], who: &str) -> String {
    let texts = told.iter().filter(|(to, _)| to == who);
    texts.map(|(_, text)| text.as_str()).collect()
}

#[test]
fn an_answer_to_the_captains_question_goes_back_to_the_captain() {
    let crew = Crew::new(AgentStatus::Completed);
    asked_by(&crew, "captain");
    assert_eq!(waits_for_answer(&crew), Some("captain".into()));
    runs(&crew, AgentStatus::Completed, "It ran and found nothing.");
    let told = crew.told();
    let captain = to(&told, "captain");
    for part in [
        "agent answered the message you sent it",
        "It ran and found nothing.",
        "bring the answer to the user",
    ] {
        assert!(captain.contains(part), "{part}: {captain}");
    }
    let minion = to(&told, "minion");
    assert!(minion.contains("agent finished"), "{minion}");
    assert!(minion.contains("don't put it in the Inbox"), "{minion}");
    assert_eq!(waits_for_answer(&crew), None);

    // Nobody asked for the next run.
    runs(&crew, AgentStatus::Completed, "Also tidied up.");
    let told = crew.told();
    assert!(to(&told, "captain").is_empty());
    assert!(to(&told, "minion").contains("tidied"));
}

#[test]
fn a_captain_hears_when_the_run_it_asked_for_was_stopped() {
    let crew = Crew::new(AgentStatus::Completed);
    asked_by(&crew, "captain");
    runs(&crew, AgentStatus::Interrupted, "Hm");
    let captain = to(&crew.told(), "captain");
    assert!(captain.contains("didn't answer"), "{captain}");
}

#[test]
fn a_captain_without_a_minion_hears_of_the_answer_once() {
    let crew = Crew::solo(AgentStatus::Completed);
    asked_by(&crew, "captain");
    assert_eq!(waits_for_answer(&crew), None);
    runs(&crew, AgentStatus::Completed, "Done.");
    let (to, text) = crew.one();
    assert_eq!(to, "captain");
    assert_eq!(text.matches("agent finished").count(), 1, "{text}");
}

#[test]
fn the_minions_own_messages_wait_for_no_answer() {
    let crew = Crew::new(AgentStatus::Completed);
    asked_by(&crew, "minion");
    assert_eq!(waits_for_answer(&crew), None);
}

// RexNotificationsAndRedactionTests, RexBugSweepRegressionTests

#[test]
fn a_waiting_pane_notifies_without_a_request_and_is_answered_in_rex() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    watch.set_captain(watch.card(card).board_id, "captain");
    watch.eyes.status(PANE, AgentStatus::Running);
    watch.monitor.refresh(card);
    watch.eyes.status(PANE, AgentStatus::Waiting);
    watch.monitor.refresh(card);
    let posted = watch.fakes.notifier.posted();
    assert_eq!(posted[0].title, "Agent needs your input");
    let outbox = watch.tools.mail.lock().outbox.clone();
    let post = Dispatcher::new(watch.tools.clone(), file::path(&watch.root()));
    assert!(outbox.has_pending());
    post.flush();
    let sent = watch.hands.take_sent();
    assert!(sent[0].1.contains("answer in Rex"), "{sent:?}");

    // The same words again, for a second request.
    let ids = [format!("input-{card}")];
    watch.engine.ports().notifier.clear(&ids);
    watch.eyes.status(PANE, AgentStatus::Running);
    watch.monitor.refresh(card);
    watch.eyes.show(PANE, |seen| {
        seen.status = AgentStatus::Waiting;
        seen.updated_at = Some(T0 + mins(1));
    });
    watch.monitor.refresh(card);
    assert_eq!(watch.fakes.notifier.posted().len(), 1);
}

#[test]
fn a_secret_in_a_question_stays_out_of_the_notification() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Running);
    let secret = ["ghp_", "1234567890abcdefghijklmnopQRSTUV"].concat();
    asks(&crew, None, &format!("Use {secret}?"));
    let notices = crew.notices();
    assert_eq!(notices.len(), 1);
    assert!(!notices[0].1.contains(&secret), "{notices:?}");
}

#[test]
fn rex_holding_a_message_back_is_not_a_failure() {
    let crew = Crew::new(AgentStatus::Running);
    let captain = crew.watch.board(crew.board).captain.unwrap().thread;
    let send = |answer: &str| {
        crew.hands.fail(RuntimeError::Failed(answer.to_owned()));
        crew.tools.send(&captain, "hello".to_owned())
    };
    let busy = RexError::NotReady("the pane is working".to_owned()).to_string();
    assert_eq!(send(&busy), Sent::NotNow(busy.clone()));
    assert!(matches!(send("no such pane"), Sent::Failed(_)));
}

#[test]
fn a_deleted_boards_nudges_go_nowhere() {
    let done = CardAgent {
        last_finished_at: Some(T0),
        ..agent("t-1", AgentStatus::Completed)
    };
    let crew = Crew::with(done, true);
    crew.wait(mins(20));
    crew.nudges().check();
    crew.run(CardCommand::Delete(crew.card));
    crew.run(BoardCommand::Delete(crew.board));
    assert!(crew.told().is_empty() && crew.outbox().is_empty());
}
