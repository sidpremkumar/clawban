//! A card's outline while the claw holds it: its top edge is pushed in under each finger.

use rune::{Color, El, Shape, Spring, el};

use super::claw::finger_offset;
use crate::theme::ThemeColor;

pub(crate) const DEPTH: f32 = 8.0;
/// How wide each dent spreads: a bell curve's sigma.
const SPREAD: f32 = 4.8;
const RADIUS: f32 = 9.0;
/// The outline follows the claw's fingers.
const GRAB: Spring = super::claw::GRAB;

/// How far the edge is pushed in, `x` from the card's middle. `grip` is 0 let go and 1 held.
pub(crate) fn dent(x: f32, grip: f32) -> f32 {
    let bell = |d: f32| (-d * d / (2.0 * SPREAD * SPREAD)).exp();
    let finger = finger_offset();
    DEPTH * grip.max(0.0) * (bell(x - finger) + bell(x + finger))
}

/// The dented part of the top edge of something `width` wide, left to right.
pub(crate) fn edge(width: f32, grip: f32) -> Vec<[f32; 2]> {
    const STEPS: u8 = 48;
    let middle = width / 2.0;
    let reach = (finger_offset() + SPREAD * 4.0).min((middle - RADIUS).max(0.0));
    (0..=STEPS)
        .map(|step| {
            let x = reach * (f32::from(step) / f32::from(STEPS) * 2.0 - 1.0);
            [middle + x, dent(x, grip)]
        })
        .collect()
}

/// The whole outline, `inset` points inside the card's edge.
fn outline([width, height]: [f32; 2], grip: f32, inset: f32) -> Vec<[f32; 2]> {
    let mut points: Vec<[f32; 2]> = edge(width, grip)
        .into_iter()
        .map(|[x, y]| [x, y + inset])
        .collect();
    let r = (RADIUS - inset).min(width.min(height) / 2.0);
    let (left, top, right, bottom) = (inset, inset, width - inset, height - inset);
    let corners = [
        ([right - r, top + r], -1.0),
        ([right - r, bottom - r], 0.0),
        ([left + r, bottom - r], 1.0),
        ([left + r, top + r], 2.0),
    ];
    for ([x, y], quarter) in corners {
        points.extend((0..=8_u8).map(|step| {
            let turn = (quarter + f32::from(step) / 8.0) * std::f32::consts::FRAC_PI_2;
            [x + r * turn.cos(), y + r * turn.sin()]
        }));
    }
    points
}

/// The surface of a carried card: what is behind its text.
pub(crate) fn surface(
    size: [f32; 2],
    held: bool,
    fill: ThemeColor,
    (line, border): (f32, ThemeColor),
) -> El {
    let (fill, border) = (fill.color(), border.color());
    let goal = if held { 1.0 } else { 0.0 };
    el().absolute(0.0, 0.0)
        .size(size[0], size[1])
        .a11y_hidden()
        .shape_between_morph(
            [],
            goal,
            GRAB,
            |from: &f32, to, t| from + (to - from) * t,
            move |_: Option<[[f32; 4]; 0]>, grip, shape: Shape| {
                let grip = grip.copied().unwrap_or(goal);
                draw(shape, size, grip, fill, (line, border))
            },
        )
}

/// The same at one moment: `grip` is 0 let go and 1 held.
pub(crate) fn pressed(
    size: [f32; 2],
    grip: f32,
    fill: ThemeColor,
    (line, border): (f32, ThemeColor),
) -> El {
    let (fill, border) = (fill.color(), border.color());
    el().absolute(0.0, 0.0)
        .size(size[0], size[1])
        .shape_with(move |size, _| draw(Shape::new(), size, grip, fill, (line, border)))
}

fn draw(
    shape: Shape,
    size: [f32; 2],
    grip: f32,
    fill: Color,
    (line, border): (f32, Color),
) -> Shape {
    let mut rim = outline(size, grip, line / 2.0);
    rim.extend(rim.first().copied());
    shape
        .fill(outline(size, grip, 0.0), fill)
        .stroke(rim, line, border)
}

/// `ClawTests.swift`: the dents.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dents_sit_under_the_fingers() {
        let finger = finger_offset();
        assert!((dent(finger, 1.0) - DEPTH).abs() < 0.1);
        assert!((dent(-finger, 1.0) - DEPTH).abs() < 0.1);
        assert!(dent(0.0, 1.0) < DEPTH / 3.0);
        assert_eq!(dent(finger, 0.0), 0.0);
    }

    #[test]
    fn only_the_top_edge_gives_way() {
        let size = [276.0, 70.0];
        let bounds = |points: &[[f32; 2]], axis: usize| {
            points
                .iter()
                .map(|point| point[axis])
                .fold((f32::MAX, f32::MIN), |(low, high), v| {
                    (low.min(v), high.max(v))
                })
        };
        let held = outline(size, 1.0, 0.0);
        let near =
            |(low, high): (f32, f32), end: f32| low.abs() < 0.01 && (high - end).abs() < 0.01;
        assert!(near(bounds(&held, 0), 276.0) && near(bounds(&held, 1), 70.0));
        // Away from the fingers the edge is where it was; under them it is pushed past 4 points.
        let at = |x: f32| {
            let dented = edge(size[0], 1.0);
            let nearest = dented
                .iter()
                .min_by(|a, b| (a[0] - x).abs().total_cmp(&(b[0] - x).abs()));
            nearest.map(|point| point[1]).unwrap()
        };
        assert!(at(138.0 + finger_offset()) > 4.0);
        assert!(at(60.0) < 0.1);
    }
}
