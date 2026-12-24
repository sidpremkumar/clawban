//! The board settings on the demo's boards, by mouse and by keyboard.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::workspace::{ByRole, RexCliChoice, RexWorkspace, T3Project};
use clawban_domain::board::{Board, BoardIcon};
use clawban_domain::card::Card;
use clawban_domain::color::HexColor;
use clawban_domain::time::{Clock, SystemClock};
use clawban_engine::command::{
    BoardCommand, BoardDraft, BoardField, CardCommand, CardField, ColumnsDraft,
};
use clawban_engine::crew::CrewError;
use clawban_integrations::process::{FakeRunner, Output, Tool};
use clawban_integrations::worktree::{SweepIssue, SweepResult, Worktrees};
use clawban_store::settings::local_repos::LocalRepo;
use rune::{Key, TextEdit};

use super::draft::{
    IconKind, RoleDraft, emoji, has_live_agents, is_valid_optional_model, settle_label,
};
use super::worktrees::{Trees, size};
use super::*;
use crate::screens::settings::fixtures;
use crate::screens::settings::repos::Tree;
use crate::screens::settings::testing::{NONE, check_keyboard, golden, rig_at, scenes_of, type_in};
use crate::shell::route::Sheet as Shown;
use crate::testing::Rig;

fn open_sheet(rig: &mut Rig, about: About) {
    rig.update(move |app, _| {
        app.sheet = Some(Shown {
            route: Route::BoardSettings,
            about,
        });
    });
}

fn open_board(rig: &mut Rig, name: &str) -> BoardId {
    let board = rig.board(name);
    open_sheet(rig, About::Board(board));
    board
}

fn board(rig: &Rig, id: BoardId) -> Board {
    rig.app().view().unwrap().board(id).unwrap().clone()
}

fn edit(rig: &mut Rig, change: impl FnOnce(&mut Draft)) {
    rig.update(|app, _| change(&mut state(app).draft));
}

fn sheet(rig: &Rig) -> &Settings {
    rig.app().screens.get().unwrap()
}

// Changing a board.

#[test]
fn nothing_changes_until_save_and_then_it_is_one_step() {
    let mut rig = Rig::new();
    let id = open_board(&mut rig, "Chores");
    type_in(&mut rig, "!");
    edit(&mut rig, |draft| {
        draft.symbol = "cart".to_owned();
        draft.instructions = TextEdit::new("Groceries first.");
        draft.columns[0].name = TextEdit::new("Later");
    });
    assert_eq!(board(&rig, id).name, "Chores");

    rig.click("save-board");

    assert!(rig.app().sheet.is_none());
    let saved = board(&rig, id);
    assert_eq!(saved.name, "Chores!");
    assert_eq!(saved.symbol, "cart");
    assert_eq!(
        saved.captain_instructions.as_deref(),
        Some("Groceries first.")
    );
    assert_eq!(saved.columns[0].name, "Later");
}

#[test]
fn saving_an_untouched_sheet_leaves_the_board_as_it_was() {
    for name in ["Chores", "Trailhead"] {
        let mut rig = Rig::new();
        let id = open_board(&mut rig, name);
        let before = board(&rig, id);
        rig.click("save-board");
        assert!(rig.app().sheet.is_none());
        assert_eq!(board(&rig, id), before);
    }
}

#[test]
fn cancel_and_escape_change_nothing() {
    for leaves_by_key in [false, true] {
        let mut rig = Rig::new();
        let id = open_board(&mut rig, "Chores");
        let before = board(&rig, id);
        type_in(&mut rig, "x");
        if leaves_by_key {
            rig.key(Key::Escape, NONE);
        } else {
            rig.click("close-sheet");
        }
        assert!(rig.app().sheet.is_none());
        assert_eq!(board(&rig, id), before);
        // Opened again it starts from the board, not from what was typed.
        open_board(&mut rig, "Chores");
        assert_eq!(sheet(&rig).draft.name.text, "Chores");
    }
}

