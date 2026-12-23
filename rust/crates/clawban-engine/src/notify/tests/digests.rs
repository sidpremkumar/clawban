//! What the captain is sent of the Inbox, and what the user hears of it.

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::coordinator::obligations::ObligationKind;
use clawban_domain::ids::{BoardId, InboxItemId};
use clawban_domain::inbox::messages::{Responder, WATCHING_MARKER};
use clawban_domain::inbox::review::{DIGEST_SPACING, LatestRun};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::time::{Span, Timestamp};

use super::{Crew, item, mins};
use crate::command::{BoardCommand, InboxCommand, PanelEdit, UiCommand};
use crate::notify::OnShow;
use crate::notify::inbox::{CHECK_EVERY, ResendError, Rounds, Triage};
use crate::ports::Target;
use crate::testing::T0;

/// By now a captain that stopped is quiet, and the Inbox may be looked at again.
const SETTLES: Span = Span::seconds(30);

/// A crew whose captain has been quiet for a while, and its Inbox.
struct Desk {
    crew: Crew,
    triage: Triage,
}

impl std::ops::Deref for Desk {
    type Target = Crew;
    fn deref(&self) -> &Crew {
        &self.crew
    }
}

fn over(at: Timestamp, cleanly: bool) -> Option<LatestRun> {
    let at = Some(at);
    Some(LatestRun::Ended { at, cleanly })
}

impl Desk {
    fn over(crew: Crew) -> Self {
        let triage = crew.triage();
        crew.eyes.runs("captain", over(T0 - mins(11), true));
        Self { crew, triage }
    }

    fn new() -> Self {
        Self::over(Crew::new(AgentStatus::Completed))
    }

    fn now(&self) -> Timestamp {
        self.engine.now()
    }

    /// What the captain is sent this much later.
    fn after(&self, by: Span) -> Vec<String> {
        self.wait(by);
        self.triage.check();
        self.sent()
    }

    fn sent(&self) -> Vec<String> {
        let sent = self.hands.take_sent().into_iter();
        sent.map(|(to, text)| {
            assert_eq!(to, "captain");
            text
        })
        .collect()
    }

    fn check(&self) -> Vec<String> {
        self.after(Span::seconds(0))
    }

    fn captain_runs(&self, run: Option<LatestRun>) {
        self.eyes.runs("captain", run);
    }

    fn file(&self, id: &str, kind: InboxKind, summary: &str) {
        let item = item(id, kind, summary);
        self.file_item(InboxItem {
            created_at: self.now(),
            ..item
        });
    }

    fn withdraw(&self, id: &str, why: &str) {
        self.run(InboxCommand::Withdraw {
            board: self.board,
            item: id.into(),
            why: why.to_owned(),
        });
    }

    fn answered_by_captain(&self, id: &str) {
        self.run(InboxCommand::Answer {
            board: self.board,
            item: id.into(),
            answer: "yes".to_owned(),
            by: Responder::Captain,
        });
    }

    fn badge(&self) -> usize {
        let board = self.watch.board(self.board);
        let needs_user = |item: &&InboxItem| board.inbox_item_needs_user(item);
        board.inbox.iter().filter(needs_user).count()
    }

    /// An item the captain reviewed and left for the user, about the crew's card.
    fn leave(&self, id: &str, kind: InboxKind) {
        let now = self.now();
        let left = InboxItem {
            card_id: Some(self.card),
            created_at: now - mins(10),
            digested_at: Some(now - mins(10)),
            reviewed_at: Some(now - mins(9)),
            notified_at: Some(now - mins(9)),
            ..item(id, kind, id)
        };
        self.file_item(left);
    }

    /// The user has the board's chat in view, or looks at something else.
    fn chat_in_view(&self, on: bool) {
        self.triage.shows(OnShow {
            board: on.then_some(self.board),
            card: Some(self.card),
        });
    }
}

fn one(messages: Vec<String>) -> String {
    let [message] = messages.try_into().unwrap();
    message
}

// InboxTests

