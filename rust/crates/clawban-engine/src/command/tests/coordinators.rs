use clawban_domain::coordinator::{
    Captain, CoordinatorThread, CrewMember, CrewMessage, HandoffDigest, Minion, MissionMate,
};
use clawban_domain::ids::{BoardId, MessageId, MissionId};

use crate::command::{CommandError, CoordinatorCommand, Seat};
use crate::events::Change;
use crate::testing::{Rig, T0};

fn at_version(thread: &str, version: u32) -> CoordinatorThread {
    CoordinatorThread {
        instructions_version: Some(version),
        ..CoordinatorThread::new(thread, T0)
    }
}

fn linked(thread: &str) -> CoordinatorThread {
    CoordinatorThread {
        link: Some(format!("t3://thread/{thread}")),
        ..CoordinatorThread::new(thread, T0)
    }
}

fn captain(rig: &Rig, board: BoardId, thread: CoordinatorThread) -> CoordinatorThread {
    let set = Some(Box::new(Captain { thread }));
    let set = rig.run(CoordinatorCommand::SetCaptain(board, set));
    assert_eq!(set.changes, [Change::BoardChanged(board)]);
    rig.board(board).captain.unwrap().thread
}

fn minion(rig: &Rig, board: BoardId, thread: CoordinatorThread) -> CoordinatorThread {
    let set = Some(Box::new(Minion { thread }));
    rig.run(CoordinatorCommand::SetMinion(board, set));
    rig.board(board).minion.unwrap().thread
}

fn mate(rig: &Rig, board: BoardId, mission: MissionId, thread: CoordinatorThread) -> MissionMate {
    let mate = Some(Box::new(MissionMate {
        thread,
        settled: false,
    }));
    rig.run(CoordinatorCommand::SetMissionMate {
        board,
        mission,
        mate,
    });
    rig.mission(mission).mate.unwrap()
}

#[test]
fn a_new_link_keeps_the_instructions_version_and_a_new_thread_does_not() {
    let rig = Rig::new();
    let board = rig.personal("Eng");
    captain(&rig, board, at_version("m-1", 1));
    let refreshed = captain(&rig, board, linked("m-1"));
    assert_eq!(refreshed.instructions_version, Some(1));
    assert_eq!(refreshed.link.as_deref(), Some("t3://thread/m-1"));
    assert_eq!(
        captain(&rig, board, linked("m-2")).instructions_version,
        None
    );
    minion(&rig, board, at_version("n-1", 1));
    assert_eq!(
        minion(&rig, board, linked("n-1")).instructions_version,
        Some(1)
    );
    let mission = rig.propose(board, "Offline mode");
    mate(&rig, board, mission, at_version("mm-1", 3));
    let kept = mate(&rig, board, mission, linked("mm-1"));
    assert_eq!(kept.thread.instructions_version, Some(3));
}

#[test]
fn a_thread_that_got_new_instructions_is_stamped_wherever_it_sits() {
    let rig = Rig::new();
    let board = rig.personal("Eng");
    captain(&rig, board, at_version("m-1", 1));
    minion(&rig, board, at_version("n-1", 1));
    let [export, search] = ["Export", "Search"].map(|goal| rig.propose(board, goal));
    mate(&rig, board, export, linked("mm-export"));
    mate(&rig, board, search, linked("mm-search"));
    let stamp = |thread: &str, version| CoordinatorCommand::SetInstructionsVersion {
        board,
        thread: thread.into(),
        version,
    };
    assert_eq!(
        rig.run(stamp("other", 5)).changes,
        [],
        "only the board's own threads"
    );
    rig.run(stamp("mm-search", 7));
    rig.run(stamp("m-1", 8));
    rig.run(stamp("n-1", 9));
    let version = |mission| {
        rig.mission(mission)
            .mate
            .unwrap()
            .thread
            .instructions_version
    };
    assert_eq!((version(export), version(search)), (None, Some(7)));
    let board = rig.board(board);
    let captain = board.captain.unwrap().thread.instructions_version;
    let minion = board.minion.unwrap().thread.instructions_version;
    assert_eq!((captain, minion), (Some(8), Some(9)));
}

#[test]
fn a_seat_is_emptied_and_leaves_a_digest_for_the_next() {
    let rig = Rig::new();
    let board = rig.personal("Eng");
    let mission = rig.propose(board, "Offline mode");
    captain(&rig, board, linked("m-1"));
    minion(&rig, board, linked("n-1"));
    mate(&rig, board, mission, linked("mm-1"));
    let digest = |name: &str| HandoffDigest {
        session_id: name.into(),
        written_at: T0,
        path_or_canvas_id: name.to_owned(),
    };
    let seats = [Seat::Captain, Seat::Minion, Seat::MissionMate(mission)];
    for (seat, name) in seats.into_iter().zip(["a", "b", "c"]) {
        let digest = Some(Box::new(digest(name)));
        rig.run(CoordinatorCommand::SetHandoffDigest {
            board,
            seat,
            digest,
        });
    }
    rig.run(CoordinatorCommand::SetCaptain(board, None));
    rig.run(CoordinatorCommand::SetMinion(board, None));
    let mate = None;
    rig.run(CoordinatorCommand::SetMissionMate {
        board,
        mission,
        mate,
    });
    let after = rig.board(board);
    assert!(after.captain.is_none() && after.minion.is_none());
    assert_eq!(after.handoff_digest, Some(digest("a")));
    assert_eq!(after.minion_handoff_digest, Some(digest("b")));
    let after = rig.mission(mission);
    assert_eq!(
        (after.mate, after.handoff_digest),
        (None, Some(digest("c")))
    );
    let nobody = CoordinatorCommand::SetMissionMate {
        board,
        mission: MissionId::from_bytes([1; 16]),
        mate: None,
    };
    assert!(matches!(rig.refuse(nobody), CommandError::MissionGone));
}

#[test]
fn a_message_is_posted_to_the_board() {
    let rig = Rig::new();
    let board = rig.personal("Eng");
    let message = CrewMessage {
        id: MessageId::from_bytes([1; 16]),
        from: CrewMember::Captain,
        mission_id: None,
        to: Some(CrewMember::User),
        text: "S2 is up for review.".to_owned(),
        created_at: T0,
    };
    let post = CoordinatorCommand::Post(board, Box::new(message.clone()));
    assert_eq!(rig.run(post).changes, [Change::BoardChanged(board)]);
    assert_eq!(rig.board(board).crew_messages, [message]);
}
