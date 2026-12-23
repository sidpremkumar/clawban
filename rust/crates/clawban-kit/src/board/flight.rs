//! A card the app moved, carried to its new place by the claw: `CardFlight.swift` as a state machine.
//!
//! The claw comes down from the top of the board, takes the card, runs along and puts it down. The data has the card
//! in its new place already; this only shows it getting there. [`step`] is given where that place is each time a leg
//! ends, because scrolling or another move can take it away while the card is in the air.

use rune::machine::Effects;

use super::claw::GRIP;
use super::frames::Rect;

/// A column's header: cards start below it.
const HEADER: f32 = 44.0;
/// How often a card follows a landing place that moved.
const RETRIES: u8 = 3;
/// How far a landing place may be off and still do.
const CLOSE: f32 = 40.0;
/// How far a carried card leans while it runs along, in degrees.
const LEAN: f32 = 8.0;
/// A row that has just been made is laid out by then.
const LAYOUT: f64 = 0.35;
const GRAB: f64 = 0.14;
const RELEASE: f64 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// The card's top left, in the board's space.
    pub origin: [f32; 2],
    /// The card's row is in sight there. Otherwise the card shrinks away as it arrives.
    pub visible: bool,
}

/// The card's frame, when it is really in sight in its column.
pub fn in_sight(card: Option<Rect>, column: Option<Rect>) -> Option<Rect> {
    let [x, y, width, height] = card?;
    let [left, top, room, tall] = column?;
    let (middle_x, middle_y) = (x + width / 2.0, y + height / 2.0);
    let inside = middle_y > top + HEADER
        && middle_y < top + tall
        && middle_x > left
        && middle_x < left + room;
    inside.then_some([x, y, width, height])
}

/// Where a card `size` big goes in `column`. `None` when the column isn't on screen.
pub fn landing(card: Option<Rect>, column: Option<Rect>, size: [f32; 2]) -> Option<Landing> {
    let [left, top, room, tall] = column?;
    if let Some([x, y, ..]) = in_sight(card, column) {
        return Some(Landing {
            origin: [x, y],
            visible: true,
        });
    }
    let bottom = top + tall;
    let below = card.is_some_and(|[_, y, _, height]| y + height / 2.0 >= bottom);
    let y = if below {
        bottom - size[1]
    } else {
        top + HEADER
    };
    Some(Landing {
        origin: [left + (room - size[0]) / 2.0, y],
        visible: false,
    })
}

/// How high a card is carried: clear of both ends, and low enough to keep the claw's fingers on the board.
pub fn carry_height(from: f32, to: f32) -> f32 {
    (from.min(to) - 34.0).max(36.0)
}

/// Out of sight above the board.
pub fn above(height: f32) -> f32 {
    -height - 30.0
}

/// How far over a card at `y` the claw is out of sight.
pub fn raised(y: f32) -> f32 {
    y.max(0.0) + GRIP + 10.0
}

pub fn seconds(distance: f32) -> f64 {
    f64::from((0.24 + distance.abs() / 2200.0).min(0.7))
}

/// One leg of a flight. Each lasts until its [`FlightEffect::Wait`] is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlightState {
    /// Not set off yet: one claw leaves after another.
    Waiting,
    /// The claw comes down to the card.
    Reaching,
    Grabbing,
    /// The card comes from somewhere that isn't on screen, and its new row is being laid out.
    Appearing,
    Rising {
        to_x: f32,
    },
    /// Running along, leaning back. Straightens up for the last `rest` seconds.
    Crossing {
        rest: f64,
    },
    Levelling,
    Lowering {
        to: Landing,
    },
    Releasing,
    /// The card is in its row; only the claw is still here.
    Leaving,
    /// Up and out: its new place isn't on this board.
    FlyingAway,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    EaseIn,
    EaseOut,
    EaseInOut,
    /// SwiftUI's `.smooth`: a spring that doesn't overshoot.
    Smooth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlightEffect {
    /// How far the claw hangs over the card.
    Reach(f32, f64, Pace),
    MoveX(f32, f64, Pace),
    MoveY(f32, f64, Pace),
    /// Puts the card at this `x`, and shows it.
    Appear(f32),
    /// The claw closes on the card, or lets go.
    Hold(bool),
    Lift(bool),
    /// The card left its old column, which closes up.
    Depart,
    /// Degrees.
    Lean(f32),
    Vanish(bool),
    /// The card's own row shows it from now on.
    Land,
    /// Until the next [`step`].
    Wait(f64),
}

/// A card on its way: what [`step`] works on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub state: FlightState,
    /// Where the card is, or is going on this leg.
    pub at: [f32; 2],
    pub height: f32,
    retries: u8,
}

impl Flight {
    /// `from`: the card's frame in its old column, in the board's space; `None` when it isn't in sight there.
    pub fn new(from: Option<Rect>, height: f32) -> Self {
        Self {
            state: FlightState::Waiting,
            at: from.map_or([0.0, above(height)], |[x, y, ..]| [x, y]),
            height,
            retries: 0,
        }
    }

