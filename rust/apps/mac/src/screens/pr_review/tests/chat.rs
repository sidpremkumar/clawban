//! The chat beside a pull request: starting one, writing in it, and starting it again.

use clawban_domain::board::Board;
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::review::ReviewBuddy;
use clawban_domain::coordinator::{Captain, CoordinatorThread};
use clawban_domain::ids::{BuddyId, ThreadId};
use clawban_domain::search::mentions;
use clawban_engine::command::{CoordinatorCommand, PanelEdit, UiCommand};
use clawban_engine::outbound::ThreadAct;
use clawban_store::settings::ui_state::PanelTab;
use rune::PhysicalInput;

use super::*;
use crate::screens::captain::subject::{self, Subject, Who};
use crate::screens::captain::tests::start_afresh;
use crate::shell::route::Over;

/// With the services up: a chat about a pull request goes through the gate, which holds it back.
#[test]
fn starting_a_chat_goes_through_the_gate() {
    let mut rig = scene_on(outside::rig(), "pr_review/open");
    link_project(&mut rig);
    rig.update(|app, tx| app.start_review_chat("What are the risks?", tx));
    assert!(has(&rig, DryRunNotice::TITLE));
    assert_eq!(
        starts(&rig),
        ["[🔍 review] Undo deleting a trip (trailhead#37)"]
    );
    assert!(shown(&rig).config.threads.is_empty());
}

/// The titles of the threads that would have been started.
fn starts(rig: &Rig) -> Vec<String> {
    let acts = outside::withheld(rig).into_iter();
    acts.filter_map(|act| match act {
        Act::Start { title, .. } => Some(title),
        _ => None,
    })
    .collect()
}

/// Gives the review board the project another board has.
pub fn link_project(rig: &mut Rig) {
    let trailhead = rig.board("Trailhead");
    rig.update(|app, tx| {
        let board = app.review_board().unwrap().board;
        let t3 = app.view().unwrap().board(trailhead).unwrap().t3.clone();
        let field = clawban_engine::command::BoardField::T3(t3);
        app.apply(BoardCommand::Edit(board, field), tx).unwrap();
    });
}

fn owl(rig: &Rig) -> ReviewBuddy {
    let now = rig.app().now();
    ReviewBuddy {
        id: BuddyId::from_bytes([7; 16]),
        name: "Owl".to_owned(),
        emoji: "🦉".to_owned(),
        thread: CoordinatorThread::new(ThreadId::new("mcp:owl"), now),
        prs: Vec::new(),
        created_at: now,
        retired_at: None,
    }
}

/// The pull request's chat, and with `buddy` one with a buddy in its place.
fn talking(buddy: bool) -> Rig {
    let mut rig = scene_on(outside::rig(), "pr_review/chat");
    link_project(&mut rig);
    if buddy {
        let owl = owl(&rig);
        rig.update(|app, tx| app.add_buddy(owl, tx));
        settle(&mut rig);
    }
    rig
}

#[test]
fn a_message_goes_to_the_chat_on_show() {
    for buddy in [false, true] {
        let mut rig = talking(buddy);
        let on = rig.app().review_subject().unwrap();
        assert_eq!(matches!(on.who, Who::ReviewBuddy(_)), buddy);
        rig.click("composer");
        type_text(&mut rig, "And the photos?");
        rig.key(Key::Enter, NONE);
        let acts = outside::withheld(&rig);
        let sent = acts.iter().filter_map(|act| match act {
            Act::Send { thread, message } if thread == on.thread() => Some(message.as_str()),
            _ => None,
        });
        assert_eq!(sent.collect::<Vec<_>>(), ["And the photos?"]);
        let is_other = |act: &Act| {
            matches!(
                act,
                Act::ChangeThread {
                    act: ThreadAct::SendNow { .. },
                    ..
                }
            )
        };
        assert!(!acts.iter().any(is_other));
    }
}

