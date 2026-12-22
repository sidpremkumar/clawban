//! Pictures of a mission in each of its states, on the demo's boards.

use crate::screens::captain::goldens::{DOCKED, check_in, check_window};

/// Tall enough for a whole plan over the chat.
const TALL: (u32, u32) = (380, 1900);
/// The build gets less of the panel, as it asks for nothing.
const TALLEST: (u32, u32) = (380, 3000);

macro_rules! goldens {
    ($($name:ident => $file:literal, $scene:literal, $size:ident);+ $(;)?) => {
        $(#[test]
        fn $name() {
            check_in("mac/missions", $file, $scene, $size);
        })+
    };
}

goldens! {
    the_boards_own_tab => "board", "missions/board", DOCKED;
    a_mission_without_a_plan_yet => "planning", "missions/planning", DOCKED;
    what_was_decided_and_assumed => "details", "missions/details", DOCKED;
    a_folded_mission => "folded", "missions/folded", DOCKED;
    a_plan_to_approve => "approve", "missions/approve", TALL;
    a_plan_that_awaits_its_review => "awaits-review", "missions/awaits-review", TALL;
    a_mission_being_built => "build", "missions/build", TALLEST;
    an_amendment_and_stale_proof => "amendment", "missions/amendment", TALLEST;
    the_closing_checks => "checks", "missions/checks", DOCKED;
    cancelling_a_mission => "cancel", "missions/cancel", DOCKED;
    the_message_board => "crew", "missions/crew", DOCKED;
    an_empty_message_board => "crew-empty", "missions/crew-empty", DOCKED;
    approving_without_the_review => "approve-anyway", "missions/approve-anyway", DOCKED;
}

macro_rules! workbenches {
    ($($name:ident => $file:literal, $scene:literal);+ $(;)?) => {
        $(#[test]
        fn $name() {
            check_window("mac/missions", $file, $scene, (1280, 800));
        })+
    };
}

workbenches! {
    the_workbench_with_a_canvas => "workbench", "missions/workbench";
    the_workbench_with_decisions_in_a_queue => "workbench-queue", "missions/workbench-queue";
    the_workbench_with_a_plan_to_approve => "workbench-approve", "missions/workbench-approve";
    the_workbench_of_a_build => "workbench-build", "missions/workbench-build";
    the_workbench_with_the_closing_checks => "workbench-checks", "missions/workbench-checks";
    the_workbench_with_nothing_to_decide => "workbench-caught-up", "missions/workbench-caught-up";
}
