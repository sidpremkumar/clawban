use std::path::Path;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::Card;
use clawban_engine::outbound::Act;
use clawban_engine::ports::Openable;
use clawban_engine::ports::fakes::FakeLookups;
use clawban_integrations::t3::models::OptionValue;
use clawban_store::settings::local_repos::LocalRepo;
use rune::Key;

use super::files::message_text;
use super::model::on_offer;
use super::sources::abbreviated;
use super::state::{NewSession, Projects, has_prompt_or_files};
use crate::screens::bridge::outside;
use crate::screens::bridge::tests::{
    CMD, NONE, focus, has, settle, tab_reaches_everything, type_text,
};
use crate::screens::card::ticket::scenes::syncing_board;
use crate::screens::settings::outside::Refused;
use crate::shell::command::Command;
use crate::testing::Rig;

fn open_in(mut rig: Rig) -> Rig {
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    rig.run(Command::NewTask);
    settle(&mut rig);
    rig
}

pub(super) fn open() -> Rig {
    open_in(Rig::new())
}

fn sheet(rig: &Rig) -> &NewSession {
    rig.app().new_session().unwrap()
}

fn cards(rig: &Rig) -> Vec<Card> {
    let view = rig.app().view().unwrap();
    view.cards_on(rig.board("Trailhead")).cloned().collect()
}

pub(super) fn set_prompt(rig: &mut Rig, prompt: &str) {
    rig.update(|app, _| app.new_session_mut().draft.set(prompt));
}

/// The agent whose chat is open beside the board.
fn chat_on(rig: &Rig) -> Option<clawban_domain::ids::CardId> {
    let panels = &rig.app().ui().boards.captain_panels;
    panels.get(&rig.board("Trailhead"))?.agent_card
}

/// Starts the session, and gives its card.
fn start(rig: &mut Rig) -> Card {
    let before = cards(rig);
    rig.key(Key::Enter, CMD);
    settle(rig);
    assert!(rig.app().sheet.is_none());
    let mut new = cards(rig);
    new.retain(|card| before.iter().all(|b| b.id != card.id));
    assert_eq!(new.len(), 1);
    new.remove(0)
}

/// `QuickTaskTests.testQuickTaskAllowsAttachmentsWithoutTypedPrompt`
#[test]
fn files_alone_are_enough_to_start() {
    assert!(!has_prompt_or_files("  \n", 0));
    assert!(has_prompt_or_files("  \n", 1));
    assert!(has_prompt_or_files("Fix the map", 0));
}

#[test]
fn the_prompt_names_each_file() {
    let (picture, log) = (Path::new("/a/shot.PNG"), Path::new("/a/run.log"));
    assert_eq!(message_text(" Fix it \n", []), "Fix it");
    let one = message_text("", [picture]);
    assert!(
        one.starts_with("Please look at the attached image.\n\n"),
        "{one}"
    );
    assert!(one.contains("/a/shot.PNG"));
    let both = message_text("", [picture, log]);
    assert!(
        both.starts_with("Please look at the attached files.\n\n"),
        "{both}"
    );
    assert!(both.contains("/a/run.log"));
    assert!(message_text("Fix it", [log]).starts_with("Fix it\n\n"));
}

#[test]
fn a_session_makes_a_card_and_says_nothing_was_started() {
    let mut rig = open();
    assert_eq!(focus(&rig), "composer");
    type_text(&mut rig, "Show the snow depth on the trail page");
    let card = start(&mut rig);
    assert_eq!(card.title, "Show the snow depth on the trail page");
    assert!(card.hands_off);
    assert!(card.t3.is_some());
    assert!(card.agent.is_none());
    assert!(has(&rig, "start an agent in T3 Code"));
}

#[test]
fn without_live_the_gate_holds_the_start_back() {
    let mut rig = open_in(outside::rig());
    type_text(&mut rig, "Show the snow depth");
    let card = start(&mut rig);
    let held = outside::withheld(&rig);
    assert!(
        held.iter()
            .any(|act| matches!(act, Act::Start { card: Some(id), .. } if *id == card.id)),
        "{held:?}"
    );
    assert!(has(&rig, "start an agent in T3 Code"));
    let agent = cards(&rig)
        .into_iter()
        .find(|c| c.id == card.id)
        .unwrap()
        .agent;
    assert!(agent.is_none());
}

#[test]
fn an_empty_prompt_starts_nothing() {
    let mut rig = open();
    let before = cards(&rig).len();
    rig.key(Key::Enter, CMD);
    assert!(rig.app().sheet.is_some());
    assert_eq!(cards(&rig).len(), before);
}

