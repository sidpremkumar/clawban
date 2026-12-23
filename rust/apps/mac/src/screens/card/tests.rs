use clawban_domain::card::Card;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::{CardId, TranscriptItemId};
use clawban_domain::pr::list::PrFilter;
use clawban_engine::command::{BoardCommand, BoardField, CardCommand, CardField};
use clawban_engine::events::{Change, Event};
use clawban_engine::monitor::acts::Worktree;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::outbound::Act;
use clawban_integrations::t3::command::{Answer, RequestId};
use clawban_integrations::t3::requests::{Form, PendingRequest, Question, Questions, Response};
use clawban_kit::ui::DryRunNotice;

use rune::{Key, KeyEvent, Mods, PopupEntry, Tx};

use super::hands::{FORKED, live_rig};
use super::parts::key;
use super::state::{Draft, WINDOW};
use super::{cta, menu, meta, pulls, scenes};
use crate::screens::board::menus::{self, Menu, Pick};
use crate::screens::bridge::outside::{rig as dry_rig, withheld};
use crate::screens::bridge::tests::{
    CMD, NONE, focus, has, settle, tab_reaches_everything, type_text,
};
use crate::shell::command::{Command, ZoomStep};
use crate::shell::state::AppState;
use crate::testing::Rig;

const RUNNING: &str = "Weather forecast for the trip dates";
const WAITING: &str = "Ask before deleting a trip";
const DONE: &str = "Trail page with an elevation chart";
const STUCK: &str = "Trail search with filters and saved queries";
const IDLE: &str = "Share a trip by read-only link";

fn show(rig: &mut Rig, title: &'static str) -> CardId {
    rig.update(move |app, _| {
        scenes::open(app, title).unwrap();
    });
    rig.app().card.unwrap()
}

fn scene(name: &str) -> Rig {
    let mut rig = Rig::new();
    let (_, set) = scenes::ALL.iter().find(|(each, _)| *each == name).unwrap();
    rig.update(|app, _| set(app));
    rig
}

fn card(rig: &Rig, id: CardId) -> Card {
    rig.app().view().unwrap().card(id).unwrap().clone()
}

fn is_built(rig: &Rig, key: &str) -> bool {
    rig.rt.find(key).is_some()
}

/// Once the notice has slid in.
fn says_dry_run(rig: &mut Rig) -> bool {
    settle(rig);
    rig.says(DryRunNotice::TITLE)
}

/// The entries' words; an empty one is a line between them.
fn words(menu: &Menu) -> Vec<String> {
    let entries = menu.menu.entries.iter();
    let words = entries.map(|entry| match entry {
        PopupEntry::Item(item) => item.title.clone(),
        _ => String::new(),
    });
    words.collect()
}

/// Opens the menu under a button and takes an entry.
fn choose(rig: &mut Rig, button: &str, menu: &Menu, pick: &Pick) {
    let at = menu.picks.iter().position(|each| each == pick).unwrap();
    rig.click(button);
    rig.rt.resolve_popup(Some(&at.to_string())).unwrap();
    rig.frames();
}

fn styles() -> PendingRequest {
    PendingRequest {
        id: TranscriptItemId::new("ask-1"),
        kind: clawban_domain::card::agent::RequestKind::Question,
        title: "Which style?".to_owned(),
        form: Form::Questions(Questions {
            request: RequestId::new("request-1"),
            questions: vec![Question {
                id: "style".to_owned(),
                text: "Which style?".to_owned(),
                options: Vec::new(),
                multi_select: false,
            }],
        }),
    }
}

