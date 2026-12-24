//! The claw from the app icon, as one flat mark. It means "something has hold of this card": the user, while they drag
//! it, or an agent, while it works. Keep it to that; it isn't decoration.

use std::sync::LazyLock;

use rune::{Beat, Color, Easing, El, Live, LoopSpec, Sequence, Shape, Spring, el};

use super::dent;
use crate::effects::{CALM, claw_arms};
use crate::theme::{Theme, ThemeColor};

/// The mark's lines are laid out in a box this size, y down.
pub const BOX: f32 = 24.0;
/// How thick the arms are, in box units.
pub const LINE: f32 = 2.6;
/// How far an arm turns about its shoulder when the claw opens wide.
const SPREAD: f32 = 0.42;
/// An arm from its shoulder to its elbow and tip, for the right one.
const ARM: [[f32; 2]; 3] = [[0.0, 0.0], [4.2, 4.6], [0.6, 12.0]];
/// The left and the right arm's shoulders are this far from the middle, and this far down.
const SHOULDER: [f32; 2] = [3.0, 9.0];
pub(crate) const SIDES: [f32; 2] = [-1.0, 1.0];

/// How open the claw stays around a card: the card keeps the fingers from closing.
pub const HOLDING: f32 = 0.35;
/// The carrying claw's size, and how far it reaches over the card's edge.
const SIZE: f32 = 46.0;
pub const GRIP: f32 = 14.0;
const CABLE: f32 = 34.0;
const CABLE_WIDTH: f32 = SIZE / BOX * 2.2;
/// The top of the cable is this far over the card's top edge: what the card swings from.
pub const PIVOT_ABOVE: f32 = SIZE + CABLE - GRIP;

/// SwiftUI's spring for the claw closing on a card, and opening.
pub(crate) const GRAB: Spring = Spring::from_response(0.28, 0.62);

/// How long the claw on a card takes to open and close once.
pub(crate) const GRAB_SECONDS: f64 = 1.5;

pub(crate) fn angle(side: f32, open: f32) -> f32 {
    -side * open * SPREAD
}

/// Both arms at `open` (0 closed on something, 1 wide open), left then right: shoulder, elbow, tip.
pub fn arms(open: f32) -> [[[f32; 2]; 3]; 2] {
    SIDES.map(|side| {
        let (sin, cos) = angle(side, open).sin_cos();
        let shoulder = [BOX / 2.0 + side * SHOULDER[0], SHOULDER[1]];
        ARM.map(|[x, y]| {
            let x = side * x;
            [
                shoulder[0] + x * cos - y * sin,
                shoulder[1] + x * sin + y * cos,
            ]
        })
    })
}

/// One closed arm in the mark's box, from its shoulder to its tip, and the shoulder it turns about.
pub(crate) fn closed_arm(side: f32) -> ([[f32; 2]; 3], [f32; 2]) {
    let shoulder = [BOX / 2.0 + side * SHOULDER[0], SHOULDER[1]];
    let line = ARM.map(|[x, y]| [shoulder[0] + side * x, shoulder[1] + y]);
    (line, shoulder)
}

/// Where the fingers press, left and right of the card's middle.
pub fn finger_offset() -> f32 {
    (arms(HOLDING)[1][2][0] - BOX / 2.0) * SIZE / BOX
}

/// The cable's end and the head the arms hang from.
fn head(size: f32, color: Color) -> El {
    el().absolute(0.0, 0.0)
        .size(size, size)
        .shape_with(move |[w, _], _| {
            let u = w / BOX;
            let [x0, x1, y0, y1, r] = [7.5, 16.5, 3.0, 9.4, 2.6].map(|v| v * u);
            let cable = [
                [10.9 * u, 0.0],
                [13.1 * u, 0.0],
                [13.1 * u, 4.0 * u],
                [10.9 * u, 4.0 * u],
            ];
            Shape::new().fill(cable, color).fill_svg(
                &format!(
                    "M{} {y0}H{}A{r} {r} 0 0 1 {x1} {}V{}A{r} {r} 0 0 1 {} {y1}H{}A{r} {r} 0 0 1 {x0} {}V{}A{r} {r} 0 0 1 {} {y0}z",
                    x0 + r, x1 - r, y0 + r, y1 - r, x1 - r, x0 + r, y1 - r, y0 + r, x0 + r
                ),
                color,
            )
        })
}

/// One closed arm, which turns about its shoulder.
fn arm(size: f32, side: f32, color: Color) -> El {
    let (line, shoulder) = closed_arm(side);
    el().absolute(0.0, 0.0)
        .size(size, size)
        .origin(shoulder[0] / BOX, shoulder[1] / BOX)
        .shape_with(move |[w, _], _| {
            let u = w / BOX;
            let line = line.map(|[x, y]| [x * u, y * u]);
            Shape::new().stroke(line, LINE * u, color)
        })
}

