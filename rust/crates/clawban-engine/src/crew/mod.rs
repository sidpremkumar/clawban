//! The sessions that coordinate a board: its captain, its minion, and the mate of each mission.

mod brief;
pub mod connection;
pub mod errands;
pub mod finished;
pub mod prompts;
pub mod restarts;
mod start;
pub mod upkeep;

pub(crate) use start::launch;
pub use start::{
    Started, empty_seat, start_captain, start_captain_with_minion, start_minion, start_mission_mate,
};

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::board::Board;
use clawban_domain::board::workspace::{ByRole, ThreadModel};
use clawban_domain::card::title::{MISSION_MATE_MARK, captain_title};
use clawban_domain::coordinator::{CoordinatorThread, HandoffDigest};
use clawban_domain::ids::{BoardId, MissionId};
use clawban_domain::mission::mates::MateBrief;
use clawban_domain::mission::model::Mission;
use clawban_store::settings::Settings;

use crate::command::{CommandError, Seat};
use crate::engine::Engine;
use crate::outbound::{OutboundError, Part};
use crate::query::{Seen, View, site};
use prompts::Scene;

/// Marks the minion's thread, as [`MISSION_MATE_MARK`] does a mission mate's.
const MINION_MARK: &str = "[🤖 minion]";

/// Why a session couldn't be started or replaced.
#[derive(Debug, thiserror::Error)]
pub enum CrewError {
    #[error(transparent)]
    Command(#[from] CommandError),
    #[error(transparent)]
    Outbound(#[from] OutboundError<RuntimeError>),
    #[error("This board has no active {0} session to recycle.")]
    NobodyThere(&'static str),
    #[error("Link the board to a project or repo in Board Settings first.")]
    NowhereToWork,
}

/// What the user calls whoever has the seat.
pub const fn name_of(seat: Seat) -> &'static str {
    match seat {
        Seat::Captain => "captain",
        Seat::Minion => "minion",
        Seat::MissionMate(_) => "mission mate",
    }
}

const fn part_of(seat: Seat) -> Part {
    match seat {
        Seat::Captain => Part::Captain,
        Seat::Minion => Part::Minion,
        Seat::MissionMate(_) => Part::MissionMate,
    }
}

/// The T3 model for a kind of thread on a board: the board's choice, else the one in Settings. `None` is T3's own.
pub(crate) fn chosen_model(
    board: &Board,
    settings: &Settings,
    kind: impl Fn(&ByRole<ThreadModel>) -> &Option<ThreadModel>,
) -> Option<ThreadModel> {
    let choices = [board.models.as_ref(), Some(&settings.t3.models)];
    let mut chosen = choices.into_iter().flatten();
    chosen
        .find_map(|by_role| kind(by_role).clone())
        .or_else(|| {
            Some(ThreadModel {
                provider: settings.t3.provider.clone()?,
                model: settings.t3.model.clone()?,
            })
        })
}

/// One place on a board and who can be in it.
#[derive(Clone, Copy)]
pub struct Place<'v> {
    pub seat: Seat,
    pub board: &'v Board,
    /// The mission, for a mission mate's.
    pub mission: Option<&'v Mission>,
}

impl<'v> Place<'v> {
    /// `None` when the board or the mission is gone.
    pub fn find(view: &'v View, board: BoardId, seat: Seat) -> Option<Self> {
        let mission = match seat {
            Seat::MissionMate(id) => Some(mission_on(view, board, id)?),
            Seat::Captain | Seat::Minion => None,
        };
        Some(Self {
            seat,
            board: view.board(board)?,
            mission,
        })
    }

    /// Who is in it now. A mate whose mission is over and whose thread is filed away isn't.
    pub fn thread(&self) -> Option<&'v CoordinatorThread> {
        match self.seat {
            Seat::Captain => self.board.captain.as_ref().map(|c| &c.thread),
            Seat::Minion => self.board.minion.as_ref().map(|m| &m.thread),
            Seat::MissionMate(_) => self.mission?.live_mate().map(|m| &m.thread),
        }
    }

    /// The handoff its last session left.
    pub fn handoff(&self) -> Option<&'v HandoffDigest> {
        match self.seat {
            Seat::Captain => self.board.handoff_digest.as_ref(),
            Seat::Minion => self.board.minion_handoff_digest.as_ref(),
            Seat::MissionMate(_) => self.mission?.handoff_digest.as_ref(),
        }
    }

    /// The title of its thread.
    pub fn title(&self) -> String {
        let board = &self.board.name;
        match (self.seat, self.mission) {
            (Seat::Minion, _) => format!("{MINION_MARK}: {board}"),
            (Seat::MissionMate(_), Some(mission)) => {
                format!("{MISSION_MATE_MARK}: {} ({board})", mission.title)
            }
            _ => captain_title(board),
        }
    }

    /// The name of its Rex window, when it has one of its own.
    fn window(&self) -> Option<String> {
        self.mission.map(|m| format!("mission: {}", m.title))
    }

    /// The model the user chose for it on T3.
    pub fn model(&self, settings: &Settings) -> Option<ThreadModel> {
        chosen_model(self.board, settings, |by_role| match self.seat {
            Seat::Minion => &by_role.minion,
            Seat::Captain | Seat::MissionMate(_) => &by_role.captain,
        })
    }

    /// What a new session in it is told first.
    pub fn prompt(&self, engine: &Engine, view: &View, brief: MateBrief) -> String {
        let settings = engine.settings();
        let mut site = site(view.workspace(), self.board, Seen::at(engine.now()));
        site.max_parallel = settings.missions.max_parallel();
        let scene = Scene {
            site,
            instructions: &settings.captain.instructions,
        };
        match (self.seat, self.mission) {
            (Seat::Minion, _) => scene.minion(),
            (Seat::MissionMate(_), Some(mission)) => scene.mission_mate(mission, brief),
            _ => scene.captain(),
        }
    }
}

fn mission_on(view: &View, board: BoardId, id: MissionId) -> Option<&Mission> {
    view.missions_on(board).iter().find(|m| m.id == id)
}

/// The seats of a board that somebody can be in: captain, minion, then its open missions.
pub fn seats(view: &View, board: BoardId) -> Vec<Place<'_>> {
    let missions = view.missions_on(board).iter().filter(|m| m.phase.is_open());
    let mates = missions.map(|m| Seat::MissionMate(m.id));
    let all = [Seat::Captain, Seat::Minion].into_iter().chain(mates);
    all.filter_map(|seat| Place::find(view, board, seat))
        .collect()
}

#[cfg(test)]
mod tests;
