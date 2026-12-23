//! Hex (<https://anoma.ly/hex/>): local voice dictation and `hex mcp` registration.

use clawban_engine::ports::{AgentCli, Openable};
use clawban_integrations::hex::mcp::{McpStatus, json_snippet, toml_snippet};
use clawban_integrations::hex::{DOCS_URL, HexError, HexProbe, INSTALL_COMMAND, LINK_COMMAND};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{Button, LoadingState, icons, rule};
use clawban_store::settings::HexSettings;
use rune::{El, Tx, col, el, row};

use super::catalog::Section;
use super::group::change;
use super::outside::{Outside, Refused};
use super::services::{HexFacts, short};
use super::{Shown, buttons, card, disclosure, failed, form, look_up, outcome, state};
use crate::shell::state::AppState;

const DEMO_BIN: &str = "/opt/homebrew/bin/hex";

#[derive(Default)]
pub(super) struct Hex {
    /// `None` while Hex is off or until the first probe answers.
    pub facts: Option<HexFacts>,
    pub is_probing: bool,
    probe: u64,
    busy: Option<AgentCli>,
    pub result: Option<Result<String, Refused>>,
    pub snippets_open: bool,
}

fn hex(app: &mut AppState) -> &mut Hex {
    &mut state(app).hex
}

const fn cli_id(cli: AgentCli) -> &'static str {
    match cli {
        AgentCli::Claude => "claude",
        AgentCli::Codex => "codex",
        AgentCli::Agy => "agy",
    }
}

/// Probes Hex and its MCP registration off the UI thread. Does nothing while Hex is off.
pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let is_on = app.settings().hex.enabled;
    let outside = Outside::of(app);
    let state = hex(app);
    state.probe += 1;
    state.is_probing = is_on;
    if !is_on {
        state.facts = None;
        state.result = None;
        return;
    }
    let probe = state.probe;
    let done = move |app: &mut AppState, found: HexFacts, _: &mut Tx| {
        let state = hex(app);
        if state.probe == probe {
            state.facts = Some(found);
            state.is_probing = false;
        }
    };
    look_up(app, tx, move || outside.hex_facts(), done);
}

pub(super) fn section(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let is_on = shown.settings.hex.enabled;
    let state = &shown.state.hex;
    let enable = form::toggle(theme, "hex-enabled", "Enable Hex", is_on, |app, tx| {
        change(app, tx, |g: &mut HexSettings| g.enabled = !g.enabled);
        load(app, tx);
        app.refresh_integrations();
    });

    let footer = "Private, local voice dictation and no-bot meeting transcription (anoma.ly/hex). \
                  Adds a microphone button to Captain chat and New Session composers, and registers \
                  `hex mcp` so your coding agents can read local meeting transcripts.";

    if !is_on {
        let open_site = Button::secondary("Get Hex (anoma.ly/hex)")
            .key("hex-open-site")
            .on_press(|app: &mut AppState, tx| open_docs(app, tx))
            .build(theme);
        return card(
            shown,
            Section::Hex,
            Some(footer),
            [enable, buttons([open_site])],
        );
    }

    let refresh = Button::secondary("Refresh")
        .key("hex-refresh")
        .help("Re-check Hex CLI, running status, and MCP registration")
        .busy(state.is_probing)
        .disabled(state.is_probing)
        .on_press(load)
        .build(theme);
    let header_row = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(el().grow(1.0).child(enable))
        .child(refresh);

    let mut rows = vec![header_row, rule(theme)];

    let Some(facts) = &state.facts else {
        if state.is_probing {
            let checking =
                LoadingState::Spinner("Checking Hex CLI and status…".to_owned()).build(theme);
            rows.push(el().w_full().h(28.0).child(checking));
        }
        return card(shown, Section::Hex, Some(footer), rows);
    };

    rows.extend(status_rows(shown, &facts.probe));

    if let Some(binary) = &facts.probe.binary {
        let bin_str = binary.to_string_lossy().into_owned();
        let path = theme
            .text(short(&bin_str), TypeRole::Mono, theme.p.text_dim)
            .key("hex-binary-path")
            .wrap()
            .selectable(true)
            .shrink();
        rows.push(form::labelled(theme, "CLI", path));
        rows.push(rule(theme));
        rows.push(small_heading(theme, "hex mcp (meetings & transcripts)"));
        rows.extend(
            facts
                .clis
                .iter()
                .map(|(cli, status)| cli_row(shown, *cli, status)),
        );
        rows.extend(state.result.as_ref().map(|result| outcome(theme, result)));
        rows.push(rule(theme));
        rows.push(disclosure(
            theme,
            ("hex-snippets", "Manual MCP config"),
            state.snippets_open,
            None,
            |app, _| hex(app).snippets_open = !hex(app).snippets_open,
        ));
        if state.snippets_open {
            rows.push(snippet(
                shown,
                ("hex-codex", "Codex (~/.codex/config.toml)"),
                toml_snippet(&bin_str),
            ));
            rows.push(snippet(
                shown,
                ("hex-json", "Other MCP clients (JSON)"),
                json_snippet(&bin_str),
            ));
        }
    } else {
        rows.push(rule(theme));
        rows.push(snippet(
            shown,
            ("hex-install", "Install with Homebrew"),
            INSTALL_COMMAND.to_owned(),
        ));
        rows.push(snippet(
            shown,
            ("hex-link", "Or link an existing Hex.app"),
            LINK_COMMAND.to_owned(),
        ));
        let open_site = Button::secondary("Open anoma.ly/hex")
            .key("hex-open-site")
            .on_press(|app: &mut AppState, tx| open_docs(app, tx))
            .build(theme);
        rows.push(buttons([open_site]));
    }

    card(shown, Section::Hex, Some(footer), rows)
}

