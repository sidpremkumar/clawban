//! What is known of the services, and what the list says about it.

use clawban_domain::agent_runtime::{RuntimeKind, RuntimeRegistry};
use clawban_domain::secrets::SecretKey;
use clawban_domain::time::{Span, Timestamp};
use clawban_engine::monitor::{Health, Reach};
use clawban_engine::ports::{PortError, Secrets};
use clawban_engine::query::View;
use clawban_integrations::hex::HexProbe;
use clawban_integrations::http::status::{Level, Service, ServiceStatus};
use clawban_integrations::t3::server::Connection;
use clawban_integrations::{grafana, hex, linear};

use crate::screens::settings::services::Control;

/// What is found out by looking: at the disk, and at the services themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub t3_installed: bool,
    /// Whether T3 lets Clawban change threads. `None` until it was asked.
    pub t3: Option<Control>,
    pub rex_enabled: bool,
    pub rex_installed: bool,
    /// Whether Rex answered. `None` until it was asked.
    pub rex_answers: Option<bool>,
    pub has_linear: bool,
    pub has_grafana: bool,
    /// The organisation Grafana answered for, or why it didn't. `None` until it was asked.
    pub grafana: Option<Result<String, String>>,
    pub hex_enabled: bool,
    /// What `hex status --json` answered. `None` until it was asked.
    pub hex: Option<HexProbe>,
}

/// What the engine knows at any moment, so nobody has to look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub health: Health,
    pub needs_linear: bool,
    pub is_syncing: bool,
    /// Why Linear's last sync of a board failed.
    pub linear_error: Option<String>,
    pub linear_synced: Option<Timestamp>,
}

impl Known {
    pub fn of(view: &View, health: Health, is_syncing: bool) -> Self {
        let links = || view.boards().into_iter().filter_map(|b| b.linear.as_ref());
        Self {
            health,
            needs_linear: view.has_linear_boards(),
            is_syncing,
            linear_error: links().find_map(|link| link.last_sync_error.clone()),
            linear_synced: links().filter_map(|link| link.last_synced_at).max(),
        }
    }
}

impl Facts {
    /// What the disk says. Off the UI thread, please.
    pub fn gather(runtimes: &RuntimeRegistry, secrets: &dyn Secrets) -> Result<Self, PortError> {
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
            // Rex isn't looked for on a Mac that has T3 and doesn't use Rex.
            rex_installed: (rex_enabled || !t3_installed) && is_installed(RuntimeKind::Rex),
            has_linear: has(SecretKey::LinearApiKey)? || has(SecretKey::LinearOAuthTokens)?,
            has_grafana: has(SecretKey::GrafanaToken)?,
            ..Self::default()
        })
    }

    /// These, with the services' answers from `before` until there are new ones.
    pub fn answered_as(self, before: Self) -> Self {
        Self {
            t3: before.t3,
            rex_answers: before.rex_answers,
            grafana: before.grafana,
            hex: before.hex,
            ..self
        }
    }

    /// Whether Rex is what this Mac has to run agents in.
    pub const fn has_only_rex(&self) -> bool {
        !self.t3_installed && self.rex_installed
    }

    /// Whether to offer Rex: it is here, unused, and there is no T3 to run agents in.
    pub const fn offers_rex(&self) -> bool {
        !self.rex_enabled && self.has_only_rex()
    }

    /// The services this Mac has, each with how it goes.
    pub fn statuses(&self, known: &Known, now: Timestamp) -> Vec<ServiceStatus> {
        let linear = linear::status::status(linear::status::Connection {
            is_configured: self.has_linear,
            is_needed: known.needs_linear,
            is_syncing: known.is_syncing,
            error: known.linear_error.as_deref(),
            synced: known.linear_synced.map(|at| now.since(at)),
        });
        let grafana = grafana::status::status(match &self.grafana {
            _ if !self.has_grafana => grafana::status::Connection::NotSetUp,
            None => grafana::status::Connection::Checking,
            Some(Ok(organisation)) => grafana::status::Connection::Connected(organisation),
            Some(Err(why)) => grafana::status::Connection::Failed(why),
        });
        let t3 = (self.t3_installed || !self.rex_enabled).then(|| self.t3(&known.health.t3));
        let rex = self.rex_enabled.then(|| self.rex(&known.health.rex));
        let hex = self.hex_enabled.then(|| self.hex_status());
        t3.into_iter()
            .chain(rex)
            .chain([linear, grafana])
            .chain(hex)
            .collect()
    }

    fn hex_status(&self) -> ServiceStatus {
        match &self.hex {
            Some(probe) => hex::status::from_probe(probe),
            None => hex::status::status(hex::status::Connection::Checking),
        }
    }

    /// T3 is connected only when Clawban can change threads too, which takes more than seeing them.
    fn t3(&self, health: &Reach) -> ServiceStatus {
        let (level, detail) = match self.t3 {
            _ if !self.t3_installed => (
                Level::NeedsSetup,
                "The T3 Code CLI wasn't found (~/.t3/bin/t3).",
            ),
            Some(Control::Known(Connection::NotRunning)) => (Level::Failing, NO_T3),
            _ if matches!(health, Reach::Silent(_)) => (Level::Failing, NO_T3),
            Some(Control::Known(Connection::NotConnected)) => (
                Level::NeedsSetup,
                "Clawban can see threads but can't settle or rename them until you connect it.",
            ),
            Some(Control::Known(Connection::Connected)) => (Level::Ok, "Connected"),
            Some(Control::Known(other)) => (Level::Failing, other.label()),
            Some(Control::NotAsked) => (Level::Ok, Control::NOT_ASKED),
            None | Some(Control::Unavailable) => (Level::Busy, "Checking…"),
        };
        ServiceStatus::new(Service::T3, level, detail)
    }

    fn rex(&self, health: &Reach) -> ServiceStatus {
        let answers = match health {
            Reach::NotAsked => self.rex_answers,
            Reach::Answers => Some(true),
            Reach::Silent(_) => Some(false),
        };
        let (level, detail) = match answers {
            _ if !self.rex_installed => (
                Level::Failing,
                "Rex CLI wasn't found in trusted directories.",
            ),
            Some(true) => (Level::Ok, "Connected"),
            Some(false) => (
                Level::Failing,
                "Rex server not reachable. Open Rex.app or start an agent.",
            ),
            None => (Level::Busy, "Checking…"),
        };
        ServiceStatus::new(Service::Rex, level, detail)
    }
}