/// Both screens show one form, so an answer goes once, and what is answered here is answered there.
#[test]
fn an_answer_given_in_the_panel_reaches_the_agent_once_and_shows_in_the_bridge() {
    let (mut rig, written) = live_rig();
    let id = show(&mut rig, WAITING);
    let thread = card(&rig, id).agent.unwrap().thread_id;
    let asks = thread.clone();
    rig.update(move |app, _| app.got_requests(&asks, Ok(vec![styles()])));
    rig.click("form-answer-0");
    type_text(&mut rig, "Outdoors");
    rig.click("form-send");
    let wanted = [("style".to_owned(), Answer::One("Outdoors".to_owned()))];
    let wanted = vec![(
        thread.clone(),
        Response::Answers(wanted.into_iter().collect()),
    )];
    assert_eq!(*written.answers.lock().unwrap(), wanted);

    // T3 has the answer now.
    let asks = thread.clone();
    rig.update(move |app, _| app.got_requests(&asks, Ok(Vec::new())));
    assert!(rig.says("Nothing waiting any more"));
    rig.run(Command::ToggleBridge);
    settle(&mut rig);
    // Its form reads T3 again, and has nothing left to answer.
    let elements = rig.rt.elements();
    let button = elements
        .iter()
        .find(|e| e.accessible_name.as_deref() == Some("Answer") && e.focusable)
        .and_then(|e| e.key.clone());
    rig.click(&button.unwrap());
    assert!(has(&rig, "Nothing waiting any more"));
    assert!(
        !is_built(&rig, "form-send"),
        "nothing is left to answer twice"
    );
    assert_eq!(written.answers.lock().unwrap().len(), 1);
}

#[test]
fn a_dry_run_says_what_it_would_have_sent() {
    let mut rig = dry_rig();
    let idle = show(&mut rig, IDLE);
    rig.click(&key("start-options", idle));
    settle(&mut rig);
    rig.click(&key("extra", idle));
    type_text(&mut rig, "Keep it small");
    rig.click(&key("ticket-prompt", idle));
    rig.click(&super::primary_key(idle));
    assert!(says_dry_run(&mut rig));
    assert!(card(&rig, idle).agent.is_none(), "nothing was started");
    let starts = |act: &Act| matches!(act, Act::Start { card, .. } if *card == Some(idle));
    assert!(withheld(&rig).iter().any(starts));

    let mut rig = dry_rig();
    let done = show(&mut rig, DONE);
    let entries = menu::menu(rig.app(), done).unwrap();
    choose(&mut rig, &key("menu", done), &entries, &Pick::Settle(true));
    assert!(says_dry_run(&mut rig));
    let agent = card(&rig, done).agent.unwrap().thread_id;
    let settles =
        |act: &Act| matches!(act, Act::Settle { thread, settled: true } if *thread == agent);
    assert!(withheld(&rig).iter().any(settles));
    assert!(!card(&rig, done).agent.unwrap().settled);

    let mut rig = dry_rig();
    let done = show(&mut rig, DONE);
    let entries = menu::menu(rig.app(), done).unwrap();
    choose(&mut rig, &key("menu", done), &entries, &Pick::Detach);
    assert!(!says_dry_run(&mut rig), "a thread in T3 isn't told");
    assert!(card(&rig, done).agent.is_none());
}

/// Only the card lets go of a pane, and the notice says so, with Clawban's services and without them.
#[test]
fn a_dry_run_says_which_pane_it_would_have_let_go_of() {
    for mut rig in [dry_rig(), Rig::new()] {
        let id = show(&mut rig, DONE);
        rig.update(move |app, tx| {
            let mut agent = app.agent_of(id).unwrap();
            scenes::in_rex(&mut agent, AgentStatus::Completed);
            app.apply(CardCommand::SetAgent(id, Some(Box::new(agent))), tx);
        });
        let entries = menu::menu(rig.app(), id).unwrap();
        choose(&mut rig, &key("menu", id), &entries, &Pick::Detach);
        assert!(says_dry_run(&mut rig));
        assert!(card(&rig, id).agent.is_none());
    }
}

#[test]
fn what_is_typed_and_picked_under_start_options_starts_the_agent() {
    let (mut rig, written) = live_rig();
    let id = show(&mut rig, IDLE);
    rig.click(&key("start-options", id));
    settle(&mut rig);
    rig.click(&key("extra", id));
    type_text(&mut rig, "Keep it small");
    rig.click(&key("worktree", id));
    rig.click(&key("ticket-prompt", id));
    rig.click(&super::primary_key(id));
    let started = written.started.lock().unwrap();
    let [request] = &started[..] else {
        panic!("one agent starts: {started:?}")
    };
    assert!(
        request.prompt.contains("Keep it small"),
        "{}",
        request.prompt
    );
    assert!(
        request.branch.is_none(),
        "it works in the repo's own folder"
    );
}

