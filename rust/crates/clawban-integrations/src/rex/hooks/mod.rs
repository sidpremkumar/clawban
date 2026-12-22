//! Installing `clawban-rex-hook` in the settings of Claude Code, Codex and Antigravity, and taking it out again.
//!
//! The files are the user's. A change touches Clawban's own entries and no other byte, is written in one step after a
//! backup, and never goes through a link.

mod codex_trust;
pub(crate) mod json_edit;

use std::path::{Path, PathBuf};

use clawban_domain::agent_runtime::RexCli;
use json_edit::{Kind, New, Node};

pub use codex_trust::TRUST_HINT;

use super::cli_name;
use super::private_files::{self, FileError};

const PROGRAM: &str = "clawban-rex-hook";
const AGY_GROUP: &str = "clawban:rex";
const LARGEST_FILE: u64 = 4 * 1024 * 1024;

/// Why the hooks of a CLI can't be read or changed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HookError {
    #[error("{0}")]
    File(#[from] FileError),
    #[error("{} can't be read: {reason}. Fix the file, then try again.", path.display())]
    Unreadable { path: PathBuf, reason: String },
    /// Something has the name of one of Clawban's entries but isn't what the CLI expects there.
    #[error("\"{key}\" in {} isn't {expected}, so Clawban left the file alone.", path.display())]
    Unexpected {
        path: PathBuf,
        key: String,
        expected: &'static str,
    },
    #[error("{} changed in the meantime. Try again.", .0.display())]
    Changed(PathBuf),
}

/// Whether a CLI tells Clawban how its agents are doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookStatus {
    NotInstalled,
    Installed,
    /// Codex runs a hook only once the user has trusted it. See [`TRUST_HINT`].
    Untrusted,
}

/// The settings files of the CLIs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFiles {
    pub claude_settings: PathBuf,
    pub codex_hooks: PathBuf,
    /// Where Codex notes which hooks the user trusts.
    pub codex_config: PathBuf,
    pub agy_hooks: PathBuf,
}

impl ConfigFiles {
    /// Where they are for the user whose home folder this is.
    pub fn in_home(home: &Path) -> Self {
        Self {
            claude_settings: home.join(".claude/settings.json"),
            codex_hooks: home.join(".codex/hooks.json"),
            codex_config: home.join(".codex/config.toml"),
            agy_hooks: home.join(".gemini/config/hooks.json"),
        }
    }

    /// The file a CLI's hooks are in.
    pub fn hooks_of(&self, cli: RexCli) -> &Path {
        match cli {
            RexCli::Claude => &self.claude_settings,
            RexCli::Codex => &self.codex_hooks,
            RexCli::Agy => &self.agy_hooks,
        }
    }
}

/// A change to one file, not made yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub path: PathBuf,
    /// `None` when there is no file yet.
    pub before: Option<String>,
    pub after: String,
}

/// Installs and removes the hook.
#[derive(Clone, Debug)]
pub struct HookInstaller {
    files: ConfigFiles,
    program: PathBuf,
    state_folder: Option<PathBuf>,
}

impl HookInstaller {
    /// `program` is the `clawban-rex-hook` in the app.
    pub fn new(files: ConfigFiles, program: impl Into<PathBuf>) -> Self {
        Self {
            files,
            program: program.into(),
            state_folder: None,
        }
    }

