//! The cards the claw is carrying on one board, and how many came to rest in each column.
//!
//! [`flight`](super::flight) says what happens next; this keeps the time, and the live values the view follows.

use std::collections::HashMap;
use std::f32::consts::PI;

use rune::{Anim, Curve, Easing, Live, Spring};

use super::claw::Grip;
use super::flight::{Flight, FlightEffect, FlightState, Landing, Pace, raised, step};
use super::frames::Rect;
use super::model::{BoardCard, Id};
use super::state::LIFTED_SCALE;

/// A sync can move a whole column at once. More than this many just slide.
const LIMIT: usize = 6;
/// Between one claw setting off and the next, in seconds.
const STAGGER: f64 = 0.45;
pub(crate) const SPRINGY: Spring = Spring::from_response(0.32, 0.78);
const LEAN: Spring = Spring::from_response(0.4, 0.7);
const SWING_BACK: Spring = Spring::from_response(0.6, 0.32);

/// How each of a flight's live values gets where it is going now.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Paces {
    pub x: Anim,
    pub y: Anim,
    pub reach: Anim,
    pub tilt: Anim,
}

fn anim(seconds: f64, pace: Pace) -> Anim {
    let seconds = seconds as f32;
    let easing = match pace {
        Pace::EaseIn => Easing::EASE_IN,
        Pace::EaseOut => Easing::EASE_OUT,
        Pace::EaseInOut => Easing::EASE_IN_OUT,
        Pace::Smooth => return Spring::from_response(seconds, 1.0).into(),
    };
    Curve::tween(seconds, easing).into()
}

/// One card on its way.
#[derive(Debug)]
pub(crate) struct Carried {
    pub card: BoardCard,
    /// The column it leaves and the cards that were below it there: where the gap it leaves goes.
    source: Option<Id>,
    following: Vec<Id>,
    /// Where it goes; `None` when that isn't on this board.
    destination: Option<Id>,
    flight: Flight,
    due: f64,
    pub width: f32,
    /// Its place in the board's space. Apart, because the trolley and the winch each move at their own pace.
    pub x: Live<[f32; 2]>,
    pub y: Live<[f32; 2]>,
    /// How far the claw hangs over the card.
    pub reach: Live<[f32; 2]>,
    /// Radians.
    pub tilt: Live<f32>,
    pub scale: Live<f32>,
    pub paces: Paces,
    pub grip: Grip,
    pub held: bool,
    pub lifted: bool,
    pub shown: bool,
    pub vanishing: bool,
    pub landed: bool,
    departed: bool,
}

impl Carried {
    fn new(relocation: Relocation, due: f64) -> Self {
        let Relocation {
            card,
            source,
            following,
            destination,
            from,
            width,
        } = relocation;
        let flight = Flight::new(from, card.height);
        let [x, y] = flight.at;
        let shown = from.is_some();
        let grip = Grip::default();
        grip.snap(!shown);
        let (reach, scale) = if shown {
            (raised(y), 1.0)
        } else {
            (0.0, LIFTED_SCALE)
        };
        Self {
            card,
            source,
            following,
            destination,
            flight,
            due,
            width,
            x: Live::new([x, 0.0]),
            y: Live::new([0.0, y]),
            reach: Live::new([0.0, -reach]),
            tilt: Live::new(0.0),
            scale: Live::new(scale),
            paces: Paces {
                x: SPRINGY.into(),
                y: SPRINGY.into(),
                reach: SPRINGY.into(),
                tilt: LEAN.into(),
            },
            grip,
            held: !shown,
            lifted: !shown,
            shown,
            vanishing: false,
            landed: false,
            departed: !shown,
        }
    }

    /// Hanging still in the air on its way, for a snapshot.
    pub fn posed(relocation: Relocation, origin: [f32; 2], degrees: f32) -> Self {
        let mut flight = Self::new(relocation, f64::INFINITY);
        flight.flight.state = FlightState::Levelling;
        flight.x.snap([origin[0], 0.0]);
        flight.y.snap([0.0, origin[1]]);
        flight.reach.snap([0.0; 2]);
        flight.tilt.snap(degrees * PI / 180.0);
        flight.scale.snap(LIFTED_SCALE);
        flight.grip.snap(true);
        flight.held = true;
        flight.lifted = true;
        flight.shown = true;
        flight.departed = true;
        flight
    }

