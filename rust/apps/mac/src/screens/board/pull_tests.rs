//! The board's pull requests: what their button and their popover show, and how often that is made.

use clawban_domain::ids::CardId;
use clawban_domain::pr::PrDetails;
use clawban_engine::command::{CardCommand, CardField};
use rune::{Key, Mods};

use super::tests::trailhead;
use crate::screens::bridge::tests::settle;
use crate::shell::command::{Command, ZoomStep};
use crate::testing::Rig;

/// The lines of the popover while it shows the open ones: seven pull requests of four cards.
const LINES: usize = 11;

/// What the popover lists, top to bottom: the cards and their pull requests.
fn listed(rig: &mut Rig) -> Vec<String> {
    settle(rig);
    let elements = rig.rt.elements();
    let of = elements.iter().filter(|e| {
        let key = e.key.as_deref().unwrap_or_default();
        e.role == "option" || key.starts_with("prs-card-") || key.starts_with("prs-settle-")
    });
    of.filter_map(|e| e.accessible_name.clone()).collect()
}

fn button(rig: &Rig) -> String {
    let elements = rig.rt.elements();
    let mut keyed = elements.iter();
    let button = keyed.find(|e| e.key.as_deref() == Some("board-prs"));
    button.unwrap().accessible_name.clone().unwrap()
}

fn card(rig: &Rig, title: &str) -> CardId {
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(rig.app().selected.unwrap());
    cards.find(|card| card.title.starts_with(title)).unwrap().id
}

fn change(rig: &mut Rig, command: CardCommand) {
    rig.update(|app, tx| {
        app.apply(command, tx).unwrap();
    });
}

#[test]
fn the_boards_pull_requests_are_these_in_this_order() {
    let (mut rig, _) = trailhead();
    assert_eq!(button(&rig), "Pull requests: 7 open pull requests");
    rig.click("board-prs");
    let open = [
        "Select this card: Export button on the trail page",
        "Settle",
        "Pull request #42, demo/trailhead",
        "Select this card: Ask before deleting a trip",
        "Settle",
        "Pull request #38, demo/trailhead",
        "Pull request #37, demo/trailhead",
        "Select this card: Trail search with filters and saved queries",
        "Settle",
        "Pull request #36, demo/trailhead",
        "Pull request #35, demo/trailhead",
        "Pull request #34, demo/trailhead",
        "Select this card: Trail page with an elevation chart",
        "Settle",
        "Pull request #31, demo/trailhead",
    ];
    assert_eq!(listed(&mut rig), open);
    rig.click("tab-All");
    let mut all = open.to_vec();
    all.insert(12, "Pull request #32, demo/trailhead");
    all.extend([
        "Select this card: GPX writer for a trail",
        "Settle",
        "Pull request #41, demo/trailhead",
        "Select this card: Fix map tiles flickering on zoom",
        "Settle",
        "Pull request #27, demo/trailhead",
        "Select this card: Sign in with email links",
        "Settle",
        "Pull request #25, demo/trailhead",
    ]);
    assert_eq!(listed(&mut rig), all);
}

/// What was made again while `act` ran and in the redraws after it: the board's list and what the filter keeps, and how
/// many lines.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> ([u64; 2], usize) {
    let so_far = |rig: &Rig| {
        let lists = &rig.app().board_screen().unwrap().pulls;
        (lists.counts(), lists.built.get())
    };
    let (lists, built) = so_far(rig);
    act(rig);
    for _ in 0..10 {
        rig.rt.invalidate();
        rig.rt.frame(1.0 / 60.0);
    }
    let now = so_far(rig);
    let made = std::array::from_fn(|at| now.0[at] - lists[at]);
    (made, now.1 - built)
}

#[test]
fn a_redraw_lists_no_pull_requests_again() {
    let (mut rig, _) = trailhead();
    let lists = &rig.app().board_screen().unwrap().pulls;
    assert_eq!(lists.counts()[1], 0, "the button needs no groups");
    assert_eq!(redone(&mut rig, |_| {}), ([0; 2], 0), "the button again");

    let open = |rig: &mut Rig| rig.click("board-prs");
    assert_eq!(redone(&mut rig, open), ([0, 1], LINES), "it opens");
    assert_eq!(redone(&mut rig, |_| {}), ([0; 2], 0), "drawn again");
    let down = |rig: &mut Rig| rig.key(Key::Down, Mods::default());
    assert_eq!(redone(&mut rig, down), ([0; 2], 2), "the row left and next");
    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(redone(&mut rig, zoom), ([0; 2], LINES), "another look");
    let merged = |rig: &mut Rig| rig.click("tab-Merged");
    assert_eq!(redone(&mut rig, merged), ([0, 1], 8), "a filter");
}

#[test]
fn the_popover_shows_what_changed_behind_it() {
    let (mut rig, _) = trailhead();
    rig.click("board-prs");
    let id = card(&rig, "Export");
    let rename = |rig: &mut Rig| {
        let title = CardField::Title("Zeppelin".to_owned());
        change(rig, CardCommand::Edit(id, vec![title]));
    };
    assert_eq!(redone(&mut rig, rename), ([1, 1], LINES), "a card");
    assert_eq!(listed(&mut rig)[0], "Select this card: Zeppelin");

    let url = "https://github.com/demo/trailhead/pull/42";
    let read = |rig: &mut Rig| {
        rig.update(|app, _| {
            let known = vec![PrDetails::open(42, url, "Export to GPX")];
            app.agents_mut().unwrap().pulls = known.into();
        });
    };
    assert_eq!(redone(&mut rig, read), ([1, 1], LINES), "GitHub");
    let is_new = |line: &String| line == "Pull request #42, Export to GPX";
    assert!(listed(&mut rig).iter().any(is_new));

    let forget = |rig: &mut Rig| change(rig, CardCommand::SetAgent(id, None));
    assert_eq!(redone(&mut rig, forget), ([1, 1], LINES - 2), "an agent");
    assert_eq!(button(&rig), "Pull requests: 6 open pull requests");
}

#[test]
fn a_pull_request_of_two_cards_is_kept_for_each() {
    let (mut rig, _) = trailhead();
    let agent = rig.app().agent_of(card(&rig, "Export")).unwrap();
    let other = card(&rig, "Offline mode");
    let agent = Some(Box::new(agent.clone()));
    change(&mut rig, CardCommand::SetAgent(other, agent));
    rig.click("board-prs");
    let lines = listed(&mut rig);
    let same = lines.iter().filter(|line| line.contains("#42"));
    assert_eq!(same.count(), 2);
    assert_eq!(redone(&mut rig, |_| {}), ([0; 2], 0));
}
