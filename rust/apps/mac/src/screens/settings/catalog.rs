//! Every section of the settings, where it is and the words it is found by: what the search and "Ask Claude" jump to.

use clawban_integrations::http::status::Service;

/// In the order the search lists them when they match as well as each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Appearance,
    Linear,
    Grafana,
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

/// What a section is called and found by.
struct About {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    /// One line of what is in it: shown on the results and given to Claude.
    blurb: &'static str,
    /// Words people search by that aren't in the title.
    keywords: &'static [&'static str],
}

impl Section {
    pub const ALL: [Self; 16] = [
        Self::Appearance,
        Self::Linear,
        Self::Grafana,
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
        match self {
            Self::Appearance => About {
                id: "appearance",
                title: "Appearance",
                icon: "paintpalette",
                blurb: "Theme, status colors, animated working border, light or dark",
                keywords: &[
                    "theme", "dark", "light", "color", "colour", "border", "look", "swatch", "mode",
                ],
            },
            Self::Linear => About {
                id: "linear",
                title: "Linear",
                icon: "checklist",
                blurb: "Sign in with Linear or an API key",
                keywords: &[
                    "login", "sign in", "api key", "issues", "tickets", "oauth", "account",
                ],
            },
            Self::Grafana => About {
                id: "grafana",
                title: "Grafana",
                icon: "chart.bar",
                blurb: "Grafana URL and token so the captain and mates can chart live queries on canvases",
                keywords: &[
                    "charts",
                    "prometheus",
                    "clickhouse",
                    "token",
                    "metrics",
                    "canvas",
                ],
            },
            Self::Links => About {
                id: "links",
                title: "Links",
                icon: "link",
                blurb: "Where Linear tickets, pull requests and pasted PR links open: Clawban's chat, T3 Code, Rex, the \
                        browser, Donzo",
                keywords: &[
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
            },
            Self::CaptainInstructions => About {
                id: "captainInstructions",
                title: "Captain instructions",
                icon: "text.bubble",
                blurb: "Standing instructions every board's captain follows",
                keywords: &[
                    "prompt",
                    "rules",
                    "system prompt",
                    "standing",
                    "global instructions",
                ],
            },
            Self::Missions => About {
                id: "missions",
                title: "Missions",
                icon: "flag",
                blurb: "How many of a mission's stages build in parallel",
                keywords: &[
                    "mission",
                    "stages",
                    "parallel",
                    "concurrency",
                    "limit",
                    "wave",
                    "worktree",
                    "at once",
                ],
            },
            Self::DueToday => About {
                id: "dueToday",
                title: "Due Today board",
                icon: "calendar",
                blurb: "A daily board of Linear tickets due today, with a captain",
                keywords: &["due", "overdue", "daily", "automatic", "today"],
            },
            Self::Reviews => About {
                id: "reviews",
                title: "Pull request reviews",
                icon: "arrow.triangle.pull",
                blurb: "Your own review buttons, the bots whose open threads are flagged, and how PRs merge",
                keywords: &[
                    "action", "command", "button", "bugbot", "bot", "merge", "squash", "rebase",
                    "github",
                ],
            },
            Self::Rex => About {
                id: "rex",
                title: "Rex Runtime",
                icon: "bolt.fill",
                blurb: "Turn on the Rex runtime, its CLI, hooks and workspace",
                keywords: &["runtime", "claude code", "cli", "hooks", "agent runtime"],
            },
            Self::T3 => About {
                id: "t3",
                title: "T3 Code",
                icon: "terminal",
                blurb: "T3 Code connection, projects and thread control",
                keywords: &["t3 code", "projects", "thread control", "connect"],
            },
            Self::Models => About {
                id: "models",
                title: "Models",
                icon: "cpu",
                blurb: "Default model and one per kind of thread (captain, minion, agent)",
                keywords: &[
                    "model", "claude", "opus", "sonnet", "haiku", "gpt", "codex", "provider",
                ],
            },
            Self::Updates => About {
                id: "updates",
                title: "Updates",
                icon: "square.and.arrow.down",
                blurb: "Check for updates, beta updates",
                keywords: &["sparkle", "version", "beta", "upgrade", "release"],
            },
            Self::Notifications => About {
                id: "notifications",
                title: "Notifications",
                icon: "exclamationmark.circle.fill",
                blurb: "Alerts when agents finish, ask or fail; test notification",
                keywords: &["alerts", "sound", "banner", "notify"],
            },
            Self::GettingStarted => About {
                id: "gettingStarted",
                title: "Getting Started",
                icon: "sparkles",
                blurb: "Replay the first-run tour",
                keywords: &["tour", "tutorial", "onboarding", "help", "intro"],
            },
            Self::Mcp => About {
                id: "mcp",
                title: "MCP",
                icon: "server.rack",
                blurb: "Register Clawban's MCP tools with Claude, Codex and other clients",
                keywords: &[
                    "tools",
                    "claude desktop",
                    "cursor",
                    "register",
                    "json",
                    "server",
                ],
            },
            Self::Diagnostics => About {
                id: "diagnostics",
                title: "Diagnostics",
                icon: "gauge.with.dots.needle.67percent",
                blurb: "Performance timing log",
                keywords: &[
                    "perf",
                    "performance",
                    "timing",
                    "log",
                    "slow",
                    "debug",
                    "hang",
                ],
            },
        }
    }

    pub const fn id(self) -> &'static str {
        self.about().id
    }

