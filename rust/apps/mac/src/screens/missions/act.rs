//! What a press in the missions' cards does. A mission only changes through the engine, which then tells its mate, else
//! the board's captain.

use std::collections::HashSet;

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::{BoardId, MissionId};
use clawban_domain::mission::Mission;
use clawban_domain::mission::mates::{
    ChatRoute, MateStart, captain_hears_switch, coordinator, will_hand_off,
};
use clawban_domain::mission::step::MissionEvent;
use clawban_domain::mission::strings::planning::canvas_request;
use clawban_engine::command::{MissionCommand, Observed, PanelEdit, UiCommand};
use clawban_engine::engine::Engine;
use clawban_engine::events::Change;
use clawban_integrations::linear::urls;
use clawban_store::settings::ui_state::PanelTab;
use rune::{PopupAnchor, PopupItem, PopupMenu, Tx};

use super::state::Ask;
use super::workbench::claw::Crate;
use crate::shell::open;
use crate::shell::state::AppState;

/// What the coordinator would have heard, for the notice of a dry run.
fn told(event: &MissionEvent, title: &str) -> String {
    let what = match event {
        MissionEvent::PlanningStarted { .. } => {
            return format!("start a mission mate that plans “{title}”");
        }
        MissionEvent::DecisionAnswered { .. } => {
            return format!("tell the mission's mate what you decided for “{title}”");
        }
        MissionEvent::Cancelled => "is declined",
        MissionEvent::CancelConfirmed { .. } => "is cancelled",
        MissionEvent::Approved { .. } => "is approved, and start its first agents",
        MissionEvent::SentBack { .. } => "needs more planning",
        MissionEvent::ContinuePressed { .. } => "goes on to its next stage",
        MissionEvent::AmendmentResolved { approved: true, .. } => "has its amendment approved",
        MissionEvent::AmendmentResolved {
            approved: false, ..
        } => "has its amendment rejected",
        MissionEvent::ChecksRerun => {
            return format!("ask for the closing checks of “{title}” again");
        }
        MissionEvent::FinishedAnyway => "is finished",
        _ => "has changed",
    };
    format!("tell the mission's mate that “{title}” {what}")
}

/// Shows what couldn't be done for a mission, as it is heard of.
pub fn hear(app: &mut AppState, change: &Change, tx: &mut Tx) {
    if !matches!(change, Change::MissionsChanged(_)) {
        return;
    }
    let desk = app.engine().and_then(Engine::services);
    for failed in desk.map(|d| d.errands.take_failures()).unwrap_or_default() {
        app.warn(failed.why, tx);
    }
    app.forget_missions();
}

impl AppState {
    /// Moves a mission on, as the user pressed. Says whether it did.
    pub fn step_a_mission(
        &mut self,
        (board, id): (BoardId, MissionId),
        event: MissionEvent,
        tx: &mut Tx,
    ) -> bool {
        let title = self
            .view()
            .and_then(|view| Some(view.mission(id)?.1.title.clone()));
        let would_have = told(&event, &title.unwrap_or_default());
        let load = self.load(id, &event);
        let known = self.seen_here();
        let seen = Observed {
            pulls: known.pulls.to_vec(),
            starting: known.starting.to_vec(),
            files: None,
            ..Observed::default()
        };
        let command = MissionCommand::Step {
            board,
            mission: id,
            event: Box::new(event),
            seen: Box::new(seen),
        };
        let done = self.apply(command, tx).is_some();
        if done {
            self.forget_missions();
            self.settle_bridge();
            if let Some(load) = load {
                self.send_by_claw(id, load, tx);
            }
            if !self.is_live() {
                self.say_withheld(would_have, tx);
            }
        }
        done
    }

    /// What the workbench's claw carries for this event.
    fn load(&self, id: MissionId, event: &MissionEvent) -> Option<Crate> {
        let view = self.view()?;
        let (_, mission) = view.mission(id)?;
        match event {
            MissionEvent::DecisionAnswered { answer, .. } => {
                Some(Crate::decision(mission.next_decision_number(), answer))
            }
            MissionEvent::Approved { .. } => Some(Crate::approval(mission.stages.len())),
            _ => None,
        }
    }

