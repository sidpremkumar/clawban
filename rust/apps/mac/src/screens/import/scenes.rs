//! The import sheets in each of their states, over the demo's board.

use clawban_integrations::linear::due_today::Missing;
use rune::TextEdit;

use super::rex::Found as RexFound;
use super::{ImportState, state};
use crate::screens::Scene;
use crate::screens::settings::fixtures;
use crate::screens::settings::outside::{Refused, Threads};
use crate::shell::route::{About, ImportSource, Route, Sheet};
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("import/linear", |app| {
        linear(app, |state| state.linear.query = TextEdit::new("TRL-301"));
    }),
    ("import/linear-results", |app| {
        linear(app, |state| {
            searched(state, "trail");
            state.linear.hits = fixtures::search("trail");
        });
    }),
    ("import/linear-none", |app| {
        linear(app, |state| searched(state, "no such ticket"));
    }),
    ("import/linear-not-connected", |app| {
        linear(app, |state| state.linear.connected = Some(Ok(false)));
    }),
    ("import/linear-dry-run", |app| {
        linear(app, |state| {
            state.linear.query = TextEdit::new("TRL-301");
            state.linear.error = Some(Refused::dry_run("fetch TRL-301 from Linear"));
        });
    }),
    ("import/keys-unreadable", |app| {
        linear(app, |state| {
            let why = "secrets.json isn't valid at line 3, column 1. Correct it or delete it, then try again.";
            state.linear.connected = Some(Err(Refused::because(why)));
        });
    }),
    ("import/t3", |app| t3(app, Some(fixtures::threads()))),
    ("import/t3-loading", |app| {
        fill(app, ImportSource::T3, |_| {})
    }),
    ("import/t3-empty", |app| {
        let threads = Vec::new();
        t3(
            app,
            Some(Threads {
                threads,
                ..fixtures::threads()
            }),
        );
    }),
    ("import/t3-no-cli", |app| t3(app, None)),
    ("import/t3-partial", |app| {
        let errors = vec!["website: T3 took too long to answer".to_owned()];
        t3(
            app,
            Some(Threads {
                errors,
                ..fixtures::threads()
            }),
        );
    }),
    ("import/rex", |app| {
        rex(app, false, RexFound::Panes(fixtures::panes()))
    }),
    ("import/rex-onboarding", |app| {
        rex(app, true, RexFound::Panes(fixtures::panes()));
    }),
    ("import/rex-empty", |app| {
        rex(app, false, RexFound::Panes(Vec::new()))
    }),
    ("import/rex-failed", |app| {
        let why = Refused::because("Rex isn't running. Open Rex.app, then try again.");
        rex(app, false, RexFound::Failed(why));
    }),
    ("import/due", |app| due(app, Ok(missing()))),
    ("import/due-loading", |app| {
        fill(app, ImportSource::DueToday, |_| {})
    }),
    ("import/due-none", |app| due(app, Ok(Vec::new()))),
    ("import/due-partial", |app| {
        due(app, Ok(missing().split_off(2)));
        state(app).due.error = Some("Added TRL-301, TRL-302. Not added: TRL-303.".to_owned());
    }),
    ("import/due-dry-run", |app| {
        due(
            app,
            Err(Refused::dry_run("ask Linear for the tickets due Jul 14")),
        );
    }),
];

fn fill(app: &mut AppState, source: ImportSource, fill: impl FnOnce(&mut ImportState)) {
    let about = About::Import {
        source,
        column: None,
    };
    let route = Route::Import;
    app.sheet = Some(Sheet {
        route,
        about: about.clone(),
    });
    let state = state(app);
    *state = ImportState {
        of: Some(about),
        ..ImportState::default()
    };
    fill(state);
}

fn linear(app: &mut AppState, more: fn(&mut ImportState)) {
    fill(app, ImportSource::Linear, |state| {
        state.linear.connected = Some(Ok(true));
        more(state);
    });
}

fn t3(app: &mut AppState, threads: Option<Threads>) {
    fill(app, ImportSource::T3, |state| state.t3.take(threads));
}

fn rex(app: &mut AppState, onboarding: bool, found: RexFound) {
    fill(app, ImportSource::Rex, |state| {
        state.rex.onboarding = onboarding;
        state.rex.found = found;
    });
}

fn due(app: &mut AppState, found: Result<Vec<Missing>, Refused>) {
    fill(app, ImportSource::DueToday, |state| state.due.take(found));
}

fn searched(state: &mut ImportState, term: &str) {
    state.linear.query = TextEdit::new(term);
    term.clone_into(&mut state.linear.searched);
}

/// Two new tickets and one the user deleted.
fn missing() -> Vec<Missing> {
    let issues = fixtures::due().into_iter().enumerate();
    let missing = issues.map(|(at, issue)| Missing {
        issue,
        was_removed: at == 2,
    });
    missing.collect()
}
