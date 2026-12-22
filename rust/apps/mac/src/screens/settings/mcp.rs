//! MCP: Clawban's tools in Claude Code, Codex and Antigravity, and what to paste into other clients.

use clawban_engine::ports::{AgentCli, CliStatus, PortError};
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{Button, rule};
use rune::{El, Tx, col, el, row};

use super::catalog::Section;
use super::outside::{Outside, Refused};
use super::services::short;
use super::{Shown, buttons, card, failed, form, look_up, outcome, state};
use crate::shell::state::AppState;

type Status = Result<CliStatus, PortError>;

/// Where the demo says the bridge is.
pub(super) const DEMO_BRIDGE: &str = "/Applications/Clawban.app/Contents/MacOS/clawban-mcp-bridge";

#[derive(Default)]
pub(super) struct Mcp {
    /// Where the bridge is: beside the app.
    bridge: String,
    /// What each CLI knows of the bridge. Empty until it was looked up.
    pub clis: Vec<(AgentCli, Status)>,
    busy: Option<AgentCli>,
    pub result: Option<Result<String, Refused>>,
}

impl Mcp {
    pub fn show(&mut self, bridge: String, clis: Vec<(AgentCli, Status)>) {
        self.bridge = bridge;
        self.clis = clis;
    }
}

const fn name(cli: AgentCli) -> &'static str {
    match cli {
        AgentCli::Claude => "T3 Code / Claude Code",
        AgentCli::Codex => "Codex",
        AgentCli::Agy => "Antigravity (agy)",
    }
}

const fn id(cli: AgentCli) -> &'static str {
    match cli {
        AgentCli::Claude => "claude",
        AgentCli::Codex => "codex",
        AgentCli::Agy => "agy",
    }
}

pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let is_demo = matches!(Outside::of(app), Outside::Demo);
    let work = move || {
        let bridge = if is_demo {
            DEMO_BRIDGE.to_owned()
        } else {
            let app = std::env::current_exe().unwrap_or_default();
            let bridge = app.with_file_name("clawban-mcp-bridge");
            bridge.to_string_lossy().into_owned()
        };
        let status = |cli| {
            if is_demo {
                Ok(CliStatus::NotRegistered)
            } else {
                engine.ports().clis.status(cli)
            }
        };
        let clis = AgentCli::ALL.map(|cli| (cli, status(cli)));
        (bridge, clis.to_vec())
    };
    look_up(app, tx, work, |app, (bridge, clis), _| {
        state(app).mcp.show(bridge, clis)
    });
}

pub(super) fn section(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let mcp = &shown.state.mcp;
    let path = theme
        .text(short(&mcp.bridge), TypeRole::Mono, theme.p.text_dim)
        .key("bridge-path")
        .wrap()
        .selectable(true)
        .shrink();
    let mut rows = vec![form::labelled(theme, "Bridge", path), rule(theme)];
    // Codex and Antigravity run in Rex only.
    let has_rex = shown.settings.rex.enabled;
    let known = mcp.clis.iter();
    let known = known.filter(|(cli, _)| has_rex || *cli == AgentCli::Claude);
    rows.extend(known.map(|(cli, status)| cli_row(shown, *cli, status)));
    rows.extend(mcp.result.as_ref().map(|result| outcome(theme, result)));
    rows.push(rule(theme));
    let snippets = [
        ("codex", "Codex (~/.codex/config.toml)", toml(&mcp.bridge)),
        ("json", "Other MCP clients (JSON)", json(&mcp.bridge)),
    ];
    rows.extend(snippets.map(|(key, title, text)| snippet(shown, (key, title), text)));
    let footer = "Lets agents in T3 Code, Claude Code or Codex create boards, add cards, start agents and report \
                  progress. The button registers the bridge with Claude Code for T3 Code's Claude config and for your \
                  default Claude config.";
    card(shown, Section::Mcp, Some(footer), rows)
}

