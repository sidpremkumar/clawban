//! What a screen shows when it has nothing, is still loading, or couldn't. The words are the screen's.

use rune::{Align, El, Icon, LiveRegion, col, el, row};

use super::icons::{self, glyph};
use super::{Button, Toast, ToastTone};
use crate::effects::{shimmer, spinner};
use crate::theme::Theme;
use crate::tokens::{TypeRole, radius};

/// A message in the middle of a screen, with a button or two under it.
fn centred(theme: &Theme, mark: El, title: String, body: Option<String>, actions: Vec<El>) -> El {
    let p = &theme.p;
    let words = col()
        .items_center()
        .gap(5.0)
        .max_w(theme.t.scaled(360.0))
        .child(
            theme
                .text(title, TypeRole::Title, p.text)
                .role("heading")
                .wrap()
                .align(Align::Center),
        )
        .children(body.map(|body| {
            theme
                .text(body, TypeRole::Body, p.text_dim)
                .wrap()
                .align(Align::Center)
        }));
    let actions = (!actions.is_empty()).then(|| row().center().gap(8.0).pt(4.0).children(actions));
    col()
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .padding(24.0)
        .child(mark)
        .child(words)
        .children(actions)
}

/// Nothing here yet: what would be, and how to get some.
pub struct EmptyState {
    icon: &'static Icon,
    title: String,
    body: Option<String>,
    actions: Vec<Button>,
}

impl EmptyState {
    pub fn new(icon: &'static Icon, title: impl Into<String>) -> Self {
        Self {
            icon,
            title: title.into(),
            body: None,
            actions: Vec::new(),
        }
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    pub fn action(mut self, button: Button) -> Self {
        self.actions.push(button);
        self
    }

    pub fn build(self, theme: &Theme) -> El {
        let mark = rune::icon(self.icon, theme.t.scaled(28.0))
            .color(theme.p.text_faint.color())
            .a11y_hidden();
        let actions = self
            .actions
            .into_iter()
            .map(|button| button.build(theme))
            .collect();
        centred(theme, mark, self.title, self.body, actions)
    }
}

/// Still loading.
#[derive(Clone, Debug)]
pub enum LoadingState {
    /// A spinner and what is loading.
    Spinner(String),
    /// The outline of rows to come, with light sweeping over them: for a list whose shape is known.
    Skeleton {
        /// What a screen reader says.
        label: String,
        rows: usize,
        row_height: f32,
        /// Less where there is less room.
        width: f32,
    },
}

impl LoadingState {
    pub fn build(&self, theme: &Theme) -> El {
        let p = &theme.p;
        match self {
            Self::Spinner(text) => row()
                .w_full()
                .h_full()
                .center()
                .gap(8.0)
                .role("status")
                .label(text)
                .busy(true)
                .live_region(LiveRegion::Polite)
                .child(spinner(p.text_dim.color(), theme.t.scaled(12.0), 1.8))
                .child(theme.text(text, TypeRole::Body, p.text_dim).a11y_hidden()),
            Self::Skeleton {
                label,
                rows,
                row_height,
                width,
            } => {
                let row = || {
                    let bar = |part: f32| {
                        // A part of the row, whatever is left of its width.
                        let line = el().h(8.0).radius(radius::SM).fill(p.ink().faded(0.08));
                        row()
                            .w_full()
                            .child(
                                line.key(format!("skeleton-line-{part}"))
                                    .grow(part)
                                    .flex_basis(0.0),
                            )
                            .child(el().grow(1.0 - part).flex_basis(0.0))
                    };
                    let face = col()
                        .w_full()
                        .max_w(*width)
                        .h(*row_height)
                        .px(12.0)
                        .justify_center()
                        .gap(8.0)
                        .fill(p.card.color())
                        .border(1.0, p.card_border.color())
                        .child(bar(0.8))
                        .child(bar(0.45));
                    shimmer(theme, *width, radius::LG, face)
                };
                col()
                    .w_full()
                    .gap(8.0)
                    .role("status")
                    .label(label)
                    .busy(true)
                    .live_region(LiveRegion::Polite)
                    .children((0..*rows).map(|i| row().key(format!("skeleton-{i}")).a11y_hidden()))
            }
        }
    }
}

/// It couldn't be loaded or done: what, why, and a way to try again.
pub struct ErrorState {
    message: String,
    reason: Option<String>,
    retry: Option<Button>,
}

impl ErrorState {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            reason: None,
            retry: None,
        }
    }

    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into()).filter(|text| !text.is_empty());
        self
    }

    pub fn retry(mut self, button: Button) -> Self {
        self.retry = Some(button);
        self
    }

    pub fn build(self, theme: &Theme) -> El {
        let p = &theme.p;
        let mark = rune::icon(&icons::WARNING, theme.t.scaled(28.0))
            .color(p.amber_text.color())
            .a11y_hidden();
        let spoken = match &self.reason {
            Some(reason) => format!("{}. {reason}", self.message),
            None => self.message.clone(),
        };
        let retry = self.retry.map(|button| button.build(theme));
        centred(
            theme,
            mark,
            self.message,
            self.reason,
            retry.into_iter().collect(),
        )
        .role("group")
        .label(spoken)
        .live_region(LiveRegion::Assertive)
    }
}

/// Says an action was not carried out, because this is a development build run without `--live`, and what it would
/// have done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DryRunNotice {
    /// "Merge pull request #12 in acme/shop".
    pub would_have: String,
}

impl DryRunNotice {
    pub const TITLE: &'static str = "Dry run: nothing was sent";

    pub fn new(would_have: impl Into<String>) -> Self {
        Self {
            would_have: would_have.into(),
        }
    }

    fn detail(&self) -> String {
        format!(
            "Would have: {}. This is a development build; run it with --live to act for real.",
            self.would_have.trim_end_matches('.')
        )
    }

    /// Inline, beside the control that was pressed.
    pub fn badge(&self, theme: &Theme) -> El {
        let tint = theme.p.amber_text;
        row()
            .center_y()
            .gap(6.0)
            .px(8.0)
            .py(4.0)
            .radius(radius::SM)
            .fill(tint.faded(0.12))
            .border(0.5, tint.faded(0.30))
            .role("status")
            .label(format!("{}. {}", Self::TITLE, self.detail()))
            .help(self.detail())
            .child(glyph(theme, &icons::FLASK, TypeRole::Micro, tint))
            .child(
                theme
                    .strong("Dry run", TypeRole::Micro, tint)
                    .shrink_by(0.0)
                    .a11y_hidden(),
            )
            .child(
                theme
                    .text(self.would_have.clone(), TypeRole::Meta, theme.p.text_dim)
                    .max_lines(1)
                    .truncate()
                    .shrink()
                    .min_w(0.0)
                    .a11y_hidden(),
            )
    }

    /// As a toast. A second dry run takes the first one's place.
    pub fn toast(&self) -> Toast {
        Toast::new(ToastTone::Warning, Self::TITLE)
            .detail(self.detail())
            .dedup("dry-run")
            .icon(&icons::FLASK)
    }
}
