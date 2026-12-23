//! The import sheets on the demo's boards, by mouse and by keyboard.

use std::collections::BTreeSet;
use std::sync::Arc;

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::{Board, LinearLink};
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::secrets::{Redacted, SecretKey};
use clawban_engine::command::{
    BoardCommand, BoardField, CardCommand, DueTodayPlan, SettingsCommand,
};
use clawban_engine::ports::fakes::FakeLookups;
use clawban_engine::query::scans;
use clawban_integrations::linear::due_today::{Due, Request};
use clawban_store::paths::DataRoot;
use clawban_store::secrets::SecretFile;
use rune::Key;

use super::due::partly;
use super::*;
use crate::screens::board::menus::{self, Pick};
use crate::screens::settings::fixtures;
use crate::screens::settings::outside::{Outside, Refused};
use crate::screens::settings::testing::{NONE, check_keyboard, golden, rig_at, scenes_of, type_in};
use crate::shell::command::Command;
use crate::shell::route::Sheet;
use crate::startup::PortsFor;
use crate::testing::Rig;
use clawban_engine::demo::NOW as DEMO_NOW;

fn open_sheet(rig: &mut Rig, board: BoardId, source: ImportSource) {
    rig.run(Command::OpenBoard(board));
    rig.update(move |app, _| {
        let about = About::Import {
            source,
            board: Some(board),
            column: None,
        };
        app.sheet = Some(Sheet {
            route: Route::Import,
            about,
        });
    });
}

fn board_of(rig: &Rig, id: BoardId) -> Board {
    rig.app().view().unwrap().board(id).unwrap().clone()
}

fn cards(rig: &Rig, board: BoardId) -> Vec<Card> {
    let view = rig.app().view().unwrap();
    view.cards_on(board).cloned().collect()
}

fn issue_card(rig: &Rig, board: BoardId, issue: &str) -> Option<CardId> {
    let is_it = |c: &&Card| c.linear_issue().is_some_and(|l| l.identifier == issue);
    cards(rig, board).iter().find(is_it).map(|c| c.id)
}

fn set_rex(rig: &mut Rig, on: bool) {
    rig.update(move |app, tx| {
        let mut rex = app.settings().rex.clone();
        rex.enabled = on;
        app.apply(SettingsCommand::Rex(Box::new(rex)), tx);
    });
}

// Linear

#[test]
fn an_issues_name_and_return_add_it_to_the_board() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::Linear);
    type_in(&mut rig, "trl-301");
    assert!(rig.says("Press Return to import TRL-301."));
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    assert!(issue_card(&rig, board, "TRL-301").is_some());
}

#[test]
fn a_found_issue_is_imported_once_and_shown_after_that() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    for _ in 0..2 {
        open_sheet(&mut rig, board, ImportSource::Linear);
        type_in(&mut rig, "accents");
        rig.click("hit-TRL-302");
        assert!(rig.app().sheet.is_none());
    }
    let card = issue_card(&rig, board, "TRL-302");
    assert!(card.is_some());
    assert_eq!(rig.app().card, card, "the second time it goes to its card");
    let here = cards(&rig, board);
    let same = here
        .iter()
        .filter(|c| c.linear_issue().is_some_and(|l| l.identifier == "TRL-302"));
    assert_eq!(same.count(), 1);
}

#[test]
fn a_found_issue_is_imported_from_the_keyboard() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::Linear);
    type_in(&mut rig, "accents");
    rig.key(Key::Tab, NONE);
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    assert!(issue_card(&rig, board, "TRL-302").is_some());
}

#[test]
fn an_issue_that_isnt_there_says_so_and_leaves_the_sheet_open() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    let before = cards(&rig, board).len();
    open_sheet(&mut rig, board, ImportSource::Linear);
    type_in(&mut rig, "TRL-999");
    rig.key(Key::Enter, NONE);
    assert!(rig.says("Linear has no issue TRL-999."));
    assert_eq!(cards(&rig, board).len(), before);
    // Another try starts clean.
    rig.key(Key::Escape, NONE);
    open_sheet(&mut rig, board, ImportSource::Linear);
    assert!(!rig.says("Linear has no issue TRL-999."));
}