    /// Has the hook write its state files here instead of in its usual folder.
    #[must_use]
    pub fn with_state_folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.state_folder = Some(folder.into());
        self
    }

    /// What the CLI runs.
    pub fn command(&self, cli: RexCli) -> String {
        let mut command = format!("{} --provider {}", quoted(&self.program), cli_name(cli));
        if let Some(folder) = &self.state_folder {
            command.push_str(" --state-dir ");
            command.push_str(&quoted(folder));
        }
        command
    }

    /// The changes that install the hook. None when it's there already.
    pub fn plan_install(&self, cli: RexCli) -> Result<Vec<Edit>, HookError> {
        let path = self.files.hooks_of(cli);
        let before = read(path)?;
        let command = self.command(cli);
        let text = before.as_deref().filter(|text| !text.trim().is_empty());
        let mut file = Editor::open(path, text.unwrap_or("{}\n"))?;
        match cli {
            RexCli::Agy => file.install_group(&command)?,
            RexCli::Claude | RexCli::Codex => {
                for event in events(cli) {
                    file.install_event(event, &command)?;
                }
            }
        }
        Ok(edit(path, before, file.text))
    }

    /// The changes that take the hook out. None when it isn't there.
    pub fn plan_uninstall(&self, cli: RexCli) -> Result<Vec<Edit>, HookError> {
        let path = self.files.hooks_of(cli);
        let Some(before) = read(path)?.filter(|text| !text.trim().is_empty()) else {
            return Ok(Vec::new());
        };
        let mut file = Editor::open(path, &before)?;
        // Codex keeps its answers by position, so the positions have to be read while the hook is still there.
        let trusted = match cli {
            RexCli::Codex => codex_trust::keys(path, &file.root),
            RexCli::Claude | RexCli::Agy => Vec::new(),
        };
        match cli {
            RexCli::Agy => file.uninstall_group()?,
            RexCli::Claude | RexCli::Codex => file.uninstall_events()?,
        }
        let mut edits = edit(path, Some(before), file.text);
        if !trusted.is_empty()
            && let Some(config) = read(&self.files.codex_config)?
        {
            let after = codex_trust::without(&config, &trusted)
                .map_err(|reason| unreadable(&self.files.codex_config, reason))?;
            edits.extend(edit(&self.files.codex_config, Some(config), after));
        }
        Ok(edits)
    }

    /// Installs the hook. Says whether anything changed.
    pub fn install(&self, cli: RexCli) -> Result<bool, HookError> {
        apply(&self.plan_install(cli)?)
    }

    /// Takes the hook out. Says whether anything changed.
    pub fn uninstall(&self, cli: RexCli) -> Result<bool, HookError> {
        apply(&self.plan_uninstall(cli)?)
    }

    /// Whether the hook is installed for every event, and trusted.
    pub fn status(&self, cli: RexCli) -> Result<HookStatus, HookError> {
        let path = self.files.hooks_of(cli);
        let Some(text) = read(path)?.filter(|text| !text.trim().is_empty()) else {
            return Ok(HookStatus::NotInstalled);
        };
        let root = Editor::open(path, &text)?.root;
        let is_installed = match cli {
            RexCli::Agy => root.get(AGY_GROUP).is_some_and(|group| {
                ["PreInvocation", "Stop"].iter().all(|event| {
                    let hooks = group.get(event).and_then(Node::items);
                    hooks.is_some_and(|hooks| hooks.iter().any(is_ours))
                })
            }),
            RexCli::Claude | RexCli::Codex => events(cli).iter().all(|event| {
                let groups = root
                    .get("hooks")
                    .and_then(|hooks| hooks.get(event)?.items());
                groups.is_some_and(|groups| groups.iter().any(has_ours))
            }),
        };
        if !is_installed {
            return Ok(HookStatus::NotInstalled);
        }
        if cli == RexCli::Codex {
            let keys = codex_trust::keys(path, &root);
            let config = read(&self.files.codex_config)?.unwrap_or_default();
            let trusted = codex_trust::trusted(&config)
                .map_err(|reason| unreadable(&self.files.codex_config, reason))?;
            if !keys.iter().all(|key| trusted.contains(key)) {
                return Ok(HookStatus::Untrusted);
            }
        }
        Ok(HookStatus::Installed)
    }
}

/// Makes the planned changes, each after a backup of the file as it was before Clawban first changed it. Nothing is
/// written when a file isn't what the plan was made from.
pub fn apply(edits: &[Edit]) -> Result<bool, HookError> {
    for edit in edits {
        if read(&edit.path)? != edit.before {
            return Err(HookError::Changed(edit.path.clone()));
        }
    }
    for edit in edits {
        if let Some(before) = &edit.before {
            let backup = backup_of(&edit.path);
            if private_files::read(&backup, u64::MAX)?.is_none() {
                private_files::write_in_shared_folder(&backup, before.as_bytes())?;
            }
        }
        private_files::write_in_shared_folder(&edit.path, edit.after.as_bytes())?;
    }
    Ok(!edits.is_empty())
}