#[test]
fn columns_are_added_moved_and_removed() {
    let mut rig = Rig::new();
    let id = open_board(&mut rig, "Chores");
    let was = board(&rig, id).columns;
    edit(&mut rig, |draft| {
        draft.add_column();
        draft.move_column(3, -1);
        draft.columns[2].name = TextEdit::new("Waiting");
        draft.columns[2].role = ColumnRole::Review;
        draft.columns[2].custom = HexColor::parse("#ff8800");
        // One place further than there is.
        draft.move_column(0, -1);
        draft.move_column(3, 1);
    });
    rig.click("save-board");

    let now = board(&rig, id).columns;
    let names: Vec<_> = now.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["To Do", "Doing", "Waiting", "Done"]);
    assert_eq!(now[2].role, ColumnRole::Review);
    let color = now[2].custom_color_hex.map(|c| c.to_string());
    assert_eq!(color.unwrap().to_lowercase(), "#ff8800");
    assert_eq!(
        [now[0].id, now[1].id, now[3].id],
        [was[0].id, was[1].id, was[2].id]
    );
}

#[test]
fn a_column_or_a_board_without_a_name_cant_be_saved() {
    let mut rig = Rig::new();
    open_board(&mut rig, "Chores");
    edit(&mut rig, |draft| {
        draft.columns[1].name = TextEdit::new("  ")
    });
    assert!(!sheet(&rig).can_save());
    edit(&mut rig, |draft| {
        draft.columns[1].name = TextEdit::new("Doing");
        draft.name = TextEdit::new(" ");
    });
    assert!(!sheet(&rig).can_save());
}

#[test]
fn delete_asks_first() {
    let mut rig = Rig::new();
    let id = open_board(&mut rig, "Chores");
    rig.update(move |app, tx| {
        state(app).starts_at = "delete-board";
        tx.instant();
        tx.scroll_center("delete-board");
    });
    rig.click("delete-board");
    assert!(rig.app().sheet.is_none());
    assert!(matches!(rig.app().dialog, Some(Dialog::DeleteBoard(asked)) if asked == id));
    assert_eq!(board(&rig, id).name, "Chores");
}

// Making one.

#[test]
fn a_new_board_is_named_made_and_shown() {
    let mut rig = Rig::new();
    open_sheet(&mut rig, About::NewBoard);
    assert!(!sheet(&rig).can_save());
    type_in(&mut rig, "Garden");
    rig.click("symbol-leaf");
    rig.click("save-board");

    let id = rig.board("Garden");
    assert_eq!(rig.app().selected, Some(id));
    let made = board(&rig, id);
    assert_eq!(made.symbol, "leaf");
    let names: Vec<_> = made.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["To Do", "Doing", "Done"]);
}

#[test]
fn a_linear_board_gets_the_teams_columns() {
    let mut rig = Rig::new();
    open_sheet(&mut rig, About::NewBoard);
    type_in(&mut rig, "Trail issues");
    rig.update(|app, _| {
        let state = state(app);
        state.draft.kind = Kind::Linear;
        state.linear.teams = fixtures::teams();
        state.linear.projects = fixtures::projects();
    });
    assert!(!sheet(&rig).can_save(), "a team has to be chosen");
    edit(&mut rig, |draft| draft.team = Some("team-trl".into()));
    rig.click("save-board");

    let made = board(&rig, rig.board("Trail issues"));
    assert_eq!(made.linear.unwrap().team_key, "TRL");
    let states: BTreeSet<_> = fixtures::states()
        .into_iter()
        .map(|s| s.state.name)
        .collect();
    let columns: BTreeSet<_> = made.columns.into_iter().map(|c| c.name).collect();
    assert!(columns.is_subset(&states), "{columns:?} of {states:?}");
    assert!(!columns.is_empty());
}