/// The small claw on a card an agent has. It opens and closes while the agent works, and just holds on while it waits
/// for something in the background.
pub fn agent_claw(color: ThemeColor, size: f32, working: bool) -> El {
    static GRABS: LazyLock<[Vec<Beat>; 2]> = LazyLock::new(|| {
        SIDES.map(|side| {
            [(0.0, 0.0), (GRAB_SECONDS / 2.0, 1.0), (GRAB_SECONDS, 0.0)]
                .map(|(at, open)| {
                    Beat::new(at)
                        .rotate(angle(side, open))
                        .easing(Easing::EASE_IN_OUT)
                })
                .to_vec()
        })
    });
    let ink = color.color();
    let claw = el().size(size, size).shrink_by(0.0).a11y_hidden();
    if let Some(arms) = working.then(|| claw_arms(ink, size)).flatten() {
        return claw.child(head(size, ink)).child(arms);
    }
    let arms = SIDES.iter().zip(GRABS.iter()).map(|(side, beats)| {
        let arm = arm(size, *side, ink);
        if working {
            arm.looping(LoopSpec::sequence(Sequence::new(beats).repeating()).fps(CALM))
        } else {
            arm
        }
    });
    claw.children(arms).child(head(size, ink))
}

/// How open a carrying claw is, as live values its arms follow.
#[derive(Clone, Debug)]
pub struct Grip([Live<f32>; 2]);

impl Default for Grip {
    fn default() -> Self {
        Self(SIDES.map(|side| Live::new(angle(side, 1.0))))
    }
}

impl Grip {
    /// Closes on the card, or lets go.
    pub fn hold(&self, on: bool) {
        for (live, side) in self.0.iter().zip(SIDES) {
            live.set(angle(side, if on { HOLDING } else { 1.0 }));
        }
    }

    pub fn snap(&self, on: bool) {
        for (live, side) in self.0.iter().zip(SIDES) {
            live.snap(angle(side, if on { HOLDING } else { 1.0 }));
        }
    }
}

/// The big claw with its cable, for the top edge of a card `width` points wide. `hoisted`: the app works it, so its
/// cable runs up past the top of the board; in a hand it fades out.
pub fn carrying_claw(theme: &Theme, width: f32, grip: &Grip, hoisted: bool) -> El {
    let ink = theme.p.accent.color();
    let arms = SIDES
        .iter()
        .zip(&grip.0)
        .map(|(side, live)| arm(SIZE, *side, ink).live_rotation(live.smooth(GRAB)));
    hanging(theme, width, arms, hoisted)
}

/// The cable with the head and these arms at its end.
fn hanging(theme: &Theme, width: f32, arms: impl Iterator<Item = El>, hoisted: bool) -> El {
    /// Longer than any board is high.
    const HOIST: f32 = 3000.0;
    let accent = theme.p.accent;
    let ink = accent.color();
    let (cable, length) = if hoisted {
        (el().fill(ink), CABLE + HOIST)
    } else {
        let fade = [(0.0, accent.faded(0.0)), (1.0, ink)];
        (el().linear_gradient(std::f32::consts::PI, fade), CABLE)
    };
    let left = width / 2.0;
    el().absolute(0.0, -PIVOT_ABOVE)
        .size(width, PIVOT_ABOVE + GRIP)
        .a11y_hidden()
        .hover_passes_below()
        .child(
            cable
                .absolute(left - CABLE_WIDTH / 2.0, CABLE - length)
                .size(CABLE_WIDTH, length),
        )
        .child(
            el().absolute(left - SIZE / 2.0, CABLE)
                .size(SIZE, SIZE)
                .children(arms)
                .child(head(SIZE, ink)),
        )
}

/// A card and the claw that comes for it, at one moment of a drawing that moves them itself. `grip` goes from 0, wide
/// open, to 1, holding the card. The claw hangs `above` points over where it holds the card; `None` leaves it out.
pub fn card_in_claw(
    theme: &Theme,
    size: [f32; 2],
    grip: f32,
    above: Option<f32>,
    content: impl IntoIterator<Item = El>,
) -> El {
    let p = &theme.p;
    let claw = above.map(|above| {
        let open = 1.0 - grip * (1.0 - HOLDING);
        let ink = p.accent.color();
        let arms = SIDES.map(|side| arm(SIZE, side, ink).rotate(angle(side, open)));
        hanging(theme, size[0], arms.into_iter(), true).offset(0.0, -above)
    });
    el().size(size[0], size[1])
        .child(dent::pressed(size, grip, p.card, (1.0, p.card_border)))
        .children(content)
        .children(claw)
}

