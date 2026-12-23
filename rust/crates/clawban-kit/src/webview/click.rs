//! Whether the user has just clicked in a page, so it may have one link opened. A page can post a message or follow a
//! link by itself, and WebKit's own word for "the user did it" also covers what the app's scripts set off. So the app
//! listens for real clicks from its own script world, where a page can neither see nor forge what is said.
//!
//! What was a real click is WebKit's word (`isTrusted`), from the process that shows the page. AppKit's own events would
//! not do: a press by VoiceOver never is one.

/// The script that tells of clicks, and of Enter and Space. It has to be there before the page's own scripts.
pub(super) const SCRIPT: &str = include_str!("assets/click.js");
/// The name it posts to: `true` for a new click, `false` for one that may be part of the last.
pub(super) const CLICK: &str = "clawbanClick";
/// How long a click counts, in seconds: enough for a page to wait a moment before it opens the link.
pub(super) const LASTS: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Click {
    /// There was none, or it is more than [`LASTS`] seconds ago.
    #[default]
    None,
    /// Nothing was opened for it yet.
    Fresh,
    Used,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Event {
    Clicked {
        is_new: bool,
    },
    /// The page wants a link opened.
    Opens,
}

/// The click after `event`, and whether a link may be opened.
pub(super) const fn step(click: Click, event: Event) -> (Click, bool) {
    match (click, event) {
        (Click::Used, Event::Clicked { is_new: false }) => (Click::Used, false),
        (_, Event::Clicked { .. }) => (Click::Fresh, false),
        (Click::Fresh, Event::Opens) => (Click::Used, true),
        (_, Event::Opens) => (click, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: Event = Event::Clicked { is_new: true };
    const SAME: Event = Event::Clicked { is_new: false };

    /// Which of the events opened a link.
    fn opened(events: &[Event]) -> Vec<usize> {
        let mut click = Click::default();
        let mut opened = vec![];
        for (n, event) in events.iter().enumerate() {
            let allowed;
            (click, allowed) = step(click, *event);
            if allowed {
                opened.push(n);
            }
        }
        opened
    }

    #[test]
    fn a_click_opens_one_link() {
        use Event::Opens;
        assert_eq!(opened(&[Opens]), [0; 0]);
        assert_eq!(opened(&[NEW, Opens, Opens]), [1]);
        assert_eq!(opened(&[NEW, Opens, NEW, Opens]), [1, 3]);
        assert_eq!(opened(&[NEW, NEW, Opens, Opens]), [2]);
    }

    #[test]
    fn what_may_be_the_same_click_opens_no_second_link() {
        use Event::Opens;
        assert_eq!(opened(&[NEW, Opens, SAME, Opens]), [1]);
        assert_eq!(opened(&[NEW, SAME, Opens]), [2]);
        assert_eq!(opened(&[SAME, Opens]), [1], "VoiceOver's");
    }
}
