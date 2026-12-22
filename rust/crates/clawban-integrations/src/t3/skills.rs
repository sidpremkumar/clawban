//! The skills and slash commands the composer offers after `/`, found the way T3 Code and the agent CLIs find them.
//!
//! A picked one is sent as `/name arguments` at the start of the prompt, and the agent's CLI expands it. Put it in the
//! text with [`mentions::replace`](clawban_domain::search::mentions::replace).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::search::mentions::Token;

use super::json::{Document, Object};
use super::paths::T3Paths;

const LONGEST_DESCRIPTION: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillKind {
    Skill,
    Command,
}

/// Where a skill comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillSource {
    User,
    Project,
    Plugin,
}

/// A skill or slash command the user can pick.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Skill {
    /// What follows the slash.
    pub name: String,
    pub description: String,
    pub kind: SkillKind,
    pub source: SkillSource,
}

/// The config folder set for Claude in T3's own settings, if there is one.
pub fn config_dir_in_t3(paths: &T3Paths, home: &Path) -> Option<PathBuf> {
    let settings = read_json(&paths.settings()).unwrap_or_default();
    ["providerInstances", "claudeAgent", "config"]
        .iter()
        .try_fold(settings.root(), |object, key| object.object(key))
        .and_then(|config| config.trimmed("homePath"))
        .map(|dir| without_tilde(dir, home))
}

/// The config folder T3 runs Claude with: the one set in T3, else `claude_config_dir` (`$CLAUDE_CONFIG_DIR`), else
/// `~/.claude`.
pub fn config_dir(paths: &T3Paths, claude_config_dir: Option<&str>, home: &Path) -> PathBuf {
    let in_environment = claude_config_dir
        .map(str::trim)
        .filter(|dir| !dir.is_empty());
    config_dir_in_t3(paths, home)
        .or_else(|| in_environment.map(|dir| without_tilde(dir, home)))
        .unwrap_or_else(|| home.join(".claude"))
}

fn without_tilde(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => home.to_owned(),
        Some(rest) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

/// Where skills are looked for.
#[derive(Clone, Copy, Debug)]
pub struct SkillFolders<'a> {
    /// Claude's config folder; see [`config_dir`].
    pub claude: &'a Path,
    /// The user's home folder.
    pub home: &'a Path,
    /// The project the thread works in.
    pub workspace: Option<&'a Path>,
}

impl SkillFolders<'_> {
    /// Everything `runtime` offers. The first of a name wins. Reads many files, so call it off the UI thread.
    pub fn discover(&self, runtime: RuntimeKind) -> Vec<Skill> {
        let settings = Settings::read(self);
        let project = self.workspace.map(|root| root.join(".claude"));
        let user_skills = skills(&self.claude.join("skills"), None, SkillSource::User);
        let project_skills = project
            .iter()
            .flat_map(|dir| skills(&dir.join("skills"), None, SkillSource::Project));
        let user_commands = commands(&self.claude.join("commands"), SkillSource::User);
        let project_commands = project
            .iter()
            .flat_map(|dir| commands(&dir.join("commands"), SkillSource::Project));
        let found: Vec<Skill> = match runtime {
            RuntimeKind::T3 => {
                let plugins = self.plugin_folders(&settings).into_iter();
                let plugins = plugins.flat_map(|plugin| {
                    skills(&plugin.folder, Some(&plugin.name), SkillSource::Plugin)
                });
                user_skills
                    .into_iter()
                    .chain(project_skills)
                    .chain(plugins)
                    .chain(user_commands)
                    .chain(project_commands)
                    .collect()
            }
            // Rex runs several CLIs, so it offers what any of them knows.
            RuntimeKind::Rex => {
                let shared = [".agents/skills", ".gemini/config/skills", ".codex/skills"];
                let shared = shared
                    .iter()
                    .flat_map(|dir| skills(&self.home.join(dir), None, SkillSource::User));
                project_skills
                    .chain(user_skills)
                    .chain(shared)
                    .chain(project_commands)
                    .chain(user_commands)
                    .collect()
            }
        };
        let mut seen = HashSet::new();
        found
            .into_iter()
            .filter(|skill| !settings.is_off(&skill.name) && seen.insert(skill.name.clone()))
            .collect()
    }

    /// The skill folders of the plugins that are on and meant for this project.
    fn plugin_folders(&self, settings: &Settings) -> Vec<PluginFolder> {
        let installed = read_json(&self.claude.join("plugins/installed_plugins.json"));
        let installed = installed.unwrap_or_default();
        let plugins = installed.root().object("plugins");
        let mut folders = Vec::new();
        for (key, _) in plugins.into_iter().flat_map(Object::entries) {
            if settings.plugins.get(key) != Some(&true) {
                continue;
            }
            let places: Vec<_> = plugins
                .into_iter()
                .flat_map(|plugins| plugins.objects(key))
                .filter(|place| self.is_for_workspace(*place))
                .filter_map(|place| place.text("installPath").map(Path::new))
                .collect();
            let place = places.iter().find(|p| p.exists()).or(places.first());
            if let Some(place) = place {
                folders.extend(skill_folders(place, key));
            }
        }
        folders
    }

    fn is_for_workspace(&self, place: Object<'_>) -> bool {
        match place.text("scope") {
            Some("user" | "managed") => true,
            Some(_) => {
                let project = place.text("projectPath").map(|p| normalized(Path::new(p)));
                project.is_some() && project == self.workspace.map(normalized)
            }
            None => false,
        }
    }
}

