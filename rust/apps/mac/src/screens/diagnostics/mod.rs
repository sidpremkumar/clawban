//! What this copy of the app is, how its updater is doing, and the hangs the watchdog wrote down.

#[cfg(test)]
mod budget_tests;
mod logs;
pub mod timings;
mod watchdog;

use std::sync::Arc;

use clawban_domain::time::Timestamp;
use clawban_engine::engine::Engine;
use clawban_engine::services::Care;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, EmptyState, ErrorState, LoadingState, icons, rule};
use rune::{Cx, El, ScrollSpec, Tx, col, el, row};

use self::logs::Entry;
use self::watchdog::{Pace, Watchdog, Watched};
use super::Screen;
use super::settings::form;
use crate::platform::main_thread::{self, Thread};
use crate::shell::route::{Over, Route};
use crate::shell::state::{AppState, Build};

pub const SCREEN: Screen = Screen {
    scenes: SCENES,
    poll: timings::poll,
    ..Screen::new(Route::Diagnostics, ("diagnostics", "Diagnostics"), view)
};

/// The reports the page lists. The file has the rest.
const SHOWN: usize = 50;

/// What the page keeps.
#[derive(Default)]
struct Page {
    /// Newest first, or why the log can't be read. `None` until it has been.
    hangs: Option<Result<Vec<Entry>, String>>,
    is_reading: bool,
    /// The report whose stack is open.
    open: Option<usize>,
}

/// The facts the screen lists, top to bottom.
fn facts(build: &Build) -> Vec<(&'static str, String)> {
    let identity = match &build.identity {
        Ok(identity) => identity,
        Err(why) => return vec![("Build", why.to_string())],
    };
    let (track, status) = match &build.updates {
        Ok(updates) => (updates.track().as_str(), updates.line()),
        Err(why) => ("none", why.to_string()),
    };
    vec![
        (
            "Version",
            format!("{} ({})", identity.version, identity.build),
        ),
        ("Channel", track.into()),
        ("Bundle id", identity.bundle_id.clone()),
        ("Updates", status),
    ]
}

impl Watched for Thread {
    fn ask(&self, answer: Box<dyn FnOnce() + Send>) {
        main_thread::on_main(answer);
    }

    fn stack(&self) -> Vec<String> {
        Self::stack(self)
    }
}

/// Starts to watch the thread this runs on, the main one, for as long as the app runs.
pub fn watch(app: &mut AppState) {
    let build = match &app.build.identity {
        Ok(of) => format!("{} {} ({})", of.bundle_id, of.version, of.build),
        Err(_) => "clawban".to_owned(),
    };
    let clock = Arc::clone(&app.place.clock);
    // Without boards there is no engine yet, only its folder.
    let care = app.engine().map_or_else(
        || Arc::new(Care::new(&app.place.root, clock.clone(), Arc::default())),
        Engine::care,
    );
    let log = logs::hangs_in(&app.place.root);
    let main = Arc::new(Thread::this());
    match Watchdog::start(main, Pace::default(), clock, build, log, &care) {
        Ok(dog) => app.screens.insert(dog),
        Err(why) => eprintln!("can't watch for hangs: {why}"),
    }
}

/// The boards are open: whoever watches already is told to the engine they are on.
pub fn boards_opened(app: &mut AppState) {
    if app.screens.get::<Watchdog>().is_some() {
        watch(app);
        show(app, app.is_visible);
    }
}

/// Whether the window can be seen, which is when the main thread is watched.
pub fn show(app: &AppState, is_visible: bool) {
    if let Some(dog) = app.screens.get::<Watchdog>() {
        dog.show(is_visible);
    }
}

