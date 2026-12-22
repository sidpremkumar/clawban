//! What the user can choose before an agent starts, and that it starts with that.

use clawban_domain::agent_runtime::{RuntimeKind, StartIn};
use clawban_domain::board::workspace::OptionValue;
use clawban_domain::card::Card;
use clawban_domain::ids::CardId;
use clawban_engine::command::SettingsCommand;
use clawban_engine::ports::fakes::{FakeLookups, SampleLinear};
use clawban_store::settings::local_repos::LocalRepo;
use rune::{Key, PopupEntry, TextEdit};

use super::hands::{BROKEN_KEYS, live_rig, live_rig_with, with_broken_keys};
use super::parts::key;
use super::state::Draft;
use super::{model, place, scenes};
use crate::screens::board::menus::Menu;
use crate::screens::bridge::tests::{NONE, has, settle, tab_reaches_everything};
use crate::screens::settings::outside::Refused;
use crate::testing::Rig;

const IDLE: &str = "Share a trip by read-only link";
const CHORE: &str = "Fix the leaky kitchen tap";

/// The card with its start options open.
fn show(rig: &mut Rig, title: &'static str) -> CardId {
    rig.update(move |app, _| {
        let id = scenes::open(app, title).unwrap();
        app.card_panel_mut(id).start.options_open = true;
    });
    settle(rig);
    rig.app().card.unwrap()
}

fn card(rig: &Rig, id: CardId) -> Card {
    rig.app().view().unwrap().card(id).unwrap().clone()
}

fn words(menu: &Menu) -> Vec<String> {
    let entries = menu.menu.entries.iter();
    let words = entries.filter_map(|entry| match entry {
        PopupEntry::Item(item) => Some(item.title.clone()),
        _ => None,
    });
    words.collect()
}

/// Takes the entry with these words from the menu under a button.
fn choose(rig: &mut Rig, button: &str, menu: &Menu, title: &str) {
    let at = words(menu).iter().position(|each| each == title).unwrap();
    rig.click(button);
    rig.rt.resolve_popup(Some(&at.to_string())).unwrap();
    rig.frames();
}

fn models(rig: &Rig, id: CardId) -> Menu {
    model::models(&rig.app().card_panel(id).unwrap().start)
}

fn is_disabled(rig: &Rig, key: &str) -> bool {
    let elements = rig.rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no {key}")).disabled
}

fn set_rex(rig: &mut Rig) {
    rig.update(|app, tx| {
        let mut rex = app.settings().rex.clone();
        rex.enabled = true;
        app.apply(SettingsCommand::Rex(Box::new(rex)), tx);
    });
}

fn repo() -> LocalRepo {
    LocalRepo {
        path: "/demo/tap".to_owned(),
        title: "tap".to_owned(),
        default_branch: "trunk".to_owned(),
        uses_clove: false,
    }
}

#[test]
fn the_agent_starts_with_the_model_and_reasoning_that_are_picked() {
    let (mut rig, written) = live_rig();
    let id = show(&mut rig, IDLE);
    assert!(
        has(&rig, "Claude Sonnet 5.5"),
        "the project's own to begin with"
    );
    let menu = models(&rig, id);
    assert_eq!(words(&menu), ["Claude Opus 5.5", "Claude Sonnet 5.5"]);
    choose(&mut rig, &key("model", id), &menu, "Claude Opus 5.5");
    assert!(has(&rig, "Claude Opus 5.5"));
    let menu = models(&rig, id);
    assert_eq!(words(&menu)[0], "Use default (Claude Sonnet 5.5)");
    let menu = model::reasoning(&rig.app().card_panel(id).unwrap().start).unwrap();
    assert_eq!(words(&menu), ["Reasoning", "Low", "Medium", "High", "Max"]);
    choose(&mut rig, &key("reasoning", id), &menu, "Max");
    rig.click(&key("ticket-prompt", id));
    rig.click(&super::primary_key(id));
    let started = written.started.lock().unwrap();
    let StartIn::T3 { model, options, .. } = &started[0].start_in else {
        panic!("it starts in T3: {started:?}")
    };
    assert_eq!(model.as_ref().unwrap().model, "claude-opus-5-5");
    let max = OptionValue::Choice("max".to_owned());
    assert!(options.iter().any(|option| option.value == max));
}