fn backup_of(path: &Path) -> PathBuf {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".clawban.bak");
    backup.into()
}

/// When each CLI calls the hook. Antigravity has a group of its own instead.
const fn events(cli: RexCli) -> &'static [&'static str] {
    match cli {
        RexCli::Claude => &[
            "UserPromptSubmit",
            "PermissionRequest",
            "Notification",
            "Stop",
        ],
        RexCli::Codex => &["UserPromptSubmit", "PermissionRequest", "Stop"],
        RexCli::Agy => &[],
    }
}

/// In single quotes, so a space in the path doesn't split it.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

fn read(path: &Path) -> Result<Option<String>, HookError> {
    let Some(bytes) = private_files::read(path, LARGEST_FILE)? else {
        return Ok(None);
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| unreadable(path, "it isn't UTF-8 text"))
}

fn unreadable(path: &Path, reason: impl ToString) -> HookError {
    HookError::Unreadable {
        path: path.to_owned(),
        reason: reason.to_string(),
    }
}

fn edit(path: &Path, before: Option<String>, after: String) -> Vec<Edit> {
    if before.as_ref() == Some(&after) {
        return Vec::new();
    }
    vec![Edit {
        path: path.to_owned(),
        before,
        after,
    }]
}

/// The command of a hook of Clawban's.
fn our_command(hook: &Node) -> Option<&Node> {
    hook.get("command")
        .filter(|command| command.text().is_some_and(|text| text.contains(PROGRAM)))
}

fn is_ours(hook: &Node) -> bool {
    our_command(hook).is_some()
}

/// A group's hooks. A hook can also stand where a group does.
fn hooks_of(group: &Node) -> &[Node] {
    group
        .get("hooks")
        .and_then(Node::items)
        .unwrap_or(std::slice::from_ref(group))
}

fn has_ours(group: &Node) -> bool {
    hooks_of(group).iter().any(is_ours)
}

/// The text of a settings file and what is where in it. The text is read again after each change.
struct Editor<'a> {
    path: &'a Path,
    text: String,
    root: Node,
}

impl<'a> Editor<'a> {
    fn open(path: &'a Path, text: &str) -> Result<Self, HookError> {
        let root = json_edit::parse(text).map_err(|error| unreadable(path, error))?;
        if !root.is_object() {
            return Err(unreadable(path, "it isn't a JSON object"));
        }
        Ok(Self {
            path,
            text: text.to_owned(),
            root,
        })
    }

    fn set(&mut self, text: String) -> Result<(), HookError> {
        *self = Self::open(self.path, &text)?;
        Ok(())
    }

    fn unexpected(&self, key: &str, expected: &'static str) -> HookError {
        HookError::Unexpected {
            path: self.path.to_owned(),
            key: key.to_owned(),
            expected,
        }
    }

    /// The object of events, if there is one.
    fn hooks(&self) -> Result<Option<&Node>, HookError> {
        match self.root.get("hooks") {
            Some(hooks) if !hooks.is_object() => Err(self.unexpected("hooks", "an object")),
            hooks => Ok(hooks),
        }
    }

    /// Has `event` run `command`, once.
    fn install_event(&mut self, event: &str, command: &str) -> Result<(), HookError> {
        let hook = New::Object(vec![
            ("type", New::Text("command")),
            ("command", New::Text(command)),
        ]);
        let group = New::Object(vec![
            ("matcher", New::Text("")),
            ("hooks", New::List(vec![hook])),
        ]);
        let Some(hooks) = self.hooks()? else {
            let hooks = New::Object(vec![(event, New::List(vec![group]))]);
            return self.set(json_edit::insert(
                &self.text,
                &self.root,
                Some("hooks"),
                &hooks,
            ));
        };
        let Some(groups) = hooks.get(event) else {
            let groups = New::List(vec![group]);
            return self.set(json_edit::insert(&self.text, hooks, Some(event), &groups));
        };
        let Some(items) = groups.items() else {
            return Err(self.unexpected(event, "a list"));
        };
        let ours: Vec<&Node> = items
            .iter()
            .flat_map(hooks_of)
            .filter_map(our_command)
            .collect();
        match ours[..] {
            [] => self.set(json_edit::insert(&self.text, groups, None, &group)),
            // An update moves the app's path, and nothing else.
            [ours] if ours.text() == Some(command) => Ok(()),
            [ours] => {
                let new = json_edit::quoted(command);
                self.set(json_edit::replace(&self.text, ours.span.clone(), &new))
            }
            _ => {
                self.uninstall_event(event)?;
                self.install_event(event, command)
            }
        }
    }

