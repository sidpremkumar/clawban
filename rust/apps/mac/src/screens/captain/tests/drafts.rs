//! What is typed to somebody holds an update back while they are there to be told.

use clawban_domain::coordinator::{Captain, CoordinatorThread};
use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::command::{BoardCommand, CardCommand, ReviewEdit};
use clawban_engine::recycle::swap::Recycled;

use super::review::{self, thread};
use super::*;
use crate::update::waiting::is_put_off;

/// Whether an update that nobody asked for waits.
fn waits(rig: &Rig) -> bool {
    is_put_off(true, rig.app().has_open_draft())
}

fn delete(rig: &mut Rig, board: BoardId) {
    rig.update(|app, tx| {
        app.apply(BoardCommand::Delete(board), tx).unwrap();
    });
}

/// The captain's chat with something typed, its board, and another one.
fn typed() -> (Rig, BoardId, BoardId) {
    let mut rig = scene("captain/chat");
    assert!(!waits(&rig));
    write(&mut rig, "Half a thought");
    assert!(waits(&rig));
    let (board, other) = (rig.app().selected.unwrap(), rig.board("Chores"));
    assert_ne!(board, other);
    (rig, board, other)
}

#[test]
fn a_message_to_the_captain_of_a_deleted_board_holds_no_update_back() {
    let (mut rig, board, _) = typed();
    delete(&mut rig, board);
    assert!(!waits(&rig));
}

#[test]
fn a_message_to_the_captain_of_a_living_board_holds_an_update_back() {
    let (mut rig, _, other) = typed();
    rig.run(Command::OpenBoard(other));
    assert!(waits(&rig), "it is kept while another board is on show");
    delete(&mut rig, other);
    assert!(waits(&rig), "another board is deleted");
}

fn seat(rig: &mut Rig, board: BoardId, captain: Option<CoordinatorThread>) {
    let captain = captain.map(|thread| Box::new(Captain { thread }));
    rig.update(|app, tx| {
        app.apply(CoordinatorCommand::SetCaptain(board, captain), tx)
            .unwrap();
    });
}

/// The board lives on. Another captain has a chat of its own, without what was typed to the last one.
#[test]
fn a_message_to_a_captain_who_was_removed_holds_no_update_back() {
    let (mut rig, board, _) = typed();
    let before = thread(shown(&rig).as_str());
    seat(&mut rig, board, None);
    assert!(!waits(&rig));
    seat(&mut rig, board, Some(thread("another")));
    assert!(!waits(&rig));
    seat(&mut rig, board, Some(before));
    assert!(waits(&rig), "one can write to it again");
}

/// The seat has its new session before the app hears of it and hands it the message. An update in between would lose it.
#[test]
fn a_message_holds_an_update_back_all_the_while_its_captain_is_replaced() {
    let (mut rig, board, _) = typed();
    let at = (board, Who::Captain);
    let (old, new) = (shown(&rig), ThreadId::new("new"));
    rig.update(|app, _| {
        let swaps = &mut app.chats_mut().pressure.swaps;
        swaps.entry(at.clone()).or_default().is_running = true;
    });
    seat(&mut rig, board, Some(thread("new")));
    assert!(waits(&rig), "it is still in the old one's chat");
    let done = Recycled::Replaced {
        old: old.clone(),
        new: new.clone(),
        is_old_retired: true,
    };
    rig.update(|app, tx| app.recycled(&at, Ok(done), app.now(), tx));
    assert!(!chats(&rig).get(&old).unwrap().can_send());
    assert!(chats(&rig).get(&new).unwrap().can_send());
    assert!(waits(&rig));
    delete(&mut rig, board);
    assert!(!waits(&rig), "it went along with whose it is");
}

/// A pull request's chat and a buddy's go one by one, or both with the board's review mode.
#[test]
fn a_message_in_a_review_goes_with_its_thread_or_the_review_mode() {
    let [pr, buddy] = review::both();
    let off = |board| BoardCommand::SetReviewBoard(board, false);
    let edit = |board, edit| BoardCommand::EditReview(board, Box::new(edit));
    let no_thread = |board| edit(board, ReviewEdit::Thread(review::PR.to_owned(), None));
    let no_buddy = |board| edit(board, ReviewEdit::Buddies(Vec::new()));
    let ends: [(Who, &dyn Fn(BoardId) -> BoardCommand); 4] = [
        (pr.clone(), &off),
        (pr, &no_thread),
        (buddy.clone(), &off),
        (buddy, &no_buddy),
    ];
    for (who, end) in ends {
        let (mut rig, board) = review::rig();
        let on = review::whose(&rig, board, who).unwrap();
        rig.update(|app, tx| {
            app.open_chat_of(on.clone(), tx);
            app.chats_mut().chat(on.thread()).draft.set("Is it safe?");
        });
        assert!(waits(&rig), "{:?}", on.who);
        rig.update(|app, tx| {
            app.apply(end(board), tx).unwrap();
        });
        assert!(!waits(&rig), "{:?}", on.who);
    }
}

/// An agent goes with its card, also to another board.
#[test]
fn a_message_to_an_agent_lives_as_long_as_its_card_has_it() {
    let mut rig = scene("captain/chat");
    let (board, other) = (rig.app().selected.unwrap(), rig.board("Chores"));
    let card: CardId = {
        let view = rig.app().view().unwrap();
        let can_chat = |card: &&clawban_domain::card::Card| {
            card.agent.as_ref().is_some_and(|agent| agent.can_chat())
        };
        view.cards_on(board).find(can_chat).unwrap().id
    };
    rig.run(Command::OpenAgent(card));
    write(&mut rig, "Half a thought");
    rig.update(|app, tx| {
        let to_other = CardCommand::MoveToBoard { card, board: other };
        app.apply(to_other, tx).unwrap();
    });
    delete(&mut rig, board);
    assert!(waits(&rig), "it is on the other board now");
    // Its agent is let go of, comes back, and then the card is deleted.
    let agent = {
        let view = rig.app().view().unwrap();
        view.card(card).unwrap().agent.clone().map(Box::new)
    };
    for (end, still) in [
        (CardCommand::SetAgent(card, None), false),
        (CardCommand::SetAgent(card, agent), true),
        (CardCommand::Delete(card), false),
    ] {
        rig.update(|app, tx| {
            app.apply(end, tx).unwrap();
        });
        assert_eq!(waits(&rig), still);
    }
}