#[test]
fn a_command_press_writes_in_the_chat_on_show() {
    let mut rig = talking(false);
    let other = pr(38);
    command_click(&mut rig, &row_key(&other));
    let on = rig.app().review_subject().unwrap();
    let written = |app: &mut AppState| app.chats_mut().chat(on.thread()).draft.markdown();
    rig.update(|app, _| assert!(written(app).contains(&other.url()), "{}", written(app)));
    assert_eq!(focus(&rig), "composer");
}

/// With ⌘ held another board, and a mission on it, are named by who answers for them: the user wants to ask.
#[test]
fn a_command_press_on_another_board_names_its_captain() {
    let mut rig = talking(false);
    let review = rig.app().selected.unwrap();
    let view = rig.app().view().unwrap();
    let with_captain = |b: &&&Board| b.id != review && b.captain.is_some();
    let asked = Board::clone(view.boards().iter().find(with_captain).unwrap());
    let without = |b: &&&Board| b.id != review && b.captain.is_none() && b.completed_at.is_none();
    let alone = Board::clone(view.boards().iter().find(without).unwrap());
    let away = |b: &&&Board| b.id != review && !view.missions_on(b.id).is_empty();
    let on = view.boards().iter().find(away).unwrap().id;
    let mission = view.missions_on(on)[0].id;
    drop(view);

    for id in [asked.id, alone.id, review] {
        command_click(&mut rig, &format!("board-{id}"));
        assert_eq!(rig.app().selected, Some(review), "the review stays on show");
    }
    let link = DeepLink::Mission(mission);
    for link in [DeepLink::Board(asked.id), DeepLink::Captain(asked.id), link] {
        rig.rt.physical_input(PhysicalInput::Modifiers(CMD));
        rig.update(|app, tx| app.open_review_link(&link.to_string(), tx));
        rig.rt.physical_input(PhysicalInput::Modifiers(NONE));
        settle(&mut rig);
        assert_eq!(rig.app().selected, Some(review), "{link}");
    }

    let on = rig.app().review_subject().unwrap();
    let chat = rig.app().chats().unwrap().get(on.thread()).unwrap();
    let words = chat.draft.markdown();
    let times = |reference: &str| words.matches(reference).count();
    let captain = mentions::captain_reference(&asked);
    assert_eq!(times(&captain), 3, "sidebar, board and captain: {words}");
    assert_eq!(times(&mentions::board_reference(&alone)), 1, "{words}");
    assert_eq!(times("[Mate: "), 1, "{words}");
    assert!(words.contains(&link.to_string()), "{words}");
    assert!(!words.contains(&review.to_string()), "not itself: {words}");
}

/// A chat that is behind something else or hidden is not written in: the board opens as on any press.
#[test]
fn a_command_press_opens_the_board_when_no_review_chat_is_on_show() {
    type Hide = fn(&mut AppState, &mut Tx);
    let ways: [(&str, Hide); 2] = [
        ("behind the bridge", |app, _| app.over = Over::Bridge),
        ("hidden", |app, tx| {
            app.edit_review(ReviewEdit::ChatHidden(true), tx);
        }),
    ];
    for (how, hide) in ways {
        let mut rig = talking(false);
        let on = rig.app().review_subject().unwrap();
        let review = rig.app().selected;
        let view = rig.app().view().unwrap();
        let other = view
            .boards()
            .iter()
            .find(|b| Some(b.id) != review)
            .unwrap()
            .id;
        drop(view);
        rig.update(hide);
        settle(&mut rig);
        command_click(&mut rig, &format!("board-{other}"));
        assert_eq!(rig.app().selected, Some(other), "{how}");
        let draft = |app: &mut AppState| app.chats_mut().chat(on.thread()).draft.markdown();
        rig.update(|app, _| assert_eq!(draft(app), "", "{how}"));
    }
}

