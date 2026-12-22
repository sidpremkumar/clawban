//! Pieces that several screens use.

use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::{BOLD, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Chip, Field, counted, status_dot};
use rune::{El, TextEdit, Tx, col, el, row};

use super::Ui;
use crate::app::App;
use crate::state::model::PullRequest;

/// Beside everything on a screen.
pub const SIDE: f32 = 16.0;
/// In less room than this, counted at actual text size, what stands side by side goes one under the other.
const NARROW: f32 = 290.0;
/// The least a finger needs.
pub const TOUCH: f32 = 44.0;

impl Ui<'_> {
    /// There is too little room for two things side by side: the text is large, or the screen is one of two panes.
    pub fn narrow(&self) -> bool {
        self.width / self.theme.t.zoom.get() < NARROW
    }

    /// The name of a board or a card, where it is what the screen is about.
    pub fn headline(&self, text: &str) -> El {
        let style = self.theme.t.sized(22.0, BOLD);
        self.theme
            .styled(text, style, self.theme.p.text)
            .role("heading")
    }

    /// "NEEDS YOU".
    pub fn label(&self, text: &str, color: ThemeColor) -> El {
        let style = self.theme.t.font_weight(TypeRole::Micro, BOLD);
        self.theme.styled(text.to_uppercase(), style, color)
    }

    pub fn body(&self, text: &str) -> El {
        let p = &self.theme.p;
        self.theme.text(text, TypeRole::Body, p.text).wrap()
    }

    /// A sentence that says more about what is over it.
    pub fn dim(&self, text: &str) -> El {
        let p = &self.theme.p;
        self.theme.text(text, TypeRole::Body, p.text_dim).wrap()
    }

    pub fn small(&self, text: &str, color: ThemeColor) -> El {
        self.theme.text(text, TypeRole::Meta, color)
    }

    /// Makes `face` something to press.
    pub fn tap(
        &self,
        face: El,
        key: impl Into<String>,
        label: impl Into<String>,
        f: impl Fn(&mut App, &mut Tx) + 'static,
    ) -> El {
        face.key(key.into())
            .role("button")
            .label(label.into())
            .focusable(true)
            .press_on_return()
            .press_scale(0.985)
            .on_press(f)
    }

    /// A card on the screen, with a border that may mean something.
    pub fn card(&self, border: Option<ThemeColor>) -> El {
        let p = &self.theme.p;
        let border = border.map_or(p.card_border.color(), |tint| tint.faded(0.4));
        col()
            .w_full()
            .shrink_by(0.0)
            .padding(14.0)
            .gap(12.0)
            .radius(radius::LG)
            .fill(p.card.color())
            .border(1.0, border)
    }

    /// The end of a row that leads somewhere.
    pub fn chevron(&self) -> El {
        glyph(
            &self.theme,
            &icons::CHEVRON_RIGHT,
            TypeRole::Meta,
            self.theme.p.text_faint,
        )
        .shrink_by(0.0)
    }

    /// "● NEEDS YOU 3".
    pub fn section(&self, title: &str, count: usize, tint: ThemeColor) -> El {
        let p = &self.theme.p;
        row()
            .role("heading")
            .label(format!("{title}, {count}"))
            .center_y()
            .gap(7.0)
            .child(status_dot(tint, 8.0))
            .child(self.label(title, p.text_faint))
            .child(self.label(&count.to_string(), p.text_faint))
    }

    /// The answers to a question. A press sends one.
    pub fn answers(
        &self,
        key: &str,
        options: &[String],
        pick: impl Fn(&mut App, &str, &mut Tx) + Clone + 'static,
    ) -> El {
        let amber = self.theme.p.amber;
        col()
            .w_full()
            .gap(8.0)
            .children(options.iter().enumerate().map(|(i, option)| {
                let words = self
                    .theme
                    .strong(option, TypeRole::Body, self.theme.p.text)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0);
                let face = row()
                    .w_full()
                    .min_h(TOUCH)
                    .center_y()
                    .gap(10.0)
                    .px(13.0)
                    .py(10.0)
                    .radius(radius::LG)
                    .fill(amber.faded(0.10))
                    .border(1.0, amber.faded(0.30))
                    .child(words)
                    .child(glyph(&self.theme, &icons::ARROW_UP, TypeRole::Body, amber));
                let (pick, choice) = (pick.clone(), option.clone());
                self.tap(face, format!("{key}-answer-{i}"), option, move |app, tx| {
                    pick(app, &choice, tx);
                })
                .description("Sends this answer")
            }))
    }

    /// "Approve & merge", as wide as its place.
    pub fn approve(&self, key: &str, card: &str) -> El {
        let card = card.to_owned();
        Button::primary("Approve & merge")
            .leading(&icons::CHECKMARK)
            .tint(self.theme.p.green)
            .key(format!("{key}-approve"))
            .on_press(move |app: &mut App, tx| app.approve(&card, tx))
            .build(&self.theme)
            .grow(1.0)
    }

    /// "#170 · checks pass · +214 −38".
    pub fn pull_request(&self, pr: &PullRequest) -> El {
        let p = &self.theme.p;
        let (icon, tint, checks) = if pr.checks_pass {
            (&icons::CHECK_CIRCLE_FILL, p.green, "checks pass")
        } else {
            (&icons::XMARK_CIRCLE_FILL, p.red, "checks failing")
        };
        let mark = |icon, tint| glyph(&self.theme, icon, TypeRole::Meta, tint);
        let number = format!("#{}", pr.number);
        let lines = format!("+{} −{}", pr.additions, pr.deletions);
        row()
            .w_full()
            .flex_wrap()
            .role("group")
            .label(format!(
                "Pull request {}, {checks}, {} added, {} removed",
                pr.number,
                counted(pr.additions as usize, "line"),
                pr.deletions
            ))
            .center_y()
            .gap(6.0)
            .child(mark(&icons::PULL_REQUEST, p.text_dim))
            .child(self.theme.strong(number, TypeRole::Meta, p.text_dim))
            .child(self.small("·", p.text_dim))
            .child(mark(icon, tint))
            .child(self.small(checks, p.text_dim))
            .child(self.small("·", p.text_dim))
            .child(
                self.theme
                    .text(lines, TypeRole::Mono, p.text_dim)
                    .key(format!("pr-lines-{}", pr.number)),
            )
    }

    /// A chip in a colour, with its words in another when that one is hard to read.
    pub fn chip(&self, chip: Chip) -> El {
        chip.build(&self.theme)
    }

    /// The box a message is typed in, at the foot of a screen. `key` is the text's own.
    pub fn composer(
        &self,
        key: &str,
        draft: &TextEdit,
        placeholder: &str,
        edit: fn(&mut App) -> &mut TextEdit,
        send: fn(&mut App, &mut Tx),
    ) -> El {
        let p = &self.theme.p;
        let field = Field::new(placeholder, draft)
            .placeholder(placeholder)
            .fill(p.card_hover)
            .padding(14.0, 8.0)
            .key(key)
            .on_edit(edit)
            .on_submit(send)
            .build(&self.theme);
        let button = Button::icon(&icons::ARROW_UP, "Send")
            .tint(p.accent)
            .selected(true)
            .key(format!("{key}-send"))
            .disabled(draft.text.trim().is_empty())
            .on_press(send)
            .build(&self.theme);
        row()
            .w_full()
            .shrink_by(0.0)
            .items_end()
            .gap(8.0)
            .px(12.0)
            .py(8.0)
            .child(el().grow(1.0).min_w(0.0).child(field))
            .child(button)
    }

    /// The words of a chip or a small button.
    pub fn strong_small(&self, text: &str, color: ThemeColor) -> El {
        let style = self.theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
        self.theme.styled(text, style, color)
    }

    pub fn rule(&self) -> El {
        clawban_kit::ui::rule(&self.theme)
    }
}