/// This Mac with a made-up T3, Rex and Linear, and its own data folder.
fn mac(root: &DataRoot, lookups: FakeLookups) -> Outside {
    Outside::Mac {
        lookups: Some(Arc::new(lookups)),
        secrets: Arc::new(SecretFile::new(root)),
        live: false,
        clock: Rig::new().app().place.clock.clone(),
    }
}

#[test]
fn linear_is_read_without_live_but_not_without_a_key() {
    let folder = tempfile::tempdir().unwrap();
    let root = DataRoot::new(folder.path().join("data")).unwrap();
    let nothing = mac(&root, FakeLookups::default());
    assert_eq!(nothing.has_linear(), Ok(false));
    let not_connected = "Linear isn't connected. Sign in, or add an API key, in Settings.";
    assert_eq!(
        nothing.search_issues("trail", 10),
        Err(Refused::because(not_connected))
    );
    let key = Redacted::new("made-up".to_owned());
    SecretFile::new(&root)
        .set(SecretKey::LinearApiKey, &key)
        .unwrap();

    let mac = mac(&root, FakeLookups::sample());
    assert_eq!(mac.has_linear(), Ok(true));
    assert_eq!(mac.search_issues("age", 10).unwrap().len(), 1);
    assert_eq!(mac.issue("TRL-41").unwrap().identifier, "TRL-41");
    let team = mac.teams().unwrap().remove(0);
    assert!(!mac.states(&team.id).unwrap().is_empty());
    assert!(!mac.projects(&team.id).unwrap().is_empty());
    let day = "2026-07-14".parse().unwrap();
    let due = mac.due(day, true, true).unwrap();
    let teams: BTreeSet<_> = due.issues.iter().map(|issue| &issue.team.id).collect();
    assert!(due.states.keys().eq(teams));
}

/// They keep what they read, so asking again doesn't read the file again.
#[test]
fn the_sheets_ask_the_engines_secrets() {
    let mut rig = Rig::new();
    rig.update(|app, _| {
        let demo = std::mem::replace(&mut app.place.ports, PortsFor::ThisMac);
        let outside = Outside::of(app);
        app.place.ports = demo;
        let Outside::Mac { secrets, .. } = outside else {
            panic!("this Mac isn't the demo");
        };
        assert!(Arc::ptr_eq(
            &secrets,
            &app.engine().unwrap().ports().secrets
        ));
    });
}

#[test]
fn threads_and_panes_come_from_t3_and_rex_when_they_are_there() {
    let folder = tempfile::tempdir().unwrap();
    let root = DataRoot::new(folder.path().join("data")).unwrap();
    let sample = mac(&root, FakeLookups::sample());
    let found = sample.threads().unwrap();
    assert_eq!((found.projects.len(), found.threads.len()), (2, 2));
    assert_eq!(sample.panes().unwrap().len(), 2);
    let workspaces = sample.workspaces();
    assert!(workspaces.is_installed && !workspaces.providers.is_empty());

    let nothing = mac(&root, FakeLookups::default());
    assert_eq!(nothing.threads(), None);
    assert_eq!(nothing.panes(), Ok(Vec::new()));
    assert!(!nothing.workspaces().is_installed);
}

#[test]
fn a_file_of_keys_that_cant_be_read_is_said_and_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let root = DataRoot::new(folder.path().join("data")).unwrap();
    root.create().unwrap();
    std::fs::write(root.secrets(), "{ not json").unwrap();
    let mac = mac(&root, FakeLookups::sample());
    let Err(Refused::Because(why)) = mac.issue("TRL-1") else {
        panic!("the file can't be read");
    };
    assert!(why.contains("isn't valid at line 1"), "{why}");
    assert_eq!(
        std::fs::read_to_string(root.secrets()).unwrap(),
        "{ not json"
    );
}

// T3

