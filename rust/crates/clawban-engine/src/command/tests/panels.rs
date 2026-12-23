//! How a board's captain panel is left, and the other remembered view state.

use clawban_domain::board::column::ColumnRole::Todo;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::time::Span;
use clawban_store::settings::panel_width::Panel;
use clawban_store::settings::ui_state::{
    BridgeState, CaptainPanel, Collapsed, Dismissed, PanelTab,
};

use crate::command::{BoardCommand, CardCommand, CommandError, PanelEdit, UiCommand, Visit};
use crate::events::Change;
use crate::query::{PanelPage, captain_chat_shows, captain_width, shows_shipping_yard};
use crate::testing::{Rig, T0, agent};

fn edit(rig: &Rig, board: BoardId, edit: PanelEdit) -> Vec<Change> {
    rig.run(UiCommand::Panel { board, edit }).changes
}

fn width(rig: &Rig, board: BoardId) -> f64 {
    captain_width(&rig.engine.ui_state(), board)
}

fn yard(rig: &Rig, board: BoardId) -> bool {
    shows_shipping_yard(&rig.engine.ui_state(), &rig.board(board))
}

/// Two boards with a captain.
fn crewed(rig: &Rig) -> [BoardId; 2] {
    ["One", "Two"].map(|name| {
        let board = rig.personal(name);
        rig.set_captain(board, name);
        board
    })
}

/// A mission the user started.
fn planning(rig: &Rig, board: BoardId, goal: &str) -> MissionId {
    let mission = rig.propose(board, goal);
    let autonomy = MissionAutonomy::RunToEnd;
    rig.step(board, mission, MissionEvent::PlanningStarted { autonomy });
    mission
}

fn select(rig: &Rig, from: BoardId, to: BoardId) {
    rig.run(UiCommand::BoardSelected {
        from: Some(from),
        to: Some(to),
    });
}

#[test]
fn a_new_board_starts_closed_on_the_chat_at_the_usual_width() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let panel = rig.panel(board);
    assert_eq!(
        (panel.open, panel.tab, panel.width),
        (false, PanelTab::Chat, None)
    );
    assert_eq!(width(&rig, board), Panel::Captain.limits().ideal);
}

#[test]
fn tab_and_width_are_each_boards_own_and_survive_a_restart() {
    let rig = Rig::new();
    let [one, two] = ["One", "Two"].map(|n| rig.personal(n));
    edit(&rig, one, PanelEdit::OpenOn(PanelTab::Canvas));
    edit(&rig, one, PanelEdit::Width(520.0));
    edit(&rig, two, PanelEdit::Tab(PanelTab::Minion));
    let rig = rig.reopened();
    let left = CaptainPanel {
        open: true,
        tab: PanelTab::Canvas,
        width: Some(520.0),
        ..CaptainPanel::default()
    };
    assert_eq!(rig.panel(one), left);
    assert!(!rig.panel(two).open);
    assert_eq!(width(&rig, two), Panel::Captain.limits().ideal);
    edit(&rig, two, PanelEdit::Open(true));
    let panel = rig.panel(two);
    assert_eq!(
        (panel.open, panel.tab),
        (true, PanelTab::Minion),
        "opening keeps the tab"
    );
    assert_eq!(rig.panel(one), left, "the other board's panel is its own");
}

#[test]
fn a_width_stays_within_the_limits_and_the_shared_one_is_the_default() {
    let rig = Rig::new();
    let [one, two] = ["One", "Two"].map(|n| rig.personal(n));
    let limits = Panel::Captain.limits();
    for (asked, got) in [(5000.0, limits.max), (10.0, limits.min), (600.0, 600.0)] {
        edit(&rig, one, PanelEdit::Width(asked));
        assert_eq!(width(&rig, one), got);
    }
    rig.run(UiCommand::Width(Panel::Captain, 450.0));
    assert_eq!((width(&rig, one), width(&rig, two)), (600.0, 450.0));
}

#[test]
fn a_new_width_tells_only_of_the_width() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let state = [Change::PanelChanged(board)];
    assert_eq!(edit(&rig, board, PanelEdit::OpenOn(PanelTab::Chat)), state);
    let resized = [Change::PanelResized(board)];
    assert_eq!(edit(&rig, board, PanelEdit::Width(520.0)), resized);
    assert_eq!(
        edit(&rig, board, PanelEdit::OpenOn(PanelTab::Canvas)),
        state
    );
    assert_eq!(edit(&rig, board, PanelEdit::Open(false)), state);
    let deleted = rig.run(BoardCommand::Delete(board)).changes;
    assert!(deleted.contains(&state[0]) && deleted.contains(&resized[0]));
}

