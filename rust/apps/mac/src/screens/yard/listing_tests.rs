//! The yard's left column: how often it is listed, and that it follows the board.

use clawban_domain::board::Board;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::CardId;
use clawban_engine::command::{BoardCommand, CardCommand, CardField};

use super::{Yard, scenes};
use crate::testing::Rig;

fn open() -> Rig {
    let mut rig = Rig::new();
    rig.update(|app, _| {
        scenes::open(app, "Trailhead").unwrap();
    });
    rig.frames();
    rig
}

/// How often what is next, and the rows, were made while `act` ran and in the redraws after it.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> [u64; 2] {
    let so_far = |rig: &Rig| rig.app().screens.get::<Yard>().unwrap().lists.counts();
    let before = so_far(rig);
    act(rig);
    rig.redraw();
    let now = so_far(rig);
    std::array::from_fn(|at| now[at] - before[at])
}

/// The rows of the column, top to bottom.
fn listed(rig: &Rig) -> Vec<String> {
    let elements = rig.rt.elements();
    let rows = elements.iter().filter(|e| {
        let key = e.key.as_deref().unwrap_or_default();
        key.starts_with("yard-") && e.role == "button"
    });
    rows.filter_map(|e| e.accessible_name.clone()).collect()
}

fn says(rig: &Rig, start: &str) -> Option<String> {
    listed(rig).into_iter().find(|row| row.starts_with(start))
}

fn card(rig: &Rig, start: &str) -> CardId {
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(rig.app().selected.unwrap());
    cards.find(|card| card.title.starts_with(start)).unwrap().id
}

fn set(rig: &mut Rig, card: CardId, agent: Option<CardAgent>) {
    rig.update(|app, tx| {
        let agent = CardCommand::SetAgent(card, agent.map(Box::new));
        app.apply(agent, tx).unwrap();
    });
}

#[test]
fn a_redraw_lists_nothing_again() {
    let mut rig = open();
    assert_eq!(redone(&mut rig, |_| {}), [0; 2], "drawn again");
    let id = card(&rig, "Save trails");
    let rename = |rig: &mut Rig| {
        let title = CardField::Title("Zeppelin".to_owned());
        rig.update(|app, tx| {
            app.apply(CardCommand::Edit(id, vec![title]), tx).unwrap();
        });
    };
    assert_eq!(redone(&mut rig, rename), [1; 2], "a card");
    assert!(says(&rig, "Zeppelin").is_some());
}

#[test]
fn an_agent_is_listed_while_it_has_something_to_say() {
    let mut rig = open();
    let id = card(&rig, "Offline mode for saved trails");
    let now = rig.app().now();
    let failed = CardAgent {
        link: Some("https://app.t3.codes/threads/new".to_owned()),
        ..CardAgent::new("new", AgentStatus::Failed, now)
    };
    let before = says(&rig, "Failed, ");
    set(&mut rig, id, Some(failed));
    assert_ne!(says(&rig, "Failed, "), before);
    assert!(says(&rig, "Offline mode for saved trails").is_some());
    set(&mut rig, id, None);
    assert_eq!(says(&rig, "Failed, "), before);
    assert!(says(&rig, "Offline mode for saved trails").is_none());
}

/// The one column shows one board, then another.
#[test]
fn another_board_has_its_own_rows() {
    let mut rig = open();
    let missions = |rig: &Rig| says(rig, "Offline mode, ");
    assert!(missions(&rig).is_some());
    let trailhead = rig.app().selected.unwrap();
    let is_other = |b: &&Board| b.id != trailhead && !b.is_completed();
    let view = rig.app().view().unwrap();
    let name = view
        .boards()
        .into_iter()
        .find(is_other)
        .unwrap()
        .name
        .clone();
    rig.update(|app, _| {
        scenes::open(app, &name).unwrap();
    });
    rig.frames();
    assert!(missions(&rig).is_none(), "{:?}", listed(&rig));
    rig.update(|app, tx| {
        app.apply(BoardCommand::Rename(trailhead, "Trails".to_owned()), tx)
            .unwrap();
        scenes::open(app, "Trails").unwrap();
    });
    rig.frames();
    assert!(missions(&rig).is_some());
}