/// The ticket is fetched, so the agent works from what Linear says now rather than from the card.
#[test]
fn the_ticket_is_the_prompt_unless_the_user_says_otherwise() {
    let mut linear = SampleLinear::sample();
    let ticket = &mut linear.issues[0];
    ticket.description = "Hikers lose signal.".to_owned();
    ticket.id = "demo-11".into();
    let (mut rig, written) = live_rig_with(FakeLookups {
        linear: Some(linear.into()),
        ..FakeLookups::sample()
    });
    let id = show(&mut rig, IDLE);
    rig.click(&super::primary_key(id));
    let started = written.started.lock().unwrap();
    assert!(started[0].prompt.contains("Hikers lose signal."));
}

#[test]
fn a_ticket_that_cannot_be_fetched_starts_nothing() {
    let (mut rig, written) = live_rig();
    let id = show(&mut rig, IDLE);
    rig.click(&super::primary_key(id));
    assert!(has(&rig, "Couldn't fetch TRL-11: "));
    assert!(written.started.lock().unwrap().is_empty());
    assert!(!is_disabled(&rig, &super::primary_key(id)), "try again");
}

#[test]
fn a_ticket_is_no_prompt_without_linear() {
    let (mut rig, _) = live_rig_with(FakeLookups {
        linear: None,
        ..FakeLookups::sample()
    });
    let id = show(&mut rig, IDLE);
    assert!(is_disabled(&rig, &super::primary_key(id)));
    rig.click(&key("ticket-prompt", id));
    assert!(!is_disabled(&rig, &super::primary_key(id)));
}

#[test]
fn a_card_gets_a_t3_project_before_it_starts() {
    let mut rig = Rig::new();
    let id = show(&mut rig, CHORE);
    assert!(is_disabled(&rig, &super::primary_key(id)));
    let projects = rig.app().engine().unwrap().ports().lookups.t3_projects();
    let menu = place::projects(projects.map_err(|why| why.to_string()));
    choose(
        &mut rig,
        &key("project", id),
        &menu,
        "trailhead — ~/code/trailhead",
    );
    let project = card(&rig, id).t3.unwrap();
    assert_eq!(project.project_id.as_str(), "demo");
    assert_eq!(project.base_branch, "main");
    assert!(!is_disabled(&rig, &super::primary_key(id)));

    let none = place::projects(Ok(Vec::new()));
    let why = "No T3 Code projects. Add the repo in T3 Code first.";
    assert_eq!(words(&none), [why]);
}

/// With both on this Mac and nowhere set to work, the user says which.
#[test]
fn a_card_goes_to_rex_or_t3_as_the_user_picks() {
    let mut rig = Rig::new();
    set_rex(&mut rig);
    let id = show(&mut rig, CHORE);
    let is_built = |rig: &Rig, name| rig.rt.find(&key(name, id)).is_some();
    let runtime = |rig: &mut Rig, kind| {
        rig.update(move |app, _| app.card_panel_mut(id).start.runtime = Some(kind));
        settle(rig);
    };
    assert!(has(&rig, "Agent runtime"));
    runtime(&mut rig, RuntimeKind::T3);
    assert!(is_built(&rig, "project") && !is_built(&rig, "repo"));
    runtime(&mut rig, RuntimeKind::Rex);
    assert!(is_built(&rig, "repo") && !is_built(&rig, "project"));
    let menu = place::repos(rig.app());
    assert_eq!(
        words(&menu),
        ["No registered local repositories", "Choose folder…"]
    );

    // A folder that isn't a repo says so; one that is stays for the next card.
    let why = "Selected folder is not a git repository.";
    rig.update(move |app, tx| app.got_card_repo(id, Err(Refused::because(why)), tx));
    assert!(has(&rig, why));
    rig.update(move |app, tx| app.got_card_repo(id, Ok(repo()), tx));
    let rex = card(&rig, id).rex.unwrap();
    assert_eq!(
        (rex.repo_path.as_str(), rex.base_branch.as_str()),
        ("/demo/tap", "trunk")
    );
    assert_eq!(words(&place::repos(rig.app()))[0], "tap — /demo/tap");
    settle(&mut rig);
    assert!(!has(&rig, "Agent runtime"));
    assert!(!is_disabled(&rig, &super::primary_key(id)));
}