    /// Lets go of what was typed and unfolded for missions that are over.
    fn forget_missions(&mut self) {
        let Some(view) = self.view() else { return };
        let boards = view.workspace().boards.iter();
        let missions = boards.flat_map(|board| view.missions_on(board.id));
        let open = missions.filter(|m| m.phase.is_open()).map(|m| m.id);
        let open: HashSet<_> = open.collect();
        self.missions_mut().keep(&open);
    }

    fn mate_start(&self, mission: MissionId) -> MateStart {
        let desk = self.engine().and_then(Engine::services);
        desk.map(|desk| desk.errands.mate_start(mission))
            .unwrap_or_default()
    }

    /// Whose chat a mission's tab shows.
    pub fn route_of<'m>(&self, mission: &'m Mission) -> ChatRoute<'m> {
        ChatRoute::new(Some(mission), self.mate_start(mission.id), self.now())
    }

    /// Shows a mission's chat, or the board's own. The mission becomes the live one, and one without a mate of its own
    /// gets one.
    pub fn switch_mission(&mut self, board: BoardId, mission: Option<MissionId>, tx: &mut Tx) {
        let mate = mission.map(|id| self.mate_start(id)).unwrap_or_default();
        let would_have = self.would_hear_of_switch(board, mission, mate);
        let command = MissionCommand::Switch {
            board,
            mission,
            mate,
        };
        if self.apply(command, tx).is_some()
            && let Some(would_have) = would_have.filter(|_| !self.is_live())
        {
            self.say_withheld(would_have, tx);
        }
    }

    /// What leaves Clawban when the user goes to a mission's tab.
    fn would_hear_of_switch(
        &self,
        board: BoardId,
        mission: Option<MissionId>,
        mate: MateStart,
    ) -> Option<String> {
        let view = self.view()?;
        let on = view.board(board)?;
        let (_, mission) = view.mission(mission?)?;
        if will_hand_off(mission, mate, self.now()) {
            Some(format!("start a mission mate for “{}”", mission.title))
        } else if on.live_mission_id != Some(mission.id) && captain_hears_switch(mission, on) {
            Some(format!(
                "tell the captain to go on with “{}”",
                mission.title
            ))
        } else {
            None
        }
    }

    /// ⌘-click on a mission mentions it in the message box.
    pub fn mention_mission(&mut self, mission: MissionId, tx: &mut Tx) {
        let reference = self.reference_to(&DeepLink::Mission(mission).to_string());
        if let Some(reference) = reference {
            self.mention_in_chat(&reference, tx);
        }
    }

    pub fn fold_mission(&mut self, board: BoardId, folded: bool, tx: &mut Tx) {
        let edit = PanelEdit::FoldMission(folded);
        self.apply(UiCommand::Panel { board, edit }, tx);
    }

    /// Opens the mission's canvas and its decisions side by side in the Shipping Yard. Without a captain there is no yard,
    /// so the Canvas tab opens.
    pub fn open_workbench(&mut self, id: MissionId, tx: &mut Tx) {
        let view = self.view();
        let Some((board, mission)) = view.as_ref().and_then(|view| view.mission(id)) else {
            return;
        };
        let canvas = mission.canvas_id.clone();
        let canvas = canvas.map(|canvas| PanelEdit::Canvas(Some(canvas)));
        let edits = if board.captain.is_some() {
            vec![
                PanelEdit::OpenOn(PanelTab::Chat),
                PanelEdit::Select(Some(id)),
                PanelEdit::ShippingYard(true),
            ]
        } else if canvas.is_some() {
            vec![PanelEdit::OpenOn(PanelTab::Canvas)]
        } else {
            Vec::new()
        };
        let board = board.id;
        for edit in canvas.into_iter().chain(edits) {
            self.apply(UiCommand::Panel { board, edit }, tx);
        }
    }

    /// Asks the mission's mate, else the captain, to draw its plan.
    pub fn ask_for_plan_canvas(&mut self, id: MissionId, tx: &mut Tx) {
        let view = self.view();
        let Some((board, mission)) = view.as_ref().and_then(|view| view.mission(id)) else {
            return;
        };
        let Some(to) = coordinator(mission, board) else {
            self.warn("This board has no captain yet.", tx);
            return;
        };
        let would_have = format!("ask for a canvas of “{}”'s plan", mission.title);
        self.tell_coordinator(to, canvas_request(mission), would_have, |_, _| {}, tx);
    }

    /// Shows only the mission's cards on the board, or all of them again. From the Shipping Yard it goes back to the
    /// board, to show them.
    pub fn show_mission_on_board(&mut self, board: BoardId, mission: MissionId, tx: &mut Tx) {
        let panel = crate::screens::captain::subject::panel(self, board);
        let is_on = panel.filter_mission == Some(mission);
        let filter = (panel.shipping_yard || !is_on).then_some(mission);
        let mut edits = vec![PanelEdit::FilterBy(filter)];
        if panel.shipping_yard {
            edits.push(PanelEdit::ShippingYard(false));
        }
        for edit in edits {
            self.apply(UiCommand::Panel { board, edit }, tx);
        }
    }

    /// Opens a page of Linear where the user has its links open.
    pub fn open_in_linear(&mut self, url: String, tx: &mut Tx) {
        let has_app = self.outside.has_handler;
        let target = open::linear_target(&self.settings().links, &has_app);
        let url = urls::destination(None, &url, target, |_| None, has_app);
        self.open_link_outside(url, tx);
    }

    pub fn ask_to_cancel(&mut self, mission: MissionId) {
        self.missions_mut().ask = Some(Ask::Cancel {
            mission,
            delete_unstarted: true,
        });
    }

    /// The menu of a mission's tab and header.
    pub fn mission_menu(
        &mut self,
        mission: MissionId,
        anchor: impl Into<PopupAnchor>,
        tx: &mut Tx,
    ) {
        let cancel = PopupItem::new("cancel", "Cancel mission…").destructive(true);
        let menu = PopupMenu::new().item(cancel);
        tx.popup_menu(menu, anchor, move |app: &mut Self, picked, _| {
            if picked.is_some() {
                app.ask_to_cancel(mission);
            }
        });
    }

    /// The user said yes to what was asked.
    pub fn answer_mission_ask(&mut self, tx: &mut Tx) {
        let Some(ask) = self.missions_mut().ask.take() else {
            return;
        };
        let (id, event) = match ask {
            Ask::Cancel {
                mission,
                delete_unstarted,
            } => (mission, MissionEvent::CancelConfirmed { delete_unstarted }),
            Ask::ApproveAnyway(mission) => (mission, MissionEvent::Approved { skip_review: true }),
            Ask::FinishAnyway(mission) => (mission, MissionEvent::FinishedAnyway),
        };
        let board = self.view().and_then(|view| Some(view.mission(id)?.0.id));
        let Some(board) = board else { return };
        if self.step_a_mission((board, id), event, tx) && matches!(ask, Ask::Cancel { .. }) {
            // Its tab is gone.
            if crate::screens::captain::subject::panel(self, board).mission == Some(id) {
                let edit = PanelEdit::Select(None);
                self.apply(UiCommand::Panel { board, edit }, tx);
            }
        }
    }

    /// Sends the plan back with what the user wrote is missing.
    pub fn keep_planning(&mut self, at: (BoardId, MissionId), tx: &mut Tx) {
        let note = self.missions_mut().notes.remove(&at.1);
        let note = note.map(|note| note.text.trim().to_owned());
        let note = note.filter(|note| !note.is_empty());
        self.step_a_mission(at, MissionEvent::SentBack { note }, tx);
    }
}
