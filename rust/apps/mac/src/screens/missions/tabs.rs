//! The tabs over the captain's chat: the board's own, and one for each mission under way.

use clawban_domain::board::Board;
use clawban_domain::ids::{BoardId, MissionId};
use clawban_domain::mission::Mission;
use clawban_domain::mission::model::Progress;
use clawban_engine::query::View;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{counted, rule, status_dot};
use rune::{Color, El, Key, KeyEvent, Tx, col, el, row};

use crate::screens::captain::subject;
use crate::shell::state::AppState;
use crate::shell::views::ring;

struct Tab<'a> {
    title: &'a str,
    mission: Option<MissionId>,
    dot: Option<ThemeColor>,
    /// "2/4", or "asks".
    badge: Option<String>,
    is_on: bool,
}

/// What stands beside a mission's name: that it asks, else how far it is.
fn badge(asks: bool, progress: Progress) -> Option<String> {
    if asks {
        Some("asks".to_owned())
    } else {
        (progress.total > 0).then(|| format!("{}/{}", progress.done, progress.total))
    }
}

/// `None` on a board without a mission under way: its one chat needs no tab.
pub fn view(
    app: &AppState,
    theme: &Theme,
    (view, board): (&View, &Board),
    on: Option<&Mission>,
) -> Option<El> {
    let missions = view.missions_on(board.id).iter();
    let missions: Vec<_> = missions.filter(|m| m.phase.is_started()).collect();
    let posts = board.crew_messages.len();
    if missions.is_empty() && posts == 0 {
        return None;
    }
    let is_crew = subject::panel(app, board.id).crew_open;
    let p = &theme.p;
    let on = on.map(|mission| mission.id);
    let first = Tab {
        title: "Board",
        mission: None,
        dot: None,
        badge: None,
        is_on: on.is_none() && !is_crew,
    };
    let missions = missions.into_iter().map(|mission| {
        let asks = !mission.questions.is_empty();
        let state = view.mission_state(mission.id, app.seen());
        let progress = state.map(|state| state.progress).unwrap_or_default();
        Tab {
            title: &mission.title,
            mission: Some(mission.id),
            dot: Some(if asks { p.amber } else { p.green }),
            badge: badge(asks, progress),
            is_on: on == Some(mission.id) && !is_crew,
        }
    });
    let tabs = std::iter::once(first).chain(missions);
    let strip = row()
        .key("mission-tabs")
        .role("tablist")
        .label("Missions")
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .px(12.0)
        .py(6.0)
        .scroll_x()
        .children(tabs.map(|tab| chip(theme, board.id, tab)));
    let hairline = el().w(1.0).h(16.0).shrink_by(0.0).fill(p.hairline.color());
    let strip = row()
        .w_full()
        .center_y()
        .child(strip)
        .child(hairline)
        .child(crew_chip(theme, board.id, posts, is_crew));
    Some(col().w_full().child(strip).child(rule(theme)))
}

fn chip(theme: &Theme, board: BoardId, tab: Tab<'_>) -> El {
    let p = &theme.p;
    let weight = if tab.is_on { SEMIBOLD } else { MEDIUM };
    let style = theme.t.font_weight(TypeRole::Meta, weight);
    let ink = if tab.is_on { p.text } else { p.text_dim };
    let (fill, border) = if tab.is_on {
        (p.selection_fill.color(), p.selection_border.color())
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT)
    };
    let asks = tab.badge.as_deref() == Some("asks");
    let spoken = match &tab.badge {
        Some(_) if asks => format!("{}, asks you", tab.title),
        Some(done) => format!("{}, cards done: {done}", tab.title),
        None => tab.title.to_owned(),
    };
    let badge = tab.badge.map(|badge| {
        let ink = if asks { p.amber_text } else { p.text_dim };
        theme.text(badge, TypeRole::Micro, ink)
    });
    let id = tab.mission;
    let key = id.map_or_else(|| "tab-board".to_owned(), |id| format!("tab-{id}"));
    let chip = ring(theme, row())
        .key(key.clone())
        .role("tab")
        .label(spoken)
        .a11y_selected(tab.is_on)
        .shrink_by(0.0)
        .center_y()
        .gap(5.0)
        .px(9.0)
        .py(4.0)
        .radius(radius::MD)
        .fill(fill)
        .border(1.0, border)
        .children(tab.dot.map(|color| status_dot(color, 6.0)))
        .child(theme.styled(tab.title, style, ink).max_lines(1))
        .children(badge)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| match id {
            Some(id) if tx.mods().cmd => app.mention_mission(id, tx),
            _ => app.switch_mission(board, id, tx),
        });
    let Some(id) = id else { return chip };
    chip.help("⌘-click to mention this mission in the chat")
        .on_secondary_press(move |app: &mut AppState, press, tx| app.mission_menu(id, press, tx))
        .on_key(move |app: &mut AppState, ev: &KeyEvent, tx| {
            let is_menu =
                ev.key == Key::ContextMenu || (ev.key == Key::Function(10) && ev.mods.shift);
            if is_menu {
                app.mission_menu(id, key.as_str(), tx);
            }
            is_menu
        })
}

/// The way to the message board, after the tabs.
fn crew_chip(theme: &Theme, board: BoardId, posts: usize, is_on: bool) -> El {
    let p = &theme.p;
    let weight = if is_on { SEMIBOLD } else { MEDIUM };
    let style = theme.t.font_weight(TypeRole::Meta, weight);
    let ink = if is_on { p.text } else { p.text_dim };
    let (fill, border) = if is_on {
        (p.selection_fill.color(), p.selection_border.color())
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT)
    };
    let count = (posts > 0).then(|| theme.text(posts.to_string(), TypeRole::Micro, p.text_faint));
    let chip = ring(theme, row())
        .key("tab-crew")
        .role("button")
        .label(format!("Crew, {}", counted(posts, "message")))
        .a11y_selected(is_on)
        .help(
            "The message board: what the mission mates and the board's captain tell each other. You can write to any of \
             them.",
        )
        .shrink_by(0.0)
        .center_y()
        .gap(4.0)
        .px(8.0)
        .py(4.0)
        .radius(radius::MD)
        .fill(fill)
        .border(1.0, border)
        .child(glyph(theme, &icons::BUBBLE, TypeRole::Micro, ink))
        .child(theme.styled("Crew", style, ink))
        .children(count)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.show_message_board(board, tx));
    row().px(8.0).shrink_by(0.0).child(chip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_says_that_it_asks_before_how_far_it_is() {
        let progress = Progress { done: 2, total: 4 };
        assert_eq!(badge(true, progress).as_deref(), Some("asks"));
        assert_eq!(badge(false, progress).as_deref(), Some("2/4"));
        assert_eq!(badge(false, Progress::default()), None);
    }
}
