//! Registering `hex mcp` in Claude Code, Codex and Antigravity, and taking it out again.
//!
//! Mirrors `clawban-mcp`'s setup: Claude Code uses its own CLI across T3 Code's Claude config and the user's default
//! config; Codex (`~/.codex/config.toml`) and Antigravity (`~/.gemini/config/mcp_config.json`) are edited atomically
//! with 0600 backups and symlink refusal via [`crate::rex::hooks`].

use std::borrow::Cow;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::process::{Invocation, ProcessError, ProcessRunner, Tool};
use crate::rex::hooks::json_edit::{self, New, Node, insert, quoted, remove, replace};
use crate::rex::hooks::{Edit, HookError, apply, read, unreadable};
use crate::rex::runtime::Programs;
use crate::t3::paths::T3Paths;
use crate::t3::skills::config_dir_in_t3;

/// Hex's name among a CLI's MCP servers.
pub const SERVER: &str = "hex";
/// The subcommand that runs Hex's read-only stdio MCP server.
pub const SUBCOMMAND: &str = "mcp";
/// Claude Code can take a moment to start.
const PATIENCE: Duration = Duration::from_secs(60);

/// An agent CLI that Clawban can register `hex mcp` with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum McpClient {
    Claude,
    Codex,
    Agy,
}

impl McpClient {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Agy];

    const fn tool(self) -> Tool {
        match self {
            Self::Claude => Tool::Claude,
            Self::Codex => Tool::Codex,
            Self::Agy => Tool::Agy,
        }
    }
}

/// Whether an agent CLI has `hex mcp` registered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpStatus {
    /// The agent CLI isn't installed on this Mac.
    NotInstalled,
    NotRegistered,
    /// A `hex` entry exists, but runs a different command or arguments.
    Outdated,
    Registered,
}

/// Why `hex mcp` couldn't be inspected or registered.
#[derive(Debug, thiserror::Error)]
pub enum HexMcpError {
    #[error("Hex CLI wasn't found. Install Hex.app first.")]
    HexNotInstalled,
    #[error("the path of hex, {0:?}, can't be written into a config")]
    Binary(PathBuf),
    #[error("couldn't read {}: {why}", path.display())]
    Read { path: PathBuf, why: std::io::Error },
    #[error(transparent)]
    File(#[from] HookError),
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("{0}")]
    Claude(String),
}

struct ClaudeConfig {
    folder: Option<PathBuf>,
    name: &'static str,
    file: PathBuf,
}

#[derive(Clone, Copy)]
enum FileCli {
    Codex,
    Agy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EntrySpec {
    command: String,
    args: Vec<String>,
}

impl EntrySpec {
    /// Matches either the exact resolved binary path or bare `hex`, with `["mcp"]`.
    fn matches(&self, binary: &str) -> bool {
        let same_cmd = self.command == binary || self.command == SERVER;
        let same_args = self.args.len() == 1 && self.args[0] == SUBCOMMAND;
        same_cmd && same_args
    }
}

/// Registers `hex mcp` with agent CLIs under `home`.
#[derive(Clone)]
pub struct HexMcpSetup {
    home: PathBuf,
    runner: Arc<dyn ProcessRunner>,
    programs: Arc<dyn Programs>,
}

impl HexMcpSetup {
    pub fn new(
        home: impl Into<PathBuf>,
        runner: Arc<dyn ProcessRunner>,
        programs: Arc<dyn Programs>,
    ) -> Self {
        Self {
            home: home.into(),
            runner,
            programs,
        }
    }

    /// Resolves the trusted `hex` binary path as a UTF-8 config value.
    pub fn binary(&self) -> Result<String, HexMcpError> {
        let path = self
            .programs
            .locate(Tool::Hex)
            .ok_or(HexMcpError::HexNotInstalled)?;
        let text = path.to_str().filter(|_| path.is_absolute());
        text.filter(|text| !text.contains(char::is_control))
            .map(str::to_owned)
            .ok_or(HexMcpError::Binary(path))
    }

