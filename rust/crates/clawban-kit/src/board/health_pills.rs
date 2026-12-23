//! Two small pills that show only when something is wrong with a board's coordinators: events they are still owed, and
//! a conversation that is nearly full. Each opens a panel that says what it is and offers to put it right.

use std::rc::Rc;

use rune::{El, Icon, Tx, col, el, row};

use crate::effects::spinner;
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use crate::ui::icons::{self, glyph};
use crate::ui::{Button, PopoverTrigger, popover, rule};

/// The pill both share.
fn pill<S: 'static>(
    theme: &Theme,
    key: &str,
    label: String,
    help: &str,
    (icon, text): (&'static Icon, &str),
    (fill, ink): (ThemeColor, ThemeColor),
    on_press: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let style = theme.t.font(TypeRole::Micro).mono();
    let pill = row()
        .key(key)
        .role("button")
        .label(label)
        .help(help)
        .shrink_by(0.0)
        .center_y()
        .gap(4.0)
        .px(6.0)
        .py(2.5)
        .radius(radius::SM)
        .fill(fill.faded(if theme.p.dark { 0.12 } else { 0.10 }))
        .hover_fill(fill.faded(0.2))
        .border(0.75, fill.faded(0.35));
    theme
        .ring(pill)
        .focusable(true)
        .press_on_return()
        .on_press(on_press)
        .child(glyph(theme, icon, TypeRole::Micro, ink))
        .child(theme.styled(text, style, ink))
}

fn panel(theme: &Theme, width: f32) -> El {
    col().w(theme.t.scaled(width)).padding(14.0).gap(10.0)
}

fn error(theme: &Theme, text: &str) -> El {
    theme
        .text(text, TypeRole::Meta, theme.p.red_text)
        .w_full()
        .wrap()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObligationKind {
    /// An event that never reached its thread.
    DeadLetter,
    /// Inbox items the captain hasn't looked at.
    UntriagedInbox,
}

/// Something a board's coordinators are owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Obligation {
    pub kind: ObligationKind,
    pub title: Rc<str>,
    pub detail: Rc<str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Obligations {
    pub owed: Vec<Obligation>,
    /// "2 undelivered · 1 untriaged".
    pub summary: Rc<str>,
    pub open: bool,
    pub resending: bool,
    pub error: Option<Rc<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObligationsPress {
    Toggle(bool),
    RetryOutbox,
    ResendDigest,
}

impl Obligations {
    /// `None` while nothing is owed and the panel is closed.
    pub fn build<S: 'static>(
        &self,
        theme: &Theme,
        on_press: impl Fn(&mut S, ObligationsPress, &mut Tx) + 'static,
        layer: &mut Vec<El>,
    ) -> Option<El> {
        if self.owed.is_empty() && !self.open {
            return None;
        }
        let p = &theme.p;
        let on_press = Rc::new(on_press);
        let send = |press: ObligationsPress| {
            let on_press = on_press.clone();
            move |s: &mut S, tx: &mut Tx| on_press(s, press, tx)
        };
        let critical = self
            .owed
            .iter()
            .any(|each| each.kind == ObligationKind::DeadLetter);
        let (look, label, colors) = if self.owed.is_empty() {
            let look = (&icons::CHECK_CIRCLE_FILL, "all clear");
            (
                look,
                "Obligations: all clear".to_owned(),
                (p.green, p.green),
            )
        } else {
            let colors = if critical {
                (p.red, p.red_text)
            } else {
                (p.amber, p.amber_text)
            };
            let look = (&icons::WARNING_FILL, &*self.summary);
            (look, format!("Open obligations: {}", self.summary), colors)
        };
        let button = pill(
            theme,
            "obligations-pill",
            label,
            "What this board's captain, minion and mates are still owed. Click for the list.",
            look,
            colors,
            send(ObligationsPress::Toggle(!self.open)),
        );
        let trigger = PopoverTrigger {
            key: "obligations",
            label: "Open obligations",
            open: self.open,
            button,
        };
        let close = send(ObligationsPress::Toggle(false));
        let content = || self.panel(theme, critical, &send);
        Some(popover(theme, trigger, content, close, layer))
    }

    fn panel<S: 'static, F: Fn(&mut S, &mut Tx) + 'static>(
        &self,
        theme: &Theme,
        critical: bool,
        send: &impl Fn(ObligationsPress) -> F,
    ) -> El {
        let p = &theme.p;
        let title = if self.owed.is_empty() {
            "Nothing is owed"
        } else {
            "Open obligations"
        };
        let clear = self.owed.is_empty().then(|| {
            let text = "Every event reached its thread and the captain has triaged the inbox.";
            theme.text(text, TypeRole::Meta, p.text_dim).w_full().wrap()
        });
        let rows = self.owed.iter().map(|each| {
            let (icon, ink) = match each.kind {
                ObligationKind::DeadLetter => (&icons::SEND, p.red_text),
                ObligationKind::UntriagedInbox => (&icons::TRAY, p.amber_text),
            };
            let words = col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    theme
                        .styled(
                            &*each.title,
                            theme.t.font_weight(TypeRole::Body, MEDIUM),
                            p.text,
                        )
                        .w_full()
                        .wrap(),
                )
                .child(
                    theme
                        .text(&*each.detail, TypeRole::Meta, p.text_dim)
                        .w_full()
                        .wrap(),
                );
            row()
                .w_full()
                .items_start()
                .gap(8.0)
                .child(el().pt(1.0).child(glyph(theme, icon, TypeRole::Meta, ink)))
                .child(words)
        });
        let untriaged = self
            .owed
            .iter()
            .any(|each| each.kind == ObligationKind::UntriagedInbox);
        let retry = critical.then(|| {
            Button::primary("Retry outbox")
                .key("obligations-retry")
                .help("Send the undelivered events again, with a fresh set of attempts")
                .on_press(send(ObligationsPress::RetryOutbox))
                .build(theme)
        });
        let resend = untriaged.then(|| {
            let label = if self.resending {
                "Sending…"
            } else {
                "Re-send inbox digest"
            };
            let button = if critical {
                Button::secondary(label)
            } else {
                Button::primary(label)
            };
            button
                .key("obligations-resend")
                .busy(self.resending)
                .help(
                    "Send the captain the items it hasn't triaged again. You are still only notified once it has \
                     reviewed them.",
                )
                .on_press(send(ObligationsPress::ResendDigest))
                .build(theme)
        });
        let actions =
            (critical || untriaged).then(|| row().gap(8.0).children(retry).children(resend));
        panel(theme, 380.0)
            .child(theme.strong(title, TypeRole::Body, p.text))
            .children(clear)
            .children(rows)
            .children(self.error.as_ref().map(|text| error(theme, text)))
            .children(actions)
    }
}

