//! Where each section of the settings is: its icon, its page and the service it is about. What a section is called and
//! found by is in the domain's `search::settings`.

pub use clawban_domain::search::settings::SettingsSection as Section;
use clawban_integrations::http::status::Service;

pub const fn icon(section: Section) -> &'static str {
    match section {
        Section::Appearance => "paintpalette",
        Section::Linear => "checklist",
        Section::Grafana => "chart.bar",
        Section::Hex => "mic",
        Section::Links => "link",
        Section::CaptainInstructions => "text.bubble",
        Section::Missions => "flag",
        Section::DueToday => "calendar",
        Section::Reviews => "arrow.triangle.pull",
        Section::Rex => "bolt.fill",
        Section::T3 => "terminal",
        Section::Models => "cpu",
        Section::Updates => "square.and.arrow.down",
        Section::Notifications => "exclamationmark.circle.fill",
        Section::GettingStarted => "sparkles",
        Section::Mcp => "server.rack",
        Section::Diagnostics => "gauge.with.dots.needle.67percent",
    }
}

/// The section of a service.
pub const fn section_of(service: Service) -> Section {
    match service {
        Service::T3 => Section::T3,
        Service::Rex => Section::Rex,
        Service::Linear => Section::Linear,
        Service::Grafana => Section::Grafana,
        Service::Hex => Section::Hex,
    }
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
    /// The page a section is on.
    pub const fn of(section: Section) -> Self {
        match section {
            Section::Appearance => Category::Appearance,
            Section::Linear | Section::Grafana | Section::Hex => Category::Integrations,
            Section::Links => Category::Links,
            Section::CaptainInstructions | Section::Missions | Section::DueToday => {
                Category::Captain
            }
            Section::Reviews => Category::Reviews,
            Section::T3 | Section::Models => Category::T3,
            Section::Rex => Category::Rex,
            Section::Mcp => Category::Mcp,
            Section::Notifications => Category::Notifications,
            Section::Updates | Section::GettingStarted | Section::Diagnostics => Category::System,
        }
    }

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
                "Linear, Grafana data sources, and Hex voice dictation & MCP",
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
    fn every_section_is_in_one_category() {
        for section in Section::ALL {
            assert!(Category::ALL.contains(&Category::of(section)));
        }
        for category in Category::ALL {
            let has = Section::ALL.iter().any(|s| Category::of(*s) == category);
            assert!(has, "{category:?} is empty");
        }
    }

    #[test]
    fn every_service_has_a_section() {
        for service in Service::ALL {
            let title = section_of(service).title();
            assert!(title.contains(service.name()), "{title}");
        }
    }
}
