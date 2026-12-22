//! Nothing is remembered of cards, threads and folders that are gone.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::CardId;

use crate::automation::labels::{End, Job};
use crate::automation::settle::Attempts;
use crate::command::CardCommand;
use crate::monitor::fakes::{Watch, completed};
use crate::monitor::{Attempt, Desk, TIDY_EVERY};
use crate::testing::T0;

/// Something the desk remembers stays while its card is there, and goes with the card.
#[track_caller]
fn goes_with_the_card(watch: &Watch, card: CardId, known: impl Fn(&Watch) -> usize) {
    let round = || {
        watch.wait(TIDY_EVERY);
        watch.monitor.poll(true);
        known(watch)
    };
    assert_eq!(known(watch), 1, "it is known");
    assert_eq!(round(), 1, "its card is there");
    watch.run(CardCommand::Delete(card));
    assert_eq!(round(), 0, "its card is gone");
}

fn on_desk(count: impl Fn(&Desk) -> usize) -> impl Fn(&Watch) -> usize {
    move |watch| count(&watch.monitor.desk())
}

fn card(column: ColumnRole) -> (Watch, CardId) {
    let watch = Watch::new();
    let card = watch.with_card(column, completed("t-1"));
    (watch, card)
}

#[test]
fn how_a_threads_run_stood_goes_with_its_card() {
    let (watch, card) = card(ColumnRole::InProgress);
    watch.eyes.status("t-1", AgentStatus::Running);
    watch.eyes.run("t-1", 1);
    watch.monitor.poll(true);
    goes_with_the_card(&watch, card, on_desk(|desk| desk.runs.len()));
}

#[test]
fn when_a_card_was_looked_at_goes_with_it() {
    let (watch, card) = card(ColumnRole::Review);
    watch.monitor.poll(true);
    goes_with_the_card(&watch, card, |watch| watch.monitor.flights.cards().len());
}

#[test]
fn how_settling_went_goes_with_its_card() {
    let (watch, card) = card(ColumnRole::Done);
    let gave_up = Attempts::GaveUp;
    watch.monitor.desk().settling.insert(card, gave_up);
    goes_with_the_card(&watch, card, on_desk(|desk| desk.settling.len()));
}

#[test]
fn that_a_card_is_left_alone_goes_with_it() {
    let (watch, card) = card(ColumnRole::Done);
    watch.run(CardCommand::SetHandsOff(card, true));
    watch.monitor.settle_done();
    goes_with_the_card(&watch, card, on_desk(|desk| desk.left_alone.len()));
}

#[test]
fn when_a_thread_was_renamed_goes_with_its_card() {
    let (watch, card) = card(ColumnRole::Review);
    let failed = Attempt::At(T0);
    watch.monitor.desk().renamed.insert(card, failed);
    goes_with_the_card(&watch, card, on_desk(|desk| desk.renamed.len()));
}

#[test]
fn a_label_that_failed_goes_with_its_card_and_one_under_way_when_it_ends() {
    let (watch, card) = card(ColumnRole::Review);
    let job = |pull: &str| Job {
        card,
        pull: pull.to_owned(),
    };
    let (failed, under_way) = (job("failed"), job("under way"));
    {
        let labelling = &mut watch.monitor.desk().labelling;
        labelling.begin(vec![failed.clone(), under_way.clone()]);
        labelling.end(&failed, End::Failed(T0));
    }
    let known = || watch.monitor.desk().labelling.cards().count();
    watch.monitor.tidy();
    assert_eq!(known(), 2);
    watch.run(CardCommand::Delete(card));
    watch.wait(TIDY_EVERY);
    watch.monitor.tidy();
    assert_eq!(known(), 1);
    let labelling = |end| watch.monitor.desk().labelling.end(&under_way, end);
    labelling(End::Failed(T0));
    watch.wait(TIDY_EVERY);
    watch.monitor.tidy();
    assert_eq!(known(), 0);
}

#[test]
fn a_folder_is_known_until_it_may_be_searched_again() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    let known = || watch.monitor.desk().searched.len();
    watch.monitor.poll(true);
    assert_eq!(known(), 1);
    watch.run(CardCommand::Delete(card));
    watch.wait(TIDY_EVERY);
    watch.monitor.poll(true);
    assert_eq!(known(), 0);
}