/// Swift's `testRexSettlePassesKeepForksFlagAndSkipsDirtyWorktree`, from the button on.
#[test]
fn a_pane_whose_worktree_has_forks_is_settled_when_the_forks_may_stay() {
    let (mut rig, written) = live_rig();
    rig.update(|app, _| {
        let settles = scenes::ALL
            .iter()
            .find(|(name, _)| *name == "card/settle-refused");
        settles.unwrap().1(app);
        app.agents_mut().unwrap().settle_error = None;
    });
    let id = rig.app().card.unwrap();
    let keep = key("keep-forks", id);
    assert!(!is_built(&rig, &keep));
    let entries = menu::menu(rig.app(), id).unwrap();
    choose(&mut rig, &key("menu", id), &entries, &Pick::SettleAndRemove);
    let (_, why) = rig.app().agents().unwrap().settle_error.clone().unwrap();
    assert!(why.contains(FORKED) && cta::is_fork_refusal(&why));

    rig.click(&keep);
    let asked = written.settled.lock().unwrap();
    // The services settle finished threads of their own accord, which have no worktree to remove.
    let forks = asked
        .iter()
        .filter_map(|each| Some(each.worktree.as_ref()?.keep_forks));
    assert_eq!(forks.collect::<Vec<_>>(), [false, true]);
    assert!(rig.app().agents().unwrap().settle_error.is_none());
    assert!(!is_built(&rig, &keep));
}

/// While an agent is being settled it is neither settled nor detached again. When that failed it can be.
#[test]
fn an_agent_is_settled_or_detached_once() {
    let (mut rig, written) = live_rig();
    rig.update(|app, _| {
        let refused = |(name, _): &&crate::screens::Scene| *name == "card/settle-refused";
        scenes::ALL.iter().find(refused).unwrap().1(app);
        app.agents_mut().unwrap().settle_error = None;
    });
    let id = rig.app().card.unwrap();
    let offers = |rig: &Rig| {
        let menu = menu::menu(rig.app(), id).unwrap();
        let entries = menu.menu.entries.into_iter();
        let items = entries.filter_map(|entry| match entry {
            PopupEntry::Item(item) if item.enabled => Some(item.title),
            _ => None,
        });
        items
            .filter(|title| title.starts_with("Settle") || title.starts_with("Detach"))
            .count()
    };
    let removals = || {
        let asked = written.settled.lock().unwrap();
        asked.iter().filter(|each| each.worktree.is_some()).count()
    };
    let remove = |app: &mut AppState, tx: &mut Tx| {
        app.settle_agent(id, true, Worktree::Remove { keep_forks: false }, tx);
    };
    let held = rig.hold_back();
    for tries in [1, 2] {
        assert_eq!(offers(&rig), 3, "try {tries}");
        rig.update(remove);
        assert_eq!(offers(&rig), 0);
        rig.update(remove);
        rig.update(|app, tx| app.detach_agent(id, tx));
        held.catch_up();
        rig.frames();
        assert_eq!(removals(), tries);
        assert!(rig.app().agents().unwrap().settle_error.is_some());
        assert!(card(&rig, id).agent.is_some(), "it wasn't detached too");
    }
}

#[test]
fn the_menu_has_swifts_entries_in_its_order() {
    let mut rig = Rig::new();
    let id = show(&mut rig, DONE);
    let entries = words(&menu::menu(rig.app(), id).unwrap());
    let head = [
        "Refresh status",
        "Settle thread",
        "Auto-move with agent",
        "Detach thread",
        "",
    ];
    assert_eq!(entries[..head.len()], head);
    let tail = [
        "Hands-off: the captain leaves this card alone",
        "PR labels…",
    ];
    assert_eq!(entries[head.len()..head.len() + tail.len()], tail);
    assert!(entries.last().unwrap().starts_with("Delete card"));

    // A run that isn't over can't be settled, and a stuck loop can be reset.
    let id = show(&mut rig, RUNNING);
    let entries = words(&menu::menu(rig.app(), id).unwrap());
    assert!(!entries.iter().any(|entry| entry.starts_with("Settle")));
    let id = show(&mut rig, STUCK);
    let entries = words(&menu::menu(rig.app(), id).unwrap());
    assert!(entries.contains(&"Reset Loop & Resume".to_owned()));

    // Without an agent there is none of that.
    let id = show(&mut rig, IDLE);
    let entries = words(&menu::menu(rig.app(), id).unwrap());
    assert!(entries[0].starts_with("Hands-off"), "{entries:?}");
}