/// Claude's settings about skills.
#[derive(Default)]
struct Settings {
    overrides: HashMap<String, String>,
    plugins: HashMap<String, bool>,
}

impl Settings {
    /// The user's, then the project's shared and local ones; later files win.
    fn read(folders: &SkillFolders<'_>) -> Self {
        let mut settings = Self::default();
        let in_project = [".claude/settings.json", ".claude/settings.local.json"];
        let in_project = in_project
            .iter()
            .filter_map(|file| Some(folders.workspace?.join(file)));
        for path in [folders.claude.join("settings.json")]
            .into_iter()
            .chain(in_project)
        {
            let Some(file) = read_json(&path) else {
                continue;
            };
            let entries = |key| {
                let object = file.root().object(key);
                object.into_iter().flat_map(Object::entries)
            };
            for (name, value) in entries("skillOverrides") {
                if let Some(value) = value.as_str() {
                    settings.overrides.insert(name.to_owned(), value.to_owned());
                }
            }
            for (name, value) in entries("enabledPlugins") {
                match value.as_bool() {
                    Some(on) => settings.plugins.insert(name.to_owned(), on),
                    None => settings.plugins.remove(name),
                };
            }
        }
        settings
    }

    fn is_off(&self, skill: &str) -> bool {
        self.overrides.get(skill).is_some_and(|word| word == "off")
    }
}

fn read_json(path: &Path) -> Option<Document> {
    Document::parse(&fs::read_to_string(path).ok()?)
}

/// `path` without `.` and `..`, whether or not it exists.
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

struct PluginFolder {
    folder: PathBuf,
    /// Goes before each skill's name: `plugin:skill`.
    name: String,
}

/// The skill folders of the plugin at `place`, installed as `key` (`name@market`).
fn skill_folders(place: &Path, key: &str) -> Vec<PluginFolder> {
    let manifest = read_json(&place.join(".claude-plugin/plugin.json")).unwrap_or_default();
    let manifest = manifest.root();
    let named = manifest.text("name").filter(|name| !name.is_empty());
    let name = named.unwrap_or_else(|| key.split('@').next().unwrap_or_default());
    if name.is_empty() {
        return Vec::new();
    }
    let usual = place.join("skills");
    let has_usual = usual.exists();
    let mut folders = Vec::new();
    if has_usual {
        folders.push(usual);
    }
    let declared = manifest
        .texts("skills")
        .or_else(|| Some(vec![manifest.text("skills")?]));
    match declared {
        Some(declared) => {
            let base = normalized(place);
            let inside = declared
                .into_iter()
                .map(|folder| normalized(&place.join(folder)))
                .filter(|folder| folder.starts_with(&base));
            folders.extend(inside);
        }
        // The plugin is itself one skill.
        None if !has_usual && place.join("SKILL.md").exists() => folders.push(place.to_owned()),
        None => {}
    }
    let folder = |folder| PluginFolder {
        folder,
        name: name.to_owned(),
    };
    folders.into_iter().map(folder).collect()
}

