use std::sync::Arc;

use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::secrets::SecretKey;
use serde_json::{Value, json};

use super::status::{Connection, status};
use super::*;
use crate::http::fake::{FakeHttp, response};
use crate::http::status::Level;
use crate::linear::fixtures::{Secrets, TestClock, now};

const TOKEN: &str = "sekret-token";
const SOURCES: &str = include_str!("../../fixtures/grafana/datasources.json");
const SERIES: &str = include_str!("../../fixtures/grafana/time_series.json");
const TABLE: &str = include_str!("../../fixtures/grafana/table.json");
const ERROR: &str = include_str!("../../fixtures/grafana/query_error.json");

fn client(http: &Arc<FakeHttp>) -> GrafanaClient {
    let secrets = Secrets(vec![(SecretKey::GrafanaToken, TOKEN.to_owned())]);
    GrafanaClient::new(
        "g.example.com/grafana/",
        &secrets,
        http.clone(),
        TestClock::still(),
    )
    .unwrap()
}

/// A Grafana that has the sample's data sources and answers every query with `status` and `body`.
fn grafana(status: u16, body: &'static str) -> Arc<FakeHttp> {
    FakeHttp::new(move |request| {
        Ok(match request.url.path() {
            "/grafana/api/datasources" => response(200, SOURCES),
            "/grafana/api/ds/query" => response(status, body),
            path => panic!("nothing at {path}"),
        })
    })
}

fn query(datasource: &str, expr: Option<&str>, sql: Option<&str>) -> CanvasQuery {
    CanvasQuery {
        datasource: datasource.to_owned(),
        expr: expr.map(str::to_owned),
        sql: sql.map(str::to_owned),
        legend: None,
    }
}

#[test]
fn an_address_is_completed_and_a_range_is_read() {
    let url = |typed| normalized_url(typed).map(|u| u.to_string());
    assert_eq!(
        url("grafana.example.com/").as_deref(),
        Some("https://grafana.example.com/")
    );
    assert_eq!(
        url(" http://localhost:3000 ").as_deref(),
        Some("http://localhost:3000/")
    );
    assert_eq!(url("  "), None);
    assert_eq!(url("ftp://x"), None);
    assert_eq!(range_seconds("15m"), 900);
    assert_eq!(range_seconds("6h"), 21_600);
    assert_eq!(range_seconds("7d"), 604_800);
    assert_eq!(range_seconds("nonsense"), 3600);
    assert_eq!(range_seconds("9999999999999999w"), 90 * 86_400);
    assert_eq!(range_seconds("-3h"), 3600);
    assert_eq!(range_seconds(""), 3600);
}

#[test]
fn series_share_one_time_line() {
    let read = |legend| frames::read(SERIES.as_bytes(), legend).unwrap();
    let result = read(None);
    assert_eq!(result.columns(), ["time", "api", "web"]);
    let QueryResult::TimeSeries { rows, .. } = &result else {
        panic!("a table");
    };
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].time, 1000);
    assert_eq!(
        rows[0].values,
        [Some(1.0), None],
        "web has no point at 1000"
    );
    assert_eq!(rows[2].values, [Some(3.0), Some(20.0)]);
    let named = read(Some("pods in {{ns}}"));
    assert_eq!(named.columns(), ["time", "pods in api", "pods in web"]);
}

/// The shape a canvas page reads.
#[test]
fn a_page_gets_columns_rows_kind_and_series() {
    let page = |body: &str| -> Value {
        serde_json::to_value(frames::read(body.as_bytes(), None).unwrap()).unwrap()
    };
    assert_eq!(
        page(SERIES),
        json!({
            "columns": ["time", "api", "web"],
            "kind": "timeseries",
            "rows": [[1000, 1.0, null], [2000, 2.0, 10.0], [3000, 3.0, 20.0]],
            "series": ["api", "web"],
        })
    );
    assert_eq!(
        page(TABLE),
        json!({ "columns": ["repo", "n"], "kind": "table", "rows": [["a", "3"], ["b", "4"]] })
    );
}

#[test]
fn a_table_keeps_its_cells_as_text_and_an_error_is_one() {
    let table = frames::read(TABLE.as_bytes(), None).unwrap();
    let QueryResult::Table { columns, rows } = table else {
        panic!("a time series");
    };
    assert_eq!(columns, ["repo", "n"]);
    assert_eq!(rows, [["a", "3"], ["b", "4"]]);
    assert_eq!(
        frames::read(ERROR.as_bytes(), None),
        Err(GrafanaError::Query("parse error".to_owned()))
    );
    for nothing in ["", "[]", r#"{"results":{}}"#] {
        assert_eq!(
            frames::read(nothing.as_bytes(), None),
            Err(GrafanaError::NoResults)
        );
    }
}

#[test]
fn series_of_one_name_are_numbered_and_uneven_frames_are_skipped() {
    let frame = |values: Value| {
        json!({
            "schema": { "fields": [{ "type": "time" }, { "name": "Value", "type": "number" }] },
            "data": { "values": values },
        })
    };
    let frames = [
        frame(json!([[2, 1], [5, null]])),
        frame(json!([[1, 2]])),
        frame(json!([[1], [7.5]])),
    ];
    let body = json!({ "results": { "A": { "frames": frames } } }).to_string();
    let result = frames::read(body.as_bytes(), None).unwrap();
    assert_eq!(result.columns(), ["time", "Value", "Value (2)"]);
    let QueryResult::TimeSeries { rows, .. } = result else {
        panic!("a table");
    };
    let rows: Vec<_> = rows.into_iter().map(|r| (r.time, r.values)).collect();
    assert_eq!(
        rows,
        [(1, vec![None, Some(7.5)]), (2, vec![Some(5.0), None])]
    );
}

