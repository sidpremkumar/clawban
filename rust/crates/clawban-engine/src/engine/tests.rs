use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::column::ColumnRole::{Done, Todo};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::CanvasId;
use clawban_store::settings::RexSettings;
use clawban_store::workspace::Workspace;

use crate::command::{
    BoardCommand, CanvasCommand, CanvasDraft, CardCommand, CardField, Command, CommandError,
    SettingsCommand,
};
use crate::events::{Change, Event};
use crate::query::Loadable;
use crate::testing::{Rig, agent, changes};

fn rename(card: clawban_domain::ids::CardId, title: &str) -> Command {
    CardCommand::Edit(card, vec![CardField::Title(title.to_owned())]).into()
}

/// Store.batch: observers hear once, at the end.
#[test]
fn several_commands_are_told_as_one() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let [a, b] = ["a", "b"].map(|t| rig.add(board, Todo, t));
    rig.heard();
    let all = [rename(a, "x"), rename(b, "y"), rename(a, "z")];
    let outcome = rig.engine.apply_all(all).unwrap();
    let told = changes(&rig.heard());
    assert_eq!(told, outcome.changes);
    assert_eq!(told.len(), 2);
    for card in [a, b] {
        assert!(told.contains(&Change::CardChanged(card)), "{told:?}");
    }
    assert_eq!(rig.card(a).title, "z");
}

#[test]
fn when_one_of_several_is_refused_none_is_made() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add(board, Todo, "a");
    rig.heard();
    let gone = clawban_domain::ids::CardId::from_bytes([1; 16]);
    let all = [rename(card, "x"), rename(gone, "y")];
    let refused = rig.engine.apply_all(all).unwrap_err();
    assert!(matches!(refused, CommandError::CardGone));
    assert_eq!((rig.card(card).title.as_str(), rig.heard()), ("a", vec![]));
}

#[test]
fn a_command_that_changes_nothing_tells_nothing() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add(board, Todo, "a");
    let before = rig.view();
    rig.heard();
    assert_eq!(rig.engine.apply(rename(card, "a")).unwrap().changes, []);
    assert_eq!(rig.heard(), []);
    assert!(
        std::sync::Arc::ptr_eq(&before, &rig.view()),
        "the view is still good"
    );
}

#[test]
fn subscribers_hear_only_from_when_they_ask_and_may_leave() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let late = rig.engine.subscribe();
    assert_eq!(late.try_iter().count(), 0);
    let gone = rig.engine.subscribe();
    drop(gone);
    rig.add(board, Todo, "a");
    let heard: Vec<Event> = late.try_iter().collect();
    assert!(heard.contains(&Event::Change(Change::CardsChanged(board))));
}

/// What a screen holds costs a command nothing: only the board that changed is copied.
#[test]
fn editing_a_card_copies_no_other_board() {
    let rig = Rig::new();
    let boards: Vec<_> = (0..20)
        .map(|n| rig.project(&format!("Board {n}")))
        .collect();
    let cards = boards.iter().map(|b| rig.add(*b, Todo, "a"));
    let cards: Vec<_> = cards.collect();
    for board in &boards {
        rig.propose(*board, "Offline mode");
    }
    let held = rig.view();
    rig.run(rename(cards[7], "b"));
    let after = rig.view();
    let (held, after) = (held.workspace(), after.workspace());
    assert_eq!(held.cards.get(cards[7]).unwrap().title, "a");
    for (n, board) in boards.iter().enumerate() {
        let on = |w: &Workspace| std::ptr::from_ref(w.boards.get(*board).unwrap());
        assert_eq!(on(held), on(after), "a card isn't part of its board");
        assert!(held.missions[board].is_same(&after.missions[board]));
        let cards = |w: &Workspace| w.cards.on(*board).as_ptr();
        assert_eq!(cards(held) == cards(after), n != 7, "board {n}");
    }
}