#[test]
fn a_mac_without_t3_says_so() {
    let (mut rig, _) = live_rig_with(FakeLookups::default());
    let id = show(&mut rig, CHORE);
    assert!(has(&rig, "T3 Code isn't installed (~/.t3/bin/t3)."));
    assert!(rig.rt.find(&super::primary_key(id)).is_none());
}

#[test]
fn every_choice_is_reached_with_tab_and_has_a_name() {
    let mut rig = Rig::new();
    set_rex(&mut rig);
    let id = show(&mut rig, CHORE);
    let visited = tab_reaches_everything(&mut rig);
    assert!(visited.contains(&key("repo", id)) || visited.contains(&key("project", id)));
    let id = show(&mut rig, IDLE);
    let visited = tab_reaches_everything(&mut rig);
    for control in ["model", "reasoning", "extra", "worktree", "ticket-prompt"] {
        assert!(visited.contains(&key(control, id)), "{control}");
    }
    rig.key(Key::Escape, NONE);
}

#[test]
fn a_start_from_a_ticket_says_that_the_keys_cannot_be_read() {
    let (mut rig, written) = live_rig();
    with_broken_keys(&mut rig);
    let id = show(&mut rig, IDLE);
    rig.click(&super::primary_key(id));
    let why = rig.app().card_panel(id).unwrap().start.ticket_error.clone();
    assert!(why.as_ref().unwrap().contains(BROKEN_KEYS), "{why:?}");
    assert!(written.started.lock().unwrap().is_empty());
}

#[test]
fn a_folder_dialog_that_fails_says_so_only_on_the_card_that_asked() {
    let (mut rig, _) = live_rig();
    let first = show(&mut rig, CHORE);
    // While one dialog is open, asking for another fails.
    rig.update(move |app, tx| app.pick_card_folder(first, tx));
    let mut second = None;
    rig.update(|app, tx| {
        app.pick_card_folder(first, tx);
        let other = scenes::open(app, IDLE).unwrap();
        *app.card_draft(other, Draft::Notes) = TextEdit::new("Half a thought");
        second = Some(other);
    });
    let second = second.unwrap();
    let panel = rig.app().card_panel(second).unwrap();
    assert_eq!(panel.notes.as_ref().unwrap().text, "Half a thought");
    assert_eq!(panel.start.repo_error, None);

    show(&mut rig, CHORE);
    rig.update(move |app, tx| app.pick_card_folder(first, tx));
    let panel = rig.app().card_panel(first).unwrap();
    assert!(panel.start.repo_error.is_some());
}

#[test]
fn a_cards_words_are_a_draft_until_they_are_saved_or_its_agent_starts() {
    let mut rig = Rig::new();
    let card = |rig: &Rig, has_agent| {
        let view = rig.app().view().unwrap();
        let mut cards = view.all_cards().iter();
        let found = cards.find(|card| card.agent.is_some() == has_agent);
        found.unwrap().clone()
    };
    let idle = card(&rig, false);
    rig.update(|app, _| app.card = Some(idle.id));
    rig.update(|app, _| {
        app.card_draft(idle.id, Draft::Notes);
    });
    assert!(!rig.app().has_open_draft(), "nothing is changed yet");
    rig.update(|app, _| *app.card_draft(idle.id, Draft::Notes) = TextEdit::new("Half a thought"));
    assert!(rig.app().has_open_draft());
    rig.update(|app, tx| app.end_card_draft(idle.id, Draft::Notes, tx));
    assert!(!rig.app().has_open_draft(), "it is saved");
    rig.update(|app, _| app.card_panel_mut(idle.id).start.extra = TextEdit::new("Half a thought"));
    assert!(rig.app().has_open_draft(), "extra instructions");

    let started = card(&rig, true);
    rig.update(|app, _| {
        app.card = Some(started.id);
        app.card_panel_mut(started.id).start.extra = TextEdit::new("Half a thought");
    });
    assert!(!rig.app().has_open_draft(), "its agent has them");
}
