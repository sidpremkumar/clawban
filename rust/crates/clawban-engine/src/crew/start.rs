//! Starting a board's captain, minion and mission mates. The calls block until the runtime has answered.

use clawban_domain::agent_runtime::{RuntimeKind, SendRequest};
use clawban_domain::board::workspace::RexCliChoice;
use clawban_domain::coordinator::updates::CURRENT_VERSION;
use clawban_domain::coordinator::{
    Captain, CoordinatorThread, CrewMember, CrewMessage, Minion, MissionMate,
};
use clawban_domain::ids::{BoardId, MessageId, MissionId};
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::mates::MateBrief;

use super::prompts::minion_split_note;
use super::{CrewError, Place, part_of};
use crate::command::{Command, CommandError, CoordinatorCommand, MissionCommand, Seat};
use crate::engine::Engine;
use crate::outbound::{Acted, Answer, Outbound, StartCoordinator};

/// What came of starting a session.
pub type Started = Result<Answer<CoordinatorThread>, CrewError>;

fn gone(seat: Seat) -> CommandError {
    match seat {
        Seat::MissionMate(_) => CommandError::MissionGone,
        Seat::Captain | Seat::Minion => CommandError::BoardGone,
    }
}

/// Starts a session for the seat, without putting it there. `prompt` is what it is told, when that isn't the
/// usual, and `cli` what a captain in Rex runs in.
pub(crate) fn launch(
    engine: &Engine,
    out: &Outbound,
    (board, seat): (BoardId, Seat),
    brief: MateBrief,
    prompt: Option<&str>,
    cli: Option<RexCliChoice>,
) -> Started {
    let view = engine.view();
    let place = Place::find(&view, board, seat).ok_or_else(|| gone(seat))?;
    if place.board.rex.is_none() && place.board.t3.is_none() {
        return Err(CrewError::NowhereToWork);
    }
    let usual;
    let prompt = match prompt {
        Some(prompt) => prompt,
        None => {
            usual = place.prompt(engine, &view, brief);
            &usual
        }
    };
    let model = place.model(&engine.settings());
    let window = place.window();
    let answer = out.start_coordinator(&StartCoordinator {
        part: part_of(seat),
        board: place.board,
        title: &place.title(),
        prompt,
        model: model.as_ref(),
        rex: cli.as_ref(),
        window: window.as_deref(),
    })?;
    Ok(match answer {
        Answer::Done(mut thread) => {
            thread.instructions_version = Some(CURRENT_VERSION);
            Answer::Done(thread)
        }
        Answer::DryRun => Answer::DryRun,
    })
}

/// Tells a running coordinator something. That it can't be told doesn't matter to what was just done.
fn mention(out: &Outbound, to: Option<&CoordinatorThread>, message: &str) {
    if let Some(to) = to {
        let request = SendRequest {
            message: message.to_owned(),
            automated: true,
        };
        let _ = out.send_to_coordinator(to, &request);
    }
}

/// Lets go of the Rex pane a new session took the place of. A T3 thread stays, as the user can go back to it.
fn leave_pane(out: &Outbound, old: Option<&CoordinatorThread>) {
    if let Some(old) = old.filter(|old| old.rex.is_some()) {
        let _ = out.retire(old);
    }
}

/// Takes whoever has the seat off the board, and lets go of its Rex pane. A T3 thread stays, so the user can go back to
/// it. The seat is empty whatever came of the pane, which is the answer: `None` when there was none to let go of, or no
/// `out` to do it with.
pub fn empty_seat(
    engine: &Engine,
    out: Option<&Outbound>,
    board: BoardId,
    seat: Seat,
) -> Result<Option<Acted<()>>, CommandError> {
    let old = current(engine, board, seat);
    engine.apply(match seat {
        Seat::Captain => CoordinatorCommand::SetCaptain(board, None),
        Seat::Minion => CoordinatorCommand::SetMinion(board, None),
        Seat::MissionMate(mission) => CoordinatorCommand::SetMissionMate {
            board,
            mission,
            mate: None,
        },
    })?;
    let in_rex = old.filter(|old| old.effective_runtime() == RuntimeKind::Rex);
    Ok(out.zip(in_rex).map(|(out, old)| out.retire(&old)))
}

fn current(engine: &Engine, board: BoardId, seat: Seat) -> Option<CoordinatorThread> {
    Place::find(&engine.view(), board, seat)?.thread().cloned()
}

/// Starts a session for the seat and puts it there.
fn start(
    engine: &Engine,
    out: &Outbound,
    (board, seat): (BoardId, Seat),
    brief: MateBrief,
    cli: Option<RexCliChoice>,
) -> Started {
    let old = current(engine, board, seat);
    let answer = launch(engine, out, (board, seat), brief, None, cli)?;
    if let Answer::Done(thread) = &answer {
        let seated = engine.apply(take_seat(board, seat, brief, thread, old.is_some()));
        let has_seat =
            current(engine, board, seat).is_some_and(|c| c.thread_id == thread.thread_id);
        if !has_seat {
            // The board or the mission went away, or somebody was quicker: nobody would ever hear of this session.
            let _ = out.retire(thread);
            seated?;
            return Err(gone(seat).into());
        }
        leave_pane(out, old.as_ref());
    }
    Ok(answer)
}

