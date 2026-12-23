//! The board's menus: a card's, a column's, and the board's own. Each entry runs one command.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::workspace::{RexWorkspace, T3Project};
use clawban_domain::board::{Board, card_refs};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::session::Workspace;
use clawban_domain::card::{Card, Priority};
use clawban_domain::ids::{BoardId, CanvasId, CardId, ColumnId};
use clawban_domain::pr::list::{PrItem, deduplicated, sort};
use clawban_engine::command::{
    BoardCommand, By, CanvasCommand, CardCommand, CardField, ColumnField, MoveTo, PanelEdit,
    UiCommand,
};
use clawban_engine::monitor::acts::Worktree;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::ports::Openable;
use clawban_integrations::t3::models::ModelSelection;
use clawban_store::settings::ui_state::PanelTab;
use rune::{PopupAnchor, PopupItem, PopupMenu, Tx};

use super::columns::shown;
use super::state::access;
use crate::shell::command::{Command, PrSite};
use crate::shell::open;
use crate::shell::route::ImportSource;
use crate::shell::state::AppState;

/// The most pull requests a card's menu lists.
const PR_LIMIT: usize = 15;

/// What an entry of a menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    MoveTo(ColumnId),
    MoveToBoard(BoardId),
    Priority(Priority),
    HandsOff(bool),
    AutoMove(bool),
    Run(Command),
    DismissTurn(bool),
    Settle(bool),
    SettleAndRemove,
    ResetLoop,
    Detach,
    Refresh,
    Reveal(String),
    /// The repo the card's agent works in.
    Repo(Box<RexWorkspace>),
    /// Any other folder on this Mac.
    RepoFolder,
    /// The project of T3 it works in.
    Project(Box<T3Project>),
    /// What the agent about to start thinks with. `None` is the default.
    Model(Option<Box<ModelSelection>>),
    /// Of a line that is only words.
    Nothing,
    Start,
    CreateTicket,
    OpenPr(String),
    Copy(String),
    /// Shows the card on the board.
    Show,
    OpenIssue,
    OpenUrl(String),
    Delete,

    Color(ColumnId),
    Shift(ColumnId, usize),
    Collapse(ColumnId, bool),
    NewCard(ColumnId),
    /// A session whose card goes into this column.
    NewSession(ColumnId),
    /// Brings something in from elsewhere, into this column.
    Import(ImportSource, Option<ColumnId>),

    ShowDone(bool),
    /// The captain's canvas, in its panel.
    CaptainsCanvas,
    Unlink(CanvasId),
    ReviewBoard(bool),
}

/// A menu whose entries say what they do, so what each one runs can be tested without opening it.
#[derive(Default)]
pub struct Menu {
    pub menu: PopupMenu,
    pub picks: Vec<Pick>,
}

impl Menu {
    fn item(&mut self, title: impl Into<String>, pick: Pick) -> PopupItem {
        self.picks.push(pick);
        PopupItem::new((self.picks.len() - 1).to_string(), title)
    }

    pub fn add(&mut self, title: impl Into<String>, pick: Pick) {
        self.add_with(title, pick, |item| item);
    }

    pub fn add_with(
        &mut self,
        title: impl Into<String>,
        pick: Pick,
        with: impl FnOnce(PopupItem) -> PopupItem,
    ) {
        let item = with(self.item(title, pick));
        self.menu = std::mem::take(&mut self.menu).item(item);
    }

    /// A line that is only words, such as the name of what follows.
    pub fn heading(&mut self, title: impl Into<String>, checked: bool) {
        self.add_with(title, Pick::Nothing, |item| {
            item.enabled(false).checked(checked)
        });
    }

    pub fn separator(&mut self) {
        self.menu = std::mem::take(&mut self.menu).separator();
    }

    /// A submenu of entries made by `fill`.
    fn sub(&mut self, title: &str, fill: impl FnOnce(&mut Self)) {
        let outer = std::mem::take(&mut self.menu);
        fill(self);
        let inner = std::mem::replace(&mut self.menu, outer);
        self.menu = std::mem::take(&mut self.menu).submenu(title, inner);
    }