#[test]
fn new_items_go_to_a_quiet_captain() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Pick a DB");
    desk.file("ib-2", InboxKind::Fyi, "Merged PLA-1");
    let text = one(desk.check());
    assert!(text.starts_with("[Clawban] Inbox triage: 2 new items from the minion."));
    let link = format!("clawban://board/{}/inbox", desk.board);
    for part in ["[Decision]", "Pick a DB", "ib-1", &link] {
        assert!(text.contains(part), "{part}: {text}");
    }
    for id in ["ib-1", "ib-2"] {
        assert_eq!(desk.item(id).digested_at, Some(T0));
    }
}

#[test]
fn the_user_hears_once_the_captain_reviewed_and_only_once() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Pick");
    desk.file("ib-2", InboxKind::Decision, "Done");
    desk.file("ib-3", InboxKind::Fyi, "Fyi");
    assert_eq!(desk.check().len(), 1);
    assert_eq!((desk.titles().len(), desk.badge()), (0, 0));

    desk.captain_runs(Some(LatestRun::Active));
    desk.after(mins(15));
    assert_eq!((desk.titles().len(), desk.badge()), (0, 0));

    desk.captain_runs(over(desk.now(), false));
    desk.after(SETTLES);
    assert_eq!((desk.titles().len(), desk.badge()), (0, 0));

    desk.answered_by_captain("ib-2");
    desk.wait(CHECK_EVERY);
    desk.captain_runs(over(desk.now() - Span::seconds(7), true));
    desk.triage.check();
    assert!(desk.titles().is_empty(), "a queued turn may still start");

    desk.after(SETTLES);
    let posted = desk.fakes.notifier.posted();
    assert_eq!(posted[0].id, "inbox-ib-1");
    assert_eq!(posted[0].target, Some(Target::Inbox(desk.board)));
    assert_eq!(desk.titles(), ["Decision needed"]);
    assert_eq!(desk.badge(), 1);
    assert!(desk.item("ib-1").reviewed_at.is_some());
    desk.after(Span::hours(1));
    assert!(desk.titles().is_empty());
}

#[test]
fn a_notification_about_an_item_names_the_card_it_is_linked_to() {
    let desk = Desk::new();
    for (id, card_id) in [("ib-1", Some(desk.card)), ("ib-2", None)] {
        desk.file_item(InboxItem {
            card_id,
            created_at: desk.now() - mins(10),
            digested_at: Some(desk.now() - mins(10)),
            reviewed_at: Some(desk.now() - mins(9)),
            ..item(id, InboxKind::Decision, id)
        });
    }
    desk.check();
    let mut posted = desk.fakes.notifier.posted();
    posted.sort_by(|a, b| a.id.cmp(&b.id));
    let about: Vec<_> = posted.iter().map(|p| (p.id.as_str(), p.card)).collect();
    assert_eq!(
        about,
        [("inbox-ib-1", Some(desk.card)), ("inbox-ib-2", None)]
    );
}

#[test]
fn an_item_taken_back_before_a_busy_captain_saw_it_never_reaches_the_user() {
    let desk = Desk::new();
    desk.captain_runs(Some(LatestRun::Active));
    desk.file("ib-1", InboxKind::Decision, "Flaky CI — retry?");
    assert!(desk.after(Span::hours(2)).is_empty());
    assert_eq!((desk.titles().len(), desk.badge()), (0, 0));
    desk.withdraw("ib-1", "CI passed on retry");
    desk.after(CHECK_EVERY);
    assert_eq!((desk.titles().len(), desk.badge()), (0, 0));
}

#[test]
fn filing_an_item_notifies_nobody() {
    let desk = Desk::new();
    for (id, kind) in [
        ("ib-1", InboxKind::Decision),
        ("ib-2", InboxKind::Action),
        ("ib-3", InboxKind::Fyi),
    ] {
        desk.file(id, kind, id);
    }
    desk.check();
    assert_eq!(desk.watch.board(desk.board).open_inbox().count(), 3);
    assert!(desk.titles().is_empty());
}

