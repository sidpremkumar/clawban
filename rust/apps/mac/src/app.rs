//! The app around the shell: the window, the menus, the menu bar item, and what macOS tells the app.

use std::path::PathBuf;
use std::process::ExitCode;

use clawban_integrations::linear::donzo;
use clawban_store::lock::LockError;
use rune::{
    App, AppSpec, Key, KeyEvent, PointerButton, QuitReason, QuitResponse, Titlebar, Tx, WindowEvent,
};

use crate::args::Args;
use crate::identity::{Identity, IdentityError};
use crate::platform::{activate, links, notify, opener, tray};
use crate::profile::Profile;
use crate::screens;
use crate::shell::command::Command;
use crate::shell::state::{AppState, Build, Outside, Phase};
use crate::shell::t3_gate;
use crate::shell::{popover, toolbar, views};
use crate::startup::{Place, StartupError};
use crate::update::{LabArgs, NoUpdates, Updates};

const SIZE: (f32, f32) = (1280.0, 800.0);
const MIN_SIZE: (f32, f32) = (900.0, 560.0);

/// Starts the app, or hands over to the copy that already has the data folder.
pub fn run(exe: PathBuf, args: Args, lab: LabArgs, home_override: Option<PathBuf>) -> ExitCode {
    let identity = Identity::of(&exe);
    // Kept until the end: dropping it deletes the demo's boards.
    let demo = args.demo.then(tempfile::tempdir);
    let place = match &demo {
        Some(Ok(folder)) => Place::demo(folder.path()),
        Some(Err(why)) => {
            eprintln!("can't make a folder for the demo: {why}");
            return ExitCode::FAILURE;
        }
        None => match std::env::home_dir() {
            Some(home) => match Profile::of(&identity) {
                Profile::Release => Place::release(&home),
                Profile::Dev => Place::real(home_override, &home, args.live),
            },
            None => {
                eprintln!("this user has no home folder");
                return ExitCode::FAILURE;
            }
        },
    };
    let place = match place {
        Ok(place) => place,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let found = place.open();
    if let Err(StartupError::Lock(LockError::Held { pid, .. })) = &found
        && let Some(pid) = pid
        && activate::bring_forward(*pid)
    {
        eprintln!("Clawban already runs on this data folder (process {pid}); brought it forward");
        return ExitCode::SUCCESS;
    }
    build(exe, identity, lab, place, Phase::of(found)).run();
    ExitCode::SUCCESS
}

fn build(
    exe: PathBuf,
    identity: Result<Identity, IdentityError>,
    lab: LabArgs,
    place: Place,
    phase: Phase,
) -> App<AppState> {
    let title = match &identity {
        Ok(identity) => identity.name.clone(),
        Err(_) => "Clawban".to_owned(),
    };
    let mut spec = spec(title);
    if !rune::is_headless() {
        spec.view = views::on_screen;
    }
    let app = shell(spec);
    let handle = app.handle();
    let ready = handle.clone();
    let is_real = !place.is_demo() && !rune::is_headless();
    if is_real {
        let handle = handle.clone();
        notify::on_click(move |tap| {
            handle.open();
            handle.update(move |app, tx| app.land(&tap, tx));
        });
    }
    app.init(move || {
        let updates = match &identity {
            Ok(identity) if !rune::is_headless() => {
                let care = place.care();
                Updates::start(
                    exe,
                    identity,
                    &lab,
                    &handle,
                    poll_updates,
                    install_if_idle,
                    &care,
                )
            }
            _ => Err(NoUpdates::NotConfigured),
        };
        let outside = Outside {
            has_handler: opener::has_handler,
            donzo_task: |ticket| donzo::task(&donzo::database(&std::env::home_dir()?), ticket),
            t3: t3_gate::look,
        };
        let mut app = AppState::new(
            place,
            Phase::Importing,
            Build { identity, updates },
            outside,
        );
        if !rune::is_headless() {
            app.handle = Some(handle);
        }
        app.enter(phase);
        app
    })
    .on_ready(move |_| {
        rune::handoff::signal_ready();
        ready.update(started);
        if is_real {
            notify::ask_permission();
        }
    })
}

/// The window.
pub fn spec(title: String) -> AppSpec<AppState> {
    let mut spec = AppSpec::without_init(title, SIZE, views::window);
    spec.min_size = Some(MIN_SIZE);
    spec.scenes = screens::scenes().leak();
    spec.on_key = Some(key);
    spec.poll = Some(|app, now, tx| {
        let mut is_changed = app.toasts.poll(now);
        app.toasts.arm(tx);
        for screen in &screens::ALL {
            is_changed |= (screen.poll)(app, now, tx);
        }
        is_changed
    });
    spec
}

/// The window and what it answers to, without what only a running app has: for tests too.
pub fn shell(spec: AppSpec<AppState>) -> App<AppState> {
    let (lights_x, lights_y) = toolbar::TRAFFIC_LIGHTS;
    App::new(spec)
        .titlebar(Titlebar::new(toolbar::HEIGHT).traffic_lights(lights_x, lights_y))
        .tab_visits_controls(true)
        .keep_running()
        .on_reopen(|app, _, _| {
            if let Some(handle) = &app.handle {
                handle.open();
            }
            true
        })
        .on_open_url(open_url)
        .on_window_event(window_events)
        .on_close(|app, tx| app.show_window(false, tx))
        .on_modifiers(|app, mods, _| app.tell_pages_of_command(mods.cmd))
        .on_quit_request_with_reason(may_quit)
        .on_quit(quit)
}

/// The window is up: the menu bar item, the menus, and the link that started the app.
fn started(app: &mut AppState, tx: &mut Tx) {
    if let Some(handle) = &app.handle {
        match tray::show(handle, popover::toggle) {
            Ok(tray) => app.tray = Some(tray),
            Err(why) => eprintln!("no menu bar item: {why}"),
        }
    }
    tx.set_color_scheme(views::color_scheme(app));
    app.take_over(tx);
    app.settle(tx);
    screens::diagnostics::watch(app);
    screens::tour::greet(app, tx);
    app.open_pending(tx);
}

pub fn open_url(app: &mut AppState, url: &str, tx: &mut Tx) {
    if let Some(handle) = &app.handle {
        handle.open();
    }
    match links::parse(url) {
        Some(link) => app.run(Command::OpenLink(link), tx),
        None => app.warn("Clawban doesn't know that link", tx),
    }
}

/// Keys no control took.
fn key(app: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Command('v') if !ev.mods.shift && !ev.mods.alt => {
            tx.read_clipboard(|app: &mut AppState, content, tx| {
                app.paste(content.text(), tx);
            });
            true
        }
        // The menu has ⌘=, which is the same key without shift.
        Key::Command('+') => {
            app.run(Command::Zoom(crate::shell::command::ZoomStep::Bigger), tx);
            true
        }
        _ => false,
    }
}