    pub fn open(self, about: Option<CardId>, anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
        let picks = self.picks;
        tx.popup_menu(
            self.menu,
            anchor,
            move |app: &mut AppState, picked: Option<&str>, tx| {
                let picked = picked.and_then(|id| picks.get(id.parse::<usize>().ok()?));
                if let Some(pick) = picked {
                    app.pick(about, pick.clone(), tx);
                }
            },
        );
    }
}

pub fn open_card(app: &AppState, id: CardId, anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
    if let Some(menu) = card(app, id) {
        menu.open(Some(id), anchor, tx);
    }
}

/// A card's status menu: every column of its board, with its current one checked.
pub fn card_status(app: &AppState, id: CardId) -> Option<Menu> {
    let view = app.view()?;
    let card = view.card(id)?;
    let mut menu = Menu::default();
    for column in &view.board(card.board_id)?.columns {
        let is_it = column.id == card.column_id;
        menu.add_with(&column.name, Pick::MoveTo(column.id), |item| {
            item.checked(is_it)
        });
    }
    Some(menu)
}

pub fn open_card_status(app: &AppState, id: CardId, anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
    if let Some(menu) = card_status(app, id) {
        menu.open(Some(id), anchor, tx);
    }
}

pub fn open_column(app: &AppState, id: ColumnId, anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
    if let Some(menu) = column(app, id) {
        menu.open(None, anchor, tx);
    }
}

/// The menu of a card's row in the list behind a count.
pub fn open_reference(app: &AppState, id: CardId, anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
    let view = app.view();
    let Some(card) = view.as_ref().and_then(|view| view.card(id)) else {
        return;
    };
    let mut menu = Menu::default();
    menu.add("Show Card", Pick::Show);
    let agent = card.agent.as_ref();
    if agent.is_some_and(CardAgent::can_chat) {
        menu.add("Open Agent Chat", Pick::Run(Command::OpenAgent(id)));
    }
    if let Some(agent) = agent.filter(|a| open::can_open(a)) {
        let title = open::label(agent.effective_runtime());
        menu.add(title, Pick::Run(Command::OpenAgentApp(id)));
    }
    if let Some(issue) = card.linear_issue() {
        menu.separator();
        menu.add(
            format!("Open {} in {}", issue.identifier, app.linear_app()),
            Pick::OpenIssue,
        );
    }
    if let Some(pr) = card_refs::shown_prs(card).first() {
        let title = format!("Open PR #{}", pr.number);
        menu.add(title, Pick::OpenPr(pr.url.clone()));
    }
    menu.separator();
    menu.add(
        "Copy Reference",
        Pick::Copy(card_refs::copied_reference(card)),
    );
    menu.open(Some(id), anchor, tx);
}

/// A card's menu, in the Swift app's order and words.
pub fn card(app: &AppState, id: CardId) -> Option<Menu> {
    let view = app.view()?;
    let card = view.card(id)?;
    let board = view.board(card.board_id)?;
    let mut menu = Menu::default();
    menu.sub("Move to", |menu| {
        for column in board.columns.iter().filter(|c| c.id != card.column_id) {
            menu.add(&column.name, Pick::MoveTo(column.id));
        }
    });
    let boards = view.boards().into_iter();
    let others: Vec<_> = boards
        .filter(|b| b.id != board.id && b.due_today.is_none() && !b.is_completed())
        .collect();
    if !others.is_empty() {
        menu.sub("Move to Board", |menu| {
            for board in others {
                menu.add(&board.name, Pick::MoveToBoard(board.id));
            }
        });
    }
    menu.sub("Priority", |menu| {
        for priority in Priority::ALL {
            let is_it = card.priority == priority;
            menu.add_with(priority.label(), Pick::Priority(priority), |item| {
                item.checked(is_it)
            });
        }
    });
    menu.separator();
    let hands_off = card.hands_off;
    menu.add_with(
        "Captain hands-off (I handle this)",
        Pick::HandsOff(!hands_off),
        |item| item.checked(hands_off),
    );
    agent_entries(&mut menu, app, card, board);
    if board.linear.is_some() && card.local_only && card.linear.is_none() {
        menu.add("Create Linear Ticket", Pick::CreateTicket);
    }
    if card.can_link_linear_issue() {
        menu.add(
            "Link Linear Ticket…",
            Pick::Run(Command::LinkLinearIssue(id)),
        );
    }
    pr_entries(&mut menu, app, card);
    if let Some(issue) = card.linear_issue() {
        let name = &issue.identifier;
        let to = app.linear_app();
        menu.add(format!("Open {name} in {to}"), Pick::OpenIssue);
        menu.add(
            format!("Open {name} on linear.app"),
            Pick::OpenUrl(issue.url.clone()),
        );
        menu.add(format!("Copy {name}"), Pick::Copy(name.clone()));
    }
    menu.separator();
    let delete = if card.linear.is_some() {
        "Delete (archives in Linear)"
    } else {
        "Delete"
    };
    menu.add_with(delete, Pick::Delete, |item| item.destructive(true));
    Some(menu)
}

