//! The two pages of the Inbox tab: what waits on the user, and the message board.

use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::rule;
use rune::{Color, El, Tx, col, row};

use super::page::Shown;
use crate::shell::state::AppState;
use crate::shell::views::ring;

pub fn view(theme: &Theme, shown: &Shown<'_>, shows_posts: bool) -> El {
    let needs = shown
        .items
        .open
        .iter()
        .filter(|item| item.kind.needs_user());
    let needs = needs.filter(|item| !item.is_held()).count() + shown.waiting.len();
    let posts = shown.board.crew_messages.len();
    let pages = [
        (
            "Needs you",
            "Decisions, actions and agents waiting on you",
            needs,
            false,
        ),
        (
            "Message board",
            "What the mission mates and the board's captain tell each other",
            posts,
            true,
        ),
    ];
    let pages = pages.map(|(title, help, count, is_posts)| {
        page(
            theme,
            (title, help),
            count,
            is_posts,
            is_posts == shows_posts,
        )
    });
    let strip = row()
        .role("tablist")
        .label("Inbox pages")
        .w_full()
        .gap(4.0)
        .px(10.0)
        .py(6.0)
        .children(pages);
    col()
        .w_full()
        .shrink_by(0.0)
        .child(strip)
        .child(rule(theme))
}

fn page(
    theme: &Theme,
    (title, help): (&'static str, &'static str),
    count: usize,
    is_posts: bool,
    is_on: bool,
) -> El {
    let p = &theme.p;
    let weight = if is_on { SEMIBOLD } else { MEDIUM };
    let style = theme.t.font_weight(TypeRole::Meta, weight);
    let ink = if is_on { p.text } else { p.text_dim };
    let (fill, border) = if is_on {
        (p.selection_fill.color(), p.selection_border.color())
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT)
    };
    let badge = (count > 0).then(|| theme.text(count.to_string(), TypeRole::Mono, p.text_faint));
    ring(theme, row())
        .key(if is_posts {
            "inbox-posts"
        } else {
            "inbox-needs"
        })
        .role("tab")
        .label(format!("{title}, {count}"))
        .help(help)
        .a11y_selected(is_on)
        .center_y()
        .gap(5.0)
        .px(10.0)
        .py(4.0)
        .radius(radius::MD)
        .fill(fill)
        .border(1.0, border)
        .child(theme.styled(title, style, ink))
        .children(badge)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| app.inbox_mut().shows_posts = is_posts)
}
