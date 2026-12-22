//! Which part of a transcript is built, and whether it follows its bottom.

use clawban_domain::chat::transcript::Item;
use clawban_domain::ids::TranscriptItemId;
use rune::ScrollPos;

/// Items built when a chat opens. A chat opens at its bottom, so the older ones aren't on screen anyway, and a thread
/// can hold thousands.
pub const INITIAL: usize = 30;
/// How many more scrolling near the top, or "Show earlier messages", adds.
pub const STEP: usize = 40;

/// The tail of a transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    limit: usize,
    /// The first item shown while the user reads away from the bottom. Without it each new item would push one off the
    /// top and move the text under the reader.
    held: Option<TranscriptItemId>,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            limit: INITIAL,
            held: None,
        }
    }
}

impl Window {
    /// The place of the first item shown, which is also how many are hidden.
    pub fn start(&self, items: &[Item]) -> usize {
        let tail = items.len().saturating_sub(self.limit);
        let held = self.held.as_ref();
        let held = held.and_then(|id| items.iter().position(|item| item.id == *id));
        held.map_or(tail, |held| held.min(tail))
    }

    /// Keeps the first item where it is while the transcript grows.
    pub fn hold(&mut self, items: &[Item]) {
        self.held = items.get(self.start(items)).map(|item| item.id.clone());
    }

    /// Back to the tail.
    pub fn release(&mut self) {
        self.held = None;
    }

    /// Adds a step of earlier items. The item that was first, to keep it in place.
    pub fn show_earlier(&mut self, items: &[Item]) -> Option<TranscriptItemId> {
        let first = self.start(items);
        if first == 0 {
            return None;
        }
        let earlier = first.saturating_sub(STEP);
        self.limit = items.len() - earlier;
        self.held = Some(items[earlier].id.clone());
        Some(items[first].id.clone())
    }
}

/// This close to the end counts as being at it.
pub const BOTTOM: f32 = 60.0;
/// Scrolled this close to the top, a transcript builds a step of earlier items.
const TOP: f32 = 400.0;

/// Where a transcript is scrolled to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub at_bottom: bool,
    /// Near the top of content taller than the viewport: time to build earlier items.
    pub near_top: bool,
    content: f32,
    container: f32,
}

impl Sample {
    pub fn new(offset: f32, content: f32, container: f32) -> Self {
        let unmeasured = content <= 0.0 || container <= 0.0;
        Self {
            at_bottom: unmeasured || offset + container >= content - BOTTOM,
            near_top: content > container && offset <= TOP,
            content: content.round(),
            container: container.round(),
        }
    }

    pub fn of(pos: ScrollPos) -> Self {
        let container = pos.viewport[1];
        Self::new(pos.offset[1], pos.max[1] + container, container)
    }
}

/// What a scroll or a change of size does to following the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Following {
    Keep,
    Start,
    Stop,
}

/// The bottom moving away because something was resized (streamed text, the inbox tray) is not the user scrolling up: a
/// pinned transcript stays pinned, and Rune follows its end.
pub fn pin(pinned: bool, old: Sample, new: Sample) -> Following {
    let resized = old.content != new.content || old.container != new.container;
    match (pinned, new.at_bottom) {
        (false, true) => Following::Start,
        (true, false) if !resized => Following::Stop,
        _ => Following::Keep,
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::chat::transcript::{ItemKind, ItemStatus};

    use super::*;

    fn items(ids: std::ops::Range<usize>) -> Vec<Item> {
        ids.map(|i| Item {
            id: TranscriptItemId::new(format!("i{i}")),
            status: ItemStatus::Completed,
            streaming: false,
            kind: ItemKind::Reasoning(String::new()),
        })
        .collect()
    }

    #[test]
    fn a_short_thread_shows_everything() {
        let window = Window::default();
        for count in [0, 1, INITIAL] {
            assert_eq!(window.start(&items(0..count)), 0);
        }
    }

    #[test]
    fn a_long_thread_shows_its_tail_and_slides() {
        let window = Window::default();
        assert_eq!(window.start(&items(0..31)), 1);
        assert_eq!(window.start(&items(0..1200)), 1170);
    }

    #[test]
    fn a_new_window_builds_only_a_short_tail() {
        const { assert!(INITIAL <= 40) };
        let all = items(0..500);
        assert_eq!(all.len() - Window::default().start(&all), INITIAL);
    }

    #[test]
    fn showing_earlier_goes_on_until_nothing_is_hidden() {
        let mut window = Window::default();
        let all = items(0..300);
        let first = window.show_earlier(&all);
        assert_eq!(first, Some(TranscriptItemId::new("i270")));
        assert_eq!(window.start(&all), 230);
        let mut steps = 1;
        while window.show_earlier(&all).is_some() {
            steps += 1;
        }
        assert_eq!((window.start(&all), steps), (0, 7));
        assert_eq!(Window::default().start(&all), 270);
    }

    #[test]
    fn a_held_window_keeps_its_first_item_while_the_thread_grows() {
        let mut window = Window::default();
        window.hold(&items(0..200));
        assert_eq!(window.start(&items(0..200)), 170);
        assert_eq!(window.start(&items(0..500)), 170);
        window.release();
        assert_eq!(window.start(&items(0..500)), 470);
        // The held item is gone, as the transcript was replaced: back to the tail.
        window.hold(&items(0..200));
        assert_eq!(window.start(&items(1000..1300)), 270);
        window.hold(&[]);
        assert_eq!(window.held, None);
    }

    #[test]
    fn near_the_top_only_when_the_content_scrolls() {
        assert!(Sample::new(100.0, 4000.0, 800.0).near_top);
        assert!(!Sample::new(3200.0, 4000.0, 800.0).near_top);
        assert!(!Sample::new(0.0, 600.0, 800.0).near_top);
    }

    #[test]
    fn only_scrolling_unpins() {
        let bottom = Sample::new(3200.0, 4000.0, 800.0);
        let scrolled_up = Sample::new(2000.0, 4000.0, 800.0);
        let card_added = Sample::new(3200.0, 4400.0, 800.0);
        let tray_opened = Sample::new(3200.0, 4000.0, 600.0);
        assert_eq!(pin(true, bottom, scrolled_up), Following::Stop);
        assert_eq!(pin(true, bottom, card_added), Following::Keep);
        assert_eq!(pin(true, bottom, tray_opened), Following::Keep);
        let followed = Sample::new(3600.0, 4400.0, 800.0);
        assert_eq!(pin(true, card_added, followed), Following::Keep);
        let grown = Sample::new(2000.0, 4400.0, 800.0);
        assert_eq!(pin(false, scrolled_up, grown), Following::Keep);
        assert_eq!(pin(false, scrolled_up, bottom), Following::Start);
    }
}
