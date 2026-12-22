//! What is typed to somebody holds an update back while they are there to be told.

use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::command::{BoardCommand, CardCommand};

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

/// A thread that takes over gets the message, and with it whose it is.
#[test]
fn a_message_that_was_handed_over_goes_with_its_board_too() {
    let (mut rig, board, other) = typed();
    let (old, new) = (shown(&rig), ThreadId::new("new"));
    rig.run(Command::OpenBoard(other));
    rig.update(|app, _| app.chats_mut().hand_over(&old, &new));
    assert!(waits(&rig));
    delete(&mut rig, board);
    assert!(!waits(&rig));
}

/// An agent goes with its card, also to another board.
#[test]
fn a_message_to_an_agent_lives_as_long_as_its_card() {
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
    rig.update(|app, tx| {
        app.apply(CardCommand::Delete(card), tx).unwrap();
    });
    assert!(!waits(&rig));
}
