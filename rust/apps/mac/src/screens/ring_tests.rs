//! Where the keyboard is: Rune draws the ring of anything inside what has the keyboard, so a row that asks for one gets
//! it along with every other row of its list.

use std::thread;

use rune::render::Kind;

use crate::screens::scenes;
use crate::testing::Rig;

/// How many outlines are drawn, with the keyboard on `key`.
fn outlines(rig: &mut Rig, key: &str, is_shown: bool) -> usize {
    let key = key.to_owned();
    rig.update(move |_, tx| tx.focus(&key, is_shown));
    let shapes = rig.rt.instances.iter();
    shapes
        .filter(|i| i.kind() == Some(Kind::Rect) && i.fill == [0.0; 4] && i.border[3] > 0.0)
        .count()
}

/// The lists of a scene that ring more than one thing.
fn over_ringed(name: &str, rig: &mut Rig) -> Vec<String> {
    let lists = rig.rt.elements().into_iter();
    let lists = lists.filter(|e| e.focusable && matches!(e.role, "listbox" | "tree"));
    let keys: Vec<String> = lists.filter_map(|e| e.key).collect();
    let over = keys.into_iter().filter(|key| {
        let without = outlines(rig, key, false);
        outlines(rig, key, true) > without + 1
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
