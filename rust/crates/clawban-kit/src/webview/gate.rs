//! Which navigations a page may make: the load the app asked for, and nothing else.

/// Whether a load the app asked for is still waiting for WebKit to ask about it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Gate {
    #[default]
    Shut,
    /// This many loads were started and not yet asked about: a second one can start before WebKit asks about the first.
    Open(u32),
}

pub(super) enum Event<'a> {
    LoadStarted,
    /// The latest load is done, so no load of ours is left to let through.
    LoadFinished,
    Navigation {
        target: Target,
        url: &'a str,
        /// The address our own load has: its base URL, or `about:blank`.
        ours: &'a str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    MainFrame,
    Subframe,
    NewWindow,
}

/// The gate after `event`, and whether a navigation may go ahead.
pub(super) fn step(gate: Gate, event: &Event) -> (Gate, bool) {
    match (gate, event) {
        (Gate::Shut, Event::LoadStarted) => (Gate::Open(1), true),
        (Gate::Open(loads), Event::LoadStarted) => (Gate::Open(loads + 1), true),
        (_, Event::LoadFinished) => (Gate::Shut, true),
        (Gate::Open(loads), Event::Navigation { target, url, ours })
            if *target == Target::MainFrame && url == ours =>
        {
            let left = if loads > 1 {
                Gate::Open(loads - 1)
            } else {
                Gate::Shut
            };
            (left, true)
        }
        // An empty frame has nothing in it to fetch, and its messages are refused.
        (_, Event::Navigation { target, url, .. }) => {
            (gate, *target == Target::Subframe && *url == "about:blank")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANK: &str = "about:blank";

    fn go(gate: Gate, target: Target, url: &str) -> (Gate, bool) {
        let ours = BLANK;
        step(gate, &Event::Navigation { target, url, ours })
    }

    #[test]
    fn only_the_apps_own_load_goes_through_and_only_once() {
        let (open, _) = step(Gate::Shut, &Event::LoadStarted);
        assert_eq!(go(open, Target::MainFrame, BLANK), (Gate::Shut, true));
        assert_eq!(
            go(Gate::Shut, Target::MainFrame, BLANK),
            (Gate::Shut, false)
        );
    }

    #[test]
    fn the_page_shown_before_cannot_use_the_next_ones_load() {
        let (open, _) = step(Gate::Shut, &Event::LoadStarted);
        for target in [Target::MainFrame, Target::Subframe, Target::NewWindow] {
            assert_eq!(go(open, target, "https://example.com/"), (open, false));
        }
        assert_eq!(go(open, Target::NewWindow, BLANK), (open, false));
    }

    #[test]
    fn two_loads_in_a_row_both_go_through() {
        let (one, _) = step(Gate::Shut, &Event::LoadStarted);
        let (two, _) = step(one, &Event::LoadStarted);
        let (left, first) = go(two, Target::MainFrame, BLANK);
        let (shut, second) = go(left, Target::MainFrame, BLANK);
        assert_eq!((shut, first, second), (Gate::Shut, true, true));
        assert_eq!(step(two, &Event::LoadFinished).0, Gate::Shut);
    }

    #[test]
    fn a_frame_may_be_empty_and_nothing_else() {
        assert!(go(Gate::Shut, Target::Subframe, BLANK).1);
        for url in ["about:srcdoc", "data:text/html,x", "https://example.com/"] {
            assert!(!go(Gate::Shut, Target::Subframe, url).1, "{url}");
        }
    }
}
