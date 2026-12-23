//! What the user says to agents themselves.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::CardId;
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::time::Span;

use super::{Crew, item};
use crate::testing::{T0, agent};

/// The user types this in T3, after something Clawban had seen.
fn types(crew: &Crew, text: &str) {
    let herald = crew.monitor.herald();
    crew.eyes.says("t-1", "i-0", "earlier");
    herald.report_user_messages();
    crew.eyes.says("t-1", "i-1", text);
    herald.report_user_messages();
    herald.report_user_messages();
}

fn about(card: CardId, id: &str, kind: InboxKind, summary: &str) -> InboxItem {
    let mut item = item(id, kind, summary);
    item.card_id = Some(card);
    item
}

// BoardSignalsTests

#[test]
fn what_the_user_types_in_t3_goes_to_the_minion_once() {
    let crew = Crew::new(AgentStatus::Completed);
    types(&crew, "Skip the migration, the DB team owns it");
    let (to, text) = crew.one();
    assert_eq!(to, "minion");
    assert!(
        text.contains("the user messaged the agent directly (in T3"),
        "{text}"
    );
    assert!(
        text.contains("Skip the migration, the DB team owns it"),
        "{text}"
    );
    assert_eq!(text.matches("Skip the migration").count(), 1);
}

#[test]
fn a_coordinators_own_thread_is_not_read() {
    let crew = Crew::new(AgentStatus::Completed);
    crew.set_agent(crew.card, agent("minion", AgentStatus::Completed));
    let herald = crew.monitor.herald();
    crew.eyes.says("minion", "i-1", "a");
    herald.report_user_messages();
    crew.eyes.says("minion", "i-2", "b");
    herald.report_user_messages();
    assert!(crew.told().is_empty());
}

// AnsweredElsewhereTests

#[test]
fn a_message_carries_what_the_inbox_asks_about_the_card() {
    let crew = Crew::new(AgentStatus::Completed);
    let other = crew.add(crew.board, ColumnRole::Review, "Lint fix");
    let mine = about(crew.card, "ib-mine", InboxKind::Decision, "Approve it?");
    let fyi = about(crew.card, "ib-fyi", InboxKind::Fyi, "Checks are green");
    let elsewhere = about(other, "ib-other", InboxKind::Decision, "Who fixes lint?");
    for item in [mine, fyi, elsewhere] {
        crew.file_item(item);
    }
    types(&crew, "Approved, go with the JWT option");
    let (_, text) = crew.one();
    for part in [
        "Approved, go with the JWT option",
        "Still open in the Inbox about this card: ib-mine [Decision]",
        "clawban_inbox_resolve",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("ib-fyi") && !text.contains("ib-other"));
    assert_eq!(crew.item("ib-mine").user_spoke_at, Some(T0));
    assert_eq!(crew.item("ib-other").user_spoke_at, None);
}

#[test]
fn a_message_about_a_card_the_inbox_asks_nothing_about_is_only_that() {
    let crew = Crew::new(AgentStatus::Completed);
    types(&crew, "Skip the migration");
    let (_, text) = crew.one();
    assert!(!text.contains("Still open in the Inbox"), "{text}");
}

#[test]
fn the_minion_hears_of_a_hands_off_card_only_when_the_inbox_asks_about_it() {
    let crew = Crew::new(AgentStatus::Completed);
    crew.hands_off(true);
    types(&crew, "nothing to see here");
    assert!(crew.told().is_empty());
    crew.file_item(about(crew.card, "ib-1", InboxKind::Decision, "Approve it?"));
    types(&crew, "Approved");
    let (to, text) = crew.one();
    assert_eq!(to, "minion");
    assert!(text.contains("isn't yours to steer"), "{text}");
    assert!(text.contains("ib-1"), "{text}");
}

#[test]
fn a_message_sent_from_clawban_carries_the_items_too() {
    let crew = Crew::new(AgentStatus::Completed);
    crew.file_item(about(crew.card, "ib-1", InboxKind::Action, "Approve it?"));
    crew.monitor.send(crew.card, "yes, approved").unwrap();
    let told = crew.told();
    let (to, text) = told.last().unwrap();
    assert_eq!(to, "minion");
    assert!(text.contains("ib-1 [Action]"), "{text}");
    assert_eq!(crew.item("ib-1").user_spoke_at, Some(T0));
}

// CardLoopGuardTests

#[test]
fn a_message_in_t3_frees_a_paused_card_and_settles_its_item() {
    let mut paused = agent("t-1", AgentStatus::Completed);
    let state = r#"{"kind":"ci_loop","bounceCount":3,"seenAttemptKeys":["a","b","c"],"pausedAt":"2026-12-01T10:00:00Z","inboxItemID":"ib-loop"}"#;
    paused.loop_state = Some(serde_json::from_str(state).unwrap());
    let crew = Crew::with(paused, false);
    crew.file_item(about(
        crew.card,
        "ib-loop",
        InboxKind::Action,
        "Loop paused",
    ));
    let herald = crew.monitor.herald();
    crew.eyes.says("t-1", "turn-1", "Initial note");
    herald.report_user_messages();
    assert!(crew.agent(crew.card).is_loop_paused());
    crew.eyes.says("t-1", "turn-2", "I fixed it, try again");
    herald.report_user_messages();
    assert_eq!(crew.agent(crew.card).loop_state, None);
    assert!(!crew.item("ib-loop").is_open());
}

#[test]
fn an_answer_in_t3_is_told_as_an_answer_and_not_again_as_a_message() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Running);
    crew.eyes.says("t-1", "i-0", "earlier");
    crew.monitor.herald().report_user_messages();
    crew.eyes.show("t-1", |seen| {
        seen.status = AgentStatus::Waiting;
        seen.pending_request_count = 1;
        seen.waiting_request = Some("Which table?".to_owned());
    });
    crew.look();
    crew.told();
    crew.eyes.show("t-1", |seen| {
        seen.status = AgentStatus::Running;
        seen.pending_request_count = 0;
        seen.waiting_request = None;
    });
    crew.eyes.says("t-1", "i-1", "The big one");
    crew.look();
    crew.wait(Span::seconds(5));
    crew.monitor.herald().report_user_messages();
    let (to, text) = crew.one();
    assert_eq!(to, "minion");
    assert_eq!(text.matches("The big one").count(), 1, "{text}");
}
