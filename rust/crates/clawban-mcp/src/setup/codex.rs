//! Clawban's entry in Codex's `config.toml`: `[mcp_servers.clawban]`, or the same as dotted keys.

use toml_edit::{DocumentMut, Item, Table, Value};

use super::SERVER;

const SERVERS: &str = "mcp_servers";

fn parse(text: &str) -> Result<DocumentMut, String> {
    text.parse::<DocumentMut>().map_err(|why| why.to_string())
}

/// The command Clawban's entry runs. An entry without one runs an empty command.
pub(super) fn command(text: &str) -> Result<Option<String>, String> {
    let config = parse(text)?;
    let entry = config.get(SERVERS).and_then(|servers| servers.get(SERVER));
    let command = entry.map(|entry| entry.get("command").and_then(Item::as_str));
    // A path in a string of several lines may end in a line break.
    Ok(command.map(|c| c.unwrap_or_default().trim_end_matches('\n').to_owned()))
}

/// The config with Clawban's entry running `bridge`. What else the entry says stays, and so does the rest of the file.
pub(super) fn with(text: &str, bridge: &str) -> Result<String, String> {
    let mut config = parse(text)?;
    let servers = config.entry(SERVERS).or_insert_with(|| {
        let mut servers = Table::new();
        servers.set_implicit(true);
        servers.into()
    });
    let inline = |key: &str| format!("`{key}` is an inline table, which has to be changed by hand");
    let servers = servers.as_table_mut().ok_or_else(|| inline(SERVERS))?;
    let entry = servers
        .entry(SERVER)
        .or_insert_with(|| Table::new().into())
        .as_table_mut()
        .ok_or_else(|| inline("mcp_servers.clawban"))?;
    let mut command = Value::from(bridge);
    match entry.get_mut("command").and_then(Item::as_value_mut) {
        Some(old) if old.as_str() == Some(bridge) => return Ok(text.to_owned()),
        Some(old) => {
            // A comment behind it stays.
            *command.decor_mut() = old.decor().clone();
            *old = command;
        }
        None => {
            entry.insert("command", command.into());
        }
    }
    Ok(config.to_string())
}

pub(super) fn without(text: &str) -> Result<String, String> {
    let mut config = parse(text)?;
    let servers = config.get_mut(SERVERS).and_then(Item::as_table_like_mut);
    if servers.and_then(|servers| servers.remove(SERVER)).is_none() {
        return Ok(text.to_owned());
    }
    Ok(config.to_string())
}
