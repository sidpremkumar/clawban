use super::*;
use crate::board::fixtures::*;
use crate::coordinator::updates::{self, CURRENT_VERSION, Role};

/// A project board with a canceled column too.
fn board() -> Board {
    let mut board = project_board("Subs");
    board.columns.push(column("Canceled", ColumnRole::Canceled));
    board
}

fn card(
    board: &Board,
    title: &str,
    role: ColumnRole,
    identifier: Option<&str>,
    parent: Option<&str>,
) -> Card {
    let mut card = card_in(board, role, title);
    card.linear = identifier.map(issue);
    card.parent_identifier = parent.map(str::to_owned);
    card
}

// SubtaskTests

#[test]
fn old_card_json_without_parent_fields_decodes() {
    let mut card = card(&board(), "Old", ColumnRole::Todo, None, Some("PLA-1"));
    card.parent_card_id = Some(card_id());
    let json = serde_json::to_string(&card).unwrap();
    let mut object: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&json).unwrap();
    assert_eq!(object.remove("parentIdentifier").unwrap(), "PLA-1");
    assert!(object.remove("parentCardID").is_some());
    let old: Card = serde_json::from_str(&serde_json::to_string(&object).unwrap()).unwrap();
    assert_eq!((old.parent_identifier, old.parent_card_id), (None, None));
}

#[test]
fn relations_resolve_by_card_id_and_by_identifier() {
    let b = board();
    let parent = card(&b, "Parent", ColumnRole::Todo, Some("PLA-1"), None);
    let by_identifier = card(&b, "A", ColumnRole::Todo, Some("PLA-2"), Some("pla-1"));
    let local = card(&b, "Local parent", ColumnRole::Todo, None, None);
    let mut by_id = card(&b, "B", ColumnRole::Todo, None, None);
    by_id.parent_card_id = Some(local.id);
    let (p, a, l, i) = (parent.id, by_identifier.id, local.id, by_id.id);
    let rel = relations(&[parent, by_identifier, local, by_id], &b);
    let named = rel[&a].parent.as_ref().unwrap();
    assert_eq!(named.card_id(), Some(p), "identifiers match in any case");
    assert_eq!(named.identifier(), Some("PLA-1"));
    assert_eq!(rel[&p].children, [a]);
    let own = rel[&i].parent.as_ref().unwrap();
    assert_eq!((own.card_id(), own.label()), (Some(l), "Local parent"));
    assert_eq!(rel[&l].children, [i]);
    assert_eq!(rel[&p].parent, None);
}

#[test]
fn parent_not_on_board_keeps_its_identifier() {
    let (b, other) = (board(), board());
    let elsewhere = card(&other, "Elsewhere", ColumnRole::Todo, Some("PLA-1"), None);
    let child = card(&b, "Child", ColumnRole::Todo, Some("PLA-2"), Some("PLA-1"));
    let id = child.id;
    let rel = relations(&[elsewhere, child], &b);
    let parent = rel[&id].parent.as_ref().unwrap();
    assert_eq!(
        (parent.card_id(), parent.identifier(), parent.label()),
        (None, Some("PLA-1"), "PLA-1")
    );
    assert_eq!(rel.len(), 1, "only the child has a relation");
}

#[test]
fn card_is_never_its_own_parent() {
    let b = board();
    let named = card(&b, "Self", ColumnRole::Todo, Some("PLA-5"), Some("PLA-5"));
    let mut by_id = card(&b, "Self by id", ColumnRole::Todo, None, None);
    by_id.parent_card_id = Some(by_id.id);
    assert!(relations(&[named, by_id], &b).is_empty());
}

#[test]
fn rollup_counts_and_canceled_are_excluded() {
    use ColumnRole::{Canceled, Done, InProgress, Review, Todo};
    let b = board();
    let parent = card(&b, "Parent", InProgress, Some("PLA-1"), None);
    let id = parent.id;
    let mut cards = vec![parent];
    cards.extend(
        [Done, InProgress, Review, Todo, Canceled]
            .map(|role| card(&b, "Sub", role, None, Some("PLA-1"))),
    );
    let r = &relations(&cards, &b)[&id];
    assert_eq!(r.children.len(), 5, "canceled subtasks are still children");
    assert_eq!(
        r.rollup,
        Rollup {
            total: 4,
            done: 1,
            in_progress: 2,
            canceled: 1
        }
    );
    assert_eq!(r.rollup.summary(), "4 subtasks · 1 done");
    assert_eq!(r.rollup.implied_role(), Some(InProgress));
    assert!(!r.rollup.is_complete());
}

#[test]
fn rollup_complete_when_all_non_canceled_are_done() {
    use ColumnRole::{Canceled, Done};
    let b = board();
    let parent = card(&b, "Parent", ColumnRole::Todo, Some("PLA-1"), None);
    let id = parent.id;
    let mut cards = vec![parent];
    cards.extend([Done, Done, Canceled].map(|role| card(&b, "Sub", role, None, Some("PLA-1"))));
    let r = &relations(&cards, &b)[&id];
    assert_eq!(r.rollup.summary(), "2 subtasks · all done");
    assert_eq!(r.rollup.implied_role(), Some(Done));
    assert_eq!(
        Rollup {
            total: 1,
            ..Rollup::default()
        }
        .summary(),
        "1 subtask · 0 done"
    );
    assert_eq!(
        Rollup {
            total: 2,
            ..Rollup::default()
        }
        .implied_role(),
        None
    );
}

#[test]
fn loops_are_found() {
    let b = board();
    let a = card(&b, "A", ColumnRole::Todo, None, None);
    let mut mid = card(&b, "B", ColumnRole::Todo, None, None);
    mid.parent_card_id = Some(a.id);
    let mut leaf = card(&b, "C", ColumnRole::Todo, None, None);
    leaf.parent_card_id = Some(mid.id);
    let (a_id, leaf_id) = (a.id, leaf.id);
    let rel = relations(&[a, mid, leaf], &b);
    assert!(would_loop(a_id, leaf_id, &rel));
    assert!(would_loop(a_id, a_id, &rel));
    assert!(!would_loop(leaf_id, a_id, &rel));
}

#[test]
fn mate_update_v3_carries_subtasks_guidance() {
    const { assert!(CURRENT_VERSION >= 3) };
    let of_v3 = |role| {
        updates::pending(Some(2), role)
            .into_iter()
            .filter(|e| e.version == 3)
            .collect::<Vec<_>>()
    };
    for role in [Role::Captain, Role::Minion] {
        let entries = of_v3(role);
        assert_eq!(entries.len(), 1);
        assert!(
            entries[0]
                .text()
                .starts_with("**Subtasks.** Cards can be subtasks of other cards")
        );
        assert!(
            updates::message(Some(2), role)
                .unwrap()
                .contains("parent ticket is the sum of its subtasks")
        );
    }
    assert!(of_v3(Role::CaptainWithMinion).is_empty());
    let message = updates::message(Some(2), Role::CaptainWithMinion).unwrap();
    assert!(!message.contains("parent ticket is the sum"));
}