#[test]
fn a_panes_menu_speaks_of_panes() {
    let rig = scene("card/settle-refused");
    let entries = words(&menu::menu(rig.app(), rig.app().card.unwrap()).unwrap());
    for entry in [
        "Reveal worktree",
        "Settle pane",
        "Settle pane & remove worktree",
        "Detach pane",
    ] {
        assert!(entries.contains(&entry.to_owned()), "{entry}: {entries:?}");
    }
}

#[test]
fn the_title_and_notes_are_saved_once_the_typing_rests() {
    let mut rig = Rig::new();
    let id = show(&mut rig, IDLE);
    let own = card(&rig, id).notes;
    rig.click(&key("title", id));
    rig.key(Key::Text("a".into()), CMD);
    type_text(&mut rig, "Share by link");
    settle(&mut rig);
    assert_eq!(card(&rig, id).title, "Share by link");
    // An empty field is the start of another title, not a card without one.
    rig.key(Key::Text("a".into()), CMD);
    rig.key(Key::Backspace, NONE);
    settle(&mut rig);
    assert_eq!(card(&rig, id).title, "Share by link");
    rig.key(Key::Enter, NONE);
    assert!(has(&rig, "Share by link"));

    rig.click(&key("notes", id));
    rig.click(&key("notes-text", id));
    rig.key(Key::Text("a".into()), CMD);
    type_text(&mut rig, "Links end after a week.");
    settle(&mut rig);
    assert_ne!(card(&rig, id).notes, own);
    assert_eq!(card(&rig, id).notes, "Links end after a week.");
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().card, Some(id), "Escape only left the field");
    assert_eq!(focus(&rig), key("notes", id));

    let other = show(&mut rig, DONE);
    assert_ne!(card(&rig, other).title, "Share by link");
    assert_eq!(card(&rig, id).notes, "Links end after a week.");
}

const TYPED: &str = "Ten keys!!";

/// The notes of an idle card, open and empty, with the keyboard in them.
fn in_empty_notes() -> (Rig, CardId) {
    let mut rig = Rig::new();
    let id = show(&mut rig, IDLE);
    rig.click(&key("notes", id));
    rig.click(&key("notes-text", id));
    rig.key(Key::Text("a".into()), CMD);
    rig.key(Key::Backspace, NONE);
    settle(&mut rig);
    assert_eq!(card(&rig, id).notes, "");
    (rig, id)
}

#[test]
fn ten_keys_in_the_notes_are_one_edit() {
    let (mut rig, id) = in_empty_notes();
    let events = rig.app().engine().unwrap().subscribe();
    let edits = || {
        let is_edit = |event: &Event| matches!(event, Event::Change(Change::CardChanged(_)));
        events.try_iter().filter(is_edit).count()
    };
    for letter in TYPED.chars() {
        type_text(&mut rig, &letter.to_string());
    }
    assert_eq!((edits(), card(&rig, id).notes.as_str()), (0, ""));
    assert!(has(&rig, TYPED), "the field shows it at once");
    settle(&mut rig);
    assert_eq!((edits(), card(&rig, id).notes.as_str()), (1, TYPED));
    settle(&mut rig);
    assert_eq!(edits(), 0);
}