    pub fn status(&self, cli: McpClient) -> Result<McpStatus, HexMcpError> {
        let binary = self.binary()?;
        if self.programs.locate(cli.tool()).is_none() {
            return Ok(McpStatus::NotInstalled);
        }
        let entries = match file_cli(cli) {
            None => self
                .claude_entries()?
                .into_iter()
                .map(|(_, entry)| entry)
                .collect(),
            Some(of) => {
                let path = self.file(of);
                let text = read(&path)?.unwrap_or_default();
                let entry = match of {
                    FileCli::Codex => codex_entry(&text),
                    FileCli::Agy => json_entry(&text),
                };
                vec![entry.map_err(|why| unreadable(&path, why))?]
            }
        };
        let is_other =
            |entry: &Option<EntrySpec>| entry.as_ref().is_some_and(|spec| !spec.matches(&binary));
        Ok(if entries.iter().any(is_other) {
            McpStatus::Outdated
        } else if entries.iter().any(Option::is_none) {
            McpStatus::NotRegistered
        } else {
            McpStatus::Registered
        })
    }

    pub fn register(&self, cli: McpClient) -> Result<(), HexMcpError> {
        let binary = self.binary()?;
        match file_cli(cli) {
            None => self.on_each(&self.claude_configs(), |config| {
                let _ = self.claude(config, &["remove", "--scope", "user", SERVER]);
                self.claude(
                    config,
                    &["add", "--scope", "user", SERVER, "--", &binary, SUBCOMMAND],
                )
            }),
            Some(FileCli::Codex) => self.edit(FileCli::Codex, |text| codex_with(text, &binary)),
            Some(FileCli::Agy) => self.edit(FileCli::Agy, |text| json_with(text, &binary)),
        }
    }

    pub fn unregister(&self, cli: McpClient) -> Result<(), HexMcpError> {
        match file_cli(cli) {
            None => {
                let all = self.claude_entries()?.into_iter();
                let has_it = all.filter_map(|(config, entry)| entry.map(|_| config));
                self.on_each(&has_it.collect::<Vec<_>>(), |config| {
                    self.claude(config, &["remove", "--scope", "user", SERVER])
                })
            }
            Some(FileCli::Codex) => self.edit(FileCli::Codex, codex_without),
            Some(FileCli::Agy) => self.edit(FileCli::Agy, json_without),
        }
    }

    fn claude_configs(&self) -> Vec<ClaudeConfig> {
        let in_t3 = config_dir_in_t3(&T3Paths::of_user(&self.home), &self.home);
        let in_t3 = in_t3.map(|folder| ClaudeConfig {
            file: folder.join(".claude.json"),
            folder: Some(folder),
            name: "T3 Code's Claude config",
        });
        let own = ClaudeConfig {
            folder: None,
            name: "Claude Code's default config",
            file: self.home.join(".claude.json"),
        };
        in_t3.into_iter().chain([own]).collect()
    }

    fn claude(&self, config: &ClaudeConfig, args: &[&str]) -> Result<(), HexMcpError> {
        let mut run = Invocation::new(Tool::Claude, ["mcp"].iter().chain(args)).timeout(PATIENCE);
        if let Some(folder) = &config.folder {
            run = run.env("CLAUDE_CONFIG_DIR", folder);
        }
        let output = self.runner.run(&run)?;
        if output.is_success() {
            return Ok(());
        }
        let said = output.stderr_text() + &output.stdout_text();
        Err(HexMcpError::Claude(said.trim().to_owned()))
    }

    fn on_each(
        &self,
        configs: &[ClaudeConfig],
        act: impl Fn(&ClaudeConfig) -> Result<(), HexMcpError>,
    ) -> Result<(), HexMcpError> {
        let failed: Vec<_> = configs
            .iter()
            .filter_map(|config| match act(config) {
                Ok(()) => None,
                Err(why) => Some(format!("{}: {why}", config.name)),
            })
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(HexMcpError::Claude(failed.join("\n")))
        }
    }

