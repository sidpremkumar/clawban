//! Nothing is remembered of cards, boards, threads and pull requests that are gone.

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::inbox::InboxKind;
use clawban_domain::pr::watch::{PrWatch, PrWatchSnapshot};
use clawban_domain::pr::{PrChecks, PrDetails};

use super::{Crew, item, mins, waits_for_review};
use crate::command::{BoardCommand, CardCommand};
use crate::notify::cards::Desk;
use crate::notify::inbox::Triage;
use crate::outbound::Outbound;
use crate::testing::T0;

/// Something the desk remembers stays while its card is there, and goes with the card.
#[track_caller]
fn goes_with_the_card(crew: &Crew, known: impl Fn(&Desk) -> usize) {
    let herald = crew.monitor.herald();
    let count = || known(&herald.desk());
    assert_eq!(count(), 1, "it is known");
    herald.tidy();
    assert_eq!(count(), 1, "its card is there");
    crew.run(CardCommand::Delete(crew.card));
    herald.tidy();
    assert_eq!(count(), 0, "its card is gone");
}

/// The card's pull request turned green.
fn green() -> (Crew, PrDetails) {
    let crew = Crew::with_pull(false);
    let pull = waits_for_review(PrChecks::Passing);
    crew.eyes.knows(waits_for_review(PrChecks::Pending));
    crew.github(pull.clone());
    (crew, pull)
}

#[test]
fn what_was_told_of_an_agent_goes_with_its_card() {
    let crew = Crew::new(AgentStatus::Running);
    crew.turns(AgentStatus::Completed);
    goes_with_the_card(&crew, |desk| {
        let cards: std::collections::HashSet<_> = desk.agents.cards().collect();
        cards.len()
    });
}

#[test]
fn when_a_pull_request_changed_goes_with_its_card() {
    goes_with_the_card(&green().0, |desk| desk.changed_at.len());
}

#[test]
fn since_when_a_pull_request_is_ready_goes_with_its_card() {
    goes_with_the_card(&green().0, |desk| desk.ready_since.len());
}

#[test]
fn that_a_pull_request_was_announced_goes_with_its_card() {
    let (crew, _) = green();
    crew.wait(mins(2));
    crew.monitor.herald().announce_ready();
    goes_with_the_card(&crew, |desk| desk.ready.told().count());
}

#[test]
fn when_an_agent_was_answered_goes_with_its_card() {
    let crew = Crew::new(AgentStatus::Completed);
    let desk = || crew.monitor.herald().desk();
    desk().answered_at.insert("t-1".into(), T0);
    goes_with_the_card(&crew, |desk| desk.answered_at.len());
}

#[test]
fn what_the_user_said_last_goes_with_its_card() {
    let crew = Crew::new(AgentStatus::Completed);
    crew.eyes.says("t-1", "i-0", "earlier");
    crew.monitor.herald().report_user_messages();
    goes_with_the_card(&crew, |desk| desk.said.len());
}

#[test]
fn a_note_about_a_watch_goes_with_the_watch() {
    let crew = Crew::new(AgentStatus::Completed);
    let pull = waits_for_review(PrChecks::Passing);
    crew.watches_pull(PrWatch {
        url: pull.url.clone(),
        number: pull.number,
        thread_id: "minion".into(),
        since: T0,
        why: None,
        last_reported: Some(PrWatchSnapshot::from(&pull)),
        card_id: None,
    });
    crew.eyes.knows(pull);
    crew.github(super::merged());
    crew.fail(1);
    let herald = crew.monitor.herald();
    herald.deliver_watched();
    // A watched pull request is on no card, and what is known of it stays too.
    let known = || {
        let desk = herald.desk();
        (desk.watched.len(), desk.changed_at.len())
    };
    herald.tidy();
    assert_eq!(known(), (1, 1));
    let board = crew.board;
    crew.put(|work| {
        work.boards.get_mut(board).unwrap().watched_prs.clear();
    });
    herald.tidy();
    assert_eq!(known(), (0, 0));
}

// The Inbox. Its look tidies.

fn look(crew: &Crew, triage: &Triage) -> [usize; 4] {
    crew.wait(mins(1));
    triage.check();
    triage.known()
}

#[test]
fn what_is_known_of_an_inbox_goes_with_its_board() {
    let crew = Crew::new(AgentStatus::Completed);
    let triage = crew.triage();
    crew.file_item(item("ib-1", InboxKind::Decision, "Pick"));
    triage.refresh_owed();
    let [boards, owed, ..] = look(&crew, &triage);
    assert_eq!((boards, owed), (1, 1));
    crew.run(BoardCommand::Delete(crew.board));
    assert_eq!(look(&crew, &triage), [0; 4]);
}

#[test]
fn that_a_notification_was_taken_back_is_known_while_it_is_asked_about() {
    let crew = Crew::new(AgentStatus::Completed);
    let triage = crew.triage();
    let mut answered = item("ib-1", InboxKind::Decision, "Pick");
    (answered.notified_at, answered.resolved_at) = (Some(T0), Some(T0));
    crew.file_item(answered);
    assert_eq!(look(&crew, &triage)[2], 1);
    assert_eq!(look(&crew, &triage)[2], 1);
    crew.wait(mins(24 * 60));
    assert_eq!(look(&crew, &triage)[2], 0);
}

#[test]
fn what_a_dry_run_kept_from_the_captain_goes_with_the_item() {
    let mut crew = Crew::new(AgentStatus::Completed);
    let clock = crew.engine.ports().clock.clone();
    crew.watch.tools.out = Outbound::dry_run(clock);
    let triage = crew.triage();
    crew.file_item(item("ib-1", InboxKind::Decision, "Pick"));
    crew.wait(mins(20));
    assert_eq!(look(&crew, &triage)[3], 1);
    let board = crew.board;
    crew.put(|work| work.boards.get_mut(board).unwrap().inbox.clear());
    assert_eq!(look(&crew, &triage)[3], 0);
}
