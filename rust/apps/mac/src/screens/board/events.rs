//! What someone does on the board, as commands.

use std::collections::HashSet;

use clawban_domain::card::Priority;
use clawban_domain::ids::{BoardId, CardId, ColumnId};
use clawban_domain::pr::PrDetails;
use clawban_domain::pr::link::PrLink;
use clawban_engine::command::{
    BoardCommand, By, CardCommand, CardDraft, CardField, ColumnField, Made, MoveTo, PanelEdit,
    UiCommand,
};
use clawban_engine::engine::Engine;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::ports::Openable;
use clawban_integrations::linear::urls::{self, Target};
use clawban_kit::board::{BoardEvent, CardMove, CardPress, ColumnPress, NextPress};
use clawban_kit::theme::ThemeColor;
use clawban_kit::ui::ColorPickerState;
use clawban_store::settings::ui_state::PanelTab;
use rune::Tx;

use super::columns;
use super::menus;
use super::state::{Popover, access};
use crate::shell::command::Command;
use crate::shell::open;
use crate::shell::origin::Spotlight;
use crate::shell::route::ImportSource;
use crate::shell::state::AppState;

/// A card was dropped: the board shows it there already, and the engine is told once.
pub fn moved(app: &mut AppState, mv: &CardMove, tx: &mut Tx) {
    let (Ok(card), Ok(column)) = (mv.card.parse::<CardId>(), mv.to.column.parse::<ColumnId>())
    else {
        return;
    };
    // The card after it on show. Cards the filter hides keep their places around it.
    let before = access(app).and_then(|board| {
        let column = board.columns().iter().find(|c| c.id == mv.to.column)?;
        column.cards.get(mv.to.index + 1)?.id.parse().ok()
    });
    let to = MoveTo::Place { column, before };
    let by = By::User;
    if app.apply(CardCommand::Move { card, to, by }, tx).is_none() {
        app.refuse();
    }
    app.redraw_board(tx);
}

pub fn happened(app: &mut AppState, event: &BoardEvent, tx: &mut Tx) {
    match event {
        BoardEvent::Card { card, press } => {
            if let Ok(card) = card.parse() {
                card_pressed(app, card, *press, tx);
            }
        }
        BoardEvent::CardNamed { card, title } => {
            if let Ok(card) = card.parse() {
                let title = CardField::Title(title.clone());
                app.apply(CardCommand::Edit(card, vec![title]), tx);
            }
        }
        BoardEvent::Column { column, press } => {
            if let Ok(column) = column.parse() {
                column_pressed(app, column, *press, tx);
            }
        }
        BoardEvent::ColumnNamed { column, name } => {
            if let Ok(column) = column.parse() {
                app.edit_column(column, ColumnField::Name(name.clone()), tx);
            }
        }
        BoardEvent::CardAdded { column, title } => {
            if let Ok(column) = column.parse() {
                app.add_card(column, title, tx);
            }
        }
    }
    app.sync_board(Some(tx));
}

fn card_pressed(app: &mut AppState, card: CardId, press: CardPress, tx: &mut Tx) {
    match press {
        CardPress::Open if tx.mods().cmd && app.mention(card, tx) => {}
        CardPress::Open | CardPress::PullRequests => {
            app.run(Command::OpenCard(card), tx);
        }
        CardPress::Status => {
            menus::open_card_status(app, card, format!("{card}-status"), tx);
        }
        CardPress::Issue => app.open_issue(card, tx),
        CardPress::Parent => {
            let parent = app.view().and_then(|view| {
                let detail = view.card_detail(card, app.seen())?;
                detail.relations.parent?.card_id()
            });
            if let Some(parent) = parent {
                app.show_card(parent, tx);
            }
        }
        CardPress::Answer => {
            let agent = app.agent_of(card);
            let is_rex = agent.is_some_and(|a| a.rex.is_some());
            app.run(
                if is_rex {
                    Command::OpenAgentApp(card)
                } else {
                    Command::OpenCard(card)
                },
                tx,
            );
        }
        CardPress::Start => app.start_agent(card, StartOptions::default(), tx),
        CardPress::Chat => app.run(Command::OpenAgent(card), tx),
        CardPress::AgentApp => app.run(Command::OpenAgentApp(card), tx),
        // The board edits the title itself.
        CardPress::EditTitle => {}
    }
}

fn column_pressed(app: &mut AppState, column: ColumnId, press: ColumnPress, tx: &mut Tx) {
    match press {
        ColumnPress::Color => app.pick_color(column),
        ColumnPress::Add => menus::add_to_column(app, column, tx),
        ColumnPress::Import => app.import(ImportSource::Linear, Some(column), tx),
        ColumnPress::Collapse(on) => app.edit_column(column, ColumnField::Collapsed(on), tx),
    }
}