#[test]
fn a_day_board_is_named_after_its_day_until_the_user_names_it() {
    let mut rig = Rig::new();
    open_sheet(&mut rig, About::NewBoard);
    edit(&mut rig, |draft| {
        draft.kind = Kind::DueDay;
        draft.suggest();
    });
    let first = sheet(&rig).draft.name.text.clone();
    assert!(!first.is_empty());
    edit(&mut rig, |draft| {
        draft.day = TextEdit::new("2026-12-11");
        draft.suggest();
    });
    assert_ne!(sheet(&rig).draft.name.text, first);
    edit(&mut rig, |draft| {
        draft.name = TextEdit::new("Friday");
        draft.day = TextEdit::new("2026-12-10");
        draft.suggest();
    });
    assert_eq!(sheet(&rig).draft.name.text, "Friday");
    edit(&mut rig, |draft| draft.day = TextEdit::new("2026-13-40"));
    assert!(!sheet(&rig).can_save(), "that isn't a day");
    edit(&mut rig, |draft| draft.day = TextEdit::new("2026-12-10"));
    rig.click("save-board");

    let id = rig.board("Friday");
    let view = rig.app().view().unwrap();
    assert!(
        view.cards_on(id).count() > 0,
        "it has the tickets due that day"
    );
}

// BoardCreationAndPRLabelsRexTests and T3UIInvarianceTests.

fn choice(cli: RexCli, model: &str) -> RoleDraft {
    RoleDraft {
        cli: Some(cli),
        model: TextEdit::new(model),
    }
}

#[test]
fn a_new_rex_board_keeps_its_models_and_labels_and_a_t3_board_has_nothing_of_rex() {
    let mut rig = Rig::new();
    open_sheet(&mut rig, About::NewBoard);
    edit(&mut rig, |draft| {
        draft.name = TextEdit::new("Rex Board");
        draft.labels = TextEdit::new("ai-generated, rex");
        let agents = &mut draft.agents;
        agents.on = true;
        agents.runtime = RuntimeKind::Rex;
        agents.repo = Some("/tmp/my-repo".to_owned());
        agents.moves_to_review = true;
        agents.removes_clean = true;
        agents.captain = choice(RexCli::Claude, "claude-opus-4-6");
        agents.minion = choice(RexCli::Codex, "gpt-5.4");
        agents.card = choice(RexCli::Agy, "gemini-3.1-pro");
    });
    rig.click("save-board");
    let made = board(&rig, rig.board("Rex Board"));
    let rex = made.rex.unwrap();
    assert_eq!(rex.repo_path, "/tmp/my-repo");
    assert!(rex.auto_remove_clean_worktree);
    assert!(!rex.approve_clove_steps);
    let models = rex.models.unwrap();
    let is = |found: Option<RexCliChoice>, cli, model: &str| {
        let model = Some(model.to_owned());
        assert_eq!(found, Some(RexCliChoice { cli, model }));
    };
    is(models.captain, RexCli::Claude, "claude-opus-4-6");
    is(models.minion, RexCli::Codex, "gpt-5.4");
    is(models.agent, RexCli::Agy, "gemini-3.1-pro");
    assert_eq!(made.pr_labels, ["ai-generated", "rex"]);

    open_sheet(&mut rig, About::NewBoard);
    edit(&mut rig, |draft| {
        draft.name = TextEdit::new("T3 Board");
        draft.labels = TextEdit::new("t3-pr");
        draft.agents.on = true;
        draft.agents.project = Some(T3Project {
            id: "p1".into(),
            title: "App".to_owned(),
            workspace_root: "/tmp/app".to_owned(),
        });
        // Left from before the runtime was switched back.
        draft.agents.repo = Some("/tmp/my-repo".to_owned());
        draft.agents.captain = choice(RexCli::Claude, "claude-opus-4-6");
    });
    rig.click("save-board");
    let made = board(&rig, rig.board("T3 Board"));
    assert_eq!(made.pr_labels, ["t3-pr"]);
    assert!(made.t3.is_some());
    assert!(made.rex.is_none());
    let json = serde_json::to_string(&made).unwrap();
    assert!(!json.contains("\"rex\""), "{json}");
}

