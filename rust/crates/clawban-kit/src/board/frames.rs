//! Where the board and its columns are on screen.
//!
//! The Swift board registers a probe view per card and measures it during a drag. Here only the board and each
//! column's scroll view are measured: Rune writes their drawn rects into live values each frame, without a view
//! rebuild, and a card's frame follows from its column's rect, scroll offset and card heights. So a card has a frame
//! whether or not it is built, and none can be stale after the card moves to another column.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use rune::Live;

use super::metrics::{CARD_INSET, LIST_TOP};
use super::model::Id;
use super::stack::Stack;

/// `x, y, width, height`, top-left origin, y down.
pub type Rect = [f32; 4];

/// A scroll view's offset and the furthest it goes, on one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Scroll {
    pub offset: f32,
    pub max: f32,
}

/// One column's probes.
#[derive(Clone, Debug)]
pub(crate) struct ColumnProbe {
    /// The whole column.
    pub column: Live<Rect>,
    /// Its scroll view, under the header.
    pub list: Live<Rect>,
    pub scroll: Rc<Cell<Scroll>>,
    /// Shown as a strip, without a list.
    pub collapsed: bool,
}

/// The probes, by column. Rects are in window points; [`BoardFrames::board`] converts.
#[derive(Clone, Debug)]
pub struct BoardFrames {
    pub(crate) board: Live<Rect>,
    pub(crate) scroll: Rc<Cell<Scroll>>,
    columns: HashMap<Id, ColumnProbe>,
}

/// A probe that hasn't been drawn has no size, and no frame.
fn drawn(rect: &Live<Rect>) -> Option<Rect> {
    Some(rect.get()).filter(|[_, _, width, height]| *width > 0.0 && *height > 0.0)
}

impl Default for BoardFrames {
    fn default() -> Self {
        Self {
            board: Live::new([0.0; 4]),
            scroll: Rc::default(),
            columns: HashMap::new(),
        }
    }
}

impl BoardFrames {
    /// Keeps a probe for each of these columns and forgets the others.
    pub(crate) fn set_columns<'a>(&mut self, ids: impl Iterator<Item = &'a Id>) {
        let mut old = std::mem::take(&mut self.columns);
        self.columns = ids
            .map(|id| {
                let probe = old.remove(id).unwrap_or_else(|| ColumnProbe {
                    column: Live::new([0.0; 4]),
                    list: Live::new([0.0; 4]),
                    scroll: Rc::default(),
                    collapsed: false,
                });
                (id.clone(), probe)
            })
            .collect();
    }

    pub(crate) fn probe(&self, column: &str) -> Option<&ColumnProbe> {
        self.columns.get(column)
    }

    pub(crate) fn set_collapsed(&mut self, column: &str, collapsed: bool) {
        if let Some(probe) = self.columns.get_mut(column) {
            probe.collapsed = collapsed;
        }
    }

    pub(crate) fn is_collapsed(&self, column: &str) -> bool {
        self.columns
            .get(column)
            .is_some_and(|probe| probe.collapsed)
    }

    /// The board's rect in the window.
    pub fn board(&self) -> Option<Rect> {
        drawn(&self.board)
    }

    /// A column's rect in the window, or `None` when it isn't on the board or hasn't been drawn.
    pub fn column(&self, id: &str) -> Option<Rect> {
        drawn(&self.columns.get(id)?.column)
    }

    /// The rect in the window of `height` points at `top` in a column's content. A collapsed column shows no cards.
    pub(crate) fn in_column(&self, id: &str, top: f32, height: f32) -> Option<Rect> {
        let probe = self.columns.get(id).filter(|probe| !probe.collapsed)?;
        let [x, y, width, _] = drawn(&probe.list)?;
        Some([
            x + CARD_INSET,
            y + LIST_TOP + top - probe.scroll.get().offset,
            width - 2.0 * CARD_INSET,
            height,
        ])
    }

    pub(crate) fn card(&self, column: &str, stack: &Stack, index: usize) -> Option<Rect> {
        let (top, height) = stack.card(index)?;
        self.in_column(column, top, height)
    }

    /// A window `y` as a position in a column's content.
    pub(crate) fn content_y(&self, column: &str, y: f32) -> Option<f32> {
        let [_, top, ..] = self.in_column(column, 0.0, 0.0)?;
        Some(y - top)
    }

    /// The column under `x`, or the nearest one within reach.
    pub(crate) fn column_near(&self, x: f32) -> Option<&Id> {
        self.columns
            .iter()
            .filter_map(|(id, probe)| {
                let [left, _, width, _] = drawn(&probe.column)?;
                Some((id, (left + width / 2.0 - x).abs() - width / 2.0))
            })
            .filter(|(_, distance)| *distance < 120.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }
}

/// `BoardFrameRegistryTests.swift`, as far as it applies: rust/docs/test-map/S2.md.
#[cfg(test)]
mod tests {
    use super::super::model::BoardCard;
    use super::*;

    fn stack(count: usize) -> Stack {
        let card = BoardCard {
            id: "".into(),
            title: "".into(),
            height: 90.0,
        };
        Stack::new(vec![card; count].into())
    }

    fn frames(ids: &[&str]) -> BoardFrames {
        let mut frames = BoardFrames::default();
        let ids: Vec<Id> = ids.iter().map(|id| Id::from(*id)).collect();
        frames.set_columns(ids.iter());
        for (i, id) in ids.iter().enumerate() {
            let x = 20.0 + i as f32 * 302.0;
            frames.columns[id].column.snap([x, 0.0, 292.0, 400.0]);
            frames.columns[id].list.snap([x, 40.0, 292.0, 360.0]);
        }
        frames
    }

    #[test]
    fn a_frame_follows_the_scroll_without_registering_again() {
        let frames = frames(&["a"]);
        assert_eq!(
            frames.card("a", &stack(20), 10),
            Some([28.0, 1024.0, 276.0, 90.0])
        );
        frames.columns["a"].scroll.set(Scroll {
            offset: 500.0,
            max: 1600.0,
        });
        assert_eq!(
            frames.card("a", &stack(20), 10),
            Some([28.0, 524.0, 276.0, 90.0])
        );
        assert_eq!(frames.content_y("a", 524.0), Some(980.0));
    }

    #[test]
    fn unknown_and_undrawn_columns_have_no_frame() {
        let mut frames = frames(&["a"]);
        assert_eq!(frames.column("b"), None);
        assert_eq!(frames.card("a", &stack(2), 2), None);
        let ids: [Id; 2] = ["a".into(), "b".into()];
        frames.set_columns(ids.iter());
        assert!(
            frames.column("a").is_some(),
            "a column that stays keeps its probe"
        );
        assert_eq!(frames.column("b"), None, "added, not drawn yet");
        assert_eq!(BoardFrames::default().board(), None);
    }

    #[test]
    fn a_removed_column_is_never_a_target() {
        let mut frames = frames(&["a", "b"]);
        assert_eq!(frames.column_near(400.0).map(|id| &**id), Some("b"));
        frames.set_columns([Id::from("a")].iter());
        assert_eq!(
            frames.column_near(400.0).map(|id| &**id),
            Some("a"),
            "within reach of a's edge"
        );
        assert_eq!(frames.column_near(450.0), None);
    }
}