/// Readers and writers on several threads never lose a change.
#[test]
fn commands_from_several_threads_all_count() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let column = rig.column(board, Todo);
    let threads = (0..4).map(|n| {
        let engine = rig.engine.clone();
        std::thread::spawn(move || {
            for i in 0..10 {
                let draft = crate::command::CardDraft {
                    board,
                    column,
                    title: format!("{n}-{i}"),
                    notes: String::new(),
                    priority: clawban_domain::card::Priority::None,
                    local_only: false,
                };
                engine.apply(CardCommand::Add(draft)).unwrap();
                assert!(engine.view().cards_on(board).count() > i);
            }
        })
    });
    for thread in threads.collect::<Vec<_>>() {
        thread.join().unwrap();
    }
    assert_eq!(rig.view().cards_on(board).count(), 40);
}

fn publish(rig: &Rig, html: &str) -> (clawban_domain::ids::BoardId, CanvasId) {
    let view = rig.view();
    let board = match view.boards().first() {
        Some(board) => board.id,
        None => rig.project("Work"),
    };
    let canvas = Box::new(CanvasDraft {
        id: Some("status".to_owned()),
        html: html.to_owned(),
        ..CanvasDraft::default()
    });
    rig.run(CanvasCommand::Publish { board, canvas });
    (board, "status".into())
}

#[test]
fn a_canvas_page_loads_later_and_a_new_version_loads_anew() {
    let (rig, later) = Rig::held_back();
    for html in ["one", "two"] {
        let (board, canvas) = publish(&rig, html);
        let page = || rig.engine.canvas_page(board, &canvas);
        rig.heard();
        assert_eq!(page(), Loadable::Loading);
        assert_eq!(page(), Loadable::Loading);
        assert_eq!(rig.heard(), []);
        assert_eq!(later.catch_up(), 1, "it is read once");
        assert_eq!(changes(&rig.heard()), [Change::PageRead(board)]);
        assert_eq!(page(), Loadable::Ready(html.into()));
    }
}

#[test]
fn a_page_that_is_read_at_once_is_there_on_the_first_ask() {
    let rig = Rig::new();
    let (board, canvas) = publish(&rig, "one");
    let page = || rig.engine.canvas_page(board, &canvas);
    assert_eq!(page(), Loadable::Ready("one".into()));
    publish(&rig, "two");
    rig.engine.files().remove_canvas(&canvas);
    assert!(matches!(page(), Loadable::Failed(_)));
}

#[test]
fn a_page_that_cannot_be_read_says_so_and_can_be_tried_again() {
    let (rig, later) = Rig::held_back();
    let (board, canvas) = publish(&rig, "one");
    rig.engine.files().remove_canvas(&canvas);
    let page = || rig.engine.canvas_page(board, &canvas);
    assert_eq!(page(), Loadable::Loading);
    later.catch_up();
    assert!(matches!(page(), Loadable::Failed(_)));
    rig.engine.files().write_canvas(&canvas, "back").unwrap();
    assert!(matches!(page(), Loadable::Failed(_)), "not by itself");
    rig.engine.retry_canvas_page(&canvas);
    assert_eq!(page(), Loadable::Loading);
    later.catch_up();
    assert_eq!(page(), Loadable::Ready("back".into()));
    let unknown = rig.engine.canvas_page(board, &"other".into());
    assert!(matches!(unknown, Loadable::Failed(_)));
}

/// AgentRuntimeTests: testInteractiveRuntimeDefaultsToT3WhenRexDisabled.
#[test]
fn rex_is_used_only_while_the_settings_say_so() {
    let rig = Rig::new();
    assert!(!rig.engine.runtimes().rex_enabled);
    let rex = RexSettings {
        enabled: true,
        ..RexSettings::default()
    };
    rig.run(SettingsCommand::Rex(Box::new(rex)));
    assert!(rig.engine.runtimes().rex_enabled);
}

#[test]
fn everything_is_there_after_a_restart() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add_agent(board, Done, agent("t-1", AgentStatus::Completed));
    rig.run(BoardCommand::SetCompleted(board, true));
    let work = rig.view().workspace().clone();
    let rig = rig.reopened();
    assert_eq!(*rig.view().workspace(), work);
    assert_eq!(
        rig.card(card).agent.unwrap().effective_runtime(),
        RuntimeKind::T3
    );
    assert_eq!(rig.engine.last_save_error(), None);
}
