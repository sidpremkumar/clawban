//! T3 Code: whether it is there, and the token Clawban changes its threads with.

use clawban_engine::engine::Engine;
use clawban_integrations::t3::server::Connection;
use clawban_kit::tokens::{MEDIUM, TypeRole};
use clawban_kit::ui::{Button, mono_badge, rule};
use rune::{El, Tx, row};

use super::catalog::Section;
use super::outside::{Outside, Refused};
use super::services::{Control, T3Facts};
use super::{Shown, card, disclosure, form, look_up, models, state, unreadable};
use crate::shell::state::AppState;

#[derive(Default)]
pub(super) struct T3 {
    /// `None` until it was looked up.
    pub facts: Option<T3Facts>,
    is_connecting: bool,
    pub refused: Option<Refused>,
    /// The part of a T3 that isn't installed is open.
    is_open: bool,
}

/// On a Mac with only Rex, T3's part is folded and its models are left out.
pub(super) const fn is_folded(is_installed: bool, has_rex: bool) -> bool {
    !is_installed && has_rex
}

pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    look_up(
        app,
        tx,
        move || outside.t3_facts(&engine),
        |app, facts, _| state(app).t3.facts = Some(facts),
    );
}

pub(super) fn cards(shown: &Shown<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let state = &shown.state.t3;
    let facts = state.facts.as_ref();
    let is_missing = facts.is_some_and(|facts| !facts.found.is_installed);
    if !is_folded(!is_missing, shown.settings.rex.enabled) {
        let rows = rows(shown, facts);
        return vec![
            card(shown, Section::T3, None, rows),
            models::section(shown, layer),
        ];
    }
    let mut all = vec![disclosure(
        shown.theme,
        ("t3-not-installed", "T3 Code (not installed)"),
        state.is_open,
        None,
        |app, _| {
            let t3 = &mut self::state(app).t3;
            t3.is_open = !t3.is_open;
        },
    )];
    if state.is_open {
        all.extend(rows(shown, facts));
    }
    vec![card(shown, Section::T3, None, all)]
}

fn rows(shown: &Shown<'_>, facts: Option<&T3Facts>) -> Vec<El> {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let found = facts.map(|facts| &facts.found);
    let is_installed = found.is_some_and(|found| found.is_installed);
    let said = |words: &str, color| {
        let font = theme.t.font_weight(TypeRole::Meta, MEDIUM);
        theme.styled(words, font, color)
    };
    let cli = match found {
        None => "Checking…",
        Some(found) if found.is_installed => "~/.t3/bin/t3",
        Some(_) => "Not found",
    };
    let projects = found.map_or(0, |found| found.projects.len());
    let (status, color) = match found {
        None => ("Checking…", p.text_dim),
        Some(found) if !found.is_installed => ("Not installed", p.amber_text),
        Some(found) if found.error.is_some() => {
            ("Not reachable — is T3 Code running?", p.amber_text)
        }
        Some(_) => ("OK", p.green),
    };
    let mut rows = vec![
        form::labelled(theme, "CLI", mono_badge(theme, cli, None)),
        form::labelled(
            theme,
            "Projects",
            mono_badge(theme, projects.to_string(), None),
        ),
        form::labelled(theme, "Status", said(status, color).key("t3-status")),
        rule(theme),
    ];
    if let Some(why) = facts.and_then(|facts| facts.trouble.as_deref()) {
        rows.push(unreadable(theme, why, load));
        return rows;
    }
    let control = facts.map(|facts| facts.control);
    let (words, color) = match control {
        None => ("Checking…", p.text_dim),
        Some(Control::Unavailable) => ("Unavailable", p.text_dim),
        Some(Control::NotAsked) => ("Connected (not checked in this build)", p.text_dim),
        Some(Control::Known(Connection::Connected)) => ("Connected", p.green),
        Some(Control::Known(other)) => (other.label(), p.text_dim),
    };
    let is_connecting = shown.state.t3.is_connecting;
    let has_token = facts.is_some_and(|facts| facts.has_token);
    let label = match control {
        Some(Control::Known(Connection::TokenRejected | Connection::ReadOnly)) => Some("Reconnect"),
        Some(_) if !has_token => Some("Connect"),
        _ => None,
    };
    let connect = label.map(|label| {
        Button::secondary(label)
            .key("connect-t3")
            .busy(is_connecting)
            .disabled(is_connecting || !is_installed)
            .on_press(connect)
            .build(theme)
    });
    let disconnect = has_token.then(|| {
        Button::secondary("Disconnect")
            .key("disconnect-t3")
            .tint(p.red_text)
            .disabled(is_connecting)
            .on_press(disconnect)
            .build(theme)
    });
    let control = row()
        .center_y()
        .gap(8.0)
        .child(said(words, color).key("t3-control"))
        .children(connect)
        .children(disconnect);
    rows.push(form::labelled(theme, "Thread control", control));
    rows.extend(
        (shown.state.t3.refused.as_ref()).map(|why| form::refusal(theme, why).key("t3-refused")),
    );
    rows.push(form::note(
        theme,
        "Thread control lets Clawban settle T3 threads. It uses a T3 session limited to reading and operating threads. \
         Disconnect forgets it here; revoke it in T3 or with `t3 auth session revoke`.",
    ));
    rows
}

fn connect(app: &mut AppState, tx: &mut Tx) {
    ask(app, tx, Outside::connect_t3);
}

fn disconnect(app: &mut AppState, tx: &mut Tx) {
    ask(app, tx, Outside::disconnect_t3);
}

/// Changes whether Clawban is connected, away from the window, and looks again.
fn ask(app: &mut AppState, tx: &mut Tx, act: fn(&Outside, &Engine) -> Result<(), Refused>) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    let t3 = &mut state(app).t3;
    t3.is_connecting = true;
    t3.refused = None;
    let done = |app: &mut AppState, asked: Result<(), Refused>, tx: &mut Tx| {
        let t3 = &mut state(app).t3;
        t3.is_connecting = false;
        t3.refused = asked.err();
        app.refresh_integrations();
        load(app, tx);
    };
    look_up(app, tx, move || act(&outside, &engine), done);
}
