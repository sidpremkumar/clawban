//! Puts a new session in a coordinator's place, once the old one has left a handoff.
//!
//! The old session keeps the seat until the new one runs, and is let go of only when the new one has the seat.

use clawban_domain::agent_runtime::SendRequest;
use clawban_domain::coordinator::{CoordinatorThread, HandoffDigest};
use clawban_domain::ids::{BoardId, ThreadId};
use clawban_domain::mission::mates::MateBrief;
use clawban_domain::mission::model::Mission;

use super::digest::{Digests, Status};
use crate::command::{CommandError, CoordinatorCommand, Seat};
use crate::crew::{CrewError, Place, launch, name_of};
use crate::engine::Engine;
use crate::outbound::{Answer, Outbound};
use crate::outbox::Mail;
use crate::query::View;

/// How much of a digest the new session is given. It can read the rest itself.
const DIGEST_LIMIT: usize = 4000;

/// What came of trying to recycle a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recycled {
    /// The session was asked for a digest. Try again once it has written one.
    Asked(Status),
    Replaced {
        old: ThreadId,
        new: ThreadId,
        /// The old session was let go of.
        is_old_retired: bool,
    },
    /// Somebody else got the seat while the new session was starting. It keeps it.
    Overtaken { by: Option<ThreadId> },
    /// Nothing is sent now, so nobody was asked for a digest and there is no new session.
    DryRun,
}

/// Recycles the session in a seat. Blocks until the new one runs.
pub fn recycle(
    engine: &Engine,
    out: &Outbound,
    mail: &Mail,
    (board, seat): (BoardId, Seat),
) -> Result<Recycled, CrewError> {
    let view = engine.view();
    let place = Place::find(&view, board, seat).ok_or(CommandError::BoardGone)?;
    let old = place
        .thread()
        .ok_or(CrewError::NobodyThere(name_of(seat)))?;

    let digests = Digests::of(engine);
    let status = digests.check(&view, &place, &old.thread_id, engine.now());
    let Status::Fresh { digest, text } = status else {
        let request = SendRequest {
            message: digests.request(&place, &old.thread_id),
            automated: true,
        };
        return Ok(match out.send_to_coordinator(old, &request)? {
            Answer::Done(()) => Recycled::Asked(status),
            Answer::DryRun => Recycled::DryRun,
        });
    };
    if place.handoff() != Some(&digest) {
        engine.apply(CoordinatorCommand::SetHandoffDigest {
            board,
            seat,
            digest: Some(Box::new(digest.clone())),
        })?;
    }

    let mut prompt = place.prompt(engine, &view, MateBrief::Handoff);
    prompt.push_str("\n\n");
    prompt.push_str(&handoff(&view, &place, &digest, &text));
    replace(engine, out, mail, (board, seat), old, Some(&prompt))
}

/// Puts a new session in the seat of one that can't go on, such as a thread whose worktree is gone. There is no handoff:
/// the new one starts from what the board says. Blocks until it runs.
pub fn recover(
    engine: &Engine,
    out: &Outbound,
    mail: &Mail,
    (board, seat): (BoardId, Seat),
) -> Result<Recycled, CrewError> {
    let view = engine.view();
    let place = Place::find(&view, board, seat).ok_or(CommandError::BoardGone)?;
    let old = place
        .thread()
        .ok_or(CrewError::NobodyThere(name_of(seat)))?;
    replace(engine, out, mail, (board, seat), old, None)
}

/// Starts a session, which takes over the seat, the watches and the mail of `old`.
fn replace(
    engine: &Engine,
    out: &Outbound,
    mail: &Mail,
    (board, seat): (BoardId, Seat),
    old: &CoordinatorThread,
    handed_over: Option<&str>,
) -> Result<Recycled, CrewError> {
    let started = launch(
        engine,
        out,
        (board, seat),
        MateBrief::Handoff,
        handed_over,
        None,
    )?;
    let Answer::Done(new) = started else {
        return Ok(Recycled::DryRun);
    };

    let new_id = new.thread_id.clone();
    {
        let mut mail = mail.lock();
        let replaced = engine.apply(CoordinatorCommand::Replace {
            board,
            seat,
            old: old.thread_id.clone(),
            new: Box::new(new),
        });
        match replaced {
            Ok(_) => mail.move_thread(&old.thread_id, &new_id),
            Err(CommandError::SeatTaken) => {
                let by = holder(engine, board, seat);
                return Ok(Recycled::Overtaken { by });
            }
            Err(error) => return Err(error.into()),
        }
    }
    // Whoever changed the seat since may have gone back to the old session.
    let is_current = holder(engine, board, seat).as_ref() == Some(&new_id);
    // The user may still want to read a thread that broke; a pane is only in the way.
    let may_retire = is_current && (handed_over.is_some() || old.rex.is_some());
    Ok(Recycled::Replaced {
        is_old_retired: may_retire && matches!(out.retire(old), Ok(Answer::Done(()))),
        old: old.thread_id.clone(),
        new: new_id,
    })
}

fn holder(engine: &Engine, board: BoardId, seat: Seat) -> Option<ThreadId> {
    let view = engine.view();
    let thread = Place::find(&view, board, seat)?.thread()?;
    Some(thread.thread_id.clone())
}

/// What the new session is told on top of the usual.
fn handoff(view: &View, place: &Place<'_>, digest: &HandoffDigest, text: &str) -> String {
    let HandoffDigest {
        session_id,
        written_at,
        path_or_canvas_id: source,
    } = digest;
    let mut out = format!(
        "## Session Recycle Handoff\n\
         Read and continue from the handoff digest/canvas (`{source}`), written by session `{session_id}` at \
         {written_at}."
    );
    let text = text.trim();
    out.push_str("\n\n### Handoff Digest\n");
    match text.char_indices().nth(DIGEST_LIMIT) {
        Some((end, _)) => {
            out.push_str(&text[..end]);
            out.push_str(&format!("\n… (truncated; read full source at {source})"));
        }
        None => out.push_str(text),
    }
    // A settled decision must not be asked again.
    let missions = view.missions_on(place.board.id).iter();
    let known: Vec<String> = missions
        .filter(|mission| match place.seat {
            Seat::MissionMate(id) => mission.id == id,
            Seat::Captain | Seat::Minion => mission.phase.is_open(),
        })
        .filter_map(what_is_known)
        .collect();
    if !known.is_empty() {
        out.push_str("\n\n### Active Mission Decisions & Notes\n");
        out.push_str(&known.join("\n\n"));
    }
    out
}

fn what_is_known(mission: &Mission) -> Option<String> {
    let mut parts = Vec::new();
    if !mission.decisions.is_empty() {
        parts.push("Decisions:".to_owned());
        let decisions = mission.decisions.iter();
        parts.extend(decisions.map(|d| format!("- {}: {} -> {}", d.tag(), d.question, d.answer)));
    }
    let notes = mission.notes.as_deref().map(str::trim);
    if let Some(notes) = notes.filter(|notes| !notes.is_empty()) {
        parts.push(format!("Notes:\n{notes}"));
    }
    let title = format!(
        "#### Mission: {} ({})\n",
        mission.title,
        mission.phase.label()
    );
    (!parts.is_empty()).then(|| title + &parts.join("\n"))
}
