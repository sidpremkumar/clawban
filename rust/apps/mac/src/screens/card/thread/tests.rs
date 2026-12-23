use clawban_domain::card::Card;
use clawban_domain::ids::{CardId, ThreadId};
use clawban_engine::command::CardCommand;
use clawban_engine::query::scans;
use clawban_kit::ui::DryRunNotice;
use rune::Key;

use super::scenes::PAST;
use super::state;
use crate::screens::bridge::tests::settle;
use crate::screens::card::hands::live_rig;
use crate::screens::card::scenes::{open, with_past};
use crate::screens::settings::testing::{NONE, check_keyboard, golden, rig_at, scenes_of};
use crate::shell::command::Command;
use crate::testing::Rig;

const RUNNING: &str = "Weather forecast for the trip dates";

fn show(rig: &mut Rig) -> CardId {
    rig.update(|app, _| {
        let card = open(app, RUNNING).unwrap();
        with_past(app, card, &PAST);
    });
    let card = rig.app().card.unwrap();
    rig.run(Command::SwitchCardThread(card));
    card
}

fn card(rig: &Rig, id: CardId) -> Card {
    rig.app().view().unwrap().card(id).unwrap().clone()
}

fn thread(rig: &Rig, id: CardId) -> ThreadId {
    card(rig, id).agent.unwrap().thread_id
}

/// The first thread is lit, the arrow keys move from it, and Return switches.
#[test]
fn a_card_follows_the_thread_that_is_picked_from_the_keyboard() {
    let (mut rig, _) = live_rig();
    let id = show(&mut rig);
    let old = thread(&rig, id);
    rig.key(Key::Down, NONE);
    let lit = rig.app().screens.get::<super::State>().unwrap();
    let lit = lit.picked.clone().unwrap();
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    assert_eq!(thread(&rig, id), lit);
    let kept = card(&rig, id).past_thread_ids;
    assert!(kept.contains(&old), "{kept:?}");
}

#[test]
fn a_dry_run_says_which_thread_it_would_have_switched_to() {
    let mut rig = Rig::new();
    let id = show(&mut rig);
    let old = thread(&rig, id);
    rig.click("switch-thread");
    settle(&mut rig);
    assert!(rig.says(DryRunNotice::TITLE));
    assert_eq!(thread(&rig, id), old);
}

#[test]
fn a_click_lights_a_thread_and_a_double_click_switches() {
    let mut rig = Rig::new();
    show(&mut rig);
    rig.click("switch-to-demo-import-3");
    assert!(rig.app().sheet.is_some());
    let lit = rig.app().screens.get::<super::State>().unwrap();
    assert_eq!(lit.picked.as_ref().unwrap().as_str(), "demo-import-3");
    rig.click("switch-to-demo-import-3");
    assert!(rig.app().sheet.is_none());
}

#[test]
fn a_switch_under_way_is_not_started_twice() {
    let mut rig = rig_at("card/thread/switching");
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_some());
    rig.update(|app, _| assert!(state(app).is_switching));
}

#[test]
fn every_state_works_from_the_keyboard() {
    for name in scenes_of("card/thread") {
        let scene = format!("card/thread/{name}");
        check_keyboard(&mut rig_at(&scene), "card-thread", &scene);
    }
}

#[test]
fn every_state_looks_as_it_did() {
    for name in scenes_of("card/thread") {
        golden("card/thread", name);
    }
}

#[test]
fn a_redraw_or_an_arrow_key_looks_for_no_thread_again() {
    let mut rig = Rig::new();
    let id = show(&mut rig);
    let was = scans::so_far().workspace;
    let made = |rig: &Rig| {
        rig.app()
            .screens
            .get::<super::State>()
            .unwrap()
            .rows
            .count()
    };
    let before = made(&rig);
    rig.key(Key::Down, NONE);
    rig.redraw();
    assert_eq!(
        (scans::so_far().workspace - was, made(&rig) - before),
        (0, 0)
    );

    // Another card takes one of them.
    let rows = |rig: &Rig| super::shown(rig.app()).unwrap().0.share();
    let first = rows(&rig)[0].clone();
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(rig.app().selected.unwrap());
    let other = cards.find(|card| card.id != id && card.agent.is_none());
    let (other, now) = (other.unwrap().id, rig.app().now());
    rig.update(|app, tx| {
        let agent = Some(Box::new(first.agent(now)));
        app.apply(CardCommand::SetAgent(other, agent), tx).unwrap();
    });
    assert!(rows(&rig).iter().all(|row| row.id != first.id));
}
