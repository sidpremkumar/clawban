//! The sidebar: the Bridge, the boards in their sections, the agents at work, completed boards, projects
//! to make a board for, and the integrations.

mod agents;
mod boards;
#[cfg(test)]
mod list_tests;
mod listing;
mod menus;
mod suggested;
#[cfg(test)]
mod suggested_tests;

pub use agents::symbol;

use clawban_domain::board::review::ReviewPreset;
use clawban_domain::ids::{BoardId, SectionId};
use clawban_engine::command::{SectionCommand, UiCommand};
use clawban_engine::query::View;
use clawban_integrations::linear::model::MyProject;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{BOLD, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::InlineName;
use clawban_kit::ui::icons;
use clawban_store::settings::panel_width::Panel;
use clawban_store::settings::ui_state::Collapsed;
use rune::{Current, Cursor, Drag, El, ScrollSpec, Tx, col, el, icon, row};

use self::listing::{Listing, Lists};
use super::command::Command;
use super::kept::Made;
use super::route::Over;
use super::state::AppState;
use super::views::{points, ring};
use super::{integrations, toolbar};

/// The most room what is below the rows takes before it scrolls.
const PINNED_HEIGHT: f32 = 240.0;

/// What the sidebar keeps while it is used.
#[derive(Default)]
pub struct SidebarState {
    /// The board whose name is being edited, in `name`.
    renaming: Option<BoardId>,
    name: InlineName,
    /// Where a dragged row would go.
    target: Option<Target>,
    pub integrations_open: bool,
    /// Its width while its edge is dragged.
    width: Option<f64>,
    /// Projects to suggest in a demo, which has no services to look for any.
    pub sample_projects: Vec<MyProject>,
    lists: Lists,
}

/// A row that is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moving {
    Board(BoardId),
    Section(SectionId),
}

/// Where one can be let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Before this board, which is in this section.
    Board(BoardId, Option<SectionId>),
    /// A section's title; `None` is the boards in no section.
    Section(Option<SectionId>),
}

impl Target {
    /// What letting go here does, if anything.
    pub fn drop(self, moving: Moving) -> Option<SectionCommand> {
        match (self, moving) {
            (Self::Board(before, _), Moving::Board(board)) if board == before => None,
            (Self::Board(before, section), Moving::Board(board)) => {
                Some(SectionCommand::PlaceBoard {
                    board,
                    section,
                    before: Some(before),
                })
            }
            (Self::Section(section), Moving::Board(board)) => Some(SectionCommand::PlaceBoard {
                board,
                section,
                before: None,
            }),
            (Self::Section(Some(before)), Moving::Section(section)) if section != before => {
                Some(SectionCommand::Move {
                    section,
                    before: Some(before),
                })
            }
            _ => None,
        }
    }
}

pub fn view(app: &AppState, theme: &Theme, layer: &mut Vec<El>) -> El {
    let p = &theme.p;
    let width = app
        .sidebar
        .width
        .unwrap_or_else(|| app.ui().panels.width(Panel::Sidebar));
    let boards = app.view();
    let listing = boards.as_ref().map(|view| app.sidebar_listing(view));
    let boards = boards.as_deref().zip(listing.as_ref());
    let rows = boards.map_or_else(
        || vec![title(theme, "Boards")],
        |boards| rows(app, boards, theme),
    );
    let pinned = boards.and_then(|boards| pinned(app, boards, theme));
    let list = col()
        .key("sidebar-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .gap(2.0)
                .px(8.0)
                .pt(6.0)
                .pb(12.0)
                .children(rows),
        );
    row()
        .key("sidebar")
        .role("navigation")
        .label("Sidebar")
        .w(points(width))
        .shrink_by(0.0)
        .h_full()
        .fill(p.sidebar.color())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(toolbar::over_sidebar(app, theme))
                .child(list)
                .children(pinned)
                .children(
                    (!app.integrations.is_empty()).then(|| integrations::footer(app, theme, layer)),
                ),
        )
        .child(edge(theme))
}

