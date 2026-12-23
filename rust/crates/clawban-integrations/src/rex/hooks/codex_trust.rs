//! Which hooks the user has trusted in Codex. Codex notes it in `config.toml`, by each hook's position in `hooks.json`.
//!
//! Clawban never adds a note itself: whether to trust a hook is Codex's question to the user.

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::Path;

use toml_edit::{Document, Item, Table, TableLike};

use super::json_edit::Node;
use super::{Ours, hooks_of};

/// How to answer Codex's question.
pub const TRUST_HINT: &str = "Run /hooks in codex to trust Clawban's hooks";

/// Codex's names for the events.
const EVENTS: [(&str, &str); 3] = [
    ("UserPromptSubmit", "user_prompt_submit"),
    ("PermissionRequest", "permission_request"),
    ("Stop", "stop"),
];

/// The names Codex notes this installer's hooks under: `<hooks.json>:<event>:<group>:<hook>`.
pub(super) fn keys(hooks_file: &Path, root: &Node, ours: &Ours) -> Vec<String> {
    let file = fs::canonicalize(hooks_file).unwrap_or_else(|_| hooks_file.to_owned());
    let mut keys = Vec::new();
    for (event, codex_event) in EVENTS {
        let groups = root
            .get("hooks")
            .and_then(|hooks| hooks.get(event)?.items());
        for (g, group) in groups.unwrap_or_default().iter().enumerate() {
            for (h, _) in hooks_of(group)
                .iter()
                .enumerate()
                .filter(|(_, hook)| ours.is(hook))
            {
                keys.push(format!("{}:{codex_event}:{g}:{h}", file.display()));
            }
        }
    }
    keys
}

/// The hooks a `config.toml` says are trusted and not switched off.
pub(super) fn trusted(config: &str) -> Result<BTreeSet<String>, toml_edit::TomlError> {
    let config = Document::parse(config)?;
    let hooks = states(config.as_item()).map(|states| {
        let trusted = states.iter().filter(|(_, note)| is_trusted(note));
        trusted.map(|(key, _)| key.to_owned()).collect()
    });
    Ok(hooks.unwrap_or_default())
}

fn states(config: &Item) -> Option<&dyn TableLike> {
    config.get("hooks")?.get("state")?.as_table_like()
}

fn is_trusted(note: &Item) -> bool {
    let is = |key: &str| note.get(key).and_then(Item::as_bool);
    let text = |key: &str| Some(note.get(key)?.as_str()?.to_lowercase());
    let status = text("status");
    let says = |words: &[&str]| status.as_deref().is_some_and(|s| words.contains(&s));
    let is_off = ["trusted", "approved", "enabled"]
        .iter()
        .any(|key| is(key) == Some(false))
        || is("disabled") == Some(true)
        || says(&["untrusted", "disabled", "denied"]);
    let is_on = ["trusted", "approved", "enabled"]
        .iter()
        .any(|key| is(key) == Some(true))
        || text("trusted_hash").is_some_and(|hash| !hash.is_empty())
        || says(&["trusted", "approved", "enabled"]);
    is_on && !is_off
}

/// From a table's header to the end of its last value. A table's own span is only its header.
fn place(table: &Table) -> Option<Range<usize>> {
    let header = table.span()?;
    let values = table.iter().filter_map(|(_, item)| item.as_value()?.span());
    let end = values.map(|span| span.end).fold(header.end, usize::max);
    Some(header.start..end)
}

/// `config` without the notes about `keys`. Every other byte stays, comments included.
pub(super) fn without(config: &str, keys: &[String]) -> Result<String, toml_edit::TomlError> {
    let document = Document::parse(config)?;
    let mut gone: Vec<_> = states(document.as_item())
        .into_iter()
        .flat_map(|states| states.iter())
        .filter(|(key, _)| keys.iter().any(|ours| ours == key))
        // Only a `[hooks.state."…"]` of its own, which is how Codex writes them.
        .filter_map(|(_, note)| place(note.as_table()?))
        .collect();
    gone.sort_by_key(|span| span.start);
    let mut kept = String::new();
    let mut at = 0;
    for span in gone {
        kept.push_str(&config[at..span.start]);
        let line = config[span.end..].find('\n');
        at = line.map_or(config.len(), |line| span.end + line + 1);
        // Of the empty lines around it, one side is enough.
        if (kept.is_empty() || kept.ends_with("\n\n")) && config[at..].starts_with('\n') {
            at += 1;
        }
    }
    kept.push_str(&config[at..]);
    Ok(kept)
}
