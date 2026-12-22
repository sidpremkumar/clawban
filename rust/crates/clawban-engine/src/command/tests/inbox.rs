use std::collections::BTreeSet;

use clawban_domain::ids::{BoardId, InboxItemId};
use clawban_domain::inbox::messages::Responder;
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::time::Span;

use crate::command::{CommandError, Digest, InboxCommand, InboxMark, RESOLVED_LIMIT};
use crate::events::Change;
use crate::testing::{Rig, T0};

fn add(rig: &Rig, board: BoardId, id: &str) -> InboxItemId {
    let item = InboxItem::new(id.into(), InboxKind::Decision, "Pick", "Which one?", T0);
    let item = Box::new(item);
    let added = rig.run(InboxCommand::Add { board, item });
    assert_eq!(added.changes, [Change::InboxChanged(board)]);
    id.into()
}

fn answer(board: BoardId, item: &InboxItemId, answer: &str, by: Responder) -> InboxCommand {
    InboxCommand::Answer {
        board,
        item: item.clone(),
        answer: answer.to_owned(),
        by,
    }
}

fn get(rig: &Rig, id: &InboxItemId) -> InboxItem {
    rig.view().inbox_item(id.as_str()).unwrap().item.clone()
}

#[test]
fn items_are_resolved_once_and_only_the_latest_are_kept() {
    let rig = Rig::new();
    let board = rig.personal("Work");
    let ids: Vec<_> = (0..55)
        .map(|i| add(&rig, board, &format!("ib-{i:06x}")))
        .collect();
    assert_eq!(rig.board(board).open_inbox_count(), 55);
    let typed = ids[3].as_str().to_uppercase();
    assert_eq!(rig.view().inbox_item(&typed).unwrap().item.id, ids[3]);
    for (i, id) in ids.iter().enumerate() {
        rig.fakes.clock.advance(Span::seconds(1));
        rig.run(answer(board, id, &format!("A{i}"), Responder::User));
    }
    let after = rig.board(board);
    let resolved = after.resolved_inbox();
    assert_eq!(
        (after.open_inbox_count(), resolved.len()),
        (0, RESOLVED_LIMIT)
    );
    let words = |i: Option<&&InboxItem>| i.unwrap().resolution.clone().unwrap();
    assert_eq!(words(resolved.first()), "A54", "the newest first");
    assert_eq!(words(resolved.last()), "A5", "the oldest five went");
    assert!(rig.view().inbox_item(ids[0].as_str()).is_none());
    let again = rig.refuse(answer(board, &ids[54], "again", Responder::User));
    assert!(matches!(again, CommandError::ItemGone));
}

#[test]
fn a_resolution_says_who_and_what() {
    let rig = Rig::new();
    let board = rig.personal("Work");
    let resolution = |id: &str, command: fn(BoardId, InboxItemId) -> InboxCommand| {
        let id = add(&rig, board, id);
        rig.run(command(board, id.clone()));
        let item = get(&rig, &id);
        assert_eq!(item.resolved_at, Some(T0));
        item.resolution.unwrap()
    };
    let words = resolution("ib-1", |b, i| {
        answer(b, &i, " the \n first ", Responder::User)
    });
    assert_eq!(words, "the first");
    let words = resolution("ib-2", |b, i| answer(b, &i, "both", Responder::Captain));
    assert_eq!(words, "Captain: both");
    let dismiss = |board, item, by| InboxCommand::Dismiss { board, item, by };
    let words = resolution("ib-3", |b, i| InboxCommand::Dismiss {
        board: b,
        item: i,
        by: Responder::User,
    });
    assert_eq!(words, "Dismissed");
    let id = add(&rig, board, "ib-4");
    rig.run(dismiss(board, id.clone(), Responder::Captain));
    assert_eq!(get(&rig, &id).resolution.unwrap(), "Captain dismissed it");
    let id = add(&rig, board, "ib-5");
    let blank = rig.refuse(answer(board, &id, " \n", Responder::User));
    assert!(matches!(blank, CommandError::NoAnswer));
}

#[test]
fn a_withdrawal_is_news_only_to_a_captain_that_knew() {
    let rig = Rig::new();
    let board = rig.personal("Work");
    let [unheard, heard] = ["ib-1", "ib-2"].map(|id| add(&rig, board, id));
    let what = InboxMark::Digested(Digest::First);
    let items = BTreeSet::from([heard.clone()]);
    rig.run(InboxCommand::Mark { board, items, what });
    for item in [&unheard, &heard] {
        rig.run(InboxCommand::Withdraw {
            board,
            item: item.clone(),
            why: "Found it".to_owned(),
        });
        assert_eq!(get(&rig, item).resolution.as_deref(), Some("Found it"));
    }
    assert_eq!(get(&rig, &unheard).withdrawn_unheard_at, None);
    assert_eq!(get(&rig, &heard).withdrawn_unheard_at, Some(T0));
    // The next digest tells it.
    let items = BTreeSet::from([heard.clone()]);
    rig.run(InboxCommand::Mark { board, items, what });
    assert_eq!(get(&rig, &heard).withdrawn_unheard_at, None);
}

#[test]
fn an_item_the_captain_holds_leaves_the_users_count() {
    let rig = Rig::new();
    let board = rig.personal("Work");
    let id = add(&rig, board, "ib-1");
    let hold = |held| InboxCommand::Hold {
        board,
        item: id.clone(),
        held,
    };
    assert!(matches!(rig.refuse(hold(true)), CommandError::NoCaptain));
    rig.set_captain(board, "cap");
    rig.set_minion(board, "minion");
    let waiting = || rig.view().waiting_count(rig.seen()).inbox;
    assert_eq!(waiting(), 0, "the captain looks at it first");
    let items = BTreeSet::from([id.clone()]);
    let what = InboxMark::Reviewed;
    rig.run(InboxCommand::Mark { board, items, what });
    assert_eq!(waiting(), 1);
    rig.run(hold(true));
    assert_eq!(waiting(), 0);
    assert!(get(&rig, &id).is_open(), "nothing is resolved");
    assert_eq!(rig.run(hold(true)).changes, []);
    rig.run(hold(false));
    assert_eq!(waiting(), 1);
}

#[test]
fn marks_keep_their_first_time_but_a_new_digest_counts_again() {
    let rig = Rig::new();
    let board = rig.personal("Work");
    let id = add(&rig, board, "ib-1");
    let later = T0 + Span::minutes(1);
    let mark = |what| {
        let items = BTreeSet::from([id.clone()]);
        rig.run(InboxCommand::Mark { board, items, what });
        get(&rig, &id)
    };
    mark(InboxMark::Digested(Digest::First));
    for what in [
        InboxMark::Reviewed,
        InboxMark::Notified,
        InboxMark::Presented,
    ] {
        mark(what);
    }
    rig.fakes.clock.advance(Span::minutes(1));
    mark(InboxMark::Digested(Digest::First));
    mark(InboxMark::Reviewed);
    mark(InboxMark::Notified);
    let item = mark(InboxMark::Presented);
    for at in [
        item.digested_at,
        item.reviewed_at,
        item.notified_at,
        item.presented_at,
    ] {
        assert_eq!(at, Some(T0));
    }
    let item = mark(InboxMark::Digested(Digest::Again));
    assert_eq!((item.digested_at, item.auto_resent_at), (Some(later), None));
    let item = mark(InboxMark::Digested(Digest::AgainByItself));
    assert_eq!(item.auto_resent_at, Some(later));
    assert_eq!(mark(InboxMark::UserSpoke).user_spoke_at, Some(later));
}