#[test]
fn an_item_is_sent_again_once_when_the_captains_run_failed_and_is_then_owed() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Pick a DB");
    assert_eq!(desk.check().len(), 1);
    assert!(desk.triage.owed(desk.board).is_empty());

    desk.captain_runs(over(desk.now() + Span::seconds(5), false));
    assert!(one(desk.after(mins(15))).contains("Pick a DB"));
    let item = desk.item("ib-1");
    assert_eq!(item.auto_resent_at, Some(desk.now()));
    assert_eq!(item.digested_at, Some(desk.now()));
    assert!(desk.triage.owed(desk.board).is_empty());

    desk.captain_runs(over(desk.now() + Span::seconds(5), false));
    for _ in 0..4 {
        assert!(desk.after(mins(15)).is_empty(), "never a second time");
    }
    let item = desk.item("ib-1");
    assert_eq!((item.notified_at, item.reviewed_at), (None, None));
    assert_eq!((desk.titles().len(), desk.badge()), (0, 0));
    let owed = desk.triage.owed(desk.board);
    let [owed] = &owed[..] else {
        panic!("{owed:?}")
    };
    assert!(matches!(
        &owed.kind,
        ObligationKind::UntriagedInbox { item, run_failed: true } if *item == InboxItemId::from("ib-1")
    ));
}

#[test]
fn sending_the_inbox_again_starts_the_captains_time_over() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Pick a DB");
    desk.file("ib-2", InboxKind::Fyi, "Merged");
    desk.check();
    let first = desk.item("ib-1").digested_at;
    desk.captain_runs(over(desk.now() + Span::seconds(5), false));
    desk.wait(mins(20));
    // The monitor's look at the run is what says it failed; the time alone makes the items owed.
    assert_eq!(desk.triage.owed(desk.board).len(), 2);

    desk.fail(1);
    let failed = desk.triage.resend(desk.board);
    assert!(matches!(failed, Err(ResendError::NotSent(_))));
    assert_eq!(desk.item("ib-1").digested_at, first);
    assert_eq!(desk.triage.owed(desk.board).len(), 2);

    desk.triage.resend(desk.board).unwrap();
    let text = one(desk.sent());
    assert!(
        text.contains("2 items still wait for your triage"),
        "{text}"
    );
    assert!(text.contains("ib-1"), "{text}");
    assert_eq!(desk.item("ib-1").digested_at, Some(desk.now()));
    assert!(desk.triage.owed(desk.board).is_empty());
    assert!(desk.titles().is_empty());

    desk.captain_runs(over(desk.now() + Span::seconds(30), true));
    desk.after(mins(1));
    assert_eq!(desk.titles(), ["Decision needed"]);
}

#[test]
fn a_captain_hears_that_the_minion_took_back_an_item_it_knows() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Action, "Merge PR 1");
    assert_eq!(desk.check().len(), 1);
    desk.file("ib-2", InboxKind::Action, "Merge PR 2");
    desk.withdraw("ib-2", "merged");
    desk.withdraw("ib-1", "Sam approved and queued it");
    assert_eq!(desk.item("ib-2").withdrawn_unheard_at, None);
    assert!(desk.item("ib-1").withdrawn_unheard_at.is_some());
    let text = one(desk.after(DIGEST_SPACING));
    assert!(text.starts_with("[Clawban] Inbox update: the minion withdrew an item"));
    for part in ["ib-1", "Sam approved and queued it"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("Triage them now") && !text.contains("ib-2"));
    assert_eq!(desk.item("ib-1").withdrawn_unheard_at, None);
    assert!(desk.after(DIGEST_SPACING).is_empty());
}

#[test]
fn what_was_taken_back_goes_along_with_what_is_new() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Old");
    desk.file("ib-2", InboxKind::Fyi, "Settled by the captain");
    desk.check();
    desk.answered_by_captain("ib-2");
    desk.withdraw("ib-1", "moot");
    desk.file("ib-3", InboxKind::Fyi, "Fresh");
    let text = one(desk.after(DIGEST_SPACING));
    for part in [
        "Inbox triage: 1 new item",
        "Inbox update: the minion withdrew an item",
        "ib-1",
        "ib-3",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("ib-2"), "{text}");
}

