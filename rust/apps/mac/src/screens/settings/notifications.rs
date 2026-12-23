//! Notifications: whether macOS lets Clawban post them, one to try, and reminders of threads that wait on the user.

use std::sync::mpsc;
use std::time::Duration;

use clawban_engine::ports::Notification;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::{Button, counted, icons, rule};
use clawban_store::settings::{AppSettings, Reminders};
use rune::{El, Tx, el, row};
use rune_notify::Permission;

use super::catalog::Section;
use super::group::change;
use super::outside::{Outside, Refused};
use super::setup::done;
use super::{Shown, buttons, card, form, look_up, state};
use crate::shell::state::AppState;

/// How long macOS may take to say what is allowed, and how long the user to answer its question.
const ANSWER: Duration = Duration::from_secs(5);
const DECISION: Duration = Duration::from_secs(120);
const HOURS: [u32; 4] = [2, 4, 8, 24];

#[derive(Default)]
pub(super) struct Alerts {
    /// `None` until macOS said.
    pub permission: Option<Permission>,
    pub is_sent: bool,
    refused: Option<Refused>,
}

fn alerts(app: &mut AppState) -> &mut Alerts {
    &mut state(app).alerts
}

pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    if matches!(Outside::of(app), Outside::Demo) {
        let permission = &mut alerts(app).permission;
        permission.get_or_insert(Permission::Allowed);
        return;
    }
    ask(app, |say| rune_notify::permission(said(say)), ANSWER, tx);
}

/// Has macOS answer through a callback, which comes on a thread of its own.
fn ask(
    app: &mut AppState,
    question: impl FnOnce(mpsc::Sender<Permission>) + Send + 'static,
    wait: Duration,
    tx: &mut Tx,
) {
    let work = move || {
        let (say, hear) = mpsc::channel();
        question(say);
        hear.recv_timeout(wait).ok()
    };
    look_up(app, tx, work, |app, permission: Option<Permission>, _| {
        if permission.is_some() {
            alerts(app).permission = permission;
        }
    });
}

const fn is_allowed(permission: Option<Permission>) -> bool {
    matches!(
        permission,
        Some(Permission::Allowed | Permission::Provisional)
    )
}

const fn words(permission: Option<Permission>) -> &'static str {
    match permission {
        None => "Checking…",
        Some(Permission::Allowed) => "Allowed",
        Some(Permission::Provisional) => "Allowed quietly (provisional)",
        Some(Permission::Denied) => "Off",
        Some(Permission::NotDetermined) => "Not asked yet",
        Some(_) => "Unknown",
    }
}

const fn symbol(permission: Option<Permission>) -> &'static str {
    match permission {
        Some(Permission::Allowed | Permission::Provisional) => "checkmark.circle.fill",
        Some(Permission::Denied) => "xmark.octagon.fill",
        _ => "questionmark.circle",
    }
}

const fn footer(permission: Option<Permission>) -> &'static str {
    match permission {
        Some(Permission::Denied) => {
            "macOS has notifications off for Clawban, so you won't hear when an agent needs input. Turn on Allow \
             Notifications for Clawban in System Settings → Notifications."
        }
        Some(Permission::NotDetermined) => {
            "Clawban hasn't been allowed to notify yet. Request permission to hear when an agent needs input."
        }
        _ => {
            "Clawban notifies when an agent needs input and when a PR is green and ready for review. Your captain and \
             mates can also notify you with a question. Reinstalling the app can reset this permission."
        }
    }
}

pub(super) fn section(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let alerts = &shown.state.alerts;
    let permission = alerts.permission;
    let color = if is_allowed(permission) {
        p.green
    } else if permission == Some(Permission::Denied) {
        p.red_text
    } else {
        p.text_dim
    };
    let font = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let mark = icons::named(symbol(permission));
    let status = row()
        .key("notification-permission")
        .center_y()
        .gap(5.0)
        .child(icons::glyph(theme, mark, TypeRole::Meta, color).a11y_hidden())
        .child(theme.styled(words(permission), font, color));
    let request = (permission == Some(Permission::NotDetermined)).then(|| {
        Button::primary("Request Permission")
            .key("request-permission")
            .on_press(request)
            .build(theme)
    });
    let settings = (permission == Some(Permission::Denied)).then(|| {
        Button::secondary("Open Notification Settings")
            .key("open-notification-settings")
            .on_press(open_settings)
            .build(theme)
    });
    let test = Button::secondary("Send Test Notification")
        .key("test-notification")
        .disabled(permission == Some(Permission::Denied))
        .on_press(send_test);
    let sent = alerts.is_sent.then(|| {
        let sent = theme.text("Sent", TypeRole::Meta, p.text_dim);
        sent.key("test-sent").role("status")
    });
    let line = request.into_iter().chain(settings);
    let line = line.chain([test.build(theme), el().grow(1.0)]).chain(sent);
    let reminders = &shown.settings.reminders;
    let mut rows = vec![
        form::labelled(theme, "Permission", status),
        buttons(line),
        // The user may have come back from System Settings.
        form::on_new(&format!("front-{}", shown.app.is_in_front), load),
    ];
    rows.extend(alerts.refused.as_ref().map(|why| form::refusal(theme, why)));
    rows.extend([
        rule(theme),
        form::toggle(
            theme,
            "dock-badge",
            "Show Bridge count on Dock icon",
            shown.settings.app.dock_badge,
            |app, tx| {
                change(app, tx, |g: &mut AppSettings| g.dock_badge = !g.dock_badge);
            },
        ),
        form::toggle(
            theme,
            "remind-waiting",
            "Remind me about threads waiting on me",
            reminders.waiting_threads,
            |app, tx| {
                change(app, tx, |g: &mut Reminders| {
                    g.waiting_threads = !g.waiting_threads;
                });
            },
        ),
    ]);
    if reminders.waiting_threads {
        rows.push(form::labelled(theme, "Remind after", after(shown, layer)));
    }
    card(
        shown,
        Section::Notifications,
        Some(footer(permission)),
        rows,
    )
}

