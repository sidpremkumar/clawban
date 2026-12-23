//! The line at the bottom of the sidebar, its list and the offer of Rex, on a Mac that isn't the demo's.

use std::sync::Arc;

use clawban_domain::agent_runtime::RuntimeRegistry;
use clawban_engine::command::{BoardCommand, SettingsCommand};
use clawban_engine::events::Change;
use clawban_engine::ports::fakes::{FakeLookups, FakeSecrets, HeldBack};
use clawban_integrations::http::status::{Level, Service};
use clawban_store::settings::RexSettings;
use rune::{Key, Mods};

use super::scenes;
use crate::shell::outside_tests::FakeRex;
use crate::shell::route::{About, ImportSource, Route};
use crate::shell::state::{AppState, Phase};
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at, on_a_pool};

fn level(rig: &Rig, service: Service) -> Level {
    let all = rig.app().integrations.iter();
    all.into_iter()
        .find(|s| s.service == service)
        .unwrap()
        .level
}

#[test]
fn the_line_follows_what_the_engine_says_without_asking_the_services() {
    let mut rig = Rig::new();
    rig.update(|app, _| scenes::all(app));
    assert_eq!(level(&rig, Service::T3), Level::Ok);
    assert_eq!(level(&rig, Service::Rex), Level::Failing);
    let board = rig.app().selected.unwrap();
    for change in [
        Change::SyncChanged,
        Change::HealthChanged,
        Change::BoardsChanged,
        Change::BoardChanged(board),
    ] {
        rig.update(|app, _| app.integrations.clear());
        rig.update(|app, tx| app.changed(&change, tx));
        assert_eq!(level(&rig, Service::Linear), Level::Ok, "{change:?}");
        assert_eq!(level(&rig, Service::Grafana), Level::Failing);
    }
}

#[test]
fn whoever_connects_t3_the_services_are_asked_again() {
    let mut rig = Rig::new();
    rig.update(|app, _| app.integrations.clear());
    rig.update(|app, tx| app.changed(&Change::T3ConnectionChanged, tx));
    assert_eq!(level(&rig, Service::T3), Level::Ok);
}

fn is_offer_open(app: &AppState) -> bool {
    let about = About::Import {
        source: ImportSource::Rex,
        board: app.selected,
        column: None,
    };
    app.sheet
        .as_ref()
        .is_some_and(|sheet| sheet.route == Route::Import && sheet.about == about)
}

#[test]
fn rex_is_offered_in_the_sidebar_and_on_the_first_board() {
    for offer in ["rex-offer", "enable-rex"] {
        let mut rig = Rig::new();
        rig.update(|app, _| scenes::rex_offer(app));
        rig.click(offer);
        assert!(is_offer_open(rig.app()), "{offer}");
        assert!(rig.says("Use Rex Runtime"), "{offer}");
    }
}

#[test]
fn the_boards_offer_can_be_dismissed_and_the_sidebars_stays() {
    let mut rig = Rig::new();
    let has = |rig: &Rig, key: &str| rig.rt.find(key).is_some();
    assert!(!has(&rig, "enable-rex") && !has(&rig, "rex-offer"));
    rig.update(|app, _| scenes::rex_offer(app));
    rig.click("dismiss-rex-offer");
    assert!(!has(&rig, "enable-rex"));
    assert!(has(&rig, "rex-offer"));
    rig.update(|_, tx| tx.focus("rex-offer", true));
    rig.key(Key::Enter, Mods::default());
    assert!(is_offer_open(rig.app()), "from the keyboard too");
}

#[test]
fn without_a_board_rex_is_offered_first() {
    let mut rig = Rig::new();
    rig.update(|app, tx| {
        scenes::rex_offer(app);
        let boards: Vec<_> = app.view().unwrap().boards().iter().map(|b| b.id).collect();
        for board in boards {
            app.apply(BoardCommand::Delete(board), tx).unwrap();
        }
    });
    assert!(rig.says("Use Rex Runtime…"));
    rig.click("use-rex");
    assert!(is_offer_open(rig.app()));
}

/// The demo's boards on a Mac that has Rex, whose services were asked once.
fn on_a_mac() -> (Rig, Arc<HeldBack>, Arc<FakeLookups>, Arc<FakeSecrets>) {
    let folder = tempfile::tempdir().unwrap();
    let mut place = Place::demo(folder.path()).unwrap();
    let PortsFor::Demo(fakes) = &mut place.ports else {
        panic!("the demo has fakes");
    };
    fakes.runtimes = RuntimeRegistry::default();
    fakes.runtimes.register(Arc::new(FakeRex::default()));
    let (lookups, secrets) = (fakes.lookups.clone(), fakes.secrets.clone());
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), folder);
    rig.update(|app, tx| {
        let rex = RexSettings {
            enabled: true,
            ..app.settings().rex.clone()
        };
        app.apply(SettingsCommand::Rex(Box::new(rex)), tx).unwrap();
        app.place.ports = PortsFor::ThisMac;
    });
    let held = rig.hold_back();
    (rig, held, lookups, secrets)
}

/// Asks the services, as every few minutes.
fn look(rig: &mut Rig, held: &HeldBack) {
    rig.update(|app, _| app.refresh_integrations());
    on_a_pool(|| assert_eq!(held.catch_up(), 1, "it looks"));
    rig.frames();
}

#[test]
fn a_look_that_panics_is_over_and_a_later_one_finds_everything() {
    // Once while the disk is read, and once while the services are asked.
    for is_on_disk in [true, false] {
        let (mut rig, held, lookups, secrets) = on_a_mac();
        look(&mut rig, &held);
        assert_eq!(level(&rig, Service::Rex), Level::Ok);
        if is_on_disk {
            secrets.bug.plant("read");
        } else {
            lookups.bug.plant("rex_panes");
        }
        look(&mut rig, &held);
        assert!(!rig.app().looked.is_looking);
        assert_eq!(level(&rig, Service::Rex), Level::Ok, "as before");

        look(&mut rig, &held);
        assert!(!rig.app().looked.is_looking);
        assert_eq!(level(&rig, Service::Rex), Level::Ok);
    }
}

#[test]
fn a_look_asked_for_during_one_that_panics_is_made() {
    let (mut rig, held, lookups, _) = on_a_mac();
    lookups.bug.plant("rex_panes");
    rig.update(|app, _| {
        app.refresh_integrations();
        app.refresh_integrations();
    });
    on_a_pool(|| assert_eq!(held.catch_up(), 1));
    rig.frames();
    assert_eq!(held.catch_up(), 1, "the one that waited");
    rig.frames();
    assert!(!rig.app().looked.is_looking);
    assert_eq!(level(&rig, Service::Rex), Level::Ok);
}