/// Reads the log again.
fn load(app: &mut AppState, tx: &mut Tx) {
    let page = form::kept::<Page>(app);
    if page.is_reading {
        return;
    }
    page.is_reading = true;
    let log = logs::hangs_in(&app.place.root);
    app.in_background(
        move || logs::hangs(&log).map_err(|why| why.to_string()),
        |app, hangs, _| {
            *form::kept::<Page>(app) = Page {
                hangs: Some(hangs),
                ..Page::default()
            };
        },
        tx,
    );
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let p = &theme.p;
    let timings = if app.settings().app.perf_timings {
        "on, in logs/perf.log"
    } else {
        "off"
    };
    let facts = facts(&app.build).into_iter();
    let facts = facts.chain([("Timings", timings.to_owned())]);
    let facts = facts.map(|(name, value)| {
        row()
            .key(name)
            .gap(16.0)
            .child(theme.text(name, TypeRole::Body, p.text_dim).w(80.0))
            .child(theme.text(value, TypeRole::Body, p.text))
    });
    let page = app.screens.get::<Page>();
    let hangs = page.and_then(|page| page.hangs.as_ref());
    let found = hangs.and_then(|hangs| hangs.as_ref().ok());
    let title = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(theme.text("Hangs", TypeRole::Title, p.text).role("heading"))
        .child(el().grow(1.0))
        .children(found.filter(|found| !found.is_empty()).map(|found| {
            let all: String = found.iter().rev().map(Entry::text).collect();
            Button::secondary("Copy Log")
                .key("copy-hangs")
                .on_press(move |_: &mut AppState, tx| tx.copy(all.clone()))
                .build(&theme)
        }))
        .child(check_again().key("check-hangs").build(&theme));
    let words = "Clawban writes down here when its window stops answering for 2 seconds or longer, and where in the code it \
                 was stuck. Nothing from your boards is in it. It is logs/hangs.log in Clawban's data folder.";
    let rows = match hangs {
        None => vec![LoadingState::Spinner("Reading the log…".to_owned()).build(&theme)],
        Some(Err(why)) => vec![
            ErrorState::new("The log of hangs can't be read")
                .reason(why.clone())
                .retry(check_again().key("retry-hangs"))
                .build(&theme),
        ],
        Some(Ok(found)) if found.is_empty() => vec![
            EmptyState::new(icons::named("checkmark.circle.fill"), "No hangs")
                .body("When the window stops answering, it is written down here.")
                .build(&theme),
        ],
        Some(Ok(found)) => {
            let open = page.and_then(|page| page.open);
            let now = app.now();
            let shown = found.iter().take(SHOWN).enumerate();
            let mut rows: Vec<_> = shown
                .map(|(index, entry)| report(&theme, index, entry, open == Some(index), now))
                .collect();
            if let Some(more) = found.len().checked_sub(SHOWN).filter(|more| *more > 0) {
                rows.push(form::note(
                    &theme,
                    format!("{more} older ones are in the file."),
                ));
            }
            rows
        }
    };
    col()
        .key("diagnostics")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .on_mount(load)
        .child(
            col()
                .w_full()
                .px(32.0)
                .py(32.0)
                .gap(14.0)
                .children(facts)
                .child(rule(&theme))
                .child(title)
                .child(form::note(&theme, words))
                .children(rows),
        )
}

fn check_again() -> Button {
    Button::secondary("Check Again").on_press(load)
}

/// One report. Its stack opens under it.
fn report(theme: &Theme, index: usize, entry: &Entry, is_open: bool, now: Timestamp) -> El {
    let p = &theme.p;
    let when = format!("{} · {}", now.since(entry.at).ago(), entry.build);
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(theme.text(&entry.says, TypeRole::Body, p.text).wrap())
        .child(theme.text(when, TypeRole::Meta, p.text_faint));
    let toggle = (!entry.stack.is_empty()).then(|| {
        let label = if is_open { "Hide Stack" } else { "Show Stack" };
        Button::secondary(label)
            .key(format!("stack-{index}"))
            .on_press(move |app: &mut AppState, _| {
                form::kept::<Page>(app).open = (!is_open).then_some(index);
            })
            .build(theme)
    });
    let stack = is_open.then(|| {
        let lines = entry.stack.join("\n");
        let lines = theme.text(lines, TypeRole::Mono, p.text_dim);
        lines.wrap().selectable(true).w_full()
    });
    col()
        .key(format!("hang-{index}"))
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(radius::MD)
        .fill(p.column.color())
        .border(1.0, p.hairline.color())
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(words)
                .children(toggle),
        )
        .children(stack)
}

fn pose(app: &mut AppState, hangs: Option<Result<Vec<Entry>, String>>, open: Option<usize>) {
    app.over = Over::Diagnostics;
    // Reading, so that the page doesn't read the demo's own log in its place.
    app.screens.insert(Page {
        hangs,
        is_reading: true,
        open,
    });
}

