//! What GitHub says about the pull requests of cards.

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::pr::events::Outcome;
use clawban_domain::pr::{PrChecks, PrReview, PrState};

use super::{Crew, details, merged, mins, waits_for_review};
use crate::command::CardCommand;
use crate::monitor::fakes::with_pulls;
use crate::ports::Target;
use crate::testing::pr;

const READY: &str = "PR ready for review";

/// Its checks were pending, and now they pass.
fn turns_green(crew: &Crew) {
    crew.eyes.knows(waits_for_review(PrChecks::Pending));
    crew.github(waits_for_review(PrChecks::Passing));
}

fn is_reviewed(crew: &Crew, review: PrReview) {
    crew.eyes.knows(waits_for_review(PrChecks::Passing));
    crew.github(details(PrChecks::Passing, review));
}

fn announce(crew: &Crew) {
    crew.monitor.herald().announce_ready();
}

/// What the captain or minion heard of the pull request, and not of how the card's agent does.
fn watching() -> Crew {
    let mut agent = with_pulls("t-1", AgentStatus::Completed, &[pr(42, PrState::Open)]);
    agent.background_work = Some("Watching PR #42".to_owned());
    Crew::with(agent, true)
}

// AgentNotificationTests

#[test]
fn a_green_pull_request_is_told_to_the_user_and_the_captain() {
    let crew = Crew::with_pull(false);
    turns_green(&crew);
    crew.wait(mins(2));
    announce(&crew);
    let posted = crew.fakes.notifier.posted();
    assert_eq!(posted[0].target, Some(Target::Card(crew.card)));
    let body = "Fix the export — #42 Fix export".to_owned();
    assert_eq!(crew.notices(), [(READY.to_owned(), body)]);
    let (to, text) = crew.one();
    assert_eq!(to, "captain");
    assert!(
        text.contains("PR #42 \"Fix export\" is green and ready for review"),
        "{text}"
    );
    assert!(text.contains("don't notify them about it again"), "{text}");
}

#[test]
fn a_green_pull_request_waits_until_its_agent_stops() {
    let crew = Crew::with_pull(true);
    let pulls = [pr(42, PrState::Open)];
    crew.set_agent(crew.card, with_pulls("t-1", AgentStatus::Running, &pulls));
    turns_green(&crew);
    crew.wait(mins(2));
    announce(&crew);
    assert!(crew.titles().is_empty());
    crew.eyes.pulls("t-1", &pulls);
    crew.turns(AgentStatus::Completed);
    announce(&crew);
    assert_eq!(crew.titles(), [READY]);
    announce(&crew);
    assert!(crew.titles().is_empty());
}

#[test]
fn a_pull_request_has_to_stay_green_before_that_is_told() {
    let crew = Crew::with_pull(true);
    turns_green(&crew);
    announce(&crew);
    assert!(crew.titles().is_empty(), "too soon");
    crew.wait(mins(1));
    crew.github(waits_for_review(PrChecks::Pending));
    crew.wait(mins(3));
    announce(&crew);
    assert!(crew.titles().is_empty(), "more checks turned up");
    crew.github(waits_for_review(PrChecks::Passing));
    crew.wait(mins(2));
    announce(&crew);
    assert_eq!(crew.titles(), [READY]);
}

#[test]
fn a_hands_off_cards_green_pull_request_is_told_only_to_the_user() {
    let crew = Crew::with_pull(true);
    crew.hands_off(true);
    turns_green(&crew);
    crew.wait(mins(2));
    announce(&crew);
    assert_eq!(crew.titles(), [READY]);
    assert!(crew.told().is_empty());
}

#[test]
fn failing_checks_are_told_only_to_the_captain() {
    let crew = Crew::with_pull(false);
    crew.eyes.knows(waits_for_review(PrChecks::Passing));
    crew.github(waits_for_review(PrChecks::Failing));
    assert!(crew.titles().is_empty());
    let (to, text) = crew.one();
    assert_eq!(to, "captain");
    assert!(text.contains("has failing checks"), "{text}");
}

#[test]
fn a_pull_request_on_no_card_is_ignored() {
    let crew = Crew::new(AgentStatus::Running);
    turns_green(&crew);
    crew.wait(mins(2));
    announce(&crew);
    assert!(crew.titles().is_empty() && crew.told().is_empty());
}

// BoardSignalsTests

#[test]
fn an_approval_nobody_watches_for_goes_to_the_minion() {
    let crew = Crew::with_pull(true);
    is_reviewed(&crew, PrReview::Approved);
    let (to, text) = crew.one();
    assert_eq!(to, "minion");
    assert!(
        text.contains("PR #42 \"Fix export\" was approved"),
        "{text}"
    );
    assert!(text.contains("isn't watching"), "{text}");
}

#[test]
fn requested_changes_go_to_the_captain_without_a_minion() {
    let crew = Crew::with_pull(false);
    is_reviewed(&crew, PrReview::ChangesRequested);
    let (to, text) = crew.one();
    assert_eq!(to, "captain");
    assert!(text.contains("requested changes on PR #42"), "{text}");
}

#[test]
fn a_review_is_left_to_an_agent_that_watches() {
    let crew = watching();
    is_reviewed(&crew, PrReview::Approved);
    assert!(crew.told().is_empty());
}

#[test]
fn a_merge_is_told_once_whoever_says_it_first() {
    let crew = watching();
    crew.eyes.knows(waits_for_review(PrChecks::Passing));
    crew.github(merged());
    let (_, text) = crew.one();
    assert!(text.contains("PR #42 was merged"), "{text}");
    // T3 says so too, in the agent's own list.
    crew.eyes.pulls("t-1", &[pr(42, PrState::Open)]);
    crew.look();
    crew.eyes.pulls("t-1", &[pr(42, PrState::Merged)]);
    crew.look();
    let told = crew.told();
    assert!(!told.iter().any(|(_, text)| text.contains("merged")));
}

#[test]
fn a_merge_is_logged_from_waiting_to_delivered() {
    let crew = Crew::with_pull(true);
    crew.eyes.knows(waits_for_review(PrChecks::Passing));
    crew.github(merged());
    assert_eq!(crew.log(), [("merged".to_owned(), Outcome::Queued)]);
    crew.one();
    assert_eq!(crew.log(), [("merged".to_owned(), Outcome::Delivered)]);
    let mail = crew.tools.mail.lock();
    let event = mail.log.events().next().unwrap();
    assert_eq!((event.number, &event.thread), (42, &"minion".into()));
}

#[test]
fn a_send_that_failed_is_logged_as_failed() {
    let crew = Crew::with_pull(true);
    crew.fail(1);
    is_reviewed(&crew, PrReview::Approved);
    assert!(crew.told().is_empty());
    assert_eq!(crew.log(), [("approved".to_owned(), Outcome::Failed)]);
}

#[test]
fn a_hands_off_cards_reviews_reach_nobody() {
    let crew = Crew::with_pull(true);
    crew.hands_off(true);
    is_reviewed(&crew, PrReview::Approved);
    assert!(crew.told().is_empty());
}

#[test]
fn a_deleted_cards_event_is_dropped_and_logged_so() {
    let crew = Crew::with_pull(true);
    is_reviewed(&crew, PrReview::Approved);
    assert_eq!(crew.tools.mail.lock().drop_card(crew.card), 1);
    crew.run(CardCommand::Delete(crew.card));
    assert!(crew.told().is_empty());
    assert_eq!(crew.log(), [("approved".to_owned(), Outcome::Dropped)]);
}
