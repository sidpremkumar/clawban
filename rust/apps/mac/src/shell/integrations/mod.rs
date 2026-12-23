//! The bottom of the sidebar: one line for all integrations. A click lists each with its state and a way to its part of
//! the settings.

mod facts;
pub mod scenes;
#[cfg(test)]
mod tests;

use std::time::Duration;

use clawban_engine::engine::Engine;
use clawban_engine::ports::PortError;
use clawban_integrations::http::status::{Level, Service, ServiceStatus, summary};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::status_dot;
use clawban_kit::ui::{Button, Tier};
use clawban_kit::ui::{PopoverTrigger, popover};
use rune::{El, Tx, col, el, row};

use self::facts::{Facts, Known};
use super::command::Command;
use super::route::ImportSource;
use super::state::AppState;
use super::views::ring;
use crate::repeat::repeat;
use crate::screens::settings::outside::Outside;

const TRIGGER: &str = "integrations";
const LIST_WIDTH: f32 = 320.0;

/// What a look is called where panics are written down.
const LOOK: &str = "a look at the integrations";
/// How often the services are asked again while nobody opens the list.
const LOOK_EVERY: Duration = Duration::from_secs(5 * 60);

/// What was found out about the services so far.
#[derive(Debug, Default)]
pub struct Looked {
    facts: Option<Facts>,
    is_looking: bool,
    /// Something changed during the look, so it is made again.
    again: bool,
    /// A look was due while the window couldn't be seen.
    is_due: bool,
    /// How many looks were made.
    #[cfg(test)]
    pub looks: usize,
    /// The settings that the answers depend on, as they were then.
    with: Option<(bool, String, bool)>,
}