#[test]
fn a_slash_finds_a_skill_and_tab_puts_it_in() {
    let mut rig = open();
    type_text(&mut rig, "/re");
    settle(&mut rig);
    assert!(has(&rig, "/review-pr"));
    rig.key(Key::Down, NONE);
    rig.key(Key::Tab, NONE);
    assert_eq!(sheet(&rig).draft.markdown(), "/release-notes ");
    assert_eq!(focus(&rig), "composer");
}

#[test]
fn escape_closes_the_skills_first_and_then_the_sheet() {
    let mut rig = open();
    type_text(&mut rig, "/re");
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    assert!(rig.app().sheet.is_some());
    assert!(!has(&rig, "/review-pr"));
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    assert!(rig.app().sheet.is_none());
}

#[test]
fn the_model_and_how_hard_it_thinks_are_picked_from_menus() {
    let mut rig = open();
    set_prompt(&mut rig, "Show the snow depth");
    assert!(
        sheet(&rig).picked_model().is_none(),
        "T3's default until picked"
    );
    rig.click("pick-model-button");
    settle(&mut rig);
    rig.click("pick-model-1");
    settle(&mut rig);
    let picked = sheet(&rig).picked_model().unwrap();
    assert_eq!(picked.model.model, "claude-sonnet-5-5");
    assert!(sheet(&rig).open.is_none());

    rig.click("pick-reasoning-button");
    settle(&mut rig);
    rig.click("pick-reasoning-0");
    settle(&mut rig);
    let options = &sheet(&rig).shown_model().unwrap().options;
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].id, "effort");
    assert_eq!(options[0].value, OptionValue::Choice("low".to_owned()));
    let start = sheet(&rig).start_options();
    assert_eq!(start.model.unwrap().model, "claude-sonnet-5-5");
    assert_eq!(&start.options, options, "the agent starts with them");

    // Its first line goes back to the default.
    rig.click("pick-model-button");
    settle(&mut rig);
    rig.click("pick-model-0");
    assert!(sheet(&rig).picked_model().is_none());
    assert!(sheet(&rig).start_options().options.is_empty());
}

#[test]
fn a_hidden_model_is_only_offered_while_it_is_in_use() {
    let mut providers = FakeLookups::sample().models;
    let hidden = providers[0].models[1].clone();
    providers[0].models[1].hidden = true;
    assert_eq!(on_offer(&providers, None)[0].1.len(), 1);
    let used = clawban_domain::board::workspace::ThreadModel {
        provider: providers[0].id.clone(),
        model: hidden.slug,
    };
    assert_eq!(on_offer(&providers, Some(&used))[0].1.len(), 2);
    providers[0].models.clear();
    assert!(on_offer(&providers, None).is_empty());
}

#[test]
fn another_project_is_picked_for_the_card() {
    let mut rig = open();
    set_prompt(&mut rig, "Show the snow depth");
    rig.click("pick-project-button");
    settle(&mut rig);
    rig.click("pick-project-1");
    settle(&mut rig);
    let card = start(&mut rig);
    assert_eq!(card.t3.unwrap().project_title, "trailhead-api");
}

#[test]
fn the_switches_change_the_session() {
    let mut rig = open();
    rig.update(|app, _| syncing_board(app));
    set_prompt(&mut rig, "Show the snow depth");
    let worktree = sheet(&rig).worktree;
    rig.click("session-worktree");
    assert_eq!(sheet(&rig).worktree, !worktree);
    rig.click("session-hands-off");
    rig.click("session-ticket");
    let ticket = sheet(&rig).ticket.unwrap();
    rig.click("session-labels");
    settle(&mut rig);
    rig.update(|app, _| app.new_session_mut().label_name = rune::TextEdit::new("snow"));
    rig.update(|_, tx| tx.focus("session-label-name", false));
    rig.key(Key::Enter, NONE);
    let labels = sheet(&rig).labels.clone().unwrap();
    assert!(labels.iter().any(|label| label == "snow"), "{labels:?}");
    let card = start(&mut rig);
    assert!(!card.hands_off);
    let view = rig.app().view().unwrap();
    let board = view.board(rig.board("Trailhead")).unwrap();
    assert_eq!(card.agent_pr_labels(board), labels);
    assert_eq!(board.create_ticket_for_sessions, ticket);
}

fn linked(card: &Card) -> Option<&str> {
    card.linear_issue().map(|issue| issue.identifier.as_str())
}

/// The card as it is now: a ticket is linked once the agent was started.
fn now(rig: &Rig, card: &Card) -> Card {
    rig.app().view().unwrap().card(card.id).unwrap().clone()
}

