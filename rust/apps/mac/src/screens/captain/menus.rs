//! The panel's menus: the captain's options, the chats to switch to, and an agent's pull requests.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::command::{CoordinatorCommand, PanelEdit, UiCommand};
use clawban_engine::query::View;
use rune::{PopupItem, PopupMenu, Tx};

use super::gate::Pending;
use super::header::board_link;
use super::subject::{Subject, Who};
use crate::shell::open;
use crate::shell::state::AppState;

/// How long a card's title gets in a menu.
const TITLE: usize = 60;
const CAPTAIN: &str = "captain";

/// The board's agents that are at work or wait on the user, under their groups' names.
fn agents(app: &AppState, view: &View, board: BoardId, mut menu: PopupMenu) -> (PopupMenu, usize) {
    let groups = view.agent_groups_on(board, app.seen());
    let count = groups.iter().map(|group| group.cards.len()).sum();
    for group in groups {
        menu = menu.item(PopupItem::new("", group.group.title()).enabled(false));
        menu = menu.items(group.cards.iter().map(|card| {
            let can_chat = card.agent.as_ref().is_some_and(|agent| agent.can_chat());
            let title = clawban_domain::chat::text::one_line(&card.title, TITLE);
            PopupItem::new(card.id.to_string(), title).enabled(can_chat)
        }));
    }
    (menu, count)
}

/// Everything in "Captain options".
pub fn captain(app: &AppState, view: &View, board: BoardId) -> Option<PopupMenu> {
    let board = view.board(board)?;
    let captain = board.captain.as_ref()?;
    let mut menu = PopupMenu::new();
    let (switch, count) = agents(app, view, board.id, PopupMenu::new());
    if count > 0 {
        menu = menu.submenu("Switch to Agent Chat", switch).separator();
    }
    let in_rex = board.rex.is_some() || captain.thread.effective_runtime() == RuntimeKind::Rex;
    let another = if in_rex {
        "Use Another Rex Pane…"
    } else {
        "Use Another Thread…"
    };
    let has_workspace = board.t3.is_some() || board.rex.is_some();
    menu = menu
        .item(PopupItem::new("another", another))
        .item(PopupItem::new("start", "Start New Captain Session").enabled(has_workspace))
        .separator();
    menu = match &board.minion {
        None => {
            let title = "Start Minion (runs the board for the captain)";
            menu.item(PopupItem::new("start-minion", title).enabled(has_workspace))
        }
        Some(minion) => {
            let place = match minion.thread.effective_runtime() {
                RuntimeKind::Rex => "Open Minion in Rex",
                RuntimeKind::T3 => "Open Minion in T3",
            };
            menu.item(PopupItem::new("open-minion", place))
                .item(PopupItem::new("remove-minion", "Remove Minion"))
        }
    };
    let remove = PopupItem::new("remove", "Remove Captain").destructive(true);
    menu = menu
        .separator()
        .item(PopupItem::new("copy-link", "Copy Board Link"))
        .separator()
        .item(remove);
    Some(menu)
}

impl AppState {
    pub fn captain_menu(&mut self, board: BoardId, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let Some(menu) = captain(self, &view, board) else {
            return;
        };
        tx.popup_menu(menu, "captain-options", move |app: &mut Self, id, tx| {
            if let Some(id) = id {
                app.captain_act(board, id, tx);
            }
        });
    }

    /// Does what was picked in the captain's menu.
    pub fn captain_act(&mut self, board: BoardId, id: &str, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let Some(on) = view.board(board) else { return };
        match id {
            "another" => self.open_thread_picker(board, tx),
            "start" => self.would_have(Pending::Start, "captain", tx),
            "start-minion" => self.would_have(Pending::Start, "minion", tx),
            "open-minion" => {
                if let Some(minion) = Subject::of(&view, on, Who::Minion) {
                    self.open_in_runtime(&minion, tx);
                }
            }
            "remove-minion" => {
                self.apply(CoordinatorCommand::SetMinion(board, None), tx);
            }
            "copy-link" => tx.copy(board_link(on)),
            "remove" => {
                self.apply(CoordinatorCommand::SetCaptain(board, None), tx);
            }
            card => {
                if let Ok(card) = card.parse::<CardId>() {
                    self.apply(UiCommand::OpenAgentChat(card), tx);
                }
            }
        }
    }

    /// Lists the captain and the board's agents at `anchor`.
    pub fn pick_chat(&mut self, board: BoardId, anchor: &'static str, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let has_captain = view.board(board).is_some_and(|b| b.captain.is_some());
        let captain = PopupItem::new(CAPTAIN, "Captain").symbol("sailboat");
        let menu = PopupMenu::new().items(has_captain.then_some(captain));
        let (menu, _) = agents(self, &view, board, menu);
        tx.popup_menu(menu, anchor, move |app: &mut Self, id, tx| {
            app.picked_chat(board, id, tx);
        });
    }

    pub fn picked_chat(&mut self, board: BoardId, id: Option<&str>, tx: &mut Tx) {
        match id {
            None => {}
            Some(CAPTAIN) => {
                let edit = PanelEdit::ShowCaptain;
                self.apply(UiCommand::Panel { board, edit }, tx);
            }
            Some(card) => {
                if let Ok(card) = card.parse::<CardId>() {
                    self.apply(UiCommand::OpenAgentChat(card), tx);
                }
            }
        }
    }

    /// Opens an agent's pull request, or lists them when it has more.
    pub fn open_agent_pulls(&mut self, card: CardId, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let agent = view.card(card).and_then(|card| card.agent.as_ref());
        let pulls = agent.map(|agent| clawban_domain::pr::list::deduplicated(agent.pull_requests.clone()));
        match pulls.as_deref() {
            None | Some([]) => {}
            Some([one]) => self.open_pull_request_by_settings(&one.url, tx),
            Some(many) => {
                let items = many
                    .iter()
                    .map(|pr| PopupItem::new(pr.url.clone(), format!("#{}", pr.number)));
                let menu = PopupMenu::new().items(items);
                tx.popup_menu(menu, "agent-prs", |app: &mut Self, url, tx| {
                    if let Some(url) = url {
                        app.open_pull_request_by_settings(url, tx);
                    }
                });
            }
        }
    }

    /// Opens a chat's thread in T3 or its pane in Rex.
    pub fn open_in_runtime(&mut self, subject: &Subject, tx: &mut Tx) {
        if let Who::Agent(card) = subject.who {
            self.run(crate::shell::command::Command::OpenAgentApp(card), tx);
            return;
        }
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let super::gate::To::Coordinator(thread) = subject.to.clone() else {
            return;
        };
        let runtime = subject.runtime;
        let open = move || {
            let (link, rex) = (thread.link.as_deref(), thread.rex.as_ref());
            let opener = engine.ports().opener.as_ref();
            open::coordinator(runtime, link, rex, &engine.runtimes(), opener)
        };
        let opened = |app: &mut Self, said: Option<String>, tx: &mut Tx| {
            if let Some(said) = said {
                app.warn(said, tx);
            }
        };
        self.in_background(open, opened, tx);
    }
}
