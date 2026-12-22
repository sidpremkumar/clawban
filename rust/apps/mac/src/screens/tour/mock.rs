//! A drawing of the real window for the tour's scenes, in points of its own: boards in the sidebar, the Captain button at
//! the top right, and the captain's panel sliding in over the board's right edge.

use clawban_kit::board::agent_claw;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{MEDIUM, REGULAR, SEMIBOLD, Tokens};
use clawban_kit::ui::icons;
use rune::{El, col, el, icon, row};

pub const SIZE: [f32; 2] = [560.0, 236.0];
pub const TOOLBAR: f32 = 26.0;
pub const PANEL: f32 = 208.0;
pub const PANEL_X: f32 = SIZE[0] - PANEL;
const SIDEBAR: f32 = 142.0;
const TABS: [&str; 4] = ["Chat", "Minion", "Inbox", "Canvas"];
const BOARDS: [&str; 3] = ["Website redesign", "Mobile app", "Chores"];
pub const CAPTAIN_BUTTON: [f32; 4] = [SIZE[0] - 100.0, 3.0, 92.0, 20.0];
pub const BOARD_ROW: [f32; 4] = [6.0, TOOLBAR + 30.0, SIDEBAR - 12.0, 24.0];
const CARD: [f32; 2] = [88.0, 40.0];

/// Where a tab of the panel is: left, top, width, height.
#[expect(clippy::cast_precision_loss, reason = "there are four")]
pub const fn tab(index: usize) -> [f32; 4] {
    let width = (PANEL - 16.0) / TABS.len() as f32;
    let left = PANEL_X + 8.0 + index as f32 * width;
    [left, TOOLBAR + 8.0, width, 22.0]
}

/// From 0 at `from` to 1 at `to`, easing in and out.
#[expect(clippy::cast_possible_truncation, reason = "between 0 and 1")]
pub fn ramp(t: f64, from: f64, to: f64) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0.0, 1.0);
    (x * x * (3.0 - 2.0 * x)) as f32
}

/// One line of text of the drawing. It keeps its size at every zoom, as the drawing does.
pub fn words(theme: &Theme, text: &str, (size, weight): (f32, f32), ink: ThemeColor) -> El {
    theme
        .styled(text, Tokens::MAC.sized(size, weight), ink)
        .nowrap()
}

pub fn symbol(name: &str, size: f32, ink: ThemeColor) -> El {
    icon(icons::named(name), size)
        .color(ink.color())
        .shrink_by(0.0)
}

fn placed([left, top, width, height]: [f32; 4]) -> El {
    row().absolute(left, top).size(width, height).center_y()
}

/// The words on a card and the strip of colour at its left.
pub fn card_face(theme: &Theme, text: &str, size: f32, tint: ThemeColor) -> [El; 2] {
    let label = words(theme, text, (size, MEDIUM), theme.p.text).absolute(10.0, 20.0 - size * 0.64);
    let strip = el()
        .absolute(2.0, 9.0)
        .size(3.0, 22.0)
        .radius(1.5)
        .fill(tint.color());
    [label, strip]
}

/// A card nobody holds.
pub fn card(
    theme: &Theme,
    text: &str,
    [width, height]: [f32; 2],
    size: f32,
    tint: ThemeColor,
) -> El {
    el().size(width, height)
        .radius(9.0)
        .fill(theme.p.card.color())
        .border(1.0, theme.p.card_border.color())
        .children(card_face(theme, text, size, tint))
}

#[derive(Clone, Copy)]
pub struct MockCard {
    pub column: u8,
    pub row: u8,
    pub text: &'static str,
    pub tint: ThemeColor,
    pub is_working: bool,
    /// How far it has popped up, from 0 to 1.
    pub pop: f32,
}

pub struct Chip {
    pub text: &'static str,
    pub badge: Option<&'static str>,
    pub is_selected: bool,
}

/// A ring that pulses around one thing in the drawing, and words over the window that belong to it.
#[derive(Clone, Copy)]
pub struct Callout {
    pub around: [f32; 4],
    pub text: &'static str,
}

#[derive(Default)]
pub struct Mock {
    pub t: f64,
    /// How far the captain's panel is open, from 0 to 1.
    pub panel: f32,
    pub tab: usize,
    pub chips: Vec<Chip>,
    pub cards: Vec<MockCard>,
    pub callout: Option<Callout>,
    pub body: Vec<El>,
}

