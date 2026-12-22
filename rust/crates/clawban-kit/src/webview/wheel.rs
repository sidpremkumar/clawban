//! Who gets the wheel over a page: the page while it can scroll, then what is around it. WebKit keeps every wheel event
//! for itself, also at the page's end, so a page says how much room it has left.

use serde::Deserialize;
use serde_json::Value;

/// The script that tells where the page can still scroll, from the app's own script world.
pub(super) const SCRIPT: &str = include_str!("assets/room.js");
/// The name it posts to.
pub(super) const ROOM: &str = "clawbanRoom";

/// What a page does with the wheel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wheel {
    /// It scrolls the page, and at the page's end what is around it.
    #[default]
    AtEnd,
    /// The page never scrolls: it is as tall as its content.
    Pass,
}

/// Which ways there is something left to scroll to, under the pointer.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub(super) struct Room {
    pub up: bool,
    pub down: bool,
}

impl Room {
    /// Until the page says otherwise the wheel is its own.
    pub(super) const UNKNOWN: Self = Self {
        up: true,
        down: true,
    };

    pub(super) fn decode(body: Value) -> Self {
        serde_json::from_value(body).unwrap_or(Self::UNKNOWN)
    }
}

/// Whether a wheel event goes to what is around the page. The deltas are AppKit's: up and left are positive.
pub(super) fn passes(rule: Wheel, room: Room, dx: f64, dy: f64) -> bool {
    match rule {
        Wheel::Pass => true,
        Wheel::AtEnd if dx.abs() > dy.abs() => false,
        Wheel::AtEnd if dy > 0.0 => !room.up,
        Wheel::AtEnd if dy < 0.0 => !room.down,
        Wheel::AtEnd => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_page_keeps_the_wheel_until_it_has_no_room_that_way() {
        let top = Room {
            up: false,
            down: true,
        };
        assert!(passes(Wheel::AtEnd, top, 0.0, 4.0));
        assert!(!passes(Wheel::AtEnd, top, 0.0, -4.0));
        let end = Room {
            up: true,
            down: false,
        };
        assert!(!passes(Wheel::AtEnd, end, 0.0, 4.0));
        assert!(passes(Wheel::AtEnd, end, 0.0, -4.0));
        assert!(!passes(Wheel::AtEnd, end, -9.0, -4.0), "sideways");
        assert!(!passes(Wheel::AtEnd, end, 0.0, 0.0));
        assert!(!passes(Wheel::AtEnd, Room::UNKNOWN, 0.0, -4.0));
        assert!(passes(Wheel::Pass, Room::UNKNOWN, -9.0, 0.0));
    }

    #[test]
    fn what_cannot_be_read_leaves_the_wheel_to_the_page() {
        let end = json!({"up": true, "down": false});
        assert!(!Room::decode(end).down);
        assert_eq!(Room::decode(json!("end")), Room::UNKNOWN);
    }
}