#[test]
fn another_runtime_is_asked_about_while_agents_run() {
    let mut rig = Rig::new();
    let trailhead = board(&rig, rig.board("Trailhead"));
    let chores = board(&rig, rig.board("Chores"));
    assert!(trailhead.captain.is_some());
    assert!(has_live_agents(&trailhead, []));
    assert!(!has_live_agents(&chores, []));
    let view = rig.app().view().unwrap();
    let without = Board {
        captain: None,
        minion: None,
        ..trailhead.clone()
    };
    let cards: Vec<_> = view.cards_on(trailhead.id).collect();
    let is_live = |c: &&&Card| c.agent.as_ref().is_some_and(|a| a.is_live());
    let live = cards.iter().filter(is_live).copied();
    assert!(has_live_agents(&without, live));
    let over = cards.iter().filter(|c| !is_live(c)).copied();
    assert!(!has_live_agents(&without, over));

    for slug in ["", "claude-sonnet-4-5"] {
        assert!(is_valid_optional_model(slug), "{slug}");
    }
    for slug in ["--dangerously-skip-permissions", "bad model\n"] {
        assert!(!is_valid_optional_model(slug), "{slug}");
    }

    // On the sheet: nothing changes until the user says yes.
    rig = rig_at("board_settings/switch-runtime");
    assert_eq!(sheet(&rig).draft.agents.runtime, RuntimeKind::T3);
    rig.click("switch-runtime");
    assert_eq!(sheet(&rig).draft.agents.runtime, RuntimeKind::Rex);
    assert!(sheet(&rig).switch.is_none());
    rig = rig_at("board_settings/switch-runtime");
    rig.click("keep-runtime");
    assert_eq!(sheet(&rig).draft.agents.runtime, RuntimeKind::T3);
}

#[test]
fn a_board_on_t3_says_nothing_of_rex_while_rex_is_off() {
    let rig = Rig::new();
    let t3 = board(&rig, rig.board("Trailhead"));
    let mut settings = (*rig.app().settings()).clone();
    assert!(!draft::shows_rex(&settings, Some(&t3)));
    assert!(!draft::shows_rex(&settings, None));
    let rex = Board {
        t3: None,
        rex: Some(RexWorkspace::new("/tmp/core")),
        ..t3.clone()
    };
    assert!(
        draft::shows_rex(&settings, Some(&rex)),
        "it has Rex already"
    );
    settings.rex.enabled = true;
    assert!(draft::shows_rex(&settings, Some(&t3)));

    let t3_words = "Settle T3 threads when cards move to Done";
    assert_eq!(settle_label(RuntimeKind::T3, false), t3_words);
    assert_eq!(settle_label(RuntimeKind::T3, true), t3_words);
    let rex_words = "Settle Rex panes when cards move to Done";
    assert_eq!(settle_label(RuntimeKind::Rex, true), rex_words);

    let rig = rig_at("board_settings/agents");
    let elements = rig.rt.elements();
    let names = elements.iter().flat_map(|e| [&e.text, &e.accessible_name]);
    let mut names = names.flatten();
    assert!(!names.any(|name| name.contains("Rex")));
}

#[test]
fn labels_are_listed_from_the_repo_of_a_card_when_the_board_has_none() {
    let mut rig = Rig::new();
    let id = open_board(&mut rig, "Chores");
    assert!(sheet(&rig).labels.list.is_none(), "no agent opens PRs here");
    rig.click("close-sheet");
    let view = rig.app().view().unwrap();
    let card = view.cards_on(id).next().unwrap().id;
    rig.update(move |app, tx| {
        let rex = CardField::Rex(Some(RexWorkspace::new("/tmp/rex-service")));
        app.apply(CardCommand::Edit(card, vec![rex]), tx);
    });
    open_board(&mut rig, "Chores");
    let (folder, found) = sheet(&rig).labels.list.as_ref().unwrap();
    assert_eq!(folder, std::path::Path::new("/tmp/rex-service"));
    assert!(matches!(found, Some(Ok(_))));
}

#[test]
fn existing_prs_are_labelled_only_by_a_live_app() {
    let mut rig = rig_at("board_settings/labels");
    let before = board(&rig, rig.board("Trailhead")).pr_labels;
    rig.click("label-existing");
    assert!(says(
        &rig,
        "add bug, long gone to the board's open pull requests"
    ));
    assert_eq!(board(&rig, rig.board("Trailhead")).pr_labels, before);

    assert_eq!(labels::reported(0, 0), "No open PRs.");
    assert_eq!(labels::reported(1, 0), "Labelled 1 PR.");
    assert_eq!(labels::reported(2, 1), "Labelled 2 PRs, 1 failed.");
}

