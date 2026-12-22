//! The chats of a review board: one for each pull request, and the buddies'. Its screen starts them again.

use clawban_domain::board::review::ReviewBuddy;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, BuddyId};
use clawban_engine::command::{BoardCommand, ReviewEdit};
use clawban_engine::outbound::{Act, Answer};

use super::*;
use crate::screens::bridge::act::Sent;
use crate::screens::captain::note::Note;
use crate::screens::captain::starts::Opening;
use crate::screens::captain::subject::Subject;

pub const PR: &str = "demo/trailhead#7";
const LOST: &str = "Thread mcp:old not found";

pub fn thread(id: &str) -> CoordinatorThread {
    let view = Rig::new();
    let board = view.board("Trailhead");
    let view = view.app().view().unwrap();
    let captain = view.board(board).unwrap().captain.clone().unwrap();
    CoordinatorThread {
        thread_id: ThreadId::new(id),
        ..captain.thread
    }
}

fn buddy(thread: CoordinatorThread) -> ReviewBuddy {
    ReviewBuddy {
        id: BuddyId::from_bytes([5; 16]),
        name: "Ranger".to_owned(),
        emoji: "🌲".to_owned(),
        created_at: thread.started_at,
        thread,
        prs: vec![PR.to_owned()],
        retired_at: None,
    }
}

/// A review board with a thread for the pull request and one for the buddy, in a dry run.
pub fn rig() -> (Rig, BoardId) {
    let mut rig = outside::rig();
    let board = rig.board("Trailhead");
    let (pr, own) = (thread("mcp:pr"), buddy(thread("mcp:buddy")));
    rig.update(|app, tx| {
        app.apply(BoardCommand::SetReviewBoard(board, true), tx);
        for edit in [
            ReviewEdit::Thread(PR.to_owned(), Some(pr)),
            ReviewEdit::Buddies(vec![own]),
        ] {
            app.apply(BoardCommand::EditReview(board, Box::new(edit)), tx);
        }
    });
    (rig, board)
}

pub fn whose(rig: &Rig, board: BoardId, who: Who) -> Option<Subject> {
    let view = rig.app().view().unwrap();
    Subject::of(&view, view.board(board).unwrap(), who)
}

pub fn both() -> [Who; 2] {
    [
        Who::PrChat(PR.to_owned()),
        Who::ReviewBuddy(BuddyId::from_bytes([5; 16])),
    ]
}

/// What PR Review does: starts a thread and keeps it on the board.
#[expect(clippy::unnecessary_wraps, reason = "it can fail for others")]
fn reopen(_: &AppState, lost: &Subject, message: String) -> Result<Opening, String> {
    let (board, who) = (lost.board, lost.who.clone());
    let new = thread("mcp:new");
    Ok(Box::new(move |desk| {
        let edit = if let Who::PrChat(pr) = who {
            assert_eq!(message, "Is it safe?", "its opening has the message");
            ReviewEdit::Thread(pr, Some(new))
        } else {
            assert_eq!(message, "", "it is sent afterwards");
            ReviewEdit::Buddies(vec![buddy(new)])
        };
        let edit = BoardCommand::EditReview(board, Box::new(edit));
        desk.tools.engine.apply(edit).map_err(|e| e.to_string())?;
        Ok(Answer::Done(()))
    }))
}

/// The thread of `on` turns out to be lost as "Is it safe?" is sent.
fn lose(rig: &mut Rig, on: &Subject) {
    rig.update(|app, tx| {
        let chat = app.chats_mut().chat(on.thread());
        chat.draft.set("Is it safe?");
        let (post, _) = chat.post();
        let lost = Sent::Failed(LOST.to_owned());
        app.sent(on, post, &lost, &Note::default(), tx);
    });
}

fn offered(rig: &Rig, on: &Subject) -> Option<&'static str> {
    let chat = chats(rig).get(on.thread()).unwrap();
    chat.notice.as_ref().unwrap().start
}

#[test]
fn a_pull_requests_chat_and_a_buddys_are_found_on_their_board() {
    let (rig, board) = rig();
    let [pr, own] = both().map(|who| whose(&rig, board, who).unwrap());
    assert_eq!(pr.thread().as_str(), "mcp:pr");
    assert_eq!(own.thread().as_str(), "mcp:buddy");
    assert_eq!(pr.who.name(), "agent", "as Swift's message box says");
    let other = Who::PrChat("demo/trailhead#8".to_owned());
    assert_eq!(whose(&rig, board, other), None);
    let chores = rig.board("Chores");
    assert!(both().map(|who| whose(&rig, chores, who)) == [None, None]);
}

