//! What the window shows while there are no boards: the first launch, an import, or why they can't be opened.

use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use clawban_kit::ui::{Button, Tier};
use clawban_kit::ui::{EmptyState, ErrorState, LoadingState};
use rune::{El, FileDialogOptions, Tx, col, el};

use super::after_panic::AfterPanic;
use super::command::Command;
use super::state::{AppState, Phase};
use crate::startup::{Found, ImportRefused, Session, StartupError};

pub fn view(app: &AppState, theme: &Theme) -> El {
    match &app.phase {
        Phase::FirstLaunch { refused, .. } => first_launch(theme, refused.as_deref()),
        Phase::TakingOver(_) => {
            LoadingState::Spinner("Backing up and importing your boards…".to_owned()).build(theme)
        }
        Phase::Importing => LoadingState::Spinner("Importing your boards…".to_owned()).build(theme),
        Phase::Failed(why) => failed(theme, why),
        Phase::Ready(_) => no_board(app, theme),
    }
}

fn new_board() -> Button {
    Button::primary("New Board…")
        .key("new-board")
        .on_press(|app: &mut AppState, tx| app.run(Command::NewBoard, tx))
}

fn getting_started() -> Button {
    Button::secondary("Getting Started")
        .key("getting-started")
        .on_press(|app: &mut AppState, tx| app.run(Command::GettingStarted, tx))
}

fn empty() -> EmptyState {
    EmptyState::new(&icons::BOARD, "No board")
}

/// Every board is gone.
pub fn no_board(app: &AppState, theme: &Theme) -> El {
    if app.has_only_rex() {
        let title = if app.settings().rex.enabled {
            "Import Active Rex Sessions…"
        } else {
            "Use Rex Runtime…"
        };
        let rex = Button::primary(title)
            .key("use-rex")
            .on_press(|app: &mut AppState, tx| app.open_rex_offer(tx));
        return EmptyState::new(&icons::TERMINAL, "No board")
            .body("Enable Rex Runtime to import active Rex sessions into a \"Rex Sessions\" board, or create a board.")
            .action(rex)
            .action(new_board().tier(Tier::Secondary))
            .action(getting_started())
            .build(theme);
    }
    empty()
        .body("Make a board for chores, or link one to a Linear project.")
        .action(new_board())
        .action(getting_started())
        .build(theme)
}

fn first_launch(theme: &Theme, refused: Option<&str>) -> El {
    let import = Button::secondary("Import Boards…")
        .key("import-boards")
        .help("Choose the store.json in a copy of Clawban's data folder. The copy is only read.")
        .on_press(|_: &mut AppState, tx| choose_store(tx));
    let empty = empty()
        .body(
            "Make a board for chores, or link one to a Linear project. Or import a copy of the boards you have in Clawban.",
        )
        .action(new_board())
        .action(import)
        .action(getting_started())
        .build(theme);
    let refused = refused.map(|why| {
        el().w_full().center().py(14.0).child(
            theme
                .text(
                    format!("Nothing was imported: {why}"),
                    TypeRole::Body,
                    theme.p.red_text,
                )
                .role("alert")
                .max_w(460.0)
                .wrap(),
        )
    });
    col()
        .key("first-launch")
        .w_full()
        .h_full()
        .child(el().w_full().grow(1.0).min_h(0.0).child(empty))
        .children(refused)
}

fn failed(theme: &Theme, why: &StartupError) -> El {
    let retry = Button::primary("Try Again")
        .key("try-again")
        .on_press(AppState::open_again);
    let title = match why {
        StartupError::SwiftAppRuns => "The earlier Clawban is still open",
        StartupError::Secrets(_) => "Your saved keys couldn't be read",
        _ => "Your boards couldn't be opened",
    };
    ErrorState::new(title)
        .reason(sentence(&why.to_string()))
        .retry(retry)
        .build(theme)
}

/// An error's words, as a sentence of their own.
fn sentence(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().map(|c| c.to_uppercase().collect::<String>());
    let end = if words.ends_with('.') { "" } else { "." };
    format!("{}{}{end}", first.unwrap_or_default(), letters.as_str())
}

fn choose_store(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Choose the store.json in a copy of Clawban's data folder".to_owned(),
        ..FileDialogOptions::default()
    };
    tx.open_file(options, |app: &mut AppState, answer, tx| match answer {
        Ok(Some(store)) => app.import_store(store, tx),
        Ok(None) => {}
        Err(why) => app.warn(why.to_string(), tx),
    });
}

impl AppState {
    /// Imports a copy of the Swift app's boards on another thread, then opens them.
    pub fn import_store(&mut self, store: std::path::PathBuf, tx: &mut Tx) {
        let Phase::FirstLaunch { locked, .. } = &mut self.phase else {
            return;
        };
        let Some(locked) = locked.take() else { return };
        self.phase = Phase::Importing;
        let place = self.place.clone();
        let work = move || match place.import(&locked, &store) {
            Ok(()) => Imported::Opened(place.start(locked).map(Box::new)),
            Err(why) => Imported::Refused(locked, why),
        };
        let done = |app: &mut Self, imported: Imported, tx: &mut Tx| {
            app.enter(match imported {
                Imported::Opened(Ok(session)) => Phase::Ready(session),
                Imported::Opened(Err(why)) => Phase::Failed(why),
                Imported::Refused(locked, why) => Phase::FirstLaunch {
                    locked: Some(locked),
                    refused: Some(sentence(&why.to_string())),
                },
            });
            app.settle(tx);
            app.open_pending(tx);
        };
        self.in_background(work, done, tx);
    }

    /// Tries once more to open the boards.
    pub fn open_again(&mut self, tx: &mut Tx) {
        self.phase = Phase::Importing;
        let place = self.place.clone();
        self.in_background(
            move || place.open(),
            |app, found, tx| {
                app.enter(Phase::of(found));
                app.take_over(tx);
                app.settle(tx);
                app.open_pending(tx);
            },
            tx,
        );
    }

    /// Opens the link that came before there were boards.
    pub fn open_pending(&mut self, tx: &mut Tx) {
        if self.engine().is_some()
            && let Some(link) = self.pending.take()
        {
            self.run(Command::OpenLink(link), tx);
        }
    }
}

enum Imported {
    Opened(Result<Box<Session>, StartupError>),
    Refused(clawban_store::lock::LockedRoot, ImportRefused),
}

impl AfterPanic for Imported {
    fn after_panic() -> Self {
        // The lock went with the panic, so trying again takes it anew.
        Self::Opened(AfterPanic::after_panic())
    }
}

impl Phase {
    /// What to show for what is in the data folder.
    pub fn of(found: Result<Found, StartupError>) -> Self {
        match found {
            Ok(Found::Boards(session)) => Self::Ready(session),
            Ok(Found::Nothing(locked)) => Self::FirstLaunch {
                locked: Some(locked),
                refused: None,
            },
            Ok(Found::Swift(locked)) => Self::TakingOver(Some(locked)),
            Err(why) => Self::Failed(why),
        }
    }
}
