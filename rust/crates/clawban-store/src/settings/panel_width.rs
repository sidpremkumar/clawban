//! Width limits of the resizable side panels.

/// A kind of panel. Every board shares its width, except for the captain panel's, which a board can have its own of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Card,
    Captain,
    Sidebar,
}

impl Panel {
    pub const fn limits(self) -> PanelWidth {
        let (min, max, ideal, max_fraction) = match self {
            Self::Card => (340.0, 900.0, 400.0, 0.75),
            Self::Captain => (300.0, 4000.0, 380.0, 0.75),
            Self::Sidebar => (200.0, 420.0, 230.0, 1.0),
        };
        PanelWidth {
            min,
            max,
            ideal,
            max_fraction,
        }
    }
}

/// How wide a panel can be, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelWidth {
    pub min: f64,
    pub max: f64,
    pub ideal: f64,
    /// The most of the room it docks in the panel may take, so the board keeps some space.
    pub max_fraction: f64,
}

impl PanelWidth {
    /// The largest width that fits in `room` (`None` before it is measured). Never below `min`.
    pub fn upper_bound(&self, room: Option<f64>) -> f64 {
        match room {
            Some(room) if room > 0.0 => (room * self.max_fraction)
                .floor()
                .min(self.max)
                .max(self.min),
            _ => self.max,
        }
    }

    /// `width` within the limits and the room: a width saved in a larger window shrinks to fit. One that isn't a
    /// number becomes `ideal`.
    pub fn clamp(&self, width: f64, room: Option<f64>) -> f64 {
        let width = if width.is_finite() { width } else { self.ideal };
        width.max(self.min).min(self.upper_bound(room))
    }

    /// The width while the panel's leading edge is dragged by `translation`: to the left widens it.
    pub fn dragged(&self, start: f64, translation: f64, room: f64) -> f64 {
        self.clamp(start - translation, Some(room))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::settings::prefs::KEYS;
    use crate::settings::ui_state::PanelWidths;

    const SIZE: PanelWidth = PanelWidth {
        min: 300.0,
        max: 900.0,
        ideal: 380.0,
        max_fraction: 0.6,
    };

    // PanelWidthTests
    #[test]
    fn clamps_to_min_and_max() {
        assert_eq!(SIZE.clamp(100.0, None), 300.0);
        assert_eq!(SIZE.clamp(500.0, None), 500.0);
        assert_eq!(SIZE.clamp(2000.0, None), 900.0);
    }

    #[test]
    fn unmeasured_room_does_not_cap() {
        for unmeasured in [None, Some(0.0)] {
            assert_eq!(SIZE.upper_bound(unmeasured), 900.0);
            assert_eq!(SIZE.clamp(800.0, unmeasured), 800.0);
        }
    }

    #[test]
    fn saved_width_shrinks_to_fit_smaller_window() {
        // 60% of 1000 is 600.
        assert_eq!(SIZE.clamp(800.0, Some(1000.0)), 600.0);
        assert_eq!(SIZE.clamp(500.0, Some(1000.0)), 500.0);
    }

    #[test]
    fn tiny_room_never_goes_below_min() {
        assert_eq!(SIZE.upper_bound(Some(200.0)), 300.0);
        assert_eq!(SIZE.clamp(800.0, Some(200.0)), 300.0);
    }

    #[test]
    fn non_finite_falls_back_to_ideal() {
        assert_eq!(SIZE.clamp(f64::NAN, None), 380.0);
        assert_eq!(SIZE.clamp(f64::INFINITY, None), 380.0);
    }

    #[test]
    fn dragging_leading_edge_left_widens() {
        assert_eq!(SIZE.dragged(400.0, -100.0, 2000.0), 500.0);
        assert_eq!(SIZE.dragged(400.0, 50.0, 2000.0), 350.0);
        assert_eq!(SIZE.dragged(400.0, 300.0, 2000.0), 300.0);
        assert_eq!(SIZE.dragged(400.0, -900.0, 1000.0), 600.0);
    }

    #[test]
    fn save_and_restore() {
        let mut saved = PanelWidths::default();
        assert_eq!(saved.width(Panel::Card), 400.0, "nothing saved yet: ideal");
        saved.set_width(Panel::Card, 512.4);
        assert_eq!(saved.width(Panel::Card), 512.0);
        saved.set_width(Panel::Card, 5000.0);
        assert_eq!(saved.width(Panel::Card), 900.0);
        saved.card = Some(10.0);
        assert_eq!(
            saved.width(Panel::Card),
            340.0,
            "an out-of-range value is clamped on read"
        );
    }

    #[test]
    fn panel_kinds_use_distinct_keys() {
        let mut saved = PanelWidths::default();
        saved.set_width(Panel::Card, 500.0);
        saved.set_width(Panel::Captain, 501.0);
        saved.set_width(Panel::Sidebar, 402.0);
        let widths = [Panel::Card, Panel::Captain, Panel::Sidebar].map(|p| saved.width(p));
        assert_eq!(widths, [500.0, 501.0, 402.0]);

        // The widths users already saved come from these.
        let old = ["cardPanelWidth", "masterPanelWidth", "sidebarWidth"];
        let homes = old.map(|old| KEYS.iter().find(|(key, _)| *key == old).unwrap().1);
        assert_eq!(homes.iter().collect::<HashSet<_>>().len(), 3);
    }
}