fn agent_entries(menu: &mut Menu, app: &AppState, card: &Card, board: &Board) {
    let workspace = Workspace::of(card, Some(board));
    if card.agent.is_some() {
        let moves = card.moves_with_agent;
        menu.add_with("Auto-move with agent", Pick::AutoMove(!moves), |item| {
            item.checked(moves).enabled(workspace.auto_moves())
        });
    }
    let Some(agent) = &card.agent else {
        if workspace.root().is_some() {
            let title = match workspace.runtime {
                RuntimeKind::Rex => "Start Agent in Rex",
                RuntimeKind::T3 => "Start Agent in T3 Code",
            };
            menu.add(title, Pick::Start);
            menu.add("PR Labels…", Pick::Run(Command::EditCardLabels(card.id)));
        }
        return;
    };
    let runtime = agent.effective_runtime();
    if agent.can_chat() {
        menu.add("Open Chat", Pick::Run(Command::OpenAgent(card.id)));
    }
    menu.add(
        open::label(runtime),
        Pick::Run(Command::OpenAgentApp(card.id)),
    );
    if runtime == RuntimeKind::T3 {
        menu.add(
            "Switch Thread…",
            Pick::Run(Command::SwitchCardThread(card.id)),
        );
    }
    let awaits = app.view().is_some_and(|view| {
        let facts = view.facts(board, app.seen_here());
        board.with(&facts).awaits_user(card, app.now())
    });
    if awaits {
        menu.add("Dismiss “Your Turn”", Pick::DismissTurn(true));
    } else if agent.turn_dismissed {
        menu.add("Restore “Your Turn”", Pick::DismissTurn(false));
    }
    let is_kept = !app.is_letting_go(card.id);
    let is_free = is_kept && !agent.status.is_active();
    match (runtime, agent.settled) {
        (RuntimeKind::Rex, true) => {}
        (RuntimeKind::Rex, false) => {
            menu.add_with("Settle Pane", Pick::Settle(true), |i| i.enabled(is_free));
        }
        (RuntimeKind::T3, true) => {
            menu.add_with("Unsettle Thread", Pick::Settle(false), |i| {
                i.enabled(is_kept)
            });
        }
        (RuntimeKind::T3, false) => {
            menu.add_with("Settle Thread", Pick::Settle(true), |i| i.enabled(is_free));
        }
    }
    menu.add("PR Labels…", Pick::Run(Command::EditCardLabels(card.id)));
}

fn pr_entries(menu: &mut Menu, app: &AppState, card: &Card) {
    let prs = card.agent.as_ref().map(|a| a.pull_requests.clone());
    let prs = deduplicated(prs.unwrap_or_default());
    if let [pr] = &prs[..] {
        let (number, url) = (pr.number, &pr.url);
        menu.add(format!("Open PR #{number}"), Pick::OpenPr(url.clone()));
        let on = PrSite::GitHub;
        let url = url.clone();
        menu.add(
            format!("Open PR #{number} on GitHub"),
            Pick::Run(Command::OpenPullRequest {
                url: url.clone(),
                on,
            }),
        );
        menu.add(format!("Copy PR #{number} Link"), Pick::Copy(url));
        return;
    }
    if prs.is_empty() {
        return;
    }
    let pulls = app.seen_here().pulls;
    let count = prs.len();
    let mut items: Vec<_> = prs
        .into_iter()
        .map(|pr| PrItem {
            card: card.id,
            details: pulls.iter().find(|d| d.url == pr.url).cloned(),
            pr,
        })
        .collect();
    sort(&mut items);
    menu.sub(&format!("Pull Requests ({count})"), |menu| {
        for item in items.iter().take(PR_LIMIT) {
            let title = item.details.as_ref().map(|d| d.title.as_str());
            let state = item.pr.state.map_or("open", |s| s.as_str());
            let number = format!("#{}", item.pr.number);
            let parts = [Some(number.as_str()), title, Some(state)];
            let parts: Vec<_> = parts
                .into_iter()
                .flatten()
                .filter(|p| !p.is_empty())
                .collect();
            menu.add(parts.join(" · "), Pick::OpenPr(item.pr.url.clone()));
        }
        if count > PR_LIMIT {
            menu.separator();
            let more = format!("…and {} more — open card to search", count - PR_LIMIT);
            let open = Pick::Run(Command::OpenCard(card.id));
            menu.add_with(more, open, |item| item.enabled(false));
        }
    });
}

