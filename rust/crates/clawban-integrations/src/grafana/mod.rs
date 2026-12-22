//! Grafana as a data source for canvases.
//!
//! Queries go through Grafana's `/api/ds/query` with the user's service-account token. Only metrics and ClickHouse
//! are read: other data sources (logs, SQL databases) can hold sensitive rows.

mod client;
pub mod frames;
pub mod status;

use crate::http::HttpError;
pub use client::{Datasource, GrafanaClient, normalized_url, range_seconds};
pub use frames::QueryResult;

/// Why Grafana gave no answer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GrafanaError {
    #[error(
        "Grafana isn't set up. Add its URL and a service-account token in Clawban → Settings → Grafana."
    )]
    NotSetUp,
    #[error("Grafana refused the token (HTTP {0}). Check the service-account token in Settings.")]
    TokenRefused(u16),
    #[error("Grafana is getting too many requests. Try again later.")]
    RateLimited,
    #[error("Grafana answered HTTP {status}{}", detail(message.as_deref()))]
    Unavailable {
        status: u16,
        /// Grafana's own words.
        message: Option<String>,
    },
    #[error("No Grafana datasource \"{wanted}\". Available: {}.", available.join(", "))]
    NoDatasource {
        wanted: String,
        /// The names a canvas may use.
        available: Vec<String>,
    },
    #[error(
        "Datasource \"{name}\" is a {kind} datasource. Canvases may only read Prometheus and ClickHouse."
    )]
    NotAllowed { name: String, kind: String },
    #[error("A Prometheus query needs `expr`.")]
    NeedsExpr,
    #[error("A ClickHouse query needs `sql`.")]
    NeedsSql,
    /// The data source turned the query down; the text is its own.
    #[error("{0}")]
    Query(String),
    #[error("Grafana returned no results.")]
    NoResults,
    #[error("Grafana can't be reached: {0}.")]
    Http(#[from] HttpError),
}

fn detail(message: Option<&str>) -> String {
    message.map_or_else(|| ".".to_owned(), |m| format!(": {m}"))
}

#[cfg(test)]
mod tests;
