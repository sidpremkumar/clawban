//! What goes on and what rests while nobody can see the window. Time is the window's own, which only a test moves.

use std::sync::{Arc, Mutex};

use clawban_domain::card::agent::CardAgent;
use clawban_domain::time::Span;
use clawban_engine::ports::fakes::{Doing, Quiet};
use rune::WindowEvent;

use crate::app;
use crate::shell::state::Phase;
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

fn tell(rig: &mut Rig, event: WindowEvent) {
    rig.update(move |app, tx| {
        app::window_events(app, &event, tx);
    });
}

#[test]
fn a_covered_window_is_hidden_until_it_shows_or_is_in_front() {
    let mut rig = Rig::new();
    assert!(rig.app().is_visible);
    tell(&mut rig, WindowEvent::Focused(false));
    assert!(rig.app().is_visible, "beside another app's");
    for shows in [WindowEvent::Occluded(false), WindowEvent::Focused(true)] {
        tell(&mut rig, WindowEvent::Occluded(true));
        assert!(!rig.app().is_visible);
        tell(&mut rig, shows);
        assert!(rig.app().is_visible);
    }
}

#[test]
fn an_hour_hidden_asks_no_service_and_showing_asks_them_once() {
    let mut rig = Rig::new();
    let looks = |rig: &Rig| rig.app().looked.looks;
    let before = looks(&rig);
    tell(&mut rig, WindowEvent::Occluded(true));
    // What the timer does every five minutes.
    for _ in 0..12 {
        rig.update(|app, _| app.refresh_integrations());
    }
    assert_eq!(looks(&rig), before);
    tell(&mut rig, WindowEvent::Occluded(false));
    assert_eq!(looks(&rig), before + 1);

    // Nothing was due in between.
    tell(&mut rig, WindowEvent::Occluded(true));
    tell(&mut rig, WindowEvent::Occluded(false));
    assert_eq!(looks(&rig), before + 1);
    rig.update(|app, _| app.refresh_integrations());
    assert_eq!(looks(&rig), before + 2);
}

#[test]
fn a_hidden_window_still_has_its_agents_watched_and_the_user_notified() {
    let agents = Arc::new(Mutex::new(Some(Doing::Working)));
    let quiet = Quiet {
        agents: agents.clone(),
        ..Quiet::default()
    };
    let folder = tempfile::tempdir().unwrap();
    let mut place = Place::demo(folder.path()).unwrap();
    if let PortsFor::Demo(fakes) = &mut place.ports {
        fakes.outside = Some(Arc::new(quiet));
    }
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), folder);
    tell(&mut rig, WindowEvent::Occluded(true));

    let engine = rig.app().engine().unwrap();
    let desk = engine.services().unwrap();
    assert!(!desk.gauge.is_shown(), "only the panels show it");
    let live = engine.view();
    let mut live = live.cards_with_agents();
    let live = live.find(|card| card.agent.as_ref().is_some_and(CardAgent::is_live));
    // The first look says how things are, and what differs in a later one is news.
    desk.monitor.refresh(live.unwrap().id);
    *agents.lock().unwrap() = Some(Doing::Asking("Which map tiles?".to_owned()));
    let is_told = |rig: &Rig| {
        let posted = rig.fakes().notifier.posted();
        posted
            .iter()
            .any(|note| note.body.contains("Which map tiles?"))
    };
    // The services' own round may be under way, which this one then leaves the agents to.
    while !is_told(&rig) {
        rig.fakes().clock.advance(Span::hours(1));
        desk.monitor.poll(false);
    }
    assert!(!rig.app().is_visible);
    tell(&mut rig, WindowEvent::Occluded(false));
    assert!(desk.gauge.is_shown());
}
