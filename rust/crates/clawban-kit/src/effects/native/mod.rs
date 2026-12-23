//! What moves for hours, turned by macOS instead of by drawing the window again.
//!
//! Rune draws the whole window for each step of one small loop, which costs a tenth of a processor core for as long as an
//! agent works (`docs/perf-spinner.md` has the figures). Here each loop is a Core Animation layer in a slot Rune lays out,
//! clips and cuts popovers out of, and the app sleeps while it turns.
//!
//! A window asks for it with [`with_native_loops`]. Everywhere else (pictures, tests, the iPhone, a card that hangs
//! tilted from the claw) the caller's own Rune drawing is used, which looks the same.

#[cfg(target_os = "macos")]
mod layers;
#[cfg(all(test, target_os = "macos"))]
mod tests;

use std::cell::Cell;

use rune::{Color, Cx, El, NativeView, Provided, el, provided};

use super::PULSE;
use crate::theme::ThemeColor;

/// Which loops a window hands over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Every,
    /// Someone asked for less motion: only what would read as stuck still turns, and Rune holds the rest still for free.
    Essential,
}

/// Something that moves without an end, by what it looks like. Sizes are in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Loop {
    /// An arc turning in a circle this big, drawn with a line this thick.
    Arc { ink: Color, size: f32, line: f32 },
    /// The light that runs round a card with these corners. The still line under it is Rune's.
    Comet { ink: ThemeColor, radius: f32 },
    /// The ring that grows out of a dot this big. The dot is Rune's.
    Ring { ink: ThemeColor, size: f32 },
    /// The arms of a claw this big. What they hang from is Rune's.
    Claw { ink: Color, size: f32 },
}

impl Loop {
    const fn is_essential(self) -> bool {
        matches!(self, Self::Arc { .. })
    }

    /// How far it reaches over the edges of the box it is drawn for. Whole points, so both land on the same pixels.
    fn room(self) -> f32 {
        match self {
            Self::Arc { line, .. } => (line / 2.0).ceil(),
            Self::Ring { .. } => PULSE.ceil(),
            // Both stay inside.
            Self::Comet { .. } | Self::Claw { .. } => 0.0,
        }
    }
}

thread_local! {
    /// Kept for as long as the app runs: a new one has every memo under it built again.
    static REACHES: [Provided<Reach>; 2] = [Provided::new(Reach::Every), Provided::new(Reach::Essential)];
    static BY_RUNE: Cell<bool> = const { Cell::new(false) };
}

/// Builds a window's view, with macOS turning what moves for hours in it.
///
/// `is_wanted` has to be false while something modal is open, since Rune hides every native view behind it, and where the
/// view isn't shown in a window at all.
pub fn with_native_loops<S>(
    cx: &mut Cx<S>,
    is_wanted: bool,
    build: impl FnOnce(&mut Cx<S>) -> El,
) -> El {
    if !is_wanted || !cfg!(target_os = "macos") {
        return build(cx);
    }
    let reach = REACHES.with(|[every, essential]| {
        if cx.is_reduced_motion() {
            essential.clone()
        } else {
            every.clone()
        }
    });
    cx.provide(&reach, build)
}

/// Builds something whose loops Rune has to draw itself, because it is turned or scaled as a whole.
pub(crate) fn drawn_by_rune<T>(build: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            BY_RUNE.set(self.0);
        }
    }
    let _back = Back(BY_RUNE.replace(true));
    build()
}

/// The slot `what` turns in, over a box of this size, or `None` where Rune has to draw it.
pub(super) fn slot(what: Loop, [width, height]: [f32; 2]) -> Option<El> {
    let reach = provided::<Reach>().filter(|_| !BY_RUNE.get())?;
    if *reach == Reach::Essential && !what.is_essential() {
        return None;
    }
    let room = what.room();
    let size = [width + 2.0 * room, height + 2.0 * room];
    // The same look in the same place is the same slot, however often the view around it is built. The slot goes when the
    // element does, and its layer with it.
    let key = rune::memo::digest(&format!("{what:?} {size:?}"));
    let made = rune::memo::cached(key, || {
        let slot = NativeView::new();
        #[cfg(target_os = "macos")]
        layers::fill(&slot, what, size);
        // Inverted with the rest of the window, which a native view isn't unless asked.
        el().size(size[0], size[1])
            .native_view(&slot)
            .ignores_invert_colors(false)
    });
    // Inert: clicks and the keyboard go to what is under it.
    let over = el().absolute(-room, -room).size(size[0], size[1]);
    Some(over.inert().a11y_hidden().child(made))
}
