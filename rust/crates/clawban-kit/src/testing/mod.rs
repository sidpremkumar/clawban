//! Golden snapshots: render an app headlessly to PNG and compare it with `rust/goldens/<area>/<name>.png`.
//!
//! Run the tests with `CLAWBAN_BLESS=1` to write the goldens instead of checking them. `README.md` beside this file
//! has the rules every golden follows.

mod cards;
mod compare;

use std::fs;
use std::path::{Path, PathBuf};

use rune::App;

pub use cards::cards;
pub use compare::{Difference, Tolerance};

/// Whether this build blesses goldens. Read at compile time, because the environment is off limits at run time
/// (rust/AGENTS.md); Cargo rebuilds this crate when the variable changes.
const BLESS: bool =
    matches!(option_env!("CLAWBAN_BLESS"), Some(value) if matches!(value.as_bytes(), b"1"));

/// How many pixels a point is in every golden, whatever display the test runs on.
pub const SCALE: &str = "1";

/// The monospaced family a golden's app names in `AppSpec::families`, since the system's own is off.
pub const MONO_FAMILY: &str = "IBM Plex Mono";

/// Leaves this process only the fonts that come with the build, so text is the same on every Mac.
pub fn use_golden_fonts() {
    static MONO: &[u8] = include_bytes!("fonts/IBMPlexMono-Regular.ttf");
    rune::text::set_system_fonts(false);
    rune::text::add_static_font(MONO);
}

/// One golden: which picture it is and how to render it.
#[derive(Clone, Debug)]
pub struct Golden<'a> {
    /// The folder under `rust/goldens/`, one per stage or pane.
    pub area: &'a str,
    /// The file name, without `.png`.
    pub name: &'a str,
    /// The app's scene to render.
    pub scene: &'a str,
    /// The window's size in points.
    pub size: (u32, u32),
    pub tolerance: Tolerance,
}

/// Why a snapshot didn't match, or couldn't be taken.
#[derive(Debug, thiserror::Error)]
pub enum GoldenError {
    #[error("couldn't render the snapshot: {0}")]
    Render(String),
    #[error("couldn't decode {path}: {reason}")]
    Decode { path: PathBuf, reason: String },
    #[error("{path}: {source}")]
    File {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("no golden at {0}; run the test with CLAWBAN_BLESS=1 to make it")]
    Missing(PathBuf),
    #[error(
        "{difference}\n  golden: {golden}\n  actual: {actual}\nIf the change is intended, re-run with CLAWBAN_BLESS=1."
    )]
    Mismatch {
        difference: Difference,
        golden: PathBuf,
        actual: PathBuf,
    },
}

/// Renders `app` and panics unless it matches the golden. For tests.
#[track_caller]
pub fn assert_golden<S: 'static>(app: App<S>, golden: &Golden<'_>) {
    if let Err(error) = check_golden(app, golden) {
        panic!("golden {}/{}: {error}", golden.area, golden.name);
    }
}

/// Renders `app` at [`SCALE`] with [`use_golden_fonts`] and compares it with the golden, or writes the golden when blessing.
pub fn check_golden<S: 'static>(app: App<S>, golden: &Golden<'_>) -> Result<(), GoldenError> {
    use_golden_fonts();
    let file = format!("{}/{}.png", golden.area, golden.name);
    let expected = rust_root().join("goldens").join(&file);
    let actual = rust_root().join("target/goldens").join(&file);
    // Its own file, so two test processes on one target folder never read each other's half-written picture.
    let mine = actual.with_extension(format!("{}.png", std::process::id()));
    let (width, height) = golden.size;
    snap(
        app,
        &mine,
        &[
            "--scene",
            golden.scene,
            "--size",
            &format!("{width}x{height}"),
            "--scale",
            SCALE,
            "--settle",
        ],
    )?;

    let checked = check(&mine, &expected, &actual, golden.tolerance);
    let kept = match checked {
        Ok(()) => fs::remove_file(&mine),
        Err(_) => fs::rename(&mine, &actual),
    };
    checked.and(kept.map_err(|source| GoldenError::File { path: mine, source }))
}

/// Compares the picture at `mine` with the golden, or makes it the golden when blessing. `actual` is where a picture
/// that failed is left.
fn check(
    mine: &Path,
    expected: &Path,
    actual: &Path,
    tolerance: Tolerance,
) -> Result<(), GoldenError> {
    if BLESS {
        create_parent(expected)?;
        fs::copy(mine, expected).map_err(|source| GoldenError::File {
            path: expected.to_owned(),
            source,
        })?;
        return Ok(());
    }
    if !expected.exists() {
        return Err(GoldenError::Missing(expected.to_owned()));
    }
    match compare::compare(&decode(expected)?, &decode(mine)?, tolerance) {
        None => Ok(()),
        Some(difference) => Err(GoldenError::Mismatch {
            difference,
            golden: expected.to_owned(),
            actual: actual.to_owned(),
        }),
    }
}

/// Renders `app` to a PNG at `path` with Rune's headless flags, without opening a window.
pub fn snap<S: 'static>(app: App<S>, path: &Path, flags: &[&str]) -> Result<(), GoldenError> {
    create_parent(path)?;
    let mut args = vec!["--snap".to_owned(), path.display().to_string()];
    args.extend(flags.iter().map(|flag| (*flag).to_owned()));
    app.args(args).try_run().map_err(GoldenError::Render)
}

/// The `rust/` folder, two up from this crate.
fn rust_root() -> &'static Path {
    let kit = Path::new(env!("CARGO_MANIFEST_DIR"));
    kit.ancestors().nth(2).unwrap_or(kit)
}

fn create_parent(path: &Path) -> Result<(), GoldenError> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    fs::create_dir_all(parent).map_err(|source| GoldenError::File {
        path: parent.to_owned(),
        source,
    })
}

fn decode(path: &Path) -> Result<compare::Picture, GoldenError> {
    let bytes = fs::read(path).map_err(|source| GoldenError::File {
        path: path.to_owned(),
        source,
    })?;
    let (width, height, rgba) =
        rune::raster_rgba_contain(&bytes, u32::MAX, u32::MAX, rune::ImageLimits::default())
            .map_err(|error| GoldenError::Decode {
                path: path.to_owned(),
                reason: error.to_string(),
            })?;
    Ok(compare::Picture {
        width,
        height,
        rgba,
    })
}
