//! The frames screens are hung in: a workspace's header, a sheet's bars, and the sections of a panel.

use rune::{El, Icon, col, el, row};

use super::{Button, icons::glyph};
use crate::theme::Theme;
use crate::tokens::{TypeRole, radius};

/// A hairline across.
pub fn rule(theme: &Theme) -> El {
    el().w_full()
        .h(1.0)
        .shrink_by(0.0)
        .fill(theme.p.hairline.color())
        .a11y_hidden()
}

/// The 36-point bar over a workspace.
pub fn workspace_header(
    theme: &Theme,
    leading: impl IntoIterator<Item = El>,
    trailing: impl IntoIterator<Item = El>,
) -> El {
    let bar = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .px(12.0)
        .min_h(theme.t.workspace_header())
        .fill(theme.p.toolbar.color())
        .children(leading)
        .child(el().grow(1.0).min_w(0.0))
        .children(trailing);
    col().w_full().child(bar).child(rule(theme))
}

/// A sheet: a header, its body, and a footer whose last button is the one thing the sheet is for.
pub struct SheetChrome {
    title: String,
    icon: Option<&'static Icon>,
    subtitle: Option<String>,
    accessory: Option<El>,
    footer: Option<El>,
    cancel: Option<Button>,
    primary: Button,
}

impl SheetChrome {
    pub fn new(title: impl Into<String>, primary: Button) -> Self {
        Self {
            title: title.into(),
            icon: None,
            subtitle: None,
            accessory: None,
            footer: None,
            cancel: None,
            primary,
        }
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into()).filter(|text| !text.is_empty());
        self
    }

    /// At the right of the header.
    pub fn accessory(mut self, accessory: El) -> Self {
        self.accessory = Some(accessory);
        self
    }

    /// At the left of the footer.
    pub fn footer(mut self, footer: El) -> Self {
        self.footer = Some(footer);
        self
    }

    pub fn cancel(mut self, cancel: Button) -> Self {
        self.cancel = Some(cancel);
        self
    }

    pub fn build(self, theme: &Theme, body: El) -> El {
        let p = &theme.p;
        let height = theme.t.sheet_bar();
        let bar = || {
            row()
                .w_full()
                .shrink_by(0.0)
                .center_y()
                .px(16.0)
                .min_h(height)
                .fill(p.toolbar.color())
        };
        let title = row()
            .center_y()
            .gap(6.0)
            .children(
                self.icon
                    .map(|icon| glyph(theme, icon, TypeRole::Title, p.text)),
            )
            .child(
                theme
                    .text(self.title.clone(), TypeRole::Title, p.text)
                    .role("heading"),
            );
        let tall = self.subtitle.is_some();
        let words = col().shrink().min_w(0.0).gap(2.0).child(title).children(
            self.subtitle
                .map(|text| theme.text(text, TypeRole::Meta, p.text_dim).wrap()),
        );
        let header = bar()
            .gap(10.0)
            .py(if tall { 8.0 } else { 0.0 })
            .child(words)
            .child(el().grow(1.0).min_w(8.0))
            .children(self.accessory);
        // The padding only shows where a button is as tall as the bar, as on the iPhone.
        let footer = bar()
            .gap(8.0)
            .py(6.0)
            .children(self.footer)
            .child(el().grow(1.0).min_w(8.0))
            .children(self.cancel.map(|button| button.build(theme)))
            .child(self.primary.build(theme));
        col()
            .role("dialog")
            .label(self.title)
            .w_full()
            .h_full()
            .fill(p.canvas.color())
            .child(header)
            .child(rule(theme))
            .child(col().w_full().grow(1.0).min_h(0.0).child(body))
            .child(rule(theme))
            .child(footer)
    }
}

/// A titled group of rows in a panel.
pub fn panel_section(
    theme: &Theme,
    title: Option<&str>,
    icon: Option<&'static Icon>,
    rows: impl IntoIterator<Item = El>,
) -> El {
    let p = &theme.p;
    let heading = title.map(|title| {
        let style = theme.t.font(TypeRole::Micro).tracking(0.6);
        row()
            .center_y()
            .gap(5.0)
            .pl(2.0)
            .children(icon.map(|icon| glyph(theme, icon, TypeRole::Micro, p.text_faint)))
            .child(
                theme
                    .styled(title.to_uppercase(), style, p.text_faint)
                    .role("heading")
                    .label(title),
            )
    });
    let well = col()
        .w_full()
        .gap(10.0)
        .padding(12.0)
        .radius(radius::LG)
        .fill(p.column.color())
        .border(1.0, p.hairline.color())
        .children(rows);
    col().w_full().gap(7.0).children(heading).child(well)
}

/// A label at the left and its control beside it: a line of a [`panel_section`].
pub fn panel_row(theme: &Theme, label: &str, control: El) -> El {
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(
            theme
                .text(label, TypeRole::Body, theme.p.text_dim)
                .w(theme.t.scaled(64.0))
                .shrink_by(0.0),
        )
        .child(control)
}