/// The line at its side, which can be dragged.
fn edge(theme: &Theme) -> El {
    el().key("sidebar-edge")
        .w(5.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .a11y_hidden()
        .on_drag(|app: &mut AppState, drag: &mut Drag, tx| app.drag_edge(drag, tx))
        .child(
            el().absolute(4.0, 0.0)
                .w(1.0)
                .h_full()
                .fill(theme.p.sidebar_border.color()),
        )
}

impl AppState {
    fn drag_edge(&mut self, drag: &Drag, tx: &mut Tx) {
        let start = self.ui().panels.width(Panel::Sidebar);
        let limits = Panel::Sidebar.limits();
        let width = limits.dragged(start, f64::from(drag.dx), f64::INFINITY);
        if drag.phase == rune::Phase::Up {
            self.sidebar.width = None;
            if !drag.escaped {
                self.apply(UiCommand::Width(Panel::Sidebar, width), tx);
            }
        } else {
            self.sidebar.width = Some(width);
        }
    }

    /// A dragged row was let go.
    fn dropped(&mut self, target: Target, moving: Moving, tx: &mut Tx) {
        self.sidebar.target = None;
        if let Some(command) = target.drop(moving) {
            self.apply(command, tx);
        }
    }

    /// Edits a board's name in its row.
    pub fn rename_board(&mut self, board: BoardId, tx: &mut Tx) {
        let name = self
            .view()
            .and_then(|view| Some(view.board(board)?.name.clone()));
        if let Some(name) = name {
            self.sidebar.renaming = Some(board);
            self.sidebar.name.begin(&name, tx);
        }
    }

    fn fold(&mut self, change: impl FnOnce(&mut Collapsed), tx: &mut Tx) {
        let mut collapsed = self.ui().collapsed;
        change(&mut collapsed);
        self.apply(UiCommand::Collapsed(collapsed), tx);
    }
}

/// The boards, and what the sidebar lists of them.
type Boards<'a> = (&'a View, &'a Made<Listing>);

fn rows(app: &AppState, (view, listing): Boards<'_>, theme: &Theme) -> Vec<El> {
    let list = &listing.boards;
    let preset = |id: &BoardId| view.board(*id)?.review.as_ref()?.preset;
    let board = |id: &BoardId, section| boards::row_of(app, (view, listing), theme, *id, section);
    let spaced = |el: El| el.mt(8.0);

    let mut rows = vec![bridge(app, theme)];
    rows.push(header(app, theme, "Boards", None).mt(4.0));
    let (personal, linked) = (list.personal.iter(), list.linked.iter());
    rows.extend(
        personal
            .clone()
            .filter(|id| preset(id).is_none())
            .map(|id| board(id, None)),
    );
    if linked.clone().any(|id| preset(id).is_none()) {
        rows.push(spaced(title(theme, "Linear")));
        rows.extend(
            linked
                .clone()
                .filter(|id| preset(id).is_none())
                .map(|id| board(id, None)),
        );
    }

    rows.push(spaced(title(theme, "PR Review")));
    let reviews: Vec<_> = personal
        .chain(linked)
        .filter(|id| preset(id).is_some())
        .collect();
    rows.extend(reviews.iter().map(|id| board(id, None)));
    let missing = [ReviewPreset::NeedsReview, ReviewPreset::Mine]
        .into_iter()
        .filter(|wanted| !reviews.iter().any(|id| preset(id) == Some(*wanted)));
    rows.extend(missing.map(|preset| add_review(theme, preset)));

    for (id, ids) in &list.sections {
        let Some(section) = view.section(*id) else {
            continue;
        };
        rows.push(spaced(menus::section(
            header(app, theme, &section.name, Some(*id)),
            *id,
            &section.name,
        )));
        rows.extend(ids.iter().map(|board_id| board(board_id, Some(*id))));
    }
    rows.extend(agents::rows(app, (view, listing), theme));
    rows
}

fn title(theme: &Theme, name: &str) -> El {
    row()
        .key(format!("title-{name}"))
        .role("heading")
        .label(name)
        .w_full()
        .px(8.0)
        .py(3.0)
        .radius(radius::MD)
        .child(
            theme
                .strong(name, TypeRole::Meta, theme.p.sidebar_muted)
                .truncate()
                .a11y_hidden(),
        )
}

/// A section's title, which takes dropped boards, and dropped sections when it is one of the user's.
fn header(app: &AppState, theme: &Theme, name: &str, section: Option<SectionId>) -> El {
    let target = Target::Section(section);
    let title = title(theme, name).key(match section {
        Some(id) => format!("section-{id}"),
        None => "section-none".to_owned(),
    });
    let title = drop_target(title, target);
    if app.sidebar.target == Some(target) {
        title
            .fill(theme.p.selection_fill.color())
            .border(1.0, theme.p.selection_border.color())
    } else {
        title
    }
}

fn drop_target(el: El, target: Target) -> El {
    el.accepts_payload(move |_: &AppState, payload| {
        payload
            .downcast_ref::<Moving>()
            .is_some_and(|moving| target.drop(*moving).is_some())
    })
    .on_payload_hover(move |app: &mut AppState, hover, _| {
        if hover.over() {
            app.sidebar.target = Some(target);
        } else if app.sidebar.target == Some(target) {
            app.sidebar.target = None;
        }
    })
    .on_payload_drop_as(move |app: &mut AppState, moving: &Moving, _, tx| {
        app.dropped(target, *moving, tx);
    })
}

/// What follows the pointer while a row is dragged.
fn chip(app: &AppState, name: &str) -> El {
    let theme = app.theme();
    row()
        .px(10.0)
        .py(5.0)
        .radius(radius::MD)
        .fill(theme.p.card.color())
        .border(1.0, theme.p.hairline_strong.color())
        .child(theme.text(name, TypeRole::Body, theme.p.text))
}

/// A row that is pressed: the look all of them share.
fn pressable(theme: &Theme, is_selected: bool) -> El {
    let p = &theme.p;
    let row = ring(theme, row())
        .w_full()
        .center_y()
        .gap(7.0)
        .px(8.0)
        .radius(radius::MD)
        .focusable(true)
        .press_on_return()
        .role("button");
    if is_selected {
        row.fill(p.selection_fill.color())
            .border(1.0, p.selection_border.color())
            .current(Current::Page)
    } else {
        row.hover_fill(p.sidebar_row_hover.color())
    }
}

fn bridge(app: &AppState, theme: &Theme) -> El {
    let p = &theme.p;
    let count = app.on_the_bridge().map_or(0, |items| items.len());
    let is_selected = app.over == Over::Bridge;
    let (label, help) = if count > 0 {
        (
            format!("The Bridge, {count} waiting"),
            format!("{count} waiting for you across every board (⇧⌘B)"),
        )
    } else {
        (
            "The Bridge".to_owned(),
            "Everything waiting for you, from every board (⇧⌘B)".to_owned(),
        )
    };
    let color = if is_selected {
        p.sidebar_text
    } else {
        p.sidebar_muted
    };
    let weight = if is_selected {
        SEMIBOLD
    } else {
        clawban_kit::tokens::REGULAR
    };
    let badge = (count > 0).then(|| {
        let ink = p.amber.contrasting_foreground();
        let style = theme.t.font_weight(TypeRole::Micro, BOLD);
        el().px(6.0)
            .py(1.5)
            .radius(radius::SM)
            .fill(p.amber.color())
            .child(theme.styled(count.to_string(), style, ink))
    });
    pressable(theme, is_selected)
        .key("bridge")
        .label(label)
        .help(help)
        .py(6.0)
        .on_press(|app: &mut AppState, tx: &mut Tx| {
            app.over = Over::Bridge;
            app.settle(tx);
        })
        .child(
            el().w(16.0)
                .center()
                .child(icon(&icons::SAILBOAT, theme.t.scaled(14.0)).color(color.color())),
        )
        .child(theme.styled(
            "The Bridge",
            theme.t.font_weight(TypeRole::Body, weight),
            p.sidebar_text,
        ))
        .child(el().grow(1.0))
        .children(badge)
}

fn add_review(theme: &Theme, preset: ReviewPreset) -> El {
    let (label, help) = match preset {
        ReviewPreset::NeedsReview => (
            "Create a PR review board",
            "A board of the PRs people asked you to review",
        ),
        ReviewPreset::Mine => (
            "Create My PRs board",
            "A board of your own open PRs: CI, reviewers, comments",
        ),
    };
    let muted = theme.p.sidebar_muted;
    pressable(theme, false)
        .key(label)
        .label(label)
        .help(help)
        .gap(6.0)
        .px(10.0)
        .py(5.0)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.run(Command::AddReviewBoard(preset), tx);
        })
        .child(icon(&icons::PLUS, theme.t.icon_size(TypeRole::Meta)).color(muted.color()))
        .child(theme.text(label, TypeRole::Meta, muted))
}