#[test]
fn a_new_boards_captain_starts_only_in_a_live_app() {
    let mut rig = Rig::new();
    open_sheet(&mut rig, About::NewBoard);
    rig.update(|app, _| {
        let state = state(app);
        state.linear.teams = fixtures::teams();
        let draft = &mut state.draft;
        draft.name = TextEdit::new("Trail issues");
        draft.kind = Kind::Linear;
        draft.team = Some("team-trl".into());
        draft.starts_captain = true;
        draft.agents.on = true;
        draft.agents.project = fixtures::t3_projects().into_iter().next();
    });
    rig.click("save-board");
    assert!(says(&rig, "start a captain and a minion on the new board"));
    assert!(board(&rig, rig.board("Trail issues")).captain.is_none());

    let why = CrewError::NowhereToWork;
    let (title, _) = save::captain_trouble(Some(&why), Some(&why)).unwrap();
    assert_eq!(title, "Made the board, but the captain didn't start");
    let (title, _) = save::captain_trouble(None, Some(&why)).unwrap();
    assert_eq!(title, "Started the captain without a minion");
    assert_eq!(save::captain_trouble(None, None), None);
}

#[test]
fn a_day_board_takes_over_rex_from_the_misc_board_and_keeps_what_was_picked() {
    let mut rig = Rig::new();
    let picks = |cli, model: &str| {
        let model = Some(model.to_owned());
        Some(RexCliChoice { cli, model })
    };
    let captain = picks(RexCli::Claude, "claude-opus-4-6");
    let minion = picks(RexCli::Codex, "gpt-5.4");
    let agent = picks(RexCli::Agy, "gemini-3.1-pro");
    let misc = RexWorkspace {
        models: Some(ByRole {
            captain: captain.clone(),
            minion: minion.clone(),
            agent: picks(RexCli::Claude, "claude-sonnet-4-5"),
        }),
        ..RexWorkspace::new("/tmp/rex-repo")
    };
    rig.update(move |app, tx| {
        let draft = BoardDraft {
            name: "Misc".to_owned(),
            columns: ColumnsDraft::These(vec![("To Do".to_owned(), ColumnRole::Todo)]),
            fields: vec![BoardField::Rex(Some(misc))],
        };
        app.apply(BoardCommand::Create(Box::new(draft)), tx);
    });
    let plan = |rig: &mut Rig, name: &str, day: &str, own: bool| {
        open_sheet(rig, About::NewBoard);
        let (name, day) = (TextEdit::new(name), TextEdit::new(day));
        edit(rig, |draft| {
            draft.kind = Kind::DueDay;
            draft.name = name;
            draft.day = day;
            if own {
                draft.agents.on = true;
                draft.agents.runtime = RuntimeKind::Rex;
                draft.agents.repo = Some("/tmp/rex-repo".to_owned());
                draft.agents.card = choice(RexCli::Agy, "gemini-3.1-pro");
            }
        });
        rig.click("save-board");
    };
    plan(&mut rig, "Friday", "2026-12-11", false);
    let friday = board(&rig, rig.board("Friday")).rex.unwrap();
    assert_eq!(friday.repo_path, "/tmp/rex-repo");
    assert_eq!(friday.models.unwrap().captain, captain);

    plan(&mut rig, "Saturday", "2026-12-12", true);
    let models = board(&rig, rig.board("Saturday")).rex.unwrap().models;
    let models = models.unwrap();
    assert_eq!(
        (models.captain, models.minion, models.agent),
        (captain, minion, agent)
    );
}

// The repo.

fn repo(path: &str) -> LocalRepo {
    LocalRepo {
        path: path.to_owned(),
        title: "Kettle".to_owned(),
        default_branch: "main".to_owned(),
        uses_clove: false,
    }
}

