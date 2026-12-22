use clawban_kit::board::{CardMove, Slot};
use rune::machine::Seq;

use super::canvas::{CanvasEffect, CanvasEvent, CanvasState, step};
use super::model::{ChatMessage, Column};
use super::nav::{Nav, Place, Thread};
use super::store::{Chat, InboxItem, Store};

fn waiting(store: &Store) -> Vec<String> {
    let inbox = store.inbox();
    let name = |item: &InboxItem<'_>| match item {
        InboxItem::Decision(mission, _) => mission.id.clone(),
        InboxItem::Card(card) => card.id.clone(),
    };
    inbox.iter().map(name).collect()
}

fn texts(messages: &[ChatMessage]) -> Vec<&str> {
    messages.iter().map(|each| each.text.as_str()).collect()
}

#[test]
fn the_inbox_has_decisions_and_then_the_cards_that_wait() {
    let store = Store::mock();
    let waiting = waiting(&store);
    assert_eq!(waiting[0], "canvas-everywhere");
    let cards = &waiting[1..];
    assert!(!cards.is_empty());
    assert!(cards.iter().all(|id| store.card(id).unwrap().is_waiting()));
}

#[test]
fn an_answer_puts_the_agent_back_to_work_and_is_sent_to_it() {
    let mut store = Store::mock();
    let before = store.messages(&Chat::Card("CLW-212".into())).len();
    store.answer("CLW-212", "Require a review", 5.0);
    let card = store.card("CLW-212").unwrap();
    assert_eq!(card.column, Column::Working);
    assert_eq!(card.summary, "Working on: Require a review");
    assert!(!waiting(&store).contains(&"CLW-212".to_owned()));
    let chat = Chat::Card("CLW-212".into());
    assert_eq!(store.messages(&chat).len(), before + 1);
    // A second answer has no question to answer.
    store.answer("CLW-212", "Something else", 5.0);
    assert_eq!(store.messages(&chat).len(), before + 1);
}

#[test]
fn a_decision_is_recorded_as_yours() {
    let mut store = Store::mock();
    store.decide("canvas-everywhere", "Yes, on both");
    let mission = store.mission("canvas-everywhere").unwrap();
    assert_eq!(mission.question, None);
    let last = mission.decisions.last().unwrap();
    assert_eq!((last.text.as_str(), last.by_owner), ("Yes, on both", true));
    assert_eq!(last.id, format!("D{}", mission.decisions.len()));
    let chat = store.messages(&Chat::Mission("canvas-everywhere".into()));
    assert!(texts(chat).contains(&"Yes, on both"));
}

#[test]
fn only_a_card_in_review_can_be_approved() {
    let mut store = Store::mock();
    store.approve("CLW-208");
    assert_eq!(store.card("CLW-208").unwrap().column, Column::Done);
    store.approve("CLW-212");
    assert_eq!(store.card("CLW-212").unwrap().column, Column::NeedsYou);
}

#[test]
fn a_reply_comes_after_a_moment_and_an_empty_message_is_not_sent() {
    let mut store = Store::mock();
    let chat = Chat::Board(store.board().id.clone());
    let before = store.messages(&chat).len();
    assert!(!store.send(chat.clone(), "  \n", 10.0));
    assert_eq!(store.next_due(), None);
    assert!(store.send(chat.clone(), " Ship it ", 10.0));
    assert_eq!(texts(store.messages(&chat)).last(), Some(&"Ship it"));
    let due = store.next_due().unwrap();
    assert!(!store.poll(due - 0.1));
    assert!(store.poll(due));
    assert_eq!(store.messages(&chat).len(), before + 2);
    assert_eq!(store.next_due(), None);
}

#[test]
fn a_dropped_card_is_in_its_new_place() {
    let mut store = Store::mock();
    let first = |store: &Store, column| -> Vec<String> {
        let items = store.board().items_in(column);
        items.map(|item| item.id.clone()).collect()
    };
    let to = Slot::new(Column::Done.label(), 0);
    store.move_card(&CardMove {
        card: "CLW-212".into(),
        from: Slot::new(Column::NeedsYou.label(), 0),
        to,
    });
    assert_eq!(first(&store, Column::Done)[0], "CLW-212");
    assert!(!first(&store, Column::NeedsYou).contains(&"CLW-212".to_owned()));
}

#[test]
fn boards_have_their_own_missions_and_inbox() {
    let mut store = Store::mock();
    store.switch_board("nowhere");
    assert_eq!(store.board().id, "clawban");
    store.switch_board("personal");
    assert!(store.inbox().is_empty());
    assert_eq!(store.board_missions().count(), 0);
}

#[test]
fn a_thread_opens_on_captain_and_closes_the_card() {
    let mut nav = Nav::default();
    nav.go(Place::Board);
    nav.open_card("CLW-212");
    nav.open_thread(Thread::Mission("review-gate".into()));
    assert_eq!((nav.place, nav.card.as_deref()), (Place::Captain, None));
    assert_eq!(nav.chat("clawban"), Chat::Mission("review-gate".into()));
}

#[test]
fn going_back_from_a_card_leaves_you_where_you_were() {
    let mut nav = Nav::default();
    nav.go(Place::Inbox);
    nav.open_card("CLW-212");
    nav.back();
    assert_eq!((nav.place, nav.card), (Place::Inbox, None));
}

#[test]
fn a_canvas_loads_once_and_can_be_tried_again() {
    let (mut state, mut seq) = (CanvasState::Idle, Seq::new());
    let mut load = |state: &mut CanvasState, event| {
        let effects = step(state, &mut seq, event);
        let mut attempts = effects.into_iter().map(|CanvasEffect::Load(a)| a);
        attempts.next()
    };
    let first = load(&mut state, CanvasEvent::Appeared).unwrap();
    assert_eq!(load(&mut state, CanvasEvent::Appeared), None);
    load(&mut state, CanvasEvent::Failed(first, "No memory".into()));
    assert_eq!(state, CanvasState::Failed("No memory".into()));
    let second = load(&mut state, CanvasEvent::Retry).unwrap();
    // News of the first load comes too late.
    load(&mut state, CanvasEvent::Finished(first));
    assert_eq!(state, CanvasState::Loading(second));
    load(&mut state, CanvasEvent::Finished(second));
    assert_eq!(state, CanvasState::Shown(second));
    // Its process can still stop.
    load(&mut state, CanvasEvent::Failed(second, "Stopped".into()));
    assert_eq!(state, CanvasState::Failed("Stopped".into()));
}
