//! What a click on the menu bar item opens: a card added in one line, and the agents with the ones that wait first.

use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::{Card, Priority};
use clawban_domain::ids::BoardId;
use clawban_domain::yard::AgentGroup;
use clawban_engine::command::{CardCommand, CardDraft, SettingsCommand};
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::Field;
use clawban_kit::ui::icons;
use rune::{
    Cx, El, Key, KeyEvent, PopupItem, PopupMenu, SharedWindowSpec, TextEdit, Tx, WindowOptions,
    col, el, icon, row,
};

use super::command::Command;
use super::sidebar::symbol;
use super::state::AppState;
use super::views::ring;

const WINDOW: &str = "menu-bar";
const WIDTH: f32 = 340.0;
const FIELD: &str = "quick-add";
const BOARD: &str = "quick-add-board";

/// Whether the window is up. Only the window itself can close itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    No,
    Yes,
    Closing,
}

/// The card that is being typed.
pub struct QuickAdd {
    shown: Shown,
    title: TextEdit,
    /// "Added to Chores → Todo".
    added: Option<String>,
}

impl Default for QuickAdd {
    fn default() -> Self {
        Self {
            shown: Shown::No,
            title: TextEdit::new(""),
            added: None,
        }
    }
}

#[cfg(test)]
impl QuickAdd {
    pub fn type_title(&mut self, title: &str) {
        self.title = TextEdit::new(title);
    }
}

/// Opens it under the menu bar item, or closes it when it is open.
pub fn toggle(app: &mut AppState, tx: &mut Tx) {
    if app.quick_add.shown != Shown::No {
        app.quick_add.shown = Shown::Closing;
        return;
    }
    app.quick_add.shown = Shown::Yes;
    app.quick_add.added = None;
    let mut spec = SharedWindowSpec::new(WINDOW, "Clawban", (WIDTH, 200.0), view)
        .options(
            WindowOptions::default()
                .borderless(true)
                .always_on_top(true)
                .resizable(false)
                .transparent(true)
                .min_size((0.0, 0.0))
                // It takes the keys without bringing the main window forward, which would take them right back.
                .macos(|mac| mac.nonactivating_panel(true)),
        )
        .fit_content_height()
        .color_scheme(super::views::color_scheme(app))
        .on_focus(|_, has_focus, tx| {
            if has_focus {
                tx.focus(FIELD, true);
            } else {
                tx.close_window();
            }
        })
        .poll(|app: &mut AppState, _, tx| {
            if app.quick_add.shown == Shown::Closing {
                tx.close_window();
            }
            false
        })
        .on_close(|app, _| app.quick_add.shown = Shown::No)
        // Before the field, which would only give up the focus.
        .on_key_capture(|_, ev: &KeyEvent, tx| {
            let is_escape = ev.key == Key::Escape;
            if is_escape {
                tx.close_window();
            }
            is_escape
        });
    if let Some(at) = app.tray.as_ref().and_then(crate::platform::tray::below) {
        spec = spec.logical_position((at.0 - f64::from(WIDTH) / 2.0, at.1));
    }
    tx.open_shared_window(spec);
}

/// The board a new card goes to: the one picked last, else the first that isn't Linear's.
fn target<'v>(app: &AppState, view: &'v View) -> Option<&'v Board> {
    let picked = app.settings().app.quick_add_board;
    let boards = view.boards();
    picked
        .and_then(|id| view.board(id))
        .or_else(|| boards.iter().find(|b| b.linear.is_none()).copied())
        .or_else(|| boards.first().copied())
}

/// Every agent on the move with its group. The groups that need the user come first.
fn agents<'v>(app: &AppState, view: &'v View) -> Vec<(AgentGroup, &'v Card)> {
    let groups = view.agent_groups(app.seen()).into_iter();
    groups
        .flat_map(|of| of.cards.into_iter().map(move |card| (of.group, card)))
        .collect()
}

impl AppState {
    fn pick_quick_add_board(&mut self, board: BoardId, tx: &mut Tx) {
        let mut settings = self.settings().app.clone();
        settings.quick_add_board = Some(board);
        self.apply(SettingsCommand::App(Box::new(settings)), tx);
    }

    /// Adds the typed card to the first column that takes new work.
    pub fn quick_add(&mut self, tx: &mut Tx) {
        let title = self.quick_add.title.text.trim().to_owned();
        let Some(view) = self.view().filter(|_| !title.is_empty()) else {
            return;
        };
        let Some(board) = target(self, &view) else {
            return;
        };
        let column = board
            .column_for(ColumnRole::Todo)
            .or_else(|| board.column_for(ColumnRole::Backlog))
            .or_else(|| board.columns.iter().find(|c| !c.hidden));
        let Some(column) = column else { return };
        let draft = CardDraft {
            board: board.id,
            column: column.id,
            title,
            notes: String::new(),
            priority: Priority::default(),
            local_only: false,
        };
        if self.apply(CardCommand::Add(draft), tx).is_some() {
            self.quick_add.added = Some(format!("Added to {} → {}", board.name, column.name));
            self.quick_add.title = TextEdit::new("");
        }
    }

