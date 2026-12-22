//! The chat beside a pull request: starting one, writing in it, and starting it again.

use clawban_domain::agent_runtime::{RuntimeKind, Started};
use clawban_domain::board::Board;
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::review::{ReviewBuddy, ReviewConfig, ReviewPreset};
use clawban_domain::coordinator::{Captain, CoordinatorThread};
use clawban_domain::ids::{BoardId, BuddyId, ThreadId};
use clawban_domain::search::mentions;
use clawban_engine::command::{CoordinatorCommand, Made, PanelEdit, UiCommand};
use clawban_engine::outbound::ThreadAct;
use clawban_store::settings::ui_state::PanelTab;
use rune::PhysicalInput;

use super::*;
use crate::screens::captain::subject::{self, Subject, Who};
use crate::screens::captain::tests::start_afresh;
use crate::screens::pr_review::sheets::Sheet;
use crate::shell::command::Command;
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

/// Where the user goes while T3 Code is starting something: a board with reviews of its own, and one without any.
pub fn elsewhere(rig: &mut Rig, is_review: bool) -> BoardId {
    if !is_review {
        return rig.board("Chores");
    }
    let mut made = None;
    rig.update(|app, tx| {
        let add = BoardCommand::AddReviewBoard(ReviewPreset::Mine);
        made = app.apply(add, tx).map(|outcome| outcome.made);
    });
    let Some(Made::Board(board)) = made else {
        panic!("no board was made");
    };
    board
}

fn started(thread: &str) -> Started {
    Started {
        thread: ThreadId::new(thread),
        link: None,
        runtime: RuntimeKind::T3,
        rex: None,
        branch: None,
        worktree_path: None,
    }
}

fn config_of(rig: &Rig, board: BoardId) -> Option<ReviewConfig> {
    let view = rig.app().view().unwrap();
    view.board(board).unwrap().review.clone()
}

/// Writes in the question field of the pull request on show.
pub fn write_question(rig: &mut Rig, words: &str) {
    let (board, pr) = (rig.app().selected.unwrap(), on_show(rig));
    rig.update(|app, _| {
        let chat = &mut app.reviews_mut().chat;
        chat.asking_mut(board, &pr).question = TextEdit::new(words);
    });
    rig.frames();
}

/// The question for a new chat about `pr` on the board on show.
pub fn question(rig: &Rig, pr: &PrId) -> TextEdit {
    let board = rig.app().selected.unwrap();
    let asking = rig.app().reviews().unwrap().chat.asking(board, pr);
    asking.map_or_else(TextEdit::default, |asking| asking.question.clone())
}

#[test]
fn a_chat_that_starts_late_stays_on_the_board_it_was_asked_on() {
    for is_review in [false, true] {
        let (rig, written) = live_rig();
        let mut rig = scene_on(rig, "pr_review/open");
        link_project(&mut rig);
        let other = elsewhere(&mut rig, is_review);
        let board = rig.app().selected.unwrap();
        let before = config_of(&rig, other);
        *written.starts.lock().unwrap() = Some(started("thread-late"));
        let held = rig.hold_back();
        write_question(&mut rig, "Is the undo tested?");
        rig.update(|app, tx| app.start_review_chat("What are the risks?", tx));
        rig.run(Command::OpenBoard(other));
        assert_eq!(rig.app().selected, Some(other));
        held.catch_up();
        rig.frames();

        let threads = config_of(&rig, board).unwrap().threads;
        let thread = &threads[&pr(37).to_string()].thread_id;
        assert_eq!(thread.as_str(), "thread-late");
        let threads = |config: Option<ReviewConfig>| config.map(|config| config.threads);
        assert_eq!(threads(config_of(&rig, other)), threads(before));
        // What was written beside it isn't lost: the chat has taken the field's place.
        let chat = rig.app().chats().unwrap().get(thread).unwrap();
        assert_eq!(chat.draft.markdown(), "Is the undo tested?");
    }
}

/// One board waits for T3 Code, and only that one. What went wrong is said where it was asked, also after the user was
/// elsewhere.
#[test]
fn a_start_is_only_under_way_on_its_own_board_and_pull_request() {
    let (rig, written) = live_rig();
    let mut rig = scene_on(rig, "pr_review/open");
    link_project(&mut rig);
    let other = elsewhere(&mut rig, true);
    let board = rig.app().selected.unwrap();
    let failed = |rig: &Rig, on: BoardId, about: &PrId| {
        let asking = rig.app().reviews().unwrap().chat.asking(on, about);
        asking.is_some_and(|asking| asking.error.is_some())
    };

    // The first one fails.
    let held = rig.hold_back();
    write_question(&mut rig, "What are the risks?");
    rig.click("review-question-start");
    rig.frames();
    assert!(has(&rig, "Starting the thread…"));
    rig.update(|app, tx| app.start_review_chat("What are the risks?", tx));

    // Another pull request of the board, and the same one on another board, have nothing under way.
    let select = |rig: &mut Rig, number| {
        rig.update(|app, tx| app.show_pull(&pr(number), tx));
        settle(rig);
    };
    select(&mut rig, 38);
    assert!(!has(&rig, "Starting the thread…"));
    assert_eq!(question(&rig, &pr(38)).text, "");
    rig.run(Command::OpenBoard(other));
    link_project(&mut rig);
    select(&mut rig, 37);
    assert!(!has(&rig, "Starting the thread…"));
    write_question(&mut rig, "Another one");
    held.catch_up();
    rig.frames();
    assert_eq!(written.started.lock().unwrap().len(), 1, "only once");
    assert!(!failed(&rig, other, &pr(37)));
    assert_eq!(question(&rig, &pr(37)).text, "Another one");

    rig.run(Command::OpenBoard(board));
    assert!(!failed(&rig, board, &pr(38)));
    select(&mut rig, 37);
    assert!(failed(&rig, board, &pr(37)));
    assert_eq!(question(&rig, &pr(37)).text, "What are the risks?");
    assert!(!has(&rig, "Starting the thread…"));
}

