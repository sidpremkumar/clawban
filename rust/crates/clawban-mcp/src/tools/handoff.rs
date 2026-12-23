//! Notes where a coordinator left its handoff, when what it wrote through a tool is one.

use clawban_domain::coordinator::HandoffDigest;
use clawban_domain::ids::{BoardId, MissionId};
use clawban_engine::command::{CoordinatorCommand, Seat};
use clawban_engine::crew::Place;
use clawban_engine::recycle::digest::{MAX_AGE, missing_sections};

use super::{Ask, ToolError};
use crate::authz::Who;

impl Ask<'_> {
    /// The caller's place, when it coordinates a board or a mission.
    pub(super) fn seat(&self) -> Option<(BoardId, Seat)> {
        match self.guard.caller.who {
            Who::Captain { board } => Some((board, Seat::Captain)),
            Who::Minion { board } => Some((board, Seat::Minion)),
            Who::MissionMate { board, mission } => Some((board, Seat::MissionMate(mission))),
            Who::User | Who::Card { .. } => None,
        }
    }

    /// The caller, when it coordinates `board`, wrote `words` to `place`. A sketch or a short note doesn't take the place
    /// of a whole handoff it left a moment ago.
    pub(super) fn note_handoff(
        &self,
        board: BoardId,
        place: String,
        words: &str,
    ) -> Result<(), ToolError> {
        let Some((on, seat)) = self.seat() else {
            return Ok(());
        };
        let view = self.engine.view();
        let found = Place::find(&view, board, seat).filter(|_| on == board);
        let Some((found, thread)) = found.and_then(|p| Some((p, p.thread()?))) else {
            return Ok(());
        };
        let now = self.engine.now();
        let is_whole = missing_sections(words).is_empty();
        let last = found.handoff();
        let last = last.filter(|last| last.session_id == thread.thread_id);
        let is_kept = last.is_some_and(|last| now.since(last.written_at) <= MAX_AGE);
        if is_kept && !is_whole {
            return Ok(());
        }
        let digest = HandoffDigest {
            session_id: thread.thread_id.clone(),
            written_at: now,
            path_or_canvas_id: place,
        };
        self.engine.apply(CoordinatorCommand::SetHandoffDigest {
            board,
            seat,
            digest: Some(Box::new(digest)),
        })?;
        Ok(())
    }
}

/// Where a mission's notes are, as a handoff names them.
pub(super) fn notes_of(mission: MissionId) -> String {
    format!("mission-notes:{mission}")
}