/// At the moment of the last key.
#[test]
fn what_was_just_typed_is_saved_when_the_notes_are_left() {
    type Leave = fn(&mut AppState, &mut Tx);
    let ways: [(&str, Leave); 7] = [
        ("closed", |app, tx| app.run(Command::ClosePanel, tx)),
        ("another card", |app, _| {
            let other = scenes::open(app, DONE).unwrap();
            app.card_panel_mut(other).notes_open = true;
        }),
        ("the field is left", |app, tx| {
            app.end_card_draft(app.card.unwrap(), Draft::Notes, tx);
        }),
        ("a command", |app, tx| app.run(Command::ToggleSidebar, tx)),
        ("an agent started", |app, tx| {
            app.start_agent(app.card.unwrap(), StartOptions::default(), tx);
        }),
        ("the card's menu", |app, tx| {
            let card = app.card.unwrap();
            app.pick(Some(card), Pick::HandsOff(true), tx);
        }),
        ("quit", crate::app::quit),
    ];
    for (way, leave) in ways {
        let (mut rig, id) = in_empty_notes();
        for letter in TYPED.chars() {
            let key = Key::Text(letter.to_string());
            rig.rt.key(KeyEvent { key, mods: NONE });
        }
        // The app hears of the keys with the next frame. No time passes.
        rig.rt.frame(0.0);
        assert_eq!(card(&rig, id).notes, "", "{way}");
        let typed = rig
            .app()
            .card_panel(id)
            .and_then(|panel| panel.draft(Draft::Notes));
        assert_eq!(typed.unwrap().text, TYPED, "{way}");
        rig.rt.update(leave);
        assert_eq!(card(&rig, id).notes, TYPED, "{way}");
        if way == "quit" {
            let saved = std::fs::read_to_string(rig.app().place.root.workspace()).unwrap();
            assert!(saved.contains(TYPED));
        }
    }
}

/// The board closes a card by itself in places that settle nothing.
#[test]
fn what_was_just_typed_is_saved_when_the_card_is_put_away() {
    let (mut rig, id) = in_empty_notes();
    type_text(&mut rig, TYPED);
    rig.update(|app, _| app.card = None);
    settle(&mut rig);
    assert_eq!(card(&rig, id).notes, TYPED);
}

#[test]
fn notes_an_agent_wrote_meanwhile_are_kept_when_nothing_was_typed_since() {
    let (mut rig, id) = in_empty_notes();
    type_text(&mut rig, TYPED);
    settle(&mut rig);
    rig.update(|app, tx| {
        let notes = CardField::Notes("From the agent".to_owned());
        app.apply(CardCommand::Edit(id, vec![notes]), tx).unwrap();
        app.run(Command::ToggleSidebar, tx);
        app.run(Command::ClosePanel, tx);
    });
    assert_eq!(card(&rig, id).notes, "From the agent");
}

#[test]
fn what_was_typed_for_a_card_that_is_deleted_is_dropped() {
    let (mut rig, id) = in_empty_notes();
    type_text(&mut rig, TYPED);
    let board = card(&rig, id).board_id;
    rig.update(|app, tx| app.apply(BoardCommand::Delete(board), tx).map_or((), drop));
    settle(&mut rig);
    assert_eq!(rig.app().toasts.ids().len(), 0);
}

#[test]
fn a_due_date_is_set_picked_and_removed() {
    let mut rig = Rig::new();
    let id = show(&mut rig, IDLE);
    assert_eq!(card(&rig, id).due_date, None);
    rig.click(&key("due", id));
    settle(&mut rig);
    let today = card(&rig, id)
        .due_date
        .expect("today, until another is picked");
    rig.key(Key::Right, NONE);
    rig.key(Key::Enter, NONE);
    settle(&mut rig);
    let picked = card(&rig, id).due_date.unwrap();
    assert_eq!(picked.since(today).as_seconds(), 24 * 60 * 60);
    let is_open = |rig: &Rig| rig.app().card_panel(id).is_some_and(|p| p.is_due_open);
    assert!(!is_open(&rig), "a day closes the calendar");
    assert_eq!(focus(&rig), key("due", id));

    rig.click(&key("due", id));
    settle(&mut rig);
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    assert!(!is_open(&rig));
    assert_eq!(rig.app().card, Some(id), "Escape only closed the calendar");
    rig.click(&key("due-clear", id));
    assert_eq!(card(&rig, id).due_date, None);
}

#[test]
fn the_column_and_priority_change_from_their_menus() {
    let mut rig = Rig::new();
    let id = show(&mut rig, IDLE);
    let columns = menus::card_status(rig.app(), id).unwrap();
    let here = card(&rig, id).column_id;
    let to = columns
        .picks
        .iter()
        .find(|pick| **pick != Pick::MoveTo(here));
    let to = to.unwrap().clone();
    choose(&mut rig, &key("column", id), &columns, &to);
    assert_eq!(Pick::MoveTo(card(&rig, id).column_id), to);

    use clawban_domain::card::Priority;
    let priorities = meta::priorities_menu(rig.app(), id).unwrap();
    let urgent = Pick::Priority(Priority::Urgent);
    choose(&mut rig, &key("priority", id), &priorities, &urgent);
    assert_eq!(card(&rig, id).priority, Priority::Urgent);
    assert!(has(&rig, "Urgent"));
}

