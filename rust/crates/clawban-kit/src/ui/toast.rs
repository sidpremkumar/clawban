//! Toasts: short messages at the top right of the window that leave by themselves.
//!
//! [`ToastCenter`] is the state. It takes the time as an argument, in seconds on Rune's clock (`Tx::clock`), so an
//! app wakes itself with [`ToastCenter::arm`] and calls [`ToastCenter::poll`] from its own `poll`.

use rune::{El, Icon, LiveRegion, Tx, col, el, row};

use super::icons::{self, glyph};
use super::{Button, Tier};
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{TypeRole, radius};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Success,
    Warning,
    Error,
}

impl ToastTone {
    const fn icon(self) -> &'static Icon {
        match self {
            Self::Info => &icons::INFO_FILL,
            Self::Success => &icons::CHECK_CIRCLE_FILL,
            Self::Warning => &icons::WARNING_FILL,
            Self::Error => &icons::XMARK_OCTAGON_FILL,
        }
    }

    /// The icon's colour, and the border's for the two tones that have one.
    fn tints(self, theme: &Theme) -> (ThemeColor, Option<ThemeColor>) {
        let p = &theme.p;
        match self {
            Self::Info => (p.blue, None),
            Self::Success => (p.green, None),
            Self::Warning => (p.amber_text, Some(p.amber)),
            Self::Error => (p.red_text, Some(p.red)),
        }
    }

    const fn is_problem(self) -> bool {
        matches!(self, Self::Warning | Self::Error)
    }
}

/// A button in a toast. Pressing it reports `id` to the app, which finishes it with [`ToastCenter::finish_action`].
#[derive(Clone, Debug)]
pub struct ToastAction {
    pub id: &'static str,
    pub label: String,
    pub icon: Option<&'static Icon>,
    pub tier: Tier,
    pub tint: Option<ThemeColor>,
}

impl ToastAction {
    pub fn new(id: &'static str, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            icon: None,
            tier: Tier::Secondary,
            tint: None,
        }
    }

    pub fn tier(mut self, tier: Tier) -> Self {
        self.tier = tier;
        self
    }

    /// With [`Tier::Icon`], the whole button; otherwise it stands before the label.
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn tint(mut self, tint: ThemeColor) -> Self {
        self.tint = Some(tint);
        self
    }
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub tone: ToastTone,
    pub title: String,
    pub detail: Option<String>,
    /// The whole error, for the tooltip and the copy button, where `detail` shortens it.
    pub raw_detail: Option<String>,
    pub icon: Option<&'static Icon>,
    pub actions: Vec<ToastAction>,
    /// A toast with the same key takes the place of the one on screen.
    pub dedup: Option<String>,
    /// Seconds on screen; `None` stays until someone dismisses it.
    pub seconds: Option<f64>,
}

impl Toast {
    pub fn new(tone: ToastTone, title: impl Into<String>) -> Self {
        Self {
            tone,
            title: title.into(),
            detail: None,
            raw_detail: None,
            icon: None,
            actions: Vec::new(),
            dedup: None,
            seconds: Some(5.0),
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into()).filter(|text| !text.is_empty());
        self
    }