/// The names in `folder` that aren't hidden, sorted.
fn children(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<_> = entries
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// The skills in `folder`, one per subfolder. A plugin's are called `plugin:folder`, and its folder may be one itself.
fn skills(folder: &Path, plugin: Option<&str>, source: SkillSource) -> Vec<Skill> {
    let own_name = folder.file_name().and_then(|name| name.to_str());
    let itself = plugin
        .and(own_name)
        .map(|name| (name.to_owned(), folder.to_owned()));
    let inside = children(folder)
        .into_iter()
        .map(|name| (name.clone(), folder.join(name)));
    itself
        .into_iter()
        .chain(inside)
        .filter_map(|(name, folder)| {
            let file = SkillFile::read(&folder.join("SKILL.md"))?;
            let name = match plugin {
                Some(plugin) => format!("{plugin}:{name}"),
                None => file.name().unwrap_or(name),
            };
            Some(file.skill(name, SkillKind::Skill, source))
        })
        .collect()
}

/// The commands in `folder`, one per Markdown file.
fn commands(folder: &Path, source: SkillSource) -> Vec<Skill> {
    let command = |file: String| {
        let name = file.strip_suffix(".md")?;
        let file = SkillFile::read(&folder.join(&file))?;
        Some(file.skill(name.to_owned(), SkillKind::Command, source))
    };
    children(folder).into_iter().filter_map(command).collect()
}

/// A Markdown file the user may invoke.
struct SkillFile {
    fields: BTreeMap<String, String>,
    text: String,
}

impl SkillFile {
    fn read(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        let fields = frontmatter(&text);
        let is_hidden = fields
            .get("user-invocable")
            .is_some_and(|value| value.eq_ignore_ascii_case("false"));
        (!is_hidden).then_some(Self { fields, text })
    }

    fn name(&self) -> Option<String> {
        self.fields.get("name").filter(|n| !n.is_empty()).cloned()
    }

    fn skill(&self, name: String, kind: SkillKind, source: SkillSource) -> Skill {
        let described = self.fields.get("description").cloned();
        Skill {
            name,
            description: described.unwrap_or_else(|| first_line(body(&self.text))),
            kind,
            source,
        }
    }
}

/// The lines between the `---` that opens `text` and the next one, and what follows. `None` without an opening.
fn split_frontmatter(text: &str) -> Option<(Vec<&str>, Option<&str>)> {
    let mut lines = text.split_inclusive('\n');
    let mut at = lines.next().filter(|line| line.trim() == "---")?.len();
    let mut inside = Vec::new();
    for line in lines {
        at += line.len();
        if line.trim() == "---" {
            return Some((inside, Some(&text[at..])));
        }
        inside.push(line);
    }
    Some((inside, None))
}

/// The plain `key: value` lines of the YAML that opens `text`. Nested values are left out.
fn frontmatter(text: &str) -> BTreeMap<String, String> {
    let lines = split_frontmatter(text).map_or_else(Vec::new, |(lines, _)| lines);
    let field = |line: &str| {
        if line.starts_with([' ', '\t']) {
            return None;
        }
        let (key, value) = line.split_once(':')?;
        let value = value.trim();
        let quoted = ['"', '\''].iter().find_map(|quote| {
            let rest = value.strip_prefix(*quote)?;
            rest.strip_suffix(*quote)
        });
        Some((key.trim().to_owned(), quoted.unwrap_or(value).to_owned()))
    };
    lines.into_iter().filter_map(field).collect()
}

fn body(text: &str) -> &str {
    let split = split_frontmatter(text);
    split.and_then(|(_, body)| body).unwrap_or(text)
}

fn first_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line.unwrap_or_default().trim_start_matches('#').trim();
    if line.chars().count() <= LONGEST_DESCRIPTION {
        return line.to_owned();
    }
    let cut = line.chars().take(LONGEST_DESCRIPTION - 1);
    cut.chain(['…']).collect()
}

/// The skills whose name contains `query`, those that start with it first, then those whose description does.
pub fn filter<'a>(skills: &'a [Skill], query: &str) -> Vec<&'a Skill> {
    let query = query.to_lowercase();
    let rank = |skill: &Skill| {
        let name = skill.name.to_lowercase();
        if name.starts_with(&query) {
            Some(0)
        } else if name.contains(&query) {
            Some(1)
        } else {
            let description = skill.description.to_lowercase();
            description.contains(&query).then_some(2)
        }
    };
    let mut found: Vec<_> = skills
        .iter()
        .filter_map(|skill| Some((rank(skill)?, skill)))
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, skill)| skill).collect()
}

/// The `/word` being typed at `cursor`, a byte offset. The slash starts the text or follows whitespace, and a path such
/// as `/usr/bin` isn't one.
pub fn slash_token(text: &str, cursor: usize) -> Option<Token<'_>> {
    let before = text.get(..cursor)?;
    let start = before
        .char_indices()
        .rfind(|(_, c)| c.is_whitespace())
        .map_or(0, |(at, space)| at + space.len_utf8());
    let query = before[start..].strip_prefix('/')?;
    (!query.contains('/')).then_some(Token {
        range: start..cursor,
        query,
    })
}

#[cfg(test)]
mod tests;
