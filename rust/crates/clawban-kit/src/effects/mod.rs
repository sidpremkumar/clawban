//! Moving things: the spinner, the comet round a working card, the pulse, the sweeping bands and the spark.
//!
//! Rune's renderer plays these loops itself, so a board full of working cards rebuilds no views. Whatever moves until
//! something else ends it does so at [`CALM`] frames a second. Where someone asked for less motion they hold still, except
//! the spinner and the bands, which would read as stuck.

mod native;
mod spark;

use std::f32::consts::{FRAC_PI_2, TAU};

use rune::{Color, Easing, El, LineCap, LoopSpec, Shadow, ShadowBeat, ShadowSequence, Shape, el};

use crate::theme::{Theme, ThemeColor};
use native::Loop;

pub(crate) use native::drawn_by_rune;
pub use native::with_native_loops;
pub use spark::{Line, SPARK_SECONDS, done_spark, spark_line, spark_scale};

/// How often a second what moves without an end is drawn: agents work for hours, and at a display's own 120 one small
/// spinner takes a fifth of a processor core. Nobody sees the difference on something this small. One loop without it is
/// enough to have the whole window drawn at the display's rate.
pub(crate) const CALM: f32 = 30.0;

/// Seconds for one turn of the spinner.
const TURN: f64 = 0.9;
/// Where its arc starts and ends as a turn begins, in turns clockwise from three o'clock.
const ARC: [f32; 2] = [0.12, 0.78];

/// A small turning arc: work is going on.
pub fn spinner(color: Color, size: f32, line: f32) -> El {
    let ink = color;
    if let Some(arc) = native::slot(Loop::Arc { ink, size, line }, [size, size]) {
        return el()
            .size(size, size)
            .shrink_by(0.0)
            .a11y_hidden()
            .child(arc);
    }
    el().size(size, size)
        .shrink_by(0.0)
        .shape_with(move |[w, h], _| {
            let radius = w.min(h) / 2.0;
            let at = |turn: f32| {
                let (y, x) = (turn * TAU).sin_cos();
                (w / 2.0 + radius * x, h / 2.0 + radius * y)
            };
            let ((x0, y0), (x1, y1)) = (at(ARC[0]), at(ARC[1]));
            let arc = format!("M{x0} {y0}A{radius} {radius} 0 1 1 {x1} {y1}");
            Shape::new().stroke_svg(&arc, line, LineCap::Round, color)
        })
        .looping(LoopSpec::rotation(TURN).essential(true).fps(CALM))
        .a11y_hidden()
}

/// How thick the comet round a working card is.
pub const COMET: f32 = 1.6;

/// Seconds for its way round.
const LAP: f64 = 2.4;
/// How strong the line it runs on is.
const TRACK: f64 = 0.28;

/// What the comet adds to the line under it, by how far round it is.
#[cfg(target_os = "macos")]
fn comet(color: ThemeColor) -> [(f32, Color); 5] {
    // Together with the line this is as strong as what Rune draws at once.
    let head = (0.9 - TRACK) / (1.0 - TRACK);
    [
        (0.0, color.faded(0.0)),
        (0.62, color.faded(0.0)),
        (0.9, color.color()),
        (0.95, ThemeColor::WHITE.faded(head)),
        (1.0, ThemeColor::WHITE.faded(0.0)),
    ]
}

/// A comet of light running round `face` while an agent works on it, `width` by `height` in all. `face` has to be
/// opaque, and is drawn [`COMET`](self) points inside that.
pub fn running_border(color: ThemeColor, radius: f32, [width, height]: [f32; 2], face: El) -> El {
    let face = face.radius((radius - COMET).max(0.0));
    let ink = color;
    if let Some(light) = native::slot(Loop::Comet { ink, radius }, [width, height]) {
        let line = el().w_full().h_full().padding(COMET).radius(radius);
        let line = line.fill(color.faded(TRACK)).child(face);
        return el().size(width, height).child(line).child(light);
    }
    let stops = [
        (0.0, color.faded(TRACK)),
        (0.62, color.faded(TRACK)),
        (0.9, color.color()),
        (0.95, ThemeColor::WHITE.faded(0.9)),
        (1.0, color.faded(TRACK)),
    ];
    let light = el()
        .padding(COMET)
        .radius(radius)
        .conic_gradient([0.5, 0.5], 0.0, stops)
        .looping(LoopSpec::conic_angle(LAP).fps(CALM))
        .child(face);
    // What loops can't also be moved, and a card with this border has to step aside for another.
    el().size(width, height).child(light)
}