#[test]
fn a_chat_that_is_lost_starts_again_through_the_gate() {
    let titles = [
        "[🔍 review] Undo deleting a trip (trailhead#37)",
        "[🦉 Owl] review buddy",
    ];
    for (buddy, title) in [false, true].into_iter().zip(titles) {
        let mut rig = talking(buddy);
        let lost = rig.app().review_subject().unwrap();
        rig.update(|app, tx| {
            app.chats_mut().chat(lost.thread()).draft.set("Is it safe?");
            app.recover(&lost, tx);
        });
        assert_eq!(starts(&rig), [title]);
        assert_eq!(rig.app().review_subject(), Some(lost.clone()), "a dry run");
        rig.update(|app, _| {
            let kept = app.chats_mut().chat(lost.thread()).draft.markdown();
            assert_eq!(kept, "Is it safe?");
        });
    }
}

#[test]
fn a_chat_does_not_start_again_without_its_project_or_pull_request() {
    let mut rig = scene_on(outside::rig(), "pr_review/chat");
    let lost = rig.app().review_subject().unwrap();
    let why = |rig: &Rig| {
        let opening = super::super::chat::reopen(rig.app(), &lost, String::new());
        opening.err().unwrap()
    };
    assert!(
        why(&rig).contains("Link a T3 Code project"),
        "{}",
        why(&rig)
    );
    link_project(&mut rig);
    let other = pr(38);
    rig.update(|app, tx| app.show_pull(&other, tx));
    assert!(why(&rig).contains("still being read"), "{}", why(&rig));
}

/// The pull request's chat with the captain's panel open beside it: both chats, and the rig.
fn beside_the_captain() -> (Rig, Subject, Subject) {
    let mut rig = talking(false);
    let board = shown(&rig).board;
    rig.update(|app, tx| {
        let captain = Box::new(Captain::new("captain-thread", app.now()));
        let seat = CoordinatorCommand::SetCaptain(board, Some(captain));
        app.apply(seat, tx).unwrap();
        let edit = PanelEdit::OpenOn(PanelTab::Chat);
        app.apply(UiCommand::Panel { board, edit }, tx).unwrap();
    });
    settle(&mut rig);
    let review = rig.app().review_subject().unwrap();
    let captain = subject::on_show(rig.app()).unwrap();
    assert_eq!(captain.who, Who::Captain);
    for on in [&review, &captain] {
        assert!(is_drawn(&rig, on.thread()), "{:?}", on.who);
    }
    (rig, review, captain)
}

/// What a chat is drawn in.
fn region(thread: &ThreadId) -> String {
    format!("chat-{thread}")
}

fn is_drawn(rig: &Rig, thread: &ThreadId) -> bool {
    let key = region(thread);
    let elements = rig.rt.elements();
    elements.iter().any(|e| e.key.as_deref() == Some(&key))
}

/// Whether the keyboard is in the message box of this chat.
fn is_writing(rig: &Rig, thread: &ThreadId) -> bool {
    let elements = rig.rt.elements();
    let on = elements.iter().find(|e| e.focused).unwrap();
    on.key.as_deref() == Some("composer") && on.path.contains(&region(thread))
}

fn is_open(rig: &Rig, thread: &ThreadId) -> bool {
    rig.app().chats().unwrap().is_open(thread)
}

#[test]
fn two_chats_beside_each_other_are_both_kept_up() {
    let (mut rig, review, captain) = beside_the_captain();
    for on in [&review, &captain] {
        assert!(is_open(&rig, on.thread()), "{:?}", on.who);
    }
    for on in [&review, &captain] {
        let chat = rig.app().chats().unwrap().get(on.thread()).unwrap();
        assert_ne!(format!("{:?}", chat.status), "Loading", "{:?}", on.who);
    }

    // One goes, and the other is still read.
    let board = captain.board;
    rig.update(|app, tx| app.leave_panel(board, tx));
    settle(&mut rig);
    assert!(!is_open(&rig, captain.thread()));
    assert!(is_open(&rig, review.thread()));
    let last = rig.app().chats().unwrap().shown.clone();
    assert_eq!(last, Some(review));
}

