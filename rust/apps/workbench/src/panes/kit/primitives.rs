//! Buttons, badges, fields, overlays, sheets, toasts and effects.

use clawban_kit::effects::{
    COMET, done_spark, loading_bar, pulse_dot, running_border, shimmer, spinner,
};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{Platform, TypeRole, radius};
use clawban_kit::ui::{
    BoardIcon, Button, Chip, ColorChoice, ColorPickerState, DryRunNotice, Field, InlineName, Pill,
    PopoverTrigger, SheetChrome, Toast, ToastAction, ToastCenter, ToastTone, board_icon, help_card,
    icons, inline_name, mono_badge, panel_row, panel_section, popover, segmented,
    status_color_picker, status_dot, toasts, workspace_header,
};
use rune::{El, TextEdit, col, el, icon, row};

use super::{gallery, group};
use crate::pane::Workbench;

/// The primitives page's state.
pub struct Primitives {
    name: TextEdit,
    search: TextEdit,
    board: String,
    pub renaming: InlineName,
    pub color_open: bool,
    color: ColorPickerState,
    custom: Option<ThemeColor>,
    view: usize,
    pub toasts: ToastCenter,
    sparks: u32,
}

impl Default for Primitives {
    fn default() -> Self {
        let mut toasts = ToastCenter::default();
        toasts.show(
            Toast::new(ToastTone::Success, "Merged pull request #12")
                .detail("The card moved to Done.")
                .stays(),
            0.0,
        );
        toasts.show(
            Toast::new(ToastTone::Error, "Couldn't reach GitHub")
                .detail("The request timed out after 30 seconds.")
                .action(ToastAction::new("retry", "Try again").icon(&icons::ARROW_CLOCKWISE))
                .stays(),
            0.0,
        );
        toasts.show(
            DryRunNotice::new("Merge pull request #12 in acme/shop")
                .toast()
                .stays(),
            0.0,
        );
        Self {
            name: TextEdit::new("Payments rework"),
            search: TextEdit::default(),
            board: "Checkout".into(),
            renaming: InlineName::Idle,
            color_open: false,
            color: ColorPickerState::new(YELLOW),
            custom: Some(YELLOW),
            view: 0,
            toasts,
            sparks: 0,
        }
    }
}

const YELLOW: ThemeColor = ThemeColor::rgb(242.0 / 255.0, 201.0 / 255.0, 76.0 / 255.0);
const SLATE: ThemeColor = ThemeColor::rgb(149.0 / 255.0, 162.0 / 255.0, 179.0 / 255.0);

fn primitives(w: &mut Workbench) -> &mut Primitives {
    &mut gallery(w).primitives
}

pub fn view(theme: &Theme, state: &Primitives, layer: &mut Vec<El>) -> El {
    let phone = theme.t.platform == Platform::IPhone;
    let left = [
        type_scale(theme),
        buttons(theme),
        badges(theme),
        fields(theme, state),
        overlays(theme, state, layer),
        effects(theme, state),
        symbols(theme, phone),
    ];
    let left = left
        .into_iter()
        .chain(phone.then(|| for_a_finger(theme, state)));
    let right = [
        toasts(
            theme,
            &state.toasts,
            |w| &mut primitives(w).toasts,
            |w: &mut Workbench, id, _, tx| {
                let now = tx.clock();
                primitives(w).toasts.finish_action(id, true, now);
            },
        ),
        sheet(theme),
        panel(theme),
    ];
    row()
        .w_full()
        .items_start()
        .gap(24.0)
        .padding(20.0)
        .child(col().grow(1.0).shrink().min_w(0.0).gap(18.0).children(left))
        .child(
            col()
                .w(theme.t.scaled(340.0))
                .shrink_by(0.0)
                .gap(18.0)
                .children(right),
        )
}

fn type_scale(theme: &Theme) -> El {
    let p = &theme.p;
    group(
        theme,
        "Type",
        [
            theme.text("Title", TypeRole::Title, p.text),
            theme.text("Body text", TypeRole::Body, p.text),
            theme.text("Meta label", TypeRole::Meta, p.text_dim),
            theme.text("CLW-1042 12:08", TypeRole::Mono, p.text_dim),
            theme.text("Micro", TypeRole::Micro, p.text_faint),
        ],
    )
}