/// A column's menu.
pub fn column(app: &AppState, id: ColumnId) -> Option<Menu> {
    let view = app.view()?;
    let board = app.board(&view)?;
    let filter = app.board_screen()?.filter(board.id);
    let columns = shown(board, &filter);
    let at = columns.iter().position(|c| c.id == id)?;
    let mut menu = Menu::default();
    menu.add("Change Color…", Pick::Color(id));
    menu.separator();
    menu.add_with("Move Left", Pick::Shift(id, at.saturating_sub(1)), |item| {
        item.enabled(at > 0)
    });
    menu.add_with("Move Right", Pick::Shift(id, at + 1), |item| {
        item.enabled(at + 1 < columns.len())
    });
    menu.separator();
    let title = if columns[at].collapsed {
        "Expand Column"
    } else {
        "Collapse Column"
    };
    menu.add(title, Pick::Collapse(id, !columns[at].collapsed));
    Some(menu)
}

/// Where the board on show starts its agents, and what its menus call that.
fn runtime(app: &AppState) -> (ImportSource, &'static str) {
    match app.session_source() {
        ImportSource::Rex => (ImportSource::Rex, "Rex"),
        _ => (ImportSource::T3, "T3"),
    }
}

/// Whether a thread of T3's can be brought onto a board that starts its agents in Rex: it has no place for them yet.
fn imports_from_both(app: &AppState) -> bool {
    let view = app.view();
    let board = view.as_ref().and_then(|view| app.board(view));
    let is_open = board.is_some_and(|board| board.t3.is_none() && board.rex.is_none());
    let has_t3 = app
        .engine()
        .is_some_and(|engine| engine.ports().lookups.t3_installed());
    is_open && has_t3 && runtime(app).0 == ImportSource::Rex
}

fn import_sessions(menu: &mut Menu, app: &AppState, column: Option<ColumnId>) {
    let (source, name) = runtime(app);
    let title = format!("Import {name} Session…");
    menu.add(title, Pick::Import(source, column));
    if imports_from_both(app) {
        menu.add("Import T3 Session…", Pick::Import(ImportSource::T3, column));
    }
}

/// The plus in a column's header. What it makes goes into that column.
pub fn add_menu(app: &AppState, column: ColumnId) -> Menu {
    let mut menu = Menu::default();
    let (_, name) = runtime(app);
    let title = format!("New {name} Session…");
    menu.add(title, Pick::NewSession(column));
    import_sessions(&mut menu, app, Some(column));
    menu.add("New Card", Pick::NewCard(column));
    let linear = Pick::Import(ImportSource::Linear, Some(column));
    menu.add("Import from Linear…", linear);
    menu
}

pub fn add_to_column(app: &AppState, column: ColumnId, tx: &mut Tx) {
    add_menu(app, column).open(None, format!("{column}-add"), tx);
}

/// The other ways to add a card than the New button's own.
pub fn new_menu(app: &AppState) -> Menu {
    let mut menu = Menu::default();
    let (_, name) = runtime(app);
    menu.add(format!("New {name} Session…"), Pick::Run(Command::NewTask));
    menu.add("New Card", Pick::Run(Command::NewCard));
    menu.separator();
    import_sessions(&mut menu, app, None);
    let linear = Pick::Import(ImportSource::Linear, None);
    menu.add("Import Linear Issue…", linear);
    menu
}

