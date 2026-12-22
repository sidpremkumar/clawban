//! The line at the bottom of the sidebar, its list and the offer of Rex, on a Mac that isn't the demo's.

use clawban_engine::command::BoardCommand;
use clawban_engine::events::Change;
use clawban_integrations::http::status::{Level, Service};
use rune::{Key, Mods};

use super::scenes;
use crate::shell::route::{About, ImportSource, Route};
use crate::shell::state::AppState;
use crate::testing::Rig;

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
