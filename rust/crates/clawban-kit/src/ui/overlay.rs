//! Things that float over others or choose between them: popovers, the long tooltip, segmented controls.

use rune::{El, Tx, col, el, row};
use rune_kit::{Placement, Popover, SegmentedControl, SegmentedLook, SegmentedMetrics};

use crate::theme::{CLEAR, Theme, ThemeColor};
use crate::tokens::{TypeRole, radius, space};

/// What opens a [`popover`].
pub struct PopoverTrigger<'a> {
    pub key: &'a str,
    /// What a screen reader calls the panel.
    pub label: &'a str,
    pub open: bool,
    pub button: El,
}

/// Shows `content` under its trigger while it is open. Escape or a press outside closes it, and the focus goes back to the
/// trigger. The panel goes into `layer`, which the screen puts last at its root, so nothing clips it.
pub fn popover<S: 'static>(
    theme: &Theme,
    trigger: PopoverTrigger<'_>,
    content: impl FnOnce() -> El,
    on_close: impl Fn(&mut S, &mut Tx) + 'static,
    layer: &mut Vec<El>,
) -> El {
    let mut popover = Popover::new(trigger.key)
        .label(trigger.label)
        .trigger(trigger.button)
        .open(trigger.open)
        .padding(0.0)
        .placement(Placement::BottomStart)
        // The content says how wide it is, and Rune's own limit is 320 points.
        .max_width(theme.t.scaled(480.0))
        .surface_fill(theme.p.column.color())
        .on_close_tx(on_close);
    if trigger.open {
        popover = popover.child(content());
    }
    popover.build(&theme.kit, layer)
}

/// What a long tooltip says: a heading and the reason under it. Short ones are `El::help`.
pub fn help_card(theme: &Theme, title: &str, body: &str) -> El {
    let p = &theme.p;
    col()
        .role("tooltip")
        .max_w(280.0)
        .gap(space::XS)
        .px(10.0)
        .py(8.0)
        .radius(radius::MD)
        .fill(p.card.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(4.0, 12.0, p.shadow(0.35))
        .child(theme.strong(title, TypeRole::Meta, p.text).max_w(260.0))
        .children((!body.is_empty()).then(|| {
            theme
                .text(body, TypeRole::Meta, p.text_dim)
                .wrap()
                .max_w(260.0)
        }))
}

/// One of a few choices. The arrow keys move between them. On an iPhone it is drawn as tall as on a Mac, in the middle
/// of segments that are as tall and wide as a finger needs.
pub fn segmented<S: 'static>(
    theme: &Theme,
    label: &str,
    choices: &[&str],
    selected: usize,
    on_pick: impl Fn(&mut S, usize, &mut Tx) + Clone + 'static,
) -> El {
    let p = &theme.p;
    let ink = |alpha| p.ink().with_alpha(alpha).color();
    let look = SegmentedLook {
        track_fill: ink(0.05),
        track_border_color: p.hairline.color(),
        track_border_width: 1.0,
        indicator_fill: p
            .card_hover
            .blended(ThemeColor::WHITE, if p.dark { 0.08 } else { 1.0 })
            .color(),
        indicator_border_color: p.hairline_strong.color(),
        indicator_border_width: 1.0,
        active_ink: p.text.color(),
        inactive_ink: p.text_dim.color(),
        flat: true,
    };
    let control = SegmentedControl::new(choices, Some(selected))
        .label(label)
        .key(format!("segmented-{label}"))
        .fit()
        .on_pick(on_pick);
    let side = theme.t.touch_target();
    if side <= 0.0 {
        return control.look(look).build(&theme.kit);
    }

    // The control itself draws only its labels. Its track and its pill lie behind it, in columns as wide as its own.
    let drawn = SegmentedMetrics::kit(&theme.kit);
    let mut kit = theme.kit.clone();
    kit.metrics.segmented = Some(SegmentedMetrics {
        height: side,
        ..drawn
    });
    let labels_only = SegmentedLook {
        track_fill: CLEAR,
        track_border_width: 0.0,
        indicator_fill: CLEAR,
        indicator_border_width: 0.0,
        ..look
    };
    let pill = (selected < choices.len()).then(|| {
        el().key("pill")
            .h(drawn.height)
            .radius(drawn.radius)
            .fill(look.indicator_fill)
            .border(look.indicator_border_width, look.indicator_border_color)
            .token_motion(theme.kit.motion.control)
            .grid_cell(selected)
    });
    let track = row()
        .w_full()
        .h(drawn.height)
        .equal_columns(choices.len().max(1))
        .radius(drawn.radius)
        .fill(look.track_fill)
        .border(look.track_border_width, look.track_border_color)
        .children(pill);
    let behind = row()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center_y()
        .a11y_hidden()
        .child(track);
    let control = control
        .look(labels_only)
        .build(&kit)
        .grow(1.0)
        .min_w(side * choices.len() as f32);
    row().child(behind).child(control)
}
