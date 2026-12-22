//! Linear's line in the list of integrations.

use clawban_domain::time::Span;

use crate::http::status::{Level, Service, ServiceStatus};

/// What is known about the connection.
#[derive(Clone, Copy, Debug, Default)]
pub struct Connection<'a> {
    /// There is a sign-in or an API key.
    pub is_configured: bool,
    /// A board syncs with Linear, so it has to be connected.
    pub is_needed: bool,
    pub is_syncing: bool,
    /// Why the last sync failed.
    pub error: Option<&'a str>,
    /// How long ago it last synced.
    pub synced: Option<Span>,
}

/// The connection's status.
pub fn status(linear: Connection<'_>) -> ServiceStatus {
    let (level, detail) = match linear {
        Connection {
            is_configured: false,
            is_needed: true,
            ..
        } => (
            Level::NeedsSetup,
            "Sign in to sync your Linear boards.".to_owned(),
        ),
        Connection {
            is_configured: false,
            ..
        } => (Level::Off, "Not set up".to_owned()),
        Connection {
            is_syncing: true, ..
        } => (Level::Busy, "Syncing…".to_owned()),
        Connection {
            error: Some(error), ..
        } => (Level::Failing, error.to_owned()),
        Connection {
            synced: Some(ago), ..
        } if ago < Span::minutes(1) => (Level::Ok, "Synced just now".to_owned()),
        Connection {
            synced: Some(ago), ..
        } => (Level::Ok, format!("Synced {}", ago.ago())),
        _ => (Level::Ok, "Connected".to_owned()),
    };
    ServiceStatus::new(Service::Linear, level, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    // IntegrationStatusTests
    #[test]
    fn linear() {
        let configured = Connection {
            is_configured: true,
            ..Connection::default()
        };
        let needed = Connection {
            is_needed: true,
            ..Connection::default()
        };
        let failed = Connection {
            error: Some("HTTP 500"),
            ..configured
        };
        let synced = |ago| Connection {
            synced: Some(ago),
            ..configured
        };
        assert_eq!(status(Connection::default()).level, Level::Off);
        assert_eq!(status(needed).level, Level::NeedsSetup);
        assert_eq!(status(configured).level, Level::Ok);
        assert_eq!(status(failed).detail, "HTTP 500");
        assert_eq!(status(failed).level, Level::Failing);
        assert_eq!(status(synced(Span::seconds(5))).detail, "Synced just now");
        assert_eq!(status(synced(Span::minutes(5))).detail, "Synced 5m ago");
    }
}