    /// Runs the leg that is due. `true` when the card came to rest in its new column.
    fn step(&mut self, now: f64, landing: Option<Landing>) -> bool {
        let mut landed = false;
        for effect in step(&mut self.flight, landing) {
            match effect {
                FlightEffect::Reach(to, time, pace) => {
                    self.paces.reach = anim(time, pace);
                    self.reach.set([0.0, -to]);
                }
                FlightEffect::MoveX(to, time, pace) => {
                    self.paces.x = anim(time, pace);
                    self.x.set([to, 0.0]);
                }
                FlightEffect::MoveY(to, time, pace) => {
                    self.paces.y = anim(time, pace);
                    self.y.set([0.0, to]);
                }
                FlightEffect::Appear(x) => {
                    self.x.snap([x, 0.0]);
                    self.shown = true;
                }
                FlightEffect::Hold(on) => {
                    self.held = on;
                    self.grip.hold(on);
                }
                FlightEffect::Lift(on) => {
                    self.lifted = on;
                    self.scale.set(if on { LIFTED_SCALE } else { 1.0 });
                }
                FlightEffect::Depart => self.departed = true,
                FlightEffect::Lean(degrees) => {
                    let spring = if degrees == 0.0 { SWING_BACK } else { LEAN };
                    self.paces.tilt = spring.into();
                    self.tilt.set(degrees * PI / 180.0);
                }
                FlightEffect::Vanish(on) => self.vanishing = on,
                FlightEffect::Land => {
                    self.landed = true;
                    landed = true;
                }
                // After the leg that was due, not after a late poll, so flights keep their pace.
                FlightEffect::Wait(time) => self.due = (self.due + time).max(now),
            }
        }
        landed
    }
}

/// A card that changed column in the data.
#[derive(Clone, Debug)]
pub(crate) struct Relocation {
    pub card: BoardCard,
    pub source: Option<Id>,
    pub following: Vec<Id>,
    pub destination: Option<Id>,
    /// Where it was, in the board's space, when it was in sight.
    pub from: Option<Rect>,
    pub width: f32,
}

#[derive(Debug, Default)]
pub(crate) struct Flights {
    flights: Vec<Carried>,
    arrivals: HashMap<Id, u32>,
}

impl Flights {
    /// Sets off after the cards that just changed column, in the order they are given.
    pub fn send(&mut self, moved: impl IntoIterator<Item = Relocation>, now: f64) {
        let mut waiting = 0_u8;
        for each in moved {
            let same = |flight: &Carried| flight.card.id == each.card.id;
            if let Some(index) = self.flights.iter().position(same) {
                if self.flights[index].flight.is_carrying() && !self.flights[index].landed {
                    // Moved again on the way: it goes on from where it is.
                    self.flights[index].destination = each.destination;
                    continue;
                }
                self.flights.remove(index);
            }
            if self.flights.len() >= LIMIT {
                self.arrived(each.destination.as_ref());
                continue;
            }
            let due = now + f64::from(waiting) * STAGGER;
            waiting += 1;
            self.flights.push(Carried::new(each, due));
        }
    }

    /// A card came to rest in `column`.
    pub fn arrived(&mut self, column: Option<&Id>) {
        if let Some(column) = column {
            *self.arrivals.entry(column.clone()).or_default() += 1;
        }
    }

    pub fn arrivals(&self, column: &str) -> u32 {
        self.arrivals.get(column).copied().unwrap_or_default()
    }

    /// Runs every leg that is due. `landing` finds where a card goes in a column now. `true` when the board looks
    /// different.
    pub fn poll(
        &mut self,
        now: f64,
        landing: impl Fn(&str, &Id, [f32; 2]) -> Option<Landing>,
    ) -> bool {
        let mut landed = Vec::new();
        let mut changed = false;
        for flight in self.flights.iter_mut().filter(|flight| flight.due <= now) {
            changed = true;
            let size = [flight.width, flight.card.height];
            let to = flight
                .destination
                .as_ref()
                .and_then(|column| landing(column, &flight.card.id, size));
            if flight.step(now, to) {
                landed.extend(flight.destination.clone());
            }
        }
        for column in landed {
            self.arrived(Some(&column));
        }
        self.flights
            .retain(|flight| flight.flight.state != FlightState::Done);
        changed
    }

    pub fn next_due(&self) -> Option<f64> {
        self.flights
            .iter()
            .map(|flight| flight.due)
            .min_by(f64::total_cmp)
    }

    pub fn pose(&mut self, flight: Carried) {
        self.flights.push(flight);
    }