#[test]
fn a_folder_that_is_no_repo_is_refused_in_the_sheet_and_a_repo_is_remembered() {
    let mut rig = Rig::new();
    open_board(&mut rig, "Chores");
    let folder = tempfile::tempdir().unwrap();
    let refused = Outside::Demo.local_repo(folder.path());
    let Err(Refused::Because(why)) = &refused else {
        panic!("an empty folder is no repo");
    };
    assert_eq!(why, "Selected folder is not a git repository.");
    rig.update(|app, tx| {
        let asked = state(app).ask();
        agents::add_repo(app, asked, refused, tx);
    });
    assert!(sheet(&rig).repo_error.is_some());
    assert!(rig.app().settings().rex.local_repos.is_empty());

    rig.update(|app, tx| {
        let asked = state(app).ask();
        agents::add_repo(app, asked, Ok(repo("/demo/kettle")), tx);
    });
    assert!(sheet(&rig).repo_error.is_none());
    let picked = sheet(&rig).draft.agents.repo.as_deref();
    assert_eq!(picked, Some("/demo/kettle"));
    assert_eq!(rig.app().settings().rex.local_repos.len(), 1);
}

/// Whether the window says this anywhere.
fn says(rig: &Rig, words: &str) -> bool {
    let elements = rig.rt.elements();
    let texts = elements
        .iter()
        .flat_map(|e| [&e.text, &e.label, &e.accessible_name]);
    texts.flatten().any(|text| text.contains(words))
}

#[test]
fn t3s_clove_file_is_only_written_by_a_live_app() {
    let mut rig = Rig::new();
    let id = open_board(&mut rig, "Trailhead");
    edit(&mut rig, |draft| {
        draft.agents.t3_clove = Some(false);
        draft.symbol = "car".to_owned();
    });
    rig.click("save-board");
    assert!(rig.app().sheet.is_none());
    assert_eq!(board(&rig, id).symbol, "car", "the board itself is saved");
    let words = "take Clove out of t3.json in ~/code/trailhead";
    assert!(says(&rig, words), "a notice says what it would do");
}

// Pictures.

/// One red pixel.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xde, 0, 0, 0, 0x0c, 0x49, 0x44, 0x41, 0x54, 8,
    0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0, 0, 3, 1, 1, 0, 0x18, 0xdd, 0x8d, 0xb0, 0, 0, 0, 0, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn a_picked_picture_becomes_the_icon_and_other_files_are_refused() {
    let mut rig = Rig::new();
    let id = open_board(&mut rig, "Chores");
    edit(&mut rig, |draft| draft.icon = IconKind::Image);
    let folder = tempfile::tempdir().unwrap();
    let (good, bad) = (folder.path().join("a.png"), folder.path().join("b.png"));
    std::fs::write(&good, PNG).unwrap();
    std::fs::write(&bad, "not a picture").unwrap();

    rig.update(move |app, tx| general::read_picture(app, bad, tx));
    assert!(sheet(&rig).pictures.error.is_some());
    assert!(sheet(&rig).draft.new_picture.is_none());
    rig.update(move |app, tx| general::read_picture(app, good, tx));
    assert!(sheet(&rig).pictures.error.is_none());
    rig.click("save-board");

    let icon = board(&rig, id).icon;
    let Some(BoardIcon::Image { file_name }) = icon else {
        panic!("{icon:?} is no picture");
    };
    let files = rig.app().engine().unwrap().files().clone();
    assert_eq!(
        std::fs::read(files.icon_path(&file_name).unwrap()).unwrap(),
        PNG
    );
}

#[test]
fn a_picture_is_downloaded_only_by_a_live_app() {
    let mut rig = Rig::new();
    open_board(&mut rig, "Chores");
    edit(&mut rig, |draft| {
        draft.icon = IconKind::Image;
        draft.picture_url = TextEdit::new("https://example.com/icon.png");
    });
    rig.click("fetch-picture");
    let notice = Refused::dry_run("download https://example.com/icon.png");
    assert_eq!(sheet(&rig).pictures.error, Some(notice));
    assert!(sheet(&rig).draft.new_picture.is_none());
}

#[test]
fn an_answer_for_an_earlier_opening_is_dropped() {
    let mut rig = Rig::new();
    open_board(&mut rig, "Chores");
    let asked = {
        let mut asked = 0;
        rig.update(|app, _| asked = state(app).ask());
        asked
    };
    rig.click("close-sheet");
    open_board(&mut rig, "Trailhead");
    rig.update(move |app, _| general::take_picture(app, asked, Ok(PNG.to_vec())));
    assert!(sheet(&rig).draft.new_picture.is_none());
}