#[test]
fn a_panel_left_as_new_and_a_deleted_boards_panel_are_not_kept() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let kept = || rig.engine.ui_state().boards.captain_panels.len();
    edit(&rig, board, PanelEdit::Open(true));
    assert_eq!(kept(), 1);
    edit(&rig, board, PanelEdit::Open(false));
    assert_eq!(kept(), 0);
    edit(&rig, board, PanelEdit::Open(true));
    rig.run(BoardCommand::Delete(board));
    assert_eq!(kept(), 0);
    let refused = rig.refuse(UiCommand::Panel {
        board,
        edit: PanelEdit::Open(true),
    });
    assert!(matches!(refused, CommandError::BoardGone));
}

#[test]
fn a_mention_shows_a_chat_one_can_write_in() {
    let rig = Rig::new();
    let board = rig.personal("One");
    edit(&rig, board, PanelEdit::ShowCrew(true));
    edit(&rig, board, PanelEdit::ComposerForMention);
    assert!(
        !rig.panel(board).crew_open,
        "the message board has nowhere to write"
    );
    for tab in [PanelTab::Canvas, PanelTab::Inbox] {
        edit(&rig, board, PanelEdit::Tab(tab));
        edit(&rig, board, PanelEdit::ComposerForMention);
        assert_eq!(rig.panel(board).tab, PanelTab::Chat);
    }
    edit(&rig, board, PanelEdit::Tab(PanelTab::Minion));
    edit(&rig, board, PanelEdit::ShowCrew(true));
    edit(&rig, board, PanelEdit::ComposerForMention);
    let panel = rig.panel(board);
    assert_eq!(
        (panel.tab, panel.crew_open),
        (PanelTab::Minion, true),
        "it has its own"
    );
}

#[test]
fn the_filter_follows_the_mission_and_the_board_chat_clears_it() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let [a, b] = ["Export", "Search"].map(|goal| planning(&rig, board, goal));
    let pick = |mission| {
        edit(&rig, board, PanelEdit::Select(mission));
        let panel = rig.panel(board);
        (panel.mission, panel.filter_mission)
    };
    assert_eq!(
        pick(Some(a)),
        (Some(a), None),
        "picking one doesn't narrow the board"
    );
    edit(&rig, board, PanelEdit::FilterBy(Some(a)));
    assert_eq!(rig.panel(board).filter_mission, Some(a));
    assert_eq!(pick(Some(b)), (Some(b), Some(b)));
    assert_eq!(pick(None), (None, None));
}

#[test]
fn picking_a_chat_closes_the_message_board() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let mission = rig.propose(board, "Export");
    edit(&rig, board, PanelEdit::Open(true));
    for mission in [Some(mission), None] {
        edit(&rig, board, PanelEdit::ShowCrew(true));
        assert!(!captain_chat_shows(&rig.panel(board)));
        edit(&rig, board, PanelEdit::Select(mission));
        assert!(!rig.panel(board).crew_open);
        assert_eq!(captain_chat_shows(&rig.panel(board)), mission.is_none());
    }
}

#[test]
fn the_message_board_takes_the_place_of_an_agents_chat() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let card = rig.add_agent(board, Todo, agent("agent-1", AgentStatus::Running));
    rig.run(UiCommand::OpenAgentChat(card));
    edit(&rig, board, PanelEdit::ShowCrew(false));
    assert_eq!(rig.panel(board).agent_card, Some(card));
    edit(&rig, board, PanelEdit::ShowCrew(true));
    let panel = rig.panel(board);
    assert_eq!((panel.crew_open, panel.agent_card), (true, None));
}

#[test]
fn small_things_of_the_panel_are_remembered() {
    let rig = Rig::new();
    let board = rig.personal("One");
    assert!(!rig.panel(board).board_canvas_hidden);
    edit(&rig, board, PanelEdit::HideBoardCanvas(true));
    edit(&rig, board, PanelEdit::FoldMission(true));
    edit(&rig, board, PanelEdit::Canvas(Some("status".into())));
    let panel = rig.reopened().panel(board);
    assert!(panel.board_canvas_hidden && panel.mission_collapsed);
    assert_eq!(panel.canvas, Some("status".into()));
}

#[test]
fn the_shipping_yard_covers_a_board_only_with_a_captain() {
    let rig = Rig::new();
    let board = rig.personal("Yard");
    edit(&rig, board, PanelEdit::ShippingYard(true));
    assert!(!yard(&rig, board), "no captain: the board shows");
    rig.set_captain(board, "captain");
    assert!(yard(&rig, board));
    edit(&rig, board, PanelEdit::ShippingYard(false));
    assert!(!yard(&rig, board));
}

