//! The claw that carries an answer from the decisions to the mate: it comes down on what the user picked, lifts it as a
//! crate, runs it along and puts it down in the [`bay`](super::bay). Only a show: the mission has the answer already.

use std::cell::Cell;
use std::f32::consts::PI;

use clawban_domain::chat::text;
use clawban_kit::board::{CLAW_GRIP, CLAW_PIVOT, Grip, carrying_claw, dent_shade, dented};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{BOLD, SEMIBOLD, TypeRole, radius};
use rune::{Anim, Curve, Easing, El, Live, Spring, Transition, Tx, el, row};

use super::super::parts::Tone;
use crate::screens::bridge::forms::parse_option;

/// `x, y, width, height`.
type Rect = [f32; 4];

const WIDTH: f32 = 210.0;
const HEIGHT: f32 = 42.0;
/// The most a crate says of an answer.
const SUMMARY: usize = 34;
/// How long the bay says what arrived.
const SAYS: f64 = 4.0;
const GRAB: f64 = 0.14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Decision,
    Approval,
}

/// What the claw carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crate {
    /// "D5", or "Approve".
    pub tag: String,
    pub summary: String,
    pub kind: Kind,
}

impl Crate {
    pub fn decision(number: u32, answer: &str) -> Self {
        Self {
            tag: format!("D{number}"),
            summary: summary(answer, SUMMARY),
            kind: Kind::Decision,
        }
    }

    pub fn approval(cards: usize) -> Self {
        let s = if cards == 1 { "" } else { "s" };
        Self {
            tag: "Approve".to_owned(),
            summary: format!("{cards} stage card{s} created"),
            kind: Kind::Approval,
        }
    }

    fn arrived(&self) -> String {
        match self.kind {
            Kind::Decision => format!("Sent {} to mate", self.tag),
            Kind::Approval => "Plan approved · sent to mate".to_owned(),
        }
    }
}

/// An answer in one short line, without its details.
fn summary(raw: &str, most: usize) -> String {
    text::cap(&text::flatten(&parse_option(raw).title), most)
}

/// How high the crate is carried: clear of both ends, and not off the top.
fn carry_height(from: f32, to: f32) -> f32 {
    (from.min(to) - 46.0).max(54.0)
}

/// How far it leans while it runs `dx` points along, in degrees.
fn lean(dx: f32) -> f32 {
    if dx.abs() < 12.0 {
        0.0
    } else {
        (dx / 38.0).clamp(-10.0, 10.0)
    }
}

fn seconds(distance: f32) -> f64 {
    f64::from((0.18 + distance.abs() / 1900.0).min(0.50))
}

/// The legs of a flight, in order. Each is what is going on until the next one starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leg {
    Reaching,
    Grabbing,
    Rising,
    Crossing,
    Levelling,
    Lowering,
    Releasing,
    Leaving,
}

#[derive(Debug)]
struct Flight {
    load: Crate,
    leg: Leg,
    due: f64,
    /// The crate's middle, in the workbench. Apart, as each moves at its own pace.
    at: [f32; 2],
    to: [f32; 2],
    x: Live<[f32; 2]>,
    y: Live<[f32; 2]>,
    /// How far the claw hangs over the crate.
    reach: Live<[f32; 2]>,
    tilt: Live<f32>,
    paces: [Anim; 4],
    grip: Grip,
    is_held: bool,
    is_lifted: bool,
    /// How long it runs along, in seconds.
    along: f64,
}

/// How far over a crate at `y` the claw is out of sight.
fn raised(y: f32) -> f32 {
    y.max(0.0) + CLAW_GRIP + 24.0
}

fn tween(time: f64, easing: Easing) -> Anim {
    Curve::tween(time as f32, easing).into()
}

impl Flight {
    fn new(load: Crate, at: [f32; 2], to: [f32; 2], now: f64) -> Self {
        let down = seconds(raised(at[1]));
        let reach = Live::new([0.0, -raised(at[1])]);
        reach.set([0.0, 0.0]);
        let still = tween(0.2, Easing::EASE_OUT);
        Self {
            load,
            leg: Leg::Reaching,
            due: now + down,
            at,
            to,
            x: Live::new([at[0], 0.0]),
            y: Live::new([0.0, at[1]]),
            reach,
            tilt: Live::new(0.0),
            paces: [still, still, tween(down, Easing::EASE_OUT), still],
            grip: Grip::default(),
            is_held: false,
            is_lifted: false,
            along: 0.0,
        }
    }

