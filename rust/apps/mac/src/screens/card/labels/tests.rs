use clawban_domain::board::workspace::{T3Project, T3Workspace};
use clawban_domain::card::Card;
use clawban_domain::ids::CardId;
use clawban_engine::command::{CardCommand, CardField};
use clawban_kit::ui::DryRunNotice;
use rune::Key;

use crate::screens::bridge::outside::rig as dry_rig;
use crate::screens::bridge::tests::settle;
use crate::screens::card::hands::on_this_mac;
use crate::screens::card::scenes::open;
use crate::screens::settings::testing::{NONE, check_keyboard, golden, rig_at, scenes_of, type_in};
use crate::shell::command::Command;
use crate::testing::Rig;

const RUNNING: &str = "Weather forecast for the trip dates";
const WAITING: &str = "Ask before deleting a trip";

fn show(rig: &mut Rig, title: &'static str) -> CardId {
    rig.update(move |app, _| {
        open(app, title).unwrap();
    });
    let card = rig.app().card.unwrap();
    rig.run(Command::EditCardLabels(card));
    card
}

fn card(rig: &Rig, id: CardId) -> Card {
    rig.app().view().unwrap().card(id).unwrap().clone()
}

fn is_off(rig: &Rig, key: &str) -> bool {
    let elements = rig.rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no {key}")).disabled
}

#[test]
fn a_cards_own_labels_replace_the_boards_until_they_are_taken_back() {
    let mut rig = Rig::new();
    let id = show(&mut rig, RUNNING);
    assert!(is_off(&rig, "save-labels"), "nothing changed yet");
    rig.click("add-label");
    settle(&mut rig);
    rig.click("pick-maps");
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    assert!(rig.app().sheet.is_some(), "Escape closed the list alone");
    rig.click("save-labels");
    assert!(rig.app().sheet.is_none());
    let own = card(&rig, id).pr_label_override.unwrap();
    assert!(own.contains(&"maps".to_owned()), "{own:?}");

    rig.run(Command::EditCardLabels(id));
    rig.click("use-board-labels");
    rig.click("save-labels");
    assert_eq!(card(&rig, id).pr_label_override, None);
}

#[test]
fn saving_in_a_dry_run_says_which_labels_github_would_have_got() {
    let mut rig = dry_rig();
    show(&mut rig, WAITING);
    rig.click("add-label");
    settle(&mut rig);
    rig.click("pick-maps");
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    rig.click("save-labels");
    settle(&mut rig);
    assert!(rig.says(DryRunNotice::TITLE));
}

/// Without `gh` there is no list, and the names are typed.
#[test]
fn the_names_are_typed_when_gh_is_signed_out() {
    let mut rig = rig_at("card/labels/signed-out");
    let id = rig.app().card.unwrap();
    rig.click("card-label-names");
    rig.key(Key::End, NONE);
    type_in(&mut rig, ", needs maps");
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    let own = card(&rig, id).pr_label_override.unwrap();
    assert!(own.contains(&"needs maps".to_owned()), "{own:?}");
}

#[test]
fn labels_that_could_not_be_read_are_asked_for_again() {
    let mut rig = rig_at("card/labels/failed");
    assert!(rig.says("Retry"));
    rig.click("retry-labels");
    let found = &rig.app().screens.get::<super::State>().unwrap().found;
    assert!(matches!(found, Some(Ok(_))), "{found:?}");
    settle(&mut rig);
    assert!(!rig.says("Retry"));
    assert!(rig.says("Add label"));
}

#[test]
fn every_state_works_from_the_keyboard() {
    for name in scenes_of("card/labels") {
        let scene = format!("card/labels/{name}");
        check_keyboard(&mut rig_at(&scene), "card-labels", &scene);
    }
}

#[test]
fn every_state_looks_as_it_did() {
    for name in scenes_of("card/labels") {
        golden("card/labels", name);
    }
}

/// T3 may name a project's folder from the user's own.
#[test]
fn a_project_in_the_users_own_folder_has_its_labels_read() {
    let mut rig = Rig::new();
    on_this_mac(&mut rig);
    rig.update(|app, tx| {
        let id = open(app, WAITING).unwrap();
        let project = T3Project {
            id: "demo".into(),
            title: "trailhead".to_owned(),
            workspace_root: "~/code/trailhead".to_owned(),
        };
        let project = CardField::T3(Some(T3Workspace::for_project(&project, None, None)));
        app.apply(CardCommand::Edit(id, vec![project]), tx);
        app.run(Command::EditCardLabels(id), tx);
    });
    settle(&mut rig);
    let found = &rig.app().screens.get::<super::State>().unwrap().found;
    let names = found.as_ref().unwrap().as_ref().unwrap().iter();
    assert_eq!(names.map(|l| &*l.name).collect::<Vec<_>>(), ["bug", "maps"]);
}