fn status_rows(shown: &Shown<'_>, probe: &HexProbe) -> Vec<El> {
    let theme = shown.theme;
    let p = &theme.p;
    let mut rows = Vec::new();
    match &probe.status {
        Ok(live) if live.is_ready() => {
            let mut parts = Vec::new();
            if let Some(ver) = &probe.version {
                parts.push(format!("Hex {ver}"));
            } else {
                parts.push("Hex running".to_owned());
            }
            if let Some(model) = live.model_label() {
                parts.push(model.to_owned());
            }
            if live.meetings_enabled {
                parts.push("Meetings on".to_owned());
            }
            let text = parts.join(" · ");
            rows.push(
                form::marked(theme, icons::named("checkmark.circle.fill"), &text, p.green)
                    .key("hex-status-ok")
                    .role("status"),
            );
        }
        Ok(live) => {
            let why = if !live.permissions_ready {
                "Hex is running, but microphone or accessibility permissions still need setup in Hex.app."
            } else if !live.model_installed {
                "Hex is running, but no speech model is downloaded yet. Download one in Hex.app."
            } else {
                "Hex is running, but its listener is stopped."
            };
            rows.push(
                form::marked(
                    theme,
                    icons::named("exclamationmark.triangle.fill"),
                    why,
                    p.amber_text,
                )
                .key("hex-status-setup")
                .role("status"),
            );
        }
        Err(HexError::NotInstalled) => {
            rows.push(
                form::marked(
                    theme,
                    icons::named("exclamationmark.triangle.fill"),
                    "Hex CLI wasn't found in trusted directories or /Applications/Hex.app.",
                    p.amber_text,
                )
                .key("hex-status-missing")
                .role("status"),
            );
        }
        Err(HexError::NotRunning) => {
            let text = match &probe.version {
                Some(ver) => format!(
                    "Hex {ver} is installed, but Hex.app isn't running. Open Hex.app to dictate; `hex mcp` works either way."
                ),
                None => "Hex is installed, but Hex.app isn't running. Open Hex.app to dictate; `hex mcp` works either way.".to_owned(),
            };
            rows.push(
                form::marked(
                    theme,
                    icons::named("exclamationmark.triangle.fill"),
                    &text,
                    p.amber_text,
                )
                .key("hex-status-not-running")
                .role("status"),
            );
        }
        Err(other) => {
            rows.push(failed(theme, &other.to_string()).key("hex-status-error"));
        }
    }
    rows
}