impl Mock {
    pub fn build(self, theme: &Theme) -> El {
        let p = &theme.p;
        let (t, callout) = (self.t, self.callout);
        let ring = callout.map(|callout| ring(theme, callout, t));
        let mut inside = vec![
            el().absolute(0.0, 0.0)
                .size(SIZE[0], SIZE[1])
                .fill(p.canvas.color()),
            sidebar(theme),
        ];
        inside.extend(self.board(theme));
        inside.push(self.toolbar(theme));
        inside.extend((self.panel > 0.0).then(|| self.panel(theme)));
        inside.extend(ring);
        let window = el()
            .absolute(0.0, 0.0)
            .size(SIZE[0], SIZE[1])
            .clip_corners([10.0; 4])
            .children(inside);
        let edge = el()
            .absolute(0.0, 0.0)
            .size(SIZE[0], SIZE[1])
            .radius(10.0)
            .border(1.0, p.hairline_strong.color());
        el().size(SIZE[0], SIZE[1])
            .shrink_by(0.0)
            .child(window)
            .child(edge)
            .children(callout.map(|callout| label(theme, callout)))
    }

    fn toolbar(&self, theme: &Theme) -> El {
        let p = &theme.p;
        let bar = el()
            .absolute(SIDEBAR, 0.0)
            .size(SIZE[0] - SIDEBAR, TOOLBAR)
            .fill(p.toolbar.color());
        let lights = [(10.0, p.red), (22.0, p.amber), (34.0, p.green)].map(|(left, color)| {
            el().absolute(left, 9.0)
                .size(7.0, 7.0)
                .radius(3.5)
                .fill(color.faded(0.7))
        });
        let name = words(theme, BOARDS[0], (11.0, SEMIBOLD), p.text).absolute(SIDEBAR + 10.0, 6.0);
        let is_open = self.panel > 0.5;
        let (ink, fill) = if is_open {
            (p.accent, p.accent.faded(0.16))
        } else {
            (p.text_dim, p.card.color())
        };
        let captain = placed(CAPTAIN_BUTTON)
            .justify_center()
            .gap(4.0)
            .radius(6.0)
            .fill(fill)
            .child(symbol("sailboat.fill", 12.0, ink))
            .child(words(theme, "Captain", (11.0, MEDIUM), ink));
        el().absolute(0.0, 0.0)
            .size(SIZE[0], TOOLBAR)
            .child(bar)
            .children(lights)
            .child(name)
            .child(captain)
    }

    fn board(&self, theme: &Theme) -> Vec<El> {
        let p = &theme.p;
        let left = |column: u8| SIDEBAR + 12.0 + f32::from(column) * 96.0;
        let names = [(0, "To do"), (1, "Doing"), (2, "Done")].map(|(column, name)| {
            words(theme, name, (9.0, SEMIBOLD), p.text_faint).absolute(left(column), TOOLBAR + 10.0)
        });
        let cards = self.cards.iter().map(|it| {
            let claw = it.is_working.then(|| {
                let claw = agent_claw(p.accent, 14.0, true);
                claw.absolute(CARD[0] - 20.0, 13.0)
            });
            card(theme, it.text, CARD, 10.5, it.tint)
                .key(format!("card-{}", it.text))
                .absolute(left(it.column), TOOLBAR + 28.0 + f32::from(it.row) * 46.0)
                .scale(0.8 + 0.2 * it.pop)
                .opacity(it.pop)
                .children(claw)
        });
        names.into_iter().chain(cards).collect()
    }

    fn panel(self, theme: &Theme) -> El {
        let p = &theme.p;
        let height = SIZE[1] - TOOLBAR;
        let tabs = TABS.iter().enumerate().map(|(index, name)| {
            let is_on = index == self.tab;
            let (weight, ink) = if is_on {
                (SEMIBOLD, p.text)
            } else {
                (REGULAR, p.text_dim)
            };
            let [_, _, width, height] = tab(index);
            let face = row().size(width, height).center().radius(5.0).child(words(
                theme,
                name,
                (10.0, weight),
                ink,
            ));
            if is_on {
                face.fill(p.card_hover.color())
            } else {
                face
            }
        });
        let tabs = row()
            .absolute(8.0, 8.0)
            .radius(6.0)
            .fill(p.canvas.color())
            .children(tabs);
        let chips = (self.tab == 0 && !self.chips.is_empty()).then(|| chips(theme, &self.chips));
        let edge = el()
            .absolute(0.0, 0.0)
            .size(1.0, height)
            .fill(p.hairline_strong.color());
        let body = col()
            .absolute(10.0, 68.0)
            .w(PANEL - 20.0)
            .gap(7.0)
            .children(self.body);
        el().absolute(PANEL_X + (1.0 - self.panel) * PANEL, TOOLBAR)
            .size(PANEL, height)
            .fill(p.column.color())
            .child(edge)
            .child(tabs)
            .children(chips)
            .child(body)
    }
}