fn cli_row(shown: &Shown<'_>, cli: AgentCli, status: &Status) -> El {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let busy = shown.state.mcp.busy;
    let (words, color) = match status {
        Ok(CliStatus::Registered) => ("Added", p.green),
        Ok(CliStatus::NotRegistered) => ("Not added", p.text_dim),
        Ok(CliStatus::Outdated) => ("Points at another copy of Clawban", p.amber_text),
        Ok(CliStatus::NotInstalled) => ("Not installed", p.text_dim),
        Err(_) => ("Unavailable", p.text_dim),
    };
    let label = match status {
        Ok(CliStatus::Registered) => format!("Remove from {}", name(cli)),
        Ok(CliStatus::Outdated) => format!("Repair in {}", name(cli)),
        _ => format!("Add to {}", name(cli)),
    };
    let adds = !matches!(status, Ok(CliStatus::Registered));
    let button = if cli == AgentCli::Claude && adds {
        Button::primary(label)
    } else {
        Button::secondary(label)
    };
    let button = button
        .key(format!("register-{}", id(cli)))
        .busy(busy == Some(cli))
        .disabled(busy.is_some() || matches!(status, Ok(CliStatus::NotInstalled) | Err(_)))
        .on_press(move |app: &mut AppState, tx| register(app, cli, adds, tx));
    let state = theme.text(words, TypeRole::Meta, color);
    let line = buttons([button.build(theme), el().grow(1.0), state]);
    let why = status.as_ref().err().map(|why| failed(theme, &why.0));
    col()
        .key(format!("cli-{}", id(cli)))
        .w_full()
        .gap(4.0)
        .child(line)
        .children(why)
}

fn register(app: &mut AppState, cli: AgentCli, adds: bool, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let acts = Outside::of(app).acts();
    let mcp = &mut state(app).mcp;
    if !acts {
        let doing = if adds { "add" } else { "remove" };
        let side = if adds { "to" } else { "from" };
        let would_have = format!("{doing} Clawban's tools {side} {}", name(cli));
        mcp.result = Some(Err(Refused::dry_run(would_have)));
        return;
    }
    mcp.busy = Some(cli);
    mcp.result = None;
    let work = move || {
        let clis = &engine.ports().clis;
        if adds {
            clis.register(cli)
        } else {
            clis.unregister(cli)
        }
    };
    let done = move |app: &mut AppState, changed: Result<(), PortError>, tx: &mut Tx| {
        let mcp = &mut state(app).mcp;
        mcp.busy = None;
        let said = if adds { "Added to" } else { "Removed from" };
        let changed = changed.map(|()| format!("{said} {}", name(cli)));
        mcp.result = Some(changed.map_err(Refused::because));
        load(app, tx);
    };
    look_up(app, tx, work, done);
}

/// JSON escapes everything that TOML's basic strings do, and the same way.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn toml(bridge: &str) -> String {
    format!("[mcp_servers.clawban]\ncommand = {}", quoted(bridge))
}

fn json(bridge: &str) -> String {
    let config = serde_json::json!({ "mcpServers": { "clawban": { "command": bridge } } });
    format!("{config:#}")
}

fn snippet(shown: &Shown<'_>, (key, title): (&str, &str), text: String) -> El {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let copied = text.clone();
    let copy = Button::secondary("Copy")
        .key(format!("copy-{key}"))
        .help(format!("Copy what goes into {title}"))
        .on_press(move |_: &mut AppState, tx: &mut Tx| tx.copy(copied.clone()));
    let font = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let heading = row()
        .w_full()
        .center_y()
        .child(theme.styled(title, font, p.text_dim))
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

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn the_snippets_are_what_the_clients_read() {
        let bridge = "/Apps/My \"Claw\"/clawban-mcp-bridge";
        let read: serde_json::Value = serde_json::from_str(&json(bridge)).unwrap();
        assert_eq!(read["mcpServers"]["clawban"]["command"], bridge);
        assert_eq!(
            toml(bridge),
            "[mcp_servers.clawban]\ncommand = \"/Apps/My \\\"Claw\\\"/clawban-mcp-bridge\""
        );
    }
}
