//! What a page asks Grafana. It names a query; only those its canvas was published with are run.

use std::collections::BTreeMap;

use clawban_domain::board::canvas::CanvasQuery;
use clawban_engine::ports::Lookups;
use clawban_kit::webview::Asked;

/// The answer to `name` over the last `range`, as the JSON the page's runtime reads. Blocks.
pub fn run(
    declared: &BTreeMap<String, CanvasQuery>,
    (name, range): (&str, &str),
    lookups: &dyn Lookups,
) -> Asked {
    let Some(query) = declared.get(name) else {
        let mut why = format!("No query \"{name}\" was declared when this canvas was published.");
        if !declared.is_empty() {
            let names: Vec<_> = declared.keys().map(String::as_str).collect();
            why += &format!(" Declared: {}.", names.join(", "));
        }
        return Err(why);
    };
    let found = lookups
        .grafana_run(query, range)
        .map_err(|why| why.to_string())?;
    serde_json::to_string(&found).map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use clawban_domain::time::Timestamp;
    use clawban_engine::ports::fakes::Fakes;

    use super::*;

    fn query(expr: &str) -> CanvasQuery {
        CanvasQuery {
            datasource: "prom".to_owned(),
            expr: Some(expr.to_owned()),
            sql: None,
            legend: None,
        }
    }

    #[test]
    fn only_a_declared_query_runs_and_the_page_hears_why_it_failed() {
        let fakes = Fakes::at(Timestamp::from_unix(0));
        let lookups = &*fakes.lookups;
        let none = BTreeMap::new();
        let why = "No query \"errors\" was declared when this canvas was published.";
        assert_eq!(run(&none, ("errors", "1h"), lookups), Err(why.to_owned()));
        let some = BTreeMap::from([
            ("latency".to_owned(), query("p95")),
            ("traffic".to_owned(), query("rate")),
        ]);
        let listed = format!("{why} Declared: latency, traffic.");
        assert_eq!(run(&some, ("errors", "1h"), lookups), Err(listed));

        // Nothing is set up in the fakes.
        let refused = run(&some, ("latency", "1h"), lookups).unwrap_err();
        assert!(refused.contains("Grafana"), "{refused}");
    }
}
