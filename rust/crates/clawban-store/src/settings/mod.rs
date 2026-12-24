//! App settings (`settings.json`), and how the windows were left (`ui-state.json`), which is kept apart so the
//! settings file only holds what someone chose. `docs/settings-keys.md` says where each of the Swift app's
//! preferences went.

mod file;
pub mod local_repos;
pub mod panel_width;
pub mod prefs;
pub mod ui_state;

use std::collections::BTreeMap;

use clawban_domain::agent_runtime::RexCli;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::workspace::{ByRole, ThreadModel};
use clawban_domain::color::HexColor;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::dispatch::MaxParallel;
use serde::{Deserialize, Serialize};

pub use file::{Saved, SettingsError, Stored};
use local_repos::LocalRepo;

/// What the user chose in Settings, by feature. Every field is always written, so a key that is in the file and not
/// here belongs to a newer build.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub app: AppSettings,
    pub appearance: Appearance,
    pub links: Links,
    pub reminders: Reminders,
    pub captain: CaptainSettings,
    pub missions: MissionSettings,
    pub due_today: DueToday,
    pub t3: T3Settings,
    pub rex: RexSettings,
    pub review: ReviewSettings,
    pub linear: LinearSettings,
    pub grafana: GrafanaSettings,
    pub hex: HexSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// Offer beta builds.
    pub beta_updates: bool,
    /// The user has seen the Getting Started tour.
    pub tour_seen: bool,
    /// The board Quick Add adds to; `None` is the first personal board.
    pub quick_add_board: Option<BoardId>,
    /// Log how long things take.
    pub perf_timings: bool,
    /// The app's icon says how many things wait on the Bridge.
    pub dock_badge: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            beta_updates: false,
            tour_seen: false,
            quick_add_board: None,
            perf_timings: false,
            dock_badge: true,
        }
    }
}

/// Light or dark, for a theme picked by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppearanceMode {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    /// `sync` follows T3 Code; else a theme's id.
    pub theme: String,
    pub mode: AppearanceMode,
    /// Columns that mirror a Linear state use its colour.
    pub sync_linear_status_colors: bool,
    /// The user's own colour for a kind of column.
    pub role_colors: BTreeMap<RoleKey, HexColor>,
    /// Tint cards by their column.
    pub status_colors: bool,
    /// Make cards with a working agent stand out.
    pub loud_working_cards: bool,
}

/// The theme that follows T3 Code.
pub const SYNC_THEME: &str = "sync";

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: SYNC_THEME.to_owned(),
            mode: AppearanceMode::default(),
            sync_linear_status_colors: true,
            role_colors: BTreeMap::new(),
            status_colors: false,
            loud_working_cards: false,
        }
    }
}

/// A [`ColumnRole`] as a sorted key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RoleKey(pub ColumnRole);

impl Ord for RoleKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let place = |role: ColumnRole| ColumnRole::ALL.iter().position(|r| *r == role);
        place(self.0).cmp(&place(other.0))
    }
}

impl PartialOrd for RoleKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Where Linear links open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinearTarget {
    Donzo,
    LinearApp,
    Browser,
}

/// Where pull requests open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrTarget {
    Browser,
    LinearApp,
    DonzoCode,
    /// [`Links::pull_request_template`].
    Custom,
}

/// Where a pasted pull request opens the session that has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionTarget {
    #[default]
    Clawban,
    AgentApp,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Links {
    /// `None` picks by which apps are installed.
    pub linear: Option<LinearTarget>,
    /// `None` picks by which apps are installed.
    pub pull_requests: Option<PrTarget>,
    /// A URL with `{owner}`, `{repo}`, `{number}` or `{url}` in it.
    pub pull_request_template: String,
    pub sessions: SessionTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Reminders {
    /// Remind the user of threads that wait on them.
    pub waiting_threads: bool,
    pub after_hours: u32,
}

impl Default for Reminders {
    fn default() -> Self {
        Self {
            waiting_threads: true,
            after_hours: 4,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptainSettings {
    /// The user's standing instructions for every captain.
    pub instructions: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MissionSettings {
    /// How many stages may run side by side; 0 is no choice.
    pub max_parallel_stages: u32,
}

impl MissionSettings {
    /// The limit the mission rules take.
    pub fn max_parallel(self) -> MaxParallel {
        MaxParallel::chosen(usize::try_from(self.max_parallel_stages).unwrap_or(usize::MAX))
    }
}

/// The board of the day's Linear tickets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DueToday {
    /// Make one every morning.
    pub auto: bool,
    pub include_overdue: bool,
    /// Start a captain on it.
    pub start_captain: bool,
    /// What that captain is told.
    pub instructions: String,
}

impl Default for DueToday {
    fn default() -> Self {
        Self {
            auto: false,
            include_overdue: false,
            start_captain: true,
            instructions: String::new(),
        }
    }
}

/// What new T3 threads use. `None` is T3's own default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct T3Settings {
    pub provider: Option<String>,
    pub model: Option<String>,
    /// Overrides both for one kind of thread.
    pub models: ByRole<ThreadModel>,
}

/// The CLI each kind of Rex agent runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RexClis {
    pub card: RexCli,
    pub captain: RexCli,
    pub minion: RexCli,
}

impl Default for RexClis {
    fn default() -> Self {
        Self {
            card: RexCli::Claude,
            captain: RexCli::Claude,
            minion: RexCli::Claude,
        }
    }
}

/// Arguments the user adds to each CLI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RexArguments {
    pub claude: Vec<String>,
    pub codex: Vec<String>,
    pub agy: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RexSettings {
    pub enabled: bool,
    pub default_cli: RexClis,
    pub arguments: RexArguments,
    /// The git repos on this Mac that boards can use.
    pub local_repos: Vec<LocalRepo>,
}

/// How the merge button merges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MergeMethod {
    #[default]
    Squash,
    Merge,
    Rebase,
}

/// A button of the user's own in the review footer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewAction {
    pub id: String,
    pub title: String,
    /// An SF Symbol.
    #[serde(default)]
    pub symbol: Option<String>,
    /// A shell command, with placeholders for the pull request.
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewSettings {
    /// Logins of the bots whose open threads are flagged, lowercase and without `[bot]`.
    pub bots: Vec<String>,
    pub merge_method: MergeMethod,
    /// `None` until the user saves a list; a board's own older list counts until then.
    pub actions: Option<Vec<ReviewAction>>,
}

impl Default for ReviewSettings {
    fn default() -> Self {
        Self {
            bots: vec!["cursor".to_owned()],
            merge_method: MergeMethod::default(),
            actions: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LinearSettings {
    /// The keys of the user's teams (`PLA`) as last fetched, to recognise tickets before the next fetch.
    pub team_keys: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GrafanaSettings {
    pub url: String,
}

/// Opt-in Hex (<https://anoma.ly/hex/>) voice dictation and `hex mcp` integration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HexSettings {
    /// Off by default: zero binary probes or composer controls until turned on.
    pub enabled: bool,
}

#[cfg(test)]
mod tests;