pub fn next_pressed(app: &mut AppState, press: NextPress, tx: &mut Tx) {
    use clawban_domain::board::card_refs::Filter;

    let Some(board) = app.selected else { return };
    let mission = app
        .view()
        .and_then(|view| clawban_engine::query::mission_filter(&app.ui(), &view, board));
    let refs = |anchor, filter, mission| Popover::Refs {
        anchor,
        filter,
        mission,
    };
    let popover = match press {
        NextPress::Show(card) => {
            if let Ok(card) = card.parse() {
                app.close_popover();
                app.jump_to(card, tx);
            }
            return;
        }
        NextPress::More(_) => Popover::More,
        NextPress::Working => refs("next-working", Filter::Working, None),
        NextPress::Open => refs("next-open", Filter::Open, None),
        NextPress::MissionCards => {
            let summary = app.view().and_then(|view| {
                let summary = view.board_summary(board, app.seen())?;
                summary.missions.get(&mission?).copied()
            });
            let is_done = summary.is_some_and(|p| p.total > 0 && p.done == p.total);
            let filter = if is_done { Filter::Done } else { Filter::Open };
            refs("next-mission-cards", filter, mission)
        }
        NextPress::MissionDone => refs("next-mission-done", Filter::Done, mission),
        NextPress::Inbox => {
            let edit = PanelEdit::OpenOn(PanelTab::Inbox);
            app.card = None;
            app.apply(UiCommand::Panel { board, edit }, tx);
            return;
        }
        NextPress::ClearMission => {
            app.close_popover();
            let edit = PanelEdit::FilterBy(None);
            app.apply(UiCommand::Panel { board, edit }, tx);
            return;
        }
        NextPress::Canvas(index) => {
            let view = app.view();
            let linked = view.as_ref().and_then(|view| {
                let canvas = view.board(board)?.linked_canvases.get(index)?;
                Some(canvas.url())
            });
            if let Some(url) = linked {
                app.open_link_outside(&url, tx);
            }
            return;
        }
    };
    if let Some(screen) = app.board_screen_mut() {
        screen.toggle(popover);
    }
}

impl AppState {
    pub fn close_popover(&mut self) {
        if let Some(screen) = self.board_screen_mut() {
            screen.popover = None;
        }
    }

    pub fn edit_column(&mut self, column: ColumnId, field: ColumnField, tx: &mut Tx) {
        let Some(board) = self.selected else { return };
        self.apply(
            BoardCommand::EditColumn {
                board,
                column,
                field,
            },
            tx,
        );
    }

    pub fn add_card(&mut self, column: ColumnId, title: &str, tx: &mut Tx) {
        if let Some(board) = self.selected {
            self.add_card_on(board, column, title, tx);
        }
    }

    /// Adds a card with this title to any board. A pasted pull request's link names the card after it. `false` when it
    /// wasn't added.
    pub fn add_card_on(
        &mut self,
        board: BoardId,
        column: ColumnId,
        title: &str,
        tx: &mut Tx,
    ) -> bool {
        let link = PrLink::pasted(title);
        let url = title.trim().to_owned();
        let short = link.as_ref().map(|link| link.card_title(""));
        let draft = CardDraft {
            board,
            column,
            title: short.clone().unwrap_or_else(|| title.to_owned()),
            notes: link.as_ref().map_or_else(String::new, |_| url.clone()),
            priority: Priority::None,
            local_only: false,
        };
        let Some(added) = self.apply(CardCommand::Add(draft), tx) else {
            return false;
        };
        if let (Made::Card(card), Some((link, short))) = (added.made, link.zip(short)) {
            self.name_after_pull(card, (link, url), short, tx);
        }
        true
    }

    /// Titles a card after its pull request once GitHub has said what that is called, unless the user named it since.
    fn name_after_pull(
        &mut self,
        card: CardId,
        (link, url): (PrLink, String),
        short: String,
        tx: &mut Tx,
    ) {
        let Some(desk) = self.engine().and_then(Engine::services) else {
            return;
        };
        let read = move || {
            let eyes = &desk.tools.eyes;
            eyes.refresh_pulls(std::slice::from_ref(&url), &HashSet::new(), true);
            eyes.pull(&url)
        };
        let done = move |app: &mut Self, found: Option<PrDetails>, tx: &mut Tx| {
            let view = app.view();
            let now = view.as_ref().and_then(|view| view.card(card));
            if let Some(found) = found
                && now.is_some_and(|card| card.title == short)
            {
                let title = CardField::Title(link.card_title(&found.title));
                app.apply(CardCommand::Edit(card, vec![title]), tx);
            }
        };
        self.in_background(read, done, tx);
    }

