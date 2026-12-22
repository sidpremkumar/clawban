//! The list's states, for `--scene` and goldens.

use std::sync::Arc;

use clawban_domain::pr::PrState;
use clawban_domain::pr::list::PrFilter;
use rune::TextEdit;

use super::fixtures::demo;
use super::github::{Ask, Pulls, Reading, Trouble};
use crate::screens::Scene;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("prs/all", all),
    ("prs/picker", picker),
    ("prs/hover", hover),
    ("prs/none-open", none_open),
    ("prs/no-match", no_match),
    ("prs/loading", loading),
    ("prs/no-gh", no_gh),
    ("prs/signed-out", signed_out),
    ("prs/rate-limited", rate_limited),
    ("prs/offline", offline),
    ("prs/failed", failed),
];

/// Always gives the same.
pub struct Fixed(pub Reading);

impl Pulls for Fixed {
    fn read(&self, _: &Ask) -> Reading {
        self.0.clone()
    }
}

fn with(app: &mut AppState, reading: Reading) {
    app.show_route(Route::Prs);
    app.prs_mut().source = Some(Arc::new(Fixed(reading)));
}

fn all(app: &mut AppState) {
    with(app, demo());
    app.prs_mut().filter = PrFilter::All;
}

fn picker(app: &mut AppState) {
    with(app, demo());
    app.prs_mut().scene = Some(|prs| prs.picking = true);
}

fn hover(app: &mut AppState) {
    with(app, demo());
    app.prs_mut().scene = Some(|prs| {
        prs.hovered = Some("https://github.com/demo/trailhead/pull/37".to_owned());
    });
}

/// Every one of the repo is merged.
fn none_open(app: &mut AppState) {
    let mut reading = demo();
    for repo in &mut reading.repos {
        let mut pulls = std::mem::take(&mut repo.pulls);
        pulls.iter_mut().for_each(|pr| pr.state = PrState::Merged);
        reading.linked.extend(pulls);
    }
    with(app, reading);
}

fn no_match(app: &mut AppState) {
    with(app, demo());
    app.prs_mut().query = TextEdit::new("snow depth");
}

/// The answer never comes.
fn loading(app: &mut AppState) {
    with(app, demo());
    app.prs_mut().is_reading = true;
}

fn trouble(app: &mut AppState, why: Trouble) {
    let trouble = Some(why);
    with(
        app,
        Reading {
            trouble,
            ..Reading::default()
        },
    );
}

fn no_gh(app: &mut AppState) {
    trouble(app, Trouble::NoGh);
}

fn signed_out(app: &mut AppState) {
    trouble(app, Trouble::SignedOut);
}

/// What was read before stays.
fn rate_limited(app: &mut AppState) {
    let until = app.now() + clawban_domain::time::Span::minutes(25);
    let trouble = Some(Trouble::RateLimited { until });
    with(app, Reading { trouble, ..demo() });
}

fn offline(app: &mut AppState) {
    trouble(app, Trouble::Offline);
}

/// GitHub refused, and no card has a pull request.
fn failed(app: &mut AppState) {
    trouble(
        app,
        Trouble::Other("GitHub has nothing there, or you can't see it.".to_owned()),
    );
    app.prs_mut().ignores_cards = true;
}