#[test]
fn the_last_emoji_typed_is_the_one() {
    let last = |text| emoji(text);
    assert_eq!(last("🏠🚀").as_deref(), Some("🚀"));
    assert_eq!(last("👩‍🚀").as_deref(), Some("👩‍🚀"), "one drawn from two");
    assert_eq!(last("🇳🇱🇧🇪").as_deref(), Some("🇧🇪"));
    assert_eq!(last("👍🏽").as_deref(), Some("👍🏽"));
    assert_eq!(last("abc"), None);
    assert_eq!(last(""), None);
}

// Worktrees.

#[test]
fn only_clean_trees_of_our_own_are_picked_at_first() {
    let mut trees = Trees::default();
    trees.take(fixtures::trees());
    let names = |trees: &Trees| -> Vec<_> { trees.chosen().iter().map(|t| t.name()).collect() };
    assert_eq!(names(&trees), ["feat/offline-tiles"]);
    let untracked = fixtures::trees().into_iter().find(|t| !t.is_tracked);
    let untracked = untracked.unwrap();
    assert!(!trees.can_pick(&untracked));
    trees.allow_untracked(true);
    assert!(trees.can_pick(&untracked));
    trees.picked.insert(untracked.path);
    assert_eq!(trees.chosen().len(), 2);
    trees.allow_untracked(false);
    assert_eq!(names(&trees), ["feat/offline-tiles"]);

    let gone = trees.chosen()[0].path.clone();
    let kept = fixtures::trees()
        .into_iter()
        .find(|t| t.path != gone)
        .unwrap();
    trees.swept(&SweepResult {
        removed: vec![gone],
        skipped: vec![SweepIssue {
            path: kept.path.clone(),
            branch: kept.branch.clone(),
            reason: "2 uncommitted changes".to_owned(),
        }],
        failed: Vec::new(),
        freed_bytes: 88_000_000,
    });
    assert_eq!(
        trees.done.as_deref(),
        Some("Removed 1 clean worktree (88 MB reclaimed).")
    );
    let warning = trees.warning.clone().unwrap();
    assert!(
        warning.starts_with("Kept 1 worktree after revalidation: "),
        "{warning}"
    );
    assert_eq!(trees.found.unwrap().len(), fixtures::trees().len() - 1);
}

/// The first reason alone would hide a private file until the others are gone.
#[test]
fn a_kept_tree_says_every_reason() {
    let folder = tempfile::tempdir().unwrap();
    let repo = folder.path().join("trailhead");
    let worktree = folder.path().join("trailhead.worktrees/share-links");
    for folder in [&repo, &worktree] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(worktree.join(".env"), "KEY=1").unwrap();
    let list = format!(
        "worktree {}\nHEAD 41e8ac73f785\nbranch refs/heads/feat/share-links\n",
        worktree.display()
    );
    let runner = FakeRunner::new(move |call| {
        let has = |word: &str| call.args_text().iter().any(|arg| arg == word);
        Ok(Output::ok(match call.tool {
            Tool::Gh => "[]",
            Tool::Git if has("list") && has("worktree") => list.as_str(),
            Tool::Git if has("status") => "!! .env\0",
            Tool::Git if has("rev-list") => "0",
            Tool::Git if has("--git-common-dir") || has("--git-dir") => "/",
            _ => "",
        }))
    });
    let worktrees = Worktrees::new(Arc::new(runner), folder.path());
    let found = worktrees.discover(&repo, &BTreeMap::new(), &[]);
    let kept: Vec<_> = found.into_iter().map(|c| Tree::from(c).kept).collect();
    let words =
        "Ignored file not saved anywhere else: .env; No PR found for branch feat/share-links";
    assert_eq!(kept, [Some(words.to_owned())]);
}

#[test]
fn a_sweep_is_only_for_a_live_app() {
    let mut rig = rig_at("board_settings/worktrees");
    let before = sheet(&rig).trees.found.as_ref().unwrap().len();
    rig.click("sweep-worktrees");
    assert_eq!(sheet(&rig).trees.found.as_ref().unwrap().len(), before);
    let refused = sheet(&rig).trees.refused.as_ref();
    assert!(matches!(refused, Some(Refused::DryRun(_))), "{refused:?}");
}

