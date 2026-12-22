//! Installing `clawban-rex-hook` in the settings of Claude Code, Codex and Antigravity, and taking it out again.
//!
//! The files are the user's. A change touches this installer's own entries and no other byte, is written in one step
//! after a backup, and never goes through a link.
//!
//! An entry is the installer's own only when its command runs the very program the installer was made for. The shipped
//! Clawban installs a `clawban-rex-hook` too, in the same files: its entries, or any other copy's, are somebody else's.

mod codex_trust;
pub mod json_edit;

use std::fs::{self, DirBuilder};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};

use clawban_domain::agent_runtime::RexCli;
use json_edit::{New, Node};

pub use codex_trust::TRUST_HINT;

use super::cli_name;
use super::private_files::{self, FileError};

/// The shipped app's group is `clawban:rex`, and it replaces or removes that one whole.
const AGY_GROUP: &str = "clawban-rune:rex";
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
    /// The installer's program is there, but not everywhere or not with the command it would write now: an entry without
    /// `--state-dir`, say, whose hook writes nothing. Installing again repairs it.
    Outdated,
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
    state_folder: PathBuf,
}

impl HookInstaller {
    /// `program` is the `clawban-rex-hook` in the app, and `state_folder` is where it writes its state files: a folder
    /// in the app's own data folder, never the shipped app's. The hook writes nothing unless it's told where.
    pub fn new(
        files: ConfigFiles,
        program: impl Into<PathBuf>,
        state_folder: impl Into<PathBuf>,
    ) -> Self {
        Self {
            files,
            program: program.into(),
            state_folder: state_folder.into(),
        }
    }

    /// What the CLI runs.
    pub fn command(&self, cli: RexCli) -> String {
        format!(
            "{} --provider {} --state-dir {}",
            quoted(&self.program),
            cli_name(cli),
            quoted(&self.state_folder)
        )
    }

    fn ours(&self) -> Ours {
        Ours(quoted(&self.program))
    }

    /// The changes that install the hook. None when it's there already.
    pub fn plan_install(&self, cli: RexCli) -> Result<Vec<Edit>, HookError> {
        let path = self.files.hooks_of(cli);
        let before = read_through_links(path)?;
        let text = before.as_deref().filter(|text| !text.trim().is_empty());
        let after = self.installed_in(cli, text.unwrap_or("{}\n"))?;
        Ok(edit(path, before, after))
    }

    /// `text`, a CLI's settings, with the hook installed. The same text when it is already, just as it should be.
    fn installed_in(&self, cli: RexCli, text: &str) -> Result<String, HookError> {
        let command = self.command(cli);
        let ours = self.ours();
        let mut file = Editor::open(self.files.hooks_of(cli), text, &ours)?;
        let hook = New::Object(vec![
            ("type", New::Text("command")),
            ("command", New::Text(&command)),
        ]);
        let (container, entry) = match cli {
            RexCli::Agy => (file.agy_group()?, hook),
            RexCli::Claude | RexCli::Codex => {
                let matcher = ("matcher", New::Text(""));
                let group = New::Object(vec![matcher, ("hooks", New::List(vec![hook]))]);
                ("hooks".to_owned(), group)
            }
        };
        for event in events(cli) {
            file.install_event(&container, event, &command, &entry)?;
        }
        Ok(file.text)
    }

