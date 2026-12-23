//! The cards behind a count: what their popover shows, and how often that is made.

use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::Captain;
use clawban_domain::ids::CardId;
use clawban_domain::time::Span;
use clawban_engine::command::{CardCommand, CardField, CoordinatorCommand};
use rune::{Key, Mods};

use super::tests::trailhead;
use crate::screens::bridge::tests::settle;
use crate::shell::command::{Command, ZoomStep};
use crate::testing::Rig;

/// The lines while it shows the open cards: eleven in four columns.
const LINES: usize = 15;

fn open() -> Rig {
    let (mut rig, _) = trailhead();
    rig.click("next-open");
    rig
}

/// What the popover lists, top to bottom: the columns and their cards.
fn listed(rig: &mut Rig) -> Vec<String> {
    settle(rig);
    let elements = rig.rt.elements();
    let of = elements.iter().filter(|e| {
        let is_line = e.role == "option" || e.role == "heading";
        is_line && e.path.contains("board-list")
    });
    of.filter_map(|e| e.accessible_name.clone()).collect()
}

fn card(rig: &Rig, fits: impl Fn(&Card) -> bool) -> CardId {
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(rig.app().selected.unwrap());
    cards.find(|card| fits(card)).unwrap().id
}

/// What was made again while `act` ran and in the redraws after it: what is known of the board and what the filter keeps,
/// and how many lines.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> ([u64; 2], usize) {
    let so_far = |rig: &Rig| {
        let lists = &rig.app().board_screen().unwrap().refs;
        (lists.counts(), lists.built.get())
    };
    let (lists, built) = so_far(rig);
    act(rig);
    rig.redraw();
    let now = so_far(rig);
    let made = std::array::from_fn(|at| now.0[at] - lists[at]);
    (made, now.1 - built)
}

#[test]
fn the_cards_are_these_in_this_order() {
    let mut rig = open();
    assert_eq!(
        listed(&mut rig),
        [
            "Backlog",
            "Share a trip by read-only link",
            "Offline mode for saved trails",
            "Write the setup guide",
            "To Do",
            "Trip planner: dates, group and route",
            "Packing checklist per trip",
            "In Progress",
            "Weather forecast for the trip dates, Running",
            "Ask before deleting a trip, Needs a secret from you",
            "In Review",
            "Trail page with an elevation chart, PR open",
            "Save trails to a wishlist, Agent failed",
            "Trail search with filters and saved queries, Loop paused · 3x CI",
            "Export button on the trail page, PR open",
        ]
    );
    rig.click("tab-Working");
    let working = ["Weather forecast for the trip dates, In Progress · Running"];
    assert_eq!(listed(&mut rig), working);
    rig.click("tab-Done");
    assert_eq!(
        listed(&mut rig),
        [
            "Done",
            "Sign in with email links, PR merged",
            "Fix map tiles flickering on zoom, PR merged",
            "GPX writer for a trail, PR merged",
        ]
    );
}

#[test]
fn a_redraw_lists_no_cards_again() {
    let mut rig = open();
    settle(&mut rig);
    assert_eq!(redone(&mut rig, |_| {}), ([0; 2], 0), "drawn again");
    let down = |rig: &mut Rig| rig.key(Key::Down, Mods::default());
    assert_eq!(redone(&mut rig, down), ([0; 2], 2), "the row left and next");
    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(redone(&mut rig, zoom), ([0; 2], LINES), "another look");
    let done = |rig: &mut Rig| rig.click("tab-Done");
    assert_eq!(redone(&mut rig, done), ([0, 1], 4), "a filter");
}

#[test]
fn the_popover_shows_what_changed_behind_it() {
    let mut rig = open();
    let id = card(&rig, |card| card.title.starts_with("Offline"));
    let rename = |rig: &mut Rig| {
        let title = CardField::Title("Zeppelin".to_owned());
        rig.update(|app, tx| {
            app.apply(CardCommand::Edit(id, vec![title]), tx).unwrap();
        });
    };
    assert_eq!(redone(&mut rig, rename), ([1, 1], LINES), "a card");
    assert!(listed(&mut rig).contains(&"Zeppelin".to_owned()));

    let start = |rig: &mut Rig| {
        rig.update(|app, _| app.agents_mut().unwrap().starting.push(id));
    };
    assert_eq!(redone(&mut rig, start), ([1, 1], LINES), "an agent starts");
    assert!(listed(&mut rig).contains(&"Zeppelin, Starting…".to_owned()));
}

/// Work a captain has had for days is the user's again, with nothing written.
#[test]
fn time_alone_makes_a_row_again() {
    let mut rig = open();
    let id = card(&rig, |card| card.title.starts_with("Offline"));
    rig.update(|app, tx| {
        let board = app.selected.unwrap();
        let captain = Some(Box::new(Captain::new("demo-captain", app.now())));
        let seat = CoordinatorCommand::SetCaptain(board, captain);
        app.apply(seat, tx).unwrap();
        let mut agent = CardAgent::new("done", AgentStatus::Completed, app.now());
        agent.last_finished_at = Some(app.now());
        let agent = CardCommand::SetAgent(id, Some(Box::new(agent)));
        app.apply(agent, tx).unwrap();
    });
    let said = |rig: &mut Rig| {
        let all = listed(rig);
        all.into_iter().find(|name| name.starts_with("Offline"))
    };
    let name = "Offline mode for saved trails";
    assert_eq!(said(&mut rig).unwrap(), format!("{name}, Finished"));
    let days = |rig: &mut Rig| rig.fakes().clock.advance(Span::hours(24 * 4));
    assert_eq!(redone(&mut rig, days), ([0; 2], 1), "that row alone");
    let turn = format!("{name}, Agent finished, your turn");
    assert_eq!(said(&mut rig).unwrap(), turn);
}
