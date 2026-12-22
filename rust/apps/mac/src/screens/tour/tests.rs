//! `GettingStartedTests` and what `TourFilmTests` was for: the tour reads the app's own definitions, so these fail when the
//! app moves and the tour doesn't.

use std::time::Duration;

use clawban_domain::mission::phase::MissionPhase;
use clawban_integrations::process::{Invocation, ProcessRunner, SystemRunner, Tool};
use rune::{Key, Mods};

use super::steps::{agent_names, mission_steps, should_greet, what_happens};
use super::*;
use crate::screens::settings::testing::{NONE, check_keyboard, golden, rig_at, scenes_of, type_in};
use crate::shell::route::{About, Sheet};
use crate::startup::Place;
use crate::testing::{Rig, app_at};

fn open() -> Rig {
    let mut rig = Rig::new();
    rig.run(Command::GettingStarted);
    rig
}

fn step(rig: &Rig) -> TourStep {
    rig.app().screens.get::<Tour>().unwrap().step
}

fn is_seen(rig: &Rig) -> bool {
    rig.app().settings().app.tour_seen
}

/// Where each part of the tour is, which is the picture as far as a test can tell. The board behind it has moving parts
/// of its own.
fn places(rig: &Rig) -> Vec<[i32; 4]> {
    let elements = rig.rt.elements();
    let own = elements
        .iter()
        .filter(|e| e.path.split('/').any(|part| part == "tour"));
    let rects = own.map(|e| e.rect.map(|v| (v * 4.0) as i32));
    rects.collect()
}

// `GettingStartedTests`.

#[test]
fn every_step_has_a_title_and_short_plain_lines() {
    for step in TourStep::ALL {
        assert!(!step.title().is_empty(), "{step:?}");
        assert!(!step.lines().is_empty(), "{step:?}");
        for line in step.lines() {
            // No line longer than a breath.
            assert!(
                line.split_whitespace().count() <= 28,
                "{step:?} says too much at once: {line}"
            );
        }
    }
}

#[test]
fn the_steps_of_a_mission_are_the_missions_own() {
    let names = MissionPhase::STEPS.map(MissionPhase::label);
    assert_eq!(mission_steps(), names);
    let text = TourStep::Mission.lines().join(" ");
    for name in names {
        assert!(text.contains(name), "{name} isn't in: {text}");
    }
    for phase in MissionPhase::ALL {
        assert!(!what_happens(*phase).is_empty(), "{phase:?}");
    }
}

#[test]
fn every_service_is_covered_or_left_to_settings() {
    for service in Service::ALL {
        if let Some(step) = TourStep::covering(service) {
            assert!(
                step.sets_up().is_some(),
                "{service:?} is set up in {step:?}"
            );
        }
    }
    assert!(!agent_names().is_empty());
    let text = TourStep::Agents.lines().join(" ");
    for name in agent_names() {
        assert!(text.contains(name), "{name} isn't in: {text}");
    }
}

#[test]
fn it_greets_once_on_the_first_launch() {
    assert!(should_greet(false, false, false));
    assert!(!should_greet(true, false, false));
    assert!(!should_greet(false, true, false));
    assert!(!should_greet(false, false, true));
}

#[test]
fn the_first_launch_opens_it_and_no_other_launch_a_demo_or_a_test() {
    let greeted = |rig: &mut Rig, is_demo, is_testing| {
        rig.update(move |app, tx| greet_in(app, is_demo, is_testing, tx));
        rig.app().sheet.is_some()
    };
    let mut rig = Rig::new();
    rig.update(greet);
    assert!(rig.app().sheet.is_none(), "as a test starts it");
    assert!(!greeted(&mut rig, false, true), "in a test");
    assert!(!greeted(&mut rig, true, false), "in the demo");
    assert!(greeted(&mut rig, false, false), "the first launch");
    for _ in TourStep::ALL {
        rig.key(Key::Enter, NONE);
    }
    assert!(is_seen(&rig) && rig.app().sheet.is_none());
    assert!(!greeted(&mut rig, false, false), "the next launch");
}

// By mouse and by keyboard.

#[test]
fn return_goes_through_every_step_and_done_closes_it_for_good() {
    let mut rig = open();
    assert!(!is_seen(&rig));
    for wanted in TourStep::ALL {
        assert_eq!(step(&rig), wanted);
        assert!(rig.says(wanted.title()), "{wanted:?} isn't on show");
        rig.key(Key::Enter, NONE);
    }
    assert!(rig.app().sheet.is_none(), "Done closes it");
    assert!(is_seen(&rig));

    rig.run(Command::GettingStarted);
    assert_eq!(step(&rig), TourStep::Welcome, "it starts over");
}

#[test]
fn arrows_and_dots_change_the_step_but_not_while_a_key_is_typed() {
    let mut rig = open();
    rig.key(Key::Left, NONE);
    assert_eq!(step(&rig), TourStep::Welcome);
    rig.key(Key::Right, NONE);
    rig.key(Key::Right, NONE);
    assert_eq!(step(&rig), TourStep::Captain);
    rig.key(Key::Left, NONE);
    assert_eq!(step(&rig), TourStep::Board);
    rig.click("tour-step-5");
    assert_eq!(step(&rig), TourStep::Linear);
    rig.click("linear-key");
    type_in(&mut rig, "ab");
    rig.key(Key::Left, NONE);
    assert_eq!(step(&rig), TourStep::Linear);
    rig.click("tour-skip-step");
    assert_eq!(step(&rig), TourStep::Agents);
}