#[test]
fn the_arrow_keys_and_return_import_a_thread_hands_off() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::T3);
    rig.key(Key::Down, NONE);
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    let here = cards(&rig, board);
    let card = here
        .iter()
        .find(|c| c.title == "Rewrite the landing page")
        .unwrap();
    assert!(card.hands_off, "the captain leaves it alone");
    let works_in = card.t3.as_ref().unwrap();
    assert_eq!(works_in.project_title, "website");
    assert_eq!(works_in.base_branch, "main");
    let id = card.id;

    // Now it is on a card, and picking it goes there.
    open_sheet(&mut rig, board, ImportSource::T3);
    type_in(&mut rig, "landing");
    assert!(rig.says("Show Card"));
    rig.key(Key::Enter, NONE);
    assert_eq!(rig.app().card, Some(id));
    assert!(rig.app().sheet.is_none());
    assert_eq!(cards(&rig, board).len(), here.len());
}

#[test]
fn a_link_to_another_board_leaves_the_import_on_the_board_it_was_opened_for() {
    let mut rig = Rig::new();
    let (board, other) = (rig.board("Chores"), rig.board("Trailhead"));
    let before = cards(&rig, other).len();
    open_sheet(&mut rig, board, ImportSource::T3);
    type_in(&mut rig, "landing");
    rig.run(Command::OpenLink(DeepLink::Board(other)));
    assert_eq!(rig.app().selected, Some(other));
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    let here = cards(&rig, board);
    assert!(here.iter().any(|c| c.title == "Rewrite the landing page"));
    assert_eq!(cards(&rig, other).len(), before);
}

#[test]
fn a_click_highlights_a_thread_and_the_arrows_stop_at_the_ends() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::T3);
    let highlighted = |rig: &Rig| {
        let state = rig.app().screens.get::<ImportState>().unwrap();
        state.t3.highlighted.as_ref().map(ToString::to_string)
    };
    rig.click("thread-demo-import-3");
    assert_eq!(highlighted(&rig).as_deref(), Some("demo-import-3"));
    assert!(rig.app().sheet.is_some(), "one click imports nothing");
    rig.click("import-query");
    rig.key(Key::Down, NONE);
    assert_eq!(highlighted(&rig).as_deref(), Some("demo-import-3"));
    for _ in 0..5 {
        rig.key(Key::Up, NONE);
    }
    assert_eq!(highlighted(&rig).as_deref(), Some("demo-import-1"));
}

#[test]
fn the_board_remembers_whether_sessions_become_tickets() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    let link = LinearLink {
        team_id: "team-trl".into(),
        team_key: "TRL".to_owned(),
        team_name: "Trailhead".to_owned(),
        project_id: None,
        project_name: None,
        last_synced_at: None,
        last_sync_error: None,
    };
    rig.update(move |app, tx| {
        let link = BoardField::Linear(Some(link));
        app.apply(BoardCommand::Edit(board, link), tx);
    });
    let before = board_of(&rig, board).create_ticket_for_sessions;
    open_sheet(&mut rig, board, ImportSource::T3);
    rig.click("create-ticket");
    assert_eq!(
        board_of(&rig, board).create_ticket_for_sessions,
        before,
        "not before the import"
    );
    rig.click("import");
    assert!(rig.app().sheet.is_none());
    assert_eq!(board_of(&rig, board).create_ticket_for_sessions, !before);
}

// Rex

#[test]
fn the_first_rex_import_turns_rex_on_and_makes_its_board() {
    let mut rig = Rig::new();
    set_rex(&mut rig, false);
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::Rex);
    assert!(rig.says("Use Rex Runtime"));
    rig.key(Key::Enter, NONE);
    assert!(rig.app().settings().rex.enabled);
    assert_eq!(
        rig.app().screens.get::<ImportState>().unwrap().rex.error,
        None
    );
    let sessions = rig.board("Rex Sessions");
    let here = cards(&rig, sessions);
    assert_eq!(here.len(), 1);
    assert_eq!(here[0].title, "Fix the map cache");
    assert!(here[0].hands_off);
}

#[test]
fn rex_can_be_turned_on_without_importing() {
    let mut rig = Rig::new();
    set_rex(&mut rig, false);
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::Rex);
    rig.click("enable-rex");
    assert!(rig.app().settings().rex.enabled);
    assert!(rig.app().sheet.is_some());
    assert!(rig.rt.find("enable-rex").is_none());
}