#[test]
fn a_buddy_that_starts_late_stays_on_the_board_it_was_asked_on() {
    for is_review in [false, true] {
        let (rig, written) = live_rig();
        let mut rig = scene_on(rig, "pr_review/open");
        link_project(&mut rig);
        let other = elsewhere(&mut rig, is_review);
        let board = rig.app().selected.unwrap();
        rig.update(|app, tx| app.open_review_sheet(Sheet::buddy(), tx));
        rig.update(|app, _| app.new_buddy_mut().name = TextEdit::new("Owl"));

        // It fails first: that is said on its own sheet, and no sheet opens on the other board.
        let held = rig.hold_back();
        rig.update(AppState::start_buddy);
        rig.run(Command::OpenBoard(other));
        held.catch_up();
        rig.frames();
        let sheets = &rig.app().reviews().unwrap().sheets;
        assert_eq!(sheets.keys().collect::<Vec<_>>(), [&Some(board)]);
        rig.run(Command::OpenBoard(board));
        assert!(rig.app().new_buddy().unwrap().error.is_some());

        *written.starts.lock().unwrap() = Some(started("thread-owl"));
        rig.update(AppState::start_buddy);
        rig.run(Command::OpenBoard(other));
        held.catch_up();
        rig.frames();
        let config = config_of(&rig, board).unwrap();
        assert_eq!(config.buddies.len(), 1);
        assert_eq!(config.buddies[0].name, "Owl");
        assert_eq!(config.active_buddy, Some(config.buddies[0].id));
        let there = config_of(&rig, other);
        assert_eq!(there.is_some(), is_review);
        assert!(there.is_none_or(|config| config.buddies.is_empty()));
        assert!(rig.app().reviews().unwrap().sheets.is_empty());
    }
}

/// A link can put another review board on show while a sheet is open. What is typed stays with its own board.
#[test]
fn a_review_sheet_stays_with_its_board() {
    let mut rig = scene_on(outside::rig(), "pr_review/open");
    let other = elsewhere(&mut rig, true);
    let board = rig.app().selected.unwrap();
    rig.update(|app, tx| app.open_review_settings(tx));
    let field = rig.app().reviews().unwrap().sheets[&Some(board)].field();
    rig.update(|app, _| app.board_form().searches = TextEdit::new("repo:demo/trailhead"));
    rig.run(Command::OpenLink(DeepLink::Board(other)));
    settle(&mut rig);
    assert!(!has(&rig, "Review Board Settings"));
    assert!(rig.app().has_open_draft(), "it is kept for its board");
    rig.run(Command::OpenLink(DeepLink::Board(board)));
    settle(&mut rig);
    assert!(has(&rig, "Review Board Settings"));
    let elements = rig.rt.elements();
    let focused = elements.iter().find(|e| e.focused).unwrap();
    assert_eq!(focused.key.as_deref(), Some(field), "typing goes on in it");
    rig.update(AppState::save_review_settings);
    let queries = |rig: &Rig, id| config_of(rig, id).unwrap().queries;
    assert_eq!(queries(&rig, board), ["repo:demo/trailhead"]);
    assert_ne!(queries(&rig, other), ["repo:demo/trailhead"]);

    // Once its board is gone nobody can go back to it, so an update doesn't wait for it.
    rig.update(|app, tx| app.open_review_settings(tx));
    rig.update(|app, _| app.board_form().searches = TextEdit::new("Half a thought"));
    assert!(rig.app().has_open_draft());
    rig.update(|app, tx| {
        app.apply(BoardCommand::Delete(board), tx);
    });
    assert!(!rig.app().has_open_draft());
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
        rig.update(|app, tx| {
            let board = app.review_board().unwrap().board;
            app.add_buddy(board, owl, tx);
        });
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

/// The files that are viewed fold when they are read first: the ones of the board that asked, not of where the user is
/// by then.
#[test]
fn files_that_are_read_late_open_as_on_the_board_they_were_asked_on() {
    for is_viewed in [false, true] {
        let mut rig = open();
        let other = elsewhere(&mut rig, true);
        let store = if is_viewed {
            vec![STORE.to_owned()]
        } else {
            vec![]
        };
        let held = rig.hold_back();
        rig.update(|app, tx| {
            *app.pull_mut(&pr(37)) = Pull::default();
            app.edit_review(ReviewEdit::Viewed(pr(37).to_string(), store), tx);
            app.read_files(&pr(37), true, tx);
        });
        rig.run(Command::OpenBoard(other));
        held.catch_up();
        rig.frames();
        let pull = rig.app().pull(&pr(37)).unwrap();
        assert!(!pull.files.is_empty());
        assert_eq!(pull.open.contains(STORE), !is_viewed);
    }
}