    pub const fn title(self) -> &'static str {
        self.about().title
    }

    pub const fn icon(self) -> &'static str {
        self.about().icon
    }

    pub const fn blurb(self) -> &'static str {
        self.about().blurb
    }

    /// The part of a service.
    pub const fn of(service: Service) -> Self {
        match service {
            Service::T3 => Self::T3,
            Service::Rex => Self::Rex,
            Service::Linear => Self::Linear,
            Service::Grafana => Self::Grafana,
        }
    }

    pub const fn category(self) -> Category {
        match self {
            Self::Appearance => Category::Appearance,
            Self::Linear | Self::Grafana => Category::Integrations,
            Self::Links => Category::Links,
            Self::CaptainInstructions | Self::Missions | Self::DueToday => Category::Captain,
            Self::Reviews => Category::Reviews,
            Self::T3 | Self::Models => Category::T3,
            Self::Rex => Category::Rex,
            Self::Mcp => Category::Mcp,
            Self::Notifications => Category::Notifications,
            Self::Updates | Self::GettingStarted | Self::Diagnostics => Category::System,
        }
    }
}

/// The sections with every word of `query` in their title, blurb or keywords, best first. None for a blank query.
pub fn search(query: &str) -> Vec<Section> {
    let query = query.to_lowercase();
    let words: Vec<_> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let score = |section: Section| {
        let title = section.title().to_lowercase();
        let rest = [&[section.blurb()], section.about().keywords].concat();
        let rest = rest.join(" ").to_lowercase();
        words.iter().try_fold(0, |score, word| {
            if title.contains(word) {
                Some(score + 3)
            } else {
                rest.contains(word).then_some(score + 1)
            }
        })
    };
    let scored = Section::ALL
        .into_iter()
        .filter_map(|s| Some((s, score(s)?)));
    let mut scored: Vec<_> = scored.collect();
    scored.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(section, _)| section).collect()
}

/// The rows of the rail on the left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Appearance,
    Integrations,
    Links,
    Captain,
    Reviews,
    T3,
    Rex,
    Mcp,
    Notifications,
    System,
}

impl Category {
    pub const ALL: [Self; 10] = [
        Self::Appearance,
        Self::Integrations,
        Self::Links,
        Self::Captain,
        Self::Reviews,
        Self::T3,
        Self::Rex,
        Self::Mcp,
        Self::Notifications,
        Self::System,
    ];

    /// Its title, icon and what is in it.
    pub const fn about(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Appearance => (
                "Appearance",
                "paintpalette",
                "Themes, status colors, working borders, and appearance mode",
            ),
            Self::Integrations => (
                "Integrations",
                "checklist",
                "Linear sign-in, API key, and Grafana data sources",
            ),
            Self::Links => (
                "Links",
                "link",
                "Where pasted PRs, pull requests, and Linear tickets open",
            ),
            Self::Captain => (
                "Captain & Daily",
                "text.bubble",
                "Standing captain instructions, mission stages, and daily Due Today boards",
            ),
            Self::Reviews => (
                "Reviews",
                "arrow.triangle.pull",
                "Your own review buttons, review bots, and how PRs merge",
            ),
            Self::T3 => (
                "T3 Code & Models",
                "terminal",
                "T3 Code CLI, thread control, and default thread models",
            ),
            Self::Rex => (
                "Rex Runtime",
                "bolt.fill",
                "Local Rex terminal runtime, readiness checks, repos, and CLI defaults",
            ),
            Self::Mcp => (
                "MCP",
                "server.rack",
                "Local MCP bridge registration for Claude Code, Codex, and other clients",
            ),
            Self::Notifications => (
                "Notifications",
                "exclamationmark.circle.fill",
                "macOS alert permissions, test alerts, and waiting reminders",
            ),
            Self::System => (
                "App & Updates",
                "square.and.arrow.down",
                "Updates, beta channel, Getting Started tour, and diagnostics",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_sections_by_title_blurb_and_keyword() {
        assert_eq!(search("grafana").first(), Some(&Section::Grafana));
        assert_eq!(search("theme").first(), Some(&Section::Appearance));
        assert_eq!(search("dark mode").first(), Some(&Section::Appearance));
        assert_eq!(search("api key").first(), Some(&Section::Linear));
        assert_eq!(search("  ").first(), None);
        assert_eq!(search("zeppelin"), []);
        // Every word has to be there.
        assert_eq!(search("theme zeppelin"), []);
    }

    #[test]
    fn every_section_is_found_by_its_title_and_in_one_category() {
        for section in Section::ALL {
            assert_eq!(
                search(section.title()).first(),
                Some(&section),
                "{section:?}"
            );
            assert!(Category::ALL.contains(&section.category()));
        }
        for category in Category::ALL {
            let has = Section::ALL.iter().any(|s| s.category() == category);
            assert!(has, "{category:?} is empty");
        }
    }

    #[test]
    fn every_service_has_a_section() {
        for service in [Service::T3, Service::Rex, Service::Linear, Service::Grafana] {
            let title = Section::of(service).title();
            assert!(title.contains(service.name()), "{title}");
        }
    }
}
