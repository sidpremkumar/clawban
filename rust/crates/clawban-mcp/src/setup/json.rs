//! Clawban's entry in a JSON config with `mcpServers`: Claude Code's, which is only read, and Antigravity's.

use std::borrow::Cow;

use clawban_engine::for_mcp::json_edit::{self, New, Node, insert, quoted, remove, replace};

use super::SERVER;

const SERVERS: &str = "mcpServers";

/// The text and what is in it. An empty file is an empty config.
fn parse(text: &str) -> Result<(Cow<'_, str>, Node), String> {
    let text = if text.trim().is_empty() {
        "{}\n".into()
    } else {
        Cow::from(text)
    };
    let root = json_edit::parse(&text).map_err(|why| why.to_string())?;
    if !root.is_object() {
        return Err("it isn't a JSON object".to_owned());
    }
    Ok((text, root))
}

/// The object under `key`, if there is one.
fn object<'n>(of: &'n Node, key: &str) -> Result<Option<&'n Node>, String> {
    match of.get(key) {
        Some(found) if !found.is_object() => Err(format!("`{key}` isn't an object")),
        found => Ok(found),
    }
}

/// The command Clawban's entry runs. An entry without one runs an empty command.
pub(super) fn command(text: &str) -> Result<Option<String>, String> {
    let (_, root) = parse(text)?;
    let entry = root.get(SERVERS).and_then(|servers| servers.get(SERVER));
    let command = entry.map(|entry| entry.get("command").and_then(Node::text));
    Ok(command.map(|command| command.unwrap_or_default().to_owned()))
}

/// The config with Clawban's entry running `bridge`. What else the entry says stays, and so does the rest of the file.
pub(super) fn with(text: &str, bridge: &str) -> Result<String, String> {
    let (text, root) = parse(text)?;
    let entry = New::Object(vec![("command", New::Text(bridge))]);
    let Some(servers) = object(&root, SERVERS)? else {
        let servers = New::Object(vec![(SERVER, entry)]);
        return Ok(insert(&text, &root, Some(SERVERS), &servers));
    };
    let Some(there) = object(servers, SERVER)? else {
        return Ok(insert(&text, servers, Some(SERVER), &entry));
    };
    Ok(match there.get("command") {
        Some(old) if old.text() == Some(bridge) => text.into_owned(),
        Some(old) => replace(&text, old.span.clone(), &quoted(bridge)),
        None => insert(&text, there, Some("command"), &New::Text(bridge)),
    })
}

pub(super) fn without(text: &str) -> Result<String, String> {
    let (_, root) = parse(text)?;
    let ours = root.get(SERVERS).and_then(|servers| {
        let at = servers.members().iter().position(|m| m.key == SERVER)?;
        Some((servers, at))
    });
    Ok(ours.map_or_else(
        || text.to_owned(),
        |(servers, at)| remove(text, servers, at),
    ))
}
