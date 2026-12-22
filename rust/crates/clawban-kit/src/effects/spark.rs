//! The three little lines a Done column's block throws each time a card comes to rest there.

use std::f32::consts::PI;
use std::sync::LazyLock;

use rune::{Beat, Easing, El, Sequence, el};

use crate::theme::Theme;

pub const SPARK_SECONDS: f32 = 0.7;
/// The longest a line gets.
const LONGEST: f32 = 5.0;

/// One of the three lines, some time after the card came to rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub length: f32,
    /// From the block's middle.
    pub distance: f32,
    pub opacity: f32,
}

/// The block's size `t` seconds in: up, a little under, and back to 1.
pub fn spark_scale(t: f32) -> f32 {
    if t <= 0.0 || t >= SPARK_SECONDS {
        return 1.0;
    }
    1.0 + 0.95 * (-7.0 * t).exp() * (15.0 * t).sin() * (1.0 - t / SPARK_SECONDS)
}

/// The middle line (1) goes first, the outer two (0 and 2) just after it. `None` before and after.
pub fn spark_line(index: usize, t: f32) -> Option<Line> {
    let p = (t - if index == 1 { 0.06 } else { 0.09 }) / 0.5;
    (p > 0.0 && p < 1.0).then(|| Line {
        length: LONGEST * (PI * p).sin(),
        distance: 9.0 + 6.5 * (1.0 - (1.0 - p).powi(3)),
        opacity: 1.0 - p.powi(4),
    })
}

fn beats(pose: impl Fn(Beat, f32) -> Beat) -> Vec<Beat> {
    const STEPS: u8 = 42;
    (0..=STEPS)
        .map(|step| {
            let t = SPARK_SECONDS * f32::from(step) / f32::from(STEPS);
            pose(Beat::new(f64::from(t)).easing(Easing::LINEAR), t)
        })
        .collect()
}

/// A Done column's `block`, which pops and sparks once for each card that arrives. Start `arrivals` at 0 whenever the
/// board opens; nothing is thrown for 0. Rune holds it still when someone asked for less motion.
pub fn done_spark(theme: &Theme, block: El, arrivals: u32) -> El {
    static POP: LazyLock<Vec<Beat>> = LazyLock::new(|| beats(|beat, t| beat.scale(spark_scale(t))));
    static LINES: LazyLock<[Vec<Beat>; 3]> = LazyLock::new(|| {
        std::array::from_fn(|index| {
            beats(|beat, t| match spark_line(index, t) {
                Some(line) => beat
                    .opacity(line.opacity)
                    .scale(line.length / LONGEST)
                    .translate(0.0, -line.distance),
                None => beat.opacity(0.0),
            })
        })
    });
    if arrivals == 0 {
        return el().child(block);
    }
    let spark = theme.p.spark().color();
    let lines = LINES.iter().zip([-1.0_f32, 0.0, 1.0]).map(|(beats, side)| {
        el().size(0.0, 0.0)
            .absolute_frac(0.5, 0.5)
            .rotate((side * 38.0).to_radians())
            .child(
                el().size(2.0, LONGEST)
                    .radius(1.0)
                    .fill(spark)
                    .absolute(-1.0, -LONGEST / 2.0)
                    .sequence(Sequence::new(beats)),
            )
    });
    el().key(format!("spark-{arrivals}"))
        .child(block.sequence(Sequence::new(&POP)))
        .children(lines.map(|line| line.a11y_hidden().hover_passes_below()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spark_starts_and_ends_at_rest() {
        assert_eq!((spark_scale(0.0), spark_scale(SPARK_SECONDS)), (1.0, 1.0));
        assert!((0..3).all(|i| spark_line(i, 0.0).is_none()));
        assert!((0..3).all(|i| spark_line(i, SPARK_SECONDS).is_none()));
    }

    #[test]
    fn the_block_pops_up_then_dips() {
        assert!(spark_scale(0.08) > 1.3);
        assert!(spark_scale(0.28) < 1.0);
    }

    #[test]
    fn the_middle_line_goes_first_and_flies_outwards() {
        assert!(spark_line(1, 0.08).is_some() && spark_line(0, 0.08).is_none());
        let (early, late) = (spark_line(1, 0.1).unwrap(), spark_line(1, 0.5).unwrap());
        assert!(late.distance > early.distance && late.opacity < early.opacity);
    }
}
