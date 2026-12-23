//! Where a mission is in its life, and how far its coordinator may go alone.

use crate::board::mission_facts::MissionStanding;

named_enum! {
    /// Where a mission is. It is planned before anything is built: a coordinator proposes it, the user starts
    /// planning, decisions are asked one at a time, and the user approves the plan before a card exists.
    pub enum MissionPhase {
        Proposed = "proposed",
        Planning = "planning",
        Approve = "approve",
        Build = "build",
        Checks = "checks",
        Done = "done",
        Cancelled = "cancelled",
    }
}

impl MissionPhase {
    /// The four steps a mission walks through, in order.
    pub const STEPS: [Self; 4] = [Self::Planning, Self::Approve, Self::Build, Self::Checks];

    /// Neither done nor cancelled.
    pub const fn is_open(self) -> bool {
        !matches!(self, Self::Done | Self::Cancelled)
    }

    /// Open, and the user has started it.
    pub const fn is_started(self) -> bool {
        self.is_open() && !matches!(self, Self::Proposed)
    }

    /// The same, as far as a board cares.
    pub const fn standing(self) -> MissionStanding {
        match self {
            Self::Proposed => MissionStanding::Proposed,
            Self::Planning => MissionStanding::Planning,
            Self::Approve => MissionStanding::AwaitingApproval,
            Self::Build | Self::Checks => MissionStanding::Underway,
            Self::Done | Self::Cancelled => MissionStanding::Closed,
        }
    }
}

named_enum! {
    /// How far the build goes before it stops for the user. Merging is always the user's call.
    pub enum MissionAutonomy {
        PauseEachStage = "pause_each_stage",
        RunToEnd = "run_to_end",
    }
}