    fn claude_entries(&self) -> Result<Vec<(ClaudeConfig, Option<EntrySpec>)>, HexMcpError> {
        let configs = self.claude_configs().into_iter();
        configs
            .map(|config| {
                let entry = match fs::read_to_string(&config.file) {
                    Ok(text) => json_entry(&text).map_err(|why| unreadable(&config.file, why))?,
                    Err(why) if why.kind() == ErrorKind::NotFound => None,
                    Err(why) => {
                        let path = config.file;
                        return Err(HexMcpError::Read { path, why });
                    }
                };
                Ok((config, entry))
            })
            .collect()
    }

    fn file(&self, of: FileCli) -> PathBuf {
        self.home.join(match of {
            FileCli::Codex => ".codex/config.toml",
            FileCli::Agy => ".gemini/config/mcp_config.json",
        })
    }

    fn edit(
        &self,
        of: FileCli,
        change: impl Fn(&str) -> Result<String, String>,
    ) -> Result<(), HexMcpError> {
        let path = self.file(of);
        let before = read(&path)?;
        let text = before.as_deref().unwrap_or_default();
        let after = change(text).map_err(|why| unreadable(&path, why))?;
        if after == text {
            return Ok(());
        }
        let edit = Edit {
            path,
            before,
            after,
        };
        apply(&[edit])?;
        Ok(())
    }
}

const fn file_cli(cli: McpClient) -> Option<FileCli> {
    match cli {
        McpClient::Claude => None,
        McpClient::Codex => Some(FileCli::Codex),
        McpClient::Agy => Some(FileCli::Agy),
    }
}

/// Snippet for Codex's `~/.codex/config.toml`.
pub fn toml_snippet(binary: &str) -> String {
    format!(
        "[mcp_servers.{SERVER}]\ncommand = {}\nargs = [\"{SUBCOMMAND}\"]",
        quoted(binary)
    )
}

/// Snippet for JSON MCP clients (Claude Desktop, Cursor, Antigravity).
pub fn json_snippet(binary: &str) -> String {
    let config = serde_json::json!({
        "mcpServers": {
            SERVER: {
                "command": binary,
                "args": [SUBCOMMAND]
            }
        }
    });
    format!("{config:#}")
}

const TOML_SERVERS: &str = "mcp_servers";

fn parse_toml(text: &str) -> Result<DocumentMut, String> {
    text.parse::<DocumentMut>().map_err(|why| why.to_string())
}

fn codex_entry(text: &str) -> Result<Option<EntrySpec>, String> {
    let config = parse_toml(text)?;
    let Some(entry) = config
        .get(TOML_SERVERS)
        .and_then(|servers| servers.get(SERVER))
    else {
        return Ok(None);
    };
    let command = entry
        .get("command")
        .and_then(Item::as_str)
        .unwrap_or_default()
        .trim_end_matches('\n')
        .to_owned();
    let args = entry
        .get("args")
        .and_then(Item::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(EntrySpec { command, args }))
}

fn codex_with(text: &str, binary: &str) -> Result<String, String> {
    let mut config = parse_toml(text)?;
    let servers = config.entry(TOML_SERVERS).or_insert_with(|| {
        let mut servers = Table::new();
        servers.set_implicit(true);
        servers.into()
    });
    let inline = |key: &str| format!("`{key}` is an inline table, which has to be changed by hand");
    let servers = servers.as_table_mut().ok_or_else(|| inline(TOML_SERVERS))?;
    let entry = servers
        .entry(SERVER)
        .or_insert_with(|| Table::new().into())
        .as_table_mut()
        .ok_or_else(|| inline("mcp_servers.hex"))?;

    let mut changed = false;
    let mut command = Value::from(binary);
    match entry.get_mut("command").and_then(Item::as_value_mut) {
        Some(old) if old.as_str() == Some(binary) => {}
        Some(old) => {
            *command.decor_mut() = old.decor().clone();
            *old = command;
            changed = true;
        }
        None => {
            entry.insert("command", command.into());
            changed = true;
        }
    }

    let mut desired_args = Array::new();
    desired_args.push(SUBCOMMAND);
    let desired = Value::Array(desired_args);
    let args_match = entry
        .get("args")
        .and_then(Item::as_array)
        .is_some_and(|arr| {
            arr.len() == 1 && arr.get(0).and_then(Value::as_str) == Some(SUBCOMMAND)
        });
    if !args_match {
        match entry.get_mut("args").and_then(Item::as_value_mut) {
            Some(old) => {
                let mut next = desired;
                *next.decor_mut() = old.decor().clone();
                *old = next;
            }
            None => {
                entry.insert("args", desired.into());
            }
        }
        changed = true;
    }

    if !changed {
        return Ok(text.to_owned());
    }
    Ok(config.to_string())
}

