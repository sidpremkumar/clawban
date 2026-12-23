//! The one-time import of the Swift app's preferences, from a file `defaults export` wrote.
//!
//! The preferences themselves are never read from `~/Library/Preferences`: `cfprefsd` keeps recent changes in memory,
//! so that file can be behind.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use clawban_domain::agent_runtime::RexCli;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::color::HexColor;
use clawban_domain::ids::{CanvasId, CardId, LinearProjectId, MissionId};
use clawban_domain::time::Timestamp;
use plist::{Dictionary, Value};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::file::{Saved, SettingsError, Stored};
use super::local_repos::LocalRepo;
use super::ui_state::{CaptainPanel, PanelTab, UiState};
use super::{ReviewAction, RoleKey, Settings};
use crate::lock::LockedRoot;
use crate::seed::Seed;

/// Writes the Swift app's preferences to a file, without changing them. The real one runs
/// `defaults export com.sidpremkumar.clawban <file>`.
pub trait PrefsExporter {
    /// Fills `to`, a private file that exists and is empty, with a property list.
    fn export(&self, to: &Path) -> std::io::Result<()>;
}

/// Preferences that were exported earlier.
#[derive(Clone, Debug)]
pub struct ExportedFile(pub PathBuf);

impl PrefsExporter for ExportedFile {
    fn export(&self, to: &Path) -> std::io::Result<()> {
        std::fs::copy(&self.0, to).map(|_| ())
    }
}

