//! The sections of Settings, and finding one by words or by asking Claude.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A section of Settings, in the order they appear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsSection {
    Appearance,
    Linear,
    Grafana,
    Hex,
    Links,
    CaptainInstructions,
    Missions,
    DueToday,
    Reviews,
    Rex,
    T3,
    Models,
    Updates,
    Notifications,
    GettingStarted,
    Mcp,
    Diagnostics,
}

/// What a section says about itself.
struct About {
    /// The id Claude answers with.
    id: &'static str,
    title: &'static str,
    blurb: &'static str,
    keywords: &'static [&'static str],
}

impl SettingsSection {
    /// Every section, in order.
    pub const ALL: [Self; 17] = [
        Self::Appearance,
        Self::Linear,
        Self::Grafana,
        Self::Hex,
        Self::Links,
        Self::CaptainInstructions,
        Self::Missions,
        Self::DueToday,
        Self::Reviews,
        Self::Rex,
        Self::T3,
        Self::Models,
        Self::Updates,
        Self::Notifications,
        Self::GettingStarted,
        Self::Mcp,
        Self::Diagnostics,
    ];

    #[expect(clippy::too_many_lines, reason = "a table, one entry for each section")]
    const fn about(self) -> About {
        let (id, title, blurb, keywords): (_, _, _, &[&str]) = match self {
            Self::Appearance => (
                "appearance",
                "Appearance",
                "Theme, status colors, animated working border, light or dark",
                &[
                    "theme", "dark", "light", "color", "colour", "border", "look", "swatch", "mode",
                ],
            ),
            Self::Linear => (
                "linear",
                "Linear",
                "Sign in with Linear or an API key",
                &[
                    "login", "sign in", "api key", "issues", "tickets", "oauth", "account",
                ],
            ),
            Self::Grafana => (
                "grafana",
                "Grafana",
                "Grafana URL and token so the captain and mates can chart live queries on canvases",
                &[
                    "charts",
                    "prometheus",
                    "clickhouse",
                    "token",
                    "metrics",
                    "canvas",
                ],
            ),
            Self::Hex => (
                "hex",
                "Hex",
                "Local voice dictation and hex mcp registration (anoma.ly/hex)",
                &[
                    "voice",
                    "dictation",
                    "speech",
                    "microphone",
                    "mic",
                    "meetings",
                    "transcript",
                    "whisper",
                    "parakeet",
                    "anoma.ly",
                    "mcp",
                ],
            ),
            Self::Links => (
                "links",
                "Links",
                "Where Linear tickets, pull requests and pasted PR links open: Clawban's chat, T3 Code, Rex, the browser, \
                 Donzo",
                &[
                    "open",
                    "paste",
                    "pr",
                    "pull request",
                    "github",
                    "url",
                    "browser",
                    "donzo",
                    "t3",
                    "chat",
                    "cmd v",
                    "cmd n",
                    "session",
                    "review",
                    "link",
                ],
            ),
            Self::CaptainInstructions => (
                "captainInstructions",
                "Captain instructions",
                "Standing instructions every board's captain follows",
                &[
                    "prompt",
                    "rules",
                    "system prompt",
                    "standing",
                    "global instructions",
                ],
            ),
            Self::Missions => (
                "missions",
                "Missions",
                "How many of a mission's stages build in parallel",
                &[
                    "mission",
                    "stages",
                    "parallel",
                    "concurrency",
                    "limit",
                    "wave",
                    "worktree",
                    "at once",
                ],
            ),
            Self::DueToday => (
                "dueToday",
                "Due Today board",
                "A daily board of Linear tickets due today, with a captain",
                &["due", "overdue", "daily", "automatic", "today"],
            ),
            Self::Reviews => (
                "reviews",
                "Pull request reviews",
                "Your own review buttons, the bots whose open threads are flagged, and how PRs merge",
                &[
                    "action", "command", "button", "bugbot", "bot", "merge", "squash", "rebase",
                    "github",
                ],
            ),
            Self::Rex => (
                "rex",
                "Rex Runtime",
                "Turn on the Rex runtime, its CLI, hooks and workspace",
                &["runtime", "claude code", "cli", "hooks", "agent runtime"],
            ),
            Self::T3 => (
                "t3",
                "T3 Code",
                "T3 Code connection, projects and thread control",
                &["t3 code", "projects", "thread control", "connect"],
            ),
            Self::Models => (
                "models",
                "Models",
                "Default model and one per kind of thread (captain, minion, agent)",
                &[
                    "model", "claude", "opus", "sonnet", "haiku", "gpt", "codex", "provider",
                ],
            ),
            Self::Updates => (
                "updates",
                "Updates",
                "Check for updates, beta updates",
                &["sparkle", "version", "beta", "upgrade", "release"],
            ),
            Self::Notifications => (
                "notifications",
                "Notifications",
                "Alerts when agents finish, ask or fail; test notification",
                &[
                    "alerts", "sound", "banner", "notify", "dock", "badge", "bridge",
                ],
            ),
            Self::GettingStarted => (
                "gettingStarted",
                "Getting Started",
                "Replay the first-run tour",
                &["tour", "tutorial", "onboarding", "help", "intro"],
            ),
            Self::Mcp => (
                "mcp",
                "MCP",
                "Register Clawban's MCP tools with Claude, Codex and other clients",
                &[
                    "tools",
                    "claude desktop",
                    "cursor",
                    "register",
                    "json",
                    "server",
                ],
            ),
            Self::Diagnostics => (
                "diagnostics",
                "Diagnostics",
                "Performance timing log",
                &[
                    "perf",
                    "performance",
                    "timing",
                    "log",
                    "slow",
                    "debug",
                    "hang",
                ],
            ),
        };
        About {
            id,
            title,
            blurb,
            keywords,
        }
    }