#[test]
fn a_review_boards_chat_starts_again_as_its_screen_says() {
    let words = [
        ("New Chat & Send", "Started new PR chat & sent your message"),
        (
            "New Buddy & Send",
            "Started new buddy session & sent your message",
        ),
    ];
    for (who, (button, toast)) in both().into_iter().zip(words) {
        let (mut rig, board) = rig();
        let lost = whose(&rig, board, who.clone()).unwrap();
        lose(&mut rig, &lost);
        assert_eq!(offered(&rig, &lost), None, "nobody knows how");
        rig.update(|app, _| app.chats_mut().reopen = Some(reopen));
        lose(&mut rig, &lost);
        assert_eq!(offered(&rig, &lost), Some(button));

        rig.update(|app, tx| app.recover(&lost, tx));
        assert!(toasts(&rig)[0].contains(toast), "{:?}", toasts(&rig));
        let new = whose(&rig, board, who.clone()).unwrap();
        assert_eq!(new.thread().as_str(), "mcp:new");
        let old = chats(&rig).get(lost.thread()).unwrap();
        assert!(!old.can_send() && old.notice.is_none());
        let sent = outside::withheld(&rig)
            .into_iter()
            .filter_map(|act| match act {
                // The services send some of their own.
                Act::Send { thread, message } if thread == *new.thread() => Some(message),
                _ => None,
            });
        let sent: Vec<_> = sent.collect();
        if matches!(who, Who::PrChat(_)) {
            assert_eq!(sent, [""; 0], "the opening had it");
        } else {
            assert_eq!(sent, ["Is it safe?"]);
        }
    }
}

#[test]
fn why_a_chat_cannot_start_again_is_told_and_nothing_is_lost() {
    let (mut rig, board) = rig();
    let [who, _] = both();
    let lost = whose(&rig, board, who.clone()).unwrap();
    lose(&mut rig, &lost);
    rig.update(|app, tx| {
        app.chats_mut().reopen = Some(|_, _, _| Err("GitHub is still being read.".to_owned()));
        app.recover(&lost, tx);
    });
    let said = &toasts(&rig)[0];
    assert!(said.contains("Couldn't start new PR chat"), "{said}");
    assert!(said.contains("GitHub is still being read."), "{said}");
    assert!(chats(&rig).get(lost.thread()).unwrap().can_send());
    assert!(!chats(&rig).starts.is_starting(board, &who));
}

#[test]
fn words_can_be_put_in_the_message_of_any_chat() {
    let (mut rig, board) = rig();
    let [who, _] = both();
    let on = whose(&rig, board, who).unwrap();
    rig.update(|app, tx| {
        app.write_in_chat(on.thread(), "`TripStore`", tx);
        app.write_in_chat(on.thread(), "line 12", tx);
    });
    let written = chats(&rig).get(on.thread()).unwrap().draft.markdown();
    assert_eq!(written.trim(), "`TripStore` line 12");
}

/// The chat's own acts reach the engine's gate, which holds them back and has them on its list.
#[test]
fn a_dry_run_lists_what_the_chat_would_have_done() {
    let mut rig = outside::rig();
    let board = rig.board("Trailhead");
    let on = whose(&rig, board, Who::Captain).unwrap();
    rig.update(|app, tx| {
        app.chats_mut().chat(on.thread()).draft.set("Hello");
        app.send_draft(&on, false, tx);
        app.stop_turn(&on, tx);
        app.recover(&on, tx);
    });
    let mut acts = outside::withheld(&rig);
    // The services settle old threads meanwhile.
    acts.retain(|act| match act {
        Act::Send { thread, .. } | Act::ChangeThread { thread, .. } => thread == on.thread(),
        Act::StartCoordinator { .. } => true,
        _ => false,
    });
    assert!(
        matches!(
            &acts[..],
            [
                Act::Send { .. },
                Act::ChangeThread { .. },
                Act::StartCoordinator { .. }
            ]
        ),
        "{acts:?}"
    );
    let post = &chats(&rig).get(on.thread()).unwrap().posts[0];
    assert!(matches!(post.fate, Fate::NotSent(_)));
}
