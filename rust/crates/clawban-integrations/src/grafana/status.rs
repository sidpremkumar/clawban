//! Grafana's line in the list of integrations.

use crate::http::status::{Level, Service, ServiceStatus};

/// What is known about the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection<'a> {
    /// No address or token.
    NotSetUp,
    /// Saved, and not checked yet.
    Checking,
    /// The organisation it answered for.
    Connected(&'a str),
    Failed(&'a str),
}

/// The connection's status.
pub fn status(grafana: Connection<'_>) -> ServiceStatus {
    let (level, detail) = match grafana {
        Connection::NotSetUp => (Level::Off, "Not set up".to_owned()),
        Connection::Checking => (Level::Busy, "Checking…".to_owned()),
        Connection::Connected(org) => (Level::Ok, format!("Connected to {org}")),
        Connection::Failed(why) => (Level::Failing, why.to_owned()),
    };
    ServiceStatus::new(Service::Grafana, level, detail)
}