const NO_T3: &str = "Not reachable. Is T3 Code running?";

/// The demo's services, all well.
pub fn demo() -> Vec<ServiceStatus> {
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

#[cfg(test)]
mod tests {
    use clawban_engine::ports::fakes::FakeSecrets;

    use super::*;

    const NOW: Timestamp = Timestamp::from_unix(10_000);

    fn services(facts: &Facts, known: &Known) -> Vec<(Service, Level)> {
        let all = facts.statuses(known, NOW);
        all.into_iter().map(|s| (s.service, s.level)).collect()
    }

    fn one(facts: &Facts, known: &Known, service: Service) -> (Level, String) {
        let all = facts.statuses(known, NOW);
        let status = all.into_iter().find(|s| s.service == service).unwrap();
        (status.level, status.detail)
    }

    fn with_t3(t3: Option<Control>) -> Facts {
        Facts {
            t3_installed: true,
            t3,
            ..Facts::default()
        }
    }

    // OnboardingAndImportRexTests
    #[test]
    fn a_mac_without_rex_lists_t3_linear_and_grafana() {
        assert_eq!(
            services(&with_t3(None), &Known::default()),
            [
                (Service::T3, Level::Busy),
                (Service::Linear, Level::Off),
                (Service::Grafana, Level::Off),
            ]
        );
    }

    #[test]
    fn t3_is_left_out_where_only_rex_is_used() {
        let facts = Facts {
            rex_enabled: true,
            ..Facts::default()
        };
        let known = Known {
            needs_linear: true,
            ..Known::default()
        };
        assert_eq!(
            services(&facts, &known),
            [
                (Service::Rex, Level::Failing),
                (Service::Linear, Level::NeedsSetup),
                (Service::Grafana, Level::Off),
            ]
        );
    }

    #[test]
    fn t3_is_connected_only_when_threads_can_be_changed() {
        let said = |connection| {
            let facts = with_t3(Some(Control::Known(connection)));
            one(&facts, &Known::default(), Service::T3)
        };
        assert_eq!(
            said(Connection::Connected),
            (Level::Ok, "Connected".to_owned())
        );
        assert_eq!(said(Connection::NotConnected).0, Level::NeedsSetup);
        assert_eq!(said(Connection::NotRunning).1, NO_T3);
        for refused in [Connection::TokenRejected, Connection::ReadOnly] {
            assert_eq!(said(refused), (Level::Failing, refused.label().to_owned()));
        }
        // It worked when it was asked, and has stopped since.
        let silent = Known {
            health: Health {
                t3: Reach::Silent("gone".to_owned()),
                ..Health::default()
            },
            ..Known::default()
        };
        let facts = with_t3(Some(Control::Known(Connection::Connected)));
        assert_eq!(one(&facts, &silent, Service::T3).1, NO_T3);
        let dry_run = with_t3(Some(Control::NotAsked));
        assert_eq!(one(&dry_run, &Known::default(), Service::T3).0, Level::Ok);
    }

    #[test]
    fn rex_goes_by_its_agents_and_by_a_question_when_there_are_none() {
        let rex = |rex_answers, rex| {
            let facts = Facts {
                rex_enabled: true,
                rex_installed: true,
                rex_answers,
                ..Facts::default()
            };
            let health = Health {
                rex,
                ..Health::default()
            };
            let known = Known {
                health,
                ..Known::default()
            };
            one(&facts, &known, Service::Rex).0
        };
        assert_eq!(rex(None, Reach::NotAsked), Level::Busy);
        assert_eq!(rex(Some(true), Reach::NotAsked), Level::Ok);
        assert_eq!(rex(Some(false), Reach::NotAsked), Level::Failing);
        assert_eq!(rex(Some(false), Reach::Answers), Level::Ok);
        assert_eq!(
            rex(Some(true), Reach::Silent(String::new())),
            Level::Failing
        );
    }

    #[test]
    fn linear_and_grafana_say_how_it_went() {
        let mut facts = Facts {
            has_linear: true,
            has_grafana: true,
            ..Facts::default()
        };
        let mut known = Known {
            linear_synced: Some(NOW - Span::minutes(5)),
            ..Known::default()
        };
        assert_eq!(one(&facts, &known, Service::Linear).1, "Synced 5m ago");
        known.linear_error = Some("HTTP 500".to_owned());
        let failed = (Level::Failing, "HTTP 500".to_owned());
        assert_eq!(one(&facts, &known, Service::Linear), failed);
        known.is_syncing = true;
        assert_eq!(one(&facts, &known, Service::Linear).0, Level::Busy);

        assert_eq!(one(&facts, &known, Service::Grafana).0, Level::Busy);
        facts.grafana = Some(Ok("Acme".to_owned()));
        assert_eq!(one(&facts, &known, Service::Grafana).1, "Connected to Acme");
        facts.grafana = Some(Err("HTTP 401".to_owned()));
        let refused = (Level::Failing, "HTTP 401".to_owned());
        assert_eq!(one(&facts, &known, Service::Grafana), refused);
    }

    #[test]
    fn rex_is_offered_only_where_there_is_no_t3_and_it_is_off() {
        let offers = |t3_installed, rex_enabled, rex_installed| {
            let facts = Facts {
                t3_installed,
                rex_enabled,
                rex_installed,
                ..Facts::default()
            };
            facts.offers_rex()
        };
        assert!(offers(false, false, true));
        assert!(!offers(true, false, true));
        assert!(!offers(false, true, true));
        assert!(!offers(false, false, false));
    }

    #[test]
    fn the_keys_come_from_the_ports() {
        let secrets = FakeSecrets::default();
        let has = |secrets: &FakeSecrets| {
            let facts = Facts::gather(&RuntimeRegistry::default(), secrets).unwrap();
            (facts.has_linear, facts.has_grafana)
        };
        assert_eq!(has(&secrets), (false, false));
        secrets.set(SecretKey::LinearOAuthTokens, "tokens");
        assert_eq!(has(&secrets), (true, false));
        secrets.set(SecretKey::GrafanaToken, "token");
        assert_eq!(has(&secrets), (true, true));
    }

    #[test]
    fn hex_appears_in_integrations_only_when_enabled() {
        let off = Facts {
            t3_installed: true,
            hex_enabled: false,
            ..Facts::default()
        };
        assert!(
            !off.statuses(&Known::default(), NOW)
                .iter()
                .any(|s| s.service == Service::Hex)
        );

        let on = Facts {
            t3_installed: true,
            hex_enabled: true,
            hex: Some(clawban_integrations::hex::HexProbe {
                binary: Some("/opt/homebrew/bin/hex".into()),
                version: Some("3.9.1".to_owned()),
                status: Ok(clawban_integrations::hex::HexStatus {
                    app_version: Some("3.9.1".to_owned()),
                    listener_running: true,
                    listener_status: "Listening".to_owned(),
                    capture_state: "idle".to_owned(),
                    meetings_enabled: true,
                    permissions_ready: true,
                    model_id: Some("parakeet_v3".to_owned()),
                    model_name: Some("Parakeet v3".to_owned()),
                    model_installed: true,
                }),
            }),
            ..Facts::default()
        };
        assert_eq!(
            one(&on, &Known::default(), Service::Hex),
            (Level::Ok, "Hex 3.9.1 · Parakeet v3".to_owned())
        );
    }
}