fn buttons(theme: &Theme) -> El {
    let p = &theme.p;
    let noop = |_: &mut Workbench, _: &mut rune::Tx| {};
    group(
        theme,
        "Buttons",
        [
            Button::primary("Merge"),
            Button::primary("Answer").tint(p.amber),
            Button::primary("Merging").busy(true),
            Button::secondary("Open").leading(&icons::ARROW_UP_RIGHT),
            Button::secondary("Delete").tint(p.red_text),
            Button::secondary("Filter").selected(true),
            Button::secondary("Unavailable").disabled(true),
            Button::icon(&icons::PLUS, "Add a card"),
            Button::icon(&icons::SEARCH, "Search").selected(true),
            Button::icon(&icons::TRASH, "Delete").tint(p.red_text),
        ]
        .map(|button| button.on_press(noop).build(theme)),
    )
}

fn badges(theme: &Theme) -> El {
    let p = &theme.p;
    let pill = |text: &str, tint, icon| {
        Pill {
            text: text.into(),
            tint,
            icon,
            help: String::new(),
        }
        .build(theme)
    };
    group(
        theme,
        "Badges",
        [
            status_dot(p.blue, 7.0),
            status_dot(p.green, 7.0),
            mono_badge(theme, "#1042", None),
            mono_badge(theme, "+120 −8", Some(p.green)),
            Chip::new("Bug").tint(p.red_text).build(theme),
            Chip::new("Design").build(theme),
            Chip::new("CLW-12").mono().build(theme),
            Chip::new("Tomorrow")
                .icon(&icons::CALENDAR)
                .tint(p.amber_text)
                .build(theme),
            pill("Working", p.blue, None),
            pill(
                "Needs input",
                p.amber_text,
                Some(&icons::BUBBLE_QUESTION_FILL),
            ),
            pill("Merged", p.purple, Some(&icons::MERGE)),
        ],
    )
}

fn fields(theme: &Theme, state: &Primitives) -> El {
    let p = &theme.p;
    let boxed = |field: El| el().w(theme.t.scaled(180.0)).child(field);
    let name = boxed(
        Field::new("Name", &state.name)
            .on_edit(|w: &mut Workbench| &mut primitives(w).name)
            .build(theme),
    );
    let search = boxed(
        Field::new("Search", &state.search)
            .placeholder("Search cards")
            .on_edit(|w: &mut Workbench| &mut primitives(w).search)
            .build(theme),
    );
    let title = {
        let title = theme.strong(&*state.board, TypeRole::Body, p.text);
        let rename = Button::icon(&icons::PENCIL, "Rename the board")
            .key("rename")
            .on_press(|w: &mut Workbench, tx| {
                let state = primitives(w);
                state.renaming.begin(&state.board, tx);
            })
            .build(theme);
        row().center_y().gap(4.0).child(title).child(rename)
    };
    let board = boxed(inline_name(
        theme,
        &state.renaming,
        "Board name",
        1,
        || title,
        |w: &mut Workbench| &mut primitives(w).renaming,
        |w, name, _| primitives(w).board = name,
    ));
    group(theme, "Fields", [name, search, board])
}

fn overlays(theme: &Theme, state: &Primitives, layer: &mut Vec<El>) -> El {
    let color = state.custom.unwrap_or(SLATE);
    let trigger = Button::secondary("In progress")
        .key("column-color")
        .leading(&icons::PALETTE)
        .on_press(|w: &mut Workbench, _| {
            let state = primitives(w);
            state.color_open = !state.color_open;
        })
        .build(theme);
    let picker = popover(
        theme,
        PopoverTrigger {
            key: "status-color",
            label: "Status color",
            open: state.color_open,
            button: trigger,
        },
        || {
            let choice = ColorChoice {
                title: "In progress",
                subtitle: Some("Custom (Linear: #95A2B3)"),
                color,
                custom: state.custom,
                fallback: SLATE,
                reset_label: "Reset to Linear color",
            };
            status_color_picker(
                theme,
                &state.color,
                &choice,
                |w: &mut Workbench| &mut primitives(w).color,
                |w, picked, _| primitives(w).custom = picked,
            )
        },
        |w: &mut Workbench, _| primitives(w).color_open = false,
        layer,
    );
    group(
        theme,
        "Choices and overlays",
        [
            segmented(
                theme,
                "View",
                &["Board", "List", "Bridge"],
                state.view,
                |w: &mut Workbench, i, _| {
                    primitives(w).view = i;
                },
            ),
            picker,
            help_card(
                theme,
                "Merge is blocked",
                "Two checks are still running. It merges by itself once they pass.",
            ),
        ],
    )
}