fn sidebar(theme: &Theme) -> El {
    let p = &theme.p;
    let heading = words(theme, "BOARDS", (9.0, SEMIBOLD), p.sidebar_muted);
    let mut top = BOARD_ROW[1];
    let rows = BOARDS.map(|name| {
        let is_on = name == BOARDS[0];
        let (weight, ink) = if is_on {
            (SEMIBOLD, p.sidebar_text)
        } else {
            (REGULAR, p.sidebar_muted)
        };
        let row = placed([BOARD_ROW[0], top, BOARD_ROW[2], BOARD_ROW[3]])
            .px(8.0)
            .gap(6.0)
            .radius(6.0)
            .child(symbol("rectangle.on.rectangle", 10.0, p.indigo))
            .child(words(theme, name, (11.0, weight), ink));
        top += 27.0;
        if is_on {
            row.fill(p.sidebar_row_selected.color())
        } else {
            row
        }
    });
    el().absolute(0.0, 0.0)
        .size(SIDEBAR, SIZE[1])
        .fill(p.sidebar.color())
        .child(heading.absolute(12.0, TOOLBAR + 12.0))
        .children(rows)
}

fn chips(theme: &Theme, chips: &[Chip]) -> El {
    let p = &theme.p;
    let chips = chips.iter().map(|chip| {
        let (weight, ink) = if chip.is_selected {
            (SEMIBOLD, p.text)
        } else {
            (REGULAR, p.text_dim)
        };
        let badge = chip
            .badge
            .map(|badge| words(theme, badge, (10.0, weight), p.green));
        let face = row()
            .center_y()
            .gap(3.0)
            .px(7.0)
            .py(4.0)
            .radius(6.0)
            .child(words(theme, chip.text, (10.0, weight), ink))
            .children(badge);
        if chip.is_selected {
            face.fill(p.card_hover.color())
        } else {
            face
        }
    });
    row()
        .absolute(8.0, 38.0)
        .w(PANEL - 16.0)
        .center_y()
        .gap(4.0)
        .children(chips)
        .child(el().grow(1.0))
        .child(symbol("bubble.left", 11.0, p.text_dim))
        .child(words(theme, "Crew", (10.0, REGULAR), p.text_dim))
}

#[expect(clippy::cast_possible_truncation, reason = "between 0 and 1")]
fn ring(theme: &Theme, callout: Callout, t: f64) -> El {
    let [left, top, width, height] = callout.around;
    let pulse = 0.55 + 0.45 * (t * std::f64::consts::TAU * 4.0).sin();
    el().absolute(left - 4.0, top - 4.0)
        .size(width + 8.0, height + 8.0)
        .radius(7.0)
        .border(2.0, theme.p.accent.color())
        .opacity(pulse as f32)
}

/// The words over the window, joined to the ring by a line.
fn label(theme: &Theme, callout: Callout) -> El {
    /// More than any of the labels needs.
    const ROOM: f32 = 320.0;
    let p = &theme.p;
    let [left, top, width, _] = callout.around;
    let middle = left + width / 2.0;
    let line = el()
        .absolute(middle - 1.0, -14.0)
        .size(2.0, (top + 10.0).max(0.0))
        .fill(p.accent.color());
    let pill = row()
        .h(25.0)
        .center_y()
        .px(10.0)
        .radius(12.5)
        .fill(p.accent.color())
        .child(words(
            theme,
            callout.text,
            (12.0, SEMIBOLD),
            p.accent_foreground,
        ));
    let across = middle.clamp(110.0, SIZE[0] - 110.0);
    let pill = placed([across - ROOM / 2.0, -34.5, ROOM, 25.0])
        .justify_center()
        .child(pill);
    el().absolute(0.0, 0.0)
        .size(SIZE[0], SIZE[1])
        .child(line)
        .child(pill)
}
