//! Pixel comparison for goldens.

use std::fmt;

/// A decoded RGBA8 picture.
pub(super) struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// How far a snapshot may drift from its golden. Every golden uses the default, set here and nowhere else: when two
/// Macs disagree, fix what makes them differ rather than loosen this for one test. It absorbs antialiasing differences between GPUs, but
/// not a changed letter.
#[derive(Clone, Copy, Debug)]
pub struct Tolerance {
    /// A pixel counts as changed when any channel moves by more than this.
    pub channel: u8,
    /// How many pixels may change.
    pub pixels: usize,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self {
            channel: 24,
            pixels: 8,
        }
    }
}

/// How a snapshot differs from its golden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    Size {
        golden: (u32, u32),
        actual: (u32, u32),
    },
    Pixels {
        changed: usize,
        allowed: usize,
    },
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size { golden, actual } => {
                write!(
                    f,
                    "the size changed from {}x{} to {}x{}",
                    golden.0, golden.1, actual.0, actual.1
                )
            }
            Self::Pixels { changed, allowed } => {
                write!(f, "{changed} pixels changed ({allowed} allowed)")
            }
        }
    }
}

/// What differs beyond the tolerance, or `None` when the pictures match.
pub(super) fn compare(
    golden: &Picture,
    actual: &Picture,
    tolerance: Tolerance,
) -> Option<Difference> {
    let sizes = ((golden.width, golden.height), (actual.width, actual.height));
    if sizes.0 != sizes.1 {
        return Some(Difference::Size {
            golden: sizes.0,
            actual: sizes.1,
        });
    }
    let (golden, _) = golden.rgba.as_chunks::<4>();
    let (actual, _) = actual.rgba.as_chunks::<4>();
    let moved = |a: &[u8; 4], b: &[u8; 4]| {
        a.iter()
            .zip(b)
            .any(|(a, b)| a.abs_diff(*b) > tolerance.channel)
    };
    let changed = golden
        .iter()
        .zip(actual)
        .filter(|(a, b)| moved(a, b))
        .count();
    (changed > tolerance.pixels).then_some(Difference::Pixels {
        changed,
        allowed: tolerance.pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE: Tolerance = Tolerance {
        channel: 10,
        pixels: 1,
    };

    fn grey(width: u32, height: u32, value: u8) -> Picture {
        Picture {
            width,
            height,
            rgba: vec![value; (width * height * 4) as usize],
        }
    }

    #[test]
    fn small_channel_drift_and_a_few_changed_pixels_are_tolerated() {
        let golden = grey(4, 1, 100);
        assert_eq!(compare(&golden, &grey(4, 1, 110), TOLERANCE), None);

        let mut actual = grey(4, 1, 100);
        actual.rgba[0] = 111;
        assert_eq!(compare(&golden, &actual, TOLERANCE), None);
        actual.rgba[4] = 89;
        assert_eq!(
            compare(&golden, &actual, TOLERANCE),
            Some(Difference::Pixels {
                changed: 2,
                allowed: 1
            })
        );
    }

    #[test]
    fn a_different_size_never_matches() {
        let difference = compare(&grey(4, 1, 0), &grey(2, 2, 0), TOLERANCE);
        assert_eq!(
            difference,
            Some(Difference::Size {
                golden: (4, 1),
                actual: (2, 2)
            })
        );
    }
}
