//! Linear: the sign-in, or an API key instead.

use clawban_domain::secrets::{Redacted, SecretKey};
use clawban_engine::engine::Engine;
use clawban_engine::ports::{Openable, PortError};
use clawban_kit::tokens::{MEDIUM, TypeRole};
use clawban_kit::ui::{Button, Field, icons, rule};
use rune::{El, TextEdit, Tx, el};

use super::catalog::Section;
use super::outside::{Outside, Refused};
use super::services::has;
use super::setup::done;
use super::{
    Shown, buttons, card, disclosure, form, load_all, look_up, outcome, state, unreadable,
};
use crate::shell::state::AppState;

const KEY_PAGE: &str = "https://linear.app/settings/account/security";

/// What is saved of Linear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Saved {
    pub signed_in: bool,
    pub has_key: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Busy {
    SigningIn,
    Checking,
}

#[derive(Default)]
pub(super) struct Linear {
    /// `None` until it was looked up; an error when the file of keys can't be read.
    pub saved: Option<Result<Saved, String>>,
    pub key: TextEdit,
    pub key_open: bool,
    pub busy: Option<Busy>,
    /// Which sign-in is waited for. Cancelling one makes its answer count for nothing.
    attempt: u64,
    pub result: Option<Result<String, Refused>>,
}

fn linear(app: &mut AppState) -> &mut Linear {
    &mut state(app).linear
}

fn read(engine: &Engine) -> Result<Saved, PortError> {
    Ok(Saved {
        signed_in: has(engine, SecretKey::LinearOAuthTokens)?,
        has_key: has(engine, SecretKey::LinearApiKey)?,
    })
}

pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let found = move |app: &mut AppState, saved: Result<Saved, PortError>, _: &mut Tx| {
        let linear = linear(app);
        if saved.is_ok_and(|saved| saved.has_key) {
            linear.key_open = true;
        }
    };
    let keep = move |app: &mut AppState, saved: Result<Saved, PortError>, tx: &mut Tx| {
        linear(app).saved = Some(saved.clone().map_err(|why| why.to_string()));
        found(app, saved, tx);
    };
    look_up(app, tx, move || read(&engine), keep);
}

pub(super) fn section(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let state = &shown.state.linear;
    let footer = "Signs in through Linear's MCP server (mcp.linear.app) in your browser: no API key to create. \
                  Linear's MCP server can't archive, so deleting a card cancels its issue; an API key archives it. The \
                  sign-in is used over an API key when both are set. Both are saved on this Mac in a file only you can \
                  read, so updates keep them.";
    let saved = match &state.saved {
        Some(Err(why)) => {
            let rows = [unreadable(theme, why, load_all)];
            return card(shown, Section::Linear, Some(footer), rows);
        }
        Some(Ok(saved)) => *saved,
        None => Saved::default(),
    };
    let is_known = state.saved.is_some();
    let mut rows = vec![sign_in_row(shown, saved, is_known, None), rule(theme)];
    let name = "Use a personal API key instead";
    rows.push(disclosure(
        theme,
        ("linear-key-open", name),
        state.key_open,
        None,
        |app, _| linear(app).key_open = !linear(app).key_open,
    ));
    if state.key_open {
        rows.extend(key_rows(shown, saved));
    }
    rows.extend(state.result.as_ref().map(|result| outcome(theme, result)));
    card(shown, Section::Linear, Some(footer), rows)
}

/// What the tour shows of it.
pub(super) fn setup(shown: &Shown<'_>, skip: El) -> Vec<El> {
    let theme = shown.theme;
    let state = &shown.state.linear;
    let saved = match &state.saved {
        Some(Err(why)) => return vec![unreadable(theme, why, load_all)],
        Some(Ok(saved)) => *saved,
        None => Saved::default(),
    };
    if saved.signed_in {
        return vec![done(theme, "Signed in with Linear")];
    }
    if saved.has_key {
        return vec![done(theme, "Linear API key saved")];
    }
    let mut rows = vec![
        sign_in_row(shown, saved, state.saved.is_some(), Some(skip)),
        form::note(theme, "Or paste a personal API key"),
    ];
    rows.extend(key_rows(shown, saved));
    rows.extend(state.result.as_ref().map(|result| outcome(theme, result)));
    rows
}

