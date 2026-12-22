//! Moving things: the spinner, the comet round a working card, the pulse, the sweeping bands and the spark.
//!
//! Rune's renderer plays these loops itself, so a board full of working cards rebuilds no views. What may move for hours
//! does so at [`CALM`] frames a second. Where someone asked
//! for less motion they hold still, except the spinner and the bands, which would read as stuck.

mod spark;

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::LazyLock;

use rune::{Beat, Color, Easing, El, LineCap, LoopSpec, Sequence, Shape, el};

use crate::theme::{Theme, ThemeColor};

pub use spark::{Line, SPARK_SECONDS, done_spark, spark_line, spark_scale};

/// How often a second what moves for minutes on end is drawn: agents work for hours, and at a display's own 120 one small
/// spinner takes a fifth of a processor core. Nobody sees the difference on something this small.
const CALM: f32 = 30.0;

/// A small turning arc: work is going on.
pub fn spinner(color: Color, size: f32, line: f32) -> El {
    el().size(size, size)
        .shrink_by(0.0)
        .shape_with(move |[w, h], _| {
            let radius = w.min(h) / 2.0;
            let at = |turn: f32| {
                let (y, x) = (turn * TAU).sin_cos();
                (w / 2.0 + radius * x, h / 2.0 + radius * y)
            };
            let ((x0, y0), (x1, y1)) = (at(0.12), at(0.78));
            let arc = format!("M{x0} {y0}A{radius} {radius} 0 1 1 {x1} {y1}");
            Shape::new().stroke_svg(&arc, line, LineCap::Round, color)
        })
        .looping(LoopSpec::rotation(0.9).essential(true).fps(CALM))
        .a11y_hidden()
}

/// How thick the comet round a working card is.
const COMET: f32 = 1.6;

/// A comet of light running round `face` while an agent works on it. `face` has to be opaque, and is drawn
/// [`COMET`](self) points inside the edge this returns.
pub fn running_border(color: ThemeColor, radius: f32, face: El) -> El {
    let stops = [
        (0.0, color.faded(0.28)),
        (0.62, color.faded(0.28)),
        (0.9, color.color()),
        (0.95, ThemeColor::WHITE.faded(0.9)),
        (1.0, color.faded(0.28)),
    ];
    let light = el()
        .padding(COMET)
        .radius(radius)
        .conic_gradient([0.5, 0.5], 0.0, stops)
        .looping(LoopSpec::conic_angle(2.4).fps(CALM))
        .child(face.radius((radius - COMET).max(0.0)));
    // What loops can't also be moved, and a card with this border has to step aside for another.
    el().child(light)
}

/// A dot that pulses outwards.
pub fn pulse_dot(color: ThemeColor, size: f32) -> El {
    static RING: LazyLock<Vec<Beat>> = LazyLock::new(|| {
        vec![
            Beat::new(0.0).opacity(0.8),
            Beat::new(1.2)
                .opacity(0.0)
                .scale(2.4)
                .easing(Easing::EASE_OUT),
        ]
    });
    let circle = |fill: Color| el().size(size, size).radius(size / 2.0).fill(fill);
    el().size(size, size)
        .shrink_by(0.0)
        .a11y_hidden()
        .child(
            circle(color.faded(0.35))
                .absolute(0.0, 0.0)
                .looping(LoopSpec::sequence(Sequence::new(&RING).repeating()).fps(CALM)),
        )
        .child(circle(color.color()).absolute(0.0, 0.0))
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
                    .essential(true),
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
    use crate::theme::Palette;

    /// What moves while an agent works or waits must not have the window drawn at the display's own rate.
    #[test]
    fn what_moves_for_hours_is_drawn_calmly() {
        type Effect = fn(Palette) -> El;
        let all: [Effect; 3] = [
            |p| spinner(p.text.color(), 10.0, 1.5),
            |p| running_border(p.working(), 8.0, el().size(80.0, 40.0).fill(p.card.color())),
            |p| pulse_dot(p.amber, 6.0),
        ];
        let view = |effect: &Effect, _: &mut Cx<Effect>| el().child(effect(Palette::CLASSIC));
        for (n, effect) in all.into_iter().enumerate() {
            let mut rt = Runtime::new(effect, view, (200.0, 100.0), Env::new(true, 1.0));
            let pauses = (0..24).map(|_| {
                rt.frame(1.0 / 240.0);
                rt.next_wake()
            });
            let longest = pauses.max().flatten();
            assert!(
                longest > Some(Duration::from_millis(25)),
                "{n}: {longest:?}"
            );
        }
    }
}