    fn open_main_window(&self, tx: &mut Tx) {
        if let Some(handle) = &self.handle {
            handle.open();
        }
        tx.close_window();
    }
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let p = &theme.p;
    let line = || el().w_full().h(1.0).fill(p.hairline.color());
    let view = app.view();
    let body = match &view {
        Some(view) => {
            let agents = agents(app, view);
            let list = (!agents.is_empty()).then(|| {
                col()
                    .w_full()
                    .gap(4.0)
                    .child(line())
                    .child(
                        theme
                            .text("Agents", TypeRole::Title, p.text)
                            .role("heading")
                            .pt(6.0),
                    )
                    .children(
                        agents
                            .into_iter()
                            .map(|(group, card)| agent(&theme, group, card)),
                    )
            });
            col()
                .w_full()
                .gap(10.0)
                .child(add(app, view, &theme))
                .children(list)
        }
        None => col().child(theme.text("There are no boards yet.", TypeRole::Body, p.text_dim)),
    };
    let open = Button::secondary("Open Clawban")
        .key("open-clawban")
        .on_press(|app: &mut AppState, tx| app.open_main_window(tx));
    let quit = Button::secondary("Quit")
        .key("quit")
        .on_press(|app: &mut AppState, tx| app.run(Command::Quit, tx));
    col()
        .key(WINDOW)
        .role("dialog")
        .label("Clawban")
        .w_full()
        .px(14.0)
        .py(14.0)
        .gap(10.0)
        .radius(radius::LG)
        .fill(p.canvas.color())
        .border(1.0, p.hairline_strong.color())
        .child(body)
        .child(line())
        .child(
            row()
                .w_full()
                .child(open.build(&theme))
                .child(el().grow(1.0))
                .child(quit.build(&theme)),
        )
}

fn add(app: &AppState, view: &View, theme: &Theme) -> El {
    let p = &theme.p;
    let field = Field::new("New card", &app.quick_add.title)
        .placeholder("New card…")
        .key(FIELD)
        .on_edit(|app: &mut AppState| &mut app.quick_add.title)
        .on_submit(AppState::quick_add)
        .build(theme);
    let name = target(app, view).map_or("", |board| &board.name);
    let picker = ring(theme, row())
        .key(BOARD)
        .role("combobox")
        .label(format!("Board: {name}"))
        .w(120.0)
        .shrink_by(0.0)
        .px(8.0)
        .py(6.0)
        .gap(4.0)
        .center_y()
        .radius(radius::MD)
        .border(1.0, p.hairline_strong.color())
        .focusable(true)
        .press_on_return()
        .on_press(pick_board)
        .child(
            theme
                .text(name, TypeRole::Body, p.text)
                .truncate()
                .grow(1.0),
        )
        .child(
            icon(&icons::CHEVRON_DOWN, theme.t.icon_size(TypeRole::Micro))
                .color(p.text_dim.color()),
        );
    let added = app.quick_add.added.as_ref().map(|added| {
        theme
            .text(added, TypeRole::Meta, p.text_dim)
            .role("status")
            .wrap()
    });
    col()
        .w_full()
        .gap(10.0)
        .child(
            theme
                .text("Quick add", TypeRole::Title, p.text)
                .role("heading"),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0).child(field))
                .child(picker),
        )
        .children(added)
}

fn pick_board(app: &mut AppState, tx: &mut Tx) {
    let Some(view) = app.view() else { return };
    let picked = target(app, &view).map(|board| board.id);
    let boards = view.boards();
    let items = boards.iter().map(|board| {
        let name = super::toolbar::emoji(board).map_or_else(
            || board.name.clone(),
            |emoji| format!("{emoji} {}", board.name),
        );
        PopupItem::new(board.id.to_string(), name).checked(Some(board.id) == picked)
    });
    tx.popup_menu(
        PopupMenu::new().items(items),
        BOARD,
        |app: &mut AppState, id, tx| {
            if let Some(board) = id.and_then(|id| id.parse().ok()) {
                app.pick_quick_add_board(board, tx);
            }
        },
    );
}

fn agent(theme: &Theme, group: AgentGroup, card: &Card) -> El {
    let Some(agent) = &card.agent else {
        return el();
    };
    let p = &theme.p;
    let id = card.id;
    let is_your_turn = group == AgentGroup::YourTurn;
    let needs_user = is_your_turn || matches!(group, AgentGroup::Failed | AgentGroup::NeedsInput);
    let color = if needs_user { p.amber_text } else { p.text_dim };
    let state = agent.display_state(is_your_turn);
    let picture = icon(
        symbol(agent, is_your_turn),
        theme.t.icon_size(TypeRole::Body),
    );
    ring(theme, row())
        .key(format!("menu-bar-agent-{id}"))
        .role("button")
        .label(format!("{}, {state}", card.title))
        .w_full()
        .center_y()
        .gap(7.0)
        .px(4.0)
        .py(4.0)
        .radius(radius::MD)
        .hover_fill(p.sidebar_row_hover.color())
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.run(Command::OpenAgentApp(id), tx);
            tx.close_window();
        })
        .child(picture.color(color.color()))
        .child(
            theme
                .text(&card.title, TypeRole::Body, p.text)
                .truncate()
                .grow(1.0),
        )
        .child(theme.text(state, TypeRole::Meta, p.text_dim).shrink_by(0.0))
}
