//! Grafana: where it is and the token canvases read it with.

use clawban_domain::secrets::SecretKey;
use clawban_engine::ports::PortError;
use clawban_integrations::grafana::normalized_url;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, Field};
use rune::{El, TextEdit, Tx};

use super::catalog::Section;
use super::outside::{Outside, Refused};
use super::services::has;
use super::{Shown, buttons, card, form, load_all, look_up, outcome, state, texts, unreadable};
use crate::shell::state::AppState;

#[derive(Default)]
pub(super) struct Grafana {
    /// `None` until it was looked up; an error when the file of keys can't be read.
    pub has_token: Option<Result<bool, String>>,
    pub token: TextEdit,
    pub is_checking: bool,
    pub result: Option<Result<String, Refused>>,
}

fn grafana(app: &mut AppState) -> &mut Grafana {
    &mut state(app).grafana
}

pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let found = |app: &mut AppState, has: Result<bool, PortError>, _: &mut Tx| {
        grafana(app).has_token = Some(has.map_err(|why| why.to_string()));
    };
    look_up(
        app,
        tx,
        move || has(&engine, SecretKey::GrafanaToken),
        found,
    );
}

pub(super) fn section(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let state = &shown.state.grafana;
    let footer = "A data source for the canvases the captain and mates draw: they can chart Prometheus and ClickHouse \
                  queries live. Create a service account with the Viewer role in Grafana → Administration → Service \
                  accounts and paste its token. It is saved on this Mac in a file only you can read; neither the \
                  captain nor the mates ever see it, they only name queries Clawban runs. Logs and SQL databases are \
                  not queryable.";
    let url = &shown.state.texts.grafana.edit;
    let address = Field::new("Grafana URL", url)
        .placeholder("https://grafana.example.com")
        .role(TypeRole::Mono)
        .key("grafana-url")
        .on_edit(|app: &mut AppState| &mut self::state(app).texts.grafana.edit)
        .build(theme);
    let mut rows = vec![
        form::titled(theme, "URL", address),
        texts::watch("grafana-url", url),
    ];
    let has_token = match &state.has_token {
        Some(Err(why)) => {
            rows.push(unreadable(theme, why, load_all));
            return card(shown, Section::Grafana, Some(footer), rows);
        }
        Some(Ok(has)) => *has,
        None => false,
    };
    let token = Field::new("Service-account token", &state.token)
        .placeholder(if has_token {
            "Saved — type to replace"
        } else {
            "glsa_…"
        })
        .role(TypeRole::Mono)
        .secure()
        .key("grafana-token")
        .on_edit(|app: &mut AppState| &mut grafana(app).token)
        .on_submit(save_and_test);
    rows.push(form::titled(
        theme,
        "Service-account token",
        token.build(theme),
    ));
    let is_ready = is_ready(&url.text, &state.token.text, has_token);
    let test = Button::secondary("Save & Test")
        .key("grafana-test")
        .busy(state.is_checking)
        .disabled(state.is_checking || !is_ready)
        .on_press(save_and_test);
    let remove = has_token.then(|| {
        Button::secondary("Remove Token")
            .key("grafana-remove")
            .tint(theme.p.red_text)
            .on_press(forget)
            .build(theme)
    });
    rows.push(buttons(std::iter::once(test.build(theme)).chain(remove)));
    rows.extend(state.result.as_ref().map(|result| outcome(theme, result)));
    card(shown, Section::Grafana, Some(footer), rows)
}

fn is_ready(url: &str, token: &str, has_token: bool) -> bool {
    normalized_url(url).is_some() && (has_token || !token.trim().is_empty())
}

fn save_and_test(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    texts::save(app, tx);
    let outside = Outside::of(app);
    let url = state(app).texts.grafana.edit.text.clone();
    let grafana = grafana(app);
    let token = grafana.token.text.clone();
    let has_token = matches!(grafana.has_token, Some(Ok(true)));
    if grafana.is_checking || !is_ready(&url, &token, has_token) {
        return;
    }
    grafana.is_checking = true;
    grafana.result = None;
    let done = |app: &mut AppState, said: Result<String, Refused>, tx: &mut Tx| {
        let grafana = self::grafana(app);
        grafana.is_checking = false;
        if said.is_ok() {
            grafana.token = TextEdit::new("");
        }
        grafana.result = Some(said);
        app.refresh_integrations();
        load(app, tx);
    };
    look_up(
        app,
        tx,
        move || outside.try_grafana(&engine, &url, &token),
        done,
    );
}

fn forget(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let done = |app: &mut AppState, removed: Result<(), PortError>, tx: &mut Tx| {
        let grafana = grafana(app);
        grafana.token = TextEdit::new("");
        grafana.result = removed.err().map(|why| Err(Refused::because(why)));
        app.refresh_integrations();
        load(app, tx);
    };
    let remove = move || engine.ports().secrets.save(SecretKey::GrafanaToken, None);
    look_up(app, tx, remove, done);
}