    /// The board went off screen: every card is simply where it belongs.
    pub fn cancel(&mut self) {
        self.flights.clear();
    }

    pub fn is_carrying(&self, card: &str) -> bool {
        self.flights
            .iter()
            .any(|flight| *flight.card.id == *card && !flight.landed)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Carried> {
        self.flights.iter()
    }

    /// The room `column` keeps for cards the claw hasn't lifted yet: the index each gap is above, among `cards`, and
    /// its card's height.
    pub fn gaps<'a>(
        &'a self,
        column: &'a str,
        cards: &'a [BoardCard],
    ) -> impl Iterator<Item = (usize, f32)> + 'a {
        self.flights
            .iter()
            .filter(move |flight| !flight.departed && flight.source.as_deref() == Some(column))
            .map(|flight| {
                let below = |card: &BoardCard| flight.following.contains(&card.id);
                let index = cards.iter().position(below).unwrap_or(cards.len());
                (index, flight.card.height)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(id: &str, from: Option<Rect>, to: Option<&str>) -> Relocation {
        Relocation {
            card: BoardCard {
                id: id.into(),
                title: id.into(),
                height: 80.0,
            },
            source: Some("todo".into()),
            following: vec!["below".into()],
            destination: to.map(Id::from),
            from,
            width: 276.0,
        }
    }

    const HERE: Option<Rect> = Some([8.0, 300.0, 276.0, 80.0]);

    fn there(_: &str, _: &Id, _: [f32; 2]) -> Option<Landing> {
        Some(Landing {
            origin: [608.0, 100.0],
            visible: true,
        })
    }

    /// Polls as an app does: whenever something is due.
    fn run(flights: &mut Flights) -> f64 {
        let mut now = 0.0;
        while let Some(due) = flights.next_due() {
            now = due;
            assert!(flights.poll(now, there));
        }
        now
    }

    /// `ClawTests.testArrivalsCountPerColumnAndSkipCardsThatLeftTheBoard`.
    #[test]
    fn arrivals_count_per_column_and_skip_cards_that_left_the_board() {
        let mut flights = Flights::default();
        flights.arrived(Some(&"done".into()));
        flights.arrived(None);
        flights.send(
            [moved("a", HERE, Some("done")), moved("b", HERE, None)],
            0.0,
        );
        run(&mut flights);
        assert_eq!((flights.arrivals("done"), flights.arrivals("todo")), (2, 0));
    }

    #[test]
    fn a_flight_ends_with_its_card_in_the_column() {
        let mut flights = Flights::default();
        flights.send([moved("a", HERE, Some("done"))], 0.0);
        assert!(flights.is_carrying("a"));
        let seconds = run(&mut flights);
        assert!((1.5..3.5).contains(&seconds), "{seconds}");
        assert!(!flights.is_carrying("a") && flights.iter().next().is_none());
    }

    #[test]
    fn more_than_a_few_at_once_just_slide() {
        let mut flights = Flights::default();
        let all = (0..9).map(|i| moved(&format!("card-{i}"), HERE, Some("done")));
        flights.send(all, 0.0);
        assert_eq!((flights.iter().count(), flights.arrivals("done")), (6, 3));
    }

    #[test]
    fn a_card_moved_again_in_the_air_goes_on_to_its_new_column() {
        let mut flights = Flights::default();
        flights.send([moved("a", HERE, Some("done"))], 0.0);
        flights.poll(0.0, there);
        flights.send([moved("a", None, Some("review"))], 0.1);
        assert_eq!(flights.iter().count(), 1);
        run(&mut flights);
        assert_eq!(
            (flights.arrivals("done"), flights.arrivals("review")),
            (0, 1)
        );
    }

    #[test]
    fn the_old_column_keeps_a_cards_room_until_the_claw_lifts_it() {
        let card = |id: &str| BoardCard {
            id: id.into(),
            title: id.into(),
            height: 50.0,
        };
        let cards = [card("above"), card("below")];
        let mut flights = Flights::default();
        flights.send([moved("a", HERE, Some("done"))], 0.0);
        let gaps = |flights: &Flights| flights.gaps("todo", &cards).collect::<Vec<_>>();
        assert_eq!(gaps(&flights), [(1, 80.0)]);
        // Set off, taken, lifted.
        for _ in 0..3 {
            let due = flights.next_due().unwrap();
            flights.poll(due, there);
        }
        assert_eq!(gaps(&flights), []);
    }
}
