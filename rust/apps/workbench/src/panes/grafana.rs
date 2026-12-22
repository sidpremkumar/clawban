//! Grafana: invented query answers, read by the real frame reader and drawn as tables. Nothing here talks to Grafana.

use clawban_domain::time::Timestamp;
use clawban_integrations::grafana::{GrafanaError, QueryResult, frames};
use rune::{Cx, El, ScrollSpec, col, row, text};
use rune_kit::{Badge, Button, ControlSize, Kit, SegmentedControl};

use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};

pub const PANE: Pane = Pane {
    id: "grafana",
    title: "Grafana",
    init: |states| states.insert(GrafanaPane(Sample::Series)),
    view,
    scenes: &[
        ("grafana", |w| show(w, Sample::Series)),
        ("grafana/table", |w| show(w, Sample::Table)),
        ("grafana/no-token", |w| show(w, Sample::NoToken)),
        ("grafana/refused", |w| show(w, Sample::Refused)),
        ("grafana/rate-limited", |w| show(w, Sample::RateLimited)),
    ],
    commands: &[],
};

struct GrafanaPane(Sample);

/// An answer, or a way to get none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sample {
    Series,
    Table,
    NoToken,
    Refused,
    RateLimited,
}

/// Requests a second, per service.
const SERIES: &str = r#"{"results":{"A":{"frames":[
  {"schema":{"fields":[{"name":"Time","type":"time"},{"name":"Value","type":"number","labels":{"service":"tiles"}}]},
   "data":{"values":[[1790000000000,1790000060000,1790000120000,1790000180000,1790000240000],[41.5,43,47.25,52,49.5]]}},
  {"schema":{"fields":[{"name":"Time","type":"time"},{"name":"Value","type":"number","labels":{"service":"search"}}]},
   "data":{"values":[[1790000060000,1790000120000,1790000240000],[7,9.5,8]]}}
]}}}"#;

const TABLE: &str = r#"{"results":{"A":{"frames":[
  {"schema":{"fields":[{"name":"trail","type":"string"},{"name":"region","type":"string"},{"name":"views","type":"number"}]},
   "data":{"values":[["Ridge Loop","Falls Path","Old Quarry"],["North","East",null],[1280,964,311]]}}
]}}}"#;

impl Sample {
    const ALL: [Self; 5] = [
        Self::Series,
        Self::Table,
        Self::NoToken,
        Self::Refused,
        Self::RateLimited,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Series => "Time series",
            Self::Table => "Table",
            Self::NoToken => "No token",
            Self::Refused => "Token refused",
            Self::RateLimited => "Rate limited",
        }
    }

    fn answer(self) -> Result<QueryResult, GrafanaError> {
        match self {
            Self::Series => frames::read(SERIES.as_bytes(), Some("{{service}} req/s")),
            Self::Table => frames::read(TABLE.as_bytes(), None),
            Self::NoToken => Err(GrafanaError::NotSetUp),
            Self::Refused => Err(GrafanaError::TokenRefused(401)),
            Self::RateLimited => Err(GrafanaError::RateLimited),
        }
    }
}

fn show(w: &mut Workbench, sample: Sample) {
    w.open("grafana");
    w.states.insert(GrafanaPane(sample));
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let sample = w
        .states
        .get::<GrafanaPane>()
        .map_or(Sample::Series, |p| p.0);
    let body = match sample.answer() {
        Ok(result) => table(&result, k),
        Err(error) => problem(&error, k),
    };
    col()
        .key("grafana")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(16.0)
        .child(row().child(picker(sample, k)))
        .child(body)
}

fn picker(sample: Sample, k: &Kit) -> El {
    let names = Sample::ALL.map(Sample::label);
    let selected = Sample::ALL.iter().position(|s| *s == sample);
    (0..names.len())
        .fold(SegmentedControl::new(&names, selected), |all, i| {
            all.segment_key(i, format!("sample-{i}"))
        })
        .label("Answer")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| {
            let sample = Sample::ALL.get(i).copied().unwrap_or(Sample::Series);
            w.states.insert(GrafanaPane(sample));
        })
        .build(k)
}

fn problem(error: &GrafanaError, k: &Kit) -> El {
    let title = match error {
        GrafanaError::NotSetUp => "No token yet",
        GrafanaError::TokenRefused(_) => "Token refused",
        GrafanaError::RateLimited => "Too many requests",
        _ => "Grafana had a problem",
    };
    let back = Button::new("Show the sample")
        .control_size(ControlSize::Small)
        .on_press(|w: &mut Workbench, _: &mut rune::Tx| {
            w.states.insert(GrafanaPane(Sample::Series));
        })
        .build(k)
        .key("back");
    empty_state(k, title, error.to_string(), Some(back))
}

/// The columns and rows a canvas page would get.
fn table(result: &QueryResult, k: &Kit) -> El {
    let rows = rows(result);
    let count = match rows.len() {
        1 => "1 row".to_owned(),
        n => format!("{n} rows"),
    };
    let about = row()
        .key("about")
        .gap(10.0)
        .center_y()
        .child(Badge::new(result.kind()).build(k).key("kind"))
        .child(
            text(count)
                .key("count")
                .font(k.ty.small)
                .color(k.c.text_faint),
        );
    let head = line("head".to_owned(), result.columns(), |cell| {
        cell.font(k.ty.small_medium).color(k.c.text_muted)
    });
    let rows = rows.iter().enumerate().map(|(i, cells)| {
        let cells = cells.iter().map(String::as_str).collect();
        line(format!("row-{i}"), cells, |cell| {
            cell.font(k.ty.ui).color(k.c.text_base)
        })
    });
    col()
        .key("table")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(24.0)
        .gap(10.0)
        .child(about)
        .child(head)
        .children(rows)
}

fn line(key: String, cells: Vec<&str>, style: impl Fn(El) -> El) -> El {
    let cells = cells.into_iter().enumerate().map(|(i, cell)| {
        style(text(cell.to_owned()))
            .key(format!("cell-{i}"))
            .truncate()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
    });
    row()
        .key(key)
        .role("row")
        .w_full()
        .gap(16.0)
        .children(cells)
}

fn rows(result: &QueryResult) -> Vec<Vec<String>> {
    match result {
        QueryResult::Table { rows, .. } => rows.clone(),
        QueryResult::TimeSeries { rows, .. } => {
            let row = |moment: &frames::Moment| {
                let time = Timestamp::from_unix_millis(moment.time).to_string();
                let values = moment.values.iter();
                let values = values.map(|v| v.map_or_else(|| "–".to_owned(), |v| v.to_string()));
                std::iter::once(time).chain(values).collect()
            };
            rows.iter().map(row).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_without_a_point_shows_a_dash() {
        let result = Sample::Series.answer().unwrap();
        assert_eq!(result.columns(), ["time", "tiles req/s", "search req/s"]);
        let rows = rows(&result);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0][1..], ["41.5", "–"]);
        assert_eq!(rows[1][1..], ["43", "7"]);
    }

    #[test]
    fn only_the_problems_have_no_table() {
        let failing: Vec<_> = Sample::ALL.iter().filter(|s| s.answer().is_err()).collect();
        assert_eq!(
            failing,
            [&Sample::NoToken, &Sample::Refused, &Sample::RateLimited]
        );
    }
}
