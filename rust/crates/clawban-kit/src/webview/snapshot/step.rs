//! When to measure a page, when it has settled, and what to draw: the timing of a picture without the web view.

use serde::Deserialize;

use super::{SnapshotError, SnapshotSize};

const POLL: f64 = 0.1;
/// Measurements in a row with the same height before a page counts as settled.
const STEADY: u8 = 3;
/// A page that never settles is drawn as it is after about 12 seconds.
const MAX_POLLS: u16 = 120;
/// For the page to lay out and paint again at its final size.
const REPAINT: f64 = 0.35;
pub(super) const LOAD_DEADLINE: f64 = 20.0;
pub(super) const DEADLINE: f64 = 40.0;

/// In CSS pixels.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(from = "[f64; 4]")]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<[f64; 4]> for Rect {
    /// The smallest whole-pixel rectangle around it.
    fn from([x, y, width, height]: [f64; 4]) -> Self {
        let (left, top) = (x.floor(), y.floor());
        Self {
            x: left,
            y: top,
            width: (x + width).ceil() - left,
            height: (y + height).ceil() - top,
        }
    }
}

/// What the page says about itself.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub(super) struct Measured {
    /// Queries without an answer.
    pub busy: u32,
    pub height: f64,
    /// The part asked for, if there is a selector and it matches.
    pub part: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum State {
    Loading,
    Settling { last: f64, steady: u8, polls: u16 },
    Repainting { drawn: Rect, truncated: bool },
    Drawing { drawn: Rect, truncated: bool },
    Done,
}

#[derive(Debug)]
pub(super) enum Event {
    Loaded,
    LoadFailed(String),
    /// `None` if the page couldn't be measured.
    Measured(Option<Measured>),
    Drawn(Result<Vec<u8>, String>),
    LoadTimedOut,
    TimedOut,
}

#[derive(Debug, PartialEq)]
pub(super) enum Effect {
    HandOverBoard,
    MeasureIn(f64),
    /// Makes the view this tall, so all of the picture is laid out and painted.
    Resize(f64),
    Draw(Rect),
    Finish(Result<Drawn, SnapshotError>),
}

#[derive(Debug, PartialEq)]
pub(super) struct Drawn {
    pub png: Vec<u8>,
    pub rect: Rect,
    pub truncated: bool,
}

pub(super) fn step(state: State, event: Event, size: &SnapshotSize) -> (State, Vec<Effect>) {
    let fail = |error| (State::Done, vec![Effect::Finish(Err(error))]);
    match (state, event) {
        (State::Done, _) => (State::Done, vec![]),
        (_, Event::TimedOut) => fail(SnapshotError::TimedOut),
        (State::Loading, Event::LoadTimedOut) => fail(SnapshotError::LoadFailed(
            "it took longer than 20 seconds".to_owned(),
        )),
        (_, Event::LoadFailed(reason)) => fail(SnapshotError::LoadFailed(reason)),
        (State::Loading, Event::Loaded) => {
            let settling = State::Settling {
                last: -1.0,
                steady: 0,
                polls: 0,
            };
            (
                settling,
                vec![Effect::HandOverBoard, Effect::MeasureIn(POLL)],
            )
        }
        (
            State::Settling {
                last,
                steady,
                polls,
            },
            Event::Measured(measured),
        ) => {
            let polls = polls + 1;
            let still = measured.is_some_and(|m| m.busy == 0 && m.height == last);
            let steady = if still { steady + 1 } else { 0 };
            if steady < STEADY && polls < MAX_POLLS {
                let last = measured.map_or(-1.0, |m| m.height);
                let settling = State::Settling {
                    last,
                    steady,
                    polls,
                };
                return (settling, vec![Effect::MeasureIn(POLL)]);
            }
            match choose(measured, size) {
                Ok((drawn, truncated)) => (
                    State::Repainting { drawn, truncated },
                    vec![
                        Effect::Resize(drawn.y + drawn.height),
                        Effect::MeasureIn(REPAINT),
                    ],
                ),
                Err(error) => fail(error),
            }
        }
        (State::Repainting { drawn, truncated }, Event::Measured(measured)) => {
            // The part may have moved when the view changed size; the view's height is settled.
            let bottom = drawn.y + drawn.height;
            let drawn = match measured.and_then(|m| m.part) {
                Some(part) if size.selector.is_some() && part.y < bottom => Rect {
                    height: part.height.min(bottom - part.y),
                    ..part
                },
                _ => drawn,
            };
            (
                State::Drawing { drawn, truncated },
                vec![Effect::Draw(drawn)],
            )
        }
        (State::Drawing { drawn, truncated }, Event::Drawn(result)) => {
            let result = result
                .map(|png| Drawn {
                    png,
                    rect: drawn,
                    truncated,
                })
                .map_err(SnapshotError::DrawFailed);
            (State::Done, vec![Effect::Finish(result)])
        }
        (state, _) => (state, vec![]),
    }
}