/// The title of a part that folds up.
fn fold(theme: &Theme, name: &str, count: usize, is_folded: bool, help: &str) -> El {
    let muted = theme.p.sidebar_muted;
    let arrow = if is_folded {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let verb = if is_folded { "show" } else { "hide" };
    pressable(theme, false)
        .key(format!("fold-{name}"))
        .label(format!("{name}, {count}"))
        .help(format!("{help} Click to {verb} them."))
        .expanded(!is_folded)
        .gap(5.0)
        .py(5.0)
        .child(icon(arrow, theme.t.icon_size(TypeRole::Micro)).color(muted.color()))
        .child(theme.strong(name, TypeRole::Meta, muted))
        .child(el().grow(1.0))
        .child(theme.text(count.to_string(), TypeRole::Mono, muted))
}

fn completed(app: &AppState, boards: Boards<'_>, theme: &Theme) -> Vec<El> {
    let ids = &boards.1.boards.completed;
    if ids.is_empty() {
        return Vec::new();
    }
    let is_folded = app.ui().collapsed.completed_boards;
    let title = fold(
        theme,
        "Completed",
        ids.len(),
        is_folded,
        "Boards you completed. Right-click one to reopen it.",
    )
    .on_press(|app: &mut AppState, tx: &mut Tx| {
        app.fold(|c| c.completed_boards = !c.completed_boards, tx);
    });
    let shown = if is_folded { &[][..] } else { &ids[..] };
    let rows = shown
        .iter()
        .map(|id| boards::row_of(app, boards, theme, *id, None));
    std::iter::once(title).chain(rows).collect()
}

/// Below the rows that scroll: completed boards, then projects that have no board yet.
fn pinned(app: &AppState, boards: Boards<'_>, theme: &Theme) -> Option<El> {
    let mut rows = completed(app, boards, theme);
    rows.extend(suggested::rows(app, theme));
    if rows.is_empty() {
        return None;
    }
    Some(
        col()
            .w_full()
            .shrink_by(0.0)
            .child(el().w_full().h(1.0).fill(theme.p.sidebar_border.color()))
            .child(
                col()
                    .key("pinned")
                    .w_full()
                    .max_h(PINNED_HEIGHT)
                    .scroll(ScrollSpec::default())
                    .child(col().w_full().gap(2.0).px(8.0).py(4.0).children(rows)),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARDS: [BoardId; 2] = [BoardId::from_bytes([1; 16]), BoardId::from_bytes([2; 16])];
    const SECTIONS: [SectionId; 2] = [
        SectionId::from_bytes([3; 16]),
        SectionId::from_bytes([4; 16]),
    ];

    #[test]
    fn a_board_goes_before_another_or_to_the_end_of_a_section() {
        let [a, b] = BOARDS;
        let section = Some(SECTIONS[0]);
        let place = |before| {
            Some(SectionCommand::PlaceBoard {
                board: a,
                section,
                before,
            })
        };
        assert_eq!(
            Target::Board(b, section).drop(Moving::Board(a)),
            place(Some(b))
        );
        assert_eq!(Target::Section(section).drop(Moving::Board(a)), place(None));
        assert_eq!(Target::Board(a, section).drop(Moving::Board(a)), None);
    }

    #[test]
    fn a_section_goes_only_before_another_section() {
        let [a, b] = SECTIONS;
        let moved = Target::Section(Some(b)).drop(Moving::Section(a));
        let expected = SectionCommand::Move {
            section: a,
            before: Some(b),
        };
        assert_eq!(moved, Some(expected));
        for target in [
            Target::Section(None),
            Target::Section(Some(a)),
            Target::Board(BOARDS[0], None),
        ] {
            assert_eq!(target.drop(Moving::Section(a)), None);
        }
    }
}
