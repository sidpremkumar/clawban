//! How far a carried card leans, and how fast an edge scrolls. Both ported from `BoardDrag.swift`.

use std::f32::consts::PI;

/// Turns the pointer's sideways speed into the angle a hanging card leans: moving right leaves its bottom behind on
/// the left, which is a clockwise (positive) turn.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CardSwing {
    last: Option<(f32, f64)>,
    speed: f32,
}

impl CardSwing {
    pub const MAX_TILT: f32 = 13.0 * PI / 180.0;
    const PER_SPEED: f32 = 0.011 * PI / 180.0;
    /// A pointer that stops sends no more moves: after this long without one, the card swings back.
    pub const REST_AFTER: f64 = 0.05;

    /// The lean in radians after the pointer moved to `x` at `time` seconds.
    pub fn moved(&mut self, x: f32, time: f64) -> f32 {
        let Some((last_x, last_time)) = self.last.replace((x, time)) else {
            return 0.0;
        };
        let dt = (time - last_time) as f32;
        // After a pause the old speed means nothing.
        if dt > 0.1 {
            self.speed = 0.0;
        }
        // Pointer events come in uneven bursts: smooth them, and don't let two close ones read as a jump.
        self.speed += ((x - last_x) / dt.max(1.0 / 120.0) - self.speed) * 0.3;
        (self.speed * Self::PER_SPEED).clamp(-Self::MAX_TILT, Self::MAX_TILT)
    }

    pub fn rested(&self, time: f64) -> bool {
        self.last
            .is_none_or(|(_, last)| time - last >= Self::REST_AFTER)
    }
}

/// How close to an edge the pointer starts it scrolling.
const EDGE: f32 = 56.0;
/// Points per second at the very edge: the Swift board's 18 a tick, 60 ticks a second.
const EDGE_SPEED: f32 = 18.0 * 60.0;
/// How far outside the board still scrolls it.
const OUTSIDE: f32 = 24.0;

/// Scroll speed in points a second for a pointer at `at` on an axis from `start` to `end`: faster the closer to an edge.
pub(crate) fn edge_speed(at: f32, start: f32, end: f32) -> f32 {
    if at < start - OUTSIDE || at > end + OUTSIDE || end - start < 2.0 * EDGE {
        0.0
    } else if at < start + EDGE {
        -EDGE_SPEED * (start + EDGE - at.max(start)) / EDGE
    } else if at > end - EDGE {
        EDGE_SPEED * (at.min(end) - (end - EDGE)) / EDGE
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leans_with_the_pointer_up_to_a_limit() {
        let mut swing = CardSwing::default();
        assert_eq!(swing.moved(0.0, 0.0), 0.0);
        let first = swing.moved(10.0, 1.0 / 60.0);
        assert!(first > 0.0 && first < CardSwing::MAX_TILT);
        let mut tilt = 0.0;
        for i in 2..60 {
            tilt = swing.moved(i as f32 * 60.0, f64::from(i) / 60.0);
        }
        assert_eq!(tilt, CardSwing::MAX_TILT);
        assert!(swing.moved(0.0, 1.0) < tilt);
    }

    #[test]
    fn a_pause_forgets_the_speed() {
        let mut swing = CardSwing::default();
        swing.moved(0.0, 0.0);
        swing.moved(200.0, 0.016);
        assert!(!swing.rested(0.03) && swing.rested(0.07));
        assert_eq!(swing.moved(200.0, 0.5), 0.0);
    }

    #[test]
    fn edges_scroll_faster_the_closer_the_pointer() {
        let speed = |at| edge_speed(at, 100.0, 500.0);
        assert_eq!([speed(300.0), speed(156.0), speed(444.0)], [0.0; 3]);
        assert_eq!(
            [speed(128.0), speed(100.0), speed(90.0)],
            [-540.0, -1080.0, -1080.0]
        );
        assert_eq!([speed(472.0), speed(510.0)], [540.0, 1080.0]);
        assert_eq!(
            [speed(70.0), speed(530.0)],
            [0.0; 2],
            "well outside the board"
        );
        assert_eq!(
            edge_speed(10.0, 0.0, 60.0),
            0.0,
            "too short to have a middle"
        );
    }
}