#[test]
fn switching_boards_takes_the_shipping_yard_along() {
    let rig = Rig::new();
    let [one, two] = crewed(&rig);
    edit(&rig, one, PanelEdit::ShippingYard(true));
    select(&rig, one, two);
    assert_eq!((yard(&rig, one), yard(&rig, two)), (false, true));
    edit(&rig, two, PanelEdit::ShippingYard(false));
    select(&rig, two, one);
    assert_eq!((yard(&rig, one), yard(&rig, two)), (false, false));
    let rig = rig.reopened();
    assert_eq!((yard(&rig, one), yard(&rig, two)), (false, false));
}

#[test]
fn a_board_without_a_captain_closes_the_shipping_yard() {
    let rig = Rig::new();
    let [one, _] = crewed(&rig);
    let bare = rig.personal("Chores");
    edit(&rig, one, PanelEdit::ShippingYard(true));
    select(&rig, one, bare);
    let is_left = |board| rig.panel(board).shipping_yard;
    assert!(!is_left(one) && !is_left(bare));
    select(&rig, bare, one);
    assert!(!is_left(one), "back from a board view, it stays one");
}

#[test]
fn a_selected_card_is_not_covered_by_the_shipping_yard() {
    let rig = Rig::new();
    let [one, two] = crewed(&rig);
    let card = rig.add(two, Todo, "Fix bug");
    edit(&rig, one, PanelEdit::ShippingYard(true));
    select(&rig, one, two);
    rig.run(UiCommand::CardSelected(card));
    assert!(!yard(&rig, one) && !yard(&rig, two));
}

#[test]
fn an_agents_chat_opens_inside_the_shipping_yard() {
    let rig = Rig::new();
    let [one, two] = crewed(&rig);
    let card = rig.add_agent(two, Todo, agent("agent-2", AgentStatus::Running));
    edit(&rig, one, PanelEdit::ShippingYard(true));
    select(&rig, one, two);
    rig.run(UiCommand::OpenAgentChat(card));
    assert_eq!((yard(&rig, one), yard(&rig, two)), (false, true));
    let shown = |board| {
        let (view, panel) = (rig.view(), rig.panel(board));
        view.agent_chat_card(board, &panel).map(|c| c.id)
    };
    assert!(!rig.panel(two).open, "the docked panel stays closed");
    assert_eq!(shown(two), Some(card));
    edit(&rig, two, PanelEdit::ShowCaptain);
    assert_eq!(shown(two), None);
    // Docked, it opens the panel; closing that goes back to the captain.
    edit(&rig, two, PanelEdit::ShippingYard(false));
    rig.run(UiCommand::OpenAgentChat(card));
    assert!(rig.panel(two).open);
    edit(&rig, two, PanelEdit::Open(false));
    assert_eq!(rig.panel(two).agent_card, None);
    // Once the agent is gone there is nothing to chat with.
    rig.run(UiCommand::OpenAgentChat(card));
    rig.run(CardCommand::SetAgent(card, None));
    assert_eq!(shown(two), None);
    let refused = rig.refuse(UiCommand::OpenAgentChat(card));
    assert!(matches!(refused, CommandError::NoAgentChat));
}

#[test]
fn opening_a_finished_agents_chat_reads_the_finish() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let card: CardId = rig.add_agent(board, Todo, agent("t-1", AgentStatus::Completed));
    rig.run(CardCommand::RecordVisits(vec![Visit {
        thread: "t-1".into(),
        finished_at: Some(T0 + Span::minutes(-5)),
        visited_at: None,
    }]));
    rig.run(UiCommand::OpenAgentChat(card));
    assert_eq!(rig.card(card).agent.unwrap().finish_acked_at, Some(T0));
}

#[test]
fn only_the_board_on_show_starts_in_its_shipping_yard() {
    let rig = Rig::new();
    let [one, two] = crewed(&rig);
    edit(&rig, one, PanelEdit::ShippingYard(true));
    edit(&rig, two, PanelEdit::ShippingYard(true));
    assert!(!yard(&rig, one), "one at a time");
    rig.run(UiCommand::CloseOtherYards { shown: Some(two) });
    assert!(yard(&rig, two));
    rig.run(UiCommand::CloseOtherYards { shown: Some(one) });
    assert!(!yard(&rig, two));
}