fn sign_in_row(shown: &Shown<'_>, saved: Saved, is_known: bool, beside: Option<El>) -> El {
    let theme = shown.theme;
    let busy = shown.state.linear.busy;
    if saved.signed_in {
        let mark = icons::named("checkmark.circle.fill");
        let said = form::marked(theme, mark, "Signed in with Linear", theme.p.green);
        let sign_out = Button::secondary("Sign Out")
            .key("linear-sign-out")
            .tint(theme.p.red_text)
            .on_press(|app: &mut AppState, tx| forget(app, SecretKey::LinearOAuthTokens, tx));
        return buttons([
            said.key("linear-signed-in").shrink().grow(1.0),
            sign_out.build(theme),
        ]);
    }
    let is_signing_in = busy == Some(Busy::SigningIn);
    let sign_in = Button::primary(if is_signing_in {
        "Waiting for Linear in your browser…"
    } else {
        "Sign in with Linear"
    });
    let sign_in = sign_in
        .key("linear-sign-in")
        .busy(is_signing_in)
        .disabled(!is_known || busy.is_some())
        .on_press(sign_in_now);
    let cancel = is_signing_in.then(|| {
        Button::secondary("Cancel")
            .key("linear-cancel")
            .on_press(|app: &mut AppState, _| {
                let linear = linear(app);
                linear.attempt += 1;
                linear.busy = None;
                linear.result = None;
            })
            .build(theme)
    });
    let all = std::iter::once(sign_in.build(theme)).chain(cancel);
    buttons(all.chain(beside))
}

fn key_rows(shown: &Shown<'_>, saved: Saved) -> Vec<El> {
    let theme = shown.theme;
    let state = &shown.state.linear;
    let field = Field::new("Linear API key", &state.key)
        .placeholder(if saved.has_key {
            "Saved — type to replace"
        } else {
            "lin_api_…"
        })
        .role(TypeRole::Mono)
        .weight(MEDIUM)
        .secure()
        .key("linear-key")
        .on_edit(|app: &mut AppState| &mut linear(app).key)
        .on_submit(save_and_test);
    let test = Button::secondary("Save & Test")
        .key("linear-test")
        .busy(state.busy == Some(Busy::Checking))
        .disabled(state.key.text.trim().is_empty() || state.busy.is_some())
        .on_press(save_and_test);
    let remove = saved.has_key.then(|| {
        Button::secondary("Remove Key")
            .key("linear-remove-key")
            .tint(theme.p.red_text)
            .on_press(|app: &mut AppState, tx| forget(app, SecretKey::LinearApiKey, tx))
            .build(theme)
    });
    let page = Button::secondary("Open Linear API settings")
        .key("linear-key-page")
        .on_press(|app: &mut AppState, tx| open_page(app, KEY_PAGE, tx));
    let left = std::iter::once(test.build(theme)).chain(remove);
    let right = [el().grow(1.0), page.build(theme)];
    vec![field.build(theme), buttons(left.chain(right))]
}

pub(super) fn open_page(app: &mut AppState, page: &str, tx: &mut Tx) {
    let link = Openable::Url(page.to_owned());
    let opened = app.engine().map(|e| e.ports().opener.open(&link));
    if let Some(Err(why)) = opened {
        app.warn(why.to_string(), tx);
    }
}

fn save_and_test(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    let linear = linear(app);
    let key = linear.key.text.trim().to_owned();
    if key.is_empty() || linear.busy.is_some() {
        return;
    }
    linear.busy = Some(Busy::Checking);
    linear.result = None;
    let done = |app: &mut AppState, name: Result<String, Refused>, tx: &mut Tx| {
        let linear = self::linear(app);
        linear.busy = None;
        if name.is_ok() {
            linear.key = TextEdit::new("");
        }
        connected(app, name, tx);
    };
    look_up(app, tx, move || outside.try_linear_key(&engine, &key), done);
}

/// Shows how it went. With a new connection everything that waits for Linear goes on.
fn connected(app: &mut AppState, name: Result<String, Refused>, tx: &mut Tx) {
    let is_connected = name.is_ok();
    linear(app).result = Some(name.map(|name| format!("Connected as {name}")));
    if !is_connected {
        return;
    }
    if let Some(desk) = app.engine().and_then(Engine::services) {
        desk.syncer.sync_now();
    }
    app.refresh_integrations();
    load(app, tx);
}

fn sign_in_now(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    let linear = linear(app);
    linear.attempt += 1;
    let attempt = linear.attempt;
    linear.busy = Some(Busy::SigningIn);
    linear.result = None;
    let saver = engine.clone();
    let done = move |app: &mut AppState,
                     tokens: Result<(Redacted<String>, String), Refused>,
                     tx: &mut Tx| {
        if self::linear(app).attempt != attempt {
            return;
        }
        // A file this small is saved at once.
        let name = tokens.and_then(|(tokens, name)| {
            let secrets = &saver.ports().secrets;
            let saved = secrets.save(SecretKey::LinearOAuthTokens, Some(&tokens));
            saved.map(|()| name).map_err(Refused::because)
        });
        self::linear(app).busy = None;
        connected(app, name, tx);
    };
    look_up(app, tx, move || outside.sign_in(&engine), done);
}

/// Forgets a key on this Mac. Linear isn't told.
fn forget(app: &mut AppState, key: SecretKey, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let done = |app: &mut AppState, removed: Result<(), PortError>, tx: &mut Tx| {
        let linear = linear(app);
        linear.result = removed.err().map(|why| Err(Refused::because(why)));
        app.refresh_integrations();
        load(app, tx);
    };
    look_up(
        app,
        tx,
        move || engine.ports().secrets.save(key, None),
        done,
    );
}