#[test]
fn a_captain_at_work_is_left_alone_and_that_is_no_try() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    desk.captain_runs(Some(LatestRun::Active));
    assert!(desk.check().is_empty());
    desk.captain_runs(over(T0 - mins(11), true));
    assert_eq!(desk.after(CHECK_EVERY).len(), 1);
}

#[test]
fn a_digest_waits_until_the_captain_is_quiet() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    desk.captain_runs(over(T0 - Span::seconds(7), true));
    assert!(desk.check().is_empty());
    assert_eq!(desk.after(SETTLES).len(), 1);
}

#[test]
fn digests_keep_their_distance_and_repeat_nothing() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "First");
    assert_eq!(desk.check().len(), 1);
    desk.file("ib-2", InboxKind::Action, "Second");
    assert!(desk.after(Span::seconds(30)).is_empty());
    let text = one(desk.after(DIGEST_SPACING));
    assert!(text.contains("1 new item") && text.contains("Second"));
    assert!(!text.contains("First"), "{text}");
    assert!(desk.after(DIGEST_SPACING).is_empty());
}

#[test]
fn a_digest_that_failed_goes_again_after_the_spacing() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    desk.fail(1);
    assert!(desk.check().is_empty());
    assert_eq!(desk.item("ib-1").digested_at, None);
    assert!(desk.after(Span::seconds(30)).is_empty());
    assert_eq!(desk.after(DIGEST_SPACING).len(), 1);
    assert!(desk.item("ib-1").digested_at.is_some());
}

#[test]
fn completed_boards_boards_without_a_minion_and_settled_items_get_no_digest() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    desk.run(BoardCommand::SetCompleted(desk.board, true));
    assert!(desk.check().is_empty());

    let desk = Desk::over(Crew::solo(AgentStatus::Completed));
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    assert!(desk.check().is_empty());

    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    desk.run(InboxCommand::Dismiss {
        board: desk.board,
        item: "ib-1".into(),
        by: Responder::User,
    });
    assert!(desk.check().is_empty());
}

#[test]
fn no_digest_goes_out_blind() {
    let desk = Desk::new();
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    desk.captain_runs(None);
    assert!(
        desk.check().is_empty(),
        "how the captain's run stands isn't known"
    );
    desk.captain_runs(over(T0 - mins(11), true));
    desk.eyes.connected(false);
    assert!(desk.after(CHECK_EVERY).is_empty(), "T3 takes no message");
    desk.eyes.connected(true);
    assert_eq!(desk.after(CHECK_EVERY).len(), 1);
}

#[test]
fn a_captain_raises_what_waits_once_while_the_user_watches_its_chat() {
    let desk = Desk::new();
    open_chat(&desk, desk.board);
    desk.leave("ib-1", InboxKind::Decision);
    desk.leave("ib-2", InboxKind::Action);
    desk.leave("ib-3", InboxKind::Fyi);
    desk.leave("ib-4", InboxKind::Decision);
    desk.run(InboxCommand::Hold {
        board: desk.board,
        item: "ib-4".into(),
        held: true,
    });
    desk.chat_in_view(false);
    assert!(desk.check().is_empty());
    desk.chat_in_view(true);
    assert!(desk.after(Span::seconds(16)).is_empty(), "only just opened");
    let text = one(desk.after(Span::seconds(21)));
    for part in [
        WATCHING_MARKER,
        "2 Inbox items are still waiting",
        "ib-1",
        "ib-2",
        "AskUserQuestion",
        "hold: true",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("ib-3") && !text.contains("ib-4"), "{text}");
    assert_eq!(desk.item("ib-1").presented_at, Some(desk.now()));
    assert_eq!(desk.item("ib-3").presented_at, None);
    assert!(desk.after(DIGEST_SPACING).is_empty());
}

