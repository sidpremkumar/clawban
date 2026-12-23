//! The sheet's states, for `--scene` and goldens.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::workspace::RexWorkspace;
use clawban_kit::composer::Attachment;
use rune::TextEdit;

use super::state::{Added, NewSession, Picker, Projects};
use crate::screens::Scene;
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("quick_task/prompt", prompt),
    ("quick_task/skills", skills),
    ("quick_task/models", models),
    ("quick_task/duplicate", duplicate),
    ("quick_task/ticket", ticket),
    ("quick_task/files", files),
    ("quick_task/no-projects", no_projects),
    ("quick_task/no-t3", no_t3),
    ("quick_task/loading", loading),
    ("quick_task/rex", rex),
];

/// Opens the sheet and has `change` made once it is up, after what it does as it opens.
fn open(app: &mut AppState, change: fn(&mut NewSession)) {
    app.sheet = Some(Sheet {
        route: Route::QuickTask,
        about: app.selected.map_or(About::Nothing, About::Board),
    });
    app.new_session_mut().scene = Some(change);
}

const ASK: &str = "Show the snow depth on the trail page";

fn prompt(app: &mut AppState) {
    open(app, |new| new.draft.set(ASK));
}

fn skills(app: &mut AppState) {
    open(app, |new| new.draft.set("/re"));
}

fn models(app: &mut AppState) {
    open(app, |new| {
        new.draft.set(ASK);
        new.model.clone_from(&new.default_model);
        new.open = Some(Picker::Model);
    });
}

/// A title close to a session that is under way.
fn duplicate(app: &mut AppState) {
    open(app, |new| new.draft.set("Save trails to a wishlist"));
}

/// A ticket that no card has yet.
fn ticket(app: &mut AppState) {
    open(app, |new| {
        new.draft
            .set("Fix TRL-301: the chart jumps on short trails");
    });
}

fn files(app: &mut AppState) {
    open(app, |new| {
        new.files = ["screenshot.png", "trail.gpx"]
            .map(|name| Added {
                path: format!("/demo/{name}").into(),
                shown: Attachment {
                    name: name.to_owned(),
                    picture: None,
                    is_image: name.ends_with("png"),
                },
            })
            .into();
        // They are the scene's own.
        new.started = true;
    });
}

fn without_projects(new: &mut NewSession, projects: Projects) {
    new.projects = projects;
    new.t3 = None;
    new.default_model = None;
    new.providers = Vec::new();
    new.skills = std::rc::Rc::default();
}

fn no_projects(app: &mut AppState) {
    open(app, |new| {
        without_projects(new, Projects::Found(Vec::new()))
    });
}

fn no_t3(app: &mut AppState) {
    open(app, |new| without_projects(new, Projects::NoT3));
}

fn loading(app: &mut AppState) {
    open(app, |new| without_projects(new, Projects::Loading));
}

fn rex(app: &mut AppState) {
    open(app, |new| {
        new.runtime = RuntimeKind::Rex;
        new.rex = Some(RexWorkspace::new("/demo/trailhead"));
        new.rex_model = TextEdit::new("not a model");
        new.draft.set(ASK);
    });
}