#[test]
fn many_pull_requests_are_filtered_and_built_a_piece_at_a_time() {
    let mut rig = scene("card/prs");
    let id = rig.app().card.unwrap();
    let state = |rig: &Rig| {
        let pulls = &rig.app().card_panel(id).unwrap().pulls;
        (pulls.filter, pulls.query.text.to_string(), pulls.limit)
    };
    rig.click(&key("prs-merged", id));
    assert_eq!(state(&rig).0, PrFilter::Merged);
    assert!(rig.says("Showing 12 of 50"));
    rig.click(&key("prs-reset", id));
    assert_eq!(state(&rig), (PrFilter::All, String::new(), WINDOW));

    rig.click(&key("prs-query", id));
    type_text(&mut rig, "#42");
    assert!(rig.says("Showing 1 of 50"));
    rig.click(&key("prs-clear", id));
    settle(&mut rig);
    assert!(!rig.says("Showing 1 of 50"));

    // The rest waits behind the button at the end of the list.
    let more = key("prs-more", id);
    rig.click(&key("prs-wide", id));
    assert!(rig.app().card_panel(id).unwrap().pulls.wide);
    rig.update(|_, tx| tx.focus(more.clone(), true));
    rig.key(Key::Enter, NONE);
    assert!(state(&rig).2 >= 50);
    assert!(!is_built(&rig, &more));
}

/// What is drawn of the card's pull requests, top to bottom.
fn drawn_pulls(rig: &Rig) -> Vec<String> {
    let elements = rig.rt.elements();
    let is_row = |key: &str| key.starts_with("card-pr-https");
    let rows = elements
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(is_row));
    rows.filter_map(|e| e.label.clone()).collect()
}

#[test]
fn the_cards_pull_requests_are_these_in_this_order() {
    let mut rig = scene("card/prs");
    let id = rig.app().card.unwrap();
    rig.click(&key("prs-merged", id));
    settle(&mut rig);
    assert_eq!(
        drawn_pulls(&rig),
        [
            "#48, acme/trails-api, merged",
            "#44, acme/trails, merged",
            "#40, acme/trails, merged",
            "#36, acme/trails-api, merged",
            "#32, acme/trails, merged",
            "#28, acme/trails, merged",
            "#24, acme/trails-api, merged",
            "#20, acme/trails, merged",
            "#16, acme/trails, merged",
            "#12, acme/trails-api, merged",
            "#8, acme/trails, merged",
            "#4, acme/trails, merged",
        ]
    );
}

/// What was made again while `act` ran and in the redraws after it: the card's list, what is kept of it, and how many rows.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> ([u64; 2], usize) {
    let so_far = |rig: &Rig| {
        let lists = rig.app().screens.get::<pulls::Lists>().unwrap();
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
    let mut rig = scene("card/prs");
    let id = rig.app().card.unwrap();
    let lists = rig.app().screens.get::<pulls::Lists>().unwrap();
    assert!(
        lists.counts()[1] > 0 && lists.built.get() >= WINDOW,
        "it is drawn from them"
    );
    assert_eq!(redone(&mut rig, |_| {}), ([0; 2], 0), "drawn again");
    let widen = |rig: &mut Rig| rig.click(&key("prs-wide", id));
    assert_eq!(redone(&mut rig, widen), ([0; 2], WINDOW), "another look");
    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Smaller));
    assert_eq!(redone(&mut rig, zoom), ([0; 2], WINDOW), "smaller text");

    // One change, and all it changes is made once.
    let merged = |rig: &mut Rig| rig.click(&key("prs-merged", id));
    assert_eq!(redone(&mut rig, merged), ([0, 1], 12), "a filter");
    rig.click(&key("prs-query", id));
    let typed = |rig: &mut Rig| type_text(rig, "#4");
    assert_eq!(redone(&mut rig, typed), ([0, 1], 4), "a search");
    assert_eq!(drawn_pulls(&rig).len(), 4);
    let read = |rig: &mut Rig| {
        rig.update(|app, _| {
            let url = "https://github.com/acme/trails/pull/44";
            let mut told = clawban_domain::pr::PrDetails::open(44, url, "Zeppelin");
            told.state = clawban_domain::pr::PrState::Merged;
            app.agents_mut().unwrap().pulls = vec![told].into();
        });
    };
    assert_eq!(redone(&mut rig, read), ([1, 1], 4), "GitHub");
    assert!(drawn_pulls(&rig).contains(&"#44, Zeppelin, merged".to_owned()));
    let mut agent = card(&rig, id).agent.unwrap();
    agent.pull_requests.retain(|pr| pr.number != 40);
    let fewer = |rig: &mut Rig| {
        rig.update(|app, tx| {
            app.apply(CardCommand::SetAgent(id, Some(Box::new(agent))), tx);
        });
    };
    assert_eq!(redone(&mut rig, fewer).0, [1, 1], "the card");
    assert_eq!(drawn_pulls(&rig).len(), 3);
}

