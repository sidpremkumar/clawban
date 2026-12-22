//! What a screen shows when it has nothing, is loading, couldn't, or only pretended to.

use clawban_kit::theme::Theme;
use clawban_kit::tokens::radius;
use clawban_kit::ui::{Button, DryRunNotice, EmptyState, ErrorState, LoadingState, icons};
use rune::{El, col, el, row};

use super::group;
use crate::pane::Workbench;

pub fn view(theme: &Theme) -> El {
    let noop = |_: &mut Workbench, _: &mut rune::Tx| {};
    let room = |inside: El| {
        el().w(theme.t.scaled(320.0))
            .h(theme.t.scaled(200.0))
            .radius(radius::LG)
            .border(1.0, theme.p.hairline.color())
            .child(inside)
    };
    let empty = EmptyState::new(&icons::BOARD, "No boards yet")
        .body("A board holds the cards your agents work on.")
        .action(Button::primary("New board").on_press(noop))
        .action(Button::secondary("Import from Linear").on_press(noop))
        .build(theme);
    let error = ErrorState::new("Couldn't load the pull requests")
        .reason("GitHub answered 502 Bad Gateway.")
        .retry(
            Button::secondary("Try again")
                .leading(&icons::ARROW_CLOCKWISE)
                .on_press(noop),
        )
        .build(theme);
    let spinner = LoadingState::Spinner("Loading threads…".into()).build(theme);
    let skeleton = LoadingState::Skeleton {
        label: "Loading cards".into(),
        rows: 3,
        row_height: 56.0,
        width: 272.0,
    }
    .build(theme);
    let dry = DryRunNotice::new("Merge pull request #12 in acme/shop");
    col()
        .w_full()
        .gap(18.0)
        .padding(20.0)
        .child(group(theme, "Empty, and error", [room(empty), room(error)]))
        .child(group(
            theme,
            "Loading",
            [room(spinner), row().w(272.0).child(skeleton)],
        ))
        .child(group(theme, "Dry run", [dry.badge(theme)]))
}
