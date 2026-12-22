//! Who coordinates a board: its captain, its minion and the mates of its missions, and its message board.

use clawban_domain::coordinator::{
    Captain, CoordinatorThread, CrewMessage, HandoffDigest, Minion, MissionMate,
};
use clawban_domain::ids::{BoardId, MissionId, ThreadId};

use super::board::{WatchEdit, watch};
use super::{CommandError, Made};
use crate::engine::Draft;

/// A place a coordinator can have on a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seat {
    Captain,
    Minion,
    MissionMate(MissionId),
}

#[derive(Clone, Debug)]
pub enum CoordinatorCommand {
    SetCaptain(BoardId, Option<Box<Captain>>),
    SetMinion(BoardId, Option<Box<Minion>>),
    SetMissionMate {
        board: BoardId,
        mission: MissionId,
        mate: Option<Box<MissionMate>>,
    },
    /// Puts `new` in place of the thread `old`, which the pull requests it watched go to as well. Refused when somebody
    /// else has the seat by now.
    Replace {
        board: BoardId,
        seat: Seat,
        old: ThreadId,
        new: Box<CoordinatorThread>,
    },
    /// The thread knows the instructions up to `version`. Does nothing when it coordinates nothing any more.
    SetInstructionsVersion {
        board: BoardId,
        thread: ThreadId,
        version: u32,
    },
    /// Where the seat's last session wrote down what the next one has to know.
    SetHandoffDigest {
        board: BoardId,
        seat: Seat,
        digest: Option<Box<HandoffDigest>>,
    },
    /// Puts a note on the board's message board.
    Post(BoardId, Box<CrewMessage>),
}

/// A thread that is set again, say because its link changed, still knows the instructions it knew.
fn keep_version(new: &mut CoordinatorThread, old: Option<&CoordinatorThread>) {
    if let Some(old) = old.filter(|old| old.thread_id == new.thread_id) {
        new.instructions_version = new.instructions_version.or(old.instructions_version);
    }
}

impl CoordinatorCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        match self {
            Self::SetCaptain(board, captain) => {
                let board = draft.board_mut(board)?;
                let mut captain = captain.map(|c| *c);
                if let Some(new) = &mut captain {
                    keep_version(&mut new.thread, board.captain.as_ref().map(|c| &c.thread));
                }
                board.captain = captain;
            }
            Self::SetMinion(board, minion) => {
                let board = draft.board_mut(board)?;
                let mut minion = minion.map(|m| *m);
                if let Some(new) = &mut minion {
                    keep_version(&mut new.thread, board.minion.as_ref().map(|m| &m.thread));
                }
                board.minion = minion;
            }
            Self::SetMissionMate {
                board,
                mission,
                mate,
            } => {
                let mission = draft.mission_mut(board, mission)?;
                let mut mate = mate.map(|m| *m);
                if let Some(new) = &mut mate {
                    keep_version(&mut new.thread, mission.mate.as_ref().map(|m| &m.thread));
                }
                mission.mate = mate;
            }
            Self::Replace {
                board: id,
                seat,
                old,
                new,
            } => {
                let to = new.thread_id.clone();
                let held = match seat {
                    Seat::Captain => {
                        let captain = draft.board_mut(id)?.captain.as_mut();
                        captain.map(|c| &mut c.thread)
                    }
                    Seat::Minion => {
                        let minion = draft.board_mut(id)?.minion.as_mut();
                        minion.map(|m| &mut m.thread)
                    }
                    Seat::MissionMate(mission) => {
                        let mate = draft.mission_mut(id, mission)?.mate.as_mut();
                        mate.map(|m| &mut m.thread)
                    }
                };
                let held = held.filter(|thread| thread.thread_id == old);
                *held.ok_or(CommandError::SeatTaken)? = *new;
                watch(draft.board_mut(id)?, WatchEdit::Rekey { from: old, to });
            }
            Self::SetInstructionsVersion {
                board: id,
                thread,
                version,
            } => {
                let tell = |known: &mut CoordinatorThread| {
                    if known.thread_id == thread {
                        known.instructions_version = Some(version);
                    }
                };
                let board = draft.board_mut(id)?;
                let captain = board.captain.as_mut().map(|c| &mut c.thread);
                let minion = board.minion.as_mut().map(|m| &mut m.thread);
                captain.into_iter().chain(minion).for_each(tell);
                let missions = draft.work.missions.get_mut(&id);
                missions
                    .into_iter()
                    .flat_map(|m| m.edit())
                    .filter_map(|m| m.mate.as_mut())
                    .for_each(|m| tell(&mut m.thread));
            }
            Self::SetHandoffDigest {
                board,
                seat,
                digest,
            } => {
                let digest = digest.map(|d| *d);
                match seat {
                    Seat::Captain => draft.board_mut(board)?.handoff_digest = digest,
                    Seat::Minion => draft.board_mut(board)?.minion_handoff_digest = digest,
                    Seat::MissionMate(mission) => {
                        draft.mission_mut(board, mission)?.handoff_digest = digest;
                    }
                }
            }
            Self::Post(board, message) => draft.board_mut(board)?.post(*message),
        }
        Ok(Made::Nothing)
    }
}