fn take_seat(
    board: BoardId,
    seat: Seat,
    brief: MateBrief,
    thread: &CoordinatorThread,
    replaces: bool,
) -> Command {
    let thread = thread.clone();
    let mission = match seat {
        Seat::Captain => {
            let captain = Some(Box::new(Captain { thread }));
            return CoordinatorCommand::SetCaptain(board, captain).into();
        }
        Seat::Minion => {
            let minion = Some(Box::new(Minion { thread }));
            return CoordinatorCommand::SetMinion(board, minion).into();
        }
        Seat::MissionMate(mission) => mission,
    };
    let mate = MissionMate {
        thread,
        settled: false,
    };
    if replaces {
        return CoordinatorCommand::SetMissionMate {
            board,
            mission,
            mate: Some(Box::new(mate)),
        }
        .into();
    }
    // The mission says who has to hear of its first mate.
    MissionCommand::Step {
        board,
        mission,
        event: Box::new(MissionEvent::MateStarted { mate, brief }),
        seen: Box::default(),
    }
    .into()
}

/// Starts a new captain for the board, in place of the one it has. `cli` is what this one runs in on a Rex board, when
/// that isn't the board's usual.
pub fn start_captain(
    engine: &Engine,
    out: &Outbound,
    board: BoardId,
    cli: Option<RexCliChoice>,
) -> Started {
    start(
        engine,
        out,
        (board, Seat::Captain),
        MateBrief::Planning,
        cli,
    )
}

/// Starts a minion, which gets the board's events from then on, and tells a running captain: what it was told when it
/// started doesn't know of one.
pub fn start_minion(engine: &Engine, out: &Outbound, board: BoardId) -> Started {
    let started = start(
        engine,
        out,
        (board, Seat::Minion),
        MateBrief::Planning,
        None,
    )?;
    let captain = current(engine, board, Seat::Captain);
    mention(out, captain.as_ref(), minion_split_note());
    Ok(started)
}

/// Starts a board's crew as the user gets it by default: a minion, unless there is one, and then the captain, who so
/// knows of it from the start. Without its minion the captain still starts; the second answer says what went wrong.
pub fn start_captain_with_minion(
    engine: &Engine,
    out: &Outbound,
    board: BoardId,
) -> (Started, Option<CrewError>) {
    let minion = match current(engine, board, Seat::Minion) {
        Some(_) => Ok(()),
        // The captain there is now is replaced in a moment, so it isn't told.
        None => start(
            engine,
            out,
            (board, Seat::Minion),
            MateBrief::Planning,
            None,
        )
        .map(drop),
    };
    (start_captain(engine, out, board, None), minion.err())
}

/// Starts the mate of a mission. For one that is under way, the captain and the message board are told too.
pub fn start_mission_mate(
    engine: &Engine,
    out: &Outbound,
    board: BoardId,
    mission: MissionId,
    brief: MateBrief,
) -> Started {
    let started = start(
        engine,
        out,
        (board, Seat::MissionMate(mission)),
        brief,
        None,
    )?;
    if brief == MateBrief::Planning {
        return Ok(started);
    }
    let view = engine.view();
    let Some(place) = Place::find(&view, board, Seat::MissionMate(mission)) else {
        return Ok(started);
    };
    let Some(mission) = place.mission else {
        return Ok(started);
    };
    if matches!(started, Answer::Done(_)) {
        engine.apply(post(
            engine,
            board,
            mission.id,
            CrewMember::MissionMate(mission.title.clone()),
            "Mission handed to its own mate.",
        ))?;
    }
    let note = format!(
        "[Clawban] \"{}\" moved to its own mate. It was handed the mission's phase ({}), decisions, notes, plan and \
         stages; from now on it plans and builds this mission and the user talks to it in the mission's tab. Reach it \
         with clawban_tell_mission_mate; it reports with clawban_post_to_board.",
        mission.title,
        mission.phase.label()
    );
    let captain = place.board.captain.as_ref().map(|c| &c.thread);
    mention(out, captain, &note);
    Ok(started)
}

/// A line from the captain on the message board.
pub(crate) fn post(
    engine: &Engine,
    board: BoardId,
    mission: MissionId,
    to: CrewMember,
    text: &str,
) -> Command {
    let message = CrewMessage {
        id: MessageId::random_from(engine.unique()),
        from: CrewMember::Captain,
        mission_id: Some(mission),
        to: Some(to),
        text: text.to_owned(),
        created_at: engine.now(),
    };
    CoordinatorCommand::Post(board, Box::new(message)).into()
}