/// The part of the page to draw, and whether its bottom had to be cut off.
fn choose(measured: Option<Measured>, size: &SnapshotSize) -> Result<(Rect, bool), SnapshotError> {
    let measured = measured.ok_or(SnapshotError::Empty)?;
    let max = f64::from(size.max_height);
    let mut rect = match (&size.selector, size.height) {
        (Some(selector), _) => measured
            .part
            .ok_or_else(|| SnapshotError::NoMatch(selector.clone()))?,
        (None, height) => Rect {
            x: 0.0,
            y: 0.0,
            width: f64::from(size.width),
            height: height.map_or(measured.height, f64::from),
        },
    };
    if rect.width < 1.0 || rect.height < 1.0 {
        return Err(SnapshotError::Empty);
    }
    let truncated = rect.y + rect.height > max;
    if truncated {
        rect.height = (max - rect.y).max(1.0);
    }
    Ok((rect, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(busy: u32, height: f64, part: Option<Rect>) -> Event {
        Event::Measured(Some(Measured { busy, height, part }))
    }

    /// Feeds a loaded page the same measurement until it asks for something other than another one.
    fn settle(size: &SnapshotSize, height: f64, part: Option<Rect>) -> (State, Vec<Effect>) {
        let (mut state, _) = step(State::Loading, Event::Loaded, size);
        loop {
            let (next, effects) = step(state, measured(0, height, part), size);
            if effects != [Effect::MeasureIn(POLL)] {
                return (next, effects);
            }
            state = next;
        }
    }

    #[test]
    fn draws_the_whole_page_once_it_stops_changing() {
        let size = SnapshotSize::width(600);
        let (state, effects) = step(State::Loading, Event::Loaded, &size);
        assert_eq!(effects, [Effect::HandOverBoard, Effect::MeasureIn(POLL)]);
        let (state, effects) = step(state, measured(0, 90.0, None), &size);
        assert_eq!(effects, [Effect::MeasureIn(POLL)]);
        assert!(matches!(state, State::Settling { steady: 0, .. }));

        let (state, effects) = settle(&size, 500.0, None);
        assert_eq!(effects, [Effect::Resize(500.0), Effect::MeasureIn(REPAINT)]);
        let (state, effects) = step(state, measured(0, 500.0, None), &size);
        let whole = Rect::from([0.0, 0.0, 600.0, 500.0]);
        assert_eq!(effects, [Effect::Draw(whole)]);
        let (state, effects) = step(state, Event::Drawn(Ok(vec![1])), &size);
        assert_eq!(state, State::Done);
        let drawn = Drawn {
            png: vec![1],
            rect: whole,
            truncated: false,
        };
        assert_eq!(effects, [Effect::Finish(Ok(drawn))]);
    }

    #[test]
    fn waits_for_queries_but_not_forever() {
        let size = SnapshotSize::width(400);
        let (mut state, _) = step(State::Loading, Event::Loaded, &size);
        let mut polls = 0;
        while matches!(state, State::Settling { .. }) {
            (state, _) = step(state, measured(1, 50.0, None), &size);
            polls += 1;
        }
        assert_eq!(polls, MAX_POLLS);
    }

    #[test]
    fn cuts_a_page_at_the_cap() {
        let mut size = SnapshotSize::width(400);
        size.max_height = 1000;
        let (state, effects) = settle(&size, 3000.0, None);
        assert_eq!(effects[0], Effect::Resize(1000.0));
        assert!(matches!(
            state,
            State::Repainting {
                truncated: true,
                ..
            }
        ));
    }

    #[test]
    fn a_fixed_height_wins_over_the_pages_own() {
        let mut size = SnapshotSize::width(400);
        size.height = Some(300);
        assert_eq!(settle(&size, 3000.0, None).1[0], Effect::Resize(300.0));
    }

    #[test]
    fn a_selector_draws_its_part_where_it_ends_up() {
        let mut size = SnapshotSize::width(400);
        size.selector = Some("#part".into());
        let part = Rect::from([20.4, 900.2, 300.0, 120.0]);
        assert_eq!(
            (part.x, part.y, part.width, part.height),
            (20.0, 900.0, 301.0, 121.0)
        );
        let (state, _) = settle(&size, 1100.0, Some(part));
        let moved = Rect { y: 800.0, ..part };
        let (_, effects) = step(state, measured(0, 1100.0, Some(moved)), &size);
        assert_eq!(effects, [Effect::Draw(moved)]);

        let missing = SnapshotError::NoMatch("#part".into());
        assert_eq!(
            settle(&size, 1100.0, None).1,
            [Effect::Finish(Err(missing))]
        );
    }

    #[test]
    fn a_page_that_hangs_ends_the_job_once() {
        let size = SnapshotSize::width(400);
        let (state, effects) = step(State::Loading, Event::LoadTimedOut, &size);
        assert!(matches!(
            effects[..],
            [Effect::Finish(Err(SnapshotError::LoadFailed(_)))]
        ));
        assert_eq!(step(state, Event::TimedOut, &size), (State::Done, vec![]));

        let (loaded, _) = step(State::Loading, Event::Loaded, &size);
        assert_eq!(step(loaded, Event::LoadTimedOut, &size), (loaded, vec![]));
        let (state, effects) = step(loaded, Event::TimedOut, &size);
        assert_eq!(state, State::Done);
        assert_eq!(effects, [Effect::Finish(Err(SnapshotError::TimedOut))]);
    }
}
