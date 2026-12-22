//! When to sync: right away, then a minute after each pass, and shortly after an edit. Pure: the caller runs the passes
//! and wakes it up.

use std::time::{Duration, Instant};

/// From the end of a pass to the next.
pub const INTERVAL: Duration = Duration::from_secs(60);
/// From the last edit to the pass that sends it, so a burst of edits goes together.
pub const AFTER_EDIT: Duration = Duration::from_millis(1500);

/// Where the schedule stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Stopped,
    /// Waiting until `next`, or for the last edit to settle; never before `not_before`, which Linear asked for.
    Waiting {
        next: Instant,
        not_before: Instant,
        edited: Option<Instant>,
    },
    /// A pass is running. An edit since it started needs another.
    Running { edited: Option<Instant> },
}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Linear is connected.
    Start,
    /// The user asks for a pass now.
    SyncNow,
    /// The user edited a card that syncs.
    Edited,
    /// The time last asked for has come.
    Woke,
    /// The pass ended. Linear may have said how long to leave it alone.
    Finished { retry_after: Option<Duration> },
    /// Linear was disconnected.
    Stop,
}

/// What the caller has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Nothing,
    /// Start a pass over every Linear board, and send [`Event::Finished`] after it.
    Run,
    /// Send [`Event::Woke`] then. An earlier request no longer counts.
    WakeAt(Instant),
}

impl State {
    fn due(self) -> Option<Instant> {
        match self {
            Self::Waiting {
                next,
                not_before,
                edited,
            } => {
                let after_edit = edited.map_or(next, |at| next.min(at + AFTER_EDIT));
                Some(after_edit.max(not_before))
            }
            Self::Stopped | Self::Running { .. } => None,
        }
    }
}

/// The next state, and what to do.
pub fn step(state: State, event: Event, now: Instant) -> (State, Effect) {
    let running = (State::Running { edited: None }, Effect::Run);
    let wait = |state: State| (state, state.due().map_or(Effect::Nothing, Effect::WakeAt));
    match (state, event) {
        (_, Event::Stop) => (State::Stopped, Effect::Nothing),
        (State::Stopped, Event::Start) | (State::Waiting { .. }, Event::Start | Event::SyncNow) => {
            running
        }
        (State::Running { .. }, Event::SyncNow | Event::Edited) => {
            (State::Running { edited: Some(now) }, Effect::Nothing)
        }
        (
            State::Waiting {
                next, not_before, ..
            },
            Event::Edited,
        ) => wait(State::Waiting {
            next,
            not_before,
            edited: Some(now),
        }),
        (State::Waiting { .. }, Event::Woke) => {
            if state.due().is_some_and(|due| now >= due) {
                running
            } else {
                wait(state)
            }
        }
        (State::Running { edited }, Event::Finished { retry_after }) => wait(State::Waiting {
            next: now + INTERVAL,
            not_before: now + retry_after.unwrap_or_default(),
            edited,
        }),
        (State::Stopped, _)
        | (State::Running { .. }, Event::Start | Event::Woke)
        | (State::Waiting { .. }, Event::Finished { .. }) => (state, Effect::Nothing),
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::time::{Clock, SystemClock};

    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn it_runs_at_once_then_a_minute_after_each_pass() {
        let t = SystemClock.instant();
        let (state, effect) = step(State::Stopped, Event::Start, t);
        assert_eq!(effect, Effect::Run);
        let done = Event::Finished { retry_after: None };
        let (state, effect) = step(state, done, t + 5 * MS);
        let next = t + 5 * MS + INTERVAL;
        assert_eq!(effect, Effect::WakeAt(next));
        assert_eq!(step(state, Event::Woke, next - MS).1, effect);
        assert_eq!(step(state, Event::Woke, next).1, Effect::Run);
        assert_eq!(step(state, Event::SyncNow, t + 6 * MS).1, Effect::Run);
        let stopped = step(state, Event::Stop, t).0;
        assert_eq!(
            step(stopped, Event::Edited, t),
            (State::Stopped, Effect::Nothing)
        );
    }

    #[test]
    fn a_burst_of_edits_is_sent_together() {
        let t = SystemClock.instant();
        let waiting = State::Waiting {
            next: t + INTERVAL,
            not_before: t,
            edited: None,
        };
        let (state, effect) = step(waiting, Event::Edited, t);
        assert_eq!(effect, Effect::WakeAt(t + AFTER_EDIT));
        let later = t + 1000 * MS;
        let (state, effect) = step(state, Event::Edited, later);
        assert_eq!(effect, Effect::WakeAt(later + AFTER_EDIT));
        assert_eq!(step(state, Event::Woke, t + AFTER_EDIT).1, effect);
        assert_eq!(step(state, Event::Woke, later + AFTER_EDIT).1, Effect::Run);
        // An edit never puts off the regular pass.
        let late = t + INTERVAL - 200 * MS;
        assert_eq!(
            step(waiting, Event::Edited, late).1,
            Effect::WakeAt(t + INTERVAL)
        );
    }

    #[test]
    fn an_edit_during_a_pass_needs_another() {
        let t = SystemClock.instant();
        let (state, effect) = step(State::Running { edited: None }, Event::Edited, t);
        assert_eq!(effect, Effect::Nothing);
        let done = Event::Finished { retry_after: None };
        assert_eq!(
            step(state, done, t + 200 * MS).1,
            Effect::WakeAt(t + AFTER_EDIT)
        );
    }

    #[test]
    fn it_leaves_linear_alone_for_as_long_as_it_asked() {
        let t = SystemClock.instant();
        let wait = Duration::from_secs(300);
        let done = Event::Finished {
            retry_after: Some(wait),
        };
        let (state, effect) = step(State::Running { edited: Some(t) }, done, t);
        assert_eq!(effect, Effect::WakeAt(t + wait));
        assert_eq!(
            step(state, Event::Edited, t + MS).1,
            Effect::WakeAt(t + wait)
        );
    }
}
