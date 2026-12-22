//! What a window costs that nobody touches: nothing on any screen may have it drawn at the display's own rate for long.

use std::thread;
use std::time::Duration;

use crate::screens::scenes;
use crate::testing::Rig;

/// Whether the window is drawn at most 30 times a second, once what ends by itself has ended.
fn is_calm(rig: &mut Rig) -> bool {
    for _ in 0..6 {
        rig.rt.frame(0.5);
    }
    (0..12).all(|_| {
        // Something without a pace asks for each next frame, and hides behind the timers of the rest.
        let is_moving = rig.rt.frame(1.0 / 240.0);
        let rest = rig.rt.next_wake();
        !is_moving && rest.is_none_or(|rest| rest > Duration::from_millis(25))
    })
}

#[test]
fn no_screen_is_drawn_at_the_displays_own_rate_for_long() {
    let names: Vec<_> = scenes().into_iter().map(|(name, _)| name).collect();
    // The tour is a film, and only plays while it is open.
    let names: Vec<_> = names
        .into_iter()
        .filter(|name| !name.starts_with("tour"))
        .collect();
    let too_fast = |names: &[&'static str]| {
        let scenes = scenes().into_iter();
        let scenes = scenes.filter(|(name, _)| names.contains(name));
        let fast = scenes.filter(|(_, set)| {
            let (mut rig, set) = (Rig::new(), *set);
            rig.update(move |app, _| set(app));
            !is_calm(&mut rig)
        });
        fast.map(|(name, _)| name).collect::<Vec<_>>()
    };
    let fast: Vec<_> = thread::scope(|scope| {
        let parts = names.chunks(names.len().div_ceil(4));
        let parts: Vec<_> = parts.map(|part| scope.spawn(|| too_fast(part))).collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    });
    assert!(fast.is_empty(), "{fast:?}");
}