#[test]
fn skip_and_escape_both_count_as_seen() {
    let mut rig = open();
    rig.click("close-sheet");
    assert!(rig.app().sheet.is_none() && is_seen(&rig));
    let mut rig = open();
    rig.key(Key::Escape, Mods::default());
    assert!(rig.app().sheet.is_none() && is_seen(&rig));
}

#[test]
fn the_last_step_leads_to_settings_and_to_a_first_board() {
    for (button, wanted) in [
        ("tour-settings", Route::Settings),
        ("tour-new-board", Route::BoardSettings),
    ] {
        let mut rig = open();
        rig.click("tour-step-9");
        rig.click(button);
        let route = rig.app().sheet.as_ref().map(|sheet| sheet.route);
        assert_eq!(route, Some(wanted), "{button}");
        assert!(is_seen(&rig));
    }
}

#[test]
fn before_there_are_boards_it_remembers_to_save_that_it_was_seen() {
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, Phase::Importing), folder);
    rig.update(|app, _| {
        app.sheet = Some(Sheet {
            route: Route::Tour,
            about: About::Nothing,
        })
    });
    rig.click("tour-step-5");
    assert!(rig.says("You can do this in Settings once you have boards."));
    rig.update(|app, _| app.sheet = None);
    rig.update(move |app, tx| {
        app.phase = phase;
        app.changed(&clawban_engine::events::Change::BoardsChanged, tx);
    });
    assert!(is_seen(&rig));
}

/// Nothing is written before there are boards, so a tour that was closed then comes once more. From "start empty" on, it
/// was seen, with or without a board.
#[test]
fn it_comes_back_until_the_user_starts_and_never_after_that() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().canonicalize().unwrap();
    // One launch: whether the tour came by itself. It is closed again at once.
    let launch = |starts_empty: bool| {
        let place = Place::real(None, &path, false).unwrap();
        let phase = Phase::of(place.open());
        let mut rig = Rig::with(app_at(place, phase), tempfile::tempdir().unwrap());
        rig.update(|app, tx| greet_in(app, false, false, tx));
        let has_come = rig.app().sheet.is_some();
        if has_come {
            rig.key(Key::Escape, NONE);
        }
        assert!(rig.app().sheet.is_none());
        if starts_empty {
            rig.update(|app, tx| app.with_boards(|_, _| (), tx));
            assert!(rig.app().engine().is_some());
        }
        has_come
    };
    assert!(launch(false), "the first launch");
    assert!(launch(true), "nothing was chosen yet");
    assert!(!launch(false), "started, and still without a board");
}

#[test]
fn every_control_has_a_name_and_is_reached_with_tab() {
    for name in scenes_of("tour")
        .into_iter()
        .filter(|name| !is_filmed(name))
    {
        let scene = format!("tour/{name}");
        check_keyboard(&mut rig_at(&scene), "sheet", &scene);
    }
}

// The pictures and the film.

fn is_filmed(scene: &str) -> bool {
    scene.starts_with("film-")
}

#[test]
fn how_each_step_looks() {
    for name in scenes_of("tour")
        .into_iter()
        .filter(|name| !is_filmed(name))
    {
        golden("tour", name);
    }
}

#[test]
fn a_filmed_step_moves_and_a_held_one_stands_still() {
    let after_three_seconds = |scene: &str| {
        let mut rig = rig_at(scene);
        let before = places(&rig);
        for _ in 0..180 {
            rig.rt.frame(1.0 / 60.0);
        }
        (before, places(&rig))
    };
    for index in 0..5 {
        let (before, after) = after_three_seconds(&format!("tour/film-{index}"));
        assert!(
            !before.is_empty() && before != after,
            "step {index} doesn't move"
        );
    }
    for held in ["welcome", "board", "captain", "minion", "mission"] {
        let (before, after) = after_three_seconds(&format!("tour/{held}"));
        assert!(!before.is_empty() && before == after, "{held} moves");
    }
}

/// The script knows the steps only by number, so this runs it for its plan and holds that to the view.
#[test]
fn the_script_films_every_step_for_one_loop() {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/render-tour-video.sh"
    );
    let run = Invocation::new(Tool::Zsh, ["-fc", "exec bash \"$0\" --plan", script])
        .timeout(Duration::from_secs(60 * 60));
    let output = SystemRunner::new().run(&run).unwrap();
    assert!(output.is_success(), "{}", output.stderr_text());

    let steps = TourStep::ALL.iter().enumerate().map(|(index, step)| {
        let frames = step.scene().period().max(4.0) * 24.0;
        format!("tour/film-{index} {frames}")
    });
    let pictured = TourStep::ALL
        .iter()
        .filter(|s| s.scene() != steps::Scene::Setup);
    let stills = pictured.map(|step| format!("tour/{} still", format!("{step:?}").to_lowercase()));
    let wanted: Vec<_> = steps.chain(stills).collect();
    let said = output.stdout_text();
    assert_eq!(said.lines().collect::<Vec<_>>(), wanted);
    let scenes = scenes_of("tour");
    for scene in said
        .split_whitespace()
        .filter_map(|word| word.strip_prefix("tour/"))
    {
        assert!(scenes.contains(&scene), "no scene is called {scene}");
    }
}
