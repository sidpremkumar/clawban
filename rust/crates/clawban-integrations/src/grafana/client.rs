//! The requests: data sources, the connection check and queries.

use std::fmt;
use std::sync::Arc;

use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::{Clock, Timestamp};
use serde::{Deserialize, Serialize};
use url::Url;

use super::GrafanaError;
use super::frames::{self, QueryResult};
use crate::http::{HttpClient, Request, Response, quoted};

const PROMETHEUS: &str = "prometheus";
const ALLOWED: [&str; 3] = [
    PROMETHEUS,
    "grafana-clickhouse-datasource",
    "vertamedia-clickhouse-datasource",
];

/// A data source Grafana knows.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Datasource {
    pub uid: String,
    pub name: String,
    /// The plugin behind it, such as `prometheus`.
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub is_default: bool,
}

impl Datasource {
    /// A canvas may read it.
    pub fn is_allowed(&self) -> bool {
        ALLOWED.contains(&self.kind.as_str())
    }
}

/// The user's Grafana.
#[derive(Clone)]
pub struct GrafanaClient {
    base_url: Url,
    token: Redacted<String>,
    http: Arc<dyn HttpClient>,
    clock: Arc<dyn Clock>,
}

impl fmt::Debug for GrafanaClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Not the whole address: it may hold a password.
        f.debug_struct("GrafanaClient")
            .field("host", &self.base_url.host_str())
            .field("token", &self.token)
            .finish_non_exhaustive()
    }
}

impl GrafanaClient {
    /// A client for the Grafana at `address`, as the user typed it.
    pub fn new(
        address: &str,
        secrets: &dyn SecretSource,
        http: Arc<dyn HttpClient>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, GrafanaError> {
        let token = secrets.get(SecretKey::GrafanaToken);
        let token = token.map(|t| t.expose().trim().to_owned());
        let token = token.filter(|t| !t.is_empty());
        Ok(Self {
            base_url: normalized_url(address).ok_or(GrafanaError::NotSetUp)?,
            token: Redacted::new(token.ok_or(GrafanaError::NotSetUp)?),
            http,
            clock,
        })
    }

    /// Every data source, also those a canvas may not read.
    pub fn datasources(&self) -> Result<Vec<Datasource>, GrafanaError> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Row {
            Source(Datasource),
            Unknown(serde::de::IgnoredAny),
        }
        let answer = self.send(Request::get(self.url(&["api", "datasources"])))?;
        let rows: Vec<Row> = answer.json().unwrap_or_default();
        let sources = rows.into_iter().filter_map(|row| match row {
            Row::Source(source) => Some(source),
            Row::Unknown(_) => None,
        });
        Ok(sources.collect())
    }

    /// Checks the connection. Returns the name of the service account's organisation.
    pub fn check(&self) -> Result<String, GrafanaError> {
        #[derive(Deserialize)]
        struct Org {
            name: String,
        }
        let answer = self.send(Request::get(self.url(&["api", "org"])))?;
        Ok(answer
            .json()
            .map_or_else(|| "Grafana".to_owned(), |org: Org| org.name))
    }

    /// The data source with this uid or name, if a canvas may read it.
    pub fn resolve(&self, wanted: &str) -> Result<Datasource, GrafanaError> {
        let all = self.datasources()?;
        let name = wanted.to_lowercase();
        let found = all
            .iter()
            .find(|d| d.uid == wanted)
            .or_else(|| all.iter().find(|d| d.name.to_lowercase() == name));
        match found {
            Some(source) if source.is_allowed() => Ok(source.clone()),
            Some(source) => Err(GrafanaError::NotAllowed {
                name: source.name.clone(),
                kind: source.kind.clone(),
            }),
            None => Err(GrafanaError::NoDatasource {
                wanted: wanted.to_owned(),
                available: all
                    .into_iter()
                    .filter(Datasource::is_allowed)
                    .map(|d| d.name)
                    .collect(),
            }),
        }
    }

