//! Clawban's entry in a JSON config with `mcpServers`: Claude Code's, which is only read, and Antigravity's.

use serde_json::{Map, Value, json};

use super::SERVER;

const SERVERS: &str = "mcpServers";

/// An empty file is an empty config.
fn parse(text: &str) -> Result<Map<String, Value>, String> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    serde_json::from_str(text).map_err(|why| why.to_string())
}

fn object<'v>(
    of: &'v mut Map<String, Value>,
    key: &str,
) -> Result<&'v mut Map<String, Value>, String> {
    let value = of.entry(key).or_insert_with(|| json!({}));
    let found = value.as_object_mut();
    found.ok_or_else(|| format!("`{key}` isn't an object"))
}

fn written(config: &Map<String, Value>) -> Result<String, String> {
    let text = serde_json::to_string_pretty(config).map_err(|why| why.to_string())?;
    Ok(text + "\n")
}

/// The command Clawban's entry runs. An entry without one runs an empty command.
pub(super) fn command(text: &str) -> Result<Option<String>, String> {
    let config = parse(text)?;
    let entry = config.get(SERVERS).and_then(|servers| servers.get(SERVER));
    Ok(entry.map(|entry| entry["command"].as_str().unwrap_or_default().to_owned()))
}

/// The config with Clawban's entry running `bridge`. What else the entry says stays.
pub(super) fn with(text: &str, bridge: &str) -> Result<String, String> {
    let mut config = parse(text)?;
    let entry = object(object(&mut config, SERVERS)?, SERVER)?;
    if entry.get("command").and_then(Value::as_str) == Some(bridge) {
        return Ok(text.to_owned());
    }
    entry.insert("command".to_owned(), bridge.into());
    written(&config)
}

pub(super) fn without(text: &str) -> Result<String, String> {
    let mut config = parse(text)?;
    let servers = config.get_mut(SERVERS).and_then(Value::as_object_mut);
    if servers.and_then(|servers| servers.remove(SERVER)).is_none() {
        return Ok(text.to_owned());
    }
    written(&config)
}
