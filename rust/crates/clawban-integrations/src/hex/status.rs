//! Hex's line in the list of integrations.

use crate::hex::{HexError, HexProbe};
use crate::http::status::{Level, Service, ServiceStatus};

/// What is known about Hex on this Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection<'a> {
    /// Disabled in Settings.
    Off,
    /// Enabled, and not checked yet.
    Checking,
    /// Enabled, but the `hex` binary wasn't found.
    NotInstalled,
    /// Installed, but Hex.app isn't running.
    NotRunning(Option<&'a str>),
    /// Running, but waiting for permissions or a downloaded speech model.
    NeedsSetup(&'a str),
    /// Running and ready to dictate.
    Connected {
        version: Option<&'a str>,
        model: Option<&'a str>,
    },
    /// Probe failed with another error.
    Failed(&'a str),
}

/// The connection's status.
pub fn status(hex: Connection<'_>) -> ServiceStatus {
    let (level, detail) = match hex {
        Connection::Off => (Level::Off, "Off".to_owned()),
        Connection::Checking => (Level::Busy, "Checking…".to_owned()),
        Connection::NotInstalled => (
            Level::NeedsSetup,
            "Hex wasn't found. Install Hex.app from anoma.ly/hex.".to_owned(),
        ),
        Connection::NotRunning(version) => {
            let detail = match version {
                Some(ver) => format!("Hex {ver} installed, not running. Open Hex.app to dictate."),
                None => "Hex isn't running. Open Hex.app to dictate.".to_owned(),
            };
            (Level::NeedsSetup, detail)
        }
        Connection::NeedsSetup(why) => (Level::NeedsSetup, why.to_owned()),
        Connection::Connected { version, model } => {
            let detail = match (version, model) {
                (Some(ver), Some(model)) => format!("Hex {ver} · {model}"),
                (Some(ver), None) => format!("Connected (Hex {ver})"),
                (None, Some(model)) => format!("Connected · {model}"),
                (None, None) => "Connected".to_owned(),
            };
            (Level::Ok, detail)
        }
        Connection::Failed(why) => (Level::Failing, why.to_owned()),
    };
    ServiceStatus::new(Service::Hex, level, detail)
}

/// Converts a live [`HexProbe`] into a sidebar [`ServiceStatus`].
pub fn from_probe(probe: &HexProbe) -> ServiceStatus {
    match &probe.status {
        Ok(live) if live.is_ready() => status(Connection::Connected {
            version: probe.version.as_deref(),
            model: live.model_label(),
        }),
        Ok(live) if !live.permissions_ready => status(Connection::NeedsSetup(
            "Finish Hex permissions setup in Hex.app.",
        )),
        Ok(live) if !live.model_installed => status(Connection::NeedsSetup(
            "Download a speech model in Hex.app.",
        )),
        Ok(live) => {
            let why = if live.listener_status.trim().is_empty() {
                "Hex listener isn't running."
            } else {
                live.listener_status.as_str()
            };
            status(Connection::NeedsSetup(why))
        }
        Err(HexError::NotInstalled) => status(Connection::NotInstalled),
        Err(HexError::NotRunning) => status(Connection::NotRunning(probe.version.as_deref())),
        Err(HexError::NotReady(why)) => status(Connection::NeedsSetup(why)),
        Err(other) => status(Connection::Failed(&other.to_string())),
    }
}