/// What the tour shows of it.
pub(super) fn setup(shown: &Shown<'_>) -> Vec<El> {
    let theme = shown.theme;
    let alerts = &shown.state.alerts;
    let front = form::on_new(&format!("front-{}", shown.app.is_in_front), load);
    let mut rows = if is_allowed(alerts.permission) {
        vec![done(theme, "Notifications are on")]
    } else if alerts.permission == Some(Permission::Denied) {
        let open = Button::secondary("Open System Settings")
            .key("open-notification-settings")
            .on_press(open_settings);
        let words = "macOS has them turned off for Clawban.";
        vec![form::note(theme, words), buttons([open.build(theme)])]
    } else {
        let allow = Button::primary("Allow notifications")
            .key("request-permission")
            .on_press(request);
        vec![buttons([allow.build(theme)])]
    };
    rows.extend(alerts.refused.as_ref().map(|why| form::refusal(theme, why)));
    rows.push(front);
    rows
}

fn open_settings(app: &mut AppState, _: &mut Tx) {
    let opened = rune_notify::open_settings();
    alerts_refused(app, opened.err().map(Refused::because));
}

fn after(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let hours = shown.settings.reminders.after_hours;
    let mut choices = HOURS.to_vec();
    if !choices.contains(&hours) {
        choices.push(hours);
        choices.sort_unstable();
    }
    let menu = form::Menu {
        key: "remind-after",
        label: "Remind after",
        options: choices
            .iter()
            .map(|hours| (hours.to_string(), counted(*hours as usize, "hour")))
            .collect(),
        current: &hours.to_string(),
        width: 140.0,
        enabled: true,
    };
    menu.build(shown.app, shown.theme, layer, |app, id, tx| {
        if let Ok(hours) = id.parse() {
            change(app, tx, |g: &mut Reminders| g.after_hours = hours);
        }
    })
}

fn alerts_refused(app: &mut AppState, why: Option<Refused>) {
    alerts(app).refused = why;
}

fn request(app: &mut AppState, tx: &mut Tx) {
    if matches!(Outside::of(app), Outside::Demo) {
        let would_have = "ask macOS to let Clawban post notifications";
        alerts_refused(app, Some(Refused::dry_run(would_have)));
        return;
    }
    ask(
        app,
        |say| rune_notify::request_permission(said(say)),
        DECISION,
        tx,
    );
}

fn send_test(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine() else {
        return;
    };
    let posted = engine.ports().notifier.post(&Notification {
        id: "clawban-test".to_owned(),
        title: "Clawban test notification".to_owned(),
        body: "Agent notifications will look like this.".to_owned(),
        target: None,
        card: None,
        sound: true,
    });
    let alerts = alerts(app);
    alerts.is_sent = posted.is_ok();
    alerts.refused = posted.err().map(Refused::because);
    load(app, tx);
}

/// Hands on the answer. Nobody may be waiting for it any more.
fn said(say: mpsc::Sender<Permission>) -> impl FnOnce(Permission) + Send + 'static {
    move |permission| {
        let _ = say.send(permission);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn each_permission_has_its_words() {
        let all = [
            (None, "Checking…", false),
            (Some(Permission::Allowed), "Allowed", true),
            (
                Some(Permission::Provisional),
                "Allowed quietly (provisional)",
                true,
            ),
            (Some(Permission::Denied), "Off", false),
            (Some(Permission::NotDetermined), "Not asked yet", false),
        ];
        for (permission, said, allowed) in all {
            assert_eq!((words(permission), is_allowed(permission)), (said, allowed));
        }
        assert!(footer(Some(Permission::Denied)).contains("System Settings → Notifications"));
        assert!(footer(Some(Permission::NotDetermined)).contains("Request permission"));
        assert!(footer(Some(Permission::Allowed)).contains("needs input"));
    }
}
