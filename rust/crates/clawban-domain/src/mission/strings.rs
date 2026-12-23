//! Every word a mission says: labels here, messages to coordinators and refusals in the submodules. They match the
//! Swift app's exactly; `tests/parity.rs` compares them with its source.

pub mod briefs;
pub mod building;
pub mod checking;
pub mod mates;
pub mod notes;
pub mod planning;
pub mod refusals;

use super::acceptance::AcceptanceStatus;
use super::amendment::{AmendmentStatus, EscapeKind};
use super::build::{NextWave, StageStatus};
use super::checks::{CheckKind, RunBy};
use super::phase::{MissionAutonomy, MissionPhase};
use super::plan::stage_tag;
use super::review::{MissionVerdict, ReviewLens};
use super::scoping::{ScopeCoverage, ScopeLens, ScopeStatus, by_lens};
use super::text::list;

/// Why syncing stopped, on the mission.
pub const MILESTONE_DELETED: &str = "The Linear milestone was deleted, so sync was turned off.";

impl MissionPhase {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Proposed => "Proposed",
            Self::Planning => "Plan",
            Self::Approve => "Approve",
            Self::Build => "Build",
            Self::Checks => "Checks",
            Self::Done => "Done",
            Self::Cancelled => "Cancelled",
        }
    }
}

impl MissionAutonomy {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::PauseEachStage => "Pause after each stage",
            Self::RunToEnd => "Run to the end",
        }
    }
}

impl StageStatus {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotStarted => "Not started",
            Self::Working => "Agent working",
            Self::PrOpen => "PR open",
            Self::Merged => "Merged",
        }
    }
}

impl MissionVerdict {
    /// How it is shown and written to coordinators.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::NeedsWork => "NEEDS WORK",
            Self::Blocked => "BLOCKED",
        }
    }
}

impl ReviewLens {
    /// Its full name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Product => "Product",
            Self::Architecture => "Architecture",
            Self::Design => "Design",
            Self::DevEx => "Developer experience",
            Self::Security => "Security",
        }
    }

    /// Its name where there is little room.
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Product => "Product",
            Self::Architecture => "Arch",
            Self::Design => "Design",
            Self::DevEx => "DevEx",
            Self::Security => "Security",
        }
    }
}

impl CheckKind {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance sweep",
            Self::Bugs => "Bug sweep",
        }
    }
}

impl RunBy {
    /// How messages name it. Saved missions keep "mate" for what is the captain now.
    pub const fn shown(self) -> &'static str {
        match self {
            Self::Minion => "minion",
            Self::Coordinator => "captain",
        }
    }
}

impl ScopeLens {
    /// Its full name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Code => "Code",
            Self::ProductSurfaces => "Product surfaces",
            Self::RelatedFeatures => "Related features",
            Self::History => "History",
        }
    }

    /// Its name where there is little room.
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Code => "Code",
            Self::ProductSurfaces => "Surfaces",
            Self::RelatedFeatures => "Related",
            Self::History => "History",
        }
    }
}

impl ScopeStatus {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Covered => "Covered",
            Self::NothingFound => "Nothing found",
            Self::NotSearched => "Not searched",
        }
    }
}

impl AcceptanceStatus {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Failing => "Failing",
            Self::Passing => "Passing",
            Self::Superseded => "Superseded",
        }
    }
}

impl AmendmentStatus {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Approved => "Approved",
            Self::Rejected => "Rejected",
        }
    }
}

impl EscapeKind {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Scope => "Scope",
            Self::Design => "Design",
            Self::Plan => "Plan",
        }
    }
}

/// "2 covered · 1 empty · 1 unsearched".
pub fn scoping_summary(all: &[ScopeCoverage]) -> String {
    let shown = by_lens(all);
    let count = |status| shown.iter().filter(|c| c.status == status).count();
    [
        (count(ScopeStatus::Covered), "covered"),
        (count(ScopeStatus::NothingFound), "empty"),
        (count(ScopeStatus::NotSearched), "unsearched"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, word)| format!("{n} {word}"))
    .collect::<Vec<_>>()
    .join(" · ")
}

/// "S2, S3".
pub fn tags(stages: &[usize]) -> String {
    list(stages.iter().map(|i| stage_tag(*i)))
}

/// "s" unless there is one.
pub(super) const fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

impl NextWave {
    /// The wave has other stages than the one to start.
    pub const fn is_shared(&self) -> bool {
        self.size > 1
    }

    /// "S2", or "Wave 2 (S2, S3)".
    pub fn label(&self) -> String {
        wave_label(self.is_shared(), self)
    }

    /// The same, but naming the stage when it is the only one left to start.
    pub fn ask_label(&self) -> String {
        wave_label(self.stages.len() > 1, self)
    }
}

fn wave_label(as_wave: bool, wave: &NextWave) -> String {
    let tags = tags(&wave.stages);
    if as_wave {
        format!("Wave {} ({tags})", wave.number)
    } else {
        tags
    }
}
