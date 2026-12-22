//! Telling Claude Code, Codex and Antigravity about Clawban's stdio bridge, and taking it out again.
//!
//! Claude Code's own CLI does it for its config. The other two have a file each, which is the user's: only Clawban's
//! entry changes, after a backup, and never through a link.
//!
//! Only the shipped app does any of this. A [`Setup`] for a dev build refuses, and neither reads nor runs anything.

mod codex;
mod json;
#[cfg(test)]
mod tests;

use std::fs::{self, DirBuilder};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use clawban_engine::for_mcp::{
    Edit, HookError, Invocation, ProcessError, ProcessRunner, T3Paths, Tool, apply,
    config_dir_in_t3, private_files,
};
use clawban_engine::ports::{AgentCli, CliRegistration, CliStatus, PortError};

use crate::profile::{Kind, McpProfile};

/// Clawban's name among a CLI's MCP servers.
const SERVER: &str = "clawban";
/// Claude Code takes a while to start.
const PATIENCE: Duration = Duration::from_secs(60);
const LARGEST_FILE: u64 = 4 * 1024 * 1024;

/// Why an agent CLI can't be told about Clawban.
#[derive(Debug, thiserror::Error)]
enum SetupError {
    #[error("only the installed Clawban is added to agent CLIs, not a development build")]
    Dev,
    #[error("the path of the bridge, {0:?}, can't be written into a config")]
    Bridge(PathBuf),
    #[error("{}: a link, or something that isn't a folder, is on the way to the file", .0.display())]
    Unsafe(PathBuf),
    #[error("couldn't make {}: {why}", folder.display())]
    Folder {
        folder: PathBuf,
        why: std::io::Error,
    },
    #[error("couldn't read {}: {why}", path.display())]
    Read { path: PathBuf, why: std::io::Error },
    #[error(transparent)]
    File(#[from] HookError),
    #[error(transparent)]
    Process(#[from] ProcessError),
    /// What Claude Code said, for each config that didn't take it.
    #[error("{0}")]
    Claude(String),
}

impl From<SetupError> for PortError {
    fn from(error: SetupError) -> Self {
        Self(error.to_string())
    }
}

/// `path` holds something else than the CLI expects.
fn unreadable(path: &Path, reason: impl ToString) -> SetupError {
    SetupError::File(HookError::Unreadable {
        path: path.to_owned(),
        reason: reason.to_string(),
    })
}

/// One of Claude Code's configs.
struct ClaudeConfig {
    /// Its `CLAUDE_CONFIG_DIR`. `None` is the default config, which is another one than `~/.claude` named outright.
    folder: Option<PathBuf>,
    name: &'static str,
    file: PathBuf,
}

/// Registers the bridge of one build. Every folder is under the `home` it is given.
#[derive(Clone)]
pub struct Setup {
    kind: Kind,
    bridge: PathBuf,
    home: PathBuf,
    runner: Arc<dyn ProcessRunner>,
}

impl Setup {
    /// `home` is the user's home folder, the one `runner` starts processes with.
    pub fn new(
        profile: &McpProfile,
        home: impl Into<PathBuf>,
        runner: Arc<dyn ProcessRunner>,
    ) -> Self {
        Self {
            kind: profile.kind(),
            bridge: profile.bridge.clone(),
            home: home.into(),
            runner,
        }
    }

    /// The bridge's path as a config has it, when this build may be in one.
    fn bridge(&self) -> Result<&str, SetupError> {
        match self.kind {
            Kind::Dev => Err(SetupError::Dev),
            Kind::Release => {
                let text = self.bridge.to_str().filter(|_| self.bridge.is_absolute());
                text.filter(|text| !text.contains(char::is_control))
                    .ok_or_else(|| SetupError::Bridge(self.bridge.clone()))
            }
        }
    }

    fn is_installed(&self, tool: Tool) -> bool {
        let asked = self.runner.run(&Invocation::new(tool, ["--version"]));
        !matches!(asked, Err(ProcessError::NotInstalled(_)))
    }

    /// T3 Code's own config for Claude, if it has one, and the user's.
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

    /// `claude mcp …` on one config.
    fn claude(&self, config: &ClaudeConfig, args: &[&str]) -> Result<(), SetupError> {
        let mut run = Invocation::new(Tool::Claude, ["mcp"].iter().chain(args)).timeout(PATIENCE);
        if let Some(folder) = &config.folder {
            run = run.env("CLAUDE_CONFIG_DIR", folder);
        }
        let output = self.runner.run(&run)?;
        if output.is_success() {
            return Ok(());
        }
        let said = output.stderr_text() + &output.stdout_text();
        Err(SetupError::Claude(said.trim().to_owned()))
    }

    /// Does `act` on each config, and says which of them it failed on.
    fn on_each(
        &self,
        configs: &[ClaudeConfig],
        act: impl Fn(&ClaudeConfig) -> Result<(), SetupError>,
    ) -> Result<(), SetupError> {
        let failed = configs.iter().filter_map(|config| match act(config) {
            Ok(()) => None,
            Err(why) => Some(format!("{}: {why}", config.name)),
        });
        let failed: Vec<_> = failed.collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(SetupError::Claude(failed.join("\n")))
        }
    }

    /// What each of Claude Code's configs has as Clawban's command. Only read, so a link to a config is fine.
    fn claude_commands(&self) -> Result<Vec<(ClaudeConfig, Option<String>)>, SetupError> {
        let configs = self.claude_configs().into_iter();
        let commands = configs.map(|config| {
            let command = match fs::read_to_string(&config.file) {
                Ok(text) => json::command(&text).map_err(|why| unreadable(&config.file, why))?,
                Err(why) if why.kind() == ErrorKind::NotFound => None,
                Err(why) => {
                    let path = config.file;
                    return Err(SetupError::Read { path, why });
                }
            };
            Ok((config, command))
        });
        commands.collect()
    }

    fn file(&self, of: FileCli) -> PathBuf {
        self.home.join(match of {
            FileCli::Codex => ".codex/config.toml",
            FileCli::Agy => ".gemini/config/mcp_config.json",
        })
    }

    /// Writes what `change` makes of a CLI's file.
    fn edit(
        &self,
        of: FileCli,
        change: impl Fn(&str) -> Result<String, String>,
    ) -> Result<(), SetupError> {
        let path = self.file(of);
        let before = read(&path)?;
        let text = before.as_deref().unwrap_or_default();
        let after = change(text).map_err(|why| unreadable(&path, why))?;
        if after == text {
            return Ok(());
        }
        if let Some(folder) = path.parent() {
            let mut private = DirBuilder::new();
            let made = private.recursive(true).mode(0o700).create(folder);
            made.map_err(|why| SetupError::Folder {
                folder: folder.to_owned(),
                why,
            })?;
        }
        let edit = Edit {
            path,
            before,
            after,
        };
        apply(&[edit])?;
        Ok(())
    }

    fn status(&self, cli: AgentCli) -> Result<CliStatus, SetupError> {
        let bridge = self.bridge()?;
        if !self.is_installed(tool(cli)) {
            return Ok(CliStatus::NotInstalled);
        }
        let commands = match file_cli(cli) {
            None => self
                .claude_commands()?
                .into_iter()
                .map(|(_, c)| c)
                .collect(),
            Some(of) => {
                let path = self.file(of);
                let text = read(&path)?.unwrap_or_default();
                let command = match of {
                    FileCli::Codex => codex::command(&text),
                    FileCli::Agy => json::command(&text),
                };
                vec![command.map_err(|why| unreadable(&path, why))?]
            }
        };
        let is_other = |c: &Option<String>| c.as_deref().is_some_and(|c| c != bridge);
        Ok(if commands.iter().any(is_other) {
            CliStatus::Outdated
        } else if commands.iter().any(Option::is_none) {
            CliStatus::NotRegistered
        } else {
            CliStatus::Registered
        })
    }

    fn register(&self, cli: AgentCli) -> Result<(), SetupError> {
        let bridge = self.bridge()?;
        match file_cli(cli) {
            None => self.on_each(&self.claude_configs(), |config| {
                // There may be none, and `add` refuses to replace one.
                let _ = self.claude(config, &["remove", "--scope", "user", SERVER]);
                self.claude(config, &["add", "--scope", "user", SERVER, "--", bridge])
            }),
            Some(FileCli::Codex) => self.edit(FileCli::Codex, |text| codex::with(text, bridge)),
            Some(FileCli::Agy) => self.edit(FileCli::Agy, |text| json::with(text, bridge)),
        }
    }

    fn unregister(&self, cli: AgentCli) -> Result<(), SetupError> {
        self.bridge()?;
        match file_cli(cli) {
            None => {
                let all = self.claude_commands()?.into_iter();
                let has_it = all.filter_map(|(config, command)| command.map(|_| config));
                self.on_each(&has_it.collect::<Vec<_>>(), |config| {
                    self.claude(config, &["remove", "--scope", "user", SERVER])
                })
            }
            Some(FileCli::Codex) => self.edit(FileCli::Codex, codex::without),
            Some(FileCli::Agy) => self.edit(FileCli::Agy, json::without),
        }
    }
}

impl std::fmt::Debug for Setup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = f.debug_struct("Setup");
        shown
            .field("kind", &self.kind)
            .field("bridge", &self.bridge);
        shown.field("home", &self.home).finish_non_exhaustive()
    }
}

