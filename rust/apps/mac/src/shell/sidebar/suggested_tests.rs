//! Projects without a board, in the sidebar of the demo's window.

use clawban_domain::board::LinearLink;
use clawban_domain::ids::BoardId;
use clawban_engine::command::{BoardCommand, BoardField, UiCommand};
use clawban_engine::ports::Openable;
use rune::{Key, Mods};

use crate::screens::captain::tests::toasts;
use crate::screens::settings::fixtures;
use crate::screens::settings::testing::{NONE, rig_at, type_in};
use crate::shell::route::{About, Route};
use crate::testing::Rig;

const OFFER: &str = "suggested-project-billing";

fn offered(rig: &Rig) -> Vec<String> {
    let projects = fixtures::my_projects().into_iter();
    let ids = projects.map(|project| project.id.to_string());
    ids.filter(|id| rig.rt.find(&format!("suggested-{id}")).is_some())
        .collect()
}

fn link(rig: &mut Rig, board: BoardId, project: Option<&str>) {
    let team = fixtures::my_projects().remove(0).teams.remove(0);
    let link = LinearLink {
        team_id: team.id,
        team_key: team.key,
        team_name: team.name,
        project_id: project.map(Into::into),
        project_name: project.map(str::to_owned),
        last_synced_at: None,
        last_sync_error: None,
    };
    rig.update(|app, tx| {
        let field = BoardField::Linear(Some(link));
        app.apply(BoardCommand::Edit(board, field), tx);
    });
}

#[test]
fn projects_without_a_board_are_offered_until_they_have_one_or_are_dismissed() {
    let rig = Rig::new();
    assert!(offered(&rig).is_empty());
    assert!(rig.rt.find("pinned").is_none(), "nothing is pinned");

    let mut rig = rig_at("sidebar/suggested");
    let all = ["project-offline", "project-billing", "project-onboarding"];
    assert_eq!(offered(&rig), all);
    assert!(rig.rt.find("fold-Suggested Captains").is_some());

    rig.click("dismiss-project-onboarding");
    assert_eq!(offered(&rig), all[..2]);
    assert!(rig.app().sheet.is_none(), "that isn't a press on the row");
    let board = rig.board("Trailhead");
    link(&mut rig, board, Some("project-offline"));
    assert_eq!(offered(&rig), ["project-billing"]);
    rig.click("dismiss-project-billing");
    assert!(
        rig.rt.find("pinned").is_none(),
        "the section goes with them"
    );
}

#[test]
fn the_section_folds_up_and_that_is_remembered() {
    let mut rig = rig_at("sidebar/suggested");
    rig.click("fold-Suggested Captains");
    assert!(offered(&rig).is_empty());
    let collapsed = rig.app().ui().collapsed;
    assert!(collapsed.suggested_captains && rig.rt.find("fold-Suggested Captains").is_some());
    rig.click("fold-Suggested Captains");
    assert_eq!(offered(&rig).len(), 3);
}

#[test]
fn completed_boards_come_first_and_fold_by_themselves() {
    let mut rig = rig_at("sidebar/suggested");
    let board = rig.board("Chores");
    rig.update(|app, tx| {
        app.change(BoardCommand::SetCompleted(board, true), tx);
        let mut collapsed = app.ui().collapsed;
        collapsed.completed_boards = false;
        app.apply(UiCommand::Collapsed(collapsed), tx);
    });
    let top = |rig: &Rig, key: &str| rig.rt.find(key).unwrap().1;
    let row = format!("board-{board}");
    assert!(top(&rig, "fold-Completed") < top(&rig, &row));
    assert!(top(&rig, &row) < top(&rig, "fold-Suggested Captains"));
    rig.click("fold-Completed");
    assert!(rig.rt.find(&row).is_none());
    assert_eq!(offered(&rig).len(), 3);
}

/// From a press to the made board, whose agents work where those of the team's other board do.
#[test]
fn a_press_opens_a_filled_in_board_that_starts_its_captain() {
    let mut rig = rig_at("sidebar/suggested");
    let trailhead = rig.board("Trailhead");
    link(&mut rig, trailhead, None);
    rig.update(|_, tx| tx.focus(OFFER, true));
    rig.key(Key::Enter, NONE);
    let sheet = rig.app().sheet.clone().unwrap();
    assert_eq!(sheet.route, Route::BoardSettings);
    let About::NewBoardFor(prefill) = sheet.about else {
        panic!("it isn't filled in: {:?}", sheet.about);
    };
    assert_eq!(prefill.name, "Billing revamp");
    rig.frames();
    // The name has the focus.
    rig.key(Key::End, NONE);
    type_in(&mut rig, "!");
    rig.click("save-board");

    let made = rig.board("Billing revamp!");
    let view = rig.app().view().unwrap();
    let (made, other) = (view.board(made).unwrap(), view.board(trailhead).unwrap());
    let linear = made.linear.as_ref().unwrap();
    assert_eq!(linear.team_key, "TRL");
    assert_eq!(linear.project_id, Some("project-billing".into()));
    assert_eq!(linear.project_name.as_deref(), Some("Billing revamp"));
    let project = |t3: &Option<clawban_domain::board::workspace::T3Workspace>| {
        t3.as_ref().unwrap().project_id.clone()
    };
    assert_eq!(project(&made.t3), project(&other.t3));
    let said = toasts(&rig);
    let start = "start a captain and a minion on the new board";
    assert!(said.iter().any(|said| said.contains(start)), "{said:?}");
    assert_eq!(offered(&rig), ["project-offline", "project-onboarding"]);
}

#[test]
fn its_menu_is_there_from_the_keyboard_too() {
    let mut rig = rig_at("sidebar/suggested");
    let choose = |rig: &mut Rig, item: &str| {
        rig.update(|_, tx| tx.focus(OFFER, true));
        let shift = Mods {
            shift: true,
            ..NONE
        };
        rig.key(Key::Function(10), shift);
        rig.rt.resolve_popup(Some(item)).unwrap();
        rig.frames();
    };
    choose(&mut rig, "linear");
    let url = "https://linear.app/example/project/project-billing";
    let opened = rig.fakes().opener.opened();
    let is_it = |to: &Openable| matches!(to, Openable::Url(to) if to.ends_with(url.trim_start_matches("https://")));
    assert!(opened.last().is_some_and(is_it), "{opened:?}");
    choose(&mut rig, "make");
    let sheet = rig.app().sheet.as_ref().unwrap();
    assert!(matches!(sheet.about, About::NewBoardFor(_)));
    rig.update(|app, _| app.sheet = None);
    choose(&mut rig, "dismiss");
    assert_eq!(offered(&rig), ["project-offline", "project-onboarding"]);
}