    /// What Claude calls it in an answer.
    pub const fn id(self) -> &'static str {
        self.about().id
    }

    /// Its heading.
    pub const fn title(self) -> &'static str {
        self.about().title
    }

    /// One line on what's in it.
    pub const fn blurb(self) -> &'static str {
        self.about().blurb
    }

    /// The sections whose words hold every word of `query`, best first. Empty for a blank query.
    pub fn search(query: &str) -> Vec<Self> {
        let query = query.to_lowercase();
        let words: Vec<_> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return Vec::new();
        }
        let score = |section: Self| {
            let about = section.about();
            let title = about.title.to_lowercase();
            let rest = format!("{} {}", about.blurb, about.keywords.join(" ")).to_lowercase();
            let of_word = |w: &&str| {
                if title.contains(*w) {
                    Some(3)
                } else {
                    rest.contains(*w).then_some(1)
                }
            };
            words.iter().map(of_word).sum::<Option<i32>>()
        };
        let mut scored: Vec<_> = Self::ALL
            .into_iter()
            .filter_map(|s| Some((score(s)?, s)))
            .collect();
        scored.sort_by_key(|(score, _)| Reverse(*score));
        scored.into_iter().map(|(_, section)| section).collect()
    }
}

/// Claude's answer about where a setting is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsAnswer {
    /// Three at most, the best first.
    pub sections: Vec<SettingsSection>,
    pub note: String,
}

impl SettingsAnswer {
    /// Reads Claude's reply, which may wrap the JSON in prose or a code fence. Unknown sections are dropped.
    pub fn parse(reply: &str) -> Option<Self> {
        let json = reply.get(reply.find('{')?..=reply.rfind('}')?)?;
        let object: serde_json::Map<String, Value> = serde_json::from_str(json).ok()?;
        let mut sections = Vec::new();
        for id in object
            .get("sections")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let known = SettingsSection::ALL.into_iter().find(|s| s.id() == id);
            sections.extend(known.filter(|s| !sections.contains(s)));
        }
        sections.truncate(3);
        let note = object
            .get("note")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        Some(Self { sections, note })
    }
}

/// What to ask Claude to find a setting.
pub fn ask_prompt(question: &str) -> String {
    let sections = SettingsSection::ALL.map(SettingsSection::about);
    let catalog: Vec<_> = sections
        .iter()
        .map(|a| format!("- {}: {}. {}", a.id, a.title, a.blurb))
        .collect();
    format!(
        "You help someone find a setting in Clawban, a kanban app for coding agents. These are the sections of its Settings \
         window:\n{}\n\nTheir question: {question}\n\nReply with ONLY a JSON object: {{\"sections\": [\"<id>\", ...], \
         \"note\": \"<one or two short sentences saying what to change and where>\"}}.\nList at most 3 ids from the list \
         above, the best first. Use no other ids. If nothing fits, return an empty list and say so in the note.",
        catalog.join("\n")
    )
}