    /// Opens the picker for a column's colour under its dot.
    pub fn pick_color(&mut self, column: ColumnId) {
        let theme = self.theme();
        let appearance = self.settings().appearance.clone();
        let Some(view) = self.view() else { return };
        let board = self.board(&view);
        let Some(found) = board.and_then(|b| b.columns.iter().find(|c| c.id == column)) else {
            return;
        };
        let color = columns::accent(found, &appearance, &theme);
        if let Some(screen) = self.board_screen_mut() {
            screen.picker = ColorPickerState::new(color);
            screen.toggle(Popover::Color(column));
        }
    }

    pub fn set_color(&mut self, column: ColumnId, color: Option<ThemeColor>, tx: &mut Tx) {
        let hex = color.map(ThemeColor::hex);
        self.edit_column(column, ColumnField::Color(hex), tx);
        self.sync_board(Some(tx));
    }

    /// ⌘-click with a chat open names the card in it. `false` when there is no chat to name it in.
    fn mention(&mut self, card: CardId, tx: &mut Tx) -> bool {
        let Some(board) = self.selected else {
            return false;
        };
        let ui = self.ui();
        let is_open = ui.boards.captain_panels.get(&board).is_some_and(|p| p.open);
        if !is_open || self.view().is_none_or(|v| v.card(card).is_none()) {
            return false;
        }
        self.card = None;
        self.mention_card(card, tx);
        true
    }

    /// Opens a card's Linear issue where the user has them open.
    pub fn open_issue(&mut self, card: CardId, tx: &mut Tx) {
        let issue = self
            .view()
            .and_then(|view| view.card(card)?.linear_issue().cloned());
        let Some(issue) = issue else { return };
        self.open_in_linear(Some(&issue.identifier), &issue.url, tx);
    }

    /// Opens a page of Linear where the user has its links open; `identifier` is the issue's it is about, if its address
    /// doesn't say.
    pub fn open_in_linear(&mut self, identifier: Option<&str>, url: &str, tx: &mut Tx) {
        let ticket = identifier
            .map(str::to_owned)
            .or_else(|| urls::identifier(url));
        let target = open::linear_target(&self.settings().links, &self.outside.has_handler);
        // Only then is it looked up: Donzo's database is a file, which may be busy.
        let asked = ticket.clone().filter(|_| target == Target::Donzo);
        let link = url.to_owned();
        let go = move |app: &mut Self, task: Option<String>, tx: &mut Tx| {
            let task = |_: &str| task.clone();
            let has_app = app.outside.has_handler;
            let to = urls::destination(ticket.as_deref(), &link, target, task, has_app);
            app.open_web_link(&link, |_| to, tx);
        };
        match asked {
            Some(ticket) if open::is_web(url) => {
                let donzo_task = self.outside.donzo_task;
                self.in_background(move || donzo_task(&ticket), go, tx);
            }
            _ => go(self, None, tx),
        }
    }

    /// Opens a web address in the browser.
    pub fn open_link_outside(&mut self, url: &str, tx: &mut Tx) {
        self.open_web_link(url, |_| url.to_owned(), tx);
    }

    /// Opens or reveals something with macOS.
    pub fn open_on_mac(&mut self, what: &Openable, tx: &mut Tx) {
        let opened = self.engine().map(|engine| engine.ports().opener.open(what));
        if let Some(Err(why)) = opened {
            self.warn(why.to_string(), tx);
        }
    }

    /// Opens a card and makes sure the board shows it: a filter, a mission or the Shipping Yard may hide it.
    pub fn show_card(&mut self, id: CardId, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let Some(card) = view.card(id) else { return };
        let Some(board) = view.board(card.board_id) else {
            return;
        };
        self.run(Command::OpenCard(id), tx);
        let mission = clawban_engine::query::mission_filter(&self.ui(), &view, board.id);
        if mission.is_some() && mission != card.mission_id {
            let (board, edit) = (board.id, PanelEdit::FilterBy(None));
            self.apply(UiCommand::Panel { board, edit }, tx);
        }
        if let Some(screen) = self.board_screen_mut() {
            let mut filter = screen.filter(board.id);
            filter.show_done |= board.is_closed_column(card.column_id);
            if !filter.finds(card) {
                filter.search.clear();
            }
            screen.set_filter(board.id, &filter);
        }
        self.sync_board(Some(tx));
        self.reveal(id, tx);
    }

    /// Scrolls the board to a card.
    pub fn reveal(&mut self, card: CardId, tx: &mut Tx) {
        let found = access(self).and_then(|board| board.find(&card.to_string()));
        if let Some(slot) = found {
            tx.scroll_into_view_in("board-scroll", format!("column-{}", slot.column));
            tx.scroll_into_view_in("board", card.to_string());
        }
    }

    /// Shows a card and points at it for a moment, as a click on a notification does.
    pub fn jump_to(&mut self, card: CardId, tx: &mut Tx) {
        self.show_card(card, tx);
        if let Some(board) = self.selected {
            let at = self.now();
            self.spotlight = Some(Spotlight { card, board, at });
        }
    }
}
