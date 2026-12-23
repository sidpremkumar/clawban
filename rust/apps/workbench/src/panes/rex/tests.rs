use clawban_integrations::rex::hooks::HookStatus;
use clawban_integrations::rex::telemetry::HookState;
use rune::Env;

use super::diff::Line;
use super::*;

/// The window at a scene, without a screen.
macro_rules! open {
    ($scene:expr) => {{
        let mut rt = crate::window::app().headless_runtime((900.0, 600.0), Env::new(true, 1.0));
        let (_, scene) = PANE.scenes.iter().find(|s| s.0 == $scene).unwrap();
        scene(&mut rt.state);
        rt.frame(0.0);
        rt
    }};
}

macro_rules! press {
    ($rt:ident, $key:expr) => {{
        let (x, y) = $rt.find($key).unwrap_or_else(|| panic!("no {}", $key));
        $rt.pointer_down(x, y);
        $rt.pointer_up(x, y);
        $rt.frame(1.0);
    }};
}

fn pane(w: &mut Workbench) -> &mut RexPane {
    w.states.get_mut().unwrap()
}

#[test]
fn a_press_shows_why_a_worktree_stays_and_what_a_hook_changes() {
    let mut rt = open!("rex");
    assert!(rt.find("empty-state").is_some());
    press!(rt, "worktree-2");
    assert_eq!(pane(&mut rt.state).picked, Some(Picked::Worktree(2)));
    assert!(rt.find("detail-title").is_some());
    for cli in ["claude", "codex", "agy"] {
        press!(rt, &format!("hooks-{cli}"));
        assert!(rt.find("diff").is_some(), "{cli}");
    }
}

#[test]
fn the_samples_are_read_and_only_added_to() {
    let rows = source::sample_worktrees();
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().any(|row| row.kept_because.is_empty()));
    let plans = source::sample_plans();
    assert_eq!(plans.len(), 3);
    for (cli, plan) in plans {
        let plan = plan.unwrap();
        let changed = |line: &Line| matches!(line, Line::Added(_));
        assert!(plan.lines.iter().any(changed), "{cli:?}");
        assert!(plan.file.starts_with("~/."), "{}", plan.file);

        let shipped = "/Applications/Clawban.app/Contents/MacOS/clawban-rex-hook";
        let mut shown_as_it_was = false;
        for line in &plan.lines {
            match line {
                Line::Added(line) if line.contains("clawban-rex-hook") => {
                    assert!(line.contains("--state-dir"), "{line}");
                    assert!(line.contains("/Clawban-RuneDev/rex-state"), "{line}");
                    assert!(!line.contains(shipped), "{line}");
                }
                Line::Same(line) => shown_as_it_was |= line.contains(shipped),
                _ => {}
            }
        }
        assert!(shown_as_it_was, "{cli:?}: the shipped app's entry");
    }
}

#[test]
fn a_hook_that_is_not_told_where_to_write_shows_as_outdated() {
    let rt = open!("rex/hooks-outdated");
    assert!(rt.find("diff").is_some());
    let plans = source::outdated_plans();
    let statuses = plans.iter().map(|(_, plan)| plan.as_ref().unwrap().status);
    assert!(statuses.eq([
        HookStatus::Outdated,
        HookStatus::NotInstalled,
        HookStatus::NotInstalled
    ]));
    let lines = &plans[0].1.as_ref().unwrap().lines;
    let removed = lines.iter().filter(|l| matches!(l, Line::Removed(_)));
    let added = lines.iter().filter(|l| matches!(l, Line::Added(_)));
    assert_eq!((removed.count(), added.count()), (4, 4));
}

#[test]
fn the_fixture_takes_the_agent_from_working_to_waiting_to_done() {
    let mut rt = open!("rex/telemetry");
    press!(rt, "play");
    let pane = pane(&mut rt.state);
    let mut states = Vec::new();
    for _ in 0..pane.player.waits().len() {
        pane.step();
        states.push(pane.agent.state.unwrap());
    }
    states.dedup();
    let expected = [
        HookState::Running,
        HookState::Waiting,
        HookState::Running,
        HookState::Completed,
    ];
    assert_eq!(states, expected);
    assert_eq!(pane.events.last().unwrap(), "rex: the pane closed");
}

#[test]
fn every_failure_is_an_empty_state_that_says_what_to_do() {
    for scene in [
        "rex-missing",
        "rex/clove-missing",
        "rex/config-unreadable",
        "rex/config-link",
    ] {
        let rt = open!(scene);
        for part in ["empty-state", "empty-title", "empty-reason"] {
            assert!(rt.find(part).is_some(), "{scene} has no {part}");
        }
    }
    let trouble = Trouble::from(&RexError::NotInstalled);
    assert_eq!(trouble.title, "Rex isn't installed");
    assert!(trouble.next.contains("Install Rex.app"));
    let trouble = Trouble::from(&WorktreeError::NotInstalled(Tool::Clove));
    assert!(trouble.about.unwrap().starts_with("brew install"));
}

#[test]
fn sizes_are_short() {
    let sizes = [Some(48_234_496), Some(1_288_490_188), Some(2_000), None].map(view::size);
    assert_eq!(sizes, ["48 MB", "1.3 GB", "2 KB", "Size unknown"]);
}
