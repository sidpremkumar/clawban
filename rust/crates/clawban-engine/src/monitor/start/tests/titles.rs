//! A thread that waits for the title T3 makes up. ThreadTitleTests.

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::CardId;
use clawban_domain::time::Span;

use super::quick_task;
use crate::command::{CardCommand, CardField};
use crate::monitor::fakes::Watch;
use crate::monitor::start::{StartOptions, TITLE_TIMEOUT};

const FIRST_LINE: &str = "fix the login bug";

fn titled(watch: &Watch, title: &str) {
    watch.eyes.show("new-1", |seen| {
        seen.title = Some(title.to_owned());
    });
}

/// An agent whose thread has only the title T3 took from the prompt.
fn started(watch: &Watch) -> CardId {
    let board = watch.t3_board();
    let card = quick_task(watch, board, "fix the login bug\nmore detail");
    watch.eyes.status("new-1", AgentStatus::Running);
    titled(watch, FIRST_LINE);
    let start = watch.monitor.start_agent(card, &StartOptions::default());
    start.unwrap();
    card
}

/// What was done to the thread's title since the last look.
fn renames(watch: &Watch) -> Vec<String> {
    let calls = watch.hands.take().into_iter();
    let is_title = |call: &String| call.starts_with("title") || call.starts_with("rename");
    calls.filter(is_title).collect()
}

#[test]
fn the_title_t3_makes_up_gets_the_mark_once_and_the_card_follows_it() {
    let watch = Watch::new();
    let card = started(&watch);
    let first = watch.hands.starts.lock().unwrap()[0].title.clone();
    assert_eq!(first, None, "T3 names it from the prompt first");
    assert_eq!(renames(&watch), ["title new-1"]);
    let agent = watch.agent(card);
    assert_eq!(agent.title_prefixed, Some(false));
    assert_eq!(agent.title_baseline.as_deref(), Some(FIRST_LINE));

    watch.wait(Span::seconds(30));
    watch.monitor.refresh(card);
    assert!(renames(&watch).is_empty(), "still the first title");

    titled(&watch, "Fix login redirect loop");
    watch.wait(Span::seconds(10));
    watch.monitor.refresh(card);
    let marked = "[🦞 Work] Fix login redirect loop";
    assert_eq!(renames(&watch), [format!("rename new-1: {marked}")]);
    assert_eq!(watch.card(card).title, "Fix login redirect loop");
    assert_eq!(watch.agent(card).title_prefixed, Some(true));
    titled(&watch, marked);
    for _ in 0..3 {
        watch.wait(Span::minutes(5));
        watch.monitor.refresh(card);
    }
    assert!(renames(&watch).is_empty(), "never renamed again");
    let title = watch.card(card).title;
    assert_eq!(title, "Fix login redirect loop", "the card has no mark");
}

#[test]
fn without_leave_to_ask_t3_the_first_line_is_the_title() {
    let watch = Watch::new();
    let card = quick_task(&watch, watch.t3_board(), "fix the login bug\nmore detail");
    watch.eyes.connected(false);
    let marked = format!("[🦞 Work] {FIRST_LINE}");
    titled(&watch, &marked);
    let start = watch.monitor.start_agent(card, &StartOptions::default());
    start.unwrap();
    let title = watch.hands.starts.lock().unwrap()[0].title.clone();
    assert_eq!(title, Some(marked));
    assert!(renames(&watch).is_empty());
    assert_eq!(watch.agent(card).title_prefixed, Some(true));
    assert_eq!(watch.card(card).title, FIRST_LINE);
}

#[test]
fn a_title_that_never_comes_is_not_waited_for_forever() {
    let watch = Watch::new();
    let card = started(&watch);
    renames(&watch);
    watch.wait(Span::seconds(TITLE_TIMEOUT.as_seconds() - 1));
    watch.monitor.refresh(card);
    assert!(renames(&watch).is_empty());
    watch.wait(Span::seconds(2));
    watch.monitor.refresh(card);
    let marked = format!("rename new-1: [🦞 Work] {FIRST_LINE}");
    assert_eq!(renames(&watch), [marked]);
    assert_eq!(watch.agent(card).title_prefixed, Some(true));
}

#[test]
fn once_the_run_is_over_the_title_it_has_will_do() {
    let watch = Watch::new();
    let card = started(&watch);
    renames(&watch);
    watch.eyes.status("new-1", AgentStatus::Completed);
    watch.wait(Span::seconds(10));
    watch.monitor.refresh(card);
    assert!(renames(&watch).is_empty(), "too soon to give up");
    watch.wait(Span::seconds(15));
    watch.monitor.refresh(card);
    let marked = format!("rename new-1: [🦞 Work] {FIRST_LINE}");
    assert_eq!(renames(&watch), [marked]);
}

#[test]
fn a_rename_that_failed_is_tried_a_minute_later_and_not_without_leave() {
    let watch = Watch::new();
    let card = started(&watch);
    renames(&watch);
    titled(&watch, "Fix login");
    let offline = || RuntimeError::Failed("offline".to_owned());
    watch.hands.fail(offline());
    watch.monitor.refresh(card);
    assert_eq!(renames(&watch).len(), 1);
    watch.wait(Span::seconds(30));
    watch.monitor.refresh(card);
    assert!(renames(&watch).is_empty(), "not within a minute");
    watch.wait(Span::seconds(31));
    watch.hands.fail(offline());
    watch.monitor.refresh(card);
    assert_eq!(renames(&watch).len(), 1);
    assert_eq!(watch.agent(card).title_prefixed, Some(false));

    watch.eyes.connected(false);
    watch.wait(Span::seconds(61));
    watch.monitor.refresh(card);
    assert!(renames(&watch).is_empty());
    assert_eq!(watch.agent(card).title_prefixed, Some(true), "it gave up");
}

#[test]
fn a_card_the_user_renamed_keeps_its_name() {
    let watch = Watch::new();
    let card = started(&watch);
    let mine = CardField::Title("My name".to_owned());
    watch.run(CardCommand::Edit(card, vec![mine]));
    titled(&watch, "Fix login redirect loop");
    watch.wait(Span::seconds(10));
    watch.monitor.refresh(card);
    assert_eq!(watch.card(card).title, "My name");
    let last = renames(&watch).pop().unwrap();
    assert_eq!(last, "rename new-1: [🦞 Work] Fix login redirect loop");
}