/// Swift's `testScrollHeightsStayBoundedForHundredsOfPRs` and `testCardDetailAndPRPopoverStayBoundedWithFiveHundredPRs`.
#[test]
fn five_hundred_pull_requests_are_no_taller_than_ten() {
    let (compact, wide) = (
        pulls::list_height(500, false),
        pulls::list_height(500, true),
    );
    assert!(compact > 150.0 && compact <= 230.0, "{compact}");
    assert!(wide > 300.0 && wide <= 410.0, "{wide}");
    let rows = [0; 500];
    assert_eq!(pulls::window(&rows, WINDOW).0.len(), WINDOW);
    assert_eq!(pulls::window(&rows, WINDOW).1, 500 - WINDOW);
    assert_eq!(pulls::window(&rows[..3], WINDOW), (&rows[..3], 0));

    let mut rig = Rig::new();
    let id = show(&mut rig, DONE);
    let mut agent = card(&rig, id).agent.unwrap();
    let one = agent.pull_requests[0].clone();
    agent.pull_requests = (1..=500)
        .map(|number| clawban_domain::pr::PullRequestRef {
            number,
            url: format!("https://github.com/acme/trails/pull/{number}"),
            ..one.clone()
        })
        .collect();
    rig.update(move |app, tx| {
        app.apply(CardCommand::SetAgent(id, Some(Box::new(agent))), tx);
    });
    let elements = rig.rt.elements();
    let list = elements.iter().find(|e| e.key == Some(key("prs-list", id)));
    assert!(list.unwrap().rect[3] <= 260.0, "{:?}", list.unwrap().rect);
    let is_row = |key: &str| key.starts_with("card-pr-https");
    let rows = elements
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(is_row));
    assert!(rows.count() <= WINDOW);
}

/// Swift's `testCardDetailBoardAllowsAutoMoveRespectsCardT3OverrideOnRexBoard`.
#[test]
fn auto_move_is_offered_when_the_cards_own_project_has_it() {
    let mut rig = Rig::new();
    let id = show(&mut rig, DONE);
    let offers = |rig: &Rig| {
        let entries = words(&menu::menu(rig.app(), id).unwrap());
        entries.contains(&"Auto-move with agent".to_owned())
    };
    assert!(offers(&rig));
    let view = rig.app().view().unwrap();
    let own = Workspace::of(view.card(id).unwrap(), rig.app().board(&view)).t3;
    let own = clawban_domain::board::workspace::T3Workspace {
        auto_move_cards: false,
        ..own.unwrap().clone()
    };
    rig.update(move |app, tx| {
        app.apply(CardCommand::Edit(id, vec![CardField::T3(Some(own))]), tx);
    });
    assert!(!offers(&rig), "the board still allows it");
}