pub fn open_new(app: &AppState, tx: &mut Tx) {
    new_menu(app).open(None, "board-new-more", tx);
}

/// What is done to the board as a whole, and rarely.
pub fn board(app: &AppState) -> Option<Menu> {
    let view = app.view()?;
    let board = app.board(&view)?;
    let done = app.board_screen()?.filter(board.id).show_done;
    let mut menu = Menu::default();
    menu.add_with("Show Done Column", Pick::ShowDone(!done), |item| {
        item.checked(done)
    });
    menu.separator();
    if let Some(link) = &board.linear {
        let (title, can_sync) = app.linear_sync();
        menu.add_with(title, Pick::Run(Command::SyncLinear), |item| {
            item.enabled(can_sync)
        });
        let summary = view.board_summary(board.id, app.seen())?;
        let workspace = summary.linear_url.and_then(|url| {
            let (_, path) = url.split_once("linear.app/")?;
            path.split('/').next()
        });
        if let Some(workspace) = workspace {
            let key = &link.team_key;
            let url = format!("https://linear.app/{workspace}/team/{key}/all");
            menu.add("Open in Linear", Pick::OpenUrl(url));
        }
    }
    if board.due_today.is_some() {
        let resync = Pick::Import(ImportSource::DueToday, None);
        menu.add("Check Linear for Missing Tickets…", resync);
    }
    canvases(&mut menu, board);
    menu.separator();
    let is_review = board.review.is_some();
    let title = if is_review {
        "Stop Reviewing PRs on This Board"
    } else {
        "Use as a PR Review Board"
    };
    menu.add(title, Pick::ReviewBoard(!is_review));
    menu.add(
        "Board Settings…",
        Pick::Run(Command::BoardSettings(Some(board.id))),
    );
    Some(menu)
}

/// The canvases the user linked, and the way to the captain's own.
fn canvases(menu: &mut Menu, board: &Board) {
    let link = || Pick::Run(Command::LinkCanvas);
    let linked = &board.linked_canvases;
    if linked.is_empty() && board.canvases.is_empty() {
        return menu.add("Link Canvas…", link());
    }
    menu.sub("Canvas", |menu| {
        if !board.canvases.is_empty() {
            menu.add("Show the Captain's Canvas", Pick::CaptainsCanvas);
            menu.separator();
        }
        for canvas in linked {
            menu.add(&canvas.title, Pick::OpenUrl(canvas.url()));
        }
        if !linked.is_empty() {
            menu.separator();
        }
        menu.add("Link Canvas…", link());
        if linked.is_empty() {
            return;
        }
        menu.sub("Copy Link", |menu| {
            for canvas in linked {
                menu.add(&canvas.title, Pick::Copy(canvas.url()));
            }
        });
        menu.sub("Unlink", |menu| {
            for canvas in linked {
                menu.add(&canvas.title, Pick::Unlink(canvas.id.clone()));
            }
        });
    });
}

pub fn open_board(app: &AppState, tx: &mut Tx) {
    if let Some(menu) = board(app) {
        menu.open(None, "board-options", tx);
    }
}