    /// The claw has it, or is on its way to it: its row keeps its place but doesn't draw it.
    pub fn is_carrying(&self) -> bool {
        !matches!(self.state, FlightState::Leaving | FlightState::Done)
    }

    fn is_from_above(&self) -> bool {
        self.at[1] <= above(self.height)
    }

    /// To its landing: up and along when that is in another column, then down.
    fn travel(&mut self, to: Option<Landing>, out: &mut Effects<FlightEffect>) {
        let Some(to) = to else {
            let y = above(self.height);
            let up = seconds(self.at[1] - y);
            self.leg(FlightState::FlyingAway, up, out);
            self.at[1] = y;
            return out.push(FlightEffect::MoveY(y, up, Pace::EaseIn));
        };
        if (self.at[0] - to.origin[0]).abs() <= 1.0 {
            return self.lower(to, out);
        }
        let y = carry_height(self.at[1], to.origin[1]);
        let up = seconds(self.at[1] - y);
        self.at[1] = y;
        out.push(FlightEffect::MoveY(y, up, Pace::EaseInOut));
        self.leg(FlightState::Rising { to_x: to.origin[0] }, up * 0.75, out);
    }

    fn lower(&mut self, to: Landing, out: &mut Effects<FlightEffect>) {
        let down = seconds(to.origin[1] - self.at[1]);
        self.at = to.origin;
        out.push(FlightEffect::MoveX(to.origin[0], down, Pace::Smooth));
        out.push(FlightEffect::MoveY(to.origin[1], down, Pace::Smooth));
        out.push(FlightEffect::Lift(false));
        out.push(FlightEffect::Vanish(!to.visible));
        self.leg(FlightState::Lowering { to }, down, out);
    }

    fn leg(&mut self, state: FlightState, wait: f64, out: &mut Effects<FlightEffect>) {
        self.state = state;
        out.push(FlightEffect::Wait(wait));
    }
}

/// The leg is over: starts the next one. `landing` is where the card goes, as things are now.
pub fn step(flight: &mut Flight, landing: Option<Landing>) -> Effects<FlightEffect> {
    let mut out = Effects::none();
    match flight.state {
        FlightState::Waiting if flight.is_from_above() => {
            flight.leg(FlightState::Appearing, LAYOUT, &mut out);
        }
        FlightState::Waiting => {
            let down = seconds(raised(flight.at[1]));
            out.push(FlightEffect::Reach(0.0, down, Pace::EaseOut));
            flight.leg(FlightState::Reaching, down, &mut out);
        }
        FlightState::Reaching => {
            out.push(FlightEffect::Hold(true));
            flight.leg(FlightState::Grabbing, GRAB, &mut out);
        }
        FlightState::Grabbing => {
            out.push(FlightEffect::Depart);
            out.push(FlightEffect::Lift(true));
            flight.travel(landing, &mut out);
        }
        FlightState::Appearing => match landing {
            Some(to) => {
                flight.at[0] = to.origin[0];
                out.push(FlightEffect::Appear(to.origin[0]));
                flight.lower(to, &mut out);
            }
            None => flight.state = FlightState::Done,
        },
        FlightState::Rising { to_x } => {
            let by = to_x - flight.at[0];
            let along = seconds(by) + 0.1;
            flight.at[0] = to_x;
            out.push(FlightEffect::MoveX(to_x, along, Pace::EaseInOut));
            out.push(FlightEffect::Lean(LEAN.copysign(by)));
            let rest = along * 0.4;
            flight.leg(FlightState::Crossing { rest }, along * 0.6, &mut out);
        }
        FlightState::Crossing { rest } => {
            out.push(FlightEffect::Lean(0.0));
            flight.leg(FlightState::Levelling, rest, &mut out);
        }
        FlightState::Levelling => match landing {
            Some(to) => flight.lower(to, &mut out),
            None => flight.travel(None, &mut out),
        },
        FlightState::Lowering { to } => {
            let off = |now: &Landing| {
                let away =
                    (now.origin[0] - to.origin[0]).abs() + (now.origin[1] - to.origin[1]).abs();
                now.visible != to.visible || away > CLOSE
            };
            flight.retries += 1;
            match landing.filter(off) {
                Some(now) if flight.retries < RETRIES => {
                    out.push(FlightEffect::Lift(true));
                    out.push(FlightEffect::Vanish(false));
                    flight.travel(Some(now), &mut out);
                }
                _ => {
                    out.push(FlightEffect::Hold(false));
                    flight.leg(FlightState::Releasing, RELEASE, &mut out);
                }
            }
        }
        FlightState::Releasing => {
            let up = raised(flight.at[1]);
            let time = seconds(flight.at[1]);
            out.push(FlightEffect::Land);
            out.push(FlightEffect::Reach(up, time, Pace::EaseIn));
            flight.leg(FlightState::Leaving, time, &mut out);
        }
        FlightState::Leaving | FlightState::FlyingAway | FlightState::Done => {
            flight.state = FlightState::Done;
        }
    }
    out
}