/// A hang and its end, for the pictures.
fn sample(now: Timestamp) -> Vec<Entry> {
    let entry = |millis: i64, says: &str, stack: &[&str]| Entry {
        at: Timestamp::from_unix_millis(now.unix_millis() - millis),
        build: "com.example.clawban 0.4 (1200)".to_owned(),
        says: says.to_owned(),
        stack: stack.iter().map(|&line| line.to_owned()).collect(),
    };
    let stack = [
        "0  libsystem_kernel.dylib +0x9d4  __semwait_signal +8",
        "1  libsystem_c.dylib +0x1c40  nanosleep +220",
        "2  clawban +0x4a10c  clawban::screens::board::view +412",
        "3  clawban +0x1190  main +36",
    ];
    vec![
        entry(
            3_600_000,
            "Main thread answered again after a 3.4 s hang",
            &[],
        ),
        entry(3_601_400, "Main thread blocked for 2.0 s", &stack),
    ]
}

const SCENES: &[super::Scene] = &[
    ("diagnostics/no-hangs", |app| {
        pose(app, Some(Ok(Vec::new())), None)
    }),
    ("diagnostics/hangs", |app| {
        let found = sample(app.now());
        pose(app, Some(Ok(found)), Some(1));
    }),
    ("diagnostics/reading", |app| pose(app, None, None)),
    ("diagnostics/unreadable", |app| {
        let why = "logs/hangs.log isn't a file Clawban can use".to_owned();
        pose(app, Some(Err(why)), None);
    }),
];

#[cfg(test)]
mod tests {
    use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};

    use super::*;
    use crate::identity::tests::lab;
    use crate::screens::settings::testing::{check_keyboard, rig_at, scenes_of};
    use crate::shell::command::Command;
    use crate::shell::state::Phase;
    use crate::startup::Place;
    use crate::testing::{Rig, app_at};
    use crate::update::NoUpdates;

    /// The page as wide as beside the sidebar. The main area is no sheet, so it has a size of its own here.
    fn look(name: &str) {
        let mut spec = crate::app::spec("Clawban".to_owned());
        spec.families = ("Inter", MONO_FAMILY);
        let folder = tempfile::tempdir().unwrap();
        let place = Place::demo(folder.path()).unwrap();
        let phase = Phase::of(place.open());
        let mut state = app_at(place, phase);
        state.sidebar_shown = false;
        let app = crate::app::shell(spec).init(move || state);
        assert_golden(
            app,
            &Golden {
                area: "mac/diagnostics",
                name,
                scene: &format!("diagnostics/{name}"),
                size: (900, 640),
                tolerance: Tolerance::default(),
            },
        );
    }

    #[test]
    fn how_each_state_looks() {
        for name in scenes_of("diagnostics") {
            look(name);
        }
    }

    #[test]
    fn every_control_has_a_name_and_is_reached_with_tab() {
        for name in scenes_of("diagnostics") {
            let scene = format!("diagnostics/{name}");
            check_keyboard(&mut rig_at(&scene), "diagnostics", &scene);
        }
    }

    #[test]
    fn the_page_reads_the_log_when_it_opens_and_when_asked_again() {
        let mut rig = Rig::new();
        let log = logs::hangs_in(&rig.app().place.root);
        rig.run(Command::Diagnostics);
        assert!(rig.says("No hangs"));
        for entry in sample(rig.app().now()).iter().rev() {
            entry.add_to(&log).unwrap();
        }
        rig.click("check-hangs");
        assert!(rig.says("Main thread blocked for 2.0 s"));
        rig.click("stack-1");
        assert!(rig.says("Hide Stack"));
        rig.click("stack-1");
        assert!(!rig.says("Hide Stack"));
        rig.click("copy-hangs");

        std::fs::remove_file(&log).unwrap();
        std::fs::create_dir(&log).unwrap();
        rig.click("check-hangs");
        assert!(rig.says("The log of hangs can't be read"));
    }

    #[test]
    fn the_screen_says_which_build_it_is() {
        let build = Build {
            identity: Ok(lab()),
            updates: Err(NoUpdates::NotConfigured),
        };
        assert_eq!(
            facts(&build),
            [
                ("Version", "0.1.1001 (202601010001)".to_owned()),
                ("Channel", "none".to_owned()),
                ("Bundle id", "com.example.lab".to_owned()),
                ("Updates", "this build doesn't update itself".to_owned()),
            ]
        );
    }
}