impl AppState {
    /// "Linear", or "Donzo" for someone who opens tickets there.
    pub fn linear_app(&self) -> &'static str {
        let has_app = self.outside.has_handler;
        match open::linear_target(&self.settings().links, &has_app) {
            clawban_integrations::linear::urls::Target::Donzo => "Donzo",
            _ => "Linear",
        }
    }

    /// Does what an entry of a menu says. `about` is the card a card's menu is for.
    pub fn pick(&mut self, about: Option<CardId>, pick: Pick, tx: &mut Tx) {
        if let Some(card) = about {
            self.pick_for_card(card, pick, tx);
        } else {
            self.pick_for_board(pick, tx);
        }
        self.sync_board(Some(tx));
    }

    fn is_in(&self, card: CardId, column: ColumnId) -> bool {
        self.view()
            .is_some_and(|view| view.card(card).is_some_and(|c| c.column_id == column))
    }

    fn pick_for_card(&mut self, card: CardId, pick: Pick, tx: &mut Tx) {
        // A ticket, for one, is made of what the card says.
        self.save_card_text(tx);
        let command = match pick {
            Pick::MoveTo(column) if self.is_in(card, column) => return,
            Pick::MoveTo(column) => CardCommand::Move {
                card,
                to: MoveTo::Column(column),
                by: By::User,
            },
            Pick::MoveToBoard(board) => CardCommand::MoveToBoard { card, board },
            Pick::Priority(priority) => {
                CardCommand::Edit(card, vec![CardField::Priority(priority)])
            }
            Pick::HandsOff(on) => CardCommand::SetHandsOff(card, on),
            Pick::AutoMove(on) => CardCommand::SetAutoMove(card, on),
            Pick::DismissTurn(on) => CardCommand::DismissTurn(card, on),
            Pick::CreateTicket => CardCommand::CreateTicket(card),
            Pick::Delete => CardCommand::Delete(card),
            Pick::Repo(repo) => CardCommand::Edit(card, vec![CardField::Rex(Some(*repo))]),
            Pick::RepoFolder => return self.pick_card_folder(card, tx),
            Pick::Project(project) => return self.pick_card_project(card, *project, tx),
            Pick::Model(model) => {
                self.card_panel_mut(card).start.model = model.map(|picked| *picked);
                return;
            }
            Pick::SettleAndRemove => {
                let remove = Worktree::Remove { keep_forks: false };
                return self.settle_agent(card, true, remove, tx);
            }
            Pick::ResetLoop => return self.reset_loop_from_card(card, tx),
            Pick::Detach => return self.detach_agent(card, tx),
            Pick::Refresh => return self.refresh_agent(card, tx),
            Pick::Settle(on) => return self.settle_agent(card, on, Worktree::Keep, tx),
            Pick::Start => return self.start_agent(card, StartOptions::default(), tx),
            Pick::Show => {
                self.close_popover();
                return self.show_card(card, tx);
            }
            Pick::OpenIssue => return self.open_issue(card, tx),
            other => return self.pick_for_board(other, tx),
        };
        self.apply(command, tx);
    }

    fn pick_for_board(&mut self, pick: Pick, tx: &mut Tx) {
        let Some(board) = self.selected else { return };
        match pick {
            Pick::Run(command) => self.run(command, tx),
            Pick::OpenPr(url) => self.open_pull_request_by_settings(&url, tx),
            Pick::Copy(text) => tx.copy(text),
            Pick::OpenUrl(url) => self.open_link_outside(&url, tx),
            Pick::Reveal(path) => self.open_on_mac(&Openable::Reveal(path.into()), tx),
            Pick::Color(column) => self.pick_color(column),
            Pick::Shift(column, index) => self.shift_column(column, index, tx),
            Pick::Collapse(column, on) => {
                self.edit_column(column, ColumnField::Collapsed(on), tx);
            }
            Pick::NewCard(column) => {
                if let Some(state) = access(self) {
                    state.begin_new_card(&column.to_string(), tx);
                }
            }
            Pick::ShowDone(on) => {
                if let Some(screen) = self.board_screen_mut() {
                    let mut filter = screen.filter(board);
                    filter.show_done = on;
                    screen.set_filter(board, &filter);
                }
            }
            Pick::NewSession(column) => self.new_session_in(column),
            Pick::Import(source, column) => self.import(source, column, tx),
            Pick::CaptainsCanvas => {
                self.card = None;
                let edit = PanelEdit::OpenOn(PanelTab::Canvas);
                self.apply(UiCommand::Panel { board, edit }, tx);
            }
            Pick::Unlink(canvas) => {
                self.apply(CanvasCommand::Unlink { board, canvas }, tx);
            }
            Pick::ReviewBoard(on) => {
                self.apply(BoardCommand::SetReviewBoard(board, on), tx);
            }
            // The rest are about a card.
            _ => {}
        }
    }

    /// Puts a column at `index` among those on show.
    pub fn shift_column(&mut self, column: ColumnId, index: usize, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let (Some(board), Some(screen)) = (self.board(&view), self.board_screen()) else {
            return;
        };
        let shown = shown(board, &screen.filter(board.id));
        let shown = Some(shown.iter().map(|c| c.id).collect());
        let board = board.id;
        self.apply(
            BoardCommand::MoveColumn {
                board,
                column,
                index,
                shown,
            },
            tx,
        );
    }
}