/// How full a coordinator's conversation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressureLevel {
    Healthy,
    Elevated,
    High,
}

/// The notes a new session starts from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digest {
    pub fresh: bool,
    pub summary: Rc<str>,
    /// "Written", "Session" and "Source", with the words after each.
    pub facts: Vec<(Rc<str>, Rc<str>)>,
}

/// What the "Recycle" button is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Recycling {
    #[default]
    Idle,
    /// Asked the coordinator for a fresh digest. Says when: "prompted 20s ago".
    WaitingForDigest(Rc<str>),
    Running,
    Done(Rc<str>),
    Failed(Rc<str>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextPressure {
    pub level: PressureLevel,
    /// "82% context".
    pub label: Rc<str>,
    /// "164k / 200k tokens · exact token usage".
    pub ratio: Rc<str>,
    pub digest: Digest,
    pub recycling: Recycling,
    pub open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressurePress {
    Toggle(bool),
    Recycle,
    Recheck,
}

impl ContextPressure {
    /// `None` while the conversation has room and the panel is closed.
    pub fn build<S: 'static>(
        &self,
        theme: &Theme,
        on_press: impl Fn(&mut S, PressurePress, &mut Tx) + 'static,
        layer: &mut Vec<El>,
    ) -> Option<El> {
        if self.level == PressureLevel::Healthy && !self.open {
            return None;
        }
        let on_press = Rc::new(on_press);
        let send = |press: PressurePress| {
            let on_press = on_press.clone();
            move |s: &mut S, tx: &mut Tx| on_press(s, press, tx)
        };
        let help = format!(
            "Coordinator context pressure ({}). Click to check handoff digest or recycle session.",
            self.ratio
        );
        let button = pill(
            theme,
            "context-pressure-pill",
            format!("Context pressure: {}", self.label),
            &help,
            (self.icon(), &self.label),
            self.colors(theme),
            send(PressurePress::Toggle(!self.open)),
        );
        let trigger = PopoverTrigger {
            key: "context-pressure",
            label: "Context pressure",
            open: self.open,
            button,
        };
        let close = send(PressurePress::Toggle(false));
        let content = || self.panel(theme, &send);
        Some(popover(theme, trigger, content, close, layer))
    }

    fn icon(&self) -> &'static Icon {
        match self.level {
            PressureLevel::Healthy => &icons::CHECK_CIRCLE_FILL,
            _ => &icons::GAUGE,
        }
    }

    /// The fill, and the text on it.
    fn colors(&self, theme: &Theme) -> (ThemeColor, ThemeColor) {
        let p = &theme.p;
        match self.level {
            PressureLevel::Healthy => (p.green, p.green),
            PressureLevel::Elevated => (p.amber, p.amber_text),
            PressureLevel::High => (p.red, p.red_text),
        }
    }

    fn panel<S: 'static, F: Fn(&mut S, &mut Tx) + 'static>(
        &self,
        theme: &Theme,
        send: &impl Fn(PressurePress) -> F,
    ) -> El {
        let p = &theme.p;
        let (fill, ink) = self.colors(theme);
        let level = match self.level {
            PressureLevel::Healthy => "HEALTHY",
            PressureLevel::Elevated => "ELEVATED",
            PressureLevel::High => "HIGH",
        };
        let badge = el()
            .shrink_by(0.0)
            .px(6.0)
            .py(2.0)
            .radius(radius::SM)
            .fill(fill.faded(0.14))
            .border(0.75, fill.faded(0.35))
            .child(theme.text(level, TypeRole::Micro, ink));
        let title = format!("Context pressure · {}", self.label);
        let head = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(glyph(theme, self.icon(), TypeRole::Title, ink))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(theme.strong(title, TypeRole::Body, p.text))
                    .child(theme.text(&*self.ratio, TypeRole::Mono, p.text_dim)),
            )
            .child(badge);
        let (label, busy) = match self.recycling {
            Recycling::Running => ("Recycling…", true),
            Recycling::WaitingForDigest(_) => ("Waiting for fresh digest…", false),
            _ => ("Recycle with Digest", false),
        };
        let tint = if self.digest.fresh { p.accent } else { p.amber };
        let actions = row()
            .gap(8.0)
            .child(
                Button::primary(label)
                    .key("recycle-with-digest")
                    .leading(&icons::ARROW_CYCLE)
                    .tint(tint)
                    .busy(busy)
                    .on_press(send(PressurePress::Recycle))
                    .build(theme),
            )
            .child(
                Button::secondary("Re-check")
                    .key("recheck-digest")
                    .disabled(busy)
                    .on_press(send(PressurePress::Recheck))
                    .build(theme),
            );
        panel(theme, 390.0)
            .child(head)
            .child(rule(theme))
            .child(self.digest_status(theme))
            .children(self.progress(theme))
            .child(actions)
    }

    fn digest_status(&self, theme: &Theme) -> El {
        let p = &theme.p;
        let (icon, ink, title) = if self.digest.fresh {
            let title = "Session-bound handoff digest ready";
            (&icons::SEAL_FILL, p.green, title)
        } else {
            (&icons::WARNING_FILL, p.amber_text, "Handoff digest check")
        };
        let facts = (!self.digest.facts.is_empty()).then(|| {
            col()
                .w_full()
                .gap(2.0)
                .padding(8.0)
                .radius(radius::MD)
                .fill(p.canvas.color())
                .border(1.0, p.hairline.color())
                .children(self.digest.facts.iter().map(|(name, value)| {
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(theme.text(format!("{name}:"), TypeRole::Mono, p.text_faint))
                        .child(
                            theme
                                .text(&**value, TypeRole::Mono, p.text)
                                .shrink()
                                .min_w(0.0)
                                .truncate(),
                        )
                }))
        });
        col()
            .w_full()
            .gap(6.0)
            .child(
                row()
                    .center_y()
                    .gap(6.0)
                    .child(glyph(theme, icon, TypeRole::Meta, ink))
                    .child(theme.strong(title, TypeRole::Meta, p.text)),
            )
            .child(
                theme
                    .text(&*self.digest.summary, TypeRole::Meta, p.text_dim)
                    .w_full()
                    .wrap(),
            )
            .children(facts)
    }

    fn progress(&self, theme: &Theme) -> Option<El> {
        let p = &theme.p;
        match &self.recycling {
            Recycling::Idle | Recycling::Running => None,
            Recycling::WaitingForDigest(since) => {
                let medium = theme.t.font_weight(TypeRole::Meta, MEDIUM);
                let waiting = row()
                    .center_y()
                    .gap(6.0)
                    .child(spinner(p.amber_text.color(), theme.t.scaled(9.0), 1.4))
                    .child(theme.styled("Waiting for fresh digest…", medium, p.amber_text))
                    .child(theme.text(&**since, TypeRole::Micro, p.text_faint));
                Some(waiting)
            }
            Recycling::Done(text) => {
                let done = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
                Some(theme.styled(&**text, done, p.green).w_full().wrap())
            }
            Recycling::Failed(text) => Some(error(theme, text)),
        }
    }
}