    /// The changes that take the hook out. None when it isn't there.
    pub fn plan_uninstall(&self, cli: RexCli) -> Result<Vec<Edit>, HookError> {
        let path = self.files.hooks_of(cli);
        let Some(before) = read_through_links(path)?.filter(|text| !text.trim().is_empty()) else {
            return Ok(Vec::new());
        };
        let ours = self.ours();
        let mut file = Editor::open(path, &before, &ours)?;
        // Codex keeps its answers by position, so the positions have to be read while the hook is still there.
        let trusted = match cli {
            RexCli::Codex => codex_trust::keys(path, &file.root, &ours),
            RexCli::Claude | RexCli::Agy => Vec::new(),
        };
        match cli {
            RexCli::Agy => file.uninstall_groups()?,
            RexCli::Claude | RexCli::Codex => file.uninstall_events("hooks")?,
        }
        let mut edits = edit(path, Some(before), file.text);
        if !trusted.is_empty()
            && let Some(config) = read_through_links(&self.files.codex_config)?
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

    /// Whether the hook is installed as [`Self::install`] would do it now, and trusted.
    pub fn status(&self, cli: RexCli) -> Result<HookStatus, HookError> {
        let path = self.files.hooks_of(cli);
        let Some(text) = read_through_links(path)?.filter(|text| !text.trim().is_empty()) else {
            return Ok(HookStatus::NotInstalled);
        };
        let ours = self.ours();
        let file = Editor::open(path, &text, &ours)?;
        let root = &file.root;
        let is_there = match cli {
            RexCli::Agy => !file.agy_groups().is_empty(),
            RexCli::Claude | RexCli::Codex => {
                root.get("hooks").is_some_and(|hooks| ours.is_under(hooks))
            }
        };
        if !is_there {
            return Ok(HookStatus::NotInstalled);
        }
        if self.installed_in(cli, &text)? != text {
            return Ok(HookStatus::Outdated);
        }
        if cli == RexCli::Codex {
            let keys = codex_trust::keys(path, root, &ours);
            let config = read_through_links(&self.files.codex_config)?.unwrap_or_default();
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
        if read_through_links(&edit.path)? != edit.before {
            return Err(HookError::Changed(edit.path.clone()));
        }
    }
    for edit in edits {
        if let Some(folder) = edit.path.parent() {
            let mut private = DirBuilder::new();
            let made = private.recursive(true).mode(0o700).create(folder);
            made.map_err(|why| FileError::io(folder, why))?;
        }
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

/// Not `.clawban.bak`: that is the shipped app's, which makes its own only when there is none.
fn backup_of(path: &Path) -> PathBuf {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".clawban-rune.bak");
    backup.into()
}

/// When each CLI calls the hook.
const fn events(cli: RexCli) -> &'static [&'static str] {
    match cli {
        RexCli::Claude => &[
            "UserPromptSubmit",
            "PermissionRequest",
            "Notification",
            "Stop",
        ],
        RexCli::Codex => &["UserPromptSubmit", "PermissionRequest", "Stop"],
        RexCli::Agy => &["PreInvocation", "Stop"],
    }
}

/// In single quotes, so a space in the path doesn't split it.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// The user's settings file, or `None` when there is none yet. One that lies under a linked folder is refused.
pub fn read(path: &Path) -> Result<Option<String>, HookError> {
    no_links_to(path)?;
    read_through_links(path)
}

/// The same, for the hooks, which accept a link higher up, such as `~/.gemini` for `~/.gemini/config/hooks.json`.
/// Nothing is written into a folder that is a link itself: [`private_files`] refuses that.
fn read_through_links(path: &Path) -> Result<Option<String>, HookError> {
    let Some(bytes) = private_files::read(path, LARGEST_FILE)? else {
        return Ok(None);
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| unreadable(path, "it isn't UTF-8 text"))
}

/// Refuses a file that a link in any folder above it leads elsewhere. macOS has three such links of its own.
fn no_links_to(path: &Path) -> Result<(), FileError> {
    const OF_THE_SYSTEM: [&str; 3] = ["/var", "/tmp", "/etc"];
    for folder in path.ancestors().skip(1) {
        let found = match fs::symlink_metadata(folder) {
            Ok(found) => found,
            Err(why) if why.kind() == ErrorKind::NotFound => continue,
            Err(why) => return Err(FileError::io(folder, why)),
        };
        let is_known = found.is_symlink()
            && found.uid() == 0
            && OF_THE_SYSTEM.iter().any(|known| folder == Path::new(known));
        if !found.is_dir() && !is_known {
            return Err(FileError::Unsafe(folder.to_owned()));
        }
    }
    Ok(())
}

/// What is at `path` isn't what the CLI expects there.
pub fn unreadable(path: &Path, reason: impl ToString) -> HookError {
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

/// Tells an installer's own hooks from everybody else's, by the quoted path of its program.
struct Ours(String);

impl Ours {
    /// The command of `hook`, when it runs this very program.
    fn command<'n>(&self, hook: &'n Node) -> Option<&'n Node> {
        hook.get("command").filter(|command| {
            let arguments = command.text().and_then(|text| text.strip_prefix(&self.0));
            // Anything but a space would go on with the path.
            arguments.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
    }

    fn is(&self, hook: &Node) -> bool {
        self.command(hook).is_some()
    }

    /// Whether one of the hooks of `group` is.
    fn is_in(&self, group: &Node) -> bool {
        hooks_of(group).iter().any(|hook| self.is(hook))
    }

    /// Whether one of the hooks of an object of events is.
    fn is_under(&self, events: &Node) -> bool {
        events.members().iter().any(|event| {
            let entries = event.value.items().unwrap_or_default();
            entries.iter().any(|entry| self.is_in(entry))
        })
    }
}

/// A group's hooks. A hook can also stand where a group does.
fn hooks_of(group: &Node) -> &[Node] {
    group
        .get("hooks")
        .and_then(Node::items)
        .unwrap_or(std::slice::from_ref(group))
}

/// The text of a settings file and what is where in it. The text is read again after each change.
struct Editor<'a> {
    path: &'a Path,
    text: String,
    root: Node,
    ours: &'a Ours,
}

impl<'a> Editor<'a> {
    fn open(path: &'a Path, text: &str, ours: &'a Ours) -> Result<Self, HookError> {
        let root = json_edit::parse(text).map_err(|error| unreadable(path, error))?;
        if !root.is_object() {
            return Err(unreadable(path, "it isn't a JSON object"));
        }
        Ok(Self {
            path,
            text: text.to_owned(),
            root,
            ours,
        })
    }

    fn set(&mut self, text: String) -> Result<(), HookError> {
        *self = Self::open(self.path, &text, self.ours)?;
        Ok(())
    }

    fn unexpected(&self, key: &str, expected: &'static str) -> HookError {
        HookError::Unexpected {
            path: self.path.to_owned(),
            key: key.to_owned(),
            expected,
        }
    }

    /// The object of events called `container`, if there is one.
    fn events_of(&self, container: &str) -> Result<Option<&Node>, HookError> {
        match self.root.get(container) {
            Some(events) if !events.is_object() => Err(self.unexpected(container, "an object")),
            events => Ok(events),
        }
    }

    /// Has `event` in `container` run `command`, once. `entry` is what is added for that when nothing does yet.
    fn install_event(
        &mut self,
        container: &str,
        event: &str,
        command: &str,
        entry: &New<'_>,
    ) -> Result<(), HookError> {
        let entries = || New::List(vec![entry.clone()]);
        let Some(events) = self.events_of(container)? else {
            let events = New::Object(vec![(event, entries())]);
            return self.set(json_edit::insert(
                &self.text,
                &self.root,
                Some(container),
                &events,
            ));
        };
        let Some(there) = events.get(event) else {
            return self.set(json_edit::insert(
                &self.text,
                events,
                Some(event),
                &entries(),
            ));
        };
        let Some(items) = there.items() else {
            return Err(self.unexpected(event, "a list"));
        };
        let ours: Vec<&Node> = items
            .iter()
            .flat_map(hooks_of)
            .filter_map(|hook| self.ours.command(hook))
            .collect();
        match ours[..] {
            [] => self.set(json_edit::insert(&self.text, there, None, entry)),
            // An update changes what the program is told, and nothing else.
            [ours] if ours.text() == Some(command) => Ok(()),
            [ours] => {
                let new = json_edit::quoted(command);
                self.set(json_edit::replace(&self.text, ours.span.clone(), &new))
            }
            _ => {
                self.uninstall_event(container, event)?;
                self.install_event(container, event, command, entry)
            }
        }
    }

    /// Takes the installer's hooks out of every event in `container`, then the lists and objects that leaves empty.
    fn uninstall_events(&mut self, container: &str) -> Result<(), HookError> {
        let Some(events) = self.events_of(container)? else {
            return Ok(());
        };
        let with_ours = |event: &&json_edit::Member| {
            let entries = event.value.items().unwrap_or_default();
            entries.iter().any(|entry| self.ours.is_in(entry))
        };
        let events: Vec<String> = events
            .members()
            .iter()
            .filter(with_ours)
            .map(|event| event.key.clone())
            .collect();
        for event in &events {
            self.uninstall_event(container, event)?;
        }
        let is_empty = |node: &Node| node.members().is_empty();
        if !events.is_empty() && self.events_of(container)?.is_some_and(is_empty) {
            self.remove_member(&[], container)?;
        }
        Ok(())
    }

    fn uninstall_event(&mut self, container: &str, event: &str) -> Result<(), HookError> {
        loop {
            let groups = self
                .root
                .get(container)
                .and_then(|events| events.get(event));
            let Some((groups, items)) = groups.and_then(|groups| Some((groups, groups.items()?)))
            else {
                return Ok(());
            };
            let Some(at) = items.iter().position(|group| self.ours.is_in(group)) else {
                return match items.is_empty() {
                    true => self.remove_member(&[container], event),
                    false => Ok(()),
                };
            };
            let hooks = items[at]
                .get("hooks")
                .filter(|hooks| hooks.items().is_some());
            let is_ours = |hook: &Node| self.ours.is(hook);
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

    /// The named groups of Antigravity's that run the installer's hook.
    fn agy_groups(&self) -> Vec<String> {
        let groups = self.root.members().iter();
        groups
            .filter(|group| self.ours.is_under(&group.value))
            .map(|group| group.key.clone())
            .collect()
    }

    /// The name of the one group for the installer's hook: the group it's in, else a name nobody uses. Another copy of
    /// Clawban may have the usual name.
    fn agy_group(&mut self) -> Result<String, HookError> {
        let mut groups = self.agy_groups();
        if groups.len() > 1 {
            self.uninstall_groups()?;
            groups.clear();
        }
        let names = (2..).map(|number| format!("{AGY_GROUP}-{number}"));
        let free = std::iter::once(AGY_GROUP.to_owned())
            .chain(names)
            .find(|name| self.root.get(name).is_none());
        Ok(groups.pop().or(free).unwrap_or_default())
    }

    fn uninstall_groups(&mut self) -> Result<(), HookError> {
        for group in self.agy_groups() {
            self.uninstall_events(&group)?;
        }
        Ok(())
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

#[cfg(test)]
mod tests;
