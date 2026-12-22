//! The bottom of the sidebar: one line for all integrations. A click lists each with its state and a way to its part of
//! the settings.

use clawban_domain::agent_runtime::{RuntimeKind, RuntimeRegistry};
use clawban_domain::secrets::SecretKey;
use clawban_domain::time::Span;
use clawban_engine::ports::{PortError, Secrets};
use clawban_integrations::http::status::{Level, Service, ServiceStatus, summary};
use clawban_integrations::{grafana, linear};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons;
use clawban_kit::ui::status_dot;
use clawban_kit::ui::{Button, Tier};
use clawban_kit::ui::{PopoverTrigger, popover};
use rune::{El, col, el, row};

use super::command::Command;
use super::state::AppState;
use super::views::ring;

const TRIGGER: &str = "integrations";
const LIST_WIDTH: f32 = 320.0;

/// What is known of the services this Mac has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Facts {
    t3_installed: bool,
    rex_enabled: bool,
    rex_installed: bool,
    has_linear: bool,
    needs_linear: bool,
    has_grafana: bool,
}

impl Facts {
    /// Looks at the disk, so not on the UI thread.
    fn gather(
        runtimes: &RuntimeRegistry,
        secrets: &dyn Secrets,
        needs_linear: bool,
    ) -> Result<Self, PortError> {
        let is_installed = |kind| {
            runtimes
                .registered(kind)
                .is_some_and(|runtime| runtime.is_installed())
        };
        let has = |key| secrets.read(key).map(|secret| secret.is_some());
        let (t3_installed, rex_enabled) = (is_installed(RuntimeKind::T3), runtimes.rex_enabled);
        Ok(Self {
            t3_installed,
            rex_enabled,
            // Rex isn't looked for on a Mac that doesn't use it.
            rex_installed: rex_enabled && is_installed(RuntimeKind::Rex),
            has_linear: has(SecretKey::LinearApiKey)? || has(SecretKey::LinearOAuthTokens)?,
            needs_linear,
            has_grafana: has(SecretKey::GrafanaToken)?,
        })
    }

    fn statuses(self) -> Vec<ServiceStatus> {
        let t3 = if self.t3_installed {
            ServiceStatus::new(
                Service::T3,
                Level::NeedsSetup,
                "Clawban can see threads but can't settle or rename them until you connect it.",
            )
        } else {
            ServiceStatus::new(
                Service::T3,
                Level::NeedsSetup,
                "The T3 Code CLI wasn't found (~/.t3/bin/t3).",
            )
        };
        let rex = if self.rex_installed {
            ServiceStatus::new(Service::Rex, Level::Busy, "Checking…")
        } else {
            ServiceStatus::new(
                Service::Rex,
                Level::Failing,
                "Rex CLI wasn't found in trusted directories.",
            )
        };
        let linear = linear::status::status(linear::status::Connection {
            is_configured: self.has_linear,
            is_needed: self.needs_linear,
            is_syncing: false,
            error: None,
            synced: None,
        });
        let grafana = if self.has_grafana {
            grafana::status::status(grafana::status::Connection::Checking)
        } else {
            grafana::status::status(grafana::status::Connection::NotSetUp)
        };
        let t3 = (self.t3_installed || !self.rex_enabled).then_some(t3);
        let rex = self.rex_enabled.then_some(rex);
        t3.into_iter().chain(rex).chain([linear, grafana]).collect()
    }
}

/// The demo's services, all well.
fn demo() -> Vec<ServiceStatus> {
    let linear = linear::status::status(linear::status::Connection {
        is_configured: true,
        is_needed: true,
        is_syncing: false,
        error: None,
        synced: Some(Span::minutes(2)),
    });
    vec![
        ServiceStatus::new(Service::T3, Level::Ok, "Connected"),
        linear,
        grafana::status::status(grafana::status::Connection::NotSetUp),
    ]
}

const fn short_name(service: Service) -> &'static str {
    match service {
        Service::T3 => "T3",
        other => other.name(),
    }
}

fn level_color(theme: &Theme, level: Level) -> ThemeColor {
    match level {
        Level::Off | Level::Busy => theme.p.sidebar_muted,
        Level::Ok => theme.p.green,
        Level::NeedsSetup => theme.p.amber,
        Level::Failing => theme.p.red,
    }
}

