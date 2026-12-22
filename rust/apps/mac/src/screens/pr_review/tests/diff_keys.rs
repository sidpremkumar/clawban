//! The arrow keys in a file's diff.

use std::sync::Arc;

use rune::Key;

use super::{NONE, STORE, on_files, pull};

#[test]
fn the_arrow_keys_share_the_diff() {
    let mut rig = on_files();
    let rows = Arc::clone(&pull(&rig).diffs[STORE]);
    let holders = Arc::strong_count(&rows);
    for key in [Key::Down, Key::Down, Key::Up, Key::End, Key::Home] {
        let before = pull(&rig).cursor.as_ref().map(|cursor| cursor.at);
        rig.key(key, NONE);
        assert_ne!(before, pull(&rig).cursor.as_ref().map(|cursor| cursor.at));
        assert!(Arc::ptr_eq(&rows, &pull(&rig).diffs[STORE]));
        assert_eq!(Arc::strong_count(&rows), holders);
    }
}