#[test]
fn two_chats_beside_each_other_keep_their_rows_of_the_same_id() {
    let (mut rig, review, captain) = beside_the_captain();
    start_afresh(&mut rig, review.thread(), "About the review");
    start_afresh(&mut rig, captain.thread(), "From the captain");
    settle(&mut rig);
    assert!(has(&rig, "About the review") && has(&rig, "From the captain"));
    let built = |rig: &Rig| rig.app().chats().unwrap().built.get();
    let before = built(&rig);
    for _ in 0..10 {
        rig.rt.invalidate();
        rig.rt.frame(1.0 / 60.0);
    }
    assert_eq!(built(&rig), before);
}

#[test]
fn the_keyboard_goes_to_the_chat_that_is_written_in() {
    let (mut rig, review, captain) = beside_the_captain();
    for on in [&review, &captain, &review] {
        rig.update(|app, tx| app.write_in_chat(on.thread(), "Hello", tx));
        settle(&mut rig);
        assert!(is_writing(&rig, on.thread()), "{:?}", on.who);
    }
}

#[test]
fn escape_in_a_review_chat_goes_to_the_list_and_leaves_the_captains_panel() {
    let (mut rig, review, captain) = beside_the_captain();
    rig.update(|app, tx| app.write_in_chat(review.thread(), "Hello", tx));
    settle(&mut rig);
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    assert_eq!(focus(&rig), LIST);
    assert!(is_drawn(&rig, captain.thread()));
}

#[test]
fn a_place_named_in_a_review_chat_leads_to_its_line() {
    let mut rig = talking(false);
    let link = format!("{STORE}:12");
    rig.update(|app, tx| app.open_review_link(&link, tx));
    settle(&mut rig);
    assert_eq!(pull(&rig).tab, Tab::Files);
    assert_eq!(pull(&rig).cursor.as_ref().unwrap().path, STORE);
}

/// With ⌘ held a link is named in the chat it is in, though the captain's is open too.
#[test]
fn a_command_press_on_a_link_in_a_review_chat_names_it_there() {
    let (mut rig, review, captain) = beside_the_captain();
    let place = format!("{STORE}:12");
    let other = pr(38).url();
    for link in [&place, &other] {
        rig.rt.physical_input(PhysicalInput::Modifiers(CMD));
        rig.update(|app, tx| app.open_review_link(link, tx));
        rig.rt.physical_input(PhysicalInput::Modifiers(NONE));
        settle(&mut rig);
    }
    let written = |on: &Subject| {
        let chat = rig.app().chats().unwrap().get(on.thread()).unwrap();
        chat.draft.markdown()
    };
    let words = written(&review);
    assert!(words.contains(&format!("`{place}`")), "{words}");
    assert!(words.contains("[TRL-14 "), "by its card: {words}");
    assert_eq!(written(&captain), "");
    assert_ne!(pull(&rig).tab, Tab::Files);
}

#[test]
fn the_demo_has_words_in_a_review_chat() {
    for buddy in [false, true] {
        let rig = talking(buddy);
        assert!(has(&rig, "What should I look at first?"), "{buddy}");
        assert!(!has(&rig, "can't find this thread"), "{buddy}");
    }
}

#[test]
fn the_model_menus_of_two_chats_open_at_their_own_buttons() {
    let (rig, review, captain) = beside_the_captain();
    for on in [&review, &captain] {
        for control in ["chat-model", "chat-thinking"] {
            let key = format!("{control}-{}", on.thread());
            let elements = rig.rt.elements();
            let mut own = elements.iter().filter(|e| e.key.as_deref() == Some(&key));
            let button = own.next().unwrap_or_else(|| panic!("no {key}"));
            assert!(button.path.contains(&region(on.thread())), "{key}");
            assert!(own.next().is_none(), "{key}");
        }
    }
}
