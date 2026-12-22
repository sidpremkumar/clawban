//! What is listed under the prompt: the skills a "/" finds and the sessions it seems to be about, and how often they are
//! looked for.

use clawban_engine::command::{CardCommand, CardField};
use rune::Key;

use super::tests::{open, set_prompt};
use crate::screens::bridge::tests::{NONE, settle, type_text};
use crate::shell::command::{Command, ZoomStep};
use crate::testing::Rig;

const FLICKER: &str = "Fix map tiles flickering on zoom TRL-7";

fn typed(prompt: &str) -> Rig {
    let mut rig = open();
    type_text(&mut rig, prompt);
    settle(&mut rig);
    rig
}

fn names(rig: &Rig, is_row: impl Fn(&str) -> bool) -> Vec<String> {
    let elements = rig.rt.elements();
    let of = elements
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(&is_row));
    of.filter_map(|e| e.accessible_name.clone()).collect()
}

fn skills(rig: &Rig) -> Vec<String> {
    names(rig, |key| key.starts_with("skill-"))
}

fn sessions(rig: &Rig) -> Vec<String> {
    let is_button = |key: &str| key.contains("-chat-") || key.contains("-card-");
    names(rig, |key| key.starts_with("suggestion-") && !is_button(key))
}

/// How often each was looked for while `act` ran and in the redraws after it, and how many rows were built: the skills'
/// and the sessions'.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> [(u64, usize); 2] {
    let so_far = |rig: &Rig| {
        let new = rig.app().new_session().unwrap();
        let (skills, sessions) = (&new.found, &new.suggested);
        [
            (skills.count(), skills.built.get()),
            (sessions.count(), sessions.built.get()),
        ]
    };
    let before = so_far(rig);
    act(rig);
    rig.redraw();
    let now = so_far(rig);
    std::array::from_fn(|at| (now[at].0 - before[at].0, now[at].1 - before[at].1))
}

/// Gives a card that isn't suggested another name.
fn rename(rig: &mut Rig) {
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(rig.board("Trailhead"));
    let id = cards.find(|c| c.title.starts_with("Offline")).unwrap().id;
    rig.update(|app, tx| {
        let title = CardField::Title("Zeppelin".to_owned());
        app.apply(CardCommand::Edit(id, vec![title]), tx).unwrap();
    });
}

#[test]
fn a_prompt_lists_these_in_this_order() {
    let mut rig = typed("/");
    assert_eq!(
        skills(&rig),
        [
            "/review-pr, Review a pull request and say what to change",
            "/release-notes, Write release notes from merged pull requests",
            "/fix-ci, Find out why CI fails and fix it",
        ]
    );
    set_prompt(&mut rig, FLICKER);
    settle(&mut rig);
    assert_eq!(
        sessions(&rig),
        [
            "Weather forecast for the trip dates",
            "Fix map tiles flickering on zoom",
        ]
    );
    set_prompt(&mut rig, "https://github.com/demo/trailhead/pull/42");
    settle(&mut rig);
    assert_eq!(sessions(&rig), ["Export button on the trail page"]);
}

#[test]
fn a_redraw_looks_for_no_skill_again() {
    let mut rig = typed("/");
    let made = |rig: &mut Rig, act: fn(&mut Rig)| redone(rig, act)[0];
    assert_eq!(made(&mut rig, |_| {}), (0, 0), "drawn again");
    let down = |rig: &mut Rig| rig.key(Key::Down, NONE);
    assert_eq!(made(&mut rig, down), (0, 2), "the row left and the next");
    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(made(&mut rig, zoom), (0, 3), "another look");
    assert_eq!(made(&mut rig, rename), (0, 0), "skills aren't on a board");
    let letter = |rig: &mut Rig| rig.rt.paste("f");
    assert_eq!(made(&mut rig, letter).0, 1, "a word");
    assert_eq!(skills(&rig)[0], "/fix-ci, Find out why CI fails and fix it");
}

#[test]
fn a_redraw_looks_for_no_session_again() {
    let mut rig = typed(FLICKER);
    let made = |rig: &mut Rig, act: fn(&mut Rig)| redone(rig, act)[1];
    assert_eq!(made(&mut rig, |_| {}), (0, 0), "drawn again");
    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(made(&mut rig, zoom), (0, 2), "another look");
    assert_eq!(made(&mut rig, rename), (1, 2), "a card");
    let minute = |rig: &mut Rig| {
        let clock = &rig.fakes().clock;
        clock.advance(clawban_domain::time::Span::minutes(1));
    };
    assert_eq!(made(&mut rig, minute), (1, 2), "whose turn it is");
    let word = |rig: &mut Rig| rig.rt.paste(" again");
    assert_eq!(made(&mut rig, word).0, 1, "a prompt");
    let hide = |rig: &mut Rig| rig.click("suggestions-hide");
    assert_eq!(made(&mut rig, hide), (0, 0), "hidden");
    settle(&mut rig);
    assert!(sessions(&rig).is_empty());
}

/// Rune may still have the rows of the sheet that was open before.
#[test]
fn another_sheet_shows_no_row_of_the_one_before() {
    let mut rig = typed("/re");
    let before = skills(&rig);
    rig.update(|app, _| app.sheet = None);
    rig.rt.frame(1.0 / 60.0);
    rig.run(Command::NewTask);
    type_text(&mut rig, "/fix");
    settle(&mut rig);
    let now = skills(&rig);
    assert_eq!(now, ["/fix-ci, Find out why CI fails and fix it"]);
    assert_ne!(before[0], now[0]);
}
