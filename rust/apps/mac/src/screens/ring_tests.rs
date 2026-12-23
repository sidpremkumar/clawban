//! Where the keyboard is: Rune draws the ring of anything inside what has the keyboard, so a row that asks for one gets
//! it along with every other row of its list.

use std::thread;

use rune::render::Kind;

use crate::screens::scenes;
use crate::testing::Rig;

/// The colors of the outlines that are drawn, with the keyboard on `key`.
fn outlines(rig: &mut Rig, key: &str, is_shown: bool) -> Vec<[f32; 4]> {
    let key = key.to_owned();
    rig.update(move |_, tx| tx.focus(&key, is_shown));
    let shapes = rig.rt.instances.iter();
    shapes
        .filter(|i| i.kind() == Some(Kind::Rect) && i.fill == [0.0; 4] && i.border[3] > 0.0)
        .map(|i| i.border)
        .collect()
}

/// Whatever takes the keyboard for the rows inside it: a list by its role, or by what it holds.
fn holders(rig: &Rig) -> Vec<String> {
    let all = rig.rt.elements();
    let is_row = |role| matches!(role, "option" | "treeitem" | "listitem" | "row");
    let rows: Vec<&str> = all
        .iter()
        .filter(|e| is_row(e.role))
        .map(|e| &*e.path)
        .collect();
    let is_around = |path: &str| {
        let mut inside = rows.iter().filter_map(|row| row.strip_prefix(path));
        inside.any(|rest| rest.starts_with('/'))
    };
    let holders = all
        .iter()
        .filter(|e| e.focusable && (matches!(e.role, "listbox" | "tree") || is_around(&e.path)));
    holders.filter_map(|e| e.key.clone()).collect()
}

/// The lists of a scene that ring more than one thing.
fn over_ringed(name: &str, rig: &mut Rig) -> Vec<String> {
    let keys = holders(rig);
    let over = keys.into_iter().filter(|key| {
        let without = outlines(rig, key, false).len();
        outlines(rig, key, true).len() > without + 1
    });
    over.map(|key| format!("{name}: {key}")).collect()
}

#[test]
fn a_list_with_the_keyboard_rings_one_thing_at_most() {
    let names: Vec<_> = scenes().into_iter().map(|(name, _)| name).collect();
    let look = |names: &[&'static str]| {
        let scenes = scenes().into_iter();
        let scenes = scenes.filter(|(name, _)| names.contains(name));
        let over = scenes.flat_map(|(name, set)| {
            let mut rig = Rig::new();
            rig.update(move |app, _| set(app));
            over_ringed(name, &mut rig)
        });
        over.collect::<Vec<_>>()
    };
    let over: Vec<_> = thread::scope(|scope| {
        let parts = names.chunks(names.len().div_ceil(4));
        let parts: Vec<_> = parts.map(|part| scope.spawn(|| look(part))).collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    });
    assert!(over.is_empty(), "{over:?}");
}

fn scene(name: &str) -> Rig {
    let mut scenes = scenes().into_iter().filter(|(each, _)| *each == name);
    let (_, set) = scenes.next().unwrap();
    let mut rig = Rig::new();
    rig.update(move |app, _| set(app));
    rig
}

/// The ring that `key` gets with the keyboard on it, and no other.
fn only_ring(rig: &mut Rig, key: &str) -> [f32; 4] {
    let without = outlines(rig, key, false);
    let mut rings = outlines(rig, key, true);
    for color in without {
        let at = rings.iter().position(|ring| *ring == color).unwrap();
        rings.remove(at);
    }
    assert_eq!(rings.len(), 1, "{key}");
    rings[0]
}

/// The threads a card can switch to are in a group that has the keyboard, not in a list that does.
#[test]
fn a_group_with_rows_inside_is_looked_at_too() {
    let holders = holders(&scene("card/thread/threads"));
    assert!(holders.iter().any(|key| key == "threads"), "{holders:?}");
}

/// Tab goes to each issue that was found, so each has a ring of its own, in the theme's color.
#[test]
fn a_row_that_takes_the_keyboard_itself_has_its_ring() {
    let ring = only_ring(&mut scene("card/thread/threads"), "threads");
    for name in ["import/linear-results", "card/ticket/results"] {
        let mut rig = scene(name);
        let rows = rig.rt.elements().into_iter().filter(|e| e.focusable);
        let rows = rows.filter_map(|e| e.key.filter(|key| key.starts_with("hit-")));
        let rows: Vec<String> = rows.collect();
        assert!(rows.len() > 1, "{name}: {rows:?}");
        for row in rows {
            assert_eq!(only_ring(&mut rig, &row), ring, "{name}: {row}");
        }
    }
}
