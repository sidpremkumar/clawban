//! Which tools each role may use, as data. `docs/mcp-tools.md` is written from it.

use super::Who;

/// A card's agent, whose own card it is about.
pub const CARD: &[&str] = &[
    "clawban_get_board",
    "clawban_board_status",
    "clawban_canvas_list",
    "clawban_canvas_png",
    "clawban_update_card",
    "clawban_open",
];

/// A captain, and the mate of a mission. A mate's tools check that they are used on its own mission.
pub const MATE: &[&str] = &[
    "clawban_get_board",
    "clawban_board_status",
    "clawban_show_board",
    "clawban_update_board",
    "clawban_add_cards",
    "clawban_import_linear_issue",
    "clawban_update_card",
    "clawban_start_agent",
    "clawban_send_to_agent",
    "clawban_read_agent",
    "clawban_answer_agent",
    "clawban_detach_agent",
    "clawban_settle_thread",
    "clawban_set_board_icon",
    "clawban_set_pr_labels",
    "clawban_get_canvases",
    "clawban_link_canvas",
    "clawban_unlink_canvas",
    "clawban_canvas_publish",
    "clawban_sketch",
    "clawban_canvas_get",
    "clawban_canvas_list",
    "clawban_canvas_png",
    "clawban_canvas_delete",
    "clawban_grafana_datasources",
    "clawban_grafana_query",
    "clawban_inbox",
    "clawban_inbox_resolve",
    "clawban_tell_minion",
    "clawban_post_to_board",
    "clawban_tell_mission_mate",
    "clawban_watch_pr",
    "clawban_start_mission",
    "clawban_mission_ask",
    "clawban_update_mission",
    "clawban_submit_plan",
    "clawban_review_plan",
    "clawban_stage_proof",
    "clawban_check_result",
    "clawban_notify_user",
    "clawban_open",
    "clawban_list_repos",
    "clawban_list_linear_teams",
    "clawban_list_linear_projects",
    "clawban_list_t3_projects",
];

/// A board's minion.
pub const MINION: &[&str] = &[
    "clawban_get_board",
    "clawban_board_status",
    "clawban_add_cards",
    "clawban_import_linear_issue",
    "clawban_update_card",
    "clawban_start_agent",
    "clawban_send_to_agent",
    "clawban_read_agent",
    "clawban_detach_agent",
    "clawban_settle_thread",
    "clawban_set_board_icon",
    "clawban_set_pr_labels",
    "clawban_get_canvases",
    "clawban_link_canvas",
    "clawban_unlink_canvas",
    "clawban_canvas_publish",
    "clawban_sketch",
    "clawban_canvas_get",
    "clawban_canvas_list",
    "clawban_canvas_png",
    "clawban_canvas_delete",
    "clawban_grafana_datasources",
    "clawban_grafana_query",
    "clawban_tell_mate",
    "clawban_inbox",
    "clawban_inbox_resolve",
    "clawban_watch_pr",
    "clawban_review_plan",
    "clawban_check_result",
    "clawban_open",
    "clawban_list_linear_teams",
    "clawban_list_linear_projects",
    "clawban_list_t3_projects",
];

/// Only the user's own agents, whatever runtime the others are in.
pub const INTERACTIVE_ONLY: &[&str] = &[
    "clawban_delete_board",
    "clawban_import_rex_session",
    "clawban_set_mate",
];

/// Whether `who` may use the tool when it is held to its role's list.
pub fn allows(who: Who, tool: &str) -> bool {
    let list = match who {
        Who::User => return true,
        Who::Card { .. } => CARD,
        Who::Captain { .. } | Who::MissionMate { .. } => MATE,
        Who::Minion { .. } => MINION,
    };
    list.contains(&tool)
}