#[test]
fn sizes_read_as_the_finder_says_them() {
    let said = [
        (None, "—"),
        (Some(12), "12 bytes"),
        (Some(4_200), "4 KB"),
        (Some(88_000_000), "88 MB"),
        (Some(1_250_000_000), "1.25 GB"),
    ];
    for (bytes, words) in said {
        assert_eq!(size(bytes), words);
    }
}

/// In a window the sheet is drawn before anybody knows whether Linear is connected.
#[test]
fn a_new_linear_board_gets_its_teams_when_the_look_around_ends_late() {
    let project = fixtures::my_projects().remove(1);
    let team = project.teams[0].id.clone();
    let prefill = Prefill {
        name: project.name,
        team: team.clone(),
        project: project.id.clone(),
        t3: None,
        rex: None,
    };
    let suggested = About::NewBoardFor(Box::new(prefill));
    for (about, chosen) in [
        (suggested, Some((team, project.id))),
        (About::NewBoard, None),
    ] {
        let mut rig = Rig::new();
        let mut asked = 0;
        let of = about.clone();
        rig.update(|app, _| {
            let mut state = fresh(app, Some(of), 0);
            state.draft.kind = Kind::Linear;
            asked = state.ask();
            app.screens.insert(state);
        });
        open_sheet(&mut rig, about);
        assert!(rig.rt.find("on-teams").is_some() || rig.rt.find("linear-team").is_some());
        assert!(sheet(&rig).linear.teams.is_empty());

        rig.update(|app, tx| {
            let outside = Outside::of(app);
            let found = (outside.workspaces(), outside.has_linear());
            looked_around(app, asked, found, tx);
        });
        let state = sheet(&rig);
        assert_eq!(state.linear.teams, fixtures::teams());
        let of_draft = state.draft.team.clone().zip(state.draft.project.clone());
        assert_eq!(of_draft, chosen);
    }
}

// Every state.

#[test]
fn every_control_has_a_name_and_is_reached_with_tab() {
    for name in scenes_of("board_settings") {
        let scene = format!("board_settings/{name}");
        let mut rig = rig_at(&scene);
        check_keyboard(&mut rig, "sheet", &scene);
    }
}

#[test]
fn how_each_state_looks() {
    for name in scenes_of("board_settings") {
        golden("board_settings", name);
    }
}

/// `RexPerformanceSweepTests`' budget for opening this sheet: 100 ms, here with the layout. The fastest of up to thirty
/// counts. `cargo test --release -p clawban-mac within_its_budget -- --ignored`
#[test]
#[ignore = "measures time, which a busy machine spoils"]
fn the_sheet_opens_within_its_budget() {
    const BUDGET: Duration = Duration::from_millis(100);
    let mut rig = Rig::new();
    let mut took = Vec::new();
    for _ in 0..30 {
        let start = SystemClock.instant();
        open_board(&mut rig, "Trailhead");
        took.push(SystemClock.instant() - start);
        if took.last() <= Some(&BUDGET) {
            println!("the sheet opened after {took:.1?}");
            return;
        }
        rig.click("close-sheet");
    }
    panic!("no opening kept to {BUDGET:?}: {took:?}");
}

/// A dialog that ends when the sheet is open for another board says nothing there.
#[test]
fn a_dialog_that_fails_says_so_only_in_the_sheet_that_asked() {
    let asks: [fn(&mut AppState, &mut Tx); 2] = [agents::pick_repo, general::choose_picture];
    for ask in asks {
        for is_reopened in [false, true] {
            let mut rig = Rig::new();
            open_board(&mut rig, "Chores");
            let trailhead = rig.board("Trailhead");
            // While one dialog is open, asking for another fails.
            rig.update(ask);
            rig.update(|app, tx| {
                ask(app, tx);
                if is_reopened {
                    let asked = state(app).ask();
                    let other = fresh(app, Some(About::Board(trailhead)), asked);
                    *state(app) = other;
                }
            });
            let sheet = sheet(&rig);
            let says_so = sheet.repo_error.is_some() || sheet.pictures.error.is_some();
            assert_eq!(says_so, !is_reopened);
        }
    }
}