    fn move_x(&mut self, x: f32, time: f64, easing: Easing) {
        self.at[0] = x;
        self.paces[0] = tween(time, easing);
        self.x.set([x, 0.0]);
    }

    fn move_y(&mut self, y: f32, time: f64, easing: Easing) {
        self.at[1] = y;
        self.paces[1] = tween(time, easing);
        self.y.set([0.0, y]);
    }

    fn lean(&mut self, degrees: f32, spring: Spring) {
        self.paces[3] = spring.into();
        self.tilt.set(degrees * PI / 180.0);
    }

    fn hold(&mut self, on: bool) {
        self.is_held = on;
        self.grip.hold(on);
    }

    /// The leg is over: starts the next one, and says how long it takes. `None` once the claw is gone.
    fn step(&mut self) -> Option<f64> {
        let (leg, time) = match self.leg {
            Leg::Reaching => {
                self.hold(true);
                (Leg::Grabbing, GRAB)
            }
            Leg::Grabbing => {
                let y = carry_height(self.at[1], self.to[1]);
                let up = seconds(self.at[1] - y);
                self.is_lifted = true;
                self.move_y(y, up, Easing::EASE_IN_OUT);
                (Leg::Rising, up * 0.8)
            }
            Leg::Rising => {
                let dx = self.to[0] - self.at[0];
                self.along = seconds(dx) + 0.08;
                self.move_x(self.to[0], self.along, Easing::EASE_IN_OUT);
                self.lean(lean(dx), Spring::from_response(0.34, 0.68));
                (Leg::Crossing, self.along * 0.6)
            }
            Leg::Crossing => {
                self.lean(0.0, Spring::from_response(0.52, 0.36));
                (Leg::Levelling, self.along * 0.42)
            }
            Leg::Levelling => {
                let y = self.to[1] + 18.0;
                let down = seconds(y - self.at[1]);
                self.is_lifted = false;
                self.move_y(y, down, Easing::EASE_IN_OUT);
                (Leg::Lowering, down)
            }
            Leg::Lowering => {
                self.hold(false);
                (Leg::Releasing, GRAB)
            }
            Leg::Releasing => {
                let up = seconds(self.at[1] + 60.0);
                self.paces[2] = tween(up, Easing::EASE_IN);
                self.reach.set([0.0, -raised(self.at[1]) - 16.0]);
                (Leg::Leaving, up)
            }
            Leg::Leaving => return None,
        };
        self.leg = leg;
        Some(time)
    }

    /// The crate is in the claw, rather than still on its way out or put down.
    const fn shows_crate(&self) -> bool {
        !matches!(self.leg, Leg::Reaching | Leg::Releasing | Leg::Leaving)
    }
}

/// The workbench's claw, and what the bay says of it.
#[derive(Debug)]
pub struct Claw {
    /// Where the workbench, the bay and the card with the question are, in the window. The view keeps them.
    pub bench: Live<Rect>,
    pub bay: Live<Rect>,
    pub card: Live<Rect>,
    /// The user asked for less motion.
    pub is_still: Cell<bool>,
    flight: Option<Flight>,
    /// How many crates arrived. Each one makes the bay spark.
    pub arrivals: u32,
    note: Option<(String, f64)>,
}

impl Default for Claw {
    fn default() -> Self {
        let nowhere = || Live::new([0.0; 4]);
        Self {
            bench: nowhere(),
            bay: nowhere(),
            card: nowhere(),
            is_still: Cell::new(false),
            flight: None,
            arrivals: 0,
            note: None,
        }
    }
}

/// The middle of a place that is drawn.
fn middle(of: &Live<Rect>) -> Option<[f32; 2]> {
    let [x, y, width, height] = of.get();
    (width > 0.0 && height > 0.0).then_some([x + width / 2.0, y + height / 2.0])
}

impl Claw {
    pub const fn is_delivering(&self) -> bool {
        self.flight.is_some()
    }

    /// "Catching D5…", "Sent D5 to mate".
    pub fn note(&self) -> Option<String> {
        match &self.flight {
            Some(flight) if flight.leg != Leg::Releasing && flight.leg != Leg::Leaving => {
                Some(format!("Catching {}…", flight.load.tag))
            }
            _ => self.note.as_ref().map(|(words, _)| words.clone()),
        }
    }

