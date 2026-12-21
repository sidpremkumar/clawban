//! What Rune's `SortableList` does with columns side by side: why the board has its own drag.
//!
//! If a Rune update breaks one of these, `SortableList` learned something new and rust/docs/spikes/board-drag.md is due
//! another look.

use rune::{Cx, El, Env, Runtime, el, row};
use rune_kit::Kit;
use rune_kit::{SortableGroup, SortableItem, SortableList, SortableMove, SortableState};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Default)]
struct Probe {
    states: [SortableState; 2],
    moves: Vec<(&'static str, SortableMove)>,
}

fn item(id: &str) -> SortableItem {
    SortableItem::new(id, id, el().key(format!("row-{id}")).w_full().h(40.0))
}

/// One list per column, in a row, as a board would have them.
fn two_lists(probe: &Probe, _: &mut Cx<Probe>) -> El {
    let kit = Kit::neutral(true);
    let left = SortableList::new("left")
        .items(["a", "b", "c"].map(item))
        .state(&probe.states[0], |p: &mut Probe| &mut p.states[0])
        .on_move(|p: &mut Probe, mv| p.moves.push(("left", mv)))
        .build(&kit);
    let right = SortableList::new("right")
        .items(["x", "y", "z"].map(item))
        .state(&probe.states[1], |p: &mut Probe| &mut p.states[1])
        .on_move(|p: &mut Probe, mv| p.moves.push(("right", mv)))
        .build(&kit);
    let column = |list| el().w(200.0).child(list);
    row()
        .w_full()
        .h_full()
        .child(column(left))
        .child(column(right))
}

/// One list with a group per column.
fn two_groups(probe: &Probe, _: &mut Cx<Probe>) -> El {
    let group = |id: &str, items: [&str; 3]| SortableGroup::new(id, id).items(items.map(item));
    let list = SortableList::new("board")
        .groups([
            group("left", ["a", "b", "c"]),
            group("right", ["x", "y", "z"]),
        ])
        .state(&probe.states[0], |p: &mut Probe| &mut p.states[0])
        .on_move(|p: &mut Probe, mv| p.moves.push(("board", mv)))
        .build(&Kit::neutral(true));
    el().w(200.0).child(list)
}

fn runtime(view: fn(&Probe, &mut Cx<Probe>) -> El) -> Runtime<Probe> {
    let mut rt = Runtime::new(Probe::default(), view, (600.0, 500.0), Env::new(true, 1.0));
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt
}

fn at(rt: &Runtime<Probe>, id: &str) -> (f32, f32) {
    rt.find(&format!("row-{id}")).unwrap()
}

fn drag(rt: &mut Runtime<Probe>, from: (f32, f32), to: (f32, f32)) {
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    for i in 1..=20 {
        let part = i as f32 / 20.0;
        rt.pointer_move(
            from.0 + (to.0 - from.0) * part,
            from.1 + (to.1 - from.1) * part,
        );
        rt.frame(FRAME);
    }
    rt.pointer_up(to.0, to.1);
    for _ in 0..60 {
        rt.frame(FRAME);
    }
}

#[test]
fn a_card_reorders_within_its_own_list() {
    let mut rt = runtime(two_lists);
    let (from, to) = (at(&rt, "a"), at(&rt, "c"));
    drag(&mut rt, from, (to.0, to.1 + 10.0));
    let (list, mv) = rt.state.moves.first().expect("the probe can drag at all");
    assert_eq!(
        (*list, &*mv.item_id, mv.from_index, mv.to_index),
        ("left", "a", 0, 2)
    );
}

#[test]
fn a_card_dropped_on_another_list_never_reaches_it() {
    let mut rt = runtime(two_lists);
    let (from, to) = (at(&rt, "a"), at(&rt, "z"));
    assert!(to.0 > from.0 + 150.0, "the lists are side by side");
    drag(&mut rt, from, (to.0, to.1 + 10.0));
    assert!(
        rt.state
            .moves
            .iter()
            .all(|(list, mv)| *list == "left" && mv.to_group.is_none()),
        "a list knows only its own items: {:?}",
        rt.state.moves
    );
}

#[test]
fn groups_move_cards_between_them_but_are_stacked_not_side_by_side() {
    let mut rt = runtime(two_groups);
    let (a, x) = (at(&rt, "a"), at(&rt, "x"));
    assert!(
        (a.0 - x.0).abs() < 1.0 && x.1 > a.1 + 100.0,
        "one column, group under group: {a:?} {x:?}"
    );
    drag(&mut rt, a, (x.0, x.1 + 10.0));
    let (_, mv) = rt.state.moves.first().expect("a move across groups");
    assert_eq!(mv.to_group.as_deref(), Some("right"));
}

#[test]
fn only_the_pointers_height_picks_the_group() {
    let mut rt = runtime(two_groups);
    let (a, b) = (at(&rt, "a"), at(&rt, "b"));
    // Far to the right, where a second column would be.
    drag(&mut rt, a, (b.0 + 300.0, b.1 + 10.0));
    assert!(
        rt.state
            .moves
            .iter()
            .all(|(_, mv)| mv.to_group.as_deref() == Some("left")),
        "sideways travel can't choose a group: {:?}",
        rt.state.moves
    );
}
