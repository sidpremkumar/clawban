//! The pull requests coordinators asked Clawban to watch.

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::coordinator::{CoordinatorThread, MissionMate};
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::events::Outcome;
use clawban_domain::pr::watch::{EXPIRY, PrWatch, PrWatchSnapshot};
use clawban_domain::pr::{PrChecks, PrDetails, PrReview, PrState};
use clawban_domain::time::{Span, Timestamp};

use super::{Crew, details, merged, waits_for_review};
use crate::command::CoordinatorCommand;
use crate::testing::{T0, pr};

fn watched_by(who: &str, pull: &PrDetails, since: Timestamp) -> PrWatch {
    PrWatch {
        url: pull.url.clone(),
        number: pull.number,
        thread_id: who.into(),
        since,
        why: None,
        last_reported: Some(PrWatchSnapshot::from(pull)),
        card_id: None,
    }
}

fn deliver(crew: &Crew) -> Vec<(String, String)> {
    crew.monitor.herald().deliver_watched();
    crew.hands.take_sent()
}

fn approved(checks: PrChecks) -> PrDetails {
    details(checks, PrReview::Approved)
}

// PRWatchTests

#[test]
fn a_captain_hears_when_its_pull_request_can_merge_and_when_it_did() {
    let crew = Crew::new(AgentStatus::Completed);
    let before = waits_for_review(PrChecks::Passing);
    crew.watches_pull(watched_by("captain", &before, T0));
    crew.eyes.knows(before);
    crew.github(approved(PrChecks::Passing));
    assert!(deliver(&crew).is_empty(), "it settles first");

    crew.wait(Span::seconds(100));
    crew.eyes.runs("captain", Some(LatestRun::Active));
    assert!(deliver(&crew).is_empty(), "the user talks with the captain");

    let over = LatestRun::Ended {
        at: Some(T0),
        cleanly: true,
    };
    crew.eyes.runs("captain", Some(over));
    let told = deliver(&crew);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].0, "captain");
    let words = "PR #42 \"Fix export\" (acme/trailhead): approved, ready to merge";
    assert!(told[0].1.contains(words), "{told:?}");
    let now = PrWatchSnapshot::from(&approved(PrChecks::Passing));
    assert_eq!(crew.watched()[0].last_reported, Some(now));
    assert!(deliver(&crew).is_empty(), "told once");

    crew.github(merged());
    let told = deliver(&crew);
    let words = "PR #42 \"Fix export\" (acme/trailhead): merged";
    assert!(told[0].1.contains(words), "a merge goes at once: {told:?}");
    assert!(crew.watched().is_empty());
}

#[test]
fn checks_that_flap_are_not_told() {
    let crew = Crew::new(AgentStatus::Completed);
    let pending = approved(PrChecks::Pending);
    crew.watches_pull(watched_by("minion", &pending, T0));
    crew.eyes.knows(pending.clone());
    crew.github(approved(PrChecks::Passing));
    crew.wait(Span::seconds(30));
    assert!(deliver(&crew).is_empty());
    crew.github(pending);
    crew.wait(Span::seconds(200));
    assert!(deliver(&crew).is_empty(), "back to what it was told last");
}

#[test]
fn watches_of_a_replaced_captain_and_old_ones_end() {
    let crew = Crew::new(AgentStatus::Completed);
    let open = waits_for_review(PrChecks::Passing);
    crew.watches_pull(watched_by("old-captain", &open, T0));
    let old = T0 - EXPIRY - Span::seconds(1);
    crew.watches_pull(watched_by("minion", &open, old));
    crew.eyes.knows(merged());
    assert!(deliver(&crew).is_empty() && crew.watched().is_empty());
}

#[test]
fn a_captain_that_watches_a_cards_pull_request_hears_of_it_once() {
    let crew = Crew::with_pull(false);
    let open = waits_for_review(PrChecks::Passing);
    crew.eyes.knows(open.clone());
    crew.github(approved(PrChecks::Passing));
    assert_eq!(crew.told().len(), 1);
    crew.watches_pull(watched_by("captain", &open, T0));
    crew.eyes.knows(open);
    crew.github(details(PrChecks::Passing, PrReview::ChangesRequested));
    assert!(crew.told().is_empty(), "its watch tells it");
}

// MissionMateRoutingTests

#[test]
fn a_mission_mates_watch_is_kept_and_told_to_it() {
    let crew = Crew::new(AgentStatus::Completed);
    let mission = crew.propose(crew.board, "Faster exports");
    let mate = MissionMate {
        thread: CoordinatorThread::new("mate", T0),
        settled: false,
    };
    crew.run(CoordinatorCommand::SetMissionMate {
        board: crew.board,
        mission,
        mate: Some(Box::new(mate)),
    });
    let before = waits_for_review(PrChecks::Passing);
    crew.watches_pull(watched_by("mate", &before, T0));
    crew.eyes.knows(before);
    crew.github(approved(PrChecks::Passing));
    assert!(deliver(&crew).is_empty());
    assert_eq!(crew.watched().len(), 1);
    crew.wait(Span::seconds(100));
    let told = deliver(&crew);
    assert_eq!((told.len(), told[0].0.as_str()), (1, "mate"));
    assert!(told[0].1.contains("approved, ready to merge"), "{told:?}");
    assert!(told[0].1.contains("tell them now"), "{told:?}");
}

// HandsOffLockTests

#[test]
fn a_hands_off_cards_watch_is_not_told_and_others_are() {
    let crew = Crew::with_pull(true);
    let mine = merged();
    let other = PrDetails {
        state: PrState::Merged,
        ..PrDetails::open(999, pr(999, PrState::Open).url, "Standalone")
    };
    crew.hands_off(true);
    for pull in [&mine, &other] {
        let watch = PrWatch {
            last_reported: None,
            ..watched_by("captain", pull, T0)
        };
        crew.watches_pull(watch);
        crew.eyes.knows(pull.clone());
    }
    let told = deliver(&crew);
    assert_eq!(told.len(), 1);
    assert!(!told[0].1.contains("#42") && told[0].1.contains("#999"));
    assert_eq!(crew.watched().len(), 1, "kept until the card is given back");
}

#[test]
fn hands_off_ends_only_that_cards_watches() {
    let crew = Crew::with_pull(true);
    let mine = PrWatch {
        card_id: Some(crew.card),
        ..watched_by("captain", &waits_for_review(PrChecks::Passing), T0)
    };
    let other = PrDetails::open(999, pr(999, PrState::Open).url, "Standalone");
    crew.watches_pull(mine);
    crew.watches_pull(watched_by("captain", &other, T0));
    crew.hands_off(true);
    let left: Vec<_> = crew.watched().iter().map(|w| w.number).collect();
    assert_eq!(left, [999]);
}

#[test]
fn a_watch_that_could_not_be_told_is_tried_again_after_a_while() {
    let crew = Crew::new(AgentStatus::Completed);
    let open = waits_for_review(PrChecks::Passing);
    crew.watches_pull(watched_by("minion", &open, T0));
    crew.eyes.knows(open);
    crew.github(merged());
    crew.fail(1);
    assert!(deliver(&crew).is_empty());
    assert!(deliver(&crew).is_empty(), "not right away");
    crew.wait(Span::minutes(2));
    assert_eq!(deliver(&crew).len(), 1);
    let outcomes: Vec<_> = crew.log().into_iter().map(|(_, outcome)| outcome).collect();
    assert_eq!(outcomes, [Outcome::Failed, Outcome::Delivered]);
}