fn rex_offer(theme: &Theme) -> El {
    let p = &theme.p;
    let words = theme.text("Rex detected · Enable…", TypeRole::Meta, p.sidebar_text);
    let line = ring(theme, row())
        .key("rex-offer")
        .role("button")
        .label("Rex detected. Enable Rex Runtime.")
        .help(
            "Rex is installed on this Mac. Click to enable Rex Runtime and import active sessions.",
        )
        .focusable(true)
        .press_on_return()
        .w_full()
        .center_y()
        .gap(6.0)
        .px(8.0)
        .py(4.0)
        .radius(radius::MD)
        .fill(p.sidebar_row_hover.faded(0.6))
        .hover_fill(p.sidebar_row_hover.color())
        .on_press(|app: &mut AppState, tx: &mut Tx| app.open_rex_offer(tx))
        .child(status_dot(p.accent, 6.0))
        .child(el().grow(1.0).min_w(0.0).child(words).a11y_hidden())
        .child(glyph(
            theme,
            &icons::CHEVRON_RIGHT,
            TypeRole::Micro,
            p.sidebar_muted,
        ));
    el().w_full().px(6.0).pt(5.0).child(line)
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
    /// Whether to offer Rex on this Mac.
    pub fn offers_rex(&self) -> bool {
        self.looked.facts.as_ref().is_some_and(Facts::offers_rex)
    }

    /// Whether Rex is what this Mac has to run agents in.
    pub fn has_only_rex(&self) -> bool {
        self.looked.facts.as_ref().is_some_and(Facts::has_only_rex)
    }

    /// Opens the sheet that turns Rex on and imports what runs there.
    pub fn open_rex_offer(&mut self, tx: &mut Tx) {
        self.sidebar.integrations_open = false;
        self.import(ImportSource::Rex, None, tx);
    }

    /// Asks the services how they are, off the UI thread. While the window can't be seen it waits until it can.
    pub fn refresh_integrations(&mut self) {
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        self.looked.is_due = !self.is_visible;
        if self.looked.is_due {
            return;
        }
        #[cfg(test)]
        {
            self.looked.looks += 1;
        }
        if self.place.is_demo() {
            self.integrations = facts::demo();
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.looked.with = Some(self.looks_with());
        if std::mem::replace(&mut self.looked.is_looking, true) {
            self.looked.again = true;
            return;
        }
        let outside = Outside::of(self);
        let looked = (self.background)(Box::new(move || {
            let care = engine.care();
            let hex_enabled = engine.settings().hex.enabled;
            let gather = || {
                Facts::gather(&engine.runtimes(), &*engine.ports().secrets).map(|mut facts| {
                    facts.hex_enabled = hex_enabled;
                    facts
                })
            };
            let found = care.once(LOOK, gather);
            // The disk's part first: what follows waits for the services.
            if let Some(first) = found.clone() {
                handle.update(move |app, tx| app.found_integrations(first, tx));
            }
            let facts = found.and_then(Result::ok);
            let asked = facts.and_then(|facts| care.once(LOOK, || ask(facts, &engine, &outside)));
            // Also after a panic: the look is over, and what was known before stays.
            handle.update(move |app, tx| {
                app.looked.is_looking = false;
                if let Some(facts) = asked {
                    app.looked.facts = Some(facts);
                    app.integrations_changed();
                    app.settle(tx);
                }
                if std::mem::take(&mut app.looked.again) {
                    app.refresh_integrations();
                }
            });
        }));
        if let Err(why) = looked {
            self.looked.is_looking = false;
            eprintln!("can't look at the integrations: {why}");
        }
    }

    fn found_integrations(&mut self, found: Result<Facts, PortError>, tx: &mut Tx) {
        match found {
            Ok(facts) => {
                let before = self.looked.facts.take().unwrap_or_default();
                self.looked.facts = Some(facts.answered_as(before));
            }
            // What was known before stays: a file that can't be read doesn't mean there are no keys.
            Err(why) => self.warn(format!("Your saved keys couldn't be read: {why}"), tx),
        }
        self.integrations_changed();
        self.settle(tx);
    }

    /// Brings the line up to date with what the engine knows, without asking anyone.
    pub fn integrations_changed(&mut self) {
        let (Some(facts), Some(engine), Some(view)) =
            (&self.looked.facts, self.engine(), self.view())
        else {
            return;
        };
        let health = engine.services().map(|desk| desk.monitor.health());
        let known = Known::of(&view, health.unwrap_or_default(), self.is_syncing());
        self.integrations = facts.statuses(&known, self.now());
    }

    /// The window can be seen again: makes the look that was due meanwhile.
    pub fn integrations_shown(&mut self) {
        if self.looked.is_due {
            self.refresh_integrations();
        }
    }

    /// Asks again when a setting changed that the answers depend on.
    pub fn integrations_follow_settings(&mut self) {
        if self.looked.with.as_ref() != Some(&self.looks_with()) {
            self.refresh_integrations();
        }
    }

    fn looks_with(&self) -> (bool, String, bool) {
        let settings = self.settings();
        (
            settings.rex.enabled,
            settings.grafana.url.clone(),
            settings.hex.enabled,
        )
    }

    /// Asks again every few minutes from here on.
    pub fn watch_integrations(&self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let look = move || handle.update(|app, _| app.refresh_integrations());
        if let Err(why) = repeat(
            &self.care(),
            "looking at the integrations",
            LOOK_EVERY,
            look,
        ) {
            eprintln!("can't keep looking at the integrations: {why}");
        }
    }
}

/// Asks each service that is set up, and waits for the answers.
fn ask(mut facts: Facts, engine: &Engine, outside: &Outside) -> Facts {
    if facts.t3_installed {
        facts.t3 = Some(outside.t3_control(engine));
    }
    if facts.rex_enabled && facts.rex_installed {
        facts.rex_answers = Some(outside.panes().is_ok());
    }
    let address = engine.settings().grafana.url.clone();
    facts.has_grafana &= !address.trim().is_empty();
    if facts.has_grafana {
        let organisation = outside.grafana_organisation(engine, &address);
        facts.grafana = Some(organisation.map_err(|why| why.words().to_owned()));
    }
    if facts.hex_enabled {
        facts.hex = Some(outside.probe_hex());
    }
    facts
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
        .children(app.offers_rex().then(|| rex_offer(theme)))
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
