use clawban_domain::card::Card;
use clawban_domain::ids::CardId;
use clawban_engine::command::{CardCommand, CardField};
use rune::Key;

use super::scenes::{synced_card, syncing_board};
use crate::screens::card::scenes::open;
use crate::screens::settings::testing::{NONE, check_keyboard, golden, rig_at, scenes_of, type_in};
use crate::shell::command::Command;
use crate::testing::Rig;

const CARD: &str = "Fix the leaky kitchen tap";
const TICKET: &str = "Download maps for a region";

fn show(rig: &mut Rig) -> CardId {
    rig.update(|app, _| {
        open(app, CARD).unwrap();
    });
    let card = rig.app().card.unwrap();
    rig.run(Command::LinkLinearIssue(card));
    card
}

fn card(rig: &Rig, id: CardId) -> Card {
    rig.app().view().unwrap().card(id).unwrap().clone()
}

fn ticket_of(rig: &Rig, id: CardId) -> Option<String> {
    card(rig, id).linear_issue().map(|l| l.identifier.clone())
}

#[test]
fn a_ticket_is_looked_up_and_linked_with_return() {
    let mut rig = Rig::new();
    let id = show(&mut rig);
    rig.update(move |app, tx| {
        let notes = CardField::Notes("Mine".to_owned());
        app.apply(CardCommand::Edit(id, vec![notes]), tx);
    });
    type_in(&mut rig, "trl-41");
    assert!(rig.says("Press Return to look up TRL-41."));
    rig.key(Key::Enter, NONE);
    assert!(rig.says("Link TRL-41"));
    assert_eq!(ticket_of(&rig, id), None, "it is confirmed first");
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    assert_eq!(ticket_of(&rig, id).as_deref(), Some("TRL-41"));
    let card = card(&rig, id);
    assert_eq!((card.title.as_str(), card.notes.as_str()), (TICKET, "Mine"));
}

#[test]
fn a_ticket_found_by_its_title_can_leave_the_cards_title_alone() {
    let mut rig = Rig::new();
    let id = show(&mut rig);
    type_in(&mut rig, "region");
    rig.click("hit-TRL-41");
    rig.click("use-ticket-title");
    rig.click("link-ticket");
    assert_eq!(ticket_of(&rig, id).as_deref(), Some("TRL-41"));
    assert_eq!(card(&rig, id).title, CARD);
}

#[test]
fn a_found_ticket_is_picked_and_linked_from_the_keyboard() {
    let mut rig = Rig::new();
    let id = show(&mut rig);
    type_in(&mut rig, "map");
    rig.key(Key::Tab, NONE);
    rig.key(Key::Tab, NONE);
    rig.key(Key::Enter, NONE);
    assert!(rig.says("Link TRL-42"), "the second one was picked");
    rig.key(Key::Enter, NONE);
    assert_eq!(ticket_of(&rig, id).as_deref(), Some("TRL-42"));
}

#[test]
fn the_card_can_move_to_the_board_that_syncs_the_ticket() {
    let mut rig = Rig::new();
    rig.update(|app, _| syncing_board(app));
    let id = show(&mut rig);
    let trailhead = rig.board("Trailhead");
    type_in(&mut rig, "TRL-41");
    rig.key(Key::Enter, NONE);
    assert!(rig.says("Move and Link TRL-41"));
    // And it need not.
    rig.click("move-to-board");
    assert!(rig.says("Link TRL-41"));
    rig.click("move-to-board");
    rig.click("link-ticket");
    assert_eq!(card(&rig, id).board_id, trailhead);
    let app = rig.app();
    assert_eq!((app.selected, app.card), (Some(trailhead), Some(id)));
}

#[test]
fn a_ticket_that_syncs_on_another_card_is_only_a_reference() {
    let mut rig = Rig::new();
    rig.update(|app, _| {
        syncing_board(app);
        synced_card(app);
    });
    let id = show(&mut rig);
    let home = card(&rig, id).board_id;
    type_in(&mut rig, "TRL-41");
    rig.key(Key::Enter, NONE);
    let why = format!(
        "TRL-41 already syncs on “Trailhead” (card “{TICKET}”), so this card can only keep it for reference."
    );
    assert!(rig.says(&why));
    rig.click("link-ticket");
    assert_eq!(card(&rig, id).board_id, home);
    assert_eq!(ticket_of(&rig, id).as_deref(), Some("TRL-41"));
}

#[test]
fn a_ticket_linear_does_not_have_says_so_and_another_can_be_tried() {
    let mut rig = Rig::new();
    show(&mut rig);
    type_in(&mut rig, "TRL-999");
    rig.key(Key::Enter, NONE);
    let state = rig.app().screens.get::<super::State>().unwrap();
    assert!(state.error.as_ref().unwrap().contains("TRL-999"));
    for _ in 0..3 {
        rig.key(Key::Backspace, NONE);
    }
    type_in(&mut rig, "42");
    rig.key(Key::Enter, NONE);
    assert!(rig.says("Link TRL-42"));
    rig.click("another-ticket");
    assert!(rig.says("Press Return to look up TRL-42."));
}

#[test]
fn every_state_works_from_the_keyboard() {
    for name in scenes_of("card/ticket") {
        let scene = format!("card/ticket/{name}");
        check_keyboard(&mut rig_at(&scene), "card-ticket", &scene);
    }
}

#[test]
fn every_state_looks_as_it_did() {
    for name in scenes_of("card/ticket") {
        golden("card/ticket", name);
    }
}