/// Swift's `testWaitingAgentIncludesRexWithoutWaitingRequestAndKeepsT3Unchanged`.
#[test]
fn a_pane_waits_without_saying_for_what_and_a_thread_does_not() {
    use clawban_domain::agent_runtime::RuntimeKind;
    use clawban_domain::bridge::WaitingAgent;
    let mut rig = scene("card/settle-refused");
    let mut pane = card(&rig, rig.app().card.unwrap());
    let waits = |card: &mut Card, says: Option<&str>| {
        let agent = card.agent.as_mut().unwrap();
        agent.status = AgentStatus::Waiting;
        agent.pending_request_count = 1;
        agent.waiting_request = says.map(str::to_owned);
        WaitingAgent::of(card)
    };
    let said = waits(&mut pane, None).unwrap();
    assert_eq!(said.runtime, RuntimeKind::Rex);
    assert_eq!(said.title, "Waiting for your input in Rex");
    assert_eq!(said.rex.unwrap().block_id.as_str(), "block:1a2b3c4d5e6f");

    let id = show(&mut rig, WAITING);
    let mut thread = card(&rig, id);
    assert!(waits(&mut thread, None).is_none());
    let said = waits(&mut thread, Some("Approve bash?")).unwrap();
    assert_eq!(said.runtime, RuntimeKind::T3);
}

#[test]
fn a_stuck_loop_is_reset_by_its_button_and_from_the_keyboard() {
    let is_stuck = |rig: &Rig, id| {
        let agent = card(rig, id).agent.unwrap();
        agent.loop_state.is_some_and(|state| state.shows_badge())
    };
    let mut rig = Rig::new();
    let id = show(&mut rig, STUCK);
    assert!(is_stuck(&rig, id));
    // It has the filled button, so Return does it as soon as the card is open.
    assert_eq!(focus(&rig), super::primary_key(id));
    rig.key(Key::Enter, NONE);
    assert!(!is_stuck(&rig, id));

    let mut rig = Rig::new();
    let id = show(&mut rig, STUCK);
    rig.click(&key("column", id));
    rig.rt.resolve_popup(None).unwrap();
    rig.key(Key::Enter, Mods { shift: true, ..CMD });
    assert!(!is_stuck(&rig, id));
}

#[test]
fn the_filled_button_has_the_keyboard_and_escape_closes_the_card() {
    let mut rig = Rig::new();
    let id = show(&mut rig, DONE);
    assert_eq!(focus(&rig), super::primary_key(id));
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().card, None);

    // The form has this card's button, and Escape closes it all the same.
    show(&mut rig, WAITING);
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().card, None);
}

#[test]
fn a_card_for_rex_gets_a_repo_before_it_starts() {
    let mut rig = Rig::new();
    let id = show(&mut rig, IDLE);
    rig.update(move |app, tx| {
        let repo = scenes::repo();
        app.apply(CardCommand::Edit(id, vec![CardField::Rex(Some(repo))]), tx);
    });
    assert!(has(&rig, "Start in Rex"));
    let elements = rig.rt.elements();
    let start = elements
        .iter()
        .find(|e| e.key == Some(super::primary_key(id)));
    assert!(!start.unwrap().disabled);

    let board = rig.app().selected.unwrap();
    rig.update(move |app, tx| {
        app.apply(CardCommand::Edit(id, vec![CardField::Rex(None)]), tx);
        app.apply(BoardCommand::Edit(board, BoardField::T3(None)), tx);
    });
    let elements = rig.rt.elements();
    let start = elements
        .iter()
        .find(|e| e.key == Some(super::primary_key(id)));
    assert!(start.unwrap().disabled, "there is nowhere to start it");
}

/// Each of the panel's states: Tab gets to every control, and VoiceOver has a name for it.
#[test]
fn everything_in_the_panel_is_reached_with_tab_and_has_a_name() {
    for name in [
        "card/running",
        "card/stuck",
        "card/missing-pane",
        "card/settle-refused",
        "card/start",
        "card/notes",
        "card/no-match",
    ] {
        let mut rig = scene(name);
        let id = rig.app().card.unwrap();
        let visited = tab_reaches_everything(&mut rig);
        for control in ["title", "menu", "column", "priority", "due", "notes"] {
            let key = key(control, id);
            assert!(visited.contains(&key), "{name}: {key}");
        }
    }
    let mut rig = scene("card/calendar");
    let id = rig.app().card.unwrap();
    settle(&mut rig);
    assert!(is_built(&rig, &key("days", id)));
}