#[test]
fn the_rest_of_the_view_state_is_remembered() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let collapsed = Collapsed {
        completed_boards: false,
        ..Collapsed::default()
    };
    let dismissed = Dismissed {
        rex_banner: true,
        ..Dismissed::default()
    };
    let bridge = BridgeState {
        group_by_board: true,
    };
    for command in [
        UiCommand::Zoom(1.2),
        UiCommand::Width(Panel::Sidebar, 300.0),
        UiCommand::ReviewChatWidth(410.4),
        UiCommand::Collapsed(collapsed),
        UiCommand::Dismissed(dismissed.clone()),
        UiCommand::Bridge(bridge),
        UiCommand::ScrollX { board, x: 40.0 },
    ] {
        let changed = rig.run(command.clone()).changes;
        assert_eq!(changed, [Change::ViewStateChanged], "{command:?}");
    }
    rig.run(UiCommand::Zoom(40.0));
    let ui = rig.reopened().engine.ui_state();
    assert_eq!((ui.zoom, ui.panels.review_chat), (1.8, Some(410.0)));
    assert_eq!((ui.collapsed, ui.bridge), (collapsed, bridge));
    assert_eq!(
        (&ui.dismissed, ui.boards.scroll_x[&board]),
        (&dismissed, 40.0)
    );
    assert_eq!(ui.panels.width(Panel::Sidebar), 300.0);
}

#[test]
fn a_mission_that_ends_no_longer_narrows_its_board() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let [export, search] = ["Export", "Search"].map(|g| planning(&rig, board, g));
    edit(&rig, board, PanelEdit::FilterBy(Some(export)));
    let cancel = MissionEvent::CancelConfirmed {
        delete_unstarted: false,
    };
    rig.step(board, search, cancel.clone());
    assert_eq!(
        rig.panel(board).filter_mission,
        Some(export),
        "another one ending"
    );
    let ended = rig.step(board, export, cancel);
    assert!(ended.changes.contains(&Change::PanelChanged(board)));
    assert_eq!(rig.panel(board).filter_mission, None);
}

#[test]
fn an_agents_chat_switches_out_of_other_tabs_and_stands_over_remembered_tabs() {
    let rig = Rig::new();
    let board = rig.personal("One");
    rig.set_captain(board, "captain");
    let card = rig.add_agent(board, Todo, agent("agent-1", AgentStatus::Running));

    // From any non-chat tab (open or closed), opening an agent chat switches to Chat; switching tabs clears it.
    for tab in [PanelTab::Inbox, PanelTab::Canvas, PanelTab::Minion] {
        edit(&rig, board, PanelEdit::OpenOn(tab));
        rig.run(UiCommand::OpenAgentChat(card));
        let panel = rig.panel(board);
        assert_eq!(
            (panel.open, panel.tab, panel.agent_card),
            (true, PanelTab::Chat, Some(card)),
            "open {tab:?}"
        );
        assert_eq!(
            rig.view().panel_page(board, &panel),
            Some(PanelPage::AgentChat(card))
        );

        // Switching to another tab leaves the agent chat.
        edit(&rig, board, PanelEdit::Tab(tab));
        assert_eq!(rig.panel(board).agent_card, None, "tab {tab:?}");

        // Closed while on another tab, then opening an agent chat still lands on Chat.
        edit(&rig, board, PanelEdit::Open(false));
        rig.run(UiCommand::OpenAgentChat(card));
        let panel = rig.panel(board);
        assert_eq!(
            (panel.open, panel.tab, panel.agent_card),
            (true, PanelTab::Chat, Some(card)),
            "closed {tab:?}"
        );
    }

    // Even if persisted state has another tab beside an active agent_card, panel_page shows the agent chat until the
    // agent is gone, and ShowCaptain returns to Chat.
    for tab in [PanelTab::Inbox, PanelTab::Canvas, PanelTab::Minion] {
        let stale_tab = CaptainPanel {
            open: true,
            tab,
            agent_card: Some(card),
            ..CaptainPanel::default()
        };
        assert_eq!(
            rig.view().panel_page(board, &stale_tab),
            Some(PanelPage::AgentChat(card)),
            "remembered {tab:?}"
        );
    }

    // Leaving Shipping Yard after opening an agent chat from Inbox keeps agent_card over Inbox; ShowCaptain resets tab.
    edit(&rig, board, PanelEdit::OpenOn(PanelTab::Inbox));
    edit(&rig, board, PanelEdit::ShippingYard(true));
    rig.run(UiCommand::OpenAgentChat(card));
    edit(&rig, board, PanelEdit::ShippingYard(false));
    assert_eq!(
        rig.view().panel_page(board, &rig.panel(board)),
        Some(PanelPage::AgentChat(card))
    );
    edit(&rig, board, PanelEdit::ShowCaptain);
    let panel = rig.panel(board);
    assert_eq!((panel.tab, panel.agent_card), (PanelTab::Chat, None));
    assert_eq!(
        rig.view().panel_page(board, &panel),
        Some(PanelPage::Captain)
    );

    // Once the agent is gone, a stale agent_card falls back to the tab instead of claiming AgentChat.
    rig.run(UiCommand::OpenAgentChat(card));
    rig.run(CardCommand::SetAgent(card, None));
    assert_eq!(
        rig.view().panel_page(board, &rig.panel(board)),
        Some(PanelPage::Captain)
    );
}
