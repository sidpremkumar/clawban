//! Grafana's data frames, turned into the one table a canvas page gets.

use std::collections::BTreeMap;

use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use super::GrafanaError;

/// The most moments a time series may have.
const MAX_ROWS: usize = 5000;

/// A query's answer. Serialized, it is what `clawban.query` gives the page: `columns`, `rows`, `kind`, and `series`
/// for a time series.
#[derive(Clone, Debug, PartialEq)]
pub enum QueryResult {
    /// Every series on one time line.
    TimeSeries {
        /// The series' names, in the order of each row's values.
        series: Vec<String>,
        rows: Vec<Moment>,
    },
    /// A plain table, its cells as text.
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

/// The series' values at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// Milliseconds since 1970.
    pub time: i64,
    /// `None` where a series has no point.
    pub values: Vec<Option<f64>>,
}

impl QueryResult {
    /// The columns' names. A time series' first is `time`.
    pub fn columns(&self) -> Vec<&str> {
        match self {
            Self::TimeSeries { series, .. } => {
                let series = series.iter().map(String::as_str);
                std::iter::once("time").chain(series).collect()
            }
            Self::Table { columns, .. } => columns.iter().map(String::as_str).collect(),
        }
    }

    /// `timeseries` or `table`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::TimeSeries { .. } => "timeseries",
            Self::Table { .. } => "table",
        }
    }
}

impl Serialize for Moment {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // JSON has no infinity: serde writes null for it.
        let values = self.values.iter().map(Cell::Value);
        serializer.collect_seq(std::iter::once(Cell::Time(self.time)).chain(values))
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum Cell<'a> {
    Time(i64),
    Value(&'a Option<f64>),
}

impl Serialize for QueryResult {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("QueryResult", 4)?;
        out.serialize_field("columns", &self.columns())?;
        out.serialize_field("kind", self.kind())?;
        match self {
            Self::TimeSeries { series, rows } => {
                out.serialize_field("rows", rows)?;
                out.serialize_field("series", series)?;
            }
            Self::Table { rows, .. } => out.serialize_field("rows", rows)?,
        }
        out.end()
    }
}

#[derive(Deserialize)]
struct Answer {
    results: Results,
}

#[derive(Deserialize)]
struct Results {
    #[serde(rename = "A")]
    a: Outcome,
}

#[derive(Deserialize)]
struct Outcome {
    error: Option<String>,
    frames: Option<Vec<Frame>>,
}

#[derive(Deserialize)]
struct Frame {
    schema: Option<Schema>,
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Schema {
    #[serde(default)]
    fields: Vec<Field>,
}

#[derive(Deserialize)]
struct Field {
    name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    labels: Option<BTreeMap<String, String>>,
}

impl Field {
    fn is(&self, kind: &str) -> bool {
        self.kind.as_deref() == Some(kind)
    }
}

#[derive(Deserialize)]
struct Data {
    /// One list per field.
    #[serde(default)]
    values: Vec<Vec<Value>>,
}

fn outcome(body: &[u8]) -> Option<Outcome> {
    let answer: Answer = serde_json::from_slice(body).ok()?;
    Some(answer.results.a)
}

/// Why the query in this answer failed, if it says.
pub(super) fn error(body: &[u8]) -> Option<String> {
    outcome(body)?.error
}

/// Reads the answer to the query with the ref id `A`. `legend` names the series: a template over their labels, such as
/// `{{namespace}}`.
pub fn read(body: &[u8], legend: Option<&str>) -> Result<QueryResult, GrafanaError> {
    let outcome = outcome(body).ok_or(GrafanaError::NoResults)?;
    if let Some(error) = outcome.error {
        return Err(GrafanaError::Query(error));
    }
    let mut series: Vec<String> = Vec::new();
    let mut points: Vec<BTreeMap<i64, f64>> = Vec::new();
    for frame in outcome.frames.unwrap_or_default() {
        let fields = frame.schema.map(|s| s.fields).unwrap_or_default();
        let values = frame.data.map(|d| d.values).unwrap_or_default();
        if fields.is_empty() || fields.len() != values.len() {
            continue;
        }
        let Some(time) = fields.iter().position(|f| f.is("time")) else {
            return Ok(table(fields, &values));
        };
        let times: Vec<i64> = values[time].iter().map(millis).collect();
        for (field, values) in fields.iter().zip(&values) {
            if !field.is("number") {
                continue;
            }
            series.push(series_name(field, legend, &series));
            let values = times.iter().zip(values);
            points.push(
                values
                    .filter_map(|(t, v)| Some((*t, v.as_f64()?)))
                    .collect(),
            );
        }
    }
    let mut times: Vec<i64> = points.iter().flat_map(BTreeMap::keys).copied().collect();
    times.sort_unstable();
    times.dedup();
    let rows = times.into_iter().take(MAX_ROWS).map(|time| Moment {
        time,
        values: points.iter().map(|p| p.get(&time).copied()).collect(),
    });
    let rows = rows.collect();
    Ok(QueryResult::TimeSeries { series, rows })
}

fn table(fields: Vec<Field>, values: &[Vec<Value>]) -> QueryResult {
    let count = values.iter().map(Vec::len).max().unwrap_or(0);
    let rows = (0..count).map(|row| values.iter().map(|c| cell(c.get(row))).collect());
    QueryResult::Table {
        rows: rows.collect(),
        columns: fields
            .into_iter()
            .map(|f| f.name.unwrap_or_default())
            .collect(),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a time in milliseconds fits"
)]
fn millis(time: &Value) -> i64 {
    time.as_i64()
        .or_else(|| time.as_f64().map(|t| t as i64))
        .unwrap_or(0)
}

fn cell(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(yes)) => u8::from(*yes).to_string(),
        // 3.0 is "3".
        Some(Value::Number(n)) if n.is_f64() => n.as_f64().unwrap_or_default().to_string(),
        Some(other) => other.to_string(),
    }
}

/// The legend filled in, else the label values, else the field's name; numbered when another series has it.
fn series_name(field: &Field, legend: Option<&str>, taken: &[String]) -> String {
    let labels = field.labels.iter().flatten();
    let mut name = match legend.filter(|l| !l.is_empty()) {
        Some(legend) => labels.fold(legend.to_owned(), |name, (label, value)| {
            name.replace(&format!("{{{{{label}}}}}"), value)
        }),
        None => labels.map(|l| l.1.as_str()).collect::<Vec<_>>().join(" "),
    };
    if name.is_empty() {
        name = field.name.clone().unwrap_or_else(|| "value".to_owned());
    }
    if taken.contains(&name) {
        let same = taken.iter().filter(|t| t.starts_with(&name)).count();
        name = format!("{name} ({})", same + 1);
    }
    name
}