    /// Takes `load` to the bay from where the user pressed, in the window, else from the card. It is there at once when
    /// the user wants less motion, or when either end isn't on show.
    pub fn send(&mut self, load: Crate, pressed: Option<[f32; 2]>, now: f64) {
        let bench = self.bench.get();
        let inside = |[x, y]: [f32; 2]| [x - bench[0], y - bench[1]];
        let from = pressed.or_else(|| middle(&self.card)).map(inside);
        let to = middle(&self.bay).map(inside);
        self.note = None;
        match (from, to) {
            (Some(from), Some(to)) if !self.is_still.get() => {
                self.flight = Some(Flight::new(load, from, to, now));
            }
            _ => {
                self.flight = None;
                self.arrived(&load, now);
            }
        }
    }

    fn arrived(&mut self, load: &Crate, now: f64) {
        self.arrivals += 1;
        self.note = Some((load.arrived(), now + SAYS));
    }

    pub fn cancel(&mut self) {
        self.flight = None;
        self.note = None;
    }

    /// Moves on what is due. Whether anything changed.
    pub fn poll(&mut self, now: f64) -> bool {
        let mut is_changed = false;
        while let Some(flight) = self.flight.as_mut().filter(|flight| flight.due <= now) {
            is_changed = true;
            let was = flight.leg;
            // After the leg that was due, not after a late poll, so it keeps its pace.
            let next = flight.step().map(|time| flight.due + time);
            match next {
                Some(due) => flight.due = due,
                None => self.flight = None,
            }
            if was == Leg::Lowering
                && let Some(load) = self.flight.as_ref().map(|flight| flight.load.clone())
            {
                self.arrived(&load, now);
            }
        }
        if self.note.as_ref().is_some_and(|(_, until)| *until <= now) {
            self.note = None;
            is_changed = true;
        }
        is_changed
    }

    fn next_due(&self) -> Option<f64> {
        let flight = self.flight.as_ref().map(|flight| flight.due);
        let note = self.note.as_ref().map(|(_, until)| *until);
        flight.into_iter().chain(note).min_by(f64::total_cmp)
    }

    /// Asks to be polled when something is due.
    pub fn arm(&self, tx: &mut Tx) {
        if let Some(due) = self.next_due() {
            tx.wake_at(due);
        }
    }

    /// The rail along the top and the crate in the claw, over the whole workbench.
    pub fn view(&self, theme: &Theme) -> Option<El> {
        let flight = self.flight.as_ref()?;
        let accent = theme.p.accent;
        let shine = [
            (0.0, accent.faded(0.0)),
            (0.5, accent.faded(0.55)),
            (1.0, accent.faded(0.0)),
        ];
        let rail = el()
            .absolute(0.0, 0.0)
            .w_full()
            .h(2.5)
            .linear_gradient(std::f32::consts::FRAC_PI_2, shine);
        Some(
            el().key("claw")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .clip_soft(0.0)
                .inert()
                .a11y_hidden()
                .hover_passes_below()
                .wheel_passes_below()
                .child(rail)
                .child(flying(theme, flight)),
        )
    }
}