#[test]
fn a_pane_is_put_on_one_board_only() {
    let mut rig = Rig::new();
    set_rex(&mut rig, true);
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::Rex);
    type_in(&mut rig, "footer");
    rig.key(Key::Enter, NONE);
    let count = cards(&rig, board).len();
    let titles: Vec<_> = cards(&rig, board).into_iter().map(|c| c.title).collect();
    assert!(titles.contains(&"New footer".to_owned()), "{titles:?}");
    open_sheet(&mut rig, board, ImportSource::Rex);
    type_in(&mut rig, "footer");
    assert!(rig.says("On Chores"));
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_some(), "there is nothing to import");
    assert_eq!(cards(&rig, board).len(), count);
    type_in(&mut rig, " none");
    assert!(rig.says("No Rex panes match \"footer none\"."));
}

#[test]
fn who_uses_rex_can_change_between_the_sheets() {
    let mut rig = Rig::new();
    set_rex(&mut rig, true);
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::T3);
    assert!(rig.says("Import T3 Session"));
    rig.update(move |app, _| {
        let sheet = app.sheet.as_mut().unwrap();
        sheet.about = About::Import {
            source: ImportSource::Rex,
            board: Some(board),
            column: None,
        };
    });
    assert!(rig.says("Import Rex Session"));
    assert!(rig.says("New footer, Antigravity (agy), session Website, Available to import"));
}

// Due today

fn due_board(rig: &mut Rig) -> BoardId {
    let day = "2026-07-14".parse().unwrap();
    let mut issues = fixtures::due();
    issues.truncate(1);
    let due = Due {
        issues,
        ..Due::default()
    };
    let plan = DueTodayPlan {
        request: Request::new(day),
        due,
    };
    rig.update(|app, tx| {
        app.apply(BoardCommand::RefreshDueToday(Box::new(plan)), tx)
            .unwrap();
    });
    let view = rig.app().view().unwrap();
    let boards = view.boards();
    boards.iter().find(|b| b.due_today.is_some()).unwrap().id
}

#[test]
fn resync_offers_what_is_due_and_adds_what_is_ticked() {
    let mut rig = Rig::new();
    let board = due_board(&mut rig);
    rig.run(Command::OpenBoard(board));
    let resync = Pick::Import(ImportSource::DueToday, None);
    let picks = menus::board(rig.app()).unwrap().picks;
    assert!(picks.contains(&resync), "the board's menu has it");
    open_sheet(&mut rig, board, ImportSource::DueToday);
    assert!(
        rig.rt.find("ticket-TRL-301").is_none(),
        "it is on the board"
    );
    assert!(rig.says("Add 2"));
    rig.click("ticket-TRL-303");
    assert!(rig.says("Add 1"));
    rig.click("import");
    assert!(rig.app().sheet.is_none());
    assert!(issue_card(&rig, board, "TRL-302").is_some());
    assert!(issue_card(&rig, board, "TRL-303").is_none());
}

#[test]
fn a_board_that_isnt_for_a_day_says_so() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    open_sheet(&mut rig, board, ImportSource::DueToday);
    assert!(rig.says("This board isn't a Due Today board."));
}

#[test]
fn an_import_that_got_part_of_the_way_names_both_parts() {
    assert_eq!(
        partly("TRL-1, TRL-2", "TRL-3"),
        "Added TRL-1, TRL-2. Not added: TRL-3."
    );
    assert_eq!(partly("", "TRL-3"), "Nothing was added. Not added: TRL-3.");
}

// All of them

#[test]
fn an_answer_for_a_sheet_that_is_gone_is_dropped() {
    let mut state = ImportState {
        of: Some(About::Nothing),
        ..ImportState::default()
    };
    let first = state.ask();
    assert!(state.is_current(first));
    let second = state.ask();
    assert!(!state.is_current(first));
    state.of = None;
    assert!(!state.is_current(second));
}

