//! The user's Grafana: what it reads from, a query to try, and whether a canvas's queries work.

use std::collections::BTreeMap;

use clawban_domain::board::canvas::CanvasQuery;
use clawban_engine::for_mcp::{GrafanaError, QueryResult};
use serde::{Deserialize, Serialize};

use super::lookup::given;
use super::outside::Nothing;
use super::refusal::Refusal;
use super::{Answer, Ask, Tool, ToolError, reason};

/// How many rows of an answer are shown.
const ROWS: usize = 5;

/// How many rows there are.
const fn rows(result: &QueryResult) -> usize {
    match result {
        QueryResult::TimeSeries { rows, .. } => rows.len(),
        QueryResult::Table { rows, .. } => rows.len(),
    }
}

pub(super) struct ListDatasources;

#[derive(Serialize)]
pub(super) struct Sources {
    datasources: Vec<SourceInfo>,
}

#[derive(Serialize)]
struct SourceInfo {
    uid: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    /// A canvas may read it.
    allowed: bool,
}

impl Tool for ListDatasources {
    type Args = Nothing;
    type Output = Sources;

    fn run(_: Nothing, ask: &Ask<'_>) -> Result<Answer<Sources>, ToolError> {
        let found = ask.engine.ports().lookups.grafana_sources();
        let found = found.map_err(Refusal::from)?.into_iter();
        let datasources: Vec<_> = found
            .map(|source| SourceInfo {
                allowed: source.is_allowed(),
                uid: source.uid,
                name: source.name,
                kind: source.kind,
            })
            .collect();
        let lines = datasources.iter().map(|source| {
            let not = if source.allowed {
                ""
            } else {
                " (not allowed in canvases)"
            };
            format!("{} — uid {}, {}{not}", source.name, source.uid, source.kind)
        });
        let mut said = lines.collect::<Vec<_>>().join("\n");
        if said.is_empty() {
            "No datasources.".clone_into(&mut said);
        }
        Ok(Answer::Fenced(said, Sources { datasources }))
    }
}

pub(super) struct RunQuery;

#[derive(Deserialize)]
pub(super) struct QueryArgs {
    datasource: Option<String>,
    expr: Option<String>,
    sql: Option<String>,
    legend: Option<String>,
    range: Option<String>,
}

/// The first rows, and how many there are.
#[derive(Serialize)]
pub(super) struct FirstRows {
    #[serde(flatten)]
    result: QueryResult,
    total_rows: usize,
}

impl Tool for RunQuery {
    type Args = QueryArgs;
    type Output = FirstRows;

    fn run(args: QueryArgs, ask: &Ask<'_>) -> Result<Answer<FirstRows>, ToolError> {
        let datasource = given(args.datasource.as_deref()).ok_or(Refusal::NoDatasource)?;
        let query = CanvasQuery {
            datasource: datasource.to_owned(),
            expr: args.expr,
            sql: args.sql,
            legend: args.legend,
        };
        let range = given(args.range.as_deref()).unwrap_or("1h");
        let result = ask.engine.ports().lookups.grafana_run(&query, range);
        let mut result = result.map_err(Refusal::from)?;
        let total_rows = rows(&result);
        let said = format!(
            "{total_rows} row(s); columns: {}.",
            ask.quote(&result.columns().join(", "))
        );
        match &mut result {
            QueryResult::TimeSeries { rows, .. } => rows.truncate(ROWS),
            QueryResult::Table { rows, .. } => rows.truncate(ROWS),
        }
        Ok(Answer::Fenced(said, FirstRows { result, total_rows }))
    }
}

impl Ask<'_> {
    /// Runs each query once over the last 15 minutes, so a typo shows now and not as an empty chart later.
    pub(super) fn try_queries(&self, queries: &BTreeMap<String, CanvasQuery>) -> Vec<String> {
        let lookups = &self.engine.ports().lookups;
        let mut warnings = Vec::new();
        for (name, query) in queries {
            match lookups.grafana_run(query, "15m") {
                Ok(result) if rows(&result) == 0 => {
                    warnings.push(format!("Query \"{name}\" returned no rows."));
                }
                Ok(_) => {}
                Err(GrafanaError::NotSetUp) => {
                    return vec![
                        "Grafana isn't set up, so these queries weren't checked and will fail in the page. The user can \
                         add the URL and a token in Clawban → Settings → Grafana."
                            .to_owned(),
                    ];
                }
                Err(why) => warnings.push(format!("Query \"{name}\" failed: {}.", reason(&why))),
            }
        }
        warnings
    }
}