#[test]
fn a_ticket_the_prompt_names_is_linked_instead_of_a_new_one() {
    let mut rig = open();
    rig.update(|app, _| syncing_board(app));
    let remembers = |rig: &Rig| {
        let view = rig.app().view().unwrap();
        let board = view.board(rig.board("Trailhead")).unwrap();
        board.create_ticket_for_sessions
    };
    let before = remembers(&rig);
    assert!(rig.says("Create Linear ticket"));
    set_prompt(&mut rig, "Fix trl-301, the chart jumps");
    settle(&mut rig);
    assert!(rig.says("Link this card to TRL-301"));
    assert!(!rig.says("Create Linear ticket"));
    let card = start(&mut rig);
    let card = now(&rig, &card);
    assert_eq!(linked(&card), Some("TRL-301"));
    assert!(card.linear.is_some(), "it syncs");
    assert_eq!(card.title, "Elevation chart jumps on short trails");
    assert_eq!(remembers(&rig), before);

    // The ticket has a card now.
    rig.run(Command::NewTask);
    settle(&mut rig);
    set_prompt(&mut rig, "More on TRL-301");
    settle(&mut rig);
    assert!(!rig.says("Link this card to TRL-301"));
    assert!(rig.says("Create Linear ticket"));
}

#[test]
fn on_a_board_of_the_users_own_a_named_ticket_is_a_reference() {
    let mut rig = open();
    set_prompt(&mut rig, "Fix TRL-301, the chart jumps");
    settle(&mut rig);
    let card = start(&mut rig);
    let card = now(&rig, &card);
    assert_eq!(linked(&card), Some("TRL-301"));
    assert!(card.linear.is_none());
    assert_eq!(card.title, "Fix TRL-301, the chart jumps");
}

#[test]
fn a_named_ticket_is_left_alone_when_the_user_says_so() {
    let mut rig = open();
    rig.update(|app, _| syncing_board(app));
    set_prompt(&mut rig, "Fix TRL-301, the chart jumps");
    settle(&mut rig);
    rig.click("session-link");
    settle(&mut rig);
    assert!(rig.says("Create Linear ticket"), "it can be made then");
    let card = start(&mut rig);
    assert_eq!(linked(&now(&rig, &card)), None);

    // Nobody without Linear is asked.
    rig.run(Command::NewTask);
    settle(&mut rig);
    set_prompt(&mut rig, "Fix TRL-301, the chart jumps");
    rig.update(|app, _| app.new_session_mut().has_linear = false);
    assert!(!rig.says("Link this card to TRL-301"));
}

#[test]
fn a_ticket_that_cannot_be_linked_is_told_and_the_session_stays() {
    let mut rig = open();
    set_prompt(&mut rig, "Fix TRL-999, whatever it was");
    settle(&mut rig);
    let card = start(&mut rig);
    assert_eq!(linked(&now(&rig, &card)), None);
    assert!(has(&rig, "Couldn't link TRL-999: "));
}

#[test]
fn a_similar_session_can_be_opened_or_hidden() {
    let mut rig = open();
    set_prompt(&mut rig, "Save trails to a wishlist");
    settle(&mut rig);
    assert!(has(&rig, "Similar sessions in progress"));
    rig.click("suggestions-hide");
    settle(&mut rig);
    assert!(!has(&rig, "Similar sessions in progress"));
}

#[test]
fn a_pasted_pull_request_goes_to_the_session_that_has_it() {
    let mut rig = open();
    let all = cards(&rig);
    let with_pr = |card: &&Card| {
        let agent = card.agent.as_ref();
        agent.is_some_and(|agent| !agent.pull_requests.is_empty())
    };
    let card = all.iter().find(with_pr).unwrap();
    let url = card.agent.as_ref().unwrap().pull_requests[0].url.clone();
    set_prompt(&mut rig, &url);
    settle(&mut rig);
    assert!(has(&rig, "This PR already has a session"));
    assert!(has(&rig, "Open Session"));
    rig.key(Key::Enter, CMD);
    settle(&mut rig);
    assert!(rig.app().sheet.is_none());
    assert_eq!(chat_on(&rig), Some(card.id));
    assert_eq!(cards(&rig).len(), all.len());
}

#[test]
fn attached_files_are_copied_and_go_with_a_closed_sheet() {
    let mut rig = open();
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("report.txt");
    std::fs::write(&own, "snow").unwrap();
    let gone = folder.path().join("gone.txt");
    rig.update(|app, tx| app.attach_files(vec![own.clone(), gone], tx));
    settle(&mut rig);
    let copy = sheet(&rig).files[0].path.clone();
    assert_eq!(sheet(&rig).files.len(), 1);
    assert!(copy.starts_with(rig.app().place.root.path().join("attachments")));
    assert!(copy.ends_with("report.txt"));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "snow");
    assert!(has(&rig, "Couldn't attach gone.txt"));
    assert!(sheet(&rig).can_start());
    rig.update(|app, tx| app.open_attached(0, tx));
    let expected = Openable::File(copy.clone());
    assert_eq!(rig.fakes().opener.opened(), [expected]);

    rig.click("close-sheet");
    settle(&mut rig);
    assert!(!copy.exists());
    assert!(own.exists(), "the user's own file stays");
}