#[test]
fn every_control_has_a_name_and_is_reached_with_tab() {
    for name in scenes_of("import") {
        let scene = format!("import/{name}");
        let mut rig = rig_at(&scene);
        check_keyboard(&mut rig, "sheet", &scene);
        rig.key(Key::Escape, NONE);
        assert!(
            rig.app().sheet.is_none(),
            "{scene}: Escape doesn't close it"
        );
    }
}

#[test]
fn how_each_state_looks() {
    for name in scenes_of("import") {
        golden("import", name);
    }
}

#[test]
fn the_fixtures_are_from_the_demos_day() {
    let threads = fixtures::threads().threads;
    assert!(threads.iter().all(|t| t.updated_at < Some(DEMO_NOW)));
}

/// What the rows of the list say, top to bottom.
fn listed(rig: &Rig) -> Vec<String> {
    let elements = rig.rt.elements();
    let rows = elements.iter().filter(|e| e.role == "option");
    rows.filter_map(|e| e.accessible_name.clone()).collect()
}

/// How many times every board was gone through while `act` ran and in the redraws after it.
fn scanned(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> u64 {
    let was = scans::so_far().workspace;
    act(rig);
    rig.redraw();
    scans::so_far().workspace - was
}

#[test]
fn a_search_for_a_thread_goes_through_no_boards() {
    let mut rig = rig_at("import/t3");
    rig.click("import-query");
    let counts = |rig: &Rig| rig.app().screens.get::<ImportState>().unwrap().t3.counts();
    let (all, before) = (listed(&rig), counts(&rig));
    assert!(all.len() > 1);
    assert_eq!(scanned(&mut rig, |_| {}), 0, "drawn again");
    assert_eq!(counts(&rig), before);
    assert_eq!(scanned(&mut rig, |rig| rig.rt.paste("zzz")), 0, "a search");
    assert_eq!(counts(&rig), [before[0], before[1] + 1]);
    assert!(listed(&rig).is_empty());
}

#[test]
fn a_thread_says_which_board_it_is_on_now() {
    let mut rig = rig_at("import/t3");
    let on = |rig: &Rig| {
        let rows = listed(rig).into_iter();
        rows.filter(|row| row.contains(", On ")).collect::<Vec<_>>()
    };
    let before = on(&rig);
    let first = {
        let state = rig.app().screens.get::<ImportState>().unwrap();
        let t3::Listing::Listed(threads) = &state.t3.listing else {
            panic!("the scene lists threads");
        };
        let taken = |id: &str| {
            let view = rig.app().view().unwrap();
            view.cards_with_agents()
                .any(|c| c.agent.as_ref().unwrap().thread_id.as_str() == id)
        };
        let mut free = threads.threads.iter();
        free.find(|t| t.parent.is_none() && !taken(t.id.as_str()))
            .unwrap()
            .clone()
    };
    let now = rig.app().now();
    let board = rig.app().selected.unwrap();
    let card = cards(&rig, board)
        .iter()
        .find(|c| c.agent.is_none())
        .unwrap()
        .id;
    rig.update(|app, tx| {
        let agent = Some(Box::new(first.agent(now)));
        app.apply(CardCommand::SetAgent(card, agent), tx).unwrap();
    });
    assert_eq!(on(&rig).len(), before.len() + 1);
}

#[test]
fn a_search_for_a_pane_goes_through_no_boards() {
    let mut rig = rig_at("import/rex");
    rig.click("import-query");
    let count = |rig: &Rig| rig.app().screens.get::<ImportState>().unwrap().rex.count();
    let before = count(&rig);
    let all = listed(&rig).len();
    assert!(all > 1);
    assert_eq!(scanned(&mut rig, |rig| rig.rt.paste("zzz")), 0);
    assert!(listed(&rig).is_empty());
    assert_eq!(count(&rig), before);
    let board = rig.app().selected.unwrap();
    rig.update(|app, tx| {
        app.apply(BoardCommand::Rename(board, "Airship".to_owned()), tx)
            .unwrap();
    });
    assert_eq!(count(&rig), before + 1, "a board has another name");
}
