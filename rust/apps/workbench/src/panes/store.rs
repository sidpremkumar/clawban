//! The importer in `clawban-store`: a chosen `store.json` goes into a throwaway folder, and the pane shows what came
//! across. `import-dry-run` prints the same report without writing anything but a temporary copy of the preferences.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use clawban_domain::time::{Clock, SystemClock, Timestamp};
use clawban_store::import_v1::{self, Count, ImportError, ImportReport};
use clawban_store::lock::LockedRoot;
use clawban_store::migrate::CURRENT;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use clawban_store::settings::prefs::{self, ExportedFile};
use clawban_store::store::Store;
use rune::{AppHandle, Cx, El, FileDialogOptions, ScrollSpec, Tx, col, row, text};
use rune_kit::{Button, ControlSize, Kit};

use crate::command::{Command, Outcome};
use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};

const ID: &str = "store";

pub const PANE: Pane = Pane {
    id: ID,
    title: "Store",
    init: |states| states.insert(StorePane::Nothing),
    view,
    scenes: &[
        (ID, |w| w.open(ID)),
        ("store-import", |w| sample(w, DEMO)),
        ("store-newer", |w| sample(w, br#"{"version":4}"#)),
        ("store-unreadable", |w| sample(w, b"{ cut off")),
    ],
    commands: &[Command {
        name: "import-dry-run",
        about: "Report what an import would do: <store.json> [--prefs <exported.plist>]",
        run: dry_run,
    }],
};

/// The Swift app's `-demo` boards.
const DEMO: &[u8] =
    include_bytes!("../../../../crates/clawban-store/tests/fixtures/demo-store.json");

enum StorePane {
    Nothing,
    Importing { file: String },
    Imported(Box<Preview>),
    Failed { title: &'static str, reason: String },
}

struct Preview {
    file: String,
    report: ImportReport,
    boards: Vec<BoardRow>,
}

/// A board as the new store reads it back.
struct BoardRow {
    name: String,
    cards: usize,
    missions: usize,
}

fn dry_run(args: &[String]) -> Outcome {
    const USAGE: &str = "usage: import-dry-run <store.json> [--prefs <exported.plist>]";
    let (store, prefs) = match args {
        [store] => (store, None),
        [store, flag, prefs] if flag == "--prefs" => (store, Some(prefs)),
        _ => return Err(USAGE.into()),
    };
    let now = Timestamp::from(SystemClock.now());
    let imported = import_v1::dry_run(Path::new(store), now, Seed::random()?)?;
    println!("{}", imported.report);
    if let Some(prefs) = prefs {
        let imported = prefs::dry_run(&ExportedFile(prefs.into()), Seed::random()?)?;
        println!("{}", imported.report);
    }
    Ok(())
}

/// A folder that is gone when this is.
struct Throwaway(PathBuf);

impl Throwaway {
    fn new() -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("clawban-workbench-{}-{n}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Throwaway {
    fn drop(&mut self) {
        // What stays is in the system's temporary folder, which is cleaned anyway.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Imports `store_json` into a folder of its own, and opens the result as the app would.
fn import(store_json: &Path) -> Result<Preview, Box<dyn Error>> {
    let folder = Throwaway::new();
    let root = DataRoot::new(folder.0.join("data"))?;
    let locked = LockedRoot::acquire(root)?;
    let now = Timestamp::from(SystemClock.now());
    let imported = import_v1::import(
        &locked,
        store_json,
        now,
        Seed::random()?,
        clawban_store::workspace::Origin::Own,
    )?;
    let (store, _) = Store::open(locked, &SystemClock)?;
    let workspace = store.snapshot();
    let boards = workspace.boards.iter().map(|board| BoardRow {
        name: board.name.clone(),
        cards: workspace
            .cards
            .iter()
            .filter(|card| card.board_id == board.id)
            .count(),
        missions: workspace.missions_on(board.id).len(),
    });
    Ok(Preview {
        file: name_of(store_json),
        report: imported.report,
        boards: boards.collect(),
    })
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn outcome(result: Result<Preview, Box<dyn Error>>) -> StorePane {
    match result {
        Ok(preview) => StorePane::Imported(Box::new(preview)),
        Err(error) => {
            let title = match error.downcast_ref() {
                Some(ImportError::WrongSchema { found }) if *found > CURRENT.major => {
                    "This file is from a newer Clawban"
                }
                Some(ImportError::WrongSchema { .. } | ImportError::NoSchema) => {
                    "This isn't the Swift app's store.json"
                }
                Some(ImportError::Unreadable(_) | ImportError::NotAStore { .. }) => {
                    "This file can't be read"
                }
                _ => "Nothing was imported",
            };
            StorePane::Failed {
                title,
                reason: sentence(&error.to_string()),
            }
        }
    }
}

/// An error's text as a line of its own.
fn sentence(error: &str) -> String {
    let mut chars = error.chars();
    let first: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    format!("{first}{}.", chars.as_str())
}

/// Shows the import of `store` at once, for a scene.
fn sample(w: &mut Workbench, store: &[u8]) {
    let folder = Throwaway::new();
    let file = folder.0.join("store.json");
    let written = std::fs::create_dir_all(&folder.0).and_then(|()| std::fs::write(&file, store));
    let result = match written {
        Ok(()) => import(&file),
        Err(error) => Err(error.into()),
    };
    show(w, outcome(result));
    w.open(ID);
}

fn show(w: &mut Workbench, state: StorePane) {
    if let Some(pane) = w.states.get_mut::<StorePane>() {
        *pane = state;
    }
}

fn choose(w: &mut Workbench, tx: &mut Tx) {
    let Some(handle) = w.handle.clone() else {
        return;
    };
    let options = FileDialogOptions::new().filter("Clawban boards", &["json"]);
    tx.open_file(options, move |w: &mut Workbench, answer, _| match answer {
        Ok(Some(path)) => start(handle, path, w),
        Ok(None) => {}
        Err(error) => show(
            w,
            StorePane::Failed {
                title: "Can't choose a file",
                reason: error.to_string(),
            },
        ),
    });
}

fn start(handle: AppHandle<Workbench>, path: PathBuf, w: &mut Workbench) {
    let file = name_of(&path);
    show(w, StorePane::Importing { file });
    let work = move || {
        let state = outcome(import(&path));
        handle.update(move |w, _| show(w, state));
    };
    if let Err(error) = rune::task::spawn("import-store", work) {
        let state = StorePane::Failed {
            title: "Can't start the import",
            reason: error.to_string(),
        };
        show(w, state);
    }
}

fn choose_button(label: &str, k: &Kit) -> El {
    Button::new(label)
        .control_size(ControlSize::Small)
        .on_press(choose)
        .build(k)
        .key("choose")
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let choose = |label| Some(choose_button(label, k));
    match w.states.get::<StorePane>() {
        None | Some(StorePane::Nothing) => empty_state(
            k,
            "No store chosen",
            "Pick a copy of the Swift app's store.json. It is only read; the import goes to a temporary folder.",
            choose("Choose store.json…"),
        ),
        Some(StorePane::Importing { file }) => {
            empty_state(k, "Importing…", format!("Reading {file}."), None)
        }
        Some(StorePane::Failed { title, reason }) => {
            empty_state(k, *title, reason.as_str(), choose("Choose another…"))
        }
        Some(StorePane::Imported(preview)) => imported(preview, k),
    }
}

fn imported(preview: &Preview, k: &Kit) -> El {
    let dropped = preview.report.dropped();
    let summary = if dropped == 0 {
        "Nothing was dropped.".to_owned()
    } else {
        format!("{dropped} dropped.")
    };
    let head = row()
        .key("head")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            words(
                format!("Imported {}. {summary}", preview.file),
                "summary",
                k,
            )
            .grow(1.0),
        )
        .child(choose_button("Choose another…", k));
    let body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(24.0)
        .child(report(&preview.report, k))
        .child(boards(&preview.boards, k));
    col()
        .key("import")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(16.0)
        .child(head)
        .child(body)
}

fn words(line: impl Into<String>, key: &'static str, k: &Kit) -> El {
    text(line.into())
        .key(key)
        .font(k.ty.ui)
        .color(k.c.text_base)
}

/// A name on the left and a value on the right.
fn line(name: &str, value: String, k: &Kit) -> El {
    row()
        .key(name.to_owned())
        .role("listitem")
        .w_full()
        .gap(12.0)
        .py(3.0)
        .child(words(name, "name", k).grow(1.0).min_w(0.0).truncate())
        .child(text(value).key("value").font(k.ty.ui).color(k.c.text_muted))
}

fn section(title: &'static str, lines: Vec<El>, k: &Kit) -> El {
    let heading = text(title)
        .key("heading")
        .role("heading")
        .font(k.ty.small_medium)
        .color(k.c.text_muted)
        .pb(4.0);
    col().key(title).w_full().child(heading).children(lines)
}

fn scrolling(key: &'static str) -> El {
    col()
        .key(key)
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .gap(16.0)
        .pb(24.0)
        .scroll(ScrollSpec::default())
}

fn report(report: &ImportReport, k: &Kit) -> El {
    let counts = report.counts();
    let counts = counts
        .iter()
        .map(|(name, Count { found, imported })| line(name, format!("{imported} of {found}"), k));
    let side = report.side_files;
    let files = side.canvases + side.icons + side.digests + side.outbox;
    let files = line("Files beside it", files.to_string(), k);
    let by_name = |(field, count): (&String, &usize)| line(field, count.to_string(), k);
    let dropped = report
        .notes
        .dropped
        .iter()
        .map(|((field, reason), count)| line(field, format!("{count}: {}", reason.text()), k));
    let sections = [
        ("Came across", counts.chain([files]).collect()),
        ("Dropped", dropped.collect()),
        (
            "Unknown, kept",
            report.unknown_kept.iter().map(by_name).collect(),
        ),
        (
            "Missing, filled in",
            report.notes.filled.iter().map(by_name).collect(),
        ),
    ];
    let sections = sections
        .into_iter()
        .filter(|(_, lines): &(_, Vec<El>)| !lines.is_empty())
        .map(|(title, lines)| section(title, lines, k));
    scrolling("report").children(sections)
}

fn boards(boards: &[BoardRow], k: &Kit) -> El {
    let lines = boards.iter().map(|board| {
        let counts = format!("{} cards, {} missions", board.cards, board.missions);
        line(&board.name, counts, k)
    });
    scrolling("boards").child(section("Boards", lines.collect(), k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane_after(store: &[u8]) -> StorePane {
        let mut w = Workbench::new(None);
        sample(&mut w, store);
        assert_eq!(w.pane().id, ID);
        std::mem::replace(w.states.get_mut::<StorePane>().unwrap(), StorePane::Nothing)
    }

    #[test]
    fn the_demo_boards_come_across() {
        let StorePane::Imported(preview) = pane_after(DEMO) else {
            panic!("the demo store imports")
        };
        let names: Vec<_> = preview.boards.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Chores", "Trailhead"]);
        assert_eq!(preview.report.dropped(), 0);
    }

    #[test]
    fn a_file_that_does_not_import_says_why() {
        let failed = |store: &[u8]| match pane_after(store) {
            StorePane::Failed { title, reason } => (title, reason),
            _ => panic!("nothing to import"),
        };
        let (title, reason) = failed(br#"{"version":4}"#);
        assert_eq!(title, "This file is from a newer Clawban");
        assert!(reason.contains("schema 4"), "{reason}");
        assert_eq!(failed(b"{ cut off").0, "This file can't be read");
        assert_eq!(failed(b"{}").0, "This isn't the Swift app's store.json");
    }

    #[test]
    fn the_command_wants_a_file() {
        assert!(dry_run(&[]).is_err());
        assert!(dry_run(&["a".into(), "--other".into(), "b".into()]).is_err());
    }
}