/// How far a pulsing dot's ring grows, in points, and in how many seconds.
const PULSE: f32 = 4.2;
const BEAT: f64 = 1.2;
/// How strong the ring is at first.
#[cfg(target_os = "macos")]
const RING: f64 = 0.8 * 0.35;

/// A dot that pulses outwards. The ring is a shadow: Rune draws a scale that loops at the display's own rate, whatever
/// pace it is given.
pub fn pulse_dot(color: ThemeColor, size: f32) -> El {
    const BEATS: &[ShadowBeat] = &[
        ShadowBeat::new(0.0).alpha(0.8),
        ShadowBeat::new(BEAT)
            .spread(PULSE)
            .alpha(0.0)
            .easing(Easing::EASE_OUT),
    ];
    let ring = Shadow {
        x: 0.0,
        y: 0.0,
        blur: 0.0,
        spread: 0.0,
        color: color.faded(0.35),
        inset: false,
    };
    let dot = el().size(size, size).shrink_by(0.0).a11y_hidden();
    let dot = dot.radius(size / 2.0).fill(color.color());
    if let Some(ring) = native::slot(Loop::Ring { ink: color, size }, [size, size]) {
        return dot.child(ring);
    }
    dot.box_shadow(ring)
        .looping(LoopSpec::shadow(ShadowSequence::new(BEATS).repeating()).fps(CALM))
}

/// The arms of the claw on a card while its agent works, where macOS moves them.
pub(crate) fn claw_arms(ink: Color, size: f32) -> Option<El> {
    native::slot(Loop::Claw { ink, size }, [size, size])
}

/// A band of `color` sweeping across something `width` points wide.
struct Band {
    color: ThemeColor,
    peak: f64,
    /// The band's own width, as a part of the whole.
    part: f32,
    seconds: f64,
}

impl Band {
    fn build(self, width: f32) -> El {
        let band = self.part * width;
        let clear = self.color.faded(0.0);
        el().absolute(0.0, 0.0)
            .w(band)
            .h_full()
            .linear_gradient(
                FRAC_PI_2,
                [
                    (0.0, clear),
                    (0.5, self.color.faded(self.peak)),
                    (1.0, clear),
                ],
            )
            .looping(
                LoopSpec::slide(self.seconds, [-band, 0.0], [width, 0.0])
                    .easing(Easing::LINEAR)
                    .essential(true)
                    .fps(CALM),
            )
            .a11y_hidden()
            .hover_passes_below()
    }
}

/// Light sweeping across `content`, `width` points wide, while it loads or starts.
pub fn shimmer(theme: &Theme, width: f32, radius: f32, content: El) -> El {
    let band = Band {
        color: theme.p.ink(),
        peak: 0.09,
        part: 0.6,
        seconds: 1.4,
    };
    content
        .radius(radius)
        .clip_rounded(radius)
        .child(band.build(width))
}

/// A line that says something `width` points wide is syncing, without saying how far it is.
pub fn loading_bar(color: ThemeColor, width: f32) -> El {
    let band = Band {
        color,
        peak: 1.0,
        part: 0.35,
        seconds: 1.2,
    };
    el().w(width)
        .h(2.0)
        .clip_rounded(1.0)
        .child(band.build(width))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rune::{Cx, Env, Runtime};

    use super::*;
    use crate::board::agent_claw;
    use crate::theme::Palette;
    use crate::tokens::Tokens;

    /// What moves while an agent works or waits must not have the window drawn at the display's own rate.
    #[test]
    fn what_moves_for_hours_is_drawn_calmly() {
        type Effect = fn(Palette) -> El;
        let all: [Effect; 6] = [
            |p| spinner(p.text.color(), 10.0, 1.5),
            |p| {
                running_border(
                    p.working(),
                    8.0,
                    [80.0, 40.0],
                    el().w_full().h_full().fill(p.card.color()),
                )
            },
            |p| pulse_dot(p.amber, 6.0),
            |p| loading_bar(p.blue, 80.0),
            |p| {
                shimmer(
                    &Theme::new(p, Tokens::MAC),
                    80.0,
                    8.0,
                    el().size(80.0, 40.0),
                )
            },
            |p| agent_claw(p.working(), 12.0, true),
        ];
        let view = |effect: &Effect, _: &mut Cx<Effect>| el().child(effect(Palette::CLASSIC));
        for (n, effect) in all.into_iter().enumerate() {
            let mut rt = Runtime::new(effect, view, (200.0, 100.0), Env::new(true, 1.0));
            for _ in 0..6 {
                rt.frame(0.5);
            }
            // What has no pace asks for each next frame.
            assert!((0..12).all(|_| !rt.frame(1.0 / 240.0)), "{n}");
            assert!(rt.next_wake() > Some(Duration::from_millis(25)), "{n}");
        }
    }
}