/// The mouse's own back and forward buttons, and whether the window is in front and can be seen.
pub fn window_events(app: &mut AppState, event: &WindowEvent, tx: &mut Tx) -> bool {
    if let WindowEvent::Focused(is_in_front) = event {
        app.is_in_front = *is_in_front;
        if *is_in_front {
            app.show_window(true, tx);
        }
        return true;
    }
    if let WindowEvent::Occluded(is_hidden) = event {
        app.show_window(!is_hidden, tx);
        return false;
    }
    let WindowEvent::PointerButton {
        button,
        pressed: true,
        ..
    } = event
    else {
        return false;
    };
    let command = match button {
        PointerButton::Back => Command::Back,
        PointerButton::Forward => Command::Forward,
        _ => return false,
    };
    app.run(command, tx);
    true
}

fn poll_updates(app: &mut AppState, tx: &mut Tx) {
    if let Ok(updates) = &mut app.build.updates {
        updates.poll(tx);
    }
}

fn install_if_idle(app: &mut AppState, _: &mut Tx) {
    let has_draft = app.has_open_draft();
    if let Ok(updates) = &mut app.build.updates {
        updates.look_if_idle(has_draft);
    }
}

/// The user can always quit. An update that installs by itself waits while a sheet is open with something in it.
fn may_quit(app: &mut AppState, reason: QuitReason, tx: &mut Tx) -> QuitResponse {
    let has_draft = app.has_open_draft();
    if reason == QuitReason::Update
        && let Ok(updates) = &mut app.build.updates
        && !updates.may_restart(has_draft)
    {
        tx.cancel_quit();
        return QuitResponse::Defer;
    }
    QuitResponse::Quit
}

pub fn quit(app: &mut AppState, tx: &mut Tx) {
    // What was typed a moment ago waits for a pause that doesn't come now.
    app.save_card_text(tx);
    app.save_settings_text(tx);
    if let Ok(updates) = &mut app.build.updates {
        updates.quitting();
    }
    if let Phase::Ready(session) = &mut app.phase {
        session.stop();
    }
    if let Ok(updates) = &mut app.build.updates {
        updates.finish_quit();
    }
}