fn effects(theme: &Theme, state: &Primitives) -> El {
    let p = &theme.p;
    let size = [150.0, 44.0];
    let card = |text: &str| {
        el().w(size[0])
            .h(size[1])
            .center()
            .radius(radius::LG)
            .fill(p.card.color())
            .child(theme.text(text, TypeRole::Meta, p.text_dim))
    };
    let spark = done_spark(theme, status_dot(p.green, 7.0), state.sparks);
    group(
        theme,
        "Effects",
        [
            spinner(p.blue.color(), 14.0, 1.8),
            pulse_dot(p.amber, 7.0),
            running_border(
                p.working(),
                radius::LG,
                size.map(|side| side + 2.0 * COMET),
                card("An agent works"),
            ),
            shimmer(theme, 150.0, radius::LG, card("Starting")),
            col()
                .gap(6.0)
                .child(loading_bar(p.blue, 120.0))
                .child(theme.text("Syncing", TypeRole::Micro, p.text_faint)),
            el().size(20.0, 20.0).center().child(spark),
            Button::secondary("Finish a card")
                .on_press(|w: &mut Workbench, _| primitives(w).sparks += 1)
                .build(theme),
        ],
    )
}

/// The icons only the iPhone app shows. The Mac page leaves them out, so it looks as it always has.
const PHONE_ICONS: [&str; 2] = [icons::MISSION.name, icons::SHARE.name];

fn symbols(theme: &Theme, phone: bool) -> El {
    let boards = [
        BoardIcon::Symbol("sailboat"),
        BoardIcon::Symbol("no.such.symbol"),
    ]
    .map(|each| board_icon(theme, each, 20.0, theme.p.accent));
    let all = icons::ALL
        .iter()
        .filter(|each| phone || !PHONE_ICONS.contains(&each.name))
        .map(|each| icon(*each, 16.0).color(theme.p.text_dim.color()));
    group(theme, "Icons", boards.into_iter().chain(all))
}

/// What an iPhone has of its own: its two icons, and a control whose labels are narrower than a finger.
fn for_a_finger(theme: &Theme, state: &Primitives) -> El {
    let noop = |_: &mut Workbench, _: &mut rune::Tx| {};
    let large =
        [&icons::MISSION, &icons::SHARE].map(|each| icon(each, 28.0).color(theme.p.text.color()));
    let buttons = [
        Button::icon(&icons::MISSION, "Mission"),
        Button::icon(&icons::SHARE, "Share"),
        Button::secondary("Mission").leading(&icons::MISSION),
        Button::secondary("Share").leading(&icons::SHARE),
    ]
    .map(|button| button.on_press(noop).build(theme));
    let days = segmented(
        theme,
        "Span",
        &["D", "W", "M"],
        state.view,
        |w: &mut Workbench, i, _| primitives(w).view = i,
    );
    group(
        theme,
        "For a finger",
        large.into_iter().chain(buttons).chain([days]),
    )
}

fn sheet(theme: &Theme) -> El {
    let noop = |_: &mut Workbench, _: &mut rune::Tx| {};
    let words = "Agents stop when they finish the turn they are on.";
    let body = col()
        .w_full()
        .padding(16.0)
        .child(theme.text(words, TypeRole::Body, theme.p.text).wrap());
    let sheet = SheetChrome::new("Pause the board", Button::primary("Pause").on_press(noop))
        .icon(&icons::PAUSE)
        .subtitle("Checkout, 3 agents working")
        .cancel(Button::secondary("Cancel").on_press(noop))
        .build(theme, body);
    el().w_full()
        .h(theme.t.scaled(190.0))
        .radius(radius::LG)
        .clip_rounded(radius::LG)
        .border(1.0, theme.p.hairline_strong.color())
        .child(sheet)
}

fn panel(theme: &Theme) -> El {
    let p = &theme.p;
    let value = |text: &str| theme.text(text, TypeRole::Body, p.text);
    let header = workspace_header(
        theme,
        [theme.strong("Shipping yard", TypeRole::Body, p.text)],
        [mono_badge(theme, "3", None)],
    );
    let section = panel_section(
        theme,
        Some("Details"),
        Some(&icons::SLIDERS),
        [
            panel_row(theme, "Status", value("In progress")),
            panel_row(theme, "Due", value("Friday")),
        ],
    );
    col().w_full().gap(10.0).child(header).child(section)
}