#[test]
fn the_token_is_sent_and_never_in_an_error() {
    let http = FakeHttp::always(403, r#"{"message":"nope"}"#);
    let error = client(&http).datasources().unwrap_err();
    assert_eq!(error, GrafanaError::TokenRefused(403));
    let sent = &http.requests()[0];
    assert_eq!(
        sent.sent_header("Authorization"),
        Some("Bearer sekret-token")
    );
    assert_eq!(sent.url.path(), "/grafana/api/datasources");

    let nobody = Secrets(Vec::new());
    let blank = Secrets(vec![(SecretKey::GrafanaToken, "  ".to_owned())]);
    let token = Secrets(vec![(SecretKey::GrafanaToken, TOKEN.to_owned())]);
    for (address, secrets) in [
        ("g.example.com", nobody),
        ("g.example.com", blank),
        ("", token),
    ] {
        let client = GrafanaClient::new(address, &secrets, http.clone(), TestClock::still());
        assert_eq!(client.unwrap_err(), GrafanaError::NotSetUp);
    }
}

/// A server that repeats everything it was sent, in every way it can answer.
#[test]
fn no_secret_is_ever_printed() {
    let mut printed = String::new();
    for status in [200, 302, 400, 401, 403, 429, 500] {
        for is_message in [true, false] {
            let http = FakeHttp::new(move |request| {
                let headers = request.headers.iter();
                let heard: Vec<_> = headers.map(|(_, value)| value.expose().clone()).collect();
                let heard = heard.join(" ");
                Ok(match request.url.path() {
                    "/grafana/api/ds/query" if is_message => {
                        response(status, &json!({ "message": heard }).to_string())
                    }
                    "/grafana/api/ds/query" => response(
                        status,
                        &json!({ "results": { "A": { "error": heard } } }).to_string(),
                    ),
                    _ => response(200, SOURCES),
                })
            });
            let client = client(&http);
            let error = client
                .run(&query("Metrics", Some("up"), None), "1h")
                .unwrap_err();
            printed += &format!("{client:?} {client:#?} {error} {error:?} ");
            printed += &format!("{:?}", http.requests());
        }
    }
    let error = GrafanaError::Http(HttpError::TimedOut);
    printed += &format!("{error} {error:?}");
    assert!(printed.contains("[redacted]"));
    assert!(!printed.contains(TOKEN), "{printed}");
}

#[test]
fn a_prometheus_query_asks_for_a_range() {
    let http = grafana(200, SERIES);
    // By name, in any case.
    let result = client(&http).run(&query("metrics", Some("up"), None), "6h");
    assert_eq!(result.unwrap().kind(), "timeseries");
    let to = now().unix_millis();
    assert_eq!(
        http.requests()[1].sent_json(),
        json!({
            "queries": [{
                "refId": "A",
                "datasource": { "uid": "prom-1", "type": "prometheus" },
                "intervalMs": 180_000,
                "maxDataPoints": 240,
                "expr": "up",
                "range": true,
                "instant": false,
            }],
            "from": (to - 21_600_000).to_string(),
            "to": to.to_string(),
        })
    );
}

#[test]
fn a_clickhouse_query_sends_its_sql() {
    let http = grafana(200, TABLE);
    let result = client(&http).run(&query("click-1", None, Some("SELECT 1")), "15m");
    assert_eq!(result.unwrap().kind(), "table");
    let sent = &http.requests()[1].sent_json()["queries"][0];
    assert_eq!(sent["rawSql"], "SELECT 1");
    assert_eq!(sent["format"], 1);
    assert_eq!(sent["queryType"], "timeseries");
    assert_eq!(sent["intervalMs"], 15_000);
    assert_eq!(sent.get("expr"), None);
}

#[test]
fn a_query_that_cannot_run_says_why() {
    let http = grafana(400, ERROR);
    let run = |query| client(&http).run(&query, "1h").unwrap_err().to_string();
    assert_eq!(
        run(query("Traces", Some("up"), None)),
        "No Grafana datasource \"Traces\". Available: Metrics, Events."
    );
    assert_eq!(
        run(query("logs", Some("up"), None)),
        "Datasource \"Logs\" is a loki datasource. Canvases may only read Prometheus and ClickHouse."
    );
    assert_eq!(
        run(query("Metrics", None, Some("SELECT 1"))),
        "A Prometheus query needs `expr`."
    );
    assert_eq!(
        run(query("Events", Some(""), None)),
        "A ClickHouse query needs `sql`."
    );
    assert_eq!(
        run(query("Metrics", Some("up{"), None)),
        "Grafana answered HTTP 400: parse error"
    );
}

#[test]
fn the_check_names_the_organisation() {
    let check = |status, body| client(&FakeHttp::always(status, body)).check();
    assert_eq!(check(200, r#"{"id":1,"name":"Acme"}"#).unwrap(), "Acme");
    assert_eq!(check(200, "{}").unwrap(), "Grafana");
    assert_eq!(
        check(502, "bad gateway").unwrap_err().to_string(),
        "Grafana answered HTTP 502."
    );
    assert_eq!(check(429, "{}"), Err(GrafanaError::RateLimited));
}

#[test]
fn the_status_follows_the_connection() {
    let of = |connection| {
        let status = status(connection);
        (status.level, status.detail)
    };
    let expect = |level, detail: &str| (level, detail.to_owned());
    assert_eq!(of(Connection::NotSetUp), expect(Level::Off, "Not set up"));
    assert_eq!(of(Connection::Checking), expect(Level::Busy, "Checking…"));
    assert_eq!(
        of(Connection::Connected("Acme")),
        expect(Level::Ok, "Connected to Acme")
    );
    assert_eq!(
        of(Connection::Failed("HTTP 500")),
        expect(Level::Failing, "HTTP 500")
    );
}