    /// Takes Clawban's hooks out of every event, then the lists and objects that leaves empty.
    fn uninstall_events(&mut self) -> Result<(), HookError> {
        let Some(hooks) = self.hooks()? else {
            return Ok(());
        };
        let with_ours = |event: &&json_edit::Member| {
            let groups = event.value.items();
            groups.is_some_and(|groups| groups.iter().any(has_ours))
        };
        let events: Vec<String> = hooks
            .members()
            .iter()
            .filter(with_ours)
            .map(|event| event.key.clone())
            .collect();
        for event in &events {
            self.uninstall_event(event)?;
        }
        let is_empty = |node: &Node| node.members().is_empty();
        if !events.is_empty() && self.hooks()?.is_some_and(is_empty) {
            self.remove_member(&[], "hooks")?;
        }
        Ok(())
    }

    fn uninstall_event(&mut self, event: &str) -> Result<(), HookError> {
        loop {
            let groups = self.root.get("hooks").and_then(|hooks| hooks.get(event));
            let Some((groups, items)) = groups.and_then(|groups| Some((groups, groups.items()?)))
            else {
                return Ok(());
            };
            let Some(at) = items.iter().position(has_ours) else {
                return match items.is_empty() {
                    true => self.remove_member(&["hooks"], event),
                    false => Ok(()),
                };
            };
            let hooks = items[at]
                .get("hooks")
                .filter(|hooks| hooks.items().is_some());
            let text = match hooks {
                // Somebody else's hooks are in the group too.
                Some(hooks) if !hooks_of(&items[at]).iter().all(is_ours) => {
                    let ours = hooks_of(&items[at]).iter().position(is_ours).unwrap_or(0);
                    json_edit::remove(&self.text, hooks, ours)
                }
                _ => json_edit::remove(&self.text, groups, at),
            };
            self.set(text)?;
        }
    }

    /// Antigravity's hooks: a group with Clawban's name, which is Clawban's as a whole.
    fn install_group(&mut self, command: &str) -> Result<(), HookError> {
        let hook = || {
            New::List(vec![New::Object(vec![
                ("type", New::Text("command")),
                ("command", New::Text(command)),
            ])])
        };
        let group = New::Object(vec![("PreInvocation", hook()), ("Stop", hook())]);
        if let Some(there) = self.root.get(AGY_GROUP) {
            if is(there, &group) {
                return Ok(());
            }
            self.uninstall_group()?;
        }
        self.set(json_edit::insert(
            &self.text,
            &self.root,
            Some(AGY_GROUP),
            &group,
        ))
    }

    fn uninstall_group(&mut self) -> Result<(), HookError> {
        self.remove_member(&[], AGY_GROUP)
    }

    /// Removes the member `key` of the object at `path`, if it's there.
    fn remove_member(&mut self, path: &[&str], key: &str) -> Result<(), HookError> {
        let Some(object) = path.iter().try_fold(&self.root, |node, key| node.get(key)) else {
            return Ok(());
        };
        match object.members().iter().position(|member| member.key == key) {
            Some(at) => self.set(json_edit::remove(&self.text, object, at)),
            None => Ok(()),
        }
    }
}

/// Whether `node` says the same as `new`, in any layout.
fn is(node: &Node, new: &New<'_>) -> bool {
    match (&node.kind, new) {
        (Kind::Text(text), New::Text(new)) => text == new,
        (Kind::Array(items), New::List(new)) => {
            items.len() == new.len() && items.iter().zip(new).all(|(item, new)| is(item, new))
        }
        (Kind::Object(members), New::Object(new)) => {
            members.len() == new.len()
                && new
                    .iter()
                    .all(|(key, new)| node.get(key).is_some_and(|value| is(value, new)))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