#[test]
fn a_started_session_keeps_its_files() {
    let mut rig = open();
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("report.txt");
    std::fs::write(&own, "snow").unwrap();
    rig.update(|app, tx| app.attach_files(vec![own], tx));
    let copy = sheet(&rig).files[0].path.clone();
    let card = start(&mut rig);
    assert!(card.notes.contains(copy.to_str().unwrap()));
    assert!(copy.exists());
}

#[test]
fn a_rex_session_works_in_a_repo_with_a_model_of_its_cli() {
    let mut rig = open();
    set_prompt(&mut rig, "Show the snow depth");
    rig.update(|app, tx| {
        app.pick_runtime(RuntimeKind::Rex, tx);
        app.new_session_mut().rex = None;
    });
    assert!(!sheet(&rig).can_start());
    rig.update(|app, tx| {
        let repo = clawban_domain::board::workspace::RexWorkspace::new("/demo/trailhead");
        app.pick_repo(repo, tx);
        app.new_session_mut().rex_model = rune::TextEdit::new("not a model");
    });
    assert!(!sheet(&rig).can_start());
    rig.update(|app, _| app.new_session_mut().rex_model = rune::TextEdit::new("opus"));
    let card = start(&mut rig);
    let agent = card.rex.unwrap().models.unwrap().agent.unwrap();
    assert_eq!(agent.model.as_deref(), Some("opus"));
    assert!(has(&rig, "start an agent in Rex"));
}

#[test]
fn it_says_why_there_is_no_project() {
    let mut rig = open();
    for (projects, says) in [
        (Projects::NoT3, "T3 Code's CLI isn't installed"),
        (Projects::Found(Vec::new()), "No T3 Code projects found."),
        (Projects::Failed("locked".to_owned()), "locked"),
        (Projects::Loading, "Reading T3 Code's projects…"),
    ] {
        rig.update(|app, _| {
            let new = app.new_session_mut();
            (new.projects, new.t3) = (projects, None);
        });
        settle(&mut rig);
        assert!(has(&rig, says), "{says}");
        assert!(!sheet(&rig).can_start());
    }
}

#[test]
fn a_path_is_shown_from_the_users_folder() {
    let home = Path::new("/home/someone");
    assert_eq!(abbreviated("/home/someone/code/app", home), "~/code/app");
    assert_eq!(abbreviated("/home/someone", home), "~");
    assert_eq!(
        abbreviated("/home/someone-else", home),
        "/home/someone-else"
    );
}

#[test]
fn every_control_is_reached_with_tab_and_has_a_name() {
    let mut rig = open();
    set_prompt(&mut rig, "Show the snow depth");
    rig.click("session-labels");
    settle(&mut rig);
    rig.update(|_, tx| tx.focus("composer", false));
    let visited = tab_reaches_everything(&mut rig);
    for key in [
        "pick-project-button",
        "pick-model-button",
        "pick-reasoning-button",
        "session-worktree",
        "session-hands-off",
        "session-start",
    ] {
        assert!(visited.iter().any(|v| v == key), "{key}: {visited:?}");
    }
}

/// As in Swift, where a folder chosen here is registered like one added in Settings.
#[test]
fn a_chosen_folder_is_remembered_with_what_clove_says_of_it() {
    let mut rig = open();
    rig.update(|app, tx| app.pick_runtime(RuntimeKind::Rex, tx));
    let why = "Selected folder is not a git repository.";
    rig.update(move |app, tx| app.got_repo(Err(Refused::because(why)), tx));
    assert_eq!(sheet(&rig).rex_error.as_deref(), Some(why));
    let kettle = LocalRepo {
        path: "/demo/kettle".to_owned(),
        title: "kettle".to_owned(),
        default_branch: "trunk".to_owned(),
        uses_clove: true,
    };
    let repo = kettle.clone();
    rig.update(move |app, tx| app.got_repo(Ok(repo), tx));
    let new = sheet(&rig);
    let rex = new.rex.as_ref().unwrap();
    assert_eq!(rex.repo_path, kettle.path);
    assert_eq!((rex.base_branch.as_str(), rex.use_clove), ("trunk", true));
    assert_eq!(new.rex_error, None);
    assert!(rig.app().settings().rex.local_repos.contains(&kettle));
}