fn cli_row(shown: &Shown<'_>, cli: AgentCli, status: &Result<McpStatus, String>) -> El {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let busy = shown.state.hex.busy;
    let (words, color) = match status {
        Ok(McpStatus::Registered) => ("Added", p.green),
        Ok(McpStatus::NotRegistered) => ("Not added", p.text_dim),
        Ok(McpStatus::Outdated) => ("Points elsewhere", p.amber_text),
        Ok(McpStatus::NotInstalled) => ("Not installed", p.text_dim),
        Err(_) => ("Unavailable", p.text_dim),
    };
    let label = match status {
        Ok(McpStatus::Registered) => format!("Remove from {}", cli.name()),
        Ok(McpStatus::Outdated) => format!("Repair in {}", cli.name()),
        _ => format!("Add to {}", cli.name()),
    };
    let adds = !matches!(status, Ok(McpStatus::Registered));
    let button = if cli == AgentCli::Claude && adds {
        Button::primary(label)
    } else {
        Button::secondary(label)
    };
    let button = button
        .key(format!("hex-mcp-{}", cli_id(cli)))
        .busy(busy == Some(cli))
        .disabled(busy.is_some() || matches!(status, Ok(McpStatus::NotInstalled) | Err(_)))
        .on_press(move |app: &mut AppState, tx| register(app, cli, adds, tx));
    let state_label = theme.text(words, TypeRole::Meta, color);
    let line = buttons([button.build(theme), el().grow(1.0), state_label]);
    let why = status.as_ref().err().map(|why| failed(theme, why));
    col()
        .key(format!("hex-cli-{}", cli_id(cli)))
        .w_full()
        .gap(4.0)
        .child(line)
        .children(why)
}

fn register(app: &mut AppState, cli: AgentCli, adds: bool, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    let state = hex(app);
    state.busy = Some(cli);
    state.result = None;
    let work = move || outside.set_hex_mcp(&engine, cli, adds);
    let done = move |app: &mut AppState, changed: Result<(), Refused>, tx: &mut Tx| {
        let state = hex(app);
        state.busy = None;
        let said = if adds {
            "Added Hex MCP to"
        } else {
            "Removed Hex MCP from"
        };
        state.result = Some(changed.map(|()| format!("{said} {}", cli.name())));
        load(app, tx);
    };
    look_up(app, tx, work, done);
}

fn open_docs(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine() else {
        return;
    };
    if let Err(why) = engine
        .ports()
        .opener
        .open(&Openable::Url(DOCS_URL.to_owned()))
    {
        app.warn(why.to_string(), tx);
    }
}

fn small_heading(theme: &Theme, words: &str) -> El {
    let font = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    theme.styled(words, font, theme.p.text_dim)
}

fn snippet(shown: &Shown<'_>, (key, title): (&str, &str), text: String) -> El {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let copied = text.clone();
    let copy = Button::secondary("Copy")
        .key(format!("copy-{key}"))
        .help(format!("Copy {title}"))
        .on_press(move |_: &mut AppState, tx: &mut Tx| tx.copy(copied.clone()));
    let heading = row()
        .w_full()
        .center_y()
        .child(small_heading(theme, title))
        .child(el().grow(1.0))
        .child(copy.build(theme));
    let code = theme
        .text(text, TypeRole::Mono, p.code_foreground)
        .wrap()
        .selectable(true)
        .w_full();
    let code = el()
        .w_full()
        .padding(8.0)
        .radius(radius::MD)
        .fill(p.code_background.color())
        .border(1.0, p.hairline.color())
        .child(code);
    col().w_full().gap(5.0).child(heading).child(code)
}

/// Demo fixture for Settings scenes.
pub(super) fn demo_facts() -> HexFacts {
    HexFacts {
        probe: demo_probe(),
        clis: vec![
            (AgentCli::Claude, Ok(McpStatus::NotRegistered)),
            (AgentCli::Codex, Ok(McpStatus::Registered)),
            (AgentCli::Agy, Ok(McpStatus::NotInstalled)),
        ],
    }
}

pub(super) fn demo_probe() -> HexProbe {
    HexProbe {
        binary: Some(DEMO_BIN.into()),
        version: Some("3.9.1".to_owned()),
        status: Ok(clawban_integrations::hex::HexStatus {
            app_version: Some("3.9.1".to_owned()),
            listener_running: true,
            listener_status: "Listening".to_owned(),
            capture_state: "idle".to_owned(),
            meetings_enabled: true,
            permissions_ready: true,
            model_id: Some("parakeet_v3".to_owned()),
            model_name: Some("Parakeet v3".to_owned()),
            model_installed: true,
        }),
    }
}