fn flying(theme: &Theme, flight: &Flight) -> El {
    let p = &theme.p;
    let load = &flight.load;
    let tone = match load.kind {
        Kind::Decision => Tone::amber(theme),
        Kind::Approval => Tone::green(theme),
    };
    let bold = theme.t.font_weight(TypeRole::Mono, BOLD);
    let strong = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let words = row()
        .size(WIDTH, HEIGHT)
        .center_y()
        .gap(6.0)
        .px(10.0)
        .child(
            el().px(5.0)
                .py(2.0)
                .shrink_by(0.0)
                .radius(radius::SM)
                .fill(tone.fill.faded(0.14))
                .child(theme.styled(&load.tag, bold, tone.ink)),
        )
        .child(
            theme
                .styled(&load.summary, strong, p.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        );
    let [x, y, reach, tilt] = flight.paces;
    let load = flight.shows_crate().then(|| {
        let (drop, blur, alpha) = if flight.is_lifted {
            (12.0, 36.0, 0.5)
        } else {
            (3.0, 12.0, 0.25)
        };
        let edge = (1.25, tone.fill);
        el().size(WIDTH, HEIGHT)
            .radius(radius::LG)
            .shadow(drop, blur, p.shadow(alpha))
            .child(dented([WIDTH, HEIGHT], flight.is_held, p.card, edge))
            .children(flight.is_held.then(|| dent_shade(theme, WIDTH)))
            .child(words)
    });
    let claw = carrying_claw(theme, WIDTH, &flight.grip, true);
    let hanging = el()
        .size(WIDTH, HEIGHT)
        .origin(0.5, -CLAW_PIVOT / HEIGHT)
        .live_rotation(flight.tilt.smooth_with(tilt))
        .children(load)
        .child(claw.live_offset(flight.reach.smooth_with(reach)));
    el().absolute(-WIDTH / 2.0, -HEIGHT / 2.0)
        .live_offset(flight.x.smooth_with(x))
        .transition(Transition::none())
        .child(el().live_offset(flight.y.smooth_with(y)).child(hanging))
}

/// `MissionWorkbenchTests.swift`: the claw's maths, and what the bay says.
#[cfg(test)]
mod tests {
    use super::*;

    fn claw() -> Claw {
        let claw = Claw::default();
        claw.bench.snap([100.0, 50.0, 900.0, 600.0]);
        claw.bay.snap([600.0, 60.0, 80.0, 20.0]);
        claw.card.snap([700.0, 200.0, 300.0, 200.0]);
        claw
    }

    fn decision() -> Crate {
        Crate::decision(5, "Contract-only seam (Recommended)")
    }

    #[test]
    fn a_crate_says_the_answer_in_a_few_words() {
        assert_eq!(decision().summary, "Contract-only seam");
        let long = "A very long custom answer that needs to stay compact on the flying crate";
        let long = summary(long, 24);
        assert_eq!(long, "A very long custom answ…");
        assert_eq!(Crate::approval(1).summary, "1 stage card created");
        assert_eq!(Crate::approval(4).summary, "4 stage cards created");
    }

    #[test]
    fn it_leans_the_same_both_ways_and_never_far() {
        assert_eq!((lean(0.0), lean(8.0)), (0.0, 0.0));
        assert!(lean(220.0) > 0.0);
        assert_eq!(lean(-220.0), -lean(220.0));
        assert_eq!((lean(5000.0), lean(-5000.0)), (10.0, -10.0));
        assert_eq!(carry_height(40.0, 30.0), 54.0);
        assert_eq!(carry_height(400.0, 180.0), 134.0);
        assert!(seconds(9000.0) <= 0.501 && seconds(0.0) >= 0.179);
    }

    #[test]
    fn with_less_motion_or_nowhere_to_go_the_answer_is_there_at_once() {
        let mut claw = claw();
        claw.is_still.set(true);
        claw.send(decision(), Some([680.0, 300.0]), 0.0);
        assert!(!claw.is_delivering());
        assert_eq!(claw.arrivals, 1);
        assert_eq!(claw.note().as_deref(), Some("Sent D5 to mate"));

        let mut unseen = Claw::default();
        unseen.send(Crate::approval(3), None, 0.0);
        assert!(!unseen.is_delivering());
        assert_eq!(unseen.arrivals, 1);
        let said = unseen.note();
        assert_eq!(said.as_deref(), Some("Plan approved · sent to mate"));
        unseen.cancel();
        assert_eq!(unseen.note(), None);
    }

    #[test]
    fn a_crate_is_carried_to_the_bay_and_the_note_goes_away() {
        let mut claw = claw();
        claw.send(decision(), None, 0.0);
        assert_eq!(claw.note().as_deref(), Some("Catching D5…"));
        let (mut now, mut arrived) = (0.0, None);
        while let Some(due) = claw.next_due() {
            now = due;
            assert!(claw.poll(now));
            if claw.arrivals == 1 && arrived.is_none() {
                arrived = Some(now);
                let flight = claw.flight.as_ref().unwrap();
                assert_eq!(flight.at, [540.0, 38.0]);
                assert_eq!(claw.note().as_deref(), Some("Sent D5 to mate"));
            }
        }
        let arrived = arrived.unwrap();
        assert!((1.0..3.0).contains(&arrived), "{arrived}");
        assert!(!claw.is_delivering());
        assert!((now - arrived - SAYS).abs() < 0.001);
        assert_eq!(claw.note(), None);
    }

    #[test]
    fn a_second_answer_takes_the_claw_over() {
        let mut claw = claw();
        claw.send(decision(), None, 0.0);
        claw.poll(0.3);
        claw.send(Crate::decision(6, "Both"), None, 0.4);
        assert_eq!(claw.note().as_deref(), Some("Catching D6…"));
        assert_eq!(claw.arrivals, 0);
    }
}