impl AppState {
    /// Finds out how the services are, off the UI thread.
    pub fn refresh_integrations(&mut self) {
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        if self.place.is_demo() {
            self.integrations = demo();
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let secrets = engine.ports().secrets.clone();
        let looked = rune::task::spawn("clawban-integrations", move || {
            let needs_linear = engine.view().has_linear_boards();
            let facts = Facts::gather(&engine.runtimes(), &*secrets, needs_linear);
            handle.update(move |app, tx| {
                match facts {
                    Ok(facts) => app.integrations = facts.statuses(),
                    // What was known before stays: a file that can't be read doesn't mean there are no keys.
                    Err(why) => app.warn(format!("Your saved keys couldn't be read: {why}"), tx),
                }
                app.settle(tx);
            });
        });
        if let Err(why) = looked {
            eprintln!("can't look at the integrations: {why}");
        }
    }
}

pub fn footer(app: &AppState, theme: &Theme, layer: &mut Vec<El>) -> El {
    let p = &theme.p;
    let (said, _) = summary(&app.integrations);
    let shown = app
        .integrations
        .iter()
        .filter(|s| s.service != Service::Grafana || s.level != Level::Off);
    let services = shown.enumerate().flat_map(|(index, status)| {
        let is_wanting = status.level >= Level::NeedsSetup;
        let color = if is_wanting {
            p.sidebar_text
        } else {
            p.sidebar_muted
        };
        let dot = theme.text("·", TypeRole::Micro, p.sidebar_muted);
        let name = theme.text(short_name(status.service), TypeRole::Micro, color);
        let pair = row()
            .center_y()
            .gap(4.0)
            .child(name)
            .child(status_dot(level_color(theme, status.level), 6.0));
        (index > 0).then_some(dot).into_iter().chain([pair])
    });
    let line = ring(theme, row())
        .key(TRIGGER)
        .role("button")
        .label(format!("Integrations: {said}"))
        .help(format!("Integrations · {said}"))
        .expanded(app.sidebar.integrations_open)
        .focusable(true)
        .press_on_return()
        .grow(1.0)
        .center_y()
        .gap(5.0)
        .px(6.0)
        .min_h(theme.t.scaled(22.0))
        .radius(radius::SM)
        .hover_fill(p.sidebar_row_hover.color())
        .on_press(|app: &mut AppState| {
            app.sidebar.integrations_open = !app.sidebar.integrations_open;
            app.refresh_integrations();
        })
        .children(services.map(El::a11y_hidden));
    let line = popover(
        theme,
        PopoverTrigger {
            key: "integrations-list",
            label: "Integrations",
            open: app.sidebar.integrations_open,
            button: line,
        },
        || list(app, theme),
        |app: &mut AppState, _| app.sidebar.integrations_open = false,
        layer,
    )
    // Hidden with the sidebar, it is closed: an open one keeps clicks from the pages.
    .on_unmount(|app: &mut AppState, _| app.sidebar.integrations_open = false);
    let settings = Button::icon(&icons::GEAR, "Open Settings")
        .help("Settings (⌘,)")
        .key("open-settings")
        .on_press(|app: &mut AppState, tx| app.run(Command::Settings(None), tx));
    col()
        .w_full()
        .shrink_by(0.0)
        .child(el().w_full().h(1.0).fill(p.sidebar_border.color()))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(4.0)
                .px(6.0)
                .min_h(theme.t.scaled(28.0))
                .child(el().grow(1.0).child(line))
                .child(settings.build(theme)),
        )
}

fn list(app: &AppState, theme: &Theme) -> El {
    let p = &theme.p;
    let title = theme
        .strong("Integrations", TypeRole::Body, p.text)
        .role("heading");
    let rows = app.integrations.iter().flat_map(|status| {
        let line = el().w_full().h(1.0).fill(p.hairline.color());
        [line, service_row(theme, status)]
    });
    col()
        .w(LIST_WIDTH)
        .child(row().px(12.0).py(9.0).child(title))
        .children(rows)
}

fn service_row(theme: &Theme, status: &ServiceStatus) -> El {
    let p = &theme.p;
    let service = status.service;
    let name = service.name();
    let words = col()
        .shrink()
        .grow(1.0)
        .gap(2.0)
        .child(theme.styled(name, theme.t.font_weight(TypeRole::Body, SEMIBOLD), p.text))
        .child(
            theme
                .text(&status.detail, TypeRole::Meta, p.text_dim)
                .wrap(),
        );
    let button = match status.level {
        Level::Ok | Level::Busy | Level::Failing => {
            Button::icon(&icons::GEAR, format!("{name} settings"))
        }
        Level::NeedsSetup => Button::primary("Set Up…").help(format!("Set up {name}")),
        Level::Off => Button::secondary("Set Up…")
            .tier(Tier::Secondary)
            .help(format!("Set up {name}")),
    };
    let button = button
        .key(format!("fix-{name}"))
        .on_press(move |app: &mut AppState, tx| app.fix(service, tx));
    row()
        .key(name)
        .items_start()
        .gap(9.0)
        .px(12.0)
        .py(9.0)
        .child(
            el().pt(4.5)
                .child(status_dot(level_color(theme, status.level), 7.0)),
        )
        .child(words)
        .child(button.build(theme))
}

#[cfg(test)]
mod tests {
    use clawban_engine::ports::fakes::FakeSecrets;

    use super::*;

    fn services(facts: Facts) -> Vec<(Service, Level)> {
        let all = facts.statuses();
        all.into_iter().map(|s| (s.service, s.level)).collect()
    }

    #[test]
    fn a_mac_without_rex_lists_t3_linear_and_grafana() {
        let facts = Facts {
            t3_installed: true,
            ..Facts::default()
        };
        assert_eq!(
            services(facts),
            [
                (Service::T3, Level::NeedsSetup),
                (Service::Linear, Level::Off),
                (Service::Grafana, Level::Off),
            ]
        );
    }

    #[test]
    fn t3_is_left_out_where_only_rex_is_used() {
        let facts = Facts {
            rex_enabled: true,
            needs_linear: true,
            ..Facts::default()
        };
        assert_eq!(
            services(facts),
            [
                (Service::Rex, Level::Failing),
                (Service::Linear, Level::NeedsSetup),
                (Service::Grafana, Level::Off),
            ]
        );
    }

    #[test]
    fn the_keys_come_from_the_ports() {
        let secrets = FakeSecrets::default();
        let has = |secrets: &FakeSecrets| {
            let facts = Facts::gather(&RuntimeRegistry::default(), secrets, true).unwrap();
            (facts.has_linear, facts.has_grafana)
        };
        assert_eq!(has(&secrets), (false, false));
        secrets.set(SecretKey::LinearOAuthTokens, "tokens");
        assert_eq!(has(&secrets), (true, false));
        secrets.set(SecretKey::GrafanaToken, "token");
        assert_eq!(has(&secrets), (true, true));
    }
}
