//! Every scene of the app, for the keyboard and for VoiceOver: what can be pressed has a name and takes the focus. That Tab
//! gets from one to the next is checked by each screen's own tests.

use std::thread;

use crate::screens::scenes;
use crate::testing::Rig;

/// Roles that do something when pressed.
const PRESSED: [&str; 9] = [
    "button", "link", "checkbox", "switch", "radio", "tab", "option", "menuitem", "gridcell",
];
/// The arrow keys go to these, from the one that has the focus or from the field above them.
const ROWS: [&str; 5] = ["option", "radio", "tab", "menuitem", "gridcell"];

/// The keys do these another way, or Rune doesn't say.
const KNOWN: [(&str, &str); 5] = [
    // Space on the folder's row in the tree.
    ("pr_review/", "folder-viewed-"),
    // The arrow keys and Return on the diff. VoiceOver isn't told of the plus.
    ("pr_review/", "diff-plus-"),
    // Rune tells tests nothing of a field for a secret, its name included.
    ("captain/secret", "form-secret"),
    ("settings/", "linear-key"),
    ("settings/", "grafana-token"),
];

fn wrong_in(name: &str, rig: &Rig) -> Vec<String> {
    let mut wrong = Vec::new();
    for control in rig.rt.elements() {
        let role = control.role;
        let is_pressed = PRESSED.contains(&role);
        let is_there = !(control.disabled || control.inert || control.exiting);
        let key = control.key.as_ref().unwrap_or(&control.path);
        let is_known =
            |(scene, start): &(&str, &str)| name.starts_with(scene) && key.starts_with(start);
        if !is_there || !(control.focusable || is_pressed) || KNOWN.iter().any(is_known) {
            continue;
        }
        let spoken = control.accessible_name.as_deref().unwrap_or_default();
        if spoken.trim().is_empty() {
            wrong.push(format!("{name}: a {role} without a name: {key}"));
        }
        if !control.focusable && !ROWS.contains(&role) {
            wrong.push(format!(
                "{name}: the keyboard can't get to {spoken:?}: {key}"
            ));
        }
    }
    wrong
}

#[test]
fn everything_that_can_be_pressed_has_a_name_and_takes_the_focus() {
    let names: Vec<_> = scenes().into_iter().map(|(name, _)| name).collect();
    let sweep = |names: &[&'static str]| {
        // The mouse holds a card in one, which is only a picture until it is let go of.
        let is_mine = |name: &str| name != "board/dragging" && names.contains(&name);
        let scenes = scenes().into_iter().filter(|(name, _)| is_mine(name));
        let wrong = scenes.flat_map(|(name, set)| {
            let mut rig = Rig::new();
            rig.update(move |app, _| set(app));
            wrong_in(name, &rig)
        });
        wrong.collect::<Vec<_>>()
    };
    let wrong: Vec<_> = thread::scope(|scope| {
        let parts = names.chunks(names.len().div_ceil(4));
        let parts: Vec<_> = parts.map(|part| scope.spawn(|| sweep(part))).collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