/// Where one of the Swift app's preferences went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Home {
    /// This field of `settings.json`.
    Settings(&'static str),
    /// This field of `ui-state.json`.
    UiState(&'static str),
    /// Nowhere, because of this.
    Dropped(&'static str),
}

const RESTARTS: &str = "the Swift app's record of the MCP sessions it restarted";

/// Every preference of the Swift app. `docs/settings-keys.md` has the same list with types and defaults.
pub const KEYS: &[(&str, Home)] = &[
    ("ClawbanBetaUpdates", Home::Settings("app.betaUpdates")),
    ("boardScrollX", Home::UiState("boards.scrollX")),
    ("cardPanelWidth", Home::UiState("panels.card")),
    (
        "clawban.bridgeGroupByBoard",
        Home::UiState("bridge.groupByBoard"),
    ),
    ("clawban.dockBadgeEnabled", Home::Settings("app.dockBadge")),
    (
        "clawban.remindAfterHours",
        Home::Settings("reminders.afterHours"),
    ),
    (
        "clawban.remindWaitingThreads",
        Home::Settings("reminders.waitingThreads"),
    ),
    ("clawbanAppearanceMode", Home::Settings("appearance.mode")),
    (
        "clawbanCustomRoleColors",
        Home::Settings("appearance.roleColors"),
    ),
    (
        "clawbanSyncLinearStatusColors",
        Home::Settings("appearance.syncLinearStatusColors"),
    ),
    ("clawbanThemeSelection", Home::Settings("appearance.theme")),
    (
        "completedBoards.collapsed",
        Home::UiState("collapsed.completedBoards"),
    ),
    ("dueToday.auto", Home::Settings("dueToday.auto")),
    (
        "dueToday.includeOverdue",
        Home::Settings("dueToday.includeOverdue"),
    ),
    (
        "dueToday.instructions",
        Home::Settings("dueToday.instructions"),
    ),
    (
        "dueToday.startMaster",
        Home::Settings("dueToday.startCaptain"),
    ),
    ("gettingStarted.seen.v2", Home::Settings("app.tourSeen")),
    ("grafanaURL", Home::Settings("grafana.url")),
    ("linearOpenTarget", Home::Settings("links.linear")),
    ("linearTeamKeys", Home::Settings("linear.teamKeys")),
    (
        "loudWorkingCards",
        Home::Settings("appearance.loudWorkingCards"),
    ),
    ("masterInstructions", Home::Settings("captain.instructions")),
    ("masterPanelStates", Home::UiState("boards.captainPanels")),
    ("masterPanelWidth", Home::UiState("panels.captain")),
    ("mcpSessionAutoRestarts", Home::Dropped(RESTARTS)),
    ("mcpSessionLastRestartAt", Home::Dropped(RESTARTS)),
    ("mcpSessionsRestartedForBuild.v2", Home::Dropped(RESTARTS)),
    (
        "missionMaxParallelStages",
        Home::Settings("missions.maxParallelStages"),
    ),
    ("perfTimingsEnabled", Home::Settings("app.perfTimings")),
    (
        "prOpenCustomTemplate",
        Home::Settings("links.pullRequestTemplate"),
    ),
    ("prOpenTarget", Home::Settings("links.pullRequests")),
    ("quickAddBoard", Home::Settings("app.quickAddBoard")),
    ("review.actions", Home::Settings("review.actions")),
    ("review.bots", Home::Settings("review.bots")),
    ("review.chatWidth", Home::UiState("panels.reviewChat")),
    ("review.mergeMethod", Home::Settings("review.mergeMethod")),
    ("rexCustomArgs.agy", Home::Settings("rex.arguments.agy")),
    (
        "rexCustomArgs.claude",
        Home::Settings("rex.arguments.claude"),
    ),
    ("rexCustomArgs.codex", Home::Settings("rex.arguments.codex")),
    ("rexDefaultCLI.card", Home::Settings("rex.defaultCli.card")),
    (
        "rexDefaultCLI.mate",
        Home::Settings("rex.defaultCli.captain"),
    ),
    (
        "rexDefaultCLI.minion",
        Home::Settings("rex.defaultCli.minion"),
    ),
    ("rexEnabled", Home::Settings("rex.enabled")),
    ("rexLocalRepos", Home::Settings("rex.localRepos")),
    (
        "rexOnboardingBannerDismissed",
        Home::UiState("dismissed.rexBanner"),
    ),
    ("sessionLinkOpenTarget", Home::Settings("links.sessions")),
    (
        "sidebarActiveAgentsCollapsed",
        Home::UiState("collapsed.activeAgents"),
    ),
    ("sidebarWidth", Home::UiState("panels.sidebar")),
    ("statusColors", Home::Settings("appearance.statusColors")),
    (
        "suggestedMates.collapsed",
        Home::UiState("collapsed.suggestedCaptains"),
    ),
    (
        "suggestedMates.dismissed",
        Home::UiState("dismissed.suggestedCaptains"),
    ),
    ("t3Model", Home::Settings("t3.model")),
    ("t3Model.agent", Home::Settings("t3.models.agent")),
    ("t3Model.mate", Home::Settings("t3.models.captain")),
    ("t3Model.minion", Home::Settings("t3.models.minion")),
    ("t3Provider", Home::Settings("t3.provider")),
    ("uiZoom", Home::UiState("zoom")),
];

/// How macOS and the frameworks in the Swift app begin the names of what they keep in its preferences.
const FRAMEWORK_KEYS: &[&str] = &["NS", "SU", "Apple", "com.apple.", "WebKit"];

/// Why no preferences were imported.
#[derive(Debug, thiserror::Error)]
pub enum PrefsError {
    #[error("there are settings here already, so nothing was imported over them")]
    AlreadyThere,
    #[error("the preferences couldn't be exported: {0}")]
    Export(#[source] std::io::Error),
    #[error("the exported preferences aren't a property list")]
    Unreadable,
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

/// What an import of preferences did: key names and counts only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrefsReport {
    /// Preferences that were set and came across.
    pub imported: BTreeSet<&'static str>,
    /// Preferences that were set and aren't kept, by [`Home::Dropped`].
    pub dropped: BTreeMap<&'static str, &'static str>,
    /// Preferences with a value Clawban can't read, all of it or a part; the default stands in.
    pub unreadable: BTreeSet<&'static str>,
    /// Keys nothing here knows.
    pub unrecognised: BTreeSet<String>,
    /// Keys that belong to macOS or to Sparkle.
    pub framework: usize,
}

impl fmt::Display for PrefsReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Preferences imported: {}", self.imported.len())?;
        writeln!(f, "Preferences dropped: {}", self.dropped.len())?;
        for (key, why) in &self.dropped {
            writeln!(f, "  {key} ({why})")?;
        }
        writeln!(f, "Preferences not readable: {}", self.unreadable.len())?;
        for key in &self.unreadable {
            writeln!(f, "  {key}")?;
        }
        writeln!(f, "Preferences not recognised: {}", self.unrecognised.len())?;
        for key in &self.unrecognised {
            writeln!(f, "  {key}")?;
        }
        write!(
            f,
            "Keys of macOS and Sparkle, left alone: {}",
            self.framework
        )
    }
}

/// Settings made from preferences.
#[derive(Clone, Debug)]
pub struct ImportedPrefs {
    pub settings: Settings,
    pub ui_state: UiState,
    pub report: PrefsReport,
}

/// Reads the preferences and writes nothing.
pub fn dry_run(exporter: &dyn PrefsExporter, seed: Seed) -> Result<ImportedPrefs, PrefsError> {
    let file = tempfile::NamedTempFile::new().map_err(PrefsError::Export)?;
    exporter.export(file.path()).map_err(PrefsError::Export)?;
    let prefs = Value::from_file(file.path())
        .ok()
        .and_then(Value::into_dictionary)
        .ok_or(PrefsError::Unreadable)?;
    Ok(Reader::new(prefs, seed).read())
}

/// Imports the preferences into a folder that has no settings yet.
pub fn import(
    into: &LockedRoot,
    exporter: &dyn PrefsExporter,
    now: Timestamp,
    seed: Seed,
) -> Result<ImportedPrefs, PrefsError> {
    let root = into.root();
    if Settings::path(root).symlink_metadata().is_ok() {
        return Err(PrefsError::AlreadyThere);
    }
    let imported = dry_run(exporter, seed)?;
    // The settings come last: while they aren't there, the import can run again.
    let mut ui_state = Saved::<UiState>::load(root, now)?;
    ui_state.value = imported.ui_state.clone();
    ui_state.save()?;
    Saved::new(root, imported.settings.clone()).save()?;
    Ok(imported)
}

/// Takes the preferences one by one and keeps the books.
struct Reader {
    prefs: Dictionary,
    report: PrefsReport,
    seed: Seed,
}

impl Reader {
    fn new(prefs: Dictionary, seed: Seed) -> Self {
        Self {
            prefs,
            report: PrefsReport::default(),
            seed,
        }
    }

    fn read(mut self) -> ImportedPrefs {
        let settings = self.settings();
        let ui_state = self.ui_state();
        for (key, home) in KEYS {
            if let Home::Dropped(why) = home
                && self.prefs.remove(key).is_some()
            {
                self.report.dropped.insert(key, why);
            }
        }
        for (key, _) in std::mem::take(&mut self.prefs) {
            if FRAMEWORK_KEYS.iter().any(|start| key.starts_with(start)) {
                self.report.framework += 1;
            } else {
                self.report.unrecognised.insert(key);
            }
        }
        ImportedPrefs {
            settings,
            ui_state,
            report: self.report,
        }
    }

    fn settings(&mut self) -> Settings {
        let mut s = Settings::default();
        self.set("ClawbanBetaUpdates", &mut s.app.beta_updates, bool_of);
        self.set("gettingStarted.seen.v2", &mut s.app.tour_seen, bool_of);
        self.set(
            "quickAddBoard",
            &mut s.app.quick_add_board,
            optional(parsed),
        );
        self.set("perfTimingsEnabled", &mut s.app.perf_timings, bool_of);
        self.set("clawban.dockBadgeEnabled", &mut s.app.dock_badge, bool_of);

        let look = &mut s.appearance;
        self.set("clawbanThemeSelection", &mut look.theme, string);
        self.set("clawbanAppearanceMode", &mut look.mode, named);
        let sync = &mut look.sync_linear_status_colors;
        self.set("clawbanSyncLinearStatusColors", sync, bool_of);
        self.set("statusColors", &mut look.status_colors, bool_of);
        self.set("loudWorkingCards", &mut look.loud_working_cards, bool_of);
        self.entries("clawbanCustomRoleColors", |role, color| {
            let role: ColumnRole = from_name(role)?;
            let color = HexColor::parse(color.as_string()?)?;
            look.role_colors.insert(RoleKey(role), color);
            Some(())
        });

        let links = &mut s.links;
        self.set("linearOpenTarget", &mut links.linear, optional(named));
        self.set("prOpenTarget", &mut links.pull_requests, optional(named));
        let template = &mut links.pull_request_template;
        self.set("prOpenCustomTemplate", template, string);
        self.set("sessionLinkOpenTarget", &mut links.sessions, named);

        let remind = &mut s.reminders;
        self.set(
            "clawban.remindWaitingThreads",
            &mut remind.waiting_threads,
            bool_of,
        );
        self.set("clawban.remindAfterHours", &mut remind.after_hours, count);
        self.set("masterInstructions", &mut s.captain.instructions, string);
        let parallel = &mut s.missions.max_parallel_stages;
        self.set("missionMaxParallelStages", parallel, count);

        let due = &mut s.due_today;
        self.set("dueToday.auto", &mut due.auto, bool_of);
        self.set("dueToday.includeOverdue", &mut due.include_overdue, bool_of);
        self.set("dueToday.startMaster", &mut due.start_captain, bool_of);
        self.set("dueToday.instructions", &mut due.instructions, string);

        let t3 = &mut s.t3;
        self.set("t3Provider", &mut t3.provider, optional(string));
        self.set("t3Model", &mut t3.model, optional(string));
        self.set(
            "t3Model.mate",
            &mut t3.models.captain,
            optional(thread_model),
        );
        self.set(
            "t3Model.minion",
            &mut t3.models.minion,
            optional(thread_model),
        );
        self.set(
            "t3Model.agent",
            &mut t3.models.agent,
            optional(thread_model),
        );

        let rex = &mut s.rex;
        self.set("rexEnabled", &mut rex.enabled, bool_of);
        self.set(
            "rexDefaultCLI.card",
            &mut rex.default_cli.card,
            named::<RexCli>,
        );
        self.set("rexDefaultCLI.mate", &mut rex.default_cli.captain, named);
        self.set("rexDefaultCLI.minion", &mut rex.default_cli.minion, named);
        self.set("rexCustomArgs.claude", &mut rex.arguments.claude, strings);
        self.set("rexCustomArgs.codex", &mut rex.arguments.codex, strings);
        self.set("rexCustomArgs.agy", &mut rex.arguments.agy, strings);
        self.set("rexLocalRepos", &mut rex.local_repos, local_repos);

        self.set("review.bots", &mut s.review.bots, bots);
        self.set("review.mergeMethod", &mut s.review.merge_method, named);
        let mut seed = self.seed.clone();
        let actions = |value: &Value| review_actions(value, &mut seed);
        self.set("review.actions", &mut s.review.actions, optional(actions));
        self.set("linearTeamKeys", &mut s.linear.team_keys, strings);
        self.set("grafanaURL", &mut s.grafana.url, string);
        s
    }

    fn ui_state(&mut self) -> UiState {
        let mut ui = UiState::default();
        self.set("uiZoom", &mut ui.zoom, number);
        self.set("cardPanelWidth", &mut ui.panels.card, optional(number));
        self.set("masterPanelWidth", &mut ui.panels.captain, optional(number));
        self.set("sidebarWidth", &mut ui.panels.sidebar, optional(number));
        self.set(
            "review.chatWidth",
            &mut ui.panels.review_chat,
            optional(number),
        );
        let folded = &mut ui.collapsed;
        self.set(
            "suggestedMates.collapsed",
            &mut folded.suggested_captains,
            bool_of,
        );
        self.set(
            "completedBoards.collapsed",
            &mut folded.completed_boards,
            bool_of,
        );
        self.set(
            "sidebarActiveAgentsCollapsed",
            &mut folded.active_agents,
            bool_of,
        );
        self.set(
            "rexOnboardingBannerDismissed",
            &mut ui.dismissed.rex_banner,
            bool_of,
        );
        self.set(
            "suggestedMates.dismissed",
            &mut ui.dismissed.suggested_captains,
            |v| {
                let ids = strings(v)?.into_iter().map(LinearProjectId::new);
                Some(ids.collect())
            },
        );
        self.set(
            "clawban.bridgeGroupByBoard",
            &mut ui.bridge.group_by_board,
            bool_of,
        );
        self.entries("boardScrollX", |board, x| {
            ui.boards.scroll_x.insert(board.parse().ok()?, number(x)?);
            Some(())
        });
        if let Some(value) = self.take("masterPanelStates") {
            let panels: Option<BTreeMap<String, serde_json::Value>> = from_json(&value.1);
            let mut all = panels.is_some();
            for (board, panel) in panels.into_iter().flatten() {
                let panel = serde_json::from_value::<OldPanel>(panel).ok();
                match (board.parse(), panel) {
                    (Ok(board), Some(panel)) => {
                        ui.boards.captain_panels.insert(board, panel.into());
                    }
                    _ => all = false,
                }
            }
            self.took(value.0, all);
        }
        ui
    }

    /// Takes a preference out, with its name from [`KEYS`].
    fn take(&mut self, key: &str) -> Option<(&'static str, Value)> {
        let (key, _) = KEYS.iter().find(|(known, _)| *known == key)?;
        Some((key, self.prefs.remove(key)?))
    }

    fn took(&mut self, key: &'static str, all: bool) {
        if all {
            self.report.imported.insert(key);
        } else {
            self.report.unreadable.insert(key);
        }
    }

    /// Puts a preference in its new place, if it is set and `read` can make something of it.
    fn set<T>(&mut self, key: &str, place: &mut T, mut read: impl FnMut(&Value) -> Option<T>) {
        if let Some((key, value)) = self.take(key) {
            let read = read(&value);
            self.took(key, read.is_some());
            if let Some(read) = read {
                *place = read;
            }
        }
    }

    /// Hands over the entries of a dictionary one by one; those that don't read are left out.
    fn entries(&mut self, key: &str, mut read: impl FnMut(&str, &Value) -> Option<()>) {
        if let Some((key, value)) = self.take(key) {
            let mut all = value.as_dictionary().is_some();
            for (name, value) in value.as_dictionary().into_iter().flatten() {
                all &= read(name, value).is_some();
            }
            self.took(key, all);
        }
    }
}

/// Reads as `UserDefaults.bool(forKey:)` does.
fn bool_of(value: &Value) -> Option<bool> {
    match value {
        Value::Boolean(on) => Some(*on),
        Value::Integer(n) => n.as_signed().map(|n| n != 0),
        Value::Real(n) => Some(*n != 0.0),
        Value::String(text) => match text.to_lowercase().as_str() {
            "yes" | "true" | "1" => Some(true),
            "no" | "false" | "0" | "" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Real(n) => *n,
        Value::Integer(n) => f64::from(i32::try_from(n.as_signed()?).ok()?),
        Value::String(text) => text.trim().parse().ok()?,
        _ => return None,
    };
    number.is_finite().then_some(number)
}

fn count(value: &Value) -> Option<u32> {
    match value {
        Value::Integer(n) => u32::try_from(n.as_unsigned()?).ok(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn string(value: &Value) -> Option<String> {
    value.as_string().map(str::to_owned)
}

fn strings(value: &Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(string).collect()
}

/// Empty text is how the Swift app writes "no choice".
fn optional<T>(
    mut read: impl FnMut(&Value) -> Option<T>,
) -> impl FnMut(&Value) -> Option<Option<T>> {
    move |value| {
        if value.as_string().is_some_and(|text| text.trim().is_empty()) {
            Some(None)
        } else {
            read(value).map(Some)
        }
    }
}

fn parsed<T: FromStr>(value: &Value) -> Option<T> {
    value.as_string()?.parse().ok()
}

/// One of a fixed set, by the name it is saved under.
fn named<T: DeserializeOwned>(value: &Value) -> Option<T> {
    from_name(value.as_string()?)
}

fn from_name<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_value(name.into()).ok()
}

/// `provider/model`; the model may have slashes of its own.
fn thread_model(value: &Value) -> Option<ThreadModel> {
    let (provider, model) = value.as_string()?.split_once('/')?;
    let filled = !provider.is_empty() && !model.is_empty();
    filled.then(|| ThreadModel {
        provider: provider.to_owned(),
        model: model.to_owned(),
    })
}

/// `cursor,claude[bot]`.
fn bots(value: &Value) -> Option<Vec<String>> {
    let logins = value.as_string()?.split(',').map(|login| {
        let login = login.trim().to_lowercase();
        login.strip_suffix("[bot]").unwrap_or(&login).to_owned()
    });
    let logins: BTreeSet<String> = logins.filter(|login| !login.is_empty()).collect();
    Some(logins.into_iter().collect())
}

/// JSON the Swift app keeps as data or as text.
fn from_json<T: DeserializeOwned>(value: &Value) -> Option<T> {
    let bytes = value
        .as_data()
        .or_else(|| value.as_string().map(str::as_bytes))?;
    serde_json::from_slice(bytes).ok()
}

fn review_actions(value: &Value, seed: &mut Seed) -> Option<Vec<ReviewAction>> {
    #[derive(Deserialize)]
    struct Old {
        id: Option<String>,
        title: String,
        symbol: Option<String>,
        command: String,
    }
    let old: Vec<Old> = from_json(value)?;
    let actions = old.into_iter().map(|a| ReviewAction {
        id: a
            .id
            .unwrap_or_else(|| MissionId::random_from(seed.bytes()).to_string()),
        title: a.title,
        symbol: a.symbol,
        command: a.command,
    });
    Some(actions.collect())
}

fn local_repos(value: &Value) -> Option<Vec<LocalRepo>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Old {
        repo_path: String,
        title: String,
        default_branch: String,
        is_clove_initialized: bool,
    }
    let old: Vec<Old> = from_json(value)?;
    let repos = old.into_iter().map(|r| LocalRepo {
        path: r.repo_path,
        title: r.title,
        default_branch: r.default_branch,
        uses_clove: r.is_clove_initialized,
    });
    Some(repos.collect())
}

/// `MatePanelState`, as JSON. Every field can be absent.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct OldPanel {
    is_open: bool,
    tab: Option<String>,
    width: Option<f64>,
    #[serde(rename = "missionID")]
    mission: Option<MissionId>,
    #[serde(rename = "filterMissionID")]
    filter_mission: Option<MissionId>,
    full_view: bool,
    mission_collapsed: bool,
    #[serde(rename = "canvasID")]
    canvas: Option<CanvasId>,
    #[serde(rename = "agentCardID")]
    agent_card: Option<CardId>,
    mates_open: bool,
    board_canvas_hidden: bool,
}

impl From<OldPanel> for CaptainPanel {
    fn from(old: OldPanel) -> Self {
        Self {
            open: old.is_open,
            // A tab that is gone opens the chat, as in the Swift app.
            tab: match old.tab.as_deref() {
                Some("Minion") => PanelTab::Minion,
                Some("Inbox") => PanelTab::Inbox,
                Some("Canvas") => PanelTab::Canvas,
                _ => PanelTab::Chat,
            },
            width: old.width,
            mission: old.mission,
            filter_mission: old.filter_mission,
            shipping_yard: old.full_view,
            mission_collapsed: old.mission_collapsed,
            canvas: old.canvas,
            agent_card: old.agent_card,
            crew_open: old.mates_open,
            board_canvas_hidden: old.board_canvas_hidden,
        }
    }
}

#[cfg(test)]
#[path = "prefs_tests.rs"]
mod tests;