impl CliRegistration for Setup {
    fn status(&self, cli: AgentCli) -> Result<CliStatus, PortError> {
        Ok(self.status(cli)?)
    }

    fn register(&self, cli: AgentCli) -> Result<(), PortError> {
        Ok(self.register(cli)?)
    }

    fn unregister(&self, cli: AgentCli) -> Result<(), PortError> {
        Ok(self.unregister(cli)?)
    }
}

/// The CLIs whose file Clawban edits itself.
#[derive(Clone, Copy)]
enum FileCli {
    Codex,
    Agy,
}

const fn file_cli(cli: AgentCli) -> Option<FileCli> {
    match cli {
        AgentCli::Claude => None,
        AgentCli::Codex => Some(FileCli::Codex),
        AgentCli::Agy => Some(FileCli::Agy),
    }
}

const fn tool(cli: AgentCli) -> Tool {
    match cli {
        AgentCli::Claude => Tool::Claude,
        AgentCli::Codex => Tool::Codex,
        AgentCli::Agy => Tool::Agy,
    }
}

/// The user's config, or `None` when there is none yet.
fn read(path: &Path) -> Result<Option<String>, SetupError> {
    no_links_to(path)?;
    let bytes = private_files::read(path, LARGEST_FILE).map_err(HookError::from)?;
    let text = bytes.map(String::from_utf8).transpose();
    text.map_err(|_| unreadable(path, "it isn't UTF-8 text"))
}

/// Refuses a file that a link in any folder above it leads elsewhere. macOS has three such links of its own.
fn no_links_to(path: &Path) -> Result<(), SetupError> {
    const OF_THE_SYSTEM: [&str; 3] = ["/var", "/tmp", "/etc"];
    for folder in path.ancestors().skip(1) {
        let found = match fs::symlink_metadata(folder) {
            Ok(found) => found,
            Err(why) if why.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err(SetupError::Unsafe(folder.to_owned())),
        };
        let is_known = found.is_symlink()
            && found.uid() == 0
            && OF_THE_SYSTEM.iter().any(|known| folder == Path::new(known));
        if !found.is_dir() && !is_known {
            return Err(SetupError::Unsafe(folder.to_owned()));
        }
    }
    Ok(())
}