#[test]
fn a_bug_report_can_say_when_the_inbox_was_looked_after() {
    let desk = Desk::new();
    let board = desk.board;
    assert_eq!(desk.triage.rounds(board), Rounds::default());
    open_chat(&desk, board);
    desk.chat_in_view(true);
    desk.check();
    let looked = desk.now();
    let mut rounds = Rounds {
        checked_at: Some(looked),
        tried_at: None,
        in_view_since: Some(looked),
    };
    assert_eq!(desk.triage.rounds(board), rounds);
    desk.file("ib-1", InboxKind::Decision, "Which DB?");
    assert_eq!(desk.after(SETTLES).len(), 1);
    (rounds.checked_at, rounds.tried_at) = (Some(desk.now()), Some(desk.now()));
    assert_eq!(desk.triage.rounds(board), rounds);
}

#[test]
fn looking_away_starts_the_wait_over_and_a_busy_captain_is_not_asked() {
    let desk = Desk::new();
    open_chat(&desk, desk.board);
    desk.leave("ib-1", InboxKind::Decision);
    let step = Span::seconds(16);
    desk.chat_in_view(true);
    assert!(desk.check().is_empty());
    desk.chat_in_view(false);
    assert!(desk.after(step).is_empty());
    desk.chat_in_view(true);
    assert!(desk.after(step).is_empty());
    assert!(desk.after(step).is_empty());
    desk.captain_runs(Some(LatestRun::Active));
    assert!(desk.after(step).is_empty());
    assert_eq!(desk.item("ib-1").presented_at, None);
    desk.captain_runs(over(T0 - mins(11), true));
    assert!(one(desk.after(step)).contains("ib-1"));
}

#[test]
fn what_waits_goes_along_with_a_digest() {
    let desk = Desk::new();
    open_chat(&desk, desk.board);
    desk.chat_in_view(true);
    desk.leave("ib-1", InboxKind::Action);
    assert!(desk.check().is_empty());
    let fresh = InboxItem {
        card_id: Some(desk.card),
        ..item("ib-2", InboxKind::Decision, "Pick a DB")
    };
    desk.file_item(fresh);
    let text = one(desk.after(Span::seconds(21)));
    assert!(text.starts_with("[Clawban] Inbox triage: 1 new item"));
    assert!(text.contains("1 Inbox item is still waiting"), "{text}");
    assert_eq!(desk.item("ib-2").digested_at, Some(desk.now()));
    assert_eq!(desk.item("ib-2").presented_at, None);
    assert_eq!(desk.item("ib-1").presented_at, Some(desk.now()));
}

fn open_chat(crew: &Crew, board: BoardId) {
    let edit = PanelEdit::Open(true);
    crew.run(UiCommand::Panel { board, edit });
}

// AnsweredElsewhereTests

#[test]
fn a_settled_item_takes_its_notification_back_once() {
    let desk = Desk::new();
    desk.captain_runs(Some(LatestRun::Active));
    let reviewed = InboxItem {
        digested_at: Some(T0 - mins(50)),
        reviewed_at: Some(T0 - mins(49)),
        ..item("ib-1", InboxKind::Decision, "Pick")
    };
    desk.file_item(reviewed);
    desk.check();
    assert!(desk.item("ib-1").notified_at.is_some());
    assert_eq!(desk.fakes.notifier.posted().len(), 1);

    desk.withdraw("ib-1", "answered to the agent");
    desk.after(CHECK_EVERY);
    assert!(desk.fakes.notifier.posted().is_empty());
}

#[test]
fn an_items_notification_names_its_card() {
    let desk = Desk::new();
    let reviewed = InboxItem {
        card_id: Some(desk.card),
        digested_at: Some(T0),
        reviewed_at: Some(T0),
        ..item("ib-1", InboxKind::Action, "Rotate the key")
    };
    desk.file_item(reviewed);
    desk.check();
    let body = "Fix the export — Rotate the key".to_owned();
    assert_eq!(desk.notices(), [("Action needed".to_owned(), body)]);
}

#[test]
fn a_board_without_a_captain_has_nobody_to_send_the_inbox_to() {
    let desk = Desk::new();
    let board = desk.project("Alone");
    assert_eq!(desk.triage.resend(board), Err(ResendError::NoCaptain));
}