fn codex_without(text: &str) -> Result<String, String> {
    let mut config = parse_toml(text)?;
    let servers = config
        .get_mut(TOML_SERVERS)
        .and_then(Item::as_table_like_mut);
    if servers.and_then(|servers| servers.remove(SERVER)).is_none() {
        return Ok(text.to_owned());
    }
    Ok(config.to_string())
}

const JSON_SERVERS: &str = "mcpServers";

fn parse_json(text: &str) -> Result<(Cow<'_, str>, Node), String> {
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

fn json_object<'n>(of: &'n Node, key: &str) -> Result<Option<&'n Node>, String> {
    match of.get(key) {
        Some(found) if !found.is_object() => Err(format!("`{key}` isn't an object")),
        found => Ok(found),
    }
}

fn json_entry(text: &str) -> Result<Option<EntrySpec>, String> {
    let (_, root) = parse_json(text)?;
    let Some(entry) = root
        .get(JSON_SERVERS)
        .and_then(|servers| servers.get(SERVER))
    else {
        return Ok(None);
    };
    let command = entry
        .get("command")
        .and_then(Node::text)
        .unwrap_or_default()
        .to_owned();
    let args = entry
        .get("args")
        .and_then(Node::items)
        .map(|items| {
            items
                .iter()
                .filter_map(Node::text)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(EntrySpec { command, args }))
}

fn json_with(text: &str, binary: &str) -> Result<String, String> {
    let (text, root) = parse_json(text)?;
    let args_val = New::List(vec![New::Text(SUBCOMMAND)]);
    let entry = New::Object(vec![
        ("command", New::Text(binary)),
        ("args", args_val.clone()),
    ]);
    let Some(servers) = json_object(&root, JSON_SERVERS)? else {
        let servers = New::Object(vec![(SERVER, entry)]);
        return Ok(insert(&text, &root, Some(JSON_SERVERS), &servers));
    };
    let Some(there) = json_object(servers, SERVER)? else {
        return Ok(insert(&text, servers, Some(SERVER), &entry));
    };
    let mut updated = text.into_owned();
    // Update command first (re-parsing if we also need to update args).
    updated = match there.get("command") {
        Some(old) if old.text() == Some(binary) => updated,
        Some(old) => replace(&updated, old.span.clone(), &quoted(binary)),
        None => insert(&updated, there, Some("command"), &New::Text(binary)),
    };
    let (reparsed, root) = parse_json(&updated)?;
    let there = root
        .get(JSON_SERVERS)
        .and_then(|s| s.get(SERVER))
        .ok_or_else(|| "mcpServers.hex vanished".to_owned())?;
    let args_ok = there
        .get("args")
        .and_then(Node::items)
        .is_some_and(|items| items.len() == 1 && items[0].text() == Some(SUBCOMMAND));
    if args_ok {
        return Ok(reparsed.into_owned());
    }
    let rendered_args = format!("[{}]", quoted(SUBCOMMAND));
    Ok(match there.get("args") {
        Some(old) => replace(&reparsed, old.span.clone(), &rendered_args),
        None => insert(&reparsed, there, Some("args"), &args_val),
    })
}

fn json_without(text: &str) -> Result<String, String> {
    let (_, root) = parse_json(text)?;
    let ours = root.get(JSON_SERVERS).and_then(|servers| {
        let at = servers.members().iter().position(|m| m.key == SERVER)?;
        Some((servers, at))
    });
    Ok(ours.map_or_else(
        || text.to_owned(),
        |(servers, at)| remove(text, servers, at),
    ))
}
