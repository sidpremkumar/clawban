//! New session (⌘N): a prompt, the project it works in and the model that does it, and a card on the board for it. For the
//! whole board it can be a new board instead.

pub mod controls;
pub mod files;

#[cfg(test)]
mod goldens;
#[cfg(test)]
mod list_tests;
mod model;
mod scenes;
mod slash;
mod sources;
mod start;
mod state;
mod suggest;
#[cfg(test)]
mod tests;
mod ticket;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_kit::composer::{Composer, ComposerActions, ComposerKey};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, SheetChrome, counted, icons, segmented};
use rune::{Cx, El, FileDialogOptions, Key, KeyEvent, ScrollSpec, Tx, col, el};

pub use self::model::{Models, values};
pub use self::sources::abbreviated;
use super::Screen;
use crate::shell::command::Command;
use crate::shell::dictation;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use state::NewSession;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(NewSession::default()),
    scenes: scenes::ALL,
    has_draft: |app| app.new_session().is_some_and(NewSession::has_draft),
    ..Screen::new(
        Route::QuickTask,
        ("quick_task", "New session or board"),
        view,
    )
};

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let look = app.look();
    let theme = look.share();
    let blank = NewSession::default();
    let new = app.new_session().unwrap_or(&blank);
    let is_rex = new.runtime == RuntimeKind::Rex;
    let mut layer = Vec::new();

    let what = if is_rex { "Rex Session" } else { "T3 Session" };
    let mode = segmented(
        &theme,
        "New",
        &[what, "Board"],
        0,
        |app: &mut AppState, at, tx| {
            if at == 1 {
                app.run(Command::NewBoard, tx);
            }
        },
    );
    let pasted = app.session_of_pasted_pr().is_some();
    let (label, help) = if pasted {
        (
            "Open Session",
            "Open the session that has this PR (⏎ or ⌘↩)",
        )
    } else {
        ("Start Session", "Start Session (⏎ or ⌘↩)")
    };
    let start = Button::primary(label)
        .key("session-start")
        .shortcut("⌘⏎")
        .help(help)
        .disabled(!(pasted || new.can_start()))
        .on_press(|app: &mut AppState, tx| app.start_session(tx));
    let cancel = Button::secondary("Cancel")
        .key("close-sheet")
        .on_press(|app: &mut AppState, _: &mut Tx| app.sheet = None);

    let form = col()
        .w_full()
        .gap(12.0)
        .padding(16.0)
        .children(controls::runtime(app, &theme, new))
        .child(composer(app, &theme, new))
        .children(slash::list(&look, new))
        .children(suggest::banner(app, &look))
        .child(controls::panel(app, &theme, new, &mut layer))
        .child(controls::labels(app, &theme, new));
    let body = col()
        .key("session-form")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(form);
    let (title, subtitle, keys) = if is_rex {
        (
            "New Rex Session",
            "Start a coding agent in Rex. Works in its own worktree and gets a card on this board.",
            "⏎ start · ⇧⏎ new line · / skills",
        )
    } else {
        (
            "New T3 Session",
            "Start a coding agent in T3 Code. Works in its own branch and gets a card on this board.",
            "⏎ start · ⇧⏎ new line · / skills · card takes thread title",
        )
    };
    let sheet = SheetChrome::new(title, start)
        .icon(&icons::BOLT)
        .subtitle(subtitle)
        .accessory(mode)
        .cancel(cancel)
        .footer(theme.text(keys, TypeRole::Meta, theme.p.text_faint))
        .build(&theme, body);
    el().key("quick-task")
        .w_full()
        .h_full()
        .on_mount(|app: &mut AppState, tx: &mut Tx| {
            app.open_new_session(tx);
            tx.focus_when_shown("composer", true);
        })
        .on_unmount(|app: &mut AppState, tx: &mut Tx| {
            app.cancel_dictation(dictation::Target::QuickTask, tx);
            app.discard_files(tx);
        })
        .on_key_preview(|app: &mut AppState, event: &KeyEvent, tx| {
            let starts = event.key == Key::Enter && event.mods.cmd && !event.mods.shift;
            if starts {
                app.start_session(tx);
            }
            starts
        })
        .child(sheet)
        .children(layer)
}

fn composer(app: &AppState, theme: &Theme, new: &NewSession) -> El {
    let placeholder = if new.files.is_empty() {
        "What should the agent do? Type / for skills and commands."
    } else {
        "Add instructions, or start with the attached files."
    };
    let shown: Vec<_> = new.files.iter().map(|file| file.shown.clone()).collect();
    let actions = ComposerActions::new(
        |app: &mut AppState| &mut app.new_session_mut().draft,
        |app: &mut AppState, tx| app.start_session(tx),
    )
    .on_attach(|_: &mut AppState, tx| {
        let options = FileDialogOptions {
            title: "Attach files".to_owned(),
            ..FileDialogOptions::default()
        };
        tx.open_files(options, |app: &mut AppState, picked, tx| match picked {
            Ok(Some(files)) => app.attach_files(files, tx),
            Ok(None) => {}
            Err(why) => app.warn(format!("Couldn't open the file dialog: {why}"), tx),
        });
    })
    .on_drop_files(|app: &mut AppState, files, tx| app.attach_files(files.to_vec(), tx))
    .on_paste(|app: &mut AppState, content, tx| app.paste_into_session(content, tx))
    .on_open_file(|app: &mut AppState, at, tx| app.open_attached(at, tx))
    .on_remove_file(|app: &mut AppState, at, tx| app.remove_attached(at, tx))
    .on_key(|app: &mut AppState, key, tx| match key {
        ComposerKey::Up => app.step_skill(false, tx),
        ComposerKey::Down => app.step_skill(true, tx),
        ComposerKey::Tab | ComposerKey::Submit => app.take_skill(None, tx),
        ComposerKey::Escape => {
            if !app.close_skills() {
                app.sheet = None;
            }
            true
        }
    });
    let count = match new.files.len() {
        0 => "Drop files or paste ⌘V".to_owned(),
        count => counted(count, "attachment"),
    };
    let mut box_ = Composer::new(&new.draft, placeholder)
        .files(&shown)
        .can_send(new.can_start() || new.reads_as_pr())
        .control(theme.text(count, TypeRole::Meta, theme.p.text_faint));
    for control in dictation::controls(app, theme, dictation::Target::QuickTask) {
        box_ = box_.extra(control);
    }
    box_.build(theme, actions)
}

impl AppState {
    /// Inserts a Hex dictation transcript into the New Session composer and focuses it.
    pub fn insert_quick_task_dictation(&mut self, text: &str, tx: &mut Tx) {
        dictation::insert_transcript(&mut self.new_session_mut().draft, text);
        tx.focus_when_shown("composer", false);
    }
}