/// `ClawTests.swift`: where a flight lands, and how it gets there.
#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f32; 2] = [276.0, 80.0];
    const COLUMN: Rect = [300.0, 12.0, 292.0, 600.0];

    fn at(x: f32, y: f32) -> Option<Landing> {
        Some(Landing {
            origin: [x, y],
            visible: true,
        })
    }

    /// Runs a flight to its end and names its legs.
    fn legs(mut flight: Flight, mut to: impl FnMut(&Flight) -> Option<Landing>) -> Vec<String> {
        let mut legs = Vec::new();
        while flight.state != FlightState::Done && legs.len() < 40 {
            let landing = to(&flight);
            let effects = step(&mut flight, landing);
            let waits = effects
                .into_iter()
                .filter(|effect| matches!(effect, FlightEffect::Wait(time) if *time > 0.0));
            let going = flight.state != FlightState::Done;
            assert_eq!(waits.count(), usize::from(going), "{:?}", flight.state);
            let name = format!("{:?}", flight.state);
            legs.push(name.split(' ').next().unwrap().to_owned());
        }
        legs
    }

    #[test]
    fn it_lands_on_the_cards_row_when_that_is_in_sight() {
        let card = Some([308.0, 200.0, 276.0, 80.0]);
        assert_eq!(landing(card, Some(COLUMN), SIZE), at(308.0, 200.0));
    }

    #[test]
    fn a_row_out_of_sight_lands_at_the_near_end_of_its_column() {
        let ends = |y: f32| landing(Some([308.0, y, 276.0, 80.0]), Some(COLUMN), SIZE).unwrap();
        let (top, bottom) = (ends(-500.0), ends(900.0));
        assert_eq!((top.origin, top.visible), ([308.0, 56.0], false));
        assert_eq!((bottom.origin, bottom.visible), ([308.0, 532.0], false));
        // A row that isn't there yet arrives at the top.
        assert_eq!(landing(None, Some(COLUMN), SIZE), Some(top));
    }

    #[test]
    fn a_column_off_the_board_has_no_landing() {
        assert_eq!(landing(Some([0.0; 4]), None, SIZE), None);
    }

    #[test]
    fn a_card_is_taken_carried_and_put_down() {
        let flight = Flight::new(Some([8.0, 300.0, 276.0, 80.0]), 80.0);
        assert_eq!(
            legs(flight, |_| at(308.0, 100.0)),
            [
                "Reaching",
                "Grabbing",
                "Rising",
                "Crossing",
                "Levelling",
                "Lowering",
                "Releasing",
                "Leaving",
                "Done"
            ]
        );
    }

    #[test]
    fn a_card_from_elsewhere_comes_down_from_above() {
        assert_eq!(
            legs(Flight::new(None, 80.0), |_| at(308.0, 100.0)),
            ["Appearing", "Lowering", "Releasing", "Leaving", "Done"]
        );
        assert_eq!(
            legs(Flight::new(None, 80.0), |_| None),
            ["Appearing", "Done"]
        );
    }

    #[test]
    fn a_card_whose_place_is_not_on_the_board_flies_away() {
        let flight = Flight::new(Some([8.0, 300.0, 276.0, 80.0]), 80.0);
        assert_eq!(
            legs(flight, |_| None),
            ["Reaching", "Grabbing", "FlyingAway", "Done"]
        );
    }

    #[test]
    fn a_landing_that_keeps_moving_is_followed_three_times_and_no_more() {
        let flight = Flight::new(Some([8.0, 300.0, 276.0, 80.0]), 80.0);
        let mut y = 100.0;
        let legs = legs(flight, |_| {
            y += 60.0;
            at(308.0, y)
        });
        let lowered = legs.iter().filter(|leg| *leg == "Lowering").count();
        assert_eq!((lowered, legs.last().unwrap().as_str()), (3, "Done"));
    }

    #[test]
    fn it_leans_back_from_the_way_it_goes() {
        let lean = |to_x: f32| {
            let mut flight = Flight::new(Some([300.0, 300.0, 276.0, 80.0]), 80.0);
            flight.state = FlightState::Rising { to_x };
            step(&mut flight, None)
                .into_iter()
                .find_map(|effect| match effect {
                    FlightEffect::Lean(degrees) => Some(degrees),
                    _ => None,
                })
        };
        assert_eq!((lean(900.0), lean(0.0)), (Some(8.0), Some(-8.0)));
    }

    #[test]
    fn a_card_is_carried_clear_of_both_ends_and_never_off_the_top() {
        assert_eq!(carry_height(300.0, 100.0), 66.0);
        assert_eq!(carry_height(50.0, 60.0), 36.0);
        assert_eq!(
            (seconds(0.0), seconds(9000.0)),
            (f64::from(0.24_f32), f64::from(0.7_f32))
        );
    }
}
