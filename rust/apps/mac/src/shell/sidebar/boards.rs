//! A board's row. Only what asks something of the user has a colour.

use clawban_domain::board::{Board, BoardIcon};
use clawban_domain::ids::{BoardId, SectionId};
use clawban_engine::command::BoardCommand;
use clawban_engine::query::BoardSummary;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{REGULAR, SEMIBOLD, TypeRole};
use clawban_kit::ui::Button;
use clawban_kit::ui::board_icon;
use clawban_kit::ui::icons;
use clawban_kit::ui::inline_name;
use clawban_kit::ui::status_dot;
use rune::{El, Key, KeyEvent, Tx, el, icon, row};

use super::{Boards, Moving, Target, chip, drop_target, menus, pressable};
use crate::shell::command::Command;
use crate::shell::route::Over;
use crate::shell::state::AppState;
use crate::shell::toolbar::plain_icon;

pub fn key(board: BoardId) -> String {
    format!("board-{board}")
}

pub fn row_of(
    app: &AppState,
    (view, listing): Boards<'_>,
    theme: &Theme,
    id: BoardId,
    section: Option<SectionId>,
) -> El {
    let Some((board, says)) = view.board(id).zip(listing.says.get(&id)) else {
        return el();
    };
    let is_selected = app.over == Over::Nothing && app.selected == Some(id);
    let is_renaming = app.sidebar.renaming == Some(id) && app.sidebar.name.is_editing();
    let p = &theme.p;
    let color = if is_selected {
        p.sidebar_text
    } else {
        p.sidebar_muted
    };
    let picture = el().w(16.0).center().child(board_icon(
        theme,
        plain_icon(says.icon.as_ref(), &board.symbol),
        theme.t.scaled(15.0),
        color,
    ));
    if is_renaming {
        let field = inline_name(
            theme,
            &app.sidebar.name,
            "Board name",
            1,
            el,
            |app: &mut AppState| &mut app.sidebar.name,
            move |app: &mut AppState, name, tx| {
                app.apply(BoardCommand::Rename(id, name), tx);
            },
        );
        return row()
            .key(key(id))
            .w_full()
            .center_y()
            .gap(7.0)
            .px(8.0)
            .py(2.5)
            .child(picture)
            .child(field);
    }

    let weight = if is_selected { SEMIBOLD } else { REGULAR };
    let name = theme
        .styled(
            &board.name,
            theme.t.font_weight(TypeRole::Body, weight),
            p.sidebar_text,
        )
        .truncate()
        .grow(1.0)
        .opacity(if board.completed_at.is_some() {
            0.6
        } else {
            1.0
        });
    let rename = Button::icon(&icons::PENCIL, "Rename board")
        .key(format!("rename-{id}"))
        .on_press(move |app: &mut AppState, tx| app.rename_board(id, tx));
    let trailing = el()
        .min_w(theme.t.icon_button())
        .h(18.0)
        .shrink_by(0.0)
        .child(
            row()
                .w_full()
                .h_full()
                .center_y()
                .justify_end()
                .gap(5.0)
                .group_opacity(1.0, 0.0)
                .children(says.draw(theme)),
        );
    let open = pressable(theme, is_selected)
        .key(key(id))
        .label(says.said(board))
        .py(5.5)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            if !app.is_board_mention(id, tx) {
                app.run(Command::OpenBoard(id), tx);
            }
        })
        .on_key(move |app: &mut AppState, ev: &KeyEvent, tx| {
            let is_menu =
                ev.key == Key::ContextMenu || (ev.key == Key::Function(10) && ev.mods.shift);
            if is_menu {
                menus::board(app, id, key(id).into(), tx);
            }
            is_menu
        })
        .child(picture)
        .child(name)
        .child(trailing);
    let is_completed = board.completed_at.is_some();
    let open = if is_completed {
        open
    } else {
        let name = board.name.clone();
        let open = open
            .drag_payload(Moving::Board(id))
            .drag_preview(move |app: &AppState| chip(app, &name));
        drop_target(open, Target::Board(id, section))
    };
    let line = (app.sidebar.target == Some(Target::Board(id, section))).then(|| {
        el().absolute(4.0, 0.0)
            .w_full()
            .h(2.0)
            .radius(1.0)
            .fill(p.accent.color())
    });
    // The pencil is beside the row's own button, not in it, so that each can be pressed by itself.
    el().key(format!("row-{id}"))
        .w_full()
        .hover_group()
        .on_secondary_press(move |app: &mut AppState, press, tx| {
            menus::board(app, id, press.into(), tx);
        })
        .child(open)
        .children(line)
        .child(
            row()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center_y()
                .justify_end()
                .px(5.0)
                .child(el().group_opacity(0.0, 1.0).child(rename.build(theme))),
        )
}

/// What a row says beside the board's name.
pub struct Says {
    /// A green check while the board is completed.
    icon: Option<BoardIcon>,
    /// Why the last sync failed.
    problem: Option<String>,
    waiting: usize,
    open: usize,
}

impl Says {
    pub fn of(summary: BoardSummary<'_>) -> Self {
        let linear = summary.board.linear.as_ref();
        Self {
            icon: summary.icon,
            problem: linear.and_then(|l| l.last_sync_error.clone()),
            waiting: summary.inbox_needing_user + summary.needing_user.len(),
            open: summary.open,
        }
    }

    fn said(&self, board: &Board) -> String {
        let mut said = board.name.clone();
        if self.waiting > 0 {
            said += &format!(", {} waiting for you", self.waiting);
        } else if self.open > 0 {
            said += &format!(", {} open", self.open);
        }
        if let Some(problem) = &self.problem {
            said += &format!(", sync failed: {problem}");
        }
        said
    }

    fn draw(&self, theme: &Theme) -> Vec<El> {
        let p = &theme.p;
        let mut out = Vec::new();
        if let Some(problem) = &self.problem {
            let size = theme.t.icon_size(TypeRole::Micro);
            out.push(
                el().help(problem)
                    .child(icon(&icons::WARNING_FILL, size).color(p.amber_text.color())),
            );
        }
        if self.waiting > 0 {
            let help = format!(
                "{} waiting for you on this board: cards and inbox items",
                self.waiting
            );
            out.push(
                row()
                    .center_y()
                    .gap(4.0)
                    .help(help)
                    .child(status_dot(p.amber, 6.0))
                    .child(theme.strong(self.waiting.to_string(), TypeRole::Mono, p.amber_text)),
            );
        } else if self.open > 0 {
            out.push(theme.text(self.open.to_string(), TypeRole::Mono, p.sidebar_muted));
        }
        out
    }
}