/// The shade on a held card where the fingers press it in. Goes behind the card's text.
pub fn dent_shade(theme: &Theme, width: f32) -> El {
    const WIDTH: f32 = 76.0;
    let shade = theme.p.shadow(0.6);
    el().absolute((width - WIDTH) / 2.0, 0.0)
        .size(WIDTH, 28.0)
        .a11y_hidden()
        .mask_linear(
            std::f32::consts::FRAC_PI_2,
            [(0.0, 0.0), (0.3, 1.0), (0.7, 1.0), (1.0, 0.0)],
        )
        .child(
            el().size(WIDTH, 28.0)
                .blur(3.0)
                .shape_with(move |[w, _], _| {
                    // Under the edge, not on it, so nothing darkens the air inside the dents.
                    let line: Vec<[f32; 2]> = dent::edge(w, 1.0)
                        .into_iter()
                        .map(|[x, y]| [x, y + 5.0])
                        .collect();
                    Shape::new().stroke(line, 5.0, shade)
                }),
        )
}

/// `ClawTests.swift`: the mark's geometry.
#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime};

    use super::*;
    use crate::theme::Palette;
    use crate::tokens::Tokens;

    #[test]
    fn arms_open_outward_and_stay_in_the_box() {
        let (closed, open) = (arms(0.0), arms(1.0));
        let gap = |arms: [[[f32; 2]; 3]; 2]| arms[1][2][0] - arms[0][2][0];
        assert!(gap(closed) > 0.0);
        assert!(gap(open) > gap(closed) + 4.0);
        let inside = LINE / 2.0..=BOX - LINE / 2.0;
        for [x, y] in closed.into_iter().chain(open).flatten() {
            assert!(inside.contains(&x) && inside.contains(&y), "{x}, {y}");
        }
    }

    #[test]
    fn the_card_swings_from_the_top_of_the_cable() {
        assert_eq!(PIVOT_ABOVE, 66.0);
        assert!(finger_offset() > 5.0 && finger_offset() < SIZE / 2.0);
    }

    /// Around something other than a card, as the mission workbench builds it.
    fn carried((theme, grip): &(Theme, Grip), _: &mut Cx<(Theme, Grip)>) -> El {
        let size = [210.0, 42.0];
        let edge = (1.0, theme.p.accent);
        let held = crate::board::dented(size, true, theme.p.card, edge);
        let shade = crate::board::dent_shade(theme, size[0]);
        let claw = crate::board::carrying_claw(theme, size[0], grip, true).key("claw");
        el().size(300.0, 200.0).child(
            el().key("crate")
                .absolute(45.0, 120.0)
                .size(size[0], size[1])
                .children([held, shade, claw]),
        )
    }

    #[test]
    fn it_carries_what_an_app_puts_in_it() {
        let state = (Theme::new(Palette::CLASSIC, Tokens::MAC), Grip::default());
        let mut rt = Runtime::new(state, carried, (300.0, 200.0), Env::new(true, 1.0));
        rt.frame(1.0 / 60.0);
        let elements = rt.elements();
        let rect = |key| {
            let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
            found.unwrap().rect
        };
        let ([x, y, width, _], hold) = (rect("claw"), rect("crate"));
        assert_eq!([x, width], [hold[0], hold[2]]);
        assert_eq!(y, hold[1] - PIVOT_ABOVE);
    }

    struct Moment {
        theme: Theme,
        grip: f32,
        above: Option<f32>,
    }

    /// Where the card in a claw is, and the claw over it, by the size of its box.
    fn drawn(grip: f32, above: Option<f32>) -> ([f32; 4], Vec<[f32; 4]>) {
        let view = |app: &Moment, _: &mut Cx<Moment>| {
            let words = el().key("words").size(40.0, 10.0);
            let card = card_in_claw(&app.theme, [220.0, 60.0], app.grip, app.above, [words]);
            el().size(400.0, 400.0)
                .child(card.key("card").absolute(50.0, 200.0))
        };
        let theme = Theme::new(Palette::CLASSIC, Tokens::MAC);
        let app = Moment { theme, grip, above };
        let mut rt = Runtime::new(app, view, (400.0, 400.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let all = rt.elements();
        let of = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
        assert_eq!(of("words").rect[..2], of("card").rect[..2], "what is on it");
        let rects = all.iter().map(|e| e.rect);
        let claws = rects.filter(|[_, _, w, h]| *w == SIZE && *h == SIZE);
        (of("card").rect, claws.collect())
    }

    #[test]
    fn a_card_keeps_its_place_whatever_the_claw_over_it_does() {
        let (alone, none) = drawn(0.0, None);
        assert_eq!(alone, [50.0, 200.0, 220.0, 60.0]);
        assert!(none.is_empty(), "no claw: {none:?}");
        let (held, near) = drawn(1.0, Some(0.0));
        let (waiting, far) = drawn(0.0, Some(80.0));
        assert_eq!((held, waiting), (alone, alone));
        assert!(!near.is_empty() && near.len() == far.len());
        for (near, far) in near.iter().zip(&far) {
            assert!((near[1] - far[1] - 80.0).abs() < 0.5, "{near:?} {far:?}");
        }
    }
}