    /// Runs `query` over the last `range`, such as `6h`.
    pub fn run(&self, query: &CanvasQuery, range: &str) -> Result<QueryResult, GrafanaError> {
        let source = self.resolve(&query.datasource)?;
        let millis = range_seconds(range) * 1000;
        let ask = if source.kind == PROMETHEUS {
            Ask::Prometheus {
                expr: filled(query.expr.as_deref()).ok_or(GrafanaError::NeedsExpr)?,
                range: true,
                instant: false,
            }
        } else {
            Ask::ClickHouse {
                raw_sql: filled(query.sql.as_deref()).ok_or(GrafanaError::NeedsSql)?,
                // Time series. The plugin falls back to a table when there is no time column.
                format: 1,
                query_type: "timeseries",
            }
        };
        let to = Timestamp::from(self.clock.now()).unix_millis();
        let body = Body {
            queries: [Query {
                ref_id: "A",
                datasource: SourceRef {
                    uid: &source.uid,
                    kind: &source.kind,
                },
                interval_ms: (millis / 120).max(15_000),
                max_data_points: 240,
                ask,
            }],
            from: (to - millis).to_string(),
            to: to.to_string(),
        };
        let body = serde_json::to_vec(&body).unwrap_or_default();
        let url = self.url(&["api", "ds", "query"]);
        let answer = self.send(Request::post(url, "application/json", body))?;
        frames::read(&answer.body, query.legend.as_deref()).map_err(|error| match error {
            GrafanaError::Query(text) => GrafanaError::Query(quoted(&text, self.token.expose())),
            error => error,
        })
    }

    fn url(&self, path: &[&str]) -> Url {
        let mut url = self.base_url.clone();
        // An http address always has a path to add to.
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.pop_if_empty().extend(path);
        }
        url
    }

    fn send(&self, request: Request) -> Result<Response, GrafanaError> {
        #[derive(Deserialize)]
        struct Problem {
            message: String,
        }
        let bearer = format!("Bearer {}", self.token.expose());
        let answer = self.http.send(&request.header("Authorization", bearer))?;
        match answer.status {
            200..=299 => Ok(answer),
            status @ (401 | 403) => Err(GrafanaError::TokenRefused(status)),
            429 => Err(GrafanaError::RateLimited),
            status => {
                let message = answer.json().map(|p: Problem| p.message);
                // A query that fails is an HTTP 400 with the reason where the frames would be.
                let message = message.or_else(|| frames::error(&answer.body));
                Err(GrafanaError::Unavailable {
                    status,
                    message: message.map(|m| quoted(&m, self.token.expose())),
                })
            }
        }
    }
}

#[derive(Serialize)]
struct Body<'a> {
    queries: [Query<'a>; 1],
    from: String,
    to: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Query<'a> {
    ref_id: &'static str,
    datasource: SourceRef<'a>,
    interval_ms: i64,
    max_data_points: u32,
    #[serde(flatten)]
    ask: Ask<'a>,
}

#[derive(Serialize)]
struct SourceRef<'a> {
    uid: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum Ask<'a> {
    Prometheus {
        expr: &'a str,
        range: bool,
        instant: bool,
    },
    ClickHouse {
        raw_sql: &'a str,
        format: u8,
        query_type: &'static str,
    },
}

fn filled(text: Option<&str>) -> Option<&str> {
    text.filter(|t| !t.is_empty())
}

/// The address the user typed, with `https://` when they left it out. `None` when it isn't a web address.
pub fn normalized_url(typed: &str) -> Option<Url> {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() {
        return None;
    }
    let url = if typed.contains("://") {
        Url::parse(typed)
    } else {
        Url::parse(&format!("https://{typed}"))
    };
    let mut url = url.ok()?;
    url.set_query(None);
    url.set_fragment(None);
    (matches!(url.scheme(), "http" | "https") && url.host().is_some()).then_some(url)
}

/// How many seconds a range such as `15m`, `6h`, `7d` or `2w` is: an hour when it can't be read, 90 days at most.
pub fn range_seconds(range: &str) -> i64 {
    const HOUR: i64 = 3600;
    let range = range.trim().to_lowercase();
    let mut number = range.chars();
    let unit = match number.next_back() {
        Some('m') => 60,
        Some('d') => 24 * HOUR,
        Some('w') => 7 * 24 * HOUR,
        _ => HOUR,
    };
    match number.as_str().parse::<i64>() {
        Ok(n) if n > 0 => n.saturating_mul(unit).min(90 * 24 * HOUR),
        _ => HOUR,
    }
}