    pub fn raw_detail(mut self, raw: impl Into<String>) -> Self {
        self.raw_detail = Some(raw.into());
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn action(mut self, action: ToastAction) -> Self {
        self.actions.push(action);
        self
    }

    pub fn dedup(mut self, key: impl Into<String>) -> Self {
        self.dedup = Some(key.into());
        self
    }

    pub fn stays(mut self) -> Self {
        self.seconds = None;
        self
    }

    /// The error the copy button copies, for a warning or an error that has one.
    fn copyable(&self) -> Option<&str> {
        let raw = self
            .raw_detail
            .as_deref()
            .or(self.detail.as_deref())?
            .trim();
        (self.tone.is_problem() && !raw.is_empty()).then_some(raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

#[derive(Clone, Debug)]
struct Shown {
    id: ToastId,
    toast: Toast,
    /// When it leaves. `None` while it is hovered, while its action runs, and for a toast that stays.
    due: Option<f64>,
    hovered: bool,
    running: Option<&'static str>,
    copied_until: Option<f64>,
}

impl Shown {
    fn restart(&mut self, now: f64) {
        let held = self.hovered || self.running.is_some();
        self.due = self.toast.seconds.filter(|_| !held).map(|s| now + s);
    }
}

/// The toasts on screen, oldest first.
#[derive(Clone, Debug, Default)]
pub struct ToastCenter {
    shown: Vec<Shown>,
    last: u64,
}

impl ToastCenter {
    pub const MAX_VISIBLE: usize = 3;
    /// How long the copy button says it copied.
    const COPIED: f64 = 1.5;

    /// Shows a toast. One with the same `dedup` key is replaced where it stands and keeps its id; when there are too
    /// many, the oldest without a running action goes.
    pub fn show(&mut self, toast: Toast, now: f64) -> ToastId {
        let same = |each: &&mut Shown| toast.dedup.is_some() && each.toast.dedup == toast.dedup;
        if let Some(shown) = self.shown.iter_mut().find(same) {
            shown.toast = toast;
            shown.restart(now);
            return shown.id;
        }
        self.last += 1;
        let id = ToastId(self.last);
        let mut shown = Shown {
            id,
            toast,
            due: None,
            hovered: false,
            running: None,
            copied_until: None,
        };
        shown.restart(now);
        self.shown.push(shown);
        while self.shown.len() > Self::MAX_VISIBLE {
            let Some(oldest) = self.shown.iter().position(|each| each.running.is_none()) else {
                break;
            };
            self.shown.remove(oldest);
        }
        id
    }

    pub fn dismiss(&mut self, id: ToastId) {
        self.shown.retain(|each| each.id != id);
    }

    pub fn dismiss_key(&mut self, dedup: &str) {
        self.shown
            .retain(|each| each.toast.dedup.as_deref() != Some(dedup));
    }

    pub fn dismiss_all(&mut self) {
        self.shown.clear();
    }

    /// A toast stays while the pointer is on it, and then has its whole time again.
    pub fn set_hovering(&mut self, id: ToastId, hovered: bool, now: f64) {
        if let Some(shown) = self.find(id) {
            shown.hovered = hovered;
            shown.restart(now);
        }
    }

    /// Marks an action as running. `false` when the toast is gone or one of its actions runs already, so a second
    /// click does nothing.
    pub fn start_action(&mut self, id: ToastId, action: &'static str, now: f64) -> bool {
        match self.find(id) {
            Some(shown) if shown.running.is_none() => {
                shown.running = Some(action);
                shown.restart(now);
                true
            }
            _ => false,
        }
    }

    /// The action is over: `dismiss` takes the toast away, else it has its time again.
    pub fn finish_action(&mut self, id: ToastId, dismiss: bool, now: f64) {
        if dismiss {
            self.dismiss(id);
        } else if let Some(shown) = self.find(id) {
            shown.running = None;
            shown.restart(now);
        }
    }

    fn copied(&mut self, id: ToastId, now: f64) {
        if let Some(shown) = self.find(id) {
            shown.copied_until = Some(now + Self::COPIED);
        }
    }

    /// Takes away what is due. True when something on screen changed.
    pub fn poll(&mut self, now: f64) -> bool {
        let before = self.shown.len();
        self.shown
            .retain(|each| each.due.is_none_or(|due| due > now));
        let mut changed = self.shown.len() != before;
        for shown in &mut self.shown {
            changed |= shown.copied_until.take_if(|until| *until <= now).is_some();
        }
        changed
    }

    /// When [`Self::poll`] next has something to do.
    pub fn next_due(&self) -> Option<f64> {
        self.shown
            .iter()
            .flat_map(|each| [each.due, each.copied_until])
            .flatten()
            .min_by(f64::total_cmp)
    }

    /// Has Rune call the app's `poll` at [`Self::next_due`]. Do this after any change, and after each poll.
    pub fn arm(&self, tx: &mut Tx) {
        if let Some(due) = self.next_due() {
            tx.wake_at(due);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    pub fn ids(&self) -> Vec<ToastId> {
        self.shown.iter().map(|each| each.id).collect()
    }

    pub fn get(&self, id: ToastId) -> Option<&Toast> {
        Some(&self.shown.iter().find(|each| each.id == id)?.toast)
    }

    fn find(&mut self, id: ToastId) -> Option<&mut Shown> {
        self.shown.iter_mut().find(|each| each.id == id)
    }
}

/// The stack of toasts, for the top right of the window. `on_action` runs once per press, with the toast marked as
/// running until the app calls [`ToastCenter::finish_action`].
pub fn toasts<S: 'static>(
    theme: &Theme,
    center: &ToastCenter,
    access: fn(&mut S) -> &mut ToastCenter,
    on_action: impl Fn(&mut S, ToastId, &'static str, &mut Tx) + Clone + 'static,
) -> El {
    col()
        .key("toasts")
        .items_end()
        .gap(8.0)
        .children(center.shown.iter().map(|shown| {
            card(theme, shown, access, on_action.clone())
                .key(format!("toast-{}", shown.id.0))
                .animate_layout()
        }))
}

fn card<S: 'static>(
    theme: &Theme,
    shown: &Shown,
    access: fn(&mut S) -> &mut ToastCenter,
    on_action: impl Fn(&mut S, ToastId, &'static str, &mut Tx) + Clone + 'static,
) -> El {
    let p = &theme.p;
    let (id, toast) = (shown.id, &shown.toast);
    let (tint, edge) = toast.tone.tints(theme);
    let busy = shown.running.is_some();
    let words = col()
        .flex_basis(0.0)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(3.0)
        .child(theme.strong(&*toast.title, TypeRole::Body, p.text).wrap())
        .children(
            toast
                .detail
                .as_ref()
                .map(|text| theme.text(text, TypeRole::Meta, p.text_dim).max_lines(3)),
        );
    let dismiss = Button::icon(&icons::XMARK, "Dismiss notification")
        .key("dismiss")
        .help("Dismiss")
        .disabled(busy)
        .on_press(move |s: &mut S, _| access(s).dismiss(id))
        .build(theme);
    let head = row()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(el().pt(1.0).child(glyph(
            theme,
            toast.icon.unwrap_or(toast.tone.icon()),
            TypeRole::Body,
            tint,
        )))
        .child(words)
        .child(dismiss);

    let button = |action: &ToastAction| {
        let (name, on_action) = (action.id, on_action.clone());
        let mut button = match (action.tier, action.icon) {
            (Tier::Icon, Some(icon)) => Button::icon(icon, &*action.label),
            (tier, icon) => {
                let button = Button::secondary(&*action.label).tier(tier);
                match icon {
                    Some(icon) => button.leading(icon),
                    None => button,
                }
            }
        };
        if let Some(tint) = action.tint {
            button = button.tint(tint);
        }
        button
            .key(name)
            .disabled(busy)
            .busy(shown.running == Some(name))
            .on_press(move |s: &mut S, tx| {
                let now = tx.clock();
                if access(s).start_action(id, name, now) {
                    on_action(s, id, name, tx);
                }
            })
            .build(theme)
    };
    let (small, wide): (Vec<_>, Vec<_>) = toast
        .actions
        .iter()
        .partition(|each| each.tier == Tier::Icon);
    let copy = toast.copyable().map(|error| {
        let (error, copied) = (error.to_owned(), shown.copied_until.is_some());
        let (icon, help) = if copied {
            (&icons::CHECKMARK, "Copied error details")
        } else {
            (&icons::COPY, "Copy full error")
        };
        let button = Button::icon(icon, "Copy full error").help(help).key("copy");
        let button = if copied { button.tint(p.green) } else { button };
        button
            .on_press(move |s: &mut S, tx| {
                tx.copy(&*error);
                let now = tx.clock();
                access(s).copied(id, now);
                access(s).arm(tx);
            })
            .build(theme)
    });
    let foot = (!toast.actions.is_empty() || copy.is_some()).then(|| {
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .children(wide.into_iter().map(&button))
            .child(el().grow(1.0).min_w(4.0))
            .children(small.into_iter().map(&button))
            .children(copy)
    });

    let border = edge.map_or(p.hairline_strong.color(), |edge| edge.faded(0.35));
    let help = toast.raw_detail.as_ref().or(toast.detail.as_ref());
    let mut card = col()
        .role("status")
        .label(match &toast.detail {
            Some(detail) => format!("{}. {detail}", toast.title),
            None => toast.title.clone(),
        })
        .live_region(if toast.tone == ToastTone::Error {
            LiveRegion::Assertive
        } else {
            LiveRegion::Polite
        })
        .w(theme.t.scaled(340.0).clamp(300.0, 460.0))
        .gap(8.0)
        .px(12.0)
        .py(10.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, border)
        .shadow(6.0, 28.0, p.shadow(0.28))
        .on_hover_change(move |s: &mut S, on, tx| {
            let now = tx.clock();
            access(s).set_hovering(id, on, now);
            access(s).arm(tx);
        })
        .child(head)
        .children(foot);
    if let Some(help) = help {
        card = card.help(help);
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(title: &str) -> Toast {
        Toast::new(ToastTone::Info, title)
    }

    fn titles(center: &ToastCenter) -> Vec<String> {
        center
            .shown
            .iter()
            .map(|each| each.toast.title.clone())
            .collect()
    }

    #[test]
    fn a_toast_leaves_after_its_time() {
        let mut center = ToastCenter::default();
        center.show(toast("a"), 10.0);
        assert_eq!(center.next_due(), Some(15.0));
        assert!(!center.poll(14.9));
        assert!(center.poll(15.0));
        assert!(center.is_empty());
        center.show(toast("b").dedup("k").stays(), 20.0);
        assert_eq!(center.next_due(), None);
        center.dismiss_key("k");
        assert!(center.is_empty());
    }

    #[test]
    fn the_same_key_updates_in_place() {
        let mut center = ToastCenter::default();
        let first = center.show(toast("a").dedup("k"), 0.0);
        center.show(toast("b"), 0.0);
        assert_eq!(center.show(toast("a2").dedup("k"), 1.0), first);
        assert_eq!(titles(&center), ["a2", "b"]);
    }

    #[test]
    fn a_fourth_toast_pushes_out_the_oldest_idle_one() {
        let mut center = ToastCenter::default();
        let busy = center.show(toast("busy"), 0.0);
        center.start_action(busy, "go", 0.0);
        for title in ["b", "c", "d"] {
            center.show(toast(title), 0.0);
        }
        assert_eq!(titles(&center), ["busy", "c", "d"]);
    }

    #[test]
    fn hovering_holds_a_toast_and_leaving_restarts_its_time() {
        let mut center = ToastCenter::default();
        let id = center.show(toast("a"), 0.0);
        center.set_hovering(id, true, 4.0);
        assert!(!center.poll(100.0));
        center.set_hovering(id, false, 100.0);
        assert_eq!(center.next_due(), Some(105.0));
    }

    #[test]
    fn one_action_runs_at_a_time_and_can_keep_the_toast() {
        let mut center = ToastCenter::default();
        let id = center.show(toast("a"), 0.0);
        assert!(center.start_action(id, "retry", 1.0));
        assert!(!center.start_action(id, "retry", 1.0));
        assert!(!center.poll(50.0));
        center.finish_action(id, false, 50.0);
        assert_eq!(center.next_due(), Some(55.0));
        assert!(center.start_action(id, "retry", 51.0));
        center.finish_action(id, true, 52.0);
        assert!(center.is_empty());
    }

    #[test]
    fn only_problems_offer_their_error_to_copy() {
        assert_eq!(toast("a").detail("x").copyable(), None);
        let error = Toast::new(ToastTone::Error, "a").detail("short");
        assert_eq!(error.copyable(), Some("short"));
        assert_eq!(error.raw_detail(" long ").copyable(), Some("long"));
    }
}
